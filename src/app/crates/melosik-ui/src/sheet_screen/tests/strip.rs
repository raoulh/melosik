//! Fingers on the queue of a strip, in two columns. Positions are on a canvas 594 high; a
//! negative x counts from the right edge.

use melosik_core::{LmsAction, NowPlaying, Repeat, Shuffle};

use super::queue::track_menu;
use super::*;
use crate::hold::wire_hold;
use crate::queue::tests::playing;
use crate::scenes::strip::STRIP_SIZES;
use crate::tests::delete::finger;
use crate::{ScreenInfo, render_capture, set_screen, set_strip};

const TOP: f32 = 88.0;
const PITCH: f32 = 101.0;

struct Queue {
    rig: Rig,
    size: (u32, u32),
}

impl Queue {
    fn of(tracks: u32, size: (u32, u32)) -> Self {
        let rig = Rig::queue(&(0..tracks).collect::<Vec<_>>());
        let clock = rig.now.clone();
        wire_hold(&rig.ui, Rc::new(move || clock.get()));
        let queue = Self { rig, size };
        assert!(set_strip(&queue.rig.ui, info(size)));
        queue.draw();
        queue
    }

    fn with_modes(size: (u32, u32)) -> Self {
        let queue = Self::of(20, size);
        let np = NowPlaying {
            repeat: Some(Repeat::Off),
            shuffle: Some(Shuffle::Off),
            ..playing(0, 20, 1.0)
        };
        let update = UiUpdate::NowPlaying(np);
        queue.rig.screens.apply(&queue.rig.ui, &update);
        queue.draw();
        queue
    }

    fn draw(&self) {
        render_capture(&self.rig.ui, self.size.0, self.size.1).unwrap();
    }

    fn canvas(&self) -> f32 {
        self.size.0 as f32 * 594.0 / self.size.1 as f32
    }

    fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let unit = self.size.1 as f32 / 594.0;
        let x = if x < 0.0 { self.canvas() + x } else { x };
        (x * unit, y * unit)
    }

    fn tap(&self, at: (f32, f32)) {
        finger(&self.rig.ui, 16, &[self.at(at)]);
        self.draw();
    }

    /// A drag that stops before the finger leaves, so that nothing slides on.
    fn drag(&self, from: (f32, f32), (dx, dy): (f32, f32)) {
        let to = self.at((from.0 + dx, from.1 + dy));
        finger(&self.rig.ui, 100, &[self.at(from), to, to]);
        self.rig.wait(Duration::from_secs(2));
        self.draw();
    }

    fn since(&self, sent: usize) -> Option<LmsAction> {
        (self.rig.sent() > sent).then(|| self.rig.last().action)
    }

    /// The right edge of a column.
    fn edge(&self, column: usize) -> f32 {
        [(self.canvas() - 16.0) / 2.0, self.canvas()][column]
    }

    /// The track whose menu key is drawn in the first line, in a column.
    fn track_in(&self, column: usize) -> String {
        self.tap((self.edge(column) - 48.0, middle(0)));
        let title = self.rig.ui.get_sheet().title.to_string();
        self.rig.ui.invoke_sheet_close();
        self.rig.gone();
        self.draw();
        title
    }
}

fn info((width_px, height_px): (u32, u32)) -> ScreenInfo {
    ScreenInfo {
        width_px,
        height_px,
        diagonal_mm: None,
    }
}

fn middle(line: u8) -> f32 {
    TOP + 50.0 + PITCH * f32::from(line)
}

#[test]
fn both_columns_scroll_the_queue_and_open_the_menu_of_their_row() {
    for size in STRIP_SIZES {
        for column in [0, 1] {
            let queue = Queue::of(20, size);
            assert_eq!(queue.track_in(0), "Track 0", "{size:?}");
            assert_eq!(queue.track_in(1), "Track 1", "{size:?}");
            let sent = queue.rig.sent();
            queue.drag((queue.edge(column) - 400.0, 500.0), (0.0, -2.0 * PITCH));
            assert_eq!(queue.since(sent), None, "{size:?} {column}");
            assert_eq!(queue.track_in(0), "Track 4", "{size:?} {column}");
            assert_eq!(queue.track_in(1), "Track 5", "{size:?} {column}");
        }
    }
}

