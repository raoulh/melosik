//! A page that comes from another playlist than the one known.

use super::edits::{done, run};
use super::*;

fn stamped(page: QueuePage, stamp: f64) -> QueuePage {
    QueuePage {
        timestamp: Some(stamp),
        ..page
    }
}

/// The pages the queue asks for, each answered from the playlist as LMS has it now.
fn read_all(q: &mut Queue, total: u32, stamp: f64) -> Vec<u32> {
    let mut pages = Vec::new();
    while let Some(cmd) = q.next_command() {
        let (ticket, action) = sent(Some(cmd));
        let LmsAction::QueuePage { start, .. } = action else {
            panic!("expected a page, got {action:?}");
        };
        pages.push(start / MENU_PAGE);
        assert!(pages.len() < 10, "the pages are read again and again");
        q.answer(reply(ticket, stamped(page(start, total, Some(0)), stamp)));
    }
    pages
}

#[test]
fn a_page_before_the_first_player_state_is_no_change() {
    let mut q = Queue::new();
    q.enter();
    assert_eq!(read_all(&mut q, 5, 1.0), [0]);
    assert!(q.hold(3));
    assert_eq!(q.now_playing(&playing(0, 5, 1.0)), Change::None);
    assert_eq!(q.held(), Some(3));
    assert!(q.next_command().is_none());
}

#[test]
fn a_page_of_another_playlist_drops_the_ones_read_before() {
    // Another controller moved a track: only the stamp tells.
    let mut q = opened(0, 500);
    assert!(q.hold(3));
    q.set_window(350, 8);
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(300));
    q.answer(reply(ticket, stamped(page(300, 500, Some(0)), 2.0)));
    assert!(q.track(3).is_none(), "a row of the old playlist");
    assert!(q.held().is_none(), "its index is not known any more");
    assert_eq!(q.track(300).unwrap().id, Some(300));
    let pages = read_all(&mut q, 500, 2.0);
    assert!(!pages.contains(&3), "read twice: {pages:?}");
    assert_eq!(q.held(), Some(3));
    // The push of the same change.
    assert_eq!(q.now_playing(&playing(0, 500, 2.0)), Change::None);
    assert!(q.next_command().is_none());
}

#[test]
fn a_page_of_another_length_is_another_playlist() {
    let mut q = opened(0, 500);
    q.set_window(250, 8);
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(200));
    q.answer(reply(ticket, page(200, 500, Some(0))));
    q.set_window(350, 8);
    assert_eq!(q.track(200).unwrap().id, Some(200));
    let known = q.generation();
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(300));
    q.answer(reply(ticket, page(300, 499, Some(0))));
    assert_eq!(q.total(), 499);
    assert!(q.generation() != known);
    assert!(q.track(200).is_none(), "next to the window, yet dropped");
    assert_eq!(q.track(300).unwrap().id, Some(300));
}

/// A queue of 300 tracks whose page 1 is asked, then changed by a command of a menu.
fn page_out_then_a_command() -> (Queue, Ticket) {
    let mut q = opened(0, 300);
    q.set_window(120, 8);
    let (ticket, action) = sent(q.next_command());
    assert_eq!(action, asked(100));
    q.changed_elsewhere(run(1));
    (q, ticket)
}

#[test]
fn a_page_with_the_effect_of_a_command_not_answered_yet_ends_its_wait() {
    // LMS tells the change before or after its answer to the command.
    for told_first in [true, false] {
        let (mut q, ticket) = page_out_then_a_command();
        assert!(q.answer(reply(ticket, stamped(page(100, 299, None), 2.0))));
        assert!(q.busy(), "not answered yet");
        if told_first {
            assert_eq!(q.now_playing(&playing(0, 299, 2.0)), Change::None);
        }
        assert!(q.answered_elsewhere(&done(run(1))));
        if !told_first {
            assert_eq!(q.now_playing(&playing(0, 299, 2.0)), Change::None);
        }
        assert!(!q.busy(), "{told_first}: nothing more will come");
        assert_eq!(q.wait(), None, "{told_first}");
        assert_eq!(q.track(100).unwrap().id, Some(100), "the page is kept");
    }
}

