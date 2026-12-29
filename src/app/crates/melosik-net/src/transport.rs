//! HTTP/1.1 transport for the LMS client, one connection per request: the Cometd long poll
//! holds its own, and LMS closes the socket on any command error anyway.

use std::future::poll_fn;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::header::{CONTENT_TYPE, HOST};
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;
use melosik_lms::{Transport, TransportError};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, oneshot};
use tokio::task::JoinHandle;

use crate::slimproto::{Resolver, system_resolver};

/// Bounds the name lookup on its own: a Cometd exchange allows more than a minute.
pub const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);

/// Bounds a JSON-RPC or Cometd reply: a busy LMS answers in tens of KiB, a reply past this
/// is a broken or hostile server and must not grow the heap of a 256 MB device.
pub const MAX_REPLY: usize = 4 << 20;

type Lookup = JoinHandle<io::Result<Vec<SocketAddr>>>;

/// Whether the host has a route out, asked when a name lookup fails.
pub type RouteProbe = fn() -> io::Result<()>;

/// A UDP `connect` only looks the route up and sends nothing: with the link down it fails
/// with "network unreachable", the error a TCP connect to an address would give. The
/// targets are documentation addresses (RFC 5737, RFC 3849), never reached.
pub fn system_route() -> io::Result<()> {
    let v6 = std::net::UdpSocket::bind("[::]:0").and_then(|s| s.connect("[2001:db8::1]:9"));
    let v4 = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect("192.0.2.1:9"));
    // Without IPv6 in the kernel, its error says nothing of the link.
    v6.or(v4)
}

#[derive(Clone, Debug)]
pub struct HyperTransport {
    authority: String,
    host: String,
    port: u16,
    timeout: Duration,
    resolver: Resolver,
    lookup_timeout: Duration,
    route: RouteProbe,
    /// Shared by the clones. getaddrinfo cannot be cancelled: a lookup past its timeout
    /// keeps its pool thread, so the next request waits on it instead of starting another.
    lookup: Arc<Mutex<Option<Lookup>>>,
}

impl HyperTransport {
    /// `timeout` bounds the whole exchange; a Cometd transport needs more than the
    /// server's 60 s long-poll hold.
    pub fn new(host: &str, port: u16, timeout: Duration) -> Self {
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        Self {
            authority: format!("{host}:{port}"),
            host: host
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_owned(),
            port,
            timeout,
            resolver: system_resolver,
            lookup_timeout: LOOKUP_TIMEOUT,
            route: system_route,
            lookup: Arc::default(),
        }
    }

    pub fn with_resolver(mut self, resolver: Resolver, lookup_timeout: Duration) -> Self {
        self.resolver = resolver;
        self.lookup_timeout = lookup_timeout;
        self
    }

    pub fn with_route(mut self, route: RouteProbe) -> Self {
        self.route = route;
        self
    }

    /// A failed lookup says nothing of the network: with the link down getaddrinfo
    /// fails or times out like with a dead DNS server.
    fn lookup_failed(&self, err: TransportError) -> TransportError {
        match (self.route)() {
            Err(e) => match connect_error(e) {
                no_network @ TransportError::NoNetwork(_) => no_network,
                _ => err,
            },
            Ok(()) => err,
        }
    }

    async fn addrs(&self) -> Result<Vec<SocketAddr>, TransportError> {
        if let Ok(ip) = self.host.parse::<IpAddr>() {
            return Ok(vec![SocketAddr::new(ip, self.port)]);
        }
        let mut slot = self.lookup.lock().await;
        // The task stays in the slot while awaited: a caller cancelled here leaves it to
        // the next one.
        let task = slot.get_or_insert_with(|| {
            let (resolver, host, port) = (self.resolver, self.host.clone(), self.port);
            tokio::task::spawn_blocking(move || resolver(&host, port))
        });
        let joined = tokio::time::timeout(self.lookup_timeout, task).await;
        if joined.is_ok() {
            *slot = None;
        }
        match joined {
            Ok(Ok(Ok(addrs))) if !addrs.is_empty() => Ok(addrs),
            Ok(Ok(Ok(_))) => Err(TransportError::Connect(format!(
                "{}: no address",
                self.host
            ))),
            Ok(Ok(Err(e))) => {
                Err(self.lookup_failed(TransportError::Connect(format!("{}: {e}", self.host))))
            }
            Ok(Err(e)) => Err(TransportError::Connect(e.to_string())),
            Err(_) => Err(self.lookup_failed(TransportError::Timeout)),
        }
    }

