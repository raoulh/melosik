//! Serial commands that write to the amplifier. Each one is a bounded piece of I2C work done
//! between two checks, and leaves the registers a check compares as it found them.

use crate::amp::{self, Amp, CONFIRM_MS, DC_PROTECTION};
use crate::control::{RegisterBus, read_errors};
use crate::diag::{Note, Read, Refusal};

/// Samples of the limiter activity, `SAMPLE_MS` apart: about 0.2 s. With the failed transfers
/// the test tolerates (about 42 ms each), the release and the restore, it stays under the
/// 0.9 s the heartbeat allows.
const SAMPLES: usize = 64;
const SAMPLE_MS: u32 = 3;
/// Samples a channel must be seen in: a single one can be a corrupted read.
const SEEN_MIN: usize = 2;
/// Reads waiting for the limiter to let go, `RELEASE_MS` apart. Its release time is not
/// published.
const RELEASE_READS: usize = 30;
const RELEASE_MS: u32 = 5;
const CHANNELS: usize = 4;
/// Bit of the first channel in the monitor register.
const ACTIVE_SHIFT: usize = 4;
const ACTIVE: u8 = 0xF0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clear {
    /// A read failed before anything was written.
    NotRead,
    /// A write failed: the clear flag may still be raised.
    NotWritten,
    /// The accumulator read after it was cleared.
    Done(Read),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataTest {
    /// A read failed before anything was written.
    NotRead,
    /// A transfer failed once the test had started to write.
    Interrupted { restored: bool },
    Done {
        /// One bit per channel, from bit 0: 0L, 0R, 1L, 1R.
        active: u8,
        /// Every sample of the monitor register, ORed.
        raw: u8,
        restored: bool,
    },
}

/// Limiter thresholds a data test could not put back. A check does not read them, so they are
/// written again until it works; meanwhile they are harmless, the limiter being bypassed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unrestored {
    regs: [Option<(u8, u8)>; amp::DataTest::THRESHOLDS],
}

