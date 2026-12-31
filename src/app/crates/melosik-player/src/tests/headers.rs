use std::io::{Cursor, Read};
use std::time::Duration;

use super::codecs::{AAC_M4A, on_a_ring};
use super::levels::{FLAC, M4A, OGG, STEPS, STEPS_MP3, levels, refused};
use super::mp4::M4a;
use super::{AIFF, WAV, play_whole};
use melosik_core::StreamFormat;

use crate::headers::Headers;
use crate::ogg::crc;

fn filtered(file: &[u8]) -> std::io::Result<Vec<u8>> {
    let (_, mut headers) = Headers::open(Cursor::new(file))?;
    let mut out = Vec::new();
    headers.read_to_end(&mut out)?;
    Ok(out)
}

fn block(kind: u8, len: usize) -> Vec<u8> {
    let mut b = vec![kind];
    b.extend_from_slice(&(len as u32).to_be_bytes()[1..]);
    b.extend(vec![0xa5; len]);
    b
}

/// `file` with a picture and tags between its first block and the others.
fn flac_with_picture(len: usize) -> Vec<u8> {
    let mut f = FLAC[..42].to_vec();
    f.extend(block(6, len));
    f.extend(block(4, 100));
    f.extend_from_slice(&FLAC[42..]);
    f
}

#[test]
fn the_pictures_and_tags_of_a_flac_become_padding() {
    let file = flac_with_picture(100_000);
    let out = filtered(&file).unwrap();
    assert_eq!(out.len(), file.len());
    assert_eq!(out[..42], file[..42]);
    assert_eq!(out[42], 1);
    assert_eq!(out[42 + 4 + 100_000], 1);
    assert_eq!(levels(&file, STEPS).unwrap(), levels(FLAC, STEPS).unwrap());
}

#[test]
fn a_flac_without_its_header_or_with_blocks_too_large_is_refused() {
    let mut file = FLAC.to_vec();
    file[4] = 4;
    assert_eq!(refused(&file, STEPS), "FLAC header not valid");
    let mut file = FLAC.to_vec();
    // 65535 samples, on the two channels of the file.
    file[10..12].fill(0xff);
    assert!(refused(&file, STEPS).contains("65535 samples on 2 channels"));
}

#[test]
fn the_tags_before_the_audio_are_skipped() {
    let mut tag = b"ID3\x04\0\x10\0\0\x02\0".to_vec();
    // 256 bytes and the footer, then the padding some taggers leave.
    tag.extend(vec![0xff; 256 + 10]);
    let mut file = tag.clone();
    file.extend_from_slice(&tag);
    file.extend([0; 7]);
    file.extend_from_slice(STEPS_MP3);
    let bare = filtered(STEPS_MP3).unwrap();
    assert_eq!(filtered(&file).unwrap(), bare);
}

#[test]
fn the_chunks_a_pcm_file_does_not_need_are_renamed() {
    let mut wav = WAV[..12].to_vec();
    wav.extend_from_slice(b"LIST\x03\0\0\0abc\0");
    wav.extend_from_slice(&WAV[12..]);
    let out = filtered(&wav).unwrap();
    assert_eq!(&out[12..16], b"JUNK");
    assert_eq!(out[16..], wav[16..]);
    let mut aiff = AIFF[..12].to_vec();
    aiff.extend_from_slice(b"ID3 \0\0\0\x03abc\0");
    aiff.extend_from_slice(&AIFF[12..]);
    let out = filtered(&aiff).unwrap();
    // The file has a comment of its own.
    assert_eq!(&aiff[24..28], b"COMT");
    aiff[12..16].copy_from_slice(b"JUNK");
    aiff[24..28].copy_from_slice(b"JUNK");
    assert_eq!(out, aiff);
}

#[test]
fn a_pcm_description_too_long_is_refused() {
    let mut wav = WAV[..12].to_vec();
    wav.extend_from_slice(b"fmt \0\x20\0\0");
    wav.extend(vec![0; 0x2000]);
    assert!(refused(&wav, STEPS).contains("8192 bytes"));
}

