//! The keyboard and the name page while their page slides, on a clock the test moves.

use melosik_core::{AmbientView, LmsAction, LmsAnswer, LmsReply, RingSound, Ringing, UiUpdate};
use slint::platform::WindowEvent;

use super::keyboard::{
    CLOSE, FORMS, Shown, apply, both, caret, hit, letter_key, opened, text, type_in,
};
use super::slide::{
    assert_side_by_side, front_x, later, refresh, rest, slide_time, tap_seen, width,
};
use super::*;
use crate::keyboard::keys::Key;

/// In the text of the field, on its first letters.
const FIELD: (f32, f32) = (130.0, 44.0);

fn ring(on: bool) -> UiUpdate {
    UiUpdate::AlarmRinging(on.then(|| Ringing {
        id: "1".into(),
        sound: RingSound::Server,
    }))
}

fn asleep() -> UiUpdate {
    UiUpdate::Ambient(AmbientView::NightClock)
}

/// The answer of LMS to the name last asked.
fn saved(sink: &Sink) -> UiUpdate {
    let sent = sink.sent.borrow();
    let ticket = sent.iter().rev().find_map(|command| match command {
        UiCommand::Lms(request) => Some(request.ticket),
        _ => None,
    });
    UiUpdate::Answer(LmsAnswer {
        ticket: ticket.unwrap(),
        result: Ok(LmsReply::Done),
    })
}

/// Settings, its Player row just tapped: the keyboard on its way in.
pub(super) fn entering(size: (u32, u32)) -> Shown {
    let (ui, model, sink) = alarms_at(size, "settings");
    let (x, y) = settings_row(&ui, Setting::Player);
    tap(&ui, x, y);
    later(&ui, slide_time(&ui) / 5);
    assert!(ui.get_sliding());
    (ui, model, sink)
}

/// The popup of the last key and its colour gone.
fn quiet(ui: &AppWindow) -> Vec<slint::Rgb8Pixel> {
    ui.window().dispatch_event(WindowEvent::PointerExited);
    render::advance_clock(Duration::ZERO);
    render::advance_clock(Duration::from_millis(200));
    rest(ui)
}

fn assert_closed(ui: &AppWindow) {
    assert_eq!(ui.get_keyboard(), KeyboardData::default());
    assert_eq!(ui.get_keyboard_field(), FieldData::default());
    assert_eq!(ui.get_player_name(), NameData::default());
}

/// Taps every kind of key and the field where the slide has them, those on the screen.
fn tap_keys(ui: &AppWindow, keys: &[(f32, f32)]) {
    let moved = front_x(ui);
    let mut on_screen = 0;
    for (x, y) in keys {
        if x + moved < width(ui) {
            on_screen += 1;
            tap(ui, x + moved, *y);
        }
    }
    assert!(on_screen > 1, "{moved}");
}

fn all_keys(ui: &AppWindow, model: &RefCell<Model>) -> Vec<(f32, f32)> {
    [
        Key::Char('q'),
        Key::Char('w'),
        Key::Char(' '),
        Key::Shift,
        Key::Delete,
        Key::Send,
    ]
    .into_iter()
    .map(|key| letter_key(ui, model, key))
    .chain([FIELD])
    .collect()
}

#[test]
fn the_keyboard_slides_in_and_out_with_what_it_shows() {
    for size in FORMS {
        // Before the window under test: the last one created is the one drawn.
        let empty = rest(&opened(size).0);
        let (ui, model, sink) = alarms_at(size, "settings");
        // Before the picture: the list scrolls to show the row.
        let player = settings_row(&ui, Setting::Player);
        let settings = rest(&ui);
        let part = slide_time(&ui) / 5;
        let pressed = tap_seen(&ui, player);
        assert!(pressed != settings);
        assert!(later(&ui, Duration::ZERO) == pressed, "nothing jumps");
        assert_eq!(knob_uses(&sink), [true], "from the start of the slide");
        let coming = later(&ui, part);
        assert_side_by_side(&ui, &coming, &pressed, &empty);
        rest(&ui);

        type_in(&ui, &model, "xy");
        let typed = quiet(&ui);
        assert!(typed != empty);
        let field = ui.get_keyboard_field();
        assert_eq!(field.first, "Kitchenxy");
        let pressed = tap_seen(&ui, CLOSE);
        assert!(pressed != typed);
        assert_eq!(ui.get_page(), Page::Settings);
        assert!(later(&ui, Duration::ZERO) == pressed, "nothing jumps");
        assert_eq!(knob_uses(&sink), [true, false], "not at the end");
        assert!(model.borrow().keyboard().is_none());
        let going = later(&ui, part);
        assert_side_by_side(&ui, &going, &settings, &pressed);
        assert_eq!(ui.get_keyboard_field(), field);
        assert!(rest(&ui) == settings);
        assert_closed(&ui);
        assert!(asked(&sink).is_empty());
        assert_eq!(knob_uses(&sink), [true, false]);
    }
}

