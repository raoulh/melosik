use std::sync::{Mutex, OnceLock};

use melosik_core::LocalSound;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::NoSubscriber;
use tracing::{Dispatch, Event, Level, Metadata, Subscriber};

use super::gapless::{DOUBLE, HALF, halved, mono, s16, started, with_gain};
use super::*;

#[derive(Debug)]
pub(super) struct Line {
    pub(super) level: Level,
    pub(super) message: String,
    fields: Vec<(String, String)>,
}

impl Line {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Default)]
struct Collect(Vec<(String, String)>);

impl Visit for Collect {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0
            .push((field.name().to_string(), format!("{value:?}")));
    }
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<Line>>>);

impl Subscriber for Capture {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut c = Collect::default();
        event.record(&mut c);
        let at = c.0.iter().position(|(k, _)| k == "message");
        let message = at.map(|i| c.0.remove(i).1).unwrap_or_default();
        self.0.lock().unwrap().push(Line {
            level: *event.metadata().level(),
            message,
            fields: c.0,
        });
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

/// Runs `f` with a subscriber local to this thread, so parallel tests do not see each other.
pub(super) fn logged<T>(f: impl FnOnce() -> T) -> (T, Vec<Line>) {
    // While a single subscriber is registered, tracing asks the thread that first reaches a log
    // line whether anyone wants it and keeps the answer: a test running beside this one, without
    // a subscriber, would silence the line here too. A second one, never used, prevents that.
    static SECOND: OnceLock<Dispatch> = OnceLock::new();
    SECOND.get_or_init(|| Dispatch::new(NoSubscriber::default()));
    let cap = Capture::default();
    let out = tracing::subscriber::with_default(cap.clone(), f);
    let lines = std::mem::take(&mut *cap.0.lock().unwrap());
    (out, lines)
}

pub(super) fn about<'a>(lines: &'a [Line], what: &str) -> Vec<&'a Line> {
    lines.iter().filter(|l| l.message.contains(what)).collect()
}

const CHANGE: &str = "output format change";
const NOT_DRAINED: &str = "output still not drained";

pub(super) fn pcm_at(rate: u32, channels: u8) -> StreamFormat {
    StreamFormat::Pcm(PcmParams {
        bits: Some(16),
        rate: Some(rate),
        channels: Some(channels),
        big_endian: false,
    })
}

fn format_of(rate: u32, channels: u16) -> String {
    format!("OutputFormat {{ rate: {rate}, channels: {channels} }}")
}