impl Unrestored {
    pub const fn new() -> Unrestored {
        Unrestored {
            regs: [None; amp::DataTest::THRESHOLDS],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.regs.iter().all(Option::is_none)
    }

    pub async fn restore<B: RegisterBus>(&mut self, bus: &mut B) {
        for slot in &mut self.regs {
            if let Some((reg, v)) = *slot
                && bus.write_reg(reg, v).await
            {
                *slot = None;
            }
        }
    }
}

/// Reads `reg` until two reads in a row agree. A value that is written back later, or that
/// allows a write, must not be a corrupted read.
async fn stable<B: RegisterBus>(bus: &mut B, reg: u8) -> Option<u8> {
    let mut last = bus.read_reg(reg).await?;
    for _ in 0..2 {
        bus.pause_ms(CONFIRM_MS).await;
        let v = bus.read_reg(reg).await?;
        if v == last {
            return Some(v);
        }
        last = v;
    }
    None
}

/// Empties the error accumulator. The datasheet says the toggle also restarts a power stage
/// shut down by DC protection, hence the refusals.
pub async fn clear<B: RegisterBus>(bus: &mut B, amp: Amp) -> Note {
    let (Some(live), Some(acc), Some(handler)) =
        (amp.error_register(), amp.accumulator(), amp.error_handler())
    else {
        return Note::Refused(Refusal::NoAccumulator);
    };
    match stable(bus, live).await {
        Some(0) => {}
        Some(_) => return Note::Refused(Refusal::ErrorActive),
        None => return Note::Clear(Clear::NotRead),
    }
    match stable(bus, acc).await {
        Some(v) if v & DC_PROTECTION != 0 => return Note::Refused(Refusal::DcProtection),
        Some(_) => {}
        None => return Note::Clear(Clear::NotRead),
    }
    let Some(values) = stable(bus, handler)
        .await
        .and_then(|current| amp.clear_accumulator(current))
    else {
        return Note::Clear(Clear::NotRead);
    };
    // The release is attempted even after a failure: the flag must not stay raised.
    let mut ok = true;
    for v in values {
        ok &= bus.write_reg(handler, v).await;
    }
    if !ok {
        return Note::Clear(Clear::NotWritten);
    }
    Note::Clear(Clear::Done(read_errors(bus, acc).await.into()))
}

/// Tells which channels carry data, from the limiter's activity at a threshold far below any
/// audible level. It only ever lowers the level, and puts back what it wrote.
pub async fn data_test<B: RegisterBus>(bus: &mut B, amp: Amp, left: &mut Unrestored) -> Note {
    let (Some(live), Some(t)) = (amp.error_register(), amp.data_test()) else {
        return Note::Refused(Refusal::NoDataTest);
    };
    match stable(bus, live).await {
        Some(0) => {}
        Some(_) => return Note::Refused(Refusal::ErrorActive),
        None => return Note::DataTest(DataTest::NotRead),
    }
    let Some(config) = stable(bus, t.config).await else {
        return Note::DataTest(DataTest::NotRead);
    };
    if config & t.mute != 0 {
        return Note::Refused(Refusal::Muted);
    }
    let mut saved = [0; amp::DataTest::THRESHOLDS];
    for (v, (reg, _)) in saved.iter_mut().zip(t.thresholds) {
        let Some(read) = stable(bus, reg).await else {
            return Note::DataTest(DataTest::NotRead);
        };
        *v = read;
    }

    // The limiter goes in at its own thresholds, then these go down: its attack makes the
    // level fall without a step.
    let mut ok = bus.write_reg(t.config, config | t.limiter).await;
    for ((slot, saved), (reg, low)) in left.regs.iter_mut().zip(saved).zip(t.thresholds) {
        if !ok {
            break;
        }
        *slot = Some((reg, saved));
        ok = bus.write_reg(reg, low).await;
    }
    let sampled = if ok {
        sample(bus, t.monitor).await
    } else {
        None
    };

    left.restore(bus).await;
    // Taking the limiter out while it still holds the level down would make a step.
    for _ in 0..RELEASE_READS {
        match bus.read_reg(t.monitor).await {
            Some(v) if v & ACTIVE != 0 => bus.pause_ms(RELEASE_MS).await,
            _ => break,
        }
    }
    // Never written again later: by then the value could undo a mute. The next check sees the
    // mismatch and configures the amplifier anew.
    let restored = bus.write_reg(t.config, config).await && left.is_empty();
    Note::DataTest(match sampled {
        Some((active, raw)) => DataTest::Done {
            active,
            raw,
            restored,
        },
        None => DataTest::Interrupted { restored },
    })
}

/// The active channels and the raw OR; stops early once both channels of the stereo stream
/// are seen, to shorten the dip in level.
async fn sample<B: RegisterBus>(bus: &mut B, monitor: u8) -> Option<(u8, u8)> {
    let mut seen = [0; CHANNELS];
    let mut raw = 0;
    for _ in 0..SAMPLES {
        bus.pause_ms(SAMPLE_MS).await;
        let v = bus.read_reg(monitor).await?;
        raw |= v;
        for (i, n) in seen.iter_mut().enumerate() {
            *n += usize::from(v >> (ACTIVE_SHIFT + i) & 1);
        }
        if seen[0] >= SEEN_MIN && seen[1] >= SEEN_MIN {
            break;
        }
    }
    let mut active = 0;
    for (i, n) in seen.iter().enumerate() {
        active |= u8::from(*n >= SEEN_MIN) << i;
    }
    Some((active, raw))
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;
    use crate::control::{ErrorBus, Outcome, check};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Io {
        R(u8),
        W(u8, u8),
    }
    use Io::{R, W};

    const LIVE: u8 = 0x7C;
    const ACC: u8 = 0x6D;
    const HANDLER: u8 = 0x2D;
    const CONFIG: u8 = 0x36;
    const MONITOR: u8 = 0x7E;
    const THRESHOLDS: [u8; 5] = [0x47, 0x48, 0x49, 0x4A, 0x4B];

    /// An MA12070P playing: the limiter reports the channels in `signal` whose threshold is
    /// down, as long as it is in the path and the processor is not muted.
    struct Chip {
        regs: [u8; 128],
        log: Vec<Io>,
        /// Transfers that fail, by their rank among all transfers.
        fail: Vec<usize>,
        /// Reads that come back wrong, by rank, with the bits that flip.
        corrupt: Vec<(usize, u8)>,
        signal: u8,
        /// Monitor reads during which the limiter still holds after the thresholds are back.
        release: usize,
        elapsed: u32,
    }

    impl Chip {
        fn new() -> Chip {
            let mut regs = [0; 128];
            for &(reg, v) in Amp::Ma12070p.expected(-0x1D00, false).as_slice() {
                regs[usize::from(reg)] = v;
            }
            for (reg, v) in THRESHOLDS.into_iter().zip([0x18, 0x19, 0x1A, 0x1B, 0x1C]) {
                regs[usize::from(reg)] = v;
            }
            regs[usize::from(HANDLER)] = 0xA1;
            Chip {
                regs,
                log: vec![],
                fail: vec![],
                corrupt: vec![],
                signal: 0x30,
                release: 0,
                elapsed: 0,
            }
        }

        fn get(&self, reg: u8) -> u8 {
            self.regs[usize::from(reg)]
        }

        fn set(mut self, reg: u8, v: u8) -> Chip {
            self.regs[usize::from(reg)] = v;
            self
        }

        fn failing(mut self, ranks: &[usize]) -> Chip {
            self.fail = ranks.to_vec();
            self
        }

        fn monitor(&mut self) -> u8 {
            if self.get(CONFIG) & 0xC0 != 0x40 {
                return 0;
            }
            let low = (0..4)
                .filter(|i| self.get(THRESHOLDS[*i]) > 0x60)
                .fold(0, |a, i| a | 0x10 << i);
            if low == 0 && self.release > 0 {
                self.release -= 1;
                return self.signal;
            }
            self.signal & low
        }

        fn writes(&self) -> Vec<(u8, u8)> {
            self.log
                .iter()
                .filter_map(|io| match *io {
                    W(reg, v) => Some((reg, v)),
                    R(_) => None,
                })
                .collect()
        }

        /// Rank of the `n`th transfer that `pick` selects.
        fn rank(&self, n: usize, pick: impl Fn(&Io) -> bool) -> usize {
            let mut ranks = (0..self.log.len()).filter(|i| pick(&self.log[*i]));
            ranks.nth(n).unwrap()
        }
    }

    impl ErrorBus for Chip {
        async fn read_reg(&mut self, reg: u8) -> Option<u8> {
            let rank = self.log.len();
            self.log.push(R(reg));
            let v = if reg == MONITOR {
                self.monitor()
            } else {
                self.get(reg)
            };
            let flip = self.corrupt.iter().find(|c| c.0 == rank).map_or(0, |c| c.1);
            (!self.fail.contains(&rank)).then_some(v ^ flip)
        }

        async fn pause_ms(&mut self, ms: u32) {
            self.elapsed += ms;
        }
    }

    impl RegisterBus for Chip {
        /// A failed write lands all the same: the worst case for a caller that ignores it.
        async fn write_reg(&mut self, reg: u8, val: u8) -> bool {
            let rank = self.log.len();
            self.log.push(W(reg, val));
            self.regs[usize::from(reg)] = val;
            !self.fail.contains(&rank)
        }
    }

    fn now<T>(f: impl Future<Output = T>) -> T {
        let Poll::Ready(v) = pin!(f).poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("the fake chip never waits");
        };
        v
    }

