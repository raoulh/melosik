//! Amplifier register sequences, run over I2C by the firmware.
//!
//! Register facts and their sources are in `docs/hardware/audio.md`.

use crate::volume;

/// Control line of the amplifier, in its logical sense. Both lines are active low on the
/// MA12070P; the firmware skips them when the board does not bring them out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Enable,
    Mute,
}

/// One step of a sequence. Registers are 8-bit on both supported amps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Write(u8, u8),
    DelayMs(u16),
    Set(Line, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amp {
    Ma12070p,
    Tas5756m,
}

/// I2C addresses tried at power-up, the ones the Pi overlays use first.
pub const PROBE: [(Amp, u8); 8] = [
    (Amp::Ma12070p, 0x20),
    (Amp::Tas5756m, 0x4D),
    (Amp::Ma12070p, 0x21),
    (Amp::Ma12070p, 0x22),
    (Amp::Ma12070p, 0x23),
    (Amp::Tas5756m, 0x4C),
    (Amp::Tas5756m, 0x4E),
    (Amp::Tas5756m, 0x4F),
];

mod ma {
    pub const I2S_FORMAT: u8 = 0x35;
    /// I2S, with the audio processor on: the volume registers are bypassed without it.
    pub const I2S_WITH_PROCESSOR: u8 = 0x08;
    pub const I2S_CONFIG: u8 = 0x36;
    /// Capture on the rising SCK edge, left word while WS is low, 64 SCK per frame.
    pub const I2S_CONFIG_PLAY: u8 = 0x01;
    pub const AUDIO_PROC_MUTE: u8 = 0x80;
    pub const VOL_DB: u8 = 0x40;
    pub const VOL_LSB: u8 = 0x41;
    /// Register value for 0 dB; each step above it is 1 dB of attenuation.
    pub const VOL_0DB: u8 = 0x18;
    pub const ERRORS_LIVE: u8 = 0x7C;
}

mod tas {
    pub const PAGE: u8 = 0x00;
    pub const POWER: u8 = 0x02;
    pub const FORMAT: u8 = 0x28;
    /// I2S, 32-bit words: the bridge sends 64 BCLK per frame.
    pub const FORMAT_I2S_32: u8 = 0x03;
    pub const VOL_LEFT: u8 = 0x3D;
    pub const VOL_RIGHT: u8 = 0x3E;
    pub const VOL_0DB: u8 = 0x30;
    pub const VOL_MUTE: u8 = 0xFF;
}

/// Fixed-capacity list of steps, so sequences need no allocator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seq {
    ops: [Op; Seq::CAPACITY],
    len: usize,
}

impl Seq {
    pub const CAPACITY: usize = 12;

    const fn new() -> Seq {
        Seq {
            ops: [Op::DelayMs(0); Seq::CAPACITY],
            len: 0,
        }
    }

    fn push(&mut self, op: Op) {
        self.ops[self.len] = op;
        self.len += 1;
    }

    fn extend(&mut self, other: &Seq) {
        for op in other.as_slice() {
            self.push(*op);
        }
    }

    pub fn as_slice(&self) -> &[Op] {
        &self.ops[..self.len]
    }
}

impl Amp {
    /// Register that reads back live error flags, polled to report a fault.
    pub const fn error_register(self) -> Option<u8> {
        match self {
            Amp::Ma12070p => Some(ma::ERRORS_LIVE),
            Amp::Tas5756m => None,
        }
    }

