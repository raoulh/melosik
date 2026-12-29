//! The alarm of the server as it tells it, and what it answers here.

use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    AlarmAction, AlarmConfig, AlarmInput, Answer, LocalAlarm, MAX_URL, POWER_ECHO, SAME_ALARM,
    Saved, Scheduler as Device,
};
use melosik_core::{SNOOZE_RANGE, ServerAlarm, ServerAlarmState};

use AlarmAction::{Persist, PlayLocal, Ringing, SetRtcWake, StopLocal};
use AlarmInput::{
    Boot, ClockSet, Player, PowerAsked, Server, ServerStop, Snooze, Stop, Synced, Tick,
};
use ServerAlarmState::{Idle, Snoozed};

mod bench;
use bench::Scheduler;

const SEC: Duration = Duration::from_secs(1);
const MIN: Duration = Duration::from_secs(60);
const DELAY: Duration = Duration::from_secs(30);
/// Snooze of the config, then of the server.
const OURS: Duration = Duration::from_secs(9 * 60);
const THEIRS: Duration = Duration::from_secs(5 * 60);
/// Wednesday 2026-12-16 00:00 UTC.
const MIDNIGHT: u64 = 1_797_379_200;

fn unix(h: u64, m: u64, s: u64) -> u64 {
    MIDNIGHT + h * 3600 + m * 60 + s
}

fn at(h: u64, m: u64, s: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(unix(h, m, s))
}

fn cfg() -> AlarmConfig {
    AlarmConfig {
        fallback_delay: DELAY,
        catch_up_max: 10 * MIN,
        snooze: OURS,
        ring_max: 60 * MIN,
        volume: 50,
    }
}

