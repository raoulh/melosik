use std::time::{Duration, Instant};

// Payload types are placeholders: their owner fills them.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamStart;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain;
#[derive(Clone, Debug, PartialEq)]
pub struct EqSettings;
#[derive(Clone, Debug, PartialEq)]
pub struct LocalSound;

/// io thread → audio thread.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerCommand {
    Stream(StreamStart),
    Pause,
    Unpause { at: Option<Instant> },
    Stop,
    Flush,
    Skip(Duration),
    Volume(Gain),
    SetEq(EqSettings),
    PlayLocal(LocalSound),
    StopLocal,
}

/// audio thread → io thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerEvent {
    StreamStarted,
    TrackStarted,
    DecoderReady,
    OutputUnderrun,
    StreamStarved,
    LocalSoundEnded,
    OutputError(String),
}
