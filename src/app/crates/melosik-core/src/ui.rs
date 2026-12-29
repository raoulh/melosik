use std::sync::Arc;
use std::time::Duration;

use crate::{
    About, ClockCommand, ClockSettings, ConnectionState, IdleDelay, LmsAlarm, LmsAnswer,
    LmsRequest, MenuPage, NetworkCommand, NetworkView, NextAlarm, NightMode, NightNow, NowPlaying,
    QueuePage, RecentSearch, ServerCommand, ServerView, SnoozeEnd, Ticket, Waveform, WaveformKey,
    Words, ZoneList,
};

/// An alarm that rings, snoozes aside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ringing {
    pub id: String,
    pub sound: RingSound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingSound {
    /// The alarm's own sound, played or about to be played by the server.
    Server,
    /// The sound of the app, the server or the network being out of reach.
    Unreachable,
    /// The sound of the app, the server answering without playing.
    BuiltIn,
}

/// Of the screens; the menus LMS sends are in the language of the server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    French,
}

/// The color of the night Clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NightTheme {
    #[default]
    Amber,
    White,
    Red,
}

/// How much of the charge the screen tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BatteryLevel {
    /// Three segments.
    #[default]
    Bar,
    /// The segments, and the percent wherever the battery has words.
    Percent,
}

/// How every time of the app is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeFormat {
    #[default]
    H24,
    H12,
}

/// How every date of the app is written, the words in its language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateFormat {
    LongMonthFirst,
    LongDayFirst,
    DayMonthYear,
    Iso,
}

impl DateFormat {
    /// In the order they are offered.
    pub const ALL: [Self; 4] = [
        Self::LongMonthFirst,
        Self::LongDayFirst,
        Self::DayMonthYear,
        Self::Iso,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingChange {
    Language(Language),
    Waveform(bool),
    NightTheme(NightTheme),
    TurnOffWhenIdle(IdleDelay),
    BatteryLevel(BatteryLevel),
    TimeFormat(TimeFormat),
    DateFormat(DateFormat),
    /// A network was joined, or the choice skipped: the first start does not ask again.
    NetworkChosen,
    DayPercent(u8),
    NightPercent(u8),
    FollowRoom(bool),
    NightMode(NightMode),
    /// Local minutes since midnight.
    NightFrom(u16),
    NightTo(u16),
}

/// A level of the screen and what it can be set to, in percent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelView {
    pub percent: u8,
    pub min: u8,
    pub max: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightView {
    pub day: LevelView,
    pub night: LevelView,
    /// Whether the levels follow the light of the room; `None` when that is no choice here.
    pub follow: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NightView {
    pub mode: NightMode,
    /// Local minutes since midnight. Equal, there is no night.
    pub from: u16,
    pub to: u16,
    /// [`NightMode::Room`] can be chosen.
    pub room_offered: bool,
    /// The night Clock shows after this long without a touch.
    pub idle: Duration,
}

/// Where the web server of LMS answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    pub host: String,
    pub port: u16,
}

/// Why the changes of the settings do not outlive the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotKept {
    /// The data folder does not keep what is written, or refuses the write.
    Storage,
    /// The saved file is left to the version that wrote it.
    NewerVersion,
}

/// The settings as they apply now, the config and the changes of the user put together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsView {
    pub language: Language,
    /// The levels of the track in Now Playing, or the plain bar.
    pub waveform: bool,
    pub night_theme: NightTheme,
    pub turn_off_when_idle: IdleDelay,
    pub battery_level: BatteryLevel,
    /// The device has a battery and the platform leaves its setting to the user.
    pub battery_offered: bool,
    pub time_format: TimeFormat,
    /// `None` until one is chosen: the long date of the language.
    pub date_format: Option<DateFormat>,
    pub player_name: String,
    /// The name was given at start-up: a rename would not outlive it.
    pub player_locked: bool,
    /// `None` until a server is configured or found.
    pub server: Option<ServerAddress>,
    /// The server was given at start-up: the screen cannot change it.
    pub server_locked: bool,
    /// A network was joined or skipped once: the first start asks for none.
    pub network_chosen: bool,
    /// `None` when the levels of the screen are no choice of the user here.
    pub light: Option<LightView>,
    pub night: NightView,
    /// The device has a knob, which can move the levels on their page.
    pub knob: bool,
    /// Why a change applies but is lost at the next restart, when it is.
    pub not_kept: Option<NotKept>,
    /// The data folder was repaired before this start: settings may be missing, changes are kept.
    pub repaired: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryState {
    Mains,
    Charging,
    OnBattery,
    /// The gauge measures no current: nothing tells the mains from the battery.
    Unknown,
    NotResponding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatteryView {
    pub state: BatteryState,
    /// Charge left. `None` while the charger is there: it raises the voltage the charge is
    /// read from.
    pub percent: Option<u8>,
    /// Stays true while a battery that was low does not respond.
    pub low: bool,
}

/// What the hour and the standby ask of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AmbientView {
    /// The page someone uses.
    #[default]
    Awake,
    /// The player is off, an alarm is snoozed, and it is not dark: a touch acts at once.
    DayClock,
    /// Dark, and nobody has touched the screen for a while.
    NightClock,
    /// The player is off: the next touch only turns it on.
    OffDay,
    /// The same in the dark.
    OffNight,
}

/// UI thread → io thread.
#[derive(Clone, Debug, PartialEq)]
pub enum UiCommand {
    Lms(LmsRequest),
    /// What this ticket asked is left. An item menu is not waited for any more; a page of a
    /// list is not asked if its request still waits to be sent. Neither gets an answer then.
    Drop(Ticket),
    /// Retry on "Server unreachable": skip the rest of the reconnect wait.
    Reconnect,
    /// Someone uses the screen: it stays lit, or lights up at night.
    Touched,
    Setting(SettingChange),
    /// A search was run: it joins the last ones.
    Searched(Words),
    Network(NetworkCommand),
    /// Dropped by a device without time settings.
    Clock(ClockCommand),
    Server(ServerCommand),
    /// The screen shown takes the knob: its turns come back as [`UiUpdate::Knob`] instead of
    /// changing the volume that plays.
    TakeKnob(bool),
    Snooze,
    StopAlarm,
    Standby(bool),
    Backlight(u8),
    /// The level under the finger that moves a slider, not kept. `None` ends it; it also ends by
    /// itself, a while after the last one.
    PreviewLight(Option<u8>),
}

/// Whose alarms the list on screen shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AlarmsOwner {
    /// The server the player is with: they can be changed.
    #[default]
    Joined,
    /// The same, before its list is read.
    Unread,
    /// Another one, by its name: they are kept and ring, but cannot be changed.
    Absent(String),
}

