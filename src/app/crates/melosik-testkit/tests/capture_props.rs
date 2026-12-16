//! Offset search, silence detection, windows and WAV reading, against hostile and boundary
//! inputs. Noise comes from a fixed-seed generator: every run sees the same samples.

use melosik_testkit::fixtures::{bench_clicks, clicks, sine, stereo, wav};
use melosik_testkit::pcm::{
    Capture, PcmError, RawFormat, Run, Search, Width, find_offset, markers, max_abs_diff, onset,
    parse_raw, parse_wav, relative_rms_error, rms, s16le, s32le, zero_runs,
};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn sample(&mut self) -> i32 {
        self.next() as i32 - (1 << 30)
    }
}

fn noise(n: usize, seed: u64) -> Vec<i32> {
    let mut g = Lcg(seed);
    (0..n).map(|_| g.sample()).collect()
}

/// Noise in blocks of random loudness, like music. The coarse pass of the search compares
/// peak-pooled copies, which carry nothing on stationary white noise over a short window.
fn signal(n: usize, seed: u64) -> Vec<i32> {
    let mut g = Lcg(seed);
    let mut gain = 0;
    (0..n)
        .map(|i| {
            if i % 50 == 0 {
                gain = g.below(100) as i64;
            }
            (i64::from(g.sample()) * gain * gain / 10_000) as i32
        })
        .collect()
}

/// `b[n] = a[n - k]`, zero where `a` has nothing.
fn delayed(a: &[i32], k: i64) -> Vec<i32> {
    (0..a.len() as i64)
        .map(|n| {
            usize::try_from(n - k)
                .ok()
                .and_then(|i| a.get(i))
                .copied()
                .unwrap_or(0)
        })
        .collect()
}

/// The capture side of a bench run: quieter by about 30 dB, with its own noise.
fn captured(a: &[i32], k: i64, seed: u64) -> Vec<i32> {
    let mut g = Lcg(seed);
    delayed(a, k)
        .into_iter()
        .map(|s| s / 33 + g.sample() / 330)
        .collect()
}

fn need(s: Search) -> usize {
    s.window + 2 * s.max_shift
}

const SEARCHES: [Search; 8] = [
    Search {
        window: 300,
        max_shift: 1,
    },
    Search {
        window: 500,
        max_shift: 31,
    },
    Search {
        window: 500,
        max_shift: 32,
    },
    Search {
        window: 700,
        max_shift: 33,
    },
    Search {
        window: 1000,
        max_shift: 255,
    },
    Search {
        window: 1000,
        max_shift: 256,
    },
    Search {
        window: 2000,
        max_shift: 511,
    },
    Search {
        window: 2000,
        max_shift: 600,
    },
];

fn offset(a: &[i32], b: &[i32], s: Search) -> i64 {
    find_offset(a, b, s)
        .unwrap_or_else(|e| panic!("{e}"))
        .frames
}

#[test]
fn the_shift_is_found_with_its_sign_at_every_edge_of_the_range() {
    for (i, s) in SEARCHES.into_iter().enumerate() {
        let m = s.max_shift as i64;
        let a = signal(need(s) + 7, 100 + i as u64);
        let mut ks = vec![-m, -m + 1, -1, 0, 1, m - 1, m];
        ks.extend([-m / 2, m / 3, 2 * m / 3 - 1]);
        for k in ks {
            assert_eq!(offset(&a, &delayed(&a, k), s), k, "{s:?} k={k}");
        }
    }
}

#[test]
fn a_noisy_attenuated_capture_gives_the_shift_for_any_seed() {
    let mut g = Lcg(7);
    for round in 0..24u64 {
        let s = SEARCHES[g.below(SEARCHES.len() as u64) as usize];
        let m = s.max_shift as i64;
        let k = g.below(2 * m as u64 + 1) as i64 - m;
        let a = signal(need(s) + 5, 500 + round);
        let b = captured(&a, k, 900 + round);
        assert_eq!(offset(&a, &b, s), k, "{s:?} k={k} round={round}");
    }
}

