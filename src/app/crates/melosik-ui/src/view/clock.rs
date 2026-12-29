//! The date and time pages: the zone, the time of the network, and the clock set by hand.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use melosik_core::{
    ClockChange, ClockCommand, ClockField, ClockSettings, ClockStep, DateFormat, TimeFormat,
    UTC_ZONE, UiCommand, ZoneArea, ZoneList, ZoneRegion, zone_area,
};
use slint::{ModelRc, SharedString, VecModel};

use super::{Model, WallClock};
use crate::text::{self, Label};
use crate::{CitiesData, DateFormatData, DateTimeData, DeviceTime, ZonesData, written};

#[derive(Clone, Debug, Default)]
pub(super) struct ClockPages {
    /// None without a clock command: nothing of the device is offered, only the formats.
    settings: Option<ClockSettings>,
    /// None until the first page opens.
    zones: Option<Arc<ZoneList>>,
    region: Option<usize>,
    /// The change that runs, and what the device had counted when it was asked: it ends once
    /// that count has moved.
    asked: Option<(ClockChange, u32)>,
    outbox: VecDeque<ClockCommand>,
}

fn area_label(area: ZoneArea) -> Label {
    match area {
        ZoneArea::Africa => Label::Africa,
        ZoneArea::America => Label::America,
        ZoneArea::Asia => Label::Asia,
        ZoneArea::Atlantic => Label::Atlantic,
        ZoneArea::Australia => Label::Australia,
        ZoneArea::Europe => Label::Europe,
        ZoneArea::Indian => Label::IndianOcean,
        ZoneArea::Pacific => Label::Pacific,
    }
}

/// The zone as the settings list shows it.
fn plain(zone: &str) -> String {
    zone.replace('_', " ")
}

fn index_of(at: Option<usize>) -> i32 {
    at.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1)
}

impl ClockPages {
    fn region(&self) -> Option<&ZoneRegion> {
        self.zones.as_ref()?.0.get(self.region?)
    }

    fn zone(&self) -> &str {
        self.settings.as_ref().map_or("", |s| &s.zone)
    }

    fn city_of(&self, zone: &str) -> i32 {
        index_of(
            self.region()
                .and_then(|r| r.cities.iter().position(|c| c.zone == zone)),
        )
    }

    fn zone_asked(&self) -> Option<&str> {
        match &self.asked {
            Some((ClockChange::Zone(zone), _)) => Some(zone),
            _ => None,
        }
    }

    fn failed(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.failed.is_some())
    }

    /// One change at a time: the next one is chosen from what the device answered.
    fn change(&mut self, change: ClockChange) -> bool {
        let Some(settings) = &self.settings else {
            return false;
        };
        let command = match &change {
            ClockChange::Zone(zone) if *zone != settings.zone => ClockCommand::Zone(zone.clone()),
            ClockChange::NetworkTime(on) => ClockCommand::NetworkTime(*on),
            _ => return false,
        };
        if self.asked.is_some() {
            return false;
        }
        self.asked = Some((change, settings.changes));
        self.outbox.push_back(command);
        true
    }
}

impl Model {
    pub(super) fn clock_apply(&mut self, settings: Option<ClockSettings>) {
        let pages = &mut self.clock_pages;
        let count = settings.as_ref().map(|s| s.changes);
        pages.asked.take_if(|(_, before)| count != Some(*before));
        pages.settings = settings;
    }

    pub(super) fn zones_apply(&mut self, zones: Arc<ZoneList>) {
        self.clock_pages.zones = Some(zones);
    }

    /// The settings list: the zone of a device that can set its clock, and the time format.
    pub(super) fn clock_summary(&self) -> String {
        let format = text::time_format(self.settings.time_format);
        match &self.clock_pages.settings {
            Some(settings) => format!("{} · {format}", plain(&settings.zone)),
            None => format.to_owned(),
        }
    }

    pub fn date_time_view(&self) -> DateTimeData {
        let pages = &self.clock_pages;
        let text = |label: Label| SharedString::from(self.lang.label(label));
        let formats = DateTimeData {
            title: text(Label::DateAndTime),
            time_format: text(Label::TimeFormat),
            h24: text::time_format(TimeFormat::H24).into(),
            h12: text::time_format(TimeFormat::H12).into(),
            twelve: self.settings.time_format == TimeFormat::H12,
            date_format: text(Label::DateFormat),
            due: self.clock_due(),
            ..Default::default()
        };
        let Some(settings) = &pages.settings else {
            return formats;
        };
        let zone = match zone_area(&settings.zone).zip(settings.zone.split_once('/')) {
            Some((area, (_, city))) => format!("{} / {}", self.lang.label(area_label(area)), city),
            None => settings.zone.clone(),
        };
        let network = match (settings.network_time, settings.synced) {
            (true, true) => Label::SetAutomatically,
            (true, false) => Label::WaitingForNetwork,
            (false, _) => Label::NetworkTimeOff,
        };
        DateTimeData {
            offered: true,
            zone: text(Label::TimeZone),
            zone_sub: spaced(&plain(&zone)).into(),
            network: text(Label::TimeFromNetwork),
            network_sub: text(network),
            network_on: settings.network_time,
            network_asked: matches!(pages.asked, Some((ClockChange::NetworkTime(_), _))),
            set: text(Label::SetDateAndTime),
            busy: pages.asked.is_some(),
            failure: if pages.failed() {
                text(Label::CouldntAct)
            } else {
                SharedString::default()
            },
            ..formats
        }
    }

