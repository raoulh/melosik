#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;

use melosik_core::{
    ActionKind, Busy, ConnectionState, LmsAction, LmsReply, MENU_PAGE, MenuCommand, MenuItem,
    MenuPage, Ticket,
};

use super::*;
use crate::queue::tests::{page as queue_page, playing};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::{Navigator, offscreen_window, wire_navigation};

#[derive(Default)]
struct Sink {
    sent: RefCell<Vec<UiCommand>>,
    full: Cell<bool>,
}

impl CommandSink for Sink {
    fn send(&self, cmd: UiCommand) -> Result<(), Busy> {
        if self.full.get() {
            return Err(Busy);
        }
        self.sent.borrow_mut().push(cmd);
        Ok(())
    }
}

#[derive(Default)]
struct Thumbs {
    asked: RefCell<Vec<(Vec<CoverRef>, u32)>>,
    ready: RefCell<Vec<CoverRef>>,
}

impl Thumbnails for Thumbs {
    fn want(&self, covers: Vec<CoverRef>, side: u32) -> Vec<(CoverRef, Option<ThumbPixels>)> {
        let ready = self.ready.borrow();
        let out = covers
            .iter()
            .filter(|c| ready.contains(c))
            .map(|c| (c.clone(), Some(ThumbPixels::new(side, side))))
            .collect();
        self.asked.borrow_mut().push((covers, side));
        out
    }
}

fn command(cmd: &str, params: &[(&str, &str)], paged: bool) -> MenuCommand {
    MenuCommand {
        cmd: cmd.split(' ').map(String::from).collect(),
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        paged,
        next_window: None,
    }
}

fn entry(id: &str, node: &str, actions: Vec<(ActionKind, MenuCommand)>) -> MenuItem {
    MenuItem {
        id: Some(id.to_owned()),
        text: id.to_owned(),
        node: Some(node.to_owned()),
        actions,
        ..MenuItem::default()
    }
}

fn root() -> MenuPage {
    let items = vec![
        MenuItem {
            is_node: true,
            ..entry("myMusic", "home", vec![])
        },
        entry(
            "myMusicAlbums",
            "myMusic",
            vec![(
                ActionKind::Go,
                command("browselibrary items", &[("mode", "albums")], true),
            )],
        ),
        entry(
            "radios",
            "home",
            vec![(ActionKind::Go, command("radios", &[], true))],
        ),
        entry(
            "favorites",
            "home",
            vec![(ActionKind::Go, command("favorites items", &[], true))],
        ),
        MenuItem {
            input: Some(melosik_core::MenuInput::default()),
            ..entry("globalSearch", "home", vec![])
        },
    ];
    MenuPage {
        title: None,
        offset: 0,
        total: 5,
        items,
    }
}

/// A station: it plays, it does not open.
fn station(i: u32) -> MenuItem {
    let mut play = command("playlistcontrol", &[("cmd", "load")], false);
    play.next_window = Some("nowPlaying".into());
    MenuItem {
        text: format!("Station {i}\nCity {i}"),
        icon: Some(CoverRef::Artwork(format!("{i}"))),
        actions: vec![(ActionKind::Play, play)],
        ..MenuItem::default()
    }
}

fn page(offset: u32, total: u32) -> MenuPage {
    MenuPage {
        title: None,
        offset,
        total,
        items: (offset..total.min(offset + MENU_PAGE))
            .map(station)
            .collect(),
    }
}

fn ticket(cmd: &UiCommand) -> Ticket {
    match cmd {
        UiCommand::Lms(request) => request.ticket,
        other => panic!("not an LMS request: {other:?}"),
    }
}

struct Rig {
    ui: AppWindow,
    sink: Rc<Sink>,
    thumbs: Rc<Thumbs>,
    screen: Rc<RefCell<BrowseScreen>>,
    queue: Rc<RefCell<QueueScreen>>,
}

