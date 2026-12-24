//! The Browse screen: `Browse` driven by the window's callbacks, its rows shown a window at a
//! time.

use std::cell::RefCell;
use std::rc::Rc;

use melosik_core::{ActionKind, CommandSink, CoverRef, LmsAnswer, LmsFailure, UiCommand, UiUpdate};
use slint::{ComponentHandle, Model as _, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};

use crate::browse::{Browse, HomeEntry, Outcome, Status, Style};
use crate::covers::{Arrived, Covers};
use crate::text::{Label, Lang};
use crate::window::{FIRST_WINDOW, rows_around};
use crate::{AppWindow, BrowseData, BrowseHome, BrowseIcon, BrowseRow, BrowseState, Page, Theme};

pub type ThumbPixels = SharedPixelBuffer<Rgb8Pixel>;

/// Covers of a list, prepared off the UI thread.
pub trait Thumbnails {
    /// The covers in view, replacing those wanted before; returns those already prepared,
    /// `None` for one that cannot be.
    fn want(&self, covers: Vec<CoverRef>, side: u32) -> Vec<(CoverRef, Option<ThumbPixels>)>;
}

/// Rows past this are not shown: the viewport height stays within what Slint lays out.
pub const MAX_ROWS: u32 = 50_000;

/// Where a level was left: a position, its rows are the level's own.
#[derive(Clone, Copy)]
struct Place {
    /// Height of the rows above the view.
    above: f32,
    /// First row in view and how many.
    visible: (u32, u32),
}

impl Place {
    const TOP: Self = Self {
        above: 0.0,
        visible: (0, FIRST_WINDOW),
    };
}

pub struct BrowseScreen {
    browse: Browse,
    lang: Lang,
    sink: Rc<dyn CommandSink>,
    covers: Covers,
    home: Rc<VecModel<BrowseHome>>,
    rows: Rc<VecModel<BrowseRow>>,
    /// First row in view and how many.
    visible: (u32, u32),
    level: i32,
    /// Height above the view when the level came on screen.
    start: f32,
    /// One per level under the one shown, the home first.
    places: Vec<Place>,
    /// The level `rows` was filled for.
    rows_level: i32,
    favorites: bool,
    /// The latest play, add or action, when it failed.
    failed: Option<(ActionKind, LmsFailure)>,
    /// Under "Server unreachable": the host and the next attempt.
    server: String,
    /// Whether something changed while a page slid, not shown yet.
    stale: bool,
}

impl BrowseScreen {
    pub fn new(lang: Lang, sink: Rc<dyn CommandSink>, thumbs: Option<Rc<dyn Thumbnails>>) -> Self {
        Self {
            browse: Browse::new(lang),
            lang,
            sink,
            covers: Covers::new(thumbs),
            home: Rc::new(VecModel::default()),
            rows: Rc::new(VecModel::default()),
            visible: (0, FIRST_WINDOW),
            level: 0,
            start: 0.0,
            places: Vec::new(),
            rows_level: 0,
            favorites: false,
            failed: None,
            server: String::new(),
            stale: false,
        }
    }

    /// The model, for what the screen does not show.
    pub fn browse(&self) -> &Browse {
        &self.browse
    }

    /// A browse answer; one for a level left or a page closed changes nothing.
    /// Returns whether Now Playing is to be shown: the action asked for it.
    #[must_use]
    pub fn answer(&mut self, ui: &AppWindow, answer: LmsAnswer) -> bool {
        if !self.browse.answer(answer) {
            return false;
        }
        match self.browse.take_outcome() {
            Some(Outcome::Done { next_window }) => {
                self.failed = None;
                if next_window.as_deref() == Some("nowPlaying") {
                    // A page on its way out does not lead anywhere any more.
                    return ui.get_page() == Page::Browse;
                }
            }
            Some(Outcome::Failed { action, failure }) => self.failed = Some((action, failure)),
            None => {}
        }
        self.pump(ui);
        self.show(ui);
        false
    }

