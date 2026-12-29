use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use melosik_core::{
    Clock, Gain, LocalSound, PlayerCommand, PlayerEvent, StreamFormat, StreamStart, Transition,
};
use melosik_hal::OutputFormat;
use melosik_slimproto::{ClientMessage, ServerMessage, Strm, StrmCommand};
use melosik_testkit::fake::MemoryOutput;
use melosik_testkit::{FakeClock, pcm};

use super::boundaries::pcm_at;
use super::sync::{RATE, clocked, elapsed, session_at, session_on, silence, unpause_at};
use super::{Rig, raw_le, start};
use crate::{Action, Engine, EngineConfig, EngineStatus, Session};

const MS: fn(u64) -> Duration = Duration::from_millis;

/// Stereo frames whose two samples both count up from `from`, so a dropped or repeated frame
/// shows in the output.
pub(super) fn ramp(from: i16, frames: usize) -> Vec<u8> {
    (0..frames)
        .flat_map(|i| {
            let v = from.wrapping_add(i as i16).to_le_bytes();
            [v[0], v[1], v[0], v[1]]
        })
        .collect()
}

fn strm(s: &mut Session, c: StrmCommand, value: u32) -> Vec<Action> {
    let (_, now) = session_at(0);
    s.on_server(ServerMessage::Strm(Strm::command(c, value)), now)
}

/// A paused stream of `bytes` waiting for its start, on a fake clock that never moves.
fn held(delay: u64, bytes: &[u8]) -> (Rig, Arc<FakeClock>) {
    let (mut r, clock) = clocked(delay);
    r.stream(start(raw_le(), false), bytes, false);
    r.until(&PlayerEvent::DecoderReady);
    (r, clock)
}

/// Steps until at least `frames` stereo frames reached the output.
fn until_frames(r: &mut Rig, frames: usize) {
    for _ in 0..10_000 {
        if r.out.samples().len() >= frames * 2 {
            return;
        }
        r.engine.step();
    }
    panic!("only {} samples written", r.out.samples().len());
}

// Session: the jiffies of the commands

#[test]
fn the_start_window_is_exact_at_its_bounds() {
    let (at, now) = unpause_at(1_000, 1_001);
    assert_eq!(at, Some(now + MS(1)));
    let (at, now) = unpause_at(1_000, 11_000);
    assert_eq!(
        at,
        Some(now + MS(10_000)),
        "the window includes its far end"
    );
    assert_eq!(
        unpause_at(1_000, 11_001).0,
        None,
        "one past it starts at once"
    );
    assert_eq!(unpause_at(1_000, 1_000).0, None);
    assert_eq!(unpause_at(1_000, 999).0, None);
}

#[test]
fn a_start_time_very_far_ahead_or_a_whole_wrap_behind_never_waits() {
    let now = 123_456;
    let now32 = u32::try_from(now).unwrap();
    for ahead in [
        10_001,
        60_000,
        i32::MAX as u32 - 1,
        i32::MAX as u32,
        i32::MAX as u32 + 1,
        u32::MAX / 2 + 5_000,
        u32::MAX - 10_000,
        u32::MAX,
    ] {
        let target = now32.wrapping_add(ahead);
        assert_ne!(target, 0, "{ahead}");
        assert_eq!(unpause_at(now, target).0, None, "{ahead} ms ahead");
    }
}

#[test]
fn a_zero_target_is_never_timed_even_where_the_wrap_would_make_it_near() {
    let near = u64::from(u32::MAX) - 5;
    for jiffies in [0, 1, near, u64::from(u32::MAX), u64::from(u32::MAX) + 1] {
        assert_eq!(unpause_at(jiffies, 0).0, None, "{jiffies}");
    }
    // The first jiffy after the wrap is a target like another.
    let (at, now) = unpause_at(u64::from(u32::MAX), 1);
    assert_eq!(at, Some(now + MS(2)));
    let (at, now) = unpause_at(u64::from(u32::MAX), u32::MAX);
    assert_eq!(at, None, "now is not ahead");
    let (at, now2) = unpause_at(u64::from(u32::MAX) - 1, u32::MAX);
    assert_eq!(at, Some(now2 + MS(1)), "{now:?}");
}

#[test]
fn a_timed_unpause_follows_the_signed_distance_for_any_clock() {
    // A fixed-seed generator: the same clocks every run, from the first wrap to the third.
    let mut x: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for _ in 0..2_000 {
        let now = next() % (3 * (1u64 << 32));
        let delta = i64::try_from(next() % 40_001).unwrap() - 20_000;
        let target =
            u32::try_from((i64::try_from(now).unwrap() + delta).rem_euclid(1 << 32)).unwrap();
        if target == 0 {
            continue;
        }
        let (at, base) = unpause_at(now, target);
        let want = (1..=10_000)
            .contains(&delta)
            .then(|| base + MS(delta.unsigned_abs()));
        assert_eq!(at, want, "now {now} delta {delta}");
    }
}

