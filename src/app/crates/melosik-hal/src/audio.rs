use melosik_core::Gain;

// Placeholders: filled by the audio engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputFormat;
#[derive(Debug)]
pub struct AudioError;

pub trait AudioOutput: Send {
    /// Returns the negotiated format.
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError>;
    /// Interleaved frames; blocks until there is room.
    fn write(&mut self, frames: &[i32]) -> Result<usize, AudioError>;
    fn delay_frames(&mut self) -> Result<u64, AudioError>;
    /// `false`: the output has no mixer.
    fn set_hw_volume(&mut self, gain: Gain) -> Result<bool, AudioError>;
    fn close(&mut self);
}
