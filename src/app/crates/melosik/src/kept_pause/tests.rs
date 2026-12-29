use futures_util::FutureExt;
use melosik_core::{Lane, Track};

use super::*;

fn ticket(seq: u64) -> Ticket {
    let lane = Lane::Transport;
    Ticket { lane, seq }
}

fn status(mode: PlayMode, waiting: bool) -> NowPlaying {
    NowPlaying {
        mode,
        waiting,
        index: Some(2),
        ..NowPlaying::default()
    }
}

fn at(timestamp: f64, index: u32, url: Option<&str>) -> NowPlaying {
    let track = url.map(|url| Track {
        url: Some(url.to_owned()),
        ..Track::default()
    });
    NowPlaying {
        playlist_timestamp: Some(timestamp),
        index: Some(index),
        track,
        ..status(PlayMode::Play, true)
    }
}

fn sent() -> KeptPause {
    let mut kept = KeptPause::default();
    kept.asked(ticket(1), Instant::now());
    assert_eq!(kept.to_send(Instant::now()), Some(ticket(1)));
    assert_eq!(kept.to_send(Instant::now()), None, "once");
    kept
}

fn doubted() -> KeptPause {
    let mut kept = sent();
    kept.answered(true);
    assert!(kept.is_doubted());
    kept
}

fn waiting(np: &NowPlaying) -> KeptPause {
    let mut kept = doubted();
    kept.heard(np, Heard::Read);
    assert!(kept.is_kept() && !kept.is_doubted());
    kept
}

#[tokio::test(start_paused = true)]
async fn only_a_reading_newer_than_the_order_tells_whether_lms_took_it() {
    let plays = status(PlayMode::Play, false);
    let mut kept = sent();
    for from in [Heard::Event, Heard::Read, Heard::Overtaken] {
        kept.heard(&plays, from);
        assert_eq!(
            kept.to_send(Instant::now()),
            None,
            "the order is on its way"
        );
    }
    kept.answered(true);
    for from in [Heard::Event, Heard::Overtaken] {
        kept.heard(&plays, from);
        assert!(kept.is_doubted());
    }
    kept.heard(&plays, Heard::Read);
    assert_eq!(kept.to_send(Instant::now()), Some(ticket(1)));
}

#[tokio::test(start_paused = true)]
async fn a_track_that_loads_gets_no_order_until_a_status_says_it_plays() {
    let loads = status(PlayMode::Play, true);
    let mut kept = waiting(&loads);
    kept.heard(&loads, Heard::Event);
    kept.heard(&status(PlayMode::Play, false), Heard::Overtaken);
    assert_eq!(kept.to_send(Instant::now()), None);
    kept.heard(&status(PlayMode::Play, false), Heard::Event);
    assert_eq!(kept.to_send(Instant::now()), Some(ticket(1)));
}

