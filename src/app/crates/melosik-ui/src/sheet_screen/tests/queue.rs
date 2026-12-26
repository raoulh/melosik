//! The sheets of the queue: that of a row, and that of the whole queue.

use melosik_core::{ConnectionState, LmsAction, QueueSaved, Tickets};

use super::*;
use crate::QueueState;
use crate::queue::tests::{listed, playing};

impl Rig {
    /// The Queue page, on the first track of `ids`.
    pub(super) fn queue(ids: &[u32]) -> Self {
        let rig = Self::new();
        let connected = ConnectionState::Connected {
            version: "9.1.2".into(),
        };
        rig.screens.apply(&rig.ui, &UiUpdate::Connection(connected));
        rig.says(ids, 1.0);
        rig.go(Page::Queue);
        rig.reads(ids);
        assert_eq!(rig.ui.get_queue_rows().row_count(), ids.len());
        rig
    }

    /// LMS says the queue is another one, which starts with the track playing.
    pub(super) fn says(&self, ids: &[u32], stamp: f64) {
        let mut np = playing(0, ids.len() as u32, stamp);
        if ids.is_empty() {
            (np.index, np.track) = (None, None);
        }
        self.screens.apply(&self.ui, &UiUpdate::NowPlaying(np));
    }

    /// Answers the page asked last.
    pub(super) fn reads(&self, ids: &[u32]) {
        let asked = self.last();
        assert!(matches!(asked.action, LmsAction::QueuePage { .. }));
        self.answer(&asked, Ok(LmsReply::Queue(listed(ids, 0))));
    }

    /// The sheet of a row, up, with its menu.
    pub(super) fn row_menu(&self, index: i32, menu: ItemMenu) {
        self.ui.invoke_queue_item_menu(index);
        assert!(self.ui.get_sheet_open());
        self.up();
        self.answer(&self.last(), Ok(LmsReply::ItemMenu(menu)));
        assert_eq!(self.ui.get_sheet().state, SheetState::Ready);
    }

    pub(super) fn sent(&self) -> usize {
        self.sink.sent.borrow().len()
    }

    /// Which of the three keys are dimmed.
    pub(super) fn dims(&self) -> Vec<bool> {
        self.ui.get_sheet_keys().iter().map(|k| k.dim).collect()
    }

    pub(super) fn swipe(&self, index: i32) -> bool {
        self.ui.invoke_queue_swiped(index, -0.5, 0.0);
        self.ui.invoke_queue_swiped(index, -1.0, 0.0);
        self.ui.invoke_queue_swipe_released();
        self.ui.get_queue_swipe().open
    }
}

/// What LMS answers for a track of the queue that neither plays nor comes next.
pub(super) fn track_menu() -> ItemMenu {
    ItemMenu {
        title: None,
        known: vec![
            (KnownAction::Play, command("playlist jump 3", false)),
            (KnownAction::PlayNext, command("playlist move 3 1", false)),
            (KnownAction::Remove, command("playlist delete 3", false)),
        ],
        entries: vec![ItemEntry {
            text: "Save to Favorites".into(),
            command: command("favorites add", false),
        }],
    }
}

pub(super) fn changed() -> Option<(String, String, bool)> {
    Some(("The queue has changed".into(), String::new(), true))
}

#[test]
fn the_sheet_of_a_queue_row_acts_on_the_queue() {
    let rig = Rig::queue(&[0, 1, 2, 3, 4]);
    rig.row_menu(3, track_menu());
    let data = rig.ui.get_sheet();
    assert_eq!((&*data.title, &*data.subtitle), ("Track 3", "Artist 3"));
    let of = MenuOf::Queued { track: 3, index: 3 };
    assert_eq!(rig.last().action, LmsAction::ItemMenu(of));
    assert_eq!(rig.keys(), ["Play this track", "Play Next", "Move"]);
    assert_eq!(rig.dims(), [false; 3]);
    let rows = [
        ("Remove".into(), false),
        ("Save to Favorites".into(), false),
    ];
    assert_eq!(rig.rows(), rows);
}

#[test]
fn a_key_that_would_do_nothing_is_dimmed() {
    let without = |known: &[KnownAction]| {
        let mut menu = track_menu();
        menu.known.retain(|(k, _)| !known.contains(k));
        menu
    };
    let playing = without(&[KnownAction::Play, KnownAction::PlayNext]);
    let next = without(&[KnownAction::PlayNext]);
    for (ids, row, menu, dims) in [
        (&[0, 1, 2][..], 0, playing.clone(), [true, true, false]),
        (&[0, 1, 2], 1, next, [false, true, false]),
        (&[0], 0, playing, [true, true, true]),
    ] {
        let rig = Rig::queue(ids);
        rig.row_menu(row, menu);
        assert_eq!(rig.keys(), ["Play this track", "Play Next", "Move"]);
        assert_eq!(rig.dims(), dims);
        let sent = rig.sent();
        for key in (0..).zip(dims).filter(|(_, dim)| *dim).map(|(i, _)| i) {
            rig.ui.invoke_sheet_key(key);
            assert!(rig.ui.get_sheet_open());
        }
        assert_eq!(rig.sent(), sent);
        assert!(!rig.ui.get_queue_data().moving);
    }
}