    /// Network, connection and language changes; answers go to `answer`.
    pub fn apply(&mut self, ui: &AppWindow, update: &UiUpdate) {
        if let UiUpdate::Settings(settings) = update {
            let lang = Lang::from(settings.language);
            if lang != self.lang {
                self.lang = lang;
                self.browse.set_lang(lang);
                self.show(ui);
            }
            return;
        }
        if *update == UiUpdate::ServerChanged {
            if self.covers.shown() {
                self.covers.clear();
                self.open_root(ui);
                self.show(ui);
            }
            return;
        }
        if self.browse.apply(update) {
            self.pump(ui);
            self.show(ui);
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
            && (self.browse.failure() == unreachable
                || self.failed.as_ref().map(|(_, f)| f) == unreachable)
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

    /// The page now on screen: entering Browse asks the home, leaving it drops the rows.
    pub fn page_shown(&mut self, ui: &AppWindow, page: Page) {
        let shown = page == Page::Browse;
        if shown == self.covers.shown() {
            // A slide away turned round: what came meanwhile was held back.
            if shown {
                self.pump(ui);
            }
            if shown || self.stale {
                self.show(ui);
            }
            return;
        }
        if shown {
            self.covers.enter();
            self.open_root(ui);
        } else {
            self.failed = None;
            self.places.clear();
            self.browse.leave();
            self.covers.leave();
            self.rows.set_vec(Vec::new());
        }
        self.show(ui);
    }

    fn open_root(&mut self, ui: &AppWindow) {
        self.failed = None;
        self.places.clear();
        self.browse.enter();
        self.new_level(Place::TOP);
        self.pump(ui);
    }

    fn open_home(&mut self, ui: &AppWindow, index: i32) {
        let home = self.browse.home();
        let Some(row) = usize::try_from(index).ok().and_then(|i| home.get(i)) else {
            return;
        };
        let entry = row.entry;
        let depth = self.browse.depth();
        let command = self.browse.open_home(entry);
        if self.browse.depth() != depth {
            self.favorites = entry == HomeEntry::Favorites;
        }
        self.run(ui, depth, command);
    }

    /// A row that leads somewhere opens; a leaf that can play plays; any other row runs its
    /// `do`, if it has one.
    fn open(&mut self, ui: &AppWindow, index: i32) {
        let Ok(index) = u32::try_from(index) else {
            return;
        };
        let Some((opens, play)) = self.browse.row(index).map(|r| (r.opens, r.play)) else {
            return;
        };
        let depth = self.browse.depth();
        let command = if play && !opens {
            self.browse.play(index)
        } else {
            self.browse.open(index)
        };
        self.run(ui, depth, command);
    }

    /// A level read from the root menu opens without a request.
    fn run(&mut self, ui: &AppWindow, depth: usize, command: Option<UiCommand>) {
        if command.is_none() && self.browse.depth() == depth {
            return;
        }
        self.failed = None;
        if let Some(command) = command {
            self.send(command);
        }
        if self.browse.depth() != depth {
            self.places.push(Place {
                above: ui.get_browse_above(),
                visible: self.visible,
            });
            self.new_level(Place::TOP);
        }
        self.pump(ui);
        self.show(ui);
    }

    fn back(&mut self, ui: &AppWindow) {
        if self.browse.back() {
            self.failed = None;
            let place = self.places.pop().unwrap_or(Place::TOP);
            self.new_level(place);
            self.pump(ui);
            self.show(ui);
        }
    }

    fn toggle(&mut self, ui: &AppWindow) {
        self.browse.toggle_style();
        self.show(ui);
    }

    fn retry(&mut self, ui: &AppWindow) {
        self.failed = None;
        self.browse.retry();
        self.pump(ui);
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
        let state = |b: &Browse| (b.status(), b.failure().map(std::mem::discriminant));
        let before = state(&self.browse);
        self.browse.set_window(first, count);
        self.pump(ui);
        if state(&self.browse) == before {
            self.show_rows(ui);
        } else {
            self.show(ui);
        }
    }

    fn new_level(&mut self, place: Place) {
        self.level = self.level.wrapping_add(1);
        self.start = place.above;
        self.visible = place.visible;
        self.covers.clear();
    }

    fn send(&mut self, command: UiCommand) {
        if self.sink.send(command).is_err() {
            self.browse.refused();
        }
    }

    /// A refused request is marked failed and not asked again until a retry or a scroll, so
    /// this ends. Nothing is asked while a page slides: its end comes here again.
    fn pump(&mut self, ui: &AppWindow) {
        if ui.get_sliding() {
            return;
        }
        while let Some(command) = self.browse.next_command() {
            if self.sink.send(command).is_ok() {
                return;
            }
            self.browse.refused();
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

    /// Nothing changes on a page that slides; the end of the slide shows it all.
    fn show(&mut self, ui: &AppWindow) {
        self.stale = ui.get_sliding();
        if self.stale {
            return;
        }
        let b = &self.browse;
        // Entering asks the home again: the page slides in on its skeleton, not on what an
        // earlier visit left unread.
        let status = match b.status() {
            Status::Empty | Status::Error(_) if !self.covers.shown() => Status::Loading,
            status => status,
        };
        let (state, state_title, state_sub, state_action) = match &status {
            Status::Ready => (
                BrowseState::Ready,
                String::new(),
                String::new(),
                String::new(),
            ),
            Status::Loading => (
                BrowseState::Loading,
                String::new(),
                self.label(Label::Loading),
                String::new(),
            ),
            Status::Empty if self.favorites && b.depth() == 1 => (
                BrowseState::Empty,
                self.label(Label::NoFavorites),
                self.label(Label::AddFavorites),
                String::new(),
            ),
            Status::Empty => (
                BrowseState::Empty,
                self.label(Label::NothingHere),
                String::new(),
                String::new(),
            ),
            Status::Error(f) => {
                let (title, sub) = self.failure_text(f, Label::CouldntLoad);
                (BrowseState::Error, title, sub, self.label(Label::Retry))
            }
        };
        let kept = b.failure().filter(|_| status == Status::Ready);
        let (banner_title, banner_sub) = if b.network_banner() {
            // Nothing else is kept: the title alone then stays true.
            let kept = match status {
                Status::Ready => self.label(Label::WifiLostList),
                _ => String::new(),
            };
            (self.label(Label::NoNetwork), kept)
        } else if let Some(f) = kept {
            self.failure_text(f, Label::CouldntLoad)
        } else if let Some((action, f)) = &self.failed {
            let label = if *action == ActionKind::Play {
                Label::CouldntPlay
            } else {
                Label::CouldntAct
            };
            self.failure_text(f, label)
        } else {
            (String::new(), String::new())
        };
        let data = BrowseData {
            title: b.title().into(),
            home: b.depth() == 0,
            can_toggle: b.can_toggle(),
            grid: b.style() == Style::Grid,
            state,
            favorites: self.favorites && b.depth() == 1,
            state_title: state_title.into(),
            state_sub: state_sub.into(),
            state_action: state_action.into(),
            banner: !banner_title.is_empty(),
            banner_title: banner_title.into(),
            banner_sub: banner_sub.into(),
            total: b.total().min(MAX_ROWS) as i32,
            level: self.level,
            start: self.start,
        };
        let home: Vec<BrowseHome> = b
            .home()
            .into_iter()
            .map(|row| BrowseHome {
                title: row.title.into(),
                subtitle: row.subtitle.into(),
                icon: icon(row.entry),
                enabled: row.enabled,
            })
            .collect();
        if !self.home.iter().eq(home.iter().cloned()) {
            self.home.set_vec(home);
        }
        ui.set_browse_data(data);
        self.show_rows(ui);
    }

    /// The window holds a screen of rows on each side of those in view, so a fling draws
    /// rows already set; covers are asked for the rows in view only. Its length depends on
    /// the count in view and the total only: a new length rebuilds every row, and a finger
    /// held on one loses its press. A new level rebuilds them too, so a press held across it
    /// does not open the row the new level puts under the finger.
    fn show_rows(&mut self, ui: &AppWindow) {
        if ui.get_sliding() {
            return;
        }
        let b = &self.browse;
        let total = b.total().min(MAX_ROWS);
        let (vis_first, vis_count) = self.visible;
        let (first, len) = rows_around(self.visible, total);
        let end = first + len;
        let grid = b.style() == Style::Grid;
        let theme = ui.global::<Theme>();
        let px = |l: f32| l.round().max(1.0) as u32;
        let side = px(if grid {
            theme.get_br_cell()
        } else {
            theme.get_br_cover()
        });
        let in_view = vis_first..vis_first.saturating_add(vis_count).min(total);
        let covers: Vec<CoverRef> = in_view
            .filter_map(|i| b.row(i).and_then(|r| r.cover.cloned()))
            .collect();
        self.covers.want(covers, side);
        let window: Vec<CoverRef> = (first..end)
            .filter_map(|i| self.browse.row(i).and_then(|r| r.cover.cloned()))
            .collect();
        self.covers.keep(&window);
        let rows: Vec<BrowseRow> = (first..end).map(|i| self.row(i)).collect();
        if self.rows.row_count() == rows.len() && self.rows_level == self.level {
            for (i, row) in rows.into_iter().enumerate() {
                // `Image` equality compares the buffer pointers, not the pixels.
                if self.rows.row_data(i).as_ref() != Some(&row) {
                    self.rows.set_row_data(i, row);
                }
            }
        } else {
            self.rows.set_vec(rows);
            self.rows_level = self.level;
        }
        if ui.get_browse_first() != first as i32 {
            ui.set_browse_first(first as i32);
        }
    }

    fn row(&self, index: u32) -> BrowseRow {
        let Some(row) = self.browse.row(index) else {
            return BrowseRow::default();
        };
        let image = row.cover.and_then(|c| self.covers.get(c));
        BrowseRow {
            title: row.title.into(),
            subtitle: row.subtitle.into(),
            cover: image.cloned().unwrap_or_default(),
            has_cover: image.is_some(),
            loaded: true,
            available: row.available,
            opens: row.opens,
        }
    }
}

fn icon(entry: HomeEntry) -> BrowseIcon {
    match entry {
        HomeEntry::Library => BrowseIcon::Library,
        HomeEntry::Radios => BrowseIcon::Radios,
        HomeEntry::Favorites => BrowseIcon::Favorites,
        HomeEntry::Services => BrowseIcon::Services,
        HomeEntry::Search => BrowseIcon::Search,
    }
}

/// Hands the Browse callbacks of the window to `screen`; the caller keeps the handle to feed
/// it answers, network changes and covers.
pub fn wire_browse(ui: &AppWindow, mut screen: BrowseScreen) -> Rc<RefCell<BrowseScreen>> {
    ui.set_browse_home(ModelRc::from(screen.home.clone()));
    ui.set_browse_rows(ModelRc::from(screen.rows.clone()));
    // The first opening slides in before the screen is told of it.
    screen.show(ui);
    let screen = Rc::new(RefCell::new(screen));
    let handle = screen.clone();
    let weak = ui.as_weak();
    let with = move |f: &dyn Fn(&mut BrowseScreen, &AppWindow)| {
        if let Some(ui) = weak.upgrade() {
            // A callback raised while the screen is borrowed finds it busy: the screen
            // already handles what it would do.
            match screen.try_borrow_mut() {
                Ok(mut s) => f(&mut s, &ui),
                Err(_) => tracing::debug!("browse callback while the screen is busy"),
            }
        }
    };
    let w = with.clone();
    ui.on_browse_open_home(move |i| w(&|s, ui| s.open_home(ui, i)));
    let w = with.clone();
    ui.on_browse_open(move |i| w(&|s, ui| s.open(ui, i)));
    let w = with.clone();
    ui.on_browse_back(move || w(&|s, ui| s.back(ui)));
    let w = with.clone();
    ui.on_browse_toggle(move || w(&|s, ui| s.toggle(ui)));
    let w = with.clone();
    ui.on_browse_retry(move || w(&|s, ui| s.retry(ui)));
    ui.on_browse_scrolled(move |first, count| with(&|s, ui| s.scrolled(ui, first, count)));
    handle
}

#[cfg(test)]
pub(crate) mod tests;
