//! Peak heap of preparing one thumbnail. Alone in its binary: the allocator counts every thread.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::Relaxed;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use melosik::thumbs::{MAX_SIDE, prepare};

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
/// The bound stated in docs/software/ui.md, the same as a cover's: the decode is the same.
const BOUND: usize = 32 * MIB;

fn gradient(channels: usize) -> Vec<u8> {
    (0..SIDE as usize * SIDE as usize * channels)
        .map(|i| (i % 251) as u8)
        .collect()
}

fn peak_of(bytes: &[u8], side: u32) -> (usize, bool) {
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let thumb = prepare(bytes, side);
    let shown = thumb.is_some();
    drop(thumb);
    (PEAK.load(Relaxed) - before, shown)
}

#[test]
fn a_thumbnail_at_the_size_limit_stays_within_its_memory_bound() {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 80)
        .encode(&gradient(3), SIDE, SIDE, ExtendedColorType::Rgb8)
        .unwrap();
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&gradient(4), SIDE, SIDE, ExtendedColorType::Rgba8)
        .unwrap();
    let progressive: &[u8] = include_bytes!("fixtures/progressive-444-1896.jpg");
    let peaks = [
        ("JPEG 72", peak_of(&jpeg, 72)),
        ("JPEG max", peak_of(&jpeg, MAX_SIDE)),
        ("PNG 208", peak_of(&png, 208)),
        ("PNG max", peak_of(&png, MAX_SIDE)),
        (
            "progressive 4:4:4 1896, max",
            peak_of(progressive, MAX_SIDE),
        ),
    ];
    let mib: Vec<_> = peaks
        .iter()
        .map(|(name, (peak, _))| format!("{name}: {:.1}", *peak as f64 / MIB as f64))
        .collect();
    assert!(
        peaks
            .iter()
            .all(|(_, (peak, shown))| *peak < BOUND && *shown),
        "peaks in MiB: {mib:?}"
    );
}
