use std::time::{Duration, SystemTime};

use jiff::civil::date;
use jiff::tz::TimeZone;
use melosik_core::{AlarmSpec, BUILT_IN_SOUND, LmsAlarm};

use super::{Scheduler as Device, *};
use AlarmAction::{Ringing, *};
use AlarmInput::*;

#[path = "../tests/bench/mod.rs"]
mod bench;
use bench::Scheduler;

const MIN: Duration = Duration::from_secs(60);
const DELAY: Duration = Duration::from_secs(30);
const EVERY_DAY: [u8; 7] = [0, 1, 2, 3, 4, 5, 6];

fn paris() -> TimeZone {
    TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()
}

/// Local civil time in the test zone; a time in a gap or a fold takes the compatible instant.
fn at(y: i16, mo: i8, d: i8, h: i8, mi: i8) -> SystemTime {
    let ts = paris()
        .to_ambiguous_timestamp(date(y, mo, d).at(h, mi, 0, 0))
        .compatible()
        .unwrap();
    SystemTime::from(ts)
}

fn utc(y: i16, mo: i8, d: i8, h: i8, mi: i8) -> SystemTime {
    let ts = TimeZone::UTC
        .to_ambiguous_timestamp(date(y, mo, d).at(h, mi, 0, 0))
        .unambiguous()
        .unwrap();
    SystemTime::from(ts)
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

fn alarm(id: &str, h: u32, m: u32) -> LocalAlarm {
    LocalAlarm {
        id: id.into(),
        time_s: h * 3600 + m * 60,
        days: EVERY_DAY.to_vec(),
        enabled: true,
        repeat: true,
        volume: Some(70),
        url: None,
        station: None,
        shuffle: None,
    }
}

/// A scheduler that has booted at `now` with the server connected and silent.
fn booted(alarms: Vec<LocalAlarm>, now: SystemTime) -> Scheduler {
    let mut s = Scheduler::new(
        Saved {
            alarms,
            ..Saved::default()
        },
        cfg(),
        paris(),
    );
    s.on_input(Server { connected: true }, now);
    s.on_input(Boot, now);
    s
}

fn has(out: &[AlarmAction], a: &AlarmAction) -> bool {
    out.contains(a)
}

fn plays(out: &[AlarmAction]) -> bool {
    out.iter().any(|a| matches!(a, PlayLocal { .. }))
}

/// Ticks every `step` from `from` (excluded) to `to` (included) and gathers the actions.
fn run(s: &mut Scheduler, from: SystemTime, to: SystemTime, step: Duration) -> Vec<AlarmAction> {
    let mut out = Vec::new();
    let mut t = from + step;
    while t <= to {
        out.extend(s.on_input(Tick, t));
        t += step;
    }
    out
}

fn rings(out: &[AlarmAction]) -> usize {
    out.iter().filter(|a| **a == Ringing(true)).count()
}

#[test]
fn rings_at_local_time_on_selected_days_only() {
    // 2026-06-01 is a Monday.
    let mut weekdays = alarm("a", 7, 0);
    weekdays.days = vec![1, 2, 3, 4, 5];
    let start = at(2026, 5, 29, 0, 0);
    let mut s = booted(vec![weekdays], start);
    let mut fired = Vec::new();
    let mut t = start;
    while t < at(2026, 6, 3, 0, 0) {
        t += MIN;
        let out = s.on_input(Tick, t);
        if has(&out, &Ringing(true)) {
            fired.push(t);
            s.on_input(Stop, t);
        }
    }
    assert_eq!(
        fired,
        vec![
            at(2026, 5, 29, 7, 0),
            at(2026, 6, 1, 7, 0),
            at(2026, 6, 2, 7, 0)
        ]
    );
    assert_eq!(at(2026, 6, 1, 7, 0), utc(2026, 6, 1, 5, 0));
}

#[test]
fn alarm_without_days_never_rings() {
    let mut a = alarm("a", 7, 0);
    a.days.clear();
    let start = at(2026, 6, 1, 6, 0);
    let mut s = booted(vec![a], start);
    assert_eq!(rings(&run(&mut s, start, at(2026, 6, 9, 0, 0), MIN)), 0);
    assert_eq!(s.next_deadline(start), None);
}

#[test]
fn silent_server_gets_the_local_sound_after_the_delay() {
    let start = at(2026, 6, 1, 6, 59);
    let mut s = booted(vec![alarm("a", 7, 0)], start);
    let due = at(2026, 6, 1, 7, 0);
    let out = s.on_input(Tick, due);
    assert!(has(&out, &Ringing(true)));
    assert!(!plays(&out), "the server gets its chance first");
    assert!(!plays(
        &s.on_input(Tick, due + DELAY - Duration::from_secs(1))
    ));
    let out = s.on_input(Tick, due + DELAY);
    assert_eq!(out, vec![PlayLocal { volume: 70 }]);
    assert!(s.is_ringing());
}

#[test]
fn local_sound_without_volume_uses_the_configured_one() {
    let mut a = alarm("a", 7, 0);
    a.volume = None;
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![a], due - MIN);
    s.on_input(Tick, due);
    assert_eq!(
        s.on_input(Tick, due + DELAY),
        vec![PlayLocal { volume: 50 }]
    );
}

#[test]
fn local_sound_takes_the_alarm_volume_then_the_server_default() {
    let due = at(2026, 6, 1, 7, 0);
    for (own, volume) in [(None, 35), (Some(70), 70)] {
        let mut a = alarm("a", 7, 0);
        a.volume = own;
        let mut s = booted(vec![a], due - MIN);
        assert_eq!(s.on_input(DefaultVolume(35), due - MIN), vec![Persist]);
        assert_eq!(s.on_input(DefaultVolume(35), due - MIN), vec![]);
        let mut restarted = Scheduler::new(s.saved(), cfg(), paris());
        assert_eq!(restarted.default_volume(), Some(35));
        restarted.on_input(Server { connected: false }, due - MIN);
        restarted.on_input(Boot, due - MIN);
        let out = restarted.on_input(Tick, due);
        assert!(has(&out, &PlayLocal { volume }), "{out:?}");
    }
}

#[test]
fn a_default_volume_out_of_range_is_bounded() {
    let mut s = Scheduler::new(
        Saved {
            default_volume: Some(200),
            ..Saved::default()
        },
        cfg(),
        TimeZone::UTC,
    );
    assert_eq!(s.default_volume(), Some(100));
    s.on_input(DefaultVolume(0), at(2026, 6, 1, 7, 0));
    assert_eq!(s.default_volume(), Some(0));
    s.on_input(DefaultVolume(101), at(2026, 6, 1, 7, 0));
    assert_eq!(s.default_volume(), Some(100));
}

#[test]
fn an_alarm_sounds_from_its_ring_to_the_end_of_its_snooze() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 8, 0)], due - MIN);
    assert_eq!(s.current_id(), None);
    s.on_input(Tick, due);
    assert_eq!(s.current_id(), Some("a"));
    s.on_input(Snooze, due);
    assert_eq!((s.ringing(), s.current_id()), (None, Some("a")));
    s.on_input(Stop, due);
    assert_eq!(s.current_id(), None);
}

#[test]
fn an_alarm_keeps_its_id_from_a_minute_before_it_rings_to_the_end_of_its_snooze() {
    let second = Duration::from_secs(1);
    let due = at(2026, 6, 1, 7, 0);
    let mut off = alarm("off", 7, 0);
    off.enabled = false;
    let alarms = vec![alarm("a", 7, 0), alarm("b", 7, 1), off];
    let mut s = booted(alarms, due - 5 * MIN);
    let none: [&str; 0] = [];
    assert_eq!(s.kept_ids(due - 5 * MIN), none);
    assert_eq!(s.kept_ids(due - MIN - second), none);
    assert_eq!(s.kept_ids(due - MIN), ["a"]);
    assert_eq!(s.kept_ids(due - 30 * second), ["a"], "b has its own time");
    s.on_input(Tick, due);
    assert_eq!(s.kept_ids(due), ["a", "b"]);
    s.on_input(Snooze, due);
    assert_eq!(s.kept_ids(due), ["a", "b"]);
    s.on_input(Stop, due);
    assert_eq!(s.kept_ids(due), ["b"]);
}

#[test]
fn unreachable_server_rings_locally_at_once() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Server { connected: false }, due - MIN);
    let out = s.on_input(Tick, due);
    assert!(has(&out, &Ringing(true)));
    assert!(has(&out, &PlayLocal { volume: 70 }));
}

#[test]
fn server_lost_while_ringing_starts_the_local_sound() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    let out = s.on_input(Server { connected: false }, due + Duration::from_secs(5));
    assert_eq!(out, vec![PlayLocal { volume: 70 }]);
}

#[test]
fn without_the_server_the_local_sound_goes_on_over_a_stream_that_comes_and_goes() {
    let due = at(2026, 6, 1, 7, 0);
    let second = Duration::from_secs(1);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Server { connected: false }, due - MIN);
    let mut out = s.on_input(Tick, due);
    let mut t = due;
    for playing in [true, false, true, false, true] {
        t += second;
        out.extend(s.on_input(Player { playing }, t));
        out.extend(run(&mut s, t, t + 2 * second, second));
        t += 2 * second;
        assert_eq!(s.knob(), KnobOf::Ring, "the local sound is the one heard");
    }
    let sounds = |out: &[AlarmAction]| {
        let sound = |a: &&AlarmAction| matches!(a, PlayLocal { .. } | StopLocal);
        out.iter().filter(sound).cloned().collect::<Vec<_>>()
    };
    assert_eq!(sounds(&out), [PlayLocal { volume: 70 }]);

    let out = s.on_input(Server { connected: true }, t + second);
    assert_eq!(sounds(&out), [StopLocal]);
    assert_eq!(s.knob(), KnobOf::ServerRing);
}

#[test]
fn a_stream_still_heard_without_the_server_is_not_covered_until_it_runs_dry() {
    let due = at(2026, 6, 1, 7, 0);
    let second = Duration::from_secs(1);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Player { playing: true }, due - MIN);
    s.on_input(Server { connected: false }, due - second);
    let out = run(&mut s, due - second, due + MIN, second);
    assert_eq!(rings(&out), 1);
    assert!(!plays(&out), "{out:?}");
    assert_eq!(s.knob(), KnobOf::ServerRing);
    let out = s.on_input(Player { playing: false }, due + MIN);
    assert_eq!(out, [PlayLocal { volume: 70 }]);
}

#[test]
fn disabled_alarm_never_rings() {
    let mut a = alarm("a", 7, 0);
    a.enabled = false;
    let start = at(2026, 6, 1, 6, 0);
    let mut s = booted(vec![a], start);
    s.on_input(Server { connected: false }, start);
    let out = run(&mut s, start, at(2026, 6, 3, 0, 0), MIN);
    assert_eq!(rings(&out), 0);
    assert!(!plays(&out));
    assert_eq!(s.next_deadline(start), None);
}

