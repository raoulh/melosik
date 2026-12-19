use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use melosik_core::Gain;
use melosik_hal::{AudioError, AudioOutput, OutputFormat};
use rustix::time::{ClockId, clock_gettime};

use crate::alsa::{SampleFormat, whole_frames};

/// The time base that paces the outputs without a sound card.
pub trait Monotonic: Send {
    fn now(&self) -> Duration;
    /// Returns once `now()` has reached `t`.
    fn wait_until(&self, t: Duration);
    /// `CLOCK_MONOTONIC` when `now()` was zero: stamps written on it compare with another
    /// process's.
    fn origin(&self) -> Duration {
        Duration::ZERO
    }
}

pub struct RealTime {
    origin: Duration,
}

fn clock_monotonic() -> Duration {
    let t = clock_gettime(ClockId::Monotonic);
    let s = u64::try_from(t.tv_sec).unwrap_or(0);
    Duration::new(s, u32::try_from(t.tv_nsec).unwrap_or(0))
}

impl Default for RealTime {
    fn default() -> Self {
        Self {
            origin: clock_monotonic(),
        }
    }
}

impl Monotonic for RealTime {
    fn now(&self) -> Duration {
        clock_monotonic().saturating_sub(self.origin)
    }

    fn origin(&self) -> Duration {
        self.origin
    }

    fn wait_until(&self, t: Duration) {
        if let Some(d) = t.checked_sub(self.now()) {
            std::thread::sleep(d);
        }
    }
}

/// A virtual device buffer that drains at the sample rate: a write waits until it fits, as a
/// blocking ALSA write would, so the engine and the stream see real-time pace.
struct Pacer<C> {
    clock: C,
    buffer_ms: u32,
    rate: u32,
    buffer: u64,
    base: Duration,
    queued: u64,
}

impl<C: Monotonic> Pacer<C> {
    fn new(clock: C, buffer_ms: u32) -> Self {
        Self {
            clock,
            buffer_ms,
            rate: 1,
            buffer: 0,
            base: Duration::ZERO,
            queued: 0,
        }
    }

    fn start(&mut self, rate: u32) {
        self.rate = rate.max(1);
        self.buffer = u64::from(self.rate) * u64::from(self.buffer_ms) / 1000;
        self.base = self.clock.now();
        self.queued = 0;
    }

    fn played(&self, now: Duration) -> u64 {
        let f = now.saturating_sub(self.base).as_nanos() * u128::from(self.rate) / 1_000_000_000;
        u64::try_from(f).unwrap_or(u64::MAX)
    }

    /// Returns when the first of `frames` leaves the buffer.
    fn push(&mut self, frames: u64) -> Duration {
        let now = self.clock.now();
        // An empty buffer (pause, late writer) starts again from now instead of letting the
        // next writes through unpaced to catch up.
        if self.played(now) >= self.queued {
            self.base = now;
            self.queued = 0;
        }
        let need = (self.queued + frames).saturating_sub(self.buffer);
        if need > self.played(now) {
            let ns = (u128::from(need) * 1_000_000_000).div_ceil(u128::from(self.rate));
            let at = Duration::from_nanos(u64::try_from(ns).unwrap_or(u64::MAX));
            self.clock.wait_until(self.base + at);
        }
        let ns = u128::from(self.queued) * 1_000_000_000 / u128::from(self.rate);
        self.queued += frames;
        self.base + Duration::from_nanos(u64::try_from(ns).unwrap_or(u64::MAX))
    }

    fn origin(&self) -> Duration {
        self.clock.origin()
    }

