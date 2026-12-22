//! Tracks converted through one filter, one of them failing: the frames that the filter holds
//! belong to the track before, and the next track still starts where its audio does.

use super::boundaries::pcm_at;
use super::faulty::{IN_CONVERSION, IN_DECODE, LEVEL, PACKET, REFUSED, alaw};
use super::gapless::{HALF, started, with_gain};
use super::transitions::{A, tone};
use super::*;

const FROM: u32 = 44_100;
const TO: u32 = 48_000;
/// What `LEVEL` is made from, as a 16-bit sample.
const LOUD: i16 = (LEVEL >> 16) as i16;
/// Frames that the filter rings on each side of a seam.
const EDGE: usize = 600;

fn converting() -> Rig {
    let cfg = EngineConfig {
        rates: vec![TO],
        ..EngineConfig::default()
    };
    let mut out = MemoryOutput::new();
    out.rates = vec![TO];
    rig(cfg, out)
}

fn at(rate: u32, replay_gain: u32) -> StreamStart {
    with_gain(pcm_at(rate, 1), false, replay_gain)
}

fn converted(frames: usize) -> usize {
    (frames * TO as usize + FROM as usize / 2) / FROM as usize
}

fn is_error(e: &PlayerEvent) -> bool {
    matches!(e, PlayerEvent::DecodeError(_))
}

fn all_near(samples: &[i32], level: i32) -> bool {
    !samples.is_empty() && samples.iter().all(|s| (s - level).abs() < 1 << 20)
}

/// Output length as each track starts, up to the end of playback.
fn starts(r: &mut Rig) -> Vec<usize> {
    let mut at = Vec::new();
    for _ in 0..10_000 {
        let before = r.out.samples().len();
        r.engine.step();
        let ev: Vec<_> = r.events.try_iter().collect();
        at.extend(vec![before; started(&ev)]);
        if ev.contains(&PlayerEvent::PlaybackEnded) {
            return at;
        }
    }
    panic!("playback never ended");
}

/// The third track, at half the level, runs from `at` to `end`.
fn third_plays(r: &Rig, at: usize, end: usize) {
    let out = r.out.samples();
    assert_eq!(out.len(), end, "the third track is whole");
    assert!(all_near(&out[EDGE..at - EDGE], LEVEL), "the first track");
    assert!(
        all_near(&out[at + EDGE..out.len() - EDGE], LEVEL / 2),
        "the replay gain of the third track"
    );
}

#[test]
fn a_track_failing_at_once_leaves_the_seams_of_a_converted_playlist_in_place() {
    let first = 3 * PACKET;
    for fault in [REFUSED, IN_DECODE] {
        for queued in [true, false] {
            let mut r = converting();
            r.stream(at(FROM, 0), &alaw(FROM, first, None), false);
            r.until(&PlayerEvent::DecodeComplete);
            r.stream(at(FROM, 0), &alaw(FROM, 6000, Some((0, fault))), false);
            r.until_match(is_error);
            let mut seen = Vec::new();
            if !queued {
                r.cmd(PlayerCommand::Unpause { at: None });
                seen = starts(&mut r);
                assert_eq!(r.out.samples().len(), converted(first), "the held frames");
            }
            r.stream(at(FROM, HALF), &alaw(FROM, 6000, None), false);
            r.cmd(PlayerCommand::Unpause { at: None });
            seen.extend(starts(&mut r));
            let end = converted(first);
            // The failed track has no audio: it starts where the third one does.
            assert_eq!(seen, [0, end, end], "{fault} {queued}");
            third_plays(&r, end, end + converted(6000));
        }
    }
}

#[test]
fn a_filter_failing_on_the_next_track_leaves_no_start_past_the_queue() {
    for queued in [true, false] {
        let mut r = converting();
        r.stream(at(FROM, 0), &alaw(FROM, 3 * PACKET, None), false);
        r.until(&PlayerEvent::DecodeComplete);
        r.stream(at(FROM, 0), &tone(IN_CONVERSION, 6000), false);
        r.until_match(is_error);
        let mut seen = Vec::new();
        if !queued {
            r.cmd(PlayerCommand::Unpause { at: None });
            seen = starts(&mut r);
        }
        // What the filter held is lost with it.
        r.stream(at(FROM, HALF), &alaw(FROM, 6000, None), false);
        r.cmd(PlayerCommand::Unpause { at: None });
        seen.extend(starts(&mut r));
        let end = r.out.samples().len() - converted(6000);
        assert!(end < converted(3 * PACKET));
        assert_eq!(seen, [0, end, end], "{queued}");
        third_plays(&r, end, end + converted(6000));
    }
}

