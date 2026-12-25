//! Real fingers on the queue: a row held, moved aside, moved to another place.

use std::ops::Range;

use melosik_core::LmsAction;

use super::queue::track_menu;
use super::*;
use crate::hold::{HOLD, wire_hold};
use crate::render_capture;
use crate::tests::delete::finger;
use crate::tests::{press, release};

/// At scale 1.
const PITCH: f32 = 103.0;
const DOTS_X: f32 = 672.0;
const REMOVE_X: f32 = 656.0;
const HEADER_LEFT: (f32, f32) = (60.0, 44.0);
const HEADER_RIGHT: (f32, f32) = (620.0, 44.0);
/// The list above the hint of a move.
const LIST: Range<usize> = 100..600;

/// Five rows do not scroll, twenty do: Slint delivers the touches differently.
const LISTS: [u32; 2] = [5, 20];
const PACES: [u64; 3] = [0, 16, 60];

fn on(tracks: u32) -> Rig {
    let ids: Vec<u32> = (0..tracks).collect();
    let rig = Rig::queue(&ids);
    let clock = rig.now.clone();
    wire_hold(&rig.ui, Rc::new(move || clock.get()));
    list(&rig);
    rig
}

fn row(index: u8) -> (f32, f32) {
    (300.0, 150.0 + PITCH * f32::from(index))
}

fn line((x, y): (f32, f32), (dx, dy): (f32, f32)) -> [(f32, f32); 2] {
    [(x, y), (x + dx, y + dy)]
}

/// Draws the page, and returns the pixels of its list.
fn list(rig: &Rig) -> Vec<slint::Rgb8Pixel> {
    let all = render_capture(&rig.ui, 720, 720).unwrap().pixels;
    all[LIST.start * 720..LIST.end * 720].to_vec()
}

fn tap(rig: &Rig, at: (f32, f32)) {
    finger(&rig.ui, 16, &[at]);
    list(rig);
}

fn open_row(rig: &Rig) -> Option<i32> {
    let swipe = rig.ui.get_queue_swipe();
    assert_eq!(swipe.open, swipe.shown > 0.0, "left half way");
    swipe.open.then_some(swipe.row)
}

/// Track 1 is being moved.
fn moving(tracks: u32) -> Rig {
    let rig = on(tracks);
    rig.row_menu(1, track_menu());
    rig.ui.invoke_sheet_key(2);
    rig.gone();
    assert!(rig.ui.get_queue_data().moving);
    list(&rig);
    rig
}

#[test]
fn a_swipe_left_past_half_of_the_key_opens_the_row() {
    const OUT_OF_THE_ROW: (f32, f32) = (-200.0, -60.0);
    let swipes = [
        ((-50.0, 0.0), None),
        ((-80.0, 0.0), None),
        ((-90.0, 0.0), Some(1)),
        ((-300.0, 0.0), Some(1)),
        ((200.0, 0.0), None),
        // Oblique, it is still a swipe.
        ((-200.0, -40.0), Some(1)),
        (OUT_OF_THE_ROW, Some(1)),
    ];
    for tracks in LISTS {
        for pace in PACES {
            for (by, open) in swipes {
                // A flick quicker than the delivery of its press, let go outside of the row, is lost.
                if pace == 0 && by == OUT_OF_THE_ROW {
                    continue;
                }
                let rig = on(tracks);
                let sent = rig.sent();
                finger(&rig.ui, pace, &line(row(1), by));
                assert_eq!(open_row(&rig), open, "{tracks}, {pace} ms, {by:?}");
                assert_eq!(rig.sent(), sent, "a swipe asked for something");
                assert!(!rig.ui.get_sheet_open());
            }
        }
    }
}

