//! Settings and the pages it opens on a strip: the row a finger finds, the keys, the way back.

use super::*;
use crate::scenes::battery::LOW;
use crate::scenes::settings::{GROUPS, OPTIONAL, Setting};
use crate::tests::delete::finger;
use crate::tests::settings::{absent, change};
use melosik_core::{
    BatteryLevel, ClockCommand, CurrentWifi, Language, Level, ListedServer, NetworkCommand,
    NetworkView, NotKept, Security, ServerAddress, ServerView, SettingsView, Ssid, Wifi,
    WifiNetwork, Wired,
};

const TOP: f32 = 88.0;
const PITCH: f32 = 101.0;
const ROW: f32 = 100.0;
const TITLE: f32 = 44.0;
const BACK: (f32, f32) = (60.0, 44.0);

fn on_strip(name: &str, size: (u32, u32)) -> Screen {
    let mut scene = scene_named(name);
    scene.strip = true;
    Screen::on(scene, size)
}

fn column_w(canvas: f32) -> f32 {
    (canvas - 37.0) / 2.0
}

fn column_x(canvas: f32, right: bool) -> f32 {
    if right { 33.0 + column_w(canvas) } else { 8.0 }
}

/// The box of a row of a list, `total` rows being read down the left column, then the right one.
pub(super) fn cell(canvas: f32, index: usize, total: usize) -> [f32; 4] {
    let half = total.div_ceil(2);
    let x = column_x(canvas, index >= half);
    [
        x,
        TOP + PITCH * (index % half) as f32,
        column_w(canvas),
        ROW,
    ]
}

/// The box of a row of Settings, the page being at its top.
pub(super) fn setting(canvas: f32, row: Setting, absent: &[Setting]) -> [f32; 4] {
    for (right, groups) in [(false, &GROUPS[..2]), (true, &GROUPS[2..])] {
        let mut y = TOP;
        for group in groups {
            y += TITLE;
            for &other in group.iter().filter(|other| !absent.contains(other)) {
                if other == row {
                    return [column_x(canvas, right), y, column_w(canvas), ROW];
                }
                y += PITCH;
            }
        }
    }
    panic!("no {row:?} row");
}

fn inside([x, y, w, h]: [f32; 4]) -> [(f32, f32); 4] {
    corners([x + 3.0, y + 3.0, w - 6.0, h - 6.0])
}

pub(super) fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

pub(super) fn drag(screen: &Screen, path: &[(f32, f32)]) {
    let unit = screen.unit();
    let path: Vec<_> = path.iter().map(|(x, y)| (x * unit, y * unit)).collect();
    finger(&screen.ui, 100, &path);
    render::advance_clock(Duration::from_secs(2));
    screen.rest();
}

fn page_of(row: Setting) -> Page {
    match row {
        Setting::Brightness => Page::Brightness,
        Setting::Night => Page::Night,
        Setting::Idle => Page::IdleDelay,
        Setting::Battery => Page::BatteryLevel,
        Setting::Volume => Page::AlarmVolume,
        Setting::Waveform => Page::Settings,
        Setting::Network => Page::Network,
        Setting::Server => Page::Server,
        Setting::Player => Page::PlayerName,
        Setting::Clock => Page::DateTime,
        Setting::Language => Page::Language,
        Setting::About => Page::About,
    }
}

#[test]
fn a_row_of_each_column_opens_its_page_and_back_returns_to_settings() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for row in [
            Setting::Night,
            Setting::Idle,
            Setting::Server,
            Setting::Player,
            Setting::Clock,
        ] {
            for at in inside(setting(canvas, row, OPTIONAL)) {
                let screen = on_strip("settings", size);
                screen.tap(at);
                assert_eq!(screen.found().0, page_of(row), "{size:?} {row:?} {at:?}");
                screen.tap(BACK);
                assert_eq!(screen.found().0, Page::Settings, "{size:?} {row:?}");
            }
        }
    }
}

/// What a finger changed: the page, what it shows, what was asked.
fn told(screen: &Screen) -> String {
    let ui = &screen.ui;
    let (network, server) = (ui.get_network(), ui.get_server());
    format!(
        "{:?} {:?} {} {:?} {} {} {} {} {:?}",
        ui.get_page(),
        network.stage,
        network.head,
        server.stage,
        server.head,
        ui.get_cities().title,
        ui.get_licence().title,
        ui.get_keyboard().open,
        sent(screen),
    )
}

/// The knob is not a finger: what is asked of it is left out.
fn sent(screen: &Screen) -> Vec<UiCommand> {
    let mut sent = screen.sink.sent.take();
    sent.retain(|command| !matches!(command, UiCommand::TakeKnob(_)));
    sent
}

