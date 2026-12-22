//! Serial commands that write to the amplifier. Each one is a bounded piece of I2C work done
//! between two checks, and leaves the registers a check compares as it found them.

use crate::amp::{self, Amp, CONFIRM_MS, DC_PROTECTION};
use crate::control::{RegisterBus, Stream, read_errors};
use crate::diag::{Note, Read, Refusal};

/// Longest duration of a command. The heartbeat must beat every 0.9 s, and nothing beats while
/// a command runs: this leaves 0.1 s for the timers and the other tasks of the core.
const BUDGET_MS: u64 = 800;
/// Longest transfer: two timeouts of 20 ms, each with the recovery of the bus.
const TRANSFER_MS: u64 = 43;
/// No transfer of the guards, the arming, the samples or the read-back starts later than this.
/// What must follow fits in the rest: five thresholds, one release read and the configuration.
const READ_BY_MS: u64 = 400;
/// The samples end earlier, to leave time to read the registers back.
const SAMPLE_BY_MS: u64 = 300;

/// Transfers tried for one register before giving up on it.
const TRIES: usize = 8;
const SAMPLES: usize = 64;
const SAMPLE_MS: u32 = 3;
/// Good samples below which a silent channel proves nothing. They span two half periods of
/// 20 Hz, and a channel reported half of the time shows up less than twice in 16 samples with
/// odds of 3 in 10000.
const SAMPLES_MIN: usize = 16;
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
/// The two channels of the stream, as bits of `DataTest::Done::active`.
const STEREO: u8 = 0b11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clear {
    /// A register could not be read reliably; nothing was written.
    NotRead,
    /// A write failed: the clear flag may still be raised.
    NotWritten,
    /// The accumulator read after it was cleared.
    Done(Read),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataTest {
    /// A register could not be read reliably; nothing was written.
    NotRead,
    /// The test ran but cannot tell.
    NotTested { why: Doubt, restored: bool },
    Done {
        /// One bit per channel, from bit 0: 0L, 0R, 1L, 1R.
        active: u8,
        /// Every sample of the monitor register, ORed.
        raw: u8,
        restored: bool,
    },
}

/// Why a channel seen silent may carry data all the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// Too many transfers failed for the time allowed.
    Transfers,
    /// The registers no longer hold the test: the amplifier was reset or muted.
    Registers,
    /// The stream stopped, broke off or changed rate.
    Stream,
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

/// Reads `reg` until two values in a row agree, `last` being the first one when it is known.
/// A value that is written back later, or that allows a write, must not be a corrupted read.
/// A failed read is skipped; `None` when it does not settle before `by`.
async fn stable<B: RegisterBus>(bus: &mut B, reg: u8, mut last: Option<u8>, by: u64) -> Option<u8> {
    for _ in 0..TRIES {
        if bus.now_ms() >= by {
            break;
        }
        if let Some(v) = bus.read_reg(reg).await {
            if last == Some(v) {
                return last;
            }
            last = Some(v);
        }
        bus.pause_ms(CONFIRM_MS).await;
    }
    None
}

/// Writes `reg` until a transfer succeeds; none starts after `by`.
async fn written<B: RegisterBus>(bus: &mut B, reg: u8, v: u8, by: u64) -> bool {
    for _ in 0..TRIES {
        if bus.now_ms() >= by {
            break;
        }
        if bus.write_reg(reg, v).await {
            return true;
        }
        bus.pause_ms(CONFIRM_MS).await;
    }
    false
}

/// Empties the error accumulator. The datasheet says the toggle also restarts a power stage
/// shut down by DC protection, hence the refusals.
pub async fn clear<B: RegisterBus>(bus: &mut B, amp: Amp) -> Note {
    let (Some(live), Some(acc), Some(handler)) =
        (amp.error_register(), amp.accumulator(), amp.error_handler())
    else {
        return Note::Refused(Refusal::NoAccumulator);
    };
    let by = bus.now_ms() + READ_BY_MS;
    match stable(bus, live, None, by).await {
        Some(0) => {}
        Some(_) => return Note::Refused(Refusal::ErrorActive),
        None => return Note::Clear(Clear::NotRead),
    }
    match stable(bus, acc, None, by).await {
        Some(v) if v & DC_PROTECTION != 0 => return Note::Refused(Refusal::DcProtection),
        Some(_) => {}
        None => return Note::Clear(Clear::NotRead),
    }
    let Some(values) = stable(bus, handler, None, by)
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
    let start = bus.now_ms();
    let by = start + READ_BY_MS;
    let stream = bus.stream();
    match stable(bus, live, None, by).await {
        Some(0) => {}
        Some(_) => return Note::Refused(Refusal::ErrorActive),
        None => return Note::DataTest(DataTest::NotRead),
    }
    let Some(config) = stable(bus, t.config, None, by).await else {
        return Note::DataTest(DataTest::NotRead);
    };
    let Some(stream) = stream.filter(|_| config & t.mute == 0) else {
        return Note::Refused(Refusal::Muted);
    };
    let mut saved = [0; amp::DataTest::THRESHOLDS];
    for (v, (reg, _)) in saved.iter_mut().zip(t.thresholds) {
        let Some(read) = stable(bus, reg, None, by).await else {
            return Note::DataTest(DataTest::NotRead);
        };
        *v = read;
    }

    // The limiter goes in at its own thresholds, then these go down: its attack makes the
    // level fall without a step.
    let mut armed = written(bus, t.config, config | t.limiter, by).await;
    for ((slot, saved), (reg, low)) in left.regs.iter_mut().zip(saved).zip(t.thresholds) {
        if !armed {
            break;
        }
        *slot = Some((reg, saved));
        armed = written(bus, reg, low, by).await;
    }
    let seen = if armed {
        observe(bus, &t, config, stream, start).await
    } else {
        Err(Doubt::Transfers)
    };
    let restored = put_back(bus, &t, config, left, start + BUDGET_MS).await;
    Note::DataTest(match seen {
        Ok((active, raw)) => DataTest::Done {
            active,
            raw,
            restored,
        },
        Err(why) => DataTest::NotTested { why, restored },
    })
}

/// The active channels and the raw OR of the samples. A silent channel counts only when the
/// limiter was in a position to see it from the first sample to the last.
async fn observe<B: RegisterBus>(
    bus: &mut B,
    t: &amp::DataTest,
    config: u8,
    stream: Stream,
    start: u64,
) -> Result<(u8, u8), Doubt> {
    let (active, raw, good) = sample(bus, t.monitor, start + SAMPLE_BY_MS).await;
    if active & STEREO == STEREO {
        return Ok((active, raw));
    }
    if bus.stream() != Some(stream) {
        return Err(Doubt::Stream);
    }
    if good < SAMPLES_MIN {
        return Err(Doubt::Transfers);
    }
    let set = [t.processor, (t.config, config | t.limiter)];
    for (reg, v) in set.into_iter().chain(t.thresholds) {
        match stable(bus, reg, Some(v), start + READ_BY_MS).await {
            Some(read) if read == v => {}
            Some(_) => return Err(Doubt::Registers),
            None => return Err(Doubt::Transfers),
        }
    }
    Ok((active, raw))
}

/// The active channels, the raw OR and the number of good samples. Stops early once both
/// channels of the stereo stream are seen, to shorten the dip in level.
async fn sample<B: RegisterBus>(bus: &mut B, monitor: u8, by: u64) -> (u8, u8, usize) {
    let mut seen = [0; CHANNELS];
    let (mut active, mut raw, mut good) = (0, 0, 0);
    while good < SAMPLES && active & STEREO != STEREO && bus.now_ms() < by {
        bus.pause_ms(SAMPLE_MS).await;
        let Some(v) = bus.read_reg(monitor).await else {
            continue;
        };
        good += 1;
        raw |= v;
        for (i, n) in seen.iter_mut().enumerate() {
            *n += usize::from(v >> (ACTIVE_SHIFT + i) & 1);
            active |= u8::from(*n >= SEEN_MIN) << i;
        }
    }
    (active, raw, good)
}

/// Puts the thresholds back, then takes the limiter out; `false` when a register may still
/// hold its test value. Every register gets one write whatever the time; the retries and the
/// wait only use what is left before `end`.
async fn put_back<B: RegisterBus>(
    bus: &mut B,
    t: &amp::DataTest,
    config: u8,
    left: &mut Unrestored,
    end: u64,
) -> bool {
    let pass_ms = (amp::DataTest::THRESHOLDS as u64 + 1) * TRANSFER_MS + u64::from(CONFIRM_MS);
    left.restore(bus).await;
    for _ in 1..TRIES {
        if left.is_empty() || bus.now_ms() + pass_ms > end {
            break;
        }
        bus.pause_ms(CONFIRM_MS).await;
        left.restore(bus).await;
    }
    // Taking the limiter out while it still holds the level down would make a step. A failed
    // read tells nothing about it, so the wait goes on.
    let release_by = end - 2 * TRANSFER_MS - u64::from(RELEASE_MS);
    for _ in 0..RELEASE_READS {
        if bus.now_ms() >= release_by
            || matches!(bus.read_reg(t.monitor).await, Some(v) if v & ACTIVE == 0)
        {
            break;
        }
        bus.pause_ms(RELEASE_MS).await;
    }
    // Never written again after the command: by then the value could undo a mute. The next
    // check sees the mismatch and configures the amplifier anew.
    let out = bus.write_reg(t.config, config).await
        || written(bus, t.config, config, end - TRANSFER_MS).await;
    out && left.is_empty()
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
    const FORMAT: u8 = 0x35;
    const CONFIG: u8 = 0x36;
    const MONITOR: u8 = 0x7E;
    const THRESHOLDS: [u8; 5] = [0x47, 0x48, 0x49, 0x4A, 0x4B];

    /// Reads before the first write of a test, then its transfers before the first sample.
    const GUARDS: usize = 14;
    const ARMED: usize = GUARDS + 6;
    const STREAM: Stream = Stream {
        rate: 44_100,
        breaks: 7,
    };

    /// What happens to the bridge or the chip in the middle of a command.
    #[derive(Clone, Copy, Debug)]
    enum Event {
        Set(u8, u8),
        Reset,
        Stream(Option<Stream>),
    }

    /// First attempts that time out, then those the chip refuses, in 1/10000. A timeout is
    /// tried again by the driver, a refusal is not.
    #[derive(Clone, Copy)]
    struct Noise {
        state: u64,
        timeouts: u64,
        refusals: u64,
    }

    impl Noise {
        fn draw(&mut self) -> u64 {
            self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.state;
            z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ z >> 31
        }

        /// Whether a transfer works, and how long it takes.
        fn transfer(&mut self) -> (bool, u64) {
            let mut us = 0;
            for _ in 0..2 {
                let d = self.draw() % 10_000;
                if d >= self.timeouts {
                    return (d >= self.timeouts + self.refusals, us + 500);
                }
                us += 21_200;
            }
            (false, us)
        }
    }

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
        /// Good samples before every later one fails.
        samples: usize,
        events: Vec<(usize, Event)>,
        stream: Option<Stream>,
        /// Duration of one transfer.
        transfer_us: u64,
        /// Added for a transfer in `fail`.
        failed_us: u64,
        noise: Option<Noise>,
        us: u64,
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
                samples: usize::MAX,
                events: vec![],
                stream: Some(STREAM),
                transfer_us: 0,
                failed_us: 0,
                noise: None,
                us: 0,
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

        fn with_signal(mut self, signal: u8) -> Chip {
            self.signal = signal;
            self
        }

        fn at(mut self, rank: usize, e: Event) -> Chip {
            self.events.push((rank, e));
            self
        }

        fn elapsed_ms(&self) -> u64 {
            self.us.div_ceil(1000)
        }

        /// Runs the events due at this transfer and tells whether it works.
        fn transfer(&mut self, io: Io) -> bool {
            let rank = self.log.len();
            self.log.push(io);
            for i in 0..self.events.len() {
                match self.events[i] {
                    (at, _) if at != rank => {}
                    (_, Event::Set(reg, v)) => self.regs[usize::from(reg)] = v,
                    (_, Event::Reset) => {
                        self.regs = Chip::new().regs;
                        self.regs[usize::from(FORMAT)] = 0x01;
                    }
                    (_, Event::Stream(s)) => self.stream = s,
                }
            }
            let (ok, us) = match &mut self.noise {
                Some(n) => n.transfer(),
                None => (true, self.transfer_us),
            };
            let failed = self.fail.contains(&rank);
            self.us += us + if failed { self.failed_us } else { 0 };
            assert!(self.us < 10_000_000, "the command never ends");
            ok && !failed
        }

        fn monitor(&mut self) -> u8 {
            if self.get(CONFIG) & 0xC0 != 0x40 || self.get(FORMAT) != 0x08 {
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
            let mut ok = self.transfer(R(reg));
            let v = if reg == MONITOR {
                self.monitor()
            } else {
                self.get(reg)
            };
            if reg == MONITOR && self.get(THRESHOLDS[0]) > 0x60 {
                ok &= self.samples > 0;
                self.samples = self.samples.saturating_sub(1);
            }
            let flip = self.corrupt.iter().find(|c| c.0 == rank).map_or(0, |c| c.1);
            ok.then_some(v ^ flip)
        }

        async fn pause_ms(&mut self, ms: u32) {
            self.us += u64::from(ms) * 1000;
        }
    }

    impl RegisterBus for Chip {
        /// A failed write lands all the same: the worst case for a caller that ignores it.
        async fn write_reg(&mut self, reg: u8, val: u8) -> bool {
            let ok = self.transfer(W(reg, val));
            self.regs[usize::from(reg)] = val;
            ok
        }

        fn now_ms(&self) -> u64 {
            self.us / 1000
        }

        fn stream(&self) -> Option<Stream> {
            self.stream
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

    fn not_tested(why: Doubt) -> Note {
        Note::DataTest(DataTest::NotTested {
            why,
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
    fn clear_skips_a_failed_read() {
        // Two reads of the live register, two of the accumulator, two of the handler.
        for rank in 0..6 {
            let mut c = Chip::new().failing(&[rank]);
            let n = run_clear(&mut c);
            assert_eq!(n, Note::Clear(Clear::Done(Read::Value(0))), "{rank}");
        }
    }

    #[test]
    fn clear_writes_nothing_when_the_reads_keep_failing() {
        for from in [0, 1, 2, 3, 4, 5] {
            let mut c = Chip::new().failing(&(from..from + TRIES).collect::<Vec<_>>());
            assert_eq!(run_clear(&mut c), Note::Clear(Clear::NotRead), "{from}");
            assert_eq!(c.writes(), []);
        }
    }

    #[test]
    fn clear_gives_up_on_a_register_that_never_settles() {
        let mut c = Chip::new();
        c.corrupt = (4..4 + TRIES).map(|i| (i, i as u8)).collect();
        assert_eq!(run_clear(&mut c), Note::Clear(Clear::NotRead));
        assert_eq!(c.writes(), []);
    }

    #[test]
    fn a_command_stays_within_its_budget_on_a_slow_bus() {
        for us in (0..=TRANSFER_MS * 1000).step_by(500) {
            let mut c = Chip::new();
            c.transfer_us = us;
            run_clear(&mut c);
            assert!(c.elapsed_ms() <= BUDGET_MS, "clear, {us} us");

            let mut c = Chip::new().with_signal(0x10);
            c.release = usize::MAX;
            c.transfer_us = us;
            let (n, left) = run_test(&mut c);
            let ms = c.elapsed_ms();
            assert!(ms <= BUDGET_MS, "{ms} ms with {us} us");
            assert!(left.is_empty() && unchanged(&c), "{us} us");
            let expected = match us {
                0..=6_000 => done(0b01, 0x10),
                21_000..=25_000 => not_tested(Doubt::Transfers),
                31_000.. => Note::DataTest(DataTest::NotRead),
                _ => continue,
            };
            assert_eq!(n, expected, "{us} us");
        }
    }

    #[test]
    fn write_retries_stay_within_the_budget() {
        // Every write works, but only at its last try.
        let ranks: Vec<_> = (0..TRIES * 20)
            .filter(|i| i % TRIES != TRIES - 1)
            .map(|i| GUARDS + i)
            .collect();
        let mut c = Chip::new().failing(&ranks);
        c.failed_us = TRANSFER_MS * 1000;
        let (n, _) = run_test(&mut c);
        let ms = c.elapsed_ms();
        assert!(ms <= BUDGET_MS, "{ms} ms");
        assert!(matches!(
            n,
            Note::DataTest(DataTest::NotTested {
                why: Doubt::Transfers,
                ..
            })
        ));
    }

    #[test]
    fn restore_retries_stay_within_the_budget() {
        let mut c = Chip::new();
        run_test(&mut c);
        let rank = c.rank(0, |io| *io == W(0x47, 0x18));
        let mut c = Chip::new().failing(&(rank..rank + 5 * TRIES).collect::<Vec<_>>());
        c.failed_us = TRANSFER_MS * 1000;
        let (_, left) = run_test(&mut c);
        let ms = c.elapsed_ms();
        assert!(ms <= BUDGET_MS, "{ms} ms");
        assert!(!left.is_empty());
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

    /// The rates measured on a bench with long wires: 5 to 9 % of the transfers fail, most of
    /// them refused by the chip, the others after two timeouts.
    #[test]
    fn data_test_nearly_always_answers_at_the_failure_rates_of_a_bench() {
        for (timeouts, refusals, least) in [(610, 435, 990), (1_060, 710, 950)] {
            let mut answers = 0;
            for seed in 0..1000 {
                let mut c = Chip::new().with_signal(0x10);
                c.noise = Some(Noise {
                    state: seed,
                    timeouts,
                    refusals,
                });
                let (n, _) = run_test(&mut c);
                assert!(c.elapsed_ms() <= BUDGET_MS, "seed {seed}");
                assert!(unchanged(&c), "seed {seed}");
                match n {
                    Note::DataTest(DataTest::Done { active, .. }) => {
                        assert_eq!(active, 0b01);
                        answers += 1;
                    }
                    n => assert!(matches!(n, Note::DataTest(_)), "{n:?}"),
                }
            }
            assert!(answers >= least, "{answers} answers in 1000");
        }
    }

    #[test]
    fn data_test_answers_despite_a_failed_transfer() {
        let mut c = Chip::new().with_signal(0x10);
        run_test(&mut c);
        for rank in 0..c.log.len() {
            let mut c = Chip::new().with_signal(0x10).failing(&[rank]);
            let (n, left) = run_test(&mut c);
            assert_eq!(n, done(0b01, 0x10), "{rank}");
            assert!(left.is_empty() && unchanged(&c), "{rank}");
        }
    }

    #[test]
    fn too_few_good_samples_are_no_answer() {
        for signal in [0, 0x10] {
            let mut c = Chip::new().with_signal(signal);
            c.samples = SAMPLES_MIN - 1;
            assert_eq!(run_test(&mut c).0, not_tested(Doubt::Transfers));
            assert!(unchanged(&c));
            let mut c = Chip::new().with_signal(signal);
            c.samples = SAMPLES_MIN;
            assert_eq!(run_test(&mut c).0, done(signal >> 4, signal));
        }
        // Both channels seen is proof enough.
        let mut c = Chip::new();
        c.samples = SEEN_MIN;
        assert_eq!(run_test(&mut c).0, done(0b11, 0x30));
    }

    #[test]
    fn an_amplifier_changed_during_the_test_is_no_answer() {
        for (signal, e) in [
            (0x30, Event::Reset),
            (0x10, Event::Reset),
            (0, Event::Set(FORMAT, 0x01)),
            // The processor mute, then the limiter out of the path.
            (0x30, Event::Set(CONFIG, 0xC1)),
            (0x30, Event::Set(CONFIG, 0x01)),
            (0, Event::Set(0x47, 0x18)),
            (0, Event::Set(0x4B, 0x1C)),
        ] {
            let mut c = Chip::new().with_signal(signal).at(ARMED, e);
            let (n, left) = run_test(&mut c);
            assert_eq!(n, not_tested(Doubt::Registers), "{e:?}");
            assert!(left.is_empty());
            assert_eq!(c.get(CONFIG), 0x01);
        }
    }

    #[test]
    fn an_unreadable_configuration_is_no_answer() {
        let mut c = Chip::new().with_signal(0);
        run_test(&mut c);
        let rank = c.rank(0, |io| *io == R(FORMAT));
        let mut c = Chip::new()
            .with_signal(0)
            .failing(&(rank..rank + TRIES).collect::<Vec<_>>());
        assert_eq!(run_test(&mut c).0, not_tested(Doubt::Transfers));
        assert!(unchanged(&c));
    }

    #[test]
    fn a_stream_changed_during_the_test_is_no_answer() {
        let rate = Stream {
            rate: 48_000,
            ..STREAM
        };
        let gap = Stream {
            breaks: 8,
            ..STREAM
        };
        for after in [None, Some(rate), Some(gap)] {
            let e = Event::Stream(after);
            let mut c = Chip::new().with_signal(0x10).at(ARMED + 3, e);
            assert_eq!(run_test(&mut c).0, not_tested(Doubt::Stream), "{after:?}");
            assert!(unchanged(&c));
        }
        let mut c = Chip::new().at(ARMED, Event::Stream(None));
        assert_eq!(run_test(&mut c).0, done(0b11, 0x30));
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
        let mut c = Chip::new();
        c.stream = None;
        assert_eq!(run_test(&mut c).0, Note::Refused(Refusal::Muted));
        assert_eq!(c.writes(), []);
    }

    #[test]
    fn data_test_writes_nothing_when_the_reads_keep_failing() {
        for from in 0..GUARDS {
            let mut c = Chip::new().failing(&(from..from + TRIES).collect::<Vec<_>>());
            let n = run_test(&mut c).0;
            assert_eq!(n, Note::DataTest(DataTest::NotRead), "{from}");
            assert_eq!(c.writes(), []);
        }
    }

    #[test]
    fn data_test_restores_when_a_write_keeps_failing() {
        for from in GUARDS..ARMED {
            let mut c = Chip::new().failing(&(from..from + TRIES).collect::<Vec<_>>());
            let (n, left) = run_test(&mut c);
            assert_eq!(n, not_tested(Doubt::Transfers), "{from}");
            assert!(left.is_empty() && unchanged(&c), "{from}");
            assert!(!c.log[..from + TRIES].contains(&R(MONITOR)), "{from}");
        }
    }

    #[test]
    fn a_failed_release_read_keeps_waiting() {
        let mut c = Chip::new();
        run_test(&mut c);
        let rank = c.rank(SEEN_MIN, |io| *io == R(MONITOR));
        let mut c = Chip::new().failing(&[rank]);
        c.release = 3;
        assert_eq!(run_test(&mut c).0, done(0b11, 0x30));
        assert_eq!(c.release, 0);
        assert!(unchanged(&c));
    }

    #[test]
    fn a_threshold_not_restored_is_written_again() {
        let mut c = Chip::new();
        run_test(&mut c);
        // Its write of the first pass, then every pass that has only this one left.
        let rank = c.rank(0, |io| *io == W(0x48, 0x19));
        let mut fail = vec![rank];
        fail.extend(rank + 4..rank + 4 + TRIES - 1);
        let mut c = Chip::new().failing(&fail);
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
        let mut c = Chip::new().failing(&(rank..=rank + TRIES).collect::<Vec<_>>());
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

    #[test]
    fn a_corrupted_read_is_not_restored() {
        let mut c = Chip::new();
        c.corrupt = vec![(2, 0x08), (5, 0x40)];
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
}
