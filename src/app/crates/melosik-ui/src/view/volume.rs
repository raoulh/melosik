//! The "Alarm volume" page: the volume of the alarm being edited, or the default one.

use std::time::Duration;

use melosik_core::{Lane, LmsAction, LmsAnswer, LmsFailure, LmsRequest, Tickets, UiCommand};

use super::Model;
use crate::VolumeData;
use crate::editor::{MIN_VOLUME, stepped};
use crate::text::Label;

/// Volume points per press of a key and per knob notch.
pub const VOLUME_STEP: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// The alarm being edited: the value goes back to the editor.
    Alarm,
    /// The default volume. None until the user moves it: leaving must not undo a change made
    /// on the server meanwhile.
    Default(Option<u8>),
}

#[derive(Clone, Debug)]
pub(super) struct VolumeState {
    /// None until a server gave it once.
    default: Option<u8>,
    lane: Tickets,
    /// A new default without an answer yet, shown in its place.
    sent: Option<u8>,
    /// Why the latest new default was refused, until the page changes.
    failure: Option<LmsFailure>,
    page: Option<Page>,
    /// Counts the pages opened, so that a held key can tell a reopened page from its own.
    opened: u64,
}

impl VolumeState {
    pub(super) fn new() -> Self {
        Self {
            default: None,
            lane: Tickets::new(Lane::AlarmDefault),
            sent: None,
            failure: None,
            page: None,
            opened: 0,
        }
    }

    pub(super) fn set_default(&mut self, volume: Option<u8>) {
        self.default = volume;
    }

    pub(super) fn default_volume(&self) -> Option<u8> {
        self.sent.or(self.default)
    }

    /// An answer to an older request than the latest is dropped.
    pub(super) fn answer(&mut self, answer: &LmsAnswer) {
        if !self.lane.is_latest(answer.ticket) {
            return;
        }
        let sent = self.sent.take();
        match &answer.result {
            Ok(_) => self.default = sent.or(self.default),
            Err(failure) => {
                tracing::warn!(%failure, "default alarm volume not saved");
                self.failure = Some(failure.clone());
            }
        }
    }

    fn open(&mut self, page: Page) {
        self.page = Some(page);
        self.opened += 1;
    }

    pub(super) fn close(&mut self) {
        self.page = None;
    }

    /// A value moved for the server left is not sent to the next one.
    pub(super) fn forget_server(&mut self) {
        self.lane.forget();
        self.sent = None;
        self.failure = None;
        if let Some(Page::Default(moved)) = &mut self.page {
            *moved = None;
        }
    }
}

impl Model {
    /// Opens the page over the editor; false when the editor cannot change its volume.
    pub fn volume_open_alarm(&mut self) -> bool {
        let default = self.alarm_volume.default_volume();
        let ready = self
            .editor
            .as_ref()
            .is_some_and(|e| !e.saving && e.volume(default).is_some());
        if ready {
            self.alarm_volume.open(Page::Alarm);
        }
        ready
    }

    /// The page changed: a refusal shown there is not brought back.
    pub fn volume_failure_dismissed(&mut self) {
        self.alarm_volume.failure = None;
    }

    /// The banner of a refused default. It is sent as its page is left, so it shows on the
    /// page that leads there too.
    pub(super) fn default_banner(&self, at: Duration) -> Option<(&'static str, String)> {
        let failure = self.alarm_volume.failure.as_ref()?;
        self.edit_banner(at, Some(failure), Label::SaveFailed)
    }

    pub fn volume_open_default(&mut self) {
        self.alarm_volume.open(Page::Default(None));
    }

    /// Which page is open: a different value means it closed or another one opened.
    pub fn volume_generation(&self) -> Option<u64> {
        self.alarm_volume.page.map(|_| self.alarm_volume.opened)
    }