#[test]
fn a_page_ends_the_wait_of_one_command_only() {
    let (mut q, ticket) = page_out_then_a_command();
    q.changed_elsewhere(run(2));
    q.answer(reply(ticket, stamped(page(100, 299, None), 2.0)));
    q.now_playing(&playing(0, 299, 2.0));
    q.answered_elsewhere(&done(run(1)));
    q.answered_elsewhere(&done(run(2)));
    assert!(q.busy(), "the second is not in the rows");
    assert_eq!(q.now_playing(&playing(0, 298, 3.0)), Change::Reload);
    assert!(!q.busy());
}

#[test]
fn a_page_changed_by_another_controller_is_read_again_after_the_command() {
    // The player state of the first change may be skipped for the one of the second.
    for told in [true, false] {
        let (mut q, ticket) = page_out_then_a_command();
        // Another controller added a track: the command is not in this page.
        q.answer(reply(ticket, stamped(page(100, 301, None), 2.0)));
        if told {
            assert_eq!(q.now_playing(&playing(0, 301, 2.0)), Change::None);
        }
        assert!(q.answered_elsewhere(&done(run(1))));
        // The command removed the second track.
        assert_eq!(q.now_playing(&playing(0, 300, 3.0)), Change::Reload);
        assert!(q.track(100).is_none(), "{told}: a row of the old playlist");
        while let Some(cmd) = q.next_command() {
            let (ticket, action) = sent(Some(cmd));
            let LmsAction::QueuePage { start, .. } = action else {
                panic!("expected a page, got {action:?}");
            };
            let mut read = stamped(page(start, 300, None), 3.0);
            for item in read.items.iter_mut().filter(|item| item.id != Some(0)) {
                item.id = item.id.map(|id| id + 1);
            }
            q.answer(reply(ticket, read));
        }
        assert_eq!(q.track(100).unwrap().id, Some(101), "{told}");
        assert_eq!(q.total(), 300);
        assert_eq!(q.wait(), None, "{told}");
        assert!(!q.busy());
    }
}

#[test]
fn an_older_push_after_a_page_changes_nothing() {
    let mut q = opened(0, 500);
    q.set_window(350, 8);
    let (ticket, _) = sent(q.next_command());
    q.answer(reply(ticket, stamped(page(300, 500, Some(0)), 3.0)));
    assert_eq!(
        read_all(&mut q, 500, 3.0),
        [4],
        "the page just read is kept"
    );
    // It left before the page was read: its place is one of the old playlist.
    assert_eq!(q.now_playing(&playing(7, 500, 2.0)), Change::None);
    assert_eq!(q.current(), Some(0));
    assert_eq!(q.now_playing(&playing(0, 500, 3.0)), Change::None);
    assert!(q.next_command().is_none());
}

#[test]
fn an_emptied_queue_has_no_stamp() {
    let mut q = opened(0, 500);
    assert!(q.hold(3));
    q.set_window(300, 8);
    let (ticket, _) = sent(q.next_command());
    q.answer(reply(ticket, page(0, 0, None)));
    assert_eq!(q.status(), Status::Empty);
    assert_eq!(q.take_held_change(), Some(HeldChange::Lost));
    let empty = NowPlaying::default();
    assert_eq!(q.now_playing(&empty), Change::None);
    assert!(q.next_command().is_none());
}

#[test]
fn a_page_with_the_new_stamp_ends_the_wait_of_an_edit() {
    for (total, stamp, busy) in [(5, 1.0, true), (4, 2.0, false)] {
        let mut q = opened(0, 5);
        assert!(q.hold(3));
        let (edit, _) = sent(q.remove_held());
        q.answer(LmsAnswer {
            ticket: edit,
            result: Ok(LmsReply::Done),
        });
        // The page is left and opened again before the player state says anything.
        q.leave();
        q.enter();
        let (ticket, _) = sent(q.next_command());
        assert!(q.busy());
        q.answer(reply(ticket, stamped(page(0, total, Some(0)), stamp)));
        assert_eq!(q.busy(), busy, "{stamp}");
        assert_eq!(q.total(), total);
    }
}
