//! Transitions against exact models: grids of lengths and periods, other formats, endless
//! streams, and what interrupts a crossfade.
use super::boundaries::{Line, about, logged, pcm_at, started_at};
use super::gapless::{DOUBLE, HALF, s16, started};
use super::paced::{OGG, ogg_at_22050};
use super::transitions::{
    A, B, C, RATE, U, crossed, gain_of, late_cfg, played, times, tone, tr, up,
};
use super::*;
use melosik_core::LocalSound;

const SECS: [u8; 4] = [0, 1, 2, 255];
const MIXING: &str = "no crossfade between formats";

/// Fixed-seed noise: any value of the sample range, none of them hand-picked.
fn noise(seed: u64, n: usize) -> Vec<i16> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (s >> 48) as i16
        })
        .collect()
}

/// Saturates like the engine: a gain above unity on a loud sample clips instead of wrapping.
fn scale(x: i32, g: i64) -> i32 {
    ((i64::from(x) * g) >> 16).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn full(v: &[i16]) -> Vec<i32> {
    v.iter().map(|&v| i32::from(v) << 16).collect()
}

fn period(secs: u8) -> usize {
    usize::from(secs) * RATE as usize
}

fn tr_ch(transition: Transition, secs: u8, ch: u8) -> StreamStart {
    StreamStart {
        format: pcm_at(RATE, ch),
        ..tr(transition, secs, 0)
    }
}

/// What the player must output for queued tracks joined by crossfades of `period` frames: the
/// mix covers the end of the outgoing track still queued, never what an earlier mix already
/// holds; an incoming track shorter than the mix leaves the outgoing one to fade out alone.
fn chain(tracks: &[Vec<i16>], period: usize, ch: usize) -> Vec<i32> {
    let wide: Vec<_> = tracks.iter().map(|t| full(t)).collect();
    chain_of(&wide, period, ch)
}

fn chain_of(tracks: &[Vec<i32>], period: usize, ch: usize) -> Vec<i32> {
    let mut out = tracks[0].clone();
    let mut locked = 0;
    for t in &tracks[1..] {
        let l = period.min((out.len() - locked) / ch);
        let from = out.len() - l * ch;
        for f in 0..l {
            let g = up(f, l);
            for c in 0..ch {
                let k = from + f * ch + c;
                let inc = t.get(f * ch + c).map_or(0, |&v| scale(v, g));
                out[k] = scale(out[k], U - g) + inc;
            }
        }
        locked = out.len();
        out.extend(t.iter().copied().skip(l * ch));
    }
    out
}

fn crossfaded(tracks: &[Vec<i16>], secs: u8, ch: u8) -> Vec<i32> {
    let list: Vec<_> = tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let kind = if i == 0 {
                Transition::None
            } else {
                Transition::Crossfade
            };
            (tr_ch(kind, secs, ch), s16(t))
        })
        .collect();
    played(&list).0
}

#[test]
fn a_crossfade_follows_its_model_whatever_the_lengths_and_the_period() {
    let mut seed = 0;
    for a_len in [1, 2, 37, 500, 1500] {
        for b_len in [1, 37, 700, 1500] {
            for secs in SECS {
                seed += 1;
                let (a, b) = (noise(seed, a_len), noise(seed + 1000, b_len));
                let got = crossfaded(&[a.clone(), b.clone()], secs, 1);
                let l = period(secs).min(a_len);
                assert_eq!(
                    got,
                    chain(&[a, b], period(secs), 1),
                    "a {a_len} b {b_len} secs {secs}"
                );
                assert_eq!(
                    got.len(),
                    a_len + b_len - l.min(b_len),
                    "both tracks minus the overlap: a {a_len} b {b_len} secs {secs}"
                );
            }
        }
    }
}

#[test]
fn a_stereo_crossfade_mixes_both_channels_with_the_same_gain() {
    for (a_len, b_len, secs) in [
        (900, 1200, 1),
        (300, 800, 1),
        (400, 100, 1),
        (700, 700, 255),
    ] {
        let (a, b) = (noise(7, a_len * 2), noise(8, b_len * 2));
        let got = crossfaded(&[a.clone(), b.clone()], secs, 2);
        assert_eq!(
            got,
            chain(&[a, b], period(secs), 2),
            "a {a_len} b {b_len} secs {secs}"
        );
    }
}

