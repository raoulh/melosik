//! The Queue screen's model: the player's playlist, read page by page around the window. The
//! rules are in docs/software/ui.md, "Queue screen".

use melosik_core::{
    ConnectionState, CoverRef, Lane, LmsAction, LmsAnswer, LmsFailure, LmsReply, LmsRequest,
    MENU_PAGE, NowPlaying, QueuePage, Ticket, Tickets, Track, UiCommand, UiUpdate,
};

pub use crate::browse::Status;
use crate::window::{FIRST_WINDOW, Paged};

/// How the latest tap on a track ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Played,
    Failed(LmsFailure),
}

/// What a player state changes on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    None,
    /// Only the current track moved: the rows stay, the mark follows.
    Mark,
    /// The playlist changed: the rows are read again where the list stands.
    Reload,
}

/// One track of the queue; `None` from `Queue::row` is a row not loaded yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub cover: Option<&'a CoverRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    Page(u32),
    Play,
}

/// Lives on the UI thread: it parses nothing and copies one page per answer.
pub struct Queue {
    tickets: Tickets,
    /// The latest request on the lane, the only answer read.
    pending: Option<(Ticket, Want)>,
    active: bool,
    network_up: bool,
    rows: Paged<Track>,
    failure: Option<LmsFailure>,
    current: Option<u32>,
    /// The playlist as the player state last gave it: its timestamp and its length.
    stamp: (Option<f64>, u32),
    /// Changes when the rows stop being those shown: on entering and on a reload.
    generation: u64,
    outcome: Option<Outcome>,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    pub fn new() -> Self {
        Self {
            tickets: Tickets::new(Lane::Queue),
            pending: None,
            active: false,
            network_up: true,
            rows: Paged::bounded(),
            failure: None,
            current: None,
            stamp: (None, 0),
            generation: 0,
            outcome: None,
        }
    }

    /// The page is shown: the playlist is read from the server, around the current track.
    pub fn enter(&mut self) {
        self.active = true;
        self.forget();
        self.rows
            .set_window(self.current.unwrap_or(0), FIRST_WINDOW);
        self.generation += 1;
    }

    /// The page is left: nothing more is asked, and an answer still on its way is dropped.
    pub fn leave(&mut self) {
        self.active = false;
        self.forget();
    }

