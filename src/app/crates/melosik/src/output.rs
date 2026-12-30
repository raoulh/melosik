//! The audio output named by `audio.output`, and its retry when it is missing at start.

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::Duration;

use melosik_config::Audio;
use melosik_core::Gain;
use melosik_hal::{AudioError, AudioOutput, OutputFormat};
use melosik_linux::alsa::{AlsaOutput, AlsaPcm, SampleFormat};
use melosik_linux::file_output::{FileKind, FileOutput, NullOutput};

/// A USB DAC unplugged or a card not yet probed by the kernel must not stop the player.
pub const RETRY: Duration = Duration::from_secs(1);

/// Rate announced to LMS when `audio.rates` leaves it to the device.
pub const DEFAULT_MAX_RATE: u32 = 192_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputSpec {
    Null,
    File(PathBuf),
    Alsa(String),
}

impl OutputSpec {
    pub fn parse(text: &str) -> Self {
        match text {
            "null" => Self::Null,
            _ => match text.strip_prefix("file:") {
                Some(path) => Self::File(path.into()),
                None => Self::Alsa(text.into()),
            },
        }
    }
}

/// The output `audio.output` names, with a warning for the options it does not use.
pub fn spec(audio: &Audio) -> OutputSpec {
    let spec = OutputSpec::parse(&audio.output);
    if audio.file_stamps.is_some() && !matches!(spec, OutputSpec::File(_)) {
        tracing::warn!("audio.file_stamps ignored: audio.output is not a file:");
    }
    spec
}

pub fn max_rate(audio: &Audio) -> u32 {
    audio
        .rates
        .as_ref()
        .and_then(|rates| rates.iter().max().copied())
        .unwrap_or(DEFAULT_MAX_RATE)
}

pub type Built = Result<Box<dyn AudioOutput>, String>;

/// Opens what the spec names; an ALSA device is probed so that a missing one shows now.
pub fn build(spec: &OutputSpec, audio: &Audio) -> Built {
    let text = |e: io::Error| e.to_string();
    match spec {
        OutputSpec::Null => Ok(Box::new(NullOutput::new(audio.alsa_buffer_ms))),
        OutputSpec::File(path) => {
            let kind = FileKind::from_path(path);
            let out = FileOutput::new(path, kind, SampleFormat::S32, audio.alsa_buffer_ms);
            let out = match &audio.file_stamps {
                Some(stamps) => out.and_then(|o| o.stamped(stamps)),
                None => out,
            };
            Ok(Box::new(out.map_err(text)?))
        }
        OutputSpec::Alsa(name) => {
            let out = AlsaOutput::new(
                name,
                audio.alsa_buffer_ms,
                audio.alsa_periods,
                audio.rates.clone(),
                audio.mixer.as_deref(),
            )
            .map_err(text)?;
            out.probe().map_err(|e| e.to_string())?;
            Ok(Box::new(out))
        }
    }
}

/// Builds the output now, or hands it to a thread that retries every [`RETRY`]; the engine
/// gets an output either way and sees open errors until the device shows up. `ready` runs
/// once the output exists.
pub fn start(
    name: &str,
    mut build: impl FnMut() -> Built + Send + 'static,
    wait: impl FnMut(Duration) + Send + 'static,
    ready: impl FnOnce() + Send + 'static,
) -> io::Result<Output> {
    match build() {
        Ok(out) => {
            ready();
            Ok(Output::ready(out))
        }
        Err(e) => {
            tracing::warn!("audio.output \"{name}\": {e}; retried every {RETRY:?}");
            let (tx, rx) = sync_channel(1);
            std::thread::Builder::new()
                .name("melosik-output".into())
                .spawn(move || {
                    if retry_until_built(build, &tx, wait) {
                        ready();
                    }
                })?;
            Ok(Output::pending(rx))
        }
    }
}

