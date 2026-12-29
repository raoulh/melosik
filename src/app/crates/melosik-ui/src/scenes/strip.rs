//! The strip form of the pages that have one: screens of the other forms, drawn on a strip.

use super::Scene;
use super::battery::over;
use super::settings::posted;
use crate::Page;
use melosik_core::{Language, SettingsView, UiUpdate};

/// The mockup's own, then the narrowest and the longest a strip can be.
pub(crate) const STRIP_SIZES: [(u32, u32); 3] = [(1280, 400), (1120, 400), (1440, 400)];

const SHOWN: [(&str, &str); 110] = [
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
    ("strip-sheet-album", "album-menu"),
    ("strip-sheet-album-fr", "album-menu-fr"),
    ("strip-sheet-album-long", "album-menu-long"),
    ("strip-sheet-many", "album-menu-many"),
    ("strip-sheet-many-end-fr", "album-menu-many-end-fr"),
    ("strip-sheet-more", "album-menu-more"),
    ("strip-sheet-more-waiting-fr", "album-menu-more-waiting-fr"),
    ("strip-sheet-more-failed-fr", "album-menu-more-failed-fr"),
    ("strip-sheet-now-fr", "now-menu-fr"),
    ("strip-sheet-now-more-fr", "now-menu-more-fr"),
    ("strip-sheet-over-menu", "tile-menu"),
    ("strip-sheet-waiting", "sheet-waiting"),
    ("strip-sheet-empty-fr", "sheet-empty-fr"),
    ("strip-sheet-unreachable", "sheet-unreachable"),
    ("strip-sheet-unreachable-long", "sheet-unreachable-long"),
    ("strip-sheet-queue-track-fr", "queue-track-menu-fr"),
    ("strip-sheet-queue-track-long", "queue-track-menu-long"),
    ("strip-sheet-queue-playing", "queue-playing-menu"),
    ("strip-sheet-queue", "queue-menu"),
    ("strip-sheet-queue-fr", "queue-menu-fr"),
    ("strip-sheet-queue-long", "queue-menu-long"),
    ("strip-sheet-modes", "playback-sheet"),
    ("strip-sheet-modes-fr", "playback-sheet-fr"),
    ("strip-sheet-modes-off-fr", "playback-sheet-off-fr"),
    ("strip-sheet-modes-waiting", "playback-sheet-waiting"),
    ("strip-sheet-modes-refused-fr", "playback-sheet-refused-fr"),
    ("strip-sheet-modes-saved", "playback-sheet-saved"),
    ("strip-sheet-modes-long", "playback-sheet-long"),
    ("strip-sheet-added-fr", "added-to-end-fr"),
    ("strip-sheet-added-long", "added-to-end-long"),
    ("strip-sheet-refused", "action-refused"),
    ("strip-question-delete", "delete"),
    ("strip-question-delete-fr", "delete-fr"),
    ("strip-question-delete-30", "delete-30"),
    ("strip-question-refused", "delete-refused"),
    ("strip-question-refused-fr", "delete-refused-fr"),
    ("strip-question-offline", "delete-offline"),
    ("strip-question-clear", "queue-clear"),
    ("strip-question-clear-fr", "queue-clear-fr"),
    ("strip-question-clear-long", "queue-clear-long"),
    ("strip-question-clear-waiting", "queue-clear-waiting"),
    ("strip-question-replace", "playlist-replace"),
    ("strip-question-replace-fr", "playlist-replace-fr"),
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
            // Their own page may have no strip form: they are drawn over one that has.
            if name.starts_with("strip-sheet-") || name.starts_with("strip-question-") {
                scene.page = Page::Clock;
                scene.menu = name.ends_with("-over-menu");
            }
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
