//! The player name page: the name being typed, the rename under way and how it ended.

use std::time::Duration;

use melosik_core::{Lane, LmsAction, LmsAnswer, LmsRequest, Tickets, UiCommand};

use super::Model;
use crate::keyboard::{FieldKind, Keyboard};
use crate::text::Label;
use crate::{NameData, NameStage};

/// How long the Player row says that the name was saved.
pub const SAVED: Duration = Duration::from_secs(4);

#[derive(Clone, Debug)]
enum Stage {
    Typing(Keyboard),
    /// The server has not answered yet for this name.
    Saving(String),
    /// The server took it: the page has nothing left to show.
    Done,
    /// The player has the name, the server does not.
    Local,
    /// The name was given at start-up.
    Locked,
}

#[derive(Clone, Debug)]
pub(super) struct NameState {
    /// None while the page is closed.
    stage: Option<Stage>,
    lane: Tickets,
    /// The name the server just took, and until when to say so.
    saved: Option<(String, Duration)>,
}

impl NameState {
    pub(super) fn new() -> Self {
        Self {
            stage: None,
            lane: Tickets::new(Lane::PlayerName),
            saved: None,
        }
    }

    /// The answer to a rename whose page was left changes nothing.
    pub(super) fn answer(&mut self, answer: &LmsAnswer, at: Duration) {
        if !self.lane.is_latest(answer.ticket) {
            return;
        }
        let Some(Stage::Saving(name)) = &self.stage else {
            return;
        };
        self.stage = Some(match &answer.result {
            Ok(_) => {
                self.saved = Some((name.clone(), at + SAVED));
                Stage::Done
            }
            Err(failure) => {
                tracing::warn!(%failure, "the server did not take the player name");
                Stage::Local
            }
        });
    }

    pub(super) fn typing(&self) -> Option<&Keyboard> {
        match &self.stage {
            Some(Stage::Typing(keyboard)) => Some(keyboard),
            _ => None,
        }
    }

    pub(super) fn typing_mut(&mut self) -> Option<&mut Keyboard> {
        match &mut self.stage {
            Some(Stage::Typing(keyboard)) => Some(keyboard),
            _ => None,
        }
    }

    pub(super) fn saved(&self, at: Duration) -> Option<&str> {
        let (name, end) = self.saved.as_ref()?;
        (at < *end).then_some(name.as_str())
    }
}

impl Model {
    /// The page was opened: the keyboard on the current name, unless it is fixed.
    pub fn name_open(&mut self) {
        self.name.saved = None;
        self.name.stage = Some(if self.settings.player_locked {
            Stage::Locked
        } else {
            Stage::Typing(Keyboard::new(FieldKind::Name, &self.settings.player_name))
        });
    }

    /// The page was left: what was typed is dropped, a rename under way goes on unseen.
    pub fn name_leave(&mut self) {
        self.name.stage = None;
    }

    pub(super) fn name_send(&mut self, name: String) -> UiCommand {
        self.name.stage = Some(Stage::Saving(name.clone()));
        UiCommand::Lms(LmsRequest {
            ticket: self.name.lane.issue(),
            action: LmsAction::Rename(name),
        })
    }

    /// The queue to the io thread was full: only the player has the name.
    pub(super) fn name_refused(&mut self) {
        if let Some(Stage::Saving(_)) = self.name.stage {
            self.name.stage = Some(Stage::Local);
        }
    }

    /// When the Player row stops saying "Saved".
    pub fn name_hide_at(&self, at: Duration) -> Option<Duration> {
        let end = self.name.saved.as_ref()?.1;
        (end > at).then_some(end)
    }

    pub fn name_view(&self) -> NameData {
        let label = |l| self.lang.label(l).into();
        let Some(stage) = &self.name.stage else {
            return NameData::default();
        };
        let saving = NameData {
            stage: NameStage::Saving,
            title: label(Label::PlayerName),
            text: label(Label::Saving),
            ..Default::default()
        };
        match stage {
            Stage::Typing(_) => NameData::default(),
            Stage::Saving(_) => saving,
            Stage::Done => NameData {
                done: true,
                ..saving
            },
            Stage::Local => NameData {
                stage: NameStage::Local,
                title: label(Label::PlayerName),
                text: label(Label::SavedHere),
                note: label(Label::SavedHereHint),
                action: label(Label::Ok),
                ..Default::default()
            },
            Stage::Locked => NameData {
                stage: NameStage::Locked,
                title: label(Label::PlayerName),
                text: self.settings.player_name.as_str().into(),
                note: label(Label::NameFixedNote),
                action: label(Label::NameFixed),
                ..Default::default()
            },
        }
    }
}

#[cfg(test)]
mod tests;
