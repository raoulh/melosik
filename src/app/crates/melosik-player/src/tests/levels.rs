use std::io::{self, Cursor, Read};
use std::time::Duration;

use melosik_core::Waveform;

use super::{MP3, WAV};
use crate::levels::Levels;
use crate::{LevelsError, track_levels};

/// Silence, quiet, loud, quiet: four parts of 1.28 s, 64 levels each.
pub(super) const FLAC: &[u8] = include_bytes!("../../tests/fixtures/steps.flac");
pub(super) const STEPS_MP3: &[u8] = include_bytes!("../../tests/fixtures/steps.mp3");
const AAC: &[u8] = include_bytes!("../../tests/fixtures/steps.aac");
pub(super) const M4A: &[u8] = include_bytes!("../../tests/fixtures/steps.m4a");
pub(super) const OGG: &[u8] = include_bytes!("../../tests/fixtures/steps.ogg");
#[cfg(feature = "opus")]
pub(super) const OPUS: &[u8] = include_bytes!("../../tests/fixtures/steps.opus");

pub(super) const STEPS: Duration = Duration::from_millis(5120);

pub(super) fn levels(file: &[u8], duration: Duration) -> Result<Waveform, LevelsError> {
    track_levels(Cursor::new(file.to_vec()), duration)
}

pub(super) fn refused(file: &[u8], duration: Duration) -> String {
    match levels(file, duration) {
        Err(LevelsError::Refused(why)) => why,
        other => panic!("not refused: {other:?}"),
    }
}

/// `off`: a slice holds 8.8 periods of the sine, so the levels of a steady part differ a little.
/// `edge`: levels left out on each side of a step, where a lossy codec spreads it.
#[track_caller]
pub(super) fn assert_steps(what: &str, got: &Waveform, edge: usize, off: u8) {
    for (part, want) in [0_u8, 32, 255, 32].into_iter().enumerate() {
        let part = &got.levels()[part * 64 + edge..(part + 1) * 64 - edge];
        assert!(
            part.iter().all(|v| v.abs_diff(want) <= off),
            "{what}: {part:?} where {want} was expected"
        );
    }
    assert_eq!(got.levels().iter().max(), Some(&255), "{what}");
}

#[test]
fn every_format_gives_the_levels_of_the_track() {
    assert_steps("flac", &levels(FLAC, STEPS).unwrap(), 0, 5);
    // An encoder may overshoot on the step up, and the loudest slice makes 255.
    for (what, file, off) in [
        ("mp3", STEPS_MP3, 11),
        ("aac", AAC, 11),
        ("mp4", M4A, 13),
        ("vorbis", OGG, 11),
    ] {
        assert_steps(what, &levels(file, STEPS).unwrap(), 4, off);
    }
}

#[cfg(feature = "opus")]
#[test]
fn opus_gives_the_levels_of_the_track() {
    assert_steps("opus", &levels(OPUS, STEPS).unwrap(), 4, 11);
}

#[test]
fn a_pcm_file_gives_levels() {
    let got = levels(WAV, Duration::from_millis(1000));
    assert!(got.is_ok(), "{got:?}");
}

fn computed(samples: &[i32], channels: u16, duration: Duration, chunk: usize) -> Waveform {
    let mut l = Levels::new(256, channels, duration).unwrap();
    samples.chunks(chunk).for_each(|c| l.feed(c).unwrap());
    l.finish().unwrap()
}

#[test]
fn the_loudest_slice_is_full_and_the_others_are_in_proportion() {
    // One frame per slice.
    let mut samples = vec![1 << 28; 256];
    samples[3] = -(1 << 30);
    samples[4] = 0;
    let got = computed(&samples, 1, Duration::from_secs(1), 256);
    assert_eq!(got.levels()[..6], [64, 64, 64, 255, 0, 64]);
}

#[test]
fn a_level_is_an_rms_and_not_a_peak() {
    // Four frames per slice: one peak in the first, the same energy spread in the second.
    let mut samples = vec![0; 1024];
    samples[0] = 1 << 30;
    samples[4..8].fill(1 << 29);
    let got = computed(&samples, 1, Duration::from_secs(4), 1024);
    assert_eq!(got.levels()[..3], [255, 255, 0]);
}

#[test]
fn both_channels_count_in_a_level() {
    let mut samples = vec![0; 512];
    samples[0] = 1 << 30;
    samples[3] = 1 << 30;
    samples[4..6].fill(1 << 30);
    let got = computed(&samples, 2, Duration::from_secs(1), 512);
    assert_eq!(got.levels()[..4], [180, 180, 255, 0]);
}

