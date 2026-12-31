//! The player: the engine on its own thread, the SlimProto link and its helpers on the io
//! runtime.

use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::Duration;

use melosik_config::{Audio, Config, Equalizer, FilterKind, Resample};
use melosik_core::{NextSearch, PlayerEvent, PlayerIdentity, ServerTarget};
use melosik_net::{PlayerLink, SlimprotoConfig, run_slimproto};
use melosik_player::{
    Engine, EngineCommand, EngineConfig, EngineStatus, EqConfig, EqFilter, EqKind, EqLimiter,
    KnobGain, PlayerInfo, Session,
};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::identity::{self, Stored};
use crate::milestones::{LMS_CONNECTED, Milestones};
use crate::output::{self, Output};
use crate::watchdog::{PERIOD, SHORT_START, START_LIMIT};

/// Commands queued for the engine: a burst of strm and volume frames fits.
pub const COMMANDS: usize = 32;
/// Engine events waiting for the io thread; past this the engine drops and counts them.
pub const EVENTS: usize = 64;

/// CPU time the real-time audio thread may take without blocking: it waits in ALSA at every
/// period, so half a second without a wait only happens in a loop. Past it, `SIGXCPU` ends the
/// process.
pub const RT_CPU_LIMIT: Duration = Duration::from_millis(500);

/// Name of the environment variable that injects a fault, for the supervision tests.
pub const FAULT_VAR: &str = "MELOSIK_FAULT";

/// A fault injected at start, so that the exit on a stalled thread is tested on the real
/// binary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Fault {
    #[default]
    None,
    /// The audio thread parks instead of running the engine.
    StallAudio,
    /// The audio thread spins on the CPU and keeps beating: only the real-time CPU limit
    /// stops it.
    SpinAudio,
    /// An io task panics.
    PanicIo,
    /// An io task panics on SIGUSR1, once a test has seen the state it wants to break.
    PanicIoOnSignal,
    /// The start gets [`SHORT_START`] instead of its real limit, too long for a test.
    ShortStart,
    /// A new version is confirmed within [`crate::healthy::SHORT_CONFIRM`] instead of its real
    /// window and hold.
    ShortConfirm,
    /// The language is changed behind the back of the saver: only a stop writes it.
    UnsavedSetting,
}

impl Fault {
    /// Warns on any value: a fault left in a service environment must show in the logs.
    pub fn parse(value: Option<&str>) -> Self {
        let fault = match value {
            None => return Self::None,
            Some("stall-audio") => Self::StallAudio,
            Some("panic-io") => Self::PanicIo,
            Some("panic-io-on-signal") => Self::PanicIoOnSignal,
            Some("spin-audio") => Self::SpinAudio,
            Some("short-start") => Self::ShortStart,
            Some("short-confirm") => Self::ShortConfirm,
            Some("unsaved-setting") => Self::UnsavedSetting,
            Some(other) => {
                tracing::warn!("{FAULT_VAR}={other:?} is not a known fault; ignored");
                return Self::None;
            }
        };
        tracing::warn!("{FAULT_VAR}: test fault {fault:?} injected");
        fault
    }

    pub fn start_limit(self) -> Duration {
        match self {
            Self::ShortStart => SHORT_START,
            _ => START_LIMIT,
        }
    }
}

/// The engine side handed to the SlimProto link.
pub struct EngineLink {
    pub commands: SyncSender<EngineCommand>,
    pub events: mpsc::Receiver<PlayerEvent>,
    pub status: Arc<EngineStatus>,
}

