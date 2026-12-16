//! Synthetic signals with known content, in the layout of the bench library tracks
//! (`src/container/bench/make-library.sh`) so a test can compare a capture with its source.

use crate::pcm::{Capture, Width};

/// A stereo capture with `mono` on both channels.
pub fn stereo(rate: u32, mono: &[i32]) -> Capture {
    Capture {
        rate,
        channels: 2,
        samples: mono.iter().flat_map(|s| [*s, *s]).collect(),
    }
}

/// `frames` samples of a sine of `hz`, peak `amp` (S32 scale).
pub fn sine(rate: u32, hz: f64, frames: usize, amp: i32) -> Vec<i32> {
    (0..frames)
        .map(|n| {
            let phase = std::f64::consts::TAU * hz * n as f64 / f64::from(rate);
            (phase.sin() * f64::from(amp)).round() as i32
        })
        .collect()
}

/// A click track: a `burst` frames long sine of `hz` at the start of every `period` frames,
/// silence between, `frames` in all.
pub fn clicks(
    rate: u32,
    frames: usize,
    period: usize,
    burst: usize,
    hz: f64,
    amp: i32,
) -> Vec<i32> {
    let tone = sine(rate, hz, burst, amp);
    (0..frames)
        .map(|n| {
            if n % period.max(1) < burst {
                tone[n % period.max(1)]
            } else {
                0
            }
        })
        .collect()
}

/// The click track of the bench library: a 3 ms 2 kHz burst every 500 ms, at half scale.
pub fn bench_clicks(rate: u32, seconds: u32) -> Vec<i32> {
    let per_ms = |ms: u32| (u64::from(rate) * u64::from(ms) / 1000) as usize;
    clicks(
        rate,
        per_ms(seconds * 1000),
        per_ms(500),
        per_ms(3),
        2000.0,
        i32::MAX / 2,
    )
}

/// The bytes of a PCM WAV file holding `cap`, rescaled from S32 to `width`.
pub fn wav(cap: &Capture, width: Width) -> Vec<u8> {
    let (bytes, tag) = match width {
        Width::S16 => (2u32, 16u16),
        Width::S32 => (4u32, 32u16),
    };
    let data = u32::try_from(cap.samples.len()).unwrap_or(0) * bytes;
    let align = u32::from(cap.channels) * bytes;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&cap.channels.to_le_bytes());
    out.extend_from_slice(&cap.rate.to_le_bytes());
    out.extend_from_slice(&(cap.rate * align).to_le_bytes());
    out.extend_from_slice(&(align as u16).to_le_bytes());
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in &cap.samples {
        match width {
            Width::S16 => out.extend_from_slice(&((s >> 16) as i16).to_le_bytes()),
            Width::S32 => out.extend_from_slice(&s.to_le_bytes()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::{markers, parse_wav};

    #[test]
    fn a_sine_has_the_requested_frequency() {
        let s = sine(44100, 441.0, 44100, 1000);
        let rising = s.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
        assert_eq!(rising, 440);
        assert_eq!(s.iter().copied().max(), Some(1000));
    }

    #[test]
    fn the_bench_clicks_are_500_ms_apart_and_3_ms_long() {
        let c = bench_clicks(44100, 3);
        assert_eq!(c.len(), 3 * 44100);
        let at = markers(&c, 1000, 1000);
        assert_eq!(at, [1, 22051, 44101, 66151, 88201, 110251]);
        let loud = c.iter().filter(|s| **s != 0).count();
        assert!((6 * 120..=6 * 132).contains(&loud), "{loud}");
    }

    #[test]
    fn a_wav_reads_back_at_both_widths() {
        let cap = stereo(48000, &[0, 65536 * 3, -65536 * 5]);
        let s32 = parse_wav(&wav(&cap, Width::S32)).unwrap();
        assert_eq!(
            (s32.rate, s32.channels, &s32.samples),
            (48000, 2, &cap.samples)
        );
        let s16 = parse_wav(&wav(&cap, Width::S16)).unwrap();
        assert_eq!(s16.samples, cap.samples);
    }
}
