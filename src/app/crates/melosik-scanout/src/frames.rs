//! How often frames reach the display and how long they take, measured where they are drawn.
//!
//! The UI thread only stores three numbers per frame in a queue allocated beforehand; every
//! calculation is left to the thread that reads them, so that measuring does not slow down what
//! is measured.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::sync::atomic::{
    AtomicU32, AtomicU64, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};
use std::time::{Duration, Instant};

/// A frame that starts later than this after the previous one is not part of a motion.
pub const MOTION_GAP: Duration = Duration::from_millis(100);

/// Fewer frames than this in motion give no meaningful rate.
pub const MIN_RUN: u32 = 5;

/// Frames kept until they are read. A power of two, so that a wrapped counter still falls on
/// the right slot.
pub const CAPACITY: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Since the recorder was made.
    pub start: Duration,
    pub draw: Duration,
    /// Handing the frame to the display, most of it spent waiting for the previous one to be
    /// on the screen.
    pub wait: Duration,
}

#[derive(Default)]
struct Slot {
    start_us: AtomicU64,
    draw_us: AtomicU32,
    wait_us: AtomicU32,
}

/// A bounded queue between one thread that draws and one that reads. More than one of either
/// would mix up the frames.
pub struct Recorder {
    origin: Instant,
    slots: Box<[Slot]>,
    written: AtomicUsize,
    read: AtomicUsize,
    missed: AtomicU32,
}

static RECORDER: OnceLock<Recorder> = OnceLock::new();

/// Starts recording, for as long as the process runs.
pub fn enable() -> &'static Recorder {
    RECORDER.get_or_init(|| Recorder::new(Instant::now()))
}

impl Recorder {
    pub fn new(origin: Instant) -> Self {
        Self {
            origin,
            slots: (0..CAPACITY).map(|_| Slot::default()).collect(),
            written: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
            missed: AtomicU32::new(0),
        }
    }

    /// Never waits: once the queue is full, frames are only counted as missed.
    pub fn record(&self, frame: Frame) {
        let written = self.written.load(Relaxed);
        if written.wrapping_sub(self.read.load(Acquire)) >= self.slots.len() {
            self.missed.fetch_add(1, Relaxed);
            return;
        }
        let slot = &self.slots[written % self.slots.len()];
        let start = u64::try_from(frame.start.as_micros()).unwrap_or(u64::MAX);
        slot.start_us.store(start, Relaxed);
        slot.draw_us.store(micros(frame.draw), Relaxed);
        slot.wait_us.store(micros(frame.wait), Relaxed);
        self.written.store(written.wrapping_add(1), Release);
    }

    /// Moves what was recorded since the last call into `tally`.
    pub fn drain(&self, tally: &mut Tally) {
        let mut read = self.read.load(Relaxed);
        let written = self.written.load(Acquire);
        while read != written {
            let slot = &self.slots[read % self.slots.len()];
            tally.add(Frame {
                start: Duration::from_micros(slot.start_us.load(Relaxed)),
                draw: Duration::from_micros(slot.draw_us.load(Relaxed).into()),
                wait: Duration::from_micros(slot.wait_us.load(Relaxed).into()),
            });
            read = read.wrapping_add(1);
        }
        self.read.store(read, Release);
        tally.missed += self.missed.swap(0, Relaxed);
    }
}

fn micros(time: Duration) -> u32 {
    u32::try_from(time.as_micros()).unwrap_or(u32::MAX)
}

/// Times one frame for the recorder, or does nothing when recording is off. A frame dropped
/// before [`Self::shown`] never reached the display and is not counted.
#[must_use]
pub struct FrameTimer(Option<Timing>);

struct Timing {
    recorder: &'static Recorder,
    start: Instant,
    drawn: Instant,
}

impl FrameTimer {
    pub fn start() -> Self {
        Self(RECORDER.get().map(|recorder| {
            let start = Instant::now();
            Timing {
                recorder,
                start,
                drawn: start,
            }
        }))
    }

    pub fn drawn(&mut self) {
        if let Some(timing) = &mut self.0 {
            timing.drawn = Instant::now();
        }
    }

