use melosik_core::{AlarmDay, BatteryLevel, BatteryState, BatteryView};

use super::{Model, WallClock};
use crate::text::Label;
use crate::{BatteryBanner, BatteryLevelData, BatteryLine, BatteryMark, ClockData};

/// To the nearest ten: the voltage of the cells gives no better. A device that still has minutes
/// to run never reads 0 %.
fn rounded(percent: u8) -> u8 {
    match percent.min(100) {
        0 => 0,
        left => ((left + 5) / 10 * 10).max(10),
    }
}

fn segments(percent: u8) -> BatteryMark {
    match percent {
        0..=20 => BatteryMark::One,
        21..=60 => BatteryMark::Two,
        _ => BatteryMark::Three,
    }
}

impl Model {
    pub(super) fn battery_apply(&mut self, view: Option<BatteryView>) -> bool {
        if self.battery == view {
            return false;
        }
        self.battery = view;
        if !self.battery_low() {
            self.battery_closed = false;
        }
        true
    }

    fn battery_low(&self) -> bool {
        self.battery.is_some_and(|battery| battery.low)
    }

    /// A low battery that stops responding gives its place to the words that say so.
    fn battery_low_shown(&self) -> bool {
        self.battery_low()
            && self
                .battery
                .is_some_and(|battery| battery.state != BatteryState::NotResponding)
    }

    pub fn battery_mark(&self) -> BatteryMark {
        let Some(battery) = self.battery else {
            return BatteryMark::None;
        };
        match battery.state {
            BatteryState::Mains | BatteryState::Charging => BatteryMark::None,
            BatteryState::NotResponding => BatteryMark::Unknown,
            BatteryState::OnBattery | BatteryState::Unknown if battery.low => BatteryMark::Low,
            BatteryState::OnBattery | BatteryState::Unknown => {
                battery.percent.map_or(BatteryMark::Empty, segments)
            }
        }
    }

    /// The icon alone where the app cannot tell which supply feeds the device.
    pub(super) fn battery_line(&self) -> BatteryLine {
        let battery = self
            .battery
            .filter(|battery| battery.state == BatteryState::OnBattery);
        let text = battery.map(|battery| {
            let words = self.lang.label(if battery.low {
                Label::BatteryLow
            } else {
                Label::OnBattery
            });
            match (self.settings.battery_level, battery.percent) {
                (BatteryLevel::Percent, Some(percent)) => {
                    format!("{words} · {}", self.lang.percent(rounded(percent)))
                }
                _ => words.to_owned(),
            }
        });
        BatteryLine {
            mark: self.battery_mark(),
            text: text.unwrap_or_default().into(),
        }
    }

    /// The title and the second line of the low banner.
    fn battery_words(&self, wall: &WallClock) -> (&'static str, String) {
        let lang = self.lang;
        let soon = self.next_alarm.as_ref().filter(|next| match next.day {
            AlarmDay::Today => true,
            AlarmDay::Tomorrow => (next.hour, next.minute) <= (wall.hour, wall.minute),
            AlarmDay::Weekday(_) => false,
        });
        let sub = match soon {
            Some(next) => lang.plug_in_or(&self.written(next.hour, next.minute)),
            None => lang.label(Label::PlugIn).to_owned(),
        };
        (lang.label(Label::BatteryLow), sub)
    }

    /// The low banner takes the place of any other one.
    pub(super) fn battery_on_clock(&self, data: &mut ClockData, wall: &WallClock) {
        if self.battery_low_shown() {
            let (title, sub) = self.battery_words(wall);
            data.banner = true;
            data.banner_title = title.into();
            data.banner_sub = sub.into();
            data.banner_opens = false;
            data.banner_low = true;
            return;
        }
        data.battery = self.battery_line();
        if data.battery.mark == BatteryMark::Unknown {
            data.battery.text = self.lang.label(Label::BatteryNotResponding).into();
        }
        // The banner is where the words would be.
        if data.banner {
            data.battery.text = Default::default();
        }
    }

    /// Closed, it stays so on the pages until the battery is no longer low.
    pub fn battery_banner(&self, wall: &WallClock) -> BatteryBanner {
        self.battery_banner_if(!self.battery_closed, wall)
    }

    /// At night, the line says it: a banner would light the room.
    pub(super) fn battery_off_banner(&self, wall: &WallClock) -> BatteryBanner {
        self.battery_banner_if(!self.asleep(), wall)
    }

