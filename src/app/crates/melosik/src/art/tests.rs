use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use image::ExtendedColorType;
use image::ImageEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use melosik_core::{CoverImages, CoverRef};
use melosik_ui::{CoverPixels, CoverSides};
use slint::{Rgb8Pixel, SharedPixelBuffer};

use super::turn::tests::queued;
use super::*;

const SIDES: CoverSides = CoverSides {
    cover: 450,
    card: 180,
    tile: 240,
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
    // With no pixel data, a decode would fail as cut short: TooLarge proves that none ran.
    assert!(matches!(
        decode(&png_header(4096)),
        Err(ArtError::TooLarge {
            width: 4096,
            height: 1
        })
    ));
    assert!(matches!(
        decode(&png_header(64)),
        Err(ArtError::PngTruncated)
    ));
    assert!(matches!(
        decode(&jpeg(8, MAX_SOURCE_SIDE + 1)),
        Err(ArtError::TooLarge {
            width: 8,
            height: 2049
        })
    ));
    assert!(prepare(&png_header(4096), SIDES, Rank::Cover, &|| true).is_none());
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
fn a_png_whose_colour_profile_is_over_the_decoder_budget_decodes_without_it() {
    let mut png = Vec::new();
    let mut encoder = PngEncoder::new(&mut png);
    encoder
        .set_icc_profile(vec![0; (HEADER_ALLOC + MIB) as usize])
        .unwrap();
    encoder
        .write_image(&noise(8 * 8 * 4), 8, 8, ExtendedColorType::Rgba8)
        .unwrap();
    let img = decode(&png).unwrap();
    assert_eq!((img.width, img.height), (8, 8));
}

/// `png_rgba` with a chunk placed before its first IDAT.
fn with_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let crc = kind.iter().chain(data).fold(!0_u32, |mut crc, byte| {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
        crc
    });
    let mut png = png_rgba(8, 8);
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend(kind);
    chunk.extend(data);
    chunk.extend((!crc).to_be_bytes());
    png.splice(8 + 25..8 + 25, chunk);
    png
}

#[test]
fn a_png_whose_text_or_exif_is_over_the_decoder_budget_is_refused() {
    let text = |len: usize| {
        let mut data = b"Comment\0".to_vec();
        data.resize(len, b'a');
        data
    };
    for kind in [b"tEXt", b"eXIf"] {
        assert!(decode(&with_chunk(kind, &text(1000))).is_ok());
        assert!(
            matches!(
                decode(&with_chunk(kind, &text((HEADER_ALLOC + 1) as usize))),
                Err(ArtError::Unreadable(_))
            ),
            "{kind:?}"
        );
    }
}

#[test]
fn a_cover_is_prepared_at_the_sides_asked() {
    let pixels = prepare(&jpeg(600, 500), SIDES, Rank::Cover, &|| true).unwrap();
    assert_eq!(pixels.cover.size(), (450, 450).into());
    assert_eq!(pixels.card.size(), (180, 180).into());
    assert_eq!(pixels.tile.size(), (240, 240).into());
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
        assert!(
            prepare(bytes, SIDES, Rank::Cover, &|| true).is_none(),
            "{} bytes",
            bytes.len()
        );
    }
    assert!(matches!(
        decode(&jpeg[..jpeg.len() - 1]),
        Err(ArtError::Truncated)
    ));
}

#[test]
fn a_cached_cover_is_judged_from_its_header() {
    assert!(readable(&jpeg(64, 64)));
    assert!(readable(&png_rgba(64, 64)));
    let jpeg = jpeg(64, 64);
    assert!(!readable(&jpeg[..jpeg.len() - 1]));
    assert!(!readable(&png_header(4096)));
    assert!(!readable(b"<html>not found</html>"));
    assert!(!readable(b""));
}

#[test]
fn a_png_cut_after_a_valid_header_is_not_readable() {
    let png = png_rgba(64, 64);
    let iend = png.len() - 12;
    for cut in [8 + 25, iend - 1, iend, png.len() - 1] {
        assert!(!readable(&png[..cut]), "cut at {cut} of {}", png.len());
    }
    assert!(matches!(decode(&png[..iend]), Err(ArtError::PngTruncated)));
    let mut padded = png.clone();
    padded.extend([0; 16]);
    assert!(readable(&padded));
    // A chunk length near u32::MAX must not wrap the walk past the end.
    let mut huge = png[..8 + 25].to_vec();
    huge.extend(u32::MAX.to_be_bytes());
    huge.extend(b"IDAT");
    assert!(!readable(&huge));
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
    scanned(marker, side, sampling, sampling.len() as u8)
}

/// A frame header and a first scan header that carries the first `scanned` components.
fn scanned(marker: u8, side: u16, sampling: &[(u8, u8)], scanned: u8) -> Vec<u8> {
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
    bytes.extend([0xff, 0xda, 0, 6 + 2 * scanned, scanned]);
    for id in 1..=scanned {
        bytes.extend([id, 0]);
    }
    bytes.extend([0, 63, 0, 0xff, 0xd9]);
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
    assert!(!refused(0xc1, 2048, &CMYK));
}

