use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;

use super::*;
use crate::decode::{Decoder, Progress, Shared};
use melosik_hal::{AudioError, AudioOutput, OutputFormat};

#[derive(Default)]
struct Log {
    samples: Vec<i32>,
    volumes: Vec<Gain>,
    closes: u32,
    xruns: u32,
    delay: Option<u64>,
    hw: bool,
}

/// An output the engine only reaches through `Box<dyn AudioOutput>`.
struct Probe(Arc<Mutex<Log>>);

impl AudioOutput for Probe {
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError> {
        Ok(wanted)
    }
    fn write(&mut self, samples: &[i32]) -> Result<usize, AudioError> {
        let mut l = self.0.lock().unwrap();
        l.samples.extend_from_slice(samples);
        Ok(samples.len() / 2)
    }
    fn delay_frames(&mut self) -> Result<u64, AudioError> {
        let l = self.0.lock().unwrap();
        l.delay.ok_or(AudioError::NotOpen)
    }
    fn set_hw_volume(&mut self, gain: Gain) -> Result<bool, AudioError> {
        let mut l = self.0.lock().unwrap();
        l.volumes.push(gain);
        Ok(l.hw)
    }
    fn close(&mut self) {
        self.0.lock().unwrap().closes += 1;
    }
    fn take_xruns(&mut self) -> u32 {
        std::mem::take(&mut self.0.lock().unwrap().xruns)
    }
}

struct Boxed {
    engine: Engine<Box<dyn AudioOutput>>,
    log: Arc<Mutex<Log>>,
    events: Receiver<PlayerEvent>,
    status: Arc<EngineStatus>,
}

fn boxed(delay: Option<u64>) -> Boxed {
    let log = Arc::new(Mutex::new(Log {
        delay,
        ..Log::default()
    }));
    let (tx, events) = sync_channel(64);
    let status = Arc::new(EngineStatus::default());
    let out: Box<dyn AudioOutput> = Box::new(Probe(log.clone()));
    Boxed {
        engine: Engine::new(out, EngineConfig::default(), status.clone(), tx),
        log,
        events,
        status,
    }
}

impl Boxed {
    fn play_raw(&mut self) -> Vec<PlayerEvent> {
        let (mut p, c) = stream_ring(256 * 1024);
        p.write_all(RAW).unwrap();
        drop(p);
        self.engine
            .handle(EngineCommand::Stream(start(raw_le(), true), c));
        let mut seen = Vec::new();
        for _ in 0..10_000 {
            self.engine.step();
            seen.extend(self.events.try_iter());
            if seen.contains(&PlayerEvent::PlaybackEnded) {
                return seen;
            }
        }
        panic!("playback never ended, saw {seen:?}");
    }
}

fn raw_frames() -> u64 {
    (RAW.len() / 4) as u64
}

#[test]
fn elapsed_time_excludes_the_frames_still_in_the_device() {
    let d = 1000;
    let mut b = boxed(Some(d));
    b.play_raw();
    let want = (raw_frames() - d) * 1000 / 44_100;
    assert_eq!(u64::from(b.status.elapsed_ms.load(Relaxed)), want);
    assert_eq!(b.log.lock().unwrap().samples, pcm::s16le(RAW));
}

#[test]
fn elapsed_time_never_goes_below_zero() {
    let mut b = boxed(Some(raw_frames() + 5000));
    b.play_raw();
    assert_eq!(b.status.elapsed_ms.load(Relaxed), 0);
}

#[test]
fn elapsed_time_counts_every_frame_when_the_delay_is_unknown() {
    let mut b = boxed(None);
    b.play_raw();
    assert_eq!(
        u64::from(b.status.elapsed_ms.load(Relaxed)),
        raw_frames() * 1000 / 44_100
    );
}

#[test]
fn boxed_outputs_forward_every_call() {
    let mut direct: Box<dyn AudioOutput> = Box::new(Probe(boxed(Some(7)).log));
    assert_eq!(direct.delay_frames().unwrap(), 7);
    let mut b = boxed(Some(0));
    b.log.lock().unwrap().hw = true;
    let half = Gain {
        left: 0x8000,
        right: 0x8000,
    };
    b.engine
        .handle(EngineCommand::Player(PlayerCommand::Volume(half)));
    b.log.lock().unwrap().xruns = 3;
    b.play_raw();
    {
        let l = b.log.lock().unwrap();
        assert!(!l.volumes.is_empty() && l.volumes.iter().all(|v| *v == half));
        assert_eq!(
            l.samples,
            pcm::s16le(RAW),
            "the hardware mixer owns the gain"
        );
    }
    assert_eq!(b.status.underruns.load(Relaxed), 3);
    b.engine.handle(EngineCommand::Player(PlayerCommand::Stop));
    assert_eq!(b.log.lock().unwrap().closes, 1);
}

