//! The Queue screen: `Queue` driven by the window's callbacks, its rows shown a window at a
//! time like Browse's.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{
    CommandSink, CoverRef, LmsAnswer, LmsFailure, MenuOf, NowPlaying, QueueSpot, Shuffle, Ticket,
    UiCommand, UiUpdate,
};
use slint::{ComponentHandle, Model as _, ModelRc, VecModel};

use crate::browse_screen::{MAX_ROWS, SLOW_AFTER, Thumbnails};
use crate::covers::{Arrived, Covers};
use crate::queue::{Change, HeldChange, Outcome, Queue, Status, Wait};
use crate::sheet::QueueAct;
use crate::sheet_screen::{Head, moving};
use crate::swipe::RowSwipe;
use crate::text::{Label, Lang};
use crate::window::{FIRST_WINDOW, rows_around};
use crate::{AppWindow, ConfirmData, Page, QueueData, QueueRow, QueueState, Theme};

/// A move left alone ends by itself: a tap on a row, later, is meant to play it.
const MOVE_LEFT_ALONE: Duration = Duration::from_secs(60);

/// LMS takes an edit it cannot do for a success, and its playlist then never changes.
pub(crate) const EDIT_SETTLES: Duration = Duration::from_secs(3);

/// The answer of a command sent elsewhere: past what it may wait to be sent, then LMS to answer.
pub const ANSWER_LOST: Duration = Duration::from_secs(25);

/// What the queue holds a track for.
#[derive(Clone, Debug, Default, PartialEq)]
enum Holder {
    #[default]
    None,
    /// The menu of its row.
    Sheet,
    /// Its row is moved aside.
    Swipe,
    /// It is given another place.
    Move { title: String },
}

pub struct QueueScreen {
    queue: Queue,
    lang: Lang,
    sink: Rc<dyn CommandSink>,
    covers: Covers,
    rows: Rc<VecModel<QueueRow>>,
    /// First row in view and how many.
    visible: (u32, u32),
    /// The queue generation `rows` was filled for.
    rows_generation: u64,
    /// The latest command, when it failed, and what to say of it.
    failed: Option<(Label, LmsFailure)>,
    holder: Holder,
    swipe: RowSwipe,
    /// Whether the user is asked to confirm that the queue is cleared.
    clearing: bool,
    /// What the sheet is to be told of the track held.
    news: Option<HeldChange>,
    /// The track played from the sheet plays: Now Playing waits for the sheet to be gone.
    plays: bool,
    /// The track of the sheet was moved after the one playing: the sheet has the banner that
    /// says it.
    plays_next: bool,
    left_alone: slint::Timer,
    settles: slint::Timer,
    /// The wait `settles` bounds.
    watched: Option<(Wait, u64)>,
    /// Whether the page shown waits for its first rows.
    waiting: bool,
    /// It has waited so long that the server is said slow.
    slow: bool,
    late: slint::Timer,
    /// Under "Server unreachable": the host and the next attempt.
    server: String,
    /// Whether something changed while a page slid, not shown yet.
    stale: bool,
    /// Whether the list has been brought to the current track since the page was entered.
    placed: bool,
    jump: i32,
    start: u32,
}

impl QueueScreen {
    pub fn new(lang: Lang, sink: Rc<dyn CommandSink>, thumbs: Option<Rc<dyn Thumbnails>>) -> Self {
        Self {
            queue: Queue::new(),
            lang,
            sink,
            covers: Covers::new(thumbs),
            rows: Rc::new(VecModel::default()),
            visible: (0, FIRST_WINDOW),
            rows_generation: 0,
            failed: None,
            holder: Holder::None,
            swipe: RowSwipe::default(),
            clearing: false,
            news: None,
            plays: false,
            plays_next: false,
            left_alone: slint::Timer::default(),
            settles: slint::Timer::default(),
            watched: None,
            waiting: false,
            slow: false,
            late: slint::Timer::default(),
            server: String::new(),
            stale: false,
            placed: false,
            jump: 0,
            start: 0,
        }
    }

