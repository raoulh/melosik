use super::*;

/// The queue shown changed to `ids`, and is read again.
pub(super) fn becomes(q: &mut Queue, ids: &[u32], stamp: f64) {
    let total = u32::try_from(ids.len()).unwrap();
    assert_eq!(q.now_playing(&playing(0, total, stamp)), Change::Reload);
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(0));
    assert!(q.answer(reply(ticket, listed(ids, 0))));
}

pub(super) fn done(ticket: Ticket) -> LmsAnswer {
    LmsAnswer {
        ticket,
        result: Ok(LmsReply::Done),
    }
}

pub(super) fn refusal(ticket: Ticket) -> LmsAnswer {
    LmsAnswer {
        ticket,
        result: Err(LmsFailure::Failed("no".into())),
    }
}

pub(super) fn run(seq: u64) -> Ticket {
    Ticket {
        lane: melosik_core::Lane::ItemRun,
        seq,
    }
}

/// What LMS never got, or never will.
pub(super) const NEVER_SENT: [LmsFailure; 3] = [
    LmsFailure::Expired,
    LmsFailure::Busy,
    LmsFailure::NotConnected,
];

/// LMS as it moves a track: `to` is the index the track has afterwards.
fn moved(ids: &[u32], from: u32, to: u32) -> Vec<u32> {
    let mut ids = ids.to_vec();
    let id = ids.remove(from as usize);
    ids.insert(to as usize, id);
    ids
}

#[test]
fn a_move_is_sent_with_the_index_of_the_place_tapped() {
    let ids = [0, 1, 2, 3, 4];
    // Up, down, to both ends, across the current track, which is the third.
    for (from, to) in [(3, 1), (1, 3), (4, 0), (0, 4), (2, 0), (1, 2), (3, 2)] {
        let mut q = opened(2, 5);
        assert!(q.hold(from));
        let place = q.track(to).unwrap().id;
        let (ticket, action) = sent(q.move_held(to));
        assert_eq!(action, LmsAction::QueueMove { from, to });
        assert_eq!(q.waiting(), Some(from));
        assert!(q.held().is_none(), "one move only");
        q.answer(done(ticket));
        let after = moved(&ids, from, to);
        becomes(&mut q, &after, 2.0);
        assert_eq!(q.track(to).unwrap().id, Some(from.into()));
        assert_ne!(q.track(to).unwrap().id, place);
        assert_eq!(q.waiting(), None);
        assert!(!q.busy());
    }
}

#[test]
fn a_page_read_before_an_edit_does_not_bring_the_row_back() {
    let mut q = opened(0, 300);
    q.set_window(120, 8);
    let (late, action) = sent(q.next_command());
    assert_eq!(action, asked(100));
    assert!(q.hold(2));
    let (edit, _) = sent(q.remove_held());
    assert_eq!(q.take_left(), Some(UiCommand::Drop(late)));
    // Both are at LMS: the page can come before the answer to the edit, or after it.
    assert!(!q.answer(reply(late, page(100, 300, None))));
    q.answer(done(edit));
    assert!(!q.answer(reply(late, page(100, 300, None))));
    assert!(q.row(150).is_none());
    assert!(q.next_command().is_none(), "before LMS tells the change");

    assert_eq!(q.now_playing(&playing(0, 299, 2.0)), Change::Reload);
    let (ticket, _) = sent(q.next_command());
    assert!(!q.answer(reply(late, page(100, 300, None))));
    assert!(q.answer(reply(ticket, page(0, 299, Some(0)))));
    assert_eq!(q.total(), 299);
}

