//! The screens that write a time or a date, in the formats that no language has by default.

use melosik_core::{
    AlarmDay, DateFormat, Language, NextAlarm, NightNow, NightSource, SettingsView, SnoozeEnd,
    TimeFormat, UiUpdate,
};

use super::{Art, Scene, T, battery::over, model, scene, settings::posted, wall};
use crate::Page;
use crate::text::Lang;
use crate::view::WallClock;

/// With the name of the scene each one is laid over.
const TWELVE: [(&str, &str); 65] = [
    ("clock-12h", "clock-day"),
    ("clock-12h-fr", "clock-fr"),
    ("clock-12h-no-server", "clock-no-server"),
    ("clock-12h-no-server-fr", "clock-no-server-fr"),
    ("clock-12h-network-down", "clock-network-down"),
    ("clock-12h-network-down-fr", "clock-network-down-fr"),
    ("clock-12h-snooze", "clock-snooze"),
    ("clock-12h-snooze-fr", "clock-snooze-fr"),
    ("clock-12h-battery-low", "battery-clock-low-no-server-fr"),
    ("ringing-12h", "ringing"),
    ("ringing-12h-fr", "ringing-fr"),
    ("ringing-12h-built-in", "ringing-built-in"),
    ("ringing-12h-unreachable-fr", "ringing-unreachable-fr"),
    ("ringing-12h-night", "night-amber-ringing"),
    ("ringing-12h-night-fr", "night-red-ringing-fr"),
    ("night-12h-amber", "night-amber"),
    ("night-12h-white", "night-white"),
    ("night-12h-red", "night-red"),
    ("night-12h-amber-fr", "night-amber-fr"),
    ("night-12h-snooze", "night-amber-snooze"),
    ("night-12h-snooze-fr", "night-amber-snooze-fr"),
    ("night-12h-battery-low", "battery-night-white-low"),
    ("night-12h-battery-low-fr", "battery-night-red-low-fr"),
    ("night-12h-preview", "night-preview-amber"),
    ("night-12h-preview-fr", "night-preview-amber-fr"),
    ("off-12h-day", "off-day"),
    ("off-12h-day-fr", "off-day-fr"),
    ("off-12h-night", "off-night-amber"),
    ("off-12h-night-fr", "off-night-amber-fr"),
    ("menu-12h", "menu"),
    ("menu-12h-fr", "menu-fr"),
    ("menu-12h-battery-low-fr", "battery-menu-low-fr"),
    ("alarms-12h", "alarms-six"),
    ("alarms-12h-fr", "alarms-fr"),
    ("alarms-12h-swipe", "alarms-swipe"),
    ("alarms-12h-swipe-fr", "alarms-swipe-fr"),
    ("alarms-12h-unreachable", "alarms-unreachable"),
    ("delete-12h", "delete"),
    ("delete-12h-fr", "delete-fr"),
    ("alarm-edit-12h", "alarm-edit"),
    ("alarm-edit-12h-fr", "alarm-edit-fr"),
    ("alarm-edit-12h-saving", "alarm-edit-saving"),
    ("settings-12h", "settings"),
    ("settings-12h-fr", "settings-fr"),
    ("settings-12h-clock-end", "settings-clock-end"),
    ("settings-12h-clock-end-fr", "settings-clock-end-fr"),
    ("night-page-12h", "night-page"),
    ("night-page-12h-fr", "night-page-fr"),
    ("night-page-12h-night", "night-page-night"),
    ("night-page-12h-night-fr", "night-page-night-fr"),
    ("night-sheet-12h", "night-sheet"),
    ("night-sheet-12h-fr", "night-sheet-fr"),
    ("night-sheet-12h-end", "night-sheet-end"),
    ("night-sheet-12h-end-fr", "night-sheet-end-fr"),
    ("date-time-12h", "date-time"),
    ("date-time-12h-fr", "date-time-fr"),
    ("date-time-12h-by-hand", "date-time-by-hand"),
    ("date-time-12h-by-hand-fr", "date-time-by-hand-fr"),
    ("cities-12h", "cities-europe"),
    ("cities-12h-fr", "cities-europe-fr"),
    ("cities-12h-america", "cities-america"),
    ("set-clock-12h", "set-clock"),
    ("set-clock-12h-fr", "set-clock-fr"),
    ("set-clock-12h-failed", "set-clock-failed"),
    ("set-clock-12h-failed-fr", "set-clock-failed-fr"),
];

