//! No command that names a track by its index leaves while the indexes may be out of date.

use melosik_core::{ConnectionState, LmsAction};

use super::queue::track_menu;
use super::*;
use crate::queue::tests::{listed, playing};

const ALL: [u32; 5] = [0, 1, 2, 3, 4];

impl Rig {
    /// The player plays track `id`, at `index` of a queue of `tracks`.
    pub(super) fn plays(&self, id: i64, index: u32, tracks: u32, stamp: f64) {
        let track = Track {
            id: Some(id),
            ..Track::default()
        };
        let np = NowPlaying {
            track: Some(track),
            ..playing(index, tracks, stamp)
        };
        self.screens.apply(&self.ui, &UiUpdate::NowPlaying(np));
    }

    /// The menu asked last: pages of the queue may be asked after it.
    fn last_menu(&self) -> LmsRequest {
        let sent = self.sink.sent.borrow();
        let menus = |r: &&LmsRequest| matches!(r.action, LmsAction::ItemMenu(_));
        sent.iter().rev().find(menus).cloned().unwrap()
    }

    /// LMS gives the menu asked last, of track `track` at `index`.
    pub(super) fn gives_menu(&self, track: i64, index: u32) {
        let asked = self.last_menu();
        let of = MenuOf::Queued { track, index };
        assert_eq!(asked.action, LmsAction::ItemMenu(of));
        self.answer(&asked, Ok(LmsReply::ItemMenu(track_menu())));
    }

    /// The sheet of Now Playing, up with its menu: track 0, second of three.
    pub(super) fn now_menu() -> Self {
        let rig = Self::new();
        rig.plays(0, 1, 3, 1.0);
        rig.playing(Some(0));
        rig.ui.invoke_now_menu();
        rig.up();
        rig.gives_menu(0, 1);
        assert_eq!(rig.ui.get_sheet().state, SheetState::Ready);
        rig
    }

    pub(super) fn row_dims(&self) -> Vec<bool> {
        self.ui.get_sheet_rows().iter().map(|r| r.dim).collect()
    }

    /// Whether a tap on the third row of the list plays it.
    pub(super) fn third_plays(&self) -> bool {
        let sent = self.sent();
        self.ui.invoke_queue_play(2);
        let last = self.last();
        self.sent() == sent + 1 && last.action == LmsAction::QueuePlay(2)
    }

    /// Answers the page asked last: Now Playing may have asked it before its menu.
    pub(super) fn reads_ahead(&self, ids: &[u32]) {
        let asked = {
            let sent = self.sink.sent.borrow();
            let pages = |r: &&LmsRequest| matches!(r.action, LmsAction::QueuePage { .. });
            sent.iter().rev().find(pages).cloned().unwrap()
        };
        self.answer(&asked, Ok(LmsReply::Queue(listed(ids, 0))));
    }

    /// Answers every page of the queue asked, in order.
    fn reads_all(&self, ids: &[u32]) {
        let mut done = 0;
        while let Some(request) = {
            let sent = self.sink.sent.borrow();
            sent.get(done).cloned()
        } {
            done += 1;
            if let LmsAction::QueuePage { start, .. } = request.action {
                let mut page = listed(ids, 0);
                let from = (start as usize).min(ids.len());
                let to = (from + 100).min(ids.len());
                page.items = page.items[from..to].to_vec();
                page.offset = start;
                self.answer(&request, Ok(LmsReply::Queue(page)));
            }
        }
    }
}

#[test]
fn the_sheet_of_now_playing_names_no_stale_index() {
    let rig = Rig::now_menu();
    rig.plays(0, 1, 3, 2.0);
    assert_eq!(
        rig.row_dims(),
        [false, false],
        "at its place, it stays live"
    );
    let sent = rig.sent();
    rig.plays(0, 2, 4, 3.0);
    let reads = |r: &LmsRequest| {
        matches!(
            r.action,
            LmsAction::ItemMenu(_) | LmsAction::QueuePage { .. }
        )
    };
    assert!(rig.sink.sent.borrow()[sent..].iter().all(reads));
    let sent = rig.sent();
    rig.ui.invoke_sheet_row(0);
    rig.ui.invoke_sheet_key(0);
    rig.ui.invoke_sheet_key(1);
    assert_eq!(rig.sent(), sent);
    assert!(rig.ui.get_sheet_open());
    rig.gives_menu(0, 2);
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.sent(), sent + 1);
    assert_eq!(rig.last().ticket.lane, Lane::ItemRun);
}