#[test]
fn a_noisy_attenuated_click_track_is_aligned_to_the_frame() {
    let a = bench_clicks(44100, 4);
    let s = Search {
        window: 100_000,
        max_shift: 1000,
    };
    for k in [-1000, -313, -1, 0, 1, 7, 999, 1000] {
        assert_eq!(offset(&a, &captured(&a, k, 31), s), k, "k={k}");
    }
}

#[test]
fn an_identical_pair_gives_zero_with_a_full_score() {
    for (i, s) in SEARCHES.into_iter().enumerate() {
        let a = signal(need(s) + 3, 40 + i as u64);
        let r = find_offset(&a, &a, s).unwrap();
        assert_eq!(r.frames, 0, "{s:?}");
        assert!((r.score - 1.0).abs() < 1e-9, "{s:?} score {}", r.score);
    }
}

#[test]
fn the_score_falls_for_unrelated_signals_and_stays_high_for_a_shifted_copy() {
    let s = SEARCHES[7];
    let a = noise(need(s), 1);
    let same = find_offset(&a, &delayed(&a, 5), s).unwrap();
    let other = find_offset(&a, &noise(need(s), 2), s).unwrap();
    assert!(same.score > 0.99, "{}", same.score);
    assert!(other.score < 0.5, "{}", other.score);
}

#[test]
fn a_capture_shorter_than_the_search_window_is_an_error_whatever_the_side() {
    for s in SEARCHES {
        let n = need(s);
        let ok = noise(n, 3);
        let short = noise(n - 1, 3);
        let err = PcmError::TooShort {
            have: n - 1,
            need: n,
        };
        assert_eq!(find_offset(&short, &ok, s).unwrap_err(), err, "a {s:?}");
        assert_eq!(find_offset(&ok, &short, s).unwrap_err(), err, "b {s:?}");
        assert_eq!(
            find_offset(&[], &ok, s).unwrap_err(),
            PcmError::TooShort { have: 0, need: n }
        );
        assert!(
            find_offset(&ok, &ok, s).is_ok(),
            "exactly the needed length: {s:?}"
        );
    }
}

#[test]
fn an_empty_window_is_a_parameter_error_before_any_length_check() {
    let s = Search {
        window: 0,
        max_shift: 4,
    };
    assert!(matches!(find_offset(&[], &[], s), Err(PcmError::Param(_))));
    assert!(matches!(
        find_offset(&[1; 50], &[1; 50], s),
        Err(PcmError::Param(_))
    ));
}

#[test]
fn a_reference_without_signal_in_its_window_is_silent_not_zero() {
    let s = Search {
        window: 100,
        max_shift: 40,
    };
    let n = need(s) + 20;
    let b = noise(n, 5);
    let at = |i: usize| {
        let mut a = vec![0; n];
        a[i] = 1000;
        a
    };
    assert_eq!(
        find_offset(&vec![0; n], &b, s).unwrap_err(),
        PcmError::Silent
    );
    assert_eq!(
        find_offset(&at(s.max_shift - 1), &b, s).unwrap_err(),
        PcmError::Silent
    );
    assert_eq!(
        find_offset(&at(s.max_shift + s.window), &b, s).unwrap_err(),
        PcmError::Silent
    );
    assert!(find_offset(&at(s.max_shift), &b, s).is_ok());
    assert!(find_offset(&at(s.max_shift + s.window - 1), &b, s).is_ok());
}

fn mono_capture(samples: Vec<i32>) -> Capture {
    Capture {
        rate: 48000,
        channels: 1,
        samples,
    }
}

fn runs(samples: &[i32], channels: u16, min_len: usize) -> Vec<Run> {
    let cap = Capture {
        rate: 48000,
        channels,
        samples: samples.to_vec(),
    };
    zero_runs(&cap, min_len)
}

