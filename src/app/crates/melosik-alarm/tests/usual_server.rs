//! The copy stays the usual server's while the player is with one the search found.

use std::net::Ipv4Addr;
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    Accepted, AlarmAction, AlarmConfig, AlarmInput, Answer, KnownServer, LocalAlarm, Saved,
    SavedRing, Scheduler as Device, Standing,
};
use melosik_core::{BUILT_IN_SOUND, RingSound, ServerAlarm, ServerAlarmState};

use AlarmAction::{DropStream, PauseStream, PlayLocal, StopLocal};
use AlarmInput::{
    AlarmsOn, Boot, DefaultVolume, Deleted, Identified, Joined, Named, Player, Server, ServerStop,
    Snooze, Stop, Synced, Tick,
};
use ServerAlarmState::{Idle, Ringing, Snoozed};

mod bench;
use bench::Scheduler;

const SEC: Duration = Duration::from_secs(1);
const MIN: Duration = Duration::from_secs(60);
const SNOOZE: Duration = Duration::from_secs(9 * 60);
/// Wednesday 2026-12-16 07:00 UTC.
const DUE: u64 = 1_797_379_200 + 7 * 3600;
const HOME: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);
const ELSEWHERE: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 2);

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

fn found(uuid: Option<&str>, address: Ipv4Addr) -> KnownServer {
    KnownServer {
        uuid: uuid.map(Into::into),
        address,
        name: None,
        chosen: None,
    }
}

fn chosen(uuid: &str, address: Ipv4Addr) -> KnownServer {
    KnownServer {
        chosen: Some(format!("{address}:9000")),
        ..found(Some(uuid), address)
    }
}

fn home() -> KnownServer {
    KnownServer {
        name: Some("Salon".into()),
        ..found(Some("one"), HOME)
    }
}

fn started(saved: Saved, now: SystemTime) -> Scheduler {
    let cfg = AlarmConfig {
        fallback_delay: 30 * SEC,
        catch_up_max: 10 * MIN,
        snooze: SNOOZE,
        ring_max: Duration::from_secs(3600),
        volume: 50,
    };
    let mut s = Scheduler::new(saved, cfg, TimeZone::UTC);
    s.on_input(Boot, now);
    s
}

fn copy() -> Saved {
    Saved {
        alarms: vec![alarm("a", 7 * 3600, Some(70))],
        usual: Some(home()),
        ..Saved::default()
    }
}

fn join(s: &mut Scheduler, server: KnownServer, now: SystemTime) -> Vec<AlarmAction> {
    let mut out = s.on_input(Joined(server.address), now);
    out.extend(s.on_input(Server { connected: true }, now));
    out.extend(identify(s, server, 0, now));
    out
}

/// `choice`: the number of the choice by hand the server is joined for, 0 for none.
fn identify(
    s: &mut Scheduler,
    server: KnownServer,
    choice: u32,
    now: SystemTime,
) -> Vec<AlarmAction> {
    s.on_input(Identified { server, choice }, now)
}

fn lose(s: &mut Scheduler, now: SystemTime) {
    s.on_input(Player { playing: false }, now);
    s.on_input(Server { connected: false }, now);
    s.on_input(AlarmInput::ServerAlarm(None), now);
}

/// Five minutes before the alarm of 7:00, with the usual server.
fn at_home() -> Scheduler {
    let mut s = started(copy(), due() - 5 * MIN);
    join(&mut s, home(), due() - 5 * MIN);
    s
}

/// The usual server went away and the search found another one.
fn away() -> Scheduler {
    let mut s = at_home();
    leave(&mut s, due() - 4 * MIN);
    s
}

fn leave(s: &mut Scheduler, now: SystemTime) -> Vec<AlarmAction> {
    lose(s, now);
    join(s, found(Some("two"), ELSEWHERE), now)
}

