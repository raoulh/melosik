use super::*;

use melosik_core::{Clock, LocalSound, Mac};
use melosik_hal::OutputFormat;
use melosik_slimproto::ClientMessage;
use melosik_testkit::FakeClock;

use super::boundaries::pcm_at;
use super::sync::{clocked, clocked_with, elapsed};
use super::sync_edges::ramp;
use crate::{Action, PlayerInfo, Session};

const MS: fn(u64) -> Duration = Duration::from_millis;
/// Longer than any backoff.
const LONG: Duration = Duration::from_secs(60);

/// The STAT codes the session answers to `events`.
fn stats(events: &[PlayerEvent]) -> Vec<String> {
    let info = PlayerInfo {
        mac: Mac([0x02, 0x20, 0, 0, 0, 1]),
        name: "Kitchen".into(),
        max_rate: 192_000,
    };
    let now = Instant::now();
    let mut session = Session::new(info, Arc::new(EngineStatus::default()), now);
    events
        .iter()
        .flat_map(|e| session.on_player(e, now))
        .filter_map(|a| match a {
            Action::Send(ClientMessage::Stat(s)) => {
                Some(String::from_utf8_lossy(&s.event).into_owned())
            }
            _ => None,
        })
        .collect()
}

fn at_once() -> EngineConfig {
    EngineConfig {
        reopen_ms: 0,
        ..EngineConfig::default()
    }
}

#[test]
fn a_device_that_opens_late_plays_the_track_whole() {
    let mut r = rig(at_once(), MemoryOutput::new());
    r.out.with(|o| o.failing_opens = 3);
    r.stream(start(raw_le(), true), RAW, false);
    let ev = r.until_match(|e| {
        matches!(e, PlayerEvent::PlaybackEnded) || stats(std::slice::from_ref(e)) == ["STMn"]
    });
    assert_eq!(stats(&ev), ["STMd", "STMs", "STMu"], "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

fn count(ev: &[PlayerEvent], want: impl Fn(&PlayerEvent) -> bool) -> usize {
    ev.iter().filter(|e| want(e)).count()
}

fn is_lost(e: &PlayerEvent) -> bool {
    matches!(e, PlayerEvent::OutputLost(_))
}

/// Steps with the clock running, `by` per step.
fn run(r: &mut Rig, clock: &FakeClock, by: Duration, steps: usize) -> Vec<PlayerEvent> {
    for _ in 0..steps {
        r.engine.step();
        clock.advance(by);
    }
    r.events.try_iter().collect()
}

/// A track of 20 000 frames that waits for an output whose next `opens` fail.
fn held(opens: usize) -> (Rig, Arc<FakeClock>) {
    let (mut r, clock) = clocked(0);
    r.out.with(|o| o.failing_opens = opens);
    r.stream(start(raw_le(), true), &ramp(0, 20_000), false);
    let ev = r.until_match(is_lost);
    assert!(stats(&ev).is_empty() || stats(&ev) == ["STMd"], "{ev:?}");
    (r, clock)
}

#[test]
fn a_device_lost_during_a_track_plays_the_rest_of_it() {
    for failures in [1, 3] {
        let (mut r, clock) = clocked(0);
        r.stream(start(raw_le(), true), &ramp(0, 20_000), false);
        let mut ev = r.until(&PlayerEvent::TrackStarted);
        r.out.with(|o| {
            o.failing_writes = 1;
            o.failing_opens = failures - 1;
        });
        ev.extend(run(&mut r, &clock, MS(200), 60));
        assert_eq!(stats(&ev), ["STMs", "STMd", "STMu"], "{ev:?}");
        assert_eq!(count(&ev, is_lost), 1, "{ev:?}");
        assert_eq!(count(&ev, |e| *e == PlayerEvent::OutputBack), 1, "{ev:?}");
        assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 20_000)));
    }
}

