//! The local alarm: feeds the scheduler with the clock, the player, the server and the buttons,
//! and carries out what it decides. Rules: `docs/software/alarm.md`.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicU32, AtomicU64};
use std::sync::mpsc::{self as sync_mpsc, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    Accepted, AlarmAction, AlarmConfig, AlarmInput, Answer, FILE_VERSION, KnobOf, KnownServer,
    LocalAlarm, Saved, Scheduler, Standing, TurnOff, Untold, Upcoming, station_for,
};
use melosik_config::{Config, Resample, store};
use melosik_core::{
    AlarmsOwner, ButtonId, Gain, HalEvent, LmsAction, LmsAlarm, LocalSound, Mac, PlayMode,
    PlayerCommand, Ringing, ServerAlarm, ServerTarget, SnoozeEnd, UiCommand,
};
use melosik_hal::{InputSource, OutputFormat, Rtc};
use melosik_lms::client::Reply;
use melosik_lms::discovery::DISCOVERY_PORT;
use melosik_lms::{Client, RpcError};
use melosik_net::{HyperTransport, discover};
use melosik_player::{EngineCommand, EngineStatus, beeps, convert_sound, decode_sound, sound_rate};
use serde::Deserialize;
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::Instant;

use crate::night::Activity;
use crate::power::PowerPress;
use crate::server::{NAME_WAIT, http_port};
use crate::settings::EXIT_WAIT;
use crate::turns::Turns;
use crate::{Blocking, READ_TIMEOUT};
use edits::{EditTurn, Edits};

mod edits;

/// Under `paths.data_dir`.
pub const FILE: &str = "alarms.toml";
/// Also the longest delay before a change of the system clock or of the player is noticed.
pub const TICK: Duration = Duration::from_secs(1);
/// The server's alarms are read again at each of its events, and within this if one was
/// missed.
pub const SYNC_PERIOD: Duration = Duration::from_secs(60);
/// Least time between two reads asked by events: a volume or a track change sends some too.
pub const SYNC_GAP: Duration = Duration::from_secs(2);
const SYNC_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest wait for the alarm file, then for the sound, at start: a stuck disk must not keep
/// the alarm from ringing.
pub const START_TIMEOUT: Duration = Duration::from_secs(5);
/// A save that takes longer is reported; the next one still waits for it, so that two writes
/// never race on the file.
pub const SAVE_TIMEOUT: Duration = Duration::from_secs(5);
/// A save still running after this is reported as an error: no alarm change is saved behind it.
pub const SAVE_STUCK: Duration = Duration::from_secs(50);
/// Wait before a failed save is tried again, doubled at each failure up to `SAVE_RETRY_MAX`.
pub const SAVE_RETRY: Duration = Duration::from_secs(5);
pub const SAVE_RETRY_MAX: Duration = Duration::from_secs(60);
/// Snooze and Stop told to the server give up after this; the local stop never waits for it.
pub(crate) const TELL_TIMEOUT: Duration = Duration::from_secs(3);
/// Longest wait for the server to end its alarm before its music is stopped all the same. One
/// second after that end, LMS puts back the volume from before the alarm only if nothing plays.
const END_TIMEOUT: Duration = Duration::from_millis(500);
/// From silence to the alarm volume.
pub const RAMP: Duration = Duration::from_secs(20);
/// Samples at the rate the sound is played at, kept in RAM for the whole run and looped:
/// 3.84 MB, 10 s of 48 kHz stereo or 5 s at 96 kHz. A converted sound holds twice that while
/// it loads.
pub const MAX_SOUND_SAMPLES: usize = 10 * 48_000 * 2;
/// Enough for `MAX_SOUND_SAMPLES` of 24-bit WAV; a longer file is cut.
const MAX_SOUND_BYTES: u64 = 4 << 20;
/// The rate of the beeps, unless `audio.rates` asks a track at this rate to be converted.
pub const BUILT_IN_RATE: u32 = 44_100;

pub type Pending<T> = Pin<Box<dyn Future<Output = T> + Send>>;
/// Writes the alarms to the file.
pub type Saver = Arc<dyn Fn(PathBuf, Saved) -> Pending<io::Result<()>> + Send + Sync>;
/// Tells the server what an alarm does here.
pub type Teller = Arc<dyn Fn(Ipv4Addr, Told) -> Pending<Result<(), String>> + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// The alarm the server rings is snoozed.
    Snoozed,
    /// The alarm the server rings is stopped, with what it plays.
    Stopped,
    /// The alarm the server holds snoozed is stopped. Nothing rings: what plays was started by
    /// someone since, and goes on.
    SnoozeStopped,
    /// An alarm rings here without the server: what it plays is paused.
    Pause,
    /// The volume of the player.
    Volume(u8),
    /// This one-shot alarm rang here without the server: it is turned off there.
    TurnedOff(String),
}

impl From<Answer> for Told {
    fn from(answer: Answer) -> Self {
        match answer {
            Answer::Snoozed => Self::Snoozed,
            Answer::Stopped => Self::Stopped,
            Answer::SnoozeStopped => Self::SnoozeStopped,
        }
    }
}

/// An order on its way to the server, dropped with this. Gives the answer it could not tell.
struct Telling {
    order: JoinHandle<Option<Untold>>,
    /// What is owed again if the order is given up on the way.
    untold: Option<Untold>,
}

impl Drop for Telling {
    fn drop(&mut self) {
        self.order.abort();
    }
}

pub struct AlarmLink {
    pub engine: SyncSender<EngineCommand>,
    pub status: Arc<EngineStatus>,
    /// The server's address while it is connected.
    pub server: watch::Receiver<Option<Ipv4Addr>>,
    pub target: watch::Receiver<ServerTarget>,
    pub news: ServerNews,
    /// The zone of the process, see [`crate::zone`].
    pub zone: watch::Receiver<TimeZone>,
}

/// What the LMS controller learns of the server's alarms, on the alarm's side.
pub struct ServerNews {
    pub(crate) tell: TellAlarm,
    pub(crate) inputs: mpsc::UnboundedReceiver<News>,
    pub(crate) kept: watch::Sender<Vec<String>>,
    pub(crate) copy: watch::Sender<CopyOwner>,
    pub(crate) knob: watch::Sender<KnobOf>,
    pub(crate) volume_sent: watch::Sender<Option<u8>>,
    pub(crate) volume_owed: watch::Sender<Option<u8>>,
}

/// `from`: the server that says it, `None` for whichever is joined. What one said just before
/// the player moved must not be read as said by the next.
#[derive(Debug, PartialEq, Eq)]
pub struct News {
    pub(crate) from: Option<Ipv4Addr>,
    pub(crate) input: AlarmInput,
}

/// Whose alarms the local copy holds, and whether the player is with that server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyOwner {
    pub usual: Option<KnownServer>,
    /// Address of the server joined last, when its alarms are those of the copy: only that one
    /// may be told anything about them.
    pub at: Option<Ipv4Addr>,
    /// The player is with another server.
    pub away: bool,
    /// The alarms of the copy are those the server joined last gave.
    pub listed: bool,
}

impl From<&CopyOwner> for AlarmsOwner {
    fn from(copy: &CopyOwner) -> Self {
        match &copy.usual {
            Some(usual) if copy.away => Self::Absent(
                usual
                    .name
                    .clone()
                    .unwrap_or_else(|| usual.address.to_string()),
            ),
            _ if copy.listed => Self::Joined,
            _ => Self::Unread,
        }
    }
}

/// The controller's side of [`ServerNews`]. Neither side waits for the other, and no news is
/// skipped: an alarm snoozed then stopped within a moment is two answers.
#[derive(Clone)]
pub struct TellAlarm {
    pub(crate) resync: Arc<Notify>,
    inputs: mpsc::UnboundedSender<News>,
    from: Option<Ipv4Addr>,
    /// How many servers were chosen on the screen since the start.
    choices: Arc<AtomicU32>,
    /// Changes the server took from this device. Held while `inputs` is given a change or a
    /// read: a read begun before a change is then given before it, or not at all.
    changes: Arc<Mutex<u64>>,
    edits: Arc<Edits>,
    kept: watch::Receiver<Vec<String>>,
    copy: watch::Receiver<CopyOwner>,
    knob: watch::Receiver<KnobOf>,
    volume_sent: watch::Receiver<Option<u8>>,
    volume_owed: watch::Receiver<Option<u8>>,
    pub(crate) turns: Arc<Turns>,
}