#[test]
fn a_sheet_over_an_edit_under_way_names_no_index() {
    let rig = Rig::queue(&ALL);
    assert!(rig.swipe(1));
    rig.ui.invoke_queue_remove(1);
    let edit = rig.last();
    rig.row_menu(3, track_menu());
    let nothing_leaves = || {
        assert_eq!(rig.dims(), [true; 3]);
        assert_eq!(rig.row_dims(), [true, false]);
        let sent = rig.sent();
        for key in 0..3 {
            rig.ui.invoke_sheet_key(key);
        }
        rig.ui.invoke_sheet_row(0);
        assert_eq!(rig.sent(), sent);
        assert!(rig.ui.get_sheet_open());
    };
    nothing_leaves();
    rig.answer(&edit, Ok(LmsReply::Done));
    nothing_leaves();
    rig.says(&[0, 2, 3, 4], 2.0);
    rig.reads(&[0, 2, 3, 4]);
    rig.gives_menu(3, 2);
    assert_eq!(rig.dims(), [false; 3]);
    assert_eq!(rig.row_dims(), [false, false]);
    rig.ui.invoke_sheet_key(1);
    assert_eq!(rig.last().action, LmsAction::QueueMove { from: 2, to: 1 });
}

#[test]
fn the_sheet_of_now_playing_waits_for_an_edit_too() {
    let rig = Rig::now_menu();
    rig.go(Page::Queue);
    rig.gone();
    rig.reads_ahead(&[5, 0, 6]);
    assert!(rig.swipe(0));
    rig.ui.invoke_queue_remove(0);
    let edit = rig.last();
    rig.go(Page::NowPlaying);
    rig.ui.invoke_now_menu();
    rig.up();
    rig.gives_menu(0, 1);
    let sent = rig.sent();
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.sent(), sent);
    assert_eq!(rig.row_dims(), [true, false]);
    rig.answer(&edit, Err(LmsFailure::Expired));
    assert_eq!(rig.row_dims(), [false, false], "never sent");
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.last().ticket.lane, Lane::ItemRun);
}

#[test]
fn play_next_moves_the_track_after_the_one_playing() {
    let rig = Rig::queue(&ALL);
    rig.row_menu(3, track_menu());
    rig.ui.invoke_sheet_key(1);
    let edit = rig.last();
    assert_eq!(edit.action, LmsAction::QueueMove { from: 3, to: 1 });
    rig.gone();
    rig.answer(&edit, Ok(LmsReply::Done));
    let said = rig.toast().unwrap();
    assert_eq!((said.0.as_str(), said.2), ("Plays next", false));
    assert!(!rig.third_plays());
    let after = [0, 3, 1, 2, 4];
    rig.says(&after, 2.0);
    rig.reads(&after);
    assert!(rig.third_plays());
}

/// A menu that changes the queue without naming its rows, run and not answered, then the
/// queue on screen.
fn changed_by_a_menu(from_browse: bool) -> (Rig, LmsRequest) {
    let rig = if from_browse {
        let rig = Rig::new();
        rig.albums();
        rig.ui.invoke_browse_item_menu(1);
        rig.up();
        let mut menu = menu();
        menu.known[1].1 = command("favorites playlist insert", false);
        rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu)));
        rig.plays(0, 1, 3, 1.0);
        rig.ui.invoke_sheet_key(1);
        rig
    } else {
        let rig = Rig::now_menu();
        rig.ui.invoke_sheet_row(0);
        rig
    };
    let run = rig.last();
    assert_eq!(run.ticket.lane, Lane::ItemRun);
    rig.gone();
    let connected = ConnectionState::Connected {
        version: "9.1.2".into(),
    };
    rig.screens.apply(&rig.ui, &UiUpdate::Connection(connected));
    rig.go(Page::Queue);
    rig.reads_ahead(&[5, 0, 6]);
    assert_eq!(rig.ui.get_queue_rows().row_count(), 3);
    (rig, run)
}

