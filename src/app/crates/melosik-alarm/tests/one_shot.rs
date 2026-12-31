//! A one-shot alarm rings once, whether the server was there or not.

// Clippy's in-tests exemption does not reach the helpers of an integration test.
#![allow(clippy::unwrap_used)]

use std::cell::Cell;
use std::fmt::Debug;
use std::sync::Once;
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    Accepted, AlarmAction, AlarmConfig, AlarmInput, Answer, KnownServer, LocalAlarm, MAX_TRIES,
    Saved, SavedAnswer, SavedHeld, SavedRing, SavedRung, Scheduler as Device, TURN_OFF_WINDOW,
    TurnOff as Outcome,
};
use melosik_core::{ServerAlarm, ServerAlarmState};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

use AlarmAction::{Persist, TurnOff};
use AlarmInput::{Boot, Changing, ClockSet, Server, Stop, Synced, Tick, TurnedOff};

mod bench;
use bench::Scheduler;

const SEC: Duration = Duration::from_secs(1);
const MIN: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);
const DAY: Duration = Duration::from_secs(86_400);
/// Wednesday 2026-12-16 07:00 UTC.
const DUE: u64 = 1_797_379_200 + 7 * 3600;

fn due() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(DUE)
}

fn one_shot() -> LocalAlarm {
    LocalAlarm {
        id: "once".into(),
        time_s: 7 * 3600,
        days: (0..7).collect(),
        enabled: true,
        repeat: false,
        volume: Some(70),
        url: None,
        station: None,
        shuffle: None,
    }
}

fn off() -> LocalAlarm {
    LocalAlarm {
        enabled: false,
        ..one_shot()
    }
}

fn count_warnings() {
    // One subscriber for all the tests, before the first of them logs: a scoped one misses a
    // line that another thread was the first to reach.
    static LOG: Once = Once::new();
    LOG.call_once(|| tracing::subscriber::set_global_default(Log).unwrap());
    WARNINGS.set(0);
    AGE_UNKNOWN.set(0);
}

fn started(saved: Saved, now: SystemTime) -> Scheduler {
    count_warnings();
    let cfg = AlarmConfig {
        fallback_delay: 30 * SEC,
        catch_up_max: 10 * MIN,
        snooze: 9 * MIN,
        ring_max: HOUR,
        volume: 50,
    };
    let mut s = Scheduler::new(saved, cfg, TimeZone::UTC);
    s.on_input(Boot, now);
    s
}

fn restarted(s: &Scheduler, now: SystemTime) -> Scheduler {
    let text = toml::to_string(&s.saved()).unwrap();
    started(toml::from_str(&text).unwrap(), now)
}

fn copy() -> Saved {
    Saved {
        alarms: vec![one_shot()],
        ..Saved::default()
    }
}

/// Rung at 7:00 with the server away, stopped a minute later.
fn rung_alone() -> Scheduler {
    let mut s = started(copy(), due() - MIN);
    s.on_input(Tick, due());
    assert!(s.is_ringing());
    s.on_input(Stop, due() + MIN);
    assert!(!s.is_ringing());
    s
}

fn come_back(s: &mut Scheduler, now: SystemTime) {
    s.on_input(Server { connected: true }, now);
    s.on_input(AlarmInput::ServerAlarm(Some(silent())), now);
}

fn silent() -> ServerAlarm {
    ServerAlarm {
        state: Some(ServerAlarmState::Idle),
        ..ServerAlarm::default()
    }
}

fn list(s: &mut Scheduler, alarms: Vec<LocalAlarm>, now: SystemTime) -> Vec<AlarmAction> {
    s.on_input(Synced(alarms), now)
}

fn is_off(s: &Scheduler, now: SystemTime) -> bool {
    !s.alarms()[0].enabled && s.next_deadline(now).is_none()
}

#[test]
fn a_one_shot_rung_without_the_server_does_not_ring_again_the_day_after() {
    let mut s = rung_alone();
    let back = due() + 10 * MIN;
    come_back(&mut s, back);
    list(&mut s, vec![one_shot()], back + SEC);
    assert!(is_off(&s, back + SEC), "{:?}", s.next_deadline(back + SEC));
}

