use std::time::{Duration, SystemTime};

use melosik_core::LocalSound;
use melosik_hal::audio::OutputFormat;
use melosik_testkit::clock::FakeClock;

use super::*;

const IDLE: Duration = Duration::from_secs(10);

fn rig_at(cfg: EngineConfig, out: MemoryOutput) -> (Rig, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new(SystemTime::UNIX_EPOCH));
    let mut r = rig(cfg, out);
    r.engine = r.engine.with_clock(clock.clone());
    (r, clock)
}

fn idle_rig() -> (Rig, Arc<FakeClock>) {
    let cfg = EngineConfig {
        close_idle: Some(IDLE),
        ..EngineConfig::default()
    };
    rig_at(cfg, MemoryOutput::new())
}

fn closes(r: &Rig) -> usize {
    r.out.with(|o| o.closes)
}

fn opens(r: &Rig) -> usize {
    r.out.with(|o| o.opens)
}

fn later(r: &mut Rig, clock: &FakeClock, ms: u64) -> Duration {
    clock.advance(Duration::from_millis(ms));
    match r.engine.step() {
        Step::Idle(d) => d,
        Step::Wrote(n) => panic!("wrote {n} samples while idle"),
    }
}

fn ring(rate: u32, frames: usize) -> LocalSound {
    LocalSound {
        rate,
        channels: 1,
        samples: vec![0x1000 << 16; frames].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    }
}

fn played_out(r: &mut Rig) {
    r.stream(start(raw_le(), true), RAW, false);
    r.until(&PlayerEvent::PlaybackEnded);
}

#[test]
fn the_output_stays_open_a_millisecond_short_of_the_idle_time_and_closes_on_it() {
    let (mut r, clock) = idle_rig();
    played_out(&mut r);
    later(&mut r, &clock, 0);
    let wait = later(&mut r, &clock, 9_999);
    assert_eq!(closes(&r), 0);
    assert!(wait <= Duration::from_millis(1), "{wait:?}");
    later(&mut r, &clock, 1);
    assert_eq!(closes(&r), 1);
}

#[test]
fn the_wait_it_announces_never_runs_past_the_close() {
    let (mut r, clock) = idle_rig();
    played_out(&mut r);
    let mut left = IDLE;
    for ms in [0, 3_000, 2_500, 4_000, 500] {
        let wait = later(&mut r, &clock, ms);
        left = left.saturating_sub(Duration::from_millis(ms));
        if !left.is_zero() {
            assert!(wait <= left, "{wait:?} with {left:?} to go");
        }
    }
    assert_eq!(closes(&r), 1);
}

#[test]
fn time_spent_playing_does_not_count_as_idle_time() {
    let (mut r, clock) = idle_rig();
    r.stream(start(raw_le(), true), RAW, false);
    let mut ended = false;
    for _ in 0..10_000 {
        clock.advance(Duration::from_secs(100));
        r.engine.step();
        if r.events.try_iter().any(|e| e == PlayerEvent::PlaybackEnded) {
            ended = true;
            break;
        }
        assert_eq!(closes(&r), 0, "closed while playing");
    }
    assert!(ended);
    assert_eq!(closes(&r), 0, "the idle time starts when playback ends");
    later(&mut r, &clock, 9_000);
    assert_eq!(closes(&r), 0);
    later(&mut r, &clock, 1_000);
    assert_eq!(closes(&r), 1);
}

#[test]
fn many_pauses_that_each_resume_before_the_idle_time_never_close_the_output() {
    let (mut r, clock) = idle_rig();
    let bytes = long(40);
    let mut p = r.stream(start(raw_le(), true), &bytes[..RAW.len()], true);
    r.until(&PlayerEvent::TrackStarted);
    for _ in 0..5 {
        r.cmd(PlayerCommand::Pause);
        later(&mut r, &clock, 0);
        later(&mut r, &clock, 9_000);
        r.cmd(PlayerCommand::Unpause { at: None });
        r.engine.step();
    }
    assert_eq!(closes(&r), 0, "45 s of pauses, none of 10 s");
    assert_eq!(opens(&r), 1);
    drop(p.take());
}

