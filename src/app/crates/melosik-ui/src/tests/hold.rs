//! The long press and the menu it opens, under a real finger on a clock the test moves.

use super::press::{GONE, SEEN, move_to, rest_again, shown};
use super::*;
use crate::hold::{HOLD, wire_hold};
use render::{Area, Partial};
use slint::platform::duration_until_next_timer_update;
use std::cell::Cell;

const LIST: &str = "browse-albums-list";
const GRID: &str = "browse-albums-grid";
const PLAYING: &str = "now-playing";
/// The third row, its menu key, and the second cover of the grid.
const ROW: (f32, f32) = (300.0, 354.0);
const DOTS: (f32, f32) = (672.0, 354.0);
const CELL: (f32, f32) = (360.0, 200.0);
const BLOCK: (f32, f32) = (360.0, 250.0);
const FRAME: Duration = Duration::from_millis(10);

struct Finger {
    ui: AppWindow,
    screen: Partial,
    now: Rc<Cell<Duration>>,
    /// The rows opened, then the items whose menu was asked; -1 for the track that plays.
    opened: Rc<RefCell<Vec<i32>>>,
    menus: Rc<RefCell<Vec<i32>>>,
}

impl Finger {
    fn on(name: &str) -> Self {
        let (ui, screen) = shown(name);
        let now = Rc::new(Cell::new(Duration::from_secs(1)));
        let clock = now.clone();
        wire_hold(&ui, Rc::new(move || clock.get()));
        let (opened, menus) = (Rc::<RefCell<Vec<i32>>>::default(), Rc::default());
        let list = opened.clone();
        ui.on_browse_open(move |i| list.borrow_mut().push(i));
        let list: Rc<RefCell<Vec<i32>>> = menus;
        let (menus, playing) = (list.clone(), list.clone());
        ui.on_browse_item_menu(move |i| list.borrow_mut().push(i));
        ui.on_now_menu(move || playing.borrow_mut().push(-1));
        Self {
            ui,
            screen,
            now,
            opened,
            menus,
        }
    }

    /// Frame by frame, as the screen draws while the finger stays.
    fn wait(&mut self, time: Duration) {
        let end = self.now.get() + time;
        while self.now.get() < end {
            self.now.set(self.now.get() + FRAME);
            self.screen.frame(FRAME);
        }
    }

    fn press(&mut self, at: (f32, f32)) {
        press(&self.ui, at);
        self.screen.frame(Duration::ZERO);
    }

    fn drag(&mut self, from: (f32, f32), (dx, dy): (f32, f32)) {
        for step in 1..=5_u8 {
            let part = f32::from(step) / 5.0;
            move_to(&self.ui, (from.0 + dx * part, from.1 + dy * part));
            self.wait(FRAME);
        }
    }

    fn release(&mut self, at: (f32, f32)) {
        release(&self.ui, at);
        self.wait(GONE);
    }

    fn opened(&self) -> Vec<i32> {
        self.opened.borrow().clone()
    }

    fn menus(&self) -> Vec<i32> {
        self.menus.borrow().clone()
    }
}

#[test]
fn a_tap_opens_the_row_and_its_menu_key_the_menu() {
    let mut finger = Finger::on(LIST);
    finger.press(ROW);
    finger.release(ROW);
    assert_eq!((finger.opened(), finger.menus()), (vec![2], vec![]));
    finger.press(DOTS);
    finger.release(DOTS);
    assert_eq!((finger.opened(), finger.menus()), (vec![2], vec![2]));
}

#[test]
fn a_hold_opens_the_menu_once_and_lifting_the_finger_runs_nothing() {
    for (name, at, item) in [(LIST, ROW, 2), (GRID, CELL, 1), (PLAYING, BLOCK, -1)] {
        let mut finger = Finger::on(name);
        finger.press(at);
        finger.wait(HOLD - FRAME);
        assert_eq!(finger.menus(), [], "{name}: too soon");
        // The timer of the hold starts one frame after the press.
        finger.wait(FRAME * 3);
        assert_eq!(finger.menus(), [item], "{name}: the finger is still down");
        finger.wait(HOLD * 3);
        finger.release(at);
        assert_eq!(finger.menus(), [item], "{name}");
        assert_eq!(finger.opened(), [], "{name}");

        // The next tap is a tap.
        finger.press(at);
        finger.release(at);
        assert_eq!(finger.menus(), [item], "{name}");
        let opened = if item < 0 { vec![] } else { vec![item] };
        assert_eq!(finger.opened(), opened, "{name}");
    }
}

