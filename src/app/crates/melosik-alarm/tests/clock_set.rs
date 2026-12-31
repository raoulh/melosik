//! A clock that someone, the network or a command sets around an alarm: what the screen announces
//! rings, once too many rather than never.

// Clippy's in-tests exemption does not reach the helpers of an integration test.
#![allow(clippy::unwrap_used)]

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{AlarmAction, AlarmConfig, AlarmInput, LocalAlarm, Saved, Scheduler as Device};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::NoSubscriber;
use tracing::{Dispatch, Event, Metadata, Subscriber};

use AlarmAction::{PlayLocal, Ringing, StopLocal};
use AlarmInput::{Boot, ClockSet, Player, Server, ServerStop, Snooze, Stop, Tick};

mod bench;
use bench::Scheduler;

const SEC: Duration = Duration::from_secs(1);
const MIN: Duration = Duration::from_secs(60);
const WINDOW: Duration = Duration::from_secs(10 * 60);
const SNOOZE: Duration = Duration::from_secs(9 * 60);
const RING: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(86_400);
/// Wednesday 2026-12-16 00:00 UTC.
const MIDNIGHT: u64 = 1_797_379_200;

const BY_HAND: AlarmInput = ClockSet { by_hand: true };
const BY_NETWORK: AlarmInput = ClockSet { by_hand: false };

fn at(h: u64, m: u64, s: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(MIDNIGHT + h * 3600 + m * 60 + s)
}

fn unix(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
}

fn alarm(h: u32, m: u32) -> LocalAlarm {
    LocalAlarm {
        id: format!("{h}:{m}"),
        time_s: h * 3600 + m * 60,
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: Some(70),
        url: None,
        station: None,
        shuffle: None,
    }
}

/// With a single subscriber registered, tracing lets the first thread to reach a log line decide
/// for all, and one without a subscriber would silence it in a capture. Two unused ones,
/// registered before anything logs, prevent that.
fn let_each_thread_listen() {
    static UNUSED: OnceLock<[Dispatch; 2]> = OnceLock::new();
    let unused = |_| Dispatch::new(NoSubscriber::default());
    UNUSED.get_or_init(|| std::array::from_fn(unused));
}

fn load(saved: Saved, connected: bool, now: SystemTime) -> Scheduler {
    let_each_thread_listen();
    let cfg = AlarmConfig {
        fallback_delay: 30 * SEC,
        catch_up_max: WINDOW,
        snooze: SNOOZE,
        ring_max: RING,
        volume: 50,
    };
    let mut s = Scheduler::new(saved, cfg, TimeZone::UTC);
    s.on_input(Server { connected }, now);
    s.on_input(Boot, now);
    s
}

/// Without a server, so that the local sound starts with the ring.
fn booted(alarms: Vec<LocalAlarm>, now: SystemTime) -> Scheduler {
    let saved = Saved {
        alarms,
        ..Saved::default()
    };
    load(saved, false, now)
}

/// The 7:00 alarm has rung with the local sound, and still rings at 7:01.
fn ringing(alarm: LocalAlarm) -> Scheduler {
    let mut s = booted(vec![alarm], at(6, 59, 0));
    let out = s.on_input(Tick, at(7, 0, 0));
    assert!(out.contains(&Ringing(true)) && out.contains(&PlayLocal { volume: 70 }));
    s.on_input(Tick, at(7, 1, 0));
    s
}

fn answered() -> Scheduler {
    let mut s = ringing(alarm(7, 0));
    s.on_input(Stop, at(7, 1, 0));
    s
}

/// Ticks every `step` until a ring starts, within `max` of `from`.
fn next_ring(
    s: &mut Scheduler,
    from: SystemTime,
    max: Duration,
    step: Duration,
) -> Option<SystemTime> {
    let mut now = from;
    while now < from + max {
        now += step;
        if s.on_input(Tick, now).contains(&Ringing(true)) {
            return Some(now);
        }
    }
    None
}

/// Ticks every second until the ring ends, within two hours of `from`.
fn end_of_ring(s: &mut Scheduler, from: SystemTime) -> SystemTime {
    let mut now = from;
    while s.is_ringing() {
        now += SEC;
        assert!(now < from + 2 * RING);
        s.on_input(Tick, now);
    }
    now
}