/// The widest time of the day where the digits are drawn large.
const WIDEST: [(&str, &str); 12] = [
    ("clock-12h-widest", "clock-day"),
    ("clock-12h-widest-fr", "clock-fr"),
    ("clock-12h-widest-snooze-fr", "clock-snooze-fr"),
    ("ringing-12h-widest", "ringing"),
    ("ringing-12h-widest-fr", "ringing-fr"),
    ("night-12h-widest", "night-white"),
    ("night-12h-widest-fr", "night-white-fr"),
    ("off-12h-widest", "off-day"),
    ("off-12h-widest-fr", "off-day-fr"),
    ("off-12h-widest-night", "off-night-white"),
    ("menu-12h-widest-fr", "menu-fr"),
    ("set-clock-12h-widest-fr", "set-clock-fr"),
];

/// The longest day name with the longest month name follows each choice.
const DATES: [(&str, &str, DateFormat); 30] = [
    ("clock-date-month", "clock-fr", DateFormat::LongMonthFirst),
    ("clock-date-day", "clock-day", DateFormat::LongDayFirst),
    ("clock-date-numbers", "clock-day", DateFormat::DayMonthYear),
    (
        "clock-date-numbers-fr",
        "clock-fr",
        DateFormat::DayMonthYear,
    ),
    ("clock-date-iso", "clock-day", DateFormat::Iso),
    ("clock-date-iso-fr", "clock-fr", DateFormat::Iso),
    (
        "night-date-month",
        "night-amber-fr",
        DateFormat::LongMonthFirst,
    ),
    ("night-date-day", "night-amber", DateFormat::LongDayFirst),
    (
        "night-date-numbers",
        "night-amber",
        DateFormat::DayMonthYear,
    ),
    (
        "night-date-numbers-fr",
        "night-amber-fr",
        DateFormat::DayMonthYear,
    ),
    ("night-date-iso", "night-amber", DateFormat::Iso),
    ("night-date-iso-fr", "night-amber-fr", DateFormat::Iso),
    ("off-date-month", "off-day-fr", DateFormat::LongMonthFirst),
    ("off-date-day", "off-day", DateFormat::LongDayFirst),
    ("off-date-numbers", "off-day", DateFormat::DayMonthYear),
    (
        "off-date-numbers-fr",
        "off-day-fr",
        DateFormat::DayMonthYear,
    ),
    ("off-date-iso", "off-day", DateFormat::Iso),
    ("off-date-iso-fr", "off-day-fr", DateFormat::Iso),
    (
        "date-time-date-month",
        "date-time-by-hand-fr",
        DateFormat::LongMonthFirst,
    ),
    (
        "date-time-date-day",
        "date-time-by-hand",
        DateFormat::LongDayFirst,
    ),
    (
        "date-time-date-numbers",
        "date-time-by-hand",
        DateFormat::DayMonthYear,
    ),
    (
        "date-time-date-numbers-fr",
        "date-time-by-hand-fr",
        DateFormat::DayMonthYear,
    ),
    ("date-time-date-iso", "date-time-by-hand", DateFormat::Iso),
    (
        "date-time-date-iso-fr",
        "date-time-by-hand-fr",
        DateFormat::Iso,
    ),
    ("clock-date-longest", "clock-day", DateFormat::LongDayFirst),
    (
        "clock-date-longest-fr",
        "clock-fr",
        DateFormat::LongMonthFirst,
    ),
    ("off-date-longest", "off-day", DateFormat::LongDayFirst),
    (
        "off-date-longest-fr",
        "off-day-fr",
        DateFormat::LongMonthFirst,
    ),
    (
        "date-time-date-longest",
        "date-time-by-hand",
        DateFormat::LongDayFirst,
    ),
    (
        "date-time-date-longest-fr",
        "date-time-by-hand-fr",
        DateFormat::LongMonthFirst,
    ),
];

