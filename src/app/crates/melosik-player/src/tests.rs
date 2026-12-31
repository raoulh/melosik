use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, channel, sync_channel};
use std::time::{Duration, Instant};

use melosik_core::{
    EqSettings, Gain, PcmParams, PlayerCommand, PlayerEvent, StreamFormat, StreamStart, Transition,
};
use melosik_testkit::fake::MemoryOutput;
use melosik_testkit::pcm;

use crate::{Engine, EngineCommand, EngineConfig, EngineStatus, Step, StreamProducer, stream_ring};

mod boundaries;
mod codecs;
mod endless;
mod equalized;
mod failed_seams;
pub(crate) mod faulty;
mod gapless;
mod gaps;
mod he_aac;
mod headers;
mod hostile;
mod idle;
mod idle_edges;
mod invariants;
mod levels;
mod local;
mod missing_output;
mod mp4;
#[cfg(feature = "opus")]
mod opus;
#[cfg(feature = "opus")]
mod opus_hostile;
mod paced;
mod panics;
mod priming;
mod radio;
mod recovery;
mod resampling;
mod resampling_edges;
mod resampling_seams;
mod seek;
mod session;
mod sync;
mod sync_drift;
mod sync_drift_edges;
mod sync_edges;
mod sync_elapsed;
mod sync_pause;
mod third;
mod transitions;
mod transitions_edges;

const FLAC: &[u8] = include_bytes!("../tests/fixtures/sine.flac");
const WAV: &[u8] = include_bytes!("../tests/fixtures/sine.wav");
const AIFF: &[u8] = include_bytes!("../tests/fixtures/sine.aiff");
const RAW: &[u8] = include_bytes!("../tests/fixtures/sine.raw");
const MP3: &[u8] = include_bytes!("../tests/fixtures/sine.mp3");
const MP3_REFERENCE: &[u8] = include_bytes!("../tests/fixtures/sine.mp3.raw");
const MP3_32K: &[u8] = include_bytes!("../tests/fixtures/sine32.mp3");

/// The most the reader takes from a stream ahead of what it decodes.
const READ: usize = 2048;

struct Rig {
    engine: Engine<MemoryOutput>,
    out: MemoryOutput,
    events: Receiver<PlayerEvent>,
    status: Arc<EngineStatus>,
}

fn rig(cfg: EngineConfig, out: MemoryOutput) -> Rig {
    let (tx, events) = sync_channel(64);
    let status = Arc::new(EngineStatus::default());
    Rig {
        engine: Engine::new(out.clone(), cfg, status.clone(), tx),
        out,
        events,
        status,
    }
}

fn start(format: StreamFormat, autostart: bool) -> StreamStart {
    StreamStart {
        format,
        autostart,
        threshold: 4096,
        replay_gain: 0,
        transition: Transition::None,
        transition_secs: 0,
    }
}

fn raw_le() -> StreamFormat {
    StreamFormat::Pcm(PcmParams {
        bits: Some(16),
        rate: Some(44_100),
        channels: Some(2),
        big_endian: false,
    })
}

impl Rig {
    /// Opens a stream already holding `bytes`; the producer stays open if returned.
    fn stream(&mut self, s: StreamStart, bytes: &[u8], keep: bool) -> Option<StreamProducer> {
        let (mut p, c) = stream_ring(bytes.len().max(256 * 1024));
        p.write_all(bytes).unwrap();
        self.engine.handle(EngineCommand::Stream(s, c));
        keep.then_some(p)
    }

    /// Steps until `stop` is seen; the step bound turns a hang into a failure.
    fn until(&mut self, stop: &PlayerEvent) -> Vec<PlayerEvent> {
        self.until_match(|e| e == stop)
    }

    fn until_match(&mut self, stop: impl Fn(&PlayerEvent) -> bool) -> Vec<PlayerEvent> {
        let mut seen = Vec::new();
        for _ in 0..10_000 {
            self.engine.step();
            seen.extend(self.events.try_iter());
            if seen.iter().any(&stop) {
                return seen;
            }
        }
        panic!("the awaited event never came, saw {seen:?}");
    }

