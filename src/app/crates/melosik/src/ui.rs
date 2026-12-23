//! What the screen needs from the rest of the app: the backend, the screen size, the updates
//! from the io thread and the volume the knob shows.

use std::collections::HashMap;
use std::mem::discriminant;
use std::path::Path;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering::AcqRel, Ordering::Relaxed, Ordering::Release};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use jiff::Timestamp;
use melosik_alarm::{LocalAlarm, Upcoming};
use melosik_config::{Backend, Display};
use melosik_core::{
    AlarmDay, ConnectionState, HalEvent, Lane, LmsAlarm, LmsAnswer, LmsFailure, LmsReply,
    NextAlarm, Ringing, UiUpdate,
};
use melosik_ui::{CoverPixels, ScreenInfo, WallClock};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use crate::alarm::TellAlarm;
use crate::night::Activity;
use crate::thumbs::{Thumb, ThumbKey};

/// Where the kernel puts the DRM devices, and where Slint's linuxkms backend looks for one.
pub const DRI: &str = "/dev/dri";

/// The variables Slint reads to pick and open its backend.
#[derive(Clone, Copy, Debug, Default)]
pub struct SlintEnv<'a> {
    /// `SLINT_BACKEND`.
    pub backend: Option<&'a str>,
    /// `SLINT_DRM_DEVICE` is set: Slint opens that device, not one under [`DRI`].
    pub drm_device: bool,
    /// `SLINT_BACKEND_LINUXFB` is set: Slint draws to the framebuffer, without DRM.
    pub linuxfb: bool,
}

/// The Slint backend to ask for; `None` lets Slint pick, reading `SLINT_BACKEND` itself.
/// linuxkms without a DRM card fails inside Slint with an unclear error: it is refused here.
pub fn backend(
    display: &Display,
    env: SlintEnv<'_>,
    dri: &Path,
) -> Result<Option<&'static str>, String> {
    let wanted = match display.backend {
        Backend::Auto => None,
        Backend::Linuxkms => Some("linuxkms"),
        Backend::Winit => Some("winit"),
    };
    let kms = match wanted {
        Some(name) => name == "linuxkms",
        None => env.backend.is_some_and(|e| e.starts_with("linuxkms")),
    };
    if kms && !env.drm_device && !env.linuxfb && !has_drm_card(dri) {
        return Err(format!(
            "display: linuxkms needs a DRM device, there is none in {}",
            dri.display()
        ));
    }
    Ok(wanted)
}

fn has_drm_card(dri: &Path) -> bool {
    std::fs::read_dir(dri).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("card"))
    })
}

/// The `SLINT_KMS_ROTATION` to set for the configured rotation; one already set wins.
pub fn kms_rotation(display: &Display, env: Option<&str>) -> Option<String> {
    (display.rotation != 0 && env.is_none()).then(|| display.rotation.to_string())
}

/// The screen for the theme scale, and the forced scale, from the window size in pixels.
pub fn screen(display: &Display, width_px: u32, height_px: u32) -> (ScreenInfo, Option<f32>) {
    // A diagonal in millimetres and a scale factor: f32 is plenty.
    #[allow(clippy::cast_possible_truncation)]
    let info = ScreenInfo {
        width_px,
        height_px,
        diagonal_mm: display.diagonal_mm.map(|d| d as f32),
    };
    #[allow(clippy::cast_possible_truncation)]
    (info, display.scale.map(|s| s as f32))
}

/// Tells when the window size changed, so that the layout is picked again.
#[derive(Default)]
pub struct Fit {
    size: Option<(u32, u32)>,
}

impl Fit {
    pub fn changed(&mut self, width_px: u32, height_px: u32) -> bool {
        let size = Some((width_px, height_px));
        let changed = width_px > 0 && height_px > 0 && self.size != size;
        if changed {
            self.size = size;
        }
        changed
    }
}

pub fn wall_clock(now: &jiff::Zoned) -> WallClock {
    // Calendar fields of a valid date: all fit in a u8.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    WallClock {
        weekday: now.weekday().to_monday_zero_offset() as u8,
        day: now.day() as u8,
        month: now.month() as u8,
        hour: now.hour() as u8,
        minute: now.minute() as u8,
    }
}

