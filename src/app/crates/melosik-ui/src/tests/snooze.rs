//! The Stop of a pending snooze under a real finger: held on the day Clock, asked for then
//! touched on the night clock.

use super::press::{SEEN, move_to, rest_again, shown_at};
use super::wide::WIDE;
use super::*;
use crate::hold::wire_hold;
use crate::scale::STRIP_HEIGHT;
use crate::scenes::strip::STRIP_SIZES;
use melosik_core::{RingSound, Ringing, SnoozeEnd, UiUpdate};
use render::Partial;
use slint::Rgb8Pixel;
use slint::platform::duration_until_next_timer_update;
use std::cell::Cell;

const DAY: &str = "clock-snooze";
const BLOCK: (f32, f32) = (360.0, 548.0);
const NIGHT: &str = "night-amber-snooze";
const KEY: (f32, f32) = (360.0, 600.0);
const ELSEWHERE: (f32, f32) = (360.0, 200.0);
const FRAME: Duration = Duration::from_millis(10);
const MS: fn(u64) -> Duration = Duration::from_millis;
const HOLD: Duration = Duration::from_secs(1);
/// The timer starts one frame after the finger and rings on a frame.
const LATE: Duration = Duration::from_millis(50);
const WHITE: Rgb8Pixel = Rgb8Pixel::new(255, 255, 255);
const HELD: Rgb8Pixel = Rgb8Pixel::new(0xe3, 0xd9, 0xdc);
/// A row of the block above its icon and its texts.
const ROW: usize = 470;
/// The left end of the ring around the night key, and a column inside it.
const RING: (usize, usize) = (25, 600);

struct Finger {
    ui: AppWindow,
    screen: Partial,
    scene: scenes::Scene,
    sink: Rc<Sink>,
    now: Rc<Cell<Duration>>,
    size: (u32, u32),
    unit: f32,
}

impl Finger {
    fn on(name: &str) -> Self {
        Self::at_size(name, (720, 720))
    }

    fn at_size(name: &str, size: (u32, u32)) -> Self {
        let (ui, screen) = shown_at(name, size);
        let strip = ui.global::<Theme>().get_strip();
        let now = Rc::new(Cell::new(Duration::from_secs(1)));
        let clock = now.clone();
        wire_hold(&ui, Rc::new(move || clock.get()));
        let sink = Rc::new(Sink::default());
        let model = Rc::new(RefCell::new(scene_named(name).model));
        wire_commands(&ui, model, sink.clone(), || Duration::ZERO);
        Self {
            ui,
            screen,
            scene: scene_named(name),
            sink,
            now,
            size,
            unit: size.1 as f32 / if strip { STRIP_HEIGHT } else { 720.0 },
        }
    }

    fn wait(&mut self, time: Duration) {
        let end = self.now.get() + time;
        while self.now.get() < end {
            self.now.set(self.now.get() + FRAME);
            self.screen.frame(FRAME);
        }
    }

    /// The pixel of a point of the canvas.
    fn px(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x * self.unit, y * self.unit)
    }

    fn press(&mut self, at: (f32, f32)) {
        press(&self.ui, self.px(at));
        self.screen.frame(Duration::ZERO);
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        for step in 1..=5_u8 {
            let part = f32::from(step) / 5.0;
            let at = (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            );
            move_to(&self.ui, self.px(at));
            self.wait(FRAME);
        }
    }

    fn release(&mut self, at: (f32, f32)) {
        release(&self.ui, self.px(at));
        self.wait(MS(500));
    }

    fn tap(&mut self, at: (f32, f32)) {
        self.press(at);
        self.wait(MS(60));
        self.release(at);
    }

    fn hears(&mut self, update: UiUpdate) {
        self.scene.model.apply(&update, Duration::ZERO);
        let (model, wall) = (&self.scene.model, &self.scene.wall);
        present(&self.ui, model, wall, Duration::ZERO);
    }

    fn stops(&self) -> usize {
        let sent = self.sink.sent.borrow();
        assert!(
            sent.iter().all(|c| *c == UiCommand::StopAlarm),
            "nothing but a stop: {sent:?}"
        );
        sent.len()
    }

    fn at(&self, x: usize, y: usize) -> Rgb8Pixel {
        self.screen.pixels[y * self.size.0 as usize + x]
    }

    fn block_is_shown(&self) -> bool {
        self.at(360, ROW) == WHITE
    }

    fn key_is_shown(&self) -> bool {
        luma(self.at(RING.0, RING.1)) > 0
    }
}