fn equalizer(eq: Option<&Equalizer>) -> EqConfig {
    let Some(eq) = eq else {
        return EqConfig::default();
    };
    let kind = |k| match k {
        FilterKind::Lowpass => EqKind::Lowpass,
        FilterKind::Highpass => EqKind::Highpass,
        FilterKind::Peaking => EqKind::Peaking,
        FilterKind::Lowshelf => EqKind::Lowshelf,
        FilterKind::Highshelf => EqKind::Highshelf,
        FilterKind::Notch => EqKind::Notch,
    };
    EqConfig {
        filters: eq
            .filters
            .iter()
            .map(|f| EqFilter {
                kind: kind(f.kind),
                freq_hz: f.freq_hz,
                q: f.q,
                gain_db: f.gain_db,
            })
            .collect(),
        preamp_db: eq.preamp_db,
        limiter: eq.limiter.as_ref().map(|l| EqLimiter {
            threshold_db: l.threshold_db,
            release_ms: l.release_ms,
        }),
    }
}

fn engine_config(audio: &Audio, eq: Option<&Equalizer>) -> EngineConfig {
    EngineConfig {
        output_buffer_bytes: audio.output_buffer_kb as usize * 1024,
        rates: audio.rates.clone().unwrap_or_default(),
        close_idle: audio
            .close_idle_s
            .filter(|s| *s > 0)
            .map(|s| Duration::from_secs(s.into())),
        resample: audio.resample == Resample::Auto,
        output_delay_ms: audio.output_delay_ms,
        eq: equalizer(eq),
        ..EngineConfig::default()
    }
}

/// Starts the engine thread and the thread that moves its events to the io runtime.
pub fn start_engine(
    out: Output,
    audio: &Audio,
    eq: Option<&Equalizer>,
    fault: Fault,
) -> io::Result<EngineLink> {
    let status = Arc::new(EngineStatus::default());
    let (commands, rx) = sync_channel(COMMANDS);
    let (events_tx, events_rx) = sync_channel(EVENTS);
    let cfg = engine_config(audio, eq);
    let priority = audio.realtime_priority;
    let beats = status.clone();
    let engine = Engine::new(out, cfg, status.clone(), events_tx);
    std::thread::Builder::new()
        .name("melosik-audio".into())
        .spawn(move || {
            if let Err(e) = melosik_linux::system::limit_realtime_cpu(RT_CPU_LIMIT) {
                tracing::warn!("audio thread: real-time CPU limit not set: {e}");
            }
            if let Some(priority) = priority {
                realtime(priority, melosik_linux::system::set_realtime);
            }
            if fault == Fault::StallAudio {
                loop {
                    std::thread::park();
                }
            }
            if fault == Fault::SpinAudio {
                loop {
                    beats.beats.fetch_add(1, Relaxed);
                }
            }
            engine.run(&rx);
        })?;
    let (tx, events) = mpsc::channel(EVENTS);
    // The engine only try_sends into its bounded queue; the blocking send happens here, on a
    // thread of its own, so a slow io thread never holds the audio thread.
    std::thread::Builder::new()
        .name("melosik-audio-events".into())
        .spawn(move || forward(&events_rx, &tx))?;
    Ok(EngineLink {
        commands,
        events,
        status,
    })
}

fn forward(from: &Receiver<PlayerEvent>, to: &mpsc::Sender<PlayerEvent>) {
    for event in from {
        if to.blocking_send(event).is_err() {
            return;
        }
    }
}

/// Without `CAP_SYS_NICE` the thread keeps the normal scheduling: audio still plays, with
/// more risk of underruns under load.
pub fn realtime(priority: u8, set: impl FnOnce(u8) -> io::Result<()>) {
    match set(priority) {
        Ok(()) => tracing::info!(priority, "audio thread: SCHED_FIFO"),
        Err(e) => tracing::warn!(
            "audio.realtime_priority {priority}: {e}; the audio thread keeps the normal scheduling"
        ),
    }
}

