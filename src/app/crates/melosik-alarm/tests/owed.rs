//! The answers given while the server is away, told or dropped at its return.

// Clippy's in-tests exemption does not reach the helpers of an integration test.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    AlarmAction, AlarmConfig, AlarmInput, Answer, LocalAlarm, MAX_TRIES, RETURN_WINDOW, SAME_ALARM,
    Saved, Scheduler as Device, Untold,
};
use melosik_core::{BUILT_IN_SOUND, ServerAlarm, ServerAlarmState};

use AlarmInput::{Asked, Boot, Server, Snooze, Stop, Tick};
use ServerAlarmState::{Idle, Ringing, Snoozed};

mod bench;
use bench::Scheduler;

const SEC: Duration = Duration::from_secs(1);
const MIN: Duration = Duration::from_secs(60);
const RING_MAX: Duration = Duration::from_secs(3600);
/// Wednesday 2026-12-16 07:00 UTC.
const DUE: u64 = 1_797_379_200 + 7 * 3600;

fn due() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(DUE)
}

fn alarm(id: &str, time_s: u32, url: Option<&str>) -> LocalAlarm {
    LocalAlarm {
        id: id.into(),
        time_s,
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: Some(70),
        url: url.map(Into::into),
        station: None,
        shuffle: None,
    }
}

fn cfg() -> AlarmConfig {
    AlarmConfig {
        fallback_delay: 30 * SEC,
        catch_up_max: 10 * MIN,
        snooze: 9 * MIN,
        ring_max: RING_MAX,
        volume: 50,
    }
}

/// Ringing since 7:00 here and on the server, which is lost at 7:00:05.
fn cut(alarms: Vec<LocalAlarm>) -> Scheduler {
    let saved = Saved {
        alarms,
        ..Saved::default()
    };
    let mut s = Scheduler::new(saved, cfg(), TimeZone::UTC);
    let before = due() - MIN;
    s.on_input(Server { connected: true }, before);
    s.on_input(Boot, before);
    state(&mut s, Idle, false, before);
    s.on_input(Tick, due());
    assert!(s.is_ringing());
    state(&mut s, Ringing, true, due() + SEC);
    leave(&mut s, due() + 5 * SEC);
    s
}

fn seven() -> Vec<LocalAlarm> {
    vec![alarm("a", 7 * 3600, None)]
}

fn leave(s: &mut Scheduler, now: SystemTime) {
    s.on_input(Server { connected: false }, now);
    s.on_input(AlarmInput::ServerAlarm(None), now);
}

/// The next alarm of the server, as it tells it: once one rings, the one of tomorrow.
fn state(
    s: &mut Scheduler,
    state: ServerAlarmState,
    playing: bool,
    now: SystemTime,
) -> Vec<Untold> {
    let day = if now > due() { 86400 } else { 0 };
    state_due(s, state, playing, DUE + day, now)
}

fn state_due(
    s: &mut Scheduler,
    state: ServerAlarmState,
    playing: bool,
    next: u64,
    now: SystemTime,
) -> Vec<Untold> {
    let alarm = ServerAlarm {
        state: Some(state),
        next: Some(next),
        snooze: None,
        playing,
        volume: None,
    };
    told(&s.on_input(AlarmInput::ServerAlarm(Some(alarm)), now))
}

fn told(actions: &[AlarmAction]) -> Vec<Untold> {
    let told = actions.iter().filter_map(|a| match a {
        AlarmAction::Tell(untold) => Some(*untold),
        _ => None,
    });
    told.collect()
}

fn answers(told: &[Untold]) -> Vec<Answer> {
    told.iter().map(|u| u.answer).collect()
}

/// The answer given at `now` with no server to tell it to.
fn press(s: &mut Scheduler, input: AlarmInput, now: SystemTime) {
    let answer = match input {
        Snooze => Answer::Snoozed,
        _ if s.is_ringing() => Answer::Stopped,
        _ => Answer::SnoozeStopped,
    };
    let untold = s.answered(answer, now);
    s.on_input(input, now);
    if let Some(untold) = untold {
        let untold = s.telling(untold);
        s.owe(untold);
    }
}