fn says(state: ServerAlarmState, playing: bool) -> AlarmInput {
    AlarmInput::ServerAlarm(Some(ServerAlarm {
        state: Some(state),
        next: Some(DUE + 86_400),
        snooze: None,
        playing,
        volume: None,
    }))
}

fn sound(s: &Scheduler) -> Option<RingSound> {
    s.ringing().map(|r| r.sound)
}

fn tells(actions: &[AlarmAction]) -> usize {
    let tells = actions.iter().filter(|a| matches!(a, AlarmAction::Tell(_)));
    tells.count()
}

#[test]
fn nothing_a_server_found_by_the_search_says_changes_the_copy() {
    let lists = [
        vec![],
        vec![alarm("a", 3600, Some(5))],
        vec![alarm("b", 3600, None)],
    ];
    for list in lists {
        let mut s = at_home();
        s.on_input(DefaultVolume(60), due() - 5 * MIN);
        let before = s.saved();
        leave(&mut s, due() - 4 * MIN);
        for input in [
            AlarmsOn(false),
            DefaultVolume(5),
            Synced(list),
            AlarmInput::Accepted(Accepted {
                alarm: alarm("c", 3600, None),
                replaces: vec!["a".into()],
                turned_on: true,
            }),
            Deleted("a".into()),
            Named(vec![("http://radio.example/a".into(), "Other".into())]),
        ] {
            s.on_input(input, due() - 3 * MIN);
        }
        assert_eq!(s.saved(), before);
        assert_eq!(s.standing(), Standing::Other);
        assert_eq!(s.absent(), Some(&home()));
    }
}

#[test]
fn an_alarm_of_the_copy_rings_at_once_on_the_built_in_sound_of_another_server() {
    let mut s = away();
    s.on_input(Player { playing: true }, due() - MIN);
    assert!(!s.on_input(Tick, due() - SEC).contains(&PauseStream));
    let mut out = s.on_input(Tick, due());
    assert!(out.contains(&PauseStream), "{out:?}");
    assert!(out.contains(&PlayLocal { volume: 70 }), "{out:?}");
    for input in [
        ServerStop,
        says(Ringing, true),
        says(Idle, true),
        says(Snoozed, false),
        Player { playing: true },
        says(Idle, false),
        Tick,
    ] {
        out.extend(s.on_input(input, due() + 5 * SEC));
    }
    assert_eq!(sound(&s), Some(RingSound::Unreachable));
    assert!(!out.contains(&StopLocal));
    assert_eq!(tells(&out), 0);

    let snoozed = s.on_input(Snooze, due() + MIN);
    assert_eq!(tells(&snoozed), 0);
    let again = s.on_input(Tick, due() + MIN + SNOOZE);
    assert!(again.contains(&PlayLocal { volume: 70 }), "{again:?}");
    let stopped = s.on_input(Stop, due() + MIN + SNOOZE + SEC);
    assert!(stopped.contains(&StopLocal) && tells(&stopped) == 0);
}

#[test]
fn a_server_that_did_not_say_who_it_is_changes_nothing_and_gets_nothing() {
    let mut s = at_home();
    let before = s.saved();
    lose(&mut s, due() - MIN);
    s.on_input(Joined(ELSEWHERE), due() - MIN);
    s.on_input(Server { connected: true }, due() - MIN);
    s.on_input(Synced(vec![]), due() - MIN);
    s.on_input(AlarmsOn(false), due() - MIN);
    assert_eq!(s.saved(), before);
    assert_eq!((s.standing(), s.absent()), (Standing::Unknown, None));
    let out = s.on_input(Tick, due());
    assert!(out.contains(&PlayLocal { volume: 70 }), "{out:?}");
}

