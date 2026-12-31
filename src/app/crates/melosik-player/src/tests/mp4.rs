//! MP4 files built around the audio of a fixture, and what LMS sends of them after a seek.

use std::io::Read;

use super::codecs::AAC_M4A;
use crate::aac::CORE_FRAME;
use crate::mp4::{Header, Track, taken};

pub(super) fn boxed(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let len = u32::try_from(body.len() + 8).unwrap();
    [&len.to_be_bytes(), &name[..], body].concat()
}

fn words(w: &[usize]) -> Vec<u8> {
    w.iter()
        .flat_map(|n| u32::try_from(*n).unwrap().to_be_bytes())
        .collect()
}

/// The first box `name` of `file`, its header included.
fn found<'a>(file: &'a [u8], name: &[u8; 4]) -> &'a [u8] {
    let at = file.windows(4).position(|w| w == name).unwrap() - 4;
    let len = u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
    &file[at..at + len as usize]
}

fn be32(b: &[u8]) -> usize {
    u32::from_be_bytes(b[..4].try_into().unwrap()) as usize
}

const PER_CHUNK: usize = 4;

#[derive(Clone)]
pub(super) struct M4a<'a> {
    pub file: &'a [u8],
    pub samples: Vec<&'a [u8]>,
    /// Length of every sample but the last.
    pub delta: usize,
    pub last: usize,
    /// Start of the edit list, in samples of audio.
    pub edit: Option<usize>,
    /// Value of `iTunSMPB`.
    pub tag: Option<String>,
    /// The tags before the tracks.
    pub tag_first: bool,
    /// An `ilst` without a tag.
    pub empty_ilst: bool,
    /// Empty `free` boxes before the audio.
    pub empty: usize,
    /// Bytes of the `mdat` before the first chunk.
    pub before: usize,
    /// Bytes of a track of text whose only chunk comes first.
    pub other: usize,
    pub co64: bool,
}

impl<'a> M4a<'a> {
    /// The audio of `file`, whose samples follow one another, and nothing on its edges.
    pub(super) fn of(file: &'a [u8]) -> Self {
        let sizes = &found(file, b"stsz")[20..];
        let mut audio = &file[be32(&found(file, b"stco")[16..])..];
        let mut samples = Vec::new();
        for size in sizes.chunks(4) {
            let (sample, rest) = audio.split_at(be32(size));
            samples.push(sample);
            audio = rest;
        }
        let delta = be32(&found(file, b"stts")[20..]);
        Self {
            file,
            samples,
            delta,
            last: delta,
            edit: None,
            tag: None,
            tag_first: false,
            empty_ilst: false,
            empty: 0,
            before: 0,
            other: 0,
            co64: false,
        }
    }

    pub(super) fn whole(&self) -> Vec<u8> {
        [self.head(0), self.audio(0)].concat()
    }

    /// The stream sent from sample `from`: tables cut and nothing else rewritten, boxes without
    /// a content left out while the offsets and the sizes of their parents count them.
    pub(super) fn sought(&self, from: usize) -> Vec<u8> {
        let mut head = self.head(from);
        for empty in [b"\0\0\0\x08free", b"\0\0\0\x08ilst"] {
            while let Some(at) = head.windows(8).position(|w| w == empty) {
                head.drain(at..at + 8);
            }
        }
        [head, self.audio(from)].concat()
    }

    fn audio(&self, from: usize) -> Vec<u8> {
        let mut audio = vec![0x55; self.before + self.other];
        audio.extend(self.samples[from..].concat());
        audio
    }

    /// Everything before the audio, the header of the `mdat` included.
    pub(super) fn head(&self, from: usize) -> Vec<u8> {
        let len = self.boxes(from, 0).len();
        let mut head = self.boxes(from, len + 8);
        let audio = self.before + self.other + self.samples.iter().map(|s| s.len()).sum::<usize>();
        head.extend(words(&[audio + 8]));
        head.extend(b"mdat");
        head
    }

