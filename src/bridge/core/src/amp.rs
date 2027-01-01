//! Amplifier register sequences, run over I2C by the firmware.
//!
//! Register facts and their sources are in `docs/hardware/audio.md`.

use crate::volume;

/// Control lines of the amplifier board, in their logical sense: `Set(Mute, true)` silences.
/// They move the same way on both amplifiers; a line that a board does not bring out does
/// nothing there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Supply of the MA12070P power stage.
    Booster,
    Enable,
    /// Mute of the MA12070P, and of the TAS5756M power stage.
    Mute,
    /// BCLK, LRCLK and DATA: held low when off, since a line left high feeds an amplifier
    /// without supply through its input protections.
    Clocks,
}

/// What the control lines are driven to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lines {
    pub booster: bool,
    pub enable: bool,
    pub mute: bool,
    pub clocks: bool,
}

impl Lines {
    /// Held from the first instruction that configures the pins.
    pub const SAFE: Lines = Lines {
        booster: false,
        enable: false,
        mute: true,
        clocks: false,
    };

    pub fn set(&mut self, line: Line, on: bool) {
        match line {
            Line::Booster => self.booster = on,
            Line::Enable => self.enable = on,
            Line::Mute => self.mute = on,
            Line::Clocks => self.clocks = on,
        }
    }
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

/// From the safe state to an amplifier that answers on I2C, still muted: the order of the
/// Linux driver (`ma120x0p.c`) and its delays, except the first one. The amplifier must have
/// its I2S clocks before it is enabled.
pub const START: [Op; 9] = [
    Op::Set(Line::Mute, true),
    Op::Set(Line::Enable, false),
    Op::Set(Line::Booster, false),
    Op::Set(Line::Clocks, true),
    Op::DelayMs(50),
    Op::Set(Line::Booster, true),
    Op::DelayMs(200),
    Op::Set(Line::Enable, true),
    Op::DelayMs(50),
];

/// Time the supply of the power stage stays off before it may be switched on again.
pub const BOOSTER_REST_MS: u16 = 200;

/// Back to the safe state, with the rest the supply needs before the next `START`. The clocks
/// stop only once the amplifier is muted and disabled, or it would click.
pub const STOP: [Op; 7] = [
    Op::Set(Line::Mute, true),
    Op::DelayMs(30),
    Op::Set(Line::Enable, false),
    Op::Set(Line::Clocks, false),
    Op::DelayMs(200),
    Op::Set(Line::Booster, false),
    Op::DelayMs(BOOSTER_REST_MS),
];

/// Where `STOP` resumes once a fault has cut the mute and enable lines, then the clocks,
/// without a delay.
pub const STOP_AFTER_CUT: usize = 4;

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

/// Level of the TAS5756M in half decibels, so that a sample gives the same voltage at the
/// speaker on both boards and the limiter of the host fits both. The gain of the Amp4 is not
/// published and not yet measured: `src/bridge/README.md`, "First power-up of an Amp4", sets it.
pub const TAS5756M_TRIM_HALF_DB: i16 = -3;
/// Volts RMS of the Amp4 at 0 dBFS without the trim, which is computed from it: the two change
/// together. 26 dBV plus 1 dB, a typical tolerance of the datasheet and not a maximum: an amp may
/// be louder, only the measure tells.
pub const TAS5756M_FULL_SCALE_V: f64 = 22.4;
const _: () = {
    let full = tas::VOL_0DB as i16 - TAS5756M_TRIM_HALF_DB;
    let lowest = full - 2 * (volume::MIN / volume::DB);
    // The top code mutes: the lowest volume must stay under it.
    assert!(full >= 0 && lowest < tas::VOL_MUTE as i16);
    // The trim of the quietest amp that the first power-up accepts; above, the gain is an error.
    assert!(TAS5756M_TRIM_HALF_DB <= 12);
};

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

    /// Steps from `START` to a configured amplifier, muted by its registers and its line. The
    /// I2S clocks must already run: the TAS5756M ignores writes until its clocks have been
    /// valid for about 4 ms.
    pub fn power_up(self, vol: i16) -> Seq {
        let mut s = Seq::new();
        // Also run on an amplifier that has reset while playing: its registers are back to
        // unmuted, 0 dB, so the line falls before any write.
        s.push(Op::Set(Line::Mute, true));
        match self {
            Amp::Ma12070p => {
                s.push(Op::Write(
                    ma::I2S_CONFIG,
                    ma::I2S_CONFIG_PLAY | ma::AUDIO_PROC_MUTE,
                ));
                s.push(Op::Write(ma::I2S_FORMAT, ma::I2S_WITH_PROCESSOR));
                s.extend(&self.registers(vol, true));
            }
            Amp::Tas5756m => {
                s.push(Op::DelayMs(10));
                s.push(Op::Write(tas::PAGE, 0));
                s.extend(&self.registers(vol, true));
                s.push(Op::Write(tas::PLL_REF, tas::PLL_REF_BCK));
                s.push(Op::Write(tas::FORMAT, tas::FORMAT_I2S_32));
                s.push(Op::Write(tas::POWER, tas::POWER_RUN));
            }
        }
        s
    }

