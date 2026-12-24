//! The key maps, as data: `ui/keyboard.slint` turns a spot into a place on the screen.

use crate::text::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPage {
    Letters,
    /// "123": digits and common signs.
    Digits,
    /// "#+=": the other signs.
    Signs,
    /// The numeric pad of an address. Only opened first: from the letters "123" gives the
    /// digits with the signs, where the "-" of a host name is.
    Pad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Lower case: Shift is applied when it is typed.
    Char(char),
    Shift,
    Delete,
    Page(KeyPage),
    /// Ends an address with the default port.
    Port,
    /// The primary key.
    Send,
}

/// Where a key is: in the grid of its page, or at one of the places of the bottom row, whose
/// keys have their own widths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Grid {
        col: u8,
        row: u8,
        cols: u8,
        rows: u8,
    },
    /// The page keys, left to right.
    First,
    Second,
    Space,
    Delete,
    Send,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySpot {
    pub key: Key,
    pub spot: Spot,
}

/// Rows of characters; the letter pages end with Shift and Delete.
const QWERTY: [&str; 6] = ["qwert", "yuiop", "asdfg", "hjkl.", "zxcv", "bnm"];
const AZERTY: [&str; 6] = ["azert", "yuiop", "qsdfg", "hjklm", "wxc", "vbn"];
const DIGITS: [&str; 4] = ["1234567", "890-_.:", "/@!?#$%", "&*+=,()"];
const SIGNS: [&str; 2] = ["'\";<>[]", "{}\\|^~`"];
const PAD: [&str; 4] = ["123", "456", "789", ".0:"];
const LETTER_COLS: usize = 5;

pub fn layout(page: KeyPage, lang: Lang) -> Vec<KeySpot> {
    match page {
        KeyPage::Letters => letters(match lang {
            Lang::En => &QWERTY,
            Lang::Fr => &AZERTY,
        }),
        KeyPage::Digits => signs(&DIGITS, KeyPage::Signs),
        KeyPage::Signs => signs(&SIGNS, KeyPage::Digits),
        KeyPage::Pad => {
            let mut keys = chars(&PAD);
            keys.extend([
                grid(Key::Delete, 3, 0, 1, 2),
                grid(Key::Page(KeyPage::Letters), 3, 2, 1, 1),
                at(Key::Send, Spot::Send),
                at(Key::Port, Spot::Space),
            ]);
            keys
        }
    }
}

fn letters(rows: &[&str; 6]) -> Vec<KeySpot> {
    let mut keys = chars(rows);
    for (key, row) in [(Key::Shift, 4), (Key::Delete, 5)] {
        let col = rows[row].chars().count();
        // What is left of the row, a single wide key.
        let cols = LETTER_COLS - col;
        keys.push(grid(key, col as u8, row as u8, cols as u8, 1));
    }
    keys.extend([
        at(Key::Page(KeyPage::Digits), Spot::First),
        at(Key::Char(' '), Spot::Space),
        at(Key::Send, Spot::Send),
    ]);
    keys
}

fn signs(rows: &[&str], other: KeyPage) -> Vec<KeySpot> {
    let mut keys = chars(rows);
    keys.extend([
        at(Key::Page(KeyPage::Letters), Spot::First),
        at(Key::Page(other), Spot::Second),
        at(Key::Char(' '), Spot::Space),
        at(Key::Delete, Spot::Delete),
        at(Key::Send, Spot::Send),
    ]);
    keys
}

fn chars(rows: &[&str]) -> Vec<KeySpot> {
    let row = |(row, line): (usize, &&str)| {
        let key = |(col, c)| grid(Key::Char(c), col as u8, row as u8, 1, 1);
        line.chars().enumerate().map(key).collect::<Vec<_>>()
    };
    rows.iter().enumerate().flat_map(row).collect()
}

fn grid(key: Key, col: u8, row: u8, cols: u8, rows: u8) -> KeySpot {
    let spot = Spot::Grid {
        col,
        row,
        cols,
        rows,
    };
    at(key, spot)
}

fn at(key: Key, spot: Spot) -> KeySpot {
    KeySpot { key, spot }
}