#[test]
fn a_page_read_before_the_edit_of_another_screen_is_read_again() {
    // LMS tells the change before or after the page it had already read.
    for told_first in [true, false] {
        let mut q = opened(0, 300);
        q.set_window(120, 8);
        let (late, _) = sent(q.next_command());
        q.changed_elsewhere(run(1));
        let mut old = page(100, 300, None);
        old.timestamp = Some(1.0);
        if !told_first {
            assert!(q.answer(reply(late, old.clone())));
        }
        assert_eq!(q.now_playing(&playing(0, 299, 2.0)), Change::Reload);
        if told_first {
            assert!(!q.answer(reply(late, old)));
        }
        assert!(q.answered_elsewhere(&done(run(1))));
        let (ticket, action) = sent(q.next_command());
        let LmsAction::QueuePage { start, .. } = action else {
            panic!("expected a page, got {action:?}");
        };
        let mut new = page(start, 299, None);
        new.timestamp = Some(2.0);
        assert!(q.answer(reply(ticket, new)));
        assert_eq!(q.total(), 299, "{told_first}");
    }
}

#[test]
fn a_move_to_its_own_place_or_past_the_end_sends_nothing() {
    let mut q = opened(0, 5);
    assert!(q.hold(2));
    assert!(q.move_held(2).is_none());
    assert!(q.move_held(5).is_none());
    assert_eq!(q.held(), Some(2));
    q.release();
    assert!(q.move_held(3).is_none());
    assert!(q.remove_held().is_none());
}

#[test]
fn play_next_puts_the_track_after_the_one_playing() {
    let ids = [0, 1, 2, 3, 4];
    for (from, to) in [(0, 2), (1, 2), (4, 3)] {
        let mut q = opened(2, 5);
        assert!(q.hold(from));
        let (_, action) = sent(q.play_held_next());
        assert_eq!(action, LmsAction::QueueMove { from, to });
        let after = moved(&ids, from, to);
        let playing = after.iter().position(|id| *id == 2).unwrap();
        assert_eq!(after[playing + 1], from);
    }
    for already in [2, 3] {
        let mut q = opened(2, 5);
        assert!(q.hold(already));
        assert!(q.play_held_next().is_none());
        assert!(!q.busy());
    }
}

#[test]
fn a_track_held_out_of_the_pages_kept_can_be_played() {
    let mut q = opened(0, 1000);
    assert!(q.hold(3));
    q.set_window(800, 8);
    while let Some(cmd) = q.next_command() {
        let (ticket, action) = sent(Some(cmd));
        let LmsAction::QueuePage { start, .. } = action else {
            panic!("expected a page, got {action:?}");
        };
        q.answer(reply(ticket, page(start, 1000, Some(0))));
    }
    assert!(q.track(3).is_none());
    assert!(q.play(4).is_none(), "not held, not known");
    assert_eq!(sent(q.play(3)).1, LmsAction::QueuePlay(3));
}

#[test]
fn a_command_of_a_menu_that_changes_the_queue_holds_its_indexes() {
    let ticket = run(1);
    let mut q = opened(0, 5);
    assert!(!q.answered_elsewhere(&done(ticket)), "sent by nobody");

    q.changed_elsewhere(ticket);
    assert!(q.busy() && q.play(3).is_none());
    assert!(q.answered_elsewhere(&done(ticket)));
    assert!(q.busy(), "its effect has not come yet");
    assert_eq!(q.waiting(), None, "no row of the queue is waiting");
    becomes(&mut q, &[0, 9, 1, 2, 3, 4], 2.0);
    assert!(!q.busy());

    for failure in NEVER_SENT {
        q.changed_elsewhere(ticket);
        let never = LmsAnswer {
            ticket,
            result: Err(failure),
        };
        assert!(q.answered_elsewhere(&never));
        assert!(!q.busy(), "what was not sent changes nothing");
    }

    q.changed_elsewhere(ticket);
    assert!(q.answered_elsewhere(&refusal(ticket)));
    assert!(q.busy(), "LMS may have done it all the same");
    becomes(&mut q, &[0, 9, 1], 2.5);
    assert!(!q.busy());

    q.changed_elsewhere(ticket);
    becomes(&mut q, &[0, 9, 1, 2], 3.0);
    assert!(q.busy(), "not answered yet");
    assert!(q.answered_elsewhere(&done(ticket)));
    assert!(!q.busy(), "its effect came before its answer");
}

