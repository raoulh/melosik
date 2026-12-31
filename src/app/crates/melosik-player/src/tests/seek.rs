//! Streams as LMS sends them after a seek, built from the fixtures the way its format modules
//! cut the file (`Slim/Formats/*.pm`, LMS 9.1.2).

use std::io::Write;

use melosik_core::{PcmParams, PlayerEvent, StreamFormat};
use melosik_hal::OutputFormat;
use melosik_testkit::fake::MemoryOutput;
use melosik_testkit::pcm;

use super::codecs::{AAC_M4A, ALAC, assert_sine, ends, opened};
use super::mp4::M4a;
use super::{AIFF, FLAC, MP3, MP3_32K, RAW, WAV, play_whole, rig, start};
use crate::decode::{Decoder, Shared};
use crate::flac::{self, Scan};
use crate::{EngineConfig, stream_ring};

const AAC_ADTS: &[u8] = include_bytes!("../../tests/fixtures/sine.aac");
const VORBIS: &[u8] = include_bytes!("../../tests/fixtures/sine.ogg");
const AAC_SOUGHT: &[u8] = include_bytes!("../../tests/fixtures/sine-aac-sought.m4a");
const ALAC_SOUGHT: &[u8] = include_bytes!("../../tests/fixtures/sine-alac-sought.m4a");

/// Offset of the first FLAC frame: past the marker and every metadata block.
fn first_frame(bytes: &[u8]) -> usize {
    let mut at = 4;
    loop {
        let last = bytes[at] & 0x80 != 0;
        let len = u32::from_be_bytes([0, bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
        at += 4 + len;
        if last {
            return at;
        }
    }
}

/// Offset and block size of the second frame of the FLAC fixture.
fn second_flac_frame() -> (usize, usize) {
    let first = first_frame(FLAC);
    let Ok(Scan::At(_, head)) = flac::find(FLAC, first) else {
        panic!("no first frame");
    };
    let Ok(Scan::At(at, _)) = flac::find(FLAC, first + 1) else {
        panic!("no second frame");
    };
    (at, head.block as usize)
}

fn assert_ended(what: &str, ev: &[PlayerEvent]) {
    assert_eq!(
        ev.last(),
        Some(&PlayerEvent::PlaybackEnded),
        "{what}: {ev:?}"
    );
}

#[test]
fn flac_sent_from_a_frame_plays_the_rest_bit_for_bit() {
    let (at, block) = second_flac_frame();
    let (out, ev) = play_whole(StreamFormat::Flac, &FLAC[at..]);
    assert_ended("flac", &ev);
    assert_eq!(out, pcm::s16le(RAW)[2 * block..]);
}

#[test]
fn flac_cut_inside_a_frame_resyncs_on_the_next_one() {
    let (at, block) = second_flac_frame();
    let (out, ev) = play_whole(StreamFormat::Flac, &FLAC[at - 100..]);
    assert_ended("flac", &ev);
    assert_eq!(out, pcm::s16le(RAW)[2 * block..]);
}

#[test]
fn flac_sent_from_a_frame_announces_the_format_of_its_header() {
    let (at, _) = second_flac_frame();
    assert_eq!(
        opened(StreamFormat::Flac, &FLAC[at..]),
        Ok(OutputFormat {
            rate: 44_100,
            channels: 2
        })
    );
}

fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |mut crc, &b| {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
        crc
    })
}

#[test]
fn flac_frames_that_leave_the_rate_to_the_streaminfo_are_refused() {
    // Fixed blocks of 4096, rate from the STREAMINFO, stereo, 16 bits, frame 0.
    let mut head = vec![0xFF, 0xF8, 0xC0, 0x18, 0x00];
    head.push(crc8(&head));
    head.extend_from_slice(&[0; 64]);
    let err = opened(StreamFormat::Flac, &head).unwrap_err();
    assert!(err.contains("STREAMINFO"), "{err}");
}

