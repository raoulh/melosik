//! Amplifier supervision. The USB side publishes level state (bus, volume, rate...) and the
//! amplifier task asks `Supervisor::next` what to do until the amplifier matches it, so a
//! burst of host requests is never lost, only coalesced.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::amp::{CONFIRM_MS, MUTE_RAMP_MS, RELOCK_MS, SETTLE_MS, SETTLING_ERRORS};

/// State the host asks for, as the amplifier task last read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// Configured and not suspended.
    pub bus: bool,
    /// The ring has started since the host enabled the stream. It stays set through an
    /// underrun, so a starved ring does not toggle the amplifier mute.
    pub playing: bool,
    pub volume: i16,
    pub mute: bool,
    pub rate: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Probe,
    /// Run the power-up sequence; it leaves the amplifier muted.
    PowerUp {
        volume: i16,
    },
    PowerDown,
    /// Run the `handshake` steps for this rate.
    Retime {
        rate: u32,
    },
    Output {
        volume: i16,
        mute: bool,
    },
    /// Read the error register and the registers `Amp::expected(volume, mute)` lists.
    Check {
        volume: i16,
        mute: bool,
    },
    /// Nothing to do before this many milliseconds, or before the USB side signals.
    Wait(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// An I2C transfer failed or timed out.
    Failed,
    /// The registers no longer hold what was written: the amplifier has reset.
    Reset,
    /// The amplifier reports an error.
    Fault,
    /// The amplifier reports only errors its clocks may still clear (`SETTLING_ERRORS`).
    Settling,
    /// The I2S feeder did not take the new divider in time: the clock has not moved.
    NotApplied,
}

/// Verdict of a check from the error register (when the amp has one) and the read-back.
pub fn judge(error: Option<u8>, mismatch: bool) -> Outcome {
    match error {
        Some(e) if e & !SETTLING_ERRORS != 0 => Outcome::Fault,
        _ if mismatch => Outcome::Reset,
        Some(e) if e != 0 => Outcome::Settling,
        _ => Outcome::Done,
    }
}

/// The bus side of an error-register read.
#[allow(
    async_fn_in_trait,
    reason = "implemented by the firmware's one bus type"
)]
pub trait ErrorBus {
    /// One transfer of the error register; `None` when it failed.
    async fn read_error(&mut self) -> Option<u8>;
    async fn pause_ms(&mut self, ms: u32);
}

/// The error register value a check goes by. A non-zero first read is read again in a new
/// transfer and only the second value counts: if it is 0 nothing is kept, if the transfer
/// fails the read fails.
pub async fn read_error<B: ErrorBus>(bus: &mut B) -> Option<u8> {
    match bus.read_error().await? {
        0 => Some(0),
        _ => {
            bus.pause_ms(CONFIRM_MS).await;
            bus.read_error().await
        }
    }
}

/// Upper bound of a wait, so the task heartbeat the watchdog looks at keeps moving.
pub const WAIT_MAX_MS: u32 = 100;
pub const CHECK_MS: u64 = 300;
/// Consecutive failed checks before the amplifier is dropped. On a long or loose I2C wiring
/// about 0.4 % of checks still fail after the retry; dropping the amplifier mutes and
/// power-cycles it, an audible gap, while the next check usually passes. Three in a row is
/// about a second at `CHECK_MS`.
pub const CHECK_FAILS_MAX: u8 = 3;
pub const BACKOFF_MIN_MS: u32 = 250;
pub const BACKOFF_MAX_MS: u32 = 8000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Supervisor {
    found: bool,
    powered: bool,
    rate: u32,
    out: Option<(i16, bool)>,
    fault: bool,
    /// No check has passed since the last power-up.
    fresh: bool,
    backoff: u32,
    retry_at: u64,
    check_at: u64,
    check_fails: u8,
    /// Until then a `Settling` check is re-checked instead of making a fault.
    settle_until: u64,
}

