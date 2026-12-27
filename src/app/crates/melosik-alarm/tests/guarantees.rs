//! Guarantees of the scheduler through its public interface only.

use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{AlarmAction, AlarmConfig, AlarmInput, LocalAlarm, Saved, Scheduler as Device};
use melosik_core::{AlarmSpec, LmsAlarm};

use AlarmAction::{Persist, PlayLocal, Ringing, StopLocal};
use AlarmInput::{Boot, Player, Server, Snooze, Stop, Synced, Tick};

mod bench;
use bench::Scheduler;

const MIN: Duration = Duration::from_secs(60);
const DELAY: Duration = Duration::from_secs(30);
/// Wednesday 2026-12-16 00:00 UTC.
const MIDNIGHT: u64 = 1_797_379_200;

fn at(h: u64, m: u64, s: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(MIDNIGHT + h * 3600 + m * 60 + s)
}

fn cfg() -> AlarmConfig {
    AlarmConfig {
        fallback_delay: DELAY,
        catch_up_max: 10 * MIN,
        snooze: 9 * MIN,
        ring_max: 60 * MIN,
        volume: 50,
    }
}

fn alarm(id: &str, h: u32, m: u32, volume: u8) -> LocalAlarm {
    LocalAlarm {
        id: id.into(),
        time_s: h * 3600 + m * 60,
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: Some(volume),
        url: None,
        station: None,
        shuffle: None,
    }
}

fn scheduler(alarms: Vec<LocalAlarm>) -> Scheduler {
    Scheduler::new(
        Saved {
            alarms,
            ..Saved::default()
        },
        cfg(),
        TimeZone::UTC,
    )
}

fn plays(out: &[AlarmAction]) -> Vec<u8> {
    out.iter()
        .filter_map(|a| match a {
            PlayLocal { volume } => Some(*volume),
            _ => None,
        })
        .collect()
}

#[test]
fn the_latest_missed_occurrence_is_the_one_that_rings() {
    let mut s = scheduler(vec![alarm("early", 6, 52, 20), alarm("late", 6, 56, 80)]);
    let now = at(7, 0, 0);
    let mut out = s.on_input(Server { connected: false }, now);
    out.extend(s.on_input(Boot, now));
    out.extend(s.on_input(Tick, now + DELAY));
    assert_eq!(plays(&out), vec![80]);
}

#[test]
fn a_clock_set_back_does_not_hide_an_alarm() {
    let mut s = scheduler(vec![alarm("a", 7, 0, 60)]);
    s.on_input(Server { connected: true }, at(8, 0, 0));
    s.on_input(Boot, at(8, 0, 0));
    s.on_input(Tick, at(8, 0, 1));
    let out = s.on_input(Tick, at(7, 0, 0));
    assert!(out.contains(&Ringing(true)), "{out:?}");
}

#[test]
fn server_days_outside_the_week_are_dropped() {
    let lms = LmsAlarm {
        id: "x".into(),
        station: None,
        spec: AlarmSpec {
            time: Duration::from_secs(3600),
            days: vec![0, 6, 7, 8, 255],
            enabled: true,
            repeat: true,
            volume: None,
            url: None,
            shuffle: None,
            picked: None,
        },
    };
    assert_eq!(LocalAlarm::from(&lms).days, vec![0, 6]);
}

#[test]
fn the_local_sound_starts_exactly_at_the_fallback_delay() {
    let mut s = scheduler(vec![alarm("a", 7, 0, 60)]);
    s.on_input(Server { connected: true }, at(6, 59, 0));
    s.on_input(Boot, at(6, 59, 0));
    let due = at(7, 0, 0);
    assert!(s.on_input(Tick, due).contains(&Ringing(true)));
    assert_eq!(s.on_input(Tick, due + DELAY - Duration::from_secs(1)), []);
    assert_eq!(plays(&s.on_input(Tick, due + DELAY)), vec![60]);
}

#[test]
fn the_ring_ends_exactly_at_the_maximum_duration() {
    let mut s = scheduler(vec![alarm("a", 7, 0, 60)]);
    s.on_input(Server { connected: true }, at(6, 59, 0));
    s.on_input(Boot, at(6, 59, 0));
    let due = at(7, 0, 0);
    s.on_input(Tick, due);
    s.on_input(Tick, due + DELAY);
    let end = due + cfg().ring_max;
    assert!(s.on_input(Tick, end - Duration::from_secs(1)).is_empty());
    assert!(s.is_ringing());
    let out = s.on_input(Tick, end);
    assert_eq!(out, [StopLocal, Ringing(false), Persist]);
}

/// Deterministic xorshift: the same seed always plays the same session.
struct Rng(u64);

impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn random_alarms(rng: &mut Rng) -> Vec<LocalAlarm> {
    (0..rng.next(4))
        .map(|i| {
            let mut a = alarm(&format!("a{i}"), 6, 0, 10 + 30 * rng.next(3) as u8);
            a.time_s = 6 * 3600 + 60 * rng.next(120) as u32;
            a.enabled = rng.next(3) != 0;
            a
        })
        .collect()
}

#[test]
fn random_sessions_never_double_the_sound_or_ring_a_disabled_alarm() {
    let mut rang = 0;
    let mut covered = 0;
    for seed in 1..=40u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut now = at(5, 0, 0);
        let mut s = scheduler(random_alarms(&mut rng));
        let mut local = false;
        let mut ringing = false;
        s.on_input(Server { connected: true }, now);
        s.on_input(Boot, now);
        for step in 0..600 {
            now += Duration::from_secs(1 + rng.next(90));
            let none_enabled = !s.alarms().iter().any(|a| a.enabled);
            let input = match rng.next(12) {
                0 => Player {
                    playing: rng.next(2) == 0,
                },
                1 => Server {
                    connected: rng.next(4) != 0,
                },
                2 => Snooze,
                3 => Stop,
                4 => Synced(random_alarms(&mut rng)),
                _ => Tick,
            };
            let out = s.on_input(input.clone(), now);
            let ctx = format!("seed {seed} step {step} {input:?} -> {out:?}");
            for a in &out {
                match a {
                    PlayLocal { volume } => {
                        assert!(!local, "double sound: {ctx}");
                        assert!(*volume <= 100, "{ctx}");
                        assert!(!matches!(input, Player { playing: true }), "{ctx}");
                        local = true;
                        covered += 1;
                    }
                    StopLocal => {
                        assert!(local, "stop without sound: {ctx}");
                        local = false;
                    }
                    Ringing(on) => {
                        assert_ne!(*on, ringing, "repeated ringing state: {ctx}");
                        ringing = *on;
                        rang += usize::from(*on);
                        if *on && none_enabled && !matches!(input, Synced(_)) {
                            panic!("a disabled alarm rang: {ctx}");
                        }
                    }
                    _ => {}
                }
            }
            assert_eq!(ringing, s.is_ringing(), "{ctx}");
            assert!(ringing || !local, "sound without a ring: {ctx}");
        }
    }
    assert!(
        rang > 40 && covered > 20,
        "{rang} rings, {covered} local sounds"
    );
}
