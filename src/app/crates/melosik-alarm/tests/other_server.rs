//! A ring, a snooze or an answer of one server once another was chosen by hand.

use std::net::Ipv4Addr;
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    Accepted, AlarmAction, AlarmConfig, AlarmInput, Answer, KnownServer, LocalAlarm, Saved,
    Scheduler as Device, Untold,
};
use melosik_core::{BUILT_IN_SOUND, RingSound, ServerAlarm, ServerAlarmState};

use AlarmAction::{PauseStream, PlayLocal, StopLocal};
use AlarmInput::{
    AlarmsOn, Boot, Deleted, Identified, Joined, Player, Server, ServerStop, Snooze, Stop, Synced,
    Tick,
};
use ServerAlarmState::{Idle, Ringing, Snoozed};

mod bench;
use bench::Scheduler;

const SEC: Duration = Duration::from_secs(1);
const MIN: Duration = Duration::from_secs(60);
const SNOOZE: Duration = Duration::from_secs(9 * 60);
const RING_MAX: Duration = Duration::from_secs(3600);
/// Wednesday 2026-12-16 07:00 UTC.
const DUE: u64 = 1_797_379_200 + 7 * 3600;
const OTHER: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 2);

fn due() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(DUE)
}

fn alarm(id: &str, time_s: u32, volume: Option<u8>) -> LocalAlarm {
    LocalAlarm {
        id: id.into(),
        time_s,
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume,
        url: Some("http://radio.example/a".into()),
        station: Some("Radio A".into()),
        shuffle: None,
    }
}

fn cfg() -> AlarmConfig {
    AlarmConfig {
        fallback_delay: 30 * SEC,
        catch_up_max: 10 * MIN,
        snooze: SNOOZE,
        ring_max: RING_MAX,
        volume: 50,
    }
}

/// Connected to the first server a minute before its alarm of 7:00, at volume 70.
fn before() -> Scheduler {
    let saved = Saved {
        alarms: vec![alarm("a", 7 * 3600, Some(70))],
        usual: Some(KnownServer {
            uuid: Some("one".into()),
            address: Ipv4Addr::new(192, 0, 2, 1),
            name: None,
            chosen: None,
        }),
        ..Saved::default()
    };
    let mut s = Scheduler::new(saved, cfg(), TimeZone::UTC);
    s.on_input(Server { connected: true }, due() - MIN);
    s.on_input(Boot, due() - MIN);
    s
}

/// The alarm rings with the stream of the first server.
fn ringing() -> Scheduler {
    let mut s = before();
    tell(&mut s, Idle, false, due() - MIN);
    s.on_input(Tick, due());
    s.on_input(Player { playing: true }, due() + SEC);
    tell(&mut s, Ringing, true, due() + SEC);
    assert_eq!(sound(&s), Some(RingSound::Server));
    s
}

/// The snooze was made at 7:00:10.
fn snoozed() -> Scheduler {
    let mut s = ringing();
    s.on_input(Snooze, due() + 10 * SEC);
    s
}

fn tell(
    s: &mut Scheduler,
    state: ServerAlarmState,
    playing: bool,
    now: SystemTime,
) -> Vec<AlarmAction> {
    let alarm = ServerAlarm {
        state: Some(state),
        next: Some(DUE + 86_400),
        snooze: None,
        playing,
        volume: None,
    };
    s.on_input(AlarmInput::ServerAlarm(Some(alarm)), now)
}

fn lose(s: &mut Scheduler, now: SystemTime) -> Vec<AlarmAction> {
    let mut out = s.on_input(Player { playing: false }, now);
    out.extend(s.on_input(Server { connected: false }, now));
    out.extend(s.on_input(AlarmInput::ServerAlarm(None), now));
    out
}

fn change(s: &mut Scheduler, now: SystemTime) -> Vec<AlarmAction> {
    let mut out = lose(s, now);
    out.extend(join_chosen(s, now));
    out
}

fn join_chosen(s: &mut Scheduler, now: SystemTime) -> Vec<AlarmAction> {
    let server = KnownServer {
        uuid: Some("two".into()),
        address: OTHER,
        name: None,
        chosen: Some("192.0.2.2:9000".into()),
    };
    let mut out = s.on_input(Joined(OTHER), now);
    out.extend(s.on_input(Server { connected: true }, now));
    out.extend(s.on_input(Identified { server, choice: 1 }, now));
    out
}

fn sound(s: &Scheduler) -> Option<RingSound> {
    s.ringing().map(|r| r.sound)
}

fn tells(actions: &[AlarmAction]) -> usize {
    let tells = actions.iter().filter(|a| matches!(a, AlarmAction::Tell(_)));
    tells.count()
}

/// The answer given at `now` with no server to tell it to.
fn press_alone(s: &mut Scheduler, input: AlarmInput, answer: Answer, now: SystemTime) {
    let Some(untold) = s.answered(answer, now) else {
        panic!("nothing to answer");
    };
    s.on_input(input, now);
    s.owe(untold);
}