#[test]
fn a_row_of_either_column_is_swiped_then_removed() {
    for size in STRIP_SIZES {
        for track in [2, 3] {
            let queue = Queue::of(5, size);
            let edge = queue.edge(track % 2);
            queue.drag((edge - 200.0, middle(1)), (-130.0, 0.0));
            let swipe = queue.rig.ui.get_queue_swipe();
            assert!(swipe.open && swipe.row == track as i32, "{size:?} {track}");
            let sent = queue.rig.sent();
            queue.tap((edge - 64.0, middle(1)));
            let removed = Some(LmsAction::QueueRemove(track as u32));
            assert_eq!(queue.since(sent), removed, "{size:?}");
        }
    }
}

#[test]
fn the_empty_place_after_an_odd_queue_takes_no_finger() {
    for size in STRIP_SIZES {
        let queue = Queue::of(5, size);
        let sent = queue.rig.sent();
        queue.drag((-200.0, middle(2)), (-130.0, 0.0));
        let swipe = queue.rig.ui.get_queue_swipe();
        assert!(!swipe.open && swipe.shown == 0.0, "{size:?}");
        queue.tap((-200.0, middle(2)));
        assert_eq!(queue.since(sent), None, "{size:?}");
    }
}

#[test]
fn a_track_is_moved_to_a_place_of_the_other_column() {
    for size in STRIP_SIZES {
        let queue = Queue::of(20, size);
        queue.rig.row_menu(1, track_menu());
        queue.rig.ui.invoke_sheet_key(2);
        queue.rig.gone();
        assert!(queue.rig.ui.get_queue_data().moving, "{size:?}");
        queue.draw();
        for _ in 0..4 {
            queue.drag((900.0, 440.0), (0.0, -340.0));
        }
        let sent = queue.rig.sent();
        // The last line rises clear of the hint.
        queue.tap((-300.0, 494.0 - 40.0));
        let last = LmsAction::QueueMove { from: 1, to: 19 };
        assert_eq!(queue.since(sent), Some(last), "{size:?}");
    }
}

#[test]
fn the_mode_keys_stand_in_the_header_and_take_their_whole_height() {
    for size in STRIP_SIZES {
        // From the left key to the right one, with the gap between the two and the edges.
        for (x, y, key) in [
            (-788.0, 4.0, 0),
            (-480.0, 84.0, 0),
            (-436.0, 4.0, 1),
            (-124.0, 84.0, 1),
        ] {
            let queue = Queue::with_modes(size);
            assert_eq!(queue.track_in(0), "Track 0", "{size:?}");
            let sent = queue.rig.sent();
            queue.tap((x, y));
            let asked = queue.since(sent);
            let as_drawn = match key {
                0 => matches!(asked, Some(LmsAction::SetRepeat(_))),
                _ => matches!(asked, Some(LmsAction::SetShuffle(_))),
            };
            assert!(as_drawn, "{size:?} {x},{y}: {asked:?}");
        }
    }
}

#[test]
fn a_window_that_becomes_a_strip_and_back_keeps_the_first_rows() {
    let mut queue = Queue::of(20, (1280, 400));
    queue.drag((400.0, 500.0), (0.0, -4.0 * PITCH));
    assert_eq!(queue.track_in(0), "Track 8");

    let square = |queue: &mut Queue| {
        queue.size = (720, 720);
        set_screen(&queue.rig.ui, info(queue.size), None);
        queue.draw();
        finger(&queue.rig.ui, 16, &[(672.0, 150.0)]);
        queue.draw();
        let title = queue.rig.ui.get_sheet().title.to_string();
        queue.rig.ui.invoke_sheet_close();
        queue.rig.gone();
        queue.draw();
        title
    };
    assert_eq!(square(&mut queue), "Track 8");
    for size in STRIP_SIZES {
        queue.size = size;
        assert!(set_strip(&queue.rig.ui, info(size)));
        queue.draw();
        assert_eq!(queue.track_in(0), "Track 8", "{size:?}");
        assert_eq!(square(&mut queue), "Track 8", "{size:?}");
    }
}