#[test]
fn a_stop_closes_the_output_at_once_and_it_does_not_close_a_second_time() {
    let (mut r, clock) = idle_rig();
    played_out(&mut r);
    r.cmd(PlayerCommand::Stop);
    assert_eq!(closes(&r), 1);
    later(&mut r, &clock, 0);
    later(&mut r, &clock, 3_600_000);
    assert_eq!(closes(&r), 1, "nothing left open to close");
    assert_eq!(opens(&r), 1);
}

#[test]
fn a_flush_while_the_output_is_closed_does_not_reopen_it() {
    let (mut r, clock) = idle_rig();
    played_out(&mut r);
    later(&mut r, &clock, 0);
    later(&mut r, &clock, 10_000);
    assert_eq!(closes(&r), 1);
    r.cmd(PlayerCommand::Flush);
    later(&mut r, &clock, 60_000);
    assert_eq!((opens(&r), closes(&r)), (1, 1));
}

#[test]
fn a_closed_output_reopens_for_the_alarm_sound_and_stays_open_while_it_rings() {
    let (mut r, clock) = idle_rig();
    played_out(&mut r);
    later(&mut r, &clock, 0);
    later(&mut r, &clock, 10_000);
    assert_eq!((opens(&r), closes(&r)), (1, 1));
    let before = r.out.samples().len();
    r.cmd(PlayerCommand::PlayLocal(ring(22_050, 500)));
    r.engine.step();
    assert_eq!(opens(&r), 2);
    assert_eq!(
        r.out.with(|o| o.format),
        Some(OutputFormat {
            rate: 22_050,
            channels: 1
        })
    );
    assert!(
        r.out.samples().len() > before,
        "the sound reaches the device"
    );
    for _ in 0..20 {
        clock.advance(Duration::from_secs(60));
        r.engine.step();
    }
    assert_eq!(closes(&r), 1, "a ringing alarm is not idle");
    r.cmd(PlayerCommand::StopLocal);
    later(&mut r, &clock, 0);
    assert_eq!(
        closes(&r),
        2,
        "the alarm's format is dropped with the sound"
    );
    later(&mut r, &clock, 60_000);
    assert_eq!(closes(&r), 2, "a closed output is not closed again");
}

#[test]
fn a_closed_output_reopens_at_the_converted_rate_for_the_next_track() {
    let mut out = MemoryOutput::new();
    out.rates = vec![48_000];
    let cfg = EngineConfig {
        close_idle: Some(IDLE),
        rates: vec![48_000],
        ..EngineConfig::default()
    };
    let (mut r, clock) = rig_at(cfg, out);
    played_out(&mut r);
    assert_eq!(r.out.with(|o| o.format.map(|f| f.rate)), Some(48_000));
    later(&mut r, &clock, 0);
    later(&mut r, &clock, 10_000);
    assert_eq!(closes(&r), 1);
    let before = r.out.samples().len();
    played_out(&mut r);
    assert_eq!(opens(&r), 2);
    assert_eq!(r.out.with(|o| o.format.map(|f| f.rate)), Some(48_000));
    let frames = (r.out.samples().len() - before) / 2;
    let want = (RAW.len() as u64 / 4 * 48_000).div_ceil(44_100) as usize;
    assert!(frames.abs_diff(want) <= 1, "{frames} frames, not {want}");
}

#[test]
fn a_zero_idle_time_never_closes_whatever_the_player_does() {
    let cfg = EngineConfig {
        close_idle: Some(Duration::ZERO),
        ..EngineConfig::default()
    };
    let (mut r, clock) = rig_at(cfg, MemoryOutput::new());
    played_out(&mut r);
    r.cmd(PlayerCommand::PlayLocal(ring(22_050, 500)));
    r.engine.step();
    r.cmd(PlayerCommand::StopLocal);
    later(&mut r, &clock, 0);
    let settled = closes(&r);
    for _ in 0..5 {
        later(&mut r, &clock, 1_000_000);
    }
    r.cmd(PlayerCommand::Flush);
    later(&mut r, &clock, 1_000_000);
    assert_eq!(closes(&r), settled);
}
