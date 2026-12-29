//! The keyboard on a strip: where a finger finds each key, and what stays of the page when the
//! window changes its shape.

use slint::Rgb8Pixel;

use super::super::keyboard::text;
use super::super::press::move_to;
use super::super::slide::rest;
use super::*;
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

fn letter(screen: &Screen, c: char) {
    let model = screen.model.borrow();
    let (page, lang) = (model.keyboard().unwrap().page(), model.lang());
    drop(model);
    screen.tap(middle(box_of(Key::Char(c), page, lang, screen.width())));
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
            letter(&screen, 'q');
            assert_eq!(shade(&screen, size), 255, "{size:?}: lit");
            assert_eq!(send(&screen, at), 1, "{size:?} {at:?}");
        }
    }
}
