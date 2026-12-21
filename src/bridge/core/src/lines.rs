//! GPIO-level test of the amplifier I2C lines: who pulls them, who stretches the clock.
//!
//! The I2C controller only reports "timeout" or "arbitration lost"; here the lines are driven
//! by hand, open drain only (pull low or release, never force high), and read back.

use core::fmt::{self, Write};

/// Half period of the bit-banged clock: 10 kHz.
pub const HALF_US: u32 = 50;
/// Time a line is held low before it is read back.
pub const PULL_SETTLE_US: u32 = 20;
/// A released line that has not come back high after this is reported as staying low.
pub const RISE_LIMIT_US: u32 = 2000;
/// Longest wait for SCL to rise after it was released.
pub const STRETCH_LIMIT_US: u32 = 5000;
pub const ACTIVITY_SAMPLES: u16 = 100;
pub const ACTIVITY_STEP_US: u32 = 50;
pub const PROBE_ADDRS: [u8; 4] = [0x20, 0x21, 0x22, 0x23];
const RECOVERY_PULSES: u8 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Sda,
    Scl,
}

/// Open-drain access to the two lines; the pull-ups are external.
pub trait Pins {
    fn drive_low(&mut self, line: Line);
    fn release(&mut self, line: Line);
    fn is_high(&mut self, line: Line) -> bool;
    fn now_us(&mut self) -> u32;
    fn delay_us(&mut self, us: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rise {
    Us(u32),
    StaysLow,
}

/// One line pulled low with the other released, then let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pull {
    /// Still high after `PULL_SETTLE_US` of being pulled low: something else drives it.
    pub reads_high_when_pulled: bool,
    pub rise: Rise,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Activity {
    pub scl_low: u16,
    pub sda_low: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Start,
    /// Address byte bit, 0 is the most significant (sent first).
    Bit(u8),
    AckClock,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub phase: Phase,
    pub line: Line,
    pub expected: bool,
    pub read: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    pub addr: u8,
    /// `None` when the transfer was abandoned before the ACK clock.
    pub ack: Option<bool>,
    pub mismatch: Option<Mismatch>,
    pub stretch_max_us: u32,
    /// SCL did not rise within `STRETCH_LIMIT_US` after this phase released it.
    pub scl_held_low: Option<Phase>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The line reads high while pulled low: the board drives it.
    DrivenHigh(Line),
    /// The line stays low, or SCL never rises, or SDA is dragged low: the board holds it.
    HeldLow(Line),
    ForeignActivity,
    Acks,
    NobodyAcks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineTest {
    pub scl: Pull,
    pub sda: Pull,
    pub activity: Activity,
    pub probes: [Probe; PROBE_ADDRS.len()],
}

fn elapsed(pins: &mut impl Pins, since: u32) -> u32 {
    pins.now_us().wrapping_sub(since)
}

pub fn pull(pins: &mut impl Pins, line: Line) -> Pull {
    pins.release(Line::Sda);
    pins.release(Line::Scl);
    pins.delay_us(PULL_SETTLE_US);
    pins.drive_low(line);
    pins.delay_us(PULL_SETTLE_US);
    let reads_high_when_pulled = pins.is_high(line);
    pins.release(line);
    let start = pins.now_us();
    let rise = loop {
        let t = elapsed(pins, start);
        if pins.is_high(line) {
            break Rise::Us(t);
        }
        if t >= RISE_LIMIT_US {
            break Rise::StaysLow;
        }
        pins.delay_us(1);
    };
    Pull {
        reads_high_when_pulled,
        rise,
    }
}

pub fn activity(pins: &mut impl Pins) -> Activity {
    pins.release(Line::Sda);
    pins.release(Line::Scl);
    let mut a = Activity {
        scl_low: 0,
        sda_low: 0,
    };
    for _ in 0..ACTIVITY_SAMPLES {
        a.scl_low += u16::from(!pins.is_high(Line::Scl));
        a.sda_low += u16::from(!pins.is_high(Line::Sda));
        pins.delay_us(ACTIVITY_STEP_US);
    }
    a
}

struct Run<'a, P: Pins> {
    pins: &'a mut P,
    probe: Probe,
}

impl<P: Pins> Run<'_, P> {
    fn half(&mut self) {
        self.pins.delay_us(HALF_US);
    }

    fn expect(&mut self, phase: Phase, line: Line, expected: bool) {
        let read = self.pins.is_high(line);
        if read != expected && self.probe.mismatch.is_none() {
            self.probe.mismatch = Some(Mismatch {
                phase,
                line,
                expected,
                read,
            });
        }
    }

    fn sda(&mut self, high: bool) {
        if high {
            self.pins.release(Line::Sda);
        } else {
            self.pins.drive_low(Line::Sda);
        }
    }

    /// Releases SCL and waits for it to rise; false if something holds it low.
    fn release_scl(&mut self, phase: Phase) -> bool {
        self.pins.release(Line::Scl);
        let start = self.pins.now_us();
        loop {
            let t = elapsed(self.pins, start);
            if self.pins.is_high(Line::Scl) {
                self.probe.stretch_max_us = self.probe.stretch_max_us.max(t);
                return true;
            }
            if t >= STRETCH_LIMIT_US {
                self.probe.scl_held_low = Some(phase);
                return false;
            }
            self.pins.delay_us(1);
        }
    }

    fn clock(&mut self, phase: Phase) -> bool {
        self.half();
        if !self.release_scl(phase) {
            return false;
        }
        self.half();
        true
    }

    fn sequence(&mut self, addr: u8) -> bool {
        self.pins.release(Line::Sda);
        self.half();
        if !self.release_scl(Phase::Idle) {
            return false;
        }
        self.half();
        self.expect(Phase::Idle, Line::Sda, true);

        self.pins.drive_low(Line::Sda);
        self.half();
        self.expect(Phase::Start, Line::Sda, false);
        self.pins.drive_low(Line::Scl);
        self.half();
        self.expect(Phase::Start, Line::Scl, false);

        let byte = addr << 1;
        for i in 0..8 {
            let bit = byte >> (7 - i) & 1 == 1;
            let phase = Phase::Bit(i);
            self.sda(bit);
            if !self.clock(phase) {
                return false;
            }
            self.expect(phase, Line::Sda, bit);
            self.pins.drive_low(Line::Scl);
            self.half();
            self.expect(phase, Line::Scl, false);
        }

        self.pins.release(Line::Sda);
        if !self.clock(Phase::AckClock) {
            return false;
        }
        self.probe.ack = Some(!self.pins.is_high(Line::Sda));
        self.pins.drive_low(Line::Scl);
        self.half();
        self.expect(Phase::AckClock, Line::Scl, false);

        self.pins.drive_low(Line::Sda);
        self.half();
        if !self.release_scl(Phase::Stop) {
            return false;
        }
        self.half();
        self.pins.release(Line::Sda);
        self.half();
        self.expect(Phase::Stop, Line::Sda, true);
        true
    }

    /// Clock pulses free a target that holds SDA mid-byte, then a STOP.
    fn recover(&mut self) {
        self.pins.release(Line::Sda);
        for _ in 0..RECOVERY_PULSES {
            self.pins.drive_low(Line::Scl);
            self.half();
            self.pins.release(Line::Scl);
            self.half();
        }
        self.pins.drive_low(Line::Sda);
        self.half();
        self.pins.release(Line::Scl);
        self.half();
        self.pins.release(Line::Sda);
        self.half();
    }
}

/// START, address + W, ACK clock, STOP at 10 kHz, comparing every level read with the one sent.
pub fn probe(pins: &mut impl Pins, addr: u8) -> Probe {
    let mut run = Run {
        pins,
        probe: Probe {
            addr,
            ack: None,
            mismatch: None,
            stretch_max_us: 0,
            scl_held_low: None,
        },
    };
    if !run.sequence(addr) {
        run.recover();
    }
    run.probe
}

pub fn run(pins: &mut impl Pins) -> LineTest {
    let scl = pull(pins, Line::Scl);
    let sda = pull(pins, Line::Sda);
    let activity = activity(pins);
    let mut probes = [probe(pins, PROBE_ADDRS[0]); PROBE_ADDRS.len()];
    for (p, addr) in probes.iter_mut().zip(PROBE_ADDRS).skip(1) {
        *p = probe(pins, addr);
    }
    LineTest {
        scl,
        sda,
        activity,
        probes,
    }
}

impl LineTest {
    fn pull(&self, line: Line) -> &Pull {
        match line {
            Line::Scl => &self.scl,
            Line::Sda => &self.sda,
        }
    }

