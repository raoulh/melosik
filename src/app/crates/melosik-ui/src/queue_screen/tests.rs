#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;

use melosik_core::{Busy, ConnectionState, LmsAction, LmsReply, MENU_PAGE, Ticket, UiCommand};
use slint::platform::{PointerEventButton, WindowEvent};

use super::*;
use crate::browse_screen::tests::{BANNER, BOTTOM, GAP, SIZES, at, drag, flick};
use crate::browse_screen::{BrowseScreen, ThumbPixels, wire_browse};
use crate::queue::tests::{page, playing};
use crate::{Capture, Navigator, offscreen_window, render_capture, wire_navigation};

mod beside;
mod edits;
mod together;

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
}

impl Thumbnails for Thumbs {
    fn want(&self, covers: Vec<(CoverRef, u32)>) -> Vec<Arrived> {
        let side = covers.last().map_or(0, |(_, side)| *side);
        let covers = covers.into_iter().map(|(cover, _)| cover).collect();
        self.asked.borrow_mut().push((covers, side));
        Vec::new()
    }
}

fn request(cmd: &UiCommand) -> (Ticket, LmsAction) {
    match cmd {
        UiCommand::Lms(r) => (r.ticket, r.action.clone()),
        other => panic!("not an LMS request: {other:?}"),
    }
}

struct Rig {
    ui: AppWindow,
    sink: Rc<Sink>,
    thumbs: Rc<Thumbs>,
    screen: Rc<RefCell<QueueScreen>>,
    screens: crate::Screens,
    /// Requests already answered or looked at.
    seen: Cell<usize>,
}

impl Rig {
    fn new() -> Self {
        let ui = offscreen_window().unwrap();
        wire_navigation(&ui, Navigator::default());
        let sink = Rc::new(Sink::default());
        let thumbs = Rc::new(Thumbs::default());
        let browse = wire_browse(&ui, BrowseScreen::new(Lang::En, sink.clone(), None));
        let screen = wire_queue(
            &ui,
            QueueScreen::new(Lang::En, sink.clone(), Some(thumbs.clone())),
        );
        let screens = crate::wire_pages(&ui, browse, screen.clone());
        Self {
            ui,
            sink,
            thumbs,
            screen,
            screens,
            seen: Cell::new(0),
        }
    }

    fn player(&self, np: NowPlaying) {
        let update = UiUpdate::NowPlaying(np);
        self.screen.borrow_mut().apply(&self.ui, &update);
    }

    fn update(&self, update: UiUpdate) {
        self.screen.borrow_mut().apply(&self.ui, &update);
    }

    /// The queue requests not looked at yet.
    fn fresh(&self) -> Vec<(Ticket, LmsAction)> {
        let sent = self.sink.sent.borrow();
        let asked = |cmd: &&UiCommand| !matches!(cmd, UiCommand::Drop(_));
        let fresh = sent[self.seen.get()..].iter().filter(asked);
        let out = fresh.map(request).collect();
        self.seen.set(sent.len());
        out
    }

    fn reply(&self, ticket: Ticket, result: Result<LmsReply, LmsFailure>) {
        let answer = LmsAnswer { ticket, result };
        self.screens.answer(&self.ui, answer);
    }

    /// Answers each page request from a queue of `total` tracks, until none is asked.
    fn settle(&self, total: u32, current: Option<u32>) {
        loop {
            let fresh = self.fresh();
            if fresh.is_empty() {
                return;
            }
            for (ticket, action) in fresh {
                if let LmsAction::QueuePage { start, .. } = action {
                    self.reply(ticket, Ok(LmsReply::Queue(page(start, total, current))));
                }
            }
        }
    }

    /// The Queue page of `total` tracks playing `current`, chosen from the menu.
    fn open(&self, current: u32, total: u32) {
        self.player(playing(current, total, 1.0));
        self.ui.invoke_choose(Page::Queue);
        self.ui.invoke_end_slide();
        self.settle(total, Some(current));
        // The window tells a change of page at its next turn.
        crate::render::advance_clock(std::time::Duration::ZERO);
    }

    fn data(&self) -> QueueData {
        self.ui.get_queue_data()
    }

    fn rows(&self) -> Vec<QueueRow> {
        self.ui.get_queue_rows().iter().collect()
    }

    fn row(&self, index: i32) -> QueueRow {
        let first = self.ui.get_queue_first();
        self.rows()[usize::try_from(index - first).unwrap()].clone()
    }

    fn marked(&self) -> Vec<i32> {
        let first = self.ui.get_queue_first();
        (0..)
            .zip(self.rows())
            .filter(|(_, r)| r.current)
            .map(|(i, _)| first + i)
            .collect()
    }

    fn press_row(&self) -> slint::LogicalPosition {
        render_capture(&self.ui, 720, 720).unwrap();
        let theme = self.ui.global::<Theme>();
        let y = theme.get_row_top() + 2.5 * theme.get_row_pitch();
        let position = slint::LogicalPosition::new(360.0, y);
        let button = PointerEventButton::Left;
        self.ui
            .window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        // Past the list's delay, so the press has reached the row.
        render_capture(&self.ui, 720, 720).unwrap();
        position
    }

    fn release(&self, position: slint::LogicalPosition) {
        let button = PointerEventButton::Left;
        self.ui
            .window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
    }
}

#[test]
fn the_queue_shows_its_rows_and_marks_the_current_track() {
    let rig = Rig::new();
    rig.open(2, 6);
    let data = rig.data();
    assert_eq!(data.title, "Queue");
    assert_eq!(data.state, QueueState::Ready);
    assert_eq!(data.total, 6);
    assert!(!data.banner);
    let rows = rig.rows();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0].title, "Track 0");
    assert_eq!(rows[0].artist, "Artist 0");
    assert!(rows[0].loaded && rows[0].available && !rows[0].has_cover);
    assert_eq!(rig.marked(), [2]);
    assert!(!rig.ui.get_page_over());
}

