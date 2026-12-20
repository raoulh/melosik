//! Report of the I2C bench scan tool: outcome classes, tally and text format.

use core::fmt::{self, Write};

use crate::amp;

pub const FIRST: u8 = 0x08;
pub const LAST: u8 = 0x77;
/// Addresses the bridge probes for an MA12070P, read with its exact probe transfer.
pub const MA_ADDRS: [u8; 4] = [0x20, 0x21, 0x22, 0x23];
/// SCL pulses that free a target holding SDA low in the middle of a byte.
pub const RECOVERY_PULSES: u8 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
    NoAck,
    ArbitrationLoss,
    Timeout,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lines {
    pub sda: bool,
    pub scl: bool,
}

impl Lines {
    /// SDA held low with the bus idle: a target is stuck mid-transfer.
    pub fn needs_recovery(self) -> bool {
        !self.sda
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    found: u128,
    pub nack: u16,
    pub arbitration: u16,
    pub timeout: u16,
    pub other: u16,
}

impl Tally {
    pub fn record(&mut self, addr: u8, result: Result<(), Issue>) {
        match result {
            Ok(()) => self.found |= 1 << addr,
            Err(Issue::NoAck) => self.nack += 1,
            Err(Issue::ArbitrationLoss) => self.arbitration += 1,
            Err(Issue::Timeout) => self.timeout += 1,
            Err(Issue::Other) => self.other += 1,
        }
    }

    pub fn found(&self) -> impl Iterator<Item = u8> + '_ {
        (FIRST..=LAST).filter(|a| self.found >> a & 1 == 1)
    }

    pub fn any(&self) -> bool {
        self.found != 0
    }

    /// Dim blue when something answered, red otherwise.
    pub fn led(&self) -> [u8; 3] {
        if self.any() { [0, 0, 24] } else { [24, 0, 0] }
    }
}

/// Registers read from one MA12070P address, in `amp::MA12070P_REGS` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaRegs {
    pub addr: u8,
    pub values: [Result<u8, Issue>; amp::MA12070P_REGS.len()],
}

pub struct Report {
    pub uptime_ms: u64,
    pub idle: Lines,
    /// Lines after the recovery pulses, when they were sent.
    pub recovered: Option<Lines>,
    pub tally: Tally,
    /// The bridge's own probe (`write_read` of register 0) at each of `MA_ADDRS`.
    pub bridge_probe: [Result<u8, Issue>; MA_ADDRS.len()],
    pub ma: [Option<MaRegs>; MA_ADDRS.len()],
}

pub(crate) fn level(high: bool) -> &'static str {
    if high { "high" } else { "low" }
}

pub(crate) fn issue(i: Issue) -> &'static str {
    match i {
        Issue::NoAck => "no ack",
        Issue::ArbitrationLoss => "arbitration lost",
        Issue::Timeout => "timeout",
        Issue::Other => "other error",
    }
}

fn byte(r: Result<u8, Issue>, out: &mut impl Write) -> fmt::Result {
    match r {
        Ok(v) => write!(out, "{v:#04x}"),
        Err(i) => write!(out, "{}", issue(i)),
    }
}

impl Report {
    pub fn write(&self, out: &mut impl Write) -> fmt::Result {
        writeln!(out, "t={} ms", self.uptime_ms)?;
        writeln!(
            out,
            "idle lines (no pull): SDA {}, SCL {}",
            level(self.idle.sda),
            level(self.idle.scl)
        )?;
        if let Some(after) = self.recovered {
            writeln!(
                out,
                "SDA low at idle: {} SCL pulses sent, now SDA {}, SCL {}",
                RECOVERY_PULSES,
                level(after.sda),
                level(after.scl)
            )?;
        }
        let t = &self.tally;
        write!(out, "scan {FIRST:#04x}-{LAST:#04x}, 100 kHz, 1-byte read: ")?;
        let mut count = 0;
        for a in t.found() {
            write!(out, "{}{a:#04x}", if count == 0 { "found " } else { " " })?;
            count += 1;
        }
        if count == 0 {
            write!(out, "nothing answered")?;
        }
        writeln!(out)?;
        writeln!(
            out,
            "  no ack {}, arbitration lost {}, timeout {}, other {}",
            t.nack, t.arbitration, t.timeout, t.other
        )?;
        write!(out, "bridge probe (write_read [0x00]):")?;
        for (addr, r) in MA_ADDRS.iter().zip(self.bridge_probe) {
            write!(out, " {addr:#04x} ")?;
            byte(r, out)?;
            write!(out, ";")?;
        }
        writeln!(out)?;
        for m in self.ma.iter().flatten() {
            write!(out, "MA12070P {:#04x}:", m.addr)?;
            for (reg, v) in amp::MA12070P_REGS.iter().zip(m.values) {
                write!(out, " [{reg:#04x}]=")?;
                byte(v, out)?;
            }
            writeln!(out)?;
        }
        writeln!(out)
    }
}

