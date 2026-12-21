//! The Queue screen: `Queue` driven by the window's callbacks, its rows shown a window at a
//! time like Browse's.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use melosik_core::{CommandSink, CoverRef, LmsAnswer, LmsFailure, NowPlaying, UiUpdate};
use slint::{ComponentHandle, Image, Model as _, ModelRc, VecModel};

use crate::browse_screen::{MAX_ROWS, ThumbPixels, Thumbnails};
use crate::queue::{Change, Outcome, Queue, Status};
use crate::text::{Label, Lang};
use crate::window::{FIRST_WINDOW, rows_around};
use crate::{AppWindow, Page, QueueData, QueueRow, QueueState, Theme};

pub struct QueueScreen {
    queue: Queue,
    lang: Lang,
    sink: Rc<dyn CommandSink>,
    thumbs: Option<Rc<dyn Thumbnails>>,
    rows: Rc<VecModel<QueueRow>>,
    shown: bool,
    /// First row in view and how many.
    visible: (u32, u32),
    /// The queue generation `rows` was filled for.
    rows_generation: u64,
    wanted: (Vec<CoverRef>, u32),
    /// Covers of the rows in the window only.
    images: HashMap<CoverRef, Image>,
    /// The latest tap, when it failed.
    failed: Option<LmsFailure>,
    /// Under "Server unreachable": the host and the next attempt.
    server: String,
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
            thumbs,
            rows: Rc::new(VecModel::default()),
            shown: false,
            visible: (0, FIRST_WINDOW),
            rows_generation: 0,
            wanted: (Vec::new(), 0),
            images: HashMap::new(),
            failed: None,
            server: String::new(),
            placed: false,
            jump: 0,
            start: 0,
        }
    }

    /// The model, for what the screen does not show.
    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// A queue answer; one arriving after the page was left changes nothing.
    pub fn answer(&mut self, ui: &AppWindow, answer: LmsAnswer) {
        if !self.queue.answer(answer) {
            return;
        }
        match self.queue.take_outcome() {
            Some(Outcome::Played) => {
                self.failed = None;
                // Left here: the page dispatcher finds the screen borrowed.
                self.page_shown(ui, Page::NowPlaying);
                ui.invoke_choose(Page::NowPlaying);
                return;
            }
            Some(Outcome::Failed(failure)) => self.failed = Some(failure),
            None => {}
        }
        self.place();
        self.pump();
        self.show(ui);
    }

    /// Network, connection and player changes; answers go to `answer`.
    pub fn apply(&mut self, ui: &AppWindow, update: &UiUpdate) {
        if let UiUpdate::NowPlaying(np) = update {
            self.now_playing(ui, np);
        } else if self.queue.apply(update) {
            self.pump();
            self.show(ui);
        }
    }

    fn now_playing(&mut self, ui: &AppWindow, np: &NowPlaying) {
        match self.queue.now_playing(np) {
            Change::None => {}
            Change::Mark => self.show_rows(ui),
            Change::Reload => {
                self.images.clear();
                self.pump();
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
        if self.shown
            && (self.queue.failure() == unreachable || self.failed.as_ref() == unreachable)
        {
            self.show(ui);
        }
    }

    /// Covers prepared since the last call; one no longer in the window is dropped.
    pub fn thumbs(&mut self, ui: &AppWindow, arrived: Vec<(CoverRef, u32, Option<ThumbPixels>)>) {
        let (covers, side) = &self.wanted;
        let mut changed = false;
        for (cover, at, pixels) in arrived {
            if let (true, Some(pixels)) = (at == *side && covers.contains(&cover), pixels) {
                self.images.insert(cover, Image::from_rgb8(pixels));
                changed = true;
            }
        }
        if changed {
            self.show_rows(ui);
        }
    }

    /// The page now on screen: entering Queue reads the playlist, leaving it drops the rows.
    pub fn page_shown(&mut self, ui: &AppWindow, page: Page) {
        let shown = page == Page::Queue;
        if shown == self.shown {
            return;
        }
        self.shown = shown;
        self.failed = None;
        self.placed = false;
        if shown {
            self.queue.enter();
            self.visible = (self.queue.current().unwrap_or(0), FIRST_WINDOW);
            self.pump();
        } else {
            self.queue.leave();
            self.images.clear();
            self.rows.set_vec(Vec::new());
            self.ask(Vec::new(), 0);
        }
        self.show(ui);
    }

    /// Once the length is known, the list scrolls to the current track, given by the first
    /// page when the player state had none.
    fn place(&mut self) {
        if self.placed || self.queue.total() == 0 {
            return;
        }
        self.placed = true;
        let current = self.queue.current().unwrap_or(0);
        self.visible = (current, FIRST_WINDOW);
        self.queue.set_window(current, FIRST_WINDOW);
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
        self.pump();
        self.show(ui);
    }

    fn scrolled(&mut self, ui: &AppWindow, first: i32, count: i32) {
        let first = u32::try_from(first).unwrap_or(0);
        let count = u32::try_from(count).unwrap_or(0);
        if (first, count) == self.visible {
            return;
        }
        self.visible = (first, count);
        // `show` draws a failure from its kind only, never from its text.
        let state = |q: &Queue| (q.status(), q.failure().map(std::mem::discriminant));
        let before = state(&self.queue);
        self.queue.set_window(first, count);
        self.pump();
        if state(&self.queue) == before {
            self.show_rows(ui);
        } else {
            self.show(ui);
        }
    }

    /// A refused request is marked failed and not asked again until a retry or a scroll, so
    /// this ends.
    fn pump(&mut self) {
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

    fn show(&mut self, ui: &AppWindow) {
        let q = &self.queue;
        let status = q.status();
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
            (self.label(Label::NoNetwork), self.label(Label::WifiLost))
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
        let total = self.queue.total().min(MAX_ROWS);
        let (vis_first, vis_count) = self.visible;
        let (first, len) = rows_around(self.visible, total);
        let end = first + len;
        let side = ui.global::<Theme>().get_br_cover().round().max(1.0) as u32;
        let cover = |q: &Queue, i| q.row(i).and_then(|r| r.cover.cloned());
        let in_view = vis_first..vis_first.saturating_add(vis_count).min(total);
        let covers: Vec<CoverRef> = in_view.filter_map(|i| cover(&self.queue, i)).collect();
        self.want(covers, side);
        let window: Vec<CoverRef> = (first..end).filter_map(|i| cover(&self.queue, i)).collect();
        self.images.retain(|c, _| window.contains(c));
        let rows: Vec<QueueRow> = (first..end).map(|i| self.row(i)).collect();
        let generation = self.queue.generation();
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

    fn row(&self, index: u32) -> QueueRow {
        let current = self.queue.current() == Some(index);
        if self.queue.unavailable(index) {
            return QueueRow {
                title: self.label(Label::Unavailable).into(),
                loaded: true,
                current,
                ..QueueRow::default()
            };
        }
        let Some(row) = self.queue.row(index) else {
            return QueueRow::default();
        };
        let image = row.cover.and_then(|c| self.images.get(c));
        QueueRow {
            title: row.title.into(),
            artist: row.artist.into(),
            cover: image.cloned().unwrap_or_default(),
            has_cover: image.is_some(),
            loaded: true,
            available: true,
            current,
        }
    }

    /// The thumbnail path holds one wanted set for every screen: a hidden screen asking would
    /// replace the covers of the one shown.
    fn want(&mut self, covers: Vec<CoverRef>, side: u32) {
        if !self.shown || (self.wanted.0 == covers && self.wanted.1 == side) {
            return;
        }
        self.ask(covers, side);
    }

    fn ask(&mut self, covers: Vec<CoverRef>, side: u32) {
        self.wanted = (covers.clone(), side);
        let Some(thumbs) = &self.thumbs else {
            return;
        };
        for (cover, pixels) in thumbs.want(covers, side) {
            if let Some(pixels) = pixels {
                self.images.insert(cover, Image::from_rgb8(pixels));
            }
        }
    }
}

/// Hands the Queue callbacks of the window to `screen`; the caller keeps the handle to feed
/// it answers, player and network changes, and covers.
pub fn wire_queue(ui: &AppWindow, screen: QueueScreen) -> Rc<RefCell<QueueScreen>> {
    ui.set_queue_rows(ModelRc::from(screen.rows.clone()));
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
