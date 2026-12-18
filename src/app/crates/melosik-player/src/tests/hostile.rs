use std::io::Write;
use std::mem::discriminant;

use melosik_core::{PlayerEvent, StreamFormat};
use melosik_slimproto::{Strm, StrmCommand};

use super::codecs::{added, ends};
use crate::decode::{Decoder, Progress, Shared};
use crate::session::{FORMATS, stream_format};
use crate::stream_ring;

enum Outcome {
    /// `open` refused the stream.
    Refused,
    Ended {
        samples: usize,
    },
    Failed {
        samples: usize,
    },
}

/// Opens `bytes` from a closed ring and decodes to the end. A packet takes at least one byte,
/// so a decoder still going after `bytes.len()` calls is going round without reading.
fn drain(format: StreamFormat, bytes: &[u8]) -> Outcome {
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(bytes).unwrap();
    drop(p);
    let src = Shared::new(c);
    let mut d = match Decoder::open(format, &src) {
        Ok(Some(d)) => d,
        Ok(None) => panic!("a closed ring reported as not yet complete"),
        Err(_) => return Outcome::Refused,
    };
    let mut out = Vec::new();
    let mut samples = 0;
    for _ in 0..=bytes.len() {
        match d.decode(&mut out) {
            Ok(Progress::Samples) => samples += out.len(),
            Ok(Progress::Wait) => panic!("a closed ring made the decoder wait"),
            Ok(Progress::End) => return Outcome::Ended { samples },
            Err(_) => return Outcome::Failed { samples },
        }
    }
    panic!(
        "still decoding after {} calls on {} bytes",
        bytes.len() + 1,
        bytes.len()
    );
}

fn samples(o: &Outcome) -> usize {
    match o {
        Outcome::Refused => 0,
        Outcome::Ended { samples } | Outcome::Failed { samples } => *samples,
    }
}

/// Cut lengths that hit the header, packet boundaries and mid-packet alike.
fn cuts(len: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..len).step_by(len / 61 + 1).collect();
    v.extend([1, 3, 4, 8, 12, 40, len - 300, len - 2, len - 1, len]);
    v.sort_unstable();
    v.dedup();
    v
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn corrupted(bytes: &[u8], seed: u64) -> Vec<u8> {
    let mut rng = Xorshift(seed);
    let mut bad = bytes.to_vec();
    for _ in 0..=rng.below(8) {
        let at = rng.below(bad.len());
        bad[at] ^= 1 << rng.below(8);
    }
    bad
}

#[test]
fn a_stream_cut_anywhere_ends_after_at_most_one_call_per_byte() {
    for (what, format, bytes) in added() {
        let whole = samples(&drain(format, bytes));
        assert!(whole > 0, "{what}");
        let mut last = 0;
        for cut in cuts(bytes.len()) {
            let got = samples(&drain(format, &bytes[..cut]));
            assert!(got <= whole, "{what}: {cut} bytes give {got} of {whole}");
            assert!(
                got >= last,
                "{what}: {cut} bytes give fewer than a shorter cut"
            );
            last = got;
        }
    }
}

#[test]
fn a_stream_cut_inside_the_audio_ends_and_does_not_fail() {
    for (what, format, bytes) in added() {
        let cut = &bytes[..bytes.len() - 300];
        match drain(format, cut) {
            Outcome::Ended { samples } => assert!(samples > 0, "{what}"),
            Outcome::Failed { .. } => panic!("{what}: a cut stream is an error, not an end"),
            Outcome::Refused => panic!("{what}: the header was whole"),
        }
    }
}

#[test]
fn a_header_cut_short_is_refused_or_empty_for_every_cut() {
    for (what, format, bytes) in added() {
        for cut in 0..40 {
            if let Outcome::Ended { samples } | Outcome::Failed { samples } =
                drain(format, &bytes[..cut])
            {
                assert_eq!(samples, 0, "{what}: {cut} bytes");
            }
        }
    }
}