#[test]
fn a_ring_and_a_snooze_go_on_with_another_server() {
    for snoozed in [false, true] {
        let mut s = at_home();
        s.on_input(Tick, due());
        s.on_input(Player { playing: true }, due() + SEC);
        s.on_input(says(Ringing, true), due() + SEC);
        assert_eq!(sound(&s), Some(RingSound::Server));
        if snoozed {
            s.on_input(Snooze, due() + 2 * SEC);
        }
        let mut out = leave(&mut s, due() + 10 * SEC);
        out.extend(s.on_input(Player { playing: true }, due() + 11 * SEC));
        out.extend(s.on_input(says(Idle, true), due() + 11 * SEC));
        out.extend(s.on_input(Synced(vec![]), due() + 12 * SEC));
        out.extend(s.on_input(Tick, due() + 12 * SEC));
        assert_eq!(tells(&out), 0);
        assert_eq!((s.is_ringing(), s.is_snoozed()), (!snoozed, snoozed));
        let end = s.on_input(Tick, due() + 2 * SEC + SNOOZE);
        assert_eq!(end.contains(&PlayLocal { volume: 70 }), snoozed, "{end:?}");
        assert!(s.is_ringing());
    }
}

#[test]
fn music_of_another_server_is_paused_when_it_says_who_it_is_during_a_ring() {
    let mut s = at_home();
    lose(&mut s, due() - SEC);
    s.on_input(Tick, due());
    s.on_input(Joined(ELSEWHERE), due() + SEC);
    s.on_input(Server { connected: true }, due() + SEC);
    s.on_input(Player { playing: true }, due() + 2 * SEC);
    let server = found(Some("two"), ELSEWHERE);
    let out = identify(&mut s, server.clone(), 0, due() + 3 * SEC);
    assert_eq!(out, [PauseStream]);
    assert_eq!(identify(&mut s, server, 0, due() + 4 * SEC), []);
}

/// Still buffered when the usual server is back, it is not the alarm of that server.
#[test]
fn music_of_another_server_is_not_taken_for_the_alarm_of_the_usual_one() {
    let mut s = away();
    s.on_input(Tick, due());
    assert_eq!(sound(&s), Some(RingSound::Unreachable));
    s.on_input(Player { playing: true }, due() + SEC);

    let mut out = join(&mut s, home(), due() + 10 * SEC);
    assert_eq!(s.standing(), Standing::Usual);
    assert_eq!(out.iter().filter(|a| **a == DropStream).count(), 1);
    out.extend(s.on_input(Tick, due() + MIN));
    assert!(!out.contains(&StopLocal), "{out:?}");
    assert_eq!(sound(&s), Some(RingSound::BuiltIn));

    let out = s.on_input(Player { playing: true }, due() + 61 * SEC);
    assert_eq!(out, [StopLocal]);
    assert_eq!(sound(&s), Some(RingSound::Server));
}

#[test]
fn music_left_before_the_alarm_does_not_count_as_heard_from_the_usual_server() {
    let mut s = away();
    s.on_input(Player { playing: true }, due() - MIN);
    let out = join(&mut s, home(), due() - 10 * SEC);
    assert!(!out.contains(&DropStream), "{out:?}");
    s.on_input(Tick, due());
    let out = s.on_input(Tick, due() + 30 * SEC);
    assert_eq!(out, [PlayLocal { volume: 70 }]);
}

#[test]
fn a_server_joined_again_at_its_address_keeps_its_stream() {
    let mut s = at_home();
    s.on_input(Tick, due());
    s.on_input(Player { playing: true }, due() + SEC);
    let mut out = join(&mut s, home(), due() + 10 * SEC);
    out.extend(s.on_input(Tick, due() + 11 * SEC));
    assert!(
        !out.iter()
            .any(|a| matches!(a, DropStream | StopLocal | PlayLocal { .. })),
        "{out:?}"
    );
    assert_eq!(sound(&s), Some(RingSound::Server));
}

