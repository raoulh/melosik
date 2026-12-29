use std::collections::HashSet;
use std::mem::discriminant;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use melosik_core::{Gain, Mac, PcmParams, PlayerCommand, PlayerEvent, StreamFormat, Transition};
use melosik_slimproto::{Audg, ClientMessage, ServerMessage, Strm, StrmCommand};

use crate::session::FORMATS;
use crate::{
    Action, Dsco, EngineCommand, EngineStatus, KnobGain, PlayerInfo, Session, StreamEvent, lms_gain,
};

const LMS: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 2);

fn session() -> (Session, Arc<EngineStatus>, Instant) {
    let status = Arc::new(EngineStatus::default());
    let epoch = Instant::now();
    let info = PlayerInfo {
        mac: Mac([0x02, 0x20, 0, 0, 0, 1]),
        name: "Kitchen".into(),
        max_rate: 192_000,
    };
    let mut s = Session::new(info, status.clone(), epoch);
    let _ = s.connected(LMS, false);
    (s, status, epoch)
}

fn events(actions: &[Action]) -> Vec<[u8; 4]> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Send(ClientMessage::Stat(s)) => Some(s.event),
            _ => None,
        })
        .collect()
}

fn strm_start(format: u8, pcm: [u8; 4]) -> Strm {
    Strm {
        autostart: b'1',
        format,
        pcm_sample_size: pcm[0],
        pcm_sample_rate: pcm[1],
        pcm_channels: pcm[2],
        pcm_endianness: pcm[3],
        threshold_kb: 2,
        server_port: 9000,
        header: b"GET /stream.mp3?player=x HTTP/1.0\r\n\r\n".to_vec(),
        ..Strm::command(StrmCommand::Start, 0)
    }
}

#[test]
fn helo_carries_the_identity_and_the_bytes_received() {
    let (mut s, status, _) = session();
    status.bytes_received.store(1234, Relaxed);
    let ClientMessage::Helo(h) = s.connected(LMS, true) else {
        panic!()
    };
    assert_eq!(h.mac, Mac([0x02, 0x20, 0, 0, 0, 1]));
    assert!(h.reconnect);
    assert_eq!(h.bytes_received, 1234);
    let ops = if cfg!(feature = "opus") { "ops," } else { "" };
    assert_eq!(
        h.capabilities,
        format!(
            "Model=squeezelite,ModelName=Melosik,AccuratePlayPoints=1,\
             MaxSampleRate=192000,alc,aac,ogg,{ops}flc,mp3,pcm"
        )
    );
    assert_eq!(s.name(), "Kitchen");
}

#[test]
fn strm_start_opens_the_stream_between_stmf_and_stmc() {
    let (mut s, status, epoch) = session();
    status.mark_elapsed(2500, None);
    let now = epoch + Duration::from_millis(1500);
    let a = s.on_server(ServerMessage::Strm(strm_start(b'p', *b"1321")), now);
    assert_eq!(events(&a), [*b"STMf", *b"STMc"]);
    let Action::OpenStream {
        ip,
        port,
        request,
        start,
        direct,
    } = &a[1]
    else {
        panic!("{a:?}")
    };
    assert_eq!((*ip, *port), (LMS, 9000));
    assert!(request.starts_with(b"GET /stream"));
    assert!(start.autostart);
    assert!(!direct);
    assert_eq!(start.threshold, 2048);
    let want = PcmParams {
        bits: Some(16),
        rate: Some(44_100),
        channels: Some(2),
        big_endian: false,
    };
    assert_eq!(start.format, StreamFormat::Pcm(want));
    let Action::Send(ClientMessage::Stat(st)) = &a[0] else {
        panic!()
    };
    assert_eq!(
        (st.jiffies, st.elapsed_seconds, st.elapsed_ms),
        (1500, 2, 2500)
    );
}

