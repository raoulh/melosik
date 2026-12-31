//! The Browse screen's model: the home entries, the levels opened from them and their pages.
//! The rules are in docs/software/ui.md, "Browse".

use std::time::Duration;

use melosik_core::{
    ActionKind, ConnectionState, CoverRef, ItemMenu, Lane, LmsAction, LmsAnswer, LmsFailure,
    LmsReply, LmsRequest, MAX_ALARM_NAME, MAX_ALARM_URL, MENU_PAGE, MenuCommand, MenuItem, MenuOf,
    MenuPage, Opened, OpenedKind, SearchCategory, Ticket, Tickets, UiCommand, UiUpdate, Words,
};

use crate::text::{Label, Lang};
use crate::window::Paged;

mod search;

use search::Search;
pub use search::{SearchField, category_label};

/// The entries of the Browse home and of "Pick a source".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeEntry {
    Library,
    Radios,
    Favorites,
    Services,
    Search,
    /// The sound of the app itself: the server knows nothing of it.
    BuiltIn,
    /// What the player has in its queue: an alarm without a source of its own.
    CurrentPlaylist,
    Playlists,
    Albums,
    Folders,
}

impl HomeEntry {
    pub const ALL: [HomeEntry; 5] = [
        HomeEntry::Library,
        HomeEntry::Radios,
        HomeEntry::Favorites,
        HomeEntry::Services,
        HomeEntry::Search,
    ];

    /// What an alarm can play, in the order shown.
    pub const SOURCES: [HomeEntry; 7] = [
        HomeEntry::BuiltIn,
        HomeEntry::CurrentPlaylist,
        HomeEntry::Favorites,
        HomeEntry::Radios,
        HomeEntry::Playlists,
        HomeEntry::Albums,
        HomeEntry::Folders,
    ];

    /// The id of the entry in the server's home menu.
    pub fn node(self) -> Option<&'static str> {
        Some(match self {
            HomeEntry::Library => "myMusic",
            HomeEntry::Radios => "radios",
            HomeEntry::Favorites => "favorites",
            HomeEntry::Services => "opmlmyapps",
            HomeEntry::Search => "globalSearch",
            HomeEntry::Playlists => "myMusicPlaylists",
            HomeEntry::Albums => "myMusicAlbums",
            HomeEntry::Folders => "myMusicMusicFolder",
            HomeEntry::BuiltIn | HomeEntry::CurrentPlaylist => return None,
        })
    }

    fn title(self) -> Label {
        match self {
            HomeEntry::Library => Label::Library,
            HomeEntry::Radios => Label::Radios,
            HomeEntry::Favorites => Label::Favorites,
            HomeEntry::Services => Label::Services,
            HomeEntry::Search => Label::Search,
            HomeEntry::BuiltIn => Label::BuiltInSound,
            HomeEntry::CurrentPlaylist => Label::CurrentPlaylist,
            HomeEntry::Playlists => Label::Playlists,
            HomeEntry::Albums => Label::Albums,
            HomeEntry::Folders => Label::Folders,
        }
    }

    /// None for Favorites, whose subtitle is its count, and for a row of one line.
    fn hint(self) -> Option<Label> {
        match self {
            HomeEntry::Library => Some(Label::LibraryHint),
            HomeEntry::Radios => Some(Label::RadiosHint),
            HomeEntry::Favorites => None,
            HomeEntry::Services => Some(Label::ServicesHint),
            HomeEntry::Search => Some(Label::SearchHint),
            HomeEntry::BuiltIn => Some(Label::BuiltInHint),
            HomeEntry::CurrentPlaylist => Some(Label::CurrentPlaylistHint),
            HomeEntry::Playlists | HomeEntry::Albums | HomeEntry::Folders => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeRow {
    pub entry: HomeEntry,
    pub title: &'static str,
    pub subtitle: String,
    /// False for a source of the server while the server is out of reach or its menu does not
    /// have it.
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    List,
    Grid,
}

/// What the current level shows in place of its rows; a failure over kept rows is `failure()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready,
    Empty,
    Error(LmsFailure),
}

/// How the latest `play`, `add` or `do` ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `next_window` is the entry's hint, such as "nowPlaying".
    Done { next_window: Option<String> },
    /// `action` is what was asked: the screen names it.
    Failed {
        action: ActionKind,
        failure: LmsFailure,
    },
    /// A command for the whole list shown, which leaves its page as it is.
    Said(Said),
}

/// What the banner says of a command for a whole list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Added,
    Failed(LmsFailure),
}

/// What the header of an opened list does with the whole of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whole {
    Play,
    Shuffle,
    Add,
}

/// A command sent here that changes the queue of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Change(Ticket),
    ShuffledLoad(Ticket),
}

/// One entry of a level; `None` from `Browse::row` is a row not loaded yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub cover: Option<&'a CoverRef>,
    /// False for a row the server never served: it shows "unavailable" and does nothing.
    pub available: bool,
    pub opens: bool,
    /// Whether a tap does anything at all.
    pub acts: bool,
    /// While choosing what an alarm plays: the URL a tap picks.
    pub source: Option<&'a str>,
    pub play: bool,
    pub add: bool,
    /// Whether the item has a menu, opened by its key and by a long press.
    pub menu: bool,
    /// A tap opens the page of a search.
    pub search: bool,
}

