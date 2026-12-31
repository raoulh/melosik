#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use melosik_core::{MenuInput, OpenedKind};

mod search;

fn command(cmd: &str, params: &[(&str, &str)], paged: bool) -> MenuCommand {
    MenuCommand {
        cmd: cmd.split(' ').map(String::from).collect(),
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        paged,
        next_window: None,
    }
}

fn entry(id: &str, node: &str, actions: Vec<(ActionKind, MenuCommand)>) -> MenuItem {
    MenuItem {
        id: Some(id.to_owned()),
        text: id.to_owned(),
        node: Some(node.to_owned()),
        actions,
        ..MenuItem::default()
    }
}

fn root(total: u32) -> MenuPage {
    let albums = command("browselibrary items", &[("mode", "albums")], true);
    let items = vec![
        MenuItem {
            is_node: true,
            ..entry("myMusic", "home", vec![])
        },
        entry("myMusicAlbums", "myMusic", vec![(ActionKind::Go, albums)]),
        entry("myMusicGenres", "myMusic", vec![]),
        entry(
            "radios",
            "home",
            vec![(
                ActionKind::Go,
                command("radios", &[("menu", "radio")], true),
            )],
        ),
        entry(
            "favorites",
            "home",
            vec![(ActionKind::Go, command("favorites items", &[], true))],
        ),
        MenuItem {
            input: Some(MenuInput::default()),
            ..entry("globalSearch", "home", vec![])
        },
        entry(
            "playerpower",
            "settings",
            vec![(ActionKind::Do, command("power 0", &[], false))],
        ),
    ];
    MenuPage {
        title: None,
        offset: 0,
        total,
        items,
    }
}

fn track(i: u32) -> MenuItem {
    let mut play = command("playlistcontrol", &[("cmd", "load")], false);
    play.next_window = Some("nowPlaying".into());
    MenuItem {
        text: format!("Track {i}\nArtist {i}"),
        icon: Some(CoverRef::Artwork(format!("{i}"))),
        actions: vec![
            (ActionKind::Go, command("trackinfo items", &[], true)),
            (ActionKind::Play, play),
            (
                ActionKind::Add,
                command("playlistcontrol", &[("cmd", "add")], false),
            ),
        ],
        ..MenuItem::default()
    }
}

fn page(offset: u32, total: u32) -> MenuPage {
    let end = total.min(offset + MENU_PAGE);
    MenuPage {
        title: None,
        offset,
        total,
        items: (offset..end).map(track).collect(),
    }
}

fn ticket(cmd: &UiCommand) -> Ticket {
    match cmd {
        UiCommand::Lms(request) => request.ticket,
        other => panic!("not an LMS request: {other:?}"),
    }
}

fn action_of(cmd: &UiCommand) -> &LmsAction {
    match cmd {
        UiCommand::Lms(request) => &request.action,
        other => panic!("not an LMS request: {other:?}"),
    }
}

/// `(start, count)` of a paged request, and its command's first word.
fn asked(cmd: &UiCommand) -> (String, u32, u32) {
    match action_of(cmd) {
        LmsAction::RootMenu { start, count } => ("menu".into(), *start, *count),
        LmsAction::Menu {
            command,
            start,
            count,
            ..
        } => (command.cmd[0].clone(), *start, *count),
        other => panic!("not a menu request: {other:?}"),
    }
}

fn answer(b: &mut Browse, cmd: &UiCommand, result: Result<LmsReply, LmsFailure>) -> bool {
    b.answer(LmsAnswer {
        ticket: ticket(cmd),
        result,
    })
}

fn menu_answer(b: &mut Browse, cmd: &UiCommand, page: MenuPage) -> bool {
    answer(b, cmd, Ok(LmsReply::Menu(page)))
}

/// Browse entered, its root menu read and the Favorites count answered with `favorites`.
fn at_home(favorites: u32) -> Browse {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let cmd = b.next_command().unwrap();
    assert_eq!(asked(&cmd), ("menu".into(), 0, MENU_PAGE));
    assert!(menu_answer(&mut b, &cmd, root(7)));
    let count = b.next_command().unwrap();
    assert_eq!(asked(&count), ("favorites".into(), 0, 1));
    menu_answer(&mut b, &count, page(0, favorites));
    assert_eq!(b.next_command(), None);
    b
}

/// The Radios level opened and its first page answered, out of `total` entries.
fn in_radios(total: u32) -> Browse {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    assert_eq!(asked(&cmd), ("radios".into(), 0, MENU_PAGE));
    menu_answer(&mut b, &cmd, page(0, total));
    b
}

#[test]
fn the_home_shows_what_the_server_offers() {
    let b = at_home(12);
    let home = b.home();
    let entries: Vec<HomeEntry> = home.iter().map(|r| r.entry).collect();
    assert_eq!(
        entries,
        [
            HomeEntry::Library,
            HomeEntry::Radios,
            HomeEntry::Favorites,
            HomeEntry::Search
        ]
    );
    assert_eq!(home[0].title, "Library");
    assert_eq!(home[0].subtitle, "Albums, artists, genres");
    assert_eq!(home[2].subtitle, "12 items");
    assert!(home[2].enabled);
    assert!(home[3].enabled);
    assert_eq!(b.status(), Status::Ready);
    assert_eq!(b.title(), "Browse");
    assert_eq!(b.depth(), 0);
    assert_eq!(b.style(), Style::List);
    assert_eq!(b.total(), 0);
    assert_eq!(b.row(0), None);
    assert!(b.loaded_pages().is_empty());
}

#[test]
fn the_home_is_french_in_french() {
    let mut b = Browse::new(Lang::Fr);
    b.enter();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, root(7));
    let count = b.next_command().unwrap();
    menu_answer(&mut b, &count, page(0, 1));
    let home = b.home();
    assert_eq!(home[0].title, "Bibliothèque");
    assert_eq!(home[2].subtitle, "1 élément");
    assert_eq!(b.title(), "Parcourir");
}

#[test]
fn nothing_is_asked_outside_browse() {
    let mut b = Browse::new(Lang::En);
    assert_eq!(b.next_command(), None);
    b.enter();
    let cmd = b.next_command().unwrap();
    b.leave();
    menu_answer(&mut b, &cmd, root(7));
    assert_eq!(b.next_command(), None);
}

#[test]
fn the_root_menu_is_read_by_pages() {
    let mut b = Browse::new(Lang::En);
    assert_eq!(b.status(), Status::Loading);
    b.enter();
    let first = b.next_command().unwrap();
    menu_answer(&mut b, &first, page(0, 150));
    let second = b.next_command().unwrap();
    assert_eq!(asked(&second), ("menu".into(), MENU_PAGE, MENU_PAGE));
    menu_answer(&mut b, &second, root(150));
    // Favorites came with the second page: its count is asked next.
    let count = b.next_command().unwrap();
    assert_eq!(asked(&count).0, "favorites");
}

#[test]
fn an_empty_root_page_ends_the_root_menu() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let first = b.next_command().unwrap();
    menu_answer(
        &mut b,
        &first,
        MenuPage {
            total: 300,
            ..MenuPage::default()
        },
    );
    // No Favorites entry: no count either.
    assert_eq!(b.next_command(), None);
    assert!(b.home().is_empty());
    assert_eq!(b.status(), Status::Empty);
}

#[test]
fn entering_again_reads_the_root_menu_again() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let first = b.next_command().unwrap();
    menu_answer(&mut b, &first, root(150));
    let second = b.next_command().unwrap();
    b.enter();
    // The second page belongs to the read before `enter`.
    assert!(!menu_answer(&mut b, &second, page(100, 150)));
    let again = b.next_command().unwrap();
    assert_eq!(asked(&again), ("menu".into(), 0, MENU_PAGE));
    // The entries already read stay on screen until the new ones come.
    assert_eq!(b.home().len(), 4);
}

#[test]
fn another_server_shows_nothing_of_the_one_left() {
    let mut b = at_home(12);
    assert!(!b.home().is_empty());
    b.forget_server();
    assert!(b.home().is_empty());
    b.enter();
    assert!(b.home().is_empty(), "not before it is read again");

    let mut b = in_radios(300);
    b.forget_server();
    assert_eq!(b.depth(), 0);

    let mut b = picking(vec![track(0)]);
    let late = b.open_home(HomeEntry::Radios).unwrap();
    b.forget_server();
    assert!(!menu_answer(&mut b, &late, page(0, 1)));
    let enabled: Vec<_> = b
        .home()
        .iter()
        .filter(|r| r.enabled)
        .map(|r| r.entry)
        .collect();
    assert_eq!(enabled, [HomeEntry::BuiltIn]);
}

