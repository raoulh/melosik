//! What the launched binary does at start: the identity it announces, the audio output it
//! cannot open, the realtime priority it cannot get. Observed from outside, in a child process.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use tempfile::TempDir;

// Generous: only a hung binary reaches it.
const BOUND: Duration = Duration::from_secs(60);

struct Player {
    child: Child,
    lines: Receiver<String>,
    log: String,
}

struct Setup<'a> {
    dir: &'a Path,
    args: &'a [&'a str],
    config: &'a str,
}

impl Player {
    fn start(setup: &Setup) -> Self {
        // A port nobody listens on: every connection attempt is refused at once.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let path = setup.dir.join("melosik.toml");
        let text = format!(
            "version = 1\n[server]\nhost = \"127.0.0.1\"\nslimproto_port = {port}\n\
             [paths]\ndata_dir = {:?}\ncache_dir = {:?}\n[log]\nlevel = \"info\"\n{}",
            setup.dir.join("data"),
            setup.dir.join("cache"),
            setup.config,
        );
        std::fs::write(&path, text).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_melosik"))
            .arg("--config")
            .arg(&path)
            .args(setup.args)
            .env_remove("MELOSIK_FAULT")
            .env_remove("RUST_LOG")
            // Colour codes would split the `mac=` and `name=` fields.
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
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
            log: String::new(),
        }
    }

    /// Reads lines until `count` of them satisfy `wanted`; returns the last one that did.
    fn wait_for(&mut self, count: usize, wanted: impl Fn(&str) -> bool) -> String {
        let deadline = Instant::now() + BOUND;
        let (mut seen, mut last) = (0, String::new());
        while seen < count {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .lines
                .recv_timeout(left)
                .unwrap_or_else(|e| panic!("{e} before the wanted line:\n{}", self.log));
            self.log.push_str(&line);
            self.log.push('\n');
            if wanted(&line) {
                seen += 1;
                last = line;
            }
        }
        last
    }

    fn is_alive(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }

    /// The `mac` and `name` fields of the line that announces the player.
    fn announced(&mut self) -> (String, String) {
        let line = self.wait_for(1, |l| l.contains(" player ") && l.contains("mac="));
        let mac = line.split("mac=").nth(1).unwrap()[..17].to_owned();
        let name = line
            .split("name=")
            .nth(1)
            .unwrap()
            .trim()
            .trim_matches('"')
            .to_owned();
        (mac, name)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const NULL: &str = "[audio]\noutput = \"null\"\n";

fn launch(dir: &TempDir, args: &[&str], config: &str) -> (String, String) {
    let mut player = Player::start(&Setup {
        dir: dir.path(),
        args,
        config,
    });
    let who = player.announced();
    assert!(player.is_alive(), "{}", player.log);
    who
}

#[test]
fn two_launches_on_one_data_dir_announce_the_same_player() {
    let dir = tempfile::tempdir().unwrap();
    let first = launch(&dir, &[], NULL);
    let second = launch(&dir, &[], NULL);
    assert_eq!(first, second);
}

#[test]
fn the_name_comes_from_the_command_line_then_lms_then_the_config() {
    let dir = tempfile::tempdir().unwrap();
    let config = format!("[player]\nname = \"FromConfig\"\n{NULL}");
    assert_eq!(launch(&dir, &[], &config).1, "FromConfig");

    // What `keep_name` leaves behind after a rename made in the server.
    std::fs::write(
        dir.path().join("data/identity.toml"),
        "name = \"FromLms\"\n",
    )
    .unwrap();
    assert_eq!(launch(&dir, &[], &config).1, "FromLms");
    assert_eq!(launch(&dir, &["-n", "FromCli"], &config).1, "FromCli");
    assert_eq!(
        launch(&dir, &[], &config).1,
        "FromLms",
        "-n is not stored by the launch"
    );
}

#[test]
fn a_corrupt_identity_file_is_replaced_and_the_player_starts() {
    let dir = tempfile::tempdir().unwrap();
    let first = launch(&dir, &[], NULL);
    let file = dir.path().join("data/identity.toml");
    std::fs::write(&file, b"\xff\xfe mac = [").unwrap();

    let mut player = Player::start(&Setup {
        dir: dir.path(),
        args: &[],
        config: NULL,
    });
    player.wait_for(1, |l| l.contains("ERROR") && l.contains("identity.toml"));
    let (mac, _) = player.announced();
    assert!(player.is_alive(), "{}", player.log);
    assert_ne!(mac, first.0, "a new player, as the ERROR line says");
    assert!(dir.path().join("data/identity.toml.bad").exists());
    drop(player);
    assert_eq!(launch(&dir, &[], NULL).0, mac, "the replacement is stable");
}

#[test]
fn a_missing_output_warns_and_is_retried_while_the_player_lives() {
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::start(&Setup {
        dir: dir.path(),
        args: &[],
        config: "[audio]\noutput = \"hw:melosik-no-such-card\"\n",
    });
    let warn = player.wait_for(1, |l| l.contains("WARN") && l.contains("audio.output"));
    assert!(warn.contains("hw:melosik-no-such-card"), "{warn}");
    assert!(player.is_alive(), "{}", player.log);
    // The retry thread logs nothing while it fails; two refused connections show the
    // rest of the player keeps running without its output.
    player.wait_for(2, |l| l.contains("LMS connection failed"));
    assert!(player.is_alive(), "{}", player.log);
}

#[test]
fn a_realtime_priority_is_applied_or_refused_without_ending_the_player() {
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::start(&Setup {
        dir: dir.path(),
        args: &[],
        config: "[audio]\noutput = \"null\"\nrealtime_priority = 50\n",
    });
    let line = player.wait_for(1, |l| {
        l.contains("SCHED_FIFO") || l.contains("audio.realtime_priority")
    });
    if line.contains("WARN") {
        assert!(line.contains("keeps the normal scheduling"), "{line}");
    }
    player.wait_for(1, |l| l.contains("LMS connection failed"));
    assert!(player.is_alive(), "{}", player.log);
}

#[test]
fn without_any_name_the_player_takes_the_kernel_host_name() {
    let dir = tempfile::tempdir().unwrap();
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap();
    assert_eq!(launch(&dir, &[], NULL).1, host.trim());
}

#[test]
fn a_configured_mac_is_announced_and_never_stored() {
    let dir = tempfile::tempdir().unwrap();
    let config = format!("[player]\nmac = \"02:11:22:33:44:55\"\n{NULL}");
    assert_eq!(launch(&dir, &[], &config).0, "02:11:22:33:44:55");
    let stored = std::fs::read_to_string(dir.path().join("data/identity.toml")).unwrap_or_default();
    assert!(!stored.contains("mac"), "{stored}");
    // Dropping the option draws a MAC: the configured one was never kept.
    assert_ne!(launch(&dir, &[], NULL).0, "02:11:22:33:44:55");
}

fn is_metrics(line: &str) -> bool {
    line.contains("INFO melosik::metrics: metrics interval_s=")
}

/// Checks the lines of a player without a screen, measured every second.
fn check_metrics(player: &mut Player) {
    let notice = "frames are not measured on this display";
    player.wait_for(1, |l| l.contains(notice));
    let last = player.wait_for(3, is_metrics);
    for field in [
        "underruns=",
        "starvations=",
        "cpu_percent=",
        "rss_kib=",
        "rss_peak_kib=",
    ] {
        assert!(last.contains(field), "{field} is missing: {last}");
    }
    assert!(!last.contains("frames="), "{last}");
    assert_eq!(player.log.matches(notice).count(), 1, "{}", player.log);
    assert!(player.is_alive(), "{}", player.log);
}

#[test]
fn the_metrics_are_logged_at_their_interval_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::start(&Setup {
        dir: dir.path(),
        args: &["--metrics"],
        config: &format!("metrics_interval_s = 1\n{NULL}"),
    });
    check_metrics(&mut player);
    drop(player);
    let output = format!("file:{}", dir.path().join("out.wav").display());
    let mut player = Player::start(&Setup {
        dir: dir.path(),
        args: &[],
        config: &format!("metrics = true\nmetrics_interval_s = 1\n[audio]\noutput = {output:?}\n"),
    });
    check_metrics(&mut player);
}

#[test]
fn nothing_is_measured_unless_asked() {
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::start(&Setup {
        dir: dir.path(),
        args: &[],
        config: &format!("metrics_interval_s = 1\n{NULL}"),
    });
    // More than one interval apart: the reconnections wait longer each time.
    player.wait_for(4, |l| l.contains("LMS connection failed"));
    assert!(!player.log.contains("melosik::metrics"), "{}", player.log);
}