    fn boxes(&self, from: usize, audio: usize) -> Vec<u8> {
        let mut tracks = Vec::new();
        if self.other > 0 {
            tracks.extend(self.text(audio + self.before));
        }
        tracks.extend(self.sound(from, audio + self.before + self.other));
        let mut udta = Vec::new();
        let mut ilst = Vec::new();
        if let Some(value) = &self.tag {
            let field = |name: &[u8; 4], text: &[u8]| boxed(name, &[&[0; 4], text].concat());
            ilst = boxed(
                b"----",
                &[
                    field(b"mean", b"com.apple.iTunes"),
                    field(b"name", b"iTunSMPB"),
                    boxed(b"data", &[&words(&[1, 0]), value.as_bytes()].concat()),
                ]
                .concat(),
            );
        }
        if self.tag.is_some() || self.empty_ilst {
            let handler = boxed(b"hdlr", b"\0\0\0\0\0\0\0\0mdirappl\0\0\0\0\0\0\0\0\0");
            let meta = [&[0; 4], &handler[..], &boxed(b"ilst", &ilst)].concat();
            udta = boxed(b"udta", &boxed(b"meta", &meta));
        }
        let mut moov = [found(self.file, b"mvhd"), &tracks, &udta];
        if self.tag_first {
            moov.swap(1, 2);
        }
        let mut out = found(self.file, b"ftyp").to_vec();
        out.extend(boxed(b"moov", &moov.concat()));
        out.extend(boxed(b"free", &[]).repeat(self.empty));
        out
    }

    fn sound(&self, from: usize, audio: usize) -> Vec<u8> {
        let total = self.delta * (self.samples.len() - 1) + self.last;
        let rate = be32(&found(self.file, b"mdhd")[20..]);
        let left = &self.samples[from..];
        let mut chunks = vec![0];
        let mut at = audio;
        for (i, sample) in left.iter().enumerate() {
            if i % PER_CHUNK == 0 {
                chunks.push(at);
                chunks[0] += 1;
            }
            at += sample.len();
        }
        let offsets = if self.co64 {
            let wide: Vec<usize> = chunks[1..].iter().flat_map(|at| [0, *at]).collect();
            boxed(b"co64", &words(&[&[0, chunks[0]], &wide[..]].concat()))
        } else {
            boxed(b"stco", &words(&[&[0], &chunks[..]].concat()))
        };
        let mut runs = vec![0, 1, 1, PER_CHUNK, 1];
        if !left.len().is_multiple_of(PER_CHUNK) {
            runs[1] = 2;
            runs.extend([chunks[0], left.len() % PER_CHUNK, 1]);
        }
        let mut sizes = vec![0, 0, left.len()];
        sizes.extend(left.iter().map(|s| s.len()));
        let stbl = [
            found(self.file, b"stsd").to_vec(),
            boxed(
                b"stts",
                &words(&[0, 2, left.len() - 1, self.delta, 1, self.last]),
            ),
            boxed(b"stsc", &words(&runs)),
            boxed(b"stsz", &words(&sizes)),
            offsets,
        ]
        .concat();
        let minf = [found(self.file, b"smhd").to_vec(), boxed(b"stbl", &stbl)].concat();
        let mdia = [
            boxed(b"mdhd", &words(&[0, 0, 0, rate, total, 0x55c4_0000])),
            found(self.file, b"hdlr").to_vec(),
            boxed(b"minf", &minf),
        ]
        .concat();
        let mut trak = found(self.file, b"tkhd").to_vec();
        if let Some(start) = self.edit {
            let list = words(&[0, 1, total - start, start, 0x1_0000]);
            trak.extend(boxed(b"edts", &boxed(b"elst", &list)));
        }
        trak.extend(boxed(b"mdia", &mdia));
        boxed(b"trak", &trak)
    }