    /// Moves the value of the page; false when nothing changed.
    pub fn volume_step(&mut self, delta: i32) -> bool {
        let default = self.alarm_volume.default_volume();
        let editable = self.alarms_editable();
        match &mut self.alarm_volume.page {
            Some(Page::Alarm) => self
                .editor
                .as_mut()
                .is_some_and(|e| !e.saving && e.step_volume(delta, default)),
            Some(Page::Default(moved)) if editable => {
                let Some(shown) = moved.or(default) else {
                    return false;
                };
                let next = stepped(shown, delta);
                if next == shown {
                    return false;
                }
                *moved = Some(next);
                true
            }
            _ => false,
        }
    }

    /// The "Use default" switch of the page over the editor. Only the keys and the knob give
    /// an own volume, so a tap on a switch already on does nothing.
    pub fn volume_use_default(&mut self) -> bool {
        let Some(default) = self.alarm_volume.default_volume() else {
            return false;
        };
        self.alarm_volume.page == Some(Page::Alarm)
            && self
                .editor
                .as_mut()
                .is_some_and(|e| !e.saving && e.use_default(default))
    }

    /// Back to the editor, which keeps the value until OK.
    pub fn volume_close(&mut self) {
        self.alarm_volume.close();
    }

    /// Leaves the page of the default volume: the request for a new value, None when it did
    /// not move or the server cannot take it.
    pub fn volume_leave(&mut self) -> Option<UiCommand> {
        let Some(Page::Default(moved)) = self.alarm_volume.page else {
            return None;
        };
        self.alarm_volume.close();
        let volume = moved.filter(|v| Some(*v) != self.alarm_volume.default_volume())?;
        if !self.alarms_editable() {
            return None;
        }
        self.alarm_volume.sent = Some(volume);
        self.alarm_volume.failure = None;
        Some(UiCommand::Lms(LmsRequest {
            ticket: self.alarm_volume.lane.issue(),
            action: LmsAction::AlarmDefaultVolume(volume),
        }))
    }

    /// The queue to the io thread was full: the default goes back to the server's.
    pub fn volume_refused(&mut self) {
        self.alarm_volume.sent = None;
    }

    /// The volume the open page shows; None while unknown.
    fn page_volume(&self) -> Option<u8> {
        let default = self.alarm_volume.default_volume();
        match self.alarm_volume.page? {
            Page::Alarm => self.editor.as_ref()?.volume(default),
            Page::Default(moved) => moved.or(default),
        }
    }

    fn page_editable(&self) -> bool {
        self.page_volume().is_some()
            && match self.alarm_volume.page {
                Some(Page::Alarm) => self.editor.as_ref().is_some_and(|e| !e.saving),
                Some(Page::Default(_)) => self.alarms_editable(),
                None => false,
            }
    }

    /// Whether the knob moves the page rather than the player. The ring screen covers the page.
    fn wants_knob(&self) -> bool {
        self.page_editable() && !self.ringing()
    }

    /// The page, or a closed one.
    pub fn volume_view(&self, at: Duration) -> VolumeData {
        let Some(page) = self.alarm_volume.page else {
            return VolumeData::default();
        };
        let lang = self.lang;
        let default = self.alarm_volume.default_volume();
        let mut data = VolumeData {
            title: lang.label(Label::AlarmVolume).into(),
            knob: self.wants_knob(),
            editable: self.page_editable(),
            ..Default::default()
        };
        match page {
            Page::Alarm => {
                let Some(editor) = &self.editor else {
                    return VolumeData::default();
                };
                data.for_alarm = true;
                data.default_label = lang.label(Label::UseDefault).into();
                data.default_sub = default
                    .map(|v| lang.same_as_settings(v))
                    .unwrap_or_default()
                    .into();
                data.default_on = editor.follows(default);
            }
            Page::Default(_) => {
                data.note = lang.label(Label::DefaultVolumeNote).into();
                let failure = self.alarm_volume.failure.as_ref();
                if let Some((title, sub)) = self.edit_banner(at, failure, Label::SaveFailed) {
                    data.banner = true;
                    data.banner_title = title.into();
                    data.banner_sub = sub.into();
                }
            }
        }
        if let Some(v) = self.page_volume() {
            data.value = lang.percent(v).into();
            data.percent = f32::from(v);
            data.can_lower = v > MIN_VOLUME;
        }
        data
    }
}

#[cfg(test)]
mod tests;
