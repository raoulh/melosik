//! The covers of Browse and an opened list on a strip: what each place takes, what scrolls, what
//! the banners move and what another window keeps.

use super::lists::{SQUARE, drag, middle, on_strip, turn};
use super::*;
use crate::scenes::battery::LOW;
use crate::scenes::opened::State;
use crate::tests::delete::finger;
use crate::tests::wide::playing::holds;

const GRID: &str = "browse-albums-grid";
const ALBUM: &str = "opened-album";
const PLAYLIST_GRID: &str = "opened-playlist-grid";
const LONG: &str = "opened-long-30";

const COVER: f32 = 208.0;
const COVERS_TOP: f32 = 96.0;
const LINE: f32 = 292.0;
const ROWS_X: f32 = 546.0;
const ROWS_TOP: f32 = 88.0;
const ROW: f32 = 101.0;
const BANNER_H: f32 = 88.0;
/// Where the touches of the low battery banner start.
const LOW_TOP: f32 = 506.0;
const KEYS_TOP: f32 = 498.0;
const KEYS_LOW_TOP: f32 = 410.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Did {
    Opened(i32),
    Menu(i32),
    Whole(ListAct),
}

type Told = Rc<RefCell<Vec<Did>>>;

/// What touches ask of the page from now on, in place of the scene.
fn told(screen: &Screen) -> Told {
    let told = Told::default();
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

/// The scene on a strip, its network lost or its battery low.
fn under(name: &str, size: (u32, u32), lost: bool, low: bool) -> Screen {
    let mut scene = scene_named(name);
    scene.strip = true;
    let at = Duration::from_secs(1);
    if lost {
        // The page has its own banner, which the model does not raise.
        scene.browse.iter_mut().for_each(|b| b.network_down = true);
        scene
            .opened
            .iter_mut()
            .for_each(|o| o.state = State::NetworkDown);
    }
    if low {
        scene.model.apply(&UiUpdate::Battery(Some(LOW)), at);
    }
    let screen = Screen::on(scene, size);
    assert_eq!(screen.ui.get_battery_banner().open, low, "{name}");
    screen
}

/// How many covers a line of the whole grid holds, 24 at least between them.
fn columns_of(size: (u32, u32)) -> u8 {
    match size.0 {
        1120 => 7,
        1280 => 8,
        _ => 9,
    }
}

/// The left edges of the covers of a line, spread from `left` to the margin at the right.
fn covers(count: u8, left: f32, canvas: f32) -> Vec<f32> {
    let pitch = (canvas - 24.0 - left - COVER) / f32::from(count - 1);
    (0..count).map(|i| left + pitch * f32::from(i)).collect()
}

fn each_cover_answers(screen: &Screen, covers: &[f32], top: f32) {
    let told = told(screen);
    let mut item = 0;
    for y in [top, top + LINE] {
        for x in covers {
            let what = format!("{} {x},{y}", screen.width());
            for at in [
                (x + 4.0, y + 4.0),
                (x + COVER - 4.0, (y + COVER - 4.0).min(590.0)),
            ] {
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
fn each_cover_of_a_line_answers_and_the_gaps_do_not() {
    for size in STRIP_SIZES {
        let screen = on_strip(GRID, size);
        let covers = covers(columns_of(size), 24.0, canvas(size));
        each_cover_answers(&screen, &covers, COVERS_TOP);
    }
}

#[test]
fn an_opened_grid_has_the_covers_that_fit_beside_its_cover() {
    for size in STRIP_SIZES {
        let screen = on_strip(PLAYLIST_GRID, size);
        let covers = covers(columns_of(size) - 3, ROWS_X, canvas(size));
        each_cover_answers(&screen, &covers, COVERS_TOP);
    }
}

/// Play, Shuffle and Add with their box, the top of the keys at `top`.
fn keys(top: f32) -> [(ListAct, [f32; 4]); 3] {
    [
        (ListAct::Play, [24.0, top, 302.0, KEY]),
        (ListAct::Shuffle, [336.0, top, KEY, KEY]),
        (ListAct::Add, [434.0, top, KEY, KEY]),
    ]
}

fn each_key_answers(screen: &Screen, top: f32) {
    let told = told(screen);
    for (act, place) in keys(top) {
        for at in corners(place) {
            screen.tap(at);
            assert_eq!(told.take(), [Did::Whole(act)], "{act:?} {at:?}");
        }
        let [x, y, w, h] = place;
        for at in [
            (x - 5.0, y + h / 2.0),
            (x + w + 5.0, y + h / 2.0),
            (x + w / 2.0, y - 14.0),
        ] {
            screen.tap(at);
            assert_eq!(told.take(), [], "{act:?}: beside, at {at:?}");
        }
    }
}

#[test]
fn the_keys_of_an_opened_list_answer_up_to_their_ends() {
    for size in STRIP_SIZES {
        for name in [ALBUM, "opened-bare-album", "opened-folder", PLAYLIST_GRID] {
            each_key_answers(&on_strip(name, size), KEYS_TOP);
        }
    }
}

#[test]
fn the_keys_of_an_opened_list_rise_above_the_banner_of_a_low_battery() {
    for size in STRIP_SIZES {
        for name in [ALBUM, PLAYLIST_GRID] {
            each_key_answers(&under(name, size, false, true), KEYS_LOW_TOP);
        }
    }
}

/// An album is played by its id: its keys take a press before its tracks are read.
#[test]
fn the_keys_of_a_list_being_read_answer() {
    for size in STRIP_SIZES {
        each_key_answers(&on_strip("opened-loading", size), KEYS_TOP);
    }
}

#[test]
fn the_keys_take_nothing_while_one_waits_or_when_the_list_cannot_be_read() {
    for size in STRIP_SIZES {
        for name in ["opened-waiting", "opened-error", "opened-empty"] {
            let screen = on_strip(name, size);
            let told = told(&screen);
            for (act, place) in keys(KEYS_TOP) {
                screen.tap(middle(place));
                assert_eq!(told.take(), [], "{size:?} {name} {act:?}");
            }
        }
        // The network lost and a low battery, both banners at once.
        let screen = under(ALBUM, size, true, true);
        let told = told(&screen);
        for (act, place) in keys(KEYS_LOW_TOP) {
            screen.tap(middle(place));
            assert_eq!(told.take(), [], "{act:?}: both banners");
        }
    }
}

#[test]
fn a_track_and_its_menu_answer_from_end_to_end() {
    for size in STRIP_SIZES {
        let mut scene = scene_named(ALBUM);
        scene.strip = true;
        scene.opened.iter_mut().for_each(|o| o.menus = true);
        let screen = Screen::on(scene, size);
        let told = told(&screen);
        let right = canvas(size) - 24.0;
        for line in 0..4_u8 {
            let y = ROWS_TOP + ROW * f32::from(line);
            let dots = [right - 4.0 - KEY, y + 6.0, KEY, KEY];
            let row = [ROWS_X, y, dots[0] - ROWS_X, 100.0];
            for at in corners(row) {
                screen.tap(at);
                let what = format!("{size:?} {at:?}");
                assert_eq!(told.take(), [Did::Opened(line.into())], "{what}");
            }
            for at in corners(dots) {
                screen.tap(at);
                let what = format!("{size:?} {at:?}");
                assert_eq!(told.take(), [Did::Menu(line.into())], "{what}");
            }
            for x in [ROWS_X - 6.0, right + 6.0] {
                screen.tap((x, y + 50.0));
                assert_eq!(told.take(), [], "{size:?}: beside, at {x}");
            }
        }
    }
}

#[test]
fn the_key_back_answers_on_the_covers_and_on_an_opened_list() {
    for size in STRIP_SIZES {
        for name in [GRID, ALBUM, "opened-loading", "opened-error"] {
            let screen = on_strip(name, size);
            let backs = Rc::new(RefCell::new(0));
            let count = backs.clone();
            screen.ui.on_browse_back(move || *count.borrow_mut() += 1);
            for at in corners([16.0, 0.0, KEY, KEY]) {
                screen.tap(at);
                assert_eq!(backs.take(), 1, "{size:?} {name} {at:?}");
            }
        }
    }
}

#[test]
fn a_cover_and_a_track_start_under_the_network_banner_and_scroll() {
    for size in STRIP_SIZES {
        let right = canvas(size) - 24.0 - COVER / 2.0;
        for (name, top, pitch, line) in [
            (GRID, COVERS_TOP, LINE, columns_of(size)),
            (LONG, ROWS_TOP, ROW, 1),
        ] {
            let screen = under(name, size, true, false);
            let told = told(&screen);
            let x = if name == GRID { 24.0 + 104.0 } else { 700.0 };
            let first = top + BANNER_H;
            screen.tap((x, first - 12.0));
            assert_eq!(told.take(), [], "{size:?} {name}: over the first line");
            screen.tap((x, first + 4.0));
            assert_eq!(told.take(), [Did::Opened(0)], "{size:?} {name}");
            let away = [(right, 560.0), (right, 560.0 - pitch)];
            drag(&screen, &[away[0], away[1], away[1]]);
            screen.tap((x, first + 40.0));
            let next = Did::Opened(line.into());
            assert_eq!(told.take(), [next], "{size:?} {name}: scrolled");
        }
    }
}

/// Taps from the bottom of the list up, at its end: the last row or cover is found whole, over
/// the banner when there is one.
#[test]
fn the_last_line_scrolls_clear_of_the_banner_of_a_low_battery() {
    for size in STRIP_SIZES {
        for (name, x, high) in [
            (GRID, 24.0 + 104.0, COVER),
            (LONG, 700.0, 100.0),
            (PLAYLIST_GRID, ROWS_X + 104.0, COVER),
        ] {
            for (lost, low) in [(false, false), (false, true), (true, true)] {
                let screen = under(name, size, lost, low);
                let told = told(&screen);
                for _ in 0..12 {
                    drag(&screen, &[(x, 480.0), (x, 120.0), (x, 120.0)]);
                }
                let count = screen.ui.get_browse_rows().row_count() as i32;
                let from = if low { LOW_TOP - 2.0 } else { 592.0 };
                let mut hits = Vec::new();
                for step in 0..50_u8 {
                    let y = from - 8.0 * f32::from(step);
                    screen.tap((x, y));
                    if let [Did::Opened(row)] = told.take()[..] {
                        hits.push((y, row));
                    }
                }
                let last = hits.first().map(|hit| hit.1).unwrap();
                let line = if name == LONG {
                    1
                } else {
                    i32::from(columns_of(size))
                };
                assert!(last >= count - line, "{size:?} {name} {lost} {low}: {last}");
                let seen = hits.iter().filter(|hit| hit.1 == last).count();
                assert!(
                    8.0 * seen as f32 >= high - 12.0,
                    "{size:?} {name} {lost} {low}: cut, {seen} taps"
                );
            }
        }
    }
}

/// The left of the page stays under a finger that scrolls, and scrolls nothing itself.
#[test]
fn only_the_tracks_of_an_album_scroll() {
    for size in STRIP_SIZES {
        let screen = on_strip(LONG, size);
        let told = told(&screen);
        drag(&screen, &[(250.0, 440.0), (250.0, 140.0), (250.0, 140.0)]);
        screen.tap((700.0, ROWS_TOP + 40.0));
        assert_eq!(told.take(), [Did::Opened(0)], "{size:?}: from the cover");
        let moved = screen.moved(|_| {
            let (from, to) = (480.0, 480.0 - 3.0 * ROW);
            drag(&screen, &[(700.0, from), (700.0, to), (700.0, to)]);
        });
        let (x, y) = moved.unwrap();
        assert!(x.start >= ROWS_X - 2.0, "{size:?}: from {}", x.start);
        assert!(y.start >= ROWS_TOP - 2.0, "{size:?}: from {}", y.start);
        screen.tap((700.0, ROWS_TOP + 40.0));
        assert_eq!(told.take(), [Did::Opened(3)], "{size:?}");
        each_key_answers(&screen, KEYS_TOP);
    }
}

#[test]
fn an_opened_list_keeps_its_first_track_on_a_strip_and_back() {
    for size in STRIP_SIZES {
        let screen = on_strip(LONG, size);
        let told = told(&screen);
        let ui = &screen.ui;
        let (from, to) = (480.0, 480.0 - 3.0 * ROW);
        drag(&screen, &[(700.0, from), (700.0, to), (700.0, to)]);
        let first = (700.0, ROWS_TOP + 40.0);
        screen.tap(first);
        assert_eq!(told.take(), [Did::Opened(3)], "{size:?}");
        turn(ui, SQUARE);
        finger(ui, 16, &[(300.0, 149.0)]);
        assert_eq!(told.take(), [Did::Opened(3)], "{size:?}: square");
        turn(ui, size);
        screen.tap(first);
        assert_eq!(told.take(), [Did::Opened(3)], "{size:?}: strip again");
    }
}

/// Each line has another number of covers in the square: the first one in sight is kept, at any
/// place of its line.
#[test]
fn the_covers_in_sight_stay_when_the_window_changes_its_shape() {
    for size in STRIP_SIZES {
        let screen = on_strip(GRID, size);
        let told = told(&screen);
        let ui = &screen.ui;
        let (from, to) = (500.0, 500.0 - LINE);
        drag(&screen, &[(128.0, from), (128.0, to), (128.0, to)]);
        let first = (128.0, COVERS_TOP + 60.0);
        screen.tap(first);
        let line = i32::from(columns_of(size));
        assert_eq!(told.take(), [Did::Opened(line)], "{size:?}");
        turn(ui, SQUARE);
        let mut seen = Vec::new();
        for x in [128.0, 360.0, 592.0] {
            finger(ui, 16, &[(x, 160.0)]);
            seen.extend(told.take());
        }
        assert!(seen.contains(&Did::Opened(line)), "{size:?}: {seen:?}");
        turn(ui, size);
        let mut again = Vec::new();
        for x in covers(line as u8, 24.0, canvas(size)) {
            screen.tap((x + 100.0, COVERS_TOP + 60.0));
            again.extend(told.take());
        }
        assert_eq!(again[0], Did::Opened(line), "{size:?}: {again:?}");
    }
}

type Area = (std::ops::Range<f32>, std::ops::Range<f32>);

fn inside(outer: &Area, inner: &Area) -> bool {
    holds(&outer.0, &inner.0) && holds(&outer.1, &inner.1)
}

#[test]
fn the_name_of_an_opened_list_does_not_move_when_its_count_comes() {
    for size in STRIP_SIZES {
        let known = name_place(&under(ALBUM, size, false, false));
        for name in ["opened-loading", "opened-error"] {
            let place = name_place(&under(name, size, false, false));
            assert_eq!(place, known, "{size:?} {name}");
        }
    }
}

/// Where the name in the header is drawn: what changes when it is removed.
fn name_place(screen: &Screen) -> Area {
    let moved = screen.moved(|ui| {
        let data = ui.get_browse_data();
        ui.set_browse_data(BrowseData {
            title: slint::SharedString::default(),
            ..data
        });
    });
    moved.expect("no name in the header")
}

/// The words of the left and of the header, each removed in turn: what changes tells its place.
#[test]
fn the_words_of_an_opened_list_fit_their_places() {
    for size in STRIP_SIZES {
        for name in ["opened-long", "opened-long-fr", "opened-playlist-fr"] {
            for low in [false, true] {
                let screen = under(name, size, false, low);
                let head = screen.ui.get_browse_head();
                assert!(!head.artist.is_empty() || name != "opened-long", "{name}");
                let artist = if low { 364.0 } else { 452.0 };
                let place = (24.0..522.0, artist..artist + 40.0);
                if !head.artist.is_empty() {
                    let moved = screen.moved(|ui| {
                        let artist = slint::SharedString::default();
                        ui.set_browse_head(ListHead {
                            artist,
                            ..head.clone()
                        });
                    });
                    let words = moved.expect(name);
                    assert!(inside(&place, &words), "{size:?} {name} {low}: {words:?}");
                    screen.ui.set_browse_head(head.clone());
                    screen.rest();
                }
                let words = name_place(&screen);
                let place = (104.0..canvas(size) - 24.0, 0.0..88.0);
                assert!(inside(&place, &words), "{size:?} {name} {low}: {words:?}");
            }
        }
    }
}
