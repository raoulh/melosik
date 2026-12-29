//! The strip form of the pages that have one: screens of the other forms, drawn on a strip.

use super::Scene;
use super::battery::over;
use super::settings::posted;
use melosik_core::{Language, SettingsView, UiUpdate};

/// The mockup's own, then the narrowest and the longest a strip can be.
pub(crate) const STRIP_SIZES: [(u32, u32); 3] = [(1280, 400), (1120, 400), (1440, 400)];

const SHOWN: [(&str, &str); 106] = [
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
    ("strip-keyboard-name", "name"),
    ("strip-keyboard-name-fr", "name-fr"),
    ("strip-keyboard-name-empty", "name-empty"),
    ("strip-keyboard-password-empty", "password-empty"),
    ("strip-keyboard-password-empty-fr", "password-empty-fr"),
    ("strip-keyboard-password-masked", "password-masked"),
    ("strip-keyboard-password-shift", "password-shift"),
    ("strip-keyboard-password-fr", "password-fr"),
    ("strip-keyboard-password-digits", "password-digits"),
    ("strip-keyboard-password-digits-fr", "password-digits-fr"),
    ("strip-keyboard-password-signs", "password-signs"),
    ("strip-keyboard-password-signs-fr", "password-signs-fr"),
    ("strip-keyboard-password-63", "password-63"),
    ("strip-keyboard-password-63-masked", "password-63-masked"),
    ("strip-keyboard-address", "address"),
    ("strip-keyboard-address-fr", "address-fr"),
    ("strip-keyboard-address-invalid", "address-invalid"),
    ("strip-keyboard-address-invalid-fr", "address-invalid-fr"),
    (
        "strip-keyboard-address-invalid-long-fr",
        "address-invalid-long-fr",
    ),
    ("strip-keyboard-address-host", "address-host"),
    ("strip-search-keyboard", "search-keyboard"),
    ("strip-search-keyboard-fr", "search-keyboard-fr"),
    ("strip-search-keyboard-empty", "search-keyboard-empty"),
    ("strip-search-keyboard-empty-fr", "search-keyboard-empty-fr"),
    ("strip-search-keyboard-digits", "search-keyboard-digits"),
    ("strip-search-keyboard-long", "search-keyboard-long"),
    ("strip-keyboard-playlist-empty", "playlist-empty"),
    ("strip-keyboard-playlist-empty-fr", "playlist-empty-fr"),
    ("strip-keyboard-playlist-filled", "playlist-filled"),
    (
        "strip-keyboard-playlist-filled-long",
        "playlist-filled-long",
    ),
    ("strip-keyboard-playlist-waiting", "playlist-waiting"),
    ("strip-keyboard-playlist-waiting-fr", "playlist-waiting-fr"),
    ("strip-keyboard-playlist-no-folder", "playlist-no-folder"),
    (
        "strip-keyboard-playlist-no-folder-long-fr",
        "playlist-no-folder-long-fr",
    ),
    (
        "strip-keyboard-playlist-scanning-fr",
        "playlist-scanning-fr",
    ),
    (
        "strip-keyboard-playlist-not-written-fr",
        "playlist-not-written-fr",
    ),
    (
        "strip-keyboard-playlist-server-down",
        "playlist-server-down",
    ),
    (
        "strip-keyboard-playlist-server-down-fr",
        "playlist-server-down-fr",
    ),
    ("strip-keyboard-playlist-refused-fr", "playlist-refused-fr"),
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
