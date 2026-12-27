//! Night mode: feeds the policy of `melosik_core::Night` with the light, the time, the touches
//! and the alarm, tells the screen and drives the backlight.
//! Contract: docs/software/ui.md, "Night mode".

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use std::{fs, io};

use jiff::Zoned;
use melosik_config::{Config, store};
use melosik_core::alarm::SnoozeEnd;
use melosik_core::{
    AmbientView, BatteryView, FULL_PERCENT, Glow, Night, NightMode, NightRules, Ringing, UiUpdate,
    fade,
};
use melosik_hal::Backlight;
use tokio::sync::{Notify, mpsc, watch};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until};

use crate::power::PowerPress;
use crate::{Blocking, READ_TIMEOUT};

/// The program that lights the screen before the app starts stops when it sees a level that is
/// not its own. It may look just before the app writes and write just after: until this has
/// passed, the level is read again at each tick.
const HANDOVER: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_secs(1);
const FADE_PERIOD: Duration = Duration::from_millis(100);
/// A refused dim level is not worth more: the screen stays readable, only too bright.
const RETRY: Duration = Duration::from_secs(5);
/// This one is waited for: an alarm rings, or a finger is on a screen still dim.
const RETRY_AT_ONCE: Duration = Duration::from_millis(500);
/// A sensor is silent after this many reads missed in a row.
const READS_MISSED: u32 = 3;
/// Longer than a sensor that hangs at its first read.
const FIRST_WAIT: Duration = Duration::from_secs(3);
/// In the data folder: a percentage from 0 to 100, on one line. What starts the board reads it
/// to light the screen at that level before the app runs.
const LEVEL_FILE: &str = "backlight";

/// The touches and the knob, from the UI thread and from the inputs. Never blocks: a burst is
/// one touch.
#[derive(Debug, Default)]
pub struct Activity {
    pub(crate) seen: Notify,
    /// The same for the idle count.
    pub(crate) used: Notify,
    pub(crate) uses: AtomicU32,
    /// The uses the idle count knew of when it asked for the power off.
    pub(crate) idle_at: AtomicU32,
    pub(crate) wakes: AtomicBool,
    by_button: AtomicBool,
    screenless: AtomicBool,
}

impl Activity {
    /// True when this touch only lights the screen and must do nothing else.
    pub fn touched(&self) -> bool {
        self.count_use();
        self.seen.notify_one();
        self.wakes.load(Relaxed) && !self.screenless()
    }

    /// The standby button. It asks for the power itself: at most it lights the screen.
    pub fn button(&self, lights: bool) {
        self.count_use();
        if lights {
            self.by_button.store(true, Relaxed);
            self.seen.notify_one();
        }
    }

    /// With nothing to light, the first notch of the knob at night is a turn like the others.
    pub fn no_screen(&self) {
        self.screenless.store(true, Relaxed);
        self.count_use();
    }

    fn count_use(&self) {
        self.uses.fetch_add(1, Relaxed);
        self.used.notify_one();
    }

    /// The power off of the idle count is out of date: someone came while it waited its turn.
    pub(crate) fn used_since_idle(&self) -> bool {
        self.uses.load(Relaxed) != self.idle_at.load(Relaxed)
    }

    pub fn screenless(&self) -> bool {
        self.screenless.load(Relaxed)
    }
}