#[test]
fn a_pause_and_a_skip_pass_their_interval_through_unscaled() {
    let (mut s, _) = session_at(0);
    // Past ten seconds the interval is bounded.
    for (ms, want) in [
        (1, 1),
        (999, 999),
        (10_000, 10_000),
        (10_001, 10_000),
        (u32::MAX, 10_000),
    ] {
        let p = strm(&mut s, StrmCommand::Pause, ms);
        assert_eq!(
            p,
            [Action::Player(PlayerCommand::PauseFor(MS(want)))],
            "a timed pause is silence and gets no STMp"
        );
        let k = strm(&mut s, StrmCommand::Skip, ms);
        assert_eq!(k, [Action::Player(PlayerCommand::Skip(MS(want)))], "{ms}");
    }
    let k = strm(&mut s, StrmCommand::Skip, 0);
    assert_eq!(k, [Action::Player(PlayerCommand::Skip(Duration::ZERO))]);
    let p = strm(&mut s, StrmCommand::Pause, 0);
    assert_eq!(
        p[0],
        Action::Player(PlayerCommand::Pause),
        "0 is the plain pause"
    );
    assert_eq!(p.len(), 2);
}

#[test]
fn two_unpauses_in_a_row_each_take_their_own_time_and_answer() {
    let (mut s, now) = session_at(2_000);
    let mut send = |target| {
        s.on_server(
            ServerMessage::Strm(Strm::command(StrmCommand::Unpause, target)),
            now,
        )
    };
    let first = send(2_500);
    let second = send(2_100);
    let third = send(0);
    for (a, want) in [
        (&first, Some(now + MS(500))),
        (&second, Some(now + MS(100))),
        (&third, None),
    ] {
        assert_eq!(a.len(), 2, "{a:?}");
        assert_eq!(a[0], Action::Player(PlayerCommand::Unpause { at: want }));
        let Action::Send(_) = a[1] else {
            panic!("{a:?}")
        };
    }
}

// Engine: pause

#[test]
fn a_timed_pause_of_nothing_adds_nothing_and_a_millisecond_adds_its_frames() {
    let (r, k) = midway_pause(Duration::ZERO);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 11_025 * 2))[..]);
    let _ = k;

    // 1 ms is 44.1 frames, taken down to 44.
    let (r, k) = midway_pause(MS(1));
    let src = pcm::s16le(&ramp(0, 11_025 * 2));
    assert_eq!(
        r.out.samples(),
        [&src[..k], &silence(44), &src[k..]].concat()
    );
}

/// Starts 22 050 ramp frames and sends `c` after their first chunk, whose length is returned in
/// samples.
fn midway(c: PlayerCommand) -> (Rig, usize) {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), true), &ramp(0, 11_025 * 2), false);
    r.until(&PlayerEvent::TrackStarted);
    r.engine.step();
    let k = r.out.samples().len();
    r.cmd(c);
    (r, k)
}

/// Plays 22 050 ramp frames, pausing for `d` after their first chunk.
fn midway_pause(d: Duration) -> (Rig, usize) {
    let (mut r, k) = midway(PlayerCommand::PauseFor(d));
    r.until(&PlayerEvent::PlaybackEnded);
    (r, k)
}

#[test]
fn the_longest_timed_pause_is_silence_in_chunks_until_a_flush_ends_it() {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), true), &ramp(0, 11_025 * 2), false);
    r.until(&PlayerEvent::TrackStarted);
    r.engine.step();
    let k = r.out.samples().len();
    let before = elapsed(&r);
    r.cmd(PlayerCommand::PauseFor(MS(10_000)));
    for _ in 0..40 {
        r.engine.step();
    }
    let done = r.out.samples();
    assert!(done.len() > k + 2 * 1024 * 39, "{} samples", done.len());
    assert!(done[k..].iter().all(|&v| v == 0), "only silence");
    assert!(
        done.len() - k <= 2 * 1024 * 41,
        "a chunk of at most 1024 frames per step"
    );
    assert_eq!(elapsed(&r), before, "silence is not track time");

    r.cmd(PlayerCommand::Flush);
    let end = r.out.samples().len();
    r.stream(start(raw_le(), true), &ramp(0, 3_000), false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples()[end..], pcm::s16le(&ramp(0, 3_000))[..]);
}

#[test]
fn a_pause_during_a_timed_start_wait_replaces_the_wait() {
    let (mut r, clock) = held(0, &ramp(0, 5_000));
    r.cmd(PlayerCommand::Unpause {
        at: Some(clock.monotonic() + MS(200)),
    });
    r.cmd(PlayerCommand::PauseFor(MS(100)));
    r.until(&PlayerEvent::PlaybackEnded);
    // 100 ms at 44.1 kHz.
    let want = [silence(4_410), pcm::s16le(&ramp(0, 5_000))].concat();
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_pause_sent_before_the_wait_ends_replaces_what_is_left_of_it() {
    let (mut r, clock) = held(0, &ramp(0, 5_000));
    r.cmd(PlayerCommand::Unpause {
        at: Some(clock.monotonic() + MS(200)),
    });
    until_frames(&mut r, 3_000);
    let k = r.out.samples().len() / 2;
    assert!(k < 8_820);
    r.cmd(PlayerCommand::PauseFor(MS(100)));
    r.until(&PlayerEvent::PlaybackEnded);
    let want = [silence(k as u64 + 4_410), pcm::s16le(&ramp(0, 5_000))].concat();
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_resume_during_a_timed_pause_ends_the_silence() {
    let (mut r, k) = midway(PlayerCommand::PauseFor(MS(1_000)));
    until_frames(&mut r, k / 2 + 1);
    let paused = r.out.samples().len() / 2 - k / 2;
    assert!(paused < 44_100);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    let src = pcm::s16le(&ramp(0, 11_025 * 2));
    assert_eq!(
        r.out.samples(),
        [&src[..k], &silence(paused as u64), &src[k..]].concat()
    );
}

#[test]
fn of_two_timed_pauses_in_a_row_the_last_one_counts() {
    let (mut r, k) = midway(PlayerCommand::PauseFor(MS(300)));
    until_frames(&mut r, k / 2 + 1);
    let paused = r.out.samples().len() / 2 - k / 2;
    r.cmd(PlayerCommand::PauseFor(MS(100)));
    r.until(&PlayerEvent::PlaybackEnded);
    let src = pcm::s16le(&ramp(0, 11_025 * 2));
    assert_eq!(
        r.out.samples(),
        [&src[..k], &silence(paused as u64 + 4_410), &src[k..]].concat()
    );
}

#[test]
fn a_resume_after_the_longest_timed_pause_plays_on_at_once() {
    let (mut r, _) = midway(PlayerCommand::PauseFor(MS(10_000)));
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 11_025 * 2)));
}

