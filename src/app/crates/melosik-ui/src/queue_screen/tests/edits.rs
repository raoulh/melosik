//! A track moved, a row swiped and the queue cleared, on the page.

use super::*;
use crate::queue::tests::listed;
use crate::render::advance_clock;

/// The queue changed to `ids`, and its pages are read again.
fn becomes(rig: &Rig, ids: &[u32], current: u32, stamp: f64) {
    changed(rig, ids, current, stamp);
    read(rig, ids, current);
}

/// LMS says the queue changed; nothing is read yet.
fn changed(rig: &Rig, ids: &[u32], current: u32, stamp: f64) {
    let total = u32::try_from(ids.len()).unwrap();
    rig.player(playing(current, total, stamp));
}

fn read(rig: &Rig, ids: &[u32], current: u32) {
    let fresh = rig.fresh();
    assert_eq!(fresh.len(), 1);
    assert!(matches!(fresh[0].1, LmsAction::QueuePage { start: 0, .. }));
    rig.reply(fresh[0].0, Ok(LmsReply::Queue(listed(ids, current))));
}

/// "Move" chosen in the menu of a row.
fn moving(rig: &Rig, index: i32) {
    let mut screen = rig.screen.borrow_mut();
    assert!(screen.menu_of(&rig.ui, index).is_some());
    screen.act(&rig.ui, QueueAct::Move);
    drop(screen);
    assert!(rig.data().moving);
}

fn tap(rig: &Rig, index: i32) {
    if rig.ui.invoke_queue_tapped(index, 0.0, 0.0) {
        rig.ui.invoke_queue_play(index);
    }
}

/// A finger moves a row aside by `part` of the key behind it, and lifts.
fn swipe(rig: &Rig, index: i32, part: f32) {
    rig.ui.invoke_queue_swiped(index, -part / 2.0, 0.0);
    rig.ui.invoke_queue_swiped(index, -part, 0.0);
    rig.ui.invoke_queue_swipe_released();
}

/// The row whose key can be tapped.
fn open_row(rig: &Rig) -> Option<i32> {
    let swipe = rig.ui.get_queue_swipe();
    swipe.open.then_some(swipe.row)
}

fn clearing(rig: &Rig) {
    let total = rig.screen.borrow_mut().whole(&rig.ui);
    assert_eq!(total, Some(rig.data().total as u32));
    rig.screen.borrow_mut().act(&rig.ui, QueueAct::Clear);
    assert!(rig.ui.get_queue_confirm().open);
}

fn no() -> Result<LmsReply, LmsFailure> {
    Err(LmsFailure::Failed("no".into()))
}

fn ids(rig: &Rig) -> Vec<String> {
    rig.rows().iter().map(|r| r.title.to_string()).collect()
}

#[test]
fn a_tap_on_a_place_sends_one_move() {
    let rig = Rig::new();
    rig.open(2, 5);
    moving(&rig, 1);
    assert_eq!(rig.data().hint, "Tap where to put Track 1");
    assert_eq!(rig.data().cancel, "Cancel");
    assert!(!rig.data().menu);
    assert!(rig.row(1).held && !rig.row(0).held);
    tap(&rig, 3);
    let fresh = rig.fresh();
    assert_eq!(fresh.len(), 1);
    assert_eq!(fresh[0].1, LmsAction::QueueMove { from: 1, to: 3 });
    assert!(!rig.data().moving);
    assert!(rig.row(1).waiting);
    // A second tap comes before LMS answered.
    tap(&rig, 4);
    assert!(rig.fresh().is_empty());
    rig.reply(fresh[0].0, Ok(LmsReply::Done));
    becomes(&rig, &[0, 2, 3, 1, 4], 1, 2.0);
    assert_eq!(
        ids(&rig),
        ["Track 0", "Track 2", "Track 3", "Track 1", "Track 4"]
    );
    assert_eq!(rig.marked(), [1]);
    assert!(rig.rows().iter().all(|r| !r.waiting && !r.held));
    assert!(rig.data().menu);
}