#[test]
fn a_scroll_opens_no_row_and_a_swipe_does_not_scroll() {
    for pace in PACES {
        let rig = on(20);
        let (sent, rest) = (rig.sent(), list(&rig));
        let (x, y) = row(4);
        finger(
            &rig.ui,
            pace,
            &[(x, y), (x, y - 200.0), (x - 300.0, y - 200.0)],
        );
        assert_eq!(open_row(&rig), None, "{pace} ms");
        assert_eq!(rig.sent(), sent);
        assert!(list(&rig) != rest, "{pace} ms: the list did not scroll");

        let rig = on(20);
        finger(&rig.ui, pace, &line(row(1), (-200.0, -60.0)));
        let below = |pixels: Vec<slint::Rgb8Pixel>| pixels[210 * 720..].to_vec();
        assert!(below(list(&rig)) == below(rest), "{pace} ms: it scrolled");
    }
}

#[test]
fn the_key_beside_the_row_removes_its_track() {
    for tracks in LISTS {
        let rig = on(tracks);
        finger(&rig.ui, 16, &line(row(2), (-200.0, 0.0)));
        assert_eq!(open_row(&rig), Some(2));
        list(&rig);
        let sent = rig.sent();
        tap(&rig, (REMOVE_X, row(2).1));
        assert_eq!(rig.sent(), sent + 1);
        assert_eq!(rig.last().action, LmsAction::QueueRemove(2));
        assert_eq!(open_row(&rig), None);
    }
}

#[test]
fn a_tap_elsewhere_only_puts_the_row_back() {
    for tracks in LISTS {
        for at in [row(3), (DOTS_X, row(3).1)] {
            let rig = on(tracks);
            finger(&rig.ui, 16, &line(row(2), (-200.0, 0.0)));
            assert_eq!(open_row(&rig), Some(2));
            list(&rig);
            let sent = rig.sent();
            tap(&rig, at);
            assert_eq!(open_row(&rig), None, "{tracks}, {at:?}");
            assert_eq!(rig.sent(), sent, "{tracks}, {at:?}");
            assert!(!rig.ui.get_sheet_open(), "{tracks}, {at:?}");
        }
    }
}

#[test]
fn a_held_row_opens_its_sheet_and_plays_nothing() {
    for tracks in LISTS {
        let rig = on(tracks);
        press(&rig.ui, row(3));
        let frame = Duration::from_millis(10);
        let mut held = Duration::ZERO;
        while held < HOLD + Duration::from_millis(300) {
            rig.wait(frame);
            list(&rig);
            held += frame;
        }
        assert!(
            rig.ui.get_sheet_open(),
            "{tracks}: the finger is still down"
        );
        release(&rig.ui, row(3));
        rig.wait(Duration::from_secs(1));
        assert_eq!(rig.ui.get_sheet().title, "Track 3");
        let of = MenuOf::Queued { track: 3, index: 3 };
        assert_eq!(rig.last().action, LmsAction::ItemMenu(of));
    }
}

#[test]
fn the_keys_of_the_page_open_their_sheets() {
    let rig = on(5);
    tap(&rig, (DOTS_X, row(3).1));
    assert_eq!(rig.ui.get_sheet().title, "Track 3");
    let rig = on(5);
    finger(&rig.ui, 16, &line(row(2), (-200.0, 0.0)));
    tap(&rig, (DOTS_X, HEADER_LEFT.1));
    assert_eq!(open_row(&rig), None);
    assert!(rig.ui.get_sheet_open());
    assert_eq!(rig.ui.get_sheet().title, "Queue, 5 tracks");
}

#[test]
fn a_tap_on_a_place_moves_the_track_there() {
    for tracks in LISTS {
        for (at, to) in [(row(3), 3), (row(0), 0), ((DOTS_X, row(4).1), 4)] {
            let rig = moving(tracks);
            let sent = rig.sent();
            tap(&rig, at);
            assert_eq!(rig.sent(), sent + 1, "{tracks}, {at:?}");
            assert_eq!(rig.last().action, LmsAction::QueueMove { from: 1, to });
            assert!(!rig.ui.get_queue_data().moving);
        }
    }
}

