//! The wide layout of the alarm editor: fingers on it, an alarm that rings over it, its texts.

use super::date_time::width;
use super::delete::finger;
use super::wide::{RING_KEYS, Screen, WIDE, rings, time_width};
use super::*;
use crate::browse_screen::{BrowseScreen, wire_picker};
use crate::text::Lang;
use melosik_core::LmsAction;

const BACK: (f32, f32) = (60.0, 44.0);
/// The left and the top of the right column's rows, their right end 24 from the screen's.
const COLUMN: f32 = 544.0;
const SOURCE: f32 = 296.0;
const VOLUME: f32 = 416.0;
const ROW_H: f32 = 104.0;
/// Middle of the pills.
const PILLS: f32 = 204.0;
/// The left and the top of each arrow, all 200 by 88, and the minutes a day it moves the time by.
const ARROWS: [(f32, f32, i32); 4] = [
    (48.0, 266.0, 60),
    (48.0, 442.0, -60),
    (312.0, 266.0, 1),
    (312.0, 442.0, -1),
];
const HOUR_UP: (f32, f32) = (148.0, 310.0);

fn ok(screen: &Screen) -> (f32, f32) {
    (screen.width() - 68.0, 44.0)
}

/// Across a pill, in a column of this width.
fn pill_size(column: f32) -> f32 {
    ((column - 6.0 * 2.0) / 7.0).min(88.0)
}

fn pill(screen: &Screen, day: u8) -> (f32, f32) {
    let column = screen.width() - COLUMN - 24.0;
    let size = pill_size(column);
    let pitch = (column - size) / 6.0;
    (COLUMN + size / 2.0 + f32::from(day) * pitch, PILLS)
}

fn at(screen: &Screen, (x, y): (f32, f32)) -> (f32, f32) {
    (x * screen.unit(), y * screen.unit())
}

/// Of the day, in minutes.
fn minutes(screen: &Screen) -> i32 {
    let time = screen.ui.get_editor().time;
    time.hour.parse::<i32>().unwrap() * 60 + time.minute
}

/// All that a finger can change in the editor or open over it.
fn state(screen: &Screen) -> (bool, i32, Vec<bool>, bool, bool, usize) {
    let ui = &screen.ui;
    let volume = ui.get_alarm_volume().for_alarm;
    let sent = screen.sink.sent.borrow().len();
    let open = ui.get_editor().open;
    let picking = ui.get_picking();
    (open, minutes(screen), days_on(ui), volume, picking, sent)
}

/// Shows what the model of the scene holds, as the loop of the app does after a message.
fn told(screen: &Screen, name: &str, update: &UiUpdate) {
    let scene = scene_named(name);
    screen.model.borrow_mut().apply(update, scene.at);
    present(&screen.ui, &screen.model.borrow(), &scene.wall, scene.at);
    screen.rest();
}

#[test]
fn each_arrow_of_the_wide_editor_steps_its_field_up_to_its_corners() {
    for size in WIDE {
        for (left, top, by) in ARROWS {
            for x in [left + 4.0, left + 196.0] {
                for y in [top + 4.0, top + 84.0] {
                    let screen = Screen::named("alarm-edit", size);
                    let (_, start, days, ..) = state(&screen);
                    screen.tap((x, y));
                    let moved = (true, start + by, days, false, false, 0);
                    assert_eq!(state(&screen), moved, "{size:?} {x},{y}");
                }
            }
        }
    }
}

#[test]
fn each_day_of_the_wide_editor_turns_alone() {
    for size in WIDE {
        let screen = Screen::named("alarm-edit", size);
        for day in 0..7 {
            let (_, time, mut days, ..) = state(&screen);
            let (x, y) = pill(&screen, day);
            let edge = pill_size(screen.width() - COLUMN - 24.0) / 2.0;
            let gap = pill(&screen, 1).0 - pill(&screen, 0).0 - 2.0 * edge;
            for reach in [0.0, 2.0 - edge, edge - 2.0] {
                screen.tap((x + reach, y));
                days[usize::from(day)] ^= true;
                let turned = (true, time, days.clone(), false, false, 0);
                assert_eq!(state(&screen), turned, "{size:?} {day} {reach}");
            }
            screen.tap((x + edge + gap / 2.0, y));
            let turned = (true, time, days, false, false, 0);
            assert_eq!(state(&screen), turned, "{size:?} after {day}");
        }
    }
}

