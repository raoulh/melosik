//! The playback modes of the player, repeat and shuffle, without any drawing.
//!
//! The value shown is always the one LMS gives. A change that LMS has not confirmed is only
//! known as awaited: its control is greyed, and the value is left as it was.

use melosik_core::{
    ConnectionState, Lane, LmsAction, LmsAnswer, LmsFailure, LmsRequest, NowPlaying, Repeat,
    Shuffle, Tickets, UiUpdate,
};

use crate::queue::Wait;

/// A change asked to LMS, until the player state says it.
#[derive(Debug)]
struct Asked<T> {
    value: T,
    /// LMS took it: the player state is to follow.
    taken: bool,
}

#[derive(Debug)]
struct Mode<T> {
    value: Option<T>,
    asked: Option<Asked<T>>,
    tickets: Tickets,
}

impl<T: Copy + PartialEq> Mode<T> {
    fn new(lane: Lane) -> Self {
        Self {
            value: None,
            asked: None,
            tickets: Tickets::new(lane),
        }
    }

    fn told(&mut self, value: Option<T>) {
        self.value = value;
        if value.is_some() && self.asked.as_ref().map(|a| a.value) == value {
            self.asked = None;
        }
    }

    /// Nothing is sent for the value already there, nor while one is awaited.
    fn ask(&mut self, value: T, action: LmsAction) -> Option<LmsRequest> {
        if self.asked.is_some() || self.value.is_none_or(|is| is == value) {
            return None;
        }
        self.asked = Some(Asked {
            value,
            taken: false,
        });
        Some(LmsRequest {
            ticket: self.tickets.issue(),
            action,
        })
    }

    /// Returns why the change awaited is not one any more.
    fn answered(&mut self, answer: &LmsAnswer) -> Option<LmsFailure> {
        if !self.tickets.is_latest(answer.ticket) {
            return None;
        }
        let asked = self.asked.as_mut()?;
        match &answer.result {
            Ok(_) => {
                asked.taken = true;
                None
            }
            Err(why) => {
                self.asked = None;
                Some(why.clone())
            }
        }
    }

    fn forget(&mut self) {
        self.value = None;
        self.asked = None;
        self.tickets.forget();
    }
}

#[derive(Debug)]
pub struct Modes {
    repeat: Mode<Repeat>,
    shuffle: Mode<Shuffle>,
    live: bool,
    network_up: bool,
    connected: bool,
    failure: Option<LmsFailure>,
    /// Counts the waits for the repeat mode.
    waits: u64,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            repeat: Mode::new(Lane::Repeat),
            shuffle: Mode::new(Lane::Shuffle),
            live: false,
            network_up: true,
            connected: false,
            failure: None,
            waits: 0,
        }
    }
}

impl Modes {
    pub fn repeat(&self) -> Option<Repeat> {
        self.repeat.value
    }

    pub fn shuffle(&self) -> Option<Shuffle> {
        self.shuffle.value
    }

    /// What plays is a live stream: it has no mode of its own.
    pub fn live(&self) -> bool {
        self.live
    }

    /// The values are the last ones known, and nothing can be asked.
    pub fn offline(&self) -> bool {
        !self.network_up || !self.connected
    }

    pub fn repeat_waits(&self) -> bool {
        self.repeat.asked.is_some()
    }

    pub fn shuffle_waits(&self) -> bool {
        self.shuffle.asked.is_some()
    }

    pub fn ask_repeat(&mut self, value: Repeat) -> Option<LmsRequest> {
        if self.offline() {
            return None;
        }
        let request = self.repeat.ask(value, LmsAction::SetRepeat(value))?;
        self.waits += 1;
        Some(request)
    }

    /// The queue is to agree first: the order of every track changes.
    pub fn ask_shuffle(&mut self, value: Shuffle) -> Option<LmsRequest> {
        if self.offline() {
            return None;
        }
        self.shuffle.ask(value, LmsAction::SetShuffle(value))
    }

    /// The command queue was full: the request on this lane gets no answer.
    pub fn refused(&mut self, lane: Lane) {
        match lane {
            Lane::Repeat => self.repeat.asked = None,
            Lane::Shuffle => self.shuffle.asked = None,
            _ => return,
        }
        self.fail(LmsFailure::Busy);
    }

    pub fn answer(&mut self, answer: &LmsAnswer) {
        let waited = self.repeat_waits();
        let why = match self.repeat.answered(answer) {
            None => self.shuffle.answered(answer),
            why => why,
        };
        if waited && answer.ticket.lane == Lane::Repeat {
            self.waits += 1;
        }
        if let Some(why) = why {
            self.fail(why);
        }
    }

    pub fn apply(&mut self, update: &UiUpdate) {
        match update {
            UiUpdate::NowPlaying(np) => self.now_playing(np),
            UiUpdate::Network(up) => self.network_up = *up,
            UiUpdate::Connection(state) => {
                self.connected = matches!(state, ConnectionState::Connected { .. });
            }
            UiUpdate::ServerChanged => {
                self.repeat.forget();
                self.shuffle.forget();
                self.live = false;
                self.failure = None;
            }
            _ => {}
        }
    }

    fn now_playing(&mut self, np: &NowPlaying) {
        self.repeat.told(np.repeat);
        self.shuffle.told(np.shuffle);
        self.live = np.track.as_ref().is_some_and(|t| t.is_live());
    }

    /// The queue bounds the wait for a new order. Once it waits no more, an order that the
    /// player state does not say was not taken: LMS answers a shuffle that it does not do as
    /// any other.
    pub fn queue_waits(&mut self, shuffling: bool) {
        if !shuffling && self.shuffle.asked.take().is_some() {
            self.fail(LmsFailure::Failed("order unchanged".to_owned()));
        }
    }

    /// What the repeat mode awaits, and which wait it is.
    pub fn wait(&self) -> Option<(Wait, u64)> {
        let asked = self.repeat.asked.as_ref()?;
        let wait = if asked.taken {
            Wait::Playlist
        } else {
            Wait::Answer
        };
        Some((wait, self.waits))
    }

    /// The repeat mode asked never came.
    pub fn overdue(&mut self) {
        if self.repeat.asked.take().is_some() {
            self.fail(LmsFailure::Failed("mode unchanged".to_owned()));
        }
    }

    /// No answer in time says no more to the user than a refusal.
    fn fail(&mut self, why: LmsFailure) {
        self.failure = Some(match why {
            LmsFailure::Expired | LmsFailure::TimedOut => LmsFailure::Failed(why.to_string()),
            why => why,
        });
    }

    /// Why the last change was not made, once.
    pub fn take_failure(&mut self) -> Option<LmsFailure> {
        self.failure.take()
    }
}

#[cfg(test)]
mod tests;
