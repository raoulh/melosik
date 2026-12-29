//! The queue saved as a playlist, from the name typed to the page left.

use melosik_core::{LmsAction, LmsAnswer, LmsFailure, LmsReply, QueueSaved, UiUpdate};

use super::keyboard::{CLOSE, FORMS, Shown, apply, both, caret, hit, letter_key, text, type_in};
use super::slide::{assert_side_by_side, later, rest, slide_time, width};
use super::*;
use crate::browse_screen::{BrowseScreen, wire_browse};
use crate::keyboard::keys::Key;
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::sheet_screen::{SheetScreen, wire_sheet};

/// The keys of the confirmation, in the centered square at scale 1.
const CANCEL: (f32, f32) = (198.0, 548.0);
const REPLACE: (f32, f32) = (522.0, 548.0);

fn tap_question(ui: &AppWindow, (x, y): (f32, f32)) {
    tap(ui, x + (width(ui) - 720.0) / 2.0, y);
}

/// The page of the name, over the one it was opened from.
fn opened(size: (u32, u32)) -> Shown {
    let (ui, model, sink) = alarms_at(size, "settings");
    ui.invoke_open(Page::PlaylistName);
    rest(&ui);
    assert!(ui.get_keyboard().open, "the page shows its keyboard");
    (ui, model, sink)
}

/// The page once "road" was sent.
fn sent(size: (u32, u32)) -> Shown {
    let (ui, model, sink) = opened(size);
    type_in(&ui, &model, "road");
    hit(&ui, &model, Key::Send);
    rest(&ui);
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
    rest(ui);
}

fn ended(how: QueueSaved) -> Result<LmsReply, LmsFailure> {
    Ok(LmsReply::QueueSaved(how))
}

#[test]
fn the_name_of_a_playlist_is_asked_on_an_empty_field() {
    for (ui, model, _sink) in both(opened) {
        assert_eq!(text(&model), "");
        assert_eq!(ui.get_keyboard().placeholder, "Playlist name");
        assert_eq!(ui.get_page(), Page::PlaylistName);
    }
}

#[test]
fn a_saved_playlist_closes_its_page() {
    for shown in both(sent) {
        assert_eq!(shown.0.get_page(), Page::PlaylistName);
        answer(&shown, ended(QueueSaved::Saved));
        assert_eq!(shown.0.get_page(), Page::Settings);
        assert!(!shown.0.get_keyboard().open);
    }
}

#[test]
fn a_taken_name_is_replaced_from_its_confirmation() {
    for shown in both(sent) {
        let (ui, model, sink) = &shown;
        answer(&shown, ended(QueueSaved::Exists));
        let confirm = ui.get_playlist_confirm();
        assert!(confirm.open);
        assert_eq!(confirm.title, "Replace this playlist?");
        assert_eq!(confirm.detail, "road");
        let (x, y) = letter_key(ui, model, Key::Char('a'));
        tap(ui, x, y);
        assert_eq!(text(model), "road", "the keyboard is under the question");

        tap_question(ui, REPLACE);
        assert_eq!(asked(sink), [save("road", false), save("road", true)]);
        assert!(!ui.get_playlist_confirm().open);
        answer(&shown, ended(QueueSaved::Saved));
        assert_eq!(ui.get_page(), Page::Settings);
    }
}

#[test]
fn a_saved_playlist_closes_its_page_and_has_its_banner() {
    for shown in both(sent) {
        let ui = &shown.0;
        let screens = screens(&shown);
        tick(&shown, &screens, QueueSaved::Exists);
        assert!(ui.get_playlist_confirm().open);
        assert!(!ui.get_toast().shown);

        tap_question(ui, REPLACE);
        tick(&shown, &screens, QueueSaved::Saved);
        assert_eq!(ui.get_page(), Page::Settings);
        assert!(!ui.get_playlist_confirm().open);
        let toast = ui.get_toast();
        assert!(toast.shown && !toast.error);
        assert_eq!(toast.title, "Playlist saved");
    }
}

#[test]
fn a_playlist_saved_once_its_page_was_left_has_its_banner() {
    for shown in both(sent) {
        let screens = screens(&shown);
        shown.0.invoke_back();
        rest(&shown.0);
        tick(&shown, &screens, QueueSaved::Saved);
        assert_eq!(shown.0.get_page(), Page::Settings);
        assert!(shown.0.get_toast().shown);
    }
}