impl Supervisor {
    /// `rate` is the one the I2S clock starts at.
    pub const fn new(rate: u32) -> Supervisor {
        Supervisor {
            found: false,
            powered: false,
            rate,
            out: None,
            fault: false,
            fresh: false,
            backoff: BACKOFF_MIN_MS,
            retry_at: 0,
            check_at: 0,
            check_fails: 0,
            settle_until: 0,
        }
    }

    pub fn found(&self) -> bool {
        self.found
    }

    pub fn powered(&self) -> bool {
        self.powered
    }

    /// Set by an error the amplifier reports, or by a reset it cannot recover from;
    /// cleared by the next clean check.
    pub fn fault(&self) -> bool {
        self.fault
    }

    pub fn next(&self, w: &Wanted, now: u64) -> Action {
        if w.rate != self.rate {
            return Action::Retime { rate: w.rate };
        }
        if !self.found {
            return if now >= self.retry_at {
                Action::Probe
            } else {
                wait(self.retry_at - now)
            };
        }
        if w.bus != self.powered {
            return if w.bus {
                Action::PowerUp { volume: w.volume }
            } else {
                Action::PowerDown
            };
        }
        if !self.powered {
            return Action::Wait(WAIT_MAX_MS);
        }
        let (volume, mute) = (w.volume, w.mute || !w.playing);
        if self.out != Some((volume, mute)) {
            return Action::Output { volume, mute };
        }
        if now >= self.check_at {
            return Action::Check { volume, mute };
        }
        wait(self.check_at - now)
    }

    /// Records how `action` went. True when the firmware must drive the amplifier safe
    /// through its control lines (mute, then disable) before anything else.
    pub fn report(&mut self, action: Action, outcome: Outcome, now: u64) -> bool {
        if let Action::Retime { rate } = action {
            // The clock has moved even when the amplifier did not answer. When it has not,
            // the rate stays as it was so that the next pass runs the handshake again.
            if outcome != Outcome::NotApplied {
                self.rate = rate;
                self.settle_until = now + u64::from(SETTLE_MS);
            }
            if let Some((v, _)) = self.out {
                self.out = Some((v, true));
            }
        }
        match (action, outcome) {
            (Action::Wait(_), _) | (_, Outcome::NotApplied) => false,
            (Action::Check { .. }, Outcome::Reset) if !self.fresh => {
                self.powered = false;
                self.out = None;
                true
            }
            (Action::Check { .. }, Outcome::Settling) if now < self.settle_until => {
                self.check_at = now + CHECK_MS;
                false
            }
            (Action::Check { .. }, Outcome::Reset | Outcome::Fault | Outcome::Settling) => {
                self.fault = true;
                self.forget(now);
                true
            }
            (Action::Check { .. }, Outcome::Failed) if self.check_fails + 1 < CHECK_FAILS_MAX => {
                self.check_fails += 1;
                self.check_at = now + CHECK_MS;
                false
            }
            (Action::Probe, Outcome::Failed) => {
                self.forget(now);
                false
            }
            // A failed power-up may have enabled the amplifier already.
            (_, Outcome::Failed) => {
                self.forget(now);
                true
            }
            (Action::Probe, _) => {
                self.found = true;
                false
            }
            (Action::PowerUp { volume }, _) => {
                self.powered = true;
                self.out = Some((volume, true));
                self.fresh = true;
                self.check_at = now + CHECK_MS;
                self.settle_until = now + u64::from(SETTLE_MS);
                false
            }
            (Action::PowerDown, _) => {
                self.powered = false;
                self.out = None;
                false
            }
            (Action::Output { volume, mute }, _) => {
                self.out = Some((volume, mute));
                false
            }
            (Action::Check { .. }, _) => {
                self.check_fails = 0;
                self.fault = false;
                self.fresh = false;
                self.backoff = BACKOFF_MIN_MS;
                self.check_at = now + CHECK_MS;
                false
            }
            (Action::Retime { .. }, _) => false,
        }
    }

