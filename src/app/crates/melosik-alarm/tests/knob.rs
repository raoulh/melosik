//! The volume of a ring, that the knob changes.

use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    AlarmAction, AlarmConfig, AlarmInput, KnobOf, LocalAlarm, MIN_RING_VOLUME, Saved,
    Scheduler as Device, turned,
};
use melosik_core::{BUILT_IN_SOUND, ServerAlarm, ServerAlarmState};

use AlarmAction::{LocalVolume, Persist, PlayLocal, Ringing, ServerVolume};
use AlarmInput::{Boot, Player, Server, Snooze, Stop, Tick, Turn, Turned};
use ServerAlarmState::{Idle, Snoozed};

mod bench;
use bench::Scheduler;

const SEC: Duration = Duration::from_secs(1);
const MIN: Duration = Duration::from_secs(60);
const SNOOZE: Duration = Duration::from_secs(9 * 60);
/// Wednesday 2026-12-16 00:00 UTC.
const MIDNIGHT: u64 = 1_797_379_200;
/// The volume of the music before the alarm, then of the alarm.
const MUSIC: u8 = 30;
const ALARM: u8 = 70;

fn at(h: u64, m: u64, s: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(MIDNIGHT + h * 3600 + m * 60 + s)
}

fn alarm(volume: u8) -> LocalAlarm {
    LocalAlarm {
        id: "a".into(),
        time_s: 7 * 3600,
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: Some(volume),
        url: None,
        station: None,
        shuffle: None,
    }
}

fn load(saved: Saved, connected: bool, now: SystemTime) -> Scheduler {
    let cfg = AlarmConfig {
        fallback_delay: 30 * SEC,
        catch_up_max: 10 * MIN,
        snooze: SNOOZE,
        ring_max: 60 * MIN,
        volume: 50,
    };
    let mut s = Scheduler::new(saved, cfg, TimeZone::UTC);
    s.on_input(Server { connected }, now);
    s.on_input(Boot, now);
    s
}

fn booted(alarm: LocalAlarm, connected: bool) -> Scheduler {
    let saved = Saved {
        alarms: vec![alarm],
        ..Saved::default()
    };
    load(saved, connected, at(6, 59, 0))
}

/// Ringing with the built-in sound, no server there.
fn ringing_here(volume: u8) -> Scheduler {
    let mut s = booted(alarm(volume), false);
    let out = s.on_input(Tick, at(7, 0, 0));
    assert!(out.contains(&PlayLocal { volume }), "{out:?}");
    s
}

fn tell(
    s: &mut Scheduler,
    state: ServerAlarmState,
    playing: bool,
    volume: u8,
    now: SystemTime,
) -> Vec<AlarmAction> {
    let alarm = ServerAlarm {
        state: Some(state),
        next: None,
        snooze: None,
        playing,
        volume: Some(volume),
    };
    s.on_input(AlarmInput::ServerAlarm(Some(alarm)), now)
}

/// Ringing with the stream of the server.
fn ringing_there() -> Scheduler {
    let mut s = booted(alarm(ALARM), true);
    tell(&mut s, Idle, false, MUSIC, at(6, 59, 1));
    s.on_input(Tick, at(7, 0, 0));
    tell(&mut s, ServerAlarmState::Ringing, true, ALARM, at(7, 0, 0));
    s.on_input(Player { playing: true }, at(7, 0, 1));
    assert_eq!(s.knob(), KnobOf::ServerRing);
    s
}

fn volumes(actions: &[AlarmAction]) -> Vec<AlarmAction> {
    let of_volume = |a: &&AlarmAction| {
        matches!(
            a,
            PlayLocal { .. } | LocalVolume { .. } | ServerVolume { .. }
        )
    };
    actions.iter().filter(of_volume).cloned().collect()
}

/// Ticks every second up to the next ring, which must come at `until`.
fn rings_again(s: &mut Scheduler, from: SystemTime, until: SystemTime) -> Vec<AlarmAction> {
    let mut t = from;
    loop {
        t += SEC;
        assert!(t <= until);
        let out = s.on_input(Tick, t);
        if out.contains(&Ringing(true)) {
            assert_eq!(t, until);
            return out;
        }
    }
}

#[test]
fn a_turn_stays_between_the_floor_and_the_top() {
    let floor = MIN_RING_VOLUME;
    for (from, by, to) in [
        (50, 2, 52),
        (50, -2, 48),
        (99, 2, 100),
        (100, 2, 100),
        (100, i32::MAX, 100),
        (11, -2, floor),
        (floor, -2, floor),
        (50, i32::MIN, floor),
        (floor, 2, 12),
        (4, 2, floor),
        (4, -2, 4),
        (0, -2, 0),
        (0, 2, floor),
        (4, 0, 4),
        (9, 20, 29),
    ] {
        assert_eq!(turned(from, by), to, "{from} by {by}");
    }
}

