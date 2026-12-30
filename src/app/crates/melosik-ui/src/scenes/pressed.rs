//! One screen per kind of key and row, with a finger on it.

use super::Scene;
use super::settings::{OPTIONAL, Setting, middle, wide_middle};
use crate::scale::{Layout, layout_for};
use std::time::Duration;

/// Where the finger is, in the 720 square the screens are drawn in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finger {
    pub at: (f32, f32),
    /// Where the wide form of the page has moved what is under it, from the left edge of the
    /// screen, or from the right one when negative.
    pub wide_at: Option<(f32, f32)>,
    /// The same on a strip, whose height is 594 units; without it, the finger stays where a
    /// centered square would have it.
    pub strip_at: Option<(f32, f32)>,
    /// The finger has left after a tap: what is left is the mark of an unanswered action.
    pub lifted: bool,
    /// After a whole tap at the same place, which only shows the key.
    pub again: bool,
    /// How long it has been down.
    pub since: Duration,
}

impl Finger {
    /// The position in a `width`×`height` window, the square being centered in it.
    pub fn on(self, width: u32, height: u32) -> (f32, f32) {
        let side = width.min(height);
        let (moved, units) = match layout_for(width, height) {
            Layout::Wide => (self.wide_at, 720.0),
            Layout::Strip => (self.strip_at, 594.0),
            _ => (None, 720.0),
        };
        if let Some((x, y)) = moved {
            let unit = side as f32 / units;
            let edge = if x < 0.0 { width as f32 } else { 0.0 };
            return (edge + x * unit, y * unit);
        }
        let place = |p: f32, whole: u32| (whole - side) as f32 / 2.0 + p * side as f32 / 720.0;
        (place(self.at.0, width), place(self.at.1, height))
    }

    pub(super) const fn on_strip(self, x: f32, y: f32) -> Finger {
        Finger {
            strip_at: Some((x, y)),
            ..self
        }
    }
}

const fn held(x: f32, y: f32) -> Finger {
    Finger {
        at: (x, y),
        wide_at: None,
        strip_at: None,
        lifted: false,
        again: false,
        // Past the delay of a scrolling list.
        since: Duration::from_millis(200),
    }
}

pub(super) const fn held_wide(at: (f32, f32), wide_at: (f32, f32)) -> Finger {
    Finger {
        wide_at: Some(wide_at),
        ..held(at.0, at.1)
    }
}

/// Long enough to fill about half of a block held a second.
const fn half_held(x: f32, y: f32) -> Finger {
    Finger {
        since: Duration::from_millis(650),
        ..held(x, y)
    }
}

const fn tapped(x: f32, y: f32) -> Finger {
    Finger {
        lifted: true,
        ..held(x, y)
    }
}

const fn tapped_then_held(x: f32, y: f32) -> Finger {
    Finger {
        again: true,
        ..held(x, y)
    }
}

