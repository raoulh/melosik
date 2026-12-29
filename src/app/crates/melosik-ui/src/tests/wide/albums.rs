//! The wide grid of Browse and the list opened beside its fixed column: what each of their places
//! takes, what scrolls, and the room their words have.

use super::playing::holds;
use super::*;
use crate::hold::{HOLD, wire_hold};
use std::cell::Cell;

const GRID: &str = "browse-albums-grid";
const ALBUM: &str = "opened-album";
const PLAYLIST_GRID: &str = "opened-playlist-grid";

const COVER: f32 = 208.0;
const CELL_PITCH: f32 = 292.0;
const ROWS_X: f32 = 348.0;
const ROWS_Y: f32 = 207.0;
const ROW_PITCH: f32 = 103.0;
const FRAME: Duration = Duration::from_millis(20);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Did {
    Opened(i32),
    Menu(i32),
    Whole(ListAct),
}

/// What touches ask of the page from now on, in place of the scene.
fn told(screen: &Screen) -> Rc<RefCell<Vec<Did>>> {
    let told = Rc::<RefCell<Vec<Did>>>::default();
    let list = told.clone();
    screen
        .ui
        .on_browse_open(move |i| list.borrow_mut().push(Did::Opened(i)));
    let list = told.clone();
    screen
        .ui
        .on_browse_item_menu(move |i| list.borrow_mut().push(Did::Menu(i)));
    let list = told.clone();
    screen
        .ui
        .on_browse_whole(move |act| list.borrow_mut().push(Did::Whole(act)));
    told
}

/// How many covers a line of the whole grid holds: 208 each and 24 at least between them.
fn in_a_line(screen: &Screen) -> u8 {
    ((screen.width() - 48.0 + 24.0) / (COVER + 24.0)) as u8
}

/// The left edges of the covers of a line, spread from `left` to `right`.
fn columns(count: u8, left: f32, right: f32) -> Vec<f32> {
    let pitch = (right - left - COVER) / f32::from(count - 1);
    (0..count).map(|i| left + pitch * f32::from(i)).collect()
}

/// Taps both ends of each cover of the first two lines, then the gaps around it.
fn each_cover_answers(screen: &Screen, covers: &[f32], top: f32) {
    let told = told(screen);
    let mut item = 0;
    for y in [top, top + CELL_PITCH] {
        for x in covers {
            let what = format!("{:?} {x},{y}", screen.size);
            for at in [(x + 4.0, y + 4.0), (x + COVER - 4.0, y + COVER - 4.0)] {
                screen.tap(at);
                assert_eq!(told.take(), [Did::Opened(item)], "{what}");
            }
            for beside in [x - 6.0, x + COVER + 6.0] {
                screen.tap((beside, y + COVER / 2.0));
                assert_eq!(told.take(), [], "{what}: beside, at {beside}");
            }
            item += 1;
        }
    }
}

#[test]
fn each_cover_of_the_grid_answers_and_the_gaps_do_not() {
    for size in WIDE {
        let screen = Screen::named(GRID, size);
        let covers = columns(in_a_line(&screen), 24.0, screen.width() - 24.0);
        each_cover_answers(&screen, &covers, 100.0);
    }
}

#[test]
fn a_grid_beside_the_column_has_the_covers_that_fit() {
    for (size, count) in WIDE.into_iter().zip([4, 3, 3, 3]) {
        let screen = Screen::named(PLAYLIST_GRID, size);
        let covers = columns(count, ROWS_X, screen.width() - 24.0);
        each_cover_answers(&screen, &covers, ROWS_Y);
    }
}

#[test]
fn the_three_keys_of_an_album_answer_up_to_their_ends() {
    for size in WIDE {
        let screen = Screen::named(ALBUM, size);
        let told = told(&screen);
        let width = screen.width();
        for (left, right, top, bottom, act) in [
            (ROWS_X, width - 238.0, 96.0, 196.0, ListAct::Play),
            (width - 224.0, width - 136.0, 102.0, 190.0, ListAct::Shuffle),
            (width - 126.0, width - 38.0, 102.0, 190.0, ListAct::Add),
        ] {
            let what = format!("{size:?} {act:?}");
            for x in [left + 4.0, right - 4.0] {
                for y in [top + 4.0, bottom - 4.0] {
                    screen.tap((x, y));
                    assert_eq!(told.take(), [Did::Whole(act)], "{what} {x},{y}");
                }
            }
            for at in [
                (left - 4.0, 146.0),
                (right + 4.0, 146.0),
                (left + 44.0, top - 4.0),
                (left + 44.0, bottom + 4.0),
            ] {
                screen.tap(at);
                assert_eq!(told.take(), [], "{what}: beside, at {at:?}");
            }
        }
    }
}