/// Capacity of the serial report: line test plus scan.
pub const TEXT_BYTES: usize = 2048;

/// Fixed-size text buffer; text beyond the capacity is dropped.
pub struct Buf<const N: usize> {
    bytes: [u8; N],
    len: usize,
    dropped: bool,
}

impl<const N: usize> Buf<N> {
    pub const fn new() -> Self {
        Buf {
            bytes: [0; N],
            len: 0,
            dropped: false,
        }
    }

    pub fn clear(&mut self) {
        self.len = 0;
        self.dropped = false;
    }

    pub fn truncated(&self) -> bool {
        self.dropped
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl<const N: usize> Default for Buf<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Write for Buf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let n = s.len().min(N - self.len);
        self.dropped |= n < s.len();
        self.bytes[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Report {
        Report {
            uptime_ms: 4012,
            idle: Lines {
                sda: true,
                scl: true,
            },
            recovered: None,
            tally: Tally::default(),
            bridge_probe: [Err(Issue::NoAck); 4],
            ma: [None; 4],
        }
    }

    fn text(r: &Report) -> std::string::String {
        let mut b = Buf::<1024>::new();
        r.write(&mut b).unwrap();
        std::string::String::from_utf8(b.as_bytes().to_vec()).unwrap()
    }

    #[test]
    fn tally_classifies_every_issue() {
        let mut t = Tally::default();
        t.record(0x10, Err(Issue::NoAck));
        t.record(0x11, Err(Issue::NoAck));
        t.record(0x12, Err(Issue::ArbitrationLoss));
        t.record(0x13, Err(Issue::Timeout));
        t.record(0x14, Err(Issue::Other));
        assert_eq!((t.nack, t.arbitration, t.timeout, t.other), (2, 1, 1, 1));
        assert!(!t.any());
        assert_eq!(t.led(), [24, 0, 0]);
    }

    #[test]
    fn tally_lists_responders_in_order() {
        let mut t = Tally::default();
        t.record(LAST, Ok(()));
        t.record(FIRST, Ok(()));
        t.record(0x50, Ok(()));
        assert!(t.any());
        assert_eq!(t.led(), [0, 0, 24]);
        let mut it = t.found();
        assert_eq!(it.next(), Some(FIRST));
        assert_eq!(it.next(), Some(0x50));
        assert_eq!(it.next(), Some(LAST));
        assert_eq!(it.next(), None);
    }

    #[test]
    fn only_a_low_sda_asks_for_recovery() {
        assert!(
            Lines {
                sda: false,
                scl: true
            }
            .needs_recovery()
        );
        assert!(
            !Lines {
                sda: true,
                scl: false
            }
            .needs_recovery()
        );
        assert!(
            !Lines {
                sda: true,
                scl: true
            }
            .needs_recovery()
        );
    }

    #[test]
    fn empty_bus_report() {
        let t = text(&report());
        assert_eq!(
            t,
            "t=4012 ms\n\
             idle lines (no pull): SDA high, SCL high\n\
             scan 0x08-0x77, 100 kHz, 1-byte read: nothing answered\n\
             \x20 no ack 0, arbitration lost 0, timeout 0, other 0\n\
             bridge probe (write_read [0x00]): 0x20 no ack; 0x21 no ack; 0x22 no ack; 0x23 no ack;\n\
             \n"
        );
    }

    #[test]
    fn answering_amp_report_shows_registers_and_recovery() {
        let mut r = report();
        r.idle = Lines {
            sda: false,
            scl: true,
        };
        r.recovered = Some(Lines {
            sda: true,
            scl: true,
        });
        r.tally.record(0x20, Ok(()));
        r.tally.record(0x21, Err(Issue::Timeout));
        r.bridge_probe[0] = Ok(0x01);
        r.ma[0] = Some(MaRegs {
            addr: 0x20,
            values: [Ok(0), Ok(0x08), Err(Issue::NoAck), Ok(0x18), Ok(0)],
        });
        let t = text(&r);
        assert!(t.contains("idle lines (no pull): SDA low, SCL high\n"));
        assert!(t.contains("SDA low at idle: 9 SCL pulses sent, now SDA high, SCL high\n"));
        assert!(t.contains("found 0x20\n"));
        assert!(t.contains("timeout 1"));
        assert!(t.contains("0x20 0x01; 0x21 no ack;"));
        assert!(t.contains(
            "MA12070P 0x20: [0x7c]=0x00 [0x35]=0x08 [0x36]=no ack [0x40]=0x18 [0x41]=0x00\n"
        ));
    }

    #[test]
    fn buffer_truncates_instead_of_failing() {
        let mut b = Buf::<4>::new();
        b.write_str("abcdef").unwrap();
        assert_eq!(b.as_bytes(), b"abcd");
        b.clear();
        assert_eq!(b.as_bytes(), b"");
    }
}
