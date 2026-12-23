//! Waveform of the track being played, computed from a second download of its file. LMS gives
//! none. The levels go to the screen and to a cache on disk, so that a track is computed once.
//! What it costs and when it waits: docs/software/ui.md, "Waveform levels".

use std::collections::VecDeque;
use std::io::{self, Read};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use melosik_core::{Track, Waveform, WaveformKey};
use melosik_lms::TransportError;
use melosik_net::{Chunks, Download, Kept, WaveformCache};
use melosik_player::{EngineStatus, LevelsError, track_levels};
use tokio::sync::{Notify, watch};

/// The lowest priority there is, below the covers: nobody waits for a waveform.
const NICE: i32 = 19;

/// Encoded bytes between the download and the decoder. With what the HTTP client holds they
/// stay under the 128 KiB that the bound of `track_levels` leaves to the network.
const PIPE: usize = 64 << 10;

#[derive(Clone, Copy)]
pub(crate) struct Timing {
    /// From the start of a track to its analysis: a track skipped at once costs nothing.
    pub(crate) delay: Duration,
    /// Between two looks at a closed gate.
    pub(crate) poll: Duration,
}

const TIMING: Timing = Timing {
    delay: Duration::from_secs(5),
    poll: Duration::from_millis(500),
};

/// False while the analysis has to wait. Called often, from the analysis thread.
pub type Gate = Box<dyn Fn() -> bool + Send + Sync>;
pub type Deliver = Box<dyn Fn(WaveformKey, Waveform) + Send + Sync>;

/// The id of the alarm ringing, empty until the alarm runs.
pub type Ringing = Arc<OnceLock<watch::Receiver<Option<String>>>>;

/// Open while the player's stream is calm and no alarm rings.
pub fn gate(status: Arc<EngineStatus>, ringing: Ringing) -> Gate {
    Box::new(move || {
        let quiet = ringing.get().is_none_or(|id| id.borrow().is_none());
        quiet && stream_calm(&status)
    })
}

/// False while the player's stream is late: the analysis shares the core and the network with
/// it. Only reads atomics, the audio thread waits for nothing.
fn stream_calm(status: &EngineStatus) -> bool {
    let (fill, size) = (
        u64::from(EngineStatus::get(&status.stream_fill)),
        u64::from(EngineStatus::get(&status.stream_size)),
    );
    status.stream_received.load(Relaxed) || fill * 2 >= size
}

/// A track whose file LMS can send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub key: WaveformKey,
    /// Its LMS id, unique on one server until a rescan.
    pub track: i64,
}

impl Source {
    /// None for a radio, a remote track, one without a length, and a track of a cue sheet, whose
    /// URL ends in `#<start>-<end>`: LMS would send the file of the whole album. A `#` of the
    /// file's own name is escaped.
    pub fn of(track: &Track) -> Option<Self> {
        let id = track.id.filter(|id| *id > 0)?;
        let file = |url: &str| url.starts_with("file:") && !url.contains('#');
        track.url.as_deref().filter(|url| file(url))?;
        let key = WaveformKey::of(track)?;
        Some(Self { key, track: id })
    }
}

/// The thread's owner: dropping it stops the analysis and waits for its thread.
pub struct WaveformThread {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Clone)]
pub struct Waveforms {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    /// Wakes the worker when it has something else to do.
    work: Condvar,
    /// Wakes the decoder when bytes arrive. Apart from `work`, or each chunk would wake a
    /// worker that waits for the gate.
    bytes: Condvar,
    /// Wakes the download on the io thread.
    fetch: Notify,
    gate: Gate,
    deliver: Deliver,
    timing: Timing,
}

#[derive(Default)]
struct State {
    job: Option<Job>,
    /// Changes with the job: work done for another one is dropped.
    turn: u64,
    pipe: Pipe,
    closed: bool,
}

struct Job {
    source: Source,
    /// None while the player is stopped on this track.
    started: Option<Instant>,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The cache was not read yet.
    New,
    /// Absent from the cache.
    Waiting,
    Running,
    /// Delivered, or given up.
    Done,
}

#[derive(Default)]
struct Pipe {
    /// The path the io thread has to download.
    asked: Option<String>,
    ring: VecDeque<u8>,
    end: Option<End>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum End {
    Whole,
    /// LMS has no file for this track.
    Missing,
    Broken(String),
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Quit,
    Look(WaveformKey),
    Analyse(WaveformKey),
    Pause(Duration),
    Idle,
}

impl State {
    fn step(&self, now: Instant, timing: Timing, gate: &Gate) -> Step {
        if self.closed {
            return Step::Quit;
        }
        let Some(job) = &self.job else {
            return Step::Idle;
        };
        match (job.phase, job.started) {
            (Phase::New, _) => Step::Look(job.source.key.clone()),
            (Phase::Waiting, Some(started)) => {
                let left = (started + timing.delay).saturating_duration_since(now);
                if !left.is_zero() {
                    Step::Pause(left)
                } else if !gate() {
                    Step::Pause(timing.poll)
                } else {
                    Step::Analyse(job.source.key.clone())
                }
            }
            _ => Step::Idle,
        }
    }