/// What the detector must say, written the slow obvious way.
fn naive_runs(frames: &[Vec<i32>], min_len: usize) -> Vec<Run> {
    let silent: Vec<bool> = frames.iter().map(|f| f.iter().all(|s| *s == 0)).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < silent.len() {
        if !silent[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < silent.len() && silent[i] {
            i += 1;
        }
        if i - start >= min_len.max(1) {
            out.push(Run {
                start,
                len: i - start,
            });
        }
    }
    out
}

#[test]
fn a_run_of_exactly_n_zero_frames_is_found_at_the_start_the_middle_and_the_end() {
    for n in [1usize, 2, 5, 64] {
        for place in ["start", "middle", "end"] {
            let (head, tail) = match place {
                "start" => (0, 9),
                "middle" => (9, 9),
                _ => (9, 0),
            };
            let mut s = vec![7; head];
            s.extend(vec![0; n]);
            s.extend(vec![7; tail]);
            assert_eq!(
                runs(&s, 1, n),
                [Run {
                    start: head,
                    len: n
                }],
                "n={n} {place}"
            );
            assert!(runs(&s, 1, n + 1).is_empty(), "n={n} {place} needs n+1");
            if n > 1 {
                assert_eq!(runs(&s, 1, n - 1).len(), 1, "n={n} {place}");
            }
        }
    }
}

#[test]
fn a_run_one_frame_short_is_not_reported_in_any_position() {
    for n in [2usize, 3, 10] {
        let mut s = vec![5; 4];
        s.extend(vec![0; n - 1]);
        s.extend([5]);
        s.extend(vec![0; n - 1]);
        assert!(runs(&s, 1, n).is_empty(), "n={n}");
        let mut s = vec![0; n - 1];
        s.extend([5]);
        s.extend(vec![0; n - 1]);
        assert!(runs(&s, 1, n).is_empty(), "edges, n={n}");
    }
}

#[test]
fn several_runs_are_reported_in_order_with_their_own_lengths() {
    let s = [0, 0, 0, 4, 0, 0, 4, 4, 0, 0, 0, 0, 4, 0, 0, 0];
    assert_eq!(
        runs(&s, 1, 3),
        [
            Run { start: 0, len: 3 },
            Run { start: 8, len: 4 },
            Run { start: 13, len: 3 }
        ]
    );
    assert_eq!(runs(&s, 1, 4), [Run { start: 8, len: 4 }]);
    assert_eq!(runs(&s, 1, 2).len(), 4);
}

#[test]
fn a_zero_min_len_acts_as_one_and_an_empty_capture_has_no_run() {
    assert_eq!(runs(&[0, 3, 0], 1, 0), runs(&[0, 3, 0], 1, 1));
    assert_eq!(runs(&[0, 3, 0], 1, 0).len(), 2);
    assert!(runs(&[], 2, 0).is_empty());
    assert!(runs(&[9], 1, 0).is_empty());
}

#[test]
fn a_frame_is_silent_only_when_every_channel_is_silent() {
    let s = [0, 0, 0, 5, 5, 0, 0, 0, 0, 0];
    assert_eq!(
        runs(&s, 2, 1),
        [Run { start: 0, len: 1 }, Run { start: 3, len: 2 }]
    );
    assert_eq!(runs(&s, 2, 2), [Run { start: 3, len: 2 }]);
    let t = [0, 0, 0, 0, 0, 1, 0, 0, 0];
    assert_eq!(
        runs(&t, 3, 1),
        [Run { start: 0, len: 1 }, Run { start: 2, len: 1 }]
    );
}

#[test]
fn zero_runs_match_the_obvious_implementation_on_random_captures() {
    let mut g = Lcg(11);
    for round in 0..200 {
        let channels = 1 + g.below(3) as u16;
        let frames = g.below(60) as usize;
        let zero_odds = 1 + g.below(4);
        let layout: Vec<Vec<i32>> = (0..frames)
            .map(|_| {
                (0..channels)
                    .map(|_| {
                        if g.below(zero_odds + 1) != 0 {
                            0
                        } else {
                            1 + g.below(3) as i32
                        }
                    })
                    .collect()
            })
            .collect();
        let flat: Vec<i32> = layout.iter().flatten().copied().collect();
        for min_len in 0..6 {
            assert_eq!(
                runs(&flat, channels, min_len),
                naive_runs(&layout, min_len),
                "round {round} channels {channels} min_len {min_len}"
            );
        }
    }
}

#[test]
fn a_trailing_partial_frame_is_ignored_by_the_silence_scan() {
    assert_eq!(runs(&[0, 0, 0], 2, 1), [Run { start: 0, len: 1 }]);
}

#[test]
fn the_rms_window_must_lie_inside_the_capture() {
    let cap = mono_capture(vec![1 << 30; 10]);
    let at = |start, len| rms(&cap, start, len);
    assert!((at(0, 10).unwrap() - 0.5).abs() < 1e-12);
    assert!((at(9, 1).unwrap() - 0.5).abs() < 1e-12);
    assert!((at(10 - 4, 4).unwrap() - 0.5).abs() < 1e-12);
    assert_eq!(
        at(0, 11).unwrap_err(),
        PcmError::TooShort { have: 10, need: 11 }
    );
    assert_eq!(
        at(10, 1).unwrap_err(),
        PcmError::TooShort { have: 10, need: 11 }
    );
    assert_eq!(
        at(7, 4).unwrap_err(),
        PcmError::TooShort { have: 10, need: 11 }
    );
    assert!(matches!(at(3, 0), Err(PcmError::Param(_))));
    assert!(matches!(at(10, 0), Err(PcmError::Param(_))));
    assert_eq!(
        at(usize::MAX, 2).unwrap_err(),
        PcmError::TooShort {
            have: 10,
            need: usize::MAX
        }
    );
}

#[test]
fn the_rms_averages_over_frames_and_channels_and_only_the_window() {
    let left_only = Capture {
        rate: 1,
        channels: 2,
        samples: [1 << 30, 0].repeat(8),
    };
    let r = rms(&left_only, 2, 4).unwrap();
    assert!((r - (0.125f64).sqrt()).abs() < 1e-12, "{r}");
    let mut s = vec![0; 8];
    s.extend(vec![i32::MIN; 4]);
    s.extend(vec![0; 8]);
    let cap = Capture {
        rate: 1,
        channels: 1,
        samples: s,
    };
    assert!((rms(&cap, 8, 4).unwrap() - 1.0).abs() < 1e-12);
    assert_eq!(rms(&cap, 0, 8).unwrap(), 0.0);
    assert!((rms(&cap, 6, 4).unwrap() - (0.5f64).sqrt()).abs() < 1e-12);
    assert!((rms(&cap, 4, 8).unwrap() - 0.5f64.sqrt()).abs() < 1e-12);
}

#[test]
fn a_mono_mix_truncates_toward_zero_and_cannot_overflow() {
    let cap = Capture {
        rate: 1,
        channels: 2,
        samples: vec![3, 4, -3, -4, i32::MAX, i32::MAX, i32::MIN, i32::MIN],
    };
    assert_eq!(cap.mono(), [3, -3, i32::MAX, i32::MIN]);
    assert_eq!(cap.frames(), 4);
    let three = Capture {
        rate: 1,
        channels: 3,
        samples: vec![1, 1, 1, 9, 0, 0, 5],
    };
    assert_eq!(three.mono(), [1, 3]);
    assert_eq!(three.frames(), 2);
}

#[test]
fn onsets_and_markers_use_an_inclusive_threshold_on_the_absolute_value() {
    assert_eq!(onset(&[0, 99, -100, 5], 100), Some(2));
    assert_eq!(onset(&[0, 99, 100], 100), Some(2));
    assert_eq!(onset(&[0, 99], 100), None);
    assert_eq!(onset(&[i32::MIN], i32::MAX), Some(0));
    let m = [0, 100, 0, 0, 100, 0, 0, 0, 0, -100];
    assert_eq!(markers(&m, 100, 2), [1, 4, 9]);
    assert_eq!(markers(&m, 100, 3), [1, 9]);
    assert_eq!(markers(&m, 101, 0), Vec::<usize>::new());
    assert_eq!(markers(&[100, 100, 100], 100, 1), [0]);
    assert_eq!(markers(&[100, 0, 100], 100, 1), [0, 2]);
    assert_eq!(markers(&[100, 0, 100], 100, 2), [0]);
}

#[test]
fn raw_pcm_is_scaled_to_full_scale_and_an_odd_tail_is_dropped() {
    assert_eq!(s16le(&[0xff, 0x7f]), [0x7fff << 16]);
    assert_eq!(s16le(&[0x00, 0x80]), [i32::MIN]);
    assert_eq!(s16le(&[1, 0, 2]), [1 << 16]);
    assert_eq!(s32le(&[0xff, 0xff, 0xff, 0x7f]), [i32::MAX]);
    assert_eq!(s32le(&[1, 0, 0, 0, 1, 0, 0]), [1]);
    assert_eq!(s32le(&[1, 2, 3]), Vec::<i32>::new());
    let raw = |width| RawFormat {
        width,
        rate: 22050,
        channels: 2,
    };
    let c = parse_raw(&[1, 0, 2, 0, 3], raw(Width::S16));
    assert_eq!(
        (c.rate, c.channels, c.samples),
        (22050, 2, vec![1 << 16, 2 << 16])
    );
    assert_eq!(
        parse_raw(&[1, 0, 0, 0, 2, 0, 0, 0], raw(Width::S32)).samples,
        [1, 2]
    );
}

#[test]
fn sample_comparisons_report_the_worst_case_and_refuse_unequal_lengths() {
    assert_eq!(max_abs_diff(&[], &[]), Some(0));
    assert_eq!(max_abs_diff(&[i32::MIN], &[i32::MAX]), Some(u32::MAX));
    assert_eq!(max_abs_diff(&[1, 2, 3], &[1, 2]), None);
    assert_eq!(relative_rms_error(&[3, 4], &[3, 4]), Some(0.0));
    assert_eq!(relative_rms_error(&[3, 3], &[1, 1]), Some(2.0));
    assert_eq!(relative_rms_error(&[3], &[0]), Some(3.0));
    assert_eq!(relative_rms_error(&[1], &[1, 2]), None);
    assert_eq!(relative_rms_error(&[], &[]), Some(0.0));
}

fn chunk(id: &[u8; 4], body: &[u8], declared: Option<u32>) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend(declared.unwrap_or(body.len() as u32).to_le_bytes());
    v.extend(body);
    v
}

