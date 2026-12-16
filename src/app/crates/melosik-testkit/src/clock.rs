use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use melosik_core::Clock;

/// Clock that only moves when the test advances it, so no test sleeps to wait for a timer.
#[derive(Debug)]
pub struct FakeClock {
    wall: SystemTime,
    mono: Instant,
    elapsed: Mutex<Duration>,
}

impl FakeClock {
    pub fn new(wall: SystemTime) -> Self {
        Self {
            wall,
            mono: Instant::now(),
            elapsed: Mutex::new(Duration::ZERO),
        }
    }

    pub fn advance(&self, by: Duration) {
        *self.elapsed() += by;
    }

    fn elapsed(&self) -> std::sync::MutexGuard<'_, Duration> {
        // A panicking test thread must not hide the clock from the others.
        self.elapsed.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Clock for FakeClock {
    fn now(&self) -> SystemTime {
        self.wall + *self.elapsed()
    }

    fn monotonic(&self) -> Instant {
        self.mono + *self.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_still_until_advanced() {
        let clock = FakeClock::new(SystemTime::UNIX_EPOCH);
        let (n, m) = (clock.now(), clock.monotonic());
        assert_eq!((clock.now(), clock.monotonic()), (n, m));
    }

    #[test]
    fn now_and_monotonic_move_together() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let clock = FakeClock::new(start);
        let m0 = clock.monotonic();
        clock.advance(Duration::from_secs(90));
        clock.advance(Duration::from_millis(500));
        assert_eq!(clock.now(), start + Duration::from_millis(90_500));
        assert_eq!(clock.monotonic() - m0, Duration::from_millis(90_500));
    }

    #[test]
    fn survives_a_poisoned_lock() {
        let clock = std::sync::Arc::new(FakeClock::new(SystemTime::UNIX_EPOCH));
        let c = clock.clone();
        let _ = std::thread::spawn(move || {
            let _guard = c.elapsed();
            panic!("poison");
        })
        .join();
        clock.advance(Duration::from_secs(1));
        assert_eq!(clock.now(), SystemTime::UNIX_EPOCH + Duration::from_secs(1));
    }
}
