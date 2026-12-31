//! A one-shot alarm rung by a clock that was ahead rings again at its real time, and a ring uses
//! up every one-shot alarm whose time it covers.

// Clippy's in-tests exemption does not reach the helpers of an integration test.
#![allow(clippy::unwrap_used)]

use std::cell::Cell;
use std::sync::Once;
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    AlarmAction, AlarmConfig, AlarmInput, LocalAlarm, Saved, Scheduler as Device, TurnOff,
};
use melosik_core::{ServerAlarm, ServerAlarmState};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

use AlarmInput::{Boot, ClockSet, Server, Snooze, Stop, Synced, Tick, TurnedOff};

mod bench;
use bench::Scheduler;

const SEC: Duration = Duration::from_secs(1);
const MIN: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);
const DAY: Duration = Duration::from_secs(86_400);
/// Wednesday 2026-12-16 07:00 UTC.
const DUE: u64 = 1_797_379_200 + 7 * 3600;
const BY_NETWORK: AlarmInput = ClockSet { by_hand: false };
const BY_HAND: AlarmInput = ClockSet { by_hand: true };

fn due() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(DUE)
}

/// Every day at 7:00 until it rings, `earlier` minutes before for some.
fn once(id: &str, earlier: u32) -> LocalAlarm {
    LocalAlarm {
        id: id.into(),
        time_s: 7 * 3600 - earlier * 60,
        days: (0..7).collect(),
        enabled: true,
        repeat: false,
        volume: Some(70),
        url: None,
        station: None,
        shuffle: None,
    }
}

fn daily(earlier: u32) -> LocalAlarm {
    LocalAlarm {
        repeat: true,
        ..once("daily", earlier)
    }
}

fn started(saved: Saved, now: SystemTime) -> (Scheduler, Vec<AlarmAction>) {
    count_warnings();
    let cfg = AlarmConfig {
        fallback_delay: 30 * SEC,
        catch_up_max: 10 * MIN,
        snooze: 9 * MIN,
        ring_max: HOUR,
        volume: 50,
    };
    let mut s = Scheduler::new(saved, cfg, TimeZone::UTC);
    let out = s.on_input(Boot, now);
    (s, out)
}

fn with(alarms: Vec<LocalAlarm>, now: SystemTime) -> (Scheduler, Vec<AlarmAction>) {
    let saved = Saved {
        alarms,
        ..Saved::default()
    };
    started(saved, now)
}

fn restarted(s: &Scheduler, now: SystemTime) -> Scheduler {
    let text = toml::to_string(&s.saved()).unwrap();
    started(toml::from_str(&text).unwrap(), now).0
}

/// The clock shows 7:00, and nobody answers yet.
fn ringing() -> Scheduler {
    let (mut s, _) = with(vec![once("once", 0)], due() - MIN);
    s.on_input(Tick, due());
    assert!(s.is_ringing());
    s
}

fn answered() -> Scheduler {
    let mut s = ringing();
    s.on_input(Stop, due() + MIN);
    assert!(!s.is_ringing());
    s
}

fn starts(out: &[AlarmAction]) -> usize {
    let starts = out.iter().filter(|a| **a == AlarmAction::Ringing(true));
    starts.count()
}

/// When each ring starts, looking every minute.
fn rings(s: &mut Scheduler, from: SystemTime, max: Duration) -> Vec<SystemTime> {
    let mut rung = Vec::new();
    let mut now = from;
    while now <= from + max {
        if starts(&s.on_input(Tick, now)) > 0 {
            rung.push(now);
        }
        now += MIN;
    }
    rung
}

fn is_on(s: &Scheduler) -> bool {
    s.alarms()[0].enabled
}

fn wake(out: &[AlarmAction]) -> Option<SystemTime> {
    out.iter().rev().find_map(|a| match a {
        AlarmAction::SetRtcWake(at) => Some(*at),
        _ => None,
    })
}

fn come_back(s: &mut Scheduler, next: u64, now: SystemTime) {
    s.on_input(Server { connected: true }, now);
    let there = ServerAlarm {
        state: Some(ServerAlarmState::Idle),
        next: Some(next),
        ..ServerAlarm::default()
    };
    s.on_input(AlarmInput::ServerAlarm(Some(there)), now);
}

