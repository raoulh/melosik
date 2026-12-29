//! The battery over the screens that say something of it.

use melosik_core::{
    AlarmDay, BatteryLevel, BatteryState, BatteryView, Language, NextAlarm, SettingsView, UiUpdate,
};

use super::{
    Art, Scene, T, model, scene,
    settings::{lit, posted},
};
use crate::Page;
use crate::text::Lang;

pub(crate) const fn on_battery(percent: u8) -> BatteryView {
    BatteryView {
        state: BatteryState::OnBattery,
        percent: Some(percent),
        low: false,
    }
}

pub(crate) const LOW: BatteryView = BatteryView {
    low: true,
    ..on_battery(18)
};

/// The gauge answers and cannot tell which supply feeds the device.
pub(crate) const UNSURE: BatteryView = BatteryView {
    state: BatteryState::Unknown,
    ..on_battery(60)
};

pub(crate) const SILENT: BatteryView = BatteryView {
    state: BatteryState::NotResponding,
    percent: None,
    low: false,
};

const SHOWN: [(&str, &str, BatteryView); 54] = [
    ("battery-clock", "clock-day", on_battery(60)),
    ("battery-clock-fr", "clock-fr", on_battery(90)),
    ("battery-clock-unsure", "clock-volume", UNSURE),
    ("battery-clock-silent", "clock-alarm-built-in", SILENT),
    ("battery-clock-silent-fr", "clock-alarm-built-in-fr", SILENT),
    ("battery-clock-low-no-alarm", "clock-no-alarm", LOW),
    ("battery-clock-snooze", "clock-snooze", on_battery(60)),
    ("battery-clock-low-snooze-fr", "clock-snooze-fr", LOW),
    (
        "battery-clock-network-down",
        "clock-network-down",
        on_battery(20),
    ),
    (
        "battery-clock-low-network-down-fr",
        "clock-network-down-fr",
        LOW,
    ),
    ("battery-clock-no-server", "clock-no-server", on_battery(60)),
    ("battery-clock-low-no-server-fr", "clock-no-server-fr", LOW),
    ("battery-now", "now-playing", on_battery(60)),
    ("battery-now-unreachable", "now-unreachable", SILENT),
    ("battery-now-low-fr", "now-playing-fr", LOW),
    ("battery-list", "browse-albums-list", on_battery(90)),
    ("battery-list-low", "browse-albums-grid", LOW),
    ("battery-search-low", "search", LOW),
    ("battery-search-low-fr", "search-fr", LOW),
    ("battery-search-long", "search-found-long", on_battery(60)),
    ("battery-alarms-fr", "alarms-fr", UNSURE),
    ("battery-alarms-low", "alarms-six", LOW),
    ("battery-editor-fr", "alarm-edit-fr", on_battery(20)),
    ("battery-editor-low", "alarm-edit", LOW),
    ("battery-editor-low-fr", "alarm-edit-fr", LOW),
    ("battery-brightness-low", "brightness", LOW),
    ("battery-brightness-low-fr", "brightness-fr", LOW),
    ("battery-night-page-low", "night-page", LOW),
    ("battery-night-page-low-fr", "night-page-fr", LOW),
    ("battery-night-sheet-low", "night-sheet", LOW),
    ("battery-night-sheet-low-fr", "night-sheet-fr", LOW),
    ("battery-date-time-low", "date-time", LOW),
    ("battery-date-time-low-fr", "date-time-fr", LOW),
    ("battery-time-zone-low", "time-zone", LOW),
    ("battery-time-zone-low-fr", "time-zone-fr", LOW),
    ("battery-cities-low", "cities-europe", LOW),
    ("battery-cities-low-fr", "cities-europe-fr", LOW),
    ("battery-set-clock-low", "set-clock", LOW),
    ("battery-set-clock-low-fr", "set-clock-fr", LOW),
    ("battery-menu", "menu", SILENT),
    ("battery-menu-fr", "menu-fr", SILENT),
    ("battery-menu-low", "menu", LOW),
    ("battery-menu-low-fr", "menu-fr", LOW),
    ("battery-night-amber", "night-amber", on_battery(60)),
    ("battery-night-white-low", "night-white", LOW),
    ("battery-night-red-silent", "night-red", SILENT),
    ("battery-night-red-low-fr", "night-red-fr", LOW),
    ("battery-night-snooze", "night-amber-snooze", on_battery(60)),
    ("battery-off", "off-day", on_battery(60)),
    ("battery-off-low-no-alarm", "off-day-no-alarm", LOW),
    ("battery-off-low-fr", "off-day-fr", LOW),
    ("battery-off-silent", "off-day-long-date-fr", SILENT),
    ("battery-off-night", "off-night-white", on_battery(60)),
    ("battery-off-night-low-fr", "off-night-amber-fr", LOW),
];