#[test]
fn alarm_removed_by_the_server_stops_ringing_and_never_falls_back() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 9, 0)], due - MIN);
    s.on_input(Tick, due);
    let out = s.on_input(
        Synced(vec![alarm("b", 9, 0)]),
        due + Duration::from_secs(10),
    );
    assert!(has(&out, &Ringing(false)));
    assert!(has(&out, &Persist));
    let out = run(
        &mut s,
        due + Duration::from_secs(10),
        due + 30 * MIN,
        Duration::from_secs(5),
    );
    assert!(!plays(&out));
    assert_eq!(rings(&out), 0);
}

#[test]
fn alarm_disabled_while_playing_locally_stops_the_sound() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Tick, due + DELAY);
    let mut off = alarm("a", 7, 0);
    off.enabled = false;
    let out = s.on_input(Synced(vec![off]), due + MIN);
    assert_eq!(&out[..2], &[StopLocal, Ringing(false)]);
    assert_eq!(out.last(), Some(&Persist));
}

#[test]
fn alarm_disabled_while_snoozed_does_not_ring_again() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Snooze, due + MIN);
    let mut off = alarm("a", 7, 0);
    off.enabled = false;
    s.on_input(Synced(vec![off]), due + 2 * MIN);
    let out = run(&mut s, due + 2 * MIN, due + 30 * MIN, MIN);
    assert_eq!(rings(&out), 0);
}

#[test]
fn snoozed_alarm_removed_by_the_server_does_not_ring_again() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Snooze, due + MIN);
    s.on_input(Synced(Vec::new()), due + 2 * MIN);
    assert_eq!(rings(&run(&mut s, due + 2 * MIN, due + 30 * MIN, MIN)), 0);
}

#[test]
fn server_playing_at_the_fallback_keeps_the_local_sound_off() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Player { playing: true }, due + Duration::from_secs(3));
    let out = run(
        &mut s,
        due + Duration::from_secs(3),
        due + 10 * MIN,
        Duration::from_secs(1),
    );
    assert!(!plays(&out));
    assert!(s.is_ringing());
}

#[test]
fn server_starting_during_the_local_sound_stops_it() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    assert!(plays(&s.on_input(Tick, due + DELAY)));
    let out = s.on_input(Player { playing: true }, due + MIN);
    assert_eq!(out, vec![StopLocal]);
    assert!(s.is_ringing(), "the server stream is now the alarm");
}

#[test]
fn server_alarm_stopped_on_the_server_ends_the_ring_without_the_local_sound() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Player { playing: true }, due + Duration::from_secs(2));
    let out = s.on_input(ServerStop, due + 5 * MIN);
    assert_eq!(out, vec![Ringing(false), Persist]);
    s.on_input(Player { playing: false }, due + 5 * MIN);
    let out = run(
        &mut s,
        due + 5 * MIN,
        due + 30 * MIN,
        Duration::from_secs(5),
    );
    assert!(!plays(&out));
}

#[test]
fn server_alarm_started_just_before_ours_still_counts_as_the_server_alarm() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Player { playing: true }, due - DELAY);
    s.on_input(Tick, due);
    let out = s.on_input(ServerStop, due + MIN);
    assert_eq!(out, vec![Ringing(false), Persist]);
}

#[test]
fn server_alarm_that_goes_silent_gets_the_local_sound_until_it_comes_back() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Player { playing: true }, due + Duration::from_secs(2));
    let silent = due + 5 * MIN;
    assert_eq!(s.on_input(Player { playing: false }, silent), vec![]);
    assert!(!plays(&run(
        &mut s,
        silent,
        silent + DELAY - Duration::from_secs(1),
        Duration::from_secs(1),
    )));
    assert_eq!(
        s.on_input(Tick, silent + DELAY),
        vec![PlayLocal { volume: 70 }]
    );
    let back = silent + 2 * MIN;
    assert_eq!(s.on_input(Player { playing: true }, back), vec![StopLocal]);
    assert!(s.is_ringing());
}

#[test]
fn server_stop_of_a_silent_stream_is_not_an_answer() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Player { playing: true }, due + Duration::from_secs(2));
    let silent = due + 5 * MIN;
    s.on_input(Player { playing: false }, silent);
    assert_eq!(
        s.on_input(ServerStop, silent + Duration::from_secs(1)),
        vec![]
    );
    assert_eq!(
        s.on_input(Tick, silent + DELAY),
        vec![PlayLocal { volume: 70 }]
    );
}

#[test]
fn server_stop_of_a_radio_playing_before_the_ring_is_not_an_answer() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(
        Player { playing: true },
        due - DELAY - Duration::from_secs(1),
    );
    s.on_input(Tick, due);
    assert_eq!(s.on_input(ServerStop, due + MIN), vec![]);
    assert!(s.is_ringing());
}

#[test]
fn server_stop_without_a_ring_changes_nothing() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Player { playing: true }, due - 2 * MIN);
    assert_eq!(s.on_input(ServerStop, due - MIN), vec![]);
    s.on_input(Player { playing: false }, due - MIN);
    assert_eq!(rings(&s.on_input(Tick, due)), 1);
}

#[test]
fn server_stream_lost_with_the_server_gets_the_local_sound_at_once() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Player { playing: true }, due + Duration::from_secs(2));
    s.on_input(Server { connected: false }, due + 5 * MIN);
    let out = s.on_input(Player { playing: false }, due + 5 * MIN);
    assert_eq!(out, vec![PlayLocal { volume: 70 }]);
}

#[test]
fn radio_playing_before_the_ring_that_stops_gets_the_local_sound_after_the_delay() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(
        Player { playing: true },
        due - DELAY - Duration::from_secs(1),
    );
    s.on_input(Tick, due);
    let silent = due + 5 * MIN;
    s.on_input(Player { playing: false }, silent);
    assert!(!plays(
        &s.on_input(Tick, silent + DELAY - Duration::from_secs(1))
    ));
    assert_eq!(
        s.on_input(Tick, silent + DELAY),
        vec![PlayLocal { volume: 70 }]
    );
}

#[test]
fn snooze_rings_again_after_the_snooze_duration() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Tick, due + DELAY);
    let pressed = due + 2 * MIN;
    let out = s.on_input(Snooze, pressed);
    assert_eq!(&out[..2], &[StopLocal, Ringing(false)]);
    assert!(has(&out, &SetRtcWake(pressed + 9 * MIN)));
    assert!(!s.is_ringing());
    let quiet = run(
        &mut s,
        pressed,
        pressed + 9 * MIN - Duration::from_secs(1),
        Duration::from_secs(1),
    );
    assert_eq!(rings(&quiet), 0);
    let out = s.on_input(Tick, pressed + 9 * MIN);
    assert!(has(&out, &Ringing(true)));
    assert_eq!(
        s.on_input(Tick, pressed + 9 * MIN + DELAY),
        vec![PlayLocal { volume: 70 }]
    );
}

#[test]
fn a_volume_changed_during_the_snooze_is_the_one_that_rings() {
    let due = at(2026, 6, 1, 7, 0);
    for (own, default, plays) in [
        (Some(24), Some(35), 24),
        (None, Some(35), 35),
        (None, None, 50),
    ] {
        let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
        s.on_input(Tick, due);
        assert!(has(
            &s.on_input(Tick, due + DELAY),
            &PlayLocal { volume: 70 }
        ));
        let pressed = due + 2 * MIN;
        s.on_input(Snooze, pressed);
        let mut changed = alarm("a", 7, 0);
        changed.volume = own;
        s.on_input(Synced(vec![changed]), pressed + MIN);
        if let Some(v) = default {
            s.on_input(DefaultVolume(v), pressed + MIN);
        }
        s.on_input(Tick, pressed + 9 * MIN);
        assert_eq!(
            s.on_input(Tick, pressed + 9 * MIN + DELAY),
            vec![PlayLocal { volume: plays }]
        );
    }
}

#[test]
fn snooze_or_stop_outside_a_ring_does_nothing() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now);
    assert!(s.on_input(Snooze, now).is_empty());
    assert!(s.on_input(Stop, now).is_empty());
}

#[test]
fn stop_ends_the_ring_until_the_next_occurrence_without_disabling() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Tick, due + DELAY);
    let out = s.on_input(Stop, due + MIN);
    assert_eq!(out, vec![StopLocal, Ringing(false), Persist]);
    assert_eq!(s.next_deadline(due + MIN), Some(at(2026, 6, 2, 7, 0)));
    assert!(s.alarms()[0].enabled);
    let out = run(&mut s, due + MIN, at(2026, 6, 2, 6, 59), MIN);
    assert_eq!(rings(&out), 0);
    assert!(has(&s.on_input(Tick, at(2026, 6, 2, 7, 0)), &Ringing(true)));
}

#[test]
fn stop_during_snooze_cancels_the_snooze() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Snooze, due + MIN);
    let out = s.on_input(Stop, due + 2 * MIN);
    assert!(has(&out, &SetRtcWake(at(2026, 6, 2, 7, 0))));
    assert_eq!(rings(&run(&mut s, due + 2 * MIN, due + 60 * MIN, MIN)), 0);
}

#[test]
fn unanswered_ring_stops_after_the_maximum_duration() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Tick, due + DELAY);
    assert!(
        s.on_input(Tick, due + 60 * MIN - Duration::from_secs(1))
            .is_empty()
    );
    assert_eq!(
        s.on_input(Tick, due + 60 * MIN),
        vec![StopLocal, Ringing(false), Persist]
    );
    assert!(s.alarms()[0].enabled);
}

#[test]
fn one_off_alarm_rings_once_then_disables_itself() {
    let mut a = alarm("a", 7, 0);
    a.repeat = false;
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![a], due - MIN);
    let out = s.on_input(Tick, due);
    assert!(has(&out, &Persist));
    assert!(has(&out, &Ringing(true)));
    assert!(!s.saved().alarms[0].enabled);
    s.on_input(Stop, due + MIN);
    assert_eq!(rings(&run(&mut s, due + MIN, at(2026, 6, 9, 0, 0), MIN)), 0);
}

/// 2026-03-29: 02:00 CET jumps to 03:00 CEST.
#[test]
fn alarm_at_seven_rings_once_at_seven_on_the_spring_change_day() {
    let start = at(2026, 3, 28, 12, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], start);
    let mut fired = Vec::new();
    let mut t = start;
    while t < at(2026, 3, 30, 0, 0) {
        t += MIN;
        if has(&s.on_input(Tick, t), &Ringing(true)) {
            fired.push(t);
            s.on_input(Stop, t);
        }
    }
    assert_eq!(fired, vec![utc(2026, 3, 29, 5, 0)]);
}

