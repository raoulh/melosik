//! Deleting an alarm: the row swiped aside, then the question it opens.

use std::time::Duration;

use melosik_core::{LmsAction, LmsAlarm, LmsFailure, LmsRequest, UiCommand};

use super::Model;
use crate::text::{Label, Lang};
use crate::{ConfirmData, RowSwipeData};

/// The question about one alarm.
#[derive(Clone, Debug)]
pub(super) struct Deletion {
    /// As listed when its key was tapped: it may leave the list while the question is open.
    alarm: LmsAlarm,
    sending: bool,
    failure: Option<LmsFailure>,
}

impl Deletion {
    fn of(alarm: LmsAlarm) -> Self {
        Self {
            alarm,
            sending: false,
            failure: None,
        }
    }

    pub(super) fn id(&self) -> &str {
        &self.alarm.id
    }
}

impl Model {
    /// A finger that came down on the row at `index` is now at (`dx`, `dy`) from there, in
    /// widths of the Delete key.
    pub fn row_moved(&mut self, index: usize, dx: f32, dy: f32) {
        if index < self.alarms.len() && self.absent_server().is_none() {
            self.swipe.moved(index, dx, dy);
        }
    }

    pub fn row_released(&mut self) {
        self.swipe.released();
    }

    /// Whether the row takes this press and release as a tap, on its switch or elsewhere.
    pub fn row_tapped(&mut self, index: usize, dx: f32, dy: f32) -> bool {
        self.swipe.tapped(index, dx, dy)
    }

    pub fn row_close(&mut self) {
        self.swipe.close();
    }

    pub fn swipe_view(&self) -> RowSwipeData {
        self.swipe.view()
    }

    /// Asks before deleting the alarm of the open row at `index`, and closes that row.
    pub fn delete_ask(&mut self, index: usize) {
        if !self.swipe.is_open(index) {
            return;
        }
        let alarm = self.alarm_rows().get(index).copied().cloned();
        self.swipe.close();
        self.left_off = None;
        self.deletion = alarm.map(Deletion::of);
    }

    /// The alarm open in the editor, while the server can delete it.
    pub(super) fn edited_to_delete(&self) -> Option<&LmsAlarm> {
        let editor = self.editor.as_ref().filter(|e| !e.saving)?;
        if !self.alarms_editable() {
            return None;
        }
        self.alarms
            .iter()
            .find(|a| Some(a.id.as_str()) == editor.id())
    }

    /// Asks before deleting the alarm open in the editor, which stays open under the question.
    pub fn editor_delete(&mut self) {
        if let Some(alarm) = self.edited_to_delete().cloned() {
            self.deletion = Some(Deletion::of(alarm));
        }
    }

    /// Leaves without deleting; a request already sent goes on.
    pub fn delete_close(&mut self) {
        self.deletion = None;
    }

    pub fn delete_is_asked(&self) -> bool {
        self.deletion.is_some()
    }

    /// The request of the Delete key; None without the server, or while the previous one has
    /// no answer. The question closes on its answer.
    pub fn delete_confirm(&mut self) -> Option<UiCommand> {
        if !self.alarms_editable() {
            return None;
        }
        let deletion = self.deletion.as_mut().filter(|d| !d.sending)?;
        deletion.sending = true;
        deletion.failure = None;
        let id = deletion.alarm.id.clone();
        self.switch_pending = true;
        Some(UiCommand::Lms(LmsRequest {
            ticket: self.alarm_lane.issue(),
            action: LmsAction::AlarmDelete { id },
        }))
    }

    /// The queue to the io thread was full: the key gets no answer.
    pub fn delete_refused(&mut self) {
        self.switch_pending = false;
        self.delete_answered(Some(&LmsFailure::Busy));
    }

