//! What a one-shot alarm leaves behind its ring. The server turns it off only when it starts it
//! itself: rung here without it, the alarm is still on there, for the next of its days
//! (docs/software/alarm.md, "One-shot alarm rung without the server").

use std::time::{Duration, SystemTime};

use melosik_core::ServerAlarmState;
use serde::{Deserialize, Serialize};

use super::{AlarmAction, LocalAlarm, MAX_TRIES, MAX_URL, SAME_ALARM, Scheduler, from_unix, unix};

/// Past this, the alarm on at the server is taken for one wanted again.
pub const TURN_OFF_WINDOW: Duration = Duration::from_secs(12 * 3600);
/// Least time between two orders for the same alarm, however often the list is read: a server
/// that just started may refuse for a while.
pub const TURN_OFF_RETRY: Duration = Duration::from_secs(60);

/// What became of [`AlarmAction::TurnOff`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnOff {
    Done,
    Failed,
    /// Not sent: an alarm was being changed from the screen, and the list read may be older.
    Skipped,
}

/// A one-shot alarm rung here, that the server may still hold on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedRung {
    pub id: String,
    /// Unix seconds.
    pub due: u64,
    /// How many times the server could not be told.
    #[serde(default)]
    pub tries: u8,
}

/// A one-shot alarm off on the server just before its time, kept on here for that time only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedHeld {
    pub id: String,
    /// Unix seconds.
    pub due: u64,
}

#[derive(Debug)]
pub(super) struct Rung {
    id: String,
    due: SystemTime,
    tries: u8,
    /// The order left, and what became of it is not known yet.
    sent: bool,
    /// When the last order left, on the clock of `uptime`. Counted from its failure, up to 3 s
    /// later, the list read a minute after would come too soon.
    tried: Option<Duration>,
    /// `Scheduler::clock_zero` when it rang; `None` read from the file ahead of the clock.
    zero: Option<SystemTime>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Held {
    id: String,
    due: SystemTime,
}

#[derive(Debug, Default)]
pub(super) struct OneShots {
    rung: Vec<Rung>,
    held: Vec<Held>,
}

impl OneShots {
    pub(super) fn restored(rung: Vec<SavedRung>, held: Vec<SavedHeld>) -> Self {
        let rung = rung.into_iter().filter_map(|r| {
            Some(Rung {
                due: from_unix(r.due)?,
                id: r.id,
                tries: r.tries.min(MAX_TRIES),
                sent: false,
                tried: None,
                zero: None,
            })
        });
        let held = held.into_iter().filter_map(|h| {
            Some(Held {
                due: from_unix(h.due)?,
                id: h.id,
            })
        });
        Self {
            rung: rung.collect(),
            held: held.collect(),
        }
    }

    pub(super) fn saved_rung(&self) -> Vec<SavedRung> {
        let saved = self.rung.iter().map(|r| SavedRung {
            id: r.id.clone(),
            due: unix(r.due),
            tries: r.tries,
        });
        saved.collect()
    }

    pub(super) fn saved_held(&self) -> Vec<SavedHeld> {
        let saved = self.held.iter().map(|h| SavedHeld {
            id: h.id.clone(),
            due: unix(h.due),
        });
        saved.collect()
    }

    /// The alarms turned off here are the ones of a server left: nobody is told any more.
    pub(super) fn leave(&mut self) {
        self.rung.clear();
    }

    pub(super) fn holds(&self, id: &str) -> bool {
        self.held.iter().any(|h| h.id == id)
    }

