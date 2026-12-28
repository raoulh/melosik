//! The Night page: its modes, its time sheet and the theme it leads to.

use super::night::shows;
use super::settings::{Setting, settings_row};
use super::slide::{refresh, rest, slide_time};
use super::*;
use crate::scenes::battery::LOW;
use crate::scenes::settings::posted;
use melosik_core::{Language, NightMode, NightView, SettingsView, UiUpdate};

const ROW_H: f32 = 96.0;
const FROM: (f32, f32) = (478.0, 240.0);
const TO: (f32, f32) = (626.0, 240.0);
const HOUR_X: f32 = 240.0;
const MINUTE_X: f32 = 480.0;
const PLUS_Y: f32 = 350.0;
const MINUS_Y: f32 = 560.0;
const DONE: (f32, f32) = (360.0, 668.0);
const OUTSIDE: (f32, f32) = (360.0, 150.0);
/// Longer than a key waits before it repeats, in milliseconds.
const HELD: u64 = 1000;

fn row(index: u8) -> (f32, f32) {
    (200.0, 192.0 + ROW_H * (f32::from(index) + 0.5))
}

fn settle(ui: &AppWindow) {
    rest(ui);
    render::advance_clock(Duration::ZERO);
    render::advance_clock(slide_time(ui));
    rest(ui);
    render::advance_clock(Duration::ZERO);
}

fn changes(sink: &Sink) -> Vec<SettingChange> {
    let sent = sink.sent.take();
    sent.into_iter()
        .filter_map(|command| match command {
            UiCommand::Setting(change) => Some(change),
            _ => None,
        })
        .collect()
}

fn time(ui: &AppWindow) -> String {
    let page = ui.get_night_page();
    assert!(page.sheet);
    format!("{}:{}", page.sheet_hour, page.sheet_minute)
}

#[test]
fn a_mode_is_asked_by_its_row_and_the_one_in_force_is_not() {
    use NightMode::{Always, Never, Room};
    for (name, modes) in [
        ("night-page", &[Room, Always, Never][..]),
        ("night-page-no-sensor", &[Always, Never]),
    ] {
        let (ui, _model, sink) = alarms_with_sink(name);
        tap(&ui, row(0).0, row(0).1);
        assert_eq!(changes(&sink), []);
        for (index, mode) in (1..).zip(modes) {
            tap(&ui, row(index).0, row(index).1);
            assert_eq!(changes(&sink), [SettingChange::NightMode(*mode)]);
        }
        sink.full.set(true);
        tap(&ui, row(1).0, row(1).1);
        sink.full.set(false);
        assert_eq!(changes(&sink), [], "tapped again if the queue is full");
    }
}

#[test]
fn the_time_keys_open_the_sheet_only_between_set_hours() {
    for (name, opens) in [("night-page", true), ("night-page-always", false)] {
        for (key, end) in [(FROM, false), (TO, true)] {
            let (ui, _model, sink) = alarms_with_sink(name);
            tap(&ui, key.0, key.1);
            assert_eq!(ui.get_night_page().sheet, opens, "{name}");
            if opens {
                assert_eq!(time(&ui), if end { "07:00" } else { "22:00" });
                assert_eq!(changes(&sink), [], "the key is not the row");
            }
        }
    }
}

#[test]
fn the_keys_of_the_sheet_wrap_and_done_keeps_the_time() {
    let (ui, _model, sink) = alarms_with_sink("night-sheet");
    for (x, y, shown) in [
        (HOUR_X, PLUS_Y, "23:00"),
        (HOUR_X, PLUS_Y, "00:00"),
        (MINUTE_X, MINUS_Y, "00:55"),
        (HOUR_X, MINUS_Y, "23:55"),
        (MINUTE_X, PLUS_Y, "23:00"),
        (MINUTE_X, PLUS_Y, "23:05"),
    ] {
        tap(&ui, x, y);
        assert_eq!(time(&ui), shown);
    }
    sink.full.set(true);
    tap(&ui, DONE.0, DONE.1);
    assert_eq!(time(&ui), "23:05", "nothing is lost on a full queue");
    sink.full.set(false);
    tap(&ui, DONE.0, DONE.1);
    assert!(!ui.get_night_page().sheet);
    assert_eq!(changes(&sink), [SettingChange::NightFrom(23 * 60 + 5)]);
}

