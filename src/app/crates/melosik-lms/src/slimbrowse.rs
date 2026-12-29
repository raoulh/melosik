//! SlimBrowse menus as served by `menu … direct:1` and the `items` commands of LMS, decoded into
//! the neutral model of melosik-core. Action resolution follows SqueezePlay's SlimBrowserApplet:
//! `<kind>Action` aliases, item actions over base actions, `itemsParams` merged into `params`.

use melosik_core::{
    ActionKind, CoverRef, INPUT, MenuCommand, MenuInput, MenuItem, MenuPage, TAGGED_INPUT,
};
use serde_json::{Map, Value};

use crate::item_menu::refused;
use crate::json::{as_bool, as_text, field_str, field_u32};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    #[error("LMS result is not an object")]
    NotAnObject,
    #[error("`{0}` has an unexpected type")]
    BadField(&'static str),
    #[error("LMS result is incomplete: `{0}`")]
    Malformed(&'static str),
    #[error("LMS could not answer: {0}")]
    Refused(String),
}

const KINDS: [(ActionKind, &str); 6] = [
    (ActionKind::Go, "go"),
    (ActionKind::Do, "do"),
    (ActionKind::Play, "play"),
    (ActionKind::Add, "add"),
    (ActionKind::Insert, "add-hold"),
    (ActionKind::More, "more"),
];

/// Decodes one page asked at `start`. An entry that cannot be decoded is logged and kept as an
/// unreadable placeholder: a buggy plugin must not empty the whole menu, nor move the entries
/// after it to another index.
pub fn menu_from_slimbrowse(result: &Value, start: u32) -> Result<MenuPage, ModelError> {
    let obj = result.as_object().ok_or(ModelError::NotAnObject)?;
    let empty = Vec::new();
    let items = match obj.get("item_loop") {
        None => &empty,
        Some(Value::Array(a)) => a,
        Some(_) => return Err(ModelError::BadField("item_loop")),
    };
    let base = obj
        .get("base")
        .and_then(|b| b.get("actions"))
        .and_then(Value::as_object);
    let title = obj
        .get("window")
        .and_then(|w| field_str(w, "text"))
        .or_else(|| field_str(result, "title"));
    let offset = field_u32(result, "offset").unwrap_or(start);
    let total = field_u32(result, "count").unwrap_or(0);
    let items: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(i, item)| match item_from(item, base) {
            Ok(it) => it,
            Err(why) => {
                tracing::warn!(index = i, offset, why, "SlimBrowse entry unreadable");
                MenuItem {
                    unreadable: true,
                    ..MenuItem::default()
                }
            }
        })
        .collect();
    // A plugin may give what it has along with the error of one of its sources.
    if items.is_empty() {
        refused(result)?;
    }
    Ok(MenuPage {
        title,
        offset,
        total,
        items,
    })
}

fn item_from(item: &Value, base: Option<&Map<String, Value>>) -> Result<MenuItem, &'static str> {
    let obj = item.as_object().ok_or("not an object")?;
    let text = match obj.get("text") {
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err("text is not a string"),
        None => return Err("no text"),
    };
    let input = obj
        .get("input")
        .and_then(Value::as_object)
        .map(|i| MenuInput {
            title: i.get("title").and_then(as_text),
            initial: i.get("initialText").and_then(as_text),
            min_len: i.get("len").and_then(crate::json::as_u32).unwrap_or(0),
        });
    let icon = ["icon-id", "icon"]
        .iter()
        .find_map(|k| field_str(item, k))
        .or_else(|| obj.get("window").and_then(|w| field_str(w, "icon-id")))
        .map(|s| cover_ref(&s));
    // LMS still gives such a row the parameters of the base actions, with null ids: they would
    // open or play something else.
    let inert = obj.get("action").and_then(Value::as_str) == Some("none");
    let actions = KINDS
        .iter()
        .filter(|_| !inert)
        .filter_map(|&(kind, name)| resolve(obj, base, name).map(|c| (kind, c)))
        .collect();
    Ok(MenuItem {
        id: field_str(item, "id"),
        text,
        node: field_str(item, "node"),
        is_node: obj.get("isANode").and_then(as_bool).unwrap_or(false),
        icon,
        input,
        actions,
        unreadable: false,
        track: obj.get("type").and_then(Value::as_str) == Some("audio"),
        url: obj
            .get("presetParams")
            .and_then(|p| field_str(p, "favorites_url")),
    })
}

