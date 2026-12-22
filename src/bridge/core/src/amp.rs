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

/// MA12070P registers the firmware reads and writes, in the order the I2C scan tool shows them.
pub const MA12070P_REGS: [u8; 5] = [
    ma::ERRORS_LIVE,
    ma::I2S_FORMAT,
    ma::I2S_CONFIG,
    ma::VOL_DB,
    ma::VOL_LSB,
];

/// MA12070P error bits, the same in the live register and the accumulator (datasheet V1.1,
/// table 8-14).
pub const MA12070P_ERROR_BITS: [&str; 8] = [
    "flying capacitor over-voltage",
    "over-current",
    "PLL error",
    "PVDD under-voltage",
    "over-temperature warning",
    "over-temperature error",
    "pin-to-pin low impedance",
    "DC protection",
];

/// Every MA12070P register, dumped on request.
const MA12070P_ALL: [u8; 128] = {
    let mut a = [0; 128];
    let mut i = 0;
    while i < a.len() {
        a[i] = i as u8;
        i += 1;
    }
    a
};

/// TAS5756M page 0 registers the bridge writes.
const TAS5756M_USED: [u8; 6] = [
    tas::PAGE,
    tas::POWER,
    tas::PLL_REF,
    tas::FORMAT,
    tas::VOL_LEFT,
    tas::VOL_RIGHT,
];

mod ma {
    pub const ERR_HANDLER: u8 = 0x2D;
    pub const EH_CLEAR: u8 = 0x04;
    pub const ERRORS_ACC: u8 = 0x6D;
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
    pub const LIMITER_ENABLE: u8 = 0x40;
    /// Limiter thresholds in dBFS, one register per channel, coded as `VOL_DB`.
    pub const LIMIT_0L: u8 = 0x47;
    pub const LIMIT_0R: u8 = 0x48;
    pub const LIMIT_1L: u8 = 0x49;
    pub const LIMIT_1R: u8 = 0x4A;
    /// Quarter-dB fractions of the four thresholds.
    pub const LIMIT_LSB: u8 = 0x4B;
    /// -100 dBFS: the code is 24 - dB (datasheet V1.1, table 8-9, page 20).
    pub const LIMIT_TEST: u8 = VOL_0DB + 100;
    /// Limiter active per channel in bits 7:4, clip monitors in bits 3:0.
    pub const MONITOR: u8 = 0x7E;
    /// The limiter can engage falsely at a total gain of -64.25 dB or below (erratum 1.4),
    /// so lower host volumes are muted instead.
    pub const FLOOR: i16 = -64 * super::volume::DB;
}

mod tas {
    pub const PAGE: u8 = 0x00;
    pub const POWER: u8 = 0x02;
    /// Clears the standby and power-down requests. The datasheet puts standby at bit 5 and
    /// the Linux driver at bit 4: zero clears both.
    pub const POWER_RUN: u8 = 0x00;
    /// PLL reference select (SREF, bits 6:4).
    pub const PLL_REF: u8 = 0x0D;
    /// PLL locked to BCK: the bridge sends no MCLK.
    pub const PLL_REF_BCK: u8 = 0x10;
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

/// Register values a configured amplifier holds, read back to notice that it has reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Regs {
    regs: [(u8, u8); Regs::CAPACITY],
    len: usize,
}

impl Regs {
    pub const CAPACITY: usize = 8;

    fn set(&mut self, reg: u8, value: u8) {
        match self.regs[..self.len].iter_mut().find(|r| r.0 == reg) {
            Some(r) => r.1 = value,
            None => {
                self.regs[self.len] = (reg, value);
                self.len += 1;
            }
        }
    }

    pub fn as_slice(&self) -> &[(u8, u8)] {
        &self.regs[..self.len]
    }
}

/// Time the amplifier's digital mute takes to ramp down from 0 dB before its clocks may
/// change. The TAS5756M default ramp takes about 2.3 ms at 44.1 kHz; the MA12070P ramp is
/// not published, so the margin is wide (not yet checked on the board).
pub const MUTE_RAMP_MS: u16 = 20;

/// Clocks must be valid this long after a rate change before the amplifier plays again:
/// about 4 ms for the TAS5756M; the MA12070P PLL lock time is not published.
pub const RELOCK_MS: u16 = 10;

/// Error bits that may stay set while the amplifier's clocks settle: bit 2, PLL error
/// (MA12070P datasheet V1.1, table 8-14). A flying-capacitor over-voltage (bit 0) is not
/// among them: it is a protection fault, and a corrupted read of it is discarded by the
/// confirm read.
pub const SETTLING_ERRORS: u8 = 0x04;