/// The server and its alarm link are back.
fn come_back(s: &mut Scheduler, now: SystemTime) -> Vec<Untold> {
    s.on_input(AlarmInput::ServerAlarm(None), now);
    told(&s.on_input(Server { connected: true }, now))
}

#[test]
fn a_stop_is_told_once_at_the_return_of_a_server_still_ringing_or_snoozed() {
    for running in [Ringing, Snoozed] {
        let mut s = cut(seven());
        press(&mut s, Stop, due() + 10 * SEC);
        let back = due() + 60 * SEC;
        assert_eq!(come_back(&mut s, back), []);
        let got = state(&mut s, running, running == Ringing, back + SEC);
        let expected = Untold {
            answer: Answer::Stopped,
            due: due(),
            at: due() + 10 * SEC,
            built_in: false,
            tries: 0,
        };
        assert_eq!(got, [expected]);
        assert_eq!(state(&mut s, running, true, back + 2 * SEC), []);
        assert_eq!(state(&mut s, Idle, true, back + 3 * SEC), []);
    }
}

#[test]
fn a_snooze_is_told_to_a_server_still_ringing_and_keeps_its_own_end() {
    let mut s = cut(seven());
    press(&mut s, Snooze, due() + 10 * SEC);
    let back = due() + 60 * SEC;
    come_back(&mut s, back);
    let got = state(&mut s, Ringing, true, back + SEC);
    assert_eq!(answers(&got), [Answer::Snoozed]);
    let end = due() + 10 * SEC + 9 * MIN;
    s.on_input(Tick, end - SEC);
    assert!(!s.is_ringing());
    s.on_input(Tick, end);
    assert!(s.is_ringing());
}

#[test]
fn a_snooze_the_server_already_knows_is_not_told() {
    let mut s = cut(seven());
    press(&mut s, Snooze, due() + 10 * SEC);
    come_back(&mut s, due() + 60 * SEC);
    assert_eq!(state(&mut s, Snoozed, false, due() + 61 * SEC), []);
}

#[test]
fn a_snooze_then_a_stop_with_the_server_away_stop_what_it_still_plays() {
    for (running, expected) in [(Ringing, Answer::Stopped), (Snoozed, Answer::Stopped)] {
        let mut s = cut(seven());
        press(&mut s, Snooze, due() + 10 * SEC);
        press(&mut s, Stop, due() + 20 * SEC);
        come_back(&mut s, due() + 60 * SEC);
        let got = state(&mut s, running, true, due() + 61 * SEC);
        assert_eq!(answers(&got), [expected]);
    }
}

#[test]
fn the_end_of_a_snooze_the_server_knows_does_not_stop_its_music() {
    let snooze_stopped = |s: &mut Scheduler| {
        press(s, Snooze, due() + 10 * SEC);
        come_back(s, due() + 20 * SEC);
        state(s, Snoozed, false, due() + 21 * SEC);
        leave(s, due() + 30 * SEC);
        press(s, Stop, due() + 40 * SEC);
        come_back(s, due() + 60 * SEC);
    };
    // The snooze still runs, it ended meanwhile, or someone plays music since.
    for (now, playing, expected) in [
        (Snoozed, false, vec![Answer::SnoozeStopped]),
        (Ringing, true, vec![Answer::Stopped]),
        (Idle, true, vec![]),
    ] {
        let mut s = cut(seven());
        snooze_stopped(&mut s);
        let got = state(&mut s, now, playing, due() + 61 * SEC);
        assert_eq!(answers(&got), expected, "{now:?}");
    }
}

#[test]
fn an_answer_is_dropped_when_the_server_has_nothing_left_of_its_alarm() {
    for input in [Stop, Snooze] {
        let mut s = cut(seven());
        press(&mut s, input, due() + 10 * SEC);
        come_back(&mut s, due() + 60 * SEC);
        assert_eq!(state(&mut s, Idle, false, due() + 61 * SEC), []);
        assert_eq!(state(&mut s, Idle, true, due() + 62 * SEC), []);
        assert_eq!(state(&mut s, Ringing, true, due() + 63 * SEC), []);
    }
}