    /// A track of one sample of text, as the chapters of a book.
    fn text(&self, at: usize) -> Vec<u8> {
        let mut tkhd = found(self.file, b"tkhd").to_vec();
        tkhd[20..24].copy_from_slice(&9u32.to_be_bytes());
        let mut entry = vec![0; 8];
        entry[7] = 1;
        entry.extend([0; 43]);
        let stbl = [
            boxed(b"stsd", &[words(&[0, 1]), boxed(b"text", &entry)].concat()),
            boxed(b"stts", &words(&[0, 1, 1, 1000])),
            boxed(b"stsc", &words(&[0, 1, 1, 1, 1])),
            boxed(b"stsz", &words(&[0, self.other, 1])),
            boxed(b"stco", &words(&[0, 1, at])),
        ]
        .concat();
        let mdia = [
            boxed(b"mdhd", &words(&[0, 0, 0, 1000, 1000, 0x55c4_0000])),
            boxed(b"hdlr", b"\0\0\0\0\0\0\0\0text\0\0\0\0\0\0\0\0\0\0\0\0\0"),
            boxed(b"minf", &boxed(b"stbl", &stbl)),
        ]
        .concat();
        boxed(b"trak", &[tkhd, boxed(b"mdia", &mdia)].concat())
    }
}

/// What symphonia is given of `bytes`, and what is told of the track.
fn read_through(bytes: &[u8]) -> (Vec<u8>, Option<Track>) {
    let (mut header, found) = Header::new(bytes);
    let mut out = Vec::new();
    let mut buf = [0; 7];
    loop {
        match header.read(&mut buf).unwrap() {
            0 => return (out, taken(&found)),
            n => out.extend_from_slice(&buf[..n]),
        }
    }
}

/// A file of one track, its boxes with their dates on 64 bits.
fn wide(id: usize, length: [usize; 2], times: &[usize]) -> Vec<u8> {
    told(id, length, times, &[], &[])
}

/// The same with a list of edits, and what follows the track.
fn told(id: usize, length: [usize; 2], times: &[usize], edits: &[usize], after: &[u8]) -> Vec<u8> {
    let v1 = 0x0100_0000;
    let stts = boxed(b"stts", &words(&[&[0, times.len() / 2], times].concat()));
    let mdia = [
        boxed(
            b"mdhd",
            &words(&[v1, 0, 0, 0, 0, 44_100, length[0], length[1], 0]),
        ),
        boxed(b"hdlr", b"\0\0\0\0\0\0\0\0soun\0\0\0\0\0\0\0\0\0\0\0\0\0"),
        boxed(b"minf", &boxed(b"stbl", &stts)),
    ]
    .concat();
    let tkhd = boxed(b"tkhd", &words(&[v1, 0, 0, 0, 0, id, 0]));
    let edts = boxed(b"edts", &boxed(b"elst", &words(edits)));
    let trak = boxed(b"trak", &[tkhd, edts, boxed(b"mdia", &mdia)].concat());
    [
        boxed(b"ftyp", b"M4A "),
        boxed(b"moov", &[&trak, after].concat()),
        boxed(b"mdat", b"audio"),
    ]
    .concat()
}

#[test]
fn the_long_forms_of_the_boxes_are_read() {
    let times = [3, 1024, 1, 500];
    let file = wide(7, [1, 0], &times);
    let (out, track) = read_through(&file);
    assert_eq!(out, file);
    let track = track.unwrap();
    assert_eq!((track.id, track.length), (7, 3 * 1024 + 500));
    assert_eq!(track.cut(), (1 << 32) - 3572);

    let (_, track) = read_through(&wide(7, [0xffff_ffff, 0xffff_ffff], &times));
    assert_eq!(track.unwrap().cut(), 0, "unknown length");
    let (_, track) = read_through(&wide(7, [0, 3572 + 1023], &times));
    assert_eq!(track.unwrap().cut(), 0, "less than a sample");
    let (_, track) = read_through(&wide(7, [0, 3572 + 1024], &times));
    assert_eq!(track.unwrap().cut(), 1024);
}

#[test]
fn a_table_of_times_longer_than_a_read_is_added_up() {
    let times: Vec<usize> = (0..3000).flat_map(|i| [2, 1000 + i % 2]).collect();
    let (_, track) = read_through(&wide(1, [0, 0], &times));
    assert_eq!(track.unwrap().length, 3000 * 2001);
}

