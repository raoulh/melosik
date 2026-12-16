//! Keeps the SlimProto connection to LMS and carries out what the player session asks for.
//!
//! Connection, HELO, the silent-server timeout and the `serv` redirect follow squeezelite
//! slimproto.c (commit b02a9ac7); the server side is Slim/Networking/Slimproto.pm (public/9.1,
//! commit 8ef55482). Two differences: a frame over the size limit is skipped instead of
//! dropping the connection, and reconnection delays grow up to a ceiling instead of being
//! fixed. The stream task outlives a SlimProto reconnection, so playback goes on, as in
//! squeezelite.

use std::collections::VecDeque;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{SyncSender, TrySendError};
use std::time::Duration;

use melosik_core::PlayerEvent;
use melosik_lms::Backoff;
use melosik_lms::discovery::DISCOVERY_PORT;
use melosik_player::{
    Action, Dsco, EngineCommand, EngineStatus, Session, StreamEvent, stream_ring,
};
use melosik_slimproto::{ClientMessage, Decoder, ServerMessage, encode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{self, Instant};

use crate::discover;
use crate::stream::{StreamRequest, run_stream};

pub const SLIMPROTO_PORT: u16 = 3483;
/// squeezelite gives up after 35 one-second waits with nothing received; LMS asks for a STAT
/// every 5 s, so a live server is never that quiet.
pub const SILENCE: Duration = Duration::from_secs(35);
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// squeezelite looks for a server again after this many failed connections.
const FAILURES_BEFORE_RESOLVE: u32 = 5;
/// `serv` to this address means SqueezeNetwork, which this player does not support.
const SQUEEZENETWORK: Ipv4Addr = Ipv4Addr::new(0, 0, 0, 1);
const READ_CHUNK: usize = 4096;

#[derive(Clone, Debug)]
pub struct SlimprotoConfig {
    /// Server name or address; `None` searches the network.
    pub host: Option<String>,
    pub port: u16,
    pub discovery: SocketAddr,
    pub discovery_wait: Duration,
    pub connect_timeout: Duration,
    pub silence: Duration,
    /// Bound on one frame write, so a server that stops reading cannot hold the loop.
    pub write_timeout: Duration,
    pub stream_ring_bytes: usize,
    pub backoff: Backoff,
}

impl SlimprotoConfig {
    pub fn new(host: Option<String>, port: u16, stream_ring_bytes: usize) -> Self {
        Self {
            host,
            port,
            discovery: SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT)),
            discovery_wait: Duration::from_secs(5),
            connect_timeout: CONNECT_TIMEOUT,
            silence: SILENCE,
            write_timeout: CONNECT_TIMEOUT,
            stream_ring_bytes,
            backoff: Backoff::default(),
        }
    }
}

/// The ends of the channels that tie the connection to the audio engine.
pub struct PlayerLink {
    pub engine: SyncSender<EngineCommand>,
    pub events: mpsc::Receiver<PlayerEvent>,
    pub status: Arc<EngineStatus>,
    /// Player name set from LMS, to be kept by the caller.
    pub name: watch::Sender<String>,
}

/// Runs until `link.events` closes. `session` must share `link.status`.
pub async fn run_slimproto(cfg: SlimprotoConfig, session: Session, link: PlayerLink) {
    let plan = Plan::new(cfg.backoff.clone(), cfg.host.is_some());
    let mut runner = Runner {
        cfg,
        session,
        link,
        plan,
        stream: None,
    };
    runner.run().await;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Ip(Ipv4Addr),
    Host,
    Discover,
}

/// Which server to try next and how long to wait first; no I/O, so every path is tested
/// without a socket.
#[derive(Debug)]
struct Plan {
    backoff: Backoff,
    configured: bool,
    current: Option<Ipv4Addr>,
    redirect: Option<Ipv4Addr>,
    fallback: Option<Ipv4Addr>,
    failures: u32,
    reconnect: bool,
}

impl Plan {
    fn new(backoff: Backoff, configured: bool) -> Self {
        Self {
            backoff,
            configured,
            current: None,
            redirect: None,
            fallback: None,
            failures: 0,
            reconnect: false,
        }
    }

    fn next(&mut self) -> Target {
        if let Some(ip) = self.redirect.take().or(self.current) {
            Target::Ip(ip)
        } else if self.configured {
            Target::Host
        } else {
            Target::Discover
        }
    }

    fn connected(&mut self, ip: Ipv4Addr) {
        self.backoff.success();
        self.failures = 0;
        self.fallback = None;
        self.current = Some(ip);
    }

