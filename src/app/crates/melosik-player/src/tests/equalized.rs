use melosik_core::LocalSound;
use melosik_testkit::fixtures::sine;

use super::boundaries::{about, logged, pcm_at};
use super::gapless::{DOUBLE, HALF, s16, with_gain};
use super::transitions::{RATE, played, tone, tr};
use super::*;
use crate::equalizer::Equalizer;
use crate::{EqConfig, EqFilter, EqKind, EqLimiter};

const HALVED: Gain = Gain {
    left: HALF,
    right: HALF,
};
const LOUD: Gain = Gain {
    left: DOUBLE,
    right: DOUBLE,
};
const UNITY: i64 = 0x1_0000;

/// Blocks are not cut at the same places in the engine and in [`Chain`]: the limiter gain snaps
/// to unity on another frame, one step of 32 bits away.
const STEP: u32 = 1;

fn filter(kind: EqKind, freq_hz: f64, q: f64, gain_db: f64) -> EqFilter {
    EqFilter {
        kind,
        freq_hz,
        q,
        gain_db,
    }
}

fn speaker() -> EqConfig {
    EqConfig {
        filters: [0.5412, 1.3066]
            .map(|q| filter(EqKind::Highpass, 60.0, q, 0.0))
            .to_vec(),
        preamp_db: 0.0,
        limiter: Some(EqLimiter {
            threshold_db: -2.5,
            release_ms: 100,
        }),
    }
}

fn with(eq: EqConfig) -> EngineConfig {
    EngineConfig {
        eq,
        ..EngineConfig::default()
    }
}

/// The same processing in one go, without the engine.
struct Chain(Equalizer);

impl Chain {
    fn new(cfg: &EqConfig, rate: u32, channels: u16) -> Self {
        let mut eq = Equalizer::new(cfg).unwrap();
        eq.open(rate, channels, 1024);
        Self(eq)
    }

    fn of(&mut self, samples: &[i32], replay: i64) -> Vec<i32> {
        let mut out = samples.to_vec();
        self.0.process(&mut out, replay);
        out
    }
}

/// A stereo tone near full scale, off its zero crossing at any multiple of a chunk.
fn bass(rate: u32, frames: usize) -> (Vec<u8>, Vec<i32>) {
    let mono = sine(rate, 97.0, frames, 0x7000_0000);
    let s: Vec<i16> = mono
        .iter()
        .flat_map(|&v| [(v >> 16) as i16, (v >> 17) as i16])
        .collect();
    (s16(&s), s.iter().map(|&v| i32::from(v) << 16).collect())
}

fn close_to(got: &[i32], want: &[i32], step: u32) {
    assert_eq!(got.len(), want.len());
    let at = got
        .iter()
        .zip(want)
        .position(|(a, b)| a.abs_diff(*b) > step);
    if let Some(i) = at {
        panic!("sample {i}: {} for {}", got[i], want[i]);
    }
}

fn halved(samples: &[i32]) -> Vec<i32> {
    samples.iter().map(|v| v >> 1).collect()
}

fn local(rate: u32, samples: &[i32], gain: Gain, ramp: Duration) -> PlayerCommand {
    PlayerCommand::PlayLocal(LocalSound {
        rate,
        channels: 2,
        samples: samples.into(),
        gain,
        ramp,
    })
}

/// An engine playing `bytes` since `steps` steps.
fn playing(cfg: EngineConfig, bytes: &[u8], steps: usize) -> Rig {
    let mut r = rig(cfg, MemoryOutput::new());
    r.stream(start(raw_le(), true), bytes, false);
    r.until(&PlayerEvent::TrackStarted);
    for _ in 1..steps {
        r.engine.step();
    }
    r
}

#[test]
fn without_an_equalizer_a_stream_and_the_alarm_sound_keep_every_bit() {
    let (bytes, samples) = bass(44_100, 5000);
    let out = |eq: EqConfig| {
        let mut r = playing(with(eq.clone()), &bytes, 1);
        r.until(&PlayerEvent::PlaybackEnded);
        let mut alarm = rig(with(eq), MemoryOutput::new());
        alarm.cmd(local(44_100, &samples, Gain::UNITY, Duration::ZERO));
        for _ in 0..4 {
            alarm.engine.step();
        }
        (r.out.samples(), alarm.out.samples())
    };
    let (stream, alarm) = out(EqConfig::default());
    assert_eq!(stream, samples);
    assert_eq!(alarm, samples[..alarm.len()]);
    // The same comparison sees the filters when they run.
    let (stream, alarm) = out(speaker());
    assert_ne!(stream, samples);
    assert_ne!(alarm, samples[..alarm.len()]);
}