fn on_low_battery(name: &str, size: (u32, u32)) -> Screen {
    let mut scene = scene_named(name);
    scene.strip = true;
    scene
        .model
        .apply(&UiUpdate::Battery(Some(LOW)), Duration::from_secs(1));
    let screen = Screen::on(scene, size);
    assert!(screen.ui.get_battery_banner().open);
    screen
}

/// Drags a list to its end, whatever its length.
pub(super) fn to_the_end(screen: &Screen, x: f32) {
    for _ in 0..12 {
        drag(screen, &[(x, 480.0), (x, 120.0), (x, 120.0)]);
    }
}

type Pick = fn(&AppWindow, i32);
type Total = fn(&AppWindow) -> usize;

/// Each list, the rows it has and what one of them does.
const LISTS: [(&str, Total, Pick); 9] = [
    ("language", |_| 2, |ui, row| ui.invoke_choose_language(row)),
    ("idle", |_| 6, |ui, row| ui.invoke_choose_idle(row)),
    (
        "battery-level",
        |_| 2,
        |ui, row| {
            ui.invoke_choose_battery_level(row);
        },
    ),
    (
        "network-list",
        |ui| ui.get_network().rows.row_count(),
        |ui, row| ui.invoke_network_pick(row),
    ),
    (
        "network-list-many",
        |ui| ui.get_network().rows.row_count(),
        |ui, row| ui.invoke_network_pick(row),
    ),
    (
        "server-list",
        |ui| ui.get_server().rows.row_count(),
        |ui, row| ui.invoke_server_pick(row),
    ),
    (
        "cities-europe",
        |ui| ui.get_cities().zones.row_count(),
        |ui, row| ui.invoke_choose_city(row),
    ),
    (
        "time-zone",
        |ui| ui.get_zones().regions.row_count() + 1,
        |ui, row| {
            if row < i32::try_from(ui.get_zones().regions.row_count()).unwrap() {
                ui.invoke_open_region(row);
                ui.invoke_open(Page::ZoneCities);
            } else {
                ui.invoke_choose_utc();
            }
        },
    ),
    (
        "licences",
        |ui| ui.get_licences().rows.row_count(),
        |ui, row| {
            ui.invoke_open_licence(row);
            ui.invoke_open(Page::LicenceText);
        },
    ),
];

#[test]
fn a_finger_finds_the_row_it_touches_in_both_columns_of_every_list() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for (name, total, pick) in LISTS {
            let total = total(&on_strip(name, size).ui);
            let half = total.div_ceil(2);
            let mut answers = Vec::new();
            for row in [0, half - 1, half, total - 1] {
                let place = cell(canvas, row, total);
                if place[1] + place[3] > 594.0 {
                    continue;
                }
                let screen = on_strip(name, size);
                sent(&screen);
                pick(&screen.ui, i32::try_from(row).unwrap());
                screen.rest();
                let wanted = told(&screen);
                for at in inside(place) {
                    let screen = on_strip(name, size);
                    // The cities open on the chosen one.
                    screen.ui.set_cities_scroll(0.0);
                    screen.rest();
                    sent(&screen);
                    screen.tap(at);
                    assert_eq!(told(&screen), wanted, "{name} {size:?} {row} {at:?}");
                }
                answers.push(wanted);
            }
            answers.sort();
            answers.dedup();
            assert!(answers.len() > 1, "{name} {size:?}: {answers:?}");
        }
    }
}

#[test]
fn the_whole_row_of_the_waveform_turns_it_over() {
    for size in STRIP_SIZES {
        for at in inside(setting(canvas(size), Setting::Waveform, OPTIONAL)) {
            let screen = on_strip("settings", size);
            let shown = screen.ui.get_settings().waveform_on;
            sent(&screen);
            screen.tap(at);
            assert_eq!(
                sent(&screen),
                [UiCommand::Setting(SettingChange::Waveform(!shown))],
                "{size:?} {at:?}"
            );
            assert_eq!(screen.ui.get_page(), Page::Settings);
        }
    }
}

/// The left end and the length of the bar of a slider of the page of brightness. The handle stays
/// `HANDLE` inside of each end.
fn bar(canvas: f32, night: bool) -> (f32, f32) {
    let half = canvas / 2.0;
    (if night { half + 24.0 } else { 24.0 }, half - 48.0)
}

const HANDLE: f32 = 20.0;
const DAY_Y: f32 = 196.0;

/// The levels shown, by day and by night.
fn levels(screen: &Screen) -> [i32; 2] {
    let data = screen.ui.get_brightness();
    [data.day.percent, data.night.percent]
}

fn asked(screen: &Screen) -> Vec<UiCommand> {
    let mut asked = sent(screen);
    asked.retain(|command| matches!(command, UiCommand::Setting(_)));
    asked
}