/// True once the output is handed over; false when the engine side is gone.
pub fn retry_until_built(
    mut build: impl FnMut() -> Built,
    ready: &SyncSender<Box<dyn AudioOutput>>,
    mut wait: impl FnMut(Duration),
) -> bool {
    loop {
        wait(RETRY);
        match build() {
            Ok(out) => {
                tracing::info!("audio output available");
                return ready.send(out).is_ok();
            }
            Err(e) => tracing::debug!("audio output still missing: {e}"),
        }
    }
}

/// The engine's output: either the device, or a slot it arrives in once the retry succeeds.
pub struct Output {
    out: Option<Box<dyn AudioOutput>>,
    arriving: Option<Receiver<Box<dyn AudioOutput>>>,
}

impl Output {
    pub fn ready(out: Box<dyn AudioOutput>) -> Self {
        Self {
            out: Some(out),
            arriving: None,
        }
    }

    pub fn pending(arriving: Receiver<Box<dyn AudioOutput>>) -> Self {
        Self {
            out: None,
            arriving: Some(arriving),
        }
    }

    fn device(&mut self) -> Option<&mut Box<dyn AudioOutput>> {
        if self.out.is_none()
            && let Some(rx) = &self.arriving
        {
            match rx.try_recv() {
                Ok(out) => {
                    self.out = Some(out);
                    self.arriving = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.arriving = None,
            }
        }
        self.out.as_mut()
    }
}

impl AudioOutput for Output {
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError> {
        match self.device() {
            Some(out) => out.open(wanted),
            None => Err(AudioError::Device("audio output missing".into())),
        }
    }

    fn write(&mut self, samples: &[i32]) -> Result<usize, AudioError> {
        self.out.as_mut().ok_or(AudioError::NotOpen)?.write(samples)
    }

    fn delay_frames(&mut self) -> Result<u64, AudioError> {
        self.out.as_mut().ok_or(AudioError::NotOpen)?.delay_frames()
    }

    fn set_hw_volume(&mut self, gain: Gain) -> Result<bool, AudioError> {
        self.out
            .as_mut()
            .map_or(Ok(false), |out| out.set_hw_volume(gain))
    }

    fn retry_hw_volume(&mut self) {
        if let Some(out) = &mut self.out {
            out.retry_hw_volume();
        }
    }

    fn close(&mut self) {
        if let Some(out) = &mut self.out {
            out.close();
        }
    }

    fn take_xruns(&mut self) -> u32 {
        self.out.as_mut().map_or(0, |out| out.take_xruns())
    }

