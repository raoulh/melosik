use melosik_core::{ActionKind, INPUT, MenuPage, QueueSpot};
use serde_json::json;

use super::*;
use crate::menu_from_slimbrowse;

macro_rules! recorded {
    ($name:literal) => {
        result_of(include_str!(concat!("../../fixtures/", $name, ".json")))
    };
}

fn result_of(reply: &str) -> Value {
    serde_json::from_str::<Value>(reply).unwrap()["result"].take()
}

fn line(command: &MenuCommand) -> String {
    let mut params: Vec<String> = command
        .params
        .iter()
        .map(|(k, v)| format!("{k}:{v}"))
        .collect();
    params.sort();
    [command.cmd.clone(), params].concat().join(" ")
}

fn known(menu: &ItemMenu) -> Vec<(KnownAction, String)> {
    menu.known.iter().map(|(k, c)| (*k, line(c))).collect()
}

fn entries(menu: &ItemMenu) -> Vec<String> {
    menu.entries
        .iter()
        .map(|e| {
            let kind = if e.opens() { "opens" } else { "acts" };
            format!("{} | {kind} | {}", e.text, line(&e.command))
        })
        .collect()
}

fn decode(result: &Value) -> ItemMenu {
    decode_as(result, None)
}

fn decode_at(result: &Value, index: u32) -> ItemMenu {
    decode_as(result, Some(index))
}

fn decode_as(result: &Value, queued: Option<u32>) -> ItemMenu {
    let menu = item_menu_from_slimbrowse(result, queued).unwrap();
    assert!(menu.known.iter().all(|(_, c)| !c.paged), "{menu:?}");
    menu
}

/// The same menu in a French server: other texts, the same actions and entries.
#[track_caller]
fn same_but_texts(en: &ItemMenu, fr: &ItemMenu, texts: &[&str]) {
    assert_eq!(known(en), known(fr));
    let fr_texts: Vec<&str> = fr.entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(fr_texts, texts);
    assert_eq!(en.entries.len(), fr.entries.len());
    for (a, b) in en.entries.iter().zip(&fr.entries) {
        assert_eq!(a.opens(), b.opens(), "{} / {}", a.text, b.text);
        assert_eq!(a.command.cmd, b.command.cmd, "{} / {}", a.text, b.text);
    }
}

use KnownAction::{AddToEnd, Play, PlayNext, Remove};

fn list<T: Clone>(expected: &[(T, &str)]) -> Vec<(T, String)> {
    expected
        .iter()
        .map(|(k, v)| (k.clone(), (*v).to_owned()))
        .collect()
}

const ARTIST: &str = "Artist: Ørjan Núñez | opens | \
     browselibrary items artist_id:2 library_id: menu:1 mode:albums";
const ALBUM: &str = "Album: Été à Zürich | opens | \
     browselibrary items album_id:1 library_id: menu:1 mode:tracks";
const GENRE: &str = "Genre: No Genre | opens | \
     browselibrary items genre_id:1 library_id: menu:1 mode:artists";

#[test]
fn a_track_has_its_three_actions_then_the_entries_of_lms() {
    let menu = decode(&recorded!("item_menu_track"));
    assert_eq!(menu.title.as_deref(), Some("Première lueur"));
    assert_eq!(
        known(&menu),
        list(&[
            (AddToEnd, "playlistcontrol cmd:add track_id:1"),
            (PlayNext, "playlistcontrol cmd:insert track_id:1"),
            (Play, "playlistcontrol cmd:load track_id:1"),
        ])
    );
    assert_eq!(
        entries(&menu),
        [
            "Save to Favorites | acts | \
             favorites add title:Première lueur url:file:///music/album/01.flac",
            ARTIST,
            ALBUM,
            GENRE,
            "More Info | opens | trackinfo items isContextMenu:1 item_id:183f72d0.8 \
             menu:trackinfo track_id:1",
        ]
    );
    let play = menu.known(Play).unwrap();
    assert_eq!(play.next_window.as_deref(), Some("nowPlaying"));
    same_but_texts(
        &menu,
        &decode(&recorded!("item_menu_track_fr")),
        &[
            "Enregistrer dans les favoris",
            "Artiste : Ørjan Núñez",
            "Album : Été à Zürich",
            "Genre : No Genre",
            "Plus d'infos",
        ],
    );
}