fn fmt_body(format: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend(format.to_le_bytes());
    v.extend(channels.to_le_bytes());
    v.extend(rate.to_le_bytes());
    v.extend((rate * u32::from(channels) * u32::from(bits) / 8).to_le_bytes());
    v.extend((channels * bits / 8).to_le_bytes());
    v.extend(bits.to_le_bytes());
    v
}

fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut v = b"RIFF\0\0\0\0WAVE".to_vec();
    for c in chunks {
        v.extend(c);
    }
    v
}

fn pcm_fmt() -> Vec<u8> {
    chunk(b"fmt ", &fmt_body(1, 2, 44100, 16), None)
}

#[test]
fn an_odd_sized_chunk_before_the_data_is_skipped_with_its_pad_byte() {
    let list = chunk(b"LIST", &[9, 9, 9], None);
    let mut with_pad = list.clone();
    with_pad.push(0);
    let data = chunk(b"data", &[1, 0, 2, 0], None);
    let c = parse_wav(&riff(&[pcm_fmt(), with_pad, data.clone()])).unwrap();
    assert_eq!(c.samples, [1 << 16, 2 << 16]);
    let even = chunk(b"LIST", &[9, 9], None);
    let c = parse_wav(&riff(&[pcm_fmt(), even, data.clone()])).unwrap();
    assert_eq!(c.samples, [1 << 16, 2 << 16]);
    let c = parse_wav(&riff(&[chunk(b"JUNK", &[], None), pcm_fmt(), data])).unwrap();
    assert_eq!(c.samples, [1 << 16, 2 << 16]);
}

