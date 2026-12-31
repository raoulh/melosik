//! The volume of a ring, that the knob changes.

use std::net::Ipv4Addr;
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    AlarmAction, AlarmConfig, AlarmInput, KnobOf, KnownServer, LocalAlarm, MIN_RING_VOLUME, Saved,
    Scheduler as Device, Standing, turned,
};
use melosik_core::{BUILT_IN_SOUND, ServerAlarm, ServerAlarmState};

use AlarmAction::{LocalVolume, Persist, PlayLocal, Ringing, ServerVolume};
use AlarmInput::{
    Boot, Chosen, Identified, Joined, Player, Server, Snooze, Stop, Tick, Turn, Turned,
    VolumeChosen,
};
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

#[test]
fn a_volume_already_chosen_is_not_written_again() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    assert!(s.on_input(Tick, at(7, 0, 4)).contains(&Persist));
    s.on_input(Turned(60), at(7, 0, 5));
    assert!(!s.on_input(Tick, at(7, 0, 6)).contains(&Persist));
}

/// Snoozed by the server too, then ringing again on both sides with the volume of the player at
/// `knob`. The stream is only heard at the end.
fn snoozed_at(volume: u8, knob: u8, turned: Option<u8>, server_first: bool) -> Vec<AlarmAction> {
    let mut s = booted(alarm(volume), true);
    tell(&mut s, Idle, false, MUSIC, at(6, 59, 1));
    s.on_input(Tick, at(7, 0, 0));
    tell(&mut s, ServerAlarmState::Ringing, true, volume, at(7, 0, 0));
    s.on_input(Player { playing: true }, at(7, 0, 1));
    if let Some(turned) = turned {
        s.on_input(Turned(turned), at(7, 0, 3));
        tell(&mut s, ServerAlarmState::Ringing, true, turned, at(7, 0, 4));
    }
    s.on_input(Snooze, at(7, 0, 10));
    let before = turned.unwrap_or(volume);
    tell(&mut s, Snoozed, false, before, at(7, 0, 11));
    s.on_input(Player { playing: false }, at(7, 0, 11));
    tell(&mut s, Snoozed, true, knob, at(7, 1, 0));

    let again = at(7, 0, 10) + SNOOZE;
    let mut out = Vec::new();
    let rings = |s: &mut Scheduler, now| tell(s, ServerAlarmState::Ringing, true, knob, now);
    if server_first {
        out.extend(rings(&mut s, again - SEC));
        out.extend(rings_again(&mut s, again - SEC, again));
    } else {
        out.extend(rings_again(&mut s, at(7, 1, 0), again));
        out.extend(rings(&mut s, again + SEC));
    }
    let at_once = volumes(&out);
    out.extend(tell(
        &mut s,
        ServerAlarmState::Ringing,
        true,
        before,
        again + 2 * SEC,
    ));
    out.extend(s.on_input(Player { playing: true }, again + 3 * SEC));
    out.extend(wait(&mut s, again + 3 * SEC, again + 5 * SEC));
    // Chosen on another device: the alarm does not insist.
    out.extend(tell(
        &mut s,
        ServerAlarmState::Ringing,
        true,
        45,
        again + 5 * SEC,
    ));
    out.extend(wait(&mut s, again + 5 * SEC, again + 40 * SEC));
    assert_eq!(volumes(&out), at_once, "asked before the stream is heard");
    at_once
}

#[test]
fn a_ring_after_a_snooze_is_at_its_level_whatever_the_music_was_set_to() {
    for knob in [0, 5, MUSIC] {
        for (turned, level) in [(None, ALARM), (Some(60), 60)] {
            for server_first in [false, true] {
                assert_eq!(
                    snoozed_at(ALARM, knob, turned, server_first),
                    [ServerVolume { volume: level }],
                    "music at {knob}, turned to {turned:?}, server first: {server_first}"
                );
            }
        }
    }
    let out = snoozed_at(4, MUSIC, None, false);
    assert_eq!(out, [ServerVolume { volume: 4 }], "an alarm set that low");
}

#[test]
fn a_ring_after_a_snooze_is_given_its_level_even_when_the_server_seems_to_have_it() {
    for server_first in [false, true] {
        let out = snoozed_at(ALARM, ALARM, None, server_first);
        assert_eq!(out, [ServerVolume { volume: ALARM }]);
        let out = snoozed_at(ALARM, 60, Some(60), server_first);
        assert_eq!(out, [ServerVolume { volume: 60 }]);
    }
}

