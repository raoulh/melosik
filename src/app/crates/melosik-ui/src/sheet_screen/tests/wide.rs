//! Fingers on the queue in the wide layout. Positions are on a canvas 720 high; a negative x
//! counts from the right edge.

use melosik_core::{LmsAction, NowPlaying, Repeat, Shuffle};

use super::queue::track_menu;
use super::*;
use crate::hold::wire_hold;
use crate::queue::tests::playing;
use crate::render::render_after;
use crate::tests::delete::finger;
use crate::tests::wide::WIDE;
use crate::{ScreenInfo, render_capture, set_screen};

mod menu;

const SQUARE: (u32, u32) = (720, 720);
const PITCH: f32 = 103.0;
/// Top of the rows under the header alone, and under the two mode keys.
const TOP: f32 = 100.0;
const TOP_UNDER_KEYS: f32 = 203.0;
const DOTS_X: f32 = -48.0;
const REMOVE_X: f32 = -64.0;
const HEADER_LEFT: (f32, f32) = (60.0, 44.0);
const HEADER_RIGHT: (f32, f32) = (-60.0, 44.0);

struct Queue {
    rig: Rig,
    size: Cell<(u32, u32)>,
}

impl Queue {
    fn of(tracks: u32, size: (u32, u32)) -> Self {
        let rig = Rig::queue(&(0..tracks).collect::<Vec<_>>());
        let clock = rig.now.clone();
        wire_hold(&rig.ui, Rc::new(move || clock.get()));
        let size = Cell::new(size);
        let queue = Self { rig, size };
        queue.turn_to(queue.size.get());
        queue
    }

    /// Twenty tracks under the two mode keys.
    fn with_modes(size: (u32, u32)) -> Self {
        let queue = Self::of(20, size);
        let np = NowPlaying {
            repeat: Some(Repeat::Off),
            shuffle: Some(Shuffle::Off),
            ..playing(0, 20, 1.0)
        };
        queue
            .rig
            .screens
            .apply(&queue.rig.ui, &UiUpdate::NowPlaying(np));
        queue.draw();
        queue
    }

    fn turn_to(&self, (width_px, height_px): (u32, u32)) {
        self.size.set((width_px, height_px));
        let screen = ScreenInfo {
            width_px,
            height_px,
            diagonal_mm: None,
        };
        set_screen(&self.rig.ui, screen, None);
        self.draw();
    }

    fn draw(&self) {
        let (w, h) = self.size.get();
        render_capture(&self.rig.ui, w, h).unwrap();
    }

    fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (w, h) = self.size.get();
        let unit = h as f32 / 720.0;
        let left = if x < 0.0 { w as f32 } else { 0.0 };
        (left + x * unit, y * unit)
    }

    fn slide(&self, from: (f32, f32), (dx, dy): (f32, f32)) {
        let to = (from.0 + dx, from.1 + dy);
        assert!(from.0 < 0.0 || to.0 > 0.0, "the two ends are on one side");
        finger(&self.rig.ui, 16, &[self.at(from), self.at(to)]);
        self.draw();
    }

    fn tap(&self, at: (f32, f32)) {
        finger(&self.rig.ui, 16, &[self.at(at)]);
        self.draw();
    }

    /// The last action sent since `sent`, if there is one.
    fn since(&self, sent: usize) -> Option<LmsAction> {
        (self.rig.sent() > sent).then(|| self.rig.last().action)
    }

    /// The track whose menu key is drawn at height `y`.
    fn track_at(&self, y: f32) -> String {
        self.tap((DOTS_X, y));
        let title = self.rig.ui.get_sheet().title.to_string();
        self.rig.ui.invoke_sheet_close();
        self.rig.gone();
        self.draw();
        title
    }

    /// Track 1 is being moved.
    fn moving(&self) {
        self.rig.row_menu(1, track_menu());
        self.rig.ui.invoke_sheet_key(2);
        self.rig.gone();
        assert!(self.rig.ui.get_queue_data().moving);
        self.draw();
    }
}

fn middle(top: f32, line: u8) -> f32 {
    top + 50.0 + PITCH * f32::from(line)
}

#[test]
fn a_row_plays_over_the_whole_width_but_for_its_menu_key() {
    for size in WIDE {
        for line in [0, 4] {
            for x in [4.0, 900.0, -100.0] {
                let queue = Queue::of(5, size);
                let sent = queue.rig.sent();
                queue.tap((x, middle(TOP, line)));
                let played = LmsAction::QueuePlay(u32::from(line));
                assert_eq!(queue.since(sent), Some(played), "{size:?} {x}");
            }
            for x in [-90.0, DOTS_X, -6.0] {
                let queue = Queue::of(5, size);
                queue.tap((x, middle(TOP, line)));
                let title = queue.rig.ui.get_sheet().title;
                assert_eq!(title, format!("Track {line}"), "{size:?} {x}");
            }
        }
    }
}