#[test]
fn a_go_entry_opens_a_level_read_by_pages() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    assert_eq!(b.status(), Status::Loading);
    assert_eq!(b.title(), "Radios");
    assert_eq!(b.depth(), 1);
    assert_eq!(b.style(), Style::List);
    assert!(menu_answer(&mut b, &cmd, page(0, 250)));
    assert_eq!(b.status(), Status::Ready);
    assert_eq!(b.total(), 250);
    let row = b.row(0).unwrap();
    assert_eq!((row.title, row.subtitle), ("Track 0", "Artist 0"));
    assert_eq!(row.cover, Some(&CoverRef::Artwork("0".into())));
    assert!(row.opens && row.play && row.add);
    assert!(b.row(99).is_some());
    // Not loaded yet: a placeholder.
    assert_eq!(b.row(100), None);
    assert_eq!(b.next_command(), None);

    b.set_window(90, 8);
    let second = b.next_command().unwrap();
    assert_eq!(asked(&second), ("radios".into(), MENU_PAGE, MENU_PAGE));
    assert_eq!(b.next_command(), None);
    menu_answer(&mut b, &second, page(100, 250));
    assert_eq!(b.row(100).unwrap().title, "Track 100");

    // The last page is partial.
    b.set_window(242, 8);
    let last = b.next_command().unwrap();
    assert_eq!(asked(&last), ("radios".into(), 200, MENU_PAGE));
    menu_answer(&mut b, &last, page(200, 250));
    assert_eq!(b.row(249).unwrap().title, "Track 249");
    assert_eq!(b.row(250), None);
    assert_eq!(b.next_command(), None);
    assert_eq!(b.loaded_pages(), [0, 1, 2]);

    // Back at the top, a page away from the window is dropped.
    b.set_window(0, 8);
    assert_eq!(b.loaded_pages(), [0, 1]);
    assert_eq!(b.next_command(), None);
}

#[test]
fn a_window_moved_before_the_first_answer_reads_its_page() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    answer(&mut b, &cmd, Err(LmsFailure::NotConnected));
    b.retry();
    b.set_window(300, 8);
    let cmd = b.next_command().unwrap();
    assert_eq!(asked(&cmd), ("radios".into(), 200, MENU_PAGE));
}

#[test]
fn an_empty_level_says_so() {
    let mut b = in_radios(0);
    assert_eq!(b.status(), Status::Empty);
    assert_eq!(b.total(), 0);
    assert_eq!(b.next_command(), None);
}

#[test]
fn a_level_that_shrank_drops_its_pages_past_the_end() {
    let mut b = in_radios(250);
    b.set_window(150, 8);
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(100, 90));
    assert_eq!(b.loaded_pages(), [0]);
    assert_eq!(b.total(), 90);
    assert_eq!(b.next_command(), None);
}

#[test]
fn a_library_node_lists_its_children_without_asking() {
    let mut b = at_home(3);
    assert_eq!(b.open_home(HomeEntry::Library), None);
    assert_eq!(b.title(), "Library");
    assert_eq!(b.total(), 2);
    assert_eq!(b.row(0).unwrap().title, "myMusicAlbums");
    assert!(b.row(0).unwrap().opens);
    assert!(!b.row(1).unwrap().opens);
    assert_eq!(b.next_command(), None);
    b.set_window(0, 8);
    assert_eq!(b.loaded_pages(), [0]);

    // Albums open as a grid before any cover is read; the header toggles it.
    let cmd = b.open(0).unwrap();
    assert_eq!(asked(&cmd), ("browselibrary".into(), 0, MENU_PAGE));
    assert_eq!(b.title(), "myMusicAlbums");
    assert!(b.can_toggle());
    assert_eq!(b.style(), Style::Grid);
    menu_answer(&mut b, &cmd, page(0, 30));
    assert!(b.can_toggle());
    assert_eq!(b.style(), Style::Grid);
    b.toggle_style();
    assert_eq!(b.style(), Style::List);
    b.toggle_style();
    assert_eq!(b.style(), Style::Grid);
    assert!(b.back());
    assert!(b.back());
    assert!(!b.back());
    assert!(!b.can_toggle());
    b.toggle_style();
    assert_eq!(b.style(), Style::List);
}

#[test]
fn the_last_toggle_carries_to_the_next_levels_with_covers() {
    let mut b = at_home(3);
    b.open_home(HomeEntry::Library);
    let cmd = b.open(0).unwrap();
    menu_answer(&mut b, &cmd, page(0, 30));
    b.toggle_style();
    assert_eq!(b.style(), Style::List);
    // The next albums level opens as the list chosen, not as its own grid.
    b.back();
    let cmd = b.open(0).unwrap();
    menu_answer(&mut b, &cmd, page(0, 30));
    assert_eq!(b.style(), Style::List);
    // A level of tracks opened after a switch to grid shows the grid too.
    b.toggle_style();
    let cmd = b.open(0).unwrap();
    assert_eq!(asked(&cmd), ("trackinfo".into(), 0, MENU_PAGE));
    menu_answer(&mut b, &cmd, page(0, 5));
    assert_eq!(b.style(), Style::Grid);
    // Leaving Browse keeps the choice for the session.
    b.leave();
    b.enter();
    assert_eq!(b.choice, Some(Style::Grid));
}

#[test]
fn a_level_without_covers_has_no_toggle() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut bare = page(0, 3);
    for item in &mut bare.items {
        item.icon = None;
    }
    menu_answer(&mut b, &cmd, bare);
    assert!(!b.can_toggle());
    b.toggle_style();
    assert_eq!(b.style(), Style::List);
    assert_eq!(b.choice, None);
}

#[test]
fn an_empty_node_is_an_empty_level() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let cmd = b.next_command().unwrap();
    let mut menu = root(1);
    menu.items.truncate(1);
    menu_answer(&mut b, &cmd, menu);
    assert_eq!(b.open_home(HomeEntry::Library), None);
    assert_eq!(b.status(), Status::Empty);
}

#[test]
fn an_input_that_is_no_search_does_nothing() {
    let mut b = at_home(3);
    assert_eq!(b.open_home(HomeEntry::Services), None);
    assert_eq!(b.depth(), 0);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut answered = page(0, 2);
    answered.items[1].input = Some(MenuInput::default());
    menu_answer(&mut b, &cmd, answered);
    assert!(!b.row(1).unwrap().opens);
    assert_eq!(b.open(1), None);
    assert_eq!(b.open(7), None);
    assert_eq!(b.play(7), None);
}

#[test]
fn play_runs_the_entry_action_and_reports_its_outcome() {
    let mut b = in_radios(5);
    let cmd = b.play(2).unwrap();
    let LmsAction::Menu { command, .. } = action_of(&cmd) else {
        panic!()
    };
    assert_eq!(command.cmd, ["playlistcontrol"]);
    assert_eq!(command.params, [("cmd".to_owned(), "load".to_owned())]);
    assert_eq!(b.take_outcome(), None);
    assert!(answer(&mut b, &cmd, Ok(LmsReply::Done)));
    assert_eq!(
        b.take_outcome(),
        Some(Outcome::Done {
            next_window: Some("nowPlaying".into())
        })
    );
    assert_eq!(b.take_outcome(), None);

    let cmd = b.add(2).unwrap();
    answer(&mut b, &cmd, Err(LmsFailure::Expired));
    assert_eq!(
        b.take_outcome(),
        Some(Outcome::Failed {
            action: ActionKind::Add,
            failure: LmsFailure::Expired
        })
    );
}

#[test]
fn a_go_that_is_not_paged_is_run() {
    let mut b = in_radios(5);
    let cmd = b.open_home(HomeEntry::Favorites).unwrap();
    let mut answered = page(0, 1);
    answered.items[0].actions[0].1.paged = false;
    menu_answer(&mut b, &cmd, answered);
    let depth = b.depth();
    let run = b.open(0).unwrap();
    assert_eq!(b.depth(), depth);
    answer(&mut b, &run, Ok(LmsReply::Done));
    assert_eq!(b.take_outcome(), Some(Outcome::Done { next_window: None }));
}

#[test]
fn a_do_entry_is_run() {
    let mut b = in_radios(1);
    let cmd = b.open(0).unwrap();
    let mut answered = page(0, 1);
    answered.items[0].actions = vec![(ActionKind::Do, command("power 0", &[], false))];
    menu_answer(&mut b, &cmd, answered);
    assert!(!b.row(0).unwrap().play);
    assert_eq!(b.play(0), None);
    let run = b.open(0).unwrap();
    assert_eq!(
        action_of(&run),
        &menu(&command("power 0", &[], false), &Words::default(), 0, 0)
    );
}

#[test]
fn an_answer_to_an_older_request_is_dropped() {
    let mut b = at_home(3);
    let radios = b.open_home(HomeEntry::Radios).unwrap();
    assert!(b.back());
    let favorites = b.open_home(HomeEntry::Favorites).unwrap();
    assert!(!menu_answer(&mut b, &radios, page(0, 40)));
    assert_eq!(b.status(), Status::Loading);
    assert!(menu_answer(&mut b, &favorites, page(0, 3)));
    assert_eq!(b.total(), 3);
    // Answered twice: the second is no longer awaited.
    assert!(!menu_answer(&mut b, &favorites, page(0, 3)));
}

#[test]
fn a_page_of_a_level_left_is_dropped() {
    let mut b = in_radios(250);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    assert!(b.back());
    // The latest request, but its level is gone.
    assert!(!menu_answer(&mut b, &second, page(100, 250)));
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    assert!(!menu_answer(&mut b, &second, page(100, 250)));
    assert_eq!(b.status(), Status::Loading);
    menu_answer(&mut b, &cmd, page(0, 250));
    assert_eq!(b.loaded_pages(), [0]);
}