fn light(night: bool, percent: i32) -> UiCommand {
    let percent = u8::try_from(percent).unwrap();
    UiCommand::Setting(if night {
        SettingChange::NightPercent(percent)
    } else {
        SettingChange::DayPercent(percent)
    })
}

#[test]
fn each_half_of_the_page_of_brightness_drags_its_own_slider() {
    for size in STRIP_SIZES {
        for (night, from, to) in [(false, 70, 40), (true, 9, 13)] {
            let screen = on_strip("brightness", size);
            let before = levels(&screen);
            let (x, length) = bar(canvas(size), night);
            let (x, length) = (x + HANDLE, length - 2.0 * HANDLE);
            let at = |percent: i32| (x + length * percent as f32 / 100.0, DAY_Y + 96.0);
            sent(&screen);
            drag(&screen, &[at(from), at(to)]);
            let after = levels(&screen);
            let [moved, other] = [usize::from(night), usize::from(!night)];
            assert_eq!(after[other], before[other], "{size:?} night {night}");
            assert!((after[moved] - to).abs() <= 1, "{size:?} {after:?}");
            assert_eq!(asked(&screen).last(), Some(&light(night, after[moved])));
        }
    }
}

fn light_key(canvas: f32, night: bool, up: bool) -> [f32; 4] {
    let (x, length) = bar(canvas, night);
    let x = if up { x + length - 240.0 } else { x };
    [x, DAY_Y + 144.0, 240.0, 120.0]
}

#[test]
fn the_keys_under_a_slider_take_it_one_step_down_or_up() {
    for size in STRIP_SIZES {
        for (night, up) in [(false, false), (false, true), (true, false), (true, true)] {
            for at in inside(light_key(canvas(size), night, up)) {
                let screen = on_strip("brightness", size);
                let before = levels(&screen);
                sent(&screen);
                screen.tap(at);
                let mut wanted = before;
                let level = &mut wanted[usize::from(night)];
                *level += if up { 5 } else { -5 };
                *level = (*level).clamp(8, if night { 20 } else { 100 });
                assert_ne!(wanted, before, "the scene leaves a step both ways");
                let level = wanted[usize::from(night)];
                let what = format!("{size:?} night {night} up {up} {at:?}");
                assert_eq!(levels(&screen), wanted, "{what}");
                assert_eq!(asked(&screen), [light(night, level)], "{what}");
            }
        }
    }
}

#[test]
fn a_key_stops_at_the_end_of_its_slider_and_asks_nothing_more() {
    let size = (1280, 400);
    for (night, up, end) in [(false, false, 8), (false, true, 100), (true, true, 20)] {
        let screen = on_strip("brightness", size);
        let at = middle(light_key(canvas(size), night, up));
        for _ in 0..21 {
            screen.tap(at);
        }
        assert_eq!(levels(&screen)[usize::from(night)], end);
        sent(&screen);
        screen.tap(at);
        assert_eq!(asked(&screen), []);
    }
}

#[test]
fn a_key_does_nothing_without_a_slider_or_under_a_finger() {
    let size = (1280, 400);
    let settings = on_strip("settings", size);
    sent(&settings);
    settings.ui.invoke_brightness_step(false, 1);
    assert_eq!(asked(&settings), []);

    let held = on_strip("brightness", size);
    held.ui.invoke_brightness_press(false, 0.5);
    let levels_held = levels(&held);
    sent(&held);
    held.ui.invoke_brightness_step(false, 1);
    assert_eq!(asked(&held), []);
    assert_eq!(levels(&held), levels_held);
}

/// The two keys of a format at the right end of its row.
fn format_key(row: [f32; 4], twelve: bool) -> [f32; 4] {
    let second = row[0] + row[2] - 24.0 - 120.0;
    let x = if twelve { second } else { second - 132.0 };
    [x, row[1] + 6.0, 120.0, 88.0]
}

#[test]
fn the_keys_of_the_time_format_answer_up_to_their_corners() {
    for size in STRIP_SIZES {
        for (name, twelve, wanted) in [
            ("date-time", true, TimeFormat::H12),
            ("date-time-12h", false, TimeFormat::H24),
        ] {
            let key = format_key(cell(canvas(size), 2, 4), twelve);
            for at in inside(key) {
                let screen = on_strip(name, size);
                assert!(screen.ui.get_date_time().network_on);
                sent(&screen);
                screen.tap(at);
                assert_eq!(
                    asked(&screen),
                    [UiCommand::Setting(SettingChange::TimeFormat(wanted))],
                    "{name} {size:?} {at:?}"
                );
            }
        }
    }
}

