//! Peak heap of preparing one cover. Alone in its binary: the allocator counts every thread.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::Relaxed;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use melosik::art::prepare;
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
/// The bound stated in docs/software/ui.md. An RGBA PNG is the worst case: its decoded
/// buffer and the RGB copy are both alive for a moment.
const BOUND: usize = 32 * MIB;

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
        viewport,
    };
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let pixels = prepare(bytes, sides);
    let shown = pixels.is_some();
    drop(pixels);
    (PEAK.load(Relaxed) - before, shown)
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
    let refused = peak_of(include_bytes!("fixtures/progressive-444-2048.jpg"), 1080);
    let refused_scans = peak_of(&one_component_per_scan(2048, 3), 1080);
    let mib: Vec<_> = peaks
        .iter()
        .map(|(name, (peak, _))| format!("{name}: {:.1}", *peak as f64 / MIB as f64))
        .collect();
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
