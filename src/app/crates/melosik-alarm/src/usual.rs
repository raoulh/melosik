//! The server the copy of the alarms comes from, and whether the one the player joined is that
//! one (docs/software/alarm.md, "The usual server").

use std::net::Ipv4Addr;
use std::time::SystemTime;

use melosik_core::ServerAlarm;
use serde::{Deserialize, Serialize};

use super::{AlarmAction, AlarmInput, Scheduler};

/// A server as it said who it is, and how the player came to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownServer {
    /// Kept by LMS across its restarts and its changes of address; `None` when it gives none.
    #[serde(default)]
    pub uuid: Option<String>,
    pub address: Ipv4Addr,
    #[serde(default)]
    pub name: Option<String>,
    /// The address asked for by hand, as it was written; `None` when the search found it.
    #[serde(default)]
    pub chosen: Option<String>,
}

impl KnownServer {
    pub fn is(&self, other: &Self) -> bool {
        match (&self.uuid, &other.uuid) {
            (Some(a), Some(b)) => a == b,
            _ => self.address == other.address,
        }
    }

    /// What `now` says of the same server; what it leaves out is kept.
    fn updated(&self, now: Self) -> Self {
        Self {
            uuid: now.uuid.or_else(|| self.uuid.clone()),
            address: now.address,
            name: now.name.or_else(|| self.name.clone()),
            chosen: now.chosen.or_else(|| self.chosen.clone()),
        }
    }
}

/// What the server joined is to the copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// The copy is its own, or belongs to nobody yet.
    Usual,
    /// It has not said who it is, and its address is not the one of the usual server.
    Unknown,
    Other,
}

impl AlarmInput {
    /// What only the usual server may change.
    fn is_of_the_copy(&self) -> bool {
        matches!(
            self,
            Self::ServerStop
                | Self::Synced(_)
                | Self::AlarmsOn(_)
                | Self::Accepted(_)
                | Self::Deleted(_)
                | Self::DefaultVolume(_)
                | Self::Named(_)
        )
    }
}

impl Scheduler {
    pub fn standing(&self) -> Standing {
        self.standing
    }

    /// Whether the alarms of the copy are those the server joined last gave.
    pub fn listed(&self) -> bool {
        self.listed
    }

    pub fn usual(&self) -> Option<&KnownServer> {
        self.usual.as_ref()
    }

    /// The usual server, while the player is with another one.
    pub fn absent(&self) -> Option<&KnownServer> {
        let away = self.link && self.standing == Standing::Other;
        self.usual.as_ref().filter(|_| away)
    }

    pub(super) fn accepts(&self, input: &AlarmInput) -> bool {
        self.standing == Standing::Usual || !input.is_of_the_copy()
    }

    /// The address alone is enough for the alarm of the usual server to ring with its stream:
    /// a server that does not tell who it is would otherwise never ring again. Its list is
    /// taken only once it did.
    pub(super) fn join(&mut self, address: Ipv4Addr, out: &mut Vec<AlarmAction>) {
        self.listed &= self.joined == Some(address);
        let moved = self.joined.replace(address).is_some_and(|a| a != address);
        if moved && self.usual.is_none() {
            self.leave_server();
        }
        if moved {
            // What is still buffered came from the server left: it would pass for the alarm of
            // this one.
            self.playing = false;
            self.stream_since = None;
            self.mixer.moved();
            if self.ring.is_some() {
                out.push(AlarmAction::DropStream);
            }
        }
        self.link = false;
        self.connected = false;
        self.last_told = None;
        self.out_of_touch();
        self.standing = match &self.usual {
            Some(usual) if usual.address != address => Standing::Unknown,
            _ => Standing::Usual,
        };
    }

    fn out_of_touch(&mut self) {
        if let Some(told) = self.told.take() {
            self.owed.next = told.next;
        }
        self.owed.leave();
        self.seen = false;
        if let Some(r) = self.ring.as_mut() {
            r.server_alarm = false;
        }
    }

    pub(super) fn meet(&mut self, now: SystemTime, out: &mut Vec<AlarmAction>) {
        let connected = self.link && self.standing == Standing::Usual;
        let came = connected && !self.connected;
        self.connected = connected;
        self.seen &= connected && !came;
        if came {
            self.server_came(now, out);
        }
    }

    /// A new `choice` on the screen is meant even at an address already known, whose server is
    /// a new one.
    pub(super) fn identified(
        &mut self,
        server: KnownServer,
        choice: u32,
        now: SystemTime,
        out: &mut Vec<AlarmAction>,
    ) {
        let picked = choice > self.choice;
        self.choice = self.choice.max(choice);
        let mut taken = self.standing != Standing::Usual;
        let usual = match &self.usual {
            None => server,
            Some(usual) if usual.is(&server) => usual.updated(server),
            Some(usual) if server.chosen.is_some() && (picked || usual.chosen != server.chosen) => {
                tracing::info!(from = ?usual, to = ?server, "alarm: another usual server");
                self.leave_server();
                taken = true;
                server
            }
            Some(usual) => {
                if self.standing != Standing::Other {
                    tracing::warn!(?usual, joined = ?server, "alarm: not the usual server");
                    self.standing = Standing::Other;
                    self.listed = false;
                    self.out_of_touch();
                    self.meet(now, out);
                    let ring = self.ring.as_ref();
                    if ring.is_some_and(|r| r.built_in || self.playing) {
                        out.push(AlarmAction::PauseStream);
                    }
                }
                return;
            }
        };
        if self.usual.as_ref() != Some(&usual) {
            self.usual = Some(usual);
            self.dirty = true;
        }
        self.standing = Standing::Usual;
        self.meet(now, out);
        if taken && let Some(told) = self.last_told.clone() {
            self.server_alarm(&told, now, out);
        }
    }

    /// Kept whoever says it: a server says its state once, maybe before it says who it is.
    pub(super) fn server_told(
        &mut self,
        mut alarm: ServerAlarm,
        now: SystemTime,
        out: &mut Vec<AlarmAction>,
    ) {
        if self.standing == Standing::Usual {
            self.server_alarm(&alarm, now, out);
        }
        if let Some(last) = self.last_told.take() {
            alarm.snooze = alarm.snooze.or(last.snooze);
            if alarm.state.is_none() {
                alarm.state = last.state;
                alarm.next = last.next;
            }
        }
        self.last_told = Some(alarm);
    }
}