#[test]
fn elapsed_stands_still_while_the_device_is_missing() {
    // A tenth of a second is in the device when it goes.
    let (mut r, clock) = clocked(4_410);
    r.stream(start(raw_le(), true), &ramp(0, 20_000), false);
    r.until(&PlayerEvent::TrackStarted);
    run(&mut r, &clock, Duration::ZERO, 6);
    r.out.with(|o| {
        o.failing_writes = 1;
        o.failing_opens = 5;
    });
    r.until_match(is_lost);
    let shown = elapsed(&r);
    assert!(shown > 0);
    run(&mut r, &clock, MS(100), 20);
    assert_eq!(elapsed(&r), shown);
    assert!(r.status.output_held.load(Relaxed));
    let ev = run(&mut r, &clock, MS(200), 100);
    assert_eq!(count(&ev, |e| *e == PlayerEvent::PlaybackEnded), 1);
    assert!(elapsed(&r) > shown);
    assert!(!r.status.output_held.load(Relaxed));
}

#[test]
fn a_format_change_waits_for_the_device() {
    let mut r = rig(at_once(), MemoryOutput::new());
    r.stream(start(raw_le(), true), &ramp(0, 5_000), false);
    let mut ev = r.until(&PlayerEvent::DecodeComplete);
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    r.out.with(|o| o.failing_opens = 3);
    r.stream(start(pcm_at(48_000, 2), true), &ramp(7, 5_000), false);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    let got: Vec<_> = stats(&ev).into_iter().filter(|c| c != "STMd").collect();
    assert_eq!(got, ["STMs", "STMs", "STMu"], "{ev:?}");
    assert_eq!(count(&ev, is_lost), 1, "{ev:?}");
    let want = [ramp(0, 5_000), ramp(7, 5_000)].concat();
    assert_eq!(r.out.samples(), pcm::s16le(&want));
}

#[test]
fn a_refused_format_is_told_once_and_is_no_missing_device() {
    let mut out = MemoryOutput::new();
    out.rates = vec![48_000];
    let mut r = rig(at_once(), out);
    r.stream(start(raw_le(), true), RAW, false);
    let mut ev = r.until_match(|e| matches!(e, PlayerEvent::OutputRefused(_)));
    for _ in 0..200 {
        r.engine.step();
    }
    ev.extend(r.events.try_iter());
    assert_eq!(stats(&ev), ["STMn"], "{ev:?}");
    assert_eq!(count(&ev, is_lost), 0, "{ev:?}");
    assert!(!r.status.output_missing.load(Relaxed));
}

#[test]
fn a_stop_or_a_new_stream_does_not_wait_for_the_missing_device() {
    for cmd in [
        PlayerCommand::Stop,
        PlayerCommand::Discard,
        PlayerCommand::Flush,
    ] {
        let (mut r, _clock) = held(1);
        r.cmd(cmd);
        assert!(!r.status.output_held.load(Relaxed));
        assert!(r.status.output_missing.load(Relaxed));
        // The clock stands still: the backoff of the first stream is not over.
        r.stream(start(raw_le(), true), &ramp(9, 3_000), false);
        let ev = r.until(&PlayerEvent::PlaybackEnded);
        assert!(!stats(&ev).contains(&"STMn".to_owned()), "{ev:?}");
        assert_eq!(r.out.samples(), pcm::s16le(&ramp(9, 3_000)));
    }
}

#[test]
fn a_skip_drops_its_frames_of_the_track_that_waits() {
    let (mut r, clock) = held(1);
    r.cmd(PlayerCommand::Skip(MS(100)));
    run(&mut r, &clock, MS(200), 60);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(4_410, 15_590)));
}

#[test]
fn the_return_of_the_device_is_known_with_nothing_to_play() {
    let (mut r, clock) = held(3);
    r.cmd(PlayerCommand::Stop);
    let ev = run(&mut r, &clock, MS(500), 130);
    assert_eq!(ev, [PlayerEvent::OutputBack]);
    assert!(!r.status.output_missing.load(Relaxed));
    // Only tried: given back at once, and not tried again.
    assert_eq!(
        r.out.with(|o| (o.opens, o.closes, o.asked.len())),
        (1, 2, 4)
    );
    assert!(r.out.samples().is_empty());
}

