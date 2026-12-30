#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;

use melosik_core::{
    ActionKind, Busy, ConnectionState, ItemEntry, ItemMenu, KnownAction, Lane, Language, LmsAction,
    LmsReply, MenuItem, MenuPage, NowPlaying, PlayMode, SettingsView, Ticket, Track,
};

use slint::Model as _;

use super::*;
use crate::browse_screen::wire_browse;
use crate::modes_screen::{ModesScreen, wire_modes};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::render::{Partial, advance_clock};
use crate::{BrowseState, Navigator, Screens, offscreen_window, wire_navigation};

mod fingers;
mod modes;
mod more;
mod queue;
mod stale;
mod strip;
mod whole;
mod wide;

#[derive(Default)]
struct Sink {
    sent: RefCell<Vec<LmsRequest>>,
    dropped: RefCell<Vec<Ticket>>,
    full: Cell<bool>,
}

impl CommandSink for Sink {
    fn send(&self, cmd: UiCommand) -> Result<(), Busy> {
        if self.full.get() {
            return Err(Busy);
        }
        match cmd {
            UiCommand::Lms(request) => self.sent.borrow_mut().push(request),
            UiCommand::Drop(ticket) => self.dropped.borrow_mut().push(ticket),
            _ => {}
        }
        Ok(())
    }
}

fn command(cmd: &str, paged: bool) -> MenuCommand {
    MenuCommand {
        cmd: cmd.split(' ').map(String::from).collect(),
        paged,
        ..MenuCommand::default()
    }
}

fn then(cmd: &str, next_window: &str) -> MenuCommand {
    MenuCommand {
        next_window: Some(next_window.into()),
        ..command(cmd, false)
    }
}

/// An album that opens, with a menu.
fn album(i: u32) -> MenuItem {
    MenuItem {
        text: format!("Album {i}\nArtist {i}"),
        actions: vec![
            (ActionKind::Go, command("browselibrary items", true)),
            (ActionKind::More, command("albuminfo items", true)),
        ],
        ..MenuItem::default()
    }
}

fn level(items: Vec<MenuItem>) -> MenuPage {
    MenuPage {
        title: None,
        offset: 0,
        total: items.len() as u32,
        items,
    }
}

fn menu() -> ItemMenu {
    ItemMenu {
        title: None,
        known: vec![
            (KnownAction::Play, then("playlistcontrol", "nowPlaying")),
            (KnownAction::PlayNext, command("playlistcontrol", false)),
            (KnownAction::AddToEnd, command("playlistcontrol", false)),
        ],
        entries: vec![
            ItemEntry {
                text: "On YouTube".into(),
                command: command("youtube items", true),
            },
            ItemEntry {
                text: "Save to Favorites".into(),
                command: command("favorites add", false),
            },
        ],
    }
}

/// A menu of one entry, that runs `command`.
fn entry(command: MenuCommand) -> LmsReply {
    LmsReply::ItemMenu(ItemMenu {
        entries: vec![ItemEntry {
            text: "Remove".into(),
            command,
        }],
        ..ItemMenu::default()
    })
}

struct Rig {
    ui: AppWindow,
    sink: Rc<Sink>,
    now: Rc<Cell<Duration>>,
    sheet: Rc<RefCell<SheetScreen>>,
    model: Rc<RefCell<Model>>,
    screens: Screens,
}

impl Rig {
    fn new() -> Self {
        let ui = offscreen_window().unwrap();
        wire_navigation(&ui, Navigator::default());
        let sink = Rc::new(Sink::default());
        let browse = wire_browse(&ui, BrowseScreen::new(Lang::En, sink.clone(), None));
        let queue = wire_queue(&ui, QueueScreen::new(Lang::En, sink.clone(), None));
        let now = Rc::new(Cell::new(Duration::from_secs(60)));
        let clock = now.clone();
        let model = Rc::new(RefCell::new(Model::new(Lang::En, "lms")));
        let sheet = wire_sheet(
            &ui,
            SheetScreen::new(Lang::En, sink.clone(), move || clock.get()),
            browse.clone(),
            queue.clone(),
            model.clone(),
        );
        let modes = ModesScreen::new(Lang::En, sink.clone());
        let modes = wire_modes(&ui, modes, queue.clone(), sheet.clone());
        let screens = crate::wire_pages(&ui, browse, queue)
            .with_sheet(sheet.clone())
            .with_modes(modes);
        Self {
            ui,
            sink,
            now,
            sheet,
            model,
            screens,
        }
    }

    fn answer(&self, request: &LmsRequest, result: Result<LmsReply, LmsFailure>) {
        let answer = LmsAnswer {
            ticket: request.ticket,
            result,
        };
        self.screens.answer(&self.ui, answer);
    }

    fn last(&self) -> LmsRequest {
        self.sink.sent.borrow().last().cloned().unwrap()
    }

    /// Answers what Browse asked from the `from`th request on.
    fn settle(&self, from: usize, items: &[MenuItem]) {
        let mut done = from;
        while let Some(request) = {
            let sent = self.sink.sent.borrow();
            sent.get(done).cloned()
        } {
            done += 1;
            let page = match &request.action {
                LmsAction::RootMenu { .. } => level(vec![MenuItem {
                    id: Some("radios".into()),
                    node: Some("home".into()),
                    actions: vec![(ActionKind::Go, command("radios", true))],
                    ..MenuItem::default()
                }]),
                LmsAction::Menu { .. } => level(items.to_vec()),
                _ => continue,
            };
            self.answer(&request, Ok(LmsReply::Menu(page)));
        }
    }

    /// On a list of three albums.
    fn albums(&self) {
        self.go(Page::Browse);
        self.settle(0, &[]);
        let from = self.sink.sent.borrow().len();
        self.ui.invoke_browse_open_home(0);
        self.settle(from, &[album(0), album(1), album(2)]);
        assert_eq!(self.ui.get_browse_rows().row_count(), 3);
    }

