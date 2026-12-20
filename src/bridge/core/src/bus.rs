//! Failure policy of the amplifier I2C bus: which failures free the bus by hand and are
//! tried again, and the recovery itself.
//!
//! A transfer cut by a timeout can leave the target in the middle of a byte, holding SDA low,
//! and the controller in a state its next transfer does not leave. So after a timeout or a bus
//! error the controller is dropped, the lines are driven as GPIO, and a fresh controller is
//! made for the next transfer.

use crate::lines::{Line, Pins};
use crate::scan::{Issue, Lines, RECOVERY_PULSES};

/// Attempts of one transfer: the first, and one more after a recovery. Register writes are
/// idempotent, so a write that may have landed is safe to repeat.
pub const TRIES: u8 = 2;
/// Half period of the recovery clock, the controller's 100 kHz.
pub const HALF_US: u32 = 5;
/// Longest wait for SCL to come back high once released.
pub const RISE_LIMIT_US: u32 = 100;

/// A NACK leaves the bus idle (the controller sent its STOP); the other failures may not.
pub fn recovers(issue: Issue) -> bool {
    issue != Issue::NoAck
}

/// Whether attempt number `tried` (from 1), failed with `issue`, is tried again. A NACK is
/// not: an absent or resetting amplifier is the supervisor's backoff to handle.
pub fn retries(issue: Issue, tried: u8) -> bool {
    recovers(issue) && tried < TRIES
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recovery {
    /// SCL pulses sent before the target let SDA go.
    pub pulses: u8,
    /// SCL did not rise within `RISE_LIMIT_US`: something holds the clock low.
    pub scl_stuck: bool,
    pub after: Lines,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub issue: Issue,
    /// Levels with both lines released, right after the failure.
    pub lines: Lines,
    pub recovery: Option<Recovery>,
}

/// The failed attempts of one transfer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trace {
    pub failures: [Option<Failure>; TRIES as usize],
}

