//! Rate conversion between the decoder and the queue, for an output that does not take the
//! track's rate. Every buffer is sized when the track opens: nothing is allocated per block.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler as _};

use crate::contained::{Contained, contain};

const WHAT: &str = "rate conversion";

pub(crate) struct Resampler {
    fft: Contained<Fft<f32>>,
    ch: usize,
    from: u32,
    to: u32,
    /// One input chunk, interleaved, and the frames already in it.
    input: Vec<f32>,
    filled: usize,
    output: Vec<f32>,
    /// Output frames still to drop: the filter delay, so that the track starts on time.
    delay: usize,
    taken: u64,
    given: u64,
}

impl Resampler {
    pub(crate) fn new(from: u32, to: u32, ch: usize, chunk: usize) -> Result<Self, String> {
        let (fft, frames_in, frames_out, delay) = contain(WHAT, || {
            let fft = Fft::<f32>::new(
                from as usize,
                to as usize,
                chunk.max(1),
                ch,
                FixedSync::Both,
            )
            .map_err(|e| format!("resampler from {from} to {to} Hz: {e}"))?;
            let (i, o) = (fft.input_frames_next(), fft.output_frames_next());
            let delay = fft.output_delay();
            Ok::<_, String>((fft, i, o, delay))
        })??;
        Ok(Self {
            input: vec![0.0; frames_in * ch],
            output: vec![0.0; frames_out * ch],
            delay,
            fft: Contained::new(WHAT, fft),
            ch,
            from,
            to,
            filled: 0,
            taken: 0,
            given: 0,
        })
    }

    pub(crate) fn rate(&self) -> u32 {
        self.to
    }

    pub(crate) fn channels(&self) -> usize {
        self.ch
    }

    /// The filter panicked earlier, which was reported then.
    pub(crate) fn discarded(&self) -> bool {
        self.fft.discarded()
    }

    /// Whether a track at `from` Hz with `ch` channels can go on through this filter.
    pub(crate) fn takes(&self, from: u32, to: u32, ch: usize) -> bool {
        (self.from, self.to, self.ch) == (from, to, ch)
    }

    /// Frames still held in the filter, out once `finish` flushes it.
    pub(crate) fn pending(&self) -> usize {
        usize::try_from(self.total().saturating_sub(self.given)).unwrap_or(0)
    }

    /// Output frames of all the input taken so far.
    fn total(&self) -> u64 {
        let (from, to) = (u128::from(self.from), u128::from(self.to));
        u64::try_from((u128::from(self.taken) * to + from / 2) / from).unwrap_or(0)
    }

    /// Most samples that `n` input samples can add to the output.
    pub(crate) fn bound(&self, n: usize) -> usize {
        (n * self.to as usize).div_ceil(self.from as usize) + self.output.len()
    }

    /// Converts whole frames; the output lags by up to one chunk.
    pub(crate) fn push(&mut self, samples: &[i32], out: &mut Vec<i32>) -> Result<(), String> {
        let mut rest = samples;
        while !rest.is_empty() {
            let at = self.filled * self.ch;
            let take = rest.len().min(self.input.len() - at);
            // A 32-bit sample keeps 24 significant bits in an f32: those of a 24-bit source.
            for (d, s) in self.input[at..at + take].iter_mut().zip(&rest[..take]) {
                *d = *s as f32;
            }
            self.filled += take / self.ch;
            self.taken += (take / self.ch) as u64;
            rest = &rest[take..];
            if at + take == self.input.len() {
                self.run(out)?;
            }
        }
        Ok(())
    }

    /// Flushes the filter: the track ends with as many frames as it had, at the new rate.
    pub(crate) fn finish(&mut self, out: &mut Vec<i32>) -> Result<(), String> {
        let total = self.total();
        while self.given < total {
            self.input[self.filled * self.ch..].fill(0.0);
            self.run(out)?;
        }
        let over = usize::try_from(self.given - total).unwrap_or(0) * self.ch;
        out.truncate(out.len().saturating_sub(over));
        self.given = total;
        Ok(())
    }