const SET: [(&str, &str, BatteryView, Language, BatteryLevel); 8] = [
    (
        "battery-clock-percent",
        "clock-day",
        on_battery(60),
        Language::English,
        BatteryLevel::Percent,
    ),
    (
        "battery-clock-percent-fr",
        "clock-fr",
        on_battery(96),
        Language::French,
        BatteryLevel::Percent,
    ),
    (
        "battery-night-percent-fr",
        "night-amber-fr",
        LOW,
        Language::French,
        BatteryLevel::Percent,
    ),
    (
        "battery-off-percent",
        "off-day",
        on_battery(35),
        Language::English,
        BatteryLevel::Percent,
    ),
    (
        "battery-settings",
        "settings",
        on_battery(60),
        Language::English,
        BatteryLevel::Bar,
    ),
    (
        "battery-settings-fr",
        "settings-fr",
        on_battery(60),
        Language::French,
        BatteryLevel::Percent,
    ),
    (
        "battery-settings-light",
        "settings-light",
        on_battery(60),
        Language::English,
        BatteryLevel::Bar,
    ),
    (
        "battery-settings-light-fr",
        "settings-light-fr",
        on_battery(60),
        Language::French,
        BatteryLevel::Bar,
    ),
];

/// What the settings task posts for a device with a battery.
pub(crate) fn offered(language: Language, level: BatteryLevel) -> SettingsView {
    SettingsView {
        battery_offered: true,
        battery_level: level,
        ..posted(language)
    }
}

/// The one the scenes tell of when the battery is low.
pub(crate) fn alarm_in_three_minutes() -> UiUpdate {
    UiUpdate::NextAlarm(Some(NextAlarm {
        hour: 6,
        minute: 45,
        day: AlarmDay::Today,
        source: "Radio Nova".into(),
        built_in: false,
    }))
}

fn told(scene: &mut Scene, battery: BatteryView, alarm: bool) {
    scene.model.apply(&UiUpdate::Battery(Some(battery)), T);
    if battery.low && alarm {
        scene.model.apply(&alarm_in_three_minutes(), T);
    }
}

fn level_page(name: &'static str, language: Language, level: BatteryLevel) -> Scene {
    let updates = [UiUpdate::Settings(offered(language, level))];
    let model = model(Lang::En, &updates, true);
    scene(name, Page::BatteryLevel, model, Some(Art::Warm))
}

pub(super) fn over(from: &[Scene], source: &str, name: &'static str) -> Option<Scene> {
    let mut scene = from.iter().find(|scene| scene.name == source)?.clone();
    scene.name = name;
    Some(scene)
}

pub(super) fn all(from: &[Scene]) -> Vec<Scene> {
    let mut scenes = vec![
        level_page("battery-level", Language::English, BatteryLevel::Bar),
        level_page("battery-level-fr", Language::French, BatteryLevel::Bar),
        level_page(
            "battery-level-percent",
            Language::English,
            BatteryLevel::Percent,
        ),
    ];
    scenes.extend(
        SET.into_iter()
            .filter_map(|(name, source, battery, language, level)| {
                let mut scene = over(from, source, name)?;
                let mut settings = offered(language, level);
                if source.starts_with("settings-light") {
                    settings.light = lit(language).light;
                }
                scene.model.apply(&UiUpdate::Settings(settings), T);
                told(&mut scene, battery, true);
                Some(scene)
            }),
    );
    scenes.extend(SHOWN.into_iter().filter_map(|(name, source, battery)| {
        let mut scene = over(from, source, name)?;
        told(&mut scene, battery, !name.ends_with("no-alarm"));
        Some(scene)
    }));
    scenes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BatteryMark;

    #[test]
    fn every_battery_scene_finds_the_screen_it_is_laid_over() {
        let scenes = all(&super::super::at_rest());
        assert_eq!(scenes.len(), 3 + SET.len() + SHOWN.len());
        for scene in &scenes[3..] {
            assert_ne!(
                scene.model.battery_mark(),
                BatteryMark::None,
                "{}",
                scene.name
            );
        }
    }
}
