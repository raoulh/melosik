//! The LMS server page, and what the other pages say of a player that found no server.

use std::time::{Duration, Instant};

use melosik_core::{
    ConnectionState, ListedServer, NextSearch, ServerAddress, ServerCommand, ServerOutcome,
    ServerView, UiCommand,
};
use slint::{ModelRc, VecModel};

use super::Model;
use crate::keyboard::{FieldKind, Keyboard, address};
use crate::text::Label;
use crate::{ServerData, ServerIcon, ServerRow, ServerRowKind, ServerStage};

/// How long the list says which server was just joined.
pub const CONNECTED: Duration = Duration::from_secs(4);

/// The server of an attempt.
#[derive(Clone, Debug, PartialEq)]
struct Tried {
    address: ServerAddress,
    /// As typed: what "Edit the address" opens the keyboard on.
    text: String,
}

/// Where the keyboard goes back to when it is closed.
#[derive(Clone, Debug)]
enum Opener {
    Clock,
    List,
    Failed(Tried),
}

#[derive(Clone, Debug)]
enum Stage {
    List,
    /// The automatic search was asked for and found nothing.
    Missing,
    Typing {
        keyboard: Keyboard,
        from: Opener,
    },
    Trying {
        attempt: u32,
        /// None for the automatic search.
        tried: Option<Tried>,
    },
    Failed(Tried),
    /// The server was given at start-up.
    Fixed,
}

/// The next search, on the clock of the model.
#[derive(Clone, Copy, Debug)]
enum Next {
    Running,
    At(Duration),
}

#[derive(Clone, Debug, Default)]
pub(super) struct ServerState {
    /// None while the page is closed.
    stage: Option<Stage>,
    attempt: u32,
    view: ServerView,
    missing: Option<Next>,
    /// The server just joined, and until when to say so.
    connected: Option<(String, Duration)>,
    /// The next opening goes straight to the address.
    entry: bool,
}

impl ServerState {
    pub(super) fn typing(&self) -> Option<&Keyboard> {
        match &self.stage {
            Some(Stage::Typing { keyboard, .. }) => Some(keyboard),
            _ => None,
        }
    }

    pub(super) fn typing_mut(&mut self) -> Option<&mut Keyboard> {
        match &mut self.stage {
            Some(Stage::Typing { keyboard, .. }) => Some(keyboard),
            _ => None,
        }
    }

    pub(super) fn apply(&mut self, view: &ServerView, at: Duration) {
        self.view = view.clone();
        self.missing = view.missing.map(|next| match next {
            NextSearch::Running => Next::Running,
            NextSearch::At(when) => Next::At(at + when.saturating_duration_since(Instant::now())),
        });
        let Some(Stage::Trying { attempt, tried }) = &self.stage else {
            return;
        };
        // The outcome of an attempt given up stays in the view until the next one.
        let Some((_, outcome)) = view.outcome.as_ref().filter(|(of, _)| of == attempt) else {
            return;
        };
        self.stage = Some(match (outcome, tried) {
            (ServerOutcome::Connected(name), _) => {
                self.connected = Some((name.clone(), at + CONNECTED));
                Stage::List
            }
            (ServerOutcome::NotAnswering, Some(tried)) => Stage::Failed(tried.clone()),
            (ServerOutcome::NotAnswering | ServerOutcome::NotFound, _) => Stage::Missing,
        });
    }

    fn type_address(&mut self, text: &str, from: Opener) {
        self.stage = Some(Stage::Typing {
            keyboard: Keyboard::new(FieldKind::Address, text),
            from,
        });
    }

    fn attempt(&mut self, tried: Option<Tried>) -> UiCommand {
        self.attempt = self.attempt.wrapping_add(1);
        self.connected = None;
        let server = tried.as_ref().map(|t| t.address.clone());
        self.stage = Some(Stage::Trying {
            attempt: self.attempt,
            tried,
        });
        UiCommand::Server(ServerCommand::Choose {
            attempt: self.attempt,
            server,
        })
    }

    fn search(&mut self) -> UiCommand {
        // Said before the answer of the io thread, or the list would open on "No server found".
        self.view.searching = true;
        UiCommand::Server(ServerCommand::Search)
    }

    fn cancel(&mut self) -> UiCommand {
        self.stage = Some(Stage::List);
        UiCommand::Server(ServerCommand::Cancel)
    }

    /// The servers of the list: those found, and the one in use when the search missed it.
    fn listed(&self) -> Vec<ListedServer> {
        let mut servers = self.view.found.clone();
        if let Some(chosen) = &self.view.chosen
            && !servers.iter().any(|s| s.address == *chosen)
        {
            let joined = self.view.joined.as_ref().filter(|j| j.address == *chosen);
            servers.insert(
                0,
                ListedServer {
                    name: joined.map(|j| j.name.clone()).unwrap_or_default(),
                    address: chosen.clone(),
                },
            );
        }
        servers
    }