    fn run(&mut self, out: &mut Vec<i32>) -> Result<(), String> {
        let (ch, frames_in, frames_out) = (
            self.ch,
            self.input.len() / self.ch,
            self.output.len() / self.ch,
        );
        let input =
            InterleavedSlice::new(&self.input[..], ch, frames_in).map_err(|e| e.to_string())?;
        let mut output = InterleavedSlice::new_mut(&mut self.output[..], ch, frames_out)
            .map_err(|e| e.to_string())?;
        let (_, n) = self.fft.run(|fft| {
            #[cfg(test)]
            crate::tests::faulty::trip(&self.input);
            fft.process_into_buffer(&input, &mut output, None)
                .map_err(|e| e.to_string())
        })?;
        self.filled = 0;
        let skip = self.delay.min(n);
        self.delay -= skip;
        // Saturating: the filter rings past full scale on a clipped source.
        out.extend(
            self.output[skip * ch..n * ch]
                .iter()
                .map(|x| x.round() as i32),
        );
        self.given += (n - skip) as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use melosik_testkit::fixtures::sine;

    use super::*;

    const AMP: i32 = 1 << 30;

    fn convert(from: u32, to: u32, ch: usize, input: &[i32], block: usize) -> Vec<i32> {
        let mut r = Resampler::new(from, to, ch, 1024).unwrap();
        let mut out = Vec::new();
        for b in input.chunks(block * ch) {
            r.push(b, &mut out).unwrap();
        }
        r.finish(&mut out).unwrap();
        out
    }

    /// Least-squares fit of a sine of `hz`: its amplitude, and the RMS of what is left.
    fn fit(x: &[i32], rate: u32, hz: f64) -> (f64, f64) {
        let w = TAU * hz / f64::from(rate);
        let (mut cc, mut ss, mut cs, mut xc, mut xs) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (n, v) in x.iter().enumerate() {
            let (s, c) = (w * n as f64).sin_cos();
            let v = f64::from(*v);
            (cc, ss, cs, xc, xs) = (cc + c * c, ss + s * s, cs + c * s, xc + v * c, xs + v * s);
        }
        let det = cc * ss - cs * cs;
        let (a, b) = ((xc * ss - xs * cs) / det, (xs * cc - xc * cs) / det);
        let left: f64 = x
            .iter()
            .enumerate()
            .map(|(n, v)| {
                let (s, c) = (w * n as f64).sin_cos();
                (f64::from(*v) - a * c - b * s).powi(2)
            })
            .sum();
        ((a * a + b * b).sqrt(), (left / x.len() as f64).sqrt())
    }

    fn db(ratio: f64) -> f64 {
        20.0 * ratio.log10()
    }

    /// A second of the output, away from the edges where the filter starts and stops.
    fn middle(out: &[i32], rate: u32) -> &[i32] {
        &out[rate as usize / 4..][..rate as usize]
    }

    /// Level of the tone in dB against `AMP`, and what is left beside it, in dB under the tone.
    fn tone(from: u32, to: u32, hz: f64) -> (f64, f64) {
        let input = sine(from, hz, from as usize * 2, AMP);
        let out = convert(from, to, 1, &input, 4096);
        let (amp, left) = fit(middle(&out, to), to, hz);
        (db(amp / f64::from(AMP)), db(left * 2f64.sqrt() / amp))
    }

    #[test]
    fn a_tone_keeps_its_frequency_and_level_with_nothing_beside_it() {
        let to = 48_000;
        let input = sine(44_100, 1000.0, 88_200, AMP);
        let out = convert(44_100, to, 1, &input, 4096);
        let part = middle(&out, to);
        let peak = (0..=80)
            .map(|i| 990.0 + f64::from(i) * 0.25)
            .max_by(|a, b| fit(part, to, *a).0.total_cmp(&fit(part, to, *b).0))
            .unwrap();
        assert!((peak - 1000.0).abs() < 1.0, "peak at {peak} Hz");
        for (from, hz) in [
            (44_100, 1000.0),
            (44_100, 15_000.0),
            (96_000, 1000.0),
            (96_000, 15_000.0),
        ] {
            let (level, left) = tone(from, to, hz);
            eprintln!("{from} Hz to {to} Hz, {hz} Hz: level {level:.3} dB, rest {left:.1} dB");
            assert!(
                level.abs() < 0.5,
                "{from} to {to}, {hz} Hz: level {level} dB"
            );
            assert!(
                left < -60.0,
                "{from} to {to}, {hz} Hz: {left} dB beside the tone"
            );
        }
    }

    #[test]
    fn a_tone_above_the_new_nyquist_frequency_is_removed() {
        let (from, to) = (96_000, 48_000);
        for hz in [26_000.0, 30_000.0, 40_000.0] {
            let input = sine(from, hz, from as usize * 2, AMP);
            let out = convert(from, to, 1, &input, 4096);
            let part = middle(&out, to);
            let rms = (part.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / part.len() as f64)
                .sqrt();
            let left = db(rms * 2f64.sqrt() / f64::from(AMP));
            eprintln!("{hz} Hz at {from} Hz to {to} Hz: {left:.1} dB");
            assert!(left < -60.0, "{hz} Hz folds back at {left} dB");
        }
    }

    #[test]
    fn the_output_holds_the_input_frames_times_the_ratio() {
        for (from, to, ch) in [
            (44_100, 48_000, 2),
            (96_000, 48_000, 2),
            (8_000, 48_000, 1),
            (192_000, 44_100, 2),
            (48_000, 44_100, 2),
        ] {
            for frames in [0, 1, 999, 44_100, 100_003] {
                for block in [1, 37, 4096] {
                    let input = vec![7; frames * ch];
                    let out = convert(from, to, ch, &input, block);
                    let want = (frames as u64 * u64::from(to)).div_ceil(u64::from(from));
                    let got = (out.len() / ch) as u64;
                    assert!(
                        got.abs_diff(want) <= 1 && out.len().is_multiple_of(ch),
                        "{frames} frames from {from} to {to} Hz in blocks of {block}: {got}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_output_length_is_rounded_to_the_nearest_frame() {
        // 1001 frames at 44.1 kHz are 1089.52 at 48 kHz, 1002 are 1090.61, 999 are 1087.35.
        for (frames, want) in [(1001, 1090), (1002, 1091), (999, 1087)] {
            let out = convert(44_100, 48_000, 2, &vec![7; 2 * frames], 37);
            assert_eq!(out.len(), 2 * want, "{frames} frames");
        }
    }

    #[test]
    fn a_click_comes_out_at_its_own_time() {
        let mut input = vec![0; 44_100];
        input[10_000] = AMP;
        let out = convert(44_100, 48_000, 1, &input, 512);
        let at = (0..out.len()).max_by_key(|i| out[*i]).unwrap();
        let want = 10_000 * 48_000 / 44_100;
        assert!(at.abs_diff(want) <= 1, "the click is at {at}, not {want}");
    }

    #[test]
    fn channels_stay_apart() {
        let left = sine(44_100, 1000.0, 44_100, AMP);
        let input: Vec<i32> = left.iter().flat_map(|s| [*s, 0]).collect();
        let out = convert(44_100, 48_000, 2, &input, 4096);
        assert!(out.iter().skip(1).step_by(2).all(|s| *s == 0));
        assert!(out.iter().step_by(2).any(|s| s.abs() > AMP / 2));
    }

    #[test]
    fn full_scale_saturates_instead_of_wrapping() {
        let square: Vec<i32> = (0..20_000)
            .map(|n| if n / 50 % 2 == 0 { i32::MAX } else { i32::MIN })
            .collect();
        let out = convert(44_100, 48_000, 1, &square, 4096);
        // A wrapped sample would flip sign in the middle of a half period.
        let flips = out.windows(2).filter(|w| (w[0] > 0) != (w[1] > 0)).count();
        assert!(flips < 20_000 / 50 + 4, "{flips} sign changes");
        assert!(out.contains(&i32::MAX));
    }

    #[test]
    fn a_rate_the_filter_cannot_take_is_an_error() {
        assert!(Resampler::new(0, 48_000, 2, 1024).is_err());
    }

    #[test]
    fn nothing_is_allocated_once_the_buffers_are_sized() {
        let mut r = Resampler::new(44_100, 48_000, 2, 1024).unwrap();
        let block = sine(44_100, 1000.0, 8192, AMP);
        let mut out = Vec::with_capacity(r.bound(block.len()));
        r.push(&block, &mut out).unwrap();
        out.clear();
        let before = counting::allocations();
        for _ in 0..50 {
            r.push(&block, &mut out).unwrap();
            out.clear();
        }
        assert_eq!(counting::allocations(), before);
    }

    /// Counts the allocations of the current thread, so that parallel tests do not interfere.
    // A global allocator is the only way to see an allocation made inside the filter crate.
    #[allow(unsafe_code)]
    mod counting {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static COUNT: Cell<u64> = const { Cell::new(0) };
        }

        pub(super) fn allocations() -> u64 {
            COUNT.with(Cell::get)
        }

        struct Counting;

        // SAFETY: every call goes to the system allocator unchanged.
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                let _ = COUNT.try_with(|c| c.set(c.get() + 1));
                unsafe { System.alloc(layout) }
            }

            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                unsafe { System.dealloc(ptr, layout) }
            }

            unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
                let _ = COUNT.try_with(|c| c.set(c.get() + 1));
                unsafe { System.realloc(ptr, layout, size) }
            }
        }

        #[global_allocator]
        static GLOBAL: Counting = Counting;
    }
}
