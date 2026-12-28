//! Requests from the screens to LMS and their answers: docs/software/ui.md, "Command path".

use crate::{Durations, Found, ItemMenu, LmsAction, LmsAlarm, MenuPage, QueuePage, QueueSaved};

/// Who asked: each lane has its own ticket sequence and keeps one pending answer at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    Transport,
    Browse,
    Queue,
    Alarms,
    /// The default alarm volume: its page can close while an alarm is being saved.
    AlarmDefault,
    /// The lists of an alarm's source: Browse stays open under them, with its own requests.
    Pick,
    PlayerName,
    /// The menu of an item, whatever screen opened it.
    ItemMenu,
    /// The commands run from it: closing the menu must not hide that one failed.
    ItemRun,
    /// The two playback modes: one can be waited for while the other is changed.
    Repeat,
    Shuffle,
    /// Saving the queue as a playlist.
    Playlist,
    /// How long the list shown plays. Nobody asked for it, so no other lane waits for it.
    Durations,
}

/// Given by the sender, increasing within its lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ticket {
    pub lane: Lane,
    pub seq: u64,
}

/// One lane's ticket counter, held by the screen that sends on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tickets {
    lane: Lane,
    last: u64,
}

impl Tickets {
    pub fn new(lane: Lane) -> Self {
        Self { lane, last: 0 }
    }

    pub fn issue(&mut self) -> Ticket {
        self.last += 1;
        Ticket {
            lane: self.lane,
            seq: self.last,
        }
    }

    /// The answer still pending is no longer wanted.
    pub fn forget(&mut self) {
        self.last += 1;
    }

    /// Whether `ticket` is this lane's latest request; any older answer is stale.
    pub fn is_latest(&self, ticket: Ticket) -> bool {
        ticket.lane == self.lane && ticket.seq == self.last && self.last != 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LmsRequest {
    pub ticket: Ticket,
    pub action: LmsAction,
}

/// What a successful request brings back.
#[derive(Clone, Debug, PartialEq)]
pub enum LmsReply {
    Done,
    Menu(MenuPage),
    Found(Found),
    Queue(QueuePage),
    /// The alarms read, then the ids of the entries that could not be.
    Alarms(Vec<LmsAlarm>, Vec<String>),
    AlarmId(String),
    ItemMenu(ItemMenu),
    QueueSaved(QueueSaved),
    /// [`LmsAction::PlayShuffled`] plays the list, but the server kept its order.
    InOrder,
    Durations(Durations),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LmsFailure {
    /// No server, or not connected to it: never queued for a later one.
    #[error("not connected to LMS")]
    NotConnected,
    /// Set by the screen when the command queue refused the request; never answered.
    #[error("command queue full")]
    Busy,
    /// Waited in the queue past the command timeout: dropped rather than performed late.
    #[error("waited too long for LMS, not sent")]
    Expired,
    /// Sent, and not answered in time: LMS may still perform it.
    #[error("LMS did not answer in time")]
    TimedOut,
    #[error("LMS request failed: {0}")]
    Failed(String),
    /// The alarm was added again as `copy`, and the one it replaces is still there.
    #[error("alarm added again as {copy}, the old one not deleted: {why}")]
    AlarmLeft { copy: String, why: String },
    /// The alarm was saved on, but the player's switch for all its alarms may still be off.
    #[error("alarm saved, the player's alarms not turned on: {0}")]
    AlarmsLeftOff(String),
}

/// Every request the queue accepted gets exactly one answer, carrying its ticket.
#[derive(Clone, Debug, PartialEq)]
pub struct LmsAnswer {
    pub ticket: Ticket,
    pub result: Result<LmsReply, LmsFailure>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_ticket_of_the_lane_is_current() {
        let mut transport = Tickets::new(Lane::Transport);
        let first = transport.issue();
        assert!(!Tickets::new(Lane::Transport).is_latest(first));
        assert!(transport.is_latest(first));
        let second = transport.issue();
        assert!(second.seq > first.seq);
        assert!(!transport.is_latest(first));
        assert!(transport.is_latest(second));

        let mut browse = Tickets::new(Lane::Browse);
        let other = browse.issue();
        assert_eq!(other.seq, first.seq);
        assert!(!transport.is_latest(other));
        assert!(!browse.is_latest(first));
    }

    #[test]
    fn a_forgotten_ticket_is_stale_and_the_next_one_is_current() {
        let mut tickets = Tickets::new(Lane::ItemMenu);
        let asked = tickets.issue();
        tickets.forget();
        assert!(!tickets.is_latest(asked));
        let next = tickets.issue();
        assert!(tickets.is_latest(next));
        assert!(!tickets.is_latest(asked));
    }

    #[test]
    fn failures_say_why() {
        assert_eq!(LmsFailure::NotConnected.to_string(), "not connected to LMS");
        assert_eq!(LmsFailure::Busy.to_string(), "command queue full");
        assert_eq!(
            LmsFailure::Expired.to_string(),
            "waited too long for LMS, not sent"
        );
        assert_eq!(
            LmsFailure::Failed("timeout".into()).to_string(),
            "LMS request failed: timeout"
        );
        assert_eq!(
            LmsFailure::AlarmLeft {
                copy: "e2".into(),
                why: "timeout".into()
            }
            .to_string(),
            "alarm added again as e2, the old one not deleted: timeout"
        );
        assert_eq!(
            LmsFailure::AlarmsLeftOff("timeout".into()).to_string(),
            "alarm saved, the player's alarms not turned on: timeout"
        );
    }
}
