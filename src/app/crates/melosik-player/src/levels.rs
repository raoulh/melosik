use std::io::{self, Read};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use melosik_core::Waveform;
use thiserror::Error;

use crate::decode::{Decoder, Progress, Shared};
use crate::headers::Headers;
use crate::source::StreamConsumer;

/// Least gap allowed between the duration announced and the one decoded.
const TOLERANCE_S: u64 = 2;
/// The same gap for long tracks, as a part of the duration.
const TOLERANCE_PART: u64 = 50;

#[derive(Debug, Error)]
pub enum LevelsError {
    /// The bytes stopped coming: another try may work.
    #[error("track not read: {0}")]
    Read(io::Error),
    /// The file itself: another try gives the same.
    #[error("{0}")]
    Refused(String),
}

/// Levels of a track file read from `src`, whose reads wait for bytes. An error of `src` is
/// told apart from a file that cannot be used.
pub fn track_levels(
    src: impl Read + Send + 'static,
    duration: Duration,
) -> Result<Waveform, LevelsError> {
    let (src, read_error) = Watched::new(src);
    let mut header_error = None;
    let levels = decoded(src, duration, &mut header_error);
    // Whatever a decoder made of it, a failed read is the cause of what follows.
    if let Some(e) = taken(&read_error) {
        return Err(LevelsError::Read(e));
    }
    if let Some(e) = header_error.as_ref().and_then(taken) {
        return Err(LevelsError::Refused(e.to_string()));
    }
    levels.map_err(LevelsError::Refused)
}

fn decoded(
    src: impl Read + Send + 'static,
    duration: Duration,
    header_error: &mut Option<Slot>,
) -> Result<Waveform, String> {
    let (format, headers) = Headers::open(src).map_err(|e| e.to_string())?;
    let (headers, slot) = Watched::new(headers);
    *header_error = Some(slot);
    let src = Shared::new(StreamConsumer::pulled(headers));
    let mut decoder = Decoder::open(format, &src)?.ok_or("track not recognised")?;
    let format = decoder.format();
    let mut levels = Levels::new(format.rate, format.channels, duration)?;
    let mut samples = Vec::new();
    while let Progress::Samples = decoder.decode(&mut samples)? {
        levels.feed(&samples)?;
    }
    levels.finish()
}

type Slot = Arc<Mutex<Option<io::Error>>>;

fn taken(slot: &Slot) -> Option<io::Error> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// Keeps the first error of a reader: symphonia takes some of them for the end of the file.
struct Watched<R> {
    src: R,
    error: Slot,
}

impl<R> Watched<R> {
    fn new(src: R) -> (Self, Slot) {
        let error = Slot::default();
        let slot = Arc::clone(&error);
        (Self { src, error }, slot)
    }
}

impl<R: Read> Read for Watched<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut error = self.error.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(e) = &*error {
            return Err(e.kind().into());
        }
        self.src.read(buf).map_err(|e| {
            let kind = e.kind();
            if kind != io::ErrorKind::Interrupted {
                *error = Some(e);
            }
            kind.into()
        })
    }
}

/// Loudness of a track in [`Waveform::LEVELS`] slices of its duration.
pub(crate) struct Levels {
    /// Sum of the squares of each slice, and how many samples it has.
    slices: [(u64, u64); Waveform::LEVELS],
    channels: usize,
    frames: u64,
    /// Frames of the whole track, from its announced duration.
    total: u64,
    tolerance: u64,
}

impl Levels {
    pub fn new(rate: u32, channels: u16, duration: Duration) -> Result<Self, String> {
        let total = u64::try_from(duration.as_millis() * u128::from(rate) / 1000)
            .ok()
            .filter(|total| total.checked_mul(Waveform::LEVELS as u64).is_some())
            .ok_or("track too long")?;
        if total == 0 || channels == 0 {
            return Err("track without a duration or a channel".into());
        }
        Ok(Self {
            slices: [(0, 0); Waveform::LEVELS],
            channels: usize::from(channels),
            frames: 0,
            total,
            tolerance: (u64::from(rate) * TOLERANCE_S).max(total / TOLERANCE_PART),
        })
    }

    /// Takes the next interleaved samples; an error as soon as the track is too long.
    pub fn feed(&mut self, mut samples: &[i32]) -> Result<(), String> {
        const LEVELS: u64 = Waveform::LEVELS as u64;
        while !samples.is_empty() {
            let slice = (self.frames.saturating_mul(LEVELS) / self.total).min(LEVELS - 1);
            // First frame of the next slice. The last slice also takes what runs past the end.
            let next = ((slice + 1) * self.total).div_ceil(LEVELS);
            let left = if slice == LEVELS - 1 {
                usize::MAX
            } else {
                usize::try_from(next - self.frames).unwrap_or(usize::MAX)
            };
            let len = left.saturating_mul(self.channels).min(samples.len());
            let (run, rest) = samples.split_at(len);
            // 20 bits a sample: a slice of 2^24 samples at full scale fits in the sum.
            let sum = run
                .iter()
                .map(|s| u64::from((s >> 12).unsigned_abs()).pow(2))
                .sum::<u64>();
            let (squares, count) = &mut self.slices[slice as usize];
            *squares = squares.saturating_add(sum);
            *count += len as u64;
            self.frames += (len / self.channels) as u64;
            samples = rest;
        }
        if self.frames > self.total + self.tolerance {
            return Err(self.mismatch("more than"));
        }
        Ok(())
    }

    pub fn finish(&self) -> Result<Waveform, String> {
        if self.frames + self.tolerance < self.total {
            return Err(self.mismatch("only"));
        }
        let rms = self.slices.map(|(sum, count)| {
            if count == 0 {
                0.0
            } else {
                (sum as f64 / count as f64).sqrt()
            }
        });
        let loudest = rms.iter().copied().fold(0.0, f64::max);
        Ok(Waveform::new(rms.map(|v| {
            if loudest > 0.0 {
                (v / loudest * 255.0).round() as u8
            } else {
                0
            }
        })))
    }

    fn mismatch(&self, how: &str) -> String {
        format!(
            "{how} {} frames decoded where {} were announced",
            self.frames, self.total
        )
    }
}