    fn keep_rung(&mut self, keep: impl FnMut(&Rung) -> bool) -> bool {
        let before = self.rung.len();
        self.rung.retain(keep);
        self.rung.len() != before
    }
}

/// Whether the server still has the alarm as it rang, turned off here since. The name of the
/// station is only filled in from what the server lists.
fn is_unchanged(there: &LocalAlarm, rang: &LocalAlarm) -> bool {
    let days = |a: &LocalAlarm| [0, 1, 2, 3, 4, 5, 6].map(|d| a.days.contains(&d));
    let url = there.url.as_ref().filter(|u| u.len() <= MAX_URL);
    there.enabled
        && !there.repeat
        && there.time_s == rang.time_s
        && days(there) == days(rang)
        && there.volume == rang.volume
        && url == rang.url.as_ref()
        && there.shuffle == rang.shuffle
}

fn log_early(id: &str) {
    tracing::warn!(
        id,
        "alarm: the clock is behind the ring of a one-shot alarm, its age is unknown: the alarm \
         is on again"
    );
}

impl Scheduler {
    /// The one-shot alarm `id` just rang here for `due`. One the server said it rings, or
    /// already turned off, is not owed.
    pub(super) fn owe_turn_off(&mut self, id: &str, due: SystemTime, now: SystemTime) {
        if self.one_shots.holds(id)
            || self.others.iter().any(|o| o == id)
            || self.server_rings(due, now)
        {
            return;
        }
        self.one_shots.rung.retain(|r| r.id != id);
        self.one_shots.rung.push(Rung {
            id: id.to_owned(),
            due,
            tries: 0,
            sent: false,
            tried: None,
            zero: self.clock_zero(now),
        });
    }

    fn server_rings(&self, due: SystemTime, now: SystemTime) -> bool {
        self.told
            .is_some_and(|t| t.state != ServerAlarmState::Idle && self.is_told_of(&t, due, now))
    }

    /// The server just said its state: a one-shot alarm it rings is turned off there by its own
    /// ring. Not worth a write: read again after a restart, it is dropped at the next list.
    pub(super) fn drop_rung_there(&mut self, now: SystemTime) {
        let mut rung = std::mem::take(&mut self.one_shots.rung);
        rung.retain(|r| !self.server_rings(r.due, now));
        self.one_shots.rung = rung;
    }

    /// A one-shot alarm rung by a clock since set back is on again for its real time, and nobody
    /// is told that it rang. Set by hand, any ring still to come is taken back. A ring kept here
    /// proves that its alarm did not change since.
    pub(super) fn take_back_early(&mut self, by_hand: bool, now: SystemTime) {
        let zero = self.clock_zero(now);
        for r in self.one_shots.rung.iter_mut().filter(|r| r.due <= now) {
            r.zero = r.zero.or(zero);
        }
        let mut rung = std::mem::take(&mut self.one_shots.rung);
        rung.retain(|r| {
            let early = by_hand && r.due > now || self.rang_early(r.due, r.zero, now);
            if early {
                log_early(&r.id);
                for a in self.alarms.iter_mut().filter(|a| a.id == r.id) {
                    a.enabled = true;
                }
                self.dirty = true;
            }
            !early
        });
        self.one_shots.rung = rung;
    }

    /// Every one-shot alarm due in `(from, at]` is used up by the ring of `at`, which covers them
    /// all.
    pub(super) fn use_up_one_shots(&mut self, from: SystemTime, at: SystemTime, now: SystemTime) {
        let covered = |a: &LocalAlarm| {
            let due = self.next_after(a, from).filter(|due| *due <= at)?;
            (self.rings(a) && !a.repeat).then_some(due)
        };
        let covered: Vec<_> = self.alarms.iter().map(covered).collect();
        for (i, due) in covered.into_iter().enumerate() {
            let Some(due) = due else { continue };
            self.alarms[i].enabled = false;
            let id = self.alarms[i].id.clone();
            self.owe_turn_off(&id, due, now);
        }
    }

    /// The alarm is changed from this device, or about to be: what is on there is wanted.
    pub(super) fn forget_rung(&mut self, id: &str) {
        self.dirty |= self.one_shots.keep_rung(|r| r.id != id);
    }

    pub(super) fn forget_held(&mut self, id: &str) {
        let held = self.one_shots.held.len();
        self.one_shots.held.retain(|h| h.id != id);
        self.dirty |= self.one_shots.held.len() != held;
    }

