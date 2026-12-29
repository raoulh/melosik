//! The menu of an item over the page it was opened from, its request answered from fixed menus.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{
    ActionKind, ItemEntry, ItemMenu, KnownAction, LmsAnswer, LmsFailure, LmsReply, MenuCommand,
    MenuPage, UiCommand,
};
use slint::{Model as _, ModelRc, VecModel};

use super::browse::{Covers, Sink, albums, command, settle};
use crate::browse_screen::{BrowseScreen, wire_browse};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::sheet_screen::{SheetScreen, wire_sheet};
use crate::text::Lang;
use crate::view::Model;
use crate::{AppWindow, Page, SheetChoice};

/// The item whose menu is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Row,
    Tile,
    /// An album whose row gives its three actions.
    Known,
    /// The track that plays: it can be removed, and has none of the three keys.
    Playing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Waiting,
    /// Still not answered when the server is said slow.
    Slow,
    NoServer,
    /// An answer without an entry.
    Empty,
    /// The three keys and one entry.
    Short,
    /// More entries than the screen holds.
    Many,
    /// The same, scrolled as far as it goes.
    ManyEnd,
    /// "Add to End" done.
    Added,
    /// "Add to End" refused.
    Refused,
    /// As it opens, with "More…".
    Offered,
    /// "More…" touched, not answered yet.
    MoreWaiting,
    MoreSlow,
    /// "More…" not answered in time.
    MoreFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetScene {
    pub of: Of,
    pub state: State,
    pub lang: Lang,
    /// The labels 30 % longer, in English.
    pub long_labels: bool,
}

impl SheetScene {
    pub fn new(state: State) -> Self {
        Self {
            of: Of::Row,
            state,
            lang: Lang::En,
            long_labels: false,
        }
    }
}

fn menu(scene: SheetScene) -> ItemMenu {
    let run = || command("playlistcontrol", false);
    let known = vec![
        (KnownAction::Play, run()),
        (KnownAction::PlayNext, run()),
        (KnownAction::AddToEnd, run()),
    ];
    let commands = [
        command("favorites add", false),
        library(&[("mode", "albums"), ("artist_id", "2")]),
        library(&[("mode", "tracks"), ("album_id", "4")]),
        library(&[("mode", "artists"), ("genre_id", "9")]),
        library(&[("mode", "albums"), ("year", "1998")]),
        command("youtube items", true),
        command("trackinfo items", true),
    ];
    // LMS words its entries in the language of the player.
    let texts: &[&str] = match scene.lang {
        Lang::En => &[
            "Save to Favorites",
            "Artist: Massive Attack",
            "Album: Mezzanine",
            "Genre: Trip-Hop",
            "Year: 1998",
            "On YouTube",
            "More Info",
        ],
        Lang::Fr => &[
            "Enregistrer dans les favoris",
            "Artiste : Massive Attack",
            "Album : Mezzanine",
            "Genre : Trip-hop",
            "Année : 1998",
            "Sur YouTube",
            "Plus d’infos",
        ],
    };
    let shown = match scene.state {
        State::Many | State::ManyEnd => texts.len(),
        _ => 1,
    };
    let entries = texts[..shown]
        .iter()
        .zip(commands)
        .map(|(text, command)| ItemEntry {
            text: (*text).to_owned(),
            command,
        });
    ItemMenu {
        title: None,
        known,
        entries: entries.collect::<Vec<_>>(),
    }
}

/// Albums with the actions the server gives a row that can be played.
fn playable(start: u32) -> MenuPage {
    let mut page = albums(start, 40, false);
    for item in &mut page.items {
        let run = |(kind, cmd): (_, &str)| {
            let mut run = command("playlistcontrol", false);
            run.params = vec![("cmd".to_owned(), cmd.to_owned())];
            (kind, run)
        };
        let kinds = [
            (ActionKind::Play, "load"),
            (ActionKind::Insert, "insert"),
            (ActionKind::Add, "add"),
        ];
        item.actions.extend(kinds.map(run));
    }
    page
}

pub(super) fn library(params: &[(&str, &str)]) -> MenuCommand {
    MenuCommand {
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        ..command("browselibrary items", true)
    }
}

