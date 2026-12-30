//! Keeps the SlimProto connection to LMS and carries out what the player session asks for.
//!
//! Connection, HELO, the silent-server timeout and the `serv` redirect follow squeezelite
//! slimproto.c (commit b02a9ac7); the server side is Slim/Networking/Slimproto.pm (public/9.1,
//! commit 8ef55482). Differences: a frame over the size limit is skipped instead of dropping
//! the connection; reconnection delays grow up to a ceiling instead of being fixed, and are
//! only reset once the server has sent something other than `serv`, so a server that accepts
//! and closes, or two servers moving the player to each other, are not called in a loop.
//! The stream task outlives a SlimProto reconnection, so playback goes on, as in
//! squeezelite.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{SyncSender, TrySendError};
use std::time::Duration;

use melosik_core::{NextSearch, PlayerCommand, PlayerEvent, ServerTarget};
use melosik_lms::Backoff;
use melosik_lms::discovery::DISCOVERY_PORT;
use melosik_player::{
    Action, Dsco, EngineCommand, EngineStatus, Session, StreamEvent, stream_ring,
};
use melosik_slimproto::{ClientMessage, Decoder, ServerMessage, encode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;
use tokio::sync::{mpsc, oneshot, watch};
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
/// squeezelite waits 100 ms after every connection, whatever ended it (slimproto.c, end of
/// the connection loop): no server can make the player reconnect in a tight loop.
const MIN_GAP: Duration = Duration::from_millis(100);
/// The engine queue tells nobody when it has room again.
const FLUSH_RETRY: Duration = Duration::from_millis(50);

/// A blocking name lookup, run on the blocking pool.
pub type Resolver = fn(&str, u16) -> io::Result<Vec<SocketAddr>>;

pub(crate) fn system_resolver(host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
    Ok((host, port).to_socket_addrs()?.collect())
}

#[derive(Clone, Debug)]
pub struct SlimprotoConfig {
    /// Server name or address; `None` searches the network. The first one only:
    /// `PlayerLink::target` changes it.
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
    pub resolver: Resolver,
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
            resolver: system_resolver,
        }
    }
}

/// The ends of the channels that tie the connection to the audio engine and to the app.
pub struct PlayerLink {
    pub engine: SyncSender<EngineCommand>,
    pub events: mpsc::Receiver<PlayerEvent>,
    pub status: Arc<EngineStatus>,
    /// A name chosen on the player, taken while disconnected too.
    pub rename: watch::Receiver<String>,
    /// Player name set from LMS or by `rename`, to be kept by the caller.
    pub name: watch::Sender<String>,
    /// The server's address once it has spoken on the current connection, `None` when it ends.
    pub connected: watch::Sender<Option<Ipv4Addr>>,
    /// Each change is a server chosen on the player.
    pub target: watch::Receiver<ServerTarget>,
    /// Each change ends the wait before the next attempt.
    pub search_again: watch::Receiver<()>,
    /// The next search, once one has found no server; `None` as soon as a server is known.
    pub search: watch::Sender<Option<NextSearch>>,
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
        frame: Vec::new(),
        lookup: None,
        known: false,
        flush_owed: false,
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
    /// Moves since the server last said something else.
    moves: u32,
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
            moves: 0,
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

    /// A chosen server is a fresh start, on the address where it answered when it gave one.
    fn chosen(&mut self, configured: bool, answered: Option<Ipv4Addr>) {
        let mut backoff = self.backoff.clone();
        backoff.success();
        *self = Self::new(backoff, configured);
        self.current = answered;
    }

    fn reached(&mut self, ip: Ipv4Addr) {
        self.failures = 0;
        self.fallback = None;
        self.current = Some(ip);
    }