/// Offset of the first box `name`, from its size.
fn at(file: &[u8], name: &[u8; 4]) -> usize {
    file.windows(4).position(|w| w == name).unwrap() - 4
}

#[test]
fn the_tags_of_an_mp4_are_hidden_from_the_reader() {
    let moov = at(M4A, b"moov");
    let udta = at(M4A, b"udta");
    assert!(udta > moov);
    let out = filtered(M4A).unwrap();
    assert_eq!(out.len(), M4A.len());
    assert_eq!(&out[udta + 4..udta + 8], crate::mp4::TAGS);
    let changed = |i: usize| out[i..i + 4] != M4A[i..i + 4];
    for name in [
        b"mvhd", b"tkhd", b"stsd", b"stts", b"stsc", b"stsz", b"stco",
    ] {
        assert!(!changed(at(M4A, name) + 4));
    }
}

#[test]
fn an_mp4_with_its_header_at_the_end_is_refused_before_the_audio() {
    let end = include_bytes!("../../tests/fixtures/sine-moov-end.m4a");
    assert_eq!(refused(end, STEPS), "MP4 header after the audio");
}

#[test]
fn an_mp4_with_fragments_or_a_lying_box_is_refused() {
    let moov = at(M4A, b"moov");
    let mut file = M4A[..moov].to_vec();
    file.extend_from_slice(b"\0\0\0\x08moof");
    assert_eq!(refused(&file, STEPS), "MP4 in fragments");
    let mut file = M4A.to_vec();
    file[moov..moov + 4].copy_from_slice(&[0; 4]);
    file[moov + 4..moov + 8].copy_from_slice(b"mvhd");
    assert_eq!(refused(&file, STEPS), "MP4 box not valid");
}

#[test]
fn a_box_with_a_64_bit_size_is_followed() {
    let moov = at(M4A, b"moov");
    let mut file = M4A[..moov].to_vec();
    file.extend_from_slice(b"\0\0\0\x01skip\0\0\0\0\0\0\0\x14abcd");
    file.extend_from_slice(&M4A[moov..]);
    let out = filtered(&file).unwrap();
    assert_eq!(&out[moov + 4..moov + 8], b"free");
    assert_eq!(&out[moov + 24..moov + 28], b"moov");
    let mut file = M4A[..moov].to_vec();
    file.extend_from_slice(b"\0\0\0\x01stts\xff\xff\xff\xff\xff\xff\xff\xff");
    assert_eq!(refused(&file, STEPS), "MP4 tables too large");
}

#[test]
fn an_mp4_sample_too_large_is_refused() {
    let stsz = at(M4A, b"stsz");
    let mut file = M4A.to_vec();
    // The size of all samples, then that of the tenth one.
    file[stsz + 12..stsz + 16].copy_from_slice(&0x0010_0000_u32.to_be_bytes());
    assert_eq!(refused(&file, STEPS), "MP4 sample of 1048576 bytes");
    let mut file = M4A.to_vec();
    let tenth = stsz + 20 + 4 * 9;
    file[tenth..tenth + 4].copy_from_slice(&0x0010_0000_u32.to_be_bytes());
    assert_eq!(refused(&file, STEPS), "MP4 sample of 1048576 bytes");
}

#[test]
fn an_mp4_sample_is_let_through_up_to_its_limit() {
    let stsz = at(M4A, b"stsz");
    for field in [stsz + 12, stsz + 20 + 4 * 9] {
        let sized = |size: u32| {
            let mut file = M4A.to_vec();
            file[field..field + 4].copy_from_slice(&size.to_be_bytes());
            filtered(&file).map_err(|e| e.to_string())
        };
        assert!(sized(131_072).is_ok());
        assert_eq!(sized(131_073).unwrap_err(), "MP4 sample of 131073 bytes");
    }
}

