//! How a firmware file says which version it holds.

/// What comes right before the version in the firmware file, closed by a zero byte. The update
/// tool and the check of the board image look for it in the file.
pub const MARK: &str = "melosik-bridge-version=";

/// `N` is `marked_len(version)`; a wrong one does not build when evaluated as a constant.
pub const fn marked<const N: usize>(version: &str) -> [u8; N] {
    assert!(N == marked_len(version));
    let mut out = [0; N];
    let mut i = 0;
    while i < N - 1 {
        out[i] = if i < MARK.len() {
            MARK.as_bytes()[i]
        } else {
            version.as_bytes()[i - MARK.len()]
        };
        i += 1;
    }
    out
}

pub const fn marked_len(version: &str) -> usize {
    MARK.len() + version.len() + 1
}

/// The version of a marked text. The mark is skipped, not compared: that would put a second one
/// in the file, without a version.
pub fn unmarked(text: &[u8]) -> &str {
    text.get(MARK.len()..)
        .and_then(|t| t.strip_suffix(&[0]))
        .and_then(|t| core::str::from_utf8(t).ok())
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSION: &str = "0.1.0+0123456789ab.grb";

    #[test]
    fn the_version_is_between_its_mark_and_a_zero_byte() {
        let text = marked::<{ marked_len(VERSION) }>(VERSION);
        assert_eq!(&text, b"melosik-bridge-version=0.1.0+0123456789ab.grb\0");
        assert_eq!(unmarked(&text), VERSION);
    }

    #[test]
    fn a_text_too_short_or_without_end_has_no_version() {
        assert_eq!(unmarked(b"0.1.0\0"), "");
        assert_eq!(unmarked(b"melosik-bridge-version=0.1.0"), "");
        assert_eq!(unmarked(b"melosik-bridge-version=\xff\0"), "");
        assert_eq!(unmarked(b""), "");
    }

    #[test]
    #[should_panic]
    fn a_wrong_length_is_refused() {
        marked::<30>(VERSION);
    }
}
