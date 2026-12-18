//! Opus streams that are cut, mis-declared or inconsistent: each ends the track, none panics or
//! loops, and what plays before the fault is the real audio.

use std::io::Write;

use melosik_core::{PlayerEvent, StreamFormat};

use super::codecs::{OPUS, ends};
use super::opus::{GRANULE, HEAD_PRE_SKIP, HEAD_RATE, PRE_SKIP, pages, with_page};
use super::paced::{OGG, seal};
use crate::decode::{Decoder, Progress, Shared};
use crate::stream_ring;

/// Offsets in the file of OpusHead fields: the first page has one segment.
const HEAD_VERSION: usize = 28 + 8;
const HEAD_CHANNELS: usize = 28 + 9;
const HEAD_FAMILY: usize = 28 + 18;
/// Where the granule position sits in a page header.
const GRANULE_AT: usize = 6;
/// One decoded fixture without trimming: the ceiling for any trimmed output.
const WHOLE: usize = GRANULE * 2;

#[derive(Debug, PartialEq)]
enum End {
    Refused,
    Ended,
    Failed,
}

/// Decodes `bytes` from a closed ring. A packet takes at least one byte, so a decoder still
/// going after one call per byte is going round without reading.
fn run(bytes: &[u8]) -> (Vec<i32>, End) {
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(bytes).unwrap();
    drop(p);
    let mut d = match Decoder::open(StreamFormat::Opus, &Shared::new(c)) {
        Ok(Some(d)) => d,
        Ok(None) => panic!("a closed ring reported as not yet complete"),
        Err(_) => return (Vec::new(), End::Refused),
    };
    let mut all = Vec::new();
    let mut out = Vec::new();
    for _ in 0..=bytes.len() {
        match d.decode(&mut out) {
            Ok(Progress::Samples) => all.extend_from_slice(&out),
            Ok(Progress::Wait) => panic!("a closed ring made the decoder wait"),
            Ok(Progress::End) => return (all, End::Ended),
            Err(_) => return (all, End::Failed),
        }
    }
    panic!("still decoding after one call per byte");
}

fn full() -> Vec<i32> {
    let (out, end) = run(OPUS);
    assert_eq!(end, End::Ended);
    out
}

fn set_granule(page: &mut [u8], granule: u64) {
    page[GRANULE_AT..GRANULE_AT + 8].copy_from_slice(&granule.to_le_bytes());
}

fn granule_of(page: &[u8]) -> u64 {
    u64::from_le_bytes(page[GRANULE_AT..GRANULE_AT + 8].try_into().unwrap())
}

#[test]
fn the_fixture_has_the_pages_these_tests_edit() {
    let p = pages(OPUS);
    assert!(p.len() > 4, "{} pages", p.len());
    assert_eq!(&p[0][28..36], b"OpusHead");
    assert_eq!(&p[1][p[1].len() - p[1][26] as usize..][..0], b"");
    assert_eq!(granule_of(&p[0]), 0);
    assert_eq!(granule_of(p.last().unwrap()), GRANULE as u64);
    assert_eq!(OPUS[HEAD_VERSION], 1);
    assert_eq!(OPUS[HEAD_CHANNELS], 2);
    assert_eq!(OPUS[HEAD_FAMILY], 0);
}

/// A stream that carries no audio ends the track with no sound, whether it says so with an
/// error or with an empty end.
fn assert_silent(what: &str, bytes: &[u8]) {
    let (out, end) = run(bytes);
    assert!(out.is_empty(), "{what}: {} samples, {end:?}", out.len());
    let (out, ev) = ends(StreamFormat::Opus, bytes);
    assert!(out.is_empty(), "{what}: {ev:?}");
    assert!(
        ev.iter()
            .any(|e| matches!(e, PlayerEvent::DecodeError(_) | PlayerEvent::PlaybackEnded)),
        "{what}: {ev:?}"
    );
}

#[test]
fn an_opus_head_with_no_audio_packet_is_silent() {
    let p = pages(OPUS);
    assert_silent("head alone", &p[0]);
    assert_silent("head and tags", &p[..2].concat());
}

