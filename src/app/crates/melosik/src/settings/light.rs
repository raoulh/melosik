//! The light of the screen and the night, as the user chose them over the config.
//! Contract: docs/software/config.md, "What the user chooses".

use melosik_config::{Config, TimeOfDay};
use melosik_core::{LevelView, LightView, NightMode, NightRules, NightView};
use toml::{Table, Value};

const DAY_PERCENT: &str = "day_percent";
const NIGHT_PERCENT: &str = "night_percent";
const FOLLOW_ROOM: &str = "follow_room";
const NIGHT_MODE: &str = "night_mode";
const NIGHT_FROM: &str = "night_from";
const NIGHT_TO: &str = "night_to";

const LAST_MINUTE: u16 = 24 * 60 - 1;

/// What the config says, with what it lets the screen change.
pub(super) struct Light {
    config: NightRules,
    levels: bool,
    sensor: bool,
}

impl Light {
    pub(super) fn new(config: &Config) -> Self {
        let sensor = config.light_sensor.as_ref();
        Self {
            config: crate::night::rules(config),
            levels: config.backlight.as_ref().is_some_and(|b| b.in_settings),
            sensor: sensor.is_some_and(|s| s.in_settings),
        }
    }

    /// A value saved for a setting the screen does not show is left out: nobody could change it
    /// back.
    pub(super) fn rules(&self, table: &Table) -> NightRules {
        let mut rules = self.config;
        if self.levels {
            rules.day_percent = percent(table, DAY_PERCENT).unwrap_or(rules.day_percent);
            rules.night_percent = percent(table, NIGHT_PERCENT).unwrap_or(rules.night_percent);
            if self.sensor {
                rules.follow = follows(table).unwrap_or(rules.follow);
            }
        }
        rules.mode = mode(table)
            .filter(|mode| self.sensor || *mode != NightMode::Room)
            .unwrap_or(rules.mode);
        rules.from = minutes(table, NIGHT_FROM).unwrap_or(rules.from);
        rules.to = minutes(table, NIGHT_TO).unwrap_or(rules.to);
        rules
    }

    pub(super) fn light_view(&self, rules: &NightRules) -> Option<LightView> {
        self.levels.then(|| LightView {
            day: LevelView {
                percent: rules.day(),
                min: melosik_core::PAGE_MIN_PERCENT,
                max: melosik_core::FULL_PERCENT,
            },
            night: LevelView {
                percent: rules.night(),
                min: rules.min_percent,
                max: rules.max_percent,
            },
            follow: self.sensor.then_some(rules.follow),
        })
    }

    pub(super) fn night_view(&self, rules: &NightRules) -> NightView {
        NightView {
            mode: rules.mode,
            from: rules.from,
            to: rules.to,
            room_offered: self.sensor,
            idle: rules.idle,
        }
    }
}

/// Each key, and whether what it holds can be used.
pub(super) fn known(table: &Table) -> [(&'static str, bool); 6] {
    [
        (DAY_PERCENT, percent(table, DAY_PERCENT).is_some()),
        (NIGHT_PERCENT, percent(table, NIGHT_PERCENT).is_some()),
        (FOLLOW_ROOM, follows(table).is_some()),
        (NIGHT_MODE, mode(table).is_some()),
        (NIGHT_FROM, minutes(table, NIGHT_FROM).is_some()),
        (NIGHT_TO, minutes(table, NIGHT_TO).is_some()),
    ]
}

pub(super) fn day_percent(percent: u8) -> (&'static str, Value) {
    (DAY_PERCENT, Value::from(i64::from(percent)))
}

pub(super) fn night_percent(percent: u8) -> (&'static str, Value) {
    (NIGHT_PERCENT, Value::from(i64::from(percent)))
}

pub(super) fn follow_room(on: bool) -> (&'static str, Value) {
    (FOLLOW_ROOM, Value::from(on))
}

pub(super) fn night_mode(mode: NightMode) -> (&'static str, Value) {
    (NIGHT_MODE, Value::from(mode_code(mode)))
}

pub(super) fn night_from(minutes: u16) -> (&'static str, Value) {
    (NIGHT_FROM, hour(minutes))
}

pub(super) fn night_to(minutes: u16) -> (&'static str, Value) {
    (NIGHT_TO, hour(minutes))
}

/// Any integer: the rules bring it back within the bounds of its level.
fn percent(table: &Table, key: &str) -> Option<u8> {
    let written = table.get(key)?.as_integer()?;
    u8::try_from(written.clamp(0, 100)).ok()
}

fn follows(table: &Table) -> Option<bool> {
    table.get(FOLLOW_ROOM)?.as_bool()
}

fn mode_code(mode: NightMode) -> &'static str {
    match mode {
        NightMode::Hours => "hours",
        NightMode::Room => "room",
        NightMode::Always => "always",
        NightMode::Never => "never",
    }
}