#[test]
fn a_frame_the_decoder_cannot_decode_is_refused() {
    for marker in [0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf] {
        assert!(
            matches!(
                check_jpeg(&header(marker, 16, &FULL)),
                Err(ArtError::Unsupported(m)) if m == marker
            ),
            "{marker:#x}"
        );
    }
}

/// `header` with `segment` placed before the frame.
fn behind(segment: &[u8], marker: u8, side: u16, sampling: &[(u8, u8)]) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8];
    bytes.extend(segment);
    bytes.extend(&header(marker, side, sampling)[2..]);
    bytes
}

/// A baseline 16×16 frame header.
const SMALL_FRAME: [u8; 13] = [0xff, 0xc0, 0, 11, 8, 0, 16, 0, 16, 1, 1, 0x11, 0];

#[test]
fn a_segment_before_the_frame_cannot_hide_it_from_the_cost_check() {
    // The decoder reads a length after a restart or TEM marker in the headers, and skips the
    // small frame header inside: the frame it decodes is the costly one.
    for marker in [0xd0, 0xd7, 0x01] {
        let mut segment = vec![0xff, marker, 0, 15];
        segment.extend(SMALL_FRAME);
        let bytes = behind(&segment, PROGRESSIVE, 2048, &CMYK);
        assert!(
            matches!(
                check_jpeg(&bytes),
                Err(ArtError::TooCostly { width: 2048, .. })
            ),
            "{marker:#x}"
        );
    }
    // A lossless frame before it, which the decoder would skip, is refused outright.
    let mut lossless = SMALL_FRAME;
    lossless[1] = 0xc3;
    let bytes = behind(&lossless, PROGRESSIVE, 2048, &CMYK);
    assert!(matches!(
        check_jpeg(&bytes),
        Err(ArtError::Unsupported(0xc3))
    ));
}

#[test]
fn the_cost_counts_the_padded_blocks_of_each_component() {
    let frame = |side, sampling: &[(u8, u8)]| Frame {
        progressive: true,
        partial_first_scan: false,
        width: side,
        height: side,
        sampling: sampling.to_vec(),
        copied: 0,
    };
    // 4 MCUs of 4 + 1 + 1 blocks, 128 bytes a block, and 3 output bytes per pixel.
    assert_eq!(
        coefficient_cost(&frame(32, &HALF)),
        4 * 6 * 128 + 32 * 32 * 3
    );
    // 9 pixels pad to 2 blocks on a side; a zero factor counts as one.
    assert_eq!(
        coefficient_cost(&frame(9, &[(1, 1), (0, 0)])),
        2 * 4 * 128 + 9 * 9 * 3
    );
    assert_eq!(coefficient_cost(&frame(8, &[])), 8 * 8 * 3);
}

#[test]
fn the_frame_header_is_found_past_stray_bytes_and_fill_bytes() {
    let found = |bytes: &[u8]| jpeg_frame(bytes).unwrap();
    let frame = Frame {
        progressive: true,
        partial_first_scan: false,
        width: 64,
        height: 64,
        sampling: HALF.to_vec(),
        copied: 0,
    };
    assert_eq!(
        found(&behind(&[0x00, 0x12, 0xff, 0xff], PROGRESSIVE, 64, &HALF)),
        frame
    );
    // 0x00 after 0xFF is a stuffed byte, not a marker: the bytes after it are stray.
    let mut stuffed = vec![0xff, 0x00];
    stuffed.extend(&SMALL_FRAME[1..]);
    assert_eq!(found(&behind(&stuffed, PROGRESSIVE, 64, &HALF)), frame);
    // A segment ending in 0xFF does not make a marker of the byte after it.
    let mut tail = vec![0xff, 0xfe, 0, 3, 0xff];
    tail.extend(&SMALL_FRAME[1..]);
    assert_eq!(found(&behind(&tail, PROGRESSIVE, 64, &HALF)), frame);
}

#[test]
fn a_jpeg_without_a_whole_frame_header_is_refused() {
    let no_frame = |bytes: &[u8]| matches!(jpeg_frame(bytes), Err(ArtError::NoFrame));
    let scan_first = [0xff, 0xd8, 0xff, 0xda, 0, 2, 0xff, 0xd9];
    assert!(matches!(check_jpeg(&scan_first), Err(ArtError::NoFrame)));
    for marker in [0xcc, 0xd9, 0xdc] {
        assert!(no_frame(&behind(
            &[0xff, marker, 0, 2],
            BASELINE,
            64,
            &FULL
        )));
    }
    let full = header(BASELINE, 64, &FULL);
    for cut in [3, 5, 9, 14, 16, 31] {
        assert!(no_frame(&full[..cut]), "{cut}");
    }
    let mut empty_scan = full[..27].to_vec();
    empty_scan.extend([0xff, 0xda, 0, 2, 0xff, 0xd9]);
    assert!(no_frame(&empty_scan));
    let mut short = full.clone();
    short[11] = 5;
    assert!(no_frame(&short));
    short[11] = 1;
    assert!(no_frame(&short));
}

