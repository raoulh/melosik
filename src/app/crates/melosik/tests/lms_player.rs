//! The melosik binary as a player of the bench LMS, writing to the file output. Ignored by
//! default: run by `bin/test <worktree> lms_bench`, which starts the bench.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use melosik_core::{Mac, NowPlaying, PlayMode};
use melosik_lms::Client;
use melosik_net::HyperTransport;
use melosik_testkit::pcm::{self, Capture, RawFormat, Search, Width};
use melosik_testkit::squeezelite::{Bits, PlayerOptions};
use melosik_testkit::{FakeRadio, LmsBench, ReferencePlayer};
use serde_json::Value;
use tempfile::TempDir;
use tokio::time::Instant;

const RPC_TIMEOUT: Duration = Duration::from_secs(10);
const PLAYER_TIMEOUT: Duration = Duration::from_secs(60);
const RESTART_TIMEOUT: Duration = Duration::from_secs(120);
const EVENT_TIMEOUT: Duration = Duration::from_secs(30);
// A whole 30 s bench track, in case the server ignores the seek.
const TRACK_TIMEOUT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(250);
const NAME: &str = "Melosik bench";

struct Player {
    child: Child,
    dir: TempDir,
    mac: Mac,
}

impl Player {
    fn start(bench: &LmsBench, last: u8) -> Self {
        let mac = Mac([0x02, 0x00, 0x00, 0x00, 0x29, last]);
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("melosik.toml");
        let text = format!(
            "version = 1\n[player]\nname = {NAME:?}\nmac = \"{mac}\"\n\
             [server]\nhost = {:?}\n[audio]\noutput = \"file:{}\"\n\
             [paths]\ndata_dir = {:?}\ncache_dir = {:?}\n[log]\nlevel = \"info\"\n",
            bench.host(),
            dir.path().join("out.raw").display(),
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
            eprintln!("--- melosik log ---\n{}", self.log());
        }
    }
}

fn bench() -> LmsBench {
    LmsBench::from_env().unwrap_or_else(|e| panic!("LMS bench: {e}"))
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

async fn grows(player: &Player) -> bool {
    let before = player.written();
    tokio::time::sleep(Duration::from_secs(1)).await;
    player.written() > before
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
    assert!(!grows(&player).await, "the file grows while paused");

    request(&c, &["pause", "0"]).await;
    until(&c, "resume", EVENT_TIMEOUT, playing).await;
    assert!(grows(&player).await, "the file does not grow after resume");

    request(&c, &["mixer", "volume", "37"]).await;
    until(&c, "volume 37", EVENT_TIMEOUT, |np| np.volume == 37).await;

    request(&c, &["stop"]).await;
    until(&c, "stop", EVENT_TIMEOUT, |np| np.mode == PlayMode::Stop).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!grows(&player).await, "the file grows after stop");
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
    until(&c, "playback", EVENT_TIMEOUT, playing).await;
    request(&c, &["time", "26"]).await;
    let np = until(&c, "the second track", TRACK_TIMEOUT, |np| {
        np.index == Some(1) && playing(np)
    })
    .await;
    assert_eq!(title(&np), "Grüße aus Köln");
    assert!(grows(&player).await, "the second track writes nothing");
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
fn loud(_mono: &[i32]) -> i32 {
    CLICK_PEAK / 2
}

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
    until(c, "volume 100", EVENT_TIMEOUT, |np| np.volume == 100).await;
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
        pcm::markers(&m, loud(&m), 5000).len()
    })
}

fn own_capture(player: &Player) -> Capture {
    pcm::read_file(
        &player.out(),
        RawFormat {
            width: Width::S32,
            rate: RATE,
            channels: 2,
        },
    )
    .unwrap_or_else(|_| Capture {
        rate: RATE,
        channels: 2,
        samples: Vec::new(),
    })
}

/// The mono signal from its first click on, and the frame where that click is.
fn from_onset(cap: &Capture) -> (Vec<i32>, usize) {
    let mono = cap.mono();
    let at = pcm::onset(&mono, loud(&mono)).expect("no click in the capture");
    (mono[at..].to_vec(), at)
}

fn assert_clicks(what: &str, mono: &[i32]) {
    let at = pcm::markers(mono, loud(mono), 5000);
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
    let at = pcm::markers(&mono, loud(&mono), 5000);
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
    // Docker's embedded DNS resolves a container by its id, which is its hostname.
    let me = std::fs::read_to_string("/etc/hostname").unwrap();
    let url = format!("http://{}:{}/stream", me.trim(), radio.port());
    let mine: Vec<_> = std::net::ToSocketAddrs::to_socket_addrs(&(me.trim(), radio.port()))
        .unwrap()
        .map(|a| a.ip())
        .collect();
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