/// io thread → UI thread.
#[derive(Clone, Debug, PartialEq)]
pub enum UiUpdate {
    Connection(ConnectionState),
    NowPlaying(NowPlaying),
    Menu(MenuPage),
    Queue(QueuePage),
    /// The local alarm's copy of the server alarms, after each change. `enabled` is the alarm's
    /// own state: it rings only when `AlarmsOn` is true too.
    Alarms(Vec<LmsAlarm>),
    /// The player's switch for all its alarms.
    AlarmsOn(bool),
    Settings(SettingsView),
    /// The last searches, latest first.
    Searches(Vec<RecentSearch>),
    Battery(Option<BatteryView>),
    Ambient(AmbientView),
    /// Whether it is night, after each change, even while someone keeps a page lit.
    Night(NightNow),
    /// The volume of the alarms without their own; `None` until a server gave it.
    AlarmDefaultVolume(Option<u8>),
    /// The alarm ringing, the screen offering Snooze and Stop; `None` when none is.
    AlarmRinging(Option<Ringing>),
    /// How long a snooze lasts, in minutes rounded up.
    SnoozeMinutes(u32),
    /// The snooze that waits to ring again; `None` when none does. The next alarm does not tell
    /// it: another one may be due before its end.
    Snoozed(Option<SnoozeEnd>),
    NextAlarm(Option<NextAlarm>),
    /// The network link is up; down, the clock keeps running and shows a banner.
    Network(bool),
    /// Posted once: nothing of it changes while the app runs.
    About(About),
    /// The wired and Wi-Fi networks, whole after each change.
    Networks(NetworkView),
    /// The time settings of the device; `None` when it has none to change.
    Clock(Option<ClockSettings>),
    /// Posted once, when a page first needs it.
    Zones(Arc<ZoneList>),
    Server(ServerView),
    /// The player moves to another server: what the last one gave is not valid any more. State
    /// with an update of its own is posted apart.
    ServerChanged,
    /// LMS could not open or stream a track of the queue, which may be the next one. Posted
    /// before the state that follows from it.
    TrackError {
        title: Option<String>,
    },
    /// Music waits for a sound output that does not answer, or the output is back.
    OutputMissing(bool),
    /// Whose the alarms posted last are: `Alarms` is not posted again when the next server
    /// has the same list, an empty one.
    AlarmsOf(AlarmsOwner),
    /// Volume changed on the device (knob, keys), before LMS confirms it.
    Volume(u8),
    /// Knob notches for the screen that took it, see [`UiCommand::TakeKnob`].
    Knob(i32),
    /// The knob was pressed: a touch of the play/pause key, whatever the page.
    PlayPause,
    Answer(LmsAnswer),
    /// The levels of a track, which may not be the current one any more.
    Waveform {
        key: WaveformKey,
        levels: Waveform,
    },
}

/// The command queue is full: the UI drops the command rather than block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("command queue full")]
pub struct Busy;

pub trait CommandSink: Send {
    fn send(&self, cmd: UiCommand) -> Result<(), Busy>;
}