struct Level {
    /// Unique in the model's life: a page answered for a level left is dropped by it.
    id: u64,
    title: String,
    /// None for a node of the home menu, whose entries all come with the root menu.
    command: Option<MenuCommand>,
    style: Style,
    /// An albums level, or one with a cover read: only then can the style be switched. An
    /// album without art still has its cell, drawn as a missing cover.
    covers: bool,
    rows: Paged<MenuItem>,
    failure: Option<LmsFailure>,
    retries: u32,
    /// Opened by an entry of an item's menu, which the server counts as a window of its own.
    from_menu: bool,
    /// The album, playlist or folder the level shows, whose header it starts with.
    opened: Option<Opened>,
    /// What the first page of a folder said: only tracks in it, or folders too.
    only_tracks: bool,
    length: Length,
    /// A level of a search, with its field over it.
    search: Option<Search>,
    /// What was typed for this level, sent with its command; empty on any other.
    words: Words,
}

/// How many times a page the server was too slow to give is asked again by itself.
pub(crate) const RETRIES: u32 = 2;

pub(crate) fn too_slow(failure: &LmsFailure) -> bool {
    matches!(failure, LmsFailure::TimedOut | LmsFailure::Expired)
}

/// How long an opened list plays, added up page after page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Length {
    Read {
        rows: u32,
        sum: Duration,
    },
    Known(Duration),
    /// Not all of it can be read: a part would be taken for the whole.
    Unknown,
}

impl Length {
    const UNREAD: Self = Self::Read {
        rows: 0,
        sum: Duration::ZERO,
    };
}

/// What stands over the rows of the list shown.
pub struct Top<'a> {
    pub opened: &'a Opened,
    /// The list could not be read.
    pub unread: bool,
    /// The number of tracks has its place, known yet or not.
    pub counted: bool,
    pub tracks: Option<u32>,
    /// How long they play in all, once every one of them is counted.
    pub length: Option<Duration>,
}

/// A longer list shows its number of tracks alone.
const LENGTH_PAGES: u32 = 10;

/// The root menu is read up to this many pages; the home needs a handful of its entries.
const ROOT_PAGES: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fetch {
    Root(u32),
    Page {
        level: u64,
        page: u32,
    },
    Found {
        level: u64,
        category: SearchCategory,
    },
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    Fetch(Fetch),
    Run(ActionKind),
    Whole(Whole),
}

/// Lives on the UI thread: it parses nothing and copies one page per answer.
pub struct Browse {
    lang: Lang,
    /// Choosing what an alarm plays: a tap picks what plays, and nothing is ever played, added
    /// or run.
    picks: bool,
    tickets: Tickets,
    /// The latest request on the lane, the only answer read; see docs/software/ui.md.
    pending: Option<(Ticket, Want)>,
    /// Durations have a lane of their own: neither a page nor a tap waits for them.
    timings: Tickets,
    /// The latest request for durations, and the level it is for.
    timing: Option<(Ticket, u64)>,
    active: bool,
    network_up: bool,
    /// Whether the server answers: no source of its own can be picked without it.
    served: bool,
    root: Vec<MenuItem>,
    /// Offset of the next root page to ask; None once the root menu is whole.
    root_next: Option<u32>,
    root_failure: Option<LmsFailure>,
    root_retries: u32,
    /// A page nobody waits for any more, which may not have left yet.
    left: Option<Ticket>,
    favorites: Option<u32>,
    count_due: bool,
    levels: Vec<Level>,
    next_id: u64,
    run_window: Option<String>,
    /// The command run changes the queue of the player.
    run_edits: bool,
    /// The level and index of the latest row tapped.
    asked: Option<(u64, u32)>,
    outcome: Option<Outcome>,
    /// The latest toggle, applied to the levels with covers opened after it.
    choice: Option<Style>,
    /// Entered on a list opened from another page: its first level closes on that page.
    entered: bool,
    /// The keyboard of a search is over the level.
    typing: bool,
}

impl Browse {
    pub fn new(lang: Lang) -> Self {
        Self {
            lang,
            picks: false,
            tickets: Tickets::new(Lane::Browse),
            pending: None,
            timings: Tickets::new(Lane::Durations),
            timing: None,
            active: false,
            network_up: true,
            served: true,
            root: Vec::new(),
            root_next: Some(0),
            root_failure: None,
            root_retries: 0,
            left: None,
            favorites: None,
            count_due: true,
            levels: Vec::new(),
            next_id: 0,
            run_window: None,
            run_edits: false,
            asked: None,
            outcome: None,
            choice: None,
            entered: false,
            typing: false,
        }
    }

    /// "Pick a source": the same menus, on a lane of its own.
    pub fn picker(lang: Lang) -> Self {
        Self {
            picks: true,
            tickets: Tickets::new(Lane::Pick),
            ..Self::new(lang)
        }
    }

    pub fn picks(&self) -> bool {
        self.picks
    }

    /// The levels keep the titles the server gave: Settings is never opened over them.
    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    /// Browse is shown: back to its home, whose entries are read again from the server.
    pub fn enter(&mut self) {
        self.active = true;
        self.forget_requests();
        self.levels.clear();
        self.root_next = Some(0);
        self.root_failure = None;
        self.root_retries = 0;
        self.count_due = true;
        self.entered = false;
    }

