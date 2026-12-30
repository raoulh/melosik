//! What every key and row shows while pressed.

use super::*;
use crate::hold::wire_hold;
use render::{Area, Partial};
use slint::platform::WindowEvent;
use std::cell::Cell;
use std::rc::Rc;

const SIDE: u32 = 720;
/// Under the smallest key: every one of them is probed at least once.
const STEP: usize = 80;
/// Past the time a list, a row or a page that slides holds a press back.
pub(super) const SEEN: Duration = Duration::from_millis(200);
/// Past the shortest time a state stays and its fade.
pub(super) const GONE: Duration = Duration::from_millis(500);

/// Every screen, with the number of keys and rows that answer a press on it.
const SCREENS: &[(&str, usize)] = &[
    ("now-playing", 7),
    ("now-nothing", 3),
    ("now-unreachable", 2),
    ("now-playing-volume", 7),
    ("clock-day", 3),
    // Without the block held to stop: it fills as time goes by, see `snooze`.
    ("clock-snooze", 1),
    ("clock-snooze-network-down", 2),
    ("clock-snooze-network-down-fr", 2),
    ("clock-snooze-no-server", 1),
    ("menu", 8),
    ("off-day", 0),
    ("off-night-amber", 0),
    ("off-night-red-ringing", 2),
    ("idle", 7),
    ("ringing", 2),
    ("night-amber", 0),
    ("night-amber-ringing", 2),
    ("night-theme", 4),
    // The mode in force answers nothing, its two time keys do.
    ("night-page", 8),
    ("night-page-no-sensor", 7),
    ("night-page-always", 6),
    ("night-sheet", 5),
    ("night-preview-amber", 2),
    ("alarms-six", 6),
    ("alarms-empty", 2),
    ("alarms-swipe", 3),
    ("alarm-edit", 15),
    ("alarm-edit-saving", 1),
    ("alarm-volume-own", 5),
    ("alarm-volume-min", 4),
    ("alarm-volume-under-min", 4),
    ("alarm-volume-default", 5),
    ("delete", 2),
    ("settings", 7),
    ("settings-light", 7),
    ("settings-unreachable", 7),
    ("battery-settings", 7),
    ("battery-level", 3),
    ("battery-alarms-low", 7),
    ("battery-brightness-low", 4),
    ("battery-night-page-low", 9),
    ("battery-night-sheet-low", 5),
    ("language", 3),
    ("browse", 5),
    ("search", 7),
    ("search-first", 2),
    ("search-found", 6),
    ("search-lost", 3),
    ("browse-albums-list", 14),
    ("browse-albums-grid", 8),
    ("browse-error", 2),
    ("opened-album", 7),
    ("opened-playlist-grid", 11),
    ("opened-folders", 8),
    ("opened-scrolled", 7),
    ("opened-waiting", 4),
    ("opened-network-down", 3),
    ("opened-error", 2),
    ("pick-source", 8),
    ("pick-source-no-server", 2),
    ("pick-favorites", 6),
    ("pick-source-favorite", 8),
    ("pick-source-favorite-network-down", 2),
    ("queue", 14),
    ("queue-empty", 2),
    ("queue-error", 2),
    ("queue-track-menu", 8),
    ("queue-playing-menu", 6),
    ("queue-only-menu", 5),
    ("queue-move", 6),
    ("queue-swiped", 15),
    ("queue-menu", 3),
    ("queue-clear", 2),
    ("settings-name-fixed", 7),
    ("name-local", 2),
    ("name-fixed", 1),
    ("name", 33),
    ("name-empty", 32),
    ("address", 17),
    ("playlist-empty", 32),
    ("playlist-filled", 33),
    ("playlist-waiting", 32),
    ("playlist-replace", 2),
    ("album-menu", 5),
    ("album-menu-many", 8),
    ("now-menu", 7),
    ("album-menu-more", 5),
    ("album-menu-more-waiting", 4),
    ("album-menu-more-failed", 5),
    ("sheet-waiting", 1),
    ("sheet-unreachable", 2),
    ("clock-no-server", 3),
    ("clock-server-search", 2),
    ("now-no-server", 2),
    ("server-list", 5),
    ("server-searching", 2),
    ("server-none", 3),
    ("server-entry", 17),
    ("server-connecting", 1),
    ("server-connected", 6),
    ("server-not-answering", 3),
    ("server-fixed", 1),
    ("settings-server-fixed", 7),
    ("clock-network-down", 3),
    ("clock-network-down-fr", 4),
    ("settings-network", 7),
    ("network-list", 4),
    ("network-list-many", 6),
    ("network-password", 33),
    ("network-connecting", 2),
    ("network-wrong-password", 3),
    ("network-connected", 4),
    ("network-details", 2),
    ("network-forget", 2),
    ("network-none", 2),
    ("network-first-start", 4),
    ("now-modes-tracks", 7),
    ("now-modes-waiting", 6),
    ("now-radio", 6),
    // The two values already set answer nothing.
    ("playback-sheet", 5),
    ("playback-sheet-off", 5),
    ("playback-sheet-waiting", 1),
    ("playback-sheet-refused", 5),
];

