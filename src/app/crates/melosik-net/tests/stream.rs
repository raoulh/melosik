//! The HTTP stream reader against a fake HTTP server on loopback.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::io::Read;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use common::*;
use melosik_net::stream::HEADER_TIMEOUT;
use melosik_net::{StreamRequest, run_stream};
use melosik_player::{Dsco, EngineCommand, EngineStatus, StreamConsumer, StreamEvent, stream_ring};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

const HEADERS: &[u8] = b"HTTP/1.0 200 OK\r\nContent-Type: audio/x-wav\r\n\r\n";

struct Reader {
    task: JoinHandle<()>,
    events: mpsc::Receiver<StreamEvent>,
    ring: StreamConsumer,
    status: Arc<EngineStatus>,
}

fn read_from(http: &Http, ring_bytes: usize) -> Reader {
    let (producer, ring) = stream_ring(ring_bytes);
    let (tx, events) = mpsc::channel(4);
    let status = Arc::new(EngineStatus::default());
    let req = StreamRequest {
        addr: http.addr(),
        request: http_get("/track.wav"),
    };
    let task = tokio::spawn(run_stream(req, producer, Arc::clone(&status), tx));
    Reader {
        task,
        events,
        ring,
        status,
    }
}

impl Reader {
    async fn event(&mut self) -> StreamEvent {
        within(self.events.recv()).await.unwrap()
    }

    /// Real time on purpose: a stream that stalls must fail here, not at the guard.
    async fn received(&self, n: u64) {
        let wait = async {
            while self.status.bytes_received.load(Relaxed) < n {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), wait)
            .await
            .expect("the stream stalled");
    }

    fn take(&mut self, n: usize) -> Vec<u8> {
        let mut out = vec![0u8; n];
        self.ring.read_exact(&mut out).unwrap();
        out
    }
}

fn body(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

#[tokio::test]
async fn resp_carries_the_headers_and_the_body_follows() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, req) = http.accept().await;
    assert_eq!(req, http_get("/track.wav"));
    sock.write_all(HEADERS).await.unwrap();
    sock.write_all(b"RIFF").await.unwrap();

    assert_eq!(r.event().await, StreamEvent::Connected);
    assert_eq!(r.event().await, StreamEvent::Headers(HEADERS.to_vec()));
    r.received(4).await;
    assert_eq!(r.take(4), b"RIFF");
    drop(sock);
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Ok));
}

#[tokio::test]
async fn a_stream_closed_by_the_server_reports_dsco_ok() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, _) = http.accept().await;
    let data = body(3000);
    let mut reply = HEADERS.to_vec();
    reply.extend_from_slice(&data);
    sock.write_all(&reply).await.unwrap();
    drop(sock);

    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Ok));
    assert_eq!(r.status.bytes_received.load(Relaxed), 3000);
    assert_eq!(r.take(3000), data);
    assert!(r.ring.view().ended());
    within(r.task).await.unwrap();
}

/// The body read after the headers has its own count, apart from the bytes that arrived with
/// the headers.
#[tokio::test]
async fn a_body_that_follows_the_headers_is_counted() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    let data = body(3000);
    sock.write_all(&data).await.unwrap();
    drop(sock);

    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Ok));
    assert_eq!(r.status.bytes_received.load(Relaxed), 3000);
    assert_eq!(r.take(3000), data);
    within(r.task).await.unwrap();
}

#[tokio::test]
async fn headers_over_the_limit_end_the_stream() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, _) = http.accept().await;
    sock.write_all(&[b'a'; 5000]).await.unwrap();

    assert_eq!(r.event().await, StreamEvent::Connected);
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::LocalReset));
    assert_eq!(r.status.bytes_received.load(Relaxed), 0);
    wait_eof(&mut sock).await;
}

#[tokio::test]
async fn a_server_gone_before_the_headers_end_is_a_local_reset() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, _) = http.accept().await;
    sock.write_all(b"HTTP/1.0 200 OK\r\n").await.unwrap();
    drop(sock);

    assert_eq!(r.event().await, StreamEvent::Connected);
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::LocalReset));
}

#[tokio::test]
async fn an_unreachable_server_is_reported() {
    let http = Http::new().await;
    let (producer, _ring) = stream_ring(RING);
    let (tx, mut events) = mpsc::channel(4);
    let req = StreamRequest {
        addr: http.addr(),
        request: http_get("/"),
    };
    drop(http);
    run_stream(req, producer, Arc::default(), tx).await;
    assert_eq!(
        events.recv().await,
        Some(StreamEvent::Closed(Dsco::Unreachable))
    );
}

/// A server that accepts and never answers would otherwise hold the stream for ever.
#[tokio::test(start_paused = true)]
async fn a_server_silent_after_the_request_is_left_on_timeout() {
    paused_clock();
    let http = Http::new().await;
    let start = tokio::time::Instant::now();
    let mut r = read_from(&http, RING);
    let (_sock, _) = http.accept().await;
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Timeout));
    assert!(start.elapsed() >= HEADER_TIMEOUT);
}

