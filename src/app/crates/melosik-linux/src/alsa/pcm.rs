use std::ffi::CStr;
use std::io;

use alsa::device_name::HintIter;
use alsa::pcm::{Access, Format, Frames, HwParams, PCM};
use alsa::{Direction, ValueOr};
use melosik_hal::OutputFormat;
use rustix::io::Errno;

use super::{Pcm, SampleFormat};

pub(super) enum OpenError {
    Unsupported,
    Alsa(alsa::Error),
}

impl From<alsa::Error> for OpenError {
    fn from(e: alsa::Error) -> Self {
        Self::Alsa(e)
    }
}

pub(super) struct Opened {
    pub pcm: PCM,
    pub got: OutputFormat,
    pub format: SampleFormat,
    pub period_frames: usize,
    pub buffer_frames: u64,
}

fn alsa_format(f: SampleFormat) -> Format {
    match f {
        SampleFormat::S32 => Format::S32LE,
        SampleFormat::S24 => Format::S24LE,
        SampleFormat::S24Packed => Format::S243LE,
        SampleFormat::S16 => Format::S16LE,
    }
}

/// Non-blocking open: a device held by another program fails here instead of hanging the
/// audio thread in the kernel. Writes then wait for room with `snd_pcm_wait`.
pub(super) fn open(
    device: &CStr,
    want: OutputFormat,
    buffer_us: u32,
    periods: u32,
) -> Result<Opened, OpenError> {
    let pcm = PCM::open(device, Direction::Playback, true)?;
    let (format, got) = {
        let hw = HwParams::any(&pcm)?;
        hw.set_access(Access::RWInterleaved)?;
        let format = SampleFormat::PREFERRED
            .into_iter()
            .find(|f| hw.test_format(alsa_format(*f)).is_ok())
            .ok_or(OpenError::Unsupported)?;
        hw.set_format(alsa_format(format))?;
        hw.set_channels_near(u32::from(want.channels))?;
        hw.set_rate_near(want.rate, ValueOr::Nearest)?;
        // Periods before buffer time, the order of squeezelite's alsa_open (output_alsa.c).
        hw.set_periods_near(periods, ValueOr::Nearest)?;
        hw.set_buffer_time_near(buffer_us, ValueOr::Nearest)?;
        pcm.hw_params(&hw)?;
        // Installing the parameters narrows them to the single configuration in use.
        let channels = u16::try_from(hw.get_channels()?).map_err(|_| OpenError::Unsupported)?;
        let rate = hw.get_rate()?;
        (format, OutputFormat { rate, channels })
    };
    let (buffer, period) = pcm.get_params()?;
    // Playback starts once the buffer is full, as squeezelite holds its output until two
    // buffers are queued (`start_frames` in alsa_open): the first period cannot underrun.
    // Audio shorter than the buffer stays queued until more comes; `close` drops it.
    {
        let sw = pcm.sw_params_current()?;
        sw.set_start_threshold(Frames::try_from(buffer).unwrap_or(Frames::MAX))?;
        sw.set_avail_min(Frames::try_from(period).unwrap_or(Frames::MAX))?;
        pcm.sw_params(&sw)?;
    }
    Ok(Opened {
        pcm,
        got,
        format,
        period_frames: usize::try_from(period).unwrap_or(1).max(1),
        buffer_frames: buffer,
    })
}

impl Pcm for PCM {
    fn writei(&mut self, bytes: &[u8]) -> Result<usize, i32> {
        self.io_bytes().writei(bytes).map_err(|e| e.errno())
    }

    fn prepare(&mut self) -> Result<(), i32> {
        PCM::prepare(self).map_err(|e| e.errno())
    }

    fn resume(&mut self) -> Result<(), i32> {
        PCM::resume(self).map_err(|e| e.errno())
    }

    fn drop_pending(&mut self) -> Result<(), i32> {
        PCM::drop(self).map_err(|e| e.errno())
    }

    fn wait(&mut self, timeout_ms: u32) -> Result<(), i32> {
        match PCM::wait(self, Some(timeout_ms)) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Errno::TIMEDOUT.raw_os_error()),
            Err(e) => Err(e.errno()),
        }
    }
}

/// A PCM the ALSA configuration advertises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlsaPcm {
    pub name: String,
    pub description: Option<String>,
}

/// Playback PCMs with a hint in the ALSA configuration, for the output choice.
pub fn list_alsa_outputs() -> io::Result<Vec<AlsaPcm>> {
    let hints = HintIter::new_str(None, "pcm").map_err(io::Error::other)?;
    Ok(hints
        .filter(|h| h.direction != Some(Direction::Capture))
        .filter_map(|h| {
            Some(AlsaPcm {
                name: h.name?,
                description: h.desc,
            })
        })
        .collect())
}
