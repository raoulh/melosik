//! Queue states reached through the screen itself, its pages answered from a fixed playlist.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{
    CoverRef, ItemEntry, ItemMenu, Lane, LmsAction, LmsAnswer, LmsFailure, LmsReply, NowPlaying,
    PlayMode, QueuePage, QueueSaved, Repeat, Shuffle, Ticket, Track, UiCommand, UiUpdate,
};
use slint::Model as _;

use super::browse::{Covers, Sink, command};
use super::sheet::{lengthened, library};
use crate::browse_screen::{BrowseScreen, wire_browse};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::sheet_screen::{SheetScreen, wire_sheet};
use crate::text::Lang;
use crate::view::Model;
use crate::{AppWindow, Page, Screens};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tracks,
    /// The second track too long for its row.
    LongText,
    Empty,
    /// The first page not answered yet.
    Loading,
    /// Nor when the server is said slow.
    Slow,
    /// A server answered and refused the page.
    Refused,
    /// No server answers.
    ServerDown,
    NetworkDown,
    /// The list loaded, then the track touched refused.
    PlayRefused,
    /// The menu of the fourth track.
    TrackMenu,
    /// The same, while the queue changes.
    TrackMenuWaiting,
    /// The menu of the track being played, the first one.
    PlayingMenu,
    /// The menu of the only track, being played.
    OnlyMenu,
    /// The fourth track on its way to a place not chosen yet.
    Moving,
    /// The third track swiped, its key shown.
    Swiped,
    /// The menu of the whole queue.
    Menu,
    /// The queue about to be cleared.
    Clearing,
    /// The same, while the queue changes.
    ClearingWaiting,
    /// Both playback modes touched, no answer yet.
    ModesWaiting,
    /// Just saved as a playlist.
    Saved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueScene {
    pub kind: Kind,
    pub lang: Lang,
    /// The screen's own strings 30 % longer, in English.
    pub long_labels: bool,
    /// Chosen from the menu rather than pushed over Now Playing.
    pub from_menu: bool,
    /// The list scrolled as far as it goes.
    pub to_end: bool,
    /// Still sliding in over Now Playing, on what was read before the key was touched.
    pub sliding: bool,
    /// The pane of Now playing on a strip, which stays there.
    pub beside: bool,
    pub modes: (Repeat, Shuffle),
    /// How many times the queue holds the six tracks.
    pub rounds: usize,
}

impl QueueScene {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            lang: Lang::En,
            long_labels: false,
            from_menu: false,
            to_end: false,
            sliding: false,
            beside: false,
            modes: (Repeat::Off, Shuffle::Off),
            rounds: 1,
        }
    }
}

const TRACKS: [(&str, &str); 6] = [
    ("Pasilda", "Afro Medusa"),
    ("Rumours", "Fleetwood Mac"),
    ("So What", "Miles Davis"),
    ("Get Lucky", "Daft Punk"),
    ("Blue Train", "John Coltrane"),
    ("Come Together", "The Beatles"),
];

fn playlist(long: bool, rounds: usize) -> Vec<Track> {
    std::iter::repeat_n(TRACKS, rounds)
        .flatten()
        .enumerate()
        .map(|(i, (title, artist))| {
            let (title, artist) = if long && i == 1 {
                (
                    "Symphony No. 9 in D minor, Op. 125 “Ode to Joy”, IV. Finale",
                    "Berlin Philharmonic Orchestra, cond. Herbert von Karajan",
                )
            } else {
                (title, artist)
            };
            Track {
                id: Some(100 + i as i64),
                title: title.into(),
                artist: artist.into(),
                album: String::new(),
                duration: None,
                url: None,
                cover: Some(CoverRef::Artwork(format!("q{}", i % TRACKS.len()))),
            }
        })
        .collect()
}