#[test]
fn a_longer_fmt_chunk_is_accepted() {
    let mut body = fmt_body(1, 1, 8000, 32);
    body.extend([0, 0]);
    let c = parse_wav(&riff(&[
        chunk(b"fmt ", &body, None),
        chunk(b"data", &[5, 0, 0, 0], None),
    ]))
    .unwrap();
    assert_eq!((c.rate, c.channels, c.samples), (8000, 1, vec![5]));
}

#[test]
fn a_chunk_larger_than_the_file_ends_the_walk_without_a_panic() {
    let huge = chunk(b"LIST", &[1, 2, 3, 4], Some(u32::MAX));
    let bytes = riff(&[pcm_fmt(), huge]);
    assert_eq!(parse_wav(&bytes), Err(PcmError::Wav("no data chunk")));
    assert_eq!(parse_wav(&riff(&[])), Err(PcmError::Wav("no fmt chunk")));
    let only_data = riff(&[chunk(b"data", &[0; 4], None)]);
    assert_eq!(parse_wav(&only_data), Err(PcmError::Wav("data before fmt")));
}

#[test]
fn hostile_fmt_and_data_chunks_are_errors_not_panics() {
    let data = chunk(b"data", &[0; 8], None);
    let with = |fmt: Vec<u8>| riff(&[fmt, data.clone()]);
    let small = chunk(b"fmt ", &fmt_body(1, 2, 44100, 16)[..14], None);
    assert!(parse_wav(&with(small)).is_err());
    let lying = chunk(b"fmt ", &fmt_body(1, 2, 44100, 16)[..12], Some(16));
    assert!(parse_wav(&riff(&[lying])).is_err());
    for (format, channels, rate, bits) in [
        (3, 2, 44100, 16),
        (1, 0, 44100, 16),
        (1, 2, 0, 16),
        (1, 2, 44100, 24),
        (1, 2, 44100, 8),
        (0xfffe, 2, 44100, 16),
    ] {
        let r = parse_wav(&with(chunk(
            b"fmt ",
            &fmt_body(format, channels, rate, bits),
            None,
        )));
        assert!(
            matches!(r, Err(PcmError::Wav(_))),
            "{format} {channels} {rate} {bits}"
        );
    }
    for cut in 0..pcm_fmt().len() + 12 {
        let bytes = riff(&[pcm_fmt(), data.clone()]);
        let _ = parse_wav(&bytes[..cut.min(bytes.len())]);
    }
}