#[test]
fn stream_formats_follow_the_strm_codes() {
    let (mut s, _, now) = session();
    let open = |s: &mut Session, strm: Strm| {
        s.on_server(ServerMessage::Strm(strm), now)
            .into_iter()
            .find_map(|a| match a {
                Action::OpenStream { ip, start, .. } => Some((ip, start)),
                _ => None,
            })
    };
    let (_, f) = open(&mut s, strm_start(b'f', *b"????")).unwrap();
    assert_eq!(f.format, StreamFormat::Flac);
    let mut mp3 = strm_start(b'm', *b"????");
    mp3.server_ip = Ipv4Addr::new(10, 0, 0, 9);
    mp3.autostart = b'0';
    let (ip, m) = open(&mut s, mp3).unwrap();
    assert_eq!(
        (ip, m.format, m.autostart),
        (Ipv4Addr::new(10, 0, 0, 9), StreamFormat::Mp3, false)
    );
    let mut direct = strm_start(b'f', *b"????");
    direct.autostart = b'3';
    // A direct stream waits for `cont` before it starts.
    assert!(!open(&mut s, direct).unwrap().1.autostart);
    let (_, p) = open(&mut s, strm_start(b'p', *b"2?10")).unwrap();
    let want = PcmParams {
        bits: Some(24),
        rate: None,
        channels: Some(1),
        big_endian: true,
    };
    assert_eq!(p.format, StreamFormat::Pcm(want));
    let (_, wide) = open(&mut s, strm_start(b'p', *b"9e21")).unwrap();
    assert_eq!(
        wide.format,
        StreamFormat::Pcm(PcmParams {
            bits: Some(80),
            rate: None,
            channels: Some(2),
            big_endian: false
        })
    );
    for (letter, want) in [
        (b'a', StreamFormat::Aac),
        (b'l', StreamFormat::Alac),
        (b'o', StreamFormat::Vorbis),
    ] {
        let (_, f) = open(&mut s, strm_start(letter, *b"????")).unwrap();
        assert_eq!(f.format, want);
    }
    let opus = s.on_server(ServerMessage::Strm(strm_start(b'u', *b"????")), now);
    let opened = opus.iter().any(
        |a| matches!(a, Action::OpenStream { start, .. } if start.format == StreamFormat::Opus),
    );
    assert_eq!(opened, cfg!(feature = "opus"), "{opus:?}");
    // DSD, which squeezelite may play and Melosik does not.
    let dsd = s.on_server(ServerMessage::Strm(strm_start(b'd', *b"????")), now);
    assert_eq!(events(&dsd), [*b"STMf", *b"STMn"]);
}

#[test]
fn every_capability_has_its_letter_and_no_other_letter_opens_a_stream() {
    let (mut s, _, now) = session();
    let ClientMessage::Helo(h) = s.connected(LMS, false) else {
        panic!()
    };
    let caps: Vec<&str> = h.capabilities.split(',').skip(4).collect();
    assert_eq!(
        caps,
        FORMATS.iter().map(|(_, cap)| *cap).collect::<Vec<_>>()
    );
    assert_eq!(caps.contains(&"ops"), cfg!(feature = "opus"));
    let mut seen = Vec::new();
    for letter in 0..=u8::MAX {
        let a = s.on_server(ServerMessage::Strm(strm_start(letter, *b"????")), now);
        match a.iter().find_map(|a| match a {
            Action::OpenStream { start, .. } => Some(start.format),
            _ => None,
        }) {
            Some(f) => seen.push((letter, f)),
            None => assert_eq!(events(&a), [*b"STMf", *b"STMn"], "{}", letter as char),
        }
    }
    let letters: Vec<u8> = seen.iter().map(|(l, _)| *l).collect();
    let mut want: Vec<u8> = FORMATS.iter().map(|(l, _)| *l).collect();
    want.sort_unstable();
    assert_eq!(letters, want);
    let formats: HashSet<_> = seen.iter().map(|(_, f)| discriminant(f)).collect();
    assert_eq!(formats.len(), FORMATS.len(), "two letters give one format");
}

#[test]
fn stop_and_flush_close_the_stream() {
    let (mut s, _, now) = session();
    for (cmd, want) in [
        (StrmCommand::Stop, PlayerCommand::Stop),
        (StrmCommand::Flush, PlayerCommand::Flush),
    ] {
        s.on_server(ServerMessage::Strm(strm_start(b'f', *b"????")), now);
        let a = s.on_server(ServerMessage::Strm(Strm::command(cmd, 0)), now);
        assert_eq!(a[0], Action::Player(want));
        assert_eq!(a[1], Action::CloseStream);
        assert_eq!(events(&a), [*b"STMf"]);
        assert!(
            s.on_tick(now + Duration::from_secs(5)).is_empty(),
            "no status once stopped"
        );
    }
}

