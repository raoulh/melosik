//! The alarms of the usual server while the automatic search found another one.

use super::*;

use melosik_core::ServerAddress;

const USUAL: Ipv4Addr = Ipv4Addr::LOCALHOST;

fn every_day(id: &str) -> LmsAlarm {
    let mut alarm = lms(id);
    alarm.spec.days = (0..7).collect();
    alarm
}

fn ids(r: &Rig) -> Vec<String> {
    r.alarms.borrow().iter().map(|a| a.id.clone()).collect()
}

fn server_at(address: Ipv4Addr) -> KnownServer {
    KnownServer {
        uuid: Some(if address == USUAL { "one" } else { "two" }.into()),
        address,
        name: (address == USUAL).then(|| "Salon".into()),
        chosen: None,
    }
}

fn listed(ip: Ipv4Addr, alarms: Vec<LmsAlarm>) -> ServerAlarms {
    ServerAlarms {
        server: server_at(ip),
        ..all(alarms)
    }
}

/// The real reading of the lists: the usual server has alarm "a", the other one `other`.
fn read_lists(r: &Rig, other: &'static [&'static str], by_hand: bool) -> JoinHandle<()> {
    tokio::spawn(sync(
        r.server.subscribe(),
        move |ip| async move {
            let theirs = if ip == USUAL { &["a"][..] } else { other };
            let mut read = listed(ip, theirs.iter().map(|id| every_day(id)).collect());
            read.picked = by_hand && ip == OTHER;
            read.server.chosen = read.picked.then(|| format!("{ip}:9000"));
            Ok(read)
        },
        no_names,
        r.alarms.clone(),
        r.tell.clone(),
    ))
}

async fn move_to(r: &Rig, server: Ipv4Addr) {
    r.server.send_replace(None);
    tokio::time::sleep(TICK).await;
    r.server.send_replace(Some(server));
    tokio::time::sleep(TICK * 4).await;
}

async fn moved(r: &Rig, other: &'static [&'static str], by_hand: bool) -> JoinHandle<()> {
    let lists = read_lists(r, other, by_hand);
    r.server.send_replace(Some(USUAL));
    r.until("listed", |r| ids(r) == ["a"]).await;
    move_to(r, OTHER).await;
    lists
}

/// The usual server is lost and the search finds another one, whose alarms are then read.
async fn found(r: &Rig, other: &'static [&'static str]) -> JoinHandle<()> {
    moved(r, other, false).await
}

async fn chosen_by_hand(r: &Rig, other: &'static [&'static str]) -> JoinHandle<()> {
    moved(r, other, true).await
}

fn owner(r: &Rig) -> AlarmsOwner {
    r.owner.borrow().clone()
}

fn salon_is_absent() -> AlarmsOwner {
    AlarmsOwner::Absent("Salon".into())
}