#[test]
fn a_truncated_opus_head_is_refused_at_every_length() {
    let head = &pages(OPUS)[0];
    let tail = pages(OPUS)[1..].concat();
    // The page body shrinks while its header stays valid: the lacing and the CRC follow.
    for keep in 0..19 {
        let mut p = head[..28 + keep].to_vec();
        p[26] = 1;
        p[27] = keep as u8;
        let bytes = [seal(p), tail.clone()].concat();
        assert_silent(&format!("head of {keep} bytes"), &bytes);
    }
}

#[test]
fn a_stream_cut_inside_the_first_page_is_silent() {
    let first = pages(OPUS)[0].len();
    for cut in 0..first {
        assert_silent(&format!("cut at {cut}"), &OPUS[..cut]);
    }
}

#[test]
fn an_opus_head_that_cannot_be_decoded_ends_with_no_sound() {
    let cases = [
        ("version 16", HEAD_VERSION, 0x10),
        ("version 255", HEAD_VERSION, 0xff),
        ("no channel", HEAD_CHANNELS, 0),
        // Family 1 and 255 owe a channel mapping table the page does not carry.
        ("family 1", HEAD_FAMILY, 1),
        ("family 2", HEAD_FAMILY, 2),
        ("family 255", HEAD_FAMILY, 255),
    ];
    for (what, at, value) in cases {
        let bytes = with_page(0, |p| p[at] = value);
        assert_silent(what, &bytes);
    }
}

/// The fixture whose OpusHead declares these channels and family, with a mapping table.
fn mapped(channels: u8, family: u8, streams: u8, coupled: u8, mapping: &[u8]) -> Vec<u8> {
    let mut p = pages(OPUS);
    assert_eq!(p[0][26..28], [1, 19]);
    let mut body = p[0][28..].to_vec();
    body[9] = channels;
    body[18] = family;
    body.extend([streams, coupled]);
    body.extend_from_slice(mapping);
    let mut head = p[0][..26].to_vec();
    let mut lacing = vec![255; body.len() / 255];
    lacing.push(u8::try_from(body.len() % 255).unwrap());
    head.push(u8::try_from(lacing.len()).unwrap());
    head.extend(lacing);
    head.extend(body);
    p[0] = seal(head);
    p.concat()
}

#[test]
fn a_mapping_table_the_packets_cannot_fill_ends_with_no_sound() {
    let wide: Vec<u8> = (0..255).map(|c| c % 2).collect();
    let cases = [
        ("255 channels", mapped(255, 1, 1, 1, &wide)),
        ("255 channels, family 255", mapped(255, 255, 1, 1, &wide)),
        ("no stream", mapped(2, 1, 0, 0, &[0, 1])),
        ("more coupled than streams", mapped(2, 1, 1, 2, &[0, 1])),
        ("mapping out of range", mapped(2, 1, 1, 1, &[0, 5])),
    ];
    for (what, bytes) in cases {
        assert_silent(what, &bytes);
    }
    // The same table, well formed, plays the fixture.
    assert_eq!(run(&mapped(2, 1, 1, 1, &[0, 1])), (full(), End::Ended));
}

#[test]
fn a_wrong_magic_is_not_an_opus_stream() {
    let bytes = with_page(0, |p| p[28..36].copy_from_slice(b"OpusHeaD"));
    assert_silent("magic", &bytes);
}

#[test]
fn a_minor_version_bump_still_plays() {
    // The spec only rejects a change of the high nibble.
    let bytes = with_page(0, |p| p[HEAD_VERSION] = 0x0f);
    let (out, end) = run(&bytes);
    assert_eq!(end, End::Ended);
    assert_eq!(out, full());
}

#[test]
fn any_flipped_bit_of_the_opus_head_ends_without_panic() {
    let whole = full();
    let page_len = pages(OPUS)[0].len();
    for at in 27..page_len - 1 {
        for bit in 0..8 {
            let bytes = with_page(0, |p| p[at + 1] ^= 1 << bit);
            let (out, _) = run(&bytes);
            // Only the pre-skip, the rate and the channel count may change what plays: never
            // more than the whole fixture on two channels.
            assert!(
                out.len() <= WHOLE.max(whole.len()) * 4,
                "byte {at} bit {bit}"
            );
        }
    }
}

