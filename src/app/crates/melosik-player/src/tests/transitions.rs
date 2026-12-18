use super::boundaries::{about, logged, pcm_at, started_at};
use super::gapless::{DOUBLE, HALF, s16, started, with_gain};
use super::*;

/// One frame per millisecond: a period of one second is 1000 frames.
pub(super) const RATE: u32 = 1000;
pub(super) const U: i64 = 0x1_0000;
pub(super) const A: i16 = 0x2000;
pub(super) const B: i16 = -0x3000;
pub(super) const C: i16 = 0x1800;

pub(super) fn tr(transition: Transition, secs: u8, gain: u32) -> StreamStart {
    StreamStart {
        transition,
        transition_secs: secs,
        // Streams kept open here hold fewer bytes than the usual threshold.
        threshold: 0,
        ..with_gain(pcm_at(RATE, 1), false, gain)
    }
}

pub(super) fn tone(v: i16, frames: usize) -> Vec<u8> {
    s16(&vec![v; frames])
}

/// Gain of frame `i` of a rise over `len` frames.
pub(super) fn up(i: usize, len: usize) -> i64 {
    i as i64 * U / len as i64
}

pub(super) fn times(v: i16, g: i64) -> i32 {
    (((i64::from(v) << 16) * g) >> 16) as i32
}

/// A transition gain under a replay gain, 0 meaning unity.
pub(super) fn replayed(g: i64, replay: u32) -> i64 {
    if replay == 0 {
        g
    } else {
        (g * i64::from(replay)) >> 16
    }
}

pub(super) fn gain_of(replay: u32) -> i64 {
    if replay == 0 { U } else { i64::from(replay) }
}

/// Frame `i` of a crossfade of `len` frames from `a` to `b`.
pub(super) fn crossed(a: (i16, u32), b: (i16, u32), i: usize, len: usize) -> i32 {
    let g = up(i, len);
    times(a.0, replayed(U - g, a.1)) + times(b.0, replayed(g, b.1))
}