    fn battery_banner_if(&self, wanted: bool, wall: &WallClock) -> BatteryBanner {
        if !wanted || !self.battery_low_shown() {
            return BatteryBanner::default();
        }
        let (title, sub) = self.battery_words(wall);
        BatteryBanner {
            open: true,
            title: title.into(),
            sub: sub.into(),
        }
    }

    pub fn battery_banner_close(&mut self) {
        self.battery_closed = self.battery_low();
    }

    pub fn battery_level_view(&self) -> BatteryLevelData {
        let lang = self.lang;
        BatteryLevelData {
            title: lang.label(Label::BatteryLevel).into(),
            bar: lang.label(Label::BatteryBar).into(),
            bar_sub: lang.label(Label::BatteryBarHint).into(),
            percent: lang.label(Label::BatteryPercent).into(),
            percent_sub: lang.label(Label::BatteryPercentHint).into(),
            selected: match self.settings.battery_level {
                BatteryLevel::Bar => 0,
                BatteryLevel::Percent => 1,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes::battery::{LOW, SILENT, UNSURE, offered, on_battery};
    use crate::text::Lang;
    use melosik_core::{
        AmbientView, Language, NetworkView, NextAlarm, SettingsView, UiUpdate, Wired,
    };
    use std::time::Duration;

    const T: Duration = Duration::from_secs(1);
    const WALL: WallClock = WallClock {
        weekday: 0,
        day: 30,
        month: 11,
        year: 2026,
        hour: 6,
        minute: 42,
    };
    const PLUGGED: [BatteryState; 2] = [BatteryState::Mains, BatteryState::Charging];

    fn on(battery: BatteryView, language: Language, level: BatteryLevel) -> Model {
        let mut model = Model::new(Lang::En, "lms");
        model.apply(&UiUpdate::Network(true), T);
        model.apply(&UiUpdate::Settings(offered(language, level)), T);
        assert!(model.apply(&UiUpdate::Battery(Some(battery)), T));
        model
    }

    fn bar(battery: BatteryView) -> Model {
        on(battery, Language::English, BatteryLevel::Bar)
    }

    fn tell(model: &mut Model, battery: BatteryView) {
        model.apply(&UiUpdate::Battery(Some(battery)), T);
    }

    fn alarm(model: &mut Model, hour: u8, minute: u8, day: AlarmDay) {
        let next = NextAlarm {
            hour,
            minute,
            day,
            source: "Radio Nova".into(),
            built_in: false,
        };
        model.apply(&UiUpdate::NextAlarm(Some(next)), T);
    }

    fn line(model: &Model) -> (BatteryMark, String) {
        let line = model.battery_line();
        (line.mark, line.text.into())
    }

    #[test]
    fn the_icon_has_one_segment_to_20_two_to_60_and_three_above() {
        let expected = [
            (0, BatteryMark::One),
            (20, BatteryMark::One),
            (21, BatteryMark::Two),
            (50, BatteryMark::Two),
            (60, BatteryMark::Two),
            (61, BatteryMark::Three),
            (80, BatteryMark::Three),
            (100, BatteryMark::Three),
        ];
        for (percent, mark) in expected {
            assert_eq!(bar(on_battery(percent)).battery_mark(), mark, "{percent} %");
        }
    }

    #[test]
    fn the_percentage_is_told_to_the_nearest_ten_and_zero_only_when_empty() {
        let expected = [
            (0, "0%"),
            (1, "10%"),
            (4, "10%"),
            (5, "10%"),
            (14, "10%"),
            (15, "20%"),
            (54, "50%"),
            (55, "60%"),
            (64, "60%"),
            (65, "70%"),
            (94, "90%"),
            (95, "100%"),
            (100, "100%"),
            (255, "100%"),
        ];
        for (percent, told) in expected {
            let model = on(
                on_battery(percent),
                Language::English,
                BatteryLevel::Percent,
            );
            assert_eq!(line(&model).1, format!("On battery · {told}"), "{percent}");
        }
    }

    #[test]
    fn nothing_is_shown_on_the_mains_nor_while_charging_even_with_a_level() {
        for state in PLUGGED {
            for percent in [None, Some(60)] {
                let plugged = BatteryView {
                    state,
                    percent,
                    low: false,
                };
                let model = on(plugged, Language::English, BatteryLevel::Percent);
                assert_eq!(line(&model), (BatteryMark::None, String::new()));
                assert_eq!(model.clock_view(&WALL, T).battery, BatteryLine::default());
                assert_eq!(model.night_view(&WALL).battery, BatteryLine::default());
                assert_eq!(model.off_view(&WALL).battery, BatteryLine::default());
                assert!(!model.battery_banner(&WALL).open);
            }
        }
    }

    #[test]
    fn a_device_without_a_battery_shows_nothing() {
        let model = Model::new(Lang::En, "lms");
        assert_eq!(line(&model), (BatteryMark::None, String::new()));
        assert!(!model.battery_banner(&WALL).open);
        assert!(!model.off_view(&WALL).banner);
        assert_eq!(model.clock_view(&WALL, T).battery, BatteryLine::default());
    }

    #[test]
    fn each_state_has_its_icon_and_its_words() {
        let no_level = BatteryView {
            percent: None,
            ..on_battery(0)
        };
        let unsure_low = BatteryView {
            low: true,
            ..UNSURE
        };
        let expected = [
            (
                on_battery(60),
                BatteryMark::Two,
                ["On battery", "On battery · 60%"],
                ["Sur batterie", "Sur batterie · 60\u{a0}%"],
            ),
            (
                no_level,
                BatteryMark::Empty,
                ["On battery"; 2],
                ["Sur batterie"; 2],
            ),
            (
                LOW,
                BatteryMark::Low,
                ["Battery low", "Battery low · 20%"],
                ["Batterie faible", "Batterie faible · 20\u{a0}%"],
            ),
            // The icon alone: the supply is not known.
            (UNSURE, BatteryMark::Two, [""; 2], [""; 2]),
            (unsure_low, BatteryMark::Low, [""; 2], [""; 2]),
            (SILENT, BatteryMark::Unknown, [""; 2], [""; 2]),
        ];
        let levels = [BatteryLevel::Bar, BatteryLevel::Percent];
        for (battery, mark, english, french) in expected {
            for (language, words) in [(Language::English, english), (Language::French, french)] {
                for (level, text) in levels.into_iter().zip(words) {
                    let model = on(battery, language, level);
                    assert_eq!(line(&model), (mark, text.to_owned()), "{battery:?}");
                }
            }
        }
    }

    #[test]
    fn the_clock_names_a_battery_that_does_not_respond() {
        let clock = bar(SILENT).clock_view(&WALL, T);
        assert_eq!(clock.battery.mark, BatteryMark::Unknown);
        assert_eq!(clock.battery.text, "Battery not responding");
        assert!(!clock.banner);
    }

    /// The network is down on a device whose network can be set: its banner opens the page.
    fn no_network(model: &mut Model) {
        let view = NetworkView {
            wired: Some(Wired::NoCable),
            ..NetworkView::default()
        };
        model.apply(&UiUpdate::Networks(view), T);
        model.apply(&UiUpdate::Network(false), T);
    }

    #[test]
    fn another_banner_of_the_clock_leaves_the_icon_alone() {
        for battery in [on_battery(60), SILENT] {
            let mut model = bar(battery);
            assert_ne!(model.clock_view(&WALL, T).battery.text, "");
            no_network(&mut model);
            let clock = model.clock_view(&WALL, T);
            assert!(clock.banner && clock.banner_opens);
            assert_eq!(clock.banner_title, "No network");
            assert_eq!(clock.battery.mark, model.battery_mark());
            assert_eq!(clock.battery.text, "");
        }
    }

    #[test]
    fn the_low_banner_takes_the_place_of_the_network_one_and_opens_nothing() {
        let mut model = bar(LOW);
        no_network(&mut model);
        let clock = model.clock_view(&WALL, T);
        assert!(clock.banner && !clock.banner_opens);
        assert_eq!(clock.banner_title, "Battery low");
        assert_eq!(clock.banner_sub, "Plug in the device");
        assert_eq!(clock.battery, BatteryLine::default(), "not said twice");
        tell(&mut model, on_battery(60));
        assert_eq!(model.clock_view(&WALL, T).banner_title, "No network");
    }

    #[test]
    fn the_low_banner_names_the_alarm_of_the_next_24_hours() {
        let named = "Plug in, or the 06:42 alarm may not ring";
        let expected = [
            (6, 42, AlarmDay::Today, named),
            (6, 42, AlarmDay::Tomorrow, named),
            (6, 43, AlarmDay::Tomorrow, "Plug in the device"),
            (6, 42, AlarmDay::Weekday(2), "Plug in the device"),
        ];
        let mut model = bar(LOW);
        assert_eq!(model.battery_banner(&WALL).sub, "Plug in the device");
        for (hour, minute, day, sub) in expected {
            alarm(&mut model, hour, minute, day);
            let banner = model.battery_banner(&WALL);
            assert_eq!(banner.title, "Battery low");
            assert_eq!(banner.sub, sub, "{day:?} {hour}:{minute}");
            assert_eq!(model.clock_view(&WALL, T).banner_sub, sub);
            assert_eq!(model.off_view(&WALL).banner_sub, sub);
        }
    }

    #[test]
    fn the_low_banner_speaks_french() {
        let mut model = on(LOW, Language::French, BatteryLevel::Bar);
        assert_eq!(model.battery_banner(&WALL).title, "Batterie faible");
        assert_eq!(model.battery_banner(&WALL).sub, "Branchez l’appareil");
        alarm(&mut model, 6, 45, AlarmDay::Today);
        let sub = model.battery_banner(&WALL).sub;
        assert_eq!(sub, "Branchez : le réveil de 06:45 est menacé");
    }

    #[test]
    fn a_closed_banner_stays_on_the_clock_and_comes_back_at_the_next_low_level() {
        let mut model = bar(LOW);
        model.battery_banner_close();
        let lower = BatteryView {
            percent: Some(12),
            ..LOW
        };
        for battery in [LOW, lower] {
            tell(&mut model, battery);
            assert!(!model.battery_banner(&WALL).open);
            assert!(model.clock_view(&WALL, T).banner);
            assert!(model.off_view(&WALL).banner);
        }
        for state in PLUGGED {
            let plugged = BatteryView {
                state,
                percent: None,
                low: false,
            };
            tell(&mut model, plugged);
            assert!(!model.battery_banner(&WALL).open);
            assert!(!model.clock_view(&WALL, T).banner);
            assert!(!model.off_view(&WALL).banner);
            tell(&mut model, LOW);
            assert!(model.battery_banner(&WALL).open);
            model.battery_banner_close();
        }
    }

    #[test]
    fn a_gauge_lost_while_low_says_so_and_leaves_the_banner_as_it_was() {
        let lost = BatteryView {
            low: true,
            ..SILENT
        };
        for closed in [false, true] {
            let mut model = bar(LOW);
            if closed {
                model.battery_banner_close();
            }
            tell(&mut model, lost);
            let clock = model.clock_view(&WALL, T);
            assert!(!clock.banner);
            assert_eq!(clock.battery.text, "Battery not responding");
            assert_eq!(line(&model), (BatteryMark::Unknown, String::new()));
            assert!(!model.battery_banner(&WALL).open);
            assert!(!model.off_view(&WALL).banner);
            tell(&mut model, LOW);
            assert_eq!(model.battery_banner(&WALL).open, !closed);
            assert!(model.clock_view(&WALL, T).banner);
        }
    }

    #[test]
    fn a_close_with_no_low_battery_does_not_hide_the_next_banner() {
        let mut model = bar(on_battery(60));
        model.battery_banner_close();
        tell(&mut model, LOW);
        assert!(model.battery_banner(&WALL).open);
    }

    #[test]
    fn at_night_a_line_says_it_and_no_banner_lights_the_room() {
        let mut model = bar(LOW);
        model.apply(&UiUpdate::Ambient(AmbientView::OffDay), T);
        assert!(model.off_view(&WALL).banner);
        model.apply(&UiUpdate::Ambient(AmbientView::OffNight), T);
        let off = model.off_view(&WALL);
        assert!(!off.banner);
        assert_eq!(off.battery.text, "Battery low");
        assert_eq!(off.battery.mark, BatteryMark::Low);
        assert_eq!(model.night_view(&WALL).battery, off.battery);
    }

    #[test]
    fn the_setting_is_offered_only_where_a_battery_is_and_reads_back() {
        let mut model = Model::new(Lang::En, "lms");
        let hidden = SettingsView {
            battery_offered: false,
            ..offered(Language::English, BatteryLevel::Percent)
        };
        model.apply(&UiUpdate::Settings(hidden), T);
        assert_eq!(model.settings_view(T).battery_sub, "");
        for (level, selected, sub) in [
            (BatteryLevel::Bar, 0, "Bar"),
            (BatteryLevel::Percent, 1, "Percentage"),
        ] {
            let settings = offered(Language::English, level);
            model.apply(&UiUpdate::Settings(settings), T);
            assert_eq!(model.settings_view(T).battery_sub, sub);
            assert_eq!(model.battery_level_view().selected, selected);
        }
    }

    #[test]
    fn the_same_reading_again_changes_nothing() {
        let mut model = bar(on_battery(60));
        assert!(!model.apply(&UiUpdate::Battery(Some(on_battery(60))), T));
        assert!(model.apply(&UiUpdate::Battery(Some(on_battery(61))), T));
        assert!(model.apply(&UiUpdate::Battery(None), T));
        assert!(!model.apply(&UiUpdate::Battery(None), T));
    }
}
