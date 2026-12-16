//! Supervision of the long-lived threads: each bumps a counter, a stopped counter ends the
//! process so that the service manager restarts it.

use std::time::{Duration, Instant};

/// Exit code of a process that stopped itself on a stalled thread or a panicked io task
/// (`EX_SOFTWARE`).
pub const EXIT_STALLED: u8 = 70;

/// How often the counters are read, and how often the io and UI beats are bumped.
pub const PERIOD: Duration = Duration::from_secs(1);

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

/// Checks after each `tick` until a thread stalls; logs it and returns its name.
pub fn supervise(mut watchdog: Watchdog, mut tick: impl FnMut() -> Instant) -> &'static str {
    loop {
        let now = tick();
        if let Some((name, still)) = watchdog.check(now) {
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
            supervise(wd, || {
                ticks += 1;
                t0 + Duration::from_millis(500) * ticks
            })
        });
        assert_eq!(name, "ui");
        assert_eq!(ticks, 3);
        assert!(log.contains("ERROR"), "{log}");
        assert!(
            log.contains("the ui thread has not moved for 1.5s"),
            "{log}"
        );
        assert!(log.contains("exiting with 70"), "{log}");
    }
}
