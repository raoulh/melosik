use std::ffi::CString;
use std::io;
use std::time::{Duration, Instant};

use melosik_core::Gain;
use melosik_hal::{AudioError, AudioOutput, OutputFormat};

mod mixer;
mod pcm;

pub use pcm::{AlsaPcm, list_alsa_outputs};

/// Sample layout in the device buffer, little-endian, in the order the output prefers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleFormat {
    S32,
    /// 24 bits in the low bytes of 32.
    S24,
    /// 24 bits in 3 bytes.
    S24Packed,
    S16,
}

impl SampleFormat {
    pub const PREFERRED: [Self; 4] = [Self::S32, Self::S24, Self::S24Packed, Self::S16];

    pub fn bytes(self) -> usize {
        match self {
            Self::S32 | Self::S24 => 4,
            Self::S24Packed => 3,
            Self::S16 => 2,
        }
    }

    /// Converts full-scale samples; `out` holds at least `samples.len() * bytes()` bytes.
    /// Returns the number of bytes written.
    pub fn pack(self, samples: &[i32], out: &mut [u8]) -> usize {
        let n = self.bytes();
        let mut len = 0;
        for (s, o) in samples.iter().zip(out.chunks_exact_mut(n)) {
            let v = match self {
                Self::S32 => *s,
                Self::S24 | Self::S24Packed => s >> 8,
                Self::S16 => s >> 16,
            };
            o.copy_from_slice(&v.to_le_bytes()[..n]);
            len += n;
        }
        len
    }
}

/// An ALSA playback device. Nothing is opened before `open`, so a device that appears later
/// (USB DAC, sound server) is picked up at the next track.
///
/// `take_xruns` counts only the xruns met while writes keep up with the device. When the
/// caller stops writing for longer than the buffer (pause, starved stream), the drained device
/// is prepared again before the next write and that xrun is not counted: the caller already
/// knows it stopped. A `write` that makes no progress for about a second fails.
pub struct AlsaOutput {
    device: CString,
    buffer_us: u32,
    periods: u32,
    rates: Option<Vec<u32>>,
    mixer: Option<MixerSlot>,
    open: Option<Open>,
    xruns: u32,
}

struct Open<P = alsa::PCM> {
    pcm: P,
    format: SampleFormat,
    channels: usize,
    period_frames: usize,
    buf: Vec<u8>,
    /// Audio the device holds when full: a longer gap between writes has drained it.
    buffer: Duration,
    last_write: Option<Instant>,
}

impl<P: Pcm> Open<P> {
    fn write(
        &mut self,
        samples: &[i32],
        mut now: impl FnMut() -> Instant,
        xruns: &mut u32,
    ) -> io::Result<()> {
        if self
            .last_write
            .is_some_and(|t| now().saturating_duration_since(t) > self.buffer)
        {
            self.pcm.prepare().map_err(io::Error::from_raw_os_error)?;
        }
        let frame_bytes = self.channels * self.format.bytes();
        let wait_ms = wait_ms(self.buffer);
        for chunk in samples.chunks(self.period_frames * self.channels) {
            let len = self.format.pack(chunk, &mut self.buf);
            let bytes = self.buf.get(..len - len % frame_bytes).unwrap_or_default();
            write_all(&mut self.pcm, bytes, frame_bytes, wait_ms, xruns)?;
        }
        self.last_write = Some(now());
        Ok(())
    }
}

/// A few buffer times, capped so the engine thread keeps running its commands and beats.
fn wait_ms(buffer: Duration) -> u32 {
    let ms = buffer.as_millis().saturating_mul(3);
    u32::try_from(ms).unwrap_or(u32::MAX).clamp(1, 500)
}