#[test]
fn the_low_banner_leaves_the_sheet_its_keys_and_the_last_row_after_a_touch() {
    let (ui, model, sink) = alarms_with_sink("night-page");
    refresh(&ui, &model, &UiUpdate::Battery(Some(LOW)));
    rest(&ui);
    let banner = (360.0, 664.0);
    tap(&ui, FROM.0, FROM.1);
    tap(&ui, HOUR_X, PLUS_Y);
    tap(&ui, DONE.0, DONE.1);
    assert!(!ui.get_night_page().sheet);
    assert_eq!(changes(&sink), [SettingChange::NightFrom(23 * 60)]);
    assert!(ui.get_battery_banner().open, "it was only out of sight");
    // It covers the foot of the row of the theme.
    for page in [Page::Night, Page::NightTheme] {
        tap(&ui, banner.0, banner.1);
        settle(&ui);
        assert_eq!(ui.get_page(), page);
        assert!(!ui.get_battery_banner().open);
    }
}

#[test]
fn a_held_key_repeats_until_the_finger_or_the_sheet_goes() {
    let (ui, _model, sink) = alarms_with_sink("night-sheet-end");
    press(&ui, (HOUR_X, PLUS_Y));
    assert_eq!(time(&ui), "08:00");
    for _ in 0..4 {
        held_for(HELD);
    }
    let held = time(&ui);
    assert!(held.as_str() > "09:00", "{held}");
    release(&ui, (HOUR_X, PLUS_Y));
    held_for(HELD);
    assert_eq!(time(&ui), held);

    press(&ui, (HOUR_X, PLUS_Y));
    ui.invoke_back();
    held_for(HELD);
    assert!(!ui.get_night_page().sheet);
    ui.invoke_night_sheet_open(true);
    held_for(HELD);
    assert_eq!(time(&ui), "07:00", "the key was let go with its sheet");
    assert_eq!(changes(&sink), []);
}

#[test]
fn a_touch_outside_and_back_leave_the_time_as_it_was() {
    let ways: [&dyn Fn(&AppWindow); 4] = [
        &|ui| tap(ui, OUTSIDE.0, OUTSIDE.1),
        &|ui| tap(ui, BACK.0, BACK.1),
        &|ui| ui.invoke_back(),
        &|ui| tap(ui, DONE.0, DONE.1),
    ];
    for (index, close) in ways.iter().enumerate() {
        let (ui, _model, sink) = alarms_with_sink("night-sheet");
        if index < 3 {
            tap(&ui, HOUR_X, PLUS_Y);
        }
        close(&ui);
        settle(&ui);
        assert!(!ui.get_night_page().sheet, "{index}");
        assert_eq!(ui.get_page(), Page::Night, "{index}");
        assert_eq!(changes(&sink), [], "{index}");
    }
}

#[test]
fn the_night_that_comes_closes_the_sheet() {
    let (ui, model, sink) = alarms_with_sink("night-sheet");
    tap(&ui, HOUR_X, PLUS_Y);
    shows(&ui, &model, AmbientView::NightClock);
    settle(&ui);
    assert!(!model.borrow().night_page_view().sheet);
    assert_eq!(changes(&sink), []);
}

#[test]
fn the_theme_opens_from_the_page_and_goes_back_to_it() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let (x, y) = settings_row(&ui, Setting::Night);
    tap(&ui, x, y);
    settle(&ui);
    assert_eq!(ui.get_page(), Page::Night);
    let theme = ui.get_night_page();
    // The rows of the modes come first.
    let modes = if theme.room.is_empty() { 3 } else { 4 };
    tap(&ui, row(modes).0, row(modes).1);
    settle(&ui);
    assert_eq!(ui.get_page(), Page::NightTheme);
    tap(&ui, BACK.0, BACK.1);
    settle(&ui);
    assert_eq!(ui.get_page(), Page::Night);
    tap(&ui, BACK.0, BACK.1);
    settle(&ui);
    assert_eq!(ui.get_page(), Page::Settings);
}

#[test]
fn a_mode_the_device_lost_leaves_with_the_page() {
    let (ui, model, _sink) = alarms_with_sink("night-page-dark");
    let tell = |mode| {
        let view = posted(Language::English);
        let night = NightView {
            mode,
            room_offered: false,
            ..view.night
        };
        refresh(
            &ui,
            &model,
            &UiUpdate::Settings(SettingsView { night, ..view }),
        );
    };
    tell(NightMode::Room);
    assert_eq!(ui.get_night_page().room, "When the room is dark");
    tell(NightMode::Never);
    assert_eq!(ui.get_night_page().room, "When the room is dark");
    ui.invoke_back();
    settle(&ui);
    ui.invoke_open(Page::Night);
    settle(&ui);
    assert_eq!(ui.get_night_page().room, "");
}
