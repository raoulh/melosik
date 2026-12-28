//! The date and time pages, from what the device tells of its clock.

use std::sync::Arc;

use melosik_core::{ClockChange, ClockSettings, Language, UTC_ZONE, UiUpdate, ZoneList};

use super::settings::{end, posted};
use super::{Art, Scene, connected, model, scene, wall};
use crate::view::WallClock;
use crate::{AppWindow, DateTimeData, Lang, Model, Page};

/// Zones and their minutes from UTC in winter, with the longest names of a real base.
const ZONES: [(&str, i32); 50] = [
    ("Africa/Cairo", 120),
    ("Africa/Dar_es_Salaam", 180),
    ("America/Adak", -600),
    ("America/Anchorage", -540),
    ("America/Argentina/Buenos_Aires", -180),
    ("America/Argentina/ComodRivadavia", -180),
    ("America/Argentina/Rio_Gallegos", -180),
    ("America/Asuncion", -180),
    ("America/Bogota", -300),
    ("America/Caracas", -240),
    ("America/Chicago", -360),
    ("America/Denver", -420),
    ("America/Guatemala", -360),
    ("America/Halifax", -240),
    ("America/Indiana/Indianapolis", -300),
    ("America/Kentucky/Louisville", -300),
    ("America/La_Paz", -240),
    ("America/Lima", -300),
    ("America/Los_Angeles", -480),
    ("America/Montevideo", -180),
    ("America/New_York", -300),
    ("America/North_Dakota/New_Salem", -360),
    ("America/Phoenix", -420),
    ("America/Port-au-Prince", -300),
    ("America/Sao_Paulo", -180),
    ("America/St_Barthelemy", -240),
    ("America/St_Johns", -210),
    ("America/Toronto", -300),
    ("America/Vancouver", -480),
    ("Asia/Kathmandu", 345),
    ("Asia/Tokyo", 540),
    ("Atlantic/Azores", -60),
    ("Atlantic/South_Georgia", -120),
    ("Australia/Broken_Hill", 630),
    ("Australia/Sydney", 660),
    ("Europe/Amsterdam", 60),
    ("Europe/Athens", 120),
    ("Europe/Berlin", 60),
    ("Europe/Dublin", 0),
    ("Europe/Isle_of_Man", 0),
    ("Europe/Kaliningrad", 120),
    ("Europe/Lisbon", 0),
    ("Europe/London", 0),
    ("Europe/Madrid", 60),
    ("Europe/Paris", 60),
    ("Europe/Rome", 60),
    ("Indian/Antananarivo", 180),
    ("Indian/Reunion", 240),
    ("Pacific/Auckland", 780),
    ("Pacific/Port_Moresby", 600),
];

const NEW_YORK: &str = "America/New_York";
const NEW_SALEM: &str = "America/North_Dakota/New_Salem";
const COMOD: &str = "America/Argentina/ComodRivadavia";
const AMERICA: usize = 1;
const EUROPE: usize = 5;

/// The time of a zone while it is 06:42 in Paris.
pub(crate) fn zone_time(zone: &str) -> Option<(u8, u8)> {
    let offset = match zone {
        UTC_ZONE => 0,
        zone => ZONES.iter().find(|(name, _)| *name == zone)?.1,
    };
    let wall = wall();
    let paris = i32::from(wall.hour) * 60 + i32::from(wall.minute);
    let there = u16::try_from((paris - 60 + offset).rem_euclid(24 * 60)).ok()?;
    Some(((there / 60) as u8, (there % 60) as u8))
}

pub(crate) fn zones() -> UiUpdate {
    let names = ZONES.iter().map(|(name, _)| (*name).to_owned());
    UiUpdate::Zones(Arc::new(ZoneList::new(names.chain([UTC_ZONE.to_owned()]))))
}

pub(crate) fn clock_in(zone: &str) -> ClockSettings {
    ClockSettings {
        zone: zone.into(),
        network_time: true,
        synced: true,
        failed: None,
        changes: 0,
    }
}

/// The clock set by hand.
pub(crate) fn by_hand() -> ClockSettings {
    ClockSettings {
        network_time: false,
        ..clock_in("Europe/Paris")
    }
}

fn refused(settings: ClockSettings) -> ClockSettings {
    ClockSettings {
        failed: Some(ClockChange::NetworkTime(false)),
        changes: 1,
        ..settings
    }
}

/// `region` is the one opened, as its index in the list.
fn model_of(language: Language, settings: ClockSettings, region: Option<usize>) -> Model {
    let updates = [
        connected(),
        UiUpdate::Settings(posted(language)),
        UiUpdate::AlarmDefaultVolume(Some(35)),
        UiUpdate::Clock(Some(settings)),
        zones(),
    ];
    let mut model = model(Lang::En, &updates, true);
    if let Some(region) = region {
        assert!(model.region_open(region), "a region of the list");
    }
    model
}

/// Every scene also goes through here, so that a list never keeps the place of the one before.
pub(crate) fn show(ui: &AppWindow, model: &Model) {
    crate::clock_screen::wire_zone_times(ui, zone_time);
    ui.set_cities(model.cities_view());
    let zones = model.zones_view();
    ui.set_zones_scroll(if zones.utc_on || zones.utc_asked {
        ui.invoke_zones_end()
    } else {
        0.0
    });
    ui.set_cities_scroll(ui.invoke_cities_start());
}

