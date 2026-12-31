//! The SlimProto connection against a fake LMS on loopback.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use common::*;
use melosik_core::{NextSearch, PlayerCommand, PlayerEvent, ServerAddress, ServerTarget};
use melosik_lms::Backoff;
use melosik_player::{Dsco, Engine, EngineCommand};
use melosik_testkit::fake::MemoryOutput;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::time::{self, Instant};

/// A discovery address where no server listens.
const UNANSWERED: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 1);

#[tokio::test]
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
    paused_clock();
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
async fn every_volume_frame_of_a_fade_reaches_the_engine() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    let gains = [65536u32, 32768, 0];
    for g in gains {
        let mut audg = vec![0; 8];
        audg.extend([1, 255]);
        audg.extend(g.to_be_bytes());
        audg.extend(g.to_be_bytes());
        conn.send(b"audg", &audg).await;
    }
    let mut played = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while played.len() < gains.len() {
        assert!(Instant::now() < deadline, "{played:?}");
        match p.engine.try_recv() {
            Ok(EngineCommand::Player(PlayerCommand::Volume(g))) => played.push(g.left),
            _ => time::sleep(Duration::from_millis(5)).await,
        }
    }
    assert_eq!(played, gains);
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
async fn a_name_chosen_on_the_player_is_kept_and_given_when_lms_asks() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    p.rename.send_replace("Bedroom".into());
    within(p.name.wait_for(|n| n == "Bedroom")).await.unwrap();
    conn.send(b"setd", b"\x00").await;
    assert_eq!(conn.expect(b"SETD").await, b"\x00Bedroom\x00");
    p.task.abort();
}

#[tokio::test]
async fn a_name_chosen_without_a_server_is_given_at_the_next_connection() {
    let gone = listener(Ipv4Addr::LOCALHOST, 0).await;
    let port = port(&gone);
    drop(gone);
    let mut p = start(config(Some("127.0.0.1"), port));
    p.rename.send_replace("Bedroom".into());
    within(p.name.wait_for(|n| n == "Bedroom")).await.unwrap();

    let lms = listener(Ipv4Addr::LOCALHOST, port).await;
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    conn.send(b"setd", b"\x00").await;
    assert_eq!(conn.expect(b"SETD").await, b"\x00Bedroom\x00");
    p.task.abort();
}

#[tokio::test]
async fn connected_is_set_once_the_server_speaks_and_cleared_when_it_goes() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut p = start(config(Some("127.0.0.1"), port(&lms)));

    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    assert!(
        p.connected.borrow().is_none(),
        "a HELO alone does not show the server serves us"
    );
    conn.send(b"setd", b"\x00Bedroom\x00").await;
    within(p.connected.wait_for(|c| *c == Some(Ipv4Addr::LOCALHOST)))
        .await
        .unwrap();

    drop(conn);
    within(p.connected.wait_for(Option::is_none)).await.unwrap();
    let mut again = Conn::accept(&lms).await;
    again.expect(b"HELO").await;
    again.send(b"setd", b"\x00Bedroom\x00").await;
    within(p.connected.wait_for(Option::is_some)).await.unwrap();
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
    paused_clock();
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    drop(lms);
    drop(p.events);
    within(p.task).await.unwrap();
}

/// The player can only tell that a server works once it says something: one that hangs up
/// right after the HELO is called again later and later, up to the ceiling.
#[tokio::test(start_paused = true)]
async fn a_server_that_hangs_up_at_once_is_called_less_and_less() {
    paused_clock();
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    Conn::accept(&lms).await.expect(b"HELO").await;
    let mut hung_up = Instant::now();
    for min_ms in [500, 1000, 2000, 4000, 4000] {
        let mut conn = Conn::accept(&lms).await;
        let gap = hung_up.elapsed();
        assert!(
            gap >= Duration::from_millis(min_ms),
            "called again after {gap:?}"
        );
        conn.expect(b"HELO").await;
        drop(conn);
        hung_up = Instant::now();
    }
    p.task.abort();
}