/// How long after a power-up or a rate change the PLL bit is re-checked before it makes a
/// fault. It can stay set for seconds after the clocks start, the lock time is not
/// published, and the amplifier protects itself meanwhile: a long window only delays the
/// fault indication. The measurement is in `docs/hardware/audio.md`, "USB to I2S bridge".
pub const SETTLE_MS: u32 = 15_000;

/// Most time since the last power-up or clean check during which a PLL error is still
/// re-checked, however often rate changes restart the window; past it the PLL error is a
/// fault.
pub const SETTLE_TOTAL_MS: u32 = 4 * SETTLE_MS;

/// Accumulated error bit telling that DC protection has shut the power stage down.
pub const DC_PROTECTION: u8 = 0x80;

/// Registers of the data test: the limiter, set far below any audible level, reports the
/// channels that carry data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataTest {
    /// Register and value that route the audio through the processor, and so the limiter.
    pub processor: (u8, u8),
    pub config: u8,
    /// Bit of `config` that zeroes the level ahead of the limiter, which then sees nothing.
    pub mute: u8,
    /// Bit of `config` that puts the limiter in the path.
    pub limiter: u8,
    /// Threshold registers with their values during the test.
    pub thresholds: [(u8, u8); DataTest::THRESHOLDS],
    /// Limiter activity, one bit per channel from bit 4 up: 0L, 0R, 1L, 1R.
    pub monitor: u8,
}

impl DataTest {
    pub const THRESHOLDS: usize = 5;
}

/// Pause before a non-zero error register is read again. With the I2S clocks running a read
/// can come back acknowledged but corrupted, and I2C cannot tell; a fresh transfer a moment
/// later does not repeat the corruption.
pub const CONFIRM_MS: u32 = 1;

impl Amp {
    /// What `power_up` then `output` leave in the registers.
    pub fn expected(self, vol: i16, mute: bool) -> Regs {
        let mut r = Regs {
            regs: [(0, 0); Regs::CAPACITY],
            len: 0,
        };
        for s in [self.power_up(vol), self.output(vol, mute)] {
            for op in s.as_slice() {
                if let Op::Write(reg, v) = *op {
                    r.set(reg, v);
                }
            }
        }
        r
    }

    /// Register that reads back live error flags, polled to report a fault.
    pub const fn error_register(self) -> Option<u8> {
        match self {
            Amp::Ma12070p => Some(ma::ERRORS_LIVE),
            Amp::Tas5756m => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Amp::Ma12070p => "MA12070P",
            Amp::Tas5756m => "TAS5756M",
        }
    }

    /// Register that keeps every error flag raised since it was last cleared.
    pub const fn accumulator(self) -> Option<u8> {
        match self {
            Amp::Ma12070p => Some(ma::ERRORS_ACC),
            Amp::Tas5756m => None,
        }
    }

    /// Register whose clear flag empties the accumulator.
    pub const fn error_handler(self) -> Option<u8> {
        match self {
            Amp::Ma12070p => Some(ma::ERR_HANDLER),
            Amp::Tas5756m => None,
        }
    }

    /// Values to write, in order, to the error handler register holding `current`: the clear
    /// flag low, high, low again. The datasheet asks for a low-to-high-to-low toggle, so the
    /// first write makes the edge certain even when the flag was already set.
    pub const fn clear_accumulator(self, current: u8) -> Option<[u8; 3]> {
        match self {
            Amp::Ma12070p => Some([
                current & !ma::EH_CLEAR,
                current | ma::EH_CLEAR,
                current & !ma::EH_CLEAR,
            ]),
            Amp::Tas5756m => None,
        }
    }

    pub const fn data_test(self) -> Option<DataTest> {
        match self {
            Amp::Ma12070p => Some(DataTest {
                processor: (ma::I2S_FORMAT, ma::I2S_WITH_PROCESSOR),
                config: ma::I2S_CONFIG,
                mute: ma::AUDIO_PROC_MUTE,
                limiter: ma::LIMITER_ENABLE,
                thresholds: [
                    (ma::LIMIT_0L, ma::LIMIT_TEST),
                    (ma::LIMIT_0R, ma::LIMIT_TEST),
                    (ma::LIMIT_1L, ma::LIMIT_TEST),
                    (ma::LIMIT_1R, ma::LIMIT_TEST),
                    (ma::LIMIT_LSB, 0),
                ],
                monitor: ma::MONITOR,
            }),
            Amp::Tas5756m => None,
        }
    }