    fn delay(&self) -> u64 {
        self.queued.saturating_sub(self.played(self.clock.now()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Wav,
    Raw,
}

impl FileKind {
    pub fn from_path(path: &Path) -> Self {
        match path.extension() {
            Some(e) if e.eq_ignore_ascii_case("wav") => Self::Wav,
            _ => Self::Raw,
        }
    }
}

const WAV_HEADER: usize = 44;

/// Writes what the player plays, at real-time pace, for tests against LMS and for a desktop
/// without a sound card. The file is rewritten at each `open`, and so are the stamps.
pub struct FileOutput<C: Monotonic = RealTime> {
    path: PathBuf,
    kind: FileKind,
    format: SampleFormat,
    pacer: Pacer<C>,
    stamps: Option<PathBuf>,
    open: Option<OpenFile>,
    buf: Vec<u8>,
}

struct OpenFile {
    out: BufWriter<File>,
    got: OutputFormat,
    data_bytes: u64,
    frames: u64,
    stamps: Option<BufWriter<File>>,
    line: String,
}

fn create(path: &Path) -> io::Result<File> {
    File::create(path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

impl FileOutput {
    pub fn new(
        path: impl Into<PathBuf>,
        kind: FileKind,
        format: SampleFormat,
        buffer_ms: u32,
    ) -> io::Result<Self> {
        Self::with_clock(path, kind, format, buffer_ms, RealTime::default())
    }
}

impl<C: Monotonic> FileOutput<C> {
    pub fn with_clock(
        path: impl Into<PathBuf>,
        kind: FileKind,
        format: SampleFormat,
        buffer_ms: u32,
        clock: C,
    ) -> io::Result<Self> {
        if kind == FileKind::Wav && format == SampleFormat::S24 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "WAV has no 24-in-32 sample layout",
            ));
        }
        let path = path.into();
        // Created now so that a bad path stops the app at start, not at the first track.
        create(&path)?;
        Ok(Self {
            path,
            kind,
            format,
            pacer: Pacer::new(clock, buffer_ms),
            stamps: None,
            open: None,
            buf: Vec::new(),
        })
    }

    /// Also writes, for each write, when its first frame leaves the virtual buffer:
    /// `<first frame> <frames> <CLOCK_MONOTONIC ns> 0 0`, the format of the bench's pacer
    /// (docs/software/tests.md).
    pub fn stamped(mut self, path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        // Checked before `create`, which would empty the capture.
        let capture = self.path.canonicalize();
        if path == self.path
            || path
                .canonicalize()
                .is_ok_and(|p| capture.is_ok_and(|c| c == p))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{}: also the capture file", path.display()),
            ));
        }
        create(&path)?;
        self.stamps = Some(path);
        Ok(self)
    }

    fn error(&self, e: io::Error) -> AudioError {
        AudioError::Device(format!("{}: {e}", self.path.display()))
    }

    fn header(&self, got: OutputFormat, data_bytes: u64) -> [u8; WAV_HEADER] {
        let bytes = u16::try_from(self.format.bytes()).unwrap_or(4);
        let align = got.channels.saturating_mul(bytes);
        let data = u32::try_from(data_bytes)
            .unwrap_or(u32::MAX)
            .min(u32::MAX - 36);
        let mut h = [0u8; WAV_HEADER];
        let fields: [&[u8]; 13] = [
            b"RIFF",
            &(data + 36).to_le_bytes(),
            b"WAVEfmt ",
            &16u32.to_le_bytes(),
            &1u16.to_le_bytes(),
            &got.channels.to_le_bytes(),
            &got.rate.to_le_bytes(),
            &got.rate.saturating_mul(u32::from(align)).to_le_bytes(),
            &align.to_le_bytes(),
            &(bytes * 8).to_le_bytes(),
            b"data",
            &data.to_le_bytes(),
            &[],
        ];
        let mut at = 0;
        for f in fields {
            h[at..at + f.len()].copy_from_slice(f);
            at += f.len();
        }
        h
    }

    fn finish(&mut self) -> io::Result<()> {
        let Some(mut o) = self.open.take() else {
            return Ok(());
        };
        if self.kind == FileKind::Wav {
            let h = self.header(o.got, o.data_bytes);
            o.out.seek(SeekFrom::Start(0))?;
            o.out.write_all(&h)?;
        }
        o.out.flush()
    }
}

