//! Local copy of the alarms and the decision to ring: when an alarm is due, whether the local
//! sound must cover for a silent server, snooze, stop, catch-up after a stop and the next RTC
//! wake. Driven by inputs stamped with the wall-clock time; reads no clock and no file.

use std::net::Ipv4Addr;
use std::time::{Duration, SystemTime};

use jiff::Timestamp;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use melosik_core::{
    AlarmSpec, BUILT_IN_SOUND, LmsAlarm, MAX_ALARM_URL, RingSound, Ringing, SNOOZE_RANGE,
    ServerAlarm, ServerAlarmState, SnoozeEnd,
};
use serde::{Deserialize, Serialize};

mod clock_step;
mod lenient;
mod mixer;
mod one_shot;
mod owed;
#[cfg(test)]
mod tests;
mod usual;

pub use clock_step::stepped;
use mixer::Mixer;
use one_shot::OneShots;
pub use one_shot::{SavedHeld, SavedRung, TURN_OFF_RETRY, TURN_OFF_WINDOW, TurnOff};
use owed::Owed;
pub use owed::{Answer, MAX_TRIES, RETURN_WINDOW, SavedAnswer, Untold};
pub use usual::{KnownServer, Standing};

/// Version of the alarm file this build writes and reads.
pub const FILE_VERSION: u32 = 1;
/// An RTC that refused a wake is tried again after this long, not on every tick.
pub const RTC_RETRY: Duration = Duration::from_secs(60);
/// The two clocks of a ring drift apart by less than this between two corrections: following
/// each millisecond would write the file at every tick.
const CLOCK_NOISE: Duration = Duration::from_secs(2);
/// A saved ring further ahead than this shows a clock that is wrong, now or when it rang: it
/// waits for the clock to be set.
pub const FUTURE_SLACK: Duration = Duration::from_secs(86_400);
/// The clocks of the server and of the board may differ by this for a due time of the server
/// to be the one of a local alarm. Alarms are set to the minute.
pub const SAME_ALARM: Duration = Duration::from_secs(30);
/// An alarm due within this keeps its id: the server could still be replacing it when it rings.
pub const ABOUT_TO_RING: Duration = Duration::from_secs(60);
/// The server says that a power command ended its alarm within this, the next poll included.
/// Longer than a command may go unanswered: it counts again from its answer.
pub const POWER_ECHO: Duration = Duration::from_secs(12);
/// Longest `url` kept with an alarm, in bytes.
pub const MAX_URL: usize = MAX_ALARM_URL;
/// The knob never takes a ring below this volume, 0 to 100: turned off, it would wake nobody.
pub const MIN_RING_VOLUME: u8 = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalAlarm {
    pub id: String,
    /// Local time of day, in seconds from midnight.
    pub time_s: u32,
    /// Weekdays, 0 = Sunday; empty never rings, as on the server.
    #[serde(default)]
    pub days: Vec<u8>,
    pub enabled: bool,
    /// `false`: rings once, then disables itself.
    pub repeat: bool,
    /// 0 to 100; `None` takes the server's default alarm volume.
    #[serde(default)]
    pub volume: Option<u8>,
    /// What the server plays; kept so that an edit from the screen does not reset it.
    #[serde(default)]
    pub url: Option<String>,
    /// Name of `url` as LMS lists it, kept so that it shows without LMS.
    #[serde(default)]
    pub station: Option<String>,
    /// LMS `shufflemode`, kept for the same reason as `url`.
    #[serde(default)]
    pub shuffle: Option<u8>,
}

impl LocalAlarm {
    /// The server plays nothing for this alarm: only the local sound rings it.
    pub fn is_built_in(&self) -> bool {
        self.url.as_deref() == Some(BUILT_IN_SOUND)
    }
}

impl From<&LmsAlarm> for LocalAlarm {
    fn from(a: &LmsAlarm) -> Self {
        Self {
            id: a.id.clone(),
            time_s: u32::try_from(a.spec.time.as_secs() % 86_400).unwrap_or(0),
            days: a.spec.days.iter().copied().filter(|d| *d < 7).collect(),
            enabled: a.spec.enabled,
            repeat: a.spec.repeat,
            volume: a.spec.volume.map(|v| v.min(100)),
            url: a.spec.url.clone(),
            station: a.station.clone(),
            shuffle: a.spec.shuffle,
        }
    }
}

impl From<&LocalAlarm> for LmsAlarm {
    fn from(a: &LocalAlarm) -> Self {
        Self {
            id: a.id.clone(),
            station: a.station.clone(),
            spec: AlarmSpec {
                time: Duration::from_secs(u64::from(a.time_s)),
                days: a.days.clone(),
                enabled: a.enabled,
                repeat: a.repeat,
                volume: a.volume,
                url: a.url.clone(),
                picked: None,
                shuffle: a.shuffle,
            },
        }
    }
}

/// The name a known alarm gives to `url`: a sync without the names keeps them.
pub fn station_for<'a>(known: &'a [LocalAlarm], url: &str) -> Option<&'a str> {
    known
        .iter()
        .filter(|a| a.url.as_deref() == Some(url))
        .find_map(|a| a.station.as_deref())
}

/// The volume of a ring once the knob changed it by `by`. An alarm set lower than the knob can
/// go keeps its volume: only a turn up changes it.
pub fn turned(volume: u8, by: i32) -> u8 {
    if by <= 0 && volume <= MIN_RING_VOLUME {
        return volume;
    }
    let level = i32::from(volume).saturating_add(by);
    // The clamp keeps it within a `u8`.
    level.clamp(i32::from(MIN_RING_VOLUME), 100) as u8
}

/// The volume the knob changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KnobOf {
    /// Of the player, in LMS.
    #[default]
    Music,
    /// Of the player too, but it is the ring that is heard.
    ServerRing,
    /// Of the ring, by [`AlarmInput::Turn`]: nothing of the server is heard.
    Ring,
}

/// The next time an alarm rings, with the zone it was computed in: the local time to show
/// follows that zone, not the one the system has by the time the screen reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upcoming {
    pub at: SystemTime,
    pub zone: TimeZone,
    pub station: Option<String>,
    pub built_in: bool,
}

/// The ring or the snooze in progress, as the alarm file keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedRing {
    pub id: String,
    /// Unix seconds, the same across the snoozes of the alarm.
    pub due: u64,
    /// Unix seconds: when the snooze ends, or, already past, when this ring was to start.
    pub from: u64,
    /// The volume, 0 to 100, of a ring whose alarm the copy no longer has: it is of the usual
    /// server before this one.
    #[serde(default)]
    pub foreign: Option<u8>,
    /// The volume chosen with the knob during this ring or one before its snoozes.
    #[serde(default)]
    pub turned: Option<u8>,
}

/// Contents of the alarm file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub version: u32,
    #[serde(default)]
    pub alarms: Vec<LocalAlarm>,
    /// The player's switch for all its alarms: off, none rings, and each keeps its own state.
    /// On in a file without it, whose alarms are already saved off when it was off.
    #[serde(default = "on")]
    pub alarms_on: bool,
    /// Unix seconds of the last occurrence that rang: a restart does not ring it again.
    #[serde(default)]
    pub last_fired: Option<u64>,
    /// The server's snooze duration, kept for when it does not answer.
    #[serde(default)]
    pub snooze_s: Option<u64>,
    /// The server's default alarm volume, 0 to 100, kept like the snooze.
    #[serde(default)]
    pub default_volume: Option<u8>,
    /// Goes on after a restart.
    #[serde(default)]
    pub ring: Option<SavedRing>,
    /// The server the alarms come from. In a file without it, the next one listed becomes it.
    #[serde(default)]
    pub usual: Option<KnownServer>,
    /// Still to be told to the server.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::one"
    )]
    pub answer: Option<SavedAnswer>,
    /// Still to be turned off on the server.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::list"
    )]
    pub rung: Vec<SavedRung>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::list"
    )]
    pub held: Vec<SavedHeld>,
}