impl Rig {
    fn new() -> Self {
        let ui = offscreen_window().unwrap();
        wire_navigation(&ui, Navigator::default());
        let sink = Rc::new(Sink::default());
        let thumbs = Rc::new(Thumbs::default());
        let screen = wire_browse(
            &ui,
            BrowseScreen::new(Lang::En, sink.clone(), Some(thumbs.clone())),
        );
        let queue = wire_queue(
            &ui,
            QueueScreen::new(Lang::En, sink.clone(), Some(thumbs.clone())),
        );
        crate::wire_pages(&ui, screen.clone(), queue.clone());
        Self {
            ui,
            sink,
            thumbs,
            screen,
            queue,
        }
    }

    /// Answers the Queue's page requests from a queue of `total` tracks playing the fifth.
    fn settle_queue(&self, total: u32) {
        let mut done = 0;
        while self.sink.sent.borrow().len() > done {
            let cmd = self.sink.sent.borrow()[done].clone();
            done += 1;
            let UiCommand::Lms(request) = &cmd else {
                continue;
            };
            if let LmsAction::QueuePage { start, .. } = request.action {
                let answer = LmsAnswer {
                    ticket: request.ticket,
                    result: Ok(LmsReply::Queue(queue_page(start, total, Some(4)))),
                };
                self.queue.borrow_mut().answer(&self.ui, answer);
            }
        }
    }

    fn asked(&self) -> Vec<(Vec<CoverRef>, u32)> {
        self.thumbs.asked.borrow().clone()
    }

    fn last(&self) -> UiCommand {
        self.sink.sent.borrow().last().cloned().unwrap()
    }

    fn reply(&self, cmd: &UiCommand, result: Result<LmsReply, LmsFailure>) {
        let answer = LmsAnswer {
            ticket: ticket(cmd),
            result,
        };
        self.screen.borrow_mut().answer(&self.ui, answer);
    }

    /// Answers each request until the screen asks nothing more, the Favorites count with
    /// `favorites` entries.
    fn settle(&self, favorites: u32, level: &dyn Fn(u32) -> MenuPage) {
        let mut done = 0;
        while self.sink.sent.borrow().len() > done {
            let cmd = self.sink.sent.borrow()[done].clone();
            done += 1;
            let UiCommand::Lms(request) = &cmd else {
                continue;
            };
            let page = match &request.action {
                LmsAction::RootMenu { .. } => root(),
                LmsAction::Menu { command, start, .. } if command.cmd[0] == "favorites" => {
                    MenuPage {
                        offset: *start,
                        ..page(0, favorites)
                    }
                }
                LmsAction::Menu { start, .. } => level(*start),
                _ => continue,
            };
            self.reply(&cmd, Ok(LmsReply::Menu(page)));
        }
    }

    fn home(&self) {
        self.ui.invoke_choose(Page::Browse);
        self.settle(3, &|_| page(0, 0));
    }

    fn radios(&self, total: u32) {
        self.home();
        self.ui.invoke_browse_open_home(1);
        self.settle(3, &|start| page(start, total));
    }

    fn data(&self) -> BrowseData {
        self.ui.get_browse_data()
    }

    fn rows(&self) -> Vec<BrowseRow> {
        self.ui.get_browse_rows().iter().collect()
    }
}

#[test]
fn the_home_shows_the_menu_key_and_its_entries() {
    let rig = Rig::new();
    rig.ui.invoke_choose(Page::Browse);
    assert_eq!(rig.data().state, BrowseState::Loading);
    rig.settle(12, &|_| page(0, 0));
    let data = rig.data();
    assert!(data.home);
    assert_eq!(data.title, "Browse");
    let home: Vec<BrowseHome> = rig.ui.get_browse_home().iter().collect();
    let titles: Vec<&str> = home.iter().map(|h| h.title.as_str()).collect();
    assert_eq!(titles, ["Library", "Radios", "Favorites", "Search"]);
    assert_eq!(home[2].subtitle, "12 items");
    assert_eq!(home[2].icon, BrowseIcon::Favorites);
    assert!(!home[3].enabled);
}