    /// Browse is shown on a list that another page opens; the home is not read.
    pub fn enter_list(&mut self, title: String, command: MenuCommand) {
        self.active = true;
        self.forget_requests();
        self.levels.clear();
        self.root_next = None;
        self.root_failure = None;
        self.root_retries = 0;
        self.count_due = false;
        self.entered = true;
        self.push_list(title, command);
    }

    /// Whether going back leaves Browse for the page that opened the list shown.
    pub fn leaves(&self) -> bool {
        self.entered && self.levels.len() <= 1
    }

    /// Browse is left: nothing more is asked, and an answer still on its way is dropped.
    pub fn leave(&mut self) {
        self.active = false;
        self.forget_requests();
        self.levels.clear();
        self.root_failure = None;
        self.root_retries = 0;
    }

    /// The entries read so far lead nowhere on another server.
    pub fn forget_server(&mut self) {
        self.forget_requests();
        self.levels.clear();
        self.root.clear();
        self.root_next = Some(0);
        self.root_failure = None;
        self.root_retries = 0;
        self.favorites = None;
        self.count_due = true;
    }

    /// Without `pending`, the answer of a request sent before is not the latest any more.
    fn forget_requests(&mut self) {
        self.abandon();
        self.timing = None;
        self.outcome = None;
        self.run_window = None;
    }

    fn abandon(&mut self) {
        if let Some((ticket, Want::Fetch(fetch))) = self.pending.take() {
            self.left = Some(ticket);
            // Every other page is asked again by the level that lacks it.
            self.count_due |= matches!(fetch, Fetch::Count);
        }
    }

    /// Takes back the page nobody waits for any more, unless it left already.
    pub fn take_left(&mut self) -> Option<UiCommand> {
        self.left.take().map(UiCommand::Drop)
    }

    pub fn depth(&self) -> usize {
        self.levels.len()
    }

    /// The header title: the opened entry, or the name of the screen at the home.
    pub fn title(&self) -> &str {
        let home = if self.picks {
            Label::PickSource
        } else {
            Label::Browse
        };
        self.levels
            .last()
            .map_or(self.lang.label(home), |l| &l.title)
    }

    /// The list shown, when it is one that plays as a whole.
    pub fn opened(&self) -> Option<&Opened> {
        self.levels.last()?.opened.as_ref()
    }