impl AlsaOutput {
    /// `rates`: the rates announced to LMS, `None` to accept what the device takes. `mixer`:
    /// a simple control, `name` or `name,index`, on the card of `device`; `None` leaves the
    /// volume to the player.
    pub fn new(
        device: &str,
        buffer_ms: u32,
        periods: u32,
        rates: Option<Vec<u32>>,
        mixer: Option<&str>,
    ) -> io::Result<Self> {
        let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidInput, what.to_owned());
        if buffer_ms == 0 || periods == 0 {
            return Err(invalid(
                "ALSA buffer time and period count must be positive",
            ));
        }
        let device = CString::new(device).map_err(|_| invalid("ALSA device name has a NUL"))?;
        let mixer = match mixer {
            Some(m) => {
                let (name, index) = parse_control(m).ok_or_else(|| invalid("bad mixer control"))?;
                let ctl = card_of(device.to_str().unwrap_or_default());
                Some(MixerSlot::new(ctl, name, index))
            }
            None => None,
        };
        Ok(Self {
            device,
            buffer_us: buffer_ms.saturating_mul(1000),
            periods,
            rates,
            mixer,
            open: None,
            xruns: 0,
        })
    }

    fn device_error(&self, e: impl std::fmt::Display) -> AudioError {
        AudioError::Device(format!("{}: {e}", self.device.to_string_lossy()))
    }
}

impl AudioOutput for AlsaOutput {
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError> {
        self.close();
        if self
            .rates
            .as_ref()
            .is_some_and(|r| !r.contains(&wanted.rate))
        {
            return Err(AudioError::Unsupported(wanted));
        }
        let p =
            pcm::open(&self.device, wanted, self.buffer_us, self.periods).map_err(|e| match e {
                pcm::OpenError::Unsupported => AudioError::Unsupported(wanted),
                pcm::OpenError::Alsa(e) => self.device_error(e),
            })?;
        let channels = usize::from(p.got.channels);
        let buffer_us = p.buffer_frames.saturating_mul(1_000_000) / u64::from(p.got.rate.max(1));
        self.open = Some(Open {
            buf: vec![0; p.period_frames * channels * p.format.bytes()],
            pcm: p.pcm,
            format: p.format,
            channels,
            period_frames: p.period_frames,
            buffer: Duration::from_micros(buffer_us),
            last_write: None,
        });
        if let Some(m) = &mut self.mixer {
            m.retry();
        }
        Ok(p.got)
    }

    fn write(&mut self, samples: &[i32]) -> Result<usize, AudioError> {
        let o = self.open.as_mut().ok_or(AudioError::NotOpen)?;
        if let Err(e) = o.write(samples, Instant::now, &mut self.xruns) {
            return Err(AudioError::Device(format!(
                "{}: {e}",
                self.device.to_string_lossy()
            )));
        }
        Ok(samples.len() / o.channels)
    }

    fn delay_frames(&mut self) -> Result<u64, AudioError> {
        let o = self.open.as_ref().ok_or(AudioError::NotOpen)?;
        let d = o.pcm.delay().map_err(|e| self.device_error(e))?;
        Ok(u64::try_from(d).unwrap_or(0))
    }

    fn set_hw_volume(&mut self, gain: Gain) -> Result<bool, AudioError> {
        match &mut self.mixer {
            Some(m) => m.set(gain),
            None => Ok(false),
        }
    }

    // Dropped, not drained, as squeezelite does: a close is a stop or a format change, and
    // draining would block the audio thread for a whole buffer.
    fn close(&mut self) {
        if let Some(o) = self.open.take() {
            let _ = o.pcm.drop();
        }
    }

    fn take_xruns(&mut self) -> u32 {
        std::mem::take(&mut self.xruns)
    }
}

/// The calls of the write path, behind a seam so that recovery is tested without a card.
/// Errors are positive errno values.
trait Pcm {
    /// Returns the frames written.
    fn writei(&mut self, bytes: &[u8]) -> Result<usize, i32>;
    fn prepare(&mut self) -> Result<(), i32>;
    fn resume(&mut self) -> Result<(), i32>;
    /// Blocks until the device has room, without polling; `ETIMEDOUT` after `timeout_ms`.
    fn wait(&mut self, timeout_ms: u32) -> Result<(), i32>;
}

use rustix::io::Errno;

const EAGAIN: i32 = Errno::AGAIN.raw_os_error();
const EINTR: i32 = Errno::INTR.raw_os_error();
const EPIPE: i32 = Errno::PIPE.raw_os_error();
const ESTRPIPE: i32 = Errno::STRPIPE.raw_os_error();
const ETIMEDOUT: i32 = Errno::TIMEDOUT.raw_os_error();

/// Recoveries in a row without a frame written before the device is given up.
const MAX_RECOVERIES: u32 = 8;
/// Time spent waiting for room without a frame written before the device is given up.
const STALL_MS: u32 = 1000;

