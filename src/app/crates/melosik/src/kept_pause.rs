//! The pause LMS did not take, because the track was loading: it is kept, shown, and sent again
//! once the sound starts. Contract: docs/software/lms.md, "A pause while the track loads".

use std::time::Duration;

use melosik_core::{NowPlaying, PlayMode, Ticket};
use tokio::time::Instant;

/// How long a pause waits for a track that does not start.
pub const KEPT: Duration = Duration::from_secs(30);

/// Orders sent in a row to a server that says it plays: past it, it does not take them.
const SENDS: u8 = 3;

/// Where a status comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Pushed by LMS. While the order is on its way, it may predate it.
    Event,
    /// Read, and newer than every event.
    Read,
    /// Read, but an event came meanwhile, which may be newer.
    Overtaken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    ToSend,
    Sent,
    /// LMS answers the same whether it took the order or not: a status read since tells.
    Doubted,
    /// Not taken, the track loads.
    Waiting,
}

#[derive(Clone, Debug, PartialEq)]
struct Place {
    timestamp: Option<f64>,
    index: Option<u32>,
    url: Option<String>,
}

impl Place {
    fn of(np: &NowPlaying) -> Self {
        Self {
            timestamp: np.playlist_timestamp,
            index: np.index,
            url: np.track.as_ref().and_then(|t| t.url.clone()),
        }
    }

    /// A queue edited around the track moves it, and a station changes the address of what it
    /// plays without a change of the queue.
    fn is(&self, other: &Self) -> bool {
        if self.timestamp == other.timestamp || self.url.is_none() {
            self.index == other.index
        } else {
            self.url == other.url
        }
    }
}

#[derive(Debug)]
struct Kept {
    step: Step,
    ticket: Ticket,
    end: Instant,
    /// Known from the first status read after the order: the one before may be of the last track.
    place: Option<Place>,
    /// LMS got the order once at least.
    sent: bool,
    /// Since the track was last seen loading.
    sends: u8,
}

/// Every way a kept pause ends is here: LMS took it or stopped, another track, an alarm, an order
/// that failed, [`KEPT`], and [`Self::forget`] for what the person asks next.
#[derive(Debug, Default)]
pub struct KeptPause(Option<Kept>);

impl KeptPause {
    pub fn asked(&mut self, ticket: Ticket, now: Instant) {
        self.0 = Some(Kept {
            step: Step::ToSend,
            ticket,
            end: now + KEPT,
            place: None,
            sent: false,
            sends: 0,
        });
    }

    pub fn is_kept(&self) -> bool {
        self.0.is_some()
    }

    fn step(&self) -> Option<Step> {
        self.0.as_ref().map(|k| k.step)
    }

    pub fn is_doubted(&self) -> bool {
        self.step() == Some(Step::Doubted)
    }

    /// The order to send now, if any.
    pub fn to_send(&mut self, now: Instant) -> Option<Ticket> {
        // A status may be handled before [`Self::expired`] when both are ready.
        if self.0.as_ref().is_some_and(|k| now >= k.end) {
            self.give_up();
        }
        let kept = self.0.as_mut().filter(|k| k.step == Step::ToSend)?;
        kept.step = Step::Sent;
        kept.sent = true;
        kept.sends += 1;
        Some(kept.ticket)
    }

    pub fn answered(&mut self, taken: bool) {
        match &mut self.0 {
            Some(kept) if kept.step == Step::Sent && taken => kept.step = Step::Doubted,
            Some(kept) if kept.step == Step::Sent => self.0 = None,
            _ => {}
        }
    }

    /// `Play` asked: true when LMS has nothing to do for it. It plays already, and would start
    /// the track again.
    pub fn undone(&mut self) -> bool {
        let kept = self.0.take();
        kept.is_some_and(|k| matches!(k.step, Step::Waiting | Step::ToSend))
    }

    pub fn forget(&mut self) {
        self.0 = None;
    }

    /// The alarm rings here: even an order that crossed the start of the ring would end it at the
    /// server. Returns the ticket nothing else answers, the one of an order never sent.
    pub fn rings(&mut self) -> Option<Ticket> {
        self.0.take().filter(|k| !k.sent).map(|k| k.ticket)
    }

    /// The session is over: whether LMS got the order is not known.
    pub fn left(&mut self) {
        if self.step() == Some(Step::Sent) {
            self.0 = None;
        }
    }

    pub fn heard(&mut self, np: &NowPlaying, from: Heard) {
        // An alarm of LMS that may not ring here: an order not sent yet may be meant for it.
        if np.rings && self.0.as_ref().is_some_and(|k| k.sent) {
            self.0 = None;
        }
        let Some(kept) = &mut self.0 else { return };
        if np.mode != PlayMode::Play {
            self.0 = None;
            return;
        }
        let place = Place::of(np);
        if kept.place.as_ref().is_some_and(|p| !p.is(&place)) {
            self.0 = None;
            return;
        }
        let tells = match kept.step {
            Step::Sent => false,
            Step::Doubted => from == Heard::Read,
            Step::ToSend | Step::Waiting => from != Heard::Overtaken,
        };
        if !tells {
            return;
        }
        kept.place.get_or_insert(place);
        if np.waiting {
            kept.step = Step::Waiting;
            kept.sends = 0;
        } else if kept.sends < SENDS {
            kept.step = Step::ToSend;
        } else {
            tracing::warn!("lms: pause: not taken, given up");
            self.0 = None;
        }
    }

    /// Returns when the pause has waited too long; never without one.
    pub async fn expired(&mut self) {
        match &self.0 {
            Some(kept) => tokio::time::sleep_until(kept.end).await,
            None => std::future::pending().await,
        }
        self.give_up();
    }

    fn give_up(&mut self) {
        tracing::info!("lms: pause: the track does not start, given up");
        self.0 = None;
    }
}

#[cfg(test)]
mod tests;