#[test]
fn its_own_place_drops_the_move() {
    let rig = Rig::new();
    rig.open(0, 5);
    moving(&rig, 2);
    tap(&rig, 2);
    assert!(!rig.data().moving);
    assert!(rig.fresh().is_empty());
}

#[test]
fn a_place_not_loaded_yet_takes_the_track() {
    let rig = Rig::new();
    rig.open(0, 500);
    moving(&rig, 1);
    rig.ui.invoke_queue_scrolled(417, 6);
    rig.fresh();
    assert!(!rig.row(420).loaded);
    tap(&rig, 420);
    let sent = rig.fresh();
    assert_eq!(
        sent.last().unwrap().1,
        LmsAction::QueueMove { from: 1, to: 420 }
    );
}

#[test]
fn cancel_and_back_drop_the_move() {
    let rig = Rig::new();
    rig.open(0, 5);
    moving(&rig, 2);
    rig.ui.invoke_queue_let_go();
    assert!(!rig.data().moving);
    assert!(!rig.row(2).held);
    // The page has nothing to go back to, and stays.
    moving(&rig, 3);
    rig.ui.invoke_queue_let_go();
    assert_eq!(rig.ui.get_page(), Page::Queue);
    tap(&rig, 4);
    let sent = rig.fresh();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, LmsAction::QueuePlay(4), "a tap plays again");
}

#[test]
fn a_move_left_alone_ends_by_itself() {
    let rig = Rig::new();
    rig.open(0, 200);
    let almost = Duration::from_secs(59);
    moving(&rig, 2);
    advance_clock(almost);
    rig.ui.invoke_queue_touched();
    advance_clock(almost);
    assert!(rig.data().moving, "a touch starts the minute again");
    rig.ui.invoke_queue_scrolled(20, 6);
    advance_clock(almost);
    assert!(rig.data().moving, "so does the list that scrolls");
    advance_clock(Duration::from_secs(2));
    assert!(!rig.data().moving);
    assert!(rig.screen.borrow().queue().held().is_none());
}

#[test]
fn a_move_follows_its_track() {
    let rig = Rig::new();
    rig.open(0, 5);
    moving(&rig, 3);
    changed(&rig, &[0, 3, 1, 2, 4], 0, 2.0);
    tap(&rig, 4);
    assert!(rig.data().moving, "nobody knows yet where the track is");
    read(&rig, &[0, 3, 1, 2, 4], 0);
    assert!(rig.fresh().is_empty());
    assert!(rig.data().moving && rig.row(1).held && !rig.row(3).held);
    tap(&rig, 4);
    assert_eq!(rig.fresh()[0].1, LmsAction::QueueMove { from: 1, to: 4 });
}

#[test]
fn a_move_whose_track_is_gone_or_there_twice_ends() {
    for after in [vec![0, 1, 2, 4], vec![0, 3, 1, 3, 4]] {
        let rig = Rig::new();
        rig.open(0, 5);
        moving(&rig, 3);
        becomes(&rig, &after, 0, 2.0);
        assert!(!rig.data().moving);
        assert!(rig.rows().iter().all(|r| !r.held));
        assert!(rig.fresh().is_empty());
        assert_eq!(rig.screen.borrow_mut().take_news(), Some(HeldChange::Lost));
        // A minute later there is nothing left to end.
        advance_clock(Duration::from_secs(61));
        assert!(rig.data().menu);
    }
}

