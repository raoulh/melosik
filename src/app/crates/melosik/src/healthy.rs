//! Says when the app is running and when the system can be confirmed: a new slot is only
//! confirmed once it has stayed up, so a release that crashes a while after the start is
//! rolled back by the boot counter. Contract: architecture.md, "Watchdog and app alive".

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use tokio::time::{Instant, sleep, sleep_until};

use melosik_config::Display;
use melosik_linux::system::RealtimeCpu;

use crate::confirmed::{Record, Standing};
use crate::milestones::{self, Milestones};
use crate::process::{self, Failure};

/// The criteria must be met within this after the start of the process.
pub const WINDOW: Duration = Duration::from_secs(30);

/// Window and hold under the fault that keeps a test short. The hold of a known version is
/// short enough to be the real one there too.
pub const SHORT_CONFIRM: (Duration, Duration) = (Duration::from_secs(20), Duration::from_secs(2));

/// How long after the start the criteria must keep holding, at least, for a version the record
/// does not know.
pub const HOLD_MIN: Duration = Duration::from_secs(60);

/// How long a version the record knows must keep running, counted from `running`. A power cut
/// before its end costs a boot try, and three in a row bring the other slot back. Several
/// periods of the counters: on a healthy start each has moved by its end.
pub const KNOWN_HOLD: Duration = Duration::from_secs(5);

/// The criteria are flags and counters, not events: they are looked at on a timer.
pub const POLL: Duration = Duration::from_secs(1);

/// Floor of the stall limit, far above the 1 s period of the counters. The limit is
/// `watchdog_s` itself: a counter silent for that long is what the watchdog kills for.
pub const STALL_MIN: Duration = Duration::from_secs(5);

/// A hung command must not keep a task around forever.
pub const RUN_LIMIT: Duration = Duration::from_secs(30);

/// rauc or its D-Bus service may not be ready yet at boot.
pub const ATTEMPTS: u32 = 3;
pub const RETRY_GAP: Duration = Duration::from_secs(10);

const AUDIO: &str = "audio output (audio.output)";
const FIRST_FRAME: &str = "first frame";
const DISPLAY: &str = "display (failed, running headless)";
const ALARM: &str = "alarm task";
const UI_STALLED: &str = "ui (not beating)";
const ALARM_STALLED: &str = "alarm task (not beating)";

/// What the criteria read, taken at one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    /// A display is configured, whether or not it opened.
    pub screen: bool,
    pub ui_gone: bool,
    pub ui_beats: u64,
    pub alarm_beats: u64,
    pub audio_open: bool,
}

/// The live sources of a [`Snapshot`].
pub struct Signals {
    screen: bool,
    ui_gone: Arc<AtomicBool>,
    ui_beats: Arc<AtomicU64>,
    alarm_beats: Arc<AtomicU64>,
    milestones: Arc<Milestones>,
}

impl Signals {
    /// The screen criterion comes from the config, not from whether the backend opened: a
    /// configured screen that fails must keep a new version from being confirmed.
    pub fn new(
        display: Option<&Display>,
        ui_gone: Arc<AtomicBool>,
        ui_beats: Arc<AtomicU64>,
        alarm_beats: Arc<AtomicU64>,
        milestones: Arc<Milestones>,
    ) -> Self {
        Self {
            screen: display.is_some(),
            ui_gone,
            ui_beats,
            alarm_beats,
            milestones,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let ui_gone = self.ui_gone.load(Relaxed);
        Snapshot {
            screen: self.screen,
            ui_gone,
            // Past this point the watchdog bumps the counter for a window that is gone.
            ui_beats: if ui_gone {
                0
            } else {
                self.ui_beats.load(Relaxed)
            },
            alarm_beats: self.alarm_beats.load(Relaxed),
            audio_open: self.milestones.reached(milestones::AUDIO_OPEN),
        }
    }
}

/// Running: enough for the supervisor to leave the app alone and for the local alarm to ring.
/// A display that failed is headless, which still runs.
pub fn missing_running(s: &Snapshot) -> Vec<&'static str> {
    let mut lacking = Vec::new();
    if s.alarm_beats == 0 {
        lacking.push(ALARM);
    }
    if s.screen && !s.ui_gone && s.ui_beats == 0 {
        lacking.push(FIRST_FRAME);
    }
    lacking
}

/// Healthy: running, the audio output open and, when a display is configured, a display that
/// works: a release that breaks the screen must roll back.
pub fn missing_healthy(s: &Snapshot) -> Vec<&'static str> {
    let mut lacking = missing_running(s);
    if !s.audio_open {
        lacking.push(AUDIO);
    }
    if s.screen && s.ui_gone {
        lacking.push(DISPLAY);
    }
    lacking
}

struct Track {
    last: u64,
    moved: Instant,
}

impl Track {
    fn new(value: u64, now: Instant) -> Self {
        Self {
            last: value,
            moved: now,
        }
    }

    fn stalled(&mut self, value: u64, now: Instant, limit: Duration) -> bool {
        if value != self.last {
            self.last = value;
            self.moved = now;
        }
        now.saturating_duration_since(self.moved) > limit
    }
}

