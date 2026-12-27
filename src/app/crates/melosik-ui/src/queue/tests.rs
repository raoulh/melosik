#![allow(clippy::unwrap_used, clippy::expect_used)]

use melosik_core::PlayMode;

use super::*;

mod edits;
mod shuffle;
mod stamps;

pub(crate) fn track(n: u32) -> Track {
    Track {
        id: Some(n.into()),
        title: format!("Track {n}"),
        artist: format!("Artist {n}"),
        album: "Album".into(),
        duration: None,
        url: None,
        cover: Some(CoverRef::Artwork(format!("c{n}"))),
    }
}

/// A page as the LMS client decodes a `status <start> 100` answer.
pub(crate) fn page(start: u32, total: u32, current: Option<u32>) -> QueuePage {
    let end = (start + MENU_PAGE).min(total);
    QueuePage {
        offset: start,
        total,
        current,
        timestamp: None,
        items: (start..end).map(track).collect(),
    }
}

/// The tracks of a queue, by id.
pub(crate) fn listed(ids: &[u32], current: u32) -> QueuePage {
    QueuePage {
        offset: 0,
        total: u32::try_from(ids.len()).unwrap(),
        current: Some(current),
        timestamp: None,
        items: ids.iter().copied().map(track).collect(),
    }
}

pub(crate) fn playing(index: u32, tracks: u32, stamp: f64) -> NowPlaying {
    NowPlaying {
        index: Some(index),
        tracks,
        mode: PlayMode::Play,
        playlist_timestamp: Some(stamp),
        ..NowPlaying::default()
    }
}

fn sent(cmd: Option<UiCommand>) -> (Ticket, LmsAction) {
    match cmd {
        Some(UiCommand::Lms(LmsRequest { ticket, action })) => (ticket, action),
        other => panic!("expected an LMS request, got {other:?}"),
    }
}

fn asked(start: u32) -> LmsAction {
    LmsAction::QueuePage {
        start,
        count: MENU_PAGE,
    }
}

fn reply(ticket: Ticket, page: QueuePage) -> LmsAnswer {
    LmsAnswer {
        ticket,
        result: Ok(LmsReply::Queue(page)),
    }
}

/// A queue shown on `total` tracks playing `current`, its first page answered.
fn opened(current: u32, total: u32) -> Queue {
    let mut q = Queue::new();
    q.now_playing(&playing(current, total, 1.0));
    q.enter();
    let (t, action) = sent(q.next_command());
    let start = current / MENU_PAGE * MENU_PAGE;
    assert_eq!(action, asked(start));
    assert!(q.answer(reply(t, page(start, total, Some(current)))));
    q
}

#[test]
fn the_recorded_status_page_gives_the_rows_and_the_current_track() {
    let mut q = Queue::new();
    q.now_playing(&playing(0, 3, 1_797_405_554.302_4));
    q.enter();
    assert_eq!(q.status(), Status::Loading);
    let (t, _) = sent(q.next_command());
    let recorded = QueuePage {
        offset: 0,
        total: 3,
        current: Some(1),
        timestamp: Some(1_797_405_554.302_4),
        items: (1..=3)
            .map(|n| Track {
                id: Some(n),
                title: format!("Track {n} ##"),
                artist: "Melosik Bench".into(),
                album: "Bench Album".into(),
                duration: Some(std::time::Duration::from_secs(20)),
                url: None,
                cover: Some(CoverRef::Artwork("0".into())),
            })
            .collect(),
    };
    assert!(q.answer(reply(t, recorded)));
    assert_eq!(q.status(), Status::Ready);
    assert_eq!(q.total(), 3);
    assert_eq!(q.current(), Some(1));
    let row = q.row(2).unwrap();
    assert_eq!((row.title, row.artist), ("Track 3 ##", "Melosik Bench"));
    assert_eq!(row.cover, Some(&CoverRef::Artwork("0".into())));
    assert!(q.row(3).is_none());
    assert!(!q.unavailable(3));
}

#[test]
fn the_first_page_read_is_the_current_tracks() {
    let mut q = opened(250, 500);
    assert_eq!(q.loaded_pages(), vec![2]);
    // The window then moves to the current track and pages around it follow.
    q.set_window(246, 8);
    let (_, action) = sent(q.next_command());
    assert_eq!(action, asked(100));
}