#[test]
fn nothing_answers_between_two_rows_nor_under_the_last() {
    for size in WIDE {
        let queue = Queue::of(5, size);
        let sent = queue.rig.sent();
        for x in [300.0, 900.0, DOTS_X] {
            queue.tap((x, TOP + PITCH - 1.5));
            queue.tap((x, TOP + 5.0 * PITCH + 20.0));
        }
        assert_eq!(queue.since(sent), None, "{size:?}");
        assert!(!queue.rig.ui.get_sheet_open(), "{size:?}");
    }
}

#[test]
fn the_mode_keys_share_the_width_and_stay_above_the_rows() {
    for size in WIDE {
        let half = (size.0 as f32 * 720.0 / size.1 as f32 - 64.0) / 2.0;
        let queue = Queue::with_modes(size);
        assert_eq!(queue.track_at(middle(TOP_UNDER_KEYS, 0)), "Track 0");

        queue.slide((300.0, 600.0), (0.0, -350.0));
        queue.rig.wait(Duration::from_secs(2));
        queue.draw();
        assert_ne!(queue.track_at(middle(TOP_UNDER_KEYS, 0)), "Track 0");
        let taps = [
            (28.0, 0),
            (20.0 + half, 0),
            (32.0 + half, 2),
            (44.0 + half, 1),
            (-28.0, 1),
            (-20.0, 2),
        ];
        for (x, key) in taps {
            let queue = Queue::with_modes(size);
            let sent = queue.rig.sent();
            queue.tap((x, 144.0));
            let asked = queue.since(sent);
            let as_drawn = match key {
                0 => matches!(asked, Some(LmsAction::SetRepeat(_))),
                1 => matches!(asked, Some(LmsAction::SetShuffle(_))),
                _ => asked.is_none(),
            };
            assert!(as_drawn, "{size:?} {x}: {asked:?}");
        }
    }
}

#[test]
fn a_row_swiped_far_enough_is_removed_from_its_right_end() {
    for size in WIDE {
        for tracks in [5, 20] {
            let queue = Queue::of(tracks, size);
            for from in [300.0, -200.0] {
                queue.slide((from, middle(TOP, 2)), (-70.0, 0.0));
                let swipe = queue.rig.ui.get_queue_swipe();
                assert!(!swipe.open && swipe.shown == 0.0, "{size:?} {from}");
            }
            queue.slide((-200.0, middle(TOP, 2)), (-130.0, 0.0));
            let swipe = queue.rig.ui.get_queue_swipe();
            assert!(swipe.open && swipe.row == 2, "{size:?}");

            let sent = queue.rig.sent();
            queue.tap((REMOVE_X, middle(TOP, 2)));
            let removed = Some(LmsAction::QueueRemove(2));
            assert_eq!(queue.since(sent), removed, "{size:?}");
        }
    }
}

#[test]
fn a_track_moves_to_a_place_more_than_a_screen_below() {
    for size in WIDE {
        let queue = Queue::of(20, size);
        queue.moving();
        let sent = queue.rig.sent();
        for _ in 0..8 {
            queue.slide((900.0, 560.0), (0.0, -400.0));
            queue.rig.wait(Duration::from_secs(2));
            queue.draw();
        }
        assert_eq!(queue.since(sent), None, "{size:?}");
        assert!(queue.rig.ui.get_queue_data().moving, "{size:?}");
        queue.tap((900.0, 548.0));
        let last = LmsAction::QueueMove { from: 1, to: 19 };
        assert_eq!(queue.since(sent), Some(last), "{size:?}");
    }
}

#[test]
fn both_ends_of_the_header_leave_a_move() {
    for size in WIDE {
        for key in [HEADER_LEFT, HEADER_RIGHT] {
            let queue = Queue::of(20, size);
            queue.moving();
            queue.tap(key);
            assert!(!queue.rig.ui.get_queue_data().moving, "{size:?} {key:?}");
            assert_eq!(queue.rig.ui.get_page(), Page::Queue);
        }
        let queue = Queue::of(20, size);
        queue.tap(HEADER_RIGHT);
        let title = queue.rig.ui.get_sheet().title;
        assert_eq!(title, "Queue, 20 tracks", "{size:?}");
    }
}