    /// Now playing, on the second track of a queue of three.
    fn playing(&self, id: Option<i64>) {
        let mut model = self.model.borrow_mut();
        let connected = ConnectionState::Connected {
            version: "9.1.2".into(),
        };
        model.apply(&UiUpdate::Connection(connected), Duration::ZERO);
        let now = NowPlaying {
            mode: PlayMode::Play,
            tracks: 3,
            index: Some(1),
            track: Some(Track {
                id,
                title: "Glass Harbour".into(),
                artist: "Nils Vagen".into(),
                ..Track::default()
            }),
            ..NowPlaying::default()
        };
        model.apply(&UiUpdate::NowPlaying(now), Duration::ZERO);
        drop(model);
        self.go(Page::NowPlaying);
    }

    /// The window tells a change of page at its next turn, and that closes an open sheet.
    fn go(&self, page: Page) {
        self.ui.invoke_choose(page);
        self.ui.invoke_end_slide();
        advance_clock(Duration::ZERO);
    }

    /// The menu of the second album, answered.
    fn opened() -> Self {
        let rig = Self::new();
        rig.albums();
        rig.ui.invoke_browse_item_menu(1);
        rig.up();
        rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu())));
        assert_eq!(rig.ui.get_sheet().state, SheetState::Ready);
        rig
    }

    /// The one entry of the menu of the second album, chosen and not answered.
    fn running(next_window: &str) -> Self {
        let rig = Self::new();
        rig.albums();
        rig.ui.invoke_browse_item_menu(1);
        rig.up();
        let menu = entry(then("playlists delete", next_window));
        rig.answer(&rig.last(), Ok(menu));
        rig.ui.invoke_sheet_row(0);
        rig
    }

    fn removing() -> Self {
        Self::running("parent")
    }

    /// The action sent last is done, the sheet on its way down.
    fn done_while_closing(&self) {
        let run = self.last();
        assert_eq!(run.ticket.lane, Lane::ItemRun);
        assert!(self.ui.get_sheet_rise() > 0.0);
        self.wait(Duration::from_millis(50));
        self.answer(&run, Ok(LmsReply::Done));
        self.wait(Duration::from_millis(50));
        assert!(!self.ui.get_sheet_open() && self.ui.get_sheet_rise() > 0.0);
    }

    /// The action `run` is done, and what follows it with it.
    fn finish(&self, run: &LmsRequest) {
        self.answer(run, Ok(LmsReply::Done));
        self.wait(Duration::from_secs(1));
    }

    /// Lets the sheet slide in.
    fn up(&self) {
        assert!(self.ui.get_sheet_rise() < 1.0);
        self.wait(Duration::from_secs(1));
        assert!(self.ui.get_sheet_open());
        assert_eq!(self.ui.get_sheet_rise(), 1.0);
    }

    /// Closes the sheet and lets it slide out. Reading the rise starts its animation, as
    /// drawing does.
    fn down(&self) {
        self.ui.invoke_sheet_close();
        assert!(self.ui.get_sheet_rise() > 0.0);
        self.wait(Duration::from_secs(1));
        assert_eq!(self.ui.get_sheet_rise(), 0.0);
    }

    /// Touches "More…", which LMS answers with `menu`.
    fn gives_more(&self, menu: ItemMenu) {
        self.ui.invoke_sheet_more();
        assert_eq!(self.ui.get_sheet().more, SheetMore::Waiting);
        self.answer(&self.last(), Ok(LmsReply::ItemMenu(menu)));
        assert_eq!(self.ui.get_sheet().more, SheetMore::None);
    }

    /// The sheet is about `track`, at `index` in the queue.
    fn about(&self, track: i64, index: u32) {
        let of = MenuOf::Queued { track, index };
        assert_eq!(self.sheet.borrow().sheet.of(), Some(&of));
    }

    /// How many menus were asked.
    fn menus(&self) -> usize {
        let sent = self.sink.sent.borrow();
        let menus = sent.iter().filter(|r| r.ticket.lane == Lane::ItemMenu);
        menus.count()
    }

    /// Lets a sheet that closes slide out.
    fn gone(&self) {
        assert!(!self.ui.get_sheet_open());
        if self.ui.get_sheet_rise() > 0.0 {
            self.wait(Duration::from_secs(1));
        }
        assert_eq!(self.ui.get_sheet_rise(), 0.0);
    }

    /// On the list that confirms a deletion, opened from Now playing.
    fn confirming() -> Self {
        let rig = Self::new();
        rig.playing(Some(7));
        rig.ui.invoke_now_menu();
        rig.up();
        rig.gives_more(menu());
        let index = rig.rows().iter().position(|r| r.1).unwrap();
        rig.ui.invoke_sheet_row(index as i32);
        rig.ui.invoke_end_slide();
        rig.gone();
        let page = level(confirmation());
        rig.answer(&rig.last(), Ok(LmsReply::Menu(page)));
        assert_eq!(rig.ui.get_browse_rows().row_count(), 3);
        rig
    }

    /// Lets `time` go by on the clock of the sheet and on that of Slint.
    fn wait(&self, time: Duration) {
        self.now.set(self.now.get() + time);
        advance_clock(time);
    }

    /// Another server is chosen; returns how many requests are sent once its home is asked,
    /// which a sheet on its way out holds back.
    fn change_server(&self) -> usize {
        self.screens.apply(&self.ui, &UiUpdate::ServerChanged);
        let held = !self.ui.get_sliding() && self.ui.get_sheet_rise() > 0.0;
        self.sink.sent.borrow().len() + usize::from(held)
    }

    /// The home of Browse, still asked, with nothing over it.
    fn at_home(&self) {
        self.gone();
        assert_eq!(self.ui.get_page(), Page::Browse);
        assert!(self.ui.get_browse_data().home);
        assert_eq!(self.ui.get_browse_rows().row_count(), 0);
        assert!(!self.ui.get_sheet_open());
        assert_eq!(self.toast(), None);
    }

    fn toast(&self) -> Option<(String, String, bool)> {
        let toast = self.ui.get_toast();
        toast
            .shown
            .then(|| (toast.title.into(), toast.subtitle.into(), toast.error))
    }

    fn keys(&self) -> Vec<String> {
        let keys = self.ui.get_sheet_keys();
        keys.iter().map(|k| k.text.into()).collect()
    }

    fn rows(&self) -> Vec<(String, bool)> {
        let rows = self.ui.get_sheet_rows();
        rows.iter().map(|r| (r.text.into(), r.opens)).collect()
    }
}