#[test]
fn a_move_scrolls_and_does_not_swipe() {
    for pace in PACES {
        let rig = moving(20);
        let (sent, rest) = (rig.sent(), list(&rig));
        finger(&rig.ui, pace, &line(row(2), (-300.0, 0.0)));
        assert_eq!(open_row(&rig), None);
        finger(&rig.ui, pace, &line(row(4), (0.0, -300.0)));
        rig.wait(Duration::from_secs(2));
        assert!(list(&rig) != rest, "{pace} ms: the list did not scroll");
        assert!(rig.ui.get_queue_data().moving, "{pace} ms");
        assert_eq!(rig.sent(), sent, "{pace} ms");

        // The place is that of the row under the finger, not of its line on the screen.
        tap(&rig, row(1));
        let LmsAction::QueueMove { from: 1, to } = rig.last().action else {
            panic!("no move sent");
        };
        assert!((2..20).contains(&to), "{pace} ms: {to}");
    }
}

#[test]
fn cancel_and_back_leave_the_move_and_stay_on_the_page() {
    for tracks in LISTS {
        for key in [HEADER_LEFT, HEADER_RIGHT] {
            let rig = moving(tracks);
            let sent = rig.sent();
            tap(&rig, key);
            assert!(!rig.ui.get_queue_data().moving, "{tracks}, {key:?}");
            assert_eq!(rig.ui.get_page(), Page::Queue);
            assert!(!rig.ui.get_sliding());
            assert_eq!(rig.sent(), sent);
        }
    }
}

/// The moves of a finger already down, by `dx` from `from`.
fn drag(rig: &Rig, pace: u64, from: (f32, f32), dxs: [f32; 2]) {
    for dx in dxs {
        rig.ui
            .window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(from.0 + dx, from.1),
            });
        rig.wait(Duration::from_millis(pace));
    }
}

#[test]
fn a_finger_whose_row_was_built_again_moves_no_other() {
    for tracks in LISTS {
        for pace in PACES {
            let rig = on(tracks);
            press(&rig.ui, row(2));
            // A list that scrolls keeps a press for itself first: the row must have it.
            let delay = if tracks == LISTS[1] { 120 } else { pace };
            rig.wait(Duration::from_millis(delay));
            drag(&rig, pace, row(2), [-60.0, -120.0]);
            let held = rig.ui.get_queue_swipe();
            assert!(held.row == 2 && held.shown > 0.0, "{tracks}, {pace} ms");
            // Track 2 is now second, and the finger over track 3.
            let after: Vec<u32> = (1..tracks).collect();
            rig.says(&after, 2.0);
            rig.reads(&after);
            list(&rig);
            drag(&rig, pace, row(2), [-130.0, -200.0]);
            let end = (row(2).0 - 200.0, row(2).1);
            release(&rig.ui, end);
            rig.ui
                .window()
                .dispatch_event(slint::platform::WindowEvent::PointerExited);
            rig.wait(Duration::from_millis(pace));
            let open = open_row(&rig);
            assert!(open != Some(2), "{tracks}, {pace} ms: another track");
            list(&rig);
            finger(&rig.ui, 16, &line(row(3), (-130.0, 0.0)));
            assert_eq!(
                open_row(&rig),
                Some(3),
                "{tracks}, {pace} ms: the next finger"
            );
        }
    }
}

#[test]
fn the_hint_of_a_move_takes_its_taps() {
    for tracks in LISTS {
        let rig = moving(tracks);
        let sent = rig.sent();
        tap(&rig, (300.0, 664.0));
        assert_eq!(rig.sent(), sent, "{tracks}");
        assert!(rig.ui.get_queue_data().moving, "{tracks}");
    }
}

#[test]
fn the_last_place_scrolls_clear_of_the_hint() {
    let rig = moving(20);
    for _ in 0..8 {
        finger(&rig.ui, 16, &line(row(4), (0.0, -400.0)));
        rig.wait(Duration::from_secs(2));
        list(&rig);
    }
    tap(&rig, (300.0, 548.0));
    let last = LmsAction::QueueMove { from: 1, to: 19 };
    assert_eq!(rig.last().action, last);
}