#[test]
fn another_server_gets_nothing_of_the_last_one() {
    let (mut s, _, now) = session();
    let group = ServerMessage::Serv {
        ip: LMS,
        sync_group: b"0123456789".to_vec(),
    };
    s.on_server(group, now);
    s.on_server(ServerMessage::Strm(strm_start(b'f', *b"????")), now);
    assert_eq!(
        s.leave(),
        [Action::Player(PlayerCommand::Flush), Action::CloseStream]
    );
    assert!(
        s.on_tick(now + Duration::from_secs(5)).is_empty(),
        "no status of a stream of the last server"
    );
    let ClientMessage::Helo(helo) = s.connected(LMS, false) else {
        panic!("a HELO opens each connection");
    };
    assert!(!helo.capabilities.contains("SyncgroupID"), "{helo:?}");
}

#[test]
fn pause_unpause_and_status_answer_with_their_codes() {
    let (mut s, _, now) = session();
    let p = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Pause, 0)),
        now,
    );
    assert_eq!(p[0], Action::Player(PlayerCommand::Pause));
    assert_eq!(events(&p), [*b"STMp"]);
    let timed = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Pause, 500)),
        now,
    );
    assert_eq!(
        timed,
        [Action::Player(PlayerCommand::PauseFor(
            Duration::from_millis(500)
        ))]
    );
    let u = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Unpause, 0)),
        now,
    );
    assert_eq!(u[0], Action::Player(PlayerCommand::Unpause { at: None }));
    assert_eq!(events(&u), [*b"STMr"]);
    let timed = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Unpause, 1234)),
        now,
    );
    assert_eq!(
        timed[0],
        Action::Player(PlayerCommand::Unpause {
            at: Some(now + Duration::from_millis(1234))
        })
    );
    assert_eq!(events(&timed), [*b"STMr"]);
    let t = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Status, 77)),
        now,
    );
    let [Action::Send(ClientMessage::Stat(st))] = t.as_slice() else {
        panic!("{t:?}")
    };
    assert_eq!((st.event, st.server_timestamp), (*b"STMt", 77));
    let skip = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Skip, 250)),
        now,
    );
    assert_eq!(
        skip,
        [Action::Player(PlayerCommand::Skip(Duration::from_millis(
            250
        )))]
    );
}

#[test]
fn volume_follows_audg_and_unity_when_not_adjusted() {
    let (mut s, _, now) = session();
    let audg = |adjust| {
        ServerMessage::Audg(Audg {
            old_gain: [0; 2],
            adjust,
            preamp: 255,
            gain: [0x100, 0x200],
            sequence: None,
        })
    };
    let want = Gain {
        left: 0x100,
        right: 0x200,
    };
    assert_eq!(
        s.on_server(audg(true), now),
        [Action::Player(PlayerCommand::Volume(want))]
    );
    assert_eq!(
        s.on_server(audg(false), now),
        [Action::Player(PlayerCommand::Volume(Gain::UNITY))]
    );
}

#[test]
fn a_late_answer_to_the_knob_is_not_played() {
    let (tx, _rx) = sync_channel(4);
    let gain = KnobGain::new(tx);
    let (s, _, now) = session();
    let mut s = s.with_gain(gain.clone());
    let audg = |level, sequence| {
        ServerMessage::Audg(Audg {
            old_gain: [0; 2],
            adjust: true,
            preamp: 255,
            gain: [lms_gain(level); 2],
            sequence: Some(sequence),
        })
    };
    assert_eq!(s.on_server(audg(40, 0), now).len(), 1);
    gain.told(Some(40));
    assert!(gain.hear(42));
    assert_eq!(gain.sending(42), Some(1));
    assert!(gain.hear(44));
    assert_eq!(s.on_server(audg(42, 1), now), []);
    s.leave();
    assert!(!gain.proven(), "nothing is known of another server");
    assert_eq!(s.on_server(audg(42, 1), now).len(), 1);
}

