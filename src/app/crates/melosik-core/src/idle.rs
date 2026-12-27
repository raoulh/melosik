//! When a player that nobody uses turns itself off. The times are elapsed times of a clock that
//! never jumps.
//! Contract: docs/software/ui.md, "Turn off when idle".

use std::time::Duration;

/// How long the player stays on once nothing plays and nobody touches it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IdleDelay {
    OneMinute,
    #[default]
    FiveMinutes,
    QuarterHour,
    HalfHour,
    OneHour,
    Never,
}

impl IdleDelay {
    pub const ALL: [Self; 6] = [
        Self::OneMinute,
        Self::FiveMinutes,
        Self::QuarterHour,
        Self::HalfHour,
        Self::OneHour,
        Self::Never,
    ];

    /// `None` for never.
    pub fn minutes(self) -> Option<u8> {
        match self {
            Self::OneMinute => Some(1),
            Self::FiveMinutes => Some(5),
            Self::QuarterHour => Some(15),
            Self::HalfHour => Some(30),
            Self::OneHour => Some(60),
            Self::Never => None,
        }
    }

    pub fn delay(self) -> Option<Duration> {
        self.minutes()
            .map(|m| Duration::from_secs(60 * u64::from(m)))
    }
}

/// Counts from the last thing that happened to the player, and only while nothing holds it.
#[derive(Debug)]
pub struct IdleCount {
    delay: IdleDelay,
    since: Option<Duration>,
}

impl IdleCount {
    /// Held until [`Self::hold`] frees it.
    pub fn new(delay: IdleDelay) -> Self {
        Self { delay, since: None }
    }

    /// Someone used the player: the count starts again.
    pub fn used(&mut self, at: Duration) {
        if self.since.is_some() {
            self.since = Some(at);
        }
    }

    /// `held` while something plays or an alarm is not over. The count starts from zero when
    /// that ends.
    pub fn hold(&mut self, at: Duration, held: bool) {
        self.since = (!held).then(|| self.since.unwrap_or(at));
    }

    /// Applies to the count in progress, which goes on.
    pub fn set_delay(&mut self, delay: IdleDelay) {
        self.delay = delay;
    }

    /// When the player turns itself off, if nothing happens before.
    pub fn due(&self) -> Option<Duration> {
        Some(self.since? + self.delay.delay()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn min(m: u64) -> Duration {
        Duration::from_secs(60 * m)
    }

    fn counting(delay: IdleDelay) -> IdleCount {
        let mut count = IdleCount::new(delay);
        count.hold(min(1), false);
        count
    }

    #[test]
    fn five_minutes_is_the_delay_of_a_player_nobody_set() {
        let minutes = IdleDelay::ALL.map(IdleDelay::minutes);
        let chosen = [Some(1), Some(5), Some(15), Some(30), Some(60), None];
        assert_eq!(minutes, chosen);
        assert_eq!(IdleDelay::default().delay(), Some(min(5)));
        assert_eq!(IdleDelay::Never.delay(), None);
    }

    #[test]
    fn each_use_starts_the_count_again() {
        let mut count = counting(IdleDelay::FiveMinutes);
        assert_eq!(count.due(), Some(min(6)));
        count.hold(min(3), false);
        assert_eq!(count.due(), Some(min(6)), "still free: the count goes on");
        count.used(min(4));
        assert_eq!(count.due(), Some(min(9)));
    }

    #[test]
    fn nothing_is_due_while_the_count_is_held_and_it_starts_again_after() {
        assert_eq!(IdleCount::new(IdleDelay::OneMinute).due(), None);
        let mut count = counting(IdleDelay::FiveMinutes);
        count.hold(min(4), true);
        assert_eq!(count.due(), None);
        count.used(min(5));
        assert_eq!(count.due(), None, "a touch does not free it");
        count.hold(min(20), false);
        assert_eq!(count.due(), Some(min(25)));
    }

    #[test]
    fn a_delay_chosen_applies_to_the_count_in_progress() {
        let mut count = counting(IdleDelay::OneHour);
        count.set_delay(IdleDelay::OneMinute);
        assert_eq!(count.due(), Some(min(2)));
        count.set_delay(IdleDelay::Never);
        assert_eq!(count.due(), None);
        count.set_delay(IdleDelay::HalfHour);
        assert_eq!(count.due(), Some(min(31)));
    }
}
