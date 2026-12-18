use super::boundaries::pcm_at;
use super::gapless::{DOUBLE, HALF, halved, started, with_gain};
use super::transitions::{A, play, tone};
use super::*;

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

/// Interleaved 16-bit little-endian noise from a fixed seed, kept small so that the
/// converter never saturates.
fn noise(seed: u64, frames: usize, channels: usize) -> Vec<u8> {
    let mut x = seed | 1;
    (0..frames * channels)
        .flat_map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ((x >> 40) as i16 / 4).to_le_bytes()
        })
        .collect()
}

fn expected_frames(frames: usize, from: u32, to: u32) -> usize {
    (frames as u64 * u64::from(to)).div_ceil(u64::from(from)) as usize
}

/// Plays one stream written to the engine `piece` bytes at a time, and returns the output.
fn play_pieces(
    cfg: EngineConfig,
    out: MemoryOutput,
    format: StreamFormat,
    bytes: &[u8],
    piece: usize,
) -> Vec<i32> {
    let mut r = rig(cfg, out);
    let first = piece.min(bytes.len());
    let mut p = r.stream(start(format, true), &bytes[..first], true);
    for part in bytes[first..].chunks(piece) {
        if let Some(p) = p.as_mut() {
            p.write_all(part).unwrap();
        }
        for _ in 0..3 {
            r.engine.step();
        }
    }
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    r.out.samples()
}

const PAIRS: [(u32, u32); 5] = [
    (44_100, 48_000),
    (96_000, 48_000),
    (22_050, 48_000),
    (48_000, 44_100),
    (88_200, 96_000),
];

#[test]
fn the_output_holds_the_input_frames_times_the_ratio_at_any_chunk_and_write_size() {
    for (from, to) in PAIRS {
        for channels in [1usize, 2] {
            let frames = 12_345;
            let bytes = noise(u64::from(from) + channels as u64, frames, channels);
            let format = pcm_at(from, channels as u8);
            let want = expected_frames(frames, from, to);
            let mut first: Option<Vec<i32>> = None;
            for chunk in [100, 1024, 4000] {
                let mut kept: Option<Vec<i32>> = None;
                for piece in [4_000, 9_996, bytes.len()] {
                    let (cfg, out) = cfg_at(&[to], chunk);
                    let got = play_pieces(cfg, out, format, &bytes, piece);
                    assert_eq!(got.len() % channels, 0);
                    let n = got.len() / channels;
                    assert!(
                        n.abs_diff(want) <= 1,
                        "{from}->{to} x{channels} chunk {chunk} piece {piece}: {n} frames, not {want}"
                    );
                    match &kept {
                        Some(k) => assert_eq!(
                            &got, k,
                            "{from}->{to} x{channels} chunk {chunk}: write size changed the audio"
                        ),
                        None => kept = Some(got),
                    }
                }
                let kept = kept.unwrap();
                match &first {
                    Some(f) => assert_eq!(
                        f.len(),
                        kept.len(),
                        "{from}->{to} x{channels}: chunk size changed the length"
                    ),
                    None => first = Some(kept),
                }
            }
        }
    }
}

#[test]
fn the_same_input_gives_the_same_output_run_after_run() {
    let bytes = noise(7, 9_000, 2);
    let run = || {
        let (cfg, out) = cfg_at(&[48_000], 1024);
        play_pieces(cfg, out, pcm_at(44_100, 2), &bytes, 6_000)
    };
    let first = run();
    for _ in 0..3 {
        assert_eq!(run(), first);
    }
}

#[test]
fn a_stream_shorter_than_a_chunk_still_gives_its_converted_frames() {
    for frames in [1usize, 2, 17, 99] {
        let bytes = noise(3, frames, 2);
        let (cfg, out) = cfg_at(&[48_000], 1024);
        let got = play_pieces(cfg, out, pcm_at(44_100, 2), &bytes, 4_000);
        let n = got.len() / 2;
        let want = expected_frames(frames, 44_100, 48_000);
        assert!(
            n.abs_diff(want) <= 1,
            "{frames} frames give {n}, not {want}"
        );
    }
}

