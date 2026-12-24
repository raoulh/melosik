//! The on-screen keyboard: what is typed, the state of the keys and what the field shows.
//! No screen here; `ui/keyboard.slint` draws it.

pub mod address;
pub mod field;
pub mod keys;
pub mod lines;

use field::Field;
use keys::{Key, KeyPage, KeySpot};
use melosik_core::Password;

use crate::text::Lang;

/// What the text is for: its limit, the page it opens on and when it can be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Name,
    Password,
    Address,
}

impl FieldKind {
    /// In the unit of [`Field::size`].
    pub fn limit(self) -> usize {
        match self {
            // LMS sets none: about what the two lines of the field hold.
            FieldKind::Name => 63,
            FieldKind::Password => Password::MAX_BYTES,
            FieldKind::Address => address::HOST_MAX + ":65535".len(),
        }
    }

    pub fn start_page(self) -> KeyPage {
        match self {
            FieldKind::Name | FieldKind::Password => KeyPage::Letters,
            FieldKind::Address => KeyPage::Pad,
        }
    }

    fn can_send(self, field: &Field) -> bool {
        match self {
            FieldKind::Name | FieldKind::Address => !field.text().trim().is_empty(),
            FieldKind::Password => field.size() >= Password::MIN_BYTES,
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
        !self.refused && self.kind.can_send(&self.field)
    }

    /// "n/63", for the kinds whose limit is worth counting.
    pub fn counter(&self) -> Option<(usize, usize)> {
        (self.kind == FieldKind::Password).then(|| (self.field.size(), self.kind.limit()))
    }

    /// The text to send, when the key sends it.
    pub fn press(&mut self, key: Key) -> Option<String> {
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
        }
    }

    fn send(&mut self) -> Option<String> {
        if !self.can_send() {
            return None;
        }
        let text = self.field.text();
        match self.kind {
            FieldKind::Password => Some(text.to_owned()),
            FieldKind::Name => Some(text.trim().to_owned()),
            FieldKind::Address => {
                self.refused = address::parse(text).is_err();
                (!self.refused).then(|| text.trim().to_owned())
            }
        }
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