/// The server never says which alarm rings, only the next one it announced before the cut.
#[test]
fn an_answer_is_not_told_to_another_alarm_of_the_server() {
    for (off, input, expected) in [
        (SAME_ALARM, Stop, vec![Answer::Stopped]),
        (SAME_ALARM + SEC, Stop, vec![]),
        (SAME_ALARM + SEC, Snooze, vec![]),
        // Not due yet at the return: the alarm answered still rings.
        (2 * MIN, Stop, vec![Answer::Stopped]),
    ] {
        let mut s = cut(seven());
        s.on_input(Server { connected: true }, due() + 6 * SEC);
        let next = DUE + off.as_secs();
        state_due(&mut s, Ringing, true, next, due() + 6 * SEC);
        leave(&mut s, due() + 7 * SEC);
        press(&mut s, input, due() + 10 * SEC);
        come_back(&mut s, due() + 60 * SEC);
        let got = state_due(&mut s, Ringing, true, DUE + 86400, due() + 61 * SEC);
        assert_eq!(answers(&got), expected, "{off:?}");
        let got = state_due(&mut s, Ringing, true, DUE + 86400, due() + 62 * SEC);
        assert_eq!(got, [], "{off:?}");
    }
}

#[test]
fn music_started_again_for_a_forgotten_player_is_stopped_once() {
    let mut s = cut(seven());
    press(&mut s, Stop, due() + 10 * SEC);
    let back = due() + 6 * MIN;
    come_back(&mut s, back);
    let got = state(&mut s, Idle, true, back + 3 * SEC);
    assert_eq!(answers(&got), [Answer::Stopped]);
    assert_eq!(state(&mut s, Idle, true, back + 4 * SEC), []);
}

#[test]
fn music_that_comes_long_after_the_return_is_left_alone() {
    for (after, expected) in [(RETURN_WINDOW - SEC, 1), (RETURN_WINDOW, 0)] {
        let mut s = cut(seven());
        press(&mut s, Stop, due() + 10 * SEC);
        let back = due() + 6 * MIN;
        come_back(&mut s, back);
        assert_eq!(state(&mut s, Idle, true, back + after).len(), expected);
    }
}

#[test]
fn music_asked_from_the_screen_since_the_answer_is_left_alone() {
    for (asked, expected) in [(5 * SEC, 1), (20 * SEC, 0)] {
        let mut s = cut(seven());
        if asked < 10 * SEC {
            s.on_input(Asked, due() + asked);
        }
        press(&mut s, Stop, due() + 10 * SEC);
        if asked > 10 * SEC {
            s.on_input(Asked, due() + asked);
        }
        let back = due() + 6 * MIN;
        come_back(&mut s, back);
        assert_eq!(state(&mut s, Idle, true, back + 3 * SEC).len(), expected);
    }
}

#[test]
fn music_asked_since_outlives_the_end_of_the_alarm_on_the_server() {
    for running in [Ringing, Snoozed] {
        let mut s = cut(seven());
        press(&mut s, Stop, due() + 10 * SEC);
        s.on_input(Asked, due() + 20 * SEC);
        come_back(&mut s, due() + 60 * SEC);
        let got = state(&mut s, running, true, due() + 61 * SEC);
        assert_eq!(answers(&got), [Answer::SnoozeStopped]);
        // Told again after a failure, it still leaves the music.
        assert_eq!(failed(&mut s, got[0], due() + 62 * SEC), []);
        let got = state(&mut s, Ringing, true, due() + 63 * SEC);
        assert_eq!(answers(&got), [Answer::SnoozeStopped]);
    }
}

/// `untold` was sent, and the server did not take it or took only part of it.
fn failed(s: &mut Scheduler, mut untold: Untold, now: SystemTime) -> Vec<Untold> {
    untold.tries += 1;
    told(&s.on_input(AlarmInput::Untold(untold), now))
}

