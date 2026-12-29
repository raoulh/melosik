//! The way times and dates are written: its keys, its reach, and the room each text has.

use melosik_core::{DateFormat, LmsAction, TimeFormat};

use super::date_time::width;
use super::settings::settings_row;
use super::slide::rest;
use super::*;
use crate::scenes::settings::Setting;
use crate::text::tests::subset_width;
use crate::view::WallClock;
use crate::written::{clock_time, date};

const BACK: (f32, f32) = (60.0, 44.0);
const HOUR_DOWN: (f32, f32) = (202.0, 308.0);
const H24_X: f32 = 424.0;
const H12_X: f32 = 562.0;

/// Middle of a row of "Date and time" or of "Date format", at scale 1.
fn row(index: u8) -> f32 {
    148.0 + 96.0 * f32::from(index)
}

fn changes(sink: &Sink) -> Vec<SettingChange> {
    let change = |command| match command {
        UiCommand::Setting(change) => Some(change),
        _ => None,
    };
    sink.sent.take().into_iter().filter_map(change).collect()
}

fn touch(ui: &AppWindow, x: f32, y: f32) {
    tap(ui, x, y);
    rest(ui);
}

/// The settings task posts back what it saved.
fn saved(ui: &AppWindow, model: &RefCell<Model>, wall: &WallClock, change: &SettingChange) {
    let mut settings = model.borrow().settings().clone();
    match change {
        SettingChange::TimeFormat(format) => settings.time_format = *format,
        SettingChange::DateFormat(format) => settings.date_format = Some(*format),
        other => panic!("{other:?}"),
    }
    let update = UiUpdate::Settings(settings);
    model.borrow_mut().apply(&update, Duration::ZERO);
    present(ui, &model.borrow(), wall, Duration::ZERO);
    rest(ui);
}

#[test]
fn the_format_keys_ask_and_every_page_follows_at_once() {
    let (ui, model, sink) = alarms_with_sink("date-time-formats-only");
    let wall = scene_named("date-time-formats-only").wall;
    assert!(!ui.get_date_time().offered);
    changes(&sink);
    for (x, format, twelve, now, value) in [
        (H12_X, TimeFormat::H12, true, "6:42\u{a0}AM", "12 h"),
        (H24_X, TimeFormat::H24, false, "06:42", "24 h"),
    ] {
        touch(&ui, x, row(0));
        let change = SettingChange::TimeFormat(format);
        assert_eq!(changes(&sink), std::slice::from_ref(&change));
        saved(&ui, &model, &wall, &change);
        assert_eq!(ui.get_page(), Page::DateTime);
        assert_eq!(ui.get_date_time().twelve, twelve);
        assert_eq!(ui.get_settings().clock_sub, value);
        for time in [
            ui.get_clock().time,
            ui.get_night().time,
            ui.get_off_data().time,
            ui.get_device_time().time,
        ] {
            assert_eq!(time.to_string(), now);
        }
    }
}

/// The page open when the format changes is then the one that opens in that format.
#[test]
fn a_page_already_open_is_written_again_in_the_new_format() {
    let shot = |ui: &AppWindow| render_capture(ui, 720, 720).unwrap().pixels;
    for (name, twelve) in [
        ("clock-day", "clock-12h"),
        ("ringing", "ringing-12h"),
        ("menu", "menu-12h"),
        ("alarms-six", "alarms-12h"),
        ("night-page", "night-page-12h"),
        ("cities-europe", "cities-12h"),
    ] {
        // Drawn first: a capture is that of the last window made.
        let in_12 = shot(&alarms_with_sink(twelve).0);
        let (ui, model, _sink) = alarms_with_sink(name);
        let wall = scene_named(name).wall;
        let in_24 = shot(&ui);
        for (format, expected) in [(TimeFormat::H12, in_12), (TimeFormat::H24, in_24)] {
            assert!(shot(&ui) != expected, "{name} is already in {format:?}");
            saved(&ui, &model, &wall, &SettingChange::TimeFormat(format));
            assert!(shot(&ui) == expected, "{name} in {format:?}");
        }
    }
}

