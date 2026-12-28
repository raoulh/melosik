//! The Night page: when the night shows, and the sheet that sets its hours.

use melosik_core::{NightMode, NightNow, NightSource, SettingChange, UiCommand};

use super::{Model, theme_label};
use crate::editor::Field;
use crate::text::Label;
use crate::{NightChoice, NightPageData, WrittenTime};

/// Minutes per press of a key of the sheet.
const MINUTE_STEP: i32 = 5;

#[derive(Clone, Copy, Debug)]
struct Sheet {
    /// The end of the night, otherwise its start.
    end: bool,
    hour: u8,
    minute: u8,
}

#[derive(Clone, Debug, Default)]
pub(super) struct NightState {
    /// None until the device said it once.
    now: Option<NightNow>,
    /// The page opened with the row of the light sensor: it keeps it, whatever is chosen.
    room_row: bool,
    sheet: Option<Sheet>,
    /// Counts the sheets opened, so that a held key can tell a new sheet from its own.
    opened: u64,
}

impl From<NightMode> for NightChoice {
    fn from(mode: NightMode) -> Self {
        match mode {
            NightMode::Hours => Self::Hours,
            NightMode::Room => Self::Room,
            NightMode::Always => Self::Always,
            NightMode::Never => Self::Never,
        }
    }
}

impl From<NightChoice> for NightMode {
    fn from(choice: NightChoice) -> Self {
        match choice {
            NightChoice::Hours => Self::Hours,
            NightChoice::Room => Self::Room,
            NightChoice::Always => Self::Always,
            NightChoice::Never => Self::Never,
        }
    }
}

/// Minutes since midnight as an hour and a minute.
fn split(minutes: u16) -> (u8, u8) {
    // Both fit: below 24 and below 60.
    ((minutes / 60 % 24) as u8, (minutes % 60) as u8)
}

impl Model {
    fn night_hour(&self, minutes: u16) -> WrittenTime {
        let (hour, minute) = split(minutes);
        self.written(hour, minute)
    }

    pub(super) fn night_told(&mut self, now: NightNow) {
        self.night.now = Some(now);
    }

    fn room_offered(&self) -> bool {
        let night = &self.settings.night;
        night.room_offered || night.mode == NightMode::Room
    }

    pub(crate) fn night_open(&mut self) {
        self.night.room_row = self.room_offered();
        self.night.sheet = None;
    }

    pub(crate) fn night_leave(&mut self) {
        self.night.sheet = None;
    }

    /// `None` for the mode in force.
    pub(crate) fn night_choose(&self, choice: NightChoice) -> Option<UiCommand> {
        let mode = NightMode::from(choice);
        (mode != self.settings.night.mode)
            .then_some(UiCommand::Setting(SettingChange::NightMode(mode)))
    }

    /// Only the night between set hours has hours to set.
    pub(crate) fn night_sheet_open(&mut self, end: bool) {
        let night = &self.settings.night;
        if night.mode != NightMode::Hours {
            return;
        }
        let (hour, minute) = split(if end { night.to } else { night.from });
        self.night.sheet = Some(Sheet { end, hour, minute });
        self.night.opened += 1;
    }

    pub(crate) fn night_sheet_close(&mut self) {
        self.night.sheet = None;
    }

    pub(crate) fn night_sheet_generation(&self) -> Option<u64> {
        self.night.sheet.map(|_| self.night.opened)
    }

    /// Hours and minutes wrap on their own. A minute between two steps goes to the next one.
    pub(crate) fn night_sheet_step(&mut self, field: Field, delta: i32) -> bool {
        let Some(sheet) = &mut self.night.sheet else {
            return false;
        };
        // Both casts are of a remainder below 60.
        match field {
            Field::Hour => sheet.hour = (i32::from(sheet.hour) + delta).rem_euclid(24) as u8,
            Field::Minute => {
                let minute = i32::from(sheet.minute);
                let passed = if delta < 0 { MINUTE_STEP - 1 } else { 0 };
                let step = (minute + passed) / MINUTE_STEP + delta;
                sheet.minute = (step * MINUTE_STEP).rem_euclid(60) as u8;
            }
        }
        true
    }

