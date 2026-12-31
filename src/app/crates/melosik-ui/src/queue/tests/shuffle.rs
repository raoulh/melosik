use super::edits::{NEVER_SENT, becomes, done, refusal, run};
use super::*;

fn order(seq: u64) -> Ticket {
    Ticket {
        lane: Lane::Shuffle,
        seq,
    }
}

fn shuffled_state(shuffle: Shuffle, tracks: u32, stamp: f64) -> NowPlaying {
    NowPlaying {
        shuffle: Some(shuffle),
        ..playing(0, tracks, stamp)
    }
}

/// Every command that names an index or changes one is refused.
fn takes_no_edit(q: &mut Queue) {
    let held = q.held().is_some();
    assert!(!q.can_shuffle());
    assert!(q.busy());
    assert!(q.play(1).is_none());
    assert!(q.move_held(3).is_none());
    assert!(q.play_held_next().is_none());
    assert!(q.remove_held().is_none());
    assert!(q.clear().is_none());
    assert_eq!(q.held().is_some(), held, "a refused edit lets nothing go");
}

/// The rows read again in the order `ids`.
fn reads(q: &mut Queue, ids: &[u32]) {
    let (ticket, _) = sent(q.next_command());
    assert!(q.answer(reply(ticket, listed(ids, 0))));
}

#[test]
fn no_index_is_named_between_a_shuffle_and_the_list_that_follows() {
    let mut q = opened(0, 5);
    assert!(q.can_shuffle());
    assert!(q.hold(2));
    q.shuffled(order(1), Shuffle::Tracks);
    takes_no_edit(&mut q);
    assert_eq!(q.wait().map(|(wait, _)| wait), Some(Wait::Answer));

    assert!(q.answered_elsewhere(&done(order(1))));
    takes_no_edit(&mut q);
    assert_eq!(q.wait().map(|(wait, _)| wait), Some(Wait::Playlist));
    assert!(q.shuffling());

    assert_eq!(
        q.now_playing(&shuffled_state(Shuffle::Tracks, 5, 2.0)),
        Change::Reload
    );
    assert!(!q.shuffling());
    assert!(q.held().is_none(), "searched in the new order");
    assert!(q.remove_held().is_none());
    assert!(q.play(1).is_none(), "the old rows are gone");
    reads(&mut q, &[0, 4, 1, 3, 2]);
    assert_eq!(q.held(), Some(4));
    let (_, action) = sent(q.remove_held());
    assert_eq!(action, LmsAction::QueueRemove(4));
}

#[test]
fn a_shuffle_waits_for_the_command_under_way() {
    let edits: [fn(&mut Queue) -> Option<UiCommand>; 5] = [
        |q| q.move_held(1),
        Queue::play_held_next,
        Queue::remove_held,
        Queue::clear,
        |q| q.play(1),
    ];
    for edit in edits {
        let mut q = opened(0, 5);
        assert!(q.hold(3));
        let (ticket, _) = sent(edit(&mut q));
        assert!(!q.can_shuffle());
        q.answer(refusal(ticket));
        if q.overdue() {
            reads(&mut q, &[0, 1, 2, 3, 4]);
        }
        assert!(q.can_shuffle());
    }
    let mut q = opened(0, 5);
    q.changed_elsewhere(run(1));
    assert!(!q.can_shuffle());
}

/// Its push left LMS before the shuffle was performed: the order it brings is not the new one.
#[test]
fn an_edit_made_elsewhere_does_not_end_the_wait() {
    let mut q = opened(0, 5);
    q.shuffled(order(1), Shuffle::Tracks);
    q.now_playing(&shuffled_state(Shuffle::Off, 6, 2.0));
    reads(&mut q, &[0, 1, 2, 3, 4, 5]);
    takes_no_edit(&mut q);
    q.answered_elsewhere(&done(order(1)));
    takes_no_edit(&mut q);
    q.now_playing(&shuffled_state(Shuffle::Off, 7, 3.0));
    takes_no_edit(&mut q);
    q.now_playing(&shuffled_state(Shuffle::Tracks, 7, 4.0));
    assert!(!q.busy());
}