#[test]
fn the_rows_of_date_and_time_close_up_when_one_is_missing() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for (name, rows, opened) in [
            (
                "date-time",
                4,
                &[(0, Page::TimeZone), (3, Page::DateFormat)][..],
            ),
            (
                "date-time-by-hand",
                5,
                &[
                    (0, Page::TimeZone),
                    (2, Page::SetClock),
                    (4, Page::DateFormat),
                ],
            ),
            ("date-time-formats-only", 2, &[(1, Page::DateFormat)]),
        ] {
            for &(row, page) in opened {
                for at in inside(cell(canvas, row, rows)) {
                    let screen = on_strip(name, size);
                    screen.tap(at);
                    assert_eq!(screen.found().0, page, "{name} {size:?} {row} {at:?}");
                    screen.tap(BACK);
                    assert_eq!(screen.found().0, Page::DateTime, "{name} {size:?}");
                }
            }
        }
        for at in inside(cell(canvas, 1, 4)) {
            let screen = on_strip("date-time", size);
            sent(&screen);
            screen.tap(at);
            assert_eq!(
                sent(&screen),
                [UiCommand::Clock(ClockCommand::NetworkTime(false))],
                "{size:?} {at:?}"
            );
        }
    }
}

#[test]
fn every_wheel_of_the_clock_set_by_hand_steps_both_ways() {
    for size in STRIP_SIZES {
        let left = (canvas(size) - 1072.0) / 2.0;
        let mut asked = Vec::new();
        for x in [0.0, 200.0, 480.0, 656.0, 912.0] {
            for y in [220.0, 420.0] {
                let mut each = Vec::new();
                for at in [left + x + 20.0, left + x + 140.0] {
                    let screen = on_strip("set-clock", size);
                    sent(&screen);
                    screen.tap((at, y));
                    let sent = sent(&screen);
                    assert!(
                        matches!(sent[..], [UiCommand::Clock(ClockCommand::Step(_))]),
                        "{size:?} {x} {y}: {sent:?}"
                    );
                    each.push(format!("{sent:?}"));
                }
                assert_eq!(each[0], each[1]);
                asked.push(each.swap_remove(0));
            }
        }
        asked.sort();
        asked.dedup();
        assert_eq!(asked.len(), 10, "{size:?}: a field answers for another");
    }
}

#[test]
fn a_city_is_chosen_under_the_region_it_was_opened_from() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        let start = on_strip("time-zone", size);
        let regions = start.ui.get_zones().regions;
        let total = regions.row_count() + 1;
        for region in [0, total.div_ceil(2)] {
            let screen = on_strip("time-zone", size);
            screen.tap(middle(cell(canvas, region, total)));
            assert_eq!(screen.found().0, Page::ZoneCities, "{size:?} {region}");
            let cities = screen.ui.get_cities();
            assert_eq!(cities.title, regions.row_data(region).unwrap());
            let zones: Vec<_> = cities.zones.iter().map(|zone| zone.to_string()).collect();
            // Its scroll is where the zone in use is, or at the top.
            screen.ui.set_cities_scroll(0.0);
            screen.rest();
            sent(&screen);
            screen.tap(middle(cell(canvas, 1, zones.len())));
            assert_eq!(
                sent(&screen),
                [UiCommand::Clock(ClockCommand::Zone(zones[1].clone()))],
                "{size:?} {region}"
            );
        }
    }
}

type Act = fn(&AppWindow);

/// The keys under what a page says: the main one, then the other when there is one.
fn page_key(canvas: f32, second: bool, both: bool) -> [f32; 4] {
    let x = match (both, second) {
        (false, _) => (canvas - 500.0) / 2.0,
        (true, false) => (canvas - 24.0) / 2.0 - 500.0,
        (true, true) => (canvas + 24.0) / 2.0,
    };
    [x, 410.0, 500.0, 88.0]
}

#[test]
fn the_keys_of_the_network_and_of_the_server_answer_up_to_their_corners() {
    let network: [Act; 2] = [
        |ui| ui.invoke_network_main(),
        |ui| ui.invoke_network_other(),
    ];
    let server: [Act; 2] = [|ui| ui.invoke_server_main(), |ui| ui.invoke_server_other()];
    for size in STRIP_SIZES {
        for (name, acts) in [
            ("network-connecting", network),
            ("network-details", network),
            ("network-none", network),
            ("network-wrong-password", network),
            ("server-not-answering", server),
            ("server-connecting", server),
            ("server-none", server),
        ] {
            let shown = on_strip(name, size);
            let (main, other) = if name.starts_with("network") {
                let data = shown.ui.get_network();
                (data.main, data.other)
            } else {
                let data = shown.ui.get_server();
                (data.main, data.other)
            };
            let there = [!main.is_empty(), !other.is_empty()];
            assert!(there[0] || there[1], "{name}");
            for (second, act) in acts.into_iter().enumerate() {
                if !there[second] {
                    continue;
                }
                let direct = on_strip(name, size);
                sent(&direct);
                act(&direct.ui);
                direct.rest();
                let wanted = told(&direct);
                let key = page_key(canvas(size), second == 1, there[0] && there[1]);
                for at in inside(key) {
                    let screen = on_strip(name, size);
                    let before = told(&screen);
                    assert_ne!(before, wanted, "{name} {second}: the key does nothing");
                    screen.tap(at);
                    assert_eq!(told(&screen), wanted, "{name} {size:?} {second} {at:?}");
                }
            }
        }
    }
}

