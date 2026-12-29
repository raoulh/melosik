//! The states of the LMS server page, and of the pages of a player without a server.

use std::time::{Duration, Instant};

use melosik_core::{SettingsView, UiUpdate};
use slint::Model as _;

use super::*;
use crate::keyboard::keys::Key;
use crate::text::Lang;
use crate::view::WallClock;
use crate::{NowState, PlayCard};

const NOW: Duration = Duration::from_secs(50);

fn address(host: &str, port: u16) -> ServerAddress {
    ServerAddress {
        host: host.into(),
        port,
    }
}

fn listed(name: &str, host: &str) -> ListedServer {
    ListedServer {
        name: name.into(),
        address: address(host, 9000),
    }
}

fn wall() -> WallClock {
    WallClock {
        weekday: 0,
        day: 30,
        month: 11,
        year: 2026,
        hour: 6,
        minute: 42,
    }
}

fn model() -> Model {
    Model::new(Lang::En, "lms")
}

/// The page opened on `view`, its search answered.
fn opened(view: &ServerView) -> Model {
    let mut m = model();
    assert_eq!(
        m.server_open(),
        Some(UiCommand::Server(ServerCommand::Search))
    );
    post(&mut m, view);
    m
}

fn post(m: &mut Model, view: &ServerView) {
    m.apply(&UiUpdate::Server(view.clone()), NOW);
}

fn connect(m: &mut Model) {
    let state = ConnectionState::Connected {
        version: "9.1.2".into(),
    };
    m.apply(&UiUpdate::Connection(state), NOW);
}

/// Two servers found, the first one joined by the automatic search.
fn found() -> ServerView {
    ServerView {
        joined: Some(listed("Living room", "192.168.1.20")),
        found: vec![
            listed("Living room", "192.168.1.20"),
            listed("", "192.168.1.30"),
        ],
        ..Default::default()
    }
}

fn rows(m: &Model) -> Vec<(ServerRowKind, String, String, bool)> {
    let row = |r: ServerRow| (r.kind, r.label.into(), r.sub.into(), r.on);
    m.server_view(NOW).rows.iter().map(row).collect()
}

/// The server of the attempt `command` asks for, and its number.
fn chosen(command: Option<UiCommand>) -> (u32, Option<ServerAddress>) {
    match command {
        Some(UiCommand::Server(ServerCommand::Choose { attempt, server })) => (attempt, server),
        other => panic!("{other:?}"),
    }
}

fn outcome(m: &mut Model, view: &ServerView, attempt: u32, outcome: ServerOutcome) {
    let view = ServerView {
        outcome: Some((attempt, outcome)),
        ..view.clone()
    };
    post(m, &view);
}

/// Replaces the text of the keyboard, which must hold at most 64 characters, and sends it.
fn type_in(m: &mut Model, text: &str) -> Option<UiCommand> {
    let keyboard = m.keyboard_mut().unwrap();
    for _ in 0..64 {
        keyboard.press(Key::Delete);
    }
    for c in text.chars() {
        keyboard.press(Key::Char(c));
    }
    press_send(m)
}

fn press_send(m: &mut Model) -> Option<UiCommand> {
    let keys = m.keyboard().unwrap().keys(Lang::En);
    let send = keys.iter().position(|k| k.key == Key::Send).unwrap();
    m.keyboard_press(send, Duration::ZERO)
}

#[test]
fn the_list_holds_the_search_the_servers_and_the_address() {
    let m = opened(&found());
    assert_eq!(m.server_view(NOW).stage, ServerStage::List);
    let row = |kind, label: &str, sub: &str, on| (kind, label.to_owned(), sub.to_owned(), on);
    assert_eq!(
        rows(&m),
        [
            row(
                ServerRowKind::Automatic,
                "Automatic search",
                "Now: Living room · 192.168.1.20",
                true
            ),
            row(
                ServerRowKind::Server,
                "Living room",
                "192.168.1.20:9000",
                false
            ),
            row(ServerRowKind::Server, "192.168.1.30:9000", "", false),
            row(ServerRowKind::Enter, "Enter an address", "", false),
        ]
    );
}