impl<C: Monotonic> AudioOutput for FileOutput<C> {
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError> {
        self.close();
        if wanted.channels == 0 || wanted.rate == 0 {
            return Err(AudioError::Unsupported(wanted));
        }
        let mut out = BufWriter::new(File::create(&self.path).map_err(|e| self.error(e))?);
        if self.kind == FileKind::Wav {
            out.write_all(&self.header(wanted, 0))
                .map_err(|e| self.error(e))?;
        }
        let stamps = match &self.stamps {
            Some(p) => Some(BufWriter::new(create(p).map_err(|e| self.error(e))?)),
            None => None,
        };
        self.pacer.start(wanted.rate);
        self.open = Some(OpenFile {
            out,
            got: wanted,
            data_bytes: 0,
            frames: 0,
            stamps,
            line: String::new(),
        });
        Ok(wanted)
    }

    fn write(&mut self, samples: &[i32]) -> Result<usize, AudioError> {
        let o = self.open.as_mut().ok_or(AudioError::NotOpen)?;
        let frames = whole_frames(samples, usize::from(o.got.channels))?;
        self.buf.resize(samples.len() * self.format.bytes(), 0);
        let len = self.format.pack(samples, &mut self.buf);
        // Flushed at each write: tests read the file while it is open, and the end of a track
        // would otherwise stay in the buffer until the next track or the close.
        let data = self.buf.get(..len).unwrap_or_default();
        if let Err(e) = o.out.write_all(data).and_then(|()| o.out.flush()) {
            return Err(AudioError::Device(format!("{}: {e}", self.path.display())));
        }
        o.data_bytes += (samples.len() * self.format.bytes()) as u64;
        let at = self.pacer.origin() + self.pacer.push(frames as u64);
        if let Some(st) = o.stamps.as_mut().filter(|_| frames > 0) {
            o.line.clear();
            // Formatting into a String cannot fail.
            let _ = writeln!(o.line, "{} {frames} {} 0 0", o.frames, at.as_nanos());
            if let Err(e) = st.write_all(o.line.as_bytes()).and_then(|()| st.flush()) {
                return Err(AudioError::Device(format!("stamps: {e}")));
            }
        }
        o.frames += frames as u64;
        Ok(frames)
    }

    fn delay_frames(&mut self) -> Result<u64, AudioError> {
        self.open.as_ref().ok_or(AudioError::NotOpen)?;
        Ok(self.pacer.delay())
    }

    fn set_hw_volume(&mut self, _: Gain) -> Result<bool, AudioError> {
        Ok(false)
    }

    // The trait gives close no error path; a failed flush shows as a short file.
    fn close(&mut self) {
        let _ = self.finish();
    }

    fn take_xruns(&mut self) -> u32 {
        0
    }
}

impl<C: Monotonic> Drop for FileOutput<C> {
    fn drop(&mut self) {
        self.close();
    }
}

/// Discards the samples at real-time pace. ALSA's `null` device does not pace, so the
/// engine would spin through a whole track in a moment.
pub struct NullOutput<C: Monotonic = RealTime> {
    pacer: Pacer<C>,
    channels: Option<u16>,
}

impl NullOutput {
    pub fn new(buffer_ms: u32) -> Self {
        Self::with_clock(buffer_ms, RealTime::default())
    }
}

impl<C: Monotonic> NullOutput<C> {
    pub fn with_clock(buffer_ms: u32, clock: C) -> Self {
        Self {
            pacer: Pacer::new(clock, buffer_ms),
            channels: None,
        }
    }
}

impl<C: Monotonic> AudioOutput for NullOutput<C> {
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError> {
        if wanted.channels == 0 || wanted.rate == 0 {
            return Err(AudioError::Unsupported(wanted));
        }
        self.pacer.start(wanted.rate);
        self.channels = Some(wanted.channels);
        Ok(wanted)
    }

    fn write(&mut self, samples: &[i32]) -> Result<usize, AudioError> {
        let ch = self.channels.ok_or(AudioError::NotOpen)?;
        let frames = whole_frames(samples, usize::from(ch))?;
        self.pacer.push(frames as u64);
        Ok(frames)
    }

