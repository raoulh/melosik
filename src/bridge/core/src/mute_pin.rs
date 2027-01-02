//! Level of the Amp4's mute pin, and the test that holds it low while the sound plays. The
//! normal mute writes the volume registers as well, so only this test shows that the pin
//! silences the amplifier by itself.

/// Longest time a test holds the pin.
pub const TEST_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Test {
    until: u64,
    usb_losses: u32,
}

/// The pin is the mute rule or the test: a test can only add a mute to the rule's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MutePin {
    muted: bool,
    test: Option<Test>,
    ended: bool,
}

impl Default for MutePin {
    fn default() -> Self {
        Self::new()
    }
}

impl MutePin {
    pub const fn new() -> MutePin {
        MutePin {
            muted: true,
            test: None,
            ended: false,
        }
    }

    /// What supervision wants. Its mute ends the test: the next sound must not start mute.
    pub fn rule(&mut self, muted: bool) {
        self.muted = muted;
        if muted {
            self.end();
        }
    }

    /// Refused when the rule mutes already: there is no sound to silence.
    pub fn start(&mut self, now: u64, usb_losses: u32) -> bool {
        if self.muted {
            return false;
        }
        self.test = Some(Test {
            until: now + TEST_MS,
            usb_losses,
        });
        true
    }

    /// Ends a test that is due. `true` once per test ended, whatever ended it.
    ///
    /// `usb_losses` counts the losses of the host and is read before `bus`. While the host is
    /// away the pin waits for the rule to mute: released at once, it would sound until then.
    pub fn update(&mut self, now: u64, bus: bool, usb_losses: u32) -> bool {
        if let Some(t) = self.test
            && (now >= t.until || (bus && usb_losses != t.usb_losses))
        {
            self.end();
        }
        core::mem::take(&mut self.ended)
    }

    fn end(&mut self) {
        self.ended |= self.test.take().is_some();
    }

    pub fn testing(&self) -> bool {
        self.test.is_some()
    }

    pub fn is_low(&self) -> bool {
        self.muted || self.testing()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing() -> MutePin {
        let mut p = MutePin::new();
        p.rule(false);
        assert!(!p.is_low());
        p
    }

    #[test]
    fn the_pin_follows_the_rule_without_a_test() {
        let mut p = MutePin::default();
        assert!(p.is_low());
        p.rule(false);
        assert!(!p.is_low());
        p.rule(true);
        assert!(p.is_low());
        assert!(!p.update(u64::MAX, true, 9), "no test, none ends");
    }

    #[test]
    fn a_test_holds_the_pin_low_for_its_time_and_no_longer() {
        let mut p = playing();
        assert!(p.start(500, 3));
        assert!(p.testing() && p.is_low());
        assert!(!p.update(500 + TEST_MS - 1, true, 3));
        assert!(p.is_low());
        assert!(p.update(500 + TEST_MS, true, 3));
        assert!(!p.testing() && !p.is_low());
        assert!(!p.update(501 + TEST_MS, true, 3), "told once");
    }

    #[test]
    fn the_time_ends_a_test_even_without_a_host() {
        let mut p = playing();
        assert!(p.start(0, 0));
        assert!(p.update(TEST_MS, false, 1));
        assert!(!p.testing());
    }

    #[test]
    fn a_second_command_counts_its_time_from_itself() {
        let mut p = playing();
        assert!(p.start(0, 0));
        assert!(p.start(4000, 0));
        assert!(!p.update(4000 + TEST_MS - 1, true, 0));
        assert!(p.update(4000 + TEST_MS, true, 0));
    }

    #[test]
    fn a_test_never_unmutes_what_the_rule_keeps_muted() {
        let mut p = MutePin::new();
        assert!(!p.start(0, 0));
        assert!(p.is_low() && !p.testing());
        assert!(!p.update(TEST_MS, true, 1));
        assert!(p.is_low());
    }

    #[test]
    fn the_rule_ends_a_test_when_it_mutes_and_the_pin_stays_low() {
        let mut p = playing();
        assert!(p.start(0, 0));
        p.rule(false);
        assert!(p.testing() && p.is_low(), "an unmute leaves the test alone");
        p.rule(true);
        assert!(!p.testing() && p.is_low());
        assert!(p.update(1, true, 0));
        assert!(p.is_low());
        p.rule(false);
        assert!(!p.is_low(), "the next sound is heard");
    }

    #[test]
    fn a_lost_host_ends_a_test_without_raising_the_pin_first() {
        let mut p = playing();
        assert!(p.start(0, 7));
        assert!(!p.update(1, false, 8));
        assert!(p.is_low(), "the rule has not muted yet");
        p.rule(true);
        assert!(p.update(2, false, 8));
        assert!(p.is_low() && !p.testing());
    }

    #[test]
    fn a_host_lost_and_back_between_two_passes_ends_a_test() {
        let mut p = playing();
        assert!(p.start(0, u32::MAX));
        assert!(p.update(1, true, 0));
        assert!(!p.testing());
    }

    /// Every order of the events, the level compared with the one the rule alone gives.
    #[test]
    fn the_pin_is_never_higher_than_the_rule_alone() {
        const EVENTS: u32 = 6;
        const LENGTH: u32 = 6;
        for mut code in 0..EVENTS.pow(LENGTH) {
            let (mut p, mut muted) = (MutePin::new(), true);
            let (mut now, mut losses) = (0, 0);
            for _ in 0..LENGTH {
                match code % EVENTS {
                    0 | 1 => {
                        muted = code % EVENTS == 0;
                        p.rule(muted);
                    }
                    2 => assert_eq!(p.start(now, losses), !muted),
                    3 => {
                        now += TEST_MS / 2;
                        p.update(now, true, losses);
                    }
                    4 => {
                        losses += 1;
                        p.update(now, false, losses);
                    }
                    _ => {
                        p.update(now, true, losses);
                    }
                }
                code /= EVENTS;
                assert_eq!(p.is_low(), muted || p.testing());
                assert!(!(muted && p.testing()));
            }
        }
    }
}