#[test]
fn a_level_shows_back_its_rows_and_the_toggle() {
    let rig = Rig::new();
    rig.radios(30);
    let data = rig.data();
    assert!(!data.home);
    assert_eq!(data.title, "Radios");
    assert_eq!(data.state, BrowseState::Ready);
    assert_eq!(data.total, 30);
    assert!(data.can_toggle);
    assert!(!data.grid);
    let rows = rig.rows();
    assert_eq!(rows.len(), 24, "three screens, the window held at the top");
    assert_eq!(rows[0].title, "Station 0");
    assert_eq!(rows[0].subtitle, "City 0");
    assert!(rows[0].loaded && rows[0].available && !rows[0].opens);

    rig.ui.invoke_browse_toggle();
    assert!(rig.data().grid);
    rig.ui.invoke_browse_back();
    assert!(rig.data().home);
    assert!(!rig.data().can_toggle);
}

/// The pixels of the header's right button that differ from its background.
fn header_button(rig: &Rig) -> Vec<(u32, u32)> {
    let theme = rig.ui.global::<Theme>();
    let (touch, side) = (theme.get_touch() as u32, theme.get_hdr_side() as u32);
    let cap = crate::render_capture(&rig.ui, 720, 720).unwrap();
    let left = 720 - side - touch;
    let background = cap.pixel(left, 0);
    (0..touch)
        .flat_map(|y| (left..left + touch).map(move |x| (x, y)))
        .filter(|&(x, y)| cap.pixel(x, y) != background)
        .collect()
}

#[test]
fn the_header_button_is_drawn_and_a_tap_switches_list_and_grid() {
    use slint::platform::{PointerEventButton, WindowEvent};
    let rig = Rig::new();
    rig.home();
    assert!(header_button(&rig).is_empty(), "nothing to switch at home");
    rig.radios(30);
    let theme = rig.ui.global::<Theme>();
    let tap = || {
        let position = slint::LogicalPosition::new(
            720.0 - theme.get_hdr_side() - theme.get_touch() / 2.0,
            theme.get_touch() / 2.0,
        );
        let button = PointerEventButton::Left;
        let window = rig.ui.window();
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
    };
    let to_grid = header_button(&rig);
    assert!(!to_grid.is_empty(), "no button on a list");
    tap();
    assert!(rig.data().grid);
    let to_list = header_button(&rig);
    assert!(!to_list.is_empty(), "no button on a grid");
    assert_ne!(to_grid, to_list, "each view has its own icon");
    tap();
    assert!(!rig.data().grid);
    assert_eq!(header_button(&rig), to_grid);
}

#[test]
fn a_level_read_from_the_root_menu_opens_without_a_request() {
    let rig = Rig::new();
    rig.home();
    let sent = rig.sink.sent.borrow().len();
    rig.ui.invoke_browse_open_home(0);
    assert_eq!(rig.sink.sent.borrow().len(), sent);
    let data = rig.data();
    assert_eq!(
        (data.home, data.state, data.total),
        (false, BrowseState::Ready, 1)
    );
    assert!(!data.can_toggle, "a level without covers stays a list");
    assert!(rig.rows()[0].opens);
}

#[test]
fn only_the_covers_in_view_are_asked_and_one_arrived_lands_on_its_row() {
    let rig = Rig::new();
    rig.thumbs
        .ready
        .borrow_mut()
        .push(CoverRef::Artwork("1".into()));
    rig.radios(300);
    let (covers, side) = rig.thumbs.asked.borrow().last().cloned().unwrap();
    assert_eq!(side, 72);
    let expected: Vec<CoverRef> = (0..8).map(|i| CoverRef::Artwork(format!("{i}"))).collect();
    assert_eq!(covers, expected);
    assert!(
        rig.rows()[1].has_cover,
        "a cover already prepared shows at once"
    );
    assert!(!rig.rows()[2].has_cover);

    let mut screen = rig.screen.borrow_mut();
    let px = || Some(ThumbPixels::new(72, 72));
    screen.thumbs(
        &rig.ui,
        vec![
            (CoverRef::Artwork("2".into()), 72, px()),
            (CoverRef::Artwork("3".into()), 208, px()),
            (CoverRef::Artwork("40".into()), 72, px()),
            (CoverRef::Artwork("4".into()), 72, None),
        ],
    );
    drop(screen);
    let rows = rig.rows();
    let shown: Vec<bool> = rows[..6].iter().map(|r| r.has_cover).collect();
    assert_eq!(shown, [false, true, true, false, false, false]);

    rig.ui.invoke_browse_toggle();
    assert_eq!(rig.thumbs.asked.borrow().last().unwrap().1, 208);
}