#[test]
fn the_tables_of_an_mp4_are_let_through_up_to_their_limit() {
    let brand = u32::from_be_bytes(M4A[..4].try_into().unwrap());
    let sized = |tables: u32| {
        let mut file = M4A[..at(M4A, b"moov")].to_vec();
        file.extend_from_slice(&(tables - brand).to_be_bytes());
        file.extend_from_slice(b"stts");
        filtered(&file).map_err(|e| e.to_string())
    };
    assert!(sized(2_097_152).is_ok());
    assert_eq!(sized(2_097_153).unwrap_err(), "MP4 tables too large");
}

/// An AAC file at 44.1 kHz with the tables of `minutes`, cut after ten samples of its audio.
fn tables_of(minutes: usize) -> Vec<u8> {
    let mut file = M4a::of(AAC_M4A);
    let audio = file.samples[..10].concat();
    let count = minutes * 60 * 44_100 / 1024;
    file.samples = file.samples.iter().copied().cycle().take(count).collect();
    [file.head(0), audio].concat()
}

#[test]
fn an_mp4_of_ninety_minutes_has_its_levels_and_plays() {
    let file = tables_of(90);
    assert!(file.len() > 900_000);
    assert_eq!(filtered(&file).unwrap(), file);
    let got = levels(&file, Duration::from_millis(232)).unwrap();
    assert!(got.levels()[32..].iter().all(|v| *v > 100), "{got:?}");
    let (out, ev) = play_whole(StreamFormat::Aac, &file);
    assert_eq!(out.len(), 2 * 10 * 1024, "{ev:?}");
}

#[test]
fn an_mp4_longer_than_its_bound_has_no_levels() {
    let why = filtered(&tables_of(240)).unwrap_err().to_string();
    assert_eq!(why, "MP4 tables too large");
}

#[test]
fn an_mp4_table_that_lies_about_its_count_is_refused() {
    for name in [b"stts", b"stsc", b"stsz", b"stco"] {
        let mut file = M4a::of(AAC_M4A).whole();
        let count = at(&file, name) + if name == b"stsz" { 16 } else { 12 };
        file[count..count + 4].copy_from_slice(&[0xff; 4]);
        refused(&file, STEPS);
        assert!(on_a_ring(256 * 1024, StreamFormat::Aac, &file).is_err());
    }
}

struct Page {
    head: Vec<u8>,
    lacing: Vec<u8>,
    body: Vec<u8>,
}

fn pages(mut file: &[u8]) -> Vec<Page> {
    let mut all = Vec::new();
    while !file.is_empty() {
        assert_eq!(&file[..4], b"OggS");
        let n = usize::from(file[26]);
        let lacing = file[27..27 + n].to_vec();
        let len: usize = lacing.iter().map(|n| usize::from(*n)).sum();
        let mut whole = file[..27 + n + len].to_vec();
        let sum = u32::from_le_bytes(whole[22..26].try_into().unwrap());
        whole[22..26].fill(0);
        assert_eq!(crc(0, &whole), sum, "page {}", all.len());
        all.push(Page {
            head: file[..27].to_vec(),
            lacing,
            body: file[27 + n..27 + n + len].to_vec(),
        });
        file = &file[27 + n + len..];
    }
    all
}

fn page(flags: u8, serial: u8, sequence: u8, lacing: &[u8], body: &[u8]) -> Vec<u8> {
    let mut p = b"OggS\0".to_vec();
    p.push(flags);
    p.extend([0; 8]);
    p.extend([serial, 0, 0, 0, sequence, 0, 0, 0, 0, 0, 0, 0]);
    p.push(lacing.len() as u8);
    p.extend_from_slice(lacing);
    p.extend_from_slice(body);
    let sum = crc(0, &p);
    p[22..26].copy_from_slice(&sum.to_le_bytes());
    p
}

