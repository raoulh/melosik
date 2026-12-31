use std::collections::BTreeSet;

use super::address::{BadAddress, DEFAULT_PORT, HOST_MAX};
use super::field::wiped;
use super::keys::Spot;
use super::*;

/// "e" and a combining acute, a family of three, a flag: one character each.
const ACCENT: &str = "e\u{301}";
const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
const FLAG: &str = "\u{1F1EB}\u{1F1F7}";

fn typed(keyboard: &mut Keyboard, text: &str) {
    for c in text.chars() {
        assert_eq!(keyboard.press(Key::Char(c)), None);
    }
}

fn text(keyboard: &Keyboard) -> &str {
    keyboard.field().text()
}

/// Ten wide for every character.
fn tens(text: &str) -> f32 {
    Field::new(text, false).count() as f32 * 10.0
}

#[test]
fn a_letter_goes_in_at_the_cursor() {
    let mut keyboard = Keyboard::new(FieldKind::Name, "Kichen");
    keyboard.move_cursor(-4);
    typed(&mut keyboard, "t");
    assert_eq!(text(&keyboard), "Kitchen");
    assert_eq!(keyboard.field().cursor(), 3);
}

#[test]
fn shift_holds_for_one_letter() {
    let mut keyboard = Keyboard::new(FieldKind::Name, "");
    keyboard.press(Key::Shift);
    assert!(keyboard.shift());
    typed(&mut keyboard, "ab");
    assert_eq!(text(&keyboard), "Ab");
    keyboard.press(Key::Shift);
    keyboard.press(Key::Shift);
    typed(&mut keyboard, "c");
    assert_eq!(text(&keyboard), "Abc");
}

#[test]
fn shift_does_not_follow_to_another_page() {
    let mut keyboard = Keyboard::new(FieldKind::Name, "");
    keyboard.press(Key::Shift);
    keyboard.press(Key::Page(KeyPage::Digits));
    assert_eq!(keyboard.page(), KeyPage::Digits);
    assert!(!keyboard.shift());
}

#[test]
fn delete_takes_the_whole_character_before_the_cursor() {
    for char in [ACCENT, FAMILY, FLAG, "é", "Ж"] {
        let mut keyboard = Keyboard::new(FieldKind::Name, &format!("a{char}b"));
        keyboard.move_cursor(-1);
        keyboard.press(Key::Delete);
        assert_eq!(text(&keyboard), "ab");
        assert_eq!(keyboard.field().cursor(), 1);
    }
    let mut empty = Keyboard::new(FieldKind::Name, "");
    empty.press(Key::Delete);
    assert_eq!(text(&empty), "");
}

#[test]
fn the_cursor_moves_by_characters_and_stops_at_both_ends() {
    let mut keyboard = Keyboard::new(FieldKind::Name, &format!("{ACCENT}{FAMILY}{FLAG}"));
    assert_eq!(keyboard.field().count(), 3);
    let mut seen = vec![];
    for by in [-1, -1, -1, -1, 1, i32::MAX, i32::MIN] {
        keyboard.move_cursor(by);
        seen.push(keyboard.field().cursor());
    }
    assert_eq!(seen, [2, 1, 0, 0, 1, 3, 0]);
}

/// Deleting what stood between a letter and a lone accent joins them: the cursor is not left
/// inside the character they make.
#[test]
fn a_join_leaves_the_cursor_between_characters() {
    let mut field = Field::new("e-\u{301}", false);
    assert_eq!(field.count(), 2);
    field.place(0);
    assert!(field.insert('x', 9));
    let mut lone = Field::new("\u{301}", false);
    lone.place(0);
    assert!(lone.insert('e', 9));
    assert_eq!((lone.count(), lone.cursor()), (1, 1));
    assert!(lone.delete());
    assert_eq!(lone.text(), "");
}

/// Two regional indicators that meet make one flag.
#[test]
fn a_delete_that_joins_two_characters_leaves_the_cursor_after_them() {
    let mut field = Field::new("\u{1F1EB}x\u{1F1F7}", false);
    assert_eq!(field.count(), 3);
    field.place(2);
    assert!(field.delete());
    assert_eq!((field.count(), field.cursor()), (1, 1));
}