#[test]
fn a_data_chunk_is_cut_to_whole_frames_and_to_the_bytes_present() {
    let fmt = chunk(b"fmt ", &fmt_body(1, 3, 44100, 16), None);
    let c = parse_wav(&riff(&[
        fmt,
        chunk(b"data", &[1, 0, 2, 0, 3, 0, 4, 0], None),
    ]))
    .unwrap();
    assert_eq!(c.samples.len(), 3);
    let declared_short = chunk(b"data", &[1, 0, 2, 0, 3, 0, 4, 0], Some(4));
    let c = parse_wav(&riff(&[pcm_fmt(), declared_short])).unwrap();
    assert_eq!(c.samples, [1 << 16, 2 << 16]);
    let empty = parse_wav(&riff(&[pcm_fmt(), chunk(b"data", &[], None)])).unwrap();
    assert_eq!(empty.frames(), 0);
    let odd = parse_wav(&riff(&[pcm_fmt(), chunk(b"data", &[1, 0, 2, 0, 3], None)])).unwrap();
    assert_eq!(odd.samples, [1 << 16, 2 << 16]);
}

#[test]
fn a_sixteen_bit_and_a_thirty_two_bit_file_of_one_signal_read_the_same_scale() {
    let source = stereo(48000, &sine(48000, 1000.0, 480, i32::MAX / 2));
    let wide = parse_wav(&wav(&source, Width::S32)).unwrap();
    let narrow = parse_wav(&wav(&source, Width::S16)).unwrap();
    assert_eq!(wide, source);
    assert_eq!((narrow.rate, narrow.channels), (48000, 2));
    assert_eq!(narrow.samples.len(), source.samples.len());
    assert!(max_abs_diff(&narrow.samples, &source.samples).unwrap() < 1 << 16);
    assert!(narrow.samples.iter().all(|s| s & 0xffff == 0));
    assert!(narrow.samples.iter().any(|s| *s > 1 << 29));
}

#[test]
fn the_wav_writer_fills_the_header_fields_a_reader_relies_on() {
    let cap = Capture {
        rate: 22050,
        channels: 2,
        samples: vec![1 << 16, -(1 << 16), 2 << 16, 0],
    };
    let le16 = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
    let le32 = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let narrow = wav(&cap, Width::S16);
    assert_eq!(
        (&narrow[..4], &narrow[8..16], &narrow[36..40]),
        (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..])
    );
    assert_eq!(le32(&narrow, 4) as usize, narrow.len() - 8);
    assert_eq!(
        (le16(&narrow, 20), le16(&narrow, 22), le32(&narrow, 24)),
        (1, 2, 22050)
    );
    assert_eq!(
        (le32(&narrow, 28), le16(&narrow, 32), le16(&narrow, 34)),
        (22050 * 4, 4, 16)
    );
    assert_eq!((le32(&narrow, 40), narrow.len()), (8, 44 + 8));
    assert_eq!(&narrow[44..], [1, 0, 0xff, 0xff, 2, 0, 0, 0]);
    let wide = wav(&cap, Width::S32);
    assert_eq!(
        (le32(&wide, 28), le16(&wide, 32), le16(&wide, 34)),
        (22050 * 8, 8, 32)
    );
    assert_eq!((le32(&wide, 40), wide.len()), (16, 44 + 16));
    assert_eq!(le32(&wide, 4) as usize, wide.len() - 8);
}