#[test]
fn an_accepted_rate_stays_bit_exact_under_a_replay_gain() {
    for gain in [HALF, DOUBLE] {
        let (cfg, out) = cfg_at(&[44_100, 48_000], 1024);
        let mut r = rig(cfg, out);
        let bytes = noise(11, 5_000, 2);
        r.stream(with_gain(pcm_at(48_000, 2), true, gain), &bytes, false);
        r.until(&PlayerEvent::PlaybackEnded);
        let want: Vec<i32> = pcm::s16le(&bytes)
            .iter()
            .map(|&v| ((i64::from(v) * i64::from(gain)) >> 16) as i32)
            .collect();
        assert_eq!(r.out.samples(), want, "gain {gain:#x}");
        assert_eq!(r.out.with(|o| o.format.map(|f| f.rate)), Some(48_000));
    }
}

#[test]
fn a_converted_track_takes_its_replay_gain_too() {
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let mut r = rig(cfg, out);
    r.stream(
        with_gain(pcm_at(44_100, 1), true, HALF),
        &tone(A, 20_000),
        false,
    );
    r.until(&PlayerEvent::PlaybackEnded);
    let got = r.out.samples();
    let want = i64::from(A) << 15;
    let mid = got[got.len() / 2];
    assert!(
        (i64::from(mid) - want).abs() < 1 << 12,
        "{mid} for a level of {want}"
    );
}

#[test]
fn two_accepted_rates_in_a_row_keep_every_sample_and_each_its_own_gain() {
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let mut r = rig(cfg, out);
    let (a, b) = (noise(5, 3_000, 2), noise(6, 4_000, 2));
    let at = play(
        &mut r,
        &[
            (with_gain(pcm_at(48_000, 2), false, 0), a.clone()),
            (with_gain(pcm_at(48_000, 2), false, HALF), b.clone()),
        ],
    );
    let mut want = pcm::s16le(&a);
    want.extend(halved(&b));
    assert_eq!(r.out.samples(), want);
    assert_eq!(at, vec![0, 6_000]);
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 0));
}

#[test]
fn a_converted_track_between_two_exact_ones_leaves_both_exact_and_does_not_gap() {
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let mut r = rig(cfg, out);
    let (a, b, c) = (noise(1, 3_000, 2), noise(2, 6_000, 2), noise(3, 2_000, 2));
    let at = play(
        &mut r,
        &[
            (start(pcm_at(48_000, 2), false), a.clone()),
            (start(pcm_at(44_100, 2), false), b),
            (start(pcm_at(48_000, 2), false), c.clone()),
        ],
    );
    let out = r.out.samples();
    assert_eq!(&out[..a.len() / 2], &pcm::s16le(&a)[..]);
    assert_eq!(&out[out.len() - c.len() / 2..], &pcm::s16le(&c)[..]);
    let middle = expected_frames(6_000, 44_100, 48_000);
    assert!((out.len() / 2).abs_diff(3_000 + middle + 2_000) <= 1);
    assert_eq!(at[1], 6_000);
    assert!(at[2].abs_diff((3_000 + middle) * 2) <= 4, "{at:?}");
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 0));
}

#[test]
fn tracks_converted_to_two_different_rates_reopen_the_output_between_them() {
    let (cfg, out) = cfg_at(&[48_000, 96_000], 1024);
    let mut r = rig(cfg, out);
    let (a, b) = (noise(8, 6_000, 2), noise(9, 8_000, 2));
    r.stream(start(pcm_at(44_100, 2), false), &a, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(pcm_at(88_200, 2), false), &b, false);
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 2, "{ev:?}");
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
    assert_eq!(r.out.with(|o| o.format.map(|f| f.rate)), Some(96_000));
    let n = r.out.samples().len() / 2;
    let want = expected_frames(6_000, 44_100, 48_000) + expected_frames(8_000, 88_200, 96_000);
    assert!(n.abs_diff(want) <= 2, "{n} frames, not {want}");
}