pub fn server_news() -> (TellAlarm, ServerNews) {
    let (tx, inputs) = mpsc::unbounded_channel();
    let (kept_tx, kept) = watch::channel(Vec::new());
    let (copy_tx, copy) = watch::channel(CopyOwner::default());
    let (knob_tx, knob) = watch::channel(KnobOf::default());
    let (sent_tx, volume_sent) = watch::channel(None);
    let (owed_tx, volume_owed) = watch::channel(None);
    let tell = TellAlarm {
        resync: Arc::new(Notify::new()),
        inputs: tx,
        from: None,
        choices: Arc::default(),
        changes: Arc::default(),
        edits: Arc::default(),
        kept,
        copy,
        knob,
        volume_sent,
        volume_owed,
        turns: Arc::default(),
    };
    let news = ServerNews {
        tell: tell.clone(),
        inputs,
        kept: kept_tx,
        copy: copy_tx,
        knob: knob_tx,
        volume_sent: sent_tx,
        volume_owed: owed_tx,
    };
    (tell, news)
}

impl TellAlarm {
    /// The same, for what this server says.
    pub fn of(&self, server: Ipv4Addr) -> Self {
        Self {
            from: Some(server),
            ..self.clone()
        }
    }

    /// Whether this server may be asked to change an alarm: not one that only has its own while
    /// the copy holds those of the usual server.
    pub fn takes_alarms(&self) -> bool {
        let copy = self.copy.borrow();
        copy.usual.is_none()
            || copy
                .at
                .is_some_and(|at| self.from.is_none_or(|from| from == at))
    }

    /// Has the server's alarms read again.
    pub fn resync(&self) {
        self.resync.notify_one();
    }

    /// A server was chosen on the screen, maybe the one already in use, and is the one to join
    /// from now on.
    pub fn server_chosen(&self) {
        self.choices.fetch_add(1, Relaxed);
        self.resync();
    }

    /// The number of the last choice, 0 for none.
    pub(crate) fn choice(&self) -> u32 {
        self.choices.load(Relaxed)
    }

    /// Whether this alarm rings, is snoozed or is about to ring here: it must keep its id.
    pub fn keeps_id(&self, id: &str) -> bool {
        self.kept.borrow().iter().any(|kept| kept == id)
    }

    /// The server's alarm from a player status, which LMS also sends after an alarm changed;
    /// `None` when the connection starts or is lost.
    pub fn server_alarm(&self, alarm: Option<ServerAlarm>) {
        if alarm.is_some() {
            self.resync();
        }
        self.tell(AlarmInput::ServerAlarm(alarm));
    }

    /// The server deleted this alarm for the screen: neither its ring nor the RTC wait for the
    /// next list.
    pub fn deleted(&self, id: String) {
        self.changed(AlarmInput::Deleted(id));
    }

    /// The server took this alarm from the screen: it is armed even if no list can be read
    /// before it is due.
    pub fn accepted(&self, accepted: Accepted) {
        self.changed(AlarmInput::Accepted(accepted));
    }

    /// Before the server is asked by the screen to change these alarms, or to delete them. The
    /// turn is to be held for the time of the request.
    pub(crate) async fn changing(&self, ids: Vec<String>) -> EditTurn<'_> {
        for id in ids {
            self.edits.begin();
            self.tell(AlarmInput::Changing(id));
        }
        self.edits.turn().await
    }

    /// The screen asked the server for something that may play.
    pub fn asked(&self) {
        self.tell(AlarmInput::Asked);
    }

    /// A power command is about to be sent, or just has its answer: the server ends its own
    /// alarm on any of them, even snoozed.
    pub fn power_asked(&self) {
        self.tell(AlarmInput::PowerAsked);
    }

    /// What the knob turns.
    pub fn knob(&self) -> KnobOf {
        *self.knob.borrow()
    }

    /// See [`Scheduler::volume_on_its_way`].
    pub fn volume_on_its_way(&self) -> Option<u8> {
        *self.volume_sent.borrow()
    }

    /// See [`Scheduler::volume_owed`].
    pub fn volume_owed(&self) -> Option<u8> {
        *self.volume_owed.borrow()
    }

    /// The knob set this volume for the music, counted from the one it was owed.
    pub fn chosen(&self, volume: u8) {
        self.tell(AlarmInput::Chosen(volume));
    }

    /// This volume was chosen here for the music, which was owed none.
    pub fn volume_chosen(&self, volume: u8) {
        self.tell(AlarmInput::VolumeChosen(volume));
    }

    /// The knob set this volume for the alarm the server rings.
    pub fn turned(&self, volume: u8) {
        self.tell(AlarmInput::Turned(volume));
    }

    fn changed(&self, input: AlarmInput) {
        let mut changes = self.changes();
        *changes += 1;
        self.tell(input);
    }

    fn changes(&self) -> MutexGuard<'_, u64> {
        self.changes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Gives what was read since `begun`, a count of changes. `false`, and nothing is given,
    /// when one came meanwhile: the read may be older than it.
    fn read(&self, begun: u64, read: impl IntoIterator<Item = AlarmInput>) -> bool {
        let changes = self.changes();
        let fresh = *changes == begun;
        if fresh {
            for input in read {
                self.tell(input);
            }
        }
        fresh
    }

    fn tell(&self, input: AlarmInput) {
        // The alarm only stops with the app.
        let _ = self.inputs.send(News {
            from: self.from,
            input,
        });
    }
}

pub struct AlarmHandle {
    /// For [`before_exit`].
    pub last_save: mpsc::Sender<LastTry>,
    /// Snooze and Stop, from the buttons or the screen.
    pub inputs: mpsc::Sender<AlarmInput>,
    /// The alarm ringing; `None` when none rings or one is snoozed.
    pub ringing: watch::Receiver<Option<Ringing>>,
    /// What the knob turns.
    pub knob: watch::Receiver<KnobOf>,
    pub turns: Arc<Turns>,
    /// The end of the snooze; `None` when none waits.
    pub snoozed: watch::Receiver<Option<SnoozeEnd>>,
    /// The next ring, republished after every change; `None` when nothing is due.
    pub upcoming: watch::Receiver<Option<Upcoming>>,
    /// The local copy of the server alarms, republished after every change.
    pub alarms: watch::Receiver<Vec<LocalAlarm>>,
    /// The player's switch for all its alarms: none rings while it is off.
    pub alarms_on: watch::Receiver<bool>,
    /// How long a snooze lasts.
    pub snooze: watch::Receiver<Duration>,
    /// The server's default alarm volume; `None` until a server gave one.
    pub default_volume: watch::Receiver<Option<u8>>,
    /// Whose they are, republished after them.
    pub owner: watch::Receiver<AlarmsOwner>,
    /// Advanced at each tick, for the watchdog.
    pub beats: Arc<AtomicU64>,
}

/// Starts the alarm and the reading of the server's alarms. `rtc` is armed with the next due
/// time when the config asks for it.
pub fn spawn(
    tasks: &mut JoinSet<()>,
    config: &Config,
    mac: Mac,
    rtc: Option<Box<dyn Rtc>>,
    link: AlarmLink,
) -> AlarmHandle {
    spawn_within(START_TIMEOUT, tasks, config, mac, rtc, link)
}