#[test]
fn back_on_the_usual_server_the_copy_follows_it_again() {
    let mut s = away();
    lose(&mut s, due() - 3 * MIN);
    join(&mut s, home(), due() - 3 * MIN);
    assert_eq!((s.standing(), s.absent()), (Standing::Usual, None));
    let list = vec![alarm("b", 7 * 3600, Some(30))];
    s.on_input(Synced(list.clone()), due() - 2 * MIN);
    assert_eq!(s.alarms(), list);
    s.on_input(Tick, due());
    s.on_input(Player { playing: true }, due() + SEC);
    assert_eq!(sound(&s), Some(RingSound::Server));
}

#[test]
fn an_answer_owed_to_the_usual_server_is_told_once_to_it_and_to_no_other() {
    for (input, answer) in [(Stop, Answer::Stopped), (Snooze, Answer::Snoozed)] {
        let mut s = at_home();
        s.on_input(says(Idle, false), due() - MIN);
        s.on_input(Tick, due());
        s.on_input(Player { playing: true }, due() + SEC);
        s.on_input(says(Ringing, true), due() + SEC);
        lose(&mut s, due() + 5 * SEC);
        let untold = s.answered(answer, due() + 10 * SEC).expect("an answer");
        s.on_input(input, due() + 10 * SEC);
        s.owe(untold);

        let mut out = join(&mut s, found(Some("two"), ELSEWHERE), due() + 20 * SEC);
        for state in [Ringing, Idle, Ringing] {
            out.extend(s.on_input(says(state, true), due() + 21 * SEC));
        }
        assert_eq!(tells(&out), 0, "{answer:?}");

        lose(&mut s, due() + 30 * SEC);
        s.on_input(Joined(HOME), due() + 40 * SEC);
        s.on_input(Server { connected: true }, due() + 40 * SEC);
        let mut out = identify(&mut s, home(), 0, due() + 41 * SEC);
        out.extend(s.on_input(says(Ringing, true), due() + 42 * SEC));
        assert_eq!(tells(&out), 1, "{answer:?}");
    }
}

#[test]
fn the_usual_server_is_known_again_at_a_new_address() {
    let mut s = at_home();
    lose(&mut s, due() - MIN);
    s.on_input(Joined(ELSEWHERE), due() - MIN);
    s.on_input(Server { connected: true }, due() - MIN);
    s.on_input(Tick, due());
    s.on_input(says(Ringing, true), due() + SEC);
    let moved = found(Some("one"), ELSEWHERE);
    identify(&mut s, moved, 0, due() + 2 * SEC);
    assert_eq!(s.standing(), Standing::Usual);
    assert!(s.answered(Answer::Stopped, due() + 3 * SEC).is_some());
    let usual = s.saved().usual.expect("a usual server");
    assert_eq!(
        (usual.address, usual.name.as_deref()),
        (ELSEWHERE, Some("Salon"))
    );
    s.on_input(Synced(vec![]), due() + 4 * SEC);
    assert!(s.alarms().is_empty());
}

#[test]
fn a_server_without_a_uuid_is_known_by_its_address() {
    for (usual, joined, standing) in [
        (Some("one"), found(None, HOME), Standing::Usual),
        (Some("one"), found(None, ELSEWHERE), Standing::Other),
        (None, found(None, HOME), Standing::Usual),
        (None, found(Some("two"), HOME), Standing::Usual),
        (None, found(Some("two"), ELSEWHERE), Standing::Other),
        (Some("one"), found(Some("two"), HOME), Standing::Other),
    ] {
        let saved = Saved {
            usual: Some(found(usual, HOME)),
            ..copy()
        };
        let mut s = started(saved, due() - MIN);
        join(&mut s, joined.clone(), due() - MIN);
        assert_eq!(s.standing(), standing, "{usual:?} {joined:?}");
        let uuid = s.saved().usual.and_then(|u| u.uuid);
        let learnt = usual.map(String::from).or(joined.uuid);
        let expected = if standing == Standing::Usual {
            learnt
        } else {
            usual.map(String::from)
        };
        assert_eq!(uuid, expected);
    }
}