    /// Nothing to list: the page says whether a search runs or found nothing.
    fn empty(&self) -> bool {
        let ServerView {
            chosen,
            joined,
            found,
            ..
        } = &self.view;
        chosen.is_none() && joined.is_none() && found.is_empty()
    }
}

/// The address as the keyboard takes it.
fn typed(address: &ServerAddress) -> String {
    let ServerAddress { host, port } = address;
    if *port == address::DEFAULT_PORT {
        host.clone()
    } else {
        format!("{host}:{port}")
    }
}

impl Model {
    /// The player has no server and found none: the seconds before the next search, or none
    /// while one runs.
    pub(super) fn no_server(&self, at: Duration) -> Option<Option<u64>> {
        let next = self.server.missing?;
        if self.unreachable || matches!(self.connection, ConnectionState::Connected { .. }) {
            return None;
        }
        Some(match next {
            Next::At(when) if when > at => Some((when - at).as_millis().div_ceil(1000) as u64),
            Next::At(_) | Next::Running => None,
        })
    }

    /// Whether the player found no server, for the key of the Now Playing panel.
    pub fn server_missing(&self) -> bool {
        self.no_server(Duration::ZERO).is_some()
    }

    pub(super) fn server_apply(&mut self, view: &ServerView, at: Duration) {
        self.server.apply(view, at);
        let shown = view.joined.as_ref().map(|j| &j.address);
        if let Some(address) = view.chosen.as_ref().or(shown) {
            self.server_host.clone_from(&address.host);
        }
    }

    /// The next opening of the page is for its address entry.
    pub fn server_entry(&mut self) {
        self.server.entry = true;
    }

    /// The page was opened: the search that fills its list.
    pub fn server_open(&mut self) -> Option<UiCommand> {
        let entry = std::mem::take(&mut self.server.entry);
        self.server.connected = None;
        if self.settings.server_locked {
            self.server.stage = Some(Stage::Fixed);
            return None;
        }
        if entry {
            self.server.type_address("", Opener::Clock);
        } else {
            self.server.stage = Some(Stage::List);
        }
        Some(self.server.search())
    }

    /// The page was left: an attempt under way is given up.
    pub fn server_leave(&mut self) -> Option<UiCommand> {
        let left = self.server.stage.take();
        matches!(left, Some(Stage::Trying { .. }))
            .then_some(UiCommand::Server(ServerCommand::Cancel))
    }

    /// The row at `index` of the list.
    pub fn server_pick(&mut self, index: usize) -> Option<UiCommand> {
        let connected = matches!(self.connection, ConnectionState::Connected { .. });
        let state = &mut self.server;
        if !matches!(state.stage, Some(Stage::List)) {
            return None;
        }
        let servers = state.listed();
        let Some(index) = index.checked_sub(1) else {
            let kept = state.view.chosen.is_none() && state.view.joined.is_some();
            return (!(kept && connected)).then(|| state.attempt(None));
        };
        let Some(server) = servers.get(index) else {
            state.type_address("", Opener::List);
            return None;
        };
        let address = server.address.clone();
        if connected && state.view.chosen.as_ref() == Some(&address) {
            return None;
        }
        let text = typed(&address);
        Some(state.attempt(Some(Tried { address, text })))
    }

    /// The first button of a page without a list.
    pub fn server_main(&mut self) -> Option<UiCommand> {
        let state = &mut self.server;
        match state.stage.clone()? {
            Stage::Failed(tried) => {
                state.type_address(&tried.text.clone(), Opener::Failed(tried));
                None
            }
            Stage::Missing => Some(state.attempt(None)),
            Stage::List => Some(state.search()),
            Stage::Typing { .. } | Stage::Trying { .. } | Stage::Fixed => None,
        }
    }

    /// The second button of a page without a list.
    pub fn server_other(&mut self) -> Option<UiCommand> {
        let state = &mut self.server;
        match state.stage.as_ref()? {
            Stage::Trying { .. } => Some(state.cancel()),
            Stage::Failed(_) if state.view.chosen.is_none() && state.view.joined.is_some() => {
                state.stage = Some(Stage::List);
                None
            }
            Stage::Failed(_) => Some(state.attempt(None)),
            Stage::Missing | Stage::List => {
                state.type_address("", Opener::List);
                None
            }
            Stage::Typing { .. } | Stage::Fixed => None,
        }
    }