#[test]
fn an_alarm_rung_by_the_buttons_of_the_screen_rings_again_at_its_time() {
    let mut now = at(6, 55, 0);
    let mut s = booted(vec![alarm(7, 0)], now);
    for _ in 0..5 {
        now += MIN;
        s.jump(BY_HAND, now);
        s.on_input(Tick, now + SEC);
    }
    assert!(s.is_ringing());
    s.on_input(Stop, now + SEC);
    for _ in 0..5 {
        now -= MIN;
        s.on_input(BY_HAND, now);
        s.on_input(Tick, now + SEC);
    }
    assert_eq!(now, at(6, 55, 0));
    assert_eq!(s.saved().last_fired, None);
    assert_eq!(s.next_deadline(now), Some(at(7, 0, 0)));
    let mut restarted = load(s.saved(), false, now);
    for s in [&mut s, &mut restarted] {
        assert_eq!(next_ring(s, now, RING, SEC), Some(at(7, 0, 0)));
    }
}

#[test]
fn a_clock_set_by_hand_after_the_ring_keeps_it_answered() {
    let mut s = answered();
    s.on_input(BY_HAND, at(7, 0, 0));
    assert_eq!(s.saved().last_fired, Some(unix(at(7, 0, 0))));
    assert_eq!(next_ring(&mut s, at(7, 0, 0), RING, SEC), None);
}

#[test]
fn a_clock_set_back_otherwise_past_the_window_leaves_the_alarm_ring() {
    for input in [Tick, BY_NETWORK] {
        let back = at(7, 0, 0) - WINDOW - SEC;
        let mut s = answered();
        s.on_input(input, back);
        assert_eq!(s.saved().last_fired, None);
        assert_eq!(s.next_deadline(back), Some(at(7, 0, 0)));
        assert_eq!(next_ring(&mut s, back, RING, SEC), Some(at(7, 0, 0)));
    }
}

#[test]
fn a_small_correction_of_the_clock_does_not_ring_an_answered_alarm_again() {
    for input in [Tick, BY_NETWORK] {
        for back in [at(7, 1, 0) - WINDOW, at(6, 59, 59)] {
            let mut s = answered();
            s.on_input(input.clone(), back);
            assert_eq!(s.next_deadline(back), Some(at(7, 0, 0) + DAY));
            assert_eq!(next_ring(&mut s, back, RING, SEC), None);
        }
    }
}

#[test]
fn an_answered_alarm_stays_so_when_the_clock_that_lost_the_time_gets_it_back() {
    let mut s = answered();
    s.on_input(Tick, at(5, 0, 0));
    assert_eq!(s.next_deadline(at(5, 0, 0)), Some(at(7, 0, 0)));
    s.jump(BY_NETWORK, at(7, 5, 0));
    assert_eq!(next_ring(&mut s, at(7, 5, 0), RING, SEC), None);
}

#[test]
fn what_is_announced_after_a_clock_set_is_what_rings() {
    let other = LocalAlarm {
        repeat: false,
        ..alarm(20, 0)
    };
    for input in [Tick, BY_NETWORK, BY_HAND] {
        for minutes in [1, 2, 6, 10, 11, 12, 20, 59, 600] {
            let mut s = booted(vec![alarm(7, 0), other.clone()], at(6, 59, 0));
            s.on_input(Tick, at(7, 0, 0));
            s.on_input(Stop, at(7, 1, 0));
            let mut now = at(7, 1, 0) - minutes * MIN;
            s.on_input(input.clone(), now);
            for _ in 0..3 {
                let announced = s.next_deadline(now);
                let rung = next_ring(&mut s, now, 2 * DAY, MIN);
                assert_eq!(announced, rung, "{input:?} {minutes}");
                now = rung.unwrap();
                s.on_input(Stop, now);
            }
        }
    }
}

#[test]
fn a_clock_set_back_during_a_ring_does_not_start_it_again() {
    for repeat in [true, false] {
        let mut s = ringing(LocalAlarm {
            repeat,
            ..alarm(7, 0)
        });
        let mut now = at(6, 58, 0);
        let mut out = s.on_input(BY_HAND, now);
        while now < at(7, 20, 0) {
            now += SEC;
            out.extend(s.on_input(Tick, now));
        }
        let again = |a: &&AlarmAction| matches!(a, Ringing(_) | PlayLocal { .. } | StopLocal);
        assert_eq!(out.iter().find(again), None);
        assert!(s.is_ringing());
        s.on_input(Stop, now);
        assert_eq!(s.next_deadline(now), repeat.then(|| at(7, 0, 0) + DAY));
    }
}

#[test]
fn an_alarm_rung_once_rings_again_once_when_the_clock_is_set_back_by_hand() {
    let mut s = ringing(LocalAlarm {
        repeat: false,
        ..alarm(7, 0)
    });
    s.on_input(Stop, at(7, 1, 0));
    s.on_input(BY_HAND, at(6, 55, 0));
    assert_eq!(s.next_deadline(at(6, 55, 0)), Some(at(7, 0, 0)));
    assert_eq!(
        next_ring(&mut s, at(6, 55, 0), RING, SEC),
        Some(at(7, 0, 0))
    );
    s.on_input(Stop, at(7, 1, 0));
    assert_eq!(s.next_deadline(at(7, 1, 0)), None);
}

