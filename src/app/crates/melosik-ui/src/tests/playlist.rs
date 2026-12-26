//! The queue saved as a playlist, from the name typed to the page left.

use melosik_core::{LmsAction, LmsAnswer, LmsFailure, LmsReply, QueueSaved, UiUpdate};

use super::keyboard::{CLOSE, Shown, apply, caret, hit, letter_key, text, type_in};
use super::slide::{assert_side_by_side, later, rest, slide_time};
use super::*;
use crate::browse_screen::{BrowseScreen, wire_browse};
use crate::keyboard::keys::Key;
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::sheet_screen::{SheetScreen, wire_sheet};

/// The keys of the confirmation, at scale 1.
const CANCEL: (f32, f32) = (198.0, 548.0);
const REPLACE: (f32, f32) = (522.0, 548.0);

/// The page of the name, over the one it was opened from.
fn opened() -> Shown {
    let (ui, model, sink) = alarms_with_sink("settings");
    ui.invoke_open(Page::PlaylistName);
    render_capture(&ui, 720, 720).unwrap();
    assert!(ui.get_keyboard().open, "the page shows its keyboard");
    (ui, model, sink)
}

/// The page once "road" was sent.
fn sent() -> Shown {
    let (ui, model, sink) = opened();
    type_in(&ui, &model, "road");
    hit(&ui, &model, Key::Send);
    render_capture(&ui, 720, 720).unwrap();
    assert_eq!(asked(&sink), [save("road", false)]);
    (ui, model, sink)
}

fn save(name: &str, replace: bool) -> LmsAction {
    LmsAction::QueueSave {
        name: name.into(),
        replace,
    }
}

fn answer((ui, model, sink): &Shown, result: Result<LmsReply, LmsFailure>) {
    apply(ui, model, &answered(sink, result), Duration::ZERO);
}

/// The answer to the last request.
fn answered(sink: &Sink, result: Result<LmsReply, LmsFailure>) -> UiUpdate {
    let ticket = sink.sent.borrow().iter().rev().find_map(|c| match c {
        UiCommand::Lms(request) => Some(request.ticket),
        _ => None,
    });
    let ticket = ticket.expect("a request");
    UiUpdate::Answer(LmsAnswer { ticket, result })
}

/// The other screens of the window of `shown`.
fn screens((ui, model, sink): &Shown) -> Screens {
    let browse = wire_browse(ui, BrowseScreen::new(Lang::En, sink.clone(), None));
    let queue = wire_queue(ui, QueueScreen::new(Lang::En, sink.clone(), None));
    let sheet = SheetScreen::new(Lang::En, sink.clone(), || Duration::ZERO);
    let sheet = wire_sheet(ui, sheet, browse.clone(), queue.clone(), model.clone());
    wire_pages(ui, browse, queue).with_sheet(sheet)
}

/// An answer as the application's tick hands it, to the screens and to the model.
fn tick((ui, model, sink): &Shown, screens: &Screens, how: QueueSaved) {
    let update = answered(sink, ended(how));
    screens.update(ui, &mut model.borrow_mut(), update, Duration::ZERO);
    let wall = &scenes::all()[0].wall;
    present(ui, &model.borrow(), wall, Duration::ZERO);
    render_capture(ui, 720, 720).unwrap();
}

fn ended(how: QueueSaved) -> Result<LmsReply, LmsFailure> {
    Ok(LmsReply::QueueSaved(how))
}

#[test]
fn the_name_of_a_playlist_is_asked_on_an_empty_field() {
    let (ui, model, _sink) = opened();
    assert_eq!(text(&model), "");
    assert_eq!(ui.get_keyboard().placeholder, "Playlist name");
    assert_eq!(ui.get_page(), Page::PlaylistName);
}

#[test]
fn a_saved_playlist_closes_its_page() {
    let shown = sent();
    assert_eq!(shown.0.get_page(), Page::PlaylistName);
    answer(&shown, ended(QueueSaved::Saved));
    assert_eq!(shown.0.get_page(), Page::Settings);
    assert!(!shown.0.get_keyboard().open);
}