#[test]
fn a_swiped_row_removes_its_track() {
    let rig = Rig::new();
    rig.open(0, 5);
    swipe(&rig, 2, 0.3);
    assert_eq!(rig.ui.get_queue_swipe(), crate::RowSwipeData::default());
    swipe(&rig, 2, 0.8);
    assert_eq!(open_row(&rig), Some(2));
    assert_eq!(rig.data().remove, "Remove");
    rig.ui.invoke_queue_remove(3);
    assert!(rig.fresh().is_empty(), "the key of another row");
    rig.ui.invoke_queue_remove(2);
    rig.ui.invoke_queue_remove(2);
    let sent = rig.fresh();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, LmsAction::QueueRemove(2));
    assert_eq!(open_row(&rig), None);
    assert!(rig.row(2).waiting);
    // While LMS works on it, no row moves aside.
    swipe(&rig, 1, 1.0);
    assert_eq!(open_row(&rig), None);
    rig.reply(sent[0].0, Ok(LmsReply::Done));
    becomes(&rig, &[0, 1, 3, 4], 0, 2.0);
    assert_eq!(ids(&rig), ["Track 0", "Track 1", "Track 3", "Track 4"]);
    swipe(&rig, 1, 1.0);
    assert_eq!(open_row(&rig), Some(1));
}

#[test]
fn a_touch_elsewhere_puts_the_row_back() {
    let rig = Rig::new();
    rig.open(0, 5);
    for elsewhere in [
        (|rig: &Rig| tap(rig, 4)) as fn(&Rig),
        |rig| rig.ui.invoke_queue_elsewhere(),
        |rig| rig.ui.invoke_queue_swiped(1, 0.0, 0.4),
        |rig| assert!(rig.screen.borrow_mut().menu_of(&rig.ui, 2).is_none()),
        |rig| assert_eq!(rig.screen.borrow_mut().whole(&rig.ui), Some(5)),
    ] {
        swipe(&rig, 2, 1.0);
        assert_eq!(open_row(&rig), Some(2));
        elsewhere(&rig);
        rig.ui.invoke_queue_swipe_released();
        assert_eq!(open_row(&rig), None);
        assert!(rig.screen.borrow().queue().held().is_none());
        assert!(rig.fresh().is_empty(), "nothing is played");
    }
    swipe(&rig, 2, 1.0);
    tap(&rig, 2);
    assert_eq!(open_row(&rig), Some(2), "the open row takes no tap");
    assert!(rig.fresh().is_empty());
    swipe(&rig, 4, 1.0);
    assert_eq!(open_row(&rig), Some(4));
    assert_eq!(rig.screen.borrow().queue().held(), Some(4));
}

#[test]
fn a_swiped_row_follows_its_track() {
    let rig = Rig::new();
    rig.open(0, 5);
    swipe(&rig, 3, 1.0);
    changed(&rig, &[0, 3, 1, 2, 4], 0, 2.0);
    assert_eq!(open_row(&rig), None, "another track may be at its place");
    rig.ui.invoke_queue_remove(3);
    read(&rig, &[0, 3, 1, 2, 4], 0);
    assert_eq!(open_row(&rig), Some(1));
    rig.ui.invoke_queue_remove(1);
    let sent = rig.fresh();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, LmsAction::QueueRemove(1));
}

#[test]
fn a_swiped_row_is_dropped_with_its_track() {
    let rig = Rig::new();
    rig.open(0, 5);
    swipe(&rig, 3, 1.0);
    becomes(&rig, &[0, 1, 2, 4], 0, 2.0);
    assert_eq!(open_row(&rig), None);
    assert_eq!(rig.screen.borrow_mut().take_news(), Some(HeldChange::Lost));
    // A finger was halfway: it is not heard any more.
    rig.ui.invoke_queue_swiped(1, -0.2, 0.0);
    rig.ui.invoke_queue_swiped(1, -0.3, 0.0);
    becomes(&rig, &[0, 1, 4], 0, 3.0);
    assert_eq!(rig.ui.get_queue_swipe(), crate::RowSwipeData::default());
    assert!(rig.screen.borrow().queue().held().is_none());
    assert_eq!(rig.screen.borrow_mut().take_news(), None);
}

