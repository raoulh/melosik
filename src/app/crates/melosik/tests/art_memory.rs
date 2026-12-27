//! Peak heap of preparing one cover. Alone in its binary: the allocator counts every thread.
#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::Relaxed;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use melosik::art::{Rank, prepare};
use melosik_net::cover::MAX_ENCODED;
use melosik_ui::CoverSides;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn grew(by: usize) {
    let live = LIVE.fetch_add(by, Relaxed) + by;
    PEAK.fetch_max(live, Relaxed);
}

// SAFETY: every call is forwarded unchanged to the system allocator; only sizes are counted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: same contract as the caller's.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            grew(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: same contract as the caller's.
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: same contract as the caller's.
        let moved = unsafe { System.realloc(ptr, layout, new_size) };
        if !moved.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            grew(new_size);
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const SIDE: u32 = 2048;
const MIB: usize = 1 << 20;
/// The bound stated in docs/software/ui.md.
const BOUND: usize = 32 * MIB;

/// What a change of track keeps at 1080, as stated in docs/software/ui.md: the cover shown, the
/// next one and the background between them.
const CHANGE_BOUND: usize = 12 * MIB;

fn gradient(channels: usize) -> Vec<u8> {
    (0..SIDE as usize * SIDE as usize * channels)
        .map(|i| (i % 251) as u8)
        .collect()
}

/// Heap held at the worst moment of `prepare`, above what was live before it, and whether a
/// cover came out.
fn peak_of(bytes: &[u8], viewport: u32) -> (usize, bool) {
    let sides = CoverSides {
        cover: 450,
        card: 180,
        tile: 240,
        viewport,
    };
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let pixels = prepare(bytes, sides, Rank::Cover, &|| true);
    let shown = pixels.is_some();
    drop(pixels);
    (PEAK.load(Relaxed) - before, shown)
}

/// Heap held during the fade from one cover to another.
fn held_by_a_change(covers: [&[u8]; 2]) -> usize {
    let sides = CoverSides {
        cover: 450,
        card: 180,
        tile: 240,
        viewport: 1080,
    };
    let before = LIVE.load(Relaxed);
    let [shown, next] = covers.map(|bytes| prepare(bytes, sides, Rank::Ahead, &|| true).unwrap());
    let next = next.over(Some(shown.backdrop.clone()));
    assert!(next.blend.is_some());
    let held = LIVE.load(Relaxed) - before;
    drop((shown, next));
    held
}

// A progressive JPEG keeps every component's 16-bit coefficients until its last scan, then
// writes the RGB output: Σ(MCUs × 64 × Hi × Vi × 2) + 3·w·h, plus the copied input. Measured
// at 2048²: 36.2 MiB in 4:4:4, 44.2 MiB in CMYK, 24.3 MiB in 4:2:0, so `decode` refuses one
// whose sum is over 31 MiB. The largest squares kept, 1896² in 4:4:4 and 1712² in CMYK,
// peak at 31.0 and 30.9 MiB. A baseline JPEG whose first scan lacks a component keeps them
// the same way.
const PROGRESSIVE: [(&str, &[u8]); 3] = [
    (
        "4:4:4 1896",
        include_bytes!("fixtures/progressive-444-1896.jpg"),
    ),
    (
        "CMYK 1712",
        include_bytes!("fixtures/progressive-cmyk-1712.jpg"),
    ),
    (
        "4:2:0 2048",
        include_bytes!("fixtures/progressive-420-2048.jpg"),
    ),
];

/// A baseline JPEG of flat grey whose scans carry one component each, as `cjpeg -scans` writes
/// them. Its one-code Huffman tables make every block two zero bits.
fn one_component_per_scan(side: u16, components: u8) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
    bytes.extend([1; 64]);
    // A DC table, then an AC table, each with a single 1-bit code for symbol 0.
    for class in [0x00, 0x10] {
        bytes.extend([0xff, 0xc4, 0, 20, class, 1]);
        bytes.extend([0; 16]);
    }
    bytes.extend([0xff, 0xc0]);
    bytes.extend((8 + 3 * u16::from(components)).to_be_bytes());
    bytes.push(8);
    bytes.extend(side.to_be_bytes());
    bytes.extend(side.to_be_bytes());
    bytes.push(components);
    for id in 1..=components {
        bytes.extend([id, 0x11, 0]);
    }
    let blocks = usize::from(side.div_ceil(8)).pow(2);
    for id in 1..=components {
        bytes.extend([0xff, 0xda, 0, 8, 1, id, 0, 0, 63, 0]);
        bytes.resize(bytes.len() + (2 * blocks).div_ceil(8), 0);
    }
    bytes.extend([0xff, 0xd9]);
    bytes
}

