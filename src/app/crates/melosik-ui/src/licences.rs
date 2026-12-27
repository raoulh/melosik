//! The licences of what is in the binary, and their texts cut into the lines of a page.

use slint::SharedString;
use slint::private_unstable_api::re_exports::BitmapFont;

use crate::text::{Label, Lang};

/// A proper name reads the same in every language.
enum Name {
    Proper(&'static str),
    Label(Label),
}

pub(crate) struct Licence {
    name: Name,
    /// The SPDX identifier, or the name people know it by.
    pub(crate) licence: &'static str,
    /// As its authors publish it.
    pub(crate) text: &'static str,
}

impl Licence {
    pub(crate) fn name(&self, lang: Lang) -> &'static str {
        match self.name {
            Name::Proper(name) => name,
            Name::Label(label) => lang.label(label),
        }
    }
}

const LGPL_2_1: &str = include_str!("../licences/alsa-lib.txt");

/// What is in the binary first, then the system libraries it is linked with whose licence is
/// not a permissive one.
pub(crate) const LICENCES: [Licence; 8] = [
    Licence {
        name: Name::Proper("Melosik"),
        licence: "GPL-3.0-or-later",
        text: include_str!("../../../../../LICENSE"),
    },
    Licence {
        name: Name::Proper("Slint"),
        licence: "GPL-3.0-only",
        text: include_str!("../licences/slint.txt"),
    },
    Licence {
        name: Name::Proper("Symphonia"),
        licence: "MPL-2.0",
        text: include_str!("../licences/symphonia.txt"),
    },
    Licence {
        name: Name::Proper("Opus"),
        licence: "BSD-3-Clause",
        text: include_str!("../licences/opus.txt"),
    },
    Licence {
        name: Name::Label(Label::AlsaLibrary),
        licence: "LGPL-2.1",
        text: LGPL_2_1,
    },
    Licence {
        name: Name::Label(Label::CantarellFont),
        licence: "SIL OFL 1.1",
        text: include_str!("../fonts/OFL.txt"),
    },
    Licence {
        name: Name::Label(Label::GnuCLibrary),
        licence: "LGPL-2.1",
        text: LGPL_2_1,
    },
    Licence {
        name: Name::Proper("libudev"),
        licence: "LGPL-2.1",
        text: LGPL_2_1,
    },
];

/// Width of the text and size of its font, in the SPEC's pixels at 720.
const WIDTH: i64 = 656;
const PIXEL_SIZE: i16 = 30;

/// A source line shorter than this ends where its author meant it to: the next word had room.
const SHORT_LINE: usize = 60;

/// Cuts a text into the lines of the page, once for every screen: the glyphs of the smaller and
/// larger sizes are never wider, in proportion, than the ones measured here.
pub(crate) fn lines(text: &str) -> Vec<SharedString> {
    let measure = Measure::new(&crate::fonts::LICENCE);
    let mut lines = Vec::new();
    for paragraph in paragraphs(text) {
        if !lines.is_empty() {
            lines.push(SharedString::default());
        }
        for sentence in &paragraph {
            measure.wrap(sentence, &mut lines);
        }
    }
    lines
}

/// The paragraphs, each made of the lines that start on their own. The files are wrapped for a
/// terminal, near twice as wide as the page: their line ends are not kept, except the ones that
/// carry a meaning.
fn paragraphs(text: &str) -> Vec<Vec<String>> {
    let mut paragraphs = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut previous = String::new();
    for source in text.lines() {
        let line = unframed(source)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if line.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            previous.clear();
            continue;
        }
        match current.last_mut() {
            Some(last) if !starts_alone(&line, &previous) => {
                last.push(' ');
                last.push_str(&line);
            }
            _ => current.push(line.clone()),
        }
        previous = line;
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    paragraphs
}

/// The Mozilla licence draws a frame of stars around two of its sections: its sides would fall
/// in the middle of the wrapped lines.
fn unframed(line: &str) -> &str {
    let line = line.trim();
    if is_rule(line) {
        return line;
    }
    line.strip_prefix('*')
        .and_then(|l| l.strip_suffix('*'))
        .unwrap_or(line)
}

fn starts_alone(line: &str, previous: &str) -> bool {
    let first = line.split(' ').next().unwrap_or_default();
    let numbered = first.len() <= 4 && first.ends_with([')', '.']) && first.len() < line.len();
    first == "-"
        || numbered
        || is_rule(line)
        || is_rule(previous)
        || previous.ends_with('>')
        || previous.chars().count() + 1 + first.chars().count() <= SHORT_LINE
}

/// A line drawn with one sign, not made of words.
fn is_rule(line: &str) -> bool {
    let mut chars = line.chars();
    let first = chars.next();
    line.len() > 2
        && first.is_some_and(|c| c.is_ascii_punctuation())
        && chars.all(|c| Some(c) == first)
}

struct Measure {
    /// Advances in 1/64 px, in the order of the characters.
    glyphs: Vec<(char, i64)>,
}

impl Measure {
    fn new(font: &BitmapFont) -> Self {
        let sizes = font.glyphs.as_slice();
        let glyphs = sizes
            .iter()
            .find(|g| g.pixel_size == PIXEL_SIZE)
            .map(|g| g.glyph_data.as_slice())
            .unwrap_or_default();
        let advances = glyphs.iter().map(|g| i64::from(g.x_advance));
        let chars = font.character_map.as_slice().iter().copied();
        Self {
            glyphs: chars.zip(advances).collect(),
        }
    }