    fn run_clear(chip: &mut Chip) -> Note {
        now(clear(chip, Amp::Ma12070p))
    }

    fn run_test(chip: &mut Chip) -> (Note, Unrestored) {
        let mut left = Unrestored::new();
        let n = now(data_test(chip, Amp::Ma12070p, &mut left));
        (n, left)
    }

    fn done(active: u8, raw: u8) -> Note {
        Note::DataTest(DataTest::Done {
            active,
            raw,
            restored: true,
        })
    }

    /// Everything a playing chip holds, except the monitor, which is computed.
    fn unchanged(chip: &Chip) -> bool {
        chip.regs == Chip::new().regs
    }

    #[test]
    fn clear_toggles_the_flag_and_reads_the_accumulator() {
        let mut c = Chip::new().set(ACC, 0x4C);
        assert_eq!(
            run_clear(&mut c),
            Note::Clear(Clear::Done(Read::Value(0x4C)))
        );
        assert_eq!(
            c.writes(),
            [(HANDLER, 0xA1), (HANDLER, 0xA5), (HANDLER, 0xA1)]
        );
        assert_eq!(c.log.last(), Some(&R(ACC)));
    }

    #[test]
    fn clear_is_refused_while_an_error_is_active() {
        let mut c = Chip::new().set(LIVE, 0x02);
        assert_eq!(run_clear(&mut c), Note::Refused(Refusal::ErrorActive));
        assert_eq!(c.writes(), []);
    }

    #[test]
    fn clear_is_refused_after_a_dc_protection() {
        let mut c = Chip::new().set(ACC, 0x84);
        assert_eq!(run_clear(&mut c), Note::Refused(Refusal::DcProtection));
        assert_eq!(c.writes(), []);
    }

