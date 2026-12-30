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

/// Where a key is on a square screen: in the grid of its page, or at one of the places of the
/// bottom row, whose keys have their own widths.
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

/// Where a key is on a wide screen or a strip: four rows of [`WIDE_COLS`] half columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wide {
    pub row: u8,
    pub at: u8,
    pub span: u8,
}

pub const WIDE_COLS: u8 = 20;

const NOWHERE: Wide = Wide {
    row: 0,
    at: 0,
    span: 0,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySpot {
    pub key: Key,
    pub spot: Spot,
    pub wide: Wide,
    pub strip: Wide,
}

/// Rows of characters; the letter pages end with Shift and Delete.
const QWERTY: [&str; 6] = ["qwert", "yuiop", "asdfg", "hjkl.", "zxcv", "bnm"];
const AZERTY: [&str; 6] = ["azert", "yuiop", "qsdfg", "hjklm", "wxc", "vbn"];
const DIGITS: [&str; 4] = ["1234567", "890-_.:", "/@!?#$%", "&*+=,()"];
const SIGNS: [&str; 2] = ["'\";<>[]", "{}\\|^~`"];
const PAD: [&str; 4] = ["123", "456", "789", ".0:"];
const LETTER_COLS: usize = 5;

/// The same characters in the rows of a wide screen, each with the half column it starts at.
type WideRows = [(&'static str, u8); 4];
const WIDE_QWERTY: WideRows = [
    ("qwertyuiop", 0),
    ("asdfghjkl", 1),
    ("zxcvbnm", 3),
    (".", 13),
];
const WIDE_AZERTY: WideRows = [("azertyuiop", 0), ("qsdfghjklm", 0), ("wxcvbn", 3), ("", 0)];
const WIDE_DIGITS: WideRows = [
    ("1234567890", 0),
    ("-_:/@!?#$%", 0),
    ("&*+=,()", 3),
    (".", 13),
];
const WIDE_SIGNS: WideRows = [("'\";<>[]", 3), ("{}\\|^~`", 3), ("", 0), ("", 0)];
const WIDE_PAD: WideRows = [("123", 0), ("456", 0), ("789", 0), (".0:", 0)];

/// The order of the keys is the same for every form: a key is known by its index.
pub fn layout(page: KeyPage, lang: Lang) -> Vec<KeySpot> {
    let mut keys = square(page, lang);
    for spot in &mut keys {
        spot.wide = wide(page, lang, spot.key);
        spot.strip = strip(page, lang, spot.key);
    }
    keys
}

fn wide(page: KeyPage, lang: Lang, key: Key) -> Wide {
    let (rows, char_span) = match (page, lang) {
        (KeyPage::Letters, Lang::En) => (WIDE_QWERTY, 2),
        (KeyPage::Letters, Lang::Fr) => (WIDE_AZERTY, 2),
        (KeyPage::Digits, _) => (WIDE_DIGITS, 2),
        (KeyPage::Signs, _) => (WIDE_SIGNS, 2),
        (KeyPage::Pad, _) => (WIDE_PAD, 5),
    };
    let spot = |row, at, span| Wide { row, at, span };
    match (key, page) {
        (Key::Char(c), _) => (0..)
            .zip(rows)
            .find_map(|(row, (line, start))| {
                let col = u8::try_from(line.find(c)?).ok()?;
                Some(spot(row, start + col * char_span, char_span))
            })
            // Only the space is in no row: it goes up to the "." of its row, or to Send.
            .unwrap_or(spot(3, 4, if rows[3].1 == 0 { 11 } else { 9 })),
        (Key::Delete, KeyPage::Pad) => spot(0, 15, 5),
        (Key::Page(_), KeyPage::Pad) => spot(1, 15, 5),
        (Key::Port, _) => spot(2, 15, 5),
        (Key::Send, _) => spot(3, 15, 5),
        // What the letters leave of their row.
        (Key::Delete, _) => {
            let (line, start) = rows[2];
            let at = if line.is_empty() {
                17
            } else {
                start + line.len() as u8 * char_span
            };
            spot(2, at, WIDE_COLS - at)
        }
        (Key::Page(KeyPage::Letters), _) | (Key::Page(_), KeyPage::Letters) => spot(3, 0, 4),
        (Key::Shift | Key::Page(_), _) => spot(2, 0, 3),
    }
}

/// The rows of the wide form, without the primary key: a strip has it in the header, at a place
/// of its own.
fn strip(page: KeyPage, lang: Lang, key: Key) -> Wide {
    let place = wide(page, lang, key);
    let spot = |row, at, span| Wide { row, at, span };
    match (page, key) {
        (_, Key::Send) => NOWHERE,
        // Under a Delete that is two rows high.
        (KeyPage::Pad, Key::Page(_) | Key::Port) => spot(place.row + 1, place.at, place.span),
        (KeyPage::Pad, _) => place,
        (KeyPage::Letters, Key::Char('.')) => spot(1, 18, 2),
        (KeyPage::Digits, Key::Char('.')) => spot(3, 15, 5),
        (KeyPage::Digits, Key::Char(' ')) => spot(3, 3, 12),
        (_, Key::Char(' ')) => spot(3, 3, 17),
        // Every line of ten starts at the edge, that of nine letters too: the dot ends it.
        (KeyPage::Letters, Key::Char(_)) if place.row == 1 => spot(1, place.at & !1, 2),
        (_, Key::Page(_)) if place.row == 3 => spot(3, 0, 3),
        _ => place,
    }
}

fn square(page: KeyPage, lang: Lang) -> Vec<KeySpot> {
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
    KeySpot {
        key,
        spot,
        wide: NOWHERE,
        strip: NOWHERE,
    }
}
