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

mod flick;
mod opened;
mod search;

#[derive(Default)]
struct Sink {
    sent: RefCell<Vec<UiCommand>>,
    full: Cell<bool>,
    /// No room for a search noted, and room for the rest.
    no_room_for_notes: Cell<bool>,
}

impl CommandSink for Sink {
    fn send(&self, cmd: UiCommand) -> Result<(), Busy> {
        let noted = matches!(cmd, UiCommand::Searched(_));
        if self.full.get() || (noted && self.no_room_for_notes.get()) {
            return Err(Busy);
        }
        self.sent.borrow_mut().push(cmd);
        Ok(())
    }
}

#[derive(Default)]
struct Thumbs {
    asked: RefCell<Vec<(Vec<CoverRef>, u32)>>,
    /// The latest covers asked, each at its side.
    last: RefCell<Vec<(CoverRef, u32)>>,
    ready: RefCell<Vec<CoverRef>>,
}

impl Thumbnails for Thumbs {
    fn want(&self, covers: Vec<(CoverRef, u32)>) -> Vec<Arrived> {
        let ready = self.ready.borrow();
        let out = covers
            .iter()
            .filter(|(c, _)| ready.contains(c))
            .map(|(c, side)| (c.clone(), *side, Some(ThumbPixels::new(*side, *side))))
            .collect();
        *self.last.borrow_mut() = covers.clone();
        let side = covers.last().map_or(0, |(_, side)| *side);
        let covers = covers.into_iter().map(|(cover, _)| cover).collect();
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
    screens: crate::Screens,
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
        let screens = crate::wire_pages(&ui, screen.clone(), queue.clone());
        Self {
            ui,
            sink,
            thumbs,
            screen,
            queue,
            screens,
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
                self.screens.answer(&self.ui, answer);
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
        self.screens.answer(&self.ui, answer);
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
        self.ui.invoke_end_slide();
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
    rig.ui.invoke_end_slide();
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
    assert!(home[3].enabled);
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
fn a_slow_list_says_so_while_it_is_asked_again_and_comes() {
    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(1);
    let second = std::time::Duration::from_secs(1);
    crate::render::advance_clock(second * 2);
    assert_eq!(rig.data().state_sub, "Loading…");
    let first = rig.last();
    rig.reply(&first, Err(LmsFailure::TimedOut));
    assert_ne!(ticket(&rig.last()), ticket(&first), "asked again");
    assert_eq!(rig.data().state, BrowseState::Loading);
    crate::render::advance_clock(second * 2);
    assert_eq!(rig.data().state_sub, "The server is slow to answer");
    let again = rig.last();
    rig.reply(&again, Err(LmsFailure::TimedOut));
    assert_eq!(rig.data().state_sub, "The server is slow to answer");
    let last = rig.last();
    rig.reply(&last, Ok(LmsReply::Menu(page(0, 5))));
    assert_eq!(rig.data().state, BrowseState::Ready);

    // The next list waits from its own start.
    rig.ui.invoke_browse_back();
    rig.ui.invoke_browse_open_home(1);
    assert_eq!(rig.data().state_sub, "Loading…");
}

#[test]
fn a_list_left_before_it_came_is_taken_back() {
    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(1);
    let left = rig.last();
    rig.ui.invoke_browse_back();
    let drop = UiCommand::Drop(ticket(&left));
    assert!(rig.sink.sent.borrow().contains(&drop));

    rig.ui.invoke_browse_open_home(1);
    let left = rig.last();
    rig.sink.full.set(true);
    rig.ui.invoke_browse_back();
    let drop = UiCommand::Drop(ticket(&left));
    assert!(!rig.sink.sent.borrow().contains(&drop));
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
    assert!(!rig.rows().is_empty(), "the page still slides out");
    rig.ui.invoke_end_slide();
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
    rig.reply(&rig.last(), Err(LmsFailure::Busy));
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
    rig.reply(&rig.last(), Err(LmsFailure::Busy));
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
    rig.ui.invoke_end_slide();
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
    rig.ui.invoke_end_slide();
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
    rig.ui.invoke_end_slide();
    rig.reply(&rig.last(), Err(LmsFailure::NotConnected));
    rig.ui.invoke_choose(Page::Clock);
    rig.ui.invoke_end_slide();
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
    rig.ui.invoke_end_slide();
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
    rig.ui.invoke_end_slide();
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

/// A point of the square viewport, in the SPEC's 720×720 coordinates.
pub(crate) fn at(ui: &AppWindow, size: (u32, u32), x: f32, y: f32) -> slint::LogicalPosition {
    let (width, height) = (size.0 as f32, size.1 as f32);
    let side = width.min(height);
    let scale = ui.global::<Theme>().get_scale();
    slint::LogicalPosition::new(
        (width - side) / 2.0 + x * scale,
        (height - side) / 2.0 + y * scale,
    )
}

/// Scrolls by `by` SPEC pixels, further than the list goes when large.
pub(crate) fn drag(ui: &AppWindow, size: (u32, u32), by: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let window = ui.window();
    let button = PointerEventButton::Left;
    // On a cover whatever the number of columns: a first move already out of the list is lost
    // when nothing holds the finger.
    let (x, from) = (420.0, 400.0);
    window.dispatch_event(WindowEvent::PointerPressed {
        position: at(ui, size, x, from),
        button,
    });
    for step in [0.1, 0.5, 1.0, 1.0] {
        crate::render::advance_clock(std::time::Duration::from_millis(200));
        window.dispatch_event(WindowEvent::PointerMoved {
            position: at(ui, size, x, from - by * step),
        });
    }
    crate::render::advance_clock(std::time::Duration::from_millis(200));
    window.dispatch_event(WindowEvent::PointerReleased {
        position: at(ui, size, x, from - by),
        button,
    });
    crate::render_capture(ui, size.0, size.1).unwrap();
    crate::render_capture(ui, size.0, size.1).unwrap();
}

/// A finger that leaves the glass at full speed, in the middle of a list.
pub(crate) fn flick(ui: &AppWindow, size: (u32, u32)) {
    flick_by(ui, size, 60.0);
}

/// The same, `step` pixels of the square every 10 ms.
pub(crate) fn flick_by(ui: &AppWindow, size: (u32, u32), step: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let window = ui.window();
    let button = PointerEventButton::Left;
    let place = |moves: u8| at(ui, size, 420.0, 460.0 - step * f32::from(moves));
    window.dispatch_event(WindowEvent::PointerPressed {
        position: place(0),
        button,
    });
    for moves in 1..=5 {
        crate::render::advance_clock(std::time::Duration::from_millis(10));
        window.dispatch_event(WindowEvent::PointerMoved {
            position: place(moves),
        });
    }
    window.dispatch_event(WindowEvent::PointerReleased {
        position: place(5),
        button,
    });
}

/// A rig on a window of `width`×`height`.
struct Sized {
    rig: Rig,
    size: (u32, u32),
}

impl Sized {
    fn new(width: u32, height: u32) -> Self {
        let rig = Rig::new();
        let screen = crate::ScreenInfo {
            width_px: width,
            height_px: height,
            diagonal_mm: None,
        };
        crate::set_screen(&rig.ui, screen, None);
        let sized = Self {
            rig,
            size: (width, height),
        };
        sized.draw();
        sized
    }

    fn draw(&self) -> crate::Capture {
        crate::render_capture(&self.rig.ui, self.size.0, self.size.1).unwrap()
    }

    /// Stations told apart by their play command.
    fn list(&self, total: u32, grid: bool) {
        self.rig.home();
        self.rig.ui.invoke_browse_open_home(1);
        self.rig.settle(3, &|start| numbered(start, total));
        if grid {
            self.rig.ui.invoke_browse_toggle();
        }
        self.draw();
    }

    fn resize(&mut self, size: (u32, u32)) {
        let info = crate::ScreenInfo {
            width_px: size.0,
            height_px: size.1,
            diagonal_mm: None,
        };
        crate::set_screen(&self.rig.ui, info, None);
        self.size = size;
        self.draw();
    }

    fn network(&self, up: bool) {
        self.rig
            .screen
            .borrow_mut()
            .apply(&self.rig.ui, &UiUpdate::Network(up));
        self.draw();
    }

    fn at(&self, x: f32, y: f32) -> slint::LogicalPosition {
        at(&self.rig.ui, self.size, x, y)
    }

    fn scroll(&self, by: f32) {
        drag(&self.rig.ui, self.size, by);
    }

    fn tap(&self, x: f32, y: f32) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let position = self.at(x, y);
        let button = PointerEventButton::Left;
        let window = self.rig.ui.window();
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
        self.draw();
    }

    /// The number of the station a tap starts, if it starts one.
    fn station_at(&self, x: f32, y: f32) -> Option<u32> {
        let sent = self.rig.sink.sent.borrow().len();
        self.tap(x, y);
        let sent = self.rig.sink.sent.borrow()[sent..].to_vec();
        sent.iter().find_map(|cmd| match cmd {
            UiCommand::Lms(request) => match &request.action {
                LmsAction::Menu { command, .. } => command
                    .params
                    .iter()
                    .find(|p| p.0 == "item")?
                    .1
                    .parse()
                    .ok(),
                _ => None,
            },
            _ => None,
        })
    }

    /// The pixels between the header and the gap above the banner.
    fn above_banner(&self) -> Vec<slint::Rgb8Pixel> {
        self.rows_of(&self.draw())
    }

    fn rows_of(&self, cap: &crate::Capture) -> Vec<slint::Rgb8Pixel> {
        let (top, bottom) = (self.at(0.0, 100.0).y, self.at(0.0, BANNER - GAP).y);
        (top.ceil() as u32..bottom as u32)
            .flat_map(|y| (0..self.size.0).map(move |x| (x, y)))
            .map(|(x, y)| cap.pixel(x, y))
            .collect()
    }
}

fn numbered(start: u32, total: u32) -> MenuPage {
    let mut level = page(start, total);
    for (i, item) in (start..).zip(level.items.iter_mut()) {
        for (_, command) in &mut item.actions {
            command.params.push(("item".to_owned(), i.to_string()));
        }
    }
    level
}

pub(crate) const SIZES: [(u32, u32); 8] = [
    (720, 720),
    (480, 480),
    (1080, 1080),
    (1000, 400),
    (800, 480),
    (1024, 600),
    (1280, 720),
    (1280, 800),
];
// SPEC values at 720×720: the banner's top, the gap, the bottom of the screen.
pub(crate) const BANNER: f32 = 548.0;
pub(crate) const GAP: f32 = 24.0;
pub(crate) const BOTTOM: f32 = 720.0;
/// List and grid, and the room under a row in its line.
const VIEWS: [(bool, f32); 2] = [(false, 3.0), (true, 6.0)];

#[test]
fn with_the_banner_the_last_row_scrolls_clear_of_it() {
    for (width, height) in SIZES {
        for (grid, under) in VIEWS {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            screen.list(30, grid);
            screen.network(false);
            screen.scroll(20_000.0);
            let last = screen.station_at(screen.x_of(29, grid), BANNER - GAP - under - 2.0);
            assert_eq!(last, Some(29), "{at}");
        }
    }
}

#[test]
fn the_banner_going_brings_a_list_at_its_end_back_to_the_bottom() {
    for (width, height) in SIZES {
        for (grid, under) in VIEWS {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            screen.list(30, grid);
            screen.network(false);
            screen.scroll(20_000.0);
            let last = screen.station_at(screen.x_of(29, grid), BANNER - GAP - under - 2.0);
            assert_eq!(last, Some(29), "{at}");
            screen.network(true);
            let last = screen.station_at(screen.x_of(29, grid), BOTTOM - under - 2.0);
            assert_eq!(last, Some(29), "{at}");
        }
    }
}

#[test]
fn a_long_grid_at_its_end_shows_the_same_items_as_a_list() {
    for (width, height) in SIZES {
        let at = format!("{width}x{height}");
        let screen = Sized::new(width, height);
        screen.list(300, true);
        let load = || {
            screen.draw();
            screen.rig.settle(3, &|start| numbered(start, 300));
            screen.draw();
        };
        screen.scroll(100_000.0);
        load();
        screen.rig.ui.invoke_browse_toggle();
        load();
        if screen.rig.ui.get_wide() {
            // The end of the third line from the last at the top of the view.
            let first = screen.station_at(LEFT, screen.rows_top() + 5.0);
            assert_eq!(first, Some(300 - 3 * screen.columns().0), "{at}");
        } else {
            let last = screen.station_at(300.0, BOTTOM - 3.0 - 2.0);
            assert_eq!(last, Some(299), "{at}");
        }
    }
}

#[test]
fn a_list_scrolled_to_its_middle_does_not_move_with_the_banner() {
    for (width, height) in SIZES {
        for (grid, _) in VIEWS {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            screen.list(30, grid);
            let top = screen.above_banner();
            screen.scroll(700.0);
            let middle = screen.above_banner();
            assert!(top != middle, "not scrolled, {at}");
            screen.network(false);
            assert!(screen.above_banner() == middle, "banner come, {at}");
            screen.network(true);
            assert!(screen.above_banner() == middle, "banner gone, {at}");
        }
    }
}

#[test]
fn a_list_shorter_than_the_room_above_the_banner_does_not_scroll() {
    for (width, height) in SIZES {
        let screen = Sized::new(width, height);
        screen.list(4, false);
        screen.network(false);
        let still = screen.above_banner();
        screen.scroll(300.0);
        assert!(screen.above_banner() == still, "{width}x{height}");
    }
}

#[test]
fn a_home_row_under_the_banner_scrolls_into_reach() {
    for (width, height) in SIZES {
        let at = format!("{width}x{height}");
        let screen = Sized::new(width, height);
        screen.rig.home();
        let still = screen.above_banner();
        screen.scroll(300.0);
        assert!(screen.above_banner() == still, "nothing hidden, {at}");
        screen.network(false);
        screen.scroll(300.0);
        assert!(screen.above_banner() != still, "not scrolled, {at}");
        // Favorites, where Radios stands before the scroll.
        screen.tap(300.0, 290.0);
        screen.rig.settle(3, &|_| page(0, 0));
        assert_eq!(screen.rig.data().title, "Favorites", "{at}");
    }
}

#[test]
fn a_language_change_relabels_browse_on_screen() {
    let rig = Rig::new();
    let change = |language| {
        let settings = melosik_core::SettingsView {
            language,
            ..Default::default()
        };
        rig.screen
            .borrow_mut()
            .apply(&rig.ui, &UiUpdate::Settings(settings));
        rig.data().title
    };
    use melosik_core::Language::{English, French};
    let french = change(French);
    let english = change(English);
    assert_ne!(english, french);
    assert!(!english.is_empty());
    assert_eq!(change(English), english);
    assert_eq!(change(French), french);
}

/// Rows that open a level of the same kind, told apart by their command.
fn folders(start: u32, total: u32) -> MenuPage {
    let folder = |i: u32| MenuItem {
        text: format!("Folder {i}"),
        icon: Some(CoverRef::Artwork(format!("{i}"))),
        actions: vec![(
            ActionKind::Go,
            command("radios items", &[("item", &i.to_string())], true),
        )],
        ..MenuItem::default()
    };
    MenuPage {
        items: (start..total.min(start + MENU_PAGE)).map(folder).collect(),
        ..page(start, total)
    }
}

impl Sized {
    /// Answers what was asked for a first level of `parent` folders and for those under it,
    /// of `child` folders each.
    fn serve(&self, parent: u32, child: u32) {
        let mut done = 0;
        loop {
            self.draw();
            let sent = self.rig.sink.sent.borrow()[done..].to_vec();
            if sent.is_empty() {
                return;
            }
            done += sent.len();
            for cmd in sent {
                let UiCommand::Lms(request) = &cmd else {
                    continue;
                };
                if let LmsAction::Menu { command, start, .. } = &request.action {
                    let under = command.params.iter().any(|p| p.0 == "item");
                    let total = if under { child } else { parent };
                    self.rig
                        .reply(&cmd, Ok(LmsReply::Menu(folders(*start, total))));
                }
            }
        }
    }

    fn folders(&self, total: u32, grid: bool) {
        self.rig.home();
        self.rig.ui.invoke_browse_open_home(1);
        self.serve(total, total);
        if self.rig.data().grid != grid {
            self.rig.ui.invoke_browse_toggle();
        }
        self.serve(total, total);
        assert_eq!(self.rig.data().grid, grid);
    }

    /// A length of the theme, in the pixels of the SPEC.
    fn spec(&self, length: f32) -> f32 {
        length / (self.at(0.0, 1.0).y - self.at(0.0, 0.0).y)
    }

    fn pitch(&self, grid: bool) -> f32 {
        let theme = self.rig.ui.global::<Theme>();
        self.spec(match (grid, self.rig.ui.get_wide()) {
            (true, true) => theme.get_br_wide_cell_pitch_y(),
            (true, false) => theme.get_br_cell_pitch_y(),
            (false, _) => theme.get_row_pitch(),
        })
    }

    /// The header of an opened list stands beside its rows.
    fn beside(&self) -> bool {
        let head = self.rig.ui.get_browse_head();
        self.rig.ui.get_wide() && (head.shown || head.unread)
    }

    /// The covers of a line by the SPEC: how many, the left of the first one and the step from
    /// one to the next, in the pixels of the square.
    fn columns(&self) -> (u32, f32, f32) {
        if !self.rig.ui.get_wide() {
            return (3, 24.0, 232.0);
        }
        let width = 720.0 + 2.0 * margin(self.size);
        let (left, room) = if self.beside() {
            (348.0, width - 372.0)
        } else {
            (24.0, width - 48.0)
        };
        let count = (1..=5_u8)
            .rev()
            .find(|n| f32::from(*n) * 232.0 - 24.0 <= room)
            .unwrap();
        let gap = (room - f32::from(count) * 208.0) / f32::from(count - 1);
        (count.into(), left - margin(self.size), 208.0 + gap)
    }

    fn per_line(&self, grid: bool) -> u32 {
        if grid { self.columns().0 } else { 1 }
    }

    /// The middle of the cover of `item` in the grid, a point of any row in the list.
    fn x_of(&self, item: u32, grid: bool) -> f32 {
        let (count, left, step) = self.columns();
        if grid {
            left + (item % count) as f32 * step + 104.0
        } else if self.beside() {
            left + LEFT
        } else {
            LEFT
        }
    }

    /// The top of the rows when they scroll under nothing.
    fn rows_top(&self) -> f32 {
        if self.beside() { 207.0 } else { 100.0 }
    }

    /// The first whole line in view, when a third of the one above is out of it.
    fn first_line(&self, grid: bool) -> f32 {
        self.rows_top() + 0.8 * self.pitch(grid)
    }

    /// The offset of the pages asked since the first `sent` requests.
    fn starts(&self, sent: usize) -> Vec<u32> {
        let start = |cmd: &UiCommand| match cmd {
            UiCommand::Lms(request) => match &request.action {
                LmsAction::Menu { start, .. } => Some(*start),
                _ => None,
            },
            _ => None,
        };
        self.rig.sink.sent.borrow()[sent..]
            .iter()
            .filter_map(start)
            .collect()
    }

    fn sent(&self) -> usize {
        self.rig.sink.sent.borrow().len()
    }

    fn depth(&self) -> usize {
        self.rig.screen.borrow().browse().depth()
    }
}

/// The first column of the grid of the square, also on the row of the list.
const LEFT: f32 = 100.0;

#[test]
fn back_shows_each_level_where_it_was_left() {
    for (width, height) in SIZES {
        for grid in [false, true] {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            screen.folders(1000, grid);
            let per_line = screen.per_line(grid);
            let lines = 900 / per_line.max(3);
            screen.scroll((lines as f32 + 0.3) * screen.pitch(grid));
            screen.serve(1000, 400);
            let first = screen.above_banner();
            let row = screen.station_at(screen.x_of(0, grid), screen.first_line(grid));
            let line = (lines + 1) * per_line;
            assert_eq!(row, Some(line), "{at}");
            screen.serve(1000, 400);
            assert_eq!(screen.rig.rows()[0].title, "Folder 0", "{at}");

            screen.scroll(50.3 * screen.pitch(grid));
            screen.serve(1000, 400);
            let second = screen.above_banner();
            let row = screen.station_at(screen.x_of(0, grid), screen.first_line(grid));
            assert_eq!(row, Some(51 * per_line), "{at}");
            screen.serve(1000, 400);
            assert_eq!(screen.depth(), 3, "{at}");

            // The first frame drawn after each step.
            let sent = screen.sent();
            screen.rig.ui.invoke_browse_back();
            assert!(screen.above_banner() == second, "second level, {at}");
            screen.rig.ui.invoke_browse_back();
            assert!(screen.above_banner() == first, "first level, {at}");
            assert_eq!(screen.starts(sent), [] as [u32; 0], "{at}");
            let row = screen.station_at(screen.x_of(0, grid), screen.first_line(grid));
            assert_eq!(row, Some(line), "{at}");
        }
    }
}

/// A view across the first page and the second, which is not read yet.
fn across_two_pages(screen: &Sized, grid: bool) {
    screen.folders(1000, grid);
    let above = 99 / screen.per_line(grid) - 1;
    screen.scroll((above as f32 + 0.3) * screen.pitch(grid));
    screen.draw();
    assert!(screen.rig.rows().iter().any(|r| r.loaded));
    assert!(screen.rig.rows().iter().any(|r| !r.loaded));
}

#[test]
fn back_asks_first_the_pages_missing_around_the_place() {
    for (width, height) in SIZES {
        for grid in [false, true] {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            across_two_pages(&screen, grid);
            let left = screen.above_banner();
            let row = screen.station_at(screen.x_of(99, grid), screen.first_line(grid));
            assert_eq!(row, Some(99), "{at}");
            assert_eq!(screen.depth(), 2, "{at}");

            // The page of the level left is still on its way.
            let sent = screen.sent();
            screen.rig.ui.invoke_browse_back();
            assert_eq!(screen.starts(sent), [100], "{at}");
            assert!(screen.above_banner() == left, "skeletons, {at}");
            screen.serve(1000, 1000);
            assert!(!screen.starts(sent).contains(&0), "{at}");
            let row = screen.station_at(screen.x_of(99, grid), screen.first_line(grid));
            assert_eq!(row, Some(99), "{at}");
        }
    }
}

#[test]
fn a_level_shorter_on_the_way_back_shows_its_last_rows() {
    for (width, height) in SIZES {
        for (grid, under) in VIEWS {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            across_two_pages(&screen, grid);
            let row = screen.station_at(screen.x_of(99, grid), screen.first_line(grid));
            assert_eq!(row, Some(99), "{at}");
            screen.rig.ui.invoke_browse_back();
            screen.serve(102, 102);
            assert_eq!(screen.rig.data().total, 102, "{at}");
            let last = screen.station_at(screen.x_of(101, grid), BOTTOM - under - 2.0);
            assert_eq!(last, Some(101), "{at}");
        }
    }
}

#[test]
fn the_home_keeps_its_place_under_a_level() {
    for (width, height) in SIZES {
        let at = format!("{width}x{height}");
        let screen = Sized::new(width, height);
        screen.rig.home();
        let top = screen.above_banner();
        screen.network(false);
        screen.scroll(300.0);
        let scrolled = screen.above_banner();
        assert!(scrolled != top, "not scrolled, {at}");
        screen.tap(300.0, 290.0);
        assert_eq!(screen.depth(), 1, "{at}");
        screen.rig.ui.invoke_browse_back();
        assert!(screen.above_banner() == scrolled, "{at}");

        // Nothing is hidden any more once the banner is gone.
        screen.tap(300.0, 290.0);
        screen.network(true);
        screen.rig.ui.invoke_browse_back();
        assert!(screen.above_banner() == top, "{at}");
    }
}

#[test]
fn the_first_opening_slides_its_skeleton_in() {
    let rig = Rig::new();
    rig.ui.invoke_choose(Page::Browse);
    assert!(rig.ui.get_sliding());
    let first = rig.data();
    assert_eq!(first.state, BrowseState::Loading);
    assert!(first.home && !first.title.is_empty());
    rig.ui.invoke_end_slide();
    assert_eq!(rig.data().state, BrowseState::Loading);
    rig.settle(3, &|_| page(0, 0));
    assert_eq!(rig.data().state, BrowseState::Ready);
}

#[test]
fn a_root_menu_that_failed_slides_its_skeleton_in_the_next_time() {
    let rig = Rig::new();
    rig.ui.invoke_choose(Page::Browse);
    rig.ui.invoke_end_slide();
    rig.reply(&rig.last(), Err(LmsFailure::Failed("no".into())));
    assert_eq!(rig.data().state, BrowseState::Error);
    // Only the menu moved: the failure stays.
    let sent = rig.sink.sent.borrow().len();
    rig.ui.invoke_open_menu();
    rig.ui.invoke_end_slide();
    rig.ui.invoke_close_menu();
    rig.ui.invoke_end_slide();
    assert_eq!(rig.data().state, BrowseState::Error);
    assert_eq!(rig.sink.sent.borrow().len(), sent);

    rig.ui.invoke_choose(Page::Clock);
    rig.ui.invoke_end_slide();
    rig.ui.invoke_choose(Page::Browse);
    assert!(rig.ui.get_sliding());
    assert_eq!(rig.data().state, BrowseState::Loading);
    rig.ui.invoke_end_slide();
    assert_eq!(rig.sink.sent.borrow().len(), sent + 1);
}

#[test]
fn what_changed_during_a_slide_is_there_at_the_next_opening() {
    let rig = Rig::new();
    let english = rig.data().title;
    let apply = |update| rig.screen.borrow_mut().apply(&rig.ui, &update);
    rig.ui.invoke_choose(Page::Settings);
    assert!(rig.ui.get_sliding());
    apply(UiUpdate::Settings(melosik_core::SettingsView {
        language: melosik_core::Language::French,
        ..Default::default()
    }));
    apply(UiUpdate::Network(false));
    assert_eq!(
        (rig.data().title, rig.data().banner),
        (english.clone(), false)
    );
    rig.ui.invoke_end_slide();
    rig.ui.invoke_choose(Page::Browse);
    assert!(rig.ui.get_sliding());
    assert_ne!(rig.data().title, english);
    assert!(rig.data().banner);
}

#[test]
fn a_slide_from_the_menu_turned_round_finds_the_level_where_it_was_scrolled() {
    let part = std::time::Duration::from_millis(50);
    let screen = Sized::new(720, 720);
    screen.folders(100, false);
    screen.scroll(30.3 * screen.pitch(false));
    screen.serve(100, 100);
    let scrolled = screen.above_banner();
    let ui = &screen.rig.ui;
    ui.invoke_open_menu();
    crate::render_capture(ui, 720, 720).unwrap();
    ui.invoke_choose(Page::Settings);
    crate::render::render_after(ui, 720, 720, part).unwrap();
    assert!(ui.get_sliding());
    ui.invoke_back();
    ui.invoke_close_menu();
    assert_eq!(ui.get_page(), Page::Browse);
    assert!(screen.above_banner() == scrolled);
}

#[test]
fn a_page_built_with_a_level_open_is_placed_where_the_level_is() {
    let screen = Sized::new(720, 720);
    screen.folders(100, false);
    let top = screen.above_banner();
    let above = 30.0 * screen.pitch(false);
    screen.scroll(above);
    screen.serve(100, 100);
    let scrolled = screen.above_banner();
    assert!(scrolled != top);
    let ui = &screen.rig.ui;
    let here = crate::ListPlace {
        above,
        item: 30,
        part: 0.0,
        width: 720.0,
        scale: 1.0,
        grid: false,
    };
    // The height counts for the size it was read at, the item for any other.
    let elsewhere = crate::ListPlace {
        above: 17.0,
        width: 1280.0,
        ..here.clone()
    };
    for start in [here, elsewhere] {
        ui.set_page(Page::Clock);
        screen.draw();
        ui.set_browse_data(BrowseData {
            start,
            ..screen.rig.data()
        });
        ui.set_page(Page::Browse);
        assert!(screen.above_banner() == scrolled);
    }
}

#[test]
fn a_row_keeps_its_mark_while_the_server_answers() {
    let rig = Rig::new();
    rig.radios(5);
    for result in [Err(LmsFailure::Busy), Ok(LmsReply::Done)] {
        rig.ui.invoke_browse_open(2);
        let play = rig.last();
        let marked: Vec<bool> = rig.rows().iter().map(|r| r.waiting).collect();
        assert_eq!(marked, [false, false, true, false, false]);
        rig.reply(&play, result);
        assert!(rig.rows().iter().all(|r| !r.waiting));
    }
}

/// `total` stations once the row `gone` was removed.
fn without(gone: u32, start: u32, total: u32) -> MenuPage {
    let mut level = numbered(0, total + 1);
    level.items.remove(gone as usize);
    level.offset = start;
    level.total = total;
    level
}

impl Sized {
    fn reread(&self) {
        self.rig.screen.borrow_mut().reread(&self.rig.ui);
    }

    /// The middle of the second row.
    fn second_row(&self) -> (f32, f32) {
        (LEFT, self.first_line(false) + self.pitch(false))
    }

    fn press(&self) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let (x, y) = self.second_row();
        self.rig
            .ui
            .window()
            .dispatch_event(WindowEvent::PointerPressed {
                position: self.at(x, y),
                button: PointerEventButton::Left,
            });
        // Past the list's delay, so the press has reached the row.
        self.draw();
    }

    fn release(&self) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let (x, y) = self.second_row();
        self.rig
            .ui
            .window()
            .dispatch_event(WindowEvent::PointerReleased {
                position: self.at(x, y),
                button: PointerEventButton::Left,
            });
        self.draw();
    }
}

#[test]
fn a_tap_on_a_list_read_again_acts_on_the_item_shown() {
    let screen = Sized::new(720, 720);
    let (x, y) = screen.second_row();
    screen.list(30, false);
    let rows = screen.rig.rows();
    screen.reread();
    screen.draw();
    assert!(screen.rig.rows() == rows, "the old rows stay");
    assert_eq!(screen.station_at(x, y), Some(1), "the item removed");

    let screen = Sized::new(720, 720);
    screen.list(30, false);
    screen.reread();
    let page = without(1, 0, 29);
    screen
        .rig
        .reply(&screen.rig.last(), Ok(LmsReply::Menu(page)));
    screen.draw();
    assert_eq!(screen.rig.data().total, 29);
    assert_eq!(screen.rig.rows()[1].title, "Station 2");
    assert_eq!(screen.station_at(x, y), Some(2));
}

#[test]
fn a_finger_held_on_a_list_read_again_opens_only_the_item_it_pressed() {
    for removed in [false, true] {
        let screen = Sized::new(720, 720);
        screen.list(30, false);
        let covers = screen.rig.asked().len();
        screen.press();
        screen.reread();
        let page = if removed {
            without(1, 0, 29)
        } else {
            numbered(0, 30)
        };
        screen
            .rig
            .reply(&screen.rig.last(), Ok(LmsReply::Menu(page)));
        screen.draw();
        let sent = screen.sent();
        if !removed {
            assert_eq!(screen.rig.asked().len(), covers, "no cover asked again");
        }
        screen.release();
        assert_eq!(screen.sent(), sent + usize::from(!removed));
    }
}

#[test]
fn a_finger_held_near_the_end_opens_no_other_row_when_the_last_one_goes() {
    let screen = Sized::new(720, 720);
    screen.list(30, false);
    screen.scroll(20.0 * screen.pitch(false));
    screen.draw();
    let first = screen.rig.ui.get_browse_first();
    screen.press();
    screen.reread();
    let page = without(29, 0, 29);
    screen
        .rig
        .reply(&screen.rig.last(), Ok(LmsReply::Menu(page)));
    screen.draw();
    assert_eq!(screen.rig.data().total, 29);
    assert_eq!(screen.rig.ui.get_browse_first(), first - 1);
    let sent = screen.sent();
    screen.release();
    assert_eq!(screen.sent(), sent);
}

#[test]
fn a_list_whose_reading_is_refused_stays_under_the_banner() {
    let screen = Sized::new(720, 720);
    screen.list(30, false);
    let rows = screen.rig.rows();
    screen.reread();
    let sent = screen.sent();
    screen.rig.reply(&screen.rig.last(), Err(LmsFailure::Busy));
    screen.draw();
    assert!(screen.rig.rows() == rows);
    let data = screen.rig.data();
    assert_eq!((data.state, data.total), (BrowseState::Ready, 30));
    assert!(data.banner);
    assert_eq!(screen.sent(), sent, "not asked in a loop");
}

/// The square is centered in a wide window: its coordinates go on to both edges.
fn margin(size: (u32, u32)) -> f32 {
    (720.0 * size.0 as f32 / size.1 as f32 - 720.0) / 2.0
}

#[test]
fn a_row_of_the_wide_list_answers_from_edge_to_edge() {
    for size in crate::scenes::WIDE_SIZES {
        let ends = [4.0 - margin(size), LEFT, 716.0 + margin(size)];
        for x in ends {
            let screen = Sized::new(size.0, size.1);
            screen.list(300, false);
            for line in [0_u8, 4] {
                // A row stands in the middle of its 103.
                let y = 151.5 + 103.0 * f32::from(line);
                for y in [y, y - 49.0, y + 49.0] {
                    let row = screen.station_at(x, y);
                    assert_eq!(row, Some(line.into()), "{size:?} {x} {y}");
                }
                let between = screen.station_at(x, y + 51.5);
                assert_eq!(between, None, "{size:?} {x} {y}");
            }
        }
    }
}

/// The gap between two covers, and what is on both sides of it, in each column.
#[test]
fn each_column_of_the_wide_grid_answers_and_the_gaps_between_do_not() {
    for size in crate::scenes::WIDE_SIZES {
        let screen = Sized::new(size.0, size.1);
        screen.list(300, true);
        let (count, left, step) = screen.columns();
        let expected = if size == (1280, 800) { 4 } else { 5 };
        assert_eq!(count, expected, "{size:?}");
        let end = left + (count - 1) as f32 * step + 208.0;
        assert!((end + 24.0 - 720.0 - margin(size)).abs() < 0.1, "{size:?}");
        for (line, y) in [(0, 100.0), (1, 392.0)] {
            for column in 0..count {
                let x = left + column as f32 * step;
                let item = Some(line * count + column);
                for (x, y) in [(3.0, 3.0), (205.0, 3.0), (3.0, 280.0), (205.0, 280.0)]
                    .map(|(dx, dy)| (x + dx, y + dy))
                {
                    assert_eq!(screen.station_at(x, y), item, "{size:?} {x} {y}");
                }
                for x in [x - 3.0, x + 211.0] {
                    assert_eq!(screen.station_at(x, y + 100.0), None, "{size:?} {x}");
                }
            }
        }
    }
}

#[test]
fn the_toggle_of_a_wide_page_moves_nothing_of_the_header() {
    for size in crate::scenes::WIDE_SIZES {
        let screen = Sized::new(size.0, size.1);
        let header = || -> Vec<slint::Rgb8Pixel> {
            let shown = screen.draw();
            let right = screen.at(616.0 + margin(size), 0.0).x as u32;
            let bottom = screen.at(0.0, 88.0).y as u32;
            (0..bottom)
                .flat_map(|y| (0..right).map(move |x| (x, y)))
                .map(|(x, y)| shown.pixel(x, y))
                .collect()
        };
        screen.list(300, false);
        let list = header();
        for grid in [true, false] {
            screen.tap(660.0 + margin(size), 44.0);
            assert_eq!(screen.rig.data().grid, grid, "{size:?}");
            assert!(header() == list, "{size:?}");
        }
    }
}

/// How many lines a grid fills, and whether its last cover is reached at its end.
#[test]
fn a_wide_grid_of_any_length_shows_its_last_cover() {
    for size in crate::scenes::WIDE_SIZES {
        let count = Sized::new(size.0, size.1).columns().0;
        for total in [1, count - 1, count, count + 1, 40 * count + 1] {
            let at = format!("{size:?} {total}");
            let screen = Sized::new(size.0, size.1);
            screen.list(total, true);
            let top = screen.above_banner();
            screen.scroll(100_000.0);
            screen.rig.settle(3, &|start| numbered(start, total));
            assert_eq!(screen.above_banner() == top, total <= 2 * count, "{at}");
            let (x, last) = (screen.x_of(total - 1, true), total - 1);
            let lines = total.div_ceil(count);
            let y = if total <= 2 * count {
                100.0 + (lines as f32 - 0.5) * 292.0
            } else {
                BOTTOM - 146.0
            };
            assert_eq!(screen.station_at(x, y), Some(last), "{at}");
            let after = if total % count == 0 {
                (x, y + 292.0)
            } else {
                (screen.x_of(total, true), y)
            };
            if after.1 < BOTTOM {
                assert_eq!(screen.station_at(after.0, after.1), None, "{at}");
            }
        }
    }
}

#[test]
fn a_list_keeps_its_rows_when_the_window_changes_size() {
    for grid in [false, true] {
        let mut screen = Sized::new(720, 720);
        screen.list(300, grid);
        screen.scroll(52.3 * screen.pitch(grid));
        screen.rig.settle(3, &|start| numbered(start, 300));
        // First of its line at three and four a line, not at five.
        let item = if grid { 156 } else { 52 };
        // Twice: what each size rounds must not add up.
        for size in SIZES.into_iter().chain(SIZES) {
            screen.resize(size);
            let y = screen.rows_top() + 0.35 * screen.pitch(grid);
            let row = screen.station_at(screen.x_of(item, grid), y);
            assert_eq!(row, Some(item), "{size:?} grid {grid}");
        }
        // The line at the top is the first one of the square again.
        screen.resize((720, 720));
        let y = screen.first_line(grid);
        let row = screen.station_at(LEFT, y);
        assert_eq!(row, Some(if grid { 159 } else { 53 }));
    }
}

/// Another item of the top line than the first would bring the square a line too low.
#[test]
fn a_wide_grid_scrolled_gives_its_top_line_to_the_square() {
    for size in crate::scenes::WIDE_SIZES {
        let mut screen = Sized::new(size.0, size.1);
        screen.list(300, true);
        screen.scroll(20.3 * screen.pitch(true));
        screen.rig.settle(3, &|start| numbered(start, 300));
        let first = 20 * screen.columns().0;
        let mut shown = |size, item| {
            screen.resize(size);
            let y = screen.rows_top() + 0.35 * screen.pitch(true);
            let row = screen.station_at(screen.x_of(item, true), y);
            assert_eq!(row, Some(item), "{size:?}");
        };
        shown((720, 720), first);
        shown(size, first);
    }
}

#[test]
fn a_window_of_another_size_asks_the_covers_at_their_new_side() {
    let mut screen = Sized::new(1280, 720);
    screen.list(300, true);
    let side = |screen: &Sized| screen.rig.asked().last().unwrap().1;
    assert_eq!(side(&screen), 208);
    screen.resize((1024, 600));
    assert_eq!(side(&screen), 173);
}