fn question_key(canvas: f32, action: bool) -> [f32; 4] {
    let left = (canvas - 900.0) / 2.0;
    let x = if action { 900.0 - 32.0 - 402.0 } else { 32.0 };
    [left + x, 342.0, 402.0, 96.0]
}

#[test]
fn the_question_before_a_network_is_forgotten_has_its_two_keys() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for (action, act) in [
            (false, (|ui| ui.invoke_network_other()) as Act),
            (true, |ui| ui.invoke_network_main()),
        ] {
            let direct = on_strip("network-forget", size);
            sent(&direct);
            act(&direct.ui);
            direct.rest();
            let wanted = told(&direct);
            for at in inside(question_key(canvas, action)) {
                let screen = on_strip("network-forget", size);
                sent(&screen);
                screen.tap(at);
                assert_eq!(told(&screen), wanted, "{size:?} {action} {at:?}");
            }
        }
        let screen = on_strip("network-forget", size);
        sent(&screen);
        let before = told(&screen);
        for at in [
            (canvas / 2.0, 300.0),
            (canvas / 2.0, 390.0),
            (40.0, 300.0),
            (canvas - 40.0, 560.0),
        ] {
            screen.tap(at);
            assert_eq!(told(&screen), before, "{size:?} {at:?}");
        }
        screen.tap(middle(question_key(canvas, true)));
        assert!(
            matches!(
                sent(&screen)[..],
                [UiCommand::Network(NetworkCommand::Forget(_))]
            ),
            "{size:?}"
        );
    }
}

#[test]
fn the_rows_of_the_night_answer_in_their_column() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for (name, modes) in [
            (
                "night-page",
                &[NightChoice::Room, NightChoice::Always, NightChoice::Never][..],
            ),
            (
                "night-page-no-sensor",
                &[NightChoice::Always, NightChoice::Never],
            ),
        ] {
            let shown = on_strip(name, size).ui.get_night_page();
            assert_eq!(!shown.room.is_empty(), modes.len() == 3, "{name}");
            for (row, &mode) in modes.iter().enumerate() {
                let direct = on_strip(name, size);
                sent(&direct);
                direct.ui.invoke_choose_night_mode(mode);
                let wanted = asked(&direct);
                assert_eq!(wanted.len(), 1, "{name} {mode:?}");
                let [x, y, w, h] = cell(canvas, row + 1, modes.len() + 2);
                for at in inside([x, y + 104.0, w, h]) {
                    let screen = on_strip(name, size);
                    sent(&screen);
                    screen.tap(at);
                    assert_eq!(asked(&screen), wanted, "{name} {size:?} {mode:?} {at:?}");
                }
            }
        }
    }
}

/// The keys of the two times, at the right end of the row of the hours.
fn time_key(canvas: f32, until: bool) -> [f32; 4] {
    let to = 8.0 + column_w(canvas) - 24.0 - 130.0;
    [if until { to } else { to - 148.0 }, 198.0, 130.0, 88.0]
}

