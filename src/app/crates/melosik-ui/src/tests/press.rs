//! What every key and row shows while pressed.

use super::*;
use render::{Area, Partial};
use slint::platform::WindowEvent;
use std::cell::Cell;
use std::rc::Rc;

const SIDE: u32 = 720;
/// Under the smallest key: every one of them is probed at least once.
const STEP: usize = 40;
/// Past the delay a scrolling list holds a press back.
const SEEN: Duration = Duration::from_millis(200);
/// Past the shortest time a state stays and its fade.
const GONE: Duration = Duration::from_millis(500);

/// Every screen, with the number of keys and rows that answer a press on it.
const SCREENS: &[(&str, usize)] = &[
    ("now-playing", 5),
    ("now-nothing", 3),
    ("now-unreachable", 2),
    ("now-playing-volume", 2),
    ("clock-day", 3),
    ("menu", 7),
    ("ringing", 2),
    ("night-amber", 0),
    ("night-amber-ringing", 2),
    ("night-theme", 4),
    ("night-preview-amber", 2),
    ("alarms-six", 6),
    ("alarms-empty", 2),
    ("alarms-swipe", 3),
    ("alarm-edit", 14),
    ("alarm-volume-own", 5),
    ("alarm-volume-default", 5),
    ("delete", 2),
    ("settings", 6),
    ("settings-unreachable", 6),
    ("language", 3),
    ("browse", 4),
    ("browse-albums-list", 8),
    ("browse-albums-grid", 8),
    ("browse-error", 2),
    ("queue", 7),
    ("queue-error", 2),
];

fn shown(name: &str) -> (AppWindow, Partial) {
    let ui = offscreen_window().unwrap();
    show_scene(&ui, &scene_named(name), SIDE, SIDE).unwrap();
    let screen = settled(&ui);
    (ui, screen)
}

/// Past the animations a screen starts when it is first drawn.
fn settled(ui: &AppWindow) -> Partial {
    let mut screen = Partial::new(ui, SIDE, SIDE);
    rest_again(&mut screen);
    screen
}

/// Past a press and its fade. A finished animation asks for one more frame.
fn rest_again(screen: &mut Partial) {
    screen.frame(Duration::ZERO);
    screen.frame(GONE);
    screen.frame(GONE);
}

fn move_to(ui: &AppWindow, (x, y): (f32, f32)) {
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(x, y),
    });
}

/// Takes the finger away without a tap.
fn cancel(ui: &AppWindow) {
    ui.window().dispatch_event(WindowEvent::PointerExited);
}

fn holds(area: Area, (x, y): (f32, f32)) -> bool {
    let (x, y) = (x as i32, y as i32);
    (area.x..area.x + area.width as i32).contains(&x)
        && (area.y..area.y + area.height as i32).contains(&y)
}

/// The keys of a screen, found by pressing all over it.
fn keys(name: &str) -> Vec<Area> {
    let (mut ui, mut screen) = shown(name);
    let mut rest = screen.pixels.clone();
    let mut found = Vec::new();
    for y in (STEP / 2..SIDE as usize).step_by(STEP) {
        for x in (STEP / 2..SIDE as usize).step_by(STEP) {
            let at = (x as f32, y as f32);
            press(&ui, at);
            let lit = screen.frame(SEEN);
            cancel(&ui);
            rest_again(&mut screen);
            if let Some(area) = lit {
                assert!(holds(area, at), "{name} {at:?}: painted {area:?}");
                assert!(
                    area.width < SIDE || area.height < SIDE / 3,
                    "{name} {area:?}"
                );
                if !found.contains(&area) {
                    found.push(area);
                }
            }
            if screen.pixels != rest {
                // A slider takes the value it was pressed at.
                (ui, screen) = shown(name);
                rest.clone_from(&screen.pixels);
            }
        }
    }
    found
}

