//! The keys of the wide keyboard: where each takes a touch, what is typed in the two forms.

use melosik_core::{RecentSearch, Words};
use slint::{ModelRc, Rgb8Pixel, VecModel};

use super::date_time::width;
use super::keyboard::{FORMS, Shown, apply_nothing, clear, hit, letter_key, middle, opened, text};
use super::keyboard::{keyboard_in, type_in};
use super::press::move_to;
use super::slide::{later, rest};
use super::wide::{Screen, WIDE};
use super::*;
use crate::browse_screen::{KEYBOARD_RECENTS, recent_row};
use crate::keyboard::keys::{self, Key, KeyPage, KeySpot, WIDE_COLS};

/// A scene for each page of keys, on both heights of the rows.
const KEYS: [(&str, KeyPage, Lang); 7] = [
    ("name", KeyPage::Letters, Lang::En),
    ("password-fr", KeyPage::Letters, Lang::Fr),
    ("password-digits", KeyPage::Digits, Lang::En),
    ("password-signs", KeyPage::Signs, Lang::En),
    ("address", KeyPage::Pad, Lang::En),
    ("search-keyboard", KeyPage::Letters, Lang::En),
    ("search-keyboard-digits", KeyPage::Digits, Lang::En),
];
const POPUP_W: f32 = 200.0;
const POPUP_H: f32 = 140.0;
/// A line of the popup under its round corners and above its letter.
const POPUP_CLEAR: f32 = 22.0;
const FIELD_TOP: f32 = 92.0;
/// Of the narrowest canvas.
const NARROW: f32 = 1152.0;