/// Turned to 60 and snoozed, then ringing again at the time returned, with 60 the only volume the
/// server told since.
fn ringing_again_at_60() -> (Scheduler, SystemTime) {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    tell(&mut s, ServerAlarmState::Ringing, true, 60, at(7, 0, 4));
    s.on_input(Snooze, at(7, 0, 10));
    tell(&mut s, Snoozed, false, 60, at(7, 0, 11));
    s.on_input(Player { playing: false }, at(7, 0, 11));
    let again = at(7, 0, 10) + SNOOZE;
    tell(&mut s, ServerAlarmState::Ringing, true, 60, again - SEC);
    let mut out = rings_again(&mut s, again - SEC, again);
    out.extend(s.on_input(Player { playing: true }, again));
    assert_eq!(volumes(&out), [ServerVolume { volume: 60 }]);
    (s, again)
}

#[test]
fn a_ring_after_a_snooze_does_not_stay_at_the_volume_of_a_last_notch_for_the_music() {
    let ringing = ServerAlarmState::Ringing;
    let level = [ServerVolume { volume: 60 }];
    let (mut s, again) = ringing_again_at_60();
    // The notch left just before the ring, and lands after the level.
    let mut out = tell(&mut s, ringing, true, 2, again + SEC);
    out.extend(wait(&mut s, again + SEC, again + 4 * SEC));
    assert_eq!(volumes(&out), level);
    let out = wait(&mut s, again + 4 * SEC, again + 7 * SEC);
    assert_eq!(out, level, "that order was lost");
    let mut out = tell(&mut s, ringing, true, 60, again + 8 * SEC);
    out.extend(wait(&mut s, again + 8 * SEC, again + 10 * SEC));
    out.extend(tell(&mut s, ringing, true, 45, again + 11 * SEC));
    out.extend(wait(&mut s, again + 11 * SEC, again + MIN));
    assert_eq!(volumes(&out), [], "45 was chosen on another device");
}

#[test]
fn a_volume_from_before_the_order_does_not_pass_for_its_effect() {
    let ringing = ServerAlarmState::Ringing;
    let (mut s, again) = ringing_again_at_60();
    let mut out = tell(&mut s, ringing, true, 60, again + SEC);
    out.extend(tell(&mut s, ringing, true, 2, again + 2 * SEC));
    out.extend(wait(&mut s, again + 2 * SEC, again + 4 * SEC));
    assert_eq!(volumes(&out), [ServerVolume { volume: 60 }]);
}

#[test]
fn a_server_that_never_takes_the_level_of_a_ring_is_left_alone() {
    let (mut s, again) = ringing_again_at_60();
    tell(&mut s, ServerAlarmState::Ringing, true, 2, again + SEC);
    let out = wait(&mut s, again + SEC, again + MIN);
    assert!((5..=12).contains(&out.len()), "{out:?}");
    assert_eq!(wait(&mut s, again + MIN, again + 3 * MIN), []);
}

#[test]
fn a_notch_the_server_missed_is_sent_again_while_its_ring_lasts() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    let out = wait(&mut s, at(7, 0, 3), at(7, 0, 6));
    assert_eq!(out, [ServerVolume { volume: 60 }]);
    s.on_input(Snooze, at(7, 0, 7));
    assert_eq!(wait(&mut s, at(7, 0, 7), at(7, 0, 40)), []);
}

/// Ticks every second, without a word of the server.
fn wait(s: &mut Scheduler, from: SystemTime, to: SystemTime) -> Vec<AlarmAction> {
    let mut out = Vec::new();
    let mut now = from;
    while now < to {
        now += SEC;
        out.extend(volumes(&s.on_input(Tick, now)));
    }
    out
}

#[test]
fn music_that_plays_on_after_the_ring_keeps_its_volume_at_its_end() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    s.on_input(Stop, at(7, 0, 10));
    let mut out = tell(&mut s, Idle, true, 60, at(7, 0, 11));
    out.extend(wait(&mut s, at(7, 0, 11), at(7, 0, 20)));
    out.extend(tell(&mut s, Idle, false, 60, at(7, 0, 20)));
    out.extend(wait(&mut s, at(7, 0, 20), at(7, 1, 0)));
    assert_eq!(volumes(&out), []);
}