#[tokio::test]
async fn a_full_ring_stops_reading_until_it_drains() {
    const CAP: usize = 1024;
    let http = Http::new().await;
    let mut r = read_from(&http, CAP);
    let (mut sock, _) = http.accept().await;
    // Body sent only once the headers are read: bytes read along with the headers are
    // bounded by MAX_HEADER, not by the ring.
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    tokio::time::pause();
    paused_clock();
    let data = body(8 * CAP);
    sock.write_all(&data).await.unwrap();

    r.received(CAP as u64).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(
        r.status.bytes_received.load(Relaxed),
        CAP as u64,
        "nothing is read from the socket while the ring is full"
    );

    let mut got = r.take(CAP / 2);
    r.received((CAP + CAP / 2) as u64).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(
        r.status.bytes_received.load(Relaxed),
        (CAP + CAP / 2) as u64
    );

    within(async {
        while got.len() < data.len() {
            r.received(got.len() as u64 + 1).await;
            let n = r.ring.view().available();
            got.extend(r.take(n));
        }
    })
    .await;
    assert_eq!(got, data);
    tokio::time::resume();
    drop(sock);
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Ok));
}

/// The engine consumes nothing until `min(threshold, capacity)` bytes are buffered: a reader
/// that stops short of a full ring would never let the track start. The second write is sent
/// only once the first is read, so that it cannot arrive in the same read.
async fn the_ring_fills_to_the_brim(cap: usize, first: usize) {
    let http = Http::new().await;
    let mut r = read_from(&http, cap);
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    let data = body(cap + cap / 2);
    sock.write_all(&data[..first]).await.unwrap();
    r.received(first as u64).await;
    sock.write_all(&data[first..]).await.unwrap();

    let full = async {
        while r.ring.view().available() < cap {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), full)
        .await
        .expect("the ring stopped short of full");
    let mut got = r.take(cap);
    within(async {
        while got.len() < data.len() {
            r.received(got.len() as u64 + 1).await;
            let n = r.ring.view().available();
            got.extend(r.take(n));
        }
    })
    .await;
    assert_eq!(got, data);
}

#[tokio::test]
async fn a_nearly_full_ring_is_topped_up() {
    the_ring_fills_to_the_brim(1024, 900).await;
}

#[tokio::test]
async fn a_tiny_ring_is_topped_up() {
    the_ring_fills_to_the_brim(16, 14).await;
}

#[tokio::test]
async fn a_large_ring_is_topped_up() {
    the_ring_fills_to_the_brim(256 * 1024, 256 * 1024 - 100).await;
}

/// Once the ring was full, a few freed bytes do not wake the reader: it waits for a good share,
/// a quarter of the ring here, so that a draining ring is refilled in large reads.
#[tokio::test]
async fn after_a_full_ring_reads_wait_for_a_good_share_to_be_free() {
    const CAP: usize = 1024;
    let http = Http::new().await;
    let mut r = read_from(&http, CAP);
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    tokio::time::pause();
    paused_clock();
    sock.write_all(&body(4 * CAP)).await.unwrap();
    r.received(CAP as u64).await;

    r.take(CAP / 8);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(
        r.status.bytes_received.load(Relaxed),
        CAP as u64,
        "an eighth of the ring free is not worth a read"
    );

    r.take(CAP / 4);
    r.received((CAP + CAP / 8 + CAP / 4) as u64).await;
}

#[tokio::test]
async fn a_dropped_ring_ends_the_stream() {
    let http = Http::new().await;
    let mut r = read_from(&http, 16);
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    sock.write_all(&body(64)).await.unwrap();
    r.received(16).await;
    drop(r.ring);
    assert_eq!(
        within(r.events.recv()).await,
        Some(StreamEvent::Closed(Dsco::LocalReset))
    );
    wait_eof(&mut sock).await;
}

/// `strm s` through the SlimProto connection, then `cmd` from LMS once the body flows.
async fn http_socket_closed_by(cmd: u8) {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;

    let get = http_get("/stream");
    conn.send(
        b"strm",
        &strm(b's', http.port(), Ipv4Addr::UNSPECIFIED, &get),
    )
    .await;
    let (mut sock, req) = http.accept().await;
    assert_eq!(
        req, get,
        "the request comes from strm, sent to the LMS address"
    );
    sock.write_all(HEADERS).await.unwrap();
    sock.write_all(&body(100)).await.unwrap();
    assert_eq!(conn.expect(b"RESP").await, HEADERS);
    while p.status.bytes_received.load(Relaxed) < 100 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        p.engine
            .try_iter()
            .any(|c| matches!(c, EngineCommand::Stream(..)))
    );

    conn.send(b"strm", &strm(cmd, 0, Ipv4Addr::UNSPECIFIED, b""))
        .await;
    conn.expect_stat(b"STMf").await;
    wait_eof(&mut sock).await;
    p.task.abort();
}

#[tokio::test]
async fn stop_closes_the_http_socket() {
    http_socket_closed_by(b'q').await;
}

#[tokio::test]
async fn flush_closes_the_http_socket() {
    http_socket_closed_by(b'f').await;
}

#[tokio::test]
async fn a_new_stream_replaces_the_previous_one() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;

    let get = http_get("/one");
    let s = strm(b's', http.port(), Ipv4Addr::UNSPECIFIED, &get);
    conn.send(b"strm", &s).await;
    let (mut first, _) = http.accept().await;
    conn.expect_stat(b"STMe").await;
    // Past its headers the first reader only ends if it is aborted: before them it would give
    // up on its own at the header timeout.
    first.write_all(HEADERS).await.unwrap();
    conn.expect(b"RESP").await;
    conn.send(b"strm", &s).await;
    let (mut second, _) = http.accept().await;
    wait_eof(&mut first).await;
    second.write_all(HEADERS).await.unwrap();
    drop(second);
    assert_eq!(conn.expect(b"RESP").await, HEADERS);
    assert_eq!(conn.expect(b"DSCO").await, [Dsco::Ok as u8]);
    p.task.abort();
}
