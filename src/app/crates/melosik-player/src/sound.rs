use std::io::Write;
use std::sync::Arc;

use melosik_core::{PcmParams, StreamFormat};
use melosik_hal::OutputFormat;

use crate::decode::{Decoder, Progress, Shared};
use crate::source::stream_ring;

/// Decodes a whole sound file held in memory (FLAC, WAV, AIFF or MP3), keeping at most
/// `max_samples` interleaved samples. Meant for the blocking pool, never the audio thread.
pub fn decode_sound(
    bytes: &[u8],
    max_samples: usize,
) -> Result<(OutputFormat, Arc<[i32]>), String> {
    let format = match bytes.get(..4) {
        Some(b"fLaC") => StreamFormat::Flac,
        Some(b"RIFF" | b"FORM") => StreamFormat::Pcm(PcmParams::default()),
        _ => StreamFormat::Mp3,
    };
    let (mut p, c) = stream_ring(bytes.len() + 1);
    p.write_all(bytes).map_err(|e| e.to_string())?;
    drop(p);
    let src = Shared::new(c);
    let mut dec = Decoder::open(format, &src)?.ok_or("sound file not recognised")?;
    let mut samples = Vec::new();
    let mut chunk = Vec::new();
    while samples.len() < max_samples {
        match dec.decode(&mut chunk)? {
            Progress::Samples => samples.extend_from_slice(&chunk),
            Progress::Wait | Progress::End => break,
        }
    }
    let format = dec.format();
    let ch = usize::from(format.channels).max(1);
    samples.truncate(max_samples.min(samples.len()) / ch * ch);
    if samples.is_empty() {
        return Err("sound file holds no audio".into());
    }
    Ok((format, samples.into()))
}