#[test]
fn play_this_track_shows_now_playing_once_the_sheet_is_gone() {
    let rig = Rig::queue(&[0, 1, 2, 3, 4]);
    rig.row_menu(3, track_menu());
    rig.ui.invoke_sheet_key(0);
    let run = rig.last();
    assert_eq!(run.action, LmsAction::QueuePlay(3));
    assert!(rig.ui.get_sheet_rise() > 0.0);
    rig.answer(&run, Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::Queue);
    rig.wait(Duration::from_secs(1));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
}

#[test]
fn move_leaves_the_sheet_for_the_list() {
    let rig = Rig::queue(&[0, 1, 2, 3, 4]);
    rig.row_menu(3, track_menu());
    let sent = rig.sent();
    rig.ui.invoke_sheet_key(2);
    rig.gone();
    let data = rig.ui.get_queue_data();
    assert!(data.moving);
    assert_eq!(data.hint, "Tap where to put Track 3");
    // No other sheet opens over a move.
    rig.ui.invoke_queue_item_menu(1);
    rig.ui.invoke_queue_menu();
    assert!(!rig.ui.get_sheet_open());
    assert_eq!(rig.sent(), sent);
    rig.ui.invoke_queue_play(1);
    assert_eq!(rig.last().action, LmsAction::QueueMove { from: 3, to: 1 });
}

#[test]
fn remove_asks_nothing_more() {
    let rig = Rig::queue(&[0, 1, 2, 3, 4]);
    rig.row_menu(3, track_menu());
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.last().action, LmsAction::QueueRemove(3));
    rig.gone();
    // LMS has not answered: the row of a track opens its sheet, whose keys take no press.
    rig.row_menu(2, track_menu());
    let sent = rig.sent();
    rig.ui.invoke_sheet_row(0);
    rig.ui.invoke_sheet_key(2);
    assert_eq!(rig.sent(), sent);
    assert!(rig.ui.get_sheet_open());
}

#[test]
fn the_rows_move_aside_again_after_the_sheet() {
    for leave in [(|rig: &Rig| rig.down()) as fn(&Rig), |rig| {
        rig.ui.invoke_sheet_row(1);
        assert_eq!(rig.last().ticket.lane, Lane::ItemRun);
        rig.gone();
    }] {
        let rig = Rig::queue(&[0, 1, 2, 3, 4]);
        rig.row_menu(3, track_menu());
        assert!(!rig.swipe(2), "the sheet is over the list");
        leave(&rig);
        assert!(rig.swipe(2));
        rig.ui.invoke_queue_remove(2);
        assert_eq!(rig.last().action, LmsAction::QueueRemove(2));
    }
}

#[test]
fn the_sheet_follows_its_track() {
    let rig = Rig::queue(&[0, 1, 2, 3, 4]);
    rig.row_menu(3, track_menu());
    let after = [0, 3, 1, 2, 4];
    rig.says(&after, 2.0);
    let sent = rig.sent();
    for key in 0..3 {
        rig.ui.invoke_sheet_key(key);
    }
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.sent(), sent, "nobody knows yet where the track is");
    assert!(rig.ui.get_sheet_open());
    rig.reads(&after);
    let of = MenuOf::Queued { track: 3, index: 1 };
    let asked = rig.last();
    assert_eq!(asked.action, LmsAction::ItemMenu(of));
    rig.answer(&asked, Ok(LmsReply::ItemMenu(track_menu())));
    assert_eq!(rig.ui.get_sheet().title, "Track 3");
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.last().action, LmsAction::QueueRemove(1));
    assert_eq!(rig.toast(), None);
}

#[test]
fn a_change_while_the_sheet_slides_in_waits_for_it() {
    let rig = Rig::queue(&[0, 1, 2, 3, 4]);
    rig.ui.invoke_queue_item_menu(3);
    let after = [0, 3, 1, 2, 4];
    rig.says(&after, 2.0);
    assert!(matches!(rig.last().action, LmsAction::ItemMenu(_)));
    rig.up();
    rig.reads(&after);
    let of = MenuOf::Queued { track: 3, index: 1 };
    assert_eq!(rig.last().action, LmsAction::ItemMenu(of));
}

#[test]
fn a_sheet_whose_track_is_gone_or_there_twice_closes() {
    for after in [&[0, 1, 2, 4][..], &[0, 3, 1, 3, 4]] {
        let rig = Rig::queue(&[0, 1, 2, 3, 4]);
        rig.row_menu(3, track_menu());
        rig.says(after, 2.0);
        rig.reads(after);
        let sent = rig.sent();
        rig.gone();
        assert_eq!(rig.toast(), changed());
        assert_eq!(rig.sent(), sent);
        assert_eq!(rig.ui.get_page(), Page::Queue);
        assert!(rig.swipe(1), "the queue is free again");
    }
}

