//! What the Clock and Now Playing screens show, from the state the io thread sends. Pure: the
//! caller passes the monotonic time and the local wall time.

use std::time::Duration;

use melosik_core::{
    About, AlarmsOwner, AmbientView, BUILT_IN_SOUND, BatteryLevel, BatteryView, ConnectionState,
    DateFormat, IdleDelay, ItemMenu, Lane, LmsAction, LmsAlarm, LmsAnswer, LmsFailure, LmsRequest,
    MenuOf, NextAlarm, NightTheme, NotKept, NowPlaying, PlayMode, QueueSpot, Ringing,
    SettingChange, SettingsView, SnoozeEnd, Tickets, Track, UiCommand, UiUpdate,
};
use slint::{ModelRc, VecModel};

use crate::editor::{Editor, Field};
use crate::swipe::RowSwipe;
use crate::text::{self, Label, Lang};
use crate::transition::Transition;
use crate::waveform::Bars;
use crate::{
    AlarmRow, AlarmsData, ClockData, DayPill, EditorData, IdleData, LanguageData, MenuClock,
    MenuData, MenuNow, NightData, NightThemeData, NightTint, NowData, NowState, OffData, PlayCard,
    PlayData, RingingData, SettingsData, TimeData, TrackData, WrittenTime, written,
};

mod about;
mod battery;
mod clock;
mod delete;
mod light;
mod network;
mod night;
mod player_name;
mod playlist;
mod preview;
mod search;
mod server;
mod track_error;
mod transition;
mod typing;
mod volume;
pub use light::LIGHT_STEP;
pub(crate) use light::{PREVIEW_GAP, Slider};
use network::NetworkState;
use player_name::NameState;
use playlist::PlaylistState;
use search::SearchState;
use server::ServerState;
pub use volume::VOLUME_STEP;
use volume::VolumeState;

/// The snooze length when the config gives none, as in the alarm config.
pub const DEFAULT_SNOOZE_MIN: u32 = 9;

/// The volume banner stays this long after the last change.
pub const VOLUME_HIDE_AFTER: Duration = Duration::from_secs(2);

/// The banner of a failed transport key covers the keys: it gives them back after this long.
pub const TRANSPORT_HIDE_AFTER: Duration = Duration::from_secs(4);

/// The reason an alarm cannot be changed covers the add key this long.
pub const LOCKED_HIDE_AFTER: Duration = Duration::from_secs(2);

/// The copy is read again well within this time after a change: a switch it finds off later was
/// not left off by that change.
const LEFT_OFF_READ_BACK: Duration = Duration::from_secs(60);

/// Local time, already converted from the system clock and the time zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WallClock {
    /// 0 is Monday.
    pub weekday: u8,
    pub day: u8,
    /// 1 is January.
    pub month: u8,
    pub year: i16,
    pub hour: u8,
    pub minute: u8,
}

/// A key of the Now Playing transport row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransportKey {
    Toggle,
    Previous,
    Next,
    /// Fraction of the track, from the start of the progress bar.
    Seek(f32),
}

/// A switch moved on screen, and the request that carries it.
#[derive(Clone, Debug)]
struct Switched {
    id: String,
    on: bool,
    seq: u64,
}

#[derive(Clone, Debug)]
pub struct Model {
    lang: Lang,
    server_host: String,
    connection: ConnectionState,
    connection_at: Duration,
    unreachable: bool,
    network_up: bool,
    now: Option<NowPlaying>,
    now_at: Duration,
    /// Of the last track whose levels came, the current one or not.
    waveform: Option<Bars>,
    pub(crate) transition: Transition,
    volume: u8,
    volume_at: Option<Duration>,
    next_alarm: Option<NextAlarm>,
    transport: Tickets,
    /// The failure and when it came.
    transport_failure: Option<(LmsFailure, Duration)>,
    ringing: Option<Ringing>,
    ambient: AmbientView,
    snooze_min: u32,
    snoozed: Option<SnoozeEnd>,
    alarms: Vec<LmsAlarm>,
    /// The player's switch over all its alarms: off, none rings and every row shows off.
    alarms_on: bool,
    /// When LMS took an alarm but not the player's switch. Said only while the copy has the
    /// switch off: it may have been on in LMS all along.
    left_off: Option<Duration>,
    /// The latest request that turns the alarms on.
    turn_on_seq: Option<u64>,
    alarm_lane: Tickets,
    /// Switches moved on screen, shown until LMS refuses them or the read-back arrives.
    switched: Vec<Switched>,
    /// The latest alarm change has no answer yet: a list posted meanwhile predates it.
    switch_pending: bool,
    editor: Option<Editor>,
    /// A list came while the editor waited for its answer.
    refresh_waits: bool,
    /// Counts the editors opened, so that a held key can tell a reopened editor from its own.
    editor_opened: u64,
    swipe: RowSwipe,
    deletion: Option<delete::Deletion>,
    /// The deletions without an answer, by ticket: a question closed meanwhile stops none.
    deleting: Vec<(u64, String)>,
    alarms_owner: AlarmsOwner,
    /// When an alarm that cannot be changed was tapped.
    locked_at: Option<Duration>,
    alarm_volume: VolumeState,
    name: NameState,
    playlist: PlaylistState,
    search: SearchState,
    server: ServerState,
    network: NetworkState,
    light: light::LightState,
    night: night::NightState,
    /// The theme on the preview page, while it is open.
    preview: Option<NightTheme>,
    preview_turns: i32,
    settings: SettingsView,
    /// None until the device was read.
    about: Option<About>,
    battery: Option<BatteryView>,
    /// The low banner was closed on a page, for as long as the battery stays low.
    battery_closed: bool,
    clock_pages: clock::ClockPages,
    /// The last track LMS could not play.
    failed: Option<track_error::Failed>,
    /// Told and not closed since.
    output_missing: bool,
}

fn theme_label(theme: NightTheme) -> Label {
    match theme {
        NightTheme::Amber => Label::Amber,
        NightTheme::White => Label::DimmedWhite,
        NightTheme::Red => Label::DarkRed,
    }
}

impl From<NightTheme> for NightTint {
    fn from(theme: NightTheme) -> Self {
        match theme {
            NightTheme::Amber => Self::Amber,
            NightTheme::White => Self::White,
            NightTheme::Red => Self::Red,
        }
    }
}

impl From<NightTint> for NightTheme {
    fn from(tint: NightTint) -> Self {
        match tint {
            NightTint::Amber => Self::Amber,
            NightTint::White => Self::White,
            NightTint::Red => Self::Red,
        }
    }
}

impl Model {
    pub fn new(lang: Lang, server_host: impl Into<String>) -> Self {
        Self {
            lang,
            server_host: server_host.into(),
            connection: ConnectionState::default(),
            connection_at: Duration::ZERO,
            unreachable: false,
            network_up: true,
            now: None,
            now_at: Duration::ZERO,
            waveform: None,
            transition: Transition::default(),
            volume: 0,
            volume_at: None,
            next_alarm: None,
            transport: Tickets::new(Lane::Transport),
            transport_failure: None,
            ringing: None,
            snooze_min: DEFAULT_SNOOZE_MIN,
            snoozed: None,
            ambient: AmbientView::Awake,
            alarms: Vec::new(),
            alarms_on: true,
            left_off: None,
            turn_on_seq: None,
            alarm_lane: Tickets::new(Lane::Alarms),
            switched: Vec::new(),
            refresh_waits: false,
            switch_pending: false,
            editor: None,
            editor_opened: 0,
            swipe: RowSwipe::default(),
            deletion: None,
            deleting: Vec::new(),
            alarms_owner: AlarmsOwner::Joined,
            locked_at: None,
            alarm_volume: VolumeState::new(),
            name: NameState::new(),
            playlist: PlaylistState::new(),
            search: SearchState::default(),
            server: ServerState::default(),
            network: NetworkState::default(),
            light: light::LightState::default(),
            night: night::NightState::default(),
            preview: None,
            preview_turns: 0,
            about: None,
            battery: None,
            battery_closed: false,
            clock_pages: clock::ClockPages::default(),
            failed: None,
            output_missing: false,
            // Until the settings come: a drawn waveform must not blink into the bar.
            settings: SettingsView {
                waveform: true,
                ..Default::default()
            },
        }
    }

    /// The snooze length of the alarm config, for the resume time the ring screen shows
    /// until the alarm posts the one it uses.
    pub fn with_snooze_min(mut self, minutes: u32) -> Self {
        self.snooze_min = minutes;
        self
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub(crate) fn settings(&self) -> &SettingsView {
        &self.settings
    }

    /// Whether the ring screen covers everything else.
    pub fn ringing(&self) -> bool {
        self.ringing.is_some()
    }

    /// Every time of the device goes through here, so that no page writes it another way.
    fn written(&self, hour: u8, minute: u8) -> WrittenTime {
        written::clock_time(self.settings.time_format, hour, minute)
    }

    fn date(&self, wall: &WallClock) -> String {
        written::date(self.date_format(), self.lang, wall)
    }

    fn date_format(&self) -> DateFormat {
        written::date_format(self.settings.date_format, self.lang)
    }

    /// The ring screen at `wall`. The resume time is the wall time plus the snooze length: a
    /// clock change during the snooze is not foreseen.
    pub fn ringing_view(&self, wall: &WallClock) -> RingingData {
        let lang = self.lang;
        const DAY: u32 = 24 * 60;
        let minutes =
            (u32::from(wall.hour) * 60 + u32::from(wall.minute) + self.snooze_min % DAY) % DAY;
        let resume = self.written((minutes / 60) as u8, (minutes % 60) as u8);
        RingingData {
            header: self.ringing_header().into(),
            time: self.written(wall.hour, wall.minute),
            date: self.date(wall).into(),
            snooze: lang.label(Label::Snooze).into(),
            snooze_detail: lang.snooze_detail(self.snooze_min, &resume).into(),
            stop: lang.label(Label::Stop).into(),
            stop_detail: lang.label(Label::StopDetail).into(),
        }
    }

    /// The request for a transport key, from what LMS last reported; None when the key has
    /// nothing to act on. The screen keeps showing what LMS reports until it moves.
    pub fn transport(&mut self, key: TransportKey) -> Option<UiCommand> {
        let action = match key {
            TransportKey::Toggle => LmsAction::toggle(self.now.as_ref().map(|n| n.mode)),
            TransportKey::Previous => LmsAction::Previous,
            TransportKey::Next => LmsAction::Next,
            TransportKey::Seek(fraction) => {
                let total = self.track()?.duration?;
                // mul_f32 panics on NaN.
                let fraction = fraction.is_finite().then(|| fraction.clamp(0.0, 1.0))?;
                LmsAction::Seek(total.mul_f32(fraction))
            }
        };
        self.transport_failure = None;
        Some(UiCommand::Lms(LmsRequest {
            ticket: self.transport.issue(),
            action,
        }))
    }

    /// Why the latest transport request failed, until a key is pressed again or the page
    /// changes. The Now Playing banner shows it for `TRANSPORT_HIDE_AFTER`.
    pub fn transport_failure(&self) -> Option<&LmsFailure> {
        self.transport_failure.as_ref().map(|(failure, _)| failure)
    }

    /// The failure the Now Playing banner shows at `at`, and when it goes away. None under the
    /// banner of a lost network or server, and when no track is shown.
    fn transport_banner(&self, at: Duration) -> Option<(&LmsFailure, Duration)> {
        let (failure, since) = self.transport_failure.as_ref()?;
        let end = *since + TRANSPORT_HIDE_AFTER;
        let shown = self.network_up && self.retry_secs(at).is_none() && self.track().is_some();
        (shown && at < end).then_some((failure, end))
    }

    /// When the failure shown at `at` goes away; None when none is shown.
    pub fn transport_hide_at(&self, at: Duration) -> Option<Duration> {
        self.transport_banner(at).map(|(_, end)| end)
    }

    /// The queue to the io thread was full: the latest request will get no answer.
    pub fn transport_refused(&mut self, at: Duration) {
        self.transport_failure = Some((LmsFailure::Busy, at));
    }

    /// The page changed: a failure shown there, or come since, is not brought back.
    pub fn transport_dismissed(&mut self) {
        self.transport_failure = None;
    }

    fn ringing_header(&self) -> String {
        let Some(ring) = &self.ringing else {
            return String::new();
        };
        let alarm = self.alarms.iter().find(|a| a.id == ring.id);
        let station = alarm.and_then(|a| a.station.as_deref());
        self.lang.ringing_header(ring.sound, station)
    }

    /// The alarms in the order of the list: by time, then by id so that equal times keep
    /// their place from one sync to the next.
    fn alarm_rows(&self) -> Vec<&LmsAlarm> {
        let mut rows: Vec<&LmsAlarm> = self.alarms.iter().collect();
        rows.sort_by(|a, b| a.spec.time.cmp(&b.spec.time).then_with(|| a.id.cmp(&b.id)));
        rows
    }

    fn tapped(&self, alarm: &LmsAlarm) -> Option<bool> {
        self.switched
            .iter()
            .find(|s| s.id == alarm.id)
            .map(|s| s.on)
    }

    /// Whether the row shows the alarm as one that will ring.
    fn shown_enabled(&self, alarm: &LmsAlarm) -> bool {
        self.tapped(alarm)
            .unwrap_or(alarm.spec.enabled && self.alarms_on)
    }

    /// No alarm is changed without the server: the local copy would go out of step with it.
    /// Nor one of another server: LMS answers "success" for an id it does not know.
    fn alarms_editable(&self) -> bool {
        self.network_up
            && matches!(self.connection, ConnectionState::Connected { .. })
            && self.alarms_owner == AlarmsOwner::Joined
    }

    /// The server the alarms come from, while the player is with another one.
    pub fn absent_server(&self) -> Option<&str> {
        let connected = matches!(self.connection, ConnectionState::Connected { .. });
        match &self.alarms_owner {
            AlarmsOwner::Absent(name) if self.network_up && connected => Some(name),
            _ => None,
        }
    }

    /// Closes what was opened to change an alarm that can no longer be changed.
    fn alarms_hold(&mut self) {
        if self.absent_server().is_none() {
            self.locked_at = None;
            return;
        }
        if self.editor.is_some() {
            self.editor_close();
        }
        self.delete_close();
        self.row_close();
    }

    fn alarms_owned(&mut self, owner: &AlarmsOwner) {
        self.alarms_owner = owner.clone();
        self.alarms_hold();
        if *owner != AlarmsOwner::Joined {
            return;
        }
        // Opened on an alarm of the server before, OK would answer to nothing.
        let gone = |id: &str| !self.alarms.iter().any(|a| a.id == id);
        let edited = self.editor.as_ref().and_then(Editor::id).is_some_and(gone);
        let deleted = self.deletion.as_ref().is_some_and(|d| gone(d.id()));
        if edited {
            self.editor_close();
        }
        if deleted {
            self.delete_close();
        }
    }

    /// A tap on an alarm that cannot be changed: the page says why for a moment.
    pub fn alarm_locked(&mut self, at: Duration) {
        if self.absent_server().is_some() {
            self.locked_at = Some(at);
        }
    }

    /// The page changed: the reason is not brought back.
    pub fn alarm_locked_dismissed(&mut self) {
        self.locked_at = None;
    }

    /// The request for the switch of the row at `index`, which moves at once; None when the
    /// server cannot take it.
    pub fn alarm_toggle(&mut self, index: usize) -> Option<UiCommand> {
        if !self.alarms_editable() {
            return None;
        }
        let alarm = *self.alarm_rows().get(index)?;
        let id = alarm.id.clone();
        let mut spec = alarm.spec.clone();
        spec.enabled = !self.shown_enabled(alarm);
        // Sent back, a default volume would become the alarm's own.
        spec.volume = None;
        let ticket = self.alarm_lane.issue();
        self.switched.retain(|s| s.id != id);
        self.switched.push(Switched {
            id: id.clone(),
            on: spec.enabled,
            seq: ticket.seq,
        });
        self.switch_pending = true;
        self.left_off = None;
        // Whatever the copy says of the player's switch: it may have moved since.
        let action = if spec.enabled {
            self.turn_on_seq = Some(ticket.seq);
            LmsAction::AlarmTurnOn { id, spec }
        } else {
            LmsAction::AlarmUpdate { id, spec }
        };
        Some(UiCommand::Lms(LmsRequest { ticket, action }))
    }

    /// The queue to the io thread was full: the switches go back to the local copy.
    pub fn alarm_refused(&mut self) {
        self.switched.clear();
        self.switch_pending = false;
    }

    /// Opens the editor on the row at `index`; false when there is no such row.
    pub fn editor_open(&mut self, index: usize) -> bool {
        if self.absent_server().is_some() {
            return false;
        }
        let Some(alarm) = self.alarm_rows().get(index).copied() else {
            return false;
        };
        // A switch the server took but has not read back yet: OK must not undo it. The
        // player's switch stays out of it: saved, it would erase the alarm's own state.
        let mut alarm = alarm.clone();
        alarm.spec.enabled = self.tapped(&alarm).unwrap_or(alarm.spec.enabled);
        self.show_editor(Editor::existing(&alarm, self.alarm_volume.default_volume()));
        true
    }

    pub fn editor_new(&mut self) {
        if self.absent_server().is_none() {
            self.show_editor(Editor::new_alarm());
        }
    }

    fn show_editor(&mut self, editor: Editor) {
        self.left_off = None;
        self.swipe.close();
        self.alarm_volume.close();
        self.editor = Some(editor);
        self.editor_opened += 1;
    }

    /// Which editor is open: a different value means it closed or another one opened.
    pub fn editor_generation(&self) -> Option<u64> {
        self.editor.as_ref().map(|_| self.editor_opened)
    }

    /// Leaves without saving.
    pub fn editor_close(&mut self) {
        self.alarm_volume.close();
        self.editor = None;
    }

    /// An alarm being edited, its source and its id mean something else on the next server.
    fn alarms_forget_server(&mut self) {
        // Without an editor, the volume page open is the default one of Settings: it stays.
        if self.editor.is_some() {
            self.editor_close();
        }
        self.delete_close();
        self.row_close();
        self.alarm_volume.forget_server();
        self.alarm_lane.forget();
        self.deleting.clear();
        self.switched.clear();
        self.switch_pending = false;
        self.left_off = None;
        self.turn_on_seq = None;
    }

    /// Whether the source can be chosen now; its lists would hide the answer to OK.
    pub fn editor_can_pick(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| !e.saving)
    }