#[test]
fn cancel_and_back_leave_the_confirmation_for_the_keyboard() {
    for shown in both(sent) {
        let (ui, model, sink) = &shown;
        let leave: [&dyn Fn(); 2] = [&|| tap_question(ui, CANCEL), &|| ui.invoke_back()];
        for leave in leave {
            answer(&shown, ended(QueueSaved::Exists));
            assert!(ui.get_playlist_confirm().open);
            leave();
            rest(ui);
            assert!(!ui.get_playlist_confirm().open);
            assert_eq!(ui.get_page(), Page::PlaylistName);
            assert_eq!(text(model), "road");
            hit(ui, model, Key::Send);
        }
        assert!(asked(sink).iter().all(|a| *a == save("road", false)));
    }
}

#[test]
fn a_failed_save_says_why_in_the_field_and_can_be_sent_again() {
    for shown in both(sent) {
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
}

#[test]
fn a_full_queue_says_the_playlist_is_not_saved() {
    for (ui, model, sink) in both(opened) {
        type_in(&ui, &model, "road");
        sink.full.set(true);
        hit(&ui, &model, Key::Send);
        assert_eq!(ui.get_keyboard_field().error, "Not saved");
        sink.full.set(false);
        hit(&ui, &model, Key::Send);
        let shown = (ui, model, sink);
        answer(&shown, ended(QueueSaved::Exists));
        shown.2.full.set(true);
        tap_question(&shown.0, REPLACE);
        assert!(!shown.0.get_playlist_confirm().open);
        assert_eq!(shown.0.get_keyboard_field().error, "Not saved");
    }
}

#[test]
fn close_drops_the_name_of_the_playlist() {
    for (ui, model, sink) in both(opened) {
        type_in(&ui, &model, "road");
        tap(&ui, CLOSE.0, CLOSE.1);
        rest(&ui);
        assert_eq!(ui.get_page(), Page::Settings);
        assert!(asked(&sink).is_empty());
        ui.invoke_open(Page::PlaylistName);
        rest(&ui);
        assert_eq!(text(&model), "");
    }
}

#[test]
fn the_page_of_the_name_keeps_its_keyboard_until_it_is_out() {
    for size in FORMS {
        let (ui, _model, _sink) = alarms_at(size, "settings");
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
}

#[test]
fn the_spaces_of_a_long_name_count_in_the_width_of_its_lines() {
    for (ui, model, _sink) in both(opened) {
        type_in(&ui, &model, "ab");
        let before = caret(&ui);
        hit(&ui, &model, Key::Char(' '));
        assert!(caret(&ui) > before, "the cursor moves with a space");

        // As many letters as a name holds must fill the field.
        let word = if ui.get_wide() { "mm" } else { "a" };
        while ui.get_keyboard_field().lines == 1 {
            assert!(text(&model).chars().count() < 60);
            type_in(&ui, &model, word);
            hit(&ui, &model, Key::Char(' '));
        }
        let first = ui.get_keyboard_field().first;
        let drawn = ui.invoke_text_width(first.clone());
        assert!(
            drawn <= ui.get_keyboard_line_w(),
            "{first:?} is {drawn} wide"
        );
    }
}

#[test]
fn a_long_name_stays_readable_beside_the_reason() {
    for shown in both(opened) {
        let (ui, model, _) = &shown;
        // Two lines beside the reason, a single one across the whole field.
        let widest = ui.invoke_text_width("mm".into());
        let letters = if ui.get_wide() {
            "mw"
        } else {
            "abcdefghijklmnopqrstuvwxyz"
        };
        for c in letters.chars().cycle() {
            assert!(text(model).chars().count() < 60);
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
        let start = if ui.get_wide() { 133.0 } else { 105.0 };
        tap(ui, start, 63.0);
        let field = ui.get_keyboard_field();
        assert_eq!((field.caret_line, field.caret_x), (1, 0.0));
        let before = field.first.chars().count();
        assert_eq!(model.borrow().keyboard().unwrap().field().cursor(), before);

        type_in(ui, model, "z");
        let field = ui.get_keyboard_field();
        assert_eq!((field.lines, field.error.as_str()), (1, ""));
    }
}
