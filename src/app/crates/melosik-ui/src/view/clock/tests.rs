use std::time::Duration;

use melosik_core::{Language, SettingsView, UiUpdate};
use slint::Model as _;

use super::*;
use crate::Lang;

fn settings(zone: &str, network_time: bool) -> ClockSettings {
    ClockSettings {
        zone: zone.into(),
        network_time,
        synced: false,
        failed: None,
        changes: 0,
    }
}

fn told(model: &mut Model, settings: ClockSettings) {
    model.apply(&UiUpdate::Clock(Some(settings)), Duration::ZERO);
}

/// The regions of the list: America, Europe, Pacific.
fn model_with(settings: ClockSettings) -> Model {
    let mut model = Model::new(Lang::En, "lms");
    told(&mut model, settings);
    let names = [
        "America/Argentina/Buenos_Aires",
        "America/New_York",
        "Europe/Paris",
        "Europe/Rome",
        "Pacific/Apia",
        "UTC",
    ];
    let zones = Arc::new(ZoneList::new(names.map(String::from)));
    model.apply(&UiUpdate::Zones(zones), Duration::ZERO);
    model
}

fn in_french(model: &mut Model) {
    let settings = SettingsView {
        language: Language::French,
        ..SettingsView::default()
    };
    model.apply(&UiUpdate::Settings(settings), Duration::ZERO);
}

fn sent(model: &mut Model) -> Vec<ClockCommand> {
    let mut sent = Vec::new();
    while let Some(UiCommand::Clock(command)) = model.clock_next() {
        sent.push(command);
        model.clock_sent();
    }
    sent
}

fn texts(rows: &ModelRc<SharedString>) -> Vec<String> {
    rows.iter().map(String::from).collect()
}

#[test]
fn without_a_clock_to_set_only_the_formats_are_offered() {
    let mut model = Model::new(Lang::En, "lms");
    assert_eq!(model.clock_summary(), "24 h");
    assert_eq!(
        model.date_time_view(),
        DateTimeData {
            title: "Date and time".into(),
            time_format: "Time format".into(),
            h24: "24 h".into(),
            h12: "12 h".into(),
            date_format: "Date format".into(),
            ..Default::default()
        }
    );
    assert!(!model.network_time_toggle());
    assert!(!model.utc_choose());
    let up = model.clock_step(ClockField::Hour, true);
    assert_eq!(up, None);
    assert_eq!(sent(&mut model), []);
}

#[test]
fn the_zone_reads_as_words_with_the_region_in_the_language_shown() {
    let mut model = model_with(settings("America/New_York", true));
    assert_eq!(model.clock_summary(), "America/New York · 24 h");
    assert_eq!(model.date_time_view().zone_sub, "America / New York");
    in_french(&mut model);
    assert_eq!(model.date_time_view().zone_sub, "Amérique / New York");
    told(&mut model, settings("Indian/Mauritius", true));
    assert_eq!(model.date_time_view().zone_sub, "Océan Indien / Mauritius");
    told(&mut model, settings("America/Argentina/Buenos_Aires", true));
    let three = model.date_time_view().zone_sub;
    assert_eq!(three, "Amérique / Argentina / Buenos Aires");
}

#[test]
fn a_zone_the_list_leaves_out_is_still_named() {
    let mut model = model_with(settings("Cuba", true));
    assert_eq!(model.clock_summary(), "Cuba · 24 h");
    for (zone, shown) in [
        ("Cuba", "Cuba"),
        ("UTC", "UTC"),
        ("Etc/GMT+3", "Etc / GMT+3"),
    ] {
        told(&mut model, settings(zone, true));
        assert_eq!(model.date_time_view().zone_sub, shown);
        for region in 0..3 {
            assert!(model.region_open(region));
            assert_eq!(model.zones_view().city, -1);
        }
    }
}

#[test]
fn the_network_row_tells_who_sets_the_clock() {
    let mut model = model_with(settings("Europe/Paris", true));
    let network = |model: &Model| {
        let view = model.date_time_view();
        (view.network_on, view.network_sub.to_string())
    };
    assert_eq!(network(&model), (true, "Waiting for the network".into()));
    let synced = ClockSettings {
        synced: true,
        ..settings("Europe/Paris", true)
    };
    told(&mut model, synced);
    assert_eq!(network(&model), (true, "Set automatically".into()));
    told(&mut model, settings("Europe/Paris", false));
    assert_eq!(network(&model), (false, "Off".into()));
}

#[test]
fn a_change_keeps_the_present_value_and_takes_no_second_tap() {
    let mut model = model_with(settings("Europe/Paris", true));
    assert!(model.region_open(1));
    assert!(model.city_choose(1));
    assert!(!model.city_choose(0));
    assert!(!model.utc_choose());
    assert!(!model.network_time_toggle());
    assert_eq!(sent(&mut model), [ClockCommand::Zone("Europe/Rome".into())]);
    let zones = model.zones_view();
    assert_eq!((zones.city, zones.city_asked), (0, 1));
    assert!(model.date_time_view().busy);
    assert_eq!(model.date_time_view().zone_sub, "Europe / Paris");
    let done = ClockSettings {
        changes: 1,
        ..settings("Europe/Rome", true)
    };
    told(&mut model, done);
    let zones = model.zones_view();
    assert_eq!((zones.city, zones.city_asked), (1, -1));
    assert!(!model.date_time_view().busy);
}

