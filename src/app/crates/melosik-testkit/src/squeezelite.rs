//! Reference squeezelite player of the LMS bench, started by the host script.

use std::path::PathBuf;
use std::time::Duration;

use melosik_core::Mac;

use crate::lms::{BenchError, LmsBench};
use crate::pcm::{self, Capture, PcmError, RawFormat, Width};

const STOP_TIMEOUT: Duration = Duration::from_secs(30);

/// Output sample width of the reference player's capture (squeezelite `-a`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bits {
    S16,
    S32,
}

impl Bits {
    pub fn width(self) -> Width {
        match self {
            Bits::S16 => Width::S16,
            Bits::S32 => Width::S32,
        }
    }
}

/// Per-test options of the reference player. Each one reaches squeezelite's command line; the
/// bench host refuses any value it does not know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerOptions {
    /// `-a`: sample width of the capture; 16 bits when unset.
    pub bits: Option<Bits>,
    /// `-r` with the async resampler: every track is converted to this rate, so the capture
    /// has it whatever the source; 44100 Hz when unset.
    pub rate: Option<u32>,
}

impl PlayerOptions {
    /// The request line of `start-player`; the options come after the MAC, in this order.
    fn request(&self, mac: Mac) -> String {
        let mut line = format!("start-player {mac}");
        match self.bits {
            Some(Bits::S16) => line.push_str(" -a 16"),
            Some(Bits::S32) => line.push_str(" -a 32"),
            None => {}
        }
        if let Some(rate) = self.rate {
            line.push_str(&format!(" -r {rate}"));
        }
        line
    }

    /// Rate of the capture.
    pub fn capture_rate(&self) -> u32 {
        self.rate.unwrap_or(44100)
    }

    /// Format of the capture file.
    pub fn capture_format(&self) -> RawFormat {
        RawFormat {
            width: self.bits.unwrap_or(Bits::S16).width(),
            rate: self.capture_rate(),
            channels: 2,
        }
    }
}

/// A squeezelite connected to the bench LMS, writing its output, paced in real time, to a
/// capture file; stopped, and its capture removed, on drop.
#[derive(Debug)]
pub struct ReferencePlayer {
    bench: LmsBench,
    mac: Mac,
    options: PlayerOptions,
}

impl ReferencePlayer {
    /// Returns once LMS lists the player as connected.
    pub fn start(bench: &LmsBench, mac: Mac, timeout: Duration) -> Result<Self, BenchError> {
        Self::start_with(bench, mac, PlayerOptions::default(), timeout)
    }

    pub fn start_with(
        bench: &LmsBench,
        mac: Mac,
        options: PlayerOptions,
        timeout: Duration,
    ) -> Result<Self, BenchError> {
        let player = Self {
            bench: bench.clone(),
            mac,
            options,
        };
        // After a timeout the host may still start the player; Drop sends a best-effort
        // stop, and `down` removes what is left by label.
        bench.request(&options.request(mac), timeout)?;
        Ok(player)
    }

    pub fn mac(&self) -> Mac {
        self.mac
    }

    pub fn options(&self) -> PlayerOptions {
        self.options
    }

    /// The capture file: raw stereo PCM, `options().capture_format()`. It grows while the
    /// player plays and is empty until then.
    pub fn capture(&self) -> PathBuf {
        let name: String = self.mac.to_string().chars().filter(|c| *c != ':').collect();
        self.bench.ctl().join("cap").join(format!("{name}.pcm"))
    }

    /// Reads what has been captured so far.
    pub fn read_capture(&self) -> Result<Capture, PcmError> {
        pcm::read_file(&self.capture(), self.options.capture_format())
    }
}

impl ReferencePlayer {
    /// Copies the capture to `<cargo target>/bench-captures/<mac>/`, which is mounted from the
    /// host, so a failed test leaves the audio to listen to after the containers are gone.
    fn keep_capture(&self) {
        // <target>/<profile>/deps/<test binary>
        let Some(target) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.ancestors().nth(3).map(PathBuf::from))
        else {
            return;
        };
        let dir = target
            .join("bench-captures")
            .join(self.mac.to_string().replace(':', ""));
        let dest = dir.join("reference.pcm");
        if std::fs::create_dir_all(&dir).is_ok() && std::fs::copy(self.capture(), &dest).is_ok() {
            eprintln!("reference capture kept: {}", dest.display());
        }
    }
}