#[tokio::test(start_paused = true)]
async fn whatever_says_paused_or_stopped_ends_it() {
    for mode in [PlayMode::Pause, PlayMode::Stop] {
        for from in [Heard::Event, Heard::Read, Heard::Overtaken] {
            for mut kept in [sent(), doubted(), waiting(&status(PlayMode::Play, true))] {
                kept.heard(&status(mode, false), from);
                assert!(!kept.is_kept(), "{mode:?} {from:?}");
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn another_track_ends_it_and_the_same_one_elsewhere_in_the_queue_does_not() {
    let (one, two) = (Some("file:///1"), Some("file:///2"));
    for (then, stays) in [
        (at(1.0, 2, one), true),
        (at(1.0, 2, two), true),
        (at(1.0, 3, two), false),
        (at(2.0, 3, one), true),
        (at(2.0, 2, two), false),
        (at(2.0, 2, None), false),
    ] {
        let mut kept = waiting(&at(1.0, 2, one));
        kept.heard(&then, Heard::Event);
        assert_eq!(kept.is_kept(), stays, "{then:?}");
    }
    let mut kept = waiting(&at(1.0, 2, None));
    kept.heard(&at(2.0, 2, one), Heard::Event);
    assert!(kept.is_kept(), "an address told late");
    kept.heard(&at(2.0, 3, one), Heard::Event);
    assert!(!kept.is_kept());
}

#[tokio::test(start_paused = true)]
async fn play_has_nothing_to_send_only_when_the_pause_was_not_taken() {
    assert!(!KeptPause::default().undone());
    for (mut kept, undone) in [
        (sent(), false),
        (doubted(), false),
        (waiting(&status(PlayMode::Play, true)), true),
    ] {
        assert_eq!(kept.undone(), undone);
        assert!(!kept.is_kept());
    }
    let mut kept = waiting(&status(PlayMode::Play, true));
    kept.heard(&status(PlayMode::Play, false), Heard::Event);
    assert!(kept.undone(), "about to be sent");
}

#[tokio::test(start_paused = true)]
async fn a_ring_here_ends_it_and_gives_back_the_order_never_sent() {
    let mut kept = KeptPause::default();
    assert_eq!(kept.rings(), None);
    kept.asked(ticket(1), Instant::now());
    assert_eq!(kept.rings(), Some(ticket(1)));
    assert!(!kept.is_kept());
    for mut kept in [sent(), doubted(), waiting(&status(PlayMode::Play, true))] {
        assert_eq!(kept.rings(), None, "answered as sent");
        assert!(!kept.is_kept());
    }
}

#[tokio::test(start_paused = true)]
async fn an_alarm_of_lms_ends_it_unless_it_was_not_sent_yet() {
    let rings = NowPlaying {
        rings: true,
        ..status(PlayMode::Play, true)
    };
    let mut kept = sent();
    kept.heard(&rings, Heard::Overtaken);
    assert!(!kept.is_kept());
    kept.asked(ticket(1), Instant::now());
    kept.heard(&rings, Heard::Overtaken);
    assert_eq!(kept.to_send(Instant::now()), Some(ticket(1)));
}

#[tokio::test(start_paused = true)]
async fn a_failed_order_and_a_session_that_ends_during_it_end_it() {
    let mut kept = sent();
    kept.answered(false);
    assert!(!kept.is_kept());
    kept.answered(true);
    assert!(!kept.is_kept());
    let mut kept = sent();
    kept.left();
    assert!(!kept.is_kept());
    let mut kept = doubted();
    kept.left();
    assert!(kept.is_doubted());
    kept.answered(false);
    assert!(kept.is_doubted(), "the answer to another order");
    kept.forget();
    assert!(!kept.is_kept());
}

#[tokio::test(start_paused = true)]
async fn the_orders_are_counted_from_the_last_time_the_track_loaded() {
    let (plays, loads) = (status(PlayMode::Play, false), status(PlayMode::Play, true));
    let mut kept = doubted();
    for np in [&plays, &loads, &plays, &plays, &plays] {
        assert!(kept.is_kept());
        kept.heard(np, Heard::Read);
        if kept.to_send(Instant::now()).is_some() {
            kept.answered(true);
        }
    }
    kept.heard(&plays, Heard::Read);
    assert!(!kept.is_kept());
}

#[tokio::test(start_paused = true)]
async fn it_ends_after_its_time() {
    let start = Instant::now();
    let mut kept = KeptPause::default();
    assert!(kept.expired().now_or_never().is_none());
    kept.asked(ticket(0), start);
    kept.expired().await;
    assert_eq!(start.elapsed(), KEPT);
    assert!(!kept.is_kept());
}

#[tokio::test(start_paused = true)]
async fn a_track_that_starts_as_the_time_ends_is_not_paused() {
    let mut kept = waiting(&status(PlayMode::Play, true));
    tokio::time::advance(KEPT).await;
    kept.heard(&status(PlayMode::Play, false), Heard::Event);
    assert_eq!(kept.to_send(Instant::now()), None);
    assert!(!kept.is_kept());
}