#[test]
fn a_notch_heard_before_an_older_gain_is_handed_over_stays() {
    let (tx, rx) = sync_channel(4);
    let gain = KnobGain::new(tx.clone());
    let (s, _, now) = session();
    let mut s = s.with_gain(gain.clone());
    let audg = |level| {
        ServerMessage::Audg(Audg {
            old_gain: [0; 2],
            adjust: true,
            preamp: 255,
            gain: [lms_gain(level); 2],
            sequence: Some(0),
        })
    };
    let hand_over = |s: &Session, actions: Vec<Action>| {
        for action in actions {
            let Action::Player(PlayerCommand::Volume(told)) = action else {
                panic!("{action:?}");
            };
            s.gain()
                .pass(told, |c| tx.try_send(EngineCommand::Player(c)).is_ok());
        }
    };
    let heard = || -> Vec<u32> {
        rx.try_iter()
            .map(|c| match c {
                EngineCommand::Player(PlayerCommand::Volume(g)) => g.left,
                _ => panic!("only volumes are sent"),
            })
            .collect()
    };
    let told = s.on_server(audg(40), now);
    hand_over(&s, told);
    gain.told(Some(40));
    let told = s.on_server(audg(40), now);
    assert!(gain.hear(42));
    hand_over(&s, told);
    assert_eq!(heard(), [40, 42].map(lms_gain));

    for level in [44, 46, 48, 50] {
        gain.hear(level);
    }
    gain.release();
    assert_eq!(
        heard(),
        [44, 46, 48, 50].map(lms_gain),
        "the queue was full"
    );
    let again = s.on_tick(now);
    hand_over(&s, again);
    assert_eq!(heard(), [lms_gain(40)]);
    assert_eq!(s.on_tick(now), [], "once");
}

#[test]
fn a_name_chosen_on_the_player_answers_the_next_name_query() {
    let (mut s, _, now) = session();
    assert_eq!(
        s.rename("Chambre d'été".into()),
        [Action::Rename("Chambre d'été".into())]
    );
    let query = ServerMessage::Setd {
        id: 0,
        data: Vec::new(),
    };
    assert_eq!(
        s.on_server(query, now),
        [Action::Send(ClientMessage::Setd {
            id: 0,
            data: "Chambre d'été\0".into(),
        })]
    );
}

#[test]
fn setd_reports_and_stores_the_name() {
    let (mut s, _, now) = session();
    let reply = |n: &str| {
        Action::Send(ClientMessage::Setd {
            id: 0,
            data: [n.as_bytes(), &[0]].concat(),
        })
    };
    assert_eq!(
        s.on_server(
            ServerMessage::Setd {
                id: 0,
                data: Vec::new()
            },
            now
        ),
        [reply("Kitchen")]
    );
    let a = s.on_server(
        ServerMessage::Setd {
            id: 0,
            data: b"Bedroom\0junk".to_vec(),
        },
        now,
    );
    assert_eq!(a, [Action::Rename("Bedroom".into()), reply("Bedroom")]);
    assert_eq!(s.name(), "Bedroom");
    assert!(
        s.on_server(
            ServerMessage::Setd {
                id: 4,
                data: vec![1]
            },
            now
        )
        .is_empty()
    );
    let serv = ServerMessage::Serv {
        ip: Ipv4Addr::new(10, 0, 0, 7),
        sync_group: Vec::new(),
    };
    assert_eq!(
        s.on_server(serv, now),
        [Action::Reconnect(Ipv4Addr::new(10, 0, 0, 7))]
    );
    assert!(
        s.on_server(ServerMessage::Vers("9.0".into()), now)
            .is_empty()
    );
}

/// LMS switches the outputs with the power, which stops the stream by itself.
#[test]
fn the_power_of_the_outputs_asks_nothing_of_the_player() {
    let (mut s, _, now) = session();
    for on in [false, true] {
        let aude = ServerMessage::Aude { spdif: on, dac: on };
        assert_eq!(s.on_server(aude, now), []);
    }
}

