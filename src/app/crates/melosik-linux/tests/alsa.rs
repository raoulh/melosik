//! The ALSA output against the `null` and `file` plugins, which need no sound card. Each test
//! runs again in a child process whose ALSA configuration is `asound.conf` next to this file:
//! libasound reads its configuration once per process.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::Command;

use melosik_core::Gain;
use melosik_hal::{AudioError, AudioOutput, OutputFormat};
use melosik_linux::alsa::{AlsaOutput, list_alsa_outputs};

const CHILD: &str = "MELOSIK_ALSA_TEST_CHILD";

fn sandboxed(name: &str, body: impl FnOnce()) {
    let _ = stderr_of(name, body);
}

/// What the child wrote to stderr; `None` in the child itself.
fn stderr_of(name: &str, body: impl FnOnce()) -> Option<String> {
    if std::env::var_os(CHILD).is_some() {
        body();
        return None;
    }
    let conf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/asound.conf");
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env("ALSA_CONFIG_PATH", conf)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}{stderr}");
    assert!(text.contains("1 passed"), "{name} did not run: {text}");
    Some(stderr.into_owned())
}

const CD: OutputFormat = OutputFormat {
    rate: 44_100,
    channels: 2,
};

fn null(rates: Option<Vec<u32>>, mixer: Option<&str>) -> AlsaOutput {
    AlsaOutput::new("melosik_null", 40, 4, rates, mixer).unwrap()
}

#[test]
fn the_null_device_opens_takes_every_frame_and_closes() {
    sandboxed("the_null_device_opens_takes_every_frame_and_closes", || {
        let mut out = null(None, None);
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        assert_eq!(out.open(CD), Ok(CD));
        assert_eq!(out.write(&vec![0; 2 * 10_000]), Ok(10_000));
        assert!(out.delay_frames().is_ok());
        assert_eq!(out.take_xruns(), 0);
        let mono = OutputFormat {
            rate: 96_000,
            channels: 1,
        };
        assert_eq!(out.open(mono), Ok(mono));
        assert_eq!(out.write(&[0; 333]), Ok(333));
        out.close();
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        assert_eq!(out.delay_frames(), Err(AudioError::NotOpen));
    });
}

#[test]
fn a_probe_finds_a_present_device_and_names_a_missing_one() {
    sandboxed(
        "a_probe_finds_a_present_device_and_names_a_missing_one",
        || {
            let mut out = null(None, None);
            assert_eq!(out.probe(), Ok(()));
            assert_eq!(out.open(CD), Ok(CD));
            assert_eq!(out.probe(), Ok(()), "an open output is present");
            let missing = AlsaOutput::new("melosik_absent", 40, 4, None, None).unwrap();
            match missing.probe() {
                Err(AudioError::Device(text)) => {
                    assert!(text.starts_with("melosik_absent: "), "{text}")
                }
                other => panic!("{other:?}"),
            }
        },
    );
}

#[test]
fn a_missing_device_and_its_mixer_write_nothing_to_stderr() {
    const HUSHED: &str = "from here through the output";
    let stderr = stderr_of(
        "a_missing_device_and_its_mixer_write_nothing_to_stderr",
        || {
            // The control: an open that does not go through the output writes its lines.
            let device = std::ffi::CString::new("melosik_absent").unwrap();
            assert!(alsa::PCM::open(&device, alsa::Direction::Playback, true).is_err());
            eprintln!("{HUSHED}");
            let mut mixer = null(None, Some("Master"));
            assert!(mixer.set_hw_volume(Gain::UNITY).is_err());
            let mut missing = AlsaOutput::new("melosik_absent", 40, 4, None, None).unwrap();
            for _ in 0..3 {
                assert!(matches!(missing.probe(), Err(AudioError::Device(_))));
                assert!(matches!(missing.open(CD), Err(AudioError::Device(_))));
            }
        },
    );
    if let Some(text) = stderr {
        let (before, after) = text.split_once(HUSHED).unwrap();
        assert!(before.contains("ALSA lib"), "{text}");
        assert!(!after.contains("ALSA lib"), "{text}");
    }
}

