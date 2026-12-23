//! What the status LEDs show: the RGB LED of an RP2040-Zero and the single green LED of a
//! Pico, which must tell the same states apart by blinking. The meaning of each pattern is
//! in the bridge README.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmpState {
    /// Not supplied, starting or stopping: nothing is known of the amplifier.
    Off,
    /// It did not answer the last time it was asked.
    Missing,
    /// The amplifier reported an error, pulled its error line, or keeps resetting.
    Fault,
    Ok,
}

/// State the LED shows: what supervision reports, or a fault while the amplifier pulls its
/// error line.
pub fn amp_state(reported: AmpState, error_line_low: bool) -> AmpState {
    match reported {
        AmpState::Ok if error_line_low => AmpState::Fault,
        s => s,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub usb: bool,
    pub playing: bool,
    pub amp: AmpState,
    /// Resets caused by a panic or a watchdog timeout since power-on.
    pub panics: u32,
    pub underruns: u32,
    pub overruns: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Show {
    pub rgb: [u8; 3],
    pub board: bool,
}

pub const TICK_MS: u32 = 100;
const PANIC_PERIOD: u32 = 30;
const PANIC_TICKS: u32 = 3;

pub const RED: [u8; 3] = [16, 0, 0];
pub const GREEN: [u8; 3] = [0, 16, 0];
pub const BLUE: [u8; 3] = [0, 0, 16];
pub const IDLE: [u8; 3] = [4, 4, 4];
pub const OFF: [u8; 3] = [0, 0, 0];
pub const UNDERRUN: [u8; 3] = [16, 12, 0];
pub const OVERRUN: [u8; 3] = [0, 12, 16];
pub const PANIC: [u8; 3] = [16, 0, 16];

/// Called every `TICK_MS`. A change of an xrun counter shows for one tick.
pub struct Indicator {
    tick: u32,
    underruns: u32,
    overruns: u32,
}

impl Indicator {
    pub const fn new(underruns: u32, overruns: u32) -> Indicator {
        Indicator {
            tick: 0,
            underruns,
            overruns,
        }
    }

    pub fn step(&mut self, s: &Status) -> Show {
        let t = self.tick;
        self.tick = self.tick.wrapping_add(1);
        let flash = if s.underruns != self.underruns {
            Some(UNDERRUN)
        } else if s.overruns != self.overruns {
            Some(OVERRUN)
        } else {
            None
        };
        self.underruns = s.underruns;
        self.overruns = s.overruns;
        let panic = s.panics > 0 && t % PANIC_PERIOD < PANIC_TICKS;

        let (rgb, board) = match s.amp {
            AmpState::Missing => (if t % 10 < 5 { RED } else { OFF }, t % 10 < 5),
            AmpState::Fault => (RED, t.is_multiple_of(2)),
            AmpState::Ok | AmpState::Off if s.playing => (GREEN, true),
            AmpState::Ok | AmpState::Off if s.usb => (BLUE, t.is_multiple_of(20)),
            AmpState::Ok | AmpState::Off => (IDLE, false),
        };
        let rgb = match flash {
            Some(c) => c,
            None if panic && t.is_multiple_of(PANIC_PERIOD) => PANIC,
            None => rgb,
        };
        Show {
            rgb,
            board: board ^ flash.is_some() ^ panic,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(amp: AmpState) -> Status {
        Status {
            usb: true,
            playing: false,
            amp,
            panics: 0,
            underruns: 0,
            overruns: 0,
        }
    }

    fn run(s: &Status, ticks: usize) -> Vec<Show> {
        let mut i = Indicator::new(s.underruns, s.overruns);
        (0..ticks).map(|_| i.step(s)).collect()
    }

    fn board(v: &[Show]) -> Vec<bool> {
        v.iter().map(|s| s.board).collect()
    }

    #[test]
    fn a_low_error_line_turns_ok_into_a_fault() {
        assert_eq!(amp_state(AmpState::Ok, false), AmpState::Ok);
        assert_eq!(amp_state(AmpState::Ok, true), AmpState::Fault);
        assert_eq!(amp_state(AmpState::Fault, false), AmpState::Fault);
        assert_eq!(amp_state(AmpState::Missing, true), AmpState::Missing);
        // Without its supply the amplifier may well pull the line.
        assert_eq!(amp_state(AmpState::Off, true), AmpState::Off);
    }

    #[test]
    fn each_state_has_its_own_pattern_on_both_boards() {
        let missing = run(&status(AmpState::Missing), 20);
        assert_eq!(missing[0].rgb, RED);
        assert_eq!(missing[5].rgb, OFF);
        assert_eq!(board(&missing[..10]).iter().filter(|b| **b).count(), 5);

        let fault = run(&status(AmpState::Fault), 20);
        assert!(fault.iter().all(|s| s.rgb == RED));
        assert_eq!(board(&fault[..4]), [true, false, true, false]);

        let mut s = status(AmpState::Ok);
        s.playing = true;
        let playing = run(&s, 20);
        assert!(playing.iter().all(|s| s.rgb == GREEN && s.board));

        let usb = run(&status(AmpState::Ok), 40);
        assert!(usb.iter().all(|s| s.rgb == BLUE));
        assert_eq!(board(&usb).iter().filter(|b| **b).count(), 2);

        let mut s = status(AmpState::Ok);
        s.usb = false;
        let idle = run(&s, 20);
        assert!(idle.iter().all(|s| s.rgb == IDLE && !s.board));
    }

    #[test]
    fn an_amplifier_without_supply_shows_the_host_state() {
        for (usb, playing) in [(false, false), (true, false), (true, true)] {
            let mut ok = status(AmpState::Ok);
            (ok.usb, ok.playing) = (usb, playing);
            let mut off = ok;
            off.amp = AmpState::Off;
            assert_eq!(run(&off, 40), run(&ok, 40));
        }
    }

    #[test]
    fn xrun_counter_change_flashes_one_tick() {
        let mut s = status(AmpState::Ok);
        s.playing = true;
        let mut i = Indicator::new(0, 0);
        assert_eq!(i.step(&s).rgb, GREEN);
        s.underruns = 1;
        assert_eq!(
            i.step(&s),
            Show {
                rgb: UNDERRUN,
                board: false
            }
        );
        assert_eq!(i.step(&s).rgb, GREEN);
        s.overruns = 7;
        assert_eq!(i.step(&s).rgb, OVERRUN);
        assert_eq!(i.step(&s).rgb, GREEN);
        s.underruns = 2;
        s.overruns = 8;
        assert_eq!(i.step(&s).rgb, UNDERRUN);
    }

    #[test]
    fn panics_show_every_three_seconds() {
        let mut s = status(AmpState::Ok);
        s.playing = true;
        s.panics = 1;
        let v = run(&s, 60);
        let magenta: Vec<_> = (0..60).filter(|&t| v[t].rgb == PANIC).collect();
        assert_eq!(magenta, [0, 30]);
        let dark: Vec<_> = (0..60).filter(|&t| !v[t].board).collect();
        assert_eq!(dark, [0, 1, 2, 30, 31, 32]);
    }
}
