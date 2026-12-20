//! I2S phase of the bench scan tool: amplifier registers after the clocks start, as the
//! bridge's own check would judge them.

use core::fmt::{self, Write};

use crate::amp::Regs;
use crate::control::{self, Outcome};
use crate::scan::Issue;

/// Read-back times after the power-up writes, in milliseconds.
pub const READ_AFTER_MS: [u16; 3] = [10, 100, 500];
/// Delay from the clock start to the first read of the error register.
pub const SETTLE_MS: u16 = 50;
/// Capacity of the text of one phase.
pub const TEXT_BYTES: usize = 2048;

/// MA12070P live error bits, datasheet V1.1 table 8-14.
const ERROR_BITS: [&str; 8] = [
    "flying capacitor over-voltage",
    "over-current",
    "PLL error",
    "PVDD under-voltage",
    "over-temperature warning",
    "over-temperature error",
    "pin-to-pin low impedance",
    "DC protection",
];

pub fn decode_errors(v: u8, out: &mut impl Write) -> fmt::Result {
    if v == 0 {
        return write!(out, "no error");
    }
    let mut first = true;
    for (bit, name) in ERROR_BITS.iter().enumerate() {
        if v >> bit & 1 == 1 {
            write!(out, "{}bit {bit} {name}", if first { "" } else { ", " })?;
            first = false;
        }
    }
    Ok(())
}

fn issue(i: Issue) -> &'static str {
    match i {
        Issue::NoAck => "no ack",
        Issue::ArbitrationLoss => "arbitration lost",
        Issue::Timeout => "timeout",
        Issue::Other => "other error",
    }
}

fn errors(r: Result<u8, Issue>, out: &mut impl Write) -> fmt::Result {
    match r {
        Ok(v) => {
            write!(out, "{v:#04x} (")?;
            decode_errors(v, out)?;
            write!(out, ")")
        }
        Err(i) => write!(out, "{}", issue(i)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub reg: u8,
    pub want: u8,
    pub got: Result<u8, Issue>,
}

impl Reading {
    pub fn mismatch(&self) -> bool {
        matches!(self.got, Ok(v) if v != self.want)
    }
}

/// One read-back of the error register and the written registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub after_ms: u16,
    pub errors: Result<u8, Issue>,
    regs: [Option<Reading>; Regs::CAPACITY],
}

impl Snapshot {
    /// `got` holds the values read for `want`, in order.
    pub fn new(
        after_ms: u16,
        errors: Result<u8, Issue>,
        want: &[(u8, u8)],
        got: &[Result<u8, Issue>],
    ) -> Self {
        let mut regs = [None; Regs::CAPACITY];
        for (slot, (&(reg, want), &got)) in regs.iter_mut().zip(want.iter().zip(got)) {
            *slot = Some(Reading { reg, want, got });
        }
        Snapshot {
            after_ms,
            errors,
            regs,
        }
    }

    fn readings(&self) -> impl Iterator<Item = &Reading> {
        self.regs.iter().flatten()
    }

    /// What the bridge's check would conclude from these values.
    pub fn outcome(&self) -> Outcome {
        let Ok(error) = self.errors else {
            return Outcome::Failed;
        };
        if self.readings().any(|r| r.got.is_err()) {
            return Outcome::Failed;
        }
        control::judge(Some(error), self.readings().any(Reading::mismatch))
    }
}

fn outcome(o: Outcome) -> &'static str {
    match o {
        Outcome::Done => "Done, the bridge would run",
        Outcome::Failed => "Failed, an I2C read failed",
        Outcome::Reset => "Reset, registers differ from the writes",
        Outcome::Fault => "Fault, the error register is not zero",
        Outcome::Settling => "Settling, a fault if still set past the settle window",
        Outcome::NotApplied => "NotApplied",
    }
}

/// Clocks started, error register read, power-up writes applied, registers read back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Phase {
    pub rate: u32,
    pub settled: Result<u8, Issue>,
    /// First write that failed; the sequence ends there.
    pub write_failed: Option<(u8, Issue)>,
    pub snapshots: [Snapshot; READ_AFTER_MS.len()],
}

impl Phase {
    pub fn write(&self, out: &mut impl Write) -> fmt::Result {
        writeln!(out, "I2S {} Hz, 64 BCLK per frame, data 0", self.rate)?;
        write!(out, "  {SETTLE_MS} ms after the clocks start: [0x7c]=")?;
        errors(self.settled, out)?;
        writeln!(out)?;
        if let Some((reg, i)) = self.write_failed {
            writeln!(out, "  power-up write [{reg:#04x}] failed: {}", issue(i))?;
        }
        for s in &self.snapshots {
            write!(
                out,
                "  {} ms after the power-up writes: [0x7c]=",
                s.after_ms
            )?;
            errors(s.errors, out)?;
            writeln!(out)?;
            for r in s.readings() {
                write!(out, "    [{:#04x}] wrote {:#04x}, read ", r.reg, r.want)?;
                match r.got {
                    Ok(v) => write!(out, "{v:#04x}")?,
                    Err(i) => write!(out, "{}", issue(i))?,
                }
                writeln!(out, "{}", if r.mismatch() { " mismatch" } else { "" })?;
            }
            writeln!(out, "    judge: {}", outcome(s.outcome()))?;
        }
        Ok(())
    }
}