    /// `open` on each address of the server, until one answers.
    pub(crate) async fn connect_with(
        &self,
        open: impl AsyncFn(SocketAddr) -> io::Result<TcpStream>,
    ) -> Result<TcpStream, TransportError> {
        let mut last = None;
        for addr in self.addrs().await? {
            match open(addr).await {
                Ok(stream) => return Ok(stream),
                Err(e) => last = Some(e),
            }
        }
        Err(last.map_or_else(
            || TransportError::Connect(self.authority.clone()),
            connect_error,
        ))
    }

    pub fn authority(&self) -> &str {
        &self.authority
    }

    pub(crate) fn timeout(&self) -> Duration {
        self.timeout
    }

    async fn exchange(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
        limit: usize,
    ) -> Result<Vec<u8>, TransportError> {
        let stream = self.connect_with(TcpStream::connect).await?;
        let (mut sender, mut conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(http_error)?;
        let (answered, answer) = oneshot::channel();
        tokio::spawn(async move {
            if let Err(e) = poll_fn(|cx| conn.poll_without_shutdown(cx)).await {
                tracing::debug!(error = %e, "LMS connection closed");
            }
            // The caller gave up: closed normally, the kernel would keep sending the request
            // again and LMS would run it once the network is back, long after.
            if answer.await.is_err()
                && let Err(e) = conn.into_parts().io.into_inner().set_zero_linger()
            {
                tracing::debug!(error = %e, "LMS connection not reset");
            }
        });
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header(HOST, &self.authority)
            .header(CONTENT_TYPE, "application/json")
            .body(Full::new(Bytes::from(body)))
            .map_err(|e| TransportError::Http(e.to_string()))?;
        let res = sender.send_request(req).await.map_err(http_error)?;
        // The task may be gone already, with the connection the server closed.
        let _ = answered.send(());
        if !res.status().is_success() {
            return Err(TransportError::Status(res.status().as_u16()));
        }
        read_bounded(res.into_body(), limit).await
    }

    async fn bounded(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
        limit: usize,
        wait: Duration,
    ) -> Result<Vec<u8>, TransportError> {
        tokio::time::timeout(wait, self.exchange(method, path, body, limit))
            .await
            .unwrap_or(Err(TransportError::Timeout))
    }
}

/// Reads into one buffer, sized up front when the length is announced, and stops at the
/// first byte past `limit`.
async fn read_bounded<B>(mut body: B, limit: usize) -> Result<Vec<u8>, TransportError>
where
    B: hyper::body::Body<Data = Bytes, Error = hyper::Error> + Unpin,
{
    let hint = body.size_hint();
    let announced = usize::try_from(hint.lower()).unwrap_or(usize::MAX);
    if announced > limit {
        return Err(TransportError::TooLarge(limit));
    }
    let mut out = Vec::with_capacity(hint.exact().map_or(0, |_| announced));
    while let Some(frame) = body.frame().await {
        if let Ok(data) = frame.map_err(http_error)?.into_data() {
            if data.len() > limit - out.len() {
                return Err(TransportError::TooLarge(limit));
            }
            // Vec doubles its capacity: unbounded, a body of no length just under the
            // limit would reserve twice it.
            let needed = out.len() + data.len();
            if needed > out.capacity() {
                let grown = needed.max(out.capacity() * 2).min(limit);
                out.reserve_exact(grown - out.len());
            }
            out.extend_from_slice(&data);
        }
    }
    Ok(out)
}

fn connect_error(e: io::Error) -> TransportError {
    match e.kind() {
        // EHOSTUNREACH is a LAN host that is off (no ARP answer): the server, not the network.
        io::ErrorKind::NetworkUnreachable | io::ErrorKind::NetworkDown => {
            TransportError::NoNetwork(e.to_string())
        }
        _ => TransportError::Connect(e.to_string()),
    }
}

pub(crate) fn http_error(e: hyper::Error) -> TransportError {
    // LMS answers an unknown command or player by closing the socket.
    if e.is_incomplete_message() {
        TransportError::Empty
    } else {
        TransportError::Http(e.to_string())
    }
}

impl Transport for HyperTransport {
    async fn post(&self, path: &str, body: Vec<u8>) -> Result<Vec<u8>, TransportError> {
        self.post_within(path, body, self.timeout).await
    }

