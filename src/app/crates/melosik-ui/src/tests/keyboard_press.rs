//! What the keys of the keyboard show while pressed. The letters have their popup in
//! `keyboard.rs`.

use super::press::{GONE, SEEN, around, move_to, rest_again, shown};
use super::*;
use crate::keyboard::keys::{Key, KeyPage, KeySpot, Spot};
use crate::keyboard::{FieldKind, Keyboard};
use crate::keyboard_screen::show_keyboard;
use crate::text::Lang;
use render::Partial;

/// Keys of the letters page in English, at scale 1.
const PAGE: (f32, f32) = (72.0, 676.0);
const SPACE: (f32, f32) = (322.0, 676.0);
const SEND: (f32, f32) = (610.0, 676.0);
const SHIFT: (f32, f32) = (648.0, 496.0);
const DELETE: (f32, f32) = (576.0, 586.0);
const LETTER: (f32, f32) = (74.0, 316.0);

const TICK: Duration = Duration::from_millis(1);

/// A keyboard that answers its keys, open over a page.
fn typing(keyboard: Keyboard, lang: Lang) -> (AppWindow, Partial, Rc<RefCell<Keyboard>>) {
    let (ui, mut screen) = shown("address");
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

/// The middle of a key that opens another page.
fn page_key(page: KeyPage, spot: Spot) -> (f32, f32) {
    match spot {
        Spot::First if page == KeyPage::Letters => PAGE,
        Spot::First => (58.0, 676.0),
        Spot::Second => (174.0, 676.0),
        // On the numeric pad, the only page with one in its grid.
        Spot::Grid { col, row, .. } => (
            90.0 + 180.0 * f32::from(col),
            158.0 + 134.0 * f32::from(row),
        ),
        other => unreachable!("{other:?}"),
    }
}

/// The fill of a key, away from its label.
fn fill(screen: &Partial, (x, y): (f32, f32)) -> u32 {
    luma(screen.pixels[(y as usize - 26) * 720 + x as usize - 50]) / 3
}

#[test]
fn a_tap_of_one_frame_on_a_key_without_a_popup_is_seen_then_goes_out() {
    for at in [PAGE, SPACE, SEND, SHIFT, DELETE] {
        let (ui, mut screen) = shown("name");
        let rest = screen.pixels.clone();
        press(&ui, at);
        release(&ui, at);
        screen.frame(Duration::ZERO);
        let pressed = screen.pixels.clone();
        assert!(pressed != rest, "{at:?}: not drawn");
        screen.frame(Duration::from_millis(119));
        assert!(screen.pixels == pressed, "{at:?}: gone too soon");
        screen.frame(TICK);
        screen.frame(Duration::from_millis(160));
        assert!(screen.pixels == rest, "{at:?}: still lit");
        screen.frame(GONE);
        assert_eq!(screen.frame(GONE), None, "{at:?}");
    }
}

#[test]
fn two_quick_taps_each_light_their_key_for_their_own_time() {
    let (ui, mut screen) = shown("name");
    let rest = [DELETE, SPACE].map(|key| around(&screen, key));
    let lit = |screen: &Partial| {
        [
            around(screen, DELETE) != rest[0],
            around(screen, SPACE) != rest[1],
        ]
    };
    tap(&ui, DELETE.0, DELETE.1);
    screen.frame(Duration::ZERO);
    assert_eq!(lit(&screen), [true, false]);
    screen.frame(Duration::from_millis(40));
    tap(&ui, SPACE.0, SPACE.1);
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

/// Slint lifts the first finger when the second one lands, and presses under the second one
/// when the first one leaves.
#[test]
fn two_thumbs_that_overlap_leave_nothing_lit() {
    for (first, second) in [(DELETE, SPACE), (LETTER, DELETE), (SHIFT, LETTER)] {
        let (ui, mut screen) = shown("name");
        let rest = screen.pixels.clone();
        press(&ui, first);
        screen.frame(Duration::from_millis(30));
        release(&ui, first);
        screen.frame(Duration::from_millis(30));
        let before = around(&screen, second);
        press(&ui, second);
        screen.frame(Duration::ZERO);
        assert!(around(&screen, second) != before, "{second:?}: not lit");
        release(&ui, second);
        rest_again(&mut screen);
        assert!(screen.pixels == rest, "{first:?} {second:?}: still lit");
    }
}

#[test]
fn a_change_of_page_leaves_no_key_lit() {
    use KeyPage::{Digits, Letters, Pad, Signs};
    let mut changes = 0;
    for lang in [Lang::En, Lang::Fr] {
        for from in [Letters, Digits, Signs, Pad] {
            for KeySpot { key, spot } in on_page(from).keys(lang) {
                let Key::Page(to) = key else { continue };
                let (ui, mut screen, keyboard) = typing(on_page(from), lang);
                let (x, y) = page_key(from, spot);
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
    assert_eq!(changes, 12);
}

#[test]
fn a_key_that_is_white_at_rest_darkens() {
    for (name, key) in [("name", SEND), ("password-shift", SHIFT)] {
        let (ui, mut screen) = shown(name);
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

#[test]
fn a_tap_on_shift_shows_the_press_whichever_way_it_turns_it() {
    let (ui, mut screen, keyboard) = typing(on_page(KeyPage::Letters), Lang::En);
    let off = screen.pixels.clone();
    tap(&ui, SHIFT.0, SHIFT.1);
    assert!(keyboard.borrow().shift());
    for by in [0, 119, 1, 0, 300] {
        screen.frame(Duration::from_millis(by));
        assert_eq!(fill(&screen, SHIFT), 255, "{by}");
    }
    tap(&ui, SHIFT.0, SHIFT.1);
    assert!(!keyboard.borrow().shift());
    for by in [0, 119] {
        screen.frame(Duration::from_millis(by));
        let pressed = fill(&screen, SHIFT);
        assert!((174..=184).contains(&pressed), "{by}: {pressed}");
    }
    rest_again(&mut screen);
    assert!(screen.pixels == off, "still lit");
}

#[test]
fn a_greyed_key_shows_nothing() {
    let (ui, mut screen) = shown("name-empty");
    let rest = screen.pixels.clone();
    press(&ui, SEND);
    for by in [0, 50, 200] {
        screen.frame(Duration::from_millis(by));
        assert!(screen.pixels == rest, "{by}");
    }
    release(&ui, SEND);
    screen.frame(Duration::ZERO);
    assert!(screen.pixels == rest);
}

/// A letter is already typed: it keeps its popup up to the lift. The other keys act on the
/// lift, so they go out with the finger that leaves them.
#[test]
fn only_a_key_that_acts_on_the_lift_goes_out_under_a_finger_that_leaves_it() {
    const AWAY: (f32, f32) = (360.0, 44.0);
    for (key, stays) in [
        (PAGE, false),
        (SEND, false),
        (SHIFT, false),
        (DELETE, false),
        (SPACE, true),
        (LETTER, true),
    ] {
        let (ui, mut screen) = shown("name");
        let rest = screen.pixels.clone();
        press(&ui, key);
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