/// A device that names no zone.
fn unnamed() -> UiUpdate {
    UiUpdate::Zones(Arc::new(ZoneList::new([""; 0])))
}

fn long_page() -> DateTimeData {
    DateTimeData {
        offered: true,
        title: "Date and time of day".into(),
        zone: "Time zone of the clock".into(),
        zone_sub: "America / North Dakota / New Salem".into(),
        network: "Time from the network".into(),
        network_sub: "Waiting for the home network".into(),
        set: "Set the date and the time".into(),
        time_format: "Format of the time".into(),
        h24: "24 h".into(),
        h12: "12 h".into(),
        date_format: "Format of the date".into(),
        failure: "Couldn’t do that just now".into(),
        ..DateTimeData::default()
    }
}

pub(crate) fn all() -> Vec<Scene> {
    use Language::{English as En, French as Fr};
    use Page::{DateTime, SetClock, Settings, TimeZone, ZoneCities};
    let shown = |name, page, model| scene(name, page, model, Some(Art::Warm));
    let paris = || clock_in("Europe/Paris");
    let waiting = || ClockSettings {
        synced: false,
        ..paris()
    };
    let page = |name, language, settings| shown(name, DateTime, model_of(language, settings, None));
    let list = |name, language, settings| shown(name, TimeZone, model_of(language, settings, None));
    let none = |name, language, zones: &[UiUpdate]| {
        let mut updates = vec![
            UiUpdate::Settings(posted(language)),
            UiUpdate::Clock(Some(paris())),
        ];
        updates.extend_from_slice(zones);
        shown(name, TimeZone, model(Lang::En, &updates, true))
    };
    let cities = |name, language, settings, region| {
        shown(name, ZoneCities, model_of(language, settings, Some(region)))
    };
    let set = |name, language, settings| shown(name, SetClock, model_of(language, settings, None));
    let asked = |name, page, language, settings, region, ask: fn(&mut Model) -> bool| {
        let mut model = model_of(language, settings, region);
        assert!(ask(&mut model), "a change to wait for");
        shown(name, page, model)
    };
    let september = |scene| Scene {
        wall: WallClock {
            weekday: 2,
            month: 9,
            ..wall()
        },
        ..scene
    };
    let row = |name, language| end(shown(name, Settings, model_of(language, paris(), None)));
    vec![
        row("settings-clock-end", En),
        row("settings-clock-end-fr", Fr),
        page("date-time", En, paris()),
        page("date-time-fr", Fr, paris()),
        page("date-time-waiting", En, waiting()),
        page("date-time-waiting-fr", Fr, waiting()),
        page("date-time-by-hand", En, by_hand()),
        page("date-time-by-hand-fr", Fr, by_hand()),
        asked("date-time-asked", DateTime, En, paris(), None, |m| {
            m.network_time_toggle()
        }),
        page("date-time-failed", En, refused(by_hand())),
        page("date-time-failed-fr", Fr, refused(by_hand())),
        page("date-time-long-zone", En, clock_in(NEW_SALEM)),
        page("date-time-long-zone-fr", Fr, clock_in(NEW_SALEM)),
        page("date-time-other-zone", En, clock_in("US/Eastern")),
        Scene {
            date_time_text: Some(long_page()),
            ..page("date-time-30", En, by_hand())
        },
        list("time-zone", En, paris()),
        list("time-zone-fr", Fr, paris()),
        list("time-zone-utc", En, clock_in(UTC_ZONE)),
        asked("time-zone-utc-asked", TimeZone, En, paris(), None, |m| {
            m.utc_choose()
        }),
        list("time-zone-failed", En, refused(paris())),
        none("time-zone-unread", En, &[]),
        none("time-zone-none", En, &[unnamed()]),
        none("time-zone-none-fr", Fr, &[unnamed()]),
        list("time-zone-failed-fr", Fr, refused(paris())),
        cities("cities-europe", En, paris(), EUROPE),
        cities("cities-europe-fr", Fr, paris(), EUROPE),
        cities("cities-other-region", En, paris(), AMERICA),
        cities("cities-america", En, clock_in(NEW_YORK), AMERICA),
        cities("cities-america-fr", Fr, clock_in(NEW_YORK), AMERICA),
        cities("cities-longest", En, clock_in(COMOD), AMERICA),
        cities("cities-longest-fr", Fr, clock_in(COMOD), AMERICA),
        asked(
            "cities-asked",
            ZoneCities,
            En,
            clock_in(NEW_YORK),
            Some(AMERICA),
            |m| m.city_choose(1),
        ),
        cities("cities-failed", En, refused(clock_in(NEW_YORK)), AMERICA),
        cities("cities-failed-fr", Fr, refused(clock_in(NEW_YORK)), AMERICA),
        set("set-clock", En, by_hand()),
        set("set-clock-fr", Fr, by_hand()),
        september(set("set-clock-longest", En, by_hand())),
        september(set("set-clock-longest-fr", Fr, by_hand())),
        set("set-clock-failed", En, refused(by_hand())),
        set("set-clock-failed-fr", Fr, refused(by_hand())),
        Scene {
            date_time_text: Some(long_page()),
            ..set("set-clock-30", En, by_hand())
        },
    ]
}