/// Queues the tracks unplayed, then plays them; returns where each track started.
pub(super) fn play(r: &mut Rig, tracks: &[(StreamStart, Vec<u8>)]) -> Vec<usize> {
    for (s, bytes) in tracks {
        r.stream(s.clone(), bytes, false);
        r.until(&PlayerEvent::DecodeComplete);
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    let at = started_at(r, tracks.len());
    r.until(&PlayerEvent::PlaybackEnded);
    at
}

/// A small output buffer, so that the lead a crossfade leaves the output while it plays is
/// a tenth of it, 2000 frames; and short output chunks, so that most of a track decoded
/// while playing is still queued when the next one arrives.
pub(super) fn late_cfg() -> EngineConfig {
    EngineConfig {
        output_buffer_bytes: 4 * 20_000,
        chunk_frames: 100,
        ..EngineConfig::default()
    }
}

pub(super) const LEAD: usize = 2000;

pub(super) fn played(tracks: &[(StreamStart, Vec<u8>)]) -> (Vec<i32>, Vec<usize>) {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let at = play(&mut r, tracks);
    (r.out.samples(), at)
}

#[test]
fn a_fade_in_rises_from_silence_over_its_period_then_stays_at_unity() {
    let (out, _) = played(&[(tr(Transition::FadeIn, 1, 0), tone(A, 1500))]);
    let want: Vec<i32> = (0..1500).map(|i| times(A, up(i, 1000).min(U))).collect();
    assert_eq!(out, want);
    assert_eq!(out[0], 0);
    assert!(out[999] < out[1000] && out[1000] == times(A, U));
}

#[test]
fn a_fade_out_falls_to_one_step_above_silence_at_the_last_frame() {
    let (out, _) = played(&[(tr(Transition::FadeOut, 1, 0), tone(A, 1500))]);
    let mut want = vec![times(A, U); 500];
    want.extend((0..1000).map(|i| times(A, U - up(i, 1000))));
    assert_eq!(out, want);
    assert_eq!(out[1499], times(A, U / 1000 + 1));
}

#[test]
fn a_fade_in_and_out_each_take_half_the_period() {
    let (out, _) = played(&[(tr(Transition::FadeInOut, 2, 0), tone(A, 2500))]);
    let mut want: Vec<i32> = (0..1000).map(|i| times(A, up(i, 1000))).collect();
    want.extend(vec![times(A, U); 500]);
    want.extend((0..1000).map(|i| times(A, U - up(i, 1000))));
    assert_eq!(out, want);
}

#[test]
fn a_fade_longer_than_its_track_covers_the_whole_track() {
    let (out, _) = played(&[(tr(Transition::FadeOut, 10, 0), tone(A, 300))]);
    let want: Vec<i32> = (0..300).map(|i| times(A, U - up(i, 300))).collect();
    assert_eq!(out, want, "the fade-out ends with the track");
    let (out, _) = played(&[(tr(Transition::FadeIn, 10, 0), tone(A, 300))]);
    let want: Vec<i32> = (0..300).map(|i| times(A, up(i, 10_000))).collect();
    assert_eq!(out, want, "the fade-in keeps its slope");
}

#[test]
fn a_fade_out_carries_the_replay_gain_of_its_track() {
    let (out, _) = played(&[
        (tr(Transition::None, 0, HALF), tone(A, 200)),
        (tr(Transition::FadeOut, 1, DOUBLE), tone(B, 1200)),
    ]);
    let mut want = vec![times(A, i64::from(HALF)); 200];
    want.extend(vec![times(B, i64::from(DOUBLE)); 200]);
    want.extend(
        (0..1000)
            .map(|i| ((i64::from(times(B, U - up(i, 1000))) * i64::from(DOUBLE)) >> 16) as i32),
    );
    assert_eq!(out, want, "the fade stays inside its own track");
}

#[test]
fn a_fade_out_longer_than_its_track_leaves_the_previous_track_alone() {
    let (out, _) = played(&[
        (tr(Transition::None, 0, 0), tone(A, 300)),
        (tr(Transition::FadeOut, 10, 0), tone(B, 300)),
    ]);
    let mut want = vec![times(A, U); 300];
    want.extend((0..300).map(|i| times(B, U - up(i, 300))));
    assert_eq!(out, want);
}

#[test]
fn a_crossfade_overlaps_the_end_of_the_previous_track() {
    let (out, at) = played(&[
        (tr(Transition::None, 0, 0), tone(A, 1500)),
        (tr(Transition::Crossfade, 1, 0), tone(B, 1500)),
    ]);
    assert_eq!(at, [0, 500], "the next track starts with the crossfade");
    let mut want = vec![times(A, U); 500];
    want.extend((0..1000).map(|i| crossed((A, 0), (B, 0), i, 1000)));
    want.extend(vec![times(B, U); 500]);
    assert_eq!(out, want);
    assert_eq!(
        out[500],
        times(A, U),
        "the outgoing track alone at the first frame"
    );
}

#[test]
fn a_crossfade_between_identical_signals_keeps_their_level() {
    let (out, _) = played(&[
        (tr(Transition::None, 0, 0), tone(A, 1500)),
        (tr(Transition::Crossfade, 1, 0), tone(A, 1500)),
    ]);
    assert_eq!(out.len(), 2000);
    let full = times(A, U);
    for (i, v) in out.iter().enumerate() {
        assert!((full - v).abs() <= 1 << 16, "frame {i}: {v} for {full}");
    }
}

#[test]
fn each_side_of_a_crossfade_keeps_its_replay_gain() {
    let (out, at) = played(&[
        (tr(Transition::None, 0, HALF), tone(A, 1500)),
        (tr(Transition::Crossfade, 1, DOUBLE), tone(B, 1500)),
    ]);
    assert_eq!(at, [0, 500]);
    let mut want = vec![times(A, i64::from(HALF)); 500];
    want.extend((0..1000).map(|i| crossed((A, HALF), (B, DOUBLE), i, 1000)));
    want.extend(vec![times(B, i64::from(DOUBLE)); 500]);
    assert_eq!(out, want);
}

#[test]
fn a_crossfade_longer_than_the_previous_track_covers_all_of_it() {
    let (out, at) = played(&[
        (tr(Transition::None, 0, 0), tone(A, 300)),
        (tr(Transition::Crossfade, 10, 0), tone(B, 1500)),
    ]);
    assert_eq!(at, [0, 0]);
    let mut want: Vec<i32> = (0..300).map(|i| crossed((A, 0), (B, 0), i, 300)).collect();
    want.extend(vec![times(B, U); 1200]);
    assert_eq!(out, want);
}

#[test]
fn an_incoming_track_shorter_than_the_crossfade_lets_the_previous_one_fade_alone() {
    let (out, at) = played(&[
        (tr(Transition::None, 0, 0), tone(A, 1500)),
        (tr(Transition::Crossfade, 1, 0), tone(B, 400)),
    ]);
    assert_eq!(at, [0, 500]);
    let mut want = vec![times(A, U); 500];
    want.extend((0..400).map(|i| crossed((A, 0), (B, 0), i, 1000)));
    want.extend((400..1000).map(|i| times(A, U - up(i, 1000))));
    assert_eq!(out, want);
}

#[test]
fn chained_crossfades_each_overlap_only_the_track_before() {
    let (out, at) = played(&[
        (tr(Transition::None, 0, 0), tone(A, 1500)),
        (tr(Transition::Crossfade, 1, HALF), tone(B, 1500)),
        (tr(Transition::Crossfade, 1, DOUBLE), tone(C, 1500)),
    ]);
    // The second crossfade only has what follows the first one: 500 frames.
    assert_eq!(at, [0, 500, 1500]);
    let mut want = vec![times(A, U); 500];
    want.extend((0..1000).map(|i| crossed((A, 0), (B, HALF), i, 1000)));
    want.extend((0..500).map(|i| crossed((B, HALF), (C, DOUBLE), i, 500)));
    want.extend(vec![times(C, i64::from(DOUBLE)); 1000]);
    assert_eq!(out, want);
}

#[test]
fn no_transition_or_a_zero_period_is_bit_identical_to_gapless() {
    let want: Vec<i32> = [vec![times(A, U); 700], vec![times(B, U); 900]].concat();
    for (transition, secs) in [
        (Transition::None, 5),
        (Transition::Crossfade, 0),
        (Transition::FadeIn, 0),
        (Transition::FadeOut, 0),
        (Transition::FadeInOut, 0),
    ] {
        let (out, at) = played(&[
            (tr(transition, secs, 0), tone(A, 700)),
            (tr(transition, secs, 0), tone(B, 900)),
        ]);
        assert_eq!(out, want, "{transition:?} over {secs} s");
        assert_eq!(at, [0, 700]);
    }
}

#[test]
fn a_crossfade_between_two_formats_plays_them_one_after_the_other() {
    let ((out, ev), lines) = logged(|| {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        r.stream(tr(Transition::None, 0, 0), &tone(A, 1500), false);
        r.until(&PlayerEvent::DecodeComplete);
        let s = StreamStart {
            format: pcm_at(2 * RATE, 1),
            ..tr(Transition::Crossfade, 1, 0)
        };
        r.stream(s, &tone(B, 1500), false);
        r.until(&PlayerEvent::DecoderReady);
        r.cmd(PlayerCommand::Unpause { at: None });
        let ev = r.until(&PlayerEvent::PlaybackEnded);
        (r.out.samples(), ev)
    });
    assert_eq!(started(&ev), 2, "{ev:?}");
    let want: Vec<i32> = [vec![times(A, U); 1500], vec![times(B, U); 1500]].concat();
    assert_eq!(out, want);
    assert_eq!(
        about(&lines, "no crossfade between formats").len(),
        1,
        "{lines:?}"
    );
}

#[test]
fn a_late_incoming_track_holds_the_output_at_what_is_mixed() {
    let mut r = rig(late_cfg(), MemoryOutput::new());
    // Long enough that the output is still far from its end when the next track arrives.
    let a = tone(A, 6000);
    r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::None, 0, 0)
        },
        &a,
        false,
    );
    r.until(&PlayerEvent::DecodeComplete);
    let b = tone(B, 1500);
    let mut p = r
        .stream(tr(Transition::Crossfade, 1, 0), &b[..400], true)
        .unwrap();
    let ev = r.until(&PlayerEvent::StreamStarved);
    let held = r.out.samples().len();
    assert_eq!(held, 5000 + 200, "{ev:?}");
    assert_eq!(
        EngineStatus::get(&r.status.output_fill),
        0,
        "the end of A past the frontier is not playable yet"
    );
    for _ in 0..50 {
        r.engine.step();
    }
    assert_eq!(r.out.samples().len(), held, "nothing unmixed is played");
    p.write_all(&b[400..]).unwrap();
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    let mut want = vec![times(A, U); 5000];
    want.extend((0..1000).map(|i| crossed((A, 0), (B, 0), i, 1000)));
    want.extend(vec![times(B, U); 500]);
    assert_eq!(r.out.samples(), want);
}

