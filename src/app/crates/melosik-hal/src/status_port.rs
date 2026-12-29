use std::io;
use std::pin::Pin;

use futures_core::Stream;

pub type ChunkStream = Pin<Box<dyn Stream<Item = io::Result<Vec<u8>>> + Send>>;

/// A port that is only listened to: nothing here can write to the device.
pub trait StatusPort: Send {
    /// The bytes as they come, cut anywhere. Ends when the device goes away.
    fn chunks(self: Box<Self>) -> ChunkStream;
}
