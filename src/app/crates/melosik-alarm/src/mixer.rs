//! The volume of the player in the server, that a ring borrows from the music.

use std::time::Duration;

use melosik_core::{ServerAlarm, ServerAlarmState};

/// After the end of a ring, the server may still say that it plays, and it puts its own volume
/// back one second later. Longer than the time an order may take.
const SETTLED: Duration = Duration::from_secs(5);
/// How long the server may still tell the volume from before the one it was sent.
const SEEN_AFTER: Duration = Duration::from_millis(2500);
/// The volume of the music is asked again for that long, not for ever.
const RESTORE_FOR: Duration = Duration::from_secs(30);

/// The last volume sent for a ring, until the one of the music is back.
#[derive(Debug, Clone, Copy)]
struct Sent {
    volume: u8,
    at: Duration,
    seen: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Mixer {
    /// Before the ring, thus of the music.
    music: Option<u8>,
    /// Told last by the server.
    last: Option<u8>,
    /// Told last while its alarm was not idle.
    during: Option<u8>,
    playing: bool,
    idle: bool,
    sent: Option<Sent>,
    /// When no ring was left, here nor there.
    over: Option<Duration>,
    asked: Option<Duration>,
}

impl Mixer {
    pub(crate) fn told(&mut self, alarm: &ServerAlarm, state: ServerAlarmState) {
        self.last = alarm.volume;
        self.playing = alarm.playing;
        self.idle = state == ServerAlarmState::Idle;
        if let Some(sent) = self.sent.as_mut() {
            sent.seen |= alarm.volume == Some(sent.volume);
        }
        if !self.idle && alarm.volume.is_some() {
            self.during = alarm.volume;
        }
    }

    /// The server does not tell anything any more.
    pub(crate) fn lost(&mut self) {
        self.last = None;
        self.idle = false;
        self.over = None;
        self.asked = None;
    }

    pub(crate) fn last(&self) -> Option<u8> {
        self.last
    }

    pub(crate) fn send(&mut self, volume: u8, now: Duration) {
        self.sent = Some(Sent {
            volume,
            at: now,
            seen: false,
        });
    }

    /// The volume sent, as long as the server may still tell the one from before it.
    pub(crate) fn unseen(&self, now: Duration) -> Option<u8> {
        let sent = self.sent.filter(|s| !s.seen && !s.is_old(now))?;
        Some(sent.volume)
    }

    /// The volume to give back to the music, once the ring and the snooze are over on both sides
    /// and nothing plays. A volume chosen since is left alone.
    pub(crate) fn settle(&mut self, busy: bool, now: Duration) -> Option<u8> {
        if busy || !self.idle {
            self.over = None;
            self.asked = None;
            return None;
        }
        let over = now.saturating_sub(*self.over.get_or_insert(now));
        let volume = self.last?;
        let settled = over >= SETTLED;
        let of_ring = self.during == Some(volume);
        let Some(sent) = self.sent else {
            // The server may not have put its own back yet.
            if settled || !of_ring {
                self.music = Some(volume);
            }
            return None;
        };
        let give_up = if volume == sent.volume {
            // Music that plays on is heard at this volume: changing it later would surprise.
            self.music.is_none() || (self.playing && settled) || over >= RESTORE_FOR
        } else {
            let late = !sent.seen && !sent.is_old(now);
            settled || (!late && (self.music == Some(volume) || !of_ring))
        };
        if give_up {
            self.sent = None;
            self.asked = None;
            self.music = Some(volume);
            return None;
        }
        let waits = self
            .asked
            .is_some_and(|at| now.saturating_sub(at) < SETTLED);
        if volume != sent.volume || self.playing || waits {
            return None;
        }
        self.asked = Some(now);
        self.music
    }
}

impl Sent {
    fn is_old(&self, now: Duration) -> bool {
        now.saturating_sub(self.at) >= SEEN_AFTER
    }
}