    /// The model, for what the screen does not show.
    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// A queue answer. A page asked ahead is kept wherever it finds the screens.
    /// Returns whether Now Playing is to be shown: the track tapped plays.
    #[must_use]
    pub fn answer(&mut self, ui: &AppWindow, answer: LmsAnswer) -> bool {
        if self.answered_elsewhere(ui, &answer) {
            return false;
        }
        let (current, generation) = (self.queue.current(), self.queue.generation());
        if !self.queue.answer(answer) {
            return false;
        }
        // The page read was the one of another playlist.
        if self.queue.generation() != generation {
            self.covers.clear();
            if !self.queue.shown() {
                self.placed = false;
            }
        }
        self.follow_held();
        self.watch(ui);
        match self.queue.take_outcome() {
            Some(Outcome::Played) => {
                self.failed = None;
                // A page on its way out does not lead anywhere any more, and a sheet opened
                // since is not taken away, nor is a question.
                if ui.get_page() == Page::Queue && !ui.get_sheet_open() && !self.clearing {
                    if ui.get_sheet_rise() > 0.0 {
                        self.plays = true;
                    } else {
                        self.show(ui);
                        return true;
                    }
                }
            }
            Some(Outcome::PlaysNext) => {
                self.failed = None;
                self.plays_next = true;
            }
            // Once the queue has left, nobody waits for this track any more. It is still shown
            // while it slides away, and may be turned round.
            Some(outcome) if ui.get_page() == Page::Queue || self.queue.shown() => {
                self.fails(outcome);
            }
            Some(_) | None => {}
        }
        // Not under the finger once the page slides in, nor while it slides away.
        if ui.get_page() != Page::Queue && !self.queue.shown() && self.queue.current() != current {
            self.placed = false;
        }
        self.reopen(ui);
        self.place();
        self.lead(ui);
        self.pump(ui);
        self.show(ui);
        false
    }

    /// Network, connection, player and language changes; answers go to `answer`.
    pub fn apply(&mut self, ui: &AppWindow, update: &UiUpdate) {
        if let UiUpdate::NowPlaying(np) = update {
            self.now_playing(ui, np);
        } else if let UiUpdate::Settings(settings) = update {
            let lang = Lang::from(settings.language);
            if lang != self.lang {
                self.lang = lang;
                self.show(ui);
            }
        } else if *update == UiUpdate::ServerChanged {
            self.failed = None;
            self.let_go(ui);
            self.sheet_closed();
            self.queue.server_changed();
            self.watch(ui);
            if self.queue.shown() {
                self.reopen(ui);
            } else {
                self.placed = false;
                self.place();
            }
            self.covers.clear();
            self.pump(ui);
            self.show(ui);
        } else if self.queue.apply(update) {
            self.pump(ui);
            self.show(ui);
        }
    }

    fn now_playing(&mut self, ui: &AppWindow, np: &NowPlaying) {
        let change = self.queue.now_playing(np);
        self.follow_held();
        self.watch(ui);
        match change {
            // Rows left unread are asked again at each player state.
            Change::None => self.pump(ui),
            Change::Mark if self.queue.shown() || ui.get_page() == Page::Queue => {
                if ui.get_queue_beside() {
                    self.lead(ui);
                    self.show(ui);
                } else {
                    self.show_rows(ui);
                }
                self.pump(ui);
            }
            Change::Mark => {
                self.placed = false;
                self.place();
                self.pump(ui);
                self.show(ui);
            }
            Change::Reload => {
                if self.queue.shown() {
                    self.reopen(ui);
                } else {
                    self.placed = false;
                }
                self.place();
                self.covers.clear();
                self.lead(ui);
                self.pump(ui);
                self.show(ui);
            }
        }
    }

    /// The queue beside Now playing knows the track that plays, and follows it or not.
    fn lead(&mut self, ui: &AppWindow) {
        if ui.get_queue_beside() && self.queue.shown() {
            self.start = self.queue.current().unwrap_or(self.start);
        }
    }

    /// Beside the track, a queue that lost the rows in view, or its track among them, opens on
    /// its new track: the list alone would stop at its last rows.
    fn reopen(&mut self, ui: &AppWindow) {
        let (total, (first, count)) = (self.queue.total(), self.visible);
        let lost =
            (first..first.saturating_add(count)).contains(&self.start) && self.start >= total;
        if ui.get_queue_beside() && (first >= total || lost) {
            self.placed = false;
        }
    }

    /// Called each tick: the countdown under "Server unreachable" moves.
    pub fn set_server(&mut self, ui: &AppWindow, detail: String) {
        if detail == self.server {
            return;
        }
        self.server = detail;
        let unreachable = Some(&LmsFailure::NotConnected);
        if self.covers.shown()
            && (self.queue.failure() == unreachable
                || self.failed.as_ref().map(|(_, why)| why) == unreachable)
        {
            self.show(ui);
        }
    }

    /// Covers prepared since the last call; one no longer in the window is dropped.
    pub fn thumbs(&mut self, ui: &AppWindow, arrived: Vec<Arrived>) {
        if self.covers.arrived(arrived) {
            self.show_rows(ui);
        }
    }