    fn forget(&mut self, now: u64) {
        self.found = false;
        self.powered = false;
        self.out = None;
        self.fresh = false;
        self.check_fails = 0;
        self.retry_at = now + u64::from(self.backoff);
        self.backoff = (self.backoff * 2).min(BACKOFF_MAX_MS);
    }
}

fn wait(ms: u64) -> Action {
    Action::Wait(ms.min(u64::from(WAIT_MAX_MS)) as u32)
}

/// One step of a rate change, run by the amplifier task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Ramp the amplifier's digital mute down.
    Mute,
    WaitMs(u16),
    /// Stop the stream from feeding the ring and flush it.
    Flush,
    /// Hand the new divider to the I2S feeder.
    Publish,
    /// Wait until the feeder has taken it, which it does only with the ring flushed.
    AwaitApplied,
    /// Reset the feedback to the new output rate and let the stream feed the ring again.
    Seed,
}

/// The amplifier never sees the clock change unmuted, and never plays before its clocks
/// have settled again; unmuting is left to the normal convergence once the ring plays.
pub fn handshake(powered: bool) -> impl Iterator<Item = Step> {
    let amp = [Step::Mute, Step::WaitMs(MUTE_RAMP_MS)];
    amp.into_iter()
        .filter(move |_| powered)
        .chain([Step::Flush, Step::Publish, Step::AwaitApplied, Step::Seed])
        .chain(
            [Step::WaitMs(RELOCK_MS)]
                .into_iter()
                .filter(move |_| powered),
        )
}

/// I2S divider handed to the feeder. Each side writes only its own value (the wanted
/// divider, the applied one), so load and store are enough without compare-and-swap, and
/// a publisher that gave up waiting can publish again without the feeder losing either.
pub struct PendingDivider {
    wanted: AtomicU32,
    applied: AtomicU32,
}

impl Default for PendingDivider {
    fn default() -> Self {
        Self::new()
    }
}

impl PendingDivider {
    pub const fn new() -> PendingDivider {
        PendingDivider {
            wanted: AtomicU32::new(0),
            applied: AtomicU32::new(0),
        }
    }

    /// `divider` is never zero: zero means nothing published yet.
    pub fn publish(&self, divider: u32) {
        self.wanted.store(divider, Ordering::Release);
    }

    pub fn is_pending(&self) -> bool {
        self.wanted.load(Ordering::Acquire) != self.applied.load(Ordering::Acquire)
    }

    pub fn is_applied(&self, divider: u32) -> bool {
        self.applied.load(Ordering::Acquire) == divider
    }

    /// Feeder side: the divider to set, only once the ring is stopped and flushed.
    /// The feeder calls `applied` once the clock runs at it.
    #[inline(always)]
    pub fn take_if(&self, ring_idle: bool) -> Option<u32> {
        if !ring_idle {
            return None;
        }
        let d = self.wanted.load(Ordering::Acquire);
        if d == 0 || d == self.applied.load(Ordering::Relaxed) {
            return None;
        }
        Some(d)
    }

