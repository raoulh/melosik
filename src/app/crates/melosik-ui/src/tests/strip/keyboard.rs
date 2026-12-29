//! The keyboard on a strip: where a finger finds each key, and what stays of the page when the
//! window changes its shape.

use melosik_core::{RecentSearch, Words};
use slint::{ModelRc, Rgb8Pixel, VecModel};

use super::super::keyboard::{apply_nothing, clear, keyboard_in, opened, text, type_in};
use super::super::press::move_to;
use super::super::slide::{later, rest};
use super::super::wide_keyboard::{key_at, white_around};
use super::*;
use crate::browse_screen::{KEYBOARD_RECENTS, recent_row};
use crate::keyboard::keys::{self, Key, KeyPage};
use crate::scenes::Scene;

/// A scene for each page of keys.
const PAGES: [(&str, KeyPage, Lang); 6] = [
    ("name", KeyPage::Letters, Lang::En),
    ("password-fr", KeyPage::Letters, Lang::Fr),
    ("password-digits", KeyPage::Digits, Lang::En),
    ("password-signs", KeyPage::Signs, Lang::En),
    ("address", KeyPage::Pad, Lang::En),
    ("search-keyboard", KeyPage::Letters, Lang::En),
];

/// Row, start and width in half columns: twenty of them share the width of the page.
type Cell = (u8, u8, u8);

fn row(chars: &str, row: u8, at: u8, span: u8) -> Vec<(Key, Cell)> {
    (0..)
        .zip(chars.chars())
        .map(|(col, c)| (Key::Char(c), (row, at + col * span, span)))
        .collect()
}

fn cells(page: KeyPage, lang: Lang) -> Vec<(Key, Cell)> {
    let (rows, others) = match (page, lang) {
        (KeyPage::Letters, Lang::En) => (
            [
                row("qwertyuiop", 0, 0, 2),
                // The letters, then the dot, in the place of the tenth.
                row("asdfghjkl.", 1, 0, 2),
                row("zxcvbnm", 2, 3, 2),
                vec![],
            ],
            vec![
                (Key::Shift, (2, 0, 3)),
                (Key::Delete, (2, 17, 3)),
                (Key::Page(KeyPage::Digits), (3, 0, 3)),
                (Key::Char(' '), (3, 3, 17)),
            ],
        ),
        (KeyPage::Letters, Lang::Fr) => (
            [
                row("azertyuiop", 0, 0, 2),
                row("qsdfghjklm", 1, 0, 2),
                row("wxcvbn", 2, 3, 2),
                vec![],
            ],
            vec![
                (Key::Shift, (2, 0, 3)),
                (Key::Delete, (2, 15, 5)),
                (Key::Page(KeyPage::Digits), (3, 0, 3)),
                (Key::Char(' '), (3, 3, 17)),
            ],
        ),
        (KeyPage::Digits, _) => (
            [
                row("1234567890", 0, 0, 2),
                row("-_:/@!?#$%", 1, 0, 2),
                row("&*+=,()", 2, 3, 2),
                row(".", 3, 15, 5),
            ],
            vec![
                (Key::Page(KeyPage::Signs), (2, 0, 3)),
                (Key::Delete, (2, 17, 3)),
                (Key::Page(KeyPage::Letters), (3, 0, 3)),
                (Key::Char(' '), (3, 3, 12)),
            ],
        ),
        (KeyPage::Signs, _) => (
            [
                row("'\";<>[]", 0, 3, 2),
                row("{}\\|^~`", 1, 3, 2),
                vec![],
                vec![],
            ],
            vec![
                (Key::Page(KeyPage::Digits), (2, 0, 3)),
                (Key::Delete, (2, 17, 3)),
                (Key::Page(KeyPage::Letters), (3, 0, 3)),
                (Key::Char(' '), (3, 3, 17)),
            ],
        ),
        (KeyPage::Pad, _) => (
            [
                row("123", 0, 0, 5),
                row("456", 1, 0, 5),
                row("789", 2, 0, 5),
                row(".0:", 3, 0, 5),
            ],
            vec![
                (Key::Delete, (0, 15, 5)),
                (Key::Page(KeyPage::Letters), (2, 15, 5)),
                (Key::Port, (3, 15, 5)),
            ],
        ),
    };
    rows.into_iter().flatten().chain(others).collect()
}