/// Drives a fresh Queue screen to `scene`, opened over Now Playing as from its queue key
/// unless chosen from the menu.
pub fn show(ui: &AppWindow, scene: QueueScene, model: &Model) -> Result<(), String> {
    let sink = Rc::new(Sink::default());
    let covers = Rc::new(Covers { missing: None });
    let browse = wire_browse(ui, BrowseScreen::new(scene.lang, sink.clone(), None));
    let queue = wire_queue(ui, QueueScreen::new(scene.lang, sink.clone(), Some(covers)));
    let sheet = wire_sheet(
        ui,
        SheetScreen::new(scene.lang, sink.clone(), || Duration::ZERO),
        browse.clone(),
        queue.clone(),
        Rc::new(RefCell::new(model.clone())),
    );
    let empty = scene.kind == Kind::Empty;
    let mut tracks = playlist(scene.kind == Kind::LongText, scene.rounds);
    match scene.kind {
        Kind::Empty => tracks.clear(),
        Kind::OnlyMenu => tracks.truncate(1),
        _ => {}
    }
    let np = NowPlaying {
        mode: PlayMode::Play,
        index: (!empty).then_some(0),
        tracks: tracks.len() as u32,
        playlist_timestamp: Some(1.0),
        repeat: Some(scene.modes.0),
        shuffle: Some(scene.modes.1),
        ..NowPlaying::default()
    };
    let np = UiUpdate::NowPlaying(np);
    queue.borrow_mut().apply(ui, &np);
    let modes = super::modes::wire(
        ui,
        scene.lang,
        sink.clone(),
        queue.clone(),
        sheet.clone(),
        &[super::connected(), np],
    );
    let screens = crate::wire_pages(ui, browse, queue.clone())
        .with_sheet(sheet)
        .with_modes(modes.clone());
    queue
        .borrow_mut()
        .set_server(ui, scene.lang.unreachable_host("lms.local", 5));
    if scene.sliding || scene.beside {
        ui.invoke_page_shown(Page::NowPlaying);
    } else if scene.from_menu {
        ui.invoke_choose(Page::Queue);
    } else {
        ui.invoke_open(Page::Queue);
    }
    ui.invoke_end_slide();
    let mut done = 0;
    while sink.sent.borrow().len() > done {
        let cmd = sink.sent.borrow()[done].clone();
        done += 1;
        let UiCommand::Lms(request) = &cmd else {
            continue;
        };
        let LmsAction::QueuePage { start, .. } = request.action else {
            continue;
        };
        let result = match scene.kind {
            Kind::Loading | Kind::Slow => continue,
            Kind::Refused => Err(LmsFailure::Failed("table locked".into())),
            Kind::ServerDown => Err(LmsFailure::NotConnected),
            _ => Ok(LmsReply::Queue(QueuePage {
                offset: start,
                total: tracks.len() as u32,
                current: (!empty).then_some(0),
                timestamp: None,
                items: tracks.iter().skip(start as usize).cloned().collect(),
            })),
        };
        let answer = LmsAnswer {
            ticket: request.ticket,
            result,
        };
        screens.answer(ui, answer);
    }
    match scene.kind {
        Kind::Slow => ui.invoke_queue_slow(),
        // A capture settles for longer than the wait before the server is said slow.
        Kind::Loading => ui.on_queue_slow(|| {}),
        _ => {}
    }
    if scene.kind == Kind::NetworkDown {
        let down = UiUpdate::Network(false);
        queue.borrow_mut().apply(ui, &down);
        modes.borrow_mut().apply(ui, &down);
    }
    if scene.kind == Kind::PlayRefused {
        refuse_play(ui, &queue, &sink)?;
    }
    edit(ui, scene, &queue, &screens, &sink)?;
    // Before the longer strings, which the screen overwrites when it learns of the scroll.
    if scene.to_end {
        // The pane is the right end of the page.
        super::scroll_to_end_at(ui, if scene.beside { 0.9 } else { 0.5 }, 0.5);
    }
    if scene.long_labels {
        lengthen(ui, scene.kind);
    }
    if scene.sliding {
        ui.invoke_open(Page::Queue);
    }
    Ok(())
}