#[test]
fn a_taken_name_is_replaced_from_its_confirmation() {
    let shown = sent();
    let (ui, model, sink) = &shown;
    answer(&shown, ended(QueueSaved::Exists));
    let confirm = ui.get_playlist_confirm();
    assert!(confirm.open);
    assert_eq!(confirm.title, "Replace this playlist?");
    assert_eq!(confirm.detail, "road");
    let (x, y) = letter_key(model, Key::Char('a'));
    tap(ui, x, y);
    assert_eq!(text(model), "road", "the keyboard is under the question");

    tap(ui, REPLACE.0, REPLACE.1);
    assert_eq!(asked(sink), [save("road", false), save("road", true)]);
    assert!(!ui.get_playlist_confirm().open);
    answer(&shown, ended(QueueSaved::Saved));
    assert_eq!(ui.get_page(), Page::Settings);
}

#[test]
fn a_saved_playlist_closes_its_page_and_has_its_banner() {
    let shown = sent();
    let ui = &shown.0;
    let screens = screens(&shown);
    tick(&shown, &screens, QueueSaved::Exists);
    assert!(ui.get_playlist_confirm().open);
    assert!(!ui.get_toast().shown);

    tap(ui, REPLACE.0, REPLACE.1);
    tick(&shown, &screens, QueueSaved::Saved);
    assert_eq!(ui.get_page(), Page::Settings);
    assert!(!ui.get_playlist_confirm().open);
    let toast = ui.get_toast();
    assert!(toast.shown && !toast.error);
    assert_eq!(toast.title, "Playlist saved");
}

#[test]
fn a_playlist_saved_once_its_page_was_left_has_its_banner() {
    let shown = sent();
    let screens = screens(&shown);
    shown.0.invoke_back();
    render_capture(&shown.0, 720, 720).unwrap();
    tick(&shown, &screens, QueueSaved::Saved);
    assert_eq!(shown.0.get_page(), Page::Settings);
    assert!(shown.0.get_toast().shown);
}

#[test]
fn cancel_and_back_leave_the_confirmation_for_the_keyboard() {
    let shown = sent();
    let (ui, model, sink) = &shown;
    let leave: [&dyn Fn(); 2] = [&|| tap(ui, CANCEL.0, CANCEL.1), &|| ui.invoke_back()];
    for leave in leave {
        answer(&shown, ended(QueueSaved::Exists));
        assert!(ui.get_playlist_confirm().open);
        leave();
        render_capture(ui, 720, 720).unwrap();
        assert!(!ui.get_playlist_confirm().open);
        assert_eq!(ui.get_page(), Page::PlaylistName);
        assert_eq!(text(model), "road");
        hit(ui, model, Key::Send);
    }
    assert!(asked(sink).iter().all(|a| *a == save("road", false)));
}

#[test]
fn a_failed_save_says_why_in_the_field_and_can_be_sent_again() {
    let shown = sent();
    let (ui, model, sink) = &shown;
    answer(&shown, ended(QueueSaved::Scanning));
    assert_eq!(ui.get_page(), Page::PlaylistName);
    assert_eq!(ui.get_keyboard_field().error, "Library scan running");
    assert_eq!(text(model), "road");
    hit(ui, model, Key::Send);
    assert_eq!(ui.get_keyboard_field().error, "");
    assert_eq!(asked(sink).len(), 2);

    answer(&shown, ended(QueueSaved::NoFolder));
    assert_eq!(ui.get_keyboard_field().error, "No playlist folder");
    type_in(ui, model, "s");
    assert_eq!(ui.get_keyboard_field().error, "");
}

