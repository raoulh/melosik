//! The state of the battery, as told to the screen and to the rest of the app. The gauge only
//! gives a voltage and a current: the voltage sags under the amplifier's peaks and says nothing
//! of the charge while the charger raises it.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use melosik_core::{BatteryReading, BatteryState, BatteryView, PowerSource, UiUpdate};
use melosik_hal::Gauge;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::MissedTickBehavior;

use crate::{Blocking, READ_TIMEOUT};

/// Readings averaged: 80 s at the default period.
pub const WINDOW: usize = 8;
/// A current step larger than this between two readings is a load change, not the charge.
pub const STABLE_MA: i32 = 150;
/// Readings left out in a row before the next one is kept anyway: loud music can step the current
/// at every reading, and the percent would then freeze and the battery never be low.
pub const LEFT_OUT_MAX: u32 = 2;
/// A full battery kept on the charger still takes a small current.
pub const CHARGING_MA: i32 = 50;
/// Readings the mean must hold before `low` can start or end.
pub const LOW_READINGS: usize = 3;
/// Percent above the low bound that ends it, so that it does not come and go around the bound.
pub const LOW_MARGIN: u8 = 3;
/// Failed readings, with none accepted in between, before the gauge counts as lost.
pub const LOST_AFTER: u32 = 3;
/// Wait before the second reading a change of state needs, the first state included: long enough
/// for a stray current to be over, short enough for someone who has just pulled the charger out.
pub const CONFIRM_AFTER: Duration = Duration::from_secs(1);
/// Percent between two lines of the log.
const LOG_STEP: u8 = 10;

/// The gauge the config describes, and what [`start`] needs to follow it.
pub struct Battery {
    pub gauge: Box<dyn Gauge>,
    /// The config key that points at the gauge, quoted when it does not answer.
    pub setting: String,
    /// Must not be zero; the config sets its floor.
    pub period: Duration,
    pub low_percent: u8,
}

/// A gauge opened at its first reading and again after each failure: its driver may come late,
/// or come back under another number.
pub struct Reopened<G, F> {
    open: F,
    gauge: Option<G>,
}

impl<G: Gauge, F: FnMut() -> io::Result<G> + Send> Reopened<G, F> {
    pub fn new(open: F) -> Self {
        Self { open, gauge: None }
    }
}

impl<G: Gauge, F: FnMut() -> io::Result<G> + Send> Gauge for Reopened<G, F> {
    fn read(&mut self) -> io::Result<BatteryReading> {
        let mut gauge = match self.gauge.take() {
            Some(gauge) => gauge,
            None => (self.open)()?,
        };
        let reading = gauge.read()?;
        self.gauge = Some(gauge);
        Ok(reading)
    }
}

/// Turns the readings, good or failed, into what is true of the battery.
pub struct Tracker {
    low_percent: u8,
    /// The readings of the current state only.
    percents: VecDeque<u8>,
    last_ma: Option<i32>,
    left_out: u32,
    failures: u32,
    /// Gave the first state, or another than the current one: a second reading must confirm it.
    unconfirmed: Option<BatteryReading>,
    view: Option<BatteryView>,
}

impl Tracker {
    pub fn new(low_percent: u8) -> Self {
        Self {
            low_percent,
            percents: VecDeque::with_capacity(WINDOW),
            last_ma: None,
            left_out: 0,
            failures: 0,
            unconfirmed: None,
            view: None,
        }
    }

    /// `None` until two readings agree on a first state or the gauge counts as lost.
    pub fn view(&self) -> Option<BatteryView> {
        self.view
    }

    /// The last reading gave a state to confirm: read again soon, nothing changes before that.
    pub fn in_doubt(&self) -> bool {
        self.unconfirmed.is_some()
    }

    pub fn answered(&mut self, reading: &BatteryReading) {
        let state = state_of(reading);
        let to_confirm = match self.view.map(|v| v.state) {
            None => true,
            Some(BatteryState::NotResponding) => false,
            Some(known) => known != state,
        };
        match self.unconfirmed.take() {
            Some(first) if state_of(&first) == state => self.accept(state, &first),
            Some(_) => {}
            None if to_confirm => self.unconfirmed = Some(*reading),
            None => self.accept(state, reading),
        }
    }

    fn accept(&mut self, state: BatteryState, reading: &BatteryReading) {
        self.failures = 0;
        self.enter(state);
        if matches!(state, BatteryState::OnBattery | BatteryState::Unknown) {
            self.keep(reading);
        }
        let was_low = self.view.is_some_and(|v| v.low);
        self.view = Some(BatteryView {
            state,
            percent: self.mean_without(None),
            low: self.low(was_low),
        });
    }

    pub fn failed(&mut self) {
        self.unconfirmed = None;
        self.failures = self.failures.saturating_add(1);
        if self.failures >= LOST_AFTER {
            self.enter(BatteryState::NotResponding);
        }
    }