    pub fn verdict(&self) -> Verdict {
        let mismatches = || self.probes.iter().filter_map(|p| p.mismatch);
        for line in [Line::Scl, Line::Sda] {
            let driven_in_probe = mismatches().any(|m| m.line == line && !m.expected && m.read);
            if self.pull(line).reads_high_when_pulled || driven_in_probe {
                return Verdict::DrivenHigh(line);
            }
        }
        for line in [Line::Scl, Line::Sda] {
            let held_in_probe = match line {
                Line::Scl => self.probes.iter().any(|p| p.scl_held_low.is_some()),
                Line::Sda => mismatches().any(|m| m.line == Line::Sda && m.expected && !m.read),
            };
            if self.pull(line).rise == Rise::StaysLow || held_in_probe {
                return Verdict::HeldLow(line);
            }
        }
        if self.activity.scl_low > 0 || self.activity.sda_low > 0 {
            return Verdict::ForeignActivity;
        }
        if self.probes.iter().any(|p| p.ack == Some(true)) {
            Verdict::Acks
        } else {
            Verdict::NobodyAcks
        }
    }

    pub fn write(&self, out: &mut impl Write) -> fmt::Result {
        for (line, p) in [(Line::Scl, &self.scl), (Line::Sda, &self.sda)] {
            write!(out, "pull {} low {PULL_SETTLE_US} us: reads ", name(line))?;
            if p.reads_high_when_pulled {
                write!(out, "high (driven by the board)")?;
            } else {
                write!(out, "low")?;
            }
            match p.rise {
                Rise::Us(t) => writeln!(out, "; released, high after {t} us")?,
                Rise::StaysLow => writeln!(out, "; released, still low after {RISE_LIMIT_US} us")?,
            }
        }
        writeln!(
            out,
            "foreign activity, {} ms, lines released: SDA low {}/{ACTIVITY_SAMPLES}, SCL low {}/{ACTIVITY_SAMPLES}",
            u32::from(ACTIVITY_SAMPLES) * ACTIVITY_STEP_US / 1000,
            self.activity.sda_low,
            self.activity.scl_low
        )?;
        for p in &self.probes {
            write!(out, "probe {:#04x}, 10 kHz open drain: ", p.addr)?;
            match (p.ack, p.scl_held_low) {
                (_, Some(phase)) => {
                    write!(out, "SCL held low at ")?;
                    phase_name(phase, out)?;
                    write!(out, " (over {STRETCH_LIMIT_US} us)")?;
                }
                (Some(true), None) => write!(out, "ack")?,
                (Some(false), None) => write!(out, "nack")?,
                (None, None) => write!(out, "abandoned")?,
            }
            if let Some(m) = p.mismatch {
                write!(out, "; first mismatch at ")?;
                phase_name(m.phase, out)?;
                write!(
                    out,
                    ", {} expected {}, read {}",
                    name(m.line),
                    u8::from(m.expected),
                    u8::from(m.read)
                )?;
            }
            writeln!(out, "; clock stretch max {} us", p.stretch_max_us)?;
        }
        write!(out, "verdict: ")?;
        match self.verdict() {
            Verdict::DrivenHigh(l) => writeln!(
                out,
                "the board drives {} high, stronger than the RP2040 pulls it low",
                name(l)
            ),
            Verdict::HeldLow(Line::Scl) => writeln!(
                out,
                "the board holds SCL low (endless clock stretch or a short); the lines do pull low"
            ),
            Verdict::HeldLow(Line::Sda) => writeln!(out, "the board holds SDA low"),
            Verdict::ForeignActivity => {
                writeln!(out, "something else toggles the bus while it is released")
            }
            Verdict::Acks => writeln!(out, "the lines behave and an address acknowledges"),
            Verdict::NobodyAcks => writeln!(
                out,
                "the lines behave, nobody acknowledges 0x20-0x23 (power, address, I2C off)"
            ),
        }
    }
}

fn name(line: Line) -> &'static str {
    match line {
        Line::Sda => "SDA",
        Line::Scl => "SCL",
    }
}

