use std::cell::Cell;
use std::collections::BTreeSet;

use melosik_core::{
    AmbientView, ClockChange, ClockCommand, ClockField, ClockSettings, ClockStep, RingSound,
    Ringing, UTC_ZONE,
};
use slint::LogicalPosition;
use slint::platform::WindowEvent;
use swash::FontRef;

use super::keyboard::{Shown, apply};
use super::settings::settings_row;
use super::slide::{rest, slide_time};
use super::*;
use crate::editor::REPEAT_TICK;
use crate::scenes::date_time::{by_hand, clock_in, zone_time};
use crate::scenes::settings::Setting;

const BACK: (f32, f32) = (60.0, 44.0);
const HOUR_UP: (f32, f32) = (260.0, 164.0);
const NETWORK_SWITCH: (f32, f32) = (640.0, 244.0);
const EUROPE: u8 = 5;

/// Middle of a row of a list that is not scrolled, at scale 1.
fn list_row(index: u8) -> (f32, f32) {
    (300.0, 148.0 + 96.0 * f32::from(index))
}

fn touch(ui: &AppWindow, (x, y): (f32, f32)) {
    tap(ui, x, y);
    render_capture(ui, 720, 720).unwrap();
}

fn asked(sink: &Sink) -> Vec<ClockCommand> {
    let clock = |c| match c {
        UiCommand::Clock(command) => Some(command),
        _ => None,
    };
    sink.sent.take().into_iter().filter_map(clock).collect()
}

fn at() -> Duration {
    scene_named("date-time").at
}

fn page(name: &str, expected: Page) -> Shown {
    let shown = alarms_with_sink(name);
    assert_eq!(shown.0.get_page(), expected, "{name}");
    asked(&shown.2);
    shown
}

fn answer((ui, model, _): &Shown, settings: ClockSettings) {
    apply(ui, model, &UiUpdate::Clock(Some(settings)), at());
}

fn ring(on: bool) -> UiUpdate {
    UiUpdate::AlarmRinging(on.then(|| Ringing {
        id: "1".to_owned(),
        sound: RingSound::Server,
    }))
}

fn zone(name: &str) -> ClockCommand {
    ClockCommand::Zone(name.to_owned())
}

fn hour_up() -> ClockCommand {
    ClockCommand::Step(ClockStep {
        field: ClockField::Hour,
        up: true,
    })
}

/// The time goes by as it does for the window: a timer due twice in one step fires once.
fn hold(time: Duration) {
    for _ in 0..time.as_millis() / REPEAT_TICK.as_millis() {
        render::advance_clock(REPEAT_TICK);
    }
}

#[test]
fn a_touch_on_the_row_opens_the_page_and_the_device_is_read() {
    let (ui, _model, sink) = page("settings-clock-end", Page::Settings);
    let row = settings_row(&ui, Setting::Clock);
    touch(&ui, row);
    rest(&ui);
    assert_eq!(ui.get_page(), Page::DateTime);
    assert_eq!(asked(&sink), [ClockCommand::Watch(true)]);
    touch(&ui, BACK);
    rest(&ui);
    assert_eq!(ui.get_page(), Page::Settings);
    assert_eq!(asked(&sink), [ClockCommand::Watch(false)]);
}

#[test]
fn the_device_stays_read_from_one_page_to_the_next() {
    let (ui, _model, sink) = page("date-time", Page::DateTime);
    for (row, page) in [(0, Page::TimeZone), (EUROPE, Page::ZoneCities)] {
        touch(&ui, list_row(row));
        rest(&ui);
        assert_eq!(ui.get_page(), page);
    }
    for page in [Page::TimeZone, Page::DateTime] {
        touch(&ui, BACK);
        rest(&ui);
        assert_eq!(ui.get_page(), page);
    }
    assert_eq!(asked(&sink), []);
}