fn orders(actions: &[AlarmAction]) -> Vec<&str> {
    let orders = actions.iter().filter_map(|a| match a {
        AlarmAction::TurnOff(id) => Some(id.as_str()),
        _ => None,
    });
    orders.collect()
}

fn owed(s: &Scheduler) -> Vec<(String, u64)> {
    let rung = s.saved().rung.into_iter();
    rung.map(|r| (r.id, r.due)).collect()
}

#[test]
fn a_once_alarm_rung_two_hours_early_rings_again_at_its_time() {
    for (what, early) in [
        ("answered", answered as fn() -> Scheduler),
        ("not answered", ringing),
    ] {
        for set in [BY_NETWORK, BY_HAND, Tick] {
            let mut s = early();
            let now = due() + MIN - 2 * HOUR;
            let out = s.jump(set.clone(), now);
            assert!(is_on(&s), "{what}, {set:?}");
            assert_eq!(wake(&out), Some(due()), "{what}, {set:?}");
            assert_eq!(starts(&out), 0, "{what}, {set:?}");
            assert_eq!(owed(&s), []);
            assert_eq!(rings(&mut s, now, 3 * DAY), [due()], "{what}, {set:?}");
            assert!(!is_on(&s));
            assert_eq!(owed(&s), [("once".to_owned(), DUE)]);
        }
    }
}

#[test]
fn a_once_alarm_rung_early_rings_again_across_a_restart() {
    let back = |wait: Duration, now: SystemTime| {
        let mut s = restarted(&answered(), due() + wait);
        assert!(!is_on(&s));
        s.jump(BY_NETWORK, now);
        s
    };
    for (what, mut s, now) in [
        (
            "clock set after the restart",
            back(5 * MIN, due() - 2 * HOUR),
            due() - 2 * HOUR,
        ),
        (
            "set soon before its time",
            back(5 * MIN, due() - 6 * MIN),
            due() - 6 * MIN,
        ),
        (
            "set during the restart",
            restarted(&answered(), due() - 2 * HOUR),
            due() - 2 * HOUR,
        ),
        (
            "restarted soon before its time",
            restarted(&answered(), due() - 5 * MIN),
            due() - 5 * MIN,
        ),
    ] {
        assert!(is_on(&s), "{what}");
        assert_eq!(s.next_deadline(now), Some(due()), "{what}");
        assert_eq!(rings(&mut s, now, 3 * DAY), [due()], "{what}");
    }
}

/// Set back two hours while the app runs, then the app is off from before 7:00 until just after:
/// it no longer knows how the clock was.
fn started_late(s: &Scheduler) -> (Scheduler, Vec<AlarmAction>) {
    let text = toml::to_string(&s.saved()).unwrap();
    started(toml::from_str(&text).unwrap(), due() + 5 * MIN)
}

#[test]
fn a_once_alarm_rung_early_rings_when_the_app_starts_just_after_its_time() {
    for repeat in [false, true] {
        for set in [BY_NETWORK, BY_HAND, Tick] {
            let alarm = LocalAlarm {
                repeat,
                ..once("a", 0)
            };
            let (mut s, _) = with(vec![alarm], due() - MIN);
            s.on_input(Tick, due());
            s.on_input(Stop, due() + MIN);
            let back = due() + MIN - 2 * HOUR;
            let out = s.jump(set.clone(), back);
            assert_eq!(out.last(), Some(&AlarmAction::Persist), "{repeat}, {set:?}");
            assert_eq!(rings(&mut s, back + MIN, HOUR), []);

            let (mut s, out) = started_late(&s);
            assert_eq!(starts(&out), 1, "{repeat}, {set:?}");
            s.on_input(Stop, due() + 6 * MIN);
            let next: &[_] = if repeat { &[due() + DAY] } else { &[] };
            assert_eq!(rings(&mut s, due() + 7 * MIN, DAY), next);
        }
    }
}