#[test]
fn back_asks_the_missing_pages_without_waiting_for_the_level_left() {
    let mut b = in_radios(250);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    // The request of the level opened replaces the page in flight.
    let child = b.open(150 - 100).unwrap();
    assert!(!menu_answer(&mut b, &second, page(100, 250)));
    assert_eq!(b.next_command(), None);
    assert!(b.back());
    let again = b.next_command().unwrap();
    assert_eq!(asked(&again), ("radios".into(), 100, MENU_PAGE));
    assert!(!menu_answer(&mut b, &child, page(0, 30)));
    assert!(menu_answer(&mut b, &again, page(100, 250)));
    assert_eq!(b.loaded_pages(), [0, 1]);
}

/// A play tapped just before back still reports its outcome.
#[test]
fn back_keeps_the_action_in_flight() {
    let mut b = in_radios(1);
    let cmd = b.open(0).unwrap();
    let mut stations = page(0, 1);
    stations.items[0].actions = vec![(ActionKind::Do, command("power 0", &[], false))];
    menu_answer(&mut b, &cmd, stations);
    let run = b.open(0).unwrap();
    assert!(b.back());
    assert!(answer(&mut b, &run, Err(LmsFailure::Busy)));
    assert!(matches!(b.take_outcome(), Some(Outcome::Failed { .. })));
}

#[test]
fn a_page_far_from_the_window_is_not_kept() {
    let mut b = in_radios(500);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    b.set_window(450, 8);
    menu_answer(&mut b, &second, page(100, 500));
    assert!(b.loaded_pages().is_empty());
    let cmd = b.next_command().unwrap();
    assert_eq!(asked(&cmd), ("radios".into(), 400, MENU_PAGE));
    menu_answer(&mut b, &cmd, page(400, 500));
    // Read again on the way back.
    b.set_window(0, 8);
    let cmd = b.next_command().unwrap();
    assert_eq!(asked(&cmd), ("radios".into(), 0, MENU_PAGE));
}

#[test]
fn a_page_of_a_lower_level_is_kept_without_redraw() {
    let mut b = in_radios(250);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    // A level opened without a request keeps the page in flight the latest.
    let cmd = b.open_home(HomeEntry::Library);
    assert_eq!(cmd, None);
    assert!(!menu_answer(&mut b, &second, page(100, 250)));
    assert!(b.back());
    assert_eq!(b.loaded_pages(), [0, 1]);
}

#[test]
fn a_failure_without_rows_is_shown_until_retry() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    assert!(answer(&mut b, &cmd, Err(LmsFailure::Failed("boom".into()))));
    assert_eq!(b.status(), Status::Error(LmsFailure::Failed("boom".into())));
    assert_eq!(b.next_command(), None);
    b.retry();
    let again = b.next_command().unwrap();
    assert_eq!(asked(&again), ("radios".into(), 0, MENU_PAGE));
    assert!(answer(&mut b, &again, Ok(LmsReply::Done)));
    assert_eq!(
        b.status(),
        Status::Error(LmsFailure::Failed("not a menu".into()))
    );
}

#[test]
fn a_failure_over_rows_keeps_them() {
    let mut b = in_radios(250);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    answer(&mut b, &second, Err(LmsFailure::Busy));
    assert_eq!(b.status(), Status::Ready);
    assert_eq!(b.failure(), Some(&LmsFailure::Busy));
    assert_eq!(b.next_command(), None);
    // Scrolling on asks again.
    b.set_window(250, 8);
    assert_eq!(b.failure(), None);
    assert!(b.next_command().is_some());
}

#[test]
fn a_root_failure_is_shown_at_the_home() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let cmd = b.next_command().unwrap();
    answer(&mut b, &cmd, Err(LmsFailure::NotConnected));
    assert_eq!(b.status(), Status::Error(LmsFailure::NotConnected));
    assert_eq!(b.failure(), Some(&LmsFailure::NotConnected));
    assert_eq!(b.next_command(), None);
    // The controller connecting again asks again.
    let connected = UiUpdate::Connection(ConnectionState::Connected {
        version: "9".into(),
    });
    assert!(b.apply(&connected));
    assert!(b.next_command().is_some());
    // Nothing failed: nothing to ask again.
    assert!(!b.apply(&connected));
}

#[test]
fn a_root_failure_is_forgotten_with_the_page() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let cmd = b.next_command().unwrap();
    answer(&mut b, &cmd, Err(LmsFailure::NotConnected));
    b.leave();
    let connected = UiUpdate::Connection(ConnectionState::Connected {
        version: "9".into(),
    });
    assert!(!b.apply(&connected));
    assert_eq!(b.next_command(), None);
    b.enter();
    assert!(b.next_command().is_some());
}

#[test]
fn a_failed_count_leaves_the_subtitle_empty() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, root(7));
    let count = b.next_command().unwrap();
    answer(&mut b, &count, Err(LmsFailure::Expired));
    assert_eq!(b.home()[2].subtitle, "");
    assert_eq!(b.next_command(), None);
    b.retry();
    assert_eq!(asked(&b.next_command().unwrap()).0, "favorites");
}

#[test]
fn a_count_given_up_for_the_keyboard_is_asked_again() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, root(7));
    let count = b.next_command().unwrap();
    b.set_typing(true);
    assert_eq!(b.take_left(), Some(UiCommand::Drop(ticket(&count))));
    assert_eq!(b.next_command(), None);
    b.set_typing(false);
    let again = b.next_command().expect("the count");
    assert_eq!(asked(&again), ("favorites".into(), 0, 1));
    menu_answer(&mut b, &again, page(0, 4));
    assert!(!b.home()[2].subtitle.is_empty());
}

#[test]
fn a_full_queue_is_a_busy_failure() {
    let mut b = at_home(3);
    b.open_home(HomeEntry::Radios).unwrap();
    b.refused();
    assert_eq!(b.status(), Status::Error(LmsFailure::Busy));
    b.refused();
    let cmd = b.play(0);
    assert_eq!(cmd, None);
}

#[test]
fn the_network_banner_keeps_the_rows() {
    let mut b = in_radios(250);
    assert!(b.apply(&UiUpdate::Network(false)));
    assert!(!b.apply(&UiUpdate::Network(false)));
    assert!(b.network_banner());
    assert_eq!(b.status(), Status::Ready);
    b.set_window(150, 8);
    assert_eq!(b.next_command(), None);
    assert!(b.apply(&UiUpdate::Network(true)));
    assert!(!b.network_banner());
    assert!(b.next_command().is_some());
    assert!(!b.apply(&UiUpdate::Volume(3)));
}

#[test]
fn services_show_their_hint() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    // At the home there is no level to page.
    b.set_window(400, 8);
    let cmd = b.next_command().unwrap();
    let mut menu = root(8);
    menu.items.push(entry(
        "opmlmyapps",
        "home",
        vec![(ActionKind::Go, command("myapps items", &[], true))],
    ));
    menu_answer(&mut b, &cmd, menu);
    let services = b
        .home()
        .into_iter()
        .find(|r| r.entry == HomeEntry::Services)
        .unwrap();
    assert_eq!(services.title, "Services");
    assert_eq!(services.subtitle, "Qobuz, Deezer…");
}

#[test]
fn a_node_scrolled_keeps_its_children() {
    let mut b = at_home(3);
    b.open_home(HomeEntry::Library);
    b.set_window(400, 8);
    assert_eq!(b.loaded_pages(), [0]);
    assert_eq!(b.next_command(), None);
}

#[test]
fn a_failed_page_of_a_level_left_is_dropped() {
    let mut b = in_radios(250);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    assert!(b.back());
    answer(&mut b, &second, Err(LmsFailure::Expired));
    assert_eq!(b.failure(), None);
    assert_eq!(b.status(), Status::Ready);
}

#[test]
fn a_refused_play_is_a_failed_outcome() {
    let mut b = in_radios(5);
    b.play(0).unwrap();
    b.refused();
    assert_eq!(
        b.take_outcome(),
        Some(Outcome::Failed {
            action: ActionKind::Play,
            failure: LmsFailure::Busy
        })
    );
    assert_eq!(b.take_outcome(), None);
}

/// A page as the model gets it when the parser skipped some entries or the server was short.
fn page_of(offset: u32, total: u32, items: impl Iterator<Item = u32>) -> MenuPage {
    MenuPage {
        title: None,
        offset,
        total,
        items: items.map(track).collect(),
    }
}

#[test]
fn a_track_plays_on_a_tap_instead_of_opening_its_go() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut tracks = page(0, 3);
    tracks.items[1].track = true;
    menu_answer(&mut b, &cmd, tracks);
    assert!(b.row(0).unwrap().opens);
    let row = b.row(1).unwrap();
    assert!(!row.opens && row.play);
    let cmd = b.open(1).unwrap();
    assert_eq!(asked(&cmd).0, "playlistcontrol");
    assert_eq!(b.depth(), 1);
    // Without a play action, the track's go is all there is.
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut tracks = page(0, 3);
    tracks.items[1].track = true;
    tracks.items[1]
        .actions
        .retain(|(k, _)| *k == ActionKind::Go);
    menu_answer(&mut b, &cmd, tracks);
    assert!(b.row(1).unwrap().opens);
    let cmd = b.open(1).unwrap();
    assert_eq!(asked(&cmd).0, "trackinfo");
    assert_eq!(b.depth(), 2);
}

