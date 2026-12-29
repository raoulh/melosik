use std::sync::Arc;
use std::time::{Duration, Instant};

/// Container or codec of a stream, as the server announces it in `strm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamFormat {
    Flac,
    Mp3,
    /// AAC in an MP4 container or as ADTS frames: the server uses one letter for both.
    Aac,
    /// ALAC in an MP4 container.
    Alac,
    /// Vorbis in Ogg.
    Vorbis,
    /// Opus in Ogg.
    Opus,
    /// WAV or AIFF when the stream starts with their header, raw samples otherwise.
    Pcm(PcmParams),
}

/// Raw PCM layout; `None` where the server sent `?`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PcmParams {
    pub bits: Option<u8>,
    pub rate: Option<u32>,
    pub channels: Option<u8>,
    pub big_endian: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StreamStart {
    pub format: StreamFormat,
    /// Start the output once the buffer is loaded; `false` waits for `Unpause`.
    pub autostart: bool,
    /// Bytes to buffer before decoding starts.
    pub threshold: usize,
    /// Replay gain of this track, 16.16 fixed point; 0 means unity, as in squeezelite.
    pub replay_gain: u32,
    pub transition: Transition,
    /// Length of the transition; 0 means none.
    pub transition_secs: u8,
}

/// Transition the server asks for at the edges of a stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transition {
    #[default]
    None,
    /// Mixed into the end of the stream before it.
    Crossfade,
    FadeIn,
    /// At the end of the stream, which an endless one never reaches.
    FadeOut,
    /// Each over half the length.
    FadeInOut,
}

/// Linear gain per channel, 16.16 fixed point as in `audg`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gain {
    pub left: u32,
    pub right: u32,
}

impl Gain {
    pub const UNITY: Self = Self {
        left: 0x1_0000,
        right: 0x1_0000,
    };
}

#[derive(Clone, Debug, PartialEq)]
pub struct EqSettings;
/// A sound held in memory, looped from start to end until `StopLocal`, at its own gain:
/// the alarm. The stream, if any, waits under it.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalSound {
    pub rate: u32,
    pub channels: u16,
    /// Interleaved, full scale like decoded streams.
    pub samples: Arc<[i32]>,
    /// Applied in software, with the device mixer at unity.
    pub gain: Gain,
    /// From silence to `gain`.
    pub ramp: Duration,
}

/// io thread → audio thread. Streams travel with their byte ring, outside this enum.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerCommand {
    Pause,
    /// Silence for this long, then play on: a member of a sync group that runs ahead waits.
    PauseFor(Duration),
    /// `at` is when the first frame must be heard; only a player of a group is given one.
    Unpause {
        at: Option<Instant>,
    },
    Stop,
    /// As `Stop`, but the server of the stream is not told that it ended: LMS takes it for a
    /// failed stream and starts the next track.
    Discard,
    Flush,
    /// Drops this much of the track: a member of a sync group that runs behind catches up.
    Skip(Duration),
    Volume(Gain),
    SetEq(EqSettings),
    PlayLocal(LocalSound),
    /// New gain of the local sound, which goes on from where it is; ignored when none plays.
    LocalVolume(Gain),
    StopLocal,
}

/// audio thread → io thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerEvent {
    /// The threshold is buffered and the decoder recognised the stream.
    DecoderReady,
    /// The first frame of a stream reached the output.
    TrackStarted,
    /// The decoder consumed the whole stream.
    DecodeComplete,
    DecodeError(String),
    /// The device ran out of samples and recovered (an xrun).
    OutputUnderrun,
    /// Output drained after the last stream ended: the end of playback.
    PlaybackEnded,
    /// Output drained while the stream is still open: the network is late.
    StreamStarved,
    LocalSoundEnded,
    /// The output does not take the format of the track, which is dropped.
    OutputRefused(String),
    /// The device is missing or stopped taking audio: what was to be played is kept.
    OutputLost(String),
    /// The device lost takes audio again.
    OutputBack,
}