#[test]
fn a_ring_stopped_after_a_restart_with_the_clock_set_back_rings_at_its_time() {
    let mut s = ringing(alarm(7, 0));
    s.on_input(BY_HAND, at(6, 30, 0));
    let now = at(6, 31, 0);
    let mut s = load(s.saved(), false, now);
    assert!(s.is_ringing());
    s.on_input(Stop, now);
    assert_eq!(s.next_deadline(now), Some(at(7, 0, 0)));
    assert_eq!(next_ring(&mut s, now, RING, SEC), Some(at(7, 0, 0)));
}

#[test]
fn a_ring_lasts_no_longer_when_the_clock_is_set_back() {
    let set = at(5, 0, 0);
    for stream in [false, true] {
        let mut s = ringing(alarm(7, 0));
        if stream {
            s.on_input(Server { connected: true }, at(7, 1, 0));
            s.on_input(Player { playing: true }, at(7, 1, 0));
        }
        s.on_input(Tick, set);
        let restart = set + 5 * MIN;
        let mut restarted = load(s.saved(), false, restart);
        assert!(restarted.is_ringing(), "stream: {stream}");
        // It had rung for a minute.
        let end = set + RING - MIN;
        assert_eq!(end_of_ring(&mut restarted, restart), end);
        assert_eq!(end_of_ring(&mut s, set), end, "stream: {stream}");
    }
}

#[test]
fn a_ring_lasts_its_whole_length_when_the_clock_goes_back_and_comes_back() {
    for input in [Tick, BY_NETWORK, BY_HAND] {
        for hours in [1, 2] {
            let mut s = ringing(alarm(7, 0));
            let back = at(7 - hours, 1, 0);
            s.jump(input.clone(), back);
            for second in 1..=5 * 60 {
                s.on_input(Tick, back + second * SEC);
            }
            let now = at(7, 6, 0);
            let out = s.jump(input.clone(), now);
            assert!(s.is_ringing() && !out.contains(&Ringing(true)));
            let mut restarted = load(s.saved(), false, now);
            for s in [&mut s, &mut restarted] {
                assert!(s.is_ringing(), "{input:?} {hours}");
                assert_eq!(end_of_ring(s, now), at(8, 0, 0), "{input:?} {hours}");
            }
        }
    }
}

#[test]
fn a_clock_set_forward_does_not_end_a_ring() {
    for input in [Tick, BY_NETWORK, BY_HAND] {
        for hours in [1, 5] {
            let mut s = ringing(alarm(7, 0));
            let now = at(7 + hours, 1, 0);
            s.jump(input.clone(), now);
            let mut restarted = load(s.saved(), false, now);
            for s in [&mut s, &mut restarted] {
                assert!(s.is_ringing(), "{input:?} {hours}");
                let end = now + RING - MIN;
                assert_eq!(end_of_ring(s, now), end, "{input:?} {hours}");
            }
        }
    }
}

#[test]
fn an_early_ring_lasts_its_whole_length_from_the_real_time_of_the_alarm() {
    let mut s = booted(vec![alarm(7, 0)], at(6, 0, 0));
    assert!(s.jump(BY_HAND, at(7, 0, 0)).contains(&Ringing(true)));
    let back = at(6, 1, 0);
    let mut out = s.jump(BY_HAND, back);
    for second in 1..=59 * 60 {
        out.extend(s.on_input(Tick, back + second * SEC));
    }
    let again = |a: &&AlarmAction| matches!(a, Ringing(_) | PlayLocal { .. } | StopLocal);
    assert_eq!(out.iter().find(again), None);
    let now = at(7, 0, 0);
    let mut restarted = load(s.saved(), false, now);
    for s in [&mut s, &mut restarted] {
        assert_eq!(end_of_ring(s, now), at(8, 0, 0));
    }
}

#[test]
fn a_radio_on_before_the_ring_is_not_its_stream_after_a_clock_set_back() {
    for (set, answers) in [(at(6, 58, 0), false), (at(6, 59, 50), true)] {
        let saved = Saved {
            alarms: vec![alarm(7, 0)],
            ..Saved::default()
        };
        let mut s = load(saved, true, at(7, 30, 0));
        s.on_input(Player { playing: true }, at(7, 30, 0));
        s.jump(BY_HAND, set);
        assert!(s.on_input(Tick, at(7, 0, 0)).contains(&Ringing(true)));
        s.on_input(ServerStop, at(7, 0, 5));
        assert_eq!(s.is_ringing(), !answers);
    }
}

