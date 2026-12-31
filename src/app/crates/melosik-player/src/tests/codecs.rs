use std::io::Write;

use melosik_core::{PlayerEvent, StreamFormat};
use melosik_hal::OutputFormat;
use melosik_slimproto::{Strm, StrmCommand};
use melosik_testkit::fake::MemoryOutput;
use melosik_testkit::pcm;

use super::{AIFF, FLAC, MP3, RAW, WAV, is_output_failure, play_whole, rig, start};
use crate::decode::{Chain, Decoder, Shared};
use crate::session::{FORMATS, stream_format};
use crate::{EngineConfig, stream_ring};

pub(super) const AAC_M4A: &[u8] = include_bytes!("../../tests/fixtures/sine-aac.m4a");
const AAC_ADTS: &[u8] = include_bytes!("../../tests/fixtures/sine.aac");
pub(super) const ALAC: &[u8] = include_bytes!("../../tests/fixtures/sine-alac.m4a");
const VORBIS: &[u8] = include_bytes!("../../tests/fixtures/sine.ogg");
pub(super) const OPUS: &[u8] = include_bytes!("../../tests/fixtures/sine.opus");
const MOOV_AT_END: &[u8] = include_bytes!("../../tests/fixtures/sine-moov-end.m4a");

/// Frames of the source sine.
const FRAMES: usize = 11_025;
/// AAC frames are 1024 samples, after 1024 samples of encoder priming that symphonia does not
/// trim from an MP4 or ADTS stream.
const AAC_FRAME: usize = 1024;

/// Fixtures for every `strm` letter the player answers.
fn fixtures(letter: u8) -> &'static [&'static [u8]] {
    match letter {
        b'f' => &[FLAC],
        b'm' => &[MP3],
        b'p' => &[WAV, AIFF],
        b'a' => &[AAC_M4A, AAC_ADTS],
        b'l' => &[ALAC],
        b'o' => &[VORBIS],
        b'u' => &[OPUS],
        _ => &[],
    }
}

/// Opus decodes at 48 kHz whatever the source rate (RFC 7845, section 5.1).
fn rate_of(letter: u8) -> u32 {
    if letter == b'u' { 48_000 } else { 44_100 }
}

fn format_of(letter: u8) -> StreamFormat {
    let s = Strm {
        format: letter,
        pcm_sample_size: b'?',
        pcm_sample_rate: b'?',
        pcm_channels: b'?',
        pcm_endianness: b'?',
        ..Strm::command(StrmCommand::Start, 0)
    };
    stream_format(&s).unwrap_or_else(|| panic!("no format for {}", letter as char))
}

pub(super) fn opened(format: StreamFormat, bytes: &[u8]) -> Result<OutputFormat, String> {
    on_a_ring(256 * 1024, format, bytes)
}

pub(super) fn on_a_ring(
    capacity: usize,
    format: StreamFormat,
    bytes: &[u8],
) -> Result<OutputFormat, String> {
    let (mut p, c) = stream_ring(capacity);
    p.write_all(bytes).unwrap();
    drop(p);
    Ok(Decoder::open(format, &Shared::new(c))?
        .ok_or("not recognised")?
        .format())
}

/// Rising zero crossings of one channel of interleaved stereo, edges excluded.
fn crossings(samples: &[i32], channel: usize, skip: usize) -> usize {
    let ch: Vec<i32> = samples.iter().skip(channel).step_by(2).copied().collect();
    let mid = &ch[skip..ch.len() - skip];
    mid.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count()
}

pub(super) fn assert_sine(what: &str, out: &[i32], rate: u32) {
    let frames = out.len() / 2;
    let skip = 2 * AAC_FRAME;
    let span = frames - 2 * skip;
    for (channel, hz) in [(0, 440), (1, 660)] {
        let want = hz * span / rate as usize;
        let got = crossings(out, channel, skip);
        assert!(
            got.abs_diff(want) <= 1,
            "{what}: channel {channel} crosses {got} times, a {hz} Hz sine {want}"
        );
    }
    // Half scale, in the top 16 bits; a lossy codec overshoots at the onset.
    let peak = out[2 * skip..out.len() - 2 * skip]
        .iter()
        .map(|s| s.unsigned_abs())
        .max()
        .unwrap_or(0);
    let half = 1u32 << 30;
    assert!(
        peak.abs_diff(half) < half / 10,
        "{what}: peak {peak:#x}, not half scale"
    );
}

#[test]
fn every_announced_format_decodes_its_fixture_at_the_source_rate() {
    for &(letter, cap) in FORMATS {
        let files = fixtures(letter);
        assert!(!files.is_empty(), "{cap} announced without a fixture");
        for bytes in files {
            let format = format_of(letter);
            assert_eq!(
                opened(format, bytes),
                Ok(OutputFormat {
                    rate: rate_of(letter),
                    channels: 2
                }),
                "{cap}"
            );
            let (out, ev) = play_whole(format, bytes);
            assert_eq!(
                ev,
                [
                    PlayerEvent::TrackStarted,
                    PlayerEvent::DecodeComplete,
                    PlayerEvent::PlaybackEnded
                ],
                "{cap}"
            );
            assert_sine(cap, &out, rate_of(letter));
        }
    }
}

#[test]
fn alac_is_bit_identical_to_the_source() {
    let (out, _) = play_whole(StreamFormat::Alac, ALAC);
    assert_eq!(out, pcm::s16le(RAW));
}