    /// Volume and mute as the host sets them. Muting goes through the amplifier's own
    /// ramped digital mute, never through the I2S data, so it does not click. The mute line
    /// does not ramp: it falls once the digital mute is down and rises before it is lifted.
    pub fn output(self, vol: i16, mute: bool) -> Seq {
        let mut s = Seq::new();
        let regs = self.registers(vol, mute);
        if self.silent(vol, mute) {
            s.extend(&regs);
            s.push(Op::DelayMs(MUTE_RAMP_MS));
            s.push(Op::Set(Line::Mute, true));
        } else {
            s.push(Op::Set(Line::Mute, false));
            s.extend(&regs);
        }
        s
    }

    fn silent(self, vol: i16, mute: bool) -> bool {
        mute || (self == Amp::Ma12070p && vol < ma::FLOOR)
    }

    /// Whether the mute pin of the Amp4 reaches this amplifier.
    pub const fn has_mute_pin(self) -> bool {
        matches!(self, Amp::Tas5756m)
    }

    /// The register part of `output`, for a caller that times the ramp and the line itself.
    pub fn registers(self, vol: i16, mute: bool) -> Seq {
        let mut s = Seq::new();
        let mute = self.silent(vol, mute);
        match self {
            Amp::Ma12070p => {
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
                    let att = volume::attenuation_half_db(vol) as i16 - TAS5756M_TRIM_HALF_DB;
                    (i16::from(tas::VOL_0DB) + att) as u8
                };
                s.push(Op::Write(tas::VOL_LEFT, v));
                s.push(Op::Write(tas::VOL_RIGHT, v));
            }
        }
        s
    }

    /// Register steps before `STOP`.
    pub fn power_down(self) -> Seq {
        self.output(volume::MIN, true)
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

    /// Register code of the TAS5756M at the full level of the host.
    const TAS_FULL: u8 = (0x30 - TAS5756M_TRIM_HALF_DB) as u8;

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

    /// The lines after each `DelayMs` of a sequence, with that delay.
    fn holds(ops: &[Op], mut lines: Lines) -> Vec<(Lines, u16)> {
        let mut v = Vec::new();
        for op in ops {
            match *op {
                Op::Set(line, on) => lines.set(line, on),
                Op::DelayMs(ms) => v.push((lines, ms)),
                Op::Write(..) => panic!("no register before the amplifier answers"),
            }
        }
        v
    }

    fn lines(booster: bool, enable: bool, mute: bool, clocks: bool) -> Lines {
        Lines {
            booster,
            enable,
            mute,
            clocks,
        }
    }

    #[test]
    fn start_follows_the_driver() {
        // Whatever the lines were, the sequence goes through the safe state.
        for before in [Lines::SAFE, lines(true, true, false, false)] {
            assert_eq!(
                holds(&START, before),
                [
                    (lines(false, false, true, true), 50),
                    (lines(true, false, true, true), 200),
                    (lines(true, true, true, true), 50),
                ]
            );
        }
        assert_eq!(Lines::SAFE, lines(false, false, true, false));
    }

    #[test]
    fn stop_follows_the_driver() {
        assert_eq!(
            holds(&STOP, lines(true, true, false, true)),
            [
                (lines(true, true, true, true), 30),
                (lines(true, false, true, false), 200),
                (Lines::SAFE, 200),
            ]
        );
        // A cut has already muted, disabled and stopped the clocks: only the rest remains.
        assert_eq!(
            STOP[STOP_AFTER_CUT - 2..STOP_AFTER_CUT],
            [Op::Set(Line::Enable, false), Op::Set(Line::Clocks, false)]
        );
        assert_eq!(
            holds(&STOP[STOP_AFTER_CUT..], lines(true, false, true, false)),
            [(lines(true, false, true, false), 200), (Lines::SAFE, 200)]
        );
    }

    #[test]
    fn the_line_moves_only_while_the_registers_mute() {
        let muted = Amp::Ma12070p.output(-10 * DB, true);
        assert_eq!(
            muted.as_slice(),
            [
                Op::Write(0x40, 0x18 + 10),
                Op::Write(0x41, 0),
                Op::Write(0x36, 0x81),
                Op::DelayMs(MUTE_RAMP_MS),
                Op::Set(Line::Mute, true),
            ]
        );
        let playing = Amp::Ma12070p.output(-10 * DB, false);
        assert_eq!(
            playing.as_slice(),
            [
                Op::Set(Line::Mute, false),
                Op::Write(0x40, 0x18 + 10),
                Op::Write(0x41, 0),
                Op::Write(0x36, 0x01),
            ]
        );
        // Below the volume floor the registers mute, so the line follows.
        let floor = Amp::Ma12070p.output(-64 * DB - 1, false);
        assert_eq!(floor.as_slice().last(), Some(&Op::Set(Line::Mute, true)));
    }

    #[test]
    fn the_tas5756m_line_follows_the_same_order() {
        let amp = Amp::Tas5756m;
        let mute = [
            Op::Write(0x3D, 0xFF),
            Op::Write(0x3E, 0xFF),
            Op::DelayMs(MUTE_RAMP_MS),
            Op::Set(Line::Mute, true),
        ];
        assert_eq!(amp.output(-10 * DB, true).as_slice(), mute);
        assert_eq!(amp.power_down().as_slice(), mute);
        assert_eq!(
            amp.output(-10 * DB, false).as_slice(),
            [
                Op::Set(Line::Mute, false),
                Op::Write(0x3D, TAS_FULL + 20),
                Op::Write(0x3E, TAS_FULL + 20),
            ]
        );
    }

    /// The voltages are those of "Voltage at full scale" in `docs/hardware/audio.md`.
    #[test]
    fn the_trim_brings_the_amp4_just_under_the_amp_pro() {
        let amp_pro = 19.8_f64;
        let trim = 10_f64.powf(f64::from(TAS5756M_TRIM_HALF_DB) / 40.0);
        let amp4 = TAS5756M_FULL_SCALE_V * trim;
        assert!(amp4 <= amp_pro);
        assert!(amp4 > amp_pro / 10_f64.powf(1.0 / 20.0));
    }

    #[test]
    fn only_the_amp4_has_the_mute_pin() {
        assert!(Amp::Tas5756m.has_mute_pin());
        assert!(!Amp::Ma12070p.has_mute_pin());
    }

    #[test]
    fn ma12070p_power_up_programs_a_muted_amplifier() {
        let s = Amp::Ma12070p.power_up(volume::DEFAULT);
        assert_eq!(s.as_slice()[0], Op::Set(Line::Mute, true));
        let sets = s.as_slice().iter().filter(|o| matches!(o, Op::Set(..)));
        assert_eq!(sets.count(), 1, "the mute line stays held");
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
            (0x3D, TAS_FULL + 160)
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
                (0x3D, TAS_FULL),
                (0x3E, TAS_FULL),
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
            [(0x3D, TAS_FULL), (0x3E, TAS_FULL)]
        );
        let w = writes(&Amp::Tas5756m.output(-20 * DB - DB / 2, false));
        assert_eq!(w, [(0x3D, TAS_FULL + 41), (0x3E, TAS_FULL + 41)]);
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
        assert_eq!(s.as_slice()[0], Op::Set(Line::Mute, true));
        assert!(matches!(s.as_slice()[1], Op::DelayMs(d) if d >= 4));
        let w = writes(&s);
        assert_eq!(w[0], (0x00, 0x00));
        assert_eq!(&w[1..3], [(0x3D, 0xFF), (0x3E, 0xFF)]);
        assert!(w.contains(&(0x28, 0x03)));
        assert!(w.contains(&(0x0D, 0x10)));
        assert_eq!(*w.last().unwrap(), (0x02, 0x00));
        let sets = s.as_slice().iter().filter(|o| matches!(o, Op::Set(..)));
        assert_eq!(sets.count(), 1, "the mute line stays held");
    }

    #[test]
    fn power_down_mutes_the_registers_then_the_line() {
        let s = Amp::Ma12070p.power_down();
        assert_eq!(writes(&s)[2], (0x36, 0x81));
        let mute = position(&s, Op::Set(Line::Mute, true));
        assert!(position(&s, Op::Write(0x36, 0x81)) < mute);
        assert!(!s.as_slice().contains(&Op::Set(Line::Enable, false)));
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
