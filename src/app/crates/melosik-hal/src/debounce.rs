use std::time::{Duration, Instant};

/// A level change is reported once it has held for the whole period. The caller feeds every
/// edge, then calls again at `deadline()` with the current level: no polling in between.
#[derive(Clone, Debug)]
pub struct Debouncer {
    period: Duration,
    stable: bool,
    raw: bool,
    raw_since: Instant,
}

impl Debouncer {
    pub fn new(period: Duration, level: bool, now: Instant) -> Self {
        Self {
            period,
            stable: level,
            raw: level,
            raw_since: now,
        }
    }

    /// Returns the new debounced level when it changes.
    pub fn update(&mut self, level: bool, now: Instant) -> Option<bool> {
        if level != self.raw {
            self.raw = level;
            self.raw_since = now;
        }
        if self.raw != self.stable && now.saturating_duration_since(self.raw_since) >= self.period {
            self.stable = self.raw;
            return Some(self.stable);
        }
        None
    }

    /// When to call `update` again, if a change is pending.
    pub fn deadline(&self) -> Option<Instant> {
        (self.raw != self.stable).then(|| self.raw_since + self.period)
    }

    pub fn level(&self) -> bool {
        self.stable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Duration = Duration::from_millis(20);

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    /// Feeds edges at the given millisecond offsets, then settles at each deadline; returns
    /// the reported changes.
    fn run(edges: &[(u64, bool)]) -> Vec<bool> {
        let t0 = Instant::now();
        let mut d = Debouncer::new(P, false, t0);
        let mut out = Vec::new();
        for (i, &(t, level)) in edges.iter().enumerate() {
            out.extend(d.update(level, ms(t0, t)));
            let next = edges.get(i + 1).map(|&(n, _)| ms(t0, n));
            if let Some(dl) = d.deadline()
                && next.is_none_or(|n| dl <= n)
            {
                out.extend(d.update(level, dl));
            }
        }
        out
    }

    #[test]
    fn a_bounce_never_gives_two_presses() {
        // press bounces 5 times within 4 ms, release bounces too
        let edges = [
            (0, true),
            (1, false),
            (2, true),
            (3, false),
            (4, true),
            (500, false),
            (501, true),
            (502, false),
        ];
        assert_eq!(run(&edges), vec![true, false]);
    }

    #[test]
    fn a_burst_shorter_than_the_period_is_ignored() {
        assert_eq!(
            run(&[(0, true), (5, false), (10, true), (15, false)]),
            Vec::<bool>::new()
        );
    }

    #[test]
    fn a_long_press_gives_one_press_and_one_release() {
        let t0 = Instant::now();
        let mut d = Debouncer::new(P, false, t0);
        assert_eq!(d.update(true, t0), None);
        assert_eq!(d.deadline(), Some(ms(t0, 20)));
        assert_eq!(d.update(true, ms(t0, 19)), None);
        assert_eq!(d.update(true, ms(t0, 20)), Some(true));
        assert_eq!(d.deadline(), None);
        // held for 5 s: no repeat
        assert_eq!(d.update(true, ms(t0, 5000)), None);
        assert!(d.level());
        assert_eq!(d.update(false, ms(t0, 5001)), None);
        assert_eq!(d.update(false, ms(t0, 5021)), Some(false));
        assert!(!d.level());
    }

    #[test]
    fn each_edge_restarts_the_period() {
        let t0 = Instant::now();
        let mut d = Debouncer::new(P, false, t0);
        d.update(true, t0);
        d.update(false, ms(t0, 15));
        d.update(true, ms(t0, 18));
        assert_eq!(d.deadline(), Some(ms(t0, 38)));
        assert_eq!(d.update(true, ms(t0, 37)), None);
        assert_eq!(d.update(true, ms(t0, 38)), Some(true));
    }

    #[test]
    fn a_return_to_the_stable_level_cancels_the_change() {
        let t0 = Instant::now();
        let mut d = Debouncer::new(P, true, t0);
        d.update(false, t0);
        d.update(true, ms(t0, 3));
        assert_eq!(d.deadline(), None);
        assert_eq!(d.update(true, ms(t0, 100)), None);
    }
}