    /// Steps until the stream has `free` bytes of room, taking `most` bytes at a time from it.
    /// Every step has to write, whether it waits after that or not. Gives the number of steps.
    #[track_caller]
    fn feed(&mut self, p: &StreamProducer, free: usize, most: usize) -> usize {
        for n in 0..10_000 {
            let before = p.slots();
            if before >= free {
                return n;
            }
            let written = self.out.with(|o| o.samples.len());
            let step = self.engine.step();
            let waits = step == Step::Idle(Duration::from_millis(1));
            assert!(
                waits || matches!(step, Step::Wrote(_)),
                "{step:?} at {before}"
            );
            let wrote = self.out.with(|o| o.samples.len()) > written;
            assert!(wrote, "silent at {before}");
            let taken = p.slots() - before;
            assert!(taken <= most, "{taken} bytes taken at {before}");
        }
        panic!("the stream is not read any more");
    }

    fn cmd(&mut self, c: PlayerCommand) {
        self.engine.handle(EngineCommand::Player(c));
    }
}

fn is_output_failure(e: &PlayerEvent) -> bool {
    matches!(
        e,
        PlayerEvent::OutputRefused(_) | PlayerEvent::OutputLost(_)
    )
}

/// `RAW` repeated `n` times.
fn long(n: usize) -> Vec<u8> {
    RAW.iter().copied().cycle().take(RAW.len() * n).collect()
}

fn play_whole(format: StreamFormat, bytes: &[u8]) -> (Vec<i32>, Vec<PlayerEvent>) {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(format, true), bytes, false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    (r.out.samples(), ev)
}

#[test]
fn flac_output_is_bit_identical_to_the_source() {
    let (out, ev) = play_whole(StreamFormat::Flac, FLAC);
    assert_eq!(out, pcm::s16le(RAW));
    assert_eq!(
        ev,
        [
            PlayerEvent::TrackStarted,
            PlayerEvent::DecodeComplete,
            PlayerEvent::PlaybackEnded
        ]
    );
}

#[test]
fn wav_aiff_and_raw_pcm_are_bit_identical() {
    let want = pcm::s16le(RAW);
    let pcm = StreamFormat::Pcm(PcmParams::default());
    assert_eq!(play_whole(pcm, WAV).0, want);
    assert_eq!(play_whole(pcm, AIFF).0, want);
    assert_eq!(play_whole(raw_le(), RAW).0, want);
    let be: Vec<u8> = RAW
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|&[a, b]| [b, a])
        .collect();
    let fmt = StreamFormat::Pcm(PcmParams {
        big_endian: true,
        ..PcmParams::default()
    });
    assert_eq!(play_whole(fmt, &be).0, want);
}

#[test]
fn mp3_output_matches_another_decoder() {
    let (out, ev) = play_whole(StreamFormat::Mp3, MP3);
    let reference = pcm::s16le(MP3_REFERENCE);
    // Same length as the lame decode: the encoder delay and padding announced in the LAME tag
    // are trimmed, or a gapless album would click at every track change.
    assert_eq!(out.len(), reference.len());
    // lame rounds its output to 16 bits; symphonia keeps more, so they differ by less than
    // one 16-bit step.
    let max = pcm::max_abs_diff(&out, &reference).unwrap();
    assert!(max < 1 << 16, "differs by {max}, more than one 16-bit step");
    assert_eq!(
        ev,
        [
            PlayerEvent::TrackStarted,
            PlayerEvent::DecodeComplete,
            PlayerEvent::PlaybackEnded
        ]
    );
}

#[test]
fn wide_raw_pcm_keeps_every_bit() {
    let fmt = |bits| {
        StreamFormat::Pcm(PcmParams {
            bits: Some(bits),
            channels: Some(1),
            ..PcmParams::default()
        })
    };
    assert_eq!(
        play_whole(fmt(24), &[1, 2, 3, 4, 5, 6]).0,
        [0x0302_0100, 0x0605_0400]
    );
    assert_eq!(play_whole(fmt(32), &[1, 2, 3, 4]).0, [0x0403_0201]);
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(fmt(8), true), &[1, 2], false);
    r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    assert!(r.out.samples().is_empty());
}

#[test]
fn garbage_flac_is_a_decode_error() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(StreamFormat::Flac, true), &[0x55; 9000], false);
    r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    assert!(r.out.samples().is_empty());
}