#[test]
fn player_events_map_to_stat_codes() {
    let (mut s, _, now) = session();
    let cases = [
        (PlayerEvent::DecoderReady, *b"STMl"),
        (PlayerEvent::TrackStarted, *b"STMs"),
        (PlayerEvent::DecodeComplete, *b"STMd"),
        (PlayerEvent::DecodeError("x".into()), *b"STMn"),
        (PlayerEvent::StreamStarved, *b"STMo"),
        (PlayerEvent::OutputRefused("mono".into()), *b"STMn"),
        (PlayerEvent::PlaybackEnded, *b"STMu"),
    ];
    for (ev, code) in cases {
        assert_eq!(events(&s.on_player(&ev, now)), [code]);
    }
    let untold = [
        PlayerEvent::OutputUnderrun,
        // LMS would skip the track, and the next ones.
        PlayerEvent::OutputLost("gone".into()),
        PlayerEvent::OutputBack,
    ];
    for ev in untold {
        assert!(s.on_player(&ev, now).is_empty(), "{ev:?}");
    }
    assert!(s.on_player(&PlayerEvent::LocalSoundEnded, now).is_empty());
}

#[test]
fn status_ticks_every_second_while_a_track_plays() {
    let (mut s, _, t0) = session();
    assert!(s.on_tick(t0).is_empty(), "idle: no status");
    s.on_server(ServerMessage::Strm(strm_start(b'f', *b"????")), t0);
    assert_eq!(events(&s.on_tick(t0)), [*b"STMt"]);
    assert!(s.on_tick(t0 + Duration::from_millis(999)).is_empty());
    assert_eq!(events(&s.on_tick(t0 + Duration::from_secs(1))), [*b"STMt"]);
    s.on_player(&PlayerEvent::PlaybackEnded, t0);
    assert!(
        s.on_tick(t0 + Duration::from_secs(5)).is_empty(),
        "track over: no status"
    );
}

#[test]
fn a_lost_player_event_sends_a_status_at_once() {
    let (mut s, status, t0) = session();
    status.events_lost.store(true, Relaxed);
    assert_eq!(events(&s.on_tick(t0)), [*b"STMt"]);
    assert!(!status.events_lost.load(Relaxed));
    assert!(s.on_tick(t0 + Duration::from_secs(5)).is_empty());
}

#[test]
fn stream_events_are_reported() {
    let (mut s, _, now) = session();
    assert_eq!(
        events(&s.on_stream(StreamEvent::Connected, now)),
        [*b"STMe"]
    );
    assert_eq!(
        s.on_stream(
            StreamEvent::Headers(b"HTTP/1.0 200 OK\r\n\r\n".to_vec()),
            now
        ),
        [Action::Send(ClientMessage::Resp(
            b"HTTP/1.0 200 OK\r\n\r\n".to_vec()
        ))]
    );
    assert_eq!(
        s.on_stream(StreamEvent::Closed(Dsco::Timeout), now),
        [Action::Send(ClientMessage::Dsco(4))]
    );
    assert_eq!(
        s.on_stream(StreamEvent::Closed(Dsco::Ok), now),
        [Action::Send(ClientMessage::Dsco(0))]
    );
}

#[test]
fn autostart_2_and_3_ask_for_a_direct_stream() {
    let (mut s, _, now) = session();
    for (code, autostart, direct) in [
        (b'0', false, false),
        (b'1', true, false),
        (b'2', false, true),
        // A direct stream starts once `cont` came, not on its own.
        (b'3', false, true),
    ] {
        let mut strm = strm_start(b'm', *b"????");
        strm.autostart = code;
        let a = s.on_server(ServerMessage::Strm(strm), now);
        let Some(Action::OpenStream {
            start, direct: d, ..
        }) = a.get(1)
        else {
            panic!("{a:?}")
        };
        assert_eq!(
            (start.autostart, *d),
            (autostart, direct),
            "{}",
            code as char
        );
    }
}

fn cont(metaint: u32) -> ServerMessage {
    ServerMessage::Cont {
        metaint,
        loop_count: 0,
    }
}

fn direct(s: &mut Session, autostart: u8, now: Instant) {
    let mut strm = strm_start(b'm', *b"????");
    strm.autostart = autostart;
    let _ = s.on_server(ServerMessage::Strm(strm), now);
}

fn headers(s: &mut Session, now: Instant) {
    let _ = s.on_stream(
        StreamEvent::Headers(b"HTTP/1.0 200 OK\r\n\r\n".to_vec()),
        now,
    );
}

fn unpause() -> Action {
    Action::Player(PlayerCommand::Unpause { at: None })
}