#[test]
fn an_unreadable_entry_is_unavailable_and_the_rows_after_it_keep_their_place() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut first = page(0, 250);
    first.items[40] = MenuItem {
        unreadable: true,
        ..MenuItem::default()
    };
    menu_answer(&mut b, &cmd, first);
    assert_eq!(b.row(39).unwrap().title, "Track 39");
    assert_eq!(b.row(41).unwrap().title, "Track 41");
    assert_eq!(b.row(99).unwrap().title, "Track 99");
    let bad = b.row(40).unwrap();
    assert!(!bad.available && !bad.opens && !bad.play && !bad.add);
    assert_eq!(bad.title, "Unavailable");
    assert_eq!(b.open(40), None);
    assert_eq!(b.play(40), None);
    assert_eq!(b.add(40), None);
    // The next page is still its own: its rows do not move up to fill the gap.
    assert_eq!(b.row(100), None);
    b.set_window(90, 8);
    let second = b.next_command().unwrap();
    assert_eq!(asked(&second), ("radios".into(), MENU_PAGE, MENU_PAGE));
    menu_answer(&mut b, &second, page(100, 250));
    assert_eq!(b.row(100).unwrap().title, "Track 100");
    // Every page asked is answered: none is asked again.
    assert_eq!(b.next_command(), None);
}

#[test]
fn a_short_page_that_is_not_the_last_is_answered() {
    let mut b = in_radios(300);
    b.set_window(100, 8);
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page_of(100, 300, 100..150));
    assert_eq!(b.row(149).unwrap().title, "Track 149");
    assert!(!b.row(150).unwrap().available);
    assert!(!b.row(199).unwrap().available);
    assert_eq!(b.row(200), None);
    assert_eq!(b.total(), 300);
    assert_eq!(b.next_command(), None);
    b.set_window(200, 8);
    let last = b.next_command().unwrap();
    assert_eq!(asked(&last), ("radios".into(), 200, MENU_PAGE));
}

#[test]
fn an_empty_page_in_the_middle_is_answered() {
    let mut b = in_radios(300);
    b.set_window(100, 8);
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page_of(100, 300, 0..0));
    assert!(!b.row(100).unwrap().available);
    assert_eq!(b.status(), Status::Ready);
    assert_eq!(b.next_command(), None);
    assert_eq!(b.row(300), None);
}

#[test]
fn a_page_longer_than_the_bound_is_cut() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    menu_answer(&mut b, &cmd, page_of(0, 250, 0..130));
    assert_eq!(b.row(99).unwrap().title, "Track 99");
    // Row 100 belongs to the next page, not to the surplus of the first.
    assert_eq!(b.row(100), None);
}

#[test]
fn a_page_is_filed_where_the_reply_says_it_starts() {
    let mut b = in_radios(300);
    b.set_window(100, 8);
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(200, 300));
    assert_eq!(b.row(200).unwrap().title, "Track 200");
    // What was asked was not served: answered, not asked again.
    assert!(!b.row(100).unwrap().available);
    assert_eq!(b.next_command(), None);
}

#[test]
fn a_play_tapped_before_leaving_does_not_come_back() {
    let mut b = in_radios(5);
    let cmd = b.play(0).unwrap();
    b.leave();
    assert!(!answer(&mut b, &cmd, Ok(LmsReply::Done)));
    b.enter();
    assert_eq!(b.take_outcome(), None);

    // An outcome nobody took is not kept across a visit either.
    let mut b = in_radios(5);
    let cmd = b.play(0).unwrap();
    answer(&mut b, &cmd, Ok(LmsReply::Done));
    b.leave();
    b.enter();
    assert_eq!(b.take_outcome(), None);
}

#[test]
fn the_root_menu_is_read_up_to_a_bound() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    let mut asked_pages = 0;
    while let Some(cmd) = b.next_command() {
        let (_, start, _) = asked(&cmd);
        asked_pages += 1;
        assert!(asked_pages <= 20, "the root menu is read without end");
        menu_answer(
            &mut b,
            &cmd,
            page_of(start, u32::MAX, start..start + MENU_PAGE),
        );
    }
    assert_eq!(asked_pages, ROOT_PAGES);
    assert_eq!(b.status(), Status::Empty);
}

#[test]
fn the_entry_whose_action_is_out_is_marked_until_the_answer() {
    let mut b = in_radios(5);
    assert_eq!(b.waiting(), None);
    for result in [Ok(LmsReply::Done), Err(LmsFailure::Expired)] {
        let cmd = b.play(2).unwrap();
        assert_eq!(b.waiting(), Some(2));
        answer(&mut b, &cmd, result);
        assert_eq!(b.waiting(), None);
    }
    b.add(3).unwrap();
    assert_eq!(b.waiting(), Some(3));
    b.refused();
    assert_eq!(b.waiting(), None);
}

#[test]
fn a_press_that_asks_nothing_leaves_the_mark_where_it_is() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut rows = page(0, 5);
    rows.items[3].actions.clear();
    menu_answer(&mut b, &cmd, rows);
    let cmd = b.play(2).unwrap();
    assert_eq!(b.open(3), None);
    assert_eq!(b.waiting(), Some(2));
    answer(&mut b, &cmd, Ok(LmsReply::Done));
    assert_eq!(b.waiting(), None);
}

#[test]
fn the_mark_of_an_action_does_not_follow_to_another_level() {
    let mut b = in_radios(5);
    b.play(2).unwrap();
    b.back();
    assert_eq!(b.waiting(), None);
}

fn picked_by(text: &str, url: Option<&str>) -> MenuItem {
    MenuItem {
        text: text.to_owned(),
        url: url.map(str::to_owned),
        actions: vec![
            (ActionKind::Go, command("browselibrary items", &[], true)),
            (ActionKind::Play, command("playlistcontrol", &[], false)),
        ],
        ..MenuItem::default()
    }
}

/// The picker at its home with the root menu read, then in Albums with `items`.
fn picking(items: Vec<MenuItem>) -> Browse {
    let mut b = Browse::picker(Lang::En);
    b.enter();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, root(7));
    assert_eq!(b.next_command(), None, "the favorites are not counted");
    let cmd = b.open_home(HomeEntry::Albums).unwrap();
    let UiCommand::Lms(request) = &cmd else {
        panic!("not an LMS request: {cmd:?}");
    };
    assert_eq!(request.ticket.lane, Lane::Pick);
    let page = MenuPage {
        title: None,
        offset: 0,
        total: items.len() as u32,
        items,
    };
    menu_answer(&mut b, &cmd, page);
    b
}

#[test]
fn the_picker_home_shows_every_source_even_without_a_server() {
    let enabled = |b: &Browse| -> Vec<(HomeEntry, bool)> {
        b.home().iter().map(|r| (r.entry, r.enabled)).collect()
    };
    let mut b = Browse::picker(Lang::En);
    assert_eq!(b.status(), Status::Ready);
    assert_eq!(b.title(), "Pick a source");
    let alone = HomeEntry::SOURCES.map(|e| (e, e == HomeEntry::BuiltIn));
    assert_eq!(enabled(&b), alone);
    assert_eq!(b.home()[0].title, "Built-in sound");
    assert_eq!(b.home()[0].subtitle, "Built-in, works without network");
    assert_eq!(b.home()[1].title, "Current playlist");
    assert_eq!(b.home()[1].subtitle, "Whatever is queued when it rings");
    assert_eq!(b.home()[2].subtitle, "");
    assert_eq!(b.open_home(HomeEntry::BuiltIn), None);
    assert_eq!(b.open_home(HomeEntry::CurrentPlaylist), None);
    assert_eq!(b.open_home(HomeEntry::Radios), None);
    assert_eq!(b.depth(), 0);
    b.enter();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, root(7));
    // The test menu has neither saved playlists nor music folders.
    let has = [
        HomeEntry::BuiltIn,
        HomeEntry::CurrentPlaylist,
        HomeEntry::Favorites,
        HomeEntry::Radios,
        HomeEntry::Albums,
    ];
    let served = HomeEntry::SOURCES.map(|e| (e, has.contains(&e)));
    assert_eq!(enabled(&b), served);
    assert_eq!(b.open_home(HomeEntry::CurrentPlaylist), None);
    // The menu stays in memory: it does not tell that the server still answers.
    let lost = UiUpdate::Connection(ConnectionState::Disconnected);
    let back = UiUpdate::Connection(ConnectionState::Connected {
        version: "9.1.2".into(),
    });
    for (gone, again) in [
        (UiUpdate::Network(false), UiUpdate::Network(true)),
        (lost, back),
    ] {
        assert!(b.apply(&gone));
        assert!(!b.apply(&gone));
        assert_eq!(enabled(&b), alone, "{gone:?}");
        assert_eq!(b.home()[1].subtitle, "Server required");
        assert!(b.apply(&again));
        assert_eq!(enabled(&b), served);
        assert_eq!(b.home()[1].subtitle, "Whatever is queued when it rings");
    }
    assert_eq!(HomeEntry::Playlists.node(), Some("myMusicPlaylists"));
    assert_eq!(HomeEntry::Folders.node(), Some("myMusicMusicFolder"));
}

