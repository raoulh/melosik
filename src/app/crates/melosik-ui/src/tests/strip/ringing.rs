//! The ringing alarm, the Stop block of a snooze, the off view and its passage to the Clock on
//! a strip.

use super::super::power::{Stage, WAYS, apart, ends_as_opened, other};
use super::super::slide::slide_time;
use super::super::snooze::night_key;
use super::super::wide::{PAGES, ring_over, rings, time_width};
use super::lists::middle;
use super::*;
use crate::scale::STRIP_HEIGHT;
use crate::scenes::battery::{LOW, SILENT, on_battery};
use crate::scenes::date_time::by_hand;
use crate::text::Lang;
use melosik_core::{AmbientView, BatteryView, NowPlaying, SnoozeEnd};
use slint::Rgb8Pixel;

/// The left edge of the blocks from the right one of the canvas, their width, their height.
const BLOCK: [f32; 3] = [801.0, 753.0, 240.0];
const SNOOZE_TOP: f32 = 48.0;
const STOP_TOP: f32 = 306.0;
/// The right edge of the time beside the blocks, from the right one of the canvas.
const ZONE: f32 = 841.0;

fn block(size: (u32, u32), top: f32) -> [f32; 4] {
    let [right, wide, high] = BLOCK;
    [canvas(size) - right, top, wide, high]
}

/// The pixels of a box given in units.
fn part(shot: &[Rgb8Pixel], size: (u32, u32), [x, y, w, h]: [f32; 4]) -> Vec<Rgb8Pixel> {
    let px = |units: f32| (units * size.1 as f32 / STRIP_HEIGHT).round() as usize;
    (px(y)..px(y + h))
        .flat_map(|row| {
            let start = row * size.0 as usize;
            shot[start + px(x)..start + px(x + w)].to_vec()
        })
        .collect()
}

/// What stands out of the ground in a box: left, top, right and bottom, in pixels of the window.
fn ink(shot: &[Rgb8Pixel], size: (u32, u32), place: [f32; 4]) -> Option<[usize; 4]> {
    let px = |units: f32| (units * size.1 as f32 / STRIP_HEIGHT).round() as usize;
    let [x, y, w, h] = place;
    let ground = luma(shot[px(y) * size.0 as usize + px(x)]);
    let mut found: Option<[usize; 4]> = None;
    for row in px(y)..px(y + h) {
        for column in px(x)..px(x + w) {
            if luma(shot[row * size.0 as usize + column]).abs_diff(ground) > 60 {
                let [l, t, r, b] = found.unwrap_or([column, row, column, row]);
                found = Some([l.min(column), t.min(row), r.max(column), b.max(row)]);
            }
        }
    }
    found
}

#[test]
fn snooze_and_stop_answer_over_their_whole_block_beside_the_time() {
    for size in STRIP_SIZES {
        for name in [
            "strip-ringing",
            "strip-night-amber-ringing",
            "strip-ringing-over-menu",
            "strip-off-night-red-ringing",
        ] {
            let screen = Screen::named(name, size);
            let before = screen.found();
            let shown = screen.rest();
            let sent = || std::mem::take(&mut *screen.sink.sent.borrow_mut());
            for (top, command) in [
                (SNOOZE_TOP, UiCommand::Snooze),
                (STOP_TOP, UiCommand::StopAlarm),
            ] {
                let place = block(size, top);
                for at in corners(place) {
                    screen.tap(at);
                    let what = format!("{name} {size:?} {at:?}");
                    assert_eq!(sent(), std::slice::from_ref(&command), "{what}");
                }
                for at in around(place) {
                    screen.tap(at);
                    assert_eq!(sent(), [], "{name} {size:?} {at:?}: beside");
                }
            }
            // The menu key, the name, the time and the date of the Clock beneath.
            for at in [MENU, (300.0, 44.0), (411.0, 250.0), (411.0, 440.0)] {
                screen.tap(at);
                assert_eq!(sent(), [], "{name} {size:?} {at:?}");
            }
            assert!(screen.rest() == shown, "{name} {size:?}");
            assert_eq!(screen.found(), before, "{name} {size:?}");
            assert!(screen.ui.get_ringing(), "{name} {size:?}");
        }
    }
}