#[test]
fn stalled_stream_reports_an_underrun_then_recovers() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let half = RAW.len() / 2;
    let mut p = r.stream(start(raw_le(), true), &RAW[..half], true).unwrap();
    // The first half plays out, then the output starves until the stream refills or ends.
    let ev = r.until(&PlayerEvent::StreamStarved);
    assert!(!ev.contains(&PlayerEvent::PlaybackEnded));
    assert_eq!(EngineStatus::get(&r.status.starvations), 1);
    assert_eq!(EngineStatus::get(&r.status.underruns), 0);
    // Still dry: the episode is reported once, not at every step.
    let mut more: Vec<_> = r.events.try_iter().collect();
    for _ in 0..50 {
        r.engine.step();
    }
    more.extend(r.events.try_iter());
    assert!(!more.contains(&PlayerEvent::StreamStarved), "{more:?}");
    assert_eq!(EngineStatus::get(&r.status.starvations), 1);
    p.write_all(&RAW[half..]).unwrap();
    drop(p);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert!(ev.contains(&PlayerEvent::DecodeComplete), "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn packet_bounds_cover_the_largest_packet_of_each_codec() {
    use symphonia::core::codecs::audio::AudioCodecParameters;
    use symphonia::core::codecs::audio::well_known::{
        CODEC_ID_AAC, CODEC_ID_ALAC, CODEC_ID_FLAC, CODEC_ID_MP2, CODEC_ID_OPUS,
        CODEC_ID_PCM_F64LE, CODEC_ID_PCM_S16LE,
    };

    use crate::decode::packet_bound;

    let mut p = AudioCodecParameters::new();
    p.for_codec(CODEC_ID_MP2);
    // Layer II at 384 kbit/s and 32 kHz, then at 160 kbit/s and 8 kHz.
    assert_eq!(packet_bound(&p, 2, 32_000), 1728 + 1 + 1024);
    assert_eq!(packet_bound(&p, 2, 8_000), 2880 + 1 + 1024);
    let mut p = AudioCodecParameters::new();
    p.for_codec(CODEC_ID_FLAC);
    assert_eq!(packet_bound(&p, 2, 44_100), 64 * 1024 + 1024);
    p.with_extra_data(vec![0; 34].into_boxed_slice());
    p.with_max_frames_per_packet(4608);
    assert_eq!(packet_bound(&p, 2, 44_100), 4608 * 2 * 4 + 1024);
    let mut info = [0u8; 34];
    info[7..10].copy_from_slice(&[0x01, 0x02, 0x03]);
    p.with_extra_data(info.into());
    assert_eq!(packet_bound(&p, 2, 44_100), 0x01_0203 + 1024);
    let mut p = AudioCodecParameters::new();
    p.for_codec(CODEC_ID_PCM_S16LE);
    assert_eq!(packet_bound(&p, 2, 44_100), 64 * 1024 + 1024);
    p.with_max_frames_per_packet(1152).with_bits_per_sample(16);
    assert_eq!(packet_bound(&p, 2, 44_100), 1152 * 2 * 4 + 1024);
    let mut p = AudioCodecParameters::new();
    p.for_codec(CODEC_ID_PCM_F64LE);
    p.with_max_frames_per_packet(1152).with_bits_per_sample(64);
    assert_eq!(packet_bound(&p, 1, 44_100), 1152 * 8 + 1024);
    let mut p = AudioCodecParameters::new();
    p.for_codec(CODEC_ID_AAC);
    assert_eq!(packet_bound(&p, 2, 44_100), 768 * 2 + 9 + 1024);
    let mut p = AudioCodecParameters::new();
    p.for_codec(CODEC_ID_ALAC);
    assert_eq!(packet_bound(&p, 2, 44_100), 64 * 1024 + 1024);
    // 4096 frames of 24 bits in 2 channels, the encoder saw at most 0x5000 bytes.
    let mut cookie = vec![0, 0, 0x10, 0, 0, 24, 0, 0, 0, 2, 0, 0, 0, 0, 0x50, 0];
    p.with_extra_data(cookie.clone().into());
    assert_eq!(packet_bound(&p, 2, 44_100), 4096 * 2 * 3 + 64 + 1024);
    cookie[12..16].copy_from_slice(&0x10_0000u32.to_be_bytes());
    let atoms = [
        &b"\0\0\0\x0cfrmaalac"[..],
        b"\0\0\0\x24alac\0\0\0\0",
        &cookie,
    ]
    .concat();
    p.with_extra_data(atoms.into());
    assert_eq!(packet_bound(&p, 2, 44_100), 0x10_0000 + 1024);
    p.with_extra_data(cookie[..10].into());
    assert_eq!(packet_bound(&p, 2, 44_100), 64 * 1024 + 1024);
    let mut p = AudioCodecParameters::new();
    p.for_codec(CODEC_ID_OPUS);
    // 48 frames of 1275 bytes with their lengths, per stream.
    assert_eq!(packet_bound(&p, 2, 48_000), 2 * 61_298 + 1024);
    assert_eq!(packet_bound(&p, 1, 48_000), 61_298 + 1024);
}