    #[test]
    fn a_corrupted_read_does_not_open_a_guard() {
        for (reg, rank, bits) in [(LIVE, 0, 0x80), (ACC, 2, 0x80)] {
            let mut c = Chip::new().set(reg, bits);
            c.corrupt = vec![(rank, bits)];
            assert!(matches!(run_clear(&mut c), Note::Refused(_)), "{reg:#x}");
            assert_eq!(c.writes(), []);
        }
    }

    #[test]
    fn clear_writes_nothing_when_a_read_fails() {
        // Two reads of the live register, two of the accumulator, two of the handler.
        for rank in 0..6 {
            let mut c = Chip::new().failing(&[rank]);
            assert_eq!(run_clear(&mut c), Note::Clear(Clear::NotRead), "{rank}");
            assert_eq!(c.writes(), []);
        }
    }

    #[test]
    fn clear_gives_up_on_a_register_that_never_settles() {
        let mut c = Chip::new();
        c.corrupt = vec![(4, 1), (5, 2), (6, 4)];
        assert_eq!(run_clear(&mut c), Note::Clear(Clear::NotRead));
        assert_eq!(c.writes(), []);
    }

    #[test]
    fn clear_releases_the_flag_after_a_failed_write() {
        for rank in 6..9 {
            let mut c = Chip::new().failing(&[rank]);
            assert_eq!(run_clear(&mut c), Note::Clear(Clear::NotWritten), "{rank}");
            assert_eq!(c.writes().len(), 3);
            assert_eq!(c.log.last(), Some(&W(HANDLER, 0xA1)));
        }
    }

    #[test]
    fn clear_tells_a_failed_read_back() {
        let mut c = Chip::new().failing(&[9]);
        assert_eq!(run_clear(&mut c), Note::Clear(Clear::Done(Read::Failed)));
    }

    #[test]
    fn the_tas5756m_has_neither_command() {
        let mut c = Chip::new();
        assert_eq!(
            now(clear(&mut c, Amp::Tas5756m)),
            Note::Refused(Refusal::NoAccumulator)
        );
        assert_eq!(
            now(data_test(&mut c, Amp::Tas5756m, &mut Unrestored::new())),
            Note::Refused(Refusal::NoDataTest)
        );
        assert_eq!(c.log, []);
    }

    #[test]
    fn data_test_names_the_channels_with_data() {
        for (signal, active) in [(0x30, 0b11), (0x10, 0b01), (0x20, 0b10), (0xC0, 0b1100)] {
            let mut c = Chip::new();
            c.signal = signal;
            let (n, left) = run_test(&mut c);
            assert_eq!(n, done(active, signal));
            assert!(left.is_empty());
            assert!(unchanged(&c));
        }
        let mut c = Chip::new();
        c.signal = 0;
        assert_eq!(run_test(&mut c).0, done(0, 0));
        assert!(unchanged(&c));
    }

    #[test]
    fn data_test_order_makes_no_step() {
        let mut c = Chip::new();
        c.release = 3;
        run_test(&mut c);
        assert_eq!(
            c.writes(),
            [
                (CONFIG, 0x41),
                (0x47, 0x7C),
                (0x48, 0x7C),
                (0x49, 0x7C),
                (0x4A, 0x7C),
                (0x4B, 0x00),
                (0x47, 0x18),
                (0x48, 0x19),
                (0x49, 0x1A),
                (0x4A, 0x1B),
                (0x4B, 0x1C),
                (CONFIG, 0x01),
            ]
        );
        // The limiter is taken out only once it reports nothing.
        assert_eq!(c.release, 0);
        let end = c.log.len();
        assert_eq!(c.log[end - 5..end - 1], [R(MONITOR); 4]);
    }

    #[test]
    fn data_test_is_bounded() {
        let mut c = Chip::new();
        c.signal = 0x10;
        c.release = usize::MAX;
        assert_eq!(run_test(&mut c).0, done(0b01, 0x10));
        assert!(unchanged(&c));
        assert!(c.elapsed < 400, "{} ms", c.elapsed);
    }

    #[test]
    fn data_test_stops_once_both_channels_are_seen() {
        let mut c = Chip::new();
        run_test(&mut c);
        let samples = c.log.iter().filter(|io| **io == R(MONITOR)).count();
        assert_eq!(samples, SEEN_MIN + 1);
    }

    #[test]
    fn one_corrupted_sample_is_not_a_channel() {
        let mut c = Chip::new();
        c.signal = 0;
        run_test(&mut c);
        let rank = c.rank(5, |io| *io == R(MONITOR));
        let mut c = Chip::new();
        c.signal = 0;
        c.corrupt = vec![(rank, 0x10)];
        assert_eq!(run_test(&mut c).0, done(0, 0x10));
    }

