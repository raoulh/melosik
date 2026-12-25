//! Fingers on the alarm rows, and the question of the Delete key.

use melosik_core::{LmsAction, LmsAnswer, LmsReply, LmsRequest, UiUpdate};
use slint::platform::WindowEvent;

use super::*;

/// At scale 1: the second row, the Delete key of the first, and the two keys of the question.
const ROW_2: (f32, f32) = (300.0, 280.0);
const KEY: (f32, f32) = (656.0, 160.0);
const NOT_IN_KEY: (f32, f32) = (560.0, 160.0);
const CANCEL: (f32, f32) = (212.0, 450.0);
const DELETE: (f32, f32) = (508.0, 450.0);

/// Three rows do not scroll, six do: Slint delivers the touches differently.
const LISTS: [&str; 2] = ["alarms", "alarms-six"];

/// Milliseconds between two moves. At 0 a whole flick reaches Slint before the press reaches
/// the rows of a list that scrolls.
const PACES: [u64; 3] = [0, 16, 60];

/// A finger along straight lines through `path`, eight moves per line.
pub(crate) fn finger(ui: &AppWindow, pace: u64, path: &[(f32, f32)]) {
    let turn = || render::advance_clock(Duration::from_millis(pace));
    press(ui, path[0]);
    turn();
    for line in path.windows(2) {
        for step in 1..=8_u8 {
            let part = f32::from(step) / 8.0;
            let at = |from: f32, to: f32| from + (to - from) * part;
            ui.window().dispatch_event(WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(
                    at(line[0].0, line[1].0),
                    at(line[0].1, line[1].1),
                ),
            });
            turn();
        }
    }
    release(ui, path[path.len() - 1]);
    // A touch screen has no pointer left once the finger is up.
    ui.window().dispatch_event(WindowEvent::PointerExited);
    turn();
}

fn from_row(dx: f32, dy: f32) -> [(f32, f32); 2] {
    [ROW, (ROW.0 + dx, ROW.1 + dy)]
}

/// The row open, if any. A row is either open or closed once the finger is up.
fn open_row(ui: &AppWindow) -> Option<i32> {
    let swipe = ui.get_alarm_swipe();
    assert_eq!(swipe.open, swipe.shown == 1.0);
    assert_eq!(swipe.open, swipe.shown > 0.0, "left half way");
    swipe.open.then_some(swipe.row)
}

#[test]
fn another_server_closes_the_question() {
    let (ui, model, sink) = asked("alarms");
    assert!(ui.get_confirm().open);
    model
        .borrow_mut()
        .apply(&UiUpdate::ServerChanged, Duration::ZERO);
    present(&ui, &model.borrow(), &scenes::all()[0].wall, Duration::ZERO);
    assert!(!ui.get_confirm().open);
    ui.invoke_confirm_ok();
    assert!(super::asked(&sink).is_empty());
}

#[test]
fn a_page_change_closes_the_question() {
    let (ui, model, _) = asked("alarms");
    ui.set_page(Page::Clock);
    // Slint runs the change handler on its next turn.
    render::advance_clock(Duration::ZERO);
    assert!(!ui.get_confirm().open);
    assert!(!model.borrow().delete_is_asked());
}

/// The list without its first row.
fn below_first_row(ui: &AppWindow) -> Vec<slint::Rgb8Pixel> {
    let all = render_capture(ui, 720, 720).unwrap().pixels;
    all[220 * 720..588 * 720].to_vec()
}

/// A list, its first row opened.
fn opened(list: &str) -> (AppWindow, Rc<RefCell<Model>>, Rc<Sink>) {
    let (ui, model, sink) = alarms_with_sink(list);
    finger(&ui, 16, &from_row(-200.0, 0.0));
    assert_eq!(open_row(&ui), Some(0));
    render_capture(&ui, 720, 720).unwrap();
    (ui, model, sink)
}

/// The question about the first alarm.
fn asked(list: &str) -> (AppWindow, Rc<RefCell<Model>>, Rc<Sink>) {
    let all = opened(list);
    tap(&all.0, KEY.0, KEY.1);
    assert!(all.0.get_confirm().open);
    render_capture(&all.0, 720, 720).unwrap();
    all
}

fn untouched(ui: &AppWindow, sink: &Sink) {
    assert_eq!(ui.get_page(), Page::Alarms);
    assert!(!ui.get_editor().open, "a swipe opened the editor");
    assert!(sink.sent.borrow().is_empty(), "a swipe moved a switch");
}