    /// A new state starts from nothing: the voltage of the previous one is not comparable.
    /// Except for `low`, which only a charger or a measure ends: silence says nothing of the charge.
    fn enter(&mut self, state: BatteryState) {
        if self.view.is_some_and(|v| v.state == state) {
            return;
        }
        self.percents.clear();
        self.last_ma = None;
        self.left_out = 0;
        let powered = matches!(state, BatteryState::Mains | BatteryState::Charging);
        self.view = Some(BatteryView {
            state,
            percent: None,
            low: !powered && self.view.is_some_and(|v| v.low),
        });
    }

    fn keep(&mut self, reading: &BatteryReading) {
        let stable = match (self.last_ma, reading.current_ma) {
            (Some(before), Some(now)) => before.abs_diff(now) <= STABLE_MA.unsigned_abs(),
            _ => true,
        };
        self.last_ma = reading.current_ma;
        if !stable && self.left_out < LEFT_OUT_MAX {
            self.left_out += 1;
            return;
        }
        self.left_out = 0;
        if self.percents.len() == WINDOW {
            self.percents.pop_front();
        }
        self.percents.push_back(reading.percent.min(100));
    }

    /// Judged without the reading that speaks most for the change, so that one bad reading
    /// never makes it, even without a current to leave it out by.
    fn low(&self, was_low: bool) -> bool {
        if self.percents.len() < LOW_READINGS {
            return was_low;
        }
        if was_low {
            let highest = self.percents.iter().max().copied();
            self.mean_without(highest)
                .is_some_and(|p| p <= self.low_percent.saturating_add(LOW_MARGIN))
        } else {
            let lowest = self.percents.iter().min().copied();
            self.mean_without(lowest)
                .is_some_and(|p| p <= self.low_percent)
        }
    }

    /// Rounded to the nearest percent.
    fn mean_without(&self, left_out: Option<u8>) -> Option<u8> {
        let sum: u32 = self.percents.iter().map(|p| u32::from(*p)).sum();
        let sum = sum - left_out.map_or(0, u32::from);
        let n = u32::try_from(self.percents.len()).ok()? - u32::from(left_out.is_some());
        if n == 0 {
            return None;
        }
        u8::try_from((sum + n / 2) / n).ok()
    }
}

fn state_of(reading: &BatteryReading) -> BatteryState {
    match (reading.current_ma, reading.source) {
        (None, _) | (_, PowerSource::Unknown) => BatteryState::Unknown,
        (Some(ma), _) if ma > CHARGING_MA => BatteryState::Charging,
        (_, PowerSource::Battery) => BatteryState::OnBattery,
        (_, PowerSource::Mains) => BatteryState::Mains,
    }
}

/// Follows the gauge from an io task. The latest state is in the returned channel, `None` until
/// something is known; `tell` gets each change. Without a battery nothing runs, and a gauge that
/// is absent since the start tells nothing: it is looked for again at each period.
pub fn start(
    tasks: &mut JoinSet<()>,
    battery: Option<Battery>,
    tell: impl Fn(UiUpdate) + Send + 'static,
) -> watch::Receiver<Option<BatteryView>> {
    let (latest, told) = watch::channel(None);
    if let Some(battery) = battery {
        tasks.spawn(follow(battery, latest, tell));
    }
    told
}

async fn follow(
    battery: Battery,
    latest: watch::Sender<Option<BatteryView>>,
    tell: impl Fn(UiUpdate),
) {
    let mut gauge = Blocking::new(battery.gauge, READ_TIMEOUT, |g| g.read());
    let mut tracker = Tracker::new(battery.low_percent);
    let mut logged = None;
    let mut answered = false;
    let mut absence_logged = false;
    let mut ticks = tokio::time::interval(battery.period);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        let failure = loop {
            let failure = match gauge.read().await {
                Ok(reading) => {
                    tracing::debug!(?reading, "battery");
                    answered = true;
                    tracker.answered(&reading);
                    None
                }
                // The kernel shows no gauge when its chip is silent at the boot: a radio built
                // without a battery. One that is there but fails is a fault.
                Err(e) if !answered && e.kind() == io::ErrorKind::NotFound => {
                    if !absence_logged {
                        absence_logged = true;
                        tracing::warn!("battery: none found ({}): {e}", battery.setting);
                    }
                    None
                }
                Err(e) => {
                    tracker.failed();
                    Some(e)
                }
            };
            if !tracker.in_doubt() {
                break failure;
            }
            tokio::time::sleep(CONFIRM_AFTER).await;
        };
        let view = tracker.view();
        let changed = latest.send_if_modified(|latest| {
            let changed = *latest != view;
            *latest = view;
            changed
        });
        let Some(view) = view.filter(|_| changed) else {
            continue;
        };
        if worth_a_line(logged, view) {
            logged = Some(view);
            match failure {
                Some(e) => tracing::warn!("battery: {} does not answer: {e}", battery.setting),
                None => tracing::info!(
                    state = ?view.state, percent = view.percent, low = view.low, "battery"
                ),
            }
        }
        tell(UiUpdate::Battery(Some(view)));
    }
}

fn worth_a_line(logged: Option<BatteryView>, view: BatteryView) -> bool {
    let Some(last) = logged.filter(|last| last.state == view.state && last.low == view.low) else {
        return true;
    };
    match (last.percent, view.percent) {
        (Some(before), Some(now)) => before.abs_diff(now) >= LOG_STEP,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