#[test]
fn a_skip_during_a_timed_pause_replaces_the_silence_still_due() {
    let (mut r, k) = midway(PlayerCommand::PauseFor(MS(1_000)));
    until_frames(&mut r, k / 2 + 1);
    let paused = r.out.samples().len() / 2 - k / 2;
    r.cmd(PlayerCommand::Skip(MS(10)));
    r.until(&PlayerEvent::PlaybackEnded);
    let src = pcm::s16le(&ramp(0, 11_025 * 2));
    assert_eq!(
        r.out.samples(),
        [&src[..k], &silence(paused as u64), &src[k + 441 * 2..]].concat()
    );
}

#[test]
fn a_plain_pause_drops_the_silence_still_due() {
    let (mut r, k) = midway(PlayerCommand::PauseFor(MS(1_000)));
    until_frames(&mut r, k / 2 + 1);
    let paused = r.out.samples().len() / 2 - k / 2;
    r.cmd(PlayerCommand::Pause);
    for _ in 0..20 {
        r.engine.step();
    }
    assert_eq!(r.out.samples().len() / 2, k / 2 + paused, "paused");
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    let src = pcm::s16le(&ramp(0, 11_025 * 2));
    assert_eq!(
        r.out.samples(),
        [&src[..k], &silence(paused as u64), &src[k..]].concat()
    );
}

#[test]
fn a_plain_pause_before_an_autostart_drops_the_skip_sent_before_it() {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), true), &ramp(0, 5_000), false);
    r.cmd(PlayerCommand::Skip(MS(50)));
    r.cmd(PlayerCommand::Pause);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 5_000)));
}

// Engine: two timed starts

#[test]
fn of_two_timed_starts_before_the_wait_begins_the_last_one_counts() {
    let (mut r, clock) = held(0, &ramp(0, 5_000));
    let now = clock.monotonic();
    r.cmd(PlayerCommand::Unpause {
        at: Some(now + MS(500)),
    });
    r.cmd(PlayerCommand::Unpause {
        at: Some(now + MS(100)),
    });
    r.until(&PlayerEvent::PlaybackEnded);
    let want = [silence(4_410), pcm::s16le(&ramp(0, 5_000))].concat();
    assert_eq!(r.out.samples(), want);

    // An untimed one after a timed one cancels the wait.
    let (mut r, clock) = held(0, &ramp(0, 5_000));
    r.cmd(PlayerCommand::Unpause {
        at: Some(clock.monotonic() + MS(500)),
    });
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 5_000)));

    // Once the wait became silence, the second one replaces what is left of it.
    let (mut r, clock) = held(0, &ramp(0, 5_000));
    let now = clock.monotonic();
    r.cmd(PlayerCommand::Unpause {
        at: Some(now + MS(500)),
    });
    until_frames(&mut r, 1);
    let k = r.out.samples().len() / 2;
    r.cmd(PlayerCommand::Unpause {
        at: Some(now + MS(100)),
    });
    r.until(&PlayerEvent::PlaybackEnded);
    let want = [silence(k as u64 + 4_410), pcm::s16le(&ramp(0, 5_000))].concat();
    assert_eq!(r.out.samples(), want);
}

#[test]
fn an_untimed_unpause_after_the_wait_became_silence_ends_it() {
    let (mut r, clock) = held(0, &ramp(0, 5_000));
    r.cmd(PlayerCommand::Unpause {
        at: Some(clock.monotonic() + MS(500)),
    });
    until_frames(&mut r, 1);
    let k = r.out.samples().len() / 2;
    assert!(k < 22_050);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    let want = [silence(k as u64), pcm::s16le(&ramp(0, 5_000))].concat();
    assert_eq!(r.out.samples(), want);
}

// Engine: stop and flush during a wait

