//! Fingers on the LMS server page and on the Clock of a player without a server.

use melosik_core::{
    AlarmsOwner, ServerAddress, ServerCommand, ServerOutcome, ServerView, UiUpdate,
};

use super::keyboard::{CLOSE, Shown, apply, text};
use super::*;
use crate::keyboard::keys::Key;

/// The rows of the Clock, and the buttons of a page without a list, at scale 1.
const SEARCH_ROW: (f32, f32) = (300.0, 535.0);
const ENTER_ROW: (f32, f32) = (300.0, 638.0);
const MAIN: (f32, f32) = (360.0, 556.0);
const OTHER: (f32, f32) = (360.0, 660.0);
/// The button of the Alarms page without an alarm.
const ADD_FIRST: (f32, f32) = (360.0, 472.0);

fn list_row(index: u8) -> (f32, f32) {
    (300.0, 150.0 + 103.0 * f32::from(index))
}

fn touch(ui: &AppWindow, (x, y): (f32, f32)) {
    tap(ui, x, y);
    render_capture(ui, 720, 720).unwrap();
}

/// What the server page asked since the last call.
fn asked(sink: &Sink) -> Vec<ServerCommand> {
    let sent = sink.sent.take();
    let server = |c| match c {
        UiCommand::Server(command) => Some(command),
        _ => None,
    };
    sent.into_iter().filter_map(server).collect()
}

fn attempt(sink: &Sink) -> (u32, Option<ServerAddress>) {
    match &asked(sink)[..] {
        [ServerCommand::Choose { attempt, server }] => (*attempt, server.clone()),
        other => panic!("{other:?}"),
    }
}

/// Types on the keyboard shown and taps its send key.
fn send(ui: &AppWindow, model: &RefCell<Model>, typed: &str) {
    let key = {
        let mut model = model.borrow_mut();
        let keyboard = model.keyboard_mut().unwrap();
        for c in typed.chars() {
            keyboard.press(Key::Char(c));
        }
        let lang = model.lang();
        let keys = model.keyboard().unwrap().keys(lang);
        keys.iter().position(|k| k.key == Key::Send).unwrap()
    };
    ui.invoke_keyboard_typed(i32::try_from(key).unwrap());
    render_capture(ui, 720, 720).unwrap();
}

fn shown(ui: &AppWindow) -> ServerStage {
    ui.get_server().stage
}

/// The page of a scene, as it is once opened.
fn page(name: &str) -> Shown {
    let shown = alarms_with_sink(name);
    assert_eq!(shown.0.get_page(), Page::Server);
    shown
}

#[test]
fn search_again_on_the_clock_searches_at_once() {
    let (ui, _model, sink) = alarms_with_sink("clock-no-server");
    touch(&ui, SEARCH_ROW);
    assert_eq!(asked(&sink), [ServerCommand::Search]);
    assert_eq!(ui.get_page(), Page::Clock);
    sink.full.set(true);
    touch(&ui, SEARCH_ROW);
    sink.full.set(false);
    touch(&ui, SEARCH_ROW);
    assert_eq!(asked(&sink), [ServerCommand::Search]);
}

#[test]
fn the_key_of_now_playing_searches_without_a_server() {
    let (ui, _model, sink) = alarms_with_sink("now-no-server");
    ui.invoke_retry();
    assert_eq!(asked(&sink), [ServerCommand::Search]);
}

#[test]
fn enter_a_server_on_the_clock_refuses_a_malformed_address_then_tries_a_good_one() {
    let (ui, model, sink) = alarms_with_sink("clock-no-server");
    touch(&ui, ENTER_ROW);
    assert_eq!(ui.get_page(), Page::Server);
    assert!(ui.get_keyboard().open);
    assert_eq!(ui.get_keyboard_page(), Page::Server);
    asked(&sink);
    send(&ui, &model, "192.168.1.300");
    assert_eq!(ui.get_keyboard_field().error, "Not a valid address");
    assert_eq!(text(&model), "192.168.1.300");
    assert_eq!(asked(&sink), []);

    model
        .borrow_mut()
        .keyboard_mut()
        .unwrap()
        .press(Key::Delete);
    send(&ui, &model, "");
    let (_, server) = attempt(&sink);
    let server = server.unwrap();
    assert_eq!(server.host, "192.168.1.30");
    assert!(!ui.get_keyboard().open);
    assert!(ui.get_server().bare);
}