    fn present(&mut self) -> bool {
        self.device().is_some()
    }
}

/// Text of `melosik -l`.
pub fn listing(alsa: io::Result<Vec<AlsaPcm>>) -> String {
    let mut text = String::new();
    match alsa {
        Ok(pcms) => {
            for pcm in pcms {
                text.push_str(&pcm.name);
                if let Some(description) = pcm.description {
                    text.push_str(" - ");
                    text.push_str(&description.replace('\n', ", "));
                }
                text.push('\n');
            }
        }
        Err(e) => text.push_str(&format!("ALSA devices cannot be listed: {e}\n")),
    }
    text.push_str("null - discards the audio at real-time pace\n");
    text.push_str(
        "file:<path> - writes the audio to a file, WAV if it ends in .wav, raw otherwise",
    );
    text
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    const STEREO: OutputFormat = OutputFormat {
        rate: 44_100,
        channels: 2,
    };

    fn audio() -> Audio {
        Audio::default()
    }

    #[test]
    fn the_spec_names_null_a_file_or_an_alsa_device() {
        assert_eq!(OutputSpec::parse("null"), OutputSpec::Null);
        assert_eq!(
            OutputSpec::parse("file:/tmp/a.wav"),
            OutputSpec::File("/tmp/a.wav".into())
        );
        assert_eq!(
            OutputSpec::parse("hw:CARD=Amp,DEV=0"),
            OutputSpec::Alsa("hw:CARD=Amp,DEV=0".into())
        );
    }

    #[test]
    fn stamps_without_a_file_output_are_ignored_with_a_warning() {
        let mut a = audio();
        a.file_stamps = Some("out.rec".into());
        for (output, warned) in [("null", true), ("default", true), ("file:out.raw", false)] {
            a.output = output.into();
            let (spec, log) = crate::tests::logged(|| spec(&a));
            assert_eq!(spec, OutputSpec::parse(output));
            assert_eq!(log.contains("WARN"), warned, "{output}: {log}");
            assert_eq!(log.contains("audio.file_stamps"), warned, "{output}: {log}");
        }
        a.file_stamps = None;
        a.output = "null".into();
        assert_eq!(crate::tests::logged(|| spec(&a)).1, "");
    }

    #[test]
    fn the_max_rate_comes_from_the_configured_rates() {
        let mut a = audio();
        assert_eq!(max_rate(&a), DEFAULT_MAX_RATE);
        a.rates = Some(vec![44_100, 96_000, 48_000]);
        assert_eq!(max_rate(&a), 96_000);
    }

    #[test]
    fn null_and_file_outputs_open() {
        let dir = tempfile::tempdir().unwrap();
        let mut null = build(&OutputSpec::Null, &audio()).unwrap();
        assert_eq!(null.open(STEREO).unwrap(), STEREO);
        let path = dir.path().join("out.wav");
        let mut file = build(&OutputSpec::File(path.clone()), &audio()).unwrap();
        assert_eq!(file.open(STEREO).unwrap(), STEREO);
        let missing = dir.path().join("nowhere/out.wav");
        assert!(build(&OutputSpec::File(missing), &audio()).is_err());
    }

    #[test]
    fn a_file_output_writes_its_stamps_where_the_config_says() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = audio();
        a.file_stamps = Some(dir.path().join("out.rec"));
        let mut file = build(&OutputSpec::File(dir.path().join("out.raw")), &a).unwrap();
        file.open(STEREO).unwrap();
        file.write(&[0; 2]).unwrap();
        let rec = std::fs::read_to_string(dir.path().join("out.rec")).unwrap();
        assert!(rec.starts_with("0 1 "), "{rec}");
        a.file_stamps = Some(dir.path().join("nowhere/out.rec"));
        assert!(build(&OutputSpec::File(dir.path().join("out.raw")), &a).is_err());
    }