const PRESSED: &[(&str, &str, Finger)] = &[
    (
        "pressed-header",
        "now-playing",
        held_wide((660.0, 44.0), (-60.0, 44.0)).on_strip(60.0, 44.0),
    ),
    (
        "pressed-play",
        "now-playing",
        held_wide((360.0, 620.0), (930.0, 620.0)).on_strip(972.0, 403.0),
    ),
    (
        "pressed-skip-key",
        "now-playing",
        held_wide((508.0, 650.0), (1080.0, 620.0)).on_strip(1117.0, 403.0),
    ),
    (
        "pressed-card",
        "clock-day",
        held_wide((180.0, 540.0), (-186.0, 244.0)).on_strip(-540.0, 290.0),
    ),
    (
        "pressed-menu-power",
        "menu",
        held_wide((60.0, 44.0), (60.0, 44.0)).on_strip(110.0, 44.0),
    ),
    (
        "pressed-menu-clock",
        "menu",
        held_wide((184.0, 242.0), (184.0, 272.0)).on_strip(160.0, 400.0),
    ),
    (
        "pressed-menu-now",
        "menu",
        held_wide((536.0, 246.0), (-300.0, 272.0)).on_strip(480.0, 480.0),
    ),
    (
        "pressed-menu-queue",
        "menu",
        held_wide((184.0, 472.0), (150.0, 560.0)).on_strip(790.0, 480.0),
    ),
    (
        "pressed-home-row",
        "browse",
        held(300.0, 160.0).on_strip(400.0, 137.0),
    ),
    (
        "pressed-search-field",
        "search",
        held(400.0, 44.0).on_strip(700.0, 44.0),
    ),
    (
        "pressed-search-row",
        "search",
        held(360.0, 150.0).on_strip(400.0, 238.0),
    ),
    (
        "pressed-list-row",
        "browse-albums-list",
        held(360.0, 250.0).on_strip(400.0, 238.0),
    ),
    (
        "pressed-grid-cell",
        "browse-albums-grid",
        held_wide((126.0, 207.0), (384.0, 207.0)),
    ),
    (
        "pressed-dots",
        "browse-albums-list",
        held_wide((672.0, 250.0), (-48.0, 250.0)).on_strip(894.0, 238.0),
    ),
    (
        "pressed-sheet-key",
        "album-menu",
        held_wide((360.0, 540.0), (360.0, 628.0)).on_strip(560.0, 360.0),
    ),
    (
        "pressed-sheet-row",
        "album-menu",
        held_wide((360.0, 668.0), (-300.0, 506.0)).on_strip(800.0, 495.0),
    ),
    (
        "pressed-sheet-close",
        "album-menu",
        held_wide((660.0, 412.0), (660.0, 500.0)).on_strip(1490.0, 228.0),
    ),
    (
        "pressed-sheet-retry",
        "sheet-unreachable",
        held_wide((360.0, 636.0), (614.0, 636.0)).on_strip(950.0, 512.0),
    ),
    (
        "pressed-now-block",
        "now-playing",
        held_wide((360.0, 250.0), (320.0, 400.0)).on_strip(385.0, 450.0),
    ),
    (
        "pressed-pick-row",
        "pick-favorites",
        held(360.0, 459.0).on_strip(500.0, 238.0),
    ),
    (
        "pressed-queue-row",
        "queue",
        held(360.0, 355.0).on_strip(400.0, 238.0),
    ),
    (
        "pressed-alarm-row",
        "alarms-six",
        held(360.0, 285.0).on_strip(400.0, 137.0),
    ),
    (
        "pressed-text-key",
        "alarms-six",
        held(360.0, 645.0).on_strip(-180.0, 44.0),
    ),
    (
        "pressed-step-key",
        "alarm-edit",
        held_wide((201.0, 130.0), (148.0, 310.0)).on_strip(230.0, 143.0),
    ),
    (
        "pressed-day-key",
        "alarm-edit",
        held_wide((76.0, 437.0), (588.0, 204.0)).on_strip(905.0, 187.0),
    ),
    (
        "pressed-volume-key",
        "alarm-volume-own",
        held_wide((504.0, 385.0), (-216.0, 386.0)).on_strip(-216.0, 360.0),
    ),
    (
        "pressed-snooze",
        "ringing",
        held(360.0, 360.0).on_strip(-420.0, 170.0),
    ),
    (
        "pressed-stop",
        "ringing",
        held(360.0, 587.0).on_strip(-420.0, 430.0),
    ),
    (
        "pressed-night-stop",
        "night-amber-ringing",
        held(360.0, 587.0).on_strip(-420.0, 430.0),
    ),
    (
        "pressed-snooze-stop",
        "clock-snooze",
        half_held(360.0, 548.0).on_strip(-420.0, 430.0),
    ),
    (
        "pressed-snooze-stop-network-down",
        "clock-snooze-network-down-fr",
        half_held(360.0, 572.0).on_strip(-420.0, 430.0),
    ),
    (
        "night-amber-snooze-asked",
        "night-amber-snooze",
        tapped(360.0, 300.0),
    ),
    (
        "night-white-snooze-asked",
        "night-white-snooze",
        tapped(360.0, 300.0),
    ),
    (
        "night-red-snooze-asked",
        "night-red-snooze",
        tapped(360.0, 300.0),
    ),
    (
        "night-amber-snooze-asked-fr",
        "night-amber-snooze-fr",
        tapped(360.0, 300.0),
    ),
    (
        "night-white-snooze-asked-fr",
        "night-white-snooze-fr",
        tapped(360.0, 300.0),
    ),
    (
        "night-red-snooze-asked-fr",
        "night-red-snooze-fr",
        tapped(360.0, 300.0),
    ),
    (
        "pressed-night-snooze-stop",
        "night-amber-snooze",
        tapped_then_held(360.0, 600.0).on_strip(-420.0, 430.0),
    ),
    (
        "pressed-preview-key",
        "night-preview-amber",
        held(360.0, 648.0).on_strip(950.0, 533.0),
    ),
    (
        "pressed-preview-close",
        "night-preview-amber",
        held_wide((60.0, 44.0), (60.0, 44.0)).on_strip(60.0, 44.0),
    ),
    (
        "pressed-server-row",
        "server-list",
        held(360.0, 253.0).on_strip(400.0, 238.0),
    ),
    (
        "pressed-network-row",
        "network-list",
        held(360.0, 356.0).on_strip(400.0, 238.0),
    ),
    (
        "pressed-network-banner",
        "clock-network-down-fr",
        held_wide((360.0, 355.0), (300.0, 540.0)).on_strip(900.0, 132.0),
    ),
    (
        "pressed-search-again",
        "clock-no-server",
        held(300.0, 535.0).on_strip(-300.0, 235.0),
    ),
    (
        "pressed-dialog-key",
        "delete",
        held(507.0, 446.0).on_strip(1168.0, 389.0),
    ),
    (
        "pressed-waiting-row",
        "queue",
        tapped(360.0, 355.0).on_strip(400.0, 238.0),
    ),
    (
        "pressed-keyboard-key",
        "name",
        held_wide((648.0, 586.0), (-60.0, 538.0)).on_strip(-147.0, 340.0),
    ),
    (
        "pressed-keyboard-main",
        "name",
        held_wide((610.0, 676.0), (-150.0, 650.0)).on_strip(-166.0, 44.0),
    ),
    (
        "pressed-keyboard-shift",
        "password-shift",
        held_wide((648.0, 496.0), (60.0, 538.0)).on_strip(140.0, 340.0),
    ),
    (
        "pressed-keyboard-eye",
        "password-masked",
        held_wide((660.0, 44.0), (-60.0, 44.0)).on_strip(-380.0, 30.0),
    ),
    (
        "pressed-pill",
        "now-playing",
        held_wide((360.0, 44.0), (620.0, 44.0)).on_strip(970.0, 531.0),
    ),
    (
        "pressed-mode",
        "playback-sheet",
        held(360.0, 528.0).on_strip(790.0, 423.0),
    ),
    (
        "pressed-queue-mode",
        "queue",
        held(188.0, 144.0).on_strip(1260.0, 44.0),
    ),
    (
        "pressed-queue-mode-on",
        "queue-modes",
        held(188.0, 144.0).on_strip(1260.0, 44.0),
    ),
    (
        "pressed-play-all",
        "opened-album",
        held_wide((300.0, 316.0), (600.0, 146.0)).on_strip(120.0, 543.0),
    ),
    (
        "pressed-list-key",
        "opened-album",
        held_wide((562.0, 316.0), (-180.0, 146.0)).on_strip(478.0, 543.0),
    ),
];