#[test]
fn a_turn_changes_the_sound_heard_here_at_once_and_not_the_alarm() {
    let mut s = ringing_here(ALARM);
    assert_eq!(s.knob(), KnobOf::Ring);
    let out = s.on_input(Turn(-2), at(7, 0, 3));
    assert_eq!(out, [LocalVolume { volume: 68 }]);
    let out = s.on_input(Turn(-100), at(7, 0, 3));
    assert_eq!(out, [LocalVolume { volume: 10 }]);
    assert_eq!(s.on_input(Turn(-2), at(7, 0, 3)), [], "at the floor");
    assert_eq!(s.alarms()[0].volume, Some(ALARM));
}

#[test]
fn a_ring_set_under_the_floor_is_only_turned_up() {
    let mut s = ringing_here(4);
    assert_eq!(s.on_input(Turn(-2), at(7, 0, 1)), []);
    let out = s.on_input(Turn(2), at(7, 0, 2));
    assert_eq!(out, [LocalVolume { volume: 10 }]);
}

#[test]
fn the_choice_is_written_once_the_knob_leaves_time_for_it() {
    let mut s = ringing_here(ALARM);
    s.on_input(Tick, at(7, 0, 1));
    for _ in 0..5 {
        assert!(!s.on_input(Turn(2), at(7, 0, 2)).contains(&Persist));
    }
    assert!(s.on_input(Tick, at(7, 0, 3)).contains(&Persist));
    assert!(!s.on_input(Tick, at(7, 0, 4)).contains(&Persist));
}

#[test]
fn the_choice_holds_after_each_snooze_and_not_for_the_next_day() {
    let mut s = ringing_here(ALARM);
    s.on_input(Turn(-20), at(7, 0, 3));
    let mut now = at(7, 0, 10);
    for _ in 0..2 {
        s.on_input(Snooze, now);
        assert_eq!(s.knob(), KnobOf::Music);
        assert_eq!(s.on_input(Turn(-20), now), [], "the music's");
        let out = rings_again(&mut s, now, now + SNOOZE);
        assert_eq!(volumes(&out), [PlayLocal { volume: 50 }]);
        now += SNOOZE + SEC;
    }
    s.on_input(Stop, now);
    let out = rings_again(&mut s, at(30, 59, 0), at(31, 0, 0));
    assert_eq!(volumes(&out), [PlayLocal { volume: ALARM }]);
}

#[test]
fn the_choice_holds_across_a_restart_of_the_app() {
    let mut s = ringing_here(ALARM);
    s.on_input(Turn(-20), at(7, 0, 3));
    let mut again = load(s.saved(), false, at(7, 0, 20));
    let out = again.on_input(Tick, at(7, 0, 21));
    assert!(again.is_ringing(), "{out:?}");
    assert_eq!(
        again.on_input(Turn(2), at(7, 0, 22)),
        [LocalVolume { volume: 52 }]
    );
    again.on_input(Snooze, at(7, 0, 30));
    let mut again = load(again.saved(), false, at(7, 1, 0));
    let out = rings_again(&mut again, at(7, 1, 0), at(7, 0, 30) + SNOOZE);
    assert_eq!(volumes(&out), [PlayLocal { volume: 52 }]);
}

#[test]
fn the_choice_follows_the_sound_from_here_to_the_server_and_back() {
    let mut s = ringing_here(ALARM);
    s.on_input(Turn(-20), at(7, 0, 3));
    s.on_input(Server { connected: true }, at(7, 0, 4));
    tell(&mut s, ServerAlarmState::Ringing, true, ALARM, at(7, 0, 5));
    let out = s.on_input(Player { playing: true }, at(7, 0, 5));
    assert!(out.contains(&AlarmAction::StopLocal));
    assert_eq!(volumes(&out), [ServerVolume { volume: 50 }]);
    assert_eq!(s.knob(), KnobOf::ServerRing);
    // The knob goes on in LMS, then the stream dies.
    assert_eq!(volumes(&s.on_input(Turned(44), at(7, 0, 8))), []);
    s.on_input(Player { playing: false }, at(7, 0, 9));
    assert_eq!(s.knob(), KnobOf::Ring);
    let out = s.on_input(Server { connected: false }, at(7, 0, 10));
    assert_eq!(volumes(&out), [PlayLocal { volume: 44 }]);
}