/// LMS gives artwork either as an id, a remote URL or a path it serves.
pub fn cover_ref(s: &str) -> CoverRef {
    if s.starts_with("http://") || s.starts_with("https://") {
        CoverRef::Remote(s.to_owned())
    } else if !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        CoverRef::Artwork(s.to_owned())
    } else {
        CoverRef::Server(s.trim_start_matches('/').to_owned())
    }
}

pub(crate) fn resolve(
    item: &Map<String, Value>,
    base: Option<&Map<String, Value>>,
    kind: &str,
) -> Option<MenuCommand> {
    let name = item
        .get(&format!("{kind}Action"))
        .and_then(Value::as_str)
        .unwrap_or(kind);
    if name == "none" {
        return None;
    }
    let paged = matches!(name, "go" | "more");
    if let Some(action) = item.get("actions").and_then(|a| a.get(name)) {
        return command(action, None, item, paged);
    }
    let action = base?.get(name)?;
    let merged = match action.get("itemsParams") {
        None => None,
        Some(key) => {
            let key = key.as_str()?;
            // Without its parameters the base action would act on the whole list.
            Some(item.get(key)?.as_object()?)
        }
    };
    command(action, merged, item, paged)
}

fn command(
    action: &Value,
    merged: Option<&Map<String, Value>>,
    item: &Map<String, Value>,
    paged: bool,
) -> Option<MenuCommand> {
    let Some(cmd) = action.get("cmd").and_then(Value::as_array) else {
        // `choices` and `on`/`off` toggles carry no command of their own.
        tracing::debug!("SlimBrowse action without cmd ignored");
        return None;
    };
    let Some(cmd) = cmd.iter().map(as_text).collect::<Option<Vec<_>>>() else {
        tracing::warn!("SlimBrowse action with a non-scalar cmd ignored");
        return None;
    };
    let mut params: Vec<(String, String)> = Vec::new();
    let sources = action
        .get("params")
        .and_then(Value::as_object)
        .into_iter()
        .chain(merged);
    for map in sources {
        for (k, v) in map {
            let Some(v) = as_text(v) else { continue };
            match params.iter_mut().find(|(pk, _)| pk == k) {
                Some(slot) => slot.1 = v,
                None => params.push((k.clone(), v)),
            }
        }
    }
    let next_window = [action, &Value::Object(item.clone())]
        .iter()
        .find_map(|v| field_str(v, "nextWindow"));
    Some(MenuCommand {
        cmd,
        params,
        paged,
        next_window,
    })
}

