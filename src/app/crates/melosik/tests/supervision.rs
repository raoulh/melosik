//! The binary as a child process: an exit code can only be observed from outside, and a test
//! that exits would take the whole test runner with it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use tempfile::TempDir;

// Generous: only a hung binary reaches it, a passing run ends in about two seconds.
const BOUND: Duration = Duration::from_secs(60);

struct Player {
    child: Child,
    lines: Receiver<String>,
    dir: TempDir,
}

impl Player {
    fn start(fault: Option<&str>) -> Self {
        // A fault must trip the smallest allowed limit; a healthy run gets ten missed beats
        // of margin so that a loaded CI machine cannot trip it.
        let watchdog_s = if fault.is_some() { 3 } else { 10 };
        Self::run(fault, watchdog_s, "")
    }

    fn run(fault: Option<&str>, watchdog_s: u32, extra: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self::run_in(dir, fault, watchdog_s, "null", extra)
    }

    fn run_in(
        dir: TempDir,
        fault: Option<&str>,
        watchdog_s: u32,
        output: &str,
        extra: &str,
    ) -> Self {
        let log = format!("level = \"info\"\n{extra}");
        Self::spawn(dir, fault, watchdog_s, output, "", &log, &[])
    }

    /// With `--ready-file` at the path returned, null outputs and the `[log]` table given.
    fn with_ready_file(fault: Option<&str>, watchdog_s: u32, log: &str) -> (Self, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let ready = dir.path().join("ready");
        // What a killed run leaves behind: it must say nothing of this one.
        std::fs::write(&ready, "stale").unwrap();
        let args = ["--ready-file", ready.to_str().unwrap()];
        let player = Self::spawn(dir, fault, watchdog_s, "null", "", log, &args);
        (player, ready)
    }

    fn spawn(
        dir: TempDir,
        fault: Option<&str>,
        watchdog_s: u32,
        output: &str,
        system: &str,
        log: &str,
        args: &[&str],
    ) -> Self {
        // A port nobody listens on: every connection attempt is refused at once.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let config = dir.path().join("melosik.toml");
        let text = format!(
            "version = 1\n[server]\nhost = \"127.0.0.1\"\nslimproto_port = {port}\n\
             [audio]\noutput = {output:?}\n[paths]\ndata_dir = {:?}\ncache_dir = {:?}\n\
             [system]\nwatchdog_s = {watchdog_s}\n{system}[log]\n{log}",
            dir.path().join("data"),
            dir.path().join("cache"),
        );
        std::fs::write(&config, text).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_melosik"));
        command
            .arg("--config")
            .arg(&config)
            .args(args)
            .env_remove("MELOSIK_FAULT")
            .env_remove("RUST_LOG")
            .env_remove("SLINT_BACKEND")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env_remove("SLINT_DRM_DEVICE")
            .env_remove("SLINT_BACKEND_LINUXFB")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(fault) = fault {
            command.env("MELOSIK_FAULT", fault);
        }
        let mut child = command.spawn().unwrap();
        let (tx, lines) = channel();
        for out in [
            Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>,
            Box::new(child.stderr.take().unwrap()),
        ] {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        Self { child, lines, dir }
    }

    fn wait_exit(&mut self) -> (ExitStatus, String) {
        let deadline = Instant::now() + BOUND;
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "the player never exited");
            std::thread::park_timeout(Duration::from_millis(20));
        };
        let mut log = String::new();
        while let Ok(line) = self.lines.recv_timeout(Duration::from_secs(5)) {
            log.push_str(&line);
            log.push('\n');
        }
        (status, log)
    }

    /// The file of this run is empty, unlike the stale one.
    fn wait_ready(&mut self, ready: &Path) {
        let deadline = Instant::now() + BOUND;
        while !std::fs::read(ready).is_ok_and(|text| text.is_empty()) {
            assert!(Instant::now() < deadline, "no ready file");
            assert!(self.child.try_wait().unwrap().is_none(), "the player ended");
            std::thread::park_timeout(Duration::from_millis(20));
        }
    }

    /// Ends the player and hands over its directory, for the next start.
    fn stop(&mut self) -> TempDir {
        self.signal("TERM");
        let (status, log) = self.wait_exit();
        assert!(status.success(), "{log}");
        std::mem::replace(&mut self.dir, tempfile::tempdir().unwrap())
    }

    fn signal(&self, name: &str) {
        let pid = self.child.id().to_string();
        let sent = Command::new("kill").args(["-s", name, &pid]).status();
        assert!(sent.unwrap().success());
    }

    fn wait_lines(&self, needle: &str, count: usize) -> String {
        let deadline = Instant::now() + BOUND;
        let mut log = String::new();
        let mut seen = 0;
        while seen < count {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .lines
                .recv_timeout(left)
                .unwrap_or_else(|e| panic!("{e} before {count} x {needle:?}:\n{log}"));
            seen += usize::from(line.contains(needle));
            log.push_str(&line);
            log.push('\n');
        }
        log
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A file whose opening blocks until its other end is opened too.
fn fifo(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let made = Command::new("mkfifo").arg(path).status().unwrap();
    assert!(made.success());
    path.to_owned()
}

#[test]
fn a_start_stuck_reading_the_identity_exits_with_70() {
    let dir = tempfile::tempdir().unwrap();
    fifo(&dir.path().join("data/identity.toml"));
    let mut player = Player::run_in(dir, Some("short-start"), 3, "null", "");
    let (status, log) = player.wait_exit();
    assert_eq!(status.code(), Some(70), "{log}");
    assert!(log.contains("stuck at \"identity\""), "{log}");
}

#[test]
fn a_start_stuck_probing_the_output_exits_with_70() {
    let dir = tempfile::tempdir().unwrap();
    let output = format!("file:{}", fifo(&dir.path().join("card")).display());
    let mut player = Player::run_in(dir, Some("short-start"), 3, &output, "");
    let (status, log) = player.wait_exit();
    assert_eq!(status.code(), Some(70), "{log}");
    assert!(log.contains("stuck at \"audio output\""), "{log}");
}

#[test]
fn a_start_slower_than_the_watchdog_but_under_its_limit_runs_normally() {
    let dir = tempfile::tempdir().unwrap();
    let identity = fifo(&dir.path().join("data/identity.toml"));
    let watchdog_s = 3;
    let mut player = Player::run_in(dir, None, watchdog_s, "null", "");
    // Counted from a line of the player, so later than its own clock: a slow machine only
    // makes the start longer, and the limit of the start is far above.
    player.wait_lines("config_loaded", 1);
    // On its own thread: a player that never reads the identity must fail the test, not hang it.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(u64::from(watchdog_s) + 1));
        let stored = "mac = \"02:aa:aa:aa:aa:aa\"\nname = \"Slow card\"\n";
        std::fs::write(identity, stored).unwrap();
    });
    let log = player.wait_lines("LMS connection failed", 1);
    assert!(log.contains("Slow card"), "{log}");
    assert!(player.child.try_wait().unwrap().is_none(), "{log}");
}

