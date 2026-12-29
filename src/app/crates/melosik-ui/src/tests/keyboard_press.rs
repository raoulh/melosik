//! What the keys of the keyboard show while pressed. The letters have their popup in
//! `keyboard.rs`.

use super::keyboard::{FORMS, middle};
use super::press::{GONE, SEEN, around, move_to, rest_again, shown_at};
use super::*;
use crate::keyboard::keys::{Key, KeyPage};
use crate::keyboard::{FieldKind, Keyboard};
use crate::keyboard_screen::show_keyboard;
use crate::text::Lang;
use render::Partial;

const PAGE: Key = Key::Page(KeyPage::Digits);
const SPACE: Key = Key::Char(' ');
const LETTER: Key = Key::Char('a');

/// The middle of a key of the letters page in English.
fn at(ui: &AppWindow, key: Key) -> (f32, f32) {
    let keys = on_page(KeyPage::Letters).keys(Lang::En);
    let key = keys.iter().find(|k| k.key == key).unwrap();
    middle(ui, KeyPage::Letters, key)
}

const TICK: Duration = Duration::from_millis(1);

/// A keyboard that answers its keys, open over a page.
fn typing(
    size: (u32, u32),
    keyboard: Keyboard,
    lang: Lang,
) -> (AppWindow, Partial, Rc<RefCell<Keyboard>>) {
    let (ui, mut screen) = shown_at("address", size);
    show_keyboard(&ui, Some(&keyboard), "", lang);
    let keyboard = Rc::new(RefCell::new(keyboard));
    let (weak, typed) = (ui.as_weak(), keyboard.clone());
    ui.on_keyboard_typed(move |index| {
        let mut keyboard = typed.borrow_mut();
        let key = keyboard.keys(lang)[usize::try_from(index).unwrap()].key;
        keyboard.press(key);
        show_keyboard(&weak.unwrap(), Some(&keyboard), "", lang);
    });
    rest_again(&mut screen);
    (ui, screen, keyboard)
}

fn on_page(page: KeyPage) -> Keyboard {
    let mut keyboard = Keyboard::new(FieldKind::Address, "nas.local");
    keyboard.press(Key::Page(page));
    keyboard
}

/// The fill of a key, away from its label.
fn fill(screen: &Partial, (x, y): (f32, f32)) -> u32 {
    luma(screen.pixels[(y as usize - 26) * (screen.pixels.len() / 720) + x as usize - 50]) / 3
}

#[test]
fn a_tap_of_one_frame_on_a_key_without_a_popup_is_seen_then_goes_out() {
    for size in FORMS {
        for key in [PAGE, SPACE, Key::Send, Key::Shift, Key::Delete] {
            let (ui, mut screen) = shown_at("name", size);
            let at = at(&ui, key);
            let rest = screen.pixels.clone();
            press(&ui, at);
            release(&ui, at);
            screen.frame(Duration::ZERO);
            let pressed = screen.pixels.clone();
            assert!(pressed != rest, "{key:?}: not drawn");
            screen.frame(Duration::from_millis(119));
            assert!(screen.pixels == pressed, "{key:?}: gone too soon");
            screen.frame(TICK);
            screen.frame(Duration::from_millis(160));
            assert!(screen.pixels == rest, "{key:?}: still lit");
            screen.frame(GONE);
            assert_eq!(screen.frame(GONE), None, "{key:?}");
        }
    }
}

#[test]
fn two_quick_taps_each_light_their_key_for_their_own_time() {
    for size in FORMS {
        let (ui, mut screen) = shown_at("name", size);
        let [delete, space] = [Key::Delete, SPACE].map(|key| at(&ui, key));
        let rest = [delete, space].map(|key| around(&screen, key));
        let lit = |screen: &Partial| {
            [
                around(screen, delete) != rest[0],
                around(screen, space) != rest[1],
            ]
        };
        tap(&ui, delete.0, delete.1);
        screen.frame(Duration::ZERO);
        assert_eq!(lit(&screen), [true, false]);
        screen.frame(Duration::from_millis(40));
        tap(&ui, space.0, space.1);
        screen.frame(Duration::ZERO);
        assert_eq!(lit(&screen), [true, true]);
        screen.frame(Duration::from_millis(79));
        assert_eq!(lit(&screen), [true, true]);
        screen.frame(TICK);
        screen.frame(Duration::ZERO);
        assert_eq!(lit(&screen), [false, true]);
        screen.frame(Duration::from_millis(39));
        assert_eq!(lit(&screen), [false, true]);
        screen.frame(TICK);
        screen.frame(Duration::ZERO);
        assert_eq!(lit(&screen), [false, false]);
    }
}

