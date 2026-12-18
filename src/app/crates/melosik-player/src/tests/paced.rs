use super::radio::feed;
use super::*;
use crate::ogg::Pages;

const ADTS: &[u8] = include_bytes!("../../tests/fixtures/sine.aac");
const OGG: &[u8] = include_bytes!("../../tests/fixtures/sine.ogg");
/// An eighth of a second of a 32 kb/s radio.
const STEP: usize = 500;

/// Bytes sent when the first sample reached the output, and every sample played.
fn paced(format: StreamFormat, stream: &[u8]) -> (Option<usize>, Vec<i32>, Vec<PlayerEvent>) {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(256 * 1024);
    let head = StreamStart {
        threshold: 16,
        ..start(format, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    let mut ev = Vec::new();
    let mut first = None;
    let mut sent = 0;
    for chunk in stream.chunks(STEP) {
        feed(&mut r, &mut p, chunk, &mut ev);
        sent += chunk.len();
        if first.is_none() && !r.out.samples().is_empty() {
            first = Some(sent);
        }
    }
    drop(p);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    (first, r.out.samples(), ev)
}

fn assert_clean(what: &str, ev: &[PlayerEvent]) {
    assert!(
        !ev.iter().any(|e| matches!(e, PlayerEvent::DecodeError(_))),
        "{what}: {ev:?}"
    );
}

#[test]
fn a_low_bitrate_adts_radio_sounds_within_a_second() {
    let stream = ADTS.repeat(8);
    let (first, out, ev) = paced(StreamFormat::Aac, &stream);
    assert_clean("adts", &ev);
    // One stereo packet bound is 2.6 KB; the probe reads two frames ahead.
    let first = first.expect("no sound before the stream ended");
    assert!(first <= 4000, "first sample after {first} bytes");
    let whole = play_whole(StreamFormat::Aac, &stream).0;
    assert_eq!(out, whole);
}

#[test]
fn a_low_bitrate_chained_ogg_radio_sounds_once_its_first_audio_page_is_in() {
    // Each copy starts a new chain, as a radio does at each song.
    let stream = OGG.repeat(6);
    let (first, out, ev) = paced(StreamFormat::Vorbis, &stream);
    assert_clean("ogg", &ev);
    let first = first.expect("no sound before the stream ended");
    assert!(
        first <= OGG.len() + STEP,
        "first sample after {first} bytes"
    );
    let whole = play_whole(StreamFormat::Vorbis, &stream).0;
    assert_eq!(out, whole);
}

/// The CRC Ogg puts in each page header: CRC-32, polynomial 0x04c11db7, not reflected.
fn ogg_crc(page: &[u8]) -> u32 {
    page.iter().fold(0, |crc, &b| {
        (0..8).fold(crc ^ (u32::from(b) << 24), |c, _| {
            if c & 0x8000_0000 == 0 {
                c << 1
            } else {
                (c << 1) ^ 0x04c1_1db7
            }
        })
    })
}

#[test]
fn a_chain_in_another_format_ends_the_track() {
    // The identification packet fills the first page; its rate follows "\x01vorbis",
    // the version and the channel count.
    let mut other = OGG.to_vec();
    assert_eq!(&other[28..35], b"\x01vorbis");
    let len = 27 + usize::from(other[26]) + usize::from(other[27]);
    other[40..44].copy_from_slice(&22_050u32.to_le_bytes());
    other[22..26].fill(0);
    let crc = ogg_crc(&other[..len]);
    other[22..26].copy_from_slice(&crc.to_le_bytes());
    let (_, ev) = play_whole(StreamFormat::Vorbis, &[OGG, &other].concat());
    assert!(
        ev.iter()
            .any(|e| matches!(e, PlayerEvent::DecodeError(m) if m.contains("22050 Hz"))),
        "{ev:?}"
    );
    let (out, _) = play_whole(StreamFormat::Vorbis, &other);
    assert!(!out.is_empty(), "the edited chain alone no longer decodes");
}

/// A page header with these lacing values; the walker reads no CRC.
fn page(first: bool, lacing: &[u8]) -> Vec<u8> {
    let mut p = b"OggS\0".to_vec();
    p.push(if first { 0x02 } else { 0 });
    p.extend([0; 20]);
    p.push(u8::try_from(lacing.len()).unwrap());
    p.extend_from_slice(lacing);
    p.extend(lacing.iter().flat_map(|&l| vec![0; usize::from(l)]));
    p
}

#[test]
fn a_packet_spanning_pages_is_whole_at_the_end_of_its_last_page() {
    let a = page(false, &[255, 255]);
    let b = page(false, &[]);
    let c = page(false, &[255, 10, 20]);
    let d = page(false, &[30]);
    let stream = [&a[..], &b, &c, &d].concat();
    let ends_c = a.len() + b.len() + c.len();
    let pages = Pages::default();
    assert_eq!(pages.needed([&stream, &[], &[]]), Some(ends_c));
    // The same bytes split anywhere, even inside a header.
    for cut in [1, 20, a.len(), a.len() + 28, ends_c - 1] {
        let (x, y) = stream.split_at(cut);
        assert_eq!(pages.needed([&[], x, y]), Some(ends_c), "cut at {cut}");
    }
    assert_eq!(
        pages.needed([&stream[..ends_c - 1], &[], &[]]),
        Some(ends_c)
    );
    // Once the first packet is read, the next ends with the same page.
    let mut fed = Pages::default();
    fed.feed(&stream[..a.len() + 30]);
    assert_eq!(
        fed.needed([&stream[a.len() + 30..], &[], &[]]),
        Some(ends_c - a.len() - 30)
    );
}

#[test]
fn a_new_chain_owes_its_three_header_packets_first() {
    let ident = page(true, &[30]);
    let setup = page(false, &[40, 255, 1]);
    let audio = page(false, &[50]);
    let stream = [&ident[..], &setup, &audio].concat();
    assert_eq!(
        Pages::default().needed([&stream, &[], &[]]),
        Some(stream.len())
    );
    let mut fed = Pages::default();
    fed.feed(&ident);
    assert_eq!(
        fed.needed([&stream[ident.len()..], &[], &[]]),
        Some(setup.len() + audio.len())
    );
}

#[test]
fn bytes_that_are_not_ogg_pages_give_no_bound() {
    let mut junk = page(false, &[10]);
    junk[0] = b'X';
    assert_eq!(Pages::default().needed([&junk, &[], &[]]), None);
    let mut fed = Pages::default();
    fed.feed(&junk);
    assert_eq!(fed.needed([&page(false, &[10]), &[], &[]]), None);
}