#[test]
fn an_mdat_with_its_size_on_64_bits_is_given_its_lost_boxes_too() {
    let file = M4a {
        empty_ilst: true,
        // The room of the longer header, replaced below.
        before: 8,
        ..M4a::of(AAC_M4A)
    };
    let widen = |mut stream: Vec<u8>| {
        let at = stream.windows(4).position(|w| w == b"mdat").unwrap() - 4;
        let size = be32(&stream[at..]);
        stream[at..at + 4].copy_from_slice(&1u32.to_be_bytes());
        stream[at + 8..at + 16].copy_from_slice(&(size as u64).to_be_bytes());
        (stream, at)
    };
    let (sought, at) = widen(file.sought(4));
    let (out, track) = read_through(&sought);
    assert!(track.is_some());
    assert_eq!(out[..at], sought[..at]);
    assert_eq!(&out[at..at + 8], b"\0\0\0\x08free");
    assert_eq!(out[at + 8..], sought[at..]);
    let (whole, _) = widen(file.whole());
    assert_eq!(read_through(&whole).0, whole);
}

#[test]
fn what_is_no_such_header_goes_through_untouched() {
    let file = M4a {
        tag: Some(" 00000000 00000400 00000000 0000000000002C00".into()),
        edit: Some(1024),
        empty_ilst: true,
        empty: 1,
        ..M4a::of(AAC_M4A)
    }
    .sought(4);
    let head = file.windows(4).position(|w| w == b"mdat").unwrap() - 4;
    for cut in 0..head + 8 {
        let (out, track) = read_through(&file[..cut]);
        assert_eq!(out, file[..cut], "cut at {cut}");
        assert!(track.is_none(), "cut at {cut}");
    }

    let ftyp = boxed(b"ftyp", b"M4A ");
    let deep = (0..20).fold(boxed(b"mdat", &[]), |inner, _| boxed(b"moov", &inner));
    let brand = |name: &[u8; 4]| [&ftyp[..], &boxed(name, &file[ftyp.len()..])].concat();
    for (what, stream) in [
        ("no brand", file[ftyp.len()..].to_vec()),
        ("too deep", [&ftyp[..], &deep].concat()),
        ("fragments", brand(b"moof")),
        (
            "shorter than its header",
            [&ftyp[..], b"\0\0\0\x07free", &file].concat(),
        ),
        (
            "longer than any file",
            [&ftyp[..], b"\0\0\0\x01free", &[0xff; 8], &file].concat(),
        ),
    ] {
        let (out, track) = read_through(&stream);
        assert_eq!(out, stream, "{what}");
        assert!(track.is_none(), "{what}");
    }
}

#[test]
fn a_header_whose_parents_lie_is_not_shifted() {
    let file = M4a {
        empty: 1,
        ..M4a::of(AAC_M4A)
    };
    let sought = file.sought(4);
    assert_ne!(read_through(&sought).0, sought);
    let moov = sought.windows(4).position(|w| w == b"moov").unwrap() - 4;
    let size = be32(&sought[moov..]);
    for more in [4, 16] {
        let mut stream = sought.clone();
        let size = u32::try_from(size + more).unwrap();
        stream[moov..moov + 4].copy_from_slice(&size.to_be_bytes());
        assert_eq!(read_through(&stream).0, stream, "{more} more");
    }
}

#[test]
fn a_quicktime_meta_is_passed_over() {
    let ftyp = boxed(b"ftyp", b"M4A ");
    let meta = boxed(b"meta", &boxed(b"hdlr", &[0; 24]));
    let audio = wide(2, [0, 0], &[1, 1024])[ftyp.len()..].to_vec();
    let stream = [ftyp, boxed(b"moov", &meta), audio].concat();
    let (out, track) = read_through(&stream);
    assert_eq!(out, stream);
    assert_eq!(track.unwrap().id, 2);
}

/// Ten packets of AAC, the last one short of 24 samples.
const TEN: [usize; 4] = [9, 1024, 1, 1000];

