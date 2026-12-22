//! Supervision of the long-lived threads: each bumps a counter, a stopped counter ends the
//! process so that the service manager restarts it.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Exit code of a process that stopped itself on a stalled thread or a panicked io task
/// (`EX_SOFTWARE`).
pub const EXIT_STALLED: u8 = 70;

/// How often the counters are read, and how often the io and UI beats are bumped.
pub const PERIOD: Duration = Duration::from_secs(1);

/// How long the start may take, from the start of the process to the watchdog: as long as a
/// start may take and still confirm its system slot, see [`crate::healthy::WINDOW`]. A disk or
/// a sound card that answers late takes seconds; more than this never ends.
pub const START_LIMIT: Duration = crate::healthy::WINDOW;

/// The start limit under the `short-start` test fault.
pub const SHORT_START: Duration = Duration::from_secs(3);

/// What is left of the start limit. A longer `system.watchdog_s` asks for patience, so the
/// start gets as much.
pub fn start_left(limit: Duration, watchdog: Duration, elapsed: Duration) -> Duration {
    limit.max(watchdog).saturating_sub(elapsed)
}

/// The start, seen from the thread that performs it. Dropped before [`Starting::done`], it
/// tells the watchdog thread that the process is already ending.
pub struct Starting {
    step: Arc<Mutex<&'static str>>,
    armed: Sender<Watchdog>,
}

/// The start, seen from the watchdog thread.
pub struct Started {
    step: Arc<Mutex<&'static str>>,
    armed: Receiver<Watchdog>,
}

pub fn starting(step: &'static str) -> (Starting, Started) {
    let step = Arc::new(Mutex::new(step));
    let (armed, rx) = channel();
    let watched = Started {
        step: step.clone(),
        armed: rx,
    };
    (Starting { step, armed }, watched)
}

impl Starting {
    /// Names what comes next, for the log of a start that never ends.
    pub fn step(&self, name: &'static str) {
        *self.step.lock().unwrap_or_else(PoisonError::into_inner) = name;
    }

