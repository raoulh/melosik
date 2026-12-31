use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError};
use std::time::{Duration, Instant};

use melosik_core::{
    Clock, Gain, LocalSound, PlayerCommand, PlayerEvent, StreamStart, SystemClock, Transition,
};
use melosik_hal::{AudioError, AudioOutput, OutputFormat};

use crate::contained::contain;
use crate::decode::{Decoder, Progress, Shared};
use crate::equalizer::{EqConfig, Equalizer};
use crate::resample::Resampler;
use crate::sound::beeps;
use crate::source::{RingView, StreamConsumer};
use crate::status::EngineStatus;
use crate::timeline::Timeline;
use crate::transition::{fade, mix};

/// Least growth of the ring before a stream that could not be recognised is parsed again.
const PROBE_STEP: usize = 2048;
const WAITING: Duration = Duration::from_millis(5);
const IDLE: Duration = Duration::from_millis(500);
/// Between two steps that write nothing. A wait of zero does not block: the thread would hold the
/// core for as long as the queue takes to fill, past what `RLIMIT_RTTIME` allows.
const BUSY: Duration = Duration::from_millis(1);
/// Between two tries of a missing device that nobody waits for.
const REST_RETRY: Duration = Duration::from_secs(30);
/// Between two tries of a hardware volume that refuses 0 dB for the alarm sound.
const MIXER_RETRY: Duration = Duration::from_secs(1);
/// A try that fails after longer is the last one up to the next open: each would silence the
/// alarm sound for about as long, once a second. A shorter cut is better than a ring too weak.
const MIXER_SLOW: Duration = Duration::from_millis(200);
/// Events that must reach the session even late, held while the channel is full.
const HELD_EVENTS: usize = 16;
/// Tried in turn when the output refuses the alarm sound without naming what it takes.
const COMMON_FORMATS: [OutputFormat; 2] = [
    OutputFormat {
        rate: 48_000,
        channels: 2,
    },
    OutputFormat {
        rate: 44_100,
        channels: 2,
    },
];
const MAX_BOUNDARIES: usize = 8;
/// Room kept in the queue for one more decoded packet.
const PACKET: usize = 8192;
/// Packets a step may decode for no sound. They leave the budget of samples whole, and a damaged
/// HE-AAC one costs a decoder: a buffered run of them would hold the thread until it is killed.
const EMPTY_PACKETS: usize = 2;
pub(crate) const UNITY: i64 = 0x1_0000;
/// Bound of the 16.16 product of two gains, as in squeezelite: the result stays below 2^31.
pub(crate) const GAIN_MAX: i64 = 0x7fff_ffff_ffff;
/// Bits the alarm sound's gain has below 16.16. Its rise is long: with a step of whole 16.16
/// units, it would end well before its time. A 32-bit gain still fits in an `i64`.
const LOCAL_FRAC: u32 = 24;

pub enum EngineCommand {
    Player(PlayerCommand),
    Stream(StreamStart, StreamConsumer),
}