/// 2026-10-25: 03:00 CEST goes back to 02:00 CET.
#[test]
fn alarm_at_seven_rings_once_at_seven_on_the_autumn_change_day() {
    let start = at(2026, 10, 24, 12, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], start);
    let mut fired = Vec::new();
    let mut t = start;
    while t < at(2026, 10, 26, 0, 0) {
        t += MIN;
        if has(&s.on_input(Tick, t), &Ringing(true)) {
            fired.push(t);
            s.on_input(Stop, t);
        }
    }
    assert_eq!(fired, vec![utc(2026, 10, 25, 6, 0)]);
}

#[test]
fn alarm_in_the_skipped_hour_rings_once_an_hour_later() {
    let start = at(2026, 3, 29, 0, 0);
    let mut s = booted(vec![alarm("a", 2, 30)], start);
    let out = run(&mut s, start, at(2026, 3, 29, 12, 0), MIN);
    assert_eq!(rings(&out), 1);
    assert_eq!(s.saved().last_fired, Some(secs(utc(2026, 3, 29, 1, 30))));
}

#[test]
fn alarm_in_the_repeated_hour_rings_the_first_time_only() {
    let start = at(2026, 10, 25, 0, 0);
    let mut s = booted(vec![alarm("a", 2, 30)], start);
    let mut fired = Vec::new();
    let mut t = start;
    while t < at(2026, 10, 25, 12, 0) {
        t += MIN;
        if has(&s.on_input(Tick, t), &Ringing(true)) {
            fired.push(t);
            s.on_input(Stop, t);
        }
    }
    assert_eq!(fired, vec![utc(2026, 10, 25, 0, 30)]);
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn clock_set_back_does_not_ring_the_same_occurrence_twice() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    assert!(has(&s.on_input(Tick, due), &Ringing(true)));
    s.on_input(Stop, due + MIN);
    let back = due - 5 * MIN;
    let out = run(&mut s, back, due + 10 * MIN, Duration::from_secs(30));
    assert_eq!(rings(&out), 0);
}

#[test]
fn clock_set_forward_past_the_alarm_rings_within_the_catch_up_window() {
    let mut s = booted(vec![alarm("a", 7, 0)], at(2026, 6, 1, 6, 55));
    assert!(has(&s.on_input(Tick, at(2026, 6, 1, 7, 8)), &Ringing(true)));
}

#[test]
fn clock_set_forward_far_past_the_alarm_does_not_ring_it() {
    let mut s = booted(vec![alarm("a", 7, 0)], at(2026, 6, 1, 6, 55));
    let out = s.on_input(Tick, at(2026, 6, 1, 7, 11));
    assert_eq!(rings(&out), 0);
    assert!(has(&out, &SetRtcWake(at(2026, 6, 2, 7, 0))));
}

#[test]
fn clock_change_recomputes_the_rtc_wake() {
    let mut s = booted(vec![alarm("a", 7, 0)], at(2026, 6, 1, 6, 0));
    let out = s.on_input(Tick, at(2026, 6, 1, 8, 0));
    assert!(has(&out, &SetRtcWake(at(2026, 6, 2, 7, 0))));
    let out = s.on_input(Tick, at(2026, 6, 1, 5, 0));
    assert!(has(&out, &SetRtcWake(at(2026, 6, 1, 7, 0))));
}

#[test]
fn restart_shortly_after_a_missed_alarm_catches_it_up() {
    let saved = Saved {
        alarms: vec![alarm("a", 7, 0)],
        ..Saved::default()
    };
    let mut s = Scheduler::new(saved, cfg(), paris());
    let out = s.on_input(Boot, at(2026, 6, 1, 7, 9));
    assert!(has(&out, &Ringing(true)));
    assert!(has(&out, &PlayLocal { volume: 70 }), "no server yet");
}

#[test]
fn restart_long_after_a_missed_alarm_does_not_ring() {
    let saved = Saved {
        alarms: vec![alarm("a", 7, 0)],
        ..Saved::default()
    };
    let mut s = Scheduler::new(saved, cfg(), paris());
    let out = s.on_input(Boot, at(2026, 6, 1, 7, 11));
    assert_eq!(rings(&out), 0);
}

#[test]
fn restart_after_an_alarm_that_rang_does_not_ring_it_again() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Stop, due + MIN);
    let mut again = Scheduler::new(s.saved(), cfg(), paris());
    assert_eq!(rings(&again.on_input(Boot, due + 2 * MIN)), 0);
}

/// The app stops, and starts again at `now` from what the file holds.
fn restarted(s: &Scheduler, now: SystemTime) -> (Scheduler, Vec<AlarmAction>) {
    let text = toml::to_string(&s.saved()).unwrap();
    let mut again = Scheduler::new(toml::from_str(&text).unwrap(), cfg(), paris());
    let out = again.on_input(Boot, now);
    (again, out)
}

fn ringing_at(due: SystemTime) -> Scheduler {
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    assert!(has(&s.on_input(Tick, due), &Ringing(true)));
    s
}

#[test]
fn a_ring_in_progress_rings_again_at_once_after_a_restart() {
    let due = at(2026, 6, 1, 7, 0);
    // Later than the catch-up window: a ring already started has its own length.
    let now = due + 60 * MIN - Duration::from_secs(1);
    let (s, out) = restarted(&ringing_at(due), now);
    assert_eq!(out[..2], [Ringing(true), PlayLocal { volume: 70 }]);
    assert_eq!(s.current_id(), Some("a"));
    assert!(!has(&out, &Persist), "the file already says it: {out:?}");
}

#[test]
fn a_ring_due_longer_ago_than_its_length_does_not_ring_after_a_restart() {
    let due = at(2026, 6, 1, 7, 0);
    let (s, out) = restarted(&ringing_at(due), due + 60 * MIN);
    assert_eq!(out, [SetRtcWake(at(2026, 6, 2, 7, 0)), Persist]);
    assert_eq!(s.saved().ring, None);
    assert_eq!(s.current_id(), None);
}

#[test]
fn restarts_do_not_lengthen_a_ring() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = ringing_at(due);
    for m in [20, 40, 55] {
        let (again, out) = restarted(&s, due + m * MIN);
        assert_eq!(rings(&out), 1);
        s = again;
    }
    let last = due + 60 * MIN - Duration::from_secs(1);
    assert!(!has(&s.on_input(Tick, last), &Ringing(false)));
    let out = s.on_input(Tick, due + 60 * MIN);
    assert_eq!(out, [StopLocal, Ringing(false), Persist]);
}

#[test]
fn a_snooze_goes_on_after_a_restart_and_wakes_the_board_at_its_end() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = ringing_at(due);
    let out = s.on_input(Snooze, due + MIN);
    assert_eq!(out.last(), Some(&Persist));
    let (mut s, out) = restarted(&s, due + 5 * MIN);
    assert_eq!(out, [SetRtcWake(due + 10 * MIN)]);
    assert!(s.is_snoozed());
    assert_eq!(rings(&s.on_input(Tick, due + 10 * MIN - DELAY)), 0);
    assert_eq!(rings(&s.on_input(Tick, due + 10 * MIN)), 1);
}

#[test]
fn a_snooze_that_ended_during_the_stop_rings_at_once() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = ringing_at(due);
    s.on_input(Snooze, due);
    let now = due + 69 * MIN - Duration::from_secs(1);
    let (mut again, out) = restarted(&s, now);
    assert_eq!(out[..2], [Ringing(true), PlayLocal { volume: 70 }]);
    let out = again.on_input(Tick, due + 69 * MIN);
    assert!(has(&out, &Ringing(false)), "counted from the end: {out:?}");
    let (_, out) = restarted(&s, due + 69 * MIN);
    assert_eq!(rings(&out), 0);
}

#[test]
fn a_ring_after_a_snooze_goes_on_after_a_restart() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = ringing_at(due);
    s.on_input(Snooze, due + 58 * MIN);
    let out = s.on_input(Tick, due + 67 * MIN);
    assert_eq!(rings(&out), 1);
    assert!(
        !has(&out, &Persist),
        "the end of the snooze says it: {out:?}"
    );
    let (s, out) = restarted(&s, due + 68 * MIN);
    assert_eq!(rings(&out), 1);
    assert_eq!(s.ring.as_ref().unwrap().due, due);
}

#[test]
fn an_answered_or_ended_ring_does_not_ring_after_a_restart() {
    let due = at(2026, 6, 1, 7, 0);
    let mut stopped = ringing_at(due);
    let out = stopped.on_input(Stop, due + MIN);
    assert_eq!(out.last(), Some(&Persist));
    let mut snoozed = ringing_at(due);
    snoozed.on_input(Snooze, due + MIN);
    let out = snoozed.on_input(Stop, due + MIN);
    assert_eq!(out.last(), Some(&Persist));
    let mut ended = ringing_at(due);
    ended.on_input(Tick, due + 60 * MIN);
    for (s, now) in [
        (stopped, due + 2 * MIN),
        (snoozed, due + 2 * MIN),
        (ended, due + 61 * MIN),
    ] {
        assert_eq!(s.saved().ring, None);
        let (_, out) = restarted(&s, now);
        assert_eq!(out, [SetRtcWake(at(2026, 6, 2, 7, 0))]);
    }
}

#[test]
fn the_ring_of_an_alarm_gone_or_off_does_not_go_on_after_a_restart() {
    let due = at(2026, 6, 1, 7, 0);
    let now = due + MIN;
    let rang = ringing_at(due).saved();
    let gone = Saved {
        alarms: vec![alarm("b", 8, 0)],
        ..rang.clone()
    };
    let mut off = rang.clone();
    off.alarms[0].enabled = false;
    let all_off = Saved {
        alarms_on: false,
        ..rang
    };
    for saved in [gone, off, all_off] {
        let mut s = Scheduler::new(saved, cfg(), paris());
        let out = s.on_input(Boot, now);
        assert_eq!(rings(&out), 0, "{out:?}");
        assert_eq!(out.last(), Some(&Persist));
        assert_eq!(s.current_id(), None);
    }
}

#[test]
fn a_one_shot_disabled_by_its_own_ring_still_goes_on_after_a_restart() {
    let due = at(2026, 6, 1, 7, 0);
    let mut once = alarm("a", 7, 0);
    once.repeat = false;
    let mut s = booted(vec![once], due - MIN);
    s.on_input(Tick, due);
    assert!(!s.saved().alarms[0].enabled);
    let (_, out) = restarted(&s, due + 2 * MIN);
    assert_eq!(rings(&out), 1);
    s.on_input(Snooze, due + 2 * MIN);
    let (_, out) = restarted(&s, due + 3 * MIN);
    assert_eq!(out, [SetRtcWake(due + 11 * MIN)]);
}