#[test]
fn the_same_order_asked_by_another_controller_first_does_not_end_the_wait() {
    let mut q = opened(0, 5);
    q.shuffled(order(1), Shuffle::Tracks);
    q.now_playing(&shuffled_state(Shuffle::Tracks, 5, 2.0));
    takes_no_edit(&mut q);
    q.answered_elsewhere(&done(order(1)));
    takes_no_edit(&mut q);
    q.now_playing(&shuffled_state(Shuffle::Tracks, 5, 3.0));
    assert!(!q.busy());
}

#[test]
fn a_menu_command_sent_after_a_shuffle_waits_for_its_own_list() {
    let mut q = opened(0, 5);
    q.shuffled(order(1), Shuffle::Tracks);
    q.changed_elsewhere(run(1));
    q.answered_elsewhere(&done(order(1)));
    q.answered_elsewhere(&done(run(1)));
    q.now_playing(&shuffled_state(Shuffle::Tracks, 5, 2.0));
    assert!(!q.shuffling());
    assert!(q.busy());
    q.now_playing(&shuffled_state(Shuffle::Tracks, 6, 3.0));
    assert!(!q.busy());
}

#[test]
fn a_shuffle_by_another_controller_is_followed_like_any_edit() {
    let mut q = opened(0, 5);
    assert!(q.hold(1));
    let change = q.now_playing(&shuffled_state(Shuffle::Albums, 5, 2.0));
    assert_eq!(change, Change::Reload);
    assert!(q.held().is_none());
    assert!(q.remove_held().is_none());
    reads(&mut q, &[0, 3, 2, 1, 4]);
    let (_, action) = sent(q.remove_held());
    assert_eq!(action, LmsAction::QueueRemove(3));
}

#[test]
fn a_shuffle_that_did_not_happen_gives_the_queue_back() {
    for failure in NEVER_SENT {
        let mut q = opened(0, 5);
        assert!(q.hold(2));
        q.shuffled(order(1), Shuffle::Tracks);
        q.answered_elsewhere(&LmsAnswer {
            ticket: order(1),
            result: Err(failure),
        });
        assert!(q.can_shuffle());
        assert_eq!(q.held(), Some(2));
    }
}

/// A request that timed out may have been performed, and so may one whose answer was lost.
#[test]
fn the_rows_are_read_again_when_nothing_tells_the_order() {
    let answers: [fn(&mut Queue); 2] = [
        |q| assert!(q.answered_elsewhere(&refusal(order(1)))),
        |_| (),
    ];
    for answer in answers {
        let mut q = opened(0, 5);
        q.shuffled(order(1), Shuffle::Tracks);
        answer(&mut q);
        takes_no_edit(&mut q);
        assert!(q.overdue());
        assert!(q.play(1).is_none(), "the rows are asked again");
        reads(&mut q, &[0, 4, 3, 2, 1]);
        assert!(q.can_shuffle());
        assert!(q.play(1).is_some());
    }
}

/// The page read ahead of the player state has the new order; the index of the track playing,
/// known from the player state, is still an old one.
#[test]
fn a_page_with_the_new_order_still_waits_for_the_player_state() {
    let mut q = Queue::new();
    q.now_playing(&shuffled_state(Shuffle::Off, 5, 1.0));
    q.shuffled(order(1), Shuffle::Tracks);
    q.answered_elsewhere(&done(order(1)));
    q.enter();
    let (ticket, _) = sent(q.next_command());
    let mut page = listed(&[0, 4, 1, 3, 2], 0);
    page.timestamp = Some(2.0);
    assert!(q.answer(reply(ticket, page)));
    assert!(q.shuffling());
    assert!(!q.can_shuffle());
    q.now_playing(&shuffled_state(Shuffle::Tracks, 5, 2.0));
    assert!(!q.shuffling());
    assert!(q.can_shuffle());
}

