/// Step for each (previous AB, current AB) pair, indexed by `prev << 2 | cur`. A pair where
/// both lines changed at once was missed in between: its direction is unknown, it counts 0.
const STEPS: [i8; 16] = [0, 1, -1, 0, -1, 0, 0, 1, 1, 0, 0, -1, 0, -1, 1, 0];

/// Turns the two encoder lines into detents. Pure: the caller feeds the line levels after each
/// edge, in order.
#[derive(Clone, Debug)]
pub struct QuadratureDecoder {
    state: u8,
    rest: u8,
    acc: i32,
    steps_per_notch: i32,
}

impl QuadratureDecoder {
    /// `a` and `b` are the levels at rest, read when the lines are requested.
    pub fn new(steps_per_notch: u32, a: bool, b: bool) -> Self {
        let state = encode(a, b);
        let steps_per_notch = i32::try_from(steps_per_notch.max(1)).unwrap_or(i32::MAX);
        Self {
            state,
            rest: state,
            acc: 0,
            steps_per_notch,
        }
    }

    /// Returns the detents completed by this transition: +1 when B changes first, -1 the other
    /// way, 0 most of the time.
    pub fn update(&mut self, a: bool, b: bool) -> i32 {
        let cur = encode(a, b);
        self.acc += i32::from(STEPS[usize::from(self.state << 2 | cur)]);
        self.state = cur;
        let mut detents = 0;
        if self.acc >= self.steps_per_notch {
            self.acc -= self.steps_per_notch;
            detents = 1;
        } else if self.acc <= -self.steps_per_notch {
            self.acc += self.steps_per_notch;
            detents = -1;
        }
        // Back at the rest position: a half-turn that came back, or a missed step, must not
        // shift the next detents.
        if cur == self.rest {
            self.acc = 0;
        }
        detents
    }
}

fn encode(a: bool, b: bool) -> u8 {
    u8::from(a) << 1 | u8::from(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Gray sequence from rest 00, clockwise.
    const CW: [(bool, bool); 4] = [(false, true), (true, true), (true, false), (false, false)];

    fn feed(d: &mut QuadratureDecoder, seq: &[(bool, bool)]) -> Vec<i32> {
        seq.iter().map(|&(a, b)| d.update(a, b)).collect()
    }

    fn ccw() -> Vec<(bool, bool)> {
        let mut s: Vec<_> = CW.iter().rev().skip(1).copied().collect();
        s.push((false, false));
        s
    }

    #[test]
    fn transition_table_matches_gray_code() {
        let order = [0b00u8, 0b01, 0b11, 0b10];
        for i in 0..4 {
            let (from, next, prev) = (order[i], order[(i + 1) % 4], order[(i + 3) % 4]);
            assert_eq!(
                STEPS[usize::from(from << 2 | next)],
                1,
                "{from:02b}->{next:02b}"
            );
            assert_eq!(
                STEPS[usize::from(from << 2 | prev)],
                -1,
                "{from:02b}->{prev:02b}"
            );
            assert_eq!(STEPS[usize::from(from << 2 | from)], 0);
            assert_eq!(
                STEPS[usize::from(from << 2 | (from ^ 0b11))],
                0,
                "both lines changed"
            );
        }
    }

    #[test]
    fn one_detent_gives_exactly_one_step() {
        let mut d = QuadratureDecoder::new(4, false, false);
        assert_eq!(feed(&mut d, &CW), vec![0, 0, 0, 1]);
    }

    #[test]
    fn direction_is_given_by_the_leading_line() {
        let mut d = QuadratureDecoder::new(4, false, false);
        assert_eq!(feed(&mut d, &ccw()), vec![0, 0, 0, -1]);
        assert_eq!(feed(&mut d, &CW).iter().sum::<i32>(), 1);
    }

    #[test]
    fn a_bouncing_line_gives_one_step_per_detent() {
        let mut d = QuadratureDecoder::new(4, false, false);
        // A bounces at each of its edges, B is clean
        let seq = [
            (false, true),
            (true, true),
            (false, true),
            (true, true),
            (true, false),
            (true, true),
            (true, false),
            (false, false),
            (true, false),
            (false, false),
        ];
        assert_eq!(feed(&mut d, &seq).iter().sum::<i32>(), 1);
    }

    #[test]
    fn a_fast_turn_counts_every_detent() {
        let mut d = QuadratureDecoder::new(4, false, false);
        let seq: Vec<_> = CW.iter().cycle().take(4 * 25).copied().collect();
        assert_eq!(feed(&mut d, &seq).iter().sum::<i32>(), 25);
    }

    #[test]
    fn a_half_turn_that_comes_back_counts_nothing() {
        let mut d = QuadratureDecoder::new(4, false, false);
        let seq = [(false, true), (true, true), (false, true), (false, false)];
        assert_eq!(feed(&mut d, &seq), vec![0, 0, 0, 0]);
        assert_eq!(feed(&mut d, &CW), vec![0, 0, 0, 1]);
    }

    #[test]
    fn a_missed_step_does_not_shift_the_next_detents() {
        let mut d = QuadratureDecoder::new(4, false, false);
        // 01 then 10: both lines changed, unknown step, then back to rest
        let seq = [(false, true), (true, false), (false, false)];
        assert_eq!(feed(&mut d, &seq).iter().sum::<i32>(), 0);
        assert_eq!(feed(&mut d, &CW), vec![0, 0, 0, 1]);
    }

    #[test]
    fn steps_per_notch_sets_the_detent_size() {
        let mut d = QuadratureDecoder::new(2, false, false);
        assert_eq!(feed(&mut d, &CW), vec![0, 1, 0, 1]);
        let mut d = QuadratureDecoder::new(1, false, false);
        assert_eq!(feed(&mut d, &CW), vec![1, 1, 1, 1]);
        let mut d = QuadratureDecoder::new(0, true, true);
        assert_eq!(d.update(true, false), 1);
    }

    #[test]
    fn a_counter_clockwise_detent_before_the_rest_position_keeps_the_count() {
        // The detent fires away from rest, so the remainder carries into the next one.
        let mut d = QuadratureDecoder::new(2, false, false);
        assert_eq!(feed(&mut d, &ccw()), vec![0, -1, 0, -1]);
        let mut d = QuadratureDecoder::new(3, false, false);
        let seq = [ccw(), ccw()].concat();
        assert_eq!(feed(&mut d, &seq), vec![0, 0, -1, 0, 0, 0, -1, 0]);
    }
}
