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

/// How an action known by its command is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub action: KnownAction,
    pub label: Label,
    pub icon: SheetIcon,
    /// Said in the banner once it worked.
    pub done: Option<Label>,
}

/// The actions of one kind of item: `keys` as big keys, `rows` before the entries of LMS.
/// One that LMS leaves out is not drawn.
#[derive(Clone, Copy, Debug)]
pub struct Offer {
    pub keys: &'static [Look],
    pub rows: &'static [Look],
}

const PLAY_NEXT: Look = Look {
    action: KnownAction::PlayNext,
    label: Label::PlayNext,
    icon: SheetIcon::Next,
    done: Some(Label::PlaysNext),
};

/// An item of the library, a favourite or a radio.
pub const LIBRARY: Offer = Offer {
    keys: &[
        Look {
            action: KnownAction::Play,
            label: Label::PlayNow,
            icon: SheetIcon::Play,
            done: None,
        },
        PLAY_NEXT,
        Look {
            action: KnownAction::AddToEnd,
            label: Label::AddToEnd,
            icon: SheetIcon::Add,
            done: Some(Label::AddedToEnd),
        },
    ],
    rows: &[],
};

/// A track of the queue.
pub const QUEUED: Offer = Offer {
    keys: &[
        Look {
            action: KnownAction::Play,
            label: Label::PlayTrack,
            icon: SheetIcon::Play,
            done: None,
        },
        PLAY_NEXT,
    ],
    rows: &[Look {
        action: KnownAction::Remove,
        label: Label::Remove,
        icon: SheetIcon::Trash,
        done: None,
    }],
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
}

/// A key or a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub text: String,
    pub icon: SheetIcon,
    act: Act,
}

impl Choice {
    pub fn opens(&self) -> bool {
        matches!(self.act, Act::List { .. })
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

/// What a key or a row asks for, once the sheet is closed.
#[derive(Debug, PartialEq)]
pub enum Pressed {
    Run(LmsRequest),
    List { title: String, command: MenuCommand },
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
    from: Option<u64>,
}

pub struct Sheet {
    lang: Lang,
    open: bool,
    of: Option<MenuOf>,
    from: Option<u64>,
    offer: Offer,
    content: Content,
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

    /// Asks for the menu; the sheet waits for it.
    pub fn open(&mut self, of: MenuOf, offer: Offer) -> LmsRequest {
        self.open = true;
        self.banner = None;
        self.of = Some(of.clone());
        self.offer = offer;
        self.content = Content::Waiting;
        self.requests.open(of)
    }

    /// Asks again for a menu that failed.
    pub fn retry(&mut self) -> Option<LmsRequest> {
        if !self.open || !matches!(self.content, Content::Failed(_)) {
            return None;
        }
        let of = self.of.clone()?;
        Some(self.open(of, self.offer))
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

    pub fn key(&mut self, index: usize) -> Option<Pressed> {
        let Content::Ready { keys, .. } = &self.content else {
            return None;
        };
        let choice = keys.get(index)?.clone();
        self.press(choice)
    }

    pub fn row(&mut self, index: usize) -> Option<Pressed> {
        let Content::Ready { rows, .. } = &self.content else {
            return None;
        };
        let choice = rows.get(index)?.clone();
        self.press(choice)
    }

    fn press(&mut self, choice: Choice) -> Option<Pressed> {
        // The keys can still be touched while the sheet slides out.
        if !std::mem::take(&mut self.open) {
            return None;
        }
        self.banner = None;
        Some(match choice.act {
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
            self.content = Content::Failed(LmsFailure::Busy);
        }
    }

    pub fn answer(&mut self, answer: &LmsAnswer, at: Duration) -> Answered {
        match self.requests.answer(answer) {
            None => Answered::Nothing,
            Some(ItemMenuAnswer::Menu(result)) => {
                self.content = match result {
                    Ok(menu) => ready(self.lang, menu, &self.offer),
                    Err(why) => Content::Failed(why.into_owned()),
                };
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
                    self.banner = Some(Banner {
                        title,
                        server: false,
                        error: false,
                        until: at + DONE_FOR,
                    });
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

    fn failed(&mut self, why: &LmsFailure, at: Duration) {
        self.banner = Some(Banner {
            title: match why {
                LmsFailure::NotConnected => Label::ServerUnreachable,
                // LMS may have performed it all the same.
                LmsFailure::Expired => Label::NoResponse,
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
            .filter_map(|look| {
                Some(Choice {
                    text: lang.label(look.label).to_owned(),
                    icon: look.icon,
                    act: Act::Run {
                        command: menu.known(look.action)?.clone(),
                        done: look.done,
                    },
                })
            })
            .collect()
    };
    let mut rows = drawn(offer.rows);
    rows.extend(menu.entries.iter().map(entry));
    Content::Ready {
        keys: drawn(offer.keys),
        rows,
    }
}

fn entry(entry: &ItemEntry) -> Choice {
    let command = entry.command.clone();
    Choice {
        text: entry.text.clone(),
        icon: icon(entry),
        act: if entry.opens() {
            Act::List {
                title: entry.text.clone(),
                command,
            }
        } else {
            Act::Run {
                command,
                done: entry.saves_favorite().then_some(Label::Saved),
            }
        },
    }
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