/// What the config alone says, before any choice of the user.
pub fn rules(config: &Config) -> NightRules {
    let night = &config.night;
    let sensor = config.light_sensor.is_some();
    let hold = Duration::from_secs(u64::from(night.hold_s));
    let poll = config.light_sensor.as_ref().map_or(Duration::ZERO, |s| {
        Duration::from_millis(u64::from(s.poll_ms))
    });
    // The config checks that these are readings a sensor can give: no loss that matters.
    #[allow(clippy::cast_possible_truncation)]
    let [dark_lux, light_lux, bright_lux] =
        [night.dark_lux, night.light_lux, night.bright_lux].map(|lux| lux as f32);
    let min_percent = config.backlight.as_ref().map_or(0, |b| b.min_percent);
    NightRules {
        mode: if sensor {
            NightMode::Room
        } else {
            NightMode::Hours
        },
        dark_lux,
        light_lux,
        bright_lux,
        hold,
        silence: hold.max(poll * READS_MISSED),
        first_wait: if sensor { FIRST_WAIT } else { Duration::ZERO },
        from: night.from.minutes,
        to: night.to.minutes,
        idle: Duration::from_secs(u64::from(night.idle_s)),
        day_percent: FULL_PERCENT,
        night_percent: min_percent,
        min_percent,
        max_percent: night.max_percent,
        follow: sensor,
        low_battery_percent: config
            .battery
            .as_ref()
            .map_or(FULL_PERCENT, |b| b.low_light_percent),
    }
}

/// What the first frame shows, before [`run`] has read anything: a day page drawn first would
/// flash at night.
pub fn first(rules: &NightRules, now: &Zoned) -> UiUpdate {
    let mut night = Night::new(*rules);
    night.update(Duration::ZERO, minute_of_day(now));
    ambient(&night)
}

fn ambient(night: &Night) -> UiUpdate {
    UiUpdate::Ambient(view(night))
}

fn view(night: &Night) -> AmbientView {
    match (night.off(), night.asleep()) {
        (true, true) => AmbientView::OffNight,
        (true, false) => AmbientView::OffDay,
        (false, true) => AmbientView::NightClock,
        (false, false) if night.at_rest() => AmbientView::DayClock,
        (false, false) => AmbientView::Awake,
    }
}

/// What the night follows. A sender that is gone leaves its last value.
pub struct Senses {
    /// The config and the choices of the user put together.
    pub rules: watch::Receiver<NightRules>,
    /// The level a slider asks for, see [`melosik_core::UiCommand::PreviewLight`].
    pub preview: watch::Receiver<Option<u8>>,
    pub lux: watch::Receiver<Option<f32>>,
    pub ringing: watch::Receiver<Option<Ringing>>,
    /// True in standby.
    pub standby: watch::Receiver<bool>,
    pub snoozed: watch::Receiver<Option<SnoozeEnd>>,
    pub battery: watch::Receiver<Option<BatteryView>>,
    pub activity: Arc<Activity>,
    /// For the touch that turns the player on.
    pub power: mpsc::Sender<PowerPress>,
}

fn is_low(battery: Option<BatteryView>) -> bool {
    battery.is_some_and(|b| b.low)
}