#[test]
fn no_key_answers_while_the_keyboard_slides_in() {
    for size in FORMS {
        let (ui, model, sink) = alarms_at(size, "settings");
        let (x, y) = settings_row(&ui, Setting::Player);
        tap(&ui, x, y);
        later(&ui, slide_time(&ui) / 5);
        let keys = all_keys(&ui, &model);
        let field = ui.get_keyboard_field();
        for by in [Duration::ZERO, slide_time(&ui) / 3] {
            later(&ui, by);
            assert!(ui.get_sliding());
            tap_keys(&ui, &keys);
            assert_eq!(ui.get_page(), Page::PlayerName);
            assert_eq!(text(&model), "Kitchen");
            assert_eq!(ui.get_keyboard_field(), field, "neither text nor cursor");
        }
        let arrived = rest(&ui);
        assert!(arrived == quiet(&ui), "no popup came with a tap");
        assert!(asked(&sink).is_empty());
        hit(&ui, &model, Key::Char('q'));
        assert_eq!(text(&model), "Kitchenq");
        tap(&ui, FIELD.0, FIELD.1);
        assert!(caret(&ui) < field.caret_x);
    }
}

#[test]
fn no_key_answers_while_the_keyboard_slides_out() {
    for (ui, model, sink) in both(opened) {
        let keys = all_keys(&ui, &model);
        let field = ui.get_keyboard_field();
        tap(&ui, CLOSE.0, CLOSE.1);
        for by in [Duration::ZERO, slide_time(&ui) / 10] {
            later(&ui, by);
            assert!(ui.get_sliding());
            tap_keys(&ui, &keys);
            assert_eq!(ui.get_page(), Page::Settings);
            assert_eq!(ui.get_keyboard_field(), field);
        }
        rest(&ui);
        assert_eq!(ui.get_page(), Page::Settings);
        assert!(asked(&sink).is_empty());
    }
}

#[test]
fn close_answers_while_the_keyboard_slides_in() {
    for (ui, _model, sink) in both(entering) {
        let front = ui.get_front();
        tap(&ui, CLOSE.0 + front_x(&ui), CLOSE.1);
        assert_eq!(ui.get_page(), Page::Settings);
        assert!((ui.get_front() - front).abs() < 0.01, "turned round");
        later(&ui, Duration::ZERO);
        assert!(ui.get_keyboard().open, "kept until it is out");
        assert_eq!(knob_uses(&sink), [true, false]);
        rest(&ui);
        assert_closed(&ui);
    }
}

#[test]
fn a_key_held_when_the_page_is_left_leaves_no_popup() {
    for (ui, model, sink) in both(opened) {
        let calm = quiet(&ui);
        let at = letter_key(&ui, &model, Key::Char('n'));
        // The corner side of the popup, above the key and clear of its letter.
        let corner = (at.1 as usize - 60) * width(&ui) as usize + at.0 as usize - 80;
        let row = settings_row(&ui, Setting::Player);
        // Opened again during the exit, then after it.
        for turned in [true, false] {
            press(&ui, at);
            assert!(luma(rest(&ui)[corner]) > 3 * 200);
            assert_eq!(ui.get_keyboard_field().first, "Kitchenn");
            ui.invoke_back();
            assert!(later(&ui, Duration::ZERO)[corner] == calm[corner]);
            if turned {
                later(&ui, slide_time(&ui) / 5);
                ui.invoke_open(Page::PlayerName);
                assert!(ui.get_sliding());
                assert!(rest(&ui)[corner] == calm[corner]);
                release(&ui, at);
            } else {
                rest(&ui);
                release(&ui, at);
                assert_eq!(ui.get_page(), Page::Settings);
                tap(&ui, row.0, row.1);
            }
            assert!(quiet(&ui) == calm);
            assert_eq!(text(&model), "Kitchen");
        }
        assert!(asked(&sink).is_empty());
    }
}

#[test]
fn a_key_held_when_the_alarm_rings_leaves_no_popup() {
    for (ui, model, _sink) in both(opened) {
        let at = letter_key(&ui, &model, Key::Char('n'));
        press(&ui, at);
        release(&ui, at);
        let typed = quiet(&ui);
        press(&ui, at);
        refresh(&ui, &model, &ring(true));
        rest(&ui);
        release(&ui, at);
        quiet(&ui);
        refresh(&ui, &model, &ring(false));
        rest(&ui);
        hit(&ui, &model, Key::Delete);
        assert!(quiet(&ui) == typed);
        assert_eq!(text(&model), "Kitchenn");
    }
}