#[test]
fn only_a_server_chosen_by_hand_becomes_the_usual_one() {
    let mut s = at_home();
    lose(&mut s, due() - 4 * MIN);
    join(&mut s, chosen("two", ELSEWHERE), due() - 4 * MIN);
    s.on_input(Synced(vec![alarm("b", 3600, None)]), due() - 4 * MIN);
    assert_eq!(s.alarms()[0].id, "b");

    // Back to the search: the server chosen stays the usual one, whatever is found.
    lose(&mut s, due() - 3 * MIN);
    join(&mut s, home(), due() - 3 * MIN);
    s.on_input(Synced(vec![]), due() - 3 * MIN);
    assert_eq!(s.absent().map(|u| u.address), Some(ELSEWHERE));
    assert_eq!(s.alarms()[0].id, "b");
}

/// Joined again at the address chosen, for the choice given.
fn join_again(s: &mut Scheduler, uuid: &str, choice: u32, now: SystemTime) -> Standing {
    lose(s, now);
    s.on_input(Joined(HOME), now);
    s.on_input(Server { connected: true }, now);
    identify(s, chosen(uuid, HOME), choice, now);
    s.standing()
}

#[test]
fn a_new_server_at_the_address_chosen_is_the_usual_one_only_when_chosen_again() {
    let mut s = started(copy(), due() - 5 * MIN);
    // By the config, then by the first choice since the start.
    assert_eq!(
        join_again(&mut s, "one", 0, due() - 5 * MIN),
        Standing::Usual
    );
    assert_eq!(
        join_again(&mut s, "two", 0, due() - 5 * MIN),
        Standing::Other
    );
    s.on_input(Synced(vec![]), due() - 5 * MIN);
    assert_eq!(s.alarms().len(), 1);
    assert_eq!(
        join_again(&mut s, "two", 1, due() - 4 * MIN),
        Standing::Usual
    );
    s.on_input(Synced(vec![alarm("b", 3600, None)]), due() - 4 * MIN);
    assert_eq!(s.alarms()[0].id, "b");

    // A choice is for one server, whether it was new or known already.
    for (known, new, choice) in [("two", "three", 1), ("three", "four", 2)] {
        assert_eq!(
            join_again(&mut s, known, choice, due() - 3 * MIN),
            Standing::Usual
        );
        assert_eq!(
            join_again(&mut s, new, choice, due() - 3 * MIN),
            Standing::Other,
            "{new}"
        );
        assert_eq!(
            join_again(&mut s, new, choice + 1, due() - 3 * MIN),
            Standing::Usual,
            "{new}"
        );
    }
}

#[test]
fn after_a_restart_the_copy_still_knows_its_server() {
    // With another server, with none, and with the usual one.
    for joined in [Some(found(Some("two"), ELSEWHERE)), None, Some(home())] {
        let mut s = away();
        s.on_input(Tick, due() - 2 * MIN);
        let mut s = started(s.saved(), due() - MIN);
        assert_eq!(s.absent(), None);
        if let Some(server) = joined.clone() {
            join(&mut s, server, due() - MIN);
            s.on_input(Synced(vec![alarm("b", 7 * 3600, None)]), due() - MIN);
        }
        let ids: Vec<_> = s.alarms().iter().map(|a| a.id.as_str()).collect();
        let is_home = joined == Some(home());
        assert_eq!(ids, [if is_home { "b" } else { "a" }]);
        let out = s.on_input(Tick, due());
        assert_eq!(out.contains(&PlayLocal { volume: 70 }), !is_home);
    }
}

#[test]
fn the_first_server_joined_is_the_usual_one_of_a_file_without_any() {
    let saved = Saved {
        usual: None,
        ..copy()
    };
    let mut s = started(saved, due() - MIN);
    assert_eq!(s.standing(), Standing::Usual);
    join(&mut s, found(Some("two"), ELSEWHERE), due() - MIN);
    assert_eq!(s.saved().usual, Some(found(Some("two"), ELSEWHERE)));
    s.on_input(Synced(vec![]), due() - MIN);
    assert!(s.alarms().is_empty());
}

