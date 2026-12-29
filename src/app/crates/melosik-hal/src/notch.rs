//! Steps of an encoder counted into notches, when its driver reports them one by one.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotchCounter {
    steps_per_notch: i32,
    reversed: bool,
    rest: i32,
}

impl NotchCounter {
    pub fn new(steps_per_notch: u32, reversed: bool) -> Self {
        Self {
            steps_per_notch: i32::try_from(steps_per_notch).unwrap_or(i32::MAX).max(1),
            reversed,
            rest: 0,
        }
    }

    /// The notches completed by `steps`. What is left of a notch is dropped when the knob
    /// turns the other way: kept, it would delay the first notch of the way back.
    pub fn turn(&mut self, steps: i32) -> Option<i32> {
        let steps = if self.reversed {
            steps.saturating_neg()
        } else {
            steps
        };
        if steps.signum() * self.rest.signum() < 0 {
            self.rest = 0;
        }
        let total = self.rest.saturating_add(steps);
        self.rest = total % self.steps_per_notch;
        Some(total / self.steps_per_notch).filter(|&notches| notches != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turns(counter: &mut NotchCounter, steps: &[i32]) -> Vec<Option<i32>> {
        steps.iter().map(|&s| counter.turn(s)).collect()
    }

    #[test]
    fn a_slow_turn_gives_one_notch_every_two_steps() {
        let mut c = NotchCounter::new(2, false);
        assert_eq!(turns(&mut c, &[1, 1, 1, 1]), [None, Some(1), None, Some(1)]);
        assert_eq!(turns(&mut c, &[-1, -1]), [None, Some(-1)]);
    }

    #[test]
    fn steps_merged_in_one_event_give_every_notch() {
        let mut c = NotchCounter::new(2, false);
        assert_eq!(turns(&mut c, &[2, 3, 3]), [Some(1), Some(1), Some(2)]);
        assert_eq!(turns(&mut c, &[-5, -1]), [Some(-2), Some(-1)]);
    }

    #[test]
    fn a_change_of_direction_drops_the_rest() {
        let mut c = NotchCounter::new(2, false);
        assert_eq!(
            turns(&mut c, &[1, 1, 1, -1, -1]),
            [None, Some(1), None, None, Some(-1)]
        );
    }

    #[test]
    fn half_a_notch_that_comes_back_gives_nothing() {
        let mut c = NotchCounter::new(2, false);
        assert_eq!(turns(&mut c, &[1, -1, 1, -1]), [None; 4]);
    }

    #[test]
    fn a_lost_step_keeps_one_notch_per_detent() {
        let mut c = NotchCounter::new(2, false);
        // The second detent has one step only.
        assert_eq!(turns(&mut c, &[2, 1]), [Some(1), None]);
        for _ in 0..3 {
            assert_eq!(turns(&mut c, &[1, 1]), [Some(1), None]);
        }
    }

    #[test]
    fn reversed_and_steps_per_notch_combine() {
        for (steps, reverse, expected) in [
            (1, false, [Some(1), Some(1), Some(-1)]),
            (1, true, [Some(-1), Some(-1), Some(1)]),
            (2, false, [None, Some(1), None]),
            (2, true, [None, Some(-1), None]),
        ] {
            let mut c = NotchCounter::new(steps, reverse);
            assert_eq!(turns(&mut c, &[1, 1, -1]), expected, "{steps} {reverse}");
        }
    }

    #[test]
    fn the_extremes_do_not_overflow() {
        assert_eq!(NotchCounter::new(1, true).turn(i32::MIN), Some(i32::MAX));
        assert_eq!(NotchCounter::new(0, false).turn(3), Some(3));
        let mut c = NotchCounter::new(u32::MAX, false);
        assert_eq!(c.turn(i32::MAX - 1), None);
        assert_eq!(c.turn(i32::MAX), Some(1));
        assert_eq!(c.turn(0), None);
    }
}
