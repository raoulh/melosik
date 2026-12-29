use std::io;

use melosik_core::{Clock, LocalSound};

use super::boundaries::{about, logged, pcm_at};
use super::faulty::{
    AT_OPEN, IN_BOUND, IN_CONVERSION, IN_DECODE, IN_DROP, IN_EQUALIZER, LEVEL, PACKET, UNUSED, alaw,
};
use super::sync::clocked_with;
use super::transitions::{A, RATE, U, times, tone, tr};
use super::*;
use crate::decode::{Chain, Decoder, Shared};
use crate::decode_sound;
use crate::resample::Resampler;
use crate::{EqConfig, EqLimiter};

const NEXT: usize = 1500;
const ALARM: i32 = 0x1234 << 16;
const GIVEN_UP: &str = "rate conversion of a track given up";

/// Steps until `stop`, checking that elapsed only goes back where a track starts.
fn follow(r: &mut Rig, stop: impl Fn(&PlayerEvent) -> bool) -> Vec<PlayerEvent> {
    let mut seen = Vec::new();
    let mut last = r.status.elapsed_ms();
    for _ in 0..10_000 {
        r.engine.step();
        let new: Vec<_> = r.events.try_iter().collect();
        let now = r.status.elapsed_ms();
        assert!(
            now >= last || new.contains(&PlayerEvent::TrackStarted),
            "elapsed went from {last} to {now} on {new:?}"
        );
        last = now;
        seen.extend(new);
        if seen.iter().any(&stop) {
            return seen;
        }
    }
    panic!("the awaited event never came, saw {seen:?}");
}

fn alarm() -> LocalSound {
    LocalSound {
        rate: RATE,
        channels: 1,
        samples: vec![ALARM; 1000].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    }
}

/// The next track plays whole, without another decode error, then the alarm rings.
fn still_plays(r: &mut Rig) {
    r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::None, 0, 0)
        },
        &tone(A, NEXT),
        false,
    );
    let ev = follow(r, |e| *e == PlayerEvent::PlaybackEnded);
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert_eq!(decode_errors(&ev).len(), 0, "{ev:?}");
    assert!(r.out.samples().ends_with(&vec![times(A, U); NEXT]));
    rings(r);
}

fn rings(r: &mut Rig) {
    r.cmd(PlayerCommand::PlayLocal(alarm()));
    for _ in 0..3 {
        r.engine.step();
    }
    assert!(r.out.samples().ends_with(&[ALARM; 1000]));
}

fn decode_errors(ev: &[PlayerEvent]) -> Vec<&str> {
    ev.iter()
        .filter_map(|e| match e {
            PlayerEvent::DecodeError(e) => Some(e.as_str()),
            _ => None,
        })
        .collect()
}

/// The only decode error of `ev`.
fn decode_error(ev: &[PlayerEvent]) -> &str {
    let all = decode_errors(ev);
    assert_eq!(all.len(), 1, "{ev:?}");
    all[0]
}

fn wav(rate: u32) -> StreamStart {
    StreamStart {
        format: pcm_at(rate, 1),
        ..tr(Transition::None, 0, 0)
    }
}

/// Plays `bytes` until its decode error, which is returned.
fn fails(r: &mut Rig, s: StreamStart, bytes: &[u8]) -> String {
    r.stream(
        StreamStart {
            autostart: true,
            ..s
        },
        bytes,
        false,
    );
    let ev = follow(r, |e| matches!(e, PlayerEvent::DecodeError(_)));
    decode_error(&ev).to_owned()
}

#[test]
fn a_sound_decoder_of_the_test_build_plays_like_any_other() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(wav(RATE), &alaw(RATE, 3000, None), false);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), vec![LEVEL; 3000]);
}

#[test]
fn a_panic_at_the_opening_is_a_decode_error_and_the_next_track_plays() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (e, lines) = logged(|| fails(&mut r, wav(AT_OPEN), &alaw(AT_OPEN, 3000, None)));
    assert!(e.starts_with("pcm decoder panicked: "), "{e}");
    assert!(e.contains("faulty header"), "{e}");
    assert_eq!(about(&lines, "pcm decoder panicked").len(), 1);
    assert!(r.out.samples().is_empty());
    still_plays(&mut r);
}

#[test]
fn a_panic_over_the_size_of_the_next_packet_is_a_decode_error_and_the_next_track_plays() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let e = fails(&mut r, wav(IN_BOUND), &alaw(IN_BOUND, 3000, None));
    assert!(e.starts_with("pcm_alaw decoder panicked: "), "{e}");
    assert!(e.contains("faulty bound"), "{e}");
    assert!(r.out.samples().is_empty());
    still_plays(&mut r);
}

#[test]
fn a_panic_at_the_opening_of_a_dry_stream_is_final() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let bytes = alaw(AT_OPEN, 3000, None);
    let open = r.stream(wav(AT_OPEN), &bytes, true);
    let ev = r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    assert!(decode_error(&ev).contains("faulty header"));
    for _ in 0..10 {
        r.engine.step();
    }
    assert_eq!(r.events.try_iter().count(), 0, "said once");
    drop(open);
    still_plays(&mut r);
}

