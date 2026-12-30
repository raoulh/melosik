//! The battery on a strip: the line of the Clock, by day and at night, and the icon of the headers.

use super::super::snooze::night_key;
use super::*;
use crate::scenes::battery::{LOW, SILENT, on_battery};
use melosik_core::{BatteryState, BatteryView};
use slint::Rgb8Pixel;

const MAINS: BatteryView = BatteryView {
    state: BatteryState::Charging,
    percent: None,
    low: false,
};

fn powered(name: &str, size: (u32, u32), battery: BatteryView) -> Screen {
    let mut scene = scenes::all().into_iter().find(|s| s.name == name).unwrap();
    scene
        .model
        .apply(&UiUpdate::Battery(Some(battery)), scene.at);
    Screen::on(scene, size)
}

/// What differs between two pictures, in units: left, top, right, bottom.
fn changed((w, h): (u32, u32), before: &[Rgb8Pixel], after: &[Rgb8Pixel]) -> Option<[f32; 4]> {
    let unit = h as f32 / 594.0;
    let mut area: Option<[usize; 4]> = None;
    for (i, _) in before
        .iter()
        .zip(after)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
    {
        let (x, y) = (i % w as usize, i / w as usize);
        let [l, t, r, b] = area.unwrap_or([x, y, x, y]);
        area = Some([l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)]);
    }
    area.map(|area| area.map(|side| side as f32 / unit))
}

/// How far from the right edge the zone of the clock ends when the snooze has its key there.
const STOP: f32 = 801.0;

/// The brightest pixel of a band of lines, in units.
fn brightest((w, h): (u32, u32), shot: &[Rgb8Pixel], top: f32, bottom: f32) -> Rgb8Pixel {
    let unit = h as f32 / 594.0;
    let line = |y: f32| (y * unit) as usize * w as usize;
    *shot[line(top)..line(bottom)]
        .iter()
        .max_by_key(|p| u32::from(p.r) + u32::from(p.g) + u32::from(p.b))
        .unwrap()
}

#[test]
fn the_strip_night_has_one_centred_line_for_the_battery_in_the_colour_of_the_theme() {
    for size in STRIP_SIZES {
        for theme in ["amber", "white", "red"] {
            let name = format!(
                "strip-night-{theme}{}",
                if theme == "white" { "-fr" } else { "" }
            );
            let mains = powered(&name, size, MAINS).rest();
            assert!(
                mains == Screen::named(&name, size).rest(),
                "{size:?} {theme}: on mains"
            );
            for battery in [on_battery(60), LOW, SILENT] {
                let case = format!("{size:?} {theme} {battery:?}");
                let shot = powered(&name, size, battery).rest();
                let [left, top, right, bottom] =
                    changed(size, &mains, &shot).unwrap_or_else(|| panic!("{case}: no line"));
                assert!(top >= 469.0 && bottom <= 519.0, "{case}: {top} to {bottom}");
                let middle = (left + right) / 2.0;
                assert!(
                    (middle - canvas(size) / 2.0).abs() < 4.0,
                    "{case}: {middle}"
                );
                assert_eq!(
                    brightest(size, &shot, 470.0, 518.0),
                    brightest(size, &shot, 120.0, 360.0),
                    "{case}: another colour"
                );
            }
        }
    }
}

/// The key that ends the snooze takes the place of all that is not the time.
#[test]
fn the_strip_night_that_asks_for_the_snooze_says_nothing_of_the_battery() {
    for size in STRIP_SIZES {
        let [mains, battery] = ["strip-night-snooze", "strip-night-battery-snooze"];
        let line = Screen::named(mains, size).rest() != Screen::named(battery, size).rest();
        assert!(line, "{size:?}: no line before");
        assert!(
            night_key(mains, size) == night_key(battery, size),
            "{size:?}"
        );
    }
}

#[test]
fn the_strip_day_has_the_battery_under_its_date() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        // Beside the cards, or the key of the snooze under the line that tells its end.
        for (name, line, middle) in [
            ("strip-clock", 438.0, (canvas - 701.0) / 2.0),
            ("strip-clock-snooze", 494.0, (canvas - STOP) / 2.0),
        ] {
            let mains = powered(name, size, MAINS).rest();
            assert!(mains == Screen::named(name, size).rest(), "{size:?} {name}");
            for battery in [on_battery(60), SILENT] {
                let case = format!("{size:?} {name} {battery:?}");
                let shot = powered(name, size, battery).rest();
                let [left, top, right, bottom] = changed(size, &mains, &shot).unwrap();
                assert!(
                    top >= line - 1.0 && bottom <= line + 49.0,
                    "{case}: {top} to {bottom}"
                );
                let found = (left + right) / 2.0;
                assert!(
                    (found - middle).abs() < 4.0,
                    "{case}: {found}, not {middle}"
                );
            }
        }
    }
}

#[test]
fn every_header_of_the_strip_shows_the_icon_on_battery_and_nothing_on_mains() {
    /// Beside the right key, or alone at the edge: the place of its right side from there.
    const KEY: f32 = 16.0 + 88.0 + 24.0;
    const ADD: f32 = 16.0 + 336.0 + 24.0;
    const ALONE: f32 = 24.0;
    for size in STRIP_SIZES {
        let (width, unit) = (size.0 as usize, size.1 as f32 / 594.0);
        // The title, on the left, has other words or another width.
        let right_half = |shot: Vec<Rgb8Pixel>| -> Vec<Rgb8Pixel> {
            let header = (88.0 * unit) as usize * width;
            let black = Rgb8Pixel::default();
            let part = |(i, pixel)| {
                if i % width > width * 2 / 3 {
                    pixel
                } else {
                    black
                }
            };
            shot.into_iter()
                .take(header)
                .enumerate()
                .map(part)
                .collect()
        };
        for (scene, edge) in [
            ("strip-menu", KEY),
            ("strip-alarms-many", ADD),
            ("strip-now", ALONE),
            ("strip-browse", ALONE),
            ("strip-settings", ALONE),
            ("strip-language", ALONE),
            ("strip-about", ALONE),
            ("strip-set-clock", ALONE),
        ] {
            let mains = powered(scene, size, MAINS).rest();
            assert!(
                mains == Screen::named(scene, size).rest(),
                "{size:?} {scene}"
            );
            let mains = right_half(mains);
            for battery in [on_battery(60), LOW, SILENT] {
                let case = format!("{size:?} {scene} {battery:?}");
                let shot = right_half(powered(scene, size, battery).rest());
                let [left, top, right, bottom] = changed(size, &mains, &shot).unwrap();
                let end = canvas(size) - edge;
                // The drawing ends a little before the box of 64 by 32.
                assert!(
                    left >= end - 65.0 && left < end - 48.0,
                    "{case}: from {left}"
                );
                assert!(
                    right <= end + 1.0 && right > end - 16.0,
                    "{case}: to {right}, not {end}"
                );
                assert!(top >= 27.0 && bottom <= 61.0, "{case}: {top} to {bottom}");
            }
        }
    }
}