/// The sound of the early ring, or its snooze, is in the file with the alarm's own time.
#[test]
fn a_once_alarm_whose_early_ring_was_cut_rings_once_when_the_app_starts_after_its_time() {
    for snoozed in [false, true] {
        for set in [BY_NETWORK, BY_HAND, Tick] {
            let mut s = ringing();
            if snoozed {
                s.on_input(Snooze, due() + MIN);
            }
            let back = due() + MIN - 2 * HOUR;
            s.jump(set.clone(), back);
            s.on_input(Tick, back + MIN);
            assert!(s.saved().ring.is_some());

            let (mut s, out) = started_late(&s);
            assert_eq!(starts(&out), 1, "{snoozed}, {set:?}");
            s.on_input(Stop, due() + 6 * MIN);
            assert_eq!(rings(&mut s, due() + 7 * MIN, 2 * DAY), []);
        }
    }
}

/// The clock was right at the ring, then wrong for a while.
#[test]
fn an_answered_alarm_counts_again_in_the_file_when_the_clock_is_set_right_again() {
    let (mut s, _) = with(vec![daily(0)], due() - MIN);
    s.on_input(Tick, due());
    s.on_input(Stop, due() + MIN);
    s.jump(BY_NETWORK, due() - 2 * HOUR);
    assert_eq!(s.saved().last_fired, None);
    let out = s.jump(BY_NETWORK, due() + 2 * MIN);
    assert_eq!(starts(&out), 0);
    assert_eq!(out.last(), Some(&AlarmAction::Persist));
    assert_eq!(s.saved().last_fired, Some(DUE));
    let (mut late, out) = started_late(&s);
    assert_eq!(starts(&out), 0);
    for s in [&mut s, &mut late] {
        assert_eq!(rings(s, due() + 6 * MIN, DAY), [due() + DAY]);
    }
}

/// Its clock is a little ahead: the answer given to the early ring is not for this one.
#[test]
fn the_early_answer_to_a_once_alarm_does_not_stop_the_real_ring_of_the_server() {
    // Set back far before the alarm, then to a few minutes before.
    for (left, now) in [
        (due() + MIN, due() - 2 * HOUR),
        (due() + 30 * MIN, due() - 5 * MIN),
    ] {
        let mut s = answered();
        s.on_input(Tick, left);
        s.jump(BY_NETWORK, now);
        come_back(&mut s, DUE, now + MIN);
        let silent = due().duration_since(now).unwrap() - 3 * MIN;
        assert_eq!(rings(&mut s, now + 2 * MIN, silent), []);
        let there = ServerAlarm {
            state: Some(ServerAlarmState::Ringing),
            next: None,
            ..ServerAlarm::default()
        };
        let out = s.on_input(AlarmInput::ServerAlarm(Some(there)), due() - SEC);
        assert!(!out.iter().any(|a| matches!(a, AlarmAction::Tell(_))));
        s.on_input(Tick, due());
        assert!(s.is_ringing());
    }
}

#[test]
fn a_once_alarm_rung_early_rings_once_with_the_server_back_before_its_time() {
    let now = due() - 2 * HOUR;
    for restart in [false, true] {
        let mut s = answered();
        if restart {
            s = restarted(&s, now);
        } else {
            s.jump(BY_NETWORK, now);
        }
        come_back(&mut s, DUE, now + 5 * MIN);
        let out = s.on_input(Synced(vec![once("once", 0)]), now + 6 * MIN);
        assert_eq!(orders(&out), [""; 0]);
        assert_eq!(rings(&mut s, now + 7 * MIN, 2 * HOUR), [due()]);
        let there = ServerAlarm {
            state: Some(ServerAlarmState::Ringing),
            next: None,
            ..ServerAlarm::default()
        };
        // It rings it as well, a little late, and turns it off by itself.
        let mut s = restarted(&s, due() + SEC);
        s.on_input(Server { connected: true }, due() + SEC);
        s.on_input(AlarmInput::ServerAlarm(Some(there)), due() + 2 * SEC);
        assert_eq!(rings(&mut s, due() + MIN, 10 * MIN), []);
        assert_eq!(owed(&s), []);
    }
}

