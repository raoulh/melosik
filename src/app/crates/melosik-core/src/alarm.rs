use std::time::Duration;

/// What the server says of its own alarm for this player. It gives no id: the alarm that rings
/// is only known by the time it was due.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerAlarm {
    /// `None` when the server gives no state, or one this build does not know.
    pub state: Option<ServerAlarmState>,
    /// Unix seconds of the next enabled alarm, never the one that rings.
    pub next: Option<u64>,
    /// How long a snooze lasts on the server, within [`SNOOZE_RANGE`].
    pub snooze: Option<Duration>,
    /// The server plays something on this player, for its alarm or not.
    pub playing: bool,
    /// Volume of the player, 0 to 100.
    pub volume: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerAlarmState {
    Ringing,
    Snoozed,
    Idle,
}

/// Snooze durations taken from the server. A shorter one could be over before the server has
/// told of the snooze itself; a longer one would be an alarm that never rings again.
pub const SNOOZE_RANGE: std::ops::RangeInclusive<Duration> =
    Duration::from_secs(10)..=Duration::from_secs(86_400);

/// Day of the next alarm, relative to the local date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlarmDay {
    Today,
    Tomorrow,
    /// 0 is Monday.
    Weekday(u8),
}

/// The next alarm that will ring, as shown on the clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextAlarm {
    pub hour: u8,
    pub minute: u8,
    pub day: AlarmDay,
    /// Station or playlist it plays; empty when it has no known name.
    pub source: String,
    /// It rings with the sound of the device, whose name is the screen's to give.
    pub built_in: bool,
}

/// When a snooze ends, in the time zone the next alarm is shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnoozeEnd {
    pub hour: u8,
    pub minute: u8,
}