#[test]
fn a_restart_does_not_make_a_one_shot_rung_without_the_server_ring_again() {
    let s = rung_alone();
    let mut s = restarted(&s, due() + 5 * MIN);
    let back = due() + 10 * MIN;
    come_back(&mut s, back);
    list(&mut s, vec![one_shot()], back + SEC);
    assert!(is_off(&s, back + SEC), "{:?}", s.next_deadline(back + SEC));
}

#[test]
fn a_one_shot_turned_off_by_the_server_just_before_its_time_does_not_ring_the_day_after() {
    let mut s = started(copy(), due() - MIN);
    come_back(&mut s, due() - MIN);
    list(&mut s, vec![off()], due() - 10 * SEC);
    // Down at its time, and for longer than a missed alarm is caught up.
    let back = due() + 20 * MIN;
    let s = restarted(&s, back);
    assert!(!s.is_ringing());
    assert!(is_off(&s, back), "{:?}", s.next_deadline(back));
}

fn orders(actions: &[AlarmAction]) -> Vec<&str> {
    let orders = actions.iter().filter_map(|a| match a {
        TurnOff(id) => Some(id.as_str()),
        _ => None,
    });
    orders.collect()
}

fn writes(actions: &[AlarmAction]) -> usize {
    actions.iter().filter(|a| **a == Persist).count()
}

fn became(s: &mut Scheduler, outcome: Outcome, now: SystemTime) -> Vec<AlarmAction> {
    let id = "once".into();
    s.on_input(TurnedOff { id, outcome }, now)
}

/// Rung and stopped without the server, which is back ten minutes after the ring.
fn returned() -> (Scheduler, SystemTime) {
    let mut s = rung_alone();
    let back = due() + 10 * MIN;
    come_back(&mut s, back);
    (s, back + SEC)
}

fn rings_within(s: &mut Scheduler, from: SystemTime, max: Duration) -> bool {
    let minutes = (max.as_secs() / 60) as u32;
    (0..=minutes).any(|m| {
        s.on_input(Tick, from + m * MIN);
        s.is_ringing()
    })
}

#[test]
fn a_one_shot_rung_without_the_server_is_turned_off_there_once() {
    let (mut s, now) = returned();
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), ["once"]);
    // Read again before the answer to the order.
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now + SEC)), [""; 0]);
    assert!(is_off(&s, now + SEC));
    became(&mut s, Outcome::Done, now + 2 * SEC);
    assert!(is_off(&s, now + 2 * SEC));
    assert_eq!(orders(&list(&mut s, vec![off()], now + 3 * SEC)), [""; 0]);
    assert_eq!(s.saved().rung, []);
    assert!(!rings_within(&mut s, now + MIN, DAY));
}

#[test]
fn a_restart_keeps_the_end_of_a_one_shot_still_to_be_told() {
    let s = rung_alone();
    let mut s = restarted(&s, due() + 5 * MIN);
    assert!(is_off(&s, due() + 5 * MIN));
    come_back(&mut s, due() + 10 * MIN);
    let now = due() + 10 * MIN + SEC;
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), ["once"]);
    // Restarted with the order gone and no answer to it: sent again.
    let mut s = restarted(&s, now + 5 * SEC);
    come_back(&mut s, now + 6 * SEC);
    let again = list(&mut s, vec![one_shot()], now + 7 * SEC);
    assert_eq!(orders(&again), ["once"]);
    became(&mut s, Outcome::Done, now + 8 * SEC);
    assert_eq!(restarted(&s, now + 9 * SEC).saved().rung, []);
}

#[test]
fn an_alarm_changed_on_the_server_since_its_ring_is_the_one_of_the_server() {
    type Change = fn(&mut LocalAlarm);
    let changes: [(&str, Change); 7] = [
        ("time", |a| a.time_s += 1800),
        ("days", |a| a.days = vec![4]),
        ("repeat", |a| a.repeat = true),
        ("volume", |a| a.volume = Some(30)),
        ("sound", |a| a.url = Some("http://radio.example/b".into())),
        ("shuffle", |a| a.shuffle = Some(1)),
        ("id", |a| a.id = "again".into()),
    ];
    for (what, change) in changes {
        let (mut s, now) = returned();
        let mut there = one_shot();
        change(&mut there);
        let out = list(&mut s, vec![there.clone()], now);
        assert_eq!(orders(&out), [""; 0], "{what}");
        assert_eq!(s.alarms(), [there], "{what}");
        assert!(s.next_deadline(now).is_some(), "{what}");
        assert_eq!(s.saved().rung, [], "{what}");
        // Set back as it was: wanted for its next day.
        list(&mut s, vec![one_shot()], now + MIN);
        assert_eq!(s.alarms(), [one_shot()], "{what}");
    }
}

