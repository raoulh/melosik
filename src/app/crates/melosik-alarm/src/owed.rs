//! The answer to an alarm that the server could not be told: kept until the server says its
//! state again, then told once or dropped (docs/software/alarm.md, "Stop").

use std::time::{Duration, SystemTime};

use melosik_core::ServerAlarmState;

use super::{AlarmAction, SAME_ALARM, Scheduler, Told};

/// Music LMS starts by itself for a player it had forgotten comes in the first state after the
/// return: LMS holds a status back 2.5 s after it starts a track. Later, someone started it.
pub const RETURN_WINDOW: Duration = Duration::from_secs(10);

/// What was answered on this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Snoozed,
    /// The alarm is stopped, with what the server plays for it.
    Stopped,
    /// The snooze is stopped: the server plays nothing for the alarm.
    SnoozeStopped,
}

/// An answer to tell the server, and the alarm it was given to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Untold {
    pub answer: Answer,
    /// When the alarm was due, the same across its snoozes.
    pub due: SystemTime,
    /// When it was answered, not when it was last tried.
    pub at: SystemTime,
    /// The server does not ring this alarm: only the music it starts again is ours.
    pub built_in: bool,
}

impl Untold {
    /// This answer, once `before` is known not to have reached the server. A server that
    /// missed the snooze still plays: stopping the alarm alone would leave its music.
    pub fn over(mut self, before: Self) -> Self {
        if self.answer == Answer::SnoozeStopped && before.answer != Answer::SnoozeStopped {
            self.answer = Answer::Stopped;
        }
        self
    }

    /// What to tell a server whose alarm still rings or is snoozed; nothing if it is another
    /// alarm or already knows.
    fn for_running(&self, told: &Told) -> Option<Answer> {
        if self.built_in || !told.is_alarm_due(self.due) {
            return None;
        }
        match (told.state, self.answer) {
            (ServerAlarmState::Idle, _) | (ServerAlarmState::Snoozed, Answer::Snoozed) => None,
            (ServerAlarmState::Ringing, Answer::SnoozeStopped) => Some(Answer::Stopped),
            (_, answer) => Some(answer),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Owed {
    pub(super) answer: Option<Untold>,
    /// Last time the screen asked the server for something that may play.
    pub(super) asked: Option<SystemTime>,
    /// Last time the server or its alarm link came back.
    pub(super) returned: Option<SystemTime>,
    /// The next alarm of the server, as told before its alarm link was lost.
    pub(super) next: Option<SystemTime>,
    /// The server said its state since the last order: a failed one need not wait for the next.
    stated: bool,
}

impl Scheduler {
    /// The alarm ringing or snoozed, answered now.
    pub fn answered(&self, answer: Answer, at: SystemTime) -> Option<Untold> {
        let ring = self.ring.as_ref().map(|r| (r.due, r.built_in));
        let (due, built_in) =
            ring.or_else(|| self.snoozed.as_ref().map(|s| (s.due, s.built_in)))?;
        Some(Untold {
            answer,
            due,
            at,
            built_in,
        })
    }

    /// `untold` is about to be told: it takes the place of the answer still owed.
    pub fn telling(&mut self, untold: Untold) -> Untold {
        self.owed.stated = false;
        match self.owed.answer.take() {
            Some(before) => untold.over(before),
            None => untold,
        }
    }

    /// `untold` could not be told.
    pub fn owe(&mut self, untold: Untold) {
        self.owed.answer = Some(untold);
    }

    pub(super) fn untold(&mut self, untold: Untold, out: &mut Vec<AlarmAction>) {
        self.owe(untold);
        if self.owed.stated {
            self.tell_running(out);
        }
    }

    /// The server never says which alarm rings. At its return, it is another one than the one
    /// answered if the next it had announced came due since.
    pub(super) fn due_since_answer(&self, now: SystemTime) -> Option<SystemTime> {
        let answered = self.owed.answer?.due;
        self.owed
            .next
            .filter(|next| *next <= now && *next > answered + SAME_ALARM)
    }

    pub(super) fn server_came(&mut self, now: SystemTime, out: &mut Vec<AlarmAction>) {
        self.owed.returned = Some(now);
        self.owed.stated = self.told.is_some();
        self.tell_running(out);
    }

    /// The state may be older than the return of the server: one where the alarm still rings
    /// is enough to tell the answer, none is enough to drop it.
    fn tell_running(&mut self, out: &mut Vec<AlarmAction>) {
        if let (Some(owed), Some(told)) = (self.owed.answer, self.told)
            && let Some(answer) = owed.for_running(&told)
        {
            self.tell(owed, answer, out);
        }
    }

    /// The server just said its state: the answer is told now or never. While the player is not
    /// connected the state is not decisive: LMS plays again only once the player is back.
    pub(super) fn settle(&mut self, playing: bool, now: SystemTime, out: &mut Vec<AlarmAction>) {
        if !self.connected {
            return;
        }
        self.owed.stated = true;
        let (Some(owed), Some(told)) = (self.owed.answer, self.told) else {
            return;
        };
        let started_again = playing
            && told.state == ServerAlarmState::Idle
            && owed.answer == Answer::Stopped
            && self.owed.asked.is_none_or(|t| t < owed.at)
            && self
                .owed
                .returned
                .is_some_and(|t| now.duration_since(t).unwrap_or_default() < RETURN_WINDOW);
        let answer = owed
            .for_running(&told)
            .or(started_again.then_some(Answer::Stopped));
        match answer {
            Some(answer) => self.tell(owed, answer, out),
            None => {
                tracing::info!(?owed, "alarm: nothing left to tell the server");
                self.owed.answer = None;
            }
        }
    }

    fn tell(&mut self, owed: Untold, answer: Answer, out: &mut Vec<AlarmAction>) {
        tracing::info!(?owed, ?answer, "alarm: answer told late to the server");
        self.owed.answer = None;
        self.owed.stated = false;
        out.push(AlarmAction::Tell(Untold { answer, ..owed }));
    }

    pub(super) fn forget_old_answer(&mut self, now: SystemTime) {
        let old = |o: &Untold| now.duration_since(o.at).unwrap_or_default() >= self.cfg.ring_max;
        if self.owed.answer.as_ref().is_some_and(old) {
            tracing::warn!("alarm: answer never told to the server, given up");
            self.owed.answer = None;
        }
    }
}
