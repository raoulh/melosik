//! The queue beside Now playing on a strip: read, followed and played as on the Queue page.

use super::*;
use crate::ScreenInfo;

const STRIP: (u32, u32) = (1280, 400);

fn info((width_px, height_px): (u32, u32)) -> ScreenInfo {
    ScreenInfo {
        width_px,
        height_px,
        diagonal_mm: None,
    }
}

fn turn(rig: &Rig, (w, h): (u32, u32)) {
    render_capture(&rig.ui, w, h).unwrap();
    crate::render::advance_clock(std::time::Duration::ZERO);
}

fn beside(current: u32, total: u32) -> Rig {
    let rig = Rig::new();
    assert!(crate::set_strip(&rig.ui, info(STRIP)));
    rig.player(playing(current, total, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.settle(total, Some(current));
    turn(&rig, STRIP);
    rig.settle(total, Some(current));
    rig
}

#[test]
fn the_queue_beside_the_track_opens_on_it_and_reads_what_is_in_view() {
    let rig = beside(50, 80);
    assert_eq!(rig.data().state, QueueState::Ready);
    assert_eq!(rig.data().start, 50);
    assert_eq!(rig.marked(), [50]);
    assert_eq!(rig.row(50).title, "Track 50");
    let asked = rig.thumbs.asked.borrow().last().unwrap().0.clone();
    assert!(
        asked.contains(&CoverRef::Artwork("c51".into())),
        "{asked:?}"
    );
    rig.ui.invoke_queue_scrolled(0, 6);
    rig.settle(80, Some(50));
    assert_eq!(rig.row(3).title, "Track 3");
}

#[test]
fn the_mark_beside_the_track_follows_it_and_the_list_stays() {
    let rig = beside(2, 80);
    let jump = rig.data().jump;
    rig.player(playing(3, 80, 1.0));
    assert_eq!(rig.marked(), [3]);
    assert_eq!(rig.data().jump, jump);
    assert_eq!(rig.data().start, 3, "where the Queue page opens");
}

#[test]
fn a_row_beside_the_track_plays_and_a_refusal_is_told_there() {
    let rig = beside(2, 6);
    rig.fresh();
    rig.ui.invoke_queue_play(4);
    let fresh = rig.fresh();
    let [(ticket, LmsAction::QueuePlay(4))] = fresh[..] else {
        panic!("{fresh:?}");
    };
    rig.reply(ticket, Err(LmsFailure::Failed("Bad index".into())));
    assert!(rig.data().banner);
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert_eq!(rig.marked(), [2]);
    // Another page and back: it is no longer told.
    rig.ui.invoke_choose(Page::Clock);
    rig.ui.invoke_end_slide();
    turn(&rig, STRIP);
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    turn(&rig, STRIP);
    assert!(!rig.data().banner);
}

#[test]
fn a_change_of_shape_gives_the_open_page_its_queue_and_takes_it_back() {
    const SQUARE: (u32, u32) = (720, 720);
    let rig = over_now_playing(50, 80);
    turn(&rig, SQUARE);
    assert!(!rig.screen.borrow().queue.shown());
    assert!(crate::set_strip(&rig.ui, info(STRIP)));
    turn(&rig, STRIP);
    turn(&rig, STRIP);
    rig.settle(80, Some(50));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert!(rig.screen.borrow().queue.shown());
    assert_eq!(rig.data().state, QueueState::Ready);
    assert_eq!((rig.data().start, rig.marked()), (50, vec![50]));
    crate::set_screen(&rig.ui, info(SQUARE), None);
    turn(&rig, SQUARE);
    turn(&rig, SQUARE);
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert!(!rig.screen.borrow().queue.shown());
}

#[test]
fn a_refusal_told_as_the_page_arrives_stays() {
    let rig = Rig::new();
    assert!(crate::set_strip(&rig.ui, info(STRIP)));
    rig.player(playing(2, 6, 1.0));
    rig.ui.invoke_choose(Page::NowPlaying);
    rig.ui.invoke_end_slide();
    rig.settle(6, Some(2));
    rig.fresh();
    rig.ui.invoke_queue_play(4);
    let (ticket, _) = rig.fresh()[0].clone();
    rig.reply(ticket, Err(LmsFailure::Failed("Bad index".into())));
    // The window tells of the queue beside the page only once it turns.
    turn(&rig, STRIP);
    turn(&rig, STRIP);
    assert!(rig.data().banner);
}
