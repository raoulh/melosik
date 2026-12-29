use std::f64::consts::{PI, TAU};

/// Sound shaping of the speaker, applied to all that is played, the alarm sound included.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EqConfig {
    /// Second-order sections, in cascade.
    pub filters: Vec<EqFilter>,
    pub preamp_db: f64,
    pub limiter: Option<EqLimiter>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqFilter {
    pub kind: EqKind,
    pub freq_hz: f64,
    pub q: f64,
    /// Used by the peaking and shelf types only.
    pub gain_db: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EqKind {
    Lowpass,
    Highpass,
    Peaking,
    Lowshelf,
    Highshelf,
    Notch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqLimiter {
    /// dBFS, at most 0.
    pub threshold_db: f64,
    /// Time constant of the way back to unity gain.
    pub release_ms: u32,
}

const FULL_SCALE: f64 = 2_147_483_648.0;

/// Far below the last bit of a sample. A state left to decay in silence would end in
/// denormal numbers, which some CPUs compute many times slower.
const INAUDIBLE: f64 = 1e-30;

/// Computed in `f64`: with the poles of a section at 60 Hz this close to the unit circle, `f32`
/// raises the noise floor above that of a 24-bit track.
pub(crate) struct Equalizer {
    cfg: EqConfig,
    preamp: f64,
    channels: usize,
    sections: Vec<Section>,
    limiter: Limiter,
    work: Vec<f64>,
}

struct Section {
    /// `[b0, b1, b2, a1, a2]`, a0 = 1.
    c: [f64; 5],
    /// One pair per channel.
    state: Vec<[f64; 2]>,
}

struct Limiter {
    threshold: f64,
    /// `threshold` in samples, rounded down.
    ceiling: i32,
    /// What is left of the gain reduction from one frame to the next.
    keep: f64,
    gain: f64,
}

impl Equalizer {
    /// `None` when `cfg` changes no sample.
    pub(crate) fn new(cfg: &EqConfig) -> Option<Self> {
        if cfg.filters.is_empty() && cfg.preamp_db == 0.0 && cfg.limiter.is_none() {
            return None;
        }
        Some(Self {
            cfg: cfg.clone(),
            preamp: decibels(cfg.preamp_db),
            channels: 1,
            sections: Vec::new(),
            limiter: Limiter::new(None, 1),
            work: Vec::new(),
        })
    }

    /// The output has been opened: filters for its rate, no sound before the next one.
    /// `frames` is the size of a block, allocated here once.
    pub(crate) fn open(&mut self, rate: u32, channels: u16, frames: usize) {
        self.channels = usize::from(channels.max(1));
        self.limiter = Limiter::new(self.cfg.limiter, rate);
        self.sections.clear();
        for (i, f) in self.cfg.filters.iter().enumerate() {
            match coefficients(f, rate) {
                Some(c) => self.sections.push(Section {
                    c,
                    state: vec![[0.0; 2]; self.channels],
                }),
                None => tracing::warn!(
                    rate,
                    freq_hz = f.freq_hz,
                    "equalizer: filter {i} is not under half the output rate, left out"
                ),
            }
        }
        self.work.clear();
        self.work.reserve(frames * self.channels);
    }

    /// The next sound follows silence, not the last one processed.
    pub(crate) fn restart(&mut self) {
        for s in &mut self.sections {
            s.state.fill([0.0; 2]);
        }
        self.limiter.gain = 1.0;
    }

    /// Whole frames, with the 16.16 gain `replay` applied first: what it raises past full scale
    /// is left to the limiter.
    pub(crate) fn process(&mut self, samples: &mut [i32], replay: i64) {
        let gain = self.preamp * replay as f64 / 65_536.0 / FULL_SCALE;
        self.work.clear();
        self.work
            .extend(samples.iter().map(|&s| f64::from(s) * gain));
        #[cfg(test)]
        crate::tests::faulty::trip_equalizer(samples);
        for s in &mut self.sections {
            s.run(&mut self.work, self.channels);
        }
        self.limiter.run(&mut self.work, self.channels);
        let top = self.limiter.ceiling;
        let bottom = if top == i32::MAX { i32::MIN } else { -top };
        for (s, v) in samples.iter_mut().zip(&self.work) {
            // The cast saturates, and takes a NaN to 0.
            *s = ((v * FULL_SCALE).round() as i32).clamp(bottom, top);
        }
    }
}

impl Section {
    fn run(&mut self, work: &mut [f64], channels: usize) {
        let [b0, b1, b2, a1, a2] = self.c;
        for (ch, state) in self.state.iter_mut().enumerate() {
            let [mut s1, mut s2] = *state;
            for v in work.iter_mut().skip(ch).step_by(channels) {
                let x = *v;
                let y = b0 * x + s1;
                s1 = b1 * x - a1 * y + s2;
                s2 = b2 * x - a2 * y;
                *v = y;
            }
            // A NaN or an infinity would stay for good and mute the player, alarm included.
            *state = [s1, s2].map(|s| {
                if s.is_finite() && s.abs() > INAUDIBLE {
                    s
                } else {
                    0.0
                }
            });
        }
    }
}

impl Limiter {
    fn new(cfg: Option<EqLimiter>, rate: u32) -> Self {
        let Some(l) = cfg else {
            return Self {
                threshold: f64::INFINITY,
                ceiling: i32::MAX,
                keep: 0.0,
                gain: 1.0,
            };
        };
        let threshold = decibels(l.threshold_db);
        Self {
            threshold,
            ceiling: (threshold * FULL_SCALE).floor() as i32,
            keep: (-1000.0 / (f64::from(l.release_ms) * f64::from(rate))).exp(),
            gain: 1.0,
        }
    }

    /// The gain falls at once on the frame that needs it: no look-ahead, so no delay to count
    /// in the elapsed time and the group sync.
    fn run(&mut self, work: &mut [f64], channels: usize) {
        if self.threshold == f64::INFINITY {
            return;
        }
        for frame in work.chunks_mut(channels) {
            let peak = frame.iter().fold(0.0, |p: f64, v| p.max(v.abs()));
            self.gain = 1.0 - (1.0 - self.gain) * self.keep;
            if peak * self.gain > self.threshold {
                self.gain = self.threshold / peak;
            }
            for v in frame {
                *v *= self.gain;
            }
        }
        if 1.0 - self.gain < 1e-12 {
            self.gain = 1.0;
        }
    }
}

fn decibels(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// Audio EQ Cookbook (R. Bristow-Johnson), divided by a0. `None` at or above half the rate,
/// where the formulas give an unstable filter.
pub(crate) fn coefficients(f: &EqFilter, rate: u32) -> Option<[f64; 5]> {
    let w0 = TAU * f.freq_hz / f64::from(rate);
    if !(w0 > 0.0 && w0 < PI) {
        return None;
    }
    let (sin, cos) = w0.sin_cos();
    let alpha = sin / (2.0 * f.q);
    let a = 10f64.powf(f.gain_db / 40.0);
    let slope = 2.0 * a.sqrt() * alpha;
    let (up, down) = (a + 1.0, a - 1.0);
    let ([b0, b1, b2], [a0, a1, a2]) = match f.kind {
        EqKind::Lowpass => (
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        ),
        EqKind::Highpass => (
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        ),
        EqKind::Notch => (
            [1.0, -2.0 * cos, 1.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        ),
        EqKind::Peaking => (
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        ),
        EqKind::Lowshelf => (
            [
                a * (up - down * cos + slope),
                2.0 * a * (down - up * cos),
                a * (up - down * cos - slope),
            ],
            [
                up + down * cos + slope,
                -2.0 * (down + up * cos),
                up + down * cos - slope,
            ],
        ),
        EqKind::Highshelf => (
            [
                a * (up + down * cos + slope),
                -2.0 * a * (down + up * cos),
                a * (up + down * cos - slope),
            ],
            [
                up - down * cos + slope,
                2.0 * (down - up * cos),
                up - down * cos - slope,
            ],
        ),
    };
    let c = [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
    c.iter().all(|v| v.is_finite()).then_some(c)
}

#[cfg(test)]
mod tests;
