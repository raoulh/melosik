//! The words of a search while they are typed. What they find is in `browse/search.rs`.

use melosik_core::Words;

use super::Model;
use crate::keyboard::keys::Key;
use crate::keyboard::{FieldKind, Keyboard};

#[derive(Clone, Debug, Default)]
pub(super) struct SearchState {
    /// None while the page is closed.
    typing: Option<Typing>,
    sent: Option<Words>,
}

#[derive(Clone, Debug)]
struct Typing {
    keyboard: Keyboard,
    hint: String,
}

impl SearchState {
    pub(super) fn typing(&self) -> Option<&Keyboard> {
        self.typing.as_ref().map(|t| &t.keyboard)
    }

    pub(super) fn typing_mut(&mut self) -> Option<&mut Keyboard> {
        self.typing.as_mut().map(|t| &mut t.keyboard)
    }

    pub(super) fn hint(&self) -> Option<&str> {
        self.typing.as_ref().map(|t| t.hint.as_str())
    }
}

impl Model {
    /// `words` are those the field already holds.
    pub fn search_open(&mut self, words: &str, hint: &str, min_len: u32) {
        self.search = SearchState {
            typing: Some(Typing {
                keyboard: Keyboard::new(FieldKind::Search { min_len }, words),
                hint: hint.to_owned(),
            }),
            sent: None,
        };
    }

    /// A past search, done again at once. Words this field is too short for stay in it.
    pub fn search_again(&mut self, words: &str) {
        let Some(typing) = &mut self.search.typing else {
            return;
        };
        typing.keyboard = Keyboard::new(typing.keyboard.kind(), words);
        self.search.sent = typing.keyboard.press(Key::Send).map(Words::from);
    }

    /// The page was left: what was typed is dropped.
    pub fn search_leave(&mut self) {
        self.search.typing = None;
    }

    pub(super) fn search_send(&mut self, words: String) {
        self.search.sent = Some(words.into());
    }

    /// The words sent, once.
    pub fn search_taken(&mut self) -> Option<Words> {
        self.search.sent.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Page;
    use crate::text::Lang;
    use std::time::Duration;

    fn press(model: &mut Model, key: Key) {
        let keys = model.keyboard().unwrap().keys(Lang::En);
        let index = keys.iter().position(|spot| spot.key == key).unwrap();
        assert_eq!(model.keyboard_press(index, Duration::ZERO), None);
    }

    #[test]
    fn a_search_is_taken_once_and_the_page_left_drops_what_was_typed() {
        let mut model = Model::new(Lang::En, "");
        assert!(model.keyboard().is_none());
        model.search_open("daft", "Search…", 0);
        assert_eq!(model.keyboard_page(), Page::Search);
        assert_eq!(model.keyboard_placeholder(), "Search…");
        press(&mut model, Key::Char(' '));
        press(&mut model, Key::Char('p'));
        assert_eq!(model.search_taken(), None, "typed, not sent");
        press(&mut model, Key::Send);
        assert_eq!(model.search_taken(), Some("daft p".into()));
        assert_eq!(model.search_taken(), None);
        model.search_leave();
        assert!(model.keyboard().is_none());
        model.search_open("", "Artists", 0);
        assert_eq!(model.keyboard().unwrap().field().text(), "");
        assert_eq!(model.keyboard_placeholder(), "Artists");
    }

    #[test]
    fn nothing_is_sent_under_the_length_the_server_asks() {
        let mut model = Model::new(Lang::En, "");
        model.search_open("a ", "", 2);
        assert!(
            !model.keyboard().unwrap().can_send(),
            "a space is no letter"
        );
        press(&mut model, Key::Send);
        assert_eq!(model.search_taken(), None);
        press(&mut model, Key::Char('b'));
        assert!(model.keyboard().unwrap().can_send());
        // The server asks nothing: an empty search still finds the whole library.
        model.search_open(" ", "", 0);
        assert!(!model.keyboard().unwrap().can_send());
    }

    #[test]
    fn a_past_search_is_sent_at_once_unless_it_is_too_short() {
        let mut model = Model::new(Lang::En, "");
        model.search_again("daft punk");
        assert_eq!(model.search_taken(), None, "no search is typed");
        model.search_open("jus", "Artists", 3);
        model.search_again("daft punk");
        assert_eq!(model.keyboard().unwrap().field().text(), "daft punk");
        assert_eq!(model.search_taken(), Some("daft punk".into()));
        model.search_again("u2");
        assert_eq!(model.keyboard().unwrap().field().text(), "u2");
        assert_eq!(model.search_taken(), None);
        press(&mut model, Key::Char('b'));
        press(&mut model, Key::Send);
        assert_eq!(model.search_taken(), Some("u2b".into()));
        assert_eq!(model.keyboard_placeholder(), "Artists");
    }
}
