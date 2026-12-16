//! The local alarm: feeds the scheduler with the clock, the player, the server and the buttons,
//! and carries out what it decides. Rules: `docs/software/alarm.md`.

use std::collections::VecDeque;
use std::future::Future;
use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{SyncSender, TrySendError};
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use melosik_alarm::{
    AlarmAction, AlarmConfig, AlarmInput, FILE_VERSION, LocalAlarm, Saved, Scheduler,
};
use melosik_config::{Config, store};
use melosik_core::{
    ButtonId, Gain, HalEvent, LmsAction, LmsAlarm, LocalSound, Mac, PlayerCommand, UiCommand,
};
use melosik_hal::{InputSource, OutputFormat, Rtc};
use melosik_lms::Client;
use melosik_lms::client::Reply;
use melosik_net::HyperTransport;
use melosik_player::{EngineCommand, EngineStatus, beeps, decode_sound};
use serde::Deserialize;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::{Blocking, READ_TIMEOUT};

/// Under `paths.data_dir`.
pub const FILE: &str = "alarms.toml";
/// Also the longest delay before a change of the system clock or of the player is noticed.
pub const TICK: Duration = Duration::from_secs(1);
/// Alarms edited on the server are picked up within this, or at the next connection.
pub const SYNC_PERIOD: Duration = Duration::from_secs(60);
const SYNC_TIMEOUT: Duration = Duration::from_secs(10);
/// From silence to the alarm volume.
pub const RAMP: Duration = Duration::from_secs(20);
/// The sound stays in RAM for the whole run, looped: 10 s of 48 kHz stereo, 3.84 MB.
pub const MAX_SOUND_SAMPLES: usize = 10 * 48_000 * 2;
/// Enough for `MAX_SOUND_SAMPLES` of 24-bit WAV; a longer file is cut.
const MAX_SOUND_BYTES: u64 = 4 << 20;
/// The rate most outputs take without resampling, which the engine does not do.
pub const BUILT_IN_RATE: u32 = 44_100;

pub struct AlarmLink {
    pub engine: SyncSender<EngineCommand>,
    pub status: Arc<EngineStatus>,
    /// The server's address while it is connected.
    pub server: watch::Receiver<Option<Ipv4Addr>>,
}