#[test]
fn the_start_of_the_edit_list_is_the_first_one_that_plays() {
    const NONE: usize = u32::MAX as usize;
    let v1 = 0x0100_0000;
    for (what, edits, start) in [
        ("one", vec![0, 1, 9000, 1024, 0x1_0000], 1024),
        (
            "after a silence",
            vec![0, 2, 500, NONE, 0x1_0000, 9000, 2112, 0x1_0000],
            2112,
        ),
        ("only a silence", vec![0, 1, 500, NONE, 0x1_0000], 0),
        ("no entry", vec![0, 0], 0),
        ("cut short", vec![0, 1, 9000, 1024], 0),
        ("on 64 bits", vec![v1, 1, 0, 9000, 0, 1024, 0x1_0000], 1024),
        (
            "a silence on 64 bits",
            vec![
                v1, 2, 0, 500, NONE, NONE, 0x1_0000, 0, 9000, 0, 1024, 0x1_0000,
            ],
            1024,
        ),
        ("beyond 32 bits", vec![v1, 1, 0, 9000, 1, 0, 0x1_0000], 0),
    ] {
        let file = told(1, [0, 10_216], &TEN, &edits, &[]);
        let (out, track) = read_through(&file);
        assert_eq!(out, file, "{what}");
        let music = track.unwrap().music(CORE_FRAME, 1);
        assert_eq!(music, Some(start..10_216), "{what}");
    }
}

#[test]
fn only_times_in_samples_of_the_decoder_tell_the_music() {
    let edits = [0, 1, 9000, 1000, 0x1_0000];
    for (what, times, music) in [
        ("a last packet cut", &TEN[..], Some(1000..10_216)),
        ("whole packets", &[10, 1024], Some(1000..10_240)),
        ("one packet", &[1, 1010], Some(1000..1010)),
        ("nothing left", &[1, 1000], None),
        ("half the rate of the output", &[10, 2048], None),
        ("half the rate and a last one cut", &[9, 2048, 1, 48], None),
        ("a time per second", &[10, 1], None),
        (
            "a short one in the middle",
            &[1, 1024, 1, 1000, 8, 1024],
            None,
        ),
        ("a short one at the start", &[1, 1000, 9, 1024], None),
        ("no packet", &[], None),
        (
            "more than there is time for",
            &[usize::from(u16::MAX), 0xffff_ffff, 0xffff_ffff, 0xffff_ffff],
            None,
        ),
    ] {
        let (_, track) = read_through(&told(1, [0, 0], times, &edits, &[]));
        assert_eq!(track.unwrap().music(CORE_FRAME, 1), music, "{what}");
    }
}

/// A packet gives twice the frames of its core.
const DOUBLED: u64 = 2 * CORE_FRAME;

#[test]
fn a_doubled_rate_is_counted_in_either_clock() {
    let edits = [0, 1, 9000, 1000, 0x1_0000];
    let heard = [9, 2048, 1, 2000];
    for (what, times, scale, music) in [
        ("the rate heard", &heard[..], 1, Some(1000..20_432)),
        ("the rate of the core", &TEN[..], 2, Some(2000..20_432)),
        ("one packet", &[1, 1010], 2, Some(2000..2020)),
        ("half of the rate heard, not told", &TEN[..], 1, None),
        ("twice the rate of the core", &heard[..], 2, None),
    ] {
        let (_, track) = read_through(&told(1, [0, 0], times, &edits, &[]));
        assert_eq!(track.unwrap().music(DOUBLED, scale), music, "{what}");
    }
    // What a seek took off counts in the same clock.
    let (_, track) = read_through(&told(
        1,
        [0, 10_216 + 1024],
        &TEN,
        &[0, 1, 9000, 1500, 0x1_0000],
        &[],
    ));
    assert_eq!(track.unwrap().music(DOUBLED, 2), Some(952..20_432));
    // A start this late is no priming.
    let late = [0, 1, 9000, 4 * 1024 + 1, 0x1_0000];
    let (_, track) = read_through(&told(1, [0, 0], &TEN, &late, &[]));
    assert_eq!(track.unwrap().music(DOUBLED, 2), Some(0..20_432));
}