/// What the io tasks tell the rest of the app.
pub struct IoLinks {
    /// Read by the watchdog.
    pub beats: Arc<AtomicU64>,
    /// Address of the server the player joined.
    pub server: watch::Receiver<Option<Ipv4Addr>>,
    /// Where the knob is heard ahead of the server.
    pub gain: KnobGain,
    /// Follows a rename, from LMS or from the screen.
    pub player_name: watch::Receiver<String>,
    /// Renames the player, connected or not.
    pub rename: watch::Sender<String>,
    /// The last name is not on disk.
    pub name_lost: watch::Receiver<bool>,
    /// Ends the wait of the player link: it searches for a server, or tries its own, at once.
    /// Nothing happens while it is up or connecting.
    pub search_again: watch::Sender<()>,
    /// The next search of a player that found no server.
    pub next_search: watch::Receiver<Option<NextSearch>>,
}

/// Spawns the SlimProto link, the name keeper, the milestone of the first server answer and
/// the io beat.
pub fn spawn_io(
    tasks: &mut JoinSet<()>,
    config: &Config,
    identity: &PlayerIdentity,
    stored: Stored,
    engine: EngineLink,
    target: watch::Receiver<ServerTarget>,
    milestones: Arc<Milestones>,
) -> IoLinks {
    let ring = config.audio.stream_buffer_kb as usize * 1024;
    let host = target.borrow().address.clone().map(|a| a.host);
    let slimproto = SlimprotoConfig::new(host, config.server.slimproto_port, ring);
    let info = PlayerInfo {
        mac: identity.mac,
        name: identity.name.clone(),
        max_rate: output::max_rate(&config.audio),
    };
    let gain = KnobGain::new(engine.commands.clone());
    let session =
        Session::new(info, engine.status.clone(), milestones.started()).with_gain(gain.clone());
    let (name, names) = watch::channel(identity.name.clone());
    let (rename, asked) = watch::channel(identity.name.clone());
    let (connected, mut is_connected) = watch::channel(None);
    let server = is_connected.clone();
    let player_name = names.clone();
    let (lost, name_lost) = watch::channel(false);
    let to_keep = asked.clone();
    let (search_again, asked_again) = watch::channel(());
    let (search, next_search) = watch::channel(None);
    let link = PlayerLink {
        engine: engine.commands,
        events: engine.events,
        status: engine.status,
        rename: asked,
        name,
        connected,
        target,
        search_again: asked_again,
        search,
    };
    tasks.spawn(run_slimproto(slimproto, session, link));
    let data_dir: PathBuf = config.paths.data_dir.clone();
    tasks.spawn(identity::keep_name(
        data_dir,
        stored,
        identity.name.clone(),
        names,
        to_keep,
        lost,
    ));
    tasks.spawn(async move {
        if is_connected.wait_for(Option::is_some).await.is_ok() {
            milestones.reach(LMS_CONNECTED);
        }
    });
    let beats = Arc::new(AtomicU64::new(0));
    tasks.spawn(beat(beats.clone()));
    IoLinks {
        beats,
        server,
        gain,
        player_name,
        rename,
        name_lost,
        search_again,
        next_search,
    }
}