#[test]
fn a_stream_still_filling_is_not_starved() {
    let cfg = EngineConfig {
        restart_ms: 60_000,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(&FLAC[..9000]).unwrap();
    let head = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Flac, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    for _ in 0..200 {
        r.engine.step();
    }
    let mut ev: Vec<_> = r.events.try_iter().collect();
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(EngineStatus::get(&r.status.starvations), 0);
    // Not held back by the refill level of a starved output either.
    p.write_all(&FLAC[9000..]).unwrap();
    ev.extend(r.until(&PlayerEvent::TrackStarted));
    assert_eq!(ev, [PlayerEvent::TrackStarted]);
    for _ in 0..50 {
        r.engine.step();
    }
    assert!(!r.out.samples().is_empty());
    drop(p);
}

#[test]
fn a_low_bitrate_stream_plays_after_a_few_packets() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(256 * 1024);
    let head = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Mp3, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    let mut sent = 0;
    for piece in MP3_32K.chunks(256) {
        if r.out.samples().is_empty() {
            sent += piece.len();
        }
        p.write_all(piece).unwrap();
        for _ in 0..3 {
            r.engine.step();
        }
    }
    // 32 kbit/s is 4 KB a second: a 64 KB wait would hold the start for 16 s.
    assert!(sent <= 4096, "first sound after {sent} bytes");
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), play_whole(StreamFormat::Mp3, MP3_32K).0);
}

#[test]
fn the_flac_packet_bound_comes_from_streaminfo() {
    use crate::decode::{Decoder, Shared};

    let (mut p, c) = stream_ring(64 * 1024);
    p.write_all(FLAC).unwrap();
    drop(p);
    let mut dec = Decoder::open(StreamFormat::Flac, &Shared::new(c))
        .unwrap()
        .unwrap();
    // sine.flac declares a largest frame of 3050 bytes.
    assert_eq!(dec.packet_bound(), Ok(3050 + 1024));
}

/// Where frames 2 to 9 of `MP3` start.
const MP3_FRAMES: [usize; 8] = [1252, 1879, 2506, 3133, 3760, 4387, 5014, 5641];

/// `MP3` whose frames 2 to 9 are refused. They keep valid headers but their side info is a decode
/// error: a part2_3_length of 0 below scale factors that need bits. A main_data_begin of 0 keeps
/// the decoder from skipping them silently after the previous one failed.
fn corrupt_mp3() -> Vec<u8> {
    let mut bytes = MP3.to_vec();
    for at in MP3_FRAMES {
        assert_eq!(bytes[at..at + 2], [0xff, 0xfb]);
        let side = at + 4;
        bytes[side] = 0;
        bytes[side + 1] &= 0x7f;
        bytes[side + 2] &= 0xf0;
        bytes[side + 3] = 0;
        bytes[side + 6] |= 0x78;
    }
    bytes
}

#[test]
fn a_buffered_burst_of_corrupt_packets_is_skipped_two_per_step() {
    const RUN: usize = 300;
    let corrupt = corrupt_mp3();
    let [from, .., last, to] = MP3_FRAMES;
    let size = to - last;
    // Without the first frame, which tells the length of the track.
    let lead = MP3[from..to].repeat(43);
    let burst = corrupt[last..to].repeat(RUN);
    let bytes = [&lead[..], &burst, &MP3[from..to].repeat(2), &MP3[to..]].concat();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r
        .stream(start(StreamFormat::Mp3, true), &bytes, true)
        .unwrap();
    let first = p.slots() + lead.len();
    let mut ev = r.until(&PlayerEvent::TrackStarted);
    r.feed(&p, first - READ, usize::MAX);
    let mut steps = r.feed(&p, first + 2 * READ, usize::MAX);
    steps += r.feed(&p, first + burst.len() - 2 * size, 2 * size + READ);
    steps += r.feed(&p, first + burst.len() + READ, usize::MAX);
    assert!(steps >= RUN / 2, "{steps} steps");
    drop(p);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert!(
        !ev.iter().any(|e| matches!(e, PlayerEvent::DecodeError(_))),
        "{ev:?}"
    );
    assert_eq!(r.status.underruns.load(Relaxed), 0);
}