/// A baseline JPEG in one scan of `components`, `metadata` between its first marker and its
/// frame. Every coefficient is coded and takes `size` bits after its 1-bit code: 4 components
/// at 3 bits and 3 at 4 bits come close to 8 MiB at 2048².
fn dense_baseline(side: u16, components: u8, size: u8, metadata: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8];
    bytes.extend(metadata);
    bytes.extend([0xff, 0xdb, 0, 67, 0]);
    bytes.extend([1; 64]);
    for (class, symbol) in [(0x00, 0), (0x10, size)] {
        bytes.extend([0xff, 0xc4, 0, 20, class, 1]);
        bytes.extend([0; 15]);
        bytes.push(symbol);
    }
    bytes.extend([0xff, 0xc0]);
    bytes.extend((8 + 3 * u16::from(components)).to_be_bytes());
    bytes.push(8);
    bytes.extend(side.to_be_bytes());
    bytes.extend(side.to_be_bytes());
    bytes.push(components);
    for id in 1..=components {
        bytes.extend([id, 0x11, 0]);
    }
    bytes.extend([0xff, 0xda]);
    bytes.extend((6 + 2 * u16::from(components)).to_be_bytes());
    bytes.push(components);
    for id in 1..=components {
        bytes.extend([id, 0]);
    }
    bytes.extend([0, 63, 0]);
    let blocks = usize::from(side.div_ceil(8)).pow(2) * usize::from(components);
    let bits = blocks * (1 + 63 * (1 + usize::from(size)));
    bytes.resize(bytes.len() + bits.div_ceil(8), 0);
    bytes.extend([0xff, 0xd9]);
    bytes
}

/// `total` bytes of APP segments, `head` giving the start of each from its index and offset.
fn app_segments(
    marker: u8,
    total: usize,
    length: usize,
    head: impl Fn(usize, usize) -> Vec<u8>,
) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(total);
    let (mut index, mut offset) = (0, 0);
    while bytes.len() + length + 2 <= total {
        let head = head(index, offset);
        let body = length - 2 - head.len();
        bytes.extend([0xff, marker]);
        bytes.extend((length as u16).to_be_bytes());
        bytes.extend(head);
        bytes.resize(bytes.len() + body, 0);
        index += 1;
        offset += body;
    }
    bytes
}

const LONGEST: usize = 0xffff;

fn icc_segments(total: usize, length: usize) -> Vec<u8> {
    app_segments(0xe2, total, length, |index, _| {
        [&b"ICC_PROFILE\0"[..], &[index as u8, 255]].concat()
    })
}

/// Extended XMP, whose segments the decoder keeps then joins into one more copy.
fn xmp_segments(total: usize) -> Vec<u8> {
    const HEAD: usize = 35 + 32 + 8;
    let joined = total / (LONGEST + 2) * (LONGEST - 2 - HEAD);
    app_segments(0xe1, total, LONGEST, |_, offset| {
        let mut head = b"http://ns.adobe.com/xmp/extension/\0".to_vec();
        head.extend([b'0'; 32]);
        head.extend((joined as u32).to_be_bytes());
        head.extend((offset as u32).to_be_bytes());
        head
    })
}

fn noise(size: usize) -> impl Iterator<Item = u8> {
    let mut state = 1u32;
    (0..size).map(move |_| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as u8
    })
}

/// A PNG whose first `size` bytes of pixels are noise and the others zero, with a profile that
/// does not deflate.
fn noisy_png(size: usize, profile: usize) -> Vec<u8> {
    let mut pixels: Vec<u8> = noise(size).collect();
    pixels.resize((SIDE * SIDE * 4) as usize, 0);
    let mut png = Vec::new();
    let mut encoder = PngEncoder::new(&mut png);
    if profile > 0 {
        encoder.set_icc_profile(noise(profile).collect()).unwrap();
    }
    encoder
        .write_image(&pixels, SIDE, SIDE, ExtendedColorType::Rgba8)
        .unwrap();
    png
}

fn noisy_jpeg(quality: u8) -> Vec<u8> {
    let pixels: Vec<u8> = noise((SIDE * SIDE * 3) as usize).collect();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, quality)
        .encode(&pixels, SIDE, SIDE, ExtendedColorType::Rgb8)
        .unwrap();
    jpeg
}

/// Segments after the last scan, which the decoder still reads and keeps.
fn with_trailing_segments(jpeg: &[u8], segments: &[u8]) -> Vec<u8> {
    let (scans, end) = jpeg.split_at(jpeg.len() - 2);
    [scans, segments, end].concat()
}

/// Bytes of a flat `dense_baseline` of 3 components without metadata, rounded up.
const FLAT: usize = 1_600_000;

/// Covers close to the encoded limit, by where their weight is.
fn heavy() -> Vec<(&'static str, Vec<u8>)> {
    let metadata = MAX_ENCODED - FLAT;
    let exif = app_segments(0xe1, 6_000_000, LONGEST, |_, _| b"Exif\0\0".to_vec());
    vec![
        ("RGB JPEG, noise", noisy_jpeg(89)),
        ("RGB JPEG, dense", dense_baseline(2048, 3, 4, &[])),
        ("CMYK JPEG, dense", dense_baseline(2048, 4, 3, &[])),
        (
            "RGB JPEG, ICC",
            dense_baseline(2048, 3, 0, &icc_segments(metadata, LONGEST)),
        ),
        ("RGB JPEG, EXIF", dense_baseline(2048, 3, 0, &exif)),
        (
            "RGB JPEG, XMP",
            dense_baseline(2048, 3, 0, &xmp_segments(6_000_000)),
        ),
        ("PNG, noise", noisy_png(5_700_000, 0)),
        ("PNG, noise and ICC", noisy_png(5_300_000, 500_000)),
    ]
}

