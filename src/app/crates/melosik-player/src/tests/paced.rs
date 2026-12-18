use super::radio::feed;
use super::*;
use crate::adts::Frames;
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
    // The probe reads two frames ahead; then each frame is awaited to its own end.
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

/// Every sample played while the stream is held open after its last byte.
fn open_tail(format: StreamFormat, stream: &[u8]) -> (Vec<i32>, Vec<PlayerEvent>) {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(256 * 1024);
    let head = StreamStart {
        threshold: 16,
        ..start(format, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    let mut ev = Vec::new();
    // The server may hold a file's stream open a while after its last byte. Sent at once, as
    // a file is: a paced feed starves the output, which then waits for more than this file.
    for chunk in [stream].into_iter().chain([&[][..]; 4]) {
        feed(&mut r, &mut p, chunk, &mut ev);
    }
    let out = r.out.samples();
    drop(p);
    (out, ev)
}

#[test]
fn the_last_adts_frames_play_before_the_stream_closes() {
    let (out, ev) = open_tail(StreamFormat::Aac, ADTS);
    assert_clean("adts", &ev);
    assert_eq!(out, play_whole(StreamFormat::Aac, ADTS).0);
}

#[test]
fn the_last_ogg_packets_play_before_the_stream_closes() {
    let (out, ev) = open_tail(StreamFormat::Vorbis, OGG);
    assert_clean("ogg", &ev);
    // The last page of the file ends several packets at once.
    assert_eq!(out.len(), 11_025 * 2);
    assert_eq!(out, play_whole(StreamFormat::Vorbis, OGG).0);
}

fn adts(len: usize, crc: bool) -> Vec<u8> {
    let mut f = vec![
        0xFF,
        if crc { 0xF0 } else { 0xF1 },
        0x50,
        0x80 | (len >> 11) as u8,
        (len >> 3) as u8,
        ((len & 7) << 5) as u8 | 0x1F,
        0xFC,
    ];
    f.resize(len, 0);
    f
}

#[test]
fn an_adts_frame_is_awaited_to_its_own_end() {
    let (a, b) = (adts(300, false), adts(200, true));
    let stream = [&a[..], &b].concat();
    assert_eq!(Frames::default().needed([&stream, &[], &[]]), Some(300));
    for cut in [1, 5, 6, 7, 299] {
        let (x, y) = stream.split_at(cut);
        assert_eq!(
            Frames::default().needed([&[], x, y]),
            Some(300),
            "cut at {cut}"
        );
    }
    assert_eq!(Frames::default().needed([&a[..5], &[], &[]]), Some(6));
    assert_eq!(Frames::default().needed([&a[..299], &[], &[]]), Some(300));
    let mut fed = Frames::default();
    fed.feed(&stream[..10]);
    assert_eq!(fed.needed([&stream[10..], &[], &[]]), Some(290));
    assert_eq!(fed.room(), Some(290));
    fed.feed(&stream[10..300]);
    assert_eq!(fed.room(), Some(6));
    assert_eq!(fed.needed([&b, &[], &[]]), Some(200));
    fed.feed(&b[..2]);
    assert_eq!(fed.room(), Some(4));
}

#[test]
fn bytes_that_are_not_adts_frames_give_no_bound() {
    let mp4 = b"\0\0\0\x20ftypM4A \0\0\0\0";
    assert_eq!(Frames::default().needed([mp4, &[], &[]]), None);
    let mut fed = Frames::default();
    fed.feed(mp4);
    assert_eq!(fed.needed([&adts(300, false), &[], &[]]), None);
    assert_eq!(fed.room(), None);
    // A frame shorter than its own header.
    for (len, crc) in [(6, false), (8, true)] {
        let short = adts(len.max(7), crc);
        let mut head = short[..7].to_vec();
        head[4] = (len >> 3) as u8;
        head[5] = ((len & 7) << 5) as u8 | 0x1F;
        assert_eq!(Frames::default().needed([&head, &[], &[]]), None, "{len}");
    }
}