#[test]
fn the_time_of_the_ringing_alarm_is_centred_beside_the_blocks() {
    for size in STRIP_SIZES {
        for name in ["strip-ringing", "strip-night-red-ringing-fr"] {
            let shot = Screen::named(name, size).rest();
            let zone = canvas(size) - ZONE;
            for (what, top, high) in [
                ("source", 50.0, 56.0),
                ("time", 130.0, 240.0),
                ("date", 414.0, 52.0),
            ] {
                let found = ink(&shot, size, [0.0, top, zone, high]);
                let [left, _, right, _] = found.unwrap_or_else(|| panic!("{name}: no {what}"));
                let middle = (left + right) as f32 / 2.0 * STRIP_HEIGHT / size.1 as f32;
                let off = (middle - zone / 2.0).abs();
                assert!(off < 12.0, "{name} {size:?} {what}: {middle}");
            }
            let gap = ink(
                &shot,
                size,
                [zone, 0.0, ZONE - BLOCK[0] - 2.0, STRIP_HEIGHT],
            );
            assert_eq!(gap, None, "{name} {size:?}");
        }
    }
}

/// The icon and the label of a Stop block, without the detail that only some have.
fn face(size: (u32, u32), top: f32) -> [f32; 4] {
    let [x, y, w, _] = block(size, top);
    [x + 24.0, y + 88.0, w - 48.0, 62.0]
}

#[test]
fn stop_is_one_block_ringing_and_during_a_snooze() {
    for size in STRIP_SIZES {
        for (ringing, day, low, night) in [
            (
                "strip-ringing",
                "strip-clock-snooze",
                None,
                "strip-night-snooze",
            ),
            (
                "strip-ringing-fr",
                "strip-clock-snooze-fr",
                Some("strip-battery-clock-low-snooze-fr"),
                "strip-night-snooze-fr",
            ),
        ] {
            let at = |name: &str| Screen::named(name, size).rest();
            let place = face(size, STOP_TOP);
            let shot = at(ringing);
            let expected = part(&shot, size, place);
            let snoozed = part(&at(day), size, place);
            assert!(snoozed == expected, "{day} {size:?}");
            if let Some(low) = low {
                // Above the banner the block may start between two pixels.
                let lower = ink(&at(low), size, face(size, 250.0)).unwrap();
                let [left, top, right, bottom] = ink(&shot, size, place).unwrap();
                assert_eq!([lower[0], lower[2]], [left, right], "{low} {size:?}");
                let high = lower[3] - lower[1];
                assert!(high.abs_diff(bottom - top) <= 1, "{low} {size:?}");
            }
            // The night draws it in its colour, on black: the same letters at the same place.
            let asked = ink(&night_key(night, size), size, place).unwrap();
            let there = ink(&shot, size, place).unwrap();
            let near = asked.iter().zip(there).all(|(a, b)| a.abs_diff(b) <= 1);
            assert!(near, "{night} {size:?}: {asked:?} and {there:?}");
        }
    }
}

fn plain_clock() -> scenes::Scene {
    let mut scene = scene_named("clock-day");
    scene.strip = true;
    let local = UiUpdate::Clock(Some(by_hand()));
    scene.model.apply(&local, scene.at);
    scene
}

#[test]
fn an_alarm_takes_the_whole_strip_at_once_whatever_is_open() {
    let size = (1280, 400);
    let expected = ring_over(&Screen::on(plain_clock(), size), &mut plain_clock());
    for (what, place) in [
        ("Snooze", block(size, SNOOZE_TOP)),
        ("Stop", block(size, STOP_TOP)),
    ] {
        for (x, y) in corners([place[0] + 8.0, place[1] + 8.0, place[2] - 16.0, 224.0]) {
            let px = |units: f32| (units * 400.0 / STRIP_HEIGHT) as usize;
            assert!(luma(expected[px(y) * 1280 + px(x)]) > 300, "{what} {x},{y}");
        }
    }
    for page in PAGES {
        for menu in [false, true] {
            let screen = Screen::on(plain_clock(), size);
            screen.ui.invoke_open(page);
            screen.ui.invoke_end_slide();
            screen.ui.set_menu_open(menu);
            screen.rest();
            let shot = ring_over(&screen, &mut plain_clock());
            assert!(shot == expected, "{page:?}, menu {menu}");
        }
        if page != Page::Clock {
            let screen = Screen::on(plain_clock(), size);
            screen.ui.invoke_open(page);
            screen.later(slide_time(&screen.ui) / 5);
            assert!(screen.ui.get_sliding(), "{page:?}");
            let shot = ring_over(&screen, &mut plain_clock());
            assert!(!screen.ui.get_sliding(), "{page:?}");
            assert!(shot == expected, "{page:?}: during its slide");
        }
    }
    for name in [
        "strip-sheet-album",
        "strip-sheet-queue",
        "strip-question-clear",
        "strip-question-delete",
        "strip-keyboard-name",
        "strip-keyboard-password-shift",
        "strip-search-keyboard",
        "strip-editor",
        "strip-night-sheet",
        "strip-set-clock",
        "strip-network-forget",
    ] {
        let screen = Screen::named(name, size);
        if name == "strip-editor" {
            screen.tap((canvas(size) - 336.0, KEY / 2.0));
            assert!(screen.ui.get_confirm().open);
        }
        let shot = ring_over(&screen, &mut plain_clock());
        assert!(shot == expected, "{name}");
        screen.sink.sent.borrow_mut().clear();
        screen.tap(middle(block(size, STOP_TOP)));
        let sent = screen.sink.sent.take();
        assert_eq!(sent, [UiCommand::StopAlarm], "{name}");
    }
}