#[test]
fn a_turn_before_the_stream_starts_is_taken_by_the_first_sound() {
    let ringing = || {
        let mut s = booted(alarm(ALARM), true);
        s.on_input(Tick, at(7, 0, 0));
        assert_eq!(s.knob(), KnobOf::Ring, "nothing is heard yet");
        assert_eq!(volumes(&s.on_input(Turn(-20), at(7, 0, 2))), []);
        s
    };
    let out = ringing().on_input(Player { playing: true }, at(7, 0, 5));
    assert_eq!(volumes(&out), [ServerVolume { volume: 50 }]);
    let out = ringing().on_input(Tick, at(7, 0, 30));
    assert_eq!(volumes(&out), [PlayLocal { volume: 50 }]);
}

#[test]
fn a_choice_made_in_lms_is_asked_again_only_after_a_snooze() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    let out = tell(&mut s, ServerAlarmState::Ringing, true, 60, at(7, 0, 4));
    assert_eq!(volumes(&out), []);
    s.on_input(Snooze, at(7, 0, 10));
    tell(&mut s, Snoozed, false, 60, at(7, 0, 11));
    s.on_input(Player { playing: false }, at(7, 0, 11));
    let again = at(7, 0, 10) + SNOOZE;
    let mut out = rings_again(&mut s, at(7, 0, 11), again);
    // The knob was the music's meanwhile.
    out.extend(tell(
        &mut s,
        ServerAlarmState::Ringing,
        true,
        20,
        again + SEC,
    ));
    out.extend(s.on_input(Player { playing: true }, again + SEC));
    assert_eq!(volumes(&out), [ServerVolume { volume: 60 }]);
}

#[test]
fn a_ring_nobody_turned_leaves_the_volume_of_the_server() {
    let mut s = ringing_there();
    let mut out = s.on_input(Stop, at(7, 0, 10));
    out.extend(tell(&mut s, Idle, false, ALARM, at(7, 0, 11)));
    out.extend(tell(&mut s, Idle, false, MUSIC, at(7, 0, 12)));
    assert_eq!(volumes(&out), []);
}

#[test]
fn the_music_gets_its_volume_back_after_a_ring_that_was_turned() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    s.on_input(Stop, at(7, 0, 10));
    let out = tell(&mut s, Idle, true, 60, at(7, 0, 11));
    assert_eq!(volumes(&out), [], "still heard");
    let out = tell(&mut s, Idle, false, 60, at(7, 0, 12));
    assert_eq!(volumes(&out), [ServerVolume { volume: MUSIC }]);
    let out = tell(&mut s, Idle, false, 60, at(7, 0, 13));
    assert_eq!(volumes(&out), [], "once");
}

#[test]
fn a_snooze_does_not_give_the_music_its_volume_back() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    s.on_input(Snooze, at(7, 0, 10));
    let out = tell(&mut s, Snoozed, false, 60, at(7, 0, 11));
    assert_eq!(volumes(&out), []);
    s.on_input(Stop, at(7, 0, 20));
    let out = tell(&mut s, Idle, false, 60, at(7, 0, 21));
    assert_eq!(volumes(&out), [ServerVolume { volume: MUSIC }]);
}

#[test]
fn a_volume_changed_since_the_ring_is_left_alone() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    s.on_input(Stop, at(7, 0, 10));
    for (volume, second) in [(35, 11), (60, 12)] {
        let out = tell(&mut s, Idle, false, volume, at(7, 0, second));
        assert_eq!(volumes(&out), [], "{volume}");
    }
}

#[test]
fn a_ring_of_the_built_in_sound_asks_nothing_of_the_server() {
    let built_in = LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        ..alarm(ALARM)
    };
    let mut s = booted(built_in, true);
    tell(&mut s, Idle, false, MUSIC, at(6, 59, 1));
    s.on_input(Player { playing: true }, at(6, 59, 2));
    let mut out = s.on_input(Tick, at(7, 0, 0));
    assert_eq!(s.knob(), KnobOf::Ring, "over the music");
    out.extend(s.on_input(Turn(-20), at(7, 0, 1)));
    s.on_input(Player { playing: false }, at(7, 0, 2));
    out.extend(s.on_input(Stop, at(7, 0, 5)));
    out.extend(tell(&mut s, Idle, false, MUSIC, at(7, 0, 6)));
    let expected = [PlayLocal { volume: ALARM }, LocalVolume { volume: 50 }];
    assert_eq!(volumes(&out), expected);
}