#[test]
fn both_times_of_the_night_open_their_sheet_and_done_keeps_them() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for until in [false, true] {
            for at in inside(time_key(canvas, until)) {
                let screen = on_strip("night-page", size);
                screen.tap(at);
                let opened = screen.ui.get_night_page();
                assert!(opened.sheet, "{size:?} {until} {at:?}");
                let left = (canvas - 720.0) / 2.0;
                // The hour, then the minute, then down again on both.
                let mut seen = vec![format!("{:?}", opened.sheet_time)];
                for (x, y) in [
                    (240.0, 320.0),
                    (480.0, 320.0),
                    (240.0, 530.0),
                    (480.0, 530.0),
                ] {
                    screen.tap((left + x, y));
                    seen.push(format!("{:?}", screen.ui.get_night_page().sheet_time));
                }
                assert!(seen.windows(2).all(|two| two[0] != two[1]), "{seen:?}");
                assert_eq!(seen[0], seen[4]);
                screen.tap((left + 240.0, 320.0));
                sent(&screen);
                screen.tap((left + 560.0 + 48.0 + 128.0, 420.0));
                assert!(!screen.ui.get_night_page().sheet, "{size:?}");
                let asked = asked(&screen);
                let right = match asked[..] {
                    [UiCommand::Setting(SettingChange::NightFrom(_))] => !until,
                    [UiCommand::Setting(SettingChange::NightTo(_))] => until,
                    _ => false,
                };
                assert!(right, "{size:?} {until}: {asked:?}");
            }
        }
        let screen = on_strip("night-page", size);
        screen.tap(middle(time_key(canvas, false)));
        sent(&screen);
        screen.tap((canvas / 2.0, 140.0));
        assert!(!screen.ui.get_night_page().sheet, "{size:?}: beside");
        assert_eq!(asked(&screen), []);
        assert_eq!(screen.ui.get_page(), Page::Night);
    }
}

/// Settings with every row it can have.
pub(super) fn full(not_kept: Option<NotKept>) -> scenes::Scene {
    let mut scene = scene_named("settings-network");
    scene.strip = true;
    let view = SettingsView {
        light: scenes::settings::lit(Language::English).light,
        not_kept,
        ..scenes::battery::offered(Language::English, BatteryLevel::Bar)
    };
    scene.model.apply(&UiUpdate::Settings(view), scene.at);
    scene
}

pub(super) fn scroll(screen: &Screen) -> f32 {
    screen.ui.get_settings_scroll() / screen.unit()
}

/// The last row of each column with everything there, its bottom at `foot`.
fn last(canvas: f32, right: bool, foot: f32) -> [f32; 4] {
    [column_x(canvas, right), foot - PITCH, column_w(canvas), ROW]
}

/// Drags one column and touches the other: a last row that would stay under the banner of the
/// low battery is out of reach.
#[test]
fn both_columns_of_settings_scroll_as_one_up_to_their_last_rows() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for (low, not_kept, end) in [
            (false, None, -188.0),
            (true, None, -276.0),
            (false, Some(NotKept::Storage), -276.0),
        ] {
            let open = || {
                let mut scene = full(not_kept);
                if low {
                    scene
                        .model
                        .apply(&UiUpdate::Battery(Some(LOW)), Duration::from_secs(1));
                }
                let screen = Screen::on(scene, size);
                assert_eq!(absent(&screen.ui), []);
                assert_eq!(screen.ui.get_battery_banner().open, low);
                assert_eq!(scroll(&screen), 0.0);
                screen
            };
            let foot = if low { 506.0 } else { 594.0 };
            for right in [false, true] {
                let screen = open();
                to_the_end(&screen, middle(cell(canvas, usize::from(!right), 2)).0);
                assert!((scroll(&screen) - end).abs() < 1.0, "{size:?} {low}");
                sent(&screen);
                screen.tap(middle(last(canvas, right, foot)));
                if right {
                    assert_eq!(screen.found().0, Page::About, "{size:?} {low}");
                    screen.tap(BACK);
                    assert_eq!(screen.found().0, Page::Settings);
                    assert!((scroll(&screen) - end).abs() < 1.0, "{size:?} {low}: lost");
                } else {
                    assert_eq!(asked(&screen).len(), 1, "{size:?} {low}");
                }
            }
        }
    }
}

#[test]
fn a_banner_lowers_both_columns_and_answers_nothing() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for row in [Setting::Night, Setting::Server] {
            let [x, y, w, h] = setting(canvas, row, &[]);
            let screen = Screen::on(full(Some(NotKept::Storage)), size);
            screen.tap((x + w / 2.0, 130.0));
            assert_eq!(screen.found().0, Page::Settings, "{size:?}");
            screen.tap(middle([x, y + 88.0, w, h]));
            assert_eq!(screen.found().0, page_of(row), "{size:?} {row:?}");
        }
    }
}

#[test]
fn a_row_of_settings_that_is_missing_leaves_no_hole() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for &missing in OPTIONAL {
            let after = match missing {
                Setting::Brightness => Setting::Night,
                Setting::Battery => Setting::Volume,
                _ => Setting::Server,
            };
            let screen = Screen::on(full(None), size);
            change(&screen.ui, |data| match missing {
                Setting::Brightness => data.brightness = "".into(),
                Setting::Battery => data.battery = "".into(),
                _ => data.network = "".into(),
            });
            assert_eq!(absent(&screen.ui), [missing]);
            screen.rest();
            screen.tap(middle(setting(canvas, after, &[missing])));
            assert_eq!(screen.found().0, page_of(after), "{size:?} {missing:?}");
        }
    }
}