#[test]
fn a_date_is_chosen_on_its_page_which_stays() {
    let (ui, model, sink) = alarms_with_sink("date-time-formats-only");
    let wall = scene_named("date-time-formats-only").wall;
    touch(&ui, 200.0, row(1));
    ui.invoke_end_slide();
    rest(&ui);
    assert_eq!(ui.get_page(), Page::DateFormat);
    assert_eq!(
        ui.get_date_format().selected,
        0,
        "the order of the language"
    );
    changes(&sink);
    for (index, format) in (0u8..).zip(DateFormat::ALL).skip(1) {
        touch(&ui, 200.0, row(index));
        let change = SettingChange::DateFormat(format);
        assert_eq!(changes(&sink), std::slice::from_ref(&change));
        saved(&ui, &model, &wall, &change);
        assert_eq!(ui.get_page(), Page::DateFormat);
        assert_eq!(ui.get_date_format().selected, i32::from(index));
        let written = date(format, Lang::En, &wall);
        for shown in [
            ui.get_clock().date,
            ui.get_night().date,
            ui.get_off_data().date,
            ui.get_device_time().date,
        ] {
            assert_eq!(shown, written);
        }
    }
    touch(&ui, BACK.0, BACK.1);
    ui.invoke_end_slide();
    assert_eq!(ui.get_page(), Page::DateTime);
}

#[test]
fn without_a_clock_command_settings_leads_to_the_formats_and_reads_no_clock() {
    let (ui, _model, sink) = alarms_with_sink("settings-formats-only-end");
    let (x, y) = settings_row(&ui, Setting::Clock);
    touch(&ui, x, y);
    ui.invoke_end_slide();
    rest(&ui);
    assert_eq!(ui.get_page(), Page::DateTime);
    let sent = sink.sent.take();
    assert!(
        !sent.iter().any(|c| matches!(c, UiCommand::Clock(_))),
        "{sent:?}"
    );
}

#[test]
fn the_pages_that_set_the_clock_give_way_when_it_no_longer_can_be_and_the_formats_stay() {
    for (name, left) in [
        ("date-time", Page::DateTime),
        ("date-format", Page::DateFormat),
        ("time-zone", Page::Settings),
        ("cities-europe", Page::Settings),
        ("set-clock", Page::Settings),
    ] {
        let (ui, model, _sink) = alarms_with_sink(name);
        let gone = UiUpdate::Clock(None);
        super::slide::refresh(&ui, &model, &gone);
        ui.invoke_end_slide();
        rest(&ui);
        assert_eq!(ui.get_page(), left, "{name}");
    }
}

/// Up from an hour then down again, in 12 hours: noon and midnight are both 12.
#[test]
fn the_hours_of_an_editor_turn_across_noon_and_midnight_and_are_saved_in_24() {
    let (ui, _model, sink) = alarms_with_sink("alarm-edit-12h");
    let start: u8 = 6;
    let shown = |hour: u8| clock_time(TimeFormat::H12, hour % 24, 45).to_string();
    assert_eq!(shown_time(&ui), "6:45\u{a0}AM");
    for step in 1..=24 {
        tap(&ui, HOUR_UP.0, HOUR_UP.1);
        assert_eq!(shown_time(&ui), shown(start + step));
        match start + step {
            12 => assert_eq!(shown_time(&ui), "12:45\u{a0}PM"),
            13 => assert_eq!(shown_time(&ui), "1:45\u{a0}PM"),
            24 => assert_eq!(shown_time(&ui), "12:45\u{a0}AM"),
            _ => {}
        }
    }
    for step in 1..=17 {
        tap(&ui, HOUR_DOWN.0, HOUR_DOWN.1);
        assert_eq!(shown_time(&ui), shown(start + 24 - step));
    }
    assert_eq!(shown_time(&ui), "1:45\u{a0}PM");
    sink.sent.take();
    tap(&ui, OK.0, OK.1);
    let LmsAction::AlarmUpdate { spec, .. } = sent_alarm(&sink) else {
        panic!("not an update");
    };
    assert_eq!(spec.time, Duration::from_secs(13 * 3600 + 45 * 60));
}