#[test]
fn the_volume_of_the_music_is_asked_again_as_long_as_the_server_does_not_have_it() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    s.on_input(Stop, at(7, 0, 10));
    let out = tell(&mut s, Idle, false, 60, at(7, 0, 11));
    let back = [ServerVolume { volume: MUSIC }];
    assert_eq!(volumes(&out), back);
    assert_eq!(wait(&mut s, at(7, 0, 11), at(7, 0, 17)), back, "lost");
    let mut out = tell(&mut s, Idle, false, MUSIC, at(7, 0, 18));
    // The volume of the ring is one like another from there.
    out.extend(tell(&mut s, Idle, false, 60, at(7, 0, 20)));
    out.extend(wait(&mut s, at(7, 0, 20), at(7, 0, 40)));
    assert_eq!(volumes(&out), []);
}

#[test]
fn a_server_that_never_takes_the_volume_of_the_music_is_left_alone() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    s.on_input(Stop, at(7, 0, 10));
    tell(&mut s, Idle, false, 60, at(7, 0, 11));
    let out = wait(&mut s, at(7, 0, 11), at(7, 1, 0));
    assert!((2..=6).contains(&out.len()), "{out:?}");
    assert_eq!(wait(&mut s, at(7, 1, 0), at(7, 3, 0)), []);
}

#[test]
fn the_volume_from_before_two_rings_in_a_row_comes_back_after_the_second() {
    let mut first = alarm(60);
    first.id = "b".into();
    first.time_s -= 60;
    let saved = Saved {
        alarms: vec![first, alarm(ALARM)],
        ..Saved::default()
    };
    let mut s = load(saved, true, at(6, 58, 0));
    let ringing = ServerAlarmState::Ringing;
    tell(&mut s, Idle, false, MUSIC, at(6, 58, 1));
    s.on_input(Tick, at(6, 59, 0));
    tell(&mut s, ringing, true, 60, at(6, 59, 0));
    s.on_input(Player { playing: true }, at(6, 59, 1));
    s.on_input(Turned(50), at(6, 59, 5));
    tell(&mut s, ringing, true, 50, at(6, 59, 6));
    let mut out = s.on_input(Stop, at(6, 59, 58));
    // The second one starts before the end of the first is over.
    out.extend(tell(&mut s, Idle, true, 50, at(6, 59, 59)));
    out.extend(s.on_input(Tick, at(7, 0, 0)));
    out.extend(tell(&mut s, ringing, true, ALARM, at(7, 0, 1)));
    out.extend(s.on_input(Tick, at(7, 0, 5)));
    out.extend(s.on_input(Stop, at(7, 0, 10)));
    out.extend(tell(&mut s, Idle, false, ALARM, at(7, 0, 11)));
    assert_eq!(volumes(&out), [], "the server puts its own back first");
    let out = tell(&mut s, Idle, false, 50, at(7, 0, 12));
    assert_eq!(volumes(&out), [ServerVolume { volume: MUSIC }]);
}

/// A ring turned to 50 and stopped, a volume chosen for the music `before` the next one, which
/// begins at 7:00:00; the server took the choice.
fn rings_after_a_choice(before: Duration) -> Scheduler {
    let mut first = alarm(60);
    first.id = "b".into();
    first.time_s -= 60;
    let saved = Saved {
        alarms: vec![first, alarm(ALARM)],
        ..Saved::default()
    };
    let mut s = load(saved, true, at(6, 58, 0));
    let ringing = ServerAlarmState::Ringing;
    tell(&mut s, Idle, false, MUSIC, at(6, 58, 1));
    s.on_input(Tick, at(6, 59, 0));
    tell(&mut s, ringing, true, 60, at(6, 59, 0));
    s.on_input(Player { playing: true }, at(6, 59, 1));
    s.on_input(Turned(50), at(6, 59, 5));
    tell(&mut s, ringing, true, 50, at(6, 59, 6));
    s.on_input(Stop, at(6, 59, 50));
    tell(&mut s, Idle, false, 50, at(6, 59, 51));
    assert_eq!(s.volume_owed(), Some(MUSIC));
    s.on_input(Chosen(MUSIC + 2), at(7, 0, 0) - before);
    let out = s.on_input(Tick, at(7, 0, 0));
    assert!(out.contains(&Ringing(true)), "{out:?}");
    assert_eq!(volumes(&out), [], "the server does not ring yet");
    s
}