#[test]
fn an_alarm_due_during_the_stop_takes_the_place_of_the_ring_in_progress() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 7, 5)], due - MIN);
    s.on_input(Tick, due);
    let (s, out) = restarted(&s, due + 6 * MIN);
    assert_eq!(rings(&out), 1);
    assert_eq!(s.current_id(), Some("b"));
}

#[test]
fn a_built_in_ring_goes_on_as_one_after_a_restart() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![built_in("a", 7, 0)], due - MIN);
    s.on_input(Tick, due);
    let (mut s, out) = restarted(&s, due + MIN);
    assert_eq!(out[..2], [Ringing(true), PauseStream]);
    s.on_input(Server { connected: true }, due + MIN);
    let out = s.on_input(Player { playing: true }, due + 2 * MIN);
    assert!(!has(&out, &StopLocal), "{out:?}");
}

#[test]
fn the_server_music_replaces_the_local_sound_of_a_ring_that_goes_on() {
    let due = at(2026, 6, 1, 7, 0);
    let (mut s, _) = restarted(&ringing_at(due), due + MIN);
    s.on_input(Server { connected: true }, due + MIN);
    let out = s.on_input(Player { playing: true }, due + 2 * MIN);
    assert!(has(&out, &StopLocal));
}

#[test]
fn the_list_of_the_server_ends_a_ring_that_goes_on() {
    let due = at(2026, 6, 1, 7, 0);
    for input in [Synced(Vec::new()), AlarmsOn(false), Deleted("a".into())] {
        let (mut s, _) = restarted(&ringing_at(due), due + MIN);
        let out = s.on_input(input, due + MIN);
        assert!(has(&out, &Ringing(false)), "{out:?}");
        assert_eq!(s.saved().ring, None);
    }
}

#[test]
fn a_ring_is_written_when_it_changes_and_not_at_every_tick() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = ringing_at(due);
    let out = run(&mut s, due, due + 30 * MIN, Duration::from_secs(1));
    assert!(!has(&out, &Persist), "{out:?}");
    s.on_input(Snooze, due + 30 * MIN);
    let out = run(&mut s, due + 30 * MIN, due + 38 * MIN, MIN);
    assert_eq!(out, []);
    let copy = LocalAlarm {
        volume: None,
        ..alarm("a2", 7, 0)
    };
    s.on_input(Synced(vec![copy]), due + 38 * MIN);
    assert_eq!(s.saved().ring.unwrap().id, "a2");
}

#[test]
fn a_small_step_back_of_the_clock_only_delays_a_ring_after_a_restart() {
    let due = at(2026, 6, 10, 7, 0);
    let (mut s, _) = restarted(&ringing_at(due), due - 5 * MIN);
    assert!(s.is_snoozed());
    assert_eq!(rings(&run(&mut s, due - 5 * MIN, due + 5 * MIN, MIN)), 1);
}

/// What a clock gives when it lost the time.
fn lost() -> SystemTime {
    SystemTime::UNIX_EPOCH + 5 * MIN
}

fn one_shot_ringing_at(due: SystemTime) -> Scheduler {
    let mut once = alarm("a", 7, 0);
    once.repeat = false;
    let mut s = booted(vec![once], due - MIN);
    assert_eq!(rings(&s.on_input(Tick, due)), 1);
    s
}

fn snoozed_at(due: SystemTime, now: SystemTime) -> Scheduler {
    let mut s = ringing_at(due);
    s.on_input(Snooze, now);
    s
}

#[test]
fn a_ring_waits_in_the_file_for_a_clock_that_lost_the_time() {
    let due = at(2026, 6, 10, 7, 0);
    for s in [ringing_at(due), snoozed_at(due, due + MIN)] {
        let (mut again, mut out) = restarted(&s, lost());
        assert!(!again.is_snoozed());
        assert_eq!(again.current_id(), Some("a"));
        out.extend(run(&mut again, lost(), lost() + 5 * MIN, MIN));
        assert_eq!(rings(&out), 0);
        let wakes = |a: &&AlarmAction| matches!(a, SetRtcWake(_));
        assert_eq!(out.iter().filter(wakes).count(), 1, "its alarm: {out:?}");
        assert!(!has(&out, &Persist), "{out:?}");
        assert_eq!(again.saved(), s.saved());
        let (again, _) = restarted(&again, lost());
        assert_eq!(again.saved(), s.saved());
    }
}

#[test]
fn a_ring_goes_on_once_the_clock_is_set_after_a_restart() {
    let due = at(2026, 6, 10, 7, 0);
    // Five minutes later, the catch-up could ring the same time as well.
    for late in [5 * MIN, 20 * MIN, 60 * MIN - Duration::from_secs(1)] {
        for s in [ringing_at(due), one_shot_ringing_at(due)] {
            let (mut s, _) = restarted(&s, lost());
            let mut out = s.on_input(Tick, due + late);
            assert_eq!(out[..2], [Ringing(true), PlayLocal { volume: 70 }]);
            s.on_input(Stop, due + late);
            out.extend(run(&mut s, due + late, due + late + 15 * MIN, MIN));
            assert_eq!(rings(&out), 1);
        }
    }
}

#[test]
fn a_ring_over_when_the_clock_is_set_does_not_go_on() {
    let due = at(2026, 6, 10, 7, 0);
    for late in [60 * MIN, 120 * MIN] {
        let (mut s, _) = restarted(&ringing_at(due), lost());
        let out = s.on_input(Tick, due + late);
        assert_eq!(out, [SetRtcWake(at(2026, 6, 11, 7, 0)), Persist]);
        assert_eq!(s.saved().ring, None);
    }
}

#[test]
fn a_snooze_goes_on_once_the_clock_is_set_after_a_restart() {
    let due = at(2026, 6, 10, 7, 0);
    let (mut s, _) = restarted(&snoozed_at(due, due + MIN), lost());
    let out = s.on_input(Tick, due + 5 * MIN);
    assert_eq!(out, [SetRtcWake(due + 10 * MIN)]);
    assert!(s.is_snoozed());
    assert_eq!(rings(&run(&mut s, due + 5 * MIN, due + 20 * MIN, MIN)), 1);
}

#[test]
fn a_ring_that_waits_for_the_clock_ends_with_its_alarm() {
    let due = at(2026, 6, 10, 7, 0);
    for input in [Synced(Vec::new()), AlarmsOn(false), Deleted("a".into())] {
        for s in [ringing_at(due), one_shot_ringing_at(due)] {
            let (mut s, _) = restarted(&s, lost());
            s.on_input(input.clone(), lost());
            assert_eq!(s.saved().ring, None, "{input:?}");
            assert_eq!(rings(&s.on_input(Tick, due + MIN)), 0, "{input:?}");
        }
    }
}

#[test]
fn a_new_ring_replaces_the_one_that_waits_for_the_clock() {
    let due = at(2026, 6, 10, 7, 0);
    let (mut s, _) = restarted(&ringing_at(due), lost());
    s.on_input(Synced(vec![alarm("a", 7, 0), alarm("b", 9, 0)]), lost());
    let other = at(1970, 1, 1, 9, 0);
    assert_eq!(rings(&run(&mut s, other - MIN, other, MIN)), 1);
    s.on_input(Stop, other);
    assert_eq!(s.saved().ring, None);
    assert_eq!(rings(&s.on_input(Tick, due + 20 * MIN)), 0);
}

#[test]
fn a_ring_that_waits_for_the_clock_follows_its_alarm_under_a_new_id() {
    let due = at(2026, 6, 10, 7, 0);
    let (mut s, _) = restarted(&ringing_at(due), lost());
    s.on_input(Synced(vec![alarm("a2", 7, 0)]), lost());
    assert_eq!(s.saved().ring.unwrap().id, "a2");
    assert_eq!(rings(&s.on_input(Tick, due + 20 * MIN)), 1);
}

#[test]
fn a_restored_ring_whose_time_is_over_once_the_clock_is_set_does_not_ring() {
    let due = at(2026, 6, 10, 7, 0);
    for (late, expected) in [(59 * MIN, 1), (60 * MIN, 0)] {
        let (mut s, _) = restarted(&ringing_at(due), due - 5 * MIN);
        let out = s.on_input(Tick, due + late);
        assert_eq!(rings(&out), expected);
        assert_eq!(s.is_ringing(), expected == 1);
    }
}

#[test]
fn a_snooze_of_this_run_rings_however_late_the_clock_makes_it() {
    let due = at(2026, 6, 10, 7, 0);
    let mut s = snoozed_at(due, due);
    assert_eq!(rings(&s.on_input(Tick, due + 180 * MIN)), 1);
}

#[test]
fn an_alarm_answered_before_the_clock_lost_the_time_does_not_ring_again() {
    let due = at(2026, 6, 10, 7, 0);
    let mut s = ringing_at(due);
    s.on_input(Stop, due + MIN);
    let (mut again, mut out) = restarted(&s, lost());
    assert_eq!(again.saved(), s.saved());
    out.extend(again.on_input(Tick, due + 5 * MIN));
    out.extend(run(&mut again, due + 5 * MIN, due + 15 * MIN, MIN));
    assert_eq!(rings(&out), 0);
    assert!(!has(&out, &Persist), "{out:?}");
}

#[test]
fn an_alarm_rings_at_the_time_a_clock_days_ahead_already_rang_it() {
    // A Thursday, rung by a clock that is then set back to the Monday before.
    let due = at(2026, 6, 4, 7, 0);
    let monday = at(2026, 6, 1, 12, 0);
    let thursdays = |repeat| {
        let mut a = alarm("a", 7, 0);
        a.days = vec![4];
        a.repeat = repeat;
        let mut s = booted(vec![a], due - MIN);
        assert_eq!(rings(&s.on_input(Tick, due)), 1);
        s
    };
    let mut stopped = thursdays(true);
    stopped.on_input(Stop, due);
    let mut snoozed = thursdays(true);
    snoozed.on_input(Snooze, due);
    for s in [stopped, snoozed, thursdays(true), thursdays(false)] {
        let (mut s, out) = restarted(&s, monday);
        assert_eq!(rings(&out), 0);
        assert_eq!(rings(&run(&mut s, monday, due - MIN, MIN)), 0);
        assert_eq!(rings(&run(&mut s, due - MIN, due + 30 * MIN, MIN)), 1);
        assert_eq!(s.ring.as_ref().unwrap().from, due);
    }
}

