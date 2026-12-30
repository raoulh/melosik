use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use melosik_core::Gain;

use crate::audio::{AudioError, AudioOutput, OutputFormat};

/// What a [`MemoryOutput`] received, shared with the test that reads it.
#[derive(Debug, Default)]
pub struct Recorded {
    pub format: Option<OutputFormat>,
    pub samples: Vec<i32>,
    pub opens: usize,
    pub closes: usize,
    /// Pending xruns, handed out by `take_xruns`.
    pub xruns: u32,
    /// Every gain given to `set_hw_volume`.
    pub volumes: Vec<Gain>,
    /// Calls to `set_hw_volume` still to fail.
    pub failing_volumes: usize,
    /// A volume failed: no other is tried up to the next open or `retry_hw_volume`.
    pub volume_failed: bool,
    /// Writes still to fail, settable while the engine owns the output.
    pub failing_writes: usize,
    /// Opens still to fail, as when the device is unplugged.
    pub failing_opens: usize,
    /// The device has never been there: `present` says so and every open fails.
    pub absent: bool,
    /// Format `open` reports instead of the one asked for.
    pub negotiate: Option<OutputFormat>,
    /// Formats the next opens report, one each, before `negotiate`.
    pub offers: VecDeque<OutputFormat>,
    /// Every format asked of `open`, refused ones included.
    pub asked: Vec<OutputFormat>,
    /// Frames `delay_frames` reports as still to be played.
    pub delay: u64,
    /// Frames written since the output was made, still counted once `samples` is drained.
    pub written: u64,
    /// Frames heard, for a test that plays the output on its own clock: `delay_frames` then
    /// reports the frames written past it, in place of `delay`.
    pub heard: Option<u64>,
    /// `delay_frames` fails, as ALSA's does around an xrun.
    pub delay_fails: bool,
}

/// Unpaced output that keeps every sample, for tests.
#[derive(Clone, Debug, Default)]
pub struct MemoryOutput {
    rec: Arc<Mutex<Recorded>>,
    /// Rates accepted by `open`; empty accepts any.
    pub rates: Vec<u32>,
    pub hw_volume: bool,
    /// Fails every write, to test device errors.
    pub fail_writes: bool,
    /// Frames a write takes at most, breaking the write contract.
    pub max_frames: Option<usize>,
}

impl MemoryOutput {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with<T>(&self, f: impl FnOnce(&mut Recorded) -> T) -> T {
        f(&mut self.rec.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn samples(&self) -> Vec<i32> {
        self.with(|r| r.samples.clone())
    }
}

impl AudioOutput for MemoryOutput {
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError> {
        let gone = self.with(|r| {
            r.asked.push(wanted);
            let gone = r.absent || r.failing_opens > 0;
            r.failing_opens = r.failing_opens.saturating_sub(1);
            gone
        });
        if gone {
            return Err(AudioError::Device("open failed".into()));
        }
        if !self.rates.is_empty() && !self.rates.contains(&wanted.rate) {
            return Err(AudioError::Unsupported(wanted));
        }
        Ok(self.with(|r| {
            let got = r.offers.pop_front().or(r.negotiate).unwrap_or(wanted);
            r.format = Some(got);
            r.opens += 1;
            r.volume_failed = false;
            got
        }))
    }

    fn write(&mut self, samples: &[i32]) -> Result<usize, AudioError> {
        self.with(|r| {
            if self.fail_writes || r.failing_writes > 0 {
                r.failing_writes = r.failing_writes.saturating_sub(1);
                return Err(AudioError::Device("write failed".into()));
            }
            let channels = r.format.map(|f| f.channels).ok_or(AudioError::NotOpen)?;
            let ch = usize::from(channels.max(1));
            if !samples.len().is_multiple_of(ch) {
                return Err(AudioError::PartialFrame {
                    samples: samples.len(),
                    channels,
                });
            }
            let frames = self
                .max_frames
                .map_or(samples.len() / ch, |m| m.min(samples.len() / ch));
            r.samples.extend_from_slice(&samples[..frames * ch]);
            r.written += frames as u64;
            Ok(frames)
        })
    }

    fn delay_frames(&mut self) -> Result<u64, AudioError> {
        self.with(|r| {
            if r.delay_fails {
                return Err(AudioError::Device("delay".into()));
            }
            Ok(r.heard.map_or(r.delay, |h| r.written.saturating_sub(h)))
        })
    }

    fn set_hw_volume(&mut self, gain: Gain) -> Result<bool, AudioError> {
        self.with(|r| {
            r.volumes.push(gain);
            if r.volume_failed {
                return Ok(false);
            }
            if r.failing_volumes > 0 {
                r.failing_volumes -= 1;
                r.volume_failed = true;
                return Err(AudioError::Device("volume failed".into()));
            }
            Ok(self.hw_volume)
        })
    }

