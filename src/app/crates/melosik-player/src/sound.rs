use std::f64::consts::TAU;
use std::io::{self, Read, Write};
use std::sync::Arc;

use melosik_core::{PcmParams, StreamFormat};
use melosik_hal::OutputFormat;

use crate::decode::{Decoder, Progress, Shared};
use crate::engine::{EngineConfig, target_rate};
use crate::resample::Resampler;
use crate::source::stream_ring;

/// Decodes a whole sound file (FLAC, WAV, AIFF or MP3) of `len` bytes read from `src`,
/// keeping at most `max_samples` interleaved samples. Meant for the blocking pool, never the
/// audio thread.
pub fn decode_sound(
    mut src: impl Read,
    len: usize,
    max_samples: usize,
) -> Result<(OutputFormat, Arc<[i32]>), String> {
    let text = |e: io::Error| e.to_string();
    let mut head = Vec::with_capacity(4);
    (&mut src).take(4).read_to_end(&mut head).map_err(text)?;
    let format = match head.get(..4) {
        Some(b"fLaC") => StreamFormat::Flac,
        Some(b"RIFF" | b"FORM") => StreamFormat::Pcm(PcmParams::default()),
        _ => StreamFormat::Mp3,
    };
    let len = len.max(head.len());
    let (mut p, c) = stream_ring(len + 1);
    p.write_all(&head).map_err(text)?;
    let rest = u64::try_from(len - head.len()).unwrap_or(u64::MAX);
    io::copy(&mut src.take(rest), &mut *p).map_err(text)?;
    drop(p);
    let src = Shared::new(c);
    let mut dec = Decoder::open(format, &src)?.ok_or("sound file not recognised")?;
    // Sized once: growing it would hold two copies at the peak. A header that lies only
    // costs that copy.
    let ch = usize::from(dec.format().channels).max(1);
    let mut samples = Vec::with_capacity(room(dec.frames(), ch, max_samples));
    let mut chunk = Vec::new();
    while samples.len() < max_samples {
        match dec.decode(&mut chunk)? {
            Progress::Samples => {
                let room = max_samples - samples.len();
                samples.extend_from_slice(&chunk[..chunk.len().min(room)]);
            }
            Progress::Wait | Progress::End => break,
        }
    }
    let format = dec.format();
    samples.truncate(samples.len() / ch * ch);
    if samples.is_empty() {
        return Err("sound file holds no audio".into());
    }
    Ok((format, samples.into()))
}

/// Samples to reserve: what the header announces, capped at `max_samples`.
pub(crate) fn room(frames: Option<u64>, channels: usize, max_samples: usize) -> usize {
    frames
        .and_then(|f| usize::try_from(f).ok())
        .map_or(max_samples, |f| f.saturating_mul(channels))
        .min(max_samples)
}

/// The rate a sound at `rate` Hz is played at: the one a track at that rate is converted to.
pub fn sound_rate(rates: &[u32], resample: bool, rate: u32) -> u32 {
    let cfg = EngineConfig {
        rates: rates.to_vec(),
        resample,
        ..EngineConfig::default()
    };
    target_rate(&cfg, rate)
}

/// Converts a whole sound from `from` to `to` Hz with the filter the tracks go through, to at
/// most `max_samples` at `to`: the input is cut first, so going up in rate does not grow the
/// sound past its bound. Meant for the blocking pool, never the audio thread.
pub fn convert_sound(
    from: u32,
    to: u32,
    channels: u16,
    samples: &[i32],
    max_samples: usize,
) -> Result<Vec<i32>, String> {
    let chunk = EngineConfig::default().chunk_frames;
    let ch = usize::from(channels);
    let mut s = Resampler::new(from, to, ch, chunk)?;
    // `finish` gives round(keep · to / from) frames, never more than `max_samples` holds.
    let frames = (max_samples / ch.max(1)) as u128;
    let keep = frames * u128::from(from) / u128::from(to.max(1));
    let keep = usize::try_from(keep)
        .unwrap_or(usize::MAX)
        .saturating_mul(ch);
    let input = &samples[..samples.len().min(keep)];
    let mut out = Vec::with_capacity(s.bound(input.len()));
    s.push(input, &mut out)?;
    s.finish(&mut out)?;
    Ok(out)
}

/// Two short 880 Hz beeps then a pause, one second looped: needs no file, so it plays even
/// when the data partition or the configured sound is lost.
pub fn beeps(format: OutputFormat) -> Arc<[i32]> {
    const BEEP: f64 = 0.15;
    const FADE: f64 = 0.005;
    let rate = f64::from(format.rate.max(1));
    let at = |t: f64| -> i32 {
        let within = |start: f64| {
            let x = t - start;
            (0.0..BEEP)
                .contains(&x)
                .then(|| (x / FADE).min((BEEP - x) / FADE).min(1.0))
        };
        let Some(envelope) = within(0.0).or_else(|| within(0.25)) else {
            return 0;
        };
        // Half of full scale, at most 2^30: the cast cannot truncate.
        #[allow(clippy::cast_possible_truncation)]
        let v = (envelope * 0.5 * f64::from(1u32 << 31) * (TAU * 880.0 * t).sin()) as i32;
        v
    };
    let ch = usize::from(format.channels.max(1));
    (0..format.rate.max(1))
        .flat_map(|i| std::iter::repeat_n(at(f64::from(i) / rate), ch))
        .collect()
}
