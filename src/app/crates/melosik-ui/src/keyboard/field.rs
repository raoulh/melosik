//! A line of text and its cursor, by characters as they are seen: an accent or an emoji made
//! of several code points is one, and is never cut.

use std::fmt;

use melosik_core::{Password, wipe};
use unicode_segmentation::UnicodeSegmentation;

/// A secret one is wiped when it goes. Its buffer holds the longest password from the start: one
/// that grew would leave a copy behind.
#[derive(PartialEq)]
pub struct Field {
    text: String,
    /// In bytes, always between two characters.
    cursor: usize,
    secret: bool,
}

/// A password must not reach the logs through a state printed whole.
impl fmt::Debug for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("Field");
        if self.secret {
            out.field("count", &self.count());
        } else {
            out.field("text", &self.text).field("cursor", &self.cursor);
        }
        out.finish_non_exhaustive()
    }
}

impl Clone for Field {
    fn clone(&self) -> Self {
        let mut field = Self::new(&self.text, self.secret);
        field.cursor = self.cursor;
        field
    }
}

impl Drop for Field {
    fn drop(&mut self) {
        if self.secret {
            wiped(std::mem::take(&mut self.text));
        }
    }
}

/// The whole buffer, with what a deletion left after the text.
pub(super) fn wiped(text: String) -> Vec<u8> {
    let mut bytes = text.into_bytes();
    bytes.resize(bytes.capacity(), 0);
    wipe(&mut bytes);
    bytes
}

impl Field {
    pub(super) fn secret(&self) -> bool {
        self.secret
    }

    /// The cursor starts at the end. Control characters are dropped: they have no glyph, and a
    /// line feed would break the line.
    pub fn new(text: &str, secret: bool) -> Self {
        let room = if secret { Password::MAX_BYTES } else { 0 };
        let mut kept = String::with_capacity(text.len().max(room));
        kept.extend(text.chars().filter(|c| !c.is_control()));
        Self {
            cursor: kept.len(),
            text: kept,
            secret,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn chars(&self) -> impl Iterator<Item = &str> {
        self.text.graphemes(true)
    }

    pub fn count(&self) -> usize {
        self.chars().count()
    }

    /// What its limit counts: characters, or the bytes of a password.
    pub fn size(&self) -> usize {
        if self.secret {
            self.text.len()
        } else {
            self.count()
        }
    }

    /// The characters before the cursor.
    pub fn cursor(&self) -> usize {
        self.text[..self.cursor].graphemes(true).count()
    }

    /// Whether the text changed: not when it is at its limit.
    pub fn insert(&mut self, c: char, limit: usize) -> bool {
        let more = if self.secret { c.len_utf8() } else { 1 };
        if self.size() + more > limit {
            return false;
        }
        self.text.insert(self.cursor, c);
        self.settle(self.cursor + c.len_utf8());
        true
    }

    /// Removes the character before the cursor; whether there was one.
    pub fn delete(&mut self) -> bool {
        let Some((start, _)) = self.text[..self.cursor].grapheme_indices(true).next_back() else {
            return false;
        };
        self.text.replace_range(start..self.cursor, "");
        self.settle(start);
        true
    }

    pub fn move_by(&mut self, by: i32) {
        let step = by.unsigned_abs() as usize;
        let to = if by < 0 {
            self.cursor().saturating_sub(step)
        } else {
            self.cursor().saturating_add(step)
        };
        self.place(to);
    }

    /// Before the `n`th character, or at the end.
    pub fn place(&mut self, n: usize) {
        self.cursor = self
            .text
            .grapheme_indices(true)
            .nth(n)
            .map_or(self.text.len(), |(at, _)| at);
    }

    /// A change can join its two sides into one character, a letter put before a lone accent:
    /// the cursor then goes after it.
    fn settle(&mut self, at: usize) {
        self.cursor = self
            .text
            .grapheme_indices(true)
            .map(|(start, _)| start)
            .find(|start| *start >= at)
            .unwrap_or(self.text.len());
    }
}