    /// Back, or the close key of the keyboard: whether the page itself is left, and what to
    /// tell the io thread.
    pub fn server_back(&mut self) -> (bool, Option<UiCommand>) {
        let state = &mut self.server;
        let back = match &state.stage {
            Some(Stage::Trying { .. }) => return (false, Some(state.cancel())),
            Some(Stage::Typing { from, .. }) => match from.clone() {
                Opener::Clock => return (true, None),
                Opener::List => Stage::List,
                Opener::Failed(tried) => Stage::Failed(tried),
            },
            Some(Stage::Failed(_) | Stage::Missing) => Stage::List,
            Some(Stage::List | Stage::Fixed) | None => return (true, None),
        };
        state.stage = Some(back);
        (false, None)
    }

    /// The address the keyboard sends, which it has checked.
    pub(super) fn server_send(&mut self, text: String) -> Option<UiCommand> {
        let address = address::parse(&text).ok()?;
        Some(self.server.attempt(Some(Tried { address, text })))
    }

    /// The queue to the io thread was full.
    pub fn server_refused(&mut self) {
        let state = &mut self.server;
        state.view.searching = false;
        if let Some(Stage::Trying { tried, .. }) = &state.stage {
            state.stage = Some(match tried {
                Some(tried) => Stage::Failed(tried.clone()),
                None => Stage::Missing,
            });
        }
    }

    /// When the list stops saying "Connected to".
    pub fn server_hide_at(&self, at: Duration) -> Option<Duration> {
        let end = self.server.connected.as_ref()?.1;
        (end > at).then_some(end)
    }

    pub fn server_view(&self, at: Duration) -> ServerData {
        let lang = self.lang;
        let label = |l| lang.label(l).into();
        let state = &self.server;
        let page = ServerData {
            stage: ServerStage::State,
            title: label(Label::LmsServer),
            ..Default::default()
        };
        let missing = ServerData {
            icon: ServerIcon::Cloud,
            head: label(Label::NoServer),
            text: label(Label::NoServerHint),
            main: label(Label::SearchAgain),
            other: label(Label::EnterServer),
            ..page.clone()
        };
        let searching = ServerData {
            icon: ServerIcon::Spinner,
            head: label(Label::SearchingServers),
            other: label(Label::EnterAddress),
            ..page.clone()
        };
        match &state.stage {
            None | Some(Stage::Typing { .. }) => ServerData::default(),
            Some(Stage::List) if state.empty() && state.view.searching => searching,
            Some(Stage::List) if state.empty() => missing,
            Some(Stage::Missing) => missing,
            Some(Stage::List) => ServerData {
                stage: ServerStage::List,
                rows: ModelRc::new(VecModel::from(self.server_rows())),
                toast: match &state.connected {
                    Some((name, end)) if at < *end => lang.connected_to(name).into(),
                    _ => Default::default(),
                },
                ..page
            },
            Some(Stage::Trying { tried, .. }) => ServerData {
                bare: true,
                other: label(Label::Cancel),
                head: match tried {
                    Some(tried) => lang.connecting_to(&tried.address).into(),
                    None => searching.head.clone(),
                },
                ..searching
            },
            Some(Stage::Failed(tried)) => ServerData {
                icon: ServerIcon::Warn,
                head: lang.not_answering(&tried.address).into(),
                text: label(Label::NotAnsweringHint),
                main: label(Label::EditAddress),
                other: label(Label::BackToAutomatic),
                ..page
            },
            Some(Stage::Fixed) => ServerData {
                stage: ServerStage::Fixed,
                head: match &self.settings.server {
                    Some(address) => lang.address(address).into(),
                    None => Default::default(),
                },
                text: label(Label::ServerFixedNote),
                main: label(Label::NameFixed),
                ..page
            },
        }
    }

    fn server_rows(&self) -> Vec<ServerRow> {
        let lang = self.lang;
        let ServerView { chosen, joined, .. } = &self.server.view;
        let mut rows = vec![ServerRow {
            kind: ServerRowKind::Automatic,
            label: lang.label(Label::AutomaticSearch).into(),
            sub: match joined {
                Some(j) if chosen.is_none() => lang.current_server(&j.name, &j.address.host).into(),
                _ => lang.label(Label::FindServer).into(),
            },
            on: chosen.is_none(),
        }];
        rows.extend(self.server.listed().iter().map(|server| {
            let address = lang.address(&server.address);
            let (label, sub) = if server.name.is_empty() {
                (address, String::new())
            } else {
                (server.name.clone(), address)
            };
            ServerRow {
                kind: ServerRowKind::Server,
                label: label.into(),
                sub: sub.into(),
                on: chosen.as_ref() == Some(&server.address),
            }
        }));
        rows.push(ServerRow {
            kind: ServerRowKind::Enter,
            label: lang.label(Label::EnterAddress).into(),
            ..Default::default()
        });
        rows
    }
}

#[cfg(test)]
mod tests;
