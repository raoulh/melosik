//! The night themes, their preview and the volume of an alarm, over the whole of a wide window:
//! what answers at both ends of each row and key, and what is drawn where.

use super::*;
use melosik_core::{NightTheme, SettingsView};

/// The top of each row of the themes.
const ROWS: [(f32, NightTint); 3] = [
    (100.0, NightTint::Amber),
    (224.0, NightTint::White),
    (348.0, NightTint::Red),
];
const ROW_H: f32 = 120.0;
/// The row "Use default" of the volume of an alarm.
const DEFAULT_ROW: (f32, f32) = (540.0, 640.0);
/// Where a figure or a key stops short of its edge, for a finger to be on it.
const IN: f32 = 4.0;

fn themes(screen: &Screen) -> Vec<NightTheme> {
    let sent = screen.sink.sent.borrow();
    sent.iter()
        .filter_map(|c| match c {
            UiCommand::Setting(SettingChange::NightTheme(theme)) => Some(*theme),
            _ => None,
        })
        .collect()
}

fn previewed(screen: &Screen) -> NightTint {
    screen.ui.get_night_preview().theme
}

fn volume(screen: &Screen) -> String {
    screen.ui.get_alarm_volume().value.into()
}

/// The volume pages, of one alarm and of all of them, at 45 % and at the default.
fn volumes(size: (u32, u32)) -> [(Screen, u8); 2] {
    [("alarm-volume-own", 45), ("alarm-volume-settings", 35)]
        .map(|(name, percent)| (Screen::named(name, size), percent))
}

/// The pixel at a place of the canvas.
fn pixel(screen: &Screen, shot: &[Rgb8Pixel], (x, y): (f32, f32)) -> Rgb8Pixel {
    let at = |v: f32| (v * screen.unit()) as usize;
    shot[at(y) * screen.size.0 as usize + at(x)]
}

#[test]
fn every_wide_row_of_the_night_themes_opens_its_preview_from_end_to_end() {
    for size in WIDE {
        for (top, tint) in ROWS {
            for right in [false, true] {
                for y in [top + IN, top + ROW_H - IN] {
                    let screen = Screen::named("night-theme", size);
                    let x = if right {
                        screen.width() - 24.0 - IN
                    } else {
                        24.0 + IN
                    };
                    screen.tap((x, y));
                    let what = format!("{size:?} {x},{y}");
                    assert_eq!(screen.ui.get_page(), Page::NightPreview, "{what}");
                    assert_eq!(previewed(&screen), tint, "{what}");
                    assert_eq!(themes(&screen), [], "{what}: nothing is kept yet");
                }
            }
        }
        let screen = Screen::named("night-theme", size);
        for y in [ROWS[2].0 + ROW_H + 40.0, 512.0, 700.0] {
            screen.tap((screen.width() / 2.0, y));
            assert_eq!(screen.found().0, Page::NightTheme, "{size:?} {y}");
        }
    }
}

#[test]
fn the_mark_of_the_theme_moves_at_the_right_end_of_the_wide_rows() {
    for size in WIDE {
        let mut other = scene_named("night-theme");
        let settings = UiUpdate::Settings(SettingsView {
            night_theme: NightTheme::White,
            ..Default::default()
        });
        other.model.apply(&settings, other.at);
        let place = difference(scene_named("night-theme"), other, size);
        let right = 720.0 * size.0 as f32 / size.1 as f32 - 52.0;
        let (first, second) = (ROWS[0].0 + ROW_H / 2.0, ROWS[1].0 + ROW_H / 2.0);
        let marks = [right - 44.0, first - 22.0, right, second + 22.0];
        assert_place(place, marks, &format!("{size:?}"));
    }
}

/// The names are drawn at the size of a title, 36, and not at the 28 of the square.
#[test]
fn the_names_of_the_wide_night_themes_have_the_size_of_a_title() {
    for size in WIDE {
        for name in ["night-theme", "night-theme-fr"] {
            let screen = Screen::named(name, size);
            let shown = screen.rest();
            let data = screen.ui.get_night_theme();
            let labels = [&data.amber, &data.white, &data.red];
            for ((top, tint), label) in ROWS.into_iter().zip(labels) {
                let mut without = data.clone();
                match tint {
                    NightTint::Amber => without.amber = "".into(),
                    NightTint::White => without.white = "".into(),
                    NightTint::Red => without.red = "".into(),
                }
                screen.ui.set_night_theme(without);
                let [left, high, right, low] = changed(&screen, &shown, &screen.rest());
                let what = format!("{name} {size:?} {label}: {left} {high} {right} {low}");
                // Between both sizes: a window may take the nearest smaller embedded one.
                assert!(right - left > width(label, 32.0, 600.0), "{what}");
                // The place is read in whole pixels.
                let pixel = 1.0 / screen.unit();
                assert!(left >= 284.0 - pixel, "{what}");
                assert!(right <= screen.width() - 156.0, "{what}");
                assert!(high > top && low < top + ROW_H, "{what}");
            }
        }
    }
}

