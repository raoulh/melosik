use std::sync::OnceLock;
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64, Ordering::Acquire, Ordering::Relaxed, Ordering::Release,
};
use std::time::Instant;

/// Engine figures read by the session for STAT, and by the watchdog.
#[derive(Debug, Default)]
pub struct EngineStatus {
    /// Last elapsed update, in one word so that a STAT never pairs the position of one update
    /// with the time of another: the position in ms in the high half; in the low half, the time
    /// the clock starts moving it on from, which may be ahead of now, as a `stamp`, or zero
    /// when the clock must not move the position on.
    elapsed: AtomicU64,
    /// Position the clock may move elapsed on to: the end of the track audio already in the
    /// output. Read apart from `elapsed`: a value from the next update only moves this bound
    /// by a chunk, and the position never goes below the update it is paired with.
    elapsed_limit: AtomicU32,
    origin: OnceLock<Instant>,
    pub stream_size: AtomicU32,
    pub stream_fill: AtomicU32,
    /// No byte is left to receive: the stream was sent whole, or there is none.
    pub stream_received: AtomicBool,
    /// The server ended the current stream itself, where a stream that broke or fell silent
    /// was cut. A server that stops in the middle of a track closes it the same way. Written
    /// by the stream task, not by the engine.
    pub stream_whole: AtomicBool,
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
    /// `stream_playing`, at a volume above zero and with an output to play on.
    pub stream_audible: AtomicBool,
    /// The output device failed and has not taken audio since.
    pub output_missing: AtomicBool,
    /// A server stream asked to play waits for the missing output.
    pub output_held: AtomicBool,
    /// Times playback was asked while the output was already known to be missing.
    pub asked_missing: AtomicU32,
    /// Stops and pauses the server commanded while its stream played. A stream that ends or
    /// starves first is not counted: LMS also sends a stop after the last track.
    pub server_stops: AtomicU32,
    /// Streams handed to the engine: tells a new one from what is left of the one before.
    pub streams: AtomicU32,
    /// Bumped on every engine loop: the watchdog checks that it moves.
    pub beats: AtomicU64,
}

impl EngineStatus {
    pub fn get(v: &AtomicU32) -> u32 {
        v.load(Relaxed)
    }

    /// Last elapsed update, without moving it on with the clock.
    pub fn elapsed_ms(&self) -> u32 {
        (self.elapsed.load(Relaxed) >> 32) as u32
    }

    /// Elapsed moved on to `now` while track audio is heard, as squeezelite does: the engine
    /// updates it once per chunk written, so it would otherwise lag by up to a chunk. It
    /// stops at the end of what the output holds, so that a stalled engine or a stuck write
    /// does not run it on and then send it back.
    pub fn elapsed_now(&self, now: Instant) -> u32 {
        // Acquire pairs with the Release store: the limit read below is at least the one
        // stored with this update, never one older than its position.
        let v = self.elapsed.load(Acquire);
        let (ms, at) = ((v >> 32) as u32, v as u32);
        let Some(origin) = self.origin.get().filter(|_| at != 0) else {
            return ms;
        };
        let since = (stamp(*origin, now).wrapping_sub(at) as i32).max(0) as u32;
        ms.saturating_add(since)
            .min(self.elapsed_limit.load(Relaxed))
            .max(ms)
    }

    /// Sets the origin of the stamps from the time of the first update, before it is marked:
    /// an origin taken from a held update would lie ahead of the next ones, and stamp them all
    /// alike.
    pub(crate) fn start_clock(&self, now: Instant) {
        self.origin.get_or_init(|| now);
    }

    /// `running`: the time the clock starts moving `ms` on from, which may be ahead of now,
    /// and the position it may move it on to, when track audio is being heard.
    pub(crate) fn mark_elapsed(&self, ms: u32, running: Option<(Instant, u32)>) {
        let at = running.map_or(0, |(t, limit)| {
            self.elapsed_limit.store(limit, Relaxed);
            // Zero means stopped: the one ms in 2^32 that wraps onto it is taken as the next.
            stamp(*self.origin.get_or_init(|| t), t).max(1)
        });
        self.elapsed
            .store((u64::from(ms) << 32) | u64::from(at), Release);
    }
}

/// Ms after `origin`, plus one so that the first update, taken at `origin`, is not zero.
/// Wraps after 49 days, which differences of a few seconds read through.
fn stamp(origin: Instant, t: Instant) -> u32 {
    (t.saturating_duration_since(origin).as_millis() as u32).wrapping_add(1)
}