#[test]
fn two_overlapping_levels_always_add_up_to_the_level_of_the_signal() {
    for v in [A, B, C, i16::MAX, i16::MIN, 1, -1] {
        for secs in [1, 2, 255] {
            for b_len in [1000, 1001, 1500] {
                let a = vec![v; 1500];
                let b = vec![v; b_len];
                let got = crossfaded(&[a, b], secs, 1);
                let x = i64::from(v) << 16;
                let l = period(secs).min(1500);
                assert_eq!(got.len(), 1500 + b_len - l.min(b_len));
                let lowest = got.iter().copied().map(i64::from).min().unwrap();
                let highest = got.iter().copied().map(i64::from).max().unwrap();
                // Each side rounds down once: the sum is at most one step short of the signal.
                if b_len >= l {
                    assert!(
                        highest <= x && lowest >= x - 1,
                        "v {v} secs {secs}: {lowest}..{highest}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_chain_of_crossfades_never_reaches_back_into_an_earlier_mix() {
    // The middle track is shorter than the period: the second mix is what it has left.
    let tracks = [
        noise(1, 1500),
        noise(2, 1300),
        noise(3, 1500),
        noise(4, 200),
    ];
    let got = crossfaded(&tracks, 1, 1);
    assert_eq!(got, chain(&tracks, 1000, 1));
    assert_eq!(got.len(), 3000);
}

#[test]
fn a_crossfade_between_other_channel_counts_is_a_plain_boundary() {
    for (first, second) in [(1u8, 2u8), (2, 1)] {
        let (a, b) = (
            noise(5, 1500 * usize::from(first)),
            noise(6, 1500 * usize::from(second)),
        );
        let ((out, ev), lines) = logged(|| {
            let mut r = rig(EngineConfig::default(), MemoryOutput::new());
            r.stream(tr_ch(Transition::None, 0, first), &s16(&a), false);
            r.until(&PlayerEvent::DecodeComplete);
            r.stream(tr_ch(Transition::Crossfade, 1, second), &s16(&b), false);
            r.until(&PlayerEvent::DecoderReady);
            r.cmd(PlayerCommand::Unpause { at: None });
            let ev = r.until(&PlayerEvent::PlaybackEnded);
            (r.out.samples(), ev)
        });
        assert_eq!(started(&ev), 2, "{ev:?}");
        assert_eq!(out, [full(&a), full(&b)].concat(), "{first} then {second}");
        assert_eq!(about(&lines, MIXING).len(), 1, "{lines:?}");
    }
}

#[test]
fn other_transitions_between_formats_are_not_reported_as_a_lost_crossfade() {
    let ((out, _), lines) = logged(|| {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        r.stream(tr(Transition::FadeOut, 1, 0), &tone(A, 1500), false);
        r.until(&PlayerEvent::DecodeComplete);
        let s = StreamStart {
            format: pcm_at(2 * RATE, 1),
            ..tr(Transition::FadeIn, 1, 0)
        };
        r.stream(s, &tone(B, 1500), false);
        r.until(&PlayerEvent::DecoderReady);
        r.cmd(PlayerCommand::Unpause { at: None });
        let ev = r.until(&PlayerEvent::PlaybackEnded);
        (r.out.samples(), ev)
    });
    // The rate doubles, so does the period: the fade-in is 2000 frames long.
    let mut want = vec![times(A, U); 500];
    want.extend((0..1000).map(|i| times(A, U - up(i, 1000))));
    want.extend((0..1500).map(|i| times(B, up(i, 2000))));
    assert_eq!(out, want);
    assert_eq!(about(&lines, MIXING).len(), 0, "{lines:?}");
}

fn faded(kind: Transition, secs: u8, v: &[i16], ch: usize) -> Vec<i32> {
    let p = period(secs);
    let (fin, fout) = match kind {
        Transition::FadeIn => (p, 0),
        Transition::FadeOut => (0, p),
        Transition::FadeInOut => (p / 2, p / 2),
        _ => (0, 0),
    };
    let mut out = full(v);
    for (k, x) in out.iter_mut().enumerate().take(fin * ch) {
        *x = scale(*x, up(k / ch, fin));
    }
    let n = out.len() / ch;
    let l = fout.min(n);
    for (k, x) in out.iter_mut().skip((n - l) * ch).enumerate() {
        *x = scale(*x, U - up(k / ch, l));
    }
    out
}

#[test]
fn a_single_track_fade_follows_its_model_whatever_its_length_and_period() {
    let mut seed = 100;
    for kind in [
        Transition::FadeIn,
        Transition::FadeOut,
        Transition::FadeInOut,
    ] {
        for n in [1, 2, 37, 600, 1500] {
            for secs in SECS {
                seed += 1;
                let v = noise(seed, n);
                let (out, _) = played(&[(tr(kind, secs, 0), s16(&v))]);
                assert_eq!(out, faded(kind, secs, &v, 1), "{kind:?} n {n} secs {secs}");
            }
        }
    }
}

#[test]
fn a_stereo_fade_follows_its_model_across_many_decoded_blocks() {
    let mut seed = 200;
    for kind in [
        Transition::FadeIn,
        Transition::FadeOut,
        Transition::FadeInOut,
    ] {
        // 10 s is 20 000 samples, far more than one decoded block.
        for (n, secs) in [(300, 10), (1500, 1), (12_000, 10)] {
            seed += 1;
            let v = noise(seed, n * 2);
            let (out, _) = played(&[(tr_ch(kind, secs, 2), s16(&v))]);
            assert_eq!(out, faded(kind, secs, &v, 2), "{kind:?} n {n} secs {secs}");
        }
    }
}

#[test]
fn a_fade_of_one_track_leaves_its_neighbours_untouched() {
    let (a, b, c) = (noise(11, 800), noise(12, 1500), noise(13, 900));
    for kind in [
        Transition::FadeIn,
        Transition::FadeOut,
        Transition::FadeInOut,
    ] {
        let (out, _) = played(&[
            (tr(Transition::None, 0, 0), s16(&a)),
            (tr(kind, 1, 0), s16(&b)),
            (tr(Transition::None, 0, 0), s16(&c)),
        ]);
        let want = [full(&a), faded(kind, 1, &b, 1), full(&c)].concat();
        assert_eq!(out, want, "{kind:?}");
    }
}

#[test]
fn no_transition_is_bit_identical_to_plain_gapless_whatever_the_period() {
    let tracks = [
        (noise(21, 700), HALF),
        (noise(22, 900), DOUBLE),
        (noise(23, 400), 0),
    ];
    let plain = |secs| {
        let list: Vec<_> = tracks
            .iter()
            .map(|(v, g)| (tr(Transition::None, secs, *g), s16(v)))
            .collect();
        played(&list)
    };
    let (zero, at) = plain(0);
    let (huge, _) = plain(255);
    assert_eq!(zero, huge);
    assert_eq!(at, [0, 700, 1600]);
    let want: Vec<i32> = tracks
        .iter()
        .flat_map(|(v, g)| full(v).into_iter().map(move |x| scale(x, gain_of(*g))))
        .collect();
    assert_eq!(zero, want);
}

#[test]
fn a_crossfade_with_a_period_of_zero_is_a_gapless_boundary() {
    let (a, b) = (noise(31, 600), noise(32, 600));
    let (out, at) = played(&[
        (tr(Transition::None, 0, HALF), s16(&a)),
        (tr(Transition::Crossfade, 0, DOUBLE), s16(&b)),
    ]);
    let want: Vec<i32> = full(&a)
        .into_iter()
        .map(|x| scale(x, gain_of(HALF)))
        .chain(full(&b).into_iter().map(|x| scale(x, gain_of(DOUBLE))))
        .collect();
    assert_eq!(out, want);
    assert_eq!(at, [0, 600]);
}

#[test]
fn a_period_of_255_seconds_at_a_real_rate_does_not_overflow() {
    let wide = |t| StreamStart {
        format: pcm_at(192_000, 1),
        ..tr(t, 255, 0)
    };
    let (a, b) = (noise(41, 300), noise(42, 300));
    let list = [
        (wide(Transition::FadeIn), s16(&a)),
        (wide(Transition::Crossfade), s16(&b)),
    ];
    let (out, _) = played(&list);
    let p = 255 * 192_000;
    let mut want = full(&a);
    for (i, x) in want.iter_mut().enumerate() {
        *x = scale(*x, up(i, p));
    }
    let mixed = {
        let mut m = want.clone();
        for (f, k) in m.iter_mut().enumerate() {
            let g = up(f, 300);
            *k = scale(*k, U - g) + scale(i32::from(b[f]) << 16, g);
        }
        m
    };
    assert_eq!(out, mixed);
}

#[test]
fn a_late_crossfade_over_a_track_already_playing_keeps_both_replay_gains() {
    let mut r = rig(late_cfg(), MemoryOutput::new());
    r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::None, 0, HALF)
        },
        &tone(A, 6000),
        false,
    );
    let mut ev = r.until(&PlayerEvent::DecodeComplete);
    if started(&ev) == 0 {
        ev = r.until(&PlayerEvent::TrackStarted);
    }
    assert_eq!(started(&ev), 1, "the outgoing track is already playing");
    let b = tone(B, 1500);
    let mut p = r
        .stream(tr(Transition::Crossfade, 1, DOUBLE), &b[..400], true)
        .unwrap();
    r.until(&PlayerEvent::StreamStarved);
    p.write_all(&b[400..]).unwrap();
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    let mut want = vec![times(A, gain_of(HALF)); 5000];
    want.extend((0..1000).map(|i| crossed((A, HALF), (B, DOUBLE), i, 1000)));
    want.extend(vec![times(B, gain_of(DOUBLE)); 500]);
    assert_eq!(r.out.samples(), want);
}

/// Streams an endless-looking A (kept open) and lets the engine take everything it holds.
fn open_track(r: &mut Rig, s: StreamStart, v: &[i16]) -> StreamProducer {
    let p = r.stream(s, &s16(v), true).unwrap();
    r.until(&PlayerEvent::DecoderReady);
    for _ in 0..100 {
        r.engine.step();
    }
    p
}

#[test]
fn a_crossfade_after_a_radio_mixes_over_what_is_queued_and_never_fades_it_out_first() {
    let (a, b) = (noise(51, 3000), noise(52, 1500));
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let _radio = open_track(&mut r, tr(Transition::None, 0, 0), &a);
    r.stream(tr(Transition::Crossfade, 1, 0), &s16(&b), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), chain(&[a, b], 1000, 1));
}

#[test]
fn a_crossfade_into_a_radio_mixes_then_plays_it_unfaded_until_it_starves() {
    let (a, b) = (noise(53, 1500), noise(54, 1500));
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(tr(Transition::None, 0, 0), &s16(&a), false);
    r.until(&PlayerEvent::DecodeComplete);
    let _radio = open_track(&mut r, tr(Transition::Crossfade, 1, 0), &b);
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::StreamStarved);
    assert!(!ev.contains(&PlayerEvent::PlaybackEnded), "{ev:?}");
    assert_eq!(r.out.samples(), chain(&[a, b], 1000, 1));
}