#[test]
fn the_night_sheet_counts_in_12_hours_and_keeps_minutes_of_the_day() {
    let (ui, _model, sink) = alarms_with_sink("night-sheet-12h");
    changes(&sink);
    let time = || ui.get_night_page().sheet_time.to_string();
    assert_eq!(time(), "10:00\u{a0}PM");
    for shown in ["11:00\u{a0}PM", "12:00\u{a0}AM", "1:00\u{a0}AM"] {
        tap(&ui, 240.0, 350.0);
        assert_eq!(time(), shown);
    }
    for _ in 0..13 {
        tap(&ui, 240.0, 560.0);
    }
    assert_eq!(time(), "12:00\u{a0}PM");
    tap(&ui, 360.0, 668.0);
    assert_eq!(changes(&sink), [SettingChange::NightFrom(12 * 60)]);
}

/// The strip has no free place there: a failed change comes first, then the battery.
#[test]
fn a_low_battery_is_told_in_the_header_of_set_date_and_time() {
    let update = UiUpdate::Battery(Some(crate::scenes::battery::LOW));
    let (ui, model, _sink) = alarms_with_sink("set-clock");
    super::slide::refresh(&ui, &model, &update);
    rest(&ui);
    assert_eq!(ui.get_page(), Page::SetClock);
    let dark = |ui: &AppWindow| render_capture(ui, 720, 720).unwrap().pixels;
    let with = dark(&ui);
    super::slide::refresh(&ui, &model, &UiUpdate::Battery(None));
    rest(&ui);
    let without = dark(&ui);
    let changed: Vec<usize> = (0..with.len())
        .filter(|i| with[*i] != without[*i])
        .collect();
    assert!(!changed.is_empty());
    let header = 88 * 720;
    assert!(changed.iter().all(|i| *i < header), "clear of the keys");

    let (ui, model, _sink) = alarms_with_sink("set-clock-failed");
    // The two lines of the header, without the battery at their right.
    let lines = || -> Vec<_> {
        let shot = dark(&ui);
        let rows = shot.chunks(720).take(88);
        rows.flat_map(|row| row[120..600].to_vec()).collect()
    };
    let failed = lines();
    super::slide::refresh(&ui, &model, &update);
    rest(&ui);
    assert!(lines() == failed, "the failure stays");
}

/// Across the stem of the "4" of 06:42: a bolder weight, taken for want of the thin one, is 7 px.
#[test]
fn the_large_digits_of_a_clock_are_thin() {
    let (ui, _model, _sink) = alarms_with_sink("night-white");
    let shot = render_capture(&ui, 720, 720).unwrap();
    let lit = (440..500).filter(|x| shot.pixel(*x, 314).r > 100).count();
    assert_eq!(lit, 5);
}

/// At 1024×600 the digits are drawn from the embedded size below the one asked for. Measured on
/// the "2" of 6:42, whose foot is flat.
#[test]
fn the_suffix_stands_on_the_baseline_of_the_digits() {
    for (width, height, date, digit, suffix) in [
        (720, 720, 330, 410..499, 521..557),
        (1024, 600, 330, 411..479, 505..548),
        (1280, 720, 396, 511..593, 625..689),
        (1280, 800, 440, 489..571, 604..668),
    ] {
        let (ui, _model, _sink) = alarms_at((width, height), "clock-12h");
        let shot = render_capture(&ui, width, height).unwrap();
        let foot = |columns: std::ops::Range<u32>| {
            let lit = |y: &u32| columns.clone().any(|x| shot.pixel(x, *y).b > 160);
            (0..date).rev().find(lit).unwrap()
        };
        let (digit, suffix) = (foot(digit), foot(suffix));
        assert!(
            digit.abs_diff(suffix) <= 1,
            "{width}x{height}: {digit}, {suffix}"
        );
    }
}

#[test]
fn the_suffix_has_its_glyphs_where_it_is_drawn_from_a_subset() {
    for font in [&crate::fonts::SUFFIX, &crate::fonts::LABEL] {
        for size in font.glyphs.as_slice() {
            for suffix in ["AM", "PM"] {
                assert!(subset_width(font, size, suffix) > 0.0);
            }
        }
    }
    let font = &crate::fonts::SUFFIX;
    assert_eq!(font.family_name.as_slice(), b"Cantarell Suffix");
    let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
    assert_eq!(sizes, [26, 32, 48, 72]);
}