#[test]
fn a_chosen_server_the_search_missed_stays_in_the_list() {
    let away = address("music.lan", 9001);
    let mut view = ServerView {
        chosen: Some(away.clone()),
        ..found()
    };
    let got = rows(&opened(&view));
    assert_eq!(got.len(), 5);
    assert!(!got[0].3);
    assert_eq!(got[1].1, "music.lan:9001");
    assert!(got[1].3);
    view.joined = Some(ListedServer {
        name: "Attic".into(),
        address: away,
    });
    assert_eq!(rows(&opened(&view))[1].1, "Attic");
    // Found by the search, it is not listed twice.
    view.chosen = Some(address("192.168.1.30", 9000));
    let got = rows(&opened(&view));
    assert_eq!(got.len(), 4);
    assert!(got[2].3);
}

#[test]
fn a_server_is_tried_then_said_connected_for_a_while() {
    let mut m = opened(&found());
    let (attempt, server) = chosen(m.server_pick(2));
    assert_eq!(server, Some(address("192.168.1.30", 9000)));
    let page = m.server_view(NOW);
    assert_eq!(page.head, "Connecting to 192.168.1.30:9000…");
    assert!(page.bare);
    assert_eq!((page.main.as_str(), page.other.as_str()), ("", "Cancel"));
    // The outcome of an earlier attempt says nothing of this one.
    let earlier = attempt.wrapping_sub(1);
    outcome(&mut m, &found(), earlier, ServerOutcome::NotAnswering);
    assert!(m.server_view(NOW).bare);

    let kept = ServerView {
        chosen: server,
        ..found()
    };
    let connected = ServerOutcome::Connected("Attic".into());
    outcome(&mut m, &kept, attempt, connected.clone());
    let page = m.server_view(NOW);
    assert_eq!(page.stage, ServerStage::List);
    assert_eq!(page.toast, "Connected to Attic");
    assert!(rows(&m)[2].3);
    let end = NOW + CONNECTED;
    assert_eq!(m.server_hide_at(NOW), Some(end));
    assert_eq!(m.server_hide_at(end), None);
    assert_eq!(m.server_view(end).toast, "");
    // The same outcome posted again does not say it again.
    let again = ServerView {
        outcome: Some((attempt, connected)),
        ..kept
    };
    m.apply(&UiUpdate::Server(again), end);
    assert_eq!(m.server_view(end).toast, "");
}

#[test]
fn a_silent_server_keeps_the_address_typed() {
    let mut m = opened(&found());
    assert_eq!(m.server_pick(3), None);
    let (attempt, server) = chosen(type_in(&mut m, "192.168.1.3"));
    assert_eq!(server, Some(address("192.168.1.3", 9000)));
    assert!(m.keyboard().is_none());
    outcome(&mut m, &found(), attempt, ServerOutcome::NotAnswering);
    let page = m.server_view(NOW);
    assert_eq!(page.icon, ServerIcon::Warn);
    assert_eq!(page.head, "192.168.1.3:9000 is not answering");
    assert_eq!(page.main, "Edit the address");
    assert_eq!(page.other, "Back to automatic search");
    assert_eq!(m.server_main(), None);
    // Closed, the keyboard gives the failure back; Back again, the list.
    assert_eq!(m.server_back(), (false, None));
    assert_eq!(m.server_view(NOW).icon, ServerIcon::Warn);
    assert_eq!(m.server_main(), None);
    // The text is still there: sent as it is, it tries the same server.
    let (again, server) = chosen(press_send(&mut m));
    assert_eq!(server, Some(address("192.168.1.3", 9000)));
    outcome(&mut m, &found(), again, ServerOutcome::NotAnswering);
    assert_eq!(m.server_back(), (false, None));
    assert_eq!(m.server_view(NOW).stage, ServerStage::List);
    assert_eq!(m.server_back(), (true, None));
}