/// What a track alone gives when converted.
fn solo(rates: &[u32], format: StreamFormat, bytes: &[u8]) -> Vec<i32> {
    let (cfg, out) = cfg_at(rates, 1024);
    play_pieces(cfg, out, format, bytes, bytes.len())
}

/// Plays `bytes`, with the producer of an unfinished conversion already interrupted by `cut`,
/// and returns what the output holds after the cut.
fn after_a_cut(cut: impl FnOnce(&mut Rig), format: StreamFormat, bytes: &[u8]) -> Vec<i32> {
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let mut r = rig(cfg, out);
    let unfinished = noise(21, 30_000, 2);
    let mut p = r.stream(start(pcm_at(44_100, 2), true), &unfinished[..60_000], true);
    for _ in 0..6 {
        r.engine.step();
    }
    assert!(!r.out.samples().is_empty(), "the conversion has started");
    cut(&mut r);
    drop(p.take());
    let kept = r.out.samples().len();
    r.stream(start(format, true), bytes, false);
    r.until(&PlayerEvent::PlaybackEnded);
    r.out.samples()[kept..].to_vec()
}

#[test]
fn a_flush_in_the_middle_of_a_conversion_leaves_nothing_of_it_in_the_next_track() {
    let bytes = noise(31, 8_000, 2);
    let want = solo(&[48_000], pcm_at(44_100, 2), &bytes);
    let got = after_a_cut(|r| r.cmd(PlayerCommand::Flush), pcm_at(44_100, 2), &bytes);
    assert_eq!(got, want);
}

#[test]
fn a_stop_in_the_middle_of_a_conversion_leaves_nothing_of_it_in_the_next_track() {
    let bytes = noise(32, 8_000, 2);
    let want = solo(&[48_000], pcm_at(44_100, 2), &bytes);
    let got = after_a_cut(|r| r.cmd(PlayerCommand::Stop), pcm_at(44_100, 2), &bytes);
    assert_eq!(got, want);
}

#[test]
fn a_flush_then_a_track_at_an_accepted_rate_is_played_exact() {
    let bytes = noise(33, 5_000, 2);
    let got = after_a_cut(|r| r.cmd(PlayerCommand::Flush), pcm_at(48_000, 2), &bytes);
    assert_eq!(got, pcm::s16le(&bytes));
}

#[test]
fn a_new_stream_over_an_unfinished_conversion_starts_with_a_clean_stage() {
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let mut r = rig(cfg, out);
    let unfinished = noise(41, 30_000, 2);
    let mut p = r.stream(start(pcm_at(44_100, 2), true), &unfinished[..60_000], true);
    for _ in 0..6 {
        r.engine.step();
    }
    let bytes = noise(42, 6_000, 2);
    r.stream(start(pcm_at(44_100, 2), true), &bytes, false);
    drop(p.take());
    r.until(&PlayerEvent::PlaybackEnded);
    let want = solo(&[48_000], pcm_at(44_100, 2), &bytes);
    let out = r.out.samples();
    assert_eq!(&out[out.len() - want.len()..], &want[..]);
}

#[test]
fn a_decode_error_after_the_conversion_started_ends_the_track_and_the_next_one_plays() {
    let (cfg, out) = cfg_at(&[48_000], 1024);
    let mut r = rig(cfg, out);
    r.stream(start(StreamFormat::Flac, true), &[0x55; 3_000], false);
    r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    let bytes = noise(51, 5_000, 2);
    r.stream(start(pcm_at(44_100, 2), true), &bytes, false);
    r.until(&PlayerEvent::PlaybackEnded);
    let want = solo(&[48_000], pcm_at(44_100, 2), &bytes);
    let out = r.out.samples();
    assert_eq!(&out[out.len() - want.len()..], &want[..]);
}
