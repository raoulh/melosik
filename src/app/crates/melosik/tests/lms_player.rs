//! The melosik binary as a player of the bench LMS, writing to the file output. Ignored by
//! default: run by `bin/test <worktree> lms_bench`, which starts the bench.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use jiff::tz::TimeZone;
use melosik::alarm::{AlarmHandle, AlarmLink, TellAlarm, server_news, spawn};
use melosik::kept_pause::KeptPause;
use melosik::knob::Knob;
use melosik::power::Standby;
use melosik_alarm::AlarmInput;
use melosik_core::{
    ActionKind, AlarmSpec, BUILT_IN_SOUND, CURRENT_PLAYLIST, LmsAction, LmsAlarm, MENU_PAGE, Mac,
    MenuItem, MenuPage, NowPlaying, PlayMode, PlayerCommand, ServerAddress, ServerAlarm,
    ServerAlarmState, ServerTarget,
};
use melosik_linux::file_output::{Monotonic, RealTime};
use melosik_lms::client::Reply;
use melosik_lms::discovery::DISCOVERY_PORT;
use melosik_lms::{Client, RpcError, Transport, TransportError};
use melosik_net::{Download, HyperTransport, LmsState, TrackError, run_cometd};
use melosik_player::{EngineCommand, EngineStatus};
use melosik_testkit::pcm::{self, Capture, RawFormat, Search, Width};
use melosik_testkit::squeezelite::{Bits, PlayerOptions};
use melosik_testkit::stamps::{self, Block, Stamped, StampedOffset, Window, stamped_offset};
use melosik_testkit::{FakeRadio, LmsBench, Program, ReferencePlayer};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::Instant;

const RPC_TIMEOUT: Duration = Duration::from_secs(10);
const PLAYER_TIMEOUT: Duration = Duration::from_secs(60);
const RESTART_TIMEOUT: Duration = Duration::from_secs(120);
const EVENT_TIMEOUT: Duration = Duration::from_secs(30);
// A whole 30 s bench track, in case the server ignores the seek.
const TRACK_TIMEOUT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(250);
// After an LMS restart the first write waits for LMS to answer STMl with its start command.
const GROW_TIMEOUT: Duration = EVENT_TIMEOUT;
const NAME: &str = "Melosik bench";
/// In a folder that does not exist: the file cannot be created.
const UNPLUGGED: &str = "card/out.raw";

struct Player {
    child: Child,
    dir: TempDir,
    mac: Mac,
}

impl Player {
    fn start(bench: &LmsBench, last: u8) -> Self {
        Self::start_with(bench, last, "")
    }

    /// `audio` is added to the `[audio]` table.
    fn start_with(bench: &LmsBench, last: u8, audio: &str) -> Self {
        Self::launch(bench, last, tempfile::tempdir().unwrap(), audio)
    }

    /// Also records when each write is heard, beside the capture.
    fn start_stamped(bench: &LmsBench, last: u8) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let audio = format!("file_stamps = {:?}", dir.path().join("out.rec"));
        Self::launch(bench, last, dir, &audio)
    }

    /// Its output cannot be opened before `plug`.
    fn start_unplugged(bench: &LmsBench, last: u8) -> Self {
        Self::launch_to(bench, last, tempfile::tempdir().unwrap(), UNPLUGGED, "")
    }

    fn plug(&self) {
        let card = self.dir.path().join(UNPLUGGED);
        std::fs::create_dir(card.parent().unwrap()).unwrap();
    }

    fn launch(bench: &LmsBench, last: u8, dir: TempDir, audio: &str) -> Self {
        Self::launch_to(bench, last, dir, "out.raw", audio)
    }

    fn launch_to(bench: &LmsBench, last: u8, dir: TempDir, out: &str, audio: &str) -> Self {
        let mac = Mac([0x02, 0x00, 0x00, 0x00, 0x29, last]);
        let config = dir.path().join("melosik.toml");
        let text = format!(
            "version = 1\n[player]\nname = {NAME:?}\nmac = \"{mac}\"\n\
             [server]\nhost = {:?}\n[audio]\noutput = \"file:{}\"\n{audio}\n\
             [paths]\ndata_dir = {:?}\ncache_dir = {:?}\n[log]\nlevel = \"info\"\n",
            bench.host(),
            dir.path().join(out).display(),
            dir.path().join("data"),
            dir.path().join("cache"),
        );
        std::fs::write(&config, text).unwrap();
        let log = File::create(dir.path().join("melosik.log")).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_melosik"))
            .arg("--config")
            .arg(&config)
            .env_remove("MELOSIK_FAULT")
            .env_remove("RUST_LOG")
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        Self { child, dir, mac }
    }

    fn written(&self) -> u64 {
        std::fs::metadata(self.out()).map_or(0, |m| m.len())
    }

    fn out(&self) -> PathBuf {
        self.dir.path().join("out.raw")
    }

    fn stamps(&self) -> PathBuf {
        self.dir.path().join("out.rec")
    }

    /// Same place as the reference capture: `<cargo target>/bench-captures/<mac>/`, mounted
    /// from the host.
    fn keep_capture(&self) {
        // <target>/<profile>/deps/<test binary>
        let Some(target) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.ancestors().nth(3).map(PathBuf::from))
        else {
            return;
        };
        let dir = target
            .join("bench-captures")
            .join(self.mac.to_string().replace(':', ""));
        let dest = dir.join("melosik.pcm");
        if std::fs::create_dir_all(&dir).is_ok() && std::fs::copy(self.out(), &dest).is_ok() {
            eprintln!("melosik capture kept: {}", dest.display());
        }
        if self.stamps().exists() {
            let _ = std::fs::copy(self.stamps(), dir.join("melosik.rec"));
        }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("melosik.log")).unwrap_or_default()
    }

    fn alive(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if std::thread::panicking() {
            self.keep_capture();
            eprintln!("--- melosik log ---\n{}", self.log());
        }
    }
}

fn bench() -> LmsBench {
    LmsBench::from_env().unwrap_or_else(|e| panic!("LMS bench: {e}"))
}

/// The bench server as a server set in the config.
fn on_bench(bench: &LmsBench) -> tokio::sync::watch::Receiver<ServerTarget> {
    let target = ServerTarget {
        address: Some(ServerAddress {
            host: bench.host().to_owned(),
            port: bench.http_port(),
        }),
        answered: None,
    };
    tokio::sync::watch::channel(target).1
}

fn client(bench: &LmsBench, mac: Mac) -> Client<HyperTransport> {
    Client::new(
        HyperTransport::new(bench.host(), bench.http_port(), RPC_TIMEOUT),
        mac,
    )
}

async fn request(c: &Client<HyperTransport>, args: &[&str]) {
    let args = args.iter().map(|a| (*a).to_owned()).collect();
    c.player_request(args).await.unwrap();
}

/// Polls `serverstatus` until LMS lists the player as connected, and returns its entry.
async fn seen(c: &Client<HyperTransport>) -> Value {
    let id = c.player().to_string();
    let deadline = Instant::now() + PLAYER_TIMEOUT;
    loop {
        let args = ["serverstatus", "0", "50"].map(String::from).to_vec();
        if let Ok(r) = c.server_request(args).await {
            let players = r["players_loop"].as_array().cloned().unwrap_or_default();
            if let Some(p) = players
                .into_iter()
                .find(|p| p["playerid"] == id.as_str() && p["connected"] == 1)
            {
                return p;
            }
        }
        assert!(Instant::now() < deadline, "player {id} not seen by LMS");
        tokio::time::sleep(POLL).await;
    }
}