#[test]
fn the_sheet_of_a_row_shows_at_once_then_its_menu() {
    let rig = Rig::new();
    rig.albums();
    let asked = rig.sink.sent.borrow().len();
    rig.ui.invoke_browse_item_menu(1);
    assert!(rig.ui.get_sheet_open());
    let data = rig.ui.get_sheet();
    assert_eq!(data.title, "Album 1");
    assert_eq!(data.subtitle, "Artist 1");
    assert!(data.of_item && !data.has_cover);
    assert_eq!(data.state, SheetState::Waiting);
    assert_eq!(data.state_title, "Loading…");
    assert_eq!(rig.sink.sent.borrow().len(), asked + 1);
    let request = rig.last();
    assert_eq!(request.ticket.lane, Lane::ItemMenu);

    rig.up();
    rig.answer(&request, Ok(LmsReply::ItemMenu(menu())));
    let data = rig.ui.get_sheet();
    assert_eq!(data.state, SheetState::Ready);
    assert_eq!(data.state_title, "");
    assert_eq!(data.title, "Album 1");
    assert_eq!(rig.keys(), ["Play", "Play Next", "Add to End"]);
    let rows = [
        ("On YouTube".into(), true),
        ("Save to Favorites".into(), false),
    ];
    assert_eq!(rig.rows(), rows);
}

#[test]
fn a_row_without_a_menu_or_out_of_the_list_opens_nothing() {
    let rig = Rig::new();
    rig.albums();
    let asked = rig.sink.sent.borrow().len();
    for index in [-1, 3] {
        rig.ui.invoke_browse_item_menu(index);
    }
    rig.playing(None);
    rig.ui.invoke_now_menu();
    assert!(!rig.ui.get_sheet_open());
    assert_eq!(rig.sink.sent.borrow().len(), asked);
}

#[test]
fn a_menu_with_nothing_in_it_says_so() {
    let rig = Rig::new();
    rig.albums();
    rig.ui.invoke_browse_item_menu(0);
    rig.up();
    rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(ItemMenu::default())));
    let data = rig.ui.get_sheet();
    assert_eq!(data.state, SheetState::Empty);
    assert_eq!(data.state_title, "Nothing here");
}

#[test]
fn the_menu_of_what_plays_opens_from_now_playing() {
    let rig = Rig::new();
    rig.playing(Some(7));
    rig.ui.invoke_now_menu();
    assert!(rig.ui.get_sheet_open());
    let data = rig.ui.get_sheet();
    assert_eq!(
        (&*data.title, &*data.subtitle),
        ("Glass Harbour", "Nils Vagen")
    );
    rig.about(7, 1);
    assert_eq!(rig.menus(), 0);
    assert!(
        rig.keys().is_empty(),
        "it plays: neither play nor play next"
    );
    assert_eq!(rig.rows(), [("Remove".into(), false)]);
    assert_eq!(data.state, SheetState::Ready);
    assert_eq!((data.more, &*data.more_text), (SheetMore::Offered, "More…"));
}

#[test]
fn a_failed_menu_offers_another_try() {
    for (result, title) in [
        (Err(LmsFailure::NotConnected), "Server unreachable"),
        (Err(LmsFailure::Expired), "Server unreachable"),
        (Err(LmsFailure::TimedOut), "Couldn’t load this list"),
        (
            Err(LmsFailure::Failed("no".into())),
            "Couldn’t load this list",
        ),
        (Ok(LmsReply::Done), "Couldn’t load this list"),
    ] {
        let rig = Rig::new();
        rig.albums();
        rig.ui.invoke_browse_item_menu(1);
        let first = rig.last();
        rig.up();
        rig.answer(&first, result);
        let data = rig.ui.get_sheet();
        assert_eq!(data.state, SheetState::Error);
        assert_eq!((&*data.state_title, &*data.action), (title, "Retry"));
        rig.ui.invoke_sheet_retry();
        assert_eq!(rig.ui.get_sheet().state, SheetState::Waiting);
        let again = rig.last();
        assert_ne!(again.ticket, first.ticket);
        assert_eq!(again.action, first.action);
        rig.answer(&again, Ok(LmsReply::ItemMenu(menu())));
        assert_eq!(rig.ui.get_sheet().state, SheetState::Ready);
        rig.ui.invoke_sheet_retry();
        assert_eq!(rig.last(), again, "nothing to try again");
    }
}

#[test]
fn an_answer_after_closing_changes_nothing() {
    let rig = Rig::new();
    rig.albums();
    rig.ui.invoke_browse_item_menu(1);
    let request = rig.last();
    rig.ui.invoke_sheet_close();
    assert!(!rig.ui.get_sheet_open());
    assert_eq!(*rig.sink.dropped.borrow(), [request.ticket]);
    rig.answer(&request, Ok(LmsReply::ItemMenu(menu())));
    assert!(!rig.ui.get_sheet_open());
    assert_eq!(rig.ui.get_sheet().state, SheetState::Waiting);
    assert_eq!(rig.toast(), None);

    // Nor does it land in the sheet of the next row.
    rig.ui.invoke_browse_item_menu(2);
    rig.answer(&request, Err(LmsFailure::NotConnected));
    assert_eq!(rig.ui.get_sheet().state, SheetState::Waiting);
    assert_eq!(rig.ui.get_sheet().title, "Album 2");
}

#[test]
fn another_server_closes_the_sheet_and_drops_its_request() {
    // Still sliding in, up without an answer, then with its menu.
    for (up, answered) in [(false, false), (true, false), (true, true)] {
        let rig = Rig::new();
        rig.albums();
        rig.ui.invoke_browse_item_menu(1);
        let request = rig.last();
        if up {
            rig.up();
        }
        if answered {
            rig.answer(&request, Ok(LmsReply::ItemMenu(menu())));
        }
        rig.change_server();
        rig.at_home();
        let awaited = (!answered).then_some(request.ticket);
        assert_eq!(rig.sink.dropped.borrow().first().copied(), awaited);
        rig.wait(Duration::from_secs(1));
        assert_eq!(rig.ui.get_sheet_rise(), 0.0);
        rig.at_home();
    }
}

