use melosik_core::Gain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputFormat {
    pub rate: u32,
    pub channels: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    #[error("output not open")]
    NotOpen,
    #[error("format {0:?} not supported by the output")]
    Unsupported(OutputFormat),
    #[error("audio device: {0}")]
    Device(String),
    #[error("{samples} samples is not a whole number of {channels}-channel frames")]
    PartialFrame { samples: usize, channels: u16 },
}

/// Samples are interleaved `i32` at full scale: a 16-bit source is shifted left by 16.
pub trait AudioOutput: Send {
    /// Returns the negotiated format.
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError>;
    /// Interleaved samples, a whole number of frames; blocks until there is room. Writes
    /// every frame or returns an error: the return value is always `samples.len() / channels`.
    fn write(&mut self, samples: &[i32]) -> Result<usize, AudioError>;
    /// Frames written but not heard yet. An `Err` means claim nothing heard: elapsed
    /// counts no frame as heard.
    fn delay_frames(&mut self) -> Result<u64, AudioError>;
    /// `false`: the output has no mixer and the gain is applied in software. Also called
    /// while the output is closed: the answer must still say whether the device has a mixer,
    /// and the gain is given again after every `open`. A mixer that failed is left alone after
    /// its error, with `false` too, up to the next `open` or [`Self::retry_hw_volume`].
    fn set_hw_volume(&mut self, gain: Gain) -> Result<bool, AudioError>;
    /// A mixer that failed is tried again by the next `set_hw_volume`, whose `false` then
    /// only means that there is none.
    fn retry_hw_volume(&mut self) {}
    fn close(&mut self);
    /// Xruns recovered since the last call.
    fn take_xruns(&mut self) -> u32;
    /// `false` as long as the device has never been there: every `open` fails until then.
    fn present(&mut self) -> bool {
        true
    }
}

impl<O: AudioOutput + ?Sized> AudioOutput for Box<O> {
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError> {
        (**self).open(wanted)
    }
    fn write(&mut self, samples: &[i32]) -> Result<usize, AudioError> {
        (**self).write(samples)
    }
    fn delay_frames(&mut self) -> Result<u64, AudioError> {
        (**self).delay_frames()
    }
    fn set_hw_volume(&mut self, gain: Gain) -> Result<bool, AudioError> {
        (**self).set_hw_volume(gain)
    }
    fn retry_hw_volume(&mut self) {
        (**self).retry_hw_volume()
    }
    fn take_xruns(&mut self) -> u32 {
        (**self).take_xruns()
    }
    fn close(&mut self) {
        (**self).close()
    }
    fn present(&mut self) -> bool {
        (**self).present()
    }
}