fn primary(canvas: f32) -> [f32; 4] {
    [canvas - 316.0, 0.0, 300.0, KEY]
}

/// The box of every key of a page, in the order the app knows them by.
fn boxes(page: KeyPage, lang: Lang, canvas: f32) -> Vec<(Key, [f32; 4])> {
    let half = (canvas - 11.0) / 20.0;
    let cells = cells(page, lang);
    let keys = keys::layout(page, lang);
    assert_eq!(keys.len(), cells.len() + 1, "{page:?} {lang:?}");
    keys.iter()
        .map(|spot| {
            if spot.key == Key::Send {
                return (Key::Send, primary(canvas));
            }
            let found = cells.iter().find(|(key, _)| *key == spot.key);
            let (key, (row, at, span)) = *found.unwrap_or_else(|| panic!("{:?}", spot.key));
            let x = 9.0 + half * f32::from(at);
            // The end of the lower rows is the last of their keys', the margin of the first.
            let w = if at + span == 20 && (row >= 2 || page == KeyPage::Pad) {
                canvas - 9.0 - x
            } else {
                half * f32::from(span) - 13.0
            };
            let h = if (page, key) == (KeyPage::Pad, Key::Delete) {
                KEY + 98.0
            } else {
                KEY
            };
            (key, [x, 100.0 + 98.0 * f32::from(row), w, h])
        })
        .collect()
}

fn box_of(key: Key, page: KeyPage, lang: Lang, canvas: f32) -> [f32; 4] {
    let boxes = boxes(page, lang, canvas);
    boxes.into_iter().find(|(k, _)| *k == key).unwrap().1
}

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

fn on_strip(name: &str, size: (u32, u32)) -> Screen {
    let scene = Scene {
        strip: true,
        ..scene_named(name)
    };
    Screen::on(scene, size)
}

/// The keys typed on `screen`, which types nothing itself.
fn typed(screen: &Screen) -> Rc<RefCell<Vec<i32>>> {
    let typed = Rc::new(RefCell::new(Vec::new()));
    let log = typed.clone();
    screen
        .ui
        .on_keyboard_typed(move |index| log.borrow_mut().push(index));
    typed
}

/// The middle in pixels of a key of the page of keys shown.
fn on_key(model: &RefCell<Model>, key: Key, size: (u32, u32)) -> (f32, f32) {
    let model = model.borrow();
    let page = model.keyboard().unwrap().page();
    let (x, y) = middle(box_of(key, page, model.lang(), canvas(size)));
    let unit = size.1 as f32 / 594.0;
    (x * unit, y * unit)
}

fn hit(ui: &AppWindow, model: &RefCell<Model>, key: Key, size: (u32, u32)) {
    let (x, y) = on_key(model, key, size);
    tap(ui, x, y);
}

/// The places of SPEC-strip.md, on the strip it is drawn on.
#[test]
fn the_keys_are_where_the_mockup_has_them() {
    let canvas = canvas(STRIP_SIZES[0]);
    for (key, lang, [x, y, w, h]) in [
        (Key::Char('q'), Lang::En, [9.0, 100.0, 176.0, 88.0]),
        (Key::Char('p'), Lang::En, [1710.0, 100.0, 176.0, 88.0]),
        (Key::Char('q'), Lang::Fr, [9.0, 198.0, 176.0, 88.0]),
        (Key::Char('m'), Lang::Fr, [1710.0, 198.0, 176.0, 88.0]),
        (Key::Shift, Lang::En, [9.0, 296.0, 270.0, 88.0]),
        (Key::Char('z'), Lang::En, [292.0, 296.0, 176.0, 88.0]),
        (Key::Char('m'), Lang::En, [1426.0, 296.0, 176.0, 88.0]),
        (Key::Delete, Lang::En, [1615.0, 296.0, 277.0, 88.0]),
        (
            Key::Page(KeyPage::Digits),
            Lang::En,
            [9.0, 394.0, 270.0, 88.0],
        ),
        (Key::Send, Lang::En, [1585.0, 0.0, 300.0, 88.0]),
    ] {
        let found = box_of(key, KeyPage::Letters, lang, canvas);
        for (found, drawn) in found.into_iter().zip([x, y, w, h]) {
            assert!((found - drawn).abs() <= 1.5, "{key:?} {found} {drawn}");
        }
    }
    // The space starts at its place; its end is that of the row, no key being after it.
    let [x, y, w, _] = box_of(Key::Char(' '), KeyPage::Letters, Lang::En, canvas);
    assert!((x - 292.0).abs() < 1.0 && y == 394.0 && w >= 1132.0);
}