#[test]
fn a_menu_of_the_old_server_opens_nothing_on_the_new_one() {
    for late in [
        Ok(LmsReply::ItemMenu(menu())),
        Err(LmsFailure::NotConnected),
    ] {
        let rig = Rig::new();
        rig.albums();
        rig.ui.invoke_browse_item_menu(1);
        let request = rig.last();
        rig.up();
        let asked = rig.change_server();
        rig.answer(&request, late);
        rig.wait(Duration::from_secs(1));
        rig.at_home();
        assert!(rig.keys().is_empty() && rig.rows().is_empty());
        assert_eq!(rig.sink.sent.borrow().len(), asked);
    }
}

#[test]
fn an_action_of_the_old_server_leads_nowhere_on_the_new_one() {
    for next_window in ["nowPlaying", "parent", "grandparent"] {
        for late in [Ok(LmsReply::Done), Err(LmsFailure::NotConnected)] {
            let rig = Rig::new();
            rig.albums();
            rig.ui.invoke_browse_item_menu(1);
            rig.up();
            let menu = ItemMenu {
                known: vec![(KnownAction::PlayNext, then("playlistcontrol", next_window))],
                ..ItemMenu::default()
            };
            rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu)));
            rig.ui.invoke_sheet_key(0);
            let run = rig.last();
            assert_eq!(run.ticket.lane, Lane::ItemRun);
            let asked = rig.change_server();
            rig.answer(&run, late);
            rig.wait(Duration::from_secs(1));
            rig.at_home();
            assert_eq!(rig.sink.sent.borrow().len(), asked, "{next_window}");
        }
    }
}

#[test]
fn the_banner_of_the_old_server_goes_with_it() {
    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(1);
    // The commands awaited are refused before the change is told.
    rig.answer(&rig.last(), Err(LmsFailure::NotConnected));
    assert!(rig.toast().is_some());
    rig.change_server();
    rig.at_home();
}

#[test]
fn a_full_queue_is_told_as_a_failure() {
    let rig = Rig::new();
    rig.albums();
    rig.sink.full.set(true);
    rig.ui.invoke_browse_item_menu(1);
    assert!(rig.ui.get_sheet_open());
    assert_eq!(rig.ui.get_sheet().state, SheetState::Error);
    rig.sink.full.set(false);
    rig.up();
    rig.ui.invoke_sheet_retry();
    rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu())));

    rig.sink.full.set(true);
    rig.ui.invoke_sheet_key(2);
    assert!(!rig.ui.get_sheet_open());
    let (title, _, error) = rig.toast().unwrap();
    assert_eq!((&*title, error), ("Couldn’t do that", true));
    assert!(rig.sink.dropped.borrow().is_empty(), "nothing was awaited");

    rig.sink.full.set(false);
    rig.ui.invoke_browse_item_menu(2);
    rig.sink.full.set(true);
    rig.ui.invoke_sheet_close();
    assert!(!rig.ui.get_sheet_open());
}

#[test]
fn an_action_closes_the_sheet_and_its_banner_lasts_two_seconds() {
    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(2);
    assert!(!rig.ui.get_sheet_open());
    let request = rig.last();
    assert_eq!(request.ticket.lane, Lane::ItemRun);
    assert_eq!(rig.toast(), None, "not done yet");
    rig.answer(&request, Ok(LmsReply::Done));
    let done = Some(("Added to end".into(), String::new(), false));
    assert_eq!(rig.toast(), done);
    rig.wait(Duration::from_millis(1999));
    assert_eq!(rig.toast(), done);
    rig.wait(Duration::from_millis(1));
    assert_eq!(rig.toast(), None);
    assert_eq!(rig.ui.get_page(), Page::Browse);
}

#[test]
fn a_refused_action_shows_the_error_banner() {
    let rig = Rig::opened();
    rig.sheet.borrow_mut().set_server(&rig.ui, "lms".into());
    rig.ui.invoke_sheet_row(1);
    rig.answer(&rig.last(), Err(LmsFailure::Failed("no".into())));
    let refused = Some(("Couldn’t do that".into(), String::new(), true));
    assert_eq!(rig.toast(), refused);
    rig.wait(Duration::from_secs(4));
    assert_eq!(rig.toast(), None);
}

#[test]
fn an_action_without_a_server_shows_the_countdown() {
    let rig = Rig::opened();
    rig.sheet
        .borrow_mut()
        .set_server(&rig.ui, "lms · 3 s".into());
    assert_eq!(rig.toast(), None);
    rig.ui.invoke_sheet_key(1);
    rig.answer(&rig.last(), Err(LmsFailure::NotConnected));
    let (title, detail, error) = rig.toast().unwrap();
    assert_eq!(
        (&*title, &*detail, error),
        ("Server unreachable", "lms · 3 s", true)
    );
    rig.sheet
        .borrow_mut()
        .set_server(&rig.ui, "lms · 2 s".into());
    assert_eq!(rig.toast().unwrap().1, "lms · 2 s");
    rig.wait(Duration::from_secs(4));
    rig.sheet
        .borrow_mut()
        .set_server(&rig.ui, "lms · 1 s".into());
    assert_eq!(rig.toast(), None);
}

#[test]
fn play_leads_to_now_playing_unless_the_page_changed() {
    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(0);
    assert_eq!(rig.ui.get_page(), Page::Browse);
    rig.finish(&rig.last());
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert_eq!(rig.toast(), None);

    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(0);
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    rig.finish(&rig.last());
    assert_eq!(rig.ui.get_page(), Page::Queue);
}

