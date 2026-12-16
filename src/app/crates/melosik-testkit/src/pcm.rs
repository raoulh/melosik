//! PCM captures for decoder, output and parity tests. Samples are full-scale `i32`, as the
//! engine writes them; 16-bit sources are shifted up.

use std::path::Path;

/// Little-endian signed 16-bit PCM, scaled to full-scale `i32`.
pub fn s16le(bytes: &[u8]) -> Vec<i32> {
    let (frames, _) = bytes.as_chunks::<2>();
    frames
        .iter()
        .map(|b| i32::from(i16::from_le_bytes(*b)) << 16)
        .collect()
}

/// Little-endian signed 32-bit PCM.
pub fn s32le(bytes: &[u8]) -> Vec<i32> {
    let (frames, _) = bytes.as_chunks::<4>();
    frames.iter().map(|b| i32::from_le_bytes(*b)).collect()
}

/// Largest absolute difference, `None` when the lengths differ.
pub fn max_abs_diff(a: &[i32], b: &[i32]) -> Option<u32> {
    (a.len() == b.len()).then(|| {
        a.iter()
            .zip(b)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0)
    })
}

/// Root mean square of `a - b` relative to the RMS of `b`; `None` when the lengths differ.
pub fn relative_rms_error(a: &[i32], b: &[i32]) -> Option<f64> {
    if a.len() != b.len() {
        return None;
    }
    let sq = |it: &mut dyn Iterator<Item = f64>| it.map(|v| v * v).sum::<f64>();
    let err = sq(&mut a.iter().zip(b).map(|(x, y)| f64::from(*x) - f64::from(*y)));
    let reference = sq(&mut b.iter().map(|y| f64::from(*y)));
    Some(if reference == 0.0 {
        err.sqrt()
    } else {
        (err / reference).sqrt()
    })
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PcmError {
    #[error("cannot read {path}: {reason}")]
    Io { path: String, reason: String },
    #[error("bad WAV file: {0}")]
    Wav(&'static str),
    #[error("capture of {have} frames, {need} needed")]
    TooShort { have: usize, need: usize },
    #[error("no signal in the reference window")]
    Silent,
    #[error("bad parameter: {0}")]
    Param(&'static str),
}

/// Sample width of a raw capture or of a WAV `data` chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    S16,
    S32,
}

/// Layout of a headerless capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawFormat {
    pub width: Width,
    pub rate: u32,
    pub channels: u16,
}

/// Interleaved samples with their layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<i32>,
}

impl Capture {
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }

    /// One value per frame: the mean of the channels.
    pub fn mono(&self) -> Vec<i32> {
        let n = usize::from(self.channels.max(1));
        self.samples
            .chunks_exact(n)
            .map(|f| {
                let sum: i64 = f.iter().map(|s| i64::from(*s)).sum();
                i32::try_from(sum / n as i64).unwrap_or(0)
            })
            .collect()
    }
}

/// Reads a capture: WAV when the path ends in `.wav`, otherwise raw in `raw` format.
pub fn read_file(path: &Path, raw: RawFormat) -> Result<Capture, PcmError> {
    let bytes = std::fs::read(path).map_err(|e| PcmError::Io {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    if path.extension().is_some_and(|e| e == "wav") {
        parse_wav(&bytes)
    } else {
        Ok(parse_raw(&bytes, raw))
    }
}

pub fn parse_raw(bytes: &[u8], raw: RawFormat) -> Capture {
    let samples = match raw.width {
        Width::S16 => s16le(bytes),
        Width::S32 => s32le(bytes),
    };
    Capture {
        rate: raw.rate,
        channels: raw.channels,
        samples,
    }
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// PCM WAV, 16 or 32 bits. A live capture has a stale `data` size: the size is clamped to the
/// bytes present, and a trailing partial frame is dropped.
pub fn parse_wav(bytes: &[u8]) -> Result<Capture, PcmError> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(PcmError::Wav("not a RIFF/WAVE file"));
    }
    let mut at = 12;
    let mut fmt = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = le32(bytes, at + 4) as usize;
        let body = at + 8;
        if id == b"fmt " {
            if size < 16 || body + 16 > bytes.len() {
                return Err(PcmError::Wav("truncated fmt chunk"));
            }
            fmt = Some((
                le16(bytes, body),
                le16(bytes, body + 2),
                le32(bytes, body + 4),
                le16(bytes, body + 14),
            ));
        } else if id == b"data" {
            let (format, channels, rate, bits) = fmt.ok_or(PcmError::Wav("data before fmt"))?;
            if format != 1 {
                return Err(PcmError::Wav("not integer PCM"));
            }
            if channels == 0 || rate == 0 {
                return Err(PcmError::Wav("zero channels or rate"));
            }
            let width = match bits {
                16 => Width::S16,
                32 => Width::S32,
                _ => return Err(PcmError::Wav("unsupported sample width")),
            };
            let end = body.saturating_add(size).min(bytes.len());
            let mut cap = parse_raw(
                &bytes[body..end],
                RawFormat {
                    width,
                    rate,
                    channels,
                },
            );
            cap.samples
                .truncate(cap.samples.len() / usize::from(channels) * usize::from(channels));
            return Ok(cap);
        }
        at = body.saturating_add(size).saturating_add(size & 1);
    }
    Err(PcmError::Wav(if fmt.is_some() {
        "no data chunk"
    } else {
        "no fmt chunk"
    }))
}