/// The server has not come to it: its clock was right all along.
#[test]
fn a_list_read_before_the_clock_is_set_leaves_a_once_alarm_rung_early_on() {
    let mut s = answered();
    come_back(&mut s, DUE, due() + 2 * MIN);
    for after in [3, 4, 5] {
        let out = s.on_input(Synced(vec![once("once", 0)]), due() + after * MIN);
        assert_eq!(orders(&out), [""; 0]);
    }
    let now = due() - 2 * HOUR;
    s.jump(BY_NETWORK, now);
    assert_eq!(rings(&mut s, now, 3 * DAY), [due()]);
}

/// What the server says after the ring wins over the copy that rang.
#[test]
fn a_once_alarm_turned_off_or_moved_on_the_server_since_its_early_ring_stays_so() {
    let off = LocalAlarm {
        enabled: false,
        ..once("once", 0)
    };
    for there in [off, once("once", 30)] {
        let mut s = answered();
        come_back(&mut s, DUE, due() + 2 * MIN);
        s.on_input(Synced(vec![there.clone()]), due() + 3 * MIN);
        s.jump(BY_NETWORK, due() - 2 * HOUR);
        assert_eq!(s.alarms(), [there]);
    }
}

#[test]
fn a_small_correction_does_not_ring_a_once_alarm_again() {
    for back in [5 * MIN, 10 * MIN] {
        for set in [BY_NETWORK, Tick] {
            let mut s = answered();
            let now = due() + MIN - back;
            s.jump(set, now);
            assert!(!is_on(&s));
            assert_eq!(s.next_deadline(now), None);
            assert_eq!(rings(&mut s, now, 2 * DAY), []);
        }
    }
    let mut s = answered();
    let now = due() - 9 * MIN - SEC;
    s.jump(BY_NETWORK, now);
    assert!(is_on(&s));
    assert_eq!(s.next_deadline(now), Some(due()));
}

/// Its real time went by while the clock was ahead of it.
#[test]
fn a_once_alarm_rung_early_is_caught_up_as_long_as_a_missed_one() {
    let set_at = |now: SystemTime| {
        let mut s = answered();
        s.on_input(Tick, due() + 2 * HOUR + 5 * MIN);
        let out = s.jump(BY_NETWORK, now);
        (starts(&out), rings(&mut s, now + MIN, DAY))
    };
    assert_eq!(set_at(due() + 5 * MIN), (1, vec![]));
    assert_eq!(set_at(due() + 10 * MIN), (0, vec![]));
}

#[test]
fn a_once_alarm_rung_by_a_clock_days_ahead_rings_again_however_late_the_clock_is_set() {
    for restart in [false, true] {
        let mut s = answered();
        s.on_input(Tick, due() + 30 * HOUR);
        if restart {
            s = restarted(&s, due() + 31 * HOUR);
        }
        let now = due() - 2 * HOUR;
        s.jump(BY_NETWORK, now);
        assert!(is_on(&s), "{restart}");
        assert_eq!(rings(&mut s, now, 2 * DAY), [due()], "{restart}");
    }
}

#[test]
fn a_clock_lost_at_the_start_turns_the_once_alarm_on_again() {
    let lost = SystemTime::UNIX_EPOCH + DAY;
    let set = |now: SystemTime| {
        let mut s = restarted(&answered(), lost);
        assert!(is_on(&s));
        let out = s.jump(BY_NETWORK, now);
        assert!(is_on(&s));
        assert_eq!(starts(&out), 0, "{now:?}");
        let next = s.next_deadline(now);
        assert_eq!(wake(&out), next);
        next
    };
    assert_eq!(set(due() - 2 * HOUR), Some(due()));
    assert_eq!(set(due() - 5 * MIN), Some(due()));
    // Rung today already: the next time is tomorrow, not at once.
    for late in [5, 20, 300] {
        assert_eq!(set(due() + late * MIN), Some(due() + DAY));
    }
}

/// Its snooze is still to ring, and stands for the alarm.
#[test]
fn a_snoozed_once_alarm_does_not_ring_twice_after_a_restart_a_little_before_its_time() {
    let mut s = ringing();
    s.on_input(Snooze, due() + MIN);
    let now = due() - 5 * MIN;
    let mut s = restarted(&s, now);
    assert_eq!(rings(&mut s, now, 2 * DAY), [due() + 10 * MIN]);
}

