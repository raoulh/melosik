//! Watch phase of the I2C bench scan tool: the amplifier error register polled through the
//! bridge's transfer path while the I2S clocks start, change rate and stop. A non-zero value
//! is read again at once, the way the bridge confirms it, to tell a corrupted read from an
//! error the amplifier holds.

use core::fmt::{self, Write};

use crate::bus::{Failure, Trace};
use crate::scan::{Issue, issue, level};

pub const POLL_MS: u32 = 5;
pub const FIRST_RATE: u32 = 48_000;
pub const SECOND_RATE: u32 = 44_100;
/// Failures listed in full per window; the rest are only counted.
pub const LISTED: usize = 4;
/// Distinct values printed per window before "+N more".
pub const SHOWN_VALUES: u32 = 16;
/// Capacity of the watch report: every window at its worst.
pub const TEXT_BYTES: usize = 6144;
/// Pad drive of the I2S pins outside the window that lowers it: embassy's reset value.
pub const DRIVE_MA: u8 = 4;
pub const LOW_DRIVE_MA: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub label: &'static str,
    /// I2S rate during the window; `None` with the clocks stopped.
    pub rate: Option<u32>,
    pub ms: u32,
    /// Drive strength of the I2S pins, in mA, while the clocks run.
    pub drive_ma: u8,
}

pub const WINDOWS: [Window; 5] = [
    Window {
        label: "clocks off",
        rate: None,
        ms: 1000,
        drive_ma: DRIVE_MA,
    },
    Window {
        label: "clocks on at 48 kHz",
        rate: Some(FIRST_RATE),
        ms: 2000,
        drive_ma: DRIVE_MA,
    },
    Window {
        label: "switched to 44.1 kHz",
        rate: Some(SECOND_RATE),
        ms: 2000,
        drive_ma: DRIVE_MA,
    },
    Window {
        label: "clocks off",
        rate: None,
        ms: 1000,
        drive_ma: DRIVE_MA,
    },
    Window {
        label: "clocks on at 48 kHz, I2S pins at 2 mA",
        rate: Some(FIRST_RATE),
        ms: 2000,
        drive_ma: LOW_DRIVE_MA,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    /// From the window start.
    pub at_ms: u32,
    pub failure: Failure,
}

/// A non-zero read and the one that followed it at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reread {
    /// From the window start.
    pub at_ms: u32,
    pub first: u8,
    pub second: Result<u8, Issue>,
    /// Between the starts of the two transfers.
    pub gap_us: u32,
}

/// One window: reads are transfers, tries are the attempts within them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    pub reads: u16,
    pub failed_reads: u16,
    pub ok: u16,
    pub nack: u16,
    pub timeout: u16,
    /// Arbitration loss and any other bus error.
    pub other: u16,
    pub recoveries: u16,
    /// First reads by value, saturating.
    counts: [u16; 256],
    /// Non-zero first reads, and what the read after each one gave.
    pub nonzero: u16,
    pub same: u16,
    pub different: u16,
    pub cleared: u16,
    pub reread_failed: u16,
    rereads: [Option<Reread>; LISTED],
    /// First read of 0x00, from the window start.
    pub first_clear_ms: Option<u32>,
    listed: [Option<Listed>; LISTED],
    /// Failures by released levels after them, indexed `sda * 2 + scl`.
    levels: [u16; 4],
}

impl Default for Stats {
    fn default() -> Stats {
        Stats {
            reads: 0,
            failed_reads: 0,
            ok: 0,
            nack: 0,
            timeout: 0,
            other: 0,
            recoveries: 0,
            counts: [0; 256],
            nonzero: 0,
            same: 0,
            different: 0,
            cleared: 0,
            reread_failed: 0,
            rereads: [None; LISTED],
            first_clear_ms: None,
            listed: [None; LISTED],
            levels: [0; 4],
        }
    }
}

impl Stats {
    fn count_failures(&mut self, at_ms: u32, trace: &Trace) {
        for f in trace.iter() {
            let count = match f.issue {
                Issue::NoAck => &mut self.nack,
                Issue::Timeout => &mut self.timeout,
                Issue::ArbitrationLoss | Issue::Other => &mut self.other,
            };
            *count = count.saturating_add(1);
            if f.recovery.is_some() {
                self.recoveries = self.recoveries.saturating_add(1);
            }
            let at = usize::from(f.lines.sda) * 2 + usize::from(f.lines.scl);
            self.levels[at] = self.levels[at].saturating_add(1);
            if let Some(slot) = self.listed.iter_mut().find(|s| s.is_none()) {
                *slot = Some(Listed { at_ms, failure: *f });
            }
        }
    }