#[test]
fn a_burst_of_corrupt_packets_on_a_slow_stream_keeps_playing() {
    let bytes = corrupt_mp3();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(256 * 1024);
    let head = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Mp3, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    let mut ev = Vec::new();
    for piece in bytes.chunks(64) {
        p.write_all(piece).unwrap();
        for _ in 0..3 {
            r.engine.step();
        }
        ev.extend(r.events.try_iter());
    }
    drop(p);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert!(
        !ev.iter()
            .any(|e| matches!(e, PlayerEvent::DecodeError(_)) || is_output_failure(e)),
        "{ev:?}"
    );
    let (whole, _) = play_whole(StreamFormat::Mp3, &bytes);
    assert!(
        whole.len() <= play_whole(StreamFormat::Mp3, MP3).0.len() - MP3_FRAMES.len() * 1152 * 2
    );
    assert_eq!(r.out.samples(), whole);
}

#[test]
fn an_unrecognised_stream_is_not_parsed_again_until_it_grows() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(&FLAC[..64]).unwrap();
    let head = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Flac, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    r.engine.step();
    let empty = p.slots();
    p.write_all(&FLAC[64..65]).unwrap();
    for _ in 0..100 {
        r.engine.step();
    }
    assert_eq!(p.slots(), empty - 1, "parsed again after one byte");
    p.write_all(&FLAC[65..4096]).unwrap();
    r.engine.step();
    assert_eq!(p.slots(), empty);
    p.write_all(&FLAC[4096..]).unwrap();
    drop(p);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn starved_output_waits_for_a_refill_before_resuming() {
    let cfg = EngineConfig {
        output_buffer_bytes: 64 * 1024,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    let (mut p, c) = stream_ring(1024);
    r.engine
        .handle(EngineCommand::Stream(start(raw_le(), true), c));
    p.write_all(&RAW[..1024]).unwrap();
    r.until(&PlayerEvent::StreamStarved);
    let before = r.out.samples().len();
    p.write_all(&RAW[1024..1536]).unwrap();
    for _ in 0..50 {
        r.engine.step();
    }
    assert_eq!(
        r.out.samples().len(),
        before,
        "a small refill must not restart the output"
    );
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&RAW[..1536]));
}

#[test]
fn next_stream_starts_at_its_boundary() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), false), &RAW[..4000], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(raw_le(), true), &RAW[4000..8000], false);
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    let starts = ev
        .iter()
        .filter(|e| **e == PlayerEvent::TrackStarted)
        .count();
    assert_eq!(starts, 2, "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(&RAW[..8000]));
    assert!(r.status.elapsed_ms() > 0);
}

#[test]
fn format_change_waits_for_the_queue_to_drain() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), false), &RAW[..4000], false);
    r.until(&PlayerEvent::DecodeComplete);
    let mono = StreamFormat::Pcm(PcmParams {
        channels: Some(1),
        ..PcmParams::default()
    });
    r.stream(start(mono, true), &RAW[..4000], false);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
    assert_eq!(r.out.samples().len(), 2000 + 2000);
}

#[test]
fn without_autostart_the_output_waits_for_unpause() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), false), RAW, false);
    r.until(&PlayerEvent::DecoderReady);
    for _ in 0..20 {
        r.engine.step();
    }
    assert!(r.out.samples().is_empty());
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn pause_holds_the_output() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), true), RAW, false);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Pause);
    let held = r.out.samples().len();
    let mut last = r.engine.step();
    for _ in 0..20 {
        assert!(matches!(last, Step::Idle(_)), "{last:?}");
        last = r.engine.step();
    }
    assert_eq!(last, Step::Idle(Duration::from_millis(500)));
    assert_eq!(r.out.samples().len(), held);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn memory_stays_bounded_by_the_output_buffer() {
    let cfg = EngineConfig {
        output_buffer_bytes: 40_000,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.stream(start(raw_le(), false), &long(4), false);
    r.until(&PlayerEvent::DecoderReady);
    for _ in 0..100 {
        r.engine.step();
        assert!(EngineStatus::get(&r.status.output_fill) <= 40_000);
    }
    assert!(EngineStatus::get(&r.status.output_fill) > 30_000);
}

#[test]
fn every_stream_handed_is_counted_and_nothing_else() {
    let streams = |r: &Rig| EngineStatus::get(&r.status.streams);
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    assert_eq!(streams(&r), 0);
    let _p = r.stream(start(raw_le(), true), &long(4), true);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Pause);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Stop);
    assert_eq!(streams(&r), 1);
    let _p = r.stream(start(raw_le(), true), &long(4), true);
    assert_eq!(streams(&r), 2);
}

