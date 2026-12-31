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
            read.choice = u32::from(by_hand && ip == OTHER);
            read.server.chosen = (read.choice > 0).then(|| format!("{ip}:9000"));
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
        r.until("told", |r| r.tells().contains(&(USUAL, told_as.clone())))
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

/// The servers of a network that changes, and the one chosen on the screen.
#[derive(Clone, Default)]
struct Lan(Arc<Mutex<LanState>>);

#[derive(Default)]
struct LanState {
    /// UUID and alarms of each server that answers.
    servers: Vec<(Ipv4Addr, &'static str, &'static [&'static str])>,
    target: ServerTarget,
}

impl Lan {
    fn set(&self, ip: Ipv4Addr, uuid: &'static str, alarms: &'static [&'static str]) {
        let mut lan = self.0.lock().unwrap();
        lan.servers.retain(|s| s.0 != ip);
        lan.servers.push((ip, uuid, alarms));
    }

    fn choose(&self, r: &Rig, ip: Ipv4Addr) {
        self.0.lock().unwrap().target = ServerTarget {
            address: Some(ServerAddress {
                host: ip.to_string(),
                port: 9000,
            }),
            answered: Some(ip),
        };
        r.tell.server_chosen();
    }

    fn read(&self, choice: u32, ip: Ipv4Addr) -> Result<ServerAlarms, String> {
        let lan = self.0.lock().unwrap();
        let server = lan.servers.iter().find(|s| s.0 == ip);
        let &(_, uuid, alarms) = server.ok_or("no answer")?;
        let mut read = listed(ip, alarms.iter().map(|id| every_day(id)).collect());
        read.server.uuid = Some(uuid.into());
        (read.server.chosen, read.choice) = chosen_as(&lan.target, choice, ip);
        Ok(read)
    }

    fn lists(&self, r: &Rig) -> JoinHandle<()> {
        let (lan, choices) = (self.clone(), r.tell.clone());
        tokio::spawn(sync(
            r.server.subscribe(),
            move |ip| std::future::ready(lan.read(choices.choice(), ip)),
            no_names,
            r.alarms.clone(),
            r.tell.clone(),
        ))
    }
}

/// With the usual server, whose alarm is "a"; no other one answers yet.
async fn at_home(r: &Rig) -> (Lan, JoinHandle<()>) {
    let lan = Lan::default();
    lan.set(USUAL, "one", &["a"]);
    let lists = lan.lists(r);
    r.server.send_replace(Some(USUAL));
    r.until("listed", |r| ids(r) == ["a"]).await;
    (lan, lists)
}

#[tokio::test(start_paused = true)]
async fn a_choice_by_hand_is_for_the_first_server_that_says_who_it_is() {
    let r = rig(None, None, 8).await;
    let (lan, lists) = at_home(&r).await;
    lan.set(OTHER, "two", &["b"]);
    lan.choose(&r, OTHER);
    move_to(&r, OTHER).await;
    assert_eq!(ids(&r), ["b"]);

    // Another LMS takes the address, which is still the one chosen.
    lan.set(OTHER, "three", &[]);
    move_to(&r, OTHER).await;
    assert_eq!(ids(&r), ["b"]);
    assert_eq!(owner(&r), AlarmsOwner::Absent(OTHER.to_string()));

    lan.choose(&r, OTHER);
    r.until("adopted", |r| owner(r) == AlarmsOwner::Joined)
        .await;
    assert!(ids(&r).is_empty());
    lists.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_choice_by_hand_waits_for_its_server_to_say_who_it_is() {
    let r = rig(None, None, 8).await;
    let (lan, lists) = at_home(&r).await;
    // It goes off right after the choice: the player is back with the usual one meanwhile.
    lan.choose(&r, OTHER);
    move_to(&r, USUAL).await;
    assert_eq!(ids(&r), ["a"]);
    // Joined, but the first reading fails.
    move_to(&r, OTHER).await;
    assert_eq!(ids(&r), ["a"]);
    lan.set(OTHER, "two", &["b"]);
    r.tell.resync();
    r.until("adopted", |r| ids(r) == ["b"]).await;
    assert_eq!(owner(&r), AlarmsOwner::Joined);
    lists.abort();
    r.task.abort();
}

/// The list read before came from the usual server, not from the one now at its address.
#[tokio::test(start_paused = true)]
async fn the_copy_is_not_read_from_a_server_that_took_the_address_of_the_usual_one() {
    let r = rig(None, None, 8).await;
    let (lan, lists) = at_home(&r).await;
    assert_eq!(owner(&r), AlarmsOwner::Joined);
    lan.set(USUAL, "three", &["b"]);
    move_to(&r, USUAL).await;
    assert_eq!(owner(&r), AlarmsOwner::Absent("Salon".into()));
    r.server.send_replace(None);
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(owner(&r), AlarmsOwner::Unread);
    lists.abort();
    r.task.abort();
}

/// How a ring ends.
#[derive(Debug, Clone, Copy)]
enum End {
    Stop,
    Snooze,
    Over,
}

const ENDS: [End; 3] = [End::Stop, End::Snooze, End::Over];

/// Ends the ring, and gives what the engine got for it.
async fn ended(r: &Rig, end: End) -> Vec<PlayerCommand> {
    r.commands();
    match end {
        End::Stop => r.inputs.send(AlarmInput::Stop).await.unwrap(),
        End::Snooze => r.inputs.send(AlarmInput::Snooze).await.unwrap(),
        End::Over => tokio::time::sleep(cfg().ring_max - Duration::from_secs(30)).await,
    }
    r.until("ended", |r| r.ringing.borrow().is_none()).await;
    tokio::time::sleep(TICK * 2).await;
    r.commands()
}

async fn rings(r: &Rig) {
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    tokio::time::sleep(TICK).await;
}

/// The engine decodes a stream under the local sound, whose end uncovers it: it is dropped
/// first, playing or still filling.
#[tokio::test(start_paused = true)]
async fn the_end_of_a_ring_drops_the_stream_of_another_server() {
    for end in ENDS {
        for playing in [true, false] {
            let r = rig(None, None, 8).await;
            let lists = found(&r, &["b"]).await;
            rings(&r).await;
            r.status.stream_audible.store(playing, Relaxed);
            tokio::time::sleep(TICK * 2).await;
            assert_eq!(ended(&r, end).await, SILENCED_UNTOLD, "{end:?} {playing}");
            lists.abort();
            r.task.abort();
        }
    }
}

/// The stream outlives the link: the engine goes on with what it has buffered.
#[tokio::test(start_paused = true)]
async fn the_stream_of_another_server_is_paused_then_dropped_with_the_link_down() {
    for end in ENDS {
        for back in [false, true] {
            let r = rig(None, None, 8).await;
            let lists = found(&r, &["b"]).await;
            r.status.stream_audible.store(true, Relaxed);
            r.server.send_replace(None);
            rings(&r).await;
            assert!(matches!(r.commands()[..], [PlayerCommand::Pause, ..]));
            assert_eq!(r.tells(), []);
            if back {
                r.server.send_replace(Some(OTHER));
                tokio::time::sleep(TICK * 4).await;
            }
            assert_eq!(
                ended(&r, end).await,
                SILENCED_UNTOLD,
                "{end:?} back: {back}"
            );
            lists.abort();
            r.task.abort();
        }
    }
}

/// What is heard may never fall silent between the two streams.
#[tokio::test(start_paused = true)]
async fn only_a_new_stream_of_the_usual_server_takes_over_the_ring_at_its_return() {
    let r = rig(None, None, 8).await;
    let (lan, lists) = at_home(&r).await;
    lan.set(OTHER, "two", &["b"]);
    move_to(&r, OTHER).await;
    rings(&r).await;
    r.status.streams.fetch_add(1, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    tokio::time::sleep(TICK * 2).await;
    r.commands();

    move_to(&r, USUAL).await;
    tokio::time::sleep(TICK * 60).await;
    assert_eq!(owner(&r), AlarmsOwner::Joined);
    // The server joined never started that stream: a `DSCO` could make it skip the track of
    // the alarm it is about to play.
    assert_eq!(r.commands(), [PlayerCommand::Discard]);

    r.status.streams.fetch_add(1, Relaxed);
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(r.commands(), [PlayerCommand::StopLocal]);
    lists.abort();
    r.task.abort();
}

/// It may be the usual one, whose alarm a pause would stop.
#[tokio::test(start_paused = true)]
async fn a_server_that_did_not_say_who_it_is_is_silenced_here_and_told_nothing() {
    for end in ENDS {
        let r = rig(None, None, 8).await;
        let (_lan, lists) = at_home(&r).await;
        move_to(&r, OTHER).await;
        r.status.streams.fetch_add(1, Relaxed);
        r.status.stream_audible.store(true, Relaxed);
        rings(&r).await;
        assert_eq!(ended(&r, end).await, SILENCED_UNTOLD, "{end:?}");
        assert_eq!(r.tells(), []);
        lists.abort();
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn an_alarm_on_the_built_in_sound_tells_nothing_to_a_server_not_known_yet() {
    let alarm = LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        ..seven(None)
    };
    let file = Saved {
        usual: Some(server_at(USUAL)),
        ..saved(vec![alarm])
    };
    let r = rig(Some(&toml_of(&file)), None, 8).await;
    let lan = Lan::default();
    let lists = lan.lists(&r);
    r.server.send_replace(Some(OTHER));
    rings(&r).await;
    assert!(matches!(r.commands()[..], [PlayerCommand::Pause, ..]));
    assert_eq!(r.tells(), []);

    // It is told once it is known not to be the usual one.
    lan.set(OTHER, "two", &["b"]);
    r.tell.resync();
    r.until("known", |r| owner(r) == salon_is_absent()).await;
    tokio::time::sleep(TICK).await;
    assert_eq!(r.tells(), [(OTHER, Told::Pause)]);
    lists.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_end_of_a_ring_leaves_the_stream_of_the_usual_server_as_it_was() {
    for (end, expected) in [
        (End::Stop, &SILENCED[..]),
        (End::Snooze, &[PlayerCommand::StopLocal]),
        (End::Over, &[PlayerCommand::StopLocal]),
    ] {
        let r = rig(None, None, 8).await;
        let (_lan, lists) = at_home(&r).await;
        rings(&r).await;
        // The stream did not come: the local sound took over.
        r.until("local sound", |r| r.commands().iter().any(is_play))
            .await;
        assert_eq!(ended(&r, end).await, expected, "{end:?}");
        lists.abort();
        r.task.abort();
    }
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
        (target(&None, None), (None, 0)),
        // From the config: known by the address written there.
        (target(&asked, None), (written.clone(), 0)),
        (target(&asked, Some(USUAL)), (written, 3)),
        // The choice was made, and the player is still with the one before.
        (target(&asked, Some(OTHER)), (None, 0)),
    ] {
        assert_eq!(chosen_as(&target, 3, USUAL), chosen, "{target:?}");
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