#[test]
fn a_swipe_left_past_half_of_the_key_opens_the_row() {
    let swipes = [
        (-40.0, None),
        (-60.0, None),
        (-70.0, Some(0)),
        (-300.0, Some(0)),
    ];
    for list in LISTS {
        for pace in PACES {
            for (dx, row) in swipes {
                let (ui, _model, sink) = alarms_with_sink(list);
                finger(&ui, pace, &from_row(dx, 0.0));
                assert_eq!(open_row(&ui), row, "{list}, {pace} ms, {dx}");
                untouched(&ui, &sink);
            }
        }
    }
}

#[test]
fn a_swipe_that_starts_on_the_switch_leaves_it_alone() {
    for list in LISTS {
        for pace in PACES {
            let (ui, _model, sink) = alarms_with_sink(list);
            finger(&ui, pace, &[SWITCH, (SWITCH.0 - 90.0, SWITCH.1)]);
            assert_eq!(open_row(&ui), Some(0), "{list}, {pace} ms");
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn an_oblique_swipe_does_not_scroll_the_list() {
    for list in LISTS {
        for pace in PACES {
            let (ui, _model, sink) = alarms_with_sink(list);
            let before = below_first_row(&ui);
            finger(&ui, pace, &from_row(-240.0, 50.0));
            assert_eq!(open_row(&ui), Some(0), "{list}, {pace} ms");
            assert!(below_first_row(&ui) == before, "{list}, {pace} ms");
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn a_swipe_that_turns_down_keeps_the_row() {
    for list in LISTS {
        for pace in PACES {
            let (ui, _model, sink) = alarms_with_sink(list);
            let before = below_first_row(&ui);
            finger(&ui, pace, &[ROW, (300.0, 160.0), (300.0, 400.0)]);
            assert!(below_first_row(&ui) == before, "{list}, {pace} ms");
            // A flick quicker than the delivery of its press, let go outside of the row, is lost.
            if pace > 0 {
                assert_eq!(open_row(&ui), Some(0), "{list}, {pace} ms");
            }
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn a_scroll_that_turns_sideways_opens_nothing() {
    for list in LISTS {
        for pace in PACES {
            let (ui, _model, sink) = alarms_with_sink(list);
            let before = below_first_row(&ui);
            finger(&ui, pace, &[(400.0, 500.0), (390.0, 380.0), (100.0, 380.0)]);
            assert_eq!(open_row(&ui), None, "{list}, {pace} ms");
            let scrolled = below_first_row(&ui) != before;
            assert_eq!(scrolled, list == "alarms-six", "{pace} ms");
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn a_closed_row_does_not_take_a_swipe_right() {
    for list in LISTS {
        for pace in PACES {
            let (ui, _model, sink) = alarms_with_sink(list);
            finger(&ui, pace, &from_row(200.0, 0.0));
            assert_eq!(open_row(&ui), None, "{list}, {pace} ms");
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn an_open_row_is_pushed_back() {
    for list in LISTS {
        for pace in PACES {
            let (ui, _model, sink) = opened(list);
            finger(&ui, pace, &from_row(40.0, 0.0));
            assert_eq!(open_row(&ui), Some(0), "{list}, {pace} ms: too short");
            finger(&ui, pace, &from_row(100.0, 0.0));
            assert_eq!(open_row(&ui), None, "{list}, {pace} ms");
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn opening_a_row_closes_the_other() {
    for list in LISTS {
        let (ui, _model, sink) = opened(list);
        finger(&ui, 16, &[ROW_2, (ROW_2.0 - 200.0, ROW_2.1)]);
        assert_eq!(open_row(&ui), Some(1), "{list}");
        untouched(&ui, &sink);
    }
}

#[test]
fn an_open_row_is_inert() {
    for list in LISTS {
        let (ui, _model, sink) = opened(list);
        // The switch went aside with its row.
        for at in [NOT_IN_KEY, (SWITCH.0 - 128.0, SWITCH.1), (100.0, 160.0)] {
            tap(&ui, at.0, at.1);
            assert_eq!(open_row(&ui), Some(0), "{list}, {at:?}");
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn a_tap_elsewhere_only_closes_the_row() {
    // Another row, its switch, the title, below the list.
    for list in LISTS {
        for at in [ROW_2, (SWITCH.0, 280.0), (360.0, 44.0), (360.0, 705.0)] {
            let (ui, _model, sink) = opened(list);
            tap(&ui, at.0, at.1);
            assert_eq!(open_row(&ui), None, "{list}, {at:?}");
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn a_scroll_closes_the_row() {
    for list in LISTS {
        for pace in PACES {
            let (ui, _model, sink) = opened(list);
            finger(&ui, pace, &[(400.0, 500.0), (400.0, 380.0)]);
            assert_eq!(open_row(&ui), None, "{list}, {pace} ms");
            untouched(&ui, &sink);
        }
    }
}

#[test]
fn leaving_the_list_closes_the_row() {
    for list in LISTS {
        let (ui, model, _sink) = opened(list);
        ui.invoke_choose(Page::Alarms);
        ui.invoke_end_slide();
        tap(&ui, BACK.0, BACK.1);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(ui.get_page(), Page::Clock, "{list}");
        assert_eq!(open_row(&ui), None);
        assert_eq!(model.borrow().swipe_view(), RowSwipeData::default());

        let (ui, _model, _sink) = opened(list);
        tap(&ui, ADD.0, ADD.1);
        assert!(ui.get_editor().open, "{list}");
        assert_eq!(open_row(&ui), None);
    }
}

#[test]
fn the_key_opens_the_question_over_an_inert_list() {
    let (ui, _model, sink) = asked("alarms");
    assert_eq!(open_row(&ui), None);
    let question = ui.get_confirm();
    assert_eq!(question.title, "Delete this alarm?");
    assert_eq!(question.detail, "06:45 · Mon–Fri · Radio Nova");
    assert!(!question.banner);
    for at in [ROW_2, SWITCH, ADD, BACK] {
        tap(&ui, at.0, at.1);
        assert!(ui.get_confirm().open, "{at:?}");
        untouched(&ui, &sink);
    }
}

#[test]
fn cancel_sends_nothing() {
    let (ui, model, sink) = asked("alarms");
    tap(&ui, CANCEL.0, CANCEL.1);
    assert!(!ui.get_confirm().open);
    assert!(!model.borrow().delete_is_asked());
    untouched(&ui, &sink);
}

#[test]
fn delete_sends_the_id_once() {
    let (ui, model, sink) = asked("alarms");
    tap(&ui, DELETE.0, DELETE.1);
    tap(&ui, DELETE.0, DELETE.1);
    let id = "1".to_owned();
    assert_eq!(sent_alarm(&sink), LmsAction::AlarmDelete { id });
    assert_eq!(sink.sent.borrow().len(), 1);
    assert!(ui.get_confirm().open, "it stays for the answer");
    let ticket = match &sink.sent.borrow()[0] {
        UiCommand::Lms(LmsRequest { ticket, .. }) => *ticket,
        other => panic!("{other:?}"),
    };
    let result = Ok(LmsReply::Done);
    let update = UiUpdate::Answer(LmsAnswer { ticket, result });
    model.borrow_mut().apply(&update, Duration::ZERO);
    assert!(!model.borrow().delete_is_asked());
}

#[test]
fn a_full_queue_shows_the_banner_and_the_key_works_again() {
    let (ui, _model, sink) = asked("alarms");
    sink.full.set(true);
    tap(&ui, DELETE.0, DELETE.1);
    let question = ui.get_confirm();
    assert!(question.open && question.banner);
    assert_eq!(question.banner_title, "Couldn’t do that");
    sink.full.set(false);
    tap(&ui, DELETE.0, DELETE.1);
    assert_eq!(sink.sent.borrow().len(), 1);
    assert!(!ui.get_confirm().banner);
}

#[test]
fn without_a_server_the_key_sends_nothing_and_the_banner_says_why() {
    let (ui, _model, sink) = alarms_with_sink("delete-offline");
    let question = ui.get_confirm();
    assert!(question.open && question.banner);
    assert_eq!(question.banner_title, "Server unreachable");
    tap(&ui, DELETE.0, DELETE.1);
    assert!(ui.get_confirm().open);
    assert!(sink.sent.borrow().is_empty());
    tap(&ui, CANCEL.0, CANCEL.1);
    assert!(!ui.get_confirm().open);
}

#[test]
fn the_banner_of_the_list_closes_the_row_too() {
    let (ui, _model, sink) = alarms_with_sink("alarms-swipe-offline");
    assert_eq!(open_row(&ui), Some(0));
    tap(&ui, 360.0, 520.0);
    assert_eq!(open_row(&ui), None);
    untouched(&ui, &sink);
}

#[test]
fn a_mouse_swipes_too() {
    let (ui, _model, sink) = alarms_with_sink("alarms-six");
    // Its pointer is over the list long before the press.
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(500.0, 300.0),
    });
    held_for(1000);
    finger(&ui, 16, &from_row(-200.0, 0.0));
    assert_eq!(open_row(&ui), Some(0));
    untouched(&ui, &sink);
}