/// The alarm stopped with the server there, long after its return: the order leaves at once.
fn stop_told(s: &mut Scheduler, now: SystemTime) -> Untold {
    come_back(s, due() + 6 * SEC);
    state(s, Ringing, true, due() + 7 * SEC);
    let Some(untold) = s.answered(Answer::Stopped, now) else {
        panic!("no answer to tell");
    };
    s.on_input(Stop, now);
    s.telling(untold)
}

#[test]
fn music_left_by_a_stop_that_failed_halfway_is_stopped() {
    let at = due() + 20 * MIN;
    for state_first in [false, true] {
        for (asked, expected) in [(false, vec![Answer::Stopped]), (true, vec![])] {
            let mut s = cut(seven());
            let untold = stop_told(&mut s, at);
            if asked {
                s.on_input(Asked, at + SEC);
            }
            if state_first {
                assert_eq!(state(&mut s, Idle, true, at + SEC), []);
            }
            let mut got = failed(&mut s, untold, at + 2 * SEC);
            assert_eq!(got.is_empty(), !state_first || asked);
            got.extend(state(&mut s, Idle, true, at + 3 * SEC));
            assert_eq!(answers(&got), expected);
        }
    }
}

#[test]
fn a_stop_that_failed_halfway_leaves_the_music_started_after_a_silence() {
    let at = due() + 20 * MIN;
    let mut s = cut(seven());
    let untold = stop_told(&mut s, at);
    failed(&mut s, untold, at + SEC);
    assert_eq!(state(&mut s, Idle, false, at + 2 * SEC), []);
    assert_eq!(state(&mut s, Idle, true, at + 3 * SEC), []);
}

#[test]
fn an_order_said_to_fail_after_a_silence_is_not_told_again() {
    let at = due() + 20 * MIN;
    for music in [false, true] {
        let mut s = cut(seven());
        let untold = stop_told(&mut s, at);
        assert_eq!(state(&mut s, Idle, false, at + SEC), []);
        if music {
            assert_eq!(state(&mut s, Idle, true, at + 2 * SEC), []);
        }
        assert_eq!(failed(&mut s, untold, at + 3 * SEC), []);
        assert_eq!(state(&mut s, Idle, true, at + 4 * SEC), []);
        come_back(&mut s, at + 5 * SEC);
        assert_eq!(state(&mut s, Idle, true, at + 6 * SEC), []);
    }
}

#[test]
fn a_silence_while_the_player_is_away_does_not_tell_that_the_order_was_done() {
    let at = due() + 20 * MIN;
    let mut s = cut(seven());
    let untold = stop_told(&mut s, at);
    s.on_input(Server { connected: false }, at + SEC);
    state(&mut s, Idle, false, at + 2 * SEC);
    s.on_input(Server { connected: true }, at + 3 * SEC);
    assert_eq!(failed(&mut s, untold, at + 4 * SEC), []);
    let got = state(&mut s, Idle, true, at + 5 * SEC);
    assert_eq!(answers(&got), [Answer::Stopped]);
}

#[test]
fn an_alarm_ringing_again_after_a_silence_is_stopped() {
    let at = due() + 20 * MIN;
    let mut s = cut(seven());
    let untold = stop_told(&mut s, at);
    state(&mut s, Idle, false, at + SEC);
    state(&mut s, Ringing, true, at + 2 * SEC);
    let got = failed(&mut s, untold, at + 3 * SEC);
    assert_eq!(answers(&got), [Answer::Stopped]);
}

#[test]
fn a_snooze_said_to_fail_but_done_is_not_told_again_when_the_server_rings() {
    let at = due() + 10 * SEC;
    let mut s = cut(seven());
    come_back(&mut s, due() + 6 * SEC);
    state(&mut s, Ringing, true, due() + 7 * SEC);
    let untold = s.answered(Answer::Snoozed, at).expect("a ring to snooze");
    s.on_input(Snooze, at);
    let untold = s.telling(untold);
    assert_eq!(state(&mut s, Snoozed, false, at + SEC), []);
    assert_eq!(failed(&mut s, untold, at + 2 * SEC), []);
    assert_eq!(state(&mut s, Ringing, true, at + 9 * MIN), []);
}