#[test]
fn a_failed_server_leads_back_to_the_automatic_search() {
    let view = ServerView {
        chosen: Some(address("192.168.1.20", 9000)),
        ..found()
    };
    let mut m = opened(&view);
    let (attempt, _) = chosen(m.server_pick(2));
    outcome(&mut m, &view, attempt, ServerOutcome::NotAnswering);
    let (next, server) = chosen(m.server_other());
    assert_ne!(next, attempt);
    assert_eq!(server, None);
    let page = m.server_view(NOW);
    assert_eq!(page.head, "Searching for servers…");
    assert!(page.bare);
}

#[test]
fn the_server_in_use_is_not_joined_again() {
    let mut m = opened(&found());
    connect(&mut m);
    assert_eq!(m.server_pick(0), None);
    let view = ServerView {
        chosen: Some(address("192.168.1.20", 9000)),
        ..found()
    };
    post(&mut m, &view);
    assert_eq!(m.server_pick(1), None);
    assert_eq!(chosen(m.server_pick(0)).1, None);
}

#[test]
fn a_lost_server_can_be_tried_again() {
    let mut m = opened(&found());
    assert_eq!(chosen(m.server_pick(0)).1, None);
}

#[test]
fn leaving_an_attempt_cancels_it() {
    let cancel = Some(UiCommand::Server(ServerCommand::Cancel));
    let mut m = opened(&found());
    chosen(m.server_pick(2));
    assert_eq!(m.server_other(), cancel);
    assert_eq!(m.server_view(NOW).stage, ServerStage::List);
    chosen(m.server_pick(2));
    assert_eq!(m.server_back(), (false, cancel.clone()));
    chosen(m.server_pick(2));
    assert_eq!(m.server_leave(), cancel);
    assert_eq!(m.server_leave(), None);
}

#[test]
fn an_empty_search_says_so() {
    let mut m = model();
    m.server_open();
    post(
        &mut m,
        &ServerView {
            searching: true,
            ..Default::default()
        },
    );
    let page = m.server_view(NOW);
    assert_eq!(page.icon, ServerIcon::Spinner);
    assert_eq!(page.main, "");
    assert_eq!(page.other, "Enter an address");
    assert!(!page.bare);
    post(&mut m, &ServerView::default());
    let page = m.server_view(NOW);
    assert_eq!(page.icon, ServerIcon::Cloud);
    assert_eq!(page.head, "No server found");
    assert_eq!(page.main, "Search again");
    assert_eq!(
        m.server_main(),
        Some(UiCommand::Server(ServerCommand::Search))
    );
    assert_eq!(m.server_other(), None);
    assert!(m.keyboard().is_some());
    assert_eq!(m.server_back(), (false, None));
}

#[test]
fn an_automatic_search_that_finds_nothing_keeps_the_choice() {
    let view = ServerView {
        chosen: Some(address("192.168.1.20", 9000)),
        ..Default::default()
    };
    let mut m = opened(&view);
    let (attempt, _) = chosen(m.server_pick(0));
    outcome(&mut m, &view, attempt, ServerOutcome::NotFound);
    assert_eq!(m.server_view(NOW).head, "No server found");
    let (again, server) = chosen(m.server_main());
    assert_ne!(again, attempt);
    assert_eq!(server, None);
    outcome(&mut m, &view, again, ServerOutcome::NotFound);
    assert_eq!(m.server_back(), (false, None));
    assert!(rows(&m)[1].3);
}

#[test]
fn a_malformed_address_is_refused_on_the_keyboard() {
    let mut m = opened(&found());
    m.server_pick(3);
    assert_eq!(type_in(&mut m, "192.168.1.300"), None);
    assert!(m.keyboard().is_some());
    let (_, server) = chosen(type_in(&mut m, "192.168.1.30:9001"));
    assert_eq!(server, Some(address("192.168.1.30", 9001)));
}