/// Two servers that send the player to each other: the moves are spaced like failures and
/// never follow each other at once.
#[tokio::test(start_paused = true)]
async fn servers_that_send_the_player_back_and_forth_are_called_less_and_less() {
    paused_clock();
    let a = listener(Ipv4Addr::LOCALHOST, 0).await;
    let b = listener(Ipv4Addr::new(127, 0, 0, 2), port(&a)).await;
    let p = start(config(Some("127.0.0.1"), port(&a)));
    let mut conn = Conn::accept(&a).await;
    conn.expect(b"HELO").await;
    conn.send(b"serv", &[127, 0, 0, 2]).await;
    let mut sent = Instant::now();
    for (i, min_ms) in [100, 500, 1000, 2000, 4000, 4000].into_iter().enumerate() {
        let (here, there) = if i % 2 == 0 {
            (&b, [127, 0, 0, 1])
        } else {
            (&a, [127, 0, 0, 2])
        };
        let mut conn = Conn::accept(here).await;
        let gap = sent.elapsed();
        assert!(
            gap >= Duration::from_millis(min_ms),
            "move {i} after {gap:?}"
        );
        conn.expect(b"HELO").await;
        conn.send(b"serv", &there).await;
        sent = Instant::now();
    }
    p.task.abort();
}

