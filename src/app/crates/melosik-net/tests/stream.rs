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
use melosik_core::PlayerCommand;
use melosik_net::stream::{BODY_SILENCE, CONT_TIMEOUT, HEADER_TIMEOUT};
use melosik_net::{StreamRequest, run_stream};
use melosik_player::{Dsco, EngineCommand, EngineStatus, StreamConsumer, StreamEvent, stream_ring};
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

const HEADERS: &[u8] = b"HTTP/1.0 200 OK\r\nContent-Type: audio/x-wav\r\n\r\n";

struct Reader {
    task: JoinHandle<()>,
    events: mpsc::Receiver<StreamEvent>,
    ring: StreamConsumer,
    status: Arc<EngineStatus>,
}

fn read_from(http: &Http, ring_bytes: usize) -> Reader {
    read_direct(http, ring_bytes, None)
}

/// The close that should follow a `cont` that never comes, failing at once if the stream
/// waits past its limit.
async fn cont_timeout(r: &mut Reader) -> StreamEvent {
    tokio::time::timeout(CONT_TIMEOUT * 2, r.event())
        .await
        .expect("the stream outlived its wait for cont")
}

fn read_direct(http: &Http, ring_bytes: usize, cont: Option<oneshot::Receiver<u32>>) -> Reader {
    let (producer, ring) = stream_ring(ring_bytes);
    let (tx, events) = mpsc::channel(4);
    let status = Arc::new(EngineStatus::default());
    let req = StreamRequest {
        addr: http.addr(),
        request: http_get("/track.wav"),
        cont,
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

/// `audio` cut every `metaint` bytes, each cut followed by the next of `blocks` padded to 16.
fn icy_body(metaint: usize, audio: &[u8], blocks: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, chunk) in audio.chunks(metaint).enumerate() {
        out.extend_from_slice(chunk);
        if chunk.len() == metaint {
            let block = blocks[i % blocks.len()];
            let units = block.len().div_ceil(16);
            out.push(u8::try_from(units).unwrap());
            out.extend_from_slice(block);
            out.resize(out.len() + units * 16 - block.len(), 0);
        }
    }
    out
}

fn padded(block: &[u8]) -> Vec<u8> {
    let mut b = block.to_vec();
    b.resize(block.len().div_ceil(16) * 16, 0);
    b
}

const TITLE_A: &[u8] = b"StreamTitle='Alpha';";
const TITLE_B: &[u8] = b"StreamTitle='Beta - \xc3\xa9t\xc3\xa9';";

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
    assert!(r.status.stream_whole.load(Relaxed));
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
        cont: None,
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
    let data = body(8 * CAP);
    sock.write_all(&data).await.unwrap();

    r.received(CAP as u64).await;
    tokio::time::pause();
    paused_clock();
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
    // Only a little beyond the ring, so the second write never depends on socket buffers.
    let data = body(cap + 100);
    sock.write_all(&data[..first]).await.unwrap();
    r.received(first as u64).await;
    sock.write_all(&data[first..]).await.unwrap();

    let full = async {
        while r.ring.view().available() < cap {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    within(full).await;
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
    sock.write_all(&body(4 * CAP)).await.unwrap();
    r.received(CAP as u64).await;
    tokio::time::pause();
    paused_clock();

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

/// The engine wants no more of it, and the server is not to know.
#[tokio::test]
async fn a_discarded_stream_ends_without_a_word() {
    let http = Http::new().await;
    let mut r = read_from(&http, 16);
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    sock.write_all(&body(64)).await.unwrap();
    r.received(16).await;
    let (mut engine, _events) = engine(&r.status);
    engine.handle(flac_stream(r.ring));
    engine.handle(EngineCommand::Player(PlayerCommand::Discard));
    assert_eq!(within(r.events.recv()).await, None);
    wait_eof(&mut sock).await;
}

/// The body can end by itself before the reader sees that nobody takes it.
#[tokio::test]
async fn a_connection_lost_after_the_discard_is_not_told_either() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, _) = http.accept().await;
    let (mut engine, _events) = engine(&r.status);
    engine.handle(flac_stream(r.ring));
    engine.handle(EngineCommand::Player(PlayerCommand::Discard));
    sock.write_all(HEADERS).await.unwrap();
    drop(sock);
    while let Some(ev) = within(r.events.recv()).await {
        assert!(!matches!(ev, StreamEvent::Closed(_)), "{ev:?}");
    }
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
    p.status.stream_whole.store(true, Relaxed);
    conn.send(b"strm", &s).await;
    let (mut second, _) = http.accept().await;
    wait_eof(&mut first).await;
    second.write_all(HEADERS).await.unwrap();
    assert_eq!(conn.expect(b"RESP").await, HEADERS);
    assert!(!p.status.stream_whole.load(Relaxed), "left by the first");
    drop(second);
    assert_eq!(conn.expect(b"DSCO").await, [Dsco::Ok as u8]);
    assert!(p.status.stream_whole.load(Relaxed));
    p.task.abort();
}

/// The metadata blocks never reach the ring nor the byte count, wherever the reads cut them,
/// and every non-empty block is reported in order.
#[tokio::test]
async fn icy_metadata_is_taken_out_of_the_body() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, _) = http.accept().await;
    let headers = b"ICY 200 OK\r\nicy-name: Test\r\nIcy-MetaInt: 100\r\n\r\n";
    let audio = body(1050);
    let data = icy_body(100, &audio, &[TITLE_A, b"", TITLE_B, TITLE_B]);
    let mut first = headers.to_vec();
    first.extend_from_slice(&data[..150]);
    sock.write_all(&first).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert_eq!(r.event().await, StreamEvent::Headers(headers.to_vec()));
    for piece in data[150..].chunks(7) {
        sock.write_all(piece).await.unwrap();
    }
    drop(sock);

    let mut metas = Vec::new();
    loop {
        match r.event().await {
            StreamEvent::Meta(m) => metas.push(m),
            ev => {
                assert_eq!(ev, StreamEvent::Closed(Dsco::Ok));
                break;
            }
        }
    }
    let (a, b) = (padded(TITLE_A), padded(TITLE_B));
    let want = [&a, &b, &b, &a, &b, &b, &a];
    assert_eq!(metas.iter().collect::<Vec<_>>(), want);
    assert_eq!(r.status.bytes_received.load(Relaxed), 1050);
    assert_eq!(r.take(1050), audio);
    assert!(r.ring.view().ended());
}

