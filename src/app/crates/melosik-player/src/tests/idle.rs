use std::time::{Duration, SystemTime};

use melosik_testkit::clock::FakeClock;

use super::*;

fn idle_rig(close_idle: Option<Duration>) -> (Rig, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new(SystemTime::UNIX_EPOCH));
    let cfg = EngineConfig {
        close_idle,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.engine = r.engine.with_clock(clock.clone());
    (r, clock)
}

fn closes(r: &Rig) -> usize {
    r.out.with(|o| o.closes)
}

/// Steps after `secs` more seconds, returning how long the engine then means to wait.
fn after(r: &mut Rig, clock: &FakeClock, secs: u64) -> Duration {
    clock.advance(Duration::from_secs(secs));
    match r.engine.step() {
        Step::Idle(d) => d,
        Step::Wrote(n) => panic!("wrote {n} samples while idle"),
    }
}

#[test]
fn the_output_closes_after_the_idle_time_once_playback_ends_and_reopens_for_the_next() {
    let (mut r, clock) = idle_rig(Some(Duration::from_secs(10)));
    r.stream(start(raw_le(), true), RAW, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert!(after(&mut r, &clock, 0) <= Duration::from_secs(10));
    let left = after(&mut r, &clock, 9);
    assert!(left <= Duration::from_secs(1), "waits {left:?}");
    assert_eq!(closes(&r), 0);
    after(&mut r, &clock, 1);
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 1));
    after(&mut r, &clock, 3600);
    assert_eq!(closes(&r), 1, "closed once");
    r.stream(start(raw_le(), true), RAW, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| o.opens), 2);
    let mut want = pcm::s16le(RAW);
    want.extend(pcm::s16le(RAW));
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_paused_output_closes_and_resumes_where_it_stopped() {
    let (mut r, clock) = idle_rig(Some(Duration::from_secs(5)));
    let bytes = long(4);
    let mut p = r.stream(start(raw_le(), true), &bytes[..RAW.len()], true);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Pause);
    after(&mut r, &clock, 0);
    after(&mut r, &clock, 4);
    assert_eq!(closes(&r), 0);
    after(&mut r, &clock, 1);
    assert_eq!(closes(&r), 1);
    if let Some(p) = p.as_mut() {
        p.write_all(&bytes[RAW.len()..]).unwrap();
    }
    drop(p);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| o.opens), 2);
    assert_eq!(r.out.samples(), pcm::s16le(&bytes));
}

#[test]
fn playing_resets_the_idle_time() {
    let (mut r, clock) = idle_rig(Some(Duration::from_secs(5)));
    let mut p = r.stream(start(raw_le(), true), RAW, true);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Pause);
    after(&mut r, &clock, 0);
    after(&mut r, &clock, 4);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.engine.step();
    r.cmd(PlayerCommand::Pause);
    after(&mut r, &clock, 0);
    after(&mut r, &clock, 4);
    assert_eq!(closes(&r), 0, "the idle time restarts at each pause");
    after(&mut r, &clock, 1);
    assert_eq!(closes(&r), 1);
    drop(p.take());
}

#[test]
fn without_an_idle_time_or_with_zero_the_output_stays_open() {
    for close_idle in [None, Some(Duration::ZERO)] {
        let (mut r, clock) = idle_rig(close_idle);
        r.stream(start(raw_le(), true), RAW, false);
        r.until(&PlayerEvent::PlaybackEnded);
        let wait = after(&mut r, &clock, 365 * 24 * 3600);
        assert_eq!(closes(&r), 0, "{close_idle:?}");
        assert!(wait > Duration::ZERO);
    }
}