    /// The HELO of the next connection says it is a reconnection.
    fn lost(&mut self) -> Duration {
        self.reconnect = true;
        self.backoff.failure()
    }

    fn failed(&mut self) -> Duration {
        if let Some(prev) = self.fallback.take() {
            self.redirect = Some(prev);
            return Duration::ZERO;
        }
        self.failures += 1;
        if self.failures > FAILURES_BEFORE_RESOLVE {
            self.failures = 0;
            self.current = None;
        }
        self.backoff.failure()
    }

    /// A server switch is a fresh connection; the old server is tried once if the new one
    /// cannot be reached.
    fn moved(&mut self, to: Ipv4Addr, from: Ipv4Addr) {
        self.redirect = Some(to);
        self.fallback = Some(from);
        self.current = None;
        self.reconnect = false;
    }
}

enum End {
    Shutdown,
    Failed,
    Lost(String),
    Moved(Ipv4Addr),
}

enum Input {
    Read(io::Result<usize>),
    Player(Option<PlayerEvent>),
    Stream(Option<StreamEvent>),
    Tick,
    Silent,
}

struct ActiveStream {
    task: JoinHandle<()>,
    events: mpsc::Receiver<StreamEvent>,
}

impl Drop for ActiveStream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn stream_event(stream: &mut Option<ActiveStream>) -> Option<StreamEvent> {
    match stream {
        Some(s) => s.events.recv().await,
        None => std::future::pending().await,
    }
}

fn now() -> std::time::Instant {
    Instant::now().into_std()
}

struct Runner {
    cfg: SlimprotoConfig,
    session: Session,
    link: PlayerLink,
    plan: Plan,
    stream: Option<ActiveStream>,
}

impl Runner {
    async fn run(&mut self) {
        loop {
            let ip = match self.plan.next() {
                Target::Ip(ip) => Some(ip),
                Target::Host => self.resolve().await,
                Target::Discover => self.discover().await,
            };
            let end = match ip {
                Some(ip) => self.connect(ip).await,
                None => End::Failed,
            };
            let delay = match end {
                End::Shutdown => return,
                End::Failed => self.plan.failed(),
                End::Lost(reason) => {
                    let delay = self.plan.lost();
                    tracing::warn!(%reason, ?delay, "LMS connection lost, reconnecting");
                    delay
                }
                End::Moved(to) => {
                    let from = ip.unwrap_or(Ipv4Addr::UNSPECIFIED);
                    tracing::info!(%from, %to, "LMS moved the player to another server");
                    self.plan.moved(to, from);
                    Duration::ZERO
                }
            };
            if !delay.is_zero() && !self.offline(delay).await {
                return;
            }
        }
    }

    async fn resolve(&self) -> Option<Ipv4Addr> {
        let host = self.cfg.host.as_deref()?;
        let found = time::timeout(
            self.cfg.connect_timeout,
            tokio::net::lookup_host((host, self.cfg.port)),
        )
        .await;
        let ip = match found {
            Ok(Ok(mut addrs)) => addrs.find_map(|a| match a.ip() {
                IpAddr::V4(v4) => Some(v4),
                IpAddr::V6(_) => None,
            }),
            Ok(Err(e)) => {
                tracing::warn!(host, error = %e, "LMS server name not resolved");
                return None;
            }
            Err(_) => None,
        };
        if ip.is_none() {
            tracing::warn!(host, "no IPv4 address for the LMS server");
        }
        ip
    }

    async fn discover(&self) -> Option<Ipv4Addr> {
        match discover(self.cfg.discovery, self.cfg.discovery_wait).await {
            Ok(Some(info)) => {
                let ip = info.ip.parse().ok();
                if ip.is_none() {
                    tracing::warn!(ip = info.ip, "LMS announced an address that is not IPv4");
                }
                ip
            }
            Ok(None) => {
                tracing::warn!("no LMS server answered the discovery");
                None
            }
            Err(e) => {
                tracing::warn!(error = %e, "LMS discovery failed");
                None
            }
        }
    }