#[test]
fn close_leaves_the_address_entry_opened_from_the_clock() {
    let (ui, _model, _sink) = alarms_with_sink("clock-no-server");
    touch(&ui, ENTER_ROW);
    touch(&ui, CLOSE);
    assert_eq!(ui.get_page(), Page::Clock);
    assert!(!ui.get_keyboard().open);
}

#[test]
fn a_server_of_the_list_is_tried_and_cancel_returns_to_the_list() {
    let (ui, _model, sink) = page("server-list");
    touch(&ui, list_row(2));
    let (_, server) = attempt(&sink);
    assert_eq!(server.unwrap().host, "192.168.1.42");
    assert_eq!(shown(&ui), ServerStage::State);
    assert_eq!(ui.get_server().head, "Connecting to 192.168.1.42:9000…");
    touch(&ui, OTHER);
    assert_eq!(asked(&sink), [ServerCommand::Cancel]);
    assert_eq!(shown(&ui), ServerStage::List);
}

#[test]
fn the_last_row_opens_the_address_entry_and_close_returns_to_the_list() {
    let (ui, _model, sink) = page("server-list");
    touch(&ui, list_row(3));
    assert!(ui.get_keyboard().open);
    touch(&ui, CLOSE);
    assert!(!ui.get_keyboard().open);
    assert_eq!(
        (ui.get_page(), shown(&ui)),
        (Page::Server, ServerStage::List)
    );
    assert_eq!(asked(&sink), []);
}

#[test]
fn a_silent_server_offers_its_address_again_or_the_automatic_search() {
    let (ui, model, sink) = page("server-not-answering");
    touch(&ui, MAIN);
    assert!(ui.get_keyboard().open);
    assert_eq!(text(&model), "192.168.1.30");
    touch(&ui, CLOSE);
    assert_eq!(
        ui.get_server().head,
        "192.168.1.30:9000 is not answering",
        "the page the entry came from"
    );
    // The automatic search never stopped: there is nothing to try again.
    touch(&ui, OTHER);
    assert_eq!(shown(&ui), ServerStage::List);
    assert_eq!(asked(&sink), []);
}

#[test]
fn the_answer_of_a_server_shows_it_in_the_list() {
    let (ui, model, sink) = page("server-list");
    touch(&ui, list_row(2));
    let (attempt, chosen) = attempt(&sink);
    let view = ServerView {
        chosen,
        outcome: Some((attempt, ServerOutcome::Connected("Attic NAS".into()))),
        ..Default::default()
    };
    let at = Duration::from_secs(100);
    apply(&ui, &model, &UiUpdate::Server(view), at);
    assert_eq!(shown(&ui), ServerStage::List);
    assert_eq!(ui.get_server().toast, "Connected to Attic NAS");
    let end = model.borrow().server_hide_at(at).unwrap();
    present(&ui, &model.borrow(), &scenes::all()[0].wall, end);
    assert_eq!(ui.get_server().toast, "");
}

#[test]
fn a_queue_that_is_full_does_not_leave_the_page_connecting() {
    let (ui, _model, sink) = page("server-list");
    sink.full.set(true);
    touch(&ui, list_row(2));
    assert_eq!(
        ui.get_server().head,
        "192.168.1.42:9000 is not answering",
        "{:?}",
        shown(&ui)
    );
}

/// Two turns of the retry: the second one must have nothing left to send.
fn retried(sink: &Sink) -> Vec<ServerCommand> {
    render::advance_clock(OFFER_RETRY);
    render::advance_clock(OFFER_RETRY);
    asked(sink)
}