#[test]
fn an_alarm_off_or_deleted_on_the_server_since_its_ring_is_not_owed_any_more() {
    for there in [vec![off()], Vec::new()] {
        let (mut s, now) = returned();
        assert_eq!(orders(&list(&mut s, there, now)), [""; 0]);
        assert_eq!(s.saved().rung, []);
        list(&mut s, vec![one_shot()], now + MIN);
        assert_eq!(s.alarms(), [one_shot()]);
    }
}

#[test]
fn the_same_alarm_told_by_the_server_in_other_words_is_unchanged() {
    let saved = Saved {
        alarms: vec![LocalAlarm {
            days: vec![1, 3, 5],
            ..one_shot()
        }],
        ..Saved::default()
    };
    let mut s = started(saved, due() - MIN);
    s.on_input(Tick, due());
    s.on_input(Stop, due() + SEC);
    come_back(&mut s, due() + MIN);
    let there = LocalAlarm {
        days: vec![5, 3, 1],
        url: Some("u".repeat(5000)),
        station: Some("Radio A".into()),
        ..one_shot()
    };
    let out = list(&mut s, vec![there], due() + MIN);
    assert_eq!(orders(&out), ["once"]);
    assert!(!s.alarms()[0].enabled);
}

/// Told sooner, a server whose clock is behind would be turned off before it rings.
#[test]
fn a_server_back_at_once_is_told_when_its_own_ring_is_behind() {
    let mut s = started(copy(), due() - MIN);
    s.on_input(Tick, due());
    come_back(&mut s, due() + SEC);
    for (after, expected) in [(2, 0), (29, 0), (30, 1)] {
        let now = due() + after * SEC;
        let out = list(&mut s, vec![one_shot()], now);
        assert_eq!(orders(&out).len(), expected, "{after}");
        assert!(!s.alarms()[0].enabled, "{after}");
        assert!(s.is_ringing());
    }
}

fn announced(s: &mut Scheduler, next: u64, now: SystemTime) {
    let there = ServerAlarm {
        next: Some(next),
        ..silent()
    };
    s.on_input(AlarmInput::ServerAlarm(Some(there)), now);
}

/// Rung and stopped by a clock five minutes ahead of the one of the server, which is there and
/// has `next` to ring.
fn rung_early(next: u64) -> Scheduler {
    let mut s = started(copy(), due() - MIN);
    s.on_input(Server { connected: true }, due() - MIN);
    announced(&mut s, next, due() - MIN);
    s.on_input(Tick, due());
    assert!(s.is_ringing());
    s.on_input(Stop, due() + 10 * SEC);
    s
}

#[test]
fn a_one_shot_still_to_come_on_the_server_rings_once_the_clock_is_set_back() {
    // Its own time, or the one of another alarm before it.
    for next in [DUE, DUE - 120] {
        let mut s = rung_early(next);
        for after in [30, 31, 60, 120, 240] {
            let now = due() + after * SEC;
            let out = list(&mut s, vec![one_shot()], now);
            assert_eq!(orders(&out), [""; 0], "{next}, {after}");
            assert_eq!(s.alarms(), [one_shot()], "{next}, {after}");
        }
        s.jump(ClockSet { by_hand: true }, due() - MIN);
        assert!(!s.is_ringing());
        s.on_input(Tick, due());
        assert!(s.is_ringing(), "{next}");
    }
}

#[test]
fn a_list_before_the_first_state_of_the_server_turns_nothing_off() {
    // The first connection, or one after a cut.
    for cut in [false, true] {
        let mut s = started(copy(), due() - MIN);
        if cut {
            s.on_input(Server { connected: true }, due() - MIN);
            announced(&mut s, DUE, due() - MIN);
            s.on_input(Server { connected: false }, due() - 30 * SEC);
            s.on_input(AlarmInput::ServerAlarm(None), due() - 30 * SEC);
        }
        s.on_input(Tick, due());
        s.on_input(Stop, due() + 10 * SEC);
        s.on_input(Server { connected: true }, due() + 2 * MIN);
        let out = list(&mut s, vec![one_shot()], due() + 2 * MIN);
        let owed = s.saved().rung.len();
        s.jump(ClockSet { by_hand: true }, due() - MIN);
        s.on_input(Tick, due());
        assert!(s.is_ringing(), "missed at its real time, {cut}");
        assert_eq!((orders(&out), owed), (vec![], 1), "{cut}");
    }
}

