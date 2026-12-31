//! The Queue screen's model: the player's playlist, read page by page around the window. The
//! rules are in docs/software/ui.md, "Queue screen".

use melosik_core::{
    ConnectionState, CoverRef, Lane, LmsAction, LmsAnswer, LmsFailure, LmsReply, LmsRequest,
    MENU_PAGE, NowPlaying, QueuePage, QueueSpot, Shuffle, Ticket, Tickets, Track, UiCommand,
    UiUpdate,
};

pub use crate::browse::Status;
use crate::browse::{RETRIES, too_slow};
use crate::queue::held::Held;
pub use crate::queue::held::HeldChange;
use crate::window::{FIRST_WINDOW, Paged};

mod held;

/// How the latest tap on a track ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Played,
    Failed(LmsFailure),
    /// A move, a removal or the clearing failed; LMS may have done it all the same.
    EditFailed(LmsFailure),
    /// The track held was moved after the one playing.
    PlaysNext,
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
    Play(u32),
    Move {
        from: u32,
        to: u32,
    },
    PlayNext(u32),
    Remove(u32),
    Clear,
    /// The command of a menu, sent on another lane.
    Elsewhere,
    /// A whole list loaded once the order is shuffled, sent on another lane.
    ShuffledLoad,
    /// The order asked, sent on another lane.
    Shuffle(Shuffle),
}

impl Want {
    /// Changes the indexes of the queue.
    fn edits(self) -> bool {
        !matches!(self, Self::Page(_) | Self::Play(_))
    }

    /// The row it acts on.
    fn row(self) -> Option<u32> {
        match self {
            Self::Play(index)
            | Self::Remove(index)
            | Self::PlayNext(index)
            | Self::Move { from: index, .. } => Some(index),
            Self::Page(_)
            | Self::Clear
            | Self::Elsewhere
            | Self::ShuffledLoad
            | Self::Shuffle(_) => None,
        }
    }
}

/// What the queue waits for without a request of its own in flight. Each kind is bounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// The new playlist of a command LMS took, or the player state that confirms a page.
    Playlist,
    /// The answer to a command sent elsewhere.
    Answer,
}

/// A command that changes the playlist and whose answer the page does not wait for.
struct Sent {
    ticket: Ticket,
    want: Want,
    /// The playlist changed since.
    changed: bool,
}

/// Whether LMS may have performed the command: a request that timed out may have been.
fn taken(result: &Result<LmsReply, LmsFailure>) -> bool {
    matches!(
        result,
        Ok(_) | Err(LmsFailure::Failed(_) | LmsFailure::TimedOut)
    )
}

/// How far the queue is followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    /// Another page is shown: nothing is asked. What was read ahead is kept until the playlist
    /// changes, so that coming back to Now Playing asks nothing.
    Away,
    /// Now Playing is shown: only the page of the current track is read.
    Ahead,
    Shown,
}