/// The settings the scene has, in its own language, which only the settings may tell.
fn chosen(scene: &mut Scene, time: TimeFormat, date: Option<DateFormat>) {
    let settings = SettingsView {
        language: match scene.model.lang() {
            Lang::En => Language::English,
            Lang::Fr => Language::French,
        },
        time_format: time,
        date_format: date,
        ..scene.model.settings().clone()
    };
    scene.model.apply(&UiUpdate::Settings(settings), T);
}

/// Every time of the scene at 12:58 in the afternoon.
fn widest(scene: &mut Scene) {
    scene.wall = WallClock {
        hour: 12,
        minute: 58,
        ..wall()
    };
    let alarm = NextAlarm {
        hour: 12,
        minute: 58,
        day: AlarmDay::Tomorrow,
        source: "Radio Nova".into(),
        built_in: false,
    };
    scene.model.apply(&UiUpdate::NextAlarm(Some(alarm)), T);
    if scene.name.contains("snooze") {
        let end = SnoozeEnd {
            hour: 12,
            minute: 58,
        };
        scene.model.apply(&UiUpdate::Snoozed(Some(end)), T);
    }
}

/// A Wednesday of September, or a "Mercredi" of the same day.
fn longest() -> WallClock {
    WallClock {
        weekday: 2,
        month: 9,
        ..wall()
    }
}

fn posted_page(
    name: &'static str,
    page: Page,
    language: Language,
    time_format: TimeFormat,
    date_format: Option<DateFormat>,
) -> Scene {
    let settings = SettingsView {
        time_format,
        date_format,
        ..posted(language)
    };
    let night = NightNow {
        night: false,
        said_by: NightSource::Hours,
    };
    let updates = [UiUpdate::Settings(settings), UiUpdate::Night(night)];
    let model = model(Lang::En, &updates, true);
    scene(name, page, model, Some(Art::Warm))
}

pub(super) fn all(from: &[Scene]) -> Vec<Scene> {
    use Language::{English as En, French as Fr};
    use TimeFormat::{H12, H24};
    let date_page =
        |name, language, chosen| posted_page(name, Page::DateFormat, language, H24, chosen);
    let alone = |name, language, time| posted_page(name, Page::DateTime, language, time, None);
    let end = |name, language| Scene {
        settings_end: true,
        ..posted_page(name, Page::Settings, language, H12, None)
    };
    let mut scenes = vec![
        date_page("date-format", En, None),
        date_page("date-format-fr", Fr, None),
        date_page("date-format-numbers", En, Some(DateFormat::DayMonthYear)),
        date_page("date-format-iso-fr", Fr, Some(DateFormat::Iso)),
        Scene {
            wall: longest(),
            ..date_page("date-format-longest", En, Some(DateFormat::LongDayFirst))
        },
        Scene {
            wall: longest(),
            ..date_page(
                "date-format-longest-fr",
                Fr,
                Some(DateFormat::LongMonthFirst),
            )
        },
        alone("date-time-formats-only", En, H24),
        alone("date-time-formats-only-fr", Fr, H12),
        end("settings-formats-only-end", En),
        end("settings-formats-only-end-fr", Fr),
    ];
    let over = |name, source| over(from, source, name);
    scenes.extend(TWELVE.into_iter().filter_map(|(name, source)| {
        let mut scene = over(name, source)?;
        chosen(&mut scene, H12, None);
        Some(scene)
    }));
    scenes.extend(WIDEST.into_iter().filter_map(|(name, source)| {
        let mut scene = over(name, source)?;
        chosen(&mut scene, H12, None);
        widest(&mut scene);
        Some(scene)
    }));
    scenes.extend(DATES.into_iter().filter_map(|(name, source, date)| {
        let mut scene = over(name, source)?;
        chosen(&mut scene, H24, Some(date));
        if name.contains("longest") {
            scene.wall = longest();
        }
        Some(scene)
    }));
    scenes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_scene_finds_the_screen_it_is_laid_over() {
        let mut from = super::super::at_rest();
        from.extend(super::super::battery::all(&from));
        let scenes = all(&from);
        assert_eq!(scenes.len(), 10 + TWELVE.len() + WIDEST.len() + DATES.len());
        for scene in &scenes {
            let french = scene.model.lang() == Lang::Fr;
            let named = scene.name.ends_with("-fr");
            assert!(french || !named, "{}", scene.name);
        }
    }
}