#[test]
fn a_stop_during_a_wait_drops_it_before_and_after_it_became_silence() {
    for (pending, written) in [(0, false), (0, true), (1, false), (1, true), (2, false)] {
        let (mut r, clock) = held(0, &ramp(0, 5_000));
        r.cmd(PlayerCommand::Unpause { at: None });
        r.cmd(match pending {
            0 => PlayerCommand::Unpause {
                at: Some(clock.monotonic() + MS(500)),
            },
            1 => PlayerCommand::PauseFor(MS(300)),
            _ => PlayerCommand::Skip(MS(300)),
        });
        if written {
            until_frames(&mut r, 1);
        }
        r.cmd(PlayerCommand::Stop);
        assert_eq!(elapsed(&r), 0);
        let k = r.out.samples().len();
        r.stream(start(raw_le(), true), &ramp(0, 5_000), false);
        r.until(&PlayerEvent::PlaybackEnded);
        assert_eq!(
            r.out.samples()[k..],
            pcm::s16le(&ramp(0, 5_000))[..],
            "pending {pending}, written: {written}"
        );
    }
}

#[test]
fn a_flush_in_the_middle_of_the_silence_leaves_the_next_stream_untouched() {
    let (mut r, clock) = held(0, &ramp(0, 5_000));
    r.cmd(PlayerCommand::Unpause {
        at: Some(clock.monotonic() + MS(500)),
    });
    until_frames(&mut r, 1);
    r.cmd(PlayerCommand::Flush);
    assert_eq!(elapsed(&r), 0);
    let k = r.out.samples().len();
    r.stream(start(raw_le(), true), &ramp(0, 5_000), false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples()[k..], pcm::s16le(&ramp(0, 5_000))[..]);
    assert_eq!(u64::from(elapsed(&r)), 5_000 * 1000 / RATE);
}

// Engine: skip

#[test]
fn a_skip_longer_than_the_buffered_audio_holds_until_more_arrives() {
    let (mut r, _) = clocked(0);
    let all = ramp(0, 8_000);
    // 136 ms is 5 997 frames, of which 3 000 are in.
    let mut tx = r
        .stream(start(raw_le(), false), &all[..3_000 * 4], true)
        .unwrap();
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(MS(136)));
    for _ in 0..50 {
        r.engine.step();
    }
    assert!(
        r.out.samples().is_empty(),
        "everything buffered was dropped"
    );
    use std::io::Write;
    tx.write_all(&all[3_000 * 4..]).unwrap();
    drop(tx);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&all[5_997 * 4..]));
    assert_eq!(u64::from(elapsed(&r)), 8_000 * 1000 / RATE);
}

#[test]
fn a_skip_of_nothing_drops_nothing() {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), true), &ramp(0, 4_000), false);
    r.cmd(PlayerCommand::Skip(Duration::ZERO));
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 4_000)));
}

#[test]
fn a_skip_runs_on_into_the_next_track_and_counts_as_played_there() {
    let (mut r, _) = clocked(0);
    let (a, b) = (ramp(0, 5_000), ramp(10_000, 5_000));
    r.stream(start(raw_le(), false), &a, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(raw_le(), false), &b, false);
    r.until(&PlayerEvent::DecodeComplete);
    // 200 ms is 8 820 frames: the whole first track and 3 820 of the second.
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(MS(200)));
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    let starts = ev
        .iter()
        .filter(|e| **e == PlayerEvent::TrackStarted)
        .count();
    assert_eq!(starts, 2, "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(&b[3_820 * 4..]));
    assert_eq!(u64::from(elapsed(&r)), 5_000 * 1000 / RATE);
}

#[test]
fn a_skip_ending_inside_the_first_track_leaves_the_second_whole() {
    let (mut r, _) = clocked(0);
    let (a, b) = (ramp(0, 5_000), ramp(10_000, 5_000));
    r.stream(start(raw_le(), false), &a, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(raw_le(), false), &b, false);
    r.until(&PlayerEvent::DecodeComplete);
    // 90 ms is 3 969 frames.
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(MS(90)));
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    let starts = ev
        .iter()
        .filter(|e| **e == PlayerEvent::TrackStarted)
        .count();
    assert_eq!(starts, 2, "{ev:?}");
    let want = [&pcm::s16le(&a)[3_969 * 2..], &pcm::s16le(&b)[..]].concat();
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_skip_left_over_when_the_playback_ended_is_dropped_before_the_next_stream() {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), false), &ramp(0, 2_000), false);
    r.until(&PlayerEvent::DecodeComplete);
    // Ten times what is left.
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(MS(500)));
    r.until(&PlayerEvent::PlaybackEnded);
    assert!(r.out.samples().is_empty());
    r.stream(start(raw_le(), true), &ramp(0, 30_000), false);
    r.until(&PlayerEvent::PlaybackEnded);
    // 500 ms is 22 050 frames, 2 000 gone with the first track: LMS never asked to skip the
    // rest from the next stream.
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 30_000)));
}

#[test]
fn a_skip_still_running_when_the_next_track_arrives_carries_into_it() {
    let (mut r, _) = clocked(0);
    let (a, b) = (ramp(0, 5_000), ramp(10_000, 5_000));
    r.stream(start(raw_le(), false), &a, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(MS(200)));
    // The first track is decoded but not yet played when the second one comes.
    r.stream(start(raw_le(), false), &b, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&b[3_820 * 4..]));
}