#[test]
fn a_stalled_audio_thread_exits_with_70_naming_it() {
    let mut player = Player::start(Some("stall-audio"));
    let (status, log) = player.wait_exit();
    assert_eq!(status.code(), Some(70), "{log}");
    assert!(
        log.contains("ERROR") && log.contains("audio thread"),
        "{log}"
    );
}

#[test]
fn a_panicking_io_task_exits_with_70() {
    let mut player = Player::start(Some("panic-io"));
    let (status, log) = player.wait_exit();
    assert_eq!(status.code(), Some(70), "{log}");
    assert!(
        log.contains("ERROR") && log.contains("exiting with 70"),
        "{log}"
    );
}

#[test]
fn headless_without_inputs_or_lms_stays_alive() {
    let mut player = Player::start(None);
    let log = player.wait_lines("LMS connection failed", 2);
    assert!(player.child.try_wait().unwrap().is_none(), "{log}");
    assert!(log.contains("player"), "{log}");
}

#[test]
fn a_window_that_cannot_open_leaves_the_player_running() {
    // No display server to reach: the window fails, the player must outlive the ui watch.
    let mut player = Player::run(None, 3, "[display]\nbackend = \"winit\"\n");
    let log = player.wait_lines("running without a screen", 1);
    assert!(log.contains("ERROR"), "{log}");
    std::thread::sleep(Duration::from_secs(5));
    assert!(player.child.try_wait().unwrap().is_none(), "{log}");
}

#[test]
fn linuxkms_without_a_drm_device_leaves_the_player_running() {
    // On a host with a DRM card the backend would really take the screen.
    let has_card = std::fs::read_dir("/dev/dri").is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("card"))
    });
    if has_card {
        eprintln!("skipped: this host has a DRM card");
        return;
    }
    let mut player = Player::run(None, 3, "[display]\nbackend = \"linuxkms\"\n");
    let log = player.wait_lines("running without a screen", 1);
    assert!(log.contains("linuxkms needs a DRM device"), "{log}");
    std::thread::sleep(Duration::from_secs(5));
    assert!(player.child.try_wait().unwrap().is_none(), "{log}");
}

#[test]
fn the_ready_file_does_not_depend_on_what_the_log_shows() {
    for log in [
        "level = \"error\"\n",
        "level = \"info\"\nfilter = \"warn,melosik::milestones=off\"\n",
    ] {
        let (mut player, ready) = Player::with_ready_file(None, 10, log);
        player.wait_ready(&ready);
        player.signal("TERM");
        let (_, text) = player.wait_exit();
        assert!(!text.contains("running"), "{log}: {text}");
    }
}