/// `snd_pcm_recover` is not used: on a suspend it polls `resume` with one-second waits.
/// Here a failed resume goes straight to `prepare`, and a device that keeps failing is an
/// error for the caller, which closes and reopens it later.
fn write_all(
    pcm: &mut impl Pcm,
    mut bytes: &[u8],
    frame_bytes: usize,
    wait_ms: u32,
    xruns: &mut u32,
) -> io::Result<()> {
    let mut stalls = 0;
    let mut waited = 0;
    while !bytes.is_empty() {
        match pcm.writei(bytes) {
            Ok(n) if n > 0 => {
                bytes = bytes.get(n * frame_bytes..).unwrap_or_default();
                (stalls, waited) = (0, 0);
                continue;
            }
            Ok(_) | Err(EINTR) => {}
            // A full buffer is the normal pace, not a stall.
            Err(EAGAIN) => {
                let timeout = wait_ms.min(STALL_MS - waited);
                match pcm.wait(timeout) {
                    Ok(()) | Err(EINTR) => continue,
                    Err(ETIMEDOUT) => {
                        waited += timeout;
                        if waited >= STALL_MS {
                            return Err(io::Error::other(format!(
                                "no room in the buffer for {STALL_MS} ms"
                            )));
                        }
                        continue;
                    }
                    Err(e) => recover(pcm, e, xruns)?,
                }
            }
            Err(e) => recover(pcm, e, xruns)?,
        }
        stalls += 1;
        if stalls > MAX_RECOVERIES {
            return Err(io::Error::other(format!(
                "no progress after {MAX_RECOVERIES} recoveries"
            )));
        }
    }
    Ok(())
}

fn recover(pcm: &mut impl Pcm, errno: i32, xruns: &mut u32) -> io::Result<()> {
    let failed = io::Error::from_raw_os_error;
    match errno {
        EPIPE => {
            *xruns += 1;
            pcm.prepare().map_err(failed)
        }
        ESTRPIPE => {
            *xruns += 1;
            if pcm.resume().is_err() {
                pcm.prepare().map_err(failed)?;
            }
            Ok(())
        }
        e => Err(failed(e)),
    }
}

/// The control device of the card a PCM name points to, the way squeezelite derives it:
/// `hw:1,0` and `plughw:1,0` give `hw:1`; other names are used as they are.
fn card_of(device: &str) -> String {
    let ctl = device.strip_prefix("plug").filter(|d| d.starts_with("hw:"));
    match ctl.or(device.strip_prefix("hw:").map(|_| device)) {
        Some(hw) => hw.rsplit_once(',').map_or(hw, |(card, _)| card).to_owned(),
        None => device.to_owned(),
    }
}

/// `Master` or `Master,1`.
fn parse_control(s: &str) -> Option<(String, u32)> {
    let (name, index) = match s.rsplit_once(',') {
        Some((n, i)) => (n, i.trim().parse().ok()?),
        None => (s, 0),
    };
    let name = name.trim();
    (!name.is_empty() && !name.contains('\0')).then(|| (name.to_owned(), index))
}

/// Millibels of a 16.16 gain; `None` is silence.
fn gain_millibel(g: u32) -> Option<i64> {
    (g > 0).then(|| (2000.0 * (f64::from(g) / f64::from(Gain::UNITY.left)).log10()).round() as i64)
}

/// Linear position of a gain in a raw volume range, for controls without dB information.
fn gain_raw(g: u32, min: i64, max: i64) -> i64 {
    let span = i128::from(max.saturating_sub(min).max(0));
    let unity = i128::from(Gain::UNITY.left);
    let v = (span * i128::from(g.min(Gain::UNITY.left)) + unity / 2) / unity;
    min.saturating_add(i64::try_from(v).unwrap_or(i64::MAX))
}

/// What a mixer control does with a gain; the real one needs a sound card.
trait Volume: Send {
    fn set(&mut self, gain: Gain) -> Result<(), String>;
}

type Attach = fn(&str, &str, u32) -> Result<Box<dyn Volume>, String>;

enum MixerState {
    Untried,
    Failed,
    Ready(Box<dyn Volume>),
}