#[test]
fn one_request_at_a_time_and_only_the_latest_answer_is_read() {
    let mut q = opened(0, 300);
    q.set_window(120, 8);
    let (paged, action) = sent(q.next_command());
    assert_eq!(action, asked(100));
    assert!(q.next_command().is_none());
    // A tap goes out at once and the page answer that was in flight is then dropped.
    let (play, action) = sent(q.play(3));
    assert_eq!(action, LmsAction::QueuePlay(3));
    assert!(!q.answer(reply(paged, page(100, 300, None))));
    assert!(q.row(150).is_none());
    assert!(q.answer(LmsAnswer {
        ticket: play,
        result: Ok(LmsReply::Done)
    }));
    assert_eq!(q.take_outcome(), Some(Outcome::Played));
    assert_eq!(q.take_outcome(), None);
}

#[test]
fn paging_follows_the_window_and_drops_far_pages() {
    let mut q = opened(0, 1000);
    assert!(q.next_command().is_none());
    q.set_window(95, 8);
    let (t, action) = sent(q.next_command());
    assert_eq!(action, asked(100));
    assert!(q.next_command().is_none());
    q.answer(reply(t, page(100, 1000, None)));
    assert!(q.next_command().is_none());
    q.set_window(700, 8);
    let (t, action) = sent(q.next_command());
    assert_eq!(action, asked(600));
    q.answer(reply(t, page(600, 1000, None)));
    let (t, action) = sent(q.next_command());
    assert_eq!(action, asked(700));
    q.answer(reply(t, page(700, 1000, None)));
    assert_eq!(q.loaded_pages(), vec![6, 7]);
}

#[test]
fn a_changed_index_moves_the_mark_only() {
    let mut q = opened(2, 6);
    assert_eq!(q.now_playing(&playing(2, 6, 1.0)), Change::None);
    let generation = q.generation();
    assert_eq!(q.now_playing(&playing(3, 6, 1.0)), Change::Mark);
    assert_eq!(q.current(), Some(3));
    assert_eq!(q.generation(), generation);
    assert!(q.next_command().is_none());
    assert!(q.row(5).is_some());
}

#[test]
fn a_changed_playlist_reloads_in_place() {
    let mut q = opened(150, 400);
    let generation = q.generation();
    let (paged, action) = sent(q.next_command());
    assert_eq!(action, asked(200));
    assert_eq!(q.now_playing(&playing(150, 400, 2.0)), Change::Reload);
    assert!(q.generation() > generation);
    assert!(q.row(150).is_none());
    assert_eq!(q.total(), 400);
    assert_eq!(q.status(), Status::Ready);
    // The page in flight was read from the old list: dropped, and asked again.
    assert!(!q.answer(reply(paged, page(200, 400, None))));
    let (t, action) = sent(q.next_command());
    assert_eq!(action, asked(100));
    q.answer(reply(t, page(100, 400, None)));
    let (_, action) = sent(q.next_command());
    assert_eq!(action, asked(200));
    // A shorter list keeps the window; the view clamps it.
    assert_eq!(q.now_playing(&playing(1, 120, 2.0)), Change::Reload);
    assert_eq!(q.total(), 120);
    q.set_window(112, 8);
    let (_, action) = sent(q.next_command());
    assert_eq!(action, asked(0));
}

#[test]
fn a_reload_while_loading_asks_the_first_page_again() {
    let mut q = Queue::new();
    q.now_playing(&playing(0, 10, 1.0));
    q.enter();
    let (t, _) = sent(q.next_command());
    assert_eq!(q.now_playing(&playing(0, 12, 1.0)), Change::Reload);
    assert!(!q.answer(reply(t, page(0, 10, None))));
    assert_eq!(q.status(), Status::Loading);
    assert!(q.next_command().is_some());
}

#[test]
fn a_tap_in_flight_survives_a_reload() {
    let mut q = opened(0, 6);
    let (t, _) = sent(q.play(4));
    q.now_playing(&playing(4, 6, 2.0));
    assert!(q.answer(LmsAnswer {
        ticket: t,
        result: Err(LmsFailure::Failed("x".into()))
    }));
    assert_eq!(
        q.take_outcome(),
        Some(Outcome::Failed(LmsFailure::Failed("x".into())))
    );
}

