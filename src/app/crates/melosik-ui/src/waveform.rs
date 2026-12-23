//! The bars that stand for the levels of a track on Now Playing, and how many are played.

use std::time::Duration;

use melosik_core::{Waveform, WaveformKey};
use slint::ModelRc;

pub const BARS: usize = 55;

/// A bar starts every `PITCH` of a drawing `WIDTH` wide: the ratio of `pl-wave-pitch` to
/// `pl-bar-w` in the theme, the same at every scale.
const PITCH: usize = 9;
const WIDTH: usize = 496;

/// The bars of one track. The model is built once and never written: showing it again gives the
/// window the one it has, which changes nothing.
#[derive(Clone, Debug)]
pub struct Bars {
    pub key: WaveformKey,
    /// From 0, the shortest bar, to 1, the tallest.
    pub heights: ModelRc<f32>,
}

impl Bars {
    pub fn new(key: WaveformKey, waveform: &Waveform) -> Self {
        Self {
            key,
            heights: ModelRc::from(heights(waveform)),
        }
    }
}

/// The mean of the levels each bar covers, its gap included so that every level counts once.
fn heights(waveform: &Waveform) -> [f32; BARS] {
    let levels = waveform.levels();
    let start = |bar: usize| bar * PITCH * levels.len() / WIDTH;
    std::array::from_fn(|bar| {
        let end = if bar + 1 == BARS {
            levels.len()
        } else {
            start(bar + 1)
        };
        let covered = &levels[start(bar)..end];
        let sum: u32 = covered.iter().map(|level| u32::from(*level)).sum();
        sum as f32 / (covered.len() as f32 * f32::from(u8::MAX))
    })
}

/// How many bars have their left edge reached at `elapsed` of `total`. In integers: a float
/// could miss an edge met exactly.
pub fn played(elapsed: Duration, total: Duration) -> i32 {
    let passed = (elapsed.as_nanos() * WIDTH as u128)
        .checked_div(total.as_nanos() * PITCH as u128)
        .unwrap_or(0);
    (passed + 1).min(BARS as u128) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn silence_and_full_scale_give_the_shortest_and_the_tallest_bars() {
        assert_eq!(heights(&Waveform::new([0; 256])), [0.0; BARS]);
        assert_eq!(heights(&Waveform::new([255; 256])), [1.0; BARS]);
    }

    #[test]
    fn a_bar_is_the_mean_of_the_levels_it_covers() {
        let mut levels = [0; 256];
        // The first bar covers levels 0 to 3, the second 4 to 8, the last 250 to 255.
        levels[..9].copy_from_slice(&[10, 20, 30, 40, 0, 0, 255, 255, 0]);
        levels[250..].copy_from_slice(&[0, 0, 0, 0, 0, 153]);
        let bars = heights(&Waveform::new(levels));
        assert_eq!(bars[0], 25.0 / 255.0);
        assert_eq!(bars[1], 0.4);
        assert_eq!(bars[2..54], [0.0; 52]);
        assert_eq!(bars[54], 0.1);
    }

    #[test]
    fn a_bar_is_played_once_the_progress_reaches_its_left_edge() {
        // One second per unit of the drawing: the edges fall on whole seconds.
        let total = S(496);
        let nearly = |edge: u64| S(edge) - Duration::from_nanos(1);
        assert_eq!(played(S(0), total), 1);
        assert_eq!(played(S(6), total), 1);
        assert_eq!(played(nearly(9), total), 1);
        assert_eq!(played(S(9), total), 2);
        assert_eq!(played(S(17), total), 2);
        assert_eq!(played(S(18), total), 3);
        assert_eq!(played(nearly(54 * 9), total), 54);
        assert_eq!(played(S(54 * 9), total), 55);
        assert_eq!(played(total, total), 55);
        assert_eq!(played(S(0), S(0)), 1);
    }
}
