//! Asynchronous feedback: the I2S clock is the master and the host is told how many
//! frames per millisecond to send, in the 10.14 format of full-speed UAC1.
//!
//! The value is the real output rate plus a correction proportional to how far the
//! buffer sits from its target level. The level is low-pass filtered first, since it
//! saw-tooths by one packet every millisecond.

/// One frame per millisecond in 10.14 fixed point.
pub const ONE_FRAME_PER_MS: u32 = 1 << 14;

/// Correction in 10.14 units per frame of level error: about one frame per second per
/// frame of error, a time constant near one second.
const GAIN: i64 = 16;

/// Filter weight 1/2^FILTER_SHIFT per update, a 64 ms time constant at 1 kHz.
const FILTER_SHIFT: u32 = 6;

/// The correction never moves the rate more than 1/CLAMP_DIV of nominal (0.5 %).
const CLAMP_DIV: u32 = 200;

/// Nominal 10.14 value for a rate in millihertz.
pub fn nominal_q14(rate_mhz: u64) -> u32 {
    ((rate_mhz << 14) / 1_000_000) as u32
}

/// Value to report before the loop has seen a level: the real output rate at `rate`.
pub fn seed(sys_hz: u32, rate: u32) -> u32 {
    nominal_q14(crate::format::actual_rate_mhz(
        sys_hz,
        crate::format::pio_divider_q8(sys_hz, rate),
    ))
}

/// Packs a 10.14 value as the three bytes a full-speed feedback endpoint sends.
pub const fn to_bytes(v: u32) -> [u8; 3] {
    [v as u8, (v >> 8) as u8, (v >> 16) as u8]
}

#[derive(Clone, Debug)]
pub struct Feedback {
    nominal: u32,
    target: u32,
    /// Filtered level in frames, 24.8 fixed point.
    level_q8: i64,
    value: u32,
}

impl Feedback {
    pub fn new(rate_mhz: u64, target_frames: u32) -> Feedback {
        let nominal = nominal_q14(rate_mhz);
        Feedback {
            nominal,
            target: target_frames,
            level_q8: i64::from(target_frames) << 8,
            value: nominal,
        }
    }

    pub fn nominal(&self) -> u32 {
        self.nominal
    }

    pub fn value(&self) -> u32 {
        self.value
    }

    /// Feeds the buffer level once per USB frame, sampled before the packet is pushed, and
    /// returns the new feedback value.
    pub fn update(&mut self, level_frames: u32) -> u32 {
        let sample = i64::from(level_frames) << 8;
        self.level_q8 += (sample - self.level_q8) >> FILTER_SHIFT;
        let error_q8 = (i64::from(self.target) << 8) - self.level_q8;
        let limit = i64::from(self.nominal / CLAMP_DIV);
        let correction = ((error_q8 * GAIN) >> 8).clamp(-limit, limit);
        self.value = (i64::from(self.nominal) + correction) as u32;
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nominal_values() {
        assert_eq!(nominal_q14(48_000_000), 786_432);
        assert_eq!(nominal_q14(44_100_000), 722_534);
        assert_eq!(to_bytes(786_432), [0x00, 0x00, 0x0c]);
        assert_eq!(ONE_FRAME_PER_MS, 16_384);
    }

    #[test]
    fn seed_is_the_real_output_rate() {
        assert_eq!(seed(125_000_000, 48_000), nominal_q14(48_003_072));
        assert_eq!(
            seed(125_000_000, 44_100),
            nominal_q14(crate::format::actual_rate_mhz(
                125_000_000,
                crate::format::pio_divider_q8(125_000_000, 44_100)
            ))
        );
        assert_ne!(seed(125_000_000, 44_100), seed(125_000_000, 48_000));
    }

    #[test]
    fn at_target_reports_nominal() {
        let mut fb = Feedback::new(48_000_000, 144);
        for _ in 0..1000 {
            assert_eq!(fb.update(144), fb.nominal());
        }
        assert_eq!(fb.value(), 786_432);
    }

    #[test]
    fn low_level_asks_for_more_high_level_for_less() {
        let mut low = Feedback::new(48_000_000, 144);
        let mut high = low.clone();
        for _ in 0..200 {
            low.update(100);
            high.update(200);
        }
        assert!(low.value() > low.nominal());
        assert!(high.value() < high.nominal());
    }

    #[test]
    fn correction_is_clamped() {
        let mut fb = Feedback::new(48_000_000, 1000);
        for _ in 0..5000 {
            fb.update(0);
        }
        assert_eq!(fb.value(), 786_432 + 786_432 / 200);
        for _ in 0..5000 {
            fb.update(10_000);
        }
        assert_eq!(fb.value(), 786_432 - 786_432 / 200);
    }

    /// Closed loop: the host sends what the feedback asks for, the I2S side drains at a
    /// rate 100 ppm away from nominal. The level must settle near the target, not drift.
    #[test]
    fn closed_loop_follows_a_clock_offset() {
        for ppm in [-100i64, 0, 100] {
            let rate_mhz = 48_000_000u64;
            let target = 144u32;
            let mut fb = Feedback::new(rate_mhz, target);
            // Levels and rates in 1/2^14 frames so the fractions accumulate exactly.
            let drain = (((rate_mhz as i64) << 14) / 1_000_000) * (1_000_000 + ppm) / 1_000_000;
            let mut level: i64 = i64::from(target) << 14;
            let mut sent_frac: i64 = 0;
            for _ in 0..30_000 {
                let before = (level >> 14) as u32;
                sent_frac += i64::from(fb.value());
                let whole = sent_frac >> 14;
                sent_frac -= whole << 14;
                level += whole << 14;
                fb.update(before);
                level -= drain;
                assert!(level > 0, "underrun at {ppm} ppm");
            }
            let err = (level >> 14) - i64::from(target);
            assert!(err.abs() <= 10, "{ppm} ppm: level {err} frames off target");
        }
    }
}
