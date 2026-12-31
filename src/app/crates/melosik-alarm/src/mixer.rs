//! The volume of the player in the server, that a ring borrows from the music.

use std::time::Duration;

use melosik_core::{ServerAlarm, ServerAlarmState};

/// After the end of a ring, the server may still say that it plays, and it puts its own volume
/// back one second later. Longer than the time an order may take.
const SETTLED: Duration = Duration::from_secs(5);
/// How long the server may still tell the volume from before the one it was sent.
const SEEN_AFTER: Duration = Duration::from_millis(2500);
/// A volume is asked again for that long, not for ever.
const RESTORE_FOR: Duration = Duration::from_secs(30);

/// The last volume sent for a ring, until the one of the music is back.
#[derive(Debug, Clone, Copy)]
struct Sent {
    volume: u8,
    /// All of them, one bit each. The last one may never have left, or have been lost: the server
    /// then stays at an earlier one.
    levels: u128,
    at: Duration,
    seen: bool,
    /// When the ring first asked for it, while the server is not known to keep it.
    owed: Option<Duration>,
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
    /// When a volume was last chosen here for the music. It is sent without the alarm.
    chosen: Option<Duration>,
    /// That volume, until the server tells one.
    untold: Option<u8>,
    /// The volume of the music from before an untold choice. The server may have noted it as the
    /// one to put back after the ring: told then, it is not chosen by anybody.
    replaced: Option<u8>,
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
        // While it rings, the volume told is the one of the alarm, or a choice taken after it.
        if state != ServerAlarmState::Ringing && alarm.volume.is_some() {
            self.untold = None;
        }
    }

    /// The server does not tell anything any more.
    pub(crate) fn lost(&mut self) {
        self.last = None;
        self.idle = false;
        self.over = None;
        self.asked = None;
    }

    /// Another server: a volume chosen for the one left is not for the music of this one.
    pub(crate) fn moved(&mut self) {
        self.untold = None;
    }

    pub(crate) fn last(&self) -> Option<u8> {
        self.last
    }

    pub(crate) fn send(&mut self, volume: u8, now: Duration) {
        self.sent = Some(Sent {
            volume,
            levels: self.sent.map_or(0, |sent| sent.levels)
                | bit(volume)
                | self.replaced.map_or(0, bit),
            at: now,
            seen: false,
            owed: Some(now),
        });
    }

    /// Another ring begins: what the one before it asked for is not its own. Whether a volume
    /// just chosen for the music may still replace the one that the server sets for this ring.
    pub(crate) fn begin(&mut self, now: Duration) -> bool {
        if let Some(sent) = self.sent.as_mut() {
            sent.owed = None;
        }
        self.replaced = None;
        if let Some(volume) = self.untold.take() {
            self.replaced = self.music.replace(volume);
        }
        self.chosen
            .is_some_and(|at| now.saturating_sub(at) < SETTLED)
    }

    /// Whether the ring has to send its `level` again. An order may be lost, or be followed by an
    /// older one for the music, and an old volume may read as its effect: only the volume told
    /// once it is due counts. Later, another one is a choice made elsewhere.
    pub(crate) fn ask_again(&mut self, level: u8, now: Duration) -> bool {
        let (Some(last), Some(sent)) = (self.last, self.sent.as_mut()) else {
            return false;
        };
        let Some(since) = sent.owed.filter(|_| sent.is_old(now)) else {
            return false;
        };
        if last == sent.volume || now.saturating_sub(since) >= RESTORE_FOR {
            sent.owed = None;
            return false;
        }
        (sent.volume, sent.at, sent.seen) = (level, now, false);
        sent.levels |= bit(level);
        true
    }

    /// The volume sent, as long as the server may still tell the one from before it.
    pub(crate) fn unseen(&self, now: Duration) -> Option<u8> {
        let sent = self.sent.filter(|s| !s.seen && !s.is_old(now))?;
        Some(sent.volume)
    }

    /// The volume of the music, as long as the server holds the one of a ring that is over, or
    /// tells none.
    pub(crate) fn owed(&self) -> Option<u8> {
        let borrowed = self.sent.is_some() || self.during.is_some();
        let of_ring = self.last.is_none_or(|volume| {
            self.during == Some(volume) || self.sent.is_some_and(|sent| sent.holds(volume))
        });
        self.music.filter(|_| borrowed && of_ring)
    }

    /// The knob counted from the volume owed: this one takes its place.
    pub(crate) fn choose(&mut self, volume: u8, now: Duration) {
        self.music = Some(volume);
        self.untold = None;
        self.chosen = Some(now);
    }

    /// Its order may still replace the volume that the server sets for a ring.
    pub(crate) fn choose_untold(&mut self, volume: u8, now: Duration) {
        // During a snooze the knob counts from the level of the ring: that is not for the music.
        // `owed` tells it only when the volume of the music is known.
        self.untold = (self.music.is_some() && self.owed().is_none()).then_some(volume);
        self.chosen = Some(now);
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
        if settled {
            self.during = None;
        }
        let Some(sent) = self.sent else {
            // The server may not have put its own back yet.
            if settled || !of_ring {
                self.music = Some(volume);
            }
            return None;
        };
        // The knob may have gone through the volume of the music: told, that one is back.
        let back = self.music == Some(volume) && volume != sent.volume;
        let of_sent = sent.holds(volume) && !back;
        let late = !sent.seen && !sent.is_old(now);
        let give_up = if of_sent {
            // Music that plays on is heard at this volume: changing it later would surprise.
            self.music.is_none() || (self.playing && settled) || over >= RESTORE_FOR
        } else {
            settled || (!late && (self.music == Some(volume) || !of_ring))
        };
        if give_up {
            self.sent = None;
            self.asked = None;
            self.music = Some(volume);
            return None;
        }
        // At an earlier level, the server may still take the last one, after ours.
        let coming = late && volume != sent.volume;
        let waits = [self.asked, self.chosen]
            .into_iter()
            .flatten()
            .any(|at| now.saturating_sub(at) < SETTLED);
        if !of_sent || self.playing || coming || waits {
            return None;
        }
        self.asked = Some(now);
        self.music
    }
}

fn bit(level: u8) -> u128 {
    1 << level.min(100)
}

impl Sent {
    fn holds(&self, volume: u8) -> bool {
        self.levels & bit(volume) != 0
    }

    fn is_old(&self, now: Duration) -> bool {
        now.saturating_sub(self.at) >= SEEN_AFTER
    }
}