#[test]
fn every_key_of_the_strip_answers_up_to_its_corners_and_not_between_two() {
    for (name, page, lang) in PAGES {
        for size in STRIP_SIZES {
            let screen = on_strip(name, size);
            let typed = typed(&screen);
            let found = screen.found();
            let touch = |(x, y): (f32, f32)| {
                tap(&screen.ui, x * screen.unit(), y * screen.unit());
                typed.take()
            };
            for (index, (key, place)) in (0..).zip(boxes(page, lang, screen.width())) {
                let what = format!("{name} {size:?} {key:?} {place:?}");
                assert!(place[2] >= KEY && place[3] >= KEY, "{what}");
                for at in corners(place) {
                    assert_eq!(touch(at), [index], "{what} {at:?}");
                }
                for at in around(place) {
                    if at.1 > 0.0 {
                        assert_eq!(touch(at), [0; 0], "{what} {at:?}: beside");
                    }
                }
            }
            assert_eq!(screen.found(), found, "{name} {size:?}");
        }
    }
}

#[test]
fn a_letter_is_typed_when_the_finger_lands_and_not_where_it_slides() {
    for size in STRIP_SIZES {
        let screen = on_strip("playlist-empty", size);
        let (ui, model) = (&screen.ui, &screen.model);
        let slide = |from: Key, to: Key| {
            let at = |key| {
                let (x, y) = middle(box_of(key, KeyPage::Letters, Lang::En, screen.width()));
                (x * screen.unit(), y * screen.unit())
            };
            press(ui, at(from));
            let landed = text(model);
            rest(ui);
            move_to(ui, at(to));
            rest(ui);
            release(ui, at(to));
            (landed, text(model))
        };
        let q = slide(Key::Char('q'), Key::Char('w'));
        assert_eq!(q, ("q".into(), "q".into()), "{size:?}");
        // Delete waits for the lift, and is left before it.
        let delete = slide(Key::Delete, Key::Char('m'));
        assert_eq!(delete, ("q".into(), "q".into()), "{size:?}");
        let m = slide(Key::Char('m'), Key::Delete);
        assert_eq!(m, ("qm".into(), "qm".into()), "{size:?}");
    }
}

#[test]
fn close_leaves_the_page_from_every_corner() {
    for size in STRIP_SIZES {
        let place = [16.0, 0.0, KEY, KEY];
        for at in corners(place) {
            let screen = on_strip("playlist-filled", size);
            screen.tap(at);
            assert!(!screen.ui.get_keyboard().open, "{size:?} {at:?}");
            assert_ne!(screen.ui.get_page(), Page::PlaylistName, "{size:?} {at:?}");
        }
        let screen = on_strip("playlist-filled", size);
        for at in [(8.0, 44.0), (112.0, 44.0), (60.0, 94.0)] {
            screen.tap(at);
            assert!(screen.ui.get_keyboard().open, "{size:?} {at:?}: beside");
        }
    }
}

/// The shade of the primary key, beside its label.
fn shade(screen: &Screen, size: (u32, u32)) -> u8 {
    let shot: Vec<Rgb8Pixel> = screen.rest();
    let [x, y, ..] = primary(screen.width());
    let at = |v: f32| (v * screen.unit()) as usize;
    shot[at(y + 44.0) * size.0 as usize + at(x + 14.0)].g
}