fn unix(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn from_unix(s: u64) -> Option<SystemTime> {
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(s))
}

fn on() -> bool {
    true
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            alarms: Vec::new(),
            alarms_on: on(),
            last_fired: None,
            snooze_s: None,
            default_volume: None,
            ring: None,
            usual: None,
            answer: None,
            rung: Vec::new(),
            held: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AlarmConfig {
    /// How long the server has to start playing before the local sound covers for it.
    pub fallback_delay: Duration,
    /// How late an alarm may still ring after the app was not running or the clock jumped.
    pub catch_up_max: Duration,
    /// Until the server gives its own.
    pub snooze: Duration,
    /// A ring nobody answers stops by itself after this long.
    pub ring_max: Duration,
    /// Local sound volume of an alarm without one, 0 to 100, until the server gives its default.
    pub volume: u8,
}

/// An alarm as the server just took it from this device: known before any new read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accepted {
    /// A volume or a shuffle mode of `None` was left as it is on the server.
    pub alarm: LocalAlarm,
    /// Alarms the server deleted in favour of this one.
    pub replaces: Vec<String>,
    /// The server turned the player's switch on with it. `false` says nothing of the switch.
    pub turned_on: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlarmInput {
    /// Periodic check; also how a change of the system clock is noticed.
    Tick,
    /// First input after start.
    Boot,
    /// Whether the player outputs a server stream, sampled from the engine.
    Player {
        playing: bool,
    },
    /// The server stopped or paused a stream that was playing. It answers a ring only while the
    /// server does not say that its alarm rings. A stream that ends or starves is not this.
    ServerStop,
    /// The server's alarm as it tells it now. `None` when the connection starts or is lost: the
    /// next state is then only a starting point.
    ServerAlarm(Option<ServerAlarm>),
    /// The player joins a server at another address than the last one, or the first since the
    /// start. Given before the [`Self::Server`] that says it answers.
    Joined(Ipv4Addr),
    /// Who the server joined is. Given before the alarms read with it.
    Identified {
        server: KnownServer,
        /// The number of the choice on the screen that made the player join it, 0 for none
        /// since the start. A choice counts once, for the first server that says who it is.
        choice: u32,
    },
    /// Whether the server answers: without it, nothing will play and the local sound starts
    /// at once.
    Server {
        connected: bool,
    },
    /// The alarms as the server has them now.
    Synced(Vec<LocalAlarm>),
    /// The player's switch for all its alarms, as the server has it now. Given before the
    /// alarms read with it.
    AlarmsOn(bool),
    /// The alarm and the switch together: one without the other would not ring, or would let
    /// the old time ring.
    Accepted(Accepted),
    /// The server no longer has the alarm of this id, deleted from this device.
    Deleted(String),
    /// The server's default alarm volume.
    DefaultVolume(u8),
    /// `(url, station)` pairs from the server's sound list; only fills alarms of that URL
    /// that have no name yet, so a stale answer never touches anything else.
    Named(Vec<(String, String)>),
    Snooze,
    Stop,
    /// This answer could not be told to the server.
    Untold(Untold),
    /// The screen asks the server to change the alarm of this id, whatever comes of it.
    Changing(String),
    /// Answers [`AlarmAction::TurnOff`]. The next list of the server's alarms has a failed order
    /// sent again, and only a few times: better not to ask for that list at once.
    TurnedOff {
        id: String,
        outcome: TurnOff,
    },
    /// The screen asked the server for something that may play: what plays from now on is not
    /// left over from an alarm.
    Asked,
    /// This device is sending a power command to the server, which ends its own alarm on any of
    /// them, even snoozed: that one was not ended by anybody.
    PowerAsked,
    /// The knob changed the volume of the ring by this many points, as [`KnobOf::Ring`] says.
    Turn(i32),
    /// The knob set the volume in LMS during the ring, as [`KnobOf::ServerRing`] says.
    Turned(u8),
    /// The knob set the volume in LMS after a ring, counted from [`Scheduler::volume_owed`].
    Chosen(u8),
    /// The volume of the music was set in LMS by this device while none was owed. The one that
    /// the server tells next replaces it, unless a ring begins before.
    VolumeChosen(u8),
    /// The last `SetRtcWake` or `ClearRtcWake` failed: nothing is armed.
    RtcFailed,
    /// The system time zone changed.
    Zone(TimeZone),
    /// The system clock was set, and the RTC with it.
    ClockSet {
        /// Someone chose this time on the screen, and reads there when the next alarm rings.
        /// `false` for a correction by the network, after which an alarm just answered stays so.
        by_hand: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlarmAction {
    /// Starts the built-in or configured sound at this volume, 0 to 100.
    PlayLocal {
        volume: u8,
    },
    /// Changes the volume of the sound started by [`Self::PlayLocal`], which goes on.
    LocalVolume {
        volume: u8,
    },
    /// Sets the volume of the player in LMS.
    ServerVolume {
        volume: u8,
    },
    StopLocal,
    /// Pauses what the server plays: the ring does not come from it, and the music must not
    /// come back when it is answered.
    PauseStream,
    /// Drops what a server other than the usual one plays, or what the server left at a change
    /// during a ring: the end of the ring would uncover it, and a pause does not hold a stream
    /// still filling. The server joined is told nothing: it may not have said who it is, and
    /// after a change it never started that stream.
    DropStream,
    /// For the screen: an alarm is ringing (or is no longer).
    Ringing(bool),
    /// Tells the server an answer it missed.
    Tell(Untold),
    /// Turns off on the server the one-shot alarm of this id, which rang without it.
    TurnOff(String),
    SetRtcWake(SystemTime),
    ClearRtcWake,
    /// [`Scheduler::saved`] changed and must be written; always the last action of a batch, so
    /// that nothing waits for the disk.
    Persist,
}

#[derive(Clone, Debug)]
struct Ring {
    id: String,
    volume: u8,
    /// Chosen with the knob, in place of `volume`.
    turned: Option<u8>,
    /// `turned` was sent to the server, and its alarm did not set its own volume since.
    turned_there: bool,
    /// Its level is to be sent as soon as the server rings: it only sets the volume of an alarm
    /// at its first ring, not again after a snooze, and a volume just chosen for the music may
    /// arrive after it.
    to_send: bool,
    /// When the alarm was due, the same across its snoozes.
    due: SystemTime,
    /// The due time, or the end of the snooze before this ring, moved with the clock when it is
    /// set. Only for the file: after a restart the longest length counts from here.
    from: SystemTime,
    /// When its longest length is over, on the clock of `uptime`.
    ends: Duration,
    started: SystemTime,
    /// `started`, on the clock of `uptime`.
    began: Duration,
    /// Last time the server stream was seen playing during this ring.
    heard: Option<SystemTime>,
    /// The stream heard started with this ring, so it is the server's alarm: a stop the server
    /// commands while it plays answers the ring.
    server_alarm: bool,
    local: bool,
    /// The alarm asks for the built-in sound: no stream is waited for, and none replaces it.
    built_in: bool,
    /// Of a server left since: its stream will not come, and what the new server says is never
    /// about it.
    foreign: bool,
}

impl Ring {
    fn level(&self) -> u8 {
        self.turned.unwrap_or(self.volume)
    }
}

#[derive(Clone, Debug)]
struct Snoozed {
    id: String,
    due: SystemTime,
    until: SystemTime,
    built_in: bool,
    /// Read from the file: the clock may still move by hours, so its age is checked again when
    /// it rings.
    restored: bool,
    /// The volume it rings at when it is of a server left since: the copy no longer has its
    /// alarm by then.
    foreign: Option<u8>,
    turned: Option<u8>,
    /// The server said that it snoozes this alarm: it did receive the snooze.
    there: bool,
}

/// Whether the clock is wrong rather than `at` late to come: one that lost the time is years
/// behind.
fn is_far_ahead(at: SystemTime, now: SystemTime) -> bool {
    at > now + FUTURE_SLACK
}

/// The server's alarm as last told on this connection.
#[derive(Clone, Copy, Debug)]
struct Told {
    state: ServerAlarmState,
    /// When the alarm that rings or is snoozed was due; `None` when that was not seen.
    due: Option<SystemTime>,
    next: Option<SystemTime>,
}

impl Told {
    /// The server gives no id and no due time for the alarm that rings: its due time is the
    /// `next` that has just passed.
    fn after(
        before: Option<Self>,
        state: ServerAlarmState,
        next: Option<u64>,
        now: SystemTime,
    ) -> Self {
        let next = next.and_then(|s| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(s)));
        let due = before
            .filter(|_| state != ServerAlarmState::Idle)
            .and_then(|b| {
                let idle = b.state == ServerAlarmState::Idle;
                let passed = b
                    .next
                    .filter(|t| *t <= now + SAME_ALARM && (idle || b.next != next));
                passed.or(if idle { None } else { b.due })
            });
        Self { state, due, next }
    }
}

fn is_same_alarm(a: SystemTime, b: SystemTime) -> bool {
    a.duration_since(b).unwrap_or_else(|e| e.duration()) <= SAME_ALARM
}

pub struct Scheduler {
    /// `enabled` is the alarm's own state: ask `rings` whether it is armed.
    alarms: Vec<LocalAlarm>,
    alarms_on: bool,
    cfg: AlarmConfig,
    tz: TimeZone,
    last_fired: Option<SystemTime>,
    /// `clock_zero` when it rang; `None` read from the file.
    last_zero: Option<SystemTime>,
    /// `last_fired` is too far in the future to be believed: it blocks no alarm.
    last_far_ahead: bool,
    /// Occurrences up to here were considered.
    checked: Option<SystemTime>,
    /// The next check looks at the whole catch-up window: the last ring that hid a part of it was
    /// forgotten, maybe after `checked` had passed it.
    look_back: bool,
    playing: bool,
    /// On the clock of `uptime`.
    stream_since: Option<Duration>,
    /// The player has a server, whichever it is.
    link: bool,
    /// The usual server answers.
    connected: bool,
    usual: Option<KnownServer>,
    /// Address of the server joined last.
    joined: Option<Ipv4Addr>,
    standing: Standing,
    /// The last choice on the screen that a server answered.
    choice: u32,
    /// The list of the server joined last was taken since the player joined it.
    listed: bool,
    /// What the server joined last said, kept for when it turns out to be the usual one.
    last_told: Option<ServerAlarm>,
    ring: Option<Ring>,
    snoozed: Option<Snoozed>,
    /// The ring or the snooze read from the file, as long as the clock is too far behind it.
    aside: Option<Snoozed>,
    told: Option<Told>,
    owed: Owed,
    /// The answer owed as the file has it.
    answer_in_file: Option<SavedAnswer>,
    one_shots: OneShots,
    mixer: Mixer,
    /// The knob moved since the file was written: a write per notch would wear the flash.
    turned: bool,
    /// When this device last sent a power command, until an end of the server's alarm is put
    /// down to it.
    /// On the clock of `uptime`.
    power_asked: Option<Duration>,
    uptime: Duration,
    server_snooze: Option<Duration>,
    default_volume: Option<u8>,
    /// What the RTC was last asked to do: `Some(None)` cleared, `None` unknown.
    armed: Option<Option<SystemTime>>,
    rtc_retry: Option<SystemTime>,
    /// Deleted alarms that a list read before the deletion may still have.
    deleted: Vec<String>,
    /// The alarms of the server left, kept while the new one has not given its own.
    others: Vec<String>,
    /// The server said its state since the player came back.
    seen: bool,
    dirty: bool,
}

impl Scheduler {
    pub fn new(saved: Saved, cfg: AlarmConfig, tz: TimeZone) -> Self {
        // A ring cut by the stop is a snooze already over: it rings again once judged.
        let aside = saved.ring.and_then(|r| {
            let alarm = saved.alarms.iter().find(|a| a.id == r.id);
            Some(Snoozed {
                due: from_unix(r.due)?,
                until: from_unix(r.from)?,
                built_in: r.foreign.is_some() || alarm.is_some_and(LocalAlarm::is_built_in),
                restored: true,
                foreign: r.foreign.map(|v| v.min(100)),
                turned: r.turned.map(|v| v.min(100)),
                there: false,
                id: r.id,
            })
        });
        Self {
            alarms: saved.alarms,
            alarms_on: saved.alarms_on,
            cfg,
            tz,
            last_fired: saved
                .last_fired
                .map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s)),
            last_zero: None,
            last_far_ahead: false,
            checked: None,
            look_back: false,
            playing: false,
            stream_since: None,
            link: false,
            connected: false,
            usual: saved.usual,
            joined: None,
            standing: Standing::Usual,
            choice: 0,
            listed: false,
            last_told: None,
            ring: None,
            snoozed: None,
            aside,
            told: None,
            owed: Owed::restored(saved.answer.as_ref()),
            answer_in_file: saved.answer,
            one_shots: OneShots::restored(saved.rung, saved.held),
            mixer: Mixer::default(),
            turned: false,
            power_asked: None,
            uptime: Duration::ZERO,
            server_snooze: saved
                .snooze_s
                .map(Duration::from_secs)
                .filter(|d| SNOOZE_RANGE.contains(d)),
            default_volume: saved.default_volume.map(|v| v.min(100)),
            armed: None,
            rtc_retry: None,
            deleted: Vec::new(),
            others: Vec::new(),
            seen: false,
            dirty: false,
        }
    }

    fn rings(&self, a: &LocalAlarm) -> bool {
        self.alarms_on && a.enabled
    }

    /// Whether an alarm can still hold a ring: a one-shot alarm is disabled by its own ring.
    fn is_live(&self, a: &LocalAlarm) -> bool {
        self.rings(a) || !a.repeat
    }

    /// The next ring, for the screen; `None` when nothing is due.
    pub fn upcoming(&self, now: SystemTime) -> Option<Upcoming> {
        let (at, alarm) = self.next_due(now)?;
        let alarm = alarm.filter(|_| self.absent().is_none());
        Some(Upcoming {
            at,
            zone: self.tz.clone(),
            station: alarm.and_then(|a| a.station.clone()),
            built_in: alarm.is_none_or(LocalAlarm::is_built_in),
        })
    }

    /// The alarm ringing and the sound it is heard with, snoozes aside.
    pub fn ringing(&self) -> Option<Ringing> {
        self.ring.as_ref().map(|r| Ringing {
            id: r.id.clone(),
            sound: match (r.local, self.connected) {
                _ if r.built_in => RingSound::BuiltIn,
                (false, _) => RingSound::Server,
                (true, false) => RingSound::Unreachable,
                (true, true) => RingSound::BuiltIn,
            },
        })
    }

    /// Whose volume the knob changes now.
    pub fn knob(&self) -> KnobOf {
        match &self.ring {
            None => KnobOf::Music,
            Some(r) if self.is_heard_from_server(r) => KnobOf::ServerRing,
            Some(_) => KnobOf::Ring,
        }
    }

    /// The volume last sent for a ring, as long as the server may still tell the one from before.
    pub fn volume_on_its_way(&self) -> Option<u8> {
        self.ring.as_ref()?;
        self.mixer.unseen(self.uptime)
    }

    /// The volume of the music, as long as the server may still hold the one of a ring that is
    /// over. A snooze is not the end of its ring.
    pub fn volume_owed(&self) -> Option<u8> {
        if self.ring.is_some() || self.snoozed.is_some() {
            return None;
        }
        self.mixer.owed()
    }

    /// Without the server, only what is left of its stream can play: the local sound already
    /// ringing would give way to it for a moment, again and again.
    fn is_heard_from_server(&self, r: &Ring) -> bool {
        self.playing
            && self.standing == Standing::Usual
            && !r.built_in
            && (self.connected || !r.local)
    }

    /// The id of the alarm ringing or snoozed, or that was when the app stopped.
    pub fn current_id(&self) -> Option<&str> {
        let ring = self.ring.as_ref().map(|r| r.id.as_str());
        let snoozed = self.snoozed.as_ref().or(self.aside.as_ref());
        ring.or_else(|| snoozed.map(|s| s.id.as_str()))
    }

    /// The current id, unless it is of a server left since: an alarm of the new one is another.
    fn own_id(&self) -> Option<&str> {
        let snoozed = self.snoozed.as_ref().or(self.aside.as_ref());
        let foreign = self.ring.as_ref().is_some_and(|r| r.foreign)
            || snoozed.is_some_and(|s| s.foreign.is_some());
        self.current_id().filter(|_| !foreign)
    }

    /// The alarms whose id must not change: the one that rings or is snoozed, which Snooze and
    /// Stop name, and any that its own due time brings within [`ABOUT_TO_RING`].
    pub fn kept_ids(&self, now: SystemTime) -> Vec<String> {
        let current = self.own_id();
        self.alarms
            .iter()
            .filter(|a| {
                current == Some(a.id.as_str())
                    || self.rings(a)
                        && self
                            .next_after(a, now)
                            .is_some_and(|due| due <= now + ABOUT_TO_RING)
            })
            .map(|a| a.id.clone())
            .collect()
    }

    /// The server's default alarm volume; `None` until a server gave one.
    pub fn default_volume(&self) -> Option<u8> {
        self.default_volume
    }

    fn volume_of(&self, id: &str) -> u8 {
        let alarm = self.alarms.iter().find(|a| a.id == id);
        alarm
            .and_then(|a| a.volume)
            .or(self.default_volume)
            .unwrap_or(self.cfg.volume)
    }

    pub fn saved(&self) -> Saved {
        Saved {
            version: FILE_VERSION,
            alarms: self.alarms.clone(),
            alarms_on: self.alarms_on,
            last_fired: self.last_fired.filter(|_| !self.rung_too_soon()).map(unix),
            snooze_s: self.server_snooze.map(|d| d.as_secs()),
            default_volume: self.default_volume,
            ring: self.saved_ring(),
            usual: self.usual.clone(),
            answer: self.saved_answer(),
            rung: self.one_shots.saved_rung(),
            held: self.one_shots.saved_held(),
        }
    }

    fn saved_ring(&self) -> Option<SavedRing> {
        let ring = self.ring.as_ref().map(|r| {
            let foreign = r.foreign.then_some(r.volume);
            (&r.id, r.due, r.from, foreign, r.turned)
        });
        let snoozed = self.snoozed.as_ref().or(self.aside.as_ref());
        let snoozed = snoozed.map(|s| (&s.id, s.due, s.until, s.foreign, s.turned));
        let saved = ring.or(snoozed);
        saved.map(|(id, due, from, foreign, turned)| SavedRing {
            id: id.clone(),
            due: unix(due),
            from: unix(from),
            foreign,
            turned,
        })
    }

    pub fn snooze_duration(&self) -> Duration {
        self.server_snooze.unwrap_or(self.cfg.snooze)
    }

    /// The alarms, each with its own state: none rings while [`Self::alarms_on`] is false.
    pub fn alarms(&self) -> &[LocalAlarm] {
        &self.alarms
    }

    pub fn alarms_on(&self) -> bool {
        self.alarms_on
    }

    pub fn is_ringing(&self) -> bool {
        self.ring.is_some()
    }

    pub fn is_snoozed(&self) -> bool {
        self.snoozed.is_some()
    }

    /// When the snooze ends, for the screen. One that waits for the clock to be set is not told:
    /// its end means nothing next to the time shown.
    pub fn snooze_end(&self) -> Option<SnoozeEnd> {
        let until = self.snoozed.as_ref()?.until;
        let at = Timestamp::try_from(until).ok()?.to_zoned(self.tz.clone());
        Some(SnoozeEnd {
            hour: at.hour().unsigned_abs(),
            minute: at.minute().unsigned_abs(),
        })
    }

    /// Time since some fixed instant, on a clock that nobody sets, to tell before each input:
    /// `now` may jump either way between two of them.
    pub fn set_uptime(&mut self, uptime: Duration) {
        self.uptime = uptime;
    }

    pub fn on_input(&mut self, input: AlarmInput, now: SystemTime) -> Vec<AlarmAction> {
        let mut out = Vec::new();
        let ring = self.saved_ring();
        let turns = matches!(input, AlarmInput::Turn(_) | AlarmInput::Turned(_));
        self.forget_old_answer(now);
        self.take_back_early(matches!(input, AlarmInput::ClockSet { by_hand: true }), now);
        let input = if self.accepts(&input) {
            input
        } else {
            AlarmInput::Tick
        };
        match input {
            AlarmInput::Tick => self.dirty |= std::mem::take(&mut self.turned),
            AlarmInput::Boot => {
                // A wake set before the stop may be gone or stale: it is always set again.
                self.armed = None;
                self.checked = None;
                self.judge_saved_answer(now);
                if let Some(s) = self.aside.as_ref().filter(|s| is_far_ahead(s.until, now)) {
                    let id = &s.id;
                    tracing::warn!(id, ?now, "alarm: a ring waits for the clock to be set");
                }
            }
            AlarmInput::Player { playing } => {
                if let Some(r) = self.ring.as_mut().filter(|_| self.playing) {
                    r.heard = Some(now);
                }
                if playing && !self.playing {
                    self.stream_since = Some(self.uptime);
                }
                self.playing = playing;
            }
            AlarmInput::ServerStop => {
                let tells = self.told.is_some_and(|t| t.state != ServerAlarmState::Idle);
                if !tells && self.playing && self.ring.as_ref().is_some_and(|r| r.server_alarm) {
                    self.end_ring(&mut out);
                }
            }
            AlarmInput::ServerAlarm(None) => {
                if let Some(told) = self.told.take() {
                    self.owed.next = told.next;
                }
                self.owed.returned = Some(now);
                self.last_told = None;
                self.mixer.lost();
            }
            AlarmInput::ServerAlarm(Some(alarm)) => self.server_told(alarm, now, &mut out),
            AlarmInput::Joined(address) => self.join(address, &mut out),
            AlarmInput::Identified { server, choice } => {
                self.identified(server, choice, now, &mut out);
            }
            AlarmInput::Server { connected } => {
                self.link = connected;
                self.meet(now, &mut out);
            }
            AlarmInput::Synced(alarms) => {
                self.listed = true;
                self.sync(alarms, now, &mut out);
            }
            AlarmInput::AlarmsOn(on) => {
                // The copy cannot tell a one-shot alarm that rang from one turned off: only the
                // switch going off ends its snooze. One asked while off was asked on the device.
                if self.alarms_on && !on {
                    self.snoozed.take_if(|s| s.foreign.is_none());
                    self.aside.take_if(|s| s.foreign.is_none());
                }
                self.dirty |= on != self.alarms_on;
                self.alarms_on = on;
                self.end_dead_ring(&mut out);
            }
            AlarmInput::Accepted(accepted) => {
                self.dirty |= accepted.turned_on && !self.alarms_on;
                self.alarms_on |= accepted.turned_on;
                self.others.retain(|id| *id != accepted.alarm.id);
                for id in accepted.replaces.iter().chain([&accepted.alarm.id]) {
                    self.forget_rung(id);
                    self.forget_held(id);
                }
                let alarms = self.with_accepted(&accepted);
                self.adopt(alarms, &mut out);
            }
            AlarmInput::Deleted(id) => {
                self.forget_rung(&id);
                self.forget_held(&id);
                self.delete(id, &mut out);
            }
            AlarmInput::Changing(id) => self.forget_rung(&id),
            AlarmInput::TurnedOff { id, outcome } => self.turned_off(&id, outcome),
            AlarmInput::DefaultVolume(volume) => {
                let volume = Some(volume.min(100));
                self.dirty |= volume != self.default_volume;
                self.default_volume = volume;
            }
            AlarmInput::Named(names) => self.name(&names),
            AlarmInput::Snooze => {
                self.keep_answer(Answer::Snoozed, now);
                self.snooze(now, &mut out);
            }
            AlarmInput::Stop => {
                self.keep_answer(Answer::Stopped, now);
                self.stop(&mut out);
            }
            AlarmInput::Untold(untold) => self.untold(untold, now, &mut out),
            AlarmInput::Asked => self.owed.asked = Some(now),
            AlarmInput::PowerAsked => self.power_asked = Some(self.uptime),
            AlarmInput::Turn(by) => self.turn(by, &mut out),
            AlarmInput::Chosen(volume) => self.mixer.choose(volume, self.uptime),
            AlarmInput::VolumeChosen(volume) => self.mixer.choose_untold(volume, self.uptime),
            AlarmInput::Turned(volume) => {
                if let Some(r) = self.ring.as_mut() {
                    self.turned |= r.turned != Some(volume);
                    (r.turned, r.turned_there) = (Some(volume), true);
                    self.mixer.send(volume, self.uptime);
                }
            }
            AlarmInput::RtcFailed => {
                self.armed = None;
                self.rtc_retry = Some(now + RTC_RETRY);
            }
            AlarmInput::Zone(tz) => {
                self.tz = tz;
                self.arm_again();
            }
            AlarmInput::ClockSet { by_hand } => {
                self.arm_again();
                if by_hand && self.last_fired.is_some_and(|f| f > now) {
                    self.last_fired = None;
                    self.look_back = true;
                    self.owed.done = None;
                    self.dirty = true;
                }
            }
        }
        self.bound_snooze(now);
        self.check_last_ring(now);
        self.judge_restored(now);
        self.drive(now, &mut out);
        let busy = self.ring.is_some() || self.snoozed.is_some();
        if let Some(volume) = self.mixer.settle(busy, self.uptime) {
            out.push(AlarmAction::ServerVolume { volume });
        }
        self.dirty |= !turns && ring != self.saved_ring();
        // Compared with the file: an answer is also owed and told between two inputs.
        let answer = self.saved_answer();
        if self.answer_in_file != answer {
            self.answer_in_file = answer;
            self.dirty = true;
        }
        if std::mem::take(&mut self.dirty) {
            out.push(AlarmAction::Persist);
        }
        out
    }

    /// A ring or a snooze already begun goes on, with the built-in sound. The new server knows
    /// nothing of it: neither its alarms, its switch nor its state end it, and no answer to it
    /// is told.
    fn leave_server(&mut self) {
        self.told = None;
        self.owed = Owed::default();
        self.one_shots.leave();
        self.mixer = Mixer::default();
        self.connected = false;
        self.seen = false;
        self.deleted.clear();
        self.others = self.alarms.iter().map(|a| a.id.clone()).collect();
        if let Some(r) = self.ring.as_mut() {
            r.foreign = true;
            r.built_in = true;
            r.server_alarm = false;
        }
        let snoozed = self.snoozed.as_ref().or(self.aside.as_ref());
        let volume = snoozed.map(|s| self.volume_of(&s.id));
        if let Some(s) = self.snoozed.as_mut().or(self.aside.as_mut()) {
            s.built_in = true;
            s.foreign = s.foreign.or(volume);
        }
    }

    /// A clock set back would make the snooze longer by as much. One read from the file at the
    /// start is left alone: that clock may be the one that is wrong.
    fn bound_snooze(&mut self, now: SystemTime) {
        let longest = now + self.snooze_duration();
        if self.checked.is_some_and(|c| now < c)
            && let Some(s) = self.snoozed.as_mut().filter(|s| s.until > longest)
        {
            s.until = longest;
            // Its end now counts from this run: a clock that jumps past it is no sign of age.
            s.restored = false;
        }
    }

    /// Whether the clock ran to `now`, by steps of at most `step`, instead of being set. A time
    /// once ahead and reached this way was stamped by a clock that was ahead; reached by a jump,
    /// it was right, and the clock had lost the time since.
    fn clock_ran(&self, now: SystemTime, step: Duration) -> bool {
        self.checked.is_some_and(|c| now <= c + step)
    }

    /// What the clock showed when the uptime was zero: it moves only when the clock is set.
    fn clock_zero(&self, now: SystemTime) -> Option<SystemTime> {
        now.checked_sub(self.uptime)
    }

    /// Whether the clock that rang for `due` was ahead of this one by more than the catch-up
    /// window, `zero` being its `clock_zero`. Without it, only a ring still to come tells. From
    /// the end of the catch-up on, nothing would ring it again: that ring counts.
    fn rang_early(&self, due: SystemTime, zero: Option<SystemTime>, now: SystemTime) -> bool {
        let window = self.cfg.catch_up_max;
        if now >= due + window {
            return false;
        }
        match zero {
            Some(then) => self.clock_zero(now).is_some_and(|z| z + window < then),
            None => now < due && (due > now + window || !self.is_pending(due)),
        }
    }

    /// The occurrence `due` sounds, or will again at the end of its snooze.
    fn is_pending(&self, due: SystemTime) -> bool {
        self.ring.as_ref().is_some_and(|r| r.due == due)
            || self.snoozed.as_ref().is_some_and(|s| s.due == due)
            || self.aside.as_ref().is_some_and(|s| s.due == due)
    }

    /// Resumes or drops the ring read from the file, once the clock can tell which. The catch-up
    /// must not ring its occurrence as well.
    fn judge_restored(&mut self, now: SystemTime) {
        let Some(s) = self.aside.take_if(|s| !is_far_ahead(s.until, now)) else {
            return;
        };
        // One still to come, after a clock set back, is announced and rings. So does one whose
        // sound was to go on before its own time: the clock was set back under it.
        if !self.clock_ran(now, FUTURE_SLACK)
            && s.due <= now
            && s.until >= s.due
            && self.last_fired.is_none_or(|f| f < s.due)
        {
            self.last_fired = Some(s.due);
            self.last_zero = self.clock_zero(now);
            self.dirty = true;
        }
        if self.goes_on(&s, now) {
            tracing::info!(id = s.id, "alarm: the ring goes on after a restart");
            self.snoozed = Some(s);
        }
    }

    /// Whether a restored ring or snooze may still ring.
    fn goes_on(&self, s: &Snoozed, now: SystemTime) -> bool {
        let late = now.duration_since(s.until).unwrap_or_default();
        let live = |a: &LocalAlarm| a.id == s.id && self.is_live(a);
        let why = if s.foreign.is_none() && !self.alarms.iter().any(live) {
            "its alarm is gone or off"
        } else if late >= self.cfg.ring_max {
            "its time is over"
        } else {
            return true;
        };
        tracing::warn!(id = s.id, ?late, why, "alarm: the ring does not go on");
        false
    }

    /// A last ring ahead by more than the catch-up window is ignored, or every alarm would be
    /// silent until then. It is not forgotten: it counts again if the clock had lost the time,
    /// or the catch-up would ring an alarm already answered. Nearer, it is a small correction of
    /// the clock just after the ring.
    ///
    /// The file goes without one known to have rung early: read after its time, by an app that no
    /// longer knows the clock was set back, it would hide the real ring.
    fn check_last_ring(&mut self, now: SystemTime) {
        let window = self.cfg.catch_up_max;
        let far_ahead = self.last_fired.is_some_and(|f| f > now + window);
        if far_ahead && !self.last_far_ahead {
            tracing::warn!(last = ?self.last_fired, ?now, "alarm: last ring is in the future");
        }
        if self.last_far_ahead && !far_ahead && self.clock_ran(now, window) {
            self.last_fired = None;
            self.owed.done = None;
            self.dirty = true;
        }
        let was_too_soon = self.rung_too_soon();
        self.last_far_ahead = far_ahead;
        self.dirty |= self.rung_too_soon() != was_too_soon;
        let Some(last) = self.last_fired.filter(|_| !far_ahead) else {
            return;
        };
        if self.last_zero.is_none() && last <= now {
            self.last_zero = self.clock_zero(now);
        }
        if self.rang_early(last, self.last_zero, now) {
            // Read from the file, it does not tell whether those just before it rang too: only
            // the ones to come do.
            self.last_fired = self.last_zero.is_none().then_some(now);
            self.owed.done = None;
            self.dirty = true;
        }
    }

    /// The clock was seen going back by more than the catch-up window since the last ring. Read
    /// from the file, a ring as far ahead may as well be right, under a clock that lost the time.
    fn rung_too_soon(&self) -> bool {
        self.last_far_ahead && self.last_zero.is_some()
    }

    fn name(&mut self, names: &[(String, String)]) {
        for a in self.alarms.iter_mut().filter(|a| a.station.is_none()) {
            let found = a
                .url
                .as_deref()
                .and_then(|u| names.iter().find(|(n, _)| n == u));
            if let Some((_, name)) = found {
                a.station = Some(name.clone());
                self.dirty = true;
            }
        }
    }

    /// Only a change of state seen on this connection answers; what is no longer ringing or
    /// snoozed here was answered here, and the server only repeats it. A server going from
    /// ringing to idle may never have received a snooze taken here: it is kept. The server
    /// never rings the built-in sound, so what it says is then of another alarm.
    ///
    /// LMS forgets a player lost for five minutes, with its ring or its snooze: neither what it
    /// says while the player is away nor the first state after its return tells that someone
    /// ended it.
    fn server_alarm(&mut self, alarm: &ServerAlarm, now: SystemTime, out: &mut Vec<AlarmAction>) {
        if alarm.snooze.is_some() && alarm.snooze != self.server_snooze {
            self.server_snooze = alarm.snooze;
            self.dirty = true;
        }
        let Some(state) = alarm.state else { return };
        self.mixer.told(alarm, state);
        let seen = std::mem::replace(&mut self.seen, self.connected);
        let before = self.told;
        let mut told = Told::after(before, state, alarm.next, now);
        if before.is_none() && state != ServerAlarmState::Idle {
            told.due = self.due_since_answer(now);
        }
        self.told = Some(told);
        self.drop_rung_there(now);
        let starts = state == ServerAlarmState::Ringing
            && before.is_some_and(|b| b.state != ServerAlarmState::Ringing);
        if starts && let Some(r) = self.ring.as_mut() {
            r.turned_there = false;
        }
        if before.is_some_and(|b| b.state == ServerAlarmState::Idle) {
            self.answer_again(&told);
        }
        self.settle(alarm.playing, now, out);
        let Some(before) = before else {
            self.note_snooze_there(&told, now);
            return;
        };
        let ring = self
            .ring
            .as_ref()
            .is_some_and(|r| !r.built_in && self.is_told_of(&before, r.due, now));
        let own_snooze = self.snoozed.as_ref().filter(|s| !s.built_in);
        let snoozed = own_snooze.is_some_and(|s| self.is_told_of(&before, s.due, now));
        let rang_again = snoozed && own_snooze.is_some_and(|s| s.there);
        match (before.state, state) {
            (ServerAlarmState::Ringing, ServerAlarmState::Snoozed) if ring => {
                tracing::info!("alarm: snoozed on the server");
                self.snooze(now, out);
            }
            (ServerAlarmState::Ringing, ServerAlarmState::Idle) if seen && (ring || rang_again) => {
                if self.is_ended_by_our_power() {
                    tracing::info!("alarm: ring ended on the server by the power, kept here");
                    // The same command stops the stream, maybe only after this state: that stop
                    // is no answer either.
                    self.stream_since = None;
                    if let Some(r) = self.ring.as_mut() {
                        r.server_alarm = false;
                    }
                } else {
                    tracing::info!("alarm: stopped on the server");
                    self.stop(out);
                }
            }
            (ServerAlarmState::Snoozed, ServerAlarmState::Idle) if seen && (ring || snoozed) => {
                if self.is_ended_by_our_power() {
                    tracing::info!("alarm: snooze ended on the server by the power, kept here");
                } else {
                    tracing::info!("alarm: ended on the server");
                    self.stop(out);
                }
            }
            _ => {}
        }
        self.note_snooze_there(&told, now);
    }

    /// Whether the alarm the server rings or snoozes, as `told`, is the one due here at `due`.
    /// When its due time was not seen, the other alarms tell: an answer must not end one that
    /// nobody answered, so a doubt is a no.
    fn is_told_of(&self, told: &Told, due: SystemTime, now: SystemTime) -> bool {
        if let Some(there) = told.due {
            return is_same_alarm(there, due);
        }
        let after = due + SAME_ALARM;
        if told.next.is_some_and(|next| next <= after) {
            return false;
        }
        // Later than its next one, or than any difference between the clocks, it cannot ring.
        let horizon = now + self.cfg.catch_up_max;
        let end = told.next.map_or(horizon, |next| next.min(horizon));
        !self
            .alarms
            .iter()
            .filter(|a| self.is_live(a) && !a.is_built_in())
            .filter_map(|a| self.next_after(a, after))
            .any(|at| at < end)
    }

    fn note_snooze_there(&mut self, told: &Told, now: SystemTime) {
        let ours = |s: &Snoozed| !s.built_in && self.is_told_of(told, s.due, now);
        let there =
            told.state == ServerAlarmState::Snoozed && self.snoozed.as_ref().is_some_and(ours);
        if there && let Some(s) = self.snoozed.as_mut() {
            s.there = true;
        }
    }

    fn turn(&mut self, by: i32, out: &mut Vec<AlarmAction>) {
        let Some(r) = self.ring.as_mut() else { return };
        let volume = turned(r.level(), by);
        if volume == r.level() {
            return;
        }
        (r.turned, r.turned_there) = (Some(volume), false);
        self.turned = true;
        if r.local {
            out.push(AlarmAction::LocalVolume { volume });
        }
    }

    /// A power command counts once: the next end is someone's.
    fn is_ended_by_our_power(&mut self) -> bool {
        let power = self.power_asked.take();
        power.is_some_and(|t| self.uptime.saturating_sub(t) < POWER_ECHO)
    }

    /// The server disables a one-shot alarm when it rings it: with a clock ahead of ours, before
    /// it is due here, and the list may be read before the server says that it rings.
    fn about_to_ring(&self, a: &LocalAlarm, now: SystemTime) -> Option<SystemTime> {
        self.alarms
            .iter()
            .find(|k| k.id == a.id && !a.repeat && self.rings(k) && k.time_s == a.time_s)
            .and_then(|k| self.next_after(k, self.checked.unwrap_or(now)))
            .filter(|due| *due <= now + SAME_ALARM)
    }

    fn sync(&mut self, mut alarms: Vec<LocalAlarm>, now: SystemTime, out: &mut Vec<AlarmAction>) {
        self.others.clear();
        self.deleted.retain(|d| alarms.iter().any(|a| a.id == *d));
        alarms.retain(|a| !self.deleted.contains(&a.id));
        self.hold_about_to_ring(&mut alarms, now);
        self.turn_off_rung(&mut alarms, now, out);
        self.adopt(alarms, out);
    }

    /// The alarms once the server took `accepted`. One deleted from this device does not come
    /// back.
    fn with_accepted(&self, accepted: &Accepted) -> Vec<LocalAlarm> {
        let mut alarms = self.alarms.clone();
        let mut alarm = accepted.alarm.clone();
        if self.deleted.contains(&alarm.id) {
            return alarms;
        }
        alarms.retain(|a| a.id == alarm.id || !accepted.replaces.contains(&a.id));
        match alarms.iter_mut().find(|a| a.id == alarm.id) {
            Some(known) => {
                alarm.volume = alarm.volume.or(known.volume);
                alarm.shuffle = alarm.shuffle.or(known.shuffle);
                *known = alarm;
            }
            None => alarms.push(alarm),
        }
        alarms
    }

    fn adopt(&mut self, mut alarms: Vec<LocalAlarm>, out: &mut Vec<AlarmAction>) {
        let mut too_long = false;
        for a in &mut alarms {
            too_long |= a.url.take_if(|u| u.len() > MAX_URL).is_some();
        }
        // The stored copy keeps the names the server list no longer (or not yet) gives.
        for a in alarms.iter_mut().filter(|a| a.station.is_none()) {
            a.station = a
                .url
                .as_deref()
                .and_then(|u| station_for(&self.alarms, u))
                .map(str::to_owned);
        }
        if alarms == self.alarms {
            return;
        }
        if too_long {
            tracing::warn!("alarm: a url over {MAX_URL} bytes is not kept");
        }
        if let Some(id) = self.successor(&alarms).map(str::to_owned) {
            tracing::info!(id, "alarm: the ring goes on under a new id");
            if let Some(r) = self.ring.as_mut() {
                r.id = id;
            } else if let Some(s) = self.snoozed.as_mut().or(self.aside.as_mut()) {
                s.id = id;
            }
        }
        self.alarms = alarms;
        self.dirty = true;
        self.end_dead_ring(out);
    }

    /// Ends the ring or the snooze of an alarm that was turned off or that is gone.
    fn end_dead_ring(&mut self, out: &mut Vec<AlarmAction>) {
        let dead = |id: &str| !self.alarms.iter().any(|a| a.id == id && self.is_live(a));
        let over = |s: &Snoozed| s.foreign.is_none() && dead(&s.id);
        let snooze_dead = self.snoozed.as_ref().is_some_and(over);
        let aside_dead = self.aside.as_ref().is_some_and(over);
        let ring_dead = self
            .ring
            .as_ref()
            .is_some_and(|r| !r.foreign && dead(&r.id));
        if snooze_dead {
            self.snoozed = None;
        }
        if aside_dead {
            self.aside = None;
        }
        if ring_dead {
            self.end_ring(out);
        }
    }

    /// The alarm of a list just read that takes over the ring or the snooze of the one that left
    /// it: LMS puts an alarm back on the default volume only by adding a copy and deleting the
    /// original, and the copy never rings again for the time that already rang.
    pub fn successor<'a>(&self, alarms: &'a [LocalAlarm]) -> Option<&'a str> {
        let id = self.own_id()?;
        if alarms.iter().any(|a| a.id == id) {
            return None;
        }
        let old = self.alarms.iter().find(|a| a.id == id)?;
        let same_days =
            |a: &LocalAlarm| (0..7).all(|d| a.days.contains(&d) == old.days.contains(&d));
        alarms
            .iter()
            .filter(|a| self.is_live(a) && !self.deleted.contains(&a.id))
            .filter(|a| a.time_s == old.time_s && a.repeat == old.repeat && same_days(a))
            .find(|a| self.alarms.iter().all(|known| known.id != a.id))
            .map(|a| a.id.as_str())
    }

    fn delete(&mut self, id: String, out: &mut Vec<AlarmAction>) {
        let before = self.alarms.len();
        self.alarms.retain(|a| a.id != id);
        self.dirty |= self.alarms.len() != before;
        if self.own_id() == Some(id.as_str()) {
            self.aside = None;
            self.stop(out);
        }
        if !self.deleted.contains(&id) {
            self.deleted.push(id);
        }
    }

    fn snooze(&mut self, now: SystemTime, out: &mut Vec<AlarmAction>) {
        if let Some(r) = self.ring.clone() {
            self.end_ring(out);
            self.snoozed = Some(Snoozed {
                id: r.id,
                due: r.due,
                until: now + self.snooze_duration(),
                built_in: r.built_in,
                restored: false,
                foreign: r.foreign.then_some(r.volume),
                turned: r.turned,
                there: false,
            });
        }
    }

    fn stop(&mut self, out: &mut Vec<AlarmAction>) {
        self.snoozed = None;
        if self.ring.is_some() {
            self.end_ring(out);
        }
    }

    fn end_ring(&mut self, out: &mut Vec<AlarmAction>) {
        if let Some(r) = self.ring.take() {
            if self.standing != Standing::Usual {
                out.push(AlarmAction::DropStream);
            }
            if r.local {
                out.push(AlarmAction::StopLocal);
            }
            out.push(AlarmAction::Ringing(false));
        }
    }

    /// The `from` and the `ends` of a ring whose length counts from `from`.
    fn length_from(&self, from: SystemTime, now: SystemTime) -> (SystemTime, Duration) {
        let spent = now.duration_since(from).unwrap_or_default();
        match self.cfg.ring_max.checked_sub(spent) {
            Some(left) if !left.is_zero() => (from, self.uptime + left),
            // Later than its whole length, by a jump of the clock or a long catch-up: it still
            // rings.
            _ => (now, self.uptime + self.cfg.ring_max),
        }
    }

    /// `foreign` is the volume of a snooze that has one of its own.
    fn start_ring(
        &mut self,
        id: String,
        foreign: Option<u8>,
        due: SystemTime,
        from: SystemTime,
        now: SystemTime,
        out: &mut Vec<AlarmAction>,
    ) {
        let (from, ends) = self.length_from(from, now);
        let foreign_id = foreign.is_some() || self.others.contains(&id);
        let mut alarms = self.alarms.iter();
        let built_in = foreign_id || alarms.any(|a| a.id == id && a.is_built_in());
        let volume = foreign.unwrap_or_else(|| self.volume_of(&id));
        self.end_ring(out);
        self.snoozed = None;
        self.aside = None;
        self.owed.answer = None;
        self.owed.done = None;
        let to_send = self.mixer.begin(self.uptime);
        self.ring = Some(Ring {
            id,
            volume,
            turned: None,
            turned_there: false,
            to_send,
            due,
            from,
            ends,
            started: now,
            began: self.uptime,
            heard: None,
            server_alarm: false,
            local: false,
            built_in,
            foreign: foreign_id,
        });
        out.push(AlarmAction::Ringing(true));
        if built_in || self.standing == Standing::Other {
            out.push(AlarmAction::PauseStream);
        }
    }

    fn drive(&mut self, now: SystemTime, out: &mut Vec<AlarmAction>) {
        self.fire_due(now, out);
        self.release_held(now);
        if self.snoozed.as_ref().is_some_and(|s| now >= s.until)
            && let Some(s) = self.snoozed.take()
            && (!s.restored || self.goes_on(&s, now))
        {
            self.start_ring(s.id, s.foreign, s.due, s.until, now, out);
            if let Some(r) = self.ring.as_mut() {
                (r.turned, r.to_send) = (s.turned, true);
            }
        }
        self.cover(now, out);
        self.arm(now, out);
    }

    /// The last ring, as long as it counts: no occurrence rings up to there.
    fn answered_to(&self) -> Option<SystemTime> {
        self.last_fired.filter(|_| !self.last_far_ahead)
    }

    /// Rings the latest occurrence in `(checked, now]`, no older than the catch-up window and
    /// newer than the last one that rang.
    fn fire_due(&mut self, now: SystemTime, out: &mut Vec<AlarmAction>) {
        let window = now
            .checked_sub(self.cfg.catch_up_max)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let look_back = std::mem::take(&mut self.look_back);
        let mut from = match self.checked {
            Some(c) if c <= now && !look_back => c.max(window),
            _ => window,
        };
        if let Some(f) = self.answered_to() {
            from = from.max(f);
        }
        if let Some(c) = self.checked.replace(now) {
            self.log_skipped(c, window);
        }
        let due = self
            .alarms
            .iter()
            .enumerate()
            .filter(|(_, a)| self.rings(a))
            .filter_map(|(i, a)| self.next_after(a, from).map(|t| (t, i)))
            .filter(|(t, _)| *t <= now)
            .max_by_key(|(t, _)| *t);
        let Some((at, i)) = due else { return };
        self.last_fired = Some(at);
        self.last_zero = self.clock_zero(now);
        self.last_far_ahead = false;
        let id = self.alarms[i].id.clone();
        self.use_up_one_shots(from, at, now);
        self.dirty = true;
        let (from, ends) = self.length_from(at, now);
        match self.ring.as_mut().filter(|r| r.due == at) {
            // Rung before its time, then the clock was set back: the sound goes on, for the whole
            // length from the real time of the alarm.
            Some(r) => (r.from, r.ends) = (from, ends),
            None => self.start_ring(id, None, at, at, now, out),
        }
    }

    /// An occurrence that a jump of the clock left behind the catch-up window does not ring: the
    /// log is the only trace of it.
    fn log_skipped(&self, checked: SystemTime, window: SystemTime) {
        let after = self.answered_to().map_or(checked, |f| f.max(checked));
        if after >= window {
            return;
        }
        let skipped = self
            .alarms
            .iter()
            .filter(|a| self.rings(a) && !self.one_shots.holds(&a.id))
            .filter_map(|a| Some((self.next_after(a, after)?, a)))
            .filter(|(due, _)| *due <= window)
            .min_by_key(|(due, _)| *due);
        if let Some((due, alarm)) = skipped {
            let id = &alarm.id;
            tracing::warn!(id, ?due, clock_was = ?checked, "alarm: the clock jumped over it, not rung");
        }
    }

    /// The server rings its own alarm; the local sound covers while the stream is silent, for
    /// whatever reason, and gives way as soon as the server is there and plays
    /// (docs/software/alarm.md).
    fn cover(&mut self, now: SystemTime, out: &mut Vec<AlarmAction>) {
        let heard = self
            .ring
            .as_ref()
            .is_some_and(|r| self.is_heard_from_server(r));
        let rings_there = self.standing == Standing::Usual
            && (self.told).is_some_and(|t| t.state == ServerAlarmState::Ringing);
        let Some(r) = self.ring.as_mut() else { return };
        let left = r.ends.saturating_sub(self.uptime);
        if left.is_zero() {
            return self.end_ring(out);
        }
        let spent = self.cfg.ring_max.saturating_sub(left);
        let from = now.checked_sub(spent).unwrap_or(SystemTime::UNIX_EPOCH);
        let moved = from.duration_since(r.from);
        if moved.unwrap_or_else(|e| e.duration()) > CLOCK_NOISE {
            r.from = from;
        }
        // Without waiting for the stream: at 0 nobody would hear that it plays.
        // Whatever volume it tells: that one may be from before a last notch for the music.
        if rings_there && !r.built_in && self.mixer.last().is_some() {
            let to_send = std::mem::take(&mut r.to_send);
            if to_send {
                self.mixer.send(r.level(), self.uptime);
            }
            if to_send || self.mixer.ask_again(r.level(), self.uptime) {
                r.turned_there = true;
                out.push(AlarmAction::ServerVolume { volume: r.level() });
            }
        }
        if heard {
            r.heard = Some(now);
            // The server's own alarm may start a little before ours: clocks differ.
            let since = r.began.saturating_sub(self.cfg.fallback_delay);
            if self.stream_since.is_some_and(|t| t >= since) {
                r.server_alarm = true;
            }
            if r.local {
                r.local = false;
                out.push(AlarmAction::StopLocal);
            }
            if let Some(volume) = r.turned.filter(|_| !r.turned_there) {
                r.turned_there = true;
                self.mixer.send(volume, self.uptime);
                out.push(AlarmAction::ServerVolume { volume });
            }
            return;
        }
        // A clock set back would hold the local sound until it is past these again.
        r.started = r.started.min(now);
        r.heard = r.heard.map(|t| t.min(now));
        let quiet_since = r.heard.unwrap_or(r.started).max(r.started);
        let quiet = now.duration_since(quiet_since).unwrap_or_default();
        if !r.local && (r.built_in || !self.connected || quiet >= self.cfg.fallback_delay) {
            r.local = true;
            out.push(AlarmAction::PlayLocal { volume: r.level() });
        }
    }

    /// A failed attempt is not waited for either: it was for another time.
    fn arm_again(&mut self) {
        self.armed = None;
        self.rtc_retry = None;
    }

    fn arm(&mut self, now: SystemTime, out: &mut Vec<AlarmAction>) {
        // Further away than its delay, it was set before the clock went back.
        if self
            .rtc_retry
            .is_some_and(|t| now < t && t <= now + RTC_RETRY)
        {
            return;
        }
        self.rtc_retry = None;
        let next = self.next_deadline(now);
        if self.armed == Some(next) {
            return;
        }
        self.armed = Some(next);
        out.push(match next {
            Some(t) => AlarmAction::SetRtcWake(t),
            None => AlarmAction::ClearRtcWake,
        });
    }

    /// The next time an alarm or a snooze rings, after `now`.
    pub fn next_deadline(&self, now: SystemTime) -> Option<SystemTime> {
        self.next_due(now).map(|(at, _)| at)
    }

    /// The next deadline and the alarm it rings; `None` for that of a server left since.
    fn next_due(&self, now: SystemTime) -> Option<(SystemTime, Option<&LocalAlarm>)> {
        // An alarm answered just before a small correction of the clock does not ring again.
        let after = self.answered_to().map_or(now, |f| f.max(now));
        let next = self
            .alarms
            .iter()
            .filter(|a| self.rings(a))
            .filter_map(|a| self.next_after(a, after).map(|at| (at, Some(a))))
            .min_by_key(|(at, _)| *at);
        let snooze = self.snoozed.as_ref().filter(|s| s.until > now).map(|s| {
            let own = |a: &&LocalAlarm| s.foreign.is_none() && a.id == s.id;
            (s.until, self.alarms.iter().find(own))
        });
        match (next, snooze) {
            (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// First occurrence strictly after `after`, in the zone's civil time: a time skipped by
    /// a DST change rings an hour later, as in RFC 5545; a repeated one rings the first time
    /// only.
    fn next_after(&self, a: &LocalAlarm, after: SystemTime) -> Option<SystemTime> {
        let ts = Timestamp::try_from(after).ok()?;
        let secs = a.time_s % 86_400;
        let time = Time::new(
            i8::try_from(secs / 3600).ok()?,
            i8::try_from(secs / 60 % 60).ok()?,
            i8::try_from(secs % 60).ok()?,
            0,
        )
        .ok()?;
        let mut date: Date = self.tz.to_datetime(ts).date().yesterday().ok()?;
        // Yesterday to a week ahead: a weekly alarm always has an occurrence in it.
        for _ in 0..9 {
            let weekday = u8::try_from(date.weekday().to_sunday_zero_offset()).ok()?;
            if a.days.contains(&weekday) {
                let at = self
                    .tz
                    .to_ambiguous_timestamp(date.to_datetime(time))
                    .compatible()
                    .ok()?;
                let at = SystemTime::from(at);
                if at > after {
                    return Some(at);
                }
            }
            date = date.tomorrow().ok()?;
        }
        None
    }
}