#[test]
fn an_album_leaves_out_the_lines_that_only_inform() {
    let menu = decode(&recorded!("item_menu_album"));
    assert_eq!(
        known(&menu),
        list(&[
            (AddToEnd, "playlistcontrol album_id:1 cmd:add menu:1"),
            (PlayNext, "playlistcontrol album_id:1 cmd:insert menu:1"),
            (Play, "playlistcontrol album_id:1 cmd:load menu:1"),
        ])
    );
    let entries = entries(&menu);
    assert!(entries[0].starts_with(
        "Save to Favorites | acts | favorites add title:Été à Zürich url:db:album.title="
    ));
    assert_eq!(
        entries[1..],
        [
            ARTIST,
            ALBUM,
            "Rescan Album | opens | albuminfo items item_id:8 menu:albuminfo",
        ]
    );
    same_but_texts(
        &menu,
        &decode(&recorded!("item_menu_album_fr")),
        &[
            "Enregistrer dans les favoris",
            "Artiste : Ørjan Núñez",
            "Album : Été à Zürich",
            "Réanalyser l'album",
        ],
    );
}

#[test]
fn an_artist_and_a_playlist_have_the_three_actions() {
    let artist = decode(&recorded!("item_menu_artist"));
    assert_eq!(
        known(&artist),
        list(&[
            (AddToEnd, "playlistcontrol artist_id:2 cmd:add"),
            (PlayNext, "playlistcontrol artist_id:2 cmd:insert"),
            (Play, "playlistcontrol artist_id:2 cmd:load"),
        ])
    );
    assert_eq!(artist.entries.len(), 1);

    let playlist = decode(&recorded!("item_menu_playlist"));
    assert_eq!(
        known(&playlist),
        list(&[
            (AddToEnd, "playlistcontrol cmd:add playlist_id:256"),
            (PlayNext, "playlistcontrol cmd:insert playlist_id:256"),
            (Play, "playlistcontrol cmd:load playlist_id:256"),
        ])
    );
    let (save, delete) = (&playlist.entries[0], &playlist.entries[1]);
    assert_eq!(save.text, "Save to Favorites");
    assert_eq!(delete.text, "Delete Playlist Bench mix");
    assert!(delete.opens(), "LMS asks for a confirmation");
    assert_eq!(playlist.entries.len(), 2);
}

#[test]
fn a_favorite_and_a_radio_are_played_by_the_favorites_commands() {
    let menu = decode(&recorded!("item_menu_favorite"));
    assert_eq!(menu.title, None);
    assert_eq!(
        known(&menu),
        list(&[
            (AddToEnd, "favorites playlist add item_id:484125a4.1 menu:1"),
            (
                PlayNext,
                "favorites playlist insert item_id:484125a4.1 menu:1"
            ),
            (Play, "favorites playlist play item_id:484125a4.1 menu:1"),
        ])
    );
    assert_eq!(
        entries(&menu),
        [
            "Delete Favorite | opens | jivefavorites delete icon:music/2/cover.png \
          isContextMenu:1 item_id:1 title:Grüße aus Köln type:audio \
          url:file:///music/album/02.flac"
        ]
    );
    let radio = decode(&recorded!("item_menu_radio"));
    assert_eq!(
        known(&radio),
        list(&[
            (AddToEnd, "favorites playlist add item_id:2.0 menu:1"),
            (PlayNext, "favorites playlist insert item_id:2.0 menu:1"),
            (Play, "favorites playlist play item_id:2.0 menu:1"),
        ])
    );
    same_but_texts(
        &radio,
        &decode(&recorded!("item_menu_radio_fr")),
        &["Supprimer les favoris"],
    );
}

