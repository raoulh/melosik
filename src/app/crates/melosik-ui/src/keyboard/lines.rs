//! The text of the field split in lines, with the cursor always on one of those shown.

use super::field::{Field, wiped};

/// The lines of the field.
pub const SHOWN: usize = 2;
const MASK: &str = "•";

// What a drop wipes cannot be read back afterwards: a test only sees this count.
#[cfg(test)]
thread_local! {
    pub(super) static WIPED_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Default, PartialEq)]
pub struct Lines {
    pub shown: [String; SHOWN],
    /// How many of them are used: a single one is centred in the field.
    pub used: usize,
    pub caret_line: usize,
    pub caret_x: f32,
}

/// A password shown in clear must not reach the logs.
impl std::fmt::Debug for Lines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lines")
            .field("used", &self.used)
            .field("caret_line", &self.caret_line)
            .field("caret_x", &self.caret_x)
            .finish_non_exhaustive()
    }
}

/// They may hold a password shown in clear.
impl Drop for Lines {
    fn drop(&mut self) {
        self.wipe();
    }
}

impl Lines {
    /// Breaks between any two characters: a password has no words. `measure` gives the width of
    /// a text as drawn.
    pub fn new(field: &Field, masked: bool, width: f32, measure: &dyn Fn(&str) -> f32) -> Self {
        let lines = split(field, masked, width, measure);
        let caret = caret(&lines, field.cursor());
        let first = first_shown(caret.line);
        let mut shown: [String; SHOWN] = Default::default();
        for (to, line) in shown.iter_mut().zip(&lines[first..]) {
            *to = line.concat();
        }
        let before = lines[caret.line][..caret.col].concat();
        let caret_x = measure(&before);
        wiped(before);
        Self {
            shown,
            used: (lines.len() - first).min(SHOWN),
            caret_line: caret.line - first,
            caret_x,
        }
    }

    pub(super) fn wipe(&mut self) -> [Vec<u8>; SHOWN] {
        let left = self
            .shown
            .each_mut()
            .map(|line| wiped(std::mem::take(line)));
        #[cfg(test)]
        WIPED_BYTES.set(WIPED_BYTES.get() + left.iter().map(Vec::len).sum::<usize>());
        left
    }
}

/// The number of characters before the place touched, `x` along the line `line` of those shown.
pub fn touched(
    field: &Field,
    masked: bool,
    width: f32,
    measure: &dyn Fn(&str) -> f32,
    (line, x): (usize, f32),
) -> usize {
    let lines = split(field, masked, width, measure);
    let line = (first_shown(caret(&lines, field.cursor()).line) + line).min(lines.len() - 1);
    let before: usize = lines[..line].iter().map(Vec::len).sum();
    let mut left = 0.0;
    let col = lines[line].iter().position(|c| {
        let char = measure(c);
        let hit = x < left + char / 2.0;
        left += char;
        hit
    });
    before + col.unwrap_or(lines[line].len())
}

struct Caret {
    line: usize,
    col: usize,
}

/// At a break, the cursor is at the start of the next line, before the character it precedes.
fn caret(lines: &[Vec<&str>], cursor: usize) -> Caret {
    let mut col = cursor;
    for (line, chars) in lines.iter().enumerate() {
        if col < chars.len() || line == lines.len() - 1 {
            return Caret { line, col };
        }
        col -= chars.len();
    }
    Caret { line: 0, col: 0 }
}

fn first_shown(caret: usize) -> usize {
    caret.saturating_sub(SHOWN - 1)
}

/// Always at least one line, empty for an empty field.
fn split<'a>(
    field: &'a Field,
    masked: bool,
    width: f32,
    measure: &dyn Fn(&str) -> f32,
) -> Vec<Vec<&'a str>> {
    let mut lines = vec![Vec::new()];
    let mut used = 0.0;
    for char in field.chars() {
        let char = if masked { MASK } else { char };
        let char_width = measure(char);
        let full = used + char_width > width && used > 0.0;
        if full {
            lines.push(Vec::new());
            used = 0.0;
        }
        used += char_width;
        if let Some(line) = lines.last_mut() {
            line.push(char);
        }
    }
    lines
}