    #[inline(always)]
    pub fn applied(&self, divider: u32) {
        self.applied.store(divider, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::amp::Amp;
    use crate::volume::{self, DB};
    use core::future::Future;
    use core::pin::pin;
    use core::task::{Context, Poll, Waker};

    const R: u32 = 48_000;

    fn wanted() -> Wanted {
        Wanted {
            bus: true,
            playing: true,
            volume: -20 * DB,
            mute: false,
            rate: R,
        }
    }

    /// Amplifier with registers, driven the way the firmware does.
    struct FakeAmp {
        regs: Vec<(u8, u8)>,
        error: u8,
        fail_writes: bool,
        log: Vec<Action>,
    }

    impl FakeAmp {
        fn new() -> FakeAmp {
            FakeAmp {
                regs: Vec::new(),
                error: 0,
                fail_writes: false,
                log: Vec::new(),
            }
        }

        fn write(&mut self, seq: &crate::amp::Seq) -> Outcome {
            if self.fail_writes {
                return Outcome::Failed;
            }
            for op in seq.as_slice() {
                if let crate::amp::Op::Write(r, v) = *op {
                    self.regs.retain(|x| x.0 != r);
                    self.regs.push((r, v));
                }
            }
            Outcome::Done
        }

        fn run(&mut self, a: Action) -> Outcome {
            self.log.push(a);
            let amp = Amp::Ma12070p;
            match a {
                Action::Probe | Action::Wait(_) => Outcome::Done,
                Action::PowerUp { volume } => self.write(&amp.power_up(volume)),
                Action::PowerDown => self.write(&amp.power_down()),
                Action::Output { volume, mute } => self.write(&amp.output(volume, mute)),
                Action::Retime { .. } => self.write(&amp.output(volume::MIN, true)),
                Action::Check { volume, mute } => {
                    let exp = amp.expected(volume, mute);
                    let mismatch = exp.as_slice().iter().any(|e| !self.regs.contains(e));
                    judge(Some(self.error), mismatch)
                }
            }
        }

        fn muted(&self) -> bool {
            self.regs.contains(&(0x36, 0x81))
        }
    }

    /// Runs the actions due now; returns once only a wait or a check is left.
    fn settle(s: &mut Supervisor, amp: &mut FakeAmp, w: &Wanted, mut now: u64) -> u64 {
        loop {
            match s.next(w, now) {
                Action::Wait(ms) if !s.found() => now += u64::from(ms),
                Action::Wait(_) | Action::Check { .. } => return now,
                a => {
                    let o = amp.run(a);
                    s.report(a, o, now);
                }
            }
        }
    }

    #[test]
    fn converges_to_the_latest_state() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        w.playing = false;
        let now = settle(&mut s, &mut amp, &w, 0);
        assert!(s.powered());
        assert!(amp.muted(), "silent until the ring plays");
        // Many volume changes land between two runs: only the last one is written.
        w.playing = true;
        w.volume = -7 * DB;
        amp.log.clear();
        settle(&mut s, &mut amp, &w, now);
        let outputs: Vec<_> = amp
            .log
            .iter()
            .filter(|a| matches!(a, Action::Output { .. }))
            .collect();
        assert_eq!(
            outputs,
            [&Action::Output {
                volume: -7 * DB,
                mute: false
            }]
        );
        assert!(!amp.muted());
        assert!(amp.regs.contains(&(0x40, 0x18 + 7)));
        w.mute = true;
        settle(&mut s, &mut amp, &w, now);
        assert!(amp.muted());
        w.bus = false;
        settle(&mut s, &mut amp, &w, now);
        assert!(!s.powered());
        assert_eq!(s.next(&w, now), Action::Wait(WAIT_MAX_MS));
    }

    #[test]
    fn rate_change_comes_first_and_remutes() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        w.rate = 44_100;
        w.volume = -3 * DB;
        assert_eq!(s.next(&w, now), Action::Retime { rate: 44_100 });
        let a = Action::Retime { rate: 44_100 };
        assert!(!s.report(a, amp.run(a), now));
        assert_eq!(
            s.next(&w, now),
            Action::Output {
                volume: -3 * DB,
                mute: false
            }
        );
        // Without an amplifier the clock still follows the host.
        let mut s = Supervisor::new(R);
        assert_eq!(s.next(&w, 0), Action::Retime { rate: 44_100 });
        assert!(!s.report(Action::Retime { rate: 44_100 }, Outcome::Done, 0));
        assert_eq!(s.next(&w, 0), Action::Probe);
    }