/// Plays A from its start, then queues B with a crossfade of `secs` once A is decoded;
/// returns the output, the events and what was played when B was sent.
fn crossfaded_while_playing(a: usize, b: usize, secs: u8) -> (Vec<i32>, Vec<PlayerEvent>, usize) {
    let mut r = rig(late_cfg(), MemoryOutput::new());
    r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::None, 0, 0)
        },
        &tone(A, a),
        false,
    );
    r.until(&PlayerEvent::DecodeComplete);
    let sent = r.out.samples().len();
    r.stream(tr(Transition::Crossfade, secs, 0), &tone(B, b), false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    (r.out.samples(), ev, sent)
}

#[test]
fn a_crossfade_while_playing_leaves_the_output_its_lead_and_never_starves() {
    let (out, ev, sent) = crossfaded_while_playing(6000, 6000, 10);
    assert!(!ev.contains(&PlayerEvent::StreamStarved), "{ev:?}");
    let len = 12_000 - out.len();
    let frontier = 6000 - len;
    assert!(len > 0, "the crossfade overlaps the queued end of A");
    assert!(
        (sent + LEAD..sent + LEAD + 1000).contains(&frontier),
        "the frontier {frontier} stays {LEAD} frames ahead of the output, which had played \
         {sent} when B was sent"
    );
    let mut want = vec![times(A, U); frontier];
    want.extend((0..len).map(|i| crossed((A, 0), (B, 0), i, len)));
    want.extend(vec![times(B, U); 6000 - len]);
    assert_eq!(out, want);
}