fn phase_name(phase: Phase, out: &mut impl Write) -> fmt::Result {
    match phase {
        Phase::Idle => write!(out, "idle"),
        Phase::Start => write!(out, "start"),
        Phase::Bit(i) => write!(out, "bit {i}"),
        Phase::AckClock => write!(out, "ack clock"),
        Phase::Stop => write!(out, "stop"),
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Mode {
        /// A target that ACKs this 7-bit address, or nobody.
        Target(Option<u8>),
        SclHeldHigh,
        SclHeldLow,
        SdaIgnoresMaster,
    }

    /// Wired-AND bus with pull-ups and one target; time only moves through `delay_us`.
    pub struct Fake {
        pub mode: Mode,
        pub t: u32,
        scl_low: bool,
        sda_low: bool,
        ack_low: bool,
        active: bool,
        bits: u8,
        byte: u8,
        pub probed: std::vec::Vec<u8>,
    }

    impl Fake {
        pub fn new(mode: Mode) -> Self {
            Fake {
                mode,
                t: 0,
                scl_low: false,
                sda_low: false,
                ack_low: false,
                active: false,
                bits: 0,
                byte: 0,
                probed: std::vec::Vec::new(),
            }
        }

        fn scl(&self) -> bool {
            match self.mode {
                Mode::SclHeldHigh => true,
                Mode::SclHeldLow => false,
                _ => !self.scl_low,
            }
        }

        fn sda(&self) -> bool {
            match self.mode {
                Mode::SdaIgnoresMaster => true,
                _ => !self.sda_low && !self.ack_low,
            }
        }

        fn change(&mut self, f: impl FnOnce(&mut Self)) {
            let (s0, d0) = (self.scl(), self.sda());
            f(self);
            let (s1, d1) = (self.scl(), self.sda());
            if s0 && s1 && d0 && !d1 && !self.ack_low {
                self.active = true;
                self.bits = 0;
                self.byte = 0;
            } else if s0 && s1 && !d0 && d1 {
                self.active = false;
            } else if !s0 && s1 && self.active {
                if self.bits < 8 {
                    self.byte = self.byte << 1 | u8::from(d1);
                }
                self.bits += 1;
            } else if s0 && !s1 && self.active {
                if self.bits == 8 {
                    if let Mode::Target(Some(a)) = self.mode {
                        self.ack_low = self.byte == a << 1;
                    }
                    self.probed.push(self.byte >> 1);
                } else if self.bits == 9 {
                    self.ack_low = false;
                }
            }
        }
    }

    impl Pins for Fake {
        fn drive_low(&mut self, line: Line) {
            self.change(|f| match line {
                Line::Scl => f.scl_low = true,
                Line::Sda => f.sda_low = true,
            });
        }

        fn release(&mut self, line: Line) {
            self.change(|f| match line {
                Line::Scl => f.scl_low = false,
                Line::Sda => f.sda_low = false,
            });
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
}

#[cfg(test)]
mod tests {
    use super::fake::{Fake, Mode};
    use super::*;

    fn text(t: &LineTest) -> std::string::String {
        let mut s = std::string::String::new();
        t.write(&mut s).unwrap();
        s
    }

    #[test]
    fn healthy_bus_acks_the_target_address() {
        let mut bus = Fake::new(Mode::Target(Some(0x21)));
        let t = run(&mut bus);
        assert_eq!(
            t.probes.map(|p| p.ack),
            [Some(false), Some(true), Some(false), Some(false)]
        );
        assert!(
            t.probes
                .iter()
                .all(|p| p.mismatch.is_none() && p.scl_held_low.is_none())
        );
        assert!(!t.scl.reads_high_when_pulled);
        assert_eq!(
            t.activity,
            Activity {
                scl_low: 0,
                sda_low: 0
            }
        );
        assert_eq!(t.verdict(), Verdict::Acks);
        assert_eq!(bus.probed, [0x20, 0x21, 0x22, 0x23]);
        let s = text(&t);
        assert!(s.contains("probe 0x21, 10 kHz open drain: ack; clock stretch max 0 us\n"));
        assert!(s.contains("verdict: the lines behave and an address acknowledges\n"));
    }

    #[test]
    fn bus_without_target_nacks_and_returns_idle() {
        let mut bus = Fake::new(Mode::Target(None));
        let t = run(&mut bus);
        assert!(
            t.probes
                .iter()
                .all(|p| p.ack == Some(false) && p.mismatch.is_none())
        );
        assert_eq!(t.verdict(), Verdict::NobodyAcks);
        assert!(bus.is_high(Line::Sda) && bus.is_high(Line::Scl));
        assert!(text(&t).contains("probe 0x20, 10 kHz open drain: nack; clock stretch max 0 us\n"));
    }

    #[test]
    fn scl_held_high_is_reported_as_driven() {
        let mut bus = Fake::new(Mode::SclHeldHigh);
        let t = run(&mut bus);
        assert!(t.scl.reads_high_when_pulled);
        assert_eq!(t.verdict(), Verdict::DrivenHigh(Line::Scl));
        let m = t.probes[0].mismatch.unwrap();
        assert_eq!(
            (m.phase, m.line, m.expected, m.read),
            (Phase::Start, Line::Scl, false, true)
        );
        let s = text(&t);
        assert!(s.contains(
            "pull SCL low 20 us: reads high (driven by the board); released, high after 0 us\n"
        ));
        assert!(s.contains("first mismatch at start, SCL expected 0, read 1;"));
        assert!(s.contains("verdict: the board drives SCL high"));
    }

    #[test]
    fn scl_held_low_names_the_bit_and_frees_the_bus() {
        let mut bus = Fake::new(Mode::SclHeldLow);
        let t = run(&mut bus);
        assert_eq!(t.scl.rise, Rise::StaysLow);
        assert!(!t.scl.reads_high_when_pulled);
        for p in &t.probes {
            assert_eq!(p.scl_held_low, Some(Phase::Idle));
            assert_eq!(p.ack, None);
        }
        assert_eq!(t.verdict(), Verdict::HeldLow(Line::Scl));
        let s = text(&t);
        assert!(s.contains("probe 0x20, 10 kHz open drain: SCL held low at idle (over 5000 us); clock stretch max 0 us\n"));
        assert!(s.contains("pull SCL low 20 us: reads low; released, still low after 2000 us\n"));
        assert!(s.contains("verdict: the board holds SCL low"));
    }

    #[test]
    fn scl_stretched_mid_transfer_gives_the_bit_index() {
        struct Stretch {
            inner: Fake,
            rising: u8,
        }
        impl Pins for Stretch {
            fn drive_low(&mut self, l: Line) {
                self.inner.drive_low(l)
            }
            fn release(&mut self, l: Line) {
                if l == Line::Scl {
                    self.rising += 1;
                }
                self.inner.release(l)
            }
            fn is_high(&mut self, l: Line) -> bool {
                // From the 7th release on, the target never lets go.
                if l == Line::Scl && self.rising >= 7 {
                    return false;
                }
                self.inner.is_high(l)
            }
            fn now_us(&mut self) -> u32 {
                self.inner.now_us()
            }
            fn delay_us(&mut self, us: u32) {
                self.inner.delay_us(us)
            }
        }
        let mut bus = Stretch {
            inner: Fake::new(Mode::Target(None)),
            rising: 0,
        };
        let p = probe(&mut bus, 0x20);
        // Release 1 is the idle check, release n+2 clocks bit n: the 7th is bit 5.
        assert_eq!(p.scl_held_low, Some(Phase::Bit(5)));
    }

    #[test]
    fn stretch_is_measured() {
        struct Slow {
            inner: Fake,
            released_at: u32,
        }
        impl Pins for Slow {
            fn drive_low(&mut self, l: Line) {
                self.inner.drive_low(l)
            }
            fn release(&mut self, l: Line) {
                if l == Line::Scl {
                    self.released_at = self.inner.t;
                }
                self.inner.release(l)
            }
            fn is_high(&mut self, l: Line) -> bool {
                self.inner.is_high(l) && (l != Line::Scl || self.inner.t >= self.released_at + 300)
            }
            fn now_us(&mut self) -> u32 {
                self.inner.now_us()
            }
            fn delay_us(&mut self, us: u32) {
                self.inner.delay_us(us)
            }
        }
        let mut bus = Slow {
            inner: Fake::new(Mode::Target(Some(0x20))),
            released_at: 0,
        };
        let p = probe(&mut bus, 0x20);
        assert_eq!(p.ack, Some(true));
        assert!(
            (300..=302).contains(&p.stretch_max_us),
            "{}",
            p.stretch_max_us
        );
        assert!(p.mismatch.is_none());
    }

    #[test]
    fn sda_that_does_not_follow_names_the_first_bit() {
        let mut bus = Fake::new(Mode::SdaIgnoresMaster);
        let t = run(&mut bus);
        let m = t.probes[0].mismatch.unwrap();
        assert_eq!(
            (m.phase, m.line, m.expected, m.read),
            (Phase::Start, Line::Sda, false, true)
        );
        assert!(t.sda.reads_high_when_pulled);
        assert_eq!(t.verdict(), Verdict::DrivenHigh(Line::Sda));
        assert!(text(&t).contains("first mismatch at start, SDA expected 0, read 1;"));
    }

    #[test]
    fn address_bits_are_compared_one_by_one() {
        // SDA reads high from the third bit on: 0x20 << 1 sends 0, 1, 0, so bit 2 is the first lie.
        struct Glitch(Fake, u8);
        impl Pins for Glitch {
            fn drive_low(&mut self, l: Line) {
                self.0.drive_low(l)
            }
            fn release(&mut self, l: Line) {
                if l == Line::Scl {
                    self.1 += 1;
                }
                self.0.release(l)
            }
            fn is_high(&mut self, l: Line) -> bool {
                (l == Line::Sda && self.1 >= 4) || self.0.is_high(l)
            }
            fn now_us(&mut self) -> u32 {
                self.0.now_us()
            }
            fn delay_us(&mut self, us: u32) {
                self.0.delay_us(us)
            }
        }
        let mut bus = Glitch(Fake::new(Mode::Target(None)), 0);
        let m = probe(&mut bus, 0x20).mismatch.unwrap();
        assert_eq!(
            (m.phase, m.line, m.expected, m.read),
            (Phase::Bit(2), Line::Sda, false, true)
        );
    }

    #[test]
    fn foreign_activity_is_counted() {
        struct Noisy(Fake, u32);
        impl Pins for Noisy {
            fn drive_low(&mut self, l: Line) {
                self.0.drive_low(l)
            }
            fn release(&mut self, l: Line) {
                self.0.release(l)
            }
            fn is_high(&mut self, l: Line) -> bool {
                self.1 += 1;
                !(l == Line::Sda && self.1.is_multiple_of(10)) && self.0.is_high(l)
            }
            fn now_us(&mut self) -> u32 {
                self.0.now_us()
            }
            fn delay_us(&mut self, us: u32) {
                self.0.delay_us(us)
            }
        }
        let mut bus = Noisy(Fake::new(Mode::Target(None)), 0);
        let a = activity(&mut bus);
        assert_eq!((a.scl_low, a.sda_low), (0, 20));
    }

    #[test]
    fn worst_report_fits_the_firmware_buffer() {
        let mut bus = Fake::new(Mode::SclHeldLow);
        let t = run(&mut bus);
        let mut b = crate::scan::Buf::<{ crate::scan::TEXT_BYTES }>::new();
        t.write(&mut b).unwrap();
        assert!(!b.truncated());
        assert!(b.as_bytes().len() < 900, "{}", b.as_bytes().len());
    }
}