    fn char(&self, c: char) -> i64 {
        match self.glyphs.binary_search_by_key(&c, |g| g.0) {
            Ok(at) => self.glyphs.get(at).map_or(0, |g| g.1),
            Err(_) => 0,
        }
    }

    fn text(&self, text: &str) -> i64 {
        text.chars().map(|c| self.char(c)).sum()
    }

    fn wrap(&self, sentence: &str, lines: &mut Vec<SharedString>) {
        const ROOM: i64 = WIDTH * 64;
        let space = self.char(' ');
        let mut row = String::new();
        let mut used = 0;
        for word in sentence.split(' ') {
            let width = self.text(word);
            if !row.is_empty() && used + space + width <= ROOM {
                row.push(' ');
                row.push_str(word);
                used += space + width;
                continue;
            }
            if !row.is_empty() {
                lines.push(row.as_str().into());
                row.clear();
            }
            used = 0;
            for c in word.chars() {
                let width = self.char(c);
                if used + width > ROOM {
                    lines.push(row.as_str().into());
                    row.clear();
                    used = 0;
                    if is_rule(word) {
                        // One line of the page is as good a rule as two.
                        break;
                    }
                }
                row.push(c);
                used += width;
            }
        }
        if !row.is_empty() {
            lines.push(row.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> Vec<String> {
        lines(text).iter().map(ToString::to_string).collect()
    }

    /// What is said, without the rules and the frames around it.
    fn words(text: &str) -> Vec<&str> {
        text.split_whitespace()
            .filter(|w| *w != "*" && !is_rule(w))
            .collect()
    }

    #[test]
    fn every_text_is_shown_to_its_last_word() {
        for licence in &LICENCES {
            let name = licence.name(Lang::En);
            let lines = shown(licence.text);
            assert!(words(licence.text).len() > 200, "{name}: not a licence");
            assert_eq!(words(&lines.join("\n")), words(licence.text), "{name}");
        }
    }

    #[test]
    fn every_character_of_the_texts_has_its_glyph() {
        let known = crate::fonts::LICENCE.character_map.as_slice();
        for licence in &LICENCES {
            for c in licence.text.chars().filter(|c| !c.is_control()) {
                assert!(known.contains(&c), "{}: {c:?}", licence.licence);
            }
        }
        let measure = Measure::new(&crate::fonts::LICENCE);
        assert!(measure.char('m') > measure.char('i'));
    }

    #[test]
    fn no_line_is_wider_than_the_page_at_any_embedded_size() {
        let font = &crate::fonts::LICENCE;
        for sizes in font.glyphs.as_slice() {
            let measure = Measure {
                glyphs: font
                    .character_map
                    .as_slice()
                    .iter()
                    .copied()
                    .zip(
                        sizes
                            .glyph_data
                            .as_slice()
                            .iter()
                            .map(|g| i64::from(g.x_advance)),
                    )
                    .collect(),
            };
            for licence in &LICENCES {
                for line in shown(licence.text) {
                    // side / 720 = the exact size / 30, and the sizes are truncated.
                    let side = match sizes.pixel_size {
                        16 => 400,
                        20 => 480,
                        30 => 720,
                        45 => 1080,
                        other => panic!("{other}"),
                    };
                    assert!(measure.text(&line) * 720 <= WIDTH * 64 * side, "{line}");
                }
            }
        }
    }

    #[test]
    fn the_line_ends_of_the_file_are_kept_only_where_they_mean_something() {
        let text = "  9. A title of its own.\n\n  A first line that was cut by its author at the \
                    width of a terminal and\nits end.\n(a) an item that is cut by its author at \
                    the width of a terminal and\n    its end; or\n(b) another.\n";
        assert_eq!(
            paragraphs(text),
            [
                vec!["9. A title of its own."],
                vec![
                    "A first line that was cut by its author at the width of a terminal and its \
                     end.",
                    "(a) an item that is cut by its author at the width of a terminal and its \
                     end; or",
                    "(b) another.",
                ],
            ]
        );
    }

    #[test]
    fn a_frame_keeps_its_edges_and_loses_its_sides() {
        let edge = "*".repeat(72);
        let text = format!(
            "{edge}\n*                *\n*  7. Limitation *\n*  ------------- *\n*                *\n{edge}\n"
        );
        let lines = shown(&text);
        assert_eq!(lines.len(), 6, "{lines:?}");
        assert_eq!(&lines[1..5], ["", "7. Limitation", "-------------", ""]);
        assert!(is_rule(&lines[0]) && lines[0].len() < edge.len());
        assert_eq!(lines[5], lines[0]);
    }

    #[test]
    fn a_word_wider_than_the_page_is_cut_and_not_lost() {
        let word = "https://example.org/".to_owned() + &"path".repeat(30);
        let lines = shown(&format!("At {word}"));
        assert_eq!(lines[0], "At");
        assert!(lines.len() > 3);
        assert_eq!(lines[1..].concat(), word);
    }

    /// The licences that ask for their name and their text beside the binary: `deny.toml` lets
    /// them in, a row says it.
    #[test]
    fn every_copyleft_licence_let_into_the_binary_has_its_row() {
        let allowed = include_str!("../../../deny.toml");
        let copyleft: Vec<&str> = allowed
            .split('"')
            .filter(|w| {
                ["GPL-", "LGPL-", "AGPL-", "MPL-", "EUPL-"]
                    .iter()
                    .any(|p| w.starts_with(p))
            })
            .collect();
        assert!(copyleft.len() >= 3, "{copyleft:?}");
        for licence in copyleft {
            assert!(LICENCES.iter().any(|l| l.licence == licence), "{licence}");
        }
    }
}
