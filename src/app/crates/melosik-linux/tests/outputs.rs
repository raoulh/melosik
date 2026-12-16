//! The file and null outputs through their public API, on a fake clock: pacing, container
//! layout, rewrite at each track and hostile inputs. No test measures wall-clock time.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use melosik_core::Gain;
use melosik_hal::{AudioError, AudioOutput, OutputFormat};
use melosik_linux::alsa::SampleFormat;
use melosik_linux::file_output::{FileKind, FileOutput, Monotonic, NullOutput};

#[derive(Clone, Default)]
struct FakeClock {
    now: Arc<Mutex<Duration>>,
    waits: Arc<Mutex<Vec<Duration>>>,
}

impl FakeClock {
    fn at(&self) -> Duration {
        *self.now.lock().unwrap()
    }
    fn advance(&self, d: Duration) {
        *self.now.lock().unwrap() += d;
    }
    fn waits(&self) -> Vec<Duration> {
        std::mem::take(&mut self.waits.lock().unwrap())
    }
}

impl Monotonic for FakeClock {
    fn now(&self) -> Duration {
        *self.now.lock().unwrap()
    }
    fn wait_until(&self, t: Duration) {
        let mut now = self.now.lock().unwrap();
        self.waits.lock().unwrap().push(t);
        *now = (*now).max(t);
    }
}

/// Fixed-seed generator: the tests are deterministic.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

fn fmt(rate: u32, channels: u16) -> OutputFormat {
    OutputFormat { rate, channels }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn file(dir: &Path, name: &str, format: SampleFormat) -> (FileOutput<FakeClock>, FakeClock) {
    let clock = FakeClock::default();
    let kind = FileKind::from_path(Path::new(name));
    let out = FileOutput::with_clock(dir.join(name), kind, format, 100, clock.clone()).unwrap();
    (out, clock)
}

#[test]
fn a_stream_is_held_to_the_rate_whatever_the_write_sizes() {
    let mut rng = Lcg(0x5eed);
    for channels in 1..=3u16 {
        let clock = FakeClock::default();
        let mut out = NullOutput::with_clock(100, clock.clone());
        out.open(fmt(1000, channels)).unwrap();
        let mut total = 0u64;
        for _ in 0..200 {
            let frames = 1 + rng.below(400);
            let samples = vec![0; (frames * u64::from(channels)) as usize];
            assert_eq!(out.write(&samples).unwrap() as u64, frames);
            total += frames;
            // The virtual buffer never holds more than its 100 ms.
            assert!(out.delay_frames().unwrap() <= 100);
        }
        // Nothing else moves the clock, so it ends when all but a buffer has played.
        assert_eq!(clock.at(), ms(total - 100));
    }
}

#[test]
fn a_44100_hz_stream_is_paced_to_within_a_frame() {
    let clock = FakeClock::default();
    let mut out = NullOutput::with_clock(100, clock.clone());
    out.open(fmt(44_100, 2)).unwrap();
    let mut rng = Lcg(7);
    let mut total = 0u64;
    for _ in 0..100 {
        let frames = 1 + rng.below(3000);
        out.write(&vec![0; (frames * 2) as usize]).unwrap();
        total += frames;
    }
    let exact = Duration::from_nanos((total - 4410) * 1_000_000_000 / 44_100);
    assert!(clock.at() >= exact, "{:?} < {exact:?}", clock.at());
    assert!(clock.at() <= exact + Duration::from_micros(23));
}

#[test]
fn a_write_never_leaves_more_than_the_buffer_queued() {
    let clock = FakeClock::default();
    let mut out = NullOutput::with_clock(100, clock);
    out.open(fmt(44_100, 2)).unwrap();
    // The first 4410 frames fill the buffer; each single frame after it must wait for room.
    out.write(&vec![0; 2 * 4410]).unwrap();
    for _ in 0..50 {
        out.write(&[0; 2]).unwrap();
        assert!(out.delay_frames().unwrap() <= 4410);
    }
}

#[test]
fn the_file_output_is_paced_like_the_null_output() {
    let dir = tempfile::tempdir().unwrap();
    let (mut f, fc) = file(dir.path(), "a.pcm", SampleFormat::S16);
    let nc = FakeClock::default();
    let mut n = NullOutput::with_clock(100, nc.clone());
    f.open(fmt(1000, 2)).unwrap();
    n.open(fmt(1000, 2)).unwrap();
    for frames in [50, 80, 300, 10, 120] {
        let samples = vec![0; frames * 2];
        f.write(&samples).unwrap();
        n.write(&samples).unwrap();
        assert_eq!(f.delay_frames().unwrap(), n.delay_frames().unwrap());
    }
    assert_eq!(fc.waits(), nc.waits());
    assert!(fc.at() > Duration::ZERO);
}

#[test]
fn a_new_track_starts_with_an_empty_buffer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut f, fc) = file(dir.path(), "a.pcm", SampleFormat::S32);
    let nc = FakeClock::default();
    let mut n = NullOutput::with_clock(100, nc.clone());
    f.open(fmt(1000, 2)).unwrap();
    n.open(fmt(1000, 2)).unwrap();
    f.write(&[0; 200]).unwrap();
    n.write(&[0; 200]).unwrap();
    f.open(fmt(1000, 2)).unwrap();
    n.open(fmt(1000, 2)).unwrap();
    assert_eq!(f.delay_frames().unwrap(), 0);
    assert_eq!(n.delay_frames().unwrap(), 0);
    f.write(&[0; 200]).unwrap();
    n.write(&[0; 200]).unwrap();
    assert!(fc.waits().is_empty());
    assert!(nc.waits().is_empty());
}