#[test]
fn a_ring_outlives_the_alarms_of_another_server() {
    for alarms in [vec![], vec![alarm("b", 7 * 3600, None)]] {
        let mut s = ringing();
        let now = due() + 20 * SEC;
        let mut out = change(&mut s, now);
        out.extend(s.on_input(AlarmsOn(false), now + SEC));
        out.extend(s.on_input(Synced(alarms.clone()), now + SEC));
        out.extend(s.on_input(Deleted("a".into()), now + 2 * SEC));
        assert_eq!(sound(&s), Some(RingSound::BuiltIn));
        assert_eq!(s.alarms(), alarms);
        let plays: Vec<_> = out
            .iter()
            .filter(|a| matches!(a, PlayLocal { .. }))
            .collect();
        assert_eq!(plays, [&PlayLocal { volume: 70 }]);
        assert!(!out.contains(&StopLocal));

        let out = s.on_input(Stop, now + MIN);
        assert!(out.contains(&StopLocal));
        assert!(!s.is_ringing() && !s.is_snoozed());
    }
}

#[test]
fn a_ring_already_on_the_local_sound_is_not_cut_by_another_server() {
    let mut s = before();
    s.on_input(Server { connected: false }, due() - SEC);
    s.on_input(Tick, due());
    assert_eq!(sound(&s), Some(RingSound::Unreachable));
    let mut out = change(&mut s, due() + MIN);
    out.extend(s.on_input(Synced(vec![]), due() + MIN + SEC));
    out.extend(s.on_input(Player { playing: true }, due() + MIN + 2 * SEC));
    assert!(!out.contains(&StopLocal), "{out:?}");
    assert_eq!(sound(&s), Some(RingSound::BuiltIn));
}

#[test]
fn a_ring_of_another_server_still_ends_after_its_longest_length() {
    let mut s = ringing();
    change(&mut s, due() + MIN);
    s.on_input(Synced(vec![]), due() + MIN);
    s.on_input(Tick, due() + RING_MAX - SEC);
    assert!(s.is_ringing());
    s.on_input(Tick, due() + RING_MAX);
    assert!(!s.is_ringing());
}

#[test]
fn a_snooze_outlives_the_alarms_of_another_server_and_rings_at_its_end() {
    let mut s = snoozed();
    let end = due() + 10 * SEC + SNOOZE;
    change(&mut s, due() + MIN);
    s.on_input(AlarmInput::DefaultVolume(20), due() + MIN);
    s.on_input(AlarmsOn(false), due() + MIN);
    s.on_input(Synced(vec![]), due() + MIN);
    s.on_input(Deleted("a".into()), due() + MIN);
    assert_eq!(s.next_deadline(due() + 2 * MIN), Some(end));
    let upcoming = s.upcoming(due() + 2 * MIN).expect("the end of the snooze");
    assert_eq!((upcoming.station, upcoming.built_in), (None, true));

    s.on_input(Tick, end - SEC);
    assert!(!s.is_ringing());
    let out = s.on_input(Tick, end);
    assert!(out.contains(&PlayLocal { volume: 70 }), "{out:?}");
    assert_eq!(sound(&s), Some(RingSound::BuiltIn));

    // Snoozed again, it still is not an alarm of the new server.
    s.on_input(Snooze, end + SEC);
    s.on_input(Synced(vec![alarm("b", 3600, None)]), end + MIN);
    let out = s.on_input(Tick, end + SEC + SNOOZE);
    assert!(out.contains(&PlayLocal { volume: 70 }), "{out:?}");
}

#[test]
fn the_station_of_a_snooze_is_not_shown_once_its_server_is_left() {
    let mut s = snoozed();
    let station = |s: &Scheduler| s.upcoming(due() + 2 * MIN).and_then(|u| u.station);
    assert_eq!(station(&s).as_deref(), Some("Radio A"));
    change(&mut s, due() + MIN);
    assert_eq!(station(&s), None);
}

#[test]
fn the_same_server_back_without_the_alarm_ends_its_ring_and_its_snooze() {
    for mut s in [ringing(), snoozed()] {
        lose(&mut s, due() + 20 * SEC);
        s.on_input(Server { connected: true }, due() + 30 * SEC);
        assert!(s.current_id().is_some());
        s.on_input(Synced(vec![]), due() + 31 * SEC);
        assert_eq!(s.current_id(), None);
    }
}

#[test]
fn nothing_the_other_server_says_or_does_touches_the_ring() {
    let mut s = ringing();
    let now = due() + 20 * SEC;
    change(&mut s, now);
    s.on_input(Player { playing: true }, now + SEC);
    assert_eq!(sound(&s), Some(RingSound::BuiltIn));
    s.on_input(ServerStop, now + 2 * SEC);
    for state in [Idle, Ringing, Snoozed, Idle, Ringing, Idle] {
        assert_eq!(tells(&tell(&mut s, state, true, now + 3 * SEC)), 0);
        assert_eq!(s.current_id(), Some("a"), "{state:?}");
        assert!(s.is_ringing());
    }
    assert_eq!(s.answered(Answer::Stopped, now), None);
    s.on_input(Snooze, now + 4 * SEC);
    assert_eq!(s.answered(Answer::SnoozeStopped, now), None);
    for state in [Ringing, Snoozed, Idle] {
        tell(&mut s, state, true, now + 5 * SEC);
        assert!(s.is_snoozed(), "{state:?}");
    }
}