#[test]
fn a_one_shot_kept_on_for_the_first_state_does_not_ring_twice() {
    let mut s = rung_alone();
    let back = due() + 2 * MIN;
    s.on_input(Server { connected: true }, back);
    list(&mut s, vec![one_shot()], back);
    for after in 1..60 {
        s.on_input(Tick, back + after * SEC);
        assert!(!s.is_ringing(), "{after}");
    }
    announced(&mut s, DUE + 86_400, back + MIN);
    let out = list(&mut s, vec![one_shot()], back + MIN);
    assert_eq!(orders(&out), ["once"]);
    assert!(is_off(&s, back + MIN));
}

#[test]
fn a_clock_corrected_by_the_network_leaves_the_one_shot_to_the_server() {
    // By less than a missed alarm is caught up, then by more.
    for (by, owed) in [(5 * MIN, 1), (HOUR, 0)] {
        let mut s = rung_early(DUE);
        list(&mut s, vec![one_shot()], due() + MIN);
        let now = due() + 2 * MIN - by;
        s.jump(ClockSet { by_hand: false }, now);
        let out = list(&mut s, vec![one_shot()], now + SEC);
        assert_eq!(orders(&out), [""; 0], "{by:?}");
        assert_eq!(s.alarms(), [one_shot()], "{by:?}");
        assert_eq!(s.saved().rung.len(), owed, "{by:?}");
        // The server rings it at the real time, and turns it off by itself.
        let ringing = ServerAlarm {
            state: Some(ServerAlarmState::Ringing),
            next: Some(DUE + 86_400),
            ..silent()
        };
        s.on_input(AlarmInput::ServerAlarm(Some(ringing)), due() + SEC);
        assert_eq!(s.saved().rung, [], "{by:?}");
    }
}

#[test]
fn a_one_shot_the_server_went_past_is_turned_off_there_at_the_next_list() {
    let mut s = rung_early(DUE);
    let late = due() + 5 * MIN;
    assert_eq!(orders(&list(&mut s, vec![one_shot()], late)), [""; 0]);
    // What was announced before the server was lost says nothing once it is back.
    s.on_input(AlarmInput::ServerAlarm(None), late + SEC);
    announced(&mut s, DUE + 86_400, late + 2 * SEC);
    let out = list(&mut s, vec![one_shot()], late + 3 * SEC);
    assert_eq!(orders(&out), ["once"]);
    assert!(is_off(&s, late + 3 * SEC));
}

#[test]
fn an_alarm_the_server_started_owes_it_nothing() {
    let rings = |s: &mut Scheduler, next: u64, now: SystemTime| {
        let there = ServerAlarm {
            state: Some(ServerAlarmState::Ringing),
            next: Some(next),
            ..ServerAlarm::default()
        };
        s.on_input(AlarmInput::ServerAlarm(Some(there)), now);
    };
    for early in [true, false] {
        let mut s = started(copy(), due() - MIN);
        come_back(&mut s, due() - MIN);
        if early {
            rings(&mut s, DUE + 86_400, due() - 5 * SEC);
        }
        let mut out = s.on_input(Tick, due());
        if !early {
            assert_eq!(s.saved().rung.len(), 1);
            rings(&mut s, DUE + 86_400, due() + SEC);
        }
        assert_eq!(s.saved().rung, [], "early: {early}");
        // Its stream never comes: the built-in sound takes the ring over.
        out.extend(s.on_input(Tick, due() + MIN));
        assert!(
            out.iter()
                .any(|a| matches!(a, AlarmAction::PlayLocal { .. }))
        );
        s.on_input(Stop, due() + 2 * MIN);
        // On again there: someone wants it for another day.
        let out = list(&mut s, vec![one_shot()], due() + 3 * MIN);
        assert_eq!(orders(&out), [""; 0]);
        assert_eq!(s.alarms(), [one_shot()]);
    }
}

