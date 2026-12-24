//! Start-up milestones: one INFO line each, so that boot time is measured from the log alone.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const CONFIG_LOADED: &str = "config_loaded";
pub const FIRST_FRAME: &str = "first_frame";
pub const AUDIO_OPEN: &str = "audio_open";
pub const LMS_CONNECTED: &str = "lms_connected";
/// Reached by itself once the output is open and the server has answered.
pub const PLAYER_READY: &str = "player_ready";
/// The io runtime, the alarm and the display (or its absence) answer: the supervisor stops
/// waiting, even without audio or LMS, so that the local alarm can ring.
pub const RUNNING: &str = "running";

pub struct Milestones {
    started: Instant,
    uptime: fn() -> Option<Duration>,
    seen: Mutex<Vec<&'static str>>,
}

impl Milestones {
    /// `started` is taken first thing in `main`; the uptime gives the time before the process.
    pub fn new(started: Instant, uptime: fn() -> Option<Duration>) -> Self {
        Self {
            started,
            uptime,
            seen: Mutex::new(Vec::new()),
        }
    }

    pub fn started(&self) -> Instant {
        self.started
    }

    /// Logs `name` the first time only: a reconnection is not a start-up.
    pub fn reach(&self, name: &'static str) {
        let ready = {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            if seen.contains(&name) {
                return;
            }
            seen.push(name);
            let ready = [AUDIO_OPEN, LMS_CONNECTED].iter().all(|m| seen.contains(m))
                && !seen.contains(&PLAYER_READY);
            if ready {
                seen.push(PLAYER_READY);
            }
            ready
        };
        // Logged after the lock: a slow log writer must not hold the threads that reach a
        // milestone.
        self.log(name);
        if ready {
            self.log(PLAYER_READY);
        }
    }

    pub fn reached(&self, name: &str) -> bool {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.contains(&name)
    }

    fn log(&self, name: &str) {
        let since_start_ms = self.started.elapsed().as_millis();
        match (self.uptime)() {
            Some(uptime) => {
                let uptime_s = uptime.as_secs_f64();
                tracing::info!(milestone = name, since_start_ms, uptime_s, "start-up");
            }
            None => tracing::info!(milestone = name, since_start_ms, "start-up"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::logged;

    fn up() -> Option<Duration> {
        Some(Duration::from_millis(7_250))
    }

    #[test]
    fn each_milestone_is_logged_once_with_both_clocks() {
        let m = Milestones::new(Instant::now(), up);
        let ((), log) = logged(|| {
            m.reach(CONFIG_LOADED);
            m.reach(CONFIG_LOADED);
        });
        assert_eq!(
            log.matches("milestone=\"config_loaded\"").count(),
            1,
            "{log}"
        );
        assert!(log.contains("since_start_ms="), "{log}");
        assert!(log.contains("uptime_s=7.25"), "{log}");
    }

    #[test]
    fn the_player_is_ready_once_audio_and_lms_are_both_reached() {
        let m = Milestones::new(Instant::now(), || None);
        let ((), log) = logged(|| {
            m.reach(LMS_CONNECTED);
            m.reach(LMS_CONNECTED);
        });
        assert!(!log.contains(PLAYER_READY), "{log}");
        assert!(!log.contains("uptime_s"), "{log}");
        let ((), log) = logged(|| {
            m.reach(AUDIO_OPEN);
            m.reach(AUDIO_OPEN);
            m.reach(PLAYER_READY);
        });
        assert_eq!(
            log.matches("milestone=\"player_ready\"").count(),
            1,
            "{log}"
        );
        assert!(m.reached(PLAYER_READY));
        let ready = log.find("player_ready");
        assert!(log.find("audio_open") < ready, "{log}");
    }
}