#[test]
fn a_field_at_its_limit_takes_no_more() {
    let full = "x".repeat(63);
    for kind in [FieldKind::Password, FieldKind::Name] {
        let mut keyboard = Keyboard::new(kind, &full);
        typed(&mut keyboard, "y");
        assert_eq!(text(&keyboard), full);
        keyboard.press(Key::Delete);
        typed(&mut keyboard, "yz");
        assert_eq!(text(&keyboard), format!("{}y", &full[1..]));
    }
    // In characters, not in bytes.
    let mut accents = Keyboard::new(FieldKind::Name, &"é".repeat(62));
    typed(&mut accents, "ab");
    assert_eq!(accents.field().count(), 63);
}

#[test]
fn a_name_longer_than_the_limit_is_kept_whole() {
    let long = "é".repeat(80);
    let mut keyboard = Keyboard::new(FieldKind::Name, &long);
    assert_eq!(text(&keyboard), long);
    typed(&mut keyboard, "x");
    keyboard.press(Key::Delete);
    assert_eq!(keyboard.press(Key::Send), Some("é".repeat(79)));
}

#[test]
fn control_characters_are_dropped() {
    assert_eq!(Field::new("Ki\ntc\0hen\t", false).text(), "Kitchen");
}

#[test]
fn a_name_is_sent_once_it_is_not_blank() {
    let mut keyboard = Keyboard::new(FieldKind::Name, "");
    assert_eq!(keyboard.press(Key::Send), None);
    typed(&mut keyboard, "  ");
    assert!(!keyboard.can_send());
    typed(&mut keyboard, "a ");
    assert_eq!(keyboard.press(Key::Send).as_deref(), Some("a"));
    assert_eq!(keyboard.counter(), Some((4, 63)));
}

/// LMS drops a leading dot and turns what a file name cannot hold into spaces.
#[test]
fn a_playlist_is_sent_once_lms_would_keep_a_name() {
    let mut keyboard = Keyboard::new(FieldKind::Playlist, "");
    for nothing in ["", "  ", "/", ".", " . "] {
        let mut keyboard = keyboard.clone();
        typed(&mut keyboard, nothing);
        assert_eq!(keyboard.press(Key::Send), None, "{nothing:?}");
    }
    typed(&mut keyboard, " a/b ");
    assert_eq!(keyboard.press(Key::Send).as_deref(), Some("a/b"));
    assert_eq!(keyboard.counter(), Some((5, 63)));
}

#[test]
fn a_held_keyboard_takes_no_key() {
    let mut keyboard = Keyboard::new(FieldKind::Playlist, "");
    typed(&mut keyboard, "ab");
    keyboard.hold(true);
    assert!(!keyboard.can_send());
    assert_eq!(keyboard.press(Key::Send), None);
    typed(&mut keyboard, "c");
    assert_eq!(text(&keyboard), "ab");
    keyboard.hold(false);
    assert_eq!(keyboard.press(Key::Send).as_deref(), Some("ab"));
}

#[test]
fn a_reason_stays_until_the_text_changes_or_is_sent_again() {
    let mut keyboard = Keyboard::new(FieldKind::Playlist, "");
    typed(&mut keyboard, "ab");
    keyboard.explain(Label::NotSaved);
    assert_eq!(keyboard.note(), Some(Label::NotSaved));
    assert!(keyboard.can_send(), "the same text can be sent again");
    assert!(keyboard.press(Key::Send).is_some());
    assert_eq!(keyboard.note(), None);
    keyboard.explain(Label::NotSaved);
    typed(&mut keyboard, "c");
    assert_eq!(keyboard.note(), None);
}

#[test]
fn a_password_is_sent_from_eight_characters_as_typed() {
    let mut keyboard = Keyboard::new(FieldKind::Password, "");
    typed(&mut keyboard, " 23456 ");
    assert_eq!(keyboard.counter(), Some((7, 63)));
    assert_eq!(keyboard.press(Key::Send), None);
    typed(&mut keyboard, " ");
    assert_eq!(keyboard.press(Key::Send).as_deref(), Some(" 23456  "));
}