#[test]
fn a_ring_of_another_alarm_of_the_server_leaves_the_one_shot_owed() {
    let mut s = started(copy(), due() - MIN);
    s.on_input(Tick, due());
    s.on_input(Server { connected: true }, due() + SEC);
    let there = ServerAlarm {
        state: Some(ServerAlarmState::Ringing),
        // The one-shot alarm is still to come there.
        next: Some(DUE),
        ..ServerAlarm::default()
    };
    s.on_input(AlarmInput::ServerAlarm(Some(there)), due() + SEC);
    assert_eq!(s.saved().rung.len(), 1);
}

#[test]
fn a_one_shot_rung_long_before_the_return_follows_the_server_again() {
    for (age, expected) in [(TURN_OFF_WINDOW - SEC, 1), (TURN_OFF_WINDOW, 0)] {
        for again in [false, true] {
            let mut s = rung_alone();
            let back = due() + age;
            if again {
                s = restarted(&s, back);
            }
            come_back(&mut s, back);
            let out = list(&mut s, vec![one_shot()], back);
            assert_eq!(orders(&out).len(), expected, "{age:?}");
            assert_eq!(s.alarms()[0].enabled, expected == 0, "{age:?}");
        }
    }
}

#[test]
fn an_alarm_changed_from_the_screen_is_not_turned_off_behind_it() {
    let accepted = |id: &str, replaces: &[&str]| {
        AlarmInput::Accepted(Accepted {
            alarm: LocalAlarm {
                id: id.into(),
                ..one_shot()
            },
            replaces: replaces.iter().map(|r| (*r).to_owned()).collect(),
            turned_on: false,
        })
    };
    for input in [
        Changing("once".into()),
        accepted("once", &[]),
        accepted("again", &["once"]),
        AlarmInput::Deleted("once".into()),
    ] {
        let (mut s, now) = returned();
        list(&mut s, vec![one_shot()], now);
        s.on_input(input.clone(), now + SEC);
        assert_eq!(s.saved().rung, [], "{input:?}");
        // The answer to the order comes after the change.
        became(&mut s, Outcome::Failed, now + 2 * SEC);
        let there = vec![one_shot()];
        let out = list(&mut s, there, now + 3 * SEC);
        assert_eq!(orders(&out), [""; 0], "{input:?}");
    }
    let (mut s, now) = returned();
    s.on_input(Changing("other".into()), now);
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), ["once"]);
}

#[test]
fn a_server_that_refuses_is_told_again_a_few_times_then_followed() {
    let (mut s, mut now) = returned();
    WARNINGS.set(0);
    for _ in 0..MAX_TRIES {
        assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), ["once"]);
        assert!(is_off(&s, now));
        assert_eq!(WARNINGS.get(), 0);
        became(&mut s, Outcome::Failed, now + SEC);
        now += MIN;
    }
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), [""; 0]);
    assert_eq!(WARNINGS.get(), 1);
    assert_eq!(s.alarms(), [one_shot()]);
    assert_eq!(s.saved().rung, []);
}

/// A volume or a title that changes there has the list read again, every 2 s at most.
#[test]
fn lists_read_in_a_row_do_not_use_up_the_tries() {
    let (mut s, now) = returned();
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), ["once"]);
    became(&mut s, Outcome::Failed, now + SEC);
    for after in [2, 4, 6, 8, 10, 59] {
        let now = now + after * SEC;
        let out = list(&mut s, vec![one_shot()], now);
        assert_eq!(orders(&out), [""; 0], "{after} s");
        assert!(is_off(&s, now), "{after} s");
    }
    assert_eq!(s.saved().rung[0].tries, 1);
    let again = list(&mut s, vec![one_shot()], now + MIN);
    assert_eq!(orders(&again), ["once"]);
}

#[test]
fn a_clock_set_after_a_failed_try_does_not_change_when_the_next_one_leaves() {
    for (what, now) in [("ahead", due() + 2 * HOUR), ("behind", due() + 5 * MIN)] {
        let (mut s, before) = returned();
        list(&mut s, vec![one_shot()], before);
        became(&mut s, Outcome::Failed, before);
        s.jump(ClockSet { by_hand: false }, now);
        let out = list(&mut s, vec![one_shot()], now + SEC);
        assert_eq!(orders(&out), [""; 0], "{what}");
        let out = list(&mut s, vec![one_shot()], now + MIN);
        assert_eq!(orders(&out), ["once"], "{what}");
    }
}