    /// What stands over the rows of the list shown.
    pub fn top(&self) -> Option<Top<'_>> {
        let level = self.levels.last()?;
        let opened = level.opened.as_ref()?;
        let total = level.rows.total();
        let length = match level.length {
            Length::Known(length) => Some(length),
            Length::Read { .. } | Length::Unknown => None,
        };
        let (counted, tracks) = match opened.kind {
            OpenedKind::Album | OpenedKind::Playlist => (true, total),
            // Past its first page, a folder may still hold others until their durations say no.
            OpenedKind::Folder => (
                level.only_tracks,
                total.filter(|n| level.only_tracks && (*n <= MENU_PAGE || length.is_some())),
            ),
        };
        Some(Top {
            opened,
            unread: matches!(self.status(), Status::Error(_)),
            counted,
            tracks,
            length,
        })
    }

    pub fn served(&self) -> bool {
        self.served
    }

    pub fn home(&self) -> Vec<HomeRow> {
        if self.picks {
            // All shown whatever the server has: the built-in sound can be chosen without it,
            // and the rows do not move under the finger when its menu comes.
            let reachable = self.network_up && self.served && self.root_failure.is_none();
            return HomeEntry::SOURCES
                .into_iter()
                .map(|entry| HomeRow {
                    entry,
                    title: self.lang.label(entry.title()),
                    subtitle: match entry {
                        HomeEntry::BuiltIn => self.lang.label(Label::BuiltInHint),
                        HomeEntry::CurrentPlaylist if reachable => {
                            self.lang.label(Label::CurrentPlaylistHint)
                        }
                        HomeEntry::CurrentPlaylist => self.lang.label(Label::ServerRequired),
                        _ => "",
                    }
                    .to_owned(),
                    enabled: match entry {
                        HomeEntry::BuiltIn => true,
                        HomeEntry::CurrentPlaylist => reachable && !self.root.is_empty(),
                        _ => reachable && self.home_item(entry).is_some(),
                    },
                })
                .collect();
        }
        HomeEntry::ALL
            .into_iter()
            .filter(|e| self.home_item(*e).is_some())
            .map(|entry| HomeRow {
                entry,
                title: self.lang.label(entry.title()),
                subtitle: match entry.hint() {
                    Some(hint) => self.lang.label(hint).to_owned(),
                    None => self
                        .favorites
                        .map(|n| self.lang.items(n))
                        .unwrap_or_default(),
                },
                enabled: true,
            })
            .collect()
    }

    fn home_item(&self, entry: HomeEntry) -> Option<&MenuItem> {
        let node = entry.node()?;
        self.root.iter().find(|i| i.id.as_deref() == Some(node))
    }

    /// Opens a home entry; the command, if any, is for the io thread.
    pub fn open_home(&mut self, entry: HomeEntry) -> Option<UiCommand> {
        if entry == HomeEntry::Search {
            let title = self.lang.label(Label::Search).to_owned();
            self.push_search(title, None, 1, None);
            return None;
        }
        let item = self.home_item(entry)?.clone();
        let title = self.lang.label(entry.title()).to_owned();
        self.open_item(&item, title)
    }

    /// Opens the entry at `index` of the current level: a new level, or its action run.
    pub fn open(&mut self, index: u32) -> Option<UiCommand> {
        let item = self.item(index)?.clone();
        let title = first_line(&item.text).to_owned();
        let row = self.place(index);
        let command = self.open_item(&item, title)?;
        // Only now: a row that asks nothing leaves the mark on the one still waiting.
        self.asked = row;
        Some(command)
    }

    /// What an alarm set on the row at `index` plays: its URL and its name.
    pub fn pick(&self, index: u32) -> Option<(String, String)> {
        let item = self.item(index)?;
        let url = self.source(item)?;
        let name = first_line(&item.text);
        let name = &name[..name.floor_char_boundary(MAX_ALARM_NAME)];
        Some((url.to_owned(), name.to_owned()))
    }

    /// The URL is dropped by the local copy past its bound, which would leave the alarm on
    /// another source than the one chosen.
    fn source<'a>(&self, item: &'a MenuItem) -> Option<&'a str> {
        let plays = item.input.is_none() && action(item, ActionKind::Play).is_some();
        item.url
            .as_deref()
            .filter(|url| self.picks && plays && !url.is_empty() && url.len() <= MAX_ALARM_URL)
    }

    /// Whether a tap on the item leads to another level.
    fn leads(&self, item: &MenuItem) -> bool {
        if item.input.is_some() {
            return !self.picks && item.search().is_some();
        }
        if item.track && action(item, ActionKind::Play).is_some() {
            return false;
        }
        match action(item, ActionKind::Go) {
            // One that is not paged is an action, not a level.
            Some(go) if self.picks => go.paged && self.source(item).is_none(),
            Some(go) => closes(go.next_window.as_deref()).is_none(),
            None => item.is_node,
        }
    }

    fn open_item(&mut self, item: &MenuItem, title: String) -> Option<UiCommand> {
        if self.picks && !self.leads(item) {
            return None;
        }
        if let Some(input) = &item.input {
            let (_, command) = item.search()?;
            self.push_search(
                title.clone(),
                Some(title),
                input.min_len,
                Some(command.clone()),
            );
            return None;
        }
        if item.track
            && let Some(play) = action(item, ActionKind::Play)
        {
            return Some(self.run(ActionKind::Play, play));
        }
        if let Some(go) = action(item, ActionKind::Go) {
            if !go.paged || closes(go.next_window.as_deref()).is_some() {
                return Some(self.run(ActionKind::Go, go));
            }
            let level = self.push_list(title, go.clone());
            // Where an alarm source is picked, nothing plays the list.
            let opened = item.opened().filter(|_| !self.picks);
            if let Some(pushed) = self.levels.last_mut() {
                pushed.opened = opened;
            }
            return Some(self.first_page(level, go));
        }
        if item.is_node
            && let Some(id) = item.id.as_deref()
        {
            let children: Vec<MenuItem> = self
                .root
                .iter()
                .filter(|i| i.node.as_deref() == Some(id))
                .cloned()
                .collect();
            let level = self.push(title, None, Style::List);
            let level = self.levels.iter_mut().find(|l| l.id == level)?;
            level
                .rows
                .set_total(u32::try_from(children.len()).unwrap_or(u32::MAX));
            let mut page = 0;
            let mut rest = children.into_iter().peekable();
            while rest.peek().is_some() {
                level
                    .rows
                    .insert(page, rest.by_ref().take(MENU_PAGE as usize).collect());
                page += 1;
            }
            return None;
        }
        action(item, ActionKind::Do).map(|cmd| self.run(ActionKind::Do, cmd))
    }

    /// The list an entry of an item's menu opens, over the level shown.
    pub fn open_list(&mut self, title: String, command: &MenuCommand) -> UiCommand {
        let level = self.push_list(title, command.clone());
        if let Some(pushed) = self.levels.last_mut() {
            pushed.from_menu = true;
        }
        self.first_page(level, command)
    }

    fn push_list(&mut self, title: String, command: MenuCommand) -> u64 {
        let albums = command
            .params
            .iter()
            .any(|(k, v)| k == "mode" && v == "albums");
        let style = self
            .choice
            .unwrap_or(if albums { Style::Grid } else { Style::List });
        let level = self.push(title, Some(command), style);
        if let Some(pushed) = self.levels.last_mut() {
            pushed.covers = albums;
        }
        level
    }

    /// At once, whatever is in flight: the tap must not wait behind a prefetch.
    fn first_page(&mut self, level: u64, command: &MenuCommand) -> UiCommand {
        let words = self.levels.last().map(|l| l.words.clone());
        self.send(
            Want::Fetch(Fetch::Page { level, page: 0 }),
            menu(command, &words.unwrap_or_default(), 0, MENU_PAGE),
        )
    }

    fn push(&mut self, title: String, command: Option<MenuCommand>, style: Style) -> u64 {
        self.next_id += 1;
        let rows = if command.is_some() {
            Paged::bounded()
        } else {
            Paged::whole()
        };
        self.levels.push(Level {
            id: self.next_id,
            title,
            command,
            style,
            covers: false,
            rows,
            failure: None,
            retries: 0,
            from_menu: false,
            opened: None,
            only_tracks: false,
            length: Length::UNREAD,
            search: None,
            words: Words::default(),
        });
        self.next_id
    }

    pub fn play(&mut self, index: u32) -> Option<UiCommand> {
        self.act(index, ActionKind::Play)
    }

    pub fn add(&mut self, index: u32) -> Option<UiCommand> {
        self.act(index, ActionKind::Add)
    }

    /// Choosing what an alarm plays never plays or queues anything.
    fn act(&mut self, index: u32, kind: ActionKind) -> Option<UiCommand> {
        if self.picks {
            return None;
        }
        let command = action(self.item(index)?, kind)?.clone();
        self.asked = self.place(index);
        Some(self.run(kind, &command))
    }

    fn place(&self, index: u32) -> Option<(u64, u32)> {
        self.levels.last().map(|level| (level.id, index))
    }

    /// The menu of the item at `index`. Choosing what an alarm plays has none.
    pub fn menu(&self, index: u32) -> Option<MenuOf> {
        self.item(index).filter(|_| !self.picks)?.menu()
    }

    /// What the row at `index` says of its menu without asking for it.
    pub fn known_menu(&self, index: u32) -> Option<ItemMenu> {
        self.item(index)?.known_menu()
    }

    /// The row of the level shown whose action the server has not answered yet.
    pub fn waiting(&self) -> Option<u32> {
        let (level, index) = self.asked?;
        (matches!(self.pending, Some((_, Want::Run(_))))
            && self.levels.last().is_some_and(|l| l.id == level))
        .then_some(index)
    }

    fn run(&mut self, kind: ActionKind, command: &MenuCommand) -> UiCommand {
        self.outcome = None;
        self.run_window = command.next_window.clone();
        self.run_edits = command.changes_the_queue();
        // A `go` that closes its list is read as a list too: it is run, not paged through.
        let command = MenuCommand {
            paged: false,
            ..command.clone()
        };
        self.send(Want::Run(kind), menu(&command, &Words::default(), 0, 0))
    }

    /// Plays, shuffles or adds the list shown, with the commands of the row it was opened from.
    /// Like a tap, it goes before a page on its way, which is asked again after it.
    pub fn whole(&mut self, what: Whole) -> Option<UiCommand> {
        let command = self.whole_command(what)?.clone();
        self.asked = None;
        self.outcome = None;
        // Any other hint would close or reload the list the header stays on.
        self.run_window = command
            .next_window
            .clone()
            .filter(|window| what != Whole::Add && window == "nowPlaying");
        let command = MenuCommand {
            paged: false,
            ..command
        };
        let action = match what {
            Whole::Shuffle => LmsAction::PlayShuffled(command),
            Whole::Play | Whole::Add => menu(&command, &Words::default(), 0, 0),
        };
        Some(self.send(Want::Whole(what), action))
    }

    /// Whether the header takes a press: one command at a time, on a list with something in it,
    /// and with a server to perform it.
    pub fn takes(&self, what: Whole) -> bool {
        self.whole_command(what).is_some()
    }

    fn whole_command(&self, what: Whole) -> Option<&MenuCommand> {
        let busy = matches!(self.pending, Some((_, Want::Run(_) | Want::Whole(_))));
        let level = self.levels.last()?;
        let opened = level.opened.as_ref()?;
        let unread = matches!(self.status(), Status::Error(_));
        let empty = level.rows.total() == Some(0);
        if busy || unread || empty || !self.served || !self.network_up {
            return None;
        }
        match what {
            Whole::Play | Whole::Shuffle => Some(&opened.play),
            Whole::Add => opened.add.as_ref(),
        }
    }

    /// The command under way, if it changes the queue of the player.
    pub fn edits(&self) -> Option<Edit> {
        match self.pending? {
            (ticket, Want::Run(_)) => self.run_edits.then_some(Edit::Change(ticket)),
            (ticket, Want::Whole(Whole::Shuffle)) => Some(Edit::ShuffledLoad(ticket)),
            (ticket, Want::Whole(_)) => Some(Edit::Change(ticket)),
            (_, Want::Fetch(_)) => None,
        }
    }

    /// Takes the outcome of the latest `play`, `add` or `do`, once.
    pub fn take_outcome(&mut self) -> Option<Outcome> {
        self.outcome.take()
    }

    /// Returns false at the home, which has no level to close.
    pub fn back(&mut self) -> bool {
        let Some(left) = self.levels.pop() else {
            return false;
        };
        // The level shown again may miss pages of its own: they do not wait for this one.
        if let Some((_, Want::Fetch(Fetch::Page { level, .. } | Fetch::Found { level, .. }))) =
            self.pending
            && level == left.id
        {
            self.abandon();
        }
        true
    }

    /// Closes the levels an action that succeeded asks to close, if its row is still on the
    /// level shown, and returns how many. One opened from an item's menu counts for two: the
    /// menu was a window too. Unless `may_leave`, the last level of a list another page opened
    /// stays: closing it would leave the page.
    /// The level then shown is read again even when none was closed, except when the action
    /// asks for the contrary: the user may be back on the list it changed.
    pub fn close_after(&mut self, next_window: Option<&str>, may_leave: bool) -> usize {
        let Some(mut windows) = closes(next_window) else {
            return 0;
        };
        let asked = self.asked.map(|(level, _)| level);
        let mut closed = 0;
        if self.shown_level() == asked {
            while windows > 0
                && (may_leave || !self.leaves())
                && let Some(level) = self.levels.last()
            {
                windows = windows.saturating_sub(if level.from_menu { 2 } else { 1 });
                self.back();
                closed += 1;
            }
        }
        if next_window != Some("parentNoRefresh") {
            self.reread();
        }
        closed
    }

    /// The level shown, none at the home.
    pub fn shown_level(&self) -> Option<u64> {
        self.levels.last().map(|l| l.id)
    }

    /// Reads the level shown again: an action changed what it lists. Its rows and its length
    /// are kept meanwhile, and the place in it with them.
    pub fn reread(&mut self) {
        let Some(level) = self.levels.last_mut().filter(|l| l.command.is_some()) else {
            return;
        };
        level.rows.reread();
        level.failure = None;
        level.retries = 0;
        // The page on its way was read before the change.
        if let Some((_, Want::Fetch(Fetch::Page { level: id, .. }))) = self.pending
            && id == level.id
        {
            self.abandon();
        }
    }

    /// The rows shown, `first` to `first + count`: pages around them are read, those far
    /// from them are dropped.
    pub fn set_window(&mut self, first: u32, count: u32) {
        let Some(level) = self.levels.last_mut() else {
            return;
        };
        if !level.rows.set_window(first, count) {
            return;
        }
        // A page that failed is asked again when the user scrolls on, not in a loop.
        if level.rows.total().is_some() {
            level.failure = None;
        }
    }

    /// The next page to read, if nothing is in flight. To call after each change.
    pub fn next_command(&mut self) -> Option<UiCommand> {
        if !self.active || self.typing || !self.network_up || self.pending.is_some() {
            return None;
        }
        if self.root_failure.is_none()
            && let Some(start) = self.root_next
        {
            let action = LmsAction::RootMenu {
                start,
                count: MENU_PAGE,
            };
            return Some(self.send(Want::Fetch(Fetch::Root(start)), action));
        }
        if let Some(level) = self.levels.last()
            && level.failure.is_none()
            && let Some(command) = &level.command
            && let Some(page) = level.rows.missing()
        {
            let action = menu(command, &level.words, page * MENU_PAGE, MENU_PAGE);
            let want = Want::Fetch(Fetch::Page {
                level: level.id,
                page,
            });
            return Some(self.send(want, action));
        }
        if let Some(count) = self.next_count() {
            return Some(count);
        }
        if self.count_due && !self.picks && self.root_next.is_none() {
            self.count_due = false;
            let go = self
                .home_item(HomeEntry::Favorites)
                .and_then(|i| action(i, ActionKind::Go))
                .filter(|go| go.paged)?
                .clone();
            return Some(self.send(
                Want::Fetch(Fetch::Count),
                menu(&go, &Words::default(), 0, 1),
            ));
        }
        None
    }

    /// The next page of durations of the list shown, whose rows come first.
    pub fn next_durations(&mut self) -> Option<UiCommand> {
        if !self.active || !self.network_up || self.picks {
            return None;
        }
        let level = self.levels.last()?;
        // One on its way for a list left is not worth a wait: its answer is dropped.
        if self.timing.is_some_and(|(_, id)| id == level.id) {
            return None;
        }
        let Length::Read { rows, .. } = level.length else {
            return None;
        };
        let total = level.rows.total()?;
        let opened = level.opened.as_ref()?;
        if total == 0
            || total > LENGTH_PAGES * MENU_PAGE
            || (opened.kind == OpenedKind::Folder && !level.only_tracks)
        {
            return None;
        }
        let action = opened.durations(rows, MENU_PAGE);
        let ticket = self.timings.issue();
        self.timing = Some((ticket, level.id));
        Some(UiCommand::Lms(LmsRequest { ticket, action }))
    }

    /// The command queue was full: the list does without.
    pub fn durations_refused(&mut self) {
        self.timing = None;
        if let Some(level) = self.levels.last_mut() {
            level.length = Length::Unknown;
        }
    }

    /// Takes one page of durations. Returns whether it changes the screen or leaves another
    /// page to ask.
    pub fn durations(&mut self, answer: LmsAnswer) -> bool {
        let Some((_, id)) = self.timing.filter(|(sent, _)| *sent == answer.ticket) else {
            return false;
        };
        self.timing = None;
        let Some(level) = self.levels.last_mut().filter(|l| l.id == id) else {
            return false;
        };
        let Length::Read { rows, sum } = level.length else {
            return false;
        };
        level.length = match answer.result {
            Ok(LmsReply::Durations(page))
                if Some(page.total) == level.rows.total() && page.read > 0 =>
            {
                let rows = rows.saturating_add(page.read);
                match page.sum.map(|more| sum.saturating_add(more)) {
                    Some(sum) if rows < page.total => Length::Read { rows, sum },
                    Some(sum) => Length::Known(sum),
                    None => Length::Unknown,
                }
            }
            Ok(_) => Length::Unknown,
            Err(failure) => {
                tracing::debug!(%failure, "no durations for the list shown");
                Length::Unknown
            }
        };
        level.length != Length::Unknown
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

    /// Asks again what failed.
    pub fn retry(&mut self) {
        self.root_failure = None;
        self.root_retries = 0;
        for level in &mut self.levels {
            level.failure = None;
            level.retries = 0;
            if level.length == Length::Unknown {
                level.length = Length::UNREAD;
            }
        }
        self.count_due |= self.favorites.is_none();
    }

    /// Returns whether the update changes the screen; answers go to `answer`.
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
                let failed =
                    self.root_failure.is_some() || self.levels.iter().any(|l| l.failure.is_some());
                self.retry();
                let back = !std::mem::replace(&mut self.served, true);
                failed || (back && self.shows_served())
            }
            UiUpdate::Connection(_) => std::mem::take(&mut self.served) && self.shows_served(),
            _ => false,
        }
    }

    /// Whether something on the screen is greyed without the server.
    fn shows_served(&self) -> bool {
        self.picks || self.opened().is_some()
    }

    /// Takes the answer by value: the page moves into its level without a copy on the UI
    /// thread. Returns whether it changes the screen.
    pub fn answer(&mut self, answer: LmsAnswer) -> bool {
        let Some((ticket, want)) = self.pending.filter(|_| self.active) else {
            return false;
        };
        if !self.tickets.is_latest(answer.ticket) || ticket != answer.ticket {
            return false;
        }
        self.pending = None;
        let fetch = match want {
            Want::Fetch(fetch) => fetch,
            Want::Run(_) => {
                match answer.result {
                    Ok(_) => {
                        self.outcome = Some(Outcome::Done {
                            next_window: self.run_window.take(),
                        });
                    }
                    Err(f) => self.fail(want, f),
                }
                return true;
            }
            Want::Whole(what) => {
                match answer.result {
                    // It plays, but not as asked.
                    Ok(LmsReply::InOrder) => {
                        self.fail(want, LmsFailure::Failed("the list was not shuffled".into()));
                    }
                    Ok(_) if what == Whole::Add => self.outcome = Some(Outcome::Said(Said::Added)),
                    Ok(_) => {
                        self.outcome = Some(Outcome::Done {
                            next_window: self.run_window.take(),
                        });
                    }
                    Err(f) => self.fail(want, f),
                }
                return true;
            }
        };
        let page = match (answer.result, fetch) {
            (Ok(LmsReply::Menu(page)), _) => page,
            (Ok(LmsReply::Found(found)), Fetch::Found { level, category }) => {
                return self.counted(level, category, found);
            }
            (Ok(_), _) => {
                self.fail(want, LmsFailure::Failed("not a menu".into()));
                return true;
            }
            (Err(f), _) => {
                self.fail(want, f);
                return true;
            }
        };
        match fetch {
            Fetch::Root(start) => self.root_page(start, page),
            Fetch::Page { level, page: index } => self.level_page(level, index, page),
            Fetch::Count => {
                self.favorites = Some(page.total);
                true
            }
            Fetch::Found { .. } => {
                self.fail(want, LmsFailure::Failed("not a count".into()));
                true
            }
        }
    }

    fn fail(&mut self, want: Want, failure: LmsFailure) {
        // The server's text stays in the log: the screen shows catalogue strings only.
        tracing::warn!(?want, %failure, "browse request failed");
        // Without a failure, `next_command` asks the page again.
        let again = |shown: bool, retries: &mut u32| {
            let again = shown && too_slow(&failure) && *retries < RETRIES;
            *retries += u32::from(again);
            again
        };
        let shown = self.shown_level();
        match want {
            Want::Fetch(Fetch::Root(_)) => {
                if !again(shown.is_none(), &mut self.root_retries) {
                    self.root_failure = Some(failure);
                }
            }
            Want::Fetch(Fetch::Page { level, .. } | Fetch::Found { level, .. }) => {
                if let Some(level) = self.levels.iter_mut().find(|l| l.id == level)
                    && !again(shown == Some(level.id), &mut level.retries)
                {
                    level.failure = Some(failure);
                }
            }
            Want::Fetch(Fetch::Count) => {}
            Want::Run(action) => self.outcome = Some(Outcome::Failed { action, failure }),
            Want::Whole(_) => self.outcome = Some(Outcome::Said(Said::Failed(failure))),
        }
    }

    fn root_page(&mut self, start: u32, page: MenuPage) -> bool {
        // An answer from before `enter`, which starts the root menu over.
        if self.root_next != Some(start) {
            return false;
        }
        self.root_retries = 0;
        if start == 0 {
            self.root.clear();
        }
        let more = !page.items.is_empty();
        self.root
            .extend(page.items.into_iter().take(MENU_PAGE as usize));
        let next = start.saturating_add(MENU_PAGE);
        let more = more && next < page.total;
        if more && next / MENU_PAGE >= ROOT_PAGES {
            tracing::warn!(
                "lms: root menu cut after {ROOT_PAGES} pages of {}",
                page.total
            );
        }
        self.root_next = (more && next / MENU_PAGE < ROOT_PAGES).then_some(next);
        true
    }

    fn level_page(&mut self, id: u64, index: u32, mut page: MenuPage) -> bool {
        let Some(level) = self.levels.iter_mut().find(|l| l.id == id) else {
            return false;
        };
        // The lone row of a service may be a message to read: only the library's is dropped.
        if level.search.is_some()
            && level.command.as_ref().is_some_and(of_library)
            && page.says_empty()
        {
            page.items.clear();
            page.total = 0;
        }
        level.failure = None;
        level.retries = 0;
        let before = level.rows.total();
        // An entry the parser could not read is in the page, so the next ones keep theirs.
        if let Some(at) = level.rows.file(index, page.offset, page.total, page.items) {
            level.covers |= level
                .rows
                .page(at)
                .is_some_and(|items| items.iter().any(|i| i.icon.is_some()));
            if at == 0 {
                let first = level.rows.page(at).unwrap_or_default();
                level.only_tracks = !first.is_empty() && first.iter().all(|i| i.track);
            }
        }
        // Only the count tells that a list read again has other tracks: one replaced by another
        // keeps the length of the first.
        if before != level.rows.total() {
            level.length = Length::UNREAD;
            self.timing = self.timing.filter(|(_, at)| *at != id);
        }
        level.id == self.levels.last().map_or(0, |l| l.id)
    }

    /// Whether the list shown has nothing yet and asks for it.
    pub fn waits(&self) -> bool {
        self.network_up && !self.typing && self.status() == Status::Loading
    }

    pub fn status(&self) -> Status {
        let Some(level) = self.levels.last() else {
            return if !self.home().is_empty() {
                Status::Ready
            } else if let Some(f) = &self.root_failure {
                Status::Error(f.clone())
            } else if self.root_next.is_some() {
                Status::Loading
            } else {
                Status::Empty
            };
        };
        if let Some(search) = &level.search
            && let Some(status) = search.status(level.failure.as_ref())
        {
            return status;
        }
        match (level.rows.total(), &level.failure) {
            (Some(0), _) => Status::Empty,
            (Some(_), _) => Status::Ready,
            (None, Some(f)) => Status::Error(f.clone()),
            (None, None) => Status::Loading,
        }
    }

    /// A failure while rows are kept on screen.
    pub fn failure(&self) -> Option<&LmsFailure> {
        match self.levels.last() {
            Some(level) => level.failure.as_ref(),
            None => self.root_failure.as_ref(),
        }
    }

    /// "No network" over whatever the level keeps.
    pub fn network_banner(&self) -> bool {
        !self.network_up
    }

    /// A level without covers is a list, whatever was chosen.
    pub fn style(&self) -> Style {
        self.levels
            .last()
            .filter(|l| l.covers && !self.picks)
            .map_or(Style::List, |l| l.style)
    }

    /// The header shows the toggle only on a level with covers; the home stays a list.
    pub fn can_toggle(&self) -> bool {
        !self.picks && self.levels.last().is_some_and(|l| l.covers)
    }

    /// Switches the level between list and grid; the choice carries to the levels opened
    /// after it, for the session.
    pub fn toggle_style(&mut self) {
        if let Some(level) = self.levels.last_mut().filter(|l| l.covers) {
            level.style = match level.style {
                Style::List => Style::Grid,
                Style::Grid => Style::List,
            };
            self.choice = Some(level.style);
        }
    }

    /// Rows of the current level, loaded or not; at the home, see `home`.
    pub fn total(&self) -> u32 {
        self.levels.last().and_then(|l| l.rows.total()).unwrap_or(0)
    }

    /// Pages held by the current level, for the window and its bound.
    pub fn loaded_pages(&self) -> Vec<u32> {
        self.levels
            .last()
            .map(|l| l.rows.loaded_pages())
            .unwrap_or_default()
    }

    pub fn row(&self, index: u32) -> Option<Row<'_>> {
        let Some(item) = self.item(index) else {
            return self.unavailable(index);
        };
        let (title, subtitle) = item.text.split_once('\n').unwrap_or((&item.text, ""));
        let has = |kind| action(item, kind).is_some();
        Some(Row {
            title,
            subtitle,
            cover: item.icon.as_ref(),
            available: true,
            opens: self.leads(item),
            acts: if self.picks {
                self.source(item).is_some() || self.leads(item)
            } else if item.input.is_some() {
                self.leads(item)
            } else {
                has(ActionKind::Play) || has(ActionKind::Go) || item.is_node || has(ActionKind::Do)
            },
            source: self.source(item),
            play: has(ActionKind::Play),
            add: has(ActionKind::Add),
            menu: self.menu(index).is_some(),
            search: !self.picks && item.search().is_some(),
        })
    }

    /// A row inside the total whose page was answered without it.
    fn unavailable(&self, index: u32) -> Option<Row<'_>> {
        let level = self.levels.last()?;
        (level.rows.answered(index) && index < level.rows.total()?).then(|| Row {
            title: self.lang.label(Label::Unavailable),
            subtitle: "",
            cover: None,
            available: false,
            opens: false,
            acts: false,
            source: None,
            play: false,
            add: false,
            menu: false,
            search: false,
        })
    }

    fn item(&self, index: u32) -> Option<&MenuItem> {
        self.levels
            .last()?
            .rows
            .get(index)
            .filter(|i| !i.unreadable)
    }
}

fn action(item: &MenuItem, kind: ActionKind) -> Option<&MenuCommand> {
    item.actions
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, c)| c)
}

/// How many windows an action closes once done, the one it is in included.
fn closes(next_window: Option<&str>) -> Option<usize> {
    match next_window {
        Some("parent" | "parentNoRefresh") => Some(1),
        Some("grandparent") => Some(2),
        _ => None,
    }
}

fn menu(command: &MenuCommand, words: &Words, start: u32, count: u32) -> LmsAction {
    LmsAction::Menu {
        command: command.clone(),
        input: Some(words.clone()).filter(|w| !w.is_empty()),
        start,
        count,
    }
}

fn of_library(command: &MenuCommand) -> bool {
    command.cmd.first().is_some_and(|c| c == "browselibrary")
}

fn first_line(text: &str) -> &str {
    text.split_once('\n').map_or(text, |(first, _)| first)
}

#[cfg(test)]
mod tests;