/// squeezelite reads the interval of a direct stream from `cont` only, so the body must not
/// be read before it comes: with no interval yet, the first block would be taken for audio.
#[tokio::test]
async fn a_direct_stream_reads_its_body_with_the_interval_of_cont() {
    let http = Http::new().await;
    let (cont, wait) = oneshot::channel();
    let mut r = read_direct(&http, RING, Some(wait));
    let (mut sock, _) = http.accept().await;
    let audio = body(300);
    let mut reply = HEADERS.to_vec();
    reply.extend_from_slice(&icy_body(64, &audio, &[TITLE_A]));
    sock.write_all(&reply).await.unwrap();
    drop(sock);
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    assert_eq!(r.status.bytes_received.load(Relaxed), 0);
    cont.send(64).unwrap();
    for _ in 0..4 {
        assert_eq!(r.event().await, StreamEvent::Meta(padded(TITLE_A)));
    }
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Ok));
    assert_eq!(r.take(300), audio);
}

/// The interval in the headers does not spare a direct stream its wait for `cont`: not a
/// body byte reaches the ring before it, and it is given up at the same limit.
#[tokio::test]
async fn an_interval_in_the_headers_still_waits_for_cont() {
    let http = Http::new().await;
    let (_cont, wait) = oneshot::channel::<u32>();
    let start = tokio::time::Instant::now();
    let mut r = read_direct(&http, RING, Some(wait));
    let (mut sock, _) = http.accept().await;
    let mut reply = b"HTTP/1.0 200 OK\r\nicy-metaint: 16\r\n\r\n".to_vec();
    reply.extend_from_slice(&icy_body(16, &body(20), &[TITLE_B]));
    sock.write_all(&reply).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    tokio::time::pause();
    paused_clock();
    assert_eq!(
        cont_timeout(&mut r).await,
        StreamEvent::Closed(Dsco::Timeout)
    );
    assert!(start.elapsed() >= CONT_TIMEOUT);
    assert_eq!(r.status.bytes_received.load(Relaxed), 0);
    assert_eq!(r.ring.view().available(), 0);
    wait_eof(&mut sock).await;
}

#[tokio::test]
async fn a_direct_stream_without_cont_is_given_up() {
    let http = Http::new().await;
    let (cont, wait) = oneshot::channel::<u32>();
    let mut r = read_direct(&http, RING, Some(wait));
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    drop(cont);
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::LocalReset));
    wait_eof(&mut sock).await;
}

#[tokio::test]
async fn a_ring_dropped_while_waiting_for_cont_ends_the_stream() {
    let http = Http::new().await;
    let (cont, wait) = oneshot::channel();
    let mut r = read_direct(&http, RING, Some(wait));
    let (mut sock, _) = http.accept().await;
    let mut reply = HEADERS.to_vec();
    reply.extend_from_slice(&body(100));
    sock.write_all(&reply).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    drop(r.ring);
    cont.send(0).unwrap();
    assert_eq!(
        within(r.events.recv()).await,
        Some(StreamEvent::Closed(Dsco::LocalReset))
    );
    wait_eof(&mut sock).await;
}

/// LMS sends `cont` once it has read the RESP: a stream it never answers is given up, with
/// an error so that LMS does not take it for a track that ended.
#[tokio::test]
async fn a_direct_stream_with_no_cont_in_time_is_left_on_timeout() {
    let http = Http::new().await;
    let (_cont, wait) = oneshot::channel::<u32>();
    let start = tokio::time::Instant::now();
    let mut r = read_direct(&http, RING, Some(wait));
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    tokio::time::pause();
    paused_clock();
    assert_eq!(
        cont_timeout(&mut r).await,
        StreamEvent::Closed(Dsco::Timeout)
    );
    assert!(start.elapsed() >= CONT_TIMEOUT);
    wait_eof(&mut sock).await;
}