#[test]
fn a_ringing_alarm_ends_the_passage_of_the_strip() {
    let size = (1280, 400);
    for (view, len) in WAYS {
        for at in [0, len / 2] {
            let mut stage = Stage::sized(other(view), &[], None, size);
            stage.turn(view);
            stage.later(at);
            assert!(stage.ui.get_powering(), "{view:?} at {at}");
            stage.tell(&[rings()]);
            assert!(!stage.ui.get_powering(), "{view:?} at {at}");
            let shown = stage.pixels();
            assert!(shown == stage.rest(), "{view:?} at {at}");
            let place = block(size, STOP_TOP);
            let unit = size.1 as f32 / STRIP_HEIGHT;
            stage.touch(((place[0] + 9.0) * unit, (place[1] + 9.0) * unit));
            assert_eq!(
                *stage.sink.sent.borrow(),
                [UiCommand::StopAlarm],
                "{view:?}"
            );
        }
    }
}

#[test]
fn a_touch_during_the_passage_of_the_strip_only_skips_to_its_end() {
    for size in STRIP_SIZES {
        let wide = canvas(size);
        let unit = size.1 as f32 / STRIP_HEIGHT;
        for (view, len) in WAYS {
            for (at, (x, y)) in [
                (0, MENU),
                (100, (wide - 600.0, 300.0)),
                (len / 2, (wide - 100.0, 400.0)),
                (len - 1, (wide - 400.0, 360.0)),
            ] {
                let what = format!("{view:?} {size:?} at {at}");
                let mut stage = Stage::sized(other(view), &[], None, size);
                stage.turn(view);
                stage.later(at);
                assert!(stage.ui.get_powering(), "{what}");
                stage.touch((x * unit, y * unit));
                assert!(!stage.ui.get_powering(), "{what}");
                assert_eq!(*stage.sink.sent.borrow(), [], "{what}");
                let uses = usize::from(view == AmbientView::DayClock);
                assert!(stage.sink.touches.get() <= uses, "{what}");
                assert!(!stage.ui.get_menu_open(), "{what}");
                assert_eq!(stage.ui.get_page(), Page::Clock, "{what}");
                let shown = stage.pixels();
                stage.later(1000);
                assert!(shown == stage.pixels(), "{what}");
                assert!(shown == stage.rest(), "{what}");
            }
        }
    }
}

fn battery(view: BatteryView) -> UiUpdate {
    UiUpdate::Battery(Some(view))
}

#[test]
fn the_passage_starts_and_ends_on_the_views_of_the_strip() {
    for size in STRIP_SIZES {
        let open = |view| Stage::sized(view, &[], None, size);
        ends_as_opened(&format!("{size:?}"), size, open);
    }
}

#[test]
fn the_passage_of_the_strip_ends_on_the_views_whatever_they_show() {
    let nothing = NowPlaying {
        power: Some(true),
        ..NowPlaying::default()
    };
    let size = (1280, 400);
    for (name, more) in [
        ("on battery", vec![battery(on_battery(60))]),
        ("silent", vec![battery(SILENT)]),
        ("low", vec![battery(LOW)]),
        ("no network", vec![UiUpdate::Network(false)]),
        (
            "nothing",
            vec![UiUpdate::NextAlarm(None), UiUpdate::NowPlaying(nothing)],
        ),
    ] {
        ends_as_opened(name, size, |view| Stage::sized(view, &more, None, size));
    }
}

/// The line, the pill and the banners of the battery all lie under the date.
#[test]
fn the_date_passes_over_no_word_of_the_battery_on_a_strip() {
    let size = (1280, 400);
    let ground = Stage::sized(AmbientView::OffDay, &[], None, size).pixels()[0];
    for (name, view) in [
        ("on battery", on_battery(60)),
        ("silent", SILENT),
        ("low", LOW),
    ] {
        let mut with = Stage::sized(AmbientView::DayClock, &[battery(view)], None, size);
        let mut without = Stage::sized(AmbientView::DayClock, &[], None, size);
        for stage in [&mut with, &mut without] {
            stage.turn(AmbientView::OffDay);
        }
        assert!(with.pixels() != without.pixels(), "{name}: first frame");
        for (step, at) in [(1, 1), (15, 16), (34, 50), (50, 100), (49, 149), (51, 200)] {
            // One clock for both.
            with.later(step);
            without.later(0);
            let (a, b) = (with.pixels(), without.pixels());
            // Later the off view brings its own words, where nothing else is. The next alarm, at
            // the bottom, stands higher with the banner.
            let bottom = (520.0 * size.1 as f32 / STRIP_HEIGHT) as usize * size.0 as usize;
            let clear = |i: usize| a[i] == b[i] || at > 149 && (b[i] == ground || i >= bottom);
            assert!((0..a.len()).all(clear), "{name}, {at} ms");
        }
    }
}