#[test]
fn an_alarm_caught_up_later_than_its_whole_length_still_rings() {
    let short = AlarmConfig {
        ring_max: 5 * MIN,
        ..cfg()
    };
    let due = at(2026, 6, 1, 7, 0);
    let saved = Saved {
        alarms: vec![alarm("a", 7, 0)],
        ..Saved::default()
    };
    let mut s = Scheduler::new(saved, short, paris());
    let now = due + 9 * MIN;
    let out = s.on_input(Boot, now);
    assert_eq!((rings(&out), has(&out, &Ringing(false))), (1, false));
    assert!(!has(&s.on_input(Tick, now + 4 * MIN), &Ringing(false)));
    assert!(has(&s.on_input(Tick, now + 5 * MIN), &Ringing(false)));
}

#[test]
fn a_file_without_a_ring_loads_and_an_older_app_skips_the_one_it_does_not_know() {
    let old = "version = 1\nlast_fired = 1780290000\n\
               [[alarms]]\nid = \"a\"\ntime_s = 25200\nenabled = true\nrepeat = true\n";
    let back: Saved = toml::from_str(old).unwrap();
    assert_eq!(back.ring, None);
    let text = toml::to_string(&ringing_at(at(2026, 6, 1, 7, 0)).saved()).unwrap();
    assert!(text.contains("[ring]"), "{text}");
    assert!(text.starts_with("version = 1"), "{text}");
    let unknown: Saved = toml::from_str(&format!("{old}\n[later]\nx = 1\n")).unwrap();
    assert_eq!(unknown, back);
}

#[test]
fn every_boot_arms_the_rtc_even_when_nothing_changed() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now);
    assert!(s.on_input(Tick, now + MIN).is_empty());
    assert_eq!(
        s.on_input(Boot, now + MIN),
        vec![SetRtcWake(at(2026, 6, 1, 7, 0))]
    );
}

#[test]
fn no_alarm_clears_the_rtc_wake() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = Scheduler::new(Saved::default(), cfg(), paris());
    assert_eq!(s.on_input(Boot, now), vec![ClearRtcWake]);
    let out = s.on_input(Synced(vec![alarm("a", 7, 0)]), now);
    assert_eq!(out, vec![SetRtcWake(at(2026, 6, 1, 7, 0)), Persist]);
    let out = s.on_input(Synced(Vec::new()), now);
    assert_eq!(out, vec![ClearRtcWake, Persist]);
}

#[test]
fn same_alarms_from_the_server_change_nothing() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now);
    assert!(s.on_input(Synced(vec![alarm("a", 7, 0)]), now).is_empty());
}

#[test]
fn rtc_error_is_retried_after_a_minute_not_on_every_tick() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now);
    assert!(s.on_input(RtcFailed, now).is_empty());
    assert!(
        s.on_input(Tick, now + RTC_RETRY - Duration::from_secs(1))
            .is_empty()
    );
    assert_eq!(
        s.on_input(Tick, now + RTC_RETRY),
        vec![SetRtcWake(at(2026, 6, 1, 7, 0))]
    );
}

/// The board sets its RTC with its clock: the wake written before may be lost or wrong, and one
/// that was refused is worth asking at once.
#[test]
fn a_set_clock_or_another_zone_arms_the_wake_again_at_once() {
    let now = at(2026, 6, 1, 3, 0);
    let wake = SetRtcWake(at(2026, 6, 1, 7, 0));
    let mut s = booted(vec![alarm("a", 7, 0)], now);
    assert_eq!(
        s.on_input(ClockSet { by_hand: true }, now),
        vec![wake.clone()]
    );
    assert!(s.on_input(Tick, now).is_empty());
    for input in [ClockSet { by_hand: false }, Zone(paris())] {
        s.on_input(RtcFailed, now);
        assert_eq!(s.on_input(input, now), vec![wake.clone()]);
    }
    let back = at(2026, 5, 20, 3, 0);
    let out = s.on_input(ClockSet { by_hand: true }, back);
    assert_eq!(out, vec![SetRtcWake(at(2026, 5, 20, 7, 0))]);
}

#[test]
fn an_rtc_retry_set_before_the_clock_went_back_is_not_waited_for() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now);
    s.on_input(RtcFailed, now);
    let back = at(2026, 5, 20, 3, 0);
    assert_eq!(
        s.on_input(Tick, back),
        vec![SetRtcWake(at(2026, 5, 20, 7, 0))]
    );
}

#[test]
fn next_deadline_is_the_earliest_of_alarms_and_snooze() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 7, 5)], due - MIN);
    assert_eq!(s.next_deadline(due - MIN), Some(due));
    s.on_input(Tick, due);
    s.on_input(Snooze, due);
    assert_eq!(s.next_deadline(due), Some(due + 5 * MIN));
    s.on_input(Synced(vec![alarm("a", 7, 0), alarm("b", 7, 15)]), due);
    assert_eq!(s.next_deadline(due), Some(due + 9 * MIN));
}

#[test]
fn a_new_occurrence_replaces_the_current_ring() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 7, 1)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Tick, due + DELAY);
    let out = s.on_input(Tick, due + MIN);
    assert_eq!(out[..3], [StopLocal, Ringing(false), Ringing(true)]);
    assert_eq!(out.last(), Some(&Persist));
}

#[test]
fn saved_file_round_trips_through_toml() {
    let mut s = booted(vec![alarm("a", 7, 0)], at(2026, 6, 1, 6, 59));
    s.on_input(Tick, at(2026, 6, 1, 7, 0));
    let text = toml::to_string(&s.saved()).unwrap();
    let back: Saved = toml::from_str(&text).unwrap();
    assert_eq!(back, s.saved());
    assert_eq!(back.version, FILE_VERSION);
    let minimal: Saved = toml::from_str("version = 1").unwrap();
    assert_eq!(minimal, Saved::default());
}

#[test]
fn server_alarm_converts_to_a_local_alarm() {
    let lms = LmsAlarm {
        id: "x1".into(),
        station: None,
        spec: AlarmSpec {
            time: Duration::from_secs(86_400 + 6 * 3600 + 30 * 60),
            days: vec![1, 3, 9],
            enabled: true,
            repeat: false,
            volume: Some(130),
            url: None,
            shuffle: None,
            picked: None,
        },
    };
    assert_eq!(
        LocalAlarm::from(&lms),
        LocalAlarm {
            id: "x1".into(),
            time_s: 6 * 3600 + 30 * 60,
            days: vec![1, 3],
            enabled: true,
            repeat: false,
            volume: Some(100),
            url: None,
            station: None,
            shuffle: None,
        }
    );
}

#[test]
fn a_local_alarm_gives_back_the_server_alarm_with_its_url() {
    let lms = LmsAlarm {
        id: "x2".into(),
        station: None,
        spec: AlarmSpec {
            time: Duration::from_secs(7 * 3600 + 15 * 60),
            days: vec![1, 2, 3, 4, 5],
            enabled: false,
            repeat: true,
            volume: None,
            shuffle: Some(1),
            url: Some("http://radio.example/nova".into()),
            picked: None,
        },
    };
    let local = LocalAlarm::from(&lms);
    assert_eq!(local.url.as_deref(), Some("http://radio.example/nova"));
    assert_eq!(LmsAlarm::from(&local), lms);
}

#[test]
fn due_alarm_asks_for_the_sound_before_the_disk() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - MIN);
    s.on_input(Server { connected: false }, due - MIN);
    let out = s.on_input(Tick, due);
    assert_eq!(&out[..2], &[Ringing(true), PlayLocal { volume: 70 }]);
    assert_eq!(out.last(), Some(&Persist));
    assert_eq!(out.iter().filter(|a| **a == Persist).count(), 1);
}

#[test]
fn last_ring_stamped_by_a_clock_a_year_ahead_blocks_no_alarm() {
    let ahead = at(2027, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], ahead - MIN);
    assert!(has(&s.on_input(Tick, ahead), &Ringing(true)));
    s.on_input(Stop, ahead);
    let back = at(2026, 6, 1, 12, 0);
    s.on_input(Tick, back);
    assert_eq!(s.saved().last_fired, None);
    let next = at(2026, 6, 2, 7, 0);
    assert_eq!(rings(&run(&mut s, back, next, MIN)), 1);
    s.on_input(Tick, next + MIN);
    assert_eq!(s.saved().last_fired, Some(secs(next)));

    let mut stale = Saved {
        alarms: vec![alarm("a", 7, 0)],
        ..Saved::default()
    };
    stale.last_fired = Some(secs(ahead));
    let mut s = Scheduler::new(stale, cfg(), paris());
    s.on_input(Boot, back);
    s.on_input(Server { connected: true }, back);
    assert_eq!(rings(&run(&mut s, back, next, MIN)), 1);
}

#[test]
fn last_ring_within_a_day_ahead_is_kept() {
    let now = at(2026, 6, 1, 12, 0);
    let mut saved = Saved {
        alarms: vec![alarm("a", 7, 0)],
        ..Saved::default()
    };
    saved.last_fired = Some(secs(now + FUTURE_SLACK));
    let mut s = Scheduler::new(saved, cfg(), paris());
    assert!(!has(&s.on_input(Boot, now), &Persist));
    assert_eq!(s.saved().last_fired, Some(secs(now + FUTURE_SLACK)));
}

#[test]
fn new_time_zone_moves_the_due_time_and_the_rtc_wake() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now);
    let out = s.on_input(Zone(TimeZone::UTC), now);
    assert_eq!(out, vec![SetRtcWake(utc(2026, 6, 1, 7, 0))]);
    assert!(s.on_input(Tick, at(2026, 6, 1, 7, 0)).is_empty());
    assert!(has(
        &s.on_input(Tick, utc(2026, 6, 1, 7, 0)),
        &Ringing(true)
    ));
}

#[test]
fn the_station_name_survives_the_file_and_an_old_file_has_none() {
    let mut named = alarm("a", 7, 0);
    named.url = Some("http://radio.example/nova".into());
    named.station = Some("Radio Nova".into());
    let saved = Saved {
        alarms: vec![named.clone()],
        ..Saved::default()
    };
    let back: Saved = toml::from_str(&toml::to_string(&saved).unwrap()).unwrap();
    assert_eq!(back.alarms, vec![named.clone()]);
    assert_eq!(LocalAlarm::from(&LmsAlarm::from(&named)), named);

    let old =
        "version = 1\n[[alarms]]\nid = \"a\"\ntime_s = 25200\nenabled = true\nrepeat = true\n";
    let back: Saved = toml::from_str(old).unwrap();
    assert_eq!(back.alarms[0].station, None);
}