#[derive(Clone, Debug)]
pub struct EngineConfig {
    /// Decoded samples kept ahead of the output, in bytes of 32-bit samples.
    pub output_buffer_bytes: usize,
    pub ramp_ms: u32,
    pub chunk_frames: usize,
    /// Audio queued again before the output resumes after the stream starved.
    pub restart_ms: u32,
    /// First wait before reopening an output that failed; it doubles up to 16 times.
    pub reopen_ms: u32,
    /// Margin over the output delay before a format change stops waiting for it to drain.
    pub drain_ms: u32,
    /// Rates the output takes, none meaning any. A track at another rate is converted.
    pub rates: Vec<u32>,
    /// Off, a track at a rate the output refuses is dropped: the server must convert it.
    pub resample: bool,
    /// Idle time after which the output is closed and the device given back.
    pub close_idle: Option<Duration>,
    /// Time between the output and the ear that the output does not know of: what follows it
    /// holds audio of its own. It moves what is told and timed, never what the output is waited
    /// for.
    pub output_delay_ms: u32,
    pub eq: EqConfig,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            output_buffer_bytes: 3445 * 1024,
            ramp_ms: 20,
            chunk_frames: 1024,
            restart_ms: 1000,
            reopen_ms: 200,
            drain_ms: 100,
            rates: Vec::new(),
            resample: true,
            close_idle: None,
            output_delay_ms: 0,
            eq: EqConfig::default(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wrote(usize),
    Idle(Duration),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Out {
    Waiting,
    Playing,
    Paused,
}

/// How soon the engine has work again, least urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Act {
    Idle,
    Waiting,
    Busy,
}

impl Act {
    fn wait(self) -> Duration {
        match self {
            Self::Idle => IDLE,
            Self::Waiting => WAITING,
            Self::Busy => BUSY,
        }
    }
}

enum Open {
    Ready,
    /// The output failed recently and is left alone until `reopen_at`.
    Later,
    Device(String),
    /// The output does not take this format at all.
    Refused(String),
    /// The output opened in another format, which it would pick again.
    Format(OutputFormat, String),
}

struct Track {
    start: StreamStart,
    ring: RingView,
    src: Shared,
    dec: Option<Decoder>,
    /// Ring bytes needed before the next attempt to recognise the stream.
    wait_for: usize,
    /// Its transition is set up, once the output takes its format.
    began: bool,
    /// Frames of the fade-in, and those already decoded through it.
    fade_in: usize,
    faded: usize,
    /// Rate conversion, when the output does not take the track's rate.
    stage: Option<Resampler>,
}

impl Track {
    /// Format of the audio the track queues.
    fn format(&self) -> Option<OutputFormat> {
        let f = self.dec.as_ref()?.format();
        Some(self.stage.as_ref().map_or(f, |s| OutputFormat {
            rate: s.rate(),
            ..f
        }))
    }
}

/// Queue position where a track begins, with the replay gain that applies from there.
#[derive(Clone, Copy, Debug)]
struct Boundary {
    at: usize,
    replay: i64,
    /// `false` where only the replay gain changes: at the end of a crossfade.
    starts: bool,
}

/// Flushes the filter of the track that ended behind what is queued.
fn release(
    tail: &mut Option<Resampler>,
    scratch: &mut Vec<i32>,
    queue: &mut VecDeque<i32>,
    mix_of: &mut Option<Mix>,
    boundaries: &mut VecDeque<Boundary>,
) {
    let Some(mut s) = tail.take() else { return };
    if let Err(e) = s.finish(scratch) {
        tracing::warn!("rate conversion of the track end: {e}");
    }
    feed(queue, mix_of, scratch);
    settle(boundaries, queue.len());
}

/// A boundary counts on the frames a filter holds: one that failed never gives them.
fn settle(boundaries: &mut VecDeque<Boundary>, end: usize) {
    for b in boundaries {
        b.at = b.at.min(end);
    }
}

/// A crossfade being mixed into the end of the queue as the incoming track decodes.
struct Mix {
    /// Queue position of the first sample not mixed yet: the output may already have played
    /// the start of the region.
    next: usize,
    /// Frames, and those already mixed.
    len: usize,
    done: usize,
    ch: usize,
    /// Replay gains of the outgoing and incoming tracks.
    replay: [i64; 2],
}

impl Mix {
    fn pending(&self) -> usize {
        (self.len - self.done) * self.ch
    }
}

// `faded` carries over from one decoded block to the next: a rise spans as many blocks as it
// needs.
fn rise(samples: &mut [i32], ch: usize, faded: &mut usize, len: usize) {
    if *faded < len {
        let first = *faded;
        *faded = len.min(first + samples.len() / ch);
        fade(samples, ch, first, len, true);
    }
}

fn feed(queue: &mut VecDeque<i32>, mix_of: &mut Option<Mix>, new: &mut Vec<i32>) {
    let mut mixed = 0;
    if let Some(m) = mix_of.as_mut() {
        mixed = new.len().min(m.pending());
        let at = m.next;
        mix(
            queue.range_mut(at..at + mixed),
            new[..mixed].iter().copied(),
            m.ch,
            m.done,
            m.len,
            m.replay,
        );
        m.done += mixed / m.ch;
        m.next += mixed;
        if m.done == m.len {
            *mix_of = None;
        }
    }
    queue.extend(new.drain(mixed..));
    new.clear();
}

/// The alarm sound: it owns the output while it plays, the stream keeps decoding underneath.
struct Local {
    format: OutputFormat,
    samples: Arc<[i32]>,
    pos: usize,
    /// Built-in sounds tried after the output refused the format.
    fallbacks: usize,
    /// Next of `audio.rates` then the common formats to try.
    listed: usize,
    /// These three have [`LOCAL_FRAC`] more bits than 16.16.
    gain: [i64; 2],
    target: [i64; 2],
    ramp: [i64; 2],
    /// Samples at the end of `chunk` that a short write left out. They are sent as they are:
    /// the equalizer has already counted them.
    rest: usize,
    eq_warned: bool,
    /// Next try of a hardware volume that failed: until one works, the sound comes out at the
    /// level that volume was left at.
    mixer_at: Option<Instant>,
    mixer_warned: bool,
}

impl Local {
    /// Frames before the gain is at its target.
    fn left(&self, i: usize) -> i64 {
        (self.target[i] - self.gain[i])
            .checked_div(self.ramp[i])
            .unwrap_or(0)
    }
}

/// Decodes the current stream into a bounded sample queue and feeds the output. Runs on the
/// audio thread: stream reads never wait, the only blocking call is the output write, which
/// paces it.
pub struct Engine<O: AudioOutput> {
    out: O,
    cfg: EngineConfig,
    status: Arc<EngineStatus>,
    events: SyncSender<PlayerEvent>,
    held: VecDeque<PlayerEvent>,
    disconnected: bool,
    track: Option<Track>,
    queue: VecDeque<i32>,
    /// Queue positions where a new track begins, oldest first.
    boundaries: VecDeque<Boundary>,
    mix: Option<Mix>,
    /// Replay gain of the track being played, on top of the volume, even with a hardware mixer.
    replay: i64,
    /// Time after which the output is reopened even if its delay has not reached zero.
    drain_until: Option<Instant>,
    /// Format of the queued audio.
    requested: Option<OutputFormat>,
    /// Format the output is open with.
    fmt: Option<OutputFormat>,
    reopen_at: Option<Instant>,
    /// Since when the output is open without playing.
    idle_since: Option<Instant>,
    clock: Arc<dyn Clock>,
    /// Output failures since the last good write.
    failures: u32,
    /// Format wanted of the device when it failed, kept until it takes audio again.
    missing: Option<OutputFormat>,
    /// The device has never been there since the start.
    absent: bool,
    /// `missing` and `held` as last published.
    was_missing: bool,
    was_held: bool,
    /// The stream was started at a set time, as LMS does for the players of a group.
    timed: bool,
    /// When the last frame written leaves the output; without a device, when it would have.
    heard_until: Option<Instant>,
    state: Out,
    /// The output has written audio since playback started: only then is an empty queue a
    /// starved stream rather than one still filling.
    played: bool,
    starved: bool,
    end_reported: bool,
    volume: Gain,
    /// The volume the output took last, none after a failure.
    written: Option<Gain>,
    gain: [i64; 2],
    target: [i64; 2],
    ramp: [i64; 2],
    timeline: Timeline,
    /// Asked by the server, turned into frames once the output is open.
    start_at: Option<Instant>,
    pause: Duration,
    skip: Duration,
    /// Frames of silence still to write before the queue plays on.
    pad: u64,
    /// Part of `pad` that stands for audio already counted as played without the device. It
    /// goes if the reopened device refuses its first write: `heard_until` still counts it.
    rejoin: u64,
    delay_read: bool,
    delay_warned: bool,
    skip_frames: u64,
    /// The last step dropped frames instead of writing them.
    skipped: bool,
    /// Packets the last step decoded for no sound. At `EMPTY_PACKETS`, it stopped before the
    /// stream ran dry.
    empty: usize,
    scratch: Vec<i32>,
    /// Output of the rate conversion, swapped with `scratch`: both keep their allocation.
    converted: Vec<i32>,
    /// Rate conversion of the track that ended, its last frames still in the filter: the next
    /// track at the same rates goes on through it, without a seam at the boundary.
    tail: Option<Resampler>,
    chunk: Vec<i32>,
    local: Option<Local>,
    /// `None` leaves every sample as it is.
    eq: Option<Equalizer>,
    /// Nothing was written at the last step: the output may have run dry.
    gap: bool,
}

impl<O: AudioOutput> Engine<O> {
    pub fn new(
        mut out: O,
        cfg: EngineConfig,
        status: Arc<EngineStatus>,
        events: SyncSender<PlayerEvent>,
    ) -> Self {
        let unity = i64::from(Gain::UNITY.left);
        status
            .output_size
            .store(clamp_u32(cfg.output_buffer_bytes), Relaxed);
        let eq = Equalizer::new(&cfg.eq);
        match (&eq, cfg.eq.limiter) {
            (None, _) => tracing::info!("no equalizer: the samples are left as they are"),
            (Some(_), None) => tracing::info!(
                filters = cfg.eq.filters.len(),
                preamp_db = cfg.eq.preamp_db,
                "equalizer on, without limiter"
            ),
            (Some(_), Some(l)) => tracing::info!(
                filters = cfg.eq.filters.len(),
                preamp_db = cfg.eq.preamp_db,
                threshold_db = l.threshold_db,
                release_ms = l.release_ms,
                "equalizer on, with limiter"
            ),
        }
        let absent = !out.present();
        Self {
            out,
            cfg,
            status,
            events,
            held: VecDeque::new(),
            disconnected: false,
            track: None,
            queue: VecDeque::new(),
            boundaries: VecDeque::new(),
            mix: None,
            replay: UNITY,
            drain_until: None,
            requested: None,
            fmt: None,
            reopen_at: None,
            idle_since: None,
            clock: Arc::new(SystemClock),
            failures: 0,
            // The format only serves to try the device once it is there.
            missing: absent.then_some(COMMON_FORMATS[1]),
            absent,
            was_missing: absent,
            was_held: false,
            timed: false,
            heard_until: None,
            state: Out::Waiting,
            played: false,
            starved: false,
            end_reported: true,
            volume: Gain::UNITY,
            written: None,
            gain: [unity; 2],
            target: [unity; 2],
            ramp: [0; 2],
            timeline: Timeline::new(),
            start_at: None,
            pause: Duration::ZERO,
            skip: Duration::ZERO,
            pad: 0,
            rejoin: 0,
            delay_read: true,
            delay_warned: false,
            skip_frames: 0,
            skipped: false,
            empty: 0,
            scratch: Vec::new(),
            converted: Vec::new(),
            tail: None,
            chunk: Vec::new(),
            local: None,
            eq,
            gap: false,
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Runs until the command channel closes.
    pub fn run(mut self, rx: &Receiver<EngineCommand>) {
        loop {
            if !self.drain(rx) {
                return self.out.close();
            }
            if let Step::Idle(d) = self.step() {
                match rx.recv_timeout(d) {
                    Ok(c) => self.handle(c),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return self.out.close(),
                }
            }
        }
    }

    // A knob turned fast sends volumes faster than a slow mixer takes them: of those in a row,
    // only the last is written. Returns false once the channel is closed.
    fn drain(&mut self, rx: &Receiver<EngineCommand>) -> bool {
        let mut volume = None;
        loop {
            let next = rx.try_recv();
            if let Ok(EngineCommand::Player(PlayerCommand::Volume(g))) = next {
                volume = Some(g);
                continue;
            }
            if let Some(g) = volume.take() {
                self.new_volume(g);
            }
            match next {
                Ok(c) => self.handle(c),
                Err(e) => return e == TryRecvError::Empty,
            }
        }
    }

    pub fn handle(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::Stream(start, src) => {
                self.status.streams.fetch_add(1, Relaxed);
                if self.track.is_none() && self.queue.is_empty() {
                    self.drop_skip();
                }
                self.drop_track();
                // A fade or a crossfade shapes the start of the incoming track on its own.
                if !matches!(start.transition, Transition::None | Transition::FadeOut) {
                    release(
                        &mut self.tail,
                        &mut self.scratch,
                        &mut self.queue,
                        &mut self.mix,
                        &mut self.boundaries,
                    );
                }
                if self.starts() >= MAX_BOUNDARIES {
                    tracing::warn!(
                        "{MAX_BOUNDARIES} streams queued unplayed, the oldest is merged into the \
                         track before it: it plays with that track's replay gain and reports no \
                         track start"
                    );
                }
                while self.starts() >= MAX_BOUNDARIES {
                    self.boundaries.pop_front();
                }
                self.boundaries.push_back(Boundary {
                    at: self.end(),
                    replay: replay_gain(start.replay_gain),
                    starts: true,
                });
                self.end_reported = false;
                let ring = src.view();
                self.status
                    .stream_size
                    .store(clamp_u32(ring.capacity()), Relaxed);
                self.track = Some(Track {
                    wait_for: start.threshold.min(ring.capacity()),
                    start,
                    ring,
                    src: Shared::new(src),
                    dec: None,
                    began: false,
                    fade_in: 0,
                    faded: 0,
                    stage: None,
                });
            }
            EngineCommand::Player(cmd) => self.command(cmd),
        }
    }

    fn command(&mut self, cmd: PlayerCommand) {
        if matches!(
            cmd,
            PlayerCommand::Stop | PlayerCommand::Discard | PlayerCommand::Pause
        ) && self.stream_playing()
        {
            self.status.server_stops.fetch_add(1, Relaxed);
        }
        // As in squeezelite, each timing command replaces whatever wait, pause or skip is still
        // pending: LMS sends the full correction each time, never a delta.
        if matches!(
            cmd,
            PlayerCommand::Pause
                | PlayerCommand::Unpause { .. }
                | PlayerCommand::PauseFor(_)
                | PlayerCommand::Skip(_)
        ) {
            self.drop_pending();
        }
        match cmd {
            PlayerCommand::Pause if self.state == Out::Playing => self.state = Out::Paused,
            PlayerCommand::Unpause { at } => {
                // LMS also unpauses a whole group with no time while it plays, once a short
                // track is streamed in full: nothing starts then, and the group is still there.
                let goes_on = at.is_none() && self.timed && self.state != Out::Paused;
                if !goes_on {
                    self.timed = at.is_some();
                    self.heard_until = None;
                }
                self.state = Out::Playing;
                self.start_at = at;
                self.try_now();
            }
            PlayerCommand::PauseFor(d) => {
                self.pause = d;
                if self.state == Out::Paused {
                    self.state = Out::Playing;
                }
            }
            PlayerCommand::Skip(d) => self.skip = d,
            PlayerCommand::Stop | PlayerCommand::Discard => {
                if let (PlayerCommand::Discard, Some(track)) = (&cmd, &self.track) {
                    track.ring.discard();
                }
                self.reset();
                self.out.close();
                self.fmt = None;
                self.requested = None;
            }
            PlayerCommand::Flush => self.reset(),
            PlayerCommand::Volume(g) => self.new_volume(g),
            PlayerCommand::PlayLocal(sound) => self.start_local(sound),
            PlayerCommand::LocalVolume(g) => self.local_volume(g),
            PlayerCommand::StopLocal => self.stop_local(),
            other => tracing::debug!("ignored {other:?}"),
        }
    }

    // A new queue rather than clear(): clear keeps the allocation of a full buffer. Held events
    // describe the stream LMS just dropped. The next stream does not wait for the backoff of
    // this one.
    fn reset(&mut self) {
        self.track = None;
        self.tail = None;
        self.queue = VecDeque::new();
        self.boundaries.clear();
        self.mix = None;
        self.drain_until = None;
        self.held.clear();
        self.state = Out::Waiting;
        self.played = false;
        self.starved = false;
        self.end_reported = true;
        self.timed = false;
        self.heard_until = None;
        self.try_now();
        self.timeline.restart();
        self.drop_pending();
        self.status.mark_elapsed(0, None);
        self.publish();
    }

    fn drop_pending(&mut self) {
        self.start_at = None;
        self.pause = Duration::ZERO;
        self.pad = 0;
        self.rejoin = 0;
        self.drop_skip();
    }

    // A skip is counted in frames of the stream playing: it does not carry over into an
    // unrelated stream or another rate.
    fn drop_skip(&mut self) {
        self.skip = Duration::ZERO;
        self.skip_frames = 0;
    }

    // The mixer of a sound card can take milliseconds: an equal gain is not written again.
    fn new_volume(&mut self, g: Gain) {
        if self.local.is_some() || self.written != Some(g) {
            self.volume(g);
        }
    }

    // The gain is applied in one place: by the device mixer when it has one, else here. The
    // alarm sound keeps the mixer at unity: the playback volume waits until it stops.
    fn volume(&mut self, g: Gain) {
        self.volume = g;
        if self.local.is_some() {
            return;
        }
        let held = self.under_limiter(g);
        let set = self.out.set_hw_volume(held);
        self.written = set.is_ok().then_some(g);
        let hw = set.unwrap_or_else(|e| {
            tracing::warn!("hardware volume: {e}");
            false
        });
        let g = if hw { Gain::UNITY } else { held };
        self.target = [i64::from(g.left), i64::from(g.right)];
        if self.state != Out::Playing {
            self.gain = self.target;
            return;
        }
        let rate = self.requested.map_or(44_100, |f| f.rate);
        let frames = (i64::from(rate) * i64::from(self.cfg.ramp_ms) / 1000).max(1);
        for i in 0..2 {
            self.ramp[i] = (self.target[i] - self.gain[i]) / frames;
            if self.ramp[i] == 0 {
                self.ramp[i] = (self.target[i] - self.gain[i]).signum();
            }
        }
    }

    // This gain, in software or on the mixer, comes after the limiter: above unity, it would
    // raise the peaks it holds.
    fn under_limiter(&self, g: Gain) -> Gain {
        if self.eq.is_some() {
            Gain {
                left: g.left.min(Gain::UNITY.left),
                right: g.right.min(Gain::UNITY.right),
            }
        } else {
            g
        }
    }

    pub fn step(&mut self) -> Step {
        self.status.beats.fetch_add(1, Relaxed);
        self.flush_held();
        if self.absent && self.out.present() {
            self.absent = false;
            self.try_now();
        }
        let decoded = self.decode_some();
        // Nobody waited for the device up to now: its next try can be far away.
        if self.was_missing && !self.was_held && self.holds() {
            self.try_now();
        }
        self.release_when_low();
        self.refill();
        let wrote = if self.local.is_some() {
            self.play_local()
        } else {
            self.play_some()
        };
        self.gap |= wrote == 0;
        let probes_in = self.probe_missing();
        self.publish();
        let closes_in = self.close_when_idle();
        if wrote > 0 {
            // Only a write blocks: not a skip, nor the frames a group is late by without a device.
            // Packets without sound can take the time of the frames written: the output has room
            // for the next ones at once.
            let late = self.fmt.is_none() && self.left_until(self.heard_until).is_none();
            return if std::mem::take(&mut self.skipped) || late || self.empty > 0 {
                Step::Idle(BUSY)
            } else {
                Step::Wrote(wrote)
            };
        }
        let mut wait = decoded.wait();
        for left in [closes_in, probes_in].into_iter().flatten() {
            wait = wait.min(left);
        }
        if !self.held.is_empty() {
            wait = wait.min(WAITING);
        }
        let waits_output = self.local.is_some()
            || (self.state == Out::Playing && self.fmt.is_none() && !self.queue.is_empty());
        if waits_output {
            wait = wait.min(self.output_wait());
        }
        Step::Idle(wait)
    }

    fn output_wait(&self) -> Duration {
        let retry = self.reopens_in();
        if !self.timed || self.local.is_some() {
            return retry.unwrap_or(WAITING);
        }
        // The track goes on in silence: the next block is due once the last one is over.
        self.left_until(self.heard_until)
            .map_or(WAITING, |quiet| retry.map_or(quiet, |r| r.min(quiet)))
    }

    fn reopens_in(&self) -> Option<Duration> {
        self.left_until(self.reopen_at)
    }

    fn left_until(&self, at: Option<Instant>) -> Option<Duration> {
        let left = at?.saturating_duration_since(self.clock.monotonic());
        (!left.is_zero()).then_some(left)
    }

    /// A track waits for the missing device.
    fn holds(&self) -> bool {
        self.missing.is_some() && self.state == Out::Playing && !self.end_reported
    }

    /// While no audio is ready to be played, tries a missing device so that its return is
    /// known: rarely when nobody waits for it, a night can pass without it. Returns how long
    /// until the next try.
    fn probe_missing(&mut self) -> Option<Duration> {
        let want = self.missing?;
        if self.local.is_some() || (self.state == Out::Playing && !self.queue.is_empty()) {
            return None;
        }
        if self.fmt.is_none() {
            match self.open_output(want) {
                Open::Later => return self.reopens_in(),
                Open::Device(_) => {
                    if self.holds() {
                        self.retry_later();
                    } else {
                        self.reopen_at = Some(self.clock.monotonic() + REST_RETRY);
                    }
                    return self.reopens_in();
                }
                Open::Ready => {
                    self.out.close();
                    self.fmt = None;
                }
                Open::Refused(_) | Open::Format(..) => {}
            }
        }
        self.found();
        None
    }

    /// Gives the device back once the output has been open `close_idle` without playing;
    /// `play_some` reopens it. Returns how long until then.
    fn close_when_idle(&mut self) -> Option<Duration> {
        let limit = self.cfg.close_idle.filter(|d| !d.is_zero());
        let idle = self.fmt.is_some() && self.local.is_none() && self.state != Out::Playing;
        let Some(limit) = limit.filter(|_| idle) else {
            self.idle_since = None;
            return None;
        };
        let now = self.clock.monotonic();
        let since = *self.idle_since.get_or_insert(now);
        let left = limit.saturating_sub(now.saturating_duration_since(since));
        if !left.is_zero() {
            return Some(left);
        }
        tracing::info!(secs = limit.as_secs(), "output idle, closed");
        self.out.close();
        self.fmt = None;
        self.idle_since = None;
        None
    }

    // The io side may be reconnecting: the engine never waits for it. The end of a stream, by
    // an error, a refusal of the output or not, and of playback are held and sent late rather
    // than lost, LMS waits for them.
    fn emit(&mut self, ev: PlayerEvent) {
        let must = matches!(
            ev,
            PlayerEvent::DecodeComplete
                | PlayerEvent::DecodeError(_)
                | PlayerEvent::OutputRefused(_)
                | PlayerEvent::PlaybackEnded
        );
        let ev = if self.held.is_empty() {
            match self.events.try_send(ev) {
                Ok(()) => return,
                Err(TrySendError::Full(ev)) => ev,
                Err(TrySendError::Disconnected(_)) => {
                    if !self.disconnected {
                        self.disconnected = true;
                        tracing::warn!("player events: the session is gone");
                    }
                    return;
                }
            }
        } else {
            ev
        };
        if must && self.held.len() < HELD_EVENTS {
            self.held.push_back(ev);
            return;
        }
        self.status.events_dropped.fetch_add(1, Relaxed);
        if !self.status.events_lost.swap(true, Relaxed) {
            tracing::warn!("player event queue full, dropped {ev:?}");
        }
    }

    fn flush_held(&mut self) {
        while let Some(ev) = self.held.pop_front() {
            match self.events.try_send(ev) {
                Ok(()) => {}
                Err(TrySendError::Full(ev)) => return self.held.push_front(ev),
                Err(TrySendError::Disconnected(_)) => return self.held.clear(),
            }
        }
    }

    // A crossfade adds a second boundary per stream, which does not count.
    fn starts(&self) -> usize {
        self.boundaries.iter().filter(|b| b.starts).count()
    }

    fn cap_samples(&self) -> usize {
        self.cfg.output_buffer_bytes / 4
    }

    // What lies past the frontier of a crossfade still waits for the incoming track.
    fn playable(&self) -> usize {
        self.mix.as_ref().map_or(self.queue.len(), |m| m.next)
    }

    /// Samples queued again before the output resumes after the stream starved.
    fn restart_level(&self, rate: u32, ch: usize) -> usize {
        let ms = u64::from(rate) * ch as u64 * u64::from(self.cfg.restart_ms) / 1000;
        usize::try_from(ms)
            .unwrap_or(usize::MAX)
            .min(self.cap_samples() / 2)
    }

    // Also while the alarm sound has the output: the alarm stops it once the stream is back.
    fn refill(&mut self) {
        let Some(want) = self.requested.filter(|_| self.starved) else {
            return;
        };
        let playable = self.playable();
        let level = self.restart_level(want.rate, usize::from(want.channels));
        if playable > 0 && (playable >= level || self.track.is_none()) {
            self.starved = false;
        }
    }

    // The output writes at most a chunk per step: the held frames are queued before it runs
    // dry, whether or not a next track comes.
    fn release_when_low(&mut self) {
        let low = 2 * self.cfg.chunk_frames;
        if self
            .tail
            .as_ref()
            .is_some_and(|s| self.queue.len() <= low * s.channels())
        {
            release(
                &mut self.tail,
                &mut self.scratch,
                &mut self.queue,
                &mut self.mix,
                &mut self.boundaries,
            );
        }
    }

    fn decode_some(&mut self) -> Act {
        self.empty = 0;
        let cap = self.cap_samples();
        let Some(t) = self.track.as_mut() else {
            return Act::Idle;
        };
        if t.dec.is_none() {
            if t.ring.available() < t.wait_for && !t.ring.ended() {
                return Act::Waiting;
            }
            let from = self.clock.monotonic();
            match Decoder::open(t.start.format, &t.src) {
                Ok(Some(d)) => {
                    let ms = self
                        .clock
                        .monotonic()
                        .saturating_duration_since(from)
                        .as_millis();
                    tracing::debug!(ms, "decoder opened");
                    let f = d.format();
                    let to = target_rate(&self.cfg, f.rate);
                    let ch = usize::from(f.channels);
                    if to != f.rate && self.tail.as_ref().is_some_and(|s| s.takes(f.rate, to, ch)) {
                        t.stage = self.tail.take();
                    } else {
                        release(
                            &mut self.tail,
                            &mut self.scratch,
                            &mut self.queue,
                            &mut self.mix,
                            &mut self.boundaries,
                        );
                    }
                    if to != f.rate && t.stage.is_none() {
                        match Resampler::new(f.rate, to, ch, self.cfg.chunk_frames) {
                            Ok(s) => {
                                tracing::info!(from = f.rate, to, "rate conversion");
                                t.stage = Some(s);
                            }
                            Err(e) => {
                                self.decode_failed(e);
                                return Act::Busy;
                            }
                        }
                    }
                    t.dec = Some(d);
                }
                // Every attempt parses all the bytes kept so far again: the next one waits for
                // the stream to grow by a share of them.
                Ok(None) => {
                    let step = PROBE_STEP.max(t.src.kept() / 8);
                    t.wait_for = (t.ring.available() + step).min(t.ring.capacity());
                    return Act::Waiting;
                }
                Err(e) => {
                    self.decode_failed(e);
                    return Act::Busy;
                }
            }
            if !t.start.autostart {
                self.emit(PlayerEvent::DecoderReady);
            } else if self.state == Out::Waiting {
                self.state = Out::Playing;
            }
        }
        let Some(format) = self.track.as_ref().and_then(Track::format) else {
            return Act::Idle;
        };
        if self.requested != Some(format) {
            // The output follows the format of the queued audio: it changes once that is played.
            if !self.queue.is_empty() {
                if let Some(t) = self
                    .track
                    .as_mut()
                    .filter(|t| t.start.transition == Transition::Crossfade)
                {
                    tracing::info!(from = ?self.requested, to = ?format, "no crossfade between formats");
                    t.start.transition = Transition::None;
                }
                return Act::Idle;
            }
            if !self.drained() {
                return Act::Waiting;
            }
            if let Some(old) = self.requested {
                tracing::info!(from = ?old, to = ?format, "output format change");
                self.drop_skip();
            }
            self.requested = Some(format);
            // Under the alarm sound the output is reopened for the stream once it stops.
            if self.local.is_none() {
                if self.fmt.take().is_some() {
                    self.out.close();
                }
                match self.open_output(format) {
                    Open::Ready | Open::Later => {}
                    // Decoded all the same: the queue is full when the device comes back.
                    Open::Device(e) => self.lost(format, e),
                    Open::Refused(e) | Open::Format(_, e) => {
                        self.output_refused(e);
                        return Act::Busy;
                    }
                }
            }
        }
        let ch = usize::from(format.channels);
        if self.track.as_ref().is_some_and(|t| !t.began) {
            self.begin(format);
        }
        let Some(t) = self.track.as_mut() else {
            return Act::Idle;
        };
        let Some(dec) = t.dec.as_mut() else {
            return Act::Idle;
        };
        // Bounded so that one step never decodes much more than it writes.
        let mut budget = 4 * self.cfg.chunk_frames * ch;
        let mut act = Act::Idle;
        // Samples mixed into a crossfade take no room in the queue.
        let queued =
            |q: &VecDeque<i32>, m: &Option<Mix>| q.len() - m.as_ref().map_or(0, Mix::pending);
        let room = t.stage.as_ref().map_or(PACKET, |s| s.bound(PACKET));
        while budget > 0
            && self.empty < EMPTY_PACKETS
            && queued(&self.queue, &self.mix) + self.scratch.len().max(room) <= cap
        {
            let bound = match dec.packet_bound() {
                Ok(b) => b.min(t.ring.capacity() / 2),
                Err(e) => {
                    self.decode_failed(e);
                    return Act::Busy;
                }
            };
            if t.ring.available() < bound && !t.ring.ended() {
                return act.max(Act::Waiting);
            }
            match dec.decode(&mut self.scratch) {
                Ok(Progress::Samples) => {
                    let decoded = self.scratch.len();
                    if let Some(s) = t.stage.as_mut() {
                        if let Err(e) = s.push(&self.scratch, &mut self.converted) {
                            self.decode_failed(e);
                            return Act::Busy;
                        }
                        self.scratch.clear();
                        std::mem::swap(&mut self.scratch, &mut self.converted);
                    }
                    budget = budget.saturating_sub(decoded);
                    rise(&mut self.scratch, ch, &mut t.faded, t.fade_in);
                    feed(&mut self.queue, &mut self.mix, &mut self.scratch);
                    if decoded > 0 {
                        act = Act::Busy;
                    } else {
                        self.empty += 1;
                        act = act.max(Act::Waiting);
                    }
                }
                Ok(Progress::Wait) => return act.max(Act::Waiting),
                Ok(Progress::End) => {
                    let fade_out = match t.start.transition {
                        Transition::FadeOut => period(&t.start, format),
                        Transition::FadeInOut => period(&t.start, format) / 2,
                        _ => 0,
                    };
                    // Held back while nothing more shapes the end of the track: a fade-out or
                    // an unfinished crossfade needs all of it queued.
                    if fade_out == 0 && t.faded >= t.fade_in && self.mix.is_none() {
                        self.tail = t.stage.take();
                    } else if let Some(s) = t.stage.as_mut() {
                        if let Err(e) = s.finish(&mut self.converted) {
                            self.decode_failed(e);
                            return Act::Busy;
                        }
                        std::mem::swap(&mut self.scratch, &mut self.converted);
                        rise(&mut self.scratch, ch, &mut t.faded, t.fade_in);
                        feed(&mut self.queue, &mut self.mix, &mut self.scratch);
                    }
                    self.track = None;
                    self.finish_mix();
                    self.fade_out(fade_out, ch);
                    self.emit(PlayerEvent::DecodeComplete);
                    return Act::Busy;
                }
                Err(e) => {
                    self.decode_failed(e);
                    return Act::Busy;
                }
            }
        }
        act
    }

    // ALSA drops what the device still holds when it closes: the end of the previous track
    // plays out first. A device whose delay never falls is reopened after its nominal length.
    // The deadline belongs to what the device holds: each stream write cancels it, and so does
    // the alarm sound, which takes the device over.
    fn drained(&mut self) -> bool {
        let Some(fmt) = self.fmt.filter(|_| self.local.is_none()) else {
            self.drain_until = None;
            return true;
        };
        let delay = self.out.delay_frames().unwrap_or_else(|e| {
            tracing::debug!("output delay unreadable, drain counted from zero: {e}");
            0
        });
        let now = self.clock.monotonic();
        let ms = delay * 1000 / u64::from(fmt.rate.max(1)) + u64::from(self.cfg.drain_ms);
        let until = *self
            .drain_until
            .get_or_insert_with(|| now + Duration::from_millis(ms));
        if delay > 0 && now < until {
            return false;
        }
        if delay > 0 {
            tracing::warn!(delay, "output still not drained, reopened anyway");
        }
        self.drain_until = None;
        true
    }

    fn decode_failed(&mut self, e: String) {
        tracing::warn!("decode: {e}");
        // Not what the failed step left there: only what was converted before it is sound.
        self.scratch.clear();
        std::mem::swap(&mut self.scratch, &mut self.converted);
        self.drop_track();
        self.emit(PlayerEvent::DecodeError(e));
    }

    // The filter may still hold the end of the track before, which it was taken from: that comes
    // out, unless the filter itself failed.
    fn drop_track(&mut self) {
        if let Some(mut t) = self.track.take() {
            if let Some(mut s) = t.stage.take() {
                let known = s.discarded();
                match s.finish(&mut self.scratch) {
                    Err(e) if known => tracing::debug!("rate conversion of a track given up: {e}"),
                    Err(e) => tracing::warn!("rate conversion of a track given up: {e}"),
                    Ok(()) => {}
                }
                rise(&mut self.scratch, s.channels(), &mut t.faded, t.fade_in);
            }
            feed(&mut self.queue, &mut self.mix, &mut self.scratch);
        }
        self.finish_mix();
        let end = self.end();
        settle(&mut self.boundaries, end);
    }

    /// Where the next track starts: behind the queue and what the last filter still holds.
    fn end(&self) -> usize {
        let held = self.tail.as_ref().map_or(0, |s| s.pending() * s.channels());
        self.queue.len() + held
    }

    // The transition is set up once the output plays this track's format: a crossfade mixes
    // into the queued audio, which is in that format.
    fn begin(&mut self, format: OutputFormat) {
        let Some(t) = self.track.as_mut() else { return };
        t.began = true;
        let period = period(&t.start, format);
        match t.start.transition {
            Transition::FadeIn => t.fade_in = period,
            Transition::FadeInOut => t.fade_in = period / 2,
            Transition::Crossfade => self.crossfade(period, format),
            Transition::None | Transition::FadeOut => {}
        }
    }

    // The crossfade covers at most the end of the outgoing track still queued, after its own
    // boundary: the replay gain is the same all along. The mixed audio carries both replay
    // gains; the incoming one applies after it.
    // Once the output has started, paused or not, the audio ahead of the frontier is what it
    // has left while the incoming track decodes: the overlap leaves it at least the restart
    // level, or a tenth of the buffer, so that a decoder slow to start does not starve it at
    // once, even on a resume right after the decision.
    fn crossfade(&mut self, period: usize, format: OutputFormat) {
        let ch = usize::from(format.channels);
        let n = self.boundaries.len();
        let Some(&incoming) = self.boundaries.back() else {
            return;
        };
        if incoming.at != self.queue.len() {
            return;
        }
        let (from, out_replay) = match n.checked_sub(2).map(|i| self.boundaries[i]) {
            Some(b) => (b.at, b.replay),
            None => (0, self.replay),
        };
        let lead = if self.state == Out::Waiting {
            0
        } else {
            self.restart_level(format.rate, ch)
                .max(self.cap_samples() / 10)
        };
        let len = period.min(self.queue.len().saturating_sub(from.max(lead)) / ch);
        if len == 0 {
            if period > 0 {
                tracing::info!("no queued audio left to crossfade over");
            }
            return;
        }
        if len < period {
            tracing::debug!(asked = period, frames = len, "crossfade shortened");
        }
        let at = self.queue.len() - len * ch;
        let mut replay = [out_replay, incoming.replay];
        let mut over = UNITY;
        if self.eq.is_some() {
            // Applied in the mix, a gain above unity would clip before the limiter: the part
            // common to both sides is left to the equalizer.
            over = out_replay.max(incoming.replay).max(UNITY);
            replay = replay.map(|r| r * UNITY / over);
        }
        if let Some(b) = self.boundaries.back_mut() {
            b.at = at;
            b.replay = over;
        }
        self.boundaries.push_back(Boundary {
            at: self.queue.len(),
            replay: incoming.replay,
            starts: false,
        });
        self.mix = Some(Mix {
            next: at,
            len,
            done: 0,
            ch,
            replay,
        });
    }

    // The incoming track ended or was replaced before the end of the crossfade: the outgoing
    // one fades out alone.
    fn finish_mix(&mut self) {
        let Some(m) = self.mix.take() else { return };
        let at = m.next;
        let rest = self.queue.range_mut(at..at + m.pending());
        mix(rest, std::iter::repeat(0), m.ch, m.done, m.len, m.replay);
    }

    // At the end of the track, over what is still queued of it.
    fn fade_out(&mut self, period: usize, ch: usize) {
        let from = self.boundaries.back().map_or(0, |b| b.at);
        let len = period.min(self.queue.len().saturating_sub(from) / ch);
        if len > 0 {
            let at = self.queue.len() - len * ch;
            fade(self.queue.range_mut(at..), ch, 0, len, false);
        }
    }

    /// Opens the output with exactly `want`, once the backoff after a failure is over. A
    /// device that picks another format would play the queue at the wrong speed or channel
    /// layout.
    fn open_output(&mut self, want: OutputFormat) -> Open {
        if self.reopen_at.is_some_and(|t| self.clock.monotonic() < t) {
            return Open::Later;
        }
        match self.out.open(want) {
            Ok(got) if got == want => {
                self.fmt = Some(got);
                if let Some(eq) = &mut self.eq {
                    eq.open(got.rate, got.channels, self.cfg.chunk_frames.max(1));
                }
                // A reopened mixer may come back at its default level.
                self.volume(self.volume);
                Open::Ready
            }
            Ok(got) => {
                self.out.close();
                let mut e = format!("output opened as {got:?} instead of {want:?}");
                if self.cfg.rates.is_empty() {
                    e.push_str(
                        "; list the rates the output takes in audio.rates to convert the others",
                    );
                }
                Open::Format(got, e)
            }
            Err(e @ AudioError::Unsupported(_)) => Open::Refused(e.to_string()),
            Err(e) => Open::Device(e.to_string()),
        }
    }

    // Refused by a device that answers: it is not missing.
    fn output_refused(&mut self, e: String) {
        tracing::warn!("audio output: {e}");
        self.found();
        self.give_up(PlayerEvent::OutputRefused(e));
    }

    // The device is missing or stopped taking audio. The stream and its queue wait for it: a
    // word to LMS would make it try the next track, and the next.
    fn lost(&mut self, want: OutputFormat, e: String) {
        self.retry_later();
        if self.missing.replace(want).is_some() {
            return;
        }
        tracing::warn!("audio output lost: {e}");
        if !self.timed {
            let shown = self.status.elapsed_now(self.clock.monotonic());
            self.status.mark_elapsed(shown, None);
        }
        self.emit(PlayerEvent::OutputLost(e));
    }

    fn found(&mut self) {
        if self.missing.take().is_some() {
            tracing::info!("audio output back");
            self.emit(PlayerEvent::OutputBack);
        }
    }

    // The track cannot be played at all: it is dropped, and LMS moves on. A new queue rather
    // than clear(), which would keep the allocation of a full buffer.
    fn give_up(&mut self, why: PlayerEvent) {
        self.track = None;
        self.tail = None;
        self.queue = VecDeque::new();
        self.boundaries.clear();
        self.mix = None;
        self.drain_until = None;
        self.requested = None;
        self.state = Out::Waiting;
        self.played = false;
        self.end_reported = true;
        self.timed = false;
        self.heard_until = None;
        self.drop_pending();
        self.emit(why);
    }

    // A card just plugged in may refuse its first open: the wait starts from its shortest again.
    fn try_now(&mut self) {
        self.failures = 0;
        self.reopen_at = None;
    }

    fn retry_later(&mut self) {
        let ms = u64::from(self.cfg.reopen_ms) << self.failures.min(4);
        self.failures = self.failures.saturating_add(1);
        self.reopen_at = Some(self.clock.monotonic() + Duration::from_millis(ms));
    }

    fn play_some(&mut self) -> usize {
        let Some(want) = self.requested else { return 0 };
        if self.state != Out::Playing {
            return 0;
        }
        let playable = self.playable();
        if playable == 0 {
            self.heard_until = None;
            if self.track.is_some() {
                // Past the bound of packets, the stream is there and the next step goes on.
                let dry = self.empty < EMPTY_PACKETS;
                if self.played && !self.starved && !self.switching() && dry {
                    self.starved = true;
                    self.status.starvations.fetch_add(1, Relaxed);
                    tracing::warn!(
                        stream_fill = self.track.as_ref().map_or(0, |t| t.ring.available()),
                        output_fill = 0,
                        "stream starved"
                    );
                    self.emit(PlayerEvent::StreamStarved);
                }
            } else if !self.end_reported {
                self.end_reported = true;
                self.state = Out::Waiting;
                self.played = false;
                self.emit(PlayerEvent::PlaybackEnded);
            }
            return 0;
        }
        let ch = usize::from(want.channels);
        if self.starved {
            return 0;
        }
        if self.fmt.is_none() {
            match self.open_output(want) {
                // The group plays on: what was played without the device up to now keeps its
                // place in time.
                Open::Ready if self.timed && self.missing.is_some() => {
                    self.rejoin = self.unheard(want.rate);
                    self.pad += self.rejoin;
                }
                // A newly opened output owes no silence timed against a previous one.
                Open::Ready => (self.pad, self.rejoin) = (0, 0),
                Open::Later => {}
                Open::Device(e) => self.lost(want, e),
                // Not retried: the device would refuse it again.
                Open::Refused(e) | Open::Format(_, e) => {
                    self.output_refused(e);
                    return 0;
                }
            }
            if self.fmt.is_none() && (!self.timed || self.unheard(want.rate) > 0) {
                return 0;
            }
        }
        self.convert_pending(want.rate);
        if self.pad > 0 {
            return self.write_silence(want, ch);
        }
        while let Some(b) = self.boundaries.front().copied().filter(|b| b.at == 0) {
            self.replay = b.replay;
            self.boundaries.pop_front();
            if b.starts {
                self.timeline.restart();
                self.status.mark_elapsed(0, None);
                self.emit(PlayerEvent::TrackStarted);
            }
        }
        let mut n = self
            .boundaries
            .front()
            .map_or(playable, |b| b.at.min(playable));
        n -= n % ch;
        // All at once: a wait follows each skip, and the output would run dry over a skip made of
        // many small ones.
        if self.skip_frames > 0 {
            let left = usize::try_from(self.skip_frames).unwrap_or(usize::MAX);
            let n = n.min(left.saturating_mul(ch));
            self.queue.drain(..n);
            self.advance(n);
            let frames = n / ch;
            self.skip_frames -= frames as u64;
            self.timeline.skip(frames as u64);
            self.update_elapsed(want.rate);
            self.skipped = true;
            return frames;
        }
        n = n.min(self.cfg.chunk_frames * ch);
        // Taken out of the queue once written only: what the device did not take is played when
        // it is back.
        let mut chunk = std::mem::take(&mut self.chunk);
        chunk.clear();
        chunk.extend(self.queue.range(..n));
        // Nobody hears it without the device, and the filters restart when it opens.
        if self.fmt.is_none() {
            self.gain = self.target;
        } else if !self.shaped(&mut chunk, ch) {
            return 0;
        }
        let frames = self.write_chunk(&chunk, want);
        self.chunk = chunk;
        if frames == 0 {
            return 0;
        }
        self.queue.drain(..frames * ch);
        self.advance(frames * ch);
        self.played = true;
        self.timeline.audio(frames as u64);
        self.update_elapsed(want.rate);
        frames
    }

    // Converted once the output is open, at its rate and net of its delay, so that the first
    // frame queued behind the silence is heard at the asked time.
    fn convert_pending(&mut self, rate: u32) {
        if let Some(at) = self.start_at.take() {
            let ahead = frames_in(at.saturating_duration_since(self.clock.monotonic()), rate);
            let delay = self.delay_frames(rate).unwrap_or_else(|e| {
                tracing::debug!("output delay unreadable, start padded in full: {e}");
                0
            });
            self.pad += ahead.saturating_sub(delay + self.unreported(rate));
        }
        self.pad += frames_in(std::mem::take(&mut self.pause), rate);
        self.skip_frames += frames_in(std::mem::take(&mut self.skip), rate);
    }

    fn write_silence(&mut self, want: OutputFormat, ch: usize) -> usize {
        let frames = usize::try_from(self.pad)
            .unwrap_or(usize::MAX)
            .min(self.cfg.chunk_frames);
        let mut chunk = std::mem::take(&mut self.chunk);
        chunk.clear();
        chunk.resize(frames * ch, 0);
        // What the filters still hold of the sound before it rings out in the silence.
        if self.eq.is_some() && self.fmt.is_some() && !self.shaped(&mut chunk, ch) {
            return 0;
        }
        let frames = self.write_chunk(&chunk, want);
        self.chunk = chunk;
        if frames == 0 {
            return 0;
        }
        self.pad -= frames as u64;
        self.timeline.silence(frames as u64);
        self.update_elapsed(want.rate);
        frames
    }

    fn advance(&mut self, n: usize) {
        for b in &mut self.boundaries {
            b.at -= n;
        }
        if let Some(m) = self.mix.as_mut() {
            m.next -= n;
        }
    }

    // The equalizer runs on the thread that also plays the alarm: its panic costs the track.
    fn shaped(&mut self, chunk: &mut [i32], ch: usize) -> bool {
        if let Err(e) = self.shape(chunk, ch) {
            tracing::warn!("{e}");
            self.give_up(PlayerEvent::DecodeError(e));
            return false;
        }
        true
    }

    /// Returns the frames the device took; without a device, all of them, which then pass in
    /// silence at the pace of the clock.
    fn write_chunk(&mut self, chunk: &[i32], want: OutputFormat) -> usize {
        let frames = chunk.len() / usize::from(want.channels);
        if self.fmt.is_none() {
            let from = self.heard_until.unwrap_or_else(|| self.clock.monotonic());
            self.heard_until = Some(from + time_of(frames as u64, want.rate));
            return frames;
        }
        let rejoin = std::mem::take(&mut self.rejoin);
        let (taken, e) = match self.out.write(chunk) {
            Ok(f) if f == frames => {
                self.failures = 0;
                self.drain_until = None;
                self.found();
                self.xruns();
                return frames;
            }
            Ok(f) => (f, format!("short write, {f} of {frames} frames")),
            Err(e) => (0, e.to_string()),
        };
        self.out.close();
        self.fmt = None;
        self.pad -= rejoin.saturating_sub(taken as u64);
        self.lost(want, e);
        taken
    }

    /// Frames counted as written that would not be heard yet without a device.
    fn unheard(&self, rate: u32) -> u64 {
        self.heard_until.map_or(0, |t| {
            frames_in(t.saturating_duration_since(self.clock.monotonic()), rate)
        })
    }

    fn delay_frames(&mut self, rate: u32) -> Result<u64, AudioError> {
        if self.fmt.is_none() && self.timed {
            return Ok(self.unheard(rate));
        }
        self.out.delay_frames()
    }

    /// Frames held after the output, which its delay leaves out.
    fn unreported(&self, rate: u32) -> u64 {
        frames_in(Duration::from_millis(self.cfg.output_delay_ms.into()), rate)
    }

    /// Elapsed moves on with the clock while track audio is heard, up to the end of what the
    /// output holds of it: over silence or a skip written after it, while paused, or while the
    /// engine is stalled, until that audio has been heard. A write whose delay cannot be read
    /// leaves elapsed as it was: taking the delay as zero would claim the whole output heard,
    /// and LMS acts on a single STAT.
    fn update_elapsed(&mut self, rate: u32) {
        if self.fmt.is_none() && !self.timed {
            return;
        }
        self.delay_read = false;
        self.read_elapsed(rate);
        if self.delay_read {
            self.delay_warned = false;
        } else if !self.delay_warned {
            self.delay_warned = true;
            tracing::warn!("output delay unreadable: elapsed is held");
        }
    }

    fn read_elapsed(&mut self, rate: u32) {
        let Ok(delay) = self.delay_frames(rate) else {
            return;
        };
        self.delay_read = true;
        let ms = |frames: u64| u32::try_from(frames * 1000 / u64::from(rate)).unwrap_or(u32::MAX);
        let frames = self.timeline.elapsed(delay + self.unreported(rate));
        let pos = ms(frames);
        let now = self.clock.monotonic();
        if self.fmt.is_some() {
            self.heard_until = Some(now + time_of(delay, rate));
        }
        // The clock may have run elapsed on further than this update says: an output slower
        // than the clock, or a delay that drains slower than it (read by period, or holding
        // alarm frames written behind the stream). What a STAT may already have sent is held
        // until the audio catches up, then runs on: stopping it until the next update would
        // lag it by up to a chunk.
        let shown = self.status.elapsed_now(now);
        let caught_up = now + Duration::from_millis(u64::from(shown.saturating_sub(pos)));
        let running = self
            .timeline
            .running()
            .then(|| (caught_up, ms(frames + self.timeline.ahead())));
        self.status.start_clock(now);
        self.status.mark_elapsed(pos.max(shown), running);
        // Logged after the store: work between the read and the store widens the window in
        // which a STAT may step back.
        tracing::trace!(delay, pos, hold = shown.saturating_sub(pos), "elapsed");
    }

    fn xruns(&mut self) {
        let n = self.out.take_xruns();
        if n == 0 {
            return;
        }
        self.status.underruns.fetch_add(n, Relaxed);
        tracing::warn!(
            xruns = n,
            stream_fill = self.track.as_ref().map_or(0, |t| t.ring.available()),
            output_fill = self.playable() * 4,
            "output underrun"
        );
        self.emit(PlayerEvent::OutputUnderrun);
    }

    fn shape(&mut self, samples: &mut [i32], ch: usize) -> Result<(), String> {
        let replay = if self.equalize(samples, self.replay)? {
            UNITY
        } else {
            self.replay
        };
        apply_gain::<0>(samples, ch, &mut self.gain, self.target, self.ramp, replay);
        Ok(())
    }

    /// Before the volume, so that the limiter sees the same peaks at any volume. Returns whether
    /// `replay` has been applied; an error is a panic of the equalizer, which leaves `samples`
    /// usable and starts from silence at the next block.
    fn equalize(&mut self, samples: &mut [i32], replay: i64) -> Result<bool, String> {
        let Some(eq) = &mut self.eq else {
            return Ok(false);
        };
        // The filters follow what the output plays: their state is kept as long as the new
        // samples are heard right after the last ones, and an unreadable delay is an underrun.
        if std::mem::take(&mut self.gap) && self.out.delay_frames().unwrap_or(0) == 0 {
            eq.restart();
        }
        contain("equalizer", || eq.process(samples, replay)).inspect_err(|_| eq.restart())?;
        Ok(true)
    }

    /// The queue ran dry because the next track waits for the output to change format.
    fn switching(&self) -> bool {
        let next = self.track.as_ref().and_then(Track::format);
        next.is_some_and(|f| Some(f) != self.requested)
    }

    fn start_local(&mut self, sound: LocalSound) {
        let ch = usize::from(sound.channels);
        if sound.rate == 0
            || ch == 0
            || sound.samples.is_empty()
            || !sound.samples.len().is_multiple_of(ch)
        {
            tracing::warn!(
                rate = sound.rate,
                channels = ch,
                samples = sound.samples.len(),
                "alarm sound unusable"
            );
            return;
        }
        let target = self.under_limiter(sound.gain);
        let target = [target.left, target.right].map(|g| i64::from(g) << LOCAL_FRAC);
        let frames = i64::try_from(u128::from(sound.rate) * sound.ramp.as_millis() / 1000)
            .unwrap_or(i64::MAX)
            .max(1);
        // A new sound over a ringing one starts from the level already reached.
        let gain = self.local.as_ref().map_or([0; 2], |l| l.gain);
        let mixer_warned = self.local.as_ref().is_some_and(|l| l.mixer_warned);
        let ramp = [0, 1].map(|i| local_ramp(target[i] - gain[i], frames));
        self.local = Some(Local {
            format: OutputFormat {
                rate: sound.rate,
                channels: sound.channels,
            },
            samples: sound.samples,
            pos: 0,
            fallbacks: 0,
            listed: 0,
            gain,
            target,
            ramp,
            rest: 0,
            eq_warned: false,
            mixer_at: None,
            mixer_warned,
        });
        self.local_mixer();
        self.try_now();
    }

    fn local_volume(&mut self, g: Gain) {
        let g = self.under_limiter(g);
        let Some(l) = self.local.as_mut() else {
            return;
        };
        let short = (i64::from(l.format.rate) * i64::from(self.cfg.ramp_ms) / 1000).max(1);
        let to = [g.left, g.right].map(|g| i64::from(g) << LOCAL_FRAC);
        for (i, to) in to.into_iter().enumerate() {
            // A louder sound keeps the end of a rise not over yet; a quieter one is heard now.
            let left = if l.target[i] > l.gain[i] && to > l.gain[i] {
                l.left(i)
            } else {
                0
            };
            l.target[i] = to;
            l.ramp[i] = local_ramp(to - l.gain[i], left.max(short));
        }
    }

    fn local_mixer(&mut self) {
        // One that failed before, for the music too, would answer as if there were none.
        self.out.retry_hw_volume();
        let began = self.clock.monotonic();
        let set = self.out.set_hw_volume(Gain::UNITY);
        // Read after the try, which can be slow: the sound is written in between.
        let now = self.clock.monotonic();
        let took = now.saturating_duration_since(began);
        let slow = took > MIXER_SLOW;
        let Some(l) = self.local.as_mut() else {
            return;
        };
        l.mixer_at = (set.is_err() && !slow).then(|| now + MIXER_RETRY);
        match set {
            Ok(true) => {
                l.mixer_warned = false;
                tracing::info!(?took, "hardware volume set for the alarm sound");
            }
            Ok(false) => {}
            Err(e) if slow => {
                l.mixer_warned = true;
                tracing::warn!(
                    ?took,
                    "hardware volume for the alarm sound, not asked again before the output opens again: {e}"
                );
            }
            Err(e) => {
                if !std::mem::replace(&mut l.mixer_warned, true) {
                    tracing::warn!(?took, "hardware volume for the alarm sound: {e}");
                }
            }
        }
    }

    fn stop_local(&mut self) {
        if self.local.take().is_none() {
            return;
        }
        if self.fmt.is_some() && self.fmt != self.requested {
            self.out.close();
            self.fmt = None;
        }
        self.try_now();
        self.volume(self.volume);
    }

    // Loops the sound; a failing output is reopened after the same backoff as the stream's,
    // the alarm sound is never given up.
    fn play_local(&mut self) -> usize {
        let Some(want) = self.local.as_ref().map(|l| l.format) else {
            return 0;
        };
        if self.fmt != Some(want) {
            if self.fmt.take().is_some() {
                self.out.close();
            }
            match self.open_output(want) {
                Open::Ready => {
                    self.local_mixer();
                    if let Some(l) = self.local.as_mut() {
                        l.rest = 0;
                    }
                }
                Open::Later => return 0,
                Open::Format(got, e) => return self.local_fallback(Some(got), &e),
                Open::Refused(e) => return self.local_fallback(None, &e),
                Open::Device(e) => {
                    self.lost(want, e);
                    return 0;
                }
            }
        }
        let mixer_at = self.local.as_ref().and_then(|l| l.mixer_at);
        if mixer_at.is_some_and(|at| at <= self.clock.monotonic()) {
            self.local_mixer();
        }
        let ch = usize::from(want.channels);
        let n = self.cfg.chunk_frames.max(1) * ch;
        let mut chunk = std::mem::take(&mut self.chunk);
        let rest = self.local.as_ref().map_or(0, |l| l.rest);
        chunk.drain(..chunk.len().saturating_sub(rest));
        if let Some(l) = self.local.as_mut().filter(|_| rest == 0) {
            let mut pos = l.pos;
            while chunk.len() < n {
                let take = (n - chunk.len()).min(l.samples.len() - pos);
                chunk.extend_from_slice(&l.samples[pos..pos + take]);
                pos = (pos + take) % l.samples.len();
            }
        }
        if rest == 0 {
            // The alarm rings even without its equalizer.
            let shaped = self.equalize(&mut chunk, UNITY);
            if let Some(l) = self.local.as_mut() {
                if let Err(e) = shaped
                    && !std::mem::replace(&mut l.eq_warned, true)
                {
                    tracing::warn!("alarm sound: {e}");
                }
                apply_gain::<LOCAL_FRAC>(&mut chunk, ch, &mut l.gain, l.target, l.ramp, UNITY);
            }
        }
        let n = chunk.len();
        let written = self.out.write(&chunk);
        self.chunk = chunk;
        match written {
            Ok(frames) => {
                if let Some(l) = self.local.as_mut() {
                    l.pos = (l.pos + frames * ch) % l.samples.len();
                    l.rest = n.saturating_sub(frames * ch);
                }
                self.failures = 0;
                self.found();
                self.xruns();
                frames
            }
            Err(e) => {
                self.out.close();
                self.fmt = None;
                self.lost(want, e.to_string());
                0
            }
        }
    }

    /// A sound the output will not play would leave the alarm silent: the built-in beeps
    /// take its place, in the format the output offers, else at each rate of `rates` in turn,
    /// then in a common format.
    fn local_fallback(&mut self, offered: Option<OutputFormat>, e: &str) -> usize {
        self.found();
        let Some(l) = self.local.as_mut() else {
            return 0;
        };
        let rates = &self.cfg.rates;
        let next = offered.or_else(|| {
            let (at, f) = rates
                .iter()
                .map(|&rate| OutputFormat { rate, channels: 2 })
                .chain(COMMON_FORMATS)
                .enumerate()
                .skip(l.listed)
                .find(|(_, f)| *f != l.format)?;
            l.listed = at + 1;
            Some(f)
        });
        // Offered formats take tries too: an output that offers a new one at each open is
        // still given up on.
        let Some(format) = next.filter(|_| l.fallbacks <= rates.len() + COMMON_FORMATS.len())
        else {
            if self.failures == 0 {
                tracing::warn!("alarm sound output: {e}");
            }
            self.retry_later();
            return 0;
        };
        if l.fallbacks == 0 {
            tracing::warn!(
                rate = format.rate,
                channels = format.channels,
                "alarm sound refused by the output ({e}): playing the built-in one"
            );
        }
        l.fallbacks += 1;
        let rates = [l.format.rate, format.rate].map(|r| i64::from(r.max(1)));
        for i in 0..2 {
            let left = l.left(i).saturating_mul(rates[1]) / rates[0];
            l.ramp[i] = local_ramp(l.target[i] - l.gain[i], left.max(1));
        }
        l.format = format;
        l.samples = beeps(format);
        l.pos = 0;
        self.play_local()
    }

    fn stream_playing(&self) -> bool {
        self.state == Out::Playing && !self.queue.is_empty() && !self.starved
    }

    fn publish(&mut self) {
        let missing = self.missing.is_some();
        let held = self.holds();
        let s = &self.status;
        if held && !self.was_held && self.was_missing {
            s.asked_missing.fetch_add(1, Relaxed);
        }
        (self.was_missing, self.was_held) = (missing, held);
        s.output_missing.store(missing, Relaxed);
        s.output_held.store(held, Relaxed);
        let playing = self.stream_playing();
        s.stream_playing.store(playing, Relaxed);
        s.stream_audible.store(
            playing && !missing && (self.volume.left | self.volume.right) != 0,
            Relaxed,
        );
        s.output_fill.store(clamp_u32(self.playable() * 4), Relaxed);
        let fill = self.track.as_ref().map_or(0, |t| t.ring.available());
        s.stream_fill.store(clamp_u32(fill), Relaxed);
        let received =
            (self.track.as_ref()).is_none_or(|t| t.ring.ended() && s.stream_whole.load(Relaxed));
        s.stream_received.store(received, Relaxed);
    }

    pub fn output(&self) -> &O {
        &self.out
    }
}

/// Gain per frame to cover `d`. Rounded up, so the gain is reached within `frames` and never
/// stalls short of it.
fn local_ramp(d: i64, frames: i64) -> i64 {
    d.signum() * (d.abs() + frames - 1) / frames
}

/// Per-frame 16.16 gain, moving by `ramp` towards `target` without passing it, times the
/// 16.16 `replay` gain. A sample pushed past full scale is clipped. `gain`, `target` and `ramp`
/// have `FRAC` more bits, dropped at the product.
fn apply_gain<const FRAC: u32>(
    samples: &mut [i32],
    ch: usize,
    gain: &mut [i64; 2],
    target: [i64; 2],
    ramp: [i64; 2],
    replay: i64,
) {
    let mut frames = samples.chunks_mut(ch);
    while *gain != target {
        let Some(frame) = frames.next() else {
            return;
        };
        for i in 0..2 {
            if gain[i] != target[i] {
                let next = gain[i] + ramp[i];
                let past = (ramp[i] > 0 && next > target[i]) || (ramp[i] < 0 && next < target[i]);
                gain[i] = if past { target[i] } else { next };
            }
        }
        scale(frame, combined(gain.map(|g| g >> FRAC), replay));
    }
    let total = combined(gain.map(|g| g >> FRAC), replay);
    for frame in frames {
        scale(frame, total);
    }
}

fn combined(gain: [i64; 2], replay: i64) -> [i64; 2] {
    if replay == UNITY {
        gain
    } else {
        gain.map(|g| g.saturating_mul(replay).min(GAIN_MAX) >> 16)
    }
}

fn scale(frame: &mut [i32], total: [i64; 2]) {
    for (i, s) in frame.iter_mut().enumerate() {
        let g = total[i.min(1)];
        let v = (i64::from(*s) * g) >> 16;
        *s = i32::try_from(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0);
    }
}

/// The track's own rate when the output takes it; else the lowest accepted rate above it, so
/// that nothing is lost, else the highest.
pub(crate) fn target_rate(cfg: &EngineConfig, rate: u32) -> u32 {
    let rates = &cfg.rates;
    if !cfg.resample || rates.is_empty() || rates.contains(&rate) {
        return rate;
    }
    let above = rates.iter().copied().filter(|r| *r > rate).min();
    above
        .or_else(|| rates.iter().copied().max())
        .unwrap_or(rate)
}

fn period(start: &StreamStart, format: OutputFormat) -> usize {
    usize::from(start.transition_secs) * format.rate as usize
}

fn replay_gain(g: u32) -> i64 {
    if g == 0 { UNITY } else { i64::from(g) }
}

fn clamp_u32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

fn time_of(frames: u64, rate: u32) -> Duration {
    let ns = u128::from(frames) * 1_000_000_000 / u128::from(rate.max(1));
    Duration::from_nanos(u64::try_from(ns).unwrap_or(u64::MAX))
}

fn frames_in(d: Duration, rate: u32) -> u64 {
    u64::try_from(d.as_nanos() * u128::from(rate) / 1_000_000_000).unwrap_or(u64::MAX)
}
