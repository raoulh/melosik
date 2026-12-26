//! The playback modes: at rest on every page, their sheet over Now Playing, a change awaited.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{
    CommandSink, ConnectionState, Lane, LmsAnswer, LmsFailure, LmsReply, QueueSaved, Repeat,
    Shuffle, Ticket, UiCommand, UiUpdate,
};

use super::browse::Sink;
use super::{Art, Scene, alarm, connected, model, now, now_playing, scene, track};
use crate::browse_screen::{BrowseScreen, wire_browse};
use crate::modes_screen::{ModesScreen, wire_modes};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::sheet_screen::{SheetScreen, wire_sheet};
use crate::text::Lang;
use crate::view::Model;
use crate::{AppWindow, ModesLabels, Page};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Rest,
    /// Both modes asked, no answer yet.
    Waiting,
    /// The server refused the repeat mode.
    Refused,
    /// The queue was saved as a playlist, its page left since.
    Saved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModesScene {
    pub step: Step,
    pub sheet: bool,
    /// The labels 30 % longer, in English.
    pub long_labels: bool,
}

/// What the modes are read from, out of a model at rest.
fn facts(model: &Model) -> [UiUpdate; 3] {
    let (connection, network_up, now) = model.player_facts();
    let connection = match connection {
        lost @ ConnectionState::Retrying { .. } => UiUpdate::Connection(lost.clone()),
        // Most scenes do not say that their server answers.
        _ => connected(),
    };
    [
        connection,
        UiUpdate::Network(network_up),
        UiUpdate::NowPlaying(now.cloned().unwrap_or_default()),
    ]
}

/// Shows the modes of `model`, as the app does whatever its page.
pub fn rest(ui: &AppWindow, model: &Model) {
    let mut screen = ModesScreen::new(model.lang(), Rc::new(Sink::default()));
    for fact in facts(model) {
        screen.apply(ui, &fact);
    }
    // The bound of a wait left by the scene before.
    ui.on_modes_overdue(|| {});
    ui.on_queue_gave_up(|| {});
    ui.set_order_held(false);
}

/// The live screen of the modes, told `facts`.
pub(super) fn wire(
    ui: &AppWindow,
    lang: Lang,
    sink: Rc<dyn CommandSink>,
    queue: Rc<RefCell<QueueScreen>>,
    sheet: Rc<RefCell<SheetScreen>>,
    facts: &[UiUpdate],
) -> Rc<RefCell<ModesScreen>> {
    let screen = wire_modes(ui, ModesScreen::new(lang, sink), queue, sheet);
    for fact in facts {
        screen.borrow_mut().apply(ui, fact);
    }
    screen
}

pub fn show(ui: &AppWindow, scene: ModesScene, model: &Model) -> Result<(), String> {
    let lang = model.lang();
    let sink = Rc::new(Sink::default());
    let browse = wire_browse(ui, BrowseScreen::new(lang, sink.clone(), None));
    let queue = wire_queue(ui, QueueScreen::new(lang, sink.clone(), None));
    let sheet = wire_sheet(
        ui,
        SheetScreen::new(lang, sink.clone(), || Duration::ZERO),
        browse.clone(),
        queue.clone(),
        Rc::new(RefCell::new(model.clone())),
    );
    let modes = wire(
        ui,
        lang,
        sink.clone(),
        queue.clone(),
        sheet.clone(),
        &facts(model),
    );
    let screens = crate::wire_pages(ui, browse, queue)
        .with_sheet(sheet)
        .with_modes(modes);
    // The window tells a change of page at its next turn, and that closes a sheet already open.
    crate::render::advance_clock(Duration::ZERO);
    if scene.sheet {
        ui.invoke_now_modes();
        ui.get_sheet_rise();
        crate::render::advance_clock(Duration::from_secs(1));
    }
    match scene.step {
        Step::Rest => {}
        Step::Waiting => {
            ui.invoke_next_repeat();
            ui.invoke_next_shuffle();
        }
        Step::Refused => {
            ui.invoke_next_repeat();
            let last = sink.sent.borrow().last().cloned();
            if let Some(UiCommand::Lms(request)) = last {
                let result = Err(LmsFailure::Failed("not allowed".into()));
                let ticket = request.ticket;
                screens.answer(ui, LmsAnswer { ticket, result });
            }
        }
        Step::Saved => {
            let ticket = Ticket {
                lane: Lane::Playlist,
                seq: 1,
            };
            let result = Ok(LmsReply::QueueSaved(QueueSaved::Saved));
            screens.answer(ui, LmsAnswer { ticket, result });
        }
    }
    let waits = ui.get_repeat_mode().dim && ui.get_shuffle_mode().dim;
    let reached = ui.get_sheet_open() == scene.sheet
        && waits == (scene.step == Step::Waiting)
        && ui.get_toast().shown == matches!(scene.step, Step::Refused | Step::Saved);
    if scene.long_labels {
        lengthen(ui);
    }
    if reached {
        Ok(())
    } else {
        Err("the playback modes did not reach their state".into())
    }
}