#[test]
fn a_new_playlist_ends_the_wait_of_one_command_only() {
    // Whether the first answer comes before the first playlist or after it.
    for answered_first in [true, false] {
        let mut q = opened(0, 5);
        q.changed_elsewhere(run(1));
        q.changed_elsewhere(run(2));
        if answered_first {
            q.answered_elsewhere(&done(run(1)));
        }
        becomes(&mut q, &[0, 9, 1, 2, 3, 4], 2.0);
        if !answered_first {
            q.answered_elsewhere(&done(run(1)));
        }
        q.answered_elsewhere(&done(run(2)));
        assert!(q.busy(), "{answered_first}: the second is not in the rows");
        let mut late = q;
        becomes(&mut late, &[0, 8, 9, 1, 2, 3, 4], 3.0);
        assert!(!late.busy(), "{answered_first}");
    }
}

#[test]
fn an_answer_that_never_comes_does_not_hold_the_queue_for_ever() {
    let mut q = opened(0, 5);
    q.changed_elsewhere(run(1));
    assert!(q.overdue());
    assert!(q.busy(), "not before the rows are read");
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(0), "LMS may have done it");
    assert!(q.answer(reply(ticket, listed(&[0, 1, 2], 0))));
    assert!(!q.busy() && !q.overdue());
}

#[test]
fn both_answers_end_the_wait_of_an_edit_left_for_now_playing() {
    let mut q = opened(0, 5);
    assert!(q.hold(3));
    let (edit, _) = sent(q.remove_held());
    q.leave();
    q.prepare();
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(0));
    assert!(q.answered_elsewhere(&done(edit)));
    let read = QueuePage {
        timestamp: Some(2.0),
        ..listed(&[0, 1, 2, 4], 0)
    };
    assert!(q.answer(reply(ticket, read)));
    assert!(!q.busy());
}

#[test]
fn an_edit_started_from_now_playing_is_not_forgotten_either() {
    let mut q = opened(0, 5);
    q.leave();
    q.prepare();
    let (ticket, _) = sent(q.next_command());
    q.answer(reply(ticket, listed(&[0, 1, 2, 3, 4], 0)));
    assert!(q.hold(3));
    let (edit, _) = sent(q.remove_held());
    q.leave();
    assert!(q.busy());
    q.enter();
    assert!(q.answered_elsewhere(&done(edit)));
    assert!(q.busy(), "its effect has not come yet");
}

#[test]
fn leaving_the_page_does_not_end_the_wait_of_an_edit() {
    for answered in [false, true] {
        let mut q = opened(0, 5);
        assert!(q.hold(3));
        let (ticket, _) = sent(q.remove_held());
        if answered {
            q.answer(done(ticket));
        }
        q.leave();
        assert!(q.busy(), "answered: {answered}");
        if !answered {
            assert!(q.answered_elsewhere(&done(ticket)));
            assert!(q.busy(), "the answer comes without the page");
        }
        q.now_playing(&playing(0, 4, 2.0));
        assert!(!q.busy(), "answered: {answered}");
    }
}

#[test]
fn another_server_ends_every_wait() {
    let ticket = run(1);
    let mut q = opened(0, 5);
    assert!(q.hold(3));
    let (removed, _) = sent(q.remove_held());
    q.answer(done(removed));
    q.changed_elsewhere(ticket);
    q.server_changed();
    assert!(!q.busy());
}

#[test]
fn a_place_whose_row_is_not_loaded_is_valid() {
    let mut q = opened(0, 500);
    assert!(!q.hold(420), "a track not loaded cannot be held");
    assert!(q.hold(3));
    assert!(q.track(420).is_none());
    let (_, action) = sent(q.move_held(420));
    assert_eq!(action, LmsAction::QueueMove { from: 3, to: 420 });
}