#[test]
fn a_paused_track_does_not_hide_the_return_of_the_device() {
    let (mut r, clock) = held(3);
    r.cmd(PlayerCommand::Pause);
    let ev = run(&mut r, &clock, MS(500), 130);
    assert_eq!(count(&ev, |e| *e == PlayerEvent::OutputBack), 1, "{ev:?}");
    assert!(r.out.samples().is_empty());
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 20_000)));
}

/// A night without the device must not cost an open every few seconds.
#[test]
fn a_missing_device_nobody_waits_for_is_tried_every_half_minute() {
    for cmd in [PlayerCommand::Stop, PlayerCommand::Pause] {
        let (mut r, clock) = held(usize::MAX);
        r.cmd(cmd);
        run(&mut r, &clock, MS(500), 10);
        let tried = |r: &Rig| r.out.with(|o| o.asked.len());
        let before = tried(&r);
        run(&mut r, &clock, MS(500), 1_200);
        let tries = tried(&r) - before;
        assert!((19..=20).contains(&tries), "{tries} tries in ten minutes");
    }
}

/// At rest without the device, whose next try is far away.
fn at_rest(cmd: PlayerCommand) -> Rig {
    let (mut r, clock) = held(usize::MAX);
    r.cmd(cmd);
    run(&mut r, &clock, MS(500), 10);
    r.out.with(|o| o.failing_opens = 0);
    r
}

// The clock stands still from here on: only a try made at once finds the device.
#[test]
fn what_is_asked_at_rest_tries_the_device_at_once() {
    let mut r = at_rest(PlayerCommand::Stop);
    r.stream(start(raw_le(), true), &ramp(9, 3_000), false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(9, 3_000)));

    let mut r = at_rest(PlayerCommand::Pause);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 20_000)));

    let mut r = at_rest(PlayerCommand::Stop);
    r.cmd(PlayerCommand::PlayLocal(alarm(0x1234 << 16)));
    r.until(&PlayerEvent::OutputBack);
    r.engine.step();
    assert!(r.out.samples().ends_with(&[0x1234 << 16; 2]));
}

/// A player started before its device was ever there.
fn without_card() -> (Rig, Arc<FakeClock>) {
    let out = MemoryOutput::new();
    out.with(|o| o.absent = true);
    clocked_with(EngineConfig::default(), out)
}

#[test]
fn a_device_absent_at_the_start_is_known_before_the_first_play() {
    let (mut r, clock) = without_card();
    run(&mut r, &clock, MS(500), 2);
    assert!(r.status.output_missing.load(Relaxed));
    assert_eq!(r.status.asked_missing.load(Relaxed), 0);
    r.stream(start(raw_le(), true), &ramp(0, 3_000), false);
    let ev = run(&mut r, &clock, MS(5), 3);
    assert_eq!(r.status.asked_missing.load(Relaxed), 1);
    assert!(r.status.output_held.load(Relaxed));
    assert_eq!(stats(&ev), ["STMd"], "{ev:?}");
}