#[test]
fn the_primary_key_is_greyed_then_lit_and_sends() {
    for size in STRIP_SIZES {
        let send = |screen: &Screen, at| {
            let before = screen.found().2;
            screen.tap(at);
            screen.found().2 - before
        };
        for at in corners(primary(canvas(size))) {
            let screen = on_strip("playlist-empty", size);
            assert!(shade(&screen, size) < 160, "{size:?}: greyed");
            assert_eq!(send(&screen, at), 0, "{size:?} {at:?}: nothing to save");
            hit(&screen.ui, &screen.model, Key::Char('q'), size);
            assert_eq!(shade(&screen, size), 255, "{size:?}: lit");
            assert_eq!(send(&screen, at), 1, "{size:?} {at:?}");
        }
    }
}

#[test]
fn the_eye_key_shows_and_hides_the_password() {
    for size in STRIP_SIZES {
        let place = [canvas(size) - 424.0, 0.0, KEY, KEY];
        let screen = on_strip("network-password", size);
        for c in "soleil".chars() {
            hit(&screen.ui, &screen.model, Key::Char(c), size);
        }
        let shown = || screen.ui.get_keyboard_field().first;
        let masked = "•".repeat(6);
        assert_eq!(shown(), masked);
        for at in corners(place) {
            screen.tap(at);
            assert_eq!(shown(), "soleil", "{size:?} {at:?}");
            screen.tap(at);
            assert_eq!(shown(), masked, "{size:?} {at:?}");
        }
        for at in around(place) {
            if at.1 > 0.0 {
                screen.tap(at);
                assert_eq!(shown(), masked, "{size:?} {at:?}: beside");
            }
        }
    }
}

#[test]
fn a_finger_places_the_cursor_in_the_field() {
    for size in STRIP_SIZES {
        let screen = on_strip("playlist-filled", size);
        let caret = || screen.ui.get_keyboard_field().caret_x;
        let end = caret();
        let right = canvas(size) - 336.0;
        for (x, there) in [(124.0, 0.0), (right - 4.0, end)] {
            for y in [4.0, KEY - 4.0] {
                screen.tap((x, y));
                assert_eq!(caret(), there, "{size:?} {x} {y}");
            }
        }
    }
}

/// The page of a playlist whose field shows one or two lines of `text`.
fn in_the_field(screen: &Screen, text: &str, lines: i32) -> Vec<Rgb8Pixel> {
    screen.ui.set_keyboard_field(FieldData {
        first: text.into(),
        second: if lines > 1 { text.into() } else { "".into() },
        lines,
        caret_x: 200.0,
        ..FieldData::default()
    });
    screen.rest()
}

#[test]
fn the_letters_that_go_under_the_line_are_whole_in_the_field() {
    // How far a "p" goes under the line in Cantarell, for a size of 1.
    const UNDER: f32 = 0.217;
    for size in STRIP_SIZES {
        let screen = on_strip("playlist-filled", size);
        let unit = screen.unit();
        let foot = |text, lines| {
            let shot = in_the_field(&screen, text, lines);
            let wide = size.0 as usize;
            let columns = (140.0 * unit) as usize..(180.0 * unit) as usize;
            let rows = (6.0 * unit) as usize..(82.0 * unit) as usize;
            let paper = shot[(44.0 * unit) as usize * wide + (900.0 * unit) as usize].g;
            rows.rev()
                .find(|y| columns.clone().any(|x| shot[y * wide + x].g > paper + 40))
                .unwrap() as f32
        };
        for lines in [1, 2] {
            let under = foot("p", lines) - foot("x", lines);
            let whole = UNDER * 36.0 * unit;
            assert!(under > whole - 1.0, "{size:?} {lines}: {under} of {whole}");
        }
    }
}

/// The places of the last searches.
fn chip(rank: usize) -> [f32; 4] {
    [200.0 + 316.0 * rank as f32, 496.0, 300.0, KEY]
}