/// From where to where, on the canvas.
type Gesture = [(f32, f32); 2];

/// When the finger lands: while the sheet comes up, once it is up, while it goes down.
#[derive(Debug, Clone, Copy)]
enum Sheet {
    Rises,
    Stands,
    Falls,
}

impl Queue {
    fn picture(&self) -> Vec<slint::Rgb8Pixel> {
        let (w, h) = self.size;
        render_capture(&self.rig.ui, w, h).unwrap().pixels
    }

    fn makes(&self, gesture: Gesture) {
        finger(&self.rig.ui, 16, &gesture.map(|at| self.at(at)));
    }

    /// Partway: the first reading of the rise starts it.
    fn partway(&self) {
        let ui = &self.rig.ui;
        ui.get_sheet_rise();
        self.rig.wait(Duration::from_millis(60));
        let rise = ui.get_sheet_rise();
        assert!(rise > 0.0 && rise < 1.0, "{rise}");
    }

    /// What the page did of a gesture made under a sheet, which is gone at the end.
    fn moved_under(&self, open: fn(&AppWindow), when: Sheet, gesture: Gesture) -> bool {
        let ui = &self.rig.ui;
        let before = self.picture();
        open(ui);
        let sent = self.rig.sent();
        match when {
            Sheet::Rises => self.partway(),
            Sheet::Stands => self.rig.up(),
            Sheet::Falls => {
                self.rig.up();
                ui.invoke_sheet_close();
                self.partway();
            }
        }
        self.makes(gesture);
        if ui.get_sheet_open() {
            ui.invoke_sheet_close();
        }
        self.rig.gone();
        self.rig.sent() != sent || self.picture() != before
    }

    fn moved_alone(&self, gesture: Gesture) -> bool {
        let (sent, before) = (self.rig.sent(), self.picture());
        self.makes(gesture);
        self.rig.wait(Duration::from_secs(2));
        self.rig.sent() != sent || self.picture() != before
    }
}

#[test]
fn nothing_answers_under_the_sheet_of_a_track_of_a_strip() {
    let below = |queue: &Queue, open: fn(&AppWindow), gestures: &[Gesture]| {
        for gesture in gestures {
            for when in [Sheet::Rises, Sheet::Stands, Sheet::Falls] {
                let answered = queue.moved_under(open, when, *gesture);
                assert!(!answered, "{:?} {when:?} {gesture:?}", queue.size);
            }
        }
    };
    let tap = |x: f32, y: f32| [(x, y); 2];
    for size in STRIP_SIZES {
        let page = || Queue::of(20, size);
        let right = page().edge(1);
        // On the veil beside the sheet: a row, a menu key, the header, a scroll and a swipe.
        let gestures = [
            tap(60.0, middle(1)),
            tap(right - 48.0, middle(1)),
            tap(60.0, 44.0),
            [(60.0, 500.0), (60.0, 200.0)],
            [(right - 200.0, middle(1)), (right - 400.0, middle(1))],
        ];
        below(&page(), |ui| ui.invoke_queue_item_menu(3), &gestures);
        for gesture in gestures {
            assert!(page().moved_alone(gesture), "{size:?} {gesture:?}");
        }

        let beside = || {
            let queue = page();
            queue.rig.playing(Some(7));
            queue.draw();
            assert!(queue.rig.ui.get_queue_beside(), "{size:?}");
            queue
        };
        // A row beside the track, its list scrolled, and the page turned from the cover.
        let gestures = [
            tap(right - 60.0, middle(1)),
            tap(60.0, 44.0),
            [(1436.0, 500.0), (1436.0, 200.0)],
            [(200.0, 300.0), (700.0, 300.0)],
        ];
        below(&beside(), |ui| ui.invoke_now_menu(), &gestures);
        for gesture in gestures {
            assert!(beside().moved_alone(gesture), "{size:?} {gesture:?}");
        }
    }
}