    fn delay_frames(&mut self) -> Result<u64, AudioError> {
        self.channels.ok_or(AudioError::NotOpen)?;
        Ok(self.pacer.delay())
    }

    fn set_hw_volume(&mut self, _: Gain) -> Result<bool, AudioError> {
        Ok(false)
    }

    fn close(&mut self) {
        self.channels = None;
    }

    fn take_xruns(&mut self) -> u32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use super::*;

    #[derive(Clone, Default)]
    struct FakeClock {
        now: Arc<Mutex<Duration>>,
        waits: Arc<Mutex<Vec<Duration>>>,
    }

    impl FakeClock {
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
        fn origin(&self) -> Duration {
            Duration::from_secs(5)
        }
    }

    const FMT: OutputFormat = OutputFormat {
        rate: 1000,
        channels: 2,
    };

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn writes_wait_for_room_in_a_buffer_that_drains_at_the_rate() {
        let clock = FakeClock::default();
        let mut out = NullOutput::with_clock(100, clock.clone());
        out.open(FMT).unwrap();
        // 100 frames fit in the 100 ms buffer at 1000 Hz: no wait.
        assert_eq!(out.write(&[0; 200]).unwrap(), 100);
        assert!(clock.waits().is_empty());
        assert_eq!(out.delay_frames().unwrap(), 100);
        // 50 more need 50 frames played first.
        out.write(&[0; 100]).unwrap();
        assert_eq!(clock.waits(), [ms(50)]);
        assert_eq!(out.delay_frames().unwrap(), 100);
        clock.advance(ms(30));
        assert_eq!(out.delay_frames().unwrap(), 70);
        // A write larger than the buffer waits until all but a buffer's worth has played.
        out.write(&[0; 600]).unwrap();
        assert_eq!(clock.waits(), [ms(350)]);
    }

    #[test]
    fn a_drained_buffer_starts_again_from_now() {
        let clock = FakeClock::default();
        let mut out = NullOutput::with_clock(100, clock.clone());
        out.open(FMT).unwrap();
        out.write(&[0; 200]).unwrap();
        clock.advance(Duration::from_secs(10));
        assert_eq!(out.delay_frames().unwrap(), 0);
        // After a pause the writer does not get ten seconds of unpaced writes.
        out.write(&[0; 200]).unwrap();
        out.write(&[0; 200]).unwrap();
        assert_eq!(clock.waits(), [Duration::from_secs(10) + ms(100)]);
    }

    #[test]
    fn the_null_output_takes_any_format_and_refuses_writes_when_closed() {
        let mut out = NullOutput::with_clock(100, FakeClock::default());
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        assert_eq!(out.delay_frames(), Err(AudioError::NotOpen));
        let odd = OutputFormat {
            rate: 7,
            channels: 5,
        };
        assert_eq!(out.open(odd), Ok(odd));
        assert_eq!(out.write(&[0; 10]).unwrap(), 2);
        let none = OutputFormat {
            rate: 7,
            channels: 0,
        };
        assert_eq!(out.open(none), Err(AudioError::Unsupported(none)));
        out.close();
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        assert_eq!(out.take_xruns(), 0);
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("melosik-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn the_extension_picks_the_container() {
        assert_eq!(FileKind::from_path(Path::new("/a/b.WAV")), FileKind::Wav);
        assert_eq!(FileKind::from_path(Path::new("b.wav")), FileKind::Wav);
        assert_eq!(FileKind::from_path(Path::new("b.raw")), FileKind::Raw);
        assert_eq!(FileKind::from_path(Path::new("b")), FileKind::Raw);
    }

    #[test]
    fn raw_files_hold_the_packed_samples_at_each_write_and_are_rewritten_at_each_open() {
        let path = tmp("raw.pcm");
        let clock = FakeClock::default();
        let mut out =
            FileOutput::with_clock(&path, FileKind::Raw, SampleFormat::S16, 50, clock).unwrap();
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        out.open(FMT).unwrap();
        assert_eq!(out.write(&[0x1234_5678, -0x1000_0000]).unwrap(), 1);
        out.close();
        assert_eq!(std::fs::read(&path).unwrap(), [0x34, 0x12, 0x00, 0xf0]);
        out.open(FMT).unwrap();
        out.write(&[0; 4]).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap().len(),
            8,
            "visible before the close"
        );
        assert_eq!(out.delay_frames().unwrap(), 2);
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        assert_eq!(out.take_xruns(), 0);
        drop(out);
        assert_eq!(std::fs::read(&path).unwrap().len(), 8);
    }