/// The time without the cards goes to the middle of what the Stop block leaves.
#[test]
fn the_time_of_a_snooze_goes_where_the_strip_clock_has_it() {
    let size = (1280, 400);
    let snoozed = UiUpdate::Snoozed(Some(SnoozeEnd {
        hour: 6,
        minute: 50,
    }));
    let mut stage = Stage::sized(AmbientView::OffDay, &[snoozed], None, size);
    let before = stage.rest();
    stage.later(0);
    stage.turn(AmbientView::DayClock);
    assert_eq!(apart(&stage.pixels(), &before, 0, size.0), "", "start");
    stage.later(WAYS[0].1 - 1);
    assert!(stage.ui.get_power_moves());
    let zone = [0.0, 100.0, canvas(size) - BLOCK[0], 325.0];
    let last = part(&stage.pixels(), size, zone);
    stage.later(1);
    assert!(!stage.ui.get_power_moves());
    stage.later(1000);
    assert_eq!(apart(&last, &part(&stage.rest(), size, zone), 4, 1), "");
}

#[test]
fn the_off_view_of_a_strip_is_centred_on_its_whole_width() {
    for size in STRIP_SIZES {
        for name in [
            "strip-off-day",
            "strip-off-day-long-date-fr",
            "strip-battery-off",
            "strip-battery-off-low-no-alarm",
            "strip-off-night-red-fr",
        ] {
            let shot = Screen::named(name, size).rest();
            let wide = canvas(size);
            for (what, top, high) in [("time", 60.0, 260.0), ("date", 340.0, 48.0)] {
                let found = ink(&shot, size, [2.0, top, wide - 4.0, high]);
                let [left, _, right, _] = found.unwrap_or_else(|| panic!("{name}: no {what}"));
                let off = (left + right).abs_diff(size.0 as usize);
                assert!(off < 14, "{name} {size:?} {what}: {left} to {right}");
            }
        }
    }
}

#[test]
fn no_text_of_the_strip_alarm_nor_of_the_off_view_is_wider_than_its_box() {
    let (mut rung, mut off) = (0, 0);
    let today = scene_named("strip-clock").wall;
    for size in STRIP_SIZES {
        let wide = canvas(size);
        let zone = wide - ZONE;
        let fits = |text: &str, height, weight, room: f32| {
            let found = width(text, height, weight);
            assert!(found <= room, "{size:?} {text:?}: {found} > {room}");
        };
        for scene in scenes::all().into_iter().filter(|s| s.strip) {
            let model = &scene.model;
            if model.ringing() {
                rung += 1;
                let ring = scene
                    .ring_text
                    .clone()
                    .unwrap_or_else(|| model.ringing_view(&scene.wall));
                fits(&ring.header, 36.0, 400.0, zone - 48.0);
                let told = time_width(&ring.time, 240.0, 48.0, 200.0);
                assert!(told <= zone, "{size:?} {:?}: {told}", ring.time);
                for label in [&ring.snooze, &ring.stop] {
                    fits(label, 48.0, 600.0, 520.0);
                }
                for detail in [&ring.snooze_detail, &ring.stop_detail] {
                    fits(detail, 28.0, 400.0, 520.0);
                }
            }
            if model.off() {
                off += 1;
                let view = model.off_view(&scene.wall);
                let told = time_width(&view.time, 240.0, 48.0, 200.0);
                assert!(told <= wide, "{size:?} {:?}: {told}", view.time);
                fits(&view.date, 32.0, 300.0, wide);
                fits(&view.alarm, 28.0, 300.0, wide - 48.0 - 40.0);
                fits(&view.banner_title, 28.0, 600.0, wide - 48.0 - 120.0);
                fits(&view.banner_sub, 28.0, 300.0, wide - 48.0 - 120.0);
            }
        }
        for day in [Lang::En, Lang::Fr].map(|lang| dates(lang, today)).concat() {
            fits(&day, 32.0, 300.0, zone);
        }
    }
    assert!(rung > 30 && off > 30, "{rung} {off}");
}