fn spawn_within(
    start_timeout: Duration,
    tasks: &mut JoinSet<()>,
    config: &Config,
    mac: Mac,
    rtc: Option<Box<dyn Rtc>>,
    link: AlarmLink,
) -> AlarmHandle {
    let (inputs, received) = mpsc::channel(16);
    let (ringing, rung) = watch::channel(None);
    let (snoozed, snoozed_rx) = watch::channel(None);
    let (upcoming, next) = watch::channel(None);
    let (alarms, list) = watch::channel(Vec::new());
    let (alarms_on, on) = watch::channel(true);
    let beats = Arc::new(AtomicU64::new(0));
    let target = link.target;
    let (owner_tx, owner) = watch::channel(AlarmsOwner::Unread);
    let (wanted_server, names) = (target.clone(), Arc::new(ServerNames::new(DISCOVERY_PORT)));
    let default_port = config.server.http_port;
    let port = move || http_port(&target.borrow(), default_port);
    let (list_port, names_port) = (port.clone(), port.clone());
    let choices = link.news.tell.clone();
    let knob = choices.knob.clone();
    let turns = choices.turns.clone();
    tasks.spawn(sync(
        link.server.clone(),
        move |ip| {
            let (port, names) = (list_port(), names.clone());
            // Both before the reading, which may be the answer of the server left by a later
            // choice, and the number first: it is raised once the target is set.
            let choice = choices.choice();
            let chosen = chosen_as(&wanted_server.borrow(), choice, ip);
            async move {
                let (read, name) = tokio::join!(fetch_alarms(ip, port, mac), names.of(ip));
                let mut read = read?;
                read.server.name = name;
                (read.server.chosen, read.choice) = chosen;
                Ok(read)
            }
        },
        move |ip| fetch_sound_names(ip, names_port(), mac),
        list.clone(),
        link.news.tell.clone(),
    ));
    let mut zone = link.zone;
    let tz = zone.borrow_and_update().clone();
    let to_alarm = inputs.clone();
    tasks.spawn(async move {
        while zone.changed().await.is_ok() {
            let tz = zone.borrow_and_update().clone();
            if to_alarm.send(AlarmInput::Zone(tz)).await.is_err() {
                return;
            }
        }
    });
    let path = config.paths.data_dir.join(FILE);
    let (saves, wanted) = watch::channel(None);
    let (last_save, last_try) = mpsc::channel(1);
    tasks.spawn(writer(
        wanted,
        last_try,
        path.clone(),
        Arc::new(|path, saved| Box::pin(save_file(path, saved))),
    ));
    let (rates, resample) = sound_rates(&config.audio);
    let cfg = alarm_config(&config.alarm);
    let (snooze, snooze_rx) = watch::channel(cfg.snooze);
    let (default_volume, default_rx) = watch::channel(None);
    let setup = Setup {
        path,
        sound: config.alarm.sound.clone(),
        rates,
        resample,
        cfg,
        rtc,
        wake: config.rtc.as_ref().is_some_and(|r| r.wake),
        tz,
        saves,
        upcoming,
        alarms,
        alarms_on,
        snooze,
        default_volume,
        kept: link.news.kept,
        copy: link.news.copy,
        knob: link.news.knob,
        volume_sent: link.news.volume_sent,
        volume_owed: link.news.volume_owed,
        turns: turns.clone(),
        owner: owner_tx,
        tell: Arc::new(move |ip, told| Box::pin(tell_server(ip, port(), mac, told))),
        news: link.news.tell,
        start_timeout,
        sound_timeout: start_timeout,
        snoozed,
    };
    let beat = beats.clone();
    let news = link.news.inputs;
    tasks.spawn(async move {
        let alarm = beating(&beat, Alarm::start(setup, link.engine, ringing)).await;
        alarm
            .run(
                received,
                news,
                link.server,
                link.status,
                beat,
                SystemTime::now,
            )
            .await;
    });
    AlarmHandle {
        last_save,
        inputs,
        ringing: rung,
        knob,
        turns,
        snoozed: snoozed_rx,
        upcoming: next,
        alarms: list,
        alarms_on: on,
        snooze: snooze_rx,
        default_volume: default_rx,
        owner,
        beats,
    }
}

pub fn alarm_config(alarm: &melosik_config::Alarm) -> AlarmConfig {
    let min = |m: u32| Duration::from_secs(u64::from(m) * 60);
    AlarmConfig {
        fallback_delay: Duration::from_secs(u64::from(alarm.fallback_delay_s)),
        catch_up_max: min(alarm.catch_up_max_min),
        snooze: min(alarm.snooze_min),
        ring_max: min(alarm.ring_max_min),
        volume: alarm.volume,
    }
}

/// What the standby button does: it stops the alarm that rings and nothing else, or it switches
/// the power. A snooze is left alone, the alarm must still ring at its end.
pub struct StandbyButton {
    pub ringing: watch::Receiver<Option<Ringing>>,
    pub power: mpsc::Sender<PowerPress>,
    /// True in standby.
    pub standby: watch::Receiver<bool>,
    pub activity: Arc<Activity>,
}

impl StandbyButton {
    /// What the alarm is told, if anything. Leaving the standby lights the screen as a touch
    /// would; entering it must not, or the day Clock would stay lit at night.
    fn pressed(&self) -> Option<AlarmInput> {
        let rings = self.ringing.borrow().is_some();
        self.activity.button(rings || *self.standby.borrow());
        if rings {
            return Some(AlarmInput::Stop);
        }
        if self.power.try_send(PowerPress::Toggle).is_err() {
            tracing::warn!("power: busy, standby button dropped");
        }
        None
    }
}

/// The snooze bar snoozes; the standby button is [`StandbyButton`].
fn from_event(event: &HalEvent, standby: &StandbyButton) -> Option<AlarmInput> {
    match event {
        HalEvent::Button {
            id: ButtonId::Snooze,
            pressed: true,
        } => Some(AlarmInput::Snooze),
        HalEvent::Button {
            id: ButtonId::Standby,
            pressed: true,
        } => standby.pressed(),
        _ => None,
    }
}

pub fn from_command(command: &UiCommand) -> Option<AlarmInput> {
    match command {
        UiCommand::Snooze => Some(AlarmInput::Snooze),
        UiCommand::StopAlarm => Some(AlarmInput::Stop),
        _ => None,
    }
}

/// Watches the input sources and hands Snooze and Stop to the alarm.
/// `also` sees every event too, for what the screen shows.
pub async fn buttons(
    inputs: Vec<Box<dyn InputSource>>,
    alarm: mpsc::Sender<AlarmInput>,
    standby: StandbyButton,
    mut also: impl FnMut(&HalEvent) + Send,
) {
    crate::watch(inputs, move |event| {
        tracing::debug!(?event, "input");
        also(&event);
        if let Some(input) = from_event(&event, &standby)
            && alarm.try_send(input.clone()).is_err()
        {
            tracing::warn!("alarm: busy, {input:?} dropped");
        }
    })
    .await;
}

/// Half a decibel per step from 100, 0 muted: the alarm volume as a gain.
pub fn alarm_gain(volume: u8) -> Gain {
    if volume == 0 {
        return Gain { left: 0, right: 0 };
    }
    let db = (f64::from(volume.min(100)) - 100.0) / 2.0;
    // At most 0x1_0000: the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let g = (f64::from(Gain::UNITY.left) * 10f64.powf(db / 20.0)).round() as u32;
    Gain { left: g, right: g }
}

/// The rates the engine converts tracks to, so that the local sound is converted the same way.
fn sound_rates(audio: &melosik_config::Audio) -> (Vec<u32>, bool) {
    (
        audio.rates.clone().unwrap_or_default(),
        audio.resample == Resample::Auto,
    )
}

/// The beeps of [`beeps`], which need no file, made at the rate the output plays them.
pub fn built_in_sound(rates: &[u32], resample: bool) -> LocalSound {
    let rate = sound_rate(rates, resample, BUILT_IN_RATE);
    LocalSound {
        rate,
        channels: 2,
        samples: beeps(OutputFormat { rate, channels: 2 }),
        gain: Gain::UNITY,
        ramp: RAMP,
    }
}

/// The configured sound at the rate the output plays it, or the built-in one when there is
/// none or it cannot be used.
pub fn load_sound(path: Option<&Path>, rates: &[u32], resample: bool) -> LocalSound {
    let Some(path) = path else {
        return built_in_sound(rates, resample);
    };
    let open = || -> io::Result<(std::fs::File, usize)> {
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len().min(MAX_SOUND_BYTES);
        Ok((file, usize::try_from(len).unwrap_or(usize::MAX)))
    };
    let decoded = open()
        .map_err(|e| e.to_string())
        .and_then(|(file, len)| decode_sound(file, len, MAX_SOUND_SAMPLES));
    match decoded {
        Ok((format, samples)) => fit_sound(
            LocalSound {
                rate: format.rate,
                channels: format.channels,
                samples,
                gain: Gain::UNITY,
                ramp: RAMP,
            },
            rates,
            resample,
        ),
        Err(e) => {
            tracing::error!("alarm.sound {}: {e}; built-in sound used", path.display());
            built_in_sound(rates, resample)
        }
    }
}

/// The sound at the rate the output plays it, converted here rather than on the audio
/// thread: played as is, a rate missing from `audio.rates` would leave only the fallback beeps.
fn fit_sound(sound: LocalSound, rates: &[u32], resample: bool) -> LocalSound {
    let to = sound_rate(rates, resample, sound.rate);
    if to == sound.rate {
        if !rates.is_empty() && !rates.contains(&to) {
            tracing::warn!(
                rate = to,
                "alarm sound at a rate missing from audio.rates, with audio.resample = \"off\": \
                 an output that refuses it plays the built-in beeps"
            );
        }
        return sound;
    }
    let converted = convert_sound(
        sound.rate,
        to,
        sound.channels,
        &sound.samples,
        MAX_SOUND_SAMPLES,
    );
    match converted {
        Ok(samples) => {
            tracing::info!(from = sound.rate, to, "alarm sound converted");
            // Freed before the copy into the shared buffer: two sounds in RAM at the peak. A
            // struct update would only shadow `sound` and keep its buffer alive.
            let mut sound = sound;
            sound.samples = Arc::from([]);
            LocalSound {
                rate: to,
                samples: samples.into(),
                ..sound
            }
        }
        // The engine then plays its beeps in a format the output accepts.
        Err(e) => {
            tracing::error!("alarm sound left at {} Hz: {e}", sound.rate);
            sound
        }
    }
}