/// A minute takes two cells as wide as a "0", the space before the suffix a quarter of its size.
/// Every embedded size of the digits is checked, the suffix at the same scale.
#[test]
fn every_time_in_12_hours_fits_its_box_at_every_size() {
    let hours: Vec<String> = (0..24)
        .map(|h| clock_time(TimeFormat::H12, h, 58).hour.to_string())
        .collect();
    let gap = |size: f32| size / 4.0;
    let suffix = |size: f32, weight: f32| {
        gap(size) + width("PM", size, weight).max(width("AM", size, weight))
    };
    let minutes = ":00";
    // The digits, the size and weight of the suffix, and the box: the widths of the theme.
    for (font, base, tail, minutes, room) in [
        (
            &crate::fonts::OFF,
            240_i16,
            suffix(48.0, 200.0),
            minutes,
            720.0,
        ),
        (
            &crate::fonts::OFF_230,
            230,
            suffix(48.0, 200.0),
            minutes,
            720.0,
        ),
        (
            &crate::fonts::OFF_220,
            220,
            suffix(48.0, 200.0),
            minutes,
            720.0,
        ),
        (
            &crate::fonts::OFF_210,
            210,
            suffix(48.0, 200.0),
            minutes,
            720.0,
        ),
        (&crate::fonts::MENU, 96, suffix(28.0, 600.0), minutes, 304.0),
        (&crate::fonts::TIME, 56, suffix(28.0, 600.0), minutes, 200.0),
        (
            &crate::fonts::PREVIEW,
            56,
            suffix(28.0, 300.0),
            minutes,
            200.0,
        ),
        (&crate::fonts::DIGITS, 80, suffix(28.0, 600.0), "", 200.0),
        (&crate::fonts::KEY, 72, suffix(28.0, 600.0), "", 160.0),
    ] {
        for size in font.glyphs.as_slice() {
            let scale = f32::from(size.pixel_size) / f32::from(base);
            for hour in &hours {
                let w = subset_width(font, size, &format!("{hour}{minutes}")) + tail * scale;
                let room = room * scale;
                assert!(w <= room, "{hour} at {} px: {w} > {room}", size.pixel_size);
            }
        }
    }
    // The general font, which is scaled with its box.
    for hour in &hours {
        for (size, weight, tail, room) in [
            (200.0, 200.0, suffix(48.0, 200.0), 720.0),
            (200.0, 600.0, suffix(48.0, 600.0), 656.0),
            (80.0, 300.0, suffix(36.0, 300.0), 300.0),
        ] {
            let w = width(&format!("{hour}:00"), size, weight) + tail;
            assert!(w <= room, "{hour} at {size} px: {w} > {room}");
        }
    }
}

/// The keys of the night hours write the time whole.
#[test]
fn a_time_in_a_text_and_every_date_fit_their_box() {
    let fits = |text: &str, size: f32, weight: f32, room: f32| {
        let w = width(text, size, weight);
        assert!(w <= room, "{text:?}: {w} > {room}");
    };
    for hour in 0..24 {
        let time = clock_time(TimeFormat::H12, hour, 58).to_string();
        fits(&time, 28.0, 600.0, 130.0);
    }
    for lang in Lang::ALL {
        for (weekday, month) in (0..7).flat_map(|w| (1..=12).map(move |m| (w, m))) {
            let wall = WallClock {
                weekday,
                day: 30,
                month,
                hour: 12,
                minute: 58,
                ..scene_named("date-time").wall
            };
            for format in DateFormat::ALL {
                let date = date(format, lang, &wall);
                fits(&date, 28.0, 600.0, 580.0);
                fits(&date, 36.0, 300.0, 656.0);
                // The menu tile, its padding included.
                fits(&date, 28.0, 300.0, 336.0);
                let time = clock_time(TimeFormat::H12, 12, 58);
                fits(&format!("{date} · {time}"), 28.0, 300.0, 580.0);
            }
        }
    }
    for name in ["date-format", "date-format-fr"] {
        let scene = scene_named(name);
        let view = scene.model.date_time_view();
        fits(&view.time_format, 28.0, 600.0, 300.0);
        fits(&view.h24, 28.0, 600.0, 130.0);
        fits(&view.h12, 28.0, 600.0, 130.0);
        fits(&view.date_format, 28.0, 600.0, 580.0);
        fits(
            &scene.model.date_format_view(&scene.wall).title,
            36.0,
            600.0,
            480.0,
        );
    }
}
