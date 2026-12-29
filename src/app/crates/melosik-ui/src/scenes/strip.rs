//! The strip form of the pages that have one: screens of the other forms, drawn on a strip.

use super::Scene;
use super::battery::over;
use super::settings::posted;
use crate::Model;
use melosik_core::{Language, SettingsView, UiUpdate};

/// The mockup's own, then the narrowest and the longest a strip can be.
pub(crate) const STRIP_SIZES: [(u32, u32); 3] = [(1280, 400), (1120, 400), (1440, 400)];

const SHOWN: [(&str, &str); 95] = [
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
    ("strip-editor", "alarm-edit"),
    ("strip-editor-fr", "alarm-edit-fr"),
    ("strip-editor-12h", "alarm-edit-12h"),
    ("strip-editor-12h-fr", "alarm-edit-12h-fr"),
    ("strip-editor-new", "alarm-edit"),
    ("strip-editor-new-fr", "alarm-edit-fr"),
    ("strip-editor-every-day", "alarm-edit"),
    ("strip-editor-every-day-fr", "alarm-edit-fr"),
    ("strip-editor-once", "alarm-edit"),
    ("strip-editor-once-fr", "alarm-edit-fr"),
    ("strip-editor-long-source", "alarm-edit"),
    ("strip-editor-long-source-fr", "alarm-edit-fr"),
    ("strip-editor-30", "alarm-edit-30"),
    ("strip-editor-built-in", "alarm-edit-built-in"),
    ("strip-editor-built-in-fr", "alarm-edit-built-in-fr"),
    ("strip-editor-saving", "alarm-edit-saving"),
    ("strip-editor-saving-fr", "alarm-edit-saving-fr"),
    ("strip-editor-no-day", "alarm-edit-no-day"),
    ("strip-editor-no-day-fr", "alarm-edit-no-day-fr"),
    ("strip-editor-error", "alarm-edit-error"),
    ("strip-editor-error-fr", "alarm-edit-error-fr"),
    ("strip-editor-network-down", "alarm-edit-network-down"),
    ("strip-editor-network-down-fr", "alarm-edit-network-down-fr"),
    ("strip-editor-battery-fr", "battery-editor-fr"),
    ("strip-editor-low-battery", "battery-editor-low"),
    ("strip-editor-low-battery-fr", "battery-editor-low-fr"),
    ("strip-editor-low-battery-error", "battery-editor-low"),
    ("strip-editor-low-battery-error-fr", "battery-editor-low-fr"),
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

/// The states of the editor that only the strip draws.
fn edited(name: &str, model: &mut Model) {
    let Some(state) = name.strip_prefix("strip-editor-") else {
        return;
    };
    match state.trim_end_matches("-fr") {
        "new" => model.editor_new(),
        "every-day" => (5..7).for_each(|day| model.editor_day(day)),
        "once" => model.editor_once(),
        "long-source" => {
            let name = "Radio France Internationale, le journal de sept heures en direct";
            model.editor_source(Some("https://example.org/rfi".into()), Some(name.into()));
        }
        "low-battery-error" => {
            model.editor_ok();
            model.editor_refused();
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
            if let Some(settings) = player(name) {
                scene.model.apply(&UiUpdate::Settings(settings), scene.at);
            }
            edited(name, &mut scene.model);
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