/// Takes a list of a page over the low battery to its end: both last rows are then in reach.
#[test]
fn the_banner_of_a_low_battery_hides_no_row_of_a_list() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for (name, total, pick) in LISTS {
            let total = total(&on_strip(name, size).ui);
            let half = total.div_ceil(2);
            for (right, row) in [(false, half - 1), (true, total - 1)] {
                let up = if right { 2 * half - total } else { 0 };
                let end = TOP + PITCH * half as f32;
                let foot = end.min(506.0) - PITCH * up as f32;
                let direct = on_low_battery(name, size);
                sent(&direct);
                pick(&direct.ui, i32::try_from(row).unwrap());
                direct.rest();
                let wanted = told(&direct);
                let screen = on_low_battery(name, size);
                to_the_end(&screen, column_x(canvas, true) + 200.0);
                sent(&screen);
                screen.tap(middle(last(canvas, right, foot)));
                assert_eq!(told(&screen), wanted, "{name} {size:?} right {right}");
            }
        }
    }
}

#[test]
fn a_list_is_where_it_was_after_what_a_row_opened() {
    for size in STRIP_SIZES {
        let x = 200.0;
        let screen = on_low_battery("time-zone", size);
        to_the_end(&screen, x);
        let place = screen.ui.get_zones_scroll();
        assert!(place < 0.0);
        screen.tap((x, 300.0));
        assert_eq!(screen.found().0, Page::ZoneCities);
        screen.tap(BACK);
        assert_eq!(screen.found().0, Page::TimeZone);
        assert_eq!(screen.ui.get_zones_scroll(), place, "{size:?}");
    }
}

fn twelve_networks() -> UiUpdate {
    let networks = (0..12)
        .map(|n| WifiNetwork {
            ssid: Ssid::new(format!("Network {n}")).unwrap(),
            level: Level::Good,
            security: Security::Password,
            mixed: false,
            known: false,
        })
        .collect();
    UiUpdate::Networks(NetworkView {
        wired: Some(Wired::NoCable),
        wifi: Some(Wifi {
            ready: true,
            current: Some(CurrentWifi {
                ssid: Ssid::new("Network 0").unwrap(),
                level: Some(Level::Good),
                address: None,
                mac: None,
            }),
            networks: Some(networks),
            ..Default::default()
        }),
        host: None,
    })
}

fn ten_servers() -> UiUpdate {
    let found = (0..10)
        .map(|n| ListedServer {
            name: format!("Server {n}"),
            address: ServerAddress {
                host: format!("192.168.1.{n}"),
                port: 9000,
            },
        })
        .collect();
    UiUpdate::Server(ServerView {
        found,
        ..Default::default()
    })
}

fn apply(screen: &Screen, name: &str, update: &UiUpdate) {
    let scene = scene_named(name);
    screen.model.borrow_mut().apply(update, scene.at);
    present(&screen.ui, &screen.model.borrow(), &scene.wall, scene.at);
    screen.rest();
}

#[test]
fn the_network_list_is_where_it_was_after_the_question_is_cancelled() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        let screen = on_low_battery("network-list", size);
        apply(&screen, "network-list", &twelve_networks());
        to_the_end(&screen, column_x(canvas, false) + 200.0);
        let shot = screen.rest();
        screen.ui.invoke_network_pick(0);
        screen.rest();
        screen.ui.invoke_network_other();
        screen.rest();
        assert_eq!(screen.ui.get_network().stage, NetworkStage::Asking);
        screen.tap(middle(question_key(canvas, false)));
        assert_eq!(screen.ui.get_network().stage, NetworkStage::Detail);
        screen.tap(BACK);
        assert_eq!(screen.ui.get_network().stage, NetworkStage::List);
        assert!(screen.rest() == shot, "{size:?}");
    }
}

#[test]
fn the_server_list_is_where_it_was_after_the_page_a_row_opened() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        let screen = on_low_battery("server-list", size);
        apply(&screen, "server-list", &ten_servers());
        to_the_end(&screen, column_x(canvas, false) + 200.0);
        let shot = screen.rest();
        // The last row types an address.
        screen.ui.invoke_server_pick(11);
        screen.rest();
        assert_ne!(screen.ui.get_server().stage, ServerStage::List);
        screen.tap(BACK);
        assert_eq!(screen.ui.get_server().stage, ServerStage::List);
        assert!(screen.rest() == shot, "{size:?}");
    }
}

fn turn(ui: &AppWindow, (width, height): (u32, u32)) {
    set_screen(ui, info((width, height)), None);
    render_capture(ui, width, height).unwrap();
}

