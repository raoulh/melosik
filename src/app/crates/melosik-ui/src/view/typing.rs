//! The keyboard, whatever the page that opened it.

use melosik_core::UiCommand;

use super::Model;
use crate::keyboard::Keyboard;
use crate::text::Label;

impl Model {
    /// The keyboard shown, if any. A page that asks for a text adds its own here.
    pub fn keyboard(&self) -> Option<&Keyboard> {
        self.name.typing()
    }

    pub fn keyboard_mut(&mut self) -> Option<&mut Keyboard> {
        self.name.typing_mut()
    }

    /// What the empty field says.
    pub fn keyboard_placeholder(&self) -> String {
        self.lang.label(Label::PlayerNameHint).to_owned()
    }

    /// Whether the knob moves the cursor. The ring screen and the night clock cover the
    /// keyboard.
    pub fn keyboard_knob(&self) -> bool {
        self.keyboard().is_some() && !self.ringing() && !self.asleep
    }

    /// The key at `index` of the page shown: the request it sends, for the primary key.
    pub fn keyboard_press(&mut self, index: usize) -> Option<UiCommand> {
        let lang = self.lang;
        let keyboard = self.keyboard_mut()?;
        let key = keyboard.keys(lang).get(index)?.key;
        let text = keyboard.press(key)?;
        Some(self.name_send(text))
    }

    /// The queue to the io thread was full.
    pub fn keyboard_refused(&mut self) {
        self.name_refused();
    }
}
