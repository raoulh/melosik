//! The volume the knob sets: one count for the banner and for LMS, so that both hold the same
//! value.

use std::future::pending;
use std::time::Duration;

use melosik_alarm::KnobOf;
use melosik_core::NowPlaying;
use melosik_player::KnobGain;
use tokio::time::{Instant, sleep_until};

/// Volume points per knob notch.
pub const KNOB_STEP: i32 = melosik_ui::VOLUME_STEP;

/// How long the knob keeps the last word after a notch. LMS sends its status 1.3 s after a
/// volume change; the 2.5 s it waits after a track change delay nothing here.
pub const KNOB_HOLD: Duration = Duration::from_millis(2500);

/// How long after the last notch a volume LMS did not take is still sent again.
pub const KNOB_KEEP: Duration = Duration::from_secs(60);

/// The volume shown, moved by the notches and set by LMS while the knob rests. It outlives a lost
/// connection: a volume heard is not taken back because the server went silent.
#[derive(Debug, Default)]
pub struct Knob {
    gain: KnobGain,
    shown: Option<u8>,
    turning: bool,
    wanted: Option<u8>,
    /// A command without an answer may have been applied: a notch counted from the volume
    /// shown could jump.
    doubt: bool,
    /// The last volume heard ahead of LMS, which did not say it took it.
    kept: Option<Kept>,
    /// When LMS has the last word on what was heard ahead of it.
    until: Option<Instant>,
    /// The volumes LMS may tell without anyone else having touched it: the one from before the
    /// notches and those sent since. One bit each.
    ours: u128,
    /// The last volume LMS told since the knob started to turn.
    noted: Option<u8>,
    of: KnobOf,
}

#[derive(Clone, Copy, Debug)]
struct Kept {
    last: u8,
    over: bool,
}

fn bit(level: u8) -> u128 {
    1 << level.min(100)
}

impl Knob {
    pub fn new(gain: KnobGain) -> Self {
        Self {
            gain,
            ..Self::default()
        }
    }

    /// The volume of a status, None when it has none. Returns what the banner has to show:
    /// nothing for the first one after a connection, nor while the knob turns.
    pub fn told_by(&mut self, np: &NowPlaying) -> Option<u8> {
        self.hears(np.volume?, np.muted)
    }

    #[cfg(test)]
    fn told(&mut self, level: u8) -> Option<u8> {
        self.hears(level, false)
    }