/// Goes on from the list to the menus and to what they lead to. An error when it did not get
/// there: the capture would show the list under the name of another state.
fn edit(
    ui: &AppWindow,
    scene: QueueScene,
    queue: &RefCell<QueueScreen>,
    screens: &Screens,
    sink: &Sink,
) -> Result<(), String> {
    if !matches!(
        scene.kind,
        Kind::TrackMenu
            | Kind::TrackMenuWaiting
            | Kind::PlayingMenu
            | Kind::OnlyMenu
            | Kind::Menu
            | Kind::Moving
            | Kind::Swiped
            | Kind::Clearing
            | Kind::ClearingWaiting
            | Kind::ModesWaiting
            | Kind::Saved
    ) {
        return Ok(());
    }
    // The window tells a change of page at its next turn, and that closes a sheet or a row
    // already open.
    crate::render::advance_clock(Duration::ZERO);
    let ofs = match scene.kind {
        Kind::TrackMenu | Kind::TrackMenuWaiting | Kind::Moving => {
            Some((3, ("Daft Punk", "4"), ("Random Access Memories", "7")))
        }
        Kind::PlayingMenu | Kind::OnlyMenu => Some((0, ("Afro Medusa", "1"), ("Pasilda", "2"))),
        _ => None,
    };
    if let Some((row, artist, album)) = ofs {
        open_sheet(ui, || ui.invoke_queue_item_menu(row));
        ui.invoke_sheet_more();
        let menu = ItemMenu {
            entries: entries(scene.lang, artist, album),
            ..ItemMenu::default()
        };
        let last = sink.sent.borrow().last().cloned();
        if let Some(UiCommand::Lms(request)) = last {
            let answer = LmsAnswer {
                ticket: request.ticket,
                result: Ok(LmsReply::ItemMenu(menu)),
            };
            screens.answer(ui, answer);
        }
    }
    match scene.kind {
        Kind::Menu | Kind::Clearing | Kind::ClearingWaiting => {
            open_sheet(ui, || ui.invoke_queue_menu())
        }
        Kind::Swiped => {
            ui.invoke_queue_swiped(2, -1.0, 0.0);
            ui.invoke_queue_swipe_released();
        }
        Kind::ModesWaiting => {
            ui.invoke_next_repeat();
            ui.invoke_next_shuffle();
        }
        _ => {}
    }
    match scene.kind {
        Kind::Moving => ui.invoke_sheet_key(2),
        Kind::Clearing | Kind::ClearingWaiting => ui.invoke_sheet_row(1),
        Kind::Saved => {
            let ticket = Ticket {
                lane: Lane::Playlist,
                seq: 1,
            };
            let result = Ok(LmsReply::QueueSaved(QueueSaved::Saved));
            screens.answer(ui, LmsAnswer { ticket, result });
        }
        _ => {}
    }
    if matches!(scene.kind, Kind::TrackMenuWaiting | Kind::ClearingWaiting) {
        let ticket = Ticket {
            lane: Lane::Browse,
            seq: 1,
        };
        queue.borrow_mut().changed_elsewhere(ui, ticket);
        screens.tell_sheet(ui);
    }
    crate::render::advance_clock(Duration::from_secs(1));
    let sheet = ui.get_sheet_open();
    let dims = |expected| sheet && ui.get_sheet_keys().iter().map(|k| k.dim).eq(expected);
    let reached = match scene.kind {
        Kind::TrackMenu => sheet && ui.get_sheet().state == crate::SheetState::Ready,
        Kind::TrackMenuWaiting | Kind::OnlyMenu => dims([true; 3]),
        Kind::PlayingMenu => dims([true, true, false]),
        Kind::Menu => sheet,
        Kind::Moving => !sheet && ui.get_queue_data().moving,
        Kind::Swiped => ui.get_queue_swipe().open,
        Kind::Saved => ui.get_toast().shown,
        Kind::Clearing | Kind::ClearingWaiting => {
            let confirm = ui.get_queue_confirm();
            !sheet && confirm.open && confirm.ok_dim == (scene.kind == Kind::ClearingWaiting)
        }
        Kind::ModesWaiting => ui.get_repeat_mode().dim && ui.get_shuffle_mode().dim,
        _ => true,
    };
    if reached {
        Ok(())
    } else {
        Err("the queue screen did not reach its state".into())
    }
}

/// Up, as an answer waits for it.
fn open_sheet(ui: &AppWindow, open: impl FnOnce()) {
    open();
    ui.get_sheet_rise();
    crate::render::advance_clock(Duration::from_secs(1));
}

/// The artist and the album with the id each has in the library.
fn entries(
    lang: Lang,
    (artist, artist_id): (&str, &str),
    (album, album_id): (&str, &str),
) -> Vec<ItemEntry> {
    // LMS words its entries in the language of the player.
    let texts = match lang {
        Lang::En => [
            "Save to Favorites".to_owned(),
            format!("Artist: {artist}"),
            format!("Album: {album}"),
        ],
        Lang::Fr => [
            "Enregistrer dans les favoris".to_owned(),
            format!("Artiste : {artist}"),
            format!("Album : {album}"),
        ],
    };
    let commands = [
        command("favorites add", false),
        library(&[("mode", "albums"), ("artist_id", artist_id)]),
        library(&[("mode", "tracks"), ("album_id", album_id)]),
    ];
    texts
        .into_iter()
        .zip(commands)
        .map(|(text, command)| ItemEntry { text, command })
        .collect()
}

