use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::Track;
use melosik_lms::TransportError;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::LocalSet;

use super::*;

const MAC: Mac = Mac([0, 4, 32, 1, 2, 3]);

/// LMS answering `status` and `mixer`, each held until the test lets one through.
#[derive(Clone)]
struct Lms {
    status: Rc<RefCell<Value>>,
    sent: Rc<RefCell<Vec<Vec<String>>>>,
    gets: Rc<RefCell<Vec<String>>>,
    gate: Rc<Semaphore>,
    no_covers: bool,
}

impl Default for Lms {
    fn default() -> Self {
        Self {
            status: Rc::default(),
            sent: Rc::default(),
            gets: Rc::default(),
            gate: Rc::new(Semaphore::new(0)),
            no_covers: false,
        }
    }
}

impl Lms {
    fn open() -> Self {
        let lms = Self::default();
        lms.gate.add_permits(Semaphore::MAX_PERMITS);
        lms
    }

    fn commands(&self, verb: &str) -> Vec<Vec<String>> {
        let sent = self.sent.borrow();
        sent.iter().filter(|c| c[0] == verb).cloned().collect()
    }
}

impl Transport for Lms {
    fn post(
        &self,
        _path: &str,
        body: Vec<u8>,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        let me = self.clone();
        async move {
            let body: Value = serde_json::from_slice(&body).unwrap();
            // A Cometd handshake never answers: these tests drive the state by hand.
            let Ok(cmd) = serde_json::from_value::<Vec<String>>(body["params"][1].clone()) else {
                return std::future::pending().await;
            };
            me.sent.borrow_mut().push(cmd.clone());
            me.gate.acquire().await.unwrap().forget();
            let result = match cmd[0].as_str() {
                "status" => me.status.borrow().clone(),
                _ => json!({}),
            };
            Ok(serde_json::to_vec(&json!({"id": body["id"], "result": result})).unwrap())
        }
    }

    fn get(
        &self,
        path: &str,
        _limit: usize,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        self.gets.borrow_mut().push(path.to_owned());
        let reply = if self.no_covers {
            Err(TransportError::Status(404))
        } else {
            Ok(path.as_bytes().to_vec())
        };
        std::future::ready(reply)
    }
}

#[derive(Clone, Default)]
struct Shown(Rc<RefCell<Vec<String>>>);

impl Covers for Shown {
    fn side(&self) -> Option<u32> {
        Some(300)
    }
    fn show(&self, images: CoverImages) {
        let what = format!("show {:?} {}", images.cover, images.size);
        self.0.borrow_mut().push(what);
    }
    fn clear(&self) {
        self.0.borrow_mut().push("clear".into());
    }
}

type Posted = Rc<RefCell<Vec<UiUpdate>>>;

fn screen(
    dir: &std::path::Path,
    covers: Shown,
) -> (
    Screen<Shown, impl Fn(UiUpdate) + use<>>,
    Posted,
    mpsc::Sender<i32>,
) {
    let posted = Posted::default();
    let (turns_tx, turns) = mpsc::channel(8);
    let screen = Screen {
        covers,
        cache: CoverCache::new(dir, 1, |b| !b.is_empty()),
        post: {
            let posted = posted.clone();
            move |u| posted.borrow_mut().push(u)
        },
        turns,
    };
    (screen, posted, turns_tx)
}

fn playing(title: &str, cover: Option<&str>) -> NowPlaying {
    NowPlaying {
        player_name: "Kitchen".into(),
        track: Some(Track {
            title: title.into(),
            cover: cover.map(|c| CoverRef::Artwork(c.into())),
            ..Track::default()
        }),
        ..NowPlaying::default()
    }
}

fn connected(now_playing: Option<NowPlaying>) -> LmsState {
    LmsState {
        connection: ConnectionState::Connected {
            version: "9.0.2".into(),
        },
        now_playing,
        no_network: false,
    }
}

fn titles(posted: &Posted) -> Vec<String> {
    let posted = posted.borrow();
    posted
        .iter()
        .filter_map(|u| match u {
            UiUpdate::NowPlaying(np) => np.track.as_ref().map(|t| t.title.clone()),
            _ => None,
        })
        .collect()
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(10)).await;
}

