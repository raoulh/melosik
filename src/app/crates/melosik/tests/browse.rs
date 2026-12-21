//! The Browse model fed with SlimBrowse replies recorded from a real server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use melosik_core::{LmsAction, LmsAnswer, LmsReply, MENU_PAGE, MenuCommand, MenuPage, UiCommand};
use melosik_lms::{menu_args, menu_from_slimbrowse};
use melosik_ui::Lang;
use melosik_ui::browse::{Browse, HomeEntry, Outcome, Status, Style};
use serde_json::Value;

fn recorded(text: &str) -> Value {
    let v: Value = serde_json::from_str(text).unwrap();
    v["result"].clone()
}

fn home_menu() -> Value {
    recorded(include_str!("../../melosik-lms/fixtures/menu_home.json"))
}

fn page(result: &Value) -> MenuPage {
    menu_from_slimbrowse(result, 0).unwrap()
}

fn action(cmd: &UiCommand) -> &LmsAction {
    match cmd {
        UiCommand::Lms(request) => &request.action,
        other => panic!("not an LMS request: {other:?}"),
    }
}

fn menu(cmd: &UiCommand) -> (&MenuCommand, u32, u32) {
    match action(cmd) {
        LmsAction::Menu {
            command,
            start,
            count,
            ..
        } => (command, *start, *count),
        other => panic!("not a menu request: {other:?}"),
    }
}

/// The arguments LMS receives for `cmd`.
fn args(cmd: &UiCommand) -> Vec<String> {
    let (command, start, count) = menu(cmd);
    menu_args(command, start, count, None).unwrap()
}

fn reply(b: &mut Browse, cmd: &UiCommand, result: LmsReply) -> bool {
    let UiCommand::Lms(request) = cmd else {
        panic!("not an LMS request: {cmd:?}");
    };
    b.answer(LmsAnswer {
        ticket: request.ticket,
        result: Ok(result),
    })
}

/// Browse entered on `root`, with `favorites` entries behind Favorites.
fn at_home(root: &Value, favorites: u32) -> Browse {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let cmd = b.next_command().unwrap();
    assert_eq!(
        *action(&cmd),
        LmsAction::RootMenu {
            start: 0,
            count: MENU_PAGE
        }
    );
    reply(&mut b, &cmd, LmsReply::Menu(page(root)));
    if let Some(count) = b.next_command() {
        assert_eq!(args(&count)[..4], ["favorites", "items", "0", "1"]);
        let total = MenuPage {
            total: favorites,
            ..MenuPage::default()
        };
        reply(&mut b, &count, LmsReply::Menu(total));
    }
    assert_eq!(b.next_command(), None);
    b
}

#[test]
fn the_home_of_a_real_server() {
    let b = at_home(&home_menu(), 4);
    let home = b.home();
    let rows: Vec<(HomeEntry, &str, &str, bool)> = home
        .iter()
        .map(|r| (r.entry, r.title, r.subtitle.as_str(), r.enabled))
        .collect();
    assert_eq!(
        rows,
        [
            (
                HomeEntry::Library,
                "Library",
                "Albums, artists, genres",
                true
            ),
            (HomeEntry::Radios, "Radios", "Internet radios", true),
            (HomeEntry::Favorites, "Favorites", "4 items", true),
            (HomeEntry::Services, "Services", "Qobuz, Deezer…", true),
            (
                HomeEntry::Search,
                "Search",
                "Tracks, albums, artists",
                false
            ),
        ]
    );
}

#[test]
fn entries_the_server_does_not_offer_are_hidden() {
    let mut root = home_menu();
    let items = root["item_loop"].as_array_mut().unwrap();
    items.retain(|i| !matches!(i["id"].as_str(), Some("favorites" | "opmlmyapps")));
    let b = at_home(&root, 0);
    let entries: Vec<HomeEntry> = b.home().iter().map(|r| r.entry).collect();
    assert_eq!(
        entries,
        [HomeEntry::Library, HomeEntry::Radios, HomeEntry::Search]
    );
}

