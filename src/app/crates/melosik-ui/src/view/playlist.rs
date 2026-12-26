//! The playlist name page: the name typed for the queue, its save under way and how it ended.

use melosik_core::{
    Lane, LmsAction, LmsAnswer, LmsFailure, LmsReply, LmsRequest, QueueSaved, Tickets, UiCommand,
    playlist_file_name,
};

use super::Model;
use crate::ConfirmData;
use crate::keyboard::{FieldKind, Keyboard};
use crate::text::Label;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Typing,
    /// The server has not answered yet.
    Waiting,
    /// The server has a playlist of that name: replace it?
    Asking,
    /// The page has nothing left to show.
    Saved,
}

/// The keyboard stays through every step: it is what the user comes back to.
#[derive(Clone, Debug)]
struct Naming {
    keyboard: Keyboard,
    /// As last sent.
    name: String,
    step: Step,
}

impl Naming {
    fn go(&mut self, step: Step) {
        self.step = step;
        self.keyboard.hold(step != Step::Typing);
    }

    fn failed(&mut self, why: Label) {
        self.go(Step::Typing);
        self.keyboard.explain(why);
    }
}

#[derive(Clone, Debug)]
pub(super) struct PlaylistState {
    /// None while the page is closed.
    naming: Option<Naming>,
    lane: Tickets,
}

impl PlaylistState {
    pub(super) fn new() -> Self {
        Self {
            naming: None,
            lane: Tickets::new(Lane::Playlist),
        }
    }

    /// The answer to a save whose page was left changes nothing.
    pub(super) fn answer(&mut self, answer: &LmsAnswer) {
        if !self.lane.is_latest(answer.ticket) {
            return;
        }
        let Some(naming) = self.naming.as_mut().filter(|n| n.step == Step::Waiting) else {
            return;
        };
        match &answer.result {
            Ok(LmsReply::QueueSaved(QueueSaved::Saved)) => naming.go(Step::Saved),
            Ok(LmsReply::QueueSaved(QueueSaved::Exists)) => naming.go(Step::Asking),
            Ok(LmsReply::QueueSaved(QueueSaved::NoFolder)) => {
                naming.failed(Label::NoPlaylistFolder);
            }
            Ok(LmsReply::QueueSaved(QueueSaved::Scanning)) => naming.failed(Label::ScanRunning),
            Ok(LmsReply::QueueSaved(QueueSaved::NotWritten)) => {
                naming.failed(Label::ServerCannotWrite);
            }
            Err(LmsFailure::NotConnected | LmsFailure::Expired) => {
                naming.failed(Label::ServerUnreachable);
            }
            other => {
                tracing::warn!(?other, "queue not saved");
                naming.failed(Label::NotSaved);
            }
        }
    }

    pub(super) fn typing(&self) -> Option<&Keyboard> {
        self.naming.as_ref().map(|n| &n.keyboard)
    }

    pub(super) fn typing_mut(&mut self) -> Option<&mut Keyboard> {
        self.naming.as_mut().map(|n| &mut n.keyboard)
    }

    /// Whether the confirmation covers the keyboard.
    pub(super) fn asking(&self) -> bool {
        self.is_at(Step::Asking)
    }

    fn is_at(&self, step: Step) -> bool {
        self.naming.as_ref().is_some_and(|n| n.step == step)
    }

    fn save(&mut self, replace: bool) -> Option<UiCommand> {
        let naming = self.naming.as_mut()?;
        naming.go(Step::Waiting);
        Some(UiCommand::Lms(LmsRequest {
            ticket: self.lane.issue(),
            action: LmsAction::QueueSave {
                name: naming.name.clone(),
                replace,
            },
        }))
    }
}

impl Model {
    pub fn playlist_open(&mut self) {
        self.playlist.naming = Some(Naming {
            keyboard: Keyboard::new(FieldKind::Playlist, ""),
            name: String::new(),
            step: Step::Typing,
        });
    }

    /// The page was left: what was typed is dropped, a save under way goes on.
    pub fn playlist_leave(&mut self) {
        self.playlist.naming = None;
    }

    /// The playlist that has this name, if any, is left as it is: the server says so.
    pub(super) fn playlist_send(&mut self, name: String) -> Option<UiCommand> {
        self.playlist.naming.as_mut()?.name = name;
        self.playlist.save(false)
    }

    /// "Replace" on the confirmation.
    pub fn playlist_replace(&mut self) -> Option<UiCommand> {
        if !self.playlist.asking() {
            return None;
        }
        self.playlist.save(true)
    }

    /// The confirmation was refused: back to the keyboard, its text kept.
    pub fn playlist_cancel(&mut self) {
        if let Some(naming) = self.playlist.naming.as_mut()
            && naming.step == Step::Asking
        {
            naming.go(Step::Typing);
        }
    }

    /// The queue to the io thread was full.
    pub(crate) fn playlist_refused(&mut self) {
        if let Some(naming) = self.playlist.naming.as_mut()
            && naming.step == Step::Waiting
        {
            naming.failed(Label::NotSaved);
        }
    }

    /// Whether the page is to close: the server has the playlist.
    pub fn playlist_saved(&self) -> bool {
        self.playlist.is_at(Step::Saved)
    }

    pub fn playlist_confirm(&self) -> ConfirmData {
        let naming = self.playlist.naming.as_ref();
        let Some(naming) = naming.filter(|n| n.step == Step::Asking) else {
            return ConfirmData::default();
        };
        let label = |l| self.lang.label(l).into();
        ConfirmData {
            open: true,
            title: label(Label::ReplacePlaylistAsk),
            // What is typed is not always the name the server gives.
            detail: playlist_file_name(&naming.name).into(),
            cancel: label(Label::Cancel),
            ok: label(Label::Replace),
            ..ConfirmData::default()
        }
    }
}

#[cfg(test)]
mod tests;