/// Music at 28 turned to [`MUSIC`] `before` the ring of 7:00:00, with no ring before: the server
/// took it.
fn rings_after_a_notch(before: Duration) -> Scheduler {
    let mut s = booted(alarm(ALARM), true);
    let notch = at(7, 0, 0) - before;
    tell(&mut s, Idle, true, MUSIC - 2, at(6, 59, 1));
    s.on_input(Player { playing: true }, at(6, 59, 1));
    let mut out = s.on_input(VolumeChosen(MUSIC), notch);
    assert_eq!(s.volume_owed(), None);
    out.extend(tell(&mut s, Idle, true, MUSIC, notch + SEC / 2));
    out.extend(s.on_input(Tick, at(7, 0, 0)));
    assert_eq!(volumes(&out), [], "{before:?}: not rung there yet");
    s
}

#[test]
fn a_ring_just_after_an_ordinary_notch_sends_its_level_once_and_the_music_gets_its_own_back() {
    for before in [SEC, 5 * SEC - Duration::from_millis(1)] {
        let mut s = rings_after_a_notch(before);
        let ringing = ServerAlarmState::Ringing;
        let mut out = tell(&mut s, ringing, true, MUSIC, at(7, 0, 1));
        let level = ServerVolume { volume: ALARM };
        assert_eq!(volumes(&out), [level], "{before:?}");
        out = tell(&mut s, ringing, true, ALARM, at(7, 0, 2));
        out.extend(wait(&mut s, at(7, 0, 2), at(7, 0, 40)));
        assert_eq!(volumes(&out), [], "{before:?}");
        s.on_input(Stop, at(7, 0, 41));
        assert_eq!(s.volume_owed(), Some(MUSIC), "{before:?}");
        out = tell(&mut s, Idle, false, ALARM, at(7, 0, 42));
        let back = ServerVolume { volume: MUSIC };
        assert_eq!(volumes(&out), [back], "{before:?}");
    }
}

/// Music at 40 turned to 42 a second before the ring of 7:00:00: the server told nothing since.
fn rings_after_an_untold_notch() -> Scheduler {
    let mut s = booted(alarm(ALARM), true);
    tell(&mut s, Idle, false, 40, at(6, 59, 1));
    s.on_input(VolumeChosen(42), at(6, 59, 59));
    s
}

/// Its ring begins with the server at `volume`, here first or not, and gets its own level.
fn begins_at(s: &mut Scheduler, volume: u8, here_first: bool) {
    let ringing = ServerAlarmState::Ringing;
    let mut out = vec![];
    if here_first {
        out.extend(s.on_input(Tick, at(7, 0, 0)));
    }
    out.extend(tell(s, ringing, true, volume, at(7, 0, 0)));
    assert_eq!(volumes(&out), [ServerVolume { volume: ALARM }]);
    s.on_input(Player { playing: true }, at(7, 0, 0));
    let mut out = tell(s, ringing, true, ALARM, at(7, 0, 1));
    out.extend(wait(s, at(7, 0, 1), at(7, 0, 40)));
    out.extend(s.on_input(Stop, at(7, 0, 41)));
    assert_eq!(volumes(&out), []);
}

#[test]
fn a_notch_taken_just_before_the_volume_of_a_ring_is_the_one_of_the_music_after_it() {
    for here_first in [false, true] {
        let mut s = rings_after_an_untold_notch();
        begins_at(&mut s, ALARM, here_first);
        let out = tell(&mut s, Idle, false, ALARM, at(7, 0, 42));
        assert_eq!(volumes(&out), [ServerVolume { volume: 42 }]);
        assert_eq!(told_every_second(&mut s, 42, 43), []);
        assert_eq!(s.volume_owed(), None);
    }
}