#[test]
fn only_a_stop_or_pause_of_a_playing_stream_counts_as_a_server_stop() {
    let stops = |r: &Rig| EngineStatus::get(&r.status.server_stops);
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let _p = r.stream(start(raw_le(), true), &long(4), true);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Flush);
    assert_eq!(stops(&r), 0, "a flush comes before the next track");
    let _p = r.stream(start(raw_le(), true), &long(4), true);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Pause);
    assert_eq!(stops(&r), 1);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Stop);
    assert_eq!(stops(&r), 2);

    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let _p = r.stream(start(raw_le(), true), &RAW[..RAW.len() / 2], true);
    r.until(&PlayerEvent::StreamStarved);
    r.cmd(PlayerCommand::Stop);
    assert_eq!(stops(&r), 0, "a starved stream was already silent");

    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), true), RAW, false);
    r.until(&PlayerEvent::PlaybackEnded);
    r.cmd(PlayerCommand::Stop);
    assert_eq!(
        stops(&r),
        0,
        "LMS stops the player after the last track too"
    );
}

#[test]
fn stop_and_flush_free_the_buffer_and_close_the_stream() {
    for (cmd, closes, discarded) in [
        (PlayerCommand::Stop, 1, false),
        (PlayerCommand::Discard, 1, true),
        (PlayerCommand::Flush, 0, false),
    ] {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        let p = r.stream(start(raw_le(), false), &long(4), true).unwrap();
        r.until(&PlayerEvent::DecoderReady);
        r.engine.step();
        assert!(EngineStatus::get(&r.status.output_fill) > 0);
        assert!(EngineStatus::get(&r.status.stream_size) > 0);
        r.cmd(cmd);
        r.engine.step();
        assert!(p.is_abandoned(), "the ring must be released");
        assert_eq!(p.discarded(), discarded);
        assert_eq!(EngineStatus::get(&r.status.output_fill), 0);
        assert_eq!(EngineStatus::get(&r.status.stream_fill), 0);
        assert_eq!(r.out.with(|o| o.closes), closes);
        r.cmd(PlayerCommand::Unpause { at: None });
        for _ in 0..5 {
            r.engine.step();
        }
        assert!(r.out.samples().is_empty());
        assert!(r.events.try_iter().all(|e| e != PlayerEvent::PlaybackEnded));
    }
}

#[test]
fn a_discard_marks_no_stream_but_the_one_it_drops() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::Discard);
    let first = r.stream(start(raw_le(), false), &long(4), true).unwrap();
    let second = r.stream(start(raw_le(), false), &long(4), true).unwrap();
    assert!(first.is_abandoned() && !first.discarded());
    r.cmd(PlayerCommand::Discard);
    assert!(second.is_abandoned() && second.discarded());

    let eight_bits = StreamFormat::Pcm(PcmParams {
        bits: Some(8),
        channels: Some(1),
        ..PcmParams::default()
    });
    let broken = r.stream(start(eight_bits, true), RAW, true).unwrap();
    r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    assert!(broken.is_abandoned() && !broken.discarded());
}

#[test]
fn a_stream_is_received_once_the_server_has_sent_it_whole() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let received = |r: &Rig| r.status.stream_received.load(Relaxed);
    r.engine.step();
    assert!(received(&r), "nothing to receive without a stream");
    let sender = r.stream(start(raw_le(), true), &long(4), true).unwrap();
    r.engine.step();
    assert!(!received(&r));
    r.status.stream_whole.store(true, Relaxed);
    r.engine.step();
    assert!(!received(&r), "its last bytes are not in the ring yet");
    drop(sender);
    r.engine.step();
    assert!(received(&r));
    r.until(&PlayerEvent::PlaybackEnded);
    assert!(received(&r));
}