#[test]
fn a_crossfade_with_no_room_ahead_of_the_output_is_a_plain_boundary() {
    let ((out, ev, _), lines) = logged(|| crossfaded_while_playing(1500, 500, 10));
    assert_eq!(started(&ev), 1, "{ev:?}");
    let mut want = vec![times(A, U); 1500];
    want.extend(vec![times(B, U); 500]);
    assert_eq!(out, want);
    assert_eq!(about(&lines, "no queued audio left").len(), 1, "{lines:?}");
}

#[test]
fn a_crossfade_decided_while_paused_leaves_the_output_its_lead() {
    let mut r = rig(late_cfg(), MemoryOutput::new());
    r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::None, 0, 0)
        },
        &tone(A, 6000),
        false,
    );
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Pause);
    let paused = r.out.samples().len();
    // The crossfade is decided on the first bytes of the incoming track, then it stalls.
    let b = tone(B, 5000);
    let mut p = r
        .stream(tr(Transition::Crossfade, 10, 0), &b[..200], true)
        .unwrap();
    for _ in 0..20 {
        r.engine.step();
    }
    assert_eq!(r.out.samples().len(), paused);
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::StreamStarved);
    assert_eq!(
        r.out.samples().len(),
        paused + LEAD + 100,
        "the lead plays before the incoming track is needed: {ev:?}"
    );
    p.write_all(&b[200..]).unwrap();
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    let len = 6000 - paused - LEAD;
    let mut want = vec![times(A, U); paused + LEAD];
    want.extend((0..len).map(|i| crossed((A, 0), (B, 0), i, len)));
    want.extend(vec![times(B, U); 5000 - len]);
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_stream_that_never_ends_is_not_faded_out() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let _p = r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::FadeOut, 1, 0)
        },
        &tone(A, 1500),
        true,
    );
    r.until(&PlayerEvent::StreamStarved);
    assert_eq!(r.out.samples(), vec![times(A, U); 1500]);
}

#[test]
fn a_new_stream_during_a_crossfade_ends_it_and_fades_the_previous_track_alone() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(tr(Transition::None, 0, 0), &tone(A, 1500), false);
    r.until(&PlayerEvent::DecodeComplete);
    let b = tone(B, 1500);
    let _p = r.stream(tr(Transition::Crossfade, 1, 0), &b[..400], true);
    for _ in 0..20 {
        r.engine.step();
    }
    r.stream(tr(Transition::None, 0, 0), &tone(C, 100), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    let mut want = vec![times(A, U); 500];
    want.extend((0..200).map(|i| crossed((A, 0), (B, 0), i, 1000)));
    want.extend((200..1000).map(|i| times(A, U - up(i, 1000))));
    want.extend(vec![times(C, U); 100]);
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_flush_during_a_crossfade_leaves_nothing_of_it() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(tr(Transition::None, 0, 0), &tone(A, 1500), false);
    r.until(&PlayerEvent::DecodeComplete);
    let _p = r.stream(tr(Transition::Crossfade, 1, 0), &tone(B, 200), true);
    for _ in 0..20 {
        r.engine.step();
    }
    r.cmd(PlayerCommand::Flush);
    r.stream(tr(Transition::None, 0, 0), &tone(C, 100), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), vec![times(C, U); 100]);
}

#[test]
fn the_replay_gain_after_a_crossfade_is_the_incoming_one_up_to_the_end() {
    let (out, _) = played(&[
        (tr(Transition::None, 0, 0), tone(A, 1100)),
        (tr(Transition::Crossfade, 1, HALF), tone(B, 5000)),
    ]);
    let g = gain_of(HALF);
    assert_eq!(out.len(), 1100 + 4000);
    assert!(out[1100..].iter().all(|&v| v == times(B, g)));
}