#[test]
fn a_ring_left_by_a_change_of_usual_server_goes_on_after_a_power_cut() {
    for snooze in [false, true] {
        let mut s = at_home();
        s.on_input(Tick, due());
        if snooze {
            s.on_input(Snooze, due() + SEC);
        }
        lose(&mut s, due() + 10 * SEC);
        join(&mut s, chosen("two", ELSEWHERE), due() + 10 * SEC);
        let saved = s.saved();
        assert_eq!(saved.ring.as_ref().and_then(|r| r.foreign), Some(70));

        // The power is cut before the new server gave its list.
        let mut s = started(saved, due() + MIN);
        join(&mut s, chosen("two", ELSEWHERE), due() + MIN);
        s.on_input(Synced(vec![]), due() + 2 * MIN);
        assert!(s.current_id().is_some(), "snooze {snooze}");
        let out = s.on_input(Tick, due() + SEC + SNOOZE);
        assert_eq!(out.contains(&PlayLocal { volume: 70 }), snooze, "{out:?}");
        assert!(s.is_ringing());
    }
}

#[test]
fn the_volume_of_a_ring_read_from_the_file_is_bounded() {
    let saved = Saved {
        alarms: vec![],
        ring: Some(SavedRing {
            id: "a".into(),
            due: DUE,
            from: DUE + 60,
            foreign: Some(255),
            turned: None,
        }),
        ..copy()
    };
    let mut s = started(saved, due() + 30 * SEC);
    let out = s.on_input(Tick, due() + MIN);
    assert!(out.contains(&PlayLocal { volume: 100 }), "{out:?}");
}

#[test]
fn the_next_alarm_announces_the_built_in_sound_with_another_server_only() {
    let next = |s: &Scheduler| {
        let u = s.upcoming(due() - MIN).expect("the alarm of 7:00");
        (u.station, u.built_in)
    };
    let radio = (Some("Radio A".to_string()), false);
    let mut s = at_home();
    assert_eq!(next(&s), radio);
    lose(&mut s, due() - 4 * MIN);
    assert_eq!(next(&s), radio);
    join(&mut s, found(Some("two"), ELSEWHERE), due() - 4 * MIN);
    assert_eq!(next(&s), (None, true));
    lose(&mut s, due() - 3 * MIN);
    assert_eq!((next(&s), s.absent()), (radio, None));
}

/// The stream goes on under the local sound, whose end would uncover it.
#[test]
fn the_stream_of_another_server_is_dropped_before_the_ring_ends() {
    for (standing, linked, dropped) in [
        (Standing::Usual, true, false),
        (Standing::Usual, false, false),
        (Standing::Other, true, true),
        (Standing::Other, false, true),
        (Standing::Unknown, true, true),
        (Standing::Unknown, false, true),
    ] {
        for end in [Stop, Snooze, Tick] {
            let case = format!("{standing:?}, linked: {linked}, {end:?}");
            let mut s = started(copy(), due() - 5 * MIN);
            let address = if standing == Standing::Usual {
                HOME
            } else {
                ELSEWHERE
            };
            s.on_input(Joined(address), due() - 5 * MIN);
            s.on_input(Server { connected: true }, due() - 5 * MIN);
            if standing == Standing::Other {
                identify(&mut s, found(Some("two"), ELSEWHERE), 0, due() - 5 * MIN);
            }
            assert_eq!(s.standing(), standing);
            if !linked {
                lose(&mut s, due() - MIN);
            }
            s.on_input(Tick, due());
            s.on_input(Tick, due() + 40 * SEC);
            assert!(s.is_ringing(), "{case}");
            let out = s.on_input(end, due() + 61 * MIN);
            assert!(!s.is_ringing(), "{case}");
            let drop = out.iter().position(|a| *a == DropStream);
            let stop = out.iter().position(|a| *a == StopLocal);
            assert_eq!(drop.is_some(), dropped, "{case}: {out:?}");
            assert!(stop.is_some() && drop < stop, "{case}: {out:?}");
        }
    }
}