#[test]
fn a_write_counts_whole_frames_only() {
    let mut n = NullOutput::with_clock(100, FakeClock::default());
    n.open(fmt(1000, 3)).unwrap();
    let partial = |samples| {
        Err(AudioError::PartialFrame {
            samples,
            channels: 3,
        })
    };
    assert_eq!(n.write(&[]), Ok(0));
    assert_eq!(n.write(&[0; 7]), partial(7));
    assert_eq!(n.write(&[0; 6]), Ok(2));
    assert_eq!(n.delay_frames(), Ok(2));
    let dir = tempfile::tempdir().unwrap();
    let (mut f, _) = file(dir.path(), "a.pcm", SampleFormat::S16);
    f.open(fmt(1000, 3)).unwrap();
    assert_eq!(f.write(&[]), Ok(0));
    assert_eq!(f.write(&[0; 5]), partial(5));
    assert_eq!(f.write(&[0; 3]), Ok(1));
    f.close();
    // The refused slice left nothing in the file.
    assert_eq!(
        std::fs::read(dir.path().join("a.pcm")).unwrap().len(),
        3 * 2
    );
}

#[test]
fn extreme_formats_do_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    let huge = fmt(u32::MAX, u16::MAX);
    let mut n = NullOutput::with_clock(u32::MAX, FakeClock::default());
    let partial = Err(AudioError::PartialFrame {
        samples: 100,
        channels: u16::MAX,
    });
    let frame = vec![0; usize::from(u16::MAX)];
    assert_eq!(n.open(huge), Ok(huge));
    assert_eq!(n.write(&[0; 100]), partial);
    assert_eq!(n.write(&frame), Ok(1));
    assert!(n.delay_frames().is_ok());
    let (mut f, _) = file(dir.path(), "x.wav", SampleFormat::S32);
    assert_eq!(f.open(huge), Ok(huge));
    assert_eq!(f.write(&[0; 100]), partial);
    assert_eq!(f.write(&frame), Ok(1));
    f.close();
    let tiny = fmt(1, 1);
    assert_eq!(n.open(tiny), Ok(tiny));
    assert_eq!(n.write(&[0; 3]), Ok(3));
}

#[test]
fn the_extension_picks_the_container_in_any_case() {
    let kind = |p: &str| FileKind::from_path(Path::new(p));
    assert_eq!(kind("a.Wav"), FileKind::Wav);
    assert_eq!(kind("/x/y.z/a.wAv"), FileKind::Wav);
    assert_eq!(kind("a.wav.raw"), FileKind::Raw);
    assert_eq!(kind("a.wavx"), FileKind::Raw);
    assert_eq!(kind("wav"), FileKind::Raw);
    assert_eq!(kind(".wav"), FileKind::Raw);
    assert_eq!(kind(""), FileKind::Raw);
}

