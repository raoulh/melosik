//! The Browse screen: `Browse` driven by the window's callbacks, its rows shown a window at a
//! time. "Pick a source" is the same screen over the alarm editor.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{
    ActionKind, BUILT_IN_SOUND, CommandSink, CoverRef, ItemMenu, LmsAnswer, LmsFailure,
    MenuCommand, MenuOf, Opened, OpenedKind, RecentSearch, SearchCategory, UiCommand, UiUpdate,
    Words, search_day,
};
use slint::{ComponentHandle, Model as _, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};

use crate::browse::{
    Browse, Edit, HomeEntry, Outcome, Said, Status, Style, Top, Whole, category_label,
};
use crate::covers::{Arrived, Covers};
use crate::sheet_screen::{Head, moving};
use crate::text::{Label, Lang};
use crate::view::Model;
use crate::window::{FIRST_WINDOW, rows_around};
use crate::{
    AppWindow, BrowseData, BrowseHome, BrowseIcon, BrowseRow, BrowseState, ListHead, ListPlace,
    Page, SearchIconKind, SearchRow, Theme,
};

pub type ThumbPixels = SharedPixelBuffer<Rgb8Pixel>;

/// Covers of a list, prepared off the UI thread.
pub trait Thumbnails {
    /// The covers in view, each with its side and the first ones needed first, replacing
    /// those wanted before; returns those already prepared, `None` for one that cannot be.
    fn want(&self, covers: Vec<(CoverRef, u32)>) -> Vec<Arrived>;
}

/// Rows past this are not shown: the viewport height stays within what Slint lays out.
pub const MAX_ROWS: u32 = 50_000;

/// Sources whose home entry is kept, so that a day of browsing does not grow the memory.
const KNOWN_SOURCES: usize = 32;

/// The past searches that fit between the field and the keys of a wide screen.
pub(crate) const KEYBOARD_RECENTS: usize = 2;

/// A list that waits longer says the server is slow.
pub(crate) const SLOW_AFTER: std::time::Duration = std::time::Duration::from_secs(3);

/// Where a level was left: a position, its rows are the level's own.
#[derive(Clone)]
struct Place {
    at: ListPlace,
    /// First row in view and how many.
    visible: (u32, u32),
}

impl Place {
    fn top() -> Self {
        Self {
            at: ListPlace::default(),
            visible: (0, FIRST_WINDOW),
        }
    }
}

/// Where the screen is drawn: each place has its own properties in the window, so choosing a
/// source leaves Browse as it was.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Host {
    Page,
    Picker,
}

impl Host {
    /// The picker covers the editor at once, whatever moves under it.
    fn moving(self, ui: &AppWindow) -> bool {
        self == Self::Page && moving(ui)
    }

    fn place(self, ui: &AppWindow) -> ListPlace {
        match self {
            Self::Page => ui.get_browse_place(),
            Self::Picker => ui.get_pick_place(),
        }
    }

    fn set_data(self, ui: &AppWindow, data: BrowseData) {
        match self {
            Self::Page => ui.set_browse_data(data),
            Self::Picker => ui.set_pick_data(data),
        }
    }

    fn set_first(self, ui: &AppWindow, first: i32) {
        match self {
            Self::Page if ui.get_browse_first() != first => ui.set_browse_first(first),
            Self::Picker if ui.get_pick_first() != first => ui.set_pick_first(first),
            _ => {}
        }
    }
}

/// The page an answer leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Stay,
    NowPlaying,
    /// The list another page opened is done with.
    Back,
    /// The list shown in Browse changed.
    Reread,
}

pub struct BrowseScreen {
    host: Host,
    browse: Browse,
    /// The URL and the name of what the alarm being edited plays, its row checked in the
    /// picker; None for the current playlist.
    current: Option<(String, String)>,
    /// The home entry a source was found under, the latest last: LMS keeps only its URL.
    known: Vec<(String, HomeEntry)>,
    lang: Lang,
    sink: Rc<dyn CommandSink>,
    /// Told of each command sent that changes the queue of the player.
    edited: Option<Box<dyn Fn(Edit)>>,
    covers: Covers,
    home: Rc<VecModel<BrowseHome>>,
    rows: Rc<VecModel<BrowseRow>>,
    /// First row in view and how many.
    visible: (u32, u32),
    /// The sides the covers of the rows and the one of the header were last wanted at.
    sides: (u32, u32),
    level: i32,
    /// Where the level came on screen.
    start: ListPlace,
    /// One per level under the one shown, the home first.
    places: Vec<Place>,
    /// The level `rows` was filled for.
    rows_level: i32,
    /// The row of the list `rows` starts at.
    rows_first: u32,
    rows_total: u32,
    /// The home entry the levels were opened from.
    opened: Option<HomeEntry>,
    /// The latest play, add or action, when it failed.
    failed: Option<(ActionKind, LmsFailure)>,
    /// How the latest command for a whole list ended, not told yet.
    said: Option<Said>,
    /// Under "Server unreachable": the host and the next attempt.
    server: String,
    /// Whether something changed while a page slid, not shown yet.
    stale: bool,
    /// A list is open for a page that slides in on it: entering must not start at the home.
    opening: bool,
    /// The list waited for, None for the home; `slow` once it was for longer than `SLOW_AFTER`.
    waiting: Option<Option<u64>>,
    slow: bool,
    overdue: slint::Timer,
    /// The searches done before, the latest first, and the day they are told from.
    searches: Vec<RecentSearch>,
    today: i64,
    /// What stands under the field: these searches, or the categories with a result.
    found: Rc<VecModel<SearchRow>>,
    /// The latest searches, above the keys.
    recents: Rc<VecModel<SearchRow>>,
}

