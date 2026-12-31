//! Fake LMS and HTTP servers on loopback, and a player wired to channels the test holds.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use melosik_core::{
    Mac, NextSearch, PlayerEvent, ServerTarget, StreamFormat, StreamStart, Transition,
};
use melosik_lms::Backoff;
use melosik_net::{PlayerLink, SlimprotoConfig, run_slimproto};
use melosik_player::{
    Engine, EngineCommand, EngineConfig, EngineStatus, PlayerInfo, Session, StreamConsumer,
};
use melosik_testkit::fake::MemoryOutput;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

pub const MAC: Mac = Mac([0x02, 0x20, 0, 0, 0, 7]);
pub const RING: usize = 64 * 1024;
pub const ENGINE_QUEUE: usize = 16;

/// Bound on any wait, only there so that a broken test fails instead of hanging.
pub const GUARD: Duration = Duration::from_secs(60);
/// The same bound on a paused clock, where waiting costs nothing.
///
/// A paused clock jumps to the next timer as soon as the runtime idles, even while loopback
/// traffic is still in flight under load: it would fire the guard or the player's own
/// timeouts. Only tests whose subject is a timeout or a delay pause it, and only while every
/// socket wait has a shorter timer of the player running.
pub const PAUSED_GUARD: Duration = Duration::from_secs(600);

thread_local! {
    // libtest runs each test on its own thread.
    static BOUND: Cell<Duration> = const { Cell::new(GUARD) };
}

/// Called first by a test that runs on the paused clock.
pub fn paused_clock() {
    BOUND.set(PAUSED_GUARD);
}

pub async fn within<T>(f: impl Future<Output = T>) -> T {
    match tokio::time::timeout(BOUND.get(), f).await {
        Ok(v) => v,
        Err(_) => panic!("nothing happened before the guard ran out"),
    }
}

pub async fn listener(ip: Ipv4Addr, port: u16) -> TcpListener {
    TcpListener::bind((ip, port)).await.unwrap()
}

pub fn port(l: &TcpListener) -> u16 {
    l.local_addr().unwrap().port()
}

pub fn server_frame(op: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let len = u16::try_from(body.len() + 4).unwrap();
    let mut f = len.to_be_bytes().to_vec();
    f.extend_from_slice(op);
    f.extend_from_slice(body);
    f
}

/// A `strm` body for format `p` with every PCM field left to the stream header.
pub fn strm(cmd: u8, port: u16, ip: Ipv4Addr, header: &[u8]) -> Vec<u8> {
    let mut b = vec![
        cmd, b'1', b'p', b'?', b'?', b'?', b'?', 0, 0, 0, b'0', 0, 0, 0,
    ];
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&port.to_be_bytes());
    b.extend_from_slice(&ip.octets());
    b.extend_from_slice(header);
    b
}

pub fn http_get(path: &str) -> Vec<u8> {
    format!("GET {path} HTTP/1.0\r\n\r\n").into_bytes()
}

/// One connection seen from the fake LMS.
pub struct Conn(pub TcpStream);

pub type Frame = ([u8; 4], Vec<u8>);

impl Conn {
    pub async fn accept(l: &TcpListener) -> Self {
        let (s, _) = within(l.accept()).await.unwrap();
        Self(s)
    }

    /// `None` once the player closed the connection.
    pub async fn frame(&mut self) -> Option<Frame> {
        let mut head = [0u8; 8];
        self.0.read_exact(&mut head).await.ok()?;
        let op = [head[0], head[1], head[2], head[3]];
        let len = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let mut body = vec![0u8; len];
        self.0.read_exact(&mut body).await.ok()?;
        Some((op, body))
    }

    pub async fn expect(&mut self, op: &[u8; 4]) -> Vec<u8> {
        loop {
            match within(self.frame()).await {
                Some((o, body)) if &o == op => return body,
                Some(_) => {}
                None => panic!("connection closed before {}", String::from_utf8_lossy(op)),
            }
        }
    }

    pub async fn expect_stat(&mut self, event: &[u8; 4]) {
        loop {
            let body = self.expect(b"STAT").await;
            if &body[..4] == event {
                return;
            }
        }
    }

    pub async fn send(&mut self, op: &[u8; 4], body: &[u8]) {
        self.0.write_all(&server_frame(op, body)).await.unwrap();
    }

    /// Reads until the player closes its side, skipping what it still sends.
    pub async fn closed_by_player(&mut self) {
        while within(self.frame()).await.is_some() {}
    }
}

pub fn reconnect_flag(helo: &[u8]) -> u16 {
    u16::from_be_bytes([helo[24], helo[25]])
}