#[test]
fn a_snooze_lasts_no_longer_when_the_clock_is_set_back() {
    let set = at(5, 0, 0);
    let mut s = ringing(alarm(7, 0));
    s.on_input(Snooze, at(7, 1, 0));
    s.on_input(Tick, set);
    assert_eq!(s.next_deadline(set), Some(set + SNOOZE));
    let mut restarted = load(s.saved(), false, set + SEC);
    for s in [&mut s, &mut restarted] {
        assert_eq!(next_ring(s, set + SEC, RING, SEC), Some(set + SNOOZE));
    }
}

#[test]
fn a_snooze_read_from_the_file_rings_when_the_clock_goes_back_and_comes_back() {
    let mut s = ringing(alarm(7, 0));
    s.on_input(Snooze, at(7, 1, 0));
    let mut s = load(s.saved(), false, at(7, 2, 0));
    s.jump(Tick, at(5, 2, 0));
    assert!(s.is_snoozed());
    assert!(s.jump(Tick, at(7, 2, 0)).contains(&Ringing(true)));
}

#[test]
fn a_clock_set_forward_does_not_move_the_end_of_a_snooze() {
    let mut s = ringing(alarm(7, 0));
    s.on_input(Snooze, at(7, 1, 0));
    s.jump(BY_HAND, at(7, 5, 0));
    let end = at(7, 1, 0) + SNOOZE;
    assert_eq!(next_ring(&mut s, at(7, 5, 0), RING, SEC), Some(end));
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<String>>>);

struct Text(String);

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0 += &format!("{field}={value:?} ");
    }
}

impl Subscriber for Capture {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut text = Text(String::new());
        event.record(&mut text);
        self.0.lock().unwrap().push(text.0);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

/// The log lines about an occurrence jumped over, for a clock that goes from 6:55 to `to`.
fn jumped_over(alarms: Vec<LocalAlarm>, to: SystemTime) -> Vec<String> {
    let mut s = booted(alarms, at(6, 55, 0));
    let mut lines = logged(|| {
        s.jump(BY_NETWORK, to);
        s.on_input(Tick, to + SEC);
    });
    lines.retain(|l| l.contains("jumped over"));
    lines
}

fn logged(f: impl FnOnce()) -> Vec<String> {
    let_each_thread_listen();
    let log = Capture::default();
    tracing::subscriber::with_default(log.clone(), f);
    std::mem::take(&mut *log.0.lock().unwrap())
}

#[test]
fn a_log_line_first_reached_by_a_thread_that_does_not_listen_is_not_missed() {
    let line = || tracing::warn!("reached by all");
    let lines = logged(|| {
        std::thread::spawn(line).join().unwrap();
        line();
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
}

#[test]
fn an_alarm_the_clock_jumped_over_leaves_one_line_in_the_log() {
    let both = || vec![alarm(7, 0), alarm(7, 30)];
    let lines = jumped_over(both(), at(8, 0, 0));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("7:0"), "{lines:?}");
    // The first one is still in the window: it rings.
    assert_eq!(jumped_over(both(), at(7, 9, 0)), [""; 0]);
    let off = LocalAlarm {
        enabled: false,
        ..alarm(7, 0)
    };
    assert_eq!(jumped_over(vec![off], at(8, 0, 0)), [""; 0]);
}

/// The change of the clock is seen by the periodic check before the app is told that it was set.
#[test]
fn an_alarm_due_just_before_a_clock_set_back_rings_when_the_check_comes_first() {
    for (checked, told) in [(0, 0), (1, 1), (0, 5)] {
        let mut s = booted(vec![alarm(6, 55), alarm(7, 0)], at(6, 54, 0));
        for due in [at(6, 55, 0), at(7, 0, 0)] {
            assert!(s.on_input(Tick, due).contains(&Ringing(true)));
            s.on_input(Stop, due + SEC);
        }
        s.on_input(Tick, at(7, 1, 0));
        s.jump(Tick, at(6, 55, checked));
        for t in checked + 1..=told {
            assert!(!s.on_input(Tick, at(6, 55, t)).contains(&Ringing(true)));
        }
        let out = s.jump(BY_HAND, at(6, 55, told));
        assert!(out.contains(&Ringing(true)), "{checked}, {told}");
        s.on_input(Stop, at(6, 55, 10));
        let again = next_ring(&mut s, at(6, 55, 10), 10 * MIN, SEC);
        assert_eq!(again, Some(at(7, 0, 0)));
    }
}