#[test]
fn a_window_that_changes_shape_keeps_what_its_page_shows() {
    let strip = (1280, 400);
    for name in [
        "settings",
        "network-forget",
        "network-wrong-password",
        "server-connecting",
        "cities-europe",
        "night-sheet",
        "set-clock",
        "brightness",
    ] {
        let screen = on_strip(name, strip);
        let shown = |screen: &Screen| {
            let ui = &screen.ui;
            format!(
                "{} {:?} {:?} {:?}",
                told(screen),
                ui.get_night_page(),
                ui.get_date_time(),
                levels(screen)
            )
        };
        sent(&screen);
        let before = shown(&screen);
        for size in [(720, 720), (1280, 800), strip] {
            turn(&screen.ui, size);
            assert_eq!(shown(&screen), before, "{name} {size:?}");
        }
    }
    let screen = Screen::on(full(None), strip);
    to_the_end(&screen, 200.0);
    turn(&screen.ui, (720, 720));
    turn(&screen.ui, strip);
    assert!((-189.0..=0.0).contains(&scroll(&screen)));
}

/// The labels made long on purpose are cut by an ellipsis: they are left out.
#[test]
fn no_text_of_settings_is_wider_than_its_box() {
    // The narrowest canvas, and so the narrowest boxes.
    let size = (1120, 400);
    let w = canvas(size);
    let column = column_w(w);
    let cut = RefCell::new(Vec::new());
    let mut seen = [0; 5];
    for mut scene in scenes::all() {
        if scene.name.contains("-30") || scene.name.contains("longest") || scene.menu {
            continue;
        }
        let page = scene.page;
        if !matches!(
            page,
            Page::Settings | Page::Brightness | Page::Night | Page::DateTime | Page::BatteryLevel
        ) {
            continue;
        }
        let name = scene.name;
        let fits = |text: &str, size, weight, room: f32| {
            let found = width(text, size, weight);
            if found > room {
                let what = format!("{name} {text:?}: {found} > {room}");
                cut.borrow_mut().push(what);
            }
        };
        scene.strip = true;
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene, size.0, size.1).unwrap();
        match page {
            Page::Settings => {
                seen[0] += 1;
                let data = ui.get_settings();
                for (label, sub) in [
                    (&data.brightness, &data.brightness_sub),
                    (&data.night, &data.night_sub),
                    (&data.idle, &data.idle_sub),
                    (&data.battery, &data.battery_sub),
                    (&data.volume, &data.volume_sub),
                    (&data.network, &data.network_sub),
                    (&data.server, &data.server_sub),
                    (&data.player, &data.player_sub),
                    (&data.clock, &data.clock_sub),
                    (&data.language, &data.language_sub),
                    (&data.about, &data.about_sub),
                ] {
                    fits(label, 28.0, 600.0, column - 164.0);
                    fits(sub, 28.0, 300.0, column - 164.0);
                }
                fits(&data.waveform, 28.0, 600.0, column - 248.0);
                fits(&data.waveform_sub, 28.0, 300.0, column - 248.0);
            }
            Page::Brightness => {
                seen[1] += 1;
                let data = ui.get_brightness();
                for level in [&data.day, &data.night] {
                    fits(&level.label, 36.0, 600.0, w / 2.0 - 48.0 - 160.0);
                    fits(&level.value, 36.0, 600.0, 160.0);
                }
                fits(&data.follow_sub, 28.0, 300.0, w - 348.0);
                fits(&data.hint, 28.0, 300.0, w - 64.0);
            }
            Page::Night => {
                seen[2] += 1;
                let data = ui.get_night_page();
                fits(&data.status, 32.0, 600.0, w - 64.0);
                fits(&data.detail, 28.0, 300.0, w - 64.0);
                fits(
                    &data.hours,
                    28.0,
                    600.0,
                    column - 24.0 - 278.0 - 96.0 - 24.0,
                );
                fits(&data.tip, 28.0, 300.0, column - 64.0);
            }
            Page::DateTime => {
                seen[3] += 1;
                let data = ui.get_date_time();
                fits(&data.zone, 28.0, 600.0, column - 140.0);
                fits(&data.zone_sub, 28.0, 300.0, column - 140.0);
                fits(&data.network, 28.0, 600.0, column - 300.0);
                fits(&data.network_sub, 28.0, 300.0, column - 300.0);
                fits(&data.time_format, 28.0, 600.0, column - 324.0);
            }
            _ => {
                seen[4] += 1;
                let data = ui.get_battery_level();
                for sub in [&data.bar_sub, &data.percent_sub] {
                    fits(sub, 28.0, 300.0, column - 160.0);
                }
            }
        }
    }
    assert!(seen.iter().all(|count| *count >= 3), "{seen:?}");
    assert_eq!(cut.take(), [""; 0]);
}
