use std::f64::consts::FRAC_1_SQRT_2;

use melosik_testkit::fixtures::sine;

use super::*;

const UNITY: i64 = 0x1_0000;
const RATES: [u32; 2] = [44_100, 48_000];
const BLOCK: usize = 1024;

/// Q of the two sections of a fourth-order Butterworth.
const Q: [f64; 2] = [0.5412, 1.3066];

const ALL: [EqKind; 6] = [
    EqKind::Lowpass,
    EqKind::Highpass,
    EqKind::Peaking,
    EqKind::Lowshelf,
    EqKind::Highshelf,
    EqKind::Notch,
];

fn filter(kind: EqKind, freq_hz: f64, q: f64, gain_db: f64) -> EqFilter {
    EqFilter {
        kind,
        freq_hz,
        q,
        gain_db,
    }
}

fn butterworth() -> Vec<EqFilter> {
    Q.map(|q| filter(EqKind::Highpass, 60.0, q, 0.0)).to_vec()
}

fn limiter(threshold_db: f64, release_ms: u32) -> EqConfig {
    EqConfig {
        limiter: Some(EqLimiter {
            threshold_db,
            release_ms,
        }),
        ..EqConfig::default()
    }
}

fn opened(cfg: &EqConfig, rate: u32, channels: u16) -> Equalizer {
    let mut eq = Equalizer::new(cfg).unwrap();
    eq.open(rate, channels, BLOCK);
    eq
}

fn run(eq: &mut Equalizer, samples: &[i32]) -> Vec<i32> {
    let mut out = samples.to_vec();
    for block in out.chunks_mut(BLOCK * eq.channels) {
        eq.process(block, UNITY);
    }
    out
}