#[test]
fn metadata_counts_in_the_cost_as_many_times_as_the_decoder_holds_it() {
    // 1896² 4:4:4 progressive sits 152 512 bytes under the budget.
    let padded = |marker: u8, size: usize| {
        let mut segments = Vec::new();
        for chunk in vec![0; size].chunks(60_000) {
            segments.extend([0xff, marker]);
            segments.extend((chunk.len() as u16 + 2).to_be_bytes());
            segments.extend(chunk);
        }
        match check_jpeg(&behind(&segments, PROGRESSIVE, 1896, &FULL)) {
            Ok(()) => true,
            Err(ArtError::TooCostly { .. }) => false,
            Err(e) => panic!("{e}"),
        }
    };
    // A comment is only in the input, an ICC profile is copied once more, XMP twice.
    for (marker, kept, refused) in [
        (0xfe, 150_000, 154_000),
        (0xe2, 75_000, 77_000),
        (0xe1, 50_000, 51_500),
    ] {
        assert!(padded(marker, kept), "{marker:#x}");
        assert!(!padded(marker, refused), "{marker:#x}");
    }
}

#[test]
fn a_usual_cover_is_never_refused() {
    let segments = |marker: u8, size: usize| {
        let mut segments = Vec::new();
        for chunk in vec![0; size].chunks(65_000) {
            segments.extend([0xff, marker]);
            segments.extend((chunk.len() as u16 + 2).to_be_bytes());
            segments.extend(chunk);
        }
        segments
    };
    let weight = 3 << 20;
    for (marker, sampling) in [
        (BASELINE, &FULL[..]),
        (BASELINE, &CMYK),
        (BASELINE, &HALF),
        (PROGRESSIVE, &HALF),
    ] {
        let mut in_pixels = header(marker, 2048, sampling);
        in_pixels.truncate(in_pixels.len() - 2);
        in_pixels.resize(weight, 0);
        in_pixels.extend([0xff, 0xd9]);
        check_jpeg(&in_pixels).unwrap();
        check_jpeg(&behind(&segments(0xe2, weight), marker, 2048, sampling)).unwrap();
    }
    // Extended XMP is held twice more: a progressive cover has room for 2 MiB of it.
    for (marker, sampling, xmp) in [
        (BASELINE, &FULL[..], weight),
        (BASELINE, &CMYK, weight),
        (PROGRESSIVE, &HALF, 2 << 20),
    ] {
        check_jpeg(&behind(&segments(0xe1, xmp), marker, 2048, sampling)).unwrap();
    }
}

#[test]
fn many_small_segments_cost_more_than_their_bytes() {
    // The decoder keeps a record for each: 1 MiB of them holds several MiB.
    let segments = |count: usize| [0xff, 0xe2, 0, 2].repeat(count);
    let checked = |count| check_jpeg(&behind(&segments(count), BASELINE, 2048, &FULL));
    assert!(checked(140_000).is_ok());
    assert!(matches!(checked(155_000), Err(ArtError::TooCostly { .. })));
}

#[test]
fn segments_between_scans_count_in_the_cost() {
    let after_the_scan = |count: usize| {
        let mut bytes = header(PROGRESSIVE, 1896, &FULL);
        bytes.truncate(bytes.len() - 2);
        bytes.extend([0xff, 0xe2, 0, 2].repeat(count));
        bytes.extend([0xff, 0xd9]);
        check_jpeg(&bytes)
    };
    assert!(after_the_scan(1_100).is_ok());
    assert!(matches!(
        after_the_scan(1_150),
        Err(ArtError::TooCostly { .. })
    ));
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

#[test]
fn a_baseline_jpeg_whose_first_scan_lacks_a_component_is_costed_as_progressive() {
    let partial = |side, sampling: &[(u8, u8)]| check_jpeg(&scanned(BASELINE, side, sampling, 1));
    assert!(matches!(
        partial(2048, &CMYK),
        Err(ArtError::TooCostly { width: 2048, .. })
    ));
    assert!(matches!(
        partial(1904, &FULL),
        Err(ArtError::TooCostly { width: 1904, .. })
    ));
    assert!(partial(1896, &FULL).is_ok());
    assert!(partial(2048, &HALF).is_ok());
    assert!(check_jpeg(&header(BASELINE, 2048, &CMYK)).is_ok());
    assert!(
        jpeg_frame(&scanned(BASELINE, 64, &HALF, 2))
            .unwrap()
            .partial_first_scan
    );
    assert!(
        !jpeg_frame(&header(BASELINE, 64, &HALF))
            .unwrap()
            .partial_first_scan
    );
}

#[test]
fn a_second_frame_header_is_refused() {
    let bytes = behind(&SMALL_FRAME, PROGRESSIVE, 2048, &CMYK);
    assert!(matches!(jpeg_frame(&bytes), Err(ArtError::NoFrame)));
    assert_eq!(decoder_frame(&bytes), None);
}

#[test]
fn an_app0_segment_of_length_6_is_refused() {
    // Read by the decoder, which runs a byte past its end: into the comment, where it finds a
    // costly frame, then an APP15 that skips the small frame this walk would find.
    let costly = header(PROGRESSIVE, 2048, &CMYK)[8..30].to_vec();
    let mut comment = vec![0xff, 0xfe, 0, 30];
    comment.extend(&costly);
    comment.extend([0xff, 0xef, 0, 17, 0, 0]);
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0, 0, 6, b'J', b'F', b'I', b'F'];
    bytes.extend(comment);
    bytes.extend(SMALL_FRAME);
    bytes.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0xff, 0xd9]);
    assert_eq!(decoder_frame(&bytes), Some((2048, 2048, 4, true, (1, 1))));
    assert!(matches!(check_jpeg(&bytes), Err(ArtError::NoFrame)));
    // Without the offset, both walks skip the comment.
    bytes[5] = 5;
    bytes.remove(9);
    assert!(check_jpeg(&bytes).is_ok());
    assert_eq!(jpeg_frame(&bytes).unwrap().width, 16);
}