#[test]
fn music_asked_after_a_snooze_outlives_it_and_the_snooze_still_rings() {
    let mut s = cut(seven());
    let at = due() + 10 * SEC;
    press(&mut s, Snooze, at);
    s.on_input(Asked, due() + 20 * SEC);
    come_back(&mut s, due() + 60 * SEC);
    let got = state(&mut s, Ringing, true, due() + 61 * SEC);
    assert_eq!(answers(&got), [Answer::SnoozeStopped]);
    assert_eq!(state(&mut s, Idle, true, due() + 62 * SEC), []);
    assert!(s.is_snoozed());
    s.on_input(Tick, at + 9 * MIN);
    assert!(s.is_ringing());
}

#[test]
fn an_answer_the_server_keeps_refusing_is_given_up() {
    for running in [Ringing, Idle] {
        let mut s = cut(seven());
        let mut at = due() + 20 * MIN;
        let mut untold = stop_told(&mut s, at);
        for _ in 1..MAX_TRIES {
            assert_eq!(failed(&mut s, untold, at), []);
            at += SEC;
            let got = state(&mut s, running, true, at);
            assert_eq!(answers(&got), [Answer::Stopped]);
            untold = got[0];
        }
        assert_eq!(failed(&mut s, untold, at), []);
        assert_eq!(state(&mut s, running, true, at + SEC), []);
    }
}

#[test]
fn a_new_answer_starts_its_tries_from_zero() {
    let mut s = cut(seven());
    press(&mut s, Snooze, due() + 10 * SEC);
    come_back(&mut s, due() + 20 * SEC);
    let got = state(&mut s, Ringing, true, due() + 21 * SEC);
    failed(&mut s, got[0], due() + 22 * SEC);
    press(&mut s, Stop, due() + 23 * SEC);
    let got = state(&mut s, Ringing, true, due() + 24 * SEC);
    assert_eq!(answers(&got), [Answer::Stopped]);
    assert_eq!(got[0].tries, 0);
}

#[test]
fn a_snooze_goes_on_when_the_music_started_again_is_stopped() {
    for url in [None, Some(BUILT_IN_SOUND)] {
        for (after, asked, expected) in [
            (3 * SEC, false, vec![Answer::Stopped]),
            (3 * SEC, true, vec![]),
            (RETURN_WINDOW, false, vec![]),
        ] {
            let mut s = cut(vec![alarm("a", 7 * 3600, url)]);
            press(&mut s, Snooze, due() + 10 * SEC);
            if asked {
                s.on_input(Asked, due() + 20 * SEC);
            }
            let back = due() + 6 * MIN;
            come_back(&mut s, back);
            let got = state(&mut s, Idle, true, back + after);
            assert_eq!(answers(&got), expected);
            state(&mut s, Idle, false, back + after + SEC);
            assert!(s.is_snoozed());
            let end = due() + 10 * SEC + 9 * MIN;
            s.on_input(Tick, end - SEC);
            assert!(!s.is_ringing());
            s.on_input(Tick, end);
            assert!(s.is_ringing());
        }
    }
}

#[test]
fn a_new_ring_drops_the_answer_to_the_one_before() {
    let next = alarm("b", 7 * 3600 + 60, None);
    let mut s = cut([seven(), vec![next]].concat());
    press(&mut s, Stop, due() + 10 * SEC);
    s.on_input(Tick, due() + 60 * SEC);
    assert!(s.is_ringing());
    come_back(&mut s, due() + 70 * SEC);
    assert_eq!(state(&mut s, Ringing, true, due() + 71 * SEC), []);
}

#[test]
fn an_answer_is_given_up_after_the_longest_ring() {
    for (after, expected) in [(RING_MAX - SEC, 1), (RING_MAX, 0)] {
        let mut s = cut(seven());
        press(&mut s, Stop, due() + 10 * SEC);
        let now = due() + 10 * SEC + after;
        come_back(&mut s, now);
        assert_eq!(state(&mut s, Ringing, true, now).len(), expected);
    }
}