#[test]
fn the_alarm_sound_leaves_a_pending_skip_to_the_stream() {
    let (mut r, _) = clocked(0);
    let a = ramp(10_000, 5_000);
    r.stream(start(raw_le(), false), &a, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::PlayLocal(LocalSound {
        rate: 44_100,
        channels: 2,
        samples: vec![1 << 16; 2_000].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    }));
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(MS(50)));
    for _ in 0..8 {
        r.engine.step();
    }
    r.cmd(PlayerCommand::StopLocal);
    r.until(&PlayerEvent::PlaybackEnded);
    let out = r.out.samples();
    // 50 ms is 2 205 frames, all of them from the stream.
    let want = pcm::s16le(&a[2_205 * 4..]);
    assert!(out.ends_with(&want));
    let alarm = &out[..out.len() - want.len()];
    assert!(!alarm.is_empty());
    assert!(
        alarm.iter().all(|&v| v == alarm[0]),
        "{:?}",
        &alarm[alarm.len() - 4..]
    );
}

#[test]
fn a_skip_sent_once_the_playback_ended_is_dropped_by_the_next_stream() {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), true), &ramp(0, 2_000), false);
    r.until(&PlayerEvent::PlaybackEnded);
    let k = r.out.samples().len();
    r.cmd(PlayerCommand::Skip(MS(50)));
    r.stream(start(raw_le(), true), &ramp(0, 5_000), false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples()[k..], pcm::s16le(&ramp(0, 5_000))[..]);
}

#[test]
fn a_skip_left_over_at_a_rate_change_is_dropped_before_the_new_rate() {
    let (mut r, _) = clocked(0);
    let b = ramp(10_000, 5_000);
    r.stream(start(raw_le(), false), &ramp(0, 2_000), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(pcm_at(48_000, 2), false), &b, false);
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(MS(500)));
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert_eq!(
        r.out.samples(),
        pcm::s16le(&b),
        "frames of 44.1 kHz are not 48 kHz ones"
    );
}

// Engine: output failures

#[test]
fn a_reopen_during_a_timed_pause_drops_the_silence_still_due() {
    let (mut r, clock) = clocked(0);
    r.stream(start(raw_le(), true), &ramp(0, 11_025 * 2), false);
    r.until(&PlayerEvent::TrackStarted);
    r.engine.step();
    let k = r.out.samples().len();
    r.cmd(PlayerCommand::PauseFor(MS(1_000)));
    r.engine.step();
    let m = r.out.samples().len();
    assert!(m > k);
    r.out.with(|o| o.failing_writes = 1);
    r.engine.step();
    clock.advance(MS(10_000));
    r.until(&PlayerEvent::PlaybackEnded);
    let src = pcm::s16le(&ramp(0, 11_025 * 2));
    let pad = silence(((m - k) / 2) as u64);
    assert_eq!(r.out.samples(), [&src[..k], &pad, &src[k..]].concat());
}

#[test]
fn an_output_failure_during_a_timed_pause_leaves_the_next_stream_whole() {
    let (mut r, clock) = clocked(0);
    r.stream(start(raw_le(), true), &ramp(0, 11_025 * 2), false);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::PauseFor(MS(1_000)));
    r.engine.step();
    r.out.with(|o| {
        o.failing_writes = 1;
        o.negotiate = Some(OutputFormat {
            rate: 48_000,
            channels: 2,
        });
    });
    r.engine.step();
    clock.advance(MS(10_000));
    r.until_match(|e| matches!(e, PlayerEvent::OutputRefused(m) if m.contains("instead of")));
    r.out.with(|o| o.negotiate = None);
    let k = r.out.samples().len();
    r.stream(start(raw_le(), true), &ramp(0, 5_000), false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples()[k..], pcm::s16le(&ramp(0, 5_000))[..]);
}

/// Frames of a track counted as played, whatever the delay: its audio plus what a skip dropped.
#[test]
fn the_timeline_never_goes_back_and_ends_on_audio_plus_skipped_for_any_history() {
    use crate::timeline::Timeline;

    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % n
    };
    for _ in 0..300 {
        let mut t = Timeline::new();
        let (mut played, mut last) = (0u64, 0u64);
        // Long histories overflow the marks kept, which must fold without losing a frame.
        for _ in 0..next(400) + 1 {
            let n = next(50) + 1;
            match next(40) {
                0 => {
                    t.restart();
                    (played, last) = (0, 0);
                }
                1..=14 => {
                    t.audio(n);
                    played += n;
                }
                15..=29 => t.silence(n),
                _ => {
                    t.skip(n);
                    played += n;
                }
            }
            let e = t.elapsed(next(300));
            assert!(e >= last, "elapsed went back from {last} to {e}");
            assert!(
                e <= played,
                "elapsed {e} is past the {played} frames played"
            );
            last = e;
        }
        assert_eq!(
            t.elapsed(0),
            played,
            "once all is heard, silence is the only difference"
        );
    }
}

/// Plays the whole fixture through a 48 kHz output holding 480 frames, `then` sent right after
/// the start.
fn at_48k(then: Option<PlayerCommand>) -> (Vec<i32>, u32) {
    let mut out = MemoryOutput::new();
    out.rates = vec![48_000];
    out.with(|r| r.delay = 480);
    let cfg = EngineConfig {
        rates: vec![48_000],
        ..EngineConfig::default()
    };
    let (tx, events) = sync_channel(64);
    let status = Arc::new(EngineStatus::default());
    let engine = Engine::new(out.clone(), cfg, status.clone(), tx);
    let mut r = Rig {
        engine,
        out,
        events,
        status,
    };
    r.stream(start(raw_le(), false), &ramp(0, 11_025 * 2), false);
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::Unpause { at: None });
    if let Some(c) = then {
        r.cmd(c);
    }
    r.until(&PlayerEvent::PlaybackEnded);
    (r.out.samples(), elapsed(&r))
}