#[test]
fn a_tap_picks_what_has_a_url_and_opens_the_rest() {
    let longest = "u".repeat(MAX_ALARM_URL);
    let too_long = "u".repeat(MAX_ALARM_URL + 1);
    let mut b = picking(vec![
        picked_by("Album\nArtist", Some("db:album.title=Album")),
        picked_by("Album without a URL", None),
        picked_by("Empty", Some("")),
        picked_by("Longest", Some(&longest)),
        picked_by("Too long", Some(&too_long)),
    ]);
    let pick = |url: &str, name: &str| Some((url.to_owned(), name.to_owned()));
    assert_eq!(b.pick(0), pick("db:album.title=Album", "Album"));
    assert_eq!(b.pick(3), pick(&longest, "Longest"));
    for i in [1, 2, 4, 9] {
        assert_eq!(b.pick(i), None, "row {i}");
    }
    let row = b.row(0).unwrap();
    assert_eq!(
        (row.source, row.opens, row.acts),
        (Some("db:album.title=Album"), false, true)
    );
    assert_eq!(b.open(0), None, "what is picked does not open");
    let row = b.row(1).unwrap();
    assert_eq!((row.source, row.opens, row.acts), (None, true, true));
    assert!(b.open(1).is_some());
    assert_eq!(b.depth(), 2);
    assert!(b.back());
    assert!(b.back());
    assert!(!b.back());
}

#[test]
fn a_name_too_long_is_cut_between_two_characters() {
    // 255 bytes, then a character of two bytes across the bound.
    let odd = format!("{}éé", "a".repeat(MAX_ALARM_NAME - 1));
    let longest = "é".repeat(MAX_ALARM_NAME / 2);
    let b = picking(vec![
        picked_by(&odd, Some("u")),
        picked_by(&longest, Some("u")),
        picked_by(&format!("{longest}é\nArtist"), Some("u")),
    ]);
    let name = |i| b.pick(i).unwrap().1;
    assert_eq!(name(0), "a".repeat(MAX_ALARM_NAME - 1));
    assert_eq!(name(1), longest);
    assert_eq!(name(2), longest);
}

#[test]
fn an_entry_that_only_acts_is_inert_in_the_picker() {
    let act = |kind, item: MenuItem| MenuItem {
        actions: vec![(kind, command("radio play", &[], false))],
        ..item
    };
    let mut b = picking(vec![
        act(ActionKind::Play, picked_by("No URL", None)),
        act(ActionKind::Do, picked_by("Do", Some("http://a"))),
        act(ActionKind::Go, picked_by("Go", Some("http://a"))),
        MenuItem {
            input: Some(MenuInput::default()),
            ..picked_by("Search", Some("http://a"))
        },
        MenuItem {
            track: true,
            ..picked_by("Track", None)
        },
    ]);
    for i in 0..5 {
        let row = b.row(i).unwrap();
        assert_eq!(
            (row.source, row.opens, row.acts),
            (None, false, false),
            "row {i}"
        );
        assert_eq!(b.pick(i), None, "row {i}");
        assert_eq!(b.open(i), None, "row {i}");
        assert_eq!((b.play(i), b.add(i)), (None, None), "row {i}");
    }
    assert_eq!(b.next_command(), None);
    assert_eq!(b.depth(), 1);
}

#[test]
fn the_picker_is_a_list_and_browse_picks_nothing() {
    let covers = |i: u32| MenuItem {
        url: Some("file:///a.flac".into()),
        ..track(i)
    };
    let b = picking((0..3).map(covers).collect());
    assert_eq!(b.style(), Style::List);
    assert!(!b.can_toggle());
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let page = MenuPage {
        title: None,
        offset: 0,
        total: 1,
        items: vec![covers(0)],
    };
    menu_answer(&mut b, &cmd, page);
    assert_eq!(b.pick(0), None);
    assert_eq!(b.row(0).unwrap().source, None);
}

/// An album: it opens its tracks and has a menu.
fn album(i: u32) -> MenuItem {
    MenuItem {
        text: format!("Album {i}"),
        actions: vec![
            (ActionKind::Go, command("browselibrary items", &[], true)),
            (ActionKind::More, command("albuminfo items", &[], true)),
        ],
        ..MenuItem::default()
    }
}

/// An entry that is run and then asks for `next_window`.
fn closing(kind: ActionKind, next_window: &str) -> MenuItem {
    let run = MenuCommand {
        next_window: Some(next_window.to_owned()),
        ..command("jivefavorites delete", &[], kind == ActionKind::Go)
    };
    MenuItem {
        text: next_window.to_owned(),
        actions: vec![(kind, run)],
        ..MenuItem::default()
    }
}

fn listing(items: Vec<MenuItem>) -> MenuPage {
    MenuPage {
        title: None,
        offset: 0,
        total: items.len() as u32,
        items,
    }
}

/// Runs the entry at `index` of the level shown, and closes what it asks to close.
fn run_and_close(b: &mut Browse, index: u32) -> usize {
    let run = b.open(index).unwrap();
    answer(b, &run, Ok(LmsReply::Done));
    let Some(Outcome::Done { next_window }) = b.take_outcome() else {
        panic!("the entry was not run");
    };
    b.close_after(next_window.as_deref(), true)
}

#[test]
fn an_item_with_a_menu_offers_it_except_in_the_picker() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    menu_answer(&mut b, &cmd, listing(vec![album(0), track(1)]));
    assert!(b.row(0).unwrap().menu);
    assert_eq!(
        b.menu(0),
        Some(MenuOf::Row(command("albuminfo items", &[], true)))
    );
    assert!(!b.row(1).unwrap().menu);
    assert_eq!((b.menu(1), b.menu(9)), (None, None));

    let b = picking(vec![album(0)]);
    assert!(!b.row(0).unwrap().menu);
    assert_eq!(b.menu(0), None);
}

#[test]
fn a_list_of_a_menu_opens_over_the_level_shown() {
    let mut b = in_radios(5);
    let albums = command("browselibrary items", &[("mode", "albums")], true);
    let cmd = b.open_list("Albums by Air".into(), &albums);
    assert_eq!(asked(&cmd), ("browselibrary".into(), 0, MENU_PAGE));
    assert_eq!((b.depth(), b.title()), (2, "Albums by Air"));
    assert_eq!((b.status(), b.style()), (Status::Loading, Style::Grid));
    assert!(!b.leaves());
    menu_answer(&mut b, &cmd, page(0, 2));
    assert_eq!(b.total(), 2);
    b.back();
    assert_eq!((b.depth(), b.title(), b.total()), (1, "Radios", 5));
}

#[test]
fn a_list_opened_from_another_page_leads_back_to_it() {
    let mut b = Browse::new(Lang::En);
    b.enter_list("Credits".into(), command("trackinfo items", &[], true));
    assert!(b.leaves());
    let cmd = b.next_command().unwrap();
    assert_eq!(asked(&cmd), ("trackinfo".into(), 0, MENU_PAGE));
    menu_answer(&mut b, &cmd, listing(vec![album(0)]));
    assert_eq!(b.next_command(), None, "the home is not read");
    let cmd = b.open(0).unwrap();
    menu_answer(&mut b, &cmd, page(0, 1));
    assert!(!b.leaves());
    b.back();
    assert!(b.leaves());

    // Browse entered from the menu starts at its home again.
    b.leave();
    b.enter();
    assert!(!b.leaves());
    assert_eq!(asked(&b.next_command().unwrap()).0, "menu");
}

#[test]
fn an_action_closes_the_list_it_is_in() {
    for kind in [ActionKind::Do, ActionKind::Go] {
        let mut b = in_radios(5);
        let cmd = b.open_list("Remove?".into(), &command("jivefavorites", &[], true));
        let entries = vec![
            closing(kind, "parentNoRefresh"),
            closing(kind, "grandparent"),
            closing(kind, "parent"),
        ];
        menu_answer(&mut b, &cmd, listing(entries.clone()));
        assert!(!b.row(0).unwrap().opens);
        assert_eq!(run_and_close(&mut b, 0), 1);
        assert_eq!(b.title(), "Radios");
        assert_eq!(b.next_command(), None, "the rows are kept as asked");

        let cmd = b.open_list("Rename?".into(), &command("jivefavorites", &[], true));
        menu_answer(&mut b, &cmd, listing(entries.clone()));
        assert_eq!(run_and_close(&mut b, 2), 1);
        assert_eq!((b.title(), b.total()), ("Radios", 5));
        let cmd = b.next_command().unwrap();
        assert_eq!(asked(&cmd).0, "radios");
        menu_answer(&mut b, &cmd, page(0, 5));

        // The menu the list was opened from is a window of the server, not a level.
        let cmd = b.open_list("Remove?".into(), &command("jivefavorites", &[], true));
        menu_answer(&mut b, &cmd, listing(entries));
        assert_eq!(run_and_close(&mut b, 1), 1);
        // The rows and the place in the list are kept until the answer.
        assert_eq!((b.title(), b.total()), ("Radios", 5));
        assert_eq!(title(&b, 0).unwrap(), "Track 0");
        let cmd = b.next_command().unwrap();
        assert_eq!(asked(&cmd).0, "radios");
        menu_answer(&mut b, &cmd, page(0, 4));
        assert_eq!(b.total(), 4);
    }
}