    /// Steps from power-up to a configured, muted amplifier. The I2S clocks must already
    /// run: the MA12070P needs its clock before it is enabled, and the TAS5756M ignores
    /// writes until its clocks have been valid for about 4 ms.
    pub fn power_up(self, vol: i16) -> Seq {
        let mut s = Seq::new();
        match self {
            Amp::Ma12070p => {
                // Datasheet start-up order: enable with the mute line held, program, then
                // release the line; the processor mute keeps it silent until play.
                s.push(Op::Set(Line::Mute, true));
                s.push(Op::Set(Line::Enable, true));
                s.push(Op::DelayMs(2));
                s.push(Op::Write(
                    ma::I2S_CONFIG,
                    ma::I2S_CONFIG_PLAY | ma::AUDIO_PROC_MUTE,
                ));
                s.push(Op::Write(ma::I2S_FORMAT, ma::I2S_WITH_PROCESSOR));
                s.extend(&self.output(vol, true));
                s.push(Op::Set(Line::Mute, false));
            }
            Amp::Tas5756m => {
                s.push(Op::DelayMs(10));
                s.push(Op::Write(tas::PAGE, 0));
                s.extend(&self.output(vol, true));
                s.push(Op::Write(tas::FORMAT, tas::FORMAT_I2S_32));
                // Clears both standby and power-down, whichever bit the datasheet and the
                // Linux driver assign them.
                s.push(Op::Write(tas::POWER, 0));
            }
        }
        s
    }

    /// Volume and mute as the host sets them. Muting goes through the amplifier's own
    /// ramped digital mute, never through the I2S data, so it does not click.
    pub fn output(self, vol: i16, mute: bool) -> Seq {
        let mut s = Seq::new();
        match self {
            Amp::Ma12070p => {
                let q = volume::attenuation_quarter_db(vol);
                s.push(Op::Write(ma::VOL_DB, ma::VOL_0DB + (q / 4) as u8));
                s.push(Op::Write(ma::VOL_LSB, (q % 4) as u8));
                let m = if mute { ma::AUDIO_PROC_MUTE } else { 0 };
                s.push(Op::Write(ma::I2S_CONFIG, ma::I2S_CONFIG_PLAY | m));
            }
            Amp::Tas5756m => {
                let v = if mute {
                    tas::VOL_MUTE
                } else {
                    tas::VOL_0DB + volume::attenuation_half_db(vol) as u8
                };
                s.push(Op::Write(tas::VOL_LEFT, v));
                s.push(Op::Write(tas::VOL_RIGHT, v));
            }
        }
        s
    }