#[test]
fn a_known_url_gives_its_station_name() {
    let mut nameless = alarm("a", 6, 0);
    nameless.url = Some("http://radio.example/nova".into());
    let mut named = alarm("b", 7, 0);
    named.url = Some("http://radio.example/nova".into());
    named.station = Some("Radio Nova".into());
    let mut other = alarm("c", 8, 0);
    other.url = Some("http://radio.example/fip".into());
    other.station = Some("FIP".into());
    let known = [nameless, named, other];
    assert_eq!(
        station_for(&known, "http://radio.example/nova"),
        Some("Radio Nova")
    );
    assert_eq!(station_for(&known, "http://radio.example/fip"), Some("FIP"));
    assert_eq!(station_for(&known, "http://radio.example/none"), None);
    assert_eq!(station_for(&known[..1], "http://radio.example/nova"), None);
}

#[test]
fn the_next_ring_and_the_ringing_alarm_carry_their_station() {
    let now = at(2026, 6, 1, 6, 0);
    let mut first = alarm("a", 7, 0);
    first.station = Some("Radio Nova".into());
    let mut s = booted(vec![first, alarm("b", 8, 0)], now);
    let next = s.upcoming(now).unwrap();
    assert_eq!(next.station.as_deref(), Some("Radio Nova"));
    assert_eq!(s.ringing(), None);

    assert!(has(&s.on_input(Tick, at(2026, 6, 1, 7, 0)), &Ringing(true)));
    assert_eq!(s.current_id(), Some("a"));
    let after = s.upcoming(at(2026, 6, 1, 7, 30)).unwrap();
    assert_eq!(after.station, None);
}

fn nova(id: &str, station: Option<&str>) -> LocalAlarm {
    LocalAlarm {
        url: Some("http://radio.example/nova".into()),
        station: station.map(str::to_owned),
        ..alarm(id, 7, 0)
    }
}

#[test]
fn a_sync_without_names_keeps_the_stored_ones() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![nova("a", Some("Radio Nova"))], now);
    assert!(s.on_input(Synced(vec![nova("a", None)]), now).is_empty());
    assert_eq!(s.alarms[0].station.as_deref(), Some("Radio Nova"));
}

#[test]
fn names_fill_only_unnamed_alarms_of_their_url() {
    let now = at(2026, 6, 1, 3, 0);
    let mut other = nova("b", None);
    other.url = Some("http://radio.example/fip".into());
    let mut s = booted(vec![nova("a", None), nova("c", Some("Kept")), other], now);
    let pair = (
        "http://radio.example/nova".to_owned(),
        "Radio Nova".to_owned(),
    );
    let out = s.on_input(Named(vec![pair.clone()]), now);
    assert!(out.contains(&Persist));
    assert_eq!(s.alarms[0].station.as_deref(), Some("Radio Nova"));
    assert_eq!(s.alarms[1].station.as_deref(), Some("Kept"));
    assert_eq!(s.alarms[2].station, None);
    assert!(!s.on_input(Named(vec![pair]), now).contains(&Persist));
}

#[test]
fn names_arriving_after_a_switch_keep_the_new_state() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![nova("a", None)], now);
    let mut off = nova("a", None);
    off.enabled = false;
    s.on_input(Synced(vec![off]), now);
    let pair = (
        "http://radio.example/nova".to_owned(),
        "Radio Nova".to_owned(),
    );
    s.on_input(Named(vec![pair]), now);
    assert!(!s.alarms[0].enabled);
    assert_eq!(s.alarms[0].station.as_deref(), Some("Radio Nova"));
}

fn heard(s: &Scheduler) -> Option<RingSound> {
    s.ringing().map(|r| r.sound)
}

#[test]
fn a_deleted_alarm_stops_ringing_and_the_next_one_still_rings() {
    let now = at(2026, 6, 1, 7, 0);
    for local in [false, true] {
        let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 8, 0)], now - MIN);
        s.on_input(Tick, now);
        if local {
            assert!(plays(&s.on_input(Tick, now + DELAY)));
        }
        assert_eq!(s.current_id(), Some("a"));
        let out = s.on_input(Deleted("a".into()), now + DELAY);
        assert!(has(&out, &Ringing(false)), "{local}: {out:?}");
        assert_eq!(has(&out, &StopLocal), local, "{out:?}");
        assert!(has(&out, &Persist), "{local}: {out:?}");
        assert_eq!(s.saved().alarms, [alarm("b", 8, 0)]);
        assert_eq!(s.current_id(), None);
        assert_eq!(rings(&run(&mut s, now + MIN, now + 59 * MIN, MIN)), 0);
        assert!(has(&s.on_input(Tick, at(2026, 6, 1, 8, 0)), &Ringing(true)));
    }
}

#[test]
fn a_deleted_snoozed_alarm_does_not_ring_again_and_the_wake_is_cleared() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now - MIN);
    s.on_input(Tick, now);
    s.on_input(Snooze, now);
    assert_eq!(s.current_id(), Some("a"));
    let out = s.on_input(Deleted("a".into()), now + MIN);
    assert!(has(&out, &ClearRtcWake), "{out:?}");
    assert_eq!(s.current_id(), None);
    assert_eq!(s.upcoming(now + MIN), None);
    let day = Duration::from_secs(25 * 3600);
    assert_eq!(rings(&run(&mut s, now + MIN, now + day, MIN)), 0);
}

#[test]
fn deleting_another_alarm_leaves_the_ring_and_an_unknown_id_changes_nothing() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 8, 0)], now - MIN);
    s.on_input(Tick, now);
    assert_eq!(s.on_input(Deleted("gone".into()), now), vec![]);
    let out = s.on_input(Deleted("b".into()), now);
    assert!(!has(&out, &Ringing(false)), "{out:?}");
    assert_eq!(s.current_id(), Some("a"));
}

#[test]
fn a_deletion_moves_the_wake_and_a_list_read_across_it_does_not_bring_the_alarm_back() {
    let now = at(2026, 6, 1, 6, 0);
    let both = || vec![alarm("a", 7, 0), alarm("b", 8, 0)];
    let mut s = booted(both(), now);
    let out = s.on_input(Deleted("a".into()), now);
    assert!(has(&out, &SetRtcWake(at(2026, 6, 1, 8, 0))), "{out:?}");
    let next = |s: &Scheduler| s.upcoming(now).unwrap().at;
    assert_eq!(s.on_input(Synced(both()), now), vec![]);
    assert_eq!(next(&s), at(2026, 6, 1, 8, 0));
    s.on_input(Synced(both()), now);
    assert_eq!(next(&s), at(2026, 6, 1, 8, 0));
    s.on_input(Deleted("a".into()), now);
    s.on_input(Synced(both()), now);
    assert_eq!(next(&s), at(2026, 6, 1, 8, 0));
    // Once a list no longer has it, the id is forgotten.
    s.on_input(Synced(vec![alarm("b", 8, 0)]), now);
    s.on_input(Synced(both()), now);
    assert_eq!(next(&s), at(2026, 6, 1, 7, 0));
}

#[test]
fn the_ring_says_which_sound_is_heard_and_follows_its_changes() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now - MIN);
    assert_eq!(heard(&s), None);
    s.on_input(Tick, now);
    assert_eq!(heard(&s), Some(RingSound::Server));
    s.on_input(Tick, now + DELAY);
    assert_eq!(heard(&s), Some(RingSound::BuiltIn));
    s.on_input(Server { connected: false }, now + DELAY);
    assert_eq!(heard(&s), Some(RingSound::Unreachable));
    s.on_input(Server { connected: true }, now + DELAY);
    assert_eq!(heard(&s), Some(RingSound::BuiltIn));
    s.on_input(Player { playing: true }, now + DELAY + MIN);
    assert_eq!(heard(&s), Some(RingSound::Server));
    s.on_input(Snooze, now + DELAY + MIN);
    assert_eq!(heard(&s), None);
}

#[test]
fn a_ring_without_a_server_is_heard_as_unreachable_from_its_first_sound() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now - MIN);
    s.on_input(Server { connected: false }, now - MIN);
    assert!(plays(&s.on_input(Tick, now)));
    assert_eq!(heard(&s), Some(RingSound::Unreachable));
}

/// Alarm "a" rings with the local sound at 7:00; another one waits at 8:00.
fn ringing_locally(now: SystemTime) -> Scheduler {
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 8, 0)], now - MIN);
    s.on_input(Tick, now);
    assert!(plays(&s.on_input(Tick, now + DELAY)));
    s
}

#[test]
fn a_ring_goes_on_with_the_copy_that_replaced_its_alarm() {
    let now = at(2026, 6, 1, 7, 0);
    for repeat in [true, false] {
        let start = |id: &str| LocalAlarm {
            repeat,
            ..alarm(id, 7, 0)
        };
        let mut s = booted(vec![start("a"), alarm("b", 8, 0)], now - MIN);
        s.on_input(Tick, now);
        assert!(plays(&s.on_input(Tick, now + DELAY)));
        let copy = LocalAlarm {
            volume: None,
            ..start("c")
        };
        let list = vec![alarm("b", 8, 0), copy];
        assert_eq!(s.successor(&list), Some("c"));
        let out = s.on_input(Synced(list), now + DELAY);
        assert_eq!(out, vec![Persist], "{repeat}: the sound is left alone");
        assert_eq!(s.current_id(), Some("c"));
        assert_eq!(heard(&s), Some(RingSound::BuiltIn));
        assert_eq!(s.saved().alarms.len(), 2);

        s.on_input(Snooze, now + DELAY);
        assert_eq!((s.ringing(), s.current_id()), (None, Some("c")));
        let again = now + DELAY + 9 * MIN;
        assert!(has(&s.on_input(Tick, again), &Ringing(true)));
        assert!(has(&s.on_input(Stop, again), &Ringing(false)));
        assert_eq!(s.current_id(), None);
        assert_eq!(
            rings(&run(&mut s, again, at(2026, 6, 1, 7, 59), DELAY)),
            0,
            "{repeat}: the copy does not ring for the same time"
        );
    }
}

#[test]
fn a_snooze_goes_on_with_the_copy_and_ends_at_its_own_time() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = ringing_locally(now);
    s.on_input(Snooze, now + MIN);
    let list = vec![alarm("b", 8, 0), alarm("c", 7, 0)];
    let out = s.on_input(Synced(list), now + 2 * MIN);
    assert_eq!(
        out,
        vec![Persist],
        "the wake stays at the end of the snooze"
    );
    assert_eq!(s.current_id(), Some("c"));
    assert_eq!(rings(&run(&mut s, now + 2 * MIN, now + 9 * MIN, MIN)), 0);
    assert!(has(&s.on_input(Tick, now + 10 * MIN), &Ringing(true)));
    assert_eq!(s.ringing().map(|r| r.id), Some("c".into()));
}