/// A run of silent frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub start: usize,
    pub len: usize,
}

/// Runs of at least `min_len` frames whose samples are all zero.
pub fn zero_runs(cap: &Capture, min_len: usize) -> Vec<Run> {
    let n = usize::from(cap.channels.max(1));
    let mut runs = Vec::new();
    let mut start = 0;
    let mut len = 0;
    let mut close = |start: usize, len: usize| {
        if len >= min_len.max(1) {
            runs.push(Run { start, len });
        }
    };
    for (i, f) in cap.samples.chunks_exact(n).enumerate() {
        if f.iter().all(|s| *s == 0) {
            if len == 0 {
                start = i;
            }
            len += 1;
        } else {
            close(start, len);
            len = 0;
        }
    }
    close(start, len);
    runs
}

/// RMS of `len` frames from `start`, relative to full scale (1.0).
pub fn rms(cap: &Capture, start: usize, len: usize) -> Result<f64, PcmError> {
    let n = usize::from(cap.channels.max(1));
    let end = start.checked_add(len).filter(|e| *e <= cap.frames());
    let end = end.ok_or(PcmError::TooShort {
        have: cap.frames(),
        need: start.saturating_add(len),
    })?;
    if len == 0 {
        return Err(PcmError::Param("empty window"));
    }
    let sum: f64 = cap.samples[start * n..end * n]
        .iter()
        .map(|s| (f64::from(*s) / 2_147_483_648.0).powi(2))
        .sum();
    Ok((sum / (len * n) as f64).sqrt())
}

/// First frame whose absolute value reaches `threshold`.
pub fn onset(mono: &[i32], threshold: i32) -> Option<usize> {
    mono.iter().position(|s| s.saturating_abs() >= threshold)
}

/// Frames where a marker starts: a sample at or above `threshold` after at least `quiet`
/// frames below it.
pub fn markers(mono: &[i32], threshold: i32, quiet: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut last_loud: Option<usize> = None;
    for (i, s) in mono.iter().enumerate() {
        if s.saturating_abs() >= threshold {
            if last_loud.is_none_or(|l| i - l > quiet) {
                out.push(i);
            }
            last_loud = Some(i);
        }
    }
    out
}

/// Search parameters of [`find_offset`], in frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Search {
    /// Length of the compared window.
    pub window: usize,
    /// Largest shift looked for, either way. A periodic signal repeats its correlation peak
    /// every period: keep it below half of it.
    pub max_shift: usize,
}

/// Where `b` sits relative to `a`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offset {
    /// `b[n + frames] == a[n]`: positive when `b` starts later.
    pub frames: i64,
    /// Normalized correlation at that shift, in -1.0..=1.0.
    pub score: f64,
}

struct Prefix(Vec<f64>);

impl Prefix {
    fn of_squares(x: &[f64]) -> Self {
        let mut acc = 0.0;
        let mut v = Vec::with_capacity(x.len() + 1);
        v.push(0.0);
        for s in x {
            acc += s * s;
            v.push(acc);
        }
        Self(v)
    }

    fn energy(&self, from: usize, len: usize) -> f64 {
        self.0[from + len] - self.0[from]
    }
}

struct Pair<'a> {
    a: &'a [f64],
    b: &'a [f64],
    b_energy: Prefix,
    start: usize,
    window: usize,
}