#[test]
fn news_of_the_clock_that_is_not_the_answer_leaves_the_change_running() {
    let mut model = model_with(settings("Europe/Paris", true));
    assert!(model.network_time_toggle());
    let synced = ClockSettings {
        synced: true,
        ..settings("Europe/Paris", true)
    };
    told(&mut model, synced);
    let view = model.date_time_view();
    assert!(view.busy && view.network_asked && view.network_on);
    model.apply(&UiUpdate::Clock(None), Duration::ZERO);
    told(&mut model, settings("Europe/Paris", true));
    assert!(!model.date_time_view().busy);
}

#[test]
fn a_failed_change_is_told_with_the_value_the_device_kept() {
    let mut model = model_with(settings("Europe/Paris", true));
    assert!(model.network_time_toggle());
    assert_eq!(sent(&mut model), [ClockCommand::NetworkTime(false)]);
    assert_eq!(model.date_time_view().failure, "");
    let refused = ClockSettings {
        failed: Some(ClockChange::NetworkTime(false)),
        changes: 1,
        ..settings("Europe/Paris", true)
    };
    told(&mut model, refused);
    let view = model.date_time_view();
    assert_eq!(view.failure, "Couldn’t do that");
    assert!(view.network_on && !view.busy);
    in_french(&mut model);
    assert_eq!(model.date_time_view().failure, "Action impossible");
}

#[test]
fn the_present_zone_tapped_again_asks_nothing() {
    let mut model = model_with(settings("Europe/Paris", true));
    assert!(model.region_open(1));
    assert!(!model.city_choose(0));
    told(&mut model, settings("UTC", true));
    assert!(model.zones_view().utc_on);
    assert!(!model.utc_choose());
    assert_eq!(sent(&mut model), []);
}

#[test]
fn utc_applies_from_the_list_of_regions() {
    let mut model = model_with(settings("Europe/Paris", true));
    assert!(!model.zones_view().utc_on);
    assert!(model.utc_choose());
    let zones = model.zones_view();
    assert!(zones.utc_asked && !zones.utc_on);
    assert_eq!(sent(&mut model), [ClockCommand::Zone("UTC".into())]);
}

#[test]
fn the_list_shows_once_it_is_known() {
    let mut empty = Model::new(Lang::En, "lms");
    told(&mut empty, settings("Europe/Paris", true));
    assert_eq!(empty.zones_view().regions.row_count(), 0);
    assert_eq!(empty.zones_view().utc, "");
    assert!(!empty.region_open(0));
    assert_eq!(empty.cities_view().title, "");

    let mut model = model_with(settings("Europe/Paris", true));
    let regions = texts(&model.zones_view().regions);
    assert_eq!(regions, ["America", "Europe", "Pacific"]);
    assert_eq!(model.zones_view().utc, "UTC");
    in_french(&mut model);
    let regions = texts(&model.zones_view().regions);
    assert_eq!(regions, ["Amérique", "Europe", "Pacifique"]);
}

#[test]
fn a_region_opens_on_its_cities() {
    let mut model = model_with(settings("Europe/Paris", true));
    assert!(model.region_open(0));
    let cities = model.cities_view();
    assert_eq!(cities.title, "America");
    assert_eq!(
        texts(&cities.labels),
        ["Buenos Aires, Argentina", "New York"]
    );
    assert_eq!(
        texts(&cities.zones),
        ["America/Argentina/Buenos_Aires", "America/New_York"]
    );
    assert!(!model.region_open(3));
    assert_eq!(model.cities_view().title, "America");
    assert!(!model.city_choose(2));
}

#[test]
fn a_step_is_only_for_a_clock_set_by_hand() {
    let mut model = model_with(settings("Europe/Paris", true));
    assert_eq!(model.clock_step(ClockField::Month, false), None);
    told(&mut model, settings("Europe/Paris", false));
    let step = ClockStep {
        field: ClockField::Month,
        up: false,
    };
    assert_eq!(
        model.clock_step(ClockField::Month, false),
        Some(UiCommand::Clock(ClockCommand::Step(step)))
    );
    assert!(!model.clock_due());
}

#[test]
fn only_the_last_word_on_the_pages_shown_is_owed() {
    let mut model = model_with(settings("Europe/Paris", true));
    model.clock_watch(true);
    assert!(model.date_time_view().due);
    assert!(model.utc_choose());
    model.clock_watch(false);
    assert_eq!(
        sent(&mut model),
        [ClockCommand::Zone("UTC".into()), ClockCommand::Watch(false)]
    );
    assert!(!model.date_time_view().due);
}

#[test]
fn the_device_clock_is_read_field_by_field() {
    let mut model = Model::new(Lang::En, "lms");
    let wall = WallClock {
        weekday: 1,
        day: 1,
        month: 8,
        year: 2028,
        hour: 7,
        minute: 5,
    };
    let time = model.device_time(&wall);
    assert_eq!((&*time.time.hour, time.time.minute), ("07", 5));
    assert_eq!([time.day, time.month, time.year], ["1", "August", "2028"]);
    in_french(&mut model);
    let time = model.device_time(&wall);
    assert_eq!(time.month, "Août");
    assert!(time.line.ends_with(" · 07:05"));
}