fn old_status() -> Value {
    json!({"mode": "play", "playlist_cur_index": "0", "playlist_loop": [
        {"playlist index": 0, "title": "Old", "coverart": "1", "coverid": "c0"}]})
}

#[tokio::test(start_paused = true)]
async fn now_playing_and_its_cover_come_from_a_cometd_event_and_a_later_read_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::default();
    *lms.status.borrow_mut() = old_status();
    let shown = Shown::default();
    let (mut screen, posted, _turns) = screen(dir.path(), shown.clone());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            assert_eq!(lms.commands("status").len(), 1, "a read starts on connect");
            state_tx.send_replace(connected(Some(playing("Première lueur", Some("c1")))));
            settle().await;
            lms.gate.add_permits(1);
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    assert_eq!(titles(&posted), ["Première lueur"]);
    assert_eq!(
        posted.borrow()[0],
        UiUpdate::Connection(ConnectionState::Connected {
            version: "9.0.2".into()
        })
    );
    assert_eq!(*shown.0.borrow(), ["show Artwork(\"c1\") 300"]);
    assert!(lms.gets.borrow()[0].contains("c1"));
}

#[tokio::test(start_paused = true)]
async fn the_read_on_connect_shows_the_track_when_no_event_came_first() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    *lms.status.borrow_mut() = old_status();
    let (mut screen, posted, _turns) = screen(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    assert_eq!(titles(&posted), ["Old"]);
}

#[tokio::test(start_paused = true)]
async fn the_banner_follows_the_network_and_a_track_without_cover_clears_it() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms {
        no_covers: true,
        ..Lms::open()
    };
    let shown = Shown::default();
    let (mut screen, posted, _turns) = screen(dir.path(), shown.clone());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            let lost = LmsState {
                connection: ConnectionState::Retrying {
                    attempt: 1,
                    delay: Duration::from_secs(1),
                },
                now_playing: None,
                no_network: true,
            };
            state_tx.send_replace(lost);
            settle().await;
            state_tx.send_replace(connected(Some(playing("A", Some("gone")))));
            settle().await;
            state_tx.send_replace(connected(Some(playing("B", None))));
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let posted = posted.borrow();
    let banner: Vec<_> = posted
        .iter()
        .filter(|u| matches!(u, UiUpdate::Network(_)))
        .collect();
    assert_eq!(
        banner,
        [&UiUpdate::Network(false), &UiUpdate::Network(true)]
    );
    assert_eq!(*shown.0.borrow(), ["clear", "clear"]);
}

#[tokio::test(start_paused = true)]
async fn knob_notches_turned_during_a_step_are_sent_as_one() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::default();
    let (mut screen, _posted, turns) = screen(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            turns.send(1).await.unwrap();
            settle().await;
            for n in [2, 3, -1] {
                turns.send(n).await.unwrap();
            }
            settle().await;
            // The read on connect, then the two steps.
            lms.gate.add_permits(3);
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let steps: Vec<String> = lms
        .commands("mixer")
        .into_iter()
        .map(|c| c[2].clone())
        .collect();
    assert_eq!(steps, ["+2", "+8"]);
}

#[tokio::test(start_paused = true)]
async fn knob_notches_turned_before_the_server_answers_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, _posted, turns) = screen(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(LmsState {
                connection: ConnectionState::Connecting,
                ..LmsState::default()
            });
            settle().await;
            for n in [3, 4] {
                turns.send(n).await.unwrap();
            }
            settle().await;
            state_tx.send_replace(connected(None));
            settle().await;
            assert!(lms.commands("mixer").is_empty());
            turns.send(1).await.unwrap();
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let steps: Vec<String> = lms
        .commands("mixer")
        .into_iter()
        .map(|c| c[2].clone())
        .collect();
    assert_eq!(steps, ["+2"]);
}

#[tokio::test(start_paused = true)]
async fn knob_notches_with_no_server_to_join_are_drained() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, _posted, turns) = screen(dir.path(), Shown::default());
    let (_joined_tx, joined) = watch::channel(None);
    let connect = |_: &Server| -> (Lms, Lms) { panic!("nothing to join") };
    let follower = follow(None, joined, 9000, connect, MAC, screen);
    let driver = async {
        settle().await;
        for _ in 0..turns.max_capacity() {
            turns.send(1).await.unwrap();
        }
        settle().await;
        assert_eq!(turns.capacity(), turns.max_capacity());
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
}

