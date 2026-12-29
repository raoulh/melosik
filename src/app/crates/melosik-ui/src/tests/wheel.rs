//! The wheel of a mouse over what covers a page, and over the pages it changes the volume on.

use super::slide::{later, rest};
use super::*;
use slint::platform::WindowEvent;
use std::cell::Cell;

const SIZES: [(u32, u32); 3] = [(720, 720), (1280, 800), (800, 480)];
const SECOND: Duration = Duration::from_secs(1);

/// One step of the wheel, at parts of the window.
fn wheel(ui: &AppWindow, (across, down): (f32, f32), delta_y: f32) {
    let size = ui.window().size();
    let (width, height) = (size.width as f32, size.height as f32);
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: slint::LogicalPosition::new(width * across, height * down),
        delta_x: 0.0,
        delta_y,
    });
}

/// How many times the wheel reached the volume.
fn volume(ui: &AppWindow) -> Rc<Cell<u32>> {
    let turns = Rc::new(Cell::new(0));
    let seen = turns.clone();
    ui.on_wheel(move |_| seen.set(seen.get() + 1));
    turns
}

fn over_browse(size: (u32, u32)) -> (AppWindow, Rc<Cell<u32>>, Rc<Cell<u32>>) {
    let ui = offscreen_window().unwrap();
    show_scene(&ui, &scene_named("browse-albums-list"), size.0, size.1).unwrap();
    rest(&ui);
    let turns = volume(&ui);
    let moves = Rc::new(Cell::new(0));
    let seen = moves.clone();
    ui.on_browse_scrolled(move |_, _| seen.set(seen.get() + 1));
    (ui, moves, turns)
}

type Cover = (&'static str, fn(&AppWindow));

const COVERS: &[Cover] = &[
    ("menu", |ui| ui.set_menu_open(true)),
    ("sheet", |ui| ui.set_sheet_open(true)),
    ("modes", |ui| {
        let mut sheet = ui.get_sheet();
        sheet.modes = true;
        ui.set_sheet(sheet);
        ui.set_sheet_open(true);
    }),
    ("confirm", |ui| {
        let mut confirm = ui.get_confirm();
        confirm.open = true;
        ui.set_confirm(confirm);
    }),
    ("queue confirm", |ui| {
        let mut confirm = ui.get_queue_confirm();
        confirm.open = true;
        ui.set_queue_confirm(confirm);
    }),
    ("playlist confirm", |ui| {
        let mut confirm = ui.get_playlist_confirm();
        confirm.open = true;
        ui.set_playlist_confirm(confirm);
    }),
    ("keyboard", |ui| {
        ui.set_keyboard_page(ui.get_page());
        let mut keyboard = ui.get_keyboard();
        keyboard.open = true;
        ui.set_keyboard(keyboard);
    }),
    ("editor", |ui| {
        let mut editor = ui.get_editor();
        editor.open = true;
        ui.set_editor(editor);
    }),
    ("ringing", |ui| ui.set_ringing(true)),
];

const PLACES: [(f32, f32); 7] = [
    (0.5, 0.5),
    (0.1, 0.3),
    (0.9, 0.3),
    (0.5, 0.2),
    (0.1, 0.9),
    (0.5, 0.9),
    (0.9, 0.9),
];

#[test]
fn the_wheel_scrolls_nothing_behind_what_covers_it() {
    for size in SIZES {
        let (ui, moves, _) = over_browse(size);
        wheel(&ui, (0.5, 0.5), -120.0);
        later(&ui, SECOND);
        assert!(moves.get() > 0, "{size:?}: the list alone");

        for (name, open) in COVERS {
            let (ui, moves, turns) = over_browse(size);
            open(&ui);
            rest(&ui);
            moves.set(0);
            for place in PLACES {
                // More than once: a list at its end lets the wheel through after a while.
                for _ in 0..3 {
                    wheel(&ui, place, -120.0);
                    later(&ui, SECOND);
                }
                let seen = (moves.get(), turns.get());
                assert_eq!(seen, (0, 0), "{name} {size:?} {place:?}");
            }
        }
    }
}

/// The page can still be seen around a dialog and above a sheet.
#[test]
fn the_wheel_changes_nothing_on_screen_over_a_dialog_nor_a_short_sheet() {
    for name in [
        "delete",
        "night-sheet",
        "queue-clear",
        "playlist-replace",
        "playback-sheet",
    ] {
        let (ui, _, _) = alarms_with_sink(name);
        let turns = volume(&ui);
        let before = rest(&ui);
        for place in PLACES {
            wheel(&ui, place, -120.0);
            assert!(later(&ui, SECOND) == before, "{name} {place:?}");
        }
        assert_eq!(turns.get(), 0, "{name}");
    }
}

#[test]
fn the_list_of_a_sheet_still_takes_the_wheel() {
    for size in SIZES {
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene_named("album-menu-many"), size.0, size.1).unwrap();
        let before = rest(&ui);
        // On a wide sheet the rows are on its right.
        wheel(&ui, (0.8, 0.8), -120.0);
        assert!(later(&ui, SECOND) != before, "{size:?}");
    }
}

/// Whether the wheel changes the volume in the middle of each page.
const PAGES: &[(&str, bool)] = &[
    ("clock-day", true),
    ("now-playing", true),
    ("now-radio", true),
    ("night-amber", true),
    ("off-day", true),
    ("off-night-amber", true),
    ("idle", true),
    ("brightness", true),
    ("night-page", true),
    ("about", true),
    ("set-clock", true),
    ("network-forget", true),
    ("settings", false),
    ("browse-albums-list", false),
    ("browse-albums-grid", false),
    ("queue", false),
    ("alarms-six", false),
    ("cities-america", false),
    ("menu", false),
    ("ringing", false),
    ("alarm-edit", false),
    ("search-keyboard", false),
];

#[test]
fn the_wheel_changes_the_volume_on_the_pages_that_do_not_scroll() {
    let heard = PAGES.iter().map(|(name, _)| {
        let (ui, _, _) = alarms_with_sink(name);
        let turns = volume(&ui);
        wheel(&ui, (0.5, 0.5), -120.0);
        later(&ui, SECOND);
        (*name, turns.get() == 1)
    });
    assert_eq!(heard.collect::<Vec<_>>(), PAGES);
}