impl Pair<'_> {
    fn score(&self, shift: i64) -> f64 {
        let at = (self.start as i64 + shift) as usize;
        let dot: f64 = self.a[self.start..self.start + self.window]
            .iter()
            .zip(&self.b[at..at + self.window])
            .map(|(x, y)| x * y)
            .sum();
        let norm = self.b_energy.energy(at, self.window);
        if norm <= 0.0 { 0.0 } else { dot / norm.sqrt() }
    }

    fn best(&self, lo: i64, hi: i64, step: i64) -> (i64, f64) {
        let mut best = (lo, f64::NEG_INFINITY);
        let mut k = lo;
        while k <= hi {
            let s = self.score(k);
            if s > best.1 {
                best = (k, s);
            }
            k += step;
        }
        best
    }
}

fn max_pool(x: &[f64], by: usize) -> Vec<f64> {
    x.chunks_exact(by)
        .map(|c| c.iter().fold(0.0_f64, |m, v| m.max(v.abs())))
        .collect()
}

/// Shift of `b` against `a`, found by normalized cross-correlation of a window of `a` taken
/// `max_shift` frames in. Coarse pass on peak-pooled copies, then a pass on the samples over
/// the coarse step, so the result is exact to the frame at a bounded cost.
pub fn find_offset(a: &[i32], b: &[i32], search: Search) -> Result<Offset, PcmError> {
    let Search { window, max_shift } = search;
    if window == 0 {
        return Err(PcmError::Param("empty window"));
    }
    let need = window + 2 * max_shift;
    for x in [a, b] {
        if x.len() < need {
            return Err(PcmError::TooShort {
                have: x.len(),
                need,
            });
        }
    }
    let af: Vec<f64> = a.iter().map(|s| f64::from(*s)).collect();
    let bf: Vec<f64> = b.iter().map(|s| f64::from(*s)).collect();
    if af[max_shift..max_shift + window].iter().all(|s| *s == 0.0) {
        return Err(PcmError::Silent);
    }
    let reach = max_shift as i64;
    let by = (max_shift / 16).clamp(1, 32);
    let step = by as i64;
    let coarse = if by == 1 {
        (0, f64::NEG_INFINITY)
    } else {
        let (ca, cb) = (max_pool(&af, by), max_pool(&bf, by));
        let pair = Pair {
            b_energy: Prefix::of_squares(&cb),
            start: max_shift / by,
            window: window / by,
            a: &ca,
            b: &cb,
        };
        let (k, _) = pair.best(-(reach / step), reach / step, 1);
        (k * step, 0.0)
    };
    let pair = Pair {
        b_energy: Prefix::of_squares(&bf),
        start: max_shift,
        window,
        a: &af,
        b: &bf,
    };
    let (lo, hi) = if by == 1 {
        (-reach, reach)
    } else {
        (
            (coarse.0 - 2 * step).max(-reach),
            (coarse.0 + 2 * step).min(reach),
        )
    };
    let (frames, dot) = pair.best(lo, hi, 1);
    let a_norm = af[max_shift..max_shift + window]
        .iter()
        .map(|s| s * s)
        .sum::<f64>()
        .sqrt();
    Ok(Offset {
        frames,
        score: dot / a_norm,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_samples() {
        assert_eq!(s16le(&[0x01, 0x00, 0xff, 0xff, 9]), vec![1 << 16, -1 << 16]);
        assert_eq!(max_abs_diff(&[1, 5], &[2, 1]), Some(4));
        assert_eq!(max_abs_diff(&[1], &[]), None);
        assert_eq!(relative_rms_error(&[2, 2], &[2, 2]), Some(0.0));
        assert_eq!(relative_rms_error(&[3], &[0]), Some(3.0));
        assert_eq!(relative_rms_error(&[1], &[]), None);
        let e = relative_rms_error(&[11, 9], &[10, 10]).unwrap();
        assert!((e - 0.1).abs() < 1e-9);
    }

    fn noise(n: usize, seed: u64) -> Vec<i32> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x = x
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                ((x >> 33) as i32) - (1 << 30)
            })
            .collect()
    }

    /// `b[n] = a[n - k]`: `b` is `a` delayed by `k` frames, or advanced when `k` is negative.
    fn shifted(a: &[i32], k: i64) -> Vec<i32> {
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

    const SEARCH: Search = Search {
        window: 4000,
        max_shift: 600,
    };

    fn stereo(samples: Vec<i32>) -> Capture {
        Capture {
            rate: 44100,
            channels: 2,
            samples,
        }
    }

    #[test]
    fn a_capture_shifted_by_k_frames_gives_k_with_its_sign() {
        let a = noise(6000, 1);
        for k in [-571, -33, -1, 1, 2, 31, 32, 33, 257, 600] {
            let o = find_offset(&a, &shifted(&a, k), SEARCH).unwrap();
            assert_eq!(o.frames, k, "shift {k}");
            assert!(o.score > 0.99, "shift {k}: {}", o.score);
        }
    }

    #[test]
    fn small_search_windows_use_the_exact_pass_only() {
        let a = noise(300, 2);
        let s = Search {
            window: 100,
            max_shift: 20,
        };
        for k in [-20, -3, 7, 20] {
            assert_eq!(find_offset(&a, &shifted(&a, k), s).unwrap().frames, k);
        }
    }

    #[test]
    fn an_identical_pair_gives_zero() {
        let a = noise(6000, 3);
        let o = find_offset(&a, &a, SEARCH).unwrap();
        assert_eq!(o.frames, 0);
        assert!((o.score - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_click_track_is_aligned_to_the_frame() {
        let mut a = vec![0; 6000];
        for at in (100..5990).step_by(500) {
            a[at] = 20_000_000;
            a[at + 1] = -20_000_000;
        }
        let search = Search {
            max_shift: 240,
            ..SEARCH
        };
        for k in [-123, 77] {
            assert_eq!(find_offset(&a, &shifted(&a, k), search).unwrap().frames, k);
        }
    }

    #[test]
    fn unrelated_noise_scores_low() {
        let o = find_offset(&noise(6000, 4), &noise(6000, 5), SEARCH).unwrap();
        assert!(o.score < 0.1, "{}", o.score);
    }

    #[test]
    fn a_capture_shorter_than_the_window_is_an_error_not_zero() {
        let a = noise(6000, 6);
        let need = SEARCH.window + 2 * SEARCH.max_shift;
        let short = &a[..need - 1];
        assert_eq!(
            find_offset(&a, short, SEARCH),
            Err(PcmError::TooShort {
                have: need - 1,
                need
            })
        );
        assert!(find_offset(short, &a, SEARCH).is_err());
        assert!(find_offset(&a[..need], &a[..need], SEARCH).is_ok());
        assert!(find_offset(&[], &[], SEARCH).is_err());
    }

    #[test]
    fn a_silent_reference_and_an_empty_window_are_errors() {
        let silent = vec![0; 6000];
        assert_eq!(
            find_offset(&silent, &noise(6000, 7), SEARCH),
            Err(PcmError::Silent)
        );
        let s = Search {
            window: 0,
            max_shift: 1,
        };
        assert!(matches!(
            find_offset(&silent, &silent, s),
            Err(PcmError::Param(_))
        ));
    }

    #[test]
    fn a_zero_run_of_exactly_n_frames_is_reported_and_n_minus_one_is_not() {
        let n = 50;
        let with_gap = |len: usize| {
            let mut s = vec![1; 400];
            s[100..100 + len * 2].fill(0);
            stereo(s)
        };
        assert_eq!(zero_runs(&with_gap(n), n), [Run { start: 50, len: n }]);
        assert_eq!(zero_runs(&with_gap(n - 1), n), []);
        assert_eq!(zero_runs(&with_gap(n + 5), n)[0].len, n + 5);
    }

    #[test]
    fn zero_runs_need_every_channel_silent_and_see_the_edges() {
        let mut s = vec![0, 0, 0, 7, 0, 0, 0, 0];
        assert_eq!(
            zero_runs(&stereo(s.clone()), 1),
            [Run { start: 0, len: 1 }, Run { start: 2, len: 2 }]
        );
        s.splice(0..0, [5, 5]);
        assert_eq!(zero_runs(&stereo(s), 2), [Run { start: 3, len: 2 }]);
    }

    #[test]
    fn rms_of_a_window_is_relative_to_full_scale() {
        let cap = stereo(vec![0, 0, 1 << 30, 1 << 30, -(1 << 30), -(1 << 30)]);
        assert!((rms(&cap, 1, 2).unwrap() - 0.5).abs() < 1e-12);
        assert_eq!(rms(&cap, 0, 1).unwrap(), 0.0);
        assert!(rms(&cap, 2, 2).is_err());
        assert!(rms(&cap, usize::MAX, 2).is_err());
        assert!(rms(&cap, 0, 0).is_err());
    }

    #[test]
    fn markers_and_onsets_are_found() {
        let mut x = vec![0; 3000];
        for at in [200, 900, 1700] {
            x[at] = 9;
            x[at + 3] = -9;
        }
        assert_eq!(onset(&x, 9), Some(200));
        assert_eq!(onset(&x, 10), None);
        assert_eq!(markers(&x, 9, 100), [200, 900, 1700]);
        assert_eq!(markers(&x, 9, 750), [200, 1700]);
    }

    fn wav(bits: u16, channels: u16, data: &[u8], declared: u32) -> Vec<u8> {
        let mut v = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(channels.to_le_bytes());
        v.extend(44100u32.to_le_bytes());
        v.extend((44100 * u32::from(channels) * u32::from(bits) / 8).to_le_bytes());
        v.extend((channels * bits / 8).to_le_bytes());
        v.extend(bits.to_le_bytes());
        v.extend(b"data");
        v.extend(declared.to_le_bytes());
        v.extend(data);
        v
    }

    #[test]
    fn wav_16_and_32_bits_are_read_to_full_scale() {
        let c = parse_wav(&wav(16, 2, &[1, 0, 255, 255], 4)).unwrap();
        assert_eq!((c.rate, c.channels), (44100, 2));
        assert_eq!(c.samples, [1 << 16, -1 << 16]);
        let c = parse_wav(&wav(32, 1, &[1, 0, 0, 0, 0, 0, 0, 128], 8)).unwrap();
        assert_eq!(c.samples, [1, i32::MIN]);
        assert_eq!(c.frames(), 2);
        assert_eq!(c.mono(), [1, i32::MIN]);
    }

    #[test]
    fn a_stale_wav_data_size_is_clamped_to_the_bytes_present() {
        let c = parse_wav(&wav(16, 2, &[1, 0, 2, 0, 3, 0, 4, 0, 5], u32::MAX)).unwrap();
        assert_eq!(c.samples.len(), 4);
        let c = parse_wav(&wav(16, 2, &[1, 0, 2, 0, 3, 0], 0xffff)).unwrap();
        assert_eq!(c.samples.len(), 2, "a partial frame is dropped");
    }

    #[test]
    fn a_malformed_wav_header_is_an_error() {
        let good = wav(16, 2, &[0; 8], 8);
        let mut cases: Vec<(&str, Vec<u8>)> = vec![
            ("empty", vec![]),
            ("short", good[..11].to_vec()),
            ("not riff", [b"RIFX".as_slice(), &good[4..]].concat()),
            ("not wave", [&good[..8], b"AVI ", &good[12..]].concat()),
            ("no data", good[..36].to_vec()),
            ("truncated fmt", good[..30].to_vec()),
        ];
        let mut float = good.clone();
        float[20] = 3;
        cases.push(("float", float));
        let mut bits = good.clone();
        bits[34] = 24;
        cases.push(("24 bits", bits));
        let mut zero = good.clone();
        zero[22] = 0;
        cases.push(("no channels", zero));
        let mut data_first = b"RIFF\0\0\0\0WAVEdata".to_vec();
        data_first.extend(4u32.to_le_bytes());
        data_first.extend([0; 4]);
        cases.push(("data before fmt", data_first));
        for (name, bytes) in cases {
            assert!(matches!(parse_wav(&bytes), Err(PcmError::Wav(_))), "{name}");
        }
    }

    #[test]
    fn files_are_read_as_wav_or_raw_by_extension() {
        let dir = crate::lms::tests::temp_dir("pcm-files");
        let raw = RawFormat {
            width: Width::S16,
            rate: 48000,
            channels: 2,
        };
        std::fs::write(dir.join("a.raw"), [1, 0, 2, 0]).unwrap();
        std::fs::write(dir.join("a.wav"), wav(16, 2, &[3, 0, 4, 0], 4)).unwrap();
        let c = read_file(&dir.join("a.raw"), raw).unwrap();
        assert_eq!((c.rate, c.samples), (48000, vec![1 << 16, 2 << 16]));
        assert_eq!(read_file(&dir.join("a.wav"), raw).unwrap().rate, 44100);
        assert!(matches!(
            read_file(&dir.join("missing.raw"), raw),
            Err(PcmError::Io { .. })
        ));
        let s32 = RawFormat {
            width: Width::S32,
            ..raw
        };
        assert_eq!(parse_raw(&[1, 0, 0, 0, 9], s32).samples, [1]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