#[tokio::test(start_paused = true)]
async fn a_new_session_shows_its_own_network_state() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, _turns) = screen(dir.path(), Shown::default());
    let offline = LmsState {
        connection: ConnectionState::Retrying {
            attempt: 1,
            delay: Duration::from_secs(1),
        },
        now_playing: None,
        no_network: true,
    };
    LocalSet::new()
        .run_until(async {
            for state in [offline, connected(None)] {
                let (state_tx, rx) = watch::channel(LmsState::default());
                let rpc = Client::new(lms.clone(), MAC);
                let screen = &mut screen;
                let task = async move { session(rpc, rx, screen).await };
                let driver = async move {
                    state_tx.send_replace(state);
                    settle().await;
                };
                tokio::join!(task, driver);
            }
        })
        .await;
    let banner: Vec<_> = posted
        .borrow()
        .iter()
        .filter(|u| matches!(u, UiUpdate::Network(_)))
        .cloned()
        .collect();
    assert_eq!(banner, [UiUpdate::Network(false), UiUpdate::Network(true)]);
}

#[tokio::test(start_paused = true)]
async fn the_controller_moves_only_to_a_different_server() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, _posted, _turns) = screen(dir.path(), Shown::default());
    let (joined_tx, joined) = watch::channel(None);
    let hosts = Rc::new(RefCell::new(Vec::new()));
    let connect = {
        let hosts = hosts.clone();
        move |s: &Server| {
            hosts.borrow_mut().push(format!("{}:{}", s.host, s.port));
            (Lms::default(), Lms::default())
        }
    };
    let follower = follow(None, joined, 9000, connect, MAC, screen);
    let driver = async {
        settle().await;
        for ip in [
            Some([10, 0, 0, 1]),
            None,
            Some([10, 0, 0, 1]),
            Some([10, 0, 0, 2]),
        ] {
            joined_tx.send_replace(ip.map(Ipv4Addr::from));
            settle().await;
        }
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
    assert_eq!(*hosts.borrow(), ["10.0.0.1:9000", "10.0.0.2:9000"]);
}

#[tokio::test(start_paused = true)]
async fn a_configured_server_is_kept_and_a_gone_player_ends_the_wait() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, _posted, _turns) = screen(dir.path(), Shown::default());
    let (joined_tx, joined) = watch::channel(None);
    let hosts = Rc::new(RefCell::new(Vec::new()));
    let connect = {
        let hosts = hosts.clone();
        move |s: &Server| {
            hosts.borrow_mut().push(s.host.clone());
            (Lms::default(), Lms::default())
        }
    };
    let configured = Some(Server {
        host: "lms.local".into(),
        port: 9000,
    });
    let follower = follow(configured, joined, 9000, connect, MAC, screen);
    let driver = async {
        settle().await;
        joined_tx.send_replace(Some(Ipv4Addr::new(10, 0, 0, 9)));
        settle().await;
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
    assert_eq!(*hosts.borrow(), ["lms.local"]);

    let (screen, _posted, _turns) = screen_again(dir.path());
    let (joined_tx, joined) = watch::channel(None);
    drop(joined_tx);
    let connect = |_: &Server| -> (Lms, Lms) { panic!("nothing to join") };
    follow(None, joined, 9000, connect, MAC, screen).await;
}

fn screen_again(
    dir: &std::path::Path,
) -> (
    Screen<Shown, impl Fn(UiUpdate) + use<>>,
    Posted,
    mpsc::Sender<i32>,
) {
    screen(dir, Shown::default())
}

#[test]
fn no_screen_fetches_no_cover() {
    let none: Option<Shown> = None;
    assert_eq!(none.side(), None);
    none.clear();
    let some = Some(Shown::default());
    assert_eq!(some.side(), Some(300));
    some.clear();
    assert_eq!(*some.as_ref().unwrap().0.borrow(), ["clear"]);
}