/// The player state then has the stamp of the page: only the order it says ends the wait.
#[test]
fn a_page_read_before_the_answer_to_a_shuffle_leaves_the_order_to_the_player_state() {
    for (told, busy) in [(Shuffle::Tracks, false), (Shuffle::Off, true)] {
        let mut q = opened(0, 300);
        q.set_window(120, 8);
        let (ticket, _) = sent(q.next_command());
        q.shuffled(order(1), Shuffle::Tracks);
        q.changed_elsewhere(run(1));
        let mut read = page(100, 300, None);
        read.timestamp = Some(2.0);
        assert!(q.answer(reply(ticket, read)));
        assert!(q.answered_elsewhere(&done(order(1))));
        assert!(q.shuffling());
        assert_eq!(q.now_playing(&shuffled_state(told, 300, 2.0)), Change::None);
        assert_eq!(q.shuffling(), busy, "{told:?}");
        assert!(q.answered_elsewhere(&done(run(1))));
        assert!(q.busy(), "the command sent after it is not in this page");
        q.now_playing(&shuffled_state(Shuffle::Tracks, 299, 3.0));
        assert_eq!(q.busy(), busy, "{told:?}: one playlist, one command");
    }
}

#[test]
fn a_shuffle_goes_on_when_the_page_is_left() {
    let mut q = opened(0, 5);
    q.shuffled(order(1), Shuffle::Albums);
    q.leave();
    assert!(q.busy());
    q.answered_elsewhere(&done(order(1)));
    q.enter();
    takes_no_edit(&mut q);
    q.now_playing(&shuffled_state(Shuffle::Albums, 5, 2.0));
    assert!(!q.busy());
    q.shuffled(order(2), Shuffle::Off);
    q.server_changed();
    assert!(!q.shuffling());
    assert!(!q.answered_elsewhere(&done(order(2))));
}

#[test]
fn a_move_after_a_shuffle_counts_from_the_new_rows() {
    let mut q = opened(0, 5);
    q.shuffled(order(1), Shuffle::Tracks);
    q.answered_elsewhere(&done(order(1)));
    q.now_playing(&shuffled_state(Shuffle::Tracks, 5, 2.0));
    reads(&mut q, &[0, 4, 1, 3, 2]);
    assert!(q.hold(1));
    let (ticket, action) = sent(q.move_held(3));
    assert_eq!(action, LmsAction::QueueMove { from: 1, to: 3 });
    q.answer(done(ticket));
    becomes(&mut q, &[0, 1, 3, 4, 2], 3.0);
    assert!(q.can_shuffle());
}

/// The shuffle pushes the old list in another order, the load pushes the new one: only a list
/// pushed after the answer is known to be the last.
#[test]
fn a_whole_list_shuffled_holds_the_queue_past_its_own_first_push() {
    let mut q = opened(0, 5);
    q.loaded_shuffled(run(1));
    takes_no_edit(&mut q);
    assert!(!q.shuffling(), "the segments are not those of a mode asked");
    q.now_playing(&shuffled_state(Shuffle::Tracks, 5, 2.0));
    takes_no_edit(&mut q);
    assert!(q.answered_elsewhere(&done(run(1))));
    takes_no_edit(&mut q);
    q.now_playing(&shuffled_state(Shuffle::Tracks, 9, 3.0));
    assert!(!q.busy());
    assert!(q.can_shuffle());
}

/// Every push came before the answer: nothing else will end the wait.
#[test]
fn a_whole_list_shuffled_does_not_hold_the_queue_for_ever() {
    let mut q = opened(0, 5);
    q.loaded_shuffled(run(1));
    q.now_playing(&shuffled_state(Shuffle::Tracks, 9, 3.0));
    q.answered_elsewhere(&done(run(1)));
    takes_no_edit(&mut q);
    assert_eq!(q.wait().map(|(wait, _)| wait), Some(Wait::Playlist));
    assert!(q.overdue());
    assert!(!q.busy());
}

#[test]
fn a_whole_list_that_was_never_sent_holds_nothing() {
    for failure in NEVER_SENT {
        let mut q = opened(0, 5);
        q.loaded_shuffled(run(1));
        assert!(q.answered_elsewhere(&LmsAnswer {
            ticket: run(1),
            result: Err(failure),
        }));
        assert!(!q.busy());
    }
}
