//! The volume banner takes no touch and draws nothing outside itself.

use super::*;
use crate::render::damage;
use std::cell::Cell;
use std::rc::Rc;

/// Left, top, right and bottom of the banner at scale 1.
const BANNER: (i32, i32, i32, i32) = (120, 4, 600, 76);
const MENU_KEY: (f32, f32) = (60.0, 44.0);
const RIGHT_KEY: (f32, f32) = (660.0, 44.0);
/// Where a text key of the header goes under the banner.
const COVERED: (f32, f32) = (580.0, 44.0);

fn banner(ui: &AppWindow, shown: bool) {
    ui.set_volume_shown(shown);
    render_capture(ui, 720, 720).unwrap();
}

/// Everything a tap can do on the screens probed here.
#[derive(Debug, PartialEq)]
struct Answer {
    menu: bool,
    page: Page,
    editor: bool,
    calls: u32,
}

fn counted(name: &str) -> (AppWindow, Rc<Cell<u32>>) {
    let ui = offscreen_window().unwrap();
    show_scene(&ui, &scene_named(name), 720, 720).unwrap();
    render_capture(&ui, 720, 720).unwrap();
    let calls = Rc::new(Cell::new(0));
    let count = || {
        let calls = calls.clone();
        move || calls.set(calls.get() + 1)
    };
    ui.on_wake(count());
    ui.on_editor_ok(count());
    ui.on_snooze(count());
    ui.on_stop_alarm(count());
    (ui, calls)
}

fn answer(ui: &AppWindow, calls: &Cell<u32>) -> Answer {
    Answer {
        menu: ui.get_menu_open(),
        page: ui.get_page(),
        editor: ui.get_editor().open,
        calls: calls.get(),
    }
}

#[test]
fn a_tap_answers_as_if_the_volume_banner_were_not_there() {
    let taps = [
        ("now-playing", MENU_KEY),
        ("now-playing", RIGHT_KEY),
        ("browse", MENU_KEY),
        ("alarms-six", MENU_KEY),
        ("alarm-edit", COVERED),
        ("night-amber", (360.0, 40.0)),
        ("ringing", (360.0, 360.0)),
        ("ringing", (360.0, 587.0)),
    ];
    for (name, at) in taps {
        let after = |shown| {
            let (ui, calls) = counted(name);
            banner(&ui, shown);
            let before = answer(&ui, &calls);
            tap(&ui, at.0, at.1);
            let after = answer(&ui, &calls);
            assert_ne!(after, before, "{name} {at:?}, banner {shown}");
            after
        };
        assert_eq!(after(true), after(false), "{name} {at:?}");
    }
}

#[test]
fn a_press_held_while_the_volume_banner_comes_or_goes_still_taps() {
    for (first, then) in [(false, true), (true, false)] {
        let (ui, calls) = counted("alarm-edit");
        banner(&ui, first);
        press(&ui, COVERED);
        banner(&ui, then);
        release(&ui, COVERED);
        assert_eq!(calls.get(), 1, "shown {first} then {then}");
    }
}

#[test]
fn the_volume_banner_takes_the_night_colours_on_the_night_screens() {
    let cases = [
        ("now-playing", [0x1f, 0x16, 0x18], None),
        ("night-amber", [0x15, 0x0e, 0x04], Some([0x4a, 0x33, 0x10])),
        ("night-white", [0x11, 0x11, 0x11], Some([0x38, 0x38, 0x38])),
        ("night-red", [0x14, 0x04, 0x04], Some([0x49, 0x0c, 0x0c])),
        (
            "night-preview-red",
            [0x14, 0x04, 0x04],
            Some([0x49, 0x0c, 0x0c]),
        ),
    ];
    let ui = offscreen_window().unwrap();
    for (name, ground, rail) in cases {
        show_scene(&ui, &scene_named(name), 720, 720).unwrap();
        let mut now = ui.get_now();
        now.volume = 42;
        ui.set_now(now);
        banner(&ui, true);
        let pixels = render_capture(&ui, 720, 720).unwrap().pixels;
        let at = |x: usize, y: usize| {
            let p = pixels[y * 720 + x];
            [p.r, p.g, p.b]
        };
        assert_eq!(at(300, 12), ground, "{name}");
        if let Some(rail) = rail {
            assert_eq!(at(470, 40), rail, "{name}");
        }
    }
}

#[test]
fn only_the_volume_banner_is_drawn_again_when_it_comes_moves_and_goes() {
    for name in ["now-playing", "clock-day", "alarms-six", "night-amber"] {
        let ui = offscreen_window().unwrap();
        let mut scene = scene_named(name);
        show_scene(&ui, &scene, 720, 720).unwrap();
        render_capture(&ui, 720, 720).unwrap();
        let at = scene.at;
        let steps = [
            ("comes", Some(42), at),
            ("moves", Some(80), at),
            ("goes", None, at + Duration::from_secs(3)),
        ];
        for (step, volume, at) in steps {
            let areas = damage(|| {
                if let Some(volume) = volume {
                    scene.model.apply(&UiUpdate::Volume(volume), at);
                }
                let now = scene.model.now_view(at);
                ui.set_volume_shown(now.volume_shown);
                ui.set_now(now);
            });
            assert!(!areas.is_empty(), "{name} {step}");
            for (x, y, width, height) in areas {
                assert!(
                    x >= BANNER.0
                        && y >= BANNER.1
                        && x + width <= BANNER.2
                        && y + height <= BANNER.3,
                    "{name} {step}: {x},{y} {width}x{height}"
                );
            }
        }
    }
}
