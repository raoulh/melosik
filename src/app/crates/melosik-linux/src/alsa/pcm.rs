use std::ffi::CStr;
use std::io;
use std::time::Duration;

use alsa::device_name::HintIter;
use alsa::pcm::{Access, Format, HwParams, PCM};
use alsa::{Direction, Output, ValueOr};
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

/// libasound writes several lines to stderr at each failed open, and a missing card is tried
/// again for as long as it is away. The lines of this thread go to a memory buffer instead,
/// which only ever grows: each call starts a new one and frees the last.
pub(super) fn hush() {
    let _ = Output::local_error_handler();
}

/// Only `EINVAL` says that the device does not take the format. Any other error comes from the
/// device itself, which may have gone since the open.
fn first_taken(
    mut test: impl FnMut(SampleFormat) -> alsa::Result<()>,
) -> Result<SampleFormat, OpenError> {
    for format in SampleFormat::PREFERRED {
        match test(format) {
            Ok(()) => return Ok(format),
            Err(e) if e.errno() == Errno::INVAL.raw_os_error() => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(OpenError::Unsupported)
}

/// Opens and closes the device, without setting it up.
pub(super) fn probe(device: &CStr) -> Result<(), alsa::Error> {
    hush();
    PCM::open(device, Direction::Playback, true).map(drop)
}

/// Non-blocking open: a device held by another program fails here instead of hanging the
/// audio thread in the kernel. Writes then wait for room with `snd_pcm_wait`.
pub(super) fn open(
    device: &CStr,
    want: OutputFormat,
    buffer_us: u32,
    periods: u32,
) -> Result<Opened, OpenError> {
    hush();
    let pcm = PCM::open(device, Direction::Playback, true)?;
    let (format, got) = {
        let hw = HwParams::any(&pcm)?;
        hw.set_access(Access::RWInterleaved)?;
        let format = first_taken(|f| hw.test_format(alsa_format(f)))?;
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
    // No sw_params: as in squeezelite, the stream starts on the first frame written.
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

    fn nap(&mut self, d: Duration) {
        std::thread::sleep(d);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(errno: Errno) -> alsa::Result<()> {
        let f = "snd_pcm_hw_params_test_format";
        Err(alsa::Error::new(f, errno.raw_os_error()))
    }

    #[test]
    fn a_format_the_device_refuses_gives_way_to_the_next() {
        let taken = first_taken(|f| match f {
            SampleFormat::S16 => Ok(()),
            _ => refused(Errno::INVAL),
        });
        assert!(matches!(taken, Ok(SampleFormat::S16)));
        let none = first_taken(|_| refused(Errno::INVAL));
        assert!(matches!(none, Err(OpenError::Unsupported)));
    }

    #[test]
    fn a_device_gone_during_the_test_is_not_a_format_it_refuses() {
        let mut tests = 0;
        let gone = first_taken(|_| {
            tests += 1;
            refused(Errno::NODEV)
        });
        let Err(OpenError::Alsa(e)) = gone else {
            panic!("the format is said to be refused");
        };
        assert_eq!(e.errno(), Errno::NODEV.raw_os_error());
        assert_eq!(tests, 1);
    }
}
