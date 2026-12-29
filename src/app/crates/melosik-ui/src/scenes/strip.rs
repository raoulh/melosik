//! The strip form of the pages that have one: screens of the other forms, drawn on a strip.

use super::Scene;
use super::battery::over;
use super::settings::posted;
use melosik_core::{Language, SettingsView, UiUpdate};

/// The mockup's own, then the narrowest and the longest a strip can be.
pub(crate) const STRIP_SIZES: [(u32, u32); 3] = [(1280, 400), (1120, 400), (1440, 400)];

const SHOWN: [(&str, &str); 151] = [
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
    ("strip-browse", "browse"),
    ("strip-browse-fr", "browse-fr"),
    ("strip-browse-long", "browse-long"),
    ("strip-browse-albums-list", "browse-albums-list"),
    ("strip-browse-albums-list-fr", "browse-albums-list-fr"),
    ("strip-browse-albums-list-long", "browse-albums-list-long"),
    (
        "strip-browse-albums-list-down-end",
        "browse-albums-list-down-end",
    ),
    ("strip-browse-loading", "browse-loading"),
    ("strip-browse-slow-fr", "browse-slow-fr"),
    ("strip-browse-empty-favorites", "browse-empty-favorites"),
    ("strip-browse-error", "browse-error"),
    ("strip-browse-error-fr", "browse-error-fr"),
    ("strip-browse-refused-fr", "browse-refused-fr"),
    ("strip-browse-network-down-fr", "browse-network-down-fr"),
    ("strip-browse-network-down-list", "browse-network-down-list"),
    ("strip-search-found", "search-found"),
    ("strip-search-found-fr", "search-found-fr"),
    ("strip-search-found-long", "search-found-long"),
    ("strip-search-first", "search-first"),
    ("strip-search-none", "search-none"),
    ("strip-search-slow", "search-slow"),
    ("strip-battery-list", "battery-list"),
    ("strip-battery-search-low", "battery-search-low"),
    ("strip-track-error-list", "track-error-list"),
    ("strip-pick-source", "pick-source"),
    ("strip-pick-source-fr", "pick-source-fr"),
    ("strip-pick-source-favorite-fr", "pick-source-favorite-fr"),
    (
        "strip-pick-source-favorite-network-down",
        "pick-source-favorite-network-down",
    ),
    ("strip-pick-source-no-server-fr", "pick-source-no-server-fr"),
    ("strip-pick-source-playlist", "pick-source-playlist"),
    ("strip-pick-source-unknown-fr", "pick-source-unknown-fr"),
    ("strip-pick-favorites", "pick-favorites"),
    ("strip-pick-favorites-fr", "pick-favorites-fr"),
    (
        "strip-pick-favorites-network-down",
        "pick-favorites-network-down",
    ),
    ("strip-pick-slow", "pick-slow"),
    ("strip-queue", "queue"),
    ("strip-queue-fr", "queue-fr"),
    ("strip-queue-modes", "queue-modes"),
    ("strip-queue-modes-fr", "queue-modes-fr"),
    ("strip-queue-modes-waiting", "queue-modes-waiting"),
    ("strip-queue-long-text", "queue-long-text"),
    ("strip-queue-long-text-fr", "queue-long-text-fr"),
    ("strip-queue-empty", "queue-empty"),
    ("strip-queue-empty-fr", "queue-empty-fr"),
    ("strip-queue-loading", "queue-loading"),
    ("strip-queue-slow-fr", "queue-slow-fr"),
    ("strip-queue-error", "queue-error"),
    ("strip-queue-error-fr", "queue-error-fr"),
    ("strip-queue-refused-fr", "queue-refused-fr"),
    ("strip-queue-network-down-fr", "queue-network-down-fr"),
    ("strip-queue-network-down-end", "queue-network-down-end"),
    ("strip-queue-move", "queue-move"),
    ("strip-queue-move-fr", "queue-move-fr"),
    ("strip-queue-move-end", "queue-move-end"),
    ("strip-queue-swiped", "queue-swiped"),
    ("strip-queue-swiped-fr", "queue-swiped-fr"),
    ("strip-queue-play-refused-fr", "queue-play-refused-fr"),
    ("strip-track-error-queue", "track-error-queue"),
    ("strip-alarms", "alarms"),
    ("strip-alarms-fr", "alarms-fr"),
    ("strip-alarms-12h-fr", "alarms-12h-fr"),
    ("strip-alarms-six", "alarms-six"),
    ("strip-alarms-long", "alarms-long"),
    ("strip-alarms-long-fr", "alarms-long-fr"),
    ("strip-alarms-swipe", "alarms-swipe"),
    ("strip-alarms-swipe-fr", "alarms-swipe-fr"),
    ("strip-alarms-left-off-fr", "alarms-left-off-fr"),
    ("strip-alarms-unreachable", "alarms-unreachable"),
    ("strip-alarms-unreachable-fr", "alarms-unreachable-fr"),
    ("strip-alarms-network-down-fr", "alarms-network-down-fr"),
    ("strip-alarms-absent", "alarms-absent"),
    ("strip-alarms-absent-fr", "alarms-absent-fr"),
    ("strip-alarms-absent-locked-fr", "alarms-absent-locked-fr"),
    ("strip-alarms-absent-empty-fr", "alarms-absent-empty-fr"),
    ("strip-alarms-empty", "alarms-empty"),
    ("strip-alarms-empty-fr", "alarms-empty-fr"),
    (
        "strip-alarms-empty-network-down-fr",
        "alarms-empty-network-down-fr",
    ),
    ("strip-battery-alarms-fr", "battery-alarms-fr"),
    ("strip-battery-alarms-low", "battery-alarms-low"),
    ("strip-track-error-alarms-fr", "track-error-alarms-fr"),
    ("strip-queue-many", "queue"),
    ("strip-queue-many-end", "queue-network-down-end"),
    ("strip-alarms-many", "alarms"),
    ("strip-alarms-many-low", "battery-alarms-low"),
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

/// The queue and the alarms of the other forms fit in a strip: nothing scrolls there.
fn lengthen(scene: &mut Scene) {
    match scene.name {
        "strip-queue-many" | "strip-queue-many-end" => {
            if let Some(queue) = &mut scene.queue {
                queue.rounds = 3;
            }
        }
        "strip-alarms-many" | "strip-alarms-many-low" => {
            let alarms = (5..20)
                .map(|hour| super::local_alarm(&hour.to_string(), hour, 30, &[1, 2, 3], "FIP"))
                .collect();
            scene.model.apply(&UiUpdate::Alarms(alarms), scene.at);
        }
        _ => {}
    }
}

pub(super) fn all(from: &[Scene]) -> Vec<Scene> {
    SHOWN
        .into_iter()
        .filter_map(|(name, source)| {
            let mut scene = over(from, source, name)?;
            scene.strip = true;
            lengthen(&mut scene);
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