#[test]
fn both_rows_of_the_wide_editor_open_from_one_end_to_the_other() {
    for size in WIDE {
        for (top, volume) in [(SOURCE, false), (VOLUME, true)] {
            for right in [false, true] {
                let screen = Screen::named("alarm-edit", size);
                let picker = BrowseScreen::picker(Lang::En, screen.sink.clone(), None);
                wire_picker(&screen.ui, picker, screen.model.clone(), || Duration::ZERO);
                let x = if right {
                    screen.width() - 28.0
                } else {
                    COLUMN + 4.0
                };
                for y in [top + 4.0, top + ROW_H - 4.0] {
                    screen.tap((x, y));
                    let (open, _, _, volumes, picking, _) = state(&screen);
                    let what = format!("{size:?} {x},{y}");
                    assert_eq!((open, volumes, picking), (true, volume, !volume), "{what}");
                    screen.tap(BACK);
                    let (open, _, _, volumes, picking, _) = state(&screen);
                    assert_eq!((open, volumes, picking), (true, false, false), "{what}");
                }
            }
        }
    }
}

#[test]
fn ok_of_the_wide_editor_sends_what_it_shows_and_back_nothing() {
    for size in WIDE {
        let screen = Screen::named("alarm-edit", size);
        screen.tap(HOUR_UP);
        let time = minutes(&screen);
        screen.tap(ok(&screen));
        let LmsAction::AlarmUpdate { spec, .. } = sent_alarm(&screen.sink) else {
            panic!("not an update");
        };
        let shown = Duration::from_secs(60 * u64::try_from(time).unwrap());
        assert_eq!(spec.time, shown, "{size:?}");

        let screen = Screen::named("alarm-edit", size);
        screen.tap(HOUR_UP);
        screen.tap(BACK);
        assert!(!screen.ui.get_editor().open, "{size:?}");
        assert!(screen.sink.sent.borrow().is_empty(), "{size:?}");
    }
}

#[test]
fn a_held_arrow_of_the_wide_editor_repeats_until_the_finger_lifts() {
    for size in WIDE {
        for (left, top, by) in ARROWS {
            let screen = Screen::named("alarm-edit", size);
            let key = at(&screen, (left + 100.0, top + 44.0));
            let start = minutes(&screen);
            press(&screen.ui, key);
            held_for(350);
            assert_eq!(minutes(&screen), start + by, "{size:?}");
            // The first repeat at 400 ms, then one each 150 ms.
            held_for(350);
            assert_eq!(minutes(&screen), start + 4 * by, "{size:?}");
            release(&screen.ui, key);
            held_for(1000);
            assert_eq!(minutes(&screen), start + 4 * by, "{size:?}");
        }
    }
}

#[test]
fn nothing_answers_between_the_keys_of_the_wide_editor() {
    for size in WIDE {
        let screen = Screen::named("alarm-edit", size);
        let before = state(&screen);
        let shown = screen.rest();
        let end = screen.width() - 24.0;
        let points = [
            (24.0, 310.0),
            (148.0, 398.0),
            (280.0, 310.0),
            (280.0, 398.0),
            (412.0, 398.0),
            (412.0, 262.0),
            (412.0, 534.0),
            (528.0, 348.0),
            (528.0, 468.0),
            (700.0, 130.0),
            (800.0, 272.0),
            (800.0, 408.0),
            (800.0, 560.0),
            (300.0, 640.0),
            (end + 12.0, 348.0),
            (end + 12.0, 468.0),
            (end + 12.0, PILLS),
        ];
        for point in points {
            screen.tap(point);
            assert_eq!(state(&screen), before, "{size:?} {point:?}");
        }
        assert!(screen.rest() == shown, "{size:?}");
    }
}

