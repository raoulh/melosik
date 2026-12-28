//! Browse states reached through the screen itself, its requests answered from fixed menus.

use std::cell::RefCell;
use std::rc::Rc;

use melosik_core::{
    ActionKind, Busy, CommandSink, CoverRef, LmsAction, LmsAnswer, LmsFailure, LmsReply, MENU_PAGE,
    MenuCommand, MenuInput, MenuItem, MenuPage, UiCommand, UiUpdate,
};
use slint::{Model as _, ModelRc, VecModel};

use super::Art;
use crate::browse_screen::{BrowseScreen, Thumbnails, wire_browse};
use crate::covers::Arrived;
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::text::Lang;
use crate::{AppWindow, BrowseHome, Page};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Home,
    /// Home with labels 30 % longer, the first one long enough to elide.
    HomeLong,
    Albums,
    AlbumsLong,
    /// Albums whose page is not answered yet.
    Loading,
    /// Still not answered when the server is said slow.
    Slow,
    EmptyFavorites,
    /// No server answers.
    ServerError,
    /// A server answered and refused the page.
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowseScene {
    pub level: Level,
    pub lang: Lang,
    pub grid: bool,
    pub network_down: bool,
    /// The list scrolled as far as it goes, once everything else is shown.
    pub to_end: bool,
    /// The banner and loading texts 30 % longer, in English.
    pub long_labels: bool,
}

impl BrowseScene {
    pub fn new(level: Level) -> Self {
        Self {
            level,
            lang: Lang::En,
            grid: false,
            network_down: false,
            to_end: false,
            long_labels: false,
        }
    }
}

#[derive(Default)]
pub(super) struct Sink {
    pub(super) sent: RefCell<Vec<UiCommand>>,
}

impl CommandSink for Sink {
    fn send(&self, cmd: UiCommand) -> Result<(), Busy> {
        self.sent.borrow_mut().push(cmd);
        Ok(())
    }
}

/// Every cover is ready at once, but `missing`.
pub(super) struct Covers {
    pub(super) missing: Option<CoverRef>,
}

impl Thumbnails for Covers {
    fn want(&self, covers: Vec<(CoverRef, u32)>) -> Vec<Arrived> {
        let art = [Art::Warm, Art::Light, Art::Dark];
        covers
            .into_iter()
            .filter(|(c, _)| Some(c) != self.missing.as_ref())
            .enumerate()
            .map(|(i, (c, side))| (c, side, art[i % art.len()].thumb(side)))
            .collect()
    }
}

pub(super) fn command(cmd: &str, paged: bool) -> MenuCommand {
    MenuCommand {
        cmd: cmd.split(' ').map(String::from).collect(),
        params: Vec::new(),
        paged,
        next_window: None,
    }
}

pub(super) fn entry(id: &str, text: &str, node: &str, go: Option<&str>) -> MenuItem {
    MenuItem {
        id: Some(id.to_owned()),
        text: text.to_owned(),
        node: Some(node.to_owned()),
        actions: go
            .map(|cmd| (ActionKind::Go, command(cmd, true)))
            .into_iter()
            .collect(),
        ..MenuItem::default()
    }
}

pub(super) fn root() -> MenuPage {
    let items = vec![
        MenuItem {
            is_node: true,
            ..entry("myMusic", "My Music", "home", None)
        },
        entry(
            "myMusicAlbums",
            "Albums",
            "myMusic",
            Some("browselibrary items"),
        ),
        entry("radios", "Radios", "home", Some("radios")),
        entry("favorites", "Favorites", "home", Some("favorites items")),
        MenuItem {
            input: Some(MenuInput::default()),
            ..entry("globalSearch", "Search", "home", Some("globalsearch items"))
        },
    ];
    MenuPage {
        title: None,
        offset: 0,
        total: items.len() as u32,
        items,
    }
}

const ALBUMS: [(&str, &str); 8] = [
    ("Mezzanine", "Massive Attack"),
    ("Dummy", "Portishead"),
    ("Moon Safari", "Air"),
    ("Blue Lines", "Massive Attack"),
    ("Maxinquaye", "Tricky"),
    ("Protection", "Massive Attack"),
    ("Talkie Walkie", "Air"),
    ("Third", "Portishead"),
];

const LONG_ALBUMS: [(&str, &str); 4] = [
    (
        "Armada Music Year Mix 2024 (Deluxe Extended Edition)",
        "Afro Medusa, Armin van Buuren and Friends",
    ),
    (
        "Live at the Royal Albert Hall, Remastered",
        "The Cinematic Orchestra with the London Metropolitan Orchestra",
    ),
    ("Ágætis byrjun", "Sigur Rós"),
    ("Музыка для фильма, полная версия", "Оркестр кинематографии"),
];

pub(super) fn albums(offset: u32, total: u32, long: bool) -> MenuPage {
    let items = (offset..total.min(offset + MENU_PAGE))
        .map(|i| {
            let (title, artist) = if long {
                LONG_ALBUMS[i as usize % LONG_ALBUMS.len()]
            } else {
                ALBUMS[i as usize % ALBUMS.len()]
            };
            MenuItem {
                text: format!("{title}\n{artist}"),
                icon: Some(CoverRef::Artwork(i.to_string())),
                actions: vec![
                    (ActionKind::Go, command("browselibrary items", true)),
                    (ActionKind::More, command("albuminfo items", true)),
                ],
                ..MenuItem::default()
            }
        })
        .collect();
    MenuPage {
        title: None,
        offset,
        total,
        items,
    }
}

