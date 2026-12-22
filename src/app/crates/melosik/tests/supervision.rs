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
    _dir: TempDir,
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
             [system]\nwatchdog_s = {watchdog_s}\n[log]\nlevel = \"info\"\n{extra}",
            dir.path().join("data"),
            dir.path().join("cache"),
        );
        std::fs::write(&config, text).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_melosik"));
        command
            .arg("--config")
            .arg(&config)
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
        Self {
            child,
            lines,
            _dir: dir,
        }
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