#[test]
fn a_wav_header_describes_what_was_written() {
    let cases = [
        (SampleFormat::S16, 1u16, 48_000u32, 2usize),
        (SampleFormat::S24Packed, 2, 44_100, 3),
        (SampleFormat::S32, 6, 96_000, 4),
    ];
    for (format, channels, rate, bytes) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (mut out, _) = file(dir.path(), "a.wav", format);
        out.open(fmt(rate, channels)).unwrap();
        let frames = 37usize;
        out.write(&vec![0x0102_0304; frames * usize::from(channels)])
            .unwrap();
        out.close();
        let b = std::fs::read(dir.path().join("a.wav")).unwrap();
        let data = frames * usize::from(channels) * bytes;
        assert_eq!(b.len(), 44 + data);
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(u32_at(&b, 4) as usize, data + 36);
        assert_eq!(&b[8..16], b"WAVEfmt ");
        assert_eq!(u32_at(&b, 16), 16);
        assert_eq!(u16_at(&b, 20), 1);
        assert_eq!(u16_at(&b, 22), channels);
        assert_eq!(u32_at(&b, 24), rate);
        assert_eq!(
            u32_at(&b, 28) as usize,
            rate as usize * usize::from(channels) * bytes
        );
        assert_eq!(usize::from(u16_at(&b, 32)), usize::from(channels) * bytes);
        assert_eq!(usize::from(u16_at(&b, 34)), bytes * 8);
        assert_eq!(&b[36..40], b"data");
        assert_eq!(u32_at(&b, 40) as usize, data);
    }
}

#[test]
fn each_track_replaces_the_previous_file() {
    for name in ["a.wav", "a.pcm"] {
        let dir = tempfile::tempdir().unwrap();
        let (mut out, _) = file(dir.path(), name, SampleFormat::S16);
        let header = if name.ends_with("wav") { 44 } else { 0 };
        out.open(fmt(1000, 2)).unwrap();
        out.write(&[0x7fff_0000; 40]).unwrap();
        // The second track opens without a close in between.
        out.open(fmt(2000, 1)).unwrap();
        out.write(&[0x0001_0000; 3]).unwrap();
        out.close();
        let b = std::fs::read(dir.path().join(name)).unwrap();
        assert_eq!(b.len(), header + 6, "{name}");
        assert_eq!(&b[header..], [1, 0, 1, 0, 1, 0]);
        if header > 0 {
            assert_eq!(u32_at(&b, 24), 2000);
            assert_eq!(u32_at(&b, 40), 6);
        }
    }
}

#[test]
fn a_dropped_wav_output_still_gets_its_final_header() {
    let dir = tempfile::tempdir().unwrap();
    let (mut out, _) = file(dir.path(), "a.wav", SampleFormat::S16);
    out.open(fmt(8000, 1)).unwrap();
    out.write(&[0; 10]).unwrap();
    drop(out);
    let b = std::fs::read(dir.path().join("a.wav")).unwrap();
    assert_eq!(u32_at(&b, 40), 20);
    assert_eq!(u32_at(&b, 4), 56);
}

#[test]
fn a_wav_that_was_never_written_is_a_valid_empty_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut out, _) = file(dir.path(), "a.wav", SampleFormat::S16);
    out.open(fmt(8000, 2)).unwrap();
    out.close();
    out.close();
    let b = std::fs::read(dir.path().join("a.wav")).unwrap();
    assert_eq!(b.len(), 44);
    assert_eq!(u32_at(&b, 4), 36);
    assert_eq!(u32_at(&b, 40), 0);
}