fn lengthen(ui: &AppWindow) {
    ui.set_modes_labels(ModesLabels {
        repeat: "Repeat it".into(),
        shuffle: "Shuffle it".into(),
        off: "None".into(),
        one_track: "This track".into(),
        all: "Every".into(),
        tracks: "Every track".into(),
        albums: "By albums".into(),
    });
    let mut sheet = ui.get_sheet();
    sheet.title = "Playback modes".into();
    ui.set_sheet(sheet);
}

/// A playing track, the player in these two modes.
fn playing(lang: Lang, repeat: Repeat, shuffle: Shuffle) -> Model {
    let song = Some(track("Teardrop", "Massive Attack", "Mezzanine"));
    let mut state = now_playing(song, 35);
    state.repeat = Some(repeat);
    state.shuffle = Some(shuffle);
    model(lang, &[alarm(), UiUpdate::NowPlaying(state)], true)
}

fn radio(lang: Lang) -> Model {
    let mut station = track("Khruangbin · Texas Sun", "Radio Nova", "");
    // The server numbers a remote stream below zero.
    station.id = Some(-94_909_262_013_720);
    station.duration = None;
    station.url = Some("http://radio.example/nova".into());
    model(lang, &[alarm(), now(Some(station), 35)], true)
}

/// As far as the place of the track may stretch.
fn far(lang: Lang) -> Model {
    let mut state = now_playing(Some(track("Teardrop", "Massive Attack", "Mezzanine")), 35);
    state.repeat = Some(Repeat::All);
    state.shuffle = Some(Shuffle::Albums);
    state.index = Some(1233);
    state.tracks = 1500;
    model(lang, &[alarm(), UiUpdate::NowPlaying(state)], true)
}

pub(super) fn all() -> Vec<Scene> {
    use Lang::{En, Fr};
    let at = |name, model| scene(name, Page::NowPlaying, model, Some(Art::Warm));
    let with = |name, model, step, sheet, long_labels| Scene {
        modes: Some(ModesScene {
            step,
            sheet,
            long_labels,
        }),
        ..at(name, model)
    };
    let sheet = |name, model, step| with(name, model, step, true, false);
    let off = |lang| playing(lang, Repeat::Off, Shuffle::Off);
    let tracks = |lang| playing(lang, Repeat::All, Shuffle::Tracks);
    let albums = |lang| playing(lang, Repeat::One, Shuffle::Albums);
    vec![
        at("now-modes-tracks", tracks(En)),
        at("now-modes-tracks-fr", tracks(Fr)),
        at("now-modes-albums", albums(En)),
        at("now-modes-repeat", playing(En, Repeat::All, Shuffle::Off)),
        at(
            "now-modes-shuffle",
            playing(En, Repeat::Off, Shuffle::Tracks),
        ),
        with("now-modes-waiting", tracks(En), Step::Waiting, false, false),
        at("now-modes-far", far(En)),
        at("now-modes-far-fr", far(Fr)),
        at("now-radio", radio(En)),
        at("now-radio-fr", radio(Fr)),
        sheet("playback-sheet", tracks(En), Step::Rest),
        sheet("playback-sheet-fr", tracks(Fr), Step::Rest),
        sheet("playback-sheet-albums", albums(En), Step::Rest),
        sheet("playback-sheet-off", off(En), Step::Rest),
        sheet("playback-sheet-off-fr", off(Fr), Step::Rest),
        sheet("playback-sheet-waiting", tracks(En), Step::Waiting),
        sheet("playback-sheet-waiting-fr", tracks(Fr), Step::Waiting),
        sheet("playback-sheet-refused", tracks(En), Step::Refused),
        sheet("playback-sheet-refused-fr", tracks(Fr), Step::Refused),
        sheet("playback-sheet-saved", tracks(En), Step::Saved),
        sheet("playback-sheet-saved-fr", tracks(Fr), Step::Saved),
        with("playback-sheet-long", tracks(En), Step::Rest, true, true),
    ]
}
