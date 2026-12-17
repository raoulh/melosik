//! A whole track: fake LMS, fake HTTP server, the real engine on its own thread and a memory
//! output. Real time, since the engine thread does not follow tokio's clock.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::net::Ipv4Addr;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Duration;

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

/// LMS queues the next stream while the last one still plays: a direct radio with its interval
/// in the headers must still stay silent until `cont`, or it would follow the track gaplessly.
#[tokio::test]
async fn a_direct_radio_queued_behind_a_playing_track_is_not_heard_before_its_cont() {
    const METAINT: usize = 1024;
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
    // Frames held in the device keep the track playing, so the radio is queued behind it.
    out.with(|r| r.delay = u64::from(u32::MAX));
    let (engine_tx, engine_rx) = sync_channel(64);
    let audio = {
        let out = out.clone();
        let status = std::sync::Arc::clone(&status);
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
    let track = pcm::s16le(RAW);
    let wait_for = |n: usize| {
        let out = out.clone();
        async move {
            while out.samples().len() < n {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
    };

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    let get = http_get("/music/1/download.wav");
    conn.send(
        b"strm",
        &strm(b's', http.port(), Ipv4Addr::UNSPECIFIED, &get),
    )
    .await;
    let (mut sock, _) = http.accept().await;
    sock.write_all(HEADERS).await.unwrap();
    sock.write_all(WAV).await.unwrap();
    drop(sock);
    conn.expect_stat(b"STMd").await;
    within(wait_for(track.len())).await;

    let mut radio = strm(
        b's',
        http.port(),
        Ipv4Addr::UNSPECIFIED,
        &http_get("/radio"),
    );
    radio[1] = b'3';
    conn.send(b"strm", &radio).await;
    let (mut sock, _) = http.accept().await;
    let mut reply = format!("HTTP/1.0 200 OK\r\nicy-metaint: {METAINT}\r\n\r\n").into_bytes();
    for chunk in WAV.chunks(METAINT) {
        reply.extend_from_slice(chunk);
        if chunk.len() == METAINT {
            reply.push(0);
        }
    }
    sock.write_all(&reply).await.unwrap();
    conn.expect(b"RESP").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(status.bytes_received.load(Relaxed), 0);
    assert_eq!(out.samples().len(), track.len(), "radio heard before cont");

    let mut cont = u32::try_from(METAINT).unwrap().to_be_bytes().to_vec();
    cont.push(0);
    conn.send(b"cont", &cont).await;
    drop(sock);
    within(wait_for(2 * track.len())).await;
    assert_eq!(out.samples(), [track.clone(), track].concat());

    task.abort();
    let _ = task.await;
    audio.join().unwrap();
    forward.join().unwrap();
}