#[test]
fn the_window_follows_the_scroll_and_asks_the_next_page() {
    let rig = Rig::new();
    rig.radios(300);
    let sent = rig.sink.sent.borrow().len();
    rig.ui.invoke_browse_scrolled(150, 8);
    assert_eq!(rig.ui.get_browse_first(), 142);
    let rows = rig.rows();
    assert_eq!(rows.len(), 24);
    assert!(!rows[8].loaded, "page 1 is not answered yet");
    assert_eq!(rig.sink.sent.borrow().len(), sent + 1);
    rig.settle(3, &|start| page(start, 300));
    assert_eq!(rig.rows()[8].title, "Station 150");
    let (covers, _) = rig.thumbs.asked.borrow().last().cloned().unwrap();
    assert_eq!(covers[0], CoverRef::Artwork("150".into()));
    rig.ui.invoke_browse_scrolled(295, 8);
    assert_eq!(rig.ui.get_browse_first(), 276, "held at the end");
    assert_eq!(rig.rows().len(), 24);
}

#[test]
fn a_key_raised_while_the_screen_is_busy_changes_nothing() {
    let rig = Rig::new();
    rig.radios(30);
    let held = rig.screen.borrow_mut();
    rig.ui.invoke_browse_back();
    drop(held);
    assert!(!rig.data().home);
}

#[test]
fn a_page_refused_while_scrolling_shows_the_banner_over_the_rows() {
    let rig = Rig::new();
    rig.radios(300);
    rig.ui.invoke_browse_scrolled(8, 8);
    assert!(!rig.data().banner, "page 0 holds these rows");
    rig.sink.full.set(true);
    rig.ui.invoke_browse_scrolled(150, 8);
    let data = rig.data();
    assert_eq!(data.state, BrowseState::Ready);
    assert!(data.banner);
    assert_eq!(data.banner_title, "Couldn’t load this list");
}

/// The finger is on row 2 when the list reports a scroll in its first screen: the row under
/// it must stay the same instance, or the release opens nothing.
#[test]
fn a_row_held_while_the_window_moves_near_the_top_still_opens() {
    use slint::platform::{PointerEventButton, WindowEvent};
    let rig = Rig::new();
    rig.radios(300);
    crate::render_capture(&rig.ui, 720, 720).unwrap();
    let theme = rig.ui.global::<Theme>();
    let y = theme.get_row_top() + 2.5 * theme.get_row_pitch();
    let position = slint::LogicalPosition::new(360.0, y);
    let button = PointerEventButton::Left;
    let sent = rig.sink.sent.borrow().len();
    rig.ui
        .window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    // Past the list's delay, so the press has reached the row.
    crate::render_capture(&rig.ui, 720, 720).unwrap();
    rig.ui.invoke_browse_scrolled(1, 8);
    rig.ui.invoke_browse_scrolled(2, 8);
    rig.ui
        .window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assert_eq!(rig.sink.sent.borrow().len(), sent + 1, "the tap was lost");
    let UiCommand::Lms(request) = rig.last() else {
        panic!("no request");
    };
    let LmsAction::Menu { command, .. } = &request.action else {
        panic!("not a menu command: {:?}", request.action);
    };
    assert_eq!(command.cmd, ["playlistcontrol"]);
}