/// Real time with a long backoff: a single move waits the minimum gap, not a failure delay.
#[tokio::test]
async fn a_single_move_reconnects_after_the_minimum_gap() {
    let a = listener(Ipv4Addr::LOCALHOST, 0).await;
    let b = listener(Ipv4Addr::new(127, 0, 0, 2), port(&a)).await;
    let mut cfg = config(Some("127.0.0.1"), port(&a));
    cfg.backoff = Backoff::new(Duration::from_secs(5), Duration::from_secs(5));
    let p = start(cfg);
    let mut conn = Conn::accept(&a).await;
    conn.expect(b"HELO").await;
    conn.send(b"serv", &[127, 0, 0, 2]).await;
    let sent = Instant::now();
    Conn::accept(&b).await.expect(b"HELO").await;
    let gap = sent.elapsed();
    assert!(gap >= Duration::from_millis(100), "moved after {gap:?}");
    assert!(gap < Duration::from_millis(4900), "moved after {gap:?}");
    p.task.abort();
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

/// `strm s` of a FLAC track, whose body overruns the ring, up to the engine.
async fn body_in_flight(
    p: &Player,
    conn: &mut Conn,
    http: &Http,
    engine: &mut Engine<MemoryOutput>,
) -> TcpStream {
    let get = http_get("/track");
    let mut frame = strm(b's', http.port(), Ipv4Addr::UNSPECIFIED, &get);
    frame[2] = b'f';
    conn.send(b"strm", &frame).await;
    let (mut sock, _) = http.accept().await;
    sock.write_all(b"HTTP/1.0 200 OK\r\n\r\n").await.unwrap();
    within(sock.write_all(&vec![0x55; RING + 1024]))
        .await
        .unwrap();
    within(async {
        while p.status.bytes_received.load(Relaxed) < RING as u64 {
            time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    let mut streams = 0;
    for c in p.engine.try_iter() {
        streams += u32::from(matches!(c, EngineCommand::Stream(..)));
        engine.handle(c);
    }
    assert_eq!(streams, 1);
    sock
}

/// LMS starts the next track on a DSCO.
#[tokio::test]
async fn a_discarded_stream_sends_no_dsco_and_the_failure_of_the_next_one_does() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    let (mut engine, events) = engine(&p.status);

    let mut sock = body_in_flight(&p, &mut conn, &http, &mut engine).await;
    engine.handle(EngineCommand::Player(PlayerCommand::Discard));
    wait_eof(&mut sock).await;
    conn.send(b"strm", &strm(b't', 0, Ipv4Addr::UNSPECIFIED, b""))
        .await;
    loop {
        let (op, body) = within(conn.frame()).await.unwrap();
        assert_ne!(&op, b"DSCO", "the discarded stream was told: {body:?}");
        if &op == b"STAT" && body.starts_with(b"STMt") {
            break;
        }
    }

    let _sock = body_in_flight(&p, &mut conn, &http, &mut engine).await;
    let mut seen = Vec::new();
    for _ in 0..10_000 {
        engine.step();
        seen.extend(events.try_iter());
        if matches!(seen.last(), Some(PlayerEvent::DecodeError(_))) {
            break;
        }
    }
    assert!(
        matches!(seen.last(), Some(PlayerEvent::DecodeError(_))),
        "{seen:?}"
    );
    assert_eq!(conn.expect(b"DSCO").await, [Dsco::LocalReset as u8]);
    p.task.abort();
}

/// The next track asked before the player saw the end of the discarded one.
#[tokio::test]
async fn a_stream_right_after_a_discard_is_followed_as_any_other() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    let (mut engine, _events) = engine(&p.status);

    let _first = body_in_flight(&p, &mut conn, &http, &mut engine).await;
    engine.handle(EngineCommand::Player(PlayerCommand::Discard));
    let _second = body_in_flight(&p, &mut conn, &http, &mut engine).await;
    engine.handle(EngineCommand::Player(PlayerCommand::Stop));
    assert_eq!(conn.expect(b"DSCO").await, [Dsco::LocalReset as u8]);
    p.task.abort();
}

/// Unanswered searches go out at 0, 0.5, 1.5 and 3.5 s. A count taken at a clock time can only
/// lag behind the sends, so a slow loopback packet cannot fail the "not yet" checks.
#[tokio::test(start_paused = true)]
async fn an_unanswered_search_is_retried_after_growing_delays() {
    paused_clock();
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

const SECOND_SERVER: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);

fn chosen(host: &str, answered: Option<Ipv4Addr>) -> ServerTarget {
    ServerTarget {
        address: Some(ServerAddress {
            host: host.into(),
            port: 9000,
        }),
        answered,
    }
}

/// A discovery port where nobody answers.
async fn deserted(cfg: &mut melosik_net::SlimprotoConfig) -> UdpSocket {
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    cfg.discovery = udp.local_addr().unwrap();
    udp
}

#[tokio::test(start_paused = true)]
async fn a_search_without_an_answer_tells_when_the_next_one_starts() {
    paused_clock();
    let mut cfg = config(None, 1);
    let _udp = deserted(&mut cfg).await;
    let mut p = start(cfg);
    let t0 = Instant::now();

    let mut last = None;
    for (searched_ms, delay_ms) in [(5000, 500), (10_500, 1000), (16_500, 2000)] {
        let found = within(p.search.wait_for(|s| matches!(s, Some(NextSearch::At(_)))))
            .await
            .map(|s| *s)
            .unwrap();
        let Some(NextSearch::At(at)) = found else {
            unreachable!()
        };
        assert_ne!(last, found);
        last = found;
        let next = Instant::from_std(at) - t0;
        let expected = Duration::from_millis(searched_ms + delay_ms);
        assert!(
            next >= expected && next < expected + Duration::from_millis(100),
            "{next:?}, not {expected:?}"
        );
        within(p.search.wait_for(|s| *s == Some(NextSearch::Running)))
            .await
            .map(|_| ())
            .unwrap();
    }
    assert_eq!(*p.connected.borrow(), None);
    p.task.abort();
}

#[tokio::test(start_paused = true)]
async fn search_again_does_not_wait_for_the_next_search() {
    paused_clock();
    let mut cfg = config(None, 1);
    cfg.backoff = Backoff::new(Duration::from_secs(300), Duration::from_secs(300));
    let udp = deserted(&mut cfg).await;
    let mut p = start(cfg);
    let mut buf = [0u8; 512];
    within(udp.recv_from(&mut buf)).await.unwrap();
    within(p.search.wait_for(Option::is_some))
        .await
        .map(|_| ())
        .unwrap();

    let asked = Instant::now();
    p.search_again.send_replace(());
    within(p.search.wait_for(|s| *s == Some(NextSearch::Running)))
        .await
        .map(|_| ())
        .unwrap();
    assert!(asked.elapsed() < Duration::from_secs(1));
    within(udp.recv_from(&mut buf)).await.unwrap();
    p.task.abort();
}

/// A second connection of the player would be waiting by now.
async fn not_called(lms: &TcpListener) {
    tokio::select! {
        biased;
        _ = lms.accept() => panic!("a second connection"),
        () = tokio::task::yield_now() => {}
    }
}

#[tokio::test]
async fn search_again_ends_the_wait_of_a_lost_link_and_leaves_one_that_is_up() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut cfg = config(Some("127.0.0.1"), port(&lms));
    // Longer than any guard: only the key ends it.
    cfg.backoff = Backoff::new(Duration::from_secs(3600), Duration::from_secs(3600));
    let mut p = start(cfg);
    for reconnect in [false, true, true] {
        let mut conn = Conn::accept(&lms).await;
        let helo = conn.expect(b"HELO").await;
        assert_eq!(reconnect_flag(&helo) != 0, reconnect);
        // The server has not spoken yet.
        p.search_again.send_replace(());
        conn.send(b"aude", &[1, 1]).await;
        within(p.connected.wait_for(Option::is_some))
            .await
            .map(|_| ())
            .unwrap();
        p.search_again.send_replace(());
        conn.send(b"strm", &strm(b't', 0, Ipv4Addr::UNSPECIFIED, b""))
            .await;
        conn.expect_stat(b"STMt").await;
        not_called(&lms).await;

        drop(conn);
        within(p.connected.wait_for(Option::is_none))
            .await
            .map(|_| ())
            .unwrap();
        // The presses made while the link was up do not count.
        not_called(&lms).await;
        for _ in 0..3 {
            p.search_again.send_replace(());
        }
    }
    p.task.abort();
}

#[tokio::test]
async fn a_server_that_shows_up_later_is_joined() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut cfg = config(None, port(&lms));
    cfg.discovery_wait = Duration::from_millis(20);
    cfg.backoff = Backoff::new(Duration::from_millis(20), Duration::from_millis(20));
    let udp = deserted(&mut cfg).await;
    let mut p = start(cfg);
    within(p.search.wait_for(Option::is_some))
        .await
        .map(|_| ())
        .unwrap();

    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        loop {
            let (_, from) = udp.recv_from(&mut buf).await.unwrap();
            let _ = udp.send_to(b"EJSON\x049000", from).await;
        }
    });
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    conn.send(b"aude", &[1, 1]).await;
    within(p.connected.wait_for(Option::is_some))
        .await
        .map(|_| ())
        .unwrap();
    assert_eq!(*p.search.borrow(), None);
    responder.abort();

    drop(conn);
    within(p.connected.wait_for(Option::is_none))
        .await
        .map(|_| ())
        .unwrap();
    Conn::accept(&lms).await.expect(b"HELO").await;
    assert_eq!(
        *p.search.borrow(),
        None,
        "a known server that went away is not a missing one"
    );
    p.task.abort();
}

