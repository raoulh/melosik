//! Night mode: feeds the policy of `melosik_core::Night` with the light, the time, the touches
//! and the alarm, tells the screen and drives the backlight.
//! Contract: docs/software/ui.md, "Night mode".

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use jiff::Zoned;
use melosik_config::Config;
use melosik_core::{AmbientView, FULL_PERCENT, Night, NightRules, Ringing, UiUpdate, fade};
use melosik_hal::Backlight;
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until};

use crate::{Blocking, READ_TIMEOUT};

const TICK: Duration = Duration::from_secs(1);
const FADE_PERIOD: Duration = Duration::from_millis(100);
/// A refused dim level is not worth more: the screen stays readable, only too bright.
const RETRY: Duration = Duration::from_secs(5);
/// Full brightness is waited for: an alarm rings, or a finger is on a screen still dim.
const RETRY_FULL: Duration = Duration::from_millis(500);
/// A sensor is silent after this many reads missed in a row.
const READS_MISSED: u32 = 3;

/// The touches and the knob, from the UI thread and from the inputs. Never blocks: a burst is
/// one touch.
#[derive(Debug, Default)]
pub struct Activity {
    pub(crate) seen: Notify,
    pub(crate) wakes: AtomicBool,
    screenless: AtomicBool,
}

impl Activity {
    /// True when this touch only lights the screen and must do nothing else.
    pub fn touched(&self) -> bool {
        self.seen.notify_one();
        self.wakes.load(Relaxed) && !self.screenless.load(Relaxed)
    }

    /// With nothing to light, the first notch of the knob at night is a turn like the others.
    pub fn no_screen(&self) {
        self.screenless.store(true, Relaxed);
    }
}

pub fn rules(config: &Config) -> NightRules {
    let night = &config.night;
    let hold = Duration::from_secs(u64::from(night.hold_s));
    let poll = config.light_sensor.as_ref().map_or(Duration::ZERO, |s| {
        Duration::from_millis(u64::from(s.poll_ms))
    });
    // The config checks that both are readings a sensor can give: no loss that matters.
    #[allow(clippy::cast_possible_truncation)]
    let (dark_lux, light_lux) = (night.dark_lux as f32, night.light_lux as f32);
    NightRules {
        dark_lux,
        light_lux,
        hold,
        silence: hold.max(poll * READS_MISSED),
        from: night.from.minutes,
        to: night.to.minutes,
        idle: Duration::from_secs(u64::from(night.idle_s)),
        min_percent: config.backlight.as_ref().map_or(0, |b| b.min_percent),
        max_percent: night.max_percent,
    }
}

/// What the night follows. A sender that is gone leaves its last value.
pub struct Senses {
    pub lux: watch::Receiver<Option<f32>>,
    pub ringing: watch::Receiver<Option<Ringing>>,
    pub activity: Arc<Activity>,
}

pub async fn run(
    rules: NightRules,
    senses: Senses,
    backlight: Option<Box<dyn Backlight>>,
    now: impl Fn() -> Zoned,
    post: impl Fn(UiUpdate),
) {
    let Senses {
        mut lux,
        mut ringing,
        activity,
    } = senses;
    let start = Instant::now();
    let mut night = Night::new(rules);
    let mut dimmer = backlight.map(Dimmer::new);
    let mut ticks = interval(TICK);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let (mut lux_open, mut ringing_open) = (true, true);
    let mut asleep = false;
    loop {
        let due = dimmer.as_ref().and_then(|d| d.due(night.percent()));
        tokio::select! {
            changed = ringing.changed(), if ringing_open => match changed {
                Ok(()) => {
                    let on = ringing.borrow_and_update().is_some();
                    night.ring(start.elapsed(), on);
                }
                Err(_) => ringing_open = false,
            },
            changed = lux.changed(), if lux_open => match changed {
                Ok(()) => {
                    if let Some(lux) = *lux.borrow_and_update() {
                        night.light(start.elapsed(), lux);
                    }
                }
                Err(_) => lux_open = false,
            },
            () = activity.seen.notified() => night.touch(start.elapsed()),
            _ = ticks.tick() => {}
            () = sleep_until(due.unwrap_or(start)), if due.is_some() => {}
        }
        night.update(start.elapsed(), minute_of_day(&now()));
        activity.wakes.store(night.wakes_on_touch(), Relaxed);
        if night.asleep() != asleep {
            asleep = night.asleep();
            tracing::info!(asleep, "night");
            post(UiUpdate::Ambient(AmbientView { asleep }));
        }
        if let Some(dimmer) = &mut dimmer {
            dimmer.toward(night.percent()).await;
        }
    }
}

fn minute_of_day(now: &Zoned) -> u16 {
    // Both fields of a valid time are positive and small.
    #[allow(clippy::cast_sign_loss)]
    let (hour, minute) = (now.hour() as u16, now.minute() as u16);
    hour * 60 + minute
}

/// Brings the backlight to a level, one write at a time and off the io thread.
struct Dimmer {
    light: Blocking<Box<dyn Backlight>, ()>,
    max: u32,
    /// `None` when unknown: at start, and after a failure, since a write that came back too
    /// late may still have landed.
    level: Option<u8>,
    refused: Option<u8>,
    next: Instant,
}

impl Dimmer {
    fn new(light: Box<dyn Backlight>) -> Self {
        let max = light.max();
        Self {
            light: Blocking::new(light, READ_TIMEOUT, |_| Ok(())),
            max,
            level: None,
            refused: None,
            next: Instant::now(),
        }
    }

    fn due(&self, wanted: u8) -> Option<Instant> {
        (self.level != Some(wanted)).then_some(self.next)
    }

    async fn toward(&mut self, wanted: u8) {
        if self.level == Some(wanted) {
            return;
        }
        let level = self.level.map_or(wanted, |now| fade(now, wanted));
        let paced = wanted < FULL_PERCENT || self.refused == Some(level);
        if paced && Instant::now() < self.next {
            return;
        }
        let raw = raw_level(self.max, level);
        match self.light.run(move |b| b.set(raw)).await {
            Ok(()) => {
                if self.refused.take().is_some() {
                    tracing::info!("backlight: writable again");
                }
                self.level = Some(level);
                self.next = Instant::now() + FADE_PERIOD;
            }
            Err(e) => {
                if self.refused.replace(level).is_none() {
                    tracing::warn!("backlight: {e}");
                }
                self.level = None;
                let retry = if wanted < FULL_PERCENT {
                    RETRY
                } else {
                    RETRY_FULL
                };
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

#[cfg(test)]
mod tests;
