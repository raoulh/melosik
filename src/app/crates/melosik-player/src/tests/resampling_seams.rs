use std::f64::consts::TAU;

use super::boundaries::{pcm_at, started_at};
use super::*;
use crate::resample::Resampler;

const AMP: f64 = 16_000.0;
const HZ: f64 = 1000.0;

fn cfg_at(rates: &[u32], chunk_frames: usize) -> (EngineConfig, MemoryOutput) {
    let cfg = EngineConfig {
        rates: rates.to_vec(),
        chunk_frames,
        ..EngineConfig::default()
    };
    let mut out = MemoryOutput::new();
    out.rates = rates.to_vec();
    (cfg, out)
}

/// Stereo 16-bit frames `first..first + frames` at `rate` of a cosine whose peak falls at
/// `peak` seconds: two tracks cut from it join without a seam.
fn cosine(rate: u32, first: usize, frames: usize, peak: f64) -> Vec<u8> {
    (first..first + frames)
        .flat_map(|n| {
            let t = n as f64 / f64::from(rate) - peak;
            let v = (AMP * (TAU * HZ * t).cos()).round() as i16;
            [v.to_le_bytes(), v.to_le_bytes()].concat()
        })
        .collect()
}

/// Plays the tracks, each written `piece` bytes at a time, and returns the output with the
/// sample where each track starts.
fn play_pieces(
    cfg: EngineConfig,
    out: MemoryOutput,
    tracks: &[(u32, Vec<u8>)],
    piece: usize,
) -> (Vec<i32>, Vec<usize>) {
    let mut r = rig(cfg, out);
    for (rate, bytes) in tracks {
        let first = piece.min(bytes.len());
        let mut p = r.stream(start(pcm_at(*rate, 2), false), &bytes[..first], true);
        for part in bytes[first..].chunks(piece) {
            if let Some(p) = p.as_mut() {
                p.write_all(part).unwrap();
            }
            r.engine.step();
        }
        drop(p);
        r.until(&PlayerEvent::DecodeComplete);
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    let at = started_at(&mut r, tracks.len());
    r.until(&PlayerEvent::PlaybackEnded);
    (r.out.samples(), at)
}

fn converted(from: u32, to: u32, chunk: usize, bytes: &[u8]) -> Vec<i32> {
    let mut s = Resampler::new(from, to, 2, chunk).unwrap();
    let mut out = Vec::new();
    s.push(&pcm::s16le(bytes), &mut out).unwrap();
    s.finish(&mut out).unwrap();
    out
}

/// Left channel of the output, as a share of the tone's amplitude.
fn left(out: &[i32]) -> Vec<f64> {
    out.chunks(2)
        .map(|f| f64::from(f[0]) / (AMP * 65_536.0))
        .collect()
}

/// Least-squares fit of the 1 kHz tone at 48 kHz over `range`: its cosine and sine parts.
fn fit(x: &[f64], range: std::ops::Range<usize>) -> [f64; 2] {
    let w = TAU * HZ / 48_000.0;
    let (mut cc, mut ss, mut cs, mut xc, mut xs) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for j in range {
        let (s, c) = (w * j as f64).sin_cos();
        (cc, ss, cs) = (cc + c * c, ss + s * s, cs + c * s);
        (xc, xs) = (xc + x[j] * c, xs + x[j] * s);
    }
    let det = cc * ss - cs * cs;
    [(xc * ss - xs * cs) / det, (xs * cc - xc * cs) / det]
}

/// Largest gap over `range` to the tone each side of `at` settles on, away from the
/// boundary: a converted track may lag a fraction of a frame behind a native one.
fn worst(x: &[f64], at: usize, range: std::ops::Range<usize>) -> f64 {
    let w = TAU * HZ / 48_000.0;
    let sides = [
        fit(x, at - 6_000..at - 3_000),
        fit(x, at + 3_000..at + 6_000),
    ];
    range
        .map(|j| {
            let [a, b] = sides[usize::from(j >= at)];
            let (s, c) = (w * j as f64).sin_cos();
            (x[j] - a * c - b * s).abs()
        })
        .fold(0.0, f64::max)
}

#[test]
fn two_tracks_at_the_same_rates_are_converted_as_one_whatever_the_block_sizes() {
    // 30_025 frames end on a peak of the 1 kHz cosine at 44.1 kHz.
    let (first, second) = (30_025, 20_000);
    let peak = first as f64 / 44_100.0;
    let a = cosine(44_100, 0, first, peak);
    let b = cosine(44_100, first, second, peak);
    let joined = [a.clone(), b.clone()].concat();
    for chunk in [1024, 333] {
        let want = converted(44_100, 48_000, chunk, &joined);
        for piece in [joined.len(), 4096, 1000] {
            let (cfg, out) = cfg_at(&[48_000], chunk);
            let tracks = [(44_100, a.clone()), (44_100, b.clone())];
            let (got, at) = play_pieces(cfg, out, &tracks, piece);
            assert_eq!(got.len(), want.len(), "chunk {chunk}, piece {piece}");
            let off = got.iter().zip(&want).map(|(g, w)| g.abs_diff(*w)).max();
            assert!(off <= Some(1), "chunk {chunk}, piece {piece}: {off:?}");
            // 30_025 frames at 44.1 kHz are 32_680.3 at 48 kHz.
            assert!(
                at[1].abs_diff(2 * 32_680) <= 2,
                "chunk {chunk}, piece {piece}: {at:?}"
            );
        }
    }
}

/// The dip at a boundary where the conversion changes, on a peak of a 1 kHz tone, as a share
/// of its amplitude.
fn dip(second: u32) -> f64 {
    // 29_988 frames at 44.1 kHz are exactly 32_640 at 48 kHz: the ideal tone needs no
    // rounding of the boundary.
    let (first, frames) = (29_988, 32_640);
    let peak = first as f64 / 44_100.0;
    let a = cosine(44_100, 0, first, peak);
    let b = cosine(second, 0, frames * second as usize / 48_000, 0.0);
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let (got, at) = play_pieces(cfg, out, &[(44_100, a), (second, b)], 4096);
    assert_eq!(at[1], 2 * frames);
    let x = left(&got);
    let calm = worst(&x, frames, frames - 8_000..frames - 6_000);
    let seam = worst(&x, frames, frames - 2_000..frames + 2_000);
    eprintln!(
        "44.1 kHz then {second} Hz into 48 kHz: {:.1} % at the boundary, {:.3} % elsewhere",
        seam * 100.0,
        calm * 100.0
    );
    assert!(calm < 0.001, "{calm}");
    seam
}

#[test]
fn a_boundary_where_the_conversion_changes_dips_by_less_than_two_thirds_of_the_tone() {
    let native = dip(48_000);
    let other = dip(96_000);
    assert!(native > 0.5 && native < 0.65, "{native}");
    assert!(other > 0.5 && other < 0.65, "{other}");
}

#[test]
fn a_boundary_at_the_same_rates_does_not_dip() {
    let (first, frames) = (29_988, 32_640);
    let peak = first as f64 / 44_100.0;
    let a = cosine(44_100, 0, first, peak);
    let b = cosine(44_100, first, first, peak);
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let (got, _) = play_pieces(cfg, out, &[(44_100, a), (44_100, b)], 4096);
    let seam = worst(&left(&got), frames, frames - 2_000..frames + 2_000);
    assert!(seam < 0.001, "{seam}");
}

/// The largest gap between `got` and `want` over the samples both hold.
fn off(got: &[i32], want: &[i32]) -> Option<u32> {
    got.iter().zip(want).map(|(g, w)| g.abs_diff(*w)).max()
}

#[test]
fn a_fade_in_at_the_same_rates_leaves_the_end_of_the_track_before_whole() {
    let a = cosine(44_100, 0, 30_025, 0.0);
    let b = cosine(44_100, 30_025, 20_000, 0.0);
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let mut r = rig(cfg, out);
    r.stream(start(pcm_at(44_100, 2), false), &a, false);
    r.until(&PlayerEvent::DecodeComplete);
    let fade_in = StreamStart {
        transition: Transition::FadeIn,
        transition_secs: 1,
        ..start(pcm_at(44_100, 2), false)
    };
    r.stream(fade_in, &b, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    let at = started_at(&mut r, 2);
    r.until(&PlayerEvent::PlaybackEnded);
    let want = converted(44_100, 48_000, 1024, &a);
    assert_eq!(at[1], want.len());
    assert!(off(&r.out.samples()[..want.len()], &want) <= Some(1));
}

/// The track and the frames its filter holds once all of it is in.
fn held_track(chunk: usize) -> (Vec<u8>, usize) {
    let a = cosine(44_100, 0, 30_025, 0.0);
    let mut s = Resampler::new(44_100, 48_000, 2, chunk).unwrap();
    s.push(&pcm::s16le(&a), &mut Vec::new()).unwrap();
    let held = s.pending();
    assert!(held > 100, "{held}");
    (a, held)
}

#[test]
fn a_last_converted_track_plays_the_frames_its_filter_holds() {
    for chunk in [1024, 333] {
        let (a, _) = held_track(chunk);
        let (cfg, out) = cfg_at(&[48_000], chunk);
        let mut r = rig(cfg, out);
        r.stream(start(pcm_at(44_100, 2), true), &a, false);
        let ev = r.until(&PlayerEvent::PlaybackEnded);
        assert!(!ev.contains(&PlayerEvent::StreamStarved), "{ev:?}");
        let want = converted(44_100, 48_000, chunk, &a);
        // 30_025 frames at 44.1 kHz are 32_680.3 at 48 kHz.
        assert_eq!(want.len(), 2 * 32_680);
        let got = r.out.samples();
        assert_eq!(got.len(), want.len(), "chunk {chunk}");
        assert!(off(&got, &want) <= Some(1), "chunk {chunk}");
    }
}

#[test]
fn a_converted_track_fading_out_fades_the_frames_its_filter_holds_too() {
    let (a, held) = held_track(1024);
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let mut r = rig(cfg, out);
    let fade_out = StreamStart {
        transition: Transition::FadeOut,
        transition_secs: 1,
        ..start(pcm_at(44_100, 2), true)
    };
    r.stream(fade_out, &a, false);
    r.until(&PlayerEvent::PlaybackEnded);
    let got = r.out.samples();
    assert_eq!(got.len(), 2 * 32_680);
    // The fade spans the whole track: the frames its filter held end it at a few per cent.
    let end = left(&got[got.len() - 2 * held..]);
    let loudest = end.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    assert!(loudest < 0.05, "{loudest}");
}