fn rings() -> UiUpdate {
    UiUpdate::AlarmRinging(Some(Ringing {
        id: "snoozed".into(),
        sound: RingSound::Server,
    }))
}

#[test]
fn a_short_tap_on_the_block_stops_nothing() {
    let mut finger = Finger::on(DAY);
    finger.tap(BLOCK);
    assert_eq!(finger.stops(), 0);
    assert!(finger.block_is_shown());
}

#[test]
fn the_block_held_a_second_stops_once() {
    for (name, at) in [
        (DAY, BLOCK),
        ("clock-snooze-network-down", (360.0, 572.0)),
        ("clock-snooze-no-server", (360.0, 572.0)),
    ] {
        let mut finger = Finger::on(name);
        finger.press(at);
        finger.wait(HOLD - LATE);
        assert_eq!(finger.stops(), 0, "{name}: too early");
        finger.wait(2 * LATE);
        assert_eq!(finger.stops(), 1, "{name}: while the finger is still down");
        finger.wait(2 * HOLD);
        finger.release(at);
        assert_eq!(finger.stops(), 1, "{name}: a longer hold is the same one");
    }
}

#[test]
fn a_block_released_early_stops_nothing_and_starts_again_from_zero() {
    let mut finger = Finger::on(DAY);
    for _ in 0..3 {
        finger.press(BLOCK);
        finger.wait(MS(900));
        finger.release(BLOCK);
        finger.wait(MS(200));
    }
    finger.wait(2 * HOLD);
    assert_eq!(finger.stops(), 0);
    rest_again(&mut finger.screen);
    assert_eq!(finger.at(40, ROW), WHITE, "the fill is gone");
}

#[test]
fn a_finger_that_leaves_the_block_stops_nothing() {
    // Straight up: a page follows only a sideways finger.
    let above = (360.0, 380.0);
    for back in [false, true] {
        let mut finger = Finger::on(DAY);
        finger.press(BLOCK);
        finger.wait(MS(400));
        finger.drag(BLOCK, above);
        let at = if back {
            finger.drag(above, BLOCK);
            BLOCK
        } else {
            above
        };
        finger.wait(2 * HOLD);
        finger.release(at);
        assert_eq!(finger.stops(), 0, "back on the block: {back}");
    }
}

#[test]
fn a_page_that_slides_under_the_hold_stops_nothing() {
    let mut finger = Finger::on(DAY);
    let from = (540.0, BLOCK.1);
    finger.press(from);
    finger.wait(MS(400));
    finger.drag(from, (240.0, from.1));
    finger.wait(2 * HOLD);
    finger.release((240.0, from.1));
    finger.wait(HOLD);
    assert_eq!(finger.stops(), 0);
    assert_ne!(finger.ui.get_page(), Page::Clock, "the page did slide");
}

/// The hold was meant for the snooze: the alarm that rings again keeps ringing under it.
#[test]
fn a_hold_begun_before_the_alarm_rings_again_never_stops_it() {
    for held in [MS(200), MS(900)] {
        for snooze_first in [false, true] {
            let mut finger = Finger::on(DAY);
            finger.press(BLOCK);
            finger.wait(held);
            let mut news = [rings(), UiUpdate::Snoozed(None)];
            if snooze_first {
                news.reverse();
            }
            for update in news {
                finger.hears(update);
                finger.screen.frame(Duration::ZERO);
            }
            finger.wait(2 * HOLD);
            finger.release(BLOCK);
            finger.wait(HOLD);
            assert_eq!(finger.stops(), 0, "held {held:?}, {snooze_first}");
        }
        // Word of the ring alone: the block is still there under the alarm screen.
        let mut finger = Finger::on(DAY);
        finger.press(BLOCK);
        finger.wait(held);
        finger.hears(rings());
        finger.wait(2 * HOLD);
        finger.release(BLOCK);
        assert_eq!(finger.stops(), 0, "held {held:?}, the snooze still told");
    }
}

/// The other way a ring takes the block: from under a finger that lifts at once.
#[test]
fn a_finger_lifted_as_the_alarm_rings_again_never_stops_it() {
    let mut finger = Finger::on(DAY);
    finger.press(BLOCK);
    finger.wait(MS(300));
    finger.ui.set_ringing(true);
    finger.release(BLOCK);
    finger.wait(2 * HOLD);
    assert_eq!(finger.stops(), 0);
}