#[test]
fn a_filter_failing_as_the_track_ends_leaves_no_start_past_the_queue() {
    for queued in [true, false] {
        let mut r = converting();
        // The bad run stays in the last, unfinished chunk of the filter.
        let mut bytes = tone(A, 20_000);
        bytes.extend(tone(IN_CONVERSION, 20));
        r.stream(at(FROM, 0), &bytes, false);
        r.until(&PlayerEvent::DecodeComplete);
        let mut seen = Vec::new();
        let open = r.stream(at(TO, HALF), &[], true);
        if !queued {
            r.cmd(PlayerCommand::Unpause { at: None });
            for _ in 0..50 {
                let before = r.out.samples().len();
                r.engine.step();
                let ev: Vec<_> = r.events.try_iter().collect();
                seen.extend(vec![before; started(&ev)]);
            }
        }
        let mut p = open.unwrap();
        p.write_all(&alaw(TO, 6000, None)).unwrap();
        drop(p);
        r.cmd(PlayerCommand::Unpause { at: None });
        seen.extend(starts(&mut r));
        let out = r.out.samples();
        let end = out.len() - 6000;
        assert!(end < converted(20_020));
        assert_eq!(seen, [0, end], "{queued}");
        assert_eq!(out[end..], [LEVEL >> 1; 6000]);
    }
}

#[test]
fn a_converted_track_failing_in_a_crossfade_fades_the_one_before_out() {
    let first = 88_200;
    for fault in [Some(REFUSED), Some(IN_DECODE), None] {
        let mut r = converting();
        r.stream(at(FROM, 0), &alaw(FROM, first, None), false);
        r.until(&PlayerEvent::DecodeComplete);
        let crossed = StreamStart {
            transition: Transition::Crossfade,
            transition_secs: 1,
            ..at(FROM, 0)
        };
        let bytes = match fault {
            Some(f) => alaw(FROM, 60_000, Some((10 * PACKET, f))),
            None => {
                let mut b = tone(LOUD, 10 * PACKET);
                b.extend(tone(IN_CONVERSION, 48_480));
                b
            }
        };
        r.stream(crossed, &bytes, false);
        r.until_match(is_error);
        r.stream(at(FROM, HALF), &alaw(FROM, 6000, None), false);
        r.cmd(PlayerCommand::Unpause { at: None });
        let seen = starts(&mut r);
        let out = r.out.samples();
        // The failed track never outlasts the one it is mixed into.
        let end = converted(first);
        assert_eq!(seen, [0, end - TO as usize, end], "{fault:?}");
        assert_eq!(out.len(), end + converted(6000), "{fault:?}");
        assert!(all_near(&out[EDGE..end - TO as usize], LEVEL), "{fault:?}");
        let last = out[end - EDGE - 100];
        assert!(last < 0 && last > LEVEL / 50, "{fault:?}: {last}");
        assert!(all_near(&out[end + EDGE..out.len() - EDGE], LEVEL / 2));
    }
}

#[test]
fn a_track_replaced_before_its_first_packet_leaves_the_seams_in_place() {
    let first = 3 * PACKET;
    let end = converted(first);
    // With its decoder open, then before it is: the third track then goes through the filter of
    // the first one, and the length is rounded once for both.
    for (threshold, opens, whole) in [
        (1, true, end + converted(6000)),
        (4096, false, converted(first + 6000)),
    ] {
        let mut r = converting();
        r.stream(at(FROM, 0), &alaw(FROM, first, None), false);
        r.until(&PlayerEvent::DecodeComplete);
        let cut = StreamStart {
            threshold,
            ..at(FROM, 0)
        };
        let open = r.stream(cut, &alaw(FROM, 6000, None)[..1000], true);
        if opens {
            r.until(&PlayerEvent::DecoderReady);
        }
        r.stream(at(FROM, HALF), &alaw(FROM, 6000, None), false);
        drop(open);
        r.cmd(PlayerCommand::Unpause { at: None });
        assert_eq!(starts(&mut r), [0, end, end], "{opens}");
        third_plays(&r, end, whole);
    }
}