#[derive(Deserialize)]
struct Head {
    #[serde(default)]
    version: u32,
}

/// The saved alarms, and whether the file may be written. A file from a newer app is left
/// untouched for it: nothing of it is used and it is never overwritten.
pub fn load_saved(path: &Path) -> (Saved, bool) {
    if let Ok(text) = std::fs::read_to_string(path)
        && let Ok(Head { version }) = toml::from_str::<Head>(&text)
        && version > FILE_VERSION
    {
        tracing::error!(
            "{}: version {version} is newer than {FILE_VERSION}; kept as is, no saved alarm used",
            path.display()
        );
        return (Saved::default(), false);
    }
    let loaded = store::load::<Saved>(path);
    if let Some(problem) = &loaded.problem {
        tracing::error!("{problem}");
    }
    (loaded.value, true)
}

/// The address by which this server was chosen, and the number of that choice when it was made
/// on the screen since the start. Nothing when the choice is for another server, not joined yet.
fn chosen_as(target: &ServerTarget, choice: u32, joined: Ipv4Addr) -> (Option<String>, u32) {
    if target.answered.is_some_and(|ip| ip != joined) {
        return (None, 0);
    }
    let chosen = target.address.as_ref();
    (
        chosen.map(|a| format!("{}:{}", a.host, a.port)),
        chosen.and(target.answered).map_or(0, |_| choice),
    )
}

/// The name of the server joined, asked once: one that does not answer the discovery would
/// otherwise hold back each reading of its alarms.
struct ServerNames {
    port: u16,
    asked: Mutex<Option<(Ipv4Addr, Option<String>)>>,
}

impl ServerNames {
    fn new(port: u16) -> Self {
        Self {
            port,
            asked: Mutex::default(),
        }
    }

    async fn of(&self, ip: Ipv4Addr) -> Option<String> {
        let asked = self.asked().clone();
        if let Some((_, name)) = asked.filter(|(of, _)| *of == ip) {
            return name;
        }
        let info = discover((ip, self.port).into(), NAME_WAIT).await;
        let name = info.ok().flatten().map(|info| info.name);
        let name = name.filter(|name| !name.is_empty());
        *self.asked() = Some((ip, name.clone()));
        name
    }

    fn asked(&self) -> MutexGuard<'_, Option<(Ipv4Addr, Option<String>)>> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The server alarms read, the ids of those listed but not readable, and the volume of those
/// without their own.
#[derive(Debug, PartialEq, Eq)]
pub struct ServerAlarms {
    pub server: KnownServer,
    /// See [`AlarmInput::Identified`].
    pub choice: u32,
    pub alarms: Vec<LmsAlarm>,
    /// The player's switch for all its alarms; each alarm keeps its own state.
    pub alarms_on: bool,
    pub unread: Vec<String>,
    pub default_volume: Option<u8>,
    /// Why the default volume could not be read, the alarms being kept.
    pub default_volume_error: Option<String>,
}

/// Reads the alarms of the connected server at each connection, every [`SYNC_PERIOD`] and
/// when `tell` asks for it, then no sooner than [`SYNC_GAP`] after the last read. The alarm
/// URLs are looked up with `names`: see [`SoundNames::lacks`]. The alarms are sent before that
/// lookup, which only renames them, so a slow one never holds the alarms back. Logs only when
/// the reads, the default volume or the lookups start failing, and when the first two work
/// again, on the same server.
pub async fn sync<F, Fut, N, NFut>(
    mut server: watch::Receiver<Option<Ipv4Addr>>,
    fetch: F,
    names: N,
    known: watch::Receiver<Vec<LocalAlarm>>,
    tell: TellAlarm,
) where
    F: Fn(Ipv4Addr) -> Fut,
    Fut: Future<Output = Result<ServerAlarms, String>>,
    N: Fn(Ipv4Addr) -> NFut,
    NFut: Future<Output = Result<Vec<(String, String)>, String>>,
{
    let mut failing = false;
    let mut default_failing = false;
    let mut said = SoundNames::default();
    let mut last = None;
    loop {
        let Ok(ip) = server.wait_for(Option::is_some).await.map(|ip| *ip) else {
            return;
        };
        let Some(ip) = ip else { continue };
        // A connection to the same server does not end its failure.
        if last.replace(ip).is_some_and(|last| last != ip) {
            failing = false;
            default_failing = false;
        }
        let tell = tell.of(ip);
        let begun = *tell.changes();
        let read = fetch(ip).await;
        // The list of a server left meanwhile must not replace the copy, nor count as a failure.
        if server.borrow().is_some_and(|now| now != ip) {
            said = SoundNames::default();
            continue;
        }
        match read {
            Ok(ServerAlarms {
                server: identity,
                choice,
                alarms,
                alarms_on,
                unread,
                default_volume,
                default_volume_error,
            }) => {
                if failing {
                    tracing::info!("alarm: server alarms readable again");
                    failing = false;
                }
                match default_volume_error {
                    Some(e) if !default_failing => {
                        tracing::warn!("alarm: cannot read the default alarm volume: {e}");
                        default_failing = true;
                    }
                    None if default_failing => {
                        tracing::info!("alarm: default alarm volume readable again");
                        default_failing = false;
                    }
                    _ => {}
                }
                let mut alarms: Vec<LocalAlarm> = alarms.iter().map(LocalAlarm::from).collect();
                // An unreadable alarm is not a deleted one: its copy stays. The ids of two
                // servers have nothing in common.
                let usual = tell.copy.borrow().usual.clone();
                if usual.is_none_or(|usual| usual.is(&identity)) {
                    let known = known.borrow();
                    let copies = known.iter().filter(|a| unread.contains(&a.id));
                    alarms.extend(copies.cloned());
                }
                name_stations(&mut alarms, &said, &known.borrow());
                let identified = AlarmInput::Identified {
                    server: identity,
                    choice,
                };
                let volume = default_volume.map(AlarmInput::DefaultVolume);
                // The switch before the alarms: one that it holds off must not ring in between.
                let read = std::iter::once(identified).chain(volume).chain([
                    AlarmInput::AlarmsOn(alarms_on),
                    AlarmInput::Synced(alarms.clone()),
                ]);
                let fresh = tell.read(begun, read);
                if tell.inputs.is_closed() {
                    return;
                }
                if !fresh {
                    tracing::debug!("alarm: alarms changed while they were read, read again");
                    tell.resync();
                } else if said.lacks(&alarms) {
                    said.asked = true;
                    let looked_up = tokio::time::timeout(SYNC_TIMEOUT, names(ip))
                        .await
                        .unwrap_or_else(|_| Err(format!("no answer within {SYNC_TIMEOUT:?}")));
                    match looked_up {
                        Ok(sounds) => {
                            said.failing = false;
                            said.hear(&alarms, &sounds);
                            let found = sound_names(&alarms, &sounds);
                            if !found.is_empty() {
                                tell.tell(AlarmInput::Named(found));
                            }
                            // `Named` only fills a name that lacks: a list read again carries
                            // the new one.
                            if said.renames(&alarms) {
                                tell.resync();
                            }
                        }
                        Err(e) if !said.failing => {
                            tracing::warn!("alarm: cannot read the alarm sound names: {e}");
                            said.failing = true;
                        }
                        Err(_) => {}
                    }
                } else {
                    said.failing = false;
                }
            }
            Err(e) if !failing => {
                tracing::warn!("alarm: cannot read the server alarms: {e}");
                failing = true;
            }
            Err(_) => {}
        }
        // The `Notify` keeps what is asked during the gap or the read above.
        let asked = async {
            tokio::time::sleep(SYNC_GAP).await;
            tell.resync.notified().await;
        };
        tokio::select! {
            () = tokio::time::sleep(SYNC_PERIOD) => {}
            () = asked => {}
            changed = server.changed() => {
                if changed.is_err() {
                    return;
                }
                said = SoundNames::default();
            }
        }
    }
}

/// What the sound list said of the alarm URLs since the connection to the server.
#[derive(Default)]
struct SoundNames {
    /// `None` for a URL the list does not hold.
    of: HashMap<String, Option<String>>,
    asked: bool,
    failing: bool,
}

impl SoundNames {
    /// Whether the list is to be read: for a URL without a name at each read of the alarms until
    /// the list answers, for one with a kept name, which LMS may have changed, only once per
    /// connection, answered or not.
    fn lacks(&self, alarms: &[LocalAlarm]) -> bool {
        sources(alarms)
            .any(|(a, url)| !self.of.contains_key(url) && (a.station.is_none() || !self.asked))
    }