#[test]
fn a_touch_while_the_swiped_track_is_searched_puts_it_back() {
    let rig = Rig::new();
    rig.open(0, 5);
    swipe(&rig, 3, 1.0);
    changed(&rig, &[0, 3, 1, 2, 4], 0, 2.0);
    rig.ui.invoke_queue_elsewhere();
    read(&rig, &[0, 3, 1, 2, 4], 0);
    assert_eq!(open_row(&rig), None);
    assert!(rig.screen.borrow().queue().held().is_none());
}

#[test]
fn removing_the_last_track_leaves_the_empty_queue() {
    let rig = Rig::new();
    rig.open(0, 1);
    swipe(&rig, 0, 1.0);
    rig.ui.invoke_queue_remove(0);
    let sent = rig.fresh();
    assert_eq!(sent[0].1, LmsAction::QueueRemove(0));
    rig.reply(sent[0].0, Ok(LmsReply::Done));
    rig.player(NowPlaying {
        index: None,
        tracks: 0,
        track: None,
        ..playing(0, 1, 2.0)
    });
    rig.settle(0, None);
    assert_eq!(rig.data().state, QueueState::Empty);
    assert!(!rig.data().menu);
    assert_eq!(rig.screen.borrow_mut().whole(&rig.ui), None);
}

#[test]
fn a_refused_edit_puts_the_row_back_and_says_so() {
    let rig = Rig::new();
    rig.open(0, 5);
    moving(&rig, 1);
    tap(&rig, 3);
    let sent = rig.fresh();
    rig.reply(sent[0].0, no());
    let data = rig.data();
    assert!(data.banner);
    assert_eq!(data.banner_title, "Couldn\u{2019}t do that");
    assert_eq!(rig.row(1).title, "Track 1");
    // LMS may have done it: the rows wait for the playlist, no longer than after a success.
    assert!(rig.row(1).waiting);
    tap(&rig, 2);
    assert!(rig.fresh().is_empty());
    advance_clock(Duration::from_secs(4));
    rig.settle(5, Some(0));
    assert!(!rig.row(1).waiting);
    swipe(&rig, 2, 1.0);
    rig.ui.invoke_queue_remove(2);
    assert!(!rig.data().banner, "another try");
    rig.reply(rig.fresh()[0].0, Ok(LmsReply::Done));
    becomes(&rig, &[0, 1, 3, 4], 0, 2.0);
    rig.sink.full.set(true);
    swipe(&rig, 2, 1.0);
    rig.ui.invoke_queue_remove(2);
    assert_eq!(rig.data().banner_title, "Couldn\u{2019}t do that");
    assert!(!rig.row(2).waiting);
}

#[test]
fn an_edit_without_a_new_playlist_does_not_hold_the_rows() {
    let rig = Rig::new();
    rig.open(0, 5);
    moving(&rig, 1);
    tap(&rig, 3);
    rig.reply(rig.fresh()[0].0, Ok(LmsReply::Done));
    assert!(rig.row(1).waiting);
    // The new playlist only comes with the player state, which starts the wait.
    rig.player(playing(0, 5, 1.0));
    advance_clock(Duration::from_secs(4));
    rig.settle(5, Some(0));
    assert!(!rig.row(1).waiting);
    tap(&rig, 2);
    assert_eq!(rig.fresh()[0].1, LmsAction::QueuePlay(2));
}

#[test]
fn an_answer_that_never_comes_does_not_hold_the_rows_for_ever() {
    let rig = Rig::new();
    rig.open(0, 5);
    let ticket = Ticket {
        lane: melosik_core::Lane::ItemRun,
        seq: 1,
    };
    rig.screen.borrow_mut().changed_elsewhere(&rig.ui, ticket);
    // LMS may take twenty seconds to perform a command and to answer it.
    advance_clock(Duration::from_secs(21));
    tap(&rig, 2);
    assert!(rig.fresh().is_empty());
    advance_clock(Duration::from_secs(5));
    rig.settle(5, Some(0));
    tap(&rig, 2);
    assert_eq!(rig.fresh()[0].1, LmsAction::QueuePlay(2));
}

