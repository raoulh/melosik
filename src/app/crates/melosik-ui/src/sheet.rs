//! The menu of an item, as a sheet over the page: what it shows and what its rows do. The
//! caller gives the header and says how the known actions are drawn.

use std::collections::VecDeque;
use std::time::Duration;

use melosik_core::{
    ItemEntry, ItemMenu, ItemMenuAnswer, ItemMenuRequests, KnownAction, LmsAnswer, LmsFailure,
    LmsRequest, MenuCommand, MenuOf, Ticket,
};

use crate::SheetIcon;
use crate::text::{Label, Lang};

/// How long the banner of an action that worked stays.
const DONE_FOR: Duration = Duration::from_secs(2);
/// As long as the banner of a transport key that failed.
const FAILED_FOR: Duration = Duration::from_secs(4);
/// `ItemMenuRequests` awaits no more than its last 10 runs.
const MAX_RUNS: usize = 10;

/// What the app does itself on the queue: the row named is the one the queue holds, followed
/// when the queue changes, which a command of the menu is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueAct {
    Play,
    PlayNext,
    Move,
    Remove,
    Save,
    Clear,
}

#[derive(Clone, Copy, Debug)]
pub enum Does {
    /// Runs the command LMS gives in the menu.
    Menu(KnownAction),
    Queue(QueueAct),
}

/// How an action known by the app is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub does: Does,
    pub label: Label,
    pub icon: SheetIcon,
    /// Said in the banner once it worked.
    pub done: Option<Label>,
}

/// The actions of one kind of item: `keys` as big keys, `rows` before the entries of LMS.
#[derive(Clone, Copy, Debug)]
pub struct Offer {
    pub keys: &'static [Look],
    pub rows: &'static [Look],
    /// An action that would do nothing is drawn dimmed; otherwise it is left out.
    pub dims: bool,
    /// The queue has another place to move the track to.
    pub moves: bool,
}

const PLAY_NEXT: Look = Look {
    does: Does::Menu(KnownAction::PlayNext),
    label: Label::PlayNext,
    icon: SheetIcon::Next,
    done: Some(Label::PlaysNext),
};

/// An item of the library, a favourite or a radio.
pub const LIBRARY: Offer = Offer {
    keys: &[
        Look {
            does: Does::Menu(KnownAction::Play),
            label: Label::PlayNow,
            icon: SheetIcon::Play,
            done: None,
        },
        PLAY_NEXT,
        Look {
            does: Does::Menu(KnownAction::AddToEnd),
            label: Label::AddToEnd,
            icon: SheetIcon::Add,
            done: Some(Label::AddedToEnd),
        },
    ],
    rows: &[],
    dims: false,
    moves: false,
};

/// The track playing, from Now Playing.
pub const QUEUED: Offer = Offer {
    keys: &[
        Look {
            does: Does::Menu(KnownAction::Play),
            label: Label::PlayTrack,
            icon: SheetIcon::Play,
            done: None,
        },
        PLAY_NEXT,
    ],
    rows: &[Look {
        does: Does::Menu(KnownAction::Remove),
        label: Label::Remove,
        icon: SheetIcon::Trash,
        done: None,
    }],
    dims: false,
    moves: false,
};

/// A row of the queue.
pub const QUEUE_ROW: Offer = Offer {
    keys: &[
        Look {
            does: Does::Queue(QueueAct::Play),
            label: Label::PlayTrack,
            icon: SheetIcon::Play,
            done: None,
        },
        Look {
            does: Does::Queue(QueueAct::PlayNext),
            done: None,
            ..PLAY_NEXT
        },
        Look {
            does: Does::Queue(QueueAct::Move),
            label: Label::Move,
            icon: SheetIcon::Move,
            done: None,
        },
    ],
    rows: &[Look {
        does: Does::Queue(QueueAct::Remove),
        label: Label::Remove,
        icon: SheetIcon::Trash,
        done: None,
    }],
    dims: true,
    moves: true,
};

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Run {
        command: MenuCommand,
        done: Option<Label>,
    },
    List {
        title: String,
        command: MenuCommand,
    },
    Queue(QueueAct),
}