#[test]
fn the_comments_of_an_ogg_are_emptied() {
    let before = pages(OGG);
    let after = pages(&filtered(OGG).unwrap());
    assert_eq!(after.len(), before.len());
    assert_eq!(after[0].body, before[0].body);
    let first = before[1].lacing.iter().position(|n| *n < 255).unwrap() + 1;
    let comment: usize = before[1].lacing[..first]
        .iter()
        .map(|n| usize::from(*n))
        .sum();
    assert_eq!(after[1].lacing[0], 16);
    assert_eq!(after[1].lacing[1..], before[1].lacing[first..]);
    assert_eq!(&after[1].body[..8], b"\x03vorbis\0");
    assert_eq!(after[1].body[16..], before[1].body[comment..]);
    assert_eq!(after[2].body, before[2].body);
}

#[test]
fn a_comment_over_several_pages_leaves_them_empty() {
    let mut file = page(2, 1, 0, &[30], b"\x01vorbis                       ");
    file.extend(page(0, 1, 1, &[255; 255], &vec![3; 255 * 255]));
    file.extend(page(1, 1, 2, &[255; 255], &vec![3; 255 * 255]));
    file.extend(page(1, 1, 3, &[9, 5], b"123456789setup"));
    file.extend(page(4, 1, 4, &[4], b"tail"));
    let out = pages(&filtered(&file).unwrap());
    let bodies: Vec<&[u8]> = out.iter().map(|p| p.body.as_slice()).collect();
    assert_eq!(bodies[1..3], [b"", b""]);
    assert_eq!(bodies[3], b"\x03vorbis\0\0\0\0\0\0\0\0\x01setup");
    assert_eq!(bodies[4], b"tail");
    assert!(out[1..4].iter().all(|p| p.head[5] == 0));
    let order: Vec<u8> = out.iter().map(|p| p.head[18]).collect();
    assert_eq!(order, [0, 1, 2, 3, 4]);
}

#[test]
fn an_ogg_packet_too_large_or_a_lost_page_is_refused() {
    let mut file = page(2, 1, 0, &[8], b"whatever");
    for n in 1..4 {
        file.extend(page(
            u8::from(n > 1),
            1,
            n,
            &[255; 255],
            &vec![3; 255 * 255],
        ));
    }
    assert_eq!(
        filtered(&file).unwrap_err().to_string(),
        "Ogg packet too large"
    );
    let mut file = page(2, 1, 0, &[8], b"whatever");
    file.extend([7; 40]);
    assert_eq!(
        filtered(&file).unwrap_err().to_string(),
        "Ogg page not where it should be"
    );
}

#[test]
fn a_header_cut_short_ends_there() {
    for file in [FLAC, M4A, OGG, WAV] {
        for len in [13, 27, 30, 41, 60, 90, 200] {
            // A cut may be refused, but never adds bytes nor fails to end.
            if let Ok(out) = filtered(&file[..len]) {
                assert!(out.len() <= len);
            }
        }
    }
}

#[test]
fn a_file_that_ends_inside_a_header_is_passed_to_its_end() {
    let moov = at(M4A, b"moov");
    let mut long = M4A[..moov].to_vec();
    long.extend_from_slice(b"\0\0\0\x01skip\0\0\0\0");
    let page = OGG[4..].windows(4).position(|w| w == b"OggS").unwrap() + 4;
    for cut in [
        &FLAC[..44],
        &WAV[..16],
        &M4A[..moov + 4],
        &long,
        &M4A[..at(M4A, b"stsz") + 10],
        &OGG[..page + 20],
        &OGG[..page + 27],
    ] {
        assert_eq!(filtered(cut).unwrap().len(), cut.len());
    }
}

#[test]
fn an_empty_read_takes_nothing() {
    let (_, mut headers) = Headers::open(Cursor::new(WAV)).unwrap();
    assert_eq!(headers.read(&mut []).unwrap(), 0);
    let mut out = Vec::new();
    headers.read_to_end(&mut out).unwrap();
    assert_eq!(out.len(), WAV.len());
}