#[test]
fn the_keyboard_opened_again_while_it_leaves_is_live() {
    for (ui, model, sink) in both(opened) {
        type_in(&ui, &model, "x");
        tap(&ui, CLOSE.0, CLOSE.1);
        // Up to the middle of the row on the screen, whichever column of a wide page it is in.
        let (x, y) = settings_row(&ui, Setting::Player);
        let row_x = |ui: &AppWindow| x - width(ui) * ui.get_front();
        while row_x(&ui) < 8.0 {
            later(&ui, slide_time(&ui) / 20);
        }
        assert!(ui.get_sliding());
        let front = ui.get_front();
        tap(&ui, row_x(&ui), y);
        assert_eq!(ui.get_page(), Page::PlayerName);
        assert!((ui.get_front() - front).abs() < 0.01, "turned round");
        rest(&ui);
        assert_eq!(knob_uses(&sink), [true, false, true]);
        assert_eq!(ui.get_keyboard_field().first, "Kitchen");
        type_in(&ui, &model, "s");
        assert_eq!(ui.get_keyboard_field().first, "Kitchens");
    }
}

#[test]
fn a_saved_name_slides_out_and_the_page_opened_again_stays() {
    for (ui, model, sink) in both(opened) {
        hit(&ui, &model, Key::Send);
        rest(&ui);
        let saving = rest(&ui);
        refresh(&ui, &model, &saved(&sink));
        assert!(later(&ui, Duration::ZERO) == saving, "nothing jumps");
        assert_eq!(ui.get_page(), Page::Settings);
        later(&ui, slide_time(&ui) / 5);
        assert!(ui.get_sliding());
        assert_eq!(ui.get_player_name().text, "Saving…");
        ui.invoke_open(Page::PlayerName);
        rest(&ui);
        assert_eq!(ui.get_page(), Page::PlayerName);
        assert!(ui.get_keyboard().open);
        assert_eq!(asked(&sink), [LmsAction::Rename("Kitchen".into())]);
    }
}

#[test]
fn an_answer_during_the_exit_changes_nothing_shown() {
    for (ui, model, sink) in both(opened) {
        hit(&ui, &model, Key::Send);
        rest(&ui);
        let shown = ui.get_player_name();
        ui.invoke_back();
        later(&ui, slide_time(&ui) / 5);
        refresh(&ui, &model, &saved(&sink));
        assert!(ui.get_sliding());
        assert_eq!(ui.get_player_name(), shown);
        rest(&ui);
        assert_eq!(ui.get_page(), Page::Settings);
        assert_closed(&ui);
    }
}

/// What the player tells meanwhile leaves every key, and the field, as they are drawn.
#[test]
fn an_update_during_the_slide_draws_no_key_again() {
    for (ui, model, _sink) in both(entering) {
        let update = UiUpdate::AlarmDefaultVolume(Some(50));
        for leaves in [false, true] {
            if leaves {
                rest(&ui);
                ui.invoke_back();
                later(&ui, slide_time(&ui) / 5);
            }
            assert!(ui.get_sliding());
            let (keys, field) = (ui.get_keyboard_keys(), ui.get_keyboard_field());
            assert!(keys.row_count() > 20);
            refresh(&ui, &model, &update);
            let drawn = render::damage(|| refresh(&ui, &model, &update));
            // Settings, beside it, tells the new volume.
            let left = front_x(&ui);
            assert!(
                drawn
                    .iter()
                    .all(|(x, _, w, _)| (x + w) as f32 <= left + 1.0),
                "{leaves} {left} {drawn:?}"
            );
            assert!(ui.get_keyboard_keys() == keys, "the same rows");
            assert_eq!(ui.get_keyboard_field(), field);
        }
    }
}

#[test]
fn an_alarm_ends_the_slide_of_the_keyboard() {
    for (ui, model, sink) in both(entering) {
        refresh(&ui, &model, &ring(true));
        render::advance_clock(Duration::ZERO);
        assert!(!ui.get_sliding());
        assert_eq!(ui.get_page(), Page::PlayerName);
        assert_eq!(knob_uses(&sink), [true, false]);
        apply(&ui, &model, &ring(false), Duration::ZERO);
        assert_eq!(knob_uses(&sink), [true, false, true]);
        type_in(&ui, &model, "s");
        assert_eq!(ui.get_keyboard_field().first, "Kitchens");

        tap(&ui, CLOSE.0, CLOSE.1);
        later(&ui, slide_time(&ui) / 5);
        refresh(&ui, &model, &ring(true));
        render::advance_clock(Duration::ZERO);
        assert!(!ui.get_sliding());
        assert_eq!(ui.get_page(), Page::Settings);
        assert_closed(&ui);
        apply(&ui, &model, &ring(false), Duration::ZERO);
        assert_eq!(knob_uses(&sink), [true, false, true, false]);
    }
}

#[test]
fn the_night_ends_the_slide_of_the_keyboard() {
    for size in FORMS {
        for leaves in [false, true] {
            let (ui, model, sink) = entering(size);
            if leaves {
                rest(&ui);
                ui.invoke_back();
                later(&ui, slide_time(&ui) / 5);
            }
            refresh(&ui, &model, &asleep());
            render::advance_clock(Duration::ZERO);
            assert!(!ui.get_sliding());
            assert_eq!(ui.get_page(), Page::Clock);
            assert_closed(&ui);
            assert!(model.borrow().keyboard().is_none());
            assert_eq!(knob_uses(&sink), [true, false]);
            assert!(asked(&sink).is_empty());
        }
    }
}