#[test]
fn the_player_state_is_kept_while_hidden() {
    let mut q = Queue::new();
    assert_eq!(q.now_playing(&playing(7, 20, 1.0)), Change::None);
    assert_eq!(q.current(), Some(7));
    assert!(q.next_command().is_none());
    // An index past the end is no current track.
    q.now_playing(&playing(20, 20, 1.0));
    assert_eq!(q.current(), None);
}

#[test]
fn a_tap_on_a_row_not_loaded_sends_nothing() {
    let mut q = opened(0, 300);
    assert!(q.play(250).is_none());
    assert!(q.play(5).is_some());
}

#[test]
fn a_refused_request_fails_like_a_busy_answer() {
    let mut q = opened(0, 6);
    q.play(1);
    q.refused();
    assert_eq!(q.take_outcome(), Some(Outcome::Failed(LmsFailure::Busy)));
    q.refused();
    assert_eq!(q.take_outcome(), None);

    let mut q = Queue::new();
    q.enter();
    q.next_command();
    q.refused();
    assert_eq!(q.status(), Status::Error(LmsFailure::Busy));
    assert!(q.next_command().is_none());
    q.retry();
    assert!(q.next_command().is_some());
}

#[test]
fn a_failed_page_waits_for_a_retry_or_a_scroll() {
    let mut q = opened(0, 1000);
    q.set_window(150, 8);
    let (t, _) = sent(q.next_command());
    q.answer(LmsAnswer {
        ticket: t,
        result: Err(LmsFailure::Busy),
    });
    assert_eq!(q.status(), Status::Ready);
    assert_eq!(q.failure(), Some(&LmsFailure::Busy));
    assert!(q.next_command().is_none());
    q.set_window(150, 8);
    assert!(q.next_command().is_none());
    q.set_window(400, 8);
    assert!(q.failure().is_none());
    assert!(q.next_command().is_some());
}

/// Answers the page just asked as a server too slow does.
fn late(q: &mut Queue, failure: LmsFailure) -> LmsAction {
    let (ticket, action) = sent(q.next_command());
    let result = Err(failure);
    assert!(q.answer(LmsAnswer { ticket, result }));
    action
}

#[test]
fn a_page_the_server_is_too_slow_to_give_is_asked_twice_more() {
    let mut q = Queue::new();
    q.enter();
    assert_eq!(late(&mut q, LmsFailure::TimedOut), asked(0));
    assert_eq!(q.status(), Status::Loading);
    assert_eq!(late(&mut q, LmsFailure::Expired), asked(0));
    assert_eq!(q.status(), Status::Loading);
    assert_eq!(late(&mut q, LmsFailure::TimedOut), asked(0));
    assert_eq!(q.status(), Status::Error(LmsFailure::TimedOut));
    assert!(q.next_command().is_none());

    // Asked by the user, it has its two more times again.
    q.retry();
    late(&mut q, LmsFailure::TimedOut);
    late(&mut q, LmsFailure::TimedOut);
    assert_eq!(q.status(), Status::Loading);
    let (t, _) = sent(q.next_command());
    assert!(q.answer(reply(t, page(0, 1000, Some(0)))));

    // A page that came ends the count of those before it.
    q.set_window(150, 8);
    late(&mut q, LmsFailure::TimedOut);
    late(&mut q, LmsFailure::TimedOut);
    assert_eq!(q.failure(), None);
    late(&mut q, LmsFailure::TimedOut);
    assert_eq!(q.failure(), Some(&LmsFailure::TimedOut));
}

#[test]
fn a_page_read_ahead_is_not_asked_more_of_a_slow_server() {
    let mut q = Queue::new();
    q.prepare();
    q.now_playing(&playing(0, 6, 1.0));
    late(&mut q, LmsFailure::TimedOut);
    assert!(q.next_command().is_none());
    // Opened, the page is asked anew.
    q.enter();
    assert!(q.next_command().is_some());
}