/// What the output must carry for `bytes` played under `gain` (0 meaning unity).
fn scaled(bytes: &[u8], gain: u32) -> Vec<i32> {
    let g = if gain == 0 { 0x1_0000 } else { i64::from(gain) };
    pcm::s16le(bytes)
        .iter()
        .map(|&v| ((i64::from(v) * g) >> 16).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
        .collect()
}

/// Queues every track unplayed (decode only), then plays them from the first.
fn play_queued(r: &mut Rig, tracks: &[(StreamFormat, u32, &[u8])]) -> Vec<PlayerEvent> {
    let mut previous = None;
    for (format, gain, bytes) in tracks {
        r.stream(with_gain(*format, false, *gain), bytes, false);
        // Decoding the next track waits for the output to take the new format.
        let reached = match previous {
            Some(p) if p != *format => PlayerEvent::DecoderReady,
            _ => PlayerEvent::DecodeComplete,
        };
        r.until(&reached);
        previous = Some(*format);
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded)
}

#[test]
fn a_rate_change_logs_both_formats_once_and_nothing_else() {
    let (a, b) = (&RAW[..4000], &RAW[4000..8000]);
    let (r, lines) = logged(|| {
        let mut r = rig(chunked(100), MemoryOutput::new());
        let ev = play_queued(
            &mut r,
            &[(pcm_at(44_100, 2), 0, a), (pcm_at(48_000, 2), HALF, b)],
        );
        assert_eq!(started(&ev), 2, "{ev:?}");
        r
    });
    let change = about(&lines, CHANGE);
    assert_eq!(change.len(), 1, "{lines:?}");
    assert_eq!(change[0].level, Level::INFO);
    assert_eq!(change[0].field("from"), Some(format_of(44_100, 2).as_str()));
    assert_eq!(change[0].field("to"), Some(format_of(48_000, 2).as_str()));
    assert!(
        lines.iter().all(|l| l.level >= Level::INFO),
        "a clean change must not warn or fail: {lines:?}"
    );
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
    let mut want = scaled(a, 0);
    want.extend(scaled(b, HALF));
    assert_eq!(r.out.samples(), want);
}

#[test]
fn two_format_changes_in_a_row_reopen_twice_and_keep_each_gain() {
    let (a, b, c) = (&RAW[..4000], &RAW[4000..12_000], &RAW[12_000..16_000]);
    let (r, lines) = logged(|| {
        // A stream sent before the previous one is decoded replaces it, so each
        // change is requested only once the track before it is fully queued.
        let mut r = rig(chunked(100), MemoryOutput::new());
        r.stream(with_gain(pcm_at(44_100, 2), false, 0), a, false);
        r.until(&PlayerEvent::DecodeComplete);
        r.stream(with_gain(pcm_at(48_000, 2), false, HALF), b, false);
        r.until(&PlayerEvent::DecoderReady);
        r.cmd(PlayerCommand::Unpause { at: None });
        let mut ev = r.until(&PlayerEvent::DecodeComplete);
        r.stream(with_gain(pcm_at(44_100, 1), false, 0), c, false);
        ev.extend(r.until(&PlayerEvent::PlaybackEnded));
        assert_eq!(started(&ev), 3, "{ev:?}");
        r
    });
    let change = about(&lines, CHANGE);
    assert_eq!(change.len(), 2, "{lines:?}");
    let pairs: Vec<_> = change
        .iter()
        .map(|l| (l.field("from"), l.field("to")))
        .collect();
    let (fa, fb, fc) = (
        format_of(44_100, 2),
        format_of(48_000, 2),
        format_of(44_100, 1),
    );
    assert_eq!(
        pairs,
        [
            (Some(fa.as_str()), Some(fb.as_str())),
            (Some(fb.as_str()), Some(fc.as_str()))
        ]
    );
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (3, 2));
    let mut want = scaled(a, 0);
    want.extend(scaled(b, HALF));
    want.extend(scaled(c, 0));
    assert_eq!(r.out.samples(), want);
}

#[test]
fn an_output_that_never_drains_is_reopened_with_a_warning_naming_its_delay() {
    let (_, lines) = logged(|| {
        let cfg = EngineConfig {
            drain_ms: 0,
            ..EngineConfig::default()
        };
        let mut r = rig(cfg, MemoryOutput::new());
        r.out.with(|o| o.delay = 1);
        play_queued(
            &mut r,
            &[(raw_le(), 0, &RAW[..4000]), (mono(), 0, &RAW[..4000])],
        );
    });
    let warn = about(&lines, NOT_DRAINED);
    assert_eq!(warn.len(), 1, "{lines:?}");
    assert_eq!(warn[0].level, Level::WARN);
    assert_eq!(warn[0].field("delay"), Some("1"));
    assert_eq!(about(&lines, CHANGE).len(), 1, "{lines:?}");
}

#[test]
fn an_output_that_drains_in_time_is_reopened_without_a_warning() {
    let (_, lines) = logged(|| {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        r.stream(start(raw_le(), false), &RAW[..4000], false);
        r.until(&PlayerEvent::DecodeComplete);
        r.stream(start(mono(), true), &RAW[..4000], false);
        r.out.with(|o| o.delay = 441_000);
        r.cmd(PlayerCommand::Unpause { at: None });
        for _ in 0..50 {
            r.engine.step();
        }
        r.out.with(|o| o.delay = 0);
        r.until(&PlayerEvent::PlaybackEnded);
    });
    assert!(about(&lines, NOT_DRAINED).is_empty(), "{lines:?}");
    assert_eq!(about(&lines, CHANGE).len(), 1, "{lines:?}");
}