fn alarm(id: &str, h: u32, m: u32) -> LocalAlarm {
    LocalAlarm {
        id: id.into(),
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

fn one_shot(enabled: bool) -> LocalAlarm {
    LocalAlarm {
        enabled,
        repeat: false,
        ..alarm("once", 7, 0)
    }
}

fn load(saved: Saved, now: SystemTime) -> Scheduler {
    let mut s = Scheduler::new(saved, cfg(), TimeZone::UTC);
    s.on_input(Server { connected: true }, now);
    s.on_input(Boot, now);
    s
}

/// Booted at 6:59 with the server connected and silent.
fn booted(alarms: Vec<LocalAlarm>) -> Scheduler {
    let saved = Saved {
        alarms,
        ..Saved::default()
    };
    load(saved, at(6, 59, 0))
}

fn tell(s: &mut Scheduler, state: ServerAlarmState, now: SystemTime) -> Vec<AlarmAction> {
    tell_next(s, state, None, now)
}

fn tell_next(
    s: &mut Scheduler,
    state: ServerAlarmState,
    next: Option<u64>,
    now: SystemTime,
) -> Vec<AlarmAction> {
    let alarm = ServerAlarm {
        state: Some(state),
        next,
        snooze: None,
        playing: state == ServerAlarmState::Ringing,
        volume: None,
    };
    s.on_input(AlarmInput::ServerAlarm(Some(alarm)), now)
}

fn ask_power(s: &mut Scheduler, now: SystemTime) {
    s.on_input(PowerAsked, now);
}

fn tell_snooze(s: &mut Scheduler, snooze: Duration, now: SystemTime) -> Vec<AlarmAction> {
    let alarm = ServerAlarm {
        snooze: Some(snooze),
        ..ServerAlarm::default()
    };
    s.on_input(AlarmInput::ServerAlarm(Some(alarm)), now)
}

/// The 7:00 alarm ringing on both sides since 7:00:00, the server's stream playing since
/// 7:00:01, its due time known.
fn ringing_both() -> Scheduler {
    let mut s = booted(vec![alarm("a", 7, 0)]);
    tell_next(&mut s, Idle, Some(unix(7, 0, 0)), at(6, 59, 1));
    assert!(s.on_input(Tick, at(7, 0, 0)).contains(&Ringing(true)));
    tell(&mut s, ServerAlarmState::Ringing, at(7, 0, 0));
    s.on_input(Player { playing: true }, at(7, 0, 1));
    assert!(s.is_ringing());
    s
}

/// Ticks every second until a ring starts, within `max` of `from`.
fn next_ring(s: &mut Scheduler, from: SystemTime, max: Duration) -> Option<SystemTime> {
    let mut t = from;
    while t < from + max {
        t += SEC;
        if s.on_input(Tick, t).contains(&Ringing(true)) {
            return Some(t);
        }
    }
    None
}

#[test]
fn a_snooze_on_the_server_snoozes_here_for_its_duration() {
    let mut s = ringing_both();
    tell_snooze(&mut s, THEIRS, at(7, 0, 2));
    let out = tell(&mut s, Snoozed, at(7, 0, 10));
    assert!(out.contains(&Ringing(false)));
    assert!(s.is_snoozed());
    let again = at(7, 0, 10) + THEIRS;
    assert!(out.contains(&SetRtcWake(again)));
    s.on_input(Player { playing: false }, at(7, 0, 11));
    assert_eq!(next_ring(&mut s, at(7, 0, 11), 10 * MIN), Some(again));
}

#[test]
fn a_snooze_on_the_server_stops_the_local_sound() {
    let mut s = ringing_both();
    s.on_input(Player { playing: false }, at(7, 0, 5));
    let out = s.on_input(Tick, at(7, 0, 40));
    assert!(out.contains(&PlayLocal { volume: 70 }));
    let out = tell(&mut s, Snoozed, at(7, 0, 50));
    assert!(out.contains(&StopLocal) && out.contains(&Ringing(false)));
}

#[test]
fn a_stop_on_the_server_ends_the_ring() {
    let mut s = ringing_both();
    let out = tell(&mut s, Idle, at(7, 0, 10));
    assert!(out.contains(&Ringing(false)));
    assert!(!s.is_ringing() && !s.is_snoozed());
    s.on_input(Player { playing: false }, at(7, 0, 11));
    assert_eq!(next_ring(&mut s, at(7, 0, 11), 60 * MIN), None);
}

#[test]
fn a_stop_on_the_server_ends_a_pending_snooze() {
    let mut s = ringing_both();
    s.on_input(Snooze, at(7, 0, 10));
    tell(&mut s, Snoozed, at(7, 0, 11));
    assert!(s.is_snoozed());
    tell(&mut s, Idle, at(7, 1, 0));
    assert!(!s.is_snoozed());
    assert_eq!(next_ring(&mut s, at(7, 1, 0), 60 * MIN), None);
}

/// Sent at 7:00:02, run by the server during its ring: the end told at 7:00:04 looks like a stop.
/// The stream it stops is seen stopped before or after that state.
fn ring_ended_by_our_power(stream_first: bool) -> Scheduler {
    let mut s = ringing_both();
    ask_power(&mut s, at(7, 0, 2));
    let stream_stops = |s: &mut Scheduler, now| {
        s.on_input(ServerStop, now);
        s.on_input(Player { playing: false }, now);
        s.on_input(Tick, now);
    };
    if stream_first {
        stream_stops(&mut s, at(7, 0, 3));
    }
    let out = tell(&mut s, Idle, at(7, 0, 4));
    assert!(!out.contains(&Ringing(false)));
    if !stream_first {
        s.on_input(Tick, at(7, 0, 4));
        stream_stops(&mut s, at(7, 0, 5));
    }
    assert!(s.is_ringing(), "stream first: {stream_first}");
    s
}

#[test]
fn a_ring_outlives_the_end_our_own_power_command_gives_it_on_the_server() {
    for (stream_first, silent) in [(true, at(7, 0, 3)), (false, at(7, 0, 5))] {
        let mut s = ring_ended_by_our_power(stream_first);
        let early = s.on_input(Tick, silent + DELAY - SEC);
        assert!(early.is_empty(), "{early:?}");
        let out = s.on_input(Tick, silent + DELAY);
        assert!(out.contains(&PlayLocal { volume: 70 }), "{stream_first}");

        s.on_input(ServerStop, silent + DELAY + SEC);
        let out = s.on_input(Tick, silent + DELAY + MIN);
        assert!(!out.contains(&StopLocal) && s.is_ringing());

        let out = s.on_input(Snooze, at(7, 5, 0));
        assert!(out.contains(&StopLocal) && out.contains(&Ringing(false)));
        let again = at(7, 5, 0) + OURS;
        assert_eq!(next_ring(&mut s, at(7, 5, 0), 10 * MIN), Some(again));
        let out = s.on_input(Tick, again + DELAY);
        assert!(out.contains(&PlayLocal { volume: 70 }));

        let out = s.on_input(Stop, again + MIN);
        assert!(out.contains(&StopLocal) && out.contains(&Ringing(false)));
        assert_eq!(next_ring(&mut s, again + MIN, 60 * MIN), None);
    }
}

#[test]
fn the_local_sound_already_playing_goes_on_when_our_power_ends_the_alarm_of_the_server() {
    let mut s = ringing_both();
    s.on_input(Player { playing: false }, at(7, 0, 5));
    let out = s.on_input(Tick, at(7, 0, 5) + DELAY);
    assert!(out.contains(&PlayLocal { volume: 70 }));
    ask_power(&mut s, at(7, 0, 36));
    let out = tell(&mut s, Idle, at(7, 0, 37));
    assert!(!out.contains(&StopLocal) && s.is_ringing());
}

/// The music asked with the power on: the next stream is not the one that command stopped.
#[test]
fn music_after_the_ring_kept_from_our_power_holds_the_local_sound_and_its_stop_answers() {
    let mut s = ring_ended_by_our_power(true);
    s.on_input(Player { playing: true }, at(7, 0, 6));
    let out = s.on_input(Tick, at(7, 0, 6) + 2 * DELAY);
    assert!(out.is_empty() && s.is_ringing(), "{out:?}");
    let out = s.on_input(ServerStop, at(7, 2, 0));
    assert!(out.contains(&Ringing(false)));
}

#[test]
fn one_power_command_keeps_one_ring_and_only_for_a_moment() {
    let mut s = ringing_both();
    ask_power(&mut s, at(7, 0, 2));
    let out = tell(&mut s, Idle, at(7, 0, 2) + POWER_ECHO);
    assert!(out.contains(&Ringing(false)), "too old");

    let mut s = ringing_both();
    ask_power(&mut s, at(7, 0, 2));
    tell(&mut s, Idle, at(7, 0, 3));
    tell(&mut s, ServerAlarmState::Ringing, at(7, 0, 4));
    let out = tell(&mut s, Idle, at(7, 0, 5));
    assert!(out.contains(&Ringing(false)), "already used");
}

/// The server froze on the command: its end is told before the answer, or the failure, is.
#[test]
fn a_power_command_still_without_an_answer_counts_for_as_long_as_it_may_wait() {
    let answer_limit = 10 * SEC;
    let mut s = ringing_both();
    ask_power(&mut s, at(7, 0, 2));
    tell(&mut s, Idle, at(7, 0, 3) + answer_limit);
    assert!(s.is_ringing());

    let mut s = snoozed_both();
    ask_power(&mut s, at(7, 1, 0));
    tell(&mut s, Idle, at(7, 1, 1) + answer_limit);
    assert!(s.is_snoozed());
}

/// Snoozed on both sides at 7:00:10, for the time of the config.
fn snoozed_both() -> Scheduler {
    let mut s = ringing_both();
    s.on_input(Snooze, at(7, 0, 10));
    tell(&mut s, Snoozed, at(7, 0, 11));
    s.on_input(Player { playing: false }, at(7, 0, 12));
    s
}

#[test]
fn a_snooze_outlives_the_end_our_own_power_command_gives_it_on_the_server() {
    let mut s = snoozed_both();
    ask_power(&mut s, at(7, 1, 0));
    tell(&mut s, Idle, at(7, 1, 2));
    assert!(s.is_snoozed());
    let again = at(7, 0, 10) + OURS;
    assert_eq!(next_ring(&mut s, at(7, 1, 2), 10 * MIN), Some(again));
}

/// The clock set between our power command and the end LMS tells, two seconds later: what it says
/// at that end.
const SET_CLOCKS: [(u64, u64, u64); 5] =
    [(6, 0, 0), (6, 59, 40), (7, 0, 59), (7, 1, 20), (7, 9, 0)];

fn end_on_the_server(s: &mut Scheduler, now: SystemTime) -> Vec<AlarmAction> {
    let alarm = ServerAlarm {
        state: Some(Idle),
        ..ServerAlarm::default()
    };
    s.on_input(AlarmInput::ServerAlarm(Some(alarm)), now)
}

#[test]
fn a_clock_set_during_a_snooze_does_not_make_a_stop_of_our_own_power_command() {
    for (h, m, sec) in SET_CLOCKS {
        let set = at(h, m, sec);
        let mut s = snoozed_both();
        ask_power(&mut s, at(7, 1, 0));
        s.on_input(Tick, at(7, 1, 2));
        s.jump(ClockSet { by_hand: false }, set);
        end_on_the_server(&mut s, set);
        assert!(s.is_snoozed(), "{h}:{m}:{sec}");
        let again = (at(7, 0, 10) + OURS).min(set + OURS);
        assert_eq!(next_ring(&mut s, set, 90 * MIN), Some(again));
    }
}

#[test]
fn a_clock_set_during_a_ring_does_not_make_a_stop_of_our_own_power_command() {
    for (h, m, sec) in SET_CLOCKS {
        let set = at(h, m, sec);
        let mut s = ringing_both();
        ask_power(&mut s, at(7, 1, 0));
        s.on_input(Tick, at(7, 1, 2));
        s.jump(ClockSet { by_hand: true }, set);
        let out = end_on_the_server(&mut s, set);
        assert!(!out.contains(&Ringing(false)), "{h}:{m}:{sec}");
        s.on_input(ServerStop, set);
        s.on_input(Player { playing: false }, set);
        s.on_input(Tick, set);
        assert!(s.is_ringing(), "{h}:{m}:{sec}");
        let local = (0..=60).any(|t| {
            s.on_input(Tick, set + t * SEC)
                .contains(&PlayLocal { volume: 70 })
        });
        assert!(local, "{h}:{m}:{sec}");
    }
}

/// A clock set back onto the moment of the command does not make it recent again.
#[test]
fn an_old_power_command_stays_old_whatever_the_clock_says() {
    let mut s = snoozed_both();
    ask_power(&mut s, at(7, 1, 0));
    s.on_input(Tick, at(7, 1, 0) + POWER_ECHO);
    s.jump(ClockSet { by_hand: true }, at(7, 1, 1));
    end_on_the_server(&mut s, at(7, 1, 1));
    assert!(!s.is_snoozed());
}

#[test]
fn one_power_command_keeps_one_snooze_and_only_for_a_moment() {
    let mut s = snoozed_both();
    ask_power(&mut s, at(7, 1, 0));
    tell(&mut s, Idle, at(7, 1, 0) + POWER_ECHO);
    assert!(!s.is_snoozed(), "too old");

    let mut s = snoozed_both();
    ask_power(&mut s, at(7, 1, 0));
    tell(&mut s, Idle, at(7, 1, 1));
    tell(&mut s, Snoozed, at(7, 1, 2));
    tell(&mut s, Idle, at(7, 1, 3));
    assert!(!s.is_snoozed(), "already used");
}

#[test]
fn a_snooze_the_server_never_took_outlives_the_end_of_its_alarm() {
    let mut s = ringing_both();
    s.on_input(Snooze, at(7, 0, 10));
    s.on_input(Player { playing: false }, at(7, 0, 11));
    tell(&mut s, ServerAlarmState::Ringing, at(7, 0, 12));
    tell(&mut s, Idle, at(7, 1, 0));
    assert!(s.is_snoozed());
    assert_eq!(
        next_ring(&mut s, at(7, 1, 0), 10 * MIN),
        Some(at(7, 0, 10) + OURS)
    );
}

#[test]
fn a_stop_on_the_server_ends_the_second_ring() {
    let mut s = ringing_both();
    s.on_input(Snooze, at(7, 0, 10));
    tell(&mut s, Snoozed, at(7, 0, 11));
    s.on_input(Player { playing: false }, at(7, 0, 12));
    let again = next_ring(&mut s, at(7, 0, 12), 10 * MIN).unwrap();
    tell(&mut s, ServerAlarmState::Ringing, again + SEC);
    assert!(s.is_ringing());
    let out = tell(&mut s, Idle, again + 5 * SEC);
    assert!(out.contains(&Ringing(false)));
}

#[test]
fn a_stream_stop_alone_is_covered_while_the_server_says_its_alarm_rings() {
    for state in [ServerAlarmState::Ringing, Snoozed] {
        let mut s = ringing_both();
        // Snoozed there but ringing here: ours came back a moment before the server's.
        if state == Snoozed {
            s.on_input(Snooze, at(7, 0, 2));
            tell(&mut s, Snoozed, at(7, 0, 3));
            next_ring(&mut s, at(7, 0, 3), 10 * MIN).unwrap();
        }
        let now = at(7, 10, 0);
        s.on_input(Tick, now);
        s.on_input(Player { playing: true }, now);
        s.on_input(ServerStop, now);
        assert!(s.is_ringing(), "{state:?}");
        s.on_input(Player { playing: false }, now);
        assert!(s.on_input(Tick, now + DELAY - SEC).is_empty());
        let out = s.on_input(Tick, now + DELAY);
        assert!(out.contains(&PlayLocal { volume: 70 }), "{state:?}");
    }
}

#[test]
fn a_stream_stop_answers_when_the_server_tells_nothing_or_never_rang() {
    for told in [None, Some(Idle)] {
        let mut s = booted(vec![alarm("a", 7, 0)]);
        if let Some(state) = told {
            tell(&mut s, state, at(6, 59, 1));
        }
        s.on_input(Tick, at(7, 0, 0));
        s.on_input(Player { playing: true }, at(7, 0, 1));
        let out = s.on_input(ServerStop, at(7, 0, 10));
        assert!(out.contains(&Ringing(false)), "{told:?}");
    }
}

#[test]
fn a_stream_stop_answers_again_once_the_connection_is_lost() {
    let mut s = ringing_both();
    s.on_input(AlarmInput::ServerAlarm(None), at(7, 0, 5));
    let out = s.on_input(ServerStop, at(7, 0, 10));
    assert!(out.contains(&Ringing(false)));
}

#[test]
fn a_server_restarted_during_the_ring_answers_nothing() {
    let mut s = ringing_both();
    s.on_input(AlarmInput::ServerAlarm(None), at(7, 0, 5));
    tell(&mut s, Idle, at(7, 0, 20));
    assert!(s.is_ringing());
    tell(&mut s, Idle, at(7, 0, 21));
    assert!(s.is_ringing());

    let mut s = ringing_both();
    s.on_input(Snooze, at(7, 0, 5));
    tell(&mut s, Snoozed, at(7, 0, 6));
    s.on_input(AlarmInput::ServerAlarm(None), at(7, 0, 7));
    tell(&mut s, Idle, at(7, 0, 20));
    assert!(s.is_snoozed());
}

#[test]
fn the_first_state_of_a_connection_is_only_a_starting_point() {
    let mut s = booted(vec![alarm("a", 7, 0)]);
    s.on_input(Tick, at(7, 0, 0));
    tell(&mut s, Snoozed, at(7, 0, 5));
    assert!(s.is_ringing());
    // From there a change counts; what rings there was not seen, so it is taken as ours.
    let out = tell(&mut s, Idle, at(7, 0, 9));
    assert!(out.contains(&Ringing(false)));
}

#[test]
fn another_alarm_of_the_server_does_not_answer_ours() {
    for answer in [Snoozed, Idle] {
        let mut s = booted(vec![alarm("a", 7, 0)]);
        tell_next(&mut s, Idle, Some(unix(6, 59, 20)), at(6, 59, 1));
        let next = Some(unix(7, 0, 0));
        tell_next(&mut s, ServerAlarmState::Ringing, next, at(6, 59, 20));
        s.on_input(Tick, at(7, 0, 0));
        tell_next(&mut s, answer, next, at(7, 0, 0));
        assert!(s.is_ringing(), "{answer:?}");
    }
}

#[test]
fn another_alarm_of_the_server_does_not_end_our_snooze() {
    let mut s = ringing_both();
    s.on_input(Snooze, at(7, 0, 5));
    tell_next(&mut s, Snoozed, Some(unix(7, 3, 0)), at(7, 0, 6));
    // The 7:03 alarm takes the place of the snoozed one, then is stopped.
    tell(&mut s, ServerAlarmState::Ringing, at(7, 3, 0));
    tell(&mut s, Snoozed, at(7, 3, 5));
    tell(&mut s, Idle, at(7, 3, 10));
    assert!(s.is_snoozed());
}

#[test]
fn an_alarm_taking_over_on_the_server_is_told_apart_by_its_due_time() {
    let mut s = booted(vec![alarm("a", 6, 50), alarm("b", 7, 0)]);
    tell_next(&mut s, Idle, Some(unix(6, 50, 0)), at(6, 49, 0));
    let next = Some(unix(7, 0, 0));
    tell_next(&mut s, ServerAlarmState::Ringing, next, at(6, 59, 1));
    s.on_input(Tick, at(7, 0, 0));
    assert_eq!(s.current_id(), Some("b"));
    tell(&mut s, ServerAlarmState::Ringing, at(7, 0, 1));
    let out = tell(&mut s, Idle, at(7, 0, 9));
    assert!(out.contains(&Ringing(false)));
}

#[test]
fn clocks_apart_by_less_than_the_tolerance_are_the_same_alarm() {
    for (apart, ends) in [(SAME_ALARM, true), (SAME_ALARM + SEC, false)] {
        let mut s = booted(vec![alarm("a", 7, 0)]);
        let due = unix(7, 0, 0) - apart.as_secs();
        tell_next(&mut s, Idle, Some(due), at(6, 59, 1));
        tell(&mut s, ServerAlarmState::Ringing, at(6, 59, 30));
        s.on_input(Tick, at(7, 0, 0));
        tell(&mut s, Idle, at(7, 0, 5));
        assert_eq!(!s.is_ringing(), ends, "{apart:?}");
    }
}

#[test]
fn a_state_not_known_answers_nothing_and_changes_nothing() {
    let mut s = ringing_both();
    let unknown = AlarmInput::ServerAlarm(Some(ServerAlarm::default()));
    s.on_input(unknown.clone(), at(7, 0, 5));
    assert!(s.is_ringing());
    s.on_input(ServerStop, at(7, 0, 6));
    assert!(s.is_ringing());
    let out = tell(&mut s, Idle, at(7, 0, 7));
    assert!(out.contains(&Ringing(false)));

    let mut s = ringing_both();
    s.on_input(Snooze, at(7, 0, 5));
    s.on_input(unknown, at(7, 0, 6));
    assert!(s.is_snoozed());
}

#[test]
fn the_echo_of_a_local_snooze_neither_restarts_nor_ends_it() {
    let mut s = ringing_both();
    s.on_input(Snooze, at(7, 0, 10));
    let again = at(7, 0, 10) + OURS;
    for (state, now) in [
        // A status sent before the server took the snooze, then the echo, repeated.
        (ServerAlarmState::Ringing, at(7, 0, 10)),
        (Snoozed, at(7, 0, 12)),
        (Snoozed, at(7, 0, 14)),
        // The server's clock is ahead: its second ring starts first.
        (ServerAlarmState::Ringing, at(7, 9, 5)),
    ] {
        tell(&mut s, state, now);
        assert!(s.is_snoozed(), "{state:?}");
        assert_eq!(s.next_deadline(now), Some(again));
    }
    s.on_input(Player { playing: false }, at(7, 9, 6));
    assert_eq!(next_ring(&mut s, at(7, 9, 6), MIN), Some(again));
}

#[test]
fn the_echo_of_a_local_stop_does_nothing() {
    let mut s = ringing_both();
    s.on_input(Stop, at(7, 0, 10));
    assert!(tell(&mut s, Idle, at(7, 0, 12)).is_empty());
    assert!(!s.is_ringing() && !s.is_snoozed());
}

#[test]
fn the_ring_and_the_local_sound_wait_for_nothing_from_the_server() {
    // Told that nothing is due, then nothing more: neither a push nor a read.
    let mut s = booted(vec![alarm("a", 7, 0)]);
    tell(&mut s, Idle, at(6, 59, 1));
    assert!(s.on_input(Tick, at(7, 0, 0)).contains(&Ringing(true)));
    let out = s.on_input(Tick, at(7, 0, 0) + DELAY);
    assert!(out.contains(&PlayLocal { volume: 70 }));

    // Told that it rings, then silent.
    let mut s = booted(vec![alarm("a", 7, 0)]);
    tell(&mut s, ServerAlarmState::Ringing, at(6, 59, 50));
    s.on_input(Tick, at(7, 0, 0));
    let out = s.on_input(Tick, at(7, 0, 0) + DELAY);
    assert!(out.contains(&PlayLocal { volume: 70 }));
}

#[test]
fn the_snooze_of_the_server_replaces_the_configured_one() {
    let mut s = booted(vec![alarm("a", 7, 0)]);
    assert_eq!(s.snooze_duration(), OURS);
    let out = tell_snooze(&mut s, THEIRS, at(6, 59, 1));
    assert_eq!(out.last(), Some(&Persist));
    assert!(tell_snooze(&mut s, THEIRS, at(6, 59, 2)).is_empty());
    assert_eq!(s.snooze_duration(), THEIRS);
    // Kept when the server tells it no longer, and across a restart without a server.
    tell(&mut s, Idle, at(6, 59, 3));
    s.on_input(AlarmInput::ServerAlarm(None), at(6, 59, 4));
    let text = toml::to_string(&s.saved()).unwrap();
    let mut s = load(toml::from_str(&text).unwrap(), at(6, 59, 10));
    s.on_input(Server { connected: false }, at(6, 59, 10));
    s.on_input(Tick, at(7, 0, 0));
    s.on_input(Snooze, at(7, 0, 5));
    assert_eq!(s.next_deadline(at(7, 0, 5)), Some(at(7, 0, 5) + THEIRS));
}

#[test]
fn a_file_without_a_usable_snooze_keeps_the_configured_one() {
    let old = "version = 1\nlast_fired = 1797379200\n";
    let saved: Saved = toml::from_str(old).unwrap();
    assert_eq!(saved.snooze_s, None);
    assert_eq!(load(saved, at(6, 59, 0)).snooze_duration(), OURS);
    let (min, max) = (SNOOZE_RANGE.start().as_secs(), SNOOZE_RANGE.end().as_secs());
    for (saved, want) in [
        (0, OURS.as_secs()),
        (min - 1, OURS.as_secs()),
        (min, min),
        (max, max),
        (max + 1, OURS.as_secs()),
        (u64::MAX, OURS.as_secs()),
    ] {
        let saved = Saved {
            snooze_s: Some(saved),
            ..Saved::default()
        };
        let s = load(saved, at(6, 59, 0));
        assert_eq!(s.snooze_duration().as_secs(), want);
    }
}

#[test]
fn a_one_shot_alarm_disabled_by_its_own_ring_rings_on() {
    let mut s = booted(vec![one_shot(true)]);
    s.on_input(Tick, at(7, 0, 0));
    s.on_input(Synced(vec![one_shot(false)]), at(7, 0, 2));
    assert!(s.is_ringing());
    s.on_input(Snooze, at(7, 0, 5));
    // The server first re-enabled it, then not: the snooze outlives both.
    s.on_input(Synced(vec![one_shot(true)]), at(7, 0, 6));
    s.on_input(Synced(vec![one_shot(false)]), at(7, 0, 7));
    assert!(s.is_snoozed());
    let again = next_ring(&mut s, at(7, 0, 7), 10 * MIN);
    assert_eq!(again, Some(at(7, 0, 5) + OURS));
    s.on_input(Synced(Vec::new()), at(7, 10, 0));
    assert!(!s.is_ringing());
}

#[test]
fn a_one_shot_alarm_rung_early_by_the_server_still_rings_here() {
    let mut s = booted(vec![one_shot(true)]);
    tell(&mut s, ServerAlarmState::Ringing, at(6, 59, 45));
    s.on_input(Synced(vec![one_shot(false)]), at(6, 59, 47));
    assert!(s.on_input(Tick, at(7, 0, 0)).contains(&Ringing(true)));
    s.on_input(Synced(vec![one_shot(false)]), at(7, 0, 2));
    s.on_input(Stop, at(7, 0, 5));
    assert_eq!(next_ring(&mut s, at(7, 0, 5), 10 * MIN), None);
    assert_eq!(s.next_deadline(at(7, 10, 0)), None);
}

#[test]
fn a_one_shot_alarm_disabled_before_the_server_says_it_rings_still_rings_here() {
    let mut s = booted(vec![one_shot(true)]);
    tell(&mut s, Idle, at(6, 59, 1));
    s.on_input(Synced(vec![one_shot(false)]), at(6, 59, 50));
    tell(&mut s, ServerAlarmState::Ringing, at(6, 59, 51));
    assert_eq!(next_ring(&mut s, at(6, 59, 51), MIN), Some(at(7, 0, 0)));
    s.on_input(Synced(vec![one_shot(false)]), at(7, 0, 2));
    assert!(!s.alarms()[0].enabled);
    assert!(s.is_ringing());
    s.on_input(Stop, at(7, 0, 5));
    assert_eq!(s.next_deadline(at(7, 0, 5)), None);
}

#[test]
fn an_alarm_disabled_by_the_user_before_it_is_due_does_not_ring() {
    let moved = LocalAlarm {
        time_s: 7 * 3600 + 60,
        ..one_shot(false)
    };
    let weekly = |enabled| LocalAlarm {
        enabled,
        ..alarm("once", 7, 0)
    };
    for (what, now, from, to) in [
        ("not due", at(6, 59, 29), one_shot(true), one_shot(false)),
        ("repeats", at(6, 59, 50), weekly(true), weekly(false)),
        ("moved", at(6, 59, 45), one_shot(true), moved),
        (
            "already off",
            at(6, 59, 45),
            one_shot(false),
            one_shot(false),
        ),
    ] {
        let mut s = booted(vec![from]);
        tell(&mut s, ServerAlarmState::Ringing, now);
        s.on_input(Synced(vec![to]), now);
        assert_eq!(next_ring(&mut s, now, 5 * MIN), None, "{what}");
    }
}

#[test]
fn a_url_too_long_is_not_kept() {
    let with = |len: usize| LocalAlarm {
        url: Some("u".repeat(len)),
        ..alarm("a", 7, 0)
    };
    let mut s = booted(Vec::new());
    s.on_input(Synced(vec![with(MAX_URL)]), at(6, 59, 1));
    assert_eq!(s.alarms()[0].url.as_ref().map(String::len), Some(MAX_URL));
    s.on_input(Synced(vec![with(MAX_URL + 1)]), at(6, 59, 2));
    assert_eq!(s.alarms()[0].url, None);
    // The next read brings the same url: nothing changed, nothing is written.
    let out = s.on_input(Synced(vec![with(MAX_URL + 1)]), at(6, 59, 3));
    assert!(out.is_empty());
    assert!(s.on_input(Tick, at(7, 0, 0)).contains(&Ringing(true)));
}

#[test]
fn a_snooze_outlives_a_server_that_forgot_the_player() {
    let start = at(7, 0, 10);
    for away in [false, true] {
        for stopped in [false, true] {
            let mut s = ringing_both();
            tell(&mut s, Snoozed, start);
            assert!(s.is_snoozed());
            s.on_input(Server { connected: false }, start + SEC);
            if away {
                tell(&mut s, Idle, start + 320 * SEC);
                tell(&mut s, Snoozed, start + 321 * SEC);
            }
            s.on_input(Server { connected: true }, start + 330 * SEC);
            tell(&mut s, Idle, start + 331 * SEC);
            assert!(s.is_snoozed());
            if stopped {
                tell(&mut s, Snoozed, start + 332 * SEC);
                tell(&mut s, Idle, start + 333 * SEC);
            }
            assert_eq!(s.is_snoozed(), !stopped);
        }
    }
}

fn told(actions: &[AlarmAction]) -> Vec<Answer> {
    let told = actions.iter().filter_map(|a| match a {
        AlarmAction::Tell(untold) => Some(untold.answer),
        _ => None,
    });
    told.collect()
}

/// The 7:00 alarm ringing here since 7:00:00, on a server whose clock is late and that waits for
/// it.
fn ringing_before_the_server() -> Scheduler {
    let mut s = booted(vec![alarm("a", 7, 0)]);
    tell_next(&mut s, Idle, Some(unix(7, 0, 0)), at(6, 59, 1));
    assert!(s.on_input(Tick, at(7, 0, 0)).contains(&Ringing(true)));
    s
}

#[test]
fn a_late_server_that_starts_an_alarm_answered_here_is_told_the_answer_once() {
    for (answers, expected) in [
        (vec![Stop], Answer::Stopped),
        (vec![Snooze], Answer::Snoozed),
        (vec![Snooze, Stop], Answer::Stopped),
    ] {
        let mut s = ringing_before_the_server();
        for (i, answer) in (0..).zip(answers) {
            s.on_input(answer, at(7, 0, 5 + i));
        }
        let snoozed = s.is_snoozed();
        let tomorrow = Some(unix(24 + 7, 0, 0));
        let started = tell_next(&mut s, ServerAlarmState::Ringing, tomorrow, at(7, 0, 40));
        assert_eq!(told(&started), [expected]);
        let again = tell_next(&mut s, ServerAlarmState::Ringing, tomorrow, at(7, 0, 41));
        assert_eq!(told(&again), []);
        let over = tell_next(&mut s, Idle, tomorrow, at(7, 0, 42));
        assert_eq!(told(&over), []);
        assert_eq!((s.is_ringing(), s.is_snoozed()), (false, snoozed));
        let restarted = tell_next(&mut s, ServerAlarmState::Ringing, tomorrow, at(7, 0, 43));
        assert_eq!(told(&restarted), []);
    }
}

/// Two alarms five minutes apart, on a server whose clock is six minutes ahead: it rings the
/// second one when the player joins it, and the first is not due here yet.
fn second_alarm_on_a_server_ahead() -> Scheduler {
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 7, 5)]);
    let next = Some(unix(24 + 7, 0, 0));
    tell_next(&mut s, ServerAlarmState::Ringing, next, at(6, 59, 10));
    assert!(s.on_input(Tick, at(7, 0, 0)).contains(&Ringing(true)));
    s
}