#[test]
fn an_order_not_sent_is_no_failure() {
    let (mut s, mut now) = returned();
    for _ in 0..2 * MAX_TRIES {
        assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), ["once"]);
        assert_eq!(writes(&became(&mut s, Outcome::Skipped, now)), 0);
        now += SEC;
    }
}

#[test]
fn the_failures_count_across_a_restart() {
    let (mut s, mut now) = returned();
    for _ in 1..MAX_TRIES {
        list(&mut s, vec![one_shot()], now);
        became(&mut s, Outcome::Failed, now);
        now += MIN;
    }
    let mut s = restarted(&s, now);
    come_back(&mut s, now);
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), ["once"]);
    became(&mut s, Outcome::Failed, now);
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), [""; 0]);
}

/// A number no version writes, in a damaged file.
#[test]
fn a_number_of_failures_past_the_last_one_leaves_one_more_order() {
    let (s, now) = returned();
    let mut saved = s.saved().clone();
    saved.rung[0].tries = u8::MAX;
    let mut s = started(saved, now);
    come_back(&mut s, now);
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), ["once"]);
    became(&mut s, Outcome::Failed, now);
    assert_eq!(orders(&list(&mut s, vec![one_shot()], now)), [""; 0]);
}

/// The battery of the clock is empty: nothing says how old the ring is.
#[test]
fn a_ring_ahead_of_the_clock_is_not_turned_off_on_the_server() {
    let by_hand = |by_hand| {
        let mut s = rung_alone();
        s.jump(ClockSet { by_hand }, due() - 5 * MIN);
        s
    };
    let epoch = SystemTime::UNIX_EPOCH + DAY;
    for (what, mut s, now, kept) in [
        ("never set", restarted(&rung_alone(), epoch), epoch, false),
        (
            "a little behind",
            restarted(&rung_alone(), due() - SEC),
            due() - SEC,
            false,
        ),
        ("set by hand", by_hand(true), due() - 5 * MIN, false),
        ("corrected", by_hand(false), due() - 5 * MIN, true),
    ] {
        assert_eq!(!s.saved().rung.is_empty(), kept, "{what}");
        come_back(&mut s, now);
        list(&mut s, vec![one_shot()], now);
        assert_eq!(s.alarms()[0].enabled, !kept, "{what}");
    }
    let mut s = rung_alone();
    s.jump(Tick, due() - 11 * MIN);
    assert_eq!(s.saved().rung, []);
}

#[test]
fn a_debt_dropped_for_the_clock_is_not_logged_as_one_too_old() {
    let set = ClockSet { by_hand: true };
    for (input, now) in [(Tick, due() - 11 * MIN), (set, due() - 5 * MIN)] {
        let mut s = rung_alone();
        count_warnings();
        s.jump(input, now);
        assert_eq!(s.saved().rung, []);
        assert_eq!(AGE_UNKNOWN.get(), 1, "{now:?}");
    }
    let mut old = rung_alone();
    let now = due() + TURN_OFF_WINDOW;
    count_warnings();
    old.jump(Tick, now);
    come_back(&mut old, now);
    list(&mut old, vec![one_shot()], now);
    assert_eq!(old.saved().rung, []);
    assert_eq!(AGE_UNKNOWN.get(), 0);
    let s = rung_alone();
    for now in [SystemTime::UNIX_EPOCH + DAY, due() - SEC] {
        restarted(&s, now);
        assert_eq!(AGE_UNKNOWN.get(), 1, "{now:?}");
    }
}

/// Off on the server ten seconds before its time, and kept on here for it.
fn held() -> Scheduler {
    let mut s = started(copy(), due() - MIN);
    come_back(&mut s, due() - MIN);
    list(&mut s, vec![off()], due() - 10 * SEC);
    assert!(s.alarms()[0].enabled);
    s
}

