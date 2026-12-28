//! The controller against a real LMS and a reference squeezelite. Ignored by default: run by
//! `bin/test <worktree> lms_bench`, which starts the bench, and fails when the bench is missing.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{
    ActionKind, AlarmSpec, BUILT_IN_SOUND, ConnectionState, Durations, Found, ItemMenu,
    ItemMenuRequests, KnownAction, LmsAction, LmsAlarm, MENU_PAGE, Mac, MenuCommand, MenuItem,
    MenuOf, MenuPage, NowPlaying, PlayMode, QueuePage, Repeat, SearchCategory, Shuffle,
    TAGGED_INPUT,
};
use melosik_lms::client::Reply;
use melosik_lms::status::STATUS_TAGS;
use melosik_lms::{Backoff, Client, RpcError, Transport, TransportError};
use melosik_net::transport::MAX_REPLY;
use melosik_net::{HyperTransport, LmsState, run_cometd};
use melosik_testkit::{FakeRadio, LmsBench, Program, ReferencePlayer};
use tokio::sync::watch;
use tokio::task::LocalSet;

const LMS_VERSION: &str = "9.1.2";
const RPC_TIMEOUT: Duration = Duration::from_secs(10);
// Above the server's 60 s long-poll hold.
const COMETD_TIMEOUT: Duration = Duration::from_secs(90);
const PLAYER_TIMEOUT: Duration = Duration::from_secs(60);
const RESTART_TIMEOUT: Duration = Duration::from_secs(120);
const EVENT_TIMEOUT: Duration = Duration::from_secs(30);

fn bench() -> LmsBench {
    LmsBench::from_env().unwrap_or_else(|e| panic!("LMS bench: {e}"))
}

fn player(bench: &LmsBench, last: u8) -> ReferencePlayer {
    let mac = Mac([0x02, 0x00, 0x00, 0x00, 0x26, last]);
    ReferencePlayer::start(bench, mac, PLAYER_TIMEOUT).unwrap_or_else(|e| panic!("{e}"))
}

fn client(bench: &LmsBench, mac: Mac) -> Client<HyperTransport> {
    Client::new(
        HyperTransport::new(bench.host(), bench.http_port(), RPC_TIMEOUT),
        mac,
    )
}

/// Starts the Cometd loop on the current `LocalSet`; it stops when the receiver is dropped.
fn cometd(bench: &LmsBench, mac: Mac) -> watch::Receiver<LmsState> {
    let (tx, rx) = watch::channel(LmsState::default());
    let transport = HyperTransport::new(bench.host(), bench.http_port(), COMETD_TIMEOUT);
    let backoff = Backoff::new(Duration::from_millis(500), Duration::from_secs(5));
    tokio::task::spawn_local(run_cometd(transport, mac, backoff, tx, |_| {}));
    rx
}

async fn wait_for(
    rx: &mut watch::Receiver<LmsState>,
    what: &str,
    pred: impl FnMut(&LmsState) -> bool,
) -> LmsState {
    let waited = tokio::time::timeout(EVENT_TIMEOUT, rx.wait_for(pred))
        .await
        .map(|r| r.map(|state| state.clone()));
    match waited {
        Ok(Ok(state)) => state,
        Ok(Err(_)) => panic!("Cometd loop stopped while waiting for {what}"),
        Err(_) => panic!(
            "no {what} after {EVENT_TIMEOUT:?}; last state: {:?}",
            *rx.borrow()
        ),
    }
}