#[test]
fn a_radio_given_a_fade_in_and_out_only_fades_in() {
    let v = noise(55, 1500);
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let _radio = r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::FadeInOut, 2, 0)
        },
        &s16(&v),
        true,
    );
    r.until(&PlayerEvent::StreamStarved);
    let want: Vec<i32> = full(&v)
        .into_iter()
        .enumerate()
        .map(|(i, x)| if i < 1000 { scale(x, up(i, 1000)) } else { x })
        .collect();
    assert_eq!(r.out.samples(), want);
}

/// A is playing, its successor is mid-crossfade and starved: the engine holds at the frontier.
fn held_in_a_crossfade() -> (Rig, StreamProducer, Vec<u8>) {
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
    let b = tone(B, 1500);
    let p = r
        .stream(tr(Transition::Crossfade, 1, 0), &b[..400], true)
        .unwrap();
    let ev = r.until(&PlayerEvent::StreamStarved);
    assert_eq!(started(&ev), 1, "the incoming track starts once: {ev:?}");
    let held = r.out.samples().len();
    assert!(held < 6500, "the output holds before the end: {held}");
    (r, p, b)
}

fn crossfade_model_of_the_late_track() -> Vec<i32> {
    let mut want = vec![times(A, U); 5000];
    want.extend((0..1000).map(|i| crossed((A, 0), (B, 0), i, 1000)));
    want.extend(vec![times(B, U); 500]);
    want
}