    fn hear(&mut self, alarms: &[LocalAlarm], sounds: &[(String, String)]) {
        self.of.extend(sources(alarms).map(|(_, url)| {
            let name = sounds.iter().find(|(u, _)| u == url);
            (url.to_owned(), name.map(|(_, name)| name.clone()))
        }));
    }

    fn name(&self, url: &str) -> Option<&String> {
        self.of.get(url)?.as_ref()
    }

    /// Whether an alarm bears another name than the one the list gives.
    fn renames(&self, alarms: &[LocalAlarm]) -> bool {
        sources(alarms).any(|(a, url)| {
            a.station.is_some()
                && self
                    .name(url)
                    .is_some_and(|n| a.station.as_ref() != Some(n))
        })
    }
}

/// The alarms that play a source of LMS, with its URL.
fn sources(alarms: &[LocalAlarm]) -> impl Iterator<Item = (&LocalAlarm, &str)> {
    alarms
        .iter()
        .filter(|a| !a.is_built_in())
        .filter_map(|a| Some((a, a.url.as_deref()?)))
}

/// The name the server gives now, else the one `known` keeps.
fn name_stations(alarms: &mut [LocalAlarm], said: &SoundNames, known: &[LocalAlarm]) {
    for a in alarms.iter_mut() {
        if let Some(url) = &a.url {
            let own = a.station.take();
            let kept = || station_for(known, url).map(str::to_owned);
            a.station = said.name(url).cloned().or(own).or_else(kept);
        }
    }
}

/// The `(url, name)` pairs of the unnamed alarms' URLs that the sound list knows.
fn sound_names(alarms: &[LocalAlarm], sounds: &[(String, String)]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for (_, url) in sources(alarms).filter(|(a, _)| a.station.is_none()) {
        if found.iter().any(|(u, _)| u == url) {
            continue;
        }
        if let Some(pair) = sounds.iter().find(|(u, _)| u == url) {
            found.push(pair.clone());
        }
    }
    found
}

/// The player's alarms, and its switch for all of them.
pub async fn fetch_alarms(ip: Ipv4Addr, port: u16, mac: Mac) -> Result<ServerAlarms, String> {
    let client = Client::new(
        HyperTransport::new(&ip.to_string(), port, SYNC_TIMEOUT),
        mac,
    );
    let (alarms, unread) = match client.perform(&LmsAction::Alarms).await {
        Ok(Reply::Alarms(alarms, unread)) => (alarms, unread),
        Ok(other) => return Err(format!("unexpected reply {other:?}")),
        Err(e) => return Err(e.to_string()),
    };
    let alarms_on = client.alarms_enabled().await.map_err(|e| e.to_string())?;
    // Only an alarm without a volume needs it, and the last one known serves: never worth
    // losing the list.
    let (default_volume, default_volume_error) = match client.alarm_default_volume().await {
        Ok(volume) => (volume, None),
        Err(e) => (None, Some(e.to_string())),
    };
    // Without it the list cannot be told from the one of another server.
    let uuid = client.server_uuid().await.map_err(|e| e.to_string())?;
    Ok(ServerAlarms {
        server: KnownServer {
            uuid,
            address: ip,
            name: None,
            chosen: None,
        },
        choice: 0,
        alarms,
        alarms_on,
        unread,
        default_volume,
        default_volume_error,
    })
}

pub async fn fetch_sound_names(
    ip: Ipv4Addr,
    port: u16,
    mac: Mac,
) -> Result<Vec<(String, String)>, String> {
    let client = Client::new(
        HyperTransport::new(&ip.to_string(), port, SYNC_TIMEOUT),
        mac,
    );
    client.alarm_sounds().await.map_err(|e| e.to_string())
}

/// Snoozes or stops the alarm the server rings on this player, or silences what it plays.
pub async fn tell_server(ip: Ipv4Addr, port: u16, mac: Mac, told: Told) -> Result<(), String> {
    let transport = HyperTransport::new(&ip.to_string(), port, TELL_TIMEOUT);
    tell(&Client::new(transport, mac), told, END_TIMEOUT).await
}

/// `end`: see [`END_TIMEOUT`].
async fn tell(client: &Client<HyperTransport>, told: Told, end: Duration) -> Result<(), String> {
    let told = match told {
        Told::Snoozed => client.answer_alarm(true).await,
        Told::SnoozeStopped => client.answer_alarm(false).await,
        Told::Stopped => {
            let ended = tokio::time::timeout(end, client.answer_alarm(false)).await;
            client.stop().await.map_err(|e| e.to_string())?;
            return match ended {
                Ok(ended) => ended.map_err(|e| e.to_string()),
                Err(_) => Err(format!("alarm not ended within {end:?}")),
            };
        }
        Told::Pause => pause_or_stop(client).await,
        Told::Volume(volume) => client
            .perform(&LmsAction::SetVolume(volume))
            .await
            .map(|_| ()),
        Told::TurnedOff(id) => client
            .perform(&LmsAction::AlarmTurnOff { id })
            .await
            .map(|_| ()),
    };
    told.map_err(|e| e.to_string())
}

/// LMS answers a pause without error but ignores it while a stream fills its buffer. A paused
/// player is not stopped: it would lose its position.
async fn pause_or_stop(client: &Client<HyperTransport>) -> Result<(), RpcError> {
    client.pause().await?;
    if client.now_playing().await?.mode == PlayMode::Play {
        client.stop().await?;
    }
    Ok(())
}

pub async fn save_file(path: PathBuf, saved: Saved) -> io::Result<()> {
    let written = tokio::task::spawn_blocking(move || {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        store::save(&path, &saved)
    })
    .await;
    written.unwrap_or_else(|e| Err(io::Error::other(e)))
}

/// Writes the latest state it is given, one write at a time: states that come during a write
/// are replaced by the newest. A write that failed is tried again, with the state wanted by then:
/// nothing else may change for days. A new state does not hurry it, or a broken disk would be
/// written at the pace of the changes. Only the end of the app does: it leaves no later try.
pub async fn writer(
    mut wanted: watch::Receiver<Option<Saved>>,
    mut last_try: mpsc::Receiver<LastTry>,
    path: PathBuf,
    save: Saver,
) {
    let mut retry: Option<Duration> = None;
    let mut stuck_told = false;
    loop {
        let news = async {
            match retry {
                None => wanted.changed().await.is_err(),
                Some(wait) => {
                    let ended = async { while wanted.changed().await.is_ok() {} };
                    tokio::time::timeout(wait, ended).await.is_ok()
                }
            }
        };
        // Dropped once the write is over, which tells the one who waits.
        let (ended, asked) = tokio::select! {
            ended = news => (ended, None),
            Some(asked) = last_try.recv() => (false, Some(asked)),
        };
        let nothing_new = ended || asked.is_some() && !wanted.has_changed().unwrap_or(false);
        if retry.is_none() && nothing_new {
            if ended {
                return;
            }
            continue;
        }
        let Some(saved) = wanted.borrow_and_update().clone() else {
            continue;
        };
        let write = save(path.clone(), saved);
        let written = await_write(write, &path, retry.is_none(), &mut stuck_told).await;
        stuck_told &= written.is_err();
        retry = match (written, retry) {
            (Ok(()), None) => None,
            (Ok(()), Some(_)) => {
                tracing::info!("alarm: {} is saved again", path.display());
                None
            }
            (Err(e), None) => {
                tracing::warn!("alarm: cannot save {}, trying again: {e}", path.display());
                Some(SAVE_RETRY)
            }
            (Err(_), Some(wait)) => Some((wait * 2).min(SAVE_RETRY_MAX)),
        };
        if ended {
            return;
        }
    }
}

/// Dropped by the writer once its last try is over.
pub type LastTry = sync_mpsc::Sender<()>;

/// Filled once the alarm runs; a stop asked before has nothing to write.
pub type LastSave = OnceLock<mpsc::Sender<LastTry>>;

/// Called on every clean stop: has the writer save now what it was to try again later. The writer
/// does it itself, for two writes would race on the file.
pub fn before_exit(last_save: &LastSave) {
    let Some(writer) = last_save.get() else {
        return;
    };
    let (asked, over) = sync_mpsc::channel();
    // A writer already gone drops `asked`, and there is nothing to wait for.
    let _ = writer.try_send(asked);
    if over.recv_timeout(EXIT_WAIT) == Err(RecvTimeoutError::Timeout) {
        tracing::error!("alarm: the last change may be lost, the disk did not answer");
    }
}

/// Waits for the write to end, however long it takes: two would race on the file.
async fn await_write(
    mut write: Pending<io::Result<()>>,
    path: &Path,
    told: bool,
    stuck_told: &mut bool,
) -> io::Result<()> {
    let path = path.display();
    if let Ok(written) = tokio::time::timeout(SAVE_TIMEOUT, &mut write).await {
        return written;
    }
    if told {
        tracing::warn!("alarm: saving {path} takes over {SAVE_TIMEOUT:?}");
    }
    if let Ok(written) = tokio::time::timeout(SAVE_STUCK - SAVE_TIMEOUT, &mut write).await {
        return written;
    }
    if !std::mem::replace(stuck_told, true) {
        tracing::error!("alarm: saving {path} is stuck; alarm changes are not saved");
    }
    write.await
}

/// Beats while `start` runs: the start-up reads are bounded, but together they may outlast
/// the smallest watchdog period.
pub async fn beating<T>(beats: &AtomicU64, start: impl Future<Output = T>) -> T {
    let mut start = std::pin::pin!(start);
    let mut ticks = tokio::time::interval(TICK);
    loop {
        tokio::select! {
            done = &mut start => return done,
            _ = ticks.tick() => {
                beats.fetch_add(1, Relaxed);
            }
        }
    }
}

/// `read` on the blocking pool, given up after `limit`.
async fn bounded<T: Send + 'static>(
    limit: Duration,
    what: &str,
    read: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    match tokio::time::timeout(limit, tokio::task::spawn_blocking(read)).await {
        Ok(Ok(value)) => Some(value),
        Ok(Err(e)) => {
            tracing::error!("alarm: reading the {what} failed: {e}; default used");
            None
        }
        Err(_) => {
            tracing::error!("alarm: {what} not read within {limit:?}; default used");
            None
        }
    }
}