#[test]
fn two_gapless_tracks_are_shaped_as_one() {
    let (bytes, samples) = bass(44_100, 10_000);
    let mut r = rig(with(speaker()), MemoryOutput::new());
    let (a, b) = bytes.split_at(4 * 4321);
    for part in [a, b] {
        r.stream(start(raw_le(), false), part, false);
        r.until(&PlayerEvent::DecodeComplete);
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    let want = Chain::new(&speaker(), 44_100, 2).of(&samples, UNITY);
    close_to(&r.out.samples(), &want, STEP);
}

#[test]
fn the_volume_comes_after_the_limiter_and_leaves_the_filters_alone() {
    let (bytes, samples) = bass(44_100, 40_000);
    let mut r = playing(with(speaker()), &bytes, 3);
    let n = r.out.samples().len();
    r.cmd(PlayerCommand::Volume(HALVED));
    r.until(&PlayerEvent::PlaybackEnded);
    let want = Chain::new(&speaker(), 44_100, 2).of(&samples, UNITY);
    let out = r.out.samples();
    close_to(&out[..n], &want[..n], STEP);
    // 20 000 samples are far past the volume ramp.
    close_to(&out[n + 20_000..], &halved(&want[n + 20_000..]), STEP);
}

#[test]
fn nothing_leaves_above_the_threshold_with_every_gain_above_unity() {
    let mut eq = speaker();
    eq.preamp_db = 12.0;
    eq.filters.push(filter(EqKind::Peaking, 97.0, 1.0, 12.0));
    let top = (10f64.powf(-2.5 / 20.0) * 2_147_483_648.0) as i32;
    let (bytes, samples) = bass(44_100, 20_000);
    let mut r = rig(with(eq.clone()), MemoryOutput::new());
    r.cmd(PlayerCommand::Volume(LOUD));
    r.stream(with_gain(raw_le(), true, DOUBLE), &bytes, false);
    r.until(&PlayerEvent::PlaybackEnded);
    r.cmd(local(44_100, &samples, LOUD, Duration::ZERO));
    for _ in 0..20 {
        r.engine.step();
    }
    let out = r.out.samples();
    assert!(out.len() > 2 * samples.len());
    let peak = |s: &[i32]| s.iter().map(|v| v.unsigned_abs()).max().unwrap();
    assert_eq!(peak(&out[..samples.len()]), top.unsigned_abs());
    assert_eq!(peak(&out[samples.len()..]), top.unsigned_abs());
    // Without an equalizer there is no limiter to stay under: the gain is applied in full.
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::Volume(LOUD));
    r.stream(start(raw_le(), true), &bytes, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(peak(&r.out.samples()), i32::MAX.unsigned_abs() + 1);
}

#[test]
fn a_mixer_after_the_limiter_is_never_set_above_unity() {
    let left = Gain {
        left: DOUBLE,
        right: HALF,
    };
    let given = |cfg, g| {
        let mut out = MemoryOutput::new();
        out.hw_volume = true;
        let mut r = rig(cfg, out);
        r.cmd(PlayerCommand::Volume(g));
        r.out.with(|o| o.volumes.last().copied())
    };
    let held = Gain {
        right: HALF,
        ..Gain::UNITY
    };
    assert_eq!(given(with(speaker()), left), Some(held));
    assert_eq!(given(with(speaker()), LOUD), Some(Gain::UNITY));
    assert_eq!(given(with(speaker()), HALVED), Some(HALVED));
    assert_eq!(given(EngineConfig::default(), left), Some(left));
}

#[test]
fn a_crossfade_is_shaped_as_the_mix_it_is() {
    let eq = speaker();
    for (a, b) in [(0, 0), (HALF, DOUBLE), (DOUBLE, HALF), (DOUBLE, DOUBLE)] {
        let tracks = [
            (tr(Transition::None, 0, a), tone(0x1000, 1500)),
            (tr(Transition::Crossfade, 1, b), tone(-0x1800, 2000)),
        ];
        let (plain, _) = played(&tracks);
        let mut r = rig(with(eq.clone()), MemoryOutput::new());
        super::transitions::play(&mut r, &tracks);
        let want = Chain::new(&eq, RATE, 1).of(&plain, UNITY);
        // The gains of the mix are truncated at 16 bits, before or after the common part.
        close_to(&r.out.samples(), &want, 1 << 14);
    }
}

#[test]
fn a_crossfade_above_full_scale_meets_the_limiter_and_is_not_clipped() {
    let eq = EqConfig {
        limiter: Some(EqLimiter {
            threshold_db: -6.0,
            release_ms: 100,
        }),
        ..EqConfig::default()
    };
    // Left and right apart by a factor of two: clipping would bring them closer.
    let side = |v: i16| s16(&[v, v / 2].repeat(1500));
    let track = |t, secs, v| {
        let s = StreamStart {
            format: pcm_at(RATE, 2),
            ..tr(t, secs, 4 * DOUBLE)
        };
        (s, side(v))
    };
    let mut r = rig(with(eq), MemoryOutput::new());
    let tracks = [
        track(Transition::None, 0, 0x4000),
        track(Transition::Crossfade, 1, 0x3000),
    ];
    super::transitions::play(&mut r, &tracks);
    let out = r.out.samples();
    assert_eq!(out.len(), 2 * 2000);
    for (i, f) in out.as_chunks::<2>().0.iter().enumerate() {
        assert!(f[0].abs_diff(f[1] * 2) < 1 << 10, "frame {i}: {f:?}");
    }
}

/// Plays, pauses with `delay` frames left in the output, plays on. Returns what came out, what
/// went in, and the samples written before the pause.
fn paused(delay: u64, fails: bool) -> (Vec<i32>, Vec<i32>, usize) {
    let (bytes, samples) = bass(44_100, 10_000);
    let mut r = playing(with(speaker()), &bytes, 3);
    r.cmd(PlayerCommand::Pause);
    r.engine.step();
    let n = r.out.samples().len();
    r.out.with(|o| {
        o.delay = delay;
        o.delay_fails = fails;
    });
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    (r.out.samples(), samples, n)
}

#[test]
fn a_pause_the_output_heard_the_end_of_starts_the_filters_again() {
    for fails in [false, true] {
        let (out, samples, n) = paused(0, fails);
        assert!(0 < n && n < samples.len());
        let mut want = Chain::new(&speaker(), 44_100, 2).of(&samples[..n], UNITY);
        want.extend(Chain::new(&speaker(), 44_100, 2).of(&samples[n..], UNITY));
        close_to(&out, &want, STEP);
    }
}

#[test]
fn a_pause_shorter_than_what_the_output_holds_goes_on_with_the_same_filters() {
    let (out, samples, _) = paused(500, false);
    let want = Chain::new(&speaker(), 44_100, 2).of(&samples, UNITY);
    close_to(&out, &want, STEP);
}

#[test]
fn a_timed_silence_lets_the_filters_ring_out_and_a_skip_goes_on_from_the_last_frame() {
    let (bytes, samples) = bass(44_100, 20_000);
    let ms = Duration::from_millis(50);
    let frames = 2205;
    let mut chain = Chain::new(&speaker(), 44_100, 2);
    let mut r = playing(with(speaker()), &bytes, 3);
    let n = r.out.samples().len();
    r.cmd(PlayerCommand::PauseFor(ms));
    r.until(&PlayerEvent::PlaybackEnded);
    let mut heard = samples[..n].to_vec();
    heard.resize(n + 2 * frames, 0);
    heard.extend(&samples[n..]);
    let out = r.out.samples();
    close_to(&out, &chain.of(&heard, UNITY), STEP);
    assert_ne!(out[n], 0);

    let mut chain = Chain::new(&speaker(), 44_100, 2);
    let mut r = playing(with(speaker()), &bytes, 3);
    let n = r.out.samples().len();
    r.cmd(PlayerCommand::Skip(ms));
    r.until(&PlayerEvent::PlaybackEnded);
    let mut heard = samples[..n].to_vec();
    heard.extend(&samples[n + 2 * frames..]);
    close_to(&r.out.samples(), &chain.of(&heard, UNITY), STEP);
}

#[test]
fn a_timed_silence_stays_silent_without_an_equalizer() {
    let (bytes, samples) = bass(44_100, 20_000);
    let mut r = playing(EngineConfig::default(), &bytes, 3);
    let n = r.out.samples().len();
    r.cmd(PlayerCommand::PauseFor(Duration::from_millis(50)));
    r.until(&PlayerEvent::PlaybackEnded);
    let mut want = samples[..n].to_vec();
    want.resize(n + 2 * 2205, 0);
    want.extend(&samples[n..]);
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_reopened_output_starts_the_filters_again() {
    let cfg = EngineConfig {
        reopen_ms: 0,
        ..with(speaker())
    };
    let (bytes, samples) = bass(44_100, 10_000);
    let mut r = playing(cfg, &bytes, 3);
    let n = r.out.samples().len();
    r.out.with(|o| {
        o.failing_writes = 1;
        o.delay = 500;
    });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| o.opens), 2);
    // What the output refused is played again, by filters that start again.
    let mut want = Chain::new(&speaker(), 44_100, 2).of(&samples[..n], UNITY);
    want.extend(Chain::new(&speaker(), 44_100, 2).of(&samples[n..], UNITY));
    close_to(&r.out.samples(), &want, STEP);
}