#[tokio::test]
async fn a_chosen_server_replaces_the_one_in_use_and_stops_its_stream() {
    let old = listener(Ipv4Addr::LOCALHOST, 0).await;
    let new = listener(SECOND_SERVER, port(&old)).await;
    let http = Http::new().await;
    let mut p = start(config(Some("127.0.0.1"), port(&old)));
    let mut conn = Conn::accept(&old).await;
    conn.expect(b"HELO").await;
    conn.send(
        b"strm",
        &strm(b's', http.port(), Ipv4Addr::LOCALHOST, &http_get("/old")),
    )
    .await;
    let (mut stream, _) = http.accept().await;
    within(p.connected.wait_for(Option::is_some))
        .await
        .map(|_| ())
        .unwrap();
    while p.engine.try_recv().is_ok() {}

    p.target
        .send_replace(chosen("127.0.0.2", Some(SECOND_SERVER)));
    let mut moved = Conn::accept(&new).await;
    let helo = moved.expect(b"HELO").await;
    assert_eq!(reconnect_flag(&helo), 0);
    conn.closed_by_player().await;
    wait_eof(&mut stream).await;
    assert!(matches!(
        p.engine.try_recv(),
        Ok(EngineCommand::Player(PlayerCommand::Flush))
    ));
    moved.send(b"aude", &[1, 1]).await;
    within(p.connected.wait_for(|c| *c == Some(SECOND_SERVER)))
        .await
        .map(|_| ())
        .unwrap();
    p.task.abort();
}

