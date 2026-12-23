use crate::{
    ConnectionState, LmsAlarm, LmsAnswer, LmsRequest, MenuPage, NextAlarm, NowPlaying, QueuePage,
    Waveform,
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

// Placeholders: filled by the UI.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingChange;
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsView;
#[derive(Clone, Debug, PartialEq)]
pub struct BatteryView;
#[derive(Clone, Debug, PartialEq)]
pub struct AmbientView;

/// UI thread → io thread.
#[derive(Clone, Debug, PartialEq)]
pub enum UiCommand {
    Lms(LmsRequest),
    /// Retry on "Server unreachable": skip the rest of the reconnect wait.
    Reconnect,
    Setting(SettingChange),
    Snooze,
    StopAlarm,
    Standby(bool),
    Backlight(u8),
}

/// io thread → UI thread.
#[derive(Clone, Debug, PartialEq)]
pub enum UiUpdate {
    Connection(ConnectionState),
    NowPlaying(NowPlaying),
    Menu(MenuPage),
    Queue(QueuePage),
    /// The local alarm's copy of the server alarms, after each change.
    Alarms(Vec<LmsAlarm>),
    Settings(SettingsView),
    Battery(Option<BatteryView>),
    Ambient(AmbientView),
    /// The alarm ringing, the screen offering Snooze and Stop; `None` when none is.
    AlarmRinging(Option<Ringing>),
    /// How long a snooze lasts, in minutes rounded up.
    SnoozeMinutes(u32),
    NextAlarm(Option<NextAlarm>),
    /// The network link is up; down, the clock keeps running and shows a banner.
    Network(bool),
    /// Volume changed on the device (knob, keys), before LMS confirms it.
    Volume(u8),
    Answer(LmsAnswer),
    /// The levels of the track with this LMS id, which may not be the current one any more.
    Waveform {
        track: i64,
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