#[test]
fn seeded_bit_flips_never_panic_or_loop() {
    for (what, format, bytes) in added() {
        let mut ended = 0;
        for seed in 1..=96_u64 {
            let bad = corrupted(bytes, seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            if matches!(drain(format, &bad), Outcome::Ended { .. }) {
                ended += 1;
            }
        }
        // A few flips leave most of the stream playable; all-refused would mean the probe
        // rejects what it should skip.
        assert!(ended > 0, "{what}: no corrupted stream played");
    }
}

#[test]
fn every_fixture_under_every_format_ends_in_a_status() {
    let formats = FORMATS.iter().map(|&(letter, _)| {
        let s = Strm {
            format: letter,
            pcm_sample_size: b'1',
            pcm_sample_rate: b'3',
            pcm_channels: b'2',
            pcm_endianness: b'1',
            ..Strm::command(StrmCommand::Start, 0)
        };
        stream_format(&s).unwrap()
    });
    let formats: Vec<_> = formats.collect();
    for (_, _, bytes) in added() {
        for &format in &formats {
            drain(format, bytes);
            drain(format, &bytes[..bytes.len() / 2]);
        }
    }
}

#[test]
fn corrupted_and_cut_streams_end_the_track_in_the_engine() {
    for (what, format, bytes) in added() {
        let mut streams: Vec<Vec<u8>> = (1..=6).map(|s| corrupted(bytes, s * 7919)).collect();
        streams.extend([8, 40, bytes.len() / 3, bytes.len() - 300].map(|n| bytes[..n].to_vec()));
        for bad in streams {
            let (_, ev) = ends(format, &bad);
            // The error comes when the track is decoded, before the audio ahead of it has
            // played, so it is not necessarily the last event.
            assert!(
                ev.iter()
                    .any(|e| matches!(e, PlayerEvent::PlaybackEnded | PlayerEvent::DecodeError(_))),
                "{what}: {ev:?}"
            );
            assert!(
                !ev.iter().any(|e| matches!(e, PlayerEvent::OutputError(_))),
                "{what}: {ev:?}"
            );
        }
    }
}

/// Exhaustive on purpose: a new `StreamFormat` fails to compile here until it gets a
/// capability.
fn capability(f: StreamFormat) -> &'static str {
    match f {
        StreamFormat::Flac => "flc",
        StreamFormat::Mp3 => "mp3",
        StreamFormat::Aac => "aac",
        StreamFormat::Alac => "alc",
        StreamFormat::Vorbis => "ogg",
        StreamFormat::Opus => "ops",
        StreamFormat::Pcm(_) => "pcm",
    }
}

#[test]
fn letter_capability_and_format_are_one_to_one_and_agree() {
    let mut seen = Vec::new();
    for &(letter, cap) in FORMATS {
        let s = Strm {
            format: letter,
            pcm_sample_size: b'1',
            pcm_sample_rate: b'3',
            pcm_channels: b'2',
            pcm_endianness: b'1',
            ..Strm::command(StrmCommand::Start, 0)
        };
        let f = stream_format(&s).unwrap_or_else(|| panic!("{cap} has no format"));
        assert_eq!(capability(f), cap, "letter {}", letter as char);
        seen.push(discriminant(&f));
    }
    seen.sort_by_key(|d| format!("{d:?}"));
    seen.dedup();
    assert_eq!(seen.len(), FORMATS.len());
    let mut letters: Vec<u8> = FORMATS.iter().map(|(l, _)| *l).collect();
    letters.sort_unstable();
    letters.dedup();
    assert_eq!(letters.len(), FORMATS.len(), "a letter listed twice");
}

/// Largest packet the container holds, read apart from the decoder under test.
fn largest_packet(ext: &str, bytes: &[u8]) -> usize {
    use std::io::Cursor;

    use symphonia::core::codecs::CodecParameters;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
    use symphonia::core::meta::MetadataOptions;

    let mss = MediaSourceStream::new(
        Box::new(Cursor::new(bytes.to_vec())),
        MediaSourceStreamOptions::default(),
    );
    let mut hint = Hint::new();
    hint.with_extension(ext);
    let mut reader = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .unwrap();
    let track = reader.default_track(TrackType::Audio).unwrap();
    assert!(matches!(
        track.codec_params,
        Some(CodecParameters::Audio(_))
    ));
    let mut most = 0;
    while let Ok(Some(p)) = reader.next_packet() {
        most = most.max(p.data.len());
    }
    most
}

#[test]
fn the_packet_bound_of_each_new_codec_holds_its_largest_packet() {
    // Ogg and ADTS bounds are the distance to the end of the next packet, not a size: the paced
    // tests hold them. What remains is in MP4.
    for (what, format, bytes) in added()
        .into_iter()
        .filter(|(w, ..)| !matches!(*w, "vorbis" | "opus" | "adts"))
    {
        let (mut p, c) = stream_ring(256 * 1024);
        p.write_all(bytes).unwrap();
        drop(p);
        let d = Decoder::open(format, &Shared::new(c)).unwrap().unwrap();
        let most = largest_packet("m4a", bytes);
        assert!(most > 0, "{what}: no packet read");
        assert!(
            d.packet_bound() >= most,
            "{what}: {} < {most}",
            d.packet_bound()
        );
    }
}