/// The same alarms on a server whose clock is late: joined while it rings the first one, which it
/// still does when the second starts here.
fn first_alarm_on_a_server_behind() -> Scheduler {
    let mut s = booted(vec![alarm("a", 7, 0), alarm("b", 7, 5)]);
    s.on_input(Tick, at(7, 0, 0));
    let next = Some(unix(7, 5, 0));
    tell_next(&mut s, ServerAlarmState::Ringing, next, at(7, 4, 0));
    assert!(s.on_input(Tick, at(7, 5, 0)).contains(&Ringing(true)));
    s
}

#[test]
fn an_answer_on_the_server_to_an_alarm_close_to_the_one_ringing_here_does_not_end_it() {
    for answer in [Idle, Snoozed] {
        let mut s = second_alarm_on_a_server_ahead();
        tell_next(&mut s, answer, Some(unix(24 + 7, 0, 0)), at(7, 0, 30));
        assert!(s.is_ringing(), "ahead, {answer:?}");

        let mut s = first_alarm_on_a_server_behind();
        tell_next(&mut s, answer, Some(unix(7, 5, 0)), at(7, 5, 5));
        assert!(s.is_ringing(), "behind, {answer:?}");
    }
}

#[test]
fn a_stop_on_the_server_after_its_own_shorter_snooze_ends_the_snooze_here() {
    let mut s = snoozed_both();
    let again = at(7, 0, 11) + THEIRS;
    tell(&mut s, ServerAlarmState::Ringing, again);
    assert!(s.is_snoozed());
    tell(&mut s, Idle, again + 10 * SEC);
    assert!(!s.is_snoozed());
    assert_eq!(next_ring(&mut s, again + 10 * SEC, 10 * MIN), None);
}