pub struct Setup {
    pub path: PathBuf,
    pub sound: Option<PathBuf>,
    /// `audio.rates` and `audio.resample`, which the sound is converted for.
    pub rates: Vec<u32>,
    pub resample: bool,
    pub cfg: AlarmConfig,
    pub rtc: Option<Box<dyn Rtc>>,
    /// The config asks to arm the RTC.
    pub wake: bool,
    pub tz: TimeZone,
    /// To the [`writer`].
    pub saves: watch::Sender<Option<Saved>>,
    /// A watch: nobody has to be listening, and readers only borrow it briefly.
    pub upcoming: watch::Sender<Option<Upcoming>>,
    pub alarms: watch::Sender<Vec<LocalAlarm>>,
    pub alarms_on: watch::Sender<bool>,
    pub snooze: watch::Sender<Duration>,
    pub default_volume: watch::Sender<Option<u8>>,
    /// See [`TellAlarm::keeps_id`].
    pub kept: watch::Sender<Vec<String>>,
    pub knob: watch::Sender<KnobOf>,
    /// See [`Scheduler::volume_on_its_way`].
    pub volume_sent: watch::Sender<Option<u8>>,
    /// See [`Scheduler::volume_owed`].
    pub volume_owed: watch::Sender<Option<u8>>,
    pub turns: Arc<Turns>,
    pub copy: watch::Sender<CopyOwner>,
    pub owner: watch::Sender<AlarmsOwner>,
    pub tell: Teller,
    /// Where the alarm says that it changed one on the server itself.
    pub news: TellAlarm,
    /// See [`START_TIMEOUT`]: for the alarm file, then for the sound.
    pub start_timeout: Duration,
    pub sound_timeout: Duration,
    pub snoozed: watch::Sender<Option<SnoozeEnd>>,
}

type RtcCell = Blocking<Box<dyn Rtc>, Option<SystemTime>>;

pub struct Alarm {
    scheduler: Scheduler,
    started: Instant,
    engine: SyncSender<EngineCommand>,
    /// The last commands the engine queue refused, sent again at the next tick. Only the latest
    /// start or stop matters, but the stream and the local sound have one each: neither may
    /// drop the stop of the other.
    unsent_stream: Option<PlayerCommand>,
    unsent_local: Option<PlayerCommand>,
    sound: LocalSound,
    rtc: Option<RtcCell>,
    ringing: watch::Sender<Option<Ringing>>,
    snoozed: watch::Sender<Option<SnoozeEnd>>,
    /// To the writer, so that the disk never holds the alarm.
    saves: watch::Sender<Option<Saved>>,
    writable: bool,
    upcoming: watch::Sender<Option<Upcoming>>,
    alarms: watch::Sender<Vec<LocalAlarm>>,
    alarms_on: watch::Sender<bool>,
    snooze: watch::Sender<Duration>,
    default_volume: watch::Sender<Option<u8>>,
    kept: watch::Sender<Vec<String>>,
    copy: watch::Sender<CopyOwner>,
    knob: watch::Sender<KnobOf>,
    volume_sent: watch::Sender<Option<u8>>,
    volume_owed: watch::Sender<Option<u8>>,
    turns: Arc<Turns>,
    owner: watch::Sender<AlarmsOwner>,
    tell: Teller,
    news: TellAlarm,
    /// Changes asked on the screen that the alarm was told of.
    edits: u64,
    /// Apart from `telling`: a volume neither replaces an answer nor waits for one.
    telling_volume: Option<JoinHandle<()>>,
    /// The last order to the server, which holds those it waits for. A slow one must not reach
    /// what was started after it.
    telling: Option<Telling>,
    /// Number of the last order: what became of an older one no longer matters.
    order: u64,
    untold_tx: mpsc::UnboundedSender<(u64, Untold)>,
    untold: mpsc::UnboundedReceiver<(u64, Untold)>,
    server: Option<Ipv4Addr>,
    /// Kept while `server` is None, to tell another server from the same one back.
    last_server: Option<Ipv4Addr>,
}

impl Alarm {
    /// Files are read on the blocking pool. An alarm file not read is never written: it may be
    /// from a newer app.
    pub async fn start(
        setup: Setup,
        engine: SyncSender<EngineCommand>,
        ringing: watch::Sender<Option<Ringing>>,
    ) -> Self {
        let path = setup.path.clone();
        let (saved, writable) =
            bounded(setup.start_timeout, "alarm file", move || load_saved(&path))
                .await
                .unwrap_or_else(|| (Saved::default(), false));
        let sound_path = setup.sound.clone();
        let (rates, resample) = (setup.rates.clone(), setup.resample);
        let sound = bounded(setup.sound_timeout, "alarm sound", move || {
            load_sound(sound_path.as_deref(), &rates, resample)
        })
        .await
        .unwrap_or_else(|| built_in_sound(&setup.rates, setup.resample));
        let rtc = match setup.rtc {
            None => {
                tracing::warn!("alarm: no rtc, alarms ring only while the app runs");
                None
            }
            Some(rtc) => {
                let mut rtc = Blocking::new(rtc, READ_TIMEOUT, |r| r.read_time().map(Some));
                match rtc.read().await {
                    Ok(time) => tracing::info!(?time, "rtc: running"),
                    Err(e) => tracing::warn!("rtc: unreadable: {e}"),
                }
                if setup.wake {
                    Some(rtc)
                } else {
                    tracing::warn!("alarm: rtc.wake is off, alarms ring only while the app runs");
                    None
                }
            }
        };
        let (untold_tx, untold) = mpsc::unbounded_channel();
        Self {
            scheduler: Scheduler::new(saved, setup.cfg, setup.tz),
            started: Instant::now(),
            engine,
            unsent_stream: None,
            unsent_local: None,
            sound,
            rtc,
            ringing,
            snoozed: setup.snoozed,
            saves: setup.saves,
            writable,
            upcoming: setup.upcoming,
            alarms: setup.alarms,
            alarms_on: setup.alarms_on,
            snooze: setup.snooze,
            default_volume: setup.default_volume,
            kept: setup.kept,
            copy: setup.copy,
            knob: setup.knob,
            volume_sent: setup.volume_sent,
            volume_owed: setup.volume_owed,
            turns: setup.turns,
            telling_volume: None,
            owner: setup.owner,
            tell: setup.tell,
            news: setup.news,
            edits: 0,
            telling: None,
            order: 0,
            untold_tx,
            untold,
            server: None,
            last_server: None,
        }
    }