#[test]
fn headers_the_decoder_reads_otherwise_are_refused() {
    // One component announced, three described: the decoder wants the exact length.
    let mut longer = header(BASELINE, 16, &FULL);
    longer[17] = 1;
    longer.truncate(longer.len() - 16);
    longer.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0xff, 0xd9]);
    assert!(jpeg_frame(&longer).is_ok());
    assert!(matches!(check_jpeg(&longer), Err(ArtError::Mismatch)));
    // A scan of no component.
    let empty_scan = scanned(BASELINE, 16, &FULL, 0);
    assert!(matches!(check_jpeg(&empty_scan), Err(ArtError::Mismatch)));
}

#[test]
fn the_decoder_reads_the_frame_this_walk_finds() {
    let mut files: Vec<Vec<u8>> = vec![
        include_bytes!("../../tests/fixtures/progressive-420-2048.jpg").to_vec(),
        include_bytes!("../../tests/fixtures/progressive-444-1896.jpg").to_vec(),
        include_bytes!("../../tests/fixtures/progressive-444-2048.jpg").to_vec(),
        include_bytes!("../../tests/fixtures/progressive-cmyk-1712.jpg").to_vec(),
        jpeg(16, 16),
        jpeg(33, 17),
        header(PROGRESSIVE, 64, &HALF),
        header(BASELINE, 2048, &CMYK),
        header(0xc1, 100, &FULL),
        header(PROGRESSIVE, 64, &[(2, 2)]),
        header(BASELINE, 64, &[(2, 1), (1, 1), (1, 1)]),
        header(BASELINE, 64, &[(1, 2), (1, 1), (1, 1)]),
        header(BASELINE, 64, &[(4, 2), (1, 1), (2, 1)]),
        scanned(BASELINE, 2048, &CMYK, 1),
        behind(&[0x00, 0x12, 0xff, 0xff], PROGRESSIVE, 64, &HALF),
    ];
    for marker in [0xd0, 0xd7, 0x01] {
        let mut segment = vec![0xff, marker, 0, 15];
        segment.extend(SMALL_FRAME);
        files.push(behind(&segment, PROGRESSIVE, 2048, &CMYK));
    }
    let mut stuffed = vec![0xff, 0x00];
    stuffed.extend(&SMALL_FRAME[1..]);
    files.push(behind(&stuffed, PROGRESSIVE, 64, &HALF));
    let mut tail = vec![0xff, 0xfe, 0, 3, 0xff];
    tail.extend(&SMALL_FRAME[1..]);
    files.push(behind(&tail, PROGRESSIVE, 64, &HALF));
    for (i, bytes) in files.iter().enumerate() {
        let frame = jpeg_frame(bytes).unwrap();
        assert_eq!(decoder_frame(bytes), Some(frame.summary()), "{i}");
    }
}