    #[test]
    fn a_wav_file_reads_back_with_its_format_and_samples() {
        use symphonia::core::codecs::CodecParameters;
        use symphonia::core::codecs::audio::AudioDecoderOptions;
        use symphonia::core::formats::probe::Hint;
        use symphonia::core::formats::{FormatOptions, TrackType};
        use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
        use symphonia::core::meta::MetadataOptions;

        let path = tmp("out.wav");
        let fmt = OutputFormat {
            rate: 44_100,
            channels: 2,
        };
        let samples: Vec<i32> = (0..2000).map(|i| (i - 1000) << 20).collect();
        let mut out = FileOutput::with_clock(
            &path,
            FileKind::Wav,
            SampleFormat::S32,
            50,
            FakeClock::default(),
        )
        .unwrap();
        out.open(fmt).unwrap();
        out.write(&samples[..1000]).unwrap();
        out.write(&samples[1000..]).unwrap();
        out.close();

        let file = File::open(&path).unwrap();
        let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
        let mut hint = Hint::new();
        hint.with_extension("wav");
        let mut reader = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .unwrap();
        let track = reader.default_track(TrackType::Audio).unwrap();
        let Some(CodecParameters::Audio(params)) = track.codec_params.clone() else {
            panic!("no audio parameters");
        };
        assert_eq!(params.sample_rate, Some(44_100));
        assert_eq!(params.channels.as_ref().map(|c| c.count()), Some(2));
        let mut dec = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .unwrap();
        let mut got: Vec<i32> = Vec::new();
        while let Some(p) = reader.next_packet().unwrap() {
            let mut part: Vec<i32> = Vec::new();
            dec.decode(&p).unwrap().copy_to_vec_interleaved(&mut part);
            got.extend_from_slice(&part);
        }
        assert_eq!(got, samples);
    }

    #[test]
    fn a_wav_header_carries_the_sample_width() {
        let path = tmp("narrow.wav");
        let mut out = FileOutput::with_clock(
            &path,
            FileKind::Wav,
            SampleFormat::S24Packed,
            50,
            FakeClock::default(),
        )
        .unwrap();
        out.open(FMT).unwrap();
        out.write(&[0x0102_0304, 0]).unwrap();
        out.close();
        let b = std::fs::read(&path).unwrap();
        assert_eq!(b.len(), WAV_HEADER + 6);
        assert_eq!(&b[4..8], &42u32.to_le_bytes());
        assert_eq!(&b[28..32], &6000u32.to_le_bytes());
        assert_eq!(&b[32..34], &6u16.to_le_bytes());
        assert_eq!(&b[34..36], &24u16.to_le_bytes());
        assert_eq!(&b[40..44], &6u32.to_le_bytes());
        assert_eq!(&b[44..47], &[0x03, 0x02, 0x01]);

        // Past 4 GiB the sizes saturate so that the RIFF size still fits its field.
        let h = out.header(FMT, u64::from(u32::MAX) + 1);
        assert_eq!(&h[4..8], &u32::MAX.to_le_bytes());
        assert_eq!(&h[40..44], &(u32::MAX - 36).to_le_bytes());

        // Within 36 bytes of 4 GiB the data size fits u32 but the RIFF size would not.
        let h = out.header(FMT, u64::from(u32::MAX) - 10);
        assert_eq!(&h[4..8], &u32::MAX.to_le_bytes());
        assert_eq!(&h[40..44], &(u32::MAX - 36).to_le_bytes());
    }