#[test]
fn a_track_answers_at_both_ends_of_its_row() {
    for size in WIDE {
        let screen = Screen::named(ALBUM, size);
        let told = told(&screen);
        let right = screen.width() - 24.0;
        for row in 0..4_u8 {
            let y = ROWS_Y + ROW_PITCH * f32::from(row);
            let item = i32::from(row);
            let what = format!("{size:?} {row}");
            for at in [(ROWS_X + 4.0, y + 4.0), (right - 4.0, y + 96.0)] {
                screen.tap(at);
                assert_eq!(told.take(), [Did::Opened(item)], "{what} {at:?}");
            }
            for at in [
                (ROWS_X - 4.0, y + 50.0),
                (right + 4.0, y + 50.0),
                (ROWS_X + 200.0, y + 102.0),
            ] {
                screen.tap(at);
                assert_eq!(told.take(), [], "{what}: beside, at {at:?}");
            }
        }
    }
}

#[test]
fn a_hold_in_a_wide_list_tells_the_menu_once_and_opens_nothing() {
    for size in WIDE {
        for (name, at, item) in [
            // The last cover of a line, then one beside the column, then the end of a row.
            (GRID, (-60.0, 200.0), None),
            (PLAYLIST_GRID, (400.0, 300.0), Some(0)),
            ("opened-playlist", (400.0, ROWS_Y + 150.0), Some(1)),
            ("opened-playlist", (-160.0, ROWS_Y + 150.0), Some(1)),
        ] {
            let screen = Screen::named(name, size);
            let item = item.unwrap_or(i32::from(in_a_line(&screen)) - 1);
            let what = format!("{name} {size:?} {at:?}");
            // Whether an entry has a menu is up to the server; here each has one.
            let rows = screen.ui.get_browse_rows();
            for (i, row) in rows.iter().enumerate() {
                rows.set_row_data(i, BrowseRow { menu: true, ..row });
            }
            screen.rest();
            let now = Rc::new(Cell::new(Duration::from_secs(1)));
            let clock = now.clone();
            wire_hold(&screen.ui, Rc::new(move || clock.get()));
            let told = told(&screen);
            let x = if at.0 < 0.0 {
                screen.width() + at.0
            } else {
                at.0
            };
            let px = (x * screen.unit(), at.1 * screen.unit());
            let wait = |time: Duration| {
                let end = now.get() + time;
                while now.get() < end {
                    now.set(now.get() + FRAME);
                    screen.later(FRAME);
                }
            };
            press(&screen.ui, px);
            wait(HOLD / 2);
            assert_eq!(told.take(), [], "{what}: too soon");
            // A list that scrolls hands the press over a moment late.
            wait(HOLD);
            assert_eq!(told.take(), [Did::Menu(item)], "{what}");
            release(&screen.ui, px);
            wait(HOLD);
            assert_eq!(told.take(), [], "{what}: lifted");
        }
    }
}

/// Drags up from `x`, by half of the height of the window.
fn drag_up(screen: &Screen, x: f32) {
    let unit = screen.unit();
    let path = [(x, 600.0), (x, 240.0), (x, 240.0)].map(|(x, y)| (x * unit, y * unit));
    finger(&screen.ui, 100, &path);
    screen.later(Duration::from_secs(2));
}

#[test]
fn only_the_rows_of_an_opened_list_scroll() {
    for size in WIDE {
        for name in [ALBUM, "opened-playlist", PLAYLIST_GRID] {
            let screen = Screen::named(name, size);
            let told = told(&screen);
            let what = format!("{name} {size:?}");
            let before = screen.rest();
            drag_up(&screen, 170.0);
            assert!(screen.rest() == before, "{what}: from the column");
            for y in [120.0, 380.0, 430.0, 520.0, 570.0, 660.0] {
                screen.tap((170.0, y));
            }
            assert_eq!(told.take(), [], "{what}: the column");
            assert!(screen.rest() == before, "{what}: the column");
            drag_up(&screen, 600.0);
            assert_eq!(told.take(), [], "{what}: a drag");
            let [left, top, right, bottom] = changed(&screen, &before, &screen.rest());
            // A pressed cover grows by a few pixels: the list keeps that room around it.
            assert!(
                left >= ROWS_X - 8.0 && top >= ROWS_Y - 8.0,
                "{what}: {left},{top}"
            );
            assert!(right <= screen.width() && bottom > 700.0, "{what}");
        }
    }
}