#[test]
fn the_ready_file_is_gone_after_a_stop() {
    for name in ["TERM", "INT"] {
        let (mut player, ready) = Player::with_ready_file(None, 10, "");
        player.wait_ready(&ready);
        player.signal(name);
        let (status, log) = player.wait_exit();
        assert_eq!(status.code(), Some(0), "{name}: {log}");
        assert!(!ready.exists(), "{name}: {log}");
    }
}

#[test]
fn a_stop_writes_the_pending_setting() {
    for name in ["TERM", "INT"] {
        let (mut player, _) = Player::with_ready_file(Some("unsaved-setting"), 10, "");
        player.wait_lines("injected unsaved setting", 1);
        let settings = player.dir.path().join("data").join("settings.toml");
        assert!(!settings.exists(), "{name}: written before the stop");
        player.signal(name);
        let (status, log) = player.wait_exit();
        assert_eq!(status.code(), Some(0), "{name}: {log}");
        let written = std::fs::read_to_string(&settings).unwrap_or_default();
        assert!(written.contains("\"fr\""), "{name}: {written:?} {log}");
    }
}

#[test]
fn a_stop_without_a_ready_file_exits_with_0() {
    for name in ["TERM", "INT"] {
        let dir = tempfile::tempdir().unwrap();
        let mut player = Player::run_in(dir, Some("unsaved-setting"), 10, "null", "");
        // Logged once the signals are handled.
        player.wait_lines("injected unsaved setting", 1);
        player.signal(name);
        let (status, log) = player.wait_exit();
        assert_eq!(status.code(), Some(0), "{name}: {log}");
    }
}

#[test]
fn the_ready_file_is_gone_after_the_exit_of_the_watchdog() {
    let (mut player, ready) = Player::with_ready_file(Some("stall-audio"), 10, "");
    player.wait_ready(&ready);
    let (status, log) = player.wait_exit();
    assert_eq!(status.code(), Some(70), "{log}");
    assert!(!ready.exists(), "{log}");
}

#[test]
fn the_ready_file_is_gone_after_an_io_panic() {
    let (mut player, ready) = Player::with_ready_file(Some("panic-io-on-signal"), 10, "");
    player.wait_ready(&ready);
    player.signal("USR1");
    let (status, log) = player.wait_exit();
    assert_eq!(status.code(), Some(70), "{log}");
    assert!(!ready.exists(), "{log}");
}

#[test]
fn a_ready_file_that_cannot_be_written_leaves_the_player_running() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing/ready");
    let args = ["--ready-file", path.to_str().unwrap()];
    let mut player = Player::spawn(dir, None, 10, "null", "", "", &args);
    let log = player.wait_lines("--ready-file", 1);
    assert!(
        log.contains("WARN") && log.contains("missing/ready"),
        "{log}"
    );
    player.wait_lines("LMS connection failed", 1);
    assert!(player.child.try_wait().unwrap().is_none(), "{log}");
}

#[test]
fn a_version_confirmed_once_is_confirmed_again_without_its_audio_output() {
    let dir = tempfile::tempdir().unwrap();
    let version = dir.path().join("version");
    let ran = dir.path().join("ran");
    let record = dir.path().join("data/confirmed.toml");
    let system = format!(
        "version_file = {version:?}\nhealthy_command = [\"sh\", \"-c\", \"echo x >> {}\"]\n",
        ran.display()
    );
    let start = |dir: TempDir, output: &str| {
        let fault = Some("short-confirm");
        let log = "level = \"info\"\n";
        Player::spawn(dir, fault, 10, output, &system, log, &[])
    };
    let runs = || std::fs::read_to_string(&ran).map_or(0, |text| text.lines().count());

    std::fs::write(&version, "1.0\n").unwrap();
    let mut player = start(dir, "null");
    player.wait_lines("the system is confirmed", 1);
    // The record follows the log line.
    let deadline = Instant::now() + BOUND;
    while !record.exists() {
        assert!(Instant::now() < deadline, "no record");
        std::thread::park_timeout(Duration::from_millis(20));
    }
    assert_eq!(runs(), 1);

    let mut player = start(player.stop(), "file:/nonexistent/card");
    let log = player.wait_lines("the system is confirmed", 1);
    assert!(log.contains("confirmed before without these"), "{log}");
    assert_eq!(runs(), 2);

    std::fs::write(&version, "1.1\n").unwrap();
    let player = start(player.stop(), "file:/nonexistent/card");
    player.wait_lines("the system is not confirmed", 1);
    assert_eq!(runs(), 2);
}