/// `today` and the day of a search are day numbers.
pub(crate) fn recent_row(lang: Lang, search: &RecentSearch, today: i64) -> SearchRow {
    SearchRow {
        title: (&*search.words).into(),
        detail: lang.search_day(search_day(search.day, today)).into(),
        icon: SearchIconKind::Clock,
        opens: false,
    }
}

impl BrowseScreen {
    pub fn new(lang: Lang, sink: Rc<dyn CommandSink>, thumbs: Option<Rc<dyn Thumbnails>>) -> Self {
        Self {
            host: Host::Page,
            browse: Browse::new(lang),
            current: None,
            known: Vec::new(),
            lang,
            sink,
            edited: None,
            covers: Covers::new(thumbs),
            home: Rc::new(VecModel::default()),
            rows: Rc::new(VecModel::default()),
            visible: (0, FIRST_WINDOW),
            sides: (0, 0),
            level: 0,
            start: ListPlace::default(),
            places: Vec::new(),
            rows_level: 0,
            rows_first: 0,
            rows_total: 0,
            opened: None,
            failed: None,
            said: None,
            server: String::new(),
            stale: false,
            opening: false,
            waiting: None,
            slow: false,
            overdue: slint::Timer::default(),
            searches: Vec::new(),
            today: 0,
            found: Rc::new(VecModel::default()),
            recents: Rc::new(VecModel::default()),
        }
    }

    /// "Pick a source", over the alarm editor; see `wire_picker`.
    pub fn picker(
        lang: Lang,
        sink: Rc<dyn CommandSink>,
        thumbs: Option<Rc<dyn Thumbnails>>,
    ) -> Self {
        Self {
            host: Host::Picker,
            browse: Browse::picker(lang),
            ..Self::new(lang, sink, thumbs)
        }
    }

    pub(crate) fn on_edited(&mut self, tell: impl Fn(Edit) + 'static) {
        self.edited = Some(Box::new(tell));
    }

    /// The model, for what the screen does not show.
    pub fn browse(&self) -> &Browse {
        &self.browse
    }

    /// A browse answer; one for a level left or a page closed changes nothing.
    /// Returns where the action it answers leads.
    #[must_use]
    pub fn answer(&mut self, ui: &AppWindow, answer: LmsAnswer) -> Then {
        if !self.browse.answer(answer) {
            return Then::Stay;
        }
        match self.browse.take_outcome() {
            Some(Outcome::Done { next_window }) => {
                self.failed = None;
                if next_window.as_deref() == Some("nowPlaying") {
                    self.show(ui);
                    // A page on its way out does not lead anywhere any more.
                    return if ui.get_page() == Page::Browse {
                        Then::NowPlaying
                    } else {
                        Then::Stay
                    };
                }
                // Back would act on the menu, or on the page that comes.
                let may_leave = ui.get_page() == Page::Browse && !ui.get_menu_open();
                let closed = self.browse.close_after(next_window.as_deref(), may_leave);
                if closed > 0 {
                    if self.browse.leaves() && self.browse.depth() == 0 {
                        return Then::Back;
                    }
                    let kept = self.places.len().saturating_sub(closed - 1);
                    self.places.truncate(kept);
                    let place = self.places.pop().unwrap_or_else(Place::top);
                    self.new_level(place);
                }
            }
            Some(Outcome::Failed { action, failure }) => self.failed = Some((action, failure)),
            Some(Outcome::Said(said)) => self.said = Some(said),
            None => {}
        }
        self.pump(ui);
        self.show(ui);
        Then::Stay
    }

    /// How long a list plays; an answer for a list left changes nothing.
    pub(crate) fn durations(&mut self, ui: &AppWindow, answer: LmsAnswer) {
        if self.browse.durations(answer) {
            self.pump(ui);
            self.show(ui);
        }
    }

    /// What the banner has to say of the latest command for a whole list, once.
    pub(crate) fn take_said(&mut self) -> Option<Said> {
        self.said.take()
    }