#[test]
fn a_grandparent_closes_two_levels_opened_by_taps() {
    let mut b = in_radios(5);
    for _ in 0..2 {
        let cmd = b.open(0);
        let cmd = match cmd {
            Some(cmd) => cmd,
            None => b.next_command().unwrap(),
        };
        let mut rows = vec![album(0), closing(ActionKind::Do, "grandparent")];
        rows.push(closing(ActionKind::Do, "refresh"));
        menu_answer(&mut b, &cmd, listing(rows));
    }
    assert_eq!(b.depth(), 3);
    assert_eq!(run_and_close(&mut b, 2), 0, "a refresh closes nothing");
    assert_eq!(run_and_close(&mut b, 1), 2);
    assert_eq!((b.depth(), b.title()), (1, "Radios"));

    // At the first level there is one to close.
    let mut b = in_radios(5);
    b.back();
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    menu_answer(
        &mut b,
        &cmd,
        listing(vec![closing(ActionKind::Do, "grandparent")]),
    );
    assert_eq!(run_and_close(&mut b, 0), 1);
    assert_eq!(b.depth(), 0);
}

#[test]
fn an_action_of_a_level_left_closes_nothing_and_the_list_shown_is_read_again() {
    for (next_window, read_again) in [
        ("parent", true),
        ("grandparent", true),
        ("parentNoRefresh", false),
    ] {
        let mut b = in_radios(5);
        let cmd = b.open_list("Remove?".into(), &command("jivefavorites", &[], true));
        let entry = closing(ActionKind::Do, next_window);
        menu_answer(&mut b, &cmd, listing(vec![entry]));
        let run = b.open(0).unwrap();
        b.back();
        answer(&mut b, &run, Ok(LmsReply::Done));
        assert_eq!(b.close_after(Some(next_window), true), 0);
        assert_eq!((b.depth(), b.total()), (1, 5));
        let cmd = b.next_command();
        assert_eq!(cmd.is_some(), read_again, "{next_window}");
        if let Some(cmd) = cmd {
            assert_eq!(asked(&cmd).0, "radios");
            menu_answer(&mut b, &cmd, page(0, 4));
            assert_eq!(b.total(), 4);
        }
    }
}

#[test]
fn a_page_on_its_way_when_the_list_changes_is_asked_again() {
    let mut b = in_radios(5);
    b.reread();
    let before = b.next_command().unwrap();
    b.reread();
    let after = b.next_command().unwrap();
    menu_answer(&mut b, &before, page(0, 7));
    assert_eq!(b.total(), 5, "read before the change");
    menu_answer(&mut b, &after, page(0, 4));
    assert_eq!(b.total(), 4);

    // The home has no rows of its own to read again.
    b.back();
    b.reread();
    assert_eq!(b.next_command(), None);
}

/// The page at `offset` of `total` tracks, once the first one of the list is gone.
fn page_without_the_first(offset: u32, total: u32) -> MenuPage {
    MenuPage {
        offset,
        total,
        items: (offset..total.min(offset + MENU_PAGE))
            .map(|i| track(i + 1))
            .collect(),
        ..page(0, 0)
    }
}

/// `total` tracks with the rows 90 to 98 in view: the first two pages are wanted and read.
fn between_two_pages(total: u32) -> Browse {
    let mut b = in_radios(total);
    b.set_window(90, 8);
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(100, total));
    assert_eq!(b.next_command(), None);
    b
}

fn title(b: &Browse, index: u32) -> Option<String> {
    b.row(index).map(|r| r.title.to_owned())
}

#[test]
fn a_list_read_again_keeps_each_page_until_its_answer() {
    let mut b = between_two_pages(250);
    b.set_window(150, 8);
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(200, 250));
    b.set_window(90, 8);
    assert_eq!(b.loaded_pages(), [0, 1, 2]);

    b.reread();
    assert_eq!(
        b.loaded_pages(),
        [0, 1],
        "a page out of the window is freed"
    );
    assert_eq!(title(&b, 0).unwrap(), "Track 0");
    let first = b.next_command().unwrap();
    assert_eq!(asked(&first), ("radios".into(), 0, MENU_PAGE));
    menu_answer(&mut b, &first, page_without_the_first(0, 249));
    assert_eq!(b.total(), 249);
    assert_eq!(title(&b, 0).unwrap(), "Track 1");
    assert_eq!(title(&b, 100).unwrap(), "Track 100", "not answered yet");

    let second = b.next_command().unwrap();
    assert_eq!(asked(&second), ("radios".into(), 100, MENU_PAGE));
    menu_answer(&mut b, &second, page_without_the_first(100, 249));
    assert_eq!(title(&b, 100).unwrap(), "Track 101");
    assert_eq!(b.next_command(), None);
}

#[test]
fn a_list_read_again_follows_the_length_of_the_answer() {
    // Shorter than the pages held.
    let mut b = between_two_pages(150);
    b.reread();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(0, 60));
    assert_eq!((b.total(), b.loaded_pages()), (60, vec![0]));
    assert_eq!(b.next_command(), None);

    // Longer: the rows added are to be read, not unavailable.
    let mut b = between_two_pages(150);
    b.reread();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(0, 152));
    assert_eq!(b.total(), 152);
    assert_eq!(title(&b, 149).unwrap(), "Track 149");
    assert_eq!(title(&b, 150), None);
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(100, 152));
    assert_eq!(title(&b, 151).unwrap(), "Track 151");
}

#[test]
fn a_reading_refused_keeps_the_rows_and_is_not_asked_in_a_loop() {
    let mut b = between_two_pages(250);
    b.reread();
    let cmd = b.next_command().unwrap();
    answer(&mut b, &cmd, Err(LmsFailure::Busy));
    assert_eq!(b.failure(), Some(&LmsFailure::Busy));
    assert_eq!((b.status(), b.total()), (Status::Ready, 250));
    assert_eq!(title(&b, 0).unwrap(), "Track 0");
    assert_eq!(title(&b, 199).unwrap(), "Track 199");
    assert_eq!(b.next_command(), None);
    b.set_window(150, 8);
    let cmd = b.next_command().unwrap();
    assert_eq!(asked(&cmd).1, 100, "asked again once the user scrolls on");
}

#[test]
fn a_page_read_again_and_not_served_loses_its_old_rows() {
    let mut b = between_two_pages(150);
    b.reread();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(100, 150));
    assert_eq!(title(&b, 0).unwrap(), "Unavailable");
    assert_eq!(title(&b, 100).unwrap(), "Track 100");
    assert_eq!(b.next_command(), None);
}

#[test]
fn the_last_level_of_a_list_another_page_opened_stays_when_the_page_may_not_be_left() {
    for (may_leave, closed) in [(true, 1), (false, 0)] {
        let mut b = Browse::new(Lang::En);
        b.enter_list("Remove?".into(), command("jivefavorites", &[], true));
        let cmd = b.next_command().unwrap();
        let entry = closing(ActionKind::Do, "grandparent");
        menu_answer(&mut b, &cmd, listing(vec![entry]));
        let run = b.open(0).unwrap();
        answer(&mut b, &run, Ok(LmsReply::Done));
        assert_eq!(b.close_after(Some("grandparent"), may_leave), closed);
        assert_eq!(b.depth(), 1 - closed);
        assert!(b.leaves());
    }
}

/// The row of an album, as LMS gives it in a list of albums.
fn album_row(id: &str) -> MenuItem {
    let list = |cmd: &str| {
        let params = [("cmd", cmd), ("album_id", id)];
        command("playlistcontrol", &params, false)
    };
    let go = [("mode", "tracks"), ("album_id", id)];
    MenuItem {
        text: format!("Album {id}\nArtist {id}"),
        icon: Some(CoverRef::Artwork(id.to_owned())),
        actions: vec![
            (ActionKind::Go, command("browselibrary items", &go, true)),
            (ActionKind::Play, list("load")),
            (ActionKind::Add, list("add")),
        ],
        ..MenuItem::default()
    }
}

#[test]
fn a_list_keeps_what_its_row_said_of_it() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    assert_eq!(b.opened(), None);
    menu_answer(&mut b, &cmd, listing(vec![album_row("1"), album_row("2")]));
    assert_eq!(b.opened(), None);
    let cmd = b.open(1).unwrap();
    let kept = b.opened().unwrap().clone();
    assert_eq!(kept.kind, OpenedKind::Album);
    assert_eq!(
        (kept.name.as_str(), kept.artist.as_deref()),
        ("Album 2", Some("Artist 2"))
    );
    assert_eq!(kept.cover, Some(CoverRef::Artwork("2".into())));
    assert!(kept.play.params.contains(&("album_id".into(), "2".into())));
    menu_answer(&mut b, &cmd, page(0, 4));
    assert_eq!(b.opened(), Some(&kept));
    b.back();
    assert_eq!(b.opened(), None);
}