/// Stands in for the whole phase when no amplifier answered.
pub fn skipped(out: &mut impl Write) -> fmt::Result {
    writeln!(
        out,
        "I2S phase skipped: no MA12070P answered at 0x20 to 0x23"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::amp::Amp;
    use crate::scan::Buf;
    use crate::volume;

    fn text(f: impl FnOnce(&mut Buf<TEXT_BYTES>) -> fmt::Result) -> String {
        let mut b = Buf::<TEXT_BYTES>::new();
        f(&mut b).unwrap();
        assert!(!b.truncated());
        String::from_utf8(b.as_bytes().to_vec()).unwrap()
    }

    fn decoded(v: u8) -> String {
        text(|b| decode_errors(v, b))
    }

    fn expected() -> Regs {
        Amp::Ma12070p.expected(volume::DEFAULT, true)
    }

    fn snapshot(error: Result<u8, Issue>, got: &[Result<u8, Issue>]) -> Snapshot {
        Snapshot::new(10, error, expected().as_slice(), got)
    }

    fn matching() -> Vec<Result<u8, Issue>> {
        expected().as_slice().iter().map(|r| Ok(r.1)).collect()
    }

    #[test]
    fn every_error_bit_has_its_name() {
        assert_eq!(decoded(0), "no error");
        assert_eq!(decoded(0x01), "bit 0 flying capacitor over-voltage");
        assert_eq!(decoded(0x02), "bit 1 over-current");
        assert_eq!(decoded(0x04), "bit 2 PLL error");
        assert_eq!(decoded(0x08), "bit 3 PVDD under-voltage");
        assert_eq!(decoded(0x10), "bit 4 over-temperature warning");
        assert_eq!(decoded(0x20), "bit 5 over-temperature error");
        assert_eq!(decoded(0x40), "bit 6 pin-to-pin low impedance");
        assert_eq!(decoded(0x80), "bit 7 DC protection");
        assert_eq!(decoded(0x84), "bit 2 PLL error, bit 7 DC protection");
    }

    #[test]
    fn outcome_follows_the_bridge_judge() {
        assert_eq!(snapshot(Ok(0), &matching()).outcome(), Outcome::Done);
        assert_eq!(snapshot(Ok(0x04), &matching()).outcome(), Outcome::Settling);
        assert_eq!(snapshot(Ok(0x02), &matching()).outcome(), Outcome::Fault);
        let mut got = matching();
        got[0] = Ok(0xff);
        assert_eq!(snapshot(Ok(0), &got).outcome(), Outcome::Reset);
        assert_eq!(snapshot(Ok(0x04), &got).outcome(), Outcome::Reset);
        assert_eq!(snapshot(Ok(0x08), &got).outcome(), Outcome::Fault);
        got[1] = Err(Issue::Timeout);
        assert_eq!(snapshot(Ok(0), &got).outcome(), Outcome::Failed);
        assert_eq!(
            snapshot(Err(Issue::NoAck), &matching()).outcome(),
            Outcome::Failed
        );
    }

    #[test]
    fn only_a_differing_value_is_a_mismatch() {
        let r = |got| Reading {
            reg: 0x36,
            want: 0x81,
            got,
        };
        assert!(!r(Ok(0x81)).mismatch());
        assert!(r(Ok(0x01)).mismatch());
        assert!(!r(Err(Issue::NoAck)).mismatch());
    }

    #[test]
    fn phase_text_shows_wanted_read_and_verdict() {
        let mut got = matching();
        got[0] = Ok(0x01);
        let phase = Phase {
            rate: 48_000,
            settled: Ok(0x04),
            write_failed: None,
            snapshots: [
                snapshot(Ok(0x04), &got),
                snapshot(Ok(0x04), &matching()),
                snapshot(Ok(0), &matching()),
            ],
        };
        let t = text(|b| phase.write(b));
        assert!(t.starts_with("I2S 48000 Hz, 64 BCLK per frame, data 0\n"));
        assert!(t.contains("  50 ms after the clocks start: [0x7c]=0x04 (bit 2 PLL error)\n"));
        assert!(t.contains("  10 ms after the power-up writes: [0x7c]=0x04 (bit 2 PLL error)\n"));
        assert!(t.contains("    [0x36] wrote 0x81, read 0x01 mismatch\n"));
        assert!(t.contains("    [0x35] wrote 0x08, read 0x08\n"));
        assert!(t.contains("    judge: Reset, registers differ from the writes\n"));
        assert!(t.contains("    judge: Settling, a fault if still set past the settle window\n"));
        assert!(t.contains("    judge: Done, the bridge would run\n"));
    }

    #[test]
    fn failed_write_and_read_are_named() {
        let phase = Phase {
            rate: 44_100,
            settled: Err(Issue::Timeout),
            write_failed: Some((0x36, Issue::NoAck)),
            snapshots: [snapshot(Err(Issue::NoAck), &[Err(Issue::NoAck)]); 3],
        };
        let t = text(|b| phase.write(b));
        assert!(t.contains("[0x7c]=timeout\n"));
        assert!(t.contains("power-up write [0x36] failed: no ack\n"));
        assert!(t.contains("judge: Failed, an I2C read failed\n"));
        assert!(t.contains("read no ack\n"));
    }

    #[test]
    fn worst_case_fits_the_buffer() {
        let phase = Phase {
            rate: 44_100,
            settled: Ok(0xff),
            write_failed: Some((0x36, Issue::ArbitrationLoss)),
            snapshots: [snapshot(Ok(0xff), &[Ok(0xff); Regs::CAPACITY]); 3],
        };
        text(|b| phase.write(b));
        let mut got = matching();
        got.iter_mut().for_each(|g| *g = Ok(0xfe));
        let phase = Phase {
            snapshots: [snapshot(Ok(0xff), &got); 3],
            ..phase
        };
        text(|b| phase.write(b));
    }

    #[test]
    fn skip_line_says_why() {
        assert!(text(skipped).contains("skipped"));
    }
}