#[test]
fn a_track_that_starts_late_does_not_take_the_question_away() {
    let rig = Rig::new();
    rig.open(0, 5);
    tap(&rig, 2);
    let play = rig.fresh()[0].0;
    clearing(&rig);
    rig.reply(play, Ok(LmsReply::Done));
    assert_eq!(rig.ui.get_page(), Page::Queue);
    assert!(rig.ui.get_queue_confirm().open);
}

#[test]
fn clearing_is_asked_first() {
    let rig = Rig::new();
    rig.open(2, 6);
    clearing(&rig);
    let asked = rig.ui.get_queue_confirm();
    assert_eq!(asked.title, "Clear the queue?");
    assert_eq!(
        asked.detail,
        "6 tracks will be removed and the music stops."
    );
    assert_eq!(
        (asked.cancel.as_str(), asked.ok.as_str()),
        ("Cancel", "Clear")
    );
    rig.ui.invoke_queue_clear_cancel();
    assert!(!rig.ui.get_queue_confirm().open);
    rig.ui.invoke_queue_clear_ok();
    assert!(rig.fresh().is_empty());
    clearing(&rig);
    rig.ui.invoke_queue_clear_ok();
    assert!(!rig.ui.get_queue_confirm().open);
    let sent = rig.fresh();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, LmsAction::QueueClear);
    assert!(rig.rows().iter().all(|r| !r.waiting));
    rig.reply(sent[0].0, no());
    assert_eq!(rig.data().banner_title, "Couldn\u{2019}t do that");
}

#[test]
fn the_question_follows_the_queue() {
    let rig = Rig::new();
    rig.open(2, 6);
    clearing(&rig);
    becomes(&rig, &[0, 1, 2], 2, 2.0);
    let asked = rig.ui.get_queue_confirm();
    assert!(asked.open);
    assert_eq!(
        asked.detail,
        "3 tracks will be removed and the music stops."
    );
    rig.player(NowPlaying {
        index: None,
        tracks: 0,
        track: None,
        ..playing(0, 1, 3.0)
    });
    rig.settle(0, None);
    assert!(!rig.ui.get_queue_confirm().open, "nothing left to clear");
}

#[test]
fn another_server_or_another_page_drops_it_all() {
    for leave in [
        (|rig: &Rig| rig.update(UiUpdate::ServerChanged)) as fn(&Rig),
        |rig| {
            rig.ui.invoke_choose(Page::Clock);
            // The window tells a change of page at its next turn.
            advance_clock(Duration::ZERO);
            rig.ui.invoke_end_slide();
        },
    ] {
        for hold in [
            (|rig: &Rig| moving(rig, 1)) as fn(&Rig),
            |rig| swipe(rig, 1, 1.0),
            clearing,
        ] {
            let rig = Rig::new();
            rig.open(2, 6);
            hold(&rig);
            leave(&rig);
            assert!(!rig.data().moving);
            assert_eq!(open_row(&rig), None);
            assert!(!rig.ui.get_queue_confirm().open);
            assert!(rig.screen.borrow().queue().held().is_none());
        }
    }
}

#[test]
fn a_move_reads_a_finger_that_drifted_as_no_tap() {
    let rig = Rig::new();
    rig.open(0, 5);
    moving(&rig, 1);
    assert!(!rig.ui.invoke_queue_tapped(3, -0.8, 0.0));
    swipe(&rig, 3, 1.0);
    assert_eq!(open_row(&rig), None);
    assert!(rig.data().moving);
    assert!(rig.screen.borrow_mut().menu_of(&rig.ui, 3).is_none());
    assert_eq!(rig.screen.borrow_mut().whole(&rig.ui), None);
    rig.ui.invoke_queue_remove(3);
    assert!(rig.fresh().is_empty());
}