#[test]
fn the_wide_editor_that_waits_for_its_answer_takes_no_change() {
    for size in WIDE {
        let screen = Screen::named("alarm-edit-saving", size);
        let before = state(&screen);
        let arrows = ARROWS.map(|(left, top, _)| (left + 100.0, top + 44.0));
        let rows = [SOURCE, VOLUME].map(|top| (800.0, top + 52.0));
        let days = [pill(&screen, 0), pill(&screen, 6)];
        for point in arrows.into_iter().chain(rows).chain(days) {
            screen.tap(point);
            assert_eq!(state(&screen), before, "{size:?} {point:?}");
        }
    }
}

/// In the square the banner takes the place of the volume.
#[test]
fn the_banner_of_the_wide_editor_leaves_both_rows() {
    for name in ["alarm-edit-error", "alarm-edit-network-down"] {
        for size in WIDE {
            let screen = Screen::named(name, size);
            assert!(screen.ui.get_editor().banner, "{name}");
            let before = state(&screen);
            for x in [COLUMN + 4.0, screen.width() - 28.0] {
                screen.tap((x, 571.0));
                assert_eq!(state(&screen), before, "{name} {size:?} {x}");
            }
            screen.tap((800.0, VOLUME + ROW_H - 4.0));
            assert!(screen.ui.get_alarm_volume().for_alarm, "{name} {size:?}");
        }
    }
}

#[test]
fn the_volume_of_an_alarm_hides_the_wide_editor_and_takes_its_touches() {
    for size in WIDE {
        let screen = Screen::named("alarm-edit", size);
        screen.tap((800.0, VOLUME + 52.0));
        let before = state(&screen);
        let shown = screen.rest();
        // Keys of the editor, where the volume has nothing.
        for point in [HOUR_UP, pill(&screen, 0), pill(&screen, 6), ok(&screen)] {
            screen.tap(point);
            assert_eq!(state(&screen), before, "{size:?} {point:?}");
        }
        assert!(screen.rest() == shown, "{size:?}");
        let mut editor = screen.ui.get_editor();
        editor.days = ModelRc::default();
        editor.source = "Under the volume".into();
        screen.ui.set_editor(editor);
        assert!(screen.rest() == shown, "{size:?}: the editor shows");
    }
}

/// An alarm rings while another is being set: over the editor, its sources, or its volume.
#[test]
fn an_alarm_that_rings_over_the_wide_editor_takes_the_touches_and_gives_it_back() {
    for size in WIDE {
        for (name, volume) in [
            ("alarm-edit", false),
            ("alarm-edit", true),
            ("pick-source", false),
        ] {
            let screen = Screen::named(name, size);
            if name == "alarm-edit" {
                screen.tap(HOUR_UP);
            }
            if volume {
                screen.tap((800.0, VOLUME + 52.0));
            }
            let what = format!("{name} {size:?} {volume}");
            assert_eq!(screen.ui.get_picking(), name == "pick-source", "{what}");
            let shown = screen.rest();
            // The page of the volume takes the knob, the alarm gives it back.
            screen.sink.sent.take();
            let before = state(&screen);
            told(&screen, name, &rings());
            screen.sink.sent.take();
            assert!(screen.ui.get_ringing(), "{what}");
            let ring = screen.rest();
            assert!(ring != shown, "{what}");

            let keys = ARROWS.map(|(left, top, _)| (left + 100.0, top + 44.0));
            let head = [BACK, ok(&screen), pill(&screen, 0), pill(&screen, 6)];
            // Snooze covers the up arrows and Stop the down ones.
            for point in head.into_iter().chain([(148.0, 472.0), (800.0, 472.0)]) {
                screen.tap(point);
                assert_eq!(screen.sink.sent.take(), [], "{what} {point:?}");
                assert_eq!(state(&screen), before, "{what} {point:?}");
            }
            for point in keys {
                screen.tap(point);
                let snooze = point.1 < RING_KEYS[1].0;
                let command = RING_KEYS[usize::from(!snooze)].2.clone();
                assert_eq!(screen.sink.sent.take(), [command], "{what} {point:?}");
                assert_eq!(state(&screen), before, "{what} {point:?}");
            }
            assert!(screen.rest() == ring, "{what}");

            told(&screen, name, &UiUpdate::AlarmRinging(None));
            screen.sink.sent.take();
            assert!(!screen.ui.get_ringing(), "{what}");
            assert_eq!(state(&screen), before, "{what}");
            assert!(screen.rest() == shown, "{what}");
        }
    }
}