#[test]
fn aac_keeps_its_priming_and_padding_and_nothing_more() {
    // ffmpeg writes ceil((1024 + 11025) / 1024) = 12 AAC frames.
    let whole = (AAC_FRAME + FRAMES).div_ceil(AAC_FRAME) * AAC_FRAME;
    for bytes in [AAC_M4A, AAC_ADTS] {
        let (out, _) = play_whole(StreamFormat::Aac, bytes);
        assert_eq!(out.len(), whole * 2);
    }
}

#[test]
fn vorbis_is_trimmed_to_the_source_length() {
    let (out, _) = play_whole(StreamFormat::Vorbis, VORBIS);
    assert_eq!(out.len(), FRAMES * 2);
}

#[test]
fn an_mp4_with_its_index_after_the_audio_is_a_decode_error() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(StreamFormat::Aac, true), MOOV_AT_END, false);
    let ev = r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    assert!(
        ev.iter()
            .any(|e| matches!(e, PlayerEvent::DecodeError(m) if m.contains("moov"))),
        "{ev:?}"
    );
    assert!(r.out.samples().is_empty());
}

/// Plays `bytes` until `PlaybackEnded` or a `DecodeError`. A decoder that loops inside one
/// `step` never reaches the step bound of `until_match`, so it runs on a thread that has
/// ten seconds to finish.
pub(super) fn ends(format: StreamFormat, bytes: &[u8]) -> (Vec<i32>, Vec<PlayerEvent>) {
    let bytes = bytes.to_vec();
    let (tx, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        r.stream(start(format, true), &bytes, false);
        let ev = r
            .until_match(|e| matches!(e, PlayerEvent::PlaybackEnded | PlayerEvent::DecodeError(_)));
        let _ = tx.send((r.out.samples(), ev));
    });
    done.recv_timeout(std::time::Duration::from_secs(10))
        .expect("the stream never ended")
}

pub(super) fn added() -> Vec<(&'static str, StreamFormat, &'static [u8])> {
    vec![
        ("aac", StreamFormat::Aac, AAC_M4A),
        ("adts", StreamFormat::Aac, AAC_ADTS),
        ("alac", StreamFormat::Alac, ALAC),
        ("vorbis", StreamFormat::Vorbis, VORBIS),
        #[cfg(feature = "opus")]
        ("opus", StreamFormat::Opus, OPUS),
    ]
}

#[test]
fn garbage_under_a_new_letter_is_a_decode_error() {
    for (what, format, _) in added() {
        let (out, ev) = ends(format, &[0x55; 9000]);
        assert!(
            matches!(ev.last(), Some(PlayerEvent::DecodeError(_))),
            "{what}: {ev:?}"
        );
        assert!(out.is_empty(), "{what}");
    }
}

#[test]
fn a_header_cut_short_is_a_decode_error() {
    for (what, format, bytes) in added() {
        let (out, ev) = ends(format, &bytes[..40]);
        assert!(
            matches!(ev.last(), Some(PlayerEvent::DecodeError(_))),
            "{what}: {ev:?}"
        );
        assert!(out.is_empty(), "{what}");
    }
}

#[test]
fn a_stream_cut_in_the_audio_plays_what_came() {
    for (what, format, bytes) in added() {
        let (whole, _) = play_whole(format, bytes);
        // The last 300 bytes: inside the last Ogg page, after the header packets.
        let (out, ev) = ends(format, &bytes[..bytes.len() - 300]);
        assert!(!out.is_empty(), "{what}: {ev:?}");
        assert!(out.len() < whole.len(), "{what}");
        assert!(!ev.iter().any(is_output_failure), "{what}: {ev:?}");
    }
}

/// What the engine reports for 512 scrambled bytes in the middle of the audio. A reader that
/// loses the packet framing or meets an unsupported feature fails the track; ADTS resyncs on
/// the next header and skips the packets in between, and an Opus decoder, which keeps no state
/// a lost packet breaks, plays on after the pages whose CRC fails.
#[test]
fn corrupt_audio_ends_the_track_with_the_status_its_codec_gives() {
    for (what, format, bytes) in added() {
        let mut bad = bytes.to_vec();
        let n = bad.len();
        for (i, b) in bad[n / 2..n / 2 + 512].iter_mut().enumerate() {
            *b ^= 0xa5 ^ (i as u8);
        }
        let (whole, _) = play_whole(format, bytes);
        let (out, ev) = ends(format, &bad);
        let error = ev.iter().any(|e| matches!(e, PlayerEvent::DecodeError(_)));
        let ended = ev.contains(&PlayerEvent::PlaybackEnded);
        match what {
            "adts" | "opus" => {
                assert!(ended && !error, "{what}: {ev:?}");
                assert!(out.len() < whole.len(), "{what}: nothing skipped");
                // The damage sits mid-stream: the packets after it still play.
                assert!(
                    out.len() > whole.len() * 3 / 4,
                    "{what}: stopped at the damage"
                );
            }
            _ => {
                assert!(error && !ended, "{what}: {ev:?}");
                assert!(out.len() < whole.len(), "{what}");
            }
        }
        assert!(out.len() <= whole.len() + 2 * 4096, "{what}: {ev:?}");
    }
}

#[test]
fn only_the_adts_reader_skips_its_read_errors() {
    // An AAC track in MP4 must still end on a reader error.
    for (what, format, bytes) in added() {
        let (mut p, c) = stream_ring(256 * 1024);
        p.write_all(bytes).unwrap();
        drop(p);
        let mut d = Decoder::open(format, &Shared::new(c)).unwrap().unwrap();
        let skips = d
            .chain
            .run(|c| Ok(matches!(c, Chain::Sym { adts: true, .. })));
        assert_eq!(skips, Ok(what == "adts"), "{what}");
    }
}