/// A configured control that may be missing. The first failure is returned so the player
/// logs it once, then the volume stays in software until the next `open` tries again.
struct MixerSlot {
    ctl: String,
    name: String,
    index: u32,
    attach: Attach,
    state: MixerState,
}

impl MixerSlot {
    fn new(ctl: String, name: String, index: u32) -> Self {
        Self {
            ctl,
            name,
            index,
            attach: mixer::attach,
            state: MixerState::Untried,
        }
    }

    fn retry(&mut self) {
        if matches!(self.state, MixerState::Failed) {
            self.state = MixerState::Untried;
        }
    }

    fn set(&mut self, gain: Gain) -> Result<bool, AudioError> {
        if matches!(self.state, MixerState::Untried) {
            match (self.attach)(&self.ctl, &self.name, self.index) {
                Ok(v) => self.state = MixerState::Ready(v),
                Err(e) => return Err(self.fail(e)),
            }
        }
        match &mut self.state {
            MixerState::Ready(v) => match v.set(gain) {
                Ok(()) => Ok(true),
                Err(e) => Err(self.fail(e)),
            },
            _ => Ok(false),
        }
    }

    fn fail(&mut self, e: String) -> AudioError {
        self.state = MixerState::Failed;
        AudioError::Device(format!("mixer '{}' on {}: {e}", self.name, self.ctl))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    const EBUSY: i32 = Errno::BUSY.raw_os_error();
    const EIO: i32 = Errno::IO.raw_os_error();
    const ENODEV: i32 = Errno::NODEV.raw_os_error();

    #[derive(Default)]
    struct FakePcm {
        /// One answer per `writei`; once empty, everything is accepted.
        writes: VecDeque<Result<usize, i32>>,
        resume: Option<i32>,
        prepare: Option<i32>,
        /// One answer per `wait`; once empty, the device has room.
        waits: VecDeque<i32>,
        timeouts: Vec<u32>,
        calls: Vec<&'static str>,
        written: usize,
    }

    impl FakePcm {
        fn answering(writes: &[Result<usize, i32>]) -> Self {
            Self {
                writes: writes.iter().copied().collect(),
                ..Self::default()
            }
        }
    }

    impl Pcm for FakePcm {
        fn writei(&mut self, bytes: &[u8]) -> Result<usize, i32> {
            self.calls.push("write");
            let n = self.writes.pop_front().unwrap_or(Ok(bytes.len() / 8))?;
            self.written += n;
            Ok(n)
        }
        fn prepare(&mut self) -> Result<(), i32> {
            self.calls.push("prepare");
            self.prepare.map_or(Ok(()), Err)
        }
        fn resume(&mut self) -> Result<(), i32> {
            self.calls.push("resume");
            self.resume.map_or(Ok(()), Err)
        }
        fn wait(&mut self, timeout_ms: u32) -> Result<(), i32> {
            self.calls.push("wait");
            self.timeouts.push(timeout_ms);
            self.waits.pop_front().map_or(Ok(()), Err)
        }
    }

    const FRAME: usize = 8;

    fn run(pcm: &mut FakePcm, frames: usize) -> (io::Result<()>, u32) {
        let mut xruns = 0;
        let r = write_all(pcm, &vec![0; frames * FRAME], FRAME, 300, &mut xruns);
        (r, xruns)
    }

    #[test]
    fn short_writes_continue_until_every_frame_is_written() {
        let mut pcm = FakePcm::answering(&[Ok(3), Ok(0), Err(EINTR), Ok(4)]);
        let (r, xruns) = run(&mut pcm, 10);
        r.unwrap();
        assert_eq!((pcm.written, xruns), (10, 0));
        assert_eq!(pcm.calls.len(), 5);
    }

    #[test]
    fn an_underrun_is_prepared_counted_and_the_write_completes() {
        let mut pcm = FakePcm::answering(&[Ok(2), Err(EPIPE)]);
        let (r, xruns) = run(&mut pcm, 6);
        r.unwrap();
        assert_eq!((pcm.written, xruns), (6, 1));
        assert_eq!(pcm.calls, ["write", "write", "prepare", "write"]);
    }

    #[test]
    fn a_suspend_is_resumed_or_else_prepared_and_counted() {
        let mut pcm = FakePcm::answering(&[Err(ESTRPIPE)]);
        let (r, xruns) = run(&mut pcm, 4);
        r.unwrap();
        assert_eq!(xruns, 1);
        assert_eq!(pcm.calls, ["write", "resume", "write"]);

        let mut pcm = FakePcm::answering(&[Err(ESTRPIPE)]);
        pcm.resume = Some(EAGAIN);
        let (r, xruns) = run(&mut pcm, 4);
        r.unwrap();
        assert_eq!(xruns, 1);
        assert_eq!(pcm.calls, ["write", "resume", "prepare", "write"]);
    }

    #[test]
    fn a_failed_recovery_or_other_error_is_returned() {
        let mut pcm = FakePcm::answering(&[Err(EPIPE)]);
        pcm.prepare = Some(ENODEV);
        let (r, xruns) = run(&mut pcm, 4);
        assert_eq!(r.unwrap_err().raw_os_error(), Some(ENODEV));
        assert_eq!(xruns, 1);

        let mut pcm = FakePcm::answering(&[Err(ESTRPIPE)]);
        (pcm.resume, pcm.prepare) = (Some(EAGAIN), Some(EBUSY));
        assert_eq!(run(&mut pcm, 4).0.unwrap_err().raw_os_error(), Some(EBUSY));

        let mut pcm = FakePcm::answering(&[Ok(1), Err(EIO)]);
        let (r, _) = run(&mut pcm, 4);
        assert_eq!(r.unwrap_err().raw_os_error(), Some(EIO));
        assert_eq!(pcm.written, 1);
    }

    #[test]
    fn a_full_buffer_waits_for_room_without_counting_a_stall() {
        let full = [Err(EAGAIN); MAX_RECOVERIES as usize + 2];
        let mut pcm = FakePcm::answering(&full);
        pcm.waits = [EINTR].into();
        let (r, xruns) = run(&mut pcm, 4);
        r.unwrap();
        assert_eq!((pcm.written, xruns), (4, 0));
        assert_eq!(&pcm.calls[..4], ["write", "wait", "write", "wait"]);
        assert_eq!(pcm.calls.last(), Some(&"write"));
    }

    #[test]
    fn an_xrun_or_error_seen_while_waiting_is_handled_like_a_write_error() {
        let mut pcm = FakePcm::answering(&[Err(EAGAIN), Err(EAGAIN)]);
        pcm.waits = [EPIPE, ESTRPIPE].into();
        let (r, xruns) = run(&mut pcm, 4);
        r.unwrap();
        assert_eq!(xruns, 2);
        assert_eq!(
            pcm.calls,
            [
                "write", "wait", "prepare", "write", "wait", "resume", "write"
            ]
        );

        let mut pcm = FakePcm::answering(&[Err(EAGAIN)]);
        pcm.waits = [ENODEV].into();
        assert_eq!(run(&mut pcm, 4).0.unwrap_err().raw_os_error(), Some(ENODEV));
    }

    #[test]
    fn a_stalled_device_fails_the_write_after_a_second_of_waiting() {
        let mut pcm = FakePcm::answering(&[Err(EAGAIN); 50]);
        pcm.waits = [ETIMEDOUT; 50].into();
        let (r, xruns) = run(&mut pcm, 4);
        assert!(r.unwrap_err().to_string().contains("no room"));
        assert_eq!((pcm.written, xruns), (0, 0));
        assert_eq!(pcm.timeouts, [300, 300, 300, 100]);
        assert_eq!(pcm.timeouts.iter().sum::<u32>(), STALL_MS);

        // Progress gives the device a full second again.
        let mut answers = vec![Err(EAGAIN); 3];
        answers.push(Ok(1));
        answers.extend([Err(EAGAIN); 3]);
        let mut pcm = FakePcm::answering(&answers);
        pcm.waits = [ETIMEDOUT; 6].into();
        run(&mut pcm, 4).0.unwrap();
        assert_eq!(pcm.written, 4);
    }

    #[test]
    fn one_wait_lasts_a_few_buffer_times_and_at_most_half_a_second() {
        assert_eq!(wait_ms(Duration::from_millis(40)), 120);
        assert_eq!(wait_ms(Duration::from_millis(200)), 500);
        assert_eq!(wait_ms(Duration::ZERO), 1);
    }

    fn open_fake() -> Open<FakePcm> {
        Open {
            pcm: FakePcm::default(),
            format: SampleFormat::S32,
            channels: 2,
            period_frames: 4,
            buf: vec![0; 4 * FRAME],
            buffer: Duration::from_millis(100),
            last_write: None,
        }
    }

    #[test]
    fn a_write_after_the_device_drained_prepares_it_without_counting_an_xrun() {
        let mut o = open_fake();
        let now = std::cell::Cell::new(Instant::now());
        let mut xruns = 0;
        o.write(&[1; 8], || now.get(), &mut xruns).unwrap();
        assert_eq!(o.pcm.calls, ["write"]);

        now.set(now.get() + Duration::from_millis(150));
        o.write(&[1; 8], || now.get(), &mut xruns).unwrap();
        assert_eq!(o.pcm.calls, ["write", "prepare", "write"]);
        assert_eq!((o.pcm.written, xruns), (8, 0));
    }

    #[test]
    fn an_xrun_while_writes_keep_up_is_counted() {
        let mut o = open_fake();
        let now = std::cell::Cell::new(Instant::now());
        let mut xruns = 0;
        o.write(&[1; 8], || now.get(), &mut xruns).unwrap();

        now.set(now.get() + Duration::from_millis(50));
        o.pcm.writes = [Err(EPIPE)].into();
        o.write(&[1; 8], || now.get(), &mut xruns).unwrap();
        assert_eq!(o.pcm.calls, ["write", "write", "prepare", "write"]);
        assert_eq!((o.pcm.written, xruns), (8, 1));
    }

    #[test]
    fn a_device_that_never_progresses_is_given_up_without_hanging() {
        let stuck = [Err(EPIPE); MAX_RECOVERIES as usize + 1];
        let mut pcm = FakePcm::answering(&stuck);
        let (r, xruns) = run(&mut pcm, 4);
        assert!(r.unwrap_err().to_string().contains("no progress"));
        assert_eq!(xruns, MAX_RECOVERIES + 1);

        // Progress resets the count: as many xruns spread over a long write still complete.
        let mut answers = Vec::new();
        for _ in 0..=MAX_RECOVERIES {
            answers.extend([Err(EPIPE), Ok(1)]);
        }
        let mut pcm = FakePcm::answering(&answers);
        let (r, xruns) = run(&mut pcm, 20);
        r.unwrap();
        assert_eq!((pcm.written, xruns), (20, MAX_RECOVERIES + 1));
    }

    #[test]
    fn samples_are_packed_little_endian_at_each_width() {
        let s = [0x1234_5678, -2];
        let mut out = [0u8; 8];
        assert_eq!(SampleFormat::S32.pack(&s, &mut out), 8);
        assert_eq!(out, [0x78, 0x56, 0x34, 0x12, 0xfe, 0xff, 0xff, 0xff]);
        assert_eq!(SampleFormat::S24.pack(&s, &mut out), 8);
        assert_eq!(out, [0x56, 0x34, 0x12, 0x00, 0xff, 0xff, 0xff, 0xff]);
        let mut out = [0u8; 6];
        assert_eq!(SampleFormat::S24Packed.pack(&s, &mut out), 6);
        assert_eq!(out, [0x56, 0x34, 0x12, 0xff, 0xff, 0xff]);
        let mut out = [0u8; 4];
        assert_eq!(SampleFormat::S16.pack(&s, &mut out), 4);
        assert_eq!(out, [0x34, 0x12, 0xff, 0xff]);
        // A short buffer takes what fits.
        assert_eq!(SampleFormat::S16.pack(&s, &mut out[..3]), 2);
    }

    #[test]
    fn the_mixer_card_comes_from_the_device_name() {
        assert_eq!(card_of("hw:1,0"), "hw:1");
        assert_eq!(card_of("plughw:CARD=Amp,DEV=0"), "hw:CARD=Amp");
        assert_eq!(card_of("hw:2"), "hw:2");
        assert_eq!(card_of("plug:dmix"), "plug:dmix");
        assert_eq!(card_of("default"), "default");
    }

    #[test]
    fn mixer_controls_take_an_optional_index() {
        assert_eq!(parse_control("Master"), Some(("Master".into(), 0)));
        assert_eq!(parse_control("Digital, 2"), Some(("Digital".into(), 2)));
        assert_eq!(parse_control("PCM,x"), None);
        assert_eq!(parse_control(" ,1"), None);
        assert_eq!(parse_control("a\0b"), None);
    }

    #[test]
    fn gains_map_to_millibels_and_raw_steps() {
        assert_eq!(gain_millibel(0), None);
        assert_eq!(gain_millibel(Gain::UNITY.left), Some(0));
        assert_eq!(gain_millibel(Gain::UNITY.left / 2), Some(-602));
        assert_eq!(gain_millibel(Gain::UNITY.left / 10), Some(-2000));
        assert_eq!(gain_raw(0, -10, 90), -10);
        assert_eq!(gain_raw(Gain::UNITY.left / 2, 0, 255), 128);
        assert_eq!(gain_raw(Gain::UNITY.left * 2, 0, 255), 255);
        assert_eq!(gain_raw(Gain::UNITY.left, 5, 5), 5);
    }

    /// `true`: the control was unplugged.
    struct FakeVolume(bool);

    impl Volume for FakeVolume {
        fn set(&mut self, _: Gain) -> Result<(), String> {
            if self.0 {
                Err("unplugged".into())
            } else {
                Ok(())
            }
        }
    }

    fn output(mixer: Option<&str>) -> AlsaOutput {
        AlsaOutput::new("hw:3,0", 40, 4, None, mixer).unwrap()
    }

    #[test]
    fn without_a_mixer_the_volume_stays_in_software() {
        let mut out = output(None);
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        out.close();
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        assert_eq!(out.take_xruns(), 0);
    }

    #[test]
    fn a_present_mixer_takes_the_gain_even_while_closed() {
        let mut out = output(Some("Master,1"));
        let slot = out.mixer.as_mut().unwrap();
        assert_eq!(
            (slot.ctl.as_str(), slot.name.as_str(), slot.index),
            ("hw:3", "Master", 1)
        );
        slot.attach = |_, _, _| Ok(Box::new(FakeVolume(false)));
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(true));
        assert_eq!(out.set_hw_volume(Gain { left: 1, right: 1 }), Ok(true));
    }

