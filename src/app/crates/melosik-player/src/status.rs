use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Engine figures read by the session for STAT, and by the watchdog.
#[derive(Debug, Default)]
pub struct EngineStatus {
    pub elapsed_ms: AtomicU32,
    /// When `elapsed_ms` was last taken from stream audio written out, in µs after `origin`,
    /// plus one; zero while no stream audio is being written.
    pub elapsed_at: AtomicU64,
    pub origin: OnceLock<Instant>,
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

    /// `elapsed_ms` moved on to `now` while stream audio plays, as squeezelite does: the
    /// engine updates it once per chunk written, so it would otherwise lag by up to a chunk.
    pub fn elapsed_now(&self, now: Instant) -> u32 {
        let ms = Self::get(&self.elapsed_ms);
        let at = self.elapsed_at.load(Relaxed);
        let Some(origin) = self.origin.get().filter(|_| at != 0) else {
            return ms;
        };
        let since = now.saturating_duration_since(*origin + Duration::from_micros(at - 1));
        ms.saturating_add(u32::try_from(since.as_millis()).unwrap_or(u32::MAX))
    }

    pub(crate) fn mark_elapsed(&self, ms: u32, at: Option<Instant>) {
        self.elapsed_ms.store(ms, Relaxed);
        let at = at.map_or(0, |t| {
            let origin = *self.origin.get_or_init(|| t);
            u64::try_from(t.saturating_duration_since(origin).as_micros())
                .unwrap_or(u64::MAX - 1)
                + 1
        });
        self.elapsed_at.store(at, Relaxed);
    }
}
