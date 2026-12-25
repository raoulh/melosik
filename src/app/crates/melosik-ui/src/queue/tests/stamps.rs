//! A page that comes from another playlist than the one known.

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