/// Opens a decoder whose drop panics, with a container reader that takes a dry ring for the end
/// of the stream: what it returned, and the panics of that drop.
fn open_dry(cap: usize) -> (Result<bool, String>, usize) {
    let format = pcm_at(UNUSED, 1);
    let bytes = alaw(UNUSED, 3000, None);
    let (mut p, c) = stream_ring(cap.max(bytes.len()));
    p.write_all(&bytes).unwrap();
    let src = Shared::new(c);
    let (got, lines) = logged(|| {
        let opened = Decoder::open_with(format, &src, |src| {
            let chain = Chain::probe(format, src);
            let end = io::copy(&mut src.clone(), &mut io::sink()).unwrap_err();
            assert_eq!(end.kind(), io::ErrorKind::WouldBlock);
            chain
        });
        opened.map(|d| d.is_some())
    });
    (got, about(&lines, "faulty drop, while being dropped").len())
}

#[test]
fn a_decoder_given_up_as_the_stream_runs_dry_may_panic_as_it_is_dropped() {
    assert_eq!(open_dry(1 << 16), (Ok(false), 1));
    let larger = "stream header larger than the stream buffer";
    assert_eq!(open_dry(0), (Err(larger.into()), 1));
}

#[test]
fn a_panic_in_a_track_ends_it_where_it_was_and_the_next_track_plays() {
    // In the middle, then at the last packet.
    for (at, whole) in [(5 * PACKET + 7, 5), (9 * PACKET, 9)] {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        let bytes = alaw(RATE, 9 * PACKET + 1, Some((at, IN_DECODE)));
        let (e, lines) = logged(|| fails(&mut r, wav(RATE), &bytes));
        assert_eq!(e, "pcm_alaw decoder panicked: faulty packet");
        assert_eq!(about(&lines, &e).len(), 1);
        still_plays(&mut r);
        let out = r.out.samples();
        let heard = out.iter().filter(|&&s| s == LEVEL).count();
        assert_eq!(heard, whole * PACKET, "what was decoded is played");
    }
}

#[test]
fn a_panic_during_a_crossfade_ends_it_and_the_next_track_plays() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(tr(Transition::None, 0, 0), &tone(A, 3000), false);
    r.until(&PlayerEvent::DecodeComplete);
    let bytes = alaw(RATE, 3000, Some((PACKET, IN_DECODE)));
    let s = StreamStart {
        format: pcm_at(RATE, 1),
        ..tr(Transition::Crossfade, 2, 0)
    };
    r.stream(s, &bytes, false);
    let ev = r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    assert!(decode_error(&ev).contains("faulty packet"));
    r.cmd(PlayerCommand::Unpause { at: None });
    still_plays(&mut r);
    let out = r.out.samples();
    assert_eq!(out[..1000], vec![times(A, U); 1000], "before the crossfade");
    assert_ne!(out[1000 + PACKET / 2], times(A, U), "the crossfade began");
}

#[test]
fn a_panic_as_the_decoder_is_dropped_leaves_its_track_whole() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let bytes = alaw(RATE, 3000, Some((10, IN_DROP)));
    let (_, lines) = logged(|| {
        r.stream(wav(RATE), &bytes, false);
        r.until(&PlayerEvent::DecodeComplete);
        r.cmd(PlayerCommand::Unpause { at: None });
        let ev = follow(&mut r, |e| *e == PlayerEvent::PlaybackEnded);
        assert!(!ev.iter().any(|e| matches!(e, PlayerEvent::DecodeError(_))));
    });
    assert_eq!(about(&lines, "faulty drop, while being dropped").len(), 1);
    assert_eq!(r.out.samples().len(), 3000);
    still_plays(&mut r);
}

#[test]
fn a_flush_over_a_decoder_that_panics_when_dropped_is_a_flush() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let open = r.stream(wav(RATE), &alaw(RATE, 60_000, Some((10, IN_DROP))), true);
    for _ in 0..5 {
        r.engine.step();
    }
    r.cmd(PlayerCommand::Flush);
    drop(open);
    r.events.try_iter().for_each(drop);
    still_plays(&mut r);
}

#[test]
fn an_alarm_due_during_the_failed_track_rings_at_once() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let bytes = alaw(RATE, 3000, Some((PACKET, IN_DECODE)));
    fails(&mut r, wav(RATE), &bytes);
    rings(&mut r);
}

fn converting(chunk_frames: usize) -> Rig {
    let cfg = EngineConfig {
        rates: vec![RATE],
        chunk_frames,
        ..EngineConfig::default()
    };
    let mut out = MemoryOutput::new();
    out.rates = vec![RATE];
    rig(cfg, out)
}