#[test]
fn only_a_new_live_alarm_at_the_same_times_takes_over_a_ring() {
    let now = at(2026, 6, 1, 7, 0);
    let other = |f: fn(&mut LocalAlarm)| {
        let mut a = alarm("c", 7, 0);
        f(&mut a);
        vec![alarm("b", 8, 0), a]
    };
    for (why, list) in [
        ("no copy", vec![alarm("b", 8, 0)]),
        ("another time", other(|a| a.time_s += 60)),
        ("other days", other(|a| a.days = vec![1, 2, 3, 4, 5])),
        ("one-shot", other(|a| a.repeat = false)),
        ("disabled", other(|a| a.enabled = false)),
    ] {
        for snoozed in [false, true] {
            let mut s = ringing_locally(now);
            if snoozed {
                s.on_input(Snooze, now + DELAY);
            }
            assert_eq!(s.successor(&list), None, "{why}");
            let out = s.on_input(Synced(list.clone()), now + DELAY);
            assert_eq!(has(&out, &StopLocal), !snoozed, "{why}: {out:?}");
            assert_eq!(s.current_id(), None, "{why}, snoozed: {snoozed}");
        }
    }
}

#[test]
fn an_alarm_known_before_does_not_take_over_a_ring() {
    let now = at(2026, 6, 1, 7, 0);
    let twins = vec![alarm("a", 7, 0), alarm("b", 7, 0)];
    let mut s = booted(twins.clone(), now - MIN);
    s.on_input(Tick, now);
    let rang = s.current_id().unwrap().to_owned();
    assert_eq!(s.successor(&twins), None, "still listed");
    let left: Vec<_> = twins.into_iter().filter(|a| a.id != rang).collect();
    assert!(has(&s.on_input(Synced(left), now), &Ringing(false)));
    assert_eq!(s.current_id(), None);
}

#[test]
fn a_deletion_asked_here_ends_the_ring_even_with_an_identical_alarm() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = ringing_locally(now);
    let out = s.on_input(Deleted("a".into()), now + DELAY);
    assert!(has(&out, &StopLocal), "{out:?}");
    s.on_input(Synced(vec![alarm("c", 7, 0)]), now + DELAY);
    assert_eq!(s.current_id(), None);

    // The copy itself was deleted here, after the list was read.
    let mut s = ringing_locally(now);
    s.on_input(Deleted("c".into()), now + DELAY);
    let list = vec![alarm("c", 7, 0)];
    assert_eq!(s.successor(&list), None);
    let out = s.on_input(Synced(list), now + DELAY);
    assert!(has(&out, &StopLocal), "{out:?}");
}

#[test]
fn a_file_from_before_the_player_switch_loads_with_it_on() {
    let old =
        "version = 1\n[[alarms]]\nid = \"a\"\ntime_s = 25200\nenabled = true\nrepeat = true\n";
    let back: Saved = toml::from_str(old).unwrap();
    assert!(back.alarms_on);
    assert!(back.alarms[0].enabled);
    let off = Saved {
        alarms_on: false,
        ..back
    };
    let back: Saved = toml::from_str(&toml::to_string(&off).unwrap()).unwrap();
    assert_eq!(back, off);
}

#[test]
fn the_player_switch_off_arms_nothing_and_keeps_the_state_of_each_alarm() {
    let now = at(2026, 6, 1, 3, 0);
    let mut off = alarm("b", 8, 0);
    off.enabled = false;
    let list = vec![alarm("a", 7, 0), off];
    let mut s = booted(list.clone(), now);
    assert!(s.on_input(AlarmsOn(true), now).is_empty());
    assert_eq!(
        s.on_input(AlarmsOn(false), now),
        vec![ClearRtcWake, Persist]
    );
    assert!(s.on_input(AlarmsOn(false), now).is_empty());
    assert!(!s.alarms_on());
    assert_eq!(s.alarms(), list);
    assert_eq!((s.upcoming(now), s.next_deadline(now)), (None, None));
    let none: [&str; 0] = [];
    assert_eq!(s.kept_ids(at(2026, 6, 1, 7, 0)), none);

    let mut again = Scheduler::new(s.saved(), cfg(), paris());
    assert_eq!(again.on_input(Boot, now), vec![ClearRtcWake]);
    let noon = at(2026, 6, 1, 12, 0);
    again.on_input(Server { connected: false }, now);
    let out = run(&mut again, now, noon, MIN);
    assert_eq!((rings(&out), plays(&out)), (0, false));

    // The time that went by while off does not ring, and only the alarm that was on comes back.
    let out = again.on_input(AlarmsOn(true), noon);
    assert_eq!(out, vec![SetRtcWake(at(2026, 6, 2, 7, 0)), Persist]);
    let out = run(&mut again, noon, at(2026, 6, 2, 9, 0), MIN);
    assert_eq!(rings(&out), 1);
}

#[test]
fn an_alarm_whose_time_just_passed_does_not_ring_when_the_player_switch_comes_on() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], due - 5 * MIN);
    s.on_input(AlarmsOn(false), due - 5 * MIN);
    s.on_input(Tick, due + MIN);
    let out = s.on_input(AlarmsOn(true), due + MIN);
    assert_eq!(rings(&out), 0);
    assert_eq!(rings(&s.on_input(Tick, due + 2 * MIN)), 0);
}

#[test]
fn the_player_switch_off_ends_the_ring_and_the_snooze_of_a_weekly_alarm() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = ringing_locally(now);
    let out = s.on_input(AlarmsOn(false), now + DELAY);
    assert_eq!(&out[..2], &[StopLocal, Ringing(false)]);
    assert_eq!(s.current_id(), None);

    let mut s = ringing_locally(now);
    s.on_input(Snooze, now + MIN);
    s.on_input(AlarmsOn(false), now + 2 * MIN);
    assert_eq!(s.current_id(), None);
    assert_eq!(rings(&run(&mut s, now + 2 * MIN, now + 30 * MIN, MIN)), 0);
}

/// Its own ring already disabled it: the copy cannot tell it from one that was turned off.
#[test]
fn the_player_switch_off_leaves_the_ring_of_a_one_shot_alarm() {
    let now = at(2026, 6, 1, 7, 0);
    let mut once = alarm("a", 7, 0);
    once.repeat = false;
    let mut s = booted(vec![once], now - MIN);
    s.on_input(Tick, now);
    s.on_input(AlarmsOn(false), now + MIN);
    assert_eq!(s.current_id(), Some("a"));
}

#[test]
fn the_player_switch_off_ends_the_snooze_of_a_one_shot_alarm() {
    let now = at(2026, 6, 1, 7, 0);
    let mut once = alarm("a", 7, 0);
    once.repeat = false;
    let mut rung = once.clone();
    rung.enabled = false;
    let mut s = booted(vec![once], now - MIN);
    s.on_input(Tick, now);
    s.on_input(Snooze, now + MIN);
    // Disabled by the server because it rang: its snooze goes on.
    s.on_input(Synced(vec![rung]), now + MIN);
    assert!(s.is_snoozed());
    let out = s.on_input(AlarmsOn(false), now + 2 * MIN);
    assert_eq!(out, [ClearRtcWake, Persist]);
    assert!(!s.is_snoozed());
    let later = now + 2 * MIN;
    assert_eq!((s.upcoming(later), s.next_deadline(later)), (None, None));
    assert_eq!(rings(&run(&mut s, later, now + 30 * MIN, MIN)), 0);
}

#[test]
fn a_one_shot_alarm_snoozed_while_the_player_switch_is_off_rings_again() {
    let now = at(2026, 6, 1, 7, 0);
    let mut once = alarm("a", 7, 0);
    once.repeat = false;
    let mut s = booted(vec![once], now - MIN);
    s.on_input(Tick, now);
    s.on_input(AlarmsOn(false), now + MIN);
    s.on_input(Snooze, now + 2 * MIN);
    s.on_input(AlarmsOn(false), now + 3 * MIN);
    assert_eq!(rings(&run(&mut s, now + 3 * MIN, now + 30 * MIN, MIN)), 1);
}

/// The server disables a one-shot alarm when it rings, which may be just before our time.
#[test]
fn a_one_shot_alarm_the_player_switch_holds_off_gets_no_grace() {
    let now = at(2026, 6, 1, 7, 0);
    let second = Duration::from_secs(1);
    let mut once = alarm("a", 7, 0);
    once.repeat = false;
    let mut rung = once.clone();
    rung.enabled = false;
    for (on, expected) in [(true, 1), (false, 0)] {
        let mut s = booted(vec![once.clone()], now - MIN);
        s.on_input(AlarmsOn(on), now - MIN);
        s.on_input(Synced(vec![rung.clone()]), now - 5 * second);
        assert_eq!(rings(&s.on_input(Tick, now)), expected, "switch {on}");
        assert_eq!(rings(&s.on_input(AlarmsOn(true), now + second)), 0);
    }
}

#[test]
fn no_copy_takes_over_a_ring_while_the_player_switch_is_off() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = ringing_locally(now);
    let list = vec![alarm("b", 8, 0), alarm("c", 7, 0)];
    assert_eq!(s.successor(&list), Some("c"));
    s.on_input(AlarmsOn(false), now + DELAY);
    assert_eq!(s.successor(&list), None);
}

fn taken(alarm: LocalAlarm, turned_on: bool) -> AlarmInput {
    AlarmInput::Accepted(super::Accepted {
        alarm,
        replaces: Vec::new(),
        turned_on,
    })
}

#[test]
fn an_alarm_the_server_took_is_armed_and_stored_with_the_switch() {
    let now = at(2026, 6, 1, 3, 0);
    let mut known = alarm("a", 7, 0);
    known.enabled = false;
    known.station = Some("Radio".into());
    known.url = Some("u".into());
    known.shuffle = Some(1);
    let mut s = booted(vec![known.clone(), alarm("b", 9, 0)], now);
    s.on_input(AlarmsOn(false), now);

    let mut sent = alarm("a", 6, 0);
    sent.url = Some("u".into());
    sent.volume = None;
    let out = s.on_input(taken(sent, true), now);
    assert_eq!(out, vec![SetRtcWake(at(2026, 6, 1, 6, 0)), Persist]);
    let held = LocalAlarm {
        time_s: 6 * 3600,
        enabled: true,
        ..known
    };
    // What the server was not told is kept: the volume, the shuffle mode, the station name.
    assert_eq!(s.alarms(), [held, alarm("b", 9, 0)]);
    assert_eq!(s.saved().alarms, s.alarms());
    assert!(s.saved().alarms_on);

    let out = s.on_input(taken(alarm("c", 5, 0), false), now);
    assert_eq!(out, vec![SetRtcWake(at(2026, 6, 1, 5, 0)), Persist]);
    assert_eq!(s.alarms().len(), 3);
}