#[test]
fn a_last_search_is_done_again_from_under_the_keys() {
    let past = [("miles davis", 0), ("u2", 1)];
    assert_eq!(past.len(), KEYBOARD_RECENTS);
    for size in STRIP_SIZES {
        for (rank, words) in past.map(|(words, _)| words).into_iter().enumerate() {
            for at in corners(chip(rank)) {
                let (ui, model, _sink) = alarms_at(size, "settings");
                assert!(set_strip(&ui, info(size)));
                let sent = Rc::new(RefCell::new(Vec::new()));
                let log = sent.clone();
                ui.on_search_sent(move |words| log.borrow_mut().push(words.to_string()));
                ui.invoke_search_open("jus".into(), "Artists".into(), 3);
                let rows = past.map(|(words, day)| {
                    let words = Words::from(words);
                    recent_row(Lang::En, &RecentSearch { words, day }, 2)
                });
                ui.set_keyboard_recents(ModelRc::new(VecModel::from(rows.to_vec())));
                rest(&ui);
                assert_eq!(ui.get_keyboard().recent_label, "Recent");
                let unit = size.1 as f32 / 594.0;
                let touch = |(x, y): (f32, f32)| {
                    tap(&ui, x * unit, y * unit);
                    (text(&model), sent.take())
                };
                let nothing = ("jus".to_string(), vec![]);
                for at in around(chip(rank)) {
                    assert_eq!(touch(at), nothing, "{size:?} {at:?}: beside");
                }
                // Why the words were not taken has the place of the searches.
                let field = ui.get_keyboard_field();
                ui.set_keyboard_field(FieldData {
                    error: "Not taken".into(),
                    ..field.clone()
                });
                assert_eq!(touch(at), nothing, "{size:?} {at:?}: under the error");
                ui.set_keyboard_field(field);
                // The second is shorter than what this field takes: it waits there for more.
                let expected = if rank == 0 {
                    vec![words.into()]
                } else {
                    vec![]
                };
                assert_eq!(touch(at), (words.into(), expected), "{size:?} {at:?}");
            }
        }
    }
}