    pub fn editor_url(&self) -> Option<&str> {
        self.editor.as_ref().and_then(Editor::url)
    }

    /// What the editor calls its source: the name, or the URL while no name is known.
    pub fn editor_source_name(&self) -> Option<&str> {
        self.editor.as_ref().map(|e| self.editor_source_of(e))
    }

    /// What the editor's alarm plays, as the source picker takes it: None for the current
    /// playlist.
    pub(crate) fn editor_plays(&self) -> Option<(String, String)> {
        self.editor_url()
            .zip(self.editor_source_name())
            .map(|(url, name)| (url.to_owned(), name.to_owned()))
    }

    /// `url` is None for the current playlist. False when nothing changed: the editor is closed
    /// or waits for the answer to OK.
    pub fn editor_source(&mut self, url: Option<String>, name: Option<String>) -> bool {
        match self.editor.as_mut().filter(|e| !e.saving) {
            Some(editor) => {
                editor.source(url, name);
                true
            }
            None => false,
        }
    }

    pub fn editor_is_open(&self) -> bool {
        self.editor.is_some()
    }

    /// False when nothing changed: the editor is closed or waits for the answer to OK.
    pub fn editor_step(&mut self, field: Field, delta: i32) -> bool {
        let Some(editor) = self.editor.as_mut().filter(|e| !e.saving) else {
            return false;
        };
        editor.step(field, delta);
        true
    }

    /// `index` counts from Monday.
    pub fn editor_day(&mut self, index: usize) {
        if let Some(editor) = self.editor.as_mut().filter(|e| !e.saving) {
            editor.toggle_day(index);
        }
    }

    pub fn editor_once(&mut self) {
        if let Some(editor) = self.editor.as_mut().filter(|e| !e.saving) {
            editor.toggle_once();
        }
    }

    /// The request OK sends; None without a day, without the server, or while the previous
    /// one or the deletion of the alarm has no answer. The editor closes on its answer.
    pub fn editor_ok(&mut self) -> Option<UiCommand> {
        if !self.alarms_editable() || self.edited_is_deleting() {
            return None;
        }
        let editor = self.editor.as_mut().filter(|e| !e.saving)?;
        let action = editor.send(self.alarm_volume.default_volume())?;
        self.switch_pending = true;
        self.refresh_waits = false;
        let ticket = self.alarm_lane.issue();
        if matches!(&action, LmsAction::AlarmAdd(spec) if spec.enabled) {
            self.turn_on_seq = Some(ticket.seq);
        }
        Some(UiCommand::Lms(LmsRequest { ticket, action }))
    }

    /// The queue to the io thread was full: OK gets no answer.
    pub fn editor_refused(&mut self) {
        self.editor_failed(&LmsFailure::Busy);
        self.switch_pending = false;
    }

    /// An answer to an older request than the lane's latest is dropped, except for the alarms
    /// it leaves off: when the list reads the same, nothing else puts their rows right.
    fn answer(&mut self, answer: &LmsAnswer, at: Duration) {
        let left_off = matches!(answer.result, Err(LmsFailure::AlarmsLeftOff(_)));
        if left_off {
            self.left_off = Some(at);
            self.switched.retain(|s| !s.on);
        } else if answer.ticket.lane == Lane::Alarms {
            if answer.result.is_err() {
                self.switched.retain(|s| s.seq != answer.ticket.seq);
            } else if self.turn_on_seq == Some(answer.ticket.seq) {
                self.left_off = None;
            }
            self.delete_answered(answer.ticket.seq, answer.result.as_ref().err());
        }
        if self.transport.is_latest(answer.ticket) {
            self.transport_failure = answer.result.as_ref().err().map(|f| (f.clone(), at));
        } else if answer.ticket.lane == Lane::AlarmDefault {
            self.alarm_volume.answer(answer);
            self.refresh_editor_volume();
        } else if answer.ticket.lane == Lane::PlayerName {
            self.name.answer(answer, at);
        } else if answer.ticket.lane == Lane::Playlist {
            self.playlist.answer(answer);
        } else if self.alarm_lane.is_latest(answer.ticket) {
            if self.editor.as_ref().is_some_and(|e| e.saving) {
                match answer.result.as_ref().err() {
                    None => self.editor_close(),
                    // The alarm is saved: a second OK would add it twice. The list says the rest.
                    Some(_) if left_off => self.editor_close(),
                    Some(failure) => {
                        tracing::warn!(%failure, "alarm not saved");
                        self.editor_failed(failure);
                    }
                }
            }
            self.switch_pending = false;
            if answer.result.is_err() {
                self.switched.clear();
            }
        }
    }

    /// A list read while the request waited was left out: it is taken now, before the switches it
    /// may not hold yet are forgotten. Without one, the list is the one the editor already took,
    /// and may be older than a switch forgotten since: taken again, it would turn the alarm off.
    fn editor_failed(&mut self, failure: &LmsFailure) {
        if let Some(editor) = self.editor.as_mut() {
            editor.failed(failure);
        }
        if self.refresh_waits {
            self.refresh_editor();
        } else {
            self.refresh_editor_volume();
        }
    }

    /// A new default says nothing of the alarm: the list may be older than a switch forgotten
    /// since, and only its volume is compared again.
    fn refresh_editor_volume(&mut self) {
        let default = self.alarm_volume.default_volume();
        if let Some(editor) = self.editor.as_mut() {
            editor.refresh_volume(&self.alarms, default);
        }
    }

    /// Only for a list the editor has not taken yet.
    fn refresh_editor(&mut self) {
        let default = self.alarm_volume.default_volume();
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        self.refresh_waits = editor.saving;
        let switched = self
            .switched
            .iter()
            .find(|s| Some(s.id.as_str()) == editor.id())
            .map(|s| s.on);
        editor.refresh(&self.alarms, default, switched);
    }

    /// Returns whether the update changes what a screen shows.
    pub fn apply(&mut self, update: &UiUpdate, at: Duration) -> bool {
        match update {
            UiUpdate::Connection(state) => {
                self.connection = state.clone();
                self.connection_at = at;
                self.alarms_hold();
                // A new attempt says nothing yet: the last failure stands until it answers.
                match state {
                    ConnectionState::Retrying { .. } => self.unreachable = true,
                    ConnectionState::Connected { .. } | ConnectionState::Disconnected => {
                        self.unreachable = false;
                    }
                    ConnectionState::Connecting => {}
                }
                // "Server unreachable" stops being true, and the banner covers the keys that
                // would clear it.
                if matches!(state, ConnectionState::Connected { .. })
                    && self.transport_failure() == Some(&LmsFailure::NotConnected)
                {
                    self.transport_failure = None;
                }
            }
            UiUpdate::NowPlaying(now) => {
                let played = self.played(at);
                let old = self.now.as_ref().and_then(|n| n.track.as_ref());
                self.transition.change(old, played, now.track.as_ref(), at);
                self.track_failure_follows(now, at);
                self.now = Some(now.clone());
                self.now_at = at;
            }
            UiUpdate::Waveform { key, levels } => {
                self.waveform = Some(Bars::new(key.clone(), levels));
            }
            UiUpdate::Volume(volume) => {
                self.volume = *volume;
                self.volume_at = Some(at);
            }
            UiUpdate::Network(up) => {
                self.network_up = *up;
                self.alarms_hold();
            }
            UiUpdate::NextAlarm(next) => self.next_alarm = next.clone(),
            UiUpdate::AlarmRinging(ring) => {
                self.ringing = ring.clone();
                if let Some(keyboard) = self.keyboard_mut().filter(|_| ring.is_some()) {
                    keyboard.hide();
                }
                if ring.is_some() {
                    self.light_let_go();
                }
            }
            UiUpdate::About(about) => self.about = Some(about.clone()),
            UiUpdate::Settings(settings) => {
                self.lang = settings.language.into();
                self.settings = settings.clone();
                self.network_told(at);
                self.light_told();
            }
            UiUpdate::Ambient(ambient) => {
                self.ambient = *ambient;
                if *ambient != AmbientView::Awake {
                    self.light_let_go();
                }
            }
            UiUpdate::Night(now) => self.night_told(*now),
            UiUpdate::SnoozeMinutes(minutes) => self.snooze_min = *minutes,
            UiUpdate::Snoozed(end) => self.snoozed = *end,
            UiUpdate::Alarms(list) => {
                if self.alarms != *list {
                    self.swipe.close();
                }
                self.alarms = list.clone();
                if !self.switch_pending {
                    self.switched.clear();
                }
                self.refresh_editor();
            }
            UiUpdate::AlarmsOn(on) => {
                // Known on until now: a switch off long after the refusal is somebody's choice.
                let chosen = self.alarms_on
                    && self
                        .left_off
                        .is_some_and(|since| at.saturating_sub(since) > LEFT_OFF_READ_BACK);
                if *on || chosen {
                    self.left_off = None;
                }
                self.alarms_on = *on;
                if !*on && !self.switch_pending {
                    self.switched.clear();
                }
            }
            UiUpdate::Answer(answer) => {
                let banner = self.transport_failure.clone();
                self.answer(answer, at);
                // An alarm answer can move a switch or the default volume back.
                return matches!(
                    answer.ticket.lane,
                    Lane::Alarms | Lane::AlarmDefault | Lane::PlayerName | Lane::Playlist
                ) || self.transport_failure != banner;
            }
            UiUpdate::AlarmDefaultVolume(volume) => {
                self.alarm_volume.set_default(*volume);
                self.refresh_editor_volume();
            }
            UiUpdate::Server(view) => self.server_apply(view, at),
            UiUpdate::Networks(view) => self.network_apply(view, at),
            // What has its own update keeps it: a newer one may already have been applied.
            UiUpdate::ServerChanged => {
                self.waveform = None;
                self.transport_failure = None;
                self.track_error_forget();
                self.alarms_forget_server();
                // The name was taken on the server left, not on the next one.
                self.playlist_cancel();
            }
            UiUpdate::TrackError { title } => self.track_failed(title.as_deref(), at),
            UiUpdate::OutputMissing(missing) => self.output_missing = *missing,
            UiUpdate::AlarmsOf(owner) => self.alarms_owned(owner),
            // The knob belongs to one page at a time.
            UiUpdate::Knob(turns) if self.keyboard_knob() => {
                if let Some(keyboard) = self.keyboard_mut() {
                    keyboard.move_cursor(*turns);
                }
            }
            UiUpdate::Knob(turns) if self.light_knob() => return self.light_turn(*turns),
            UiUpdate::Knob(turns) => {
                return if self.preview.is_some() {
                    self.preview_step(*turns)
                } else {
                    self.volume_step(turns.saturating_mul(VOLUME_STEP))
                };
            }
            UiUpdate::Battery(view) => return self.battery_apply(*view),
            UiUpdate::Clock(settings) => self.clock_apply(settings.clone()),
            UiUpdate::Zones(zones) => self.zones_apply(zones.clone()),
            _ => return false,
        }
        true
    }