#[test]
fn step_reports_the_frames_it_wrote() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), true), RAW, false);
    let mut total = 0;
    let mut idle = 0;
    for _ in 0..10_000 {
        match r.engine.step() {
            Step::Wrote(n) => {
                assert!(n > 0);
                total += n;
            }
            Step::Idle(_) => {
                idle += 1;
                if total > 0 {
                    break;
                }
            }
        }
    }
    assert_eq!(total * 2, r.out.samples().len());
    assert!(idle >= 1, "nothing to do once the track is out");
}

#[test]
fn pause_while_waiting_does_not_stop_the_track_from_starting() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let mut p = r.stream(start(raw_le(), true), &RAW[..1000], true).unwrap();
    for _ in 0..5 {
        r.engine.step();
    }
    assert!(r.out.samples().is_empty(), "below the threshold: waiting");
    r.cmd(PlayerCommand::Pause);
    p.write_all(&RAW[1000..]).unwrap();
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

/// A ring of `cap` bytes holding `bytes`, the producer returned when it stays open.
fn small_ring(r: &mut Rig, cap: usize, bytes: &[u8], keep: bool) -> Option<StreamProducer> {
    let (mut p, c) = stream_ring(cap);
    p.write_all(bytes).unwrap();
    r.engine
        .handle(EngineCommand::Stream(start(StreamFormat::Flac, true), c));
    keep.then_some(p)
}

/// Offset of the first FLAC frame in the fixture (the metadata blocks are padded).
const FLAC_FIRST_FRAME: usize = 8304;

#[test]
fn a_flac_stream_cut_mid_frame_ends_the_track_with_the_audio_before_it() {
    for cut in [
        FLAC_FIRST_FRAME + 1500,
        FLAC.len() / 2 + 3000,
        FLAC.len() - 7,
    ] {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        small_ring(&mut r, 256 * 1024, &FLAC[..cut], false);
        let ev = r.until(&PlayerEvent::PlaybackEnded);
        assert!(
            ev.contains(&PlayerEvent::DecodeComplete),
            "cut at {cut}: {ev:?}"
        );
        let got = r.out.samples();
        assert_eq!(got, pcm::s16le(RAW)[..got.len()], "cut at {cut}");
        assert_eq!(
            got.is_empty(),
            cut < FLAC_FIRST_FRAME + 3050,
            "cut at {cut}"
        );
    }
}

#[test]
fn a_flac_stream_cut_inside_its_header_is_a_decode_error() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    small_ring(&mut r, 256 * 1024, &FLAC[..FLAC_FIRST_FRAME / 2], false);
    let ev = r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    assert!(!ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
}

#[test]
fn a_decoder_that_runs_dry_inside_a_packet_is_an_error_not_an_end() {
    let (mut p, c) = stream_ring(32 * 1024);
    p.write_all(&FLAC[..FLAC_FIRST_FRAME + 1500]).unwrap();
    let src = Shared::new(c);
    let mut d = Decoder::open(StreamFormat::Flac, &src)
        .unwrap()
        .expect("the header is whole");
    let mut out = Vec::new();
    let err = loop {
        match d.decode(&mut out) {
            Ok(Progress::Samples) => out.clear(),
            Ok(_) => panic!("a short stream is not an end"),
            Err(e) => break e,
        }
    };
    assert!(err.contains("ran dry"), "{err}");
    drop(p);
}

#[test]
fn a_replayed_read_continues_into_the_bytes_that_arrived_since() {
    use std::io::Read;
    let (mut p, mut c) = stream_ring(16);
    p.write_all(&[1, 2, 3]).unwrap();
    c.keep(true);
    let mut buf = [0; 8];
    assert_eq!(c.read(&mut buf).unwrap(), 3);
    assert!(c.read(&mut buf).is_err());
    c.rewind();
    p.write_all(&[4, 5]).unwrap();
    assert_eq!(c.read(&mut buf).unwrap(), 3, "the kept prefix first");
    assert_eq!(buf[..3], [1, 2, 3]);
    assert_eq!(c.read(&mut buf).unwrap(), 2);
    assert_eq!(buf[..2], [4, 5]);
    assert_eq!(c.kept(), 5);
}

#[test]
fn a_flush_drops_the_events_held_for_the_old_stream() {
    let (tx, events) = sync_channel(1);
    let status = Arc::new(EngineStatus::default());
    let mut engine = Engine::new(MemoryOutput::new(), EngineConfig::default(), status, tx);
    let (mut p, c) = stream_ring(1024);
    p.write_all(&RAW[..1024]).unwrap();
    drop(p);
    engine.handle(EngineCommand::Stream(start(raw_le(), true), c));
    for _ in 0..20 {
        engine.step();
    }
    engine.handle(EngineCommand::Player(PlayerCommand::Flush));
    let mut seen: Vec<PlayerEvent> = events.try_iter().collect();
    for _ in 0..10 {
        engine.step();
        seen.extend(events.try_iter());
    }
    assert!(!seen.contains(&PlayerEvent::PlaybackEnded), "{seen:?}");
}
