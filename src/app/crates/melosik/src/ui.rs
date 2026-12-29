//! What the screen needs from the rest of the app: the backend, the screen size, the updates
//! from the io thread and where the knob turns go.

use std::collections::HashMap;
use std::mem::discriminant;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::AcqRel, Ordering::Relaxed, Ordering::Release};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use jiff::Timestamp;
use melosik_alarm::{KnobOf, LocalAlarm, Upcoming};
use melosik_config::{Backend, Display};
use melosik_core::{
    AlarmDay, AlarmsOwner, ButtonId, HalEvent, Lane, LmsAlarm, LmsAnswer, LmsFailure, LmsReply,
    NextAlarm, Ringing, SnoozeEnd, UiUpdate,
};
use melosik_ui::{CoverPixels, ScreenInfo, WallClock};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use crate::alarm::TellAlarm;
use crate::commands::ToLms;
use crate::knob::KNOB_STEP;
use crate::night::Activity;
use crate::power::{Alarm, AlarmPhase};
use crate::thumbs::{Thumb, ThumbKey};
use crate::turns::Turns;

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
        year: now.year(),
        hour: now.hour() as u8,
        minute: now.minute() as u8,
    }
}

/// The local day, as the last searches are dated.
pub fn day_number(now: &jiff::Zoned) -> i64 {
    // Calendar fields of a valid date: all fit in a u8.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    melosik_core::day_number(now.year(), now.month() as u8, now.day() as u8)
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

/// Where the knob turns go while an alarm rings.
pub struct RingKnob {
    pub of: watch::Receiver<KnobOf>,
    pub turns: Arc<Turns>,
    pub alarm: Alarm,
}

/// The knob turns of an input event, to the LMS controller, or straight to the alarm while its
/// own sound rings: that one is heard without a server. While `taken`, they go to the screen only,
/// unless a ring covers it. A press of the knob goes to the screen, whose key it is, or to the
/// controller without one; from a ring to the end of its alarm it does nothing: the hand looks for
/// the snooze button. What lights the screen at night does nothing else. The standby button is no
/// touch here: see [`crate::alarm::StandbyButton`].
pub fn knob_to(
    turns: mpsc::Sender<i32>,
    to_lms: mpsc::Sender<ToLms>,
    activity: Arc<Activity>,
    taken: Arc<AtomicBool>,
    bridge: Arc<Bridge>,
    ring: RingKnob,
) -> impl FnMut(&HalEvent) + Send {
    move |event| {
        let used = match event {
            HalEvent::Knob { .. } => true,
            HalEvent::Button { id, pressed } => *pressed && *id != ButtonId::Standby,
            _ => false,
        };
        let wakes = used && activity.touched();
        if let HalEvent::Button {
            id: ButtonId::KnobButton,
            pressed: true,
        } = event
            && !wakes
            && ring.alarm.phase() == AlarmPhase::Quiet
        {
            if !activity.screenless() {
                bridge.post(UiUpdate::PlayPause);
            } else if to_lms.try_send(ToLms::Toggle(Instant::now())).is_err() {
                tracing::debug!("knob: busy, press dropped");
            }
        }
        if let HalEvent::Knob { delta } = event
            && !wakes
        {
            let of = *ring.of.borrow();
            if of == KnobOf::Ring {
                ring.turns.add(delta.saturating_mul(KNOB_STEP));
                return;
            }
            if of == KnobOf::Music && taken.load(Relaxed) {
                bridge.post(UiUpdate::Knob(*delta));
                return;
            }
            if turns.try_send(*delta).is_err() {
                tracing::debug!("knob: busy, turn dropped");
            }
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

/// Posts the alarm list, the player's switch for all of them, the ringing state, the end of the
/// snooze, its length and the default volume from the local alarm, so that the ring screen shows
/// and the list is up to date without the network or the controller.
pub async fn alarm_screen(
    mut alarms: watch::Receiver<Vec<LocalAlarm>>,
    mut owner: watch::Receiver<AlarmsOwner>,
    mut alarms_on: watch::Receiver<bool>,
    (mut ringing, mut snoozed): (
        watch::Receiver<Option<Ringing>>,
        watch::Receiver<Option<SnoozeEnd>>,
    ),
    mut snooze: watch::Receiver<Duration>,
    mut default_volume: watch::Receiver<Option<u8>>,
    bridge: Arc<Bridge>,
) {
    alarms.mark_changed();
    owner.mark_changed();
    alarms_on.mark_changed();
    ringing.mark_changed();
    snoozed.mark_changed();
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
            // After the list it goes with.
            changed = owner.changed() => {
                if changed.is_err() {
                    return;
                }
                let owner = owner.borrow_and_update().clone();
                bridge.post(UiUpdate::AlarmsOf(owner));
            }
            changed = ringing.changed() => {
                if changed.is_err() {
                    return;
                }
                let ring = ringing.borrow_and_update().clone();
                // Told before the ring screen goes: the clock under it would first show the next
                // alarm.
                if ring.is_none() {
                    let end = *snoozed.borrow_and_update();
                    bridge.post(UiUpdate::Snoozed(end));
                }
                bridge.post(UiUpdate::AlarmRinging(ring));
            }
            // After the ring, which covers the clock before the snooze it ends leaves it.
            changed = snoozed.changed() => {
                if changed.is_err() {
                    return;
                }
                let end = *snoozed.borrow_and_update();
                bridge.post(UiUpdate::Snoozed(end));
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
                    | LmsFailure::TimedOut
                    | LmsFailure::AlarmLeft { .. }
                    | LmsFailure::AlarmsLeftOff(_),
                ),
        }) if matches!(ticket.lane, Lane::Alarms | Lane::AlarmDefault)
    )
}

/// What the LMS controller posts to the screen, waking the alarm sync after an alarm
/// change.
pub fn post_with_resync(bridge: Arc<Bridge>, alarm: TellAlarm) -> impl Fn(UiUpdate) + Send {
    move |update| {
        if alarms_changed(&update) {
            alarm.resync();
        }
        bridge.post(update);
    }
}

/// One pending update of each kind, and one answer per lane. Some lanes keep them all, or a later
/// answer would hide an alarm that will not ring, a failed command, or the end of a command that
/// changes the queue, which would then wait for it. A stalled UI thread sends nothing more, so
/// only the commands already queued can pile up.
fn same_slot(a: &UiUpdate, b: &UiUpdate) -> bool {
    match (a, b) {
        (UiUpdate::Answer(a), UiUpdate::Answer(b)) => {
            a.ticket.lane == b.ticket.lane
                && match a.ticket.lane {
                    Lane::Alarms => false,
                    Lane::ItemRun | Lane::Queue | Lane::Browse => a.ticket.seq == b.ticket.seq,
                    _ => true,
                }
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

/// Where one answer per lane is kept, the screen only reads the latest: an older one never
/// replaces it.
fn older(kept: &UiUpdate, update: &UiUpdate) -> bool {
    match (kept, update) {
        (UiUpdate::Answer(kept), UiUpdate::Answer(new)) => new.ticket.seq < kept.ticket.seq,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
