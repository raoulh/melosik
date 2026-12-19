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
    art: ArtThread,
    started: Receiver<(String, CoverSides, String)>,
    gate: Sender<()>,
    delivered: Receiver<(String, Option<u32>)>,
}

fn fixture() -> Fixture {
    let (started_tx, started) = channel();
    let (gate, gate_rx) = channel::<()>();
    let (delivered_tx, delivered) = channel();
    let art = ArtThread::spawn(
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
        art,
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
        drop(self.art);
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