pub struct AlarmHandle {
    /// Snooze and Stop, from the buttons or the screen.
    pub inputs: mpsc::Sender<AlarmInput>,
    pub ringing: watch::Receiver<bool>,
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
    let (inputs, received) = mpsc::channel(16);
    let (ringing, rung) = watch::channel(false);
    let port = config.server.http_port;
    tasks.spawn(sync(
        link.server.clone(),
        move |ip| fetch_alarms(ip, port, mac),
        inputs.clone(),
    ));
    let setup = Setup {
        path: config.paths.data_dir.join(FILE),
        sound: config.alarm.sound.clone(),
        cfg: alarm_config(&config.alarm),
        rtc,
        wake: config.rtc.as_ref().is_some_and(|r| r.wake),
        tz: system_zone(),
    };
    tasks.spawn(async move {
        let alarm = Alarm::start(setup, link.engine, ringing).await;
        alarm
            .run(received, link.server, link.status, SystemTime::now)
            .await;
    });
    AlarmHandle {
        inputs,
        ringing: rung,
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

/// Read once: a change of time zone is taken at the next start.
fn system_zone() -> TimeZone {
    TimeZone::try_system().unwrap_or_else(|e| {
        tracing::error!("alarm: no system time zone ({e}); alarms use UTC");
        TimeZone::UTC
    })
}

/// The snooze bar snoozes; the standby button stops a ring and is a no-op for the alarm
/// otherwise.
pub fn from_event(event: &HalEvent) -> Option<AlarmInput> {
    match event {
        HalEvent::Button {
            id: ButtonId::Snooze,
            pressed: true,
        } => Some(AlarmInput::Snooze),
        HalEvent::Button {
            id: ButtonId::Standby,
            pressed: true,
        } => Some(AlarmInput::Stop),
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
pub async fn buttons(inputs: Vec<Box<dyn InputSource>>, alarm: mpsc::Sender<AlarmInput>) {
    crate::watch(inputs, move |event| {
        tracing::debug!(?event, "input");
        if let Some(input) = from_event(&event)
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

/// The beeps of [`beeps`], which need no file.
pub fn built_in_sound() -> LocalSound {
    LocalSound {
        rate: BUILT_IN_RATE,
        channels: 2,
        samples: beeps(OutputFormat {
            rate: BUILT_IN_RATE,
            channels: 2,
        }),
        gain: Gain::UNITY,
        ramp: RAMP,
    }
}

/// The configured sound, or the built-in one when there is none or it cannot be used.
pub fn load_sound(path: Option<&Path>) -> LocalSound {
    let Some(path) = path else {
        return built_in_sound();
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
        Ok((format, samples)) => LocalSound {
            rate: format.rate,
            channels: format.channels,
            samples,
            gain: Gain::UNITY,
            ramp: RAMP,
        },
        Err(e) => {
            tracing::error!("alarm.sound {}: {e}; built-in sound used", path.display());
            built_in_sound()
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

/// Reads the alarms of the connected server at each connection and every [`SYNC_PERIOD`].
/// Logs only when the reads start or stop failing.
pub async fn sync<F, Fut>(
    mut server: watch::Receiver<Option<Ipv4Addr>>,
    fetch: F,
    inputs: mpsc::Sender<AlarmInput>,
) where
    F: Fn(Ipv4Addr) -> Fut,
    Fut: Future<Output = Result<Vec<LmsAlarm>, String>>,
{
    let mut failing = false;
    loop {
        let Ok(ip) = server.wait_for(Option::is_some).await.map(|ip| *ip) else {
            return;
        };
        let Some(ip) = ip else { continue };
        match fetch(ip).await {
            Ok(alarms) => {
                if failing {
                    tracing::info!("alarm: server alarms readable again");
                    failing = false;
                }
                let alarms = alarms.iter().map(LocalAlarm::from).collect();
                if inputs.send(AlarmInput::Synced(alarms)).await.is_err() {
                    return;
                }
            }
            Err(e) if !failing => {
                tracing::warn!("alarm: cannot read the server alarms: {e}");
                failing = true;
            }
            Err(_) => {}
        }
        tokio::select! {
            () = tokio::time::sleep(SYNC_PERIOD) => {}
            changed = server.changed() => if changed.is_err() { return },
        }
    }
}

pub async fn fetch_alarms(ip: Ipv4Addr, port: u16, mac: Mac) -> Result<Vec<LmsAlarm>, String> {
    let client = Client::new(
        HyperTransport::new(&ip.to_string(), port, SYNC_TIMEOUT),
        mac,
    );
    match client.perform(&LmsAction::Alarms).await {
        Ok(Reply::Alarms(alarms)) => Ok(alarms),
        Ok(other) => Err(format!("unexpected reply {other:?}")),
        Err(e) => Err(e.to_string()),
    }
}

pub struct Setup {
    pub path: PathBuf,
    pub sound: Option<PathBuf>,
    pub cfg: AlarmConfig,
    pub rtc: Option<Box<dyn Rtc>>,
    /// The config asks to arm the RTC.
    pub wake: bool,
    pub tz: TimeZone,
}

type RtcCell = Blocking<Box<dyn Rtc>, Option<SystemTime>>;

pub struct Alarm {
    scheduler: Scheduler,
    engine: SyncSender<EngineCommand>,
    /// The last command the engine queue refused, sent again at the next tick: only the latest
    /// start or stop matters.
    unsent: Option<PlayerCommand>,
    sound: LocalSound,
    rtc: Option<RtcCell>,
    ringing: watch::Sender<bool>,
    path: PathBuf,
    writable: bool,
}

impl Alarm {
    /// Files are read on the blocking pool.
    pub async fn start(
        setup: Setup,
        engine: SyncSender<EngineCommand>,
        ringing: watch::Sender<bool>,
    ) -> Self {
        let path = setup.path.clone();
        let sound_path = setup.sound.clone();
        let loaded = tokio::task::spawn_blocking(move || {
            let (saved, writable) = load_saved(&path);
            (saved, writable, load_sound(sound_path.as_deref()))
        })
        .await;
        let (saved, writable, sound) = loaded.unwrap_or_else(|e| {
            tracing::error!("alarm: loading failed: {e}; no saved alarm, built-in sound");
            (Saved::default(), false, built_in_sound())
        });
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
        Self {
            scheduler: Scheduler::new(saved, setup.cfg, setup.tz),
            engine,
            unsent: None,
            sound,
            rtc,
            ringing,
            path: setup.path,
            writable,
        }
    }

    pub async fn run(
        mut self,
        mut inputs: mpsc::Receiver<AlarmInput>,
        mut server: watch::Receiver<Option<Ipv4Addr>>,
        status: Arc<EngineStatus>,
        clock: impl Fn() -> SystemTime,
    ) {
        self.feed(AlarmInput::Boot, clock()).await;
        let mut ticks = tokio::time::interval(TICK);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut playing = false;
        let mut server_open = true;
        loop {
            tokio::select! {
                _ = ticks.tick() => {
                    let now = clock();
                    if let Some(cmd) = self.unsent.take() {
                        self.send(cmd);
                    }
                    let now_playing = status.stream_playing.load(Relaxed);
                    if now_playing != playing {
                        playing = now_playing;
                        self.feed(AlarmInput::Player { playing }, now).await;
                    }
                    self.feed(AlarmInput::Tick, now).await;
                }
                Some(input) = inputs.recv() => self.feed(input, clock()).await,
                changed = server.changed(), if server_open => match changed {
                    Ok(()) => {
                        let connected = server.borrow_and_update().is_some();
                        self.feed(AlarmInput::Server { connected }, clock()).await;
                    }
                    Err(_) => server_open = false,
                },
            }
        }
    }

    async fn feed(&mut self, input: AlarmInput, now: SystemTime) {
        let mut actions = VecDeque::from(self.scheduler.on_input(input, now));
        while let Some(action) = actions.pop_front() {
            if let Some(next) = self.act(action).await {
                actions.extend(self.scheduler.on_input(next, now));
            }
        }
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
            AlarmAction::StopLocal => self.send(PlayerCommand::StopLocal),
            AlarmAction::Ringing(on) => {
                tracing::info!(on, "alarm: ringing");
                self.ringing.send_replace(on);
            }
            AlarmAction::SetRtcWake(at) => {
                return self.rtc_call(move |r| r.set_wake(at).map(|()| None)).await;
            }
            AlarmAction::ClearRtcWake => {
                return self.rtc_call(|r| r.clear_wake().map(|()| None)).await;
            }
            AlarmAction::Persist => self.persist().await,
        }
        None
    }

    fn send(&mut self, cmd: PlayerCommand) {
        match self.engine.try_send(EngineCommand::Player(cmd)) {
            Ok(()) => {}
            Err(TrySendError::Full(EngineCommand::Player(cmd))) => {
                tracing::warn!("alarm: engine busy, {cmd:?} sent again in {TICK:?}");
                self.unsent = Some(cmd);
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

    async fn persist(&mut self) {
        if !self.writable {
            return;
        }
        let path = self.path.clone();
        let saved = self.scheduler.saved();
        let written = tokio::task::spawn_blocking(move || {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            store::save(&path, &saved)
        })
        .await;
        match written {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::error!("alarm: cannot save {}: {e}", self.path.display()),
            Err(e) => tracing::error!("alarm: saving failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests;