    #[test]
    fn bad_file_settings_fail_at_construction() {
        let e = FileOutput::new(tmp("x.wav"), FileKind::Wav, SampleFormat::S24, 50).err();
        assert_eq!(e.map(|e| e.kind()), Some(io::ErrorKind::InvalidInput));
        let missing = tmp("no-such-dir").join("x.wav");
        let e = FileOutput::new(&missing, FileKind::Wav, SampleFormat::S32, 50).err();
        assert_eq!(e.map(|e| e.kind()), Some(io::ErrorKind::NotFound));
        let mut out =
            FileOutput::new(tmp("bad.raw"), FileKind::Raw, SampleFormat::S32, 50).unwrap();
        assert_eq!(
            out.open(OutputFormat {
                rate: 0,
                channels: 2
            }),
            Err(AudioError::Unsupported(OutputFormat {
                rate: 0,
                channels: 2
            }))
        );
    }

    #[test]
    fn write_and_open_failures_are_device_errors() {
        // /dev/full refuses every write with ENOSPC.
        let mut out = FileOutput::with_clock(
            "/dev/full",
            FileKind::Raw,
            SampleFormat::S32,
            50,
            FakeClock::default(),
        )
        .unwrap();
        out.open(FMT).unwrap();
        assert!(matches!(out.write(&[0; 8192]), Err(AudioError::Device(_))));

        let dir = tmp("gone");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.wav");
        let mut out = FileOutput::with_clock(
            &path,
            FileKind::Wav,
            SampleFormat::S16,
            50,
            FakeClock::default(),
        )
        .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        match out.open(FMT) {
            Err(AudioError::Device(e)) => assert!(e.contains("x.wav"), "{e}"),
            other => panic!("{other:?}"),
        }
    }

    fn stamped(name: &str, clock: FakeClock) -> (FileOutput<FakeClock>, PathBuf) {
        let rec = tmp(&format!("{name}.rec"));
        let raw = tmp(&format!("{name}.raw"));
        let out = FileOutput::with_clock(raw, FileKind::Raw, SampleFormat::S32, 100, clock)
            .unwrap()
            .stamped(&rec)
            .unwrap();
        (out, rec)
    }

    #[test]
    fn stamps_say_when_the_first_frame_of_each_write_leaves_the_buffer() {
        let clock = FakeClock::default();
        let (mut out, rec) = stamped("stamps", clock.clone());
        assert_eq!(std::fs::read_to_string(&rec).unwrap(), "");
        out.open(FMT).unwrap();
        out.write(&[0; 200]).unwrap();
        out.write(&[0; 100]).unwrap();
        out.write(&[]).unwrap();
        // A drained buffer starts again from now: the next frame leaves now, not on the old
        // schedule.
        clock.advance(Duration::from_secs(10));
        out.write(&[0; 20]).unwrap();
        assert_eq!(
            std::fs::read_to_string(&rec).unwrap(),
            "0 100 5000000000 0 0\n100 50 5100000000 0 0\n150 10 15050000000 0 0\n"
        );
        out.open(FMT).unwrap();
        clock.advance(ms(1));
        out.write(&[0; 2]).unwrap();
        assert_eq!(
            std::fs::read_to_string(&rec).unwrap(),
            "0 1 15051000000 0 0\n"
        );
    }

