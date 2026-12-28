//! The standby around LMS: the button that asks for it, the screen and the backlight that show it.

use std::sync::Arc;

use jiff::Zoned;
use melosik_alarm::AlarmInput;
use melosik_config::Config;
use melosik_core::alarm::SnoozeEnd;
use melosik_core::ui::Ringing;
use melosik_core::{BatteryView, HalEvent, IdleDelay, NightRules, UiUpdate};
use melosik_hal::{Backlight, InputSource};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::alarm::{self, StandbyButton};
use crate::idle;
use crate::night::{self, Activity, Senses};
use crate::power::{PowerPress, Standby};

const POWER_QUEUE: usize = 4;

pub struct Parts {
    pub inputs: Vec<Box<dyn InputSource>>,
    pub backlight: Option<Box<dyn Backlight>>,
    pub lux: watch::Receiver<Option<f32>>,
    pub ringing: watch::Receiver<Option<Ringing>>,
    pub snoozed: watch::Receiver<Option<SnoozeEnd>>,
    /// Snooze and Stop, from the buttons.
    pub alarm: mpsc::Sender<AlarmInput>,
    pub activity: Arc<Activity>,
    pub idle_delay: watch::Receiver<IdleDelay>,
    pub night_rules: watch::Receiver<NightRules>,
    pub preview: watch::Receiver<Option<u8>>,
    pub battery: watch::Receiver<Option<BatteryView>>,
    /// Whether some music comes out here, even with LMS away.
    pub streams: Box<dyn Fn() -> bool + Send>,
}

/// Starts the buttons, the night and the idle count. The [`Standby`] is for the LMS controller,
/// the sender for what else switches the power. `also` sees every input.
pub fn spawn(
    tasks: &mut JoinSet<()>,
    config: &Config,
    parts: Parts,
    now: impl Fn() -> Zoned + Send + 'static,
    post: impl Fn(UiUpdate) + Send + 'static,
    also: impl FnMut(&HalEvent) + Send + 'static,
) -> (Standby, mpsc::Sender<PowerPress>) {
    let (power, presses) = mpsc::channel(POWER_QUEUE);
    let (in_standby, standby) = watch::channel(false);
    post(night::first(&parts.night_rules.borrow(), &now()));
    let (level, levels) = watch::channel(None);
    let data_dir = config.paths.data_dir.clone();
    tasks.spawn(async move { night::keep_level(&data_dir, levels).await });
    let senses = Senses {
        rules: parts.night_rules,
        preview: parts.preview,
        lux: parts.lux,
        ringing: parts.ringing.clone(),
        standby: standby.clone(),
        snoozed: parts.snoozed.clone(),
        battery: parts.battery,
        activity: parts.activity.clone(),
        power: power.clone(),
    };
    tasks.spawn(night::run(
        senses,
        parts.backlight,
        now,
        post,
        move |percent| {
            level.send_replace(Some(percent));
        },
    ));
    let (music, musics) = watch::channel(false);
    let followed = idle::Followed {
        standby: standby.clone(),
        music: musics,
        ringing: parts.ringing.clone(),
        snoozed: parts.snoozed.clone(),
        delay: parts.idle_delay,
        activity: parts.activity.clone(),
        power: power.clone(),
    };
    tasks.spawn(idle::run(followed, parts.streams));
    let button = StandbyButton {
        ringing: parts.ringing.clone(),
        power: power.clone(),
        standby,
        activity: parts.activity.clone(),
    };
    tasks.spawn(alarm::buttons(parts.inputs, parts.alarm, button, also));
    let standby = Standby::new(presses, in_standby)
        .with_alarm(parts.ringing, parts.snoozed)
        .with_music(music)
        .with_activity(parts.activity);
    (standby, power)
}