#[test]
fn a_one_shot_held_on_for_its_time_rings_then_and_owes_nothing() {
    let missed = restarted(&held(), due() + 5 * MIN);
    let on_time = {
        let mut s = restarted(&held(), due() - 5 * SEC);
        s.on_input(Tick, due());
        s
    };
    for mut s in [missed, on_time] {
        assert!(s.is_ringing());
        assert!(!s.alarms()[0].enabled);
        assert_eq!(s.saved().rung, []);
        assert_eq!(s.saved().held, []);
        s.on_input(Stop, due() + 6 * MIN);
        assert!(!rings_within(&mut s, due() + 7 * MIN, DAY));
    }
}

#[test]
fn a_one_shot_held_on_and_changed_since_is_no_longer_bound_to_its_old_time() {
    let later = LocalAlarm {
        time_s: 7 * 3600 + 1800,
        ..one_shot()
    };
    let taken = AlarmInput::Accepted(Accepted {
        alarm: later.clone(),
        replaces: Vec::new(),
        turned_on: false,
    });
    for input in [taken, Synced(vec![later.clone()])] {
        let mut s = held();
        s.on_input(input, due() - 5 * SEC);
        assert_eq!(s.saved().held, []);
        s.on_input(Tick, due() + MIN);
        assert_eq!(s.alarms(), std::slice::from_ref(&later));
    }
    let mut s = held();
    s.on_input(AlarmInput::Deleted("once".into()), due() - 5 * SEC);
    assert_eq!(s.saved().held, []);
}

/// The alarm file as the version before the debts reads and writes it.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Previous {
    version: u32,
    #[serde(default)]
    alarms: Vec<LocalAlarm>,
    #[serde(default)]
    alarms_on: bool,
    #[serde(default)]
    last_fired: Option<u64>,
    #[serde(default)]
    snooze_s: Option<u64>,
    #[serde(default)]
    default_volume: Option<u8>,
    #[serde(default)]
    ring: Option<SavedRing>,
    #[serde(default)]
    usual: Option<KnownServer>,
}

#[test]
fn the_file_is_read_by_the_version_before_and_the_one_of_that_version_here() {
    let saved = Saved {
        last_fired: Some(DUE),
        answer: Some(SavedAnswer {
            answer: Answer::SnoozeStopped,
            due: DUE,
            at: DUE + 5,
            built_in: false,
            tries: 1,
            next: None,
            asked: true,
        }),
        rung: vec![SavedRung {
            id: "once".into(),
            due: DUE,
            tries: 2,
        }],
        held: vec![SavedHeld {
            id: "other".into(),
            due: DUE,
        }],
        ..copy()
    };
    let text = toml::to_string(&saved).unwrap();
    assert_eq!(toml::from_str::<Saved>(&text).unwrap(), saved);
    let previous: Previous = toml::from_str(&text).unwrap();
    assert_eq!(previous.alarms, saved.alarms);
    assert_eq!(previous.last_fired, saved.last_fired);

    let there: Saved = toml::from_str(&toml::to_string(&previous).unwrap()).unwrap();
    let without = Saved {
        answer: None,
        rung: Vec::new(),
        held: Vec::new(),
        ..saved
    };
    assert_eq!(there, without);
    // Nothing owed, nothing more in the file.
    let text = toml::to_string(&without).unwrap();
    assert_eq!(text, toml::to_string(&previous).unwrap());
}

#[test]
fn a_debt_that_cannot_be_read_is_dropped_alone() {
    let saved = Saved {
        last_fired: Some(DUE),
        answer: Some(SavedAnswer {
            answer: Answer::Stopped,
            due: DUE,
            at: DUE + 5,
            built_in: false,
            tries: 0,
            next: None,
            asked: false,
        }),
        rung: ["once", "other"]
            .map(|id| SavedRung {
                id: id.into(),
                due: DUE,
                tries: 0,
            })
            .into(),
        held: ["one", "two"]
            .map(|id| SavedHeld {
                id: id.into(),
                due: DUE,
            })
            .into(),
        ..copy()
    };
    let whole = toml::Table::try_from(&saved).unwrap();
    let read = |file: toml::Table| {
        count_warnings();
        let read: Saved = toml::from_str(&file.to_string()).unwrap();
        assert_eq!(read.alarms, saved.alarms);
        (read, WARNINGS.get())
    };
    assert_eq!(read(whole.clone()), (saved.clone(), 0));

    let no_answer = Saved {
        answer: None,
        ..saved.clone()
    };
    for (field, value) in [
        ("answer", Some("postponed".into())),
        ("due", Some("seven".into())),
        ("at", None),
    ] {
        let mut file = whole.clone();
        change(file["answer"].as_table_mut().unwrap(), field, value);
        assert_eq!(read(file), (no_answer.clone(), 1), "answer.{field}");
    }
    let mut last_rung = saved.clone();
    last_rung.rung.remove(0);
    let mut last_held = saved.clone();
    last_held.held.remove(0);
    for (list, left) in [("rung", last_rung), ("held", last_held)] {
        for (field, value) in [
            ("id", None),
            ("id", Some(7.into())),
            ("due", None),
            ("due", Some((-1).into())),
        ] {
            let mut file = whole.clone();
            change(file[list][0].as_table_mut().unwrap(), field, value);
            assert_eq!(read(file), (left.clone(), 1), "{list}.{field}");
        }
    }
    let mut file = whole;
    for field in ["answer", "rung", "held"] {
        file.insert(field.into(), 3.into());
    }
    assert_eq!(
        read(file),
        (
            Saved {
                rung: Vec::new(),
                held: Vec::new(),
                ..no_answer
            },
            3
        )
    );
}