#[test]
fn a_tap_beside_a_sheet_closes_it_and_reaches_nothing_else() {
    for size in WIDE {
        for x in [4.0, 100.0, -100.0, -4.0] {
            for y in [44.0, middle(TOP, 2), 480.0] {
                let queue = Queue::of(20, size);
                queue.tap(HEADER_RIGHT);
                queue.rig.wait(Duration::from_secs(1));
                queue.draw();
                let sent = queue.rig.sent();
                assert!(queue.rig.ui.get_sheet_open(), "{size:?}");
                let at = [queue.at((x, y))];
                finger(&queue.rig.ui, 16, &at);
                assert!(!queue.rig.ui.get_sheet_open(), "{size:?} {x},{y}");
                render_after(&queue.rig.ui, size.0, size.1, Duration::ZERO).unwrap();
                // On its way down, it still covers the queue.
                finger(&queue.rig.ui, 16, &at);
                let risen = queue.rig.ui.get_sheet_rise();
                assert!((0.1..1.0).contains(&risen), "{size:?} {x},{y}: {risen}");
                queue.draw();
                assert_eq!(queue.since(sent), None, "{size:?} {x},{y}");
                assert!(!queue.rig.ui.get_sheet_open(), "{size:?} {x},{y}");
                assert!(!queue.rig.ui.get_menu_open(), "{size:?} {x},{y}");
                assert_eq!(queue.rig.ui.get_page(), Page::Queue);
            }
        }
    }
}

#[test]
fn a_repeat_key_on_a_sheet_going_down_asks_for_nothing() {
    for size in WIDE.into_iter().chain([SQUARE]) {
        let opened = || {
            let queue = Queue::with_modes(size);
            queue.rig.playing(Some(0));
            queue.rig.ui.invoke_now_modes();
            assert!(queue.rig.ui.get_sheet().modes, "{size:?}");
            queue.rig.up();
            queue.draw();
            queue
        };
        // Taps "All" where the sheet is, and tells what was asked.
        let tapped = |queue: &Queue| {
            let sent = queue.rig.sent();
            let width = size.0 as f32 * 720.0 / size.1 as f32;
            let sheet_top = 720.0 - 376.0 * queue.rig.ui.get_sheet_rise();
            let key = ((width - 720.0) / 2.0 + 588.0, sheet_top + 184.0);
            finger(&queue.rig.ui, 0, &[queue.at(key)]);
            queue.since(sent)
        };
        let asked = LmsAction::SetRepeat(Repeat::All);
        assert_eq!(tapped(&opened()), Some(asked), "{size:?}");

        let queue = opened();
        let after = |by| render_after(&queue.rig.ui, size.0, size.1, by).unwrap();
        queue.rig.ui.invoke_sheet_close();
        after(Duration::ZERO);
        after(Duration::from_millis(40));
        assert_eq!(tapped(&queue), None, "{size:?}");
        let risen = queue.rig.ui.get_sheet_rise();
        assert!((0.1..1.0).contains(&risen), "{size:?} {risen}");
    }
}

#[test]
fn a_sheet_going_down_keeps_its_width_when_the_page_changes() {
    for size in WIDE {
        let queue = Queue::of(20, size);
        let ui = &queue.rig.ui;
        let after = |by| render_after(ui, size.0, size.1, by).unwrap().pixels;
        queue.tap(HEADER_RIGHT);
        queue.rig.wait(Duration::from_secs(1));
        queue.draw();
        ui.invoke_sheet_close();
        after(Duration::ZERO);
        let going = after(Duration::from_millis(60));
        let risen = ui.get_sheet_rise();
        assert!((0.1..0.9).contains(&risen), "{size:?} {risen}");
        ui.invoke_choose(Page::NowPlaying);
        assert!(ui.get_sliding(), "{size:?}");
        assert!(after(Duration::ZERO) == going, "{size:?}");
    }
}

#[test]
fn the_window_turned_to_another_size_keeps_the_rows_in_place() {
    let queue = Queue::of(20, SQUARE);
    queue.slide((300.0, 560.0), (0.0, -400.0));
    queue.rig.wait(Duration::from_secs(2));
    queue.draw();
    let first = middle(TOP, 1);
    let track = queue.track_at(first);
    assert_ne!(track, "Track 1");
    for size in WIDE.into_iter().chain([SQUARE, (480, 480), SQUARE]) {
        queue.turn_to(size);
        assert_eq!(queue.track_at(first), track, "{size:?}");
    }
}