#[test]
fn a_finger_that_moves_gives_the_hold_up() {
    for (name, at, by) in [
        (LIST, ROW, (0.0, -60.0)),
        (GRID, CELL, (0.0, -60.0)),
        (PLAYING, BLOCK, (0.0, 40.0)),
        (PLAYING, BLOCK, (60.0, 0.0)),
    ] {
        let mut finger = Finger::on(name);
        finger.press(at);
        finger.wait(SEEN);
        finger.drag(at, by);
        finger.wait(HOLD * 3);
        finger.release((at.0 + by.0, at.1 + by.1));
        assert_eq!(finger.menus(), [], "{name} {by:?}");
        assert_eq!(finger.opened(), [], "{name} {by:?}");
    }
}

#[test]
fn a_scroll_that_starts_on_the_menu_key_opens_nothing() {
    let mut finger = Finger::on(LIST);
    let rest = finger.screen.pixels.clone();
    finger.press(DOTS);
    finger.drag(DOTS, (0.0, -80.0));
    finger.wait(HOLD * 2);
    finger.release((DOTS.0, DOTS.1 - 80.0));
    assert!(finger.screen.pixels != rest, "the list did not scroll");
    assert_eq!((finger.opened(), finger.menus()), (vec![], vec![]));
}

#[test]
fn a_held_row_that_leaves_the_screen_opens_nothing() {
    for leaves in [
        (|ui| ui.set_browse_rows(slint::ModelRc::default())) as fn(&AppWindow),
        |ui| ui.set_page(Page::Clock),
    ] {
        let mut finger = Finger::on(LIST);
        finger.press(ROW);
        finger.wait(SEEN);
        leaves(&finger.ui);
        finger.wait(HOLD * 3);
        finger.release(ROW);
        assert_eq!((finger.opened(), finger.menus()), (vec![], vec![]));
    }
}

/// Lights and answers a tap only: an item without a menu, or a page that picks a source.
#[test]
fn a_row_without_a_menu_is_never_held() {
    for (name, at) in [("browse", ROW), ("pick-favorites", (360.0, 459.0))] {
        let mut finger = Finger::on(name);
        let rest = finger.screen.pixels.clone();
        finger.press(at);
        finger.wait(HOLD * 3);
        assert!(finger.screen.pixels != rest, "{name}: no row there");
        finger.release(at);
        assert_eq!(finger.menus(), [], "{name}");
    }
}

#[test]
fn a_hold_runs_no_timer_without_a_finger() {
    let mut finger = Finger::on(LIST);
    assert_eq!(duration_until_next_timer_update(), None, "at rest");
    finger.press(ROW);
    finger.wait(SEEN);
    assert!(duration_until_next_timer_update().is_some(), "held");
    finger.wait(HOLD);
    finger.release(ROW);
    rest_again(&mut finger.screen);
    assert_eq!(finger.menus(), [2]);
    assert_eq!(duration_until_next_timer_update(), None, "lifted");
}

/// The menu opens under the finger: what it does next belongs to neither page nor sheet.
#[test]
fn a_finger_that_moves_after_the_hold_does_not_slide_the_page() {
    let mut finger = Finger::on(PLAYING);
    let ui = finger.ui.as_weak();
    finger
        .ui
        .on_now_menu(move || ui.unwrap().set_sheet_open(true));
    let changed = Rc::new(Cell::new(0));
    let count = changed.clone();
    finger
        .ui
        .on_page_changed(move || count.set(count.get() + 1));
    finger.press(BLOCK);
    finger.wait(HOLD + SEEN);
    assert!(finger.ui.get_sheet_open());
    finger.drag(BLOCK, (300.0, 0.0));
    finger.release((BLOCK.0 + 300.0, BLOCK.1));
    assert_eq!(changed.get(), 0);
    assert!(finger.ui.get_page() == Page::NowPlaying);
    assert!(finger.ui.get_sheet_open());
}

