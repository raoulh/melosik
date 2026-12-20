//! Watch phase of the I2C bench scan tool: the amplifier error register polled through the
//! bridge's transfer path while the I2S clocks start, change rate and stop.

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
/// Capacity of the watch report: four windows at their worst.
pub const TEXT_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub label: &'static str,
    /// I2S rate during the window; `None` with the clocks stopped.
    pub rate: Option<u32>,
    pub ms: u32,
}

pub const WINDOWS: [Window; 4] = [
    Window {
        label: "clocks off",
        rate: None,
        ms: 1000,
    },
    Window {
        label: "clocks on at 48 kHz",
        rate: Some(FIRST_RATE),
        ms: 2000,
    },
    Window {
        label: "switched to 44.1 kHz",
        rate: Some(SECOND_RATE),
        ms: 2000,
    },
    Window {
        label: "clocks off",
        rate: None,
        ms: 1000,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    /// From the window start.
    pub at_ms: u32,
    pub failure: Failure,
}

/// One window: reads are transfers, tries are the attempts within them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub reads: u16,
    pub failed_reads: u16,
    pub ok: u16,
    pub nack: u16,
    pub timeout: u16,
    /// Arbitration loss and any other bus error.
    pub other: u16,
    pub recoveries: u16,
    values: [u32; 8],
    /// First read of 0x00, from the window start.
    pub first_clear_ms: Option<u32>,
    listed: [Option<Listed>; LISTED],
    /// Failures by released levels after them, indexed `sda * 2 + scl`.
    levels: [u16; 4],
}

impl Stats {
    pub fn record(&mut self, at_ms: u32, result: Result<u8, Issue>, trace: &Trace) {
        self.reads = self.reads.saturating_add(1);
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
        match result {
            Ok(v) => {
                self.ok = self.ok.saturating_add(1);
                self.values[usize::from(v / 32)] |= 1 << (v % 32);
                if v == 0 && self.first_clear_ms.is_none() {
                    self.first_clear_ms = Some(at_ms);
                }
            }
            Err(_) => self.failed_reads = self.failed_reads.saturating_add(1),
        }
    }

    pub fn values(&self) -> impl Iterator<Item = u8> + '_ {
        (0..=255u8).filter(|v| self.values[usize::from(v / 32)] >> (v % 32) & 1 == 1)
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
        for v in self.values() {
            if shown < SHOWN_VALUES {
                write!(out, " {v:#04x}")?;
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

    fn text(addr: u8, stats: &[Stats; 4]) -> String {
        let mut b = Buf::<TEXT_BYTES>::new();
        write(addr, 0x7c, stats, &mut b).unwrap();
        assert!(!b.truncated());
        String::from_utf8(b.as_bytes().to_vec()).unwrap()
    }

    #[test]
    fn windows_cover_the_bench_sequence() {
        let rates: Vec<_> = WINDOWS.iter().map(|w| w.rate).collect();
        assert_eq!(rates, [None, Some(48_000), Some(44_100), None]);
        assert_eq!(WINDOWS.iter().map(|w| w.ms).sum::<u32>(), 6000);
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
        assert_eq!(s.values().collect::<Vec<_>>(), [0x00, 0x04]);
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
        let mut stats = [Stats::default(); 4];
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
             recoveries 0\n  values: none; no 0x00\n  lines after failures: SDA high SCL high \
             x1;\n  0 ms: no ack, SDA high, SCL high\n"
        ));
        assert!(t.contains(
            "clocks on at 48 kHz, 2000 ms: reads 3, failed 0; tries ok 3, no ack 0, timeout 1"
        ));
        assert!(t.contains("  values: 0x00 0x04; first 0x00 at 45 ms\n"));
        assert!(t.contains(
            "  40 ms: timeout, SDA low, SCL high; recovery 2 pulses, then SDA high, SCL high\n"
        ));
        assert!(t.contains(
            "  0 ms: timeout, SDA low, SCL low; recovery 0 pulses, SCL stuck low, then SDA low, \
             SCL low\n"
        ));
        assert!(t.contains("switched to 44.1 kHz, 2000 ms"));
        assert!(t.ends_with("recoveries 0\n  values: none; no 0x00\n\n"));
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
            values: [u32::MAX; 8],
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
        let t = text(0x23, &[s; 4]);
        assert!(t.contains(&format!("+{} more", 256 - SHOWN_VALUES)));
    }

    #[test]
    fn skipped_says_why() {
        let mut b = Buf::<64>::new();
        skipped(&mut b).unwrap();
        assert_eq!(b.as_bytes(), b"watch: skipped, no MA12070P answered\n\n");
    }
}