#[test]
fn now_playings_key_opens_the_queue_with_back() {
    let rig = Rig::new();
    rig.player(playing(0, 3, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.settle(3, Some(0));
    rig.ui.invoke_open(Page::Queue);
    rig.ui.invoke_end_slide();
    assert_eq!(rig.ui.get_page(), Page::Queue);
    assert!(rig.ui.get_page_over());
    assert_eq!(rig.data().state, QueueState::Ready);
    assert_eq!(rig.rows().len(), 3);
    rig.ui.invoke_back();
    rig.ui.invoke_end_slide();
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert_eq!(rig.rows().len(), 3, "ready for the next time");
    rig.ui.invoke_choose(Page::Clock);
    rig.ui.invoke_end_slide();
    assert!(rig.rows().is_empty(), "the rows are dropped with the page");
}

#[test]
fn the_page_opens_on_the_current_track() {
    let rig = Rig::new();
    rig.player(playing(250, 500, 1.0));
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    let fresh = rig.fresh();
    assert_eq!(
        fresh.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
        [LmsAction::QueuePage {
            start: 200,
            count: MENU_PAGE
        }]
    );
    let jump = rig.data().jump;
    rig.reply(fresh[0].0, Ok(LmsReply::Queue(page(200, 500, Some(250)))));
    let data = rig.data();
    assert_eq!(data.start, 250);
    assert_ne!(data.jump, jump);
    assert_eq!(rig.row(250).title, "Track 250");
    assert_eq!(rig.marked(), [250]);
    // The list reports the scroll it was sent to; the pages around it are read.
    render_capture(&rig.ui, 720, 720).unwrap();
    rig.settle(500, Some(250));
    assert_eq!(rig.screen.borrow().queue().loaded_pages(), [2, 3]);
}

#[test]
fn the_first_page_gives_the_current_track_when_the_player_state_has_none() {
    let rig = Rig::new();
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    rig.settle(200, Some(120));
    let data = rig.data();
    assert_eq!(data.start, 120);
    assert_eq!(rig.marked(), [120]);
}

#[test]
fn paging_follows_the_scroll_one_request_at_a_time() {
    let rig = Rig::new();
    rig.open(0, 1000);
    assert_eq!(rig.screen.borrow().queue().loaded_pages(), [0]);
    rig.ui.invoke_queue_scrolled(150, 8);
    let fresh = rig.fresh();
    assert_eq!(fresh.len(), 1, "one request at a time");
    assert_eq!(
        fresh[0].1,
        LmsAction::QueuePage {
            start: 100,
            count: MENU_PAGE
        }
    );
    assert_eq!(rig.rows().len(), 24, "the row window keeps its length");
    assert!(!rig.row(150).loaded);
    rig.ui.invoke_queue_scrolled(151, 8);
    assert!(rig.fresh().is_empty());
    rig.reply(fresh[0].0, Ok(LmsReply::Queue(page(100, 1000, None))));
    assert!(rig.row(150).loaded);
    let fresh = rig.fresh();
    assert_eq!(
        fresh[0].1,
        LmsAction::QueuePage {
            start: 200,
            count: MENU_PAGE
        }
    );
    // The covers wanted are those in view, at the layout's side.
    let (covers, side) = rig.thumbs.asked.borrow().last().cloned().unwrap();
    assert_eq!(covers.len(), 8);
    assert_eq!(covers[0], CoverRef::Artwork("c151".into()));
    assert_eq!(side, rig.ui.global::<Theme>().get_br_cover().round() as u32);
}

#[test]
fn a_tap_plays_the_track_and_slides_to_now_playing() {
    let rig = Rig::new();
    rig.open(0, 6);
    rig.ui.invoke_queue_play(4);
    let fresh = rig.fresh();
    assert_eq!(fresh[0].1, LmsAction::QueuePlay(4));
    assert_eq!(rig.ui.get_page(), Page::Queue);
    rig.reply(fresh[0].0, Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert!(rig.ui.get_sliding());
    rig.ui.invoke_end_slide();
    // An answer for the page left changes nothing.
    rig.reply(fresh[0].0, Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
}

#[test]
fn a_failed_play_shows_the_banner_and_keeps_the_rows() {
    let rig = Rig::new();
    rig.open(0, 6);
    rig.ui.invoke_queue_play(1);
    let (t, _) = rig.fresh()[0].clone();
    rig.reply(t, Err(LmsFailure::Failed("Bad index".into())));
    let data = rig.data();
    assert_eq!(rig.ui.get_page(), Page::Queue);
    assert_eq!(data.state, QueueState::Ready);
    assert!(data.banner);
    assert_eq!(data.banner_title, "Couldn’t play");
    assert_eq!(data.banner_sub, "");
    // A new tap clears it.
    rig.ui.invoke_queue_play(2);
    assert!(!rig.data().banner);
    // A full command queue fails at once.
    rig.sink.full.set(true);
    rig.ui.invoke_queue_play(3);
    assert!(rig.data().banner);
    assert_eq!(rig.data().banner_title, "Couldn’t play");
    // A tap past the rows held sends nothing.
    rig.sink.full.set(false);
    rig.fresh();
    rig.ui.invoke_queue_play(-1);
    rig.ui.invoke_queue_play(40);
    assert!(rig.fresh().is_empty());
}

#[test]
fn a_new_playlist_reloads_in_place() {
    let rig = Rig::new();
    rig.open(150, 400);
    rig.ui.invoke_queue_scrolled(146, 8);
    rig.settle(400, Some(150));
    let before = rig.rows().len();
    rig.player(playing(150, 400, 2.0));
    let fresh = rig.fresh();
    assert_eq!(fresh.len(), 1);
    assert!(matches!(fresh[0].1, LmsAction::QueuePage { .. }));
    assert_eq!(rig.data().state, QueueState::Ready);
    assert_eq!(rig.data().start, 150, "the position is kept");
    assert_eq!(rig.rows().len(), before);
    assert!(!rig.row(150).loaded);
    let mut fresh = fresh;
    while let Some((ticket, action)) = fresh.pop() {
        let LmsAction::QueuePage { start, .. } = action else {
            panic!("not a page");
        };
        let mut new = page(start, 400, Some(150));
        for t in &mut new.items {
            t.title = format!("New {}", t.title);
        }
        rig.reply(ticket, Ok(LmsReply::Queue(new)));
        fresh = rig.fresh();
    }
    assert_eq!(rig.row(150).title, "New Track 150");
    // Shorter: the window is clamped by the view, the total follows.
    rig.player(playing(1, 3, 3.0));
    assert_eq!(rig.data().total, 3);
    rig.ui.invoke_queue_scrolled(0, 3);
    let fresh = rig.fresh();
    let [(ticket, LmsAction::QueuePage { start: 0, count })] = fresh.as_slice() else {
        panic!("expected the first page only: {fresh:?}");
    };
    assert_eq!(*count, MENU_PAGE);
    rig.reply(*ticket, Ok(LmsReply::Queue(page(0, 3, Some(1)))));
    assert!(rig.fresh().is_empty());
    assert!((0..3).all(|i| rig.row(i).loaded));
}

#[test]
fn a_moved_index_moves_the_mark_without_a_request() {
    let rig = Rig::new();
    rig.open(2, 6);
    let rows = rig.ui.get_queue_rows();
    rig.player(playing(3, 6, 1.0));
    assert!(rig.fresh().is_empty());
    assert_eq!(rig.marked(), [3]);
    assert_eq!(rig.ui.get_queue_rows().row_count(), rows.row_count());
}

#[test]
fn loading_then_empty_and_its_button_opens_browse() {
    let rig = Rig::new();
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    assert_eq!(rig.data().state, QueueState::Loading);
    rig.settle(0, None);
    let data = rig.data();
    assert_eq!(data.state, QueueState::Empty);
    assert_eq!(data.state_title, "Queue is empty");
    assert_eq!(data.state_sub, "Add tracks from Browse");
    assert_eq!(data.state_action, "Browse");
    // The button lies under the texts; the first tap on it opens Browse.
    render_capture(&rig.ui, 720, 720).unwrap();
    let theme = rig.ui.global::<Theme>();
    let mut y = theme.get_qu_state_top();
    while rig.ui.get_page() == Page::Queue && y < 720.0 {
        let position = slint::LogicalPosition::new(360.0, y);
        let button = PointerEventButton::Left;
        rig.ui
            .window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        rig.release(position);
        y += 8.0;
    }
    assert_eq!(rig.ui.get_page(), Page::Browse);
    tap_left_key(&rig);
    assert_eq!(rig.ui.get_page(), Page::Queue);
    assert!(!rig.ui.get_menu_open());
    // The queue itself was chosen in the menu.
    tap_left_key(&rig);
    assert!(rig.ui.get_menu_open());
}

/// The left key of the header, at the scale of the SPEC.
fn tap_left_key(rig: &Rig) {
    render_capture(&rig.ui, 720, 720).unwrap();
    let position = slint::LogicalPosition::new(60.0, 44.0);
    let button = PointerEventButton::Left;
    rig.ui
        .window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    rig.release(position);
    rig.ui.invoke_end_slide();
}

#[test]
fn the_first_level_of_browse_leads_back_where_it_was_opened() {
    let rig = Rig::new();
    render_capture(&rig.ui, 720, 720).unwrap();
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.ui.invoke_browse();
    rig.ui.invoke_end_slide();
    assert!(rig.ui.get_browse_data().home);
    tap_left_key(&rig);
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert!(!rig.ui.get_menu_open());

    rig.ui.invoke_choose(Page::Browse);
    rig.ui.invoke_end_slide();
    tap_left_key(&rig);
    assert_eq!(rig.ui.get_page(), Page::Browse);
    assert!(rig.ui.get_menu_open(), "chosen in the menu");
}

#[test]
fn an_error_offers_retry() {
    let rig = Rig::new();
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    let (t, _) = rig.fresh()[0].clone();
    rig.reply(t, Err(LmsFailure::Failed("500 Internal".into())));
    let data = rig.data();
    assert_eq!(data.state, QueueState::Error);
    assert_eq!(data.state_title, "Couldn’t load this list");
    assert_eq!(data.state_sub, "");
    assert_eq!(data.state_action, "Retry");
    rig.ui.invoke_queue_retry();
    assert_eq!(rig.fresh().len(), 1);
    assert_eq!(rig.data().state, QueueState::Loading);
}

#[test]
fn a_server_down_shows_where_it_is_and_its_countdown() {
    let rig = Rig::new();
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    let (t, _) = rig.fresh()[0].clone();
    rig.reply(t, Err(LmsFailure::NotConnected));
    rig.screen
        .borrow_mut()
        .set_server(&rig.ui, "lms.local · retry in 5 s".into());
    let data = rig.data();
    assert_eq!(data.state_title, "Server unreachable");
    assert_eq!(data.state_sub, "lms.local · retry in 5 s");
    rig.screen
        .borrow_mut()
        .set_server(&rig.ui, "lms.local · retry in 4 s".into());
    assert_eq!(rig.data().state_sub, "lms.local · retry in 4 s");
    rig.screen
        .borrow_mut()
        .set_server(&rig.ui, "lms.local · retry in 4 s".into());
    let connected = ConnectionState::Connected {
        version: "9.1.2".into(),
    };
    rig.update(UiUpdate::Connection(connected));
    assert_eq!(rig.fresh().len(), 1);
}

#[test]
fn a_page_failing_under_the_rows_shows_the_banner() {
    let rig = Rig::new();
    rig.open(0, 1000);
    rig.ui.invoke_queue_scrolled(150, 8);
    let (t, _) = rig.fresh()[0].clone();
    rig.reply(t, Err(LmsFailure::Busy));
    let data = rig.data();
    assert_eq!(data.state, QueueState::Ready);
    assert!(data.banner);
    assert_eq!(data.banner_title, "Couldn’t load this list");
    // A scroll that keeps the state only redraws the rows.
    rig.ui.invoke_queue_scrolled(151, 8);
    assert!(rig.data().banner);
    rig.ui.invoke_queue_scrolled(500, 8);
    assert!(!rig.data().banner);
    // A full command queue marks the page failed instead of asking again in a loop.
    rig.settle(1000, None);
    rig.sink.full.set(true);
    rig.ui.invoke_queue_scrolled(800, 8);
    assert!(rig.data().banner);
}

#[test]
fn a_slow_queue_says_so_while_it_is_asked_again_and_comes() {
    let rig = Rig::new();
    let second = std::time::Duration::from_secs(1);
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    let (first, _) = rig.fresh()[0].clone();
    crate::render::advance_clock(second * 2);
    assert!(!rig.data().slow);
    rig.reply(first, Err(LmsFailure::TimedOut));
    let (again, _) = rig.fresh()[0].clone();
    assert_eq!(rig.data().state, QueueState::Loading);
    crate::render::advance_clock(second * 2);
    assert!(rig.data().slow);
    assert_eq!(rig.data().state_sub, "The server is slow to answer");
    rig.reply(again, Err(LmsFailure::TimedOut));
    assert!(rig.data().slow, "the wait goes on");
    rig.settle(6, None);
    let data = rig.data();
    assert_eq!(data.state, QueueState::Ready);
    assert!(!data.slow);
    assert_eq!(data.state_sub, "");
}

#[test]
fn a_queue_left_before_it_came_is_taken_back() {
    let rig = Rig::new();
    let open = || {
        rig.ui.invoke_choose(Page::Queue);
        rig.ui.invoke_end_slide();
        UiCommand::Drop(rig.fresh()[0].0)
    };
    let leave = || {
        rig.ui.invoke_choose(Page::Clock);
        rig.ui.invoke_end_slide();
    };
    let drop = open();
    leave();
    assert!(rig.sink.sent.borrow().contains(&drop));
    crate::render::advance_clock(std::time::Duration::from_secs(4));
    assert!(!rig.data().slow, "nobody waits any more");

    let drop = open();
    rig.sink.full.set(true);
    leave();
    assert!(!rig.sink.sent.borrow().contains(&drop));
}

#[test]
fn a_tap_takes_back_the_page_being_read() {
    let rig = Rig::new();
    rig.open(0, 1000);
    rig.ui.invoke_queue_scrolled(150, 8);
    let (page, _) = rig.fresh()[0].clone();
    rig.ui.invoke_queue_play(2);
    assert!(rig.sink.sent.borrow().contains(&UiCommand::Drop(page)));
}

#[test]
fn the_network_banner_keeps_the_rows() {
    let rig = Rig::new();
    rig.open(0, 6);
    rig.update(UiUpdate::Network(false));
    let data = rig.data();
    assert!(data.banner);
    assert_eq!(data.banner_title, "No network");
    assert_eq!(data.state, QueueState::Ready);
    assert_eq!(rig.rows().len(), 6);
    rig.update(UiUpdate::Network(true));
    assert!(!rig.data().banner);
    rig.update(UiUpdate::Volume(3));
}

#[test]
fn an_answer_after_leaving_changes_nothing() {
    let rig = Rig::new();
    rig.player(playing(0, 6, 1.0));
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    let (t, _) = rig.fresh()[0].clone();
    rig.ui.invoke_choose(Page::Clock);
    rig.ui.invoke_end_slide();
    let asked = rig.thumbs.asked.borrow().len();
    rig.reply(t, Ok(LmsReply::Queue(page(0, 6, Some(0)))));
    assert!(rig.rows().is_empty());
    assert_eq!(rig.data().state, QueueState::Loading);
    assert!(rig.fresh().is_empty(), "nothing more is asked");
    assert_eq!(rig.thumbs.asked.borrow().len(), asked);
    // Nor do player changes while hidden.
    rig.player(playing(1, 7, 2.0));
    assert!(rig.fresh().is_empty());
    rig.screen
        .borrow_mut()
        .set_server(&rig.ui, "lms.local".into());
    rig.screen.borrow_mut().thumbs(&rig.ui, Vec::new());
}

#[test]
fn covers_arrive_for_the_rows_in_view_only() {
    let rig = Rig::new();
    rig.open(0, 6);
    let side = rig.ui.global::<Theme>().get_br_cover().round() as u32;
    let pixels = || Some(ThumbPixels::new(side, side));
    rig.screen.borrow_mut().thumbs(
        &rig.ui,
        vec![
            (CoverRef::Artwork("c1".into()), side, pixels()),
            (CoverRef::Artwork("c2".into()), side + 1, pixels()),
            (CoverRef::Artwork("c99".into()), side, pixels()),
            (CoverRef::Artwork("c3".into()), side, None),
        ],
    );
    let rows = rig.rows();
    assert!(rows[1].has_cover);
    assert!(!rows[2].has_cover && !rows[3].has_cover);
    rig.screen.borrow_mut().thumbs(
        &rig.ui,
        vec![(CoverRef::Artwork("c99".into()), side, pixels())],
    );
}

#[test]
fn a_short_page_shows_unavailable_rows() {
    let rig = Rig::new();
    rig.player(playing(0, 6, 1.0));
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    let (t, _) = rig.fresh()[0].clone();
    let mut short = page(0, 6, Some(0));
    short.items.truncate(4);
    rig.reply(t, Ok(LmsReply::Queue(short)));
    let row = rig.row(5);
    assert_eq!(row.title, "Unavailable");
    assert!(row.loaded && !row.available);
}

/// The finger is on row 2 when the list reports a scroll in its first screen: the row under
/// it must stay the same instance, or the release plays nothing.
#[test]
fn a_row_held_while_the_window_moves_still_plays() {
    let rig = Rig::new();
    rig.open(0, 300);
    let position = rig.press_row();
    rig.fresh();
    rig.ui.invoke_queue_scrolled(1, 8);
    rig.ui.invoke_queue_scrolled(2, 8);
    rig.release(position);
    let fresh = rig.fresh();
    assert_eq!(fresh.len(), 1, "the tap was lost");
    assert_eq!(fresh[0].1, LmsAction::QueuePlay(2));
}

/// The playlist changes while a finger rests on row 2: the track under it is no longer the
/// one it pressed, so its release plays nothing.
#[test]
fn a_row_held_across_a_queue_change_plays_nothing() {
    let rig = Rig::new();
    rig.open(0, 300);
    let position = rig.press_row();
    rig.player(playing(0, 300, 2.0));
    rig.settle(300, Some(0));
    rig.release(position);
    assert!(
        rig.fresh().is_empty(),
        "the release played a track of the old list"
    );
    assert_eq!(rig.rows().len(), 24);
}

/// A Queue of 30 tracks on a window of `size`, playing `current`, with the network down.
fn narrowed(size: (u32, u32), current: u32) -> Rig {
    let rig = Rig::new();
    let screen = crate::ScreenInfo {
        width_px: size.0,
        height_px: size.1,
        diagonal_mm: None,
    };
    crate::set_screen(&rig.ui, screen, None);
    render_capture(&rig.ui, size.0, size.1).unwrap();
    rig.open(current, 30);
    rig.update(UiUpdate::Network(false));
    render_capture(&rig.ui, size.0, size.1).unwrap();
    rig
}

/// The track a tap at SPEC height `y` plays.
fn track_at(rig: &Rig, size: (u32, u32), y: f32) -> Option<u32> {
    render_capture(&rig.ui, size.0, size.1).unwrap();
    rig.fresh();
    let position = at(&rig.ui, size, 300.0, y);
    let button = PointerEventButton::Left;
    let window = rig.ui.window();
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    rig.fresh().iter().find_map(|(_, action)| match action {
        LmsAction::QueuePlay(index) => Some(*index),
        _ => None,
    })
}

#[test]
fn with_the_banner_the_last_track_scrolls_clear_of_it() {
    for size in SIZES {
        let rig = narrowed(size, 0);
        drag(&rig.ui, size, 20_000.0);
        rig.settle(30, Some(0));
        let last = track_at(&rig, size, BANNER - GAP - 5.0);
        assert_eq!(last, Some(29), "{size:?}");
    }
}

#[test]
fn the_banner_going_brings_the_queue_at_its_end_back_to_the_bottom() {
    for size in SIZES {
        let rig = narrowed(size, 0);
        drag(&rig.ui, size, 20_000.0);
        rig.settle(30, Some(0));
        let last = track_at(&rig, size, BANNER - GAP - 5.0);
        assert_eq!(last, Some(29), "{size:?}");
        rig.update(UiUpdate::Network(true));
        let last = track_at(&rig, size, BOTTOM - 5.0);
        assert_eq!(last, Some(29), "{size:?}");
    }
}

#[test]
fn a_jump_to_the_last_track_under_the_banner_shows_it_clear_of_it() {
    for size in SIZES {
        let rig = narrowed(size, 0);
        let mut data = rig.data();
        data.start = 29;
        data.jump += 1;
        rig.ui.set_queue_data(data);
        render_capture(&rig.ui, size.0, size.1).unwrap();
        rig.settle(30, Some(0));
        let last = track_at(&rig, size, BANNER - GAP - 5.0);
        assert_eq!(last, Some(29), "{size:?}");
    }
}

#[test]
fn a_language_change_relabels_the_queue_on_screen() {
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

/// Now Playing at rest, its queue read ahead.
fn over_now_playing(current: u32, total: u32) -> Rig {
    let rig = Rig::new();
    rig.player(playing(current, total, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.settle(total, Some(current));
    rig
}

#[test]
fn the_queue_slides_in_with_its_rows_at_the_current_track() {
    let rig = over_now_playing(50, 80);
    assert_eq!(rig.sink.sent.borrow().len(), 1);
    let covers = rig.thumbs.asked.borrow().last().unwrap().0.clone();
    assert!(covers.contains(&CoverRef::Artwork("c50".into())));
    let asked = rig.thumbs.asked.borrow().len();
    let jump = rig.data().jump;

    rig.ui.invoke_open(Page::Queue);
    assert!(rig.ui.get_sliding());
    let first = rig.data();
    assert_eq!((first.state, first.start), (QueueState::Ready, 50));
    assert_eq!(rig.row(50).title, "Track 50");
    assert_eq!(rig.marked(), [50]);
    let titles = |rig: &Rig| {
        rig.rows()
            .iter()
            .map(|r| r.title.clone())
            .collect::<Vec<_>>()
    };
    let before = titles(&rig);
    crate::render::render_after(&rig.ui, 720, 720, std::time::Duration::from_millis(80)).unwrap();
    assert!(rig.ui.get_sliding());
    assert!(rig.fresh().is_empty(), "nothing is asked on its frames");
    assert_eq!(rig.thumbs.asked.borrow().len(), asked);
    assert_eq!(titles(&rig), before);

    rig.ui.invoke_end_slide();
    assert_eq!(rig.data().jump, jump, "the list does not move");
    assert_eq!(rig.row(50).title, "Track 50");
    assert_eq!(rig.sink.sent.borrow().len(), 1);
}

#[test]
fn the_queue_is_asked_once_per_playlist_change_and_only_over_now_playing() {
    let rig = over_now_playing(0, 3);
    let requests = |rig: &Rig| rig.sink.sent.borrow().len();
    assert_eq!(requests(&rig), 1);
    rig.player(playing(1, 3, 1.0));
    assert_eq!(requests(&rig), 1, "the next track is already there");
    assert_eq!((rig.data().start, rig.marked()), (1, vec![1]));
    rig.player(playing(1, 4, 2.0));
    rig.player(playing(1, 4, 2.0));
    assert_eq!(requests(&rig), 2);
    rig.settle(4, Some(1));
    assert_eq!((requests(&rig), rig.rows().len()), (2, 4));

    for (stamp, page) in [(3.0, Page::Settings), (4.0, Page::Clock)] {
        rig.ui.invoke_choose(page);
        rig.ui.invoke_end_slide();
        rig.player(playing(1, 4, stamp));
        assert_eq!(requests(&rig), 2, "{page:?}");
    }
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    assert_eq!(requests(&rig), 3);
}

#[test]
fn the_queue_is_not_asked_at_night() {
    let rig = over_now_playing(0, 3);
    rig.ui.set_asleep(true);
    rig.ui.set_at_rest(true);
    render_capture(&rig.ui, 720, 720).unwrap();
    assert_eq!(rig.ui.get_page(), Page::Clock);
    rig.fresh();
    rig.player(playing(0, 5, 2.0));
    assert!(rig.fresh().is_empty());
    assert!(rig.rows().is_empty());
}

#[test]
fn a_playlist_changed_during_the_slide_is_read_at_its_end() {
    let rig = over_now_playing(0, 3);
    rig.ui.invoke_open(Page::Queue);
    rig.player(playing(0, 5, 2.0));
    assert!(rig.fresh().is_empty());
    assert_eq!(rig.rows().len(), 3);
    rig.ui.invoke_end_slide();
    assert_eq!(rig.data().total, 5);
    let before = rig.sink.sent.borrow().len();
    rig.settle(5, Some(0));
    assert_eq!(rig.sink.sent.borrow().len(), before);
    assert_eq!(rig.rows().len(), 5);
}

#[test]
fn rows_that_come_during_the_slide_replace_the_skeleton_at_its_end() {
    let rig = Rig::new();
    rig.player(playing(2, 6, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.ui.invoke_open(Page::Queue);
    assert_eq!(rig.data().state, QueueState::Loading);
    rig.settle(6, Some(2));
    assert_eq!(
        rig.data().state,
        QueueState::Loading,
        "not on a frame of the slide"
    );
    rig.ui.invoke_end_slide();
    let data = rig.data();
    assert_eq!((data.state, data.start), (QueueState::Ready, 2));
    assert_eq!(rig.row(2).title, "Track 2");
    assert_eq!(rig.sink.sent.borrow().len(), 1, "asked once for both pages");
}

#[test]
fn the_rows_go_when_the_queue_has_left() {
    let rig = Rig::new();
    rig.open(0, 6);
    rig.ui.invoke_back();
    assert!(rig.ui.get_sliding());
    assert_eq!(rig.rows().len(), 6, "still seen while it leaves");
    rig.ui.invoke_end_slide();
    assert!(rig.rows().is_empty());
    assert!(rig.screen.borrow().queue().away());
}

#[test]
fn a_read_ahead_refused_is_asked_again_by_the_queue() {
    let rig = Rig::new();
    rig.sink.full.set(true);
    rig.player(playing(0, 3, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.sink.full.set(false);
    assert!(rig.fresh().is_empty());
    rig.ui.invoke_open(Page::Queue);
    rig.ui.invoke_end_slide();
    rig.settle(3, Some(0));
    assert_eq!(rig.data().state, QueueState::Ready);
}

#[test]
fn a_tap_that_fails_while_the_queue_slides_in_is_told_at_the_end() {
    let failed = |rig: &Rig| {
        let data = rig.data();
        (data.banner, data.banner_title.to_string())
    };
    let told = (true, "Couldn’t play".to_owned());
    // The command queue is full.
    let rig = over_now_playing(0, 6);
    rig.ui.invoke_open(Page::Queue);
    rig.sink.full.set(true);
    rig.ui.invoke_queue_play(2);
    assert!(!rig.data().banner, "not on a frame of the slide");
    rig.sink.full.set(false);
    rig.ui.invoke_end_slide();
    assert_eq!(failed(&rig), told);
    assert_eq!(rig.data().state, QueueState::Ready);

    // The server refuses.
    let rig = over_now_playing(0, 6);
    rig.fresh();
    rig.ui.invoke_open(Page::Queue);
    rig.ui.invoke_queue_play(2);
    let (t, action) = rig.fresh()[0].clone();
    assert_eq!(action, LmsAction::QueuePlay(2));
    rig.reply(t, Err(LmsFailure::Failed("Bad index".into())));
    assert!(!rig.data().banner);
    rig.ui.invoke_end_slide();
    assert_eq!(failed(&rig), told);

    // The next visit starts clean.
    rig.ui.invoke_back();
    rig.ui.invoke_end_slide();
    rig.ui.invoke_open(Page::Queue);
    assert!(!rig.data().banner);
    rig.ui.invoke_end_slide();
    assert!(!rig.data().banner);
}

#[test]
fn a_tap_refused_once_the_queue_has_left_is_not_told_later() {
    let rig = Rig::new();
    rig.open(0, 6);
    rig.ui.invoke_queue_play(3);
    let (t, _) = rig.fresh()[0].clone();
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.reply(t, Err(LmsFailure::Failed("Bad index".into())));
    rig.ui.invoke_open(Page::Queue);
    assert!(!rig.data().banner);
    rig.ui.invoke_end_slide();
    assert!(!rig.data().banner);
}

#[test]
fn a_tap_refused_between_two_other_pages_is_not_told_later() {
    let rig = Rig::new();
    rig.open(0, 6);
    rig.ui.invoke_queue_play(3);
    let (t, _) = rig.fresh()[0].clone();
    for page in [Page::NowPlaying, Page::Clock] {
        rig.ui.invoke_choose(page);
        rig.ui.invoke_end_slide();
    }
    rig.ui.invoke_open_menu();
    rig.ui.invoke_end_slide();
    rig.ui.invoke_choose(Page::Settings);
    assert!(rig.ui.get_sliding());
    rig.reply(t, Err(LmsFailure::Failed("Bad index".into())));
    rig.ui.invoke_end_slide();
    rig.ui.invoke_choose(Page::Queue);
    assert!(!rig.data().banner);
    rig.ui.invoke_end_slide();
    assert!(!rig.data().banner);
}

#[test]
fn an_answer_as_the_queue_slides_away_leaves_the_list_where_it_is() {
    let rig = Rig::new();
    rig.open(5, 60);
    rig.player(playing(5, 60, 2.0));
    let (t, _) = rig.fresh().pop().unwrap();
    let jump = rig.data().jump;
    rig.ui.invoke_open(Page::NowPlaying);
    assert!(rig.ui.get_sliding());
    rig.reply(t, Ok(LmsReply::Queue(page(0, 60, Some(7)))));
    rig.ui.invoke_choose(Page::Queue);
    assert!(rig.ui.get_sliding());
    rig.ui.invoke_end_slide();
    assert_eq!(rig.ui.get_page(), Page::Queue);
    assert_eq!((rig.data().jump, rig.marked()), (jump, vec![7]));
}

#[test]
fn a_read_ahead_lost_with_the_server_is_read_again_when_it_is_back() {
    let rig = Rig::new();
    rig.player(playing(0, 3, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    let (t, _) = rig.fresh()[0].clone();
    rig.reply(t, Err(LmsFailure::NotConnected));
    assert!(rig.fresh().is_empty());
    rig.update(UiUpdate::Connection(ConnectionState::Connected {
        version: "9.1.2".into(),
    }));
    let (t, _) = rig.fresh()[0].clone();
    rig.reply(t, Ok(LmsReply::Queue(page(0, 3, Some(0)))));
    rig.ui.invoke_open(Page::Queue);
    assert_eq!(rig.data().state, QueueState::Ready);
    assert_eq!(rig.row(2).title, "Track 2");
}

#[test]
fn a_page_that_comes_after_now_playing_was_left_does_not_place_the_list() {
    let rig = Rig::new();
    rig.player(playing(2, 60, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    let (t, _) = rig.fresh()[0].clone();
    rig.ui.invoke_choose(Page::Clock);
    rig.ui.invoke_end_slide();
    rig.reply(t, Ok(LmsReply::Queue(page(0, 60, Some(2)))));
    rig.player(playing(40, 60, 1.0));
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    rig.settle(60, Some(40));
    assert_eq!((rig.data().start, rig.marked()), (40, vec![40]));
}

#[test]
fn a_list_scrolled_during_the_slide_keeps_its_rows_after_it() {
    let rig = over_now_playing(5, 250);
    rig.ui.invoke_open(Page::Queue);
    let jump = rig.data().jump;
    rig.ui.invoke_queue_scrolled(190, 8);
    rig.ui.invoke_end_slide();
    rig.settle(250, Some(5));
    assert_eq!(
        rig.data().jump,
        jump,
        "the list stays where the finger put it"
    );
    for i in 190..198 {
        let row = rig.row(i);
        assert!(row.loaded, "row {i}");
        assert_eq!(row.title, format!("Track {i}"));
    }
}

#[test]
fn a_page_read_ahead_with_another_current_track_places_the_list_again() {
    let rig = over_now_playing(2, 60);
    rig.player(playing(2, 60, 2.0));
    let (t, _) = rig.fresh().pop().unwrap();
    rig.reply(t, Ok(LmsReply::Queue(page(0, 60, Some(40)))));
    rig.ui.invoke_open(Page::Queue);
    assert_eq!((rig.data().start, rig.marked()), (40, vec![40]));
    rig.ui.invoke_end_slide();
    assert_eq!((rig.data().start, rig.marked()), (40, vec![40]));
}

#[test]
fn the_read_ahead_resumes_once_a_tap_is_answered_over_now_playing() {
    let rig = Rig::new();
    rig.open(0, 6);
    rig.ui.invoke_queue_play(3);
    let (t, _) = rig.fresh()[0].clone();
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.player(playing(3, 8, 2.0));
    assert!(rig.fresh().is_empty(), "one request at a time");
    rig.reply(t, Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert!(!rig.ui.get_sliding());
    assert_eq!(rig.sink.sent.borrow().len(), rig.seen.get() + 1);
    rig.settle(8, Some(3));
    rig.ui.invoke_open(Page::Queue);
    assert_eq!((rig.data().state, rig.data().total), (QueueState::Ready, 8));
}

#[test]
fn a_language_changed_during_a_slide_is_there_at_the_next_opening() {
    let rig = Rig::new();
    let english = rig.data().title;
    rig.ui.invoke_choose(Page::Settings);
    assert!(rig.ui.get_sliding());
    rig.update(UiUpdate::Settings(melosik_core::SettingsView {
        language: melosik_core::Language::French,
        ..Default::default()
    }));
    assert_eq!(rig.data().title, english);
    rig.ui.invoke_end_slide();
    let french = rig.data().title;
    assert_ne!(french, english);
    rig.ui.invoke_choose(Page::Queue);
    assert_eq!(rig.data().title, french);
}

#[test]
fn the_first_opening_from_the_menu_slides_its_skeleton_in() {
    let rig = Rig::new();
    rig.player(playing(0, 6, 1.0));
    rig.ui.invoke_choose(Page::Queue);
    assert!(rig.ui.get_sliding());
    let data = rig.data();
    assert_eq!(
        (data.state, data.title.as_str()),
        (QueueState::Loading, "Queue")
    );
}

#[test]
fn the_menu_over_the_queue_does_not_ask_a_failed_read_again() {
    let rig = Rig::new();
    rig.player(playing(0, 6, 1.0));
    rig.ui.invoke_choose(Page::Queue);
    rig.ui.invoke_end_slide();
    let (t, _) = rig.fresh()[0].clone();
    rig.reply(t, Err(LmsFailure::Failed("no".into())));
    assert_eq!(rig.data().state, QueueState::Error);
    rig.ui.invoke_open_menu();
    rig.ui.invoke_end_slide();
    rig.ui.invoke_close_menu();
    rig.ui.invoke_end_slide();
    assert_eq!(rig.data().state, QueueState::Error);
    assert!(rig.fresh().is_empty());
}

/// What is drawn over the ground in an area of SPEC pixels: left, right, top, bottom.
fn drawn(rig: &Rig, shot: &Capture, x: [f32; 2], y: [f32; 2]) -> [u32; 4] {
    let size = (shot.width, shot.height);
    let (from, to) = (at(&rig.ui, size, x[0], y[0]), at(&rig.ui, size, x[1], y[1]));
    let ground = shot.pixel(from.x as u32, from.y as u32);
    let mut found = [u32::MAX, 0, u32::MAX, 0];
    for py in from.y as u32..to.y as u32 {
        for px in from.x as u32..to.x as u32 {
            if shot.pixel(px, py) != ground {
                found = [
                    found[0].min(px),
                    found[1].max(px),
                    found[2].min(py),
                    found[3].max(py),
                ];
            }
        }
    }
    found
}

#[test]
fn the_rows_take_the_place_of_their_skeleton() {
    // The second row: its cover, its title, its artist.
    const COVER: ([f32; 2], [f32; 2]) = ([4.0, 116.0], [205.0, 301.0]);
    const LINES: [([f32; 2], [f32; 2]); 2] = [
        ([116.0, 600.0], [220.0, 253.0]),
        ([116.0, 600.0], [253.0, 288.0]),
    ];
    for size in SIZES {
        let rig = Rig::new();
        rig.player(playing(0, 6, 1.0));
        rig.ui.invoke_choose(Page::Queue);
        rig.ui.invoke_end_slide();
        let skeleton = render_capture(&rig.ui, size.0, size.1).unwrap();
        assert_eq!(rig.data().state, QueueState::Loading);
        rig.settle(6, Some(0));
        let rows = render_capture(&rig.ui, size.0, size.1).unwrap();
        assert_eq!(rig.data().state, QueueState::Ready);

        let cover = drawn(&rig, &skeleton, COVER.0, COVER.1);
        assert_eq!(cover, drawn(&rig, &rows, COVER.0, COVER.1), "{size:?}");
        for (x, y) in LINES {
            let bar = drawn(&rig, &skeleton, x, y);
            let text = drawn(&rig, &rows, x, y);
            assert!(bar[0].abs_diff(text[0]) <= 3, "{size:?} {bar:?} {text:?}");
            let middle = |r: [u32; 4]| r[2] + r[3];
            assert!(
                middle(bar).abs_diff(middle(text)) <= 10,
                "{size:?} {bar:?} {text:?}"
            );
        }
    }
}

#[test]
fn a_slide_from_the_menu_turned_round_finds_the_queue_where_it_was_scrolled() {
    let size = (720, 720);
    let rig = Rig::new();
    rig.open(5, 60);
    render_capture(&rig.ui, size.0, size.1).unwrap();
    drag(&rig.ui, size, 700.0);
    let scrolled = render_capture(&rig.ui, size.0, size.1).unwrap();
    rig.ui.invoke_open_menu();
    render_capture(&rig.ui, size.0, size.1).unwrap();

    let part = std::time::Duration::from_millis(50);
    rig.ui.invoke_choose(Page::Settings);
    crate::render::render_after(&rig.ui, size.0, size.1, part).unwrap();
    assert!(rig.ui.get_sliding());
    rig.ui.invoke_back();
    crate::render::render_after(&rig.ui, size.0, size.1, part / 2).unwrap();
    assert!(rig.ui.get_sliding() && rig.ui.get_menu_open());
    // Closed before the end of the slide.
    rig.ui.invoke_close_menu();
    assert_eq!(rig.ui.get_page(), Page::Queue);
    let back = render_capture(&rig.ui, size.0, size.1).unwrap();
    assert!(back.pixels == scrolled.pixels);
}

/// Whether two frames of the page, a little later than the last one, are the same.
fn still(rig: &Rig, size: (u32, u32)) -> bool {
    let shot = |ms| {
        let by = std::time::Duration::from_millis(ms);
        crate::render::render_after(&rig.ui, size.0, size.1, by).unwrap()
    };
    let first = shot(20);
    (0..30).all(|_| shot(100).pixels == first.pixels)
}

#[test]
fn a_flicked_queue_put_at_a_track_stays_there() {
    for size in SIZES {
        let rig = narrowed(size, 0);
        flick(&rig.ui, size);
        assert!(!still(&rig, size), "{size:?}");

        flick(&rig.ui, size);
        let mut data = rig.data();
        data.start = 10;
        data.jump += 1;
        rig.ui.set_queue_data(data);
        rig.settle(30, Some(0));
        assert!(still(&rig, size), "{size:?}");
        assert_eq!(track_at(&rig, size, 105.0), Some(10), "{size:?}");
    }
}

#[test]
fn a_queue_left_while_it_glides_opens_again_at_the_track_that_plays() {
    let size = (720, 720);
    let rig = over_now_playing(50, 80);
    rig.ui.invoke_open(Page::Queue);
    render_capture(&rig.ui, size.0, size.1).unwrap();
    rig.settle(80, Some(50));
    let opened = render_capture(&rig.ui, size.0, size.1).unwrap();
    flick(&rig.ui, size);
    rig.ui.invoke_back();
    // The slide has ended, the glide would not have.
    let part = std::time::Duration::from_secs(1);
    crate::render::render_after(&rig.ui, size.0, size.1, part).unwrap();
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    rig.ui.invoke_open(Page::Queue);
    crate::render::render_after(&rig.ui, size.0, size.1, part).unwrap();
    rig.settle(80, Some(50));
    assert!(still(&rig, size));
    let again = render_capture(&rig.ui, size.0, size.1).unwrap();
    assert!(again.pixels == opened.pixels);
}

#[test]
fn a_track_keeps_its_mark_while_the_server_answers() {
    let rig = Rig::new();
    rig.open(0, 6);
    for result in [Err(LmsFailure::Busy), Ok(LmsReply::Done)] {
        rig.ui.invoke_queue_play(2);
        let (ticket, _) = rig.fresh()[0].clone();
        assert!(rig.row(2).waiting);
        assert!(!rig.row(1).waiting);
        rig.reply(ticket, result);
        assert!(!rig.row(2).waiting);
    }
}