#[test]
fn a_move_or_a_swipe_that_loses_its_track_says_so() {
    for hold in [
        (|rig: &Rig| {
            rig.row_menu(3, track_menu());
            rig.ui.invoke_sheet_key(2);
            rig.gone();
        }) as fn(&Rig),
        |rig| assert!(rig.swipe(3)),
    ] {
        let rig = Rig::queue(&[0, 1, 2, 3, 4]);
        hold(&rig);
        rig.says(&[0, 1, 2, 4], 2.0);
        rig.reads(&[0, 1, 2, 4]);
        assert_eq!(rig.toast(), changed());
        assert!(!rig.ui.get_queue_data().moving);
        assert!(!rig.ui.get_queue_swipe().open);
    }
}

#[test]
fn the_menu_of_the_queue_clears_it() {
    let rig = Rig::queue(&[0, 1, 2, 3, 4, 5]);
    let sent = rig.sent();
    rig.ui.invoke_queue_menu();
    rig.up();
    let data = rig.ui.get_sheet();
    assert_eq!(data.title, "Queue, 6 tracks");
    assert_eq!(data.state, SheetState::Ready);
    assert!(!data.of_item);
    assert!(rig.keys().is_empty());
    assert_eq!(
        rig.rows(),
        [
            ("Save as playlist".into(), false),
            ("Clear queue".into(), false)
        ]
    );
    assert_eq!(rig.sent(), sent, "LMS is asked nothing");
    rig.says(&[0, 1, 2], 2.0);
    rig.reads(&[0, 1, 2]);
    assert_eq!(rig.ui.get_sheet().title, "Queue, 3 tracks");
    rig.ui.invoke_sheet_row(1);
    rig.gone();
    let asked = rig.ui.get_queue_confirm();
    assert!(asked.open);
    assert_eq!(
        asked.detail,
        "3 tracks will be removed and the music stops."
    );
    rig.ui.invoke_queue_clear_ok();
    assert_eq!(rig.last().action, LmsAction::QueueClear);
}

#[test]
fn the_menu_of_the_queue_asks_for_the_name_of_the_playlist() {
    let rig = Rig::queue(&[0, 1, 2]);
    let sent = rig.sent();
    rig.ui.invoke_queue_menu();
    rig.up();
    rig.ui.invoke_sheet_row(0);
    rig.gone();
    assert_eq!(rig.ui.get_page(), Page::PlaylistName);
    assert!(!rig.ui.get_queue_confirm().open, "nothing is cleared");
    assert_eq!(rig.sent(), sent, "LMS is asked nothing before the name");
}

#[test]
fn only_a_saved_playlist_has_its_banner() {
    let rig = Rig::queue(&[0, 1, 2]);
    let results = [
        Ok(LmsReply::QueueSaved(QueueSaved::Exists)),
        Ok(LmsReply::QueueSaved(QueueSaved::NoFolder)),
        Err(LmsFailure::NotConnected),
    ];
    let mut lane = Tickets::new(Lane::Playlist);
    let mut answer = |result| {
        let ticket = lane.issue();
        rig.screens.answer(&rig.ui, LmsAnswer { ticket, result });
        rig.toast()
    };
    for result in results {
        assert_eq!(answer(result), None);
    }
    assert_eq!(
        answer(Ok(LmsReply::QueueSaved(QueueSaved::Saved))),
        Some(("Playlist saved".into(), String::new(), false))
    );
}

#[test]
fn an_empty_queue_has_no_menu() {
    let rig = Rig::queue(&[0, 1]);
    rig.ui.invoke_queue_menu();
    rig.up();
    rig.says(&[], 2.0);
    if matches!(rig.last().action, LmsAction::QueuePage { .. }) {
        rig.reads(&[]);
    }
    rig.gone();
    assert_eq!(rig.ui.get_queue_data().state, QueueState::Empty);
    rig.ui.invoke_queue_menu();
    assert!(!rig.ui.get_sheet_open());
}

#[test]
fn the_sheet_of_now_playing_follows_the_track_playing() {
    let rig = Rig::new();
    rig.playing(Some(0));
    rig.says(&[0, 1, 2], 1.0);
    rig.ui.invoke_now_menu();
    rig.up();
    rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu())));
    let sent = rig.sent();
    rig.says(&[0, 1, 2], 1.0);
    assert_eq!(rig.sent(), sent, "nothing changed");
    // The track playing is now third.
    let np = NowPlaying {
        track: Some(Track {
            id: Some(0),
            ..Track::default()
        }),
        ..playing(2, 3, 2.0)
    };
    rig.screens.apply(&rig.ui, &UiUpdate::NowPlaying(np));
    let of = MenuOf::Queued { track: 0, index: 2 };
    let asked = |rig: &Rig| {
        let sent = rig.sink.sent.borrow();
        sent.iter()
            .any(|r| r.action == LmsAction::ItemMenu(of.clone()))
    };
    assert!(asked(&rig));
    assert!(rig.ui.get_sheet_open());
    let np = NowPlaying {
        track: Some(Track {
            id: Some(9),
            ..Track::default()
        }),
        ..playing(0, 2, 3.0)
    };
    rig.screens.apply(&rig.ui, &UiUpdate::NowPlaying(np));
    rig.gone();
    assert_eq!(rig.toast(), changed());
}