    /// A key of the header of the list shown.
    pub(crate) fn whole(&mut self, ui: &AppWindow, what: Whole) {
        let Some(command) = self.browse.whole(what) else {
            return;
        };
        self.failed = None;
        self.send(command);
        if let Some(Outcome::Said(said)) = self.browse.take_outcome() {
            self.said = Some(said);
        }
        self.pump(ui);
        self.show(ui);
    }

    /// An action run from an item's menu changed the list under it.
    pub fn reread(&mut self, ui: &AppWindow) {
        self.browse.reread();
        self.pump(ui);
        self.show(ui);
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
        if let UiUpdate::Searches(searches) = update {
            self.searches.clone_from(searches);
            self.show_searches(ui);
            return;
        }
        if *update == UiUpdate::ServerChanged {
            self.browse.forget_server();
            self.known.clear();
            if self.browse.picks() {
                // The editor under it closes too.
                ui.set_picking(false);
                self.set_shown(ui, false);
            } else if self.covers.shown() {
                self.covers.clear();
                self.open_root(ui);
                self.show(ui);
            } else if std::mem::take(&mut self.opening) {
                // The page still slides in: it will ask the home of the new server.
                self.browse.leave();
                self.drop_left();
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

    /// Called each tick: the day of a past search is told from this one.
    pub fn set_today(&mut self, ui: &AppWindow, today: i64) {
        if today != self.today {
            self.today = today;
            self.show_searches(ui);
        }
    }

    fn show_searches(&mut self, ui: &AppWindow) {
        if self.covers.shown() && self.browse.searches() {
            self.show(ui);
        }
    }

    /// Covers prepared since the last call; one no longer in the window is dropped.
    pub fn thumbs(&mut self, ui: &AppWindow, arrived: Vec<Arrived>) {
        if self.covers.arrived(arrived) {
            self.show_rows(ui);
        }
    }

    /// The page now on screen: entering Browse asks the home, leaving it drops the rows. The
    /// keyboard of a search keeps them.
    pub fn page_shown(&mut self, ui: &AppWindow, page: Page) {
        self.browse.set_typing(page == Page::Search);
        self.set_shown(ui, matches!(page, Page::Browse | Page::Search));
    }

    fn set_shown(&mut self, ui: &AppWindow, shown: bool) {
        if shown == self.covers.shown() {
            // A slide away turned round: what came meanwhile was held back.
            if shown {
                self.pump(ui);
            }
            if !shown && std::mem::take(&mut self.opening) {
                self.browse.leave();
                self.drop_left();
            }
            if shown || self.stale {
                self.show(ui);
            }
            return;
        }
        if shown {
            self.covers.enter();
            if std::mem::take(&mut self.opening) {
                self.pump(ui);
            } else {
                self.open_root(ui);
            }
        } else {
            self.failed = None;
            self.places.clear();
            self.browse.leave();
            self.drop_left();
            self.covers.leave();
            self.rows.set_vec(Vec::new());
        }
        self.show(ui);
    }

    /// The sheet over the page is at rest: what came while it moved is asked and shown.
    pub(crate) fn settle(&mut self, ui: &AppWindow) {
        self.pump(ui);
        if self.stale {
            self.show(ui);
        }
    }

    fn open_root(&mut self, ui: &AppWindow) {
        self.failed = None;
        self.places.clear();
        self.browse.enter();
        self.new_level(Place::top());
        self.pump(ui);
    }

    pub(crate) fn open_home(&mut self, ui: &AppWindow, index: i32) {
        let home = self.browse.home();
        let Some(row) = usize::try_from(index).ok().and_then(|i| home.get(i)) else {
            return;
        };
        let entry = row.entry;
        self.enter_home(ui, entry);
    }

    fn enter_home(&mut self, ui: &AppWindow, entry: HomeEntry) {
        let depth = self.browse.depth();
        let command = self.browse.open_home(entry);
        if self.browse.depth() != depth {
            self.opened = Some(entry);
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

    /// The list an entry of an item's menu opens: over the level shown, or as the first one
    /// when Browse is not on screen. The caller then slides the page in, this screen free
    /// again.
    pub fn open_list(&mut self, ui: &AppWindow, title: String, command: &MenuCommand) {
        if self.covers.shown() {
            let depth = self.browse.depth();
            let command = self.browse.open_list(title, command);
            self.run(ui, depth, Some(command));
            return;
        }
        self.opening = true;
        self.failed = None;
        self.opened = None;
        self.places.clear();
        self.browse.enter_list(title, command.clone());
        self.new_level(Place::top());
        self.show(ui);
    }

    /// What the menu of the row at `index` shows of it, and where to ask it.
    pub fn menu_of(&self, index: i32) -> Option<(Head, MenuOf)> {
        let index = u32::try_from(index).ok()?;
        let of = self.browse.menu(index)?;
        let row = self.browse.row(index)?;
        let head = Head {
            title: row.title.to_owned(),
            subtitle: row.subtitle.to_owned(),
            cover: row.cover.and_then(|c| self.covers.get(c)).cloned(),
        };
        Some((head, of))
    }

    /// The part of that menu the row gives.
    pub fn known_menu(&self, index: i32) -> Option<ItemMenu> {
        self.browse.known_menu(u32::try_from(index).ok()?)
    }

    /// Gives the window the lists of the picker.
    pub(crate) fn attach(&mut self, ui: &AppWindow) {
        ui.set_pick_home(ModelRc::from(self.home.clone()));
        ui.set_pick_rows(ModelRc::from(self.rows.clone()));
        self.show(ui);
    }

    /// Opens the picker for an alarm that plays `current`: its URL and its name, None for the
    /// current playlist.
    pub(crate) fn pick_for(&mut self, ui: &AppWindow, current: Option<(String, String)>) {
        self.current = current;
        self.set_shown(ui, true);
    }

    /// The source of the alarm edited changed while the picker was open.
    pub(crate) fn alarm_plays(&mut self, ui: &AppWindow, current: Option<(String, String)>) {
        if self.current != current {
            self.current = current;
            self.show(ui);
        }
    }

    /// What the entry of the picker's home stands for; None opens it.
    fn home_choice(&self, index: i32) -> Option<Choice> {
        let home = self.browse.home();
        let row = usize::try_from(index).ok().and_then(|i| home.get(i))?;
        match row.entry {
            HomeEntry::BuiltIn => Some((Some(BUILT_IN_SOUND.to_owned()), None)),
            HomeEntry::CurrentPlaylist if row.enabled => Some((None, None)),
            _ => None,
        }
    }

    fn choice(&mut self, index: i32) -> Option<Choice> {
        let (url, name) = self.browse.pick(u32::try_from(index).ok()?)?;
        self.remember(&url);
        Some((Some(url), Some(name)))
    }

    fn remember(&mut self, url: &str) {
        let Some(entry) = self.opened else {
            return;
        };
        self.known.retain(|(known, _)| known != url);
        if self.known.len() >= KNOWN_SOURCES {
            self.known.remove(0);
        }
        self.known.push((url.to_owned(), entry));
    }

    /// The row of the home the alarm's source is under; None while that is not known.
    fn mark(&self) -> Option<HomeEntry> {
        match &self.current {
            None => Some(HomeEntry::CurrentPlaylist),
            Some((url, _)) if url == BUILT_IN_SOUND => Some(HomeEntry::BuiltIn),
            Some((url, _)) => self
                .known
                .iter()
                .find(|(known, _)| known == url)
                .map(|(_, entry)| *entry),
        }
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
                at: self.host.place(ui),
                visible: self.visible,
            });
            self.new_level(Place::top());
        }
        self.pump(ui);
        self.show(ui);
    }

    /// False when these words are not searched: too few, or no search is open any more.
    fn search(&mut self, ui: &AppWindow, words: &Words) -> bool {
        // The keyboard still covers the page, which slides back on its wait.
        self.browse.set_typing(false);
        let under = self.browse.depth() - self.places.len();
        if !self.browse.search(words) {
            return false;
        }
        self.failed = None;
        // Only a note for the last searches: `send` would tell its loss as a failure of
        // whatever is awaited.
        if self.sink.send(UiCommand::Searched(words.clone())).is_err() {
            tracing::debug!("no room to note a search");
        }
        let places = self.browse.depth() - under;
        self.places.truncate(places);
        if self.places.len() < places {
            self.places.push(Place::top());
        }
        self.new_level(Place::top());
        self.pump(ui);
        self.show(ui);
        true
    }

    /// A row under the field: a past search is done again, a category opens its list. Returns
    /// the words this search takes no more, to be typed again.
    fn open_search(&mut self, ui: &AppWindow, index: i32) -> Option<Words> {
        let index = usize::try_from(index).ok()?;
        if self.browse.searches() {
            let words = self.searches.get(index)?.words.clone();
            return (!self.search(ui, &words)).then_some(words);
        }
        let depth = self.browse.depth();
        let command = self.browse.open_found(index);
        self.run(ui, depth, command);
        None
    }

    /// What the keyboard of the field opens with: its text, the words it shows when empty
    /// and how many letters it takes at least.
    fn typed(&mut self, ui: &AppWindow) -> Option<(Words, String, u32)> {
        let field = self.browse.search_field()?;
        let hint = self.hint(field.name);
        let typed = (field.words.clone(), hint, field.min_len);
        // The page is drawn anew when the keyboard leaves.
        self.start = self.host.place(ui);
        let recents = self.searches.iter().take(KEYBOARD_RECENTS);
        self.recents
            .set_vec(recents.map(|s| self.search_row(s)).collect::<Vec<_>>());
        Some(typed)
    }

    fn hint(&self, name: Option<&str>) -> String {
        name.map_or_else(|| self.label(Label::SearchField), str::to_owned)
    }

    pub(crate) fn back(&mut self, ui: &AppWindow) {
        if self.browse.back() {
            self.failed = None;
            let place = self.places.pop().unwrap_or_else(Place::top);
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

    pub(crate) fn scrolled(&mut self, ui: &AppWindow, first: i32, count: i32) {
        let first = u32::try_from(first).unwrap_or(0);
        let count = u32::try_from(count).unwrap_or(0);
        // A window of another size may show the same rows, with covers of another side.
        if (first, count) == self.visible && self.sides == self.sides_in(ui) {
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
        self.start = place.at;
        self.visible = place.visible;
        self.covers.clear();
        self.waiting = None;
        self.slow = false;
        self.overdue.stop();
    }

    fn drop_left(&mut self) {
        if let Some(command) = self.browse.take_left()
            && self.sink.send(command).is_err()
        {
            tracing::debug!("a page left is read all the same");
        }
    }

    /// Asking the page again by itself does not start the wait over.
    fn watch(&mut self, ui: &AppWindow) {
        let waits = self.covers.shown() && self.browse.waits();
        let waiting = waits.then(|| self.browse.shown_level());
        if waiting == self.waiting {
            return;
        }
        self.waiting = waiting;
        self.slow = false;
        if !waits {
            self.overdue.stop();
            return;
        }
        let weak = ui.as_weak();
        let picks = self.browse.picks();
        self.overdue
            .start(slint::TimerMode::SingleShot, SLOW_AFTER, move || {
                if let Some(ui) = weak.upgrade() {
                    if picks {
                        ui.invoke_pick_slow();
                    } else {
                        ui.invoke_browse_slow();
                    }
                }
            });
    }

    pub(crate) fn slow(&mut self, ui: &AppWindow) {
        self.slow = self.waiting.is_some();
        self.show(ui);
    }

    fn send(&mut self, command: UiCommand) {
        if self.sink.send(command).is_err() {
            self.browse.refused();
        } else if let (Some(tell), Some(edit)) = (&self.edited, self.browse.edits()) {
            tell(edit);
        }
    }

    /// A refused request is marked failed and not asked again until a retry or a scroll, so
    /// this ends. Nothing is asked while a page or a sheet moves: its end comes here again.
    fn pump(&mut self, ui: &AppWindow) {
        self.drop_left();
        if self.host.moving(ui) {
            return;
        }
        while let Some(command) = self.browse.next_command() {
            if self.sink.send(command).is_ok() {
                break;
            }
            self.browse.refused();
        }
        // After the pages: the queue of commands may have room for one more only.
        if let Some(command) = self.browse.next_durations()
            && self.sink.send(command).is_err()
        {
            self.browse.durations_refused();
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
        self.watch(ui);
        self.stale = self.host.moving(ui);
        if self.stale {
            return;
        }
        self.fill_found();
        let b = &self.browse;
        let field = b.search_field();
        let favorites = self.opened == Some(HomeEntry::Favorites) && b.depth() == 1;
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
            Status::Loading if field.is_some() => (
                BrowseState::Loading,
                self.label(Label::Searching),
                if self.slow {
                    self.label(Label::SlowServer)
                } else {
                    String::new()
                },
                String::new(),
            ),
            Status::Loading => (
                BrowseState::Loading,
                String::new(),
                self.label(if self.slow {
                    Label::SlowServer
                } else {
                    Label::Loading
                }),
                String::new(),
            ),
            Status::Empty if favorites => (
                BrowseState::Empty,
                self.label(Label::NoFavorites),
                self.label(Label::AddFavorites),
                String::new(),
            ),
            Status::Empty if field.is_some() => (
                BrowseState::Empty,
                self.label(Label::NoResult),
                self.label(Label::CorrectSearch),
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
        let home = b.depth() == 0;
        let lost = LmsFailure::NotConnected;
        let kept = b
            .failure()
            .filter(|_| status == Status::Ready)
            .or((home && b.picks() && !b.served()).then_some(&lost));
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
        let mark = self.mark().filter(|_| b.picks());
        let current = match &self.current {
            Some((_, name)) if home && b.picks() && mark.is_none() => {
                self.lang.current_source(name)
            }
            _ => String::new(),
        };
        let data = BrowseData {
            title: b.title().into(),
            current: current.into(),
            home,
            leaves: b.leaves(),
            picker: b.picks(),
            field: field.is_some(),
            field_words: field.map(|f| (**f.words).into()).unwrap_or_default(),
            field_hint: field.map(|f| self.hint(f.name).into()).unwrap_or_default(),
            search_rows: b.searches() || !b.found().is_empty(),
            can_toggle: field.is_none() && b.can_toggle(),
            grid: b.style() == Style::Grid,
            state,
            favorites,
            state_title: state_title.into(),
            state_sub: state_sub.into(),
            state_action: state_action.into(),
            slow: self.slow && status == Status::Loading,
            banner: !banner_title.is_empty(),
            banner_title: banner_title.into(),
            banner_sub: banner_sub.into(),
            total: b.total().min(MAX_ROWS) as i32,
            level: self.level,
            start: self.start.clone(),
        };
        let home: Vec<BrowseHome> = b
            .home()
            .into_iter()
            .map(|row| {
                let picks = matches!(row.entry, HomeEntry::BuiltIn | HomeEntry::CurrentPlaylist);
                let picked = mark == Some(row.entry);
                BrowseHome {
                    title: row.title.into(),
                    subtitle: match &self.current {
                        Some((_, name)) if picked && !picks => name.into(),
                        _ => row.subtitle.into(),
                    },
                    icon: icon(row.entry),
                    enabled: row.enabled,
                    picks,
                    picked,
                }
            })
            .collect();
        if !self.home.iter().eq(home.iter().cloned()) {
            self.home.set_vec(home);
        }
        self.host.set_data(ui, data);
        self.show_rows(ui);
    }

    fn fill_found(&self) {
        let row = |title: &str, detail: String, icon, opens| SearchRow {
            title: title.into(),
            detail: detail.into(),
            icon,
            opens,
        };
        let rows: Vec<SearchRow> = if self.browse.searches() {
            self.searches
                .iter()
                .map(|search| self.search_row(search))
                .collect()
        } else {
            self.browse
                .found()
                .into_iter()
                .map(|(category, found)| {
                    // The one artist found is told; a title alone would lack who plays it.
                    let first = found
                        .first
                        .as_deref()
                        .filter(|_| category == SearchCategory::Artists);
                    let icon = match category {
                        SearchCategory::Artists => SearchIconKind::Person,
                        SearchCategory::Albums => SearchIconKind::Disc,
                        SearchCategory::Tracks => SearchIconKind::Note,
                        SearchCategory::Playlists => SearchIconKind::Queue,
                    };
                    let title = self.lang.label(category_label(category));
                    row(title, self.lang.found(found.count, first), icon, true)
                })
                .collect()
        };
        if !self.found.iter().eq(rows.iter().cloned()) {
            self.found.set_vec(rows);
        }
    }

    fn sides_in(&self, ui: &AppWindow) -> (u32, u32) {
        let theme = ui.global::<Theme>();
        let px = |l: f32| l.round().max(1.0) as u32;
        let row = if self.browse.style() == Style::Grid {
            theme.get_br_cell()
        } else {
            theme.get_br_cover()
        };
        let head = if theme.get_strip() {
            theme.get_alb_strip_cover()
        } else if ui.get_wide() {
            theme.get_oh_wide_cover()
        } else {
            theme.get_oh_cover()
        };
        (px(row), px(head))
    }

    fn search_row(&self, search: &RecentSearch) -> SearchRow {
        recent_row(self.lang, search, self.today)
    }

    /// The window holds a screen of rows on each side of those in view, so a fling draws
    /// rows already set; covers are asked for the rows in view only. Its length depends on
    /// the count in view and the total only: a new length rebuilds every row, and a finger
    /// held on one loses its press. A new level or another item in a row rebuilds them too, so
    /// a press held across it does not open what comes under the finger.
    fn show_rows(&mut self, ui: &AppWindow) {
        if self.host.moving(ui) {
            self.stale = true;
            return;
        }
        let b = &self.browse;
        let total = b.total().min(MAX_ROWS);
        let (vis_first, vis_count) = self.visible;
        let (first, len) = rows_around(self.visible, total);
        let end = first + len;
        self.sides = self.sides_in(ui);
        let (side, head_side) = self.sides;
        let in_view = vis_first..vis_first.saturating_add(vis_count).min(total);
        let covers: Vec<CoverRef> = in_view
            .filter_map(|i| b.row(i).and_then(|r| r.cover.cloned()))
            .collect();
        let top = self.top();
        let unread = top.as_ref().is_some_and(|t| t.unread);
        let head = top.and_then(|t| t.opened.cover.clone());
        if unread {
            self.covers.hold();
        } else {
            let head = head.map(|c| (c, head_side));
            self.covers.want_under(head, covers, side);
        }
        let window: Vec<CoverRef> = (first..end)
            .filter_map(|i| self.browse.row(i).and_then(|r| r.cover.cloned()))
            .collect();
        self.covers.keep(&window);
        let rows: Vec<BrowseRow> = (first..end).map(|i| self.row(i)).collect();
        // Seen in a list on the way: its category is known without a search.
        if let Some((url, _)) = &self.current
            && rows.iter().any(|r| r.picked)
            && self.mark().is_none()
        {
            let url = url.clone();
            self.remember(&url);
        }
        let same = self.rows.row_count() == rows.len()
            && self.rows_level == self.level
            // Near the end of a list that got shorter or longer, the window moves with it.
            && (self.rows_first == first || self.rows_total == total)
            && !self.replaces(first, &rows);
        self.rows_first = first;
        self.rows_total = total;
        if same {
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
        self.host.set_first(ui, first as i32);
        self.show_head(ui);
    }

    /// What stands over the rows of an opened list. The picker has none: a source is picked
    /// there, not played.
    fn top(&self) -> Option<Top<'_>> {
        self.browse.top().filter(|_| self.host == Host::Page)
    }

    fn show_head(&self, ui: &AppWindow) {
        if self.host == Host::Picker {
            return;
        }
        let head = self.top().map(|top| {
            let Opened {
                kind,
                name,
                artist,
                cover,
                ..
            } = top.opened;
            let image = self.covers.head();
            ListHead {
                shown: !top.unread,
                unread: top.unread,
                kind: self
                    .label(match kind {
                        OpenedKind::Album => Label::Album,
                        OpenedKind::Playlist => Label::Playlist,
                        OpenedKind::Folder => Label::Folder,
                    })
                    .into(),
                name: name.into(),
                artist: artist.as_deref().unwrap_or_default().into(),
                covered: cover.is_some(),
                has_cover: image.is_some(),
                cover: image.cloned().unwrap_or_default(),
                folder: *kind == OpenedKind::Folder,
                counted: top.counted,
                count: top
                    .tracks
                    .map(|n| self.lang.tracks_playing(n, top.length))
                    .unwrap_or_default()
                    .into(),
                play: self.label(Label::PlayAll).into(),
                available: self.browse.served() && !self.browse.network_banner(),
                can_play: self.browse.takes(Whole::Play),
                can_shuffle: self.browse.takes(Whole::Shuffle),
                can_add: self.browse.takes(Whole::Add),
            }
        });
        ui.set_browse_head(head.unwrap_or_default());
    }

    /// Whether `rows`, from the row `first`, put another item in a row already shown.
    fn replaces(&self, first: u32, rows: &[BrowseRow]) -> bool {
        (first..).zip(rows).any(|(index, new)| {
            let at = index.checked_sub(self.rows_first);
            let old = at.and_then(|i| self.rows.row_data(i as usize));
            old.is_some_and(|old| {
                old.loaded && new.loaded && (old.title != new.title || old.subtitle != new.subtitle)
            })
        })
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
            // Something that neither plays nor opens is no source: shown, but dimmed.
            available: row.available && (!self.browse.picks() || row.opens || row.source.is_some()),
            opens: row.opens,
            acts: row.acts,
            menu: row.menu,
            waiting: self.browse.waiting() == Some(index),
            picks: row.source.is_some(),
            picked: row.source.is_some()
                && row.source == self.current.as_ref().map(|(url, _)| url.as_str()),
        }
    }
}

/// The URL an alarm plays, None for the current playlist, and its name; the sources of the home
/// have theirs from the catalogue.
type Choice = (Option<String>, Option<String>);

fn icon(entry: HomeEntry) -> BrowseIcon {
    match entry {
        HomeEntry::Library => BrowseIcon::Library,
        HomeEntry::Radios => BrowseIcon::Radios,
        HomeEntry::Favorites => BrowseIcon::Favorites,
        HomeEntry::Services => BrowseIcon::Services,
        HomeEntry::Search => BrowseIcon::Search,
        HomeEntry::BuiltIn => BrowseIcon::Alarm,
        HomeEntry::CurrentPlaylist => BrowseIcon::Queue,
        HomeEntry::Playlists => BrowseIcon::Playlists,
        HomeEntry::Albums => BrowseIcon::Albums,
        HomeEntry::Folders => BrowseIcon::Folders,
    }
}

type Act<'a> = &'a dyn Fn(&mut BrowseScreen, &AppWindow);

/// Runs a callback of the window on the screen.
fn calls(ui: &AppWindow, screen: Rc<RefCell<BrowseScreen>>) -> impl Fn(Act<'_>) + Clone + 'static {
    let weak = ui.as_weak();
    move |f| {
        if let Some(ui) = weak.upgrade() {
            // A callback raised while the screen is borrowed finds it busy: the screen
            // already handles what it would do.
            match screen.try_borrow_mut() {
                Ok(mut s) => f(&mut s, &ui),
                Err(_) => tracing::debug!("browse callback while the screen is busy"),
            }
        }
    }
}

/// Hands the Browse callbacks of the window to `screen`; the caller keeps the handle to feed
/// it answers, network changes and covers.
pub fn wire_browse(ui: &AppWindow, mut screen: BrowseScreen) -> Rc<RefCell<BrowseScreen>> {
    ui.set_browse_home(ModelRc::from(screen.home.clone()));
    ui.set_browse_rows(ModelRc::from(screen.rows.clone()));
    ui.set_browse_searches(ModelRc::from(screen.found.clone()));
    ui.set_keyboard_recents(ModelRc::from(screen.recents.clone()));
    // The first opening slides in before the screen is told of it.
    screen.show(ui);
    let screen = Rc::new(RefCell::new(screen));
    let handle = screen.clone();
    wire_search(ui, &screen);
    let with = calls(ui, screen);
    let w = with.clone();
    ui.on_browse_open_home(move |i| w(&|s, ui| s.open_home(ui, i)));
    let w = with.clone();
    ui.on_browse_open(move |i| w(&|s, ui| s.open(ui, i)));
    let w = with.clone();
    ui.on_browse_back(move || w(&|s, ui| s.back(ui)));
    let w = with.clone();
    ui.on_browse_search(move || w(&|s, ui| s.enter_home(ui, HomeEntry::Search)));
    let w = with.clone();
    ui.on_browse_toggle(move || w(&|s, ui| s.toggle(ui)));
    let w = with.clone();
    ui.on_browse_retry(move || w(&|s, ui| s.retry(ui)));
    let w = with.clone();
    ui.on_browse_slow(move || w(&|s, ui| s.slow(ui)));
    ui.on_browse_scrolled(move |first, count| with(&|s, ui| s.scrolled(ui, first, count)));
    handle
}

/// The keyboard is a page of the window: the screen is given back before it opens or leaves,
/// as the page that changes tells it.
fn wire_search(ui: &AppWindow, screen: &Rc<RefCell<BrowseScreen>>) {
    let type_words = |ui: &AppWindow, (words, hint, min_len): (Words, String, u32)| {
        let min_len = i32::try_from(min_len).unwrap_or(i32::MAX);
        ui.invoke_search_open(words.into_inner().into(), hint.into(), min_len);
    };
    let (weak, s) = (ui.as_weak(), screen.clone());
    ui.on_browse_field(move || {
        let Some(ui) = weak.upgrade() else { return };
        let typed = s.borrow_mut().typed(&ui);
        if let Some(typed) = typed {
            type_words(&ui, typed);
        }
    });
    let (weak, s) = (ui.as_weak(), screen.clone());
    ui.on_browse_open_search(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let typed = {
            let mut s = s.borrow_mut();
            let words = s.open_search(&ui, index);
            words.and_then(|words| {
                let (_, hint, min_len) = s.typed(&ui)?;
                Some((words, hint, min_len))
            })
        };
        if let Some(typed) = typed {
            type_words(&ui, typed);
        }
    });
    let (weak, s) = (ui.as_weak(), screen.clone());
    ui.on_search_sent(move |words| {
        let Some(ui) = weak.upgrade() else { return };
        s.borrow_mut().search(&ui, &Words::from(words.as_str()));
        ui.invoke_back();
    });
}

/// "Pick a source": opened from the alarm editor of `model`, which a choice fills in and which
/// comes back then. `clock` is the one of the editor.
pub fn wire_picker(
    ui: &AppWindow,
    mut screen: BrowseScreen,
    model: Rc<RefCell<Model>>,
    clock: impl Fn() -> Duration + 'static,
) -> Rc<RefCell<BrowseScreen>> {
    screen.attach(ui);
    let screen = Rc::new(RefCell::new(screen));
    let handle = screen.clone();
    let with = calls(ui, screen);
    let (w, m) = (with.clone(), model.clone());
    ui.on_open_source(move || {
        let current = {
            let model = m.borrow();
            if !model.editor_can_pick() {
                return;
            }
            model.editor_plays()
        };
        w(&|s, ui| {
            s.pick_for(ui, current.clone());
            ui.set_picking(true);
        });
    });
    // The editor may close under the picker: asleep, or its alarm deleted elsewhere.
    let w = with.clone();
    ui.on_picker_shown(move |shown| w(&|s, ui| s.set_shown(ui, shown)));
    let choose = Rc::new(move |ui: &AppWindow, (url, name): Choice| {
        ui.set_picking(false);
        let mut model = model.borrow_mut();
        if model.editor_source(url, name) {
            crate::show_editor(ui, &model, clock());
        }
    });
    let (w, c) = (with.clone(), choose.clone());
    ui.on_pick_open_home(move |i| {
        w(&|s, ui| match s.home_choice(i) {
            Some(choice) => {
                s.set_shown(ui, false);
                c(ui, choice);
            }
            None => s.open_home(ui, i),
        });
    });
    let w = with.clone();
    ui.on_pick_open(move |i| {
        w(&|s, ui| match s.choice(i) {
            Some(choice) => {
                s.set_shown(ui, false);
                choose(ui, choice);
            }
            None => s.open(ui, i),
        });
    });
    let w = with.clone();
    ui.on_pick_back(move || {
        w(&|s, ui| {
            if s.browse.depth() == 0 {
                s.set_shown(ui, false);
                ui.set_picking(false);
            } else {
                s.back(ui);
            }
        });
    });
    let w = with.clone();
    ui.on_pick_retry(move || w(&|s, ui| s.retry(ui)));
    let w = with.clone();
    ui.on_pick_slow(move || w(&|s, ui| s.slow(ui)));
    ui.on_pick_scrolled(move |first, count| with(&|s, ui| s.scrolled(ui, first, count)));
    handle
}

#[cfg(test)]
pub(crate) mod tests;