/// The player joined to `lms`, its engine queue full of `Pause`.
async fn with_a_full_engine(lms: &TcpListener) -> (Player, Conn) {
    let mut cfg = config(Some("127.0.0.1"), port(lms));
    cfg.discovery = UNANSWERED;
    let p = start(cfg);
    let mut conn = Conn::accept(lms).await;
    conn.expect(b"HELO").await;
    for _ in 0..ENGINE_QUEUE {
        conn.send(b"strm", &strm(b'p', 0, Ipv4Addr::UNSPECIFIED, b""))
            .await;
        conn.expect_stat(b"STMp").await;
    }
    (p, conn)
}

/// The next command that is not one of the `Pause` of the old server.
async fn after_the_pauses(p: &Player) -> EngineCommand {
    for _ in 0..ENGINE_QUEUE {
        assert!(matches!(
            p.engine.try_recv(),
            Ok(EngineCommand::Player(PlayerCommand::Pause))
        ));
    }
    within(async {
        loop {
            if let Ok(cmd) = p.engine.try_recv() {
                return cmd;
            }
            time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
}

fn is_flush(cmd: &EngineCommand) -> bool {
    matches!(cmd, EngineCommand::Player(PlayerCommand::Flush))
}

#[tokio::test]
async fn a_full_engine_is_flushed_before_the_commands_of_the_new_server() {
    let old = listener(Ipv4Addr::LOCALHOST, 0).await;
    let new = listener(SECOND_SERVER, port(&old)).await;
    let (p, mut conn) = with_a_full_engine(&old).await;
    p.target
        .send_replace(chosen("127.0.0.2", Some(SECOND_SERVER)));
    let mut moved = Conn::accept(&new).await;
    moved.expect(b"HELO").await;
    conn.closed_by_player().await;

    let pause = strm(b'p', 0, Ipv4Addr::UNSPECIFIED, b"");
    moved.send(b"strm", &pause).await;
    moved.expect_stat(b"STMp").await;
    assert!(is_flush(&after_the_pauses(&p).await));
    moved.send(b"strm", &pause).await;
    moved.expect_stat(b"STMp").await;
    assert!(matches!(
        p.engine.try_recv(),
        Ok(EngineCommand::Player(PlayerCommand::Pause))
    ));
    p.task.abort();
}

#[tokio::test]
async fn a_full_engine_is_flushed_without_waiting_for_the_new_server() {
    for next in [chosen("127.0.0.2", None), ServerTarget::default()] {
        let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
        let (p, mut conn) = with_a_full_engine(&lms).await;
        p.target.send_replace(next);
        conn.closed_by_player().await;
        assert!(is_flush(&after_the_pauses(&p).await));
        p.task.abort();
    }
}

#[tokio::test]
async fn choosing_the_server_in_use_keeps_its_connection() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    conn.send(b"aude", &[1, 1]).await;
    within(p.connected.wait_for(Option::is_some))
        .await
        .map(|_| ())
        .unwrap();
    while p.engine.try_recv().is_ok() {}

    p.target
        .send_replace(chosen("localhost", Some(Ipv4Addr::LOCALHOST)));
    conn.send(b"setd", &[0]).await;
    conn.expect(b"SETD").await;
    conn.send(b"setd", &[0]).await;
    conn.expect(b"SETD").await;
    assert!(matches!(p.engine.try_recv(), Err(TryRecvError::Empty)));
    assert!(p.connected.borrow().is_some());
    p.task.abort();
}

#[tokio::test]
async fn a_server_can_be_chosen_while_none_is_found() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut cfg = config(None, port(&lms));
    cfg.backoff = Backoff::new(Duration::from_secs(3600), Duration::from_secs(3600));
    cfg.discovery_wait = Duration::from_millis(1);
    let _udp = deserted(&mut cfg).await;
    let mut p = start(cfg);
    within(p.search.wait_for(Option::is_some))
        .await
        .map(|_| ())
        .unwrap();

    p.target
        .send_replace(chosen("127.0.0.1", Some(Ipv4Addr::LOCALHOST)));
    Conn::accept(&lms).await.expect(b"HELO").await;
    assert_eq!(*p.search.borrow(), None);
    p.task.abort();
}

#[tokio::test]
async fn a_server_can_be_chosen_during_a_search() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut cfg = config(None, port(&lms));
    cfg.discovery_wait = Duration::from_secs(3600);
    let udp = deserted(&mut cfg).await;
    let p = start(cfg);
    let mut buf = [0u8; 512];
    within(udp.recv_from(&mut buf)).await.unwrap();

    p.target.send_replace(chosen("127.0.0.1", None));
    Conn::accept(&lms).await.expect(b"HELO").await;
    p.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_unknown_host_does_not_end_the_link() {
    paused_clock();
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let p = start(config(Some("no-such-host.invalid"), port(&lms)));
    p.events.send(PlayerEvent::TrackStarted).await.unwrap();
    time::sleep(Duration::from_secs(30)).await;
    assert!(!p.task.is_finished());
    p.task.abort();
}

static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
static LOOKUPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn hung_resolver(_: &str, _: u16) -> std::io::Result<Vec<std::net::SocketAddr>> {
    LOOKUPS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    drop(GATE.lock());
    Err(std::io::Error::other("resolver gave up"))
}

/// The lines logged on this thread, each as its message then its fields.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

#[derive(Default)]
struct Line {
    message: String,
    fields: String,
}

impl tracing::field::Visit for Line {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        } else {
            self.fields += &format!(" {}={value:?}", field.name());
        }
    }
}