#[test]
fn play_leads_nowhere_once_the_user_went_on() {
    // Into another list.
    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(0);
    let run = rig.last();
    rig.ui.invoke_browse_open(0);
    rig.finish(&run);
    assert_eq!(rig.ui.get_page(), Page::Browse);

    // Back at the home.
    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(0);
    rig.ui.invoke_browse_back();
    rig.finish(&rig.last());
    assert_eq!(rig.ui.get_page(), Page::Browse);

    // To the menu of another row.
    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(0);
    let run = rig.last();
    rig.ui.invoke_browse_item_menu(2);
    rig.finish(&run);
    assert_eq!(rig.ui.get_page(), Page::Browse);
    assert!(rig.ui.get_sheet_open());

    // To the full-screen menu.
    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(0);
    rig.ui.invoke_open_menu();
    rig.finish(&rig.last());
    assert_eq!(rig.ui.get_page(), Page::Browse);
    assert!(rig.ui.get_menu_open());

    // From Now playing to the home of Browse: neither is a list.
    let rig = Rig::new();
    rig.playing(Some(7));
    rig.ui.invoke_now_menu();
    rig.up();
    rig.ui.invoke_sheet_more();
    rig.answer(&rig.last(), Ok(entry(then("randomplay", "nowPlaying"))));
    rig.ui.invoke_sheet_row(rig.rows().len() as i32 - 1);
    let run = rig.last();
    rig.go(Page::Browse);
    assert!(rig.ui.get_browse_data().home);
    rig.finish(&run);
    assert_eq!(rig.ui.get_page(), Page::Browse);
}

/// Sends the action at `key`, answered in the middle of the closing slide.
fn answered_while_closing(key: i32) -> Rig {
    let rig = Rig::opened();
    rig.ui.invoke_sheet_key(key);
    rig.done_while_closing();
    rig
}

#[test]
fn play_waits_for_the_sheet_to_be_gone_and_leads_there_once() {
    let rig = answered_while_closing(0);
    assert_eq!(rig.ui.get_page(), Page::Browse);
    assert!(!rig.ui.get_sliding());
    rig.wait(Duration::from_secs(1));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);

    rig.go(Page::Browse);
    rig.ui.invoke_browse_item_menu(1);
    rig.up();
    rig.down();
    assert_eq!(rig.ui.get_page(), Page::Browse);
}

#[test]
fn play_is_judged_when_the_sheet_is_gone() {
    for went_on in [
        (|rig| rig.ui.invoke_browse_open(0)) as fn(&Rig),
        |rig| rig.ui.invoke_browse_back(),
        |rig| rig.ui.invoke_open_menu(),
        |rig| {
            rig.change_server();
        },
    ] {
        let rig = answered_while_closing(0);
        went_on(&rig);
        rig.wait(Duration::from_secs(1));
        assert_eq!(rig.ui.get_page(), Page::Browse);
    }

    // The menu of another row, even once closed.
    let rig = answered_while_closing(0);
    rig.ui.invoke_browse_item_menu(2);
    rig.wait(Duration::from_secs(1));
    assert!(rig.ui.get_sheet_open());
    rig.down();
    assert_eq!(rig.ui.get_page(), Page::Browse);
}

#[test]
fn a_list_that_changed_is_read_again_once_when_the_sheet_is_gone() {
    let rig = Rig::removing();
    let (asked, shown) = (rig.sink.sent.borrow().len(), rig.ui.get_browse_data());
    rig.done_while_closing();
    assert_eq!(rig.sink.sent.borrow().len(), asked);
    assert_eq!(rig.ui.get_browse_data(), shown);
    rig.wait(Duration::from_secs(1));
    assert_eq!(rig.sink.sent.borrow().len(), asked + 1);
    assert!(matches!(rig.last().action, LmsAction::Menu { .. }));
    rig.settle(asked, &[album(0), album(2)]);

    rig.ui.invoke_browse_item_menu(1);
    rig.up();
    let asked = rig.sink.sent.borrow().len();
    rig.down();
    assert_eq!(rig.sink.sent.borrow().len(), asked);
}

#[test]
fn two_lists_changed_under_a_sheet_opened_again_make_one_reading() {
    let rig = Rig::removing();
    rig.done_while_closing();
    rig.ui.invoke_browse_item_menu(2);
    let asked = rig.sink.sent.borrow().len();
    rig.up();
    assert_eq!(rig.sink.sent.borrow().len(), asked);
    rig.answer(
        &rig.last(),
        Ok(entry(then("playlists delete", "grandparent"))),
    );
    rig.ui.invoke_sheet_row(0);
    let asked = rig.sink.sent.borrow().len();
    rig.done_while_closing();
    assert_eq!(rig.sink.sent.borrow().len(), asked);
    rig.wait(Duration::from_secs(1));
    assert_eq!(rig.sink.sent.borrow().len(), asked + 1);
}

#[test]
fn a_list_that_changed_on_the_old_server_is_not_read_again() {
    let rig = Rig::removing();
    rig.done_while_closing();
    let asked = rig.change_server();
    rig.wait(Duration::from_secs(1));
    assert_eq!(rig.sink.sent.borrow().len(), asked);
    rig.at_home();
}

#[test]
fn the_alarm_the_night_and_another_page_keep_no_reading_back() {
    // The night and another page leave Browse, which reads nothing once left.
    for (act, reads) in [
        ((|ui| ui.set_ringing(true)) as fn(&AppWindow), true),
        (
            |ui| {
                ui.set_asleep(true);
                ui.set_at_rest(true);
            },
            false,
        ),
        (|ui| ui.invoke_choose(Page::Clock), false),
    ] {
        // While the sheet closes, then on a sheet that is up.
        for up in [false, true] {
            let rig = Rig::removing();
            rig.done_while_closing();
            if up {
                rig.ui.invoke_browse_item_menu(2);
                rig.up();
            }
            let asked = rig.sink.sent.borrow().len();
            act(&rig.ui);
            advance_clock(Duration::ZERO);
            if !up {
                rig.wait(Duration::from_secs(1));
            }
            assert_eq!(rig.ui.get_sheet_rise(), 0.0);
            assert!(!rig.sheet.borrow().changed);
            if reads {
                assert_eq!(rig.sink.sent.borrow().len(), asked + 1);
            }
        }
    }
}

