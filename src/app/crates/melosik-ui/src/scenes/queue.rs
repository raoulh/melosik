//! Queue states reached through the screen itself, its pages answered from a fixed playlist.

use std::cell::RefCell;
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
    /// The list loaded, then the track touched refused.
    PlayRefused,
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
                id: None,
                title: title.into(),
                artist: artist.into(),
                album: String::new(),
                duration: None,
                url: None,
                cover: Some(CoverRef::Artwork(format!("q{i}"))),
            }
        })
        .collect()
}

/// Drives a fresh Queue screen to `scene`, opened over Now Playing as from its queue key
/// unless chosen from the menu.
pub fn show(ui: &AppWindow, scene: QueueScene) -> Result<(), String> {
    let sink = Rc::new(Sink::default());
    let covers = Rc::new(Covers { missing: None });
    let browse = wire_browse(ui, BrowseScreen::new(scene.lang, sink.clone(), None));
    let queue = wire_queue(ui, QueueScreen::new(scene.lang, sink.clone(), Some(covers)));
    let screens = crate::wire_pages(ui, browse, queue.clone());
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
    if scene.sliding {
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
        screens.answer(ui, answer);
    }
    if scene.kind == Kind::NetworkDown {
        queue.borrow_mut().apply(ui, &UiUpdate::Network(false));
    }
    if scene.kind == Kind::PlayRefused {
        refuse_play(ui, &queue, &sink)?;
    }
    // Before the longer strings, which the screen overwrites when it learns of the scroll.
    if scene.to_end {
        super::scroll_to_end(ui, 0.5);
    }
    if scene.long_labels {
        lengthen(ui, scene.kind);
    }
    if scene.sliding {
        ui.invoke_open(Page::Queue);
    }
    Ok(())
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
        Kind::Tracks | Kind::LongText | Kind::Loading => {}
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
        show(&ui, QueueScene::new(Kind::PlayRefused)).unwrap();
        assert!(ui.get_queue_data().banner);
    }
}