    fn retry_hw_volume(&mut self) {
        self.with(|r| r.volume_failed = false);
    }

    fn take_xruns(&mut self) -> u32 {
        self.with(|r| std::mem::take(&mut r.xruns))
    }

    fn close(&mut self) {
        self.with(|r| {
            r.format = None;
            r.closes += 1;
        });
    }

    fn present(&mut self) -> bool {
        !self.with(|r| r.absent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_writes_and_checks_rates() {
        let mut out = MemoryOutput {
            rates: vec![44_100],
            ..MemoryOutput::new()
        };
        let probe = out.clone();
        let fmt = OutputFormat {
            rate: 48_000,
            channels: 2,
        };
        assert_eq!(out.open(fmt), Err(AudioError::Unsupported(fmt)));
        assert_eq!(out.write(&[1, 2]), Err(AudioError::NotOpen));
        let fmt = OutputFormat {
            rate: 44_100,
            channels: 2,
        };
        assert_eq!(out.open(fmt), Ok(fmt));
        assert_eq!(out.write(&[1, 2, 3, 4]), Ok(2));
        assert_eq!(
            out.write(&[5, 6, 7]),
            Err(AudioError::PartialFrame {
                samples: 3,
                channels: 2
            })
        );
        assert_eq!(out.delay_frames(), Ok(0));
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        out.close();
        assert_eq!(probe.samples(), vec![1, 2, 3, 4]);
        assert_eq!(probe.with(|r| (r.opens, r.closes)), (1, 1));
        probe.with(|r| {
            r.samples.clear();
            r.heard = Some(1);
        });
        assert_eq!(out.delay_frames(), Ok(1), "written past the frames heard");
        probe.with(|r| r.heard = Some(5));
        assert_eq!(out.delay_frames(), Ok(0));
        out.fail_writes = true;
        assert!(matches!(out.write(&[0]), Err(AudioError::Device(_))));
        let other = OutputFormat {
            rate: 48_000,
            channels: 1,
        };
        let mut odd = MemoryOutput {
            max_frames: Some(1),
            ..MemoryOutput::new()
        };
        odd.with(|r| r.negotiate = Some(other));
        odd.with(|r| r.offers.push_back(fmt));
        assert_eq!(odd.open(other), Ok(fmt), "an offer goes first");
        assert_eq!(odd.open(fmt), Ok(other));
        assert_eq!(odd.with(|r| r.asked.clone()), vec![other, fmt]);
        assert_eq!(odd.write(&[7, 8, 9]), Ok(1));
        assert_eq!(odd.samples(), vec![7]);
        odd.with(|r| r.failing_opens = 1);
        assert!(matches!(odd.open(fmt), Err(AudioError::Device(_))));
        assert_eq!(odd.with(|r| (r.opens, r.asked.len())), (2, 3));
        assert_eq!(odd.open(fmt), Ok(other), "the device is back");
        odd.with(|r| r.xruns = 3);
        assert_eq!((odd.take_xruns(), odd.take_xruns()), (3, 0));
        odd.with(|r| r.failing_writes = 1);
        assert!(odd.write(&[1]).is_err());
        assert_eq!(odd.write(&[1]), Ok(1));
        assert_eq!(odd.set_hw_volume(Gain::UNITY), Ok(false));
        assert_eq!(odd.with(|r| r.volumes.clone()), vec![Gain::UNITY]);
        let mut boxed: Box<dyn AudioOutput> = Box::new(MemoryOutput::new());
        assert_eq!(boxed.open(fmt), Ok(fmt));
        assert_eq!(boxed.write(&[5, 6]), Ok(1));
        assert_eq!(boxed.delay_frames(), Ok(0));
        assert_eq!(boxed.set_hw_volume(Gain::UNITY), Ok(false));
        assert_eq!(boxed.take_xruns(), 0);
        boxed.close();
        assert_eq!(AudioError::NotOpen.to_string(), "output not open");
    }

    #[test]
    fn a_volume_that_failed_is_tried_again_only_after_an_open_or_when_asked() {
        let mut out = MemoryOutput::new();
        out.hw_volume = true;
        let probe = out.clone();
        let mut out: Box<dyn AudioOutput> = Box::new(out);
        probe.with(|r| r.failing_volumes = 2);
        assert!(out.set_hw_volume(Gain::UNITY).is_err());
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        out.retry_hw_volume();
        assert!(out.set_hw_volume(Gain::UNITY).is_err());
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        let fmt = OutputFormat {
            rate: 44_100,
            channels: 2,
        };
        assert_eq!(out.open(fmt), Ok(fmt));
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(true));
    }
}