#[test]
fn a_flac_stream_without_any_frame_header_is_refused() {
    let err = opened(StreamFormat::Flac, &[0x55; 100]).unwrap_err();
    assert!(err.contains("no FLAC frame header in the stream"), "{err}");
    let err = opened(StreamFormat::Flac, &vec![0x55; 70_000]).unwrap_err();
    assert!(err.contains("first 64 KiB"), "{err}");
}

#[test]
fn a_flac_stream_still_arriving_waits_for_its_first_frame_header() {
    let (at, _) = second_flac_frame();
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(&FLAC[at - 100..at + 3]).unwrap();
    let src = Shared::new(c);
    assert!(matches!(Decoder::open(StreamFormat::Flac, &src), Ok(None)));
    p.write_all(&FLAC[at + 3..]).unwrap();
    drop(p);
    let dec = Decoder::open(StreamFormat::Flac, &src).unwrap().unwrap();
    assert_eq!(dec.format().rate, 44_100);
}

/// Byte length of the MPEG audio layer III frame whose header starts `b`.
fn mp3_frame_len(b: &[u8]) -> usize {
    const MPEG1: [usize; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const MPEG2: [usize; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    assert_eq!(b[0], 0xFF, "no frame sync");
    let mpeg1 = b[1] & 0x08 != 0;
    let rate = [44_100, 48_000, 32_000][usize::from((b[2] >> 2) & 3)] / if mpeg1 { 1 } else { 2 };
    let kbps = if mpeg1 { MPEG1 } else { MPEG2 }[usize::from(b[2] >> 4)];
    let pad = usize::from((b[2] >> 1) & 1);
    (if mpeg1 { 144 } else { 72 }) * kbps * 1000 / rate + pad
}

fn mp3_frames(bytes: &[u8]) -> Vec<usize> {
    let mut at = 0;
    let mut starts = Vec::new();
    while at + 4 <= bytes.len() {
        starts.push(at);
        at += mp3_frame_len(&bytes[at..]);
    }
    starts
}

/// `out` decoded from a later point of the same stream as `whole`: once the decoder has
/// warmed up over `skip` samples, it is the same samples as the end of `whole`.
fn assert_continues(what: &str, out: &[i32], whole: &[i32], skip: usize) {
    const PROBE: usize = 64;
    assert!(out.len() > skip + PROBE, "{what}: {} samples", out.len());
    let probe = &out[skip..skip + PROBE];
    let at = whole
        .windows(PROBE)
        .position(|w| w == probe)
        .unwrap_or_else(|| panic!("{what}: not a part of the whole stream"));
    assert!(
        at > skip,
        "{what}: starts at sample {at} of the whole stream"
    );
    let n = (out.len() - skip).min(whole.len() - at);
    assert!(n >= 16 * PROBE, "{what}: only {n} samples in common");
    assert_eq!(out[skip..skip + n], whole[at..at + n], "{what}");
}

#[test]
fn mp3_sent_from_a_frame_continues_the_track() {
    let frames = mp3_frames(MP3_32K);
    let (whole, _) = play_whole(StreamFormat::Mp3, MP3_32K);
    let (out, ev) = play_whole(StreamFormat::Mp3, &MP3_32K[frames[20]..]);
    assert_ended("mp3", &ev);
    // The first frames lean on the bit reservoir of the frames not sent.
    assert_continues("mp3", &out, &whole, 10 * 2 * 576);
}

#[test]
fn mp3_sent_as_its_info_frame_then_a_later_frame_continues_the_track() {
    let frames = mp3_frames(MP3);
    assert_eq!(&MP3[36..40], b"Info");
    let (whole, _) = play_whole(StreamFormat::Mp3, MP3);
    let sought = [&MP3[..frames[1]], &MP3[frames[4]..]].concat();
    let (out, ev) = play_whole(StreamFormat::Mp3, &sought);
    assert_ended("mp3", &ev);
    // The encoder delay is dropped again at the seek point, as mad does under squeezelite.
    assert_continues("mp3", &out, &whole, 2 * 1152);
}

#[test]
fn adts_sent_from_a_frame_continues_the_track() {
    let mut starts = Vec::new();
    let mut at = 0;
    while at + 6 < AAC_ADTS.len() {
        starts.push(at);
        let b = &AAC_ADTS[at..];
        at += (usize::from(b[3] & 3) << 11) | (usize::from(b[4]) << 3) | usize::from(b[5] >> 5);
    }
    let (whole, _) = play_whole(StreamFormat::Aac, AAC_ADTS);
    let (out, ev) = ends(StreamFormat::Aac, &AAC_ADTS[starts[4]..]);
    assert_ended("adts", &ev);
    // The AAC decoder fills its noise bands from a generator that starts again with the
    // stream: the samples differ slightly, the sine does not.
    assert_eq!(out.len(), whole.len() - 4 * 2 * 1024);
    assert_sine("adts", &out, 44_100);
}

fn ogg_pages(bytes: &[u8]) -> Vec<&[u8]> {
    let mut pages = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let n = usize::from(bytes[at + 26]);
        let lacing = &bytes[at + 27..at + 27 + n];
        let len = 27 + n + lacing.iter().map(|&l| usize::from(l)).sum::<usize>();
        pages.push(&bytes[at..at + len]);
        at += len;
    }
    pages
}

/// The header pages, granule 0, then the pages from the `from`th audio page on.
fn ogg_sought(bytes: &[u8], from: usize) -> Vec<u8> {
    let pages = ogg_pages(bytes);
    let headers = pages.iter().take_while(|p| p[6..14] == [0; 8]).count();
    assert!(headers + from < pages.len(), "{} pages", pages.len());
    [&pages[..headers], &pages[headers + from..]]
        .concat()
        .concat()
}

#[test]
fn vorbis_sent_as_its_headers_then_a_later_page_continues_the_track() {
    let (whole, _) = play_whole(StreamFormat::Vorbis, VORBIS);
    let (out, ev) = ends(StreamFormat::Vorbis, &ogg_sought(VORBIS, 2));
    assert_ended("vorbis", &ev);
    assert_continues("vorbis", &out, &whole, 2 * 2048);
}

#[cfg(feature = "opus")]
#[test]
fn opus_sent_as_its_headers_then_a_later_page_plays_the_rest() {
    let (whole, _) = play_whole(StreamFormat::Opus, super::codecs::OPUS);
    let (out, ev) = ends(StreamFormat::Opus, &ogg_sought(super::codecs::OPUS, 2));
    assert_ended("opus", &ev);
    // Opus predicts each frame from the last: a decoder started mid-stream is not
    // bit-identical, so only the length is checked.
    assert!(!out.is_empty() && out.len() < whole.len(), "{}", out.len());
}

/// Bytes of the source PCM dropped by the seek: whole stereo 16-bit frames.
const TRIM: usize = 4 * 4096;

#[test]
fn wav_sent_with_its_data_size_cut_plays_the_rest_bit_for_bit() {
    // Wav.pm: the header up to the data chunk, its size less the bytes skipped.
    let data = 36 + 8;
    let mut sought = WAV[..data].to_vec();
    let size = u32::from_le_bytes(WAV[40..44].try_into().unwrap()) - TRIM as u32;
    sought[40..44].copy_from_slice(&size.to_le_bytes());
    sought.extend_from_slice(&WAV[data + TRIM..]);
    let fmt = StreamFormat::Pcm(PcmParams::default());
    let (out, ev) = play_whole(fmt, &sought);
    assert_ended("wav", &ev);
    assert_eq!(out, pcm::s16le(RAW)[TRIM / 2..]);
}

#[test]
fn aiff_sent_with_its_sizes_rewritten_plays_the_rest() {
    // AIFF.pm writes the SSND size less the bytes skipped, without its 8-byte offset and block
    // fields, and turns the FORM size into the text of a negative number.
    let data = 72 + 16;
    let mut sought = AIFF[..data].to_vec();
    let audio = AIFF.len() - data;
    sought[76..80].copy_from_slice(&((audio - TRIM) as u32).to_be_bytes());
    sought[4..8].copy_from_slice(&format!("-{TRIM}").as_bytes()[..4]);
    sought.extend_from_slice(&AIFF[data + TRIM..]);
    let fmt = StreamFormat::Pcm(PcmParams::default());
    let (out, ev) = play_whole(fmt, &sought);
    assert_ended("aiff", &ev);
    let raw = pcm::s16le(RAW);
    // The SSND size is short of 8 bytes: the last 2 frames are left out.
    assert_eq!(out, raw[TRIM / 2..raw.len() - 4]);
}

// AAC restarts without its past: what is left of the sine is checked, not its samples.
fn assert_plays_on(what: &str, format: StreamFormat, bytes: &[u8], frames: usize) {
    let (out, ev) = ends(format, bytes);
    assert_ended(what, &ev);
    assert_eq!(out.len(), 2 * frames, "{what}");
    assert_sine(what, &out, 44_100);
}

#[test]
fn mp4_sent_from_its_rebuilt_header_plays_the_rest() {
    let aac = M4a::of(AAC_M4A);
    let empty = |ilst: bool, empty: usize| M4a {
        empty_ilst: ilst,
        empty,
        ..aac.clone()
    };
    for (what, file) in [
        ("right header", aac.clone()),
        ("empty free", empty(false, 1)),
        ("empty ilst", empty(true, 0)),
        ("both", empty(true, 1)),
        ("several", empty(true, 5)),
        (
            "co64",
            M4a {
                co64: true,
                ..empty(false, 2)
            },
        ),
        (
            "another track first",
            M4a {
                other: 40,
                ..empty(true, 1)
            },
        ),
    ] {
        assert_plays_on(what, StreamFormat::Aac, &file.sought(4), (12 - 4) * 1024);
    }
}

#[test]
fn alac_sent_from_its_rebuilt_header_plays_the_rest_bit_for_bit() {
    let (whole, _) = play_whole(StreamFormat::Alac, ALAC);
    let (out, ev) = play_whole(StreamFormat::Alac, ALAC_SOUGHT);
    assert_ended("alac", &ev);
    assert_eq!(out, whole[2 * 4096..]);
}

#[test]
fn mp4_whose_audio_starts_further_than_its_mdat_plays_from_there() {
    for before in [8, 16, 40] {
        let mut file = M4a {
            before,
            ..M4a::of(AAC_M4A)
        };
        assert_plays_on("whole", StreamFormat::Aac, &file.whole(), 12 * 1024);
        file.empty_ilst = true;
        assert_plays_on("ilst", StreamFormat::Aac, &file.whole(), 12 * 1024);
    }
}

#[test]
fn mp4_whose_chunks_are_too_far_for_lost_boxes_is_not_shifted() {
    let file = M4a {
        before: 4,
        ..M4a::of(AAC_M4A)
    };
    assert_plays_on("not a box", StreamFormat::Aac, &file.sought(4), 8 * 1024);
    let file = M4a {
        before: 8 * 17,
        ..M4a::of(AAC_M4A)
    };
    assert_plays_on("too many", StreamFormat::Aac, &file.sought(4), 8 * 1024);
}

#[test]
fn elapsed_starts_from_zero_after_a_seek_in_an_mp4() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(StreamFormat::Aac, true), AAC_SOUGHT, false);
    r.until(&PlayerEvent::PlaybackEnded);
    let frames = r.out.samples().len() / 2;
    assert!(frames <= 8 * 1024, "{frames}");
    assert_eq!(r.status.elapsed_ms() as usize, frames * 1000 / 44_100);
}