#[test]
fn a_page_nobody_waits_for_is_taken_back_and_a_command_is_not() {
    let reading = || {
        let mut q = opened(0, 1000);
        assert_eq!(q.take_left(), None);
        q.set_window(150, 8);
        let (t, _) = sent(q.next_command());
        (q, t)
    };
    let (mut q, t) = reading();
    q.leave();
    assert_eq!(q.take_left(), Some(UiCommand::Drop(t)));
    assert_eq!(q.take_left(), None);

    // A tap on a row does not wait behind the page.
    let (mut q, t) = reading();
    let (play, _) = sent(q.play(2));
    assert_eq!(q.take_left(), Some(UiCommand::Drop(t)));
    // The playlist changes, then the page is left: the tap still counts.
    q.now_playing(&playing(0, 1000, 2.0));
    assert_eq!(q.take_left(), None);
    q.leave();
    assert_eq!(q.take_left(), None, "{play:?}");

    let (mut q, t) = reading();
    q.now_playing(&playing(0, 1000, 2.0));
    assert_eq!(q.take_left(), Some(UiCommand::Drop(t)));

    // An edit goes on, whatever is shown.
    let mut q = opened(0, 6);
    assert!(q.hold(2));
    sent(q.remove_held());
    q.leave();
    assert_eq!(q.take_left(), None);
}

#[test]
fn a_page_read_ahead_is_kept_when_now_playing_is_left() {
    let mut q = Queue::new();
    q.prepare();
    q.now_playing(&playing(0, 6, 1.0));
    let (t, _) = sent(q.next_command());
    q.leave();
    assert_eq!(q.take_left(), None);
    assert!(q.answer(reply(t, page(0, 6, Some(0)))));
}

#[test]
fn only_the_page_shown_waits_for_its_rows() {
    let mut q = Queue::new();
    assert!(!q.waits());
    q.prepare();
    assert!(!q.waits());
    q.enter();
    assert!(q.waits());
    q.apply(&UiUpdate::Network(false));
    assert!(!q.waits(), "nothing is asked without a network");
    q.apply(&UiUpdate::Network(true));
    let (t, _) = sent(q.next_command());
    q.answer(reply(t, page(0, 6, None)));
    assert!(!q.waits());
}

#[test]
fn another_reply_kind_is_a_failure() {
    let mut q = Queue::new();
    q.enter();
    let (t, _) = sent(q.next_command());
    q.answer(LmsAnswer {
        ticket: t,
        result: Ok(LmsReply::Done),
    });
    assert!(matches!(q.status(), Status::Error(LmsFailure::Failed(_))));
}

#[test]
fn the_network_holds_the_requests_and_its_return_retries() {
    let mut q = Queue::new();
    q.enter();
    assert!(q.apply(&UiUpdate::Network(false)));
    assert!(!q.apply(&UiUpdate::Network(false)));
    assert!(q.network_banner());
    assert!(q.next_command().is_none());
    assert!(q.apply(&UiUpdate::Network(true)));
    assert!(!q.network_banner());
    let (t, _) = sent(q.next_command());
    q.answer(LmsAnswer {
        ticket: t,
        result: Err(LmsFailure::NotConnected),
    });
    assert!(q.next_command().is_none());
    let connected = ConnectionState::Connected {
        version: "9.1.2".into(),
    };
    assert!(q.apply(&UiUpdate::Connection(connected.clone())));
    assert!(q.next_command().is_some());
    assert!(!q.apply(&UiUpdate::Connection(connected)));
    assert!(!q.apply(&UiUpdate::Volume(10)));
}

#[test]
fn an_empty_queue_asks_nothing_more() {
    let mut q = Queue::default();
    q.enter();
    let (t, _) = sent(q.next_command());
    q.answer(reply(t, page(0, 0, None)));
    assert_eq!(q.status(), Status::Empty);
    assert!(q.next_command().is_none());
    assert!(q.play(0).is_none());
}

#[test]
fn an_answer_after_leaving_changes_nothing() {
    let mut q = Queue::new();
    q.enter();
    let (t, _) = sent(q.next_command());
    q.leave();
    assert!(!q.answer(reply(t, page(0, 6, None))));
    assert!(q.next_command().is_none());
    assert_eq!(q.now_playing(&playing(1, 7, 3.0)), Change::None);
    q.enter();
    assert!(!q.answer(reply(t, page(0, 6, None))));
    assert_eq!(q.status(), Status::Loading);
}