#[test]
fn a_menu_that_changes_the_queue_holds_its_rows() {
    for from_browse in [false, true] {
        let (rig, run) = changed_by_a_menu(from_browse);
        assert!(!rig.third_plays());
        rig.answer(&run, Err(LmsFailure::Expired));
        assert!(rig.third_plays(), "what was not sent changed nothing");

        let (rig, run) = changed_by_a_menu(from_browse);
        rig.answer(&run, Ok(LmsReply::Done));
        assert!(!rig.third_plays());
        let after = [5, 0, 7, 6];
        rig.says(&after, 2.0);
        assert!(!rig.third_plays());
        rig.reads(&after);
        assert!(rig.third_plays());

        for answer in [
            Ok(LmsReply::Done),
            Err(LmsFailure::Failed("timed out".into())),
        ] {
            let (rig, run) = changed_by_a_menu(from_browse);
            rig.answer(&run, answer);
            assert!(!rig.third_plays());
            rig.wait(Duration::from_secs(4));
            rig.reads_ahead(&[5, 0, 6]);
            assert!(rig.third_plays(), "nothing changed after all");
        }
    }
}

/// Now Playing and its sheet, after the track before the one playing was removed: a page of
/// the queue says so, the player state does not yet.
fn ahead_of_the_player() -> Rig {
    let rig = Rig::new();
    let connected = ConnectionState::Connected {
        version: "9.1.2".into(),
    };
    rig.screens.apply(&rig.ui, &UiUpdate::Connection(connected));
    rig.plays(1, 1, 5, 1.0);
    rig.go(Page::Queue);
    rig.reads_ahead(&ALL);
    assert!(rig.swipe(0));
    rig.ui.invoke_queue_remove(0);
    let edit = rig.last();
    assert_eq!(edit.action, LmsAction::QueueRemove(0));
    rig.answer(&edit, Ok(LmsReply::Done));
    rig.go(Page::Clock);
    rig.playing(Some(1));
    let asked = rig.last();
    assert!(matches!(asked.action, LmsAction::QueuePage { .. }));
    let read = melosik_core::QueuePage {
        timestamp: Some(2.0),
        ..listed(&[1, 2, 3, 4], 0)
    };
    rig.answer(&asked, Ok(LmsReply::Queue(read)));
    rig.ui.invoke_now_menu();
    rig.up();
    rig.gives_menu(1, 1);
    rig
}

#[test]
fn a_page_alone_does_not_tell_now_playing_its_index() {
    let rig = ahead_of_the_player();
    let nothing_leaves = || {
        assert_eq!(rig.row_dims(), [true, false]);
        let sent = rig.sent();
        rig.ui.invoke_sheet_row(0);
        assert_eq!(rig.sent(), sent);
        assert!(rig.ui.get_sheet_open());
    };
    nothing_leaves();
    // It left before the page was read.
    rig.plays(1, 1, 5, 1.5);
    nothing_leaves();
    rig.plays(1, 0, 4, 2.0);
    rig.gives_menu(1, 0);
    assert_eq!(rig.row_dims(), [false, false]);
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.last().ticket.lane, Lane::ItemRun);
}

#[test]
fn now_playing_does_not_wait_for_ever_for_the_player_state() {
    let rig = ahead_of_the_player();
    assert_eq!(rig.row_dims(), [true, false]);
    rig.wait(Duration::from_secs(4));
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.last().ticket.lane, Lane::ItemRun);
}

/// Browse runs `cmd` for a track, not answered yet, as the second of three tracks plays.
fn run_from_browse(cmd: &str) -> (Rig, LmsRequest) {
    let rig = Rig::new();
    let connected = ConnectionState::Connected {
        version: "9.1.2".into(),
    };
    rig.screens.apply(&rig.ui, &UiUpdate::Connection(connected));
    rig.plays(0, 1, 3, 1.0);
    rig.go(Page::Browse);
    rig.settle(0, &[]);
    let from = rig.sent();
    rig.ui.invoke_browse_open_home(0);
    let item = MenuItem {
        text: "Slow Tide".into(),
        track: true,
        actions: vec![(ActionKind::Play, command(cmd, false))],
        ..MenuItem::default()
    };
    rig.settle(from, &[item]);
    let sent = rig.sent();
    rig.ui.invoke_browse_open(0);
    assert_eq!(rig.sent(), sent + 1);
    let run = rig.last();
    assert_eq!(run.ticket.lane, Lane::Browse);
    (rig, run)
}