#[test]
fn a_pause_and_a_skip_count_frames_of_the_output_rate_not_of_the_stream() {
    let (base, base_ms) = at_48k(None);
    let (paused, paused_ms) = at_48k(Some(PlayerCommand::PauseFor(MS(100))));
    let (skipped, skipped_ms) = at_48k(Some(PlayerCommand::Skip(MS(100))));
    // 100 ms at 48 kHz, two channels.
    assert_eq!(paused.len(), base.len() + 9_600);
    assert_eq!(skipped.len(), base.len() - 9_600);
    assert_eq!(paused_ms, base_ms, "silence is not played time");
    assert!(
        skipped_ms.abs_diff(base_ms) <= 1,
        "a skip counts as played: {skipped_ms} against {base_ms}"
    );
}

/// STAT elapsed as the session sends it at `now`.
fn stat_elapsed(s: &mut Session, now: Instant) -> u32 {
    let a = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Status, 0)),
        now,
    );
    let [Action::Send(ClientMessage::Stat(st))] = a.as_slice() else {
        panic!("{a:?}")
    };
    st.elapsed_ms
}

/// A track playing on an output holding `delay` frames, stepped until its audio is heard.
fn heard(delay: u64) -> (Rig, Arc<FakeClock>, Session) {
    let (mut r, clock) = clocked(delay);
    let s = session_on(r.status.clone(), clock.monotonic());
    r.stream(start(raw_le(), true), &ramp(0, 44_100), false);
    while elapsed(&r) == 0 {
        r.engine.step();
    }
    (r, clock, s)
}

#[test]
fn stat_elapsed_runs_on_with_the_clock_up_to_the_end_of_the_audio_in_the_output() {
    // 100 ms in the output.
    let (mut r, clock, mut s) = heard(4_410);
    let e = elapsed(&r);
    let t = clock.monotonic();
    assert_eq!(stat_elapsed(&mut s, t), e);
    assert_eq!(stat_elapsed(&mut s, t + MS(7)), e + 7, "between two chunks");
    assert_eq!(stat_elapsed(&mut s, t + MS(100)), e + 100);
    assert_eq!(
        stat_elapsed(&mut s, t + MS(5_000)),
        e + 100,
        "a stalled engine has nothing more to play"
    );
    assert_eq!(
        stat_elapsed(&mut s, t - MS(5)),
        e,
        "a time before the update"
    );
    r.engine.step();
    assert!(stat_elapsed(&mut s, clock.monotonic()) >= e);
}

#[test]
fn stat_elapsed_stands_still_between_writes_on_an_output_with_no_delay() {
    let (_r, clock, mut s) = heard(0);
    let t = clock.monotonic();
    assert_eq!(stat_elapsed(&mut s, t + MS(7)), stat_elapsed(&mut s, t));
}

#[test]
fn stat_elapsed_runs_on_through_the_audio_still_heard_and_never_goes_back() {
    // `most`: ms of track audio in the 100 ms output; one chunk of silence takes 23.2 ms.
    for (c, what, most) in [
        (Some(PlayerCommand::Pause), "a pause", 100),
        (Some(PlayerCommand::PauseFor(MS(200))), "silence", 77),
        (Some(PlayerCommand::Skip(MS(50))), "a skip", 100),
        (None, "the alarm sound over the stream", 100),
    ] {
        let (mut r, clock, mut s) = heard(4_410);
        match c {
            Some(c) => r.cmd(c),
            None => r.cmd(PlayerCommand::PlayLocal(LocalSound {
                rate: 44_100,
                channels: 2,
                samples: vec![1 << 16; 20_000].into(),
                gain: Gain::UNITY,
                ramp: Duration::ZERO,
            })),
        }
        r.engine.step();
        let e = elapsed(&r);
        let t = clock.monotonic();
        assert_eq!(stat_elapsed(&mut s, t + MS(30)), e + 30, "{what}");
        let end = stat_elapsed(&mut s, t + MS(1_000));
        assert!(end > e + 30 && end <= e + most, "{what}: {e} then {end}");
        assert_eq!(stat_elapsed(&mut s, t + MS(9_000)), end, "{what}");
    }
}

#[test]
fn a_delay_that_grows_faster_than_the_writes_holds_stat_elapsed_where_it_was_sent() {
    // One chunk of 1024 frames written while the delay grows: the update lands behind what
    // was sent, below the last update or between it and the reading. It holds until the
    // audio catches up with what was sent: 234 ms, or 17 ms, then runs on as any update.
    for (grow, run_on) in [(10_000, 0), (441, 50 - 17)] {
        let (mut r, clock, mut s) = heard(4_410);
        let e = elapsed(&r);
        clock.advance(MS(30));
        let sent = stat_elapsed(&mut s, clock.monotonic());
        assert_eq!(sent, e + 30);
        r.out.with(|o| o.delay = 4_410 + grow);
        r.engine.step();
        let t = clock.monotonic();
        assert_eq!(stat_elapsed(&mut s, t), sent, "{grow}");
        assert_eq!(stat_elapsed(&mut s, t + MS(15)), sent, "{grow}: held");
        let later = stat_elapsed(&mut s, t + MS(50));
        assert!(
            later.abs_diff(sent + run_on) <= 1,
            "{grow}: {later}, not {}",
            sent + run_on
        );
    }
}