#[test]
fn cont_hands_its_interval_to_the_stream() {
    let (mut s, _, now) = session();
    direct(&mut s, b'3', now);
    headers(&mut s, now);
    assert_eq!(s.on_server(cont(8192), now), [Action::Metaint(8192)]);
    assert!(
        s.on_server(cont(16), now).is_empty(),
        "only the first cont counts"
    );
}

/// LMS answers the RESP of a stream with `cont`: one that comes before the RESP of the
/// current stream was meant for the stream before it.
#[test]
fn a_cont_is_taken_only_after_the_resp_of_its_stream() {
    let (mut s, _, now) = session();
    assert!(s.on_server(cont(8), now).is_empty(), "no stream");
    direct(&mut s, b'3', now);
    headers(&mut s, now);
    let _ = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Stop, 0)),
        now,
    );
    direct(&mut s, b'3', now);
    assert!(s.on_server(cont(8), now).is_empty());
    assert!(s.on_player(&PlayerEvent::DecoderReady, now).is_empty());
    headers(&mut s, now);
    assert_eq!(s.on_server(cont(16), now), [Action::Metaint(16), unpause()]);
}

#[test]
fn a_stream_lms_did_not_mark_direct_ignores_cont() {
    let (mut s, _, now) = session();
    direct(&mut s, b'1', now);
    headers(&mut s, now);
    assert!(s.on_server(cont(8), now).is_empty());
    assert_eq!(
        events(&s.on_player(&PlayerEvent::DecoderReady, now)),
        [*b"STMl"]
    );
}

/// squeezelite turns autostart 2 and 3 into 0 and 1 once `cont` came: the readiness of the
/// decoder then gives STMl or the start, whichever came first.
#[test]
fn a_direct_stream_starts_or_reports_ready_only_after_cont() {
    let (mut s, _, now) = session();
    let ready = |s: &mut Session| s.on_player(&PlayerEvent::DecoderReady, now);

    direct(&mut s, b'3', now);
    headers(&mut s, now);
    assert!(ready(&mut s).is_empty());
    assert_eq!(s.on_server(cont(0), now), [Action::Metaint(0), unpause()]);

    direct(&mut s, b'3', now);
    headers(&mut s, now);
    assert_eq!(s.on_server(cont(0), now), [Action::Metaint(0)]);
    assert_eq!(ready(&mut s), [unpause()]);
    assert_eq!(
        events(&ready(&mut s)),
        [*b"STMl"],
        "a later readiness is a plain one"
    );

    direct(&mut s, b'2', now);
    headers(&mut s, now);
    assert!(ready(&mut s).is_empty());
    let a = s.on_server(cont(0), now);
    assert_eq!(a[0], Action::Metaint(0));
    assert_eq!(events(&a), [*b"STMl"]);

    direct(&mut s, b'2', now);
    headers(&mut s, now);
    assert_eq!(s.on_server(cont(0), now), [Action::Metaint(0)]);
    assert_eq!(events(&ready(&mut s)), [*b"STMl"]);

    direct(&mut s, b'3', now);
    headers(&mut s, now);
    let _ = s.on_server(cont(0), now);
    let _ = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Flush, 0)),
        now,
    );
    assert_eq!(
        events(&ready(&mut s)),
        [*b"STMl"],
        "a flush forgets the pending start"
    );
}

/// Radios repeat the title in every block: LMS hears of it once per change, and again for
/// the first title of every new stream.
#[test]
fn metadata_goes_to_lms_only_when_it_changes() {
    let (mut s, _, now) = session();
    let meta = |s: &mut Session, m: &[u8]| s.on_stream(StreamEvent::Meta(m.to_vec()), now);
    let sent = |m: &[u8]| vec![Action::Send(ClientMessage::Meta(m.to_vec()))];
    assert_eq!(meta(&mut s, b"StreamTitle='A';"), sent(b"StreamTitle='A';"));
    assert!(meta(&mut s, b"StreamTitle='A';").is_empty());
    assert_eq!(meta(&mut s, b"StreamTitle='B';"), sent(b"StreamTitle='B';"));
    assert_eq!(meta(&mut s, b"StreamTitle='A';"), sent(b"StreamTitle='A';"));
    let _ = s.on_server(ServerMessage::Strm(strm_start(b'm', *b"????")), now);
    assert_eq!(meta(&mut s, b"StreamTitle='A';"), sent(b"StreamTitle='A';"));
    assert!(meta(&mut s, b"StreamTitle='A';").is_empty());
}