/// `keep` gets the level the next start should light: once a change between day and night is
/// reached, and when the user chooses another one.
pub async fn run(
    senses: Senses,
    backlight: Option<Box<dyn Backlight>>,
    now: impl Fn() -> Zoned,
    post: impl Fn(UiUpdate),
    keep: impl Fn(u8),
) {
    let Senses {
        mut rules,
        mut preview,
        mut lux,
        mut ringing,
        mut standby,
        mut snoozed,
        mut battery,
        activity,
        power,
    } = senses;
    let start = Instant::now();
    let mut night = Night::new(*rules.borrow_and_update());
    let mut dimmer = backlight.map(Dimmer::new);
    let mut ticks = interval(TICK);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let (mut lux_open, mut ringing_open) = (true, true);
    let (mut standby_open, mut snoozed_open) = (true, true);
    let (mut rules_open, mut preview_open) = (true, true);
    let mut battery_open = true;
    night.standby(*standby.borrow_and_update());
    night.snooze(start.elapsed(), snoozed.borrow_and_update().is_some());
    night.battery(is_low(*battery.borrow_and_update()));
    let mut shown = None;
    let mut told = None;
    let mut kept = None;
    loop {
        let mut chosen = false;
        let due = dimmer.as_ref().and_then(|d| d.due(night.glow()?));
        // A touch comes after them: it means something else once the alarm rings or is snoozed.
        tokio::select! {
            biased;
            changed = ringing.changed(), if ringing_open => match changed {
                Ok(()) => {
                    let on = ringing.borrow_and_update().is_some();
                    night.ring(start.elapsed(), on);
                }
                Err(_) => ringing_open = false,
            },
            changed = snoozed.changed(), if snoozed_open => match changed {
                Ok(()) => {
                    let on = snoozed.borrow_and_update().is_some();
                    night.snooze(start.elapsed(), on);
                }
                Err(_) => snoozed_open = false,
            },
            changed = lux.changed(), if lux_open => match changed {
                Ok(()) => {
                    if let Some(lux) = *lux.borrow_and_update() {
                        night.light(start.elapsed(), lux);
                    }
                }
                Err(_) => lux_open = false,
            },
            changed = standby.changed(), if standby_open => match changed {
                Ok(()) => night.standby(*standby.borrow_and_update()),
                Err(_) => standby_open = false,
            },
            changed = battery.changed(), if battery_open => match changed {
                Ok(()) => night.battery(is_low(*battery.borrow_and_update())),
                Err(_) => battery_open = false,
            },
            () = activity.seen.notified() => {
                let button = activity.by_button.swap(false, Relaxed);
                let asks = night.touch(start.elapsed()) && !button && !activity.screenless();
                if asks && power.try_send(PowerPress::Wake).is_err() {
                    tracing::warn!("power: busy, touch dropped");
                }
            }
            // After the touch that came with it: a level asked on a screen still asleep is lost.
            changed = rules.changed(), if rules_open => match changed {
                Ok(()) => {
                    let new = *rules.borrow_and_update();
                    chosen = levels(night.rules()) != levels(&new);
                    night.set_rules(start.elapsed(), new);
                }
                Err(_) => rules_open = false,
            },
            changed = preview.changed(), if preview_open => match changed {
                Ok(()) => night.preview(start.elapsed(), *preview.borrow_and_update()),
                Err(_) => preview_open = false,
            },
            _ = ticks.tick() => if let Some(dimmer) = &mut dimmer {
                dimmer.hold().await;
            },
            () = sleep_until(due.unwrap_or(start)), if due.is_some() => {}
        }
        night.update(start.elapsed(), minute_of_day(&now()));
        activity.wakes.store(night.wakes_on_touch(), Relaxed);
        let view = view(&night);
        if shown != Some(view) {
            shown = Some(view);
            tracing::info!(?view, "night");
            post(ambient(&night));
        }
        let now = night.night();
        if told != now
            && let Some(now) = now
        {
            told = Some(now);
            tracing::info!(night = now.night, by = ?now.said_by, "night");
            post(UiUpdate::Night(now));
        }
        if let (Some(dimmer), Some(glow)) = (&mut dimmer, night.glow()) {
            dimmer.toward(glow).await;
            let Some(resting) = night.resting_level() else {
                continue;
            };
            // A touch or a ring at night is not what the next start should light.
            let steady = dimmer.level == Some(resting) && !glow.at_once;
            let is_night = now.map(|n| n.night);
            if chosen || (steady && kept != is_night) {
                keep(resting);
            }
            if steady {
                kept = is_night;
            }
        }
    }
}

/// What the user chose of the light, as opposed to when the night shows.
fn levels(rules: &NightRules) -> (u8, u8, bool) {
    (rules.day(), rules.night(), rules.follow)
}

fn minute_of_day(now: &Zoned) -> u16 {
    // Both fields of a valid time are positive and small.
    #[allow(clippy::cast_sign_loss)]
    let (hour, minute) = (now.hour() as u16, now.minute() as u16);
    hour * 60 + minute
}

/// Keeps the levels [`run`] reaches for the next start of the board. On its own task: a disk
/// that hangs must not delay a touch.
pub async fn keep_level(data_dir: &Path, mut levels: watch::Receiver<Option<u8>>) {
    let path = data_dir.join(LEVEL_FILE);
    let mut failing = false;
    while levels.changed().await.is_ok() {
        let Some(percent) = *levels.borrow_and_update() else {
            continue;
        };
        let path = path.clone();
        let written = tokio::task::spawn_blocking(move || save_level(&path, percent))
            .await
            .unwrap_or_else(|e| Err(io::Error::other(e)));
        if let Err(e) = &written
            && !failing
        {
            tracing::warn!("backlight level not kept for the next start: {e}");
        }
        failing = written.is_err();
    }
}