#[test]
fn a_ring_or_sleep_stops_the_reading() {
    let asleep = UiUpdate::Ambient(AmbientView::NightClock);
    for (name, expected) in [
        ("date-time", Page::DateTime),
        ("time-zone", Page::TimeZone),
        ("cities-europe", Page::ZoneCities),
        ("set-clock", Page::SetClock),
    ] {
        for update in [ring(true), asleep.clone()] {
            let (ui, model, sink) = page(name, expected);
            apply(&ui, &model, &update, at());
            assert_eq!(asked(&sink), [ClockCommand::Watch(false)], "{name}");
        }
        let (ui, model, sink) = page(name, expected);
        apply(&ui, &model, &ring(true), at());
        apply(&ui, &model, &ring(false), at());
        rest(&ui);
        assert_eq!(
            asked(&sink),
            [ClockCommand::Watch(false), ClockCommand::Watch(true)],
            "{name}"
        );
    }
}

#[test]
fn a_reading_that_ends_during_a_slide_ends_once() {
    let (ui, _model, sink) = page("date-time", Page::DateTime);
    ui.invoke_open(Page::Settings);
    render::advance_clock(slide_time(&ui) / 5);
    render::render_after(&ui, 720, 720, Duration::ZERO).unwrap();
    assert!(ui.get_sliding());
    assert_eq!(asked(&sink), []);
    render::advance_clock(slide_time(&ui));
    rest(&ui);
    assert_eq!(asked(&sink), [ClockCommand::Watch(false)]);
}

#[test]
fn a_page_whose_device_no_longer_sets_its_clock_gives_way() {
    // The formats are left without a clock to set, so the page of the rows stays.
    for (name, expected) in [
        ("date-time", Page::DateTime),
        ("time-zone", Page::TimeZone),
        ("cities-europe", Page::ZoneCities),
        ("set-clock", Page::SetClock),
    ] {
        let (ui, model, sink) = page(name, expected);
        apply(&ui, &model, &UiUpdate::Clock(None), at());
        rest(&ui);
        let left = match expected {
            Page::DateTime => Page::DateTime,
            _ => Page::Settings,
        };
        assert_eq!(ui.get_page(), left, "{name}");
        assert!(!ui.get_date_time().offered, "{name}");
        assert_eq!(asked(&sink), [ClockCommand::Watch(false)], "{name}");
    }
}

#[test]
fn the_switch_asks_once_and_moves_when_the_device_answers() {
    for spot in [NETWORK_SWITCH, list_row(1)] {
        let shown = page("date-time", Page::DateTime);
        let (ui, _, sink) = &shown;
        touch(ui, spot);
        touch(ui, spot);
        assert_eq!(asked(sink), [ClockCommand::NetworkTime(false)]);
        assert!(ui.get_date_time().network_on);
        answer(
            &shown,
            ClockSettings {
                changes: 1,
                ..by_hand()
            },
        );
        assert!(!ui.get_date_time().network_on);
        touch(ui, spot);
        assert_eq!(asked(sink), [ClockCommand::NetworkTime(true)]);
    }
}

#[test]
fn the_clock_is_set_by_hand_only_without_the_network() {
    let shown = page("date-time", Page::DateTime);
    let ui = &shown.0;
    touch(ui, list_row(2));
    rest(ui);
    assert_eq!(ui.get_page(), Page::DateTime);
    answer(&shown, by_hand());
    touch(ui, list_row(2));
    rest(ui);
    assert_eq!(ui.get_page(), Page::SetClock);
    // The network sets it again: back to the page before.
    answer(&shown, clock_in("Europe/Paris"));
    rest(ui);
    assert_eq!(ui.get_page(), Page::DateTime);
}