    fn hears(&mut self, level: u8, muted: bool) -> Option<u8> {
        let of_curve = (!muted).then_some(level);
        if self.turning {
            self.gain.noted(of_curve);
            self.noted = Some(level);
            return None;
        }
        if let Some(kept) = self.kept
            && !kept.over
            && !muted
            && level != kept.last
            && self.ours & bit(level) != 0
        {
            self.wanted = Some(kept.last);
            self.turning = true;
            self.noted = Some(level);
            return None;
        }
        self.kept = None;
        self.noted = None;
        self.ours = bit(level);
        self.gain.told(of_curve);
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

    /// The same for the music. `owed`: its volume, while LMS still holds the one of a ring that is
    /// over, counted from by the first notch.
    pub fn turn_music(&mut self, notches: i32, owed: Option<u8>) -> Option<u8> {
        if !self.turning
            && !self.doubt
            && let (Some(shown), Some(owed)) = (self.shown, owed)
        {
            // LMS may tell it again without anyone having chosen it for the music.
            self.ours |= bit(shown);
            self.shown = Some(owed);
        }
        self.turn(notches)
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
        if !self.turning {
            self.ours |= bit(from);
            self.noted = None;
        }
        self.shown = Some(to);
        // Sent even when it did not move: another controller may have changed it in LMS.
        self.wanted = Some(to);
        self.turning = true;
        Some(to)
    }

    /// Plays the volume just turned to without waiting for LMS, where its gain is known.
    pub fn hear(&mut self, now: Instant) {
        self.kept = None;
        if let Some(last) = self.wanted
            && self.gain.hear(last)
        {
            self.kept = Some(Kept { last, over: false });
            self.until = Some(now + KNOB_KEEP);
        }
    }

    /// The volume to send now: only the latest one.
    pub fn to_send(&mut self) -> Option<u8> {
        let level = self.wanted.take()?;
        self.ours |= bit(level);
        Some(level)
    }

    /// The number to send with `level`, see [`KnobGain::sending`].
    pub fn sequence_of(&self, level: u8) -> Option<u32> {
        self.gain.sending(level)
    }

    /// LMS took the last command.
    pub fn answered(&mut self) {
        if self.wanted.is_none() {
            self.kept = None;
        }
    }

    pub fn is_kept(&self) -> bool {
        self.kept.is_some()
    }

    /// The knob is let go: nothing leaves any more, and LMS has the last word again.
    pub fn rest(&mut self) {
        self.turning = false;
        self.wanted = None;
    }

    /// A command had no good answer: what waited behind it is dropped, and the notches do
    /// nothing until [`Self::confirmed`]. A volume already heard is not in doubt: it is sent
    /// again once LMS tells what it holds.
    pub fn failed(&mut self) {
        self.rest();
        self.doubt = self.kept.is_none();
    }

    /// LMS has to tell the volume it holds.
    pub fn doubted(&self) -> bool {
        self.doubt || (self.kept.is_some() && !self.turning)
    }

    /// The volume about to be told was asked after the failure. A status LMS pushes on its
    /// own may predate the command and does not count.
    pub fn confirmed(&mut self) {
        self.doubt = false;
    }

    /// The connection is gone. The knob goes on where its volume can be heard without LMS.
    pub fn lost(&mut self) {
        self.rest();
        if self.doubt || !self.gain.proven() {
            self.forget();
        }
    }

    /// Another server, or no volume setting any more: no volume is known.
    pub fn forget(&mut self) {
        self.gain.forget();
        *self = Self {
            of: self.of,
            ..Self::new(self.gain.clone())
        };
    }

    /// Ready once LMS was silent for too long after the last notch.
    pub fn expiry(&self) -> impl Future<Output = ()> + use<> {
        let until = self.until;
        async move {
            match until {
                Some(until) => sleep_until(until).await,
                None => pending().await,
            }
        }
    }

    /// The next volume LMS tells wins. Nothing moves before that.
    pub fn expired(&mut self) {
        self.until = None;
        if let Some(kept) = &mut self.kept {
            kept.over = true;
        }
        self.gain.expired();
    }

    /// The notches move the volume of `of` from now on. A volume turned for a ring is neither
    /// sent nor counted from after it as the one of the music, nor the other way round: LMS may
    /// have told the new one while the knob still had the last word.
    pub fn belongs(&mut self, of: KnobOf) {
        if self.of == of {
            return;
        }
        self.of = of;
        self.kept = None;
        self.rest();
        self.shown = self.noted.take().or(self.shown);
        self.until = None;
        self.ours = 0;
        self.gain.release();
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
    fn the_first_notch_after_a_ring_starts_from_the_volume_owed_to_the_music() {
        let mut knob = at(80);
        assert_eq!(knob.turn_music(1, Some(40)), Some(42));
        assert_eq!(knob.turn_music(1, Some(40)), Some(44), "turning by now");
        knob.rest();
        assert_eq!(knob.turn_music(-1, None), Some(42));
        assert_eq!(Knob::default().turn_music(1, Some(40)), None);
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
    fn a_new_owner_starts_from_the_last_volume_lms_told() {
        let mut knob = at(40);
        knob.turn(1);
        knob.told(20);
        knob.belongs(KnobOf::ServerRing);
        assert_eq!(knob.to_send(), None);
        assert_eq!(knob.turn(1), Some(22), "told while the knob turned");

        knob.told(24);
        knob.rest();
        knob.told(50);
        knob.belongs(KnobOf::Music);
        assert_eq!(knob.turn(1), Some(52), "told since");

        knob.told(30);
        knob.rest();
        knob.turn(1);
        knob.belongs(KnobOf::ServerRing);
        assert_eq!(knob.turn(1), Some(56), "nothing told since the notch");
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