#[test]
fn the_network_page_opens_with_no_sheet_over_it() {
    // While the sheet slides out, then on a sheet that is up.
    for up in [false, true] {
        let rig = Rig::opened();
        if !up {
            rig.ui.invoke_sheet_close();
            assert!(rig.ui.get_sheet_rise() > 0.0);
        }
        rig.ui.invoke_open(Page::Network);
        advance_clock(Duration::ZERO);
        assert_eq!(rig.ui.get_page(), Page::Network);
        assert!(!rig.ui.get_sheet_open());
        if !up {
            rig.wait(Duration::from_secs(1));
        }
        assert_eq!(rig.ui.get_sheet_rise(), 0.0);
    }
}

#[test]
fn a_sheet_closed_before_its_first_frame_keeps_no_reading_back() {
    let rig = Rig::removing();
    let run = rig.last();
    rig.wait(Duration::from_secs(1));
    rig.ui.invoke_browse_item_menu(2);
    rig.answer(&run, Ok(LmsReply::Done));
    let asked = rig.sink.sent.borrow().len();
    rig.ui.invoke_sheet_close();
    assert_eq!(rig.sink.sent.borrow().len(), asked + 1);
}

#[test]
fn an_entry_that_opens_a_list_pushes_a_level_and_back_returns_to_the_row() {
    let rig = Rig::opened();
    rig.ui.invoke_sheet_row(0);
    assert!(!rig.ui.get_sheet_open());
    let LmsAction::Menu { command, .. } = rig.last().action else {
        panic!("no list asked");
    };
    assert_eq!(command.cmd, ["youtube", "items"]);
    assert_eq!(rig.ui.get_browse_data().title, "Radios");
    rig.gone();
    assert_eq!(rig.ui.get_browse_data().title, "On YouTube");
    assert_eq!(rig.ui.get_browse_data().state, BrowseState::Loading);
    assert!(!rig.ui.get_browse_data().leaves);
    rig.ui.invoke_browse_back();
    assert_eq!(rig.ui.get_page(), Page::Browse);
    let rows = rig.ui.get_browse_rows();
    assert_eq!(rows.row_data(1).unwrap().title, "Album 1");
}

#[test]
fn a_list_opened_from_now_playing_returns_there() {
    let rig = Rig::new();
    rig.albums();
    rig.playing(Some(7));
    rig.ui.invoke_now_menu();
    rig.up();
    rig.gives_more(menu());
    // Neither Play nor Play Next is a row, and the first entry follows them.
    let index = rig.rows().iter().position(|r| r.1).unwrap();
    rig.ui.invoke_sheet_row(index as i32);
    assert_eq!(rig.ui.get_page(), Page::Browse);
    rig.ui.invoke_end_slide();
    rig.gone();
    assert_eq!(rig.ui.get_browse_data().title, "On YouTube");
    assert!(rig.ui.get_browse_data().leaves);
    rig.ui.invoke_back();
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
}

/// The list that confirms a deletion.
fn confirmation() -> Vec<MenuItem> {
    let entry = |text: &str, next_window: &str| MenuItem {
        text: text.into(),
        actions: vec![(ActionKind::Go, then("jivefavorites delete", next_window))],
        ..MenuItem::default()
    };
    vec![
        entry("Cancel", "parentNoRefresh"),
        entry("Remove from Favorites", "grandparent"),
        entry("Close", "parent"),
    ]
}

#[test]
fn a_confirmation_closes_with_the_menu_it_came_from() {
    for (index, read_again) in [(0, false), (1, true), (2, true)] {
        let rig = Rig::opened();
        rig.ui.invoke_sheet_row(0);
        rig.gone();
        let page = level(confirmation());
        rig.answer(&rig.last(), Ok(LmsReply::Menu(page)));
        rig.ui.invoke_browse_open(index);
        let asked = rig.sink.sent.borrow().len();
        rig.answer(&rig.last(), Ok(LmsReply::Done));
        assert_eq!(rig.ui.get_page(), Page::Browse);
        assert_eq!(rig.ui.get_browse_data().title, "Radios");
        assert_eq!(rig.sink.sent.borrow().len() > asked, read_again);
        rig.settle(asked, &[album(0), album(2)]);
        let left = if read_again { 2 } else { 3 };
        assert_eq!(rig.ui.get_browse_rows().row_count(), left);
    }
}