    /// Hands the threads to watch over: the limit of the start no longer applies.
    pub fn done(self, watchdog: Watchdog) {
        // Fails only if the start limit has just passed: the process is exiting.
        let _ = self.armed.send(watchdog);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum End {
    /// This step of the start, or this thread, is stuck.
    Stalled(&'static str),
    /// The start gave up by itself.
    Abandoned,
}

/// Waits at most `left` for the end of the start, then supervises the threads. `ending` is
/// called before the log line: a stuck log writer must not hold it back.
pub fn guard(
    started: &Started,
    left: Duration,
    tick: impl FnMut() -> Instant,
    ending: impl FnOnce(),
) -> End {
    match started.armed.recv_timeout(left) {
        Ok(watchdog) => End::Stalled(supervise(watchdog, tick, ending)),
        Err(RecvTimeoutError::Disconnected) => End::Abandoned,
        Err(RecvTimeoutError::Timeout) => {
            ending();
            let step = *started.step.lock().unwrap_or_else(PoisonError::into_inner);
            tracing::error!(
                step,
                "the start is stuck at \"{step}\"; exiting with {EXIT_STALLED}"
            );
            End::Stalled(step)
        }
    }
}

struct Beat {
    name: &'static str,
    read: Box<dyn Fn() -> u64 + Send>,
    last: u64,
    moved: Instant,
}

pub struct Watchdog {
    limit: Duration,
    beats: Vec<Beat>,
}

impl Watchdog {
    pub fn new(limit: Duration) -> Self {
        Self {
            limit,
            beats: Vec::new(),
        }
    }

    pub fn watch(
        &mut self,
        name: &'static str,
        read: impl Fn() -> u64 + Send + 'static,
        now: Instant,
    ) {
        let last = read();
        self.beats.push(Beat {
            name,
            read: Box::new(read),
            last,
            moved: now,
        });
    }

    /// The first thread whose counter has not moved for longer than the limit.
    pub fn check(&mut self, now: Instant) -> Option<(&'static str, Duration)> {
        for beat in &mut self.beats {
            let value = (beat.read)();
            if value != beat.last {
                beat.last = value;
                beat.moved = now;
            }
            let still = now.saturating_duration_since(beat.moved);
            if still > self.limit {
                return Some((beat.name, still));
            }
        }
        None
    }
}

/// Checks after each `tick` until a thread stalls; calls `ending`, logs the stall and returns
/// the name of the thread.
pub fn supervise(
    mut watchdog: Watchdog,
    mut tick: impl FnMut() -> Instant,
    ending: impl FnOnce(),
) -> &'static str {
    loop {
        let now = tick();
        if let Some((name, still)) = watchdog.check(now) {
            ending();
            tracing::error!(
                thread = name,
                "the {name} thread has not moved for {still:?}; exiting with {EXIT_STALLED}"
            );
            return name;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    use super::*;
    use crate::tests::logged;

    fn counter() -> (Arc<AtomicU64>, impl Fn() -> u64 + Send + 'static) {
        let c = Arc::new(AtomicU64::new(0));
        let read = {
            let c = c.clone();
            move || c.load(Relaxed)
        };
        (c, read)
    }

    #[test]
    fn a_moving_counter_is_never_reported() {
        let t0 = Instant::now();
        let mut wd = Watchdog::new(Duration::from_secs(10));
        let (audio, read) = counter();
        wd.watch("audio", read, t0);
        for s in 1..=60 {
            audio.fetch_add(1, Relaxed);
            assert_eq!(wd.check(t0 + Duration::from_secs(s)), None);
        }
    }

    #[test]
    fn a_counter_still_past_the_limit_names_its_thread() {
        let t0 = Instant::now();
        let mut wd = Watchdog::new(Duration::from_secs(10));
        let (audio, read_audio) = counter();
        let (_io, read_io) = counter();
        wd.watch("audio", read_audio, t0);
        wd.watch("io", read_io, t0);
        audio.fetch_add(1, Relaxed);
        assert_eq!(wd.check(t0 + Duration::from_secs(5)), None);
        // Exactly at the limit is not yet a stall.
        audio.fetch_add(1, Relaxed);
        assert_eq!(wd.check(t0 + Duration::from_secs(10)), None);
        audio.fetch_add(1, Relaxed);
        let late = t0 + Duration::from_millis(10_001);
        assert_eq!(wd.check(late), Some(("io", Duration::from_millis(10_001))));
    }

    #[test]
    fn a_stall_is_logged_as_an_error_naming_the_thread() {
        let t0 = Instant::now();
        let mut wd = Watchdog::new(Duration::from_secs(1));
        let (_ui, read) = counter();
        wd.watch("ui", read, t0);
        let mut ticks = 0;
        let (name, log) = logged(|| {
            supervise(
                wd,
                || {
                    ticks += 1;
                    t0 + Duration::from_millis(500) * ticks
                },
                || tracing::info!("ending"),
            )
        });
        assert_eq!(name, "ui");
        assert_eq!(ticks, 3);
        assert!(log.contains("ending") && log.contains("ERROR"), "{log}");
        assert!(log.find("ending") < log.find("ERROR"), "{log}");
        assert!(
            log.contains("the ui thread has not moved for 1.5s"),
            "{log}"
        );
        assert!(log.contains("exiting with 70"), "{log}");
    }

    #[test]
    fn a_start_past_its_limit_is_logged_with_the_step_it_is_stuck_at() {
        let (starting, started) = starting("identity");
        starting.step("audio output");
        let ending = || tracing::info!("ending");
        let (end, log) = logged(|| guard(&started, Duration::ZERO, || unreachable!(), ending));
        assert_eq!(end, End::Stalled("audio output"));
        assert!(log.contains("ending") && log.contains("ERROR"), "{log}");
        assert!(log.find("ending") < log.find("ERROR"), "{log}");
        assert!(log.contains("stuck at \"audio output\""), "{log}");
        assert!(log.contains("exiting with 70"), "{log}");
        // Too late: the process is exiting, and the main thread must not panic meanwhile.
        drop(started);
        starting.done(Watchdog::new(Duration::ZERO));
    }

    #[test]
    fn a_finished_start_leaves_the_threads_to_the_watchdog() {
        let t0 = Instant::now();
        let mut wd = Watchdog::new(Duration::from_secs(1));
        let (_ui, read) = counter();
        wd.watch("ui", read, t0);
        let (starting, started) = starting("identity");
        starting.done(wd);
        // Handed over in time: a limit already passed when it is read changes nothing.
        let mut ended = false;
        let tick = || t0 + Duration::from_secs(2);
        let end = guard(&started, Duration::ZERO, tick, || ended = true);
        assert_eq!(end, End::Stalled("ui"));
        assert!(ended);
    }

    #[test]
    fn a_start_that_fails_by_itself_is_not_a_stall() {
        let (starting, started) = starting("identity");
        drop(starting);
        let (end, log) =
            logged(|| guard(&started, START_LIMIT, || unreachable!(), || unreachable!()));
        assert_eq!(end, End::Abandoned);
        assert!(log.is_empty(), "{log}");
    }

    #[test]
    fn the_start_limit_counts_from_the_process_start_and_follows_a_longer_watchdog() {
        let s = Duration::from_secs;
        assert_eq!(start_left(START_LIMIT, s(10), s(1)), s(29));
        assert_eq!(start_left(START_LIMIT, s(60), s(1)), s(59));
        assert_eq!(start_left(START_LIMIT, s(10), s(31)), Duration::ZERO);
    }
}