#[test]
fn a_stream_cut_short_is_not_received() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), true), &long(2), false);
    r.engine.step();
    let (fill, size) = (&r.status.stream_fill, &r.status.stream_size);
    assert!(EngineStatus::get(fill) * 2 < EngineStatus::get(size));
    assert!(!r.status.stream_received.load(Relaxed));
    r.until(&PlayerEvent::PlaybackEnded);
    assert!(r.status.stream_received.load(Relaxed), "nothing is left");
}

#[test]
fn volume_is_applied_once_by_the_hardware_mixer() {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    let mut r = rig(EngineConfig::default(), out);
    r.cmd(PlayerCommand::Volume(Gain {
        left: 0x8000,
        right: 0x8000,
    }));
    r.stream(start(raw_le(), true), RAW, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn software_volume_ramps_without_a_jump() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::Volume(Gain {
        left: 0x8000,
        right: 0x4000,
    }));
    // The stream stays open, so that the volume changes while it plays.
    let dc: Vec<u8> = std::iter::repeat_n([0x00, 0x40], 2 * 22_050)
        .flatten()
        .collect();
    let p = r.stream(start(raw_le(), true), &dc, true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Volume(Gain::UNITY));
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    let s = r.out.samples();
    let full = 0x4000 << 16;
    assert_eq!(s[0], full / 2, "set before playback: no ramp");
    assert_eq!(s[1], full / 4);
    let left: Vec<i32> = s.iter().step_by(2).copied().collect();
    let biggest = left.windows(2).map(|w| w[1] - w[0]).max().unwrap();
    // 20 ms at 44.1 kHz is 882 frames: each frame moves the gain by 1/882 of the change.
    assert!(biggest <= full / 2 / 800, "jump of {biggest}");
    assert!(biggest > 0);
    assert_eq!(*left.last().unwrap(), full);
    assert_eq!(*s.last().unwrap(), full);
    r.cmd(PlayerCommand::SetEq(EqSettings));
}

#[test]
fn output_errors_are_reported() {
    let (mut narrow, mut broken) = (MemoryOutput::new(), MemoryOutput::new());
    narrow.rates = vec![48_000];
    broken.fail_writes = true;
    let mut r = rig(EngineConfig::default(), narrow);
    r.stream(start(raw_le(), true), RAW, false);
    r.until_match(|e| matches!(e, PlayerEvent::OutputRefused(_)));
    let mut r = rig(EngineConfig::default(), broken);
    r.stream(start(raw_le(), true), RAW, false);
    r.until_match(|e| matches!(e, PlayerEvent::OutputLost(_)));
}

#[test]
fn run_plays_commands_and_ends_with_the_channel() {
    let out = MemoryOutput::new();
    let (tx, events) = sync_channel(64);
    let engine = Engine::new(out.clone(), EngineConfig::default(), Arc::default(), tx);
    let (cmd_tx, cmd_rx) = std::sync::mpsc::sync_channel(4);
    let (done_tx, done) = channel();
    std::thread::spawn(move || {
        engine.run(&cmd_rx);
        let _ = done_tx.send(());
    });
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(RAW).unwrap();
    drop(p);
    cmd_tx
        .send(EngineCommand::Stream(start(raw_le(), true), c))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if events.recv_timeout(left).unwrap() == PlayerEvent::PlaybackEnded {
            break;
        }
    }
    cmd_tx
        .send(EngineCommand::Player(PlayerCommand::Stop))
        .unwrap();
    drop(cmd_tx);
    done.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(out.samples(), pcm::s16le(RAW));
    assert!(out.with(|o| o.closes) >= 1);
}

#[test]
fn a_full_event_queue_never_blocks_the_engine() {
    let (tx, events) = sync_channel(1);
    let status = Arc::new(EngineStatus::default());
    let mut engine = Engine::new(
        MemoryOutput::new(),
        EngineConfig::default(),
        status.clone(),
        tx,
    );
    let (mut p, c) = stream_ring(1024);
    p.write_all(&RAW[..1024]).unwrap();
    drop(p);
    engine.handle(EngineCommand::Stream(start(raw_le(), true), c));
    for _ in 0..20 {
        engine.step();
    }
    // The end of the stream and of playback are held, not lost; TrackStarted is dropped.
    assert_eq!(engine.step(), Step::Idle(Duration::from_millis(5)));
    assert_eq!(events.try_recv(), Ok(PlayerEvent::DecodeComplete));
    assert!(
        status
            .events_lost
            .load(std::sync::atomic::Ordering::Relaxed)
    );
    assert_eq!(EngineStatus::get(&status.events_dropped), 1);
    assert_eq!(engine.step(), Step::Idle(Duration::from_millis(500)));
    assert_eq!(events.try_recv(), Ok(PlayerEvent::PlaybackEnded));
    assert_eq!(engine.step(), Step::Idle(Duration::from_millis(500)));
    assert!(events.try_recv().is_err());
}