#[tokio::test]
async fn a_late_cont_within_the_limit_is_taken() {
    let http = Http::new().await;
    let (cont, wait) = oneshot::channel();
    let mut r = read_direct(&http, RING, Some(wait));
    let (mut sock, _) = http.accept().await;
    let mut reply = HEADERS.to_vec();
    reply.extend_from_slice(&body(10));
    sock.write_all(&reply).await.unwrap();
    drop(sock);
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    tokio::time::pause();
    paused_clock();
    tokio::time::sleep(CONT_TIMEOUT - Duration::from_secs(1)).await;
    cont.send(0).unwrap();
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Ok));
    assert_eq!(r.take(10), body(10));
}

/// A radio that goes quiet with its connection open is given up as if it had closed, and every
/// byte that comes restarts the count.
#[tokio::test]
async fn a_body_silent_while_the_ring_has_room_is_closed_as_a_cut() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, _) = http.accept().await;
    let mut reply = HEADERS.to_vec();
    reply.extend_from_slice(&body(100));
    sock.write_all(&reply).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    r.received(100).await;
    tokio::time::pause();
    paused_clock();
    // Two thirds twice: the limit falls in the second wait unless the byte restarted it.
    let part = BODY_SILENCE * 2 / 3;
    tokio::time::sleep(part).await;
    assert!(r.events.try_recv().is_err(), "closed before the limit");
    sock.write_all(&[7]).await.unwrap();
    r.received(101).await;
    let last = tokio::time::Instant::now();
    tokio::time::sleep(part).await;
    assert!(
        r.events.try_recv().is_err(),
        "the byte did not restart the count"
    );
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Ok));
    assert!(last.elapsed() + Duration::from_millis(100) >= BODY_SILENCE);
    assert!(!r.status.stream_whole.load(Relaxed));
    wait_eof(&mut sock).await;
}

/// A paused player leaves the ring full for as long as it likes: that is not a silent radio.
#[tokio::test]
async fn a_full_ring_is_never_taken_for_a_silent_body() {
    const CAP: usize = 1024;
    let http = Http::new().await;
    let mut r = read_from(&http, CAP);
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    sock.write_all(&body(2 * CAP)).await.unwrap();
    r.received(CAP as u64).await;
    tokio::time::pause();
    paused_clock();
    tokio::time::sleep(3 * BODY_SILENCE).await;
    assert!(
        r.events.try_recv().is_err(),
        "the stream ended while the ring was full"
    );
    let mut got = r.take(CAP);
    r.received(2 * CAP as u64).await;
    got.extend(r.take(CAP));
    assert_eq!(got, body(2 * CAP));
    tokio::time::resume();
    drop(sock);
    assert_eq!(r.event().await, StreamEvent::Closed(Dsco::Ok));
}

/// Metadata waits for room in the event queue: a stream whose session is gone stops.
#[tokio::test]
async fn metadata_without_a_listener_ends_the_stream() {
    let http = Http::new().await;
    let mut r = read_from(&http, RING);
    let (mut sock, _) = http.accept().await;
    sock.write_all(b"HTTP/1.0 200 OK\r\nicy-metaint: 4\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(r.event().await, StreamEvent::Connected);
    assert!(matches!(r.event().await, StreamEvent::Headers(_)));
    r.events.close();
    sock.write_all(&icy_body(4, &body(8), &[TITLE_A]))
        .await
        .unwrap();
    within(r.task).await.unwrap();
    wait_eof(&mut sock).await;
}

/// LMS sends `cont` once it read RESP; titles go back in META, each one once.
#[tokio::test]
async fn a_direct_radio_sends_its_titles_to_lms() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;

    let mut s = strm(
        b's',
        http.port(),
        Ipv4Addr::UNSPECIFIED,
        &http_get("/radio"),
    );
    s[1] = b'3';
    conn.send(b"strm", &s).await;
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    let audio = body(500);
    sock.write_all(&icy_body(32, &audio, &[TITLE_A, TITLE_A, b"", TITLE_B]))
        .await
        .unwrap();
    assert_eq!(conn.expect(b"RESP").await, HEADERS);
    let mut cont = 32u32.to_be_bytes().to_vec();
    cont.push(0);
    conn.send(b"cont", &cont).await;
    drop(sock);

    let mut metas = Vec::new();
    loop {
        match within(conn.frame()).await.unwrap() {
            (op, m) if &op == b"META" => metas.push(m),
            (op, d) if &op == b"DSCO" => {
                assert_eq!(d, [Dsco::Ok as u8]);
                break;
            }
            _ => {}
        }
    }
    let (a, b) = (padded(TITLE_A), padded(TITLE_B));
    assert_eq!(metas, [&a, &b, &a, &b, &a, &b, &a].map(Vec::clone));
    assert_eq!(p.status.bytes_received.load(Relaxed), 500);
    p.task.abort();
}