#[test]
fn every_key_and_row_of_every_screen_shows_a_press() {
    let mut wrong = Vec::new();
    for &(name, expected) in SCREENS {
        let found = keys(name);
        if found.len() != expected {
            let places: Vec<_> = found
                .iter()
                .map(|a| (a.x, a.y, a.width, a.height))
                .collect();
            wrong.push(format!("{name}: {} {places:?}", found.len()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A key, and a row of a scrolling list.
const PLAY: (&str, (f32, f32)) = ("now-playing", (360.0, 650.0));
const ROW: (&str, (f32, f32)) = ("browse", (300.0, 160.0));

#[test]
fn a_tap_of_one_frame_is_seen_then_goes_out() {
    for (name, at) in [PLAY, ROW] {
        let (ui, mut screen) = shown(name);
        // The row would open its level over itself.
        ui.on_browse_open_home(|_| {});
        let rest = screen.pixels.clone();
        press(&ui, at);
        release(&ui, at);
        assert!(screen.frame(Duration::ZERO).is_some(), "{name}: not drawn");
        let pressed = screen.pixels.clone();
        assert!(pressed != rest, "{name}");
        screen.frame(Duration::from_millis(119));
        assert!(screen.pixels == pressed, "{name}: gone too soon");
        screen.frame(Duration::from_millis(1));
        screen.frame(Duration::from_millis(160));
        assert!(screen.pixels == rest, "{name}: still lit");
        screen.frame(GONE);
        assert_eq!(screen.frame(GONE), None, "{name}");
    }
}

#[test]
fn a_press_that_slides_out_goes_out_and_does_nothing() {
    let (ui, _model, sink) = alarms_with_sink(PLAY.0);
    let mut screen = settled(&ui);
    let rest = screen.pixels.clone();
    press(&ui, PLAY.1);
    screen.frame(SEEN);
    assert!(screen.pixels != rest);
    move_to(&ui, (360.0, 300.0));
    screen.frame(Duration::ZERO);
    screen.frame(GONE);
    assert!(screen.pixels == rest);
    release(&ui, (360.0, 300.0));
    assert!(sink.sent.borrow().is_empty());
}

#[test]
fn a_held_key_stays_lit() {
    const MORE: (f32, f32) = (504.0, 386.0);
    let (ui, mut screen) = shown("alarm-volume-own");
    let rest = screen.pixels.clone();
    press(&ui, MORE);
    screen.frame(SEEN);
    let lit = screen.pixels.clone();
    assert!(lit != rest);
    screen.frame(GONE);
    assert!(screen.pixels == lit);
    release(&ui, MORE);
    rest_again(&mut screen);
    assert!(screen.pixels == rest);
}

/// The colors down the left edge, where no row draws anything but its fill and its rule.
fn margin(screen: &Partial) -> Vec<(u8, u8, u8)> {
    let rows = screen.pixels.chunks(SIDE as usize);
    rows.map(|row| (row[5].r, row[5].g, row[5].b)).collect()
}

#[test]
fn a_finger_that_drags_a_row_does_not_light_it() {
    let (ui, mut screen) = shown("browse-albums-list");
    let opened = Rc::new(Cell::new(0));
    let count = opened.clone();
    ui.on_browse_open(move |_| count.set(count.get() + 1));
    let rest = screen.pixels.clone();
    let plain = margin(&screen);
    let unlit = |screen: &Partial| margin(screen).iter().all(|c| plain.contains(c));
    press(&ui, (300.0, 400.0));
    for y in [370.0, 340.0, 300.0] {
        move_to(&ui, (300.0, y));
        screen.frame(Duration::from_millis(16));
        assert!(unlit(&screen), "{y}");
    }
    screen.frame(SEEN);
    assert!(screen.pixels != rest, "the list did not scroll");
    assert!(unlit(&screen));
    release(&ui, (300.0, 300.0));
    screen.frame(Duration::ZERO);
    assert!(unlit(&screen));
    assert_eq!(opened.get(), 0);

    // A finger that rests first lights its row, until it sets off.
    let (ui, mut screen) = shown("browse-albums-list");
    let count = opened.clone();
    ui.on_browse_open(move |_| count.set(count.get() + 1));
    press(&ui, (300.0, 400.0));
    screen.frame(SEEN);
    assert!(!unlit(&screen), "the row did not light");
    move_to(&ui, (300.0, 370.0));
    screen.frame(Duration::from_millis(16));
    screen.frame(GONE);
    assert!(unlit(&screen), "the row stayed lit");
    release(&ui, (300.0, 370.0));
    screen.frame(Duration::ZERO);
    assert_eq!(opened.get(), 0);
}

#[test]
fn a_swiped_alarm_row_does_not_light() {
    let swiped = shown("alarms-swipe").1.pixels;
    let (ui, _model, _sink) = alarms_with_sink("alarms");
    let mut screen = settled(&ui);
    press(&ui, (400.0, 160.0));
    for x in [360.0, 300.0, 200.0] {
        move_to(&ui, (x, 160.0));
        screen.frame(Duration::from_millis(16));
    }
    release(&ui, (200.0, 160.0));
    rest_again(&mut screen);
    assert!(screen.pixels == swiped);
    assert_eq!(screen.frame(GONE), None);
}

/// Components whose touch area is not a key, or is the pressed state itself.
const NOT_KEYS: &[(&str, &str)] = &[
    ("KeyArea", "the pressed state every key is made with"),
    (
        "DragWatch",
        "follows a swipe, the keys under it show the press",
    ),
    ("Shield", "swallows the touches of a page that slides"),
    ("WakeArea", "a touch anywhere wakes the night screen"),
    ("ActivityArea", "only tells that the screen was touched"),
    (
        "WheelArea",
        "a number turned by dragging, it moves under the finger",
    ),
    ("Banner", "swallows the touches meant for what it covers"),
    ("SeekBar", "its knob follows the finger"),
    (
        "VolumeOverlay",
        "swallows the touches meant for what it covers",
    ),
];

#[test]
fn a_touch_area_outside_the_shared_components_is_refused() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");
    let mut wrong = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        if !file.ends_with(".slint") {
            continue;
        }
        let mut component = String::new();
        for (number, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
            let declared = line.strip_prefix("export ").unwrap_or(line);
            if let Some(rest) = declared.strip_prefix("component ") {
                component = rest.split_whitespace().next().unwrap_or_default().into();
            }
            let code = line.split("//").next().unwrap_or_default();
            let allowed =
                file == "components.slint" && NOT_KEYS.iter().any(|(n, _)| *n == component);
            if code.contains("TouchArea") && !allowed {
                wrong.push(format!("{file}:{} in {component}", number + 1));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "use Tap, RepeatTap or DragTap, or name the component in NOT_KEYS: {wrong:?}"
    );
}

#[test]
fn every_pressed_capture_shows_something_under_the_finger() {
    let ui = offscreen_window().unwrap();
    let mut wrong = Vec::new();
    for mut scene in scenes::all() {
        let Some(finger) = scene.finger.take() else {
            continue;
        };
        for (w, h) in SIZES {
            let rest = capture_scene(&ui, &scene, w, h).unwrap();
            scene.finger = Some(finger);
            let pressed = capture_scene(&ui, &scene, w, h).unwrap();
            scene.finger = None;
            if rest.pixels == pressed.pixels {
                wrong.push(format!("{} {w}x{h}", scene.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