#[test]
fn a_silent_track_gives_zeros() {
    let got = computed(&[0; 256], 1, Duration::from_secs(1), 256);
    assert_eq!(got.levels(), &[0; 256]);
}

#[test]
fn the_size_of_the_chunks_changes_nothing() {
    let samples: Vec<i32> = (0..3000_i32).map(|n| n.wrapping_mul(0x1234_5677)).collect();
    // Slices of 5.86 frames: their edges fall between the chunks.
    let of = |chunk| computed(&samples, 2, Duration::from_millis(5859), chunk);
    assert_eq!(of(2), of(3000));
    assert_eq!(of(14), of(3000));
}

#[test]
fn full_scale_does_not_overflow() {
    let got = computed(&[i32::MIN; 256], 1, Duration::from_secs(1), 256);
    assert_eq!(got.levels(), &[255; 256]);
}

#[test]
fn a_short_track_may_be_off_by_two_seconds() {
    let of = |frames: usize| {
        let mut l = Levels::new(256, 1, Duration::from_secs(10)).unwrap();
        l.feed(&vec![1 << 20; frames])
            .and_then(|()| l.finish())
            .is_ok()
    };
    assert!(of(8 * 256));
    assert!(!of(8 * 256 - 1));
    assert!(of(12 * 256));
    assert!(!of(12 * 256 + 1));
}

#[test]
fn a_long_track_may_be_off_by_two_percent() {
    let of = |frames: usize| {
        let mut l = Levels::new(256, 1, Duration::from_secs(1000)).unwrap();
        l.feed(&vec![1 << 20; frames])
            .and_then(|()| l.finish())
            .is_ok()
    };
    assert!(of(980 * 256));
    assert!(!of(980 * 256 - 1));
    assert!(of(1020 * 256));
    assert!(!of(1020 * 256 + 1));
}

#[test]
fn a_track_without_a_duration_has_no_levels() {
    assert!(refused(FLAC, Duration::ZERO).contains("without a duration"));
}

#[test]
fn a_duration_too_long_for_the_count_of_frames_is_refused() {
    let levels = |secs| Levels::new(256, 1, Duration::from_secs(secs));
    let mut longest = levels((1 << 48) - 1).unwrap();
    longest.feed(&[1 << 28; 512]).unwrap();
    assert!(levels(1 << 48).is_err());
    assert!(levels(u64::MAX).is_err());
}

/// Counts what is read of a file.
struct Counted<R>(R, std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buf)?;
        self.1.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
        Ok(n)
    }
}

#[test]
fn decoding_stops_once_the_track_is_too_long() {
    let read = std::sync::Arc::default();
    let src = Counted(Cursor::new(STEPS_MP3), std::sync::Arc::clone(&read));
    let got = track_levels(src, Duration::from_millis(500));
    assert!(matches!(got, Err(LevelsError::Refused(_))), "{got:?}");
    let read = read.load(std::sync::atomic::Ordering::Relaxed);
    assert!(read < STEPS_MP3.len() * 3 / 4, "{read} bytes read");
}

#[test]
fn a_track_too_short_is_refused() {
    assert!(refused(FLAC, Duration::from_secs(8)).contains("only"));
}

/// Fails once `left` bytes were read.
struct Failing(Cursor<&'static [u8]>, usize);

impl Read for Failing {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.1 == 0 {
            return Err(io::Error::other("network lost"));
        }
        let n = buf.len().min(self.1);
        let n = self.0.read(&mut buf[..n])?;
        self.1 -= n;
        Ok(n)
    }
}

#[test]
fn a_failed_read_is_not_the_fault_of_the_file() {
    for file in [FLAC, STEPS_MP3, AAC, M4A, OGG] {
        for at in [0, 3, 40, 700, file.len() / 2, file.len() - 1] {
            match track_levels(Failing(Cursor::new(file), at), STEPS) {
                Err(LevelsError::Read(e)) => assert_eq!(e.to_string(), "network lost"),
                other => panic!("{other:?} for an error at byte {at}"),
            }
        }
    }
}

#[test]
fn a_file_of_another_kind_is_refused_unread() {
    for file in [
        &b"<html><body>404</body></html>"[..],
        b"",
        b"fL",
        b"\xff\xff\xff\xff",
    ] {
        assert_eq!(refused(file, STEPS), "format not known");
    }
}

#[test]
fn a_file_cut_short_is_refused() {
    let half = Duration::from_secs(10);
    for file in [MP3, FLAC, M4A, OGG] {
        refused(&file[..file.len() / 2], half);
    }
}