/// The top of the sheet of a short menu: 272 of header and keys, one row of 88 and 8 under it.
const SHORT_TOP: i32 = 720 - 368;

/// The areas painted from `open` on, first frame apart: that one paints or clears the veil.
fn slide(ui: &AppWindow, screen: &mut Partial, open: bool) -> (Area, Vec<Area>) {
    ui.set_sheet_open(open);
    let step = Duration::from_millis(16);
    let first = screen.frame(step).expect("a frame");
    let frames = (0..20).filter_map(|_| screen.frame(step)).collect();
    (first, frames)
}

#[test]
fn a_sheet_that_slides_redraws_its_own_area() {
    let (ui, mut screen) = shown("album-menu");
    ui.set_sheet_open(false);
    rest_again(&mut screen);
    let (veil, frames) = slide(&ui, &mut screen, true);
    assert_eq!((veil.width, veil.height), (720, 720), "the veil, once");
    assert!(frames.len() > 10, "{} frames", frames.len());
    for area in &frames {
        assert!(area.y >= SHORT_TOP, "{area:?}");
    }
    let open = screen.pixels.clone();
    rest_again(&mut screen);
    assert!(screen.pixels == open, "still moving");
    assert!(screen.frame(SEEN).is_none(), "redrawn at rest");

    let (_, frames) = slide(&ui, &mut screen, false);
    let (last, slid) = frames.split_last().expect("frames");
    assert!(slid.iter().all(|a| a.y >= SHORT_TOP), "{slid:?}");
    assert_eq!((last.width, last.height), (720, 720), "the veil goes, once");
}

/// A menu key of the list, dimmed above the sheet.
const DOTS_ON_VEIL: (f32, f32) = (672.0, 254.0);

#[test]
fn the_page_under_a_sheet_takes_no_touch_and_its_veil_closes_it() {
    let (ui, mut screen) = shown("album-menu");
    let taps = Rc::new(RefCell::new(Vec::new()));
    let said = |what: &'static str| {
        let taps = taps.clone();
        move || taps.borrow_mut().push(what)
    };
    ui.on_sheet_close(said("close"));
    let key = said("key");
    ui.on_sheet_key(move |_| key());
    let row = said("row");
    ui.on_sheet_row(move |_| row());
    let page = said("page");
    ui.on_browse_open(move |_| page());
    let page = said("page");
    ui.on_browse_item_menu(move |_| page());
    for (at, what) in [
        ((300.0, 250.0), Some("close")),
        (DOTS_ON_VEIL, Some("close")),
        // Its title, then its close key, a key and the row.
        ((300.0, 412.0), None),
        ((660.0, 412.0), Some("close")),
        ((360.0, 540.0), Some("key")),
        ((300.0, 668.0), Some("row")),
    ] {
        press(&ui, at);
        screen.frame(SEEN);
        release(&ui, at);
        rest_again(&mut screen);
        let expected: Vec<&str> = what.into_iter().collect();
        assert_eq!(taps.take(), expected, "{at:?}");
    }
}

#[test]
fn an_alarm_or_the_night_closes_the_sheet() {
    for act in [
        (|ui| ui.set_ringing(true)) as fn(&AppWindow),
        |ui| {
            ui.set_asleep(true);
            ui.set_at_rest(true);
        },
        |ui| ui.set_page(Page::Clock),
    ] {
        let (ui, mut screen) = shown("album-menu");
        let closed = Rc::new(Cell::new(false));
        let seen = closed.clone();
        ui.on_sheet_close(move || seen.set(true));
        act(&ui);
        rest_again(&mut screen);
        assert!(closed.get());
    }
}