#[test]
fn a_list_no_row_opened_has_no_header() {
    let mut b = at_home(3);
    let list = command(
        "browselibrary items",
        &[("mode", "tracks"), ("album_id", "1")],
        true,
    );
    b.open_list("Album 1".into(), &list);
    assert_eq!(b.opened(), None);
    b.enter_list("Album 1".into(), list);
    assert_eq!(b.opened(), None);
    b.enter();
    b.open_home(HomeEntry::Library);
    assert_eq!((b.depth(), b.opened()), (1, None));
}

#[test]
fn a_list_where_a_sound_is_picked_has_no_header() {
    let mut b = picking(vec![album_row("1")]);
    let cmd = b.open(0).unwrap();
    assert_eq!((b.depth(), b.opened()), (2, None));
    menu_answer(&mut b, &cmd, page(0, 4));
    assert_eq!(b.opened(), None);
}

/// The page of an album, its tracks read: 150 of them fill more than one page.
fn in_album(tracks: u32) -> Browse {
    album_holding(page(0, tracks))
}

fn album_holding(tracks: MenuPage) -> Browse {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut row = album_row("1");
    row.actions[1].1.next_window = Some("nowPlaying".into());
    row.actions[2].1.next_window = Some("parent".into());
    menu_answer(&mut b, &cmd, listing(vec![row]));
    let cmd = b.open(0).unwrap();
    menu_answer(&mut b, &cmd, tracks);
    b
}

const WHOLE: [Whole; 3] = [Whole::Play, Whole::Shuffle, Whole::Add];

fn takes_none(b: &mut Browse) {
    for what in WHOLE {
        assert!(!b.takes(what), "{what:?}");
        assert_eq!(b.whole(what), None, "{what:?}");
    }
}

#[test]
fn the_header_runs_the_commands_of_the_row() {
    for (what, runs) in [
        (Whole::Play, "load"),
        (Whole::Shuffle, "load"),
        (Whole::Add, "add"),
    ] {
        let mut b = in_album(4);
        assert!(b.takes(what));
        let cmd = b.whole(what).unwrap();
        assert_eq!(ticket(&cmd).lane, Lane::Browse);
        let command = match (what, action_of(&cmd)) {
            (Whole::Shuffle, LmsAction::PlayShuffled(command)) => command,
            (Whole::Play | Whole::Add, LmsAction::Menu { command, .. }) => command,
            (_, other) => panic!("{what:?}: {other:?}"),
        };
        let of = |key: &str, value: &str| (key.to_owned(), value.to_owned());
        assert_eq!(command.params, [of("cmd", runs), of("album_id", "1")]);
        assert!(!command.paged);
        let edit = match what {
            Whole::Shuffle => Edit::ShuffledLoad(ticket(&cmd)),
            _ => Edit::Change(ticket(&cmd)),
        };
        assert_eq!(b.edits(), Some(edit));
        assert_eq!(b.waiting(), None, "no row was tapped");
    }
}

#[test]
fn what_the_server_says_of_a_whole_list_is_told_once() {
    let done = || Outcome::Done {
        next_window: Some("nowPlaying".into()),
    };
    let refused = || LmsFailure::Failed("no".into());
    let failed = |why| Outcome::Said(Said::Failed(why));
    for (what, result, outcome) in [
        (Whole::Play, Ok(LmsReply::Done), done()),
        (Whole::Shuffle, Ok(LmsReply::Done), done()),
        // The row says "parent", which would leave the album.
        (Whole::Add, Ok(LmsReply::Done), Outcome::Said(Said::Added)),
        (
            Whole::Shuffle,
            Ok(LmsReply::InOrder),
            failed(LmsFailure::Failed("the list was not shuffled".into())),
        ),
        (Whole::Play, Err(refused()), failed(refused())),
        (
            Whole::Add,
            Err(LmsFailure::Expired),
            failed(LmsFailure::Expired),
        ),
    ] {
        let mut b = in_album(4);
        let cmd = b.whole(what).unwrap();
        takes_none(&mut b);
        assert!(answer(&mut b, &cmd, result));
        assert_eq!(b.take_outcome(), Some(outcome), "{what:?}");
        assert_eq!(b.take_outcome(), None);
        assert_eq!(b.edits(), None);
        assert_eq!(b.depth(), 2);
        assert!(WHOLE.iter().all(|&what| b.takes(what)));
    }
}

#[test]
fn a_list_plays_whole_before_its_tracks_are_known_but_not_once_known_empty() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    menu_answer(&mut b, &cmd, listing(vec![album_row("1")]));
    let cmd = b.open(0).unwrap();
    assert!(b.takes(Whole::Play));
    menu_answer(&mut b, &cmd, page(0, 0));
    assert!(b.opened().is_some());
    takes_none(&mut b);
}

#[test]
fn a_page_on_its_way_is_asked_again_after_the_whole_list() {
    let mut b = in_album(300);
    b.set_window(150, 5);
    let late = b.next_command().unwrap();
    let cmd = b.whole(Whole::Add).unwrap();
    assert_eq!(b.next_command(), None);
    assert!(!menu_answer(&mut b, &late, page(100, 300)));
    answer(&mut b, &cmd, Ok(LmsReply::Done));
    let again = b.next_command().unwrap();
    assert_eq!(action_of(&again), action_of(&late));
}

#[test]
fn a_tapped_track_holds_the_header_and_a_list_without_one_takes_nothing() {
    let mut tracks = page(0, 4);
    tracks.items.iter_mut().for_each(|t| t.track = true);
    let mut b = album_holding(tracks);
    let cmd = b.open(2).unwrap();
    takes_none(&mut b);
    answer(&mut b, &cmd, Ok(LmsReply::Done));
    assert!(b.takes(Whole::Play));
    b.back();
    takes_none(&mut b);
    b.back();
    takes_none(&mut b);
}

#[test]
fn a_row_without_an_add_leaves_that_key_out() {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut row = album_row("1");
    row.actions.pop();
    menu_answer(&mut b, &cmd, listing(vec![row]));
    b.open(0).unwrap();
    assert!(b.takes(Whole::Play) && b.takes(Whole::Shuffle));
    assert!(!b.takes(Whole::Add));
    assert_eq!(b.whole(Whole::Add), None);
}

#[test]
fn nothing_is_sent_for_a_whole_list_without_the_server() {
    let mut b = in_album(4);
    assert!(b.apply(&UiUpdate::Network(false)));
    takes_none(&mut b);
    assert!(b.apply(&UiUpdate::Network(true)));
    assert!(b.takes(Whole::Play));
    assert!(b.apply(&UiUpdate::Connection(ConnectionState::Disconnected)));
    takes_none(&mut b);
    let connected = UiUpdate::Connection(ConnectionState::Connected {
        version: "9".into(),
    });
    assert!(b.apply(&connected));
    assert!(b.takes(Whole::Play));
}

fn only_tracks(offset: u32, total: u32) -> MenuPage {
    let mut level = page(offset, total);
    level.items.iter_mut().for_each(|t| t.track = true);
    level
}

/// Answers a request for durations: `read` tracks of a minute each.
fn minutes(b: &mut Browse, cmd: &UiCommand, total: u32, read: u32) -> bool {
    let sum = Some(Duration::from_secs(60) * read);
    let page = melosik_core::Durations { total, read, sum };
    b.durations(LmsAnswer {
        ticket: ticket(cmd),
        result: Ok(LmsReply::Durations(page)),
    })
}

fn length(b: &Browse) -> Option<u64> {
    let length = b.top().unwrap().length;
    length.map(|d| d.as_secs() / 60)
}