/// The limits of WPA are in bytes: an accent counts for two.
#[test]
fn a_password_is_counted_in_bytes() {
    let mut keyboard = Keyboard::new(FieldKind::Password, "ééé");
    assert_eq!(keyboard.counter(), Some((6, 63)));
    assert!(!keyboard.can_send());
    typed(&mut keyboard, "é");
    assert_eq!(keyboard.counter(), Some((8, 63)));
    assert!(keyboard.can_send());

    let mut full = Keyboard::new(FieldKind::Password, &"é".repeat(31));
    typed(&mut full, "é");
    assert_eq!(full.counter(), Some((62, 63)), "one byte is left, not two");
    typed(&mut full, "ab");
    assert_eq!(full.counter(), Some((63, 63)));
}

/// A buffer that grew would leave a copy of the password behind.
#[test]
fn a_password_stays_in_its_first_buffer() {
    let mut field = Field::new("", true);
    let first = field.text().as_ptr();
    while field.insert('x', 63) {}
    assert_eq!(field.size(), 63);
    assert_eq!(field.text().as_ptr(), first);
}

#[test]
fn what_a_deletion_leaves_of_a_password_is_wiped_too() {
    let mut text = String::with_capacity(16);
    text.push_str("hunter2hunter2");
    text.truncate(3);
    let bytes = wiped(text);
    assert!(bytes.len() >= 16);
    assert!(bytes.iter().all(|byte| *byte == 0));
}

#[test]
fn a_copy_of_a_field_keeps_its_cursor() {
    let mut field = Field::new("hunter2hunter2", true);
    field.place(3);
    assert!(field.clone() == field);
}

#[test]
fn a_password_shown_in_clear_does_not_reach_the_logs() {
    let mut keyboard = Keyboard::new(FieldKind::Password, "hunter2hunter2");
    keyboard.toggle_reveal();
    let lines = keyboard.lines(1000.0, &tens);
    assert!(lines.shown[0].contains("hunter2"));
    assert!(!format!("{lines:?}").contains("hunter"));
}

#[test]
fn the_lines_of_a_password_are_wiped() {
    let mut keyboard = Keyboard::new(FieldKind::Password, "hunter2hunter2");
    keyboard.toggle_reveal();
    let mut lines = keyboard.lines(75.0, &tens);
    assert_eq!(lines.shown, ["hunter2", "hunter2"]);
    let left = lines.wipe();
    assert_eq!(lines.shown, ["", ""]);
    for bytes in left {
        assert!(bytes.len() >= 7);
        assert!(bytes.iter().all(|byte| *byte == 0));
    }

    let lines = keyboard.lines(75.0, &tens);
    let before = lines::WIPED_BYTES.get();
    drop(lines);
    assert!(lines::WIPED_BYTES.get() - before >= "hunter2hunter2".len());
}

#[test]
fn a_password_never_shows_in_the_logs() {
    let keyboard = Keyboard::new(FieldKind::Password, "hunter2hunter2");
    let printed = format!("{keyboard:?}");
    assert!(!printed.contains("hunter"), "{printed}");
    assert!(printed.contains("count: 14"), "{printed}");
    let name = format!("{:?}", Keyboard::new(FieldKind::Name, "Kitchen"));
    assert!(name.contains("Kitchen"), "{name}");
}

#[test]
fn a_bad_address_is_refused_and_a_change_clears_it() {
    let mut keyboard = Keyboard::new(FieldKind::Address, "");
    assert_eq!(keyboard.page(), KeyPage::Pad);
    assert!(!keyboard.can_send());
    typed(&mut keyboard, "192.168.1");
    assert_eq!(keyboard.press(Key::Send), None);
    assert!(keyboard.refused() && !keyboard.can_send());
    keyboard.move_cursor(-1);
    assert!(keyboard.refused(), "moving the cursor changes nothing");
    keyboard.move_cursor(1);
    typed(&mut keyboard, ".9");
    assert!(!keyboard.refused());
    assert_eq!(keyboard.press(Key::Send).as_deref(), Some("192.168.1.9"));
}