#[test]
fn a_decode_error_on_a_full_event_queue_is_sent_late() {
    let (tx, events) = sync_channel(1);
    let status = Arc::new(EngineStatus::default());
    let mut engine = Engine::new(
        MemoryOutput::new(),
        EngineConfig::default(),
        status.clone(),
        tx.clone(),
    );
    let (mut p, c) = stream_ring(1024);
    p.write_all(&RAW[..1024]).unwrap();
    drop(p);
    engine.handle(EngineCommand::Stream(start(StreamFormat::Flac, false), c));
    tx.send(PlayerEvent::DecoderReady).unwrap();
    for _ in 0..5 {
        engine.step();
    }
    assert_eq!(events.try_recv(), Ok(PlayerEvent::DecoderReady));
    engine.step();
    assert!(matches!(events.try_recv(), Ok(PlayerEvent::DecodeError(_))));
    assert_eq!(EngineStatus::get(&status.events_dropped), 0);
}

#[test]
fn a_refused_output_on_a_full_event_queue_is_sent_late() {
    let (tx, events) = sync_channel(1);
    let status = Arc::new(EngineStatus::default());
    let mut out = MemoryOutput::new();
    out.rates = vec![48_000];
    let mut engine = Engine::new(out, EngineConfig::default(), status.clone(), tx.clone());
    let (mut p, c) = stream_ring(1024);
    p.write_all(&RAW[..1024]).unwrap();
    engine.handle(EngineCommand::Stream(start(raw_le(), true), c));
    tx.send(PlayerEvent::DecoderReady).unwrap();
    drop(p);
    for _ in 0..5 {
        engine.step();
    }
    let mut seen = Vec::new();
    while let Ok(e) = events.try_recv() {
        seen.push(e);
        engine.step();
    }
    assert!(
        seen.iter()
            .any(|e| matches!(e, PlayerEvent::OutputRefused(_))),
        "{seen:?}"
    );
    assert_eq!(EngineStatus::get(&status.events_dropped), 0);
}

#[test]
fn events_to_a_gone_session_are_dropped_quietly() {
    let (tx, events) = sync_channel(1);
    drop(events);
    let status = Arc::new(EngineStatus::default());
    let mut engine = Engine::new(
        MemoryOutput::new(),
        EngineConfig::default(),
        status.clone(),
        tx,
    );
    let (mut p, c) = stream_ring(1024);
    p.write_all(&RAW[..1024]).unwrap();
    drop(p);
    engine.handle(EngineCommand::Stream(start(raw_le(), true), c));
    for _ in 0..20 {
        engine.step();
    }
    assert!(
        !status
            .events_lost
            .load(std::sync::atomic::Ordering::Relaxed)
    );
    assert_eq!(engine.output().samples(), pcm::s16le(&RAW[..1024]));
}

#[test]
fn a_read_never_waits_and_can_be_replayed() {
    use std::io::{ErrorKind, Read};
    let (mut p, mut c) = stream_ring(16);
    let mut buf = [0; 4];
    assert_eq!(c.read(&mut buf).unwrap_err().kind(), ErrorKind::WouldBlock);
    assert!(c.take_blocked());
    assert!(!c.take_blocked());
    assert_eq!(c.read(&mut []).unwrap(), 0);
    p.write_all(&[1, 2, 3, 4, 5, 6]).unwrap();
    c.keep(true);
    assert_eq!(c.read(&mut buf).unwrap(), 4);
    c.rewind();
    assert_eq!(c.read(&mut buf).unwrap(), 4);
    assert_eq!(buf, [1, 2, 3, 4]);
    assert_eq!(c.kept(), 4);
    c.rewind();
    c.keep(false);
    assert_eq!(c.read(&mut buf).unwrap(), 4);
    assert_eq!(c.kept(), 0);
    assert_eq!(c.read(&mut buf).unwrap(), 2);
    assert_eq!(buf[..2], [5, 6]);
    drop(p);
    assert_eq!(c.read(&mut buf).unwrap(), 0);
    assert!(!c.take_blocked());
}
