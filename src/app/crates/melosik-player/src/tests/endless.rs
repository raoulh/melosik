use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Instant;

use melosik_core::{Mac, PlayerEvent};
use melosik_slimproto::{ClientMessage, ServerMessage, Strm, StrmCommand};

use super::radio::{FRAME, feed, frames, radio};
use super::*;
use crate::{Action, Dsco, PlayerInfo, Session, StreamEvent};

fn idle(r: &mut Rig, ev: &mut Vec<PlayerEvent>) {
    for _ in 0..2000 {
        r.engine.step();
    }
    ev.extend(r.events.try_iter());
}

/// A radio that stalls is waiting, not finished: only dropping the producer ends it.
#[test]
fn a_stalled_radio_waits_and_resumes_without_completing() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let mut p = radio(&mut r);
    let mut ev = Vec::new();
    for _ in 0..4 {
        feed(&mut r, &mut p, frames(), &mut ev);
    }
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    for round in 0..3 {
        let before = r.out.samples().len();
        idle(&mut r, &mut ev);
        assert!(!ev.contains(&PlayerEvent::DecodeComplete), "{round} {ev:?}");
        assert!(!ev.contains(&PlayerEvent::PlaybackEnded), "{round} {ev:?}");
        // The output waits for a second of sound after a stall before it resumes.
        for _ in 0..6 {
            feed(&mut r, &mut p, frames(), &mut ev);
        }
        assert!(
            r.out.samples().len() >= before + 3 * 11 * FRAME,
            "round {round}: {} -> {}",
            before,
            r.out.samples().len()
        );
    }
    assert!(!ev.contains(&PlayerEvent::DecodeComplete), "{ev:?}");
    drop(p);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    let complete = ev.iter().position(|e| *e == PlayerEvent::DecodeComplete);
    let ended = ev.iter().position(|e| *e == PlayerEvent::PlaybackEnded);
    assert!(complete.is_some() && complete < ended, "{ev:?}");
}

/// Nothing at all arrives and the producer lives: the engine stays quiet.
#[test]
fn a_radio_that_never_sends_a_byte_stays_open() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = radio(&mut r);
    let mut ev = Vec::new();
    idle(&mut r, &mut ev);
    idle(&mut r, &mut ev);
    assert!(!ev.contains(&PlayerEvent::DecodeComplete), "{ev:?}");
    assert!(!ev.contains(&PlayerEvent::PlaybackEnded), "{ev:?}");
    assert!(!ev.iter().any(|e| matches!(e, PlayerEvent::DecodeError(_))));
    drop(p);
}

/// The decoder waits for a packet's worth of bytes, but the probe reads past what has come: an
/// empty ring there must mean "later", not the end of the stream.
#[test]
fn a_radio_whose_first_bytes_trickle_in_starts_without_completing() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let mut p = radio(&mut r);
    let mut ev = Vec::new();
    for piece in frames().chunks(64) {
        feed(&mut r, &mut p, piece, &mut ev);
    }
    for _ in 0..4 {
        feed(&mut r, &mut p, frames(), &mut ev);
    }
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert!(
        !ev.iter().any(|e| matches!(
            e,
            PlayerEvent::DecodeComplete | PlayerEvent::PlaybackEnded | PlayerEvent::DecodeError(_)
        )),
        "{ev:?}"
    );
    drop(p);
}

fn session() -> Session {
    let info = PlayerInfo {
        mac: Mac([0x02, 0x20, 0, 0, 0, 1]),
        name: "Kitchen".into(),
        max_rate: 192_000,
    };
    let mut s = Session::new(info, Arc::new(EngineStatus::default()), Instant::now());
    let _ = s.connected(Ipv4Addr::new(10, 0, 0, 2), false);
    s
}

fn start(s: &mut Session, now: Instant) {
    let strm = Strm {
        autostart: b'3',
        format: b'm',
        threshold_kb: 2,
        server_port: 9000,
        header: b"GET /live HTTP/1.0\r\n\r\n".to_vec(),
        ..Strm::command(StrmCommand::Start, 0)
    };
    let _ = s.on_server(ServerMessage::Strm(strm), now);
}

fn meta(s: &mut Session, m: &[u8], now: Instant) -> Vec<Action> {
    s.on_stream(StreamEvent::Meta(m.to_vec()), now)
}

fn sent(m: &[u8]) -> Vec<Action> {
    vec![Action::Send(ClientMessage::Meta(m.to_vec()))]
}

/// Whatever the radio says, the session never reports a stream end by itself.
#[test]
fn titles_never_end_the_stream_from_the_session() {
    let mut s = session();
    let now = Instant::now();
    start(&mut s, now);
    for i in 0..50u8 {
        let title = format!("StreamTitle='t{i}';");
        let a = meta(&mut s, title.as_bytes(), now);
        assert_eq!(a, sent(title.as_bytes()));
        assert!(
            a.iter().all(|a| !matches!(
                a,
                Action::Send(ClientMessage::Dsco(_)) | Action::Send(ClientMessage::Stat(_))
            )),
            "{a:?}"
        );
    }
}

/// The title is the radio's bytes, not a decoded string: padding and bad UTF-8 reach LMS as is.
#[test]
fn titles_reach_lms_byte_for_byte() {
    let mut s = session();
    let now = Instant::now();
    start(&mut s, now);
    let padded = [b"StreamTitle='x';".as_slice(), &[0; 16]].concat();
    let latin1 = b"StreamTitle='caf\xe9';".to_vec();
    for m in [padded, latin1, vec![0xff, 0xfe, 0x00, b';']] {
        assert_eq!(meta(&mut s, &m, now), sent(&m));
    }
}