#[test]
fn the_port_key_ends_the_address_with_the_default_port() {
    let ended = |from: &str| {
        let mut keyboard = Keyboard::new(FieldKind::Address, from);
        keyboard.press(Key::Port);
        text(&keyboard).to_owned()
    };
    assert_eq!(ended("10.0.0.2"), "10.0.0.2:9000");
    assert_eq!(ended("10.0.0.2:"), "10.0.0.2:9000");
    assert_eq!(ended("10.0.0.2:3000"), "10.0.0.2:9000");
    assert_eq!(ended("10.0.0.2:9000"), "10.0.0.2:9000");
    assert_eq!(ended(""), "");
}

#[test]
fn the_port_key_that_changes_no_text_keeps_the_error() {
    let mut keyboard = Keyboard::new(FieldKind::Address, "192.168.1.300:9000");
    keyboard.press(Key::Send);
    assert!(keyboard.refused());
    keyboard.move_cursor(-3);
    keyboard.press(Key::Port);
    assert!(keyboard.refused());
}

#[test]
fn addresses() {
    let good = |text: &str, host: &str, port| {
        let read = address::parse(text).unwrap();
        assert_eq!((read.host.as_str(), read.port), (host, port), "{text}");
    };
    good("192.168.1.10", "192.168.1.10", DEFAULT_PORT);
    good(" 192.168.1.10:80 ", "192.168.1.10", 80);
    good("lms:65535", "lms", 65535);
    good("my-nas.local", "my-nas.local", DEFAULT_PORT);
    good("NAS.Local", "NAS.Local", DEFAULT_PORT);
    good("3com.example", "3com.example", DEFAULT_PORT);
    good(&"a".repeat(63), &"a".repeat(63), DEFAULT_PORT);
    let longest = format!("{}.{}", vec!["a".repeat(63); 3].join("."), "b".repeat(61));
    assert_eq!(longest.len(), HOST_MAX);
    good(&longest, &longest, DEFAULT_PORT);

    let too_long = format!("{longest}b");
    let long_label = "a".repeat(64);
    let bad = [
        "",
        " ",
        ":9000",
        "lms:",
        "lms:0",
        "lms:65536",
        "lms:+80",
        "lms:80:80",
        "lms:x",
        "192.168.1",
        "192.168.1.256",
        "192.168.1.1.1",
        "1234",
        "192.168.01.1",
        "a..b",
        ".a",
        "a.",
        "-a",
        "a-",
        "a_b",
        "a b",
        "http://lms",
        "é.local",
        &long_label,
        &too_long,
    ];
    for text in bad {
        assert_eq!(address::parse(text), Err(BadAddress), "{text}");
    }
    assert_eq!(BadAddress.to_string(), "not a valid address");
}

fn pages() -> impl Iterator<Item = (Lang, KeyPage)> {
    let pages = [
        KeyPage::Letters,
        KeyPage::Digits,
        KeyPage::Signs,
        KeyPage::Pad,
    ];
    [Lang::En, Lang::Fr]
        .into_iter()
        .flat_map(move |lang| pages.map(|page| (lang, page)))
}

/// From the page a name or an address opens on, by the keys alone.
#[test]
fn every_printable_ascii_character_can_be_typed_in_both_languages() {
    for lang in [Lang::En, Lang::Fr] {
        for kind in [FieldKind::Name, FieldKind::Password, FieldKind::Address] {
            let mut reached = vec![kind.start_page()];
            let mut chars = BTreeSet::new();
            let mut at = 0;
            while at < reached.len() {
                let layout = keys::layout(reached[at], lang);
                let shifts = layout.iter().any(|spot| spot.key == Key::Shift);
                assert_eq!(shifts, reached[at] == KeyPage::Letters, "{lang:?}");
                for spot in layout {
                    match spot.key {
                        Key::Page(page) if !reached.contains(&page) => reached.push(page),
                        Key::Char(c) => {
                            chars.insert(c);
                            if shifts {
                                chars.insert(c.to_ascii_uppercase());
                            }
                        }
                        _ => {}
                    }
                }
                at += 1;
            }
            let ascii: BTreeSet<char> = (' '..='~').collect();
            assert_eq!(chars, ascii, "{lang:?} {kind:?}");
        }
    }
}