fn pixels(side: u32) -> CoverPixels {
    let buffer = || SharedPixelBuffer::new(side, side);
    CoverPixels {
        cover: buffer(),
        card: buffer(),
        tile: buffer(),
        backdrop: buffer(),
        blend: None,
        of: None,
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

/// A missing message fails the test instead of hanging it, even on a loaded runner.
const WAIT: Duration = Duration::from_secs(10);

/// Set in the child that runs a single test.
const ALONE: &str = "MELOSIK_ART_TEST_ALONE";

fn run_alone(name: &str) {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env(ALONE, "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}{errors}");
    assert!(text.contains("1 passed"), "{name} did not run: {text}");
}

/// An art thread whose preparation reports what it got, then waits for `gate`; the cover it
/// returns is as wide as its key is long.
struct Fixture {
    // Before `thread`: a failing test drops it first, so a worker held at the gate lets go and
    // the thread can be joined.
    gate: Sender<()>,
    thread: ArtThread,
    art: ArtHandle,
    started: Receiver<(String, CoverSides, String)>,
    delivered: Receiver<(String, Option<u32>)>,
}

fn fixture() -> Fixture {
    let (started_tx, started) = channel();
    let (gate, gate_rx) = channel::<()>();
    let (delivered_tx, delivered) = channel();
    let thread = ArtThread::spawn(
        Box::new(move |bytes, sides, _, _| {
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

    /// Stops the worker, then returns every preparation and delivery it made. Call it with the
    /// worker idle: a preparation still running races the stop.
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
    let (key, sides, thread) = f.started.recv_timeout(WAIT).unwrap();
    assert_eq!(
        (key.as_str(), sides, thread.as_str()),
        ("abcd", SIDES, "melosik-art")
    );
    f.open(1);
    assert_eq!(
        f.delivered.recv_timeout(WAIT).unwrap(),
        ("melosik-art".into(), Some(4))
    );
}

#[test]
fn a_cover_replaced_while_prepared_is_dropped_and_the_waiting_one_skipped() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.request(images("a"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "a");
    f.art.request(images("bb"));
    f.art.request(images("ccc"));
    f.open(1);
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "ccc");
    f.open(1);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(3));
    let (started, delivered) = f.finish();
    assert!(started.is_empty());
    assert!(delivered.is_empty());
}

#[test]
fn the_same_cover_asked_while_it_is_prepared_is_prepared_once() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.request(images("a"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "a");
    f.art.request(images("a"));
    f.open(8);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(1));
    let (started, delivered) = f.finish();
    assert!(started.is_empty());
    assert!(delivered.is_empty());
}

#[test]
fn a_cover_asked_again_after_its_delivery_is_delivered_again() {
    let f = fixture();
    f.open(8);
    f.art.resize(SIDES);
    for _ in 0..2 {
        f.art.request(images("a"));
        assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(1));
    }
    let (_, delivered) = f.finish();
    assert!(delivered.is_empty());
}

#[test]
fn nothing_is_prepared_before_the_sizes_are_known_and_a_new_size_prepares_again() {
    let f = fixture();
    f.open(8);
    f.art.request(images("a"));
    f.art.resize(SIDES);
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().1, SIDES);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(1));
    f.art.resize(SIDES);
    let larger = CoverSides {
        viewport: 1080,
        ..SIDES
    };
    f.art.resize(larger);
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().1, larger);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(1));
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
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "ab");
    f.art.clear();
    assert_eq!(
        f.delivered.recv_timeout(WAIT).unwrap(),
        (thread_name(), None)
    );
    f.art.clear();
    f.open(1);
    f.art.request(images("ab"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "ab");
    f.open(1);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(2));
    let (_, delivered) = f.finish();
    assert!(delivered.is_empty());
}

/// An art thread whose backgrounds are of one gray, the first byte of the file, and as wide as
/// the file is long; `!` has no cover. What it hands over is received.
fn grays() -> (ArtThread, Receiver<Option<CoverPixels>>) {
    let (delivered_tx, delivered) = channel();
    let thread = ArtThread::spawn(
        Box::new(|bytes, _, _, _| {
            let gray = *bytes.first().filter(|gray| **gray != b'!')?;
            let mut covers = pixels(bytes.len() as u32);
            covers
                .backdrop
                .make_mut_slice()
                .fill(Rgb8Pixel::new(gray, gray, gray));
            Some(covers)
        }),
        Box::new(move |cover| delivered_tx.send(cover).unwrap()),
    )
    .unwrap();
    thread.handle().resize(SIDES);
    (thread, delivered)
}

fn at(covers: &CoverPixels) -> *const u8 {
    covers.backdrop.as_bytes().as_ptr()
}

/// The background `covers` was mixed from.
fn from(covers: &CoverPixels) -> Option<*const u8> {
    let blend = covers.blend.as_ref().unwrap();
    blend.from.as_ref().map(|b| b.as_bytes().as_ptr())
}

/// The window fades from what it shows: the background handed over last, or none after a cover
/// that could not be shown.
#[test]
fn a_background_is_mixed_from_the_one_handed_over_before_it() {
    let (thread, delivered) = grays();
    let art = thread.handle();
    let show = |key: &str| {
        art.request(images(key));
        delivered.recv_timeout(WAIT).unwrap()
    };

    let mut first = show("a").unwrap();
    assert_eq!(from(&first), None);
    first.blend = None;
    let mut second = show("d").unwrap();
    assert_eq!(from(&second), Some(at(&first)));
    let half = second.blend.as_ref().unwrap().half.as_slice()[0];
    assert_eq!(half.r, b'c');
    second.blend = None;
    // Another cover with the same picture, as the tracks of an album have.
    art.request(CoverImages {
        cover: CoverRef::Artwork("same picture".into()),
        ..images("d")
    });
    let same = delivered.recv_timeout(WAIT).unwrap().unwrap();
    assert!(same.blend.is_none());
    assert_eq!(at(&same), at(&second));
    // The window was resized: nothing to mix pixel by pixel.
    assert!(show("aa").unwrap().blend.is_none());
    assert!(show("!").is_none());
    assert_eq!(from(&show("a").unwrap()), None);
    art.clear();
    assert!(delivered.recv_timeout(WAIT).unwrap().is_none());
    assert_eq!(from(&show("d").unwrap()), None);
}