#[test]
fn the_stream_resumed_after_the_alarm_sound_never_takes_stat_elapsed_back() {
    let (mut r, clock, mut s) = heard(4_410);
    let e = elapsed(&r);
    r.cmd(PlayerCommand::PlayLocal(LocalSound {
        rate: 44_100,
        channels: 2,
        samples: vec![1 << 16; 20_000].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    }));
    for _ in 0..3 {
        r.engine.step();
    }
    clock.advance(MS(200));
    let sent = stat_elapsed(&mut s, clock.monotonic());
    assert_eq!(
        sent,
        e + 100,
        "the stream audio queued before the alarm sound"
    );
    // The output still holds alarm frames, which the delay counts as if they were the stream.
    r.cmd(PlayerCommand::StopLocal);
    r.engine.step();
    let t = clock.monotonic();
    assert_eq!(stat_elapsed(&mut s, t), sent);
    for _ in 0..8 {
        r.engine.step();
        assert!(stat_elapsed(&mut s, clock.monotonic()) >= sent);
    }
    assert!(elapsed(&r) > sent, "the stream moves it on again");
}

#[test]
fn the_stmp_of_a_pause_is_not_ahead_of_the_stats_after_it() {
    let (mut r, clock, mut s) = heard(4_410);
    let now = clock.monotonic() + MS(7);
    let a = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Pause, 0)),
        now,
    );
    let [
        Action::Player(PlayerCommand::Pause),
        Action::Send(ClientMessage::Stat(st)),
    ] = a.as_slice()
    else {
        panic!("{a:?}")
    };
    r.cmd(PlayerCommand::Pause);
    r.engine.step();
    assert_eq!(&st.event, b"STMp");
    assert!(stat_elapsed(&mut s, now) >= st.elapsed_ms);
}

#[test]
fn a_flush_stops_stat_elapsed_at_zero() {
    let (mut r, clock, mut s) = heard(4_410);
    r.cmd(PlayerCommand::Flush);
    assert_eq!(stat_elapsed(&mut s, clock.monotonic() + MS(30)), 0);
}

#[test]
fn a_flush_lets_the_next_stream_start_stat_elapsed_from_zero() {
    let (mut r, clock, mut s) = heard(4_410);
    clock.advance(MS(30));
    let sent = stat_elapsed(&mut s, clock.monotonic());
    assert!(sent > 30);
    r.cmd(PlayerCommand::Flush);
    r.stream(start(raw_le(), true), &ramp(0, 44_100), false);
    while elapsed(&r) == 0 {
        r.engine.step();
    }
    let again = stat_elapsed(&mut s, clock.monotonic());
    assert!(again > 0 && again < sent, "{sent} then {again}");
}

#[test]
fn stat_elapsed_never_runs_on_nor_back_around_a_pause_silence_or_skip_with_no_delay() {
    for (c, what) in [
        (PlayerCommand::Pause, "a pause"),
        (PlayerCommand::PauseFor(MS(200)), "silence"),
        (PlayerCommand::Skip(MS(50)), "a skip"),
    ] {
        let (mut r, clock, mut s) = heard(0);
        let e = stat_elapsed(&mut s, clock.monotonic());
        r.cmd(c);
        let mut prev = e;
        for _ in 0..4 {
            clock.advance(MS(5));
            r.engine.step();
            let t = clock.monotonic();
            let now = stat_elapsed(&mut s, t);
            assert!(now >= prev, "{what}: {prev} then {now}");
            assert_eq!(
                stat_elapsed(&mut s, t + MS(7)),
                now,
                "{what}: between writes"
            );
            prev = now;
        }
        if what == "a skip" {
            assert!(prev >= e + 50, "{what}: {e} then {prev}");
        } else {
            assert_eq!(prev, e, "{what}");
        }
    }
}

/// Plays `a`, then `b` gapless in `format`, on an output holding `delay` frames; stops once the
/// first chunk of `b` is written and returns the frames of `a`.
fn into_second(
    delay: u64,
    format: StreamFormat,
    b: &[u8],
) -> (Rig, Arc<FakeClock>, Session, usize) {
    let (mut r, clock) = clocked(delay);
    let s = session_on(r.status.clone(), clock.monotonic());
    let a = ramp(0, 5_000);
    r.stream(start(raw_le(), false), &a, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(format, false), b, false);
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::TrackStarted);
    r.until(&PlayerEvent::TrackStarted);
    (r, clock, s, a.len() / 4)
}

/// STAT elapsed `ahead` after the last chunk, and what it must be: the frames of the second
/// track heard at `rate`, plus `ahead` once they are past the output delay.
fn net_of_delay(
    r: &Rig,
    s: &mut Session,
    clock: &FakeClock,
    before: usize,
    delay: u64,
    rate: u64,
) -> (u32, u32) {
    let ahead = 7;
    let b = (r.out.samples().len() / 2 - before) as u64;
    let want = if b > delay {
        (b - delay) * 1000 / rate + ahead
    } else {
        0
    };
    let got = stat_elapsed(s, clock.monotonic() + MS(ahead));
    (got, u32::try_from(want).unwrap())
}