    /// The page now on screen. Now Playing reads the rows Queue opens on, Queue the others,
    /// any other page drops the rows and their covers. Now Playing with the queue beside it is
    /// the Queue page for all this.
    pub fn page_shown(&mut self, ui: &AppWindow, page: Page) {
        match page {
            _ if page == Page::Queue || (page == Page::NowPlaying && ui.get_queue_beside()) => {
                // A row can be tapped, and the list scrolled, while the page slides in.
                if self.queue.away() || page == Page::NowPlaying {
                    self.failed = None;
                }
                if !self.queue.shown() {
                    self.queue.enter();
                    if self.placed {
                        self.queue.set_window(self.visible.0, self.visible.1);
                    }
                }
            }
            Page::NowPlaying => {
                self.failed = None;
                self.placed = false;
                self.queue.prepare();
            }
            _ if self.queue.away() => {
                if self.stale {
                    self.show(ui);
                }
                return;
            }
            _ => {
                self.failed = None;
                self.placed = false;
                self.queue.leave();
                self.drop_left();
                self.watch(ui);
                self.covers.leave();
                self.show(ui);
                return;
            }
        }
        self.covers.enter();
        self.place();
        // Rows removed or moved on the Queue page gave the track another place.
        self.lead(ui);
        self.pump(ui);
        self.show(ui);
    }

    /// The sheet over the page is at rest: what came while it moved is asked and shown.
    pub(crate) fn settle(&mut self, ui: &AppWindow) {
        self.pump(ui);
        if self.stale {
            self.show(ui);
        }
    }

    /// Once the length is known, the list scrolls to the current track, given by the first
    /// page when the player state had none.
    fn place(&mut self) {
        // A page asked before leaving may still arrive.
        if self.placed || self.queue.away() || self.queue.total() == 0 {
            return;
        }
        self.placed = true;
        let current = self.queue.current().unwrap_or(0);
        // The list stops at its last row.
        let first = current.min(self.queue.total().saturating_sub(FIRST_WINDOW));
        self.visible = (first, FIRST_WINDOW);
        self.queue.set_window(first, FIRST_WINDOW);
        self.start = current;
        self.jump = self.jump.wrapping_add(1);
    }

    /// A tap on a row: the place of the track being moved, or the track to play.
    fn play(&mut self, ui: &AppWindow, index: i32) {
        let Ok(index) = u32::try_from(index) else {
            return;
        };
        if matches!(self.holder, Holder::Move { .. }) {
            self.place_at(ui, index);
        } else {
            let command = self.queue.play(index);
            self.run(ui, command);
        }
    }

    /// Where the track was moved to is not known while it is searched: the tap is then lost.
    fn place_at(&mut self, ui: &AppWindow, to: u32) {
        if self.queue.held() == Some(to) {
            self.let_go(ui);
            self.show(ui);
        } else if let Some(command) = self.queue.move_held(to) {
            self.holder = Holder::None;
            self.left_alone.stop();
            self.run(ui, Some(command));
        }
    }

    fn run(&mut self, ui: &AppWindow, command: Option<UiCommand>) {
        let Some(command) = command else {
            return;
        };
        self.failed = None;
        if self.sink.send(command).is_err() {
            self.queue.refused();
            if let Some(outcome) = self.queue.take_outcome() {
                self.fails(outcome);
            }
        }
        // The page being read may be from before the command: nobody waits for it any more.
        self.drop_left();
        self.show(ui);
    }

    fn fails(&mut self, outcome: Outcome) {
        self.failed = match outcome {
            Outcome::Played | Outcome::PlaysNext => None,
            Outcome::Failed(why) => Some((Label::CouldntPlay, why)),
            Outcome::EditFailed(why @ (LmsFailure::Expired | LmsFailure::TimedOut)) => {
                Some((Label::NoResponse, why))
            }
            Outcome::EditFailed(why) => Some((Label::CouldntAct, why)),
        };
    }

    /// Passes on what became of the track held.
    fn follow_held(&mut self) {
        let Some(change) = self.queue.take_held_change() else {
            return;
        };
        if self.holder == Holder::Swipe {
            match change {
                // Slint goes on with the finger and the index of its press, now another track's.
                HeldChange::Searching => self.swipe.rebuilt(),
                HeldChange::Found(to) => self.swipe.follow(to as usize),
                HeldChange::Marked | HeldChange::Lost => {}
            }
            if self.swipe.row().is_none() {
                self.queue.release();
                self.holder = Holder::None;
                return;
            }
        }
        if change == HeldChange::Lost {
            self.swipe.close();
            self.left_alone.stop();
        }
        if change == HeldChange::Lost || self.holder == Holder::Sheet {
            self.news = Some(change);
        }
        if change == HeldChange::Lost {
            self.holder = Holder::None;
        }
    }

    /// What became of the track the sheet is open on. `Lost` comes for a swiped row and for a
    /// move too: the sheet has the banner that says it.
    pub(crate) fn take_news(&mut self) -> Option<HeldChange> {
        self.news.take()
    }