#[test]
fn a_preparation_that_panics_shows_the_missing_state_and_the_thread_goes_on() {
    let (delivered_tx, delivered) = channel();
    let thread = ArtThread::spawn(
        Box::new(|bytes, _, _, _| {
            assert_ne!(bytes, b"boom", "decoder bug");
            Some(pixels(bytes.len() as u32))
        }),
        Box::new(move |cover| delivered_tx.send(cover.map(|c| c.cover.width())).unwrap()),
    )
    .unwrap();
    let art = thread.handle();
    art.resize(SIDES);
    art.request(images("boom"));
    assert_eq!(delivered.recv_timeout(WAIT).unwrap(), None);
    art.request(images("ok"));
    assert_eq!(delivered.recv_timeout(WAIT).unwrap(), Some(2));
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
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(3));
    let art = f.art.clone();
    let (started, _) = f.finish();
    assert_eq!(started, ["abc"]);
    assert!(art.shared.lock().current.is_none());
    art.request(images("de"));
    art.ahead(images("de"));
    assert!(art.shared.lock().ahead.is_none());
    art.resize(CoverSides {
        viewport: 1080,
        ..SIDES
    });
    assert!(art.shared.lock().current.is_none());
}

/// Mixing during a fade would keep two mixed backgrounds, each as large as the window.
#[test]
fn a_background_is_not_mixed_while_the_window_keeps_the_last_mixed_one() {
    let (thread, delivered) = grays();
    let art = thread.handle();
    let show = |key: &str| {
        art.request(images(key));
        delivered.recv_timeout(WAIT).unwrap().unwrap()
    };
    let first = show("a");
    let second = show("b");
    assert!(first.blend.is_some() && second.blend.is_none());
    drop(first);
    assert_eq!(from(&show("c")), Some(at(&second)));
}

/// Returns once the next cover is prepared, or given up.
fn settled(art: &ArtHandle) {
    let deadline = std::time::Instant::now() + WAIT;
    let busy = || {
        let slot = art.shared.lock();
        slot.preparing_ahead || slot.ahead.as_ref().is_some_and(|a| a.ready.is_none())
    };
    while busy() {
        assert!(std::time::Instant::now() < deadline, "never prepared");
        std::thread::yield_now();
    }
}

#[test]
fn the_next_cover_is_prepared_after_the_current_one_and_shown_without_a_preparation() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.request(images("a"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "a");
    f.open(1);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(1));
    f.art.ahead(images("bb"));
    // Asked again: still prepared once.
    f.art.ahead(images("bb"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "bb");
    f.art.ahead(images("bb"));
    f.open(1);
    settled(&f.art);
    f.art.ahead(images("bb"));
    assert!(f.delivered.try_recv().is_err());
    f.art.request(images("bb"));
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(2));
    assert!(f.art.shared.lock().ahead.is_none());
    let (started, delivered) = f.finish();
    assert!(started.is_empty(), "{started:?}");
    assert!(delivered.is_empty());
}

#[test]
fn a_next_cover_whose_track_starts_while_it_is_prepared_is_prepared_once() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.ahead(images("bb"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "bb");
    f.art.request(images("bb"));
    f.open(1);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(2));
    let (started, delivered) = f.finish();
    assert!(started.is_empty(), "{started:?}");
    assert!(delivered.is_empty());
}

/// Each file may hold 8 MiB: the one shown and one more at most.
#[test]
fn a_next_cover_is_refused_while_another_one_is_prepared() {
    let f = fixture();
    let kept = || f.art.shared.lock().ahead.as_ref().map(|a| a.cover.clone());
    // Before the first layout nothing starts: the file asked for as the current one is enough.
    f.art.ahead(images("bb"));
    assert_eq!(kept(), Some(CoverRef::Artwork("bb".into())));
    f.art.request(images("bb"));
    assert_eq!(kept(), None);
    f.art.ahead(images("ccc"));
    assert_eq!(kept(), None);
    f.art.resize(SIDES);
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "bb");
    f.art.ahead(images("ccc"));
    assert_eq!(kept(), None);
    f.open(1);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(2));
    f.art.ahead(images("ccc"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "ccc");
    f.art.ahead(images("dddd"));
    assert_eq!(kept(), Some(CoverRef::Artwork("ccc".into())));
    f.open(1);
    settled(&f.art);
    f.art.ahead(images("dddd"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "dddd");
    f.open(1);
    settled(&f.art);
    let (started, delivered) = f.finish();
    assert!(started.is_empty(), "{started:?}");
    assert!(delivered.is_empty());
}

#[test]
fn a_next_cover_that_is_not_the_one_asked_is_dropped() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.ahead(images("bb"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "bb");
    f.open(1);
    settled(&f.art);
    for (asked, width) in [("ccc", 3), ("bb", 2)] {
        f.art.request(images(asked));
        assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, asked);
        f.open(1);
        assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(width));
    }
    // Still being prepared when another one is asked.
    f.art.ahead(images("dddd"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "dddd");
    f.art.request(images("a"));
    f.open(1);
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "a");
    f.open(1);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(1));
    assert!(f.art.shared.lock().ahead.is_none());
    let (started, delivered) = f.finish();
    assert!(started.is_empty(), "{started:?}");
    assert!(delivered.is_empty());
}