    #[test]
    fn stamp_failures_are_errors() {
        let missing = tmp("no-such-dir").join("x.rec");
        let e = FileOutput::with_clock(
            tmp("unstamped.raw"),
            FileKind::Raw,
            SampleFormat::S32,
            50,
            FakeClock::default(),
        )
        .unwrap()
        .stamped(&missing)
        .err();
        assert_eq!(e.map(|e| e.kind()), Some(io::ErrorKind::NotFound));

        let raw = tmp("self.raw");
        let dir = raw.parent().unwrap();
        let alias = dir
            .join("..")
            .join(dir.file_name().unwrap())
            .join("self.raw");
        for same in [raw.clone(), alias] {
            let out = FileOutput::with_clock(
                &raw,
                FileKind::Raw,
                SampleFormat::S32,
                50,
                FakeClock::default(),
            );
            let e = out.unwrap().stamped(&same).err();
            assert_eq!(
                e.map(|e| e.kind()),
                Some(io::ErrorKind::InvalidInput),
                "{same:?}"
            );
        }

        let (out, _) = stamped("full", FakeClock::default());
        let mut out = out.stamped("/dev/full").unwrap();
        out.open(FMT).unwrap();
        assert!(matches!(out.write(&[0; 2]), Err(AudioError::Device(e)) if e.contains("stamps")));

        let dir = tmp("stamps-gone");
        std::fs::create_dir_all(&dir).unwrap();
        let (out, _) = stamped("gone", FakeClock::default());
        let mut out = out.stamped(dir.join("x.rec")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(out.open(FMT), Err(AudioError::Device(e)) if e.contains("x.rec")));
    }