#[test]
fn a_notch_taken_just_after_the_volume_of_a_ring_is_the_one_of_the_music_after_it() {
    for here_first in [false, true] {
        let mut s = rings_after_an_untold_notch();
        begins_at(&mut s, 42, here_first);
        // It noted 40 before its alarm, and puts it back itself.
        let out = tell(&mut s, Idle, false, 40, at(7, 0, 42));
        assert_eq!(s.volume_owed(), Some(42));
        assert_eq!(volumes(&out), [ServerVolume { volume: 42 }]);
        assert_eq!(told_every_second(&mut s, 42, 43), []);
        assert_eq!(s.volume_owed(), None);
    }
}

#[test]
fn a_notch_taken_just_before_a_ring_outlives_a_cut_with_the_same_server() {
    for here_first in [false, true] {
        let mut s = rings_after_an_untold_notch();
        let cut = at(6, 59, 59) + SEC / 4;
        s.on_input(Server { connected: false }, cut);
        s.on_input(AlarmInput::ServerAlarm(None), cut);
        s.on_input(Server { connected: true }, cut + SEC / 4);
        begins_at(&mut s, ALARM, here_first);
        let out = tell(&mut s, Idle, false, ALARM, at(7, 0, 42));
        assert_eq!(volumes(&out), [ServerVolume { volume: 42 }]);
    }
}

#[test]
fn a_volume_told_between_a_notch_and_the_ring_is_the_one_of_the_music_after_it() {
    let mut s = rings_after_an_untold_notch();
    tell(&mut s, Idle, false, 50, at(6, 59, 59) + SEC / 2);
    begins_at(&mut s, ALARM, false);
    let out = tell(&mut s, Idle, false, ALARM, at(7, 0, 42));
    assert_eq!(volumes(&out), [ServerVolume { volume: 50 }]);
}

#[test]
fn a_notch_counted_from_the_level_of_a_snoozed_ring_is_not_the_volume_of_the_music() {
    let mut s = ringing_there();
    s.on_input(Snooze, at(7, 0, 10));
    tell(&mut s, Snoozed, false, ALARM, at(7, 0, 11));
    let end = at(7, 9, 10);
    s.on_input(VolumeChosen(ALARM + 2), end - SEC / 2);
    assert!(rings_again(&mut s, end - SEC, end).contains(&Ringing(true)));
    tell(&mut s, ServerAlarmState::Ringing, true, ALARM + 2, end);
    s.on_input(Stop, end + 10 * SEC);
    assert_eq!(s.volume_owed(), Some(MUSIC));
}

#[test]
fn a_notch_of_a_snooze_is_not_the_volume_of_the_music_when_that_one_is_not_known() {
    // Started during the snooze: the volume from before the alarm was never told here.
    let mut s = booted(alarm(ALARM), true);
    tell(&mut s, Snoozed, false, ALARM, at(6, 59, 1));
    s.on_input(VolumeChosen(ALARM + 2), at(6, 59, 59));
    begins_at(&mut s, ALARM, false);
    let mut out = tell(&mut s, Idle, false, ALARM, at(7, 0, 42));
    out.extend(told_every_second(&mut s, ALARM, 43));
    assert_eq!(volumes(&out), []);
}

#[test]
fn a_volume_chosen_on_another_server_is_not_the_one_of_the_music_of_the_usual_one() {
    let server = |n: u8| KnownServer {
        uuid: Some(n.to_string()),
        address: Ipv4Addr::new(192, 0, 2, n),
        name: None,
        chosen: None,
    };
    let join = |s: &mut Scheduler, n: u8, now| {
        s.on_input(AlarmInput::ServerAlarm(None), now);
        s.on_input(Joined(server(n).address), now);
        s.on_input(Server { connected: true }, now);
        let server = server(n);
        s.on_input(Identified { server, choice: 0 }, now);
    };
    for here_first in [false, true] {
        let saved = Saved {
            alarms: vec![alarm(ALARM)],
            usual: Some(server(1)),
            ..Saved::default()
        };
        let mut s = load(saved, true, at(6, 59, 0));
        tell(&mut s, Idle, false, 40, at(6, 59, 1));
        join(&mut s, 2, at(6, 59, 50));
        assert_eq!(s.standing(), Standing::Other);
        s.on_input(VolumeChosen(60), at(6, 59, 58));
        join(&mut s, 1, at(6, 59, 59));
        assert_eq!(s.standing(), Standing::Usual);
        begins_at(&mut s, ALARM, here_first);
        let out = tell(&mut s, Idle, false, ALARM, at(7, 0, 42));
        assert_eq!(volumes(&out), [ServerVolume { volume: 40 }]);
    }
}