impl Drop for ReferencePlayer {
    fn drop(&mut self) {
        // A player left behind is removed by `lms_bench.sh down`, by label.
        if std::thread::panicking() {
            self.keep_capture();
        }
        if let Err(e) = self
            .bench
            .request(&format!("stop-player {}", self.mac), STOP_TIMEOUT)
        {
            eprintln!("reference player {}: {e}", self.mac);
        }
        let _ = std::fs::remove_file(self.capture());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lms::tests::{Host, bench, temp_dir};

    const MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0xab]);

    #[test]
    fn start_and_drop_send_the_player_requests() {
        let ctl = temp_dir("player");
        let host = Host::start(&ctl, |_| Some(("ok", "ok".into())));
        let player = ReferencePlayer::start(&bench(&ctl), MAC, Duration::from_secs(10)).unwrap();
        assert_eq!(player.mac(), MAC);
        drop(player);
        assert_eq!(
            host.lines(),
            [
                "start-player 02:00:00:00:00:ab",
                "stop-player 02:00:00:00:00:ab"
            ]
        );
    }

    #[test]
    fn options_are_sent_on_the_request_line_in_a_fixed_order() {
        let ctl = temp_dir("options");
        let host = Host::start(&ctl, |_| Some(("ok", "ok".into())));
        let all = PlayerOptions {
            bits: Some(Bits::S32),
            rate: Some(48000),
        };
        drop(ReferencePlayer::start_with(&bench(&ctl), MAC, all, Duration::from_secs(10)).unwrap());
        let s16 = PlayerOptions {
            bits: Some(Bits::S16),
            rate: None,
        };
        drop(ReferencePlayer::start_with(&bench(&ctl), MAC, s16, Duration::from_secs(10)).unwrap());
        let rate = PlayerOptions {
            bits: None,
            rate: Some(22050),
        };
        drop(
            ReferencePlayer::start_with(&bench(&ctl), MAC, rate, Duration::from_secs(10)).unwrap(),
        );
        let lines: Vec<String> = host
            .lines()
            .into_iter()
            .filter(|l| l.starts_with("start"))
            .collect();
        assert_eq!(
            lines,
            [
                "start-player 02:00:00:00:00:ab -a 32 -r 48000",
                "start-player 02:00:00:00:00:ab -a 16",
                "start-player 02:00:00:00:00:ab -r 22050",
            ]
        );
    }

    #[test]
    fn the_capture_format_follows_the_options() {
        let d = PlayerOptions::default();
        assert_eq!(
            (d.capture_rate(), d.capture_format().width),
            (44100, Width::S16)
        );
        let o = PlayerOptions {
            bits: Some(Bits::S32),
            rate: Some(48000),
        };
        let f = o.capture_format();
        assert_eq!((f.width, f.rate, f.channels), (Width::S32, 48000, 2));
    }

    #[test]
    fn the_capture_is_read_from_the_cap_folder_and_removed_on_drop() {
        let ctl = temp_dir("capture");
        let _host = Host::start(&ctl, |_| Some(("ok", "ok".into())));
        std::fs::create_dir(ctl.join("cap")).unwrap();
        let player = ReferencePlayer::start(&bench(&ctl), MAC, Duration::from_secs(10)).unwrap();
        let path = ctl.join("cap/020000000 0ab.pcm".replace(' ', ""));
        assert_eq!(player.capture(), path);
        std::fs::write(&path, [1, 0, 2, 0, 3, 0, 4, 0]).unwrap();
        let cap = player.read_capture().unwrap();
        assert_eq!((cap.rate, cap.frames()), (44100, 2));
        drop(player);
        assert!(!path.exists());
    }

    #[test]
    fn a_capture_left_by_a_failed_start_is_removed_too() {
        let ctl = temp_dir("failed-capture");
        let _host = Host::start(&ctl, |_| Some(("err", "failed (rc=1)".into())));
        std::fs::create_dir(ctl.join("cap")).unwrap();
        let path = ctl.join("cap/02000000 00ab.pcm".replace(' ', ""));
        std::fs::write(&path, [0; 4]).unwrap();
        assert!(ReferencePlayer::start(&bench(&ctl), MAC, Duration::from_secs(10)).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_panicking_test_keeps_the_capture_under_the_cargo_target() {
        let ctl = temp_dir("kept");
        let _host = Host::start(&ctl, |_| Some(("ok", "ok".into())));
        std::fs::create_dir(ctl.join("cap")).unwrap();
        let mac = Mac([0x02, 0, 0, 0, 0xfe, 0xed]);
        let player = ReferencePlayer::start(&bench(&ctl), mac, Duration::from_secs(10)).unwrap();
        std::fs::write(player.capture(), [7u8; 8]).unwrap();
        let kept = std::env::current_exe()
            .unwrap()
            .ancestors()
            .nth(3)
            .unwrap()
            .join("bench-captures/0200000 0feed/reference.pcm".replace(' ', ""));
        let _ = std::fs::remove_file(&kept);
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = player;
            panic!("test failed");
        }));
        assert!(caught.is_err());
        assert_eq!(std::fs::read(&kept).unwrap(), [7u8; 8]);
        let _ = std::fs::remove_file(&kept);
    }

    #[test]
    fn refused_start_gives_no_player() {
        let ctl = temp_dir("refused");
        let host = Host::start(&ctl, |_| Some(("err", "failed (rc=1)".into())));
        let err = ReferencePlayer::start(&bench(&ctl), MAC, Duration::from_secs(10)).unwrap_err();
        assert!(err.to_string().contains("failed (rc=1)"), "{err}");
        assert_eq!(
            host.lines(),
            [
                "start-player 02:00:00:00:00:ab",
                "stop-player 02:00:00:00:00:ab"
            ]
        );
    }

    #[test]
    fn failed_stop_does_not_panic() {
        let ctl = temp_dir("stop");
        let host = Host::start(&ctl, |line| match line.starts_with("start") {
            true => Some(("ok", String::new())),
            false => Some(("err", "no such player".into())),
        });
        drop(ReferencePlayer::start(&bench(&ctl), MAC, Duration::from_secs(10)).unwrap());
        assert_eq!(host.lines().len(), 2);
    }
}
