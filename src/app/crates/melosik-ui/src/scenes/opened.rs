//! An opened album, playlist or folder, reached from its row, its requests answered from fixed
//! menus.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{
    ActionKind, CoverRef, Durations, LmsAction, LmsAnswer, LmsFailure, LmsReply, MenuCommand,
    MenuItem, MenuPage, UiCommand, UiUpdate,
};

use super::browse::{Covers, Sink, command, settle};
use super::sheet::library;
use crate::browse_screen::{BrowseScreen, wire_browse};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::sheet_screen::{SheetScreen, wire_sheet};
use crate::text::Lang;
use crate::view::Model;
use crate::{AppWindow, ListAct, Page};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Album,
    /// An album LMS has no cover of.
    BareAlbum,
    Playlist,
    /// A folder of tracks.
    Folder,
    /// A folder that holds others.
    Folders,
    /// An album whose name and artist do not fit.
    LongAlbum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Rest,
    /// The name is off screen.
    Scrolled,
    /// Neither the tracks nor the cover are there yet.
    Loading,
    /// Still not there when the server is said slow.
    Slow,
    /// How long it plays is not known yet.
    Counted,
    /// "Play all" is sent, not answered.
    Waiting,
    NetworkDown,
    Added,
    /// "Add to end" refused.
    Refused,
    Empty,
    /// The list could not be read.
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenedScene {
    pub of: Of,
    pub state: State,
    pub lang: Lang,
    pub grid: bool,
    /// Each track has a menu.
    pub menus: bool,
    /// The labels 30 % longer, in English.
    pub long_labels: bool,
}

impl OpenedScene {
    pub fn new(of: Of, state: State) -> Self {
        Self {
            of,
            state,
            lang: Lang::En,
            grid: false,
            menus: false,
            long_labels: false,
        }
    }
}

const TRACKS: [&str; 13] = [
    "Angel",
    "Risingson",
    "Teardrop",
    "Inertia Creeps",
    "Exchange",
    "Dissolved Girl",
    "Man Next Door",
    "Black Milk",
    "Mezzanine",
    "Group Four",
    "(Exchange)",
    "Superpredators",
    "Reflection",
];

/// The row of the list opened, and what it plays.
fn row(of: Of) -> MenuItem {
    let (text, mode, id) = match of {
        Of::Album | Of::BareAlbum => ("Mezzanine\nMassive Attack", "tracks", ("album_id", "7")),
        Of::LongAlbum => (
            "Armada Music Year Mix 2024 (Deluxe Extended Edition)\n\
             Afro Medusa, Armin van Buuren and Friends",
            "tracks",
            ("album_id", "7"),
        ),
        Of::Playlist => ("Sunday morning", "playlistTracks", ("playlist_id", "256")),
        Of::Folder => ("Live 1998", "bmf", ("item_id", "4")),
        Of::Folders => ("Box set", "bmf", ("item_id", "5")),
    };
    let target = match of {
        Of::Folder | Of::Folders => ("folder_id", "258"),
        _ => id,
    };
    let whole = |cmd: &str| MenuCommand {
        params: [("cmd", cmd), target]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .to_vec(),
        ..command("playlistcontrol", false)
    };
    MenuItem {
        text: text.to_owned(),
        icon: matches!(of, Of::Album | Of::LongAlbum).then(|| CoverRef::Artwork("7".into())),
        actions: vec![
            (ActionKind::Go, library(&[("mode", mode), id])),
            (ActionKind::Play, whole("load")),
            (ActionKind::Add, whole("add")),
        ],
        ..MenuItem::default()
    }
}

fn tracks(of: Of, menus: bool) -> MenuPage {
    let folder = |name: &str| MenuItem {
        text: name.to_owned(),
        actions: vec![(ActionKind::Go, library(&[("mode", "bmf")]))],
        ..MenuItem::default()
    };
    let track = |name: &&str| MenuItem {
        text: match of {
            Of::Playlist => format!("{name}\nMassive Attack"),
            _ => (*name).to_owned(),
        },
        icon: (of == Of::Playlist).then(|| CoverRef::Artwork((*name).to_owned())),
        track: true,
        actions: [
            Some((ActionKind::Play, command("playlistcontrol", false))),
            menus.then(|| (ActionKind::More, command("trackinfo items", true))),
        ]
        .into_iter()
        .flatten()
        .collect(),
        ..MenuItem::default()
    };
    let items: Vec<MenuItem> = match of {
        Of::Folders => ["Disc 1", "Disc 2", "Disc 3"]
            .map(folder)
            .into_iter()
            .chain(TRACKS[..2].iter().map(track))
            .collect(),
        _ => TRACKS.iter().map(track).collect(),
    };
    page(items)
}