#[test]
fn a_ring_without_a_recent_notch_sends_nothing() {
    for before in [5 * SEC, 6 * SEC] {
        let mut s = rings_after_a_notch(before);
        let ringing = ServerAlarmState::Ringing;
        let mut out = tell(&mut s, ringing, true, MUSIC, at(7, 0, 1));
        out.extend(wait(&mut s, at(7, 0, 1), at(7, 0, 40)));
        assert_eq!(volumes(&out), [], "{before:?}");
    }
}

#[test]
fn a_ring_that_follows_a_choice_for_the_music_sends_its_level_once() {
    // The choice may reach the server before the alarm sets its volume, or after.
    let just_in_time = 5 * SEC - Duration::from_millis(1);
    for (before, told) in [(SEC, MUSIC + 2), (SEC, ALARM), (just_in_time, ALARM)] {
        let mut s = rings_after_a_choice(before);
        let ringing = ServerAlarmState::Ringing;
        let mut out = tell(&mut s, ringing, true, told, at(7, 0, 1));
        let level = ServerVolume { volume: ALARM };
        assert_eq!(volumes(&out), [level], "{before:?}, {told}");
        out = tell(&mut s, ringing, true, ALARM, at(7, 0, 2));
        out.extend(wait(&mut s, at(7, 0, 2), at(7, 0, 40)));
        assert_eq!(volumes(&out), [], "{before:?}, {told}");
        s.on_input(Stop, at(7, 0, 41));
        let out = tell(&mut s, Idle, false, ALARM, at(7, 0, 42));
        let back = ServerVolume { volume: MUSIC + 2 };
        assert_eq!(volumes(&out), [back], "{before:?}, {told}: the last choice");
    }
}

#[test]
fn a_ring_long_after_a_choice_for_the_music_sends_nothing() {
    for before in [5 * SEC, 6 * SEC] {
        let mut s = rings_after_a_choice(before);
        let ringing = ServerAlarmState::Ringing;
        let mut out = tell(&mut s, ringing, true, MUSIC + 2, at(7, 0, 1));
        out.extend(wait(&mut s, at(7, 0, 1), at(7, 0, 40)));
        assert_eq!(volumes(&out), [], "{before:?}");
    }
}

#[test]
fn the_level_of_a_ring_that_follows_a_choice_is_sent_again_when_lost_not_for_ever() {
    let mut s = rings_after_a_choice(SEC);
    let start = at(7, 0, 1);
    let out = tell(&mut s, ServerAlarmState::Ringing, true, MUSIC + 2, start);
    let level = ServerVolume { volume: ALARM };
    assert_eq!(volumes(&out), std::slice::from_ref(&level));
    let out = s.on_input(Tick, start + Duration::from_millis(2400));
    assert_eq!(volumes(&out), []);
    let out = s.on_input(Tick, start + Duration::from_millis(2500));
    assert_eq!(volumes(&out), [level]);
    let out = wait(&mut s, start + 3 * SEC, start + MIN);
    assert!((4..=12).contains(&out.len()), "{out:?}");
    assert_eq!(wait(&mut s, start + MIN, start + 3 * MIN), []);
}

#[test]
fn the_volume_of_a_ring_seen_late_is_nobody_s_choice() {
    let ringing = ServerAlarmState::Ringing;
    for late in [60, 64] {
        let mut s = ringing_there();
        s.on_input(Turned(60), at(7, 0, 3));
        tell(&mut s, ringing, true, 60, at(7, 0, 4));
        s.on_input(Turned(64), at(7, 0, 9));
        s.on_input(Turned(66), at(7, 0, 9));
        s.on_input(Stop, at(7, 0, 10));
        let out = tell(&mut s, Idle, false, late, at(7, 0, 11));
        assert_eq!(volumes(&out), [], "{late}: not the last one sent");
        let out = tell(&mut s, Idle, false, 66, at(7, 0, 12));
        assert_eq!(volumes(&out), [ServerVolume { volume: MUSIC }], "{late}");
    }
}