/// Back arrives from a key while a finger rests on row 2: the level under the finger is no
/// longer the one it pressed, so its release opens nothing.
#[test]
fn a_row_held_while_back_changes_the_level_opens_nothing() {
    use slint::platform::{PointerEventButton, WindowEvent};
    let genre = |i: u32| MenuItem {
        text: format!("Genre {i}"),
        actions: vec![(
            ActionKind::Go,
            command("radios items", &[("item_id", &i.to_string())], true),
        )],
        ..MenuItem::default()
    };
    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(1);
    rig.settle(3, &|start| MenuPage {
        items: (start..300.min(start + MENU_PAGE)).map(genre).collect(),
        ..page(start, 300)
    });
    rig.ui.invoke_browse_open(0);
    rig.settle(3, &|start| page(start, 300));
    assert_eq!(rig.screen.borrow().browse().depth(), 2);
    crate::render_capture(&rig.ui, 720, 720).unwrap();
    let theme = rig.ui.global::<Theme>();
    let y = theme.get_row_top() + 2.5 * theme.get_row_pitch();
    let position = slint::LogicalPosition::new(360.0, y);
    let button = PointerEventButton::Left;
    rig.ui
        .window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    crate::render_capture(&rig.ui, 720, 720).unwrap();
    rig.ui.invoke_browse_back();
    assert_eq!(rig.rows().len(), 24, "same window length as the level left");
    let sent = rig.sink.sent.borrow().len();
    rig.ui
        .window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assert_eq!(
        rig.sink.sent.borrow().len(),
        sent,
        "the release opened a row"
    );
    assert_eq!(rig.screen.borrow().browse().depth(), 1);
    assert_eq!(rig.rows()[2].title, "Genre 2");
}

#[test]
fn a_refused_request_shows_the_error_and_retry_asks_again() {
    let rig = Rig::new();
    rig.home();
    rig.sink.full.set(true);
    rig.ui.invoke_browse_open_home(1);
    let data = rig.data();
    assert_eq!(data.state, BrowseState::Error);
    assert_eq!(data.state_title, "Couldn’t load this list");
    assert_eq!(data.state_action, "Retry");
    rig.sink.full.set(false);
    rig.ui.invoke_browse_retry();
    assert_eq!(rig.data().state, BrowseState::Loading);
    rig.settle(3, &|start| page(start, 5));
    assert_eq!(rig.data().state, BrowseState::Ready);
}

#[test]
fn empty_favorites_and_an_empty_level_say_so() {
    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(2);
    rig.settle(0, &|_| page(0, 0));
    let data = rig.data();
    assert_eq!(data.state, BrowseState::Empty);
    assert!(data.favorites);
    assert_eq!(data.state_title, "No favorites");
    assert_eq!(data.state_sub, "Add some from the server");
    rig.ui.invoke_browse_back();
    rig.ui.invoke_browse_open_home(1);
    rig.settle(0, &|_| page(0, 0));
    let data = rig.data();
    assert!(!data.favorites);
    assert_eq!(data.state_title, "Nothing here");
}