#[test]
fn the_fill_advances_from_the_left_and_only_the_block_is_drawn_again() {
    let mut finger = Finger::on(DAY);
    finger.press(BLOCK);
    let mut drawn = 0;
    for _ in 0..45 {
        finger.now.set(finger.now.get() + FRAME);
        if let Some(area) = finger.screen.frame(FRAME) {
            drawn += 1;
            assert!(
                area.y >= 438 && area.y + area.height as i32 <= 658,
                "{area:?}"
            );
        }
    }
    assert!(drawn > 5, "the fill moves: {drawn}");
    assert_eq!(finger.at(60, ROW), HELD);
    assert_eq!(finger.at(660, ROW), WHITE);
    finger.wait(MS(400));
    assert_eq!(finger.at(500, ROW), HELD, "further along");
    finger.release(BLOCK);
}

type Points = [(f32, f32); 4];

/// The points just inside the corners of a block that spans the screen less 24 on each side,
/// and those just outside, above, under and beside it.
fn around(size: (u32, u32), top: f32, high: f32) -> (Points, Points) {
    let width = 720.0 * size.0 as f32 / size.1 as f32;
    let (left, right) = (28.0, width - 28.0);
    let inside = [
        (left, top + 4.0),
        (right, top + 4.0),
        (left, top + high - 4.0),
        (right, top + high - 4.0),
    ];
    let outside = [
        (left, top - 5.0),
        (right, top + high + 5.0),
        (18.0, top + high / 2.0),
        (width - 18.0, top + high / 2.0),
    ];
    (inside, outside)
}

#[test]
fn a_wide_block_stops_when_held_a_second_anywhere_on_it() {
    for (name, top, high) in [
        (DAY, 440.0, 216.0),
        ("clock-snooze-network-down", 464.0, 216.0),
        ("clock-snooze-no-server", 464.0, 216.0),
    ] {
        for size in WIDE {
            let (inside, outside) = around(size, top, high);
            for at in inside {
                let mut finger = Finger::at_size(name, size);
                finger.press(at);
                finger.wait(HOLD - LATE);
                assert_eq!(finger.stops(), 0, "{name} {size:?} {at:?}: too early");
                finger.wait(2 * LATE);
                assert_eq!(finger.stops(), 1, "{name} {size:?} {at:?}");
                finger.release(at);
                assert_eq!(finger.stops(), 1, "{name} {size:?} {at:?}: once");
            }
            for at in outside {
                let mut finger = Finger::at_size(name, size);
                finger.press(at);
                finger.wait(2 * HOLD);
                finger.release(at);
                assert_eq!(finger.stops(), 0, "{name} {size:?} {at:?}: beside");
            }
        }
    }
}

/// On a strip the block is on the right of the time, lifted by the banner of a low battery; the
/// key a night clock shows is at the same place.
#[test]
fn a_strip_block_stops_when_held_a_second_anywhere_on_it() {
    const HIGH: f32 = 240.0;
    for (name, top) in [
        ("strip-clock-snooze", 306.0),
        ("strip-clock-snooze-network", 306.0),
        ("strip-clock-snooze-no-server", 306.0),
        ("strip-battery-clock-low-snooze-fr", 250.0),
    ] {
        for size in STRIP_SIZES {
            let width = STRIP_HEIGHT * size.0 as f32 / size.1 as f32;
            let (left, right) = (width - 801.0, width - 48.0);
            for x in [left + 4.0, right - 4.0] {
                for y in [top + 4.0, top + HIGH - 4.0] {
                    let mut finger = Finger::at_size(name, size);
                    finger.press((x, y));
                    finger.wait(HOLD - LATE);
                    assert_eq!(finger.stops(), 0, "{name} {size:?} {x} {y}: too early");
                    finger.wait(2 * LATE);
                    assert_eq!(finger.stops(), 1, "{name} {size:?} {x} {y}");
                    finger.release((x, y));
                    assert_eq!(finger.stops(), 1, "{name} {size:?} {x} {y}: once");
                }
            }
            for at in [
                (left - 6.0, top + HIGH / 2.0),
                (right + 6.0, top + HIGH / 2.0),
                (left + HIGH, top - 6.0),
                (left + HIGH, top + HIGH + 6.0),
            ] {
                let mut finger = Finger::at_size(name, size);
                finger.press(at);
                finger.wait(2 * HOLD);
                finger.release(at);
                assert_eq!(finger.stops(), 0, "{name} {size:?} {at:?}: beside");
            }
        }
    }
}