/// Stopped on the device, before the server tells anything about it. `turned`: by the knob.
fn just_stopped(turned: Option<u8>) -> Scheduler {
    let mut s = ringing_there();
    if let Some(volume) = turned {
        s.on_input(Turned(volume), at(7, 0, 3));
        let ringing = ServerAlarmState::Ringing;
        tell(&mut s, ringing, true, volume, at(7, 0, 4));
    }
    assert_eq!(s.volume_owed(), None, "the ring goes on");
    s.on_input(Stop, at(7, 0, 10));
    s
}

#[test]
fn the_music_is_owed_its_volume_as_long_as_the_server_holds_the_one_of_the_ring() {
    for turned in [None, Some(60)] {
        let held = turned.unwrap_or(ALARM);
        let mut s = just_stopped(turned);
        assert_eq!(s.volume_owed(), Some(MUSIC), "{turned:?}");
        tell(&mut s, Idle, false, held, at(7, 0, 11));
        assert_eq!(s.volume_owed(), Some(MUSIC), "{turned:?}");
        tell(&mut s, Idle, false, MUSIC, at(7, 0, 12));
        assert_eq!(s.volume_owed(), None, "{turned:?}: told");
        s.on_input(Server { connected: false }, at(7, 1, 0));
        assert_eq!(s.volume_owed(), None, "{turned:?}: long over");
    }
}

#[test]
fn the_music_is_owed_its_volume_after_a_ring_that_went_on_with_the_sound_from_here() {
    let mut s = ringing_there();
    s.on_input(Player { playing: false }, at(7, 0, 5));
    for second in 1..=60 {
        s.on_input(Tick, at(7, 0, 5) + second * SEC);
    }
    assert_eq!(s.knob(), KnobOf::Ring);
    s.on_input(Turn(-10), at(7, 1, 10));
    s.on_input(Stop, at(7, 1, 20));
    assert_eq!(s.volume_owed(), Some(MUSIC));
}

#[test]
fn the_music_is_owed_nothing_when_its_volume_is_unknown_or_another_was_chosen() {
    let mut s = booted(alarm(ALARM), true);
    s.on_input(Tick, at(7, 0, 0));
    tell(&mut s, ServerAlarmState::Ringing, true, ALARM, at(7, 0, 0));
    s.on_input(Player { playing: true }, at(7, 0, 1));
    s.on_input(Stop, at(7, 0, 10));
    assert_eq!(s.volume_owed(), None, "never told");

    let mut s = just_stopped(None);
    tell(&mut s, Idle, false, 45, at(7, 0, 11));
    assert_eq!(s.volume_owed(), None, "chosen elsewhere");
}

#[test]
fn music_that_plays_on_after_a_ring_is_owed_nothing_once_it_settled() {
    for turned in [None, Some(60)] {
        let held = turned.unwrap_or(ALARM);
        let mut s = just_stopped(turned);
        tell(&mut s, Idle, true, held, at(7, 0, 11));
        assert_eq!(s.volume_owed(), Some(MUSIC), "{turned:?}");
        s.on_input(Tick, at(7, 0, 17));
        assert_eq!(s.volume_owed(), None, "{turned:?}");
    }
}

#[test]
fn a_snooze_owes_nothing_to_the_music_yet() {
    let mut s = ringing_there();
    s.on_input(Turned(60), at(7, 0, 3));
    s.on_input(Snooze, at(7, 0, 10));
    tell(&mut s, Snoozed, false, 60, at(7, 0, 11));
    assert_eq!(s.volume_owed(), None);
    s.on_input(Stop, at(7, 0, 20));
    assert_eq!(s.volume_owed(), Some(MUSIC));
}

#[test]
fn a_volume_chosen_right_after_a_ring_is_the_one_the_music_keeps() {
    for turned in [None, Some(60)] {
        let held = turned.unwrap_or(ALARM);
        let mut s = just_stopped(turned);
        let mut out = s.on_input(Chosen(MUSIC + 2), at(7, 0, 11));
        assert_eq!(s.volume_owed(), Some(MUSIC + 2), "for the next notch");
        out.extend(tell(&mut s, Idle, false, held, at(7, 0, 12)));
        assert_eq!(volumes(&out), [], "{turned:?}: the knob sent it already");
        out.extend(tell(&mut s, Idle, false, MUSIC + 2, at(7, 0, 13)));
        for second in 14..60 {
            out.extend(s.on_input(Tick, at(7, 0, second)));
        }
        assert_eq!(volumes(&out), [], "{turned:?}");
        assert_eq!(s.volume_owed(), None);
    }
}