#[test]
fn a_queue_row_plays_moves_and_removes_by_its_index() {
    let first = decode_at(&recorded!("item_menu_queue_first"), 0);
    assert_eq!(
        known(&first),
        list(&[
            (Remove, "playlist delete 0"),
            (PlayNext, "playlist move 0 1"),
            (Play, "playlist jump 0"),
        ])
    );
    assert_eq!(first.known(AddToEnd), None);
    let texts: Vec<&str> = first.entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Save to Favorites",
            "Artist: Ørjan Núñez",
            "Album: Été à Zürich",
            "Genre: No Genre",
            "More Info"
        ]
    );
    let last = decode_at(&recorded!("item_menu_queue_last"), 3);
    assert_eq!(
        known(&last),
        list(&[
            (Remove, "playlist delete 3"),
            (PlayNext, "playlist move 3 2"),
            (Play, "playlist jump 3"),
        ])
    );
    same_but_texts(
        &last,
        &decode_at(&recorded!("item_menu_queue_last_fr"), 3),
        &[
            "Enregistrer dans les favoris",
            "Artiste : Ørjan Núñez",
            "Album : Été à Zürich",
            "Genre : No Genre",
            "Plus d'infos",
        ],
    );
}

#[test]
fn the_playing_track_is_neither_played_nor_moved() {
    let menu = decode_at(&recorded!("item_menu_queue_current"), 1);
    assert_eq!(known(&menu), list(&[(Remove, "playlist delete 1")]));
    assert_eq!(menu.entries[0].text, "Delete Favorite");
    assert!(menu.entries[0].opens());
    same_but_texts(
        &menu,
        &decode_at(&recorded!("item_menu_queue_current_fr"), 1),
        &[
            "Supprimer les favoris",
            "Artiste : Ørjan Núñez",
            "Album : Été à Zürich",
            "Genre : No Genre",
            "Plus d'infos",
        ],
    );
}

#[test]
fn a_remote_track_of_the_queue_has_the_same_actions() {
    let first = decode_at(&recorded!("item_menu_queue_remote_first"), 0);
    assert_eq!(first.title.as_deref(), Some("Radio Été 1"));
    assert_eq!(
        known(&first),
        list(&[
            (Remove, "playlist delete 0"),
            (PlayNext, "playlist move 0 1"),
            (Play, "playlist jump 0"),
        ])
    );
    assert_eq!(
        entries(&first),
        [
            "Don't search for title artwork on this station | acts | \
             trackinfo items item_id:0 menu:trackinfo track_id:-93945539832568",
            "Save to Favorites | acts | \
             favorites add title:Radio Été 1 url:http://192.0.2.1/radio1.mp3",
            "More Info | opens | trackinfo items isContextMenu:1 item_id:5 menu:trackinfo \
             track_id:-93945539832568",
        ]
    );
    for (result, index) in [
        (recorded!("item_menu_queue_remote_current"), 1),
        (recorded!("item_menu_queue_remote_last"), 2),
    ] {
        assert_eq!(
            known(&decode_at(&result, index)),
            [
                (Remove, format!("playlist delete {index}")),
                (Play, format!("playlist jump {index}")),
            ]
        );
    }
}

fn args_of(row: &MenuPage, index: usize) -> Vec<String> {
    let mut args = item_menu_args(&row.items[index].menu().unwrap()).unwrap();
    // The parameters follow the order of a JSON object.
    args[4..].sort();
    args
}

#[test]
fn a_row_is_asked_by_its_more_command_with_the_context_menu_flag() {
    let albums = menu_from_slimbrowse(&recorded!("browse_albums"), 0).unwrap();
    let args = args_of(&albums, 0);
    assert_eq!(args[..4], ["albuminfo", "items", "0", "100"]);
    assert!(args.contains(&"menu:1".to_owned()), "{args:?}");
    assert!(args.contains(&"album_id:1".to_owned()), "{args:?}");
    assert!(args.contains(&CONTEXT_MENU.to_owned()), "{args:?}");

    let favorites = menu_from_slimbrowse(&recorded!("browse_favorites"), 0).unwrap();
    let args = args_of(&favorites, 0);
    assert_eq!(args[..4], ["favorites", "items", "0", "100"]);
    assert!(args.contains(&"item_id:88c20cbe.0".to_owned()), "{args:?}");
    assert!(args.contains(&CONTEXT_MENU.to_owned()), "{args:?}");
}