    /// The change to send before the sheet closes, `None` when the time is the same.
    pub(crate) fn night_sheet_change(&self) -> Option<UiCommand> {
        let sheet = self.night.sheet?;
        let night = &self.settings.night;
        let time = u16::from(sheet.hour) * 60 + u16::from(sheet.minute);
        let (set, change) = if sheet.end {
            (night.to, SettingChange::NightTo(time))
        } else {
            (night.from, SettingChange::NightFrom(time))
        };
        (time != set).then_some(UiCommand::Setting(change))
    }

    fn mode_label(&self, mode: NightMode) -> &'static str {
        self.lang.label(match mode {
            NightMode::Hours => Label::BetweenSetHours,
            NightMode::Room => Label::WhenDark,
            NightMode::Always => Label::Always,
            NightMode::Never => Label::Never,
        })
    }

    /// The value of the Night row in Settings.
    pub(super) fn night_row(&self) -> String {
        let night = &self.settings.night;
        let theme = self.lang.label(theme_label(self.settings.night_theme));
        match night.mode {
            NightMode::Hours => {
                let hours = self
                    .lang
                    .night_hours(&self.night_hour(night.from), &self.night_hour(night.to));
                format!("{hours} · {theme}")
            }
            mode => format!("{} · {theme}", self.mode_label(mode)),
        }
    }

    /// What the night does now, and why.
    fn night_status(&self) -> (&'static str, String) {
        let lang = self.lang;
        let night = &self.settings.night;
        let Some(now) = self.night.now else {
            return ("", String::new());
        };
        let label = |l| lang.label(l).to_owned();
        let (status, detail) = match (now.said_by, now.night) {
            (NightSource::Mode, true) => (Label::NightAnyHour, lang.night_shows_after(night.idle)),
            (NightSource::Mode, false) => (Label::NightOff, label(Label::KeepsDayTheme)),
            (NightSource::Room, true) => (Label::NightNow, label(Label::RoomDark)),
            (NightSource::Room, false) => (Label::DayNow, label(Label::RoomLit)),
            (NightSource::Hours, true) => (
                Label::NightNow,
                lang.night_until(&self.night_hour(night.to)),
            ),
            // Two equal hours leave no night to announce.
            (NightSource::Hours, false) if night.from == night.to => {
                (Label::DayNow, label(Label::KeepsDayTheme))
            }
            (NightSource::Hours, false) => (
                Label::DayNow,
                lang.night_starts_at(&self.night_hour(night.from)),
            ),
        };
        (lang.label(status), detail)
    }

    pub fn night_page_view(&self) -> NightPageData {
        let lang = self.lang;
        let night = &self.settings.night;
        let (status, detail) = self.night_status();
        let mut data = NightPageData {
            title: lang.label(Label::Night).into(),
            status: status.into(),
            detail: detail.into(),
            hours: self.mode_label(NightMode::Hours).into(),
            always: self.mode_label(NightMode::Always).into(),
            never: self.mode_label(NightMode::Never).into(),
            selected: night.mode.into(),
            from: self.night_hour(night.from).to_string().into(),
            to: self.night_hour(night.to).to_string().into(),
            theme: lang.label(Label::NightTheme).into(),
            theme_sub: lang.label(theme_label(self.settings.night_theme)).into(),
            tip: lang.night_tip(night.idle).into(),
            done: lang.label(Label::Done).into(),
            ..Default::default()
        };
        if self.night.room_row || self.room_offered() {
            data.room = self.mode_label(NightMode::Room).into();
        }
        if let Some(sheet) = self.night.sheet {
            data.sheet = true;
            data.sheet_title = lang
                .label(if sheet.end {
                    Label::NightEnds
                } else {
                    Label::NightStarts
                })
                .into();
            data.sheet_time = self.written(sheet.hour, sheet.minute);
        }
        data
    }
}

#[cfg(test)]
mod tests;
