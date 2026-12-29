//! The volume the knob sets: one count for the banner and for LMS, so that both hold the same
//! value.

use std::time::Duration;

/// Volume points per knob notch.
pub const KNOB_STEP: i32 = melosik_ui::VOLUME_STEP;

/// How long the knob keeps the last word after a notch. LMS sends its status 1.3 s after a
/// volume change; the 2.5 s it waits after a track change delay nothing here.
pub const KNOB_HOLD: Duration = Duration::from_millis(2500);

/// The volume shown, moved by the notches and set by LMS while the knob rests.
#[derive(Debug, Default)]
pub struct Knob {
    shown: Option<u8>,
    turning: bool,
    wanted: Option<u8>,
    /// A command without an answer may have been applied: a notch counted from the volume
    /// shown could jump.
    doubt: bool,
}

impl Knob {
    /// The volume LMS holds. Returns what the banner has to show: nothing for the first one
    /// after a connection, nor while the knob turns.
    pub fn told(&mut self, level: u8) -> Option<u8> {
        if self.turning {
            return None;
        }
        let before = self.shown.replace(level)?;
        (before != level).then_some(level)
    }

    /// Returns the volume to show and to send; `None` when the notches do nothing because the
    /// volume of LMS is not known.
    pub fn turn(&mut self, notches: i32) -> Option<u8> {
        self.turn_by(notches, |from, by| {
            let to = by.saturating_add(i32::from(from)).clamp(0, 100);
            u8::try_from(to).unwrap_or(from)
        })
    }

    /// The same while the server rings an alarm. `sent`: the volume it was given for the ring and
    /// does not tell yet, counted from by the first notch.
    pub fn turn_ring(&mut self, notches: i32, sent: Option<u8>) -> Option<u8> {
        if !self.turning && self.shown.is_some() {
            self.shown = sent.or(self.shown);
        }
        self.turn_by(notches, melosik_alarm::turned)
    }

    fn turn_by(&mut self, notches: i32, moved: impl FnOnce(u8, i32) -> u8) -> Option<u8> {
        let from = self.shown.filter(|_| !self.doubt)?;
        let to = moved(from, notches.saturating_mul(KNOB_STEP));
        self.shown = Some(to);
        // Sent even when it did not move: another controller may have changed it in LMS.
        self.wanted = Some(to);
        self.turning = true;
        Some(to)
    }

    /// The volume to send now: only the latest one.
    pub fn to_send(&mut self) -> Option<u8> {
        self.wanted.take()
    }

    /// The knob is let go: nothing leaves any more, and LMS has the last word again.
    pub fn rest(&mut self) {
        self.turning = false;
        self.wanted = None;
    }

    /// A command had no good answer: what waited behind it is dropped, and the notches do
    /// nothing until [`Self::confirmed`].
    pub fn failed(&mut self) {
        self.rest();
        self.doubt = true;
    }

    pub fn doubted(&self) -> bool {
        self.doubt
    }

    /// The volume about to be told was asked after the failure. A status LMS pushes on its
    /// own may predate the command and does not count.
    pub fn confirmed(&mut self) {
        self.doubt = false;
    }

    /// The server or the volume setting is gone: no volume is known any more.
    pub fn lost(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(level: u8) -> Knob {
        let mut knob = Knob::default();
        assert_eq!(knob.told(level), None);
        knob
    }

    #[test]
    fn a_notch_before_lms_has_told_the_volume_does_nothing() {
        let mut knob = Knob::default();
        assert_eq!(knob.turn(3), None);
        assert_eq!(knob.to_send(), None);
        assert_eq!(knob.told(40), None, "nor does it count later");
        assert_eq!(knob.turn(1), Some(42));
        assert_eq!(knob.to_send(), Some(42));
        assert_eq!(knob.to_send(), None);
    }

    #[test]
    fn both_ends_stop_each_notch() {
        let mut knob = at(4);
        let shown: Vec<_> = [-1, -1, -1, -1, -1, 1, 1, 1].map(|n| knob.turn(n)).into();
        assert_eq!(shown, [2, 0, 0, 0, 0, 2, 4, 6].map(Some));
        assert_eq!(knob.to_send(), Some(6));

        let mut knob = at(97);
        let shown: Vec<_> = [1, 1, 1, -1].map(|n| knob.turn(n)).into();
        assert_eq!(shown, [99, 100, 100, 98].map(Some));
        assert_eq!(knob.to_send(), Some(98));
        assert_eq!(knob.turn(i32::MAX), Some(100));
        assert_eq!(knob.turn(i32::MIN), Some(0));
    }

    #[test]
    fn a_ring_is_not_turned_under_its_floor() {
        let mut knob = at(14);
        let shown: Vec<_> = [-1, -1, -1, 1].map(|n| knob.turn_ring(n, None)).into();
        assert_eq!(shown, [12, 10, 10, 12].map(Some));
        assert_eq!(knob.turn_ring(i32::MIN, None), Some(10));
        assert_eq!(knob.turn_ring(i32::MAX, None), Some(100));

        let mut knob = at(3);
        assert_eq!(knob.turn_ring(-1, None), Some(3));
        assert_eq!(knob.turn_ring(1, None), Some(10));
        assert_eq!(Knob::default().turn_ring(1, None), None);
    }

    #[test]
    fn the_first_notch_of_a_ring_starts_from_the_volume_sent_for_it() {
        let mut knob = at(70);
        assert_eq!(knob.turn_ring(-1, Some(50)), Some(48));
        assert_eq!(knob.turn_ring(-1, Some(50)), Some(46), "turning by now");
        knob.rest();
        assert_eq!(knob.turn_ring(-1, None), Some(44));
        knob.failed();
        assert_eq!(knob.turn_ring(-1, Some(44)), None);
        assert_eq!(Knob::default().turn_ring(1, Some(44)), None);
    }

    #[test]
    fn a_notch_against_an_end_is_still_sent() {
        let mut knob = at(100);
        assert_eq!(knob.turn(1), Some(100));
        assert_eq!(knob.to_send(), Some(100));
    }

    #[test]
    fn the_knob_wins_while_it_turns_and_lms_once_it_rests() {
        let mut knob = at(40);
        assert_eq!(knob.turn(1), Some(42));
        assert_eq!(knob.told(10), None);
        assert_eq!(knob.turn(1), Some(44));
        knob.rest();
        assert_eq!(knob.to_send(), None, "nothing leaves once let go");
        assert_eq!(knob.told(10), Some(10));
        assert_eq!(knob.told(10), None);
        assert_eq!(knob.told(12), Some(12), "a change made elsewhere");
    }

    #[test]
    fn a_failure_drops_what_waits_until_the_volume_is_confirmed() {
        let mut knob = at(40);
        knob.turn(1);
        assert_eq!(knob.to_send(), Some(42));
        knob.turn(5);
        knob.failed();
        assert_eq!(knob.to_send(), None);
        assert_eq!(knob.turn(1), None, "LMS may hold 40 or 42");
        assert_eq!(knob.told(40), Some(40));
        assert_eq!(knob.turn(1), None, "shown, not trusted");
        assert!(knob.doubted());
        knob.confirmed();
        assert_eq!(knob.told(42), Some(42));
        assert_eq!(knob.turn(1), Some(44));
    }

    #[test]
    fn a_lost_server_leaves_nothing_behind() {
        let mut knob = at(40);
        knob.turn(1);
        knob.lost();
        assert_eq!(knob.to_send(), None);
        assert_eq!(knob.turn(1), None);
        assert_eq!(knob.told(42), None, "the first volume is not shown");
    }
}