    /// Steps before the clocks stop or the board loses power.
    pub fn power_down(self) -> Seq {
        let mut s = Seq::new();
        s.extend(&self.output(volume::MIN, true));
        s.push(Op::DelayMs(10));
        if self == Amp::Ma12070p {
            s.push(Op::Set(Line::Mute, true));
            s.push(Op::DelayMs(1));
            s.push(Op::Set(Line::Enable, false));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::volume::DB;

    fn writes(s: &Seq) -> Vec<(u8, u8)> {
        s.as_slice()
            .iter()
            .filter_map(|op| match *op {
                Op::Write(r, v) => Some((r, v)),
                _ => None,
            })
            .collect()
    }

    fn position(s: &Seq, op: Op) -> usize {
        s.as_slice().iter().position(|o| *o == op).unwrap()
    }

    #[test]
    fn probe_lists_every_strap_once() {
        for amp in [Amp::Ma12070p, Amp::Tas5756m] {
            let mut a: Vec<u8> = PROBE.iter().filter(|p| p.0 == amp).map(|p| p.1).collect();
            a.sort();
            a.dedup();
            assert_eq!(a.len(), 4);
        }
        assert_eq!(PROBE[0], (Amp::Ma12070p, 0x20));
        assert_eq!(PROBE[1], (Amp::Tas5756m, 0x4D));
    }

    #[test]
    fn ma12070p_power_up_follows_datasheet_order() {
        let s = Amp::Ma12070p.power_up(volume::DEFAULT);
        let enable = position(&s, Op::Set(Line::Enable, true));
        assert!(position(&s, Op::Set(Line::Mute, true)) < enable);
        assert!(matches!(s.as_slice()[enable + 1], Op::DelayMs(d) if d >= 1));
        let first_write = s
            .as_slice()
            .iter()
            .position(|o| matches!(o, Op::Write(..)))
            .unwrap();
        assert!(enable < first_write);
        assert_eq!(s.as_slice().last(), Some(&Op::Set(Line::Mute, false)));
        let w = writes(&s);
        assert_eq!(w[0], (0x36, 0x81));
        assert_eq!(w[1], (0x35, 0x08));
        assert!(w.contains(&(0x40, 0x18 + 30)));
        assert_eq!(*w.last().unwrap(), (0x36, 0x81));
    }

    #[test]
    fn ma12070p_volume_in_quarter_db() {
        assert_eq!(
            writes(&Amp::Ma12070p.output(0, false)),
            [(0x40, 0x18), (0x41, 0), (0x36, 0x01)]
        );
        let w = writes(&Amp::Ma12070p.output(-10 * DB - 3 * DB / 4, false));
        assert_eq!(w, [(0x40, 0x18 + 10), (0x41, 3), (0x36, 0x01)]);
        let w = writes(&Amp::Ma12070p.output(volume::MIN, true));
        assert_eq!(w, [(0x40, 0x18 + 100), (0x41, 0), (0x36, 0x81)]);
        // Above 0 dB the host is clamped: the amp never gains.
        assert_eq!(
            writes(&Amp::Ma12070p.output(i16::MAX, false))[0],
            (0x40, 0x18)
        );
    }

    #[test]
    fn tas5756m_volume_in_half_db() {
        assert_eq!(
            writes(&Amp::Tas5756m.output(0, false)),
            [(0x3D, 0x30), (0x3E, 0x30)]
        );
        let w = writes(&Amp::Tas5756m.output(-20 * DB - DB / 2, false));
        assert_eq!(w, [(0x3D, 0x30 + 41), (0x3E, 0x30 + 41)]);
        let lowest = writes(&Amp::Tas5756m.output(volume::MIN, false))[0].1;
        assert!(lowest < 0xFF, "the lowest step must not be the mute code");
        assert_eq!(
            writes(&Amp::Tas5756m.output(-6 * DB, true)),
            [(0x3D, 0xFF), (0x3E, 0xFF)]
        );
    }

    #[test]
    fn tas5756m_power_up_waits_for_clocks_and_starts_muted() {
        let s = Amp::Tas5756m.power_up(volume::DEFAULT);
        assert!(matches!(s.as_slice()[0], Op::DelayMs(d) if d >= 4));
        let w = writes(&s);
        assert_eq!(w[0], (0x00, 0x00));
        assert_eq!(&w[1..3], [(0x3D, 0xFF), (0x3E, 0xFF)]);
        assert!(w.contains(&(0x28, 0x03)));
        assert_eq!(*w.last().unwrap(), (0x02, 0x00));
        assert!(!s.as_slice().iter().any(|o| matches!(o, Op::Set(..))));
    }

    #[test]
    fn power_down_mutes_before_disabling() {
        let s = Amp::Ma12070p.power_down();
        assert_eq!(writes(&s)[2], (0x36, 0x81));
        let mute = position(&s, Op::Set(Line::Mute, true));
        assert!(mute < position(&s, Op::Set(Line::Enable, false)));
        assert!(position(&s, Op::Write(0x36, 0x81)) < mute);
        let s = Amp::Tas5756m.power_down();
        assert_eq!(&writes(&s)[..], [(0x3D, 0xFF), (0x3E, 0xFF)]);
        assert!(matches!(s.as_slice().last(), Some(Op::DelayMs(_))));
    }

    #[test]
    fn error_register_only_on_ma12070p() {
        assert_eq!(Amp::Ma12070p.error_register(), Some(0x7C));
        assert_eq!(Amp::Tas5756m.error_register(), None);
    }

    #[test]
    fn sequences_fit() {
        for amp in [Amp::Ma12070p, Amp::Tas5756m] {
            assert!(amp.power_up(volume::DEFAULT).as_slice().len() <= Seq::CAPACITY);
            assert!(amp.power_down().as_slice().len() <= Seq::CAPACITY);
        }
    }
}