#[test]
fn a_full_queue_says_the_playlist_is_not_saved() {
    let (ui, model, sink) = opened();
    type_in(&ui, &model, "road");
    sink.full.set(true);
    hit(&ui, &model, Key::Send);
    assert_eq!(ui.get_keyboard_field().error, "Not saved");
    sink.full.set(false);
    hit(&ui, &model, Key::Send);
    let shown = (ui, model, sink);
    answer(&shown, ended(QueueSaved::Exists));
    shown.2.full.set(true);
    tap(&shown.0, REPLACE.0, REPLACE.1);
    assert!(!shown.0.get_playlist_confirm().open);
    assert_eq!(shown.0.get_keyboard_field().error, "Not saved");
}

#[test]
fn close_drops_the_name_of_the_playlist() {
    let (ui, model, sink) = opened();
    type_in(&ui, &model, "road");
    tap(&ui, CLOSE.0, CLOSE.1);
    render_capture(&ui, 720, 720).unwrap();
    assert_eq!(ui.get_page(), Page::Settings);
    assert!(asked(&sink).is_empty());
    ui.invoke_open(Page::PlaylistName);
    render_capture(&ui, 720, 720).unwrap();
    assert_eq!(text(&model), "");
}

#[test]
fn the_page_of_the_name_keeps_its_keyboard_until_it_is_out() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let settings = rest(&ui);
    ui.invoke_open(Page::PlaylistName);
    let page = rest(&ui);
    assert!(ui.get_keyboard().open);
    ui.invoke_back();
    let part = slide_time(&ui) / 5;
    later(&ui, Duration::ZERO);
    assert_side_by_side(&ui, &later(&ui, part), &settings, &page);
    assert!(rest(&ui) == settings);
}

#[test]
fn the_spaces_of_a_long_name_count_in_the_width_of_its_lines() {
    let (ui, model, _sink) = opened();
    type_in(&ui, &model, "ab");
    let before = caret(&ui);
    hit(&ui, &model, Key::Char(' '));
    assert!(caret(&ui) > before, "the cursor moves with a space");

    while ui.get_keyboard_field().lines == 1 {
        type_in(&ui, &model, "a");
        hit(&ui, &model, Key::Char(' '));
    }
    let first = ui.get_keyboard_field().first;
    let drawn = ui.invoke_text_width(first.clone());
    assert!(
        drawn <= ui.get_keyboard_line_w(),
        "{first:?} is {drawn} wide"
    );
}

#[test]
fn a_long_name_stays_readable_beside_the_reason() {
    let shown = opened();
    let (ui, model, _) = &shown;
    // Two lines beside the reason, a single one across the whole field.
    let widest = ui.invoke_text_width("mm".into());
    for c in ('a'..='z').cycle() {
        if caret(ui) + widest > ui.get_keyboard_line_w() {
            break;
        }
        type_in(ui, model, &c.to_string());
    }
    let name = text(model);
    assert_eq!(ui.get_keyboard_field().lines, 1);
    hit(ui, model, Key::Send);
    answer(&shown, ended(QueueSaved::NoFolder));

    let field = ui.get_keyboard_field();
    let pad = 12.0;
    let reason = pad + ui.invoke_text_width(field.error.clone()) + pad;
    let room = pad + ui.get_keyboard_line_w() + pad - reason;
    for line in [&field.first, &field.second] {
        let end = pad + ui.invoke_text_width(line.clone());
        assert!(end <= room, "{line:?} ends at {end} of {room}");
    }
    assert_eq!(format!("{}{}", field.first, field.second), name);
    assert_eq!((field.lines, field.caret_line), (2, 1));

    // The start of the second line.
    tap(ui, 105.0, 63.0);
    let field = ui.get_keyboard_field();
    assert_eq!((field.caret_line, field.caret_x), (1, 0.0));
    let before = field.first.chars().count();
    assert_eq!(model.borrow().keyboard().unwrap().field().cursor(), before);

    type_in(ui, model, "z");
    let field = ui.get_keyboard_field();
    assert_eq!((field.lines, field.error.as_str()), (1, ""));
}
