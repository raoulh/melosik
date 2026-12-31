//! A one-shot alarm that rang here without the server is turned off on it at its return.

use std::sync::atomic::AtomicBool;

use melosik_alarm::{MAX_TRIES, SavedRung};

use super::*;

const SERVER: Ipv4Addr = Ipv4Addr::LOCALHOST;

fn once() -> LocalAlarm {
    LocalAlarm {
        repeat: false,
        time_s: 6 * 3600,
        ..seven(None)
    }
}

/// How the server takes the order.
#[derive(Clone, Copy, Debug)]
enum Takes {
    Yes,
    Slowly,
    Refuses,
    Never,
}

/// The alarm rang an hour ago, before a restart.
async fn rig_rung(takes: Takes) -> Rig {
    let file = Saved {
        rung: vec![SavedRung {
            id: "a".into(),
            due: 1_797_400_800,
            tries: 0,
        }],
        ..saved(vec![LocalAlarm {
            enabled: false,
            ..once()
        }])
    };
    let tell: Teller = Arc::new(move |_, _| {
        Box::pin(async move {
            match takes {
                Takes::Yes => Ok(()),
                Takes::Slowly => {
                    tokio::time::sleep(TELL_TIMEOUT / 2).await;
                    Ok(())
                }
                Takes::Refuses => Err("refused".into()),
                Takes::Never => std::future::pending().await,
            }
        })
    });
    rig_full(
        Some(&toml_of(&file)),
        None,
        8,
        Arc::new(|path, saved| Box::pin(save_file(path, saved))),
        tell,
        |_| {},
    )
    .await
}

fn owed(r: &Rig) -> usize {
    let file = std::fs::read_to_string(r.path()).unwrap();
    toml::from_str::<Saved>(&file).unwrap().rung.len()
}

fn is_on(r: &Rig) -> bool {
    r.alarms.borrow().first().is_some_and(|a| a.enabled)
}

fn come_back(r: &Rig) {
    r.server.send_replace(Some(SERVER));
    say_idle(r);
}

fn say_idle(r: &Rig) {
    r.tell.server_alarm(Some(ServerAlarm {
        state: Some(ServerAlarmState::Idle),
        ..ServerAlarm::default()
    }));
}

/// The server as the app reads it: the alarm stays on there for as long as `on` says so.
fn read_server(r: &Rig, on: Arc<AtomicBool>) -> JoinHandle<()> {
    tokio::spawn(sync(
        r.server.subscribe(),
        move |_| {
            let on = on.load(Relaxed);
            async move {
                let mut alarm = lms("a");
                alarm.spec = LmsAlarm::from(&once()).spec;
                alarm.spec.enabled = on;
                Ok(all(vec![alarm]))
            }
        },
        no_names,
        r.alarms.clone(),
        r.tell.clone(),
    ))
}

#[tokio::test(start_paused = true)]
async fn a_one_shot_rung_without_the_server_is_turned_off_there_once() {
    let on = Arc::new(AtomicBool::new(true));
    let r = rig_rung(Takes::Yes).await;
    let lists = read_server(&r, on.clone());
    come_back(&r);
    r.until("told", |r| !r.tells().is_empty()).await;
    assert!(!is_on(&r));
    on.store(false, Relaxed);
    tokio::time::sleep(SYNC_PERIOD * 3).await;
    assert_eq!(whats(&r), [Told::TurnedOff("a".into())]);
    assert!(!is_on(&r));
    assert_eq!(owed(&r), 0);
    lists.abort();
    r.task.abort();
}

