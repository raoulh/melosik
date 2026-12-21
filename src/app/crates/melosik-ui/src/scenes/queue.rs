//! Queue states reached through the screen itself, its pages answered from a fixed playlist.

use std::rc::Rc;

use melosik_core::{
    CoverRef, LmsAction, LmsAnswer, LmsFailure, LmsReply, NowPlaying, QueuePage, Track, UiCommand,
    UiUpdate,
};

use super::browse::{Covers, Sink};
use crate::browse_screen::{BrowseScreen, wire_browse};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::text::Lang;
use crate::{AppWindow, Page};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tracks,
    /// The second track too long for its row.
    LongText,
    Empty,
    /// The first page not answered yet.
    Loading,
    /// A server answered and refused the page.
    Refused,
    /// No server answers.
    ServerDown,
    NetworkDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueScene {
    pub kind: Kind,
    pub lang: Lang,
    /// The screen's own strings 30 % longer, in English.
    pub long_labels: bool,
}

impl QueueScene {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            lang: Lang::En,
            long_labels: false,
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

fn playlist(long: bool) -> Vec<Track> {
    TRACKS
        .iter()
        .enumerate()
        .map(|(i, (title, artist))| {
            let (title, artist) = if long && i == 1 {
                (
                    "Symphony No. 9 in D minor, Op. 125 “Ode to Joy”, IV. Finale",
                    "Berlin Philharmonic Orchestra, cond. Herbert von Karajan",
                )
            } else {
                (*title, *artist)
            };
            Track {
                title: title.into(),
                artist: artist.into(),
                album: String::new(),
                duration: None,
                cover: Some(CoverRef::Artwork(format!("q{i}"))),
            }
        })
        .collect()
}

/// Drives a fresh Queue screen to `scene`, opened over Now Playing as from its queue key.
pub fn show(ui: &AppWindow, scene: QueueScene) {
    let sink = Rc::new(Sink::default());
    let covers = Rc::new(Covers { missing: None });
    let browse = wire_browse(ui, BrowseScreen::new(scene.lang, sink.clone(), None));
    let queue = wire_queue(ui, QueueScreen::new(scene.lang, sink.clone(), Some(covers)));
    crate::wire_pages(ui, browse, queue.clone());
    let empty = scene.kind == Kind::Empty;
    let tracks = if empty {
        Vec::new()
    } else {
        playlist(scene.kind == Kind::LongText)
    };
    let np = NowPlaying {
        index: (!empty).then_some(0),
        tracks: tracks.len() as u32,
        playlist_timestamp: Some(1.0),
        ..NowPlaying::default()
    };
    queue.borrow_mut().apply(ui, &UiUpdate::NowPlaying(np));
    queue
        .borrow_mut()
        .set_server(ui, scene.lang.unreachable_host("lms.local", 5));
    ui.invoke_open(Page::Queue);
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
            Kind::Loading => continue,
            Kind::Refused => Err(LmsFailure::Failed("table locked".into())),
            Kind::ServerDown => Err(LmsFailure::NotConnected),
            _ => Ok(LmsReply::Queue(QueuePage {
                offset: start,
                total: tracks.len() as u32,
                current: (!empty).then_some(0),
                items: tracks.iter().skip(start as usize).cloned().collect(),
            })),
        };
        let answer = LmsAnswer {
            ticket: request.ticket,
            result,
        };
        queue.borrow_mut().answer(ui, answer);
    }
    if scene.kind == Kind::NetworkDown {
        queue.borrow_mut().apply(ui, &UiUpdate::Network(false));
    }
    if scene.long_labels {
        let mut data = ui.get_queue_data();
        data.title = "Play queue".into();
        if scene.kind == Kind::Empty {
            data.state_title = "The queue is empty now".into();
            data.state_sub = "Add some tracks from the Browse screen".into();
            data.state_action = "Open Browse".into();
        }
        ui.set_queue_data(data);
    }
}