    #[test]
    fn a_missing_mixer_fails_once_then_falls_back_until_the_next_open() {
        let mut out = output(Some("Master"));
        let slot = out.mixer.as_mut().unwrap();
        slot.attach = |_, _, _| Err("no such control".into());
        let e = out.set_hw_volume(Gain::UNITY).unwrap_err();
        assert!(
            e.to_string()
                .contains("mixer 'Master' on hw:3: no such control"),
            "{e}"
        );
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        out.mixer.as_mut().unwrap().retry();
        assert!(out.set_hw_volume(Gain::UNITY).is_err());
    }

    #[test]
    fn a_mixer_that_fails_later_falls_back_to_software() {
        let mut slot = MixerSlot::new("hw:0".into(), "PCM".into(), 0);
        slot.attach = |_, _, _| Ok(Box::new(FakeVolume(true)));
        assert!(slot.set(Gain::UNITY).is_err());
        assert_eq!(slot.set(Gain::UNITY), Ok(false));
        slot.retry();
        assert!(slot.set(Gain::UNITY).is_err());
    }

    #[test]
    fn bad_settings_are_refused_before_any_device_is_touched() {
        let e = |r: io::Result<AlsaOutput>| r.err().map(|e| e.kind());
        let bad = Some(io::ErrorKind::InvalidInput);
        assert_eq!(e(AlsaOutput::new("hw:0", 0, 4, None, None)), bad);
        assert_eq!(e(AlsaOutput::new("hw:0", 40, 0, None, None)), bad);
        assert_eq!(e(AlsaOutput::new("hw\x00", 40, 4, None, None)), bad);
        assert_eq!(e(AlsaOutput::new("hw:0", 40, 4, None, Some(""))), bad);
    }

    #[test]
    fn a_closed_output_refuses_writes_and_delay() {
        let mut out = output(None);
        assert_eq!(out.write(&[0; 4]), Err(AudioError::NotOpen));
        assert_eq!(out.delay_frames(), Err(AudioError::NotOpen));
    }
}