#[test]
fn a_queue_row_is_asked_by_track_and_index() {
    let of = MenuOf::Queued {
        track: -93945539832568,
        index: 7,
    };
    assert_eq!(
        item_menu_args(&of).unwrap(),
        [
            "trackinfo",
            "items",
            "0",
            "100",
            "menu:1",
            "track_id:-93945539832568",
            "context:playlist",
            "playlist_index:7",
            "xmlBrowseInterimCM:1",
        ]
    );
}

#[test]
fn a_row_that_needs_an_input_is_not_asked() {
    let command = MenuCommand {
        cmd: vec!["search".into(), "items".into()],
        params: vec![("search".into(), INPUT.into())],
        ..MenuCommand::default()
    };
    assert_eq!(item_menu_args(&MenuOf::Row(command)), None);
}

#[test]
fn a_row_without_more_has_no_menu() {
    let page = menu_from_slimbrowse(
        &json!({"count": 1, "item_loop": [{"text": "Empty", "style": "itemNoAction"}]}),
        0,
    )
    .unwrap();
    assert!(
        page.items[0]
            .actions
            .iter()
            .all(|(k, _)| *k != ActionKind::More)
    );
    assert_eq!(page.items[0].menu(), None);
}

#[test]
fn an_entry_the_client_cannot_run_is_left_out() {
    let go = json!({"go": {"cmd": ["plugin", "items"]}});
    let menu = decode(&json!({
        "count": 13,
        "item_loop": [
            "not an object",
            {"actions": go},
            {"text": "", "actions": go},
            {"text": "  ", "actions": go},
            {"text": 12, "actions": go},
            {"text": "Search", "input": {"len": 1}, "actions": go},
            {"text": "Typed", "actions": {"go": {"cmd": ["plugin", "__INPUT__"]}}},
            {"text": "Tagged", "actions": {
                "go": {"cmd": ["plugin", "items"], "params": {"q": "__TAGGEDINPUT__"}},
            }},
            {"text": "Choice", "selectedIndex": 1, "choiceStrings": ["Off", "On"],
             "actions": {"do": {"choices": [{"cmd": ["a"]}, {"cmd": ["b"]}]}}},
            {"text": "No action", "actions": {}},
            {"text": "None", "action": "none", "goAction": "none", "actions": go},
            {"text": "No command", "actions": {"go": {"cmd": []}}},
            {"text": "Kept", "actions": go},
        ],
    }));
    assert_eq!(entries(&menu), ["Kept | opens | plugin items"]);
    assert!(menu.known.is_empty());
}

#[test]
fn an_entry_with_a_do_action_acts() {
    let menu = decode(&json!({"item_loop": [
        {"text": "Mix", "actions": {"do": {"cmd": ["plugin", "mix"], "params": {"id": 4}}}},
    ]}));
    assert_eq!(entries(&menu), ["Mix | acts | plugin mix id:4"]);
}

#[test]
fn the_base_action_of_the_menu_serves_its_entries() {
    let menu = decode(&json!({
        "base": {"actions": {
            "go": {"cmd": ["plugin", "items"], "params": {"menu": 1}, "itemsParams": "params"},
        }},
        "item_loop": [
            {"text": "With", "params": {"item_id": "3"}},
            {"text": "Without"},
        ],
    }));
    assert_eq!(
        entries(&menu),
        ["With | opens | plugin items item_id:3 menu:1"]
    );
}

#[test]
fn a_known_action_is_told_by_its_command_not_its_text() {
    let item = |text: &str, cmd: Value| json!({"text": text, "actions": {"go": {"cmd": cmd}}});
    let menu = decode(&json!({"item_loop": [
        item("Play", json!(["plugin", "items"])),
        item("Add to End", json!(["plugin", "play"])),
        item("Remove", json!(["playlist", "clear"])),
        item("Play Next", json!(["plugin", "playlist", "other"])),
        item("Zzz", json!(["plugin", "a", "playlist", "play"])),
        item("Play album", json!(["plugin", "b", "playlist", "play"])),
        {"text": "Play", "actions": {"go": {"cmd": ["playlistcontrol"]}}},
        {"text": "Play", "actions": {"go": {
            "cmd": ["playlistcontrol"], "params": {"cmd": "delete"}}}},
    ]}));
    assert_eq!(known(&menu), list(&[(Play, "plugin a playlist play")]));
    assert_eq!(
        entries(&menu),
        [
            "Play | opens | plugin items",
            "Add to End | acts | plugin play",
            "Remove | acts | playlist clear",
            "Play Next | acts | plugin playlist other",
            "Play album | acts | plugin b playlist play",
            "Play | acts | playlistcontrol",
            "Play | acts | playlistcontrol cmd:delete",
        ]
    );
}

