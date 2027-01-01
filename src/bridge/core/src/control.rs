//! Amplifier supervision. The USB side publishes level state (bus, volume, rate...) and the
//! amplifier task asks `Supervisor::next` what to do until the amplifier matches it, so a
//! burst of host requests is never lost, only coalesced.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::amp::{
    BOOSTER_REST_MS, CONFIRM_MS, MUTE_RAMP_MS, Op, RELOCK_MS, SETTLE_MS, SETTLE_TOTAL_MS,
    SETTLING_ERRORS, START, STOP, STOP_AFTER_CUT,
};
use crate::indicator::AmpState;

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
    /// Level of the amplifier's error line, pulled up by the amplifier board and down by the
    /// bridge: low without an amplifier supply too, and always when it is not wired.
    pub error_low: bool,
    /// The bridge is to be restarted, which stops the amplifier for good.
    pub restart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Run one step of `amp::START`. One step per pass, so that the task heartbeat moves
    /// between the delays.
    Start {
        step: u8,
    },
    /// Run one step of `amp::STOP`.
    Stop {
        step: u8,
    },
    /// Look for an amplifier with every line low and no clock.
    Detect,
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
    /// The same reads as `Check`, asked for by the error line.
    LineCheck {
        volume: i16,
        mute: bool,
    },
    /// Nothing to run: report `Outcome::ErrorLine`, which cuts the lines.
    Cut,
    /// Nothing to do before this many milliseconds, or before the USB side signals.
    Wait(u32),
    /// The control lines are off, the bridge may restart.
    Restart,
}

impl Action {
    /// The step of the supply sequence this action runs.
    pub fn op(self) -> Option<Op> {
        match self {
            Action::Start { step } => START.get(usize::from(step)).copied(),
            Action::Stop { step } => STOP.get(usize::from(step)).copied(),
            _ => None,
        }
    }

    pub fn is_last_step(self) -> bool {
        match self {
            Action::Start { step } => usize::from(step) + 1 == START.len(),
            Action::Stop { step } => usize::from(step) + 1 == STOP.len(),
            _ => false,
        }
    }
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
    /// The amplifier reports only the PLL error, which its clocks may still clear.
    Settling,
    /// The I2S feeder did not take the new divider in time: the clock has not moved.
    NotApplied,
    /// The same, and the transfer that mutes the amplifier had failed before it.
    NotAppliedFailed,
    /// The error line fell where `Supervisor::cuts` says it cuts: the action was abandoned.
    ErrorLine,
}

/// Outcome of a rate change whose divider was not taken, from how its mute went. A plain
/// `Failed` would say that the clock has moved, and the change would never be tried again.
pub fn not_applied(mute: Outcome) -> Outcome {
    match mute {
        Outcome::Failed => Outcome::NotAppliedFailed,
        _ => Outcome::NotApplied,
    }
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

/// The bus side of a check.
#[allow(
    async_fn_in_trait,
    reason = "implemented by the firmware's one bus type"
)]
pub trait ErrorBus {
    /// One transfer of a register; `None` when it failed.
    async fn read_reg(&mut self, reg: u8) -> Option<u8>;
    async fn pause_ms(&mut self, ms: u32);
}

/// Kept apart from `ErrorBus` so that a check cannot write.
#[allow(
    async_fn_in_trait,
    reason = "implemented by the firmware's one bus type"
)]
pub trait RegisterBus: ErrorBus {
    /// One transfer; after a `false` the register may hold either value.
    async fn write_reg(&mut self, reg: u8, val: u8) -> bool;
    /// A monotonic clock, so that a command can bound its own duration.
    fn now_ms(&self) -> u64;
    /// The stream the amplifier plays, `None` when there is none.
    fn stream(&self) -> Option<Stream>;
}

/// Two equal values mean that the same stream played without a gap in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stream {
    pub rate: u32,
    /// Stops and underruns so far.
    pub breaks: u32,
}

/// Reads `reg`; a value that `is_bad` is read again in a new transfer and only the second
/// value counts, since a read can come back acknowledged but corrupted with the I2S clocks
/// running. A failed second transfer fails the read.
async fn confirmed<B: ErrorBus>(bus: &mut B, reg: u8, is_bad: impl Fn(u8) -> bool) -> Option<u8> {
    let first = bus.read_reg(reg).await?;
    if !is_bad(first) {
        return Some(first);
    }
    bus.pause_ms(CONFIRM_MS).await;
    bus.read_reg(reg).await
}

/// Reads an error register, a non-zero value confirmed as a check does.
pub async fn read_errors<B: ErrorBus>(bus: &mut B, reg: u8) -> Option<u8> {
    confirmed(bus, reg, |v| v != 0).await
}

/// One check: the error register (when the amp has one), then the registers the amplifier
/// must still hold. Each value that looks wrong is confirmed by a second read.
pub async fn check<B: ErrorBus>(
    bus: &mut B,
    error_reg: Option<u8>,
    expected: &[(u8, u8)],
) -> Outcome {
    let error = match error_reg {
        Some(reg) => match read_errors(bus, reg).await {
            Some(v) => Some(v),
            None => return Outcome::Failed,
        },
        None => None,
    };
    let mut mismatch = false;
    for &(reg, want) in expected {
        match confirmed(bus, reg, |v| v != want).await {
            Some(v) => mismatch |= v != want,
            None => return Outcome::Failed,
        }
    }
    judge(error, mismatch)
}

/// Upper bound of a wait, so the task heartbeat the watchdog looks at keeps moving.
pub const WAIT_MAX_MS: u32 = 100;
pub const CHECK_MS: u64 = 300;
/// Shortest time between two checks asked for by the error line: a line that falls at each
/// check would otherwise hold back the volume changes and the serial commands.
pub const LINE_CHECK_GAP_MS: u64 = 50;
/// Consecutive failed checks before the amplifier is dropped. On a long or loose I2C wiring
/// some checks still fail after the retry (rate in `docs/hardware/audio.md`, "USB to I2S
/// bridge"); dropping the amplifier mutes and power-cycles it, an audible gap, while the
/// next check usually passes. Three in a row is about a second at `CHECK_MS`.
pub const CHECK_FAILS_MAX: u8 = 3;
/// Time between two `Detect` while no amplifier answers.
pub const DETECT_MS: u64 = 500;
/// High readings in a row before an error line taken for unwired is believed. Such an input
/// floats on its pull-down: noise read once as a wired line would cut a sound amplifier.
pub const LINE_WIRED_READS: u8 = 3;
/// Shortest time between two of these readings. The firmware polls the line at this pace: two
/// passes closer together would count the same level twice.
pub const LINE_READ_GAP_MS: u64 = 10;
pub const BACKOFF_MIN_MS: u32 = 250;
pub const BACKOFF_MAX_MS: u32 = 8000;
/// Time without a cut since the power-up before the backoff starts again from the shortest
/// one. Longer than `SETTLE_MS`, so that a line falling each time just after the settling
/// window does not restart the amplifier at the shortest backoff for ever.
pub const BACKOFF_RESET_MS: u64 = 30_000;