#[test]
fn the_error_covers_neither_a_key_nor_the_field() {
    for name in ["address-invalid-long-fr", "playlist-no-folder-long-fr"] {
        for size in STRIP_SIZES {
            let screen = on_strip(name, size);
            let with = screen.rest();
            let field = screen.ui.get_keyboard_field();
            assert!(!field.error.is_empty(), "{name}");
            screen.ui.set_keyboard_field(FieldData {
                error: "".into(),
                ..field
            });
            let without = screen.rest();
            let unit = screen.unit();
            let changed = (0..).zip(with.iter().zip(&without));
            let changed: Vec<usize> = changed
                .filter_map(|(at, (a, b))| (a != b).then_some(at))
                .collect();
            assert!(changed.len() > 100, "{name} {size:?}");
            let wide = size.0 as usize;
            for at in changed {
                let (x, y) = ((at % wide) as f32 / unit, (at / wide) as f32 / unit);
                assert!(
                    (496.0..=584.0).contains(&y) && x >= 22.0 && x <= screen.width() - 22.0,
                    "{name} {size:?} ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn the_popup_of_a_key_of_the_strip_is_whole_in_the_window() {
    const POPUP: (f32, f32) = (200.0, 140.0);
    for (name, page, lang) in PAGES {
        for size in STRIP_SIZES {
            let boxes = boxes(page, lang, canvas(size));
            for row in 0..4 {
                let top = 100.0 + 98.0 * row as f32;
                let in_row = boxes
                    .iter()
                    .filter(|(key, place)| {
                        matches!(key, Key::Char(c) if *c != ' ') && place[1] == top
                    })
                    .map(|(_, place)| *place);
                let first = in_row.clone().min_by(|a, b| a[0].total_cmp(&b[0]));
                let last = in_row.max_by(|a, b| a[0].total_cmp(&b[0]));
                for place in [first, last].into_iter().flatten() {
                    let screen = on_strip(name, size);
                    let typed = typed(&screen);
                    let at = format!("{name} {size:?} {place:?}");
                    let (unit, wide) = (screen.unit(), size.0 as usize);
                    let (middle_x, middle_y) = middle(place);
                    let x = (middle_x - POPUP.0 / 2.0).clamp(0.0, screen.width() - POPUP.0);
                    // Under its round corners, and between two rows when it covers its key, which
                    // is as white.
                    let y = if row == 0 {
                        193.0
                    } else {
                        (top - POPUP.1).max(100.0) + 22.0
                    };
                    let line = |shot: Vec<Rgb8Pixel>| {
                        let start = (y * unit) as usize * wide;
                        shot[start..start + wide].to_vec()
                    };
                    // On both sides of its letter.
                    let sides = [24.0, POPUP.0 - 24.0].map(|side| ((x + side) * unit) as usize);
                    let white = |shot| {
                        let line = line(shot);
                        sides.map(|side| white_around(&line, side))
                    };
                    assert_eq!(white(screen.rest()), [None; 2], "{at}");
                    let finger = (middle_x * unit, middle_y * unit);
                    press(&screen.ui, finger);
                    let [left, right] = white(screen.rest()).map(|found| found.expect(&at));
                    let (start, end) = (left.0, right.1);
                    let near = |found: usize, x: f32| (found as f32 - x * unit).abs() <= 1.5;
                    assert!(
                        near(start, x) && near(end, x + POPUP.0),
                        "{at}: {start} {end}"
                    );
                    release(&screen.ui, finger);
                    let gone = screen.later(Duration::from_millis(200));
                    assert_eq!(white(gone), [None; 2], "{at}: gone");
                    assert_eq!(typed.take().len(), 1, "{at}");
                }
            }
        }
    }
}

#[test]
fn nothing_under_the_keyboard_of_a_strip_takes_a_touch() {
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-clock", size);
        let keyboard = |open| KeyboardData {
            open,
            ..KeyboardData::default()
        };
        screen.ui.set_keyboard_page(Page::Clock);
        screen.ui.set_keyboard(keyboard(true));
        screen.rest();
        let found = screen.found();
        let anywhere = || {
            for y in (100..594).step_by(62) {
                for x in [40.0, 500.0, 900.0, screen.width() - 500.0] {
                    screen.tap((x, y as f32));
                }
            }
        };
        anywhere();
        assert_eq!(screen.found(), found, "{size:?}");
        screen.ui.set_keyboard(keyboard(false));
        anywhere();
        assert_ne!(screen.found(), found, "{size:?}");
    }
}

/// Gives the window another shape, drawn as a strip or not.
fn reshape(ui: &AppWindow, model: &RefCell<Model>, size: (u32, u32), strip: bool) {
    set_screen(ui, info(size), None);
    if strip {
        assert!(set_strip(ui, info(size)));
    }
    ui.window()
        .set_size(slint::PhysicalSize::new(size.0, size.1));
    apply_nothing(ui, model);
    render_capture(ui, size.0, size.1).unwrap();
}

/// Every character of every page of keys, each letter also after Shift, as on the square.
#[test]
fn the_same_text_is_typed_on_a_strip() {
    for (scene, lang) in [("settings", Lang::En), ("settings-fr", Lang::Fr)] {
        for page in [KeyPage::Letters, KeyPage::Digits, KeyPage::Signs] {
            let mut expected = String::new();
            let (ui, model, _sink) = keyboard_in(scene, (720, 720));
            clear(&ui, &model);
            let size = STRIP_SIZES[0];
            reshape(&ui, &model, size, true);
            if page != KeyPage::Letters {
                hit(&ui, &model, Key::Page(KeyPage::Digits), size);
            }
            if page == KeyPage::Signs {
                hit(&ui, &model, Key::Page(page), size);
            }
            let keys = keys::layout(page, lang).into_iter().filter_map(|k| {
                let Key::Char(c) = k.key else { return None };
                // Typed once, between two letters: a field may trim it at its ends.
                (c != ' ').then_some(c)
            });
            for c in keys {
                hit(&ui, &model, Key::Char(c), size);
                expected.push(c);
                if c.is_ascii_lowercase() {
                    hit(&ui, &model, Key::Shift, size);
                    hit(&ui, &model, Key::Char(c), size);
                    expected.push(c.to_ascii_uppercase());
                }
            }
            let first = expected.chars().next().unwrap();
            for c in [' ', first] {
                hit(&ui, &model, Key::Char(c), size);
                expected.push(c);
            }
            assert_eq!(text(&model), expected, "{scene} {page:?}");
            hit(&ui, &model, Key::Delete, size);
            expected.pop();
            assert_eq!(text(&model), expected, "{scene} {page:?}");
        }
    }
}

#[test]
fn a_half_typed_text_goes_to_the_strip_and_back() {
    const LETTER: Key = Key::Char('i');
    let mut before = ((720, 720), false);
    let (ui, model, _sink) = opened(before.0);
    clear(&ui, &model);
    let mut typed = "m".repeat(36);
    type_in(&ui, &model, &typed);
    let on = |key, (size, strip)| {
        if strip {
            on_key(&model, key, size)
        } else {
            key_at(&ui, &model, key, size)
        }
    };
    // The third keeps the width of the second: only the form tells them apart.
    for (now, lines) in [
        ((STRIP_SIZES[0], true), 1),
        (((1280, 720), false), 1),
        ((STRIP_SIZES[1], true), 2),
        (((720, 720), false), 2),
        ((STRIP_SIZES[2], true), 1),
        ((STRIP_SIZES[0], true), 1),
    ] {
        let finger = on(LETTER, before);
        press(&ui, finger);
        rest(&ui);
        typed.push('i');
        reshape(&ui, &model, now.0, now.1);
        let held = rest(&ui);
        release(&ui, finger);
        render::advance_clock(Duration::ZERO);
        let lifted = later(&ui, Duration::from_millis(200));
        // Up to the lift the key stays white, and its popup is gone.
        let (x, y) = on(LETTER, now);
        let wide = now.0.0 as usize;
        let elsewhere = held.iter().zip(&lifted).enumerate().filter(|(at, (a, b))| {
            let (px, py) = ((at % wide) as f32, (at / wide) as f32);
            a != b && ((px - x).abs() > 75.0 || (py - y).abs() > 60.0)
        });
        assert_eq!(elsewhere.count(), 0, "{before:?} to {now:?}");
        before = now;
        assert_eq!(ui.get_page(), Page::PlayerName, "{now:?}");
        let field = ui.get_keyboard_field();
        assert_eq!(field.lines, lines, "{now:?}");
        assert_eq!(format!("{}{}", field.first, field.second), typed);
        let (x, y) = on(Key::Char('a'), now);
        tap(&ui, x, y);
        typed.push('a');
        assert_eq!(text(&model), typed, "{now:?}");
    }
}

#[test]
fn no_text_of_the_strip_keyboard_is_wider_than_its_box() {
    let canvas = canvas(STRIP_SIZES[1]);
    let half = (canvas - 11.0) / 20.0;
    let mut cut = Vec::new();
    let ui = offscreen_window().unwrap();
    // The keyboards, their placeholders, errors, and what the last searches are called.
    let mut seen = [0; 4];
    let mut fits = |text: &str, size, weight, room: f32| {
        let found = width(text, size, weight);
        if found > room {
            cut.push(format!("{text:?}: {found} > {room}"));
        }
    };
    for scene in scenes::all() {
        if !scene.strip {
            continue;
        }
        show_scene(&ui, &scene, STRIP_SIZES[1].0, STRIP_SIZES[1].1).unwrap();
        let data = ui.get_keyboard();
        if !data.open {
            continue;
        }
        seen[0] += 1;
        for key in ui.get_keyboard_keys().iter() {
            let (weight, room) = if key.place == KeyPlace::Send {
                (600.0, 300.0)
            } else {
                (300.0, half * key.strip_span as f32 - 13.0)
            };
            fits(&key.label, 36.0, weight, room - 16.0);
        }
        let end = if data.eye { 560.0 } else { 456.0 };
        fits(&data.placeholder, 36.0, 300.0, canvas - end - 60.0);
        fits(&data.recent_label, 28.0, 300.0, 200.0 - 24.0 - 8.0);
        let field = ui.get_keyboard_field();
        // Longer than any the app has, to be cut.
        if !scene.name.contains("long") {
            fits(&field.error, 28.0, 300.0, canvas - 48.0);
        }
        for (at, text) in (1..).zip([&*data.placeholder, &*field.error, &*data.recent_label]) {
            seen[at] += usize::from(!text.is_empty());
        }
    }
    assert!(seen.iter().all(|count| *count >= 2), "{seen:?}");
    assert_eq!(cut, [""; 0]);
}
