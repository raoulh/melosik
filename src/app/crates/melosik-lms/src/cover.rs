//! Cover art URLs resized by the server, and their cache file names.

use melosik_core::CoverRef;

/// Path on the LMS web server of a cover fitted into `size`×`size`, aspect kept.
pub fn cover_url(cover: &CoverRef, size: u32) -> String {
    let spec = format!("{size}x{size}_m");
    match cover {
        CoverRef::Artwork(id) => format!("/music/{}/cover_{spec}", encode(id)),
        // Remote images go through the server proxy, which resizes them too.
        CoverRef::Remote(url) => format!("/imageproxy/{}/image_{spec}", encode(url)),
        CoverRef::Server(path) => {
            let path = path.trim_start_matches('/');
            let (dir, file) = path.rsplit_once('/').map_or(("", path), |(d, f)| (d, f));
            let file = match file.rsplit_once('.') {
                Some((stem, ext)) if !stem.is_empty() => format!("{stem}_{spec}.{ext}"),
                _ => format!("{file}_{spec}"),
            };
            if dir.is_empty() {
                format!("/{file}")
            } else {
                format!("/{dir}/{file}")
            }
        }
    }
}

/// File name of a cover in the cache: stable across runs, without characters from the URL.
pub fn cover_cache_key(cover: &CoverRef, size: u32) -> String {
    let (kind, value) = match cover {
        CoverRef::Artwork(v) => (b'a', v),
        CoverRef::Remote(v) => (b'r', v),
        CoverRef::Server(v) => (b's', v),
    };
    // FNV-1a: std's hasher is not stable across releases.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in std::iter::once(kind).chain(value.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}-{size}.img")
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_are_resized_by_the_server() {
        assert_eq!(
            cover_url(&CoverRef::Artwork("8a2c".into()), 300),
            "/music/8a2c/cover_300x300_m"
        );
        assert_eq!(
            cover_url(&CoverRef::Remote("http://x.org/a b.jpg?s=1".into()), 96),
            "/imageproxy/http%3A%2F%2Fx.org%2Fa%20b.jpg%3Fs%3D1/image_96x96_m"
        );
        assert_eq!(
            cover_url(
                &CoverRef::Server("plugins/x/html/images/icon.png".into()),
                40
            ),
            "/plugins/x/html/images/icon_40x40_m.png"
        );
        assert_eq!(
            cover_url(&CoverRef::Server("/icon.png".into()), 40),
            "/icon_40x40_m.png"
        );
        assert_eq!(
            cover_url(&CoverRef::Server("img/.hidden".into()), 40),
            "/img/.hidden_40x40_m"
        );
        assert_eq!(
            cover_url(&CoverRef::Server("noext".into()), 40),
            "/noext_40x40_m"
        );
    }

    #[test]
    fn cache_keys_are_stable_and_distinct() {
        let a = CoverRef::Artwork("é/../x".into());
        let key = cover_cache_key(&a, 300);
        assert_eq!(key, cover_cache_key(&a, 300));
        assert!(
            key.ends_with("-300.img")
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b))
        );
        assert_ne!(key, cover_cache_key(&a, 96));
        assert_ne!(
            key,
            cover_cache_key(&CoverRef::Server("é/../x".into()), 300)
        );
        assert_ne!(
            key,
            cover_cache_key(&CoverRef::Remote("é/../x".into()), 300)
        );
        assert_eq!(
            cover_cache_key(&CoverRef::Artwork(String::new()), 1),
            "af63dc4c8601ec8c-1.img"
        );
    }
}