/// Steps once at a time and returns, for each `TrackStarted`, how many samples the output held
/// before the step that reported it.
pub(super) fn started_at(r: &mut Rig, tracks: usize) -> Vec<usize> {
    let mut at = Vec::new();
    for _ in 0..10_000 {
        let before = r.out.samples().len();
        r.engine.step();
        for ev in r.events.try_iter() {
            if ev == PlayerEvent::TrackStarted {
                at.push(before);
            }
        }
        if at.len() == tracks {
            return at;
        }
    }
    panic!("only {at:?} of {tracks} tracks started");
}

#[test]
fn a_track_starts_at_the_exact_end_of_the_previous_one() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    // Neither length is a multiple of a chunk (2048 samples).
    let (a, b, c) = (&RAW[..12_000], &RAW[12_000..30_000], &RAW[30_000..34_000]);
    for (bytes, gain) in [(a, 0), (b, HALF), (c, DOUBLE)] {
        r.stream(with_gain(raw_le(), false, gain), bytes, false);
        r.until(&PlayerEvent::DecodeComplete);
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    let at = started_at(&mut r, 3);
    assert_eq!(at, [0, 6000, 6000 + 9000]);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples().len(), 6000 + 9000 + 2000);
}

#[test]
fn tracks_shorter_than_a_chunk_and_the_threshold_each_keep_their_gain() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let tracks = [
        (s16(&[0x1000, -0x1000, 0x2000, -0x2000]), 0),
        (s16(&[0x3000, -0x3000]), HALF),
        (
            s16(&[0x1111, -0x1111, 0x2222, -0x2222, 0x0333, -0x0333]),
            DOUBLE,
        ),
        (s16(&[0x0404, 0x0505]), 0x1_8000),
    ];
    let mut want = Vec::new();
    for (bytes, gain) in &tracks {
        r.stream(with_gain(raw_le(), false, *gain), bytes, false);
        r.until(&PlayerEvent::DecodeComplete);
        want.extend(scaled(bytes, *gain));
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    let at = started_at(&mut r, 4);
    assert_eq!(at, [0, 4, 6, 12]);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_boundary_inside_a_long_queue_splits_the_chunk_in_two_gains() {
    let cfg = EngineConfig {
        chunk_frames: 100,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    // 2020 samples: the last chunk of the first track holds 20 of them.
    let (a, b) = (&RAW[..4040], &RAW[4040..8040]);
    let ev = play_queued(&mut r, &[(raw_le(), 0, a), (raw_le(), HALF, b)]);
    assert_eq!(started(&ev), 2, "{ev:?}");
    let mut want = scaled(a, 0);
    want.extend(scaled(b, HALF));
    assert_eq!(r.out.samples(), want);
}

pub(super) fn chunked(chunk_frames: usize) -> EngineConfig {
    EngineConfig {
        chunk_frames,
        ..EngineConfig::default()
    }
}

/// Elapsed time right after the step that reports the second `TrackStarted`.
fn elapsed_at_the_second_track(delay: u64) -> u32 {
    let mut r = rig(chunked(100), MemoryOutput::new());
    r.out.with(|o| o.delay = delay);
    for autostart in [false, true] {
        r.stream(start(raw_le(), autostart), &RAW[..8000], false);
        if !autostart {
            r.until(&PlayerEvent::DecodeComplete);
        }
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    started_at(&mut r, 2);
    r.status.elapsed_ms()
}

#[test]
fn elapsed_time_is_one_chunk_not_a_sum_right_after_the_boundary() {
    assert_eq!(elapsed_at_the_second_track(0), 100 * 1000 / 44_100);
}

#[test]
fn elapsed_time_subtracts_the_output_delay_without_going_negative() {
    assert_eq!(elapsed_at_the_second_track(50), 50 * 1000 / 44_100);
    assert_eq!(elapsed_at_the_second_track(5_000), 0);
}

fn through(bytes: &[u8], gain: u32) -> Vec<i32> {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(with_gain(raw_le(), true, gain), bytes, false);
    r.until(&PlayerEvent::PlaybackEnded);
    r.out.samples()
}

#[test]
fn a_gain_of_exactly_one_is_bit_identical_to_none() {
    assert_eq!(through(&RAW[..8000], 0x1_0000), pcm::s16le(&RAW[..8000]));
    assert_eq!(through(&RAW[..8000], 0x1_0000), through(&RAW[..8000], 0));
}

#[test]
fn a_gain_just_above_one_adds_its_fraction() {
    let bytes = s16(&[0x7000, -0x7000]);
    assert_eq!(through(&bytes, 0x1_0001), [0x7000_7000, -0x7000_7000]);
}

#[test]
fn the_smallest_gain_keeps_the_sign_and_the_low_bits() {
    let bytes = s16(&[0x7fff, -0x8000, 1, -1]);
    assert_eq!(through(&bytes, 1), [0x7fff, -0x8000, 1, -1]);
}

#[test]
fn the_largest_value_below_full_scale_does_not_wrap() {
    let bytes = s16(&[0x4000, -0x4000]);
    assert_eq!(through(&bytes, 0x1_ffff), [0x7fff_c000, -0x7fff_c000]);
    assert_eq!(through(&bytes, 0x2_0000), [i32::MAX, i32::MIN]);
}

#[test]
fn an_enormous_gain_clips_every_non_zero_sample_and_leaves_silence() {
    let bytes = s16(&[0, 1, -1, 0]);
    // The combined gain is capped at i32::MAX, so a negative peak stops one short of i32::MIN.
    assert_eq!(through(&bytes, u32::MAX), [0, i32::MAX, -i32::MAX, 0]);
}

#[test]
fn the_alarm_sound_stays_at_its_own_level_whatever_the_replay_gain() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r
        .stream(with_gain(raw_le(), true, u32::MAX), &long(4), true)
        .unwrap();
    r.until(&PlayerEvent::TrackStarted);
    let level = 0x6000 << 16;
    r.cmd(PlayerCommand::PlayLocal(LocalSound {
        rate: 22_050,
        channels: 1,
        samples: vec![level; 1000].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    }));
    let before = r.out.samples().len();
    for _ in 0..4 {
        r.engine.step();
    }
    let s = r.out.samples();
    assert!(s.len() > before);
    assert!(
        s[before..].iter().all(|&v| v == level),
        "{:?}",
        &s[before..][..4]
    );
    drop(p);
}

#[test]
fn the_stream_resumes_under_its_replay_gain_after_the_alarm_sound() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r
        .stream(with_gain(raw_le(), true, HALF), &long(4), true)
        .unwrap();
    r.until(&PlayerEvent::TrackStarted);
    let before = r.out.samples().len();
    r.cmd(PlayerCommand::PlayLocal(LocalSound {
        rate: 22_050,
        channels: 1,
        samples: vec![0x2000 << 16; 1000].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    }));
    for _ in 0..4 {
        r.engine.step();
    }
    let alarm_end = r.out.samples().len();
    r.cmd(PlayerCommand::StopLocal);
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    let s = r.out.samples();
    let mut stream = s[..before].to_vec();
    stream.extend_from_slice(&s[alarm_end..]);
    assert_eq!(stream, halved(&long(4)));
}

#[test]
fn a_gain_does_not_outlive_the_stop_that_cut_its_track() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(with_gain(raw_le(), true, HALF), &long(4), true);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Stop);
    r.stream(with_gain(raw_le(), true, 0), &RAW[..4000], false);
    r.until(&PlayerEvent::PlaybackEnded);
    let s = r.out.samples();
    assert_eq!(s[s.len() - 2000..], pcm::s16le(&RAW[..4000])[..]);
}