/// The player side under test, with the engine end of each channel left to the test.
pub struct Player {
    pub task: JoinHandle<()>,
    pub engine: Receiver<EngineCommand>,
    pub events: mpsc::Sender<PlayerEvent>,
    pub status: Arc<EngineStatus>,
    pub rename: watch::Sender<String>,
    pub name: watch::Receiver<String>,
    pub connected: watch::Receiver<Option<Ipv4Addr>>,
    pub target: watch::Sender<ServerTarget>,
    pub search_again: watch::Sender<()>,
    pub search: watch::Receiver<Option<NextSearch>>,
}

pub fn config(host: Option<&str>, port: u16) -> SlimprotoConfig {
    let mut cfg = SlimprotoConfig::new(host.map(str::to_owned), port, RING);
    cfg.backoff = Backoff::new(Duration::from_millis(500), Duration::from_secs(4));
    cfg
}

/// With a single subscriber registered, tracing lets the first thread to reach a log line decide
/// for all, and one without a subscriber would silence it in a capture. Two unused ones,
/// registered before anything logs, prevent that.
pub fn let_each_thread_listen() {
    static UNUSED: OnceLock<[tracing::Dispatch; 2]> = OnceLock::new();
    let unused = |_| tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
    UNUSED.get_or_init(|| std::array::from_fn(unused));
}

pub fn start(cfg: SlimprotoConfig) -> Player {
    let_each_thread_listen();
    let (engine_tx, engine) = sync_channel(ENGINE_QUEUE);
    let (events, events_rx) = mpsc::channel(16);
    let (name_tx, name) = watch::channel(String::new());
    let (connected_tx, connected) = watch::channel(None);
    let status = Arc::new(EngineStatus::default());
    let info = PlayerInfo {
        mac: MAC,
        name: "Kitchen".into(),
        max_rate: 192_000,
    };
    let session = Session::new(info, Arc::clone(&status), Instant::now());
    let (rename, rename_rx) = watch::channel(String::new());
    let (target, target_rx) = watch::channel(ServerTarget::default());
    let (search_again, search_again_rx) = watch::channel(());
    let (search_tx, search) = watch::channel(None);
    let link = PlayerLink {
        rename: rename_rx,
        engine: engine_tx,
        events: events_rx,
        status: Arc::clone(&status),
        name: name_tx,
        connected: connected_tx,
        target: target_rx,
        search_again: search_again_rx,
        search: search_tx,
    };
    let task = tokio::spawn(run_slimproto(cfg, session, link));
    Player {
        task,
        engine,
        events,
        status,
        rename,
        name,
        connected,
        target,
        search_again,
        search,
    }
}

/// An engine that moves only when the test makes it.
pub fn engine(status: &Arc<EngineStatus>) -> (Engine<MemoryOutput>, Receiver<PlayerEvent>) {
    let (tx, events) = sync_channel(64);
    let cfg = EngineConfig::default();
    let engine = Engine::new(MemoryOutput::new(), cfg, Arc::clone(status), tx);
    (engine, events)
}

pub fn flac_stream(ring: StreamConsumer) -> EngineCommand {
    let start = StreamStart {
        format: StreamFormat::Flac,
        autostart: true,
        threshold: 4096,
        replay_gain: 0,
        transition: Transition::None,
        transition_secs: 0,
    };
    EngineCommand::Stream(start, ring)
}

/// An HTTP server that answers one request with `reply` and keeps the socket open.
pub struct Http {
    pub listener: TcpListener,
}

impl Http {
    pub async fn new() -> Self {
        Self {
            listener: listener(Ipv4Addr::LOCALHOST, 0).await,
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.listener.local_addr().unwrap()
    }

    pub fn port(&self) -> u16 {
        port(&self.listener)
    }

    /// Accepts one connection and returns it with the request it carried.
    pub async fn accept(&self) -> (TcpStream, Vec<u8>) {
        let (mut s, _) = within(self.listener.accept()).await.unwrap();
        let mut req = Vec::new();
        let mut buf = [0u8; 256];
        while !req.ends_with(b"\r\n\r\n") {
            let n = within(s.read(&mut buf)).await.unwrap();
            assert!(n > 0, "request cut short: {req:?}");
            req.extend_from_slice(&buf[..n]);
        }
        (s, req)
    }
}

/// Returns once the peer closed the socket; data still in flight is skipped.
pub async fn wait_eof(s: &mut TcpStream) {
    let mut buf = [0u8; 1024];
    while let Ok(n) = within(s.read(&mut buf)).await {
        if n == 0 {
            return;
        }
    }
}
