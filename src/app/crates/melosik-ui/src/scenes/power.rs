//! The frames of the movement between the off view and the Clock.

use melosik_core::{AmbientView, BatteryView, Language, NightTheme, PlayMode, UiUpdate};

use super::battery::{LOW, SILENT, on_battery};
use super::transition::Midway;
use super::{Art, Scene, connected, model, night::night, now_playing, scene, track};
use crate::text::Lang;
use crate::{Page, PowerWay};

/// What lies on both views, besides the time and the date.
#[derive(Clone, Copy)]
struct Around {
    alarm: bool,
    paused: bool,
    night: bool,
    battery: Option<BatteryView>,
}

const ALARM: Around = Around {
    alarm: true,
    paused: false,
    night: false,
    battery: None,
};

/// `way`, `ms` after its start.
fn frame(name: &'static str, way: PowerWay, ms: f32, around: Around) -> Scene {
    let view = match (way, around.night) {
        (PowerWay::Off, true) => AmbientView::OffNight,
        (PowerWay::Off, false) => AmbientView::OffDay,
        _ => AmbientView::DayClock,
    };
    let song = around
        .paused
        .then(|| track("Teardrop", "Massive Attack", "Mezzanine"));
    let [_, _, settings, next, _] = night(NightTheme::Amber, Language::English, around.alarm);
    let mut playing = now_playing(song, 35);
    playing.mode = PlayMode::Pause;
    let mut updates = vec![
        connected(),
        UiUpdate::NowPlaying(playing),
        settings,
        next,
        UiUpdate::Ambient(view),
    ];
    updates.extend(around.battery.map(|b| UiUpdate::Battery(Some(b))));
    Scene {
        midway: Some(Midway::Power(way, ms)),
        ..scene(
            name,
            Page::Clock,
            model(Lang::En, &updates, around.paused),
            around.paused.then_some(Art::Warm),
        )
    }
}

pub(super) fn all() -> Vec<Scene> {
    use PowerWay::{Off, Wake};
    let alone = Around {
        alarm: false,
        ..ALARM
    };
    let paused = Around {
        paused: true,
        ..ALARM
    };
    let night = Around {
        night: true,
        ..ALARM
    };
    let on = |battery| Around {
        battery: Some(battery),
        ..ALARM
    };
    [
        ("wake-60", Wake, 60.0, ALARM),
        ("wake-120", Wake, 120.0, ALARM),
        ("wake-200", Wake, 200.0, ALARM),
        ("wake-300", Wake, 300.0, ALARM),
        ("wake-400", Wake, 400.0, ALARM),
        ("turn-off-0", Off, 0.0, ALARM),
        ("turn-off-50", Off, 50.0, ALARM),
        ("turn-off-100", Off, 100.0, ALARM),
        ("turn-off-150", Off, 150.0, ALARM),
        ("turn-off-200", Off, 200.0, ALARM),
        ("turn-off-250", Off, 250.0, ALARM),
        ("wake-no-alarm-200", Wake, 200.0, alone),
        ("wake-no-alarm-400", Wake, 400.0, alone),
        ("wake-paused-200", Wake, 200.0, paused),
        ("wake-paused-300", Wake, 300.0, paused),
        ("wake-paused-400", Wake, 400.0, paused),
        ("wake-paused-500", Wake, 500.0, paused),
        ("turn-off-paused-50", Off, 50.0, paused),
        ("wake-night-0", Wake, 0.0, night),
        ("wake-night-200", Wake, 200.0, night),
        ("wake-night-400", Wake, 400.0, night),
        ("turn-off-night-200", Off, 200.0, night),
        ("turn-off-night-250", Off, 250.0, night),
        ("wake-battery-60", Wake, 60.0, on(on_battery(60))),
        ("wake-battery-340", Wake, 340.0, on(on_battery(60))),
        ("turn-off-battery-0", Off, 0.0, on(on_battery(60))),
        ("turn-off-battery-50", Off, 50.0, on(on_battery(60))),
        ("turn-off-battery-200", Off, 200.0, on(on_battery(60))),
        ("wake-low-60", Wake, 60.0, on(LOW)),
        ("wake-low-340", Wake, 340.0, on(LOW)),
        ("turn-off-low-0", Off, 0.0, on(LOW)),
        ("turn-off-low-50", Off, 50.0, on(LOW)),
        ("wake-silent-60", Wake, 60.0, on(SILENT)),
        ("wake-silent-340", Wake, 340.0, on(SILENT)),
        ("turn-off-silent-50", Off, 50.0, on(SILENT)),
    ]
    .map(|(name, way, ms, around)| frame(name, way, ms, around))
    .into()
}