/// Bumped by the io thread for the watchdog: it stops when a task blocks the thread.
pub async fn beat(beats: Arc<AtomicU64>) {
    let mut ticks = tokio::time::interval(PERIOD);
    loop {
        ticks.tick().await;
        beats.fetch_add(1, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use melosik_core::{Gain, LocalSound, Mac, PlayerCommand, ServerAddress};
    use melosik_linux::file_output::NullOutput;
    use melosik_testkit::fake::MemoryOutput;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::tests::logged;

    #[test]
    fn faults_are_named_by_the_environment() {
        let (fault, log) = logged(|| Fault::parse(None));
        assert_eq!(fault, Fault::None);
        assert!(log.is_empty(), "{log}");
        assert_eq!(Fault::parse(Some("stall-audio")), Fault::StallAudio);
        assert_eq!(Fault::parse(Some("panic-io")), Fault::PanicIo);
        let on_signal = Fault::parse(Some("panic-io-on-signal"));
        assert_eq!(on_signal, Fault::PanicIoOnSignal);
        assert_eq!(Fault::parse(Some("short-start")), Fault::ShortStart);
        assert_eq!(Fault::ShortStart.start_limit(), SHORT_START);
        assert_eq!(Fault::parse(Some("short-confirm")), Fault::ShortConfirm);
        assert_eq!(Fault::None.start_limit(), START_LIMIT);
        let (fault, log) = logged(|| Fault::parse(Some("spin-audio")));
        assert_eq!(fault, Fault::SpinAudio);
        assert!(
            log.contains("WARN") && log.contains("SpinAudio injected"),
            "{log}"
        );
        let (fault, log) = logged(|| Fault::parse(Some("other")));
        assert_eq!(fault, Fault::None);
        assert!(
            log.contains("WARN") && log.contains("\"other\" is not a known fault"),
            "{log}"
        );
    }

    #[test]
    fn a_refused_realtime_priority_is_a_warning() {
        let ((), log) = logged(|| realtime(0, melosik_linux::system::set_realtime));
        assert!(log.contains("WARN"), "{log}");
        assert!(log.contains("audio.realtime_priority 0"), "{log}");
        let ((), log) = logged(|| realtime(50, |_| Ok(())));
        assert!(log.contains("INFO") && log.contains("SCHED_FIFO"), "{log}");
    }

    #[test]
    fn the_engine_takes_the_audio_settings() {
        let cfg = engine_config(&Audio::default(), None);
        assert!(cfg.rates.is_empty());
        assert_eq!(cfg.close_idle, None);
        assert!(cfg.resample);
        assert_eq!(cfg.output_delay_ms, 0);
        let audio = Audio {
            rates: Some(vec![48_000, 96_000]),
            output_buffer_kb: 64,
            close_idle_s: Some(30),
            output_delay_ms: 8,
            ..Audio::default()
        };
        let cfg = engine_config(&audio, None);
        assert_eq!(cfg.rates, [48_000, 96_000]);
        assert_eq!(cfg.output_buffer_bytes, 64 * 1024);
        assert_eq!(cfg.close_idle, Some(Duration::from_secs(30)));
        assert_eq!(cfg.output_delay_ms, 8);
        let zero = Audio {
            close_idle_s: Some(0),
            resample: Resample::Off,
            ..Audio::default()
        };
        let zero = engine_config(&zero, None);
        assert_eq!((zero.close_idle, zero.resample), (None, false));
        assert_eq!(zero.eq, EqConfig::default());
    }

    fn parsed(text: &str) -> Config {
        let env = melosik_config::Env {
            home: Some("/home/user".into()),
            ..melosik_config::Env::default()
        };
        melosik_config::parse(text, None, &env).unwrap()
    }

    #[test]
    fn the_engine_takes_the_equalizer_settings() {
        let config = parsed(
            r#"
            version = 1
            [eq]
            preamp_db = -3.0
            filters = [
              { type = "lowpass", freq_hz = 100.0, q = 0.5, gain_db = 1.0 },
              { type = "highpass", freq_hz = 200.0, q = 0.6, gain_db = 2.0 },
              { type = "peaking", freq_hz = 300.0, q = 0.7, gain_db = 3.0 },
              { type = "lowshelf", freq_hz = 400.0, q = 0.8, gain_db = 4.0 },
              { type = "highshelf", freq_hz = 500.0, q = 0.9, gain_db = 5.0 },
              { type = "notch", freq_hz = 600.0, q = 1.0, gain_db = 6.0 },
            ]
            "#,
        );
        let kinds = [
            EqKind::Lowpass,
            EqKind::Highpass,
            EqKind::Peaking,
            EqKind::Lowshelf,
            EqKind::Highshelf,
            EqKind::Notch,
        ];
        let filters = kinds.iter().zip(1..).map(|(&kind, i)| EqFilter {
            kind,
            freq_hz: 100.0 * f64::from(i),
            q: f64::from(4 + i) / 10.0,
            gain_db: f64::from(i),
        });
        let want = EqConfig {
            filters: filters.collect(),
            preamp_db: -3.0,
            limiter: None,
        };
        assert_eq!(engine_config(&config.audio, config.eq.as_ref()).eq, want);
        let config = parsed("version = 1\n[eq]\nlimiter = { threshold_db = -2, release_ms = 50 }");
        let limiter = EqLimiter {
            threshold_db: -2.0,
            release_ms: 50,
        };
        let eq = engine_config(&config.audio, config.eq.as_ref()).eq;
        assert_eq!(eq.limiter, Some(limiter));
    }

    /// What the board plays when `mono` is the alarm sound, on both channels.
    fn on_the_board(rate: u32, mono: &[i32]) -> Vec<f64> {
        let config = parsed(include_str!("tests/enclosure-a-eq.toml"));
        let out = MemoryOutput::new();
        let heard = out.clone();
        let (events, _rx) = sync_channel(EVENTS);
        let cfg = engine_config(&config.audio, config.eq.as_ref());
        let mut engine = Engine::new(out, cfg, Arc::default(), events);
        engine.handle(EngineCommand::Player(PlayerCommand::PlayLocal(
            LocalSound {
                rate,
                channels: 2,
                samples: mono.iter().flat_map(|&v| [v, v]).collect(),
                gain: Gain::UNITY,
                ramp: Duration::ZERO,
            },
        )));
        while heard.with(|o| o.samples.len()) < 2 * mono.len() {
            engine.step();
        }
        let samples = heard.with(|o| o.samples.clone());
        let left = samples.iter().step_by(2).take(mono.len());
        left.map(|&v| f64::from(v) / 2_147_483_648.0).collect()
    }

    #[test]
    fn the_board_filters_as_a_fourth_order_butterworth_at_60_hz() {
        for rate in [44_100, 48_000] {
            let mut impulse = vec![0; rate as usize];
            // Under the threshold of the limiter, which would bend the response.
            impulse[0] = 1 << 29;
            let out = on_the_board(rate, &impulse);
            for hz in [20.0, 40.0, 60.0, 80.0, 120.0, 1000.0, 10_000.0] {
                let w = std::f64::consts::TAU * hz / f64::from(rate);
                let (re, im) = out.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, v)| {
                    let a = w * n as f64;
                    (re + v * a.cos(), im + v * a.sin())
                });
                let got = 20.0 * (4.0 * f64::hypot(re, im)).log10();
                // The bilinear transform bends the frequency axis.
                let bent = |hz: f64| (std::f64::consts::PI * hz / f64::from(rate)).tan();
                let ratio: f64 = bent(60.0) / bent(hz);
                let want = -10.0 * (1.0 + ratio.powi(8)).log10();
                assert!(
                    (got - want).abs() < 0.01,
                    "{hz} Hz at {rate}: {got} for {want}"
                );
            }
        }
    }

    #[test]
    fn the_board_lowers_a_full_scale_40_hz_tone_and_holds_a_1_khz_one_under_12_watts() {
        for rate in [44_100, 48_000] {
            let peak = |hz| {
                let mono = melosik_testkit::fixtures::sine(rate, hz, rate as usize, i32::MAX);
                let out = on_the_board(rate, &mono);
                // Past the attack of the high-pass filters.
                let held = &out[out.len() / 2..];
                20.0 * held.iter().fold(0.0, |m: f64, v| m.max(v.abs())).log10()
            };
            assert!(peak(40.0) < -14.0, "{}", peak(40.0));
            // 19.8 V RMS into 4 ohms: the highest voltage measured on the amp, for a full-scale
            // sine (docs/hardware/audio.md).
            let watts = 19.8 * 19.8 / 4.0 * 10f64.powf(peak(1000.0) / 10.0);
            assert!((10.5..12.0).contains(&watts), "{watts} W");
        }
    }

    #[test]
    fn the_engine_beats_and_stops_when_its_commands_close() {
        let audio = Audio {
            realtime_priority: Some(0),
            ..Audio::default()
        };
        let out = Output::ready(Box::new(NullOutput::new(40)));
        let link = start_engine(out, &audio, None, Fault::None).unwrap();
        let first = link.status.beats.load(Relaxed);
        // Each idle step waits at most 500 ms: the counter moves without any command.
        let deadline = Instant::now() + Duration::from_secs(10);
        while link.status.beats.load(Relaxed) < first + 2 {
            assert!(Instant::now() < deadline, "the engine does not beat");
            std::thread::sleep(Duration::from_millis(10));
        }
        // Set even without a real-time priority: the CI has none, and a later rights change
        // must not leave a real-time thread without the limit.
        assert_eq!(
            melosik_linux::system::RealtimeCpu::current().soft,
            Some(RT_CPU_LIMIT)
        );
        let EngineLink {
            commands,
            mut events,
            ..
        } = link;
        drop(commands);
        // The engine ends, drops its events, and the forwarding thread closes the channel.
        let closed = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async { tokio::time::timeout(Duration::from_secs(10), events.recv()).await })
            .unwrap_or_else(|_| panic!("the engine did not stop"));
        assert!(closed.is_none());
    }

    #[test]
    fn forwarding_ends_when_the_io_side_is_gone() {
        let (tx, rx) = sync_channel(1);
        let (to, from) = mpsc::channel(1);
        drop(from);
        tx.send(PlayerEvent::PlaybackEnded).unwrap();
        forward(&rx, &to);
    }

    #[tokio::test]
    async fn the_io_tasks_say_helo_and_reach_lms_connected() {
        let lms = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let text = format!(
            "version = 1\n[server]\nhost = \"127.0.0.1\"\nslimproto_port = {1}\n\
             [paths]\ndata_dir = {0:?}\ncache_dir = {0:?}\n",
            dir.path(),
            lms.local_addr().unwrap().port(),
        );
        let config = melosik_config::parse(&text, None, &melosik_config::Env::default()).unwrap();
        let identity = PlayerIdentity {
            mac: Mac([0x02, 0, 0, 0, 0x29, 1]),
            name: "Test".into(),
        };
        let (commands, _rx) = sync_channel(COMMANDS);
        let (_events_tx, events) = mpsc::channel(EVENTS);
        let engine = EngineLink {
            commands,
            events,
            status: Arc::default(),
        };
        let milestones = Arc::new(Milestones::new(Instant::now(), || None));
        let mut tasks = JoinSet::new();
        let (_choose, target) = watch::channel(ServerTarget {
            address: config.server.host.clone().map(|host| ServerAddress {
                host,
                port: config.server.http_port,
            }),
            answered: None,
        });
        let IoLinks { beats, server, .. } = spawn_io(
            &mut tasks,
            &config,
            &identity,
            Stored::default(),
            engine,
            target,
            milestones.clone(),
        );
        let bound = Duration::from_secs(10);
        let (mut sock, _) = tokio::time::timeout(bound, lms.accept())
            .await
            .unwrap_or_else(|_| panic!("no connection from the player"))
            .unwrap();
        let mut head = [0; 4];
        sock.read_exact(&mut head).await.unwrap();
        assert_eq!(&head, b"HELO");
        assert!(!milestones.reached(LMS_CONNECTED));
        assert_eq!(*server.borrow(), None);
        let vers = b"vers9.1.2";
        let mut frame = u16::try_from(vers.len()).unwrap().to_be_bytes().to_vec();
        frame.extend_from_slice(vers);
        sock.write_all(&frame).await.unwrap();
        let deadline = Instant::now() + bound;
        while !milestones.reached(LMS_CONNECTED) || beats.load(Relaxed) == 0 {
            assert!(Instant::now() < deadline, "LMS connected never reached");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(*server.borrow(), Some(Ipv4Addr::LOCALHOST));
        tasks.abort_all();
    }
}