/// Polls `serverstatus` until LMS lists the client's player as connected.
async fn player_connected(c: &Client<HyperTransport>) {
    let id = c.player().to_string();
    let deadline = tokio::time::Instant::now() + PLAYER_TIMEOUT;
    loop {
        let args = ["serverstatus", "0", "50"].map(String::from).to_vec();
        if let Ok(r) = c.server_request(args).await {
            let players = r["players_loop"].as_array().cloned().unwrap_or_default();
            if players
                .iter()
                .any(|p| p["playerid"] == id.as_str() && p["connected"] == 1)
            {
                return;
            }
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "player {id} not back"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

fn connected(s: &LmsState) -> bool {
    matches!(s.connection, ConnectionState::Connected { .. })
}

fn volume_is(v: u8) -> impl FnMut(&LmsState) -> bool {
    move |s| {
        s.now_playing
            .as_ref()
            .is_some_and(|np| np.volume == Some(v))
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn connects_by_json_rpc_and_cometd() {
    let bench = bench();
    let player = player(&bench, 1);
    assert_eq!(
        client(&bench, player.mac()).version().await.unwrap(),
        LMS_VERSION
    );
    LocalSet::new()
        .run_until(async {
            let mut rx = cometd(&bench, player.mac());
            let s = wait_for(&mut rx, "connection", connected).await;
            assert_eq!(
                s.connection,
                ConnectionState::Connected {
                    version: LMS_VERSION.into()
                }
            );
            let np = wait_for(&mut rx, "player status", |s| s.now_playing.is_some()).await;
            assert!(np.now_playing.unwrap().player_connected);
        })
        .await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn plays_a_library_file_on_the_reference_player() {
    let bench = bench();
    let player = player(&bench, 2);
    let c = client(&bench, player.mac());
    let args = ["playlist", "play", "/music/album/01.flac"];
    c.player_request(args.map(String::from).to_vec())
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    let np = loop {
        let np = c.now_playing().await.unwrap();
        if np.mode == PlayMode::Play && np.elapsed > Duration::ZERO {
            break np;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "not playing: {np:?}"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    let track = np.track.expect("no current track");
    assert_eq!(track.title, "Première lueur");
    assert_eq!(track.album, "Été à Zürich");
    assert_eq!(track.artist, "Ørjan Núñez");
    assert_eq!(np.tracks, 1);
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn volume_change_arrives_through_cometd() {
    let bench = bench();
    let player = player(&bench, 3);
    let c = client(&bench, player.mac());
    LocalSet::new()
        .run_until(async {
            let mut rx = cometd(&bench, player.mac());
            wait_for(&mut rx, "player status", |s| {
                connected(s) && s.now_playing.is_some()
            })
            .await;
            c.perform(&LmsAction::SetVolume(37)).await.unwrap();
            wait_for(&mut rx, "volume 37", volume_is(37)).await;
            c.perform(&LmsAction::SetVolume(64)).await.unwrap();
            wait_for(&mut rx, "volume 64", volume_is(64)).await;
        })
        .await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn recovers_after_lms_restart() {
    let bench = bench();
    let player = player(&bench, 4);
    let c = client(&bench, player.mac());
    LocalSet::new()
        .run_until(async {
            let mut rx = cometd(&bench, player.mac());
            wait_for(&mut rx, "player status", |s| {
                connected(s) && s.now_playing.is_some()
            })
            .await;

            // In a blocking thread, so that the Cometd loop sees the server go away.
            let b = bench.clone();
            let restart = tokio::task::spawn_blocking(move || b.restart_lms(RESTART_TIMEOUT));
            wait_for(&mut rx, "lost connection", |s| !connected(s)).await;
            restart.await.unwrap().unwrap_or_else(|e| panic!("{e}"));

            wait_for(&mut rx, "reconnection", connected).await;
            // squeezelite finds the restarted server by itself, on its own schedule.
            player_connected(&c).await;
            c.perform(&LmsAction::SetVolume(21)).await.unwrap();
            wait_for(&mut rx, "volume 21 after restart", volume_is(21)).await;
        })
        .await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn root_menu_is_not_empty() {
    let bench = bench();
    let player = player(&bench, 5);
    let c = client(&bench, player.mac());
    let Reply::Menu(page) = c
        .perform(&LmsAction::RootMenu {
            start: 0,
            count: 50,
        })
        .await
        .unwrap()
    else {
        panic!("not a menu");
    };
    assert!(!page.items.is_empty(), "{page:?}");
    assert!(page.total as usize >= page.items.len());
    assert!(page.items.iter().all(|i| !i.text.is_empty()), "{page:?}");
}

/// Keeps the size of the largest JSON-RPC reply since the last `take`.
struct Measured {
    inner: HyperTransport,
    largest: Rc<Cell<usize>>,
}

impl Transport for Measured {
    async fn post(&self, path: &str, body: Vec<u8>) -> Result<Vec<u8>, TransportError> {
        let reply = self.inner.post(path, body).await;
        if let Ok(bytes) = &reply {
            self.largest.set(self.largest.get().max(bytes.len()));
        }
        reply
    }

    async fn get(&self, path: &str, limit: usize) -> Result<Vec<u8>, TransportError> {
        self.inner.get(path, limit).await
    }
}

async fn menu_page<T: Transport>(c: &Client<T>, action: LmsAction) -> MenuPage {
    match c.perform(&action).await {
        Ok(Reply::Menu(page)) => page,
        other => panic!("{action:?}: not a menu: {other:?}"),
    }
}

fn command(item: &MenuItem, kind: ActionKind) -> MenuCommand {
    let found = item.actions.iter().find(|(k, _)| *k == kind);
    found
        .unwrap_or_else(|| panic!("no {kind:?} in {item:?}"))
        .1
        .clone()
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn browses_the_albums_by_pages_under_the_reply_bound() {
    let bench = bench();
    let player = player(&bench, 6);
    let largest = Rc::new(Cell::new(0));
    let measured = Measured {
        inner: HyperTransport::new(bench.host(), bench.http_port(), RPC_TIMEOUT),
        largest: largest.clone(),
    };
    let c = Client::new(measured, player.mac());
    let root = menu_page(
        &c,
        LmsAction::RootMenu {
            start: 0,
            count: MENU_PAGE,
        },
    )
    .await;
    let albums = root
        .items
        .iter()
        .find(|i| i.id.as_deref() == Some("myMusicAlbums"))
        .unwrap_or_else(|| panic!("no albums entry in {root:?}"));
    let go = command(albums, ActionKind::Go);

    let mut entries = Vec::new();
    let mut heaviest = 0;
    loop {
        let start = u32::try_from(entries.len()).unwrap();
        largest.set(0);
        let page = menu_page(
            &c,
            LmsAction::Menu {
                command: go.clone(),
                input: None,
                start,
                count: MENU_PAGE,
            },
        )
        .await;
        heaviest = heaviest.max(largest.get());
        assert_eq!(page.offset, start);
        assert!(page.items.len() <= MENU_PAGE as usize);
        assert!(
            !page.items.is_empty(),
            "empty page at {start} of {}",
            page.total
        );
        entries.extend(page.items);
        if entries.len() >= page.total as usize {
            assert_eq!(entries.len(), page.total as usize);
            break;
        }
    }
    assert!(
        entries.len() > 2 * MENU_PAGE as usize,
        "{} albums",
        entries.len()
    );
    let per_entry = heaviest / MENU_PAGE as usize;
    eprintln!(
        "albums: {} entries; largest page of {MENU_PAGE}: {heaviest} bytes, {per_entry} per \
         entry; bound {MAX_REPLY}: {}x the page, {} entries at most",
        entries.len(),
        MAX_REPLY / heaviest,
        MAX_REPLY / per_entry.max(1),
    );
    // Room for entries several times heavier than the bench's before a page is refused.
    assert!(heaviest * 8 <= MAX_REPLY, "{heaviest} bytes");

    let album = entries
        .iter()
        .find(|i| i.text.starts_with("Été à Zürich"))
        .unwrap_or_else(|| panic!("no bench album among {} entries", entries.len()));
    let play = command(album, ActionKind::Play);
    let reply = c
        .perform(&LmsAction::Menu {
            command: play,
            input: None,
            start: 0,
            count: 0,
        })
        .await
        .unwrap();
    assert_eq!(reply, Reply::Done);
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        let np = c.now_playing().await.unwrap();
        let album = np.track.as_ref().map(|t| t.album.as_str());
        if np.mode == PlayMode::Play && album == Some("Été à Zürich") {
            assert_eq!(np.tracks, 4);
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "not playing the album: {np:?}"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn names_the_alarm_sounds() {
    let bench = bench();
    let player = player(&bench, 9);
    let c = client(&bench, player.mac());
    let sounds = c.alarm_sounds().await.unwrap();
    assert!(sounds.len() > 50, "{sounds:?}");
    assert!(
        sounds.iter().all(|(u, t)| !u.is_empty() && !t.is_empty()),
        "{sounds:?}"
    );
    assert!(
        sounds.iter().any(|(u, _)| u == "randomplay://track"),
        "{sounds:?}"
    );
}

// The alarm editor adds an alarm without a URL, counting on LMS to play the current playlist.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn an_alarm_without_url_plays_the_current_playlist() {
    let bench = bench();
    let player = player(&bench, 10);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let spec = AlarmSpec {
        time: Duration::from_secs(7 * 3600),
        days: vec![1, 2, 3, 4, 5],
        enabled: true,
        repeat: true,
        volume: None,
        url: None,
        shuffle: None,
        picked: None,
    };
    let Reply::AlarmId(id) = c.perform(&LmsAction::AlarmAdd(spec)).await.unwrap() else {
        panic!("no alarm id");
    };
    let args = ["alarms", "0", "100", "filter:all"]
        .map(String::from)
        .to_vec();
    let raw = c.player_request(args).await.unwrap();
    let alarms = raw["alarms_loop"].as_array().cloned().unwrap_or_default();
    let stored = alarms.iter().find(|a| a["id"] == id.as_str());
    c.perform(&LmsAction::AlarmDelete { id: id.clone() })
        .await
        .unwrap();
    let stored = stored.unwrap_or_else(|| panic!("{id} not read back: {raw}"));
    assert_eq!(stored["url"], "CURRENT_PLAYLIST", "{stored}");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_deleted_alarm_is_gone_from_the_server_and_deleting_it_again_succeeds() {
    let bench = bench();
    let player = player(&bench, 11);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let mut ids = Vec::new();
    for hour in [7, 8] {
        let spec = AlarmSpec {
            time: Duration::from_secs(hour * 3600),
            days: vec![1, 2, 3, 4, 5],
            enabled: true,
            repeat: true,
            volume: None,
            url: None,
            shuffle: None,
            picked: None,
        };
        let Reply::AlarmId(id) = c.perform(&LmsAction::AlarmAdd(spec)).await.unwrap() else {
            panic!("no alarm id");
        };
        ids.push(id);
    }
    let listed = async || -> Vec<String> {
        let command = ["alarms", "0", "100", "filter:all"].map(String::from);
        let raw = c.player_request(command.to_vec()).await.unwrap();
        let all = raw.get("alarms_loop").and_then(|l| l.as_array());
        let ids = all.into_iter().flatten().map(|a| &a["id"]);
        ids.map(|id| id.as_str().map_or(id.to_string(), String::from))
            .collect()
    };
    let before = listed().await;
    assert!(ids.iter().all(|id| before.contains(id)), "{before:?}");

    let delete = LmsAction::AlarmDelete { id: ids[0].clone() };
    assert_eq!(c.perform(&delete).await.unwrap(), Reply::Done);
    let after = listed().await;
    assert!(!after.contains(&ids[0]), "{after:?}");
    assert!(after.contains(&ids[1]), "{after:?}");
    assert_eq!(c.perform(&delete).await.unwrap(), Reply::Done);
    assert_eq!(listed().await, after);

    let id = ids.swap_remove(1);
    c.perform(&LmsAction::AlarmDelete { id }).await.unwrap();
}

async fn alarms(c: &Client<HyperTransport>) -> Vec<LmsAlarm> {
    match c.perform(&LmsAction::Alarms).await.unwrap() {
        Reply::Alarms(alarms, _) => alarms,
        other => panic!("no alarm list: {other:?}"),
    }
}

// LMS never says whether an alarm has its own volume: only moving the default tells.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn an_alarm_follows_the_default_volume_until_it_has_its_own() {
    let bench = bench();
    let player = player(&bench, 11);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    for a in alarms(&c).await {
        c.perform(&LmsAction::AlarmDelete { id: a.id })
            .await
            .unwrap();
    }
    let default = |volume| LmsAction::AlarmDefaultVolume(volume);

    c.perform(&default(40)).await.unwrap();
    assert_eq!(c.alarm_default_volume().await.unwrap(), Some(40));
    let args = ["playerpref", "alarmDefaultVolume", "?"].map(String::from);
    let raw = c.player_request(args.to_vec()).await.unwrap();
    // The shape of `melosik-lms/fixtures/alarm_default_volume.json`.
    assert_eq!(raw.to_string(), r#"{"_p2":"40"}"#);

    let mut spec = AlarmSpec {
        time: Duration::from_secs(7 * 3600),
        days: vec![1, 3, 6],
        enabled: false,
        repeat: false,
        volume: None,
        url: Some("randomplay://track".into()),
        shuffle: Some(1),
        picked: None,
    };
    let Reply::AlarmId(id) = c.perform(&LmsAction::AlarmAdd(spec.clone())).await.unwrap() else {
        panic!("no alarm id");
    };
    let only = async |id: &str| {
        let mut list = alarms(&c).await;
        assert_eq!(list.len(), 1, "{list:?}");
        let alarm = list.remove(0);
        assert_eq!(alarm.id, id);
        alarm.spec
    };
    let update = |spec: &AlarmSpec| LmsAction::AlarmUpdate {
        id: id.clone(),
        spec: spec.clone(),
    };
    assert_eq!(only(&id).await.volume, Some(40));

    spec.time += Duration::from_secs(300);
    c.perform(&update(&spec)).await.unwrap();
    c.perform(&default(60)).await.unwrap();
    let stored = only(&id).await;
    assert_eq!(stored.time, spec.time);
    assert_eq!(stored.volume, Some(60), "the new time kept the default");

    spec.volume = Some(30);
    c.perform(&update(&spec)).await.unwrap();
    c.perform(&default(50)).await.unwrap();
    assert_eq!(only(&id).await, spec, "its own volume");

    let replace = |id: &str, copy: Option<&str>, keep| LmsAction::AlarmReplace {
        id: id.into(),
        copy: copy.map(Into::into),
        spec: AlarmSpec {
            volume: None,
            ..spec.clone()
        },
        default: Some(50),
        keep,
    };
    let Reply::AlarmId(new) = c.perform(&replace(&id, None, false)).await.unwrap() else {
        panic!("no new alarm id");
    };
    assert_ne!(new, id);
    c.perform(&default(20)).await.unwrap();
    let with = |volume| AlarmSpec {
        volume: Some(volume),
        ..spec.clone()
    };
    assert_eq!(only(&new).await, with(20), "only the volume changed");

    // LMS answers success to an update of the alarm deleted above: only the missing id tells.
    let raw = ["alarm", "update", &format!("id:{id}"), "time:3600"].map(String::from);
    let raw = c.player_request(raw.to_vec()).await.unwrap();
    assert_eq!(raw.get("id"), None, "{raw}");
    assert_eq!(
        c.perform(&update(&spec)).await,
        Err(RpcError::UnknownAlarm(id.clone()))
    );
    assert_eq!(
        c.perform(&replace(&id, None, false)).await,
        Err(RpcError::UnknownAlarm(id.clone()))
    );
    assert_eq!(only(&new).await, with(20), "the deleted alarm stays gone");

    let Reply::AlarmId(copy) = c.perform(&LmsAction::AlarmAdd(spec.clone())).await.unwrap() else {
        panic!("no alarm id");
    };
    let kept = c.perform(&replace(&new, Some(&copy), true)).await;
    assert_eq!(kept, Ok(Reply::AlarmId(new.clone())));
    c.perform(&default(60)).await.unwrap();
    assert_eq!(only(&new).await, with(50), "the default as its own volume");

    let Reply::AlarmId(copy) = c.perform(&LmsAction::AlarmAdd(spec.clone())).await.unwrap() else {
        panic!("no alarm id");
    };
    let updated = c.perform(&replace(&new, Some(&copy), false)).await;
    assert_eq!(updated, Ok(Reply::AlarmId(copy.clone())));
    c.perform(&default(40)).await.unwrap();
    assert_eq!(only(&copy).await, with(50), "a copy cannot follow again");
    c.perform(&LmsAction::AlarmDelete { id: copy })
        .await
        .unwrap();
}

/// The first row holding `text` in the list `list` opens, whatever its page.
async fn row(c: &Client<HyperTransport>, list: &MenuCommand, text: &str) -> MenuItem {
    let mut start = 0;
    loop {
        let action = LmsAction::Menu {
            command: list.clone(),
            input: None,
            start,
            count: MENU_PAGE,
        };
        let page = menu_page(c, action).await;
        assert!(!page.items.is_empty(), "no {text} in {list:?}");
        start += u32::try_from(page.items.len()).unwrap();
        if let Some(found) = page.items.into_iter().find(|i| i.text.contains(text)) {
            return found;
        }
        assert!(start < page.total, "no {text} in {list:?}");
    }
}

/// The list that the entry `id` of the root menu opens.
async fn root_list(c: &Client<HyperTransport>, id: &str) -> MenuCommand {
    let action = LmsAction::RootMenu {
        start: 0,
        count: MENU_PAGE,
    };
    let root = menu_page(c, action).await;
    let entry = root.items.iter().find(|i| i.id.as_deref() == Some(id));
    let entry = entry.unwrap_or_else(|| panic!("no {id} in {root:?}"));
    command(entry, ActionKind::Go)
}

/// The bench album as Browse shows it, and the list of its tracks.
async fn bench_album(c: &Client<HyperTransport>) -> (MenuItem, MenuCommand) {
    let albums = root_list(c, "myMusicAlbums").await;
    let album = row(c, &albums, "Été à Zürich").await;
    let tracks = command(&album, ActionKind::Go);
    (album, tracks)
}

/// Sets the playlist folder of the server and waits for the scan this starts: LMS saves
/// nothing while it scans.
async fn playlist_folder(c: &Client<HyperTransport>, path: &str) {
    let args = ["pref", "playlistdir", path].map(String::from).to_vec();
    c.server_request(args).await.unwrap();
    // LMS 9.1.2 keeps saving in the folder it knew: only a write of this other preference, even
    // with its own value, makes it forget that one.
    let forget = serde_json::json!({
        "id": 1,
        "method": "slim.request",
        "params": ["", ["pref", "ignoreInAudioScan", []]],
    });
    c.transport()
        .post("/jsonrpc.js", forget.to_string().into_bytes())
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + RESTART_TIMEOUT;
    loop {
        let args = ["serverstatus", "0", "0"].map(String::from).to_vec();
        let answer = c.server_request(args).await;
        if answer.is_ok_and(|r| r["rescan"].is_null()) {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "still scanning");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

const SAVED: &str = "Melosik whole list";
/// How long each of the four tracks plays.
const TRACK: Duration = Duration::from_secs(30);

/// The rows of an album, a playlist and a folder that hold the same tracks: A, B, C, D. The
/// playlist is written in a folder of the container that any user can write.
async fn whole_lists(c: &Client<HyperTransport>) -> [(&'static str, MenuItem); 3] {
    let (album, _) = bench_album(c).await;
    run(c, &command(&album, ActionKind::Play)).await;
    queue_is(c, "before the save", &[A, B, C, D], Some(0)).await;
    playlist_folder(c, "/tmp").await;
    let save = LmsAction::QueueSave {
        name: SAVED.into(),
        replace: true,
    };
    let saved = c.perform(&save).await.unwrap();
    assert_eq!(saved, Reply::QueueSaved(melosik_core::QueueSaved::Saved));
    let playlist = row(c, &root_list(c, "myMusicPlaylists").await, SAVED).await;
    let folder = row(c, &root_list(c, "myMusicMusicFolder").await, "album").await;
    [("album", album), ("playlist", playlist), ("folder", folder)]
}

async fn delete_whole_lists(c: &Client<HyperTransport>, first_folder: &str) {
    let args = ["playlists", "0", "50"].map(String::from).to_vec();
    let answer = c.server_request(args).await.unwrap();
    for p in answer["playlists_loop"].as_array().into_iter().flatten() {
        if p["playlist"] == SAVED {
            let id = format!("playlist_id:{}", p["id"].to_string().replace('"', ""));
            let args = ["playlists", "delete", &id].map(String::from).to_vec();
            c.server_request(args).await.unwrap();
        }
    }
    playlist_folder(c, first_folder).await;
}

async fn item_menu(c: &Client<HyperTransport>, of: Option<MenuOf>) -> ItemMenu {
    let of = of.expect("no menu for this item");
    match c.perform(&LmsAction::ItemMenu(of.clone())).await {
        Ok(Reply::ItemMenu(menu)) => menu,
        other => panic!("{of:?}: not a menu: {other:?}"),
    }
}

async fn run(c: &Client<HyperTransport>, command: &MenuCommand) {
    let request = ItemMenuRequests::default().run(command);
    assert_eq!(
        c.perform(&request.action).await.unwrap(),
        Reply::Done,
        "{command:?}"
    );
}

async fn run_known(c: &Client<HyperTransport>, menu: &ItemMenu, action: KnownAction) {
    let command = menu
        .known(action)
        .unwrap_or_else(|| panic!("no {action:?} in {menu:?}"));
    run(c, command).await;
}

async fn queue(c: &Client<HyperTransport>) -> QueuePage {
    let action = LmsAction::QueuePage {
        start: 0,
        count: 100,
    };
    match c.perform(&action).await {
        Ok(Reply::Queue(page)) => page,
        other => panic!("not a queue: {other:?}"),
    }
}

/// The queue once it holds `titles` with `current` as its index: LMS answers a command before
/// the player has followed it.
async fn queue_is(
    c: &Client<HyperTransport>,
    what: &str,
    titles: &[&str],
    current: Option<u32>,
) -> QueuePage {
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        let page = queue(c).await;
        let got: Vec<&str> = page.items.iter().map(|t| t.title.as_str()).collect();
        if got == titles && page.current == current {
            return page;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{what}: {got:?} at {:?}, not {titles:?} at {current:?}",
            page.current
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn mode_is(c: &Client<HyperTransport>, what: &str, mode: PlayMode) {
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        let np = c.now_playing().await.unwrap();
        if np.mode == mode {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{what}: {np:?}, not {mode:?}"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn done(c: &Client<HyperTransport>, action: LmsAction) {
    assert_eq!(c.perform(&action).await.unwrap(), Reply::Done, "{action:?}");
}

/// Pauses once the sound is out: LMS answers a pause during the buffering and ignores it, and
/// the elapsed time it reports then may be above zero, so the command is sent until it takes.
async fn pause(c: &Client<HyperTransport>) {
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        let np = c.now_playing().await.unwrap();
        if np.mode == PlayMode::Pause {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "not paused: {np:?}");
        if np.mode == PlayMode::Play && np.elapsed > Duration::ZERO {
            done(c, LmsAction::Pause).await;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Jumps to the second track and runs `settle`, again if LMS is then on another track: it can
/// take a start reported after a jump for the one of the new track, then skip that track at its
/// own start. It pauses only once a start is in, hence the pause before the jump.
async fn settle_in_the_second_track(c: &Client<HyperTransport>, settle: impl AsyncFn()) {
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        pause(c).await;
        done(c, LmsAction::QueuePlay(1)).await;
        settle().await;
        let current = queue(c).await.current;
        if current == Some(1) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "settled at {current:?}, not at 1"
        );
        eprintln!("settled at {current:?}, not at 1: jumping again");
    }
}

const A: &str = "Première lueur";
const B: &str = "Grüße aus Köln";
const C: &str = "日の出";
const D: &str = "Clicks";
const ARTIST: &str = "Ørjan Núñez";

/// Plays the album and pauses on its first track. The removal of that track stops the player only
/// if LMS counts it as the playing one, so this is checked first; the album is played again if not.
async fn pause_in_the_first_track(c: &Client<HyperTransport>, play: &MenuCommand) -> NowPlaying {
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        run(c, play).await;
        queue_is(c, "play again", &[A, B, C, D], Some(0)).await;
        mode_is(c, "play again", PlayMode::Play).await;
        pause(c).await;
        let np = c.now_playing().await.unwrap();
        if np.mode == PlayMode::Pause && np.index == Some(0) {
            return np;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "not paused on the first track: {np:?}"
        );
        eprintln!("not paused on the first track, playing again: {np:?}");
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_menu_of_a_row_plays_plays_next_and_adds() {
    let bench = bench();
    let player = player(&bench, 12);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, tracks) = bench_album(&c).await;
    let track = item_menu(&c, row(&c, &tracks, B).await.menu()).await;
    let album = item_menu(&c, album.menu()).await;

    run_known(&c, &track, KnownAction::Play).await;
    queue_is(&c, "play a track", &[B], Some(0)).await;
    mode_is(&c, "play a track", PlayMode::Play).await;

    // Paused, the queue does not move on by itself.
    pause(&c).await;
    run_known(&c, &album, KnownAction::AddToEnd).await;
    queue_is(&c, "add an album", &[B, A, B, C, D], Some(0)).await;
    run_known(&c, &track, KnownAction::PlayNext).await;
    queue_is(&c, "play a track next", &[B, B, A, B, C, D], Some(0)).await;
    run_known(&c, &track, KnownAction::AddToEnd).await;
    queue_is(&c, "add a track", &[B, B, A, B, C, D, B], Some(0)).await;

    run_known(&c, &album, KnownAction::Play).await;
    queue_is(&c, "play an album", &[A, B, C, D], Some(0)).await;
    mode_is(&c, "play an album", PlayMode::Play).await;
    pause(&c).await;
    run_known(&c, &album, KnownAction::PlayNext).await;
    queue_is(&c, "play an album next", &[A, A, B, C, D, B, C, D], Some(0)).await;
}

/// The keys of the menu shown before LMS gives it: what they send is worked out from the row.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_keys_known_from_a_row_alone_play_play_next_and_add() {
    let bench = bench();
    let player = player(&bench, 47);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, tracks) = bench_album(&c).await;
    let known = |row: MenuItem| {
        let menu = row.known_menu();
        menu.unwrap_or_else(|| panic!("nothing known from {row:?}"))
    };
    let track = known(row(&c, &tracks, B).await);
    let album = known(album);

    run_known(&c, &track, KnownAction::Play).await;
    queue_is(&c, "play a track", &[B], Some(0)).await;
    mode_is(&c, "play a track", PlayMode::Play).await;

    pause(&c).await;
    run_known(&c, &album, KnownAction::AddToEnd).await;
    queue_is(&c, "add an album", &[B, A, B, C, D], Some(0)).await;
    run_known(&c, &track, KnownAction::PlayNext).await;
    queue_is(&c, "play a track next", &[B, B, A, B, C, D], Some(0)).await;
    run_known(&c, &track, KnownAction::AddToEnd).await;
    queue_is(&c, "add a track", &[B, B, A, B, C, D, B], Some(0)).await;

    run_known(&c, &album, KnownAction::Play).await;
    queue_is(&c, "play an album", &[A, B, C, D], Some(0)).await;
    mode_is(&c, "play an album", PlayMode::Play).await;
    pause(&c).await;
    run_known(&c, &album, KnownAction::PlayNext).await;
    queue_is(&c, "play an album next", &[A, A, B, C, D, B, C, D], Some(0)).await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_menu_of_a_queued_track_plays_moves_and_removes_it() {
    let bench = bench();
    let player = player(&bench, 13);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, _) = bench_album(&c).await;
    run(&c, &command(&album, ActionKind::Play)).await;
    mode_is(&c, "play", PlayMode::Play).await;
    let page = queue_is(&c, "play", &[A, B, C, D], Some(0)).await;

    let playing = item_menu(&c, page.items[0].menu(0)).await;
    assert_eq!(playing.known(KnownAction::Play), None);
    assert_eq!(playing.known(KnownAction::PlayNext), None);
    assert!(playing.known(KnownAction::Remove).is_some());
    let next = item_menu(&c, page.items[1].menu(1)).await;
    assert_eq!(next.known(KnownAction::PlayNext), None);

    pause(&c).await;
    let last = item_menu(&c, page.items[3].menu(3)).await;
    assert_eq!(last.known(KnownAction::AddToEnd), None);
    run_known(&c, &last, KnownAction::PlayNext).await;
    let page = queue_is(&c, "play next", &[A, D, B, C], Some(0)).await;

    let third = item_menu(&c, page.items[2].menu(2)).await;
    run_known(&c, &third, KnownAction::Remove).await;
    let page = queue_is(&c, "remove", &[A, D, C], Some(0)).await;

    let last = item_menu(&c, page.items[2].menu(2)).await;
    run_known(&c, &last, KnownAction::Play).await;
    queue_is(&c, "play", &[A, D, C], Some(2)).await;
    mode_is(&c, "play", PlayMode::Play).await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn queue_indexes_follow_a_shuffled_order_and_survive_removals() {
    let bench = bench();
    let player = player(&bench, 16);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, _) = bench_album(&c).await;
    let play = command(&album, ActionKind::Play);
    run(&c, &play).await;
    queue_is(&c, "play", &[A, B, C, D], Some(0)).await;
    let shuffle = MenuCommand {
        cmd: ["playlist", "shuffle", "1"].map(String::from).to_vec(),
        params: Vec::new(),
        paged: false,
        next_window: None,
    };
    let mut unshuffle = shuffle.clone();
    unshuffle.cmd[2] = "0".into();
    // A shuffle can draw the order the queue already had, which would prove nothing below.
    let mut shuffles = 0;
    let shuffled = loop {
        run(&c, &shuffle).await;
        let page = queue(&c).await;
        if page.items.iter().map(|t| t.title.as_str()).ne([A, B, C, D]) {
            break page;
        }
        shuffles += 1;
        assert!(shuffles < 10, "the shuffle never changed the order");
        run(&c, &unshuffle).await;
    };
    let mut titles: Vec<&str> = shuffled.items.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles.len(), 4, "{titles:?}");
    done(&c, LmsAction::QueuePlay(2)).await;
    queue_is(&c, "jump when shuffled", &titles, Some(2)).await;
    mode_is(&c, "jump when shuffled", PlayMode::Play).await;
    done(&c, LmsAction::Next).await;
    queue_is(&c, "next when shuffled", &titles, Some(3)).await;
    let second = item_menu(&c, shuffled.items[1].menu(1)).await;
    run_known(&c, &second, KnownAction::Remove).await;
    titles.remove(1);
    queue_is(&c, "remove when shuffled", &titles, Some(2)).await;
    let mut shuffle_off = shuffle;
    shuffle_off.cmd[2] = "0".to_string();
    run(&c, &shuffle_off).await;

    let paused = pause_in_the_first_track(&c, &play).await;
    eprintln!("removing the first track, LMS at {paused:?}");
    done(&c, LmsAction::QueueRemove(0)).await;
    queue_is(&c, "remove the current in pause", &[B, C, D], Some(0)).await;
    mode_is(&c, "remove the current in pause", PlayMode::Stop).await;

    done(&c, LmsAction::QueueRemove(2)).await;
    done(&c, LmsAction::QueueRemove(1)).await;
    queue_is(&c, "one track left", &[B], Some(0)).await;
    done(&c, LmsAction::QueueRemove(0)).await;
    queue_is(&c, "remove the only track", &[], None).await;
    mode_is(&c, "remove the only track", PlayMode::Stop).await;
}

/// The playlist folder the server had, to be given back.
async fn playlist_folder_set(c: &Client<HyperTransport>) -> String {
    let args = ["pref", "playlistdir", "?"].map(String::from).to_vec();
    let folder = c.server_request(args).await.unwrap();
    folder["_p2"].as_str().unwrap().to_owned()
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_track_tapped_in_a_list_plays_the_list_from_it_but_alone_in_a_folder() {
    let bench = bench();
    let player = player(&bench, 44);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let first = playlist_folder_set(&c).await;
    let [album, playlist, folder] = whole_lists(&c).await;

    for (what, list) in [album, playlist] {
        let track = row(&c, &command(&list, ActionKind::Go), C).await;
        request(&c, &["playlist", "clear"]).await;
        run(&c, &command(&track, ActionKind::Play)).await;
        queue_is(&c, what, &[A, B, C, D], Some(2)).await;
        mode_is(&c, what, PlayMode::Play).await;
    }

    // The rows of a folder show the names of the files.
    let track = row(&c, &command(&folder.1, ActionKind::Go), "03").await;
    let play = command(&track, ActionKind::Play);
    request(&c, &["playlist", "clear"]).await;
    run(&c, &play).await;
    queue_is(&c, "folder", &[C], Some(0)).await;
    mode_is(&c, "folder", PlayMode::Play).await;
    delete_whole_lists(&c, &first).await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_whole_list_is_played_added_and_shuffled() {
    let bench = bench();
    let player = player(&bench, 45);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let first = playlist_folder_set(&c).await;
    let lists = whole_lists(&c).await;

    for (what, list) in &lists {
        let list = list.opened().unwrap_or_else(|| panic!("{what}: {list:?}"));
        // Over two pages, the second one short.
        for (start, read) in [(0, 3), (3, 1)] {
            let timed = Durations {
                total: 4,
                read,
                sum: Some(TRACK * read),
            };
            let answer = c.perform(&list.durations(start, 3)).await.unwrap();
            assert_eq!(answer, Reply::Durations(timed), "{what}");
        }
        request(&c, &["playlist", "clear"]).await;
        run(&c, &list.play).await;
        queue_is(&c, what, &[A, B, C, D], Some(0)).await;
        mode_is(&c, what, PlayMode::Play).await;
        pause(&c).await;
        run(&c, list.add.as_ref().unwrap()).await;
        queue_is(&c, what, &[A, B, C, D, A, B, C, D], Some(0)).await;
        mode_is(&c, what, PlayMode::Pause).await;

        // Twelve draws that all give the first track of the list: one chance in 4^12.
        let mut firsts = Vec::new();
        for _ in 0..12 {
            request(&c, &["playlist", "shuffle", "0"]).await;
            done(&c, LmsAction::PlayShuffled(list.play.clone())).await;
            let page = queue(&c).await;
            assert_eq!((page.items.len(), page.current), (4, Some(0)), "{what}");
            firsts.push(page.items[0].title.clone());
        }
        assert!(firsts.iter().any(|t| t != A), "{what}: {firsts:?}");
        request(&c, &["playlist", "shuffle", "0"]).await;
    }
    delete_whole_lists(&c, &first).await;
}

// The index rules of docs/software/lms.md, "Menu of an item".
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_queue_is_moved_removed_and_cleared_by_index() {
    let bench = bench();
    let player = player(&bench, 14);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, _) = bench_album(&c).await;
    let play = command(&album, ActionKind::Play);
    run(&c, &play).await;
    queue_is(&c, "play", &[A, B, C, D], Some(0)).await;
    settle_in_the_second_track(&c, async || {
        mode_is(&c, "jump", PlayMode::Play).await;
        pause(&c).await;
    })
    .await;
    queue_is(&c, "jump", &[A, B, C, D], Some(1)).await;

    let moves = [
        ("up over the current", 3, 0, [D, A, B, C], 2),
        ("down over the current", 0, 3, [A, B, C, D], 1),
        ("one down", 2, 3, [A, B, D, C], 1),
        ("one up", 3, 2, [A, B, C, D], 1),
        ("the current down", 1, 3, [A, C, D, B], 3),
        ("the current up", 3, 0, [B, A, C, D], 0),
        ("from out of range", 4, 0, [B, A, C, D], 0),
        ("to out of range", 0, 4, [B, A, C, D], 0),
    ];
    for (what, from, to, titles, current) in moves {
        done(&c, LmsAction::QueueMove { from, to }).await;
        queue_is(&c, what, &titles, Some(current)).await;
    }

    run(&c, &play).await;
    queue_is(&c, "play again", &[A, B, C, D], Some(0)).await;
    pause(&c).await;
    done(&c, LmsAction::QueuePlay(2)).await;
    queue_is(&c, "jump", &[A, B, C, D], Some(2)).await;
    mode_is(&c, "jump", PlayMode::Play).await;
    done(&c, LmsAction::QueueRemove(4)).await;
    queue_is(&c, "remove out of range", &[A, B, C, D], Some(2)).await;
    done(&c, LmsAction::QueueRemove(0)).await;
    queue_is(&c, "remove before the current", &[B, C, D], Some(1)).await;
    mode_is(&c, "remove before the current", PlayMode::Play).await;
    done(&c, LmsAction::QueueRemove(1)).await;
    queue_is(&c, "remove the current", &[B, D], Some(1)).await;
    mode_is(&c, "remove the current", PlayMode::Play).await;
    done(&c, LmsAction::QueueRemove(1)).await;
    queue_is(&c, "remove the current, last", &[B], Some(0)).await;
    mode_is(&c, "remove the current, last", PlayMode::Play).await;

    pause(&c).await;
    run(&c, &play).await;
    queue_is(&c, "play again", &[A, B, C, D], Some(0)).await;
    mode_is(&c, "play again", PlayMode::Play).await;
    done(&c, LmsAction::QueueRemove(3)).await;
    queue_is(&c, "remove after the current", &[A, B, C], Some(0)).await;
    mode_is(&c, "remove after the current", PlayMode::Play).await;
    done(&c, LmsAction::QueueClear).await;
    queue_is(&c, "clear", &[], None).await;
    mode_is(&c, "clear", PlayMode::Stop).await;
}

// The deletion is asked with page numbers, which must not reach its arguments.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_favourite_is_saved_at_once_and_deleted_after_a_confirmation() {
    let bench = bench();
    let player = player(&bench, 15);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (_, tracks) = bench_album(&c).await;
    let track = row(&c, &tracks, C).await;
    let favourite = |menu: &ItemMenu, name: &str| {
        let entry = menu
            .entries
            .iter()
            .find(|e| e.command.cmd.first().is_some_and(|c| c == name));
        entry
            .unwrap_or_else(|| panic!("no {name} in {menu:?}"))
            .clone()
    };

    let save = favourite(&item_menu(&c, track.menu()).await, "favorites");
    assert!(!save.opens());
    run(&c, &save.command).await;

    let delete = favourite(&item_menu(&c, track.menu()).await, "jivefavorites");
    assert!(delete.opens());
    let action = LmsAction::Menu {
        command: delete.command,
        input: None,
        start: 0,
        count: MENU_PAGE,
    };
    let page = menu_page(&c, action).await;
    assert_eq!(page.items.len(), 2, "{page:?}");
    let confirmed = command(&page.items[1], ActionKind::Go);
    assert_eq!(confirmed.cmd, ["favorites", "delete"]);
    run(&c, &confirmed).await;

    favourite(&item_menu(&c, track.menu()).await, "favorites");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_player_switch_leaves_each_alarm_its_own_state() {
    let bench = bench();
    let player = player(&bench, 11);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    for a in alarms(&c).await {
        c.perform(&LmsAction::AlarmDelete { id: a.id })
            .await
            .unwrap();
    }
    let switch = async |on: &str| {
        let args = ["playerpref", "alarmsEnabled", on].map(String::from);
        c.player_request(args.to_vec()).await.unwrap();
    };
    let spec = |hour: u64, enabled| AlarmSpec {
        time: Duration::from_secs(hour * 3600),
        days: vec![1, 2, 3],
        enabled,
        repeat: true,
        volume: None,
        url: None,
        shuffle: None,
        picked: None,
    };
    let add = async |spec: AlarmSpec| match c.perform(&LmsAction::AlarmAdd(spec)).await {
        Ok(Reply::AlarmId(id)) => id,
        other => panic!("no alarm id: {other:?}"),
    };
    // The time and the own state of an alarm, as LMS has them.
    let stored = async |id: &str| {
        let list = alarms(&c).await;
        let found = list.into_iter().find(|a| a.id == id);
        let spec = found.unwrap_or_else(|| panic!("{id} not listed")).spec;
        (spec.time.as_secs() / 3600, spec.enabled)
    };

    let on = add(spec(6, true)).await;
    let off = add(spec(7, false)).await;
    assert!(c.alarms_enabled().await.unwrap());

    switch("0").await;
    assert!(!c.alarms_enabled().await.unwrap());
    assert_eq!(stored(&on).await, (6, true), "the list ignores the switch");
    let edit = LmsAction::AlarmUpdate {
        id: on.clone(),
        spec: spec(8, true),
    };
    c.perform(&edit).await.unwrap();
    assert!(!c.alarms_enabled().await.unwrap(), "an edit leaves it off");
    switch("1").await;
    assert!(c.alarms_enabled().await.unwrap());
    assert_eq!(stored(&on).await, (8, true));
    assert_eq!(stored(&off).await, (7, false));

    switch("0").await;
    let turn_on = LmsAction::AlarmTurnOn {
        id: off.clone(),
        spec: spec(7, true),
    };
    assert_eq!(c.perform(&turn_on).await.unwrap(), Reply::Done);
    assert!(c.alarms_enabled().await.unwrap());
    assert_eq!(stored(&off).await, (7, true));
    assert_eq!(stored(&on).await, (8, true));

    // LMS turns the switch on by itself for the first alarm of a player only.
    switch("0").await;
    let quiet = add(spec(9, false)).await;
    assert!(!c.alarms_enabled().await.unwrap(), "added off");
    let new = add(spec(10, true)).await;
    assert!(c.alarms_enabled().await.unwrap(), "added on");
    for id in [on, off, quiet, new] {
        c.perform(&LmsAction::AlarmDelete { id }).await.unwrap();
    }
}

/// What `status` says of the alarms of the client's player, and of what the player does.
async fn alarm_status(c: &Client<HyperTransport>) -> serde_json::Value {
    let args = ["status", "-", "1", "alarmData:1"].map(String::from);
    c.player_request(args.to_vec()).await.unwrap()
}

/// Saves the alarm on the settings page as a browser would, at 06:30 every day: a select
/// without a selected option sends its first one, here the empty value of the current playlist.
async fn save_alarm_page(bench: &LmsBench, mac: Mac, id: &str) {
    const PAGE: usize = 4 << 20;
    let web = HyperTransport::new(bench.host(), bench.http_port(), RPC_TIMEOUT);
    let player = mac.to_string().replace(':', "%3A");
    let path = format!("/settings/player/alarm.html?player={player}");
    let page = web.get(&path, PAGE).await.unwrap();
    let page = String::from_utf8_lossy(&page).into_owned();
    let field = format!("name=\"alarmplaylist{id}\"");
    let select = page.split(&field).nth(1).expect("the alarm on the page");
    let select = select.split("</select>").next().unwrap();
    assert!(!select.contains("selected"), "{select}");
    assert!(select.contains("value=\"\""), "{select}");
    let days: String = (0..7).map(|d| format!("&alarmday{id}{d}=1")).collect();
    let save = format!(
        "{path}&saveSettings=1&alarm_id_{id}=1&alarmtime{id}=06%3A30&alarm_enable{id}=1\
         &alarm_repeat{id}=1&alarm_shufflemode{id}=0&alarmplaylist{id}={days}\
         &pref_alarmsEnabled=1&pref_alarmSnoozeMinutes=9&pref_alarmTimeoutMinutes=60\
         &pref_alarmDefaultVolume=50"
    );
    web.get(&save, PAGE).await.unwrap();
}

/// LMS runs a `cli://` alarm as a command, and an unknown one does nothing: only Melosik
/// rings, another player stays as it is. Takes up to 2 minutes: LMS sets alarms to the minute.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn an_alarm_with_the_built_in_sound_does_nothing_on_the_server() {
    const DAY: u64 = 86_400;
    let bench = bench();
    let quiet = player(&bench, 12);
    let playing = player(&bench, 13);
    let clients = [quiet.mac(), playing.mac()].map(|mac| client(&bench, mac));
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    for c in &clients {
        player_connected(c).await;
        for a in alarms(c).await {
            c.perform(&LmsAction::AlarmDelete { id: a.id })
                .await
                .unwrap();
        }
    }
    for args in [
        vec!["playlist", "play", "/music/album/01.flac"],
        vec!["playlist", "repeat", "2"],
    ] {
        let args = args.into_iter().map(String::from).collect();
        clients[1].player_request(args).await.unwrap();
    }

    // The bench LMS and this test both run in UTC.
    let due = ((now() + 15) / 60 + 1) * 60;
    let spec = AlarmSpec {
        time: Duration::from_secs(due % DAY),
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: Some(40),
        url: Some(BUILT_IN_SOUND.into()),
        shuffle: None,
        picked: None,
    };
    // As LMS lists it.
    let mut kept = Vec::new();
    let mut volumes = Vec::new();
    for c in &clients {
        let add = LmsAction::AlarmAdd(spec.clone());
        assert!(matches!(c.perform(&add).await, Ok(Reply::AlarmId(_))));
        let alarm = alarms(c).await.remove(0);
        assert_eq!(alarm.spec.url.as_deref(), Some(BUILT_IN_SOUND));
        assert_eq!(alarm.spec.time, spec.time);
        kept.push(alarm);
        let status = alarm_status(c).await;
        assert_eq!(status["alarm_state"], "set", "{status}");
        assert_eq!(status["alarm_next"], due, "{status}");
        volumes.push(status["mixer volume"].clone());
    }

    let mut states = std::collections::BTreeSet::new();
    while now() < due + 10 {
        for c in &clients {
            states.insert(alarm_status(c).await["alarm_state"].to_string());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert!(!states.contains("\"active\""), "{states:?}");
    for (n, c) in clients.iter().enumerate() {
        let status = alarm_status(c).await;
        assert_eq!(status["alarm_next2"], due + DAY, "{status}");
        assert_eq!(status["mode"], ["stop", "play"][n], "{status}");
        assert_eq!(status["mixer volume"], volumes[n], "{status}");
        assert_eq!(alarms(c).await.remove(0), kept[n]);
    }
    let heard = quiet.read_capture().unwrap().mono();
    assert!(heard.iter().all(|s| *s == 0), "{} frames", heard.len());

    let b = bench.clone();
    tokio::task::spawn_blocking(move || b.restart_lms(RESTART_TIMEOUT))
        .await
        .unwrap()
        .unwrap_or_else(|e| panic!("{e}"));
    let c = &clients[0];
    player_connected(c).await;
    assert_eq!(alarms(c).await.remove(0), kept[0], "after a restart");

    // The page has no entry for this source and shows the current playlist: saving it makes
    // the source so, and leaves the alarm on.
    save_alarm_page(&bench, quiet.mac(), &kept[0].id).await;
    let saved = alarms(c).await.remove(0).spec;
    assert_eq!(saved.time, Duration::from_secs(6 * 3600 + 1800));
    assert_eq!((saved.enabled, saved.repeat), (true, true));
    assert_eq!(saved.url, None);

    player_connected(&clients[1]).await;
    for (c, a) in clients.iter().zip(kept) {
        c.perform(&LmsAction::AlarmDelete { id: a.id })
            .await
            .unwrap();
    }
}

/// Keeps an answer of LMS in `bench-captures/`, next to the build of this test: the unit tests'
/// fixtures come from there.
fn record(name: &str, answer: &serde_json::Value) {
    let Some(target) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.ancestors().nth(3).map(std::path::PathBuf::from))
    else {
        return;
    };
    let dir = target.join("bench-captures");
    let _ = std::fs::create_dir_all(&dir);
    let text = serde_json::json!({ "result": answer }).to_string();
    let _ = std::fs::write(dir.join(name), text + "\n");
}

async fn status(c: &Client<HyperTransport>) -> serde_json::Value {
    let args = ["status", "-", "2", STATUS_TAGS].map(String::from).to_vec();
    c.player_request(args).await.unwrap()
}

async fn request(c: &Client<HyperTransport>, args: &[&str]) {
    let args = args.iter().map(|a| (*a).to_owned()).collect();
    c.player_request(args).await.unwrap();
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_playback_modes_are_set_and_read_back() {
    let bench = bench();
    let player = player(&bench, 40);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, _) = bench_album(&c).await;
    run(&c, &command(&album, ActionKind::Play)).await;
    queue_is(&c, "play", &[A, B, C, D], Some(0)).await;
    pause(&c).await;
    let before = c.now_playing().await.unwrap();
    for repeat in [Repeat::One, Repeat::All, Repeat::Off] {
        done(&c, LmsAction::SetRepeat(repeat)).await;
        let np = c.now_playing().await.unwrap();
        assert_eq!(np.repeat, Some(repeat));
        assert_eq!(np.shuffle, Some(Shuffle::Off));
        assert_eq!(np.playlist_timestamp, before.playlist_timestamp, "repeat");
        record(&format!("status_repeat_{repeat:?}.json"), &status(&c).await);
    }
    // The same value twice: LMS shuffles again, and stamps the playlist again.
    let mut stamp = before.playlist_timestamp;
    for shuffle in [
        Shuffle::Tracks,
        Shuffle::Tracks,
        Shuffle::Albums,
        Shuffle::Off,
        Shuffle::Off,
    ] {
        // LMS stamps in whole seconds here.
        tokio::time::sleep(Duration::from_millis(1100)).await;
        done(&c, LmsAction::SetShuffle(shuffle)).await;
        let np = c.now_playing().await.unwrap();
        assert_eq!(np.shuffle, Some(shuffle));
        assert_eq!(np.repeat, Some(Repeat::Off));
        assert!(np.playlist_timestamp > stamp, "{shuffle:?}: {np:?}");
        stamp = np.playlist_timestamp;
        record(
            &format!("status_shuffle_{shuffle:?}.json"),
            &status(&c).await,
        );
    }
    queue_is(&c, "shuffle off", &[A, B, C, D], Some(0)).await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_radio_is_told_from_a_track() {
    let bench = bench();
    let player = player(&bench, 41);
    let c = client(&bench, player.mac());
    player_connected(&c).await;

    let radio = FakeRadio::serve(Program::silence(16000)).unwrap();
    // Docker's embedded DNS resolves a container by its id, which is its hostname.
    let me = std::fs::read_to_string("/etc/hostname").unwrap();
    let url = format!("http://{}:{}/stream", me.trim(), radio.port());
    request(&c, &["playlist", "play", &url]).await;
    mode_is(&c, "radio", PlayMode::Play).await;
    let live = c.now_playing().await.unwrap().track.unwrap();
    record("status_radio.json", &status(&c).await);
    assert!(live.is_live(), "{live:?}");

    let (album, _) = bench_album(&c).await;
    run(&c, &command(&album, ActionKind::Play)).await;
    queue_is(&c, "play", &[A, B, C, D], Some(0)).await;
    let file = c.now_playing().await.unwrap().track.unwrap();
    record("status_file.json", &status(&c).await);
    assert!(!file.is_live(), "{file:?}");

    // LMS gives its own files over HTTP: a remote track with a length.
    let id = file.id.unwrap();
    let url = format!(
        "http://{}:{}/music/{id}/download.flac",
        bench.host(),
        bench.http_port()
    );
    request(&c, &["playlist", "play", &url]).await;
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    let remote = loop {
        let np = c.now_playing().await.unwrap();
        let track = np.track.filter(|t| t.id.is_some_and(|id| id < 0));
        if let Some(track) = track.filter(|t| t.duration.is_some_and(|d| !d.is_zero())) {
            break track;
        }
        let shown = status(&c).await;
        assert!(tokio::time::Instant::now() < deadline, "{shown}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    record("status_remote_track.json", &status(&c).await);
    assert!(!remote.is_live(), "{remote:?}");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_sync_group_shares_its_playback_modes() {
    let bench = bench();
    let (first, second) = (player(&bench, 42), player(&bench, 43));
    let (c1, c2) = (client(&bench, first.mac()), client(&bench, second.mac()));
    player_connected(&c1).await;
    player_connected(&c2).await;
    let (album, _) = bench_album(&c1).await;
    run(&c1, &command(&album, ActionKind::Play)).await;
    queue_is(&c1, "play", &[A, B, C, D], Some(0)).await;
    request(&c1, &["sync", &second.mac().to_string()]).await;
    queue_is(&c2, "in the group", &[A, B, C, D], Some(0)).await;
    pause(&c1).await;

    LocalSet::new()
        .run_until(async {
            let mut rx1 = cometd(&bench, first.mac());
            let mut rx2 = cometd(&bench, second.mac());
            wait_for(&mut rx1, "a first status", |s| {
                s.now_playing.as_ref().is_some_and(|np| np.tracks == 4)
            })
            .await;
            wait_for(&mut rx2, "a first status", |s| {
                s.now_playing.as_ref().is_some_and(|np| np.tracks == 4)
            })
            .await;
            let mut seen = Vec::new();
            // One mode at a time: a status told for one would carry the other.
            for (from, sender) in [("first", &c1), ("second", &c2)] {
                for (action, repeat, shuffle) in [
                    (LmsAction::SetRepeat(Repeat::All), Repeat::All, Shuffle::Off),
                    (
                        LmsAction::SetShuffle(Shuffle::Tracks),
                        Repeat::All,
                        Shuffle::Tracks,
                    ),
                    (
                        LmsAction::SetShuffle(Shuffle::Off),
                        Repeat::All,
                        Shuffle::Off,
                    ),
                    (LmsAction::SetRepeat(Repeat::Off), Repeat::Off, Shuffle::Off),
                ] {
                    let what = format!("{action:?}");
                    done(sender, action).await;
                    let asked = tokio::time::Instant::now();
                    for c in [&c1, &c2] {
                        let np = c.now_playing().await.unwrap();
                        assert_eq!((np.repeat, np.shuffle), (Some(repeat), Some(shuffle)));
                    }
                    for (who, rx) in [("first", &mut rx1), ("second", &mut rx2)] {
                        let left = Duration::from_secs(8).saturating_sub(asked.elapsed());
                        let told = tokio::time::timeout(
                            left,
                            rx.wait_for(|s| {
                                s.now_playing.as_ref().is_some_and(|np| {
                                    (np.repeat, np.shuffle) == (Some(repeat), Some(shuffle))
                                })
                            }),
                        )
                        .await
                        .is_ok_and(|r| r.is_ok());
                        seen.push(serde_json::json!({
                            "from": from, "to": who, "set": what, "told": told,
                            "after_ms": asked.elapsed().as_millis() as u64,
                        }));
                    }
                }
            }
            record("sync_group_pushes.json", &serde_json::json!(seen));
            for push in &seen {
                assert_eq!(push["told"], true, "{push}");
            }
        })
        .await;
    request(&c1, &["sync", "-"]).await;
}

fn powered(on: bool, playing: bool) -> impl FnMut(&LmsState) -> bool {
    move |s| {
        s.now_playing
            .as_ref()
            .is_some_and(|np| np.power == Some(on) && (np.mode == PlayMode::Play) == playing)
    }
}

/// Plays the second track of the bench album at 15 s, then puts the power off.
async fn off_in_the_second_track(c: &Client<HyperTransport>, play: &MenuCommand) {
    c.power(true).await.unwrap();
    run(c, play).await;
    queue_is(c, "play", &[A, B, C, D], Some(0)).await;
    settle_in_the_second_track(c, async || {
        playing_from(c, Duration::from_millis(1)).await;
        // Far from the end: squeezelite has decoded this 30 s track about 10 s before it ends, and
        // LMS then drops a paused track it has been asked to seek in for the next one.
        done(c, LmsAction::Seek(Duration::from_secs(8))).await;
        // Past the seek: LMS stops what still buffers instead of pausing it.
        playing_from(c, Duration::from_secs(10)).await;
    })
    .await;
    c.power(false).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let np = c.now_playing().await.unwrap();
    assert_eq!((np.power, np.mode), (Some(false), PlayMode::Stop));
}

async fn playing_from(c: &Client<HyperTransport>, elapsed: Duration) {
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        let np = c.now_playing().await.unwrap();
        if np.mode == PlayMode::Play && np.elapsed >= elapsed {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "{np:?}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_power_goes_both_ways_through_cometd() {
    let bench = bench();
    let player = player(&bench, 44);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, _) = bench_album(&c).await;
    let play = command(&album, ActionKind::Play);
    LocalSet::new()
        .run_until(async {
            let mut rx = cometd(&bench, player.mac());
            run(&c, &play).await;
            wait_for(&mut rx, "music", powered(true, true)).await;
            playing_from(&c, Duration::from_secs(3)).await;

            // As another controller does it.
            request(&c, &["power", "0"]).await;
            let asked = tokio::time::Instant::now();
            wait_for(&mut rx, "power off", powered(false, false)).await;
            assert!(
                asked.elapsed() < Duration::from_secs(4),
                "{:?}",
                asked.elapsed()
            );

            c.power(true).await.unwrap();
            wait_for(&mut rx, "music again", powered(true, true)).await;
            playing_from(&c, Duration::from_secs(3)).await;

            c.power(false).await.unwrap();
            wait_for(&mut rx, "power off again", powered(false, false)).await;
            c.power_on_silently().await.unwrap();
            wait_for(&mut rx, "power on in silence", powered(true, false)).await;
        })
        .await;
}

/// The table of docs/software/lms.md, "Power". Each row: the power, whether it plays, the track
/// and whether it goes on from where it was.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn what_starts_the_music_in_standby() {
    let bench = bench();
    let player = player(&bench, 45);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, _) = bench_album(&c).await;
    let play = command(&album, ActionKind::Play);
    assert_eq!(play.cmd, ["playlistcontrol"], "{play:?}");
    let menu = |command: &MenuCommand| ItemMenuRequests::default().run(command).action;
    let shuffle = |mode: &str| {
        menu(&MenuCommand {
            cmd: ["playlist", "shuffle", mode].map(String::from).to_vec(),
            params: Vec::new(),
            paged: false,
            next_window: None,
        })
    };
    let one = |action: LmsAction| (format!("{action:?}"), vec![action]);
    let mut seen = Vec::new();
    for woken in [false, true] {
        for (name, actions) in [
            one(LmsAction::Play),
            one(LmsAction::Next),
            one(LmsAction::QueuePlay(2)),
            one(LmsAction::Previous),
            one(LmsAction::Seek(Duration::from_secs(12))),
            ("cmd:load".to_owned(), vec![menu(&play)]),
            ("shuffled".to_owned(), vec![shuffle("1"), menu(&play)]),
        ] {
            done(&c, shuffle("0")).await;
            off_in_the_second_track(&c, &play).await;
            if woken {
                c.power_on_silently().await.unwrap();
            }
            for action in actions {
                done(&c, action).await;
            }
            tokio::time::sleep(Duration::from_secs(4)).await;
            let np = c.now_playing().await.unwrap();
            let row = (
                woken,
                name,
                np.power == Some(true),
                np.mode == PlayMode::Play,
                queue(&c).await.current,
                np.elapsed >= Duration::from_secs(8),
            );
            eprintln!("{row:?} {:?}", np.elapsed);
            seen.push(row);
        }
    }
    let row = |woken, action: &str, on, plays, track, goes_on| {
        (woken, action.to_owned(), on, plays, Some(track), goes_on)
    };
    assert_eq!(
        seen,
        [
            row(false, "Play", true, true, 1, false),
            row(false, "Next", true, true, 2, false),
            row(false, "QueuePlay(2)", true, true, 2, false),
            row(false, "Previous", true, true, 0, false),
            row(false, "Seek(12s)", false, false, 1, true),
            row(false, "cmd:load", true, true, 0, false),
            row(false, "shuffled", true, true, 0, false),
            row(true, "Play", true, true, 1, true),
            row(true, "Next", true, true, 2, false),
            row(true, "QueuePlay(2)", true, true, 2, false),
            row(true, "Previous", true, false, 1, false),
            row(true, "Seek(12s)", true, false, 1, true),
            row(true, "cmd:load", true, true, 0, false),
            row(true, "shuffled", true, true, 0, false),
        ]
    );
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn an_lms_alarm_in_standby_gives_the_standby_back() {
    const DAY: u64 = 86_400;
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    let state_is = async |c: &Client<HyperTransport>, state: &str, power: u8, for_s: u64| {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(for_s);
        loop {
            let status = alarm_status(c).await;
            if status["alarm_state"] == state && status["power"] == power {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "not {state} with power {power}: {status}"
            );
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    };
    let bench = bench();
    let player = player(&bench, 46);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let (album, _) = bench_album(&c).await;
    run(&c, &command(&album, ActionKind::Play)).await;
    pause(&c).await;
    c.power(false).await.unwrap();

    // The bench LMS and this test both run in UTC.
    let due = ((now() + 15) / 60 + 1) * 60;
    let spec = AlarmSpec {
        time: Duration::from_secs(due % DAY),
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: Some(40),
        url: None,
        shuffle: None,
        picked: None,
    };
    let Reply::AlarmId(id) = c.perform(&LmsAction::AlarmAdd(spec)).await.unwrap() else {
        panic!("no alarm id");
    };
    state_is(&c, "set", 0, 5).await;
    state_is(&c, "active", 1, due + 20 - now()).await;
    c.answer_alarm(false).await.unwrap();
    state_is(&c, "set", 0, 5).await;
    assert_ne!(c.now_playing().await.unwrap().mode, PlayMode::Play);
    done(&c, LmsAction::AlarmDelete { id }).await;
}

async fn found(c: &Client<HyperTransport>, category: SearchCategory, words: &str) -> Found {
    let words = words.into();
    let asked = c.perform(&LmsAction::Found { category, words }).await;
    match asked {
        Ok(Reply::Found(found)) => found,
        other => panic!("{category:?} not counted: {other:?}"),
    }
}

/// The names of the rows that `command` finds, the row that stands for them all aside.
async fn results(c: &Client<HyperTransport>, command: &MenuCommand, words: &str) -> Vec<String> {
    let mut names = Vec::new();
    loop {
        let action = LmsAction::Menu {
            command: command.clone(),
            input: Some(words.into()),
            start: u32::try_from(names.len()).unwrap(),
            count: MENU_PAGE,
        };
        let page = menu_page(c, action).await;
        if page.says_empty() {
            break;
        }
        let read = page.items.len();
        names.extend(page.items.into_iter().map(|item| item.text));
        if read == 0 || names.len() >= page.total as usize {
            break;
        }
    }
    names.retain(|name| name != "All Songs");
    names
}

/// Waits for the search to find the saved playlist. LMS does not index a playlist when it is
/// saved, only at a scan or when it is renamed, and then a second later.
async fn saved_is_indexed(c: &Client<HyperTransport>) {
    let args = ["playlists", "0", "50"].map(String::from).to_vec();
    let answer = c.server_request(args).await.unwrap();
    let mut lists = answer["playlists_loop"].as_array().into_iter().flatten();
    let saved = lists.find(|p| p["playlist"] == SAVED).expect("not saved");
    let id = format!("playlist_id:{}", saved["id"].to_string().replace('"', ""));
    let name = format!("newname:{SAVED}");
    let args = ["playlists", "rename", &id, &name].map(String::from);
    c.server_request(args.to_vec()).await.unwrap();
    for _ in 0..40 {
        if found(c, SearchCategory::Playlists, SAVED).await.count == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("{SAVED} is not found");
}

/// The list the home search opens for a category.
fn category_list(category: SearchCategory) -> MenuCommand {
    let mode = match category {
        SearchCategory::Artists => "artists",
        SearchCategory::Albums => "albums",
        SearchCategory::Tracks => "tracks",
        SearchCategory::Playlists => "playlists",
    };
    let params = [("mode", mode), ("search", TAGGED_INPUT), ("menu", "1")];
    MenuCommand {
        cmd: ["browselibrary", "items"].map(String::from).to_vec(),
        params: params.map(|(k, v)| (k.into(), v.into())).to_vec(),
        paged: true,
        next_window: None,
    }
}

const CATEGORIES: [SearchCategory; 4] = [
    SearchCategory::Artists,
    SearchCategory::Albums,
    SearchCategory::Tracks,
    SearchCategory::Playlists,
];

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_home_search_counts_what_its_lists_hold() {
    let bench = bench();
    let player = player(&bench, 48);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let root = LmsAction::RootMenu {
        start: 0,
        count: MENU_PAGE,
    };
    let root = menu_page(&c, root).await;
    let search = |i: &MenuItem| i.id.as_deref() == Some("globalSearch");
    assert!(root.items.iter().any(search), "no search row in {root:?}");

    for words in [
        "Núñez",
        "nunez",
        "Été à Zürich",
        "grüße aus köln",
        "\"Grüße\" aus",
        "Clicks",
        "l'été",
        "dfat",
    ] {
        for category in CATEGORIES {
            let found = found(&c, category, words).await;
            let rows = results(&c, &category_list(category), words).await;
            assert_eq!(found.count as usize, rows.len(), "{category:?} {words}");
        }
    }

    let artist = found(&c, SearchCategory::Artists, "ensemble nunez").await;
    let ensemble = "Ensemble Ørjan Núñez";
    assert_eq!((artist.count, artist.first.as_deref()), (1, Some(ensemble)));
    assert_eq!(found(&c, SearchCategory::Tracks, B).await.count, 1);
    let quoted = found(&c, SearchCategory::Tracks, "\"Grüße\" aus").await;
    assert_eq!(quoted.count, 1, "spaces and quotes");
    for category in CATEGORIES {
        assert_eq!(found(&c, category, "dfat").await.count, 0, "{category:?}");
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_search_rows_of_my_music_find_an_artist_an_album_a_song_and_a_playlist() {
    let bench = bench();
    let player = player(&bench, 49);
    let c = client(&bench, player.mac());
    player_connected(&c).await;
    let first = playlist_folder_set(&c).await;
    whole_lists(&c).await;
    saved_is_indexed(&c).await;

    let rows = menu_page(
        &c,
        LmsAction::Menu {
            command: root_list(&c, "myMusicSearch").await,
            input: None,
            start: 0,
            count: MENU_PAGE,
        },
    )
    .await;
    for (name, words, expected) in [
        ("Artists", "nunez", ARTIST),
        ("Albums", "ete a zurich", "Été à Zürich"),
        ("Songs", "koln", B),
        ("Playlists", "whole", SAVED),
    ] {
        let row = rows.items.iter().find(|i| i.text == name);
        let row = row.unwrap_or_else(|| panic!("no {name} in {rows:?}"));
        let (_, command) = row.search().unwrap_or_else(|| panic!("no field: {row:?}"));
        let names = results(&c, command, words).await;
        assert!(
            names.iter().any(|n| n.contains(expected)),
            "{name}: {names:?}"
        );
        let none = results(&c, command, "dfat").await;
        assert!(none.is_empty(), "{name}: {none:?}");
    }
    let saved = found(&c, SearchCategory::Playlists, "whole list").await;
    assert_eq!((saved.count, saved.first.as_deref()), (1, Some(SAVED)));
    delete_whole_lists(&c, &first).await;
}
