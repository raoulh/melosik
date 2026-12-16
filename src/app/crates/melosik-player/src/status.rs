use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

/// Engine figures read by the session for STAT, and by the watchdog.
#[derive(Debug, Default)]
pub struct EngineStatus {
    pub elapsed_ms: AtomicU32,
    pub stream_size: AtomicU32,
    pub stream_fill: AtomicU32,
    pub output_size: AtomicU32,
    pub output_fill: AtomicU32,
    /// Written by the stream task, not by the engine.
    pub bytes_received: AtomicU64,
    /// Output xruns the device recovered from.
    pub underruns: AtomicU32,
    /// Times the stream ran dry while playing.
    pub starvations: AtomicU32,
    /// Set when a player event was dropped on a full queue; the session clears it and sends a
    /// STAT so that LMS resyncs.
    pub events_lost: AtomicBool,
    pub events_dropped: AtomicU32,
    /// A server stream is playing, or would be without the alarm sound over it.
    pub stream_playing: AtomicBool,
    /// `stream_playing`, at a volume above zero.
    pub stream_audible: AtomicBool,
    /// Stops and pauses the server commanded while its stream played. A stream that ends or
    /// starves first is not counted: LMS also sends a stop after the last track.
    pub server_stops: AtomicU32,
    /// Bumped on every engine loop: the watchdog checks that it moves.
    pub beats: AtomicU64,
}

impl EngineStatus {
    pub fn get(v: &AtomicU32) -> u32 {
        v.load(Relaxed)
    }
}