    #[test]
    fn data_test_is_refused_in_error_or_muted() {
        let mut c = Chip::new().set(LIVE, 0x04);
        assert_eq!(run_test(&mut c).0, Note::Refused(Refusal::ErrorActive));
        assert_eq!(c.writes(), []);
        let mut c = Chip::new().set(CONFIG, 0x81);
        assert_eq!(run_test(&mut c).0, Note::Refused(Refusal::Muted));
        assert_eq!(c.writes(), []);
    }

    #[test]
    fn data_test_writes_nothing_when_a_read_fails() {
        // Two reads each of the live register, the configuration and five thresholds.
        for rank in 0..14 {
            let mut c = Chip::new().failing(&[rank]);
            let n = run_test(&mut c).0;
            assert_eq!(n, Note::DataTest(DataTest::NotRead), "{rank}");
            assert_eq!(c.writes(), []);
        }
    }

    #[test]
    fn a_corrupted_read_is_not_restored() {
        let mut c = Chip::new();
        c.corrupt = vec![(2, 0x08), (5, 0x40)];
        assert_eq!(run_test(&mut c).0, done(0b11, 0x30));
        assert!(unchanged(&c));
    }

    #[test]
    fn data_test_restores_after_a_failed_transfer() {
        // The six writes, then the first sample.
        for rank in 14..21 {
            let mut c = Chip::new().failing(&[rank]);
            let (n, left) = run_test(&mut c);
            assert_eq!(
                n,
                Note::DataTest(DataTest::Interrupted { restored: true }),
                "{rank}"
            );
            assert!(left.is_empty());
            assert!(unchanged(&c), "{rank}");
        }
    }

    #[test]
    fn a_failed_release_read_still_restores() {
        let mut c = Chip::new();
        run_test(&mut c);
        let rank = c.rank(SEEN_MIN, |io| *io == R(MONITOR));
        let mut c = Chip::new().failing(&[rank]);
        c.release = 3;
        assert_eq!(run_test(&mut c).0, done(0b11, 0x30));
        assert!(unchanged(&c));
    }

    #[test]
    fn data_test_never_raises_the_level() {
        let mut c = Chip::new();
        run_test(&mut c);
        for (reg, v) in c.writes() {
            assert!(reg == CONFIG || THRESHOLDS.contains(&reg), "{reg:#x}");
            // Only the limiter bit moves in the configuration, and no threshold goes above
            // the one the chip held.
            if reg == CONFIG {
                assert_eq!(v & !0x40, 0x01);
            } else if reg != 0x4B {
                assert!(v >= Chip::new().get(reg));
            }
        }
    }

    #[test]
    fn a_check_after_the_test_sees_no_change() {
        let mut c = Chip::new();
        run_test(&mut c);
        let expected = Amp::Ma12070p.expected(-0x1D00, false);
        let o = now(check(&mut c, Some(LIVE), expected.as_slice()));
        assert_eq!(o, Outcome::Done);
    }

    #[test]
    fn a_threshold_not_restored_is_written_again() {
        let mut c = Chip::new();
        run_test(&mut c);
        let rank = c.rank(0, |io| *io == W(0x48, 0x19));
        let mut c = Chip::new().failing(&[rank]);
        let (n, mut left) = run_test(&mut c);
        assert_eq!(
            n,
            Note::DataTest(DataTest::Done {
                active: 0b11,
                raw: 0x30,
                restored: false
            })
        );
        assert!(!left.is_empty());
        c.log.clear();
        c.fail = vec![0];
        now(left.restore(&mut c));
        assert!(!left.is_empty());
        now(left.restore(&mut c));
        assert!(left.is_empty());
        assert_eq!(c.log, [W(0x48, 0x19); 2]);
    }

    #[test]
    fn a_configuration_not_restored_is_left_to_the_check() {
        let mut c = Chip::new();
        run_test(&mut c);
        let rank = c.log.len() - 1;
        let mut c = Chip::new().failing(&[rank]);
        let (n, left) = run_test(&mut c);
        assert_eq!(
            n,
            Note::DataTest(DataTest::Done {
                active: 0b11,
                raw: 0x30,
                restored: false
            })
        );
        assert!(left.is_empty());
        // The value the chip holds when the write really did not land.
        let mut c = c.set(CONFIG, 0x41);
        let expected = Amp::Ma12070p.expected(-0x1D00, false);
        let o = now(check(&mut c, Some(LIVE), expected.as_slice()));
        assert_eq!(o, Outcome::Reset);
    }
}