fn starts_at(cmd: &UiCommand) -> u32 {
    match action_of(cmd) {
        LmsAction::Durations { start, count, .. } => {
            assert_eq!(*count, MENU_PAGE);
            *start
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_durations_of_a_list_are_added_up_over_its_pages() {
    let mut b = in_album(230);
    for (start, read) in [(0, 100), (100, 100), (200, 30)] {
        assert_eq!(length(&b), None);
        let cmd = b.next_durations().unwrap();
        assert_eq!(ticket(&cmd).lane, Lane::Durations);
        assert_eq!(starts_at(&cmd), start);
        assert_eq!(b.next_durations(), None, "one at a time");
        assert!(minutes(&mut b, &cmd, 230, read));
        assert!(!minutes(&mut b, &cmd, 230, read), "answered twice");
    }
    assert_eq!(length(&b), Some(230));
    assert_eq!(b.next_durations(), None);
}

#[test]
fn a_list_too_long_or_empty_or_not_read_asks_no_durations() {
    assert_eq!(in_album(0).next_durations(), None);
    assert!(in_album(1000).next_durations().is_some());
    let mut b = in_album(1001);
    assert_eq!(b.next_durations(), None);
    assert_eq!(b.top().unwrap().tracks, Some(1001));

    let mut b = at_home(3);
    assert_eq!(b.next_durations(), None);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    menu_answer(&mut b, &cmd, listing(vec![album_row("1")]));
    assert_eq!(b.next_durations(), None, "no header");
    let cmd = b.open(0).unwrap();
    assert_eq!(b.next_durations(), None, "its rows come first");
    menu_answer(&mut b, &cmd, page(0, 4));
    assert!(b.next_durations().is_some());
}

#[test]
fn what_lms_does_not_know_leaves_the_number_of_tracks_alone() {
    let known = melosik_core::Durations {
        total: 4,
        read: 4,
        sum: Some(Duration::from_secs(60)),
    };
    for result in [
        Err(LmsFailure::Failed("no".into())),
        Err(LmsFailure::Expired),
        Ok(LmsReply::Done),
        Ok(LmsReply::Durations(melosik_core::Durations {
            sum: None,
            ..known
        })),
        Ok(LmsReply::Durations(melosik_core::Durations {
            total: 5,
            ..known
        })),
        Ok(LmsReply::Durations(melosik_core::Durations {
            read: 0,
            ..known
        })),
    ] {
        let mut b = in_album(4);
        let cmd = b.next_durations().unwrap();
        let answer = LmsAnswer {
            ticket: ticket(&cmd),
            result: result.clone(),
        };
        assert!(!b.durations(answer), "{result:?}");
        assert_eq!((b.top().unwrap().tracks, length(&b)), (Some(4), None));
        assert_eq!(b.next_durations(), None, "not in a loop, {result:?}");
        assert_eq!(b.status(), Status::Ready);
        // The server is back: what failed is asked again.
        b.apply(&UiUpdate::Network(false));
        assert_eq!(b.next_durations(), None);
        b.apply(&UiUpdate::Network(true));
        assert!(b.next_durations().is_some(), "{result:?}");
    }
    let mut b = in_album(4);
    b.next_durations().unwrap();
    b.durations_refused();
    assert_eq!((length(&b), b.next_durations()), (None, None));
}

#[test]
fn late_durations_never_land_on_another_list() {
    let mut b = in_album(230);
    let first = b.next_durations().unwrap();
    assert!(minutes(&mut b, &first, 230, 100));
    let late = b.next_durations().unwrap();
    b.back();
    assert!(!minutes(&mut b, &late, 230, 100));
    // The same list opened again starts over.
    let cmd = b.open(0).unwrap();
    menu_answer(&mut b, &cmd, page(0, 230));
    assert!(!minutes(&mut b, &late, 230, 100));
    let cmd = b.next_durations().unwrap();
    assert_eq!(starts_at(&cmd), 0);
    assert_eq!(length(&b), None);
    b.leave();
    assert!(!minutes(&mut b, &cmd, 230, 100));
    assert_eq!(b.next_durations(), None);
}

#[test]
fn a_list_covered_by_another_ends_its_sum_once_shown_again() {
    let mut b = in_album(130);
    let first = b.next_durations().unwrap();
    assert!(minutes(&mut b, &first, 130, 100));
    let late = b.next_durations().unwrap();
    b.open_list("Over it".into(), &command("radios", &[], true));
    assert!(!minutes(&mut b, &late, 130, 30));
    b.back();
    let cmd = b.next_durations().unwrap();
    assert_eq!(starts_at(&cmd), 100);
    assert!(minutes(&mut b, &cmd, 130, 30));
    assert_eq!(length(&b), Some(130));
}

#[test]
fn a_list_that_changed_is_timed_again() {
    let mut b = in_album(4);
    let cmd = b.next_durations().unwrap();
    minutes(&mut b, &cmd, 4, 4);
    for (total, expected) in [(4, Some(4)), (3, None)] {
        b.reread();
        let cmd = b.next_command().unwrap();
        menu_answer(&mut b, &cmd, page(0, total));
        assert_eq!(length(&b), expected, "{total}");
    }
    // The answer on its way counts the tracks of before.
    let late = b.next_durations().unwrap();
    b.reread();
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(0, 2));
    assert!(!minutes(&mut b, &late, 3, 3));
    let cmd = b.next_durations().unwrap();
    assert!(minutes(&mut b, &cmd, 2, 2));
    assert_eq!(length(&b), Some(2));
}

#[test]
fn a_long_folder_counts_its_tracks_once_their_durations_say_it_holds_no_other() {
    let folder = |level: MenuPage| {
        let mut b = at_home(3);
        let cmd = b.open_home(HomeEntry::Radios).unwrap();
        let mut row = album_row("1");
        row.actions[0].1 = command("browselibrary items", &[("mode", "bmf")], true);
        for (_, whole) in &mut row.actions[1..] {
            whole.params.push(("folder_id".into(), "9".into()));
        }
        menu_answer(&mut b, &cmd, listing(vec![row]));
        let cmd = b.open(0).unwrap();
        menu_answer(&mut b, &cmd, level);
        assert_eq!(b.opened().unwrap().kind, OpenedKind::Folder);
        b
    };
    assert_eq!(folder(page(0, 4)).next_durations(), None, "it holds others");
    let mut b = folder(only_tracks(0, 130));
    let cmd = b.next_durations().unwrap();
    minutes(&mut b, &cmd, 130, 100);
    assert_eq!(b.top().unwrap().tracks, None);
    let cmd = b.next_durations().unwrap();
    minutes(&mut b, &cmd, 130, 30);
    assert_eq!(
        (b.top().unwrap().tracks, length(&b)),
        (Some(130), Some(130))
    );
}

#[test]
fn durations_hold_up_no_page_and_no_key() {
    let mut b = in_album(300);
    b.next_durations().unwrap();
    b.set_window(150, 5);
    let page = b.next_command().unwrap();
    assert_eq!(ticket(&page).lane, Lane::Browse);
    assert!(b.takes(Whole::Play));
    assert!(b.whole(Whole::Play).is_some());

    let mut b = picking(vec![album_row("1")]);
    let cmd = b.open(0).unwrap();
    menu_answer(&mut b, &cmd, only_tracks(0, 4));
    assert_eq!(b.next_durations(), None);
}

#[test]
fn a_length_that_comes_late_is_not_taken_for_the_next_list() {
    let mut b = in_album(4);
    let late = b.next_durations().unwrap();
    assert!(b.back());
    let first = b.open(0).unwrap();
    assert!(!minutes(&mut b, &late, 4, 4));
    menu_answer(&mut b, &first, page(0, 4));
    assert_eq!(starts_at(&b.next_durations().unwrap()), 0);
}

#[test]
fn a_page_the_server_is_too_slow_to_give_is_asked_twice_more() {
    let mut b = in_radios(250);
    b.set_window(150, 8);
    for slow in [
        LmsFailure::TimedOut,
        LmsFailure::Expired,
        LmsFailure::TimedOut,
    ] {
        assert_eq!(b.failure(), None);
        let cmd = b.next_command().unwrap();
        assert_eq!(asked(&cmd).1, 100);
        answer(&mut b, &cmd, Err(slow));
    }
    assert_eq!(b.failure(), Some(&LmsFailure::TimedOut));
    assert_eq!(b.next_command(), None);

    // "Try again" and a page that came each give the three tries back.
    b.retry();
    let cmd = b.next_command().unwrap();
    answer(&mut b, &cmd, Err(LmsFailure::TimedOut));
    let cmd = b.next_command().unwrap();
    menu_answer(&mut b, &cmd, page(100, 250));
    b.set_window(240, 8);
    for _ in 0..2 {
        let cmd = b.next_command().unwrap();
        assert_eq!(asked(&cmd).1, 200);
        answer(&mut b, &cmd, Err(LmsFailure::TimedOut));
    }
    assert_eq!(b.failure(), None);
}

#[test]
fn the_home_is_asked_again_only_while_it_is_shown() {
    let mut b = Browse::new(Lang::En);
    b.enter();
    for _ in 0..3 {
        assert_eq!(b.status(), Status::Loading);
        assert!(b.waits());
        let cmd = b.next_command().unwrap();
        answer(&mut b, &cmd, Err(LmsFailure::TimedOut));
    }
    assert_eq!(b.status(), Status::Error(LmsFailure::TimedOut));
    assert!(!b.waits());
    assert_eq!(b.next_command(), None);
    b.enter();
    let cmd = b.next_command().unwrap();
    answer(&mut b, &cmd, Err(LmsFailure::TimedOut));
    assert_eq!(b.status(), Status::Loading, "entered again");
    b.apply(&UiUpdate::Network(false));
    assert!(!b.waits(), "nothing is asked without a network");
}

#[test]
fn a_page_nobody_waits_for_is_taken_back_and_a_command_is_not() {
    let mut b = in_radios(250);
    assert_eq!(b.take_left(), None);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    b.back();
    assert_eq!(b.take_left(), Some(UiCommand::Drop(ticket(&second))));
    assert_eq!(b.take_left(), None);

    let mut b = in_radios(250);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    b.reread();
    assert_eq!(b.take_left(), Some(UiCommand::Drop(ticket(&second))));

    let mut b = in_radios(250);
    b.set_window(150, 8);
    let second = b.next_command().unwrap();
    b.play(2).unwrap();
    assert_eq!(b.take_left(), Some(UiCommand::Drop(ticket(&second))));
    b.leave();
    assert_eq!(b.take_left(), None);
}