#[test]
fn a_new_size_or_no_cover_at_all_drops_the_next_cover() {
    let larger = CoverSides {
        viewport: 1080,
        ..SIDES
    };
    for ready in [true, false] {
        for forget in [
            &(|art: &ArtHandle| art.resize(larger)) as &dyn Fn(&ArtHandle),
            &|art: &ArtHandle| {
                art.clear();
            },
        ] {
            let f = fixture();
            f.art.resize(SIDES);
            f.art.ahead(images("bb"));
            assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "bb");
            if ready {
                f.open(1);
                settled(&f.art);
            }
            forget(&f.art);
            assert!(f.art.shared.lock().ahead.is_none());
            f.art.request(images("bb"));
            f.open(8);
            assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "bb");
            assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(2));
            let (_, delivered) = f.finish();
            assert!(delivered.is_empty());
        }
    }
}

#[test]
fn a_next_cover_asked_again_at_a_new_size_is_not_the_one_prepared_at_the_old_one() {
    let larger = CoverSides {
        viewport: 1080,
        ..SIDES
    };
    let f = fixture();
    f.art.resize(SIDES);
    f.art.ahead(images("bb"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().1, SIDES);
    f.art.resize(larger);
    f.open(1);
    settled(&f.art);
    assert!(f.art.shared.lock().ahead.is_none());
    f.art.ahead(images("bb"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().1, larger);
    f.open(1);
    settled(&f.art);
    f.art.request(images("bb"));
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(2));
    let (started, delivered) = f.finish();
    assert!(started.is_empty(), "{started:?}");
    assert!(delivered.is_empty());
}

/// The turn may come long after the track of the next cover was skipped: its preparation would
/// only delay the cover shown.
#[test]
fn a_next_cover_given_up_while_it_waits_for_its_turn_is_not_prepared() {
    for given_up in [true, false] {
        let turn = Arc::new(Turn::new());
        let (started_tx, started) = channel();
        let (delivered_tx, delivered) = channel();
        let thread = ArtThread::spawn(
            Box::new({
                let turn = turn.clone();
                move |bytes, _, rank, wanted| {
                    let _turn = turn.take(rank);
                    wanted().then(|| {
                        started_tx.send(rank).unwrap();
                        pixels(bytes.len() as u32)
                    })
                }
            }),
            Box::new(move |cover| delivered_tx.send(cover.map(|c| c.cover.width())).unwrap()),
        )
        .unwrap();
        let art = thread.handle();
        art.resize(SIDES);
        let thumbnail = turn.take(Rank::Thumbnail);
        art.ahead(images("bb"));
        queued(&turn, Rank::Ahead, 1);
        art.request(images(if given_up { "ccc" } else { "bb" }));
        drop(thumbnail);
        let width = if given_up { 3 } else { 2 };
        assert_eq!(delivered.recv_timeout(WAIT).unwrap(), Some(width));
        let want = if given_up { Rank::Cover } else { Rank::Ahead };
        assert_eq!(started.try_iter().collect::<Vec<_>>(), [want]);
    }
}

#[test]
fn a_next_cover_that_waits_for_its_turn_is_not_prepared_once_the_worker_stops() {
    let turn = Arc::new(Turn::new());
    let (started_tx, started) = channel();
    let thread = ArtThread::spawn(
        Box::new({
            let turn = turn.clone();
            move |_, _, rank, wanted| {
                let _turn = turn.take(rank);
                started_tx.send(wanted()).unwrap();
                None
            }
        }),
        Box::new(|_| {}),
    )
    .unwrap();
    let art = thread.handle();
    art.resize(SIDES);
    let thumbnail = turn.take(Rank::Thumbnail);
    art.ahead(images("bb"));
    queued(&turn, Rank::Ahead, 1);
    let stopping = std::thread::spawn(move || drop(thread));
    while !art.shared.lock().closed {
        std::thread::yield_now();
    }
    drop(thumbnail);
    stopping.join().unwrap();
    assert_eq!(started.try_iter().collect::<Vec<_>>(), [false]);
}

#[test]
fn a_cover_asked_behind_a_next_one_takes_it_along_before_the_thumbnails() {
    // A request made by any test while its next cover is prepared hurries the shared turn, and
    // ours would then never wait as the next one: this needs a process of its own.
    if std::env::var_os(ALONE).is_none() {
        run_alone(
            "art::tests::a_cover_asked_behind_a_next_one_takes_it_along_before_the_thumbnails",
        );
        return;
    }
    let (delivered_tx, delivered) = channel();
    let thread = ArtThread::spawn(
        Box::new(prepare),
        Box::new(move |cover| delivered_tx.send(cover.is_some()).unwrap()),
    )
    .unwrap();
    let art = thread.handle();
    art.resize(SIDES);
    let thumbnail = TURN.take(Rank::Thumbnail);
    art.ahead(images("bb"));
    queued(&TURN, Rank::Ahead, 1);
    art.request(images("ccc"));
    queued(&TURN, Rank::Cover, 1);
    drop(thumbnail);
    assert!(!delivered.recv_timeout(WAIT).unwrap());
}

#[test]
fn a_cover_no_longer_wanted_when_its_turn_comes_is_not_decoded() {
    let file = jpeg(40, 40);
    let asked = std::cell::Cell::new(false);
    let given_up = || {
        asked.set(TURN.taken());
        false
    };
    assert!(prepare(&file, SIDES, Rank::Ahead, &given_up).is_none());
    assert!(asked.get());
    assert!(prepare(&file, SIDES, Rank::Ahead, &|| true).is_some());
}

/// A failure, a panic included, shows nothing: the cover is tried again as the current one.
#[test]
fn a_next_cover_that_fails_is_prepared_again_when_its_track_starts() {
    let (started_tx, started) = channel();
    let (delivered_tx, delivered) = channel();
    let thread = ArtThread::spawn(
        Box::new(move |bytes, _, rank, _| {
            started_tx.send(rank).unwrap();
            assert!(bytes != b"boom" || rank == Rank::Cover, "decoder bug");
            (rank == Rank::Cover).then(|| pixels(bytes.len() as u32))
        }),
        Box::new(move |cover| delivered_tx.send(cover.map(|c| c.cover.width())).unwrap()),
    )
    .unwrap();
    let art = thread.handle();
    art.resize(SIDES);
    for (key, width) in [("bad", 3), ("boom", 4)] {
        art.ahead(images(key));
        assert_eq!(started.recv_timeout(WAIT).unwrap(), Rank::Ahead);
        settled(&art);
        assert!(art.shared.lock().ahead.is_none());
        art.request(images(key));
        assert_eq!(started.recv_timeout(WAIT).unwrap(), Rank::Cover);
        assert_eq!(delivered.recv_timeout(WAIT).unwrap(), Some(width));
    }
}

#[test]
fn a_cover_in_progress_when_the_worker_stops_is_not_delivered() {
    let f = fixture();
    f.art.resize(SIDES);
    f.art.request(images("ab"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "ab");
    let art = f.art.clone();
    let stopping = std::thread::spawn(move || drop(f.thread));
    while !art.shared.lock().closed {
        std::thread::yield_now();
    }
    f.gate.send(()).unwrap();
    stopping.join().unwrap();
    assert!(f.delivered.try_recv().is_err());
}

#[test]
fn the_cover_side_asked_follows_the_layout_and_stops_with_the_thread() {
    let f = fixture();
    let art = f.art.clone();
    assert_eq!(art.cover_side(), Some(FIRST_COVER_SIDE));
    art.resize(SIDES);
    assert_eq!(art.cover_side(), Some(SIDES.cover));
    f.finish();
    assert_eq!(art.cover_side(), None);
}

#[test]
fn a_change_of_the_cover_side_is_signalled_and_other_sizes_are_not() {
    let f = fixture();
    let mut changes = f.art.side_changes();
    f.art.resize(CoverSides {
        cover: FIRST_COVER_SIDE,
        ..SIDES
    });
    assert!(!changes.has_changed().unwrap());
    f.art.resize(SIDES);
    assert!(changes.has_changed().unwrap());
    changes.mark_unchanged();
    f.art.resize(CoverSides {
        viewport: 1080,
        ..SIDES
    });
    assert!(!changes.has_changed().unwrap());
    f.finish();
}

#[test]
fn the_same_cover_at_a_new_side_replaces_the_one_in_hand() {
    let f = fixture();
    f.art.resize(SIDES);
    let at = |size, bytes: &str| CoverImages {
        size,
        bytes: bytes.into(),
        ..images("a")
    };
    f.art.request(at(300, "a"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "a");
    f.open(1);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(1));
    f.art.request(at(450, "a450"));
    assert_eq!(f.started.recv_timeout(WAIT).unwrap().0, "a450");
    f.art.request(at(450, "again"));
    f.open(1);
    assert_eq!(f.delivered.recv_timeout(WAIT).unwrap().1, Some(4));
    let (started, delivered) = f.finish();
    assert!(started.is_empty());
    assert!(delivered.is_empty());
}
