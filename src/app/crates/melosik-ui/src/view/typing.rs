//! The keyboard, whatever the page that opened it.

use std::time::Duration;

use melosik_core::UiCommand;

use super::Model;
use crate::Page;
use crate::keyboard::Keyboard;
use crate::text::Label;

impl Model {
    /// The keyboard shown, if any. A page that asks for a text adds its own here.
    pub fn keyboard(&self) -> Option<&Keyboard> {
        let server = self.name.typing().or_else(|| self.server.typing());
        let network = server.or_else(|| self.network.typing());
        network.or_else(|| self.playlist.typing())
    }

    /// The page the keyboard shown belongs to, and moves with.
    pub fn keyboard_page(&self) -> Page {
        if self.server.typing().is_some() {
            Page::Server
        } else if self.network.typing().is_some() {
            Page::Network
        } else if self.playlist.typing().is_some() {
            Page::PlaylistName
        } else {
            Page::PlayerName
        }
    }

    pub fn keyboard_mut(&mut self) -> Option<&mut Keyboard> {
        let server = self.name.typing_mut().or_else(|| self.server.typing_mut());
        let network = server.or_else(|| self.network.typing_mut());
        network.or_else(|| self.playlist.typing_mut())
    }

    /// What the empty field says.
    pub fn keyboard_placeholder(&self) -> String {
        if let Some(network) = self.network.typing_for() {
            return self.lang.password_for(&network.to_string());
        }
        let label = match self.keyboard_page() {
            Page::Server => Label::EnterAddress,
            Page::PlaylistName => Label::PlaylistName,
            _ => Label::PlayerNameHint,
        };
        self.lang.label(label).to_owned()
    }

    /// Whether the knob moves the cursor. The ring screen, the night clock and
    /// a confirmation cover the keyboard.
    pub fn keyboard_knob(&self) -> bool {
        self.keyboard().is_some() && !self.ringing() && !self.at_rest() && !self.playlist.asking()
    }

    /// The key at `index` of the page shown: the request it sends, for the primary key. The
    /// network page queues its own.
    pub fn keyboard_press(&mut self, index: usize, at: Duration) -> Option<UiCommand> {
        let lang = self.lang;
        let keyboard = self.keyboard_mut()?;
        let key = keyboard.keys(lang).get(index)?.key;
        let text = keyboard.press(key)?;
        match self.keyboard_page() {
            Page::Server => self.server_send(text),
            Page::PlaylistName => self.playlist_send(text),
            Page::Network => {
                self.network_send(text, at);
                None
            }
            _ => Some(self.name_send(text)),
        }
    }

    /// The queue to the io thread was full: only the page that sent has a request under way.
    pub fn keyboard_refused(&mut self) {
        self.name_refused();
        self.server_refused();
        self.playlist_refused();
    }
}