#[test]
fn a_short_page_leaves_its_last_rows_unavailable() {
    let mut q = Queue::new();
    q.enter();
    let (t, _) = sent(q.next_command());
    let mut short = page(0, 6, None);
    short.items.truncate(4);
    q.answer(reply(t, short));
    assert!(q.row(3).is_some());
    assert!(q.unavailable(4));
    assert!(!q.unavailable(6));
}

#[test]
fn a_page_past_the_end_is_filed_where_it_was_asked() {
    let mut q = Queue::new();
    q.now_playing(&playing(150, 200, 1.0));
    q.enter();
    let (t, _) = sent(q.next_command());
    // The list shrank before the answer: LMS answers no tracks at offset 0.
    q.answer(reply(
        t,
        QueuePage {
            offset: 0,
            total: 120,
            current: Some(130),
            timestamp: None,
            items: vec![],
        },
    ));
    assert_eq!(q.total(), 120);
    assert_eq!(q.current(), None);
    // Answered without rows: not asked again until the list reloads.
    assert_eq!(q.loaded_pages(), vec![1]);
    assert!(q.unavailable(110));
    assert!(q.next_command().is_none());
}

#[test]
fn read_ahead_asks_the_page_of_the_current_track_and_no_other() {
    let mut q = Queue::new();
    q.prepare();
    assert!(q.next_command().is_none(), "no player state yet");
    assert_eq!(q.now_playing(&playing(250, 500, 1.0)), Change::Reload);
    let (t, action) = sent(q.next_command());
    assert_eq!(action, asked(200));
    assert!(q.answer(reply(t, page(200, 500, Some(250)))));
    assert!(q.next_command().is_none());
    assert_eq!(q.now_playing(&playing(299, 500, 1.0)), Change::Mark);
    assert!(q.next_command().is_none());
    assert_eq!(q.now_playing(&playing(300, 500, 1.0)), Change::Mark);
    assert_eq!(sent(q.next_command()).1, asked(300));

    // Shown, it keeps what was read and reads around it.
    let mut q = Queue::new();
    q.now_playing(&playing(298, 500, 1.0));
    q.prepare();
    let (t, _) = sent(q.next_command());
    assert!(q.answer(reply(t, page(200, 500, Some(298)))));
    q.enter();
    assert_eq!(q.status(), Status::Ready);
    assert_eq!(sent(q.next_command()).1, asked(300));
}

#[test]
fn a_current_track_known_from_the_answer_is_read_once() {
    let mut q = Queue::new();
    q.now_playing(&playing(10, 900, 1.0));
    q.prepare();
    let (t, action) = sent(q.next_command());
    assert_eq!(action, asked(0));
    assert!(q.answer(reply(t, page(0, 900, Some(750)))));
    let (t, action) = sent(q.next_command());
    assert_eq!(action, asked(700));
    assert!(q.answer(reply(t, page(700, 900, Some(750)))));
    assert!(q.next_command().is_none());
}

#[test]
fn an_empty_playlist_is_not_read_ahead() {
    let mut q = Queue::new();
    q.now_playing(&playing(0, 0, 1.0));
    q.prepare();
    assert!(q.next_command().is_none());
}

#[test]
fn rows_read_ahead_outlive_another_page_not_another_playlist() {
    let mut q = Queue::new();
    q.now_playing(&playing(0, 3, 1.0));
    q.prepare();
    let (t, _) = sent(q.next_command());
    q.leave();
    assert!(q.answer(reply(t, page(0, 3, Some(0)))));
    q.prepare();
    assert!(q.next_command().is_none());
    q.leave();
    q.now_playing(&playing(0, 4, 2.0));
    assert_eq!(q.total(), 0);
    q.prepare();
    assert_eq!(sent(q.next_command()).1, asked(0));
}

#[test]
fn the_track_asked_to_play_is_marked_until_the_answer() {
    let mut q = opened(0, 6);
    assert_eq!(q.waiting(), None);
    let (ticket, _) = sent(q.play(3));
    assert_eq!(q.waiting(), Some(3));
    q.answer(LmsAnswer {
        ticket,
        result: Ok(LmsReply::Done),
    });
    assert_eq!(q.waiting(), None);
}