/// Nothing could be asked of it before: it may have been the usual one.
#[test]
fn another_server_is_paused_once_known_in_a_ring_on_the_built_in_sound() {
    for (sound, paused) in [(Some(BUILT_IN_SOUND), true), (None, false)] {
        let mut a = alarm("a", 7 * 3600, Some(70));
        a.url = sound.map_or(a.url, |url| Some(url.into()));
        let saved = Saved {
            alarms: vec![a],
            ..copy()
        };
        let mut s = started(saved, due() - 5 * MIN);
        s.on_input(Joined(ELSEWHERE), due() - 5 * MIN);
        s.on_input(Server { connected: true }, due() - 5 * MIN);
        s.on_input(Tick, due());
        assert!(s.is_ringing());
        assert_eq!(s.standing(), Standing::Unknown);
        let out = identify(&mut s, found(Some("two"), ELSEWHERE), 0, due() + SEC);
        assert_eq!(out.contains(&PauseStream), paused, "{sound:?}: {out:?}");
        assert!(s.is_ringing());
    }
}

fn turned_off(actions: &[AlarmAction]) -> usize {
    let order = AlarmAction::TurnOff("a".into());
    actions.iter().filter(|a| **a == order).count()
}

/// The one-shot alarm of the usual server rang at 7:00 while the player was with another one.
fn rung_away() -> (Scheduler, LocalAlarm) {
    let once = LocalAlarm {
        repeat: false,
        ..alarm("a", 7 * 3600, Some(70))
    };
    let saved = Saved {
        alarms: vec![once.clone()],
        ..copy()
    };
    let mut s = started(saved, due() - 5 * MIN);
    leave(&mut s, due() - 4 * MIN);
    s.on_input(Tick, due());
    assert!(s.is_ringing());
    s.on_input(Stop, due() + MIN);
    (s, once)
}

#[test]
fn a_one_shot_rung_away_from_the_usual_server_is_turned_off_on_it_and_on_no_other() {
    let (mut s, once) = rung_away();
    s.on_input(says(Idle, false), due() + 2 * MIN);
    // Its alarm of the same id is another one.
    let out = s.on_input(Synced(vec![once.clone()]), due() + 2 * MIN);
    assert_eq!(turned_off(&out), 0);
    assert!(!s.alarms()[0].enabled);

    lose(&mut s, due() + 3 * MIN);
    let mut out = join(&mut s, home(), due() + 4 * MIN);
    out.extend(s.on_input(says(Idle, false), due() + 4 * MIN));
    assert_eq!(turned_off(&out), 0);
    out.extend(s.on_input(Synced(vec![once]), due() + 5 * MIN));
    assert_eq!(turned_off(&out), 1);
    assert!(!s.alarms()[0].enabled);
}

#[test]
fn a_one_shot_rung_for_a_server_left_for_another_is_told_to_nobody() {
    let (mut s, once) = rung_away();
    lose(&mut s, due() + 3 * MIN);
    s.on_input(Joined(ELSEWHERE), due() + 4 * MIN);
    s.on_input(Server { connected: true }, due() + 4 * MIN);
    identify(&mut s, chosen("two", ELSEWHERE), 1, due() + 4 * MIN);
    assert_eq!(s.saved().rung, []);
    s.on_input(says(Idle, false), due() + 4 * MIN);
    let out = s.on_input(Synced(vec![once.clone()]), due() + 5 * MIN);
    assert_eq!(turned_off(&out), 0);
    assert_eq!(s.alarms(), [once]);
}