#[test]
fn an_answer_owed_to_a_server_is_told_to_that_one_only() {
    for (input, answer) in [(Stop, Answer::Stopped), (Snooze, Answer::Snoozed)] {
        let told_to = |other: bool| {
            let mut s = ringing();
            lose(&mut s, due() + 5 * SEC);
            press_alone(&mut s, input.clone(), answer, due() + 10 * SEC);
            let back = due() + MIN;
            let mut out = if other {
                join_chosen(&mut s, back)
            } else {
                s.on_input(Server { connected: true }, back)
            };
            out.extend(tell(&mut s, Ringing, true, back + SEC));
            out.extend(tell(&mut s, Idle, true, back + 2 * SEC));
            tells(&out)
        };
        assert_eq!(told_to(false), 1);
        assert_eq!(told_to(true), 0);
    }
}

#[test]
fn an_alarm_of_the_server_left_rings_alone_as_long_as_the_new_one_gave_no_list() {
    let mut s = before();
    change(&mut s, due() - 5 * SEC);
    let out = s.on_input(Tick, due());
    assert!(out.contains(&PlayLocal { volume: 70 }), "{out:?}");
    assert_eq!(s.answered(Answer::Stopped, due()), None);
    s.on_input(Synced(vec![]), due() + SEC);
    assert!(s.is_ringing());
}

#[test]
fn an_alarm_of_the_new_server_rings_as_usual() {
    let given: [AlarmInput; 2] = [
        Synced(vec![alarm("b", 7 * 3600, Some(30))]),
        AlarmInput::Accepted(Accepted {
            alarm: alarm("b", 7 * 3600, Some(30)),
            replaces: vec!["a".into()],
            turned_on: true,
        }),
    ];
    for given in given {
        let mut s = before();
        change(&mut s, due() - 5 * SEC);
        s.on_input(given, due() - 4 * SEC);
        s.on_input(Tick, due());
        s.on_input(Player { playing: true }, due() + SEC);
        assert_eq!(sound(&s), Some(RingSound::Server));
        let expected = Untold {
            answer: Answer::Stopped,
            due: due(),
            at: due() + SEC,
            built_in: false,
            tries: 0,
        };
        assert_eq!(s.answered(Answer::Stopped, due() + SEC), Some(expected));
        s.on_input(Synced(vec![]), due() + 2 * SEC);
        assert!(!s.is_ringing());
    }
}

#[test]
fn an_alarm_of_the_new_server_takes_the_place_of_the_ring_and_the_snooze() {
    for mut s in [ringing(), snoozed()] {
        change(&mut s, due() + 20 * SEC);
        let mut b = alarm("b", 7 * 3600 + 60, Some(30));
        b.url = Some(BUILT_IN_SOUND.into());
        s.on_input(Synced(vec![b]), due() + 30 * SEC);
        assert_eq!(s.kept_ids(due() + 40 * SEC), ["b"]);
        let out = s.on_input(Tick, due() + MIN);
        assert!(out.contains(&PauseStream));
        assert!(out.contains(&PlayLocal { volume: 30 }));
        assert_eq!(s.current_id(), Some("b"));
        s.on_input(Synced(vec![]), due() + 2 * MIN);
        assert_eq!(s.current_id(), None);
    }
}

#[test]
fn an_alarm_like_the_one_ringing_is_not_its_successor_on_another_server() {
    for (other, expected) in [(false, Some("copy")), (true, Some("a"))] {
        let mut s = ringing();
        if other {
            change(&mut s, due() + 20 * SEC);
        }
        let copy = vec![alarm("copy", 7 * 3600, None)];
        assert_eq!(s.successor(&copy).is_some(), !other);
        s.on_input(Synced(copy), due() + 21 * SEC);
        assert_eq!(s.current_id(), expected);
    }
}

#[test]
fn a_ring_waiting_for_the_clock_outlives_the_alarms_of_another_server() {
    let mut s = ringing();
    s.on_input(Tick, due() + 2 * SEC);
    let mut s = Scheduler::new(s.saved(), cfg(), TimeZone::UTC);
    let lost = SystemTime::UNIX_EPOCH + MIN;
    s.on_input(Boot, lost);
    s.on_input(Server { connected: true }, lost);
    change(&mut s, lost + SEC);
    s.on_input(AlarmsOn(false), lost + 2 * SEC);
    s.on_input(Synced(vec![]), lost + 2 * SEC);
    let out = s.on_input(Tick, due() + 30 * SEC);
    assert!(out.contains(&PlayLocal { volume: 70 }), "{out:?}");
}

#[test]
fn an_id_deleted_on_the_server_left_does_not_hide_an_alarm_of_the_new_one() {
    let mut s = before();
    s.on_input(Deleted("a".into()), due() - 30 * SEC);
    change(&mut s, due() - 20 * SEC);
    s.on_input(Synced(vec![alarm("a", 7 * 3600, None)]), due() - 10 * SEC);
    assert_eq!(s.alarms().len(), 1);
}