    pub async fn run(
        mut self,
        mut inputs: mpsc::Receiver<AlarmInput>,
        mut news: mpsc::UnboundedReceiver<News>,
        mut server: watch::Receiver<Option<Ipv4Addr>>,
        status: Arc<EngineStatus>,
        beats: Arc<AtomicU64>,
        clock: impl Fn() -> SystemTime,
    ) {
        let turns = self.turns.clone();
        self.feed(AlarmInput::Boot, clock()).await;
        let mut ticks = tokio::time::interval(TICK);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut playing = false;
        // Streams counted when the server changed: until the next one, what is heard is left
        // of the server before.
        let mut left: Option<u32> = None;
        let mut stops = status.server_stops.load(Relaxed);
        let mut server_open = true;
        // The controller may connect to a server before the player joins it.
        let mut early: Option<News> = None;
        loop {
            tokio::select! {
                // What a new server says must not be read as said by the one left.
                biased;
                changed = server.changed(), if server_open => match changed {
                    Ok(()) => {
                        self.server = *server.borrow_and_update();
                        let mut said = None;
                        if let Some(ip) = self.server.filter(|ip| self.last_server != Some(*ip)) {
                            self.leave_last_server();
                            if self.last_server.replace(ip).is_some() {
                                left = Some(status.streams.load(Relaxed));
                                playing = false;
                            }
                            said = early.take().filter(|news| news.from == Some(ip));
                            self.feed(AlarmInput::Joined(ip), clock()).await;
                        }
                        let connected = self.server.is_some();
                        self.feed(AlarmInput::Server { connected }, clock()).await;
                        if let Some(News { input, .. }) = said {
                            self.feed(input, clock()).await;
                        }
                    }
                    Err(_) => server_open = false,
                },
                _ = ticks.tick() => {
                    beats.fetch_add(1, Relaxed);
                    let now = clock();
                    let unsent = [self.unsent_stream.take(), self.unsent_local.take()];
                    for cmd in unsent.into_iter().flatten() {
                        self.send(cmd);
                    }
                    // Before the stream state: the stop must be seen while the stream still
                    // counts as playing.
                    let now_stops = status.server_stops.load(Relaxed);
                    if now_stops != stops {
                        stops = now_stops;
                        self.feed(AlarmInput::ServerStop, now).await;
                    }
                    left = left.filter(|n| *n == status.streams.load(Relaxed));
                    let now_playing = left.is_none() && status.stream_audible.load(Relaxed);
                    if now_playing != playing {
                        playing = now_playing;
                        self.feed(AlarmInput::Player { playing }, now).await;
                    }
                    self.feed(AlarmInput::Tick, now).await;
                }
                // Before Stop, which may have been pressed just after.
                points = turns.next() => self.feed(AlarmInput::Turn(points), clock()).await,
                Some(input) = inputs.recv() => self.feed(input, clock()).await,
                Some(News { from, input }) = news.recv() => {
                    self.edits += u64::from(matches!(input, AlarmInput::Changing(_)));
                    if from.is_none() || from == self.last_server {
                        self.feed(input, clock()).await;
                    } else if let AlarmInput::ServerAlarm(alarm) = input {
                        early = alarm.map(|alarm| News {
                            from,
                            input: AlarmInput::ServerAlarm(Some(alarm)),
                        });
                    }
                }
                Some((order, untold)) = self.untold.recv() => {
                    if order == self.order {
                        self.feed(AlarmInput::Untold(untold), clock()).await;
                    }
                }
            }
        }
    }

    async fn feed(&mut self, input: AlarmInput, now: SystemTime) {
        self.scheduler.set_uptime(self.started.elapsed());
        let rang = self.scheduler.is_ringing();
        let snoozed = self.scheduler.is_snoozed();
        let edited = matches!(
            input,
            AlarmInput::Deleted(_)
                | AlarmInput::Accepted(_)
                | AlarmInput::Synced(_)
                | AlarmInput::AlarmsOn(_)
        );
        // The server may ring its own alarm on this player; it ignores this otherwise.
        match &input {
            AlarmInput::Snooze if rang => self.answer(Answer::Snoozed, now),
            AlarmInput::Stop if rang => self.answer(Answer::Stopped, now),
            AlarmInput::Stop if snoozed => self.answer(Answer::SnoozeStopped, now),
            _ => {}
        }
        let gone = if rang {
            Answer::Stopped
        } else {
            Answer::SnoozeStopped
        };
        let gone = self.scheduler.answered(gone, now).filter(|_| edited);
        let mut actions = VecDeque::from(self.step(input, now));
        // The server keeps ringing an alarm deleted or turned off while it rings.
        if let Some(gone) = gone
            && self.scheduler.current_id().is_none()
        {
            self.tell_answer(gone);
        }
        while let Some(action) = actions.pop_front() {
            if let Some(next) = self.act(action).await {
                actions.extend(self.step(next, now));
            }
        }
        // Only a moved deadline wakes the screen, not every tick.
        let upcoming = self.scheduler.upcoming(now);
        self.upcoming.send_if_modified(|current| {
            let changed = *current != upcoming;
            if changed {
                *current = upcoming;
            }
            changed
        });
        // Published before the list: otherwise alarms held off by the switch show as on for a
        // moment.
        let on = self.scheduler.alarms_on();
        self.alarms_on
            .send_if_modified(|current| std::mem::replace(current, on) != on);
        let alarms = self.scheduler.alarms();
        self.alarms.send_if_modified(|current| {
            let changed = current.as_slice() != alarms;
            if changed {
                *current = alarms.to_vec();
            }
            changed
        });
        // After the list: its rows must not take a change while they are those of another
        // server.
        let owner = AlarmsOwner::from(&*self.copy.borrow());
        self.owner
            .send_if_modified(|current| std::mem::replace(current, owner.clone()) != owner);
        let snooze = self.scheduler.snooze_duration();
        self.snooze
            .send_if_modified(|current| std::mem::replace(current, snooze) != snooze);
        let volume = self.scheduler.default_volume();
        self.default_volume
            .send_if_modified(|current| std::mem::replace(current, volume) != volume);
    }

    fn answer(&mut self, answer: Answer, now: SystemTime) {
        if let Some(untold) = self.scheduler.answered(answer, now) {
            self.tell_answer(untold);
        }
    }

    /// What plays for a stopped alarm ends here without waiting for the server. The engine drops
    /// the stream rather than pausing it: a pause leaves alone a stream that is still filling,
    /// and what is buffered could play later.
    fn tell_answer(&mut self, untold: Untold) {
        self.owe_missed();
        let untold = self.scheduler.telling(untold);
        if self.scheduler.standing() != Standing::Usual {
            self.scheduler.owe(untold);
            return;
        }
        if untold.answer == Answer::Stopped {
            self.send(PlayerCommand::Stop);
        }
        self.tell_server(untold.answer.into(), Some(untold));
    }

    fn owe_missed(&mut self) {
        // An order that is over says so in the queue only: its end may be old news.
        self.telling.take_if(|t| t.order.is_finished());
        while let Ok((order, missed)) = self.untold.try_recv() {
            if order == self.order {
                self.scheduler.owe(missed);
            }
        }
    }

    /// A snooze and the end of a snooze wait for the order before them, which they complete:
    /// without its pause or its snooze, the server would play on. Another order replaces it.
    fn tell_server(&mut self, told: Told, untold: Option<Untold>) {
        let before = match told {
            Told::Snoozed | Told::SnoozeStopped => self.telling.take(),
            Told::Stopped | Told::Pause | Told::Volume(_) | Told::TurnedOff(_) => None,
        };
        self.drop_telling();
        let Some(ip) = self.server else {
            if let Some(untold) = untold {
                self.scheduler.owe(untold);
            }
            return;
        };
        let (order, failed) = (self.order, self.untold_tx.clone());
        let teller = self.tell.clone();
        let missed = before.as_ref().and_then(|t| t.untold);
        let kept = untold.map(|u| missed.map_or(u, |missed| u.over(missed)));
        let order_sent = tokio::spawn(async move {
            let mut untold = untold;
            if let Some(mut before) = before
                && let Ok(Some(missed)) = (&mut before.order).await
            {
                untold = untold.map(|u| u.over(missed));
            }
            let told = untold.map_or(told, |u| u.answer.into());
            match tokio::time::timeout(TELL_TIMEOUT, teller(ip, told.clone())).await {
                Ok(Ok(())) => return None,
                Ok(Err(e)) => tracing::warn!("alarm: server not told {told:?}: {e}"),
                Err(_) => {
                    tracing::warn!("alarm: server not told {told:?} within {TELL_TIMEOUT:?}");
                }
            }
            if let Some(untold) = &mut untold {
                untold.tries += 1;
                // The alarm only stops with the app.
                let _ = failed.send((order, *untold));
            }
            untold
        });
        self.telling = Some(Telling {
            order: order_sent,
            untold: kept,
        });
    }