/// Their places follow the rows of the page.
fn settings_rows() -> [(&'static str, &'static str, Finger); 3] {
    let at_end = &[Setting::Brightness, Setting::Battery];
    let waveform = wide_middle(Setting::Waveform, OPTIONAL);
    [
        (
            "pressed-settings-row",
            "settings",
            held_wide(
                (360.0, middle(Setting::Server, OPTIONAL, false)),
                wide_middle(Setting::Server, OPTIONAL),
            )
            .on_strip(1400.0, 182.0),
        ),
        (
            "pressed-settings-row-end",
            "settings-network-end",
            held_wide(
                (360.0, middle(Setting::About, at_end, true)),
                wide_middle(Setting::About, at_end),
            )
            .on_strip(1400.0, 540.0),
        ),
        (
            "pressed-switch-row",
            "settings",
            held_wide(
                (633.0, middle(Setting::Waveform, OPTIONAL, false)),
                // On the switch at every wide size.
                (545.0, waveform.1),
            )
            .on_strip(860.0, 527.0),
        ),
    ]
}

pub(super) fn all(from: &[Scene]) -> Vec<Scene> {
    PRESSED
        .iter()
        .copied()
        .chain(settings_rows())
        .map(|(name, of, finger)| {
            let source = from
                .iter()
                .find(|s| s.name == of)
                .unwrap_or_else(|| panic!("no scene {of}"));
            Scene {
                name,
                finger: Some(finger),
                ..source.clone()
            }
        })
        .collect()
}