/// The comparison is on the raw block: a title that differs only by its padding is sent again.
#[test]
fn a_block_that_differs_only_by_its_padding_is_a_change() {
    let mut s = session();
    let now = Instant::now();
    start(&mut s, now);
    let short = b"StreamTitle='x';".to_vec();
    let long = [short.clone(), vec![0; 16]].concat();
    assert_eq!(meta(&mut s, &short, now), sent(&short));
    assert_eq!(meta(&mut s, &long, now), sent(&long));
    assert!(meta(&mut s, &long, now).is_empty());
    assert_eq!(meta(&mut s, &short, now), sent(&short));
}

#[test]
fn every_new_title_is_sent_once_whatever_the_order() {
    let mut s = session();
    let now = Instant::now();
    start(&mut s, now);
    let seq = *b"AABAAACCBB";
    let mut got = Vec::new();
    for c in seq {
        let m = [b"StreamTitle='".as_slice(), &[c], b"';"].concat();
        if !meta(&mut s, &m, now).is_empty() {
            got.push(c);
        }
    }
    assert_eq!(got, b"ABACB");
}

/// Replaying the same title after a new `strm s` must be sent again, also with no title between.
#[test]
fn a_new_stream_forgets_the_last_title_even_if_none_came_between() {
    let mut s = session();
    let now = Instant::now();
    let m = b"StreamTitle='A';";
    for _ in 0..3 {
        start(&mut s, now);
        assert_eq!(meta(&mut s, m, now), sent(m));
        assert!(meta(&mut s, m, now).is_empty());
    }
}

/// A closing stream reports its end only, and a new stream's first title is still sent.
#[test]
fn a_closed_stream_reports_the_end_and_nothing_else() {
    let mut s = session();
    let now = Instant::now();
    start(&mut s, now);
    let m = b"StreamTitle='A';";
    let _ = meta(&mut s, m, now);
    for (r, code) in [
        (Dsco::Ok, 0),
        (Dsco::LocalReset, 1),
        (Dsco::RemoteReset, 2),
        (Dsco::Unreachable, 3),
        (Dsco::Timeout, 4),
    ] {
        assert_eq!(
            s.on_stream(StreamEvent::Closed(r), now),
            [Action::Send(ClientMessage::Dsco(code))]
        );
    }
}

fn cont(metaint: u32) -> ServerMessage {
    ServerMessage::Cont {
        metaint,
        loop_count: 0,
    }
}

fn headers(s: &mut Session, now: Instant) -> Vec<Action> {
    s.on_stream(
        StreamEvent::Headers(b"HTTP/1.0 200 OK\r\n\r\n".to_vec()),
        now,
    )
}

/// The interval is the stream's business: the session hands it to the stream whose RESP LMS
/// answered, and never turns it into LMS traffic.
#[test]
fn cont_is_never_sent_back_to_lms() {
    let mut s = session();
    let now = Instant::now();
    for metaint in [0, 1, 8192, u32::MAX] {
        assert!(s.on_server(cont(metaint), now).is_empty(), "no stream");
        start(&mut s, now);
        let _ = headers(&mut s, now);
        let a = s.on_server(cont(metaint), now);
        assert_eq!(a[0], Action::Metaint(metaint));
        assert!(!a.iter().any(|a| matches!(a, Action::Send(_))), "{a:?}");
    }
}

/// A direct stream with an ICY header has its interval before `cont`, but it does not play
/// before LMS sent `cont`: the audio waits in the ring, then plays.
#[test]
fn a_direct_radio_plays_only_once_cont_came() {
    let mut s = session();
    let now = Instant::now();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    assert!(s.on_server(cont(0), now).is_empty(), "no stream yet");
    let strm = Strm {
        autostart: b'3',
        format: b'm',
        server_port: 9000,
        ..Strm::command(StrmCommand::Start, 0)
    };
    let a = s.on_server(ServerMessage::Strm(strm), now);
    let start = a
        .iter()
        .find_map(|a| match a {
            Action::OpenStream { start, direct, .. } => {
                assert!(*direct);
                Some(start.clone())
            }
            _ => None,
        })
        .expect("a stream is opened");
    assert!(!start.autostart);
    let (mut p, c) = stream_ring(64 * 1024);
    r.engine.handle(EngineCommand::Stream(
        StreamStart {
            threshold: 16,
            ..start
        },
        c,
    ));
    let _ = headers(&mut s, now);
    let mut ev = Vec::new();
    for _ in 0..4 {
        feed(&mut r, &mut p, frames(), &mut ev);
    }
    assert!(ev.contains(&PlayerEvent::DecoderReady), "{ev:?}");
    assert!(!ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    for e in &ev {
        assert!(s.on_player(e, now).is_empty(), "{e:?}");
    }
    assert!(r.out.samples().is_empty());

    for a in s.on_server(cont(8192), now) {
        match a {
            Action::Metaint(m) => assert_eq!(m, 8192),
            Action::Player(c) => r.cmd(c),
            a => panic!("{a:?}"),
        }
    }
    ev.clear();
    for _ in 0..4 {
        feed(&mut r, &mut p, frames(), &mut ev);
    }
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert!(!r.out.samples().is_empty());
}
