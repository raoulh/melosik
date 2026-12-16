//! Sample comparison for decoder and output tests. Samples are full-scale `i32`, as the
//! engine writes them.

/// Little-endian signed 16-bit PCM, scaled to full-scale `i32`.
pub fn s16le(bytes: &[u8]) -> Vec<i32> {
    let (frames, _) = bytes.as_chunks::<2>();
    frames
        .iter()
        .map(|b| i32::from(i16::from_le_bytes(*b)) << 16)
        .collect()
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
}