/// Amplitude of the `hz` part of `x`, and the RMS of all that is not it.
fn fit(x: &[f64], rate: u32, hz: f64) -> (f64, f64) {
    let w = TAU * hz / f64::from(rate);
    let (mut cc, mut ss, mut cs, mut xc, mut xs) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (n, v) in x.iter().enumerate() {
        let (s, c) = (w * n as f64).sin_cos();
        (cc, ss, cs, xc, xs) = (cc + c * c, ss + s * s, cs + c * s, xc + v * c, xs + v * s);
    }
    let det = cc * ss - cs * cs;
    let (a, b) = ((xc * ss - xs * cs) / det, (xs * cc - xc * cs) / det);
    let left: f64 = x
        .iter()
        .enumerate()
        .map(|(n, v)| {
            let (s, c) = (w * n as f64).sin_cos();
            (v - a * c - b * s).powi(2)
        })
        .sum();
    (a.hypot(b), (left / x.len() as f64).sqrt())
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

fn threshold(db: f64) -> i32 {
    (10f64.powf(db / 20.0) * FULL_SCALE) as i32
}

/// Square of the response of the analog prototype each cookbook type comes from, `s` = j·`w`
/// with `w` the frequency over the corner, both warped by the bilinear transform.
fn prototype(f: &EqFilter, rate: u32, hz: f64) -> f64 {
    let warp = |f: f64| (PI * f / f64::from(rate)).tan();
    let w = warp(hz) / warp(f.freq_hz);
    let a = 10f64.powf(f.gain_db / 40.0);
    let q = f.q;
    let r = a.sqrt() / q;
    // |c0 + c1·s + c2·s²|
    let abs = |[c0, c1, c2]: [f64; 3]| (c0 - c2 * w * w).hypot(c1 * w);
    let (num, den, k) = match f.kind {
        EqKind::Lowpass => ([1.0, 0.0, 0.0], [1.0, 1.0 / q, 1.0], 1.0),
        EqKind::Highpass => ([0.0, 0.0, 1.0], [1.0, 1.0 / q, 1.0], 1.0),
        EqKind::Notch => ([1.0, 0.0, 1.0], [1.0, 1.0 / q, 1.0], 1.0),
        EqKind::Peaking => ([1.0, a / q, 1.0], [1.0, 1.0 / (a * q), 1.0], 1.0),
        EqKind::Lowshelf => ([a, r, 1.0], [1.0, r, a], a),
        EqKind::Highshelf => ([1.0, r, a], [a, r, 1.0], a),
    };
    k * abs(num) / abs(den)
}

#[test]
fn each_type_answers_as_its_analog_prototype_at_both_rates() {
    for rate in RATES {
        for kind in ALL {
            for (freq, q, gain) in [(60.0, 1.3066, 6.0), (1000.0, FRAC_1_SQRT_2, -9.0)] {
                let f = filter(kind, freq, q, gain);
                let cfg = EqConfig {
                    filters: vec![f],
                    ..EqConfig::default()
                };
                for hz in [30.0, 57.0, 200.0, 990.0, 1700.0, 15_000.0] {
                    let mut eq = opened(&cfg, rate, 1);
                    let tone = sine(rate, hz, 2 * rate as usize, 1 << 28);
                    let out: Vec<f64> = run(&mut eq, &tone)[rate as usize..]
                        .iter()
                        .map(|&v| f64::from(v) / f64::from(1 << 28))
                        .collect();
                    let (got, want) = (fit(&out, rate, hz).0, prototype(&f, rate, hz));
                    assert!(
                        (got - want).abs() < 1e-6 * want.max(0.01),
                        "{f:?} at {rate}, {hz} Hz: {got} for {want}"
                    );
                }
            }
        }
    }
}

// docs/hardware/audio.md, "High-pass filter".
#[test]
fn the_high_pass_of_the_speaker_has_the_documented_coefficients() {
    let table = [
        (
            0.992146079812,
            -1.984292159624,
            -1.984255907290,
            0.984328411958,
        ),
        (
            0.996721200037,
            -1.993442400074,
            -1.993405980568,
            0.993478819580,
        ),
        (
            0.992780954267,
            -1.985561908534,
            -1.985531288358,
            0.985592528709,
        ),
        (
            0.996988158272,
            -1.993976316544,
            -1.993945566607,
            0.994007066481,
        ),
    ];
    let sections = RATES
        .iter()
        .flat_map(|rate| butterworth().into_iter().map(move |f| (f, *rate)));
    for ((f, rate), (b0, b1, a1, a2)) in sections.zip(table) {
        let got = coefficients(&f, rate).unwrap();
        for (got, want) in got.into_iter().zip([b0, b1, b0, a1, a2]) {
            assert!(
                (got - want).abs() < 1e-11,
                "{f:?} at {rate}: {got} for {want}"
            );
        }
    }
}

#[test]
fn no_filter_is_made_at_half_the_rate_or_past_it() {
    for kind in ALL {
        for (hz, made) in [
            (3999.0, true),
            (4000.0, false),
            (9000.0, false),
            (0.0, false),
        ] {
            let f = filter(kind, hz, FRAC_1_SQRT_2, 6.0);
            assert_eq!(coefficients(&f, 8000).is_some(), made, "{kind:?} {hz}");
        }
    }
    assert_eq!(
        coefficients(&filter(EqKind::Peaking, 60.0, 0.0, 6.0), 8000),
        None,
        "no Q"
    );
}

/// The same section in single precision.
fn single(c: [f64; 5], x: &[f64]) -> Vec<f64> {
    let [b0, b1, b2, a1, a2] = c.map(|v| v as f32);
    let (mut s1, mut s2) = (0f32, 0f32);
    x.iter()
        .map(|&x| {
            let x = x as f32;
            let y = b0 * x + s1;
            s1 = b1 * x - a1 * y + s2;
            s2 = b2 * x - a2 * y;
            f64::from(y)
        })
        .collect()
}

#[test]
fn a_section_at_60_hz_keeps_its_floor_in_double_precision_only() {
    let rate = 48_000;
    // Noise of a 24-bit track.
    let floor = db(1.0 / f64::from(1 << 23) / 12f64.sqrt());
    for f in butterworth() {
        for hz in [40.0, 60.0, 1000.0] {
            let c = coefficients(&f, rate).unwrap();
            let x: Vec<f64> = (0..3 * rate)
                .map(|n| 0.5 * (TAU * hz * f64::from(n) / f64::from(rate)).sin())
                .collect();
            let mut double = x.clone();
            Section {
                c,
                state: vec![[0.0; 2]],
            }
            .run(&mut double, 1);
            let settled = 2 * rate as usize;
            let want = prototype(&f, rate, hz) * 0.5;
            let (a64, n64) = fit(&double[settled..], rate, hz);
            let (a32, n32) = fit(&single(c, &x)[settled..], rate, hz);
            println!(
                "60 Hz, Q {}, tone of {hz} Hz: f64 {:+.6} dB, floor {:.0} dB; f32 {:+.6} dB, \
                 floor {:.0} dB",
                f.q,
                db(a64 / want),
                db(n64),
                db(a32 / want),
                db(n32)
            );
            assert!(db(a64 / want).abs() < 1e-6);
            assert!(db(n64) < floor - 60.0, "{} dB", db(n64));
            assert!(db(n32) > floor, "f32 would do: {} dB", db(n32));
        }
    }
}

#[test]
fn an_equalizer_that_changes_nothing_is_none() {
    assert!(Equalizer::new(&EqConfig::default()).is_none());
    for cfg in [
        limiter(0.0, 100),
        EqConfig {
            preamp_db: -1.0,
            ..EqConfig::default()
        },
        EqConfig {
            filters: butterworth(),
            ..EqConfig::default()
        },
    ] {
        assert!(Equalizer::new(&cfg).is_some(), "{cfg:?}");
    }
}

#[test]
fn a_limiter_leaves_what_is_under_it_untouched() {
    let mut eq = opened(&limiter(-2.5, 100), 48_000, 2);
    let mut x = sine(48_000, 440.0, 9000, threshold(-2.5) - 1);
    x[100] = threshold(-2.5);
    x[101] = -threshold(-2.5);
    assert_eq!(run(&mut eq, &x), x);
}

fn noise(n: usize) -> Vec<i32> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    (0..n)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u32 as i32
        })
        .collect()
}