#[test]
fn a_wide_block_released_early_or_left_stops_nothing() {
    for size in WIDE {
        let (inside, _) = around(size, 440.0, 216.0);
        for at in inside {
            let mut finger = Finger::at_size(DAY, size);
            finger.press(at);
            finger.wait(MS(900));
            finger.release(at);
            finger.wait(2 * HOLD);
            assert_eq!(finger.stops(), 0, "{size:?} {at:?}: early");

            // Straight up: a page follows only a sideways finger.
            let above = (at.0, 400.0);
            for back in [false, true] {
                let mut finger = Finger::at_size(DAY, size);
                finger.press(at);
                finger.wait(MS(400));
                finger.drag(at, above);
                let end = if back { at } else { above };
                if back {
                    finger.drag(above, at);
                }
                finger.wait(2 * HOLD);
                finger.release(end);
                assert_eq!(finger.stops(), 0, "{size:?} {at:?}, back: {back}");
            }
        }
    }
}

#[test]
fn the_fill_of_a_wide_block_reaches_its_two_ends() {
    let mut finger = Finger::at_size(DAY, (1280, 720));
    let at = (640.0, 548.0);
    let shown = |finger: &Finger| [30, 60, 640, 1220, 1250].map(|x| finger.at(x, ROW));
    finger.press(at);
    finger.wait(MS(450));
    let [first, near, _, far, last] = shown(&finger);
    assert_eq!([first, near, far, last], [HELD, HELD, WHITE, WHITE]);
    finger.wait(MS(250));
    let [_, _, middle, far, _] = shown(&finger);
    assert_eq!([middle, far], [HELD, WHITE]);
    finger.wait(MS(290));
    let [_, _, _, far, _] = shown(&finger);
    assert_eq!(far, HELD, "just before its end");
    finger.release(at);
    rest_again(&mut finger.screen);
    assert_eq!(finger.at(60, ROW), WHITE, "the fill is gone");
}

#[test]
fn a_block_at_rest_runs_no_timer() {
    let mut finger = Finger::on(DAY);
    assert_eq!(duration_until_next_timer_update(), None, "never touched");
    finger.press(BLOCK);
    finger.wait(SEEN);
    finger.release(BLOCK);
    rest_again(&mut finger.screen);
    assert_eq!(duration_until_next_timer_update(), None, "lifted");
}

#[test]
fn the_clock_of_a_snooze_is_drawn_again_with_the_minute_only() {
    for name in [DAY, NIGHT] {
        let ui = offscreen_window().unwrap();
        let mut scene = scene_named(name);
        show_scene(&ui, &scene, 720, 720).unwrap();
        render_capture(&ui, 720, 720).unwrap();
        let end = UiUpdate::Snoozed(Some(SnoozeEnd {
            hour: 6,
            minute: 50,
        }));
        for secs in 1..60 {
            scene.model.apply(&end, Duration::from_secs(secs));
            present(&ui, &scene.model, &scene.wall, Duration::from_secs(secs));
            assert!(!render::redrawn(FRAME), "{name}: second {secs}");
        }
        scene.wall.minute += 1;
        present(&ui, &scene.model, &scene.wall, Duration::from_mins(1));
        assert!(render::redrawn(FRAME), "{name}");
    }
}

#[test]
fn the_cards_come_back_after_the_snooze() {
    let mut finger = Finger::on(DAY);
    assert!(finger.block_is_shown());
    finger.hears(UiUpdate::Snoozed(None));
    finger.wait(MS(100));
    assert!(!finger.block_is_shown());
    finger.tap((180.0, 500.0));
    assert!(finger.sink.sent.borrow().is_empty());
    let opened = finger.ui.get_menu_open() || finger.ui.get_page() != Page::Clock;
    assert!(opened, "a card answers");
}

#[test]
fn a_first_touch_at_night_shows_the_stop_key_and_wakes_nothing() {
    for name in [
        "night-amber-snooze",
        "night-white-snooze",
        "night-red-snooze",
    ] {
        // On the key to come as well: the finger that calls it does not press it.
        for at in [ELSEWHERE, KEY] {
            let mut finger = Finger::on(name);
            assert!(!finger.key_is_shown(), "{name}: at rest");
            finger.tap(at);
            assert!(finger.key_is_shown(), "{name}");
            assert_eq!(finger.sink.touches.get(), 0, "{name}: the night stays");
            assert_eq!(finger.stops(), 0, "{name}");
            finger.tap(KEY);
            assert_eq!(finger.stops(), 1, "{name}: the second touch stops");
            assert_eq!(finger.sink.touches.get(), 0, "{name}: still the night");
            assert!(!finger.key_is_shown(), "{name}: back to rest");
        }
    }
}