#[test]
fn a_played_station_goes_to_now_playing_and_a_failure_shows_a_banner() {
    let rig = Rig::new();
    rig.radios(5);
    rig.ui.invoke_browse_open(2);
    let play = rig.last();
    rig.reply(&play, Err(LmsFailure::Busy));
    let data = rig.data();
    assert_eq!(data.state, BrowseState::Ready);
    assert!(data.banner);
    assert_eq!(data.banner_title, "Couldn’t play");

    rig.ui.invoke_browse_open(2);
    let play = rig.last();
    rig.reply(&play, Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert!(rig.rows().is_empty(), "the screen let go of its rows");
    assert_eq!(rig.thumbs.asked.borrow().last().unwrap().0, []);

    // An answer for the screen left changes nothing.
    rig.reply(&play, Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
}

#[test]
fn what_a_reachable_server_says_stays_off_the_screen() {
    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(1);
    let fetch = rig.last();
    rig.reply(
        &fetch,
        Err(LmsFailure::Failed("Mysql: table locked".into())),
    );
    let data = rig.data();
    assert_eq!(data.state, BrowseState::Error);
    assert_eq!(
        (data.state_title.as_str(), data.state_sub.as_str()),
        ("Couldn’t load this list", "")
    );
    assert_eq!(data.state_action, "Retry");

    rig.ui.invoke_browse_retry();
    rig.settle(3, &|start| page(start, 5));
    rig.ui.invoke_browse_open(2);
    rig.reply(
        &rig.last(),
        Err(LmsFailure::Failed("Mysql: table locked".into())),
    );
    let data = rig.data();
    assert_eq!(
        (data.banner_title.as_str(), data.banner_sub.as_str()),
        ("Couldn’t play", "")
    );

    // A later page refused over the kept rows.
    let rig = Rig::new();
    rig.radios(300);
    rig.ui.invoke_browse_scrolled(150, 8);
    rig.reply(&rig.last(), Err(LmsFailure::Expired));
    let data = rig.data();
    assert_eq!(data.state, BrowseState::Ready);
    assert_eq!(
        (data.banner_title.as_str(), data.banner_sub.as_str()),
        ("Couldn’t load this list", "")
    );
}

/// Shaped as the recorded "Turn Off" entry of the root menu: a `do` and nothing else.
fn do_only(next_window: Option<&str>) -> MenuPage {
    let mut power = command("power 0", &[], false);
    power.next_window = next_window.map(String::from);
    MenuPage {
        title: None,
        offset: 0,
        total: 2,
        items: vec![
            MenuItem {
                text: "Turn off".into(),
                actions: vec![(ActionKind::Do, power)],
                ..MenuItem::default()
            },
            MenuItem {
                text: "Go".into(),
                actions: vec![(ActionKind::Go, command("power 1", &[], false))],
                ..MenuItem::default()
            },
        ],
    }
}

#[test]
fn a_row_with_only_a_do_runs_it_on_a_tap() {
    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(1);
    rig.settle(3, &|_| do_only(None));
    rig.ui.invoke_browse_open(0);
    let UiCommand::Lms(request) = rig.last() else {
        panic!("no request");
    };
    let LmsAction::Menu { command, .. } = &request.action else {
        panic!("not a menu command: {:?}", request.action);
    };
    assert_eq!(command.cmd, ["power", "0"]);
    rig.reply(&rig.last(), Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::Browse);
    assert_eq!(rig.data().state, BrowseState::Ready);
    assert!(!rig.data().banner);

    rig.ui.invoke_browse_open(0);
    rig.reply(&rig.last(), Err(LmsFailure::Busy));
    assert_eq!(
        (
            rig.data().banner_title.as_str(),
            rig.data().banner_sub.as_str()
        ),
        ("Couldn’t do that", "")
    );
    rig.ui.invoke_browse_open(1);
    rig.reply(&rig.last(), Err(LmsFailure::Expired));
    assert_eq!(rig.data().banner_title, "Couldn’t do that");

    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(1);
    rig.settle(3, &|_| do_only(Some("nowPlaying")));
    rig.ui.invoke_browse_open(0);
    rig.reply(&rig.last(), Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
}

#[test]
fn server_unreachable_shows_the_host_and_its_countdown() {
    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(1);
    let fetch = rig.last();
    let detail = |n: u32| format!("lms.local · retrying in {n} s");
    rig.screen.borrow_mut().set_server(&rig.ui, detail(5));
    rig.reply(&fetch, Err(LmsFailure::NotConnected));
    let data = rig.data();
    assert_eq!(data.state, BrowseState::Error);
    assert_eq!(data.state_title, "Server unreachable");
    assert_eq!(data.state_sub, detail(5).as_str());
    rig.screen.borrow_mut().set_server(&rig.ui, detail(4));
    assert_eq!(rig.data().state_sub, detail(4).as_str());

    rig.ui.invoke_browse_retry();
    rig.settle(3, &|start| page(start, 5));
    rig.ui.invoke_browse_open(1);
    rig.reply(&rig.last(), Err(LmsFailure::NotConnected));
    let data = rig.data();
    assert_eq!(data.state, BrowseState::Ready);
    assert_eq!(
        (data.banner_title.as_str(), data.banner_sub.as_str()),
        ("Server unreachable", detail(4).as_str())
    );
    rig.screen.borrow_mut().set_server(&rig.ui, detail(3));
    assert_eq!(rig.data().banner_sub, detail(3).as_str());
}

#[test]
fn the_network_down_shows_its_banner_over_the_content() {
    let rig = Rig::new();
    rig.radios(5);
    rig.screen
        .borrow_mut()
        .apply(&rig.ui, &UiUpdate::Network(false));
    let data = rig.data();
    assert!(data.banner);
    assert_eq!(data.banner_title, "No network");
    assert_eq!(data.state, BrowseState::Ready);
    rig.screen
        .borrow_mut()
        .apply(&rig.ui, &UiUpdate::Network(true));
    assert!(!rig.data().banner);
}

#[test]
fn the_shown_total_is_clamped() {
    let rig = Rig::new();
    rig.radios(MAX_ROWS + 10);
    assert_eq!(rig.data().total, MAX_ROWS as i32);
    assert_eq!(rig.screen.borrow().browse().total(), MAX_ROWS + 10);
}

#[test]
fn a_hidden_screen_leaves_the_covers_of_the_shown_one() {
    let rig = Rig::new();
    let to_queue = |u: UiUpdate| rig.queue.borrow_mut().apply(&rig.ui, &u);
    let to_browse = |u: UiUpdate| rig.screen.borrow_mut().apply(&rig.ui, &u);
    let blip = |to: &dyn Fn(UiUpdate)| {
        to(UiUpdate::Network(false));
        to(UiUpdate::Network(true));
    };
    rig.radios(300);
    let browse_covers = rig.asked().last().cloned().unwrap();
    assert!(browse_covers.0.contains(&CoverRef::Artwork("0".into())));
    // The Queue, never opened, follows the player and the network all the same.
    let asked = rig.asked().len();
    blip(&to_queue);
    to_queue(UiUpdate::NowPlaying(playing(4, 300, 1.0)));
    rig.ui.invoke_queue_scrolled(20, 8);
    assert_eq!(rig.asked().len(), asked);

    rig.ui.invoke_choose(Page::Queue);
    rig.settle_queue(300);
    let queue_covers = rig.asked().last().cloned().unwrap();
    assert!(queue_covers.0.contains(&CoverRef::Artwork("c4".into())));
    let asked = rig.asked().len();
    blip(&to_browse);
    rig.ui.invoke_browse_scrolled(10, 8);
    assert_eq!(rig.asked().len(), asked);

    rig.radios(300);
    assert_eq!(rig.asked().last(), Some(&browse_covers));
    let asked = rig.asked().len();
    blip(&to_queue);
    rig.ui.invoke_queue_scrolled(30, 8);
    to_queue(UiUpdate::NowPlaying(playing(4, 300, 2.0)));
    assert_eq!(rig.asked().len(), asked);

    // Shown again, the Queue asks its covers again although its own set did not change.
    rig.ui.invoke_choose(Page::Queue);
    rig.settle_queue(300);
    assert_eq!(rig.asked().last(), Some(&queue_covers));
}

/// Screens that ask as soon as they are told, without waiting for an answer: the order in
/// which they are told is all that decides.
#[test]
fn the_page_entered_keeps_its_covers_whatever_the_order() {
    for queue_first in [false, true] {
        let ui = offscreen_window().unwrap();
        let thumbs = Rc::new(Thumbs::default());
        let screen = |own: Page, id: &str| -> (Page, crate::Tell) {
            let covers = RefCell::new(Covers::new(Some(thumbs.clone())));
            let wanted = vec![CoverRef::Artwork(id.into())];
            let tell = move |_: &AppWindow, page| {
                let mut covers = covers.borrow_mut();
                if page == own {
                    covers.enter();
                    covers.want(wanted.clone(), 72);
                } else {
                    covers.leave();
                }
            };
            (own, Box::new(tell))
        };
        let mut screens = vec![screen(Page::Browse, "b"), screen(Page::Queue, "q")];
        if queue_first {
            screens.reverse();
        }
        crate::follow_pages(&ui, screens);
        for (page, id) in [(Page::Browse, "b"), (Page::Queue, "q"), (Page::Browse, "b")] {
            ui.invoke_page_shown(page);
            let last = thumbs.asked.borrow().last().cloned();
            assert_eq!(last, Some((vec![CoverRef::Artwork(id.into())], 72)));
        }
    }
}

#[test]
fn the_server_back_asks_nothing_for_a_browse_left() {
    let rig = Rig::new();
    rig.ui.invoke_choose(Page::Browse);
    rig.reply(&rig.last(), Err(LmsFailure::NotConnected));
    rig.ui.invoke_choose(Page::Clock);
    let sent = rig.sink.sent.borrow().len();
    let connected = UiUpdate::Connection(ConnectionState::Connected {
        version: "9".into(),
    });
    rig.screen.borrow_mut().apply(&rig.ui, &connected);
    assert_eq!(rig.sink.sent.borrow().len(), sent);
}

#[test]
fn a_network_cut_says_that_the_list_stays() {
    let rig = Rig::new();
    rig.radios(300);
    let cut = UiUpdate::Network(false);
    rig.screen.borrow_mut().apply(&rig.ui, &cut);
    assert_eq!(rig.data().banner_title, "No network");
    assert_eq!(
        rig.data().banner_sub,
        "Wi-Fi lost · the list stays displayed"
    );
    rig.ui.invoke_choose(Page::Queue);
    rig.settle_queue(300);
    rig.queue.borrow_mut().apply(&rig.ui, &cut);
    assert_eq!(
        rig.ui.get_queue_data().banner_sub,
        "Wi-Fi lost · the list stays displayed"
    );
}

#[test]
fn browse_never_opened_leaves_the_queue_covers() {
    let rig = Rig::new();
    let update = UiUpdate::NowPlaying(playing(4, 300, 1.0));
    rig.queue.borrow_mut().apply(&rig.ui, &update);
    rig.ui.invoke_choose(Page::Queue);
    rig.settle_queue(300);
    let asked = rig.asked().len();
    let to_browse = |u: UiUpdate| rig.screen.borrow_mut().apply(&rig.ui, &u);
    to_browse(UiUpdate::Network(false));
    to_browse(UiUpdate::Network(true));
    rig.ui.invoke_browse_scrolled(10, 8);
    assert_eq!(rig.asked().len(), asked);
}

#[test]
fn the_server_back_asks_again_the_page_that_failed() {
    let rig = Rig::new();
    rig.radios(300);
    rig.ui.invoke_browse_scrolled(150, 8);
    let fetch = rig.last();
    rig.reply(&fetch, Err(LmsFailure::NotConnected));
    assert!(rig.data().banner);
    let sent = rig.sink.sent.borrow().len();
    let connected = UiUpdate::Connection(ConnectionState::Connected {
        version: "9".into(),
    });
    rig.screen.borrow_mut().apply(&rig.ui, &connected);
    assert_eq!(rig.sink.sent.borrow().len(), sent + 1);
    let again = rig.last();
    let (UiCommand::Lms(before), UiCommand::Lms(after)) = (&fetch, &again) else {
        panic!("not LMS requests: {fetch:?} {again:?}");
    };
    assert_eq!(before.action, after.action);
    assert!(!rig.data().banner);
}

#[test]
fn back_to_a_level_with_the_covers_just_shown_draws_them_again() {
    let folder = |i: u32| MenuItem {
        text: format!("Folder {i}"),
        icon: Some(CoverRef::Artwork(format!("{i}"))),
        actions: vec![(
            ActionKind::Go,
            command("radios items", &[("item_id", &i.to_string())], true),
        )],
        ..MenuItem::default()
    };
    let rig = Rig::new();
    rig.thumbs
        .ready
        .borrow_mut()
        .extend((0..8).map(|i| CoverRef::Artwork(format!("{i}"))));
    rig.home();
    rig.ui.invoke_browse_open_home(1);
    rig.settle(3, &|start| MenuPage {
        items: (start..8).map(folder).collect(),
        ..page(start, 8)
    });
    rig.ui.invoke_browse_open(0);
    rig.settle(3, &|start| page(start, 8));
    assert!(rig.rows().iter().all(|r| r.has_cover));

    rig.ui.invoke_browse_back();
    assert_eq!(rig.rows()[0].title, "Folder 0");
    assert!(rig.rows().iter().all(|r| r.has_cover));
}