#[test]
fn a_track_without_an_id_is_not_held() {
    let mut q = opened(0, 5);
    let (ticket, _) = {
        q.now_playing(&playing(0, 5, 2.0));
        sent(q.next_command())
    };
    let mut items = page(0, 5, Some(0));
    items.items[1].id = None;
    q.answer(reply(ticket, items));
    assert!(!q.hold(1));
    assert!(q.hold(2));
}

#[test]
fn no_second_command_while_an_edit_is_under_way() {
    let mut q = opened(0, 5);
    q.hold(2);
    let (ticket, action) = sent(q.remove_held());
    assert_eq!(action, LmsAction::QueueRemove(2));
    assert_eq!(q.waiting(), Some(2));
    let nothing_sent = |q: &mut Queue| {
        assert!(q.busy());
        assert!(q.play(1).is_none());
        assert!(q.hold(3));
        assert!(q.remove_held().is_none());
        assert!(q.move_held(0).is_none());
        assert!(q.clear().is_none());
        assert!(q.next_command().is_none());
        q.release();
    };
    nothing_sent(&mut q);
    // LMS did it, the rows shown are still the old ones.
    assert!(q.answer(done(ticket)));
    assert_eq!(q.waiting(), Some(2));
    assert!(matches!(q.wait(), Some((Wait::Playlist, _))));
    nothing_sent(&mut q);
    becomes(&mut q, &[0, 1, 3, 4], 2.0);
    assert_eq!(q.wait(), None);
    assert_eq!(q.waiting(), None);
    assert!(q.play(1).is_some());
    // Neither while a track asked to play has not been answered.
    q.hold(3);
    assert!(q.remove_held().is_none());
}

#[test]
fn the_new_playlist_may_come_before_the_answer() {
    let mut q = opened(0, 5);
    q.hold(2);
    let (ticket, _) = sent(q.remove_held());
    assert_eq!(q.now_playing(&playing(0, 4, 2.0)), Change::Reload);
    assert_eq!(q.waiting(), None, "the row of that index is another one");
    assert!(q.next_command().is_none());
    assert!(q.answer(done(ticket)));
    assert_eq!(q.wait(), None);
    let (_, action) = sent(q.next_command());
    assert_eq!(action, asked(0));
}

#[test]
fn a_refused_edit_leaves_the_queue_as_it_was() {
    let mut q = opened(0, 5);
    q.hold(4);
    let (ticket, _) = sent(q.move_held(0));
    assert!(q.answer(refusal(ticket)));
    assert!(matches!(q.take_outcome(), Some(Outcome::EditFailed(_))));
    assert_eq!(q.track(4).unwrap().id, Some(4));
    // A request that timed out may have been performed.
    assert!(q.busy() && q.play(1).is_none());
    assert_eq!(q.waiting(), Some(4));
    assert!(q.overdue());
    let (ticket, _) = sent(q.next_command());
    q.answer(reply(ticket, listed(&[0, 1, 2, 3, 4], 0)));
    assert!(!q.busy());
}

#[test]
fn an_edit_never_sent_frees_the_queue_at_once() {
    for failure in NEVER_SENT {
        let mut q = opened(0, 5);
        q.hold(4);
        let (ticket, _) = sent(q.move_held(0));
        q.answer(LmsAnswer {
            ticket,
            result: Err(failure.clone()),
        });
        assert_eq!(q.take_outcome(), Some(Outcome::EditFailed(failure)));
        assert_eq!(q.waiting(), None);
        assert!(!q.busy() && q.play(1).is_some());
    }
    let mut q = opened(0, 5);
    assert!(q.clear().is_some());
    q.refused();
    assert!(!q.busy());
    assert!(matches!(
        q.take_outcome(),
        Some(Outcome::EditFailed(LmsFailure::Busy))
    ));
}