pub(super) fn lengthened(choices: ModelRc<SheetChoice>, texts: &[&str]) -> ModelRc<SheetChoice> {
    let long: Vec<SheetChoice> = choices
        .iter()
        .zip(texts)
        .map(|(choice, text)| SheetChoice {
            text: (*text).into(),
            ..choice
        })
        .collect();
    ModelRc::new(VecModel::from(long))
}

fn lengthen(ui: &AppWindow) {
    ui.set_sheet_keys(lengthened(
        ui.get_sheet_keys(),
        &[
            "Play right now",
            "Play right after this one",
            "Add to the end",
        ],
    ));
    ui.set_sheet_rows(lengthened(
        ui.get_sheet_rows(),
        &["Save this album to the favorites of the living room player"],
    ));
    let mut data = ui.get_sheet();
    data.title = "Armada Music Year Mix 2024 (Deluxe Extended Edition)".into();
    data.subtitle = "Afro Medusa, Armin van Buuren and Friends".into();
    if !data.state_title.is_empty() {
        data.state_title = "The music server does not answer any more at this address".into();
        data.action = "Try once more".into();
    }
    ui.set_sheet(data);
    let mut toast = ui.get_toast();
    toast.title = "Added to the end of the queue".into();
    ui.set_toast(toast);
}

/// Opens the sheet on a window already showing the page of its item.
pub fn show(ui: &AppWindow, scene: SheetScene, model: &Model) {
    let sink = Rc::new(Sink::default());
    let covers = Rc::new(Covers { missing: None });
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
    let screens = crate::wire_pages(ui, browse, queue).with_sheet(sheet.clone());
    // The window tells a change of page at its next turn, and that closes a sheet already open.
    crate::render::advance_clock(Duration::ZERO);
    if scene.of == Of::Playing {
        ui.invoke_now_menu();
    } else {
        ui.invoke_page_shown(Page::Browse);
        settle(&screens, ui, &sink, &|_| None);
        ui.invoke_browse_open_home(0);
        ui.invoke_browse_open(0);
        settle(&screens, ui, &sink, &|start| {
            Some(Ok(match scene.of {
                Of::Known => playable(start),
                _ => albums(start, 40, false),
            }))
        });
        if ui.get_browse_data().grid != (scene.of == Of::Tile) {
            ui.invoke_browse_toggle();
        }
        ui.invoke_browse_scrolled(0, 24);
        ui.invoke_browse_item_menu(1);
    }
    let answer = |result: Result<LmsReply, LmsFailure>| {
        let last = sink.sent.borrow().last().cloned();
        if let Some(UiCommand::Lms(request)) = last {
            let ticket = request.ticket;
            screens.answer(ui, LmsAnswer { ticket, result });
        }
    };
    // An answer waits for the sheet to be up.
    ui.get_sheet_rise();
    crate::render::advance_clock(Duration::from_secs(1));
    if matches!(scene.of, Of::Known | Of::Playing) && scene.state != State::Offered {
        ui.invoke_sheet_more();
    }
    match scene.state {
        State::Offered => {}
        // A capture settles for longer than the wait before the server is said slow.
        State::Waiting | State::MoreWaiting => ui.on_sheet_slow(|| {}),
        State::Slow | State::MoreSlow => ui.invoke_sheet_slow(),
        State::MoreFailed => answer(Err(LmsFailure::TimedOut)),
        State::NoServer => answer(Err(LmsFailure::NotConnected)),
        State::Empty => answer(Ok(LmsReply::ItemMenu(ItemMenu::default()))),
        _ => answer(Ok(LmsReply::ItemMenu(menu(scene)))),
    }
    match scene.state {
        // Over the rows: at the right of a wide sheet, else in a square that may be centered.
        State::ManyEnd => {
            let across = if ui.get_wide() { 0.75 } else { 0.5 };
            super::scroll_to_end_at(ui, across, 0.8);
        }
        State::Added => {
            ui.invoke_sheet_key(2);
            answer(Ok(LmsReply::Done));
        }
        State::Refused => {
            ui.invoke_sheet_key(2);
            answer(Err(LmsFailure::Failed("playlist locked".into())));
        }
        _ => {}
    }
    if scene.long_labels {
        lengthen(ui);
        // Its clock stands still here: once due, it would write the text of the app again.
        sheet.borrow().hide.stop();
    }
}
