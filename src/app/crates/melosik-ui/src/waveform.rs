//! The bars that stand for the levels of a track on Now Playing, and how many are played.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{Waveform, WaveformKey};
use slint::ModelRc;

/// A bar `BAR` wide starts every `PITCH`, in units of the drawing: the ratio of `pl-wave-bar`
/// to `pl-wave-pitch` in the theme, the same at every scale.
const PITCH: usize = 9;
const BAR: usize = 6;

/// The width the bars are drawn in, in whole units of the drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span(usize);

impl Span {
    /// `pitches` is that width over `pl-wave-pitch`, lengths that the scale leaves inexact. There
    /// is always a bar: a window that has no size yet gives a width of 0, or less.
    pub fn of(pitches: f32) -> Self {
        Self((pitches * PITCH as f32 + 0.01).max(BAR as f32) as usize)
    }

    pub fn bars(self) -> usize {
        self.0.saturating_sub(BAR) / PITCH + 1
    }
}

/// The bars last shown, and the width they were made for.
type Drawn = Option<(Span, ModelRc<f32>)>;

/// The bars of one track. The model of a span is built once and never written: showing it again
/// gives the window the one it has, which changes nothing.
#[derive(Clone, Debug)]
pub struct Bars {
    pub key: WaveformKey,
    levels: Rc<Waveform>,
    drawn: Rc<RefCell<Drawn>>,
}

impl Bars {
    pub fn new(key: WaveformKey, waveform: &Waveform) -> Self {
        Self {
            key,
            levels: Rc::new(waveform.clone()),
            drawn: Rc::default(),
        }
    }

    /// From 0, the shortest bar, to 1, the tallest.
    pub fn heights(&self, span: Span) -> ModelRc<f32> {
        let mut drawn = self.drawn.borrow_mut();
        match &*drawn {
            Some((of, model)) if *of == span => model.clone(),
            _ => {
                let model = ModelRc::from(heights(&self.levels, span).as_slice());
                *drawn = Some((span, model.clone()));
                model
            }
        }
    }
}

/// The mean of the levels each bar covers, its gap included so that every level counts once.
fn heights(waveform: &Waveform, span: Span) -> Vec<f32> {
    let levels = waveform.levels();
    let bars = span.bars();
    let start = |bar: usize| bar * PITCH * levels.len() / span.0;
    let height = |bar: usize| {
        let end = if bar + 1 == bars {
            levels.len()
        } else {
            start(bar + 1)
        };
        let covered = &levels[start(bar)..end];
        let sum: u32 = covered.iter().map(|level| u32::from(*level)).sum();
        sum as f32 / (covered.len() as f32 * f32::from(u8::MAX))
    };
    (0..bars).map(height).collect()
}

/// How far a track is played, whatever the number of bars that show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Played {
    pub elapsed: Duration,
    /// Zero when it is not known: no bar is played.
    pub total: Duration,
}

impl Played {
    /// How many bars have their left edge reached. In integers: a float could miss an edge met
    /// exactly.
    pub fn bars(self, span: Span) -> i32 {
        (self.elapsed.as_nanos() * span.0 as u128)
            .checked_div(self.total.as_nanos() * PITCH as u128)
            .map_or(0, |passed| (passed + 1).min(span.bars() as u128) as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: Span = Span(496);
    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn silence_and_full_scale_give_the_shortest_and_the_tallest_bars() {
        assert_eq!(heights(&Waveform::new([0; 256]), SQUARE), [0.0; 55]);
        assert_eq!(heights(&Waveform::new([255; 256]), SQUARE), [1.0; 55]);
    }

    #[test]
    fn a_bar_is_the_mean_of_the_levels_it_covers() {
        let mut levels = [0; 256];
        // The first bar covers levels 0 to 3, the second 4 to 8, the last 250 to 255.
        levels[..9].copy_from_slice(&[10, 20, 30, 40, 0, 0, 255, 255, 0]);
        levels[250..].copy_from_slice(&[0, 0, 0, 0, 0, 153]);
        let bars = heights(&Waveform::new(levels), SQUARE);
        assert_eq!(bars[0], 25.0 / 255.0);
        assert_eq!(bars[1], 0.4);
        assert_eq!(bars[2..54], [0.0; 52]);
        assert_eq!(bars[54], 0.1);
    }

    #[test]
    fn a_bar_is_played_once_the_progress_reaches_its_left_edge() {
        // One second per unit of the drawing: the edges fall on whole seconds.
        let total = S(496);
        let played = |elapsed, total| Played { elapsed, total }.bars(SQUARE);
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
        assert_eq!(played(S(0), S(0)), 0);
    }

    #[test]
    fn the_bars_fill_the_width_they_are_given() {
        let spans = [496, 432, 380, 352].map(Span);
        assert_eq!(spans.map(Span::bars), [55, 48, 42, 39]);
        for span in spans {
            let last = (span.bars() - 1) * PITCH + BAR;
            assert!(last <= span.0 && span.0 < last + PITCH, "{span:?}");
            let bars = heights(&Waveform::new([255; 256]), span);
            assert_eq!(bars, vec![1.0; span.bars()]);
            // The end of the track is heard in the last bar.
            let mut levels = [0; 256];
            levels[255] = 255;
            assert!(heights(&Waveform::new(levels), span)[span.bars() - 1] > 0.0);
            let total = S(span.0 as u64);
            let edge = S(((span.bars() - 1) * PITCH) as u64);
            let played = |elapsed| Played { elapsed, total }.bars(span) as usize;
            assert_eq!(played(edge - Duration::from_nanos(1)), span.bars() - 1);
            assert_eq!(played(edge), span.bars());
            assert_eq!(played(total), span.bars());
        }
    }

    #[test]
    fn a_span_forgives_the_scale_its_rounding() {
        for scale in [480.0 / 720.0, 1.0, 600.0 / 720.0, 1080.0 / 720.0, 1.1_f32] {
            let pitches = |width: f32| (width * scale) / (9.0 * scale);
            assert_eq!(Span::of(pitches(496.0)), Span(496), "{scale}");
            assert_eq!(Span::of(pitches(380.8)), Span(380), "{scale}");
        }
        assert_eq!(Span::of(0.0).bars(), 1);
        let sizeless = Span::of(-3.0);
        assert_eq!(sizeless.bars(), 1);
        assert_eq!(heights(&Waveform::new([255; 256]), sizeless), [1.0]);
    }

    #[test]
    fn the_same_span_gives_the_same_model() {
        let key = WaveformKey {
            url: "a".into(),
            duration: S(160),
        };
        let bars = Bars::new(key, &Waveform::new([255; 256]));
        let square = bars.heights(SQUARE);
        assert!(bars.clone().heights(SQUARE) == square);
        assert!(bars.heights(Span(432)) != square);
    }
}