    /// Turns off in `alarms`, just read from the server, those rung here that did not change
    /// since. One the server has not come to yet stays on: this clock may be the one ahead, and
    /// would then ring it again once set back.
    pub(super) fn turn_off_rung(
        &mut self,
        alarms: &mut [LocalAlarm],
        now: SystemTime,
        out: &mut Vec<AlarmAction>,
    ) {
        let known = &self.alarms;
        self.dirty |= self.one_shots.keep_rung(|r| {
            let age = now.duration_since(r.due).unwrap_or_default();
            if age >= TURN_OFF_WINDOW {
                let id = &r.id;
                tracing::info!(
                    id,
                    "alarm: one-shot alarm not turned off on the server in time"
                );
                return false;
            }
            let there = alarms.iter().find(|a| a.id == r.id);
            let rang = known.iter().find(|a| a.id == r.id);
            there
                .zip(rang)
                .is_some_and(|(there, rang)| is_unchanged(there, rang))
        });
        // Before its first state on a connection, nothing says whether the server has come to it.
        // A state older than the ring only puts this off to a later list.
        let Some(told) = self.told else { return };
        let next = told.next;
        for r in &mut self.one_shots.rung {
            if next.is_some_and(|next| next <= r.due + SAME_ALARM) {
                continue;
            }
            for a in alarms.iter_mut().filter(|a| a.id == r.id) {
                a.enabled = false;
            }
            let too_soon = r
                .tried
                .is_some_and(|t| self.uptime.saturating_sub(t) < TURN_OFF_RETRY);
            if !r.sent && !too_soon && now >= r.due + SAME_ALARM {
                r.sent = true;
                r.tried = Some(self.uptime);
                out.push(AlarmAction::TurnOff(r.id.clone()));
            }
        }
    }

    pub(super) fn turned_off(&mut self, id: &str, outcome: TurnOff) {
        let Some(r) = self.one_shots.rung.iter_mut().find(|r| r.id == id) else {
            return;
        };
        r.sent = false;
        match outcome {
            TurnOff::Skipped => r.tried = None,
            TurnOff::Failed if r.tries + 1 < MAX_TRIES => {
                r.tries += 1;
                self.dirty = true;
            }
            TurnOff::Failed => {
                tracing::warn!(
                    id,
                    "alarm: one-shot alarm not turned off on the server, given up"
                );
                self.forget_rung(id);
            }
            TurnOff::Done => {
                tracing::info!(id, "alarm: one-shot alarm turned off on the server");
                self.forget_rung(id);
            }
        }
    }

    /// Keeps on in `alarms`, just read from the server, the one-shot alarms it turned off when
    /// this device is about to ring them: it may have started them by a clock a little ahead.
    pub(super) fn hold_about_to_ring(&mut self, alarms: &mut [LocalAlarm], now: SystemTime) {
        let mut held = Vec::new();
        for a in alarms.iter_mut().filter(|a| !a.enabled) {
            if let Some(due) = self.about_to_ring(a, now) {
                a.enabled = true;
                held.push(Held {
                    id: a.id.clone(),
                    due,
                });
            }
        }
        self.dirty |= self.one_shots.held != held;
        self.one_shots.held = held;
    }

    /// An alarm held on for a time now behind, rung or not, would ring on another day.
    pub(super) fn release_held(&mut self, now: SystemTime) {
        let (alarms, armed) = (&mut self.alarms, self.alarms_on);
        let before = self.one_shots.held.len();
        self.one_shots.held.retain(|h| {
            let behind = h.due <= now;
            if behind && let Some(a) = alarms.iter_mut().find(|a| a.id == h.id) {
                let missed = std::mem::replace(&mut a.enabled, false) && armed;
                if missed {
                    let (id, due) = (&h.id, h.due);
                    tracing::warn!(
                        id,
                        ?due,
                        "alarm: kept on for this time only, now behind: not rung"
                    );
                }
            }
            !behind
        });
        self.dirty |= self.one_shots.held.len() != before;
    }
}