#[test]
fn a_pause_inside_a_crossfade_loses_nothing_of_it() {
    let (mut r, mut p, b) = held_in_a_crossfade();
    r.cmd(PlayerCommand::Pause);
    let held = r.out.samples().len();
    p.write_all(&b[400..]).unwrap();
    drop(p);
    for _ in 0..30 {
        r.engine.step();
    }
    assert_eq!(r.out.samples().len(), held, "nothing plays while paused");
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(
        started(&ev),
        0,
        "the incoming track does not start twice: {ev:?}"
    );
    assert_eq!(r.out.samples(), crossfade_model_of_the_late_track());
}

#[test]
fn a_stop_inside_a_crossfade_leaves_nothing_of_it_for_the_next_track() {
    let (mut r, p, _) = held_in_a_crossfade();
    r.cmd(PlayerCommand::Stop);
    drop(p);
    let before = r.out.samples().len();
    r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::None, 0, 0)
        },
        &tone(C, 100),
        false,
    );
    r.until(&PlayerEvent::PlaybackEnded);
    let out = r.out.samples();
    assert!(
        out.len() == before + 100 || out.len() == 100,
        "{} after {before}",
        out.len()
    );
    assert_eq!(out[out.len() - 100..], vec![times(C, U); 100]);
}

#[test]
fn a_flush_inside_a_starved_crossfade_lets_the_next_track_play_whole() {
    let (mut r, p, _) = held_in_a_crossfade();
    r.cmd(PlayerCommand::Flush);
    drop(p);
    let before = r.out.samples().len();
    r.stream(
        StreamStart {
            autostart: true,
            ..tr(Transition::Crossfade, 1, 0)
        },
        &tone(C, 100),
        false,
    );
    r.until(&PlayerEvent::PlaybackEnded);
    let out = r.out.samples();
    assert_eq!(out[before..], vec![times(C, U); 100]);
}