    pub fn record(&mut self, at_ms: u32, result: Result<u8, Issue>, trace: &Trace) {
        self.reads = self.reads.saturating_add(1);
        self.count_failures(at_ms, trace);
        match result {
            Ok(v) => {
                self.ok = self.ok.saturating_add(1);
                let n = &mut self.counts[usize::from(v)];
                *n = n.saturating_add(1);
                if v == 0 && self.first_clear_ms.is_none() {
                    self.first_clear_ms = Some(at_ms);
                }
            }
            Err(_) => self.failed_reads = self.failed_reads.saturating_add(1),
        }
    }

    /// The read taken at once after a non-zero first read. Its failed tries count with the
    /// others; it is not a read of its own.
    pub fn record_reread(&mut self, r: Reread, trace: &Trace) {
        self.count_failures(r.at_ms, trace);
        self.nonzero = self.nonzero.saturating_add(1);
        let tally = match r.second {
            Ok(0) => &mut self.cleared,
            Ok(v) if v == r.first => &mut self.same,
            Ok(_) => &mut self.different,
            Err(_) => &mut self.reread_failed,
        };
        *tally = tally.saturating_add(1);
        if let Some(slot) = self.rereads.iter_mut().find(|s| s.is_none()) {
            *slot = Some(r);
        }
    }

    /// Values read first, with how many times.
    pub fn values(&self) -> impl Iterator<Item = (u8, u16)> + '_ {
        (0..=255u8)
            .map(|v| (v, self.counts[usize::from(v)]))
            .filter(|&(_, n)| n != 0)
    }

    pub fn rereads(&self) -> impl Iterator<Item = &Reread> {
        self.rereads.iter().flatten()
    }

    pub fn listed(&self) -> impl Iterator<Item = &Listed> {
        self.listed.iter().flatten()
    }

    pub fn write(&self, w: &Window, out: &mut impl Write) -> fmt::Result {
        writeln!(
            out,
            "{}, {} ms: reads {}, failed {}; tries ok {}, no ack {}, timeout {}, other {}; \
             recoveries {}",
            w.label,
            w.ms,
            self.reads,
            self.failed_reads,
            self.ok,
            self.nack,
            self.timeout,
            self.other,
            self.recoveries
        )?;
        write!(out, "  values:")?;
        let mut shown = 0;
        for (v, n) in self.values() {
            if shown < SHOWN_VALUES {
                write!(out, " {v:#04x} x{n}")?;
            }
            shown += 1;
        }
        if shown == 0 {
            write!(out, " none")?;
        } else if shown > SHOWN_VALUES {
            write!(out, " +{} more", shown - SHOWN_VALUES)?;
        }
        match self.first_clear_ms {
            Some(t) => writeln!(out, "; first 0x00 at {t} ms")?,
            None => writeln!(out, "; no 0x00")?,
        }
        writeln!(
            out,
            "  non-zero reads {}: read again at once, same {}, other value {}, 0x00 {}, failed {}",
            self.nonzero, self.same, self.different, self.cleared, self.reread_failed
        )?;
        for r in self.rereads() {
            write!(out, "    {} ms: {:#04x} then ", r.at_ms, r.first)?;
            match r.second {
                Ok(v) => write!(out, "{v:#04x}")?,
                Err(i) => write!(out, "{}", issue(i))?,
            }
            writeln!(out, ", {} us apart", r.gap_us)?;
        }
        if self.levels.iter().any(|&n| n != 0) {
            write!(out, "  lines after failures:")?;
            for (i, n) in self.levels.iter().enumerate().filter(|(_, n)| **n != 0) {
                write!(
                    out,
                    " SDA {} SCL {} x{n};",
                    level(i & 2 != 0),
                    level(i & 1 != 0)
                )?;
            }
            writeln!(out)?;
        }
        for l in self.listed() {
            let f = &l.failure;
            write!(
                out,
                "  {} ms: {}, SDA {}, SCL {}",
                l.at_ms,
                issue(f.issue),
                level(f.lines.sda),
                level(f.lines.scl)
            )?;
            if let Some(r) = f.recovery {
                write!(
                    out,
                    "; recovery {} pulses{}, then SDA {}, SCL {}",
                    r.pulses,
                    if r.scl_stuck { ", SCL stuck low" } else { "" },
                    level(r.after.sda),
                    level(r.after.scl)
                )?;
            }
            writeln!(out)?;
        }
        Ok(())
    }
}