/// The ringing screen hides what the key changes: it must not go on by itself under it.
#[test]
fn a_key_held_when_an_alarm_rings_stops_there() {
    let values = |ui: &AppWindow| {
        let volume = ui.get_alarm_volume().value.to_string();
        let night = ui.get_night_page().sheet_time.to_string();
        [shown_time(ui), volume, night]
    };
    let mut went_on = vec![];
    for size in WIDE.into_iter().map(Some).chain([None]) {
        for name in ["alarm-edit", "alarm-volume-own", "night-sheet"] {
            let (ui, model) = if let Some(size) = size {
                let screen = Screen::named(name, size);
                (screen.ui, screen.model)
            } else {
                let (ui, model, _) = alarms_with_sink(name);
                (ui, model)
            };
            let (w, h) = size.unwrap_or((720, 720));
            let unit = h as f32 / 720.0;
            let middle = w as f32 / unit / 2.0;
            let (x, y) = match name {
                "alarm-edit" if size.is_none() => super::HOUR_UP,
                "alarm-edit" => HOUR_UP,
                "alarm-volume-own" if size.is_none() => (504.0, 386.0),
                "alarm-volume-own" => (2.0 * middle - 216.0, 386.0),
                _ => (middle - 120.0, 350.0),
            };
            let key = (x * unit, y * unit);
            let before = values(&ui);
            press(&ui, key);
            let start = values(&ui);
            assert_ne!(start, before, "{name} {size:?}: not a key");
            let scene = scene_named(name);
            model.borrow_mut().apply(&rings(), scene.at);
            present(&ui, &model.borrow(), &scene.wall, scene.at);
            render_capture(&ui, w, h).unwrap();
            assert!(ui.get_ringing(), "{name} {size:?}");
            held_for(2000);
            let under = values(&ui);
            release(&ui, key);
            held_for(1000);
            if [&under, &values(&ui)] != [&start; 2] {
                went_on.push(format!("{name} {size:?}: {start:?}, then {under:?}"));
            }
        }
    }
    assert!(went_on.is_empty(), "{went_on:#?}");
}

/// The finger still down lifts over the snooze key, which it did not press.
#[test]
fn an_alarm_that_rings_under_a_held_arrow_takes_all_the_next_touches() {
    for size in WIDE {
        let screen = Screen::named("alarm-edit", size);
        let key = at(&screen, HOUR_UP);
        press(&screen.ui, key);
        held_for(700);
        told(&screen, "alarm-edit", &rings());
        screen.sink.sent.take();
        let before = state(&screen);
        held_for(2000);
        release(&screen.ui, key);
        held_for(1000);
        assert_eq!(state(&screen), before, "{size:?}: held");
        let ring = screen.rest();
        for (left, top, _) in ARROWS {
            screen.tap((left + 100.0, top + 44.0));
            let stop = top > 400.0;
            let command = RING_KEYS[usize::from(stop)].2.clone();
            assert_eq!(screen.sink.sent.take(), [command], "{size:?} {left},{top}");
            assert_eq!(state(&screen), before, "{size:?} {left},{top}");
        }
        for point in [BACK, ok(&screen), pill(&screen, 3), (800.0, 472.0)] {
            screen.tap(point);
            assert_eq!(state(&screen), before, "{size:?} {point:?}");
        }
        assert!(screen.rest() == ring, "{size:?}");

        told(&screen, "alarm-edit", &UiUpdate::AlarmRinging(None));
        held_for(1000);
        assert_eq!(minutes(&screen), before.1, "{size:?}: over");
        screen.tap(HOUR_UP);
        assert_eq!(minutes(&screen), before.1 + 60, "{size:?}: over");
    }
}