/// The box of a key in the canvas: left, top, right, bottom.
fn key_box(screen: &Screen, page: KeyPage, key: &KeySpot) -> [f32; 4] {
    let (x, y) = middle(&screen.ui, page, key);
    let half = (screen.width() - 8.0) / f32::from(WIDE_COLS);
    let w = half * f32::from(key.wide.span) - 4.0;
    let h = if screen.ui.get_keyboard().search {
        100.0
    } else {
        104.0
    };
    [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0]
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

#[test]
fn a_key_answers_up_to_its_corners_and_not_in_the_gaps_around() {
    for (name, page, lang) in KEYS {
        for size in WIDE {
            let screen = Screen::named(name, size);
            let typed = typed(&screen);
            let found = screen.found();
            let touch = |x: f32, y: f32| {
                tap(&screen.ui, x * screen.unit(), y * screen.unit());
                typed.take()
            };
            for (index, key) in (0..).zip(keys::layout(page, lang)) {
                let at = format!("{name} {size:?} {:?}", key.key);
                let [left, top, right, bottom] = key_box(&screen, page, &key);
                for x in [left + 2.0, right - 2.0] {
                    for y in [top + 2.0, bottom - 2.0] {
                        assert_eq!(touch(x, y), [index], "{at} ({x}, {y})");
                    }
                }
                let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
                for (x, y) in [
                    (left - 2.0, y),
                    (right + 2.0, y),
                    (x, top - 3.0),
                    (x, bottom + 3.0),
                ] {
                    assert_eq!(touch(x, y), [0; 0], "{at} ({x}, {y})");
                }
            }
            assert_eq!(screen.found(), found, "{name} {size:?}");
        }
    }
}

/// Taps all over the page under the field, the keyboard having no key of its own there.
#[test]
fn nothing_under_the_keyboard_takes_a_touch() {
    for size in WIDE {
        let screen = Screen::named("server-list", size);
        let keyboard = |open| KeyboardData {
            open,
            ..KeyboardData::default()
        };
        screen.ui.set_keyboard_page(Page::Server);
        screen.ui.set_keyboard(keyboard(true));
        screen.rest();
        let found = screen.found();
        let anywhere = || {
            for y in (100..720).step_by(62) {
                for x in [40.0, 300.0, 600.0, 900.0, screen.width() - 40.0] {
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

#[test]
fn a_finger_that_slides_to_the_neighbour_does_not_type_it() {
    let (ui, model, _sink) = opened((1280, 720));
    clear(&ui, &model);
    let from_to = |from, to| {
        let (from, to) = (letter_key(&ui, &model, from), letter_key(&ui, &model, to));
        press(&ui, from);
        rest(&ui);
        move_to(&ui, to);
        rest(&ui);
        release(&ui, to);
        text(&model)
    };
    assert_eq!(from_to(Key::Char('q'), Key::Char('w')), "q");
    assert_eq!(from_to(Key::Delete, Key::Char('m')), "q");
    assert_eq!(from_to(Key::Char('m'), Key::Delete), "qm");
}

/// Where the white run around `x` starts and ends in a row of pixels, if `x` is white.
pub(super) fn white_around(row: &[Rgb8Pixel], x: usize) -> Option<(usize, usize)> {
    let is_white = |p: &Rgb8Pixel| (p.r, p.g, p.b) == (255, 255, 255);
    let before = row[..=x].iter().rev().take_while(|p| is_white(p)).count();
    let after = row[x..].iter().take_while(|p| is_white(p)).count();
    (before > 0).then(|| (x + 1 - before, x + after))
}

#[test]
fn the_popup_of_a_key_at_the_end_of_a_row_is_whole_in_the_window() {
    for (name, page, lang) in KEYS {
        for size in WIDE {
            let all = keys::layout(page, lang);
            let letters = || {
                all.iter()
                    .filter(|k| matches!(k.key, Key::Char(c) if c != ' '))
            };
            let mut seen = 0;
            for row in 0..4 {
                let in_row = || letters().filter(|k| k.wide.row == row);
                let first = in_row().min_by_key(|k| k.wide.at);
                let last = in_row().max_by_key(|k| k.wide.at);
                for key in [first, last].into_iter().flatten() {
                    seen += 1;
                    let screen = Screen::named(name, size);
                    let typed = typed(&screen);
                    let at = format!("{name} {size:?} {:?}", key.key);
                    let unit = screen.unit();
                    let [left, top, right, _] = key_box(&screen, page, key);
                    let x = ((left + right - POPUP_W) / 2.0).clamp(0.0, screen.width() - POPUP_W);
                    let y = FIELD_TOP.max(top - POPUP_H) + POPUP_CLEAR;
                    let line = |shot: Vec<Rgb8Pixel>| {
                        let wide = size.0 as usize;
                        shot.into_iter()
                            .skip((y * unit) as usize * wide)
                            .take(wide)
                            .collect::<Vec<_>>()
                    };
                    let middle = ((x + POPUP_W / 2.0) * unit) as usize;
                    assert_eq!(white_around(&line(screen.rest()), middle), None, "{at}");
                    let finger = ((left + right) / 2.0 * unit, (top + 50.0) * unit);
                    press(&screen.ui, finger);
                    let (start, end) = white_around(&line(screen.rest()), middle).expect(&at);
                    let near = |found: usize, x: f32| (found as f32 - x * unit).abs() <= 1.5;
                    assert!(
                        near(start, x) && near(end, x + POPUP_W),
                        "{at}: {start} {end}"
                    );
                    assert_eq!(typed.take().len(), 1, "{at}");
                }
            }
            assert!(seen >= 4, "{name}: {seen}");
        }
    }
}

/// Every character of every page of keys, each letter also after Shift.
#[test]
fn the_same_text_is_typed_in_the_two_forms() {
    for (scene, lang) in [("settings", Lang::En), ("settings-fr", Lang::Fr)] {
        for size in FORMS {
            let (ui, model, _sink) = keyboard_in(scene, size);
            assert_eq!(model.borrow().lang(), lang);
            for page in [KeyPage::Letters, KeyPage::Digits, KeyPage::Signs] {
                clear(&ui, &model);
                if page != KeyPage::Letters {
                    hit(&ui, &model, Key::Page(page));
                }
                let mut expected = String::new();
                for key in keys::layout(page, lang) {
                    let Key::Char(c) = key.key else { continue };
                    // Typed once, between two letters: a field may trim it at its ends.
                    if c == ' ' {
                        continue;
                    }
                    type_in(&ui, &model, &String::from(c));
                    expected.push(c);
                    if c.is_ascii_lowercase() {
                        hit(&ui, &model, Key::Shift);
                        type_in(&ui, &model, &String::from(c));
                        expected.push(c.to_ascii_uppercase());
                    }
                }
                type_in(&ui, &model, " ");
                type_in(&ui, &model, &expected[..1]);
                let expected = format!("{expected} {}", &expected[..1]);
                assert_eq!(text(&model), expected, "{scene} {size:?} {page:?}");
            }
        }
    }
}

/// What the binary does when its window changes.
fn resize(ui: &AppWindow, model: &RefCell<Model>, (width_px, height_px): (u32, u32)) {
    let screen = ScreenInfo {
        width_px,
        height_px,
        diagonal_mm: None,
    };
    set_screen(ui, screen, None);
    ui.window()
        .set_size(slint::PhysicalSize::new(width_px, height_px));
    apply_nothing(ui, model);
    render_capture(ui, width_px, height_px).unwrap();
}

#[test]
fn a_half_typed_text_goes_through_the_change_of_form() {
    const LETTER: Key = Key::Char('i');
    let mut before = (720, 720);
    let (ui, model, _sink): Shown = opened(before);
    clear(&ui, &model);
    let mut typed = "m".repeat(36);
    type_in(&ui, &model, &typed);
    assert_eq!(ui.get_keyboard_field().lines, 2);
    for (size, lines) in [
        ((1280, 720), 1),
        ((1024, 600), 1),
        ((720, 720), 2),
        ((800, 480), 1),
        ((1280, 800), 1),
    ] {
        let finger = key_at(&ui, &model, LETTER, before);
        press(&ui, finger);
        rest(&ui);
        typed.push('i');
        resize(&ui, &model, size);
        assert_eq!(ui.get_wide(), size.0 > size.1);
        let held = rest(&ui);
        release(&ui, finger);
        render::advance_clock(Duration::ZERO);
        let lifted = later(&ui, Duration::from_millis(200));
        // Up to the lift the key stays white, and its popup is gone.
        let (x, y) = key_at(&ui, &model, LETTER, size);
        let unit = unit(size);
        let elsewhere = held.iter().zip(&lifted).enumerate().filter(|(at, (a, b))| {
            let (px, py) = (at % size.0 as usize, at / size.0 as usize);
            let near = (px as f32 - x).abs() < 75.0 * unit && (py as f32 - y).abs() < 60.0 * unit;
            a != b && !near
        });
        assert_eq!(elsewhere.count(), 0, "{before:?} to {size:?}");
        before = size;
        assert_eq!(text(&model), typed, "{size:?}");
        let field = ui.get_keyboard_field();
        assert_eq!(field.lines, lines, "{size:?}");
        assert_eq!(format!("{}{}", field.first, field.second), typed);
        let (x, y) = key_at(&ui, &model, Key::Char('a'), size);
        tap(&ui, x, y);
        typed.push('a');
        assert_eq!(text(&model), typed, "{size:?}");
    }
}

fn unit((w, h): (u32, u32)) -> f32 {
    h.min(w) as f32 / 720.0
}

/// `letter_key` in a window that is not at scale 1.
pub(super) fn key_at(
    ui: &AppWindow,
    model: &RefCell<Model>,
    key: Key,
    size: (u32, u32),
) -> (f32, f32) {
    let (x, y) = letter_key(ui, model, key);
    (x * unit(size), y * unit(size))
}

#[test]
fn no_text_is_wider_than_its_box() {
    let cut = RefCell::new(Vec::new());
    let fits = |text: &str, size, weight, room: f32| {
        let found = width(text, size, weight);
        if found > room {
            cut.borrow_mut().push(format!("{text:?}: {found} > {room}"));
        }
    };
    let half = (NARROW - 8.0) / f32::from(WIDE_COLS);
    let ui = offscreen_window().unwrap();
    // The keyboards, their notes, counters, placeholders, errors and last searches.
    let mut seen = [0; 6];
    for scene in scenes::all() {
        // The names of 30 characters are cut on purpose.
        if scene.name.contains("-30") || scene.name.contains("longest") {
            continue;
        }
        show_scene(&ui, &scene, 1280, 800).unwrap();
        let data = ui.get_keyboard();
        if !data.open {
            continue;
        }
        seen[0] += 1;
        for key in ui.get_keyboard_keys().iter() {
            let weight = if key.tone == KeyTone::Main {
                600.0
            } else {
                300.0
            };
            fits(&key.label, 32.0, weight, half * key.wide_span as f32 - 4.0);
        }
        let field = ui.get_keyboard_field();
        let button = if data.eye || data.search { 120.0 } else { 24.0 };
        let field_w = NARROW - 120.0 - button;
        fits(&data.placeholder, 28.0, 300.0, field_w - 36.0);
        fits(&field.error, 28.0, 300.0, field_w - 36.0);
        let counter = if field.limit > 0 {
            format!("{} / {}", field.count, field.limit)
        } else {
            String::new()
        };
        let line = format!("{}{counter}", data.note);
        fits(&line, 28.0, 300.0, NARROW - 120.0 - 24.0 - 24.0);
        for (at, text) in (1..).zip([&*data.note, &*counter, &*data.placeholder, &*field.error]) {
            seen[at] += usize::from(!text.is_empty());
        }
        if !data.search {
            continue;
        }
        for row in ui.get_keyboard_recents().iter() {
            seen[5] += 1;
            let day = width(&row.detail, 28.0, 300.0);
            let room = NARROW - 48.0 - 92.0 - 24.0 - 24.0 - day;
            // Words of any length were searched: a row cuts the ones it has no room for.
            if row.title.len() < 40 {
                fits(&row.title, 32.0, 600.0, room);
            }
            assert!(room > 600.0, "{}", row.detail);
        }
    }
    assert!(seen.iter().all(|count| *count >= 2), "{seen:?}");
    assert_eq!(cut.take(), [""; 0]);
}

/// Middles of the two rows of last searches, and the first and last lines they answer on.
const RECENT_ROWS: [[f32; 3]; KEYBOARD_RECENTS] = [[96.0, 138.0, 180.0], [184.0, 226.0, 268.0]];

#[test]
fn a_last_search_is_done_again_from_the_keyboard() {
    let past = [("miles davis", 0), ("u2", 1)];
    for (row, lines) in RECENT_ROWS.into_iter().enumerate() {
        for (x, y) in lines
            .map(|y| (640.0, y))
            .into_iter()
            .chain([(26.0, lines[1]), (1254.0, lines[1])])
        {
            let (ui, model, _sink) = alarms_at((1280, 720), "settings");
            let sent = Rc::new(RefCell::new(Vec::new()));
            let log = sent.clone();
            ui.on_search_sent(move |words| log.borrow_mut().push(words.to_string()));
            ui.invoke_search_open("jus".into(), "Artists".into(), 3);
            rest(&ui);
            let rows = past.map(|(words, day)| {
                let words = Words::from(words);
                recent_row(Lang::En, &RecentSearch { words, day }, 2)
            });
            ui.set_keyboard_recents(ModelRc::new(VecModel::from(rows.to_vec())));
            rest(&ui);
            assert!(ui.get_keyboard().open && ui.get_keyboard().search);
            // Beside the rows: between them and the field, and between them and the keys.
            for (x, y) in [
                (640.0, 91.0),
                (640.0, 276.0),
                (12.0, 138.0),
                (1268.0, 226.0),
            ] {
                tap(&ui, x, y);
            }
            assert_eq!((text(&model).as_str(), sent.take().len()), ("jus", 0));
            tap(&ui, x, y);
            assert_eq!(text(&model), past[row].0, "({x}, {y})");
            // The second is shorter than what this field takes: it waits there for more.
            let expected = if row == 0 {
                vec!["miles davis"]
            } else {
                vec![]
            };
            assert_eq!(sent.take(), expected, "({x}, {y})");
        }
    }
}
