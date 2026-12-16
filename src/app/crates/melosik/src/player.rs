//! The player: the engine on its own thread, the SlimProto link and its helpers on the io
//! runtime.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::Instant;

use melosik_config::{Audio, Config};
use melosik_core::{PlayerEvent, PlayerIdentity};
use melosik_net::{PlayerLink, SlimprotoConfig, run_slimproto};
use melosik_player::{Engine, EngineCommand, EngineConfig, EngineStatus, PlayerInfo, Session};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::identity::{self, Stored};
use crate::milestones::{LMS_CONNECTED, Milestones};
use crate::output::{self, Output};
use crate::watchdog::PERIOD;

/// Commands queued for the engine: a burst of strm and volume frames fits.
pub const COMMANDS: usize = 32;
/// Engine events waiting for the io thread; past this the engine drops and counts them.
pub const EVENTS: usize = 64;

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
    /// An io task panics.
    PanicIo,
}

impl Fault {
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("stall-audio") => Self::StallAudio,
            Some("panic-io") => Self::PanicIo,
            _ => Self::None,
        }
    }
}

/// The engine side handed to the SlimProto link.
pub struct EngineLink {
    pub commands: SyncSender<EngineCommand>,
    pub events: mpsc::Receiver<PlayerEvent>,
    pub status: Arc<EngineStatus>,
}

/// Starts the engine thread and the thread that moves its events to the io runtime.
pub fn start_engine(out: Output, audio: &Audio, fault: Fault) -> io::Result<EngineLink> {
    let status = Arc::new(EngineStatus::default());
    let (commands, rx) = sync_channel(COMMANDS);
    let (events_tx, events_rx) = sync_channel(EVENTS);
    let cfg = EngineConfig {
        output_buffer_bytes: audio.output_buffer_kb as usize * 1024,
        ..EngineConfig::default()
    };
    let priority = audio.realtime_priority;
    let engine = Engine::new(out, cfg, status.clone(), events_tx);
    std::thread::Builder::new()
        .name("melosik-audio".into())
        .spawn(move || {
            if let Some(priority) = priority {
                realtime(priority, melosik_linux::system::set_realtime);
            }
            if fault == Fault::StallAudio {
                loop {
                    std::thread::park();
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

/// Spawns the SlimProto link, the name keeper, the milestone of the first server answer and
/// the io beat. Returns the beat the watchdog reads.
pub fn spawn_io(
    tasks: &mut JoinSet<()>,
    config: &Config,
    identity: &PlayerIdentity,
    stored: Stored,
    engine: EngineLink,
    milestones: Arc<Milestones>,
    started: Instant,
) -> Arc<AtomicU64> {
    let ring = config.audio.stream_buffer_kb as usize * 1024;
    let slimproto = SlimprotoConfig::new(
        config.server.host.clone(),
        config.server.slimproto_port,
        ring,
    );
    let info = PlayerInfo {
        mac: identity.mac,
        name: identity.name.clone(),
        max_rate: output::max_rate(&config.audio),
    };
    let session = Session::new(info, engine.status.clone(), started);
    let (name, names) = watch::channel(identity.name.clone());
    let (connected, mut is_connected) = watch::channel(false);
    let link = PlayerLink {
        engine: engine.commands,
        events: engine.events,
        status: engine.status,
        name,
        connected,
    };
    tasks.spawn(run_slimproto(slimproto, session, link));
    let data_dir: PathBuf = config.paths.data_dir.clone();
    tasks.spawn(identity::keep_name(
        data_dir,
        stored,
        identity.name.clone(),
        names,
    ));
    tasks.spawn(async move {
        if is_connected.wait_for(|up| *up).await.is_ok() {
            milestones.reach(LMS_CONNECTED);
        }
    });
    let beats = Arc::new(AtomicU64::new(0));
    tasks.spawn(beat(beats.clone()));
    beats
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
    use std::net::Ipv4Addr;
    use std::time::Duration;

    use melosik_core::Mac;
    use melosik_linux::file_output::NullOutput;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::tests::logged;

    #[test]
    fn faults_are_named_by_the_environment() {
        assert_eq!(Fault::parse(None), Fault::None);
        assert_eq!(Fault::parse(Some("stall-audio")), Fault::StallAudio);
        assert_eq!(Fault::parse(Some("panic-io")), Fault::PanicIo);
        assert_eq!(Fault::parse(Some("other")), Fault::None);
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
    fn the_engine_beats_and_stops_when_its_commands_close() {
        let audio = Audio {
            realtime_priority: Some(0),
            ..Audio::default()
        };
        let out = Output::ready(Box::new(NullOutput::new(40)));
        let link = start_engine(out, &audio, Fault::None).unwrap();
        let first = link.status.beats.load(Relaxed);
        // Each idle step waits at most 500 ms: the counter moves without any command.
        while link.status.beats.load(Relaxed) < first + 2 {
            std::thread::yield_now();
        }
        let EngineLink {
            commands,
            mut events,
            ..
        } = link;
        drop(commands);
        // The engine ends, drops its events, and the forwarding thread closes the channel.
        assert_eq!(events.blocking_recv(), None);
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
        let beats = spawn_io(
            &mut tasks,
            &config,
            &identity,
            Stored::default(),
            engine,
            milestones.clone(),
            Instant::now(),
        );
        let (mut sock, _) = lms.accept().await.unwrap();
        let mut head = [0; 4];
        sock.read_exact(&mut head).await.unwrap();
        assert_eq!(&head, b"HELO");
        assert!(!milestones.reached(LMS_CONNECTED));
        let vers = b"vers9.1.2";
        let mut frame = u16::try_from(vers.len()).unwrap().to_be_bytes().to_vec();
        frame.extend_from_slice(vers);
        sock.write_all(&frame).await.unwrap();
        while !milestones.reached(LMS_CONNECTED) || beats.load(Relaxed) == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tasks.abort_all();
    }
}