    pub fn label(&self, label: Label) -> &'static str {
        self.lang.label(label)
    }

    /// When the volume banner must be hidden, for the caller's single-shot timer.
    pub fn volume_hide_at(&self) -> Option<Duration> {
        self.volume_at.map(|t| t + VOLUME_HIDE_AFTER)
    }

    /// Nothing but a ringing alarm shows over the player turned off.
    pub fn volume_shown(&self, at: Duration) -> bool {
        (!self.off() || self.ringing()) && self.volume_hide_at().is_some_and(|end| at < end)
    }

    pub(crate) fn track(&self) -> Option<&Track> {
        self.now.as_ref().and_then(|n| n.track.as_ref())
    }

    /// What error panels show under "Server unreachable".
    pub fn unreachable_detail(&self, at: Duration) -> String {
        match self.retry_secs(at) {
            Some(secs) => self.lang.unreachable_host(&self.server_host, secs),
            None => self.server_host.clone(),
        }
    }

    fn retry_secs(&self, at: Duration) -> Option<u64> {
        match self.connection {
            ConnectionState::Retrying { delay, .. } => {
                let left = delay.saturating_sub(at.saturating_sub(self.connection_at));
                Some(left.as_millis().div_ceil(1000) as u64)
            }
            _ => None,
        }
    }

    /// The end of the snooze and the minutes left. No minutes when they pass the length of a
    /// snooze: the clock was put back, or the end is behind and the alarm has not said so yet.
    fn snooze_left(&self, wall: &WallClock) -> Option<(WrittenTime, Option<u32>)> {
        const DAY: u32 = 24 * 60;
        let end = self.snoozed?;
        let minutes = |hour: u8, minute: u8| u32::from(hour) * 60 + u32::from(minute);
        let left = (minutes(end.hour, end.minute) + DAY - minutes(wall.hour, wall.minute)) % DAY;
        Some((
            self.written(end.hour, end.minute),
            (left <= self.snooze_min + 1).then_some(left.max(1)),
        ))
    }

    pub fn clock_view(&self, wall: &WallClock, at: Duration) -> ClockData {
        let lang = self.lang;
        let mut data = ClockData {
            time: self.written(wall.hour, wall.minute),
            date: self.date(wall).into(),
            player: self.settings.player_name.as_str().into(),
            alarm_key: lang.label(Label::NextAlarm).into(),
            no_alarm: lang.label(Label::NoAlarm).into(),
            play_key: lang.label(Label::Playing).into(),
            ..Default::default()
        };
        if let Some(next) = &self.next_alarm {
            data.has_alarm = true;
            data.alarm_time = self.written(next.hour, next.minute);
            let source = if next.built_in {
                lang.label(Label::NextBuiltIn)
            } else {
                &next.source
            };
            data.alarm_label = lang.alarm_label(next.day, source).into();
            data.alarm_day = lang.alarm_label(next.day, "").into();
            data.alarm_source = source.into();
        }
        if let Some((time, left)) = self.snooze_left(wall) {
            data.snoozed = true;
            data.snooze_line = lang.snooze_line(&time, left).into();
            data.stop = lang.label(Label::Stop).into();
            data.stop_hold = lang.label(Label::PressAndHold).into();
        }
        let no_server = self.no_server(at).filter(|_| self.network_up);
        if let Some(next) = no_server {
            data.no_server = true;
            data.banner = true;
            data.banner_title = match next {
                Some(secs) => lang.no_server(secs).into(),
                None => lang.label(Label::SearchingServers).into(),
            };
            data.search = lang.label(Label::SearchNow).into();
            data.searching = next.is_none();
            data.search_sub = next
                .map(|secs| lang.next_search(secs))
                .unwrap_or_default()
                .into();
            data.enter = lang.label(Label::EnterServer).into();
            data.enter_sub = lang.label(Label::EnterServerWhere).into();
            if let Some(next) = self.next_alarm.as_ref().filter(|_| !data.snoozed) {
                let time = self.written(next.hour, next.minute);
                let label = lang.label(Label::NextAlarm);
                data.alarm_line = format!("{label} · {}", lang.alarm_when(next.day, &time)).into();
            }
        }
        if !self.network_up {
            data.banner = true;
            data.banner_title = lang.label(Label::NoNetwork).into();
            data.banner_sub = lang.label(Label::WifiLost).into();
            data.banner_opens = self.network_there();
        }
        self.battery_on_clock(&mut data, wall);
        data
    }

    /// What keeps the pages from saying what plays, known or not.
    fn cut_off(&self, at: Duration) -> Option<Label> {
        if !self.network_up {
            Some(Label::NoNetwork)
        } else if self.retry_secs(at).is_some() {
            Some(Label::ServerUnreachable)
        } else {
            None
        }
    }

    /// The card of the track on the clock.
    pub fn play_view(&self, at: Duration) -> PlayData {
        let lang = self.lang;
        let mut artist = String::new();
        let (card, title) = if let Some(cause) = self.cut_off(at) {
            (PlayCard::Warn, lang.label(cause).to_owned())
        } else if let Some(track) = self.track() {
            let track = self.transition.texts(track, at);
            artist.clone_from(&track.artist);
            (PlayCard::Track, track.title.clone())
        } else {
            (
                PlayCard::Nothing,
                lang.label(Label::NothingPlaying).to_owned(),
            )
        };
        let text = if artist.is_empty() {
            title.clone()
        } else {
            format!("{title} · {artist}")
        };
        PlayData {
            card,
            text: text.into(),
            title: title.into(),
            artist: artist.into(),
        }
    }

    /// The track playing, where its menu is asked, and what the app knows of it.
    pub fn now_item(&self) -> Option<(&Track, MenuOf, ItemMenu)> {
        let track = self.track()?;
        let now = self.now.as_ref()?;
        let index = now.index?;
        let menu = ItemMenu::queued(index, QueueSpot::of(now));
        Some((track, track.menu(index)?, menu))
    }

    /// What the simulated scenes tell the playback modes, which the app feeds apart.
    pub(crate) fn player_facts(&self) -> (&ConnectionState, bool, Option<&NowPlaying>) {
        (&self.connection, self.network_up, self.now.as_ref())
    }

    pub fn now_view(&self, at: Duration) -> NowData {
        let lang = self.lang;
        let mut data = NowData {
            volume: i32::from(self.volume),
            volume_text: self.volume.to_string().into(),
            ..Default::default()
        };
        let retry = self.retry_secs(at);
        let (state, title, sub, action) = if let (Some(secs), None) = (retry, self.track()) {
            (
                NowState::Unreachable,
                lang.label(Label::ServerUnreachable),
                lang.unreachable_host(&self.server_host, secs),
                Some(Label::Retry),
            )
        } else if let (Some(next), None) = (self.no_server(at), self.track()) {
            let (title, sub) = match next {
                Some(secs) => (Label::NoServer, lang.next_search(secs)),
                None => (Label::SearchingServers, String::new()),
            };
            (
                NowState::Unreachable,
                lang.label(title),
                sub,
                Some(Label::SearchNow),
            )
        } else if self.now.is_none() {
            (
                NowState::Loading,
                "",
                lang.label(Label::Loading).to_owned(),
                None,
            )
        } else if self.track().is_none() {
            (
                NowState::Nothing,
                lang.label(Label::NothingPlaying),
                lang.label(Label::ChooseMusic).to_owned(),
                Some(Label::Browse),
            )
        } else {
            (NowState::Playing, "", String::new(), None)
        };
        data.state = state;
        data.state_title = title.into();
        data.state_sub = sub.into();
        data.state_action = action.map(|a| lang.label(a)).unwrap_or_default().into();
        // A network loss keeps whatever the screen shows and explains it in the banner; it
        // comes before the server error, which it usually causes.
        if !self.network_up {
            data.error_shown = true;
            data.error_title = lang.label(Label::NoNetwork).into();
            data.error_sub = lang.label(Label::WifiLost).into();
        } else if let (Some(secs), NowState::Playing) = (retry, state) {
            data.error_shown = true;
            data.error_title = lang.label(Label::ServerUnreachable).into();
            data.error_sub = lang.retrying_in(secs).into();
        } else if let Some((failure, _)) = self.transport_banner(at) {
            data.error_shown = true;
            if *failure == LmsFailure::NotConnected {
                data.error_title = lang.label(Label::ServerUnreachable).into();
                data.error_sub = self.unreachable_detail(at).into();
            } else {
                data.error_title = lang.label(Label::CouldntAct).into();
            }
        }
        if state == NowState::Playing {
            data.playing = self.now.as_ref().is_some_and(|n| n.mode == PlayMode::Play);
            data.menu = self.now_item().is_some();
        }
        data
    }

    /// The texts of the track, empty without one.
    pub fn track_view(&self, at: Duration) -> TrackData {
        let Some(track) = self.track() else {
            return TrackData::default();
        };
        let total = track.duration.map(text::duration).unwrap_or_default();
        let track = self.transition.texts(track, at);
        TrackData {
            title: track.title.as_str().into(),
            artist: track.artist.as_str().into(),
            album: track.album.as_str().into(),
            total: total.into(),
        }
    }

    /// How far the track is, in whole seconds: between two of them the bar and the text stay
    /// as drawn, whatever else moves on the page.
    pub fn time_view(&self, at: Duration) -> TimeData {
        let (Some(now), Some(track)) = (&self.now, self.track()) else {
            return TimeData::default();
        };
        let elapsed = self.elapsed(now, track, at);
        let progress = match track.duration {
            Some(total) if elapsed == total && !total.is_zero() => 1.0,
            Some(total) if !total.is_zero() => elapsed.as_secs() as f64 / total.as_secs_f64(),
            _ => 0.0,
        };
        TimeData {
            elapsed: text::duration(elapsed).into(),
            progress: progress as f32,
        }
    }

    /// Whether the cover on the window is that of the track.
    pub fn has_cover(&self) -> bool {
        self.track().is_some() && self.transition.has_cover
    }

    fn elapsed(&self, now: &NowPlaying, track: &Track, at: Duration) -> Duration {
        let mut elapsed = now.elapsed;
        if now.mode == PlayMode::Play {
            elapsed += at.saturating_sub(self.now_at);
        }
        track.duration.map_or(elapsed, |total| elapsed.min(total))
    }

    pub fn menu_view(&self) -> MenuData {
        let name = |label| self.lang.label(label).into();
        MenuData {
            title: name(Label::Menu),
            turn_off: name(Label::TurnOff),
            clock: name(Label::Clock),
            now: name(Label::NowPlaying),
            queue: name(Label::Queue),
            browse: name(Label::Browse),
            alarms: name(Label::Alarms),
            settings: name(Label::Settings),
        }
    }

    /// Of a server that does not answer, the queue is not known any more.
    pub fn menu_queue_sub(&self, at: Duration) -> String {
        let tracks = match self.track() {
            Some(_) if self.cut_off(at).is_none() => self.now.as_ref().map_or(0, |n| n.tracks),
            _ => 0,
        };
        if tracks == 0 {
            return String::new();
        }
        self.lang.tracks(tracks)
    }

    pub fn menu_alarms_sub(&self) -> String {
        match &self.next_alarm {
            Some(next) => {
                let time = self.written(next.hour, next.minute);
                self.lang.alarm_when(next.day, &time)
            }
            None => self.lang.label(Label::NoAlarm).to_owned(),
        }
    }

    pub fn menu_clock_view(&self, wall: &WallClock) -> MenuClock {
        MenuClock {
            time: self.written(wall.hour, wall.minute),
            date: self.date(wall).into(),
        }
    }

    /// The tile of the track in the menu.
    pub fn menu_now_view(&self, at: Duration) -> (PlayCard, MenuNow) {
        let state = |card, label| {
            let now = MenuNow {
                title: self.lang.label(label).into(),
                ..Default::default()
            };
            (card, now)
        };
        if let Some(cause) = self.cut_off(at) {
            return state(PlayCard::Warn, cause);
        }
        if let Some(track) = self.track() {
            let track = self.transition.texts(track, at);
            let now = MenuNow {
                live: track.is_live(),
                title: track.title.as_str().into(),
                artist: track.artist.as_str().into(),
            };
            return (PlayCard::Track, now);
        }
        match self.no_server(at) {
            Some(Some(_)) => state(PlayCard::Warn, Label::NoServer),
            Some(None) => state(PlayCard::Warn, Label::SearchingServers),
            None => state(PlayCard::Nothing, Label::NothingPlaying),
        }
    }

    /// A value the app does not have yet leaves its row with the label alone.
    pub fn settings_view(&self, at: Duration) -> SettingsData {
        let lang = self.lang;
        let server = if self.unreachable {
            Some(lang.label(Label::ServerUnreachable).to_string())
        } else if self.no_server(at).is_some() {
            Some(lang.label(Label::NoServer).to_string())
        } else {
            self.settings.server.as_ref().map(|s| lang.address(s))
        };
        let mut data = SettingsData {
            title: lang.label(Label::Settings).into(),
            screen_group: lang.label(Label::ScreenGroup).into(),
            sound_group: lang.label(Label::SoundGroup).into(),
            network_group: lang.label(Label::NetworkGroup).into(),
            device_group: lang.label(Label::DeviceGroup).into(),
            night: lang.label(Label::Night).into(),
            night_sub: self.night_row().into(),
            idle: lang.label(Label::TurnOffWhenIdle).into(),
            idle_sub: lang.idle_delay(self.settings.turn_off_when_idle).into(),
            waveform: lang.label(Label::PlaybackWaveform).into(),
            waveform_sub: lang.label(Label::WaveformHint).into(),
            waveform_on: self.settings.waveform,
            server: lang.label(Label::LmsServer).into(),
            server_sub: server.unwrap_or_default().into(),
            server_locked: self.settings.server_locked,
            player: lang.label(Label::Player).into(),
            // No "Saved" under a banner that says nothing is kept.
            player_sub: match self
                .name
                .saved(at)
                .filter(|_| self.settings.not_kept.is_none())
            {
                Some(name) => lang.saved(name).into(),
                None => self.settings.player_name.as_str().into(),
            },
            player_locked: self.settings.player_locked,
            volume: lang.label(Label::AlarmVolume).into(),
            volume_sub: self
                .alarm_volume
                .default_volume()
                .map(|v| lang.percent(v))
                .unwrap_or_default()
                .into(),
            language: lang.label(Label::Language).into(),
            language_sub: lang.name().into(),
            about: lang.label(Label::About).into(),
            about_sub: lang.label(Label::AboutHint).into(),
            clock: lang.label(Label::DateAndTime).into(),
            clock_sub: self.clock_summary().into(),
            ..Default::default()
        };
        if let Some(levels) = self.light_row() {
            data.brightness = lang.label(Label::Brightness).into();
            data.brightness_sub = levels.into();
        }
        if self.settings.battery_offered {
            data.battery = lang.label(Label::BatteryLevel).into();
            data.battery_sub = lang
                .label(match self.settings.battery_level {
                    BatteryLevel::Bar => Label::BatteryBar,
                    BatteryLevel::Percent => Label::BatteryPercent,
                })
                .into();
        }
        if self.network_there() {
            let (sub, icon) = self.network_summary();
            data.network = lang.label(Label::Network).into();
            data.network_sub = sub.into();
            data.network_icon = icon;
        }
        if let Some(why) = self.settings.not_kept {
            data.banner = true;
            data.banner_title = lang.label(Label::NotKept).into();
            data.banner_sub = lang
                .label(match why {
                    NotKept::Storage => Label::StorageUnavailable,
                    NotKept::NewerVersion => Label::SavedByNewer,
                })
                .into();
        } else if self.settings.repaired {
            data.banner = true;
            data.banner_title = lang.label(Label::StorageRepaired).into();
            data.banner_sub = lang.label(Label::SettingsMissing).into();
        }
        if let Some((title, sub)) = self.default_banner(at) {
            data.banner = true;
            data.banner_title = title.into();
            data.banner_sub = sub.into();
        }
        data
    }

    pub fn language_view(&self) -> LanguageData {
        LanguageData {
            title: self.lang.label(Label::Language).into(),
            english: Lang::En.name().into(),
            french: Lang::Fr.name().into(),
            selected: match self.lang {
                Lang::En => 0,
                Lang::Fr => 1,
            },
            note: self.lang.label(Label::LanguageNote).into(),
        }
    }

    pub fn idle_view(&self) -> IdleData {
        let lang = self.lang;
        let on = self.settings.turn_off_when_idle;
        IdleData {
            title: lang.label(Label::TurnOffWhenIdle).into(),
            one_minute: lang.idle_delay(IdleDelay::OneMinute).into(),
            five_minutes: lang.idle_delay(IdleDelay::FiveMinutes).into(),
            quarter_hour: lang.idle_delay(IdleDelay::QuarterHour).into(),
            half_hour: lang.idle_delay(IdleDelay::HalfHour).into(),
            one_hour: lang.idle_delay(IdleDelay::OneHour).into(),
            never: lang.idle_delay(IdleDelay::Never).into(),
            selected: IdleDelay::ALL
                .iter()
                .position(|delay| *delay == on)
                .map_or(-1, |row| row as i32),
        }
    }

    pub fn asleep(&self) -> bool {
        matches!(
            self.ambient,
            AmbientView::NightClock | AmbientView::OffNight
        )
    }

    /// The player is off, by day or at night.
    pub fn off(&self) -> bool {
        matches!(self.ambient, AmbientView::OffDay | AmbientView::OffNight)
    }

    /// LMS tells that the player is on.
    pub(crate) fn powered(&self) -> bool {
        self.now.as_ref().and_then(|now| now.power) == Some(true)
    }

    /// The Clock of the night or of the player turned off covers the pages.
    pub fn covered(&self) -> bool {
        self.asleep() || self.off()
    }

    /// Nothing but a Clock is shown.
    pub fn at_rest(&self) -> bool {
        self.ambient != AmbientView::Awake
    }

    pub fn night_view(&self, wall: &WallClock) -> NightData {
        let next = self.next_alarm.as_ref();
        let snooze = self.snooze_left(wall);
        NightData {
            time: self.written(wall.hour, wall.minute),
            date: self.date(wall).into(),
            has_alarm: next.is_some(),
            alarm_time: next
                .map(|n| self.written(n.hour, n.minute).to_string())
                .unwrap_or_default()
                .into(),
            tint: self.settings.night_theme.into(),
            snoozed: snooze.is_some(),
            snooze_line: snooze
                .map(|(time, _)| self.lang.snooze_line(&time, None))
                .unwrap_or_default()
                .into(),
            stop: self.lang.label(Label::Stop).into(),
            battery: self.battery_line(),
        }
    }

    pub fn off_view(&self, wall: &WallClock) -> OffData {
        let low = self.battery_off_banner(wall);
        OffData {
            night: self.asleep(),
            tint: self.settings.night_theme.into(),
            time: self.written(wall.hour, wall.minute),
            date: self.date(wall).into(),
            alarm: self
                .next_alarm
                .as_ref()
                .map(|next| {
                    let time = self.written(next.hour, next.minute);
                    self.lang.alarm_when(next.day, &time)
                })
                .unwrap_or_default()
                .into(),
            battery: self.battery_line(),
            banner: low.open,
            banner_title: low.title,
            banner_sub: low.sub,
        }
    }

    pub fn night_theme_view(&self) -> NightThemeData {
        let lang = self.lang;
        NightThemeData {
            title: lang.label(Label::NightTheme).into(),
            amber: lang.label(theme_label(NightTheme::Amber)).into(),
            white: lang.label(theme_label(NightTheme::White)).into(),
            red: lang.label(theme_label(NightTheme::Red)).into(),
            selected: self.settings.night_theme.into(),
            sample: self.written(6, 45),
            note: lang.label(Label::NightPreview).into(),
        }
    }

    /// Nothing moves here: the switch shows the value the settings task posts back.
    pub fn waveform_toggle(&self) -> UiCommand {
        UiCommand::Setting(SettingChange::Waveform(!self.settings.waveform))
    }

    /// None for the current playlist and for a source whose name is not known.
    fn source_name<'a>(&self, url: Option<&str>, station: Option<&'a str>) -> Option<&'a str> {
        if url == Some(BUILT_IN_SOUND) {
            Some(self.lang.label(Label::BuiltInSound))
        } else {
            station
        }
    }

    fn editor_source_of<'a>(&self, editor: &'a Editor) -> &'a str {
        match editor.url() {
            None => self.lang.label(Label::CurrentPlaylist),
            Some(url) => self
                .source_name(Some(url), editor.station())
                .filter(|name| !name.is_empty())
                .unwrap_or(url),
        }
    }

    fn row(&self, alarm: &LmsAlarm) -> AlarmRow {
        let minutes = alarm.spec.time.as_secs() / 60 % (24 * 60);
        AlarmRow {
            time: self.written((minutes / 60) as u8, (minutes % 60) as u8),
            label: self
                .lang
                .alarm_row_label(
                    &alarm.spec.days,
                    alarm.spec.repeat,
                    self.source_name(alarm.spec.url.as_deref(), alarm.station.as_deref()),
                )
                .into(),
            enabled: self.shown_enabled(alarm),
        }
    }

    /// The row at `index` of the list, to redraw one switch without the whole page.
    pub fn alarm_row(&self, index: usize) -> Option<AlarmRow> {
        self.alarm_rows().get(index).map(|alarm| self.row(alarm))
    }

    pub fn alarms_view(&self, at: Duration) -> AlarmsData {
        let lang = self.lang;
        let rows: Vec<AlarmRow> = self
            .alarm_rows()
            .into_iter()
            .map(|alarm| self.row(alarm))
            .collect();
        let listed = !rows.is_empty();
        let mut data = AlarmsData {
            title: lang.label(Label::Alarms).into(),
            rows: ModelRc::new(VecModel::from(rows)),
            empty_title: lang.label(Label::NoAlarm).into(),
            empty_text: lang.label(Label::AlarmsEmpty).into(),
            add: lang.label(Label::AddAlarm).into(),
            delete: lang.label(Label::Delete).into(),
            ..Default::default()
        };
        if !self.network_up {
            data.banner = true;
            data.banner_title = lang.label(Label::NoNetwork).into();
            data.banner_sub = lang
                .label(if listed {
                    Label::WifiLostList
                } else {
                    Label::WifiLostBare
                })
                .into();
        } else if let Some(secs) = self.retry_secs(at) {
            data.banner = true;
            data.banner_title = lang.label(Label::ServerUnreachable).into();
            data.banner_sub = lang.unreachable_host(&self.server_host, secs).into();
        } else if let Some(server) = self.absent_server() {
            data.absent = true;
            data.banner_title = lang.not_found(server).into();
            data.banner_sub = lang.label(Label::RingBuiltIn).into();
            data.choose = lang.label(Label::ChooseServer).into();
            let said = |since| at.saturating_sub(since) < LOCKED_HIDE_AFTER;
            if self.locked_at.is_some_and(said) {
                data.notice = lang.not_edited_without(server).into();
            }
        } else if self.left_off.is_some() && !self.alarms_on {
            data.banner = true;
            data.banner_title = lang.label(Label::AlarmLeftOff).into();
            data.banner_sub = lang.label(Label::AlarmsNotTurnedOn).into();
        }
        data
    }

    /// The title and subtitle of the banner over a change to an alarm. As on the list, the
    /// network before the server; a refused change last, named by `refused`. The server's own
    /// text goes to the log only.
    fn edit_banner(
        &self,
        at: Duration,
        failure: Option<&LmsFailure>,
        refused: Label,
    ) -> Option<(&'static str, String)> {
        let lang = self.lang;
        if !self.network_up {
            let sub = lang.label(Label::WifiLost).to_owned();
            return Some((lang.label(Label::NoNetwork), sub));
        }
        if let Some(secs) = self.retry_secs(at) {
            let sub = lang.unreachable_host(&self.server_host, secs);
            return Some((lang.label(Label::ServerUnreachable), sub));
        }
        failure.map(|failure| match failure {
            LmsFailure::NotConnected => {
                let sub = self.server_host.clone();
                (lang.label(Label::ServerUnreachable), sub)
            }
            _ => (lang.label(refused), String::new()),
        })
    }

    /// The editor, or a closed one.
    pub fn editor_view(&self, at: Duration) -> EditorData {
        let Some(editor) = &self.editor else {
            return EditorData::default();
        };
        let lang = self.lang;
        let default = self.alarm_volume.default_volume();
        let volume = editor.volume(default).map(|v| {
            if editor.follows(default) {
                lang.default_volume(v)
            } else {
                lang.percent(v)
            }
        });
        let days: Vec<DayPill> = lang
            .short_days()
            .into_iter()
            .zip(editor.days())
            .map(|(name, on)| DayPill {
                name: name.into(),
                on,
            })
            .collect();
        let mut data = EditorData {
            open: true,
            title: lang.label(Label::Alarm).into(),
            ok: lang.label(Label::Ok).into(),
            ok_enabled: self.alarms_editable()
                && !editor.saving
                && !self.edited_is_deleting()
                && editor.action(default).is_some(),
            editable: !editor.saving,
            time: self.written(editor.hour(), editor.minute()),
            days_label: lang.label(Label::Days).into(),
            days: ModelRc::new(VecModel::from(days)),
            source: lang.label(Label::Source).into(),
            source_sub: self.editor_source_of(editor).into(),
            volume: lang.label(Label::Volume).into(),
            volume_sub: volume.unwrap_or_default().into(),
            alarm_volume: lang.label(Label::AlarmVolume).into(),
            once: lang.label(Label::Once).into(),
            once_on: editor.once(),
            delete_enabled: self.edited_to_delete().is_some(),
            ..Default::default()
        };
        if editor.id().is_some() {
            data.delete = lang.label(Label::DeleteAlarm).into();
        }
        if let Some((title, sub)) = self.edit_banner(at, editor.failure.as_ref(), Label::SaveFailed)
        {
            data.banner = true;
            data.banner_title = title.into();
            data.banner_sub = sub.into();
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transition::WaveView;
    use crate::waveform::Span;
    use melosik_core::{AlarmDay, Language, LmsReply, RingSound, Ticket, Waveform, WaveformKey};

    const S: fn(u64) -> Duration = Duration::from_secs;

    fn rung(id: &str) -> Ringing {
        Ringing {
            id: id.into(),
            sound: RingSound::Server,
        }
    }

    fn wall() -> WallClock {
        WallClock {
            weekday: 0,
            day: 30,
            month: 11,
            year: 2026,
            hour: 6,
            minute: 42,
        }
    }

    #[test]
    fn the_ring_screen_follows_a_language_change() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&UiUpdate::AlarmRinging(Some(rung("1"))), S(0));
        let english = m.ringing_view(&wall());
        assert_eq!(english.stop, "Stop");
        m.apply(
            &UiUpdate::Settings(SettingsView {
                language: Language::French,
                ..Default::default()
            }),
            S(1),
        );
        assert!(m.ringing());
        let ring = m.ringing_view(&wall());
        assert_eq!(
            (ring.snooze.as_str(), ring.stop.as_str()),
            ("Répéter", "Arrêter")
        );
        assert_ne!(ring.header, english.header);
        assert_ne!(ring.snooze_detail, english.snooze_detail);
    }

    #[test]
    fn the_ring_screen_follows_the_alarm_and_resumes_after_the_snooze() {
        let mut m = Model::new(Lang::En, "lms");
        assert!(!m.ringing());
        assert!(m.apply(&UiUpdate::AlarmRinging(Some(rung("1"))), S(1)));
        assert!(m.ringing());
        let ring = m.ringing_view(&wall());
        assert_eq!(ring.header, "Alarm");
        assert_eq!(ring.time.to_string(), "06:42");
        assert_eq!(ring.snooze, "Snooze");
        assert_eq!(ring.snooze_detail, "9 min · resumes at 06:51");
        assert_eq!(ring.stop, "Stop");
        assert_eq!(ring.stop_detail, "Turns this alarm off");
        let late = WallClock {
            hour: 23,
            minute: 58,
            ..wall()
        };
        assert_eq!(
            m.ringing_view(&late).snooze_detail,
            "9 min · resumes at 00:07"
        );
        let mut m = Model::new(Lang::Fr, "lms").with_snooze_min(30);
        let ring = m.ringing_view(&late);
        assert_eq!(ring.snooze_detail, "30 min · reprend à 00:28");
        assert_eq!(
            (ring.snooze.as_str(), ring.stop.as_str()),
            ("Répéter", "Arrêter")
        );
        m.apply(&UiUpdate::SnoozeMinutes(5), S(1));
        assert_eq!(
            m.ringing_view(&late).snooze_detail,
            "5 min · reprend à 00:03"
        );
        let day = Model::new(Lang::En, "lms").with_snooze_min(24 * 60 + 5);
        assert_eq!(
            day.ringing_view(&wall()).snooze_detail,
            "1445 min · resumes at 06:47"
        );
        m.apply(&UiUpdate::AlarmRinging(Some(rung("1"))), S(1));
        m.apply(&UiUpdate::AlarmRinging(None), S(2));
        assert!(!m.ringing());
    }

    fn playing(mode: PlayMode, volume: u8, track: Option<Track>) -> UiUpdate {
        UiUpdate::NowPlaying(NowPlaying {
            mode,
            volume: Some(volume),
            elapsed: S(80),
            track,
            ..Default::default()
        })
    }

    fn url_of(id: i64) -> String {
        format!("file:///music/{id}.flac")
    }

    fn levels(track: i64, level: u8) -> UiUpdate {
        UiUpdate::Waveform {
            key: WaveformKey {
                url: url_of(track),
                duration: S(160),
            },
            levels: Waveform::new([level; Waveform::LEVELS]),
        }
    }

    fn numbered(id: Option<i64>, duration: Option<Duration>) -> UiUpdate {
        let track = Track {
            id,
            url: id.map(url_of),
            ..track("Massive Attack", duration)
        };
        playing(PlayMode::Play, 40, Some(track))
    }

    /// The height of the first bar and the number of played ones, `None` for the plain bar.
    fn drawn(m: &Model, at: Duration) -> Option<(f32, i32)> {
        use slint::Model as _;
        let WaveView {
            shown: true,
            heights,
            played,
            ..
        } = m.wave_view(Span::of(496.0 / 9.0), at)
        else {
            return None;
        };
        assert_eq!(heights.row_count(), 55);
        Some((heights.row_data(0)?, played))
    }

    fn settings(view: SettingsView) -> UiUpdate {
        UiUpdate::Settings(view)
    }

    fn snoozed(hour: u8, minute: u8) -> UiUpdate {
        UiUpdate::Snoozed(Some(SnoozeEnd { hour, minute }))
    }

    fn next_at(hour: u8, minute: u8) -> UiUpdate {
        UiUpdate::NextAlarm(Some(melosik_core::NextAlarm {
            hour,
            minute,
            day: AlarmDay::Today,
            source: "Radio Nova".into(),
            built_in: false,
        }))
    }

    fn line_at(m: &Model, minute: u8, hour: u8) -> Option<String> {
        let wall = WallClock {
            hour,
            minute,
            ..wall()
        };
        let clock = m.clock_view(&wall, S(0));
        assert_eq!(clock.snoozed, m.night_view(&wall).snoozed);
        clock.snoozed.then(|| clock.snooze_line.to_string())
    }

    #[test]
    fn a_snooze_shows_its_end_and_the_minutes_left() {
        let mut m = Model::new(Lang::En, "lms");
        assert_eq!(line_at(&m, 42, 6), None);
        assert!(!m.night_view(&wall()).snoozed);
        m.apply(&snoozed(6, 51), S(0));
        for (minute, left) in [(42, 9), (43, 8), (50, 1), (51, 1)] {
            let line = format!("Rings at 06:51 · in {left} min");
            assert_eq!(line_at(&m, minute, 6), Some(line));
        }
        // Moved, by a second snooze or by the server.
        m.apply(&snoozed(6, 54), S(0));
        assert_eq!(
            line_at(&m, 46, 6).as_deref(),
            Some("Rings at 06:54 · in 8 min")
        );
        assert_eq!(m.night_view(&wall()).snooze_line, "Rings at 06:54");
        m.apply(
            &settings(SettingsView {
                language: Language::French,
                ..Default::default()
            }),
            S(0),
        );
        let clock = m.clock_view(&wall(), S(0));
        assert_eq!(
            (clock.stop.as_str(), clock.stop_hold.as_str()),
            ("Arrêter", "Maintenir appuyé")
        );
        assert_eq!(m.night_view(&wall()).snooze_line, "Reprend à 06:54");
        m.apply(&UiUpdate::Snoozed(None), S(0));
        assert_eq!(line_at(&m, 46, 6), None);
        assert_eq!(m.night_view(&wall()).snooze_line, "");
    }

    #[test]
    fn a_snooze_over_midnight_counts_across_it() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&snoozed(0, 4), S(0));
        assert_eq!(
            line_at(&m, 55, 23).as_deref(),
            Some("Rings at 00:04 · in 9 min")
        );
        assert_eq!(
            line_at(&m, 3, 0).as_deref(),
            Some("Rings at 00:04 · in 1 min")
        );
    }

    #[test]
    fn a_clock_set_during_a_snooze_never_shows_a_wrong_wait() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&snoozed(6, 51), S(0));
        // Put back an hour, then past the end that the alarm has not rung for yet.
        assert_eq!(line_at(&m, 42, 5).as_deref(), Some("Rings at 06:51"));
        assert_eq!(line_at(&m, 52, 6).as_deref(), Some("Rings at 06:51"));
        let mut m = Model::new(Lang::En, "lms").with_snooze_min(90);
        m.apply(&snoozed(8, 12), S(0));
        assert_eq!(
            line_at(&m, 42, 6).as_deref(),
            Some("Rings at 08:12 · in 90 min")
        );
    }

    #[test]
    fn a_snooze_is_told_from_the_alarm_due_before_its_end() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&next_at(6, 45), S(0));
        m.apply(&snoozed(6, 51), S(0));
        assert_eq!(
            line_at(&m, 42, 6).as_deref(),
            Some("Rings at 06:51 · in 9 min")
        );
        m.apply(&UiUpdate::Snoozed(None), S(0));
        let clock = m.clock_view(&wall(), S(0));
        assert!(!clock.snoozed);
        assert_eq!(clock.alarm_time.to_string(), "06:45");
    }

    #[test]
    fn a_snooze_keeps_the_banner_of_a_lost_network() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&snoozed(6, 51), S(0));
        m.apply(&UiUpdate::Network(false), S(0));
        let clock = m.clock_view(&wall(), S(0));
        assert!(clock.banner && clock.snoozed);
        assert_eq!(clock.banner_title, "No network");
        assert_eq!(clock.snooze_line, "Rings at 06:51 · in 9 min");
    }

    #[test]
    fn the_waveform_setting_off_draws_the_plain_bar() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&numbered(Some(4021), Some(S(160))), S(0));
        m.apply(&levels(4021, 255), S(0));
        assert!(drawn(&m, S(0)).is_some(), "drawn before the settings come");
        m.apply(&settings(SettingsView::default()), S(0));
        assert_eq!(drawn(&m, S(0)), None);
        m.apply(
            &settings(SettingsView {
                waveform: true,
                ..Default::default()
            }),
            S(0),
        );
        assert!(drawn(&m, S(0)).is_some());
    }

    #[test]
    fn the_night_clock_has_the_time_the_date_and_the_next_alarm() {
        let mut m = Model::new(Lang::En, "lms");
        let night = m.night_view(&wall());
        assert_eq!(night.time.to_string(), "06:42");
        assert!(!night.has_alarm);
        assert_eq!(
            (night.date.as_str(), night.alarm_time.as_str()),
            ("Monday, November 30", "")
        );
        assert_eq!(night.tint, NightTint::Amber);
        m.apply(
            &UiUpdate::NextAlarm(Some(melosik_core::NextAlarm {
                hour: 7,
                minute: 5,
                day: AlarmDay::Today,
                source: "Radio Nova".into(),
                built_in: false,
            })),
            S(1),
        );
        m.apply(
            &settings(SettingsView {
                language: Language::French,
                night_theme: NightTheme::Red,
                ..Default::default()
            }),
            S(1),
        );
        let night = m.night_view(&wall());
        assert_eq!(
            (night.alarm_time.as_str(), night.has_alarm),
            ("07:05", true)
        );
        assert_eq!(
            (night.date.as_str(), night.tint),
            ("Lundi 30 novembre", NightTint::Red)
        );
    }

    #[test]
    fn the_night_theme_page_and_its_row_follow_the_settings() {
        let mut m = Model::new(Lang::En, "lms");
        for (theme, label) in [
            (NightTheme::Amber, "Amber"),
            (NightTheme::White, "Dimmed white"),
            (NightTheme::Red, "Dark red"),
        ] {
            m.apply(
                &settings(SettingsView {
                    night_theme: theme,
                    ..Default::default()
                }),
                S(1),
            );
            let row = m.settings_view(Duration::ZERO).night_sub;
            assert_eq!(row, format!("00:00 to 00:00 · {label}"));
            assert_eq!(NightTheme::from(m.night_theme_view().selected), theme);
        }
        let page = m.night_theme_view();
        let labels = [&page.amber, &page.white, &page.red].map(|l| l.as_str());
        assert_eq!(labels, ["Amber", "Dimmed white", "Dark red"]);
    }

    #[test]
    fn the_night_comes_and_goes_with_the_night_task() {
        let mut m = Model::new(Lang::En, "lms");
        assert!(!m.asleep() && !m.at_rest());
        for (ambient, asleep, at_rest) in [
            (AmbientView::NightClock, true, true),
            (AmbientView::DayClock, false, true),
            (AmbientView::OffNight, true, true),
            (AmbientView::OffDay, false, true),
            (AmbientView::Awake, false, false),
        ] {
            m.apply(&UiUpdate::Ambient(ambient), S(1));
            assert_eq!((m.asleep(), m.at_rest()), (asleep, at_rest));
            let off = matches!(ambient, AmbientView::OffDay | AmbientView::OffNight);
            assert_eq!((m.off(), m.covered()), (off, off || asleep), "{ambient:?}");
        }
    }

    #[test]
    fn the_off_view_follows_the_state() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&UiUpdate::Ambient(AmbientView::OffDay), S(1));
        let d = m.off_view(&wall());
        assert!(!d.night);
        assert_eq!((&*d.time.to_string(), &*d.alarm), ("06:42", ""));
        assert_eq!(d.date, "Monday, November 30");

        for (day, en, fr) in [
            (AlarmDay::Today, "Today 07:00", "Aujourd\u{2019}hui 07:00"),
            (AlarmDay::Tomorrow, "Tomorrow 07:00", "Demain 07:00"),
            (AlarmDay::Weekday(3), "Thursday 07:00", "Jeudi 07:00"),
        ] {
            let next = NextAlarm {
                hour: 7,
                minute: 0,
                day,
                source: "Radio Nova".into(),
                built_in: false,
            };
            m.apply(&UiUpdate::NextAlarm(Some(next)), S(1));
            for (language, line) in [(Language::English, en), (Language::French, fr)] {
                m.apply(
                    &settings(SettingsView {
                        language,
                        ..Default::default()
                    }),
                    S(1),
                );
                assert_eq!(m.off_view(&wall()).alarm, line);
            }
        }
        assert_eq!(m.off_view(&wall()).date, "Lundi 30 novembre");
        m.apply(&UiUpdate::NextAlarm(None), S(1));
        assert_eq!(m.off_view(&wall()).alarm, "");

        m.apply(&UiUpdate::Ambient(AmbientView::OffNight), S(1));
        for theme in [NightTheme::Amber, NightTheme::White, NightTheme::Red] {
            m.apply(
                &settings(SettingsView {
                    night_theme: theme,
                    ..Default::default()
                }),
                S(1),
            );
            let d = m.off_view(&wall());
            assert!(d.night);
            assert_eq!(NightTheme::from(d.tint), theme);
        }
    }

    #[test]
    fn the_idle_page_and_its_row_follow_the_settings() {
        let mut m = Model::new(Lang::En, "lms");
        assert_eq!(m.settings_view(Duration::ZERO).idle_sub, "5 minutes");
        for (language, title, labels) in [
            (
                Language::English,
                "Turn off when idle",
                [
                    "1 minute",
                    "5 minutes",
                    "15 minutes",
                    "30 minutes",
                    "1 hour",
                    "Never",
                ],
            ),
            (
                Language::French,
                "\u{c9}teindre au repos",
                [
                    "1 minute",
                    "5 minutes",
                    "15 minutes",
                    "30 minutes",
                    "1 heure",
                    "Jamais",
                ],
            ),
        ] {
            for (row, delay) in IdleDelay::ALL.into_iter().enumerate() {
                m.apply(
                    &settings(SettingsView {
                        language,
                        turn_off_when_idle: delay,
                        ..Default::default()
                    }),
                    S(1),
                );
                let d = m.idle_view();
                assert_eq!(d.selected, row as i32);
                assert_eq!(d.title, title);
                let shown = [
                    &d.one_minute,
                    &d.five_minutes,
                    &d.quarter_hour,
                    &d.half_hour,
                    &d.one_hour,
                    &d.never,
                ];
                assert_eq!(shown.map(|l| l.as_str()), labels);
                assert_eq!(m.settings_view(Duration::ZERO).idle_sub, labels[row]);
            }
        }
    }

    #[test]
    fn the_settings_have_four_titles() {
        for (lang, titles) in [
            (
                Lang::En,
                ["Screen", "Sound and alarm", "Network and server", "Device"],
            ),
            (
                Lang::Fr,
                ["Écran", "Son et réveil", "Réseau et serveur", "Appareil"],
            ),
        ] {
            let view = Model::new(lang, "lms").settings_view(Duration::ZERO);
            let groups = [
                view.screen_group,
                view.sound_group,
                view.network_group,
                view.device_group,
            ];
            assert_eq!(groups, titles);
        }
    }

    #[test]
    fn a_setting_without_a_value_leaves_its_row_with_the_label() {
        let mut m = Model::new(Lang::En, "lms");
        let view = m.settings_view(Duration::ZERO);
        assert_eq!(
            (view.server_sub.as_str(), view.player_sub.as_str()),
            ("", "")
        );
        assert_eq!(
            (view.night_sub.as_str(), view.volume_sub.as_str()),
            ("00:00 to 00:00 · Amber", "")
        );
        assert!(!view.banner);
        m.apply(
            &settings(SettingsView {
                language: Language::French,
                player_name: "Cuisine".into(),
                not_kept: Some(NotKept::Storage),
                ..Default::default()
            }),
            S(0),
        );
        let view = m.settings_view(Duration::ZERO);
        assert_eq!(view.player_sub, "Cuisine");
        assert!(view.banner);
        assert_eq!(view.banner_title, "Réglages non conservés");
        assert_eq!(view.banner_sub, "Stockage indisponible");
        assert_eq!(m.lang(), Lang::Fr);
        m.apply(
            &settings(SettingsView {
                not_kept: Some(NotKept::NewerVersion),
                ..Default::default()
            }),
            S(0),
        );
        assert_eq!(
            m.settings_view(Duration::ZERO).banner_sub,
            "Saved by a newer version"
        );
    }

    #[test]
    fn a_repaired_storage_is_told_unless_changes_are_not_kept() {
        let mut m = Model::new(Lang::En, "lms");
        let mut banner = |language, not_kept| {
            m.apply(
                &settings(SettingsView {
                    language,
                    not_kept,
                    repaired: true,
                    ..Default::default()
                }),
                S(0),
            );
            let view = m.settings_view(Duration::ZERO);
            assert!(view.banner);
            (view.banner_title.to_string(), view.banner_sub.to_string())
        };
        let pair = |title: &str, sub: &str| (title.to_owned(), sub.to_owned());
        assert_eq!(
            banner(Language::English, None),
            pair("Storage repaired", "Some settings may be missing")
        );
        assert_eq!(
            banner(Language::French, None),
            pair("Stockage réparé", "Des réglages peuvent manquer")
        );
        assert_eq!(
            banner(Language::English, Some(NotKept::Storage)),
            pair("Settings won't be kept", "Storage unavailable")
        );
    }

    #[test]
    fn the_server_row_says_when_the_server_does_not_answer() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(
            &settings(SettingsView {
                server: Some(melosik_core::ServerAddress {
                    host: "192.168.1.20".into(),
                    port: 9000,
                }),
                ..Default::default()
            }),
            S(0),
        );
        let retrying = ConnectionState::Retrying {
            attempt: 1,
            delay: Duration::from_secs(5),
        };
        for (state, sub) in [
            (retrying, "Server unreachable"),
            (ConnectionState::Connecting, "Server unreachable"),
            (
                ConnectionState::Connected {
                    version: "9.1.2".into(),
                },
                "192.168.1.20:9000",
            ),
            (ConnectionState::Connecting, "192.168.1.20:9000"),
        ] {
            m.apply(&UiUpdate::Connection(state), S(0));
            assert_eq!(m.settings_view(Duration::ZERO).server_sub, sub);
        }
    }

    #[test]
    fn the_waveform_shows_only_on_its_own_track() {
        let mut m = Model::new(Lang::En, "lms");
        assert_eq!(drawn(&m, S(0)), None);
        assert!(m.apply(&levels(7, 255), S(0)));
        assert_eq!(drawn(&m, S(0)), None);
        // The levels came before their track.
        m.apply(&numbered(Some(7), Some(S(160))), S(0));
        assert_eq!(drawn(&m, S(0)), Some((1.0, 28)));
        assert_eq!(drawn(&m, S(40)), Some((1.0, 42)));
        assert_eq!(drawn(&m, S(4000)), Some((1.0, 55)));

        // Another track: the levels kept are not its own, whether its own come or not.
        m.apply(&numbered(Some(8), Some(S(160))), S(0));
        assert_eq!(drawn(&m, S(0)), None);
        m.apply(&levels(7, 255), S(0));
        assert_eq!(drawn(&m, S(0)), None);
        m.apply(&levels(8, 0), S(0));
        assert_eq!(drawn(&m, S(0)), Some((0.0, 28)));

        m.apply(&playing(PlayMode::Stop, 40, None), S(0));
        assert_eq!(drawn(&m, S(0)), None);
    }

    /// A rescan, or another server, gives the id to another track.
    #[test]
    fn the_same_id_on_another_track_keeps_the_bar() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&levels(7, 255), S(0));
        m.apply(&numbered(Some(7), Some(S(161))), S(0));
        assert_eq!(drawn(&m, S(0)), None);
        let other = Track {
            url: Some(url_of(8)),
            ..track("Massive Attack", Some(S(160)))
        };
        assert_eq!(other.id, Some(7));
        m.apply(&playing(PlayMode::Play, 40, Some(other)), S(0));
        assert_eq!(drawn(&m, S(0)), None);
    }

    #[test]
    fn a_track_without_url_or_duration_keeps_the_bar() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&levels(7, 255), S(0));
        for (id, duration) in [
            (None, Some(S(160))),
            (Some(7), None),
            (Some(7), Some(S(0))),
            // A radio.
            (Some(-7), None),
        ] {
            m.apply(&numbered(id, duration), S(0));
            assert_eq!(drawn(&m, S(0)), None, "{id:?} {duration:?}");
        }
    }

    fn track(artist: &str, duration: Option<Duration>) -> Track {
        Track {
            id: Some(7),
            title: "Teardrop".into(),
            artist: artist.into(),
            album: "Mezzanine".into(),
            duration,
            url: Some(url_of(7)),
            cover: None,
        }
    }

    fn retrying(delay: u64) -> UiUpdate {
        UiUpdate::Connection(ConnectionState::Retrying {
            attempt: 1,
            delay: S(delay),
        })
    }

    #[test]
    fn clock_face_and_alarm_card() {
        let mut m = Model::new(Lang::En, "lms");
        let c = m.clock_view(&wall(), S(0));
        assert_eq!(c.time.to_string(), "06:42");
        assert_eq!(c.date, "Monday, November 30");
        assert_eq!(c.alarm_key, "Next alarm");
        assert_eq!(c.no_alarm, "No alarm");
        assert_eq!(c.play_key, "Playing");
        assert!(!c.has_alarm);
        let play = m.play_view(S(0));
        assert_eq!(play.card, PlayCard::Nothing);
        assert_eq!(play.text, "Nothing playing");
        assert!(!c.banner);

        let next = NextAlarm {
            hour: 7,
            minute: 5,
            day: AlarmDay::Tomorrow,
            source: "Radio Nova".into(),
            built_in: false,
        };
        assert!(m.apply(&UiUpdate::NextAlarm(Some(next)), S(0)));
        let c = m.clock_view(&wall(), S(0));
        assert!(c.has_alarm);
        assert_eq!(c.alarm_time.to_string(), "07:05");
        assert_eq!(c.alarm_label, "Tomorrow · Radio Nova");
        m.apply(&UiUpdate::NextAlarm(None), S(0));
        assert!(!m.clock_view(&wall(), S(0)).has_alarm);
    }

    #[test]
    fn clock_play_card_states() {
        let mut m = Model::new(Lang::Fr, "lms");
        m.set_has_cover(true);
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("Massive Attack", None))),
            S(0),
        );
        let play = m.play_view(S(0));
        assert_eq!(play.card, PlayCard::Track);
        assert_eq!(play.text, "Teardrop · Massive Attack");
        assert!(m.has_cover());
        let c = m.clock_view(&wall(), S(0));
        assert_eq!(c.play_key, "En lecture");

        m.apply(&playing(PlayMode::Play, 30, Some(track("", None))), S(0));
        assert_eq!(m.play_view(S(0)).text, "Teardrop");

        m.apply(&retrying(5), S(0));
        let play = m.play_view(S(0));
        assert_eq!(play.card, PlayCard::Warn);
        assert_eq!(play.text, "Serveur injoignable");
        assert!(!m.clock_view(&wall(), S(0)).banner);

        m.apply(&UiUpdate::Network(false), S(0));
        let play = m.play_view(S(0));
        assert_eq!(play.card, PlayCard::Warn);
        assert_eq!(play.text, "Pas de réseau");
        let c = m.clock_view(&wall(), S(0));
        assert!(c.banner);
        assert_eq!(c.banner_title, "Pas de réseau");
        assert_eq!(c.banner_sub, "Wi-Fi perdu · l’heure reste affichée");
    }

    #[test]
    fn now_playing_interpolates_while_playing() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(
            &playing(
                PlayMode::Play,
                30,
                Some(track("Massive Attack", Some(S(245)))),
            ),
            S(10),
        );
        let n = m.now_view(S(10));
        assert_eq!(n.state, NowState::Playing);
        let track_shown = m.track_view(S(10));
        assert_eq!(track_shown.title, "Teardrop");
        assert_eq!(track_shown.artist, "Massive Attack");
        assert_eq!(track_shown.album, "Mezzanine");
        assert_eq!(track_shown.total, "4:05");
        let time = m.time_view(S(10));
        assert_eq!(time.elapsed, "1:20");
        assert!((time.progress - 80.0 / 245.0).abs() < 1e-6);
        assert!(n.playing);
        assert!(!m.volume_shown(S(10)));
        assert!(!n.error_shown);
        assert_eq!(m.time_view(S(15)).elapsed, "1:25");
        assert_eq!(m.time_view(S(1000)).elapsed, "4:05");
        assert!((m.time_view(S(1000)).progress - 1.0).abs() < 1e-6);

        m.apply(
            &playing(PlayMode::Pause, 30, Some(track("x", Some(S(245))))),
            S(20),
        );
        assert_eq!(m.time_view(S(60)).elapsed, "1:20");
        assert!(!m.now_view(S(60)).playing);
    }

    /// The steps of a fade must not move the knob of the plain bar.
    #[test]
    fn the_time_shown_moves_by_whole_seconds_and_reaches_the_end() {
        let mut m = Model::new(Lang::En, "lms");
        let total = Duration::from_millis(245_600);
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("x", Some(total)))),
            S(10),
        );
        let shown = m.time_view(S(15));
        assert_eq!(m.time_view(S(15) + Duration::from_millis(999)), shown);
        assert_ne!(m.time_view(S(16)), shown);
        assert_eq!(m.time_view(S(1000)).progress, 1.0);
    }

    #[test]
    fn without_a_track_nothing_is_said_of_one() {
        let mut m = Model::new(Lang::En, "lms");
        m.set_has_cover(true);
        m.apply(&playing(PlayMode::Stop, 30, None), S(0));
        assert_eq!(m.track_view(S(1)), TrackData::default());
        assert_eq!(m.time_view(S(1)), TimeData::default());
        assert!(!m.has_cover());
    }

    #[test]
    fn radio_without_duration_has_no_progress() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&playing(PlayMode::Play, 30, Some(track("FIP", None))), S(0));
        let time = m.time_view(S(5));
        assert_eq!(time.elapsed, "1:25");
        assert_eq!(time.progress, 0.0);
        assert_eq!(m.track_view(S(5)).total, "");
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("FIP", Some(S(0))))),
            S(0),
        );
        assert_eq!(m.time_view(S(5)).progress, 0.0);
        assert_eq!(m.track_view(S(5)).total, "0:00");
    }

    #[test]
    fn now_playing_state_screens() {
        let mut m = Model::new(Lang::En, "lms.local");
        let n = m.now_view(S(0));
        assert_eq!(n.state, NowState::Loading);
        assert_eq!(n.state_title, "");
        assert_eq!(n.state_sub, "Loading…");
        assert_eq!(n.state_action, "");
        assert!(!n.error_shown);

        m.apply(&retrying(5), S(0));
        let n = m.now_view(S(1));
        assert_eq!(n.state, NowState::Unreachable);
        assert_eq!(n.state_title, "Server unreachable");
        assert_eq!(n.state_sub, "lms.local · retrying in 4 s");
        assert_eq!(n.state_action, "Retry");
        assert_eq!(m.now_view(S(9)).state_sub, "lms.local · retrying in 0 s");
        assert_eq!(
            m.now_view(Duration::from_millis(500)).state_sub,
            "lms.local · retrying in 5 s"
        );

        let connected = UiUpdate::Connection(ConnectionState::Connected {
            version: "9".into(),
        });
        m.apply(&connected, S(2));
        m.apply(&playing(PlayMode::Stop, 30, None), S(2));
        let n = m.now_view(S(2));
        assert_eq!(n.state, NowState::Nothing);
        assert_eq!(n.state_title, "Nothing playing");
        assert_eq!(n.state_sub, "Choose music or a radio");
        assert_eq!(n.state_action, "Browse");

        assert!(!n.error_shown);
    }

    #[test]
    fn the_unreachable_detail_counts_down_while_retrying() {
        let mut m = Model::new(Lang::En, "lms.local");
        assert_eq!(m.unreachable_detail(S(0)), "lms.local");
        m.apply(&retrying(5), S(0));
        assert_eq!(m.unreachable_detail(S(1)), "lms.local · retrying in 4 s");
        assert_eq!(
            m.unreachable_detail(S(1)),
            m.now_view(S(1)).state_sub.as_str()
        );
    }

    #[test]
    fn network_down_is_a_banner_over_the_kept_screen() {
        let mut m = Model::new(Lang::Fr, "lms");
        m.apply(&UiUpdate::Network(false), S(0));
        let n = m.now_view(S(0));
        assert_eq!(n.state, NowState::Loading);
        assert!(n.error_shown);
        assert_eq!(n.error_title, "Pas de réseau");
        assert_eq!(n.error_sub, "Wi-Fi perdu · l’heure reste affichée");

        m.apply(&retrying(5), S(0));
        let n = m.now_view(S(0));
        assert_eq!(n.state, NowState::Unreachable);
        assert_eq!(n.state_action, "Réessayer");
        assert_eq!(n.error_title, "Pas de réseau");

        m.apply(
            &playing(PlayMode::Play, 30, Some(track("a", Some(S(245))))),
            S(0),
        );
        let n = m.now_view(S(1));
        assert_eq!(n.state, NowState::Playing);
        assert_eq!(m.track_view(S(1)).title, "Teardrop");
        assert_eq!(m.time_view(S(1)).elapsed, "1:21");
        assert_eq!(n.error_title, "Pas de réseau");
        assert_eq!(n.state_action, "");

        m.apply(&UiUpdate::Network(true), S(2));
        let n = m.now_view(S(2));
        assert_eq!(n.error_title, "Serveur injoignable");
        assert_eq!(n.error_sub, "Nouvelle tentative dans 3 s");
    }

    #[test]
    fn unreachable_with_a_track_keeps_the_player_and_shows_the_banner() {
        let mut m = Model::new(Lang::Fr, "lms");
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("a", Some(S(245))))),
            S(0),
        );
        m.apply(&retrying(12), S(0));
        let n = m.now_view(S(0));
        assert_eq!(n.state, NowState::Playing);
        assert!(n.error_shown);
        assert_eq!(n.error_title, "Serveur injoignable");
        assert_eq!(n.error_sub, "Nouvelle tentative dans 12 s");
    }

    #[test]
    fn volume_banner_shows_on_a_change_then_hides() {
        let mut m = Model::new(Lang::Fr, "lms");
        m.apply(&playing(PlayMode::Play, 30, Some(track("a", None))), S(0));
        assert_eq!(m.volume_hide_at(), None);
        m.apply(&playing(PlayMode::Play, 35, Some(track("a", None))), S(1));
        assert_eq!(m.volume_hide_at(), None, "a status is not the banner");

        m.apply(&UiUpdate::Volume(35), S(3));
        assert_eq!(m.volume_hide_at(), Some(S(5)));
        let n = m.now_view(S(4));
        assert!(m.volume_shown(S(4)));
        assert_eq!(n.volume, 35);
        assert_eq!(n.volume_text, "35");
        assert!(!m.volume_shown(S(5)));

        assert!(m.apply(&UiUpdate::Volume(40), S(10)));
        let n = m.now_view(S(11));
        assert!(m.volume_shown(S(11)));
        assert_eq!(n.volume, 40);

        m.apply(&UiUpdate::Network(false), S(10));
        let n = m.now_view(S(11));
        assert_eq!(n.state, NowState::Playing);
        assert!(n.error_shown);
        assert!(
            m.volume_shown(S(11)),
            "the knob gives feedback under the banner"
        );
    }

    #[test]
    fn volume_shows_on_an_idle_screen() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&UiUpdate::Volume(20), S(1));
        let n = m.now_view(S(2));
        assert_eq!(n.state, NowState::Loading);
        assert!(m.volume_shown(S(2)));
        assert_eq!(n.volume, 20);
    }

    fn queued(tracks: u32, track: Option<Track>) -> UiUpdate {
        UiUpdate::NowPlaying(NowPlaying {
            tracks,
            track,
            ..Default::default()
        })
    }

    #[test]
    fn menu_entries_and_subtitles() {
        let mut m = Model::new(Lang::En, "lms");
        let d = m.menu_view();
        assert_eq!(d.title, "Menu");
        assert_eq!(d.clock, "Clock");
        assert_eq!(d.now, "Now playing");
        assert_eq!(d.queue, "Queue");
        assert_eq!(d.browse, "Browse");
        assert_eq!(d.alarms, "Alarms");
        assert_eq!(d.settings, "Settings");
        assert_eq!(d.turn_off, "Turn off");
        assert_eq!(m.menu_queue_sub(S(0)), "");
        assert_eq!(m.menu_alarms_sub(), "No alarm");

        let next = |day| NextAlarm {
            hour: 7,
            minute: 0,
            day,
            source: "Radio Nova".into(),
            built_in: false,
        };
        for (day, text) in [
            (AlarmDay::Tomorrow, "Tomorrow 07:00"),
            (AlarmDay::Today, "Today 07:00"),
            (AlarmDay::Weekday(3), "Thursday 07:00"),
        ] {
            m.apply(&UiUpdate::NextAlarm(Some(next(day))), S(0));
            assert_eq!(m.menu_alarms_sub(), text);
        }

        let song = || Some(track("Massive Attack", Some(S(300))));
        for (tracks, text) in [(0, ""), (1, "1 track"), (2, "2 tracks"), (12, "12 tracks")] {
            m.apply(&queued(tracks, song()), S(0));
            assert_eq!(m.menu_queue_sub(S(0)), text);
        }
        m.apply(&queued(12, None), S(0));
        assert_eq!(m.menu_queue_sub(S(0)), "", "nothing plays");
    }

    #[test]
    fn menu_in_french() {
        let mut m = Model::new(Lang::Fr, "lms");
        let d = m.menu_view();
        assert_eq!(d.clock, "Horloge");
        assert_eq!(d.now, "Lecture en cours");
        assert_eq!(d.queue, "File d’attente");
        assert_eq!(d.browse, "Parcourir");
        assert_eq!(d.alarms, "Réveils");
        assert_eq!(d.settings, "Réglages");
        assert_eq!(m.menu_alarms_sub(), "Aucun réveil");
        assert_eq!(m.menu_now_view(S(0)).1.title, "Rien en lecture");
        m.apply(&queued(3, Some(track("Massive Attack", None))), S(0));
        assert_eq!(m.menu_queue_sub(S(0)), "3 titres");
        let clock = m.menu_clock_view(&wall());
        assert_eq!(clock.time.to_string(), "06:42");
        assert_eq!(clock.date, m.clock_view(&wall(), S(0)).date);
    }

    #[test]
    fn the_menu_tile_of_the_track_in_each_state() {
        let tile = |m: &Model| {
            let (card, now) = m.menu_now_view(S(1));
            (card, now.title.to_string(), now.artist.to_string())
        };
        let state = |card, title: &str| (card, title.to_owned(), String::new());
        let queue = |m: &Model| m.menu_queue_sub(S(1));
        let mut m = Model::new(Lang::En, "lms");
        assert_eq!(tile(&m), state(PlayCard::Nothing, "Nothing playing"));

        m.apply(
            &queued(12, Some(track("Massive Attack", Some(S(300))))),
            S(0),
        );
        let playing = (
            PlayCard::Track,
            "Teardrop".to_owned(),
            "Massive Attack".to_owned(),
        );
        assert_eq!(tile(&m), playing);
        assert!(!m.menu_now_view(S(1)).1.live);
        assert_eq!(queue(&m), "12 tracks");

        // The track is still known: the tile says why it may not be true any more.
        m.apply(&retrying(5), S(0));
        assert_eq!(tile(&m), state(PlayCard::Warn, "Server unreachable"));
        assert_eq!(queue(&m), "");
        m.apply(&UiUpdate::Network(false), S(0));
        assert_eq!(tile(&m), state(PlayCard::Warn, "No network"));
        assert_eq!(queue(&m), "");
        m.apply(&UiUpdate::Network(true), S(0));
        let connected = ConnectionState::Connected {
            version: "9.1.2".into(),
        };
        m.apply(&UiUpdate::Connection(connected), S(0));
        assert_eq!(tile(&m), playing);
        assert_eq!(queue(&m), "12 tracks");

        let radio = Track {
            id: Some(-7),
            ..track("FIP", None)
        };
        m.apply(&queued(1, Some(radio)), S(0));
        assert!(m.menu_now_view(S(1)).1.live, "a stream without an end");
        m.apply(&queued(12, None), S(0));
        assert_eq!(tile(&m), state(PlayCard::Nothing, "Nothing playing"));
        assert!(!m.menu_now_view(S(1)).1.live);
    }

    #[test]
    fn unrelated_updates_change_nothing() {
        let mut m = Model::new(Lang::En, "lms");
        assert!(!m.apply(&UiUpdate::Battery(None), S(0)));
        assert!(m.apply(&UiUpdate::Connection(ConnectionState::Connecting), S(0)));
    }

    fn action(command: Option<UiCommand>) -> (u64, LmsAction) {
        match command {
            Some(UiCommand::Lms(LmsRequest { ticket, action })) => {
                assert_eq!(ticket.lane, Lane::Transport);
                (ticket.seq, action)
            }
            other => panic!("not a transport request: {other:?}"),
        }
    }

    #[test]
    fn transport_keys_ask_lms_from_what_it_last_reported() {
        let mut m = Model::new(Lang::En, "lms");
        assert_eq!(
            action(m.transport(TransportKey::Toggle)),
            (1, LmsAction::Play)
        );
        let song = Some(track("Massive Attack", Some(S(200))));
        m.apply(&playing(PlayMode::Play, 30, song.clone()), S(0));
        assert_eq!(
            action(m.transport(TransportKey::Toggle)),
            (2, LmsAction::Pause)
        );
        assert!(m.now_view(S(0)).playing, "no optimistic state");
        m.apply(&playing(PlayMode::Pause, 30, song.clone()), S(0));
        assert_eq!(
            action(m.transport(TransportKey::Toggle)),
            (3, LmsAction::Play)
        );
        m.apply(&playing(PlayMode::Stop, 30, song), S(0));
        assert_eq!(
            action(m.transport(TransportKey::Toggle)),
            (4, LmsAction::Play)
        );
        assert_eq!(
            action(m.transport(TransportKey::Previous)),
            (5, LmsAction::Previous)
        );
        assert_eq!(
            action(m.transport(TransportKey::Next)),
            (6, LmsAction::Next)
        );
    }

    #[test]
    fn seek_is_a_fraction_of_the_track_kept_on_the_bar() {
        let mut m = Model::new(Lang::En, "lms");
        assert_eq!(
            m.transport(TransportKey::Seek(0.5)),
            None,
            "nothing playing"
        );
        m.apply(&playing(PlayMode::Play, 30, Some(track("A", None))), S(0));
        assert_eq!(
            m.transport(TransportKey::Seek(0.5)),
            None,
            "a radio has no length"
        );
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("A", Some(S(200))))),
            S(0),
        );
        let seek = |m: &mut Model, f: f32| action(m.transport(TransportKey::Seek(f))).1;
        assert_eq!(seek(&mut m, 0.25), LmsAction::Seek(S(50)));
        assert_eq!(seek(&mut m, 1.5), LmsAction::Seek(S(200)));
        assert_eq!(seek(&mut m, -0.5), LmsAction::Seek(S(0)));
        assert_eq!(m.transport(TransportKey::Seek(f32::NAN)), None);
        assert_eq!(m.transport(TransportKey::Seek(f32::INFINITY)), None);
    }

    #[test]
    fn only_the_latest_transport_answer_counts() {
        let mut m = Model::new(Lang::En, "lms");
        let answer = |seq, result| {
            UiUpdate::Answer(LmsAnswer {
                ticket: Ticket {
                    lane: Lane::Transport,
                    seq,
                },
                result,
            })
        };
        m.transport(TransportKey::Next);
        m.transport(TransportKey::Next);
        assert!(!m.apply(&answer(1, Err(LmsFailure::NotConnected)), S(0)));
        assert_eq!(m.transport_failure(), None, "an older answer is stale");
        let other = UiUpdate::Answer(LmsAnswer {
            ticket: Ticket {
                lane: Lane::Queue,
                seq: 2,
            },
            result: Err(LmsFailure::NotConnected),
        });
        m.apply(&other, S(0));
        assert_eq!(m.transport_failure(), None, "another lane's answer");
        m.apply(&answer(2, Err(LmsFailure::Failed("no".into()))), S(0));
        assert_eq!(
            m.transport_failure(),
            Some(&LmsFailure::Failed("no".into()))
        );
        m.apply(&answer(2, Ok(LmsReply::Done)), S(0));
        assert_eq!(m.transport_failure(), None);
        m.transport_refused(S(0));
        assert_eq!(m.transport_failure(), Some(&LmsFailure::Busy));
        m.transport(TransportKey::Previous);
        assert_eq!(
            m.transport_failure(),
            None,
            "a new request clears the last failure"
        );
    }

    #[test]
    fn a_failed_transport_key_shows_the_banner_until_a_success() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&playing(PlayMode::Play, 30, Some(track("A", None))), S(0));
        let answer = |seq, result| {
            UiUpdate::Answer(LmsAnswer {
                ticket: Ticket {
                    lane: Lane::Transport,
                    seq,
                },
                result,
            })
        };
        let banner = |m: &Model| {
            let now = m.now_view(S(0));
            now.error_shown
                .then(|| (now.error_title.to_string(), now.error_sub.to_string()))
        };
        let refused = Some(("Couldn’t do that".to_owned(), String::new()));
        assert_eq!(banner(&m), None);

        m.transport(TransportKey::Next);
        assert!(m.apply(&answer(1, Err(LmsFailure::Failed("no".into()))), S(0)));
        assert_eq!(banner(&m), refused);
        assert!(m.apply(&answer(1, Ok(LmsReply::Done)), S(0)));
        assert_eq!(banner(&m), None);

        m.transport_refused(S(0));
        assert_eq!(banner(&m), refused);
        m.transport_dismissed();
        assert_eq!(banner(&m), None);

        m.transport(TransportKey::Next);
        m.apply(&answer(2, Err(LmsFailure::NotConnected)), S(0));
        let (title, sub) = banner(&m).unwrap();
        assert_eq!(title, "Server unreachable");
        assert!(sub.contains("lms"), "{sub}");
        // The network cut comes first.
        m.apply(&UiUpdate::Network(false), S(0));
        assert_eq!(banner(&m).unwrap().0, "No network");
    }

    #[test]
    fn a_failed_transport_key_gives_the_keys_back_after_its_delay() {
        const MS: Duration = Duration::from_millis(1);
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&playing(PlayMode::Play, 30, Some(track("A", None))), S(0));
        let shown = |m: &Model, at| (m.now_view(at).error_shown, m.transport_hide_at(at));
        assert_eq!(shown(&m, S(0)), (false, None));

        m.transport_refused(S(10));
        assert_eq!(shown(&m, S(14) - MS), (true, Some(S(14))));
        assert_eq!(shown(&m, S(14)), (false, None));

        // The same failure again starts the delay over.
        m.transport(TransportKey::Next);
        let failed = UiUpdate::Answer(LmsAnswer {
            ticket: Ticket {
                lane: Lane::Transport,
                seq: 1,
            },
            result: Err(LmsFailure::Failed("no".into())),
        });
        assert!(m.apply(&failed, S(20)));
        assert!(m.apply(&failed, S(23)));
        assert_eq!(shown(&m, S(24)), (true, Some(S(27))));
        assert_eq!(shown(&m, S(27) - MS), (true, Some(S(27))));
        assert_eq!(shown(&m, S(27)), (false, None));

        // A lost network or server lasts, and does not bring an old failure back.
        m.transport_refused(S(30));
        m.apply(&UiUpdate::Network(false), S(30));
        assert_eq!(shown(&m, S(31)), (true, None));
        assert_eq!(shown(&m, S(60)), (true, None));
        m.apply(&UiUpdate::Network(true), S(60));
        assert_eq!(shown(&m, S(60)), (false, None));
        m.transport_refused(S(70));
        let retrying = ConnectionState::Retrying {
            attempt: 1,
            delay: S(30),
        };
        m.apply(&UiUpdate::Connection(retrying), S(70));
        assert_eq!(shown(&m, S(71)), (true, None));
        assert_eq!(shown(&m, S(80)), (true, None));

        // Without a track there is no banner to hide.
        let mut idle = Model::new(Lang::En, "lms");
        idle.transport_refused(S(0));
        assert_eq!(shown(&idle, S(1)), (false, None));
    }

    #[test]
    fn the_server_back_clears_only_an_unreachable_transport_key() {
        let mut m = Model::new(Lang::En, "lms");
        let connected = UiUpdate::Connection(ConnectionState::Connected {
            version: "9".into(),
        });
        m.transport_refused(S(0));
        m.apply(&connected, S(0));
        assert_eq!(m.transport_failure(), Some(&LmsFailure::Busy));
        m.transport(TransportKey::Next);
        let failed = UiUpdate::Answer(LmsAnswer {
            ticket: Ticket {
                lane: Lane::Transport,
                seq: 1,
            },
            result: Err(LmsFailure::NotConnected),
        });
        m.apply(&failed, S(0));
        assert_eq!(m.transport_failure(), Some(&LmsFailure::NotConnected));
        m.apply(&connected, S(0));
        assert_eq!(m.transport_failure(), None);
    }

    fn alarm(id: &str, h: u64, m: u64, days: &[u8], enabled: bool) -> LmsAlarm {
        LmsAlarm {
            id: id.into(),
            station: None,
            spec: melosik_core::AlarmSpec {
                time: S(h * 3600 + m * 60),
                days: days.to_vec(),
                enabled,
                repeat: true,
                volume: Some(40),
                url: Some(format!("http://radio/{id}")),
                shuffle: None,
                picked: None,
            },
        }
    }

    fn alarms() -> Vec<LmsAlarm> {
        let mut once = alarm("c", 7, 0, &[], true);
        once.spec.repeat = false;
        once.station = Some("Radio Nova".into());
        let mut weekdays = alarm("b", 6, 30, &[1, 2, 3, 4, 5], true);
        weekdays.station = Some("France Inter".into());
        vec![once, alarm("a", 7, 0, &[6, 0], false), weekdays]
    }

    fn connected(lang: Lang) -> Model {
        let mut m = Model::new(lang, "lms.local");
        m.apply(
            &UiUpdate::Connection(ConnectionState::Connected {
                version: "9".into(),
            }),
            S(0),
        );
        m.apply(&UiUpdate::Alarms(alarms()), S(0));
        m
    }

    fn rows(m: &Model) -> Vec<(String, String, bool)> {
        use slint::Model as _;
        m.alarms_view(S(0))
            .rows
            .iter()
            .map(|r| (r.time.to_string(), r.label.to_string(), r.enabled))
            .collect()
    }

    fn row(time: &str, label: &str, enabled: bool) -> (String, String, bool) {
        (time.into(), label.into(), enabled)
    }

    #[test]
    fn the_alarm_list_is_in_time_order_with_days_and_station() {
        let m = connected(Lang::En);
        assert_eq!(
            rows(&m),
            [
                row("06:30", "Mon–Fri · France Inter", true),
                row("07:00", "Sat–Sun", false),
                row("07:00", "Once · Radio Nova", true),
            ]
        );
        let d = m.alarms_view(S(0));
        assert_eq!(d.title, "Alarms");
        assert_eq!(d.add, "Add an alarm");
        assert_eq!(d.empty_title, "No alarm");
        assert_eq!(d.empty_text, "Add one to wake up to");
        assert!(!d.banner);
        let m = connected(Lang::Fr);
        assert_eq!(rows(&m)[0], row("06:30", "Lun–Ven · France Inter", true));
        assert_eq!(rows(&m)[2].1, "Une fois · Radio Nova");
        let d = m.alarms_view(S(0));
        assert_eq!(
            (d.title.as_str(), d.add.as_str(), d.empty_title.as_str()),
            ("Réveils", "Ajouter un réveil", "Aucun réveil")
        );
        assert_eq!(m.alarm_row(3), None);
    }

    #[test]
    fn the_ring_header_names_the_station_of_the_ringing_alarm() {
        let mut m = connected(Lang::En);
        m.apply(&UiUpdate::AlarmRinging(Some(rung("b"))), S(0));
        assert_eq!(m.ringing_view(&wall()).header, "Alarm · France Inter");
        m.apply(&UiUpdate::AlarmRinging(Some(rung("a"))), S(0));
        assert_eq!(m.ringing_view(&wall()).header, "Alarm", "no station");
        m.apply(&UiUpdate::AlarmRinging(Some(rung("gone"))), S(0));
        assert_eq!(m.ringing_view(&wall()).header, "Alarm", "not in the copy");
    }

    #[test]
    fn the_ring_header_follows_the_sound_during_the_ring() {
        let mut m = connected(Lang::En);
        for (sound, header) in [
            (RingSound::Server, "Alarm · France Inter"),
            (
                RingSound::Unreachable,
                "Server unreachable · built-in sound",
            ),
            (RingSound::BuiltIn, "Alarm · Built-in sound"),
            (RingSound::Server, "Alarm · France Inter"),
        ] {
            let ring = Ringing {
                id: "b".into(),
                sound,
            };
            assert!(m.apply(&UiUpdate::AlarmRinging(Some(ring)), S(0)));
            assert_eq!(m.ringing_view(&wall()).header, header);
        }
    }

    fn update(command: Option<UiCommand>) -> (u64, String, melosik_core::AlarmSpec) {
        match command {
            Some(UiCommand::Lms(LmsRequest {
                ticket,
                action: LmsAction::AlarmUpdate { id, spec },
            })) => {
                assert_eq!(ticket.lane, Lane::Alarms);
                (ticket.seq, id, spec)
            }
            other => panic!("not an alarm update: {other:?}"),
        }
    }

    fn turn_on(command: Option<UiCommand>) -> (u64, String, melosik_core::AlarmSpec) {
        match command {
            Some(UiCommand::Lms(LmsRequest {
                ticket,
                action: LmsAction::AlarmTurnOn { id, spec },
            })) => {
                assert_eq!(ticket.lane, Lane::Alarms);
                assert!(spec.enabled);
                (ticket.seq, id, spec)
            }
            other => panic!("not an alarm turned on: {other:?}"),
        }
    }

    fn left_off() -> Result<LmsReply, LmsFailure> {
        Err(LmsFailure::AlarmsLeftOff("refused".into()))
    }

    /// The state each row shows.
    fn shown(m: &Model) -> Vec<bool> {
        rows(m).into_iter().map(|(_, _, on)| on).collect()
    }

    fn banner(m: &Model) -> Option<(String, String)> {
        let d = m.alarms_view(S(0));
        d.banner
            .then(|| (d.banner_title.to_string(), d.banner_sub.to_string()))
    }

    /// The list with every alarm shown off by the player's switch.
    fn switched_off() -> Model {
        let mut m = connected(Lang::En);
        assert!(m.apply(&UiUpdate::AlarmsOn(false), S(0)));
        m
    }

    #[test]
    fn the_player_switch_shows_every_alarm_off_and_the_editor_keeps_the_state_of_each() {
        let mut m = switched_off();
        assert_eq!(shown(&m), [false; 3]);
        assert_eq!(banner(&m), None, "nothing was refused");
        for (index, own) in [(0, true), (1, false)] {
            assert!(m.editor_open(index));
            m.editor_step(Field::Hour, 1);
            let (seq, _, spec) = update(m.editor_ok());
            assert_eq!(spec.enabled, own, "row {index}");
            m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
            assert!(!m.editor_is_open());
        }
        m.apply(&UiUpdate::AlarmsOn(true), S(0));
        assert_eq!(shown(&m), [true, false, true]);
    }

    #[test]
    fn turning_an_alarm_on_brings_the_others_back_once_the_player_switch_is_on() {
        let mut m = switched_off();
        let (seq, id, _) = turn_on(m.alarm_toggle(0));
        assert_eq!(id, "b");
        assert_eq!(shown(&m), [true, false, false]);
        // A reading that crossed the request does not move the switch under the finger.
        m.apply(&UiUpdate::AlarmsOn(false), S(0));
        assert_eq!(shown(&m), [true, false, false]);
        m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
        assert_eq!(shown(&m), [true, false, false], "the others wait for LMS");
        m.apply(&UiUpdate::AlarmsOn(true), S(0));
        assert_eq!(shown(&m), [true, false, true]);
        assert_eq!(banner(&m), None);

        // Switched off elsewhere after the answer: nothing rings, nothing shows on.
        m.apply(&UiUpdate::AlarmsOn(false), S(0));
        assert_eq!(shown(&m), [false; 3]);
    }

    #[test]
    fn an_alarm_left_off_by_the_player_switch_shows_off_and_the_list_says_so() {
        let mut m = switched_off();
        let (seq, ..) = turn_on(m.alarm_toggle(1));
        assert!(m.apply(&alarm_answer(seq, left_off()), S(0)));
        assert_eq!(shown(&m), [false; 3]);
        let said = |title: &str, sub: &str| Some((title.to_owned(), sub.to_owned()));
        let en = said("Alarm saved, but off", "LMS did not turn the alarms on");
        assert_eq!(banner(&m), en);
        // The alarm itself was changed: its read-back does not clear the message.
        let mut read = alarms();
        read[1].spec.enabled = true;
        m.apply(&UiUpdate::Alarms(read.clone()), S(0));
        assert_eq!(shown(&m), [false; 3]);
        assert_eq!(banner(&m), en);
        m.apply(&UiUpdate::Network(false), S(0));
        assert_eq!(banner(&m).map(|b| b.0), Some("No network".into()));
        m.apply(&UiUpdate::Network(true), S(0));
        assert_eq!(banner(&m), en);
        m.apply(&UiUpdate::AlarmsOn(true), S(0));
        assert_eq!(banner(&m), None);
        assert_eq!(shown(&m), [true; 3]);

        let mut m = connected(Lang::Fr);
        m.apply(&UiUpdate::AlarmsOn(false), S(0));
        m.apply(&alarm_answer(1, left_off()), S(0));
        assert_eq!(
            banner(&m),
            said(
                "Réveil enregistré, mais éteint",
                "LMS n'a pas réactivé les réveils"
            )
        );
    }

    #[test]
    fn no_banner_says_off_over_alarms_the_player_switch_lets_ring() {
        let mut m = connected(Lang::En);
        let (seq, ..) = turn_on(m.alarm_toggle(1));
        m.apply(&alarm_answer(seq, left_off()), S(0));
        let mut taken = alarms();
        taken[1].spec.enabled = true;
        m.apply(&UiUpdate::Alarms(taken), S(0));
        assert_eq!(shown(&m), [true; 3]);
        assert_eq!(banner(&m), None);

        // The copy was behind: the switch was off in LMS.
        m.apply(&UiUpdate::AlarmsOn(false), S(0));
        assert_eq!(shown(&m), [false; 3]);
        assert!(banner(&m).is_some());
    }

    #[test]
    fn a_switch_off_long_after_a_refusal_is_not_blamed_on_it() {
        for (read, said) in [(60, true), (61, false)] {
            let mut m = connected(Lang::En);
            let (seq, ..) = turn_on(m.alarm_toggle(1));
            m.apply(&alarm_answer(seq, left_off()), S(0));
            m.apply(&UiUpdate::AlarmsOn(false), S(read));
            assert_eq!(banner(&m).is_some(), said, "read back after {read} s");
            // Once said, it does not depend on when the same switch is read again.
            m.apply(&UiUpdate::AlarmsOn(false), S(3600));
            assert_eq!(banner(&m).is_some(), said, "read back after {read} s");
        }
    }

    /// The switch then goes off in LMS before the screen saw it on.
    #[test]
    fn the_banner_ends_with_the_next_alarm_turned_on() {
        let mut m = switched_off();
        turn_on(m.alarm_toggle(0));
        let (seq, ..) = turn_on(m.alarm_toggle(1));
        m.apply(&alarm_answer(seq - 1, left_off()), S(0));
        assert!(banner(&m).is_some());
        m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
        m.apply(&UiUpdate::AlarmsOn(false), S(0));
        assert_eq!(banner(&m), None);

        let mut m = switched_off();
        turn_on(m.alarm_toggle(0));
        m.editor_new();
        let Some(UiCommand::Lms(LmsRequest { ticket, .. })) = m.editor_ok() else {
            panic!("no addition");
        };
        m.apply(&alarm_answer(ticket.seq - 1, left_off()), S(0));
        assert!(banner(&m).is_some());
        m.apply(&alarm_answer(ticket.seq, Ok(LmsReply::Done)), S(0));
        assert_eq!(banner(&m), None);
    }

    /// The local alarm posts what LMS took, then what it reads: the last one may be all the
    /// screen sees, equal to what it had before the tap.
    #[test]
    fn an_alarm_turned_on_here_then_off_elsewhere_shows_off() {
        for seen_on in [true, false] {
            let mut m = switched_off();
            let (seq, ..) = turn_on(m.alarm_toggle(0));
            m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
            if seen_on {
                m.apply(&UiUpdate::AlarmsOn(true), S(0));
            }
            m.apply(&UiUpdate::AlarmsOn(false), S(0));
            assert_eq!(shown(&m), [false; 3], "by the switch, seen on: {seen_on}");

            let mut m = connected(Lang::En);
            let (seq, ..) = turn_on(m.alarm_toggle(1));
            m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
            if seen_on {
                let mut taken = alarms();
                taken[1].spec.enabled = true;
                m.apply(&UiUpdate::Alarms(taken), S(0));
            }
            m.apply(&UiUpdate::Alarms(alarms()), S(0));
            assert_eq!(shown(&m), [true, false, true], "by itself: {seen_on}");
        }
    }

    /// A second OK would add the alarm twice.
    #[test]
    fn an_alarm_added_but_left_off_closes_the_editor() {
        let mut m = switched_off();
        m.editor_new();
        let Some(UiCommand::Lms(LmsRequest {
            ticket,
            action: LmsAction::AlarmAdd(spec),
        })) = m.editor_ok()
        else {
            panic!("no addition");
        };
        assert!(spec.enabled);
        m.apply(&alarm_answer(ticket.seq, left_off()), S(0));
        assert!(!m.editor_is_open());
        assert!(banner(&m).is_some());
        m.editor_new();
        m.editor_close();
        assert_eq!(banner(&m), None, "read before the next change");
    }

    /// The list reads the same after the failure, so that no read-back moves the row.
    #[test]
    fn an_alarm_not_turned_on_shows_off_even_when_a_later_request_passes() {
        let mut m = switched_off();
        let (refused, ..) = turn_on(m.alarm_toggle(1));
        let (seq, ..) = turn_on(m.alarm_toggle(0));
        assert_eq!(shown(&m), [true, true, false]);
        m.apply(
            &alarm_answer(refused, Err(LmsFailure::Failed("no".into()))),
            S(0),
        );
        assert_eq!(shown(&m), [true, false, false]);
        m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
        m.apply(&UiUpdate::AlarmsOn(true), S(0));
        assert_eq!(shown(&m), [true, false, true]);
    }

    #[test]
    fn a_later_request_does_not_hide_that_the_alarms_stay_off() {
        let mut m = switched_off();
        turn_on(m.alarm_toggle(0));
        let (seq, ..) = turn_on(m.alarm_toggle(1));
        m.apply(&alarm_answer(seq - 1, left_off()), S(0));
        assert_eq!(shown(&m), [false; 3]);
        assert!(banner(&m).is_some());
        let (_, id, _) = turn_on(m.alarm_toggle(0));
        assert_eq!(id, "b", "tapping the switch again is the retry");
        assert_eq!(banner(&m), None);
    }

    fn alarm_answer(seq: u64, result: Result<LmsReply, LmsFailure>) -> UiUpdate {
        UiUpdate::Answer(LmsAnswer {
            ticket: Ticket {
                lane: Lane::Alarms,
                seq,
            },
            result,
        })
    }

    /// Sent back, the volume read would become the alarm's own.
    #[test]
    fn the_switch_sends_the_spec_with_only_enabled_flipped_and_moves_at_once() {
        let mut m = connected(Lang::En);
        let (seq, id, spec) = turn_on(m.alarm_toggle(1));
        assert_eq!((seq, id.as_str()), (1, "a"));
        let mut expected = alarms()[1].spec.clone();
        expected.enabled = true;
        expected.volume = None;
        assert_eq!(spec, expected, "url, days and time unchanged");
        assert!(rows(&m)[1].2, "moves before the answer");
        assert!(m.alarm_row(1).is_some_and(|r| r.enabled));
        // A sync that crossed the request still shows the switch where the user put it.
        assert!(m.apply(&UiUpdate::Alarms(alarms()), S(0)));
        assert!(rows(&m)[1].2);
        assert!(m.apply(&alarm_answer(1, Ok(LmsReply::Done)), S(0)));
        assert!(rows(&m)[1].2, "kept until the read-back");
        // The read-back shows the row as LMS has it, whatever the screen showed.
        m.apply(&UiUpdate::Alarms(alarms()), S(0));
        assert!(!rows(&m)[1].2);
        let mut on = alarms();
        on[1].spec.enabled = true;
        m.apply(&UiUpdate::Alarms(on), S(0));
        assert!(rows(&m)[1].2);
    }

    #[test]
    fn a_refused_switch_comes_back() {
        let mut m = connected(Lang::En);
        update(m.alarm_toggle(0));
        let (seq, ..) = turn_on(m.alarm_toggle(0));
        assert_eq!(seq, 2, "the second tap flips what the screen shows");
        update(m.alarm_toggle(0));
        assert!(!rows(&m)[0].2);
        m.apply(&alarm_answer(2, Err(LmsFailure::NotConnected)), S(0));
        assert!(!rows(&m)[0].2, "an older answer is stale");
        m.apply(&alarm_answer(3, Err(LmsFailure::Failed("no".into()))), S(0));
        assert!(rows(&m)[0].2, "back to the local copy");
        update(m.alarm_toggle(2));
        assert!(!rows(&m)[2].2);
        m.alarm_refused();
        assert!(rows(&m)[2].2, "the queue was full");
        m.apply(&UiUpdate::Alarms(alarms()), S(0));
        assert!(rows(&m)[2].2);
    }

    #[test]
    fn no_switch_moves_without_the_server() {
        let mut m = connected(Lang::En);
        assert_eq!(m.alarm_toggle(3), None, "no such row");
        m.apply(&UiUpdate::Network(false), S(0));
        assert_eq!(m.alarm_toggle(0), None);
        let d = m.alarms_view(S(0));
        assert!(d.banner);
        assert_eq!(
            (d.banner_title.as_str(), d.banner_sub.as_str()),
            ("No network", "Wi-Fi lost · the list stays displayed")
        );
        m.apply(&UiUpdate::Network(true), S(0));
        m.apply(
            &UiUpdate::Connection(ConnectionState::Retrying {
                attempt: 1,
                delay: S(5),
            }),
            S(10),
        );
        assert_eq!(m.alarm_toggle(0), None);
        let d = m.alarms_view(S(12));
        assert_eq!(
            (d.banner_title.as_str(), d.banner_sub.as_str()),
            ("Server unreachable", "lms.local · retrying in 3 s")
        );
        m.apply(&UiUpdate::Connection(ConnectionState::Connecting), S(20));
        assert_eq!(m.alarm_toggle(0), None);
        assert!(!m.alarms_view(S(20)).banner);
        assert_eq!(
            rows(&m),
            rows(&connected(Lang::En)),
            "nothing moved on screen"
        );
    }

    /// Joined to another server than the one of [`alarms`], whose list is still on screen.
    fn moved() -> Model {
        let mut m = connected(Lang::En);
        for update in [
            UiUpdate::ServerChanged,
            UiUpdate::Connection(ConnectionState::Connecting),
            UiUpdate::AlarmsOf(AlarmsOwner::Unread),
            UiUpdate::Connection(ConnectionState::Connected {
                version: "9".into(),
            }),
        ] {
            m.apply(&update, S(0));
        }
        m
    }

    #[test]
    fn the_alarms_of_the_old_server_are_not_changed_on_the_new_one() {
        let mut m = moved();
        assert_eq!(rows(&m), rows(&connected(Lang::En)), "they still ring");
        // The local alarm posts its copy again, one that rang once gone from it.
        m.apply(&UiUpdate::Alarms(alarms()), S(0));
        m.apply(&UiUpdate::Alarms(alarms()[..2].to_vec()), S(0));
        m.apply(&UiUpdate::Alarms(alarms()), S(0));
        assert_eq!(m.alarm_toggle(0), None);
        assert!(m.editor_open(0));
        assert!(!m.editor_view(S(0)).ok_enabled);
        assert_eq!(m.editor_ok(), None);
        m.editor_new();
        assert_eq!(m.editor_ok(), None);
        m.editor_close();
        m.row_moved(0, -1.0, 0.0);
        m.row_released();
        m.delete_ask(0);
        assert!(m.delete_is_asked());
        assert_eq!(m.delete_confirm(), None);
    }

    const JOINED: UiUpdate = UiUpdate::AlarmsOf(AlarmsOwner::Joined);

    #[test]
    fn the_alarms_change_again_once_those_of_the_new_server_are_shown() {
        let mut m = moved();
        m.apply(&UiUpdate::Alarms(vec![alarm("z", 8, 0, &[1], true)]), S(0));
        assert_eq!(m.alarm_toggle(0), None, "nothing says whose they are");
        m.apply(&JOINED, S(0));
        assert!(m.alarm_toggle(0).is_some());

        // The same list on both: it is not posted again.
        let mut m = moved();
        m.apply(&JOINED, S(0));
        assert!(m.alarm_toggle(0).is_some());
    }

    #[test]
    fn an_empty_list_of_the_new_server_takes_a_new_alarm() {
        let mut m = moved();
        m.apply(&UiUpdate::Alarms(Vec::new()), S(0));
        m.editor_new();
        assert_eq!(m.editor_ok(), None);
        m.apply(&JOINED, S(0));
        assert!(m.editor_view(S(0)).open, "a new alarm belongs to no list");
        assert!(m.editor_ok().is_some());
    }

    /// Joined to a server found while Salon, whose alarms are shown, is away.
    fn without_salon(lang: Lang) -> Model {
        let mut m = connected(lang);
        m.apply(
            &UiUpdate::AlarmsOf(AlarmsOwner::Absent("Salon".into())),
            S(0),
        );
        m
    }

    #[test]
    fn the_alarms_of_an_absent_server_say_who_is_missing() {
        for (lang, title, sub, choose, why) in [
            (
                Lang::En,
                "Salon cannot be found",
                "Its alarms ring with the built-in sound.",
                "Choose a server",
                "Cannot be edited without Salon",
            ),
            (
                Lang::Fr,
                "Salon est introuvable",
                "Ses réveils sonnent avec le son intégré.",
                "Choisir un serveur",
                "Modification impossible sans Salon",
            ),
        ] {
            let mut m = without_salon(lang);
            let d = m.alarms_view(S(0));
            assert!(d.absent && !d.banner);
            assert_eq!(
                (
                    d.banner_title.as_str(),
                    d.banner_sub.as_str(),
                    d.choose.as_str()
                ),
                (title, sub, choose)
            );
            assert_eq!(rows(&m), rows(&connected(lang)), "they are still shown");
            assert_eq!(d.notice, "");
            m.alarm_locked(S(10));
            assert_eq!(m.alarms_view(S(10)).notice, why);
            assert_eq!(m.alarms_view(S(12) - Duration::from_millis(1)).notice, why);
            assert_eq!(m.alarms_view(S(12)).notice, "");
        }
    }

    #[test]
    fn the_reason_does_not_outlast_the_page_nor_the_absence() {
        let mut m = without_salon(Lang::En);
        m.alarm_locked(S(10));
        m.alarm_locked_dismissed();
        assert_eq!(m.alarms_view(S(10)).notice, "");

        let absent = UiUpdate::AlarmsOf(AlarmsOwner::Absent("Salon".into()));
        m.alarm_locked(S(10));
        m.apply(&JOINED, S(10));
        assert!(!m.alarms_view(S(10)).absent);
        m.apply(&absent, S(10));
        assert_eq!(m.alarms_view(S(10)).notice, "");

        // Nothing is refused while the alarms can be changed.
        let mut m = connected(Lang::En);
        m.alarm_locked(S(10));
        m.apply(&absent, S(10));
        assert_eq!(m.alarms_view(S(10)).notice, "");
    }

    #[test]
    fn the_clock_card_says_when_the_next_alarm_rings_on_the_built_in_sound() {
        for (lang, label) in [
            (Lang::En, "Tomorrow · Built-in"),
            (Lang::Fr, "Demain · Son intégré"),
        ] {
            let mut m = without_salon(lang);
            m.apply(
                &UiUpdate::NextAlarm(Some(NextAlarm {
                    hour: 7,
                    minute: 0,
                    day: AlarmDay::Tomorrow,
                    source: "Radio Nova".into(),
                    built_in: true,
                })),
                S(0),
            );
            assert_eq!(m.clock_view(&wall(), S(0)).alarm_label, label);
        }
    }

    #[test]
    fn a_lost_network_takes_the_clock_banner_and_the_card_keeps_the_built_in_sound() {
        let mut m = without_salon(Lang::En);
        m.apply(
            &UiUpdate::NextAlarm(Some(NextAlarm {
                hour: 7,
                minute: 0,
                day: AlarmDay::Tomorrow,
                source: "Radio Nova".into(),
                built_in: true,
            })),
            S(0),
        );
        m.apply(&UiUpdate::Network(false), S(0));
        let c = m.clock_view(&wall(), S(0));
        assert!(c.banner);
        assert_eq!(c.banner_title, "No network");
        assert_eq!(c.alarm_label, "Tomorrow · Built-in");
    }

    #[test]
    fn an_absent_server_is_said_before_an_alarm_left_off() {
        let mut m = switched_off();
        let (seq, ..) = turn_on(m.alarm_toggle(1));
        m.apply(&alarm_answer(seq, left_off()), S(0));
        assert!(banner(&m).is_some());
        m.apply(
            &UiUpdate::AlarmsOf(AlarmsOwner::Absent("Salon".into())),
            S(0),
        );
        let d = m.alarms_view(S(0));
        assert!(d.absent && !d.banner);
        assert_eq!(d.banner_title, "Salon cannot be found");
    }

    #[test]
    fn the_alarms_of_an_absent_server_take_no_change() {
        let mut m = without_salon(Lang::En);
        assert_eq!(m.alarm_toggle(0), None);
        assert!(!m.editor_open(0));
        m.editor_new();
        assert!(!m.editor_view(S(0)).open);
        m.row_moved(0, -1.0, 0.0);
        m.row_released();
        m.delete_ask(0);
        assert!(!m.delete_is_asked());
        assert_eq!(m.swipe_view(), Default::default());
    }

    #[test]
    fn what_was_opened_on_an_alarm_closes_when_its_server_is_missing() {
        let absent = UiUpdate::AlarmsOf(AlarmsOwner::Absent("Salon".into()));
        let mut m = connected(Lang::En);
        assert!(m.editor_open(0));
        m.apply(&absent, S(0));
        assert!(!m.editor_view(S(0)).open);

        let mut m = connected(Lang::En);
        m.row_moved(0, -1.0, 0.0);
        m.row_released();
        m.delete_ask(0);
        assert!(m.delete_is_asked());
        m.apply(&absent, S(0));
        assert!(!m.delete_is_asked());
    }

    /// With no server at all, or no network, the page says that instead.
    #[test]
    fn an_absent_server_is_named_only_when_another_is_joined() {
        let mut m = without_salon(Lang::En);
        m.apply(&UiUpdate::Network(false), S(0));
        let d = m.alarms_view(S(0));
        assert!(d.banner && !d.absent);
        assert!(m.editor_open(0), "read, as with no network");
        m.apply(&UiUpdate::Network(true), S(0));
        assert!(m.alarms_view(S(0)).absent);
        assert!(!m.editor_view(S(0)).open);
        m.apply(&UiUpdate::Connection(ConnectionState::Connecting), S(0));
        assert!(!m.alarms_view(S(0)).absent);
    }

    #[test]
    fn what_was_opened_on_an_alarm_of_the_old_server_closes_with_its_list() {
        let theirs = UiUpdate::Alarms(vec![alarm("z", 8, 0, &[1], true)]);
        let mut m = moved();
        assert!(m.editor_open(0));
        m.apply(&theirs, S(0));
        m.apply(&JOINED, S(0));
        assert!(!m.editor_view(S(0)).open);

        let mut m = moved();
        m.row_moved(0, -1.0, 0.0);
        m.row_released();
        m.delete_ask(0);
        assert!(m.delete_is_asked());
        m.apply(&theirs, S(0));
        m.apply(&JOINED, S(0));
        assert!(!m.delete_is_asked());

        let mut m = moved();
        m.editor_new();
        m.apply(&theirs, S(0));
        m.apply(&JOINED, S(0));
        assert!(m.editor_view(S(0)).open, "a new alarm is for any server");
    }

    #[test]
    fn an_empty_alarm_list_does_not_say_it_stays_displayed() {
        for (lang, sub) in [(Lang::En, "Wi-Fi lost"), (Lang::Fr, "Wi-Fi perdu")] {
            let mut m = Model::new(lang, "lms");
            m.apply(&UiUpdate::Network(false), S(0));
            let d = m.alarms_view(S(0));
            assert!(d.banner);
            assert_eq!(d.banner_sub, sub);
        }
    }

    fn days_shown(m: &Model) -> Vec<(String, bool)> {
        use slint::Model as _;
        m.editor_view(S(0))
            .days
            .iter()
            .map(|d| (d.name.to_string(), d.on))
            .collect()
    }

    #[test]
    fn the_source_row_and_the_list_name_what_the_alarm_plays() {
        for (lang, source, built_in, current) in [
            (Lang::En, "Source", "Built-in sound", "Current playlist"),
            (Lang::Fr, "Source", "Son intégré", "Playlist en cours"),
        ] {
            let mut m = connected(lang);
            assert!(!m.editor_can_pick(), "closed");
            assert!(!m.editor_source(Some("u".into()), None), "closed");
            m.editor_open(0);
            let v = m.editor_view(S(0));
            assert_eq!(
                (v.source.as_str(), v.source_sub.as_str()),
                (source, "France Inter")
            );
            assert!(m.editor_can_pick());
            assert!(m.editor_source(Some(BUILT_IN_SOUND.into()), None));
            assert_eq!(m.editor_url(), Some(BUILT_IN_SOUND));
            assert_eq!(m.editor_view(S(0)).source_sub, built_in);
            assert!(m.editor_source(Some("http://unknown".into()), None));
            assert_eq!(m.editor_view(S(0)).source_sub, "http://unknown");
            assert_eq!(m.editor_source_name(), Some("http://unknown"));
            assert!(m.editor_source(None, None));
            assert_eq!(m.editor_url(), None);
            assert_eq!(m.editor_view(S(0)).source_sub, current);
            assert!(m.editor_source(Some("u".into()), Some("Kind of Blue".into())));
            assert_eq!(m.editor_view(S(0)).source_sub, "Kind of Blue");
            assert!(m.editor_ok().is_some());
            assert!(!m.editor_can_pick(), "waits for the answer");
            assert!(
                !m.editor_source(Some("v".into()), None),
                "waits for the answer"
            );
            assert_eq!(m.editor_url(), Some("u"));
            m.editor_close();
            m.editor_new();
            assert_eq!(m.editor_view(S(0)).source_sub, current);

            let mut own = alarm("s", 7, 0, &[1], true);
            own.spec.url = Some(BUILT_IN_SOUND.into());
            let row = m.row(&own);
            assert!(row.label.contains(built_in), "{}", row.label);
            // Neither the current playlist nor a source without a name has one here.
            own.spec.url = Some("http://unknown".into());
            let unknown = m.row(&own).label;
            own.spec.url = None;
            assert_eq!(m.row(&own).label, unknown);
        }
    }

    #[test]
    fn the_editor_opens_on_the_row_and_sends_only_time_and_days() {
        let mut m = connected(Lang::En);
        assert!(!m.editor_view(S(0)).open);
        assert!(!m.editor_step(Field::Hour, 1), "closed");
        assert!(!m.editor_open(3), "no such row");
        assert!(m.editor_open(0));
        let v = m.editor_view(S(0));
        assert!(v.open && v.ok_enabled && !v.banner);
        assert_eq!(
            (v.title.as_str(), v.ok.as_str(), &*v.time.to_string()),
            ("Alarm", "OK", "06:30")
        );
        assert_eq!(
            (v.days_label.as_str(), v.volume.as_str()),
            ("Days", "Volume")
        );
        assert_eq!(v.volume_sub, "40%");
        let on: Vec<bool> = days_shown(&m).into_iter().map(|(_, on)| on).collect();
        assert_eq!(on, [true, true, true, true, true, false, false]);
        assert_eq!(days_shown(&m)[0].0, "Mon");
        assert!(m.editor_step(Field::Hour, 1));
        assert!(m.editor_step(Field::Minute, -31));
        m.editor_day(0);
        m.editor_day(5);
        m.editor_day(9);
        let v = m.editor_view(S(0));
        assert_eq!(v.time.to_string(), "07:59", "no carry");
        let (seq, id, spec) = update(m.editor_ok());
        assert_eq!((seq, id.as_str()), (1, "b"));
        let mut expected = alarms()[2].spec.clone();
        expected.time = S(7 * 3600 + 59 * 60);
        expected.days = vec![2, 3, 4, 5, 6];
        expected.volume = None;
        assert_eq!(spec, expected, "url, repeat and enabled unchanged");
        assert!(!m.editor_view(S(0)).ok_enabled, "saving");
        assert_eq!(m.editor_ok(), None, "one request at a time");
        assert!(m.apply(&alarm_answer(1, Ok(LmsReply::Done)), S(0)));
        assert!(!m.editor_is_open(), "closes on the answer");
    }

    /// What was sent is what the screen shows until the answer.
    #[test]
    fn the_editor_ignores_edits_while_saving() {
        let mut m = connected(Lang::En);
        m.editor_open(0);
        let (seq, _, _) = update(m.editor_ok());
        assert!(!m.editor_step(Field::Hour, 1));
        m.editor_day(5);
        let v = m.editor_view(S(0));
        assert!(!v.editable, "keys and days dimmed");
        assert_eq!(v.time.to_string(), "06:30");
        let on: Vec<bool> = days_shown(&m).into_iter().map(|(_, on)| on).collect();
        assert_eq!(on, [true, true, true, true, true, false, false]);
        m.apply(&alarm_answer(seq, Err(LmsFailure::Expired)), S(0));
        assert!(m.editor_view(S(0)).editable);
        assert!(
            m.editor_step(Field::Hour, 1),
            "editable again after a failure"
        );
        m.editor_day(5);
        assert!(days_shown(&m)[5].1);
    }

    #[test]
    fn each_editor_opened_has_its_own_generation() {
        let mut m = connected(Lang::En);
        assert_eq!(m.editor_generation(), None);
        m.editor_open(0);
        let first = m.editor_generation();
        assert!(first.is_some());
        m.editor_step(Field::Hour, 1);
        assert_eq!(m.editor_generation(), first, "an edit keeps the editor");
        m.editor_close();
        assert_eq!(m.editor_generation(), None);
        m.editor_new();
        assert!(m.editor_generation().is_some_and(|g| Some(g) != first));
    }

    #[test]
    fn the_editor_keeps_a_switch_not_read_back_yet() {
        let mut m = connected(Lang::En);
        turn_on(m.alarm_toggle(1));
        m.apply(&alarm_answer(1, Ok(LmsReply::Done)), S(0));
        assert!(m.editor_open(1));
        let (_, id, spec) = update(m.editor_ok());
        assert_eq!(id, "a");
        assert!(spec.enabled, "the switch the user moved");
    }

    #[test]
    fn a_list_older_than_a_switch_does_not_undo_it_in_the_editor() {
        let mut m = connected(Lang::En);
        let (seq, ..) = turn_on(m.alarm_toggle(1));
        assert!(m.editor_open(1));
        m.apply(&UiUpdate::Alarms(alarms()), S(0));
        let (saved, _, spec) = update(m.editor_ok());
        assert!(spec.enabled, "LMS had not answered the switch");
        m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
        m.apply(&UiUpdate::Alarms(alarms()), S(0));
        m.apply(&alarm_answer(saved, Err(LmsFailure::Expired)), S(0));
        let (saved, _, spec) = update(m.editor_ok());
        assert!(spec.enabled, "the list may still be older");
        m.apply(&alarm_answer(saved, Err(LmsFailure::Expired)), S(0));
        let (saved, _, spec) = update(m.editor_ok());
        assert!(spec.enabled, "no list read since");

        m.apply(&alarm_answer(saved, Err(LmsFailure::Expired)), S(0));
        m.apply(&UiUpdate::Alarms(alarms()), S(0));
        let (_, _, spec) = update(m.editor_ok());
        assert!(!spec.enabled, "turned off elsewhere");
    }

    #[test]
    fn a_switch_taken_but_not_read_back_stays_in_the_editor() {
        let mut m = connected(Lang::En);
        let (seq, ..) = turn_on(m.alarm_toggle(1));
        m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
        assert!(m.editor_open(1));
        m.apply(&UiUpdate::AlarmDefaultVolume(Some(60)), S(0));
        let (_, _, spec) = update(m.editor_ok());
        assert!(spec.enabled);
    }

    #[test]
    fn a_new_default_does_not_take_back_a_list_older_than_a_switch() {
        let told = UiUpdate::AlarmDefaultVolume(Some(60));
        let answered = UiUpdate::Answer(LmsAnswer {
            ticket: Ticket {
                lane: Lane::AlarmDefault,
                seq: 1,
            },
            result: Ok(LmsReply::Done),
        });
        let sent_on = |default: &UiUpdate, while_saving: bool| {
            let mut m = connected(Lang::En);
            let (seq, ..) = turn_on(m.alarm_toggle(1));
            m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
            assert!(m.editor_open(1));
            let (seq, ..) = update(m.editor_ok());
            m.apply(&alarm_answer(seq, Err(LmsFailure::Expired)), S(0));
            if while_saving {
                let (seq, ..) = update(m.editor_ok());
                m.apply(default, S(0));
                m.apply(&alarm_answer(seq, Err(LmsFailure::Expired)), S(0));
            } else {
                m.apply(default, S(0));
            }
            update(m.editor_ok()).2.enabled
        };
        assert_eq!(
            [&told, &answered].map(|d| [false, true].map(|saving| sent_on(d, saving))),
            [[true; 2]; 2]
        );
    }

    #[test]
    fn what_is_told_while_saving_is_taken_after_the_failure() {
        let default = |v| UiUpdate::AlarmDefaultVolume(Some(v));
        let follows = |m: &Model, v| m.editor.as_ref().is_some_and(|e| e.follows(Some(v)));
        let mut read = alarms();
        read[2].spec.volume = Some(60);
        let mut m = connected(Lang::En);
        m.apply(&default(50), S(0));
        m.apply(&UiUpdate::Alarms(read.clone()), S(0));
        assert!(m.editor_open(0));
        assert!(!follows(&m, 61));
        let (saved, ..) = update(m.editor_ok());
        m.apply(&default(60), S(0));
        m.apply(&alarm_answer(saved, Err(LmsFailure::Expired)), S(0));
        assert!(follows(&m, 61), "the default, whatever it becomes");

        let (saved, ..) = update(m.editor_ok());
        read[2].spec.time = S(9 * 3600);
        m.apply(&UiUpdate::Alarms(read), S(0));
        m.apply(&default(70), S(0));
        m.apply(&alarm_answer(saved, Err(LmsFailure::Expired)), S(0));
        assert_eq!(
            m.editor_view(S(0)).time.to_string(),
            "09:00",
            "the list, then a default"
        );
    }

    #[test]
    fn the_editor_shows_a_time_changed_elsewhere_except_while_saving() {
        let time = |m: &Model| {
            let time = m.editor_view(S(0)).time;
            format!("{}:{:02}", time.hour, time.minute)
        };
        let list = |hour: u64| {
            let mut list = alarms();
            list[2].spec.time = S(hour * 3600);
            UiUpdate::Alarms(list)
        };
        let mut m = connected(Lang::En);
        assert!(m.editor_open(0));
        assert_eq!(time(&m), "06:30");
        assert!(m.apply(&list(8), S(0)));
        assert_eq!(time(&m), "08:00");
        let (seq, ..) = update(m.editor_ok());
        m.apply(&list(9), S(0));
        assert_eq!(time(&m), "08:00", "what was sent");
        m.apply(&alarm_answer(seq, Err(LmsFailure::NotConnected)), S(0));
        assert_eq!(time(&m), "09:00");
        update(m.editor_ok());
        m.apply(&list(10), S(0));
        m.editor_refused();
        assert_eq!(time(&m), "10:00");
        assert!(m.editor_step(Field::Minute, 1));
        m.apply(&list(11), S(0));
        assert_eq!(time(&m), "10:01", "set here");
    }

    #[test]
    fn a_new_alarm_is_added_at_seven_on_weekdays() {
        let mut m = connected(Lang::Fr);
        m.editor_new();
        let v = m.editor_view(S(0));
        assert_eq!(v.time.to_string(), "07:00");
        assert_eq!(
            (v.title.as_str(), v.days_label.as_str()),
            ("Réveil", "Jours")
        );
        assert_eq!(days_shown(&m)[6], ("Dim".to_owned(), false));
        match m.editor_ok() {
            Some(UiCommand::Lms(LmsRequest {
                ticket,
                action: LmsAction::AlarmAdd(spec),
            })) => {
                assert_eq!(ticket.lane, Lane::Alarms);
                assert_eq!(spec.time, S(7 * 3600));
                assert_eq!(spec.days, [1, 2, 3, 4, 5]);
                assert!(spec.enabled && spec.repeat);
            }
            other => panic!("not an alarm add: {other:?}"),
        }
    }

    #[test]
    fn ok_without_a_day_or_the_server_sends_nothing() {
        let mut m = connected(Lang::En);
        assert_eq!(m.editor_ok(), None, "closed");
        m.editor_new();
        for day in 0..5 {
            m.editor_day(day);
        }
        assert!(!m.editor_view(S(0)).ok_enabled);
        assert_eq!(m.editor_ok(), None, "no day");
        m.editor_day(6);
        m.apply(&UiUpdate::Network(false), S(0));
        assert_eq!(m.editor_ok(), None, "no network");
        let v = m.editor_view(S(0));
        assert!(v.banner && !v.ok_enabled);
        assert_eq!(v.banner_title, "No network");
        m.apply(&UiUpdate::Network(true), S(0));
        m.apply(
            &UiUpdate::Connection(ConnectionState::Retrying {
                attempt: 1,
                delay: S(5),
            }),
            S(10),
        );
        assert_eq!(m.editor_ok(), None, "no server");
        let v = m.editor_view(S(12));
        assert_eq!(
            (v.banner_title.as_str(), v.banner_sub.as_str()),
            ("Server unreachable", "lms.local · retrying in 3 s")
        );
        assert!(m.editor_is_open(), "the edit is kept");
        m.editor_close();
        assert!(!m.editor_is_open());
    }

    /// A reachable server that refuses the save is not reported as unreachable, and its own
    /// text is not shown.
    #[test]
    fn a_refused_save_says_the_alarm_was_not_saved() {
        let failures = [
            LmsFailure::Failed("Invalid time".into()),
            LmsFailure::Expired,
        ];
        for (lang, title) in [
            (Lang::En, "Couldn't save the alarm"),
            (Lang::Fr, "Impossible d'enregistrer le réveil"),
        ] {
            for failure in failures.clone() {
                let mut m = connected(lang);
                m.editor_open(0);
                let (seq, _, _) = update(m.editor_ok());
                m.apply(&alarm_answer(seq, Err(failure)), S(0));
                assert!(m.editor_is_open());
                let v = m.editor_view(S(0));
                assert_eq!(
                    (v.banner, v.banner_title.as_str(), v.banner_sub.as_str()),
                    (true, title, "")
                );
            }
        }
    }

    #[test]
    fn a_failed_save_keeps_the_editor_with_a_banner() {
        let mut m = connected(Lang::En);
        m.editor_open(0);
        update(m.editor_ok());
        m.apply(&alarm_answer(1, Err(LmsFailure::NotConnected)), S(0));
        assert!(m.editor_is_open());
        let v = m.editor_view(S(0));
        assert!(v.banner && v.ok_enabled);
        assert_eq!(
            (v.banner_title.as_str(), v.banner_sub.as_str()),
            ("Server unreachable", "lms.local")
        );
        let (seq, _, _) = update(m.editor_ok());
        assert!(!m.editor_view(S(0)).banner, "tried again");
        m.editor_refused();
        let v = m.editor_view(S(0));
        assert_eq!(
            (v.banner, v.banner_title.as_str(), v.banner_sub.as_str()),
            (true, "Couldn't save the alarm", ""),
            "the queue was full"
        );
        m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
        assert!(m.editor_is_open(), "no request in flight");
        // A switch answered while the editor is open does not close it.
        m.editor_close();
        update(m.alarm_toggle(0));
        m.editor_open(0);
        m.apply(&alarm_answer(seq + 1, Ok(LmsReply::Done)), S(0));
        assert!(m.editor_is_open());
    }

    /// The deletion of the replaced alarm failed: the copy the answer names serves the next OK.
    #[test]
    fn a_copy_left_on_the_server_is_used_by_the_next_ok() {
        fn replace(command: Option<UiCommand>) -> (u64, Option<String>, Option<u8>) {
            match command {
                Some(UiCommand::Lms(LmsRequest {
                    ticket,
                    action: LmsAction::AlarmReplace { copy, spec, .. },
                })) => (ticket.seq, copy, spec.volume),
                other => panic!("not a replacement: {other:?}"),
            }
        }
        let copy = Some("a2".to_string());
        for own in [false, true] {
            let mut m = connected(Lang::En);
            m.apply(&UiUpdate::AlarmDefaultVolume(Some(35)), S(0));
            m.editor_open(0);
            assert!(m.volume_open_alarm() && m.volume_use_default());
            m.volume_close();
            let (seq, none, _) = replace(m.editor_ok());
            assert_eq!(none, None);
            let left = LmsFailure::AlarmLeft {
                copy: "a2".into(),
                why: "refused".into(),
            };
            m.apply(&alarm_answer(seq, Err(left)), S(0));
            assert!(m.editor_is_open());
            assert!(m.editor_view(S(0)).banner);
            if own {
                assert!(m.volume_open_alarm() && m.volume_step(10));
                m.volume_close();
            }
            let (seq, sent, volume) = replace(m.editor_ok());
            assert_eq!((sent, volume), (copy.clone(), own.then_some(45)));
            m.apply(&alarm_answer(seq, Ok(LmsReply::Done)), S(0));
            assert!(!m.editor_is_open());
        }
    }
}