#[test]
fn a_menu_is_cut_at_the_page_size() {
    let item = json!({"text": "Entry", "actions": {"go": {"cmd": ["plugin", "items"]}}});
    let menu = decode(&json!({"count": 500, "item_loop": vec![item; 500]}));
    assert_eq!(menu.entries.len(), MENU_PAGE as usize);
}

#[test]
fn an_empty_answer_is_an_empty_menu() {
    let menu = decode(&json!({"count": 0, "title": "Nothing"}));
    assert!(menu.is_empty());
    assert_eq!(menu.title.as_deref(), Some("Nothing"));
}

#[test]
fn an_answer_that_is_not_a_menu_is_an_error() {
    assert_eq!(
        item_menu_from_slimbrowse(&json!([]), None),
        Err(ModelError::NotAnObject)
    );
    assert_eq!(
        item_menu_from_slimbrowse(&json!({"item_loop": {}}), None),
        Err(ModelError::BadField("item_loop"))
    );
    assert_eq!(
        item_menu_from_slimbrowse(&json!({"networkerror": "timed out", "count": 0}), None),
        Err(ModelError::Refused("timed out".into()))
    );
}

#[test]
fn an_items_command_that_goes_back_acts() {
    let entry = |next: &str| {
        json!({"text": next, "actions": {"go": {
            "cmd": ["trackinfo", "items"], "nextWindow": next}}})
    };
    let menu = decode(&json!({"item_loop": [
        entry("parent"), entry("grandparent"), entry("myMusic")
    ]}));
    assert_eq!(
        entries(&menu),
        [
            "parent | acts | trackinfo items",
            "grandparent | acts | trackinfo items",
            "myMusic | opens | trackinfo items",
        ]
    );
}

#[test]
fn only_the_commands_on_the_asked_index_are_keys_of_a_queued_track() {
    let entry = |cmd: &[&str]| json!({"text": cmd.join(" "), "actions": {"go": {"cmd": cmd}}});
    let result = json!({"item_loop": [
        entry(&["someplugin", "playlist", "play"]),
        entry(&["playlist", "jump", "3"]),
        entry(&["playlist", "jump", "2"]),
        entry(&["playlist", "move", "2", "1"]),
        entry(&["playlist", "delete", "2"]),
        entry(&["playlist", "delete", "x"]),
    ]});
    let menu = decode_at(&result, 2);
    assert_eq!(
        known(&menu),
        list(&[
            (Play, "playlist jump 2"),
            (PlayNext, "playlist move 2 1"),
            (Remove, "playlist delete 2"),
        ])
    );
    assert_eq!(
        entries(&menu),
        [
            "someplugin playlist play | acts | someplugin playlist play",
            "playlist jump 3 | acts | playlist jump 3",
            "playlist delete x | acts | playlist delete x",
        ]
    );
}

#[test]
fn only_the_entry_that_saves_a_favorite_is_told_apart() {
    let saving = |menu: ItemMenu| -> Vec<String> {
        let entries = menu.entries.into_iter();
        entries
            .filter(ItemEntry::saves_favorite)
            .map(|e| e.text)
            .collect()
    };
    let other = decode_at(&recorded!("item_menu_queue_first"), 0);
    assert_eq!(saving(other), ["Save to Favorites"]);
    // Offers "Delete Favorite" instead.
    let saved = decode_at(&recorded!("item_menu_queue_current"), 1);
    assert_eq!(saving(saved), [""; 0]);
}

#[test]
fn a_long_refusal_is_cut_on_a_character() {
    let why = "é€😀".repeat(100);
    assert_eq!(
        item_menu_from_slimbrowse(&json!({"networkerror": why}), None),
        Err(ModelError::Refused(why.chars().take(200).collect()))
    );
}