#[test]
fn nothing_passes_the_threshold_whatever_the_boost() {
    let step: Vec<i32> = [0, i32::MIN, i32::MAX, 0, i32::MIN]
        .into_iter()
        .flat_map(|v| [v; 5000])
        .collect();
    let signals = [
        ("step", step),
        ("sine", sine(48_000, 60.0, 48_000, i32::MAX)),
        ("noise", noise(48_000)),
    ];
    let boosts = [
        vec![],
        butterworth(),
        vec![filter(EqKind::Peaking, 60.0, 1.0, 12.0)],
        vec![filter(EqKind::Lowshelf, 150.0, FRAC_1_SQRT_2, 24.0); 3],
        vec![filter(EqKind::Highshelf, 3000.0, FRAC_1_SQRT_2, 24.0)],
        vec![filter(EqKind::Lowpass, 60.0, 8.0, 0.0)],
    ];
    for (name, x) in &signals {
        for filters in &boosts {
            for db in [0.0, -2.5, -20.0] {
                let cfg = EqConfig {
                    filters: filters.clone(),
                    preamp_db: 12.0,
                    ..limiter(db, 100)
                };
                let mut eq = opened(&cfg, 48_000, 2);
                let mut out = x.clone();
                for block in out.chunks_mut(2 * BLOCK) {
                    eq.process(block, 4 * UNITY);
                }
                let peak = out.iter().map(|v| v.unsigned_abs()).max().unwrap();
                let max = if db == 0.0 {
                    1 << 31
                } else {
                    threshold(db).unsigned_abs()
                };
                assert!(
                    peak <= max,
                    "{name}, {filters:?}, {db} dB: {peak} past {max}"
                );
                assert!(
                    peak > max - max / 1000,
                    "{name}, {filters:?}, {db} dB: {peak}"
                );
            }
        }
    }
}

#[test]
fn the_gain_comes_back_with_the_release_time() {
    let rate = 48_000;
    let mut eq = opened(&limiter(-12.0, 100), rate, 1);
    let quiet = 1 << 24;
    let mut x = vec![quiet; 2 * rate as usize];
    x[0] = i32::MAX;
    let out = run(&mut eq, &x);
    let gain = |ms: usize| f64::from(out[ms * 48]) / f64::from(quiet);
    let least = 10f64.powf(-12.0 / 20.0);
    assert_eq!(out[0], threshold(-12.0), "from the first sample past it");
    for ms in [1, 50, 100, 200, 500] {
        let want = 1.0 - (1.0 - least) * (-(ms as f64) / 100.0).exp();
        assert!((gain(ms) - want).abs() < 1e-5, "{ms} ms: {}", gain(ms));
    }
    assert_eq!(out.last(), Some(&quiet), "back to unity for good");
}

#[test]
fn both_channels_move_together() {
    let (loud, soft) = (sine(48_000, 100.0, 9600, i32::MAX), 1 << 27);
    for at in [0, 1] {
        let mut eq = opened(&limiter(-6.0, 100), 48_000, 2);
        let mut x = vec![soft; 2 * loud.len()];
        for (frame, v) in x.chunks_mut(2).zip(&loud) {
            frame[at] = *v;
        }
        let out = run(&mut eq, &x);
        let least = out.chunks(2).map(|f| f[1 - at]).min().unwrap();
        assert!((f64::from(least) / f64::from(soft) - 0.5012).abs() < 1e-3);
        for (n, (o, i)) in out.chunks(2).zip(x.chunks(2)).enumerate() {
            let gain = f64::from(o[1 - at]) / f64::from(soft);
            assert!(
                (f64::from(o[at]) - f64::from(i[at]) * gain).abs() < 32.0,
                "{n}"
            );
        }
    }
}