#[test]
fn every_page_has_its_keys_once_and_no_two_at_one_place() {
    for (lang, page) in pages() {
        let (cols, rows) = match page {
            KeyPage::Letters => (5, 6),
            KeyPage::Digits => (7, 4),
            KeyPage::Signs => (7, 2),
            KeyPage::Pad => (4, 4),
        };
        let mut taken = BTreeSet::new();
        let mut keys = Vec::new();
        for KeySpot { key, spot, .. } in keys::layout(page, lang) {
            assert!(!keys.contains(&key), "{page:?} {key:?} twice");
            keys.push(key);
            let cells = match spot {
                Spot::Grid {
                    col,
                    row,
                    cols: wide,
                    rows: high,
                } => {
                    assert!(col + wide <= cols && row + high <= rows, "{page:?} {key:?}");
                    (row..row + high)
                        .flat_map(|r| (col..col + wide).map(move |c| format!("{r},{c}")))
                        .collect()
                }
                bottom => vec![format!("{bottom:?}")],
            };
            for cell in cells {
                assert!(taken.insert(cell), "{page:?} {key:?} over another key");
            }
        }
        for needed in [Key::Send, Key::Delete] {
            assert!(keys.contains(&needed), "{page:?} {needed:?}");
        }
    }
}

/// The keys of a page row by row, left to right.
fn wide_rows(page: KeyPage, lang: Lang) -> [Vec<KeySpot>; 4] {
    let mut rows = [const { Vec::new() }; 4];
    for key in keys::layout(page, lang) {
        rows[usize::from(key.wide.row)].push(key);
    }
    for row in &mut rows {
        row.sort_by_key(|key| key.wide.at);
    }
    rows
}

#[test]
fn the_keys_of_a_wide_page_are_side_by_side_in_its_grid() {
    for (lang, page) in pages() {
        for (row, keys) in wide_rows(page, lang).iter().enumerate() {
            let mut free = 0;
            for KeySpot { key, wide, .. } in keys {
                let at = format!("{lang:?} {page:?} row {row}: {key:?}");
                assert!(wide.at >= free, "{at} over the key before");
                assert!(wide.span >= 2, "{at} narrower than a letter");
                free = wide.at + wide.span;
                assert!(free <= keys::WIDE_COLS, "{at} out of the grid");
            }
            // The home row of QWERTY has nine letters, half a key in at both ends.
            let inset = u8::from(row == 1 && page == KeyPage::Letters && lang == Lang::En);
            let digits = page == KeyPage::Signs && row < 2;
            if !digits {
                assert_eq!(keys[0].wide.at, inset, "{lang:?} {page:?} {row}");
                assert_eq!(free, keys::WIDE_COLS - inset, "{lang:?} {page:?} {row}");
            }
        }
    }
}

#[test]
fn the_keys_of_a_strip_are_side_by_side_in_its_grid() {
    for (lang, page) in pages() {
        let mut keys = keys::layout(page, lang);
        // In the header of a strip, out of its rows.
        keys.retain(|spot| spot.key != Key::Send);
        keys.sort_by_key(|spot| (spot.strip.row, spot.strip.at));
        let mut free = (0, 0);
        for KeySpot { key, strip, .. } in keys {
            let at = format!("{lang:?} {page:?}: {key:?}");
            let start = if strip.row == free.0 { free.1 } else { 0 };
            assert!(strip.at >= start, "{at} over the key before");
            assert!(strip.row < 4 && strip.span >= 2, "{at}");
            free = (strip.row, strip.at + strip.span);
            assert!(free.1 <= keys::WIDE_COLS, "{at} out of the grid");
        }
    }
}

#[test]
fn the_letters_of_a_wide_page_are_in_the_rows_of_a_typewriter() {
    let line = |page, lang| {
        wide_rows(page, lang).map(|row| {
            let chars = row.iter().filter_map(|spot| match spot.key {
                Key::Char(c) => Some(c),
                _ => None,
            });
            chars.collect::<String>()
        })
    };
    assert_eq!(
        line(KeyPage::Letters, Lang::En),
        ["qwertyuiop", "asdfghjkl", "zxcvbnm", " ."]
    );
    assert_eq!(
        line(KeyPage::Letters, Lang::Fr),
        ["azertyuiop", "qsdfghjklm", "wxcvbn", " "]
    );
    assert_eq!(line(KeyPage::Digits, Lang::En)[0], "1234567890");
}