#[test]
fn the_keys_of_the_wide_preview_answer_from_end_to_end() {
    for size in WIDE {
        for (dx, y) in [(-246.0, 608.0), (246.0, 688.0)] {
            let screen = Screen::named("night-preview-red", size);
            screen.tap((screen.width() / 2.0 + dx, y));
            assert_eq!(themes(&screen), [NightTheme::Red], "{size:?} {dx}");
        }
        for at in [(20.0, 44.0), (100.0, 44.0), (60.0, 84.0)] {
            let screen = Screen::named("night-theme", size);
            screen.tap((screen.width() / 2.0, ROWS[2].0 + ROW_H / 2.0));
            assert_eq!(previewed(&screen), NightTint::Red, "{size:?} {at:?}");
            screen.tap(at);
            assert_eq!(screen.found().0, Page::NightTheme, "{size:?} {at:?}");
            assert_eq!(themes(&screen), [], "{size:?} {at:?}");
        }
        // Where the close key of a centered square would be, and beside the other one.
        let screen = Screen::named("night-preview-red", size);
        for at in [(screen.margin() + 60.0, 44.0), (60.0, 648.0)] {
            screen.tap(at);
            assert_eq!(screen.found().0, Page::NightPreview, "{size:?} {at:?}");
            assert_eq!(themes(&screen), [], "{size:?} {at:?}");
        }
    }
}

#[test]
fn a_finger_turns_the_themes_from_the_edges_of_the_wide_preview() {
    use NightTint::{Amber, Red, White};
    for size in WIDE {
        let screen = Screen::named("night-preview-amber", size);
        let (left, right) = (20.0, screen.width() - 20.0);
        for (from, to, tint) in [
            (right, right - 130.0, White),
            (left + 130.0, left, Red),
            (left, left + 130.0, White),
            (right - 130.0, right, Amber),
        ] {
            let at = |x: f32| (x * screen.unit(), 300.0 * screen.unit());
            finger(&screen.ui, 16, &[at(from), at(to)]);
            screen.rest();
            assert_eq!(previewed(&screen), tint, "{size:?} {from} {to}");
        }
        assert_eq!(themes(&screen), [], "{size:?}");
    }
}

/// The key under the start of a swipe does nothing, even when the finger is lifted on it.
#[test]
fn a_swipe_from_a_key_of_the_wide_preview_only_turns_the_theme() {
    use NightTint::{Amber, Red, White};
    for size in WIDE {
        let screen = Screen::named("night-theme", size);
        let middle = screen.width() / 2.0;
        screen.tap((middle, ROWS[1].0 + ROW_H / 2.0));
        assert_eq!(previewed(&screen), White, "{size:?}");
        for (from, to, y, tint) in [
            (60.0, 190.0, 44.0, Amber),
            (100.0, 20.0, 44.0, White),
            (middle, middle - 130.0, 648.0, Red),
            (middle, middle + 130.0, 648.0, White),
            (middle + 240.0, middle + 370.0, 648.0, Amber),
        ] {
            let at = |x: f32| (x * screen.unit(), y * screen.unit());
            finger(&screen.ui, 16, &[at(from), at(to)]);
            screen.ui.invoke_end_slide();
            screen.rest();
            let what = format!("{size:?} {from} {to} {y}");
            assert_eq!(previewed(&screen), tint, "{what}");
            assert_eq!(screen.found().0, Page::NightPreview, "{what}");
            assert_eq!(themes(&screen), [], "{what}");
        }
    }
}

/// Black, and the colour of the theme at any strength.
#[test]
fn nothing_of_the_wide_preview_leaves_the_colour_of_its_theme() {
    let mut inks = Vec::new();
    for size in WIDE {
        for name in [
            "night-preview-amber",
            "night-preview-white-fr",
            "night-preview-red",
            "night-preview-amber-no-alarm",
        ] {
            let screen = Screen::named(name, size);
            let shot = screen.rest();
            let light = |p: &Rgb8Pixel| u32::from(p.r) + u32::from(p.g) + u32::from(p.b);
            let ink = *shot.iter().max_by_key(|p| light(p)).unwrap();
            // One step of each channel, a pixel of 16 bits being drawn in 5 or 6.
            let is_shade = |p: &Rgb8Pixel| {
                let far = |a: u8, of_a: u8, b: u8, of_b: u8| {
                    let cross = i32::from(a) * i32::from(of_b) - i32::from(b) * i32::from(of_a);
                    cross.abs() > 8 * 255
                };
                !far(p.r, ink.r, p.g, ink.g) && !far(p.r, ink.r, p.b, ink.b)
            };
            let odd = shot.iter().filter(|p| !is_shade(p)).count();
            assert_eq!(odd, 0, "{name} {size:?}: {ink:?}");
            let corner = pixel(&screen, &shot, (screen.width() - 4.0, 4.0));
            assert_eq!(corner, Rgb8Pixel::new(0, 0, 0), "{name} {size:?}");
            inks.push(ink);
        }
    }
    inks.sort_by_key(|p| (p.r, p.g, p.b));
    inks.dedup();
    assert_eq!(inks.len(), 3, "one colour per theme: {inks:?}");
}