    pub fn shown(self) {
        if let Some(timing) = self.0 {
            timing.recorder.record(Frame {
                start: timing.start.duration_since(timing.recorder.origin),
                draw: timing.drawn.duration_since(timing.start),
                wait: timing.drawn.elapsed(),
            });
        }
    }
}

/// The figures of one interval.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub frames: u32,
    /// Shown, but not recorded: the queue was full.
    pub missed: u32,
    /// Frames of the runs.
    pub moving: u32,
    pub runs: u32,
    /// Over all the runs, weighted by their length; `None` without a run.
    pub fps: Option<f64>,
    /// Of the slowest run.
    pub min_fps: Option<f64>,
    /// 95th percentile, nearest rank, to a tenth of a millisecond as `draw_max_ms`.
    pub draw_p95_ms: Option<f64>,
    pub draw_max_ms: Option<f64>,
    pub wait_mean_ms: Option<f64>,
}

#[derive(Clone, Copy, Default)]
struct Run {
    frames: u32,
    time: Duration,
}

impl Run {
    fn fps(self) -> Option<f64> {
        (!self.time.is_zero()).then(|| f64::from(self.frames) / self.time.as_secs_f64())
    }
}

/// Adds up the frames of an interval. Its memory does not grow with the number of frames.
///
/// A run is a series of at least [`MIN_RUN`] frames, each starting less than [`MOTION_GAP`]
/// after the previous one; the frame before the first of them is not in motion. A run that is
/// going on when the interval ends is cut there, and each part has to be long enough by itself.
#[derive(Default)]
pub struct Tally {
    last_start: Option<Duration>,
    run: Run,
    runs: u32,
    moving: Run,
    min_fps: Option<f64>,
    frames: u32,
    missed: u32,
    /// Frames per drawing time, in tenths of a millisecond.
    draws: BTreeMap<u32, u32>,
    wait: Duration,
}

impl Tally {
    pub fn add(&mut self, frame: Frame) {
        let gap = self
            .last_start
            .replace(frame.start)
            .map(|last| frame.start.saturating_sub(last));
        match gap {
            Some(gap) if gap < MOTION_GAP => {
                self.run.frames += 1;
                self.run.time += gap;
            }
            _ => self.end_run(),
        }
        self.frames += 1;
        self.wait += frame.wait;
        let tenths = micros(frame.draw).saturating_add(50) / 100;
        *self.draws.entry(tenths).or_default() += 1;
    }

    fn end_run(&mut self) {
        let run = std::mem::take(&mut self.run);
        if run.frames < MIN_RUN {
            return;
        }
        self.runs += 1;
        self.moving.frames += run.frames;
        self.moving.time += run.time;
        let slowest = self.min_fps.into_iter().chain(run.fps());
        self.min_fps = slowest.reduce(f64::min);
    }

    /// Ends the interval and starts the next one.
    pub fn take(&mut self) -> Summary {
        self.end_run();
        let done = std::mem::take(self);
        self.last_start = done.last_start;
        let wait_mean = done.wait.checked_div(done.frames);
        Summary {
            frames: done.frames,
            missed: done.missed,
            moving: done.moving.frames,
            runs: done.runs,
            fps: done.moving.fps(),
            min_fps: done.min_fps,
            draw_p95_ms: done.percentile(95).map(tenths_to_ms),
            draw_max_ms: done.draws.keys().next_back().copied().map(tenths_to_ms),
            wait_mean_ms: wait_mean.map(|wait| wait.as_secs_f64() * 1000.0),
        }
    }

    fn percentile(&self, percent: u64) -> Option<u32> {
        let rank = (u64::from(self.frames) * percent).div_ceil(100);
        let mut below = 0;
        self.draws.iter().find_map(|(&tenths, &frames)| {
            below += u64::from(frames);
            (below >= rank).then_some(tenths)
        })
    }
}

fn tenths_to_ms(tenths: u32) -> f64 {
    f64::from(tenths) / 10.0
}

#[cfg(test)]
mod tests;