/// The night with the key that a first touch brings.
pub(super) fn night_key(name: &str, size: (u32, u32)) -> Vec<Rgb8Pixel> {
    let mut finger = Finger::at_size(name, size);
    finger.tap((60.0, 300.0));
    finger.screen.pixels.clone()
}

/// A box as wide as its zone but without its own `x` is centred, which would put the time under
/// the key.
#[test]
fn the_night_key_of_a_strip_stands_beside_the_time_and_stops_from_end_to_end() {
    for size in STRIP_SIZES {
        let left = STRIP_HEIGHT * size.0 as f32 / size.1 as f32 - 801.0;
        for x in [left + 4.0, left + 749.0] {
            for y in [310.0, 542.0] {
                let mut finger = Finger::at_size("strip-night-snooze", size);
                finger.tap((x, y));
                assert_eq!(finger.stops(), 0, "{size:?} {x} {y}: the first touch");
                finger.tap((x, y));
                assert_eq!(finger.stops(), 1, "{size:?} {x} {y}");
                assert_eq!(finger.sink.touches.get(), 0, "{size:?}: the night stays");
            }
        }

        let mut finger = Finger::at_size("strip-night-snooze", size);
        finger.tap((60.0, 300.0));
        let shot = &finger.screen.pixels;
        let edge = (left * finger.unit) as usize;
        let drawn = |rows: [f32; 2], columns: std::ops::Range<usize>| {
            let [top, end] = rows.map(|y| (y * finger.unit) as usize);
            shot.chunks(size.0 as usize)
                .take(end)
                .skip(top)
                .any(|line| line[columns.clone()].iter().any(|p| *p != shot[0]))
        };
        assert!(drawn([120.0, 360.0], 0..edge - 8), "{size:?}: no time");
        let above = edge - 8..size.0 as usize;
        assert!(!drawn([120.0, 300.0], above), "{size:?}: over the key");
        assert!(!drawn([304.0, 548.0], edge - 8..edge - 1), "{size:?}");
    }
}

#[test]
fn a_second_touch_elsewhere_at_night_wakes_the_screen() {
    let mut finger = Finger::on(NIGHT);
    finger.tap(ELSEWHERE);
    finger.press(ELSEWHERE);
    assert_eq!(finger.sink.touches.get(), 1, "as soon as the finger lands");
    finger.release(ELSEWHERE);
    assert_eq!((finger.stops(), finger.sink.touches.get()), (0, 1));
    assert!(!finger.key_is_shown());
}

#[test]
fn the_night_stop_key_leaves_after_five_seconds() {
    let mut finger = Finger::on(NIGHT);
    finger.press(ELSEWHERE);
    finger.release(ELSEWHERE);
    finger.wait(MS(4_300));
    assert!(finger.key_is_shown(), "4.8 s");
    finger.wait(MS(400));
    assert!(!finger.key_is_shown(), "5.2 s");
    assert_eq!(duration_until_next_timer_update(), None);
    // The place of the key is again a first touch.
    finger.tap(KEY);
    assert!(finger.key_is_shown());
    assert_eq!((finger.stops(), finger.sink.touches.get()), (0, 0));
}

#[test]
fn a_night_key_pressed_as_the_alarm_rings_again_never_stops_it() {
    for snooze_told in [false, true] {
        let mut finger = Finger::on(NIGHT);
        finger.tap(ELSEWHERE);
        assert!(finger.key_is_shown());
        finger.press(KEY);
        finger.wait(MS(200));
        finger.hears(rings());
        if snooze_told {
            finger.hears(UiUpdate::Snoozed(None));
        }
        finger.wait(MS(200));
        finger.release(KEY);
        assert_eq!(finger.stops(), 0, "{snooze_told}");
    }
}

#[test]
fn a_snooze_that_ends_takes_the_night_key_with_it() {
    let mut finger = Finger::on(NIGHT);
    finger.tap(ELSEWHERE);
    finger.hears(UiUpdate::Snoozed(None));
    finger.wait(MS(100));
    assert!(!finger.key_is_shown());
    let end = SnoozeEnd {
        hour: 6,
        minute: 55,
    };
    finger.hears(UiUpdate::Snoozed(Some(end)));
    finger.wait(MS(100));
    assert!(!finger.key_is_shown(), "a new snooze asks for a new touch");
}