fn page(items: Vec<MenuItem>) -> MenuPage {
    MenuPage {
        title: None,
        offset: 0,
        total: items.len() as u32,
        items,
    }
}

/// Answers how long the list plays, if it was asked.
fn time(screens: &crate::Screens, ui: &AppWindow, sink: &Sink, of: Of) {
    let minutes = match of {
        Of::Playlist => 48,
        Of::Folder => 74,
        _ => 64,
    };
    let sent = sink.sent.borrow();
    let ticket = sent.iter().find_map(|cmd| match cmd {
        UiCommand::Lms(request) => {
            matches!(request.action, LmsAction::Durations { .. }).then_some(request.ticket)
        }
        _ => None,
    });
    drop(sent);
    let Some(ticket) = ticket else {
        return;
    };
    let known = Durations {
        total: TRACKS.len() as u32,
        read: TRACKS.len() as u32,
        sum: Some(Duration::from_secs(60 * minutes)),
    };
    let result = Ok(LmsReply::Durations(known));
    screens.answer(ui, LmsAnswer { ticket, result });
}

/// Opens the list on a window already showing the Browse page.
pub fn show(ui: &AppWindow, scene: OpenedScene, model: &Model) {
    let sink = Rc::new(Sink::default());
    let covers = Rc::new(Covers {
        missing: matches!(scene.state, State::Loading | State::Slow)
            .then(|| CoverRef::Artwork("7".into())),
    });
    let browse = wire_browse(
        ui,
        BrowseScreen::new(scene.lang, sink.clone(), Some(covers)),
    );
    let queue = wire_queue(ui, QueueScreen::new(scene.lang, sink.clone(), None));
    let sheet = wire_sheet(
        ui,
        SheetScreen::new(scene.lang, sink.clone(), || Duration::ZERO),
        browse.clone(),
        queue.clone(),
        Rc::new(RefCell::new(model.clone())),
    );
    let screens = crate::wire_pages(ui, browse.clone(), queue).with_sheet(sheet.clone());
    crate::render::advance_clock(Duration::ZERO);
    ui.invoke_page_shown(Page::Browse);
    settle(&screens, ui, &sink, &|_| None);
    ui.invoke_browse_open_home(0);
    ui.invoke_browse_open(0);
    settle(&screens, ui, &sink, &|_| {
        Some(Ok(page(vec![row(scene.of)])))
    });
    ui.invoke_browse_scrolled(0, 24);
    ui.invoke_browse_open(0);
    settle(&screens, ui, &sink, &|_| match scene.state {
        State::Loading | State::Slow => None,
        State::Empty => Some(Ok(page(vec![]))),
        State::Error => Some(Err(LmsFailure::NotConnected)),
        _ => Some(Ok(tracks(scene.of, scene.menus))),
    });
    if scene.state != State::Counted {
        time(&screens, ui, &sink, scene.of);
    }
    if ui.get_browse_data().grid != scene.grid {
        ui.invoke_browse_toggle();
    }
    ui.invoke_browse_scrolled(0, 24);
    let answer = |result: Result<LmsReply, LmsFailure>| {
        let last = sink.sent.borrow().last().cloned();
        if let Some(UiCommand::Lms(request)) = last {
            let ticket = request.ticket;
            screens.answer(ui, LmsAnswer { ticket, result });
        }
    };
    match scene.state {
        State::Rest | State::Counted | State::Empty | State::Error => {}
        // A capture settles for longer than the wait before the server is said slow.
        State::Loading => ui.on_browse_slow(|| {}),
        State::Slow => ui.invoke_browse_slow(),
        State::Scrolled => super::scroll_to_end(ui, 0.8),
        State::Waiting => ui.invoke_browse_whole(ListAct::Play),
        State::NetworkDown => browse.borrow_mut().apply(ui, &UiUpdate::Network(false)),
        State::Added => {
            ui.invoke_browse_whole(ListAct::Add);
            answer(Ok(LmsReply::Done));
        }
        State::Refused => {
            ui.invoke_browse_whole(ListAct::Add);
            answer(Err(LmsFailure::Failed("playlist locked".into())));
        }
    }
    if scene.long_labels {
        let mut head = ui.get_browse_head();
        head.kind = "Album of the music library".into();
        head.play = "Play all of the tracks".into();
        head.count = "118 of the tracks · 11 h 14 of music".into();
        ui.set_browse_head(head);
        // The page once laid out tells what it shows, and the sheet when its clock is due: each
        // would write the texts of the app again.
        ui.on_browse_scrolled(|_, _| {});
        sheet.borrow().hide.stop();
    }
}