#[test]
fn a_device_that_arrives_for_the_first_time_is_tried_at_once() {
    let (mut r, clock) = without_card();
    r.stream(start(raw_le(), true), &ramp(0, 3_000), false);
    // Long enough for the longest backoff.
    run(&mut r, &clock, MS(500), 20);
    r.out.with(|o| o.absent = false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(count(&ev, |e| *e == PlayerEvent::OutputBack), 1, "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(&ramp(0, 3_000)));
    assert!(!r.status.output_missing.load(Relaxed));

    let (mut r, clock) = without_card();
    run(&mut r, &clock, MS(500), 20);
    r.out.with(|o| o.absent = false);
    assert_eq!(r.until(&PlayerEvent::OutputBack), [PlayerEvent::OutputBack]);
}

/// A card just plugged in may refuse its first open: the wait grown before must not delay the
/// second.
fn is_back_soon_after_one_refusal(r: &mut Rig, clock: &FakeClock) {
    r.out.with(|o| o.failing_opens = 1);
    let ev = run(r, clock, MS(50), 8);
    assert_eq!(count(&ev, |e| *e == PlayerEvent::OutputBack), 1, "{ev:?}");
    assert_eq!(r.out.with(|o| o.failing_opens), 0);
}

#[test]
fn a_play_asked_starts_the_backoff_again() {
    let (mut r, clock) = held(usize::MAX);
    run(&mut r, &clock, MS(500), 20);
    r.cmd(PlayerCommand::Unpause { at: None });
    is_back_soon_after_one_refusal(&mut r, &clock);
}

#[test]
fn a_new_stream_starts_the_backoff_again() {
    let (mut r, clock) = held(usize::MAX);
    run(&mut r, &clock, MS(500), 20);
    r.cmd(PlayerCommand::Flush);
    r.stream(start(raw_le(), true), &ramp(0, 3_000), false);
    is_back_soon_after_one_refusal(&mut r, &clock);
}

#[test]
fn a_device_that_arrives_for_the_first_time_starts_the_backoff_again() {
    let (mut r, clock) = without_card();
    r.stream(start(raw_le(), true), &ramp(0, 3_000), false);
    run(&mut r, &clock, MS(500), 20);
    r.out.with(|o| o.absent = false);
    is_back_soon_after_one_refusal(&mut r, &clock);
}

#[test]
fn a_missing_device_that_answers_with_another_format_is_not_missing() {
    let (mut r, clock) = held(1);
    r.cmd(PlayerCommand::Stop);
    r.out.with(|o| {
        o.negotiate = Some(OutputFormat {
            rate: 48_000,
            channels: 2,
        });
    });
    let ev = run(&mut r, &clock, MS(500), 10);
    assert_eq!(ev, [PlayerEvent::OutputBack]);
}

#[test]
fn a_play_asked_without_the_device_is_told_apart_from_the_one_that_found_it_missing() {
    let (mut r, clock) = held(usize::MAX);
    let asked = |r: &Rig| r.status.asked_missing.load(Relaxed);
    run(&mut r, &clock, MS(500), 10);
    assert_eq!(asked(&r), 0);
    assert!(!r.status.stream_audible.load(Relaxed));
    r.cmd(PlayerCommand::Pause);
    run(&mut r, &clock, MS(500), 2);
    assert_eq!(asked(&r), 0);
    r.cmd(PlayerCommand::Unpause { at: None });
    run(&mut r, &clock, MS(500), 2);
    assert_eq!(asked(&r), 1);
    r.stream(start(raw_le(), true), &ramp(0, 3_000), false);
    run(&mut r, &clock, MS(500), 2);
    assert_eq!(asked(&r), 1, "the next track of the queue is no new demand");
    r.cmd(PlayerCommand::Stop);
    r.stream(start(raw_le(), true), &ramp(0, 3_000), false);
    run(&mut r, &clock, MS(500), 2);
    assert_eq!(asked(&r), 2);
}

/// A player of a group whose track is to be heard 100 ms after the returned time.
fn grouped(opens: usize, frames: usize) -> (Rig, Arc<FakeClock>, Instant) {
    grouped_with(EngineConfig::default(), opens, frames)
}

fn grouped_with(cfg: EngineConfig, opens: usize, frames: usize) -> (Rig, Arc<FakeClock>, Instant) {
    let (mut r, clock) = clocked_with(cfg, MemoryOutput::new());
    r.out.with(|o| o.failing_opens = opens);
    r.stream(start(raw_le(), false), &ramp(1, frames), false);
    r.until(&PlayerEvent::DecodeComplete);
    let now = clock.monotonic();
    r.cmd(PlayerCommand::Unpause {
        at: Some(now + MS(100)),
    });
    (r, clock, now)
}

#[test]
fn a_player_of_a_group_without_its_device_joins_where_the_group_is() {
    // Tried while its stream is decoded, at the unpause, then 200 and 600 ms after it.
    let (mut r, clock, from) = grouped(3, 60_000);
    let mut ev = Vec::new();
    while r.out.samples().is_empty() {
        assert!(clock.monotonic() < from + LONG, "never back: {ev:?}");
        ev.extend(run(&mut r, &clock, MS(5), 1));
    }
    let back = clock.monotonic() - MS(5) - from;
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert!(back > MS(200), "{back:?}");
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert!(!stats(&ev).contains(&"STMn".to_owned()), "{ev:?}");
    let got = r.out.samples();
    let quiet = got.iter().take_while(|&&s| s == 0).count() / 2;
    // Where the group is once this silence is heard.
    let at = usize::try_from((back - MS(100)).as_millis()).unwrap() * 441 / 10 + quiet;
    let first = (got[quiet * 2] >> 16) - 1;
    assert!(
        first.abs_diff(i32::try_from(at).unwrap()) <= 2,
        "{first} heard where {at} was due"
    );
    let want = pcm::s16le(&ramp(1, 60_000));
    assert_eq!(
        got[quiet * 2..],
        want[want.len() - (got.len() - quiet * 2)..]
    );
}

/// What was played without the device is counted once, however often its first write fails.
#[test]
fn a_group_is_joined_where_it_is_after_openings_that_take_nothing() {
    let cfg = EngineConfig {
        reopen_ms: 20,
        ..EngineConfig::default()
    };
    // Opened 20, 60, 140 and 300 ms after the unpause.
    let (mut r, clock, from) = grouped_with(cfg, 2, 60_000);
    r.out.with(|o| o.failing_writes = 3);
    while r.out.samples().is_empty() {
        assert!(clock.monotonic() < from + LONG, "never back");
        run(&mut r, &clock, MS(5), 1);
    }
    let back = clock.monotonic() - MS(5) - from;
    assert_eq!(r.out.with(|o| (o.failing_writes, o.opens)), (0, 4));
    r.until(&PlayerEvent::PlaybackEnded);
    let got = r.out.samples();
    let quiet = got.iter().take_while(|&&s| s == 0).count() / 2;
    let at = usize::try_from((back - MS(100)).as_millis()).unwrap() * 441 / 10 + quiet;
    let first = (got[quiet * 2] >> 16) - 1;
    assert!(
        first.abs_diff(i32::try_from(at).unwrap()) <= 2,
        "{first} heard where {at} was due"
    );
}

#[test]
fn a_group_is_joined_sooner_by_the_delay_the_output_does_not_report() {
    let cfg = EngineConfig {
        output_delay_ms: 40,
        ..EngineConfig::default()
    };
    let (mut r, clock, from) = grouped_with(cfg, 3, 60_000);
    while r.out.samples().is_empty() {
        assert!(clock.monotonic() < from + LONG, "never back");
        run(&mut r, &clock, MS(5), 1);
    }
    let back = clock.monotonic() - MS(5) - from;
    r.until(&PlayerEvent::PlaybackEnded);
    let got = r.out.samples();
    let quiet = got.iter().take_while(|&&s| s == 0).count() / 2;
    // Written now, heard 40 ms later: where the group is then.
    let at = usize::try_from((back - MS(100) + MS(40)).as_millis()).unwrap() * 441 / 10 + quiet;
    let first = (got[quiet * 2] >> 16) - 1;
    assert!(
        first.abs_diff(i32::try_from(at).unwrap()) <= 2,
        "{first} heard where {at} was due"
    );
}

/// The processor rests between two blocks of a silence nobody hears.
#[test]
fn a_group_without_its_device_wakes_once_per_block() {
    let (mut r, clock, _) = grouped(usize::MAX, 44_100);
    let mut wakes = 0;
    let mut ended = false;
    while !ended {
        if let Step::Idle(wait) = r.engine.step() {
            wakes += 1;
            assert!(wakes < 100, "still not ended");
            clock.advance(wait);
        }
        ended = r.events.try_iter().any(|e| e == PlayerEvent::PlaybackEnded);
    }
    let blocks = (4_410 + 44_100) / EngineConfig::default().chunk_frames;
    // The tries of the device come on top.
    assert!(wakes <= blocks + 10, "{wakes} wakes for {blocks} blocks");
}

/// The group went on while the alarm sound was asked for: its track is caught up without a write.
#[test]
fn a_group_without_its_device_waits_between_the_steps_that_catch_up() {
    let (mut r, clock, _) = grouped(usize::MAX, 88_200);
    run(&mut r, &clock, MS(20), 10);
    r.cmd(PlayerCommand::PlayLocal(alarm(1 << 20)));
    run(&mut r, &clock, MS(20), 50);
    r.cmd(PlayerCommand::StopLocal);
    let mut busy = 0;
    let mut caught_up = 0;
    for _ in 0..200 {
        match r.engine.step() {
            Step::Idle(wait) => {
                assert!(!wait.is_zero());
                caught_up += usize::from(wait == MS(1));
                busy = 0;
                clock.advance(wait);
            }
            step => {
                busy += 1;
                assert!(busy < 2, "{step:?} without a wait before it");
            }
        }
        if caught_up > 0 && busy > 0 {
            break;
        }
    }
    assert!(caught_up > 20, "{caught_up} steps to catch up");
}

#[test]
fn a_group_runs_through_its_track_without_the_device() {
    let (mut r, clock, _) = grouped(usize::MAX, 44_100);
    let mut ev = run(&mut r, &clock, MS(20), 40);
    assert_eq!(count(&ev, |e| *e == PlayerEvent::TrackStarted), 1, "{ev:?}");
    // 100 ms of silence came first.
    assert!((650..=760).contains(&elapsed(&r)), "{}", elapsed(&r));
    assert!(r.status.output_held.load(Relaxed));
    ev.extend(run(&mut r, &clock, MS(20), 40));
    assert!(ev.contains(&PlayerEvent::PlaybackEnded), "{ev:?}");
    // LMS pauses the whole group when one member runs dry.
    assert!(!ev.contains(&PlayerEvent::StreamStarved), "{ev:?}");
    assert!(r.out.samples().is_empty());
}

/// LMS unpauses every player of a group, with no time, once a short track is streamed in full
/// while it is heard.
#[test]
fn an_untimed_unpause_during_the_track_does_not_stop_a_group_without_its_device() {
    let (mut r, clock, _) = grouped(usize::MAX, 22_050);
    let mut ev = run(&mut r, &clock, MS(20), 10);
    r.stream(start(raw_le(), true), &ramp(1, 22_050), false);
    ev.extend(run(&mut r, &clock, MS(20), 2));
    let before = elapsed(&r);
    r.cmd(PlayerCommand::Unpause { at: None });
    ev.extend(run(&mut r, &clock, MS(20), 5));
    assert!(
        (80..=120).contains(&(elapsed(&r) - before)),
        "the pace of the clock is lost: {before} then {}",
        elapsed(&r)
    );
    ev.extend(run(&mut r, &clock, MS(20), 50));
    assert_eq!(count(&ev, |e| *e == PlayerEvent::TrackStarted), 2, "{ev:?}");
    assert!(ev.contains(&PlayerEvent::PlaybackEnded), "{ev:?}");
    assert!(r.out.samples().is_empty());
}

/// Out of its group since: nobody waits for this player.
#[test]
fn a_track_unpaused_with_no_time_after_a_pause_waits_for_the_device() {
    let (mut r, clock, _) = grouped(usize::MAX, 44_100);
    run(&mut r, &clock, MS(20), 20);
    r.cmd(PlayerCommand::Pause);
    r.cmd(PlayerCommand::Unpause { at: None });
    run(&mut r, &clock, MS(20), 1);
    let before = elapsed(&r);
    let ev = run(&mut r, &clock, MS(20), 100);
    assert_eq!(elapsed(&r), before);
    assert!(!ev.contains(&PlayerEvent::PlaybackEnded), "{ev:?}");
}

fn alarm(level: i32) -> LocalSound {
    LocalSound {
        rate: 44_100,
        channels: 2,
        samples: vec![level; 2_000].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    }
}

#[test]
fn an_alarm_sound_waits_for_the_device_and_is_heard_when_it_is_back() {
    let (mut r, clock) = held(4);
    let level = 0x1234 << 16;
    r.cmd(PlayerCommand::PlayLocal(alarm(level)));
    let ev = run(&mut r, &clock, MS(500), 40);
    assert_eq!(count(&ev, |e| *e == PlayerEvent::OutputBack), 1, "{ev:?}");
    let got = r.out.samples();
    assert!(got.len() > 2_000 && got.iter().all(|&s| s == level));
    r.cmd(PlayerCommand::StopLocal);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples()[got.len()..], pcm::s16le(&ramp(0, 20_000)));
}