/// Reads first: the flash of the board does not wear for a level it already holds.
fn save_level(path: &Path, percent: u8) -> io::Result<()> {
    let text = format!("{percent}\n");
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    store::save_text(path, &text)
}

/// Brings the backlight to a level, one write at a time and off the io thread.
struct Dimmer {
    light: Blocking<Box<dyn Backlight>, u32>,
    max: u32,
    /// Neither read nor written yet.
    fresh: bool,
    /// The raw level behind `level`, the last one read or written here.
    raw: Option<u32>,
    /// End of [`HANDOVER`], from the first level read or written.
    shared: Option<Instant>,
    /// `None` when unknown: unreadable at start, or after a failure, since a write that came
    /// back too late may still have landed.
    level: Option<u8>,
    refused: Option<u8>,
    next: Instant,
}

impl Dimmer {
    fn new(light: Box<dyn Backlight>) -> Self {
        let max = light.max();
        Self {
            light: Blocking::new(light, READ_TIMEOUT, |b| b.level()),
            max,
            fresh: true,
            raw: None,
            shared: None,
            level: None,
            refused: None,
            next: Instant::now(),
        }
    }

    fn due(&self, glow: Glow) -> Option<Instant> {
        (self.level != Some(glow.percent)).then_some(self.next)
    }

    async fn toward(&mut self, glow: Glow) {
        if std::mem::take(&mut self.fresh) && !glow.at_once {
            match self.light.read().await {
                Ok(raw) => {
                    self.level = Some(percent_of(self.max, raw));
                    self.owns(raw);
                }
                Err(e) => tracing::warn!("backlight: level at start unknown: {e}"),
            }
        }
        if self.level == Some(glow.percent) {
            return;
        }
        let level = self.level.map_or(glow.percent, |now| fade(now, glow));
        let paced = !glow.at_once || self.refused == Some(level);
        if paced && Instant::now() < self.next {
            return;
        }
        self.write(level, glow.at_once).await;
    }

    /// Puts back a level changed by another program during [`HANDOVER`].
    async fn hold(&mut self) {
        let shared = self.shared.is_some_and(|end| Instant::now() < end);
        let (Some(level), Some(raw), true) = (self.level, self.raw, shared) else {
            return;
        };
        if let Ok(found) = self.light.read().await
            && found != raw
        {
            tracing::info!(found, "backlight: changed by another program");
            self.write(level, false).await;
        }
    }

    fn owns(&mut self, raw: u32) {
        self.raw = Some(raw);
        self.shared.get_or_insert_with(|| Instant::now() + HANDOVER);
    }

    async fn write(&mut self, level: u8, at_once: bool) {
        let raw = raw_level(self.max, level);
        match self.light.run(move |b| b.set(raw).map(|()| raw)).await {
            Ok(raw) => {
                if self.refused.take().is_some() {
                    tracing::info!("backlight: writable again");
                }
                self.level = Some(level);
                self.owns(raw);
                self.next = Instant::now() + FADE_PERIOD;
            }
            Err(e) => {
                if self.refused.replace(level).is_none() {
                    tracing::warn!("backlight: {e}");
                }
                self.level = None;
                let retry = if at_once { RETRY_AT_ONCE } else { RETRY };
                self.next = Instant::now() + retry;
            }
        }
    }
}

/// Rounded up: on a backlight of a few levels, a low percentage must not switch it off.
fn raw_level(max: u32, percent: u8) -> u32 {
    let raw = (u64::from(max) * u64::from(percent)).div_ceil(100);
    u32::try_from(raw).unwrap_or(max)
}

/// Rounded down: a fade that starts there must not begin with a flash, however small.
fn percent_of(max: u32, raw: u32) -> u8 {
    let percent = u64::from(raw) * 100 / u64::from(max.max(1));
    u8::try_from(percent.min(100)).unwrap_or(100)
}

#[cfg(test)]
mod tests;