/// The page under a sheet, from the moment it opens to the end of its way down.
#[test]
fn nothing_of_a_wide_page_answers_under_a_sheet() {
    for (size, name) in WIDE
        .into_iter()
        .flat_map(|size| [(size, "tile-menu"), (size, ALBUM)])
    {
        let menu = Screen::named("tile-menu", size).ui;
        let screen = Screen::named(name, size);
        screen.ui.set_sheet(menu.get_sheet());
        screen.ui.set_sheet_keys(menu.get_sheet_keys());
        screen.ui.set_sheet_rows(menu.get_sheet_rows());
        screen.ui.set_sheet_open(true);
        screen.rest();
        screen.ui.on_sheet_close(|| ());
        screen.ui.on_sheet_key(|_| ());
        screen.ui.on_sheet_row(|_| ());
        let told = told(&screen);
        let width = screen.width();
        let points: Vec<_> = if name == ALBUM {
            let keys = [400.0, width - 180.0, width - 82.0].map(|x| (x, 146.0));
            let rows = [250.0, 450.0, 660.0].map(|y| (width - 300.0, y));
            keys.into_iter().chain(rows).collect()
        } else {
            columns(in_a_line(&screen), 24.0, width - 24.0)
                .into_iter()
                .flat_map(|x| [200.0, 500.0].map(|y| (x + COVER / 2.0, y)))
                .collect()
        };
        let points = || points.iter().copied();
        points().for_each(|at| screen.tap(at));
        assert_eq!(told.take(), [], "{size:?} {name}: open");
        for at in points() {
            screen.ui.set_sheet_open(false);
            screen.rest();
            screen.ui.set_sheet_open(true);
            screen.later(Duration::from_millis(30));
            screen.tap(at);
            assert_eq!(told.take(), [], "{size:?} {name} {at:?}: on its way up");
        }
        for at in points() {
            screen.ui.set_sheet_open(true);
            screen.rest();
            screen.ui.set_sheet_open(false);
            screen.later(Duration::from_millis(30));
            screen.tap(at);
            assert_eq!(told.take(), [], "{size:?} {name} {at:?}: on its way down");
        }
        points().for_each(|at| screen.tap(at));
        assert_eq!(told.take().len(), points().count(), "{size:?} {name}: gone");
    }
}

/// Every text of the fixed column stays in it, in both languages and with the longest names.
#[test]
fn the_words_of_the_column_stay_in_it() {
    const TEXTS: [fn(&mut ListHead); 3] = [
        |head| head.name = "".into(),
        |head| head.artist = " ".into(),
        |head| head.count = "".into(),
    ];
    for size in WIDE {
        for (name, count_end) in [
            ("opened-album", 592.0),
            ("opened-album-fr", 592.0),
            ("opened-long", 592.0),
            ("opened-long-fr", 592.0),
            ("opened-counted", 592.0),
            ("opened-counted-fr", 592.0),
            ("opened-long-30", 628.0),
        ] {
            for ((clear, row), place) in TEXTS.into_iter().zip(["name", "artist", "count"]).zip([
                412.0..500.0,
                508.0..548.0,
                556.0..count_end,
            ]) {
                let screen = Screen::named(name, size);
                let found = screen.moved(|ui| {
                    let mut head = ui.get_browse_head();
                    clear(&mut head);
                    ui.set_browse_head(head);
                });
                let what = format!("{name} {size:?} {row}");
                let (x, y) = found.unwrap_or_else(|| panic!("{what}: not shown"));
                assert!(holds(&(24.0..324.0), &x), "{what}: {x:?}");
                assert!(holds(&place, &y), "{what}: {y:?}");
            }
        }
    }
}

#[test]
fn the_scene_of_long_texts_still_shows_them_once_drawn() {
    for size in [(720, 720), (480, 480)].into_iter().chain(WIDE) {
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene_named("opened-long-30"), size.0, size.1).unwrap();
        for _ in 0..3 {
            render_capture(&ui, size.0, size.1).unwrap();
        }
        let head = ui.get_browse_head();
        assert_eq!(head.kind, "Album of the music library", "{size:?}");
        assert_eq!(head.play, "Play all of the tracks", "{size:?}");
        assert_eq!(
            head.count, "118 of the tracks · 11 h 14 of music",
            "{size:?}"
        );
    }
}

#[test]
fn the_error_of_an_opened_list_takes_the_place_of_its_rows() {
    for size in WIDE {
        let screen = Screen::named("opened-error", size);
        let hide = |ui: &AppWindow| {
            let mut data = ui.get_browse_data();
            data.state = BrowseState::Ready;
            ui.set_browse_data(data);
        };
        let (x, y) = screen.moved(hide).unwrap();
        let end = screen.width() - 24.0;
        assert!(holds(&(ROWS_X..end), &x), "{size:?}: {x:?}");
        assert!(holds(&(ROWS_Y..696.0), &y), "{size:?}: {y:?}");
        let off = (x.start + x.end - ROWS_X - end) / 2.0;
        assert!(off.abs() < 2.0, "{size:?}: {x:?}");
    }
}

/// A count too long for the column takes a second line, and nothing more.
#[test]
fn a_long_count_of_the_column_takes_two_lines() {
    for size in WIDE {
        let screen = Screen::named(ALBUM, size);
        let count = |text: &str| {
            let mut head = screen.ui.get_browse_head();
            head.count = text.into();
            screen.ui.set_browse_head(head);
        };
        count("");
        let (x, y) = screen
            .moved(|_| count("118 of the tracks · 11 h 14 of music"))
            .unwrap();
        assert!(holds(&(24.0..324.0), &x), "{size:?}: {x:?}");
        assert!(holds(&(556.0..628.0), &y), "{size:?}: {y:?}");
        assert!(y.end > 596.0, "{size:?}: one line only, {y:?}");
        count("");
        let longer = "118 of the tracks · 11 h 14 of music · ".repeat(3);
        let (x, y) = screen.moved(|_| count(&longer)).unwrap();
        assert!(holds(&(24.0..324.0), &x), "{size:?}: {x:?}");
        assert!(holds(&(556.0..628.0), &y), "{size:?}: {y:?}");
    }
}