    fn forget(&mut self) {
        self.pending = None;
        self.outcome = None;
        self.failure = None;
        self.rows = Paged::bounded();
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn current(&self) -> Option<u32> {
        self.current
    }

    /// Follows the player state; kept while the page is hidden, for the next opening.
    pub fn now_playing(&mut self, np: &NowPlaying) -> Change {
        let stamp = (np.playlist_timestamp, np.tracks);
        let current = np.index.filter(|i| *i < np.tracks);
        let moved = current != self.current;
        self.current = current;
        let changed = stamp != self.stamp;
        self.stamp = stamp;
        if !self.active {
            return Change::None;
        }
        if !changed {
            return if moved { Change::Mark } else { Change::None };
        }
        // A page in flight was read from the old playlist; a tap in flight still counts.
        if matches!(self.pending, Some((_, Want::Page(_)))) {
            self.pending = None;
        }
        // While loading, the first page asked again gives the total.
        if self.rows.total().is_some() {
            self.rows.clear();
            self.rows.set_total(np.tracks);
        }
        self.failure = None;
        self.generation += 1;
        Change::Reload
    }

    /// The rows shown, `first` to `first + count`.
    pub fn set_window(&mut self, first: u32, count: u32) {
        // A page that failed is asked again when the user scrolls on, not in a loop.
        if self.rows.set_window(first, count) && self.rows.total().is_some() {
            self.failure = None;
        }
    }

    /// The next page to read, if nothing is in flight. To call after each change.
    pub fn next_command(&mut self) -> Option<UiCommand> {
        if !self.active || !self.network_up || self.pending.is_some() || self.failure.is_some() {
            return None;
        }
        // The first page read is the current track's: the list opens on it.
        let page = match self.rows.total() {
            None => self.current.unwrap_or(0) / MENU_PAGE,
            Some(_) => self.rows.missing()?,
        };
        let action = LmsAction::QueuePage {
            start: page * MENU_PAGE,
            count: MENU_PAGE,
        };
        Some(self.send(Want::Page(page), action))
    }

    /// Plays the track at `index`, at once, whatever is in flight.
    pub fn play(&mut self, index: u32) -> Option<UiCommand> {
        self.rows.get(index)?;
        self.outcome = None;
        Some(self.send(Want::Play, LmsAction::QueuePlay(index)))
    }

    /// Takes the outcome of the latest tap, once.
    pub fn take_outcome(&mut self) -> Option<Outcome> {
        self.outcome.take()
    }

    fn send(&mut self, want: Want, action: LmsAction) -> UiCommand {
        let ticket = self.tickets.issue();
        self.pending = Some((ticket, want));
        UiCommand::Lms(LmsRequest { ticket, action })
    }

    /// The command queue was full: the latest request will get no answer.
    pub fn refused(&mut self) {
        if let Some((_, want)) = self.pending.take() {
            self.fail(want, LmsFailure::Busy);
        }
    }

    /// Asks again what failed.
    pub fn retry(&mut self) {
        self.failure = None;
    }

    /// Returns whether the update changes the screen; the player state goes to
    /// `now_playing`, answers to `answer`.
    pub fn apply(&mut self, update: &UiUpdate) -> bool {
        match update {
            UiUpdate::Network(up) => {
                let changed = self.network_up != *up;
                self.network_up = *up;
                if changed && *up {
                    self.retry();
                }
                changed
            }
            UiUpdate::Connection(ConnectionState::Connected { .. }) => {
                let failed = self.failure.is_some();
                self.retry();
                failed
            }
            _ => false,
        }
    }

    /// Takes the answer by value: the page moves in without a copy on the UI thread.
    /// Returns whether it changes the screen.
    pub fn answer(&mut self, answer: LmsAnswer) -> bool {
        let Some((ticket, want)) = self.pending.filter(|_| self.active) else {
            return false;
        };
        if !self.tickets.is_latest(answer.ticket) || ticket != answer.ticket {
            return false;
        }
        self.pending = None;
        match (want, answer.result) {
            (Want::Play, Ok(_)) => self.outcome = Some(Outcome::Played),
            (Want::Page(index), Ok(LmsReply::Queue(page))) => self.page(index, page),
            (want, Ok(_)) => self.fail(want, LmsFailure::Failed("not a queue page".into())),
            (want, Err(f)) => self.fail(want, f),
        }
        true
    }

    fn page(&mut self, index: u32, page: QueuePage) {
        self.failure = None;
        // A page without tracks says offset 0, whatever was asked.
        let offset = if page.items.is_empty() {
            index * MENU_PAGE
        } else {
            page.offset
        };
        if let Some(current) = page.current {
            self.current = Some(current).filter(|c| *c < page.total);
        }
        self.rows.file(index, offset, page.total, page.items);
    }

    fn fail(&mut self, want: Want, failure: LmsFailure) {
        // The server's text stays in the log: the screen shows catalogue strings only.
        tracing::warn!(?want, %failure, "queue request failed");
        match want {
            Want::Page(_) => self.failure = Some(failure),
            Want::Play => self.outcome = Some(Outcome::Failed(failure)),
        }
    }

    pub fn status(&self) -> Status {
        match (self.rows.total(), &self.failure) {
            (Some(0), _) => Status::Empty,
            (Some(_), _) => Status::Ready,
            (None, Some(f)) => Status::Error(f.clone()),
            (None, None) => Status::Loading,
        }
    }

    /// A failure while rows are kept on screen.
    pub fn failure(&self) -> Option<&LmsFailure> {
        self.failure.as_ref()
    }

    /// "No network" over whatever the page keeps.
    pub fn network_banner(&self) -> bool {
        !self.network_up
    }

    pub fn total(&self) -> u32 {
        self.rows.total().unwrap_or(0)
    }

    /// Pages held, for the window and its bound.
    pub fn loaded_pages(&self) -> Vec<u32> {
        self.rows.loaded_pages()
    }

    pub fn row(&self, index: u32) -> Option<Row<'_>> {
        self.rows.get(index).map(|t| Row {
            title: &t.title,
            artist: &t.artist,
            cover: t.cover.as_ref(),
        })
    }

    /// A row inside the total whose page was answered without it.
    pub fn unavailable(&self, index: u32) -> bool {
        self.rows.get(index).is_none() && self.rows.answered(index) && index < self.total()
    }
}

#[cfg(test)]
pub(crate) mod tests;