#[test]
fn an_alarm_taken_with_the_switch_left_off_is_stored_but_not_armed() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(Vec::new(), now);
    s.on_input(AlarmsOn(false), now);
    assert_eq!(
        s.on_input(taken(alarm("a", 7, 0), false), now),
        vec![Persist]
    );
    assert_eq!(s.alarms(), [alarm("a", 7, 0)]);
    assert_eq!(s.next_deadline(now), None);
    // The alarm is as it was: only the switch changes.
    assert_eq!(
        s.on_input(taken(alarm("a", 7, 0), true), now),
        vec![SetRtcWake(at(2026, 6, 1, 7, 0)), Persist]
    );
}

#[test]
fn an_alarm_deleted_here_does_not_come_back_as_taken() {
    let now = at(2026, 6, 1, 3, 0);
    let mut s = booted(vec![alarm("a", 7, 0)], now);
    s.on_input(Deleted("a".into()), now);
    s.on_input(taken(alarm("a", 7, 0), true), now);
    assert_eq!(s.alarms(), []);
    assert_eq!(s.next_deadline(now), None);
}

#[test]
fn the_copy_of_an_alarm_takes_its_place_and_its_ring() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = ringing_locally(now);
    let copy = |id: &str, h, replaces: &[&str]| {
        AlarmInput::Accepted(super::Accepted {
            alarm: alarm(id, h, 0),
            replaces: replaces.iter().map(|r| r.to_string()).collect(),
            turned_on: false,
        })
    };
    s.on_input(copy("c", 7, &["a"]), now + DELAY);
    assert_eq!(s.alarms(), [alarm("b", 8, 0), alarm("c", 7, 0)]);
    assert_eq!(s.current_id(), Some("c"));
    let out = s.on_input(copy("d", 8, &["b", "c"]), now + DELAY);
    assert_eq!(s.alarms(), [alarm("d", 8, 0)]);
    assert!(has(&out, &StopLocal));
    assert_eq!(s.current_id(), None);
}

#[test]
fn an_alarm_turned_off_from_here_stops_ringing() {
    let now = at(2026, 6, 1, 7, 0);
    let mut s = ringing_locally(now);
    let mut off = alarm("a", 7, 0);
    off.enabled = false;
    let out = s.on_input(taken(off, false), now + DELAY);
    assert!(has(&out, &StopLocal));
    assert_eq!(s.current_id(), None);
}

fn built_in(id: &str, h: u32, m: u32) -> LocalAlarm {
    LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        ..alarm(id, h, m)
    }
}

#[test]
fn the_built_in_sound_rings_at_once_with_or_without_the_server() {
    let start = at(2026, 6, 1, 6, 59);
    let due = at(2026, 6, 1, 7, 0);
    for connected in [true, false] {
        for playing in [true, false] {
            let mut s = booted(vec![built_in("a", 7, 0)], start);
            s.on_input(Server { connected }, start);
            s.on_input(Player { playing }, start);
            let out = s.on_input(Tick, due);
            assert_eq!(
                audible(&out),
                [Ringing(true), PauseStream, PlayLocal { volume: 70 }],
                "connected {connected}, playing {playing}"
            );
            assert_eq!(s.ringing().unwrap().sound, RingSound::BuiltIn);
        }
    }
}

#[test]
fn nothing_the_server_does_replaces_the_built_in_sound() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![built_in("a", 7, 0)], at(2026, 6, 1, 6, 59));
    s.on_input(Tick, due);
    let mut now = due;
    for input in [
        Player { playing: true },
        Tick,
        ServerStop,
        Player { playing: false },
        Server { connected: false },
        Server { connected: true },
        Player { playing: true },
        Tick,
    ] {
        now += Duration::from_secs(1);
        let what = format!("{input:?}");
        assert_eq!(audible(&s.on_input(input, now)), vec![], "{what}");
        assert_eq!(s.ringing().unwrap().sound, RingSound::BuiltIn, "{what}");
    }
}

#[test]
fn the_built_in_sound_is_snoozed_and_stopped_as_any_local_ring() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![built_in("a", 7, 0)], at(2026, 6, 1, 6, 59));
    s.on_input(Tick, due);
    let out = s.on_input(Snooze, due + MIN);
    assert_eq!(audible(&out), [StopLocal, Ringing(false)]);
    assert!(s.is_snoozed());
    // Music put on during the snooze is paused in its turn.
    s.on_input(Player { playing: true }, due + 2 * MIN);
    let out = run(&mut s, due + 2 * MIN, due + 10 * MIN, MIN);
    assert_eq!(
        audible(&out),
        [Ringing(true), PauseStream, PlayLocal { volume: 70 }]
    );
    let out = s.on_input(Stop, due + 11 * MIN);
    assert_eq!(audible(&out), [StopLocal, Ringing(false)]);
    assert!(s.ringing().is_none() && !s.is_snoozed());
}

#[test]
fn the_server_ending_an_alarm_of_its_own_answers_no_built_in_ring() {
    let due = at(2026, 6, 1, 7, 0);
    let said = |state| {
        ServerAlarm(Some(melosik_core::ServerAlarm {
            state: Some(state),
            ..melosik_core::ServerAlarm::default()
        }))
    };
    let mut s = booted(vec![built_in("a", 7, 0)], at(2026, 6, 1, 6, 59));
    s.on_input(Tick, due);
    s.on_input(said(ServerAlarmState::Ringing), due);
    s.on_input(said(ServerAlarmState::Snoozed), due + MIN);
    assert!(s.ringing().is_some(), "snoozed by the server");
    s.on_input(said(ServerAlarmState::Idle), due + 2 * MIN);
    assert!(s.ringing().is_some(), "stopped by the server");
    s.on_input(Snooze, due + 3 * MIN);
    s.on_input(said(ServerAlarmState::Snoozed), due + 4 * MIN);
    s.on_input(said(ServerAlarmState::Idle), due + 5 * MIN);
    assert!(s.is_snoozed(), "its snooze ended by the server");
}

/// LMS turns a one-shot alarm off when it runs its source, and the list says so while it rings.
#[test]
fn a_one_shot_built_in_alarm_turned_off_by_the_server_keeps_ringing() {
    let due = at(2026, 6, 1, 7, 0);
    let mut once = built_in("a", 7, 0);
    once.repeat = false;
    let mut s = booted(vec![once.clone()], at(2026, 6, 1, 6, 59));
    s.on_input(Tick, due);
    once.enabled = false;
    let out = s.on_input(Synced(vec![once]), due + Duration::from_secs(1));
    assert_eq!(audible(&out), vec![]);
    assert!(s.ringing().is_some());
}

fn ends(hour: u8, minute: u8) -> Option<SnoozeEnd> {
    Some(SnoozeEnd { hour, minute })
}

#[test]
fn the_end_of_a_snooze_is_told_while_it_waits_only() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = ringing_at(due);
    assert_eq!(s.snooze_end(), None, "ringing");
    s.on_input(Snooze, due + MIN);
    assert_eq!(s.snooze_end(), ends(7, 10));
    run(&mut s, due + MIN, due + 9 * MIN, MIN);
    assert_eq!(s.snooze_end(), ends(7, 10), "it does not move by itself");
    assert_eq!(rings(&s.on_input(Tick, due + 10 * MIN)), 1);
    assert_eq!(s.snooze_end(), None, "ringing again");
    s.on_input(Snooze, due + 12 * MIN);
    assert_eq!(s.snooze_end(), ends(7, 21), "snoozed once more");
    s.on_input(Stop, due + 13 * MIN);
    assert_eq!(s.snooze_end(), None, "stopped");
    let later = run(&mut s, due + 13 * MIN, due + 60 * MIN, MIN);
    assert_eq!(rings(&later), 0, "nothing rings at the end of it");
}

#[test]
fn a_snooze_the_server_ends_or_whose_alarm_goes_is_not_told_any_more() {
    let due = at(2026, 6, 1, 7, 0);
    let now = due + MIN;
    let said = |state| {
        ServerAlarm(Some(melosik_core::ServerAlarm {
            state: Some(state),
            ..melosik_core::ServerAlarm::default()
        }))
    };
    for input in [Deleted("a".into()), Synced(vec![]), AlarmsOn(false)] {
        let mut s = snoozed_at(due, now);
        assert_eq!(s.snooze_end(), ends(7, 10));
        s.on_input(input.clone(), now + MIN);
        assert_eq!(s.snooze_end(), None, "{input:?}");
    }
    let mut s = ringing_at(due);
    s.on_input(said(ServerAlarmState::Ringing), due);
    s.on_input(Snooze, now);
    s.on_input(said(ServerAlarmState::Snoozed), now);
    assert!(s.snooze_end().is_some());
    s.on_input(said(ServerAlarmState::Idle), now + MIN);
    assert_eq!(s.snooze_end(), None, "stopped on the server");
}

#[test]
fn the_end_of_a_snooze_is_not_the_alarm_due_before_it() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 7, 5)], due - MIN);
    s.on_input(Tick, due);
    s.on_input(Snooze, due + MIN);
    assert_eq!(s.snooze_end(), ends(7, 10));
    assert_eq!(s.next_deadline(due + MIN), Some(due + 5 * MIN));
}

#[test]
fn the_end_of_a_snooze_follows_the_zone_and_is_never_further_than_its_duration() {
    let due = at(2026, 6, 1, 7, 0);
    let mut s = snoozed_at(due, due + MIN);
    s.on_input(Zone(TimeZone::UTC), due + 2 * MIN);
    assert_eq!(s.snooze_end(), ends(5, 10));
    for (now, end) in [
        (due - 30 * MIN, ends(6, 39)),
        (due, ends(7, 9)),
        (due + 8 * MIN, ends(7, 10)),
    ] {
        let mut s = snoozed_at(due, due + MIN);
        s.on_input(Tick, now);
        assert_eq!(s.snooze_end(), end);
    }
    let midnight = at(2026, 6, 1, 23, 55);
    let mut s = booted(vec![alarm("a", 23, 55)], midnight - MIN);
    s.on_input(Tick, midnight);
    s.on_input(Snooze, midnight);
    assert_eq!(s.snooze_end(), ends(0, 4));
}

#[test]
fn a_restored_snooze_is_told_once_the_clock_is_set() {
    let due = at(2026, 6, 1, 7, 0);
    let s = snoozed_at(due, due + MIN);
    let (again, _) = restarted(&s, due + 3 * MIN);
    assert_eq!(again.snooze_end(), ends(7, 10));
    let (mut again, _) = restarted(&s, lost());
    assert_eq!(again.snooze_end(), None, "no time to count from");
    again.on_input(Tick, due + 4 * MIN);
    assert_eq!(again.snooze_end(), ends(7, 10));
}

/// The actions but those that keep the state.
fn audible(out: &[AlarmAction]) -> Vec<AlarmAction> {
    out.iter()
        .filter(|a| !matches!(a, Persist | SetRtcWake(_) | ClearRtcWake))
        .cloned()
        .collect()
}