#[test]
fn more_queued_crossfades_than_the_boundary_table_holds_still_play_the_right_audio() {
    let tracks: Vec<Vec<i16>> = (0..6).map(|i| noise(60 + i, 1500)).collect();
    let list: Vec<_> = tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let kind = if i == 0 {
                Transition::None
            } else {
                Transition::Crossfade
            };
            (tr(kind, 1, 0), s16(t))
        })
        .collect();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    for (s, bytes) in &list {
        r.stream(s.clone(), bytes, false);
        r.until(&PlayerEvent::DecodeComplete);
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), chain(&tracks, 1000, 1));
}

#[test]
fn a_crossfade_of_nothing_merged_by_the_start_cap_is_merged_like_a_plain_boundary() {
    let tracks: Vec<Vec<i16>> = (0..10).map(|i| vec![[A, B, C][i % 3]; 100]).collect();
    let run = |second| {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        for (i, t) in tracks.iter().enumerate() {
            let kind = if i == 1 { second } else { Transition::None };
            r.stream(tr(kind, 0, [HALF, DOUBLE][i % 2]), &s16(t), false);
            r.until(&PlayerEvent::DecodeComplete);
        }
        r.cmd(PlayerCommand::Unpause { at: None });
        r.until(&PlayerEvent::PlaybackEnded);
        r.out.samples()
    };
    let plain = run(Transition::None);
    assert!(
        plain[100..200]
            .iter()
            .all(|&x| x != times(B, gain_of(DOUBLE))),
        "the second track is merged into the first one"
    );
    assert_eq!(run(Transition::Crossfade), plain);
}

