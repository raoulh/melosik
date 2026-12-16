//! A whole track: fake LMS, fake HTTP server, the real engine on its own thread and a memory
//! output. Real time, since the engine thread does not follow tokio's clock.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::net::Ipv4Addr;
use std::sync::mpsc::sync_channel;
use std::thread;

use common::*;
use melosik_player::{Engine, EngineConfig};
use melosik_testkit::fake::MemoryOutput;
use melosik_testkit::pcm;
use tokio::io::AsyncWriteExt;

const WAV: &[u8] = include_bytes!("../../melosik-player/tests/fixtures/sine.wav");
const RAW: &[u8] = include_bytes!("../../melosik-player/tests/fixtures/sine.raw");
const HEADERS: &[u8] = b"HTTP/1.0 200 OK\r\nContent-Type: audio/x-wav\r\n\r\n";

fn position(seen: &[Vec<u8>], what: &[u8]) -> usize {
    match seen.iter().position(|s| s == what) {
        Some(i) => i,
        None => panic!("{} never sent: {seen:?}", String::from_utf8_lossy(what)),
    }
}

#[tokio::test]
async fn a_track_streamed_from_lms_plays_whole_and_is_reported() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let Player {
        task,
        engine,
        events,
        status,
        ..
    } = start(config(Some("127.0.0.1"), port(&lms)));

    let out = MemoryOutput::new();
    let (engine_tx, engine_rx) = sync_channel(64);
    let audio = {
        let out = out.clone();
        thread::spawn(move || {
            Engine::new(out, EngineConfig::default(), status, engine_tx).run(&engine);
        })
    };
    let forward = thread::spawn(move || {
        for ev in engine_rx {
            if events.blocking_send(ev).is_err() {
                return;
            }
        }
    });

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    let get = http_get("/music/1/download.wav");
    conn.send(
        b"strm",
        &strm(b's', http.port(), Ipv4Addr::UNSPECIFIED, &get),
    )
    .await;
    let (mut sock, req) = http.accept().await;
    assert_eq!(req, get);
    sock.write_all(HEADERS).await.unwrap();
    sock.write_all(WAV).await.unwrap();
    drop(sock);

    // STAT events by code, RESP and DSCO by name, in the order LMS got them.
    let mut seen: Vec<Vec<u8>> = Vec::new();
    while seen.last().map(Vec::as_slice) != Some(b"STMu") {
        let (op, body) = match within(conn.frame()).await {
            Some(f) => f,
            None => panic!("connection closed, saw {seen:?}"),
        };
        match &op {
            b"STAT" if &body[..4] != b"STMt" => seen.push(body[..4].to_vec()),
            b"RESP" => {
                assert_eq!(body, HEADERS);
                seen.push(b"RESP".to_vec());
            }
            b"DSCO" => {
                assert_eq!(
                    body,
                    [0],
                    "the server closing after the body is a clean end"
                );
                seen.push(b"DSCO".to_vec());
            }
            _ => {}
        }
    }
    let at = |what: &[u8]| position(&seen, what);
    assert!(at(b"STMf") < at(b"STMc"), "{seen:?}");
    assert!(at(b"STMc") < at(b"STMe"), "{seen:?}");
    assert!(at(b"STMe") < at(b"RESP"), "{seen:?}");
    assert!(at(b"RESP") < at(b"DSCO"), "{seen:?}");
    assert!(at(b"STMs") < at(b"STMu"), "{seen:?}");
    assert!(at(b"DSCO") < at(b"STMu"), "{seen:?}");
    assert!(at(b"STMd") < at(b"STMu"), "{seen:?}");
    assert!(!seen.iter().any(|s| s == b"STMn"), "{seen:?}");

    assert_eq!(out.samples(), pcm::s16le(RAW));

    task.abort();
    let _ = task.await;
    audio.join().unwrap();
    forward.join().unwrap();
}