    /// Registers a dump reads, in order.
    pub const fn dump_registers(self) -> &'static [u8] {
        match self {
            Amp::Ma12070p => &MA12070P_ALL,
            Amp::Tas5756m => &TAS5756M_USED,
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
                s.push(Op::Write(tas::PLL_REF, tas::PLL_REF_BCK));
                s.push(Op::Write(tas::FORMAT, tas::FORMAT_I2S_32));
                s.push(Op::Write(tas::POWER, tas::POWER_RUN));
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
                let mute = mute || vol < ma::FLOOR;
                let q = volume::attenuation_quarter_db(vol.max(ma::FLOOR));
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
    fn diagnostic_registers() {
        assert_eq!(Amp::Ma12070p.name(), "MA12070P");
        assert_eq!(Amp::Tas5756m.name(), "TAS5756M");
        assert_eq!(Amp::Ma12070p.accumulator(), Some(0x6D));
        assert_eq!(Amp::Tas5756m.accumulator(), None);
        assert_eq!(Amp::Ma12070p.error_handler(), Some(0x2D));
        assert_eq!(Amp::Tas5756m.error_handler(), None);
        assert_eq!(
            Amp::Ma12070p.clear_accumulator(0x31),
            Some([0x31, 0x35, 0x31])
        );
        assert_eq!(
            Amp::Ma12070p.clear_accumulator(0x04),
            Some([0x00, 0x04, 0x00])
        );
        assert_eq!(Amp::Tas5756m.clear_accumulator(0), None);
        let all = Amp::Ma12070p.dump_registers();
        assert_eq!(all.len(), 128);
        assert!(all.iter().enumerate().all(|(i, r)| usize::from(*r) == i));
        assert_eq!(
            Amp::Tas5756m.dump_registers(),
            [0x00, 0x02, 0x0D, 0x28, 0x3D, 0x3E]
        );
        // The dump covers every register the bridge writes.
        for amp in [Amp::Ma12070p, Amp::Tas5756m] {
            for (reg, _) in amp.expected(volume::DEFAULT, false).as_slice() {
                assert!(amp.dump_registers().contains(reg));
            }
        }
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
        assert_eq!(w, [(0x40, 0x18 + 64), (0x41, 0), (0x36, 0x81)]);
        // Above 0 dB the host is clamped: the amp never gains.
        assert_eq!(
            writes(&Amp::Ma12070p.output(i16::MAX, false))[0],
            (0x40, 0x18)
        );
    }

    #[test]
    fn ma12070p_mutes_below_the_limiter_erratum() {
        let w = writes(&Amp::Ma12070p.output(-64 * DB, false));
        assert_eq!(w, [(0x40, 0x18 + 64), (0x41, 0), (0x36, 0x01)]);
        let w = writes(&Amp::Ma12070p.output(-64 * DB - 1, false));
        assert_eq!(w, [(0x40, 0x18 + 64), (0x41, 0), (0x36, 0x81)]);
        let w = writes(&Amp::Ma12070p.output(-80 * DB, false));
        assert_eq!(w, [(0x40, 0x18 + 64), (0x41, 0), (0x36, 0x81)]);
        // The TAS5756M has no such erratum.
        assert_eq!(
            writes(&Amp::Tas5756m.output(-80 * DB, false))[0],
            (0x3D, 0x30 + 160)
        );
    }

    #[test]
    fn expected_registers_follow_the_last_write() {
        let r = Amp::Ma12070p.expected(-10 * DB, false);
        assert_eq!(
            r.as_slice(),
            [(0x36, 0x01), (0x35, 0x08), (0x40, 0x18 + 10), (0x41, 0)]
        );
        assert_eq!(
            Amp::Ma12070p.expected(-10 * DB, true).as_slice()[0],
            (0x36, 0x81)
        );
        let r = Amp::Tas5756m.expected(0, false);
        assert_eq!(
            r.as_slice(),
            [
                (0x00, 0x00),
                (0x3D, 0x30),
                (0x3E, 0x30),
                (0x0D, 0x10),
                (0x28, 0x03),
                (0x02, 0x00)
            ]
        );
        for amp in [Amp::Ma12070p, Amp::Tas5756m] {
            assert!(amp.expected(volume::MIN, true).as_slice().len() <= Regs::CAPACITY);
        }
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
        assert!(w.contains(&(0x0D, 0x10)));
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