    async fn post_within(
        &self,
        path: &str,
        body: Vec<u8>,
        wait: Duration,
    ) -> Result<Vec<u8>, TransportError> {
        self.bounded(Method::POST, path, body, MAX_REPLY, wait)
            .await
    }

    async fn get(&self, path: &str, limit: usize) -> Result<Vec<u8>, TransportError> {
        self.bounded(Method::GET, path, Vec::new(), limit, self.timeout)
            .await
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// Serves one connection: reads the request head and body, then writes `reply`.
    async fn serve_once(reply: &'static [u8]) -> (u16, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                let n = sock.read(&mut buf).await.unwrap();
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req);
                if let Some(head_end) = text.find("\r\n\r\n") {
                    let len = text
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(str::to_owned)
                        })
                        .map_or(0, |v| v.trim().parse::<usize>().unwrap());
                    if req.len() >= head_end + 4 + len || n == 0 {
                        break;
                    }
                }
            }
            sock.write_all(reply).await.unwrap();
            sock.shutdown().await.ok();
            String::from_utf8(req).unwrap()
        });
        (port, task)
    }

    #[tokio::test]
    async fn posts_json_and_returns_the_body() {
        let (port, server) =
            serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n{\"id\":1}  \n").await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(5));
        assert_eq!(
            t.post("/jsonrpc.js", b"{\"a\":1}".to_vec()).await.unwrap(),
            b"{\"id\":1}  \n"
        );
        let req = server.await.unwrap();
        assert!(req.starts_with("POST /jsonrpc.js HTTP/1.1\r\n"), "{req}");
        assert!(
            req.contains(&format!("host: 127.0.0.1:{port}")) && req.ends_with("{\"a\":1}"),
            "{req}"
        );
    }

    #[tokio::test]
    async fn get_reports_http_errors() {
        let (port, _server) =
            serve_once(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(5));
        assert_eq!(
            t.get("/music/0/cover_1x1_m", 1).await,
            Err(TransportError::Status(404))
        );
    }

    #[tokio::test]
    async fn a_body_cut_short_is_an_error_of_the_exchange() {
        let (port, _server) = serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nab").await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(5));
        let cut = t.get("/", 1000).await;
        assert!(matches!(cut, Err(TransportError::Http(_))), "{cut:?}");
    }

    #[tokio::test]
    async fn closed_socket_is_an_empty_reply() {
        let (port, _server) = serve_once(b"").await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(5));
        assert_eq!(
            t.post("/jsonrpc.js", b"{}".to_vec()).await,
            Err(TransportError::Empty)
        );
    }

    #[tokio::test]
    async fn garbage_reply_is_an_http_error() {
        let (port, _server) = serve_once(b"NOT HTTP\r\n\r\n").await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(5));
        assert!(matches!(
            t.post("/", Vec::new()).await,
            Err(TransportError::Http(_))
        ));
    }

    #[tokio::test]
    async fn refused_connection_is_reported() {
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(5));
        assert!(matches!(
            t.get("/", 2).await,
            Err(TransportError::Connect(_))
        ));
    }

    #[tokio::test]
    async fn silent_server_times_out() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_millis(100));
        assert_eq!(
            t.post("/cometd", b"[]".to_vec()).await,
            Err(TransportError::Timeout)
        );
        drop(listener);
    }

    #[tokio::test]
    async fn a_request_known_to_be_slow_has_its_own_wait() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(3600));
        assert_eq!(
            t.post_within("/jsonrpc.js", b"[]".to_vec(), Duration::from_millis(100))
                .await,
            Err(TransportError::Timeout)
        );
        drop(listener);
    }

    /// What the server sees after the request: 0 for a close, an error for a reset.
    async fn after_the_request(reply: &'static [u8]) -> (u16, JoinHandle<io::Result<usize>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req = Vec::new();
            while !req.ends_with(b"[]") {
                sock.read_buf(&mut req).await.unwrap();
            }
            sock.write_all(reply).await.unwrap();
            sock.read(&mut [0u8; 16]).await
        });
        (port, task)
    }

    #[tokio::test]
    async fn a_request_given_up_resets_its_connection() {
        let (port, server) = after_the_request(b"").await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_millis(100));
        assert_eq!(
            t.post("/jsonrpc.js", b"[]".to_vec()).await,
            Err(TransportError::Timeout)
        );
        let end = server.await.unwrap().map_err(|e| e.kind());
        assert_eq!(end, Err(io::ErrorKind::ConnectionReset));
    }

    #[tokio::test]
    async fn an_answered_request_closes_its_connection() {
        let (port, server) =
            after_the_request(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(5));
        assert_eq!(t.post("/", b"[]".to_vec()).await, Ok(b"{}".to_vec()));
        assert_eq!(server.await.unwrap().map_err(|e| e.kind()), Ok(0));
    }

    #[tokio::test]
    async fn calls_never_block_the_io_thread() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let transport = HyperTransport::new("127.0.0.1", port, Duration::from_secs(30));
        let client = melosik_lms::Client::new(transport, melosik_core::Mac([2, 0, 0, 0, 0, 1]));
        let mut request = std::pin::pin!(client.now_playing());
        let mut ticks = 0;
        // The runtime has a single thread: the ticks only run if the pending call yields it.
        while ticks < 5 {
            tokio::select! {
                _ = &mut request => panic!("a silent server cannot answer"),
                () = tokio::time::sleep(Duration::from_millis(10)) => ticks += 1,
            }
        }
        drop(listener);
    }

    /// Writes `reply` and keeps the socket open: a reader that waits for the end times out.
    async fn serve_and_hold(reply: Vec<u8>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await.unwrap();
            sock.write_all(&reply).await.unwrap();
            std::future::pending::<()>().await;
        });
        port
    }

    #[tokio::test]
    async fn an_announced_body_over_the_limit_is_refused_before_it_is_read() {
        let port =
            serve_and_hold(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\nab".to_vec()).await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(2));
        assert_eq!(t.get("/", 1000).await, Err(TransportError::TooLarge(1000)));
    }

    #[tokio::test]
    async fn a_chunked_body_stops_at_the_first_chunk_past_the_limit() {
        let mut reply = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        for _ in 0..3 {
            reply.extend_from_slice(b"200\r\n");
            reply.extend_from_slice(&[b'x'; 0x200]);
            reply.extend_from_slice(b"\r\n");
        }
        let port = serve_and_hold(reply).await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(2));
        assert_eq!(t.get("/", 1000).await, Err(TransportError::TooLarge(1000)));
    }

    #[tokio::test]
    async fn a_body_at_the_limit_is_read_whole() {
        let mut reply = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        reply.extend_from_slice(b"3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n");
        let port = serve_and_hold(reply).await;
        let t = HyperTransport::new("127.0.0.1", port, Duration::from_secs(2));
        assert_eq!(t.get("/", 5).await.unwrap(), b"abcde");
    }

    static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static GATED_LOOKUPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn gated_resolver(_: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        GATED_LOOKUPS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        drop(GATE.lock());
        Ok(vec![SocketAddr::from(([127, 0, 0, 1], port))])
    }

    #[tokio::test]
    #[expect(
        clippy::await_holding_lock,
        reason = "the lock holds the lookup thread, not this task"
    )]
    async fn a_lookup_whose_caller_is_cancelled_serves_the_next_call() {
        let (port, _server) = serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
        let t = HyperTransport::new("lms.invalid", port, Duration::from_secs(5))
            .with_resolver(gated_resolver, Duration::from_secs(5));
        let gate = GATE.lock().unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(50), t.get("/", 2))
                .await
                .is_err()
        );
        drop(gate);
        assert_eq!(t.get("/", 2).await.unwrap(), b"ok");
        assert_eq!(GATED_LOOKUPS.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    static LOOKUPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn slow_resolver(_: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        LOOKUPS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(400));
        Ok(vec![SocketAddr::from(([127, 0, 0, 1], port))])
    }

    #[tokio::test]
    async fn a_hung_lookup_times_out_and_is_not_started_twice() {
        let (port, _server) = serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
        let t = HyperTransport::new("lms.invalid", port, Duration::from_secs(5))
            .with_resolver(slow_resolver, Duration::from_millis(50))
            .with_route(routed);
        let clone = t.clone();
        assert_eq!(t.get("/", 2).await, Err(TransportError::Timeout));
        assert_eq!(clone.get("/", 2).await, Err(TransportError::Timeout));
        assert_eq!(LOOKUPS.load(std::sync::atomic::Ordering::SeqCst), 1);
        // The pending lookup is reused once it ends.
        let t = t.with_resolver(slow_resolver, Duration::from_secs(5));
        assert_eq!(t.get("/", 2).await.unwrap(), b"ok");
        assert_eq!(LOOKUPS.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    fn failing_resolver(_: &str, _: u16) -> io::Result<Vec<SocketAddr>> {
        Err(io::Error::other("no such host"))
    }

    fn empty_resolver(_: &str, _: u16) -> io::Result<Vec<SocketAddr>> {
        Ok(Vec::new())
    }

    fn routed() -> io::Result<()> {
        Ok(())
    }

    fn link_down() -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::NetworkUnreachable))
    }

    fn probe_refused() -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    #[tokio::test]
    async fn lookup_failures_are_connect_errors() {
        for resolver in [failing_resolver as Resolver, empty_resolver] {
            let t = HyperTransport::new("lms.invalid", 9000, Duration::from_secs(5))
                .with_resolver(resolver, Duration::from_secs(5))
                .with_route(routed);
            assert!(matches!(
                t.get("/", 2).await,
                Err(TransportError::Connect(_))
            ));
        }
    }

    #[tokio::test]
    async fn a_lookup_failure_with_no_route_out_is_no_network() {
        let t = HyperTransport::new("lms.invalid", 9000, Duration::from_secs(5))
            .with_resolver(failing_resolver, Duration::from_secs(5))
            .with_route(link_down);
        assert!(matches!(
            t.get("/", 2).await,
            Err(TransportError::NoNetwork(_))
        ));
        // A probe that cannot tell keeps the lookup error.
        let t = t.with_route(probe_refused);
        assert!(matches!(
            t.get("/", 2).await,
            Err(TransportError::Connect(_))
        ));
    }

    fn hung_resolver(_: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        std::thread::sleep(Duration::from_millis(200));
        Ok(vec![SocketAddr::from(([127, 0, 0, 1], port))])
    }

    #[tokio::test]
    async fn a_lookup_timeout_with_no_route_out_is_no_network() {
        let t = HyperTransport::new("lms.invalid", 9000, Duration::from_secs(5))
            .with_resolver(hung_resolver, Duration::from_millis(20))
            .with_route(link_down);
        assert!(matches!(
            t.get("/", 2).await,
            Err(TransportError::NoNetwork(_))
        ));
    }

    #[test]
    fn the_system_route_is_found_or_reported_unreachable() {
        // A host test runs with or without a network: both answers are valid, never
        // another error.
        if let Err(e) = system_route() {
            assert!(
                matches!(connect_error(e), TransportError::NoNetwork(_)),
                "unexpected probe error"
            );
        }
    }

    /// A body of no announced length, served in the given chunks.
    struct Chunks(std::collections::VecDeque<Bytes>);

    impl hyper::body::Body for Chunks {
        type Data = Bytes;
        type Error = hyper::Error;

        fn poll_frame(
            mut self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<hyper::body::Frame<Bytes>, hyper::Error>>> {
            std::task::Poll::Ready(self.0.pop_front().map(|b| Ok(hyper::body::Frame::data(b))))
        }
    }

    #[tokio::test]
    async fn a_body_of_no_length_never_reserves_past_the_limit() {
        let chunk = Bytes::from(vec![b'x'; 3000]);
        let body = Chunks(std::iter::repeat_n(chunk, 3).collect());
        let out = read_bounded(body, 10_000).await.unwrap();
        assert_eq!(out.len(), 9000);
        assert!(out.capacity() <= 10_000, "capacity {}", out.capacity());
    }

    #[test]
    fn a_network_unreachable_is_no_network() {
        assert!(matches!(
            connect_error(io::Error::from(io::ErrorKind::NetworkUnreachable)),
            TransportError::NoNetwork(_)
        ));
    }

    #[test]
    fn a_network_down_is_no_network() {
        assert!(matches!(
            connect_error(io::Error::from(io::ErrorKind::NetworkDown)),
            TransportError::NoNetwork(_)
        ));
    }

    #[test]
    fn a_host_unreachable_is_the_server_not_the_network() {
        assert!(matches!(
            connect_error(io::Error::from(io::ErrorKind::HostUnreachable)),
            TransportError::Connect(_)
        ));
        assert!(matches!(
            connect_error(io::Error::from(io::ErrorKind::ConnectionRefused)),
            TransportError::Connect(_)
        ));
    }

    #[test]
    fn ipv6_hosts_are_bracketed() {
        assert_eq!(
            HyperTransport::new("::1", 9000, Duration::ZERO).authority(),
            "[::1]:9000"
        );
        assert_eq!(
            HyperTransport::new("lms", 9000, Duration::ZERO).authority(),
            "lms:9000"
        );
    }
}