#[test]
fn a_confirmation_opened_from_now_playing_returns_there() {
    let rig = Rig::confirming();
    rig.ui.invoke_browse_open(1);
    rig.answer(&rig.last(), Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
}

#[test]
fn a_confirmation_of_the_old_server_leaves_the_page_of_the_new_one() {
    for late in [Ok(LmsReply::Done), Err(LmsFailure::NotConnected)] {
        let rig = Rig::confirming();
        rig.ui.invoke_browse_open(1);
        let run = rig.last();
        let asked = rig.change_server();
        rig.answer(&run, late);
        rig.at_home();
        assert_eq!(rig.sink.sent.borrow().len(), asked);
    }
}

#[test]
fn another_server_while_a_list_slides_in_shows_its_home() {
    let sliding = || {
        let rig = Rig::new();
        rig.playing(Some(7));
        rig.ui.invoke_now_menu();
        rig.up();
        rig.gives_more(menu());
        let index = rig.rows().iter().position(|r| r.1).unwrap();
        rig.ui.invoke_sheet_row(index as i32);
        assert!(rig.ui.get_sliding());
        let list = rig.last();
        let asked = rig.change_server();
        rig.answer(&list, Ok(LmsReply::Menu(level(confirmation()))));
        assert_eq!(rig.sink.sent.borrow().len(), asked);
        (rig, asked)
    };
    let (rig, asked) = sliding();
    rig.ui.invoke_end_slide();
    rig.at_home();
    let first = rig.sink.sent.borrow()[asked].clone();
    assert!(matches!(first.action, LmsAction::RootMenu { .. }));

    // Turned away before its end, it asks nothing.
    let (rig, asked) = sliding();
    rig.ui.invoke_back();
    rig.ui.invoke_end_slide();
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert_eq!(rig.sink.sent.borrow().len(), asked);
}

#[test]
fn a_late_answer_leaves_the_page_the_user_went_to() {
    // Still sliding out: the list is there, and a second Back would leave Now playing too.
    let rig = Rig::confirming();
    rig.ui.invoke_browse_open(1);
    rig.ui.invoke_back();
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    rig.answer(&rig.last(), Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    rig.ui.invoke_end_slide();
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
}

#[test]
fn a_late_answer_leaves_the_menu_open() {
    let rig = Rig::confirming();
    rig.ui.invoke_browse_open(1);
    rig.ui.invoke_open_menu();
    assert!(rig.ui.get_menu_open());
    rig.answer(&rig.last(), Ok(LmsReply::Done));
    assert!(rig.ui.get_menu_open());
    assert_eq!(rig.ui.get_page(), Page::Browse);
    // The list is still there under it, and Back leads out of it.
    rig.ui.invoke_close_menu();
    assert_eq!(rig.ui.get_browse_data().title, "On YouTube");
    rig.ui.invoke_back();
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
}

#[test]
fn a_list_back_on_screen_before_the_answer_is_read_again() {
    let rig = Rig::opened();
    rig.ui.invoke_sheet_row(0);
    rig.gone();
    rig.answer(&rig.last(), Ok(LmsReply::Menu(level(confirmation()))));
    rig.ui.invoke_browse_open(1);
    let run = rig.last();
    rig.ui.invoke_browse_back();
    assert_eq!(rig.ui.get_browse_rows().row_count(), 3);
    let asked = rig.sink.sent.borrow().len();
    rig.answer(&run, Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_browse_data().title, "Radios");
    rig.settle(asked, &[album(0), album(2)]);
    assert_eq!(rig.ui.get_browse_rows().row_count(), 2);
}

#[test]
fn an_action_of_the_sheet_that_changes_the_list_has_it_read_again() {
    for (next_window, read_again) in [
        ("parent", true),
        ("grandparent", true),
        ("parentNoRefresh", false),
    ] {
        let rig = Rig::running(next_window);
        let asked = rig.sink.sent.borrow().len();
        rig.finish(&rig.last());
        assert_eq!(rig.ui.get_browse_data().title, "Radios");
        rig.settle(asked, &[album(0), album(2)]);
        let left = if read_again { 2 } else { 3 };
        assert_eq!(rig.ui.get_browse_rows().row_count(), left, "{next_window}");
    }
}

#[test]
fn the_rows_under_a_sheet_that_moves_change_once_it_is_at_rest() {
    // Halfway up, then halfway down.
    for down in [false, true] {
        let rig = Rig::removing();
        rig.finish(&rig.last());
        let page = rig.last();
        assert_eq!(page.ticket.lane, Lane::Browse);
        rig.ui.invoke_browse_item_menu(2);
        if down {
            rig.up();
            rig.ui.invoke_sheet_close();
        }
        rig.wait(Duration::from_millis(50));
        let sent = rig.sink.sent.borrow().len();
        let left = level(vec![album(0), album(2)]);
        rig.answer(&page, Ok(LmsReply::Menu(left)));
        rig.wait(Duration::from_millis(50));
        let rise = rig.ui.get_sheet_rise();
        assert!(rise > 0.0 && rise < 1.0, "{rise}");
        assert_eq!(rig.ui.get_browse_rows().row_count(), 3);
        assert_eq!(rig.ui.get_browse_data().total, 3);
        assert_eq!(rig.sink.sent.borrow().len(), sent);
        rig.wait(Duration::from_secs(1));
        assert_eq!(rig.ui.get_browse_rows().row_count(), 2);
        assert_eq!(rig.ui.get_browse_data().total, 2);
    }
}

#[test]
fn a_page_waits_for_the_sheet_to_ask_for_more_rows() {
    let rig = Rig::new();
    rig.albums();
    rig.ui.invoke_browse_item_menu(1);
    rig.up();
    rig.ui.invoke_sheet_close();
    rig.wait(Duration::from_millis(50));
    let sent = rig.sink.sent.borrow().len();
    rig.screens.browse.borrow_mut().reread(&rig.ui);
    assert_eq!(rig.sink.sent.borrow().len(), sent);
    rig.wait(Duration::from_secs(1));
    assert_eq!(rig.sink.sent.borrow().len(), sent + 1);
    assert_eq!(rig.last().ticket.lane, Lane::Browse);
}

#[test]
fn an_answer_that_comes_while_the_sheet_slides_in_shows_once_it_is_up() {
    let answers = [
        (Ok(LmsReply::ItemMenu(menu())), SheetState::Ready),
        (
            Ok(LmsReply::ItemMenu(ItemMenu::default())),
            SheetState::Empty,
        ),
        (Err(LmsFailure::NotConnected), SheetState::Error),
    ];
    for (answer, state) in answers {
        let rig = Rig::new();
        rig.albums();
        rig.ui.invoke_browse_item_menu(1);
        rig.wait(Duration::from_millis(50));
        let waiting = rig.ui.get_sheet();
        rig.answer(&rig.last(), answer.clone());
        rig.wait(Duration::from_millis(50));
        assert!(rig.ui.get_sheet_rise() < 1.0);
        assert_eq!(rig.ui.get_sheet(), waiting);
        assert!(rig.keys().is_empty() && rig.rows().is_empty());
        rig.up();
        assert_eq!(rig.ui.get_sheet().state, state);
        assert_eq!(rig.keys().is_empty(), state != SheetState::Ready);

        // Closed before the end: nothing shows, on the way out or in the next sheet.
        rig.down();
        rig.ui.invoke_browse_item_menu(1);
        assert_eq!(rig.ui.get_sheet_rise(), 0.0);
        rig.wait(Duration::from_millis(50));
        rig.answer(&rig.last(), answer);
        rig.down();
        assert_eq!(rig.ui.get_sheet().state, SheetState::Waiting);
        rig.ui.invoke_browse_item_menu(2);
        rig.up();
        assert_eq!(rig.ui.get_sheet().state, SheetState::Waiting);
    }
}

#[test]
fn a_sheet_shown_without_a_slide_shows_its_answer_at_once() {
    let rig = Rig::new();
    rig.albums();
    rig.ui.set_ringing(true);
    let of = MenuOf::Queued { track: 7, index: 1 };
    let head = Head::default();
    rig.sheet.borrow_mut().open(&rig.ui, head, of, None, QUEUED);
    rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu())));
    assert_eq!(rig.ui.get_sheet().state, SheetState::Ready);
}