    /// Whether the banner that says that the track of the sheet plays next is to be shown.
    pub(crate) fn take_plays_next(&mut self) -> bool {
        std::mem::take(&mut self.plays_next)
    }

    /// The command of a menu or of Browse that changes the queue was sent: the rows may be out
    /// of date.
    pub(crate) fn changed_elsewhere(&mut self, ui: &AppWindow, ticket: Ticket) {
        self.queue.changed_elsewhere(ticket);
        self.watch(ui);
        self.show(ui);
    }

    /// The same for a list that Browse has loaded shuffled.
    pub(crate) fn loaded_shuffled(&mut self, ui: &AppWindow, ticket: Ticket) {
        self.queue.loaded_shuffled(ticket);
        self.watch(ui);
        self.show(ui);
    }

    /// Whether the order of the tracks may be changed: not while a row is given another place,
    /// nor before the queue knows what the last edit made of it.
    pub(crate) fn can_shuffle(&self) -> bool {
        !matches!(self.holder, Holder::Move { .. }) && self.queue.can_shuffle()
    }

    /// The command of the playback modes that gives the queue another order was sent.
    pub(crate) fn shuffled(&mut self, ui: &AppWindow, ticket: Ticket, asked: Shuffle) {
        self.failed = None;
        self.queue.shuffled(ticket, asked);
        self.watch(ui);
        self.show(ui);
    }

    pub(crate) fn shuffling(&self) -> bool {
        self.queue.shuffling()
    }

    /// A playback mode asked from this page was not set.
    pub(crate) fn cannot(&mut self, ui: &AppWindow, why: LmsFailure) {
        self.failed = Some((Label::CouldntAct, why));
        self.show(ui);
    }

    /// Whether `answer` is the one of a command that the queue waits for without having sent it.
    pub(crate) fn answered_elsewhere(&mut self, ui: &AppWindow, answer: &LmsAnswer) -> bool {
        let ours = self.queue.answered_elsewhere(answer);
        if ours {
            self.watch(ui);
            self.show(ui);
        }
        ours
    }