/// Where the amplifier is in the supply sequences, with the step to run next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Supply {
    Off,
    Starting(u8),
    /// The I2C bus may be used in this state only, `Detect` apart.
    On,
    Stopping(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Supervisor {
    supply: Supply,
    /// The last probe or transfer that counted got no answer.
    missing: bool,
    /// The amplifier answered while the error line was low: the line is not wired and its
    /// level means nothing, until it reads high `LINE_WIRED_READS` times in a row.
    line_unused: bool,
    high_reads: u8,
    high_read_at: u64,
    detect_at: u64,
    /// The feeder has just refused a rate change: one other action goes first, or a feeder
    /// stuck for good would hold back the checks and the stop of the amplifier.
    retime_refused: bool,
    /// The error line fell and no check has looked at the registers since.
    fell: bool,
    /// The registers were checked since the last power-up with the line low.
    line_checked: bool,
    /// Before then a fall of the error line does not ask for another check.
    line_check_at: u64,
    found: bool,
    powered: bool,
    rate: u32,
    out: Option<(i16, bool)>,
    fault: bool,
    /// No check has passed since the last power-up.
    fresh: bool,
    backoff: u32,
    /// Last power-up: `BACKOFF_RESET_MS` is counted from there.
    up_at: u64,
    retry_at: u64,
    check_at: u64,
    check_fails: u8,
    /// Until then a `Settling` check is re-checked instead of making a fault.
    settle_until: u64,
    /// Last power-up or clean check: the total time in `Settling` is counted from there.
    ok_at: u64,
}

impl Supervisor {
    /// `rate` is the one the I2S clock starts at. The times given to the other methods count
    /// from the boot of the chip: after a watchdog reset all the lines fall together, without
    /// `STOP`, and only this first delay gives the supply its rest.
    pub const fn new(rate: u32) -> Supervisor {
        Supervisor {
            supply: Supply::Off,
            missing: false,
            line_unused: false,
            high_reads: 0,
            high_read_at: 0,
            detect_at: 0,
            retime_refused: false,
            fell: false,
            line_checked: false,
            line_check_at: 0,
            found: false,
            powered: false,
            rate,
            out: None,
            fault: false,
            fresh: false,
            backoff: BACKOFF_MIN_MS,
            up_at: 0,
            retry_at: BOOSTER_REST_MS as u64,
            check_at: 0,
            check_fails: 0,
            settle_until: 0,
            ok_at: 0,
        }
    }

    pub fn found(&self) -> bool {
        self.found
    }

    pub fn powered(&self) -> bool {
        self.powered
    }

    /// The error line carries nothing on this wiring.
    pub fn line_unused(&self) -> bool {
        self.line_unused
    }

    /// Checks failed in a row, below `CHECK_FAILS_MAX`.
    pub fn check_fails(&self) -> u8 {
        self.check_fails
    }

    /// Set by an error the amplifier reports, or by a reset it cannot recover from;
    /// cleared by the next clean check, or once the amplifier is off without a host.
    pub fn fault(&self) -> bool {
        self.fault
    }

    pub fn state(&self) -> AmpState {
        if self.fault {
            AmpState::Fault
        } else if self.missing {
            AmpState::Missing
        } else if self.found {
            AmpState::Ok
        } else {
            AmpState::Off
        }
    }

    /// The PLL error may still be set, so the error line alone proves nothing.
    fn settling(&self, now: u64) -> bool {
        now < self.settle_until && now < self.ok_at + u64::from(SETTLE_TOTAL_MS)
    }

    /// True when a fall of the error line during `action` must abandon it and cut the lines.
    /// Moving the clock unlocks the amplifier's PLL, so a rate change is judged afterwards.
    pub fn cuts(&self, action: Action, now: u64) -> bool {
        self.powered
            && !self.line_unused
            && !self.settling(now)
            && !matches!(action, Action::Retime { .. })
    }

    /// The error line fell and `cuts` said no: the registers are to be checked at once.
    pub fn error_fell(&mut self) {
        self.fell = true;
        self.high_reads = 0;
    }

    /// Whether the error line is to be taken as low.
    fn read_line(&mut self, low: bool, now: u64) -> bool {
        if low || !self.line_unused {
            self.high_reads = 0;
            return low;
        }
        if now >= self.high_read_at {
            self.high_reads += 1;
            self.high_read_at = now + LINE_READ_GAP_MS;
        }
        self.line_unused = self.high_reads < LINE_WIRED_READS;
        self.line_unused
    }

    pub fn next(&mut self, w: &Wanted, now: u64) -> Action {
        if w.restart && self.supply == Supply::Off {
            return Action::Restart;
        }
        // The stop of a detached host. A rate change would use I2C after its first step.
        let mut wanted = if w.restart {
            Wanted {
                bus: false,
                rate: self.rate,
                ..*w
            }
        } else {
            *w
        };
        wanted.error_low = self.read_line(w.error_low, now);
        let w = &wanted;
        if w.error_low && self.cuts(Action::Cut, now) {
            return Action::Cut;
        }
        let retime = Action::Retime { rate: w.rate };
        if w.rate == self.rate {
            return self.converge(w, now);
        }
        if !self.retime_refused {
            return retime;
        }
        // Muted at the old rate, as the refused change left it.
        let w = match self.out {
            Some((volume, mute)) => Wanted { volume, mute, ..*w },
            None => *w,
        };
        match self.converge(&w, now) {
            Action::Wait(_) => retime,
            a => a,
        }
    }

    /// `next` once the error line and the rate have had their say.
    fn converge(&mut self, w: &Wanted, now: u64) -> Action {
        match self.supply {
            Supply::Off if !w.bus => {
                // Nothing is going to be tried again without a host.
                self.missing = false;
                self.fault = false;
                return Action::Wait(WAIT_MAX_MS);
            }
            Supply::Off if now < self.retry_at => {
                // Disabled, the amplifier releases its error line: low, it has no supply.
                if w.error_low && !self.line_unused {
                    self.lost_supply();
                }
                return wait(self.retry_at - now);
            }
            Supply::Off if w.error_low && now < self.detect_at => {
                return wait(self.detect_at - now);
            }
            Supply::Off if w.error_low => return Action::Detect,
            Supply::Off => return Action::Start { step: 0 },
            Supply::Starting(step) if w.bus => return Action::Start { step },
            Supply::Stopping(step) => return Action::Stop { step },
            Supply::On if w.bus || self.powered => {}
            Supply::Starting(_) | Supply::On => return Action::Stop { step: 0 },
        }
        if !self.found {
            return Action::Probe;
        }
        if !self.powered {
            return Action::PowerUp { volume: w.volume };
        }
        if !w.bus {
            return Action::PowerDown;
        }
        let error_low = w.error_low && !self.line_unused;
        let asked = self.fell || (error_low && !self.line_checked);
        if let Some((volume, mute)) = self.out
            && asked
            && now >= self.line_check_at
        {
            return Action::LineCheck { volume, mute };
        }
        let (volume, mute) = (w.volume, w.mute || !w.playing);
        if self.out != Some((volume, mute)) {
            return Action::Output { volume, mute };
        }
        let due = if asked {
            self.check_at.min(self.line_check_at)
        } else {
            self.check_at
        };
        if now < due {
            return wait(due - now);
        }
        if error_low || self.fell {
            Action::LineCheck { volume, mute }
        } else {
            Action::Check { volume, mute }
        }
    }

    /// Records how `action` went. True when the firmware must drive the amplifier safe
    /// through its control lines (mute, then disable) before anything else, without I2C.
    pub fn report(&mut self, action: Action, outcome: Outcome, now: u64) -> bool {
        self.retime_refused = matches!(outcome, Outcome::NotApplied | Outcome::NotAppliedFailed);
        if let Action::Retime { rate } = action {
            // The clock has moved even when the amplifier did not answer. When it has not,
            // the rate stays as it was so that the next pass runs the handshake again.
            if !self.retime_refused {
                self.rate = rate;
                self.settle_until = now + u64::from(SETTLE_MS);
            }
            if let Some((v, _)) = self.out {
                self.out = Some((v, true));
            }
        }
        if let Action::LineCheck { .. } = action {
            self.fell = false;
            self.line_checked = true;
            self.line_check_at = now + LINE_CHECK_GAP_MS;
        }
        let is_check = matches!(action, Action::Check { .. } | Action::LineCheck { .. });
        match (action, outcome) {
            (_, Outcome::NotApplied) => false,
            (_, Outcome::ErrorLine) => {
                self.fault = true;
                self.forget(now, STOP_AFTER_CUT as u8);
                true
            }
            (Action::Wait(_) | Action::Cut | Action::Restart, _) => false,
            // Not a failed attempt: nothing was raised, so the backoff does not grow.
            (Action::Detect, Outcome::Failed) => {
                self.lost_supply();
                self.detect_at = now + DETECT_MS;
                false
            }
            (Action::Detect, _) => {
                self.line_unused = true;
                self.supply = Supply::Starting(0);
                false
            }
            (Action::Start { step }, _) => {
                self.supply = if action.is_last_step() {
                    Supply::On
                } else {
                    Supply::Starting(step + 1)
                };
                false
            }
            (Action::Stop { step }, _) => {
                self.found = false;
                self.supply = if action.is_last_step() {
                    Supply::Off
                } else {
                    Supply::Stopping(step + 1)
                };
                false
            }
            // Its registers are back to unmuted, 0 dB: the power-up that follows at once
            // begins by holding the mute line.
            (_, Outcome::Reset) if is_check && !self.fresh => {
                self.powered = false;
                self.out = None;
                false
            }
            (_, Outcome::Settling) if is_check && self.settling(now) => {
                self.check_at = now + CHECK_MS;
                false
            }
            (_, Outcome::Reset | Outcome::Fault | Outcome::Settling) if is_check => {
                self.fault = true;
                self.forget(now, STOP_AFTER_CUT as u8);
                true
            }
            (Action::Check { .. }, Outcome::Failed) if self.check_fails + 1 < CHECK_FAILS_MAX => {
                self.check_fails += 1;
                self.check_at = now + CHECK_MS;
                false
            }
            (Action::Probe, Outcome::Failed) => {
                self.missing = true;
                self.forget(now, 0);
                false
            }
            (_, Outcome::Failed | Outcome::NotAppliedFailed) => {
                self.missing = true;
                self.forget(now, STOP_AFTER_CUT as u8);
                true
            }
            (Action::Probe, _) => {
                self.found = true;
                self.missing = false;
                false
            }
            (Action::PowerUp { volume }, _) => {
                self.powered = true;
                self.out = Some((volume, true));
                self.fresh = true;
                self.check_fails = 0;
                self.ok_at = now;
                self.up_at = now;
                self.check_at = now + CHECK_MS;
                self.settle_until = now + u64::from(SETTLE_MS);
                self.fell = false;
                self.line_checked = false;
                false
            }
            (Action::PowerDown, _) => {
                self.found = false;
                self.powered = false;
                self.out = None;
                self.supply = Supply::Stopping(0);
                false
            }
            (Action::Output { volume, mute }, _) => {
                self.out = Some((volume, mute));
                false
            }
            // Clean registers behind a low line prove nothing: the fault and the backoff
            // stay, or a line stuck low would restart the amplifier at the shortest one.
            (Action::LineCheck { .. }, _) => {
                self.check_fails = 0;
                self.check_at = now + CHECK_MS;
                false
            }
            (Action::Check { .. }, _) => {
                self.check_fails = 0;
                self.fault = false;
                self.fresh = false;
                self.ok_at = now;
                if now >= self.up_at + BACKOFF_RESET_MS {
                    self.backoff = BACKOFF_MIN_MS;
                }
                self.check_at = now + CHECK_MS;
                false
            }
            (Action::Retime { .. }, _) => false,
        }
    }

    fn lost_supply(&mut self) {
        self.missing = true;
        self.fault = false;
    }

    /// Drops the amplifier; `STOP` runs from `stop_step` and the backoff alongside it.
    fn forget(&mut self, now: u64, stop_step: u8) {
        self.supply = Supply::Stopping(stop_step);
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
    /// Let the amplifier's mute line fall, the digital mute being down.
    HoldMute,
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
    let amp = [Step::Mute, Step::WaitMs(MUTE_RAMP_MS), Step::HoldMute];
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
    use crate::amp::{Amp, Line, Lines, Seq};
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
            error_low: false,
            restart: false,
        }
    }

    /// Amplifier with registers, driven the way the firmware does.
    struct FakeAmp {
        amp: Amp,
        lines: Lines,
        regs: Vec<(u8, u8)>,
        error: u8,
        fail_writes: bool,
        log: Vec<Action>,
    }

    impl FakeAmp {
        fn new() -> FakeAmp {
            FakeAmp::of(Amp::Ma12070p)
        }

        fn of(amp: Amp) -> FakeAmp {
            FakeAmp {
                amp,
                lines: Lines::SAFE,
                regs: Vec::new(),
                error: 0,
                fail_writes: false,
                log: Vec::new(),
            }
        }

        fn write(&mut self, seq: &Seq) -> Outcome {
            for op in seq.as_slice() {
                match *op {
                    Op::Set(line, on) => self.lines.set(line, on),
                    Op::Write(..) if self.fail_writes => return Outcome::Failed,
                    Op::Write(r, v) => {
                        self.regs.retain(|x| x.0 != r);
                        self.regs.push((r, v));
                    }
                    Op::DelayMs(_) => {}
                }
            }
            Outcome::Done
        }

        fn run(&mut self, a: Action) -> Outcome {
            self.log.push(a);
            let amp = self.amp;
            let i2c = !matches!(
                a,
                Action::Start { .. }
                    | Action::Stop { .. }
                    | Action::Wait(_)
                    | Action::Cut
                    | Action::Restart
                    | Action::Detect
            );
            // A rate change without an amplifier moves the clock only.
            if i2c && !matches!(a, Action::Retime { .. }) {
                let l = self.lines;
                assert!(l.booster && l.enable && l.clocks, "{a:?}");
            }
            match a {
                Action::Start { .. } | Action::Stop { .. } => {
                    let op = a.op().unwrap();
                    if let Op::Set(line, on) = op {
                        self.lines.set(line, on);
                    }
                    if !self.lines.enable {
                        self.regs.clear();
                    }
                    Outcome::Done
                }
                Action::Cut => Outcome::ErrorLine,
                Action::Detect => {
                    assert_eq!(self.lines, Lines::SAFE);
                    Outcome::Done
                }
                Action::Probe | Action::Wait(_) | Action::Restart => Outcome::Done,
                Action::PowerUp { volume } => self.write(&amp.power_up(volume)),
                Action::PowerDown => self.write(&amp.power_down()),
                Action::Output { volume, mute } => self.write(&amp.output(volume, mute)),
                Action::Retime { .. } if !self.lines.enable => Outcome::Done,
                Action::Retime { .. } => self.write(&amp.output(volume::MIN, true)),
                Action::Check { volume, mute } | Action::LineCheck { volume, mute } => {
                    let exp = amp.expected(volume, mute);
                    let mismatch = exp.as_slice().iter().any(|e| !self.regs.contains(e));
                    judge(Some(self.error), mismatch)
                }
            }
        }

        /// Reports `outcome` and drives the lines safe when told to.
        fn report(&mut self, s: &mut Supervisor, a: Action, outcome: Outcome, now: u64) -> bool {
            let cut = s.report(a, outcome, now);
            if cut {
                self.lines.set(Line::Mute, true);
                self.lines.set(Line::Enable, false);
                self.lines.set(Line::Clocks, false);
            }
            cut
        }

        fn muted(&self) -> bool {
            self.regs.contains(&(0x36, 0x81))
        }
    }

    /// Runs the actions due, the clock moving with their waits, until the amplifier plays
    /// what is wanted; returns once only a wait or a periodic check is left.
    fn settle(s: &mut Supervisor, amp: &mut FakeAmp, w: &Wanted, mut now: u64) -> u64 {
        loop {
            match s.next(w, now) {
                Action::Wait(ms) if w.bus && !s.found() => now += u64::from(ms),
                Action::Wait(_) | Action::Check { .. } => return now,
                a => {
                    let o = amp.run(a);
                    now += duration(a);
                    amp.report(s, a, o, now);
                }
            }
        }
    }

    /// What the delays of the action last, transfers left out.
    fn duration(a: Action) -> u64 {
        let amp = Amp::Ma12070p;
        let seq = match a {
            Action::PowerUp { volume } => amp.power_up(volume),
            Action::PowerDown => amp.power_down(),
            Action::Output { volume, mute } => amp.output(volume, mute),
            Action::Retime { .. } => return u64::from(MUTE_RAMP_MS + RELOCK_MS),
            _ => {
                return match a.op() {
                    Some(Op::DelayMs(ms)) => u64::from(ms),
                    _ => 0,
                };
            }
        };
        let delays = seq.as_slice().iter().map(|op| match *op {
            Op::DelayMs(ms) => u64::from(ms),
            _ => 0,
        });
        delays.sum()
    }

    const START_MS: u64 = 300;
    const STOP_MS: u64 = 430;
    const CUT_STOP_MS: u64 = 400;
    const REST_MS: u64 = 200;

    /// A supervisor past its start sequence, whose lines the test does not follow.
    fn started() -> Supervisor {
        let mut s = Supervisor::new(R);
        while s.supply != Supply::On {
            let a = s.next(&wanted(), REST_MS);
            s.report(a, Outcome::Done, REST_MS);
        }
        s
    }

    fn restarting(w: Wanted) -> Wanted {
        Wanted { restart: true, ..w }
    }

    /// Restarts from the state `s` is in and returns the actions up to the restart, checked:
    /// no wait, the whole end of `STOP`, no I2C after its first step, no step longer than
    /// the booster rest, so the heartbeat keeps moving.
    fn restart(mut s: Supervisor, amp: &mut FakeAmp, w: Wanted, mut now: u64) -> Vec<Action> {
        let w = restarting(w);
        let resume = match s.supply {
            Supply::Stopping(step) => Some(step),
            _ => None,
        };
        let off = s.supply == Supply::Off;
        let mut done = Vec::new();
        let mut cut = false;
        loop {
            let a = s.next(&w, now);
            done.push(a);
            if a == Action::Restart {
                break;
            }
            assert!(!matches!(a, Action::Wait(_)), "{done:?}");
            assert!(duration(a) <= REST_MS, "{a:?}");
            assert!(done.len() <= STOP.len() + 1, "{done:?}");
            let o = amp.run(a);
            now += duration(a);
            cut |= amp.report(&mut s, a, o, now);
        }
        assert!(!amp.lines.enable && !amp.lines.booster, "{done:?}");
        let stops: Vec<_> = done
            .iter()
            .skip_while(|a| !matches!(a, Action::Stop { .. }))
            .filter(|&&a| a != Action::Restart)
            .collect();
        assert_eq!(stops.is_empty(), off, "{done:?}");
        for (i, a) in stops.iter().rev().enumerate() {
            let step = (STOP.len() - 1 - i) as u8;
            assert_eq!(**a, Action::Stop { step }, "{done:?}");
        }
        if let Some(step) = resume {
            assert_eq!(done[0], Action::Stop { step }, "{done:?}");
        } else if !off && !cut {
            assert!(stops.len() == STOP.len(), "{done:?}");
        }
        done
    }

    fn twin(amp: &FakeAmp) -> FakeAmp {
        FakeAmp {
            lines: amp.lines,
            regs: amp.regs.clone(),
            ..FakeAmp::new()
        }
    }

    #[test]
    fn a_restart_stops_the_amplifier_from_every_state() {
        let w = wanted();
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        assert_eq!(restart(s, &mut amp, w, 0), [Action::Restart]);
        // Every point of the start, probe, power-up and playing.
        let mut now = 0;
        loop {
            let a = s.next(&w, now);
            match a {
                // The amp is given time to answer.
                Action::Wait(ms) if !s.found() => {
                    now += u64::from(ms);
                    continue;
                }
                Action::Wait(_) | Action::Check { .. } => break,
                _ => {}
            }
            let o = amp.run(a);
            now += duration(a);
            amp.report(&mut s, a, o, now);
            restart(s, &mut twin(&amp), w, now);
        }
        assert!(s.powered());
        let done = restart(s, &mut amp, w, now);
        assert_eq!(done[0], Action::PowerDown);
        assert_eq!(done.len(), STOP.len() + 2);
    }

    #[test]
    fn a_restart_finishes_a_stop_under_way_and_skips_a_rate_change() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let mut now = settle(&mut s, &mut amp, &w, 0);
        let done = restart(s, &mut twin(&amp), Wanted { rate: 44_100, ..w }, now);
        assert!(!done.iter().any(|a| matches!(a, Action::Retime { .. })));
        w.bus = false;
        loop {
            let a = s.next(&w, now);
            if matches!(a, Action::Wait(_)) {
                break;
            }
            let o = amp.run(a);
            now += duration(a);
            amp.report(&mut s, a, o, now);
            // The host coming back does not turn the restart into a start.
            restart(s, &mut twin(&amp), wanted(), now);
        }
        assert_eq!(s.supply, Supply::Off);
    }

    #[test]
    fn a_restart_is_not_held_by_a_failed_amplifier() {
        let mut s = started();
        let mut amp = FakeAmp::new();
        amp.lines.set(Line::Booster, true);
        amp.lines.set(Line::Enable, true);
        // No amplifier answers: the lines stop, then the next attempt is far off.
        let a = s.next(&wanted(), REST_MS);
        assert_eq!(a, Action::Probe);
        amp.report(&mut s, a, Outcome::Failed, REST_MS);
        restart(s, &mut amp, wanted(), REST_MS);
        let mut now = REST_MS;
        while s.supply != Supply::Off {
            let a = s.next(&wanted(), now);
            s.report(a, Outcome::Done, now);
        }
        assert!(matches!(s.next(&wanted(), now), Action::Wait(_)));
        now += 1;
        assert_eq!(s.next(&restarting(wanted()), now), Action::Restart);

        // The error line cuts a powered amplifier, restart asked or not.
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let now = settle(&mut s, &mut amp, &wanted(), 0) + u64::from(SETTLE_TOTAL_MS);
        let w = Wanted {
            error_low: true,
            ..wanted()
        };
        let a = s.next(&restarting(w), now);
        assert_eq!(a, Action::Cut);
        let o = amp.run(a);
        assert!(amp.report(&mut s, a, o, now));
        let done = restart(s, &mut amp, wanted(), now);
        let step = STOP_AFTER_CUT as u8;
        assert_eq!(done.first(), Some(&Action::Stop { step }));
        assert_eq!(done.last(), Some(&Action::Restart));

        // The registers cannot be muted: the lines do it, and the stop goes on from there.
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let now = settle(&mut s, &mut amp, &wanted(), 0);
        amp.fail_writes = true;
        let done = restart(s, &mut amp, wanted(), now);
        assert_eq!(done[..2], [Action::PowerDown, Action::Stop { step }]);

        // An error line that does not cut yet leaves the orderly stop.
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let now = settle(&mut s, &mut amp, &wanted(), 0);
        assert!(s.powered() && !s.cuts(Action::Cut, now));
        let done = restart(s, &mut amp, w, now);
        assert_eq!(done[0], Action::PowerDown);
        assert_eq!(done.len(), STOP.len() + 2);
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
        assert_eq!(s.next(&w, now + STOP_MS), Action::Wait(WAIT_MAX_MS));
        assert_eq!(amp.lines, Lines::SAFE);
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
        assert_eq!(s.next(&w, REST_MS), Action::Start { step: 0 });
    }

    #[test]
    fn the_first_start_leaves_the_supply_its_rest() {
        let mut s = Supervisor::new(R);
        let w = wanted();
        assert_eq!(s.next(&w, 0), Action::Wait(WAIT_MAX_MS));
        assert_eq!(s.next(&w, REST_MS - 1), Action::Wait(1));
        assert_eq!(s.next(&w, REST_MS), Action::Start { step: 0 });
        assert_eq!(STOP.last(), Some(&Op::DelayMs(REST_MS as u16)));
        // The clock still follows the host in the meantime.
        let mut w = w;
        w.rate = 44_100;
        assert_eq!(s.next(&w, 0), Action::Retime { rate: 44_100 });
    }

    #[test]
    fn failed_retime_drives_the_amp_safe() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        w.rate = 96_000;
        let a = Action::Retime { rate: 96_000 };
        assert!(amp.report(&mut s, a, Outcome::Failed, now));
        assert!(!s.found());
        assert_eq!(s.state(), AmpState::Missing);
        // The rest the supply needs is longer than the shortest backoff.
        const { assert!(CUT_STOP_MS > BACKOFF_MIN_MS as u64) };
        amp.log.clear();
        settle(&mut s, &mut amp, &w, now);
        assert_eq!(
            amp.log[..2],
            [Action::Stop { step: 4 }, Action::Stop { step: 5 }]
        );
        assert!(s.powered());
    }

    #[test]
    fn a_refused_retime_does_not_hide_a_failed_mute() {
        assert_eq!(not_applied(Outcome::Done), Outcome::NotApplied);
        assert_eq!(not_applied(Outcome::Failed), Outcome::NotAppliedFailed);
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let mut now = settle(&mut s, &mut amp, &w, 0);
        w.rate = 96_000;
        let retime = Action::Retime { rate: 96_000 };
        assert_eq!(s.next(&w, now), retime);
        assert!(
            amp.report(&mut s, retime, Outcome::NotAppliedFailed, now),
            "the lines are to be made safe"
        );
        assert_eq!(s.state(), AmpState::Missing);
        assert!(!s.powered());
        // The stop goes on although the feeder stays stuck, and the change is not forgotten.
        let mut stops = Vec::new();
        while stops.len() < STOP.len() - STOP_AFTER_CUT {
            match s.next(&w, now) {
                a @ Action::Stop { step } => {
                    stops.push(usize::from(step));
                    now += duration(a);
                    assert!(!s.report(a, Outcome::Done, now));
                }
                a => {
                    assert_eq!(a, retime);
                    assert!(!s.report(a, Outcome::NotApplied, now));
                }
            }
        }
        assert_eq!(stops, (STOP_AFTER_CUT..STOP.len()).collect::<Vec<_>>());
        assert_eq!(s.next(&w, now), retime);
        assert!(!s.report(retime, Outcome::Done, now));
        assert_ne!(s.next(&w, now), retime);
    }

    #[test]
    fn absent_amp_is_probed_with_growing_backoff() {
        let mut s = started();
        let w = wanted();
        let mut now = 0;
        let mut gaps = Vec::new();
        for _ in 0..8 {
            assert_eq!(s.next(&w, now), Action::Probe);
            assert!(!s.report(Action::Probe, Outcome::Failed, now));
            assert_eq!(s.state(), AmpState::Missing);
            let failed = now;
            loop {
                match s.next(&w, now) {
                    Action::Probe => break,
                    Action::Wait(ms) => {
                        assert!(ms > 0 && ms <= WAIT_MAX_MS);
                        now += u64::from(ms);
                    }
                    a => {
                        now += duration(a);
                        assert!(!s.report(a, Outcome::Done, now));
                    }
                }
            }
            gaps.push(now - failed);
        }
        // The stop sequence runs during the backoff, the start sequence after both.
        let gap = |backoff: u64| backoff.max(STOP_MS) + START_MS;
        assert_eq!(gaps[..6], [250, 500, 1000, 2000, 4000, 8000].map(gap));
        assert_eq!(gaps[7], gap(8000));
    }

    #[test]
    fn only_a_long_clean_run_resets_the_backoff() {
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
        assert!(!due_check(&mut s, &w, now + CHECK_MS, Outcome::Done));
        assert_eq!(s.backoff, 1000, "nor does one check");
        let end = s.up_at + BACKOFF_RESET_MS;
        assert!(!due_check(&mut s, &w, end - 2 * CHECK_MS, Outcome::Failed));
        assert!(!due_check(&mut s, &w, end - 1, Outcome::Done));
        assert_eq!(s.backoff, 1000);
        // The failed check above was tolerated: the time still counts from the power-up.
        assert!(!due_check(&mut s, &w, end + CHECK_MS, Outcome::Done));
        assert_eq!(s.backoff, BACKOFF_MIN_MS);
    }

    #[test]
    fn a_new_power_up_counts_the_clean_run_again() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        assert!(!s.report(Action::Probe, Outcome::Failed, 0));
        let backoff = s.backoff;
        assert!(backoff > BACKOFF_MIN_MS);
        let now = settle(&mut s, &mut amp, &w, 0) + CHECK_MS;
        assert!(!due_check(&mut s, &w, now, Outcome::Done));
        let end = s.up_at + BACKOFF_RESET_MS;
        assert!(!due_check(&mut s, &w, end - CHECK_MS, Outcome::Reset));
        settle(&mut s, &mut amp, &w, end - CHECK_MS);
        assert!(!due_check(&mut s, &w, end + CHECK_MS, Outcome::Done));
        assert_eq!(s.backoff, backoff);
        let end = s.up_at + BACKOFF_RESET_MS;
        assert!(!due_check(&mut s, &w, end, Outcome::Done));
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
            for n in 0..fails {
                assert!(!due_check(&mut s, &w, now, Outcome::Failed));
                assert!(s.powered());
                assert_eq!(s.check_fails(), n + 1);
                now += CHECK_MS;
            }
            assert!(!due_check(&mut s, &w, now, Outcome::Done));
            assert!(s.powered());
            assert_eq!(s.check_fails(), 0);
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
        assert_eq!(s.check_fails(), 0);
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
        assert!(!s.report(a, Outcome::Reset, now));
        assert!(s.found() && !s.fault());
        // A reset amp may play loud: what follows at once first holds the mute line, and
        // does not toggle the enable line without the delays of the stop sequence.
        let a = s.next(&w, now);
        assert_eq!(a, Action::PowerUp { volume: w.volume });
        let up = Amp::Ma12070p.power_up(w.volume);
        assert_eq!(up.as_slice()[0], Op::Set(Line::Mute, true));
        assert_eq!(amp.run(a), Outcome::Done);
        assert!(amp.muted() && amp.lines.mute);
        s.report(a, Outcome::Done, now);
        settle(&mut s, &mut amp, &w, now);
        assert!(!amp.muted() && !amp.lines.mute);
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
        // The start sequence has enabled the amp: a failed power-up cuts it too.
        let mut s = started();
        assert!(!s.report(Action::Probe, Outcome::Done, 0));
        assert!(s.report(Action::PowerUp { volume: 0 }, Outcome::Failed, 0));
        let mut s = started();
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
        assert!(!amp.report(&mut s, Action::PowerDown, Outcome::Done, now));
        assert_eq!(s.next(&w, now), Action::Stop { step: 0 });
        amp.log.clear();
        let now = settle(&mut s, &mut amp, &w, now);
        assert_eq!(s.next(&w, now), Action::Wait(WAIT_MAX_MS));
        let stop = (0..STOP.len() as u8).map(|step| Action::Stop { step });
        assert_eq!(amp.log, stop.collect::<Vec<_>>());
    }

    #[test]
    fn handshake_mutes_before_the_clock_moves() {
        let steps: Vec<_> = handshake(true).collect();
        assert_eq!(
            steps,
            [
                Step::Mute,
                Step::WaitMs(MUTE_RAMP_MS),
                Step::HoldMute,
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
        assert_eq!(judge(Some(0x04), true), Outcome::Reset);
        // A confirmed flying-capacitor over-voltage is a real error.
        assert_eq!(judge(Some(0x01), false), Outcome::Fault);
        assert_eq!(judge(Some(0x05), false), Outcome::Fault);
        assert_eq!(judge(Some(0x06), false), Outcome::Fault);
        // An over-temperature warning stays a fault.
        assert_eq!(judge(Some(0x10), false), Outcome::Fault);
        assert_eq!(judge(Some(0x14), true), Outcome::Fault);
    }

    /// Runs the check due at `now` and reports it.
    fn check_due(s: &mut Supervisor, amp: &mut FakeAmp, w: &Wanted, now: u64) -> (Outcome, bool) {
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
        amp.error = 0x04;
        now += CHECK_MS;
        assert_eq!(
            check_due(&mut s, &mut amp, &w, now),
            (Outcome::Settling, false)
        );
        assert!(s.powered() && !s.fault());
        assert_eq!(s.next(&w, now), Action::Wait(WAIT_MAX_MS));
        now += CHECK_MS;
        assert_eq!(
            check_due(&mut s, &mut amp, &w, now),
            (Outcome::Settling, false)
        );
        amp.error = 0;
        now += CHECK_MS;
        assert_eq!(check_due(&mut s, &mut amp, &w, now), (Outcome::Done, false));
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
        assert_eq!(
            check_due(&mut s, &mut amp, &w, now),
            (Outcome::Settling, false)
        );
        let now = now + CHECK_MS;
        assert!(now >= start + u64::from(SETTLE_MS));
        assert_eq!(
            check_due(&mut s, &mut amp, &w, now),
            (Outcome::Settling, true)
        );
        assert!(s.fault() && !s.powered() && !s.found());
    }

    #[test]
    fn other_errors_fault_within_the_window() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0) + CHECK_MS;
        amp.error = 0x14;
        assert_eq!(check_due(&mut s, &mut amp, &w, now), (Outcome::Fault, true));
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
        assert_eq!(
            check_due(&mut s, &mut amp, &w, now),
            (Outcome::Settling, false)
        );
        // A rate change the feeder did not take leaves the window as it was.
        w.rate = R;
        let a = s.next(&w, now);
        assert!(!s.report(a, Outcome::NotApplied, now));
        w.rate = 44_100;
        let past = settle(&mut s, &mut amp, &w, late + u64::from(SETTLE_MS));
        assert_eq!(
            check_due(&mut s, &mut amp, &w, past),
            (Outcome::Settling, true)
        );
    }

    struct Script {
        reads: Vec<Option<u8>>,
        asked: Vec<u8>,
        pauses: Vec<u32>,
    }

    impl ErrorBus for Script {
        async fn read_reg(&mut self, reg: u8) -> Option<u8> {
            self.asked.push(reg);
            self.reads.remove(0)
        }
        async fn pause_ms(&mut self, ms: u32) {
            self.pauses.push(ms);
        }
    }

    /// Runs one check against a scripted bus; returns the outcome, the reads left unused,
    /// the registers asked for and the pauses.
    fn run(
        error_reg: Option<u8>,
        expected: &[(u8, u8)],
        reads: &[Option<u8>],
    ) -> (Outcome, usize, Vec<u8>, Vec<u32>) {
        let mut bus = Script {
            reads: reads.to_vec(),
            asked: vec![],
            pauses: vec![],
        };
        let o = {
            let mut fut = pin!(check(&mut bus, error_reg, expected));
            let mut cx = Context::from_waker(Waker::noop());
            let Poll::Ready(o) = fut.as_mut().poll(&mut cx) else {
                panic!("the scripted bus never waits");
            };
            o
        };
        (o, bus.reads.len(), bus.asked, bus.pauses)
    }

    const REGS: [(u8, u8); 2] = [(0x36, 0x01), (0x40, 0x18)];

    fn errors(reads: &[Option<u8>]) -> (Option<u8>, Vec<u8>, Vec<u32>) {
        let mut bus = Script {
            reads: reads.to_vec(),
            asked: vec![],
            pauses: vec![],
        };
        let v = {
            let mut fut = pin!(read_errors(&mut bus, 0x6D));
            let Poll::Ready(v) = fut.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
                panic!("the scripted bus never waits");
            };
            v
        };
        (v, bus.asked, bus.pauses)
    }

    #[test]
    fn a_non_zero_error_register_is_read_again() {
        assert_eq!(errors(&[Some(0)]), (Some(0), vec![0x6D], vec![]));
        assert_eq!(
            errors(&[Some(0x10), Some(0)]),
            (Some(0), vec![0x6D, 0x6D], vec![CONFIRM_MS])
        );
        assert_eq!(errors(&[Some(0x10), None]).0, None);
        assert_eq!(errors(&[None]), (None, vec![0x6D], vec![]));
    }

    #[test]
    fn a_clean_check_reads_each_register_once() {
        let r = run(Some(0x7C), &REGS, &[Some(0), Some(1), Some(0x18)]);
        assert_eq!(r, (Outcome::Done, 0, vec![0x7C, 0x36, 0x40], vec![]));
    }

    #[test]
    fn a_failed_first_read_is_not_retried() {
        assert_eq!(run(Some(0x7C), &REGS, &[None]).0, Outcome::Failed);
        let r = run(Some(0x7C), &REGS, &[Some(0), None]);
        assert_eq!((r.0, r.1, r.3), (Outcome::Failed, 0, vec![]));
    }

    #[test]
    fn a_non_zero_error_is_confirmed_by_the_second_read() {
        let r = run(Some(0x7C), &REGS, &[Some(1), Some(0), Some(1), Some(0x18)]);
        assert_eq!(
            r,
            (
                Outcome::Done,
                0,
                vec![0x7C, 0x7C, 0x36, 0x40],
                vec![CONFIRM_MS]
            )
        );
        // The second value wins even when it is another error.
        let r = run(Some(0x7C), &REGS, &[Some(1), Some(4), Some(1), Some(0x18)]);
        assert_eq!(r.0, Outcome::Settling);
        let r = run(Some(0x7C), &REGS, &[Some(1), Some(1), Some(1), Some(0x18)]);
        assert_eq!(r.0, Outcome::Fault);
    }

    #[test]
    fn a_non_zero_error_then_failure_fails_the_check() {
        let r = run(Some(0x7C), &REGS, &[Some(1), None]);
        assert_eq!((r.0, r.1, r.3), (Outcome::Failed, 0, vec![CONFIRM_MS]));
    }

    #[test]
    fn a_corrupted_register_then_a_good_one_is_done() {
        let r = run(
            Some(0x7C),
            &REGS,
            &[Some(0), Some(1), Some(0x40), Some(0x18)],
        );
        assert_eq!(
            r,
            (
                Outcome::Done,
                0,
                vec![0x7C, 0x36, 0x40, 0x40],
                vec![CONFIRM_MS]
            )
        );
    }

    #[test]
    fn a_corrupted_register_then_a_corrupted_one_is_a_reset() {
        let r = run(None, &REGS, &[Some(0x07), Some(0x00), Some(0x18)]);
        assert_eq!((r.0, r.3), (Outcome::Reset, vec![CONFIRM_MS]));
        // The reads go on after a mismatch, so a failure later still counts as one.
        let r = run(None, &REGS, &[Some(0x07), Some(0x00), None]);
        assert_eq!(r.0, Outcome::Failed);
    }

    #[test]
    fn a_corrupted_register_then_a_failed_read_fails_the_check() {
        let r = run(Some(0x7C), &REGS, &[Some(0), Some(0x07), None]);
        assert_eq!((r.0, r.1, r.3), (Outcome::Failed, 0, vec![CONFIRM_MS]));
    }

    #[test]
    fn a_pll_error_storm_is_a_fault_past_the_total_bound() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let start = settle(&mut s, &mut amp, &w, 0);
        amp.error = 0x04;
        let mut now = start;
        let mut faulted = false;
        while now < start + u64::from(SETTLE_TOTAL_MS) * 2 {
            now += 5_000;
            w.rate = if w.rate == R { 44_100 } else { R };
            let a = s.next(&w, now);
            assert_eq!(a, Action::Retime { rate: w.rate });
            s.report(a, amp.run(a), now);
            now = settle(&mut s, &mut amp, &w, now);
            let a = s.next(&w, now);
            if matches!(a, Action::Check { .. }) && s.report(a, amp.run(a), now) {
                faulted = true;
                break;
            }
        }
        assert!(faulted && s.fault());
        assert!(now >= start + u64::from(SETTLE_TOTAL_MS));
        assert!(now < start + u64::from(SETTLE_TOTAL_MS) + 2 * CHECK_MS + 5_000);
    }

    #[test]
    fn a_pll_error_that_clears_before_the_bound_is_no_fault() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let start = settle(&mut s, &mut amp, &w, 0);
        amp.error = 0x04;
        let mut now = start;
        while now < start + u64::from(SETTLE_TOTAL_MS) - 10_000 {
            now += 5_000;
            w.rate = if w.rate == R { 44_100 } else { R };
            let a = s.next(&w, now);
            s.report(a, amp.run(a), now);
            now = settle(&mut s, &mut amp, &w, now);
            let a = s.next(&w, now);
            if matches!(a, Action::Check { .. }) {
                assert!(!s.report(a, amp.run(a), now));
            }
        }
        amp.error = 0;
        now += CHECK_MS;
        assert_eq!(check_due(&mut s, &mut amp, &w, now), (Outcome::Done, false));
        assert!(s.powered() && !s.fault());
    }

    #[test]
    fn a_new_supervision_cycle_forgets_the_failed_checks() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        let mut now = settle(&mut s, &mut amp, &w, 0) + CHECK_MS;
        assert!(!due_check(&mut s, &w, now, Outcome::Done));
        for _ in 0..CHECK_FAILS_MAX - 1 {
            now += CHECK_MS;
            assert!(!due_check(&mut s, &w, now, Outcome::Failed));
        }
        now += CHECK_MS;
        assert!(!due_check(&mut s, &w, now, Outcome::Reset));
        now = settle(&mut s, &mut amp, &w, now);
        now += CHECK_MS;
        for _ in 0..CHECK_FAILS_MAX - 1 {
            assert!(!due_check(&mut s, &w, now, Outcome::Failed));
            now += CHECK_MS;
        }
        assert!(s.powered());
    }

    fn starts() -> Vec<Action> {
        (0..START.len() as u8)
            .map(|step| Action::Start { step })
            .collect()
    }

    fn stops(first: usize) -> Vec<Action> {
        (first as u8..STOP.len() as u8)
            .map(|step| Action::Stop { step })
            .collect()
    }

    #[test]
    fn the_amplifier_is_supplied_before_any_transfer() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        w.bus = false;
        assert_eq!(s.state(), AmpState::Off);
        assert_eq!(
            s.next(&w, 0),
            Action::Wait(WAIT_MAX_MS),
            "no host, no supply"
        );
        w.bus = true;
        let now = settle(&mut s, &mut amp, &w, 0);
        let mut want = starts();
        want.extend([
            Action::Probe,
            Action::PowerUp { volume: w.volume },
            Action::Output {
                volume: w.volume,
                mute: false,
            },
        ]);
        assert_eq!(amp.log, want);
        assert!(now >= START_MS);
        assert_eq!(s.state(), AmpState::Ok);
        assert_eq!(
            amp.lines,
            Lines {
                booster: true,
                enable: true,
                mute: false,
                clocks: true
            }
        );
    }

    #[test]
    fn only_the_supply_sequences_have_steps() {
        assert_eq!(Action::Start { step: 0 }.op(), Some(START[0]));
        assert_eq!(Action::Stop { step: 5 }.op(), Some(STOP[5]));
        assert_eq!(Action::Start { step: 9 }.op(), None);
        assert_eq!(Action::Stop { step: 7 }.op(), None);
        assert_eq!(Action::Probe.op(), None);
        assert!(Action::Start { step: 8 }.is_last_step());
        assert!(!Action::Start { step: 7 }.is_last_step());
        assert!(Action::Stop { step: 6 }.is_last_step());
        assert!(!Action::Stop { step: 5 }.is_last_step());
        assert!(!Action::Probe.is_last_step());
    }

    #[test]
    fn a_host_lost_during_the_start_stops_in_order() {
        for step in 1..START.len() as u8 {
            let mut s = Supervisor::new(R);
            let mut amp = FakeAmp::new();
            let mut w = wanted();
            for _ in 0..step {
                let a = s.next(&w, REST_MS);
                let o = amp.run(a);
                amp.report(&mut s, a, o, REST_MS);
            }
            assert_eq!(s.next(&w, REST_MS), Action::Start { step });
            w.bus = false;
            amp.log.clear();
            let now = settle(&mut s, &mut amp, &w, REST_MS);
            assert_eq!(amp.log, stops(0));
            assert_eq!(now, REST_MS + STOP_MS);
            assert_eq!(amp.lines, Lines::SAFE);
            assert_eq!(s.next(&w, now), Action::Wait(WAIT_MAX_MS));
        }
    }

    #[test]
    fn a_host_lost_before_the_power_up_stops_in_order() {
        for probed in [false, true] {
            let mut s = started();
            if probed {
                s.report(Action::Probe, Outcome::Done, 0);
            }
            let mut w = wanted();
            w.bus = false;
            assert_eq!(s.next(&w, 0), Action::Stop { step: 0 });
        }
    }

    #[test]
    fn a_host_back_during_the_stop_waits_for_its_end() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        w.bus = false;
        for _ in 0..2 {
            let a = s.next(&w, now);
            let o = amp.run(a);
            amp.report(&mut s, a, o, now);
        }
        w.bus = true;
        amp.log.clear();
        settle(&mut s, &mut amp, &w, now);
        let mut want = stops(1);
        want.extend(starts());
        assert_eq!(amp.log[..want.len()], want);
        assert!(s.powered());
    }

    #[test]
    fn a_failed_power_up_cuts_then_starts_again() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let w = wanted();
        amp.fail_writes = true;
        let mut now = REST_MS;
        loop {
            let a = s.next(&w, now);
            let o = amp.run(a);
            now += duration(a);
            if amp.report(&mut s, a, o, now) {
                break;
            }
        }
        assert_eq!(
            amp.lines,
            Lines {
                booster: true,
                enable: false,
                mute: true,
                clocks: false
            }
        );
        amp.fail_writes = false;
        amp.log.clear();
        settle(&mut s, &mut amp, &w, now);
        let mut want = stops(STOP_AFTER_CUT);
        want.extend(starts());
        assert_eq!(amp.log[..want.len()], want);
        assert!(s.powered());
        assert_eq!(s.state(), AmpState::Ok);
    }

    #[test]
    fn the_mute_line_follows_the_stream() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        w.playing = false;
        let mut now = settle(&mut s, &mut amp, &w, 0);
        assert!(amp.lines.mute, "nothing plays");
        w.playing = true;
        now = settle(&mut s, &mut amp, &w, now);
        assert!(!amp.lines.mute);
        w.mute = true;
        now = settle(&mut s, &mut amp, &w, now);
        assert!(amp.lines.mute, "host mute");
        w.mute = false;
        now = settle(&mut s, &mut amp, &w, now);
        assert!(!amp.lines.mute);
        w.playing = false;
        now = settle(&mut s, &mut amp, &w, now);
        assert!(amp.lines.mute, "pause");
        w.playing = true;
        now = settle(&mut s, &mut amp, &w, now);
        // A rate change holds the line, and only the convergence that follows releases it.
        w.rate = 44_100;
        let a = s.next(&w, now);
        assert_eq!(a, Action::Retime { rate: 44_100 });
        s.report(a, amp.run(a), now);
        assert!(amp.lines.mute && amp.muted());
        settle(&mut s, &mut amp, &w, now);
        assert!(!amp.lines.mute && !amp.muted());
    }

    /// The Amp4 reports no error of its own: what the bridge sees is a register that lost its
    /// value, or a transfer that fails.
    #[test]
    fn the_tas5756m_is_released_only_once_set_up_and_while_it_plays() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::of(Amp::Tas5756m);
        let mut w = wanted();
        let silent = |a: &FakeAmp| a.lines.mute && a.regs.contains(&(0x3D, 0xFF));
        let mut now = 0;
        let mut steps = 0;
        while amp.lines.mute {
            let a = s.next(&w, now);
            let set_up = amp.regs.contains(&(0x28, 0x03)) && amp.regs.contains(&(0x02, 0x00));
            let o = amp.run(a);
            assert!(amp.lines.mute || (set_up && amp.lines.clocks), "{a:?}");
            now += duration(a).max(1);
            assert!(!amp.report(&mut s, a, o, now));
            steps += 1;
        }
        assert!(steps > START.len());
        now = settle(&mut s, &mut amp, &w, now);

        w.playing = false;
        now = settle(&mut s, &mut amp, &w, now);
        assert!(silent(&amp), "nothing plays");
        w.playing = true;
        now = settle(&mut s, &mut amp, &w, now);
        assert!(!silent(&amp) && !amp.lines.mute);
        w.rate = 44_100;
        let a = s.next(&w, now);
        assert_eq!(a, Action::Retime { rate: 44_100 });
        s.report(a, amp.run(a), now);
        assert!(silent(&amp), "the clocks change");
        now = settle(&mut s, &mut amp, &w, now);
        assert!(!amp.lines.mute);

        // Its supply blinks: the registers are back to unmuted, 0 dB.
        amp.regs = vec![(0x3D, 0x30), (0x3E, 0x30)];
        loop {
            let a = s.next(&w, now);
            let o = amp.run(a);
            amp.report(&mut s, a, o, now);
            now += duration(a).max(1);
            if matches!(a, Action::Check { .. }) {
                assert_ne!(o, Outcome::Done);
                break;
            }
        }
        while !matches!(amp.log.last(), Some(Action::PowerUp { .. })) {
            let a = s.next(&w, now);
            let o = amp.run(a);
            assert!(amp.lines.mute || matches!(a, Action::Wait(_)), "{a:?}");
            amp.report(&mut s, a, o, now);
            now += duration(a).max(1);
        }
        now = settle(&mut s, &mut amp, &w, now);
        assert!(!amp.lines.mute);

        w.bus = false;
        settle(&mut s, &mut amp, &w, now);
        assert_eq!(amp.lines, Lines::SAFE, "no host");
    }

    /// An amplifier that plays, its settling window over.
    fn playing_past_the_window(w: &Wanted) -> (Supervisor, FakeAmp, u64) {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut now = settle(&mut s, &mut amp, w, 0) + u64::from(SETTLE_MS);
        assert_eq!(check_due(&mut s, &mut amp, w, now), (Outcome::Done, false));
        now += 1;
        amp.log.clear();
        (s, amp, now)
    }

    #[test]
    fn an_error_line_past_the_window_cuts_at_once() {
        let mut w = wanted();
        let (mut s, mut amp, now) = playing_past_the_window(&w);
        let wait = s.next(&w, now);
        assert!(matches!(wait, Action::Wait(_)));
        // The edge abandons whatever runs, except a rate change.
        for a in [
            wait,
            Action::Output {
                volume: 0,
                mute: false,
            },
            Action::Check {
                volume: 0,
                mute: false,
            },
            Action::PowerDown,
        ] {
            assert!(s.cuts(a, now), "{a:?}");
        }
        assert!(!s.cuts(Action::Retime { rate: 44_100 }, now));
        // Seen as a level, it comes before all the rest.
        w.error_low = true;
        w.rate = 44_100;
        w.bus = false;
        assert_eq!(s.next(&w, now), Action::Cut);
        let o = amp.run(Action::Cut);
        assert_eq!(o, Outcome::ErrorLine);
        assert!(amp.report(&mut s, Action::Cut, o, now));
        assert_eq!(s.state(), AmpState::Fault);
        assert!(!s.powered());
        assert!(!s.cuts(Action::Wait(1), now), "already cut");
        assert_eq!(s.next(&w, now), Action::Retime { rate: 44_100 });
        w.rate = R;
        // Then the rest of the stop sequence, and no transfer before the next start.
        w.bus = true;
        amp.log.clear();
        w.error_low = false;
        settle(&mut s, &mut amp, &w, now);
        let mut want = stops(STOP_AFTER_CUT);
        want.extend(starts());
        assert_eq!(amp.log[..want.len()], want);
        assert!(s.powered());
        assert_eq!(s.state(), AmpState::Fault, "until a check passes");
    }

    #[test]
    fn repeated_error_falls_back_off() {
        let w = wanted();
        let (mut s, mut amp, mut now) = playing_past_the_window(&w);
        let mut downtimes = Vec::new();
        for _ in 0..7 {
            assert!(amp.report(&mut s, Action::Cut, Outcome::ErrorLine, now));
            let cut = now;
            now = settle(&mut s, &mut amp, &w, now);
            downtimes.push(now - cut);
        }
        let ready = |backoff: u64| backoff.max(CUT_STOP_MS) + START_MS;
        assert_eq!(
            downtimes,
            [250, 500, 1000, 2000, 4000, 8000, 8000].map(ready)
        );
    }

    #[test]
    fn falls_just_after_the_window_back_off_too() {
        let w = wanted();
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut now = settle(&mut s, &mut amp, &w, 0);
        let mut downtimes = Vec::new();
        for _ in 0..7 {
            now += CHECK_MS;
            assert!(!due_check(&mut s, &w, now, Outcome::Done));
            assert!(!s.fault());
            now += u64::from(SETTLE_MS);
            assert!(s.cuts(Action::Cut, now));
            assert!(amp.report(&mut s, Action::Cut, Outcome::ErrorLine, now));
            let cut = now;
            now = settle(&mut s, &mut amp, &w, now);
            downtimes.push(now - cut);
        }
        let ready = |backoff: u64| backoff.max(CUT_STOP_MS) + START_MS;
        assert_eq!(
            downtimes,
            [250, 500, 1000, 2000, 4000, 8000, 8000].map(ready)
        );
        now += BACKOFF_RESET_MS;
        assert!(!due_check(&mut s, &w, now, Outcome::Done));
        assert!(amp.report(&mut s, Action::Cut, Outcome::ErrorLine, now));
        assert_eq!(settle(&mut s, &mut amp, &w, now) - now, ready(250));
    }

    #[test]
    fn a_line_stuck_low_does_not_loop() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let mut now = 0;
        let mut cuts = Vec::new();
        while cuts.len() < 7 {
            assert!(now < 10 * 60_000);
            // A disabled amplifier releases the line.
            w.error_low = amp.lines.enable;
            let a = s.next(&w, now);
            let o = amp.run(a);
            now += match a {
                Action::Wait(ms) => u64::from(ms),
                a => duration(a),
            };
            if amp.report(&mut s, a, o, now) {
                assert_eq!(a, Action::Cut);
                cuts.push(now);
            }
        }
        let gaps: Vec<u64> = cuts.windows(2).map(|c| c[1] - c[0]).collect();
        assert!(gaps.iter().all(|g| *g > u64::from(SETTLE_MS)), "{gaps:?}");
        assert!(gaps.windows(2).all(|g| g[1] + 100 >= g[0]), "{gaps:?}");
        assert!(gaps[5] > gaps[0] + 7_000, "the backoff grows: {gaps:?}");
    }

    #[test]
    fn an_error_line_within_the_window_asks_the_registers() {
        let mut w = wanted();
        let line_check = Action::LineCheck {
            volume: w.volume,
            mute: false,
        };
        let base = || {
            let mut s = Supervisor::new(R);
            let mut amp = FakeAmp::new();
            let now = settle(&mut s, &mut amp, &wanted(), 0);
            (s, amp, now)
        };
        // Low already at the power-up: looked at once, then at the pace of the checks.
        let (mut s, mut amp, now) = base();
        amp.error = 0x04;
        w.error_low = true;
        assert!(!s.cuts(Action::Wait(1), now));
        assert_eq!(s.next(&w, now), line_check);
        let o = amp.run(line_check);
        assert_eq!(o, Outcome::Settling);
        assert!(!amp.report(&mut s, line_check, o, now));
        assert_eq!(s.next(&w, now), Action::Wait(WAIT_MAX_MS));
        assert_eq!(s.next(&w, now + CHECK_MS), line_check);
        assert!(s.powered() && s.state() == AmpState::Ok);
        // Another edge does not wait for the pace of the checks, only for the gap.
        s.error_fell();
        assert_eq!(s.next(&w, now), Action::Wait(LINE_CHECK_GAP_MS as u32));
        assert_eq!(s.next(&w, now + LINE_CHECK_GAP_MS), line_check);

        // A pulse that is over already.
        let (mut s, mut amp, now) = base();
        w.error_low = false;
        s.error_fell();
        assert_eq!(s.next(&w, now), line_check);
        let o = amp.run(line_check);
        assert_eq!(o, Outcome::Done);
        assert!(!amp.report(&mut s, line_check, o, now));
        assert!(matches!(s.next(&w, now), Action::Wait(_)));
        assert!(s.powered());

        // Any other error, a reset amplifier or no answer cuts.
        for (outcome, state) in [
            (Outcome::Fault, AmpState::Fault),
            (Outcome::Reset, AmpState::Fault),
            (Outcome::Failed, AmpState::Missing),
        ] {
            let (mut s, mut amp, now) = base();
            s.error_fell();
            assert_eq!(s.next(&w, now), line_check);
            assert!(amp.report(&mut s, line_check, outcome, now), "{outcome:?}");
            assert_eq!(s.state(), state);
            let step = STOP_AFTER_CUT as u8;
            assert_eq!(s.next(&w, now), Action::Stop { step });
        }
    }

    #[test]
    fn repeated_edges_starve_neither_the_volume_nor_the_waits() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let start = settle(&mut s, &mut amp, &w, 0);
        s.error_fell();
        w.volume = -9 * DB;
        amp.log.clear();
        let mut now = start;
        while now < start + 1000 {
            let a = s.next(&w, now);
            let o = amp.run(a);
            now += match a {
                Action::Wait(ms) => u64::from(ms),
                a => duration(a),
            };
            assert!(!amp.report(&mut s, a, o, now));
            if matches!(a, Action::LineCheck { .. }) {
                s.error_fell();
            }
        }
        let output = Action::Output {
            volume: w.volume,
            mute: false,
        };
        assert!(matches!(amp.log[0], Action::LineCheck { .. }));
        assert_eq!(amp.log[1], output);
        let checks: Vec<usize> = (0..amp.log.len())
            .filter(|i| matches!(amp.log[*i], Action::LineCheck { .. }))
            .collect();
        assert!(checks.len() >= 15, "no edge is lost: {:?}", amp.log);
        for c in checks.windows(2) {
            let between = &amp.log[c[0]..c[1]];
            assert!(
                between.iter().any(|a| matches!(a, Action::Wait(_))),
                "{between:?}"
            );
        }
    }

    #[test]
    fn the_gap_between_line_checks_delays_neither_a_cut_nor_a_power_down() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let now = settle(&mut s, &mut amp, &w, 0);
        let end = s.up_at + u64::from(SETTLE_MS);
        for t in [now, end - 1] {
            s.error_fell();
            let a = s.next(&w, t);
            assert!(matches!(a, Action::LineCheck { .. }));
            assert!(!s.report(a, Outcome::Done, t));
            s.error_fell();
            assert!(matches!(s.next(&w, t), Action::Wait(_)));
        }
        w.bus = false;
        assert_eq!(s.next(&w, end - 1), Action::PowerDown);
        w.error_low = true;
        assert_eq!(s.next(&w, end), Action::Cut);
    }

    #[test]
    fn a_fault_or_a_missing_amplifier_is_shown_only_with_a_host() {
        let mut w = wanted();
        let (mut s, mut amp, mut now) = playing_past_the_window(&w);
        assert!(amp.report(&mut s, Action::Cut, Outcome::ErrorLine, now));
        while s.supply != Supply::Off {
            let a = s.next(&w, now);
            now += duration(a);
            assert!(!s.report(a, Outcome::Done, now));
        }
        assert!(matches!(s.next(&w, now), Action::Start { .. }));
        assert_eq!(s.state(), AmpState::Fault);
        w.bus = false;
        assert_eq!(s.next(&w, now), Action::Wait(WAIT_MAX_MS));
        assert_eq!(s.state(), AmpState::Off);

        // The host leaves while the lines are still on their way down.
        let mut s = started();
        assert!(!s.report(Action::Probe, Outcome::Failed, REST_MS));
        assert!(matches!(s.next(&w, REST_MS), Action::Stop { .. }));
        assert_eq!(s.state(), AmpState::Missing);
        let backoff = s.backoff;
        settle(&mut s, &mut amp, &w, REST_MS);
        assert_eq!(s.supply, Supply::Off);
        assert_eq!(s.state(), AmpState::Off);
        assert_eq!(s.backoff, backoff);
    }

    #[test]
    fn a_line_still_low_when_the_window_ends_cuts() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let start = settle(&mut s, &mut amp, &w, 0);
        w.error_low = true;
        let end = start + u64::from(SETTLE_MS);
        assert!(matches!(s.next(&w, end - 1), Action::LineCheck { .. }));
        assert_eq!(s.next(&w, end), Action::Cut);
    }

    #[test]
    fn an_error_during_a_rate_change_is_judged_after_it() {
        let mut w = wanted();
        let (mut s, mut amp, now) = playing_past_the_window(&w);
        w.rate = 44_100;
        let a = s.next(&w, now);
        assert!(!s.cuts(a, now));
        let o = amp.run(a);
        assert!(!amp.report(&mut s, a, o, now));
        s.error_fell();
        w.error_low = true;
        // Within the window the change opened, with the registers still muted.
        assert_eq!(
            s.next(&w, now),
            Action::LineCheck {
                volume: w.volume,
                mute: true
            }
        );
    }

    #[test]
    fn a_line_low_during_the_start_changes_nothing() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        let a = s.next(&w, REST_MS);
        assert_eq!(a, Action::Start { step: 0 });
        assert!(!amp.report(&mut s, a, Outcome::Done, REST_MS));
        w.error_low = true;
        s.error_fell();
        while !s.powered() {
            let a = s.next(&w, REST_MS);
            assert!(!s.cuts(a, REST_MS), "{a:?}");
            let o = amp.run(a);
            assert!(!amp.report(&mut s, a, o, REST_MS));
        }
        // The falls of the start are forgotten, the level is not.
        assert!(matches!(s.next(&w, REST_MS), Action::LineCheck { .. }));
        w.error_low = false;
        assert!(matches!(s.next(&w, REST_MS), Action::Output { .. }));
    }

    #[test]
    fn a_line_low_before_the_start_asks_for_a_detection() {
        let mut s = Supervisor::new(R);
        let mut w = wanted();
        w.error_low = true;
        assert!(matches!(s.next(&w, REST_MS - 1), Action::Wait(1)));
        assert_eq!(s.state(), AmpState::Missing, "no supply");
        let mut now = REST_MS;
        for _ in 0..5 {
            assert_eq!(s.next(&w, now), Action::Detect);
            assert!(!s.report(Action::Detect, Outcome::Failed, now));
            assert_eq!(s.state(), AmpState::Missing);
            assert!(!s.line_unused());
            let end = now + DETECT_MS;
            assert_eq!(s.next(&w, end - 1), Action::Wait(1));
            now = end;
        }
        assert_eq!(s.backoff, BACKOFF_MIN_MS, "nothing was raised");
        // A line that rises is the supply: no reason to wait for the next detection.
        w.error_low = false;
        assert_eq!(s.next(&w, now - 1), Action::Start { step: 0 });
    }

    #[test]
    fn an_amplifier_that_answers_behind_a_low_line_has_no_line() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        w.error_low = true;
        let mut now = settle(&mut s, &mut amp, &w, REST_MS);
        assert!(s.powered() && s.line_unused());
        assert_eq!(amp.log[0], Action::Detect);
        assert_eq!(amp.log[1..=START.len()], starts());
        assert!(
            !amp.log
                .iter()
                .any(|a| matches!(a, Action::LineCheck { .. }))
        );
        now += u64::from(SETTLE_MS);
        assert_eq!(check_due(&mut s, &mut amp, &w, now), (Outcome::Done, false));
        assert!(!s.cuts(Action::Cut, now), "the level means nothing");
        assert!(matches!(s.next(&w, now), Action::Wait(_)));
        // High for good, it is wired after all.
        w.error_low = false;
        for read in 1..=LINE_WIRED_READS {
            assert!(s.line_unused());
            assert!(matches!(s.next(&w, now), Action::Wait(_)));
            assert_eq!(s.line_unused(), read < LINE_WIRED_READS);
            now += LINE_READ_GAP_MS;
        }
        w.error_low = true;
        assert_eq!(s.next(&w, now), Action::Cut);
    }

    #[test]
    fn noise_on_an_unwired_line_is_no_line() {
        let mut s = Supervisor::new(R);
        let mut amp = FakeAmp::new();
        let mut w = wanted();
        w.error_low = true;
        let mut now = settle(&mut s, &mut amp, &w, REST_MS) + u64::from(SETTLE_MS);
        assert_eq!(check_due(&mut s, &mut amp, &w, now), (Outcome::Done, false));
        let mut read = |s: &mut Supervisor, low: bool, now: u64| {
            w.error_low = low;
            let a = s.next(&w, now);
            assert!(matches!(a, Action::Wait(_)), "{a:?}");
            assert!(s.line_unused());
        };
        // One level read by many passes counts once.
        for _ in 0..10 {
            read(&mut s, false, now);
        }
        read(&mut s, true, now + 1);
        // Never high often enough in a row.
        for _ in 0..5 {
            for low in [false, false, true] {
                now += LINE_READ_GAP_MS;
                read(&mut s, low, now);
            }
        }
        // A fall between two passes also breaks the row.
        for _ in 1..LINE_WIRED_READS {
            now += LINE_READ_GAP_MS;
            read(&mut s, false, now);
        }
        s.error_fell();
        w.error_low = false;
        now += LINE_READ_GAP_MS;
        assert!(matches!(s.next(&w, now), Action::LineCheck { .. }));
        assert!(s.line_unused());
    }

    #[test]
    fn noise_on_an_unwired_line_starts_no_dead_amplifier() {
        let mut s = Supervisor::new(R);
        s.line_unused = true;
        let mut w = wanted();
        w.error_low = false;
        assert_eq!(s.next(&w, REST_MS), Action::Detect);
        assert!(!s.report(Action::Detect, Outcome::Failed, REST_MS));
        assert!(matches!(
            s.next(&w, REST_MS + LINE_READ_GAP_MS),
            Action::Wait(_)
        ));
        assert_eq!(
            s.next(&w, REST_MS + 2 * LINE_READ_GAP_MS),
            Action::Start { step: 0 }
        );
    }

    #[test]
    fn a_supply_lost_is_no_fault() {
        let mut w = wanted();
        let (mut s, mut amp, mut now) = playing_past_the_window(&w);
        w.error_low = true;
        assert_eq!(s.next(&w, now), Action::Cut);
        assert!(amp.report(&mut s, Action::Cut, Outcome::ErrorLine, now));
        assert_eq!(s.state(), AmpState::Fault);
        // The backoff outlasts the stop from here on.
        s.retry_at = now + CUT_STOP_MS + 100;
        while s.supply != Supply::Off {
            let a = s.next(&w, now);
            now += duration(a);
            assert!(!s.report(a, Outcome::Done, now));
        }
        // Low although the amplifier is disabled.
        assert_eq!(s.next(&w, now), Action::Wait(100));
        assert_eq!(s.state(), AmpState::Missing);
        assert_eq!(s.next(&w, now + 100), Action::Detect);
    }

    #[test]
    fn a_feeder_stuck_for_good_starves_neither_the_checks_nor_the_stop() {
        let mut w = wanted();
        let (mut s, mut amp, mut now) = playing_past_the_window(&w);
        w.rate = 44_100;
        let retime = Action::Retime { rate: 44_100 };
        let mut checks = 0;
        for _ in 0..200 {
            let a = s.next(&w, now);
            assert!(
                !matches!(a, Action::Output { .. } | Action::Wait(_)),
                "{a:?}"
            );
            if a == retime {
                let muted = amp.amp.output(w.volume, true);
                assert_eq!(amp.write(&muted), Outcome::Done);
                now += duration(a);
                assert!(!amp.report(&mut s, a, Outcome::NotApplied, now));
            } else {
                let o = amp.run(a);
                assert_eq!(o, Outcome::Done, "checked against the muted output");
                checks += 1;
                assert!(!amp.report(&mut s, a, o, now));
                assert_eq!(s.next(&w, now), retime, "tried again after each action");
            }
        }
        assert!(checks > 10, "{checks}");
        w.bus = false;
        for _ in 0..40 {
            let a = s.next(&w, now);
            let o = match a {
                Action::Retime { .. } => Outcome::NotApplied,
                a => amp.run(a),
            };
            now += duration(a);
            assert!(!amp.report(&mut s, a, o, now));
        }
        assert_eq!(amp.lines, Lines::SAFE);
    }

    #[test]
    fn an_amplifier_that_ignores_the_lines_still_plays_and_recovers() {
        // Supply and enable wired straight on, or a TAS5756M: the error line never falls.
        for amp in [Amp::Ma12070p, Amp::Tas5756m] {
            let mut s = Supervisor::new(R);
            let mut fake = FakeAmp::of(amp);
            let w = wanted();
            let playing = amp.expected(w.volume, false);
            let plays = |f: &FakeAmp| playing.as_slice().iter().all(|e| f.regs.contains(e));
            let mut now = settle(&mut s, &mut fake, &w, 0) + u64::from(SETTLE_MS);
            assert!(plays(&fake), "{amp:?}");
            assert!(!fake.lines.mute, "{amp:?}");
            fake.log.clear();
            for _ in 0..100 {
                let a = s.next(&w, now);
                assert!(matches!(a, Action::Wait(_) | Action::Check { .. }), "{a:?}");
                let o = fake.run(a);
                assert!(!fake.report(&mut s, a, o, now));
                now += u64::from(WAIT_MAX_MS);
            }
            fake.error = 0x02;
            while !s.fault() {
                let a = s.next(&w, now);
                let o = fake.run(a);
                fake.report(&mut s, a, o, now);
                now += u64::from(WAIT_MAX_MS);
            }
            fake.error = 0;
            for _ in 0..100 {
                now = settle(&mut s, &mut fake, &w, now) + u64::from(WAIT_MAX_MS);
            }
            assert!(s.powered() && plays(&fake), "{amp:?}");
        }
    }

    #[test]
    fn no_delay_holds_the_heartbeat() {
        // The watchdog gives the amplifier task about 0.9 s between two passes. The transfers
        // come on top, and the checks, which are only transfers, are not in this bound.
        const DELAY_MAX_MS: u64 = 200;
        let mut actions = starts();
        actions.extend(stops(0));
        actions.extend([
            Action::PowerUp { volume: 0 },
            Action::PowerDown,
            Action::Output {
                volume: 0,
                mute: true,
            },
            Action::Retime { rate: 44_100 },
        ]);
        for a in &actions {
            assert!(duration(*a) <= DELAY_MAX_MS, "{a:?}");
        }
        let total = |v: Vec<Action>| v.into_iter().map(duration).sum::<u64>();
        assert_eq!(total(starts()), START_MS);
        assert_eq!(total(stops(0)), STOP_MS);
        assert_eq!(total(stops(STOP_AFTER_CUT)), CUT_STOP_MS);
    }
}