#[test]
fn letters_follow_the_language() {
    let first = |lang| Keyboard::new(FieldKind::Name, "").keys(lang)[0].key;
    assert_eq!(first(Lang::En), Key::Char('q'));
    assert_eq!(first(Lang::Fr), Key::Char('a'));
}

#[test]
fn a_long_text_takes_a_second_line() {
    let keyboard = Keyboard::new(FieldKind::Name, "abcdefg");
    let lines = keyboard.lines(45.0, &tens);
    assert_eq!(lines.shown, ["abcd", "efg"]);
    assert_eq!((lines.used, lines.caret_line, lines.caret_x), (2, 1, 30.0));
    let short = Keyboard::new(FieldKind::Name, "ab").lines(45.0, &tens);
    assert_eq!((short.used, short.caret_line, short.caret_x), (1, 0, 20.0));
    let empty = Keyboard::new(FieldKind::Name, "").lines(45.0, &tens);
    assert_eq!((empty.used, empty.caret_x), (1, 0.0));
}

#[test]
fn the_lines_follow_the_cursor() {
    let mut keyboard = Keyboard::new(FieldKind::Name, "aaaabbbbccccd");
    let shown = |keyboard: &Keyboard| {
        let lines = keyboard.lines(40.0, &tens);
        (lines.shown.concat(), lines.caret_line)
    };
    assert_eq!(shown(&keyboard), ("ccccd".to_owned(), 1));
    keyboard.field.place(5);
    assert_eq!(shown(&keyboard), ("aaaabbbb".to_owned(), 1));
    keyboard.field.place(0);
    assert_eq!(shown(&keyboard), ("aaaabbbb".to_owned(), 0));
}

/// The caret has nowhere to go after a full last line: it stays within the field.
#[test]
fn the_caret_stays_in_the_field_at_the_end_of_a_full_line() {
    let lines = Keyboard::new(FieldKind::Name, "abcd").lines(40.0, &tens);
    assert_eq!((lines.used, lines.caret_line, lines.caret_x), (1, 0, 40.0));
}

#[test]
fn a_character_wider_than_the_field_has_its_line() {
    let lines = Keyboard::new(FieldKind::Name, "ab").lines(5.0, &tens);
    assert_eq!(lines.shown, ["a", "b"]);
}

#[test]
fn a_password_is_masked_until_the_eye_is_pressed() {
    let mut keyboard = Keyboard::new(FieldKind::Password, FAMILY);
    typed(&mut keyboard, "ab");
    assert_eq!(keyboard.lines(100.0, &tens).shown[0], "•••");
    keyboard.toggle_reveal();
    assert!(keyboard.revealed());
    assert_eq!(keyboard.lines(100.0, &tens).shown[0], format!("{FAMILY}ab"));
}

#[test]
fn a_touch_puts_the_cursor_at_the_nearest_gap() {
    let touched = |line, x| {
        let mut keyboard = Keyboard::new(FieldKind::Name, "aaaabbbbccccd");
        keyboard.touch((line, x), 40.0, &tens);
        keyboard.field().cursor()
    };
    // The end of the text is shown: lines "cccc" and "d".
    assert_eq!(touched(0, 0.0), 8);
    assert_eq!(touched(0, 4.0), 8);
    assert_eq!(touched(0, 6.0), 9);
    assert_eq!(touched(1, 100.0), 13);
    assert_eq!(touched(9, 0.0), 12);
}

#[test]
fn a_search_is_sent_once_long_enough_and_without_the_spaces_around_it() {
    let search = |min_len, text: &str| Keyboard::new(FieldKind::Search { min_len }, text);
    assert_eq!(search(0, "").press(Key::Send), None, "nothing to search");
    assert_eq!(search(0, "   ").press(Key::Send), None);
    assert_eq!(search(3, " \u{e9}t ").press(Key::Send), None, "two letters");
    let sent = search(3, " \u{e9}t\u{e9} \"x\" ").press(Key::Send);
    assert_eq!(sent.as_deref(), Some("\u{e9}t\u{e9} \"x\""));
}