    /// Bounds what the queue waits for.
    fn watch(&mut self, ui: &AppWindow) {
        ui.set_order_held(!self.can_shuffle());
        let wait = self.queue.wait();
        if wait == self.watched {
            return;
        }
        self.watched = wait;
        let bound = match wait {
            None => {
                self.settles.stop();
                return;
            }
            Some((Wait::Playlist, _)) => EDIT_SETTLES,
            Some((Wait::Answer, _)) => ANSWER_LOST,
        };
        let weak = ui.as_weak();
        self.settles
            .start(slint::TimerMode::SingleShot, bound, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_queue_overdue();
                }
            });
    }

    fn drop_left(&mut self) {
        if let Some(command) = self.queue.take_left()
            && self.sink.send(command).is_err()
        {
            tracing::debug!("a queue page left is read all the same");
        }
    }

    /// Asking the page again by itself does not start the wait over.
    fn watch_page(&mut self, ui: &AppWindow) {
        let waits = self.queue.waits();
        if waits == self.waiting {
            return;
        }
        self.waiting = waits;
        self.slow = false;
        if !waits {
            self.late.stop();
            return;
        }
        let weak = ui.as_weak();
        self.late
            .start(slint::TimerMode::SingleShot, SLOW_AFTER, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_queue_slow();
                }
            });
    }

    fn slow(&mut self, ui: &AppWindow) {
        self.slow = self.waiting;
        self.show(ui);
    }

    fn overdue(&mut self, ui: &AppWindow) {
        let late = self.queue.overdue();
        self.watch(ui);
        if late {
            self.follow_held();
            self.pump(ui);
            self.show(ui);
        }
    }

    /// The track at `index` as the header of a sheet, where its menu is asked, and whether it
    /// can be moved. It is held for the sheet; the key of a row moved aside only puts it back.
    pub(crate) fn menu_of(&mut self, ui: &AppWindow, index: i32) -> Option<(Head, MenuOf, bool)> {
        if matches!(self.holder, Holder::Move { .. }) {
            return None;
        }
        if self.holder == Holder::Swipe {
            self.let_go(ui);
            return None;
        }
        let index = u32::try_from(index).ok()?;
        let item = self.item(index)?;
        if !self.queue.hold(index) {
            return None;
        }
        self.holder = Holder::Sheet;
        self.plays = false;
        self.news = None;
        Some(item)
    }

    /// The same for the track held, wherever it is now: maybe out of the pages kept.
    pub(crate) fn held_item(&self) -> Option<(MenuOf, bool)> {
        let of = self.queue.held_track()?.menu(self.queue.held()?)?;
        Some((of, self.queue.total() > 1))
    }

    pub(crate) fn spot(&self) -> QueueSpot {
        self.queue.spot()
    }

    fn item(&self, index: u32) -> Option<(Head, MenuOf, bool)> {
        let of = self.queue.track(index)?.menu(index)?;
        let row = self.queue.row(index)?;
        let head = Head {
            title: row.title.to_owned(),
            subtitle: row.artist.to_owned(),
            cover: row.cover.and_then(|c| self.covers.get(c)).cloned(),
        };
        Some((head, of, self.queue.total() > 1))
    }

    /// Whether the keys of a sheet that name a track by its index take no press. `on_row`: the
    /// sheet is the one of the track held, otherwise its index comes from the player state.
    pub(crate) fn takes_no_act(&self, on_row: bool) -> bool {
        let out_of_date = if on_row {
            self.queue.held().is_none()
        } else {
            self.queue.ahead()
        };
        self.queue.busy() || out_of_date
    }

    /// How many tracks the menu of the whole queue is about, when it may open.
    pub(crate) fn whole(&mut self, ui: &AppWindow) -> Option<u32> {
        if matches!(self.holder, Holder::Move { .. }) || self.queue.status() != Status::Ready {
            return None;
        }
        self.let_go(ui);
        Some(self.queue.total()).filter(|total| *total > 0)
    }

    pub(crate) fn total(&self) -> u32 {
        self.queue.total()
    }

    /// The sheet is closed: its track is not followed any more.
    pub(crate) fn sheet_closed(&mut self) {
        if self.holder == Holder::Sheet {
            self.queue.release();
            self.holder = Holder::None;
        }
    }

    /// What was chosen in the sheet, on the track held for it.
    pub(crate) fn act(&mut self, ui: &AppWindow, act: QueueAct) {
        let held = self.queue.held();
        let track = self.queue.held_track().filter(|_| held.is_some());
        let title = track.map(|t| t.title.clone());
        match (act, title) {
            (QueueAct::Move, Some(title)) => {
                self.holder = Holder::Move { title };
                self.touched(ui);
            }
            (QueueAct::Play, _) => {
                let command = held.and_then(|i| self.queue.play(i));
                self.run(ui, command);
            }
            (QueueAct::PlayNext, _) => {
                let command = self.queue.play_held_next();
                self.run(ui, command);
            }
            (QueueAct::Remove, _) => {
                let command = self.queue.remove_held();
                self.run(ui, command);
            }
            (QueueAct::Clear, _) => self.clearing = self.queue.total() > 0,
            (QueueAct::Move, None) | (QueueAct::Save, _) => {}
        }
        self.sheet_closed();
        self.show(ui);
    }

    /// A move under way ends when nothing is touched for a while.
    fn touched(&self, ui: &AppWindow) {
        if matches!(self.holder, Holder::Move { .. }) {
            let weak = ui.as_weak();
            self.left_alone
                .start(slint::TimerMode::SingleShot, MOVE_LEFT_ALONE, move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.invoke_queue_let_go();
                    }
                });
        }
    }

    /// Gives up the row moved aside, the move and the question, and sends nothing. The menu of a
    /// row has its own way out.
    fn let_go(&mut self, ui: &AppWindow) {
        self.plays = false;
        self.clearing = false;
        self.show_confirm(ui);
        if self.holder == Holder::None || self.holder == Holder::Sheet {
            return;
        }
        self.holder = Holder::None;
        self.queue.release();
        self.left_alone.stop();
        self.swipe.close();
        self.show(ui);
        self.show_swipe(ui);
    }

    fn swiped(&mut self, ui: &AppWindow, index: i32, dx: f32, dy: f32) {
        // -1: the empty place at the end of a list in two columns.
        let Ok(row) = usize::try_from(index) else {
            return;
        };
        self.swipe_by(ui, |s| s.moved(row, dx, dy));
    }

    /// Whether a tap on the row is one, and not the end of a swipe or what puts one back.
    fn tapped(&mut self, ui: &AppWindow, index: i32, dx: f32, dy: f32) -> bool {
        let Ok(row) = usize::try_from(index) else {
            return false;
        };
        if matches!(self.holder, Holder::Move { .. }) {
            return RowSwipe::default().tapped(row, dx, dy);
        }
        let mut tap = false;
        self.swipe_by(ui, |s| tap = s.tapped(row, dx, dy));
        tap
    }

    /// Lets the finger move the rows aside, and holds the track of the one it takes.
    fn swipe_by(&mut self, ui: &AppWindow, by: impl FnOnce(&mut RowSwipe)) {
        if matches!(self.holder, Holder::Move { .. } | Holder::Sheet) {
            return;
        }
        // The row moved aside is out of sight until its track is found: another one may be at its
        // place.
        if self.holder == Holder::Swipe && self.queue.held().is_none() {
            self.swipe.close();
        }
        let before = self.swipe.row();
        by(&mut self.swipe);
        let row = self.swipe.row();
        if row != before || (row.is_none() && self.holder == Holder::Swipe) {
            self.queue.release();
            self.holder = Holder::None;
            if let Some(row) = row {
                let row = u32::try_from(row).unwrap_or(u32::MAX);
                if !self.queue.busy() && self.queue.hold(row) {
                    self.holder = Holder::Swipe;
                } else {
                    self.swipe.close();
                }
            }
        }
        self.show_swipe(ui);
    }

    fn remove(&mut self, ui: &AppWindow, index: i32) {
        let open = usize::try_from(index).is_ok_and(|row| self.swipe.is_open(row));
        if self.holder != Holder::Swipe || !open {
            return;
        }
        if let Some(command) = self.queue.remove_held() {
            self.holder = Holder::None;
            self.swipe.close();
            self.run(ui, Some(command));
            self.show_swipe(ui);
        }
    }

    fn clear(&mut self, ui: &AppWindow) {
        if !self.clearing {
            return;
        }
        if let Some(command) = self.queue.clear() {
            self.clearing = false;
            self.run(ui, Some(command));
        }
    }

    /// Whether Now Playing is to be shown, now that the sheet the track was played from is gone.
    #[must_use]
    pub(crate) fn take_plays(&mut self, ui: &AppWindow) -> bool {
        !moving(ui) && std::mem::take(&mut self.plays) && ui.get_page() == Page::Queue
    }

    fn retry(&mut self, ui: &AppWindow) {
        self.failed = None;
        self.queue.retry();
        self.pump(ui);
        self.show(ui);
    }

    fn scrolled(&mut self, ui: &AppWindow, first: i32, count: i32) {
        let first = u32::try_from(first).unwrap_or(0);
        let count = u32::try_from(count).unwrap_or(0);
        // A list dropped with its page may still report.
        let listed = ui.get_page() == Page::Queue || ui.get_queue_beside();
        if (first, count) == self.visible || !listed {
            return;
        }
        self.visible = (first, count);
        // `show` draws a failure from its kind only, never from its text.
        let state = |q: &Queue| (q.status(), q.failure().map(std::mem::discriminant));
        let before = state(&self.queue);
        self.touched(ui);
        self.queue.set_window(first, count);
        self.pump(ui);
        if state(&self.queue) == before {
            self.show_rows(ui);
        } else {
            self.show(ui);
        }
    }

    /// A refused request is marked failed and not asked again until a retry or a scroll, so
    /// this ends. Nothing is asked while a page or a sheet moves: its end comes here again.
    fn pump(&mut self, ui: &AppWindow) {
        self.drop_left();
        if moving(ui) {
            return;
        }
        while let Some(command) = self.queue.next_command() {
            if self.sink.send(command).is_ok() {
                return;
            }
            self.queue.refused();
        }
        self.follow_held();
    }

    /// "Server unreachable" only when no server answers; a server that answered and
    /// refused gets `refused`.
    fn failure_text(&self, failure: &LmsFailure, refused: Label) -> (String, String) {
        match failure {
            LmsFailure::NotConnected => (self.label(Label::ServerUnreachable), self.server.clone()),
            _ => (self.label(refused), String::new()),
        }
    }

    fn label(&self, label: Label) -> String {
        self.lang.label(label).to_owned()
    }

    /// Nothing changes on a page that slides or under a sheet that moves; `page_shown` and
    /// `settle` show it all.
    fn show(&mut self, ui: &AppWindow) {
        self.watch_page(ui);
        ui.set_order_held(!self.can_shuffle());
        self.stale = moving(ui);
        if self.stale {
            return;
        }
        let q = &self.queue;
        // Opened from another page than Now Playing, the page slides in before its rows.
        let status = if q.away() {
            Status::Loading
        } else {
            q.status()
        };
        let none = || (String::new(), String::new(), String::new());
        let (state, (state_title, state_sub, state_action)) = match &status {
            Status::Ready => (QueueState::Ready, none()),
            Status::Loading if self.slow => {
                let sub = self.label(Label::SlowServer);
                (QueueState::Loading, (String::new(), sub, String::new()))
            }
            Status::Loading => (QueueState::Loading, none()),
            Status::Empty => (
                QueueState::Empty,
                (
                    self.label(Label::QueueEmpty),
                    self.label(Label::AddFromBrowse),
                    self.label(Label::Browse),
                ),
            ),
            Status::Error(f) => {
                let (title, sub) = self.failure_text(f, Label::CouldntLoad);
                (QueueState::Error, (title, sub, self.label(Label::Retry)))
            }
        };
        let kept = q.failure().filter(|_| status == Status::Ready);
        let (banner_title, banner_sub) = if q.network_banner() {
            // Nothing else is kept: the title alone then stays true.
            let kept = match status {
                Status::Ready => self.label(Label::WifiLostList),
                _ => String::new(),
            };
            (self.label(Label::NoNetwork), kept)
        } else if let Some(f) = kept {
            self.failure_text(f, Label::CouldntLoad)
        } else if let Some((label, f)) = &self.failed {
            self.failure_text(f, *label)
        } else {
            (String::new(), String::new())
        };
        let hint = match &self.holder {
            Holder::Move { title } => Some(self.lang.place_of(title)),
            _ => None,
        };
        let data = QueueData {
            title: self.label(Label::Queue).into(),
            state,
            state_title: state_title.into(),
            state_sub: state_sub.into(),
            state_action: state_action.into(),
            slow: self.slow && status == Status::Loading,
            banner: !banner_title.is_empty(),
            banner_title: banner_title.into(),
            banner_sub: banner_sub.into(),
            total: q.total().min(MAX_ROWS) as i32,
            start: self.start.min(MAX_ROWS) as i32,
            jump: self.jump,
            moving: hint.is_some(),
            menu: hint.is_none() && status == Status::Ready,
            hint: hint.unwrap_or_default().into(),
            cancel: self.label(Label::Cancel).into(),
            remove: self.label(Label::Remove).into(),
        };
        self.clearing &= q.total() > 0;
        ui.set_queue_data(data);
        self.show_confirm(ui);
        self.show_rows(ui);
    }

    fn show_confirm(&self, ui: &AppWindow) {
        if !self.clearing && !ui.get_queue_confirm().open {
            return;
        }
        ui.set_queue_confirm(ConfirmData {
            open: self.clearing,
            title: self.label(Label::ClearQueueAsk).into(),
            detail: self.lang.clears(self.queue.total()).into(),
            cancel: self.label(Label::Cancel).into(),
            ok: self.label(Label::Clear).into(),
            ok_dim: self.queue.busy(),
            ..ConfirmData::default()
        });
    }

    fn show_swipe(&self, ui: &AppWindow) {
        let view = if self.holder == Holder::Swipe && self.queue.held().is_some() {
            self.swipe.view()
        } else {
            crate::RowSwipeData::default()
        };
        if ui.get_queue_swipe() != view {
            ui.set_queue_swipe(view);
        }
    }

    /// Same window as Browse's: its length depends on the count in view and the total only,
    /// so a finger held on a row keeps its press while scrolling. A changed queue rebuilds
    /// the rows, so a press held across it does not play the track that moved under it.
    fn show_rows(&mut self, ui: &AppWindow) {
        if moving(ui) {
            self.stale = true;
            return;
        }
        if self.queue.away() {
            self.rows.set_vec(Vec::new());
            return;
        }
        let total = self.queue.total().min(MAX_ROWS);
        let (vis_first, vis_count) = self.visible;
        // Ahead, the rows in view only: the frame of the tap builds them all.
        let (first, len) = if self.queue.shown() {
            rows_around(self.visible, total)
        } else {
            (vis_first, vis_count.min(total))
        };
        let end = first + len;
        let side = ui.global::<Theme>().get_br_cover().round().max(1.0) as u32;
        let cover = |q: &Queue, i| q.row(i).and_then(|r| r.cover.cloned());
        let in_view = vis_first..vis_first.saturating_add(vis_count).min(total);
        let covers: Vec<CoverRef> = in_view.filter_map(|i| cover(&self.queue, i)).collect();
        self.covers.want(covers, side);
        let window: Vec<CoverRef> = (first..end).filter_map(|i| cover(&self.queue, i)).collect();
        self.covers.keep(&window);
        let rows: Vec<QueueRow> = (first..end).map(|i| self.row(i)).collect();
        let generation = self.queue.generation();
        if self.rows_generation == generation {
            self.widen(&rows, first, ui.get_queue_first());
        }
        if self.rows.row_count() == rows.len() && self.rows_generation == generation {
            for (i, row) in rows.into_iter().enumerate() {
                // `Image` equality compares the buffer pointers, not the pixels.
                if self.rows.row_data(i).as_ref() != Some(&row) {
                    self.rows.set_row_data(i, row);
                }
            }
        } else {
            self.rows.set_vec(rows);
            self.rows_generation = generation;
        }
        if ui.get_queue_first() != first as i32 {
            ui.set_queue_first(first as i32);
        }
        self.show_swipe(ui);
    }

    /// Adds the rows of `wider` around those held, which keep their elements: a list opened on
    /// rows read ahead is not built again. `first` and `held` are the indexes of their first
    /// rows.
    fn widen(&self, wider: &[QueueRow], first: u32, held: i32) {
        let Some(before) = usize::try_from(held)
            .ok()
            .and_then(|held| held.checked_sub(first as usize))
        else {
            return;
        };
        let count = self.rows.row_count();
        if count == 0 || count >= wider.len() || before + count > wider.len() {
            return;
        }
        for (i, row) in wider[..before].iter().enumerate() {
            self.rows.insert(i, row.clone());
        }
        self.rows.extend(wider[before + count..].iter().cloned());
    }

    fn row(&self, index: u32) -> QueueRow {
        let current = self.queue.current() == Some(index);
        let waiting = self.queue.waiting() == Some(index);
        let held = matches!(self.holder, Holder::Move { .. }) && self.queue.held() == Some(index);
        if self.queue.unavailable(index) {
            return QueueRow {
                title: self.label(Label::Unavailable).into(),
                loaded: true,
                current,
                waiting,
                ..QueueRow::default()
            };
        }
        let Some(row) = self.queue.row(index) else {
            return QueueRow {
                held,
                ..QueueRow::default()
            };
        };
        let image = row.cover.and_then(|c| self.covers.get(c));
        QueueRow {
            title: row.title.into(),
            artist: row.artist.into(),
            cover: image.cloned().unwrap_or_default(),
            has_cover: image.is_some(),
            loaded: true,
            available: true,
            current,
            waiting,
            menu: self.queue.track(index).is_some_and(|t| t.id.is_some()),
            held,
        }
    }
}