#[test]
fn albums_open_as_a_grid_and_a_track_plays() {
    let mut b = at_home(&home_menu(), 0);
    assert_eq!(b.open_home(HomeEntry::Library), None);
    let albums = (0..b.total())
        .find(|&i| b.row(i).unwrap().title == "Albums")
        .unwrap();
    let cmd = b.open(albums).unwrap();
    assert_eq!(
        args(&cmd),
        [
            "browselibrary",
            "items",
            "0",
            "100",
            "menu:1",
            "mode:albums"
        ]
    );
    let recorded_albums = recorded(include_str!(
        "../../melosik-lms/fixtures/browse_albums.json"
    ));
    assert!(reply(&mut b, &cmd, LmsReply::Menu(page(&recorded_albums))));
    assert_eq!(b.style(), Style::Grid);
    let album = b.row(0).unwrap();
    assert_eq!(
        (album.title, album.subtitle),
        ("Bench Album", "Melosik Bench")
    );
    assert!(album.opens);

    // The album's tracks: its id comes from the entry, the rest from the page base.
    let cmd = b.open(0).unwrap();
    let asked = args(&cmd);
    assert_eq!(asked[..4], ["browselibrary", "items", "0", "100"]);
    assert!(asked.contains(&"mode:tracks".to_owned()), "{asked:?}");
    assert!(asked.contains(&"album_id:1".to_owned()), "{asked:?}");
    let tracks = recorded(include_str!(
        "../../melosik-lms/fixtures/browse_tracks.json"
    ));
    reply(&mut b, &cmd, LmsReply::Menu(page(&tracks)));
    assert_eq!(b.style(), Style::List);
    assert_eq!(b.total(), 3);
    assert_eq!(b.row(1).unwrap().title, "Track 2 ##");

    // A tap on a track plays it from its place in the album, then shows Now Playing.
    let cmd = b.open(1).unwrap();
    let asked = args(&cmd);
    assert_eq!(asked[0], "playlistcontrol");
    assert!(asked.contains(&"cmd:load".to_owned()), "{asked:?}");
    assert!(asked.contains(&"play_index:1".to_owned()), "{asked:?}");
    assert_eq!(b.take_outcome(), None);
    reply(&mut b, &cmd, LmsReply::Done);
    assert_eq!(
        b.take_outcome(),
        Some(Outcome::Done {
            next_window: Some("nowPlaying".into())
        })
    );
    assert_eq!(b.depth(), 3);
}

/// Off the albums path a track's `go` opens a context menu: a tap must still play it.
#[test]
fn a_tap_on_a_track_plays_it_wherever_it_is_listed() {
    let cases = [
        (
            include_str!("../../melosik-lms/fixtures/browse_tracks_artist.json"),
            vec!["playlistcontrol", "cmd:load", "play_index:0"],
        ),
        (
            include_str!("../../melosik-lms/fixtures/browse_tracks_search.json"),
            vec!["playlistcontrol", "cmd:load", "track_id:4"],
        ),
        (
            include_str!("../../melosik-lms/fixtures/favorites_track.json"),
            vec!["favorites", "playlist", "play", "item_id:4165ab27.0"],
        ),
    ];
    for (text, expected) in cases {
        let mut b = at_home(&home_menu(), 1);
        let cmd = b.open_home(HomeEntry::Favorites).unwrap();
        reply(&mut b, &cmd, LmsReply::Menu(page(&recorded(text))));
        let row = b.row(0).unwrap();
        assert!(!row.opens && row.play, "{expected:?}");
        let cmd = b.open(0).unwrap();
        let asked = args(&cmd);
        assert_eq!(asked[0], expected[0]);
        for arg in &expected[1..] {
            assert!(asked.contains(&(*arg).to_owned()), "{asked:?}");
        }
        assert_eq!(b.depth(), 1, "{asked:?}");
        reply(&mut b, &cmd, LmsReply::Done);
        assert_eq!(
            b.take_outcome(),
            Some(Outcome::Done {
                next_window: Some("nowPlaying".into())
            })
        );
    }
}

/// The root menu's "Turn Off" entry has a `do` and nothing else: a tap runs it in place.
#[test]
fn a_row_with_only_a_do_runs_it() {
    let mut b = at_home(&home_menu(), 1);
    let cmd = b.open_home(HomeEntry::Favorites).unwrap();
    let root = page(&home_menu());
    let index = root
        .items
        .iter()
        .position(|i| i.id.as_deref() == Some("playerpower"))
        .unwrap();
    reply(&mut b, &cmd, LmsReply::Menu(root));
    let index = u32::try_from(index).unwrap();
    let row = b.row(index).unwrap();
    assert!(!row.play);
    let cmd = b.open(index).unwrap();
    assert_eq!(args(&cmd)[..2], ["power", "0"]);
    assert_eq!(b.depth(), 1);
    reply(&mut b, &cmd, LmsReply::Done);
    assert_eq!(b.take_outcome(), Some(Outcome::Done { next_window: None }));
}

#[test]
fn a_radio_level_shorter_than_a_page_is_read_once() {
    let mut b = at_home(&home_menu(), 0);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    assert_eq!(args(&cmd), ["radios", "0", "100", "menu:radio"]);
    let radios = recorded(include_str!("../../melosik-lms/fixtures/radios.json"));
    reply(&mut b, &cmd, LmsReply::Menu(page(&radios)));
    assert_eq!(b.status(), Status::Ready);
    assert_eq!(b.title(), "Radios");
    assert_eq!(b.row(0).unwrap().title, "My Presets");
    assert!(b.row(0).unwrap().cover.is_some());
    b.set_window(0, b.total());
    assert_eq!(b.loaded_pages(), [0]);
    assert_eq!(b.next_command(), None);
}
