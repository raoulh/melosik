//! The strip form of the pages that have one: screens of the other forms, drawn on a strip.

use super::Scene;
use super::battery::over;
use super::settings::posted;
use melosik_core::{Language, SettingsView, UiUpdate};

/// The mockup's own, then the narrowest and the longest a strip can be.
pub(crate) const STRIP_SIZES: [(u32, u32); 3] = [(1280, 400), (1120, 400), (1440, 400)];

const SHOWN: [(&str, &str); 121] = [
    ("strip-clock", "clock-day"),
    ("strip-clock-fr", "clock-fr"),
    ("strip-clock-12h", "clock-12h"),
    ("strip-clock-12h-widest-fr", "clock-12h-widest-fr"),
    ("strip-clock-date-longest", "clock-date-longest"),
    ("strip-clock-date-longest-fr", "clock-date-longest-fr"),
    ("strip-clock-no-alarm", "clock-no-alarm"),
    ("strip-clock-built-in", "clock-alarm-built-in"),
    ("strip-clock-built-in-fr", "clock-alarm-built-in-fr"),
    ("strip-clock-network-down", "clock-network-down"),
    ("strip-clock-network-down-fr", "clock-network-down-fr"),
    ("strip-clock-unreachable", "clock-unreachable"),
    ("strip-clock-no-server", "clock-no-server"),
    ("strip-clock-no-server-fr", "clock-no-server-fr"),
    ("strip-clock-server-search", "clock-server-search"),
    ("strip-clock-server-search-fr", "clock-server-search-fr"),
    ("strip-clock-snooze", "clock-snooze"),
    ("strip-clock-snooze-fr", "clock-snooze-fr"),
    ("strip-clock-snooze-widest-fr", "clock-12h-widest-snooze-fr"),
    ("strip-clock-snooze-network", "clock-snooze-network-down"),
    (
        "strip-clock-snooze-network-fr",
        "clock-snooze-network-down-fr",
    ),
    ("strip-clock-snooze-no-server", "clock-snooze-no-server"),
    (
        "strip-clock-snooze-no-server-fr",
        "clock-snooze-no-server-fr",
    ),
    ("strip-clock-volume", "clock-volume"),
    ("strip-battery-clock", "battery-clock"),
    ("strip-battery-clock-percent-fr", "battery-clock-percent-fr"),
    ("strip-battery-clock-low", "battery-clock-low-no-alarm"),
    ("strip-battery-clock-silent", "battery-clock-silent"),
    ("strip-battery-clock-silent-fr", "battery-clock-silent-fr"),
    ("strip-battery-clock-snooze", "battery-clock-snooze"),
    (
        "strip-battery-clock-low-snooze-fr",
        "battery-clock-low-snooze-fr",
    ),
    (
        "strip-battery-clock-low-network-fr",
        "battery-clock-low-network-down-fr",
    ),
    (
        "strip-battery-clock-low-no-server-fr",
        "battery-clock-low-no-server-fr",
    ),
    ("strip-track-error-clock", "track-error-clock"),
    ("strip-track-error-clock-fr", "track-error-clock-fr"),
    ("strip-no-output-clock", "no-output-clock"),
    ("strip-no-output-clock-fr", "no-output-clock-fr"),
    ("strip-night-amber", "night-amber"),
    ("strip-night-white-fr", "night-white-fr"),
    ("strip-night-red", "night-red"),
    ("strip-night-no-alarm-fr", "night-amber-no-alarm-fr"),
    ("strip-night-12h-widest", "night-12h-widest"),
    ("strip-night-snooze", "night-amber-snooze"),
    ("strip-night-snooze-fr", "night-white-snooze-fr"),
    ("strip-night-snooze-asked", "night-amber-snooze-asked"),
    ("strip-night-snooze-asked-fr", "night-red-snooze-asked-fr"),
    ("strip-night-volume", "volume-night-amber"),
    ("strip-night-track-error", "track-error-night"),
    ("strip-night-battery-low-fr", "battery-night-red-low-fr"),
    ("strip-menu", "menu"),
    ("strip-menu-fr", "menu-fr"),
    ("strip-menu-clock", "menu-clock"),
    ("strip-menu-12h-widest-fr", "menu-12h-widest-fr"),
    ("strip-menu-long", "menu-long"),
    ("strip-menu-nothing", "menu-nothing"),
    ("strip-menu-nothing-fr", "menu-nothing-fr"),
    ("strip-menu-radio", "menu-radio"),
    ("strip-menu-unreachable", "menu-unreachable"),
    ("strip-menu-unreachable-fr", "menu-unreachable-fr"),
    ("strip-menu-network-down-fr", "menu-network-down-fr"),
    ("strip-menu-long-title", "menu-long-title"),
    ("strip-menu-no-alarm-fr", "menu-no-alarm-fr"),
    ("strip-menu-volume", "menu-volume"),
    ("strip-battery-menu", "battery-menu"),
    ("strip-battery-menu-low-fr", "battery-menu-low-fr"),
    ("strip-track-error-menu", "track-error-menu"),
    ("strip-track-error-menu-fr", "track-error-menu-fr"),
    ("strip-ringing", "ringing"),
    ("strip-ringing-fr", "ringing-fr"),
    ("strip-ringing-long", "ringing-long"),
    ("strip-ringing-built-in-30", "ringing-built-in-30"),
    ("strip-ringing-unreachable-fr", "ringing-unreachable-fr"),
    ("strip-ringing-over-menu", "ringing-over-menu"),
    ("strip-ringing-over-editor", "ringing-over-editor"),
    ("strip-ringing-12h", "ringing-12h"),
    ("strip-ringing-12h-fr", "ringing-12h-fr"),
    ("strip-ringing-12h-night-fr", "ringing-12h-night-fr"),
    ("strip-night-amber-ringing", "night-amber-ringing"),
    ("strip-night-white-ringing", "night-white-ringing"),
    ("strip-night-red-ringing-fr", "night-red-ringing-fr"),
    ("strip-off-day", "off-day"),
    ("strip-off-day-fr", "off-day-fr"),
    ("strip-off-day-no-alarm", "off-day-no-alarm"),
    ("strip-off-day-no-alarm-fr", "off-day-no-alarm-fr"),
    ("strip-off-day-long-date-fr", "off-day-long-date-fr"),
    ("strip-off-12h-widest", "off-12h-widest"),
    ("strip-off-12h-widest-fr", "off-12h-widest-fr"),
    ("strip-off-night-amber", "off-night-amber"),
    ("strip-off-night-white", "off-night-white"),
    ("strip-off-night-red-fr", "off-night-red-fr"),
    ("strip-off-night-red-ringing", "off-night-red-ringing"),
    ("strip-battery-off", "battery-off"),
    ("strip-battery-off-low-no-alarm", "battery-off-low-no-alarm"),
    ("strip-battery-off-low-fr", "battery-off-low-fr"),
    ("strip-battery-off-silent", "battery-off-silent"),
    ("strip-battery-off-night", "battery-off-night"),
    ("strip-battery-off-night-low-fr", "battery-off-night-low-fr"),
    ("strip-battery-off-percent", "battery-off-percent"),
    ("strip-wake-60", "wake-60"),
    ("strip-wake-120", "wake-120"),
    ("strip-wake-200", "wake-200"),
    ("strip-wake-300", "wake-300"),
    ("strip-wake-400", "wake-400"),
    ("strip-wake-no-alarm-200", "wake-no-alarm-200"),
    ("strip-wake-night-200", "wake-night-200"),
    ("strip-wake-battery-60", "wake-battery-60"),
    ("strip-wake-battery-340", "wake-battery-340"),
    ("strip-wake-low-60", "wake-low-60"),
    ("strip-wake-low-340", "wake-low-340"),
    ("strip-turn-off-0", "turn-off-0"),
    ("strip-turn-off-50", "turn-off-50"),
    ("strip-turn-off-100", "turn-off-100"),
    ("strip-turn-off-150", "turn-off-150"),
    ("strip-turn-off-200", "turn-off-200"),
    ("strip-turn-off-250", "turn-off-250"),
    ("strip-turn-off-night-200", "turn-off-night-200"),
    ("strip-turn-off-battery-0", "turn-off-battery-0"),
    ("strip-turn-off-battery-50", "turn-off-battery-50"),
    ("strip-turn-off-battery-200", "turn-off-battery-200"),
    ("strip-turn-off-low-0", "turn-off-low-0"),
    ("strip-turn-off-low-50", "turn-off-low-50"),
];

/// Only the header of a strip shows the name of the player: the screens drawn have none.
fn player(name: &str) -> Option<SettingsView> {
    match name {
        "strip-clock" => Some(posted(Language::English)),
        "strip-clock-fr" => Some(SettingsView {
            player_name: "Chambre des parents, côté jardin".into(),
            ..posted(Language::French)
        }),
        _ => None,
    }
}

pub(super) fn all(from: &[Scene]) -> Vec<Scene> {
    SHOWN
        .into_iter()
        .filter_map(|(name, source)| {
            let mut scene = over(from, source, name)?;
            scene.strip = true;
            if let Some(settings) = player(name) {
                scene.model.apply(&UiUpdate::Settings(settings), scene.at);
            }
            Some(scene)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_strip_scene_finds_the_screen_it_draws() {
        let scenes = super::super::all();
        let strips = scenes.iter().filter(|scene| scene.strip).count();
        assert_eq!(strips, SHOWN.len());
    }
}