#[test]
fn samples_mixed_into_a_crossfade_take_no_room_in_a_nearly_full_buffer() {
    // The 20 000-sample buffer holds A, a decoded block and no more: only the mix fits.
    let (a, b) = (noise(70, 11_300), noise(71, 600));
    let mut r = rig(late_cfg(), MemoryOutput::new());
    r.stream(tr(Transition::None, 0, 0), &s16(&a), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(tr(Transition::Crossfade, 1, 0), &s16(&b), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), chain(&[a, b], 1000, 1));
}

fn local_sound(frames: usize) -> LocalSound {
    LocalSound {
        rate: RATE,
        channels: 1,
        samples: vec![0x4000 << 16; frames].into(),
        gain: Gain {
            left: 0x1_0000,
            right: 0x1_0000,
        },
        ramp: Duration::ZERO,
    }
}

#[test]
fn the_alarm_sound_plays_at_once_inside_a_crossfade_and_the_stream_resumes_whole() {
    let (mut r, mut p, b) = held_in_a_crossfade();
    let before = r.out.samples().len();
    r.cmd(PlayerCommand::PlayLocal(local_sound(300)));
    r.engine.step();
    let first = r.out.samples().len() - before;
    assert!(first > 0, "the first step already plays the alarm sound");
    for _ in 0..20 {
        r.engine.step();
    }
    p.write_all(&b[400..]).unwrap();
    drop(p);
    for _ in 0..20 {
        r.engine.step();
    }
    assert!(
        r.out.samples()[before..].iter().all(|&v| v == 0x4000 << 16),
        "the stream waits under the alarm sound"
    );
    r.cmd(PlayerCommand::StopLocal);
    r.until(&PlayerEvent::PlaybackEnded);
    let out: Vec<i32> = r
        .out
        .samples()
        .into_iter()
        .filter(|&v| v != 0x4000 << 16)
        .collect();
    assert_eq!(out, crossfade_model_of_the_late_track());
}

#[test]
fn a_crossfade_longer_than_the_output_buffer_still_ends_in_the_incoming_track() {
    let cfg = || EngineConfig {
        output_buffer_bytes: 40_000,
        ..EngineConfig::default()
    };
    for (a_len, b_len) in [(1000, 3000), (9500, 3000), (12_000, 3000), (12_000, 20_000)] {
        let mut r = rig(cfg(), MemoryOutput::new());
        let stream = |t, v, n| (tr(t, 255, 0), tone(v, n));
        let (s, bytes) = stream(Transition::None, A, a_len);
        r.stream(s, &bytes, false);
        if a_len > 9000 {
            r.cmd(PlayerCommand::Unpause { at: None });
        }
        let mut ev = r.until(&PlayerEvent::DecodeComplete);
        let (s, bytes) = stream(Transition::Crossfade, B, b_len);
        r.stream(s, &bytes, false);
        r.cmd(PlayerCommand::Unpause { at: None });
        for _ in 0..100_000 {
            r.engine.step();
            ev.extend(r.events.try_iter());
            if ev.contains(&PlayerEvent::PlaybackEnded) {
                break;
            }
        }
        assert_eq!(started(&ev), 2, "a {a_len} b {b_len}: {ev:?}");
        let out = r.out.samples();
        assert_eq!(out[0], times(A, U), "a {a_len} b {b_len}");
        assert_eq!(out[out.len() - 1], times(B, U), "a {a_len} b {b_len}");
        assert!(
            out.windows(2).all(|w| w[0] >= w[1]),
            "A to B goes down without a step back: a {a_len} b {b_len}"
        );
        assert!(
            out.len() >= a_len.max(b_len) && out.len() <= a_len + b_len,
            "a {a_len} b {b_len}: {}",
            out.len()
        );
    }
}