#[test]
fn a_city_is_asked_and_its_mark_moves_with_the_answer() {
    let shown = page("cities-europe", Page::ZoneCities);
    let (ui, _, sink) = &shown;
    let present = ui.get_zones().city;
    let beside = list_row(0).1 + 96.0 * (present + 1) as f32 + ui.get_cities_scroll();
    let name = ui
        .get_cities()
        .zones
        .row_data(present as usize + 1)
        .unwrap();
    touch(ui, (300.0, beside));
    touch(ui, (300.0, beside - 192.0));
    assert_eq!(asked(sink), [zone(&name)]);
    assert_eq!(ui.get_zones().city, present);
    assert_eq!(ui.get_zones().city_asked, present + 1);
    answer(
        &shown,
        ClockSettings {
            changes: 1,
            ..clock_in(&name)
        },
    );
    assert_eq!(ui.get_zones().city, present + 1);
    assert_eq!(ui.get_zones().city_asked, -1);
    assert_eq!(ui.get_page(), Page::ZoneCities);
}

#[test]
fn utc_applies_at_once() {
    let (ui, _model, sink) = page("time-zone", Page::TimeZone);
    // The last row stands at the bottom of the view.
    ui.set_zones_scroll(-(9.0 * 96.0 - 620.0));
    rest(&ui);
    touch(&ui, (300.0, 672.0));
    assert_eq!(asked(&sink), [zone(UTC_ZONE)]);
    assert_eq!(ui.get_page(), Page::TimeZone);
}

#[test]
fn the_regions_open_on_utc_when_the_device_is_there() {
    for (settings, scroll) in [(UTC_ZONE, 620.0 - 9.0 * 96.0), ("Europe/Paris", 0.0)] {
        let shown = page("date-time", Page::DateTime);
        let ui = &shown.0;
        answer(&shown, clock_in(settings));
        touch(ui, list_row(0));
        rest(ui);
        assert_eq!(ui.get_page(), Page::TimeZone);
        assert_eq!(ui.get_zones_scroll(), scroll, "{settings}");
    }
}

#[test]
fn a_list_of_cities_opens_on_the_one_of_the_device() {
    // Whether the city is far enough from both ends of its list to stand in the middle.
    for (settings, region, centred, middle) in [
        ("America/New_York", 1, true, true),
        ("Europe/Kaliningrad", EUROPE, true, true),
        ("Europe/Paris", EUROPE, true, false),
        ("America/Adak", 1, true, false),
        ("America/Vancouver", 1, true, false),
        // A region the device is not in opens at its top.
        ("Europe/Paris", 1, false, false),
    ] {
        let shown = page("time-zone", Page::TimeZone);
        let (ui, _, _) = &shown;
        answer(&shown, clock_in(settings));
        touch(ui, list_row(region));
        rest(ui);
        assert_eq!(ui.get_page(), Page::ZoneCities);
        let city = ui.get_zones().city;
        assert_eq!(city >= 0, centred);
        if centred {
            let y = 96.0 * city as f32 + ui.get_cities_scroll();
            assert!((0.0..=620.0 - 96.0).contains(&y), "{settings}: {y}");
            if middle {
                let centre = (620.0 - 96.0) / 2.0;
                assert!((y - centre).abs() <= 96.0, "{settings}: {y}");
            }
        } else {
            assert_eq!(ui.get_cities_scroll(), 0.0);
        }
    }
}

#[test]
fn only_the_cities_in_sight_are_timed_and_again_at_the_minute() {
    let (ui, model, _sink) = page("cities-america", Page::ZoneCities);
    let timed = Rc::new(RefCell::new(BTreeSet::new()));
    let seen = timed.clone();
    wire_zone_times(&ui, move |zone| {
        seen.borrow_mut().insert(zone.to_owned());
        zone_time(zone)
    });
    let count = ui.get_cities().zones.row_count();
    let minute = |minute| {
        let wall = WallClock {
            minute,
            ..scenes::all()[0].wall
        };
        present(&ui, &model.borrow(), &wall, at());
        render_capture(&ui, 720, 720).unwrap();
        timed.take()
    };
    let first = minute(43);
    assert!(first.contains("America/New_York"));
    assert!(first.len() <= 8 && first.len() < count, "{first:?}");
    assert_eq!(minute(43), BTreeSet::new());
    assert_eq!(minute(44), first);
    ui.set_cities_scroll(0.0);
    render_capture(&ui, 720, 720).unwrap();
    assert!(
        timed
            .take()
            .is_disjoint(&BTreeSet::from(["America/New_York".to_owned()]))
    );
}