    async fn connect(&mut self, ip: Ipv4Addr) -> End {
        let addr = SocketAddrV4::new(ip, self.cfg.port);
        let sock = match time::timeout(self.cfg.connect_timeout, TcpStream::connect(addr)).await {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                tracing::warn!(%addr, error = %e, "LMS connection failed");
                return End::Failed;
            }
            Err(_) => {
                tracing::warn!(%addr, "LMS connection timed out");
                return End::Failed;
            }
        };
        let (mut rd, mut wr) = sock.into_split();
        let helo = self.session.connected(ip, self.plan.reconnect);
        if let Err(e) = self.send(&mut wr, &helo).await {
            tracing::warn!(%addr, error = %e, "HELO not sent");
            return End::Failed;
        }
        self.plan.connected(ip);
        tracing::info!(%addr, reconnect = self.plan.reconnect, "connected to LMS");

        let mut decoder = Decoder::new();
        let mut buf = vec![0u8; READ_CHUNK];
        let mut tick = time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
        let silent = time::sleep(self.cfg.silence);
        tokio::pin!(silent);
        loop {
            let input = tokio::select! {
                r = rd.read(&mut buf) => Input::Read(r),
                ev = self.link.events.recv() => Input::Player(ev),
                ev = stream_event(&mut self.stream) => Input::Stream(ev),
                _ = tick.tick() => Input::Tick,
                () = &mut silent => Input::Silent,
            };
            let actions = match input {
                Input::Read(Ok(0)) => return End::Lost("closed by the server".into()),
                Input::Read(Err(e)) => return End::Lost(e.to_string()),
                Input::Read(Ok(n)) => {
                    silent.as_mut().reset(Instant::now() + self.cfg.silence);
                    decoder.push(&buf[..n]);
                    self.decode(&mut decoder)
                }
                Input::Player(None) => return End::Shutdown,
                Input::Player(Some(ev)) => self.session.on_player(&ev, now()),
                Input::Stream(Some(ev)) => self.session.on_stream(ev, now()),
                Input::Stream(None) => {
                    self.stream = None;
                    Vec::new()
                }
                Input::Tick => self.session.on_tick(now()),
                Input::Silent => return End::Lost(format!("silent for {:?}", self.cfg.silence)),
            };
            if let Err(end) = self.apply(actions, Some(&mut wr)).await {
                return end;
            }
        }
    }

    fn decode(&mut self, decoder: &mut Decoder) -> Vec<Action> {
        let mut actions = Vec::new();
        loop {
            match decoder.next_message() {
                Ok(Some(ServerMessage::Unknown { opcode, len })) => {
                    let tag = String::from_utf8_lossy(&opcode);
                    tracing::warn!(%tag, len, "unknown SlimProto message skipped");
                }
                Ok(Some(msg)) => actions.extend(self.session.on_server(msg, now())),
                Ok(None) => return actions,
                Err(e) => tracing::warn!(error = %e, "SlimProto message skipped"),
            }
        }
    }

    /// Without a connection, messages to the server are dropped: the HELO and the STATs of
    /// the next connection carry the state again.
    async fn apply(
        &mut self,
        actions: Vec<Action>,
        mut wr: Option<&mut OwnedWriteHalf>,
    ) -> Result<(), End> {
        let mut queue = VecDeque::from(actions);
        while let Some(action) = queue.pop_front() {
            match action {
                Action::Send(msg) => match wr.as_deref_mut() {
                    Some(w) => {
                        if let Err(e) = self.send(w, &msg).await {
                            return Err(End::Lost(e.to_string()));
                        }
                    }
                    None => tracing::debug!(opcode = ?msg.opcode(), "not connected, dropped"),
                },
                Action::Player(cmd) => {
                    self.to_engine(EngineCommand::Player(cmd));
                }
                Action::OpenStream {
                    ip,
                    port,
                    request,
                    start,
                } => {
                    self.stream = None;
                    let (producer, consumer) = stream_ring(self.cfg.stream_ring_bytes);
                    self.link.status.bytes_received.store(0, Relaxed);
                    if self.to_engine(EngineCommand::Stream(start, consumer)) {
                        let (tx, rx) = mpsc::channel(4);
                        let req = StreamRequest {
                            addr: SocketAddrV4::new(ip, port).into(),
                            request,
                        };
                        let status = Arc::clone(&self.link.status);
                        let task = tokio::spawn(run_stream(req, producer, status, tx));
                        self.stream = Some(ActiveStream { task, events: rx });
                    } else {
                        // As squeezelite does when it gives up a stream itself (stream.c,
                        // LOCAL_DISCONNECT): without a DSCO, LMS would wait for this track.
                        tracing::warn!("stream not started, reported to LMS");
                        let closed = StreamEvent::Closed(Dsco::LocalReset);
                        queue.extend(self.session.on_stream(closed, now()));
                    }
                }
                Action::CloseStream => self.stream = None,
                Action::Rename(name) => {
                    self.link.name.send_replace(name);
                }
                Action::Reconnect(ip) if ip == SQUEEZENETWORK => {
                    tracing::warn!("move to SqueezeNetwork ignored");
                }
                Action::Reconnect(ip) => {
                    if wr.is_some() {
                        return Err(End::Moved(ip));
                    }
                }
            }
        }
        Ok(())
    }

    fn to_engine(&self, cmd: EngineCommand) -> bool {
        match self.link.engine.try_send(cmd) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                tracing::warn!("engine command queue full, command dropped");
                false
            }
            Err(TrySendError::Disconnected(_)) => {
                tracing::warn!("engine gone, command dropped");
                false
            }
        }
    }

    async fn send(&self, wr: &mut OwnedWriteHalf, msg: &ClientMessage) -> io::Result<()> {
        let mut frame = Vec::new();
        encode(msg, &mut frame);
        match time::timeout(self.cfg.write_timeout, wr.write_all(&frame)).await {
            Ok(r) => r,
            Err(_) => Err(io::ErrorKind::TimedOut.into()),
        }
    }

    /// Waits `delay` while still feeding engine and stream events to the session, so that
    /// its state stays right; returns false once the engine is gone.
    async fn offline(&mut self, delay: Duration) -> bool {
        let until = time::sleep(delay);
        tokio::pin!(until);
        loop {
            let actions = tokio::select! {
                () = &mut until => return true,
                ev = self.link.events.recv() => match ev {
                    Some(ev) => self.session.on_player(&ev, now()),
                    None => return false,
                },
                ev = stream_event(&mut self.stream) => match ev {
                    Some(ev) => self.session.on_stream(ev, now()),
                    None => {
                        self.stream = None;
                        Vec::new()
                    }
                },
            };
            // Without a connection nothing can end the wait early.
            let _ = self.apply(actions, None).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(last: u8) -> Ipv4Addr {
        Ipv4Addr::new(10, 0, 0, last)
    }

    fn plan(configured: bool) -> Plan {
        Plan::new(
            Backoff::new(Duration::from_millis(500), Duration::from_secs(4)),
            configured,
        )
    }

    #[test]
    fn delays_grow_to_the_ceiling_and_reset_after_a_connection() {
        let mut p = plan(true);
        let delays: Vec<_> = (0..5).map(|_| p.failed().as_millis()).collect();
        assert_eq!(delays, [500, 1000, 2000, 4000, 4000]);
        p.connected(ip(1));
        assert_eq!(p.lost(), Duration::from_millis(500));
        assert_eq!(p.failed(), Duration::from_secs(1));
    }

    #[test]
    fn first_helo_is_not_a_reconnection_and_later_ones_are() {
        let mut p = plan(true);
        assert!(!p.reconnect);
        p.connected(ip(1));
        p.lost();
        assert!(p.reconnect);
    }

    #[test]
    fn a_known_server_is_retried_then_looked_up_again() {
        let mut p = plan(false);
        assert_eq!(p.next(), Target::Discover);
        p.connected(ip(1));
        p.lost();
        for _ in 0..FAILURES_BEFORE_RESOLVE {
            assert_eq!(p.next(), Target::Ip(ip(1)));
            p.failed();
        }
        assert_eq!(p.next(), Target::Ip(ip(1)));
        p.failed();
        assert_eq!(p.next(), Target::Discover);

        let mut p = plan(true);
        assert_eq!(p.next(), Target::Host);
    }

    #[test]
    fn a_move_goes_to_the_new_server_and_falls_back_once() {
        let mut p = plan(false);
        p.connected(ip(1));
        p.lost();
        p.moved(ip(2), ip(1));
        assert!(!p.reconnect);
        assert_eq!(p.next(), Target::Ip(ip(2)));
        assert_eq!(p.failed(), Duration::ZERO);
        assert_eq!(p.next(), Target::Ip(ip(1)));
        assert!(p.failed() > Duration::ZERO);
        assert_eq!(p.next(), Target::Discover);
    }

    #[test]
    fn a_reached_new_server_is_kept() {
        let mut p = plan(false);
        p.connected(ip(1));
        p.moved(ip(2), ip(1));
        assert_eq!(p.next(), Target::Ip(ip(2)));
        p.connected(ip(2));
        p.lost();
        assert_eq!(p.next(), Target::Ip(ip(2)));
    }
}
