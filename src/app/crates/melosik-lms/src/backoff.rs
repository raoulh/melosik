use std::time::Duration;

/// Reconnection delays: doubles from `base` after each failure up to `cap`, back to zero after a
/// success, so a server that comes back is reached at once and a dead one is not hammered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backoff {
    base: Duration,
    cap: Duration,
    failures: u32,
}

impl Backoff {
    pub fn new(base: Duration, cap: Duration) -> Self {
        Self {
            base,
            cap: cap.max(base),
            failures: 0,
        }
    }

    /// Records a failure and returns the delay before the next attempt.
    pub fn failure(&mut self) -> Duration {
        let shift = self.failures.min(31);
        self.failures = self.failures.saturating_add(1);
        self.base.saturating_mul(1u32 << shift).min(self.cap)
    }

    pub fn success(&mut self) {
        self.failures = 0;
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new(Duration::from_millis(500), Duration::from_secs(30))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn reconnect_delays_grow_to_a_ceiling() {
        let mut b = Backoff::new(ms(500), ms(4000));
        let delays: Vec<_> = (0..6).map(|_| b.failure()).collect();
        assert_eq!(
            delays,
            [ms(500), ms(1000), ms(2000), ms(4000), ms(4000), ms(4000)]
        );
        assert_eq!(b.failures(), 6);
        for _ in 0..100 {
            assert_eq!(b.failure(), ms(4000));
        }
    }

    #[test]
    fn reconnect_delays_restart_from_zero_after_success() {
        let mut b = Backoff::new(ms(500), ms(4000));
        b.failure();
        b.failure();
        b.failure();
        b.success();
        assert_eq!(b.failures(), 0);
        assert_eq!(b.failure(), ms(500));
        assert_eq!(b.failure(), ms(1000));
    }

    #[test]
    fn cap_below_base_is_raised_to_base() {
        let mut b = Backoff::new(ms(800), ms(100));
        assert_eq!(b.failure(), ms(800));
        assert_eq!(b.failure(), ms(800));
        assert_eq!(Backoff::default().failure(), ms(500));
    }
}