/// Without look-ahead the first half wave past the threshold is flattened, then the gain only
/// moves by what it releases between two peaks.
#[test]
fn a_held_tone_is_barely_distorted_once_the_first_wave_has_passed() {
    let rate = 48_000;
    for (hz, most) in [(60.0, 0.025), (100.0, 0.015), (1000.0, 0.002)] {
        let mut eq = opened(&limiter(-6.0, 100), rate, 1);
        let x = sine(rate, hz, 2 * rate as usize, i32::MAX);
        let out: Vec<f64> = run(&mut eq, &x).into_iter().map(f64::from).collect();
        let period = (f64::from(rate) / hz) as usize;
        let ratio = |x: &[f64]| {
            let (a, rest) = fit(x, rate, hz);
            rest * 2f64.sqrt() / a
        };
        let (first, held) = (ratio(&out[..period]), ratio(&out[rate as usize..]));
        println!(
            "{hz} Hz, 6 dB past the threshold: {:.2} % of distortion on the first wave, \
             {:.2} % held",
            first * 100.0,
            held * 100.0
        );
        assert!(held < most, "{hz} Hz: {held}");
    }
}

#[test]
fn the_filters_of_a_channel_do_not_hear_the_other() {
    let cfg = EqConfig {
        filters: butterworth(),
        ..EqConfig::default()
    };
    let (left, right) = (
        sine(48_000, 50.0, 9600, 1 << 29),
        sine(48_000, 777.0, 9600, 1 << 28),
    );
    let both: Vec<i32> = left
        .iter()
        .zip(&right)
        .flat_map(|(&l, &r)| [l, r])
        .collect();
    let both = run(&mut opened(&cfg, 48_000, 2), &both);
    for (ch, alone) in [left, right].iter().enumerate() {
        let alone = run(&mut opened(&cfg, 48_000, 1), alone);
        let out: Vec<i32> = both.iter().skip(ch).step_by(2).copied().collect();
        assert_eq!(out, alone, "channel {ch}");
    }
}

#[test]
fn silence_ends_in_zeros_and_not_in_denormal_numbers() {
    let cfg = EqConfig {
        filters: butterworth(),
        ..limiter(-2.5, 100)
    };
    let mut eq = opened(&cfg, 48_000, 2);
    run(&mut eq, &noise(9600));
    let out = run(&mut eq, &vec![0; 8 * 48_000]);
    assert_eq!(out[2 * 48_000..4 * 48_000], vec![0; 2 * 48_000]);
    let left: Vec<f64> = eq.sections.iter().flat_map(|s| s.state.concat()).collect();
    assert_eq!(left, vec![0.0; 8]);
    assert_eq!(eq.limiter.gain, 1.0);
}

#[test]
fn a_filter_never_stays_mute() {
    let cfg = EqConfig {
        filters: butterworth(),
        ..limiter(-2.5, 100)
    };
    let x = sine(48_000, 440.0, 4 * 48_000, 1 << 28);
    let want = run(&mut opened(&cfg, 48_000, 1), &x);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut eq = opened(&cfg, 48_000, 1);
        eq.sections[0].state[0] = [bad; 2];
        let out = run(&mut eq, &x);
        assert!(eq.limiter.gain.is_finite());
        let (got, want) = (&out[3 * 48_000..], &want[3 * 48_000..]);
        let off = got.iter().zip(want).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(off <= Some(1), "{bad}: {off:?}");
    }
}

/// Printed for the record, never judged: it depends on the host.
#[test]
fn time_per_block() {
    let cfg = EqConfig {
        filters: butterworth(),
        ..limiter(-2.5, 100)
    };
    let mut eq = opened(&cfg, 48_000, 2);
    let block = noise(2 * BLOCK);
    let mut out = block.clone();
    let blocks = 500;
    let t = std::time::Instant::now();
    for _ in 0..blocks {
        out.copy_from_slice(&block);
        eq.process(std::hint::black_box(&mut out), UNITY);
    }
    let us = t.elapsed().as_secs_f64() * 1e6 / f64::from(blocks);
    println!(
        "2 sections and a limiter, {BLOCK} stereo frames: {us:.1} us, {:.3} % of their duration \
         at 48 kHz",
        us / (BLOCK as f64 / 0.048) * 100.0
    );
}