/// A key or a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub text: String,
    pub icon: SheetIcon,
    /// It leads to a list.
    pub opens: bool,
    /// None when it does nothing now: drawn dimmed, and it takes no press.
    act: Option<Act>,
}

impl Choice {
    fn new(text: String, icon: SheetIcon, act: Option<Act>) -> Self {
        Self {
            text,
            icon,
            opens: matches!(act, Some(Act::List { .. })),
            act,
        }
    }

    pub fn dim(&self) -> bool {
        self.act.is_none()
    }

    /// Whether it names a track of the queue by its index, which is not to be trusted while the
    /// queue changes. Saving and clearing name none.
    pub fn names_an_index(&self) -> bool {
        match &self.act {
            Some(Act::Queue(act)) => !matches!(act, QueueAct::Save | QueueAct::Clear),
            Some(Act::Run { command, .. } | Act::List { command, .. }) => command.names_an_index(),
            None => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Waiting,
    Ready {
        keys: Vec<Choice>,
        rows: Vec<Choice>,
    },
    Failed(LmsFailure),
}

/// The entries under the known actions: only LMS has them, and it may take a minute to list them.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum More {
    /// They are among the rows, or there are none.
    #[default]
    None,
    Offered,
    Waiting,
    Failed(LmsFailure),
}

/// What a key or a row asks for, once the sheet is closed.
#[derive(Debug, PartialEq)]
pub enum Pressed {
    Run(LmsRequest),
    List { title: String, command: MenuCommand },
    Queue(QueueAct),
}

/// What an answer changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answered {
    Nothing,
    Sheet,
    Banner,
    /// An action ran whose `nextWindow` is Now playing.
    Plays {
        /// The list its menu was opened from.
        from: Option<u64>,
    },
    /// An action ran that changed the list it was asked in.
    Changed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Banner {
    pub title: Label,
    /// The server is what failed.
    pub server: bool,
    pub error: bool,
    until: Duration,
}

struct Run {
    ticket: Ticket,
    done: Option<Label>,
    plays: bool,
    changes: bool,
    /// It changes the queue.
    edits: bool,
    from: Option<u64>,
}

pub struct Sheet {
    lang: Lang,
    open: bool,
    of: Option<MenuOf>,
    from: Option<u64>,
    offer: Offer,
    content: Content,
    /// The menu drawn, when the app knows its actions; the entries LMS gave are added to it.
    known: Option<ItemMenu>,
    more: More,
    /// Nothing can be asked on the item now.
    held: bool,
    requests: ItemMenuRequests,
    runs: VecDeque<Run>,
    banner: Option<Banner>,
}

impl Sheet {
    pub fn new(lang: Lang) -> Self {
        Self {
            lang,
            open: false,
            of: None,
            from: None,
            offer: LIBRARY,
            content: Content::Waiting,
            known: None,
            more: More::None,
            held: false,
            requests: ItemMenuRequests::default(),
            runs: VecDeque::new(),
            banner: None,
        }
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    /// The list of Browse the next menus are opened from, if any.
    pub fn set_from(&mut self, from: Option<u64>) {
        self.from = from;
    }

    /// Shows what is `known` of the menu. Otherwise the sheet waits for the request returned.
    #[must_use]
    pub fn open(
        &mut self,
        of: MenuOf,
        known: Option<ItemMenu>,
        offer: Offer,
    ) -> Option<LmsRequest> {
        self.reset();
        self.offer = offer;
        self.of = Some(of.clone());
        if let Some(menu) = known {
            self.known = Some(menu);
            self.more = More::Offered;
            self.draw();
            return None;
        }
        self.content = Content::Waiting;
        Some(self.requests.open(of))
    }

    fn reset(&mut self) {
        self.open = true;
        self.banner = None;
        self.of = None;
        self.known = None;
        self.more = More::None;
        self.held = false;
    }

    fn draw(&mut self) {
        let Some(menu) = &self.known else {
            return;
        };
        self.content = ready(self.lang, menu, &self.offer);
        if self.held
            && let Content::Ready { keys, rows } = &mut self.content
        {
            for choice in keys.iter_mut().chain(rows) {
                choice.act = None;
            }
        }
    }

    /// Asks LMS for the rest of the menu.
    #[must_use]
    pub fn ask_more(&mut self) -> Option<LmsRequest> {
        if !self.open || self.held || !matches!(self.more, More::Offered | More::Failed(_)) {
            return None;
        }
        let of = self.of.clone()?;
        self.more = More::Waiting;
        Some(self.requests.open(of))
    }

    pub fn more(&self) -> &More {
        &self.more
    }

    /// Whether nothing can be asked on the item now.
    pub fn held(&self) -> bool {
        self.held
    }

    /// The menu of the whole queue: the app has all of it.
    pub fn open_queue(&mut self) {
        self.reset();
        self.content = Content::Ready {
            keys: Vec::new(),
            rows: vec![
                Choice::new(
                    self.lang.label(Label::SaveAsPlaylist).to_owned(),
                    SheetIcon::Star,
                    Some(Act::Queue(QueueAct::Save)),
                ),
                Choice::new(
                    self.lang.label(Label::ClearQueue).to_owned(),
                    SheetIcon::Trash,
                    Some(Act::Queue(QueueAct::Clear)),
                ),
            ],
        };
    }

    /// The playback modes: no menu of LMS, and nothing to list.
    pub fn open_modes(&mut self) {
        self.reset();
        self.content = Content::Ready {
            keys: Vec::new(),
            rows: Vec::new(),
        };
    }

    /// The queue changed: until its track is found again, nothing can be asked on it. The rest
    /// of the menu stays awaited: it is about the track, not about its place.
    pub fn hold_back(&mut self) {
        self.held = true;
        self.draw();
    }

    /// Tells where the item is and what can be done with it now. Returns whether the menu drawn
    /// changed.
    #[must_use]
    pub fn moved(&mut self, of: MenuOf, known: ItemMenu, offer: Offer) -> bool {
        let entries = self.known.take().map(|menu| menu.entries);
        let shown = self.content.clone();
        self.known = Some(ItemMenu {
            entries: entries.unwrap_or_default(),
            ..known
        });
        let held = self.held;
        self.of = Some(of);
        self.offer = offer;
        self.held = false;
        self.draw();
        held || self.content != shown
    }

    /// Says that what the user was working on is no longer the one it was.
    pub fn queue_changed(&mut self, at: Duration) {
        self.banner = Some(Banner {
            title: Label::QueueChanged,
            server: false,
            error: true,
            until: at + FAILED_FOR,
        });
    }

    /// Asks again for a menu that failed.
    pub fn retry(&mut self) -> Option<LmsRequest> {
        if !self.open || !matches!(self.content, Content::Failed(_)) {
            return None;
        }
        let of = self.of.clone()?;
        self.open(of, None, self.offer)
    }

    /// Returns the request of the menu when it is still awaited, to be dropped; a command
    /// already run stays awaited. The content stays, for the slide out.
    #[must_use]
    pub fn close(&mut self) -> Option<Ticket> {
        self.open = false;
        self.requests.close()
    }

    /// The commands run on the server left are not awaited any more. The banner goes too: they
    /// are refused just before the change is told.
    pub fn forget_server(&mut self) {
        self.requests.forget_runs();
        self.runs.clear();
        self.banner = None;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    /// What it is open on.
    pub fn of(&self) -> Option<&MenuOf> {
        self.of.as_ref()
    }

    /// Whether the command sent under `ticket` changes the queue.
    pub fn edits(&self, ticket: Ticket) -> bool {
        self.runs.iter().any(|r| r.ticket == ticket && r.edits)
    }

    /// The track of the sheet was moved after the one playing.
    pub fn plays_next(&mut self, at: Duration) {
        self.done(Label::PlaysNext, at);
    }

    /// The server has the queue as a playlist.
    pub fn saved(&mut self, at: Duration) {
        self.done(Label::PlaylistSaved, at);
    }

    /// A whole list was added to the queue from its own page.
    pub fn added(&mut self, at: Duration) {
        self.done(Label::AddedToEnd, at);
    }

    /// `busy`: the queue takes no command that names a track by its index now.
    pub fn key(&mut self, index: usize, busy: bool) -> Option<Pressed> {
        let Content::Ready { keys, .. } = &self.content else {
            return None;
        };
        let choice = keys.get(index)?.clone();
        self.press(choice, busy)
    }

    pub fn row(&mut self, index: usize, busy: bool) -> Option<Pressed> {
        let Content::Ready { rows, .. } = &self.content else {
            return None;
        };
        let choice = rows.get(index)?.clone();
        self.press(choice, busy)
    }

    fn press(&mut self, choice: Choice, busy: bool) -> Option<Pressed> {
        if busy && choice.names_an_index() {
            return None;
        }
        let act = choice.act?;
        // The keys can still be touched while the sheet slides out.
        if !std::mem::take(&mut self.open) {
            return None;
        }
        self.banner = None;
        Some(match act {
            Act::Queue(act) => Pressed::Queue(act),
            Act::List { title, command } => Pressed::List { title, command },
            Act::Run { command, done } => {
                let request = self.requests.run(&command);
                if self.runs.len() == MAX_RUNS {
                    self.runs.pop_front();
                }
                self.runs.push_back(Run {
                    ticket: request.ticket,
                    done,
                    plays: command.next_window.as_deref() == Some("nowPlaying"),
                    changes: matches!(
                        command.next_window.as_deref(),
                        Some("parent" | "grandparent")
                    ),
                    edits: command.changes_the_queue(),
                    from: self.from,
                });
                Pressed::Run(request)
            }
        })
    }

    /// The command queue is full: `request` gets no answer.
    pub fn refused(&mut self, request: &LmsRequest, at: Duration) {
        self.requests.refused(request);
        let before = self.runs.len();
        self.runs.retain(|r| r.ticket != request.ticket);
        if self.runs.len() < before {
            self.failed(&LmsFailure::Busy, at);
        } else {
            self.menu_failed(LmsFailure::Busy);
        }
    }

    fn menu_failed(&mut self, why: LmsFailure) {
        if self.known.is_some() {
            self.more = More::Failed(why);
        } else {
            self.content = Content::Failed(why);
        }
    }

    /// The known actions stay as they are: LMS gives them again, maybe for a place the item no
    /// longer has.
    fn add_entries(&mut self, menu: &ItemMenu) {
        let Some(known) = &mut self.known else {
            self.content = ready(self.lang, menu, &self.offer);
            return;
        };
        let entries = menu.entries.iter();
        known.entries = entries
            .filter(|e| !e.command.names_an_index())
            .cloned()
            .collect();
        self.more = More::None;
        self.draw();
    }

    pub fn answer(&mut self, answer: &LmsAnswer, at: Duration) -> Answered {
        match self.requests.answer(answer) {
            None => Answered::Nothing,
            Some(ItemMenuAnswer::Menu(result)) => {
                match result {
                    Ok(menu) => self.add_entries(menu),
                    Err(why) => self.menu_failed(why.into_owned()),
                }
                Answered::Sheet
            }
            Some(ItemMenuAnswer::Ran(result)) => {
                let run = self
                    .runs
                    .iter()
                    .position(|r| r.ticket == answer.ticket)
                    .and_then(|i| self.runs.remove(i));
                if let Err(why) = result {
                    self.failed(why, at);
                    return Answered::Banner;
                }
                let done = run.as_ref().and_then(|r| r.done);
                if let Some(title) = done {
                    self.done(title, at);
                }
                if let Some(run) = run.as_ref().filter(|r| r.plays) {
                    Answered::Plays { from: run.from }
                } else if run.is_some_and(|r| r.changes) {
                    Answered::Changed
                } else if done.is_some() {
                    Answered::Banner
                } else {
                    Answered::Nothing
                }
            }
        }
    }

    fn done(&mut self, title: Label, at: Duration) {
        self.banner = Some(Banner {
            title,
            server: false,
            error: false,
            until: at + DONE_FOR,
        });
    }

    pub(crate) fn failed(&mut self, why: &LmsFailure, at: Duration) {
        self.banner = Some(Banner {
            title: match why {
                LmsFailure::NotConnected => Label::ServerUnreachable,
                LmsFailure::Expired | LmsFailure::TimedOut => Label::NoResponse,
                _ => Label::CouldntAct,
            },
            server: *why == LmsFailure::NotConnected,
            error: true,
            until: at + FAILED_FOR,
        });
    }

    pub fn banner(&self, at: Duration) -> Option<Banner> {
        self.banner.filter(|b| at < b.until)
    }

    /// How long the banner still shows.
    pub fn banner_left(&self, at: Duration) -> Option<Duration> {
        self.banner(at).map(|b| b.until - at)
    }
}

fn ready(lang: Lang, menu: &ItemMenu, offer: &Offer) -> Content {
    let drawn = |looks: &[Look]| -> Vec<Choice> {
        looks
            .iter()
            .map(|look| {
                let text = lang.label(look.label).to_owned();
                Choice::new(text, look.icon, act(menu, look, offer))
            })
            .filter(|choice| offer.dims || !choice.dim())
            .collect()
    };
    let mut rows = drawn(offer.rows);
    rows.extend(menu.entries.iter().map(entry));
    Content::Ready {
        keys: drawn(offer.keys),
        rows,
    }
}

/// What `look` does on this item, if anything: LMS leaves out what would do nothing.
fn act(menu: &ItemMenu, look: &Look, offer: &Offer) -> Option<Act> {
    match look.does {
        Does::Menu(action) => menu.known(action).map(|command| Act::Run {
            command: command.clone(),
            done: look.done,
        }),
        Does::Queue(QueueAct::Play) if menu.known(KnownAction::Play).is_none() => None,
        Does::Queue(QueueAct::PlayNext) if menu.known(KnownAction::PlayNext).is_none() => None,
        Does::Queue(QueueAct::Move) if !offer.moves => None,
        Does::Queue(act) => Some(Act::Queue(act)),
    }
}

fn entry(entry: &ItemEntry) -> Choice {
    let command = entry.command.clone();
    Choice::new(
        entry.text.clone(),
        icon(entry),
        Some(if entry.opens() {
            Act::List {
                title: entry.text.clone(),
                command,
            }
        } else {
            Act::Run {
                command,
                done: entry.saves_favorite().then_some(Label::Saved),
            }
        }),
    )
}

/// Told by the command, the text being in the language of the server. Plugins add entries of
/// any kind: most have none.
fn icon(entry: &ItemEntry) -> SheetIcon {
    if entry.saves_favorite() {
        return SheetIcon::Star;
    }
    let command = &entry.command;
    let cmd: Vec<&str> = command.cmd.iter().map(String::as_str).collect();
    let param = |name: &str| {
        command
            .params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    match cmd.as_slice() {
        ["jivefavorites" | "jiveplaylists", "delete"] => SheetIcon::Trash,
        ["browselibrary", "items"] => match param("mode") {
            Some("albums") if param("artist_id").is_some() => SheetIcon::Note,
            Some("albums") if param("year").is_some() => SheetIcon::Clock,
            Some("tracks") if param("album_id").is_some() => SheetIcon::Disc,
            _ if param("genre_id").is_some() => SheetIcon::Folder,
            _ => SheetIcon::None,
        },
        ["trackinfo", "items"] => SheetIcon::Search,
        _ => SheetIcon::None,
    }
}

#[cfg(test)]
mod tests;