    /// The job, unless it changed since `turn`.
    fn job(&mut self, turn: u64) -> Option<&mut Job> {
        self.job.as_mut().filter(|_| self.turn == turn)
    }

    fn change(&mut self, job: Option<Job>) {
        self.job = job;
        self.turn += 1;
        self.pipe = Pipe::default();
    }
}

impl WaveformThread {
    pub fn spawn(cache: WaveformCache, gate: Gate, deliver: Deliver) -> io::Result<Self> {
        Self::with_timing(cache, gate, deliver, TIMING)
    }

    pub(crate) fn with_timing(
        cache: WaveformCache,
        gate: Gate,
        deliver: Deliver,
        timing: Timing,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            work: Condvar::new(),
            bytes: Condvar::new(),
            fetch: Notify::new(),
            gate,
            deliver,
            timing,
        });
        let worker = std::thread::Builder::new()
            .name("melosik-waves".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    if let Err(e) = melosik_linux::system::set_nice(NICE) {
                        tracing::warn!("waveform thread: nice {NICE}: {e}");
                    }
                    run(&shared, &cache);
                }
            })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    pub fn handle(&self) -> Waveforms {
        Waveforms {
            shared: self.shared.clone(),
        }
    }
}

impl Drop for WaveformThread {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.closed = true;
        state.change(None);
        drop(state);
        self.shared.wake();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Waveforms {
    /// The track the player is on, None without one or without a file. A change drops the
    /// analysis of the previous one, download included. `playing` is false on a stopped player.
    pub fn current(&self, source: Option<Source>, playing: bool) {
        self.current_at(source, playing, Instant::now());
    }

    fn current_at(&self, source: Option<Source>, playing: bool, now: Instant) {
        let mut state = self.shared.lock();
        if state.closed {
            return;
        }
        match (&mut state.job, source) {
            (None, None) => return,
            (Some(job), Some(source)) if job.source == source => {
                let started = playing.then(|| job.started.unwrap_or(now));
                if job.started == started {
                    return;
                }
                job.started = started;
            }
            (_, source) => state.change(source.map(|source| Job {
                source,
                started: playing.then_some(now),
                phase: Phase::New,
            })),
        }
        drop(state);
        self.shared.wake();
    }

    #[cfg(test)]
    pub(crate) fn has_track(&self) -> bool {
        self.shared.lock().job.is_some()
    }

    /// Downloads what the analysis asks for, until its thread is gone.
    pub async fn serve<D: Download>(&self, transport: &D) {
        while let Some((turn, path)) = self.asked().await {
            // Also when this future is dropped with its session: the decoder would wait for
            // these bytes for ever.
            let mut end = Ending {
                shared: &self.shared,
                turn,
                end: End::Broken("the session with LMS ended".into()),
            };
            tokio::select! {
                () = self.changed(turn) => {}
                got = self.fill(transport, turn, &path) => end.end = got,
            }
        }
    }

    async fn asked(&self) -> Option<(u64, String)> {
        loop {
            let wake = self.shared.fetch.notified();
            {
                let mut state = self.shared.lock();
                if state.closed {
                    return None;
                }
                if let Some(path) = state.pipe.asked.take() {
                    return Some((state.turn, path));
                }
            }
            wake.await;
        }
    }

    async fn changed(&self, turn: u64) {
        loop {
            let wake = self.shared.fetch.notified();
            if self.shared.lock().turn != turn {
                return;
            }
            wake.await;
        }
    }

    async fn fill<D: Download>(&self, transport: &D, turn: u64, path: &str) -> End {
        let mut body = match transport.download(path).await {
            Ok(body) => body,
            Err(TransportError::Status(404)) => return End::Missing,
            Err(e) => return End::Broken(e.to_string()),
        };
        loop {
            // Before the next chunk is taken from the socket: nothing is read ahead of the ring.
            self.room(turn).await;
            match body.chunk().await {
                Ok(Some(chunk)) => {
                    let mut left = chunk.as_ref();
                    while !left.is_empty() {
                        self.room(turn).await;
                        left = &left[self.shared.push(turn, left)..];
                    }
                }
                Ok(None) => return End::Whole,
                Err(e) => return End::Broken(e.to_string()),
            }
        }
    }

    /// Until the ring is half empty: less often than at each read of the decoder.
    async fn room(&self, turn: u64) {
        loop {
            let wake = self.shared.fetch.notified();
            {
                let state = self.shared.lock();
                if state.turn == turn && state.pipe.ring.len() <= PIPE / 2 {
                    return;
                }
            }
            wake.await;
        }
    }
}

struct Ending<'a> {
    shared: &'a Shared,
    turn: u64,
    end: End,
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        if state.turn == self.turn {
            state.pipe.end = Some(self.end.clone());
            self.shared.bytes.notify_one();
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wake(&self) {
        self.work.notify_one();
        self.bytes.notify_one();
        self.fetch.notify_waiters();
    }

    /// The bytes taken: what the ring has room for.
    fn push(&self, turn: u64, bytes: &[u8]) -> usize {
        let mut state = self.lock();
        if state.turn != turn {
            return bytes.len();
        }
        let ring = &mut state.pipe.ring;
        let taken = bytes.len().min(PIPE - ring.len());
        ring.extend(&bytes[..taken]);
        self.bytes.notify_one();
        taken
    }

    /// Waits for the next thing to do. An analysis is asked to the io thread on the way.
    fn next(&self) -> (u64, Step) {
        let mut state = self.lock();
        loop {
            match state.step(Instant::now(), self.timing, &self.gate) {
                Step::Idle => {
                    state = self
                        .work
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                Step::Pause(time) => {
                    let waited = self.work.wait_timeout(state, time);
                    state = waited.unwrap_or_else(PoisonError::into_inner).0;
                }
                step => {
                    if let (Step::Analyse(_), Some(job)) = (&step, &mut state.job) {
                        job.phase = Phase::Running;
                        let path = format!("/music/{}/download", job.source.track);
                        state.pipe = Pipe {
                            asked: Some(path),
                            ring: VecDeque::with_capacity(PIPE),
                            end: None,
                        };
                        self.fetch.notify_waiters();
                    }
                    return (state.turn, step);
                }
            }
        }
    }

    /// Ends the job of `turn`, None when it is no longer the current one: its levels are not
    /// delivered, and an analysis that was cut must not be stored. Delivered under the lock, so
    /// that a change of track comes before or after, never in between.
    fn finish(&self, turn: u64, kept: Option<&Kept>) -> Option<()> {
        let mut state = self.lock();
        let job = state.job(turn)?;
        job.phase = Phase::Done;
        if let Some(Kept::Levels(levels)) = kept {
            (self.deliver)(job.source.key.clone(), levels.clone());
        }
        // The decoder may give up before the end of the file: its download stops too.
        state.turn += 1;
        state.pipe = Pipe::default();
        drop(state);
        self.fetch.notify_waiters();
        Some(())
    }
}

fn run(shared: &Arc<Shared>, cache: &WaveformCache) {
    cache.clean();
    loop {
        match shared.next() {
            (_, Step::Quit) => return,
            (turn, Step::Look(key)) => match cache.get(&key) {
                Some(kept) => {
                    shared.finish(turn, Some(&kept));
                }
                None => {
                    if let Some(job) = shared.lock().job(turn) {
                        job.phase = Phase::Waiting;
                    }
                }
            },
            (turn, Step::Analyse(key)) => {
                let begun = Instant::now();
                let kept = analyse(shared, turn, key.duration);
                if shared.finish(turn, kept.as_ref()).is_none() {
                    tracing::debug!(url = key.url, "waveform: track changed, analysis dropped");
                    continue;
                }
                if let Some(kept) = kept {
                    let levels = matches!(kept, Kept::Levels(_));
                    tracing::info!(url = key.url, levels, took = ?begun.elapsed(), "waveform");
                    cache.put(&key, &kept);
                }
            }
            (_, Step::Pause(_) | Step::Idle) => {}
        }
    }
}

/// None when another try may give the levels.
fn analyse(shared: &Arc<Shared>, turn: u64, duration: Duration) -> Option<Kept> {
    let reader = PipeReader {
        shared: shared.clone(),
        turn,
    };
    let result = panic::catch_unwind(AssertUnwindSafe(|| track_levels(reader, duration)));
    let missing = shared.lock().pipe.end == Some(End::Missing);
    match result {
        Ok(Ok(levels)) => return Some(Kept::Levels(levels)),
        Ok(Err(e)) => {
            tracing::info!("waveform: {e}");
            if matches!(e, LevelsError::Read(_)) && !missing {
                return None;
            }
        }
        Err(_) => tracing::error!("waveform: the analysis panicked, track given up"),
    }
    Some(Kept::Never)
}

/// The bytes of the download, for the decoder. Each read waits for the gate too: this is where
/// an analysis pauses and where it is cut.
struct PipeReader {
    shared: Arc<Shared>,
    turn: u64,
}

impl Read for PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let shared = &self.shared;
        let mut state = shared.lock();
        loop {
            if state.turn != self.turn {
                return Err(io::Error::other("track changed"));
            }
            match &state.pipe.end {
                Some(End::Missing) => return Err(io::Error::other("no such file on LMS")),
                Some(End::Broken(e)) => return Err(io::Error::other(e.clone())),
                Some(End::Whole) | None => {}
            }
            if !(shared.gate)() {
                let waited = shared.work.wait_timeout(state, shared.timing.poll);
                state = waited.unwrap_or_else(PoisonError::into_inner).0;
                continue;
            }
            let before = state.pipe.ring.len();
            if before > 0 {
                let read = state.pipe.ring.read(buf)?;
                if before > PIPE / 2 && before - read <= PIPE / 2 {
                    shared.fetch.notify_waiters();
                }
                return Ok(read);
            }
            if state.pipe.end.is_some() {
                return Ok(0);
            }
            state = shared
                .bytes
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[cfg(test)]
mod tests;