#[test]
fn an_edit_that_changed_nothing_does_not_block_the_queue() {
    let mut q = opened(0, 5);
    assert!(!q.overdue());
    q.hold(2);
    let (ticket, _) = sent(q.remove_held());
    q.answer(done(ticket));
    assert!(q.hold(4));
    assert!(q.overdue());
    assert_eq!(q.take_held_change(), Some(HeldChange::Searching));
    let (ticket, _) = sent(q.next_command());
    q.answer(reply(ticket, listed(&[0, 1, 3, 4], 0)));
    assert!(!q.busy());
    assert_eq!(q.take_held_change(), Some(HeldChange::Found(3)));
}

#[test]
fn clearing_marks_no_row_and_an_empty_queue_has_nothing_to_clear() {
    let mut q = opened(0, 5);
    let (ticket, action) = sent(q.clear());
    assert_eq!(action, LmsAction::QueueClear);
    assert_eq!(q.waiting(), None);
    q.answer(done(ticket));
    assert_eq!(
        q.now_playing(&NowPlaying {
            playlist_timestamp: Some(2.0),
            ..NowPlaying::default()
        }),
        Change::Reload
    );
    assert_eq!(q.status(), Status::Empty);
    assert!(q.clear().is_none());
}

#[test]
fn a_track_held_is_followed_when_the_queue_changes() {
    let mut q = opened(0, 5);
    q.hold(3);
    q.now_playing(&playing(0, 6, 2.0));
    assert_eq!(q.take_held_change(), Some(HeldChange::Searching));
    assert_eq!(q.held(), None);
    assert!(q.move_held(0).is_none());
    let (ticket, _) = sent(q.next_command());
    q.answer(reply(ticket, listed(&[3, 9, 0, 1, 2, 4], 0)));
    assert_eq!(q.take_held_change(), Some(HeldChange::Found(0)));
    assert_eq!(q.held(), Some(0));
    let (_, action) = sent(q.move_held(5));
    assert_eq!(action, LmsAction::QueueMove { from: 0, to: 5 });
}

#[test]
fn a_track_gone_or_there_twice_is_lost() {
    for ids in [&[0, 1, 2, 4][..], &[0, 3, 1, 3, 4]] {
        let mut q = opened(0, 5);
        q.hold(3);
        becomes(&mut q, ids, 2.0);
        assert_eq!(q.take_held_change(), Some(HeldChange::Lost));
        assert_eq!(q.held(), None);
        assert!(q.remove_held().is_none());
    }
    // An emptied queue has nothing to read.
    let mut q = opened(0, 5);
    q.hold(3);
    q.now_playing(&NowPlaying::default());
    assert_eq!(q.take_held_change(), Some(HeldChange::Lost));
}

#[test]
fn a_track_that_already_was_twice_in_the_queue_is_held_as_long_as_nothing_changes() {
    let mut q = opened(0, 5);
    becomes(&mut q, &[7, 1, 7], 2.0);
    assert!(q.hold(2));
    let (_, action) = sent(q.remove_held());
    assert_eq!(action, LmsAction::QueueRemove(2));
}

#[test]
fn a_track_is_searched_in_every_page_before_it_is_followed() {
    let mut q = opened(0, 250);
    q.set_window(0, 8);
    q.hold(40);
    let mut read = Vec::new();
    q.now_playing(&playing(0, 251, 2.0));
    // The track 40 went to the last page.
    while let Some(command) = q.next_command() {
        assert_eq!(q.held(), None);
        let (ticket, action) = sent(Some(command));
        let LmsAction::QueuePage { start, .. } = action else {
            panic!("{action:?}");
        };
        read.push(start);
        let mut answer = page(start, 251, Some(0));
        for item in &mut answer.items {
            if item.id == Some(40) {
                item.id = Some(9999);
            } else if item.id == Some(250) {
                item.id = Some(40);
            }
        }
        q.answer(reply(ticket, answer));
    }
    assert!(read.contains(&200), "{read:?}");
    assert_eq!(q.held(), Some(250));
}

#[test]
fn a_queue_too_long_to_read_loses_the_track() {
    let mut q = opened(0, 2100);
    q.hold(3);
    q.now_playing(&playing(0, 2101, 2.0));
    assert_eq!(q.take_held_change(), Some(HeldChange::Lost));
}