#[test]
fn an_arrow_held_while_the_window_changes_shape_stops_with_the_finger() {
    let (wide, square) = ((1280, 800), (1024, 768));
    let screen = Screen::named("alarm-edit", wide);
    let turn = |(width_px, height_px)| {
        let info = ScreenInfo {
            width_px,
            height_px,
            diagonal_mm: None,
        };
        let layout = set_screen(&screen.ui, info, None).0;
        let by = Duration::from_millis(50);
        render::render_after(&screen.ui, width_px, height_px, by).unwrap();
        layout
    };
    let start = minutes(&screen);
    let key = at(&screen, HOUR_UP);
    press(&screen.ui, key);
    held_for(700);
    assert!(minutes(&screen) > start, "not held");
    assert_eq!(turn(square), Layout::CenteredSquare);
    held_for(700);
    assert_eq!(turn(wide), Layout::Wide);
    held_for(700);
    let before = state(&screen);
    release(&screen.ui, key);
    held_for(3000);
    assert_eq!(state(&screen), before);
    screen.tap(HOUR_UP);
    assert_eq!(minutes(&screen), (before.1 + 60) % 1440);
}

#[test]
fn the_wide_editor_gives_the_list_back_at_the_same_row() {
    for size in WIDE {
        let screen = Screen::named("alarms-six", size);
        let top = screen.rest();
        let path = [500.0, 350.0, 350.0].map(|y| at(&screen, (300.0, y)));
        // Held at its end, or the list would run on.
        finger(&screen.ui, 100, &path);
        render::advance_clock(Duration::from_secs(2));
        let list = screen.rest();
        assert!(list != top, "{size:?}: not scrolled");
        let opened = || {
            screen.tap((300.0, 355.0));
            assert!(screen.ui.get_editor().open, "{size:?}");
            state(&screen)
        };
        let first = opened();
        screen.tap(HOUR_UP);
        screen.tap(BACK);
        assert!(screen.rest() == list, "{size:?}");
        assert_eq!(opened(), first, "{size:?}");
        screen.tap(ok(&screen));
        assert_eq!(screen.sink.sent.borrow().len(), 1, "{size:?}");
        screen.model.borrow_mut().editor_close();
        let scene = scene_named("alarms-six");
        present(&screen.ui, &screen.model.borrow(), &scene.wall, scene.at);
        assert!(screen.rest() == list, "{size:?}");
    }
}

/// Guards the length of the strings, in both languages, not the drawing: the widths of the boxes
/// are written here. The name of a source is cut where it ends.
#[test]
fn no_string_of_the_wide_editor_is_too_long_for_its_place() {
    let (mut editors, mut banners, mut halves) = (0, 0, 0);
    for size in WIDE {
        let canvas = 720.0 * size.0 as f32 / size.1 as f32;
        let column = canvas - COLUMN - 24.0;
        let fits = |what: &str, text: &str, size: f32, weight, room: f32| {
            let found = width(text, size, weight);
            assert!(found <= room, "{canvas} {what} {text:?}: {found} > {room}");
        };
        for scene in scenes::all() {
            let ui = offscreen_window().unwrap();
            show_scene(&ui, &scene, size.0, size.1).unwrap();
            let editor = ui.get_editor();
            if !editor.open {
                continue;
            }
            editors += 1;
            // Centered between "back" and "OK".
            fits("title", &editor.title, 36.0, 600.0, canvas - 2.0 * 160.0);
            fits("ok", &editor.ok, 36.0, 600.0, 144.0);
            fits("days", &editor.days_label, 28.0, 400.0, column);
            for day in editor.days.iter() {
                fits("day", &day.name, 28.0, 600.0, pill_size(column));
            }
            let label = column - 92.0 - 72.0;
            fits("source", &editor.source, 28.0, 600.0, label);
            fits("volume", &editor.volume, 28.0, 600.0, label);
            fits("volume", &editor.volume_sub, 28.0, 300.0, label);
            if !editor.time.suffix.is_empty() {
                halves += 1;
            }
            let hour = time_width(&editor.time, 80.0, 28.0, 600.0) - width(":00", 80.0, 600.0);
            assert!(hour <= 200.0, "{canvas} {:?}: {hour}", editor.time);
            if editor.banner {
                banners += 1;
                let text = column - 96.0 - 16.0;
                fits("banner", &editor.banner_title, 28.0, 600.0, text);
                fits("banner", &editor.banner_sub, 28.0, 300.0, text);
            }
        }
    }
    assert!(
        editors > 30 && banners > 10 && halves > 5,
        "{editors} {banners} {halves}"
    );
}
