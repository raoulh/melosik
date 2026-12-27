use melosik_core::{AlarmDay, BatteryLevel, BatteryState, BatteryView};

use super::{Model, WallClock};
use crate::text::{self, Label};
use crate::{BatteryBanner, BatteryLevelData, BatteryLine, BatteryMark, ClockData};

/// To the nearest ten: the voltage of the cells gives no better.
fn rounded(percent: u8) -> u8 {
    (percent.min(100) + 5) / 10 * 10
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
            Some(next) => lang.plug_in_or(&text::clock_time(next.hour, next.minute)),
            None => lang.label(Label::PlugIn).to_owned(),
        };
        (lang.label(Label::BatteryLow), sub)
    }

    /// The low banner takes the place of any other one.
    pub(super) fn battery_on_clock(&self, data: &mut ClockData, wall: &WallClock) {
        if self.battery_low() {
            let (title, sub) = self.battery_words(wall);
            data.banner = true;
            data.banner_title = title.into();
            data.banner_sub = sub.into();
            data.banner_opens = false;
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
        if !wanted || !self.battery_low() {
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