/// A letter is typed as the finger lands: it stays lit with its popup until the finger leaves,
/// so these keys are not asked to go out under a finger that slides away.
const KEYBOARDS: &[&str] = &[
    "name",
    "name-empty",
    "address",
    "playlist-empty",
    "playlist-filled",
    "playlist-waiting",
    "server-entry",
    "network-password",
];

/// A row is moved aside here: a finger that slides away, in any direction, puts it back, so the
/// screen does not come back as it was. The rows are asked to go out on "queue".
const SETTLING: &[&str] = &["queue-swiped"];

/// Screens that slide as a whole to the left or to the right.
const SLIDING: &[&str] = &[
    "now-playing",
    "now-nothing",
    "now-unreachable",
    "now-playing-volume",
    "clock-day",
    "clock-snooze",
    "clock-snooze-network-down",
    "clock-snooze-no-server",
    "now-no-server",
    "clock-no-server",
    "clock-server-search",
    "clock-network-down",
    "clock-network-down-fr",
    "night-preview-amber",
    "now-modes-tracks",
    "now-modes-waiting",
    "now-radio",
];

pub(super) fn shown(name: &str) -> (AppWindow, Partial) {
    shown_at(name, (SIDE, SIDE))
}

pub(super) fn shown_at(name: &str, (w, h): (u32, u32)) -> (AppWindow, Partial) {
    let ui = offscreen_window().unwrap();
    show_scene(&ui, &scene_named(name), w, h).unwrap();
    let screen = settled_at(&ui, (w, h));
    (ui, screen)
}

fn settled(ui: &AppWindow) -> Partial {
    settled_at(ui, (SIDE, SIDE))
}

/// Past the animations a screen starts when it is first drawn.
fn settled_at(ui: &AppWindow, (w, h): (u32, u32)) -> Partial {
    let mut screen = Partial::new(ui, w, h);
    rest_again(&mut screen);
    screen
}

/// Past a press and its fade. A finished animation asks for one more frame.
pub(super) fn rest_again(screen: &mut Partial) {
    screen.frame(Duration::ZERO);
    screen.frame(GONE);
    screen.frame(GONE);
}