async fn until(
    c: &Client<HyperTransport>,
    what: &str,
    timeout: Duration,
    pred: impl Fn(&NowPlaying) -> bool,
) -> NowPlaying {
    let deadline = Instant::now() + timeout;
    loop {
        let np = c.now_playing().await.unwrap();
        if pred(&np) {
            return np;
        }
        assert!(
            Instant::now() < deadline,
            "no {what} after {timeout:?}: {np:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}

fn playing(np: &NowPlaying) -> bool {
    np.mode == PlayMode::Play && np.elapsed > Duration::ZERO
}

fn title(np: &NowPlaying) -> &str {
    np.track.as_ref().map_or("", |t| t.title.as_str())
}

/// The file grows within `GROW_TIMEOUT`: the first write after a start or a reconnect can come
/// well after LMS reports playback on a slow host.
async fn grows(player: &Player) -> bool {
    let before = player.written();
    let deadline = Instant::now() + GROW_TIMEOUT;
    loop {
        tokio::time::sleep(POLL).await;
        if player.written() > before {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
    }
}

/// Nothing is written during a full second: a negative needs a window. A slow host cannot
/// make a regression pass, only fail it spuriously.
async fn flat(player: &Player) -> bool {
    let before = player.written();
    tokio::time::sleep(Duration::from_secs(1)).await;
    player.written() == before
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_player_is_seen_and_plays_a_requested_track_to_the_file() {
    let bench = bench();
    let player = Player::start(&bench, 1);
    let c = client(&bench, player.mac);
    let entry = seen(&c).await;
    assert_eq!(entry["name"], NAME, "{entry}");
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    let np = until(&c, "playback", EVENT_TIMEOUT, playing).await;
    assert_eq!(title(&np), "Première lueur");
    assert!(grows(&player).await, "{:?} does not grow", player.out());
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn pause_resume_stop_and_volume_reach_the_player() {
    let bench = bench();
    let player = Player::start(&bench, 2);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    until(&c, "playback", EVENT_TIMEOUT, playing).await;

    request(&c, &["pause", "1"]).await;
    until(&c, "pause", EVENT_TIMEOUT, |np| np.mode == PlayMode::Pause).await;
    // The first second drains what the output had already taken.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(flat(&player).await, "the file grows while paused");

    request(&c, &["pause", "0"]).await;
    until(&c, "resume", EVENT_TIMEOUT, playing).await;
    assert!(grows(&player).await, "the file does not grow after resume");

    request(&c, &["mixer", "volume", "37"]).await;
    until(&c, "volume 37", EVENT_TIMEOUT, |np| np.volume == Some(37)).await;

    request(&c, &["stop"]).await;
    until(&c, "stop", EVENT_TIMEOUT, |np| np.mode == PlayMode::Stop).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(flat(&player).await, "the file grows after stop");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_power_off_silences_the_player_without_a_complaint() {
    let bench = bench();
    let mut player = Player::start(&bench, 77);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    until(&c, "playback", EVENT_TIMEOUT, playing).await;
    let started = player.log().len();

    for _ in 0..2 {
        assert!(
            grows(&player).await,
            "the file does not grow with the power on"
        );
        request(&c, &["power", "0"]).await;
        until(&c, "power off", EVENT_TIMEOUT, |np| np.power == Some(false)).await;
        // The first second drains what the output had already taken.
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(flat(&player).await, "the file grows with the power off");

        request(&c, &["power", "1"]).await;
        until(&c, "resume", EVENT_TIMEOUT, playing).await;
    }
    assert!(player.alive());
    let log = player.log();
    let bad: Vec<&str> = log[started..]
        .lines()
        .filter(|l| l.contains("WARN") || l.contains("ERROR"))
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The values of `name` logged so far, in order.
fn logged(player: &Player, name: &str) -> Vec<String> {
    let log = plain(&player.log());
    let name = format!("{name}=");
    let values = log.lines().map(|l| field(l, &name));
    values.filter(|v| !v.is_empty()).collect()
}

async fn logs(player: &Player, name: &str, last: &str) {
    let deadline = Instant::now() + EVENT_TIMEOUT;
    while logged(player, name).last().map(String::as_str) != Some(last) {
        let seen = logged(player, name);
        assert!(Instant::now() < deadline, "no {name}={last}: {seen:?}");
        tokio::time::sleep(POLL).await;
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_power_of_lms_puts_the_app_in_standby_and_out_of_it() {
    let bench = bench();
    let dir = tempfile::tempdir().unwrap();
    let light = dir.path().join("light");
    std::fs::create_dir(&light).unwrap();
    std::fs::write(light.join("max_brightness"), "200\n").unwrap();
    std::fs::write(light.join("brightness"), "50\n").unwrap();
    // The night is kept half a day away, for the views to be those of the day.
    let hour = jiff::Zoned::now().hour();
    let (from, to) = ((hour + 11) % 24, (hour + 13) % 24);
    let tables = format!(
        "[backlight]\npath = {light:?}\n[night]\nfrom = \"{from:02}:00\"\nto = \"{to:02}:00\"\n"
    );
    let player = Player::launch(&bench, 79, dir, &tables);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["power", "1"]).await;
    logs(&player, "view", "Awake").await;

    for _ in 0..2 {
        request(&c, &["power", "0"]).await;
        logs(&player, "standby", "true").await;
        logs(&player, "view", "OffDay").await;
        request(&c, &["power", "1"]).await;
        logs(&player, "standby", "false").await;
        logs(&player, "view", "Awake").await;
    }

    let level = std::fs::read_to_string(light.join("brightness")).unwrap();
    assert_eq!(level.trim(), "200");
    let kept = std::fs::read_to_string(player.dir.path().join("data/backlight")).unwrap();
    assert_eq!(kept, "100\n");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_next_track_follows_the_end_of_the_first() {
    let bench = bench();
    let player = Player::start(&bench, 3);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
    let first = until(&c, "playback and the next cover", EVENT_TIMEOUT, |np| {
        playing(np) && np.next_cover.is_some()
    })
    .await;
    request(&c, &["time", "26"]).await;
    let np = until(&c, "the second track", TRACK_TIMEOUT, |np| {
        np.index == Some(1) && playing(np)
    })
    .await;
    assert_eq!(np.track.as_ref().unwrap().cover, first.next_cover);
    assert_eq!(np.next_cover, None, "the last track");
    assert_eq!(title(&np), "Grüße aus Köln");
    assert!(grows(&player).await, "the second track writes nothing");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_track_lms_cannot_open_is_told_once_and_the_queue_goes_on() {
    const LOGGED: &str = "LMS cannot play a track";
    let bench = bench();
    let player = Player::start(&bench, 80);
    let c = client(&bench, player.mac);
    seen(&c).await;
    let (lms, mut state) = watch::channel(LmsState::default());
    let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
    let transport = HyperTransport::new(bench.host(), bench.http_port(), hold);
    let backoff = melosik_lms::Backoff::new(Duration::from_millis(500), Duration::from_secs(5));
    let mut tasks = JoinSet::new();
    tasks.spawn(run_cometd(transport, player.mac, backoff, lms, |_| {}));
    let subscribed = state.wait_for(|s| s.now_playing.is_some());
    let subscribed = tokio::time::timeout(EVENT_TIMEOUT, subscribed).await;
    drop(subscribed.expect("no status").unwrap());

    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/absent.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
    let failed = state.wait_for(|s| s.track_error.is_some());
    let failed = tokio::time::timeout(TRACK_TIMEOUT, failed).await;
    let error = failed.expect("no error").unwrap().track_error.clone();
    assert_eq!(
        error,
        Some(TrackError {
            count: 1,
            title: None
        })
    );

    let deadline = Instant::now() + EVENT_TIMEOUT;
    while !player.log().contains(LOGGED) {
        assert!(Instant::now() < deadline, "the app logs no error");
        tokio::time::sleep(POLL).await;
    }
    let log = player.log();
    assert_eq!(log.matches(LOGGED).count(), 1);
    assert!(!log.contains("absent"), "the log names the track");

    request(&c, &["time", "26"]).await;
    let np = until(&c, "the track after it", TRACK_TIMEOUT, |np| {
        np.index == Some(2) && playing(np)
    })
    .await;
    assert_eq!(title(&np), "Grüße aus Köln");
}

fn written_unplugged(player: &Player) -> u64 {
    std::fs::metadata(player.dir.path().join(UNPLUGGED)).map_or(0, |m| m.len())
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_missing_output_keeps_the_queue_and_silences_lms_once() {
    const SILENCED: &str = "output missing for";
    let bench = bench();
    let player = Player::start_unplugged(&bench, 101);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
    let asked = Instant::now();
    let deadline = asked + EVENT_TIMEOUT;
    let mut played = false;
    loop {
        let np = c.now_playing().await.unwrap();
        assert!(np.index.is_none_or(|i| i == 0), "the queue moved: {np:?}");
        assert_eq!(np.elapsed, Duration::ZERO, "{np:?}");
        if played && np.mode != PlayMode::Play {
            break;
        }
        played |= np.mode == PlayMode::Play;
        assert!(Instant::now() < deadline, "never silenced: {np:?}");
        tokio::time::sleep(POLL).await;
    }
    // The count starts once the track is decoded, after the request.
    let waited = asked.elapsed();
    assert!(waited > Duration::from_secs(9), "silenced after {waited:?}");

    player.plug();
    let deadline = Instant::now() + EVENT_TIMEOUT;
    while !player.log().contains("audio output available") {
        assert!(Instant::now() < deadline, "the output never comes back");
        tokio::time::sleep(POLL).await;
    }
    tokio::time::sleep(Duration::from_secs(5)).await;
    let np = c.now_playing().await.unwrap();
    assert_ne!(np.mode, PlayMode::Play, "the music starts by itself");
    assert_eq!(np.index, Some(0));
    assert_eq!(written_unplugged(&player), 0);
    assert_eq!(player.log().matches(SILENCED).count(), 1);

    request(&c, &["play"]).await;
    let np = until(&c, "playback", EVENT_TIMEOUT, playing).await;
    assert_eq!((np.index, title(&np)), (Some(0), "Première lueur"));
    assert!(written_unplugged(&player) > 0);
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_track_starts_when_its_output_comes_within_the_limit() {
    let bench = bench();
    let player = Player::start_unplugged(&bench, 102);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
    let np = until(&c, "a held track", EVENT_TIMEOUT, |np| {
        np.mode == PlayMode::Play
    })
    .await;
    assert_eq!(np.elapsed, Duration::ZERO);
    player.plug();
    let np = until(&c, "playback", EVENT_TIMEOUT, |np| {
        assert_eq!(np.mode, PlayMode::Play, "silenced: {np:?}");
        playing(np)
    })
    .await;
    assert_eq!((np.index, title(&np)), (Some(0), "Première lueur"));
    assert!(
        np.elapsed < Duration::from_secs(5),
        "not from its start: {np:?}"
    );
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_group_plays_on_without_the_member_whose_output_is_missing() {
    let bench = bench();
    let own = Player::start_unplugged(&bench, 103);
    let reference = ReferencePlayer::start(&bench, reference_mac(103), PLAYER_TIMEOUT).unwrap();
    let c = client(&bench, own.mac);
    let c_ref = client(&bench, reference.mac());
    seen(&c).await;
    seen(&c_ref).await;
    request(&c, &["sync", &reference.mac().to_string()]).await;
    let _unsync = Undo::unsync(&bench, own.mac);
    let members = sync_members(&c).await;
    assert!(
        members.contains(&reference.mac().to_string()),
        "{members:?}"
    );

    // Two tracks shorter than the limit, then a long one: the group must pass both starts.
    request(&c_ref, &["playlist", "play", HELD_1]).await;
    request(&c_ref, &["playlist", "add", HELD_2]).await;
    request(&c_ref, &["playlist", "add", "/music/album/01.flac"]).await;
    let long = |np: &NowPlaying| np.index == Some(2) && playing(np);
    until(&c_ref, "the third track", TRACK_TIMEOUT, long).await;
    let deadline = Instant::now() + EVENT_TIMEOUT;
    while !own.log().contains("the group plays on") {
        assert!(Instant::now() < deadline, "the limit is never reached");
        tokio::time::sleep(POLL).await;
    }
    let heard = || std::fs::metadata(reference.capture()).unwrap().len();
    let before = heard();
    tokio::time::sleep(Duration::from_secs(2)).await;
    let np = c_ref.now_playing().await.unwrap();
    assert!(long(&np), "the group stopped: {np:?}");
    assert!(heard() > before, "the reference is silent");
    assert_eq!(written_unplugged(&own), 0);

    own.plug();
    let deadline = Instant::now() + EVENT_TIMEOUT;
    while written_unplugged(&own) == 0 {
        assert!(Instant::now() < deadline, "the player does not join");
        tokio::time::sleep(POLL).await;
    }
    let np = c_ref.now_playing().await.unwrap();
    assert!(long(&np), "the group stopped: {np:?}");
}

/// LMS sends the file from a byte offset and adds the seek point to the elapsed the player
/// reports: the track plays on from there, without skipping to the next one.
async fn a_seek_plays_on(last: u8, path: &str, want: &str) {
    let bench = bench();
    let player = Player::start(&bench, last);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["playlist", "play", path]).await;
    until(&c, "playback", EVENT_TIMEOUT, playing).await;
    request(&c, &["time", "20"]).await;
    let sought = |np: &NowPlaying| {
        playing(np) && np.index == Some(0) && np.elapsed >= Duration::from_secs(20)
    };
    let np = until(&c, "playback after the seek", EVENT_TIMEOUT, sought).await;
    assert_eq!(title(&np), want);
    assert!(np.elapsed < Duration::from_secs(25), "{np:?}");
    let np = until(&c, "elapsed going on", EVENT_TIMEOUT, |np| {
        sought(np) && np.elapsed > Duration::from_secs(21)
    })
    .await;
    assert_eq!(title(&np), want);
    assert!(grows(&player).await, "the sought track writes nothing");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_seek_inside_a_flac_plays_on_from_there() {
    a_seek_plays_on(20, "/music/album/01.flac", "Première lueur").await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_seek_inside_an_mp3_plays_on_from_there() {
    a_seek_plays_on(19, "/music/seek/01.mp3", "Seek MP3").await;
}

/// After a seek inside an MP4, LMS sends the header of the file rebuilt from the seek point,
/// whose chunks lie further than its boxes put them.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_seek_inside_an_aac_in_mp4_plays_on_from_there() {
    a_seek_plays_on(21, "/music/m4a/01.m4a", "Seek AAC").await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_seek_inside_an_alac_plays_on_from_there() {
    a_seek_plays_on(22, "/music/m4a/02.m4a", "Seek ALAC").await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn playback_resumes_after_an_lms_restart_without_restarting_the_player() {
    let bench = bench();
    let mut player = Player::start(&bench, 4);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    until(&c, "playback", EVENT_TIMEOUT, playing).await;

    let b = bench.clone();
    tokio::task::spawn_blocking(move || b.restart_lms(RESTART_TIMEOUT))
        .await
        .unwrap()
        .unwrap_or_else(|e| panic!("{e}"));
    seen(&c).await;
    assert!(player.alive(), "the player exited during the restart");
    request(&c, &["playlist", "play", "/music/album/02.flac"]).await;
    let np = until(&c, "playback after restart", EVENT_TIMEOUT, playing).await;
    assert_eq!(title(&np), "Grüße aus Köln");
    assert!(grows(&player).await, "the file does not grow after restart");
    assert!(player.alive(), "{}", player.log());
}

const CLICKS: &str = "/music/album/04.flac";
const RATE: u32 = 44100;
const PERIOD: i64 = 22050;
/// Half the click fixture's peak (half scale), valid at LMS volume 100, which every bench test
/// sets first. Above the codec noise, below the clicks.
const CLICK_PEAK: i32 = 1 << 30;
const LOUD: i32 = CLICK_PEAK / 2;

/// The clicks reach the fixture's amplitude: LMS applied no gain at volume 100. A wrong volume
/// or a quiet decode fails here instead of passing on relative thresholds.
fn assert_peak(what: &str, mono: &[i32]) {
    let peak = mono
        .iter()
        .map(|s| i64::from(s.saturating_abs()))
        .max()
        .unwrap_or(0);
    let want = i64::from(CLICK_PEAK);
    assert!(
        (peak - want).abs() * 100 <= want * 5,
        "{what}: peak {peak}, fixture {want} (tolerance 5 %)"
    );
}

async fn full_volume(c: &Client<HyperTransport>) {
    request(c, &["mixer", "volume", "100"]).await;
    until(c, "volume 100", EVENT_TIMEOUT, |np| np.volume == Some(100)).await;
}
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(90);

fn reference_mac(last: u8) -> Mac {
    Mac([0x02, 0x00, 0x00, 0x00, 0x39, last])
}

/// Polls `count` until a capture holds `need` clicks; panics after `CAPTURE_TIMEOUT`. Counting
/// clicks, not frames, because a player may write silence before the track starts.
async fn captured(what: &str, need: usize, count: impl Fn() -> usize) {
    let deadline = Instant::now() + CAPTURE_TIMEOUT;
    while count() < need {
        assert!(
            Instant::now() < deadline,
            "{what}: {} of {need} clicks",
            count()
        );
        tokio::time::sleep(POLL).await;
    }
}

fn clicks_in(cap: Option<Capture>) -> usize {
    cap.map_or(0, |c| {
        let m = c.mono();
        pcm::markers(&m, LOUD, 5000).len()
    })
}

fn own_capture(player: &Player) -> Capture {
    own_capture_at(player, RATE)
}

fn own_capture_at(player: &Player, rate: u32) -> Capture {
    pcm::read_file(
        &player.out(),
        RawFormat {
            width: Width::S32,
            rate,
            channels: 2,
        },
    )
    .unwrap_or_else(|_| Capture {
        rate,
        channels: 2,
        samples: Vec::new(),
    })
}

/// The mono signal from its first click on, and the frame where that click is.
fn from_onset(cap: &Capture) -> (Vec<i32>, usize) {
    let mono = cap.mono();
    let at = pcm::onset(&mono, LOUD).expect("no click in the capture");
    (mono[at..].to_vec(), at)
}

fn assert_clicks(what: &str, mono: &[i32]) {
    let at = pcm::markers(mono, LOUD, 5000);
    assert!(at.len() >= 6, "{what}: {} clicks", at.len());
    for w in at.windows(2) {
        let gap = (w[1] - w[0]) as i64;
        assert!(
            (gap - PERIOD).abs() <= 50,
            "{what}: clicks {gap} frames apart"
        );
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn melosik_and_the_reference_play_the_clicks_and_their_alignment_is_measured() {
    let bench = bench();
    let own = Player::start(&bench, 5);
    let reference = ReferencePlayer::start(&bench, reference_mac(5), PLAYER_TIMEOUT).unwrap();
    let c_own = client(&bench, own.mac);
    let c_ref = client(&bench, reference.mac());
    seen(&c_own).await;
    seen(&c_ref).await;
    full_volume(&c_own).await;
    full_volume(&c_ref).await;
    request(&c_own, &["playlist", "play", CLICKS]).await;
    request(&c_ref, &["playlist", "play", CLICKS]).await;

    captured("melosik", 7, || clicks_in(Some(own_capture(&own)))).await;
    captured("reference", 7, || clicks_in(reference.read_capture().ok())).await;

    let (a, at_own) = from_onset(&own_capture(&own));
    let (b, at_ref) = from_onset(&reference.read_capture().unwrap());
    assert_clicks("melosik", &a);
    assert_clicks("reference", &b);
    assert_peak("melosik", &a);
    assert_peak("reference", &b);
    eprintln!("first click: melosik at {at_own}, reference at {at_ref}");

    let search = Search {
        window: 2 * PERIOD as usize,
        max_shift: 240,
    };
    let own_vs_ref = pcm::find_offset(&a, &b, search).unwrap();
    eprintln!("offset after the first click: {own_vs_ref:?}");
    assert!(own_vs_ref.score > 0.5, "{own_vs_ref:?}");

    // The helper's accuracy on real audio: a copy shifted by a known number of frames.
    for k in [-150i64, 0, 137] {
        let shifted: Vec<i32> = if k >= 0 {
            std::iter::repeat_n(0, k as usize)
                .chain(a.iter().copied())
                .collect()
        } else {
            a[(-k) as usize..].to_vec()
        };
        let found = pcm::find_offset(&a, &shifted, search).unwrap();
        assert_eq!(found.frames, k, "{found:?}");
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_audio_width_option_reaches_the_reference_player() {
    let bench = bench();
    let options = PlayerOptions {
        bits: Some(Bits::S32),
        rate: None,
    };
    let reference =
        ReferencePlayer::start_with(&bench, reference_mac(6), options, PLAYER_TIMEOUT).unwrap();
    let c = client(&bench, reference.mac());
    seen(&c).await;
    full_volume(&c).await;
    request(&c, &["playlist", "play", CLICKS]).await;
    captured("reference -a 32", 7, || {
        clicks_in(reference.read_capture().ok())
    })
    .await;
    // Read at the wrong width the clicks would not be 500 ms apart.
    let (mono, _) = from_onset(&reference.read_capture().unwrap());
    assert_clicks("reference -a 32", &mono);
    assert_peak("reference -a 32", &mono);
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_reference_resamples_to_the_requested_rate() {
    const FIXED: u32 = 48000;
    let bench = bench();
    let options = PlayerOptions {
        bits: None,
        rate: Some(FIXED),
    };
    let reference =
        ReferencePlayer::start_with(&bench, reference_mac(7), options, PLAYER_TIMEOUT).unwrap();
    assert_eq!(options.capture_format().rate, FIXED);
    let c = client(&bench, reference.mac());
    seen(&c).await;
    full_volume(&c).await;
    request(&c, &["playlist", "play", CLICKS]).await;
    captured("reference -r 48000", 7, || {
        clicks_in(reference.read_capture().ok())
    })
    .await;
    let (mono, _) = from_onset(&reference.read_capture().unwrap());
    let at = pcm::markers(&mono, LOUD, 5000);
    assert!(at.len() >= 6, "{} clicks", at.len());
    let period = i64::from(FIXED) / 2;
    for w in at.windows(2) {
        let gap = (w[1] - w[0]) as i64;
        assert!(
            (gap - period).abs() <= 50,
            "clicks {gap} frames apart, want {period} at {FIXED} Hz"
        );
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn lms_probes_a_radio_url_and_melosik_then_streams_it_itself() {
    let bench = bench();
    let player = Player::start(&bench, 6);
    let c = client(&bench, player.mac);
    seen(&c).await;
    let radio = FakeRadio::start(8192).unwrap();
    let (url, mine) = radio_url(&radio);
    request(&c, &["playlist", "play", &url]).await;
    // Melosik announces itself as squeezelite, so LMS hands it the URL (direct streaming): the
    // audio GET comes from this container, after a request from LMS.
    let deadline = Instant::now() + EVENT_TIMEOUT;
    while !radio.peers().iter().any(|p| mine.contains(p)) {
        assert!(
            Instant::now() < deadline,
            "Melosik never fetched {url}: {:?}",
            radio.peers()
        );
        tokio::time::sleep(POLL).await;
    }
    let peers = radio.peers();
    eprintln!("requested by {peers:?}, this container is {mine:?}");
    assert!(
        peers.iter().any(|p| !mine.contains(p)),
        "LMS never asked the radio itself: {peers:?}"
    );
}

/// `sine.mp3` after its Info frame: 11 whole frames of 1152 samples at 192 kbit/s, looped by
/// the radio.
const SINE_MP3: &[u8] = include_bytes!("../../melosik-player/tests/fixtures/sine.mp3");
const SINE_LOOP: usize = 11 * 1152;
const RADIO_TITLE: &str = "Bench artist - Bench song";
/// From block 36 on, about 9 s after the burst: past the 128 KiB LMS reads when it probes an
/// MP3 URL, so only the player can have passed it on.
const RADIO_NEXT_TITLE: &str = "Bench artist - Next song";
const RADIO_METAINT: usize = 8192;
/// 20 s of the 24 000 bytes a second the player drains.
const RADIO_CUT: u64 = 20 * 24_000;
/// A little faster than the player drains, so that its buffer fills and TCP holds the radio
/// back, as a real one sending its burst then the bitrate.
const RADIO_RATE: u32 = 26_000;
const RADIO_BURST: usize = 64 * 1024;
const RADIO_TIMEOUT: Duration = Duration::from_secs(90);
/// Twice the player's silence limit and LMS's rebuffering limit, so that either is told apart
/// from the radio closing.
const RADIO_STALL: Duration = Duration::from_secs(60);
/// LMS restarts a radio stuck in rebuffering this long after the player ran dry (Player.pm).
const LMS_REBUFFER: Duration = Duration::from_secs(30);

fn radio_program() -> Program {
    // Every other block, as LMS did not show the reference's title when it came only in the
    // first block; the list runs past the cut, so that the first title does not come back.
    let titles = (0..96)
        .map(|i| match (i % 2, i < 36) {
            (1, _) => None,
            (_, true) => Some(RADIO_TITLE.to_owned()),
            (_, false) => Some(RADIO_NEXT_TITLE.to_owned()),
        })
        .collect();
    Program {
        metaint: RADIO_METAINT,
        audio: SINE_MP3[626..].to_vec(),
        titles,
        rate: Some(RADIO_RATE),
        burst: RADIO_BURST,
        cut_after: Some(RADIO_CUT),
        stall: None,
    }
}

fn radio() -> FakeRadio {
    FakeRadio::serve(radio_program()).unwrap()
}

/// The radio goes silent at the cut with its connection open, then closes it `RADIO_STALL`
/// later.
fn stalled_radio() -> FakeRadio {
    FakeRadio::serve(Program {
        stall: Some(RADIO_STALL),
        ..radio_program()
    })
    .unwrap()
}

/// When the radio sends its last byte, counted from its first GET.
fn radio_cut_at() -> Duration {
    let paced = RADIO_CUT - RADIO_BURST as u64;
    Duration::from_secs_f64(paced as f64 / f64::from(RADIO_RATE))
}

/// The radio's URL as LMS and the players see it, and the addresses of this container.
fn radio_url(radio: &FakeRadio) -> (String, Vec<IpAddr>) {
    // Docker's embedded DNS resolves a container by its id, which is its hostname.
    let me = std::fs::read_to_string("/etc/hostname").unwrap();
    let url = format!("http://{}:{}/stream", me.trim(), radio.port());
    let mine = (me.trim(), radio.port())
        .to_socket_addrs()
        .unwrap()
        .map(|a| a.ip())
        .collect();
    (url, mine)
}

fn lms_addresses(bench: &LmsBench) -> Vec<IpAddr> {
    (bench.host(), bench.http_port())
        .to_socket_addrs()
        .unwrap()
        .map(|a| a.ip())
        .collect()
}

async fn status_shows(c: &Client<HyperTransport>, text: &str) -> bool {
    let args = ["status", "-", "1", "tags:aAlKcdju"]
        .map(String::from)
        .to_vec();
    c.player_request(args)
        .await
        .is_ok_and(|r| r.to_string().contains(text))
}

async fn poll_until<F: Future<Output = bool>>(
    what: &str,
    timeout: Duration,
    mut done: impl FnMut() -> F,
) {
    let deadline = Instant::now() + timeout;
    while !done().await {
        assert!(Instant::now() < deadline, "no {what} after {timeout:?}");
        tokio::time::sleep(POLL).await;
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_server_gives_the_same_uuid_by_discovery_and_by_its_status() {
    let bench = bench();
    let target = (lms_addresses(&bench)[0], DISCOVERY_PORT).into();
    let found = melosik_net::discover(target, Duration::from_secs(5))
        .await
        .unwrap()
        .expect("a discovery reply");
    let uuid = client(&bench, Mac([2, 0, 0, 0, 1, 13]))
        .server_uuid()
        .await
        .unwrap()
        .expect("a uuid in serverstatus");
    assert!(!uuid.is_empty());
    assert_eq!(found.uuid, uuid);
}

/// Keeps a bench measurement next to the captures, in `<cargo target>/bench-captures/`.
fn record(line: &str) {
    eprintln!("{line}");
    let Some(target) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.ancestors().nth(3).map(PathBuf::from))
    else {
        return;
    };
    let dir = target.join("bench-captures");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("radio.txt"))
    {
        let _ = writeln!(f, "{line}");
    }
}

/// The capture from its first audible frame.
fn sound(cap: &Capture) -> Vec<i32> {
    let mono = cap.mono();
    match mono.iter().position(|s| s.saturating_abs() >= QUIET) {
        Some(at) => mono[at..].to_vec(),
        None => Vec::new(),
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_reference_sends_the_radio_titles_and_streams_again_after_a_cut() {
    let bench = bench();
    let reference = ReferencePlayer::start(&bench, reference_mac(10), PLAYER_TIMEOUT).unwrap();
    let c = client(&bench, reference.mac());
    seen(&c).await;
    let radio = radio();
    let (url, _) = radio_url(&radio);
    let lms = lms_addresses(&bench);
    let gets = || radio.peers().iter().filter(|p| !lms.contains(p)).count();
    let t = Instant::now();
    request(&c, &["playlist", "play", &url]).await;
    poll_until("stream title in LMS", RADIO_TIMEOUT, || {
        status_shows(&c, RADIO_TITLE)
    })
    .await;
    record(&format!("reference: title shown after {:?}", t.elapsed()));
    poll_until("next stream title in LMS", RADIO_TIMEOUT, || {
        status_shows(&c, RADIO_NEXT_TITLE)
    })
    .await;
    record(&format!(
        "reference: next title shown after {:?}",
        t.elapsed()
    ));
    poll_until("second GET from the reference", RADIO_TIMEOUT, || async {
        gets() >= 2
    })
    .await;
    record(&format!(
        "reference: GET again {:?} after the play, requests from {:?}, LMS at {lms:?}",
        t.elapsed(),
        radio.peers()
    ));
    let np = until(&c, "play after the cut", EVENT_TIMEOUT, playing).await;
    record(&format!("reference: after the cut {np:?}"));
    // LMS would otherwise keep retrying the dropped radio while the next tests run.
    request(&c, &["stop"]).await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn melosik_plays_a_radio_without_its_metadata_and_streams_again_after_a_cut() {
    let bench = bench();
    let player = Player::start(&bench, 9);
    let c = client(&bench, player.mac);
    seen(&c).await;
    full_volume(&c).await;
    let radio = radio();
    let (url, mine) = radio_url(&radio);
    let gets = || radio.peers().iter().filter(|p| mine.contains(p)).count();
    let t = Instant::now();
    request(&c, &["playlist", "play", &url]).await;
    poll_until("stream title in LMS", RADIO_TIMEOUT, || {
        status_shows(&c, RADIO_TITLE)
    })
    .await;
    record(&format!("melosik: title shown after {:?}", t.elapsed()));
    poll_until("next stream title in LMS", RADIO_TIMEOUT, || {
        status_shows(&c, RADIO_NEXT_TITLE)
    })
    .await;
    record(&format!(
        "melosik: next title shown after {:?}",
        t.elapsed()
    ));

    // The first loop primes the decoder; from the second on, the sound repeats exactly, and a
    // metadata byte reaching the decoder would break that.
    let need = 10 * RATE as usize + 2 * SINE_LOOP;
    poll_until("10 s of radio", RADIO_TIMEOUT, || async {
        sound(&own_capture(&player)).len() >= need
    })
    .await;
    assert_eq!(gets(), 1, "{:?}", radio.peers());
    let mono = sound(&own_capture(&player));
    let off = (SINE_LOOP..mono.len() - SINE_LOOP)
        .filter(|&i| (i64::from(mono[i]) - i64::from(mono[i + SINE_LOOP])).abs() > 1 << 8)
        .count();
    assert_eq!(off, 0, "{off} frames differ from the loop before");

    poll_until("second GET from melosik", RADIO_TIMEOUT, || async {
        gets() >= 2
    })
    .await;
    record(&format!(
        "melosik: GET again {:?} after the play, requests from {:?}",
        t.elapsed(),
        radio.peers()
    ));
    until(&c, "play after the cut", EVENT_TIMEOUT, playing).await;
    assert!(grows(&player).await, "{:?} does not grow", player.out());
    request(&c, &["stop"]).await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_reference_waits_for_a_stalled_radio_to_close() {
    let bench = bench();
    let reference = ReferencePlayer::start(&bench, reference_mac(11), PLAYER_TIMEOUT).unwrap();
    let c = client(&bench, reference.mac());
    seen(&c).await;
    let radio = stalled_radio();
    let (url, _) = radio_url(&radio);
    let lms = lms_addresses(&bench);
    let gets = || radio.peers().iter().filter(|p| !lms.contains(p)).count();
    let t = Instant::now();
    request(&c, &["playlist", "play", &url]).await;
    poll_until(
        "second GET from the reference",
        RADIO_TIMEOUT + RADIO_STALL,
        || async { gets() >= 2 },
    )
    .await;
    record(&format!(
        "reference, stalled radio: GET again {:?} after the play, radio silent from about \
         {:?} and closed at about {:?}",
        t.elapsed(),
        radio_cut_at(),
        radio_cut_at() + RADIO_STALL
    ));
    let np = until(&c, "play after the stall", EVENT_TIMEOUT, playing).await;
    record(&format!("reference, stalled radio: after the stall {np:?}"));
    request(&c, &["stop"]).await;
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn melosik_gives_up_a_silent_radio_and_lms_streams_it_again() {
    let bench = bench();
    let player = Player::start(&bench, 10);
    let c = client(&bench, player.mac);
    seen(&c).await;
    full_volume(&c).await;
    let radio = stalled_radio();
    let (url, mine) = radio_url(&radio);
    let gets = || radio.peers().iter().filter(|p| mine.contains(p)).count();
    let t = Instant::now();
    request(&c, &["playlist", "play", &url]).await;
    poll_until(
        "second GET from melosik",
        RADIO_TIMEOUT + RADIO_STALL,
        || async { gets() >= 2 },
    )
    .await;
    let again = t.elapsed();
    let given_up = player.log().contains("stream silent, given up");
    record(&format!(
        "melosik, stalled radio: GET {} at {again:?} after the play, radio silent from about \
         {:?} and closed at about {:?}, silence limit hit: {given_up}",
        gets(),
        radio_cut_at(),
        radio_cut_at() + RADIO_STALL
    ));
    assert!(
        given_up,
        "the second GET did not follow melosik's silence limit"
    );
    // The burst keeps the player ahead of the radio, so it runs dry that much after the cut at
    // the earliest, and LMS cannot have restarted the stream before.
    let burst_ahead = Duration::from_secs_f64(RADIO_BURST as f64 / f64::from(RADIO_RATE));
    assert!(
        again < radio_cut_at() + burst_ahead + LMS_REBUFFER,
        "{again:?}: LMS's rebuffering may have restarted the stream"
    );
    let np = until(&c, "play after the stall", EVENT_TIMEOUT, playing).await;
    record(&format!("melosik, stalled radio: after the stall {np:?}"));
    assert!(grows(&player).await, "{:?} does not grow", player.out());
    request(&c, &["stop"]).await;
}

const SIGNAL_1: &str = "/music/signals/01.flac";
const SIGNAL_2: &str = "/music/signals/02.flac";
const BOOSTED: &str = "/music/signals/03.flac";
/// 7 s each. A group whose member ran dry plays again once every member holds 5 s of audio: with
/// shorter tracks LMS restarts the first one every 30 s instead. Longer than 10 s, the limit of a
/// missing output would fall inside the first track.
const HELD_1: &str = "/music/signals/06.flac";
const HELD_2: &str = "/music/signals/07.flac";
/// Frames of the first half of the cut tone, and of the whole tone.
const CUT_AT: usize = 132_301;
const TONE_FRAMES: usize = 264_600;
const BOOSTED_FRAMES: usize = 132_300;
/// A 30 s track of the same tone: LMS is asked for the next one long before the crossfade needs
/// it. A 3 s one leaves it 1 s, and a server slower than that gets a shortened crossfade.
const LONG_TONE: &str = "/music/album/01.flac";
const LONG_TONE_FRAMES: usize = 1_323_000;
const TONE_HZ: f64 = 440.0;
/// One period of the 440 Hz tone, rounded up.
const TONE_PERIOD: usize = 101;
/// Above the codec noise, far below the tone's first sample after its start.
const QUIET: i32 = 1 << 20;
/// The +6.00 dB track gain as LMS sends it, 16.16 fixed point (`dBToFixed`).
const BOOST: f64 = 130_766.0 / 65_536.0;

/// The tone from its first frame (a sine starting at phase 0, so its first sample is 0) to the
/// end of the capture.
fn tone(cap: &Capture) -> Vec<i32> {
    let mono = cap.mono();
    match pcm::onset(&mono, QUIET) {
        Some(at) => mono[at.saturating_sub(1)..].to_vec(),
        None => Vec::new(),
    }
}

/// Frames from the start of the tone to its last loud frame.
fn tone_len(mono: &[i32]) -> usize {
    mono.iter()
        .rposition(|s| s.saturating_abs() >= QUIET)
        .map_or(0, |i| i + 1)
}

/// Waits for the tone to stop growing: a paced capture is still being written when the tone is
/// nearly whole.
async fn tone_captured(what: &str, frames: usize, cap: impl Fn() -> Option<Capture>) -> Vec<i32> {
    let deadline = Instant::now() + CAPTURE_TIMEOUT;
    let mut last = 0;
    loop {
        let mono = cap().map(|c| tone(&c)).unwrap_or_default();
        let len = tone_len(&mono);
        if len + 2 * TONE_PERIOD >= frames && len == last {
            return mono;
        }
        last = len;
        assert!(
            Instant::now() < deadline,
            "{what}: {} of {frames} tone frames",
            tone_len(&mono)
        );
        tokio::time::sleep(POLL).await;
    }
}

fn peak(s: &[i32]) -> f64 {
    s.iter()
        .map(|v| f64::from(v.saturating_abs()))
        .fold(0.0, f64::max)
}

fn level(s: &[i32]) -> f64 {
    (s.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
}

fn assert_seamless(what: &str, mono: &[i32]) {
    assert_joined(what, mono, RATE, CUT_AT, TONE_FRAMES, 0);
}

/// The tone cut at `cut` plays as a whole of `frames`: same length, no silent run, and no step
/// between two frames larger than the sine's own steepest step. Each converted track edge at
/// the cut where the conversion changes adds the ringing of the resampler's filter, flushed
/// on silence: it dips the tone by up to 59 % on a peak (host test), so each such edge is
/// allowed 2 % of the peak more than the sine between two frames.
fn assert_joined(what: &str, mono: &[i32], rate: u32, cut: usize, frames: usize, edges: u32) {
    let len = tone_len(mono);
    let span = rate as usize / 10;
    let around = &mono[cut - span..cut + span];
    let steepest = peak(around) * 2.0 * (std::f64::consts::PI * TONE_HZ / f64::from(rate)).sin();
    let step = around
        .windows(2)
        .map(|w| (f64::from(w[1]) - f64::from(w[0])).abs())
        .fold(0.0, f64::max);
    let cap = Capture {
        rate,
        channels: 1,
        samples: mono[..len].to_vec(),
    };
    let silent = pcm::zero_runs(&cap, 2);
    eprintln!(
        "{what}: tone {len} frames (files {frames}), largest step {step:.0} at the cut \
         (sine {steepest:.0}), silent runs {silent:?}"
    );
    assert!(
        silent.is_empty(),
        "{what}: silence inside the tone: {silent:?}"
    );
    assert!(
        len.abs_diff(frames) <= 2,
        "{what}: {len} tone frames, the files hold {frames}"
    );
    let ringing = f64::from(edges) * 0.02 * peak(around);
    // 2^16: one step of a 16-bit capture.
    assert!(
        step <= steepest * 1.02 + 65_536.0 + ringing,
        "{what}: a jump of {step:.0} at the cut, the sine moves by {steepest:.0} at most"
    );
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn two_tracks_of_one_format_play_without_a_gap_like_the_reference() {
    let bench = bench();
    let own = Player::start(&bench, 7);
    let reference = ReferencePlayer::start(&bench, reference_mac(8), PLAYER_TIMEOUT).unwrap();
    let c_own = client(&bench, own.mac);
    let c_ref = client(&bench, reference.mac());
    for c in [&c_own, &c_ref] {
        seen(c).await;
        full_volume(c).await;
        request(c, &["playlist", "play", SIGNAL_1]).await;
        request(c, &["playlist", "add", SIGNAL_2]).await;
    }
    let a = tone_captured("melosik", TONE_FRAMES, || Some(own_capture(&own))).await;
    let b = tone_captured("reference", TONE_FRAMES, || reference.read_capture().ok()).await;
    assert_seamless("reference", &b);
    assert_seamless("melosik", &a);
    assert_eq!(tone_len(&a), tone_len(&b), "melosik and reference lengths");
}

/// The two halves of the cut tone in AAC.
const AAC_1: &str = "/music/m4a/03.m4a";
const AAC_2: &str = "/music/m4a/04.m4a";

/// Phase of the tone at the first frame of `mono`, in frames, measured over `from..from + 2205`:
/// 22 whole periods at 44.1 kHz, so the level of the tone does not move it.
fn tone_phase(mono: &[i32], from: usize) -> f64 {
    let w = std::f64::consts::TAU * TONE_HZ / f64::from(RATE);
    let (mut re, mut im) = (0.0, 0.0);
    for (i, s) in mono.iter().enumerate().skip(from).take(2205) {
        let (sin, cos) = (w * i as f64).sin_cos();
        re += f64::from(*s) * sin;
        im += f64::from(*s) * cos;
    }
    im.atan2(re) / w
}

/// AAC is lossy, more so at the ends of a file: the frames at the cut are not those of the
/// tone. A lost or added frame moves the phase of what follows, a multiple of the period
/// shows in the length, and a hole in the level.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn two_aac_tracks_play_without_a_gap() {
    let bench = bench();
    let own = Player::start(&bench, 23);
    let c = client(&bench, own.mac);
    seen(&c).await;
    full_volume(&c).await;
    request(&c, &["playlist", "play", AAC_1]).await;
    request(&c, &["playlist", "add", AAC_2]).await;
    let mono = tone_captured("melosik", TONE_FRAMES, || Some(own_capture(&own))).await;
    let len = tone_len(&mono);
    let before = tone_phase(&mono, CUT_AT - 4410);
    let after = tone_phase(&mono, CUT_AT + 2205);
    let whole = level(&mono[CUT_AT - 22_050..CUT_AT - 11_025]);
    let lowest = mono[CUT_AT - 4410..CUT_AT + 4410]
        .windows(TONE_PERIOD)
        .map(level)
        .fold(f64::MAX, f64::min);
    eprintln!(
        "melosik, AAC: tone {len} frames, phase {before:.3} then {after:.3} frames, level of \
         the weakest period around the cut {:.3}",
        lowest / whole
    );
    assert!(len.abs_diff(TONE_FRAMES) <= 64, "{len} tone frames");
    assert!(
        (after - before).abs() < 0.5,
        "the tone moves by {:.3} frames at the cut",
        after - before
    );
    assert!(lowest > whole * 0.8, "the tone drops at the cut");
}

const SECOND_44100: &str = "/music/signals/04.flac";
const SECOND_48000: &str = "/music/signals/05.flac";

/// An output that only takes 48 kHz: the 44.1 kHz second is converted and the 48 kHz one is
/// not, and the tone goes on across the boundary at the output rate.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_converted_track_then_one_at_the_output_rate_play_without_a_gap() {
    let bench = bench();
    let own = Player::start_with(&bench, 15, "rates = [48000]");
    let c = client(&bench, own.mac);
    seen(&c).await;
    full_volume(&c).await;
    request(&c, &["playlist", "play", SECOND_44100]).await;
    request(&c, &["playlist", "add", SECOND_48000]).await;
    let mono = tone_captured("melosik", 96_000, || Some(own_capture_at(&own, 48_000))).await;
    assert_joined(
        "melosik 44.1 then 48 kHz at 48 kHz",
        &mono,
        48_000,
        48_000,
        96_000,
        1,
    );
}

/// Both halves of the cut tone converted, through one resampler: no edge at the cut.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn two_converted_tracks_play_without_a_gap() {
    let bench = bench();
    let own = Player::start_with(&bench, 16, "rates = [48000]");
    let c = client(&bench, own.mac);
    seen(&c).await;
    full_volume(&c).await;
    request(&c, &["playlist", "play", SIGNAL_1]).await;
    request(&c, &["playlist", "add", SIGNAL_2]).await;
    let mono = tone_captured("melosik", 288_000, || Some(own_capture_at(&own, 48_000))).await;
    assert_joined(
        "melosik 44.1 kHz at 48 kHz",
        &mono,
        48_000,
        144_001,
        288_000,
        0,
    );
}

/// The gained track measured against the next one, the same tone without gain.
fn assert_track_gain(what: &str, mono: &[i32]) {
    let at = BOOSTED_FRAMES;
    let gained = level(&mono[TONE_PERIOD..at - 3]);
    let plain = level(&mono[at + 3..at + 3 + RATE as usize]);
    let db = 20.0 * (gained / plain).log10();
    let want = 20.0 * BOOST.log10();
    let unity = peak(&mono[at + 1000..at + 5000]);
    let last = peak(&mono[at - 3 - TONE_PERIOD..at - 3]);
    let first = peak(&mono[at + 3..at + 3 + TONE_PERIOD]);
    eprintln!(
        "{what}: gain {db:.3} dB (LMS {want:.3} dB); peaks: last period {last:.0}, first \
         period after {first:.0}, unity {unity:.0}"
    );
    assert!(
        (db - want).abs() <= 0.1,
        "{what}: {db:.3} dB, want {want:.3}"
    );
    assert!(
        last >= unity * BOOST * 0.99,
        "{what}: gain gone before the boundary"
    );
    assert!(
        first <= unity * 1.01,
        "{what}: gain still applied after the boundary"
    );
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_track_gain_covers_its_track_only_like_the_reference() {
    let bench = bench();
    let own = Player::start(&bench, 8);
    let reference = ReferencePlayer::start(&bench, reference_mac(9), PLAYER_TIMEOUT).unwrap();
    let c_own = client(&bench, own.mac);
    let c_ref = client(&bench, reference.mac());
    for c in [&c_own, &c_ref] {
        seen(c).await;
        full_volume(c).await;
        request(c, &["playerpref", "replayGainMode", "1"]).await;
        request(c, &["playlist", "play", BOOSTED]).await;
        request(c, &["playlist", "add", SIGNAL_2]).await;
    }
    let frames = BOOSTED_FRAMES + TONE_FRAMES - CUT_AT;
    let a = tone_captured("melosik", frames, || Some(own_capture(&own))).await;
    let b = tone_captured("reference", frames, || reference.read_capture().ok()).await;
    assert_track_gain("reference", &b);
    assert_track_gain("melosik", &a);
}

/// One second, the shortest transition LMS offers.
const FADE: usize = 44_100;
/// Error allowed on the flat sum of a crossfade: Melosik's envelope is linear per frame, the
/// reference's gain steps once per output chunk.
const OWN_SLACK: f64 = 0.01;
const REF_SLACK: f64 = 0.05;

async fn transition(c: &Client<HyperTransport>, kind: &str, first: &str) {
    seen(c).await;
    full_volume(c).await;
    request(c, &["playerpref", "transitionType", kind]).await;
    request(c, &["playerpref", "transitionDuration", "1"]).await;
    // Otherwise LMS skips the transition between two tracks of one album.
    request(c, &["playerpref", "transitionSmart", "0"]).await;
    request(c, &["playlist", "play", first]).await;
    request(c, &["playlist", "add", SIGNAL_2]).await;
}

/// Level around `at` relative to the first second of the tone, over four periods.
fn gain_at(mono: &[i32], at: usize) -> f64 {
    let full = level(&mono[TONE_PERIOD..TONE_PERIOD + FADE]);
    level(&mono[at - 200..at + 201]) / full
}

/// Error allowed on a fade: Melosik's is the done criterion of the transitions. The reference
/// holds the gain of a chunk's first frame over the whole chunk, so its error depends on where a
/// point falls in a chunk: up to +1.63 dB at 90 % of a fade-out on the bench.
const OWN_RAMP_DB: f64 = 1.0;
const REF_RAMP_DB: f64 = 2.0;

/// A one-second linear ramp from `start`, checked at 10, 50 and 90 % of its length and before
/// it; a rising one also after it.
fn assert_ramp(what: &str, mono: &[i32], start: usize, rising: bool, slack_db: f64) {
    let inside = [1, 5, 9].map(|tenth| {
        let want = tenth as f64 / 10.0;
        (
            start + tenth * FADE / 10,
            if rising { want } else { 1.0 - want },
        )
    });
    let mut points: Vec<_> = std::iter::once((start - 1000, 1.0)).chain(inside).collect();
    if rising {
        points.push((start + FADE + 1000, 1.0));
    }
    for (at, want) in points {
        let got = gain_at(mono, at);
        let db = 20.0 * (got / want).log10();
        eprintln!("{what}: gain {got:.4} at {at}, {db:+.2} dB from linear {want:.4}");
        assert!(
            db.abs() <= slack_db,
            "{what}: gain {got:.4} at frame {at} is {db:+.2} dB from {want:.4}"
        );
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_crossfade_overlaps_the_tracks_like_the_reference() {
    let bench = bench();
    let own = Player::start(&bench, 12);
    let reference = ReferencePlayer::start(&bench, reference_mac(12), PLAYER_TIMEOUT).unwrap();
    for c in [&client(&bench, own.mac), &client(&bench, reference.mac())] {
        transition(c, "1", LONG_TONE).await;
    }
    let frames = LONG_TONE_FRAMES + (TONE_FRAMES - CUT_AT) - FADE;
    let a = tone_captured("melosik", frames, || Some(own_capture(&own))).await;
    let b = tone_captured("reference", frames, || reference.read_capture().ok()).await;
    // The second track is one frame ahead of the first's phase: the sum of the two gains keeps
    // the tone flat within 0.05 %.
    for (what, mono, slack) in [("reference", &b, REF_SLACK), ("melosik", &a, OWN_SLACK)] {
        let len = tone_len(mono);
        let worst = (LONG_TONE_FRAMES - FADE..LONG_TONE_FRAMES)
            .step_by(401)
            .map(|at| (gain_at(mono, at) - 1.0).abs())
            .fold(0.0, f64::max);
        eprintln!("{what}: tone {len} frames (want {frames}), worst gain error {worst:.4}");
        assert!(len.abs_diff(frames) <= 2, "{what}: {len} tone frames");
        assert!(worst <= slack, "{what}: the overlap is not flat");
    }
    assert_eq!(tone_len(&a), tone_len(&b), "melosik and reference lengths");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_fade_in_starts_the_next_track_like_the_reference() {
    let bench = bench();
    let own = Player::start(&bench, 13);
    let reference = ReferencePlayer::start(&bench, reference_mac(13), PLAYER_TIMEOUT).unwrap();
    for c in [&client(&bench, own.mac), &client(&bench, reference.mac())] {
        transition(c, "2", SIGNAL_1).await;
    }
    let a = tone_captured("melosik", TONE_FRAMES, || Some(own_capture(&own))).await;
    let b = tone_captured("reference", TONE_FRAMES, || reference.read_capture().ok()).await;
    // LMS fades nothing in when nothing plays: the first track starts at full level.
    assert_ramp("reference", &b, CUT_AT, true, REF_RAMP_DB);
    assert_ramp("melosik", &a, CUT_AT, true, OWN_RAMP_DB);
    assert_eq!(tone_len(&a), tone_len(&b), "melosik and reference lengths");
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_fade_out_ends_the_next_track_like_the_reference() {
    let bench = bench();
    let own = Player::start(&bench, 14);
    let reference = ReferencePlayer::start(&bench, reference_mac(14), PLAYER_TIMEOUT).unwrap();
    for c in [&client(&bench, own.mac), &client(&bench, reference.mac())] {
        transition(c, "3", SIGNAL_1).await;
    }
    // The faded end stays below the level `tone_len` counts.
    let frames = TONE_FRAMES - 2000;
    let a = tone_captured("melosik", frames, || Some(own_capture(&own))).await;
    let b = tone_captured("reference", frames, || reference.read_capture().ok()).await;
    for (what, mono, slack) in [("reference", &b, REF_RAMP_DB), ("melosik", &a, OWN_RAMP_DB)] {
        assert_ramp(what, mono, TONE_FRAMES - FADE, false, slack);
        assert!(
            tone_len(mono) <= TONE_FRAMES,
            "{what}: longer than the tracks"
        );
    }
    // LMS asks for the fade-out of the first track too. squeezelite keeps a single pending
    // fade, which the second track replaces when it is decoded before the first one's end
    // plays: with tracks shorter than its buffer, the reference never fades the first track.
    assert_ramp(
        "melosik, first track",
        &a,
        CUT_AT - FADE,
        false,
        OWN_RAMP_DB,
    );
    let kept = gain_at(&b, CUT_AT - 300);
    eprintln!("reference: first track ends at gain {kept:.4}");
    assert!(
        kept > 0.9,
        "reference: the first track faded out ({kept:.4})"
    );
}

/// The decoder fixtures of `melosik-player`, copied into the bench library: 0.25 s of a
/// 440 Hz / 660 Hz stereo sine at half scale. Path, container and codec the player must
/// report, and the frames it plays: an ADTS file does not say how much priming and padding it
/// holds, so they are played, an MP4 does and they are not. The HE-AAC one opens at twice the
/// rate of its core.
const CODECS: [(&str, &str, &str, usize); 5] = [
    ("/music/codecs/sine-aac.m4a", "isomp4", "aac", SINE_FRAMES),
    ("/music/codecs/sine.aac", "aac", "aac", 12 * 1024),
    ("/music/codecs/sine-alac.m4a", "isomp4", "alac", SINE_FRAMES),
    ("/music/codecs/sine-he.m4a", "isomp4", "he-aac", SINE_FRAMES),
    ("/music/codecs/sine.ogg", "ogg", "vorbis", SINE_FRAMES),
];
const SINE_FRAMES: usize = 11_025;
const AAC_PRIMING: usize = 1024;
const SINE_PEAK: i32 = 1 << 30;

/// `(container, codec)` of every stream the player opened, from its log.
/// The log without its colour escapes.
fn plain(log: &str) -> String {
    let mut plain = String::with_capacity(log.len());
    let mut chars = log.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            chars.by_ref().find(char::is_ascii_alphabetic);
        } else {
            plain.push(c);
        }
    }
    plain
}

fn field(line: &str, name: &str) -> String {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(name))
        .map(|v| v.trim_matches('"').to_owned())
        .unwrap_or_default()
}

fn decoded(log: &str) -> Vec<(String, String)> {
    plain(log)
        .lines()
        .filter(|l| l.contains(" decoding"))
        .map(|l| (field(l, "container="), field(l, "codec=")))
        .collect()
}

/// Rising crossings of a channel through ± a quarter of the sine's peak: the priming of AAC
/// and the noise of a lossy codec stay below it.
fn cycles(cap: &Capture, channel: usize, from: usize, to: usize) -> usize {
    let n = usize::from(cap.channels);
    let quarter = SINE_PEAK / 4;
    let mut low = false;
    let mut count = 0;
    for f in from..to {
        let s = cap.samples[f * n + channel];
        if s < -quarter {
            low = true;
        } else if low && s > quarter {
            low = false;
            count += 1;
        }
    }
    count
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn aac_alac_and_vorbis_files_play_as_sent() {
    let bench = bench();
    let player = Player::start(&bench, 11);
    let c = client(&bench, player.mac);
    seen(&c).await;
    full_volume(&c).await;
    // One request per track: these fixtures are too short for LMS to send the next stream
    // before the output drains, and LMS fades the volume back in after a starved output.
    // LMS stops the player first, and the file output is created again when it reopens: the
    // file is removed so that a poll never reads the previous track.
    for (n, (path, container, codec, frames)) in CODECS.into_iter().enumerate() {
        play_sine(&c, &player, n, (path, container, codec), frames, RATE).await;
    }
}

/// Opus decodes at 48 kHz (RFC 7845, section 5.1), which this output takes as is. The
/// encoder delay is trimmed: the file holds 12000 frames after its pre-skip.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn opus_files_play_as_sent_at_48_khz() {
    let bench = bench();
    let player = Player::start_with(&bench, 17, "rates = [48000]");
    let c = client(&bench, player.mac);
    seen(&c).await;
    full_volume(&c).await;
    let sent = ("/music/codecs/sine.opus", "ogg", "opus");
    play_sine(&c, &player, 0, sent, 12_000, 48_000).await;
}

/// Plays `path`, the `n`-th stream the player opens, and checks that it was sent as is and
/// decoded to the fixture's sine: its length, onset, end, frequencies and level.
async fn play_sine(
    c: &Client<HyperTransport>,
    player: &Player,
    n: usize,
    (path, container, codec): (&str, &str, &str),
    frames: usize,
    rate: u32,
) {
    let _ = std::fs::remove_file(player.out());
    request(c, &["playlist", "play", path]).await;
    let deadline = Instant::now() + CAPTURE_TIMEOUT;
    let cap = loop {
        let cap = own_capture_at(player, rate);
        if cap.frames() >= frames && decoded(&player.log()).len() > n {
            break cap;
        }
        assert!(
            Instant::now() < deadline,
            "{path}: {} frames captured, {} expected",
            cap.frames(),
            frames
        );
        tokio::time::sleep(POLL).await;
    };
    assert_eq!(
        decoded(&player.log())[n],
        (container.to_owned(), codec.to_owned()),
        "{path}: not sent as is"
    );
    // The file output writes decoded frames only.
    assert_eq!(cap.frames(), frames, "{path}: frames decoded");
    let mono = cap.mono();
    let onset = pcm::onset(&mono, SINE_PEAK / 2).unwrap();
    let priming = if container == "aac" { AAC_PRIMING } else { 0 };
    assert!(
        (priming..priming + 64).contains(&onset),
        "{path}: the sine starts at {onset}, after {priming} priming frames"
    );
    let last = mono
        .iter()
        .rposition(|s| s.saturating_abs() >= SINE_PEAK / 2)
        .unwrap();
    assert!(
        frames - last <= 600,
        "{path}: the sine ends at {last} of {frames} frames"
    );

    // Away from the onset, the priming and the end.
    let (from, to) = (2048, frames - 2048);
    let secs = (to - from) as f64 / f64::from(rate);
    for (channel, freq) in [(0, 440.0), (1, 660.0)] {
        let got = cycles(&cap, channel, from, to) as f64;
        assert!(
            (got - freq * secs).abs() <= 2.0,
            "{path}, channel {channel}: {got} cycles in {secs:.3} s, want {freq} Hz"
        );
    }
    let window = Capture {
        rate,
        channels: 2,
        samples: cap.samples[from * 2..to * 2].to_vec(),
    };
    let rms = pcm::rms(&window, 0, to - from).unwrap();
    let want = f64::from(SINE_PEAK) / 2_147_483_648.0 / 2f64.sqrt();
    assert!(
        (rms - want).abs() <= want * 0.05,
        "{path}: level {rms:.4}, want {want:.4}"
    );
}

/// How far ahead of the player's clock each timed unpause wanted its first frame heard.
fn timed_unpauses(log: &str) -> Vec<i64> {
    plain(log)
        .lines()
        .filter(|l| l.contains("timed unpause"))
        .filter_map(|l| field(l, "ahead_ms=").parse().ok())
        .collect()
}

/// Sends a player request when dropped, even when the test fails: a later test must not start
/// grouped, or with a pref left changed.
struct Undo {
    host: String,
    port: u16,
    mac: Mac,
    args: Vec<String>,
    /// Asks LMS afterwards that the player is in no group.
    check_unsynced: bool,
}

impl Undo {
    fn new(bench: &LmsBench, mac: Mac, args: &[&str]) -> Self {
        Self {
            host: bench.host().to_owned(),
            port: bench.http_port(),
            mac,
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            check_unsynced: false,
        }
    }

    fn unsync(bench: &LmsBench, mac: Mac) -> Self {
        let mut undo = Self::new(bench, mac, &["sync", "-"]);
        undo.check_unsynced = true;
        undo
    }
}

impl Drop for Undo {
    fn drop(&mut self) {
        let (host, port, mac, args) = (self.host.clone(), self.port, self.mac, self.args.clone());
        let check = self.check_unsynced;
        // Drop cannot await, and no runtime may block inside the test's own: send it from
        // another thread.
        let undo = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let c = Client::new(HyperTransport::new(&host, port, RPC_TIMEOUT), mac);
            rt.block_on(async {
                c.player_request(args).await?;
                if !check {
                    return Ok::<_, RpcError>(String::new());
                }
                let r = c.player_request(vec!["sync".into(), "?".into()]).await?;
                Ok(r["_sync"].as_str().unwrap_or("-").to_owned())
            })
        });
        match undo.join() {
            Ok(Err(e)) => eprintln!("{}: {e}", self.args.join(" ")),
            Ok(Ok(members)) if check && members != "-" => {
                let msg = format!("{} still grouped after sync -: {members}", self.mac);
                // A second panic while unwinding would abort and hide the first failure.
                if std::thread::panicking() {
                    eprintln!("{msg}");
                } else {
                    panic!("{msg}");
                }
            }
            _ => {}
        }
    }
}

/// The members LMS lists in the sync group of `c`'s player, empty when it is in none.
async fn sync_members(c: &Client<HyperTransport>) -> String {
    let r = c
        .player_request(vec!["sync".into(), "?".into()])
        .await
        .unwrap();
    let members = r["_sync"].as_str().unwrap_or("-").to_owned();
    if members == "-" {
        String::new()
    } else {
        members
    }
}

/// A player pref as LMS reads it for that player, defaults included.
async fn player_pref(c: &Client<HyperTransport>, name: &str) -> String {
    let r = c
        .player_request(vec!["playerpref".into(), name.into(), "?".into()])
        .await
        .unwrap();
    match &r["_p2"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        other => panic!("playerpref {name} ?: {other} in {r}"),
    }
}

/// Melosik's file output and the reference capture, grouped, with their records on one clock.
struct Group {
    // Fields drop in declaration order: the ungroup must reach LMS while both players are
    // still connected.
    _unsync: Undo,
    own: Player,
    reference: ReferencePlayer,
    c_own: Client<HyperTransport>,
    c_ref: Client<HyperTransport>,
    /// Just before the group was told to play.
    played_ns: i64,
}

/// Groups Melosik with a reference and plays the click track on repeat: it lasts 30 s, a
/// whole number of periods, so the clicks stay one period apart across the repeats.
async fn grouped(bench: &LmsBench, last: u8) -> Group {
    let own = Player::start_stamped(bench, last);
    let reference = ReferencePlayer::start(bench, reference_mac(last), PLAYER_TIMEOUT).unwrap();
    let c_own = client(bench, own.mac);
    let c_ref = client(bench, reference.mac());
    seen(&c_own).await;
    seen(&c_ref).await;
    full_volume(&c_own).await;
    full_volume(&c_ref).await;
    request(&c_own, &["sync", &reference.mac().to_string()]).await;
    let _unsync = Undo::unsync(bench, own.mac);
    let members = sync_members(&c_own).await;
    assert!(
        members.contains(&reference.mac().to_string()),
        "melosik is not synced with the reference: {members:?}"
    );
    // LMS leaves a member alone below this deviation: the offset threshold sits under it.
    for c in [&c_own, &c_ref] {
        assert_eq!(
            player_pref(c, "minSyncAdjust").await,
            "10",
            "{}",
            c.player()
        );
    }

    request(&c_ref, &["playlist", "repeat", "1"]).await;
    // LMS starts a group with a timed unpause once every member has buffered.
    let played_ns = now_ns();
    request(&c_ref, &["playlist", "play", CLICKS]).await;
    until(&c_own, "melosik playback", EVENT_TIMEOUT, playing).await;
    until(&c_ref, "reference playback", EVENT_TIMEOUT, playing).await;
    Group {
        _unsync,
        own,
        reference,
        c_own,
        c_ref,
        played_ns,
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn melosik_and_the_reference_play_together_in_one_sync_group() {
    let bench = bench();
    let g = grouped(&bench, 18).await;
    let (start, reference_restarts, own_restarts) = start_offsets(&g).await;
    start_in_sync(&start, &reference_restarts, &own_restarts);
    let ahead = timed_unpauses(&g.own.log());
    assert!(
        ahead.iter().any(|&ms| ms > 0),
        "no timed unpause ahead of the player's clock: {ahead:?}"
    );

    // LMS counts a play delay as that much more behind: Melosik skips ahead by it, and the
    // reference catches up once it is back to 0. Declared after the ungroup, so dropped before
    // it.
    let _delay = Undo::new(&bench, g.own.mac, &["playerpref", "playDelay", "0"]);
    let delay = PLAY_DELAY_MS.to_string();
    let mark = now_ns();
    request(&g.c_own, &["playerpref", "playDelay", &delay]).await;
    let (moves, delayed) = settled_after(&g, mark, DELAY_CHECK_NS).await;
    eprintln!("play delay {PLAY_DELAY_MS} ms, LMS moved: {moves:?}");
    in_sync(
        "with the play delay",
        &delayed,
        -PLAY_DELAY_MS * 1_000_000,
        CORRECTED_THRESHOLD_NS,
    );

    let mark = now_ns();
    request(&g.c_own, &["playerpref", "playDelay", "0"]).await;
    let (moves, back) = settled_after(&g, mark, DELAY_CHECK_NS).await;
    eprintln!("play delay back to 0, LMS moved: {moves:?}");
    in_sync("after the play delay", &back, 0, CORRECTED_THRESHOLD_NS);

    request(&g.c_ref, &["pause", "1"]).await;
    until(&g.c_own, "melosik pause", EVENT_TIMEOUT, |np| {
        np.mode == PlayMode::Pause
    })
    .await;
    // Both restart at the same time, Melosik ahead by about the output it had queued at the
    // pause; LMS corrects it at its first check, `docs/software/lms.md#group-sync`.
    let mark = now_ns();
    request(&g.c_ref, &["pause", "0"]).await;
    until(&g.c_own, "melosik resume", EVENT_TIMEOUT, playing).await;
    until(&g.c_ref, "reference resume", EVENT_TIMEOUT, playing).await;
    let (moves, resumed) = settled_after(&g, mark, RESUME_CHECK_NS).await;
    eprintln!("resume, LMS moved: {moves:?}");
    in_sync("after the resume", &resumed, 0, CORRECTED_THRESHOLD_NS);
}

#[tokio::test]
#[ignore = "needs the LMS bench and minutes: bin/test <worktree> lms_long"]
async fn melosik_holds_its_group_offset_over_minutes() {
    let bench = bench();
    let mut g = grouped(&bench, 25).await;
    let (start, reference_restarts, own_restarts) = start_offsets(&g).await;
    start_in_sync(&start, &reference_restarts, &own_restarts);
    // Per side, the last click counted: the next minute starts right after it.
    let mut since = [now_ns(); 2];
    // Not moved by a minute left out: the offset it could not judge may still be there.
    let mut kept_at = since[0];
    let mut disturbed = !reference_restarts.is_empty();
    let mut slide = [0; 2];
    let mut own_moves = 0;
    let (mut kept, mut loaded) = (0, [0; 3]);
    for minute in 1.. {
        if kept == LONG_RUN_MINUTES {
            break;
        }
        assert!(
            loaded.iter().sum::<u32>() <= LOADED_MINUTES_MAX,
            "{}minutes never quiet for {QUIET_NS} ns within {QUIET_TIMEOUT:?}: melosik moved or \
             restarted last in {}, the reference in {}, no click measured in {}: host too \
             loaded unless melosik's",
            quiet_load_mark(loaded),
            loaded[0],
            loaded[1],
            loaded[2]
        );
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert!(g.own.alive(), "melosik exited");
        let first = since[0].min(since[1]);
        let (own, reference) = g.sides(Tail::since(first));
        let mut moved = [0; 2];
        // Whether a side's stamping schedule restarted meanwhile: a stalled output, which LMS may
        // then correct.
        let mut restarts = [(0, 0); 2];
        for (i, side) in [&own, &reference].into_iter().enumerate() {
            let steps: Vec<_> = side
                .steps()
                .into_iter()
                .filter(|s| s.heard_ns > since[i])
                .collect();
            moved[i] = steps.iter().filter(|s| s.moved()).count();
            slide[i] += steps
                .iter()
                .filter(|s| !s.moved())
                .map(Step::content_ns)
                .sum::<i64>();
            restarts[i] = side.restarts_after(since[i]);
            if let Some(last) = steps.last() {
                since[i] = last.heard_ns;
            }
        }
        eprintln!(
            "minute {minute}: LMS moved melosik {} and the reference {} times",
            moved[0], moved[1]
        );
        eprintln!(
            "minute {minute}: slid on their own, melosik {:.3} ms, the reference {:.3} ms",
            slide[0] as f64 / 1e6,
            slide[1] as f64 / 1e6
        );
        eprintln!(
            "minute {minute}: schedule restarts, melosik {} ({:.3} ms), the reference {} \
             ({:.3} ms)",
            restarts[0].0,
            restarts[0].1 as f64 / 1e6,
            restarts[1].0,
            restarts[1].1 as f64 / 1e6
        );
        // LMS's corrections keep the offset within its bound while Melosik drifts: its own slide
        // and its moves not explained by a stall are bounded apart.
        own_moves += moved[0].saturating_sub(restarts[0].0);
        assert!(
            own_moves <= OWN_MOVES_MAX,
            "minute {minute}: LMS moved melosik {own_moves} times without a stall of its output"
        );
        assert!(
            slide[0].abs() <= SYNC_THRESHOLD_NS,
            "minute {minute}: melosik slid {} ns on its own",
            slide[0]
        );
        disturbed |= moved[0] + moved[1] + restarts[0].0 + restarts[1].0 > 0;
        let (seen, o) = quiet_offsets(&g, first, now_ns()).await;
        disturbed |= seen;
        let (o, measured_to) = match o {
            Ok(judged) => judged,
            Err(side) => {
                let i = side.unwrap_or(2);
                loaded[i] += 1;
                let who = ["melosik", "the reference", "neither side"][i];
                eprintln!(
                    "minute {minute}: never quiet for {QUIET_NS} ns within {QUIET_TIMEOUT:?}, \
                     last disturbed: {who}; not counted"
                );
                continue;
            }
        };
        let bound = if disturbed {
            CORRECTED_THRESHOLD_NS
        } else {
            SYNC_THRESHOLD_NS
        };
        minute_in_sync(&format!("minute {minute}"), &o, bound, || {
            let (own, reference) = g.sides(Tail::since(kept_at));
            [own, reference].map(|s| s.restarts_between(kept_at, measured_to).1)
        });
        kept += 1;
        kept_at = measured_to;
    }
}

/// `CLOCK_MONOTONIC`, the clock of both records.
fn now_ns() -> i64 {
    RealTime::default().origin().as_nanos() as i64
}

/// `docs/software/tests.md`, "Group offset": under LMS's 10 ms correction floor, above the
/// stamping budget.
const SYNC_THRESHOLD_NS: i64 = 6_000_000;
/// Once a side's audio moved or its schedule restarted, the offset is where LMS's own view of
/// the group puts it: within its 10 ms floor, plus the stamping budget (same section).
const CORRECTED_THRESHOLD_NS: i64 = 13_000_000;
/// Group resume: LMS starts the players 200 ms ahead and checks the sync 2 s later, then
/// once a second.
const RESUME_CHECK_NS: i64 = 4_000_000_000;
/// A play delay change: LMS checks the sync about once a second, and the skip is heard within
/// another (1.6 s on the bench).
const DELAY_CHECK_NS: i64 = 3_000_000_000;
const PERIOD_NS: i64 = PERIOD * 1_000_000_000 / RATE as i64;
/// Above the stamping error, under the smallest correction LMS makes.
const JUMP_NS: i64 = 5_000_000;
const PLAY_DELAY_MS: i64 = 50;
/// Clicks measured at each point; each needs a period after it.
const MEASURED: usize = 3;
/// Starts the panic message of every verdict "the host was too loaded to measure"; bin/lib/tests.sh
/// runs such a test again. A message without it is never retried.
const LOAD_VERDICT: &str = "[bench-load]";
const MEASURE_TIMEOUT: Duration = Duration::from_secs(30);
/// Each poll reads megabytes: not faster, on a two-core host that also runs both players.
const MEASURE_POLL: Duration = Duration::from_secs(1);
/// LMS may move the group again a check later: clicks this long after its last move.
const SETTLE_NS: i64 = 2_000_000_000;
/// The longest time measured before LMS corrects a group, after a resume
/// (`docs/software/tests.md`, "Group offset").
const CORRECTION_NS: i64 = 2_300_000_000;
/// What a group needs without a step to be measured: the correction, the settling, then the
/// clicks and the one before them.
const UNSETTLED_NS: i64 = CORRECTION_NS + SETTLE_NS + (MEASURED as i64 + 1) * PERIOD_NS;
const LONG_RUN_MINUTES: u32 = 5;
/// LMS reads each player's position from its status, one a second, and checks the sync about
/// once a second: 10 s leaves several checks after a change, as a player without accurate play
/// points needs 8 statuses before LMS sees it.
const QUIET_NS: i64 = 10_000_000_000;
const QUIET_TIMEOUT: Duration = Duration::from_secs(60);
/// Minutes left out on a loaded host before the run gives up.
const LOADED_MINUTES_MAX: u32 = 3;
/// LMS moves Melosik only once it plays 10 ms behind: once per run is a loaded host, more is a
/// drift. A second move means the first did not hold: Melosik fell behind again.
const OWN_MOVES_MAX: usize = 1;
/// A move shows between two clicks: the margin keeps the click before the span's first one.
const TAIL_MARGIN: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy)]
enum Tail {
    Whole,
    /// Enough for the clicks after a mark taken just before the poll.
    Last,
    Frames(usize),
}

impl Tail {
    fn since(mark_ns: i64) -> Self {
        let span = Duration::from_nanos((now_ns() - mark_ns) as u64) + TAIL_MARGIN;
        Self::Frames(span.as_millis() as usize * RATE as usize / 1000)
    }

    fn frames(self) -> usize {
        match self {
            Self::Whole => usize::MAX,
            Self::Last => 20 * RATE as usize,
            Self::Frames(n) => n,
        }
    }
}

impl Group {
    /// Melosik's side, then the reference's.
    fn sides(&self, tail: Tail) -> (Side, Side) {
        let own = Side::read(
            &self.own.out(),
            OWN_FORMAT,
            &self.own.stamps(),
            |b| stamps::lead_ns(b, frame_bytes(OWN_FORMAT), RATE),
            tail.frames(),
        );
        let o = self.reference.options();
        let reference = Side::read(
            &self.reference.capture(),
            o.capture_format(),
            &self.reference.stamps(),
            |b| o.lead_ns(b),
            tail.frames(),
        );
        (own, reference)
    }
}

const OWN_FORMAT: RawFormat = RawFormat {
    width: Width::S32,
    rate: RATE,
    channels: 2,
};

fn frame_bytes(f: RawFormat) -> usize {
    let sample = match f.width {
        Width::S16 => 2,
        Width::S32 => 4,
    };
    sample * usize::from(f.channels)
}

fn frames_ns(frames: usize) -> i64 {
    frames as i64 * 1_000_000_000 / i64::from(RATE)
}

/// The last frames of a stamped capture, its stamps moved to start with them.
struct Side {
    mono: Vec<i32>,
    blocks: Vec<Block>,
    lead_ns: i64,
    clicks: Vec<usize>,
}

impl Side {
    fn read(
        capture: &Path,
        format: RawFormat,
        record: &Path,
        lead: impl Fn(&[Block]) -> i64,
        tail: usize,
    ) -> Self {
        // The capture first: a block is written before its stamp line.
        let (cap, start) = read_tail(capture, format, tail);
        let all = read_stamps(record);
        let lead_ns = lead(&all);
        let blocks = all
            .iter()
            .filter(|b| b.first + b.frames > start)
            .map(|b| {
                let cut = start.saturating_sub(b.first);
                Block {
                    first: b.first + cut - start,
                    frames: b.frames - cut,
                    at_ns: b.at_ns + frames_ns(cut),
                    ..*b
                }
            })
            .collect();
        let mono = cap.mono();
        let clicks = pcm::markers(&mono, LOUD, 5000);
        Self {
            mono,
            blocks,
            lead_ns,
            clicks,
        }
    }

    /// When `frame` is heard, the lead taken out.
    fn heard(&self, frame: usize) -> Option<i64> {
        let t = stamps::frame_time(&self.blocks, frame, RATE).ok()?;
        Some(t - self.lead_ns)
    }

    /// A period after the click, so the content search fits, on a schedule kept throughout.
    fn measurable(&self, click: usize) -> bool {
        let span = click.saturating_sub(1000)..click + PERIOD as usize;
        click >= 1000
            && span.end <= self.mono.len()
            && stamps::window(&self.blocks, span, RATE, TICK_NS).is_ok_and(|w| w.valid(LATE_MAX_NS))
    }

    /// The capture holds the whole period after `click`, and a block there was read more than
    /// `LATE_MAX_NS` after its tick. A click still being written, or a restarted schedule, is not
    /// late: neither says the host is loaded.
    fn late(&self, click: usize) -> bool {
        let span = click.saturating_sub(1000)..click + PERIOD as usize;
        click >= 1000
            && span.end <= self.mono.len()
            && stamps::window(&self.blocks, span, RATE, TICK_NS)
                .is_ok_and(|w| w.blocks > 0 && w.late_ns > LATE_MAX_NS)
    }

    /// The block holding `click` was read within `LATE_MAX_NS` of its tick.
    fn on_time(&self, click: usize) -> bool {
        stamps::window(&self.blocks, click..click + 1, RATE, TICK_NS)
            .is_ok_and(|w| w.valid(LATE_MAX_NS))
    }

    fn stamped(&self, from: usize) -> Stamped<'_> {
        Stamped {
            mono: &self.mono,
            from,
            blocks: &self.blocks,
            rate: RATE,
            lead_ns: self.lead_ns,
        }
    }

    /// Each click read on time against the one before. A late click's stamp is left out rather
    /// than counted twice, once each way; a move it carried shows on the next click.
    fn steps(&self) -> Vec<Step> {
        let heard: Vec<_> = self
            .clicks
            .iter()
            .filter(|&&c| self.on_time(c))
            .filter_map(|&c| Some((c, self.heard(c)?)))
            .collect();
        heard
            .windows(2)
            .map(|w| {
                let ((c0, t0), (c1, t1)) = (w[0], w[1]);
                Step {
                    heard_ns: t1,
                    off_ns: off_period(t1 - t0),
                    schedule_ns: self
                        .restarts()
                        .filter(|r| r.frame > c0 && r.frame <= c1)
                        .map(|r| r.off_ns)
                        .sum(),
                }
            })
            .collect()
    }

    /// Clicks more than `JUMP_NS` off: a skip, a timed pause, or an output that ran dry.
    fn jumps(&self) -> Vec<(i64, i64)> {
        self.steps()
            .into_iter()
            .filter(|s| s.off_ns.abs() > JUMP_NS)
            .map(|s| (s.heard_ns, s.off_ns))
            .collect()
    }

    /// Where the stamping schedule restarted: the audio after it is heard that much later.
    fn restarts(&self) -> impl Iterator<Item = Restart> + '_ {
        self.blocks
            .windows(2)
            .map(|w| Restart {
                frame: w[1].first,
                heard_ns: w[1].at_ns - self.lead_ns,
                off_ns: w[1].at_ns - w[0].at_ns - frames_ns(w[1].first - w[0].first),
            })
            .filter(|r| r.off_ns.abs() > TICK_NS)
    }

    /// When the last audio captured is heard.
    fn captured_until(&self) -> Option<i64> {
        self.blocks
            .last()
            .map(|b| b.at_ns + frames_ns(b.frames) - self.lead_ns)
    }

    /// Schedule restarts heard after `since`, and how far they moved the stamps in all.
    fn restarts_after(&self, since: i64) -> (usize, i64) {
        self.restarts_between(since, i64::MAX)
    }

    /// The same, for those heard after `since` and up to `until`.
    fn restarts_between(&self, since: i64, until: i64) -> (usize, i64) {
        self.restarts()
            .filter(|r| r.heard_ns > since && r.heard_ns <= until)
            .fold((0, 0), |(n, sum), r| (n + 1, sum + r.off_ns))
    }

    /// When, after `since`, this side's audio moved or its schedule restarted.
    fn disturbances(&self, since: i64) -> Vec<i64> {
        let moves = self
            .steps()
            .into_iter()
            .filter(Step::moved)
            .map(|s| s.heard_ns);
        moves
            .chain(self.restarts().map(|r| r.heard_ns))
            .filter(|&t| t > since)
            .collect()
    }
}

/// A click read on time against the one before it.
struct Step {
    heard_ns: i64,
    /// Off a whole number of periods.
    off_ns: i64,
    /// What the schedule restarts between the two clicks add to `off_ns`.
    schedule_ns: i64,
}

impl Step {
    /// The audio itself moved: a skip, a timed pause, or audio added or lost.
    fn content_ns(&self) -> i64 {
        off_period(self.off_ns - self.schedule_ns)
    }

    fn moved(&self) -> bool {
        self.content_ns().abs() > JUMP_NS
    }
}

struct Restart {
    /// The first frame stamped on the new schedule.
    frame: usize,
    heard_ns: i64,
    off_ns: i64,
}

/// `ns` off the nearest whole number of periods.
fn off_period(ns: i64) -> i64 {
    (ns + PERIOD_NS / 2).rem_euclid(PERIOD_NS) - PERIOD_NS / 2
}

/// The writers are still appending: the last line may be cut, and is left for the next read.
fn read_stamps(record: &Path) -> Vec<Block> {
    let text = std::fs::read_to_string(record)
        .unwrap_or_else(|e| panic!("stamp record {}: {e}", record.display()));
    let whole = text.rfind('\n').map_or("", |end| &text[..=end]);
    stamps::parse(whole).unwrap_or_else(|e| panic!("stamp record {}: {e}", record.display()))
}

/// The last `frames` frames of a raw capture that may be growing, and the first one's index.
fn read_tail(path: &Path, format: RawFormat, frames: usize) -> (Capture, usize) {
    let fb = frame_bytes(format);
    let total = std::fs::metadata(path).map_or(0, |m| m.len() as usize) / fb;
    let start = total.saturating_sub(frames);
    let mut bytes = vec![0; (total - start) * fb];
    let read = File::open(path).and_then(|mut f| {
        f.seek(SeekFrom::Start((start * fb) as u64))?;
        f.read_exact(&mut bytes)
    });
    if read.is_err() {
        // Rewritten at a track open: the next poll reads the new file.
        bytes.clear();
    }
    (pcm::parse_raw(&bytes, format), start)
}

/// Offsets of the reference's clicks heard after `after_ns`, each against the Melosik click
/// heard nearest to it: positive when Melosik is late. Clicks outside a valid window on either
/// side are left out, and those whose window was read late are counted. Each offset comes with
/// when the reference's click was heard.
fn measure(own: &Side, reference: &Side, after_ns: i64) -> (Vec<(i64, StampedOffset)>, usize) {
    let search = Search {
        window: PERIOD as usize,
        max_shift: 240,
    };
    let mut offsets = Vec::new();
    let mut late = 0;
    for &cr in &reference.clicks {
        let Some(tr) = reference.heard(cr).filter(|t| *t >= after_ns) else {
            continue;
        };
        let nearest = own
            .clicks
            .iter()
            .filter_map(|&c| Some((c, own.heard(c)? - tr)))
            .min_by_key(|(_, d)| d.abs());
        let Some((co, _)) = nearest.filter(|(_, d)| d.abs() < PERIOD_NS / 2) else {
            continue;
        };
        if !(reference.measurable(cr) && own.measurable(co)) {
            late += usize::from(reference.late(cr) || own.late(co));
            continue;
        }
        // Start the search before the click, so it sits inside the window.
        let o = stamped_offset(
            &reference.stamped(cr - 1000),
            &own.stamped(co - 1000),
            search,
        )
        .unwrap();
        offsets.push((tr, o));
    }
    (offsets, late)
}

/// Polls both captures until `MEASURED` clicks are measured. Returns them, and the schedule
/// restarts of the reference, then of Melosik, since the group was told to play.
async fn start_offsets(g: &Group) -> (Vec<(i64, StampedOffset)>, Vec<Restart>, Vec<Restart>) {
    let deadline = Instant::now() + MEASURE_TIMEOUT;
    loop {
        let (own, reference) = g.sides(Tail::Whole);
        let (mut offsets, late) = measure(&own, &reference, 0);
        if offsets.len() >= MEASURED {
            offsets.truncate(MEASURED);
            let restarted = |side| restarts_since(side, g.played_ns);
            return (offsets, restarted(&reference), restarted(&own));
        }
        assert!(
            Instant::now() < deadline,
            "{}{} of {MEASURED} clicks measured after {MEASURE_TIMEOUT:?}, {late} in a window \
             late by more than {LATE_MAX_NS} ns",
            load_mark(offsets.len(), late),
            offsets.len()
        );
        tokio::time::sleep(MEASURE_POLL).await;
    }
}

fn restarts_since(side: &Side, since_ns: i64) -> Vec<Restart> {
    side.restarts().filter(|r| r.heard_ns > since_ns).collect()
}

/// The bound of each start offset, from when its click was heard. A restart of the reference's
/// schedule leaves the offset wherever LMS does not correct it, so a later click is judged as
/// after a move. `None` when no click was heard before it: nothing is known of the start.
fn start_bounds(heard_ns: &[i64], restart_ns: Option<i64>) -> Option<Vec<i64>> {
    let before = |t: i64| restart_ns.is_none_or(|r| t < r);
    let bound = |t| {
        if before(t) {
            SYNC_THRESHOLD_NS
        } else {
            CORRECTED_THRESHOLD_NS
        }
    };
    heard_ns
        .iter()
        .any(|&t| before(t))
        .then(|| heard_ns.iter().map(|&t| bound(t)).collect())
}

/// A restart of Melosik may be the very defect looked for: it takes no wider bound, and is
/// blamed on the load only along with the reference, when the restarts of both sides explain
/// the whole offset. See `docs/software/tests.md`, "Group offset".
fn start_in_sync(measured: &[(i64, StampedOffset)], reference: &[Restart], own: &[Restart]) {
    let heard: Vec<i64> = measured.iter().map(|&(t, _)| t).collect();
    let heard_at = |side: &[Restart]| side.iter().map(|r| r.heard_ns).collect::<Vec<_>>();
    let along = restarted_along(&heard_at(own), &heard_at(reference));
    let explained = |tr: i64, o: &StampedOffset| {
        // Each side's restarts count up to the moment its own click was heard.
        let moved = |side: &[Restart], until_ns: i64| -> i64 {
            let before = side.iter().filter(|r| r.heard_ns <= until_ns);
            before.map(|r| r.off_ns).sum()
        };
        let without = o.corrected_ns - moved(own, tr + o.corrected_ns) + moved(reference, tr);
        along
            && reference.first().is_some_and(|r| r.heard_ns <= tr)
            && without.abs() <= SYNC_THRESHOLD_NS
            && o.content.score > 0.9
    };
    let listed = |side: &[Restart]| {
        let each = side
            .iter()
            .map(|r| format!("{} ns at {} ns", r.off_ns, r.heard_ns));
        each.collect::<Vec<_>>().join(", ")
    };
    let sides = [("melosik", own), ("the reference", reference)];
    let named = sides
        .iter()
        .filter(|(_, side)| !side.is_empty())
        .map(|(who, side)| format!("{who} by [{}]", listed(side)));
    let restarts = format!(
        "schedule restarts: {}",
        named.collect::<Vec<_>>().join(", ")
    );
    let Some(bounds) = start_bounds(&heard, reference.first().map(|r| r.heard_ns)) else {
        let lost = "the reference restarted its schedule before every click measured";
        if own.is_empty() {
            panic!("{LOAD_VERDICT} start: {lost}; {restarts}");
        }
        let mark = if measured.iter().all(|(t, o)| explained(*t, o)) {
            format!("{LOAD_VERDICT} ")
        } else {
            String::new()
        };
        panic!("{mark}start: {lost}, and melosik restarted its own too; {restarts}");
    };
    let what = if own.is_empty() && reference.is_empty() {
        "start".to_string()
    } else {
        format!("start, {restarts}")
    };
    let clicks: Vec<_> = measured
        .iter()
        .zip(bounds)
        .map(|(&(tr, o), bound_ns)| {
            if own.is_empty() {
                (tr, o, bound_ns)
            } else {
                (tr, o, SYNC_THRESHOLD_NS)
            }
        })
        .collect();
    // The first failure ends the test: the mark is for all the failing clicks or for none.
    let mut failing = clicks
        .iter()
        .filter(|(_, o, bound_ns)| !(o.content.score > 0.9 && o.corrected_ns.abs() <= *bound_ns))
        .peekable();
    let loaded = failing.peek().is_some() && failing.all(|(tr, o, _)| explained(*tr, o));
    let what = if loaded {
        format!("{LOAD_VERDICT} {what}")
    } else {
        what
    };
    for (_, o, bound_ns) in clicks {
        in_sync(&what, &[o], 0, bound_ns);
    }
}

/// Measures clicks heard `quiet_ns` after `mark` and `SETTLE_NS` after LMS's last move since
/// `mark`. Returns the moves, Melosik's first, and the offsets.
async fn settled_after(
    g: &Group,
    mark: i64,
    quiet_ns: i64,
) -> (Vec<(i64, i64)>, Vec<StampedOffset>) {
    let deadline = Instant::now() + MEASURE_TIMEOUT;
    loop {
        let (own, reference) = g.sides(Tail::Last);
        let after = |s: &Side| s.jumps().into_iter().filter(|j| j.0 > mark);
        let moves: Vec<_> = after(&own).chain(after(&reference)).collect();
        let from = moves
            .iter()
            .map(|j| j.0 + SETTLE_NS)
            .fold(mark + quiet_ns, i64::max);
        let (offsets, late) = measure(&own, &reference, from);
        if offsets.len() >= MEASURED {
            return (moves, offsets_of(&offsets));
        }
        if Instant::now() >= deadline {
            // The last seconds do not hold every restart since `mark`.
            let (own, reference) = g.sides(Tail::Whole);
            let load = settle_mark(&own, &reference, mark, offsets.len(), late);
            let restarts = |side: &Side| {
                let (count, ns) = side.restarts_after(mark);
                format!("{count} ({ns} ns in all)")
            };
            panic!(
                "{load}group not settled after {MEASURE_TIMEOUT:?}: moves {moves:?}, {late} \
                 clicks in a window late by more than {LATE_MAX_NS} ns, schedule restarts of the \
                 reference {}, of melosik {}",
                restarts(&reference),
                restarts(&own)
            );
        }
        tokio::time::sleep(MEASURE_POLL).await;
    }
}

/// The first `MEASURED` offsets of `measure`, without when they were heard.
fn offsets_of(measured: &[(i64, StampedOffset)]) -> Vec<StampedOffset> {
    measured.iter().take(MEASURED).map(|&(_, o)| o).collect()
}

/// Whether the clicks still missing are late windows. A window broken by a restart or by an
/// unfinished click is not counted as late here.
fn settled_by_load(measured: usize, late: usize) -> bool {
    late > 0 && measured + late >= MEASURED
}

/// The load marker, or nothing when late windows do not explain the missing clicks.
fn load_mark(measured: usize, late: usize) -> String {
    if settled_by_load(measured, late) {
        format!("{LOAD_VERDICT} ")
    } else {
        String::new()
    }
}

/// Each restart of Melosik was heard within a click period of one of the reference.
fn restarted_along(own_ns: &[i64], reference_ns: &[i64]) -> bool {
    own_ns
        .iter()
        .all(|&t| reference_ns.iter().any(|&r| (t - r).abs() <= PERIOD_NS))
}

/// Whether the reference restarted its schedule too often since `mark` for LMS to settle the
/// group, and melosik only along with it: a restart of its own may be the defect looked for,
/// and so may a capture that stopped while the other went on.
fn kept_moving_by_reference(own: &Side, reference: &Side, mark: i64) -> bool {
    let after = |s: &Side| -> Vec<i64> {
        let heard = s.restarts().map(|r| r.heard_ns);
        heard.filter(|&t| t > mark).collect()
    };
    let steps = after(reference);
    let (Some(own_end), Some(reference_end)) = (own.captured_until(), reference.captured_until())
    else {
        return false;
    };
    if (own_end - reference_end).abs() > UNSETTLED_NS {
        return false;
    }
    let end = own_end.max(reference_end);
    let ends: Vec<i64> = [mark]
        .into_iter()
        .chain(steps.clone())
        .chain([end])
        .collect();
    // Without a restart, a capture that stopped right after `mark` would pass.
    !steps.is_empty()
        && ends.windows(2).all(|w| w[1] - w[0] <= UNSETTLED_NS)
        && restarted_along(&after(own), &steps)
}

/// The load marker of a group that did not settle after `mark`.
fn settle_mark(own: &Side, reference: &Side, mark: i64, measured: usize, late: usize) -> String {
    if kept_moving_by_reference(own, reference, mark) {
        format!("{LOAD_VERDICT} ")
    } else {
        load_mark(measured, late)
    }
}

/// The load marker for minutes that never went quiet: a minute where melosik moved or restarted
/// last may be its own fault, so it keeps the run red on the first try.
fn quiet_load_mark(loaded: [u32; 3]) -> String {
    if loaded[0] == 0 {
        format!("{LOAD_VERDICT} ")
    } else {
        String::new()
    }
}

/// The load marker of a long run minute whose offset is beyond its bound. LMS had not yet
/// brought back a reference whose own restarts put it that far behind; melosik behind, or
/// restarting by as much as the narrow bound, may be the defect looked for.
fn offset_mark(offset_ns: i64, bound_ns: i64, own_late_ns: i64, reference_late_ns: i64) -> String {
    let beyond_ahead = offset_ns < -bound_ns;
    if beyond_ahead && reference_late_ns >= -offset_ns && own_late_ns < SYNC_THRESHOLD_NS {
        format!("{LOAD_VERDICT} ")
    } else {
        String::new()
    }
}

/// [`in_sync`] around 0 for a minute of the long run. `late_ns` gives how late the restarts
/// since the last minute kept made melosik, then the reference; it reads the captures again, so
/// only a failure asks for it.
fn minute_in_sync(
    what: &str,
    offsets: &[StampedOffset],
    bound_ns: i64,
    late_ns: impl FnOnce() -> [i64; 2],
) {
    print_offsets(what, offsets);
    for o in offsets {
        assert!(o.content.score > 0.9, "{what}: {o:?}");
    }
    let beyond = |o: &&StampedOffset| o.corrected_ns.abs() > bound_ns;
    if !offsets.iter().any(|o| beyond(&o)) {
        return;
    }
    let [own, reference] = late_ns();
    let mark = |o: &StampedOffset| offset_mark(o.corrected_ns, bound_ns, own, reference);
    // One offset the load does not explain keeps the whole minute unmarked.
    let worst = offsets.iter().filter(beyond).min_by_key(|o| mark(o).len());
    if let Some(o) = worst {
        panic!(
            "{}{what}: want 0 ns within {bound_ns} ns, {o:?}; since the last minute kept, \
             restarts made melosik late by {own} ns and the reference by {reference} ns",
            mark(o)
        );
    }
}

#[cfg(test)]
mod load_verdict {
    use super::*;

    /// A capture of `frames` frames stamped in blocks of 1000, the blocks from `restart_at`
    /// on stamped `restart_ns` later and every block read `late_ns` after its tick.
    fn side(frames: usize, clicks: &[usize], late_ns: i64, restart: (usize, i64)) -> Side {
        let mut mono = vec![0; frames];
        for &c in clicks {
            mono[c] = CLICK_PEAK;
        }
        let blocks = (0..frames / 1000)
            .map(|i| Block {
                first: i * 1000,
                frames: 1000,
                at_ns: frames_ns(i * 1000) + if i * 1000 >= restart.0 { restart.1 } else { 0 },
                late_ns,
                pipe_bytes: 0,
            })
            .collect();
        Side {
            mono,
            blocks,
            lead_ns: 0,
            clicks: clicks.to_vec(),
        }
    }

    fn missing(s: &Side) -> (usize, usize) {
        let (offsets, late) = measure(s, s, 0);
        (offsets.len(), late)
    }

    const LONG: usize = 4 * PERIOD as usize;
    const NEVER: (usize, i64) = (usize::MAX, 0);

    #[test]
    fn an_unfinished_last_click_is_not_load() {
        let s = side(LONG, &[LONG - 5000], LATE_MAX_NS * 5, NEVER);
        let (measured, late) = missing(&s);
        assert_eq!((measured, late), (0, 0));
        assert!(!settled_by_load(measured, late));
    }

    #[test]
    fn a_restart_of_two_ms_is_not_load() {
        let click = PERIOD as usize;
        let s = side(LONG, &[click], 0, (click + 5000, 2_000_000));
        let (measured, late) = missing(&s);
        assert_eq!((measured, late), (0, 0));
        assert!(!settled_by_load(measured, late));
    }

    #[test]
    fn late_windows_are_load() {
        let p = PERIOD as usize;
        let s = side(6 * p, &[p, 2 * p, 3 * p], LATE_MAX_NS * 5, NEVER);
        let (measured, late) = missing(&s);
        assert_eq!((measured, late), (0, 3));
        assert!(settled_by_load(measured, late));
        assert!(!settled_by_load(0, 0));
    }

    #[test]
    fn only_late_windows_mark_the_verdict() {
        assert_eq!(load_mark(0, 3), format!("{LOAD_VERDICT} "));
        assert_eq!(load_mark(2, 1), format!("{LOAD_VERDICT} "));
        assert_eq!(load_mark(0, 0), "");
        assert_eq!(load_mark(1, 1), "");
    }

    const OFFSET_NS: i64 = -88_666_000;
    const REFERENCE_LATE_NS: i64 = 225_567_000;
    const OWN_LATE_NS: i64 = 4_731_000;

    fn minute_mark(offset: i64, own_late: i64, reference_late: i64) -> String {
        offset_mark(offset, CORRECTED_THRESHOLD_NS, own_late, reference_late)
    }

    fn marked() -> String {
        format!("{LOAD_VERDICT} ")
    }

    #[test]
    fn melosik_ahead_of_a_reference_late_by_its_restarts_is_load() {
        let mark = minute_mark(OFFSET_NS, OWN_LATE_NS, REFERENCE_LATE_NS);
        assert_eq!(mark, marked());
    }

    #[test]
    fn melosik_behind_the_reference_is_not_load() {
        assert_eq!(minute_mark(-OFFSET_NS, OWN_LATE_NS, REFERENCE_LATE_NS), "");
    }

    #[test]
    fn an_offset_within_its_bound_is_not_load() {
        let at_bound = -CORRECTED_THRESHOLD_NS;
        assert_eq!(minute_mark(at_bound, 0, REFERENCE_LATE_NS), "");
        assert_eq!(minute_mark(at_bound - 1, 0, REFERENCE_LATE_NS), marked());
    }

    #[test]
    fn a_reference_late_by_less_than_the_offset_is_not_load() {
        assert_eq!(minute_mark(OFFSET_NS, 0, 0), "");
        assert_eq!(minute_mark(OFFSET_NS, 0, -OFFSET_NS - 1), "");
        assert_eq!(minute_mark(OFFSET_NS, 0, -OFFSET_NS), marked());
    }

    #[test]
    fn a_melosik_late_by_the_narrow_bound_is_not_load() {
        let mark = |own| minute_mark(OFFSET_NS, own, REFERENCE_LATE_NS);
        assert_eq!(mark(SYNC_THRESHOLD_NS), "");
        assert_eq!(mark(SYNC_THRESHOLD_NS - 1), marked());
    }

    #[test]
    fn lateness_counts_the_restarts_between_two_measures() {
        // Seven restarts of 2 ms on either side of 15 s.
        let restarts: Vec<usize> = [20, 40, 60, 80, 170, 190, 210].map(at).to_vec();
        let reference = restarting(&restarts);
        let mark = |since, until| {
            let late = reference
                .restarts_between(frames_ns(since), frames_ns(until))
                .1;
            minute_mark(-CORRECTED_THRESHOLD_NS - 1, 0, late)
        };
        assert_eq!(mark(0, at(250)), marked());
        assert_eq!(mark(at(150), at(250)), "");
        assert_eq!(mark(0, at(150)), "");
    }

    fn judged(offsets_ns: &[i64]) -> Vec<StampedOffset> {
        offsets_ns
            .iter()
            .map(|&corrected_ns| StampedOffset {
                content: pcm::Offset {
                    frames: 0,
                    score: 1.0,
                },
                raw_ns: corrected_ns,
                corrected_ns,
                late_ns: 0,
            })
            .collect()
    }

    /// The message a minute of the long run fails with, on these offsets.
    fn minute_failure(offsets_ns: &[i64]) -> String {
        let offsets = judged(offsets_ns);
        let late = || [OWN_LATE_NS, REFERENCE_LATE_NS];
        let panic = std::panic::catch_unwind(|| {
            minute_in_sync("minute 4", &offsets, CORRECTED_THRESHOLD_NS, late)
        })
        .unwrap_err();
        panic.downcast_ref::<String>().unwrap().clone()
    }

    #[test]
    fn a_minute_the_load_explains_starts_its_failure_with_the_marker() {
        let failure = minute_failure(&[0, OFFSET_NS]);
        assert!(
            failure.starts_with(&format!("{}minute 4: ", marked())),
            "{failure}"
        );
    }

    #[test]
    fn a_minute_with_an_offset_the_load_does_not_explain_is_not_marked() {
        let failure = minute_failure(&[OFFSET_NS, -OFFSET_NS]);
        assert!(failure.starts_with("minute 4: "), "{failure}");
    }

    #[test]
    fn a_minute_within_its_bound_reads_no_lateness() {
        let offsets = judged(&[0, -CORRECTED_THRESHOLD_NS]);
        minute_in_sync(
            "minute 4",
            &offsets,
            CORRECTED_THRESHOLD_NS,
            || unreachable!(),
        );
    }

    /// Frames in `tenths` of a second.
    const fn at(tenths: usize) -> usize {
        tenths * RATE as usize / 10
    }

    /// `frames` of capture whose schedule restarts 2 ms later at each of `restarts`.
    fn captured(frames: usize, restarts: &[usize]) -> Side {
        let mut s = side(frames, &[], 0, NEVER);
        for b in &mut s.blocks {
            b.at_ns += 2_000_000 * restarts.iter().filter(|&&r| b.first >= r).count() as i64;
        }
        s
    }

    fn restarting(restarts: &[usize]) -> Side {
        captured(at(300), restarts)
    }

    /// Every 3 s until the end of the capture.
    fn stalling() -> Vec<usize> {
        (1..10).map(|i| at(30 * i)).collect()
    }

    fn mark_after(own: &[usize], reference: &[usize], since: usize) -> String {
        let (own, reference) = (restarting(own), restarting(reference));
        settle_mark(&own, &reference, frames_ns(since), 0, 0)
    }

    #[test]
    fn a_reference_that_keeps_restarting_is_load() {
        let load = format!("{LOAD_VERDICT} ");
        assert_eq!(mark_after(&[], &stalling(), 0), load);
    }

    #[test]
    fn a_restart_of_melosik_beside_one_of_the_reference_is_load() {
        let load = format!("{LOAD_VERDICT} ");
        assert_eq!(mark_after(&[at(62)], &stalling(), 0), load);
        assert_eq!(mark_after(&[at(58)], &stalling(), 0), load);
    }

    #[test]
    fn a_restart_of_melosik_alone_is_not_load() {
        assert_eq!(mark_after(&[at(62), at(97)], &stalling(), 0), "");
    }

    #[test]
    fn a_reference_left_alone_long_enough_to_settle_is_not_load() {
        let without = |from: usize, to: usize| {
            let mut restarts = stalling();
            restarts.retain(|&r| r < at(from) || r > at(to));
            mark_after(&[], &restarts, 0)
        };
        assert_eq!(without(120, 150), "");
        assert_eq!(without(30, 60), "");
        assert_eq!(without(240, 270), "");
    }

    #[test]
    fn restarts_before_the_mark_count_for_nothing() {
        let since = at(100);
        let load = format!("{LOAD_VERDICT} ");
        assert_eq!(mark_after(&[at(45)], &stalling(), since), load);
        let mut restarts = stalling();
        restarts.retain(|&r| r < since || r > at(170));
        assert_eq!(mark_after(&[], &restarts, since), "");
    }

    #[test]
    fn a_capture_that_stopped_after_the_mark_is_not_load() {
        assert_eq!(mark_after(&[], &stalling(), at(290)), "");
    }

    #[test]
    fn the_span_without_a_restart_of_the_reference_is_the_bound() {
        // The value `docs/software/tests.md` states.
        assert_eq!(UNSETTLED_NS, 6_300_000_000);
        let restarts: Vec<usize> = (3..10).map(|i| at(30 * i)).collect();
        let (own, reference) = (restarting(&[]), restarting(&restarts));
        let first = reference.restarts().next().unwrap().heard_ns;
        let mark = |gap: i64| settle_mark(&own, &reference, first - gap, 0, 0);
        assert_eq!(mark(UNSETTLED_NS), format!("{LOAD_VERDICT} "));
        assert_eq!(mark(UNSETTLED_NS + 1), "");
    }

    #[test]
    fn the_span_runs_to_the_later_end_of_the_captures() {
        let mark = |own: &Side, reference: &Side| settle_mark(own, reference, 0, 0, 0);
        assert_eq!(mark(&captured(at(340), &[]), &restarting(&stalling())), "");
        let mut restarts = stalling();
        restarts.retain(|&r| r <= at(240));
        let reference = captured(at(320), &restarts);
        assert_eq!(mark(&captured(at(260), &[]), &reference), "");
    }

    #[test]
    fn a_capture_that_stopped_while_the_other_went_on_is_not_load() {
        let (short, long) = (captured(at(200), &[]), restarting(&stalling()));
        assert_eq!(settle_mark(&short, &long, 0, 0, 0), "");
        let mut restarts = stalling();
        restarts.retain(|&r| r < at(200));
        let (long, short) = (restarting(&[]), captured(at(200), &restarts));
        assert_eq!(settle_mark(&long, &short, 0, 0, 0), "");
    }

    #[test]
    fn the_end_of_a_capture_is_taken_net_of_its_lead() {
        let lead_ns = 10_000_000_000;
        let mut own = restarting(&[]);
        own.lead_ns = lead_ns;
        for b in &mut own.blocks {
            b.at_ns += lead_ns;
        }
        let mark = settle_mark(&own, &restarting(&stalling()), 0, 0, 0);
        assert_eq!(mark, format!("{LOAD_VERDICT} "));
    }

    #[test]
    fn late_clicks_still_mark_a_group_that_does_not_settle() {
        let s = restarting(&[]);
        assert_eq!(settle_mark(&s, &s, 0, 0, 3), format!("{LOAD_VERDICT} "));
        assert_eq!(settle_mark(&s, &s, 0, 1, 1), "");
    }

    #[test]
    fn minutes_lost_to_melosik_are_not_load() {
        assert_eq!(quiet_load_mark([0, 2, 1]), format!("{LOAD_VERDICT} "));
        assert_eq!(quiet_load_mark([1, 0, 0]), "");
        assert_eq!(quiet_load_mark([3, 2, 1]), "");
    }

    const P: usize = PERIOD as usize;
    const CLICKED: [usize; 4] = [P, 2 * P, 3 * P, 4 * P];
    const AHEAD_NS: i64 = -476_000;
    const STALL_NS: i64 = 8_304_000;

    /// A side whose every block is stamped `shift_ns` later.
    fn shifted(shift_ns: i64) -> Side {
        side(6 * P, &CLICKED, 0, (0, shift_ns))
    }

    /// A side whose schedule restarts `STALL_NS` later at `frame`.
    fn stalled(frame: usize) -> Side {
        side(6 * P, &CLICKED, 0, (frame, STALL_NS))
    }

    fn start(own: &Side, reference: &Side) -> Vec<i64> {
        let (mut offsets, _) = measure(own, reference, 0);
        offsets.truncate(MEASURED);
        let restarts = |side| restarts_since(side, 0);
        start_in_sync(&offsets, &restarts(reference), &restarts(own));
        offsets.iter().map(|(_, o)| o.corrected_ns).collect()
    }

    #[test]
    fn a_click_after_a_restart_of_the_reference_takes_the_wider_bound() {
        let measured = start(&shifted(AHEAD_NS), &stalled(3 * P + 5000));
        assert_eq!(measured, [AHEAD_NS, AHEAD_NS, AHEAD_NS - STALL_NS]);
    }

    #[test]
    #[should_panic(expected = "[bench-load] start")]
    fn a_restart_before_the_first_click_says_nothing_of_the_start() {
        start(&shifted(AHEAD_NS), &stalled(P - 5000));
    }

    #[test]
    fn a_restart_from_before_the_group_played_is_not_counted() {
        let reference = stalled(P - 5000);
        let restart = restarts_since(&reference, 0)[0].heard_ns;
        assert!(restarts_since(&reference, restart).is_empty());
    }

    #[test]
    #[should_panic(expected = "within 6000000 ns")]
    fn a_restart_of_melosik_widens_nothing() {
        start(&stalled(3 * P + 5000), &shifted(0));
    }

    fn start_failure(own: &Side, reference: &Side) -> String {
        let panic = std::panic::catch_unwind(|| start(own, reference)).unwrap_err();
        panic.downcast_ref::<String>().unwrap().clone()
    }

    const BEFORE_NS: i64 = -1_539_000;
    const OWN_STALL_NS: i64 = 9_682_000;
    const REFERENCE_STALL_NS: i64 = 54_488_000;

    /// A side stamped `shift_ns` later, whose schedule restarts `stall_ns` later at `frame`.
    fn stalled_by(shift_ns: i64, frame: usize, stall_ns: i64) -> Side {
        let mut s = side(6 * P, &CLICKED, 0, (frame, stall_ns));
        for b in &mut s.blocks {
            b.at_ns += shift_ns;
        }
        s
    }

    /// Click `i` moved 10 ms later in the audio itself, which no restart accounts for.
    fn moved(mut s: Side, i: usize) -> Side {
        let click = s.clicks[i];
        s.mono[click] = 0;
        s.mono[click + 441] = CLICK_PEAK;
        s.clicks[i] = click + 441;
        s
    }

    fn assert_load(failure: &str) {
        let marker = format!("{LOAD_VERDICT} start");
        assert!(failure.starts_with(&marker), "{failure}");
    }

    fn assert_plain(failure: &str) {
        assert!(failure.starts_with("start"), "{failure}");
    }

    #[test]
    fn both_sides_stalling_together_is_load() {
        let failure = start_failure(
            &stalled_by(BEFORE_NS, 2 * P + 5000, OWN_STALL_NS),
            &stalled_by(0, 2 * P + 5000, REFERENCE_STALL_NS),
        );
        assert_load(&failure);
        for said in ["melosik by [968", "the reference by [544"] {
            assert!(failure.contains(said), "{failure}");
        }
    }

    #[test]
    fn a_stall_of_melosik_alone_is_not_load() {
        let own = stalled_by(BEFORE_NS, 2 * P + 5000, OWN_STALL_NS);
        assert_plain(&start_failure(&own, &shifted(0)));
    }

    #[test]
    fn a_restart_of_melosik_along_the_reference_keeps_the_narrow_bound() {
        let failure = start_failure(
            &stalled_by(0, 2 * P + 5000, 10_000_000),
            &stalled_by(0, 2 * P + 5000, 2_000_000),
        );
        assert_load(&failure);
        assert!(failure.contains("within 6000000 ns"), "{failure}");
    }

    #[test]
    fn an_offset_the_stalls_of_both_sides_do_not_explain_is_not_load() {
        let own = || stalled_by(BEFORE_NS, 2 * P + 5000, OWN_STALL_NS);
        let reference = stalled_by(0, 2 * P + 5000, REFERENCE_STALL_NS);
        // Before and after a click the stalls do explain.
        for i in [2, 3] {
            assert_plain(&start_failure(&moved(own(), i), &reference));
        }
        // The offset is explained, but what plays is not the click alone.
        let mut other = own();
        other.mono[3 * P + 1000] = CLICK_PEAK;
        assert_plain(&start_failure(&other, &reference));
    }

    #[test]
    fn a_stall_of_melosik_the_reference_takes_after_the_click_is_not_load() {
        let failure = start_failure(
            &stalled_by(BEFORE_NS, 3 * P - 1500, 50_000_000),
            &stalled_by(0, 4 * P + 500, 2_000_000),
        );
        assert_plain(&failure);
    }

    #[test]
    fn a_stall_both_take_before_the_click_is_load_though_melosik_hears_its_own_after_it() {
        let failure = start_failure(
            &stalled_by(BEFORE_NS, 3 * P - 1500, 50_000_000),
            &stalled_by(0, 3 * P - 1500, 2_000_000),
        );
        assert_load(&failure);
    }

    #[test]
    fn another_stall_of_melosik_a_second_later_is_not_load() {
        let mut own = stalled_by(BEFORE_NS, 2 * P + 5000, OWN_STALL_NS);
        for b in own.blocks.iter_mut().filter(|b| b.first >= 4 * P + 5000) {
            b.at_ns += 2_000_000;
        }
        let reference = stalled_by(0, 2 * P + 5000, REFERENCE_STALL_NS);
        assert_plain(&start_failure(&own, &reference));
    }

    #[test]
    fn both_sides_stalling_before_the_first_click_is_load() {
        let failure = start_failure(
            &stalled_by(BEFORE_NS, P - 5000, OWN_STALL_NS),
            &stalled_by(0, P - 5000, REFERENCE_STALL_NS),
        );
        assert_load(&failure);
        assert!(failure.contains("melosik restarted its own"), "{failure}");
    }

    #[test]
    fn an_unexplained_offset_after_stalls_before_the_first_click_is_not_load() {
        let reference = stalled_by(0, P - 5000, REFERENCE_STALL_NS);
        for i in [0, 2] {
            let own = moved(stalled_by(BEFORE_NS, P - 5000, OWN_STALL_NS), i);
            assert_plain(&start_failure(&own, &reference));
        }
    }

    #[test]
    fn a_reference_stall_beyond_the_wider_bound_is_load() {
        let reference = stalled_by(0, 3 * P + 5000, 14_000_000);
        let failure = start_failure(&shifted(0), &reference);
        assert_load(&failure);
        for said in [
            "schedule restarts: the reference by [",
            "within 13000000 ns",
        ] {
            assert!(failure.contains(said), "{failure}");
        }
    }

    #[test]
    fn an_offset_beyond_the_wider_bound_a_reference_stall_does_not_explain_is_red() {
        let reference = stalled_by(0, 3 * P + 5000, 4_000_000);
        let failure = start_failure(&shifted(-10_000_000), &reference);
        assert_plain(&failure);
    }

    #[test]
    #[should_panic(expected = "within 6000000 ns")]
    fn a_start_eight_ms_off_is_red() {
        start(&shifted(-8_000_000), &shifted(0));
    }

    #[test]
    #[should_panic(expected = "within 6000000 ns")]
    fn a_start_eight_ms_off_stays_red_when_the_reference_restarts_later() {
        start(&shifted(-8_000_000), &stalled(3 * P + 5000));
    }

    /// Corrected offsets of valid passes, in the order they were read within each run, in
    /// microseconds, with every core of a PC, then with 4 and with 2.
    const QUIET_US: [i64; 89] = [
        -1001, -743, 535, -422, -226, -2313, -123, -1616, 597, 320, 1435, 927, -619, 2596, 417,
        -2117, 871, 1421, -304, 198, 39, 1454, 848, -16, -2170, -735, -354, -2470, -389, 2664,
        -2068, -1235, -1608, -227, 1442, -1995, 500, -1365, -726, 223, -756, 496, 1876, 741, 1360,
        1259, -453, 562, 303, 2384, 154, 867, 2433, -141, -900, -96, 870, -20, -47, -749, -809,
        -1115, -377, -827, 2418, 1281, -1875, 965, 1992, -439, 1067, 435, -517, -232, -2009, 109,
        -1798, -924, -732, 406, 134, -1180, 1323, 1984, 646, -704, 627, -740, 977,
    ];
    const FOUR_CORES_US: [i64; 44] = [
        -2528, 332, 318, 162, -1671, -989, 741, 2194, -2567, 194, -814, 701, -1419, -882, -1246,
        -921, 465, 524, -1736, -55, -1245, 973, -1697, 718, 565, 353, -2618, 814, 988, -1347, -527,
        351, -1010, -2412, 2593, 856, 2113, -1730, -425, -102, 143, -249, -1464, 263,
    ];
    const TWO_CORES_US: [i64; 56] = [
        -432, -252, -1519, 1549, -74, -894, 238, 329, 11, -188, 259, -678, 2430, -1665, -151, 107,
        -123, -1928, 38, -818, -1537, -1165, -1491, -1592, -1764, -1385, 1930, -2584, 120, -104,
        -1395, -1163, 1120, 2281, -2199, 2121, 173, 401, 1974, -826, -1082, -541, -150, -1949, 352,
        -365, -1516, 277, 356, 1943, -2427, -1993, -25, -1070, 694, 895,
    ];
    /// Single starts far from zero seen on the bench, in microseconds.
    const ALONE_US: [i64; 5] = [3107, 3110, 3150, 3250, 3830];

    /// Every run of `CONTROL_LAST` passes in a row among the measured ones, in nanoseconds.
    fn measured_runs() -> Vec<Vec<i64>> {
        [&QUIET_US[..], &FOUR_CORES_US, &TWO_CORES_US]
            .iter()
            .flat_map(|us| us.windows(CONTROL_LAST))
            .map(|run| run.iter().map(|us| us * 1000).collect())
            .collect()
    }

    /// What the control decides, and on how many passes.
    fn control(passes: impl IntoIterator<Item = i64>) -> Option<(bool, usize)> {
        let mut seen = Vec::new();
        passes.into_iter().find_map(|ns| {
            seen.push(ns);
            zero_holds(&seen).map(|holds| (holds, seen.len()))
        })
    }

    #[test]
    fn measured_passes_hold_the_zero_at_the_first_look() {
        for run in measured_runs() {
            assert_eq!(control(run.clone()), Some((true, CONTROL_FIRST)), "{run:?}");
        }
    }

    #[test]
    fn a_constant_error_of_three_ms_is_red_on_measured_passes() {
        for run in measured_runs() {
            for error in [3_000_000, -3_000_000] {
                let off = run.iter().map(|ns| ns + error);
                assert_eq!(
                    control(off),
                    Some((false, CONTROL_LAST)),
                    "{error}: {run:?}"
                );
            }
        }
    }

    #[test]
    fn one_start_off_does_not_turn_measured_passes_red() {
        for run in measured_runs() {
            for us in ALONE_US.into_iter().chain([6000]) {
                for (at, off) in (0..CONTROL_LAST).flat_map(|at| [(at, us), (at, -us)]) {
                    let mut run = run.clone();
                    run[at] = off * 1000;
                    let holds = control(run.clone()).map(|(holds, _)| holds);
                    assert_eq!(holds, Some(true), "{off} us at {at}: {run:?}");
                }
            }
        }
    }

    #[test]
    fn the_mean_is_judged_at_two_counts_of_passes_only() {
        let (at, over) = (ZERO_NS, ZERO_NS + 1);
        for sign in [1, -1] {
            let runs = |ns: i64, n| vec![sign * ns; n];
            assert_eq!(control(runs(at, CONTROL_FIRST - 1)), None);
            assert_eq!(
                control(runs(at, CONTROL_FIRST)),
                Some((true, CONTROL_FIRST))
            );
            assert_eq!(control(runs(over, CONTROL_LAST - 1)), None);
            assert_eq!(
                control(runs(over, CONTROL_LAST)),
                Some((false, CONTROL_LAST))
            );
            // Back under the bound at the twelfth pass, yet not judged there.
            let mut back = runs(over, CONTROL_FIRST);
            back.resize(CONTROL_LAST - 1, 0);
            assert_eq!(control(back.clone()), None);
            back.push(0);
            assert_eq!(control(back), Some((true, CONTROL_LAST)));
        }
    }

    #[test]
    fn errors_on_both_sides_cancel() {
        let split = (0..CONTROL_LAST).map(|i| if i % 2 == 0 { 4_000_000 } else { -4_000_000 });
        assert_eq!(control(split), Some((true, CONTROL_FIRST)));
    }

    #[test]
    fn a_control_without_enough_valid_passes_is_given_up() {
        assert!(!out_of_reach(0, 0));
        assert!(!out_of_reach(CONTROL_BLIND - 1, 0));
        assert!(out_of_reach(CONTROL_BLIND, 0));
        assert!(!out_of_reach(CONTROL_BLIND, 1));
        for judged in [CONTROL_FIRST, CONTROL_LAST] {
            let last = CONTROL_PASSES - 1;
            assert!(!out_of_reach(last, judged - 1));
            assert!(out_of_reach(last, judged - 2));
            assert!(out_of_reach(CONTROL_PASSES, judged - 1));
        }
    }

    /// From the stamps to the verdict: one reference stamped `error_ns` late in every pass.
    fn control_of_stamps(error_ns: i64) -> Option<(bool, usize)> {
        control(QUIET_US[..CONTROL_LAST].iter().map(|start_us| {
            let late = shifted(start_us * 1000 + error_ns);
            let (offsets, _) = measure(&shifted(0), &late, 0);
            assert_eq!(offsets.len(), CLICKED.len());
            furthest(&offsets_of(&offsets))
        }))
    }

    #[test]
    fn stamps_three_ms_off_reach_the_verdict() {
        assert_eq!(control_of_stamps(0), Some((true, CONTROL_FIRST)));
        for error in [3_000_000, -3_000_000] {
            assert_eq!(
                control_of_stamps(error),
                Some((false, CONTROL_LAST)),
                "{error} ns"
            );
        }
    }

    #[test]
    fn a_pass_counts_for_its_worst_click() {
        let (offsets, _) = measure(&shifted(0), &stalled(3 * P + 5000), 0);
        assert_eq!(furthest(&offsets_of(&offsets)).abs(), STALL_NS);
    }
}

/// Measures clicks heard after `from_ns` and `QUIET_NS` after the last move or schedule restart
/// on either side since `mark`. Returns whether one was seen, and if the group was quiet that
/// long within `QUIET_TIMEOUT`, the offsets and the instant up to which the captures they come
/// from hold every restart; else the side disturbed last (0 for Melosik).
async fn quiet_offsets(
    g: &Group,
    mark: i64,
    from_ns: i64,
) -> (bool, Result<(Vec<StampedOffset>, i64), Option<usize>>) {
    let deadline = Instant::now() + QUIET_TIMEOUT;
    let mut seen = false;
    loop {
        let polled_at = now_ns();
        let (own, reference) = g.sides(Tail::Last);
        let last = [&own, &reference]
            .into_iter()
            .enumerate()
            .flat_map(|(i, s)| s.disturbances(mark).into_iter().map(move |t| (t, i)))
            .max();
        seen |= last.is_some();
        let from = last.map_or(from_ns, |(t, _)| from_ns.max(t + QUIET_NS));
        let (offsets, _) = measure(&own, &reference, from);
        if offsets.len() >= MEASURED {
            // A restart is heard one lead before it is written.
            let held_to = polled_at - own.lead_ns.max(reference.lead_ns);
            return (seen, Ok((offsets_of(&offsets), held_to)));
        }
        if Instant::now() >= deadline {
            return (seen, Err(last.map(|(_, i)| i)));
        }
        tokio::time::sleep(MEASURE_POLL).await;
    }
}

fn print_offsets(what: &str, offsets: &[StampedOffset]) {
    let ms: Vec<String> = offsets
        .iter()
        .map(|o| format!("{:.3}", o.corrected_ns as f64 / 1e6))
        .collect();
    eprintln!(
        "{what}: melosik behind the reference by {} ms",
        ms.join(", ")
    );
}

fn in_sync(what: &str, offsets: &[StampedOffset], want_ns: i64, bound_ns: i64) {
    print_offsets(what, offsets);
    for o in offsets {
        assert!(o.content.score > 0.9, "{what}: {o:?}");
        assert!(
            (o.corrected_ns - want_ns).abs() <= bound_ns,
            "{what}: want {want_ns} ns within {bound_ns} ns, {o:?}"
        );
    }
}

/// Bounds of a stamped offset: `docs/software/tests.md`, "Stamped captures".
const TICK_NS: i64 = 1_000_000;
const LATE_MAX_NS: i64 = 1_000_000;
const PIPE_PAGE_BYTES: i64 = 4096;
/// LMS draws the gap between its two starts once per pass, up to a few ms either way: only a mean
/// over many passes tells it from an error of the method, which every pass repeats.
const CONTROL_FIRST: usize = 11;
/// Valid passes behind the last word, when the mean of the first ones is off.
const CONTROL_LAST: usize = 21;
/// Half of the constant error of 3 ms the control must see: as far from it as from zero.
const ZERO_NS: i64 = 1_500_000;
/// A loaded host makes a pass invalid, not wrong: more passes, never a looser lateness bound.
const CONTROL_PASSES: usize = 29;
/// Passes after which a host that gave no valid one is given up.
const CONTROL_BLIND: usize = 8;

fn mean_ns(passes: &[i64]) -> i64 {
    passes.iter().sum::<i64>() / passes.len().max(1) as i64
}

/// Whether the mean of the valid passes lies within `ZERO_NS` of zero. A look at every count in
/// between would give an error of the method as many chances to pass.
fn zero_holds(passes: &[i64]) -> Option<bool> {
    let holds = passes.iter().sum::<i64>().abs() <= ZERO_NS * passes.len() as i64;
    match passes.len() {
        CONTROL_FIRST if holds => Some(true),
        CONTROL_LAST => Some(holds),
        _ => None,
    }
}

/// Whether the passes left cannot bring the control to its next verdict.
fn out_of_reach(tried: usize, valid: usize) -> bool {
    let judged = if valid < CONTROL_FIRST {
        CONTROL_FIRST
    } else {
        CONTROL_LAST
    };
    (valid == 0 && tried >= CONTROL_BLIND) || valid + (CONTROL_PASSES - tried) < judged
}

/// The corrected offset furthest from zero: what a pass counts for.
fn furthest(offsets: &[StampedOffset]) -> i64 {
    offsets
        .iter()
        .map(|o| o.corrected_ns)
        .max_by_key(|ns| ns.abs())
        .unwrap_or(0)
}

fn ms_list(ns: impl IntoIterator<Item = i64>) -> String {
    let ms: Vec<String> = ns
        .into_iter()
        .map(|ns| format!("{:+.3}", ns as f64 / 1e6))
        .collect();
    ms.join(", ")
}

/// What the pacer's one-page pipe holds of the player's capture format.
fn page_ns(options: &PlayerOptions) -> i64 {
    let f = options.capture_format();
    let sample = match f.width {
        Width::S16 => 2,
        Width::S32 => 4,
    };
    let frame_bytes = sample * i64::from(f.channels);
    PIPE_PAGE_BYTES / frame_bytes * 1_000_000_000 / i64::from(f.rate)
}

/// One measurement on a fresh pair of grouped references.
struct ControlPass {
    page_ns: i64,
    leads: [i64; 2],
    /// From the first click less 1000 frames to the fourth click plus a period, on each side.
    windows: [Window; 2],
    offsets: Vec<StampedOffset>,
}

impl ControlPass {
    fn valid(&self) -> bool {
        self.windows.iter().all(|w| w.valid(LATE_MAX_NS))
    }
}

/// Makes LMS drop a stopped player at once instead of after 300 s: `serverstatus` is asked for 50
/// players, disconnected ones included, and the passes alone would fill it.
async fn forget(c: &Client<HyperTransport>) {
    let id = c.player().to_string();
    let deadline = Instant::now() + PLAYER_TIMEOUT;
    loop {
        // LMS ignores the command while the player is connected.
        let _ = c
            .player_request(vec!["client".into(), "forget".into()])
            .await;
        let args = ["serverstatus", "0", "999"].map(String::from).to_vec();
        if let Ok(r) = c.server_request(args).await {
            let players = r["players_loop"].as_array().cloned().unwrap_or_default();
            if players.iter().all(|p| p["playerid"] != id.as_str()) {
                return;
            }
        }
        // Clutter for the next tests, not a fault of what this one measures.
        if Instant::now() >= deadline {
            eprintln!("player {id} not forgotten by LMS");
            return;
        }
        tokio::time::sleep(POLL).await;
    }
}

async fn control_pass(bench: &LmsBench, macs: [Mac; 2]) -> ControlPass {
    let a = ReferencePlayer::start(bench, macs[0], PLAYER_TIMEOUT).unwrap();
    let b = ReferencePlayer::start(bench, macs[1], PLAYER_TIMEOUT).unwrap();
    let (ca, cb) = (client(bench, a.mac()), client(bench, b.mac()));
    seen(&ca).await;
    seen(&cb).await;
    full_volume(&ca).await;
    full_volume(&cb).await;
    request(&cb, &["sync", &a.mac().to_string()]).await;
    let _unsync = Undo::unsync(bench, b.mac());
    let members = sync_members(&cb).await;
    assert!(
        members.contains(&a.mac().to_string()),
        "the references are not synced: {members:?}"
    );

    request(&ca, &["playlist", "play", CLICKS]).await;
    until(&ca, "first reference playback", EVENT_TIMEOUT, playing).await;
    until(&cb, "second reference playback", EVENT_TIMEOUT, playing).await;
    captured("first reference", 6, || clicks_in(a.read_capture().ok())).await;
    captured("second reference", 6, || clicks_in(b.read_capture().ok())).await;

    // The capture first: the pacer writes a block before its stamp line.
    let (ma, mb) = (
        a.read_capture().unwrap().mono(),
        b.read_capture().unwrap().mono(),
    );
    let (sa, sb) = (a.read_stamps().unwrap(), b.read_stamps().unwrap());
    let leads = [a.options().lead_ns(&sa), b.options().lead_ns(&sb)];
    let (clicks_a, clicks_b) = (pcm::markers(&ma, LOUD, 5000), pcm::markers(&mb, LOUD, 5000));
    let span = |blocks: &[Block], clicks: &[usize]| {
        let lo = clicks.first().map_or(0, |f| f.saturating_sub(1000));
        let hi = clicks
            .iter()
            .take(4)
            .max()
            .map_or(0, |l| l + PERIOD as usize);
        stamps::window(blocks, lo..hi, RATE, TICK_NS).unwrap()
    };
    let windows = [span(&sa, &clicks_a), span(&sb, &clicks_b)];
    let side = |mono, blocks, lead_ns| Stamped {
        mono,
        from: 0,
        blocks,
        rate: RATE,
        lead_ns,
    };
    let mut sa = side(&ma[..], &sa[..], leads[0]);
    let mut sb = side(&mb[..], &sb[..], leads[1]);
    let search = Search {
        window: PERIOD as usize,
        max_shift: 240,
    };
    let offsets = clicks_a
        .iter()
        .zip(&clicks_b)
        .take(4)
        .map(|(fa, fb)| {
            // Start the search before the click, so it sits inside the window.
            (sa.from, sb.from) = (fa.saturating_sub(1000), fb.saturating_sub(1000));
            let o = stamped_offset(&sa, &sb, search).unwrap();
            eprintln!("from frames {fa} and {fb}: {o:?}");
            o
        })
        .collect();
    ControlPass {
        page_ns: page_ns(&a.options()),
        leads,
        windows,
        offsets,
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn two_grouped_references_read_in_sync_on_their_stamps() {
    let bench = bench();
    let mut lateness = Vec::new();
    let mut restarts = 0;
    let mut measured = Vec::new();
    let mut pass = 0;
    while !out_of_reach(pass, measured.len()) {
        // A range of their own: the passes are more than the numbers free in `reference_mac`.
        let macs = [0, 1].map(|i| Mac([0x02, 0x00, 0x00, 0x00, 0x3a, 2 * pass as u8 + i]));
        let p = control_pass(&bench, macs).await;
        for mac in macs {
            forget(&client(&bench, mac)).await;
        }
        let [wa, wb] = p.windows;
        let late = format!(
            "{:.3}/{:.3}",
            wa.late_ns as f64 / 1e6,
            wb.late_ns as f64 / 1e6
        );
        eprintln!(
            "control pass {pass}: {}, corrected offsets {} ms, lateness A/B {late} ms, \
             restarted A/B {}/{}, leads {} and {} ns for a page of {} ns",
            if p.valid() { "valid" } else { "invalid" },
            ms_list(p.offsets.iter().map(|o| o.corrected_ns)),
            wa.restarted,
            wb.restarted,
            p.leads[0],
            p.leads[1],
            p.page_ns
        );
        pass += 1;
        if !p.valid() {
            lateness.push(late);
            restarts += usize::from(wa.restarted) + usize::from(wb.restarted);
            continue;
        }
        for lead in p.leads {
            assert!((lead - p.page_ns).abs() <= TICK_NS, "lead {lead} ns");
        }
        assert_eq!(p.offsets.len(), 4, "clicks compared");
        for o in &p.offsets {
            assert!(o.content.score > 0.9, "{o:?}");
        }
        measured.push(furthest(&p.offsets));
        let read = format!(
            "mean {} ms of {} valid passes: {} ms",
            ms_list([mean_ns(&measured)]),
            measured.len(),
            ms_list(measured.iter().copied())
        );
        let Some(holds) = zero_holds(&measured) else {
            if measured.len() == CONTROL_FIRST {
                eprintln!("control run: going on to {CONTROL_LAST} valid passes, {read}");
            }
            continue;
        };
        eprintln!("control run: zero holds: {holds}, {read}");
        assert!(
            holds,
            "the zero of the method is more than {:.3} ms off, {read}",
            ZERO_NS as f64 / 1e6
        );
        return;
    }
    panic!(
        "{LOAD_VERDICT} host too loaded, not a sync defect: {} valid passes of {pass}, judged on \
         {CONTROL_FIRST} or {CONTROL_LAST} within {CONTROL_PASSES}: {} ms; window lateness above \
         {:.3} ms or {restarts} schedule restarts in the others, lateness A/B: {} ms",
        measured.len(),
        ms_list(measured.iter().copied()),
        LATE_MAX_NS as f64 / 1e6,
        lateness.join(", ")
    );
}

#[derive(Clone, Default)]
struct Shown(std::rc::Rc<std::cell::RefCell<Vec<melosik_core::CoverImages>>>);

impl melosik::controller::Covers for Shown {
    fn side(&self) -> Option<u32> {
        Some(300)
    }
    fn resizes(&self) -> Option<tokio::sync::watch::Receiver<()>> {
        None
    }
    fn show(&self, images: melosik_core::CoverImages) {
        self.0.borrow_mut().push(images);
    }
    fn ahead(&self, _images: melosik_core::CoverImages) {}
    fn clear(&self) {}
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_controller_shows_the_title_and_the_cover_of_the_track_played() {
    use melosik::controller::{Screen, Server, follow};
    use melosik_core::UiUpdate;
    use std::cell::RefCell;
    use std::rc::Rc;

    let bench = bench();
    let player = Player::start(&bench, 72);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    until(&c, "playback", EVENT_TIMEOUT, playing).await;

    let cache = tempfile::tempdir().unwrap();
    let titles = Rc::new(RefCell::new(Vec::new()));
    let shown = Shown::default();
    let (_turns_tx, turns) = tokio::sync::mpsc::channel(1);
    let screen = Screen {
        covers: shown.clone(),
        cache: melosik_net::CoverCache::new(cache.path().join("covers"), 8, melosik::art::readable),
        post: {
            let titles = titles.clone();
            move |u| {
                if let UiUpdate::NowPlaying(np) = u {
                    titles.borrow_mut().push(title(&np).to_owned());
                }
            }
        },
        turns,
        commands: melosik::controller::Commands::new(tokio::sync::mpsc::channel(1).1, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: melosik::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = tokio::sync::watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, player.mac, screen);
    let shown_both = async {
        let deadline = Instant::now() + EVENT_TIMEOUT;
        while titles.borrow().is_empty() || shown.0.borrow().is_empty() {
            assert!(Instant::now() < deadline, "titles {:?}", titles.borrow());
            tokio::time::sleep(POLL).await;
        }
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = shown_both => {}
    }
    assert_eq!(titles.borrow().last().unwrap(), "Première lueur");
    let cover = &shown.0.borrow()[0];
    assert_eq!(cover.size, 300);
    assert!(melosik::art::readable(&cover.bytes), "{:?}", cover.cover);
    let (owner, cached): (Vec<_>, Vec<_>) = std::fs::read_dir(cache.path().join("covers"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .partition(|name| name == ".server");
    assert_eq!(cached.len(), 1, "the cover is cached under cache_dir");
    assert_eq!(owner.len(), 1, "the folder names its server");
    let written = std::fs::read_dir(cache.path()).unwrap().count();
    assert_eq!(written, 1, "nothing written beside the cover folder");
}

/// Waits until the last Now Playing posted to the screen matches `pred`.
async fn shown(
    last: &std::cell::RefCell<Option<NowPlaying>>,
    what: &str,
    timeout: Duration,
    pred: impl Fn(&NowPlaying) -> bool,
) -> NowPlaying {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(np) = last.borrow().as_ref().filter(|np| pred(np)) {
            return np.clone();
        }
        assert!(
            Instant::now() < deadline,
            "no {what} after {timeout:?}: {:?}",
            last.borrow()
        );
        tokio::time::sleep(POLL).await;
    }
}

/// The transport keys go from the screen model through the command queue and the controller
/// session to LMS, and come back only through Cometd.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn transport_keys_sent_through_the_command_path_move_the_cometd_state() {
    use melosik::commands::{COMMAND_QUEUE, CommandQueue};
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik_core::{CommandSink, LmsAnswer, LmsReply, UiUpdate};
    use melosik_ui::{Lang, Model, TransportKey};
    use std::cell::RefCell;
    use std::rc::Rc;

    // A track sought to 80 % of 30 s ends within this; played from its start, it would not.
    const SEEK_TIMEOUT: Duration = Duration::from_secs(12);

    let bench = bench();
    // The controller is under test, not the player: the reference seeks within a FLAC file,
    // a stream the Melosik player refuses as an unknown format.
    let player = ReferencePlayer::start(&bench, reference_mac(73), PLAYER_TIMEOUT).unwrap();
    let mac = player.mac();
    let c = client(&bench, mac);
    seen(&c).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/03.flac"]).await;
    until(&c, "playback", EVENT_TIMEOUT, playing).await;

    let cache = tempfile::tempdir().unwrap();
    let model = Rc::new(RefCell::new(Model::new(Lang::En, bench.host())));
    let last = Rc::new(RefCell::new(None));
    let answers = Rc::new(RefCell::new(Vec::<LmsAnswer>::new()));
    let (_turns_tx, turns) = tokio::sync::mpsc::channel(1);
    let (to_lms, commands) = tokio::sync::mpsc::channel(COMMAND_QUEUE);
    let (to_alarm, _alarm) = tokio::sync::mpsc::channel(1);
    let (to_settings, _settings) = tokio::sync::mpsc::channel(1);
    let (knob, activity) = Default::default();
    let (names, _) = tokio::sync::watch::channel(String::new());
    let sink = CommandQueue::new(to_lms, to_alarm, to_settings, names, knob, activity);
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(cache.path().join("covers"), 8, melosik::art::readable),
        post: {
            let (model, last, answers) = (model.clone(), last.clone(), answers.clone());
            move |u: UiUpdate| {
                match &u {
                    UiUpdate::NowPlaying(np) => *last.borrow_mut() = Some(np.clone()),
                    UiUpdate::Answer(a) => answers.borrow_mut().push(a.clone()),
                    _ => {}
                }
                model.borrow_mut().apply(&u, Duration::ZERO);
            }
        },
        turns,
        commands: Commands::new(commands, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: melosik::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = tokio::sync::watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, mac, screen);
    let press = |key| {
        let command = model.borrow_mut().transport(key).expect("a request");
        sink.send(command).expect("room in the queue");
    };
    let script = async {
        let mode = |m: PlayMode| move |np: &NowPlaying| np.mode == m;
        shown(&last, "playback", EVENT_TIMEOUT, mode(PlayMode::Play)).await;
        press(TransportKey::Toggle);
        shown(&last, "pause", EVENT_TIMEOUT, mode(PlayMode::Pause)).await;
        press(TransportKey::Toggle);
        let before = shown(&last, "play", EVENT_TIMEOUT, mode(PlayMode::Play)).await;
        let next = before.index.unwrap() + 1;
        press(TransportKey::Next);
        let np = shown(&last, "next track", EVENT_TIMEOUT, |np| {
            np.index == Some(next)
        })
        .await;
        let total = np.track.and_then(|t| t.duration).expect("a track length");
        assert!(
            total >= SEEK_TIMEOUT * 2,
            "{total:?} too short to tell a seek"
        );
        until(&c, "the next track playing", EVENT_TIMEOUT, |np| {
            np.index == Some(next) && playing(np)
        })
        .await;
        // LMS pushes no status for the seek itself: the controller reads it, and the screen
        // shows the new position while the sought track still plays.
        press(TransportKey::Seek(0.8));
        let sought = shown(&last, "the sought position", EVENT_TIMEOUT, |np| {
            np.index == Some(next) && np.elapsed >= total.mul_f64(0.7)
        })
        .await;
        assert!(sought.elapsed < total, "{sought:?}");
        shown(&last, "end of the sought track", SEEK_TIMEOUT, |np| {
            np.index == Some(next + 1)
        })
        .await;
        let deadline = Instant::now() + EVENT_TIMEOUT;
        while answers.borrow().len() < 4 {
            assert!(Instant::now() < deadline, "answers {:?}", answers.borrow());
            tokio::time::sleep(POLL).await;
        }
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
    let answers = answers.borrow();
    let seqs: Vec<_> = answers.iter().map(|a| a.ticket.seq).collect();
    assert_eq!(seqs, [1, 2, 3, 4], "answered in the order asked");
    assert!(
        answers.iter().all(|a| a.result == Ok(LmsReply::Done)),
        "{answers:?}"
    );
}

/// The output is missing at first: LMS waits for the player, and ignores a pause meanwhile. The
/// track must not fit in the buffers: LMS holds one received in full for started.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_pause_asked_while_the_track_loads_holds_when_it_starts() {
    use melosik::commands::{COMMAND_QUEUE, ToLms};
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik_core::UiUpdate;
    use std::cell::RefCell;

    let bench = bench();
    let player = Player::start_unplugged(&bench, 104);
    let c = client(&bench, player.mac);
    seen(&c).await;

    let cache = tempfile::tempdir().unwrap();
    let last = RefCell::new(None);
    let modes = RefCell::new(Vec::new());
    let (_turns_tx, turns) = tokio::sync::mpsc::channel(1);
    let (to_lms, commands) = tokio::sync::mpsc::channel(COMMAND_QUEUE);
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(cache.path().join("covers"), 8, melosik::art::readable),
        post: |u: UiUpdate| {
            if let UiUpdate::NowPlaying(np) = u {
                modes.borrow_mut().push(np.mode);
                *last.borrow_mut() = Some(np);
            }
        },
        turns,
        commands: Commands::new(commands, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, player.mac, screen);
    let script = async {
        let loads = |np: &NowPlaying| np.mode == PlayMode::Play && np.waiting;
        let paused = |np: &NowPlaying| np.mode == PlayMode::Pause;
        request(&c, &["playlist", "play", "/music/shelf/240.flac"]).await;
        request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
        shown(&last, "a held track", EVENT_TIMEOUT, loads).await;
        to_lms.send(ToLms::Toggle(Instant::now())).await.unwrap();
        shown(&last, "pause", RPC_TIMEOUT, paused).await;
        modes.borrow_mut().clear();
        let np = c.now_playing().await.unwrap();
        assert!(loads(&np), "LMS took the pause at once: {np:?}");

        player.plug();
        let np = until(&c, "pause of LMS", EVENT_TIMEOUT, paused).await;
        assert_eq!((np.index, title(&np)), (Some(0), "Étude 240"));
        assert!(np.elapsed < Duration::from_secs(5), "played on: {np:?}");
        // The status that follows a command is about a second late.
        tokio::time::sleep(Duration::from_secs(4)).await;
        let np = c.now_playing().await.unwrap();
        assert!(paused(&np), "a second pause started it again: {np:?}");
        let seen = modes.borrow().clone();
        assert!(seen.iter().all(|m| *m == PlayMode::Pause), "{seen:?}");

        to_lms.send(ToLms::Toggle(Instant::now())).await.unwrap();
        until(&c, "playback", EVENT_TIMEOUT, playing).await;
        shown(&last, "play", EVENT_TIMEOUT, playing).await;
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
}

/// Counts one minute, the shortest delay offered, against music that lasts longer.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_player_at_rest_turns_itself_off_and_a_touch_turns_it_on_without_music() {
    use melosik::commands::COMMAND_QUEUE;
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik::night::Activity;
    use melosik_core::{AmbientView, IdleDelay, UiUpdate};
    use std::sync::{Arc, Mutex};

    const DELAY: Duration = Duration::from_secs(60);
    const PLAYED: Duration = Duration::from_secs(72);
    const ON_WITHIN: Duration = Duration::from_secs(1);
    // The status that follows a power command is about a second late.
    const SETTLED: Duration = Duration::from_secs(4);

    let bench = bench();
    let player = ReferencePlayer::start(&bench, reference_mac(90), PLAYER_TIMEOUT).unwrap();
    let mac = player.mac();
    let c = client(&bench, mac);
    seen(&c).await;

    let dir = tempfile::tempdir().unwrap();
    // The night is kept half a day away, for the views to be those of the day.
    let hour = jiff::Zoned::now().hour();
    let (from, to) = ((hour + 11) % 24, (hour + 13) % 24);
    let text = format!(
        "version = 1\n[night]\nfrom = \"{from:02}:00\"\nto = \"{to:02}:00\"\n\
         [paths]\ndata_dir = {:?}\ncache_dir = {:?}\n",
        dir.path().join("data"),
        dir.path().join("cache"),
    );
    let config = melosik_config::parse(&text, None, &melosik_config::Env::default()).unwrap();
    let activity = Arc::new(Activity::default());
    let view = Arc::new(Mutex::new(AmbientView::Awake));
    let (to_alarm, _alarm) = tokio::sync::mpsc::channel(1);
    let parts = melosik::standby::Parts {
        inputs: Vec::new(),
        backlight: None,
        battery: watch::channel(None).1,
        lux: watch::channel(None).1,
        ringing: watch::channel(None).1,
        snoozed: watch::channel(None).1,
        alarm: to_alarm,
        activity: activity.clone(),
        idle_delay: watch::channel(IdleDelay::OneMinute).1,
        night_rules: watch::channel(melosik::night::rules(&config)).1,
        preview: watch::channel(None).1,
        streams: Box::new(|| false),
    };
    let post = {
        let view = view.clone();
        move |update| {
            if let UiUpdate::Ambient(v) = update {
                *view.lock().unwrap() = v;
            }
        }
    };
    let mut tasks = JoinSet::new();
    let (standby, _power) =
        melosik::standby::spawn(&mut tasks, &config, parts, jiff::Zoned::now, post, |_| ());

    let (_turns_tx, turns) = tokio::sync::mpsc::channel(1);
    let (_to_lms, commands) = tokio::sync::mpsc::channel(COMMAND_QUEUE);
    let covers = dir.path().join("covers");
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(covers, 8, melosik::art::readable),
        post: |_: UiUpdate| {},
        turns,
        commands: Commands::new(commands, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: server_news().0,
        standby,
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, mac, screen);
    let script = async {
        request(&c, &["playlist", "play", "/music/shelf/240.flac"]).await;
        request(&c, &["playlist", "add", "/music/album/01.flac"]).await;
        until(&c, "playback", EVENT_TIMEOUT, playing).await;
        let end = Instant::now() + PLAYED;
        while Instant::now() < end {
            let np = c.now_playing().await.unwrap();
            assert_eq!(np.power, Some(true), "turned off under the music: {np:?}");
            tokio::time::sleep(POLL).await;
        }

        request(&c, &["pause", "1"]).await;
        let paused = Instant::now();
        let off = |np: &NowPlaying| np.power == Some(false);
        until(&c, "end of the count", DELAY + EVENT_TIMEOUT, off).await;
        let waited = paused.elapsed();
        assert!(waited > DELAY - ON_WITHIN, "off after {waited:?}");
        assert_eq!(*view.lock().unwrap(), AmbientView::OffDay);
        tokio::time::sleep(SETTLED).await;

        assert!(activity.touched(), "the touch is for the page under it");
        let touched = Instant::now();
        until(&c, "power", ON_WITHIN, |np| np.power == Some(true)).await;
        assert!(
            !activity.touched(),
            "the second touch is kept from the page"
        );
        while touched.elapsed() < SETTLED {
            let np = c.now_playing().await.unwrap();
            assert_eq!(np.power, Some(true), "{np:?}");
            assert_ne!(np.mode, PlayMode::Play, "a touch started the music");
            assert_eq!(*view.lock().unwrap(), AmbientView::Awake);
            tokio::time::sleep(POLL).await;
        }
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
}

/// The queue and the playback modes as the screen runs them, each command sent as it comes.
struct ShownQueue {
    queue: melosik_ui::queue::Queue,
    modes: melosik_ui::modes::Modes,
    sink: melosik::commands::CommandQueue,
}

impl ShownQueue {
    fn send(&self, command: melosik_core::UiCommand) {
        use melosik_core::CommandSink;
        self.sink.send(command).expect("room in the queue");
    }

    fn told(&mut self, update: &melosik_core::UiUpdate) {
        use melosik_core::UiUpdate;
        match update {
            UiUpdate::NowPlaying(np) => {
                self.queue.now_playing(np);
            }
            UiUpdate::Answer(a) => {
                if !self.queue.answered_elsewhere(a) {
                    self.queue.answer(a.clone());
                }
                self.modes.answer(a);
            }
            other => {
                self.queue.apply(other);
            }
        }
        self.modes.apply(update);
        self.modes.queue_waits(self.queue.shuffling());
        self.read_on();
    }

    fn read_on(&mut self) {
        if let Some(command) = self.queue.next_command() {
            self.send(command);
        }
    }

    fn shuffle(&mut self, value: melosik_core::Shuffle) {
        assert!(self.queue.can_shuffle(), "an edit is under way");
        let request = self.modes.ask_shuffle(value).expect("a request");
        self.queue.shuffled(request.ticket, value);
        self.send(melosik_core::UiCommand::Lms(request));
    }

    /// The titles shown, once nothing is awaited any more.
    fn titles(&self) -> Option<Vec<String>> {
        if self.queue.busy() || self.queue.ahead() {
            return None;
        }
        (0..self.queue.total())
            .map(|i| self.queue.track(i).map(|t| t.title.clone()))
            .collect()
    }
}

async fn queue_titles(c: &Client<HyperTransport>) -> Vec<String> {
    let page = LmsAction::QueuePage {
        start: 0,
        count: MENU_PAGE,
    };
    match c.perform(&page).await {
        Ok(Reply::Queue(page)) => page.items.into_iter().map(|t| t.title).collect(),
        other => panic!("not a queue page: {other:?}"),
    }
}

/// Waits until the screen shows the queue of LMS, and returns its titles.
async fn shows_the_queue(
    c: &Client<HyperTransport>,
    screen: &std::cell::RefCell<ShownQueue>,
    what: &str,
    tracks: usize,
) -> Vec<String> {
    let deadline = Instant::now() + EVENT_TIMEOUT;
    loop {
        let of_lms = queue_titles(c).await;
        let shown = screen.borrow().titles();
        if of_lms.len() == tracks && shown.as_ref() == Some(&of_lms) {
            return of_lms;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: {shown:?} shown, {of_lms:?} in LMS"
        );
        tokio::time::sleep(POLL).await;
    }
}

/// A command names a row by its index, which a new order gives to another track: whoever asks
/// for that order, "Remove" takes away the track shown on the row.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_row_removed_after_a_shuffle_is_the_track_shown_on_it() {
    use melosik::commands::{COMMAND_QUEUE, CommandQueue};
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik_core::{Shuffle, UiUpdate};
    use std::cell::RefCell;
    use std::rc::Rc;

    // LMS keeps the current track first: the last row is one of the others.
    const ROW: u32 = 2;
    // Two tracks beside the current one keep their order one time in two.
    const TRIES: usize = 20;

    let bench = bench();
    let player = ReferencePlayer::start(&bench, reference_mac(74), PLAYER_TIMEOUT).unwrap();
    let mac = player.mac();
    let c = client(&bench, mac);
    seen(&c).await;
    request(&c, &["playlist", "shuffle", "0"]).await;
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    for track in ["02", "03", "04"] {
        request(
            &c,
            &["playlist", "add", &format!("/music/album/{track}.flac")],
        )
        .await;
    }
    until(&c, "playback", EVENT_TIMEOUT, playing).await;
    request(&c, &["pause", "1"]).await;

    let cache = tempfile::tempdir().unwrap();
    let (_turns_tx, turns) = tokio::sync::mpsc::channel(1);
    let (to_lms, commands) = tokio::sync::mpsc::channel(COMMAND_QUEUE);
    let (to_alarm, _alarm) = tokio::sync::mpsc::channel(1);
    let (to_settings, _settings) = tokio::sync::mpsc::channel(1);
    let (knob, activity) = Default::default();
    let (names, _) = tokio::sync::watch::channel(String::new());
    let shown = Rc::new(RefCell::new(ShownQueue {
        queue: melosik_ui::queue::Queue::new(),
        modes: melosik_ui::modes::Modes::default(),
        sink: CommandQueue::new(to_lms, to_alarm, to_settings, names, knob, activity),
    }));
    shown.borrow_mut().queue.enter();
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(cache.path().join("covers"), 8, melosik::art::readable),
        post: {
            let shown = shown.clone();
            move |u: UiUpdate| shown.borrow_mut().told(&u)
        },
        turns,
        commands: Commands::new(commands, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: melosik::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = tokio::sync::watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, mac, screen);

    let remove_the_row = async |tracks: usize, before: Vec<String>| {
        let of_row = before[ROW as usize].clone();
        let command = {
            let mut shown = shown.borrow_mut();
            assert!(shown.queue.hold(ROW), "{of_row} has no id");
            shown.queue.remove_held().expect("a request")
        };
        shown.borrow().send(command);
        let left = shows_the_queue(&c, &shown, "the row removed", tracks - 1).await;
        let kept: Vec<_> = before.into_iter().filter(|t| *t != of_row).collect();
        assert_eq!(left, kept, "{of_row} was on the row");
    };
    let script = async {
        let mut rows = shows_the_queue(&c, &shown, "the album", 4).await;
        let mut moved = false;
        for _ in 0..TRIES {
            let was = rows[ROW as usize].clone();
            shown.borrow_mut().shuffle(Shuffle::Tracks);
            {
                let mut shown = shown.borrow_mut();
                assert!(shown.queue.hold(ROW));
                assert_eq!(shown.queue.remove_held(), None, "an index of the old order");
                shown.queue.release();
            }
            rows = shows_the_queue(&c, &shown, "the new order", 4).await;
            moved = rows[ROW as usize] != was;
            if moved {
                break;
            }
            shown.borrow_mut().shuffle(Shuffle::Off);
            rows = shows_the_queue(&c, &shown, "the first order", 4).await;
        }
        assert!(moved, "{TRIES} shuffles left the row as it was");
        assert_eq!(shown.borrow().modes.shuffle(), Some(Shuffle::Tracks));
        assert_eq!(shown.borrow_mut().modes.take_failure(), None);
        remove_the_row(4, rows).await;

        let mut rows = shows_the_queue(&c, &shown, "three tracks", 3).await;
        let mut moved = false;
        for _ in 0..TRIES {
            let was = rows[ROW as usize].clone();
            request(&c, &["playlist", "shuffle", "1"]).await;
            rows = shows_the_queue(&c, &shown, "the order of another controller", 3).await;
            moved = rows[ROW as usize] != was;
            if moved {
                break;
            }
        }
        assert!(moved, "{TRIES} shuffles left the row as it was");
        remove_the_row(3, rows).await;
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
}

async fn named(c: &Client<HyperTransport>, want: &str) {
    let deadline = Instant::now() + EVENT_TIMEOUT;
    loop {
        let entry = seen(c).await;
        if entry["name"] == want {
            return;
        }
        assert!(Instant::now() < deadline, "want {want:?}: {entry}");
        tokio::time::sleep(POLL).await;
    }
}

/// A rename goes to LMS at once; one made while LMS is stopped stays on the player, which
/// gives it when LMS is back.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_rename_reaches_lms_at_once_or_when_it_comes_back() {
    use melosik::commands::{COMMAND_QUEUE, CommandQueue};
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik::identity::{self, Stored};
    use melosik::{milestones::Milestones, output, player};
    use melosik_core::{CommandSink, Lane, LmsAction, LmsAnswer, LmsReply, LmsRequest};
    use melosik_core::{PlayerIdentity, Ticket, UiCommand, UiUpdate};
    use std::sync::Arc;

    let bench = bench();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let text = format!(
        "version = 1\n[server]\nhost = {:?}\n[audio]\noutput = \"null\"\n\
         [paths]\ndata_dir = {data:?}\ncache_dir = {:?}\n",
        bench.host(),
        dir.path().join("cache"),
    );
    let config = melosik_config::parse(&text, None, &melosik_config::Env::default()).unwrap();
    let who = PlayerIdentity {
        mac: Mac([0x02, 0x00, 0x00, 0x00, 0x29, 90]),
        name: NAME.into(),
    };
    let out = output::build(&output::spec(&config.audio), &config.audio).unwrap();
    let out = output::Output::ready(out);
    let engine = player::start_engine(out, &config.audio, None, player::Fault::None).unwrap();
    let mut tasks = tokio::task::JoinSet::new();
    let started = std::time::Instant::now();
    let mut links = player::spawn_io(
        &mut tasks,
        &config,
        &who,
        Stored::default(),
        engine,
        on_bench(&bench),
        Arc::new(Milestones::new(started, || None)),
    );

    let (to_lms, commands) = tokio::sync::mpsc::channel(COMMAND_QUEUE);
    let (to_alarm, _alarm) = tokio::sync::mpsc::channel(1);
    let (to_settings, _settings) = tokio::sync::mpsc::channel(1);
    let (knob, activity) = Default::default();
    let sink = CommandQueue::new(
        to_lms,
        to_alarm,
        to_settings,
        links.rename.clone(),
        knob,
        activity,
    );
    let (answers_tx, mut answers) = tokio::sync::mpsc::unbounded_channel::<LmsAnswer>();
    let (_turns_tx, turns) = tokio::sync::mpsc::channel(1);
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(dir.path().join("covers"), 8, melosik::art::readable),
        post: move |u: UiUpdate| {
            if let UiUpdate::Answer(a) = u {
                let _ = answers_tx.send(a);
            }
        },
        turns,
        commands: Commands::new(commands, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: melosik::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = tokio::sync::watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, who.mac, screen);
    let rename = |seq, name: &str| {
        let ticket = Ticket {
            lane: Lane::PlayerName,
            seq,
        };
        let action = LmsAction::Rename(name.into());
        sink.send(UiCommand::Lms(LmsRequest { ticket, action }))
            .expect("room in the queue");
    };
    let c = client(&bench, who.mac);
    let script = async {
        named(&c, NAME).await;
        // The controller answers "not connected" before its own session is up.
        let mut seq = 0;
        let deadline = Instant::now() + EVENT_TIMEOUT;
        loop {
            seq += 1;
            rename(seq, "Chambre d'été");
            let answer = answers.recv().await.unwrap();
            if answer.result == Ok(LmsReply::Done) {
                break;
            }
            assert!(Instant::now() < deadline, "{answer:?}");
            tokio::time::sleep(POLL).await;
        }
        named(&c, "Chambre d'été").await;

        let b = bench.clone();
        let restart = tokio::task::spawn_blocking(move || b.restart_lms(RESTART_TIMEOUT));
        let stopped = links.server.wait_for(Option::is_none);
        tokio::time::timeout(RESTART_TIMEOUT, stopped)
            .await
            .expect("LMS stops")
            .unwrap();
        rename(seq + 1, "Attic");
        let answer = answers.recv().await.unwrap();
        assert!(answer.result.is_err(), "{answer:?}");
        restart.await.unwrap().unwrap_or_else(|e| panic!("{e}"));
        named(&c, "Attic").await;
        let sources = identity::Sources {
            config_mac: Some(who.mac.to_string()),
            cli_name: None,
            config_name: Some(NAME.into()),
            hostname: None,
        };
        assert_eq!(identity::load(&data, &sources).0.name, "Attic");
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
}

/// LMS fades the volume by itself on a pause, a resume and a track start: the player hears it,
/// the banner does not show it.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_fades_of_lms_show_no_volume_and_a_volume_set_there_does() {
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik::ui::{Bridge, post_with_resync};
    use melosik_core::UiUpdate;
    use std::cell::RefCell;
    use std::rc::Rc;

    // LMS sends its status 1.3 s after a pause or a volume change, 2.5 s after a track change.
    const LAST_STATUS: Duration = Duration::from_secs(4);
    const SET: u8 = 37;

    let bench = bench();
    let player = Player::start(&bench, 74);
    let c = client(&bench, player.mac);
    seen(&c).await;
    full_volume(&c).await;
    let _fade = Undo::new(&bench, player.mac, &["playerpref", "fadeInDuration", "0"]);
    request(&c, &["playerpref", "fadeInDuration", "2"]).await;
    assert_eq!(player_pref(&c, "fadeInDuration").await, "2");
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
    until(&c, "playback", EVENT_TIMEOUT, playing).await;

    let cache = tempfile::tempdir().unwrap();
    let last = Rc::new(RefCell::new(None));
    let bridge = Bridge::new(|| {});
    let (_turns_tx, turns) = tokio::sync::mpsc::channel(1);
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(cache.path().join("covers"), 8, melosik::art::readable),
        post: {
            let last = last.clone();
            let post = post_with_resync(bridge.clone(), melosik::alarm::server_news().0);
            move |u: UiUpdate| {
                if let UiUpdate::NowPlaying(np) = &u {
                    *last.borrow_mut() = Some(np.clone());
                }
                post(u);
            }
        },
        turns,
        commands: Commands::new(tokio::sync::mpsc::channel(1).1, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: melosik::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = tokio::sync::watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, player.mac, screen);
    let volumes = || {
        let volume = |u: UiUpdate| match u {
            UiUpdate::Volume(v) => Some(v),
            _ => None,
        };
        bridge.take_with_cover().0.into_iter().find_map(volume)
    };
    let script = async {
        let mode = |m: PlayMode| move |np: &NowPlaying| np.mode == m;
        let first = shown(&last, "playback", EVENT_TIMEOUT, mode(PlayMode::Play)).await;
        assert_eq!(first.volume, Some(100));
        request(&c, &["pause", "1"]).await;
        shown(&last, "pause", EVENT_TIMEOUT, mode(PlayMode::Pause)).await;
        tokio::time::sleep(LAST_STATUS).await;
        assert_eq!(volumes(), None, "on the pause");
        request(&c, &["pause", "0"]).await;
        shown(&last, "resume", EVENT_TIMEOUT, mode(PlayMode::Play)).await;
        tokio::time::sleep(LAST_STATUS).await;
        assert_eq!(volumes(), None, "on the resume");
        request(&c, &["playlist", "index", "+1"]).await;
        shown(&last, "next track", EVENT_TIMEOUT, |np| np.index == Some(1)).await;
        tokio::time::sleep(LAST_STATUS).await;
        assert_eq!(volumes(), None, "on the next track");

        request(&c, &["mixer", "volume", &SET.to_string()]).await;
        shown(&last, "volume set", EVENT_TIMEOUT, |np| {
            np.volume == Some(SET)
        })
        .await;
        tokio::time::sleep(POLL).await;
        assert_eq!(volumes(), Some(SET));
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
}

/// The notches come faster than LMS answers, and go on past each end of the volume.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn fast_knob_turns_past_both_ends_leave_lms_and_the_banner_on_one_volume() {
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik::knob::KNOB_HOLD;
    use melosik_core::UiUpdate;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const NOTCH: Duration = Duration::from_millis(5);

    let bench = bench();
    let player = Player::start(&bench, 75);
    let c = client(&bench, player.mac);
    seen(&c).await;
    request(&c, &["mixer", "volume", "4"]).await;
    until(&c, "volume 4", EVENT_TIMEOUT, |np| np.volume == Some(4)).await;

    let cache = tempfile::tempdir().unwrap();
    let last = Rc::new(RefCell::new(None));
    let banner = Rc::new(Cell::new(None));
    let (notches, turns) = tokio::sync::mpsc::channel(8);
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(cache.path().join("covers"), 8, melosik::art::readable),
        post: {
            let (last, banner) = (last.clone(), banner.clone());
            move |u: UiUpdate| match u {
                UiUpdate::NowPlaying(np) => *last.borrow_mut() = Some(np),
                UiUpdate::Volume(v) => banner.set(Some(v)),
                _ => {}
            }
        },
        turns,
        commands: Commands::new(tokio::sync::mpsc::channel(1).1, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: melosik::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = tokio::sync::watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, player.mac, screen);
    let script = async {
        shown(&last, "volume 4", EVENT_TIMEOUT, |np| np.volume == Some(4)).await;
        for (past, back, end) in [(-5, 3, 6), (60, -3, 94), (-60, 2, 4)] {
            for turn in [past, back] {
                for _ in 0..i32::abs(turn) {
                    notches.send(turn.signum()).await.unwrap();
                    tokio::time::sleep(NOTCH).await;
                }
            }
            until(&c, "the volume shown", EVENT_TIMEOUT, |np| {
                np.volume == Some(end)
            })
            .await;
            // Past the status LMS pushes and the one read when the knob rests.
            tokio::time::sleep(KNOB_HOLD + Duration::from_secs(1)).await;
            let lms = c.now_playing().await.unwrap().volume;
            assert_eq!(
                (lms, banner.get()),
                (Some(end), Some(end)),
                "after {past} {back}"
            );
        }
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
}

/// The bench LMS behind a link that keeps the volume commands while it is closed.
struct HeldVolume {
    link: HyperTransport,
    open: tokio::sync::watch::Receiver<bool>,
}

impl Transport for HeldVolume {
    async fn post(&self, path: &str, body: Vec<u8>) -> Result<Vec<u8>, TransportError> {
        let asked: Value = serde_json::from_slice(&body).unwrap();
        if asked["params"][1][0] == "mixer" {
            self.open.clone().wait_for(|open| *open).await.unwrap();
        }
        self.link.post(path, body).await
    }

    async fn post_within(
        &self,
        path: &str,
        body: Vec<u8>,
        wait: Duration,
    ) -> Result<Vec<u8>, TransportError> {
        self.link.post_within(path, body, wait).await
    }

    async fn get(&self, path: &str, limit: usize) -> Result<Vec<u8>, TransportError> {
        self.link.get(path, limit).await
    }
}

impl Download for HeldVolume {
    type Body = <HyperTransport as Download>::Body;

    async fn download(&self, path: &str) -> Result<Self::Body, TransportError> {
        self.link.download(path).await
    }
}

#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_notch_is_heard_before_lms_and_lms_answers_the_same_gain() {
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik::{identity::Stored, milestones::Milestones, player};
    use melosik_core::{PlayerCommand, PlayerIdentity};
    use melosik_player::lms_gain;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    let bench = bench();
    let dir = tempfile::tempdir().unwrap();
    let text = format!(
        "version = 1\n[server]\nhost = {:?}\n[audio]\noutput = \"null\"\n\
         [paths]\ndata_dir = {:?}\ncache_dir = {:?}\n",
        bench.host(),
        dir.path().join("data"),
        dir.path().join("cache"),
    );
    let config = melosik_config::parse(&text, None, &melosik_config::Env::default()).unwrap();
    let who = PlayerIdentity {
        mac: Mac([0x02, 0x00, 0x00, 0x00, 0x29, 0x87]),
        name: NAME.into(),
    };
    // No engine runs: the test reads the gains in its place, with room for all of them.
    let (commands, to_engine) = std::sync::mpsc::sync_channel(1024);
    let (_events, events) = tokio::sync::mpsc::channel(1);
    let engine = player::EngineLink {
        commands,
        events,
        status: Arc::new(EngineStatus::default()),
    };
    let gains = || -> Vec<[u32; 2]> {
        let volume = |c| match c {
            EngineCommand::Player(PlayerCommand::Volume(g)) => Some([g.left, g.right]),
            _ => None,
        };
        to_engine.try_iter().filter_map(volume).collect()
    };
    // The gains given up to the one of `level`, however late a busy host makes it.
    let given = async |level: u8| {
        let deadline = Instant::now() + EVENT_TIMEOUT;
        let mut all = Vec::new();
        loop {
            all.extend(gains());
            if all.contains(&[lms_gain(level); 2]) {
                return all;
            }
            assert!(Instant::now() < deadline, "no gain of {level}: {all:?}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let mut tasks = JoinSet::new();
    let started = std::time::Instant::now();
    let links = player::spawn_io(
        &mut tasks,
        &config,
        &who,
        Stored::default(),
        engine,
        on_bench(&bench),
        Arc::new(Milestones::new(started, || None)),
    );
    let c = client(&bench, who.mac);
    seen(&c).await;
    request(&c, &["mixer", "volume", "60"]).await;
    until(&c, "volume 60", EVENT_TIMEOUT, |np| np.volume == Some(60)).await;

    let last = Rc::new(RefCell::new(None));
    let (notches, turns) = tokio::sync::mpsc::channel(8);
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(dir.path().join("covers"), 8, melosik::art::readable),
        post: {
            let last = last.clone();
            move |u: melosik_core::UiUpdate| {
                if let melosik_core::UiUpdate::NowPlaying(np) = u {
                    *last.borrow_mut() = Some(np);
                }
            }
        },
        turns,
        commands: Commands::new(tokio::sync::mpsc::channel(1).1, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::new(links.gain.clone()),
    };
    let (link, open) = tokio::sync::watch::channel(false);
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        let held = |within| HeldVolume {
            link: HyperTransport::new(&s.host, s.port, within),
            open: open.clone(),
        };
        (held(RPC_TIMEOUT), held(hold))
    };
    let (_joined_tx, joined) = tokio::sync::watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, who.mac, screen);
    let script = async {
        shown(&last, "volume 60", EVENT_TIMEOUT, |np| {
            np.volume == Some(60)
        })
        .await;
        given(60).await;

        // LMS gets nothing of the notch before the link opens: only the player can give its gain.
        let turned = Instant::now();
        notches.send(1).await.unwrap();
        let heard = given(62).await;
        println!("notch heard after {:?}", turned.elapsed());
        let mut after = heard.iter().skip_while(|g| **g == [lms_gain(60); 2]);
        assert!(after.all(|g| *g == [lms_gain(62); 2]), "{heard:?}");
        assert_eq!(c.now_playing().await.unwrap().volume, Some(60));

        link.send_replace(true);
        until(&c, "volume 62", EVENT_TIMEOUT, |np| np.volume == Some(62)).await;
        let mut answers = given(62).await;
        // LMS sends the gain of a volume command twice.
        tokio::time::sleep(Duration::from_secs(1)).await;
        answers.extend(gains());
        assert!(
            answers.iter().all(|g| *g == [lms_gain(62); 2]),
            "{answers:?}"
        );
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
}

/// Slices of the click track that hold a click: one of 3 ms every 500 ms, 60 in 30 s.
fn clicked_slices() -> Vec<usize> {
    (0..60).map(|click| click * 256 / 60).collect()
}

/// Where the output ran dry, from the times its blocks were heard.
fn output_gaps(blocks: &[Block], rate: i64) -> Vec<(usize, i64)> {
    // The times are rounded down to the nanosecond, once for each block.
    const ROUNDING_NS: i64 = 2;
    blocks
        .windows(2)
        .map(|w| {
            let len = w[0].frames as i64 * 1_000_000_000 / rate;
            (w[1].first, w[1].at_ns - w[0].at_ns - len)
        })
        .filter(|(_, gap)| gap.abs() > ROUNDING_NS)
        .collect()
}

#[test]
fn a_block_heard_late_is_a_gap_of_the_output() {
    let block = |first, at_ns| Block {
        first,
        frames: 441,
        at_ns,
        late_ns: 0,
        pipe_bytes: 0,
    };
    let blocks = [block(0, 5), block(441, 10_000_004), block(882, 21_000_004)];
    assert_eq!(output_gaps(&blocks, 44_100), [(882, 1_000_000)]);
}

/// The player runs in the test, so that the analysis waits on the stream of the real engine.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_library_track_gives_its_levels_while_it_plays_without_an_underrun() {
    use melosik::controller::{Commands, Screen, Server, follow};
    use melosik::{identity::Stored, milestones::Milestones, output, player};
    use melosik_core::{PlayerIdentity, UiUpdate, WaveformKey};
    use std::sync::Arc;

    let bench = bench();
    let dir = tempfile::tempdir().unwrap();
    let record = dir.path().join("out.rec");
    // The audio thread has no real-time priority here: a buffer of 40 ms, the default, would
    // run dry whenever the host is busy with something else.
    let text = format!(
        "version = 1\n[server]\nhost = {:?}\n[audio]\noutput = \"file:{}\"\n\
         file_stamps = {record:?}\nalsa_buffer_ms = 200\n\
         [paths]\ndata_dir = {:?}\ncache_dir = {:?}\n",
        bench.host(),
        dir.path().join("out.raw").display(),
        dir.path().join("data"),
        dir.path().join("cache"),
    );
    let config = melosik_config::parse(&text, None, &melosik_config::Env::default()).unwrap();
    let who = PlayerIdentity {
        mac: Mac([0x02, 0x00, 0x00, 0x00, 0x29, 81]),
        name: NAME.into(),
    };
    let out = output::build(&output::spec(&config.audio), &config.audio).unwrap();
    let out = output::Output::ready(out);
    let engine = player::start_engine(out, &config.audio, None, player::Fault::None).unwrap();

    let (levels_tx, mut levels) = tokio::sync::mpsc::unbounded_channel();
    let waves = melosik::waveforms::start(
        &config,
        &melosik::settings::Store::open(&config),
        engine.status.clone(),
        tokio::sync::watch::channel(None).1,
        move |update| {
            if let UiUpdate::Waveform { key, levels } = update {
                levels_tx.send((key, levels)).unwrap();
            }
        },
    )
    .unwrap();
    let mut tasks = tokio::task::JoinSet::new();
    let started = std::time::Instant::now();
    let _links = player::spawn_io(
        &mut tasks,
        &config,
        &who,
        Stored::default(),
        engine,
        on_bench(&bench),
        Arc::new(Milestones::new(started, || None)),
    );

    let (_turns_tx, turns) = tokio::sync::mpsc::channel(1);
    let screen = Screen {
        covers: None::<Shown>,
        cache: melosik_net::CoverCache::new(dir.path().join("covers"), 8, melosik::art::readable),
        post: |_| {},
        turns,
        commands: Commands::new(tokio::sync::mpsc::channel(1).1, RPC_TIMEOUT),
        thumbs: None,
        waveforms: Some(waves.handle()),
        alarm: melosik::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let (_joined_tx, joined) = tokio::sync::watch::channel(None);
    let controller = follow(on_bench(&bench), joined, 0, connect, who.mac, screen);
    let c = client(&bench, who.mac);
    let script = async {
        seen(&c).await;
        request(&c, &["playlist", "play", "/music/album/04.flac"]).await;
        let np = until(&c, "playback", EVENT_TIMEOUT, playing).await;
        let (key, wave) = tokio::time::timeout(EVENT_TIMEOUT, levels.recv())
            .await
            .expect("levels before the end of the track")
            .unwrap();
        let after = c.now_playing().await.unwrap();
        assert!(playing(&after), "the levels came after the end: {after:?}");
        let track = np.track.expect("a track");
        assert_eq!(title(&after), track.title);
        assert_eq!(Some(key), WaveformKey::of(&track));
        // Every click has the loudness of the others, and the rest is the noise of the dither.
        let loud: Vec<usize> = (0..256).filter(|i| wave.levels()[*i] > 0).collect();
        assert_eq!(loud, clicked_slices());
        assert!(loud.iter().all(|i| wave.levels()[*i] > 250), "{wave:?}");
        // What follows the analysis is heard too.
        tokio::time::sleep(Duration::from_secs(1)).await;
    };
    tokio::select! {
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
    let blocks = read_stamps(&record);
    let heard: usize = blocks.iter().map(|b| b.frames).sum();
    assert!(heard > 5 * 44_100, "only {heard} frames heard");
    assert_eq!(output_gaps(&blocks, 44_100), [], "the output ran dry");
    let kept = std::fs::read_dir(config.paths.cache_dir.join("waveforms")).unwrap();
    assert_eq!(kept.count(), 1, "the levels are kept on disk");
}

/// Waits for `pred` on what the alarm publishes, and returns how long that took.
async fn becomes<T: std::fmt::Debug>(
    rx: &mut tokio::sync::watch::Receiver<T>,
    what: &str,
    timeout: Duration,
    pred: impl Fn(&T) -> bool,
) -> Duration {
    let start = Instant::now();
    let waited = tokio::time::timeout(timeout, rx.wait_for(|v| pred(v)))
        .await
        .map(|r| r.map(drop));
    match waited {
        Ok(Ok(())) => start.elapsed(),
        Ok(Err(_)) => panic!("the alarm ended while waiting for {what}"),
        Err(_) => panic!("no {what} after {timeout:?}: {:?}", rx.borrow()),
    }
}

/// The alarm of the app, reading the bench LMS; nothing plays its commands.
struct OwnAlarm {
    handle: AlarmHandle,
    tell: TellAlarm,
    commands: std::sync::mpsc::Receiver<EngineCommand>,
    /// Written by the test: no engine runs.
    status: std::sync::Arc<EngineStatus>,
    server: watch::Sender<Option<Ipv4Addr>>,
    _tasks: JoinSet<()>,
    _data: TempDir,
}

impl OwnAlarm {
    fn start(bench: &LmsBench, mac: Mac) -> Self {
        let data = tempfile::tempdir().unwrap();
        let text = format!(
            "version = 1\n[server]\nhost = {:?}\nhttp_port = {}\n[paths]\ndata_dir = {:?}\n\
             cache_dir = {:?}\n",
            bench.host(),
            bench.http_port(),
            data.path(),
            data.path(),
        );
        let config = melosik_config::parse(&text, None, &melosik_config::Env::default()).unwrap();
        let ip = lms_addresses(bench).into_iter().find_map(|a| match a {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        });
        let (server, connected) = watch::channel(None);
        // Room for every command of the run.
        let (engine, commands) = std::sync::mpsc::sync_channel(1024);
        let (tell, news) = server_news();
        let mut tasks = JoinSet::new();
        let status = std::sync::Arc::<EngineStatus>::default();
        let link = AlarmLink {
            engine,
            status: status.clone(),
            server: connected,
            target: watch::channel(ServerTarget::default()).1,
            news,
            zone: watch::channel(TimeZone::system()).1,
        };
        let handle = spawn(&mut tasks, &config, mac, None, link);
        // After the start, as in the app: the alarm reads the server's address on a change only,
        // and one it does not know counts as unreachable.
        server.send_replace(Some(ip.expect("an IPv4 address")));
        Self {
            handle,
            tell,
            commands,
            status,
            server,
            _tasks: tasks,
            _data: data,
        }
    }
}

/// The events of the server for `mac`, as the app follows them.
async fn cometd(bench: &LmsBench, mac: Mac, on_alarm: impl Fn(Option<ServerAlarm>)) {
    let (lms, _lms) = watch::channel(LmsState::default());
    let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
    let transport = HyperTransport::new(bench.host(), bench.http_port(), hold);
    let backoff = melosik_lms::Backoff::new(Duration::from_millis(500), Duration::from_secs(5));
    run_cometd(transport, mac, backoff, lms, on_alarm).await;
}

async fn alarms(c: &Client<HyperTransport>) -> Vec<LmsAlarm> {
    match c.perform(&LmsAction::Alarms).await {
        Ok(Reply::Alarms(list, _)) => list,
        other => panic!("not an alarm list: {other:?}"),
    }
}

async fn delete_alarms(c: &Client<HyperTransport>) {
    for a in alarms(c).await {
        c.perform(&LmsAction::AlarmDelete { id: a.id })
            .await
            .unwrap();
    }
}

/// Seconds after midnight of the next whole minute, or of the one after when it is too close
/// for a change to be read in time. The bench LMS and this test both run in UTC.
fn next_minute() -> u64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    ((now + 15) / 60 + 1) * 60 % 86_400
}

async fn menu(c: &Client<HyperTransport>, action: LmsAction) -> MenuPage {
    match c.perform(&action).await {
        Ok(Reply::Menu(page)) => page,
        other => panic!("{action:?}: not a menu: {other:?}"),
    }
}

/// The URL the source picker takes for the first entry named `name` under the root menu's
/// `list`.
async fn picked_url(c: &Client<HyperTransport>, list: &str, name: &str) -> String {
    let root = LmsAction::RootMenu {
        start: 0,
        count: MENU_PAGE,
    };
    let root = menu(c, root).await;
    let entry = root.items.iter().find(|i| i.id.as_deref() == Some(list));
    let entry = entry.unwrap_or_else(|| panic!("no {list} in {root:?}"));
    let go = entry.actions.iter().find(|(k, _)| *k == ActionKind::Go);
    let (_, command) = go.unwrap_or_else(|| panic!("{entry:?} opens nothing"));
    let mut start = 0;
    loop {
        let page = LmsAction::Menu {
            command: command.clone(),
            input: None,
            start,
            count: MENU_PAGE,
        };
        let page = menu(c, page).await;
        let named = |i: &&MenuItem| i.text.lines().next() == Some(name);
        if let Some(item) = page.items.iter().find(named) {
            let url = item.url.clone();
            return url.unwrap_or_else(|| panic!("no URL in {item:?}"));
        }
        start += MENU_PAGE;
        assert!(start < page.total, "no {name:?} in {list}");
    }
}

/// Sets an alarm on `url` for the next minute, with an empty queue, and lets it ring on the
/// server and in the app. `heard`: the number of tracks and the title of the first, or `None`
/// for a source only the app plays.
async fn rings_its_source(bench: &LmsBench, mac: Mac, url: &str, heard: Option<(u32, &str)>) {
    const FOLLOWED: Duration = Duration::from_secs(5);
    const VOLUME: u8 = 25;
    let c = client(bench, mac);
    delete_alarms(&c).await;
    request(&c, &["playlist", "clear"]).await;
    request(&c, &["mixer", "volume", &VOLUME.to_string()]).await;
    let mut own = OwnAlarm::start(bench, mac);
    let alarm = &mut own.handle;
    // Whether the server's alarm has rung, and whether it rings.
    let (state, mut told) = watch::channel((false, false));
    let on_alarm = |a: Option<ServerAlarm>| {
        let rings = a.as_ref().and_then(|a| a.state) == Some(ServerAlarmState::Ringing);
        state.send_modify(|(rang, now)| (*rang, *now) = (*rang || rings, rings));
        own.tell.server_alarm(a);
    };
    let local = || {
        own.commands.try_iter().find_map(|c| match c {
            EngineCommand::Player(PlayerCommand::PlayLocal(_)) => Some("play"),
            EngineCommand::Player(PlayerCommand::StopLocal) => Some("stop"),
            _ => None,
        })
    };
    let script = async {
        let due = next_minute();
        let add = LmsAction::AlarmAdd(AlarmSpec {
            time: Duration::from_secs(due),
            days: (0..7).collect(),
            enabled: true,
            repeat: true,
            volume: Some(40),
            url: Some(url.into()),
            shuffle: None,
            picked: None,
        });
        assert!(matches!(c.perform(&add).await, Ok(Reply::AlarmId(_))));
        let kept = alarms(&c).await.remove(0);
        assert_eq!(kept.spec.url.as_deref(), Some(url), "as LMS lists it");
        becomes(&mut alarm.alarms, "the local copy", FOLLOWED, |list| {
            list.len() == 1 && list[0].url.as_deref() == Some(url)
        })
        .await;

        let ring = Duration::from_secs(90);
        becomes(&mut alarm.ringing, "ring", ring, Option::is_some).await;
        if let Some((tracks, first)) = heard {
            becomes(&mut told, "server ring", EVENT_TIMEOUT, |(rang, _)| *rang).await;
            let np = until(&c, "the source", EVENT_TIMEOUT, |np| {
                playing(np) && np.tracks == tracks
            })
            .await;
            assert_eq!(title(&np), first, "{url}");
            assert_eq!(local(), None, "the local sound over {url}");
        } else {
            let deadline = Instant::now() + FOLLOWED;
            while local() != Some("play") {
                assert!(Instant::now() < deadline, "no local sound for {url}");
                tokio::time::sleep(POLL).await;
            }
            assert!(!told.borrow().0, "{url} rings on the server");
            let np = c.now_playing().await.unwrap();
            assert_eq!((np.mode, np.tracks), (PlayMode::Stop, 0), "{url}");
        }
        alarm.inputs.send(AlarmInput::Stop).await.unwrap();
        becomes(&mut alarm.ringing, "stop", FOLLOWED, Option::is_none).await;
        becomes(&mut told, "server stop", EVENT_TIMEOUT, |(_, now)| !now).await;
        // LMS ends its alarm without silencing it, and puts the volume back only if nothing
        // plays: both are the work of the app.
        until(&c, "silence and the earlier volume", FOLLOWED, |np| {
            np.mode == PlayMode::Stop && np.volume == Some(VOLUME)
        })
        .await;
        if heard.is_none() {
            assert_eq!(local(), Some("stop"), "the local sound goes on");
        }
        delete_alarms(&c).await;
    };
    tokio::select! {
        () = cometd(bench, mac, on_alarm) => panic!("the Cometd loop ended"),
        () = script => {}
    }
}

/// An alarm set on `url`, then put back on the current playlist, is listed by LMS without a
/// source and plays what is queued.
async fn rings_the_queue(bench: &LmsBench, mac: Mac, url: &str) {
    let c = client(bench, mac);
    delete_alarms(&c).await;
    request(&c, &["playlist", "play", "/music/album/03.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/04.flac"]).await;
    request(&c, &["stop"]).await;
    let queued = until(&c, "the queue", EVENT_TIMEOUT, |np| {
        np.mode == PlayMode::Stop && np.tracks == 2
    })
    .await;

    let mut spec = AlarmSpec {
        time: Duration::from_secs(next_minute()),
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: Some(40),
        url: Some(url.into()),
        shuffle: None,
        picked: None,
    };
    let add = LmsAction::AlarmAdd(spec.clone());
    let Ok(Reply::AlarmId(id)) = c.perform(&add).await else {
        panic!("the alarm is not added");
    };
    assert_eq!(alarms(&c).await[0].spec.url.as_deref(), Some(url));
    spec.url = None;
    let update = LmsAction::AlarmUpdate {
        id: id.clone(),
        spec: spec.clone(),
    };
    c.perform(&update).await.unwrap();
    assert_eq!(alarms(&c).await[0].spec.url.as_deref(), Some(url));
    spec.url = Some(CURRENT_PLAYLIST.to_owned());
    let update = LmsAction::AlarmUpdate {
        id: id.clone(),
        spec,
    };
    c.perform(&update).await.unwrap();
    let kept = alarms(&c).await;
    assert_eq!(kept.len(), 1);
    assert_eq!((&kept[0].id, &kept[0].spec.url), (&id, &None));

    let np = until(&c, "the alarm", Duration::from_secs(90), playing).await;
    assert_eq!((np.tracks, title(&np)), (2, title(&queued)));
    request(&c, &["stop"]).await;
    delete_alarms(&c).await;
}

/// A favorite and an album, taken from the menus as the source picker does, play from the
/// server; the built-in sound plays from the app; an alarm put back on the current playlist
/// plays the queue. Takes up to 2 minutes: LMS sets alarms to the minute.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn an_alarm_plays_what_was_picked_for_it() {
    const FAVORITE: &str = "Bench favorite";
    let bench = bench();
    let players = [80, 81, 82, 84]
        .map(|n| ReferencePlayer::start(&bench, reference_mac(n), PLAYER_TIMEOUT).unwrap());
    let macs = players.each_ref().map(ReferencePlayer::mac);
    for mac in macs {
        seen(&client(&bench, mac)).await;
    }

    let c = client(&bench, macs[0]);
    let add = [
        "favorites",
        "add",
        "url:file:///music/album/02.flac",
        &format!("title:{FAVORITE}"),
    ];
    request(&c, &add).await;
    let favorite = picked_url(&c, "favorites", FAVORITE).await;
    let album = picked_url(&c, "myMusicAlbums", "Été à Zürich").await;
    eprintln!("favorite {favorite}, album {album}");
    assert!(album.starts_with("db:album."), "{album}");

    tokio::join!(
        rings_its_source(&bench, macs[0], &favorite, Some((1, "Grüße aus Köln"))),
        rings_its_source(&bench, macs[1], &album, Some((4, "Première lueur"))),
        rings_its_source(&bench, macs[2], BUILT_IN_SOUND, None),
        rings_the_queue(&bench, macs[3], &favorite),
    );

    let list = ["favorites", "items", "0", "50"].map(String::from).to_vec();
    let list = c.player_request(list).await.unwrap();
    let items = list["loop_loop"].as_array().cloned().unwrap_or_default();
    let added = items.iter().find(|i| i["name"] == FAVORITE);
    let id = added.and_then(|i| i["id"].as_str()).expect("the favorite");
    request(&c, &["favorites", "delete", &format!("item_id:{id}")]).await;
}

/// The player and the app lose the server while its alarm plays, and Arrêter is pressed: the
/// server, which goes on playing, stops once they are back. Takes up to 90 s: LMS sets alarms to
/// the minute.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn an_alarm_stopped_with_the_server_away_stops_there_at_its_return() {
    const FOLLOWED: Duration = Duration::from_secs(5);
    let bench = bench();
    let player = ReferencePlayer::start(&bench, reference_mac(83), PLAYER_TIMEOUT).unwrap();
    let mac = player.mac();
    let c = client(&bench, mac);
    seen(&c).await;
    delete_alarms(&c).await;
    let mut own = OwnAlarm::start(&bench, mac);
    let alarm = &mut own.handle;
    let address = *own.server.borrow();
    let (state, mut told) = watch::channel(None);
    let on_alarm = |a: Option<ServerAlarm>| {
        state.send_replace(a.as_ref().and_then(|a| a.state));
        own.tell.server_alarm(a);
    };
    let (link, mut linked) = watch::channel(true);
    let feed = async {
        loop {
            tokio::select! {
                () = cometd(&bench, mac, &on_alarm) => panic!("the Cometd loop ended"),
                cut = linked.wait_for(|up| !up) => drop(cut),
            }
            on_alarm(None);
            drop(linked.wait_for(|up| *up).await);
        }
    };
    let script = async {
        let add = LmsAction::AlarmAdd(AlarmSpec {
            time: Duration::from_secs(next_minute()),
            days: (0..7).collect(),
            enabled: true,
            repeat: true,
            volume: Some(40),
            url: Some("file:///music/album/02.flac".into()),
            shuffle: None,
            picked: None,
        });
        assert!(matches!(c.perform(&add).await, Ok(Reply::AlarmId(_))));
        let ring = Duration::from_secs(90);
        becomes(&mut alarm.ringing, "ring", ring, Option::is_some).await;
        let ringing = |s: &Option<ServerAlarmState>| *s == Some(ServerAlarmState::Ringing);
        becomes(&mut told, "server ring", EVENT_TIMEOUT, ringing).await;
        until(&c, "the alarm", EVENT_TIMEOUT, playing).await;
        // The track must not end by itself before the server is back.
        request(&c, &["playlist", "repeat", "2"]).await;

        own.server.send_replace(None);
        link.send_replace(false);
        drop(player);
        becomes(&mut told, "lost server", FOLLOWED, Option::is_none).await;
        // The alarm reads the loss and the answer from two channels.
        tokio::time::sleep(POLL).await;
        let _ = own.commands.try_iter().count();
        alarm.inputs.send(AlarmInput::Stop).await.unwrap();
        becomes(&mut alarm.ringing, "stop", FOLLOWED, Option::is_none).await;
        let stops = |c: EngineCommand| matches!(c, EngineCommand::Player(PlayerCommand::Stop));
        assert!(own.commands.try_iter().any(stops), "the device plays on");

        let _player = ReferencePlayer::start(&bench, mac, PLAYER_TIMEOUT).unwrap();
        until(&c, "the music, still on", EVENT_TIMEOUT, playing).await;
        own.server.send_replace(address);
        link.send_replace(true);
        until(&c, "silence", EVENT_TIMEOUT, |np| np.mode == PlayMode::Stop).await;
        becomes(&mut told, "end of the alarm", EVENT_TIMEOUT, |s| {
            *s == Some(ServerAlarmState::Idle)
        })
        .await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        let np = c.now_playing().await.unwrap();
        assert_eq!(np.mode, PlayMode::Stop, "the music came back");
        delete_alarms(&c).await;
    };
    tokio::select! {
        () = feed => {}
        () = script => {}
    }
}

/// A one-shot alarm comes due while neither the player nor the app has the server: it rings here,
/// and once they are back the server has it off, and will not ring it the day after. Takes up to
/// 4 minutes: LMS sets alarms to the minute, and the minute of the ring must be over.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_one_shot_alarm_rung_with_the_server_away_is_turned_off_there_at_its_return() {
    const FOLLOWED: Duration = Duration::from_secs(5);
    const TOLD: Duration = Duration::from_secs(90);
    /// Whether LMS has a ring of this player to come.
    async fn due_there(c: &Client<HyperTransport>) -> bool {
        state_of(c).await.next.is_some()
    }
    async fn state_of(c: &Client<HyperTransport>) -> ServerAlarm {
        let args = ["status", "0", "1", "alarmData:1"].map(String::from);
        let status = c.player_request(args.to_vec()).await.unwrap();
        melosik_lms::server_alarm_from_status(&status)
    }
    let copied =
        |on: bool| move |l: &Vec<melosik_alarm::LocalAlarm>| l.len() == 1 && l[0].enabled == on;

    let bench = bench();
    let player = ReferencePlayer::start(&bench, reference_mac(84), PLAYER_TIMEOUT).unwrap();
    let mac = player.mac();
    let c = client(&bench, mac);
    seen(&c).await;
    delete_alarms(&c).await;
    let mut own = OwnAlarm::start(&bench, mac);
    let alarm = &mut own.handle;
    let address = *own.server.borrow();
    let add = LmsAction::AlarmAdd(AlarmSpec {
        time: Duration::from_secs(next_minute()),
        days: (0..7).collect(),
        enabled: true,
        repeat: false,
        volume: Some(40),
        url: Some("file:///music/album/02.flac".into()),
        shuffle: None,
        picked: None,
    });
    assert!(matches!(c.perform(&add).await, Ok(Reply::AlarmId(_))));
    let before = alarms(&c).await.remove(0);
    assert!(before.spec.enabled && !before.spec.repeat, "{before:?}");
    own.tell.resync();
    becomes(&mut alarm.alarms, "copy", FOLLOWED, copied(true)).await;

    own.server.send_replace(None);
    drop(player);
    // LMS sounds the alarm of a player gone for less than 300 s, and turns it off by itself.
    forget(&c).await;
    assert!(alarm.ringing.borrow().is_none(), "forgotten too late");
    let ring = Duration::from_secs(90);
    becomes(&mut alarm.ringing, "ring", ring, Option::is_some).await;
    alarm.inputs.send(AlarmInput::Stop).await.unwrap();
    becomes(&mut alarm.ringing, "stop", FOLLOWED, Option::is_none).await;
    becomes(&mut alarm.alarms, "copy off", FOLLOWED, copied(false)).await;

    // A player back within the minute of its alarm gets no next ring from LMS.
    tokio::time::sleep(Duration::from_secs(61)).await;
    let _player = ReferencePlayer::start(&bench, mac, PLAYER_TIMEOUT).unwrap();
    seen(&c).await;
    let mut there = alarms(&c).await.remove(0);
    assert_eq!(there, before, "LMS changed it by itself");
    assert!(due_there(&c).await, "LMS would not have rung it again");

    // Given before the first list, so that the copy never shows as on: until then nothing says
    // whether LMS is still to ring it.
    let state = state_of(&c).await;
    own.server.send_replace(address);
    own.tell.server_alarm(Some(state));
    let deadline = Instant::now() + TOLD;
    while there.spec.enabled {
        assert!(Instant::now() < deadline, "still on there after {TOLD:?}");
        tokio::time::sleep(POLL).await;
        there = alarms(&c).await.remove(0);
        assert!(copied(false)(&alarm.alarms.borrow()), "on again here");
    }
    there.spec.enabled = true;
    assert_eq!(there, before, "more than the switch was changed");
    assert!(!due_there(&c).await, "due again there");
    // Time for the app to read the list again.
    tokio::time::sleep(FOLLOWED).await;
    assert!(copied(false)(&alarm.alarms.borrow()), "on again here");
    assert!(alarm.upcoming.borrow().is_none(), "due again here");
    assert!(alarm.ringing.borrow().is_none(), "rang again");
    delete_alarms(&c).await;
}

/// An alarm played by LMS and turned with the knob gives its volume back to the music. Takes up to
/// 90 s: LMS sets alarms to the minute.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn an_alarm_turned_with_the_knob_gives_the_music_its_volume_back() {
    use melosik_alarm::KnobOf;
    use std::cell::RefCell;
    use std::sync::atomic::Ordering::SeqCst;

    const MUSIC: u8 = 37;
    const ALARM: u8 = 60;
    const TURNED: u8 = 46;
    let bench = bench();
    let player = ReferencePlayer::start(&bench, reference_mac(79), PLAYER_TIMEOUT).unwrap();
    let mac = player.mac();
    let c = client(&bench, mac);
    seen(&c).await;
    delete_alarms(&c).await;
    request(&c, &["mixer", "volume", &MUSIC.to_string()]).await;
    let mut own = OwnAlarm::start(&bench, mac);
    let alarm = &mut own.handle;
    let (last, mut told) = watch::channel(None);
    // In the order the server tells them: a volume of the alarm told before its state would be
    // taken for the one of the music.
    let all = RefCell::new(Vec::new());
    let on_alarm = |a: Option<ServerAlarm>| {
        let now = a.as_ref().map(|a| (a.state, a.volume));
        all.borrow_mut().push(now);
        last.send_replace(now);
        own.tell.server_alarm(a);
    };
    let is = |state, volume| move |t: &Option<_>| *t == Some((Some(state), Some(volume)));
    let script = async {
        use ServerAlarmState::{Idle, Ringing};
        becomes(&mut told, "music", EVENT_TIMEOUT, is(Idle, MUSIC)).await;
        let add = LmsAction::AlarmAdd(AlarmSpec {
            time: Duration::from_secs(next_minute()),
            days: (0..7).collect(),
            enabled: true,
            repeat: true,
            volume: Some(ALARM),
            url: Some("file:///music/album/02.flac".into()),
            shuffle: None,
            picked: None,
        });
        assert!(matches!(c.perform(&add).await, Ok(Reply::AlarmId(_))));
        let ring = Duration::from_secs(90);
        becomes(&mut told, "ring", ring, is(Ringing, ALARM)).await;
        until(&c, "the alarm", EVENT_TIMEOUT, playing).await;
        becomes(
            &mut alarm.ringing,
            "own ring",
            EVENT_TIMEOUT,
            Option::is_some,
        )
        .await;

        own.status.stream_audible.store(true, SeqCst);
        becomes(&mut alarm.knob, "knob of the ring", EVENT_TIMEOUT, |of| {
            *of == KnobOf::ServerRing
        })
        .await;
        alarm.turns.add(i32::from(TURNED) - i32::from(ALARM));
        becomes(&mut told, "turned", EVENT_TIMEOUT, is(Ringing, TURNED)).await;

        alarm.inputs.send(AlarmInput::Stop).await.unwrap();
        own.status.stream_audible.store(false, SeqCst);
        becomes(&mut told, "music again", EVENT_TIMEOUT, is(Idle, MUSIC)).await;
        // LMS looks at the volume once more, one second after the end.
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert!(is(Idle, MUSIC)(&told.borrow()), "{:?}", told.borrow());
        delete_alarms(&c).await;
    };
    tokio::select! {
        () = cometd(&bench, mac, on_alarm) => panic!("the Cometd loop ended"),
        () = script => {}
    }
    eprintln!("told: {:?}", all.borrow());
}

/// A copy of the usual server's alarm rings with the player on another server, music started
/// there meanwhile and its body still coming in; then Arrêter: silence stays, although that
/// server has more tracks to play.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn another_server_plays_nothing_more_once_the_alarm_is_stopped() {
    use melosik::identity::Stored;
    use melosik::{alarm, milestones::Milestones, output, player};
    use melosik_core::{AlarmsOwner, PlayerIdentity};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    const SILENT: Duration = Duration::from_secs(30);
    // LMS ignores the loss of a track it has wholly sent, even to the socket buffers.
    const LONG: &str = "/music/shelf/240.flac";

    let bench = bench();
    let mac = Mac([0x02, 0x00, 0x00, 0x00, 0x29, 0x86]);
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    // Small buffers: most of the track is still on the server while it plays.
    let text = format!(
        "version = 1\n[server]\nhost = {:?}\nhttp_port = {}\n[audio]\noutput = \"null\"\n\
         stream_buffer_kb = 64\noutput_buffer_kb = 256\n\
         [paths]\ndata_dir = {data:?}\ncache_dir = {:?}\n",
        bench.host(),
        bench.http_port(),
        dir.path().join("cache"),
    );
    let config = melosik_config::parse(&text, None, &melosik_config::Env::default()).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    // The alarm is not due during the test: the ring is one that was cut, and starts at once.
    let saved = format!(
        "version = 1\n[[alarms]]\nid = \"copy\"\ntime_s = {}\ndays = [0, 1, 2, 3, 4, 5, 6]\n\
         enabled = true\nrepeat = true\n[ring]\nid = \"copy\"\ndue = {now}\nfrom = {now}\n\
         [usual]\nuuid = \"00000000-0000-0000-0000-000000000000\"\naddress = \"192.0.2.1\"\n\
         name = \"Usual\"\n",
        (now + 43_200) % 86_400,
    );
    std::fs::write(data.join(alarm::FILE), saved).unwrap();

    let out = output::build(&output::spec(&config.audio), &config.audio).unwrap();
    let out = output::Output::ready(out);
    let engine = player::start_engine(out, &config.audio, None, player::Fault::None).unwrap();
    // Every stream the server starts goes by here.
    let (commands, relayed) = std::sync::mpsc::sync_channel(64);
    let streams = Arc::new(AtomicUsize::new(0));
    let counted = streams.clone();
    let to_engine = engine.commands;
    std::thread::spawn(move || {
        for command in relayed {
            if matches!(command, EngineCommand::Stream(..)) {
                counted.fetch_add(1, SeqCst);
            }
            if to_engine.send(command).is_err() {
                return;
            }
        }
    });
    let status = engine.status.clone();
    let engine = player::EngineLink {
        commands: commands.clone(),
        events: engine.events,
        status: engine.status,
    };
    let who = PlayerIdentity {
        mac,
        name: NAME.into(),
    };
    let mut tasks = JoinSet::new();
    let started = std::time::Instant::now();
    let io = player::spawn_io(
        &mut tasks,
        &config,
        &who,
        Stored::default(),
        engine,
        on_bench(&bench),
        Arc::new(Milestones::new(started, || None)),
    );
    let (_tell, news) = server_news();
    // Chosen by its address, it would become the usual server.
    let search = ServerTarget {
        address: None,
        answered: None,
    };
    let link = AlarmLink {
        engine: commands,
        status: status.clone(),
        server: io.server.clone(),
        target: watch::channel(search).1,
        news,
        zone: watch::channel(TimeZone::system()).1,
    };
    let mut alarm = spawn(&mut tasks, &config, mac, None, link);
    let c = client(&bench, mac);
    seen(&c).await;
    becomes(&mut alarm.ringing, "ring", EVENT_TIMEOUT, Option::is_some).await;
    let usual = AlarmsOwner::Absent("Usual".into());
    becomes(&mut alarm.owner, "other server", EVENT_TIMEOUT, |o| {
        *o == usual
    })
    .await;

    request(&c, &["playlist", "repeat", "0"]).await;
    request(&c, &["playlist", "play", LONG]).await;
    request(&c, &["playlist", "add", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
    let coming = || {
        status.stream_playing.load(SeqCst)
            && status.bytes_received.load(SeqCst) > 0
            && !status.stream_received.load(SeqCst)
    };
    let deadline = Instant::now() + EVENT_TIMEOUT;
    while !coming() {
        assert!(Instant::now() < deadline, "no music from the server");
        tokio::time::sleep(POLL).await;
    }
    // Time for the server to take the track as started.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let np = c.now_playing().await.unwrap();
    assert_eq!((np.index, np.tracks), (Some(0), 3), "{np:?}");
    assert!(coming(), "the body ended too soon to be dropped");
    assert!(alarm.ringing.borrow().is_some(), "the alarm ended");

    let before = streams.load(SeqCst);
    alarm.inputs.send(AlarmInput::Stop).await.unwrap();
    becomes(&mut alarm.ringing, "stop", EVENT_TIMEOUT, Option::is_none).await;
    let stopped = Instant::now();
    while stopped.elapsed() < SILENT {
        let more = streams.load(SeqCst) - before;
        if more > 0 {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let heard = status.stream_audible.load(SeqCst);
            let np = c.now_playing().await.unwrap();
            panic!(
                "a stream started within {:?} of the stop, heard {heard}: {np:?}",
                stopped.elapsed()
            );
        }
        tokio::time::sleep(POLL).await;
    }
    assert!(!status.stream_audible.load(SeqCst), "something plays");
    let untold = c.now_playing().await.unwrap();

    // The server believes that it still plays: "Play" has nothing to start.
    let mut after = Vec::new();
    for asked in [&["play"][..], &["playlist", "index", "1"]] {
        request(&c, asked).await;
        tokio::time::sleep(Duration::from_secs(10)).await;
        after.push((
            streams.load(SeqCst) - before,
            status.stream_audible.load(SeqCst),
        ));
    }
    let chosen = c.now_playing().await.unwrap();
    assert_eq!(
        (after[0], after[1], untold.mode, untold.index),
        ((0, false), (1, true), PlayMode::Play, Some(0)),
        "after {SILENT:?} of silence {untold:?}, then Play and a track {after:?}, {chosen:?}"
    );
    request(&c, &["stop"]).await;
}

/// Another client switches all alarms off, then turns on, snoozes and stops the alarm on the
/// server; the local alarm, fed by Cometd as in the app, follows. Takes up to 3 minutes: LMS
/// sets alarms to the minute.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_local_alarm_follows_the_one_of_the_server() {
    use std::cell::RefCell;

    // Well under the 60 s between two reads without an event.
    const FOLLOWED: Duration = Duration::from_secs(5);
    const SNOOZE: Duration = Duration::from_secs(15);
    const RUNG_AGAIN: Duration = Duration::from_secs(25);

    let started = Instant::now();
    let bench = bench();
    let player = ReferencePlayer::start(&bench, reference_mac(78), PLAYER_TIMEOUT).unwrap();
    let mac = player.mac();
    let c = client(&bench, mac);
    seen(&c).await;
    delete_alarms(&c).await;
    // What the alarm plays: it has no URL of its own.
    request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/03.flac"]).await;
    request(&c, &["stop"]).await;

    let mut own = OwnAlarm::start(&bench, mac);
    let alarm = &mut own.handle;

    let (state, mut told) = watch::channel(None);
    let states = RefCell::new(Vec::new());
    let on_alarm = |a: Option<melosik_core::ServerAlarm>| {
        if let Some(s) = a.as_ref().and_then(|a| a.state) {
            let mut states = states.borrow_mut();
            if states.last() != Some(&s) {
                states.push(s);
            }
            state.send_replace(Some(s));
        }
        own.tell.server_alarm(a);
    };
    let cometd = cometd(&bench, mac, on_alarm);

    let script = async {
        let is = |want| move |s: &Option<ServerAlarmState>| *s == Some(want);
        becomes(
            &mut told,
            "first state",
            EVENT_TIMEOUT,
            is(ServerAlarmState::Idle),
        )
        .await;

        let mut spec = AlarmSpec {
            time: Duration::from_secs(7 * 3600),
            days: (0..7).collect(),
            enabled: false,
            repeat: true,
            volume: None,
            url: None,
            shuffle: None,
            picked: None,
        };
        let add = LmsAction::AlarmAdd(spec.clone());
        let Reply::AlarmId(id) = c.perform(&add).await.unwrap() else {
            panic!("no alarm id");
        };
        let at = |time_s| {
            let id = id.clone();
            move |list: &Vec<melosik_alarm::LocalAlarm>| {
                list.len() == 1 && list[0].id == id && list[0].time_s == time_s
            }
        };
        let added = becomes(&mut alarm.alarms, "added alarm", FOLLOWED, at(7 * 3600)).await;

        let snooze = SNOOZE.as_secs().to_string();
        request(&c, &["playerpref", "alarmSnoozeSeconds", &snooze]).await;
        becomes(&mut alarm.snooze, "snooze duration", FOLLOWED, |d| {
            *d == SNOOZE
        })
        .await;

        request(&c, &["playerpref", "alarmsEnabled", "0"]).await;
        becomes(&mut alarm.alarms_on, "switch off", FOLLOWED, |on| !on).await;

        let due = next_minute();
        spec.time = Duration::from_secs(due);
        spec.enabled = true;
        let turn_on = LmsAction::AlarmTurnOn {
            id: id.clone(),
            spec,
        };
        c.perform(&turn_on).await.unwrap();
        let due = u32::try_from(due).unwrap();
        let moved = becomes(&mut alarm.alarms, "moved alarm", FOLLOWED, at(due)).await;
        becomes(&mut alarm.alarms_on, "switch on", FOLLOWED, |on| *on).await;

        let rings = |r: &Option<melosik_core::Ringing>| r.as_ref().is_some_and(|r| r.id == id);
        let quiet = |r: &Option<melosik_core::Ringing>| r.is_none();
        let ring = Duration::from_secs(90);
        becomes(&mut alarm.ringing, "ring", ring, rings).await;
        becomes(
            &mut told,
            "server ring",
            EVENT_TIMEOUT,
            is(ServerAlarmState::Ringing),
        )
        .await;

        request(&c, &["jivealarm", "snooze:1"]).await;
        let snoozed = becomes(&mut alarm.ringing, "snooze", FOLLOWED, quiet).await;
        let again = becomes(&mut alarm.ringing, "second ring", RUNG_AGAIN, rings).await;
        assert!(again + snoozed >= SNOOZE, "rang again after {again:?}");
        becomes(
            &mut told,
            "second server ring",
            RUNG_AGAIN,
            is(ServerAlarmState::Ringing),
        )
        .await;

        request(&c, &["jivealarm", "stop:1"]).await;
        let stopped = becomes(&mut alarm.ringing, "stop", FOLLOWED, quiet).await;
        let late = tokio::time::timeout(SNOOZE + Duration::from_secs(3), async {
            alarm.ringing.wait_for(rings).await.map(drop)
        })
        .await;
        assert!(late.is_err(), "rang after the stop on the server");
        c.perform(&LmsAction::AlarmDelete { id: id.clone() })
            .await
            .unwrap();
        eprintln!(
            "added {added:?}, moved {moved:?}, snoozed {snoozed:?}, rang again {again:?}, \
             stopped {stopped:?}, whole case {:?}",
            started.elapsed()
        );
    };
    tokio::select! {
        () = cometd => panic!("the Cometd loop ended"),
        () = script => {}
    }
    use ServerAlarmState::{Idle, Ringing, Snoozed};
    assert_eq!(
        *states.borrow(),
        [Idle, Ringing, Snoozed, Ringing, Idle],
        "what the server told"
    );
}

/// The network has no server that answers a search, then the bench server is chosen on the
/// screen: the player joins it and the controller shows it, in the same run of the app.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn a_player_that_found_no_server_joins_the_one_chosen_on_the_screen() {
    use melosik::controller::{Screen, Server, follow};
    use melosik::server::{Lan, Links, run};
    use melosik_core::{NextSearch, ServerCommand, ServerOutcome, UiUpdate};
    use melosik_net::{PlayerLink, SlimprotoConfig, run_slimproto};
    use melosik_player::{PlayerInfo, Session};
    use tokio::sync::{mpsc, watch};

    let bench = bench();
    let mac = Mac([0x02, 0x00, 0x00, 0x00, 0x29, 0x85]);
    let chosen = ServerAddress {
        host: bench.host().to_owned(),
        port: bench.http_port(),
    };

    // Searches go to a port that never answers: a broadcast could reach the bench server.
    let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let config = SlimprotoConfig {
        discovery: silent.local_addr().unwrap(),
        discovery_wait: Duration::from_millis(500),
        ..SlimprotoConfig::new(None, 3483, 64 * 1024)
    };
    let status = std::sync::Arc::<melosik_player::EngineStatus>::default();
    let info = PlayerInfo {
        mac,
        name: NAME.to_owned(),
        max_rate: 48_000,
    };
    let session = Session::new(info, status.clone(), std::time::Instant::now());
    // Room for every command of the run: nothing plays them.
    let (engine, _commands) = std::sync::mpsc::sync_channel(1024);
    let (_events, events) = mpsc::channel(1);
    let (_rename, rename) = watch::channel(NAME.to_owned());
    let (to_target, target) = watch::channel(ServerTarget::default());
    let (connected, joined) = watch::channel(None);
    let (search_again, asked_again) = watch::channel(());
    let (search, next_search) = watch::channel(None);
    let link = PlayerLink {
        engine,
        events,
        status,
        rename,
        name: watch::channel(NAME.to_owned()).0,
        connected,
        target: target.clone(),
        search_again: asked_again,
        search,
    };
    let links = Links {
        target: to_target,
        joined: joined.clone(),
        search_again,
        next_search,
        alarm: server_news().0,
        locked: false,
        http_port: 9000,
    };

    let (choices, chosen_on_screen) = mpsc::channel(4);
    let (view, mut views) = watch::channel(None);
    let chooser = run(chosen_on_screen, Lan::new(mac), links, |u| {
        if let UiUpdate::Server(v) = u {
            view.send_replace(Some(v));
        }
    });

    let cache = tempfile::tempdir().unwrap();
    let (title_shown, mut titles) = watch::channel(String::new());
    let (_turns_tx, turns) = mpsc::channel(1);
    let screen = Screen {
        covers: Shown::default(),
        cache: melosik_net::CoverCache::new(cache.path().join("covers"), 8, melosik::art::readable),
        post: |u| {
            if let UiUpdate::NowPlaying(np) = u {
                title_shown.send_replace(title(&np).to_owned());
            }
        },
        turns,
        commands: melosik::controller::Commands::new(mpsc::channel(1).1, RPC_TIMEOUT),
        thumbs: None,
        waveforms: None,
        alarm: melosik::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    let connect = |s: &Server| {
        let hold = melosik_lms::CONNECT_HOLD + RPC_TIMEOUT;
        (
            HyperTransport::new(&s.host, s.port, RPC_TIMEOUT),
            HyperTransport::new(&s.host, s.port, hold),
        )
    };
    let controller = follow(target.clone(), joined.clone(), 9000, connect, mac, screen);

    let script = async {
        let missing = views.wait_for(|v| {
            v.as_ref()
                .is_some_and(|v| matches!(v.missing, Some(NextSearch::At(_))))
        });
        tokio::time::timeout(EVENT_TIMEOUT, missing)
            .await
            .expect("the search never ended")
            .unwrap();
        assert_eq!(*joined.borrow(), None);
        assert_eq!(*titles.borrow(), "", "no server to show");

        let choice = ServerCommand::Choose {
            attempt: 1,
            server: Some(chosen.clone()),
        };
        choices.send(choice).await.unwrap();
        let settled = views.wait_for(|v| {
            v.as_ref()
                .is_some_and(|v| v.outcome.is_some() && v.joined.is_some())
        });
        let settled = tokio::time::timeout(PLAYER_TIMEOUT, settled)
            .await
            .expect("the chosen server is not joined")
            .unwrap()
            .clone()
            .unwrap();
        assert!(
            matches!(settled.outcome, Some((1, ServerOutcome::Connected(_)))),
            "{settled:?}"
        );
        assert_eq!(settled.chosen.as_ref(), Some(&chosen));
        assert_eq!(settled.missing, None);

        let c = client(&bench, mac);
        seen(&c).await;
        request(&c, &["playlist", "play", "/music/album/01.flac"]).await;
        let shown = titles.wait_for(|t| t == "Première lueur");
        tokio::time::timeout(EVENT_TIMEOUT, shown)
            .await
            .expect("the controller does not show the chosen server")
            .unwrap();
        request(&c, &["stop"]).await;
    };
    tokio::select! {
        () = run_slimproto(config, session, link) => panic!("the player ended"),
        () = chooser => panic!("the chooser ended"),
        () = controller => panic!("the controller ended"),
        () = script => {}
    }
}

/// The playlists of the server titled `title`, by id, with how many tracks each has.
async fn playlists(c: &Client<HyperTransport>, title: &str) -> Vec<(String, u64)> {
    let args = ["playlists", "0", "50"].map(String::from).to_vec();
    let r = c.server_request(args).await.unwrap();
    let mut found = Vec::new();
    for p in r["playlists_loop"].as_array().into_iter().flatten() {
        if p["playlist"] != title {
            continue;
        }
        let id = p["id"].to_string().replace('"', "");
        let args = [
            "playlists",
            "tracks",
            "0",
            "50",
            &format!("playlist_id:{id}"),
        ]
        .map(String::from)
        .to_vec();
        let tracks = c.server_request(args).await.unwrap();
        found.push((id, tracks["count"].as_u64().unwrap()));
    }
    found
}

/// Sets the playlist folder of the server, which starts a scan of it, and waits for its end:
/// LMS saves nothing while it scans.
async fn playlist_folder(c: &Client<HyperTransport>, path: &str) {
    let args = ["pref", "playlistdir", path].map(String::from).to_vec();
    c.server_request(args).await.unwrap();
    // LMS 9.1.2 keeps saving in the folder it knew: only a write of this other preference, even
    // with its own value, makes it forget that one.
    let forget = json!({
        "id": 1,
        "method": "slim.request",
        "params": ["", ["pref", "ignoreInAudioScan", []]],
    });
    c.transport()
        .post("/jsonrpc.js", forget.to_string().into_bytes())
        .await
        .unwrap();
    scanned(c).await;
}

async fn scanned(c: &Client<HyperTransport>) {
    poll_until("end of the scan", RESTART_TIMEOUT, || async {
        let args = ["serverstatus", "0", "0"].map(String::from).to_vec();
        c.server_request(args)
            .await
            .is_ok_and(|r| r["rescan"].is_null())
    })
    .await;
}

async fn delete_playlists(c: &Client<HyperTransport>, name: &str) {
    for (id, _) in playlists(c, name).await {
        let args = ["playlists", "delete", &format!("playlist_id:{id}")];
        c.server_request(args.map(String::from).to_vec())
            .await
            .unwrap();
    }
}

/// A new name, a taken one, names LMS changes, a scan, and folders missing or not writable.
#[tokio::test]
#[ignore = "needs the LMS bench: bin/test <worktree> lms_bench"]
async fn the_queue_is_saved_as_a_playlist_of_the_server() {
    use melosik_core::QueueSaved::{self, Exists, NoFolder, NotWritten, Saved, Scanning};

    async fn save(c: &Client<HyperTransport>, name: &str, replace: bool) -> QueueSaved {
        let action = LmsAction::QueueSave {
            name: name.into(),
            replace,
        };
        match c.perform(&action).await {
            Ok(Reply::QueueSaved(saved)) => saved,
            other => panic!("{name:?}: {other:?}"),
        }
    }

    let bench = bench();
    let player = Player::start(&bench, 76);
    let c = client(&bench, player.mac);
    seen(&c).await;
    let args = ["pref", "playlistdir", "?"].map(String::from).to_vec();
    let r = c.server_request(args).await.unwrap();
    let first = r["_p2"].as_str().unwrap().to_owned();
    let _restore = Undo::new(&bench, player.mac, &["pref", "playlistdir", &first]);

    request(&c, &["playlist", "clear"]).await;
    request(&c, &["playlist", "add", "/music/album/01.flac"]).await;
    request(&c, &["playlist", "add", "/music/album/02.flac"]).await;

    playlist_folder(&c, "").await;
    assert_eq!(save(&c, "Melosik bench", false).await, NoFolder);

    // A folder any user can write in the server's container, then one only root can.
    playlist_folder(&c, "/tmp").await;
    // LMS titles a playlist by the name it keeps for the file.
    let names = [
        ("Melosik bench", "Melosik bench"),
        ("Melosik AC/DC: live", "Melosik AC DC  live"),
        ("Melosik été 🎵", "Melosik été 🎵"),
    ];
    for (name, file) in names {
        assert_eq!(save(&c, name, false).await, Saved, "{name}");
        let kept = playlists(&c, file).await;
        assert!(matches!(kept[..], [(_, 2)]), "{name}: {kept:?}");
    }

    request(&c, &["playlist", "delete", "1"]).await;
    for (name, file) in names {
        assert_eq!(save(&c, name, false).await, Exists, "{name}");
        let kept = playlists(&c, file).await;
        assert!(matches!(kept[..], [(_, 2)]), "{name}, unasked: {kept:?}");
        assert_eq!(save(&c, name, true).await, Saved, "{name}");
        let kept = playlists(&c, file).await;
        assert!(matches!(kept[..], [(_, 1)]), "{name}, replaced: {kept:?}");
    }
    assert_eq!(save(&c, "melosik BENCH", false).await, Exists);

    // The scan of a library this small can end before the save.
    let mut tries = 3;
    loop {
        c.server_request(vec!["rescan".into()]).await.unwrap();
        let saved = save(&c, "Melosik scan", false).await;
        scanned(&c).await;
        tries -= 1;
        if saved != Saved || tries == 0 {
            assert_eq!(saved, Scanning);
            break;
        }
        delete_playlists(&c, "Melosik scan").await;
    }
    assert_eq!(playlists(&c, "Melosik scan").await, []);

    playlist_folder(&c, "/srv").await;
    assert_eq!(save(&c, "Melosik lost", false).await, NotWritten);

    // Deleted with their folder set, or their files would stay.
    playlist_folder(&c, "/tmp").await;
    for file in names.map(|(_, file)| file).iter().chain(&["Melosik lost"]) {
        delete_playlists(&c, file).await;
    }
    playlist_folder(&c, &first).await;
}