fn mode(table: &Table) -> Option<NightMode> {
    let written = table.get(NIGHT_MODE)?.as_str()?;
    [
        NightMode::Hours,
        NightMode::Room,
        NightMode::Always,
        NightMode::Never,
    ]
    .into_iter()
    .find(|m| mode_code(*m) == written)
}

fn hour(minutes: u16) -> Value {
    let minutes = minutes.min(LAST_MINUTE);
    Value::from(format!("{:02}:{:02}", minutes / 60, minutes % 60))
}

fn minutes(table: &Table, key: &str) -> Option<u16> {
    let written = table.get(key)?.as_str()?;
    let time = TimeOfDay::try_from(written.to_owned()).ok()?;
    Some(time.minutes)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use melosik_core::SettingChange;
    use tempfile::TempDir;

    use super::super::{FILE, Store};
    use super::*;
    use crate::tests::{config, logged};

    const LIGHT: &str = "[backlight]\npath = \"/b\"\n";
    const SENSOR: &str = "[light_sensor]\npath = \"/l\"\n";
    const HIDDEN: &str = "in_settings = false\n";
    /// Every setting chosen, none as the config has it.
    const CHOSEN: &str = "day_percent = 70\nfollow_room = false\nnight_from = \"21:05\"\n\
                          night_mode = \"room\"\nnight_percent = 12\nnight_to = \"06:30\"\n\
                          version = 1\n";

    fn platform(dir: &Path, sections: &[&str]) -> Config {
        config(&format!(
            "version = 1\n{}[paths]\ndata_dir = {dir:?}\ncache_dir = {dir:?}\n",
            sections.concat()
        ))
    }

    /// The rules after a start on `saved`, and what the screen is told of them.
    fn started(saved: &str, sections: &[&str]) -> (NightRules, Option<LightView>, NightView) {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join(FILE), saved).unwrap();
        let config = platform(dir.path(), sections);
        let rules = *Store::open(&config).night_rules().borrow();
        let light = Light::new(&config);
        (rules, light.light_view(&rules), light.night_view(&rules))
    }

    #[test]
    fn nothing_chosen_the_config_decides() {
        for sections in [&[][..], &[LIGHT], &[SENSOR], &[LIGHT, SENSOR]] {
            let dir = TempDir::new().unwrap();
            let base = crate::night::rules(&platform(dir.path(), sections));
            assert_eq!(started("version = 1\n", sections).0, base, "{sections:?}");
        }
    }

    #[test]
    fn the_screen_is_told_the_bounds_and_what_the_device_can_do() {
        let (_, light, night) = started("", &[LIGHT, SENSOR]);
        let level = |percent, min, max| LevelView { percent, min, max };
        let shown = LightView {
            day: level(100, 5, 100),
            night: level(5, 5, 20),
            follow: Some(true),
        };
        assert_eq!(light, Some(shown));
        let by_room = NightView {
            mode: NightMode::Room,
            from: 22 * 60,
            to: 7 * 60,
            room_offered: true,
            idle: Duration::from_secs(60),
        };
        assert_eq!(night, by_room);

        let (_, light, night) = started("", &[LIGHT]);
        let shown = LightView {
            follow: None,
            ..shown
        };
        assert_eq!(light, Some(shown));
        let by_hours = NightView {
            mode: NightMode::Hours,
            room_offered: false,
            ..by_room
        };
        assert_eq!(night, by_hours);

        let (_, light, night) = started("", &[]);
        assert_eq!((light, night), (None, by_hours));
    }

    #[test]
    fn each_choice_counts_at_once_and_survives_a_restart() {
        let dir = TempDir::new().unwrap();
        let config = platform(dir.path(), &[LIGHT, SENSOR]);
        let store = Store::open(&config);
        let mut followed = store.night_rules();
        for change in [
            SettingChange::DayPercent(70),
            SettingChange::NightPercent(12),
            SettingChange::FollowRoom(false),
            SettingChange::NightFrom(21 * 60 + 5),
            SettingChange::NightTo(6 * 60 + 30),
            SettingChange::NightMode(NightMode::Never),
        ] {
            store.apply(change);
            assert!(followed.has_changed().unwrap(), "{change:?}");
            followed.borrow_and_update();
        }
        store.apply(SettingChange::Waveform(false));
        store.apply(SettingChange::DayPercent(70));
        assert!(!followed.has_changed().unwrap(), "nothing new");
        let rules = *followed.borrow();
        assert_eq!((rules.day(), rules.night(), rules.follow), (70, 12, false));
        assert_eq!((rules.from, rules.to), (1265, 390));
        assert_eq!(rules.mode, NightMode::Never);
        store.flush();
        let read = *Store::open(&config).night_rules().borrow();
        assert_eq!(read, rules);
    }

    #[test]
    fn each_mode_and_a_time_past_midnight_are_written_as_read() {
        let dir = TempDir::new().unwrap();
        let config = platform(dir.path(), &[LIGHT, SENSOR]);
        for mode in [
            NightMode::Hours,
            NightMode::Room,
            NightMode::Always,
            NightMode::Never,
        ] {
            let store = Store::open(&config);
            store.apply(SettingChange::NightMode(mode));
            store.apply(SettingChange::NightTo(u16::MAX));
            store.flush();
            let read = *Store::open(&config).night_rules().borrow();
            assert_eq!((read.mode, read.to), (mode, LAST_MINUTE));
        }
    }

    #[test]
    fn a_level_out_of_its_bounds_is_brought_back() {
        for (written, day, night) in [
            ("-3", 5, 5),
            ("0", 5, 5),
            ("300", 100, 20),
            ("99999999999", 100, 20),
        ] {
            let saved = format!("day_percent = {written}\nnight_percent = {written}\n");
            let ((rules, light, _), log) = logged(|| started(&saved, &[LIGHT]));
            assert_eq!((rules.day(), rules.night()), (day, night), "{written}");
            let light = light.unwrap();
            assert_eq!((light.day.percent, light.night.percent), (day, night));
            assert!(log.is_empty(), "{log}");
        }
    }

    #[test]
    fn a_value_that_cannot_be_read_was_never_chosen_and_is_told_once() {
        for (key, value) in [
            (DAY_PERCENT, "\"70\""),
            (NIGHT_PERCENT, "7.5"),
            (FOLLOW_ROOM, "0"),
            (NIGHT_MODE, "\"Room\""),
            (NIGHT_MODE, "1"),
            (NIGHT_FROM, "\"24:00\""),
            (NIGHT_FROM, "21"),
            (NIGHT_TO, "\"6:30\""),
        ] {
            let saved = format!("{key} = {value}\nversion = 1\n");
            let ((rules, ..), log) = logged(|| started(&saved, &[LIGHT, SENSOR]));
            assert_eq!(rules, started("", &[LIGHT, SENSOR]).0, "{key} = {value}");
            assert_eq!(log.matches(key).count(), 1, "{log}");
        }
    }

    #[test]
    fn the_room_chosen_then_its_sensor_removed_leaves_the_hours() {
        assert_eq!(started(CHOSEN, &[LIGHT, SENSOR]).0.mode, NightMode::Room);
        let (rules, light, night) = started(CHOSEN, &[LIGHT]);
        assert_eq!((rules.mode, rules.follow), (NightMode::Hours, false));
        assert_eq!((rules.day(), rules.night()), (70, 12));
        assert_eq!((rules.from, rules.to), (1265, 390));
        assert_eq!(light.unwrap().follow, None);
        assert!(!night.room_offered);
    }

    #[test]
    fn a_setting_the_platform_hides_leaves_its_saved_value_without_effect() {
        let hidden_light = [LIGHT, HIDDEN, SENSOR];
        let (rules, light, night) = started(CHOSEN, &hidden_light);
        let base = started("", &hidden_light).0;
        assert_eq!(light, None);
        assert_eq!((rules.day(), rules.night()), (100, 5));
        assert_eq!(rules.follow, base.follow);
        assert!(night.room_offered);

        let hidden_sensor = [LIGHT, SENSOR, HIDDEN];
        let always_by_hours = CHOSEN.replace("\"room\"", "\"hours\"");
        let (rules, light, night) = started(&always_by_hours, &hidden_sensor);
        assert_eq!(rules.mode, NightMode::Hours, "still offered");
        assert!(rules.follow, "the config decides");
        let light = light.unwrap();
        assert_eq!((light.day.percent, light.follow), (70, None));
        assert!(!night.room_offered);
    }
}