/// The updates waiting for the UI thread, one per kind: a burst from the io thread costs one
/// wake-up and the UI applies only the latest of each. The cover comes apart, already as
/// pixels: the UI thread never sees encoded art.
pub struct Bridge {
    pending: Mutex<Vec<UiUpdate>>,
    /// `Some(None)`: the track has no cover to show.
    cover: Mutex<Option<Option<CoverPixels>>>,
    /// The latest of each thumbnail posted since the UI took them.
    thumbs: Mutex<HashMap<ThumbKey, Thumb>>,
    scheduled: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Bridge {
    /// `wake` asks the UI thread to call [`Bridge::take_with_cover`]; it must not block.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            pending: Mutex::default(),
            cover: Mutex::default(),
            thumbs: Mutex::default(),
            scheduled: AtomicBool::new(false),
            wake: Box::new(wake),
        })
    }

    pub fn post(&self, update: UiUpdate) {
        {
            let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            match pending.iter_mut().find(|u| same_slot(u, &update)) {
                Some(kept) if older(kept, &update) => {}
                Some(slot) => *slot = merged(slot, update),
                None => pending.push(update),
            }
        }
        self.schedule();
    }

    pub fn post_cover(&self, cover: Option<CoverPixels>) {
        *self.cover.lock().unwrap_or_else(PoisonError::into_inner) = Some(cover);
        self.schedule();
    }

    pub fn post_thumb(&self, key: ThumbKey, thumb: Thumb) {
        self.thumbs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, thumb);
        self.schedule();
    }

    fn schedule(&self) {
        if !self.scheduled.swap(true, AcqRel) {
            (self.wake)();
        }
    }

    /// The updates, and the latest cover posted since the last call, if any.
    pub fn take_with_cover(&self) -> (Vec<UiUpdate>, Option<Option<CoverPixels>>) {
        // The cover first: its track is posted before it, so it is in the updates taken next.
        // The other way round, a cover posted in between would come without its track.
        let cover = self.take_cover();
        (self.take(), cover)
    }

    fn take(&self) -> Vec<UiUpdate> {
        self.scheduled.store(false, Release);
        std::mem::take(&mut *self.pending.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Clearing the flag here too can only cost an extra wake-up, never a lost one.
    fn take_cover(&self) -> Option<Option<CoverPixels>> {
        self.scheduled.store(false, Release);
        self.cover
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    pub fn take_thumbs(&self) -> HashMap<ThumbKey, Thumb> {
        self.scheduled.store(false, Release);
        std::mem::take(&mut *self.thumbs.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Volume points per knob notch, shown at once; LMS still sets the volume that plays.
pub const KNOB_STEP: i32 = melosik_ui::VOLUME_STEP;

/// How long the knob keeps the last word after a notch: LMS sends the status 1.3 s after the
/// change, and the ones read in between still carry the volume from before.
pub const KNOB_HOLD: Duration = Duration::from_millis(2500);

/// The player volume as the LMS status tells it: the preference, which the fades LMS plays on
/// a pause or a track start leave alone, unlike the volume frames sent to the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LmsVolume {
    /// Counts the losses of the server: one may be over before the banner task sees it.
    losses: u32,
    level: Option<u8>,
}

impl LmsVolume {
    /// Returns whether `update` changed anything.
    pub fn follow(&mut self, update: &UiUpdate) -> bool {
        match update {
            UiUpdate::Connection(state) => {
                let lost = !matches!(state, ConnectionState::Connected { .. });
                if lost && self.level.is_some() {
                    self.losses = self.losses.wrapping_add(1);
                    self.level = None;
                    return true;
                }
                false
            }
            UiUpdate::NowPlaying(now) if self.level != Some(now.volume) => {
                self.level = Some(now.volume);
                true
            }
            _ => false,
        }
    }
}

/// The volume the banner shows: the last one LMS told, moved by the knob while it turns.
#[derive(Default)]
pub struct ShownVolume {
    level: Option<u8>,
    lms: LmsVolume,
    turning: bool,
}

impl ShownVolume {
    /// Returns the volume to show; the first one after a connection is not shown.
    pub fn lms(&mut self, told: LmsVolume) -> Option<u8> {
        if told.losses != self.lms.losses || told.level.is_none() {
            self.level = None;
            self.turning = false;
        }
        self.lms = told;
        self.agree()
    }

    /// Nothing to show before LMS has told the volume.
    pub fn turn(&mut self, notches: i32) -> Option<u8> {
        let level = i32::from(self.level?);
        let next = u8::try_from((level + notches * KNOB_STEP).clamp(0, 100)).ok()?;
        self.level = Some(next);
        self.turning = true;
        Some(next)
    }

    /// The knob rests: LMS has the last word again, a step it refused included.
    pub fn settle(&mut self) -> Option<u8> {
        self.turning = false;
        self.agree()
    }

    fn agree(&mut self) -> Option<u8> {
        if self.turning || self.level == self.lms.level {
            return None;
        }
        let known = self.level.is_some();
        self.level = self.lms.level;
        self.level.filter(|_| known)
    }
}

/// The knob turns of an input event, to each of `turns`: the banner in [`volume`] and the
/// steps sent to LMS. While `taken`, they go to the screen only. The turn that lights the
/// screen at night does nothing else.
pub fn knob_to(
    turns: Vec<mpsc::Sender<i32>>,
    activity: Arc<Activity>,
    taken: Arc<AtomicBool>,
    bridge: Arc<Bridge>,
) -> impl FnMut(&HalEvent) + Send {
    move |event| {
        let used = matches!(
            event,
            HalEvent::Knob { .. } | HalEvent::Button { pressed: true, .. }
        );
        let wakes = used && activity.touched();
        if let HalEvent::Knob { delta } = event
            && !wakes
        {
            if taken.load(Relaxed) {
                bridge.post(UiUpdate::Knob(*delta));
                return;
            }
            for to in &turns {
                if to.try_send(*delta).is_err() {
                    tracing::debug!("knob: busy, turn dropped");
                }
            }
        }
    }
}

/// Posts the volume banner when the volume set in LMS changes or the knob turns.
pub async fn volume(
    mut lms: watch::Receiver<LmsVolume>,
    mut turns: mpsc::Receiver<i32>,
    bridge: Arc<Bridge>,
) {
    let mut shown = ShownVolume::default();
    let mut lms_open = true;
    // With no input configured or opened, the turns close at start: LMS still moves the volume.
    let mut turns_open = true;
    let mut hold = pin!(tokio::time::sleep(Duration::ZERO));
    while lms_open || turns_open {
        let show = tokio::select! {
            changed = lms.changed(), if lms_open => match changed {
                Ok(()) => shown.lms(*lms.borrow_and_update()),
                Err(_) => {
                    lms_open = false;
                    None
                }
            },
            turn = turns.recv(), if turns_open => match turn {
                Some(notches) => {
                    hold.as_mut().reset(Instant::now() + KNOB_HOLD);
                    shown.turn(notches)
                }
                None => {
                    turns_open = false;
                    None
                }
            },
            () = hold.as_mut(), if shown.turning => shown.settle(),
        };
        if let Some(v) = show {
            bridge.post(UiUpdate::Volume(v));
        }
    }
}

/// The card for a ring, in the zone the deadline was computed in; its day is relative to
/// the local date of `now`.
fn next_alarm(next: &Upcoming, now: SystemTime) -> Option<NextAlarm> {
    let zone = &next.zone;
    let at = Timestamp::try_from(next.at).ok()?.to_zoned(zone.clone());
    let today = Timestamp::try_from(now).ok()?.to_zoned(zone.clone()).date();
    let day = match (at.date() - today).get_days() {
        ..=0 => AlarmDay::Today,
        1 => AlarmDay::Tomorrow,
        _ => AlarmDay::Weekday(at.weekday().to_monday_zero_offset().try_into().ok()?),
    };
    // Calendar fields of a valid time: both fit in a u8.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(NextAlarm {
        hour: at.hour() as u8,
        minute: at.minute() as u8,
        day,
        source: next.station.clone().unwrap_or_default(),
        built_in: next.built_in,
    })
}

/// How often the card is recomputed: the day it shows changes at midnight, and the alarm
/// loop publishes nothing then.
const NEXT_ALARM_REFRESH: Duration = Duration::from_secs(60);

/// Posts the next-alarm card when the alarm loop moves its deadline and when the relative
/// day changes; no alarm hides the card.
pub async fn next_alarm_card(
    mut upcoming: watch::Receiver<Option<Upcoming>>,
    bridge: Arc<Bridge>,
    clock: impl Fn() -> SystemTime,
) {
    let mut tick = tokio::time::interval(NEXT_ALARM_REFRESH);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut posted: Option<Option<NextAlarm>> = None;
    loop {
        // Cloned so the alarm loop is never held up by the computation below.
        let next = upcoming.borrow_and_update().clone();
        let card = next.and_then(|u| next_alarm(&u, clock()));
        if posted.as_ref() != Some(&card) {
            bridge.post(UiUpdate::NextAlarm(card.clone()));
            posted = Some(card);
        }
        // Without a card there is no day to refresh: no wake-up.
        let shown = matches!(posted, Some(Some(_)));
        tokio::select! {
            changed = upcoming.changed() => if changed.is_err() { return },
            _ = tick.tick(), if shown => {}
        }
    }
}

/// Posts the alarm list, the player's switch for all of them, the ringing state, the snooze
/// length and the default volume from the local alarm, so that the ring screen shows and the
/// list is up to date without the network or the controller.
pub async fn alarm_screen(
    mut alarms: watch::Receiver<Vec<LocalAlarm>>,
    mut alarms_on: watch::Receiver<bool>,
    mut ringing: watch::Receiver<Option<Ringing>>,
    mut snooze: watch::Receiver<Duration>,
    mut default_volume: watch::Receiver<Option<u8>>,
    bridge: Arc<Bridge>,
) {
    alarms.mark_changed();
    alarms_on.mark_changed();
    ringing.mark_changed();
    snooze.mark_changed();
    default_volume.mark_changed();
    loop {
        tokio::select! {
            // Published before the list: otherwise alarms held off by the switch show as on for a
            // moment.
            biased;
            changed = alarms_on.changed() => {
                if changed.is_err() {
                    return;
                }
                let on = *alarms_on.borrow_and_update();
                bridge.post(UiUpdate::AlarmsOn(on));
            }
            changed = alarms.changed() => {
                if changed.is_err() {
                    return;
                }
                let list = alarms.borrow_and_update().iter().map(LmsAlarm::from).collect();
                bridge.post(UiUpdate::Alarms(list));
            }
            changed = ringing.changed() => {
                if changed.is_err() {
                    return;
                }
                let ring = ringing.borrow_and_update().clone();
                bridge.post(UiUpdate::AlarmRinging(ring));
            }
            changed = snooze.changed() => {
                if changed.is_err() {
                    return;
                }
                let minutes = snooze.borrow_and_update().as_secs().div_ceil(60);
                let minutes = u32::try_from(minutes).unwrap_or(u32::MAX);
                bridge.post(UiUpdate::SnoozeMinutes(minutes));
            }
            changed = default_volume.changed() => {
                if changed.is_err() {
                    return;
                }
                let volume = *default_volume.borrow_and_update();
                bridge.post(UiUpdate::AlarmDefaultVolume(volume));
            }
        }
    }
}

/// A change made from the screen and accepted by LMS: the local copy is read again without
/// waiting for the event LMS sends over a second later. A failed change may still have been
/// made, or half made: only the server's list tells.
pub fn alarms_changed(update: &UiUpdate) -> bool {
    matches!(
        update,
        UiUpdate::Answer(LmsAnswer {
            ticket,
            result: Ok(LmsReply::Done | LmsReply::AlarmId(_))
                | Err(
                    LmsFailure::Failed(_)
                    | LmsFailure::AlarmLeft { .. }
                    | LmsFailure::AlarmsLeftOff(_),
                ),
        }) if matches!(ticket.lane, Lane::Alarms | Lane::AlarmDefault)
    )
}

/// What the LMS controller posts to the screen, waking the alarm sync after an alarm change and
/// telling [`volume`] the volume LMS holds.
pub fn post_with_resync(
    bridge: Arc<Bridge>,
    alarm: TellAlarm,
    volume: watch::Sender<LmsVolume>,
) -> impl Fn(UiUpdate) + Send {
    move |update| {
        volume.send_if_modified(|v| v.follow(&update));
        if alarms_changed(&update) {
            alarm.resync();
        }
        bridge.post(update);
    }
}

/// One pending update of each kind, and one answer per lane. The alarms keep them all: each may
/// tell that an alarm on screen will not ring.
fn same_slot(a: &UiUpdate, b: &UiUpdate) -> bool {
    match (a, b) {
        (UiUpdate::Answer(a), UiUpdate::Answer(b)) => {
            a.ticket.lane == b.ticket.lane && a.ticket.lane != Lane::Alarms
        }
        _ => discriminant(a) == discriminant(b),
    }
}

/// Notches add up; anything else is its latest value.
fn merged(kept: &UiUpdate, update: UiUpdate) -> UiUpdate {
    match (kept, update) {
        (UiUpdate::Knob(turned), UiUpdate::Knob(more)) => {
            UiUpdate::Knob(turned.saturating_add(more))
        }
        (_, update) => update,
    }
}

/// A screen only reads the latest answer of its lane: an older one never replaces it.
fn older(kept: &UiUpdate, update: &UiUpdate) -> bool {
    match (kept, update) {
        (UiUpdate::Answer(kept), UiUpdate::Answer(new)) => new.ticket.seq < kept.ticket.seq,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