/// Answers each request until the screen asks nothing more; `level` answers a level page,
/// None leaves it unanswered.
pub(super) fn settle(
    screens: &crate::Screens,
    ui: &AppWindow,
    sink: &Sink,
    level: &dyn Fn(u32) -> Option<Result<MenuPage, LmsFailure>>,
) {
    reply(screens, ui, sink, &|action| {
        let result = match action {
            LmsAction::RootMenu { .. } => Ok(root()),
            LmsAction::Menu { command, start, .. } if command.cmd[0] == "favorites" => {
                Ok(MenuPage {
                    offset: *start,
                    ..albums(0, 0, false)
                })
            }
            LmsAction::Menu { start, .. } => level(*start)?,
            _ => return None,
        };
        Some(result.map(LmsReply::Menu))
    });
}

/// Answers each request with what `result` gives, until the screen asks nothing more.
pub(super) fn reply(
    screens: &crate::Screens,
    ui: &AppWindow,
    sink: &Sink,
    result: &dyn Fn(&LmsAction) -> Option<Result<LmsReply, LmsFailure>>,
) {
    let mut done = 0;
    while sink.sent.borrow().len() > done {
        let cmd = sink.sent.borrow()[done].clone();
        done += 1;
        let UiCommand::Lms(request) = &cmd else {
            continue;
        };
        let Some(result) = result(&request.action) else {
            continue;
        };
        let answer = LmsAnswer {
            ticket: request.ticket,
            result,
        };
        screens.answer(ui, answer);
    }
}

fn long_home(ui: &AppWindow) {
    let long = [
        (
            "Music library of the living room server and the NAS",
            "Artists, albums, genres, years, composers and playlists",
        ),
        ("Internet radios", "Stations and podcasts"),
        ("Saved favorites", "No items saved yet"),
        ("Search the server", ""),
    ];
    let home: Vec<BrowseHome> = ui
        .get_browse_home()
        .iter()
        .zip(long)
        .map(|(h, (title, subtitle))| BrowseHome {
            title: title.into(),
            subtitle: if h.subtitle.is_empty() {
                h.subtitle
            } else {
                subtitle.into()
            },
            ..h
        })
        .collect();
    ui.set_browse_home(ModelRc::new(VecModel::from(home)));
}

/// Drives a fresh Browse screen to `scene` on a window already showing the Browse page.
pub fn show(ui: &AppWindow, scene: BrowseScene) {
    let sink = Rc::new(Sink::default());
    let long = scene.level == Level::AlbumsLong;
    let covers = Rc::new(Covers {
        missing: long.then(|| CoverRef::Artwork("1".into())),
    });
    let screen = wire_browse(
        ui,
        BrowseScreen::new(scene.lang, sink.clone(), Some(covers)),
    );
    let queue = wire_queue(ui, QueueScreen::new(scene.lang, sink.clone(), None));
    let screens = crate::wire_pages(ui, screen.clone(), queue);
    ui.invoke_page_shown(Page::Browse);
    screen
        .borrow_mut()
        .set_server(ui, scene.lang.unreachable_host("lms.local", 5));
    settle(&screens, ui, &sink, &|_| None);
    let total = if long { 4 } else { 40 };
    let level = |start| match scene.level {
        Level::Loading | Level::Slow => None,
        Level::ServerError => Some(Err(LmsFailure::NotConnected)),
        Level::Refused => Some(Err(LmsFailure::Failed("table locked".into()))),
        _ => Some(Ok(albums(start, total, long))),
    };
    match scene.level {
        Level::Home => {}
        Level::HomeLong => long_home(ui),
        Level::EmptyFavorites => {
            ui.invoke_browse_open_home(2);
            settle(&screens, ui, &sink, &level);
        }
        Level::Albums
        | Level::AlbumsLong
        | Level::Loading
        | Level::Slow
        | Level::ServerError
        | Level::Refused => {
            ui.invoke_browse_open_home(0);
            ui.invoke_browse_open(0);
            settle(&screens, ui, &sink, &level);
        }
    }
    if ui.get_browse_data().can_toggle && ui.get_browse_data().grid != scene.grid {
        ui.invoke_browse_toggle();
    }
    ui.invoke_browse_scrolled(0, 24);
    match scene.level {
        Level::Slow => ui.invoke_browse_slow(),
        // A capture settles for longer than the wait before the server is said slow.
        Level::Loading => ui.on_browse_slow(|| {}),
        _ => {}
    }
    if scene.network_down {
        screen.borrow_mut().apply(ui, &UiUpdate::Network(false));
    }
    // Before the longer strings, which the screen overwrites when it learns of the scroll.
    if scene.to_end {
        super::scroll_to_end(ui, 0.5);
    }
    if ui.get_browse_data().can_toggle && (long || scene.long_labels) {
        let mut data = ui.get_browse_data();
        data.title = "Recently added albums of the whole library".into();
        ui.set_browse_data(data);
    }
    if scene.long_labels {
        let mut data = ui.get_browse_data();
        data.state_sub = "Loading the list…".into();
        data.banner_title = "No network found".into();
        data.banner_sub = "Wi-Fi connection lost · the list stays on display".into();
        ui.set_browse_data(data);
    }
}