/// Hands the Queue callbacks of the window to `screen`; the caller keeps the handle to feed
/// it answers, player and network changes, and covers.
pub fn wire_queue(ui: &AppWindow, mut screen: QueueScreen) -> Rc<RefCell<QueueScreen>> {
    ui.set_queue_rows(ModelRc::from(screen.rows.clone()));
    // The first opening slides in before the screen is told of it.
    screen.show(ui);
    let screen = Rc::new(RefCell::new(screen));
    let handle = screen.clone();
    let weak = ui.as_weak();
    let with = move |f: &dyn Fn(&mut QueueScreen, &AppWindow)| {
        if let Some(ui) = weak.upgrade() {
            // A callback raised while the screen is borrowed finds it busy: the screen
            // already handles what it would do.
            match screen.try_borrow_mut() {
                Ok(mut s) => f(&mut s, &ui),
                Err(_) => tracing::debug!("queue callback while the screen is busy"),
            }
        }
    };
    let w = with.clone();
    ui.on_queue_play(move |i| w(&|s, ui| s.play(ui, i)));
    let w = with.clone();
    ui.on_queue_retry(move || w(&|s, ui| s.retry(ui)));
    let w = with.clone();
    ui.on_queue_beside_changed(move || {
        w(&|s, ui| {
            // A change of page says it by itself, before this deferred call: once more would
            // take away a failure told since.
            let page = ui.get_page() == Page::NowPlaying && !moving(ui);
            if page && ui.get_queue_beside() != s.queue.shown() {
                s.page_shown(ui, Page::NowPlaying);
            }
        });
    });
    let w = with.clone();
    ui.on_queue_swiped(move |i, dx, dy| w(&|s, ui| s.swiped(ui, i, dx, dy)));
    let w = with.clone();
    ui.on_queue_swipe_released(move || w(&|s, ui| s.swipe_by(ui, RowSwipe::released)));
    let w = with.clone();
    ui.on_queue_tapped(move |i, dx, dy| {
        let tap = Cell::new(false);
        w(&|s, ui| tap.set(s.tapped(ui, i, dx, dy)));
        tap.get()
    });
    let w = with.clone();
    ui.on_queue_elsewhere(move || w(&|s, ui| s.swipe_by(ui, RowSwipe::close)));
    let w = with.clone();
    ui.on_queue_remove(move |i| w(&|s, ui| s.remove(ui, i)));
    let w = with.clone();
    ui.on_queue_let_go(move || w(&|s, ui| s.let_go(ui)));
    let w = with.clone();
    ui.on_queue_touched(move || w(&|s, ui| s.touched(ui)));
    let w = with.clone();
    let weak = ui.as_weak();
    ui.on_queue_overdue(move || {
        w(&|s, ui| s.overdue(ui));
        if let Some(ui) = weak.upgrade() {
            ui.invoke_queue_gave_up();
        }
    });
    let w = with.clone();
    ui.on_queue_slow(move || w(&|s, ui| s.slow(ui)));
    let w = with.clone();
    ui.on_queue_clear_cancel(move || w(&|s, ui| s.let_go(ui)));
    let w = with.clone();
    ui.on_queue_clear_ok(move || w(&|s, ui| s.clear(ui)));
    ui.on_queue_scrolled(move |first, count| with(&|s, ui| s.scrolled(ui, first, count)));
    handle
}

#[cfg(test)]
mod tests;