    fn record(path: &Path) -> Vec<(u64, u64, u128)> {
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|l| {
                let f: Vec<&str> = l.split(' ').collect();
                assert_eq!((f.len(), f[3], f[4]), (5, "0", "0"), "{l:?}");
                (
                    f[0].parse().unwrap(),
                    f[1].parse().unwrap(),
                    f[2].parse().unwrap(),
                )
            })
            .collect()
    }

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

    #[test]
    fn the_record_covers_every_frame_once_and_never_leaves_before_the_write() {
        for seed in 1..=16 {
            let mut g = Lcg(seed);
            let clock = FakeClock::default();
            let (mut out, rec) = stamped(&format!("props{seed}"), clock.clone());
            out.open(FMT).unwrap();
            let mut written = Vec::new();
            for _ in 0..60 {
                // Pauses of up to 300 ms drain the 100 ms buffer now and then.
                if g.below(4) == 0 {
                    clock.advance(ms(g.below(300)));
                }
                let frames = 1 + g.below(300) as usize;
                let now = clock.now();
                assert_eq!(out.write(&vec![0; frames * 2]).unwrap(), frames);
                written.push((frames as u64, now));
                assert!(out.delay_frames().unwrap() <= 100, "seed {seed}");
            }
            drop(out);
            let lines = record(&rec);
            assert_eq!(lines.len(), written.len(), "seed {seed}");
            let mut first = 0;
            let mut last_at = 0;
            for ((f, n, at), (frames, now)) in lines.iter().zip(&written) {
                assert_eq!((*f, *n), (first, *frames), "seed {seed}");
                first += frames;
                let at = *at;
                let sent = (clock.origin() + *now).as_nanos();
                // The first frame leaves between now and one buffer from now.
                assert!(
                    (sent..=sent + 100_000_000).contains(&at),
                    "seed {seed}: {at} vs {sent}"
                );
                assert!(at >= last_at, "seed {seed}");
                last_at = at;
            }
            let raw = std::fs::metadata(tmp(&format!("props{seed}.raw"))).unwrap();
            assert_eq!(raw.len(), first * 2 * 4, "seed {seed}");
        }
    }

    #[test]
    fn a_full_buffer_keeps_the_frames_back_to_back_on_the_record() {
        let clock = FakeClock::default();
        let (mut out, rec) = stamped("backtoback", clock.clone());
        out.open(FMT).unwrap();
        let mut g = Lcg(7);
        let sizes: Vec<u64> = (0..40).map(|_| 1 + g.below(250)).collect();
        for n in &sizes {
            out.write(&vec![0; *n as usize * 2]).unwrap();
        }
        // At 1000 Hz a frame is a millisecond: each block starts where the last one ends,
        // whatever the waits in between.
        let mut at = 5_000_000_000u128;
        for ((_, n, got), size) in record(&rec).iter().zip(&sizes) {
            assert_eq!((*n, *got), (*size, at));
            at += u128::from(*size) * 1_000_000;
        }
    }

    #[test]
    fn nothing_is_recorded_unless_a_stamp_file_is_given() {
        let dir = tmp("unstamped-dir");
        std::fs::create_dir_all(&dir).unwrap();
        let mut out = FileOutput::with_clock(
            dir.join("a.raw"),
            FileKind::Raw,
            SampleFormat::S32,
            100,
            FakeClock::default(),
        )
        .unwrap();
        out.open(FMT).unwrap();
        out.write(&[0; 20]).unwrap();
        out.open(FMT).unwrap();
        out.write(&[0; 20]).unwrap();
        drop(out);
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["a.raw"]);
    }

    #[test]
    fn a_reopen_restarts_the_record_with_the_new_rate() {
        let clock = FakeClock::default();
        let (mut out, rec) = stamped("reopen-rate", clock.clone());
        out.open(FMT).unwrap();
        out.write(&[0; 60]).unwrap();
        out.write(&[0; 60]).unwrap();
        clock.advance(ms(3));
        // Another rate and channel count: frames count from zero again and are paced at 500 Hz.
        out.open(OutputFormat {
            rate: 500,
            channels: 1,
        })
        .unwrap();
        out.write(&[0; 10]).unwrap();
        out.write(&[0; 10]).unwrap();
        let origin = 5_000_000_000u128;
        let t = origin + 3_000_000;
        assert_eq!(
            record(&rec),
            [(0, 10, t), (10, 10, t + 20_000_000)],
            "the old record is gone"
        );
        // The same file is not appended to by a refused open either.
        assert!(
            out.open(OutputFormat {
                rate: 0,
                channels: 1
            })
            .is_err()
        );
        assert_eq!(record(&rec).len(), 2);
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        assert_eq!(record(&rec).len(), 2);
    }

    #[test]
    fn odd_empty_and_closed_writes_leave_the_record_consistent() {
        let clock = FakeClock::default();
        let (mut out, rec) = stamped("edges", clock.clone());
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        out.open(FMT).unwrap();
        out.write(&[0; 4]).unwrap();
        // A write that is not a whole number of frames fails before it is stamped.
        assert!(out.write(&[0; 3]).is_err());
        // An empty write has no first frame to stamp.
        out.write(&[]).unwrap();
        out.write(&[0; 6]).unwrap();
        out.close();
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        let o = 5_000_000_000u128;
        assert_eq!(record(&rec), [(0, 2, o), (2, 3, o + 2_000_000)]);
        // After the close the record is complete on disk: it is flushed at each write.
        out.open(FMT).unwrap();
        assert_eq!(record(&rec), []);
    }

    #[test]
    fn the_real_clock_counts_from_its_monotonic_origin() {
        let before = clock_monotonic();
        let clock = RealTime::default();
        let (now, origin) = (clock.now(), clock.origin());
        assert!(
            origin >= before && origin <= clock_monotonic(),
            "{origin:?}"
        );
        assert!(now < Duration::from_secs(5), "{now:?}");
    }

    #[test]
    fn the_real_clock_holds_writes_to_the_sample_rate() {
        // On a thread so that a pacer gone wrong fails the test instead of sleeping for hours.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut out = NullOutput::new(10);
            out.open(OutputFormat {
                rate: 48_000,
                channels: 2,
            })
            .unwrap();
            let start = Instant::now();
            out.write(&[0; 9600]).unwrap();
            out.write(&[0; 9600]).unwrap();
            let _ = tx.send(start.elapsed());
        });
        let elapsed = rx.recv_timeout(Duration::from_secs(5));
        assert!(elapsed.is_ok(), "two 0.1 s writes still blocked after 5 s");
        // 0.2 s of audio less the 10 ms buffer; only a lower bound, which load cannot break.
        assert!(elapsed.unwrap() >= ms(150), "{elapsed:?}");
        RealTime::default().wait_until(Duration::ZERO);
    }

    #[test]
    fn the_real_clock_drains_the_delay() {
        let mut out = NullOutput::new(10);
        out.open(OutputFormat {
            rate: 48_000,
            channels: 2,
        })
        .unwrap();
        out.write(&[0; 1920]).unwrap();
        std::thread::sleep(ms(100));
        assert_eq!(out.delay_frames(), Ok(0));
    }
}