#[test]
fn a_held_key_repeats_until_the_finger_leaves() {
    let (ui, _model, sink) = page("set-clock", Page::SetClock);
    press(&ui, HOUR_UP);
    assert_eq!(asked(&sink), [hour_up()]);
    hold(Duration::from_millis(350));
    assert_eq!(asked(&sink), []);
    hold(Duration::from_millis(50));
    assert_eq!(asked(&sink), [hour_up()]);
    hold(Duration::from_millis(450));
    assert_eq!(asked(&sink), vec![hour_up(); 3]);
    release(&ui, HOUR_UP);
    hold(Duration::from_secs(1));
    assert_eq!(asked(&sink), []);
}

#[test]
fn each_key_steps_its_field() {
    let (ui, _model, sink) = page("set-clock", Page::SetClock);
    for (field, x, up, down) in [
        (ClockField::Hour, 260.0, 164.0, 364.0),
        (ClockField::Minute, 460.0, 164.0, 364.0),
        (ClockField::Day, 144.0, 468.0, 632.0),
        (ClockField::Month, 360.0, 468.0, 632.0),
        (ClockField::Year, 576.0, 468.0, 632.0),
    ] {
        for (y, up) in [(up, true), (down, false)] {
            touch(&ui, (x, y));
            let step = ClockCommand::Step(ClockStep { field, up });
            assert_eq!(asked(&sink), [step]);
        }
    }
}

#[test]
fn a_held_key_ends_with_its_page() {
    type End = fn(&Shown);
    let ends: [(&str, End); 5] = [
        ("ring", |(ui, model, _)| apply(ui, model, &ring(true), at())),
        ("sleep", |(ui, model, _)| {
            let asleep = UiUpdate::Ambient(AmbientView::NightClock);
            apply(ui, model, &asleep, at());
        }),
        ("network", |shown| answer(shown, clock_in("Europe/Paris"))),
        ("no command", |(ui, model, _)| {
            apply(ui, model, &UiUpdate::Clock(None), at());
        }),
        ("back", |(ui, _, _)| ui.invoke_back()),
    ];
    for (name, end) in ends {
        let shown = page("set-clock", Page::SetClock);
        let (ui, _, sink) = &shown;
        press(ui, HOUR_UP);
        hold(Duration::from_millis(400));
        assert_eq!(asked(sink), vec![hour_up(); 2], "{name}");
        end(&shown);
        hold(Duration::from_secs(2));
        let steps = asked(sink).into_iter().filter(|c| *c == hour_up()).count();
        assert_eq!(steps, 0, "{name}");
    }
}

#[test]
fn a_full_queue_keeps_the_changes_and_drops_the_steps() {
    let (ui, _model, sink) = page("date-time", Page::DateTime);
    sink.full.set(true);
    touch(&ui, NETWORK_SWITCH);
    assert_eq!(asked(&sink), []);
    sink.full.set(false);
    render::advance_clock(OFFER_RETRY);
    assert_eq!(asked(&sink), [ClockCommand::NetworkTime(false)]);

    let (ui, _model, sink) = page("set-clock", Page::SetClock);
    sink.full.set(true);
    touch(&ui, HOUR_UP);
    sink.full.set(false);
    render::advance_clock(OFFER_RETRY);
    assert_eq!(asked(&sink), []);
}