#[test]
fn a_flush_forgets_the_queued_boundaries_and_their_gains() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    for gain in [HALF, DOUBLE] {
        r.stream(with_gain(raw_le(), false, gain), &RAW[..4000], false);
        r.until(&PlayerEvent::DecodeComplete);
    }
    r.cmd(PlayerCommand::Flush);
    r.stream(with_gain(raw_le(), true, 0), &RAW[..4000], false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 1, "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(&RAW[..4000]));
}

#[test]
fn queuing_more_streams_than_the_engine_remembers_merges_the_oldest_and_warns() {
    let gains = [
        0, HALF, DOUBLE, 0x4000, 0x1_8000, HALF, DOUBLE, 0x2000, 0x3_0000,
    ];
    let (r, lines) = logged(|| {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        let tracks: Vec<_> = gains
            .iter()
            .enumerate()
            .map(|(i, &g)| (raw_le(), g, &RAW[i * 400..(i + 1) * 400]))
            .collect();
        let ev = play_queued(&mut r, &tracks);
        assert_eq!(started(&ev), 8, "{ev:?}");
        r
    });
    let warn = about(&lines, "oldest is merged");
    assert_eq!(warn.len(), 1, "{lines:?}");
    assert_eq!(warn[0].level, Level::WARN);
    let mut want = Vec::new();
    for (i, &g) in gains.iter().enumerate() {
        want.extend(scaled(&RAW[i * 400..(i + 1) * 400], g));
    }
    assert_eq!(r.out.samples(), want);
}

