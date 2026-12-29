//! LMS forgets a player away for more than five minutes, with the alarm it was ringing.

use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{AlarmAction, AlarmConfig, AlarmInput, LocalAlarm, Saved, Scheduler as Device};
use melosik_core::{ServerAlarm, ServerAlarmState};

use AlarmInput::{Boot, Player, Server, Tick};
use ServerAlarmState::{Idle, Ringing};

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

fn tell(s: &mut Scheduler, state: ServerAlarmState, now: SystemTime) -> Vec<AlarmAction> {
    let alarm = ServerAlarm {
        state: Some(state),
        next: Some(DUE + 86_400),
        snooze: None,
        playing: state == Ringing,
        volume: None,
    };
    s.on_input(AlarmInput::ServerAlarm(Some(alarm)), now)
}

/// The alarm of 7:00 rings with the stream of the server.
fn ringing() -> Scheduler {
    let alarm = LocalAlarm {
        id: "a".into(),
        time_s: 7 * 3600,
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: Some(70),
        url: Some("http://radio.example/a".into()),
        station: None,
        shuffle: None,
    };
    let saved = Saved {
        alarms: vec![alarm],
        ..Saved::default()
    };
    let cfg = AlarmConfig {
        fallback_delay: 30 * SEC,
        catch_up_max: 10 * MIN,
        snooze: 9 * MIN,
        ring_max: RING_MAX,
        volume: 50,
    };
    let mut s = Scheduler::new(saved, cfg, TimeZone::UTC);
    s.on_input(Server { connected: true }, due() - MIN);
    s.on_input(Boot, due() - MIN);
    tell(&mut s, Idle, due() - MIN);
    s.on_input(Tick, due());
    s.on_input(Player { playing: true }, due() + SEC);
    tell(&mut s, Ringing, due() + SEC);
    s
}

fn away(s: &mut Scheduler, now: SystemTime) {
    s.on_input(Player { playing: false }, now);
    s.on_input(Server { connected: false }, now);
    s.on_input(Tick, now);
}

#[test]
fn a_ring_goes_on_when_the_server_forgot_the_player() {
    let mut s = ringing();
    away(&mut s, due() + MIN);
    s.on_input(Server { connected: true }, due() + 8 * MIN);
    let out = tell(&mut s, Idle, due() + 8 * MIN);
    assert!(s.is_ringing(), "{out:?}");
    assert!(!out.contains(&AlarmAction::StopLocal), "{out:?}");
    s.on_input(Tick, due() + RING_MAX);
    assert!(!s.is_ringing(), "the ring outlived its longest length");
}

#[test]
fn a_ring_goes_on_when_the_server_says_idle_while_the_player_is_away() {
    let mut s = ringing();
    away(&mut s, due() + MIN);
    tell(&mut s, Idle, due() + 6 * MIN);
    s.on_input(Server { connected: true }, due() + 8 * MIN);
    tell(&mut s, Idle, due() + 8 * MIN);
    assert!(s.is_ringing());
}

#[test]
fn a_ring_stopped_from_another_device_ends_while_the_player_is_connected() {
    let mut s = ringing();
    tell(&mut s, Idle, due() + MIN);
    assert!(!s.is_ringing());

    // A short absence: the server still rings at the return.
    let mut s = ringing();
    away(&mut s, due() + MIN);
    s.on_input(Server { connected: true }, due() + 2 * MIN);
    tell(&mut s, Ringing, due() + 2 * MIN);
    assert!(s.is_ringing());
    tell(&mut s, Idle, due() + 3 * MIN);
    assert!(!s.is_ringing());
}