#[test]
fn the_filters_are_made_for_the_rate_of_the_output() {
    let mut r = rig(with(speaker()), MemoryOutput::new());
    let (a, first) = bass(44_100, 6000);
    let (b, second) = bass(48_000, 6000);
    r.stream(start(raw_le(), true), &a, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(pcm_at(48_000, 2), true), &b, false);
    r.until(&PlayerEvent::PlaybackEnded);
    let mut want = Chain::new(&speaker(), 44_100, 2).of(&first, UNITY);
    want.extend(Chain::new(&speaker(), 48_000, 2).of(&second, UNITY));
    close_to(&r.out.samples(), &want, STEP);

    // A converted track: the rate of the filters is not its own.
    let converted = |eq| {
        let cfg = EngineConfig {
            rates: vec![48_000],
            ..with(eq)
        };
        let mut r = playing(cfg, &a, 1);
        r.until(&PlayerEvent::PlaybackEnded);
        r.out.samples()
    };
    let want = Chain::new(&speaker(), 48_000, 2).of(&converted(EqConfig::default()), UNITY);
    close_to(&converted(speaker()), &want, STEP);
}

#[test]
fn the_alarm_sound_over_a_stream_keeps_the_filters_going_both_ways() {
    let (bytes, samples) = bass(44_100, 12_000);
    let alarm: Vec<i32> = samples.iter().rev().copied().collect();
    let mut r = playing(with(speaker()), &bytes, 3);
    let n = r.out.samples().len();
    r.cmd(local(44_100, &alarm, Gain::UNITY, Duration::ZERO));
    for _ in 0..4 {
        r.engine.step();
    }
    let m = r.out.samples().len() - n;
    assert!(m > 0 && m < alarm.len());
    r.cmd(PlayerCommand::StopLocal);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| o.opens), 1);
    let mut heard = samples[..n].to_vec();
    heard.extend(&alarm[..m]);
    let out = r.out.samples();
    // The stream may be dropped or go on under the alarm: what follows is its own tail.
    heard.extend(&samples[samples.len() - (out.len() - n - m)..]);
    close_to(
        &out,
        &Chain::new(&speaker(), 44_100, 2).of(&heard, UNITY),
        STEP,
    );
}

