//! Audio engine and SlimProto session of the player. Nothing here touches a socket: the net
//! crate feeds the session and the stream rings, the binary runs the engine on its own thread.

mod adts;
mod contained;
mod decode;
mod engine;
mod equalizer;
mod flac;
mod headers;
mod levels;
mod ogg;
mod resample;
mod session;
mod sound;
mod source;
mod status;
mod timeline;
mod transition;

pub use engine::{Engine, EngineCommand, EngineConfig, Step};
pub use equalizer::{EqConfig, EqFilter, EqKind, EqLimiter};
pub use levels::{LevelsError, track_levels};
pub use session::{Action, Dsco, PlayerInfo, Session, StreamEvent, volume_percent};
pub use sound::{beeps, convert_sound, decode_sound, sound_rate};
pub use source::{RingView, StreamConsumer, StreamProducer, stream_ring};
pub use status::EngineStatus;

#[cfg(test)]
mod tests;