pub(super) fn move_to(ui: &AppWindow, (x, y): (f32, f32)) {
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

/// Presses a key and slides out of it, along the axis its screen does not follow.
fn slides_out(ui: &AppWindow, screen: &mut Partial, name: &str, at: (f32, f32)) -> bool {
    let rest = screen.pixels.clone();
    press(ui, at);
    screen.frame(SEEN);
    let lit = screen.pixels != rest;
    let far = SIDE as f32 + 20.0;
    move_to(
        ui,
        if SLIDING.contains(&name) {
            (at.0, -20.0)
        } else {
            (far, at.1)
        },
    );
    rest_again(screen);
    let out = screen.pixels == rest;
    cancel(ui);
    rest_again(screen);
    lit && out
}

/// The keys of a screen, found by pressing all over it. Each one goes out when the press is
/// taken away and when the finger slides out of it.
fn keys(name: &str) -> Vec<Area> {
    let (ui, mut screen) = shown(name);
    // Pressing all over takes longer than a wait for LMS may last.
    ui.on_queue_overdue(|| {});
    ui.on_modes_overdue(|| {});
    // A step of a spinner would pass for a press.
    ui.global::<Spin>().set_held(true);
    screen.frame(Duration::ZERO);
    let rest = screen.pixels.clone();
    let mut found = Vec::new();
    for y in (STEP / 2..SIDE as usize).step_by(STEP) {
        for x in (STEP / 2..SIDE as usize).step_by(STEP) {
            let at = (x as f32, y as f32);
            press(&ui, at);
            // The first press on a greyed key that repeats redraws it as it was.
            let painted = screen.frame(SEEN);
            let lit = painted.filter(|_| screen.pixels != rest);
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
                    assert!(
                        KEYBOARDS.contains(&name)
                            || SETTLING.contains(&name)
                            || slides_out(&ui, &mut screen, name, at),
                        "{name} {at:?}: still lit with the finger out of it"
                    );
                }
            }
            assert!(screen.pixels == rest, "{name} {at:?}: not back at rest");
        }
    }
    found
}