#[test]
fn a_ring_uses_up_all_the_once_alarms_of_its_minute() {
    let alarms = vec![once("a", 0), daily(0), once("b", 0)];
    let (mut s, _) = with(alarms.clone(), due() - MIN);
    let out = s.on_input(Tick, due());
    assert_eq!(starts(&out), 1);
    let on = |s: &Scheduler| -> Vec<bool> { s.alarms().iter().map(|a| a.enabled).collect() };
    assert_eq!(on(&s), [false, true, false]);
    assert_eq!(owed(&s), [("a".to_owned(), DUE), ("b".to_owned(), DUE)]);
    s.on_input(Stop, due() + MIN);

    let now = due() + 5 * MIN;
    come_back(&mut s, DUE + 86_400, now);
    let out = s.on_input(Synced(alarms.clone()), now);
    assert_eq!(orders(&out), ["a", "b"]);
    let outcome = |id: &str, outcome| TurnedOff {
        id: id.into(),
        outcome,
    };
    s.on_input(outcome("a", TurnOff::Failed), now + SEC);
    s.on_input(outcome("b", TurnOff::Done), now + SEC);
    let mut there = alarms;
    there[2].enabled = false;
    let out = s.on_input(Synced(there.clone()), now + 59 * SEC);
    assert_eq!(orders(&out), [""; 0]);
    let out = s.on_input(Synced(there), now + MIN);
    assert_eq!(orders(&out), ["a"]);
    assert_eq!(s.next_deadline(now + MIN), Some(due() + DAY));
}

#[test]
fn a_catch_up_uses_up_all_the_once_alarms_it_covers() {
    let mut alarms = vec![
        once("missed", 60),
        once("a", 5),
        once("b", 0),
        daily(3),
        once("later", 0),
    ];
    alarms[4].time_s += 5 * 60;
    let (mut s, out) = with(alarms, due() + 3 * MIN);
    assert_eq!(starts(&out), 1);
    let on: Vec<bool> = s.alarms().iter().map(|a| a.enabled).collect();
    assert_eq!(on, [true, false, false, true, true]);
    assert_eq!(
        owed(&s),
        [("a".to_owned(), DUE - 300), ("b".to_owned(), DUE)]
    );
    s.on_input(Stop, due() + 4 * MIN);
    assert_eq!(s.next_deadline(due() + 4 * MIN), Some(due() + 5 * MIN));
}

/// Off on the server ten seconds before its time, kept on here for it, then its time is jumped
/// over: the log is the only trace of it.
#[test]
fn a_once_alarm_kept_on_and_jumped_over_goes_off_with_a_warning() {
    let held = || {
        let (mut s, _) = with(vec![once("once", 0)], due() - MIN);
        come_back(&mut s, DUE, due() - MIN);
        let there = LocalAlarm {
            enabled: false,
            ..once("once", 0)
        };
        s.on_input(Synced(vec![there]), due() - 10 * SEC);
        assert!(is_on(&s));
        s
    };
    let late = due() + 20 * MIN;
    for restart in [false, true] {
        let mut s = held();
        count_warnings();
        if restart {
            s = restarted(&s, late);
        } else {
            s.jump(Tick, late);
        }
        assert_eq!(WARNINGS.get(), 1, "restart: {restart}");
        assert!(!is_on(&s));
        assert_eq!(rings(&mut s, late, 2 * DAY), []);
    }
    let mut s = held();
    count_warnings();
    s.on_input(Tick, due());
    assert!(s.is_ringing());
    assert_eq!(WARNINGS.get(), 0);
}

thread_local! {
    static WARNINGS: Cell<usize> = const { Cell::new(0) };
}

fn count_warnings() {
    // One subscriber for all the tests, before the first of them logs: a scoped one misses a
    // line that another thread was the first to reach.
    static LOG: Once = Once::new();
    LOG.call_once(|| tracing::subscriber::set_global_default(Log).unwrap());
    WARNINGS.set(0);
}

struct Log;

impl Subscriber for Log {
    fn enabled(&self, meta: &Metadata<'_>) -> bool {
        *meta.level() <= Level::WARN
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, _: &Event<'_>) {
        WARNINGS.set(WARNINGS.get() + 1);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}
