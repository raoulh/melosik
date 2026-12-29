//! A pause asked while the track loads, on a server that takes none until the sound starts.

use melosik_lms::now_playing_from_status;

use super::standby::{Bed, joined};
use super::*;
use crate::kept_pause::KEPT;
use crate::power::PowerPress;

impl Bed {
    /// LMS changes, and pushes its status.
    async fn says(&self, fields: Value) {
        self.is_at(fields);
        self.pushes().await;
    }

    /// LMS changes: only the next reading tells.
    fn is_at(&self, fields: Value) {
        let mut status = self.lms.status.borrow_mut();
        for (key, value) in fields.as_object().unwrap() {
            status[key] = value.clone();
        }
    }

    async fn pushes(&self) {
        let np = now_playing_from_status(&self.lms.status.borrow()).unwrap();
        self.state.send_replace(connected(Some(np)));
        settle().await;
    }

    async fn loads(&self) {
        self.says(json!({"waitingToPlay": 1, "time": 0})).await;
    }

    async fn starts(&self) {
        self.says(json!({"waitingToPlay": 0, "time": 1})).await;
    }

    fn pauses(&self) -> usize {
        self.lms.commands("pause").len()
    }

    fn mode(&self) -> PlayMode {
        self.shown().mode
    }

    fn shown(&self) -> NowPlaying {
        let posted = self.posted.borrow();
        let last = posted.iter().rev().find_map(|u| match u {
            UiUpdate::NowPlaying(np) => Some(np.clone()),
            _ => None,
        });
        last.unwrap()
    }
}

async fn wait(secs: u64) {
    tokio::time::sleep(Duration::from_secs(secs)).await;
}

/// The pause is asked and not taken yet.
async fn kept(then: impl AsyncFnOnce(&Bed)) {
    joined(true, async |b| {
        b.is_at(json!({"playlist_timestamp": 1.5, "playlist_loop": [
            {"playlist index": 0, "title": "Slow", "url": "file:///slow.flac"}]}));
        b.loads().await;
        b.ask(LmsAction::Pause).await;
        assert_eq!((b.pauses(), b.mode()), (1, PlayMode::Pause));
        then(b).await;
    })
    .await;
}

/// The track starts, and nothing pauses it.
async fn plays_on(b: &Bed) {
    let before = b.pauses();
    b.starts().await;
    assert_eq!((b.pauses(), b.mode()), (before, PlayMode::Play));
}