/// Lives on the UI thread: it parses nothing and copies one page per answer.
pub struct Queue {
    tickets: Tickets,
    /// The latest request on the lane, the only answer read.
    pending: Option<(Ticket, Want)>,
    /// A page nobody waits for any more, which may not have left yet.
    left: Option<Ticket>,
    /// How many times the page the server was too slow to give was asked again by itself.
    retries: u32,
    role: Role,
    network_up: bool,
    rows: Paged<Track>,
    failure: Option<LmsFailure>,
    current: Option<u32>,
    /// False when paused or stopped.
    playing: bool,
    /// The playlist as the player state or a page last gave it: its timestamp and its length.
    stamp: (Option<f64>, u32),
    /// The server has given its stamp.
    known: bool,
    /// A page gave the stamp, and no player state has said the same yet: the index of the track
    /// playing, known elsewhere, is still one of the older playlist.
    ahead: bool,
    /// Changes when the rows stop being those shown: on entering and on a reload.
    generation: u64,
    outcome: Option<Outcome>,
    /// The playlist changed since the edit in flight was sent.
    changed: bool,
    /// The commands LMS took and whose new playlist has not come yet, the oldest first: the rows
    /// shown are the old ones, an index read on them would name another track.
    settling: Vec<Want>,
    /// The oldest first: the commands of the menus and of Browse, a shuffle, and an edit whose
    /// page was left.
    elsewhere: Vec<Sent>,
    /// How many waits have begun: each has the whole of its bound.
    waits: u64,
    held: Option<Held>,
    held_change: Option<HeldChange>,
    /// An edit was given up on: the rows stay until a page says what became of it.
    unread: bool,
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
            left: None,
            retries: 0,
            role: Role::Away,
            network_up: true,
            rows: Paged::bounded(),
            failure: None,
            current: None,
            playing: false,
            stamp: (None, 0),
            known: false,
            ahead: false,
            generation: 0,
            outcome: None,
            changed: false,
            settling: Vec::new(),
            elsewhere: Vec::new(),
            waits: 0,
            held: None,
            held_change: None,
            unread: false,
        }
    }

    /// The page is shown: the pages around the window are read, those read ahead kept.
    pub fn enter(&mut self) {
        self.follow(Role::Shown);
    }

    /// Now Playing is shown: the page of the current track is read, then kept up to date.
    pub fn prepare(&mut self) {
        self.follow(Role::Ahead);
    }

    /// Neither is shown: nothing more is asked. An answer still on its way is kept only if it
    /// was asked ahead. An edit goes on: the indexes known elsewhere are out of date as well.
    pub fn leave(&mut self) {
        if let Some((ticket, want)) = self.pending
            && want.edits()
        {
            // No edit is taken while another command is under way: it is the oldest.
            let sent = Sent {
                ticket,
                want: Want::Elsewhere,
                changed: self.changed,
            };
            self.elsewhere.insert(0, sent);
            self.waits += 1;
            self.pending = None;
        }
        if self.role == Role::Shown {
            self.forget();
        }
        self.failure = None;
        self.role = Role::Away;
    }

    fn follow(&mut self, role: Role) {
        if self.role == Role::Away {
            self.generation += 1;
        }
        self.retry();
        self.outcome = None;
        self.role = role;
        self.window_at_current();
    }

    /// Rows far from the window are dropped when they come: left behind the current track, the
    /// page read ahead would be asked again and again.
    fn window_at_current(&mut self) {
        self.rows
            .set_window(self.current.unwrap_or(0), FIRST_WINDOW);
    }

    pub fn away(&self) -> bool {
        self.role == Role::Away
    }

    pub fn shown(&self) -> bool {
        self.role == Role::Shown
    }

    /// Not the waits: they hold for the indexes known elsewhere too.
    fn forget(&mut self) {
        self.abandon();
        self.pending = None;
        self.outcome = None;
        self.retry();
        self.release();
        self.unread = false;
        self.rows = Paged::bounded();
    }

    /// Another server answers from now on: a page of the old one says nothing of its queue, even
    /// with the same timestamp and count. The player state has its own update.
    pub fn server_changed(&mut self) {
        self.forget();
        self.settling.clear();
        self.elsewhere.clear();
        self.known = false;
        self.ahead = false;
        self.generation += 1;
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
        // It left LMS before the page was read: its index is one of the older playlist.
        if self.ahead
            && let (Some(of), Some(read)) = (stamp.0, self.stamp.0)
            && of < read
        {
            return Change::None;
        }
        let read_first = std::mem::take(&mut self.ahead);
        // The edit keys wait for rows that nothing else asks for again.
        if self.unread {
            self.failure = None;
        }
        let current = np.index.filter(|i| *i < np.tracks);
        let moved = current != self.current;
        self.current = current;
        let playing = QueueSpot::of(np).playing;
        let replayed = std::mem::replace(&mut self.playing, playing) != playing;
        let changed = self.restamp(stamp);
        if changed {
            self.one_took_effect(np.shuffle);
        } else if read_first {
            // The page gave the rows of a shuffle, not its order: only this state tells it is done.
            let done = |want: &Want| matches!(want, Want::Shuffle(asked) if np.shuffle == Some(*asked));
            self.settling.retain(|want| !done(want));
        }
        if self.away() {
            if changed {
                self.forget();
            }
            return Change::None;
        }
        if self.role == Role::Ahead {
            self.window_at_current();
        }
        if !changed {
            if (moved || replayed) && self.held.as_ref().is_some_and(|held| !held.searching()) {
                self.held_change = Some(HeldChange::Marked);
            }
            return if moved { Change::Mark } else { Change::None };
        }
        self.reload(np.tracks);
        Change::Reload
    }

    /// What the menu of a track depends on.
    pub fn spot(&self) -> QueueSpot {
        QueueSpot {
            current: self.current.unwrap_or(0),
            playing: self.playing,
        }
    }

    fn restamp(&mut self, stamp: (Option<f64>, u32)) -> bool {
        self.known = true;
        let changed = stamp != self.stamp;
        self.stamp = stamp;
        changed
    }

    /// LMS pushes a new playlist per command: the oldest one still waited for. A shuffle moves
    /// every row, so it is not taken for the edit of another controller: its push comes after
    /// its answer and says the order asked. A shuffled load changes the playlist twice: the
    /// push of its first half does not end the wait for the list.
    fn one_took_effect(&mut self, shuffle: Option<Shuffle>) {
        let settled = |want: &Want| match want {
            Want::Shuffle(asked) => shuffle == Some(*asked),
            _ => true,
        };
        if let Some(at) = self.settling.iter().position(settled) {
            self.settling.remove(at);
        } else if !self.changed && matches!(self.pending, Some((_, want)) if want.edits()) {
            self.changed = true;
        } else if let Some(sent) = self.elsewhere.iter_mut().find(|sent| {
            !sent.changed && !matches!(sent.want, Want::Shuffle(_) | Want::ShuffledLoad)
        }) {
            sent.changed = true;
        }
    }

    fn settle(&mut self, want: Want) {
        self.settling.push(want);
        self.waits += 1;
    }

    /// The rows shown are those of an older playlist: they are read again.
    fn reload(&mut self, total: u32) {
        // While loading, the first page asked again gives the total.
        if self.rows.total().is_some() {
            self.rows.clear();
            self.rows.set_total(total);
        }
        self.read_again(total);
    }

    fn read_again(&mut self, total: u32) {
        // A page in flight was read from the old playlist; a tap in flight still counts.
        self.abandon();
        self.retry();
        self.generation += 1;
        if let Some(held) = &mut self.held {
            let change = held.queue_changed(total);
            self.held_changed(change);
        }
    }

    fn held_changed(&mut self, change: HeldChange) {
        if change == HeldChange::Lost {
            self.held = None;
        }
        self.held_change = Some(change);
    }

    /// What is awaited, and which wait it is: another one has its whole bound again.
    pub fn wait(&self) -> Option<(Wait, u64)> {
        let wait = if self.ahead || !self.settling.is_empty() {
            Wait::Playlist
        } else if !self.elsewhere.is_empty() {
            Wait::Answer
        } else {
            return None;
        };
        Some((wait, self.waits))
    }

    /// What is awaited is late: an edit changed nothing, a push or an answer was lost. The rows
    /// are read again without it, and stay shown meanwhile. Returns whether they are.
    pub fn overdue(&mut self) -> bool {
        let late = match self.wait() {
            Some((Wait::Playlist, _)) => {
                self.ahead = false;
                !self.settling.is_empty()
            }
            Some((Wait::Answer, _)) => {
                self.elsewhere.clear();
                true
            }
            None => false,
        };
        self.settling.clear();
        if late {
            // Not `reload`: with the network or LMS gone, nothing would replace the rows.
            self.unread = true;
            self.rows.reread();
            self.read_again(self.rows.total().unwrap_or(0));
        }
        late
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
        if self.away()
            || !self.network_up
            || self.pending.is_some()
            // Without any row yet, the page read ends the wait of the rows if it brings the new
            // playlist; what names the track playing still waits for the player state.
            || !self.settling.is_empty() && !self.rows.holds_none()
            || self.failure.is_some()
        {
            return None;
        }
        // The first page read is the current track's: the list opens on it.
        let current = self.current.unwrap_or(0);
        let page = match self.rows.total() {
            // Before the player state, the playlist it brings would be asked twice.
            _ if self.role == Role::Ahead && (self.stamp.1 == 0 || self.rows.answered(current)) => {
                return None;
            }
            Some(total) if self.role == Role::Ahead && current >= total => return None,
            Some(_) if self.role == Role::Shown => self
                .rows
                .missing()
                .or_else(|| self.held.as_ref()?.wanted())?,
            _ => current / MENU_PAGE,
        };
        let action = LmsAction::QueuePage {
            start: page * MENU_PAGE,
            count: MENU_PAGE,
        };
        Some(self.send(Want::Page(page), action))
    }

    /// Plays the track at `index`, at once, whatever is read; not while an edit is under way.
    /// The track held may be out of the pages kept.
    pub fn play(&mut self, index: u32) -> Option<UiCommand> {
        let known = self.rows.get(index).is_some() || self.held() == Some(index);
        if !known || self.editing() {
            return None;
        }
        self.outcome = None;
        Some(self.send(Want::Play(index), LmsAction::QueuePlay(index)))
    }

    /// The playlist changes: an index known here may name another track.
    fn editing(&self) -> bool {
        !self.settling.is_empty()
            || !self.elsewhere.is_empty()
            || self.unread && !self.rows.holds_none()
            || matches!(self.pending, Some((_, want)) if want.edits())
    }

    /// The command of a menu or of Browse that changes the playlist was sent, under `ticket`.
    pub fn changed_elsewhere(&mut self, ticket: Ticket) {
        self.sent(ticket, Want::Elsewhere);
    }

    /// The command that shuffles, then loads a whole list, was sent under `ticket`.
    pub fn loaded_shuffled(&mut self, ticket: Ticket) {
        self.sent(ticket, Want::ShuffledLoad);
    }

    fn sent(&mut self, ticket: Ticket, want: Want) {
        self.elsewhere.push(Sent {
            ticket,
            want,
            changed: false,
        });
        self.waits += 1;
    }

    /// The order may be changed: like an edit, not while a command is under way, nor before the
    /// player state has caught up with the rows.
    pub fn can_shuffle(&self) -> bool {
        !self.busy() && !self.ahead
    }

    /// The order `asked` was sent, under `ticket`: an edit of every index. The track held stays
    /// held: it is searched in the new order.
    pub fn shuffled(&mut self, ticket: Ticket, asked: Shuffle) {
        self.sent(ticket, Want::Shuffle(asked));
    }

    /// A shuffle is under way: the player state has not said the new order yet.
    pub fn shuffling(&self) -> bool {
        let shuffles = |want: &Want| matches!(want, Want::Shuffle(_));
        self.ahead
            || self.settling.iter().any(shuffles)
            || self.elsewhere.iter().any(|sent| shuffles(&sent.want))
    }

    /// The index of the track playing may be one of an older playlist, for whoever read it in
    /// the player state.
    pub fn ahead(&self) -> bool {
        self.ahead
    }

    /// Returns whether `answer` is the one of a command sent elsewhere.
    pub fn answered_elsewhere(&mut self, answer: &LmsAnswer) -> bool {
        let of = |sent: &Sent| sent.ticket == answer.ticket;
        let Some(at) = self.elsewhere.iter().position(of) else {
            return false;
        };
        let sent = self.elsewhere.remove(at);
        if taken(&answer.result) && !sent.changed {
            self.settle(sent.want);
        }
        true
    }

    /// A command of the user is under way: no edit is taken meanwhile.
    pub fn busy(&self) -> bool {
        self.editing() || matches!(self.pending, Some((_, Want::Play(_))))
    }

    /// The row whose command the server has not answered yet, or whose effect has not come yet.
    pub fn waiting(&self) -> Option<u32> {
        if let Some(want) = self.settling.first() {
            return want.row();
        }
        let (_, want) = self.pending?;
        // Its index is one of the old rows.
        if want.edits() && self.changed {
            return None;
        }
        want.row()
    }

    /// Holds the track at `index`, for a sheet, a swipe or a move: followed when the queue
    /// changes. A track without an id cannot be found again.
    pub fn hold(&mut self, index: u32) -> bool {
        self.release();
        self.held = self
            .rows
            .get(index)
            .and_then(|track| Held::new(track, index));
        self.held.is_some()
    }

    pub fn release(&mut self) {
        self.held = None;
        self.held_change = None;
    }

    /// The track held, kept even when its row is not.
    pub fn held_track(&self) -> Option<&Track> {
        self.held.as_ref().map(Held::track)
    }

    /// Where the track held is; not known while it is searched.
    pub fn held(&self) -> Option<u32> {
        self.held
            .as_ref()
            .filter(|held| !held.searching())
            .map(|held| held.index)
    }

    pub fn take_held_change(&mut self) -> Option<HeldChange> {
        self.held_change.take()
    }

    /// Moves the track held to the index `to`, the one it has afterwards.
    pub fn move_held(&mut self, to: u32) -> Option<UiCommand> {
        let from = self.held()?;
        self.place_held(Want::Move { from, to }, from, to)
    }

    /// Moves the track held after the one playing.
    pub fn play_held_next(&mut self) -> Option<UiCommand> {
        let from = self.held()?;
        let current = self.current?;
        // Taken from above, it makes the current track go up by one.
        let to = if from <= current {
            current
        } else {
            current + 1
        };
        self.place_held(Want::PlayNext(from), from, to)
    }

    fn place_held(&mut self, want: Want, from: u32, to: u32) -> Option<UiCommand> {
        if self.rows.total().is_none_or(|total| to >= total) || from == to {
            return None;
        }
        self.edit(want, LmsAction::QueueMove { from, to })
    }

    /// Removes the track held.
    pub fn remove_held(&mut self) -> Option<UiCommand> {
        let index = self.held()?;
        self.edit(Want::Remove(index), LmsAction::QueueRemove(index))
    }

    /// Empties the queue.
    pub fn clear(&mut self) -> Option<UiCommand> {
        self.rows.total().filter(|total| *total > 0)?;
        self.edit(Want::Clear, LmsAction::QueueClear)
    }

    fn edit(&mut self, want: Want, action: LmsAction) -> Option<UiCommand> {
        if self.busy() {
            return None;
        }
        self.release();
        self.outcome = None;
        self.changed = false;
        Some(self.send(want, action))
    }

    /// A command is never taken back: only a page can be asked again.
    fn abandon(&mut self) {
        if let Some((ticket, Want::Page(_))) = self.pending {
            self.pending = None;
            self.left = Some(ticket);
        }
    }

    /// Takes back the page nobody waits for any more, unless it left already.
    pub fn take_left(&mut self) -> Option<UiCommand> {
        self.left.take().map(UiCommand::Drop)
    }

    fn send(&mut self, want: Want, action: LmsAction) -> UiCommand {
        self.abandon();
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

    /// Takes the outcome of the latest command, once.
    pub fn take_outcome(&mut self) -> Option<Outcome> {
        self.outcome.take()
    }

    /// Asks again what failed.
    pub fn retry(&mut self) {
        self.failure = None;
        self.retries = 0;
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
        let Some((ticket, want)) = self.pending else {
            return false;
        };
        if !self.tickets.is_latest(answer.ticket) || ticket != answer.ticket {
            return false;
        }
        self.pending = None;
        if want.edits() && !self.changed && taken(&answer.result) {
            self.settle(want);
        }
        match (want, answer.result) {
            (Want::Play(_), Ok(_)) => self.outcome = Some(Outcome::Played),
            (Want::Page(index), Ok(LmsReply::Queue(page))) => self.page(index, page),
            (want, Ok(_)) if want.edits() => {
                if matches!(want, Want::PlayNext(_)) {
                    self.outcome = Some(Outcome::PlaysNext);
                }
            }
            (want, Ok(_)) => self.fail(want, LmsFailure::Failed("not a queue page".into())),
            (want, Err(f)) => self.fail(want, f),
        }
        true
    }

    fn page(&mut self, index: u32, page: QueuePage) {
        self.retry();
        self.unread = false;
        // The first page may come before the player state, which then says the same playlist.
        let known = self.known;
        // An empty playlist has no timestamp.
        let of = page.timestamp.filter(|_| page.total > 0);
        let stamp = if of.is_none() && page.total == self.stamp.1 {
            self.stamp
        } else {
            (of, page.total)
        };
        if self.restamp(stamp) && known {
            // One new playlist, one command: one LMS took, else the oldest unanswered, the only one
            // it can be working on. A page does not say the order: a shuffle is not taken for it.
            if self.settling.is_empty()
                && let Some(sent) = self.elsewhere.first_mut()
                && !matches!(sent.want, Want::Shuffle(_) | Want::ShuffledLoad)
            {
                sent.changed = true;
            }
            self.settling.clear();
            self.ahead = true;
            self.waits += 1;
            self.reload(page.total);
        }
        // A page without tracks says offset 0, whatever was asked.
        let offset = if page.items.is_empty() {
            index * MENU_PAGE
        } else {
            page.offset
        };
        // An emptied queue names no current track: the one known is gone.
        if let Some(current) = page.current.or(self.current) {
            self.current = Some(current).filter(|c| *c < page.total);
            if self.role == Role::Ahead {
                self.window_at_current();
            }
        }
        let change = self
            .held
            .as_mut()
            .and_then(|held| held.read(index, offset, &page.items));
        if let Some(change) = change {
            self.held_changed(change);
        }
        self.rows.file(index, offset, page.total, page.items);
    }

    fn fail(&mut self, want: Want, failure: LmsFailure) {
        // The server's text stays in the log: the screen shows catalogue strings only.
        tracing::warn!(?want, %failure, "queue request failed");
        match want {
            // Ahead, nobody waits for a page unless an edit left the rows unread.
            Want::Page(_)
                if (self.shown() || self.unread)
                    && too_slow(&failure)
                    && self.retries < RETRIES =>
            {
                self.retries += 1;
            }
            Want::Page(_) => {
                self.failure = Some(failure);
                if self.held.as_ref().is_some_and(Held::searching) {
                    self.held_changed(HeldChange::Lost);
                }
            }
            Want::Play(_) => self.outcome = Some(Outcome::Failed(failure)),
            _ => self.outcome = Some(Outcome::EditFailed(failure)),
        }
    }

    /// Whether the page shown has nothing yet and asks for it.
    pub fn waits(&self) -> bool {
        self.network_up && self.shown() && self.status() == Status::Loading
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

    pub fn track(&self, index: u32) -> Option<&Track> {
        self.rows.get(index)
    }

    /// A row inside the total whose page was answered without it.
    pub fn unavailable(&self, index: u32) -> bool {
        self.rows.get(index).is_none() && self.rows.answered(index) && index < self.total()
    }
}

#[cfg(test)]
pub(crate) mod tests;