#[test]
fn a_state_told_while_the_player_is_away_waits_for_its_return() {
    let mut s = cut(seven());
    press(&mut s, Stop, due() + 10 * SEC);
    let link = due() + 20 * SEC;
    assert_eq!(state(&mut s, Idle, false, link), []);
    assert_eq!(state(&mut s, Ringing, true, link + SEC), []);
    let got = told(&s.on_input(Server { connected: true }, link + 2 * SEC));
    assert_eq!(answers(&got), [Answer::Stopped]);
}

#[test]
fn an_order_that_failed_with_the_server_there_is_told_again_after_its_next_state() {
    for state_first in [false, true] {
        let mut s = cut(seven());
        come_back(&mut s, due() + 6 * SEC);
        state(&mut s, Ringing, true, due() + 7 * SEC);
        let untold = s.answered(Answer::Stopped, due() + 10 * SEC).unwrap();
        s.on_input(Stop, due() + 10 * SEC);
        let untold = s.telling(untold);

        let mut got = Vec::new();
        if state_first {
            assert_eq!(state(&mut s, Ringing, true, due() + 12 * SEC), []);
        }
        let out = s.on_input(AlarmInput::Untold(untold), due() + 13 * SEC);
        got.extend(told(&out));
        assert_eq!(got.len(), usize::from(state_first));
        got.extend(state(&mut s, Ringing, true, due() + 14 * SEC));
        assert_eq!(answers(&got), [Answer::Stopped]);
    }
}

#[test]
fn a_built_in_ring_only_stops_the_music_started_again() {
    let built_in = || vec![alarm("a", 7 * 3600, Some(BUILT_IN_SOUND))];
    for (running, playing, expected) in [
        (Idle, true, vec![Answer::Stopped]),
        (Idle, false, vec![]),
        (Ringing, true, vec![]),
    ] {
        let mut s = cut(built_in());
        press(&mut s, Stop, due() + 10 * SEC);
        come_back(&mut s, due() + 6 * MIN);
        let got = state(&mut s, running, playing, due() + 6 * MIN + SEC);
        assert_eq!(answers(&got), expected);
    }
}

#[test]
fn nothing_is_owed_without_a_ring_or_a_snooze() {
    let mut s = cut(seven());
    press(&mut s, Stop, due() + 10 * SEC);
    assert_eq!(s.answered(Answer::Stopped, due() + 11 * SEC), None);
}

/// The app started again at `now` with the file the other one left.
fn restarted(s: &Scheduler, now: SystemTime) -> Scheduler {
    let text = toml::to_string(&s.saved()).unwrap();
    let mut s = Scheduler::new(toml::from_str(&text).unwrap(), cfg(), TimeZone::UTC);
    s.on_input(Boot, now);
    s
}

#[test]
fn a_stop_given_before_a_restart_is_told_at_the_return_of_the_server() {
    let mut s = cut(seven());
    press(&mut s, Stop, due() + 10 * SEC);
    let mut s = restarted(&s, due() + 40 * SEC);
    come_back(&mut s, due() + 60 * SEC);
    let got = state(&mut s, Ringing, true, due() + 61 * SEC);
    assert_eq!(answers(&got), [Answer::Stopped]);
    assert_eq!(state(&mut s, Ringing, true, due() + 62 * SEC), []);
}

#[test]
fn an_answer_kept_across_a_restart_meets_the_conditions_of_one_that_was_not() {
    let back = due() + 60 * SEC;
    for (input, next, now, expected) in [
        (Stop, DUE, Snoozed, vec![Answer::Stopped]),
        (Snooze, DUE, Ringing, vec![Answer::Snoozed]),
        (Snooze, DUE, Snoozed, vec![]),
        (Stop, DUE, Idle, vec![]),
        // Another alarm than the one answered was to ring there next.
        (Stop, DUE + 120, Ringing, vec![Answer::Stopped]),
        (Stop, DUE + 31, Ringing, vec![]),
    ] {
        let mut s = cut(seven());
        s.on_input(Server { connected: true }, due() + 6 * SEC);
        state_due(&mut s, Ringing, true, next, due() + 6 * SEC);
        leave(&mut s, due() + 7 * SEC);
        press(&mut s, input, due() + 10 * SEC);
        for again in [false, true] {
            let mut s = restarted(&s, due() + 40 * SEC);
            if again {
                s = restarted(&s, due() + 50 * SEC);
            }
            come_back(&mut s, back);
            let got = state(&mut s, now, now == Ringing, back + SEC);
            assert_eq!(answers(&got), expected, "{next} {now:?}");
            assert_eq!(s.saved().answer, None, "{next} {now:?}");
        }
    }
}