#[test]
fn the_keys_of_a_wide_volume_answer_from_end_to_end() {
    for size in WIDE {
        for (screen, percent) in volumes(size) {
            let w = screen.width();
            let page = screen.found().0;
            let mut told = percent;
            for (x, step) in [
                (w - 336.0 + IN, 2),
                (w - 96.0 - IN, 2),
                (96.0 + IN, -2),
                (336.0 - IN, -2),
            ] {
                for y in [326.0 + IN, 446.0 - IN] {
                    screen.tap((x, y));
                    told = told.checked_add_signed(step).unwrap();
                    assert_eq!(volume(&screen), format!("{told}%"), "{size:?} {x},{y}");
                }
            }
            // Beside the keys, and where those of a centered square would be.
            for x in [90.0, 344.0, 400.0, w - 400.0, w - 344.0, w - 90.0] {
                screen.tap((x, 386.0));
                assert_eq!(volume(&screen), format!("{percent}%"), "{size:?} {x}");
            }
            assert_eq!(screen.found().0, page, "{size:?}");
        }
    }
}

#[test]
fn a_wide_volume_stops_at_both_ends() {
    for size in WIDE {
        for (name, value, stops) in [
            ("alarm-volume-min", "10%", [true, false]),
            ("alarm-volume-under-min", "6%", [true, false]),
            ("alarm-volume-settings-min", "10%", [true, false]),
            ("alarm-volume-full-fr", "100\u{a0}%", [false, true]),
            ("alarm-volume-settings-full", "100%", [false, true]),
        ] {
            for (right, stop) in [false, true].into_iter().zip(stops) {
                let screen = Screen::named(name, size);
                assert_eq!(volume(&screen), value, "{name} {size:?}");
                let x = if right { screen.width() - 216.0 } else { 216.0 };
                screen.tap((x, 386.0));
                assert_eq!(volume(&screen) == value, stop, "{name} {size:?} {x}");
            }
        }
    }
}

/// The bar of a full volume, from one margin to the other.
#[test]
fn the_bar_of_a_wide_volume_goes_from_margin_to_margin() {
    for size in WIDE {
        for (full, empty) in [
            ("alarm-volume-full-fr", "alarm-volume-empty"),
            ("alarm-volume-settings-full", "alarm-volume-settings-empty"),
        ] {
            let screen = Screen::named(empty, size);
            let before = screen.rest();
            let screen = Screen::named(full, size);
            let shot = screen.rest();
            let ink = pixel(&screen, &shot, (screen.width() / 2.0, 286.0));
            let w = screen.width();
            for x in [104.0, 400.0, w - 400.0, w - 104.0] {
                let there = |shot| pixel(&screen, shot, (x, 286.0));
                assert_eq!(there(&shot), ink, "{full} {size:?} {x}");
                assert_ne!(there(&before), ink, "{empty} {size:?} {x}");
            }
            for x in [90.0, w - 90.0] {
                assert_ne!(pixel(&screen, &shot, (x, 286.0)), ink, "{full} {size:?}");
            }
        }
    }
}

#[test]
fn the_row_of_the_default_volume_answers_over_the_whole_width() {
    for size in WIDE {
        let screen = Screen::named("alarm-volume-own", size);
        let on = || screen.ui.get_alarm_volume().default_on;
        let (top, bottom) = DEFAULT_ROW;
        for x in [24.0 + IN, 500.0, screen.width() - 24.0 - IN] {
            for y in [top + IN, bottom - IN] {
                // The key takes the alarm off the default: a tap on the row only sets it.
                screen.tap((screen.width() - 216.0, 386.0));
                for beside in [top - 10.0, bottom + 10.0] {
                    screen.tap((x, beside));
                    assert!(!on(), "{size:?} {x},{beside}");
                }
                screen.tap((x, y));
                assert!(on(), "{size:?} {x},{y}");
            }
        }
    }
}