#[test]
fn the_counts_of_itunes_are_taken_at_either_rate() {
    for (what, times, scale) in [
        ("the rate heard", [9, 2048, 1, 2000], 1),
        ("the rate of the core", TEN, 2),
    ] {
        for (at, tag, music) in [
            ("the core", " 0 5E1 28 21F7", 3010..20_400),
            ("the rate heard", " 0 BC2 50 43EE", 3010..20_400),
            ("no rate", " 0 5E1 28 FFFF", 0..20_432),
        ] {
            let text = [&[0; 8], tag.as_bytes()].concat();
            let tag = [boxed(b"name", b"\0\0\0\0iTunSMPB"), boxed(b"data", &text)].concat();
            let ilst = boxed(b"ilst", &boxed(b"----", &tag));
            let meta = boxed(b"meta", &[&[0; 4], &ilst[..]].concat());
            let file = told(1, [0, 0], &times, &[0, 0], &boxed(b"udta", &meta));
            let (_, track) = read_through(&file);
            assert_eq!(
                track.unwrap().music(DOUBLED, scale),
                Some(music),
                "{what}, {at}"
            );
        }
    }
}

#[test]
fn a_file_said_a_packet_longer_than_its_times_passes_for_a_sought_one() {
    let edits = [0, 1, 9000, 2112, 0x1_0000];
    for (more, start) in [(0, 2112), (1023, 2112), (1024, 1088), (2048, 64)] {
        let file = told(1, [0, 10_216 + more], &TEN, &edits, &[]);
        let (_, track) = read_through(&file);
        let music = track.unwrap().music(CORE_FRAME, 1);
        assert_eq!(music, Some(start..10_216), "{more}");
    }
}

#[test]
fn the_tag_of_itunes_is_found_among_the_others() {
    let field = |name: &[u8; 4], text: &[u8]| boxed(name, &[&[0; 4], text].concat());
    let data = |text: &[u8]| boxed(b"data", &[&[0; 8], text].concat());
    let counts = data(b" 00000000 00000840 00000028 0000000000001F98");
    let name = field(b"name", b"iTunSMPB");
    let mean = field(b"mean", b"com.apple.iTunes");
    let good = boxed(b"----", &[&mean[..], &name, &counts].concat());
    let norm = [&field(b"name", b"iTunNORM")[..], &data(b" 1 2 3 4 5")].concat();
    let mut overrun = [&name[..], &counts].concat();
    overrun[3] += 200;
    let (tagged, whole) = (Some(2112..10_200), Some(0..10_216));
    for (what, tags, music) in [
        ("alone", good.clone(), tagged.clone()),
        (
            "after another and before a third",
            [&boxed(b"----", &norm), &good[..], &boxed(b"----", &norm)].concat(),
            tagged.clone(),
        ),
        ("another", boxed(b"----", &norm), whole.clone()),
        (
            "a value before its name",
            boxed(b"----", &[&counts[..], &name].concat()),
            whole.clone(),
        ),
        ("no value", boxed(b"----", &name), whole.clone()),
        (
            "a value longer than its tag",
            boxed(b"----", &overrun),
            whole.clone(),
        ),
        (
            "a box shorter than its header",
            boxed(b"----", &[&boxed(b"name", b"")[..], &[0; 8]].concat()),
            whole.clone(),
        ),
        (
            "a value without its flags",
            boxed(b"----", &[&name[..], &boxed(b"data", b"")].concat()),
            whole.clone(),
        ),
        (
            "no text",
            boxed(b"----", &[&name[..], &data(&[0xff; 40])].concat()),
            whole.clone(),
        ),
    ] {
        let handler = boxed(b"hdlr", b"\0\0\0\0\0\0\0\0mdirappl\0\0\0\0\0\0\0\0\0");
        let meta = [&[0; 4], &handler[..], &boxed(b"ilst", &tags)].concat();
        let meta = boxed(b"meta", &meta);
        // QuickTime ends the user data with a zero.
        for end in [&[][..], &[0; 4]] {
            for around in [b"udta", crate::mp4::TAGS] {
                let udta = boxed(around, &[&meta[..], end].concat());
                let file = told(1, [0, 10_216], &TEN, &[0, 0], &udta);
                let (out, track) = read_through(&file);
                assert_eq!(out, file, "{what}");
                assert_eq!(track.unwrap().music(CORE_FRAME, 1), music, "{what}");
            }
        }
    }
}
