//! The answer to an alarm that the server could not be told: kept until the server says its
//! state again, then told or dropped (docs/software/alarm.md, "Answer given while the server is
//! away").

use std::time::{Duration, SystemTime};

use melosik_core::ServerAlarmState;

use super::{AlarmAction, SAME_ALARM, Scheduler, Told};

/// Music LMS starts by itself for a player it had forgotten comes in the first state after the
/// return: LMS holds a status back 2.5 s after it starts a track. Later, someone started it.
pub const RETURN_WINDOW: Duration = Duration::from_secs(10);
/// A server that says its state but refuses the answer this many times is left alone.
pub const MAX_TRIES: u8 = 5;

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
    /// How many times it was sent and failed.
    pub tries: u8,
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

/// What the server said since the last order left: a failed one need not wait for more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stated {
    #[default]
    Nothing,
    /// Only what was known before the return of the server.
    Before,
    Since,
    /// Neither alarm nor music, once at least: the order did its work, whatever its failure
    /// says, and music heard since is someone's.
    Silence,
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
    stated: Stated,
    /// The server played something in its last state.
    playing: bool,
}

impl Owed {
    /// The answer stays owed: what was said and played since is of a server left.
    pub(super) fn leave(&mut self) {
        self.stated = Stated::Nothing;
        self.playing = false;
        self.asked = None;
    }

    fn asked_since(&self, untold: &Untold) -> bool {
        self.asked.is_some_and(|t| t >= untold.at)
    }

    /// Whether the music of a server without an alarm is still the one of the alarm answered:
    /// started again for a player it had forgotten, or left by a stop that failed halfway.
    fn is_music_of(&self, untold: &Untold, now: SystemTime) -> bool {
        let just_back = self
            .returned
            .is_some_and(|t| now.duration_since(t).unwrap_or_default() < RETURN_WINDOW);
        let ours = match untold.answer {
            Answer::Stopped => just_back || untold.tries > 0,
            Answer::Snoozed => just_back,
            Answer::SnoozeStopped => false,
        };
        self.playing && ours && !self.asked_since(untold)
    }
}

impl Scheduler {
    /// The alarm ringing or snoozed, answered now; `None` too for that of a server left since.
    pub fn answered(&self, answer: Answer, at: SystemTime) -> Option<Untold> {
        self.own_id()?;
        let ring = self.ring.as_ref().map(|r| (r.due, r.built_in));
        let (due, built_in) =
            ring.or_else(|| self.snoozed.as_ref().map(|s| (s.due, s.built_in)))?;
        Some(Untold {
            answer,
            due,
            at,
            built_in,
            tries: 0,
        })
    }

    /// `untold` is about to be told: it takes the place of the answer still owed.
    pub fn telling(&mut self, untold: Untold) -> Untold {
        self.owed.stated = Stated::Nothing;
        match self.owed.answer.take() {
            Some(before) => untold.over(before),
            None => untold,
        }
    }

    /// `untold` could not be told.
    pub fn owe(&mut self, untold: Untold) {
        self.owed.answer = Some(untold);
    }

    pub(super) fn untold(&mut self, untold: Untold, now: SystemTime, out: &mut Vec<AlarmAction>) {
        if untold.tries >= MAX_TRIES {
            tracing::warn!(?untold, "alarm: answer refused by the server, given up");
            return;
        }
        let stated = self.owed.stated;
        self.owe(untold);
        if stated == Stated::Nothing
            || self.tell_running(out)
            || (stated != Stated::Silence && self.tell_music(now, out))
        {
            return;
        }
        if stated != Stated::Before {
            self.nothing_left();
        }
    }

    fn nothing_left(&mut self) {
        if let Some(owed) = self.owed.answer.take() {
            tracing::info!(?owed, "alarm: nothing left to tell the server");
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
        if self.owed.stated != Stated::Silence {
            self.owed.stated = self.told.map_or(Stated::Nothing, |_| Stated::Before);
        }
        self.tell_running(out);
    }

    /// The state may be older than the return of the server: one where the alarm still rings
    /// is enough to tell the answer, none is enough to drop it. Music asked since then would
    /// not outlive a stop or a snooze: only the alarm is ended.
    fn tell_running(&mut self, out: &mut Vec<AlarmAction>) -> bool {
        let (Some(owed), Some(told)) = (self.owed.answer, self.told) else {
            return false;
        };
        let answer = match owed.for_running(&told) {
            Some(_) if self.owed.asked_since(&owed) => Answer::SnoozeStopped,
            Some(answer) => answer,
            None => return false,
        };
        self.tell(owed, answer, out);
        true
    }

    /// The snooze made here goes on: only the music of the server is stopped.
    fn tell_music(&mut self, now: SystemTime, out: &mut Vec<AlarmAction>) -> bool {
        let idle = self.told.is_some_and(|t| t.state == ServerAlarmState::Idle);
        let owed = self.owed.answer.filter(|o| self.owed.is_music_of(o, now));
        let Some(owed) = owed.filter(|_| idle) else {
            return false;
        };
        self.tell(owed, Answer::Stopped, out);
        true
    }

    /// The server just said its state: the answer is told now or never. While the player is not
    /// connected the state is not decisive: LMS plays again only once the player is back.
    pub(super) fn settle(&mut self, playing: bool, now: SystemTime, out: &mut Vec<AlarmAction>) {
        self.owed.playing = playing;
        if !self.connected {
            return;
        }
        let idle = self.told.is_some_and(|t| t.state == ServerAlarmState::Idle);
        if idle && !playing {
            self.owed.stated = Stated::Silence;
        } else if self.owed.stated != Stated::Silence {
            self.owed.stated = Stated::Since;
        }
        if !self.tell_running(out) && !self.tell_music(now, out) {
            self.nothing_left();
        }
    }

    fn tell(&mut self, owed: Untold, answer: Answer, out: &mut Vec<AlarmAction>) {
        tracing::info!(?owed, ?answer, "alarm: answer told late to the server");
        self.owed.answer = None;
        self.owed.stated = Stated::Nothing;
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