/// Neither a tap, nor a swipe, nor the menu of a row sends anything.
pub(super) fn no_row_acts(rig: &Rig) {
    assert!(!rig.third_plays());
    let sent = rig.sent();
    rig.swipe(2);
    rig.ui.invoke_queue_remove(2);
    assert_eq!(rig.sent(), sent);
    rig.ui.invoke_queue_let_go();
    rig.row_menu(2, track_menu());
    assert_eq!(rig.dims(), [true; 3]);
    assert_eq!(rig.row_dims(), [true, false]);
    let sent = rig.sent();
    for key in 0..3 {
        rig.ui.invoke_sheet_key(key);
    }
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.sent(), sent);
    rig.down();
}

#[test]
fn what_browse_plays_holds_the_rows_of_the_queue() {
    let (rig, run) = run_from_browse("favorites playlist play");
    rig.go(Page::Queue);
    rig.reads_ahead(&[5, 0, 6]);
    no_row_acts(&rig);
    rig.answer(&run, Ok(LmsReply::Done));
    no_row_acts(&rig);
    let after = [7, 8, 9, 10];
    rig.says(&after, 2.0);
    rig.reads_ahead(&after);
    assert!(rig.third_plays());
}

#[test]
fn what_browse_did_not_send_or_change_holds_nothing() {
    for failure in [
        LmsFailure::Expired,
        LmsFailure::Busy,
        LmsFailure::NotConnected,
    ] {
        let (rig, run) = run_from_browse("favorites playlist add");
        rig.go(Page::Queue);
        rig.reads_ahead(&[5, 0, 6]);
        assert!(!rig.third_plays());
        rig.answer(&run, Err(failure));
        assert!(rig.third_plays(), "never sent");
    }
    let (rig, _) = run_from_browse("favorites delete");
    rig.go(Page::Queue);
    rig.reads_ahead(&[5, 0, 6]);
    assert!(rig.third_plays(), "the queue is not concerned");
}

#[test]
fn what_browse_plays_holds_the_sheet_of_now_playing() {
    for change in [true, false] {
        let (rig, run) = run_from_browse("favorites playlist play");
        rig.playing(Some(0));
        rig.ui.invoke_now_menu();
        rig.up();
        rig.gives_menu(0, 1);
        let nothing_leaves = || {
            assert_eq!(rig.row_dims(), [true, false]);
            let sent = rig.sent();
            rig.ui.invoke_sheet_row(0);
            assert_eq!(rig.sent(), sent);
        };
        nothing_leaves();
        rig.answer(&run, Ok(LmsReply::Done));
        nothing_leaves();
        if change {
            rig.plays(0, 2, 6, 2.0);
            rig.gives_menu(0, 2);
            assert_eq!(rig.row_dims(), [false, false]);
        } else {
            rig.wait(Duration::from_secs(4));
        }
        rig.ui.invoke_sheet_row(0);
        assert_eq!(rig.last().ticket.lane, Lane::ItemRun);
    }
}

#[test]
fn a_menu_refused_by_a_full_queue_holds_nothing() {
    let rig = Rig::now_menu();
    rig.sink.full.set(true);
    rig.ui.invoke_sheet_row(0);
    rig.sink.full.set(false);
    rig.gone();
    rig.go(Page::Queue);
    rig.reads_ahead(&[5, 0, 6]);
    assert!(rig.third_plays());
}

#[test]
fn a_sheet_follows_its_track_out_of_the_pages_kept() {
    let rig = Rig::queue(&ALL);
    rig.row_menu(3, track_menu());
    let after: Vec<u32> = (100..400).chain(ALL).collect();
    rig.says(&after, 2.0);
    rig.reads_all(&after);
    rig.gives_menu(3, 303);
    assert_eq!(rig.ui.get_sheet().title, "Track 3");
    assert_eq!(rig.dims(), [false; 3]);
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.last().action, LmsAction::QueueRemove(303));
}

#[test]
fn play_does_not_leave_for_now_playing_over_another_sheet() {
    for then_move in [false, true] {
        let rig = Rig::queue(&ALL);
        rig.row_menu(3, track_menu());
        rig.ui.invoke_sheet_key(0);
        let run = rig.last();
        rig.gone();
        rig.row_menu(2, track_menu());
        rig.answer(&run, Ok(LmsReply::Done));
        if then_move {
            rig.ui.invoke_sheet_key(2);
            rig.gone();
        } else {
            rig.wait(Duration::from_secs(1));
            assert!(rig.ui.get_sheet_open());
        }
        rig.wait(Duration::from_secs(1));
        assert_eq!(rig.ui.get_page(), Page::Queue);
        assert_eq!(rig.ui.get_queue_data().moving, then_move);
    }
}