    #[test]
    fn no_record_is_written_when_the_stamp_option_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let a = audio();
        assert_eq!(a.file_stamps, None);
        let mut file = build(&OutputSpec::File(dir.path().join("out.raw")), &a).unwrap();
        file.open(STEREO).unwrap();
        for _ in 0..3 {
            file.write(&[0; 64]).unwrap();
        }
        file.close();
        drop(file);
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["out.raw"]);
    }

    #[test]
    fn a_missing_alsa_device_is_an_error_not_a_panic() {
        let e = build(&OutputSpec::Alsa("hw:CARD=NoSuchCard".into()), &audio());
        assert!(e.is_err());
        let mut a = audio();
        a.alsa_periods = 0;
        assert!(build(&OutputSpec::Alsa("default".into()), &a).is_err());
    }

    #[test]
    fn the_retry_waits_between_attempts() {
        let waits = Arc::new(Mutex::new(Vec::new()));
        let mut left = 2;
        let (tx, rx) = sync_channel(1);
        let seen = waits.clone();
        let handed = retry_until_built(
            || {
                if left == 0 {
                    return Ok(Box::new(NullOutput::new(40)) as Box<dyn AudioOutput>);
                }
                left -= 1;
                Err("absent".into())
            },
            &tx,
            move |d| seen.lock().unwrap().push(d),
        );
        assert!(handed);
        assert_eq!(*waits.lock().unwrap(), [RETRY; 3]);
        assert!(rx.try_recv().is_ok());
        drop(rx);
        let ok = || Ok(Box::new(NullOutput::new(40)) as Box<dyn AudioOutput>);
        assert!(!retry_until_built(ok, &tx, |_| {}));
    }

    #[test]
    fn a_missing_output_warns_and_is_picked_up_once_it_appears() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("later");
        let spec = OutputSpec::File(sub.join("out.raw"));
        let (waited_tx, waited) = sync_channel::<()>(0);
        let (go, go_rx) = sync_channel::<()>(0);
        let wait = move |d: Duration| {
            assert_eq!(d, RETRY);
            waited_tx.send(()).unwrap();
            go_rx.recv().unwrap();
        };
        let a = audio();
        let (opened_tx, opened) = sync_channel::<()>(1);
        let ready = move || opened_tx.send(()).unwrap();
        let (out, log) = crate::tests::logged(|| {
            start("file:later/out.raw", move || build(&spec, &a), wait, ready).unwrap()
        });
        let mut out = out;
        assert!(log.contains("WARN"), "{log}");
        assert!(log.contains("audio.output \"file:later/out.raw\""), "{log}");
        assert!(log.contains("retried every 1s"), "{log}");
        assert!(!out.present());
        assert!(matches!(out.open(STEREO), Err(AudioError::Device(_))));
        assert!(matches!(out.write(&[0; 4]), Err(AudioError::NotOpen)));
        assert!(matches!(out.delay_frames(), Err(AudioError::NotOpen)));
        out.retry_hw_volume();
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        assert_eq!(out.take_xruns(), 0);
        out.close();
        assert!(opened.try_recv().is_err());

        waited.recv().unwrap();
        go.send(()).unwrap();
        waited.recv().unwrap();
        std::fs::create_dir(&sub).unwrap();
        go.send(()).unwrap();
        // The thread drops its wait, hence `waited_tx`, once it has handed the output over.
        assert!(waited.recv().is_err());
        opened.recv().unwrap();
        assert!(out.present());
        assert_eq!(out.open(STEREO).unwrap(), STEREO);
        assert_eq!(out.write(&[0; 4]).unwrap(), 2);
        assert!(out.delay_frames().is_ok());
        out.retry_hw_volume();
        assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
        assert_eq!(out.take_xruns(), 0);
        out.close();
        assert!(sub.join("out.raw").exists());
    }

    #[test]
    fn an_output_built_at_once_is_ready_at_once() {
        let (opened_tx, opened) = sync_channel::<()>(1);
        let built = || Ok(Box::new(NullOutput::new(40)) as Box<dyn AudioOutput>);
        let ready = move || opened_tx.send(()).unwrap();
        let mut out = start("null", built, |_| panic!("no retry"), ready).unwrap();
        assert!(opened.try_recv().is_ok());
        assert_eq!(out.open(STEREO).unwrap(), STEREO);
    }

    #[test]
    fn an_output_whose_retry_ended_stays_missing() {
        let (tx, rx) = sync_channel(1);
        drop(tx);
        let mut out = Output::pending(rx);
        assert!(out.open(STEREO).is_err());
        assert!(out.open(STEREO).is_err());
    }

    #[test]
    fn the_listing_names_the_devices_and_the_other_outputs() {
        let pcms = vec![
            AlsaPcm {
                name: "default".into(),
                description: Some("Default\nPlayback".into()),
            },
            AlsaPcm {
                name: "hw:CARD=Amp".into(),
                description: None,
            },
        ];
        let text = listing(Ok(pcms));
        assert!(
            text.starts_with("default - Default, Playback\nhw:CARD=Amp\n"),
            "{text}"
        );
        assert!(
            text.contains("\nnull - ") && text.contains("\nfile:<path> - "),
            "{text}"
        );
        let text = listing(Err(io::Error::other("no card")));
        assert!(
            text.starts_with("ALSA devices cannot be listed: no card\n"),
            "{text}"
        );
    }
}
