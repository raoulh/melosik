//! The long press: when a finger that stays on a row or a block has held it long enough. The
//! timer runs in the component touched, so nothing runs without a finger down.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::ComponentHandle as _;

use crate::{AppWindow, Hold};

/// A row held for its menu, from the finger landing.
pub const HOLD: Duration = Duration::from_millis(500);
/// A list or a page that follows the finger gives the press to its keys this much later:
/// docs/software/ui.md, "Press feedback".
pub const DELIVERY: Duration = Duration::from_millis(100);
/// How far the finger may drift, in widths of a key. A list gives up sooner: it cancels the
/// press once it scrolls.
const DRIFT: f32 = 0.25;

/// One finger, so one press at a time.
#[derive(Debug, Default)]
pub struct LongPress {
    /// When it will have been held long enough.
    end: Option<Duration>,
}

impl LongPress {
    /// The press reached its row at `at`; `delayed` when something that slides held it back.
    /// Returns what is left to hold.
    pub fn pressed(&mut self, at: Duration, delayed: bool) -> Duration {
        self.start(at, delayed, HOLD)
    }

    /// `pressed`, for something held for `length`.
    pub fn start(&mut self, at: Duration, delayed: bool, length: Duration) -> Duration {
        let landed = if delayed {
            at.saturating_sub(DELIVERY)
        } else {
            at
        };
        self.end = Some(landed + length);
        self.left(at)
    }

    /// Where the finger is, from where it landed. False once the press is given up.
    pub fn moved(&mut self, dx: f32, dy: f32) -> bool {
        if dx.abs().max(dy.abs()) > DRIFT {
            self.end = None;
        }
        self.end.is_some()
    }

    /// What is left to hold; zero once it is long enough.
    pub fn left(&self, at: Duration) -> Duration {
        self.end.map_or(HOLD, |end| end.saturating_sub(at))
    }
}

/// Until this is called, no long press is ever counted.
pub fn wire_hold(ui: &AppWindow, clock: Rc<impl Fn() -> Duration + 'static>) {
    let press = Rc::new(RefCell::new(LongPress::default()));
    let hold = ui.global::<Hold>();
    let (p, now) = (press.clone(), clock.clone());
    hold.on_pressed(move |delayed| millis(p.borrow_mut().pressed(now(), delayed)));
    let (p, now) = (press.clone(), clock.clone());
    hold.on_start(move |delayed, length| {
        let length = Duration::from_millis(length.max(0).unsigned_abs());
        millis(p.borrow_mut().start(now(), delayed, length))
    });
    let p = press.clone();
    hold.on_moved(move |dx, dy| p.borrow_mut().moved(dx, dy));
    hold.on_left(move || millis(press.borrow().left(clock())));
}

/// Rounded up: a timer of zero would look like a hold that is over.
fn millis(time: Duration) -> i64 {
    time.as_micros().div_ceil(1000) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn it_counts_from_the_finger_landing() {
        let mut press = LongPress::default();
        assert_eq!(press.pressed(ms(1000), false), ms(500));
        assert_eq!(press.left(ms(1499)), ms(1));
        assert_eq!(press.left(ms(1500)), Duration::ZERO);
        assert_eq!(press.left(ms(3000)), Duration::ZERO);
        assert_eq!(press.pressed(ms(5000), true), ms(400));
        assert_eq!(press.left(ms(5400)), Duration::ZERO);
        assert_eq!(press.pressed(ms(40), true), ms(460), "a clock just started");
    }

    #[test]
    fn a_block_is_held_for_its_own_length() {
        let mut press = LongPress::default();
        assert_eq!(press.start(ms(1000), false, ms(1000)), ms(1000));
        assert_eq!(press.left(ms(1999)), ms(1));
        assert_eq!(press.left(ms(2000)), Duration::ZERO);
        assert_eq!(press.start(ms(5000), true, ms(1000)), ms(900));
        assert_eq!(press.pressed(ms(6000), false), HOLD, "a row, after a block");
    }

    #[test]
    fn a_finger_that_leaves_its_place_gives_it_up() {
        for (dx, dy) in [(0.26, 0.0), (-0.26, 0.0), (0.0, 0.26), (0.1, -0.26)] {
            let mut press = LongPress::default();
            press.pressed(ms(0), false);
            assert!(press.moved(0.25, -0.25), "a drift is no move");
            assert!(!press.moved(dx, dy), "{dx} {dy}");
            assert!(!press.moved(0.0, 0.0), "coming back changes nothing");
            assert_eq!(press.left(ms(900)), HOLD);
        }
    }

    #[test]
    fn a_part_of_a_millisecond_is_still_to_hold() {
        assert_eq!(millis(Duration::ZERO), 0);
        assert_eq!(millis(Duration::from_micros(1)), 1);
        assert_eq!(millis(ms(500)), 500);
    }
}
