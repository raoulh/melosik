//! ICY streams through the HTTP reader and SlimProto: where the interval comes from, what a
//! cut or hostile body does, and what an endless stream sends.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::io::Read;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

use common::*;
use melosik_net::icy::{Icy, MAX_BLOCK, Piece};
use melosik_net::{StreamRequest, run_stream};
use melosik_player::{Dsco, EngineStatus, StreamConsumer, StreamEvent, stream_ring};
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

const PLAIN: &[u8] = b"HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\n\r\n";
const TITLE_A: &[u8] = b"StreamTitle='Alpha';";
const TITLE_B: &[u8] = b"StreamTitle='Beta';";

struct Reader {
    task: JoinHandle<()>,
    events: mpsc::Receiver<StreamEvent>,
    ring: StreamConsumer,
    status: Arc<EngineStatus>,
}

fn read(http: &Http, cont: Option<oneshot::Receiver<u32>>) -> Reader {
    let (producer, ring) = stream_ring(RING);
    let (tx, events) = mpsc::channel(4);
    let status = Arc::new(EngineStatus::default());
    let req = StreamRequest {
        addr: http.addr(),
        request: http_get("/radio"),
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

    /// Everything up to and including `Closed`, without the connection events.
    async fn until_closed(&mut self) -> (Vec<Vec<u8>>, Dsco) {
        let mut metas = Vec::new();
        loop {
            match self.event().await {
                StreamEvent::Meta(m) => metas.push(m),
                StreamEvent::Closed(d) => return (metas, d),
                StreamEvent::Connected | StreamEvent::Headers(_) => {}
            }
        }
    }

    fn drain(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        self.ring.read_to_end(&mut out).unwrap();
        out
    }
}

fn block(text: &[u8]) -> Vec<u8> {
    let units = text.len().div_ceil(16);
    let mut out = vec![units as u8];
    out.extend_from_slice(text);
    out.resize(1 + units * 16, 0);
    out
}

fn padded(text: &[u8]) -> Vec<u8> {
    block(text)[1..].to_vec()
}

fn audio(n: usize, seed: usize) -> Vec<u8> {
    (0..n).map(|i| ((i + seed) % 251) as u8).collect()
}

/// What the demuxer finds in `body`, in one piece.
fn demux(metaint: u32, body: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let (mut a, mut m) = (Vec::new(), Vec::new());
    let (mut icy, mut input) = (Icy::new(metaint), body);
    while let Some(p) = icy.next(&mut input) {
        match p {
            Piece::Audio(x) => a.extend_from_slice(x),
            Piece::Meta(x) => m.push(x),
        }
    }
    (a, m)
}

fn lcg(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *state >> 33
}

/// Two blocks of audio around one title, `metaint` bytes each.
fn two_titles(metaint: usize) -> (Vec<u8>, Vec<u8>) {
    let a = audio(metaint * 2 + 3, 0);
    let mut body = a[..metaint].to_vec();
    body.extend_from_slice(&block(TITLE_A));
    body.extend_from_slice(&a[metaint..metaint * 2]);
    body.extend_from_slice(&block(TITLE_B));
    body.extend_from_slice(&a[metaint * 2..]);
    (body, a)
}

#[tokio::test]
async fn the_header_interval_wins_over_cont() {
    let http = Http::new().await;
    let (cont, wait) = oneshot::channel();
    let mut r = read(&http, Some(wait));
    let (mut sock, _) = http.accept().await;
    let (body, a) = two_titles(16);
    let mut reply = b"HTTP/1.0 200 OK\r\nicy-metaint: 16\r\n\r\n".to_vec();
    reply.extend_from_slice(&body);
    sock.write_all(&reply).await.unwrap();
    // The stream never takes it: the receiver stays unread, so the send may or may not fail.
    let _ = cont.send(5);
    drop(sock);

    let (metas, end) = r.until_closed().await;
    assert_eq!(end, Dsco::Ok);
    assert_eq!(metas, [padded(TITLE_A), padded(TITLE_B)]);
    assert_eq!(r.drain(), a);
}

#[tokio::test]
async fn a_cont_of_zero_leaves_a_direct_stream_untouched() {
    let http = Http::new().await;
    let (cont, wait) = oneshot::channel();
    let mut r = read(&http, Some(wait));
    let (mut sock, _) = http.accept().await;
    let (body, _) = two_titles(16);
    let mut reply = PLAIN.to_vec();
    reply.extend_from_slice(&body);
    sock.write_all(&reply).await.unwrap();
    cont.send(0).unwrap();
    drop(sock);

    let (metas, end) = r.until_closed().await;
    assert_eq!((metas.len(), end), (0, Dsco::Ok));
    assert_eq!(r.status.bytes_received.load(Relaxed), body.len() as u64);
    assert_eq!(r.drain(), body);
}

#[tokio::test]
async fn a_stream_with_no_interval_anywhere_is_passed_through() {
    let http = Http::new().await;
    let mut r = read(&http, None);
    let (mut sock, _) = http.accept().await;
    let mut state = 9;
    let mut body: Vec<u8> = (0..6000).map(|_| lcg(&mut state) as u8).collect();
    body.extend_from_slice(&block(TITLE_A));
    let mut reply = PLAIN.to_vec();
    reply.extend_from_slice(&body);
    sock.write_all(&reply).await.unwrap();
    drop(sock);

    let (metas, end) = r.until_closed().await;
    assert_eq!((metas.len(), end), (0, Dsco::Ok));
    assert_eq!(r.status.bytes_received.load(Relaxed), body.len() as u64);
    assert_eq!(r.drain(), body);
}

#[tokio::test]
async fn a_zero_interval_in_the_headers_is_passed_through() {
    let http = Http::new().await;
    let mut r = read(&http, None);
    let (mut sock, _) = http.accept().await;
    let body = block(TITLE_A);
    let mut reply = b"ICY 200 OK\r\nicy-metaint:0\r\n\r\n".to_vec();
    reply.extend_from_slice(&body);
    sock.write_all(&reply).await.unwrap();
    drop(sock);
    let (metas, _) = r.until_closed().await;
    assert!(metas.is_empty());
    assert_eq!(r.drain(), body);
}

#[tokio::test]
async fn a_hostile_body_ends_cleanly_and_matches_the_demuxer() {
    let mut state = 0xdead_beef;
    for (round, metaint) in [1u32, 2, 7, 64, 1000].into_iter().enumerate() {
        let http = Http::new().await;
        let mut r = read(&http, None);
        let (mut sock, _) = http.accept().await;
        let n = 4000 + lcg(&mut state) as usize % 20_000;
        let mut body: Vec<u8> = (0..n).map(|_| lcg(&mut state) as u8).collect();
        if round % 2 == 0 {
            body.iter_mut().for_each(|b| *b = 0xff);
        }
        let mut reply = format!("HTTP/1.0 200 OK\r\nicy-metaint: {metaint}\r\n\r\n").into_bytes();
        reply.extend_from_slice(&body);
        let writer = tokio::spawn(async move {
            let mut rest = &reply[..];
            while !rest.is_empty() {
                let k = (1 + lcg(&mut state) as usize % 3000).min(rest.len());
                sock.write_all(&rest[..k]).await.unwrap();
                rest = &rest[k..];
            }
        });

        let (metas, end) = r.until_closed().await;
        writer.await.unwrap();
        let (want_audio, want_metas) = demux(metaint, &body);
        assert_eq!(end, Dsco::Ok, "metaint {metaint}");
        assert!(metas.iter().all(|m| m.len() <= MAX_BLOCK));
        assert_eq!(metas, want_metas, "metaint {metaint}");
        assert_eq!(
            r.status.bytes_received.load(Relaxed),
            want_audio.len() as u64
        );
        assert_eq!(r.drain(), want_audio, "metaint {metaint}");
        within(r.task).await.unwrap();
    }
}

#[tokio::test]
async fn a_response_cut_anywhere_gives_the_same_events() {
    let headers = b"HTTP/1.0 200 OK\r\nicy-metaint: 8\r\n\r\n";
    let (body, a) = two_titles(8);
    let mut reply = headers.to_vec();
    reply.extend_from_slice(&body);
    for k in 0..=reply.len() {
        let http = Http::new().await;
        let mut r = read(&http, None);
        let (mut sock, _) = http.accept().await;
        sock.write_all(&reply[..k]).await.unwrap();
        sock.flush().await.unwrap();
        tokio::task::yield_now().await;
        sock.write_all(&reply[k..]).await.unwrap();
        drop(sock);

        assert_eq!(r.event().await, StreamEvent::Connected, "cut {k}");
        assert_eq!(
            r.event().await,
            StreamEvent::Headers(headers.to_vec()),
            "cut {k}"
        );
        let (metas, end) = r.until_closed().await;
        assert_eq!(end, Dsco::Ok, "cut {k}");
        assert_eq!(metas, [padded(TITLE_A), padded(TITLE_B)], "cut {k}");
        assert_eq!(r.drain(), a, "cut {k}");
    }
}

#[tokio::test]
async fn a_server_cut_inside_a_block_reports_no_partial_title() {
    let http = Http::new().await;
    let mut r = read(&http, None);
    let (mut sock, _) = http.accept().await;
    let a = audio(16, 3);
    let mut reply = b"HTTP/1.0 200 OK\r\nicy-metaint: 16\r\n\r\n".to_vec();
    reply.extend_from_slice(&a);
    reply.extend_from_slice(&block(TITLE_A)[..11]);
    sock.write_all(&reply).await.unwrap();
    drop(sock);

    let (metas, end) = r.until_closed().await;
    assert!(metas.is_empty(), "{metas:?}");
    assert_eq!(end, Dsco::Ok);
    assert_eq!(r.status.bytes_received.load(Relaxed), 16);
    assert_eq!(r.drain(), a);
    assert!(r.ring.view().ended());
    within(r.task).await.unwrap();
}

#[tokio::test]
async fn a_server_cut_between_the_audio_and_its_length_byte_is_a_plain_end() {
    let http = Http::new().await;
    let mut r = read(&http, None);
    let (mut sock, _) = http.accept().await;
    let a = audio(32, 1);
    let mut reply = b"HTTP/1.0 200 OK\r\nicy-metaint: 16\r\n\r\n".to_vec();
    reply.extend_from_slice(&a[..16]);
    reply.push(0);
    reply.extend_from_slice(&a[16..]);
    sock.write_all(&reply).await.unwrap();
    drop(sock);
    let (metas, end) = r.until_closed().await;
    assert_eq!((metas.len(), end), (0, Dsco::Ok));
    assert_eq!(r.drain(), a);
}

#[tokio::test]
async fn a_large_title_block_arrives_whole_through_a_small_event_queue() {
    let http = Http::new().await;
    let mut r = read(&http, None);
    let (mut sock, _) = http.accept().await;
    let text: Vec<u8> = (0..MAX_BLOCK).map(|i| b'a' + (i % 26) as u8).collect();
    let mut reply = b"HTTP/1.0 200 OK\r\nicy-metaint: 4\r\n\r\n".to_vec();
    for _ in 0..3 {
        reply.extend_from_slice(&[1, 2, 3, 4, 0xff]);
        reply.extend_from_slice(&text);
    }
    sock.write_all(&reply).await.unwrap();
    drop(sock);
    let (metas, end) = r.until_closed().await;
    assert_eq!(end, Dsco::Ok);
    assert_eq!(metas, [text.clone(), text.clone(), text]);
    assert_eq!(r.status.bytes_received.load(Relaxed), 12);
}

/// Starts a radio on `autostart` and returns what LMS has to answer with.
async fn radio(autostart: u8) -> (Player, Conn, Http, tokio::net::TcpStream) {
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
    s[1] = autostart;
    conn.send(b"strm", &s).await;
    let (sock, _) = http.accept().await;
    (p, conn, http, sock)
}

fn cont(metaint: u32) -> Vec<u8> {
    let mut c = metaint.to_be_bytes().to_vec();
    c.push(0);
    c
}

#[tokio::test]
async fn a_stream_that_lms_does_not_mark_direct_ignores_cont() {
    let (p, mut conn, _http, mut sock) = radio(b'1').await;
    let (body, _) = two_titles(32);
    let mut reply = PLAIN.to_vec();
    reply.extend_from_slice(&body);
    sock.write_all(&reply).await.unwrap();
    conn.expect(b"RESP").await;
    conn.send(b"cont", &cont(32)).await;
    drop(sock);

    loop {
        let (op, d) = within(conn.frame()).await.unwrap();
        assert_ne!(&op, b"META");
        if &op == b"DSCO" {
            assert_eq!(d, [Dsco::Ok as u8]);
            break;
        }
    }
    assert_eq!(p.status.bytes_received.load(Relaxed), body.len() as u64);
    p.task.abort();
}

#[tokio::test]
async fn a_second_cont_does_not_change_the_interval() {
    let (p, mut conn, _http, mut sock) = radio(b'3').await;
    let (body, a) = two_titles(32);
    let mut reply = PLAIN.to_vec();
    reply.extend_from_slice(&body);
    sock.write_all(&reply).await.unwrap();
    conn.expect(b"RESP").await;
    conn.send(b"cont", &cont(32)).await;
    conn.send(b"cont", &cont(5)).await;
    drop(sock);

    let mut metas = Vec::new();
    loop {
        match within(conn.frame()).await.unwrap() {
            (op, m) if &op == b"META" => metas.push(m),
            (op, _) if &op == b"DSCO" => break,
            _ => {}
        }
    }
    assert_eq!(metas, [padded(TITLE_A), padded(TITLE_B)]);
    assert_eq!(p.status.bytes_received.load(Relaxed), a.len() as u64);
    p.task.abort();
}

/// Counts frames, not time: an endless stream stays quiet however long LMS waits.
#[tokio::test]
async fn an_endless_radio_sends_no_dsco_while_it_lives() {
    let (p, mut conn, _http, mut sock) = radio(b'3').await;
    sock.write_all(PLAIN).await.unwrap();
    conn.expect(b"RESP").await;
    conn.send(b"cont", &cont(8)).await;

    let mut seen = 0;
    for i in 0..40u8 {
        let mut chunk = audio(8, i as usize);
        chunk.extend_from_slice(&block(if i % 2 == 0 { TITLE_A } else { TITLE_B }));
        sock.write_all(&chunk).await.unwrap();
        // Each block is answered by one META frame, so the loop is paced by the player.
        loop {
            let (op, d) = within(conn.frame()).await.unwrap();
            assert_ne!(&op, b"DSCO", "stream ended while alive");
            if &op == b"META" {
                assert_eq!(d, padded(if i % 2 == 0 { TITLE_A } else { TITLE_B }));
                seen += 1;
                break;
            }
        }
    }
    assert_eq!(seen, 40);
    assert_eq!(p.status.bytes_received.load(Relaxed), 40 * 8);

    drop(sock);
    loop {
        let (op, d) = within(conn.frame()).await.unwrap();
        if &op == b"DSCO" {
            assert_eq!(d, [Dsco::Ok as u8]);
            break;
        }
    }
    p.task.abort();
}

#[tokio::test]
async fn a_cont_with_no_stream_is_ignored_and_the_link_stays_up() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    conn.send(b"cont", &cont(16)).await;
    conn.send(b"cont", &[]).await;
    conn.send(b"cont", &[0xff; 3]).await;
    conn.send(b"strm", &strm(b't', 0, Ipv4Addr::UNSPECIFIED, b""))
        .await;
    conn.expect_stat(b"STMt").await;
    p.task.abort();
}
