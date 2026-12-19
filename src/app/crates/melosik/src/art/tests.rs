use std::sync::mpsc::{Receiver, Sender, channel};

use image::ExtendedColorType;
use image::ImageEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use melosik_core::{CoverImages, CoverRef};
use melosik_ui::{CoverPixels, CoverSides};
use slint::SharedPixelBuffer;

use super::*;

const SIDES: CoverSides = CoverSides {
    cover: 450,
    card: 180,
    viewport: 720,
};

/// Noise, so that the encoders cannot shrink the file to nothing.
fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_u32;
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect()
}

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let pixels = noise(width as usize * height as usize * 3);
    JpegEncoder::new_with_quality(&mut out, 80)
        .encode(&pixels, width, height, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn png_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let pixels = noise(width as usize * height as usize * 4);
    PngEncoder::new(&mut out)
        .write_image(&pixels, width, height, ExtendedColorType::Rgba8)
        .unwrap();
    out
}

/// Signature, IHDR and the start of the first IDAT: the header, without any pixel data.
fn png_header(width: u32) -> Vec<u8> {
    let mut png = png_rgba(width, 1);
    png.truncate(8 + 25 + 8 + 2);
    png
}

#[test]
fn a_side_over_the_limit_is_refused_from_the_header_alone() {
    // With no pixel data, a decode would fail as unreadable: TooLarge proves that none ran.
    assert!(matches!(
        decode(&png_header(4096)),
        Err(ArtError::TooLarge {
            width: 4096,
            height: 1
        })
    ));
    assert!(matches!(
        decode(&png_header(64)),
        Err(ArtError::Unreadable(_))
    ));
    assert!(matches!(
        decode(&jpeg(8, MAX_SOURCE_SIDE + 1)),
        Err(ArtError::TooLarge {
            width: 8,
            height: 2049
        })
    ));
    assert!(prepare(&png_header(4096), SIDES).is_none());
}

#[test]
fn a_side_at_the_limit_decodes() {
    let img = decode(&jpeg(MAX_SOURCE_SIDE, 8)).unwrap();
    assert_eq!((img.width, img.height), (MAX_SOURCE_SIDE, 8));
    assert_eq!(img.pixels.len(), MAX_SOURCE_SIDE as usize * 8 * 3);
}

#[test]
fn alpha_is_dropped_and_the_colours_kept() {
    let img = decode(&png_rgba(3, 2)).unwrap();
    let source = noise(3 * 2 * 4);
    let rgb: Vec<u8> = source.chunks(4).flat_map(|px| px[..3].to_vec()).collect();
    assert_eq!(img.pixels, rgb);
}

#[test]
fn a_cover_is_prepared_at_the_sides_asked() {
    let pixels = prepare(&jpeg(600, 500), SIDES).unwrap();
    assert_eq!(pixels.cover.size(), (450, 450).into());
    assert_eq!(pixels.card.size(), (180, 180).into());
    assert_eq!(pixels.backdrop.size(), (720, 720).into());
}

#[test]
fn truncated_or_foreign_bytes_show_the_missing_state() {
    let png = png_rgba(64, 64);
    let jpeg = jpeg(64, 64);
    for bytes in [
        &png[..png.len() / 2],
        &jpeg[..jpeg.len() / 2],
        &jpeg[..200],
        b"<html>not found</html>",
        b"",
    ] {
        assert!(prepare(bytes, SIDES).is_none(), "{} bytes", bytes.len());
    }
    assert!(matches!(
        decode(&jpeg[..jpeg.len() - 1]),
        Err(ArtError::Truncated)
    ));
}

#[test]
fn zero_padding_after_the_jpeg_end_is_accepted() {
    let mut padded = jpeg(16, 16);
    padded.extend([0; 5]);
    assert_eq!(decode(&padded).unwrap().width, 16);
}

#[test]
fn other_bytes_after_the_jpeg_end_count_as_cut() {
    let mut trailing = jpeg(16, 16);
    trailing.extend([0, 0x12, 0]);
    assert!(matches!(decode(&trailing), Err(ArtError::Truncated)));
}

/// A JPEG reduced to its markers: a comment, the frame header, a scan header and the end.
fn header(marker: u8, side: u16, sampling: &[(u8, u8)]) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xfe, 0, 4, b'h', b'i'];
    let length = 8 + 3 * sampling.len() as u16;
    bytes.extend([0xff, marker]);
    bytes.extend(length.to_be_bytes());
    bytes.push(8);
    bytes.extend(side.to_be_bytes());
    bytes.extend(side.to_be_bytes());
    bytes.push(sampling.len() as u8);
    for (id, (h, v)) in (1..).zip(sampling) {
        bytes.extend([id, h << 4 | v, 0]);
    }
    bytes.extend([0xff, 0xda, 0, 2, 0xff, 0xd9]);
    bytes
}

const PROGRESSIVE: u8 = 0xc2;
const BASELINE: u8 = 0xc0;
const FULL: [(u8, u8); 3] = [(1, 1); 3];
const CMYK: [(u8, u8); 4] = [(1, 1); 4];
const HALF: [(u8, u8); 3] = [(2, 2), (1, 1), (1, 1)];