/// Slint lifts the first finger when the second one lands, and presses under the second one
/// when the first one leaves.
#[test]
fn two_thumbs_that_overlap_leave_nothing_lit() {
    for size in FORMS {
        for (first, second) in [
            (Key::Delete, SPACE),
            (LETTER, Key::Delete),
            (Key::Shift, LETTER),
        ] {
            let (ui, mut screen) = shown_at("name", size);
            let rest = screen.pixels.clone();
            let what = format!("{first:?} {second:?}");
            let [first, second] = [first, second].map(|key| at(&ui, key));
            press(&ui, first);
            screen.frame(Duration::from_millis(30));
            release(&ui, first);
            screen.frame(Duration::from_millis(30));
            let before = around(&screen, second);
            press(&ui, second);
            screen.frame(Duration::ZERO);
            assert!(around(&screen, second) != before, "{what}: not lit");
            release(&ui, second);
            rest_again(&mut screen);
            assert!(screen.pixels == rest, "{what}: still lit");
        }
    }
}

#[test]
fn a_change_of_page_leaves_no_key_lit() {
    use KeyPage::{Digits, Letters, Pad, Signs};
    let mut changes = 0;
    for size in FORMS {
        for lang in [Lang::En, Lang::Fr] {
            for from in [Letters, Digits, Signs, Pad] {
                for key in on_page(from).keys(lang) {
                    let Key::Page(to) = key.key else { continue };
                    let (ui, mut screen, keyboard) = typing(size, on_page(from), lang);
                    let (x, y) = middle(&ui, from, &key);
                    tap(&ui, x, y);
                    assert_eq!(keyboard.borrow().page(), to, "{lang:?} {from:?}");
                    screen.frame(Duration::ZERO);
                    let first = screen.pixels.clone();
                    rest_again(&mut screen);
                    assert!(first == screen.pixels, "{lang:?} {from:?} {to:?}: lit");
                    changes += 1;
                }
            }
        }
    }
    assert_eq!(changes, 24);
}

#[test]
fn a_key_that_is_white_at_rest_darkens() {
    for size in FORMS {
        for (name, key) in [("name", Key::Send), ("password-shift", Key::Shift)] {
            let (ui, mut screen) = shown_at(name, size);
            let key = at(&ui, key);
            assert_eq!(fill(&screen, key), 255, "{name}");
            press(&ui, key);
            screen.frame(Duration::ZERO);
            let pressed = fill(&screen, key);
            assert!((174..=184).contains(&pressed), "{name}: {pressed}");
            release(&ui, key);
            rest_again(&mut screen);
            assert_eq!(fill(&screen, key), 255, "{name}");
        }
    }
}

#[test]
fn a_tap_on_shift_shows_the_press_whichever_way_it_turns_it() {
    for size in FORMS {
        let (ui, mut screen, keyboard) = typing(size, on_page(KeyPage::Letters), Lang::En);
        let shift = at(&ui, Key::Shift);
        let off = screen.pixels.clone();
        tap(&ui, shift.0, shift.1);
        assert!(keyboard.borrow().shift());
        for by in [0, 119, 1, 0, 300] {
            screen.frame(Duration::from_millis(by));
            assert_eq!(fill(&screen, shift), 255, "{by}");
        }
        tap(&ui, shift.0, shift.1);
        assert!(!keyboard.borrow().shift());
        for by in [0, 119] {
            screen.frame(Duration::from_millis(by));
            let pressed = fill(&screen, shift);
            assert!((174..=184).contains(&pressed), "{by}: {pressed}");
        }
        rest_again(&mut screen);
        assert!(screen.pixels == off, "still lit");
    }
}

#[test]
fn a_greyed_key_shows_nothing() {
    for size in FORMS {
        let (ui, mut screen) = shown_at("name-empty", size);
        let send = at(&ui, Key::Send);
        let rest = screen.pixels.clone();
        press(&ui, send);
        for by in [0, 50, 200] {
            screen.frame(Duration::from_millis(by));
            assert!(screen.pixels == rest, "{by}");
        }
        release(&ui, send);
        screen.frame(Duration::ZERO);
        assert!(screen.pixels == rest);
    }
}

/// A letter is already typed: it keeps its popup up to the lift. The other keys act on the
/// lift, so they go out with the finger that leaves them.
#[test]
fn only_a_key_that_acts_on_the_lift_goes_out_under_a_finger_that_leaves_it() {
    const AWAY: (f32, f32) = (360.0, 44.0);
    for size in FORMS {
        for (key, stays) in [
            (PAGE, false),
            (Key::Send, false),
            (Key::Shift, false),
            (Key::Delete, false),
            (SPACE, true),
            (LETTER, true),
        ] {
            let (ui, mut screen) = shown_at("name", size);
            let rest = screen.pixels.clone();
            press(&ui, at(&ui, key));
            screen.frame(SEEN);
            assert!(screen.pixels != rest, "{key:?}: not lit");
            move_to(&ui, AWAY);
            rest_again(&mut screen);
            assert_eq!(screen.pixels != rest, stays, "{key:?}");
            release(&ui, AWAY);
            rest_again(&mut screen);
            assert!(screen.pixels == rest, "{key:?}: still lit");
        }
    }
}
