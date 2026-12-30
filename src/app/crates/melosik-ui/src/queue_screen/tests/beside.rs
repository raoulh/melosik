//! The queue beside Now playing on a strip: read, followed and played as on the Queue page.

use std::time::Duration;

use super::*;
use crate::ScreenInfo;
use crate::render::{advance_clock, render_after};
use crate::tests::delete::finger;

const STRIP: (u32, u32) = (1280, 400);
const UNIT: f32 = 400.0 / 594.0;
/// On the rows, away from both edges of the pane.
const FINGER: f32 = 1500.0;
/// Long enough for a list to stop, and for a hand to be forgotten.
const REST: Duration = Duration::from_secs(2);
const FRAME: Duration = Duration::from_millis(16);

fn info((width_px, height_px): (u32, u32)) -> ScreenInfo {
    ScreenInfo {
        width_px,
        height_px,
        diagonal_mm: None,
    }
}

fn turn(rig: &Rig, (w, h): (u32, u32)) {
    render_capture(&rig.ui, w, h).unwrap();
    advance_clock(Duration::ZERO);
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

/// The next track, with what the list then reads.
fn plays(rig: &Rig, current: u32, stamp: f64) {
    rig.player(playing(current, 80, stamp));
    for _ in 0..3 {
        turn(rig, STRIP);
        rig.settle(80, Some(current));
    }
}

/// Drawn at once: a capture is one of the last window made.
fn picture(rig: &Rig) -> impl PartialEq + use<> {
    render_capture(&rig.ui, STRIP.0, STRIP.1).unwrap().pixels
}

/// A capture waits for the window to be at rest; this one only for the next frame.
fn frame(rig: &Rig) -> impl PartialEq + use<> {
    let pixels = render_after(&rig.ui, STRIP.0, STRIP.1, FRAME)
        .unwrap()
        .pixels;
    advance_clock(Duration::ZERO);
    pixels
}

fn first_seen(rig: &Rig) -> u32 {
    rig.screen.borrow().visible.0
}

/// At rest before the finger lifts: the list does not glide on.
fn scroll(rig: &Rig, from: f32, to: f32) {
    let [from, to] = [from, to].map(|y| (FINGER * UNIT, y * UNIT));
    finger(&rig.ui, 30, &[from, to, to]);
    advance_clock(REST);
    turn(rig, STRIP);
    rig.settle(80, rig.marked().first().map(|i| u32::try_from(*i).unwrap()));
}

fn pointer(rig: &Rig, y: f32, event: fn(slint::LogicalPosition) -> WindowEvent) {
    let position = slint::LogicalPosition::new(FINGER * UNIT, y * UNIT);
    rig.ui.window().dispatch_event(event(position));
    turn(rig, STRIP);
}

fn pressed(position: slint::LogicalPosition) -> WindowEvent {
    let button = PointerEventButton::Left;
    WindowEvent::PointerPressed { position, button }
}

fn moved(position: slint::LogicalPosition) -> WindowEvent {
    WindowEvent::PointerMoved { position }
}

fn lifted(position: slint::LogicalPosition) -> WindowEvent {
    let button = PointerEventButton::Left;
    WindowEvent::PointerReleased { position, button }
}

fn gone(_: slint::LogicalPosition) -> WindowEvent {
    WindowEvent::PointerExited
}

#[test]
fn a_track_out_of_view_comes_first_when_the_one_before_it_was_in_view() {
    for (opened, last_seen) in [(0, 4), (71, 75)] {
        let expected = picture(&beside(last_seen + 1, 80));
        let rig = beside(opened, 80);
        let seen = first_seen(&rig);
        for current in opened + 1..=last_seen {
            plays(&rig, current, 1.0);
            assert_eq!(rig.marked(), [i32::try_from(current).unwrap()]);
            assert_eq!(first_seen(&rig), seen, "{current} is in view");
        }
        plays(&rig, last_seen + 1, 1.0);
        assert!(picture(&rig) == expected, "after {last_seen}");
    }
}

#[test]
fn each_track_before_the_first_row_comes_first_in_turn() {
    let tracks = [9, 8, 7];
    let expected = tracks.map(|current| picture(&beside(current, 80)));
    let rig = beside(10, 80);
    for (current, expected) in tracks.into_iter().zip(expected) {
        plays(&rig, current, 1.0);
        assert!(picture(&rig) == expected, "{current}");
    }
}

#[test]
fn a_list_taken_away_from_the_track_stays_where_the_finger_left_it() {
    let rig = beside(0, 80);
    for _ in 0..2 {
        scroll(&rig, 560.0, 160.0);
    }
    assert!(first_seen(&rig) >= 6, "{}", first_seen(&rig));
    let left = picture(&rig);
    for current in [1, 2, 40] {
        plays(&rig, current, 1.0);
        assert!(picture(&rig) == left, "{current}");
    }
}

#[test]
fn a_tap_on_a_row_in_view_moves_nothing() {
    let rig = beside(20, 80);
    let seen = first_seen(&rig);
    for row in [3.0, 4.0, 1.0] {
        let y = 88.0 + 101.0 * row + 50.0;
        rig.fresh();
        finger(&rig.ui, 60, &[(FINGER * UNIT, y * UNIT); 2]);
        let current = 20 + row as u32;
        let asked: Vec<_> = rig.fresh().into_iter().map(|(_, action)| action).collect();
        assert_eq!(asked, [LmsAction::QueuePlay(current)], "{row}");
        plays(&rig, current, 1.0);
        assert_eq!(first_seen(&rig), seen, "{row}");
    }
}

#[test]
fn a_row_under_a_banner_is_out_of_view() {
    let banners: [fn(&AppWindow); 2] = [
        |ui| {
            let mut battery = ui.get_battery_banner();
            battery.open = true;
            ui.set_battery_banner(battery);
        },
        |ui| {
            let mut now = ui.get_now();
            now.error_shown = true;
            ui.set_now(now);
        },
    ];
    for (which, banner) in banners.into_iter().enumerate() {
        let opened = |current| {
            let rig = beside(current, 80);
            banner(&rig.ui);
            turn(&rig, STRIP);
            turn(&rig, STRIP);
            rig
        };
        let expected = picture(&opened(4));
        let rig = opened(0);
        plays(&rig, 3, 1.0);
        assert_eq!(first_seen(&rig), 0, "{which}");
        plays(&rig, 4, 1.0);
        assert!(picture(&rig) == expected, "{which}");
    }
}

#[test]
fn a_list_under_the_finger_stays_and_the_next_track_is_followed() {
    for drags in [false, true] {
        let expected = picture(&beside(7, 80));
        let rig = beside(0, 80);
        plays(&rig, 4, 1.0);
        pointer(&rig, 400.0, pressed);
        if drags {
            for y in [390.0, 380.0, 370.0, 360.0, 350.0] {
                advance_clock(Duration::from_millis(60));
                pointer(&rig, y, moved);
            }
        }
        advance_clock(REST);
        // Two rows down: out of view, even with the list dragged by half a row.
        rig.player(playing(6, 80, 1.0));
        turn(&rig, STRIP);
        advance_clock(REST);
        assert_eq!(first_seen(&rig), 0, "{drags}");
        assert_eq!(rig.marked(), [6]);
        pointer(&rig, 350.0, lifted);
        pointer(&rig, 350.0, gone);
        advance_clock(REST);
        assert_eq!(first_seen(&rig), 0, "{drags}: at the next change only");
        plays(&rig, 7, 1.0);
        assert!(picture(&rig) == expected, "{drags}");
    }
}

#[test]
fn an_alarm_that_rings_takes_the_list_from_the_finger() {
    let expected = picture(&beside(7, 80));
    let rig = beside(0, 80);
    plays(&rig, 4, 1.0);
    pointer(&rig, 400.0, pressed);
    for y in [390.0, 380.0, 370.0] {
        advance_clock(Duration::from_millis(60));
        pointer(&rig, y, moved);
    }
    rig.ui.set_ringing(true);
    turn(&rig, STRIP);
    pointer(&rig, 370.0, lifted);
    pointer(&rig, 370.0, gone);
    rig.ui.set_ringing(false);
    advance_clock(REST);
    turn(&rig, STRIP);
    plays(&rig, 7, 1.0);
    assert!(picture(&rig) == expected);
}

#[test]
fn a_gliding_list_is_left_to_its_glide() {
    let rig = beside(10, 80);
    let flick = [400.0, 340.0].map(|y| (FINGER * UNIT, y * UNIT));
    finger(&rig.ui, 30, &flick);
    // The row of the track is still partly in view, the one before it is not.
    assert_eq!(first_seen(&rig), 10);
    rig.player(playing(9, 80, 1.0));
    let mut seen = frame(&rig);
    for _ in 0..3 {
        let next = frame(&rig);
        assert!(next != seen, "it glides");
        seen = next;
    }
    advance_clock(REST);
    turn(&rig, STRIP);
    assert_eq!(first_seen(&rig), 10);
    assert_eq!(rig.marked(), [9]);
}

#[test]
fn tracks_skipped_one_after_the_other_are_all_followed() {
    let expected = picture(&beside(7, 80));
    let rig = beside(10, 80);
    for current in [9, 8, 7] {
        rig.player(playing(current, 80, 1.0));
        frame(&rig);
        frame(&rig);
    }
    rig.settle(80, Some(7));
    assert!(picture(&rig) == expected);
}

#[test]
fn a_mouse_at_rest_over_the_list_does_not_hold_it() {
    let rig = beside(0, 80);
    pointer(&rig, 300.0, moved);
    plays(&rig, 4, 1.0);
    advance_clock(REST);
    plays(&rig, 5, 1.0);
    assert!(first_seen(&rig) > 0);
}

#[test]
fn another_playlist_is_followed_like_another_track() {
    let expected = picture(&beside(60, 80));
    let rig = beside(0, 80);
    plays(&rig, 60, 2.0);
    assert!(picture(&rig) == expected);
}

/// What the player says, with every page then read, `total` tracks long.
fn says(rig: &Rig, np: NowPlaying) {
    let (current, total) = (np.index, np.tracks);
    rig.player(np);
    for _ in 0..3 {
        turn(rig, STRIP);
        rig.settle(total, current);
    }
}

#[test]
fn another_server_shows_its_track_beside_it() {
    let mut wrong = Vec::new();
    for (opened, current, total) in [(40, 60, 80), (40, 40, 80), (40, 3, 12), (0, 50, 80)] {
        let expected = picture(&beside(current, total));
        let rig = beside(opened, 80);
        rig.update(UiUpdate::ServerChanged);
        turn(&rig, STRIP);
        says(&rig, NowPlaying::default());
        says(&rig, playing(current, total, 2.0));
        let at = format!("{opened} then {current} of {total}");
        if picture(&rig) != expected {
            wrong.push((at, first_seen(&rig), rig.marked()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_queue_emptied_then_filled_again_shows_its_track() {
    let mut wrong = Vec::new();
    for (opened, current, total) in [(40, 60, 80), (40, 40, 80), (40, 3, 12), (0, 50, 80)] {
        let expected = picture(&beside(current, total));
        let rig = beside(opened, 80);
        says(&rig, NowPlaying::default());
        assert_eq!(rig.data().total, 0);
        says(&rig, playing(current, total, 2.0));
        let at = format!("{opened} then {current} of {total}");
        if picture(&rig) != expected {
            wrong.push((at, first_seen(&rig), rig.marked()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_shorter_queue_shows_its_track() {
    let mut wrong = Vec::new();
    for current in [0, 3, 11] {
        let expected = picture(&beside(current, 12));
        for opened in [40, 71] {
            let rig = beside(opened, 80);
            says(&rig, playing(current, 12, 2.0));
            let at = format!("{opened} of 80 then {current} of 12");
            if picture(&rig) != expected {
                wrong.push((at, first_seen(&rig), rig.marked()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_shorter_queue_that_loses_the_track_in_view_shows_the_new_one() {
    let expected = picture(&beside(3, 12));
    let rig = beside(10, 80);
    plays(&rig, 14, 1.0);
    assert_eq!(first_seen(&rig), 10);
    says(&rig, playing(3, 12, 2.0));
    assert!(picture(&rig) == expected);
}

#[test]
fn a_shorter_queue_leaves_a_list_taken_away_where_it_can() {
    let rig = beside(10, 80);
    for _ in 0..5 {
        scroll(&rig, 160.0, 560.0);
    }
    assert_eq!(first_seen(&rig), 0);
    plays(&rig, 40, 1.0);
    says(&rig, playing(9, 12, 2.0));
    assert_eq!(first_seen(&rig), 0);
    assert_eq!(rig.marked(), [9]);
}

/// A server that does not answer takes the whole page: the list goes, then comes back.
#[test]
fn a_list_back_before_its_first_page_shows_its_track() {
    let answers = |rig: &Rig, state| {
        let mut now = rig.ui.get_now();
        now.state = state;
        rig.ui.set_now(now);
        turn(rig, STRIP);
    };
    let mut wrong = Vec::new();
    for changed in [false, true] {
        for current in [40, 60] {
            let expected = picture(&beside(current, 80));
            let rig = beside(40, 80);
            let state = rig.ui.get_now().state;
            answers(&rig, crate::NowState::Unreachable);
            if changed {
                rig.update(UiUpdate::ServerChanged);
            } else {
                rig.player(NowPlaying::default());
            }
            answers(&rig, state);
            says(&rig, playing(current, 80, 2.0));
            if picture(&rig) != expected {
                wrong.push((current, changed, first_seen(&rig), rig.marked()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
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