/// The list and the state come over two connections, in either order.
#[tokio::test(start_paused = true)]
async fn a_list_before_the_first_state_is_read_again_at_that_state() {
    let r = rig_rung(Takes::Yes).await;
    let lists = read_server(&r, Arc::new(AtomicBool::new(true)));
    r.server.send_replace(Some(SERVER));
    r.until("list", is_on).await;
    tokio::time::sleep(SYNC_GAP * 2).await;
    assert_eq!(whats(&r), []);
    assert_eq!(owed(&r), 1);
    let begun = tokio::time::Instant::now();
    say_idle(&r);
    r.until("told", |r| !r.tells().is_empty()).await;
    assert!(begun.elapsed() <= SYNC_GAP, "{:?}", begun.elapsed());
    assert!(!is_on(&r));
    lists.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_server_that_does_not_take_it_is_told_a_few_times_then_followed() {
    for takes in [Takes::Refuses, Takes::Never] {
        let r = rig_rung(takes).await;
        let lists = read_server(&r, Arc::new(AtomicBool::new(true)));
        come_back(&r);
        r.until("told", |r| !r.tells().is_empty()).await;
        assert!(!is_on(&r), "{takes:?}");
        let begun = tokio::time::Instant::now();
        r.until("followed", is_on).await;
        // One a minute: a server that just started may take a while to accept it.
        let waited = begun.elapsed();
        let spread = SYNC_PERIOD * u32::from(MAX_TRIES - 1);
        assert!(waited >= spread, "{takes:?}: {waited:?}");
        tokio::time::sleep(SYNC_PERIOD * 3).await;
        let tries = usize::from(MAX_TRIES);
        assert_eq!(whats(&r), vec![Told::TurnedOff("a".into()); tries]);
        assert_eq!(owed(&r), 0, "{takes:?}");
        lists.abort();
        r.task.abort();
    }
}

/// Each state of the player has the list read again: the volume turned, a title of a radio.
#[tokio::test(start_paused = true)]
async fn a_busy_player_does_not_use_up_the_tries() {
    let r = rig_rung(Takes::Refuses).await;
    let lists = read_server(&r, Arc::new(AtomicBool::new(true)));
    come_back(&r);
    r.until("told", |r| !r.tells().is_empty()).await;
    let begun = tokio::time::Instant::now();
    while begun.elapsed() < SYNC_PERIOD - SYNC_GAP * 2 {
        say_idle(&r);
        tokio::time::sleep(SYNC_GAP).await;
        assert_eq!(r.tells().len(), 1, "{:?}", begun.elapsed());
        assert!(!is_on(&r));
    }
    r.until("told again", |r| r.tells().len() == 2).await;
    lists.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn without_a_server_to_tell_the_end_of_the_one_shot_stays_owed() {
    let r = rig_rung(Takes::Yes).await;
    // A list given just before the server was lost.
    say_idle(&r);
    r.news.send(AlarmInput::Synced(vec![once()])).unwrap();
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(whats(&r), []);
    assert_eq!(owed(&r), 1);
    come_back(&r);
    r.news.send(AlarmInput::Synced(vec![once()])).unwrap();
    r.until("told", |r| !r.tells().is_empty()).await;
    r.task.abort();
}

/// The change goes over another connection: an order leaving during it could reach the server
/// after it, and turn off what was just turned on.
#[tokio::test(start_paused = true)]
async fn an_alarm_being_changed_on_the_screen_is_not_turned_off() {
    let r = rig_rung(Takes::Yes).await;
    come_back(&r);
    tokio::time::sleep(TICK).await;
    let turn = r.tell.edits.turn().await;
    r.news.send(AlarmInput::Synced(vec![once()])).unwrap();
    tokio::time::sleep(TICK).await;
    assert_eq!(whats(&r), []);
    drop(turn);
    let turn = r.tell.changing(vec!["a".into()]).await;
    tokio::time::sleep(TICK).await;
    drop(turn);
    r.news.send(AlarmInput::Synced(vec![once()])).unwrap();
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(whats(&r), []);
    assert!(is_on(&r));
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_change_on_the_screen_waits_for_the_order_on_its_way() {
    let r = rig_rung(Takes::Slowly).await;
    come_back(&r);
    r.news.send(AlarmInput::Synced(vec![once()])).unwrap();
    r.until("told", |r| !r.tells().is_empty()).await;
    let begun = tokio::time::Instant::now();
    let turn = r.tell.changing(vec!["b".into()]).await;
    let waited = begun.elapsed();
    assert!(waited > Duration::ZERO && waited <= TELL_TIMEOUT / 2);
    drop(turn);
    r.task.abort();
}

/// Two orders leave together: the end of the first one asks for a new list, that must not cost
/// the second.
#[tokio::test(start_paused = true)]
async fn the_server_is_told_of_every_one_shot_alarm_the_ring_covers() {
    let alarms: Vec<LocalAlarm> = [("a", false), ("b", false), ("c", true)]
        .map(|(id, repeat)| LocalAlarm {
            id: id.into(),
            repeat,
            ..seven(None)
        })
        .into();
    let r = rig_full(
        Some(&toml_of(&saved(alarms.clone()))),
        None,
        8,
        Arc::new(|path, saved| Box::pin(save_file(path, saved))),
        Arc::new(|_, _| Box::pin(async { Ok(()) })),
        |_| {},
    )
    .await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    tokio::time::sleep(TICK * 60).await;
    come_back(&r);
    for _ in 0..5 {
        r.news.send(AlarmInput::Synced(alarms.clone())).unwrap();
        tokio::time::sleep(TICK).await;
    }
    let mut told = whats(&r);
    told.sort_by_key(|t| format!("{t:?}"));
    assert_eq!(told, ["a", "b"].map(|id| Told::TurnedOff(id.into())));
    assert_eq!(owed(&r), 0);
    r.task.abort();
}
