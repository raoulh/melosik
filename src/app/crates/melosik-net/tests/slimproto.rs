//! The SlimProto connection against a fake LMS on loopback.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::net::Ipv4Addr;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use common::*;
use melosik_core::{PlayerCommand, PlayerEvent};
use melosik_player::{Dsco, EngineCommand};
use tokio::net::UdpSocket;
use tokio::time::{self, Instant};

#[tokio::test(start_paused = true)]
async fn helo_announces_the_player_and_flags_a_reconnection() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut first = Conn::accept(&lms).await;
    let helo = first.expect(b"HELO").await;
    assert_eq!(&helo[2..8], &MAC.0);
    assert_eq!(
        reconnect_flag(&helo),
        0,
        "a first connection is not a reconnection"
    );
    drop(first);

    let mut second = Conn::accept(&lms).await;
    let helo = second.expect(b"HELO").await;
    assert_eq!(reconnect_flag(&helo), 0x4000);
    p.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_silent_server_is_left_and_called_again() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut quiet = Conn::accept(&lms).await;
    quiet.expect(b"HELO").await;
    quiet.closed_by_player().await;

    let mut next = Conn::accept(&lms).await;
    let helo = next.expect(b"HELO").await;
    assert_eq!(reconnect_flag(&helo), 0x4000);
    p.task.abort();
}

#[tokio::test]
async fn serv_moves_the_player_to_another_server() {
    let old = listener(Ipv4Addr::LOCALHOST, 0).await;
    let new = listener(Ipv4Addr::new(127, 0, 0, 2), port(&old)).await;
    let p = start(config(Some("127.0.0.1"), port(&old)));

    let mut conn = Conn::accept(&old).await;
    conn.expect(b"HELO").await;
    conn.send(b"serv", &[127, 0, 0, 2]).await;
    conn.closed_by_player().await;

    let mut moved = Conn::accept(&new).await;
    let helo = moved.expect(b"HELO").await;
    assert_eq!(
        reconnect_flag(&helo),
        0,
        "a move starts afresh on the new server"
    );
    p.task.abort();
}

#[tokio::test]
async fn a_move_to_squeezenetwork_is_ignored() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    conn.send(b"serv", &[0, 0, 0, 1]).await;
    conn.send(b"strm", &strm(b't', 0, Ipv4Addr::UNSPECIFIED, b""))
        .await;
    conn.expect_stat(b"STMt").await;
    p.task.abort();
}

#[tokio::test]
async fn unknown_and_truncated_messages_are_skipped() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    conn.send(b"zzzz", b"from a newer server").await;
    conn.send(b"strm", b"short").await;
    conn.send(b"audg", &[0; 3]).await;
    conn.send(b"strm", &strm(b't', 0, Ipv4Addr::UNSPECIFIED, b""))
        .await;
    conn.expect_stat(b"STMt").await;
    p.task.abort();
}

#[tokio::test]
async fn the_server_is_discovered_when_no_host_is_set() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut cfg = config(None, port(&lms));
    cfg.discovery = udp.local_addr().unwrap();
    // LMS only answers with a JSON port; the address is left empty so the sender's is used.
    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        loop {
            let (_, from) = udp.recv_from(&mut buf).await.unwrap();
            udp.send_to(b"ENAME\x05SalonJSON\x049000", from)
                .await
                .unwrap();
        }
    });
    let p = start(cfg);

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    responder.abort();
    p.task.abort();
}

#[tokio::test]
async fn a_name_set_by_lms_is_passed_on() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    conn.send(b"setd", b"\x00Bedroom\x00").await;
    within(p.name.wait_for(|n| n == "Bedroom")).await.unwrap();
    p.task.abort();
}

#[tokio::test]
async fn commands_reach_the_engine_and_its_events_reach_lms() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    conn.send(b"strm", &strm(b'p', 0, Ipv4Addr::UNSPECIFIED, b""))
        .await;
    conn.expect_stat(b"STMp").await;
    assert!(matches!(
        p.engine.try_recv(),
        Ok(EngineCommand::Player(PlayerCommand::Pause))
    ));

    p.events.send(PlayerEvent::TrackStarted).await.unwrap();
    conn.expect_stat(b"STMs").await;
    p.task.abort();
}

#[tokio::test]
async fn the_link_ends_when_the_engine_goes_away() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    drop(p.events);
    within(p.task).await.unwrap();
    conn.closed_by_player().await;
    assert!(matches!(
        p.engine.try_recv(),
        Err(TryRecvError::Disconnected)
    ));
}

#[tokio::test(start_paused = true)]
async fn the_link_ends_when_the_engine_goes_away_while_offline() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    drop(lms);
    drop(p.events);
    within(p.task).await.unwrap();
}

#[tokio::test]
async fn a_stream_the_engine_cannot_take_is_reported_to_lms() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    for _ in 0..ENGINE_QUEUE {
        conn.send(b"strm", &strm(b'p', 0, Ipv4Addr::UNSPECIFIED, b""))
            .await;
        conn.expect_stat(b"STMp").await;
    }

    let get = http_get("/track");
    conn.send(
        b"strm",
        &strm(b's', http.port(), Ipv4Addr::UNSPECIFIED, &get),
    )
    .await;
    // Real time on purpose: a missing report must fail here, not at the guard.
    let dsco = time::timeout(Duration::from_secs(20), conn.expect(b"DSCO"))
        .await
        .expect("the refused stream was not reported");
    assert_eq!(dsco, [Dsco::LocalReset as u8]);
    assert!(
        p.engine
            .try_iter()
            .all(|c| matches!(c, EngineCommand::Player(PlayerCommand::Pause)))
    );
    p.task.abort();
}

/// Unanswered searches go out at 0, 0.5, 1.5 and 3.5 s. A count taken at a clock time can only
/// lag behind the sends, so a slow loopback packet cannot fail the "not yet" checks.
#[tokio::test(start_paused = true)]
async fn an_unanswered_search_is_retried_after_growing_delays() {
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut cfg = config(None, 1);
    cfg.discovery = udp.local_addr().unwrap();
    cfg.discovery_wait = Duration::ZERO;
    let t0 = Instant::now();
    let p = start(cfg);

    let mut buf = [0u8; 512];
    let mut seen = 0;
    for (at_ms, at_most) in [(400, 1), (1400, 2), (3400, 3)] {
        time::sleep_until(t0 + Duration::from_millis(at_ms)).await;
        while udp.try_recv_from(&mut buf).is_ok() {
            seen += 1;
        }
        assert!(seen <= at_most, "{seen} searches before {at_ms} ms");
    }
    while seen < 4 {
        within(udp.recv_from(&mut buf)).await.unwrap();
        seen += 1;
    }
    assert!(t0.elapsed() >= Duration::from_millis(3500));
    p.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_unknown_host_does_not_end_the_link() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("no-such-host.invalid"), port(&lms)));
    p.events.send(PlayerEvent::TrackStarted).await.unwrap();
    time::sleep(Duration::from_secs(30)).await;
    assert!(!p.task.is_finished());
    p.task.abort();
}