impl Trace {
    pub fn push(&mut self, f: Failure) {
        if let Some(slot) = self.failures.iter_mut().find(|s| s.is_none()) {
            *slot = Some(f);
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Failure> {
        self.failures.iter().flatten()
    }

    pub fn recoveries(&self) -> u8 {
        self.iter().filter(|f| f.recovery.is_some()).count() as u8
    }
}

/// Reads both lines released. The pins must not belong to the I2C controller.
pub fn levels(pins: &mut impl Pins) -> Lines {
    pins.release(Line::Sda);
    pins.release(Line::Scl);
    pins.delay_us(HALF_US);
    Lines {
        sda: pins.is_high(Line::Sda),
        scl: pins.is_high(Line::Scl),
    }
}

/// Clocks SCL until the target lets SDA go (at most `RECOVERY_PULSES`), then sends a STOP so
/// every target sees the bus idle.
pub fn recover(pins: &mut impl Pins) -> Recovery {
    pins.release(Line::Sda);
    let mut scl_stuck = !clock_up(pins);
    let mut pulses = 0;
    while !scl_stuck && pulses < RECOVERY_PULSES && !pins.is_high(Line::Sda) {
        pins.drive_low(Line::Scl);
        pins.delay_us(HALF_US);
        scl_stuck = !clock_up(pins);
        pulses += 1;
    }
    if !scl_stuck {
        pins.drive_low(Line::Scl);
        pins.delay_us(HALF_US);
        pins.drive_low(Line::Sda);
        pins.delay_us(HALF_US);
        scl_stuck = !clock_up(pins);
        pins.release(Line::Sda);
    }
    Recovery {
        pulses,
        scl_stuck,
        after: levels(pins),
    }
}

/// Releases SCL and waits for it to rise, then holds the high half period.
fn clock_up(pins: &mut impl Pins) -> bool {
    pins.release(Line::Scl);
    let start = pins.now_us();
    while !pins.is_high(Line::Scl) {
        if pins.now_us().wrapping_sub(start) >= RISE_LIMIT_US {
            return false;
        }
        pins.delay_us(1);
    }
    pins.delay_us(HALF_US);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A target that holds SDA low for `hold` more SCL falling edges, or forever with `None`;
    /// and a clock that may be held low by someone else.
    struct Stuck {
        hold: Option<u8>,
        scl_held_low: bool,
        scl_low: bool,
        sda_low: bool,
        /// (scl, sda) after every change, to find the STOP.
        edges: Vec<(bool, bool)>,
        t: u32,
    }

    impl Stuck {
        fn new(hold: Option<u8>) -> Stuck {
            Stuck {
                hold,
                scl_held_low: false,
                scl_low: false,
                sda_low: false,
                edges: Vec::new(),
                t: 0,
            }
        }

        fn scl(&self) -> bool {
            !self.scl_low && !self.scl_held_low
        }

        fn sda(&self) -> bool {
            !self.sda_low && self.hold == Some(0)
        }

        fn stopped(&self) -> bool {
            self.edges
                .windows(2)
                .any(|w| w[0] == (true, false) && w[1] == (true, true))
        }
    }

    impl Pins for Stuck {
        fn drive_low(&mut self, line: Line) {
            match line {
                Line::Scl => {
                    if self.scl() {
                        self.hold = self.hold.map(|h| h.saturating_sub(1));
                    }
                    self.scl_low = true;
                }
                Line::Sda => self.sda_low = true,
            }
            self.edges.push((self.scl(), self.sda()));
        }

        fn release(&mut self, line: Line) {
            match line {
                Line::Scl => self.scl_low = false,
                Line::Sda => self.sda_low = false,
            }
            self.edges.push((self.scl(), self.sda()));
        }

        fn is_high(&mut self, line: Line) -> bool {
            match line {
                Line::Scl => self.scl(),
                Line::Sda => self.sda(),
            }
        }

        fn now_us(&mut self) -> u32 {
            self.t
        }

        fn delay_us(&mut self, us: u32) {
            self.t += us;
        }
    }

    #[test]
    fn only_a_nack_skips_the_recovery_and_the_retry() {
        assert!(!recovers(Issue::NoAck));
        assert!(!retries(Issue::NoAck, 1));
        for issue in [Issue::Timeout, Issue::ArbitrationLoss, Issue::Other] {
            assert!(recovers(issue));
            assert!(retries(issue, 1));
            assert!(!retries(issue, TRIES));
        }
    }

    #[test]
    fn idle_bus_gets_a_stop_and_no_pulse() {
        let mut bus = Stuck::new(Some(0));
        assert_eq!(
            levels(&mut bus),
            Lines {
                sda: true,
                scl: true
            }
        );
        let r = recover(&mut bus);
        assert_eq!(
            r,
            Recovery {
                pulses: 0,
                scl_stuck: false,
                after: Lines {
                    sda: true,
                    scl: true
                },
            }
        );
        assert!(bus.stopped());
    }

    #[test]
    fn target_holding_sda_is_clocked_free() {
        let mut bus = Stuck::new(Some(3));
        assert_eq!(
            levels(&mut bus),
            Lines {
                sda: false,
                scl: true
            }
        );
        let r = recover(&mut bus);
        assert_eq!(r.pulses, 3);
        assert!(!r.scl_stuck);
        assert_eq!(
            r.after,
            Lines {
                sda: true,
                scl: true
            }
        );
        assert!(bus.stopped());
        // 100 kHz: a pulse is two half periods, the STOP three, the reads and the first
        // rise one each.
        assert_eq!(bus.t, (3 * 2 + 3 + 3) * HALF_US);
    }

    #[test]
    fn pulses_stop_at_the_limit() {
        let mut bus = Stuck::new(None);
        let r = recover(&mut bus);
        assert_eq!(r.pulses, RECOVERY_PULSES);
        assert_eq!(
            r.after,
            Lines {
                sda: false,
                scl: true
            }
        );
        assert!(!bus.stopped());
    }

    #[test]
    fn clock_held_low_is_bounded() {
        let mut bus = Stuck::new(Some(0));
        bus.scl_held_low = true;
        let r = recover(&mut bus);
        assert!(r.scl_stuck);
        assert_eq!(r.pulses, 0);
        assert_eq!(
            r.after,
            Lines {
                sda: true,
                scl: false
            }
        );
        assert!(bus.t <= RISE_LIMIT_US + 2 * HALF_US);
    }

    #[test]
    fn trace_keeps_the_failures_in_order() {
        let f = |issue, recovery| Failure {
            issue,
            lines: Lines {
                sda: true,
                scl: true,
            },
            recovery,
        };
        let r = Recovery {
            pulses: 1,
            scl_stuck: false,
            after: Lines {
                sda: true,
                scl: true,
            },
        };
        let mut t = Trace::default();
        assert_eq!(t.recoveries(), 0);
        t.push(f(Issue::Timeout, Some(r)));
        t.push(f(Issue::NoAck, None));
        t.push(f(Issue::Other, Some(r)));
        let issues: Vec<Issue> = t.iter().map(|f| f.issue).collect();
        assert_eq!(issues, [Issue::Timeout, Issue::NoAck]);
        assert_eq!(t.recoveries(), 1);
    }
}