    #[test]
    fn failed_retime_drives_the_amp_safe() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        w.rate = 96_000;
        assert!(s.report(Action::Retime { rate: 96_000 }, Outcome::Failed, now));
        assert!(!s.found());
        assert!(matches!(s.next(&w, now), Action::Wait(_)));
        assert_eq!(settle(&mut s, &mut amp, &w, now), now + 250);
        assert!(s.powered());
    }

    #[test]
    fn absent_amp_is_probed_with_growing_backoff() {
        let mut s = Supervisor::new(R);
        let w = wanted();
        let mut now = 0;
        let mut gaps = Vec::new();
        for _ in 0..8 {
            assert_eq!(s.next(&w, now), Action::Probe);
            assert!(!s.report(Action::Probe, Outcome::Failed, now));
            let start = now;
            while let Action::Wait(ms) = s.next(&w, now) {
                assert!(ms > 0 && ms <= WAIT_MAX_MS);
                now += u64::from(ms);
            }
            gaps.push(now - start);
        }
        assert_eq!(gaps[..6], [250, 500, 1000, 2000, 4000, 8000]);
        assert_eq!(gaps[7], 8000);
    }

    #[test]
    fn clean_check_resets_the_backoff() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        for t in [0, 10] {
            assert!(!s.report(Action::Probe, Outcome::Failed, t));
        }
        assert_eq!(s.backoff, 1000);
        let now = settle(&mut s, &mut amp, &w, 10_000);
        assert!(s.powered());
        assert_eq!(s.backoff, 1000, "a power-up alone proves nothing");
        let a = s.next(&w, now + CHECK_MS);
        assert!(matches!(a, Action::Check { .. }));
        assert!(!s.report(a, amp.run(a), now + CHECK_MS));
        assert_eq!(s.backoff, BACKOFF_MIN_MS);
    }

    /// Runs one due check and reports it with `outcome`.
    fn due_check(s: &mut Supervisor, w: &Wanted, now: u64, outcome: Outcome) -> bool {
        let a = s.next(w, now);
        assert!(matches!(a, Action::Check { .. }), "{a:?}");
        s.report(a, outcome, now)
    }

    #[test]
    fn failed_checks_below_the_limit_keep_the_amplifier() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let mut now = settle(&mut s, &mut amp, &w, 0);
        for fails in 1..CHECK_FAILS_MAX {
            now += CHECK_MS;
            for _ in 0..fails {
                assert!(!due_check(&mut s, &w, now, Outcome::Failed));
                assert!(s.powered());
                now += CHECK_MS;
            }
            assert!(!due_check(&mut s, &w, now, Outcome::Done));
            assert!(s.powered());
        }
    }

    #[test]
    fn consecutive_failed_checks_drop_the_amplifier() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let mut now = settle(&mut s, &mut amp, &w, 0) + CHECK_MS;
        for _ in 1..CHECK_FAILS_MAX {
            assert!(!due_check(&mut s, &w, now, Outcome::Failed));
            now += CHECK_MS;
        }
        assert!(due_check(&mut s, &w, now, Outcome::Failed));
        assert!(!s.powered());
    }

    #[test]
    fn checks_are_periodic() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        let mut t = now;
        let mut checks = 0;
        while t < now + 3000 {
            match s.next(&w, t) {
                Action::Wait(ms) => t += u64::from(ms),
                a => {
                    assert!(matches!(a, Action::Check { .. }));
                    checks += 1;
                    assert!(!s.report(a, amp.run(a), t));
                }
            }
        }
        assert!((9..=11).contains(&checks), "{checks}");
    }

    #[test]
    fn reset_amp_is_set_up_again_muted() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let mut now = settle(&mut s, &mut amp, &w, 0);
        // A first clean check, then the amp loses its registers.
        now += CHECK_MS;
        let a = s.next(&w, now);
        assert!(!s.report(a, amp.run(a), now));
        amp.regs.clear();
        now += CHECK_MS;
        let a = s.next(&w, now);
        assert_eq!(amp.run(a), Outcome::Reset);
        assert!(
            s.report(a, Outcome::Reset, now),
            "a reset amp may play loud"
        );
        assert!(s.found() && !s.fault());
        assert_eq!(
            s.next(&w, now),
            Action::PowerUp { volume: w.volume },
            "power-up leaves it muted"
        );
        settle(&mut s, &mut amp, &w, now);
        assert!(!amp.muted());
    }

    #[test]
    fn reset_right_after_power_up_is_a_fault() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        amp.regs.clear();
        let a = s.next(&w, now + CHECK_MS);
        assert!(s.report(a, amp.run(a), now + CHECK_MS));
        assert!(s.fault() && !s.found());
    }

    #[test]
    fn error_register_is_a_fault_until_a_clean_check() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let mut now = settle(&mut s, &mut amp, &w, 0);
        amp.error = 0x02;
        now += CHECK_MS;
        let a = s.next(&w, now);
        assert_eq!(amp.run(a), Outcome::Fault);
        assert!(s.report(a, Outcome::Fault, now));
        assert!(s.fault() && !s.powered());
        // Still faulty after the backoff: the flag stays set.
        now = settle(&mut s, &mut amp, &w, now + 1000);
        let a = s.next(&w, now + CHECK_MS);
        assert!(s.report(a, amp.run(a), now + CHECK_MS));
        assert!(s.fault());
        amp.error = 0;
        now = settle(&mut s, &mut amp, &w, now + 10_000);
        let a = s.next(&w, now + CHECK_MS);
        assert!(!s.report(a, amp.run(a), now + CHECK_MS));
        assert!(!s.fault());
    }

    #[test]
    fn io_failure_drives_safe_only_a_powered_amp() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        amp.fail_writes = true;
        let a = Action::Output {
            volume: 0,
            mute: false,
        };
        assert!(s.report(a, amp.run(a), now));
        assert!(!s.found() && !s.powered());
        // A failed power-up leaves the lines driven too: it may have enabled the amp.
        let mut s = Supervisor::new(R);
        assert!(!s.report(Action::Probe, Outcome::Done, 0));
        assert!(s.report(Action::PowerUp { volume: 0 }, Outcome::Failed, 0));
        let mut s = Supervisor::new(R);
        s.report(Action::Probe, Outcome::Done, 0);
        s.report(Action::PowerUp { volume: 0 }, Outcome::Done, 0);
        let check = Action::Check {
            volume: 0,
            mute: true,
        };
        for _ in 1..CHECK_FAILS_MAX {
            assert!(!s.report(check, Outcome::Failed, 1));
        }
        assert!(s.report(check, Outcome::Failed, 1));
        assert!(!s.report(Action::Wait(5), Outcome::Failed, 1));
    }

    #[test]
    fn power_down_is_reported_once() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        w.bus = false;
        assert_eq!(s.next(&w, now), Action::PowerDown);
        assert!(!s.report(Action::PowerDown, Outcome::Done, now));
        assert_eq!(s.next(&w, now), Action::Wait(WAIT_MAX_MS));
    }

    #[test]
    fn handshake_mutes_before_the_clock_moves() {
        let steps: Vec<_> = handshake(true).collect();
        assert_eq!(
            steps,
            [
                Step::Mute,
                Step::WaitMs(MUTE_RAMP_MS),
                Step::Flush,
                Step::Publish,
                Step::AwaitApplied,
                Step::Seed,
                Step::WaitMs(RELOCK_MS),
            ]
        );
        let steps: Vec<_> = handshake(false).collect();
        assert_eq!(
            steps,
            [Step::Flush, Step::Publish, Step::AwaitApplied, Step::Seed]
        );
        const { assert!(MUTE_RAMP_MS >= 3 && RELOCK_MS >= 4) };
    }

    #[test]
    fn divider_is_taken_only_when_the_ring_is_idle() {
        let p = PendingDivider::default();
        assert!(!p.is_pending());
        assert_eq!(p.take_if(true), None);
        p.publish(1234);
        assert!(p.is_pending());
        assert_eq!(p.take_if(false), None);
        assert!(p.is_pending());
        assert_eq!(p.take_if(true), Some(1234));
        assert!(p.is_pending(), "pending until the feeder has set it");
        assert!(!p.is_applied(1234));
        p.applied(1234);
        assert!(!p.is_pending());
        assert!(p.is_applied(1234));
        assert_eq!(p.take_if(true), None);
    }

    #[test]
    fn divider_published_while_the_feeder_sets_the_previous_one_is_kept() {
        let p = PendingDivider::new();
        p.publish(1000);
        let taken = p.take_if(true);
        // The publisher gave up on 1000 and asks for 2000 before the feeder is done.
        p.publish(2000);
        if let Some(d) = taken {
            p.applied(d);
        }
        assert!(p.is_pending());
        assert!(!p.is_applied(2000));
        assert_eq!(p.take_if(true), Some(2000));
        p.applied(2000);
        assert!(p.is_applied(2000));
        assert!(!p.is_pending());
    }

    #[test]
    fn retime_the_feeder_missed_is_run_again() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        w.rate = 44_100;
        let a = Action::Retime { rate: 44_100 };
        assert_eq!(s.next(&w, now), a);
        assert!(!s.report(a, Outcome::NotApplied, now));
        assert!(s.found() && s.powered());
        assert_eq!(s.next(&w, now), a, "the clock has not moved: retry");
        assert!(!s.report(a, Outcome::Done, now));
        assert_eq!(
            s.next(&w, now),
            Action::Output {
                volume: w.volume,
                mute: false
            }
        );
        // Without an amplifier too.
        let mut s = Supervisor::new(R);
        assert!(!s.report(a, Outcome::NotApplied, 0));
        assert_eq!(s.next(&w, 0), a);
    }

    #[test]
    fn judge_ranks_fault_over_reset() {
        assert_eq!(judge(Some(0x80), true), Outcome::Fault);
        assert_eq!(judge(Some(0), true), Outcome::Reset);
        assert_eq!(judge(None, true), Outcome::Reset);
        assert_eq!(judge(None, false), Outcome::Done);
        assert_eq!(judge(Some(0), false), Outcome::Done);
    }

    #[test]
    fn judge_ranks_settling_below_reset() {
        assert_eq!(judge(Some(0x04), false), Outcome::Settling);
        assert_eq!(judge(Some(0x01), false), Outcome::Settling);
        assert_eq!(judge(Some(0x05), false), Outcome::Settling);
        assert_eq!(judge(Some(0x05), true), Outcome::Reset);
        assert_eq!(judge(Some(0x06), false), Outcome::Fault);
        // An over-temperature warning stays a fault.
        assert_eq!(judge(Some(0x10), false), Outcome::Fault);
        assert_eq!(judge(Some(0x14), true), Outcome::Fault);
    }

    /// Runs the check due at `now` and reports it.
    fn check(s: &mut Supervisor, amp: &mut FakeAmp, w: &Wanted, now: u64) -> (Outcome, bool) {
        let a = s.next(w, now);
        assert!(matches!(a, Action::Check { .. }), "{a:?}");
        let o = amp.run(a);
        (o, s.report(a, o, now))
    }

    #[test]
    fn pll_error_after_power_up_is_rechecked_within_the_window() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let mut now = settle(&mut s, &mut amp, &w, 0);
        amp.error = 0x05;
        now += CHECK_MS;
        assert_eq!(check(&mut s, &mut amp, &w, now), (Outcome::Settling, false));
        assert!(s.powered() && !s.fault());
        assert_eq!(s.next(&w, now), Action::Wait(WAIT_MAX_MS));
        now += CHECK_MS;
        assert_eq!(check(&mut s, &mut amp, &w, now), (Outcome::Settling, false));
        amp.error = 0;
        now += CHECK_MS;
        assert_eq!(check(&mut s, &mut amp, &w, now), (Outcome::Done, false));
        assert!(s.powered() && !s.fault());
    }

    #[test]
    fn pll_error_past_the_window_is_a_fault() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let start = settle(&mut s, &mut amp, &w, 0);
        amp.error = 0x04;
        let now = start + u64::from(SETTLE_MS) - 1;
        assert_eq!(check(&mut s, &mut amp, &w, now), (Outcome::Settling, false));
        let now = now + CHECK_MS;
        assert!(now >= start + u64::from(SETTLE_MS));
        assert_eq!(check(&mut s, &mut amp, &w, now), (Outcome::Settling, true));
        assert!(s.fault() && !s.powered() && !s.found());
    }

    #[test]
    fn other_errors_fault_within_the_window() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0) + CHECK_MS;
        amp.error = 0x14;
        assert_eq!(check(&mut s, &mut amp, &w, now), (Outcome::Fault, true));
        assert!(s.fault());
    }

    #[test]
    fn a_rate_change_restarts_the_window() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let start = settle(&mut s, &mut amp, &w, 0);
        let late = start + u64::from(SETTLE_MS) - 1;
        w.rate = 44_100;
        let a = s.next(&w, late);
        assert_eq!(a, Action::Retime { rate: 44_100 });
        assert!(!s.report(a, amp.run(a), late));
        let now = settle(&mut s, &mut amp, &w, late);
        amp.error = 0x04;
        let now = now.max(start + u64::from(SETTLE_MS)) + CHECK_MS;
        assert_eq!(check(&mut s, &mut amp, &w, now), (Outcome::Settling, false));
        // A rate change the feeder did not take leaves the window as it was.
        w.rate = R;
        let a = s.next(&w, now);
        assert!(!s.report(a, Outcome::NotApplied, now));
        w.rate = 44_100;
        let past = settle(&mut s, &mut amp, &w, late + u64::from(SETTLE_MS));
        assert_eq!(check(&mut s, &mut amp, &w, past), (Outcome::Settling, true));
    }

    struct Script {
        reads: Vec<Option<u8>>,
        pauses: Vec<u32>,
    }

    impl ErrorBus for Script {
        async fn read_error(&mut self) -> Option<u8> {
            self.reads.remove(0)
        }
        async fn pause_ms(&mut self, ms: u32) {
            self.pauses.push(ms);
        }
    }

    fn run(reads: &[Option<u8>]) -> (Option<u8>, usize, Vec<u32>) {
        let mut bus = Script {
            reads: reads.to_vec(),
            pauses: vec![],
        };
        let v = {
            let mut fut = pin!(read_error(&mut bus));
            let mut cx = Context::from_waker(Waker::noop());
            let Poll::Ready(v) = fut.as_mut().poll(&mut cx) else {
                panic!("the scripted bus never waits");
            };
            v
        };
        (v, bus.reads.len(), bus.pauses)
    }

    #[test]
    fn a_clear_first_read_is_final() {
        assert_eq!(run(&[Some(0)]), (Some(0), 0, vec![]));
    }

    #[test]
    fn a_failed_first_read_is_not_retried() {
        assert_eq!(run(&[None]), (None, 0, vec![]));
    }

    #[test]
    fn a_non_zero_read_is_confirmed_by_the_second() {
        assert_eq!(run(&[Some(1), Some(1)]), (Some(1), 0, vec![CONFIRM_MS]));
        // The second value wins even when it is another error.
        assert_eq!(run(&[Some(1), Some(4)]), (Some(4), 0, vec![CONFIRM_MS]));
    }

    #[test]
    fn a_non_zero_read_then_clear_keeps_nothing() {
        let (v, left, pauses) = run(&[Some(0x07), Some(0)]);
        assert_eq!((v, left, pauses), (Some(0), 0, vec![CONFIRM_MS]));
        assert_eq!(judge(v, false), Outcome::Done);
    }

    #[test]
    fn a_non_zero_read_then_failure_fails_the_read() {
        assert_eq!(run(&[Some(1), None]), (None, 0, vec![CONFIRM_MS]));
    }
}