    fn tell_volume(&mut self, volume: u8) {
        self.drop_volume();
        let Some(ip) = self.server else {
            return;
        };
        let teller = self.tell.clone();
        self.telling_volume = Some(tokio::spawn(async move {
            match tokio::time::timeout(TELL_TIMEOUT, teller(ip, Told::Volume(volume))).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => tracing::warn!("alarm: volume {volume} not set: {e}"),
                Err(_) => tracing::warn!("alarm: volume {volume} not set within {TELL_TIMEOUT:?}"),
            }
        }));
    }

    /// Neither replaces an answer nor waits for one, and always says what became of it: the
    /// scheduler sends no other meanwhile.
    fn turn_off(&self, id: String) {
        let (server, seen) = (self.server, self.edits);
        let (teller, news) = (self.tell.clone(), self.news.clone());
        tokio::spawn(async move {
            let outcome = match (server, news.edits.turn_after(seen).await) {
                (Some(ip), Some(_turn)) => {
                    let told = teller(ip, Told::TurnedOff(id.clone()));
                    match tokio::time::timeout(TELL_TIMEOUT, told).await {
                        Ok(Ok(())) => TurnOff::Done,
                        Ok(Err(e)) => {
                            tracing::info!(id, "alarm: not turned off on the server: {e}");
                            TurnOff::Failed
                        }
                        Err(_) => {
                            tracing::info!(id, "alarm: not turned off within {TELL_TIMEOUT:?}");
                            TurnOff::Failed
                        }
                    }
                }
                _ => TurnOff::Skipped,
            };
            // As a change: a list read before it still has the alarm on.
            news.changed(AlarmInput::TurnedOff { id, outcome });
            // A server that just started may refuse for a while: the next try is left to the
            // periodic list.
            if outcome != TurnOff::Failed {
                news.resync();
            }
        });
    }

    fn drop_volume(&mut self) {
        if let Some(order) = self.telling_volume.take() {
            order.abort();
        }
    }

    /// What was meant for the server left must not reach another one: it is owed to the first
    /// again. The local sound is ours: its commands stay.
    fn leave_last_server(&mut self) {
        self.owe_missed();
        if let Some(untold) = self.telling.as_ref().and_then(|t| t.untold) {
            let untold = self.scheduler.telling(untold);
            self.scheduler.owe(untold);
        }
        self.drop_telling();
        self.drop_volume();
        self.unsent_stream = None;
    }

    fn drop_telling(&mut self) {
        self.telling = None;
        self.order += 1;
    }

    fn publish_ring(&self) {
        let ringing = self.scheduler.ringing();
        self.ringing.send_if_modified(|current| {
            let changed = *current != ringing;
            if changed {
                *current = ringing;
            }
            changed
        });
    }

    fn publish_snooze(&self) {
        let snoozed = self.scheduler.snooze_end();
        self.snoozed
            .send_if_modified(|current| std::mem::replace(current, snoozed) != snoozed);
    }

    /// The ring and the ids to keep are published before the actions are run: a slow RTC must
    /// hold neither the screen nor a command that would replace the alarm that rings. The sound
    /// of a ring changes without any [`AlarmAction::Ringing`].
    fn step(&mut self, input: AlarmInput, now: SystemTime) -> Vec<AlarmAction> {
        let actions = self.scheduler.on_input(input, now);
        // The ring screen covers the clock: what the snooze puts there changes under it.
        if self.scheduler.is_ringing() {
            self.publish_ring();
            self.publish_snooze();
        } else {
            self.publish_snooze();
            self.publish_ring();
        }
        // Before the owner: who reads that the knob is back to the music finds its volume.
        let owed = self.scheduler.volume_owed();
        self.volume_owed
            .send_if_modified(|current| std::mem::replace(current, owed) != owed);
        let knob = self.scheduler.knob();
        self.knob
            .send_if_modified(|current| std::mem::replace(current, knob) != knob);
        let sent = self.scheduler.volume_on_its_way();
        self.volume_sent
            .send_if_modified(|current| std::mem::replace(current, sent) != sent);
        let kept = self.scheduler.kept_ids(now);
        self.kept.send_if_modified(|current| {
            let changed = *current != kept;
            if changed {
                *current = kept;
            }
            changed
        });
        let copy = CopyOwner {
            usual: self.scheduler.usual().cloned(),
            at: (self.scheduler.standing() == Standing::Usual)
                .then_some(self.last_server)
                .flatten(),
            away: self.scheduler.absent().is_some(),
            listed: self.scheduler.listed(),
        };
        self.copy
            .send_if_modified(|current| std::mem::replace(current, copy.clone()) != copy);
        actions
    }

    async fn act(&mut self, action: AlarmAction) -> Option<AlarmInput> {
        match action {
            AlarmAction::PlayLocal { volume } => {
                tracing::info!(volume, "alarm: local sound");
                self.send(PlayerCommand::PlayLocal(LocalSound {
                    gain: alarm_gain(volume),
                    ..self.sound.clone()
                }));
            }
            AlarmAction::LocalVolume { volume } => self.send_local_volume(alarm_gain(volume)),
            AlarmAction::ServerVolume { volume } => {
                tracing::info!(volume, "alarm: volume set on the server");
                self.tell_volume(volume);
            }
            AlarmAction::TurnOff(id) => self.turn_off(id),
            AlarmAction::StopLocal => self.send(PlayerCommand::StopLocal),
            // The engine too: without the server, or before it answers, what is buffered would
            // play again once the ring is answered.
            AlarmAction::PauseStream => {
                self.send(PlayerCommand::Pause);
                // Not one that did not say who it is: a pause would stop the alarm of the usual
                // server.
                if self.scheduler.standing() == Standing::Unknown {
                    return None;
                }
                self.tell_server(Told::Pause, None);
            }
            AlarmAction::DropStream => self.send(PlayerCommand::Discard),
            // Comes before the `PauseStream` of the same ring, which is then told.
            AlarmAction::Ringing(on) => {
                tracing::info!(on, "alarm: ringing");
                if on {
                    self.drop_telling();
                    // A stop of the ring before would cut the music of this one.
                    self.unsent_stream = None;
                }
            }
            AlarmAction::Tell(untold) => self.tell_answer(untold),
            AlarmAction::SetRtcWake(at) => {
                return self.rtc_call(move |r| r.set_wake(at).map(|()| None)).await;
            }
            AlarmAction::ClearRtcWake => {
                return self.rtc_call(|r| r.clear_wake().map(|()| None)).await;
            }
            AlarmAction::Persist => self.persist(),
        }
        None
    }

    /// The only place kept for the local sound holds its start or its stop, which count more
    /// than a volume: a start not sent yet takes the new one.
    fn send_local_volume(&mut self, gain: Gain) {
        match &mut self.unsent_local {
            Some(PlayerCommand::PlayLocal(sound)) => sound.gain = gain,
            Some(PlayerCommand::StopLocal) => {}
            _ => self.send(PlayerCommand::LocalVolume(gain)),
        }
    }

    fn send(&mut self, cmd: PlayerCommand) {
        // The local sound covers the stream, whose own command must come first.
        if self.unsent_stream.is_some() && matches!(cmd, PlayerCommand::StopLocal) {
            self.unsent_local = Some(cmd);
            return;
        }
        let unsent = match cmd {
            PlayerCommand::PlayLocal(_)
            | PlayerCommand::LocalVolume(_)
            | PlayerCommand::StopLocal => &mut self.unsent_local,
            _ => &mut self.unsent_stream,
        };
        match self.engine.try_send(EngineCommand::Player(cmd)) {
            Ok(()) => *unsent = None,
            Err(TrySendError::Full(EngineCommand::Player(cmd))) => {
                tracing::warn!("alarm: engine busy, {cmd:?} sent again in {TICK:?}");
                *unsent = Some(cmd);
            }
            Err(e) => tracing::error!("alarm: engine gone: {e}"),
        }
    }

    async fn rtc_call(
        &mut self,
        op: impl FnOnce(&mut Box<dyn Rtc>) -> io::Result<Option<SystemTime>> + Send + 'static,
    ) -> Option<AlarmInput> {
        let rtc = self.rtc.as_mut()?;
        match rtc.run(op).await {
            Ok(_) => None,
            Err(e) => {
                tracing::warn!("alarm: rtc not armed: {e}");
                Some(AlarmInput::RtcFailed)
            }
        }
    }

    fn persist(&mut self) {
        if !self.writable {
            return;
        }
        self.saves.send_replace(Some(self.scheduler.saved()));
    }
}

#[cfg(test)]
mod tests;