impl tracing::Subscriber for Lines {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = Line::default();
        event.record(&mut line);
        let line = line.message + &line.fields;
        self.0.lock().unwrap().push(line);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

impl Lines {
    fn about(&self, what: &str) -> Vec<String> {
        let mut lines = self.0.lock().unwrap().clone();
        lines.retain(|line| line.contains(what));
        lines
    }

    fn here() -> (Self, tracing::subscriber::DefaultGuard) {
        // With a single subscriber registered, tracing lets the first thread to reach a log line
        // decide for all, and one without a subscriber would silence it here. Two unused ones,
        // registered before any capture, prevent that.
        static UNUSED: OnceLock<[tracing::Dispatch; 2]> = OnceLock::new();
        let unused = |_| tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
        UNUSED.get_or_init(|| std::array::from_fn(unused));
        let lines = Self::default();
        let guard = tracing::subscriber::set_default(lines.clone());
        (lines, guard)
    }
}

#[tokio::test]
async fn each_strm_and_each_stat_leaves_one_line_without_the_request() {
    let (log, _here) = Lines::here();
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let http = Http::new().await;
    let p = start(config(Some("127.0.0.1"), port(&lms)));
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    let mut status = strm(b't', 0, Ipv4Addr::UNSPECIFIED, b"");
    status[14..18].copy_from_slice(&1234u32.to_be_bytes());
    conn.send(b"strm", &status).await;
    conn.expect_stat(b"STMt").await;
    let get = http_get("/track?token=secret");
    let mut start = strm(b's', http.port(), Ipv4Addr::LOCALHOST, &get);
    start[2] = b'f';
    conn.send(b"strm", &start).await;
    // The first periodic STMt may leave before the STMc.
    let mut told = vec!["STMt".to_owned()];
    while told.last().unwrap() != "STMc" {
        let stat = conn.expect(b"STAT").await;
        told.push(String::from_utf8_lossy(&stat[..4]).into_owned());
    }

    let received = [
        "strm received command=Status format='p' autostart='1' time=1234",
        "strm received command=Start format='f' autostart='1' time=0",
    ];
    assert_eq!(log.about("strm"), received);
    let line = |event: &String| format!("STAT sent event={event} elapsed_ms=0 output=0");
    let sent: Vec<_> = told.iter().map(line).collect();
    assert_eq!(log.about("STAT sent")[..sent.len()], sent);
    assert_eq!(log.about("STMc").len(), 1);
    p.task.abort();
}

#[test]
fn a_hung_lookup_is_never_doubled_and_leaves_a_pool_thread_free() {
    // Declared in this order so that, on a failed assert, the gate is released before the
    // runtime drop waits for the resolver thread.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(2)
        .build()
        .unwrap();
    let (log, _here) = Lines::here();
    let gate = GATE.lock().unwrap();
    rt.block_on(async {
        let mut cfg = config(Some("lms.invalid"), 3483);
        cfg.connect_timeout = Duration::from_millis(20);
        cfg.backoff = Backoff::new(Duration::from_millis(10), Duration::from_millis(20));
        cfg.resolver = hung_resolver;
        let p = start(cfg);
        within(async {
            while log.about("timed out").len() < 3 {
                time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await;
        assert_eq!(LOOKUPS.load(std::sync::atomic::Ordering::SeqCst), 1);
        let save = time::timeout(Duration::from_secs(5), tokio::task::spawn_blocking(|| 7)).await;
        assert!(
            matches!(save, Ok(Ok(7))),
            "a file write still gets a pool thread"
        );
        p.task.abort();
    });
    drop(gate);
}

fn v6_only(_: &str, port: u16) -> std::io::Result<Vec<std::net::SocketAddr>> {
    Ok(vec![std::net::SocketAddr::from((
        std::net::Ipv6Addr::LOCALHOST,
        port,
    ))])
}

fn unknown_name(_: &str, _: u16) -> std::io::Result<Vec<std::net::SocketAddr>> {
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "no such host",
    ))
}

fn panicking_resolver(_: &str, _: u16) -> std::io::Result<Vec<std::net::SocketAddr>> {
    panic!("resolver bug")
}

fn named_localhost(_: &str, port: u16) -> std::io::Result<Vec<std::net::SocketAddr>> {
    Ok(vec![
        std::net::SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, port)),
        std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
    ])
}

#[tokio::test]
async fn a_name_is_resolved_to_its_first_ipv4_address() {
    let lms = listener(Ipv4Addr::LOCALHOST, 0).await;
    let mut cfg = config(Some("lms.example"), port(&lms));
    cfg.resolver = named_localhost;
    let p = start(cfg);
    let mut conn = Conn::accept(&lms).await;
    conn.expect(b"HELO").await;
    p.task.abort();
}

#[tokio::test]
async fn a_lookup_that_fails_finds_no_ipv4_or_panics_is_retried() {
    for resolver in [
        v6_only as melosik_net::Resolver,
        unknown_name,
        panicking_resolver,
    ] {
        let mut cfg = config(Some("lms.example"), 3483);
        cfg.backoff = Backoff::new(Duration::from_millis(10), Duration::from_millis(20));
        cfg.resolver = resolver;
        let p = start(cfg);
        time::sleep(Duration::from_millis(300)).await;
        assert!(!p.task.is_finished(), "the player keeps trying");
        p.task.abort();
    }
}