/// The two lines of a name six characters wide, the cursor at its end.
fn broken(text: &str) -> [String; 2] {
    let lines = Keyboard::new(FieldKind::Name, text).lines(60.0, &tens);
    lines.shown.clone()
}

#[test]
fn a_name_is_broken_between_its_words() {
    assert_eq!(broken("abc de"), ["abc de", ""], "exactly the width");
    assert_eq!(broken("abc def"), ["abc ", "def"]);
    assert_eq!(
        broken("abcdef ghi"),
        ["abcdef", "ghi"],
        "a space at the break"
    );
    assert_eq!(broken("abcd   ef"), ["abcd  ", "ef"], "several spaces");
    assert_eq!(broken("abcdefghi"), ["abcdef", "ghi"], "a word too long");
    let mut long = Keyboard::new(FieldKind::Name, "ab cdefghi");
    long.field.place(0);
    assert_eq!(long.lines(60.0, &tens).shown, ["ab ", "cdefgh"]);
    let accented = Keyboard::new(FieldKind::Name, "\u{c9}lodie M\u{e9}tier").lines(80.0, &tens);
    assert_eq!(accented.shown, ["\u{c9}lodie ", "M\u{e9}tier"]);
}

#[test]
fn a_touch_gives_back_each_place_of_a_broken_text() {
    for text in [
        "abc def",
        "abcdef ghi",
        "abcd    ef",
        "ab cdefghijklm no",
        "  abcdefgh  ",
    ] {
        let mut keyboard = Keyboard::new(FieldKind::Name, text);
        for place in 0..=text.chars().count() {
            keyboard.field.place(place);
            let drawn = keyboard.lines(60.0, &tens);
            assert!(drawn.caret_x <= 60.0, "{text:?} at {place}");
            keyboard.touch((drawn.caret_line, drawn.caret_x), 60.0, &tens);
            let again = keyboard.lines(60.0, &tens);
            assert_eq!(again, drawn, "{text:?} at {place}");
            // The spaces past the edge are all drawn at the edge: a touch there gives the
            // first of them.
            let back = keyboard.field().cursor();
            let past_the_edge = drawn.caret_x == 60.0
                && text
                    .get(back..place)
                    .is_some_and(|between| between.bytes().all(|byte| byte == b' '));
            assert!(
                back == place || past_the_edge,
                "{text:?}: {place} to {back}"
            );
        }
    }
}

#[test]
fn a_touch_past_the_first_line_stays_on_it() {
    for (text, place) in [("abc def", 3), ("abcd   ef", 6), ("abcdefghi", 5)] {
        let mut keyboard = Keyboard::new(FieldKind::Name, text);
        keyboard.touch((0, 1000.0), 60.0, &tens);
        assert_eq!(keyboard.field().cursor(), place, "{text:?}");
        assert_eq!(keyboard.lines(60.0, &tens).caret_line, 0, "{text:?}");
    }
}

/// Where the cursor ends after as many touches at the end of the second line as there are
/// characters, from the start of a text of more than two lines.
fn touched_down(kind: FieldKind, text: &str) -> usize {
    let mut keyboard = Keyboard::new(kind, text);
    keyboard.field.place(0);
    for _ in 0..text.len() {
        keyboard.touch((1, 1000.0), 60.0, &tens);
    }
    keyboard.field().cursor()
}

#[test]
fn touches_alone_go_down_to_the_end_of_a_long_name() {
    assert_eq!(touched_down(FieldKind::Name, "abc def ghi jkl mno"), 19);
}

#[test]
fn touches_alone_go_down_to_the_end_of_a_long_password() {
    assert_eq!(touched_down(FieldKind::Password, "abc def ghi jkl mno"), 19);
}

#[test]
fn the_break_of_a_password_tells_nothing_of_its_spaces() {
    for revealed in [false, true] {
        let mut keyboard = Keyboard::new(FieldKind::Password, "abc def");
        if revealed {
            keyboard.toggle_reveal();
        }
        let lines = keyboard.lines(50.0, &tens);
        let counts = lines.shown.each_ref().map(|line| line.chars().count());
        assert_eq!(counts, [5, 2], "revealed: {revealed}");
    }
}
