//! Silences the server when the sound output stays away: a track held for nobody would play by
//! surprise, much later. Contract: docs/software/audio.md, "A sound output that goes away".

use std::net::Ipv4Addr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use melosik_core::alarm::SnoozeEnd;
use melosik_core::{Mac, Ringing, UiUpdate};
use melosik_lms::Client;
use melosik_net::HyperTransport;
use melosik_player::EngineStatus;
use tokio::sync::watch;
use tokio::time::{Instant, MissedTickBehavior, interval};

use crate::alarm::TELL_TIMEOUT;

/// How long a track waits for its output before the server is asked to pause.
const LIMIT: Duration = Duration::from_secs(10);

/// In a group, how long before the server is asked again whether this player is still in it.
const GROUP_AGAIN: Duration = Duration::from_secs(60);

/// The engine tells the state of its output through atomics, which wake nobody.
const LOOK: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Seen {
    missing: bool,
    /// A track waits for the output.
    held: bool,
    /// Counts the tracks asked while the output was already known to be missing.
    asked: u32,
    /// An alarm rings or is snoozed here.
    alarm: bool,
}

impl Seen {
    fn counts(self) -> bool {
        self.missing && self.held && !self.alarm
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Due {
    /// The message to show or to take away.
    message: Option<bool>,
    /// The track has waited long enough.
    silence: bool,
}

#[derive(Debug, Default)]
struct Limit {
    since: Option<Duration>,
    asked: u32,
    /// Once per absence: a message touched away does not come back at each count.
    shown: bool,
    /// The server said, during this count, that the player is in a group.
    grouped: bool,
}

impl Limit {
    fn look(&mut self, now: Duration, seen: Seen) -> Due {
        let mut due = Due::default();
        if !seen.missing {
            due.message = self.shown.then_some(false);
            *self = Self {
                asked: seen.asked,
                ..Self::default()
            };
            return due;
        }
        if seen.asked != self.asked {
            self.asked = seen.asked;
            self.since = None;
            self.grouped = false;
            self.shown = true;
            due.message = Some(true);
        }
        if !seen.counts() {
            self.since = None;
            self.grouped = false;
            return due;
        }
        let limit = if self.grouped { GROUP_AGAIN } else { LIMIT };
        if now.saturating_sub(*self.since.get_or_insert(now)) >= limit {
            // Counted again: the server may not have answered, or a group may be left.
            self.since = Some(now);
            due.silence = true;
            if !self.shown {
                self.shown = true;
                due.message = Some(true);
            }
        }
        due
    }
}

pub struct Followed {
    pub status: Arc<EngineStatus>,
    pub server: watch::Receiver<Option<Ipv4Addr>>,
    pub ringing: watch::Receiver<Option<Ringing>>,
    pub snoozed: watch::Receiver<Option<SnoozeEnd>>,
}

impl Followed {
    fn seen(&self) -> Seen {
        Seen {
            missing: self.status.output_missing.load(Relaxed),
            held: self.status.output_held.load(Relaxed),
            asked: self.status.asked_missing.load(Relaxed),
            alarm: self.ringing.borrow().is_some() || self.snoozed.borrow().is_some(),
        }
    }
}

/// Answers whether the player is in a group.
type Asking<'a> = Pin<Box<dyn Future<Output = Result<bool, String>> + Send + 'a>>;

/// What the journal already has about this absence, which can last for days.
#[derive(Debug, Default)]
struct Told {
    no_server: bool,
    grouped: bool,
    failed: bool,
}

fn first(told: &mut bool) -> bool {
    !std::mem::replace(told, true)
}

/// `grouped` tells whether the player shares its music with another one; `pause` silences what
/// the server plays on it.
pub async fn run<G, P>(
    followed: Followed,
    grouped: impl Fn(Ipv4Addr) -> G + Send + Sync,
    pause: impl Fn(Ipv4Addr) -> P + Send + Sync,
    post: impl Fn(UiUpdate),
) where
    G: Future<Output = Result<bool, String>> + Send,
    P: Future<Output = Result<(), String>> + Send,
{
    let (followed, grouped, pause) = (&followed, &grouped, &pause);
    let started = Instant::now();
    let mut limit = Limit::default();
    let mut told = Told::default();
    let mut asking: Option<Asking<'_>> = None;
    let mut asked = 0;
    let mut look = interval(LOOK);
    look.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let answered = async {
            match asking.as_mut() {
                Some(asking) => asking.await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = look.tick() => {}
            answer = answered => {
                asking = None;
                match answer {
                    Ok(grouped) => {
                        // A Play asked since has its own count, and its own question.
                        if asked == limit.asked {
                            limit.grouped = grouped;
                        }
                        if grouped && first(&mut told.grouped) {
                            tracing::info!("output missing: the group plays on without this player");
                        }
                    }
                    Err(e) => {
                        if first(&mut told.failed) {
                            tracing::warn!("output missing: the server is not silenced: {e}");
                        }
                    }
                }
                continue;
            }
        }
        let seen = followed.seen();
        if !seen.missing {
            told = Told::default();
        }
        let due = limit.look(started.elapsed(), seen);
        if let Some(shown) = due.message {
            post(UiUpdate::OutputMissing(shown));
        }
        if !due.silence || asking.is_some() {
            continue;
        }
        let Some(ip) = *followed.server.borrow() else {
            if first(&mut told.no_server) {
                tracing::warn!("output missing: no server to silence");
            }
            continue;
        };
        asked = seen.asked;
        asking = Some(Box::pin(async move {
            // A pause would silence the other rooms.
            if grouped(ip).await? {
                return Ok(true);
            }
            // The answer took its time: never pause an alarm, nor music that is heard again,
            // nor a track asked since, which has its own count.
            let now = followed.seen();
            if now.counts() && now.asked == seen.asked {
                tracing::info!("output missing for {LIMIT:?}: pausing");
                pause(ip).await?;
            }
            Ok(false)
        }));
    }
}

pub async fn grouped(ip: Ipv4Addr, port: u16, mac: Mac) -> Result<bool, String> {
    let transport = HyperTransport::new(&ip.to_string(), port, TELL_TIMEOUT);
    let grouped = Client::new(transport, mac).grouped().await;
    grouped.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
