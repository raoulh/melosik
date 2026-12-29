//! The on-screen keyboard: what is typed, the state of the keys and what the field shows.
//! No screen here; `ui/keyboard.slint` draws it.

pub mod address;
pub mod field;
pub mod keys;
pub mod lines;

use field::Field;
use keys::{Key, KeyPage, KeySpot};
use melosik_core::{MAX_SEARCH_WORDS, Password, playlist_file_name};

use crate::text::{Label, Lang};

/// What the text is for: its limit, the page it opens on and when it can be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Name,
    Password,
    Address,
    Playlist,
    Search { min_len: u32 },
}

impl FieldKind {
    /// In the unit of [`Field::size`].
    pub fn limit(self) -> usize {
        match self {
            // LMS sets none: about what the two lines of the field hold.
            FieldKind::Name | FieldKind::Playlist => 63,
            FieldKind::Password => Password::MAX_BYTES,
            FieldKind::Address => address::HOST_MAX + ":65535".len(),
            // In bytes where it is kept: the same number, the keys being ASCII.
            FieldKind::Search { .. } => MAX_SEARCH_WORDS,
        }
    }

    pub fn start_page(self) -> KeyPage {
        match self {
            FieldKind::Name
            | FieldKind::Password
            | FieldKind::Playlist
            | FieldKind::Search { .. } => KeyPage::Letters,
            FieldKind::Address => KeyPage::Pad,
        }
    }

    fn can_send(self, field: &Field) -> bool {
        match self {
            FieldKind::Name | FieldKind::Address => !field.text().trim().is_empty(),
            FieldKind::Password => field.size() >= Password::MIN_BYTES,
            FieldKind::Playlist => !playlist_file_name(field.text().trim()).trim().is_empty(),
            FieldKind::Search { min_len } => {
                field.text().trim().chars().count() >= min_len.max(1) as usize
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keyboard {
    kind: FieldKind,
    field: Field,
    page: KeyPage,
    shift: bool,
    revealed: bool,
    /// The address was refused as it stands: cleared by the next change of the text.
    refused: bool,
    held: bool,
    note: Option<Label>,
}

impl Keyboard {
    pub fn new(kind: FieldKind, text: &str) -> Self {
        Self {
            kind,
            field: Field::new(text, kind == FieldKind::Password),
            page: kind.start_page(),
            shift: false,
            revealed: false,
            refused: false,
            held: false,
            note: None,
        }
    }

    pub fn kind(&self) -> FieldKind {
        self.kind
    }

    pub fn page(&self) -> KeyPage {
        self.page
    }

    pub fn shift(&self) -> bool {
        self.shift
    }

    pub fn revealed(&self) -> bool {
        self.revealed
    }

    pub fn refused(&self) -> bool {
        self.refused
    }

    pub fn field(&self) -> &Field {
        &self.field
    }

    pub fn keys(&self, lang: Lang) -> Vec<KeySpot> {
        keys::layout(self.page, lang)
    }

    /// Whether the primary key acts.
    pub fn can_send(&self) -> bool {
        !self.refused && !self.held && self.kind.can_send(&self.field)
    }

    /// The size of the text out of its limit, for the kinds where it is worth telling.
    pub fn counter(&self) -> Option<(usize, usize)> {
        let told = match self.kind {
            FieldKind::Name | FieldKind::Password | FieldKind::Playlist => true,
            FieldKind::Address | FieldKind::Search { .. } => false,
        };
        told.then(|| (self.field.size(), self.kind.limit()))
    }

    /// The text to send, when the key sends it.
    pub fn press(&mut self, key: Key) -> Option<String> {
        if self.held {
            return None;
        }
        match key {
            Key::Char(c) => {
                let c = if self.shift {
                    c.to_ascii_uppercase()
                } else {
                    c
                };
                self.shift = false;
                self.edit(|field, limit| field.insert(c, limit));
            }
            Key::Shift => self.shift = !self.shift,
            Key::Delete => self.edit(|field, _| field.delete()),
            Key::Port => self.edit(|field, limit| {
                let host = field.text().split(':').next().unwrap_or_default();
                if host.is_empty() {
                    return false;
                }
                let text = format!("{host}:{}", address::DEFAULT_PORT);
                let next = Field::new(&text, false);
                let fits = next.count() <= limit && next.text() != field.text();
                if fits {
                    *field = next;
                }
                fits
            }),
            Key::Page(page) => {
                self.page = page;
                self.shift = false;
            }
            Key::Send => return self.send(),
        }
        None
    }

    fn edit(&mut self, change: impl FnOnce(&mut Field, usize) -> bool) {
        if change(&mut self.field, self.kind.limit()) {
            self.refused = false;
            self.note = None;
        }
    }

    fn send(&mut self) -> Option<String> {
        if !self.can_send() {
            return None;
        }
        self.note = None;
        let text = self.field.text();
        match self.kind {
            FieldKind::Password => Some(text.to_owned()),
            FieldKind::Name | FieldKind::Playlist | FieldKind::Search { .. } => {
                Some(text.trim().to_owned())
            }
            FieldKind::Address => {
                self.refused = address::parse(text).is_err();
                (!self.refused).then(|| text.trim().to_owned())
            }
        }
    }

    /// Takes no key while what was sent has no answer.
    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    /// Why what was sent did not go through. Unlike a refused text, the same can be sent again.
    pub fn explain(&mut self, why: Label) {
        self.note = Some(why);
    }

    pub fn note(&self) -> Option<Label> {
        self.note
    }

    pub fn toggle_reveal(&mut self) {
        self.revealed = !self.revealed;
    }

    pub fn hide(&mut self) {
        self.revealed = false;
    }

    /// By characters: a notch of the knob is one.
    pub fn move_cursor(&mut self, by: i32) {
        self.field.move_by(by);
    }

    /// The field as drawn, split in lines `width` wide.
    pub fn lines(&self, width: f32, measure: &dyn Fn(&str) -> f32) -> lines::Lines {
        lines::Lines::new(&self.field, self.masked(), width, measure)
    }

    /// A touch in the field, `x` along one of the lines shown: the cursor goes there.
    pub fn touch(&mut self, at: (usize, f32), width: f32, measure: &dyn Fn(&str) -> f32) {
        let n = lines::touched(&self.field, self.masked(), width, measure, at);
        self.field.place(n);
    }

    fn masked(&self) -> bool {
        self.kind == FieldKind::Password && !self.revealed
    }
}

#[cfg(test)]
mod tests;
