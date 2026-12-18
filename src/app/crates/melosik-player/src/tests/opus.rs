use std::io::Write;

use melosik_core::{PlayerEvent, StreamFormat};
use melosik_hal::OutputFormat;

use super::codecs::{OPUS, assert_sine, ends, opened};
use super::paced::seal;
use super::play_whole;
use crate::decode::{Decoder, Progress, Shared};
use crate::stream_ring;

/// From the fixture's OpusHead and the granule position of its last page.
pub(super) const PRE_SKIP: usize = 312;
pub(super) const GRANULE: usize = 12_312;
/// Samples per channel of each packet of the fixture: 20 ms at 48 kHz.
const PACKET: usize = 960;
/// Byte offsets of the OpusHead fields in the file: the first page has one segment.
pub(super) const HEAD_PRE_SKIP: usize = 28 + 10;
pub(super) const HEAD_RATE: usize = 28 + 12;

pub(super) fn pages(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut pages = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let n = usize::from(bytes[at + 26]);
        let lacing = &bytes[at + 27..at + 27 + n];
        let len = 27 + n + lacing.iter().map(|&l| usize::from(l)).sum::<usize>();
        pages.push(bytes[at..at + len].to_vec());
        at += len;
    }
    pages
}

/// The fixture with `edit` applied to one page, its CRC rewritten.
pub(super) fn with_page(index: usize, edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut pages = pages(OPUS);
    edit(&mut pages[index]);
    pages[index] = seal(std::mem::take(&mut pages[index]));
    pages.concat()
}

/// Decodes straight from a closed ring: the samples out before the end, and how it ended.
fn decode(bytes: &[u8]) -> (Vec<i32>, Result<(), String>) {
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(bytes).unwrap();
    drop(p);
    let mut d = Decoder::open(StreamFormat::Opus, &Shared::new(c))
        .unwrap()
        .unwrap();
    let mut all = Vec::new();
    let mut out = Vec::new();
    for _ in 0..=bytes.len() {
        match d.decode(&mut out) {
            Ok(Progress::Samples) => all.extend_from_slice(&out),
            Ok(Progress::Wait) => panic!("a closed ring made the decoder wait"),
            Ok(Progress::End) => return (all, Ok(())),
            Err(e) => return (all, Err(e)),
        }
    }
    panic!("still decoding after one call per byte");
}

#[test]
fn the_pre_skip_and_the_end_padding_are_trimmed() {
    let (out, ev) = play_whole(StreamFormat::Opus, OPUS);
    assert_eq!(
        ev,
        [
            PlayerEvent::TrackStarted,
            PlayerEvent::DecodeComplete,
            PlayerEvent::PlaybackEnded
        ]
    );
    assert_eq!(out.len(), (GRANULE - PRE_SKIP) * 2);
}

#[test]
fn the_pre_skip_comes_off_the_front() {
    let none = with_page(0, |p| p[HEAD_PRE_SKIP..HEAD_PRE_SKIP + 2].fill(0));
    let (whole, end) = decode(&none);
    assert_eq!(end, Ok(()));
    assert_eq!(whole.len(), GRANULE * 2);
    let (trimmed, _) = decode(OPUS);
    assert_eq!(trimmed, whole[PRE_SKIP * 2..]);
}

#[test]
fn a_pre_skip_longer_than_a_packet_spans_packets() {
    let skip = 3 * PACKET + 100;
    let long = with_page(0, |p| {
        p[HEAD_PRE_SKIP..HEAD_PRE_SKIP + 2].copy_from_slice(&(skip as u16).to_le_bytes());
    });
    let (whole, _) = decode(&with_page(0, |p| {
        p[HEAD_PRE_SKIP..HEAD_PRE_SKIP + 2].fill(0);
    }));
    let (out, end) = decode(&long);
    assert_eq!(end, Ok(()));
    assert_eq!(out, whole[skip * 2..]);
}

#[test]
fn the_output_is_48_khz_whatever_rate_the_source_had() {
    let at_44k = with_page(0, |p| {
        p[HEAD_RATE..HEAD_RATE + 4].copy_from_slice(&44_100u32.to_le_bytes());
    });
    for bytes in [OPUS, &at_44k] {
        assert_eq!(
            opened(StreamFormat::Opus, bytes),
            Ok(OutputFormat {
                rate: 48_000,
                channels: 2
            })
        );
        let (out, _) = play_whole(StreamFormat::Opus, bytes);
        assert_sine("opus", &out, 48_000);
    }
}

/// Page 3 starts with the fourth packet, after three that decode.
fn bad_fourth_packet(edit: impl FnOnce(&mut [u8])) -> Vec<u8> {
    with_page(3, |p| {
        let body = 27 + usize::from(p[26]);
        edit(&mut p[body..]);
    })
}

#[test]
fn a_corrupt_or_truncated_packet_ends_the_track_after_the_audio_before_it() {
    let cases = [
        // Code 3 with a frame count of zero.
        bad_fourth_packet(|b| {
            b[0] |= 3;
            b[1] = 0;
        }),
        // Code 2 whose first frame runs past the end of the packet.
        bad_fourth_packet(|b| {
            b[0] = b[0] & !3 | 2;
            b[1] = 255;
            b[2] = 255;
        }),
    ];
    for bad in cases {
        let (out, end) = decode(&bad);
        assert!(end.is_err(), "{end:?}");
        assert_eq!(out.len(), (3 * PACKET - PRE_SKIP) * 2);
        let (_, ev) = ends(StreamFormat::Opus, &bad);
        assert!(
            ev.iter().any(|e| matches!(e, PlayerEvent::DecodeError(_))),
            "{ev:?}"
        );
        assert!(!ev.contains(&PlayerEvent::PlaybackEnded), "{ev:?}");
    }
}

#[test]
fn opus_is_decoded_by_symphonia_opus() {
    use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
    use symphonia::core::codecs::registry::RegisterableAudioDecoder;

    let ours = crate::decode::CODECS
        .get_audio_decoder(CODEC_ID_OPUS)
        .expect("no Opus decoder");
    let theirs = &symphonia_opus::OpusDecoder::supported_codecs()[0];
    assert_eq!(ours.codec.id, theirs.id);
    assert_eq!(ours.codec.info.short_name, theirs.info.short_name);
    assert_eq!(ours.codec.info.long_name, theirs.info.long_name);
}