fn refused(marker: u8, side: u16, sampling: &[(u8, u8)]) -> bool {
    match check_jpeg(&header(marker, side, sampling)) {
        Ok(()) => false,
        Err(ArtError::TooCostly { width, .. }) => width == u32::from(side),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn a_progressive_jpeg_is_refused_past_the_side_its_coefficients_allow() {
    assert!(!refused(PROGRESSIVE, 1896, &FULL));
    assert!(refused(PROGRESSIVE, 1904, &FULL));
    assert!(!refused(PROGRESSIVE, 1712, &CMYK));
    assert!(refused(PROGRESSIVE, 1720, &CMYK));
    assert!(!refused(PROGRESSIVE, 2048, &HALF));
    assert!(!refused(PROGRESSIVE, 2048, &[(2, 2)]));
    assert!(!refused(BASELINE, 2048, &CMYK));
    for marker in [0xc6, 0xca, 0xce] {
        assert!(refused(marker, 2048, &FULL), "{marker:#x}");
    }
}

#[test]
fn the_cost_counts_the_padded_blocks_of_each_component() {
    let frame = |side, sampling: &[(u8, u8)]| Frame {
        progressive: true,
        width: side,
        height: side,
        sampling: sampling.to_vec(),
    };
    // 4 MCUs of 4 + 1 + 1 blocks, 128 bytes a block, and 3 output bytes per pixel.
    assert_eq!(
        progressive_cost(&frame(32, &HALF)),
        4 * 6 * 128 + 32 * 32 * 3
    );
    // 9 pixels pad to 2 blocks on a side; a zero factor counts as one.
    assert_eq!(
        progressive_cost(&frame(9, &[(1, 1), (0, 0)])),
        2 * 4 * 128 + 9 * 9 * 3
    );
    assert_eq!(progressive_cost(&frame(8, &[])), 8 * 8 * 3);
}

#[test]
fn the_frame_header_is_found_past_stray_bytes_and_restart_markers() {
    let mut bytes = vec![0xff, 0xd8, 0x00, 0xff, 0xff, 0xd0, 0xff, 0x01];
    bytes.extend(&header(PROGRESSIVE, 64, &HALF)[2..]);
    assert_eq!(
        jpeg_frame(&bytes),
        Some(Frame {
            progressive: true,
            width: 64,
            height: 64,
            sampling: HALF.to_vec(),
        })
    );
}

#[test]
fn a_jpeg_without_a_whole_frame_header_is_refused() {
    let scan_first = [0xff, 0xd8, 0xff, 0xda, 0, 2, 0xff, 0xd9];
    assert!(matches!(check_jpeg(&scan_first), Err(ArtError::NoFrame)));
    let full = header(BASELINE, 64, &FULL);
    for cut in [3, 5, 9, 14, 16] {
        assert_eq!(jpeg_frame(&full[..cut]), None, "{cut}");
    }
    let mut short = full.clone();
    short[11] = 5;
    assert_eq!(jpeg_frame(&short), None);
}

#[test]
fn a_progressive_cover_too_costly_to_decode_is_refused_from_its_header() {
    let bytes = include_bytes!("../../tests/fixtures/progressive-444-2048.jpg");
    assert!(matches!(
        decode(bytes),
        Err(ArtError::TooCostly {
            width: 2048,
            height: 2048,
            components: 3
        })
    ));
}

fn pixels(side: u32) -> CoverPixels {
    let buffer = || SharedPixelBuffer::new(side, side);
    CoverPixels {
        cover: buffer(),
        card: buffer(),
        backdrop: buffer(),
    }
}

fn images(key: &str) -> CoverImages {
    CoverImages {
        cover: CoverRef::Artwork(key.into()),
        size: 0,
        bytes: key.as_bytes().to_vec(),
    }
}

fn thread_name() -> String {
    std::thread::current().name().unwrap_or("").to_owned()
}

/// An art thread whose preparation reports what it got, then waits for `gate`; the cover it
/// returns is as wide as its key is long.
struct Fixture {
    thread: ArtThread,
    art: ArtHandle,
    started: Receiver<(String, CoverSides, String)>,
    gate: Sender<()>,
    delivered: Receiver<(String, Option<u32>)>,
}

fn fixture() -> Fixture {
    let (started_tx, started) = channel();
    let (gate, gate_rx) = channel::<()>();
    let (delivered_tx, delivered) = channel();
    let thread = ArtThread::spawn(
        Box::new(move |bytes, sides| {
            let key = String::from_utf8_lossy(bytes).into_owned();
            started_tx.send((key, sides, thread_name())).unwrap();
            gate_rx.recv().unwrap();
            Some(pixels(bytes.len() as u32))
        }),
        Box::new(move |cover| {
            let width = cover.map(|c| c.cover.width());
            delivered_tx.send((thread_name(), width)).unwrap();
        }),
    )
    .unwrap();
    Fixture {
        art: thread.handle(),
        thread,
        started,
        gate,
        delivered,
    }
}

impl Fixture {
    fn open(&self, n: usize) {
        for _ in 0..n {
            self.gate.send(()).unwrap();
        }
    }

    /// Stops the worker, then returns every preparation and delivery it made.
    fn finish(self) -> (Vec<String>, Vec<Option<u32>>) {
        self.open(8);
        drop(self.thread);
        let started = self.started.try_iter().map(|(key, ..)| key).collect();
        let delivered = self.delivered.try_iter().map(|(_, w)| w).collect();
        (started, delivered)
    }
}

#[test]
fn work_runs_on_the_art_thread_and_hands_over_pixels() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.request(images("abcd"));
    let (key, sides, thread) = f.started.recv().unwrap();
    assert_eq!(
        (key.as_str(), sides, thread.as_str()),
        ("abcd", SIDES, "melosik-art")
    );
    f.open(1);
    assert_eq!(f.delivered.recv().unwrap(), ("melosik-art".into(), Some(4)));
}

#[test]
fn a_cover_replaced_while_prepared_is_dropped_and_the_waiting_one_skipped() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.request(images("a"));
    assert_eq!(f.started.recv().unwrap().0, "a");
    f.art.request(images("bb"));
    f.art.request(images("ccc"));
    f.open(1);
    assert_eq!(f.started.recv().unwrap().0, "ccc");
    let (started, delivered) = f.finish();
    assert!(started.is_empty());
    assert_eq!(delivered, [Some(3)]);
}