#[test]
fn eight_queued_streams_are_all_remembered() {
    let (_, lines) = logged(|| {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        let tracks: Vec<_> = (0..8)
            .map(|i| (raw_le(), HALF, &RAW[i * 400..(i + 1) * 400]))
            .collect();
        let ev = play_queued(&mut r, &tracks);
        assert_eq!(started(&ev), 8, "{ev:?}");
    });
    assert!(about(&lines, "oldest is merged").is_empty(), "{lines:?}");
}

#[test]
fn real_flac_tracks_play_back_to_back_without_a_gap() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let ev = play_queued(
        &mut r,
        &[
            (StreamFormat::Flac, 0, FLAC),
            (StreamFormat::Flac, HALF, FLAC),
        ],
    );
    assert_eq!(started(&ev), 2, "{ev:?}");
    let mut want = pcm::s16le(RAW);
    want.extend(halved(RAW));
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_channel_change_is_a_format_change() {
    let (a, b) = (&RAW[..4000], &RAW[4000..8000]);
    let (r, lines) = logged(|| {
        let mut r = rig(chunked(100), MemoryOutput::new());
        let ev = play_queued(
            &mut r,
            &[(pcm_at(44_100, 2), 0, a), (pcm_at(44_100, 1), HALF, b)],
        );
        assert_eq!(started(&ev), 2, "{ev:?}");
        r
    });
    let change = about(&lines, CHANGE);
    assert_eq!(change.len(), 1, "{lines:?}");
    assert_eq!(change[0].field("from"), Some(format_of(44_100, 2).as_str()));
    assert_eq!(change[0].field("to"), Some(format_of(44_100, 1).as_str()));
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
}

#[test]
fn the_first_open_and_same_format_tracks_log_no_format_change() {
    let (a, b) = (&RAW[..4000], &RAW[4000..8000]);
    let (r, lines) = logged(|| {
        let mut r = rig(chunked(100), MemoryOutput::new());
        let ev = play_queued(
            &mut r,
            &[(pcm_at(44_100, 2), 0, a), (pcm_at(44_100, 2), HALF, b)],
        );
        assert_eq!(started(&ev), 2, "{ev:?}");
        r
    });
    assert!(about(&lines, CHANGE).is_empty(), "{lines:?}");
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 0));
}