    /// Today, written once in each format.
    pub fn date_format_view(&self, wall: &WallClock) -> DateFormatData {
        let rows: Vec<SharedString> = DateFormat::ALL
            .iter()
            .map(|format| written::date(*format, self.lang, wall).into())
            .collect();
        let on = self.date_format();
        DateFormatData {
            title: self.lang.label(Label::DateFormat).into(),
            rows: ModelRc::from(Rc::new(VecModel::from(rows))),
            selected: index_of(DateFormat::ALL.iter().position(|format| *format == on)),
            note: self.lang.label(Label::DateFormatNote).into(),
        }
    }

    pub fn zones_view(&self) -> ZonesData {
        let pages = &self.clock_pages;
        let regions: Vec<SharedString> = pages
            .zones
            .iter()
            .flat_map(|zones| &zones.0)
            .map(|region| self.lang.label(area_label(region.area)).into())
            .collect();
        ZonesData {
            title: self.lang.label(Label::TimeZone).into(),
            regions: ModelRc::from(Rc::new(VecModel::from(regions))),
            utc: if pages.zones.is_some() { UTC_ZONE } else { "" }.into(),
            utc_on: pages.zone() == UTC_ZONE,
            utc_asked: pages.zone_asked() == Some(UTC_ZONE),
            city: pages.city_of(pages.zone()),
            city_asked: pages.zone_asked().map_or(-1, |zone| pages.city_of(zone)),
        }
    }

    /// The title of the region opened.
    pub(crate) fn cities_title(&self) -> Option<&'static str> {
        let region = self.clock_pages.region()?;
        Some(self.lang.label(area_label(region.area)))
    }

    pub fn cities_view(&self) -> CitiesData {
        let cities = self.clock_pages.region().map(|r| r.cities.as_slice());
        let cities = cities.unwrap_or_default();
        let list = |of: fn(&melosik_core::ZoneCity) -> &String| {
            let texts: Vec<SharedString> = cities.iter().map(|c| of(c).into()).collect();
            ModelRc::from(Rc::new(VecModel::from(texts)))
        };
        CitiesData {
            title: self.cities_title().unwrap_or_default().into(),
            labels: list(|c| &c.label),
            zones: list(|c| &c.zone),
        }
    }

    pub fn device_time(&self, wall: &WallClock) -> DeviceTime {
        let time = self.written(wall.hour, wall.minute);
        let date = self.date(wall);
        DeviceTime {
            line: format!("{date} · {time}").into(),
            date: date.into(),
            time,
            day: wall.day.to_string().into(),
            month: self.lang.month(wall.month).into(),
            year: wall.year.to_string().into(),
        }
    }

    pub fn region_open(&mut self, index: usize) -> bool {
        let there = self.clock_pages.zones.as_ref();
        let there = there.is_some_and(|zones| index < zones.0.len());
        if there {
            self.clock_pages.region = Some(index);
        }
        there
    }

    pub fn city_choose(&mut self, index: usize) -> bool {
        let city = self.clock_pages.region().and_then(|r| r.cities.get(index));
        let Some(zone) = city.map(|c| c.zone.clone()) else {
            return false;
        };
        self.clock_pages.change(ClockChange::Zone(zone))
    }

    pub fn utc_choose(&mut self) -> bool {
        self.clock_pages.change(ClockChange::Zone(UTC_ZONE.into()))
    }

    pub fn network_time_toggle(&mut self) -> bool {
        let settings = self.clock_pages.settings.as_ref();
        let on = settings.is_some_and(|s| s.network_time);
        self.clock_pages.change(ClockChange::NetworkTime(!on))
    }

    /// One press or repeat of a key of the clock, or nothing once the network sets it.
    pub fn clock_step(&self, field: ClockField, up: bool) -> Option<UiCommand> {
        let settings = self.clock_pages.settings.as_ref()?;
        let step = ClockStep { field, up };
        (!settings.network_time).then_some(UiCommand::Clock(ClockCommand::Step(step)))
    }

    /// Whether a page of the clock shows.
    pub fn clock_watch(&mut self, on: bool) {
        let outbox = &mut self.clock_pages.outbox;
        outbox.retain(|c| !matches!(c, ClockCommand::Watch(_)));
        outbox.push_back(ClockCommand::Watch(on));
    }

    pub(crate) fn clock_due(&self) -> bool {
        !self.clock_pages.outbox.is_empty()
    }

    pub(crate) fn clock_next(&self) -> Option<UiCommand> {
        let next = self.clock_pages.outbox.front().cloned();
        next.map(UiCommand::Clock)
    }

    pub(crate) fn clock_sent(&mut self) {
        self.clock_pages.outbox.pop_front();
    }
}

/// "Europe/Paris" as "Europe / Paris"; what already has its spaces keeps them.
fn spaced(zone: &str) -> String {
    let parts: Vec<&str> = zone.split('/').map(str::trim).collect();
    parts.join(" / ")
}

#[cfg(test)]
mod tests;
