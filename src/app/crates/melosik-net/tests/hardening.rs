//! Cases the first-line tests leave open: moves after a cut, a chatty server under the silence
//! timeout, and the byte count of successive streams.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::net::Ipv4Addr;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use common::*;
use melosik_player::Dsco;
use tokio::io::AsyncWriteExt;
use tokio::time;

const HEADERS: &[u8] = b"HTTP/1.0 200 OK\r\n\r\n";

/// A cut sets the reconnect flag, but a later `serv` move must still start afresh on the new
/// server: the flag describes the same server coming back.
#[tokio::test]
async fn a_move_after_a_cut_is_a_fresh_connection() {
    let old = listener(Ipv4Addr::LOCALHOST, 0).await;
    let new = listener(Ipv4Addr::new(127, 0, 0, 2), port(&old)).await;
    let p = start(config(Some("127.0.0.1"), port(&old)));

    let mut first = Conn::accept(&old).await;
    first.expect(b"HELO").await;
    drop(first);

    let mut again = Conn::accept(&old).await;
    let helo = again.expect(b"HELO").await;
    assert_eq!(reconnect_flag(&helo), 0x4000);
    again.send(b"serv", &[127, 0, 0, 2]).await;
    again.closed_by_player().await;

    let mut moved = Conn::accept(&new).await;
    let helo = moved.expect(b"HELO").await;
    assert_eq!(reconnect_flag(&helo), 0);
    p.task.abort();
}

/// Messages that are skipped must not take the ones behind them in the same read: one write
/// makes them arrive together.
#[tokio::test]
async fn skipped_messages_do_not_hide_those_behind_them() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;

    let mut burst = server_frame(b"zzzz", b"from a newer server");
    burst.extend(server_frame(b"strm", b"short"));
    burst.extend(server_frame(b"audg", &[0; 3]));
    burst.extend(server_frame(
        b"strm",
        &strm(b't', 0, Ipv4Addr::UNSPECIFIED, b""),
    ));
    conn.0.write_all(&burst).await.unwrap();
    conn.expect_stat(b"STMt").await;
    p.task.abort();
}

/// Any message from the server restarts the silence timer: a server that talks more often than
/// the timeout is never left, however long the connection lasts.
#[tokio::test(start_paused = true)]
async fn a_talking_server_is_not_left_as_silent() {
    paused_clock();
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    for _ in 0..5 {
        time::sleep(Duration::from_secs(20)).await;
        conn.send(b"strm", &strm(b't', 0, Ipv4Addr::UNSPECIFIED, b""))
            .await;
        conn.expect_stat(b"STMt").await;
    }
    assert!(!p.task.is_finished());
    p.task.abort();
}

/// The byte count belongs to the stream in progress: LMS reads it back in the status of the
/// next one.
#[tokio::test]
async fn a_new_stream_starts_its_byte_count_from_zero() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;

    let s = strm(
        b's',
        http.port(),
        Ipv4Addr::UNSPECIFIED,
        &http_get("/track"),
    );
    conn.send(b"strm", &s).await;
    let (mut first, _) = http.accept().await;
    first.write_all(HEADERS).await.unwrap();
    first.write_all(&[7u8; 100]).await.unwrap();
    wait_bytes(&p, 100).await;

    conn.send(b"strm", &s).await;
    let (mut second, _) = http.accept().await;
    second.write_all(HEADERS).await.unwrap();
    second.write_all(&[9u8; 10]).await.unwrap();
    wait_bytes(&p, 10).await;
    drop(second);
    assert_eq!(conn.expect(b"DSCO").await, [Dsco::Ok as u8]);
    assert_eq!(p.status.bytes_received.load(Relaxed), 10);
    p.task.abort();
}

async fn wait_bytes(p: &Player, n: u64) {
    within(async {
        while p.status.bytes_received.load(Relaxed) < n {
            time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
}