#[test]
fn only_the_default_volume_tells_that_the_server_is_away() {
    for size in WIDE {
        let w = 720.0 * size.0 as f32 / size.1 as f32;
        let ground = |name: &str| {
            let mut scene = scene_named(name);
            let before = Screen::on(scene_named(name), size).rest();
            scene.model.apply(&UiUpdate::Network(false), scene.at);
            let screen = Screen::on(scene, size);
            let shot = below(size, &screen.rest());
            (screen, below(size, &before), shot)
        };
        let (screen, before, shot) = ground("alarm-volume-settings");
        let place = changed(&screen, &before, &shot);
        assert_place(place, [24.0, 610.0, w - 24.0, 688.0], &format!("{size:?}"));
        let (screen, before, shot) = ground("alarm-volume-own");
        let under = |shot: &[Rgb8Pixel]| {
            let from = (DEFAULT_ROW.1 + 4.0) * screen.unit();
            shot[from as usize * size.0 as usize..].to_vec()
        };
        assert!(under(&before) == under(&shot), "{size:?}");
        assert!(!screen.ui.get_alarm_volume().banner, "{size:?}");
    }
}

/// The page, its value and its theme are those left before the window turned.
#[test]
fn a_window_that_turns_keeps_the_volume_and_the_theme_shown() {
    let turn = |ui: &AppWindow, (w, h): (u32, u32)| {
        let screen = ScreenInfo {
            width_px: w,
            height_px: h,
            diagonal_mm: None,
        };
        set_screen(ui, screen, None);
        render_capture(ui, w, h).unwrap();
        ui.get_wide()
    };
    for size in WIDE {
        for (screen, percent) in volumes(size) {
            screen.tap((screen.width() - 216.0, 386.0));
            let told = format!("{}%", percent + 2);
            let (page, _, _) = screen.found();
            let for_alarm = screen.ui.get_alarm_volume().for_alarm;
            let shown = screen.rest();
            for (shape, wide) in [((720, 720), false), (size, true)] {
                assert_eq!(turn(&screen.ui, shape), wide, "{size:?}");
                assert_eq!(volume(&screen), told, "{size:?} {shape:?}");
                assert_eq!(screen.found().0, page, "{size:?} {shape:?}");
                let still = screen.ui.get_alarm_volume().for_alarm;
                assert_eq!(still, for_alarm, "{size:?} {shape:?}");
            }
            assert!(screen.rest() == shown, "{size:?}");
        }
        let screen = Screen::named("night-theme", size);
        screen.tap((screen.width() / 2.0, ROWS[2].0 + ROW_H / 2.0));
        let shown = screen.rest();
        for (shape, wide) in [((720, 720), false), (size, true)] {
            assert_eq!(turn(&screen.ui, shape), wide, "{size:?}");
            assert_eq!(screen.found().0, Page::NightPreview, "{size:?} {shape:?}");
            assert_eq!(previewed(&screen), NightTint::Red, "{size:?} {shape:?}");
        }
        assert!(screen.rest() == shown, "{size:?}");
        assert_eq!(themes(&screen), [], "{size:?}");
    }
}

#[test]
fn no_text_of_these_wide_pages_is_wider_than_its_box() {
    // The narrowest canvas, and so the narrowest boxes.
    let w = 1152.0;
    let mut seen = [0; 3];
    for scene in scenes::all() {
        let name = scene.name;
        let fits = |text: &str, size, weight, room: f32| {
            let found = width(text, size, weight);
            assert!(found <= room, "{name} {text:?}: {found} > {room}");
        };
        let page = scene.page;
        if !name.starts_with("night-") && !name.starts_with("alarm-volume-") {
            continue;
        }
        let ui = Screen::on(scene, (1280, 800)).ui;
        if page == Page::NightTheme {
            seen[0] += 1;
            let data = ui.get_night_theme();
            fits(&data.title, 36.0, 600.0, w - 240.0);
            for label in [&data.amber, &data.white, &data.red] {
                fits(label, 36.0, 600.0, w - 48.0 - 260.0 - 132.0);
            }
            fits(&data.note, 28.0, 300.0, w - 48.0);
        } else if page == Page::NightPreview {
            seen[1] += 1;
            let data = ui.get_night_preview();
            fits(&data.name, 40.0, 600.0, 480.0);
            fits(&data.use_label, 36.0, 600.0, 500.0 - 24.0);
        } else {
            seen[2] += 1;
            let data = ui.get_alarm_volume();
            fits(&data.title, 36.0, 600.0, w - 240.0);
            fits(&data.value, 128.0, 600.0, w);
            fits(&data.default_label, 36.0, 600.0, w - 48.0 - 180.0);
            fits(&data.default_sub, 28.0, 300.0, w - 48.0 - 180.0);
            fits(&data.note, 28.0, 300.0, w - 48.0);
        }
    }
    assert!(seen.iter().all(|count| *count >= 3), "{seen:?}");
}