#[test]
fn a_refused_cancellation_is_sent_again() {
    for leaves in [false, true] {
        let (ui, _model, sink) = page("server-list");
        touch(&ui, list_row(2));
        attempt(&sink);
        sink.full.set(true);
        if leaves {
            ui.invoke_back();
            render_capture(&ui, 720, 720).unwrap();
            assert_ne!(ui.get_page(), Page::Server);
        } else {
            touch(&ui, OTHER);
            assert_eq!(shown(&ui), ServerStage::List, "not shown as refused");
        }
        assert_eq!(retried(&sink), []);
        sink.full.set(false);
        assert_eq!(retried(&sink), [ServerCommand::Cancel], "{leaves}");
    }
}

#[test]
fn a_new_attempt_replaces_a_refused_cancellation() {
    let (ui, _model, sink) = page("server-list");
    touch(&ui, list_row(2));
    attempt(&sink);
    sink.full.set(true);
    touch(&ui, OTHER);
    sink.full.set(false);
    touch(&ui, list_row(1));
    attempt(&sink);
    assert_eq!(retried(&sink), []);
}

#[test]
fn a_refused_attempt_keeps_the_cancellation_owed() {
    let (ui, _model, sink) = page("server-list");
    touch(&ui, list_row(2));
    attempt(&sink);
    sink.full.set(true);
    touch(&ui, OTHER);
    touch(&ui, list_row(1));
    sink.full.set(false);
    assert_eq!(retried(&sink), [ServerCommand::Cancel]);
}

#[test]
fn no_server_found_offers_the_search_and_the_entry() {
    let (ui, _model, sink) = page("server-none");
    assert_eq!(ui.get_server().head, "No server found");
    touch(&ui, MAIN);
    assert_eq!(asked(&sink), [ServerCommand::Search]);
    touch(&ui, OTHER);
    assert!(ui.get_keyboard().open);
}

#[test]
fn a_server_set_at_start_up_cannot_be_changed() {
    let (ui, _model, sink) = page("server-fixed");
    assert_eq!(ui.get_server().main, "Set at start-up");
    for row in 0..5 {
        touch(&ui, list_row(row));
    }
    assert_eq!(asked(&sink), []);
    assert_eq!(shown(&ui), ServerStage::Fixed);
}

#[test]
fn the_settings_row_opens_the_page_which_searches_at_once() {
    let (ui, _model, sink) = alarms_with_sink("settings");
    touch(&ui, settings_row(&ui, Setting::Server));
    assert_eq!(asked(&sink), [ServerCommand::Search]);
    assert_eq!(ui.get_server().head, "Searching for servers…");
    touch(&ui, CLOSE);
    assert_eq!(ui.get_page(), Page::Settings);
    assert_eq!(shown(&ui), ServerStage::None);
    assert_eq!(asked(&sink), []);
}

#[test]
fn the_alarm_rows_wait_for_the_list_of_the_new_server() {
    let connected = UiUpdate::Connection(melosik_core::ConnectionState::Connected {
        version: "9".into(),
    });
    for (list, empty) in [("alarms", false), ("alarms-empty", true)] {
        let (ui, model, sink) = alarms_with_sink(list);
        let apply = |update: &UiUpdate| {
            model.borrow_mut().apply(update, Duration::ZERO);
            let wall = &scenes::all()[0].wall;
            present(&ui, &model.borrow(), wall, Duration::ZERO);
            render_capture(&ui, 720, 720).unwrap();
        };
        let add = || {
            let at = if ui.get_alarms().rows.row_count() == 0 {
                ADD_FIRST
            } else {
                ADD
            };
            tap(&ui, at.0, at.1);
            assert!(ui.get_editor().open);
            let ok = ui.get_editor().ok_enabled;
            tap(&ui, BACK.0, BACK.1);
            ok
        };
        apply(&UiUpdate::ServerChanged);
        apply(&UiUpdate::AlarmsOf(AlarmsOwner::Unread));
        apply(&connected);
        assert_eq!(ui.get_alarms().rows.row_count() == 0, empty);
        if !empty {
            tap(&ui, SWITCH.0, SWITCH.1);
        }
        assert_eq!(super::asked(&sink), []);
        assert!(!add());
        apply(&UiUpdate::Alarms(Vec::new()));
        apply(&UiUpdate::AlarmsOf(AlarmsOwner::Joined));
        assert_eq!(ui.get_alarms().rows.row_count(), 0);
        assert!(add());
    }
}