#[test]
fn extreme_samples_are_packed_at_every_width() {
    let samples = [i32::MIN, -1, 0, 0x0000_ffff, i32::MAX];
    let cases: [(SampleFormat, Vec<u8>); 4] = [
        (
            SampleFormat::S32,
            samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
        ),
        (
            SampleFormat::S24,
            samples
                .iter()
                .flat_map(|s| (s >> 8).to_le_bytes())
                .collect(),
        ),
        (
            SampleFormat::S24Packed,
            samples
                .iter()
                .flat_map(|s| (s >> 8).to_le_bytes()[..3].to_vec())
                .collect(),
        ),
        (
            SampleFormat::S16,
            samples
                .iter()
                .flat_map(|s| (s >> 16).to_le_bytes()[..2].to_vec())
                .collect(),
        ),
    ];
    for (format, expected) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (mut out, _) = file(dir.path(), "a.pcm", format);
        out.open(fmt(1000, 1)).unwrap();
        assert_eq!(out.write(&samples), Ok(5));
        out.close();
        assert!(std::fs::read(dir.path().join("a.pcm")).unwrap() == expected);
    }
}

#[test]
fn a_closed_or_refused_file_output_takes_no_writes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut out, _) = file(dir.path(), "a.wav", SampleFormat::S16);
    assert_eq!(out.delay_frames(), Err(AudioError::NotOpen));
    out.open(fmt(1000, 2)).unwrap();
    out.write(&[0; 4]).unwrap();
    // A refused format ends the previous track and leaves nothing open.
    for bad in [fmt(1000, 0), fmt(0, 2)] {
        assert_eq!(out.open(bad), Err(AudioError::Unsupported(bad)));
        assert_eq!(out.write(&[0; 4]), Err(AudioError::NotOpen));
        assert_eq!(out.delay_frames(), Err(AudioError::NotOpen));
    }
    let b = std::fs::read(dir.path().join("a.wav")).unwrap();
    assert_eq!(u32_at(&b, 40), 8);
}

#[test]
fn a_path_that_cannot_be_written_is_an_error_naming_it() {
    let dir = tempfile::tempdir().unwrap();
    let clock = FakeClock::default();
    let new =
        |p: &Path| FileOutput::with_clock(p, FileKind::Raw, SampleFormat::S16, 100, clock.clone());
    let missing = dir.path().join("no/such/dir/a.pcm");
    let e = new(&missing).err().unwrap();
    assert!(e.to_string().contains("no/such/dir/a.pcm"), "{e}");
    assert!(new(dir.path()).is_err());
    assert!(new(Path::new("")).is_err());

    // The path turns into a directory between construction and the next track.
    let path = dir.path().join("a.pcm");
    let mut out = new(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let wanted = fmt(1000, 2);
    match out.open(wanted) {
        Err(AudioError::Device(m)) => assert!(m.contains("a.pcm"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
}

#[test]
fn outputs_without_a_mixer_leave_the_volume_to_software() {
    let dir = tempfile::tempdir().unwrap();
    let (mut f, _) = file(dir.path(), "a.pcm", SampleFormat::S16);
    let mut n = NullOutput::with_clock(100, FakeClock::default());
    let gain = Gain { left: 3, right: 5 };
    for out in [&mut f as &mut dyn AudioOutput, &mut n] {
        assert_eq!(out.set_hw_volume(gain), Ok(false));
        out.open(fmt(1000, 2)).unwrap();
        assert_eq!(out.set_hw_volume(gain), Ok(false));
        out.write(&[0; 2000]).unwrap();
        assert_eq!(out.take_xruns(), 0);
    }
}

#[test]
fn the_null_output_refuses_a_zero_format_and_keeps_the_open_track() {
    let mut n = NullOutput::with_clock(100, FakeClock::default());
    assert_eq!(n.open(fmt(0, 2)), Err(AudioError::Unsupported(fmt(0, 2))));
    assert_eq!(n.write(&[0; 2]), Err(AudioError::NotOpen));
    n.open(fmt(1000, 2)).unwrap();
    n.close();
    assert_eq!(n.delay_frames(), Err(AudioError::NotOpen));
}

#[test]
fn a_pause_does_not_let_the_writer_catch_up_unpaced() {
    let clock = FakeClock::default();
    let mut out = NullOutput::with_clock(100, clock.clone());
    out.open(fmt(1000, 1)).unwrap();
    out.write(&[0; 100]).unwrap();
    clock.advance(Duration::from_secs(60));
    let before = clock.at();
    // After the pause a full buffer is free, then writes pace at the rate again.
    for _ in 0..5 {
        out.write(&[0; 100]).unwrap();
    }
    assert_eq!(clock.at(), before + ms(400));
}