#[test]
fn the_output_is_48_khz_for_any_declared_input_rate() {
    let whole = full();
    for rate in [0u32, 8_000, 44_100, 96_000, 192_000, u32::MAX] {
        let bytes = with_page(0, |p| {
            p[HEAD_RATE..HEAD_RATE + 4].copy_from_slice(&rate.to_le_bytes());
        });
        let (out, end) = run(&bytes);
        assert_eq!(end, End::Ended, "{rate}");
        assert_eq!(out, whole, "{rate}");
    }
}

fn pre_skip(frames: u16) -> Vec<u8> {
    with_page(0, |p| {
        p[HEAD_PRE_SKIP..HEAD_PRE_SKIP + 2].copy_from_slice(&frames.to_le_bytes());
    })
}

#[test]
fn a_pre_skip_longer_than_the_stream_plays_nothing_and_ends() {
    for skip in [GRANULE as u16, GRANULE as u16 + 1, 40_000, u16::MAX] {
        let (out, end) = run(&pre_skip(skip));
        assert_eq!(end, End::Ended, "{skip}");
        assert!(out.is_empty(), "{skip}: {} samples", out.len());
    }
}

#[test]
fn a_pre_skip_shorter_than_the_stream_leaves_exactly_the_rest() {
    let whole = run(&pre_skip(0)).0;
    assert_eq!(whole.len(), WHOLE);
    for skip in [
        1u16,
        311,
        312,
        313,
        959,
        960,
        961,
        5_000,
        GRANULE as u16 - 1,
    ] {
        let (out, end) = run(&pre_skip(skip));
        assert_eq!(end, End::Ended, "{skip}");
        assert_eq!(out, whole[usize::from(skip) * 2..], "{skip}");
    }
}

fn with_granules(edit: impl FnOnce(&mut [Vec<u8>])) -> Vec<u8> {
    let mut p = pages(OPUS);
    edit(&mut p);
    p.into_iter().map(seal).collect::<Vec<_>>().concat()
}

#[test]
fn the_last_granule_sets_how_much_of_the_end_is_dropped() {
    let whole = run(&pre_skip(0)).0;
    // Padding is the gap between the last granule and the previous page's: a granule that does
    // not go past the previous page's trims nothing, see the test on decreasing granules.
    let all = pages(OPUS);
    let before = granule_of(&all[all.len() - 2]);
    for g in [
        before + 1,
        (before + GRANULE as u64) / 2,
        GRANULE as u64 - 1,
        GRANULE as u64,
    ] {
        let bytes = with_granules(|p| set_granule(p.last_mut().unwrap(), g));
        let (out, end) = run(&bytes);
        assert_eq!(end, End::Ended, "{g}");
        assert_eq!(out, whole[PRE_SKIP * 2..g as usize * 2], "{g}");
    }
}

#[test]
fn an_end_granule_that_cannot_be_right_never_adds_or_panics() {
    let whole = full();
    let granules = [
        0,
        1,
        PRE_SKIP as u64 - 1,
        PRE_SKIP as u64,
        GRANULE as u64 + 1,
        GRANULE as u64 * 10,
        u64::MAX - 1,
        // The "unknown" value of Ogg: not a position.
        u64::MAX,
    ];
    for g in granules {
        let bytes = with_granules(|p| set_granule(p.last_mut().unwrap(), g));
        let (out, end) = run(&bytes);
        assert!(matches!(end, End::Ended | End::Failed), "{g}: {end:?}");
        assert!(out.len() <= WHOLE, "{g}: {} samples", out.len());
        // What does play is the start of the stream, never reordered or invented.
        let n = out.len().min(whole.len());
        assert_eq!(out[..n], whole[..n], "{g}");
        let (_, ev) = ends(StreamFormat::Opus, &bytes);
        assert!(
            ev.iter()
                .any(|e| matches!(e, PlayerEvent::DecodeError(_) | PlayerEvent::PlaybackEnded)),
            "{g}: {ev:?}"
        );
    }
}

