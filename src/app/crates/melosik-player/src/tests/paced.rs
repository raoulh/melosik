use super::radio::feed;
use super::*;
use crate::adts::Frames;
use crate::ogg::Pages;

const ADTS: &[u8] = include_bytes!("../../tests/fixtures/sine.aac");
pub(super) const OGG: &[u8] = include_bytes!("../../tests/fixtures/sine.ogg");
/// An eighth of a second of a 32 kb/s radio.
const STEP: usize = 500;

/// Bytes sent when the first sample reached the output, and every sample played.
fn paced(format: StreamFormat, stream: &[u8]) -> (Option<usize>, Vec<i32>, Vec<PlayerEvent>) {
    paced_by(format, stream.chunks(STEP))
}

fn paced_by<'a>(
    format: StreamFormat,
    chunks: impl Iterator<Item = &'a [u8]>,
) -> (Option<usize>, Vec<i32>, Vec<PlayerEvent>) {
    paced_in(256 * 1024, 0, format, chunks)
}

/// As `paced_by`, through a ring of `ring` bytes, sound counted once past `after` samples.
fn paced_in<'a>(
    ring: usize,
    after: usize,
    format: StreamFormat,
    chunks: impl Iterator<Item = &'a [u8]>,
) -> (Option<usize>, Vec<i32>, Vec<PlayerEvent>) {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(ring);
    let head = StreamStart {
        threshold: 16,
        ..start(format, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    let mut ev = Vec::new();
    let mut first = None;
    let mut sent = 0;
    for chunk in chunks {
        feed(&mut r, &mut p, chunk, &mut ev);
        sent += chunk.len();
        if first.is_none() && r.out.samples().len() > after {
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

/// The Vorbis fixture, announced at 22050 Hz.
pub(super) fn ogg_at_22050() -> Vec<u8> {
    // The identification packet fills the first page; its rate follows "\x01vorbis",
    // the version and the channel count.
    let mut other = OGG.to_vec();
    assert_eq!(&other[28..35], b"\x01vorbis");
    let len = 27 + usize::from(other[26]) + usize::from(other[27]);
    other[40..44].copy_from_slice(&22_050u32.to_le_bytes());
    other[22..26].fill(0);
    let crc = ogg_crc(&other[..len]);
    other[22..26].copy_from_slice(&crc.to_le_bytes());
    other
}

#[test]
fn a_chain_in_another_format_ends_the_track() {
    let other = ogg_at_22050();
    let (_, ev) = play_whole(StreamFormat::Vorbis, &[OGG, &other].concat());
    assert!(
        ev.iter()
            .any(|e| matches!(e, PlayerEvent::DecodeError(m) if m.contains("22050 Hz"))),
        "{ev:?}"
    );
    let (out, _) = play_whole(StreamFormat::Vorbis, &other);
    assert!(!out.is_empty(), "the edited chain alone no longer decodes");
}

const BOS: u8 = 0x02;
const CONTINUED: u8 = 0x01;

/// A page with these lacing values, of serial 0 and sequence 0. A first page carries the Vorbis
/// magic.
fn page(flags: u8, lacing: &[u8]) -> Vec<u8> {
    let mut p = b"OggS\0".to_vec();
    p.push(flags);
    p.extend([0; 20]);
    p.push(u8::try_from(lacing.len()).unwrap());
    p.extend_from_slice(lacing);
    let body = p.len();
    p.extend(lacing.iter().flat_map(|&l| vec![0; usize::from(l)]));
    if flags & BOS != 0 {
        p[body..body + 7].copy_from_slice(b"\x01vorbis");
    }
    seal(p)
}

fn serial(mut p: Vec<u8>, serial: u32) -> Vec<u8> {
    p[14..18].copy_from_slice(&serial.to_le_bytes());
    seal(p)
}

fn sequence(mut p: Vec<u8>, seq: u32) -> Vec<u8> {
    p[18..22].copy_from_slice(&seq.to_le_bytes());
    seal(p)
}

/// The first page of a Skeleton stream, multiplexed with Vorbis by some servers.
fn skeleton() -> Vec<u8> {
    let mut p = serial(page(BOS, &[64]), 7);
    p[28..36].copy_from_slice(b"fishead\0");
    seal(p)
}

/// A walk past the three header packets of a Vorbis stream.
fn past_headers() -> Pages {
    let mut p = Pages::default();
    p.feed(&page(BOS, &[30]));
    p.feed(&page(0, &[40, 50]));
    p
}

#[test]
fn a_packet_spanning_pages_is_whole_at_the_end_of_its_last_page() {
    let a = page(0, &[255, 255]);
    let b = page(CONTINUED, &[]);
    let c = page(CONTINUED, &[255, 10, 20]);
    let d = page(0, &[30]);
    let stream = [&a[..], &b, &c, &d].concat();
    let ends_c = a.len() + b.len() + c.len();
    let pages = past_headers();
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
    let mut fed = past_headers();
    fed.feed(&stream[..a.len() + 30]);
    assert_eq!(
        fed.needed([&stream[a.len() + 30..], &[], &[]]),
        Some(ends_c - a.len() - 30)
    );
}

#[test]
fn a_new_chain_owes_its_three_header_packets_first() {
    let ident = page(BOS, &[30]);
    let setup = page(0, &[40, 255, 1]);
    let audio = page(0, &[50]);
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

/// The first page of an Opus stream.
fn opus_head(lacing: &[u8]) -> Vec<u8> {
    let mut p = page(BOS, lacing);
    let body = 27 + lacing.len();
    p[body..body + 8].copy_from_slice(b"OpusHead");
    seal(p)
}

#[test]
fn an_opus_chain_owes_its_two_header_packets_first() {
    let head = opus_head(&[19]);
    let tags = page(0, &[40]);
    let audio = page(0, &[50]);
    let stream = [&head[..], &tags, &audio].concat();
    assert_eq!(
        Pages::default().needed([&stream, &[], &[]]),
        Some(stream.len())
    );
    let mut fed = Pages::default();
    fed.feed(&head);
    fed.feed(&tags);
    assert_eq!(fed.needed([&audio, &[], &[]]), Some(audio.len()));
}

#[test]
fn a_first_page_split_inside_its_magic_is_still_recognised() {
    let head = opus_head(&[19]);
    let stream = [&head[..], &page(0, &[40]), &page(0, &[50])].concat();
    for cut in [28, 29, 32, 35] {
        let (x, y) = stream.split_at(cut);
        assert_eq!(
            Pages::default().needed([x, y, &[]]),
            Some(stream.len()),
            "cut at {cut}"
        );
        let mut fed = Pages::default();
        fed.feed(x);
        fed.feed(y);
        assert_eq!(fed.needed([&[], &[], &[]]), Some(0), "fed, cut at {cut}");
    }
}

#[test]
fn a_continued_page_ends_the_packet_begun_before_it() {
    let mut fed = past_headers();
    fed.feed(&page(0, &[255]));
    fed.feed(&page(CONTINUED, &[10, 20]));
    for _ in 0..2 {
        assert_eq!(fed.needed([&[], &[], &[]]), Some(0));
        fed.took();
    }
    assert_eq!(fed.needed([&[], &[], &[]]), Some(1));
}

#[test]
fn the_first_stream_of_a_chain_in_a_known_codec_is_followed() {
    let audio = page(0, &[50]);
    // An Opus stream then a Vorbis one, as the reader's default track is the first.
    let vorbis = serial(page(BOS, &[30]), 7);
    let stream = [opus_head(&[19]), vorbis, page(0, &[40]), audio.clone()].concat();
    assert_eq!(
        Pages::default().needed([&stream, &[], &[]]),
        Some(stream.len())
    );
    // A Vorbis stream after a Skeleton one, and the same in the next chain.
    let chain = [skeleton(), page(BOS, &[30]), page(0, &[40, 50, 60])].concat();
    let mut fed = Pages::default();
    fed.feed(&chain);
    assert_eq!(fed.needed([&[], &[], &[]]), Some(0));
    fed.took();
    fed.feed(&chain);
    assert_eq!(fed.needed([&[], &[], &[]]), Some(0));
}

#[test]
fn a_page_whose_crc_fails_is_not_counted() {
    let mut bad = sequence(page(0, &[10]), 1);
    bad[27 + 1] = 1;
    let audio = sequence(page(0, &[30]), 2);
    let stream = [&bad[..], &audio].concat();
    assert_eq!(
        past_headers().needed([&stream, &[], &[]]),
        Some(stream.len())
    );
    // Nor the end of a packet begun before it: the reader sees a gap in the sequence.
    let begun = sequence(page(0, &[255]), 1);
    let mut lost = sequence(page(CONTINUED, &[255]), 2);
    lost[27 + 1] = 1;
    let tail = sequence(page(CONTINUED, &[10]), 3);
    let next = sequence(page(0, &[30]), 4);
    let stream = [begun, lost, tail, next].concat();
    assert_eq!(
        past_headers().needed([&stream, &[], &[]]),
        Some(stream.len())
    );
    // A page that comes once more, or out of order, ends no packet either.
    let begun = sequence(page(0, &[255]), 5);
    let late = sequence(page(CONTINUED, &[10]), 3);
    let next = sequence(page(0, &[30]), 6);
    let stream = [begun, late, next].concat();
    assert_eq!(
        past_headers().needed([&stream, &[], &[]]),
        Some(stream.len())
    );
}

#[test]
fn only_packets_the_reader_returns_are_counted() {
    let audio = page(0, &[30]);
    let skipped = [
        // The tail of a packet whose start the reader never saw.
        page(CONTINUED, &[10]),
        // Nor its middle: the reader ignores the whole page.
        [page(CONTINUED, &[255]), page(CONTINUED, &[10])].concat(),
        page(0, &[0]),
        serial(page(0, &[10]), 7),
        skeleton(),
    ];
    for (i, s) in skipped.iter().enumerate() {
        let stream = [&s[..], &audio].concat();
        assert_eq!(
            past_headers().needed([&stream, &[], &[]]),
            Some(stream.len()),
            "case {i}"
        );
    }
    // A Skeleton stream leaves the Vorbis stream its own.
    let mut fed = past_headers();
    fed.feed(&skeleton());
    assert_eq!(fed.needed([&audio, &[], &[]]), Some(audio.len()));
}

#[test]
fn a_packet_the_reader_never_returns_does_not_hold_the_walk_past_its_page() {
    let mut fed = past_headers();
    fed.feed(&page(0, &[10, 20]));
    fed.took();
    assert_eq!(fed.needed([&[], &[], &[]]), Some(0));
    let next = page(0, &[30]);
    fed.feed(&next[..1]);
    assert_eq!(fed.needed([&next[1..], &[], &[]]), Some(next.len() - 1));
}

#[test]
fn the_walk_finds_the_next_page_past_bytes_that_are_not_one() {
    let mut junk = page(0, &[10]);
    junk[0] = b'X';
    let (a, b) = (page(0, &[10]), page(0, &[20]));
    // No bound while it searches: the engine falls back to the codec's worst case.
    assert_eq!(past_headers().needed([&junk, &a, &[]]), None);
    let mut fed = past_headers();
    fed.feed(&junk);
    assert_eq!(fed.needed([&a, &[], &[]]), None);
    fed.feed(&a);
    fed.took();
    assert_eq!(fed.needed([&b, &[], &[]]), Some(b.len()));
}

#[test]
fn a_dropped_page_then_another_stream_gives_no_bound_until_one_is_found() {
    // A page cut short whose declared length swallows most of the next chain's first page.
    let mut cut = page(0, &[60]);
    cut.truncate(cut.len() - 40);
    let other = |p| serial(p, 9);
    let lost = [
        cut,
        other(page(BOS, &[30])),
        other(page(0, &[40, 50])),
        other(page(0, &[30])),
    ]
    .concat();
    assert_eq!(past_headers().needed([&lost, &[], &[]]), None);
    let mut fed = past_headers();
    fed.feed(&lost);
    assert_eq!(fed.needed([&[], &[], &[]]), None);
    // A page of the followed stream, or a new chain, gives the bound back.
    let own = sequence(page(0, &[30]), 1);
    assert_eq!(fed.needed([&own, &[], &[]]), Some(own.len()));
    let mut back = fed.clone();
    back.feed(&sequence(page(0, &[255]), 1));
    assert_eq!(back.needed([&[], &[], &[]]), Some(1));
    let next = [
        serial(page(BOS, &[30]), 10),
        serial(page(0, &[40, 50]), 10),
        serial(page(0, &[30]), 10),
    ]
    .concat();
    assert_eq!(fed.needed([&next, &[], &[]]), Some(next.len()));
    // Without a dropped page, another stream is only skipped.
    let mut fed = past_headers();
    fed.feed(&other(page(0, &[40])));
    assert_eq!(fed.needed([&[], &[], &[]]), Some(1));
}

#[test]
fn a_walk_that_lost_its_stream_stops_past_its_limit() {
    let mut bad = sequence(page(0, &[10]), 1);
    bad[27 + 1] = 1;
    let next = [
        serial(page(BOS, &[30]), 10),
        serial(page(0, &[40, 50]), 10),
        serial(page(0, &[30]), 10),
    ]
    .concat();
    let mut fed = past_headers();
    fed.limit(1000);
    fed.feed(&[&bad[..], &serial(page(0, &[40]), 9)].concat());
    assert_eq!(fed.needed([&next, &[], &[]]), Some(next.len()));
    // However much is buffered before the next chain, the walk stops a stride past its limit.
    let far = [&serial(page(0, &[200]), 9).repeat(40)[..], &next].concat();
    assert_eq!(fed.needed([&far, &[], &[]]), None);
    // Right at its limit, the walk goes on.
    fed.limit(10);
    assert_eq!(
        fed.needed([&next[..10], &next[10..], &[]]),
        Some(next.len())
    );
    // Lost only: a run of dropped pages.
    let mut fed = past_headers();
    fed.limit(1000);
    let own = sequence(page(0, &[30]), 2);
    let near = [&bad[..], &own].concat();
    assert_eq!(fed.needed([&near, &[], &[]]), Some(near.len()));
    let far = [&bad.repeat(4000)[..], &own].concat();
    assert_eq!(fed.needed([&far, &[], &[]]), None);
}

#[test]
fn a_walk_past_a_dropped_page_larger_than_its_limit_finds_its_stream_again() {
    let mut bad = sequence(page(0, &[255; 160]), 1);
    bad[27 + 160 + 5] ^= 1;
    // The CRC fails only at the end of the dropped page: the packet end must lie a stride on.
    let mut lacing = [255; 21];
    lacing[20] = 30;
    let own = sequence(page(0, &lacing), 2);
    let mut fed = past_headers();
    fed.limit(1000);
    let ahead = [&bad[..], &own].concat();
    assert_eq!(fed.needed([&ahead, &[], &[]]), Some(ahead.len()));
}

#[test]
fn a_walk_that_follows_its_stream_ignores_its_limit() {
    let full = page(0, &[255; 255]);
    let more = page(CONTINUED, &[255; 255]);
    let end = page(CONTINUED, &[10]);
    let ahead = [&full[..], &more, &more, &end].concat();
    let mut fed = past_headers();
    fed.limit(1000);
    assert_eq!(fed.needed([&ahead, &[], &[]]), Some(ahead.len()));
}

#[test]
fn a_chain_that_reuses_its_serial_past_a_dropped_page_gives_no_bound() {
    let mut fed = Pages::default();
    fed.feed(&opus_head(&[19]));
    fed.feed(&sequence(page(0, &[40]), 1));
    fed.feed(&sequence(page(0, &[50]), 2));
    // The next chain's first page, dropped: its tags would pass for audio.
    let mut head = opus_head(&[19]);
    head[27 + 1 + 10] ^= 1;
    fed.feed(&head);
    let tags = sequence(page(0, &[40]), 1);
    let audio = sequence(page(0, &[50]), 2);
    assert_eq!(fed.needed([&tags, &audio, &[]]), None);
}

/// The pages of `OGG`.
fn ogg_pages() -> Vec<Vec<u8>> {
    let mut pages = Vec::new();
    let mut at = 0;
    while at < OGG.len() {
        let n = usize::from(OGG[at + 26]);
        let lacing = &OGG[at + 27..at + 27 + n];
        let len = 27 + n + lacing.iter().map(|&l| usize::from(l)).sum::<usize>();
        pages.push(OGG[at..at + len].to_vec());
        at += len;
    }
    pages
}

/// Rewrites the CRC of a page whose bytes were changed.
pub(super) fn seal(mut p: Vec<u8>) -> Vec<u8> {
    p[22..26].fill(0);
    let crc = ogg_crc(&p);
    p[22..26].copy_from_slice(&crc.to_le_bytes());
    p
}

/// Plays `stream` held open, as a radio does: the walk awaits no packet the reader never
/// returns, so every packet plays before more bytes come.
fn assert_plays_open(stream: &[u8]) -> Vec<i32> {
    let (out, ev) = open_tail(StreamFormat::Vorbis, stream);
    assert_clean("ogg", &ev);
    let (whole, ev) = play_whole(StreamFormat::Vorbis, stream);
    assert_clean("ogg", &ev);
    assert_eq!(out, whole);
    out
}

#[test]
fn a_continued_page_with_no_packet_begun_drops_its_first_packet() {
    let mut pages = ogg_pages();
    let last = pages.pop().unwrap();
    let mut orphan = last.clone();
    orphan[5] |= CONTINUED;
    pages.push(seal(orphan));
    let out = assert_plays_open(&pages.concat());
    assert!(out.len() < play_whole(StreamFormat::Vorbis, OGG).0.len());
}

#[test]
fn a_skeleton_stream_multiplexed_in_plays_the_vorbis_one() {
    let data = |seq| {
        let mut p = serial(page(0, &[30]), 7);
        p[18] = seq;
        seal(p)
    };
    let mut pages = ogg_pages();
    pages.insert(1, seal(skeleton()));
    // The reader reads ahead of the first audio page to a page of each stream, then back:
    // further on, the walk would count packets the reader read again from its buffer.
    pages.insert(4, data(1));
    pages.push(data(2));
    let out = assert_plays_open(&pages.concat());
    assert_eq!(out, play_whole(StreamFormat::Vorbis, OGG).0);
}

#[test]
fn pages_the_reader_skips_mid_stream_do_not_starve_it() {
    let mut pages = ogg_pages();
    pages[3][5] |= CONTINUED;
    pages[3] = seal(pages[3].clone());
    pages.insert(4, seal(serial(page(0, &[30]), 7)));
    // Two whole chains first, so that the output plays and the ring runs low.
    let head = OGG.repeat(2);
    let stream = [head.clone(), pages.concat()].concat();
    // One page per step: the next one is never in the ring before the reader needs it.
    let chunks = head.chunks(STEP).chain(pages.iter().map(Vec::as_slice));
    let (first, out, ev) = paced_by(StreamFormat::Vorbis, chunks);
    assert_clean("ogg", &ev);
    assert!(
        first.is_some_and(|f| f < head.len()),
        "no sound before {first:?}"
    );
    let whole = play_whole(StreamFormat::Vorbis, &stream).0;
    let full = play_whole(StreamFormat::Vorbis, &OGG.repeat(3)).0;
    assert!(whole.len() < full.len());
    assert_eq!(out, whole);
}

#[test]
fn a_packet_of_zero_length_is_not_awaited() {
    let mut pages = ogg_pages();
    let mut last = pages.pop().unwrap();
    let n = usize::from(last[26]);
    last[26] += 1;
    last.insert(27 + n, 0);
    pages.push(seal(last));
    let out = assert_plays_open(&pages.concat());
    assert_eq!(out, play_whole(StreamFormat::Vorbis, OGG).0);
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
    assert_eq!(fed.room(), Some(7));
    assert_eq!(fed.needed([&b, &[], &[]]), Some(200));
    fed.feed(&b[..2]);
    assert_eq!(fed.room(), Some(5));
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

/// An ID3v2 tag of `size` bytes after its header, with a footer when `footer`.
fn id3(size: u8, footer: bool) -> Vec<u8> {
    let mut t = b"ID3\x04\0".to_vec();
    t.push(if footer { 0x10 } else { 0 });
    t.extend([0, 0, 0, size]);
    t.resize(10 + usize::from(size) + if footer { 10 } else { 0 }, 0);
    t
}

#[test]
fn an_id3_tag_before_the_first_adts_frame_is_skipped() {
    let frame = adts(300, false);
    for tag in [id3(20, false), id3(20, true)] {
        let stream = [&tag[..], &frame].concat();
        assert_eq!(
            Frames::default().needed([&stream, &[], &[]]),
            Some(stream.len())
        );
    }
    let stream = [&id3(100, false)[..], ADTS].concat();
    let (out, ev) = open_tail(StreamFormat::Aac, &stream);
    assert_clean("adts", &ev);
    assert_eq!(out, play_whole(StreamFormat::Aac, ADTS).0);
}

/// A syncword followed by a sample rate out of the table: the reader fails on it.
const FALSE_HEADER: [u8; 7] = [0xFF, 0xF1, 0x40 | 13 << 2, 0x80, 0x25, 0x9F, 0xFC];

#[test]
fn a_false_adts_header_skips_to_the_next_frame() {
    assert_eq!(
        Frames::default().needed([&FALSE_HEADER, &adts(300, false), &[]]),
        None
    );
    let stream = [&ADTS.repeat(2)[..], &FALSE_HEADER, &ADTS.repeat(2)].concat();
    // Paced: once the walk is lost, the codec's worst case holds the next packet whole.
    let (_, out, ev) = paced(StreamFormat::Aac, &stream);
    assert_clean("adts", &ev);
    assert_eq!(out, play_whole(StreamFormat::Aac, &ADTS.repeat(4)).0);
}

#[test]
fn a_radio_joined_inside_a_frame_still_skips_a_false_header() {
    // The tail of a frame: the walk is lost from the first byte.
    let first =
        usize::from(ADTS[3] & 3) << 11 | usize::from(ADTS[4]) << 3 | usize::from(ADTS[5] >> 5);
    let stream = [
        &ADTS[first / 2..first],
        &ADTS[first..],
        ADTS,
        &FALSE_HEADER,
        &ADTS.repeat(2),
    ]
    .concat();
    let (_, out, ev) = paced(StreamFormat::Aac, &stream);
    assert_clean("adts", &ev);
    assert!(out.len() > play_whole(StreamFormat::Aac, &ADTS.repeat(2)).0.len());
    assert_eq!(out, play_whole(StreamFormat::Aac, &stream).0);
}

#[test]
fn a_false_adts_header_with_no_payload_does_not_end_the_stream() {
    let mut empty = adts(7, false);
    empty[2] = 0x40 | 4 << 2;
    let mut fed = Frames::default();
    fed.feed(&empty);
    assert_eq!(fed.room(), None);
    let stream = [&ADTS.repeat(2)[..], &empty, &ADTS.repeat(2)].concat();
    let (_, out, ev) = paced(StreamFormat::Aac, &stream);
    assert_clean("adts", &ev);
    assert!(out.len() >= play_whole(StreamFormat::Aac, &ADTS.repeat(4)).0.len());
    assert_eq!(out, play_whole(StreamFormat::Aac, &stream).0);
}

#[test]
fn a_false_adts_header_with_several_blocks_skips_to_the_next_frame() {
    // A valid rate, but two raw data blocks: symphonia answers Unsupported, not DecodeError.
    let mut false_header = FALSE_HEADER;
    false_header[2] = 0x40 | 4 << 2;
    false_header[6] = 0xFD;
    assert_eq!(
        Frames::default().needed([&false_header, &adts(300, false), &[]]),
        None
    );
    let stream = [&ADTS.repeat(2)[..], &false_header, &ADTS.repeat(2)].concat();
    let (_, out, ev) = paced(StreamFormat::Aac, &stream);
    assert_clean("adts", &ev);
    assert_eq!(out, play_whole(StreamFormat::Aac, &ADTS.repeat(4)).0);
}

#[cfg(feature = "opus")]
mod opus {
    use symphonia::core::codecs::audio::AudioCodecParameters;
    use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;

    use super::*;
    use crate::tests::codecs::OPUS;
    use crate::tests::opus::pages;

    /// Several chains, so that the output plays and the ring runs low before the end.
    fn radio() -> Vec<Vec<u8>> {
        (0..4).flat_map(|_| pages(OPUS)).collect()
    }

    #[test]
    fn an_ogg_opus_radio_announced_as_vorbis_plays_as_opus() {
        let stream = OPUS.repeat(4);
        let (first, out, ev) = paced(StreamFormat::Vorbis, &stream);
        assert_clean("opus as o", &ev);
        assert_eq!((first, out), {
            let (first, out, _) = paced(StreamFormat::Opus, &stream);
            (first, out)
        });
        // The walk bounds the wait: sound comes with the first chain, not at the end.
        assert!(
            first.is_some_and(|f| f <= OPUS.len() + STEP),
            "no sound before {first:?}"
        );
    }

    /// The Opus fixture under serial 9, its audio pages repeated until it holds `len` bytes,
    /// with no last page.
    fn long_chain(len: usize) -> Vec<u8> {
        let pages = pages(OPUS);
        let (head, audio) = pages[..pages.len() - 1].split_at(2);
        let mut chain = head.to_vec();
        let mut size = 0;
        for (n, p) in audio.iter().cycle().enumerate() {
            if size >= len {
                break;
            }
            let mut p = p.clone();
            p[6..14].copy_from_slice(&(2880 * u64::try_from(n + 1).unwrap()).to_le_bytes());
            p[18..22].copy_from_slice(&u32::try_from(n + 2).unwrap().to_le_bytes());
            chain.push(p);
            size += chain.last().map_or(0, Vec::len);
        }
        chain.into_iter().flat_map(|p| serial(p, 9)).collect()
    }

    #[test]
    fn a_chain_whose_first_page_a_cut_page_swallowed_still_sounds() {
        // The last page of the first chain loses 100 bytes and covers the next first page.
        let whole = pages(OPUS);
        let before = whole[..whole.len() - 1].concat();
        let cut = &OPUS[..OPUS.len() - 100];
        let next = long_chain(200 * 1024);
        let stream = [cut, &next].concat();
        let played = play_whole(StreamFormat::Opus, &before).0.len();
        let (first, out, ev) =
            paced_in(512 * 1024, played, StreamFormat::Opus, stream.chunks(STEP));
        assert_clean("opus", &ev);
        assert_eq!(
            out,
            play_whole(StreamFormat::Opus, &[&before[..], &next].concat()).0
        );
        // Lost, the walk leaves the wait to the stereo Opus packet bound, well below the
        // ring's half that would otherwise hold the second chain to the end of the stream.
        // The output, starved meanwhile, then waits for restart_ms of it.
        let mut params = AudioCodecParameters::new();
        params.for_codec(CODEC_ID_OPUS);
        let bound = crate::decode::packet_bound(&params, 2, 48_000);
        let last = pages(&next).pop().unwrap();
        let frames = usize::try_from(u64::from_le_bytes(last[6..14].try_into().unwrap())).unwrap();
        let restart = usize::try_from(EngineConfig::default().restart_ms).unwrap();
        let restart = next.len() * 48 * restart / frames;
        assert!(
            first.is_some_and(|f| f <= cut.len() + bound + restart + STEP),
            "second chain silent until {first:?}"
        );
    }

    #[test]
    fn the_decoder_stops_a_walk_among_other_pages_at_its_codec_bound() {
        use std::io::Write;

        use crate::decode::{Decoder, Progress, Shared};

        let whole = pages(OPUS);
        let (mut p, c) = stream_ring(512 * 1024);
        p.write_all(&whole[..whole.len() - 1].concat()).unwrap();
        let ring = c.view();
        let mut d = Decoder::open(StreamFormat::Opus, &Shared::new(c))
            .unwrap()
            .unwrap();
        let mut out = Vec::new();
        for _ in 0..whole.len() * 8 {
            if ring.available() < d.packet_bound().unwrap() {
                break;
            }
            assert!(matches!(d.decode(&mut out), Ok(Progress::Samples)));
        }
        assert_eq!(ring.available(), 0);
        let mut bad = page(0, &[30]);
        bad[27 + 1 + 5] ^= 1;
        let mut params = AudioCodecParameters::new();
        params.for_codec(CODEC_ID_OPUS);
        let bound = crate::decode::packet_bound(&params, 2, 48_000);
        // The next chain past more than the bound of pages of another stream.
        let other = serial(page(0, &[200]), 9);
        let far = other.repeat(bound / other.len() + 100);
        let tail = [&bad[..], &far, &whole.concat()].concat();
        p.write_all(&tail).unwrap();
        assert_eq!(d.packet_bound(), Ok(bound));
    }

    #[test]
    fn a_page_whose_lacing_is_damaged_costs_its_packets_not_the_radio() {
        let mut pages = radio();
        let at = pages.len() - 3;
        let body = 27 + usize::from(pages[at][26]);
        // Longer by 40 bytes: the walk takes the start of the next page with it.
        let l = (27..body).rev().find(|&i| pages[at][i] < 200).unwrap();
        pages[at][l] += 40;
        let stream = pages.concat();
        let (_, out, ev) = paced_by(StreamFormat::Opus, pages.iter().map(Vec::as_slice));
        assert_clean("opus", &ev);
        assert_eq!(out, play_whole(StreamFormat::Opus, &stream).0);
        let packets = pages[at][27..body].iter().filter(|&&l| l < 255).count();
        let full = play_whole(StreamFormat::Opus, &radio().concat()).0;
        assert_eq!(full.len() - out.len(), packets * 960 * 2);
    }

    #[test]
    fn a_page_whose_crc_fails_costs_its_packets_not_the_radio() {
        let mut pages = radio();
        let at = pages.len() - 3;
        let body = 27 + usize::from(pages[at][26]);
        pages[at][body + 1] ^= 0x55;
        let stream = pages.concat();
        let chunks = pages.iter().map(Vec::as_slice);
        let (_, out, ev) = paced_by(StreamFormat::Opus, chunks);
        assert_clean("opus", &ev);
        assert_eq!(out, play_whole(StreamFormat::Opus, &stream).0);
        // The pages past it play: only the bad page's packets are missing, 20 ms of stereo
        // each.
        let packets = pages[at][27..body].iter().filter(|&&l| l < 255).count();
        assert!(packets > 0);
        let full = play_whole(StreamFormat::Opus, &radio().concat()).0;
        assert_eq!(full.len() - out.len(), packets * 960 * 2);
    }
}