#[tokio::test(start_paused = true)]
async fn a_pause_asked_while_the_track_loads_is_sent_again_when_it_starts() {
    kept(async |b| {
        for _ in 0..3 {
            wait(5).await;
            b.loads().await;
            assert_eq!((b.pauses(), b.mode()), (1, PlayMode::Pause));
        }
        b.starts().await;
        assert_eq!((b.pauses(), b.mode()), (2, PlayMode::Pause));
        assert_eq!(b.lms.status.borrow()["mode"], "pause", "LMS took it");
        b.pushes().await;
        tokio::time::sleep(KEPT).await;
        assert_eq!((b.pauses(), b.mode()), (2, PlayMode::Pause));
        assert!(
            answers(&b.posted)
                .iter()
                .all(|a| *a == (1, Ok(LmsReply::Done)))
        );
        b.says(json!({"mode": "play"})).await;
        assert_eq!((b.pauses(), b.mode()), (2, PlayMode::Play));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_pause_of_what_plays_is_one_order_even_when_an_older_status_follows_it() {
    joined(true, async |b| {
        b.starts().await;
        b.lms.hold("pause");
        b.ask(LmsAction::Pause).await;
        assert_eq!(b.mode(), PlayMode::Pause, "shown at once");
        b.says(json!({"time": 2})).await;
        b.lms.release();
        settle().await;
        assert_eq!((b.pauses(), b.mode()), (1, PlayMode::Pause));
        tokio::time::sleep(KEPT * 2).await;
        b.pushes().await;
        assert_eq!((b.pauses(), b.mode()), (1, PlayMode::Pause));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn play_only_forgets_a_kept_pause() {
    kept(async |b| {
        b.ask(LmsAction::Play).await;
        assert_eq!(b.sent(), ["pause 1"], "it plays already");
        assert_eq!(b.mode(), PlayMode::Play, "without waiting for LMS");
        assert_eq!(answers(&b.posted).last(), Some(&(1, Ok(LmsReply::Done))));
        plays_on(b).await;
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn play_after_a_pause_lms_took_is_sent() {
    joined(true, async |b| {
        b.starts().await;
        b.ask(LmsAction::Pause).await;
        b.ask(LmsAction::Play).await;
        assert_eq!(b.sent(), ["pause 1", "play"]);
        // Pressed before LMS answered the pause.
        b.says(json!({"mode": "play"})).await;
        b.lms.hold("pause");
        b.ask(LmsAction::Pause).await;
        b.ask(LmsAction::Play).await;
        b.lms.release();
        settle().await;
        assert_eq!(b.sent()[2..], ["pause 1", "play"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn another_order_that_changes_the_music_forgets_a_kept_pause() {
    for action in [
        LmsAction::Next,
        LmsAction::Previous,
        LmsAction::QueuePlay(4),
    ] {
        kept(async |b| {
            b.ask(action).await;
            assert_eq!(b.sent().len(), 2, "sent as usual");
            plays_on(b).await;
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn an_order_that_leaves_the_music_leaves_the_kept_pause() {
    kept(async |b| {
        b.ask(LmsAction::SetRepeat(melosik_core::Repeat::All)).await;
        b.starts().await;
        assert_eq!(b.pauses(), 2);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn what_another_controller_does_forgets_a_kept_pause() {
    for change in [
        json!({"mode": "stop"}),
        json!({"mode": "pause"}),
        json!({"playlist_cur_index": "1"}),
        json!({"playlist_timestamp": 7.5, "playlist_loop": [
            {"playlist index": 0, "title": "Other", "url": "file:///other.flac"}]}),
    ] {
        kept(async |b| {
            b.says(change).await;
            b.says(json!({"mode": "play"})).await;
            plays_on(b).await;
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_queue_edited_around_the_track_keeps_the_pause() {
    joined(true, async |b| {
        let track = |index: u32| {
            json!([{"playlist index": index, "title": "Radio", "url": "http://radio/live"}])
        };
        let first = json!({"playlist_timestamp": 1.5, "playlist_loop": track(0)});
        b.says(first).await;
        b.loads().await;
        b.ask(LmsAction::Pause).await;
        let moved = json!({"playlist_timestamp": 2.5, "playlist_cur_index": "3",
            "playlist_loop": track(3)});
        b.says(moved).await;
        assert_eq!(b.mode(), PlayMode::Pause);
        b.starts().await;
        assert_eq!((b.pauses(), b.mode()), (2, PlayMode::Pause));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_ring_told_by_the_device_forgets_the_kept_pause() {
    kept(async |b| {
        b.rings(true).await;
        assert_eq!(b.mode(), PlayMode::Play);
        plays_on(b).await;
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_ring_told_by_lms_first_forgets_the_kept_pause() {
    for loads in [0, 1] {
        kept(async |b| {
            let rings = json!({"alarm_state": "active", "waitingToPlay": loads});
            b.says(rings).await;
            plays_on(b).await;
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_end_of_a_snooze_forgets_the_kept_pause() {
    joined(true, async |b| {
        b.snoozes(true).await;
        b.loads().await;
        b.ask(LmsAction::Pause).await;
        assert_eq!(b.mode(), PlayMode::Pause);
        b.snoozes(false).await;
        b.rings(true).await;
        plays_on(b).await;
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_ring_that_starts_while_the_order_is_on_its_way_forgets_the_pause() {
    joined(true, async |b| {
        b.loads().await;
        b.lms.hold("pause");
        b.ask(LmsAction::Pause).await;
        b.rings(true).await;
        b.lms.release();
        settle().await;
        plays_on(b).await;
        assert_eq!(b.pauses(), 1);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_pause_that_crosses_the_start_of_the_ring_is_never_sent() {
    joined(true, async |b| {
        b.starts().await;
        b.lms.hold("playlist");
        b.ask(LmsAction::SetRepeat(melosik_core::Repeat::All)).await;
        b.ask(LmsAction::Pause).await;
        b.rings(true).await;
        assert_eq!(answers(&b.posted), [], "the pause waits for its turn");
        b.lms.release();
        settle().await;
        plays_on(b).await;
        assert_eq!(b.pauses(), 0);
        let done = || (1, Ok(LmsReply::Done));
        assert_eq!(answers(&b.posted), [done(), done()]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_pause_asked_during_the_ring_is_dropped_and_answered() {
    joined(true, async |b| {
        b.rings(true).await;
        b.starts().await;
        b.ask(LmsAction::Pause).await;
        assert_eq!((b.pauses(), b.mode()), (0, PlayMode::Play));
        assert_eq!(answers(&b.posted), [(1, Ok(LmsReply::Done))]);
        plays_on(b).await;
    })
    .await;
}

/// It sounds elsewhere: the person may want it silent.
#[tokio::test(start_paused = true)]
async fn an_alarm_of_lms_that_does_not_ring_here_is_paused() {
    joined(true, async |b| {
        b.says(json!({"alarm_state": "active", "waitingToPlay": 0}))
            .await;
        b.ask(LmsAction::Pause).await;
        assert_eq!((b.pauses(), b.mode()), (1, PlayMode::Pause));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_track_that_does_not_start_gives_the_pause_up() {
    kept(async |b| {
        tokio::time::sleep(KEPT - Duration::from_secs(1)).await;
        assert_eq!(b.mode(), PlayMode::Pause);
        wait(1).await;
        assert_eq!(b.mode(), PlayMode::Play, "shown again without LMS");
        plays_on(b).await;
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_standby_button_forgets_a_kept_pause() {
    kept(async |b| {
        b.press(PowerPress::On(false)).await;
        assert_eq!(b.powers(), ["0"]);
        plays_on(b).await;
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_pause_lms_refuses_is_not_kept() {
    joined(true, async |b| {
        b.loads().await;
        b.lms.refuse(Some("pause"));
        b.ask(LmsAction::Pause).await;
        assert!(matches!(
            answers(&b.posted)[..],
            [(1, Err(LmsFailure::Failed(_)))]
        ));
        assert_eq!(b.mode(), PlayMode::Play);
        b.lms.refuse(None);
        plays_on(b).await;
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn whether_lms_took_the_pause_is_read_again_when_a_reading_fails() {
    joined(true, async |b| {
        b.loads().await;
        b.lms.refuse(Some("status"));
        b.ask(LmsAction::Pause).await;
        wait(3).await;
        b.lms.refuse(None);
        b.is_at(json!({"waitingToPlay": 0}));
        wait(3).await;
        assert_eq!((b.pauses(), b.mode()), (2, PlayMode::Pause));
        assert_eq!(b.lms.status.borrow()["mode"], "pause");
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_status_pushed_during_the_reading_does_not_send_the_pause_twice() {
    joined(true, async |b| {
        b.loads().await;
        b.lms.hold("status");
        b.ask(LmsAction::Pause).await;
        b.loads().await;
        b.lms.release();
        settle().await;
        assert_eq!((b.pauses(), b.mode()), (1, PlayMode::Pause));
        b.starts().await;
        assert_eq!((b.pauses(), b.mode()), (2, PlayMode::Pause));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_server_that_never_pauses_gets_three_orders_and_no_more() {
    joined(true, async |b| {
        b.starts().await;
        b.lms.deaf.set(true);
        b.ask(LmsAction::Pause).await;
        tokio::time::sleep(KEPT).await;
        assert_eq!((b.pauses(), b.mode()), (3, PlayMode::Play));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_kept_pause_outlives_a_short_cut_of_the_server() {
    kept(async |b| {
        b.gone().await;
        b.back().await;
        assert_eq!((b.pauses(), b.mode()), (1, PlayMode::Pause));
        b.starts().await;
        assert_eq!((b.pauses(), b.mode()), (2, PlayMode::Pause));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_time_shown_stops_where_the_track_was_when_the_pause_was_asked() {
    joined(true, async |b| {
        b.says(json!({"time": 40})).await;
        wait(5).await;
        b.lms.hold("pause");
        b.ask(LmsAction::Pause).await;
        assert_eq!(b.mode(), PlayMode::Pause);
        assert_eq!(b.shown().elapsed.as_secs(), 45);
    })
    .await;
    joined(true, async |b| {
        b.loads().await;
        wait(5).await;
        b.ask(LmsAction::Pause).await;
        assert_eq!(b.shown().elapsed.as_secs(), 0, "no sound yet");
    })
    .await;
}

async fn pressed(b: &Bed) {
    b.commands
        .send(ToLms::Toggle(Instant::now()))
        .await
        .unwrap();
    settle().await;
}

#[tokio::test(start_paused = true)]
async fn a_press_without_a_screen_plays_or_pauses_by_what_lms_told() {
    joined(true, async |b| {
        b.starts().await;
        pressed(b).await;
        pressed(b).await;
        assert_eq!(b.sent(), ["pause 1", "play"]);
        b.is_at(json!({"mode": "play"}));
        b.loads().await;
        pressed(b).await;
        assert_eq!((b.pauses(), b.mode()), (2, PlayMode::Pause));
        pressed(b).await;
        plays_on(b).await;
        assert_eq!(b.sent().len(), 3, "the kept pause was only forgotten");
        b.gone().await;
        pressed(b).await;
        b.back().await;
        assert_eq!(b.sent().len(), 3, "dropped without a server");
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_press_without_a_screen_in_standby_powers_on_first() {
    joined(false, async |b| {
        b.says(json!({"mode": "stop"})).await;
        pressed(b).await;
        assert_eq!(b.sent(), ["power 1 1", "play"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn another_server_forgets_the_kept_pause() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, _posted, _inputs) = commanded(dir.path(), Shown::default());
    screen.kept.asked(transport(1), Instant::now());
    screen.leave();
    assert!(!screen.kept.is_kept());
}