#[test]
fn a_chosen_volume_the_server_did_not_take_is_the_one_given_back() {
    let mut s = just_stopped(Some(60));
    s.on_input(Chosen(MUSIC + 2), at(7, 0, 11));
    let mut out = Vec::new();
    for second in 12..19 {
        out.extend(tell(&mut s, Idle, false, 60, at(7, 0, second)));
    }
    assert_eq!(volumes(&out), [ServerVolume { volume: MUSIC + 2 }]);
}

/// Turned up twice then stopped at 7:00:05: the server took the first volume, the second one never
/// left. `told`: the first one was told during the ring.
fn stopped_with_a_notch_on_its_way(told: bool) -> Scheduler {
    let mut s = ringing_there();
    s.on_input(Turned(ALARM + 2), at(7, 0, 3));
    if told {
        let ringing = ServerAlarmState::Ringing;
        tell(&mut s, ringing, true, ALARM + 2, at(7, 0, 4));
    }
    s.on_input(Turned(ALARM + 4), at(7, 0, 4));
    s.on_input(Stop, at(7, 0, 5));
    s
}

/// A server that holds `volume` once its alarm is over, up to 7:00:59, and takes what it is sent.
fn told_every_second(s: &mut Scheduler, mut volume: u8, from: u64) -> Vec<AlarmAction> {
    let mut sent = Vec::new();
    for second in from..60 {
        let out = volumes(&tell(s, Idle, false, volume, at(7, 0, second)));
        if let Some(ServerVolume { volume: asked }) = out.last() {
            volume = *asked;
        }
        sent.extend(out);
    }
    sent
}

#[test]
fn the_music_gets_its_volume_back_when_the_last_notch_of_the_ring_never_left() {
    for told in [false, true] {
        let mut s = stopped_with_a_notch_on_its_way(told);
        let out = told_every_second(&mut s, ALARM + 2, 6);
        assert_eq!(volumes(&out), [ServerVolume { volume: MUSIC }], "{told}");
        assert_eq!(s.volume_owed(), None, "{told}: over");
    }
}

#[test]
fn the_volume_owed_holds_while_the_server_tells_any_level_of_the_ring() {
    for told in [false, true] {
        for later in [6, 9] {
            let mut s = stopped_with_a_notch_on_its_way(told);
            tell(&mut s, Idle, true, ALARM + 2, at(7, 0, 6));
            s.on_input(Tick, at(7, 0, later));
            assert_eq!(s.volume_owed(), Some(MUSIC), "{told}, {later}");
            s.on_input(Chosen(MUSIC + 2), at(7, 0, later));
            let out = told_every_second(&mut s, MUSIC + 2, later + 1);
            assert_eq!(volumes(&out), [], "{told}, {later}: the knob sent it");
            assert_eq!(s.volume_owed(), None, "{told}, {later}");
        }
    }
}

#[test]
fn a_volume_that_is_no_level_of_the_ring_was_chosen_elsewhere_and_stays() {
    for told in [false, true] {
        let mut s = stopped_with_a_notch_on_its_way(told);
        let out = told_every_second(&mut s, ALARM + 3, 6);
        assert_eq!(volumes(&out), [], "{told}");
        assert_eq!(s.volume_owed(), None, "{told}");
    }
}

#[test]
fn a_ring_turned_through_the_volume_of_the_music_gives_it_back_once() {
    let mut s = ringing_there();
    for volume in [MUSIC + 2, MUSIC, MUSIC - 2] {
        s.on_input(Turned(volume), at(7, 0, 3));
    }
    s.on_input(Stop, at(7, 0, 5));
    let out = told_every_second(&mut s, MUSIC - 2, 6);
    assert_eq!(volumes(&out), [ServerVolume { volume: MUSIC }]);
    assert_eq!(s.volume_owed(), None);
}

#[test]
fn the_levels_of_a_ring_are_forgotten_once_the_music_has_its_volume() {
    let mut s = stopped_with_a_notch_on_its_way(true);
    told_every_second(&mut s, ALARM + 2, 6);
    let out = tell(&mut s, Idle, false, ALARM + 2, at(7, 1, 0));
    assert_eq!(volumes(&out), [], "chosen since");
    assert_eq!(s.volume_owed(), None);
}