#[test]
fn a_command_refused_ends_the_attempt() {
    let mut m = opened(&found());
    chosen(m.server_pick(2));
    m.server_refused();
    assert_eq!(m.server_view(NOW).icon, ServerIcon::Warn);
    m.server_back();
    chosen(m.server_pick(0));
    m.server_refused();
    assert_ne!(m.server_view(NOW).icon, ServerIcon::Spinner);
}

#[test]
fn a_server_given_at_start_up_is_locked() {
    let mut m = model();
    let settings = SettingsView {
        server: Some(address("192.168.1.20", 9000)),
        server_locked: true,
        ..Default::default()
    };
    m.apply(&UiUpdate::Settings(settings), NOW);
    assert!(m.settings_view(NOW).server_locked);
    assert_eq!(m.server_open(), None);
    assert_eq!(m.server_view(NOW).stage, ServerStage::Fixed);
    assert_eq!((m.server_main(), m.server_other()), (None, None));
    assert_eq!(m.server_back(), (true, None));
}

fn missing(next: NextSearch) -> ServerView {
    ServerView {
        missing: Some(next),
        ..Default::default()
    }
}

#[test]
fn the_menu_says_that_no_server_was_found() {
    let mut m = model();
    let tile = |m: &Model| {
        let (card, now) = m.menu_now_view(NOW);
        (card, now.title.to_string(), now.artist.to_string())
    };
    let warns = |label| (PlayCard::Warn, Lang::En.label(label).into(), String::new());
    let at = Instant::now() + Duration::from_secs(20);
    post(&mut m, &missing(NextSearch::At(at)));
    assert_eq!(tile(&m), warns(Label::NoServer));
    post(&mut m, &missing(NextSearch::Running));
    assert_eq!(tile(&m), warns(Label::SearchingServers));
}

#[test]
fn the_clock_counts_down_to_the_next_search() {
    let wall = wall();
    let mut m = model();
    assert!(!m.clock_view(&wall, NOW).no_server);
    let at = Instant::now() + Duration::from_secs(20);
    post(&mut m, &missing(NextSearch::At(at)));
    let clock = m.clock_view(&wall, NOW);
    assert!(clock.no_server);
    assert!(m.server_missing());
    let first = m.no_server(NOW).flatten().unwrap();
    assert_eq!(clock.banner_title, Lang::En.no_server(first).as_str());
    assert_eq!(clock.search, "Search again");
    assert!(!clock.searching);
    assert_eq!(clock.search_sub, Lang::En.next_search(first).as_str());
    assert_eq!(clock.enter, "Enter a server");
    let later = NOW + Duration::from_secs(15);
    assert_eq!(m.no_server(later), Some(Some(first - 15)));

    post(&mut m, &missing(NextSearch::Running));
    assert_eq!(m.no_server(NOW), Some(None));
    let clock = m.clock_view(&wall, NOW);
    assert_eq!(clock.banner_title, "Searching for servers…");
    assert_eq!(clock.search_sub, "");
    assert!(clock.searching);
    assert_eq!(m.settings_view(NOW).server_sub, "No server found");
}

#[test]
fn a_player_without_a_server_offers_the_search() {
    let mut m = model();
    post(&mut m, &missing(NextSearch::Running));
    let now = m.now_view(NOW);
    assert_eq!(now.state, NowState::Unreachable);
    assert_eq!(now.state_action, "Search again");
}

#[test]
fn a_network_down_or_a_connection_ends_no_server() {
    let wall = wall();
    let mut m = model();
    post(&mut m, &missing(NextSearch::Running));
    m.apply(&UiUpdate::Network(false), NOW);
    let clock = m.clock_view(&wall, NOW);
    assert!(!clock.no_server);
    assert_eq!(clock.banner_title, "No network");
    m.apply(&UiUpdate::Network(true), NOW);
    assert!(m.clock_view(&wall, NOW).no_server);
    connect(&mut m);
    post(&mut m, &found());
    let clock = m.clock_view(&wall, NOW);
    assert!(!clock.no_server);
    assert_ne!(m.play_view(NOW).card, PlayCard::Warn);
    assert!(!m.server_missing());
}