/// On a low screen the page is a centered square: the keys stay whole and the entries scroll.
#[test]
fn a_low_screen_keeps_the_keys_and_scrolls_the_entries() {
    for (width, height) in [(1280_u32, 400_u32), (800, 480)] {
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene_named("album-menu-many"), width, height).unwrap();
        let mut screen = Partial::new(&ui, width, height);
        rest_again(&mut screen);
        let side = height as f32;
        let left = (width as f32 - side) / 2.0;
        let at = |x: f32, y: f32| (left + x * side / 720.0, y * side / 720.0);
        let keys = Rc::new(RefCell::new(Vec::new()));
        let seen = keys.clone();
        ui.on_sheet_key(move |i| seen.borrow_mut().push(i));
        let rows = Rc::new(RefCell::new(Vec::new()));
        let seen = rows.clone();
        ui.on_sheet_row(move |i| seen.borrow_mut().push(i));
        let tap_at = |screen: &mut Partial, at: (f32, f32)| {
            press(&ui, at);
            screen.frame(SEEN);
            release(&ui, at);
            rest_again(screen);
        };
        for x in [128.0, 360.0, 592.0] {
            tap_at(&mut screen, at(x, 284.0));
        }
        assert_eq!(keys.take(), [0, 1, 2]);
        tap_at(&mut screen, at(300.0, 412.0));
        press(&ui, at(300.0, 680.0));
        for y in [640.0, 560.0, 400.0, 200.0, 20.0] {
            move_to(&ui, at(300.0, y));
            screen.frame(Duration::from_millis(16));
        }
        release(&ui, at(300.0, 20.0));
        rest_again(&mut screen);
        rest_again(&mut screen);
        // The last row ends 8 above the edge.
        tap_at(&mut screen, at(300.0, 668.0));
        assert_eq!(rows.take(), [0, 6], "{width}x{height}");
        tap_at(&mut screen, at(360.0, 284.0));
        assert_eq!(keys.take(), [1], "the keys stay");
    }
}

/// A menu of any length, and the entries the screen asked it for.
struct Entries {
    count: usize,
    asked: Rc<RefCell<std::collections::BTreeSet<usize>>>,
}

impl slint::Model for Entries {
    type Data = SheetChoice;

    fn row_count(&self) -> usize {
        self.count
    }

    fn row_data(&self, row: usize) -> Option<SheetChoice> {
        self.asked.borrow_mut().insert(row);
        (row < self.count).then(|| SheetChoice {
            text: format!("Entry {row}").into(),
            ..SheetChoice::default()
        })
    }

    fn model_tracker(&self) -> &dyn slint::ModelTracker {
        &()
    }
}

#[test]
fn a_long_menu_makes_the_entries_in_view_and_taps_the_right_one() {
    let (ui, mut screen) = shown("album-menu-many");
    let asked = Rc::<RefCell<std::collections::BTreeSet<usize>>>::default();
    let entries = Entries {
        count: 100,
        asked: asked.clone(),
    };
    ui.set_sheet_rows(slint::ModelRc::new(entries));
    rest_again(&mut screen);
    let first = asked.take();
    assert!((4..=6).contains(&first.len()), "{first:?}");

    let taps = Rc::new(RefCell::new(Vec::new()));
    let seen = taps.clone();
    ui.on_sheet_row(move |i| seen.borrow_mut().push(i));
    // The entries start at 368, one every 88.
    let mut scrolled = 0.0;
    for by in [30.0, 88.0, 250.0, 1000.0, 5000.0, -700.0, -88.0] {
        ui.window()
            .dispatch_event(slint::platform::WindowEvent::PointerScrolled {
                position: slint::LogicalPosition::new(300.0, 500.0),
                delta_x: 0.0,
                delta_y: -by,
            });
        rest_again(&mut screen);
        scrolled += by;
        for y in [390.0, 500.0, 700.0] {
            press(&ui, (300.0, y));
            screen.frame(SEEN);
            release(&ui, (300.0, y));
            rest_again(&mut screen);
            let index = ((y - 368.0 + scrolled) / 88.0) as i32;
            assert_eq!(taps.take(), [index], "{y} once scrolled by {scrolled}");
        }
    }
}
