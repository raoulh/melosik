//! Audio engine and SlimProto session of the player. Nothing here touches a socket: the net
//! crate feeds the session and the stream rings, the binary runs the engine on its own thread.

mod adts;
mod decode;
mod engine;
mod ogg;
mod resample;
mod session;
mod sound;
mod source;
mod status;
mod transition;

pub use engine::{Engine, EngineCommand, EngineConfig, Step};
pub use session::{Action, Dsco, PlayerInfo, Session, StreamEvent};
pub use sound::{beeps, decode_sound};
pub use source::{RingView, StreamConsumer, StreamProducer, stream_ring};
pub use status::EngineStatus;

#[cfg(test)]
mod tests;