    /// The server spoke: only then do the delays reset, so that one which accepts and closes,
    /// or only answers with `serv`, keeps them growing.
    fn heard(&mut self) {
        self.backoff.success();
        self.moves = 0;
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
    /// cannot be reached. Moves in a row are spaced like failures.
    fn moved(&mut self, to: Ipv4Addr, from: Ipv4Addr) -> Duration {
        self.redirect = Some(to);
        self.fallback = Some(from);
        self.current = None;
        self.reconnect = false;
        self.moves += 1;
        if self.moves > 1 {
            self.backoff.failure()
        } else {
            Duration::ZERO
        }
    }
}

enum End {
    Shutdown,
    Failed,
    Lost(String),
    Moved(Ipv4Addr),
    Chosen,
}

enum Input {
    Rename(String),
    Chosen,
    Read(io::Result<usize>),
    Player(Option<PlayerEvent>),
    Stream(Option<StreamEvent>),
    Tick,
    Silent,
    Flushed,
}

struct ActiveStream {
    task: JoinHandle<()>,
    events: mpsc::Receiver<StreamEvent>,
    cont: Option<oneshot::Sender<u32>>,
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

async fn renamed(names: &mut watch::Receiver<String>) -> String {
    match names.changed().await {
        Ok(()) => names.borrow_and_update().clone(),
        Err(_) => std::future::pending().await,
    }
}

async fn changed<T>(rx: &mut watch::Receiver<T>) {
    if rx.changed().await.is_err() {
        std::future::pending().await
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
    /// Reused for every frame sent.
    frame: Vec<u8>,
    /// A lookup past its timeout: getaddrinfo cannot be cancelled and holds its pool thread
    /// until the resolver gives up, so the next attempt waits on it instead of starting
    /// another one that would take a second thread from the file writes. A change of server
    /// drops it, and its thread may then be one more taken.
    lookup: Option<JoinHandle<io::Result<Vec<SocketAddr>>>>,
    /// A server has spoken since the last choice: when it goes silent, it is unreachable, not
    /// missing.
    known: bool,
    /// The engine had no room for the `Flush` of a change of server. It goes before any other
    /// command, or it would cut the playback of the new server.
    flush_owed: bool,
}

/// Offers the `Flush` owed; whether it still is. An engine that is gone has nothing to flush.
fn still_owed(engine: &SyncSender<EngineCommand>) -> bool {
    let flush = EngineCommand::Player(PlayerCommand::Flush);
    matches!(engine.try_send(flush), Err(TrySendError::Full(_)))
}

/// Ends once the `Flush` owed is sent; never when there is none.
async fn flushed(engine: &SyncSender<EngineCommand>, owed: &mut bool) {
    if !*owed {
        return std::future::pending().await;
    }
    while still_owed(engine) {
        time::sleep(FLUSH_RETRY).await;
    }
    *owed = false;
}

/// [`flushed`] beside another wait, which it does not end.
async fn flushing(engine: &SyncSender<EngineCommand>, owed: &mut bool) -> Infallible {
    flushed(engine, owed).await;
    std::future::pending().await
}

impl Runner {
    async fn run(&mut self) {
        loop {
            let mut chosen = self.link.target.clone();
            let engine = self.link.engine.clone();
            let mut owed = self.flush_owed;
            let located = tokio::select! {
                ip = self.locate() => Ok(ip),
                () = changed(&mut chosen) => Err(End::Chosen),
                never = flushing(&engine, &mut owed) => match never {},
            };
            self.flush_owed = owed;
            let ip = located.as_ref().ok().copied().flatten();
            let end = match located {
                Ok(Some(ip)) => self.connect(ip).await,
                Ok(None) => End::Failed,
                Err(end) => end,
            };
            self.link.connected.send_if_modified(|c| c.take().is_some());
            let missing = self.cfg.host.is_none() && !self.known;
            let delay = match end {
                End::Shutdown => return,
                End::Chosen => {
                    self.retarget().await;
                    continue;
                }
                End::Failed => self.plan.failed(),
                End::Lost(reason) => {
                    let delay = self.plan.lost();
                    tracing::warn!(%reason, ?delay, "LMS connection lost, reconnecting");
                    delay
                }
                End::Moved(to) => {
                    let from = ip.unwrap_or(Ipv4Addr::UNSPECIFIED);
                    tracing::info!(%from, %to, "LMS moved the player to another server");
                    self.plan.moved(to, from)
                }
            };
            let delay = delay.max(MIN_GAP);
            self.post_search(missing.then(|| NextSearch::At(now() + delay)));
            if !self.offline(delay).await {
                return;
            }
        }
    }

    async fn locate(&mut self) -> Option<Ipv4Addr> {
        match self.plan.next() {
            Target::Ip(ip) => Some(ip),
            Target::Host => self.resolve().await,
            Target::Discover => {
                if self.link.search.borrow().is_some() {
                    self.post_search(Some(NextSearch::Running));
                }
                self.discover().await
            }
        }
    }

    fn post_search(&self, next: Option<NextSearch>) {
        self.link
            .search
            .send_if_modified(|s| std::mem::replace(s, next) != next);
    }

    /// The server just chosen is the one in use: its connection and the playback go on.
    fn keeps_server(&self) -> bool {
        let answered = self.link.target.borrow().answered;
        answered.is_some() && answered == self.plan.current
    }

    async fn retarget(&mut self) {
        let kept = self.keeps_server();
        let target = self.link.target.borrow_and_update().clone();
        self.cfg.host = target.address.map(|a| a.host);
        self.lookup = None;
        let configured = self.cfg.host.is_some();
        if kept {
            self.plan.configured = configured;
            return;
        }
        tracing::info!(host = self.cfg.host, "LMS server chosen on the player");
        self.plan.chosen(configured, target.answered);
        self.known = false;
        self.post_search(None);
        let actions = self.session.leave();
        // Without a connection nothing can end it.
        let _ = self.apply(actions, None).await;
    }

    async fn resolve(&mut self) -> Option<Ipv4Addr> {
        let host = self.cfg.host.clone()?;
        if let Ok(ip) = host.parse() {
            return Some(ip);
        }
        let mut task = match self.lookup.take() {
            Some(running) => running,
            None => {
                let (resolver, name, port) = (self.cfg.resolver, host.clone(), self.cfg.port);
                tokio::task::spawn_blocking(move || resolver(&name, port))
            }
        };
        let addrs = match time::timeout(self.cfg.connect_timeout, &mut task).await {
            Ok(Ok(Ok(addrs))) => addrs,
            Ok(Ok(Err(e))) => {
                tracing::warn!(host, error = %e, "LMS server name not resolved");
                return None;
            }
            Ok(Err(e)) => {
                tracing::warn!(host, error = %e, "LMS server lookup failed");
                return None;
            }
            Err(_) => {
                self.lookup = Some(task);
                tracing::warn!(host, "resolution of the LMS host timed out");
                return None;
            }
        };
        let ip = addrs.iter().find_map(|a| match a.ip() {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        });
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
        let mut chosen = self.link.target.clone();
        let opened = tokio::select! {
            r = time::timeout(self.cfg.connect_timeout, TcpStream::connect(addr)) => r,
            () = changed(&mut chosen) => return End::Chosen,
            never = flushing(&self.link.engine, &mut self.flush_owed) => match never {},
        };
        let sock = match opened {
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
        self.plan.reached(ip);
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
                name = renamed(&mut self.link.rename) => Input::Rename(name),
                () = changed(&mut self.link.target) => Input::Chosen,
                _ = tick.tick() => Input::Tick,
                () = &mut silent => Input::Silent,
                () = flushed(&self.link.engine, &mut self.flush_owed) => Input::Flushed,
            };
            let actions = match input {
                Input::Read(Ok(0)) => return End::Lost("closed by the server".into()),
                Input::Read(Err(e)) => return End::Lost(e.to_string()),
                Input::Read(Ok(n)) => {
                    silent.as_mut().reset(Instant::now() + self.cfg.silence);
                    decoder.push(&buf[..n]);
                    let (actions, heard) = self.decode(&mut decoder);
                    if heard {
                        self.plan.heard();
                        self.known = true;
                        self.post_search(None);
                        self.link
                            .connected
                            .send_if_modified(|c| c.replace(ip) != Some(ip));
                    }
                    actions
                }
                Input::Player(None) => return End::Shutdown,
                Input::Player(Some(ev)) => self.session.on_player(&ev, now()),
                Input::Stream(Some(ev)) => self.session.on_stream(ev, now()),
                Input::Stream(None) => {
                    self.stream = None;
                    Vec::new()
                }
                Input::Flushed => Vec::new(),
                Input::Rename(name) => self.session.rename(name),
                Input::Chosen if self.keeps_server() => {
                    self.retarget().await;
                    Vec::new()
                }
                Input::Chosen => return End::Chosen,
                Input::Tick => self.session.on_tick(now()),
                Input::Silent => return End::Lost(format!("silent for {:?}", self.cfg.silence)),
            };
            if let Err(end) = self.apply(actions, Some(&mut wr)).await {
                return end;
            }
        }
    }

    /// Also tells whether the server said anything that shows it serves this player; a move
    /// alone does not.
    fn decode(&mut self, decoder: &mut Decoder) -> (Vec<Action>, bool) {
        let mut actions = Vec::new();
        let mut heard = false;
        loop {
            match decoder.next_message() {
                Ok(Some(ServerMessage::Unknown { opcode, len })) => {
                    let tag = String::from_utf8_lossy(&opcode);
                    tracing::warn!(%tag, len, "unknown SlimProto message skipped");
                }
                Ok(Some(msg)) => {
                    heard |= !matches!(msg, ServerMessage::Serv { .. });
                    if let ServerMessage::Strm(s) = &msg {
                        // Never the request nor its address: they may hold a token.
                        tracing::debug!(
                            command = ?s.command,
                            format = ?char::from(s.format),
                            autostart = ?char::from(s.autostart),
                            time = s.replay_gain,
                            "strm received"
                        );
                    }
                    actions.extend(self.session.on_server(msg, now()));
                }
                Ok(None) => return (actions, heard),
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
                Action::Player(PlayerCommand::Volume(gain)) => {
                    let knob = self.session.gain().clone();
                    knob.pass(gain, |cmd| self.offer_engine(EngineCommand::Player(cmd)));
                }
                Action::Player(cmd) => {
                    // Without a connection, only a change of server flushes.
                    let left = wr.is_none() && matches!(cmd, PlayerCommand::Flush);
                    if !self.offer_engine(EngineCommand::Player(cmd)) && left {
                        self.flush_owed = true;
                    }
                }
                Action::OpenStream {
                    ip,
                    port,
                    request,
                    start,
                    direct,
                } => {
                    self.stream = None;
                    let (producer, consumer) = stream_ring(self.cfg.stream_ring_bytes);
                    self.link.status.bytes_received.store(0, Relaxed);
                    self.link.status.stream_whole.store(false, Relaxed);
                    if self.offer_engine(EngineCommand::Stream(start, consumer)) {
                        let (tx, rx) = mpsc::channel(4);
                        let (cont, wait) = if direct {
                            let (s, r) = oneshot::channel();
                            (Some(s), Some(r))
                        } else {
                            (None, None)
                        };
                        let req = StreamRequest {
                            addr: SocketAddrV4::new(ip, port).into(),
                            request,
                            cont: wait,
                        };
                        let status = Arc::clone(&self.link.status);
                        let task = tokio::spawn(run_stream(req, producer, status, tx));
                        self.stream = Some(ActiveStream {
                            task,
                            events: rx,
                            cont,
                        });
                    } else {
                        // As squeezelite does when it gives up a stream itself (stream.c,
                        // LOCAL_DISCONNECT): without a DSCO, LMS would wait for this track.
                        tracing::warn!("stream not started, reported to LMS");
                        let closed = StreamEvent::Closed(Dsco::LocalReset);
                        queue.extend(self.session.on_stream(closed, now()));
                    }
                }
                Action::Metaint(m) => {
                    // A stream that already has its interval from its headers no longer waits.
                    if let Some(cont) = self.stream.as_mut().and_then(|s| s.cont.take()) {
                        let _ = cont.send(m);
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

    fn offer_engine(&mut self, cmd: EngineCommand) -> bool {
        let engine = &self.link.engine;
        self.flush_owed = self.flush_owed && still_owed(engine);
        if self.flush_owed {
            tracing::warn!("engine command queue still full, command dropped");
            return false;
        }
        match engine.try_send(cmd) {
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

    async fn send(&mut self, wr: &mut OwnedWriteHalf, msg: &ClientMessage) -> io::Result<()> {
        self.frame.clear();
        encode(msg, &mut self.frame);
        match time::timeout(self.cfg.write_timeout, wr.write_all(&self.frame)).await {
            Ok(r) => r?,
            Err(_) => return Err(io::ErrorKind::TimedOut.into()),
        }
        if let ClientMessage::Stat(stat) = msg {
            tracing::debug!(
                event = %String::from_utf8_lossy(&stat.event),
                elapsed_ms = stat.elapsed_ms,
                output = stat.output_buffer_fullness,
                "STAT sent"
            );
        }
        Ok(())
    }

    /// Waits `delay` while still feeding engine and stream events to the session, so that
    /// its state stays right; returns false once the engine is gone.
    async fn offline(&mut self, delay: Duration) -> bool {
        let until = time::sleep(delay);
        tokio::pin!(until);
        self.link.search_again.mark_unchanged();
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
                name = renamed(&mut self.link.rename) => self.session.rename(name),
                () = flushed(&self.link.engine, &mut self.flush_owed) => Vec::new(),
                () = changed(&mut self.link.search_again) => return true,
                () = changed(&mut self.link.target) => {
                    self.retarget().await;
                    return true;
                }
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
    fn delays_grow_to_the_ceiling_and_reset_once_the_server_speaks() {
        let mut p = plan(true);
        let delays: Vec<_> = (0..5).map(|_| p.failed().as_millis()).collect();
        assert_eq!(delays, [500, 1000, 2000, 4000, 4000]);
        p.reached(ip(1));
        assert_eq!(p.lost(), Duration::from_secs(4));
        p.reached(ip(1));
        p.heard();
        assert_eq!(p.lost(), Duration::from_millis(500));
        assert_eq!(p.failed(), Duration::from_secs(1));
    }

    #[test]
    fn first_helo_is_not_a_reconnection_and_later_ones_are() {
        let mut p = plan(true);
        assert!(!p.reconnect);
        p.reached(ip(1));
        p.lost();
        assert!(p.reconnect);
    }

    #[test]
    fn a_known_server_is_retried_then_looked_up_again() {
        let mut p = plan(false);
        assert_eq!(p.next(), Target::Discover);
        p.reached(ip(1));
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
        p.reached(ip(1));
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
    fn moves_in_a_row_are_spaced_like_failures() {
        let mut p = plan(false);
        p.reached(ip(1));
        let delays: Vec<_> = [ip(2), ip(1), ip(2), ip(1), ip(2), ip(1)]
            .into_iter()
            .map(|to| p.moved(to, ip(9)).as_millis())
            .collect();
        assert_eq!(delays, [0, 500, 1000, 2000, 4000, 4000]);
        p.reached(ip(1));
        p.heard();
        assert_eq!(p.moved(ip(2), ip(1)), Duration::ZERO);
    }

    #[test]
    fn a_chosen_server_starts_afresh_where_it_answered() {
        let mut p = plan(false);
        p.reached(ip(1));
        p.lost();
        p.failed();
        p.chosen(true, Some(ip(2)));
        assert!(!p.reconnect);
        assert_eq!(p.next(), Target::Ip(ip(2)));
        assert_eq!(p.failed(), Duration::from_millis(500));

        p.chosen(false, None);
        assert_eq!(p.next(), Target::Discover);
    }

    #[test]
    fn a_reached_new_server_is_kept() {
        let mut p = plan(false);
        p.reached(ip(1));
        p.moved(ip(2), ip(1));
        assert_eq!(p.next(), Target::Ip(ip(2)));
        p.reached(ip(2));
        p.lost();
        assert_eq!(p.next(), Target::Ip(ip(2)));
    }
}