/// The last city stays within reach above the banner of a failure.
#[test]
fn the_banner_of_a_failure_covers_no_row() {
    let shown = page("cities-america", Page::ZoneCities);
    let ui = &shown.0;
    ui.set_cities_scroll(-10_000.0);
    rest(ui);
    let rows = ui.get_cities().labels.row_count() as f32 * 96.0;
    ui.set_cities_scroll(620.0 - rows);
    rest(ui);
    answer(
        &shown,
        ClockSettings {
            failed: Some(ClockChange::Zone("America/Denver".to_owned())),
            changes: 1,
            ..clock_in("America/New_York")
        },
    );
    rest(ui);
    // As far as a finger can take the list.
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(360.0, 300.0),
        delta_x: 0.0,
        delta_y: -10_000.0,
    });
    rest(ui);
    let theme = ui.global::<Theme>();
    let banner = theme.get_ed_banner_y();
    let bottom = theme.get_dt_list_y() + rows + ui.get_cities_scroll();
    assert!(
        bottom <= banner && bottom > banner - 96.0,
        "{bottom} {banner}"
    );
    assert_ne!(ui.get_date_time().failure, "");
}

/// Width at scale 1 of a text of the general font, which has no kerning on screen.
pub(super) fn width(text: &str, size: f32, weight: f32) -> f32 {
    let bytes = include_bytes!("../../fonts/Cantarell-VF.otf");
    let font = FontRef::from_index(bytes, 0).unwrap();
    let coords: Vec<_> = font
        .variations()
        .normalized_coords([("wght", weight)])
        .collect();
    let metrics = font.glyph_metrics(&coords).scale(size);
    let map = font.charmap();
    text.chars()
        .map(|c| metrics.advance_width(map.map(c)))
        .sum()
}

/// The widths are all scaled alike, and so are the texts.
#[test]
fn no_text_is_wider_than_its_box() {
    let widest = Cell::new(0.0_f32);
    let fits = |text: &str, size, weight, room: f32| {
        let w = width(text, size, weight);
        widest.set(widest.get().max(w));
        assert!(w <= room, "{text:?}: {w} > {room}");
    };
    let shown = page("date-time", Page::DateTime);
    let theme = shown.0.global::<Theme>();
    // The label of a row with a mark or a switch at its end, of a row without, the title of a
    // header, and the text of a banner.
    let page_w = theme.get_scale() * 720.0;
    let short = page_w - theme.get_dt_x() - theme.get_dt_zone_lbl_r();
    let row = page_w - theme.get_dt_x() - theme.get_dt_row_lbl_r();
    let title = page_w - 2.0 * theme.get_hdr_t_x();
    let banner = theme.get_banner_text_w();
    // Every city of the time zone database whose label is long, and both languages.
    let cities = [
        "ComodRivadavia, Argentina",
        "New Salem, North Dakota",
        "Indianapolis, Indiana",
        "Port-au-Prince",
        "DumontDUrville",
    ];
    for city in cities {
        fits(city, 28.0, 600.0, short);
    }
    for scene in scenes::date_time::all() {
        let view = scene.model.date_time_view();
        fits(&view.title, 36.0, 600.0, title);
        fits(&view.set, 36.0, 600.0, title);
        fits(&view.zone, 28.0, 600.0, row);
        fits(&view.zone_sub, 28.0, 300.0, row);
        fits(&view.network, 28.0, 600.0, short);
        fits(&view.network_sub, 28.0, 300.0, short);
        fits(&view.failure, 28.0, 600.0, banner);
        let zones = scene.model.zones_view();
        fits(&zones.title, 36.0, 600.0, title);
        for region in zones.regions.iter() {
            fits(&region, 28.0, 600.0, short);
            fits(&region, 36.0, 600.0, title);
        }
        for label in scene.model.cities_view().labels.iter() {
            fits(&label, 28.0, 600.0, short);
        }
        let line = scene.model.device_time(&scene.wall).line;
        fits(&line, 28.0, 300.0, row);
    }
    assert!(widest.get() > 300.0);
}