#[test]
fn the_same_cover_again_is_prepared_once() {
    let f = fixture();
    f.open(8);
    f.art.resize(SIDES);
    f.art.request(images("a"));
    assert_eq!(f.delivered.recv().unwrap().1, Some(1));
    f.art.request(images("a"));
    let (started, delivered) = f.finish();
    assert_eq!(started, ["a"]);
    assert!(delivered.is_empty());
}

#[test]
fn nothing_is_prepared_before_the_sizes_are_known_and_a_new_size_prepares_again() {
    let f = fixture();
    f.open(8);
    f.art.request(images("a"));
    f.art.resize(SIDES);
    assert_eq!(f.started.recv().unwrap().1, SIDES);
    assert_eq!(f.delivered.recv().unwrap().1, Some(1));
    f.art.resize(SIDES);
    let larger = CoverSides {
        viewport: 1080,
        ..SIDES
    };
    f.art.resize(larger);
    assert_eq!(f.started.recv().unwrap().1, larger);
    assert_eq!(f.delivered.recv().unwrap().1, Some(1));
    let (started, delivered) = f.finish();
    assert!(started.is_empty());
    assert!(delivered.is_empty());
}

#[test]
fn a_size_without_a_cover_prepares_nothing() {
    let f = fixture();
    f.art.resize(SIDES);
    let (started, delivered) = f.finish();
    assert!(started.is_empty());
    assert!(delivered.is_empty());
}

#[test]
fn clearing_shows_the_missing_state_at_once_and_drops_a_cover_in_progress() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.clear();
    f.art.request(images("ab"));
    assert_eq!(f.started.recv().unwrap().0, "ab");
    f.art.clear();
    assert_eq!(f.delivered.recv().unwrap(), (thread_name(), None));
    f.art.clear();
    f.open(1);
    f.art.request(images("ab"));
    assert_eq!(f.started.recv().unwrap().0, "ab");
    f.open(1);
    assert_eq!(f.delivered.recv().unwrap().1, Some(2));
    let (_, delivered) = f.finish();
    assert!(delivered.is_empty());
}

#[test]
fn a_preparation_that_panics_shows_the_missing_state_and_the_thread_goes_on() {
    let (delivered_tx, delivered) = channel();
    let thread = ArtThread::spawn(
        Box::new(|bytes, _| {
            assert_ne!(bytes, b"boom", "decoder bug");
            Some(pixels(bytes.len() as u32))
        }),
        Box::new(move |cover| delivered_tx.send(cover.map(|c| c.cover.width())).unwrap()),
    )
    .unwrap();
    let art = thread.handle();
    art.resize(SIDES);
    art.request(images("boom"));
    assert_eq!(delivered.recv().unwrap(), None);
    art.request(images("ok"));
    assert_eq!(delivered.recv().unwrap(), Some(2));
}

#[test]
fn a_handle_works_from_another_thread_and_does_nothing_once_the_worker_is_gone() {
    let f = fixture();
    f.open(8);
    let art = f.art.clone();
    std::thread::spawn(move || {
        art.resize(SIDES);
        art.request(images("abc"));
    })
    .join()
    .unwrap();
    assert_eq!(f.delivered.recv().unwrap().1, Some(3));
    let art = f.art.clone();
    let (started, _) = f.finish();
    assert_eq!(started, ["abc"]);
    art.request(images("de"));
    art.resize(CoverSides {
        viewport: 1080,
        ..SIDES
    });
}
