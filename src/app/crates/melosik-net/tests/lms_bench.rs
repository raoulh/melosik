//! The controller against a real LMS and a reference squeezelite. Ignored by default: run by
//! `bin/test <worktree> lms_bench`, which starts the bench, and fails when the bench is missing.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{
    ActionKind, AlarmSpec, ConnectionState, LmsAction, LmsAlarm, MENU_PAGE, Mac, MenuCommand,
    MenuItem, MenuPage, PlayMode,
};
use melosik_lms::client::Reply;
use melosik_lms::{Backoff, Client, RpcError, Transport, TransportError};
use melosik_net::transport::MAX_REPLY;
use melosik_net::{HyperTransport, LmsState, run_cometd};
use melosik_testkit::{LmsBench, ReferencePlayer};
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
    const BUILT_IN: &str = "cli://melosik__builtin";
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
        url: Some(BUILT_IN.into()),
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
        assert_eq!(alarm.spec.url.as_deref(), Some(BUILT_IN));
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