fn rising(s: &[i32]) -> usize {
    s.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count()
}

#[test]
fn a_sine_keeps_its_frequency_and_peak_at_other_rates() {
    let s = sine(48000, 1000.0, 48000, 123_456);
    assert_eq!(rising(&s), 999);
    assert_eq!(s.iter().copied().max(), Some(123_456));
    assert_eq!(s.iter().copied().min(), Some(-123_456));
    assert_eq!(s[0], 0);
    assert_eq!(sine(8000, 100.0, 200, 10).len(), 200);
    let quarter = sine(44100, 441.0, 100, 1000);
    assert_eq!(quarter[25], 1000);
}

#[test]
fn a_click_track_has_the_burst_at_the_start_of_every_period_and_silence_between() {
    let tone = sine(44100, 2000.0, 10, 500);
    let c = clicks(44100, 350, 100, 10, 2000.0, 500);
    assert_eq!(c.len(), 350);
    for (n, s) in c.iter().enumerate() {
        let want = if n % 100 < 10 { tone[n % 100] } else { 0 };
        assert_eq!(*s, want, "n={n}");
    }
    assert!(clicks(44100, 30, 0, 5, 2000.0, 500).iter().all(|s| *s == 0));
    assert_eq!(clicks(44100, 0, 10, 5, 2000.0, 500), Vec::<i32>::new());
}

#[test]
fn the_bench_clicks_keep_their_period_and_burst_at_every_rate() {
    for rate in [22050u32, 44100, 48000, 96000] {
        let c = bench_clicks(rate, 3);
        let period = (rate / 2) as usize;
        let burst = (u64::from(rate) * 3 / 1000) as usize;
        assert_eq!(c.len(), 3 * rate as usize, "{rate}");
        let at = markers(&c, 1000, burst);
        assert_eq!(at.len(), 6, "{rate}");
        assert!(
            at.windows(2).all(|w| w[1] - w[0] == period),
            "{rate} {at:?}"
        );
        for (n, s) in c.iter().enumerate() {
            if n % period >= burst {
                assert_eq!(*s, 0, "{rate} n={n}");
            }
        }
        let peak = c.iter().copied().max().unwrap_or(0);
        assert!(
            (i32::MAX / 2 - peak) < i32::MAX / 200 && peak <= i32::MAX / 2,
            "{rate} {peak}"
        );
    }
}

#[test]
fn a_data_chunk_declared_larger_than_the_file_reads_what_is_there() {
    let body = [1, 0, 2, 0, 3, 0, 4, 0];
    for declared in [body.len() as u32 + 2, u32::MAX] {
        let data = chunk(b"data", &body, Some(declared));
        let c = parse_wav(&riff(&[pcm_fmt(), data])).unwrap();
        assert_eq!(
            c.samples,
            [1 << 16, 2 << 16, 3 << 16, 4 << 16],
            "{declared}"
        );
    }
}

#[test]
fn a_fmt_chunk_that_ends_the_file_is_complete() {
    assert_eq!(
        parse_wav(&riff(&[pcm_fmt()])),
        Err(PcmError::Wav("no data chunk"))
    );
}

#[test]
fn the_high_byte_of_the_channel_count_is_read() {
    let fmt = chunk(b"fmt ", &fmt_body(1, 258, 8000, 16), None);
    let data = chunk(b"data", &[0; 516], None);
    let c = parse_wav(&riff(&[fmt, data])).unwrap();
    assert_eq!((c.channels, c.frames()), (258, 1));
}