/// One screen in four, from the `part`th.
fn every_key_and_row_shows_a_press(part: usize) {
    let mut wrong = Vec::new();
    for &(name, expected) in SCREENS.iter().skip(part).step_by(4) {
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

#[test]
fn every_key_and_row_of_every_screen_shows_a_press_1() {
    every_key_and_row_shows_a_press(0);
}

#[test]
fn every_key_and_row_of_every_screen_shows_a_press_2() {
    every_key_and_row_shows_a_press(1);
}

#[test]
fn every_key_and_row_of_every_screen_shows_a_press_3() {
    every_key_and_row_shows_a_press(2);
}

#[test]
fn every_key_and_row_of_every_screen_shows_a_press_4() {
    every_key_and_row_shows_a_press(3);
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
fn a_key_of_a_page_that_slides_waits_to_know_a_press_from_a_slide() {
    let (ui, mut screen) = shown(PLAY.0);
    let rest = screen.pixels.clone();
    press(&ui, PLAY.1);
    for wait in [0, 50, 49] {
        screen.frame(Duration::from_millis(wait));
        assert!(screen.pixels == rest, "lit too soon");
    }
    screen.frame(Duration::from_millis(1));
    screen.frame(Duration::ZERO);
    assert!(screen.pixels != rest, "not lit");
}

/// Every frame of a slide of the page from `at`, the last ones with the finger lifted.
fn page_slide(name: &str, at: (f32, f32), dx: f32) -> Vec<Vec<slint::Rgb8Pixel>> {
    let (ui, _model, _sink) = alarms_with_sink(name);
    wire_hold(&ui, Rc::new(|| Duration::ZERO));
    let mut screen = settled(&ui);
    let mut frames = vec![screen.pixels.clone()];
    press(&ui, at);
    screen.frame(Duration::ZERO);
    frames.push(screen.pixels.clone());
    for step in 1..=5_u8 {
        move_to(&ui, (at.0 + dx * f32::from(step) / 5.0, at.1));
        screen.frame(Duration::from_millis(16));
        frames.push(screen.pixels.clone());
    }
    release(&ui, (at.0 + dx, at.1));
    for _ in 0..12 {
        screen.frame(Duration::from_millis(40));
        frames.push(screen.pixels.clone());
    }
    frames
}

#[test]
fn a_page_slide_that_starts_on_a_key_never_lights_it() {
    const PLAIN: (f32, f32) = (360.0, 250.0);
    for (name, key, dx) in [
        (PLAY.0, PLAY.1, 200.0),
        ("clock-day", (540.0, 540.0), -200.0),
        ("clock-snooze", (540.0, 540.0), -200.0),
    ] {
        let frames = page_slide(name, key, dx);
        assert!(frames.first() != frames.last(), "{name}: did not slide");
        assert!(frames == page_slide(name, PLAIN, dx), "{name}: lit");

        // A finger that rests first lights the key, until the slide starts.
        let (ui, mut screen) = shown(name);
        wire_hold(&ui, Rc::new(|| Duration::ZERO));
        press(&ui, key);
        screen.frame(SEEN);
        // What a hold fills starts at the first frame of the press.
        screen.frame(SEEN);
        assert!(screen.pixels != frames[0], "{name}: not lit");
        for step in 1..=5_u8 {
            move_to(&ui, (key.0 + dx * f32::from(step) / 5.0, key.1));
            screen.frame(Duration::from_millis(16));
        }
        rest_again(&mut screen);
        assert!(screen.pixels == frames[0], "{name}: still lit");
    }
}

/// The volume keys of an alarm.
const MORE: (f32, f32) = (504.0, 386.0);
const LESS: (f32, f32) = (216.0, 386.0);

/// What is drawn around the middle of a key, clear of the value it changes.
pub(super) fn around(screen: &Partial, (x, y): (f32, f32)) -> Vec<slint::Rgb8Pixel> {
    let (x, y) = (x as usize, y as usize);
    let rows = screen
        .pixels
        .chunks(screen.pixels.len() / SIDE as usize)
        .skip(y - 30)
        .take(60);
    rows.flat_map(|row| row[x - 40..x + 40].to_vec()).collect()
}

/// The keys do not go under 10 %: a lower value is another controller's.
fn volume_at(percent: i32) -> (AppWindow, Partial) {
    let scene = if percent < 10 {
        "alarm-volume-under-min"
    } else {
        "alarm-volume-own"
    };
    let (ui, model, _sink) = alarms_with_sink(scene);
    let shown = ui.get_alarm_volume().percent as i32;
    model.borrow_mut().volume_step(percent - shown);
    show_volume(&ui, &model.borrow(), Duration::ZERO);
    assert_eq!(ui.get_alarm_volume().percent as i32, percent);
    let screen = settled(&ui);
    (ui, screen)
}

#[test]
fn a_press_that_reaches_the_limit_is_seen_as_long_as_any_other() {
    for (key, near, limit) in [(MORE, 98, 100), (LESS, 12, 10)] {
        let dimmed = around(&volume_at(limit).1, key);
        let (ui, mut screen) = volume_at(near);
        let rest = around(&screen, key);
        press(&ui, key);
        release(&ui, key);
        screen.frame(Duration::ZERO);
        assert_eq!(ui.get_alarm_volume().percent as i32, limit);
        let lit = around(&screen, key);
        assert!(lit != rest && lit != dimmed, "{near}");
        screen.frame(Duration::from_millis(119));
        assert!(around(&screen, key) == lit, "{near}: gone too soon");
        rest_again(&mut screen);
        assert!(around(&screen, key) == dimmed, "{near}");
    }
}

#[test]
fn a_key_held_to_the_limit_stays_lit_until_the_finger_leaves() {
    let dimmed = around(&volume_at(100).1, MORE);
    let (ui, mut screen) = volume_at(60);
    press(&ui, MORE);
    screen.frame(Duration::ZERO);
    let lit = around(&screen, MORE);
    let mut past = 0;
    for _ in 0..100 {
        screen.frame(Duration::from_millis(50));
        let percent = ui.get_alarm_volume().percent;
        assert!(around(&screen, MORE) == lit, "{percent}");
        past += u32::from(percent as i32 == 100);
    }
    assert!(past > 10, "the limit was not reached");
    release(&ui, MORE);
    rest_again(&mut screen);
    assert!(around(&screen, MORE) == dimmed);
}

#[test]
fn a_press_on_a_key_already_at_its_limit_shows_nothing() {
    for (key, limit) in [(MORE, 100), (LESS, 10), (LESS, 6)] {
        let (ui, mut screen) = volume_at(limit);
        let rest = screen.pixels.clone();
        press(&ui, key);
        for by in [0, 50, 200] {
            screen.frame(Duration::from_millis(by));
            assert!(screen.pixels == rest, "{limit}");
        }
        release(&ui, key);
        screen.frame(Duration::ZERO);
        assert!(screen.pixels == rest, "{limit}");
    }
}

#[test]
fn a_time_key_stays_lit_while_the_time_runs() {
    const HOUR_UP: (f32, f32) = (201.0, 130.0);
    let (ui, _model, _sink) = alarms_with_sink("alarm-edit");
    let mut screen = settled(&ui);
    let rest = screen.pixels.clone();
    let key = around(&screen, HOUR_UP);
    press(&ui, HOUR_UP);
    screen.frame(Duration::ZERO);
    let lit = around(&screen, HOUR_UP);
    assert!(lit != key);
    for _ in 0..60 {
        screen.frame(Duration::from_millis(50));
        assert!(around(&screen, HOUR_UP) == lit);
    }
    release(&ui, HOUR_UP);
    rest_again(&mut screen);
    assert!(around(&screen, HOUR_UP) == key);
    assert!(screen.pixels != rest, "the hour did not move");
}

#[test]
fn a_held_key_stays_lit() {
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
    /// Across the first row above its text: its fill, then the delete key.
    fn band(pixels: &[slint::Rgb8Pixel]) -> &[slint::Rgb8Pixel] {
        &pixels[110 * SIDE as usize..111 * SIDE as usize]
    }
    let swiped = shown("alarms-swipe").1.pixels;
    for rests in [false, true] {
        let (ui, _model, _sink) = alarms_with_sink("alarms");
        let mut screen = settled(&ui);
        let plain = [band(&screen.pixels), band(&swiped)].concat();
        let unlit = |screen: &Partial| band(&screen.pixels).iter().all(|c| plain.contains(c));
        press(&ui, (400.0, 160.0));
        screen.frame(Duration::ZERO);
        assert!(unlit(&screen), "lit at once");
        if rests {
            screen.frame(SEEN);
            assert!(!unlit(&screen), "the row did not light");
            // The state goes out within its fade once the swipe has started.
            move_to(&ui, (370.0, 160.0));
            screen.frame(Duration::ZERO);
            screen.frame(Duration::from_millis(160));
        }
        for x in [360.0, 330.0, 300.0, 250.0, 200.0] {
            move_to(&ui, (x, 160.0));
            screen.frame(Duration::from_millis(16));
            assert!(unlit(&screen), "{x}");
        }
        release(&ui, (200.0, 160.0));
        for _ in 0..20 {
            screen.frame(Duration::from_millis(16));
            assert!(unlit(&screen), "lifted");
        }
        rest_again(&mut screen);
        assert!(screen.pixels == swiped);
        assert_eq!(screen.frame(GONE), None);
    }
}

#[test]
fn the_plate_of_a_grid_cell_goes_around_its_cover_and_title() {
    // Of the 720 square: the cover, from one cell to the next, and the edge of the plate.
    const COVER: usize = 208;
    const PITCH: (usize, usize) = (232, 320);
    const EDGE: usize = 8;
    // From the top of the cover to the bottom of the subtitle, on one line and on two.
    for (name, column, row, height) in [
        ("browse-albums-grid", 0, 0, 214 + 34 + 34),
        ("browse-albums-grid", 2, 1, 214 + 34 + 34),
        ("browse-grid-long", 0, 0, 214 + 60 + 34),
        ("browse-grid-long", 0, 1, 214 + 60 + 34),
    ] {
        let (ui, mut screen) = shown(name);
        let rest = screen.pixels.clone();
        let (left, top) = (24 + column * PITCH.0, 100 + row * PITCH.1);
        press(&ui, ((left + COVER / 2) as f32, (top + COVER / 2) as f32));
        screen.frame(SEEN);
        let changed: Vec<_> = (0..rest.len())
            .filter(|&i| screen.pixels[i] != rest[i])
            .map(|i| (i % SIDE as usize, i / SIDE as usize))
            .collect();
        let columns = changed.iter().map(|p| p.0);
        let rows = changed.iter().map(|p| p.1);
        assert_eq!(columns.clone().min(), Some(left - EDGE), "{name}");
        assert_eq!(columns.max(), Some(left + COVER + EDGE - 1), "{name}");
        assert_eq!(rows.clone().min(), Some(top - EDGE), "{name}");
        let bottom = (top + height + EDGE - 1).min(SIDE as usize - 1);
        let drawn = rows.max().unwrap();
        assert!(drawn.abs_diff(bottom) <= 2, "{name}: {drawn}, not {bottom}");
        assert!(drawn < top + PITCH.1, "{name}: over the next cover");
    }
}

/// Components whose one touch area is not a key, or is the pressed state itself.
const NOT_KEYS: &[(&str, &str)] = &[
    ("KeyArea", "the pressed state every key is made with"),
    (
        "DragWatch",
        "follows a swipe, the keys under it show the press",
    ),
    ("Shield", "swallows the touches of a page that slides"),
    ("Barrier", "swallows the touches meant for what it covers"),
    ("WakeArea", "a touch anywhere wakes the night screen"),
    ("Veil", "a touch anywhere beside a sheet closes it"),
    ("ActivityArea", "only tells that the screen was touched"),
    (
        "WheelArea",
        "a number turned by dragging, it moves under the finger",
    ),
    (
        "SliderArea",
        "a level, not a key: its handle moves under the finger",
    ),
    (
        "NearArea",
        "only tells that a finger is on a list, its rows are keys",
    ),
    (
        "GripArea",
        "only tells that a hand has the list, its rows are keys",
    ),
    ("Banner", "swallows the touches meant for what it covers"),
    (
        "SeekBar",
        "a position, not a key: the bar moves once the server has moved the track",
    ),
];

#[test]
fn a_touch_area_outside_the_shared_components_is_refused() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");
    let mut wrong = Vec::new();
    let mut exempted = vec![0; NOT_KEYS.len()];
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
            let areas = code.matches("TouchArea").count();
            let known = NOT_KEYS.iter().position(|(n, _)| *n == component);
            match known.filter(|_| file == "components.slint") {
                Some(known) => exempted[known] += areas,
                None if areas > 0 => wrong.push(format!("{file}:{} in {component}", number + 1)),
                None => {}
            }
        }
    }
    for ((name, _), areas) in NOT_KEYS.iter().zip(exempted) {
        if areas != 1 {
            wrong.push(format!("{areas} in {name}, 1 expected"));
        }
    }
    assert!(
        wrong.is_empty(),
        "use Tap, RepeatTap or DragTap, or name the component in NOT_KEYS: {wrong:?}"
    );
}

#[test]
fn a_pressed_capture_leaves_nothing_to_the_next_one() {
    let ui = offscreen_window().unwrap();
    let mut wrong = Vec::new();
    let (w, h) = SIZES[0];
    for mut scene in scenes::all() {
        let Some(finger) = scene.finger.take() else {
            continue;
        };
        let rest = capture_scene(&ui, &scene, w, h).unwrap();
        scene.finger = Some(finger);
        let pressed = capture_scene(&ui, &scene, w, h).unwrap();
        let again = capture_scene(&ui, &scene, w, h).unwrap();
        scene.finger = None;
        let after = capture_scene(&ui, &scene, w, h).unwrap();
        if pressed.pixels != again.pixels {
            wrong.push(format!("{}: pressed again", scene.name));
        }
        if rest.pixels != after.pixels {
            wrong.push(format!("{}: at rest", scene.name));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn every_pressed_capture_shows_something_under_the_finger() {
    let ui = offscreen_window().unwrap();
    let mut wrong = Vec::new();
    for mut scene in scenes::all() {
        let Some(finger) = scene.finger.take() else {
            continue;
        };
        for (w, h) in scene.sizes() {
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