/// Crossfades of one second between tracks of 3000 frames, queued unplayed: the middle
/// 1000 frames of each track are its own alone.
fn crossfaded_gains(gains: &[u32]) -> (Vec<i32>, Vec<usize>, Vec<i16>, Vec<Line>) {
    let values: Vec<i16> = (0..gains.len()).map(|i| [A, B, C][i % 3]).collect();
    let list: Vec<_> = gains
        .iter()
        .zip(&values)
        .enumerate()
        .map(|(i, (&g, &v))| {
            let kind = if i == 0 {
                Transition::None
            } else {
                Transition::Crossfade
            };
            (tr(kind, 1, g), tone(v, 3000))
        })
        .collect();
    let ((out, at), lines) = logged(|| {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        for (s, bytes) in &list {
            r.stream(s.clone(), bytes, false);
            r.until(&PlayerEvent::DecodeComplete);
        }
        r.cmd(PlayerCommand::Unpause { at: None });
        let at = started_at(&mut r, gains.len());
        r.until(&PlayerEvent::PlaybackEnded);
        (r.out.samples(), at)
    });
    (out, at, values, lines)
}

fn assert_own_gains(out: &[i32], at: &[usize], values: &[i16], gains: &[u32]) {
    assert_eq!(out.len(), 3000 + 2000 * (gains.len() - 1));
    for (i, (&v, &g)) in values.iter().zip(gains).enumerate() {
        assert_eq!(at[i], 2000 * i, "start of track {i}");
        let own = if i == 0 {
            0..2000
        } else {
            2000 * i + 1000..2000 * i + 2000
        };
        assert!(
            out[own].iter().all(|&x| x == times(v, gain_of(g))),
            "track {i} plays alone with its replay gain"
        );
    }
}

#[test]
fn five_crossfaded_tracks_each_report_their_start_and_keep_their_replay_gain() {
    let gains = [HALF, DOUBLE, 0, HALF, DOUBLE];
    let (out, at, values, _) = crossfaded_gains(&gains);
    assert_own_gains(&out, &at, &values, &gains);
}

#[test]
fn eight_crossfaded_tracks_queued_unplayed_are_all_remembered() {
    let gains = [HALF, DOUBLE, 0, HALF, DOUBLE, 0, HALF, DOUBLE];
    let (out, at, values, lines) = crossfaded_gains(&gains);
    assert_own_gains(&out, &at, &values, &gains);
    assert!(about(&lines, "oldest is merged").is_empty(), "{lines:?}");
}

fn vorbis(transition: Transition, secs: u8) -> StreamStart {
    StreamStart {
        transition,
        transition_secs: secs,
        ..start(StreamFormat::Vorbis, false)
    }
}

#[test]
fn a_decode_error_mid_crossfade_lets_the_previous_track_fade_alone() {
    let outgoing = [OGG, OGG].concat();
    let alone = play_whole(StreamFormat::Vorbis, &outgoing).0;
    let mixed = play_whole(StreamFormat::Vorbis, OGG).0;
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(vorbis(Transition::None, 0), &outgoing, false);
    r.until(&PlayerEvent::DecodeComplete);
    // The first chain of the incoming track mixes in, the second one fails on its format.
    let incoming = [OGG, &ogg_at_22050()].concat();
    r.stream(vorbis(Transition::Crossfade, 1), &incoming, false);
    r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    // Queued unplayed: the crossfade covers the whole outgoing track.
    let len = alone.len() / 2;
    let want: Vec<i32> = alone
        .iter()
        .enumerate()
        .map(|(k, &a)| {
            let g = up(k / 2, len);
            let b = mixed.get(k).map_or(0, |&b| (i64::from(b) * g) >> 16);
            (((i64::from(a) * (U - g)) >> 16) + b) as i32
        })
        .collect();
    assert!(mixed.len() < alone.len());
    let out = r.out.samples();
    assert!(out != alone, "the incoming track was mixed in");
    assert_eq!(out, want);
}
