use super::boundaries::{pcm_at, started_at};
use super::gapless::{started, with_gain};
use super::transitions::{A, B, tone};
use super::*;
use crate::engine::target_rate;

pub(super) fn at_rates(rates: &[u32]) -> (EngineConfig, MemoryOutput) {
    let cfg = EngineConfig {
        rates: rates.to_vec(),
        ..EngineConfig::default()
    };
    let mut out = MemoryOutput::new();
    out.rates = rates.to_vec();
    (cfg, out)
}

fn frames_at(rate: u32, from: u32, frames: usize) -> usize {
    (frames as u64 * u64::from(rate)).div_ceil(u64::from(from)) as usize
}

#[test]
fn the_target_is_the_nearest_rate_above_else_the_highest() {
    let cfg = |rates: &[u32], resample| EngineConfig {
        rates: rates.to_vec(),
        resample,
        ..EngineConfig::default()
    };
    let both = cfg(&[96_000, 48_000], true);
    assert_eq!(target_rate(&both, 44_100), 48_000);
    assert_eq!(target_rate(&both, 48_000), 48_000);
    assert_eq!(target_rate(&both, 88_200), 96_000);
    assert_eq!(target_rate(&both, 192_000), 96_000);
    assert_eq!(target_rate(&both, 8_000), 48_000);
    assert_eq!(target_rate(&cfg(&[], true), 44_100), 44_100);
    assert_eq!(target_rate(&cfg(&[48_000], false), 44_100), 44_100);
}

#[test]
fn a_track_at_a_rate_the_output_takes_is_played_bit_exact() {
    for (format, bytes) in [(raw_le(), RAW), (StreamFormat::Flac, FLAC)] {
        let (cfg, out) = at_rates(&[48_000, 44_100]);
        let mut r = rig(cfg, out);
        r.stream(start(format, true), bytes, false);
        r.until(&PlayerEvent::PlaybackEnded);
        assert_eq!(r.out.samples(), pcm::s16le(RAW));
        assert_eq!(r.out.with(|o| o.format.map(|f| f.rate)), Some(44_100));
    }
}

#[test]
fn a_track_at_another_rate_is_converted_to_the_length_the_ratio_gives() {
    let (cfg, out) = at_rates(&[96_000, 48_000]);
    let mut r = rig(cfg, out);
    r.stream(start(raw_le(), true), RAW, false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 1, "{ev:?}");
    assert_eq!(r.out.with(|o| o.format.map(|f| f.rate)), Some(48_000));
    let got = r.out.samples().len() / 2;
    let want = frames_at(48_000, 44_100, RAW.len() / 4);
    assert!(got.abs_diff(want) <= 1, "{got} frames, not {want}");
}

#[test]
fn tracks_at_44_1_and_48_khz_share_one_open_output_and_the_second_stays_exact() {
    let (cfg, out) = at_rates(&[48_000]);
    let mut r = rig(cfg, out);
    let (a, b) = (&RAW[..20_000], &RAW[20_000..40_000]);
    r.stream(start(pcm_at(44_100, 2), false), a, false);
    r.until(&PlayerEvent::DecodeComplete);
    // Both tracks reach the queue at 48 kHz: the second one decodes without waiting for the
    // output to drain and reopen.
    r.stream(start(pcm_at(48_000, 2), false), b, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 2, "{ev:?}");
    assert!(!ev.contains(&PlayerEvent::OutputUnderrun), "{ev:?}");
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 0));
    let out = r.out.samples();
    let first = frames_at(48_000, 44_100, a.len() / 4);
    assert!((out.len() / 2).abs_diff(first + b.len() / 4) <= 1);
    assert_eq!(out[out.len() - b.len() / 2..], pcm::s16le(b)[..]);
}

#[test]
fn a_crossfade_between_two_rates_overlaps_at_the_output_rate() {
    let (cfg, out) = at_rates(&[48_000]);
    let mut r = rig(cfg, out);
    let fade = StreamStart {
        transition: Transition::Crossfade,
        transition_secs: 1,
        threshold: 0,
        ..with_gain(pcm_at(48_000, 1), false, 0)
    };
    r.stream(start(pcm_at(44_100, 1), false), &tone(A, 88_200), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(fade, &tone(B, 72_000), false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    let at = started_at(&mut r, 2);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| o.opens), 1);
    let out = r.out.samples();
    // A full period of 48000 output frames is shared by both tracks.
    assert_eq!(out.len(), 96_000 + 72_000 - 48_000);
    assert_eq!(at[1], 96_000 - 48_000);
    let (a, b) = (i32::from(A) << 16, i32::from(B) << 16);
    let mid = out[at[1] + 24_000];
    assert!(mid.abs_diff((a + b) / 2) < 1 << 16, "{mid} halfway");
}

#[test]
fn with_conversion_off_a_rate_the_output_refuses_drops_the_track() {
    let (mut cfg, out) = at_rates(&[48_000]);
    cfg.resample = false;
    let mut r = rig(cfg, out);
    r.stream(start(raw_le(), true), RAW, false);
    r.until_match(|e| matches!(e, PlayerEvent::OutputRefused(_)));
    assert!(r.out.samples().is_empty());
}