/// The command line LMS expects: `cmd [start count] key:value…`, input markers replaced.
/// None when the command needs an input and none was given.
pub fn menu_args(
    c: &MenuCommand,
    start: u32,
    count: u32,
    input: Option<&str>,
) -> Option<Vec<String>> {
    let mut args = c.cmd.clone();
    if c.paged {
        args.push(start.to_string());
        args.push(count.to_string());
    }
    for (k, v) in &c.params {
        let v = if v == INPUT || v == TAGGED_INPUT {
            input?.to_owned()
        } else {
            v.clone()
        };
        args.push(format!("{k}:{v}"));
    }
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use melosik_core::OpenedKind;
    use serde_json::json;

    #[test]
    fn an_item_carries_the_url_an_alarm_can_play() {
        let url = |name: &str| {
            let page = menu_from_slimbrowse(&fixture(name), 0).unwrap();
            page.items[0].url.clone()
        };
        assert_eq!(
            url("browse_albums").as_deref(),
            Some("db:album.title=Bench%20Album&contributor.name=Melosik%20Bench")
        );
        assert_eq!(
            url("favorites_track").as_deref(),
            Some("file:///music/album/04.flac")
        );
        assert_eq!(url("radios"), None);
        let mut raw = fixture("browse_albums");
        raw["item_loop"][0]["presetParams"]["favorites_url"] = Value::from("");
        assert_eq!(menu_from_slimbrowse(&raw, 0).unwrap().items[0].url, None);
    }

    fn fixture(name: &str) -> Value {
        let text = match name {
            "menu_home" => include_str!("../fixtures/menu_home.json"),
            "browse_albums" => include_str!("../fixtures/browse_albums.json"),
            "browse_tracks" => include_str!("../fixtures/browse_tracks.json"),
            "browse_tracks_artist" => include_str!("../fixtures/browse_tracks_artist.json"),
            "browse_tracks_search" => include_str!("../fixtures/browse_tracks_search.json"),
            "favorites_track" => include_str!("../fixtures/favorites_track.json"),
            "browse_favorites" => include_str!("../fixtures/browse_favorites.json"),
            "browse_folders" => include_str!("../fixtures/browse_folders.json"),
            "browse_folder_tracks" => include_str!("../fixtures/browse_folder_tracks.json"),
            "browse_folder_mixed" => include_str!("../fixtures/browse_folder_mixed.json"),
            "browse_playlists" => include_str!("../fixtures/browse_playlists.json"),
            "browse_playlist_tracks" => include_str!("../fixtures/browse_playlist_tracks.json"),
            _ => include_str!("../fixtures/radios.json"),
        };
        let v: Value = serde_json::from_str(text).unwrap();
        v["result"].clone()
    }

    fn items(name: &str) -> Vec<MenuItem> {
        menu_from_slimbrowse(&fixture(name), 0).unwrap().items
    }

    #[test]
    fn a_row_that_plays_as_a_whole_heads_the_list_it_opens() {
        let album = items("browse_albums")[0].opened().unwrap();
        assert_eq!(album.kind, OpenedKind::Album);
        assert_eq!(album.name, "Bench Album");
        assert_eq!(album.artist.as_deref(), Some("Melosik Bench"));
        assert_eq!(album.play.cmd, ["playlistcontrol"]);
        assert!(album.play.params.contains(&("cmd".into(), "load".into())));
        assert!(album.play.params.contains(&("album_id".into(), "1".into())));
        assert!(
            album
                .add
                .unwrap()
                .params
                .contains(&("cmd".into(), "add".into()))
        );

        let playlist = items("browse_playlists")[0].opened().unwrap();
        assert_eq!(playlist.kind, OpenedKind::Playlist);
        assert_eq!(
            (playlist.name.as_str(), playlist.artist),
            ("Morning mix", None)
        );
        let id = ("playlist_id".to_owned(), "256".to_owned());
        assert!(playlist.play.params.contains(&id));

        // The folders of the music folder, and one inside another.
        for (name, count) in [("browse_folders", 6), ("browse_folder_mixed", 1)] {
            let opened: Vec<_> = items(name).iter().filter_map(MenuItem::opened).collect();
            assert_eq!(opened.len(), count, "{name}");
            for folder in opened {
                assert_eq!(folder.kind, OpenedKind::Folder);
                assert_eq!((folder.artist, folder.cover), (None, None));
                assert!(folder.play.params.iter().any(|(key, _)| key == "folder_id"));
            }
        }
    }

    #[test]
    fn the_row_of_an_empty_list_does_nothing() {
        let page = json!({
            "count": 1,
            "base": {"actions": {"go": {
                "cmd": ["browselibrary", "items"],
                "params": {"mode": "albums"},
                "itemsParams": "commonParams"
            }}},
            "item_loop": [{
                "text": "Empty",
                "type": "text",
                "style": "itemNoAction",
                "action": "none",
                "commonParams": {"artist_id": null}
            }]
        });
        let page = menu_from_slimbrowse(&page, 0).unwrap();
        assert!(page.says_empty());
        assert_eq!(page.items[0].actions, []);
    }

    #[test]
    fn a_row_that_opens_anything_else_heads_nothing() {
        for name in [
            "menu_home",
            "radios",
            "browse_favorites",
            "favorites_track",
            "browse_tracks",
            "browse_tracks_artist",
            "browse_tracks_search",
            "browse_folder_tracks",
            "browse_playlist_tracks",
        ] {
            for item in items(name) {
                assert_eq!(item.opened(), None, "{name}: {}", item.text);
            }
        }
        let row = |mode: &str, id: &str| {
            let page = json!({"count": 1, "item_loop": [{"text": "All Songs", "actions": {
                "go": {"cmd": ["browselibrary", "items"], "params": {"mode": mode, id: "4"}},
                "play": {"cmd": ["playlistcontrol"], "params": {"cmd": "load", id: "4"}},
            }}]});
            let page = menu_from_slimbrowse(&page, 0).unwrap();
            page.items[0].opened().map(|o| o.kind)
        };
        assert_eq!(row("tracks", "album_id"), Some(OpenedKind::Album));
        // "All Songs" of an artist, an artist, a genre.
        assert_eq!(row("tracks", "artist_id"), None);
        assert_eq!(row("albums", "artist_id"), None);
        assert_eq!(row("artists", "genre_id"), None);
    }

    fn action(item: &MenuItem, kind: ActionKind) -> &MenuCommand {
        &item.actions.iter().find(|(k, _)| *k == kind).unwrap().1
    }

    #[test]
    fn decodes_the_root_menu_of_a_real_server() {
        let page = menu_from_slimbrowse(&fixture("menu_home"), 0).unwrap();
        assert_eq!(page.total, 51);
        assert_eq!(page.items.len(), page.total as usize);
        let music = page
            .items
            .iter()
            .find(|i| i.id.as_deref() == Some("myMusic"))
            .unwrap();
        assert!(music.is_node);
        assert_eq!(music.node.as_deref(), Some("home"));
        let search = page
            .items
            .iter()
            .find(|i| i.id.as_deref() == Some("opmlsearch"))
            .unwrap();
        assert_eq!(search.input.as_ref().unwrap().min_len, 1);
        let go = action(search, ActionKind::Go);
        let args = menu_args(go, 0, 20, Some("jazz é")).unwrap();
        assert_eq!(args[..4], ["search", "items", "0", "20"]);
        assert!(args.contains(&"search:jazz é".to_owned()));
        assert_eq!(menu_args(go, 0, 20, None), None);
        let rename = page
            .items
            .iter()
            .find(|i| i.id.as_deref() == Some("settingsPlayerNameChange"))
            .unwrap();
        let args = menu_args(action(rename, ActionKind::Do), 0, 0, Some("Kitchen")).unwrap();
        assert_eq!(args, ["name", "playername:Kitchen"]);
        let power = page
            .items
            .iter()
            .find(|i| i.id.as_deref() == Some("playerpower"))
            .unwrap();
        assert_eq!(
            menu_args(action(power, ActionKind::Do), 0, 0, None).unwrap(),
            ["power", "0"]
        );
        // `do` with `choices` has no command of its own.
        let repeat = page
            .items
            .iter()
            .find(|i| i.id.as_deref() == Some("settingsRepeat"))
            .unwrap();
        assert!(repeat.actions.is_empty());
    }

    #[test]
    fn base_actions_are_merged_with_item_params() {
        let page = menu_from_slimbrowse(&fixture("browse_albums"), 0).unwrap();
        let album = &page.items[0];
        assert_eq!(album.text, "Bench Album\nMelosik Bench");
        let go = action(album, ActionKind::Go);
        assert!(go.paged);
        assert_eq!(
            menu_args(go, 0, 50, None).unwrap(),
            [
                "browselibrary",
                "items",
                "0",
                "50",
                "menu:1",
                "mode:tracks",
                "album_id:1",
                "performance:"
            ]
        );
        let play = action(album, ActionKind::Play);
        assert!(!play.paged);
        assert_eq!(play.next_window.as_deref(), Some("nowPlaying"));
        assert!(
            menu_args(play, 0, 0, None)
                .unwrap()
                .contains(&"album_id:1".to_owned())
        );
        assert!(album.actions.iter().any(|(k, _)| *k == ActionKind::More));
    }

    #[test]
    fn action_alias_points_to_another_action() {
        let page = menu_from_slimbrowse(&fixture("browse_tracks"), 0).unwrap();
        let track = &page.items[0];
        // goAction "play": a tap on a track plays it, from its index in the album.
        let go = action(track, ActionKind::Go);
        assert!(!go.paged);
        let args = menu_args(go, 0, 0, None).unwrap();
        assert_eq!(args[0], "playlistcontrol");
        assert!(args.contains(&"cmd:load".to_owned()));
        assert!(args.contains(&"play_index:0".to_owned()));
    }

    #[test]
    fn tracks_are_marked_and_keep_their_play_action() {
        // Outside the albums path, the `go` of a track opens a context menu.
        for (name, first) in [
            (
                "browse_tracks_artist",
                ["playlistcontrol", "cmd:load", "play_index:0"],
            ),
            (
                "browse_tracks_search",
                ["playlistcontrol", "cmd:load", "track_id:4"],
            ),
            (
                "favorites_track",
                ["favorites", "item_id:4165ab27.0", "menu:favorites"],
            ),
        ] {
            let page = menu_from_slimbrowse(&fixture(name), 0).unwrap();
            let track = &page.items[0];
            assert!(track.track, "{name}");
            let play = action(track, ActionKind::Play);
            assert_ne!(action(track, ActionKind::Go).cmd, play.cmd, "{name}");
            assert_eq!(play.next_window.as_deref(), Some("nowPlaying"), "{name}");
            let args = menu_args(play, 0, 0, None).unwrap();
            assert_eq!(args[0], first[0], "{name}");
            for arg in &first[1..] {
                assert!(args.contains(&(*arg).to_owned()), "{name}: {args:?}");
            }
        }
        let albums = menu_from_slimbrowse(&fixture("browse_albums"), 0).unwrap();
        assert!(!albums.items[0].track);
        let tracks = menu_from_slimbrowse(&fixture("browse_tracks"), 0).unwrap();
        assert!(tracks.items.iter().all(|t| t.track));
    }

    #[test]
    fn decodes_a_radio_plugin_page() {
        let page = menu_from_slimbrowse(&fixture("radios"), 0).unwrap();
        assert!(!page.items.is_empty());
        let first = &page.items[0];
        assert_eq!(
            first.icon,
            Some(CoverRef::Server(
                "plugins/TuneIn/html/images/radiopresets.png".into()
            ))
        );
        assert_eq!(action(first, ActionKind::Go).cmd, ["presets", "items"]);
    }

    #[test]
    fn malformed_entries_are_kept_unreadable_in_place() {
        let page = menu_from_slimbrowse(
            &json!({
                "count": "5",
                "offset": 0,
                "window": {"text": "Mixed"},
                "item_loop": [
                    42,
                    {"id": "no-text"},
                    {"text": ["not", "a", "string"]},
                    {"text": "Bad cmd", "actions": {"go": {"cmd": [{"x": 1}]}}},
                    {"text": "Good", "icon": "https://img.example/a.jpg",
                     "actions": {"go": {"cmd": ["x", "items"], "params": {"a": null, "b": 2}}}},
                    {"text": "Missing items params", "goAction": "none"}
                ],
                "base": {"actions": {"play": {"cmd": ["y"], "itemsParams": "absent"}}}
            }),
            0,
        )
        .unwrap();
        assert_eq!(page.title.as_deref(), Some("Mixed"));
        assert_eq!(page.total, 5);
        let texts: Vec<_> = page.items.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(
            texts,
            ["", "", "", "Bad cmd", "Good", "Missing items params"]
        );
        let unreadable: Vec<_> = page.items.iter().map(|i| i.unreadable).collect();
        assert_eq!(unreadable, [true, true, true, false, false, false]);
        assert!(page.items[0].actions.is_empty() && page.items[0].id.is_none());
        assert!(page.items[3].actions.is_empty());
        assert_eq!(
            page.items[4].icon,
            Some(CoverRef::Remote("https://img.example/a.jpg".into()))
        );
        assert_eq!(
            menu_args(&page.items[4].actions[0].1, 0, 1, None).unwrap(),
            ["x", "items", "0", "1", "b:2"]
        );
        assert!(page.items[5].actions.is_empty());
    }

    #[test]
    fn rejects_a_result_that_is_not_a_menu() {
        assert_eq!(
            menu_from_slimbrowse(&json!([]), 0),
            Err(ModelError::NotAnObject)
        );
        assert_eq!(
            menu_from_slimbrowse(&json!({"item_loop": 3}), 0),
            Err(ModelError::BadField("item_loop"))
        );
        let empty = menu_from_slimbrowse(&json!({"count": 0, "title": "Empty"}), 200).unwrap();
        assert!(empty.items.is_empty());
        // A reply without its offset is filed where it was asked, not at the first page.
        assert_eq!(empty.offset, 200);
        assert_eq!(empty.title.as_deref(), Some("Empty"));
    }

    #[test]
    fn a_list_lms_could_not_get_is_not_an_empty_one() {
        for (start, raw) in [
            (0, json!({"networkerror": "timed out", "count": 0})),
            (200, json!({"networkerror": "timed out", "item_loop": []})),
        ] {
            assert_eq!(
                menu_from_slimbrowse(&raw, start),
                Err(ModelError::Refused("timed out".into())),
                "{raw}"
            );
        }
        let raw = json!({"networkerror": "timed out", "count": 1, "item_loop": [{"text": "A"}]});
        assert_eq!(menu_from_slimbrowse(&raw, 0).unwrap().items.len(), 1);
    }

    #[test]
    fn base_action_without_items_params_is_used_as_is() {
        let page = menu_from_slimbrowse(&json!({
            "item_loop": [{"text": "A", "window": {"icon-id": "1a2b3c4d"}, "nextWindow": "parent"},
                          {"text": "B", "actions": {"add": {"cmd": ["z"], "nextWindow": "home"}}}],
            "base": {"actions": {"add": {"cmd": ["w"], "params": {"k": "v"}},
                                 "more": {"cmd": ["m"], "itemsParams": 7}}}
        }), 0)
        .unwrap();
        let a = &page.items[0];
        assert_eq!(a.icon, Some(CoverRef::Artwork("1a2b3c4d".into())));
        assert_eq!(a.actions.len(), 1);
        let add = action(a, ActionKind::Add);
        assert_eq!(menu_args(add, 0, 0, None).unwrap(), ["w", "k:v"]);
        assert_eq!(add.next_window.as_deref(), Some("parent"));
        assert_eq!(
            action(&page.items[1], ActionKind::Add)
                .next_window
                .as_deref(),
            Some("home")
        );
    }
}