#[test]
fn an_answer_whose_age_is_not_known_at_the_start_is_given_up() {
    let mut s = cut(seven());
    press(&mut s, Stop, due() + 10 * SEC);
    assert!(s.saved().answer.is_some());
    for (now, kept) in [
        (SystemTime::UNIX_EPOCH + MIN, false),
        (due() + 9 * SEC, false),
        (due() + 10 * SEC, true),
        (due() + 10 * SEC + RING_MAX, false),
    ] {
        let mut s = restarted(&s, now);
        come_back(&mut s, now);
        let got = state(&mut s, Ringing, true, now + SEC);
        assert_eq!(!got.is_empty(), kept, "{now:?}");
        assert_eq!(s.saved().answer, None, "{now:?}");
    }
}

#[test]
fn the_failures_of_an_answer_count_across_a_restart() {
    let mut s = cut(seven());
    press(&mut s, Stop, due() + 10 * SEC);
    let mut now = due() + 60 * SEC;
    come_back(&mut s, now);
    let mut sent = 0;
    while let [untold] = state(&mut s, Ringing, true, now)[..] {
        sent += 1;
        assert!(sent <= MAX_TRIES);
        failed(&mut s, untold, now);
        now += SEC;
        s = restarted(&s, now);
        come_back(&mut s, now);
    }
    assert_eq!(sent, MAX_TRIES);
}

#[test]
fn music_asked_since_the_answer_is_left_alone_after_a_restart() {
    for (asked, running, expected) in [
        (None, Idle, vec![Answer::Stopped]),
        (Some(20), Idle, vec![]),
        (None, Ringing, vec![Answer::Stopped]),
        (Some(20), Ringing, vec![Answer::SnoozeStopped]),
    ] {
        let mut s = cut(seven());
        press(&mut s, Stop, due() + 10 * SEC);
        if let Some(asked) = asked {
            let out = s.on_input(Asked, due() + asked * SEC);
            assert_eq!(out, [AlarmAction::Persist]);
            assert_eq!(s.on_input(Asked, due() + 2 * asked * SEC), []);
        }
        let s = restarted(&s, due() + 50 * SEC);
        let mut s = restarted(&s, due() + 55 * SEC);
        come_back(&mut s, due() + 60 * SEC);
        let got = state(&mut s, running, true, due() + 61 * SEC);
        assert_eq!(answers(&got), expected, "{asked:?} {running:?}");
    }
}

#[test]
fn an_answer_told_at_once_writes_nothing_more() {
    let mut s = cut(seven());
    come_back(&mut s, due() + 6 * SEC);
    state(&mut s, Ringing, true, due() + 7 * SEC);
    let writes = |actions: &[AlarmAction]| {
        let persist = |a: &&AlarmAction| **a == AlarmAction::Persist;
        actions.iter().filter(persist).count()
    };
    let now = due() + 5 * MIN;
    s.answered(Answer::Stopped, now).unwrap();
    // The end of the ring.
    assert_eq!(writes(&s.on_input(Stop, now)), 1);
    let idle = AlarmInput::ServerAlarm(Some(ServerAlarm {
        state: Some(Idle),
        next: Some(DUE + 86_400),
        ..ServerAlarm::default()
    }));
    assert_eq!(writes(&s.on_input(idle, now + SEC)), 0);
    assert_eq!(writes(&s.on_input(Tick, now + 2 * SEC)), 0);
}