#[test]
fn granules_that_decrease_never_add_or_panic() {
    let last = pages(OPUS).len() - 1;
    // Every page after the head and the tags gets a granule from this sequence.
    let sequences: [&dyn Fn(usize) -> u64; 4] = [
        &|i| (last - i) as u64 * 960,
        &|_| GRANULE as u64,
        &|_| 0,
        &|i| if i % 2 == 0 { GRANULE as u64 } else { 100 },
    ];
    for (n, seq) in sequences.iter().enumerate() {
        let bytes = with_granules(|p| {
            for (i, page) in p.iter_mut().enumerate().skip(2) {
                set_granule(page, seq(i));
            }
        });
        let (out, end) = run(&bytes);
        assert!(matches!(end, End::Ended | End::Failed), "{n}: {end:?}");
        assert!(
            out.len() <= WHOLE - PRE_SKIP * 2,
            "{n}: {} samples",
            out.len()
        );
    }
}

#[test]
fn two_opus_chains_each_lose_their_own_pre_skip_and_padding() {
    let one = full();
    let (out, end) = run(&[OPUS, OPUS].concat());
    assert_eq!(end, End::Ended);
    assert_eq!(out.len(), one.len() * 2);
    assert_eq!(out[..one.len()], one[..]);
    assert_eq!(out[one.len()..], one[..]);
}

#[test]
fn a_second_chain_with_its_own_pre_skip_uses_it() {
    let one = full();
    let skip = 3 * 960 + 100;
    let second = pre_skip(skip);
    let (out, end) = run(&[OPUS, &second].concat());
    assert_eq!(end, End::Ended);
    let whole = run(&pre_skip(0)).0;
    assert_eq!(out[..one.len()], one[..]);
    assert_eq!(out[one.len()..], whole[usize::from(skip) * 2..]);
}

#[test]
fn a_vorbis_chain_after_opus_ends_the_track_after_the_opus_audio() {
    let one = full();
    let (out, end) = run(&[OPUS, OGG].concat());
    assert!(matches!(end, End::Ended | End::Failed), "{end:?}");
    assert_eq!(
        out[..one.len().min(out.len())],
        one[..one.len().min(out.len())]
    );
    assert!(out.len() >= one.len(), "{} samples", out.len());
    let (_, ev) = ends(StreamFormat::Opus, &[OPUS, OGG].concat());
    assert!(
        ev.iter()
            .any(|e| matches!(e, PlayerEvent::DecodeError(_) | PlayerEvent::PlaybackEnded)),
        "{ev:?}"
    );
}

#[test]
fn an_opus_chain_after_vorbis_never_panics() {
    let (out, end) = run(&[OGG, OPUS].concat());
    assert!(
        matches!(end, End::Ended | End::Failed | End::Refused),
        "{end:?}"
    );
    assert!(out.len() < 4 * WHOLE, "{} samples", out.len());
}

#[test]
fn a_stream_cut_at_any_length_plays_a_prefix_of_the_whole() {
    let whole = full();
    let mut cuts: Vec<usize> = (0..160).collect();
    cuts.extend((160..OPUS.len()).step_by(29));
    cuts.extend([OPUS.len() - 2, OPUS.len() - 1]);
    for cut in cuts {
        let (out, end) = run(&OPUS[..cut]);
        assert!(
            matches!(end, End::Ended | End::Failed | End::Refused),
            "{cut}: {end:?}"
        );
        assert!(out.len() <= whole.len(), "{cut}: {} samples", out.len());
        assert_eq!(out[..], whole[..out.len()], "{cut}");
    }
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn seeded_damage_to_the_pages_never_panics_or_loops() {
    let whole = pages(OPUS);
    for seed in 1..=64u64 {
        let mut rng = Xorshift(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut p = whole.clone();
        // One header byte of a random page, then its CRC rewritten so that the damage reaches
        // the decoder instead of the page check.
        for _ in 0..1 + rng.next() % 3 {
            let i = (rng.next() % p.len() as u64) as usize;
            let header = 27 + usize::from(p[i][26]);
            let at = (rng.next() % header as u64) as usize;
            p[i][at] ^= 1 << (rng.next() % 8);
            // Segment tables are not editable without making the page longer than the file.
            if at >= 26 {
                p[i][at] = whole[i][at];
            }
        }
        let bytes: Vec<u8> = p.into_iter().map(seal).collect::<Vec<_>>().concat();
        let (out, end) = run(&bytes);
        assert!(out.len() <= 4 * WHOLE, "seed {seed}: {} samples", out.len());
        let _ = end;
    }
}