/// Covers whose pixels alone would be accepted.
fn over_by_metadata() -> Vec<(&'static str, Vec<u8>)> {
    let metadata = MAX_ENCODED - FLAT;
    let progressive = include_bytes!("fixtures/progressive-420-2048.jpg");
    vec![
        (
            "8 MiB of XMP",
            dense_baseline(2048, 3, 0, &xmp_segments(metadata)),
        ),
        (
            "tiny ICC segments",
            dense_baseline(2048, 3, 0, &icc_segments(metadata, 17)),
        ),
        (
            "tiny segments after the last scan",
            with_trailing_segments(progressive, &icc_segments(3_000_000, 17)),
        ),
        ("PNG, 8 MB of ICC", noisy_png(0, 7_800_000)),
    ]
}

#[test]
fn a_cover_at_the_size_limit_stays_within_its_memory_bound() {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 80)
        .encode(&gradient(3), SIDE, SIDE, ExtendedColorType::Rgb8)
        .unwrap();
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&gradient(4), SIDE, SIDE, ExtendedColorType::Rgba8)
        .unwrap();
    // Profiles that deflate to a few KiB: inflated whole, a large one would be held next to the
    // pixels.
    let with_icc = |profile: usize, side: u32| {
        let mut png = Vec::new();
        let mut encoder = PngEncoder::new(&mut png);
        encoder.set_icc_profile(vec![0; profile]).unwrap();
        let pixels = &gradient(4)[..(side * side * 4) as usize];
        encoder
            .write_image(pixels, side, side, ExtendedColorType::Rgba8)
            .unwrap();
        png
    };
    let mut peaks = vec![
        ("JPEG 720", peak_of(&jpeg, 720)),
        ("JPEG 1080", peak_of(&jpeg, 1080)),
        ("PNG 720", peak_of(&png, 720)),
        ("PNG 1080", peak_of(&png, 1080)),
        ("PNG, 1 MiB ICC", peak_of(&with_icc(MIB, SIDE), 1080)),
        ("1×1, 64 MiB ICC", peak_of(&with_icc(64 * MIB, 1), 720)),
        // Keep this profile large: if image ever hands png the whole pixel budget, the
        // profile is kept beside the pixels and this peak goes about 0.8 MiB over the bound.
        ("PNG, 15 MiB ICC", peak_of(&with_icc(15 * MIB, SIDE), 1080)),
    ];
    for (name, bytes) in PROGRESSIVE {
        peaks.push((name, peak_of(bytes, 1080)));
    }
    peaks.push((
        "baseline, a scan per component, 1896",
        peak_of(&one_component_per_scan(1896, 3), 1080),
    ));
    peaks.push((
        "4:2:0 2048, tiny segments after the last scan",
        peak_of(
            &with_trailing_segments(PROGRESSIVE[2].1, &icc_segments(750_000, 17)),
            1080,
        ),
    ));
    for (name, bytes) in heavy() {
        assert!(
            (7_500_000..=MAX_ENCODED).contains(&bytes.len()),
            "{name}: {} bytes",
            bytes.len()
        );
        peaks.push((name, peak_of(&bytes, 1080)));
    }
    for (name, bytes) in over_by_metadata() {
        assert!(bytes.len() <= MAX_ENCODED, "{name}: {} bytes", bytes.len());
        let (peak, shown) = peak_of(&bytes, 1080);
        // The PNG decoder reads a profile up to its own budget before it refuses the file.
        assert!(
            !shown && peak < 3 * MIB,
            "{name}: {peak} bytes, shown {shown}"
        );
    }
    let change = held_by_a_change([&jpeg, PROGRESSIVE[2].1]);
    assert!(change < CHANGE_BOUND, "a change: {change} bytes");
    let refused = peak_of(include_bytes!("fixtures/progressive-444-2048.jpg"), 1080);
    let refused_scans = peak_of(&one_component_per_scan(2048, 3), 1080);
    let mib: Vec<_> = peaks
        .iter()
        .map(|(name, (peak, _))| format!("{name}: {:.1}", *peak as f64 / MIB as f64))
        .collect();
    println!("peaks in MiB: {mib:#?}");
    assert!(
        peaks.iter().all(|(_, (peak, _))| *peak < BOUND),
        "peaks in MiB: {mib:?}"
    );
    let shown: Vec<_> = peaks
        .iter()
        .map(|(name, (_, shown))| (*name, *shown))
        .collect();
    assert!(shown.iter().all(|(_, shown)| *shown), "{shown:?}");
    assert!(!refused.1 && refused.0 < MIB, "{refused:?}");
    assert!(
        !refused_scans.1 && refused_scans.0 < MIB,
        "{refused_scans:?}"
    );
}