pub struct Plan {
    pub command: Option<Vec<String>>,
    /// Taken first thing in `main`: the window and `hold` count from it, not from this task.
    pub start: Instant,
    pub window: Duration,
    pub hold: Duration,
    /// Instead of `hold` for a version the record knows, and from the moment it runs.
    pub known_hold: Duration,
    pub poll: Duration,
    pub stall: Duration,
    pub run_limit: Duration,
    pub attempts: u32,
    pub retry_gap: Duration,
    /// A version it knows only has to run.
    pub record: Record,
    /// The one this process was started with: the command must not run under the limit that
    /// guards the audio thread.
    pub realtime_cpu: RealtimeCpu,
}

impl Plan {
    pub fn new(
        command: Option<Vec<String>>,
        start: Instant,
        watchdog_s: u32,
        realtime_cpu: RealtimeCpu,
    ) -> Self {
        Self {
            command,
            start,
            window: WINDOW,
            hold: HOLD_MIN.max(Duration::from_secs(u64::from(watchdog_s) * 2)),
            known_hold: KNOWN_HOLD,
            poll: POLL,
            stall: STALL_MIN.max(Duration::from_secs(u64::from(watchdog_s))),
            run_limit: RUN_LIMIT,
            attempts: ATTEMPTS,
            retry_gap: RETRY_GAP,
            record: Record::default(),
            realtime_cpu,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Confirmed,
    /// Every attempt failed: logged, the app goes on.
    Failed,
    /// Running was reached, nothing to run.
    NoCommand,
    /// The criteria were not all met within the window. The app may still have reported that it
    /// runs, later.
    NotAlive,
    /// A criterion fell while the app was being observed.
    Lost,
}

async fn nap(poll: Duration, deadline: Instant) {
    sleep_until((Instant::now() + poll).min(deadline)).await;
}

/// Calls `running` once the app runs, however late, then, with a command, waits for the criteria
/// within the window, watches them until the hold ends and runs the command. The criteria are the
/// healthy ones, or only the running ones and a short hold for a version the record knows, longer
/// when a counter has not moved since `running`. A start slower than the window is never confirmed.
/// The io runtime answering is shown by this task running at all.
pub async fn confirm(
    plan: &Plan,
    mut probe: impl FnMut() -> Snapshot,
    running: impl FnOnce(),
) -> Outcome {
    let by = plan.start + plan.window;
    let not_alive = |mut lacking: Vec<&str>| {
        if lacking.is_empty() {
            lacking.push("a start within the window");
        }
        tracing::warn!(
            missing = lacking.join(", "),
            "not alive after {:?}; the system is not confirmed",
            plan.window
        );
        Outcome::NotAlive
    };
    let mut late = None;
    let (ran, at_running) = loop {
        let snap = probe();
        let lacking = missing_running(&snap);
        // Before looking at success, here and below: what comes past the deadline is late too.
        if late.is_none() && Instant::now() >= by {
            late = Some(not_alive(lacking.clone()));
        }
        if lacking.is_empty() {
            running();
            break (Instant::now(), snap);
        }
        if late.is_some() {
            sleep(plan.poll).await;
        } else {
            nap(plan.poll, by).await;
        }
    };
    if let Some(outcome) = late {
        return outcome;
    }
    let Some((program, args)) = plan.command.as_deref().and_then(<[String]>::split_first) else {
        return Outcome::NoCommand;
    };
    let record = plan.record.clone();
    let standing = tokio::task::spawn_blocking(move || record.standing())
        .await
        .unwrap_or(Standing::Unknown);
    let known = standing == Standing::Confirmed;
    let (missing, until): (fn(&Snapshot) -> Vec<&'static str>, _) = if known {
        tracing::info!("this version was confirmed before: running is enough");
        (missing_running, ran + plan.known_hold)
    } else {
        (missing_healthy, plan.start + plan.hold)
    };
    let (hold, from) = if known {
        (plan.known_hold, "running")
    } else {
        (plan.hold, "the start")
    };
    let lost = |lacking: Vec<&str>, within: Duration| {
        tracing::warn!(
            missing = lacking.join(", "),
            "lost within {within:?} of {from}; the system is not confirmed"
        );
        Outcome::Lost
    };
    // A known version has already met its criteria within the window: a slow read of the record
    // must not take its hold away.
    if !known {
        loop {
            let lacking = missing(&probe());
            if Instant::now() >= by {
                return not_alive(lacking);
            }
            if lacking.is_empty() {
                break;
            }
            nap(plan.poll, by).await;
        }
    }
    let now = Instant::now();
    let first = probe();
    let mut ui = Track::new(first.ui_beats, now);
    let mut alarm = Track::new(first.alarm_beats, now);
    while Instant::now() < until {
        nap(plan.poll, until).await;
        let snap = probe();
        let now = Instant::now();
        let mut lacking = missing(&snap);
        // A display that failed counts no beat: at the healthy level it is already missing.
        if snap.screen && !snap.ui_gone && ui.stalled(snap.ui_beats, now, plan.stall) {
            lacking.push(UI_STALLED);
        }
        if alarm.stalled(snap.alarm_beats, now, plan.stall) {
            lacking.push(ALARM_STALLED);
        }
        if !lacking.is_empty() {
            return lost(lacking, hold);
        }
    }
    if known {
        // The short hold ends before the stall limit, which can then say nothing: a counter that
        // has not moved yet has until that limit, as the watchdog gives it.
        let limit = ran + plan.stall;
        let snap = loop {
            let snap = probe();
            let lacking = missing(&snap);
            if !lacking.is_empty() {
                return lost(lacking, plan.stall);
            }
            let mut still = Vec::new();
            if snap.screen && !snap.ui_gone && snap.ui_beats == at_running.ui_beats {
                still.push(UI_STALLED);
            }
            if snap.alarm_beats == at_running.alarm_beats {
                still.push(ALARM_STALLED);
            }
            if still.is_empty() {
                break snap;
            }
            if Instant::now() >= limit {
                return lost(still, plan.stall);
            }
            nap(plan.poll, limit).await;
        };
        let absent = missing_healthy(&snap);
        if !absent.is_empty() {
            tracing::warn!(
                missing = absent.join(", "),
                "confirming a version confirmed before without these"
            );
        }
    }
    let outcome = run(program, args, plan).await;
    // Only the healthy level writes the record.
    if let (Outcome::Confirmed, Standing::New(version)) = (&outcome, standing) {
        let record = plan.record.clone();
        // A write that cannot be done only warns: the system stays confirmed.
        let _ = tokio::task::spawn_blocking(move || record.remember(&version)).await;
    }
    outcome
}

async fn run(program: &str, args: &[String], plan: &Plan) -> Outcome {
    let mut shown = vec![program.to_owned()];
    shown.extend_from_slice(args);
    for attempt in 1..=plan.attempts.max(1) {
        match process::run(program, args, plan.run_limit, plan.realtime_cpu).await {
            Ok(_) => {
                tracing::info!(command = ?shown, "the system is confirmed");
                return Outcome::Confirmed;
            }
            Err(Failure { started, why }) => {
                tracing::warn!(command = ?shown, attempt, "healthy_command {why}");
                if !started {
                    return Outcome::Failed;
                }
            }
        }
        if attempt < plan.attempts {
            sleep(plan.retry_gap).await;
        }
    }
    Outcome::Failed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::logged;
    use std::cell::Cell;
    use std::path::Path;
    use tokio::time::timeout;

    const MS: Duration = Duration::from_millis(10);
    /// For what a real command must not reach: a machine that stops for seconds stays under it.
    const NEVER: Duration = Duration::from_secs(60);

    fn good() -> Snapshot {
        Snapshot {
            screen: true,
            ui_gone: false,
            ui_beats: 1,
            alarm_beats: 1,
            audio_open: true,
        }
    }

    fn plan(command: Option<Vec<String>>) -> Plan {
        Plan {
            command,
            start: Instant::now(),
            window: NEVER,
            hold: 3 * MS,
            known_hold: 3 * MS,
            poll: MS,
            stall: NEVER,
            run_limit: NEVER,
            attempts: 3,
            retry_gap: MS,
            record: Record::default(),
            realtime_cpu: RealtimeCpu::current(),
        }
    }

    fn go(plan: &Plan, probe: impl FnMut() -> Snapshot) -> (Outcome, String, bool) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ran = Cell::new(false);
        let (out, log) = logged(|| rt.block_on(confirm(plan, probe, || ran.set(true))));
        (out, log, ran.get())
    }

    /// `go` for what ends before the command, `age` after the start of the process: on a paused
    /// clock, so that only the limits of the plan count.
    fn go_paused(
        mut plan: Plan,
        age: Duration,
        probe: impl FnMut() -> Snapshot,
    ) -> (Outcome, String, bool) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .unwrap();
        let ran = Cell::new(false);
        let (out, log) = logged(|| {
            rt.block_on(async {
                plan.start = Instant::now() - age;
                confirm(&plan, probe, || ran.set(true)).await
            })
        });
        (out, log, ran.get())
    }