/// Each action, without the parameters that only name the menu a row comes from.
fn bare(menu: &ItemMenu) -> Vec<(KnownAction, String)> {
    let of = |action| {
        let mut command = menu.known(action)?.clone();
        command.params.retain(|(k, v)| {
            !v.is_empty() && !matches!(&k[..], "menu" | "mode" | "isContextMenu" | "item_id")
        });
        Some((action, line(&command)))
    };
    let all = [Play, PlayNext, AddToEnd, Remove];
    all.into_iter().filter_map(of).collect()
}

#[test]
fn the_actions_known_from_a_row_are_those_of_its_menu() {
    for (page, row, menu) in [
        (
            recorded!("browse_albums"),
            "Bench Album",
            recorded!("item_menu_album"),
        ),
        (
            recorded!("browse_tracks"),
            "Track 1 ",
            recorded!("item_menu_track"),
        ),
        (
            recorded!("browse_playlist_tracks"),
            "Première lueur",
            recorded!("item_menu_track"),
        ),
        (
            recorded!("browse_playlists"),
            "Morning mix",
            recorded!("item_menu_playlist"),
        ),
        (
            recorded!("browse_favorites"),
            "Radio Été",
            recorded!("item_menu_radio"),
        ),
        (
            recorded!("favorites_track"),
            "Clicks",
            recorded!("item_menu_favorite"),
        ),
    ] {
        let page = menu_from_slimbrowse(&page, 0).unwrap();
        let known = page
            .items
            .iter()
            .find(|i| i.text.contains(row))
            .unwrap_or_else(|| panic!("{row} in {page:?}"))
            .known_menu()
            .unwrap();
        // A playlist adds the address of the track, which LMS ignores beside its id.
        let mine: Vec<_> = bare(&known)
            .into_iter()
            .map(|(k, l)| (k, l.split(" url:").next().unwrap_or_default().to_owned()))
            .collect();
        assert_eq!(mine, bare(&decode(&menu)), "{row}");
        assert_eq!(
            known.known(Play).unwrap().next_window.as_deref(),
            Some("nowPlaying")
        );
    }
}

#[test]
fn a_file_of_a_folder_is_acted_on_by_the_base_of_its_page() {
    let page = menu_from_slimbrowse(&recorded!("browse_folder_mixed"), 0).unwrap();
    let folder = page.items[0].known_menu().unwrap();
    assert!(
        line(folder.known(PlayNext).unwrap()).starts_with("playlistcontrol cmd:insert folder_id:")
    );
    let file = page.items[1].known_menu().unwrap();
    let args = |verb: &str| {
        format!(
            "browselibrary playlist {verb} isContextMenu:1 item_id:1.1 \
             menu:browselibrary mode:bmf"
        )
    };
    assert_eq!(
        known(&file),
        [
            (Play, args("play")),
            (PlayNext, args("insert")),
            (AddToEnd, args("add")),
        ]
    );
}

#[test]
fn a_folder_of_favorites_and_a_source_of_radios_have_no_known_actions() {
    let favorites = menu_from_slimbrowse(&recorded!("browse_favorites"), 0).unwrap();
    assert_eq!(favorites.items[2].text, "Stations");
    assert_eq!(favorites.items[2].known_menu(), None);
    let radios = menu_from_slimbrowse(&recorded!("radios"), 0).unwrap();
    assert_eq!(radios.items[0].known_menu(), None);
}

#[test]
fn the_actions_known_in_the_queue_are_those_of_its_menu() {
    for (result, index, playing) in [
        (recorded!("item_menu_queue_first"), 0, true),
        (recorded!("item_menu_queue_current"), 1, true),
        (recorded!("item_menu_queue_last"), 3, true),
        (recorded!("item_menu_queue_remote_first"), 0, false),
        (recorded!("item_menu_queue_remote_current"), 1, false),
        (recorded!("item_menu_queue_remote_last"), 2, false),
    ] {
        let spot = QueueSpot {
            current: 1,
            playing,
        };
        assert_eq!(
            bare(&ItemMenu::queued(index, spot)),
            bare(&decode_at(&result, index)),
            "{index}"
        );
    }
}