/// Touches the third track and refuses its play. Without a command there is no banner, and the
/// capture would show the plain list under the name of the failure.
fn refuse_play(ui: &AppWindow, queue: &RefCell<QueueScreen>, sink: &Sink) -> Result<(), String> {
    let before = sink.sent.borrow().len();
    ui.invoke_queue_play(2);
    let ticket = sink.sent.borrow()[before..]
        .iter()
        .find_map(|cmd| match cmd {
            UiCommand::Lms(request) if request.action == LmsAction::QueuePlay(2) => {
                Some(request.ticket)
            }
            _ => None,
        })
        .ok_or("the touched track sent no play command")?;
    let answer = LmsAnswer {
        ticket,
        result: Err(LmsFailure::Failed("track not found".into())),
    };
    let _ = queue.borrow_mut().answer(ui, answer);
    Ok(())
}

/// The screen's own strings about 30 % longer; a host name or a track is not the screen's.
fn lengthen(ui: &AppWindow, kind: Kind) {
    let mut data = ui.get_queue_data();
    data.title = "Play queue".into();
    match kind {
        Kind::Empty => {
            data.state_title = "The queue is empty now".into();
            data.state_sub = "Add some tracks from the Browse screen".into();
            data.state_action = "Open Browse".into();
        }
        Kind::Refused => {
            data.state_title = "Couldn’t load this list for now".into();
            data.state_action = "Try again".into();
        }
        Kind::ServerDown => {
            data.state_title = "The server is unreachable".into();
            data.state_action = "Try again".into();
        }
        Kind::NetworkDown => {
            data.banner_title = "No network found".into();
            data.banner_sub = "Wi-Fi connection lost · the list stays on display".into();
        }
        Kind::PlayRefused => data.banner_title = "Couldn’t play that".into(),
        Kind::Moving => {
            data.title = "Move track".into();
            data.cancel = "Cancel it".into();
            data.hint = "Tap the new place for this track".into();
        }
        Kind::Swiped => data.remove = "Remove it".into(),
        Kind::Saved => {
            let mut toast = ui.get_toast();
            toast.title = "The playlist was saved".into();
            ui.set_toast(toast);
        }
        Kind::TrackMenu | Kind::TrackMenuWaiting => {
            let keys = ["Play this track now", "Play right after", "Move it"];
            ui.set_sheet_keys(lengthened(ui.get_sheet_keys(), &keys));
            let rows = [
                "Remove it from the queue",
                "Save this track to the favorites",
                "Artist: Daft Punk and Friends",
                "Album: Random Access Memories (Deluxe)",
            ];
            ui.set_sheet_rows(lengthened(ui.get_sheet_rows(), &rows));
        }
        Kind::Menu => {
            let rows = ["Save it all as a playlist", "Clear the whole queue"];
            ui.set_sheet_rows(lengthened(ui.get_sheet_rows(), &rows));
            let mut sheet = ui.get_sheet();
            sheet.title = "Whole queue, 6 tracks".into();
            ui.set_sheet(sheet);
        }
        Kind::Clearing | Kind::ClearingWaiting => {
            let mut confirm = ui.get_queue_confirm();
            confirm.title = "Clear the whole play queue?".into();
            confirm.detail =
                "All of the 6 tracks will be removed from it and the music will stop.".into();
            confirm.cancel = "Keep it all".into();
            confirm.ok = "Clear it all".into();
            ui.set_queue_confirm(confirm);
        }
        Kind::Tracks => {
            let (mut repeat, mut shuffle) = (ui.get_repeat_mode(), ui.get_shuffle_mode());
            repeat.text = "Repeat: one track".into();
            shuffle.text = "Shuffling: albums".into();
            ui.set_repeat_mode(repeat);
            ui.set_shuffle_mode(shuffle);
        }
        Kind::LongText
        | Kind::Loading
        | Kind::Slow
        | Kind::PlayingMenu
        | Kind::OnlyMenu
        | Kind::ModesWaiting => {}
    }
    ui.set_queue_data(data);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_play_that_sent_nothing_fails_the_scene() {
        let ui = crate::offscreen_window().unwrap();
        let sink = Rc::new(Sink::default());
        let queue = wire_queue(&ui, QueueScreen::new(Lang::En, sink.clone(), None));
        assert!(refuse_play(&ui, &queue, &sink).is_err());
        // Entered, the queue takes the touch: the same call then goes through.
        crate::wire_navigation(&ui, crate::Navigator::default());
        let model = Model::new(Lang::En, "lms");
        show(&ui, QueueScene::new(Kind::PlayRefused), &model).unwrap();
        assert!(ui.get_queue_data().banner);
    }
}