    fn touch(path: &Path) -> Option<Vec<String>> {
        Some(vec!["touch".into(), path.display().to_string()])
    }

    fn sh(script: &str) -> Option<Vec<String>> {
        Some(vec!["sh".into(), "-c".into(), script.into()])
    }

    #[test]
    fn the_command_runs_with_the_real_time_limit_of_the_plan() {
        let dir = tempfile::tempdir().unwrap();
        let limits = dir.path().join("limits");
        let mut plan = plan(sh(&format!("cat /proc/self/limits > {}", limits.display())));
        plan.realtime_cpu.soft = Some(Duration::from_millis(321));
        assert_eq!(go(&plan, good).0, Outcome::Confirmed);
        let limits = std::fs::read_to_string(limits).unwrap();
        let line = limits.lines().find(|l| l.contains("realtime timeout"));
        assert!(line.unwrap().contains(" 321000 "), "{limits}");
    }

    #[test]
    fn criteria_of_running_and_of_healthy() {
        assert!(missing_running(&good()).is_empty());
        assert!(missing_healthy(&good()).is_empty());
        let no_frame = Snapshot {
            ui_beats: 0,
            ..good()
        };
        assert_eq!(missing_running(&no_frame), [FIRST_FRAME]);
        let headless = Snapshot {
            screen: false,
            ui_beats: 0,
            ..good()
        };
        assert!(missing_healthy(&headless).is_empty());
        let no_audio = Snapshot {
            audio_open: false,
            ..good()
        };
        assert!(missing_running(&no_audio).is_empty());
        assert_eq!(missing_healthy(&no_audio), [AUDIO]);
        let no_alarm = Snapshot {
            alarm_beats: 0,
            ..good()
        };
        assert_eq!(missing_running(&no_alarm), [ALARM]);
        let failed = Snapshot {
            ui_gone: true,
            ui_beats: 0,
            ..good()
        };
        assert!(missing_running(&failed).is_empty());
        assert_eq!(missing_healthy(&failed), [DISPLAY]);
    }