/// Without a value, the field is missing.
fn change(entry: &mut toml::Table, field: &str, value: Option<toml::Value>) {
    let was = match value {
        Some(value) => entry.insert(field.into(), value),
        None => entry.remove(field),
    };
    assert!(was.is_some(), "{field}");
}

#[test]
fn a_time_no_clock_can_show_is_ignored() {
    let far = |id: &str| SavedRung {
        id: id.into(),
        due: u64::MAX,
        tries: 0,
    };
    let saved = Saved {
        rung: vec![far("once")],
        held: vec![SavedHeld {
            id: "once".into(),
            due: u64::MAX,
        }],
        ..copy()
    };
    let s = started(saved, due() - MIN);
    assert_eq!(s.saved().rung, []);
    assert_eq!(s.saved().held, []);
    assert_eq!(s.next_deadline(due() - MIN), Some(due()));
}

#[test]
fn the_file_is_written_no_more_often_than_the_ring_needs() {
    // With the server: the start of the ring and its end.
    let mut s = started(copy(), due() - MIN);
    come_back(&mut s, due() - MIN);
    let mut out = s.on_input(Tick, due());
    let there = ServerAlarm {
        state: Some(ServerAlarmState::Ringing),
        next: Some(DUE + 86_400),
        playing: true,
        ..ServerAlarm::default()
    };
    out.extend(s.on_input(AlarmInput::ServerAlarm(Some(there)), due() + SEC));
    for t in 2..60 {
        out.extend(list(&mut s, vec![off()], due() + t * SEC));
        out.extend(s.on_input(Tick, due() + t * SEC));
    }
    out.extend(s.on_input(Stop, due() + MIN));
    out.extend(list(&mut s, vec![off()], due() + MIN));
    assert_eq!(writes(&out), 2);

    // Without it, the debt goes with the ring, and only its end is one more.
    let mut s = started(copy(), due() - MIN);
    let mut out = s.on_input(Tick, due());
    out.extend(s.on_input(Stop, due() + MIN));
    assert_eq!(writes(&out), 2);
    come_back(&mut s, due() + 10 * MIN);
    let now = due() + 11 * MIN;
    let mut out = list(&mut s, vec![one_shot()], now);
    out.extend(s.on_input(Tick, now + SEC));
    out.extend(list(&mut s, vec![one_shot()], now + 2 * SEC));
    assert_eq!(writes(&out), 0);
    out.extend(became(&mut s, Outcome::Done, now + 3 * SEC));
    out.extend(list(&mut s, vec![off()], now + 4 * SEC));
    assert_eq!(writes(&out), 1);
}

thread_local! {
    static WARNINGS: Cell<usize> = const { Cell::new(0) };
    static AGE_UNKNOWN: Cell<usize> = const { Cell::new(0) };
}

struct Message;

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" && format!("{value:?}").contains("its age is unknown") {
            AGE_UNKNOWN.set(AGE_UNKNOWN.get() + 1);
        }
    }
}

/// Counts the warnings of each test.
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

    fn event(&self, event: &Event<'_>) {
        WARNINGS.set(WARNINGS.get() + 1);
        event.record(&mut Message);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}