pub fn write(
    addr: u8,
    reg: u8,
    stats: &[Stats; WINDOWS.len()],
    out: &mut impl Write,
) -> fmt::Result {
    writeln!(
        out,
        "watch [{reg:#04x}] at {addr:#04x} every {POLL_MS} ms, through the bridge's \
         transfer and recovery:"
    )?;
    for (w, s) in WINDOWS.iter().zip(stats) {
        s.write(w, out)?;
    }
    writeln!(out)
}

pub fn skipped(out: &mut impl Write) -> fmt::Result {
    writeln!(out, "watch: skipped, no MA12070P answered")?;
    writeln!(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::{Recovery, TRIES};
    use crate::scan::{Buf, Lines};

    const HIGH: Lines = Lines {
        sda: true,
        scl: true,
    };

    fn fail(issue: Issue, lines: Lines, recovered: bool) -> Failure {
        Failure {
            issue,
            lines,
            recovery: recovered.then_some(Recovery {
                pulses: 2,
                scl_stuck: false,
                after: HIGH,
            }),
        }
    }

    fn trace(failures: &[Failure]) -> Trace {
        let mut t = Trace::default();
        for f in failures {
            t.push(*f);
        }
        t
    }

    fn text(addr: u8, stats: &[Stats; WINDOWS.len()]) -> String {
        let mut b = Buf::<TEXT_BYTES>::new();
        write(addr, 0x7c, stats, &mut b).unwrap();
        assert!(!b.truncated());
        String::from_utf8(b.as_bytes().to_vec()).unwrap()
    }

    #[test]
    fn windows_cover_the_bench_sequence() {
        let rates: Vec<_> = WINDOWS.iter().map(|w| w.rate).collect();
        assert_eq!(
            rates,
            [None, Some(48_000), Some(44_100), None, Some(48_000)]
        );
        let drives: Vec<_> = WINDOWS.iter().map(|w| w.drive_ma).collect();
        assert_eq!(drives, [4, 4, 4, 4, 2]);
        assert_eq!(WINDOWS.iter().map(|w| w.ms).sum::<u32>(), 8000);
    }

    #[test]
    fn counts_split_reads_from_tries() {
        let mut s = Stats::default();
        s.record(0, Ok(0x04), &Trace::default());
        let low = Lines {
            sda: false,
            scl: true,
        };
        s.record(5, Ok(0x04), &trace(&[fail(Issue::Timeout, low, true)]));
        s.record(
            10,
            Err(Issue::Other),
            &trace(&[
                fail(Issue::ArbitrationLoss, HIGH, true),
                fail(Issue::Other, HIGH, true),
            ]),
        );
        s.record(
            15,
            Err(Issue::NoAck),
            &trace(&[fail(Issue::NoAck, HIGH, false)]),
        );
        s.record(20, Ok(0), &Trace::default());
        s.record(25, Ok(0), &Trace::default());
        assert_eq!((s.reads, s.failed_reads), (6, 2));
        assert_eq!((s.ok, s.nack, s.timeout, s.other), (4, 1, 1, 2));
        assert_eq!(s.recoveries, 3);
        assert_eq!(s.values().collect::<Vec<_>>(), [(0x00, 2), (0x04, 2)]);
        assert_eq!(s.first_clear_ms, Some(20));
        let at: Vec<_> = s.listed().map(|l| (l.at_ms, l.failure.issue)).collect();
        assert_eq!(
            at,
            [
                (5, Issue::Timeout),
                (10, Issue::ArbitrationLoss),
                (10, Issue::Other),
                (15, Issue::NoAck)
            ]
        );
        s.record(
            30,
            Err(Issue::Timeout),
            &trace(&[fail(Issue::Timeout, HIGH, true)]),
        );
        assert_eq!(s.listed().count(), LISTED);
        assert_eq!(s.timeout, 2);
    }

    #[test]
    fn report_reads_per_window() {
        let mut stats = [Stats::default(); WINDOWS.len()];
        stats[0].record(
            0,
            Err(Issue::NoAck),
            &trace(&[fail(Issue::NoAck, HIGH, false)]),
        );
        stats[1].record(0, Ok(0x04), &Trace::default());
        stats[1].record(
            40,
            Ok(0x04),
            &trace(&[fail(
                Issue::Timeout,
                Lines {
                    sda: false,
                    scl: true,
                },
                true,
            )]),
        );
        stats[1].record(45, Ok(0), &Trace::default());
        stats[2].record(
            0,
            Err(Issue::Timeout),
            &trace(&[Failure {
                issue: Issue::Timeout,
                lines: Lines {
                    sda: false,
                    scl: false,
                },
                recovery: Some(Recovery {
                    pulses: 0,
                    scl_stuck: true,
                    after: Lines {
                        sda: false,
                        scl: false,
                    },
                }),
            }]),
        );
        let t = text(0x20, &stats);
        assert!(t.starts_with("watch [0x7c] at 0x20 every 5 ms"), "{t}");
        assert!(t.contains(
            "clocks off, 1000 ms: reads 1, failed 1; tries ok 0, no ack 1, timeout 0, other 0; \
             recoveries 0\n  values: none; no 0x00\n  non-zero reads 0: read again at once, same 0, other value 0, 0x00 0, failed 0\n  lines after failures: SDA high SCL high \
             x1;\n  0 ms: no ack, SDA high, SCL high\n"
        ));
        assert!(t.contains(
            "clocks on at 48 kHz, 2000 ms: reads 3, failed 0; tries ok 3, no ack 0, timeout 1"
        ));
        assert!(t.contains("  values: 0x00 x1 0x04 x2; first 0x00 at 45 ms\n"));
        assert!(t.contains(
            "  40 ms: timeout, SDA low, SCL high; recovery 2 pulses, then SDA high, SCL high\n"
        ));
        assert!(t.contains(
            "  0 ms: timeout, SDA low, SCL low; recovery 0 pulses, SCL stuck low, then SDA low, \
             SCL low\n"
        ));
        assert!(t.contains("switched to 44.1 kHz, 2000 ms"));
        assert!(t.ends_with(
            "recoveries 0\n  values: none; no 0x00\n  non-zero reads 0: read again at once, same 0, \
             other value 0, 0x00 0, failed 0\n\n"
        ));
    }

    #[test]
    fn worst_case_fits() {
        let mut s = Stats {
            reads: u16::MAX,
            failed_reads: u16::MAX,
            ok: u16::MAX,
            nack: u16::MAX,
            timeout: u16::MAX,
            other: u16::MAX,
            recoveries: u16::MAX,
            counts: [u16::MAX; 256],
            first_clear_ms: Some(u32::MAX),
            levels: [u16::MAX; 4],
            ..Stats::default()
        };
        let worst = Failure {
            issue: Issue::ArbitrationLoss,
            lines: HIGH,
            recovery: Some(Recovery {
                pulses: 9,
                scl_stuck: true,
                after: HIGH,
            }),
        };
        for _ in 0..LISTED {
            s.record(u32::MAX, Ok(0xff), &trace(&[worst; TRIES as usize]));
        }
        let t = text(0x23, &[s; WINDOWS.len()]);
        assert!(t.contains(&format!("+{} more", 256 - SHOWN_VALUES)));
    }

    #[test]
    fn rereads_are_tallied_and_listed() {
        let mut s = Stats::default();
        let re = |first, second, at_ms| Reread {
            at_ms,
            first,
            second,
            gap_us: 1200,
        };
        s.record_reread(re(1, Ok(1), 10), &Trace::default());
        s.record_reread(re(1, Ok(4), 20), &Trace::default());
        s.record_reread(re(1, Ok(0), 30), &Trace::default());
        s.record_reread(
            re(1, Err(Issue::NoAck), 40),
            &trace(&[fail(Issue::NoAck, HIGH, false)]),
        );
        s.record_reread(re(1, Ok(0), 50), &Trace::default());
        assert_eq!(
            (s.nonzero, s.same, s.different, s.cleared, s.reread_failed),
            (5, 1, 1, 2, 1)
        );
        assert_eq!(s.nack, 1);
        assert_eq!(s.reads, 0);
        assert_eq!(s.rereads().count(), LISTED);
        let mut stats = [Stats::default(); WINDOWS.len()];
        stats[1] = s;
        let t = text(0x20, &stats);
        assert!(t.contains(
            "  non-zero reads 5: read again at once, same 1, other value 1, 0x00 2, failed 1\n    \
             10 ms: 0x01 then 0x01, 1200 us apart\n    20 ms: 0x01 then 0x04, 1200 us apart\n    \
             30 ms: 0x01 then 0x00, 1200 us apart\n    40 ms: 0x01 then no ack, 1200 us apart\n"
        ));
    }

    #[test]
    fn skipped_says_why() {
        let mut b = Buf::<64>::new();
        skipped(&mut b).unwrap();
        assert_eq!(b.as_bytes(), b"watch: skipped, no MA12070P answered\n\n");
    }
}
