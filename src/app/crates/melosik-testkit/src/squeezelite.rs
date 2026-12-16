//! Reference squeezelite player of the LMS bench, started by the host script.

use std::time::Duration;

use melosik_core::Mac;

use crate::lms::{BenchError, LmsBench};

const STOP_TIMEOUT: Duration = Duration::from_secs(30);

/// A squeezelite with null output, connected to the bench LMS; stopped on drop.
#[derive(Debug)]
pub struct ReferencePlayer {
    bench: LmsBench,
    mac: Mac,
}

impl ReferencePlayer {
    /// Returns once LMS lists the player as connected.
    pub fn start(bench: &LmsBench, mac: Mac, timeout: Duration) -> Result<Self, BenchError> {
        bench.request(&format!("start-player {mac}"), timeout)?;
        Ok(Self {
            bench: bench.clone(),
            mac,
        })
    }

    pub fn mac(&self) -> Mac {
        self.mac
    }
}

impl Drop for ReferencePlayer {
    fn drop(&mut self) {
        // A player left behind is removed by `lms_bench.sh down`, by label.
        if let Err(e) = self
            .bench
            .request(&format!("stop-player {}", self.mac), STOP_TIMEOUT)
        {
            eprintln!("reference player {}: {e}", self.mac);
        }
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
    fn refused_start_gives_no_player() {
        let ctl = temp_dir("refused");
        let host = Host::start(&ctl, |_| Some(("err", "failed (rc=1)".into())));
        let err = ReferencePlayer::start(&bench(&ctl), MAC, Duration::from_secs(10)).unwrap_err();
        assert!(err.to_string().contains("failed (rc=1)"), "{err}");
        assert_eq!(host.lines(), ["start-player 02:00:00:00:00:ab"]);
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