#[test]
fn the_title_is_sent_again_after_a_reconnection() {
    let (mut s, _, now) = session();
    let meta = |s: &mut Session| s.on_stream(StreamEvent::Meta(b"StreamTitle='A';".to_vec()), now);
    assert_eq!(meta(&mut s).len(), 1);
    assert!(meta(&mut s).is_empty());
    let _ = s.connected(LMS, true);
    assert_eq!(
        meta(&mut s),
        [Action::Send(ClientMessage::Meta(
            b"StreamTitle='A';".to_vec()
        ))]
    );
}

#[test]
fn stat_carries_every_engine_figure() {
    let (mut s, status, t0) = session();
    status.stream_size.store(1_000_001, Relaxed);
    status.stream_fill.store(2_000_002, Relaxed);
    status.output_size.store(3_000_003, Relaxed);
    status.output_fill.store(4_000_004, Relaxed);
    // Above 2^32: the counter is 64-bit on the wire.
    status.bytes_received.store(0x1_0000_0005, Relaxed);
    status.mark_elapsed(65_432, None);
    s.on_server(ServerMessage::Strm(strm_start(b'f', *b"????")), t0);
    s.on_tick(t0);
    let a = s.on_tick(t0 + Duration::from_millis(1500));
    let [Action::Send(ClientMessage::Stat(st))] = a.as_slice() else {
        panic!("{a:?}")
    };
    assert_eq!(st.event, *b"STMt");
    assert_eq!(st.stream_buffer_size, 1_000_001);
    assert_eq!(st.stream_buffer_fullness, 2_000_002);
    assert_eq!(st.output_buffer_size, 3_000_003);
    assert_eq!(st.output_buffer_fullness, 4_000_004);
    assert_eq!(st.bytes_received, 0x1_0000_0005);
    assert_eq!(st.jiffies, 1500);
    assert_eq!(st.elapsed_ms, 65_432);
    assert_eq!(st.elapsed_seconds, 65);
}

#[test]
fn the_strm_replay_gain_reaches_the_engine_unchanged() {
    for gain in [0, 1, 0x1_0000, 0x8000, 0x2_0000, u32::MAX] {
        let (mut s, _, now) = session();
        let strm = Strm {
            replay_gain: gain,
            ..strm_start(b'p', *b"1321")
        };
        let start = s
            .on_server(ServerMessage::Strm(strm), now)
            .into_iter()
            .find_map(|a| match a {
                Action::OpenStream { start, .. } => Some(start),
                _ => None,
            })
            .expect("the stream is opened");
        assert_eq!(start.replay_gain, gain);
    }
}

#[test]
fn a_stream_without_replay_gain_carries_zero() {
    let (mut s, _, now) = session();
    let a = s.on_server(ServerMessage::Strm(strm_start(b'p', *b"1321")), now);
    let Some(Action::OpenStream { start, .. }) = a.get(1) else {
        panic!("{a:?}")
    };
    assert_eq!(start.replay_gain, 0);
}

#[test]
fn the_strm_transition_reaches_the_engine_with_its_period() {
    let cases = [
        (b'0', Transition::None),
        (b'1', Transition::Crossfade),
        (b'2', Transition::FadeIn),
        (b'3', Transition::FadeOut),
        (b'4', Transition::FadeInOut),
        (b'5', Transition::None),
        (b'x', Transition::None),
    ];
    for (code, want) in cases {
        let (mut s, _, now) = session();
        let strm = Strm {
            transition_type: code,
            transition_period: 7,
            ..strm_start(b'p', *b"1321")
        };
        let start = s
            .on_server(ServerMessage::Strm(strm), now)
            .into_iter()
            .find_map(|a| match a {
                Action::OpenStream { start, .. } => Some(start),
                _ => None,
            })
            .expect("the stream is opened");
        assert_eq!(start.transition, want, "type {:?}", char::from(code));
        assert_eq!(start.transition_secs, 7);
    }
}