#[test]
fn a_partial_frame_is_refused_and_a_short_stream_closes_without_hanging() {
    sandboxed(
        "a_partial_frame_is_refused_and_a_short_stream_closes_without_hanging",
        || {
            let mut out = null(None, None);
            assert_eq!(out.open(CD), Ok(CD));
            assert_eq!(
                out.write(&[0; 5]),
                Err(AudioError::PartialFrame {
                    samples: 5,
                    channels: 2
                })
            );
            // Less than the buffer, closed at once: close drops it instead of waiting for it.
            assert_eq!(out.write(&[0; 2 * 10]), Ok(10));
            out.close();
            assert_eq!(out.open(CD), Ok(CD));
        },
    );
}

#[test]
fn the_file_plugin_receives_every_sample_in_the_negotiated_format() {
    sandboxed(
        "the_file_plugin_receives_every_sample_in_the_negotiated_format",
        || {
            let path =
                std::env::temp_dir().join(format!("melosik-alsa-{}.raw", std::process::id()));
            let device = format!("melosik_file:FILE=\"{}\"", path.display());
            let mut out = AlsaOutput::new(&device, 40, 4, None, None).unwrap();
            assert_eq!(out.open(CD), Ok(CD));
            let samples: Vec<i32> = (0..2 * 4410).map(|i| i * 0x0001_0001).collect();
            assert_eq!(out.write(&samples), Ok(4410));
            out.close();
            let bytes = std::fs::read(&path).unwrap();
            std::fs::remove_file(&path).unwrap();
            // The null slave takes S32 first, so the file holds the samples unchanged.
            let expected: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            assert_eq!(bytes.len(), expected.len());
            assert!(bytes == expected);
        },
    );
}

#[test]
fn open_reports_the_format_the_device_accepted() {
    sandboxed("open_reports_the_format_the_device_accepted", || {
        let mut out = AlsaOutput::new("melosik_stereo", 40, 4, None, None).unwrap();
        let mono = OutputFormat {
            rate: 44_100,
            channels: 1,
        };
        assert_eq!(out.open(mono), Ok(CD));
        assert_eq!(out.write(&[0; 2 * 100]), Ok(100));
    });
}

#[test]
fn a_missing_device_is_an_open_error() {
    sandboxed("a_missing_device_is_an_open_error", || {
        let mut out = AlsaOutput::new("melosik_missing", 40, 4, None, None).unwrap();
        match out.open(CD) {
            Err(AudioError::Device(e)) => assert!(e.contains("melosik_missing"), "{e}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
    });
}

#[test]
fn a_rate_outside_the_configured_ones_is_refused() {
    sandboxed("a_rate_outside_the_configured_ones_is_refused", || {
        let mut out = null(Some(vec![48_000, 96_000]), None);
        assert_eq!(out.open(CD), Err(AudioError::Unsupported(CD)));
        assert_eq!(out.write(&[0; 2]), Err(AudioError::NotOpen));
        let hi = OutputFormat {
            rate: 96_000,
            channels: 2,
        };
        assert_eq!(out.open(hi), Ok(hi));
    });
}

#[test]
fn the_listing_shows_playback_devices_with_their_description() {
    sandboxed(
        "the_listing_shows_playback_devices_with_their_description",
        || {
            let all = list_alsa_outputs().unwrap();
            let null = all.iter().find(|p| p.name == "melosik_null").unwrap();
            assert_eq!(
                null.description.as_deref(),
                Some("Test output that discards everything")
            );
        },
    );
}

#[test]
fn a_missing_mixer_is_reported_once_per_open_then_left_to_software() {
    sandboxed(
        "a_missing_mixer_is_reported_once_per_open_then_left_to_software",
        || {
            let mut out = null(None, Some("Master"));
            assert!(matches!(
                out.set_hw_volume(Gain::UNITY),
                Err(AudioError::Device(_))
            ));
            assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
            out.open(CD).unwrap();
            assert!(matches!(
                out.set_hw_volume(Gain::UNITY),
                Err(AudioError::Device(_))
            ));
            assert_eq!(out.set_hw_volume(Gain::UNITY), Ok(false));
            assert_eq!(null(None, None).set_hw_volume(Gain::UNITY), Ok(false));
        },
    );
}