#[test]
fn an_alarm_sound_written_in_part_is_shaped_once() {
    let (_, samples) = bass(44_100, 3000);
    let out = |max_frames| {
        let mut out = MemoryOutput::new();
        out.max_frames = max_frames;
        let mut r = rig(with(speaker()), out);
        r.cmd(local(44_100, &samples, HALVED, Duration::from_millis(100)));
        for _ in 0..200 {
            r.engine.step();
        }
        r.out.samples()
    };
    let whole = out(None);
    let parts = out(Some(100));
    // Each chunk ends in a write of 24 frames: enough for several turns of the sound.
    assert!(parts.len() > 5 * samples.len());
    assert_eq!(parts, whole[..parts.len()]);
}

#[test]
fn a_filter_past_half_the_rate_of_a_track_is_left_out_with_a_warning() {
    let mut eq = speaker();
    eq.filters.push(filter(EqKind::Lowpass, 20_000.0, 0.7, 0.0));
    let (bytes, samples) = bass(22_050, 6000);
    let mut r = rig(with(eq), MemoryOutput::new());
    r.stream(start(pcm_at(22_050, 2), true), &bytes, false);
    let (_, log) = logged(|| r.until(&PlayerEvent::PlaybackEnded));
    let warned = about(&log, "left out");
    assert_eq!(warned.len(), 1, "{log:?}");
    assert_eq!(warned[0].level, tracing::Level::WARN);
    let want = Chain::new(&speaker(), 22_050, 2).of(&samples, UNITY);
    close_to(&r.out.samples(), &want, STEP);
}

#[test]
fn the_start_says_what_shapes_the_sound() {
    let said = |eq| {
        let (_, log) = logged(|| rig(with(eq), MemoryOutput::new()));
        let lines = about(&log, "equalizer");
        assert_eq!(lines.len(), 1, "{log:?}");
        assert_eq!(lines[0].level, tracing::Level::INFO);
        format!("{:?}", lines[0])
    };
    let off = said(EqConfig::default());
    assert!(off.contains("no equalizer"), "{off}");
    let mut eq = speaker();
    let on = said(eq.clone());
    for part in [
        "with limiter",
        r#"("filters", "2")"#,
        r#"("preamp_db", "0.0")"#,
        r#"("threshold_db", "-2.5")"#,
        r#"("release_ms", "100")"#,
    ] {
        assert!(on.contains(part), "{part}: {on}");
    }
    eq.limiter = None;
    let on = said(eq);
    assert!(on.contains("without limiter"), "{on}");
}