    /// The answer to the latest alarm request, which may not be a deletion.
    pub(super) fn delete_answered(&mut self, failure: Option<&LmsFailure>) {
        let Some(deletion) = self.deletion.as_mut().filter(|d| d.sending) else {
            return;
        };
        match failure {
            None => {
                let edited = self.editor.as_ref().and_then(|e| e.id());
                if edited == Some(deletion.id()) {
                    self.editor_close();
                }
                self.deletion = None;
            }
            Some(failure) => {
                tracing::warn!(%failure, "alarm not deleted");
                deletion.sending = false;
                deletion.failure = Some(failure.clone());
            }
        }
    }

    /// The question, or a closed one.
    pub fn delete_view(&self, at: Duration) -> ConfirmData {
        let Some(deletion) = &self.deletion else {
            return ConfirmData::default();
        };
        let lang = self.lang;
        let row = self.row(&deletion.alarm);
        let banner = self.edit_banner(at, deletion.failure.as_ref(), Label::CouldntAct);
        let (banner_title, banner_sub) = banner.clone().unwrap_or_default();
        ConfirmData {
            open: true,
            title: lang.label(Label::DeleteAsk).into(),
            detail: Lang::alarm_line(&row.time, &row.label).into(),
            cancel: lang.label(Label::Cancel).into(),
            ok: lang.label(Label::Delete).into(),
            ok_dim: false,
            banner: banner.is_some(),
            banner_title: banner_title.into(),
            banner_sub: banner_sub.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use melosik_core::{LmsAction, LmsAnswer, LmsReply, Ticket, UiUpdate};

    use super::*;
    use crate::scenes;

    fn scene(name: &str) -> Model {
        let mut all = scenes::all().into_iter();
        all.find(|s| s.name == name).unwrap().model
    }

    /// The question of the first alarm, sent to the server.
    fn sent() -> (Model, Ticket) {
        let mut m = scene("delete");
        let Some(UiCommand::Lms(request)) = m.delete_confirm() else {
            panic!("no request");
        };
        let id = "1".to_owned();
        assert_eq!(request.action, LmsAction::AlarmDelete { id });
        (m, request.ticket)
    }

    fn answer(m: &mut Model, ticket: Ticket, result: Result<LmsReply, LmsFailure>) {
        let update = UiUpdate::Answer(LmsAnswer { ticket, result });
        m.apply(&update, Duration::ZERO);
    }

    /// The question asked from the editor of the first alarm, sent to the server.
    fn sent_from_the_editor() -> (Model, Ticket) {
        let mut m = scene("alarm-edit");
        let editor = |m: &Model| m.editor_view(Duration::ZERO);
        assert!(editor(&m).delete_enabled);
        m.editor_delete();
        assert!(m.delete_view(Duration::ZERO).open && editor(&m).open);
        let Some(UiCommand::Lms(request)) = m.delete_confirm() else {
            panic!("no request");
        };
        (m, request.ticket)
    }

    #[test]
    fn an_alarm_deleted_from_its_editor_closes_it() {
        let (mut m, ticket) = sent_from_the_editor();
        answer(&mut m, ticket, Ok(LmsReply::Done));
        assert!(!m.delete_is_asked());
        assert!(!m.editor_view(Duration::ZERO).open);
    }

    #[test]
    fn the_editor_stays_after_a_deletion_that_failed_or_of_another_alarm() {
        let (mut m, ticket) = sent_from_the_editor();
        answer(&mut m, ticket, Err(LmsFailure::Expired));
        assert!(m.delete_is_asked());
        assert!(m.editor_view(Duration::ZERO).open);

        let (mut m, ticket) = sent();
        m.editor_new();
        answer(&mut m, ticket, Ok(LmsReply::Done));
        assert!(!m.delete_is_asked());
        assert!(m.editor_view(Duration::ZERO).open);
    }

    #[test]
    fn the_editor_asks_nothing_about_an_alarm_it_cannot_delete() {
        let names = [
            "strip-editor-new",
            "alarm-edit-saving",
            "alarm-edit-network-down",
            "alarms",
        ];
        for name in names {
            let mut m = scene(name);
            assert!(!m.editor_view(Duration::ZERO).delete_enabled, "{name}");
            m.editor_delete();
            assert!(!m.delete_is_asked(), "{name}");
        }
        let new = scene("strip-editor-new").editor_view(Duration::ZERO);
        assert!(new.open && new.delete.is_empty());
    }

    #[test]
    fn a_refused_or_expired_deletion_stays_with_the_banner() {
        let refused = LmsFailure::Failed("not allowed".into());
        for failure in [refused, LmsFailure::Expired, LmsFailure::Busy] {
            let (mut m, ticket) = sent();
            assert!(m.delete_confirm().is_none(), "one request at a time");
            answer(&mut m, ticket, Err(failure));
            let view = m.delete_view(Duration::ZERO);
            assert!(view.open && view.banner);
            assert_eq!(view.banner_title, "Couldn’t do that");
            assert!(m.delete_confirm().is_some(), "it can be tried again");
            assert!(!m.delete_view(Duration::ZERO).banner);
        }
    }

    #[test]
    fn a_late_answer_does_not_touch_the_next_question() {
        let (mut m, first) = sent();
        m.delete_close();
        assert!(!m.delete_view(Duration::ZERO).open);
        m.row_moved(1, -1.0, 0.0);
        m.row_released();
        m.delete_ask(1);
        assert!(m.delete_confirm().is_some());
        for result in [Err(LmsFailure::Expired), Ok(LmsReply::Done)] {
            answer(&mut m, first, result);
            let view = m.delete_view(Duration::ZERO);
            assert!(view.open && !view.banner);
            assert!(!view.detail.starts_with("06:45"), "{}", view.detail);
        }
    }

    #[test]
    fn the_question_follows_a_language_change() {
        let mut m = scene("delete");
        let english = m.delete_view(Duration::ZERO);
        assert_eq!(english.title, "Delete this alarm?");
        m.apply(
            &UiUpdate::Settings(melosik_core::SettingsView {
                language: melosik_core::Language::French,
                ..Default::default()
            }),
            Duration::ZERO,
        );
        let view = m.delete_view(Duration::ZERO);
        assert!(view.open);
        assert_eq!(view.title, "Supprimer ce réveil\u{a0}?");
        assert_eq!(
            (view.cancel.as_str(), view.ok.as_str()),
            ("Annuler", "Supprimer")
        );
        assert_ne!(view.detail, english.detail, "the days are translated");
    }

    #[test]
    fn only_a_new_list_closes_the_open_row() {
        let mut m = scene("alarms-swipe");
        let list = m.alarms.clone();
        m.apply(&UiUpdate::Alarms(list.clone()), Duration::ZERO);
        assert!(m.swipe_view().open, "the poll found nothing new");
        m.apply(&UiUpdate::Alarms(list[1..].to_vec()), Duration::ZERO);
        assert_eq!(m.swipe_view(), RowSwipeData::default());
    }

    #[test]
    fn the_question_outlives_its_row() {
        let (mut m, ticket) = sent();
        let others = m.alarms[1..].to_vec();
        m.apply(&UiUpdate::Alarms(others), Duration::ZERO);
        let view = m.delete_view(Duration::ZERO);
        assert_eq!(view.detail, "06:45 · Mon–Fri · Radio Nova");
        answer(&mut m, ticket, Ok(LmsReply::Done));
        assert!(!m.delete_view(Duration::ZERO).open);
    }

    #[test]
    fn the_key_of_a_closed_or_unknown_row_asks_nothing() {
        let mut m = scene("alarms");
        m.delete_ask(0);
        assert!(!m.delete_is_asked());
        m.row_moved(9, -1.0, 0.0);
        m.row_released();
        m.delete_ask(9);
        assert!(!m.delete_is_asked());
        assert_eq!(m.swipe_view(), RowSwipeData::default());
        assert!(m.delete_confirm().is_none());
    }
}
