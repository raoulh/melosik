//! The Brightness page: the day and night levels of the screen, tried while a finger moves them.

use std::time::Duration;

use melosik_core::{LightView, SettingChange, UiCommand};

use super::Model;
use crate::text::Label;
use crate::{BrightnessData, LevelData};

/// Points per knob notch.
pub const LIGHT_STEP: i32 = 5;
/// The backlight follows the finger no faster than this.
pub(crate) const PREVIEW_GAP: Duration = Duration::from_millis(100);
/// The device drops a preview it no longer hears of: a finger that rests tells it again.
const PREVIEW_AGAIN: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Slider {
    #[default]
    Day,
    Night,
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    slider: Slider,
    percent: u8,
    /// The last preview the device took.
    shown: Option<(Duration, u8)>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Levels {
    day: Option<u8>,
    night: Option<u8>,
}

impl Levels {
    fn of(&mut self, slider: Slider) -> &mut Option<u8> {
        match slider {
            Slider::Day => &mut self.day,
            Slider::Night => &mut self.night,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct LightState {
    open: bool,
    /// The slider the knob moves.
    circled: Slider,
    drag: Option<Drag>,
    /// Levels asked and not in the settings yet, shown in their place.
    asked: Levels,
    /// What the device is still to be told, the levels first. It outlives the page.
    owed: Levels,
    owed_end: bool,
    /// Counts what an update left to send, for the window to send it.
    asks: i32,
}

/// The lowest and the highest value of a slider. Both start where the page can still be read.
fn bounds(light: &LightView, slider: Slider) -> (u8, u8) {
    let floor = light.day.min;
    let max = match slider {
        Slider::Day => light.day.max,
        Slider::Night => light.night.max,
    };
    (floor, max.max(floor))
}

fn within(light: &LightView, slider: Slider, percent: i32) -> u8 {
    let (min, max) = bounds(light, slider);
    // The clamp leaves a value between two u8.
    percent.clamp(min.into(), max.into()) as u8
}

impl Model {
    pub(crate) fn light_open(&mut self) {
        self.light = LightState {
            open: true,
            owed: self.light.owed,
            owed_end: self.light.owed_end,
            asks: self.light.asks,
            ..Default::default()
        };
    }

    pub(crate) fn light_leave(&mut self) {
        self.light_let_go();
        self.light.open = false;
    }

    /// The finger no longer counts: nothing it moved is kept.
    pub(crate) fn light_let_go(&mut self) {
        if self.light.drag.take().is_some() {
            self.light.owed_end = true;
            self.light.asks = self.light.asks.wrapping_add(1);
        }
    }

    /// `at_width` is where the finger is, from 0 for no light to 1 for full light.
    pub(crate) fn light_press(&mut self, slider: Slider, at_width: f32) {
        let Some(light) = self.settings.light.filter(|_| self.light.open) else {
            return;
        };
        self.light.circled = slider;
        self.light.owed_end = false;
        self.light.drag = Some(Drag {
            slider,
            percent: at(&light, slider, at_width),
            shown: None,
        });
    }

    pub(crate) fn light_move(&mut self, at_width: f32) {
        if let (Some(light), Some(drag)) = (self.settings.light, &mut self.light.drag) {
            drag.percent = at(&light, drag.slider, at_width);
        }
    }

    /// Keeps the level under the finger.
    pub(crate) fn light_release(&mut self) {
        if let Some(drag) = self.light.drag.take() {
            self.light_ask(drag.slider, drag.percent);
            self.light.owed_end = true;
        }
    }

    pub(crate) fn light_dragged(&self) -> bool {
        self.light.drag.is_some()
    }

    /// The level to try on the screen now.
    pub(crate) fn light_preview_due(&self, now: Duration) -> Option<u8> {
        let drag = self.light.drag?;
        let due = drag.shown.is_none_or(|(at, percent)| {
            let gap = if percent == drag.percent {
                PREVIEW_AGAIN
            } else {
                PREVIEW_GAP
            };
            now.saturating_sub(at) >= gap
        });
        due.then_some(drag.percent)
    }

    pub(crate) fn light_previewed(&mut self, now: Duration, percent: u8) {
        if let Some(drag) = &mut self.light.drag {
            drag.shown = Some((now, percent));
        }
    }

    /// The knob turns the circled slider rather than the volume.
    pub(super) fn light_knob(&self) -> bool {
        self.light.open
            && self.settings.knob
            && self.settings.light.is_some()
            && self.ringing.is_none()
    }

    /// A key under a slider: the knob follows it there.
    pub(crate) fn light_step(&mut self, slider: Slider, steps: i32) {
        if self.light.open && !self.light_dragged() {
            self.light.circled = slider;
            self.light_move_by(steps);
        }
    }

    /// The finger comes before the knob.
    pub(super) fn light_turn(&mut self, turns: i32) -> bool {
        if self.light_dragged() || !self.light_move_by(turns) {
            return false;
        }
        self.light.asks = self.light.asks.wrapping_add(1);
        true
    }

    /// Moves the circled slider; false when it stays where it is.
    fn light_move_by(&mut self, steps: i32) -> bool {
        let Some(light) = self.settings.light else {
            return false;
        };
        let slider = self.light.circled;
        let old = self.light_level(&light, slider);
        let new = i32::from(old).saturating_add(steps.saturating_mul(LIGHT_STEP));
        self.light_ask(slider, within(&light, slider, new))
    }

    /// False when the level is set already.
    fn light_ask(&mut self, slider: Slider, percent: u8) -> bool {
        let set = self.light_set(slider);
        if self.light.asked.of(slider).or(set) == Some(percent) {
            return false;
        }
        *self.light.asked.of(slider) = Some(percent);
        *self.light.owed.of(slider) = Some(percent);
        true
    }

    fn light_set(&self, slider: Slider) -> Option<u8> {
        let light = self.settings.light?;
        Some(match slider {
            Slider::Day => light.day.percent,
            Slider::Night => light.night.percent,
        })
    }

    /// The settings came: the levels they hold are no longer waited for.
    pub(super) fn light_told(&mut self) {
        for slider in [Slider::Day, Slider::Night] {
            let set = self.light_set(slider);
            let asked = self.light.asked.of(slider);
            if *asked == set {
                *asked = None;
            }
        }
    }

    pub(crate) fn light_toggle_follow(&self) -> Option<UiCommand> {
        let follow = self.settings.light?.follow?;
        Some(UiCommand::Setting(SettingChange::FollowRoom(!follow)))
    }

    /// What to tell the device next; `light_sent` once it took it.
    pub(crate) fn light_next(&self) -> Option<UiCommand> {
        let LightState { owed, owed_end, .. } = &self.light;
        let day = owed.day.map(SettingChange::DayPercent);
        let night = owed.night.map(SettingChange::NightPercent);
        day.or(night)
            .map(UiCommand::Setting)
            .or(owed_end.then_some(UiCommand::PreviewLight(None)))
    }

    pub(crate) fn light_sent(&mut self) {
        let owed = &mut self.light.owed;
        if owed.day.take().or_else(|| owed.night.take()).is_none() {
            self.light.owed_end = false;
        }
    }

    fn light_level(&self, light: &LightView, slider: Slider) -> u8 {
        let LightState { drag, asked, .. } = &self.light;
        if let Some(drag) = drag.filter(|d| d.slider == slider) {
            return drag.percent;
        }
        let (set, asked) = match slider {
            Slider::Day => (light.day.percent, asked.day),
            Slider::Night => (light.night.percent, asked.night),
        };
        within(light, slider, asked.unwrap_or(set).into())
    }

    /// The value of the Brightness row, `None` when the backlight is not set from here.
    pub(super) fn light_row(&self) -> Option<String> {
        let light = self.settings.light?;
        Some(self.lang.light_levels(
            self.light_level(&light, Slider::Day),
            self.light_level(&light, Slider::Night),
        ))
    }

    pub fn brightness_view(&self) -> BrightnessData {
        let lang = self.lang;
        let mut data = BrightnessData {
            title: lang.label(Label::Brightness).into(),
            asks: self.light.asks,
            ..Default::default()
        };
        let Some(light) = self.settings.light else {
            return data;
        };
        let level = |slider, label| {
            let percent = self.light_level(&light, slider);
            LevelData {
                label: lang.label(label).into(),
                value: lang.percent(percent).into(),
                percent: percent.into(),
            }
        };
        let (day, night) = if light.follow == Some(true) {
            (Label::BrightRoom, Label::DarkRoom)
        } else {
            (Label::Day, Label::Night)
        };
        data.day = level(Slider::Day, day);
        data.night = level(Slider::Night, night);
        if let Some(on) = light.follow {
            data.follow = lang.label(Label::FollowRoomLight).into();
            data.follow_sub = lang.label(Label::UsesLightSensor).into();
            data.follow_on = on;
        }
        data.knob = self.settings.knob;
        data.night_circled = self.light.circled == Slider::Night;
        data.night_shown = self.light.drag.is_some_and(|d| d.slider == Slider::Night);
        data.hint = if data.night_shown {
            lang.label(Label::NightLevelShown).into()
        } else if data.knob {
            lang.label(Label::KnobHint).into()
        } else {
            Default::default()
        };
        data
    }
}

/// The level where the finger is.
fn at(light: &LightView, slider: Slider, at_width: f32) -> u8 {
    // A cast from a float saturates, and takes a NaN as 0.
    within(light, slider, (at_width * 100.0).round() as i32)
}

#[cfg(test)]
mod tests;