#[test]
fn a_panic_of_the_rate_conversion_is_a_decode_error_and_the_next_track_plays() {
    // Several chunks of the filter per packet: the failing step has already converted some.
    const CHUNK: usize = 384;
    let mut r = converting(CHUNK);
    let mut bytes = tone(A, 20_000);
    bytes.extend(tone(IN_CONVERSION, 20_000));
    let (e, lines) = logged(|| fails(&mut r, wav(1500), &bytes));
    assert_eq!(e, "rate conversion panicked: faulty conversion");
    let given_up = about(&lines, GIVEN_UP);
    assert_eq!(given_up.len(), 1);
    assert_eq!(given_up[0].level, tracing::Level::DEBUG, "already said");
    // The samples of the failed step were never converted: none may reach the output.
    still_plays(&mut r);
    // The bad run falls in the chunk that the clean samples leave unfinished.
    let mut clean = Vec::new();
    let mut filter = Resampler::new(1500, RATE, 1, CHUNK).unwrap();
    filter.push(&vec![times(A, U); 20_000], &mut clean).unwrap();
    assert!(clean.len() > 10_000);
    assert_eq!(
        r.out.samples().len(),
        clean.len() + NEXT + 3 * CHUNK,
        "what was converted before the panic is played, then the next track and the alarm"
    );
    let raw = times(IN_CONVERSION, U);
    assert!(!r.out.samples().contains(&raw));
}

#[test]
fn a_rate_conversion_failing_first_as_its_track_is_replaced_is_a_warning() {
    let mut r = converting(EngineConfig::default().chunk_frames);
    // Too few to fill the chunk of the filter: only giving up the track runs them.
    let bytes = tone(IN_CONVERSION, 100);
    let open = r.stream(wav(1500), &bytes, true);
    for _ in 0..5 {
        r.engine.step();
    }
    let (_, lines) = logged(|| r.stream(tr(Transition::None, 0, 0), &[], false));
    drop(open);
    let given_up = about(&lines, GIVEN_UP);
    assert_eq!(given_up.len(), 1);
    assert_eq!(given_up[0].level, tracing::Level::WARN);
    assert!(given_up[0].message.contains("faulty conversion"));
}

#[test]
fn an_alarm_sound_whose_decoder_panics_is_an_unusable_file() {
    for (rate, fault) in [(AT_OPEN, None), (RATE, Some((2 * PACKET, IN_DECODE)))] {
        let bytes = alaw(rate, 3 * PACKET, fault);
        let len = bytes.len();
        let e = decode_sound(std::io::Cursor::new(bytes), len, 1 << 20).unwrap_err();
        assert!(e.to_string().contains("panicked"), "{e}");
    }
    let bytes = alaw(RATE, PACKET, Some((3, IN_DROP)));
    let len = bytes.len();
    let (_, s) = decode_sound(std::io::Cursor::new(bytes), len, 1 << 20).unwrap();
    assert_eq!(s.len(), PACKET);
}

/// An equalizer that runs and changes nothing.
fn flat() -> EngineConfig {
    EngineConfig {
        eq: EqConfig {
            limiter: Some(EqLimiter {
                threshold_db: 0.0,
                release_ms: 100,
            }),
            ..EqConfig::default()
        },
        ..EngineConfig::default()
    }
}

#[test]
fn a_panic_of_the_equalizer_costs_the_track_and_the_next_one_plays() {
    let mut r = rig(flat(), MemoryOutput::new());
    let bytes = [tone(A, 3000), tone(IN_EQUALIZER, 3000)].concat();
    let error = fails(&mut r, tr(Transition::None, 0, 0), &bytes);
    assert!(error.starts_with("equalizer panicked: "), "{error}");
    let heard = r.out.samples();
    assert!(!heard.is_empty() && heard.iter().all(|&s| s == times(A, U)));
    still_plays(&mut r);
}

#[test]
fn a_panic_of_the_equalizer_does_not_silence_the_alarm() {
    let mut r = rig(flat(), MemoryOutput::new());
    let level = i32::from(IN_EQUALIZER) << 16;
    r.cmd(PlayerCommand::PlayLocal(LocalSound {
        samples: vec![level; 1000].into(),
        ..alarm()
    }));
    let ((), lines) = logged(|| {
        for _ in 0..3 {
            r.engine.step();
        }
    });
    assert!(r.out.samples().ends_with(&[level; 1000]));
    assert_eq!(about(&lines, "alarm sound: ").len(), 1, "one line per ring");
    assert!(
        r.events
            .try_iter()
            .all(|e| !matches!(e, PlayerEvent::DecodeError(_)))
    );
}

#[test]
fn the_equalizer_does_not_run_for_a_group_without_its_device() {
    let out = MemoryOutput::new();
    out.with(|o| o.failing_opens = usize::MAX);
    let (mut r, clock) = clocked_with(flat(), out);
    r.stream(tr(Transition::None, 0, 0), &tone(IN_EQUALIZER, 3000), false);
    r.until(&PlayerEvent::DecodeComplete);
    let at = clock.monotonic() + Duration::from_millis(50);
    r.cmd(PlayerCommand::Unpause { at: Some(at) });
    let mut seen = Vec::new();
    for _ in 0..100 {
        r.engine.step();
        clock.advance(Duration::from_millis(50));
        seen.extend(r.events.try_iter());
    }
    assert!(seen.contains(&PlayerEvent::PlaybackEnded), "{seen:?}");
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, PlayerEvent::DecodeError(_))),
        "{seen:?}"
    );
}