#[test]
fn an_edit_that_waited_too_long_says_no_response() {
    let rig = Rig::new();
    rig.open(0, 5);
    moving(&rig, 1);
    tap(&rig, 3);
    rig.reply(rig.fresh()[0].0, Err(LmsFailure::Expired));
    assert_eq!(rig.data().banner_title, "No response");
    assert!(!rig.row(1).waiting, "never sent");
    tap(&rig, 2);
    assert_eq!(rig.fresh()[0].1, LmsAction::QueuePlay(2));
}

#[test]
fn clear_is_dimmed_during_an_edit() {
    let rig = Rig::new();
    rig.open(0, 5);
    swipe(&rig, 1, 1.0);
    rig.ui.invoke_queue_remove(1);
    clearing(&rig);
    assert!(rig.ui.get_queue_confirm().ok_dim);
    let edit = rig.fresh()[0].0;
    rig.ui.invoke_queue_clear_ok();
    assert!(rig.fresh().is_empty());
    assert!(rig.ui.get_queue_confirm().open, "the question stays");
    rig.reply(edit, Ok(LmsReply::Done));
    assert!(rig.ui.get_queue_confirm().ok_dim);
    becomes(&rig, &[0, 2, 3, 4], 0, 2.0);
    assert!(!rig.ui.get_queue_confirm().ok_dim);
    rig.ui.invoke_queue_clear_ok();
    assert_eq!(rig.fresh()[0].1, LmsAction::QueueClear);
}

/// An edit never answered, its pages timing out until no more are asked by themselves.
fn left_unread(rig: &Rig) {
    let ticket = Ticket {
        lane: melosik_core::Lane::ItemRun,
        seq: 1,
    };
    rig.screen.borrow_mut().changed_elsewhere(&rig.ui, ticket);
    advance_clock(Duration::from_secs(26));
    let mut fresh = rig.fresh();
    assert_eq!(fresh.len(), 1);
    while let Some((ticket, action)) = fresh.pop() {
        assert!(matches!(action, LmsAction::QueuePage { .. }));
        rig.reply(ticket, Err(LmsFailure::TimedOut));
        fresh = rig.fresh();
    }
}

/// The next state asks the page once, and its answer gives the rows back.
fn asked_again(rig: &Rig, current: u32) {
    rig.player(playing(current, 5, 1.0));
    let fresh = rig.fresh();
    assert_eq!(fresh.len(), 1);
    rig.player(playing(current, 5, 1.0));
    assert!(rig.fresh().is_empty());
    rig.reply(fresh[0].0, Ok(LmsReply::Queue(page(0, 5, Some(current)))));
    assert!(rig.fresh().is_empty());
}

#[test]
fn rows_left_unread_are_asked_again_on_the_queue_page() {
    for current in [0, 1] {
        let rig = Rig::new();
        rig.open(0, 5);
        left_unread(&rig);
        asked_again(&rig, current);
        tap(&rig, 2);
        assert_eq!(rig.fresh()[0].1, LmsAction::QueuePlay(2));
    }
}

#[test]
fn rows_left_unread_are_asked_again_over_now_playing() {
    let rig = Rig::new();
    rig.player(playing(0, 5, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    advance_clock(Duration::ZERO);
    rig.settle(5, Some(0));
    left_unread(&rig);
    asked_again(&rig, 0);
    assert!(!rig.ui.get_order_held());
}

#[test]
fn player_states_with_nothing_to_read_ask_nothing() {
    let rig = Rig::new();
    rig.open(0, 5);
    for current in [0, 0, 1, 1] {
        rig.player(playing(current, 5, 1.0));
    }
    assert!(rig.fresh().is_empty());
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    advance_clock(Duration::ZERO);
    rig.settle(5, Some(1));
    for _ in 0..3 {
        rig.player(playing(1, 5, 1.0));
    }
    assert!(rig.fresh().is_empty());
}