#[tokio::test(start_paused = true)]
async fn the_list_of_a_server_found_by_the_search_does_not_replace_the_copy() {
    for other in [&[][..], &["b"], &["a", "b"]] {
        let r = rig(None, None, 8).await;
        let lists = found(&r, other).await;
        assert_eq!(ids(&r), ["a"], "{other:?}");
        lists.abort();
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn an_answer_is_never_told_to_a_server_found_by_the_search() {
    for answer in [AlarmInput::Stop, AlarmInput::Snooze] {
        let r = rig(None, None, 8).await;
        let lists = found(&r, &["a"]).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.inputs.send(answer.clone()).await.unwrap();
        r.until("answered", |r| r.ringing.borrow().is_none()).await;
        tokio::time::sleep(TICK * 4).await;
        let told = r.tells();
        assert!(
            told.iter().all(|t| *t == (OTHER, Told::Pause)),
            "{answer:?}: {told:?}"
        );
        lists.abort();
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn the_answer_owed_is_told_to_the_usual_server_once_it_is_back() {
    for (answer, told_as) in [
        (AlarmInput::Stop, Told::Stopped),
        (AlarmInput::Snooze, Told::Snoozed),
    ] {
        let r = rig(None, None, 8).await;
        let lists = found(&r, &["a"]).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.inputs.send(answer.clone()).await.unwrap();
        r.until("answered", |r| r.ringing.borrow().is_none()).await;
        move_to(&r, USUAL).await;
        r.news
            .0
            .of(USUAL)
            .tell(told(ServerAlarmState::Ringing, Duration::from_secs(9 * 60)));
        r.until("told", |r| r.tells().contains(&(USUAL, told_as)))
            .await;
        assert!(
            r.tells().iter().all(|t| t.0 == USUAL || t.1 == Told::Pause),
            "{answer:?}: {:?}",
            r.tells()
        );
        lists.abort();
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn the_screen_and_the_controller_know_whose_the_alarms_are() {
    let r = rig(None, None, 8).await;
    assert_eq!(owner(&r), AlarmsOwner::Unread);
    assert!(r.tell.takes_alarms(), "the copy belongs to nobody yet");

    let lists = found(&r, &["b"]).await;
    assert_eq!(owner(&r), salon_is_absent());
    assert!(!r.tell.takes_alarms());
    assert!(!r.tell.of(OTHER).takes_alarms());
    assert!(!r.tell.of(USUAL).takes_alarms(), "it was left");

    r.server.send_replace(None);
    r.until("no server", |r| owner(r) != salon_is_absent())
        .await;

    move_to(&r, USUAL).await;
    assert_eq!(owner(&r), AlarmsOwner::Joined);
    assert!(r.tell.takes_alarms());
    assert!(r.tell.of(USUAL).takes_alarms());
    assert!(!r.tell.of(OTHER).takes_alarms());
    assert_eq!(ids(&r), ["a"]);
    lists.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_alarms_of_a_server_chosen_by_hand_replace_the_copy() {
    for other in [&[][..], &["b"], &["a", "b"]] {
        let r = rig(None, None, 8).await;
        let lists = chosen_by_hand(&r, other).await;
        assert_eq!(ids(&r), other);
        assert_eq!(owner(&r), AlarmsOwner::Joined);
        assert!(r.tell.of(OTHER).takes_alarms());
        // The one left is now the server found by the search.
        move_to(&r, USUAL).await;
        assert_eq!(ids(&r), other);
        lists.abort();
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_restart_with_the_other_server_keeps_the_copy() {
    let r = rig(None, None, 8).await;
    let lists = found(&r, &["b"]).await;
    let file = std::fs::read_to_string(r.path()).unwrap();
    lists.abort();
    r.task.abort();

    let r = rig(Some(&file), None, 8).await;
    let lists = read_lists(&r, &["b"], false);
    r.server.send_replace(Some(OTHER));
    r.until("known", |r| owner(r) == salon_is_absent()).await;
    assert_eq!(ids(&r), ["a"]);
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    lists.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_first_server_listed_is_the_usual_one_of_a_file_without_any() {
    let file = toml_of(&saved(vec![seven(None)]));
    let r = rig(Some(&file), None, 8).await;
    let lists = read_lists(&r, &["b"], false);
    r.server.send_replace(Some(OTHER));
    r.until("listed", |r| ids(r) == ["b"]).await;
    move_to(&r, USUAL).await;
    assert_eq!(ids(&r), ["b"]);
    assert_eq!(owner(&r), AlarmsOwner::Absent(OTHER.to_string()));
    lists.abort();
    r.task.abort();
}

/// Read as the new server's, it would change the alarms the new one just gave.
#[tokio::test(start_paused = true)]
async fn what_a_server_said_before_it_was_left_is_not_taken_from_the_next_one() {
    let r = rig(None, None, 8).await;
    let lists = chosen_by_hand(&r, &["b"]).await;
    let volume = *r.default_volume.borrow();
    r.tell.of(USUAL).tell(AlarmInput::DefaultVolume(33));
    r.tell.of(USUAL).tell(AlarmInput::AlarmsOn(false));
    tokio::time::sleep(TICK * 4).await;
    assert_eq!(*r.default_volume.borrow(), volume);
    assert!(*r.alarms_on.borrow());

    r.tell.of(OTHER).tell(AlarmInput::DefaultVolume(33));
    r.until("its own volume", |r| *r.default_volume.borrow() == Some(33))
        .await;
    lists.abort();
    r.task.abort();
}

/// The controller may be connected before the player: what it reads then is not lost, unless
/// the connection was in between.
#[tokio::test(start_paused = true)]
async fn what_a_server_says_before_the_player_joins_it_is_taken_at_the_join() {
    const SNOOZE: Duration = Duration::from_secs(4 * 60);
    for lost in [false, true] {
        let r = rig(None, None, 8).await;
        let before = *r.snooze.borrow();
        let early = r.news.0.of(USUAL);
        early.tell(told(ServerAlarmState::Idle, SNOOZE));
        if lost {
            early.tell(AlarmInput::ServerAlarm(None));
        }
        tokio::time::sleep(TICK).await;
        assert_eq!(*r.snooze.borrow(), before);
        r.server.send_replace(Some(USUAL));
        tokio::time::sleep(TICK * 2).await;
        let taken = if lost { before } else { SNOOZE };
        assert_eq!(*r.snooze.borrow(), taken, "lost: {lost}");
        r.task.abort();
    }
}

#[test]
fn a_server_is_chosen_by_hand_only_when_the_one_joined_is_the_one_asked() {
    let asked = Some(ServerAddress {
        host: "lms.local".into(),
        port: 9000,
    });
    let written = Some("lms.local:9000".to_string());
    let target = |address: &Option<ServerAddress>, answered| ServerTarget {
        address: address.clone(),
        answered,
    };
    for (target, chosen) in [
        (target(&None, None), (None, false)),
        // From the config: known by the address written there.
        (target(&asked, None), (written.clone(), false)),
        (target(&asked, Some(USUAL)), (written, true)),
        // The choice was made, and the player is still with the one before.
        (target(&asked, Some(OTHER)), (None, false)),
    ] {
        assert_eq!(chosen_as(&target, USUAL), chosen, "{target:?}");
    }
}

/// Answers each request, and counts them.
async fn named(reply: &'static [u8]) -> (ServerNames, Arc<AtomicU64>) {
    let sock = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let names = ServerNames::new(sock.local_addr().unwrap().port());
    let asked = Arc::new(AtomicU64::new(0));
    let count = asked.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 64];
        while let Ok((_, from)) = sock.recv_from(&mut buf).await {
            count.fetch_add(1, Relaxed);
            sock.send_to(reply, from).await.unwrap();
        }
    });
    (names, asked)
}

#[tokio::test]
async fn the_name_of_a_server_is_asked_once() {
    for (reply, name) in [
        (&b"ENAME\x05SalonJSON\x049000"[..], Some("Salon")),
        (b"ENAME\x00JSON\x049000", None),
    ] {
        let (names, asked) = named(reply).await;
        for _ in 0..2 {
            assert_eq!(names.of(USUAL).await.as_deref(), name);
        }
        assert_eq!(asked.load(Relaxed), 1);
    }
}
