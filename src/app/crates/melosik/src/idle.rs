//! Turns the player off when nobody uses it: feeds the count of `melosik_core::IdleCount`.
//! Contract: docs/software/ui.md, "Turn off when idle".

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use melosik_core::alarm::SnoozeEnd;
use melosik_core::{IdleCount, IdleDelay, Ringing};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};

use crate::night::Activity;
use crate::power::PowerPress;

/// How often the music of this device is looked at while LMS says that none plays: it goes on
/// from the buffer when LMS is away, and its end is told to nobody.
const LOOK: Duration = Duration::from_secs(5);

/// What holds the count or starts it again. A sender that is gone leaves its last value.
pub struct Followed {
    /// True in standby.
    pub standby: watch::Receiver<bool>,
    /// True while LMS says that some music plays, or may be about to say it.
    pub music: watch::Receiver<bool>,
    pub ringing: watch::Receiver<Option<Ringing>>,
    pub snoozed: watch::Receiver<Option<SnoozeEnd>>,
    pub delay: watch::Receiver<IdleDelay>,
    pub activity: Arc<Activity>,
    pub power: mpsc::Sender<PowerPress>,
}

impl Followed {
    fn holds(&self) -> bool {
        *self.standby.borrow()
            || *self.music.borrow()
            || self.ringing.borrow().is_some()
            || self.snoozed.borrow().is_some()
            || self.activity.screenless()
    }
}

/// `streams`: whether some music comes out of this device.
pub async fn run(mut followed: Followed, streams: impl Fn() -> bool) {
    let started = Instant::now();
    let mut count = IdleCount::new(*followed.delay.borrow_and_update());
    let mut uses = followed.activity.uses.load(Relaxed);
    loop {
        let now = started.elapsed();
        let holds = followed.holds();
        count.hold(now, holds || streams());
        if count.due().is_some_and(|due| due <= now) {
            tracing::info!("nothing plays and nobody touches the player: turning it off");
            // Counted again whatever becomes of the press: one that is not followed is not
            // repeated at once.
            count.used(now);
            followed.activity.idle_at.store(uses, Relaxed);
            if followed.power.try_send(PowerPress::Idle).is_err() {
                tracing::warn!("too many power presses waiting: still on");
            }
        }
        let never = *followed.delay.borrow() == IdleDelay::Never;
        let look = (!holds && !never)
            .then(|| started + count.due().map_or(now + LOOK, |due| due.min(now + LOOK)));
        let timer = async {
            match look {
                Some(at) => sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            biased;
            () = followed.activity.used.notified() => {
                uses = followed.activity.uses.load(Relaxed);
                count.used(started.elapsed());
            }
            Ok(()) = followed.standby.changed() => {}
            Ok(()) = followed.music.changed() => {}
            Ok(()) = followed.ringing.changed() => {}
            Ok(()) = followed.snoozed.changed() => {}
            Ok(()) = followed.delay.changed() => {
                count.set_delay(*followed.delay.borrow_and_update());
            }
            () = timer => {}
        }
    }
}

#[cfg(test)]
mod tests;
