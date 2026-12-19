//! What the screen needs from the rest of the app: the backend, the screen size, the updates
//! from the io thread and the volume the knob shows.

use std::mem::discriminant;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::AcqRel, Ordering::Release};
use std::sync::{Arc, Mutex, PoisonError};

use melosik_config::{Backend, Display};
use melosik_core::{HalEvent, UiUpdate};
use melosik_ui::{CoverPixels, ScreenInfo, WallClock};
use tokio::sync::{mpsc, watch};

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
    scheduled: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Bridge {
    /// `wake` asks the UI thread to call [`Bridge::take`]; it must not block.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            pending: Mutex::default(),
            cover: Mutex::default(),
            scheduled: AtomicBool::new(false),
            wake: Box::new(wake),
        })
    }

    pub fn post(&self, update: UiUpdate) {
        {
            let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            match pending
                .iter_mut()
                .find(|u| discriminant(*u) == discriminant(&update))
            {
                Some(slot) => *slot = update,
                None => pending.push(update),
            }
        }
        self.schedule();
    }

    pub fn post_cover(&self, cover: Option<CoverPixels>) {
        *self.cover.lock().unwrap_or_else(PoisonError::into_inner) = Some(cover);
        self.schedule();
    }

    fn schedule(&self) {
        if !self.scheduled.swap(true, AcqRel) {
            (self.wake)();
        }
    }

    pub fn take(&self) -> Vec<UiUpdate> {
        self.scheduled.store(false, Release);
        std::mem::take(&mut *self.pending.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The latest cover posted since the last call, if any. Clearing the flag here too can
    /// only cost an extra wake-up, never a lost one.
    pub fn take_cover(&self) -> Option<Option<CoverPixels>> {
        self.scheduled.store(false, Release);
        self.cover
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// Volume points per knob notch, shown at once; LMS still sets the volume that plays.
pub const KNOB_STEP: i32 = 2;

/// The volume the banner shows: the last one LMS set, moved by the knob until LMS answers.
#[derive(Default)]
pub struct ShownVolume {
    level: Option<u8>,
}

impl ShownVolume {
    /// Returns the volume to show; the first one LMS sends at connection is not shown.
    pub fn lms(&mut self, volume: u8) -> Option<u8> {
        let show = self.level.is_some_and(|l| l != volume);
        self.level = Some(volume);
        show.then_some(volume)
    }

    /// Nothing to show before LMS has told the volume.
    pub fn turn(&mut self, notches: i32) -> Option<u8> {
        let level = i32::from(self.level?);
        let next = u8::try_from((level + notches * KNOB_STEP).clamp(0, 100)).ok()?;
        self.level = Some(next);
        Some(next)
    }
}

/// The knob turns of an input event, for [`volume`].
pub fn knob_to(turns: mpsc::Sender<i32>) -> impl FnMut(&HalEvent) + Send {
    move |event| {
        if let HalEvent::Knob { delta } = event
            && turns.try_send(*delta).is_err()
        {
            tracing::debug!("knob: busy, turn dropped");
        }
    }
}

/// Posts the volume banner when LMS changes the volume or the knob turns.
pub async fn volume(
    mut lms: watch::Receiver<Option<u8>>,
    mut turns: mpsc::Receiver<i32>,
    bridge: Arc<Bridge>,
) {
    let mut shown = ShownVolume::default();
    let mut lms_open = true;
    // With no input configured or opened, the turns close at start: LMS still moves the volume.
    let mut turns_open = true;
    while lms_open || turns_open {
        let show = tokio::select! {
            changed = lms.changed(), if lms_open => match changed {
                Ok(()) => (*lms.borrow_and_update()).and_then(|v| shown.lms(v)),
                Err(_) => {
                    lms_open = false;
                    None
                }
            },
            turn = turns.recv(), if turns_open => match turn {
                Some(notches) => shown.turn(notches),
                None => {
                    turns_open = false;
                    None
                }
            },
        };
        if let Some(v) = show {
            bridge.post(UiUpdate::Volume(v));
        }
    }
}

#[cfg(test)]
mod tests;
