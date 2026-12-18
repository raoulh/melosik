//! Envelopes of the transitions the server asks for, applied in place to interleaved samples.
//! Gains are 16.16 fixed point and change at every frame.

use crate::engine::{GAIN_MAX, UNITY};

/// Gain of frame `i` of a rise over `len` frames: silence at the first frame, one step short of
/// unity at the last, so that the frame after it plays at unity.
pub(crate) fn rise(i: usize, len: usize) -> i64 {
    if len == 0 || i >= len {
        return UNITY;
    }
    i as i64 * UNITY / len as i64
}

/// Scales the frames of a fade of `len` frames, `first` being the fade frame of the first
/// sample. A falling fade is the complement of the rising one. Frames past the fade are left
/// alone.
pub(crate) fn fade<'a>(
    samples: impl IntoIterator<Item = &'a mut i32>,
    ch: usize,
    first: usize,
    len: usize,
    rising: bool,
) {
    let gain = |i| {
        let g = rise(i, len);
        if rising { g } else { UNITY - g }
    };
    let mut frame = first;
    let mut c = 0;
    let mut g = gain(frame);
    for s in samples {
        if frame >= len {
            return;
        }
        *s = scaled(*s, g);
        c += 1;
        if c == ch {
            c = 0;
            frame += 1;
            g = gain(frame);
        }
    }
}

/// Mixes `incoming` into `outgoing`, from frame `first` of a crossfade of `len` frames: the
/// outgoing side falls while the incoming one rises, their gains add up to unity at every
/// frame, and each side is then scaled by its own replay gain. The sum is clipped to full
/// scale.
pub(crate) fn mix<'a>(
    outgoing: impl IntoIterator<Item = &'a mut i32>,
    incoming: impl IntoIterator<Item = i32>,
    ch: usize,
    first: usize,
    len: usize,
    replay: [i64; 2],
) {
    let gains = |i| {
        let up = rise(i, len);
        [
            with_replay(UNITY - up, replay[0]),
            with_replay(up, replay[1]),
        ]
    };
    let mut frame = first;
    let mut c = 0;
    let mut g = gains(frame);
    for (o, n) in outgoing.into_iter().zip(incoming) {
        if frame >= len {
            return;
        }
        let v = ((i64::from(*o) * g[0]) >> 16) + ((i64::from(n) * g[1]) >> 16);
        *o = clip(v);
        c += 1;
        if c == ch {
            c = 0;
            frame += 1;
            g = gains(frame);
        }
    }
}

fn with_replay(g: i64, replay: i64) -> i64 {
    g.saturating_mul(replay).min(GAIN_MAX) >> 16
}

// `g` never exceeds unity here, so the product stays within the sample range.
fn scaled(s: i32, g: i64) -> i32 {
    clip((i64::from(s) * g) >> 16)
}

fn clip(v: i64) -> i32 {
    i32::try_from(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: i64 = UNITY / 2;

    #[test]
    fn a_rise_starts_at_silence_and_ends_one_step_short_of_unity() {
        assert_eq!(rise(0, 4), 0);
        assert_eq!(rise(1, 4), UNITY / 4);
        assert_eq!(rise(2, 4), HALF);
        assert_eq!(rise(3, 4), 3 * UNITY / 4);
        assert_eq!(rise(4, 4), UNITY);
        assert_eq!(rise(9, 4), UNITY);
        assert_eq!(rise(0, 0), UNITY);
    }

    #[test]
    fn a_rise_is_linear_and_never_falls() {
        let len = 44_100;
        let mut last = -1;
        for i in 0..=len {
            let g = rise(i, len);
            assert!(g > last, "frame {i}");
            assert_eq!(g, i as i64 * UNITY / len as i64);
            last = g;
        }
    }

    #[test]
    fn a_fade_in_scales_each_frame_and_stops_at_its_end() {
        let mut s = vec![1 << 20; 2 * 6];
        fade(&mut s, 2, 0, 4, true);
        assert_eq!(
            s,
            [
                0,
                0,
                1 << 18,
                1 << 18,
                1 << 19,
                1 << 19,
                3 << 18,
                3 << 18,
                1 << 20,
                1 << 20,
                1 << 20,
                1 << 20
            ]
        );
    }

    #[test]
    fn a_fade_out_mirrors_the_fade_in() {
        let mut s = vec![1 << 20; 5];
        fade(&mut s, 1, 0, 4, false);
        assert_eq!(s, [1 << 20, 3 << 18, 1 << 19, 1 << 18, 1 << 20]);
    }

    #[test]
    fn a_fade_resumes_where_the_previous_block_stopped() {
        let mut whole = vec![-(1 << 24); 3 * 10];
        fade(&mut whole, 3, 0, 8, true);
        let mut split = vec![-(1 << 24); 3 * 10];
        let (a, b) = split.split_at_mut(3 * 3);
        fade(a.iter_mut(), 3, 0, 8, true);
        fade(b.iter_mut(), 3, 3, 8, true);
        assert_eq!(split, whole);
    }

    #[test]
    fn a_crossfade_keeps_a_constant_signal_at_full_level() {
        let len = 1000;
        let mut out = vec![1 << 24; 2 * len];
        mix(&mut out, std::iter::repeat(1 << 24), 2, 0, len, [UNITY; 2]);
        assert!(
            out.iter().all(|&s| (s - (1 << 24)).abs() <= 1),
            "{:?}",
            &out[..8]
        );
    }

    #[test]
    fn a_crossfade_moves_from_one_side_to_the_other() {
        let mut out = vec![1 << 20; 4];
        mix(&mut out, [0; 4], 1, 0, 4, [UNITY; 2]);
        assert_eq!(out, [1 << 20, 3 << 18, 1 << 19, 1 << 18]);
        let mut out = vec![0; 5];
        mix(&mut out, [1 << 20; 5], 1, 0, 4, [UNITY; 2]);
        assert_eq!(
            out,
            [0, 1 << 18, 1 << 19, 3 << 18, 0],
            "untouched past the end"
        );
    }

    #[test]
    fn each_side_of_a_crossfade_has_its_own_replay_gain() {
        let mut out = vec![1 << 20; 2];
        mix(&mut out, [1 << 20; 2], 1, 2, 4, [2 * UNITY, HALF]);
        // Frame 2: half of the outgoing side doubled, half of the incoming one halved.
        assert_eq!(out[0], (1 << 20) + (1 << 18));
        // Frame 3: a quarter doubled, three quarters halved.
        assert_eq!(out[1], (1 << 19) + 3 * (1 << 17));
    }

    #[test]
    fn a_crossfade_sum_is_clipped_not_wrapped() {
        let mut out = vec![i32::MAX; 2];
        mix(&mut out, [i32::MAX; 2], 1, 2, 4, [4 * UNITY, 4 * UNITY]);
        assert_eq!(out, [i32::MAX; 2]);
        let mut out = vec![i32::MIN; 2];
        mix(&mut out, [i32::MIN; 2], 1, 2, 4, [4 * UNITY, 4 * UNITY]);
        assert_eq!(out, [i32::MIN; 2]);
    }

    #[test]
    fn a_huge_replay_gain_saturates() {
        assert_eq!(with_replay(UNITY, i64::MAX), GAIN_MAX >> 16);
        assert_eq!(with_replay(HALF, UNITY), HALF);
    }
}
