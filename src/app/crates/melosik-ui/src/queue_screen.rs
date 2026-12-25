//! The Queue screen: `Queue` driven by the window's callbacks, its rows shown a window at a
//! time like Browse's.

use std::cell::RefCell;
use std::rc::Rc;

use melosik_core::{CommandSink, CoverRef, LmsAnswer, LmsFailure, NowPlaying, UiUpdate};
use slint::{ComponentHandle, Model as _, ModelRc, VecModel};

use crate::browse_screen::{MAX_ROWS, Thumbnails};
use crate::covers::{Arrived, Covers};
use crate::queue::{Change, Outcome, Queue, Status};
use crate::sheet_screen::moving;
use crate::text::{Label, Lang};
use crate::window::{FIRST_WINDOW, rows_around};
use crate::{AppWindow, Page, QueueData, QueueRow, QueueState, Theme};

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
    /// The latest tap, when it failed.
    failed: Option<LmsFailure>,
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
        let current = self.queue.current();
        if !self.queue.answer(answer) {
            return false;
        }
        match self.queue.take_outcome() {
            Some(Outcome::Played) => {
                self.failed = None;
                // A page on its way out does not lead anywhere any more.
                if ui.get_page() == Page::Queue {
                    self.show(ui);
                    return true;
                }
            }
            // Once the queue has left, nobody waits for this track any more. It is still shown
            // while it slides away, and may be turned round.
            Some(Outcome::Failed(failure))
                if ui.get_page() == Page::Queue || self.queue.shown() =>
            {
                self.failed = Some(failure);
            }
            Some(Outcome::Failed(_)) | None => {}
        }
        // Not under the finger once the page slides in, nor while it slides away.
        if ui.get_page() != Page::Queue && !self.queue.shown() && self.queue.current() != current {
            self.placed = false;
        }
        self.place();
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
            self.queue.server_changed();
            if !self.queue.shown() {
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
        match self.queue.now_playing(np) {
            Change::None => {}
            Change::Mark if self.queue.shown() || ui.get_page() == Page::Queue => {
                self.show_rows(ui);
            }
            Change::Mark => {
                self.placed = false;
                self.place();
                self.pump(ui);
                self.show(ui);
            }
            Change::Reload => {
                if !self.queue.shown() {
                    self.placed = false;
                    self.place();
                }
                self.covers.clear();
                self.pump(ui);
                self.show(ui);
            }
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
            && (self.queue.failure() == unreachable || self.failed.as_ref() == unreachable)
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
    /// any other page drops the rows and their covers.
    pub fn page_shown(&mut self, ui: &AppWindow, page: Page) {
        match page {
            Page::Queue => {
                // A row can be tapped, and the list scrolled, while the page slides in.
                if self.queue.away() {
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
                self.covers.leave();
                self.show(ui);
                return;
            }
        }
        self.covers.enter();
        self.place();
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

    fn play(&mut self, ui: &AppWindow, index: i32) {
        let Some(command) = u32::try_from(index).ok().and_then(|i| self.queue.play(i)) else {
            return;
        };
        self.failed = None;
        if self.sink.send(command).is_err() {
            self.queue.refused();
            if let Some(Outcome::Failed(failure)) = self.queue.take_outcome() {
                self.failed = Some(failure);
            }
        }
        self.show(ui);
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
        if (first, count) == self.visible || ui.get_page() != Page::Queue {
            return;
        }
        self.visible = (first, count);
        // `show` draws a failure from its kind only, never from its text.
        let state = |q: &Queue| (q.status(), q.failure().map(std::mem::discriminant));
        let before = state(&self.queue);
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
        if moving(ui) {
            return;
        }
        while let Some(command) = self.queue.next_command() {
            if self.sink.send(command).is_ok() {
                return;
            }
            self.queue.refused();
        }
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
        } else if let Some(f) = &self.failed {
            self.failure_text(f, Label::CouldntPlay)
        } else {
            (String::new(), String::new())
        };
        let data = QueueData {
            title: self.label(Label::Queue).into(),
            state,
            state_title: state_title.into(),
            state_sub: state_sub.into(),
            state_action: state_action.into(),
            banner: !banner_title.is_empty(),
            banner_title: banner_title.into(),
            banner_sub: banner_sub.into(),
            total: q.total().min(MAX_ROWS) as i32,
            start: self.start.min(MAX_ROWS) as i32,
            jump: self.jump,
        };
        ui.set_queue_data(data);
        self.show_rows(ui);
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
            return QueueRow::default();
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
    ui.on_queue_scrolled(move |first, count| with(&|s, ui| s.scrolled(ui, first, count)));
    handle
}

#[cfg(test)]
mod tests;