    #[test]
    fn signals_read_the_live_state() {
        let ms = Arc::new(Milestones::new(std::time::Instant::now(), || None));
        let s = Signals {
            screen: true,
            ui_gone: Arc::new(AtomicBool::new(false)),
            ui_beats: Arc::new(AtomicU64::new(3)),
            alarm_beats: Arc::new(AtomicU64::new(2)),
            milestones: ms.clone(),
        };
        let snap = s.snapshot();
        assert_eq!(
            (snap.ui_beats, snap.alarm_beats, snap.audio_open),
            (3, 2, false)
        );
        ms.reach(milestones::AUDIO_OPEN);
        s.ui_gone.store(true, Relaxed);
        let snap = s.snapshot();
        assert!(snap.audio_open && snap.ui_gone);
        assert_eq!(snap.ui_beats, 0);
    }

    #[test]
    fn confirms_once_stable_and_runs_the_command() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("a b; c");
        let (out, log, ran) = go(&plan(touch(&mark)), good);
        assert_eq!(out, Outcome::Confirmed);
        assert!(ran && mark.exists());
        assert!(log.contains("confirmed"), "{log}");
    }

    #[test]
    fn headless_without_a_configured_screen_confirms() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let snap = Snapshot {
            screen: false,
            ui_beats: 0,
            ..good()
        };
        let (out, _, _) = go(&plan(touch(&mark)), move || snap);
        assert_eq!(out, Outcome::Confirmed);
        assert!(mark.exists());
    }

    #[test]
    fn running_without_audio_but_not_healthy() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let snap = Snapshot {
            audio_open: false,
            ..good()
        };
        let mut p = plan(touch(&mark));
        p.window = 20 * MS;
        let (out, log, ran) = go_paused(p, Duration::ZERO, move || snap);
        assert_eq!(out, Outcome::NotAlive);
        assert!(ran, "running is reported without audio");
        assert!(!mark.exists());
        assert!(log.contains("WARN") && log.contains(AUDIO), "{log}");
        assert!(log.contains("not alive after 200ms"), "{log}");
    }

    #[test]
    fn a_failed_display_is_running_but_never_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let snap = Snapshot {
            ui_gone: true,
            ui_beats: 0,
            ..good()
        };
        let mut p = plan(touch(&mark));
        p.window = 20 * MS;
        let (out, log, ran) = go_paused(p, Duration::ZERO, move || snap);
        assert_eq!(out, Outcome::NotAlive);
        assert!(ran && !mark.exists());
        assert!(log.contains("display (failed"), "{log}");
    }

    #[test]
    fn running_is_reported_without_a_command() {
        let (out, _, ran) = go(&plan(None), good);
        assert_eq!((out, ran), (Outcome::NoCommand, true));
        let (out, _, _) = go(&plan(Some(vec![])), good);
        assert_eq!(out, Outcome::NoCommand);
    }

    fn slow_start(first_beat: Option<Duration>) -> (Option<Outcome>, String, Option<Duration>) {
        slow(|at| Snapshot {
            alarm_beats: u64::from(first_beat.is_some_and(|b| at >= b)),
            ..good()
        })
    }

    /// A start that shows `state` of the time since the start of the process, on a paused clock
    /// and with the limits of the binary. Says what came out within an hour, the log, and when
    /// the app was reported running.
    fn slow(state: impl Fn(Duration) -> Snapshot) -> (Option<Outcome>, String, Option<Duration>) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let ran = Cell::new(None);
        let (out, log) = logged(|| {
            rt.block_on(async {
                let start = Instant::now();
                let plan = Plan::new(touch(&mark), start, 10, RealtimeCpu::current());
                let probe = || state(start.elapsed());
                let running = || ran.set(Some(start.elapsed()));
                let hour = Duration::from_secs(3600);
                timeout(hour, confirm(&plan, probe, running)).await.ok()
            })
        });
        assert!(!mark.exists(), "the system is confirmed: {log}");
        (out, log, ran.get())
    }

    #[test]
    fn a_start_slower_than_the_window_is_reported_but_never_confirmed() {
        let (out, log, ran) = slow_start(Some(WINDOW + POLL * 9 / 2));
        assert_eq!(out, Some(Outcome::NotAlive));
        assert!(
            ran.is_some_and(|at| at >= WINDOW + 4 * POLL && at <= WINDOW + 6 * POLL),
            "{ran:?}"
        );
        assert_eq!(log.matches("WARN").count(), 1, "{log}");
        assert!(
            log.contains("not alive after 30s") && log.contains(ALARM),
            "{log}"
        );
    }

    #[test]
    fn a_start_completed_at_the_deadline_runs_but_is_never_confirmed() {
        let (out, log, ran) = slow_start(Some(WINDOW));
        assert_eq!(out, Some(Outcome::NotAlive));
        assert!(ran.is_some_and(|at| at <= WINDOW + POLL), "{ran:?}");
        assert!(log.contains("a start within the window"), "{log}");
    }

    #[test]
    fn audio_opened_at_the_deadline_is_never_confirmed() {
        let (out, log, ran) = slow(|at| Snapshot {
            audio_open: at >= WINDOW,
            ..good()
        });
        assert_eq!((out, ran), (Some(Outcome::NotAlive), Some(Duration::ZERO)));
        assert!(log.contains("a start within the window"), "{log}");
    }

    #[test]
    fn an_app_that_never_runs_is_warned_about_once_and_never_reported() {
        let (out, log, ran) = slow_start(None);
        assert_eq!((out, ran), (None, None));
        assert_eq!(log.matches("WARN").count(), 1, "{log}");
    }

    #[test]
    fn the_deadline_counts_from_the_start_of_the_process() {
        let mut p = plan(sh("exit 0"));
        p.window = Duration::from_secs(2);
        let probes = Cell::new(0);
        let probe = || {
            probes.set(probes.get() + 1);
            Snapshot {
                audio_open: false,
                ..good()
            }
        };
        let (out, log, _) = go_paused(p, Duration::from_secs(4), probe);
        assert_eq!(out, Outcome::NotAlive);
        assert_eq!(probes.get(), 1, "the window runs again");
        assert!(log.contains("not alive after 2s"), "{log}");
    }

    #[test]
    fn a_criterion_lost_while_held_means_no_command() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let calls = Cell::new(0);
        let probe = || {
            calls.set(calls.get() + 1);
            Snapshot {
                audio_open: calls.get() < 5,
                ..good()
            }
        };
        let mut p = plan(touch(&mark));
        p.hold = 200 * MS;
        let (out, log, _) = go_paused(p, Duration::ZERO, probe);
        assert_eq!(out, Outcome::Lost);
        assert!(!mark.exists());
        assert!(log.contains("lost within") && log.contains(AUDIO), "{log}");
    }

    #[test]
    fn a_stalled_counter_while_held_means_no_command() {
        let mark = tempfile::tempdir().unwrap();
        let mark = mark.path().join("good");
        let mut p = plan(touch(&mark));
        p.hold = 300 * MS;
        p.stall = 5 * MS;
        let (out, log, _) = go_paused(p, Duration::ZERO, good);
        assert_eq!(out, Outcome::Lost);
        assert!(!mark.exists());
        assert!(log.contains(UI_STALLED), "{log}");
    }

    #[test]
    fn a_stalled_alarm_while_the_ui_beats_means_no_command() {
        let mark = tempfile::tempdir().unwrap();
        let mark = mark.path().join("good");
        let beats = Cell::new(0);
        let probe = || {
            beats.set(beats.get() + 1);
            Snapshot {
                ui_beats: beats.get(),
                ..good()
            }
        };
        let mut p = plan(touch(&mark));
        p.hold = 300 * MS;
        p.stall = 5 * MS;
        let (out, log, _) = go_paused(p, Duration::ZERO, probe);
        assert_eq!(out, Outcome::Lost);
        assert!(!mark.exists());
        assert!(log.contains(ALARM_STALLED), "{log}");
        assert!(!log.contains(UI_STALLED), "{log}");
    }

    #[test]
    fn a_headless_unit_does_not_need_the_ui_to_beat() {
        let mark = tempfile::tempdir().unwrap();
        let mark = mark.path().join("good");
        let beats = Cell::new(0);
        let probe = || {
            beats.set(beats.get() + 1);
            Snapshot {
                screen: false,
                ui_beats: 0,
                alarm_beats: beats.get(),
                ..good()
            }
        };
        let mut p = plan(touch(&mark));
        p.hold = 100 * MS;
        p.stall = 5 * MS;
        let (out, _, _) = go(&p, probe);
        assert_eq!(out, Outcome::Confirmed);
        assert!(mark.exists());
    }

    #[test]
    fn the_stall_limit_follows_the_watchdog() {
        let at = |s| Plan::new(None, Instant::now(), s, RealtimeCpu::current()).stall;
        assert_eq!(at(3), STALL_MIN);
        assert_eq!(at(10), Duration::from_secs(10));
    }

    #[test]
    fn a_configured_display_that_failed_is_not_healthy() {
        let ms = Arc::new(Milestones::new(std::time::Instant::now(), || None));
        ms.reach(milestones::AUDIO_OPEN);
        let sig = |display: Option<&Display>| {
            let s = Signals::new(
                display,
                Arc::new(AtomicBool::new(true)),
                Arc::new(AtomicU64::new(0)),
                Arc::new(AtomicU64::new(1)),
                ms.clone(),
            );
            missing_healthy(&s.snapshot())
        };
        assert_eq!(sig(Some(&Display::default())), [DISPLAY]);
        assert!(sig(None).is_empty());
    }

    #[test]
    fn moving_counters_do_not_stall() {
        let beats = Cell::new(0);
        let probe = || {
            beats.set(beats.get() + 1);
            Snapshot {
                ui_beats: beats.get(),
                alarm_beats: beats.get(),
                ..good()
            }
        };
        let mut p = plan(sh("exit 0"));
        p.hold = 20 * MS;
        p.stall = 5 * MS;
        let (out, _, _) = go(&p, probe);
        assert_eq!(out, Outcome::Confirmed);
    }

    fn record(dir: &Path, version: &str) -> Record {
        let version_file = dir.join("version");
        std::fs::write(&version_file, format!("{version}\n")).unwrap();
        Record::new(dir, Some(version_file))
    }

    fn known(dir: &Path, mark: &Path) -> Plan {
        record(dir, "1.0").remember("1.0");
        let mut p = plan(touch(mark));
        p.record = record(dir, "1.0");
        p
    }

    fn bare() -> Snapshot {
        Snapshot {
            ui_gone: true,
            ui_beats: 0,
            audio_open: false,
            ..good()
        }
    }

    /// `bare`, with an alarm task that beats at each look.
    fn bare_beating() -> impl FnMut() -> Snapshot {
        let mut alarm_beats = 0;
        move || {
            alarm_beats += 1;
            Snapshot {
                alarm_beats,
                ..bare()
            }
        }
    }

    /// A start with the limits of the binary, on a paused clock. The command cannot start, so it
    /// costs no time: `Failed` says that it was asked for, and the time is when.
    fn asked(record: Record, state: impl Fn(Duration) -> Snapshot) -> (Outcome, Duration, String) {
        asked_after(Duration::ZERO, Duration::ZERO, record, state)
    }

    /// `asked`, first looked at `age` after the start, with a record that takes `read` to be read.
    fn asked_after(
        age: Duration,
        read: Duration,
        record: Record,
        state: impl Fn(Duration) -> Snapshot,
    ) -> (Outcome, Duration, String) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .max_blocking_threads(1)
            .build()
            .unwrap();
        let ((out, at), log) = logged(|| {
            rt.block_on(async {
                let start = Instant::now() - age;
                let command = Some(vec!["/nonexistent/melosik-mark-good".into()]);
                let mut plan = Plan::new(command, start, WATCHDOG_S, RealtimeCpu::current());
                plan.record = record;
                // The only blocking thread is busy, so the record is not read before the clock has
                // moved, however fast the disk.
                let (free, busy) = std::sync::mpsc::channel::<()>();
                tokio::task::spawn_blocking(move || busy.recv());
                let (out, ()) = tokio::join!(
                    biased;
                    confirm(&plan, || state(start.elapsed()), || {}),
                    async move {
                        if !read.is_zero() {
                            tokio::time::advance(read).await;
                        }
                        drop(free);
                    }
                );
                (out, start.elapsed())
            })
        });
        (out, at, log)
    }

    /// What an app shows that starts to run at `ran`, its counters beating each second.
    fn runs_from(ran: Duration, at: Duration) -> Snapshot {
        let beats = (at + POLL).saturating_sub(ran).as_secs();
        Snapshot {
            ui_beats: beats,
            alarm_beats: beats,
            ..good()
        }
    }

    const RAN: Duration = Duration::from_secs(2);
    const WATCHDOG_S: u32 = 10;
    const STALL: Duration = Duration::from_secs(WATCHDOG_S as u64);

    /// `runs_from(RAN)`, with one counter that does not move from `running` to `beats_at`.
    fn still_to(ui: bool, beats_at: Duration, at: Duration) -> Snapshot {
        let mut snap = runs_from(RAN, at);
        if at < beats_at {
            let still = if ui {
                &mut snap.ui_beats
            } else {
                &mut snap.alarm_beats
            };
            *still = (*still).min(1);
        }
        snap
    }

    #[test]
    fn a_known_version_is_asked_for_soon_after_it_runs() {
        let dir = tempfile::tempdir().unwrap();
        let p = known(dir.path(), dir.path());
        let (out, at, log) = asked(p.record, |at| runs_from(RAN, at));
        assert_eq!((out, at), (Outcome::Failed, RAN + KNOWN_HOLD), "{log}");
    }

    #[test]
    fn a_version_the_record_does_not_hold_keeps_the_long_hold() {
        for (version, content) in [("1.1", None), ("", None), ("1.0", Some("broken ["))] {
            let dir = tempfile::tempdir().unwrap();
            known(dir.path(), dir.path());
            if let Some(content) = content {
                std::fs::write(dir.path().join(crate::confirmed::FILE), content).unwrap();
            }
            let record = record(dir.path(), version);
            let (out, at, log) = asked(record, |at| runs_from(RAN, at));
            assert_eq!((out, at), (Outcome::Failed, HOLD_MIN), "{version:?}: {log}");
        }
    }

    #[test]
    fn a_known_version_that_runs_late_in_the_window_keeps_its_whole_hold() {
        let dir = tempfile::tempdir().unwrap();
        let record = || known(dir.path(), dir.path()).record;
        let ran = WINDOW - POLL;
        let (out, at, log) = asked(record(), |at| runs_from(ran, at));
        assert_eq!((out, at), (Outcome::Failed, ran + KNOWN_HOLD), "{log}");
        let (out, _, log) = asked(record(), |at| runs_from(WINDOW, at));
        assert_eq!(out, Outcome::NotAlive, "{log}");
    }

    #[test]
    fn a_slow_read_of_the_record_takes_nothing_from_the_hold_of_a_known_version() {
        let ran = WINDOW - Duration::from_millis(100);
        let read = Duration::from_millis(200);
        let dir = tempfile::tempdir().unwrap();
        let known = || known(dir.path(), dir.path()).record;
        let (out, at, log) = asked_after(ran, read, known(), |at| runs_from(ran, at));
        assert_eq!((out, at), (Outcome::Failed, ran + KNOWN_HOLD), "{log}");
        let (out, at, log) = asked_after(ran, read, known(), |at| Snapshot {
            alarm_beats: u64::from(at == ran),
            ..runs_from(ran, at)
        });
        assert_eq!((out, at), (Outcome::Lost, ran + read + POLL), "{log}");
        let new = record(dir.path(), "1.1");
        let (out, _, log) = asked_after(ran, read, new, |at| runs_from(ran, at));
        assert_eq!(out, Outcome::NotAlive, "{log}");
    }

    #[test]
    fn a_known_version_with_a_counter_still_since_running_is_not_confirmed() {
        for (ui, lacking, moving) in [
            (true, UI_STALLED, ALARM_STALLED),
            (false, ALARM_STALLED, UI_STALLED),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let p = known(dir.path(), dir.path());
            let (out, at, log) = asked(p.record, |at| still_to(ui, Duration::MAX, at));
            assert_eq!((out, at), (Outcome::Lost, RAN + STALL), "{log}");
            assert!(log.contains("lost within 10s of running"), "{log}");
            assert!(log.contains(lacking) && !log.contains(moving), "{log}");
        }
    }

    #[test]
    fn a_known_version_whose_counter_beats_late_is_asked_for_at_that_beat() {
        for ui in [true, false] {
            for beats_at in [RAN + KNOWN_HOLD + POLL, RAN + STALL] {
                let dir = tempfile::tempdir().unwrap();
                let p = known(dir.path(), dir.path());
                let (out, at, log) = asked(p.record, |at| still_to(ui, beats_at, at));
                assert_eq!((out, at), (Outcome::Failed, beats_at), "ui {ui}: {log}");
            }
        }
    }

    #[test]
    fn a_known_version_that_stops_running_while_a_beat_is_awaited_is_not_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let p = known(dir.path(), dir.path());
        let stops = RAN + KNOWN_HOLD + POLL;
        let (out, at, log) = asked(p.record, |at| {
            let mut snap = still_to(false, Duration::MAX, at);
            if at >= stops {
                snap.ui_beats = 0;
            }
            snap
        });
        assert_eq!((out, at), (Outcome::Lost, stops), "{log}");
        assert!(log.contains(FIRST_FRAME), "{log}");
    }

    #[test]
    fn a_version_confirmed_before_needs_neither_audio_nor_display() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let (out, log, _) = go(&known(dir.path(), &mark), bare_beating());
        assert_eq!(out, Outcome::Confirmed);
        assert!(mark.exists());
        assert!(log.contains("WARN"), "{log}");
        assert!(log.contains(AUDIO) && log.contains(DISPLAY), "{log}");
    }

    #[test]
    fn a_known_version_with_a_dead_display_outlasts_the_stall_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let mut p = known(dir.path(), &mark);
        p.known_hold = 300 * MS;
        p.stall = 5 * MS;
        let (out, log, _) = go(&p, bare_beating());
        assert_eq!(out, Outcome::Confirmed, "{log}");
        assert!(mark.exists());
        assert!(log.contains("WARN") && log.contains(DISPLAY), "{log}");
    }

    #[test]
    fn a_healthy_start_is_recorded_and_the_next_one_needs_only_running() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let mut p = plan(touch(&mark));
        p.record = record(dir.path(), "1.0");
        p.window = 20 * MS;
        assert_eq!(go(&p, bare).0, Outcome::NotAlive);
        assert_eq!(p.record.standing(), Standing::New("1.0".into()));
        p.start = Instant::now();
        p.window = NEVER;
        let (out, log, _) = go(&p, good);
        assert_eq!(out, Outcome::Confirmed);
        assert!(!log.contains("WARN"), "{log}");
        assert_eq!(p.record.standing(), Standing::Confirmed);
        std::fs::remove_file(&mark).unwrap();
        p.start = Instant::now();
        assert_eq!(go(&p, bare_beating()).0, Outcome::Confirmed);
        assert!(mark.exists());
    }

    #[test]
    fn a_version_the_record_does_not_hold_needs_audio_and_display() {
        for (version, content) in [("1.1", None), ("", None), ("1.0", Some("broken ["))] {
            let dir = tempfile::tempdir().unwrap();
            let mark = dir.path().join("good");
            let mut p = known(dir.path(), &mark);
            p.record = record(dir.path(), version);
            if let Some(content) = content {
                std::fs::write(dir.path().join(crate::confirmed::FILE), content).unwrap();
            }
            p.window = 20 * MS;
            let (out, log, _) = go_paused(p, Duration::ZERO, bare);
            assert_eq!(out, Outcome::NotAlive, "{version:?} {content:?}");
            assert!(!mark.exists());
            assert!(log.contains(AUDIO) && log.contains(DISPLAY), "{log}");
        }
    }

    #[test]
    fn a_known_version_that_does_not_run_is_not_confirmed() {
        let no_alarm = Snapshot {
            alarm_beats: 0,
            ..bare()
        };
        let no_frame = Snapshot {
            ui_beats: 0,
            ..good()
        };
        for snap in [no_alarm, no_frame] {
            let dir = tempfile::tempdir().unwrap();
            let mark = dir.path().join("good");
            let mut p = known(dir.path(), &mark);
            p.window = 20 * MS;
            let out = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async { timeout(30 * MS, confirm(&p, || snap, || {})).await });
            assert!(out.is_err(), "{snap:?}");
            assert!(!mark.exists());
        }
    }

    #[test]
    fn a_known_version_whose_counters_stall_is_not_confirmed() {
        let stalls = [(false, UI_STALLED), (true, ALARM_STALLED)];
        for (ui_moves, expected) in stalls {
            let dir = tempfile::tempdir().unwrap();
            let mark = dir.path().join("good");
            let mut p = known(dir.path(), &mark);
            p.known_hold = 300 * MS;
            p.stall = 5 * MS;
            let beats = Cell::new(0);
            let probe = || {
                beats.set(beats.get() + 1);
                let (ui_beats, alarm_beats) = if ui_moves {
                    (beats.get(), 1)
                } else {
                    (1, beats.get())
                };
                Snapshot {
                    ui_beats,
                    alarm_beats,
                    audio_open: false,
                    ..good()
                }
            };
            let (out, log, _) = go_paused(p, Duration::ZERO, probe);
            assert_eq!(out, Outcome::Lost);
            assert!(!mark.exists());
            assert!(log.contains(expected), "{log}");
        }
    }

    #[test]
    fn a_command_that_fails_records_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = plan(sh("exit 1"));
        p.record = record(dir.path(), "1.0");
        assert_eq!(go(&p, good).0, Outcome::Failed);
        assert!(!dir.path().join(crate::confirmed::FILE).exists());
    }

    #[test]
    fn a_record_that_cannot_be_written_leaves_the_system_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = plan(sh("exit 0"));
        let version_file = dir.path().join("version");
        std::fs::write(&version_file, "1.0\n").unwrap();
        p.record = Record::new(&dir.path().join("none"), Some(version_file));
        assert_eq!(go(&p, good).0, Outcome::Confirmed);
    }

    #[test]
    fn retries_until_it_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let tries = dir.path().join("tries");
        let script = format!("echo x >> {0}; [ $(wc -l < {0}) -ge 3 ]", tries.display());
        let (out, log, _) = go(&plan(sh(&script)), good);
        assert_eq!(out, Outcome::Confirmed);
        assert_eq!(std::fs::read_to_string(&tries).unwrap().lines().count(), 3);
        assert_eq!(log.matches("healthy_command failed").count(), 2, "{log}");
    }

    #[test]
    fn gives_up_after_the_attempts_with_the_output_logged() {
        let script = "echo said-out; echo said-err >&2; exit 3";
        let (out, log, _) = go(&plan(sh(script)), good);
        assert_eq!(out, Outcome::Failed);
        assert_eq!(log.matches("healthy_command failed").count(), 3, "{log}");
        assert!(
            log.contains("said-out") && log.contains("said-err"),
            "{log}"
        );
        assert!(log.contains(r#"["sh", "-c""#), "{log}");
    }

    #[test]
    fn a_missing_program_is_logged_and_not_retried() {
        let cmd = Some(vec!["/nonexistent/melosik-mark-good".into()]);
        let (out, log, _) = go(&plan(cmd), good);
        assert_eq!(out, Outcome::Failed);
        assert_eq!(log.matches("did not start").count(), 1, "{log}");
    }

    #[test]
    fn output_beyond_the_limit_does_not_block_the_command() {
        let script = "head -c 200000 /dev/zero | tr '\\0' x; exit 1";
        let mut p = plan(sh(script));
        p.attempts = 1;
        let (out, log, _) = go(&p, good);
        assert_eq!(out, Outcome::Failed);
        assert!(log.len() < 8000, "{}", log.len());
    }

    /// Runs `script` once, where `$held` leaves a process that keeps the pipes open for 20 s.
    /// Returns the outcome and whether that process had ended by then.
    fn with_pipes_held(script: &str, run_limit: Duration) -> (Outcome, bool) {
        let dir = tempfile::tempdir().unwrap();
        let ended = dir.path().join("ended");
        let held = format!("(sleep 20; touch '{}') &", ended.display());
        let mut p = plan(sh(&script.replace("$held", &held)));
        p.run_limit = run_limit;
        p.attempts = 1;
        let (out, _, _) = go(&p, good);
        (out, ended.exists())
    }

    #[test]
    fn a_background_process_holding_the_pipes_does_not_extend_the_bound() {
        for script in ["$held exit 1", "$held wait"] {
            let got = with_pipes_held(script, 20 * MS);
            assert_eq!(got, (Outcome::Failed, false), "{script}");
        }
    }

    #[test]
    fn a_successful_command_is_not_held_by_a_background_process() {
        let got = with_pipes_held("$held exit 0", NEVER);
        assert_eq!(got, (Outcome::Confirmed, false));
    }

    #[test]
    fn a_hung_command_is_cut() {
        let mut p = plan(Some(vec!["sleep".into(), "30".into()]));
        p.run_limit = 5 * MS;
        p.attempts = 1;
        let (out, log, _) = go(&p, good);
        assert_eq!(out, Outcome::Failed);
        assert!(log.contains("did not end"), "{log}");
    }
}