/// Neither opener does anything once `covered` is applied.
fn no_menu_opens(covered: impl Fn(&AppWindow, bool)) {
    let rig = Rig::new();
    rig.albums();
    rig.playing(Some(7));
    let asked = rig.sink.sent.borrow().len();
    covered(&rig.ui, true);
    rig.ui.invoke_now_menu();
    assert!(!rig.ui.get_sheet_open());
    assert_eq!(rig.sink.sent.borrow().len(), asked);
    covered(&rig.ui, false);
    rig.ui.invoke_now_menu();
    assert!(rig.ui.get_sheet_open());

    let rig = Rig::new();
    rig.albums();
    let asked = rig.sink.sent.borrow().len();
    covered(&rig.ui, true);
    rig.ui.invoke_browse_item_menu(1);
    assert!(!rig.ui.get_sheet_open());
    assert_eq!(rig.sink.sent.borrow().len(), asked);
    covered(&rig.ui, false);
    rig.ui.invoke_browse_item_menu(1);
    assert!(rig.ui.get_sheet_open());
}

#[test]
fn a_press_that_ends_under_the_alarm_opens_no_menu() {
    no_menu_opens(|ui, ringing| ui.set_ringing(ringing));
}

#[test]
fn a_press_that_ends_under_the_night_clock_opens_no_menu() {
    no_menu_opens(|ui, asleep| ui.set_asleep(asleep));
}

#[test]
fn a_press_that_ends_while_a_page_slides_opens_no_menu() {
    no_menu_opens(|ui, sliding| ui.set_sliding(sliding));
}

#[test]
fn the_alarm_the_night_and_another_page_drop_the_menu_asked() {
    for act in [
        (|ui| ui.set_ringing(true)) as fn(&AppWindow),
        |ui| {
            ui.set_asleep(true);
            ui.set_at_rest(true);
        },
        |ui| ui.set_page(Page::Clock),
    ] {
        let rig = Rig::new();
        rig.albums();
        rig.ui.invoke_browse_item_menu(1);
        rig.up();
        let request = rig.last();
        act(&rig.ui);
        advance_clock(Duration::ZERO);
        assert!(!rig.ui.get_sheet_open());
        assert_eq!(*rig.sink.dropped.borrow(), [request.ticket]);
    }
}

/// The menu is that of what the hold ends on, and says so.
#[test]
fn a_track_that_changes_under_the_finger_gives_its_own_menu() {
    use slint::platform::{PointerEventButton, WindowEvent};
    let rig = Rig::new();
    rig.playing(Some(7));
    let clock = rig.now.clone();
    crate::hold::wire_hold(&rig.ui, Rc::new(move || clock.get()));
    let wall = &crate::scenes::all()[0].wall;
    crate::present(&rig.ui, &rig.model.borrow(), wall, rig.now.get());
    let mut screen = Partial::new(&rig.ui, 720, 720);
    rig.ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: slint::LogicalPosition::new(360.0, 250.0),
        button: PointerEventButton::Left,
    });
    let mut frames = |count| {
        for _ in 0..count {
            rig.now.set(rig.now.get() + Duration::from_millis(10));
            screen.frame(Duration::from_millis(10));
        }
    };
    frames(25);
    let next = NowPlaying {
        mode: PlayMode::Play,
        tracks: 3,
        index: Some(2),
        track: Some(Track {
            id: Some(8),
            title: "Slow Tide".into(),
            artist: "Nils Vagen".into(),
            ..Track::default()
        }),
        ..NowPlaying::default()
    };
    let update = UiUpdate::NowPlaying(next);
    rig.model.borrow_mut().apply(&update, rig.now.get());
    crate::present(&rig.ui, &rig.model.borrow(), wall, rig.now.get());
    assert!(!rig.ui.get_sheet_open());
    frames(40);
    assert!(rig.ui.get_sheet_open());
    assert_eq!(rig.ui.get_sheet().title, "Slow Tide");
    rig.about(8, 2);
}

#[test]
fn back_and_a_transport_key_close_the_sheet() {
    let rig = Rig::opened();
    rig.ui.invoke_back();
    assert!(!rig.ui.get_sheet_open());
    assert_eq!(rig.ui.get_page(), Page::Browse);

    let clock = rig.now.clone();
    crate::wire_commands(&rig.ui, rig.model.clone(), rig.sink.clone(), move || {
        clock.get()
    });
    rig.playing(Some(7));
    rig.ui.invoke_now_menu();
    rig.ui.invoke_sheet_more();
    let request = rig.last();
    assert!(rig.ui.get_sheet_open());
    rig.ui.invoke_toggle();
    assert!(!rig.ui.get_sheet_open());
    assert_ne!(rig.last(), request, "the key is sent");
    assert_eq!(*rig.sink.dropped.borrow(), [request.ticket]);
    rig.answer(&request, Ok(LmsReply::ItemMenu(menu())));
    assert!(!rig.ui.get_sheet_open());
}

#[test]
fn a_key_or_a_row_that_is_not_there_does_nothing() {
    let rig = Rig::opened();
    let asked = rig.sink.sent.borrow().len();
    for index in [-1, 3] {
        rig.ui.invoke_sheet_key(index);
        rig.ui.invoke_sheet_row(index);
    }
    assert!(rig.ui.get_sheet_open());
    assert_eq!(rig.sink.sent.borrow().len(), asked);
}

#[test]
fn the_sheet_follows_the_language() {
    let rig = Rig::new();
    rig.albums();
    let french = UiUpdate::Settings(SettingsView {
        language: Language::French,
        ..SettingsView::default()
    });
    rig.sheet.borrow_mut().apply(&rig.ui, &french);
    rig.ui.invoke_browse_item_menu(1);
    assert_eq!(rig.ui.get_sheet().state_title, "Chargement…");
}

#[test]
fn a_cover_is_reduced_once_to_the_size_of_the_header() {
    let image = |side| Image::from_rgb8(SharedPixelBuffer::new(side, side));
    assert_eq!(reduced(image(300), 88).size().width, 88);
    assert_eq!(reduced(image(60), 88).size().width, 60);
}