#[test]
fn stat_elapsed_across_a_gapless_boundary_waits_for_the_new_track_to_be_heard() {
    let (mut r, clock, mut s, a) = into_second(2_205, raw_le(), &ramp(10_000, 20_000));
    let (got, want) = net_of_delay(&r, &mut s, &clock, a, 2_205, RATE);
    assert_eq!(
        (got, want),
        (0, 0),
        "the end of the first track is still heard"
    );
    for _ in 0..3 {
        r.engine.step();
    }
    let (got, want) = net_of_delay(&r, &mut s, &clock, a, 2_205, RATE);
    assert!(want > 7);
    assert_eq!(got, want);
}

#[test]
fn stat_elapsed_after_a_reopen_at_another_rate_follows_the_new_delay() {
    let (mut r, clock) = clocked(2_205);
    let mut s = session_on(r.status.clone(), clock.monotonic());
    r.stream(start(raw_le(), false), &ramp(0, 5_000), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(
        start(pcm_at(48_000, 2), false),
        &ramp(10_000, 20_000),
        false,
    );
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::TrackStarted);
    r.out.with(|o| o.delay = 480);
    let mut before = 0;
    while r.out.with(|o| o.opens) < 2 {
        before = r.out.samples().len() / 2;
        clock.advance(MS(20));
        r.engine.step();
    }
    for _ in 0..3 {
        r.engine.step();
    }
    let (got, want) = net_of_delay(&r, &mut s, &clock, before, 480, 48_000);
    assert!(want > 7);
    assert_eq!(got, want);
}

#[test]
fn stat_elapsed_runs_on_during_a_fade_in_as_over_any_audio() {
    let (mut r, clock) = clocked(2_205);
    let mut s = session_on(r.status.clone(), clock.monotonic());
    let faded = StreamStart {
        transition: Transition::FadeIn,
        transition_secs: 2,
        ..start(raw_le(), true)
    };
    r.stream(faded, &ramp(0, 11_025 * 4), false);
    r.until(&PlayerEvent::TrackStarted);
    for _ in 0..4 {
        r.engine.step();
    }
    let (got, want) = net_of_delay(&r, &mut s, &clock, 0, 2_205, RATE);
    assert!(want > 7);
    assert_eq!(got, want);
}

#[test]
fn stat_elapsed_holds_while_the_silence_of_a_timed_pause_is_still_heard() {
    let (mut r, clock) = clocked(2_205);
    let mut s = session_on(r.status.clone(), clock.monotonic());
    r.stream(start(raw_le(), true), &ramp(0, 11_025 * 4), false);
    r.until(&PlayerEvent::TrackStarted);
    r.engine.step();
    let k = r.out.samples().len() / 2;
    r.cmd(PlayerCommand::PauseFor(MS(100)));
    for _ in 0..1_000 {
        if r.out.samples().len() / 2 > k + 4_410 {
            break;
        }
        clock.advance(MS(5));
        r.engine.step();
    }
    let after = r.out.samples().len() / 2 - k - 4_410;
    assert!(after > 0 && after < 2_205, "{after}");
    let now = clock.monotonic();
    assert_eq!(stat_elapsed(&mut s, now + MS(7)), stat_elapsed(&mut s, now));
}

#[test]
fn stat_elapsed_holds_when_the_output_delay_grows_past_what_was_written() {
    let (mut r, clock) = clocked(2_205);
    let mut s = session_on(r.status.clone(), clock.monotonic());
    r.stream(start(raw_le(), true), &ramp(0, 11_025 * 4), false);
    r.until(&PlayerEvent::TrackStarted);
    for _ in 0..3 {
        r.engine.step();
    }
    let now = clock.monotonic();
    assert!(stat_elapsed(&mut s, now + MS(7)) > stat_elapsed(&mut s, now));
    r.out.with(|o| o.delay = 40_000);
    r.engine.step();
    assert_eq!(stat_elapsed(&mut s, now + MS(7)), stat_elapsed(&mut s, now));
}

#[test]
fn elapsed_runs_on_from_the_update_it_is_read_with() {
    let s = EngineStatus::default();
    let t = Instant::now();
    s.mark_elapsed(1_000, Some((t, 9_000)));
    s.mark_elapsed(2_000, Some((t + MS(500), 9_000)));
    assert_eq!(s.elapsed_now(t + MS(510)), 2_010);
    assert_eq!(s.elapsed_now(t), 2_000, "a time before the update");
    s.mark_elapsed(3_000, None);
    assert_eq!(s.elapsed_now(t + MS(900)), 3_000, "stopped");
    assert_eq!(s.elapsed_ms(), 3_000);
    s.mark_elapsed(4_000, Some((t, 3_500)));
    assert_eq!(
        s.elapsed_now(t + MS(50)),
        4_000,
        "a bound behind never takes it back"
    );
}

#[test]
fn elapsed_reads_through_its_clock_wrapping() {
    let s = EngineStatus::default();
    let t = Instant::now();
    s.mark_elapsed(0, Some((t, 0)));
    let late = t + MS(1 << 32) + MS(3);
    s.mark_elapsed(1_000, Some((late, 9_000)));
    assert_eq!(s.elapsed_now(late + MS(5)), 1_005);
    // The one time whose stamp wraps onto zero, which means stopped.
    let zero = t + MS((1 << 32) - 1);
    s.mark_elapsed(2_000, Some((zero, 9_000)));
    assert_eq!(s.elapsed_now(zero + MS(5)), 2_004);
}