#[test]
fn a_search_that_fails_loses_the_track() {
    let mut q = opened(0, 5);
    q.hold(3);
    q.now_playing(&playing(0, 6, 2.0));
    let (ticket, _) = sent(q.next_command());
    q.answer(refusal(ticket));
    assert_eq!(q.take_held_change(), Some(HeldChange::Lost));
}

#[test]
fn the_queue_changing_again_starts_the_search_again() {
    let mut q = opened(0, 5);
    q.hold(3);
    q.now_playing(&playing(0, 6, 2.0));
    let (old, _) = sent(q.next_command());
    q.now_playing(&playing(0, 4, 3.0));
    assert!(!q.answer(reply(old, listed(&[0, 1, 2, 3, 4, 5], 0))));
    let (ticket, _) = sent(q.next_command());
    q.answer(reply(ticket, listed(&[0, 3, 2, 1], 0)));
    assert_eq!(q.take_held_change(), Some(HeldChange::Found(1)));
}

#[test]
fn another_current_track_is_told_to_the_one_who_holds() {
    let mut q = opened(0, 5);
    assert_eq!(q.now_playing(&playing(1, 5, 1.0)), Change::Mark);
    assert_eq!(q.take_held_change(), None);
    q.hold(3);
    assert_eq!(q.now_playing(&playing(2, 5, 1.0)), Change::Mark);
    assert_eq!(q.take_held_change(), Some(HeldChange::Marked));
    assert_eq!(q.held(), Some(3));
}

#[test]
fn leaving_the_queue_or_the_server_forgets_the_track_held() {
    let mut q = opened(0, 5);
    q.hold(3);
    q.leave();
    assert_eq!((q.held(), q.take_held_change()), (None, None));
    let mut q = opened(0, 5);
    q.hold(3);
    q.server_changed();
    assert_eq!((q.held(), q.take_held_change()), (None, None));
}

#[test]
fn an_edit_cut_by_the_network_keeps_the_rows_until_they_are_read_again() {
    let mut q = opened(0, 5);
    assert!(q.hold(4));
    let (ticket, _) = sent(q.move_held(0));
    q.apply(&UiUpdate::Network(false));
    let cut = Err(LmsFailure::Failed("connection closed".into()));
    assert!(q.answer(LmsAnswer {
        ticket,
        result: cut
    }));
    assert!(q.overdue());
    assert_eq!(q.track(2).unwrap().id, Some(2), "the list is not emptied");
    assert!(q.next_command().is_none());
    // LMS may have moved the track: no index of these rows is used.
    assert!(q.busy() && q.play(2).is_none());
    q.apply(&UiUpdate::Network(true));
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(0));
    assert!(q.answer(reply(ticket, listed(&[4, 0, 1, 2, 3], 0))));
    assert_eq!(q.track(0).unwrap().id, Some(4));
    assert!(!q.busy());
    assert!(q.play(2).is_some());
}

#[test]
fn rows_left_unread_by_an_edit_are_asked_at_each_player_state_until_read() {
    let mut q = Queue::new();
    q.prepare();
    q.now_playing(&playing(0, 6, 1.0));
    let (ticket, _) = sent(q.next_command());
    assert!(q.answer(reply(ticket, page(0, 6, Some(0)))));
    q.changed_elsewhere(run(1));
    assert!(q.overdue());
    for _ in 0..3 {
        assert_eq!(late(&mut q, LmsFailure::TimedOut), asked(0));
    }
    assert!(q.next_command().is_none());
    assert!(q.busy() && q.play(2).is_none());

    q.now_playing(&playing(0, 6, 1.0));
    assert_eq!(late(&mut q, LmsFailure::TimedOut), asked(0));
    assert!(q.next_command().is_none(), "one request per state");

    q.now_playing(&playing(0, 6, 1.0));
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(0));
    assert!(q.answer(reply(ticket, page(0, 6, Some(0)))));
    assert!(!q.busy());
    assert!(q.play(2).is_some());
}
