use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant, SystemTime};

use melosik_core::{Clock, Mac, PlayerCommand, PlayerEvent};
use melosik_slimproto::{ClientMessage, ServerMessage, Strm, StrmCommand};
use melosik_testkit::FakeClock;
use melosik_testkit::fake::MemoryOutput;
use melosik_testkit::pcm;

use super::gapless::mono;
use super::{RAW, Rig, long, raw_le, start};
use crate::timeline::Timeline;
use crate::{Action, Engine, EngineConfig, EngineStatus, PlayerInfo, Session};

pub(super) const RATE: u64 = 44_100;

pub(super) fn clocked(delay: u64) -> (Rig, Arc<FakeClock>) {
    let out = MemoryOutput::new();
    out.with(|r| r.delay = delay);
    clocked_with(EngineConfig::default(), out)
}

pub(super) fn clocked_with(cfg: EngineConfig, out: MemoryOutput) -> (Rig, Arc<FakeClock>) {
    let (tx, events) = sync_channel(64);
    let status = Arc::new(EngineStatus::default());
    let clock = Arc::new(FakeClock::new(SystemTime::UNIX_EPOCH));
    let engine = Engine::new(out.clone(), cfg, status.clone(), tx).with_clock(clock.clone());
    let rig = Rig {
        engine,
        out,
        events,
        status,
    };
    (rig, clock)
}

pub(super) fn silence(frames: u64) -> Vec<i32> {
    vec![0; usize::try_from(frames).unwrap() * 2]
}

pub(super) fn elapsed(r: &Rig) -> u32 {
    r.status.elapsed_ms()
}

/// An output holding `delay` frames, before a device that adds `added` ms it does not report.
fn behind_a_device(delay: u64, added: u32) -> (Rig, Arc<FakeClock>) {
    let out = MemoryOutput::new();
    out.with(|r| r.delay = delay);
    let cfg = EngineConfig {
        output_delay_ms: added,
        ..EngineConfig::default()
    };
    clocked_with(cfg, out)
}

/// Plays `bytes` held until a timed unpause `ahead` of the fake clock, which never moves.
fn start_at(delay: u64, bytes: &[u8], ahead: Option<Duration>, behind: Duration) -> Rig {
    let (mut r, clock) = clocked(delay);
    r.stream(start(raw_le(), false), bytes, false);
    r.until(&PlayerEvent::DecoderReady);
    assert!(r.out.samples().is_empty());
    let now = clock.monotonic();
    let at = ahead.map_or(now - behind, |d| now + d);
    r.cmd(PlayerCommand::Unpause { at: Some(at) });
    r.until(&PlayerEvent::PlaybackEnded);
    r
}

#[test]
fn a_timed_start_is_heard_at_its_time_net_of_the_output_delay() {
    let r = start_at(2205, RAW, Some(Duration::from_millis(100)), Duration::ZERO);
    // 100 ms is 4410 frames, of which the 2205 already in the device play first.
    let want = [silence(2205), pcm::s16le(RAW)].concat();
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_timed_start_leaves_sooner_by_the_delay_the_output_does_not_report() {
    // 4410 frames ahead, less those of the output, less the 882 of 20 ms.
    for (delay, unreadable, want) in [
        (0, false, 3528),
        (2205, false, 1323),
        (4000, false, 0),
        (2205, true, 3528),
    ] {
        let (mut r, clock) = behind_a_device(delay, 20);
        r.out.with(|o| o.delay_fails = unreadable);
        r.stream(start(raw_le(), false), RAW, false);
        r.until(&PlayerEvent::DecoderReady);
        r.cmd(PlayerCommand::Unpause {
            at: Some(clock.monotonic() + Duration::from_millis(100)),
        });
        r.until(&PlayerEvent::PlaybackEnded);
        let want = [silence(want), pcm::s16le(RAW)].concat();
        assert!(r.out.samples() == want, "{delay} frames in the output");
    }
}

#[test]
fn elapsed_is_net_of_the_delay_the_output_does_not_report() {
    let src = long(4);
    let written = |r: &Rig| u64::try_from(r.out.samples().len() / 2).unwrap();
    let (mut r, clock) = behind_a_device(441, 20);
    r.stream(start(raw_le(), true), &src, false);
    r.until(&PlayerEvent::TrackStarted);
    r.engine.step();
    r.engine.step();
    let heard = written(&r) - 441 - 882;
    assert_eq!(u64::from(elapsed(&r)), heard * 1000 / RATE);
    // The part the output does not report is heard after it, and no further.
    r.until(&PlayerEvent::PlaybackEnded);
    r.out.with(|o| o.delay = 0);
    r.engine.step();
    clock.advance(Duration::from_secs(5));
    let shown = r.status.elapsed_now(clock.monotonic());
    assert_eq!(u64::from(shown), written(&r) * 1000 / RATE);
}

#[test]
fn a_format_change_waits_for_the_output_alone_whatever_follows_it() {
    let (mut r, _) = behind_a_device(0, 500);
    r.stream(start(raw_le(), false), &RAW[..4000], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(mono(), true), &RAW[..4000], false);
    r.cmd(PlayerCommand::Unpause { at: None });
    // The clock never moves: a wait on the added delay would never end.
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
    assert_eq!(r.out.samples().len(), 2000 + 2000);
}

#[test]
fn a_late_or_immediate_start_plays_at_once() {
    for (ahead, behind) in [
        (None, Duration::from_millis(10)),
        (Some(Duration::ZERO), Duration::ZERO),
        // Sooner than the device delay: already late once heard.
        (Some(Duration::from_millis(20)), Duration::ZERO),
    ] {
        let r = start_at(2205, RAW, ahead, behind);
        assert_eq!(r.out.samples(), pcm::s16le(RAW), "{ahead:?} {behind:?}");
    }
}

#[test]
fn the_silence_before_a_timed_start_is_not_elapsed_time() {
    let (mut r, clock) = clocked(0);
    r.stream(start(raw_le(), false), RAW, false);
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::Unpause {
        at: Some(clock.monotonic() + Duration::from_millis(500)),
    });
    for _ in 0..100 {
        if r.out.samples().len() >= silence(22_050).len() {
            break;
        }
        r.engine.step();
    }
    assert_eq!(r.out.samples(), silence(22_050));
    assert_eq!(elapsed(&r), 0);
    r.until(&PlayerEvent::PlaybackEnded);
    let frames = u64::try_from(pcm::s16le(RAW).len() / 2).unwrap();
    assert_eq!(u64::from(elapsed(&r)), frames * 1000 / RATE);
}

/// Plays `long(4)` and sends `cmd` after the first chunks.
fn midway(cmd: PlayerCommand) -> (Rig, usize) {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), true), &long(4), false);
    r.until(&PlayerEvent::TrackStarted);
    r.engine.step();
    let k = r.out.samples().len();
    assert!(k > 0);
    r.cmd(cmd);
    r.until(&PlayerEvent::PlaybackEnded);
    (r, k)
}

#[test]
fn a_timed_pause_inserts_exactly_its_silence() {
    let (r, k) = midway(PlayerCommand::PauseFor(Duration::from_millis(100)));
    let src = pcm::s16le(&long(4));
    let want = [&src[..k], &silence(4410), &src[k..]].concat();
    assert_eq!(r.out.samples(), want);
    let frames = u64::try_from(src.len() / 2).unwrap();
    assert_eq!(u64::from(elapsed(&r)), frames * 1000 / RATE);
}

#[test]
fn a_skip_drops_exactly_its_frames_and_counts_them_as_played() {
    let (r, k) = midway(PlayerCommand::Skip(Duration::from_millis(100)));
    let src = pcm::s16le(&long(4));
    let want = [&src[..k], &src[k + 4410 * 2..]].concat();
    assert_eq!(r.out.samples(), want);
    let frames = u64::try_from(src.len() / 2).unwrap();
    assert_eq!(u64::from(elapsed(&r)), frames * 1000 / RATE);
}

#[test]
fn a_timed_pause_resumes_a_paused_player_but_does_not_start_one() {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), false), RAW, false);
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::PauseFor(Duration::from_millis(10)));
    for _ in 0..50 {
        r.engine.step();
    }
    assert!(r.out.samples().is_empty());
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Pause);
    let k = r.out.samples().len();
    r.cmd(PlayerCommand::PauseFor(Duration::from_millis(10)));
    r.until(&PlayerEvent::PlaybackEnded);
    let src = pcm::s16le(RAW);
    // The unpause drops the timed pause sent before the start, as squeezelite does.
    let want = [&src[..k], &silence(441), &src[k..]].concat();
    assert_eq!(r.out.samples(), want);
}

#[test]
fn a_flush_drops_what_is_pending() {
    let (mut r, clock) = clocked(0);
    r.stream(start(raw_le(), false), RAW, false);
    r.until(&PlayerEvent::DecoderReady);
    r.cmd(PlayerCommand::PauseFor(Duration::from_millis(50)));
    r.cmd(PlayerCommand::Skip(Duration::from_millis(50)));
    r.cmd(PlayerCommand::Unpause {
        at: Some(clock.monotonic() + Duration::from_secs(5)),
    });
    r.cmd(PlayerCommand::Flush);
    r.stream(start(raw_le(), true), RAW, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));

    // Already turned into frames and partly written.
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), true), &long(4), false);
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::PauseFor(Duration::from_secs(5)));
    r.cmd(PlayerCommand::Skip(Duration::from_secs(5)));
    r.engine.step();
    let k = r.out.samples().len();
    r.cmd(PlayerCommand::Flush);
    r.stream(start(raw_le(), true), RAW, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples()[k..], pcm::s16le(RAW));
}

#[test]
fn elapsed_never_goes_back_when_the_delay_grows() {
    let (mut r, _) = clocked(0);
    r.stream(start(raw_le(), true), &long(4), false);
    r.until(&PlayerEvent::TrackStarted);
    for _ in 0..4 {
        r.engine.step();
    }
    let before = elapsed(&r);
    assert!(before > 0);
    r.out.with(|o| o.delay = 22_050);
    r.engine.step();
    assert_eq!(elapsed(&r), before);
}

#[test]
fn timeline_takes_silence_out_and_skips_in_only_once_heard() {
    let mut t = Timeline::new();
    t.audio(100);
    t.silence(30);
    t.silence(20);
    t.audio(100);
    assert_eq!(t.elapsed(120), 100, "inside the silence");
    assert_eq!(t.elapsed(0), 200);

    let mut t = Timeline::new();
    t.audio(100);
    t.skip(40);
    t.audio(100);
    assert_eq!(t.elapsed(150), 50, "skip not heard yet");
    assert_eq!(t.elapsed(50), 190);

    let mut t = Timeline::new();
    t.audio(100);
    t.silence(50);
    t.skip(40);
    t.silence(10);
    t.audio(100);
    assert_eq!(t.elapsed(115), 100);
    assert_eq!(t.elapsed(110), 140, "the skip once its silence is heard");
    assert_eq!(t.elapsed(0), 240);
}

#[test]
fn timeline_restarts_at_a_track_and_keeps_its_marks_bounded() {
    let mut t = Timeline::new();
    t.audio(500);
    t.silence(10);
    t.restart();
    t.audio(100);
    assert_eq!(t.elapsed(150), 0, "the previous track still plays");
    assert_eq!(t.elapsed(0), 100);

    let mut t = Timeline::new();
    for _ in 0..200 {
        t.silence(1);
        t.audio(1);
        t.skip(1);
    }
    assert_eq!(t.elapsed(0), 400);

    let mut t = Timeline::new();
    for _ in 0..100 {
        t.audio(1);
        t.skip(1);
    }
    // Past 64 marks, the 36 oldest skips count before they are heard.
    assert_eq!(t.elapsed(100), 36);
    assert_eq!(t.elapsed(0), 200);
}

pub(super) fn session_at(jiffies: u64) -> (Session, Instant) {
    let epoch = Instant::now();
    let s = session_on(Arc::new(EngineStatus::default()), epoch);
    (s, epoch + Duration::from_millis(jiffies))
}

pub(super) fn session_on(status: Arc<EngineStatus>, epoch: Instant) -> Session {
    let info = PlayerInfo {
        mac: Mac([0x02, 0x20, 0, 0, 0, 1]),
        name: "Kitchen".into(),
        max_rate: 48_000,
    };
    Session::new(info, status, epoch)
}

pub(super) fn unpause_at(jiffies: u64, target: u32) -> (Option<Instant>, Instant) {
    let (mut s, now) = session_at(jiffies);
    let a = s.on_server(
        ServerMessage::Strm(Strm::command(StrmCommand::Unpause, target)),
        now,
    );
    let Action::Player(PlayerCommand::Unpause { at }) = a[0] else {
        panic!("{a:?}")
    };
    // A time that is past is no wait.
    (at.filter(|&t| t > now), now)
}

#[test]
fn a_late_timed_unpause_is_still_told_from_an_untimed_one() {
    let (mut s, now) = session_at(5_000);
    for (target, want) in [(4_999, Some(now)), (15_001, Some(now)), (0, None)] {
        let a = s.on_server(
            ServerMessage::Strm(Strm::command(StrmCommand::Unpause, target)),
            now,
        );
        assert_eq!(
            a[0],
            Action::Player(PlayerCommand::Unpause { at: want }),
            "{target}"
        );
    }
}

#[test]
fn a_timed_unpause_ahead_waits_and_a_late_one_never_waits_a_wrap() {
    let ms = Duration::from_millis;
    let (at, now) = unpause_at(5_000, 5_300);
    assert_eq!(at, Some(now + ms(300)));
    let (at, now) = unpause_at(5_000, 15_000);
    assert_eq!(at, Some(now + ms(10_000)));
    for target in [5_000, 4_999, 15_001, 1] {
        assert_eq!(unpause_at(5_000, target).0, None, "{target}");
    }
    // Jiffies wrap after 2^32 ms: a target just past the wrap is ahead, one just before is late.
    let near = u64::from(u32::MAX) - 99;
    let (at, now) = unpause_at(near, 400);
    assert_eq!(at, Some(now + ms(500)));
    assert_eq!(unpause_at(near, u32::MAX - 200).0, None);
    let (at, now) = unpause_at(u64::from(u32::MAX) + 1 + 100, 600);
    assert_eq!(at, Some(now + ms(500)));
}

#[test]
fn the_sync_group_is_given_back_in_the_next_helo() {
    let lms = Ipv4Addr::new(10, 0, 0, 2);
    let (mut s, now) = session_at(0);
    let caps = |s: &mut Session| {
        let ClientMessage::Helo(h) = s.connected(lms, true) else {
            panic!()
        };
        h.capabilities
    };
    assert!(!caps(&mut s).contains("Syncgroup"));
    let serv = |group: &[u8]| ServerMessage::Serv {
        ip: lms,
        sync_group: group.to_vec(),
    };
    assert_eq!(
        s.on_server(serv(b"0123456789"), now),
        [Action::Reconnect(lms)]
    );
    assert!(caps(&mut s).ends_with(",SyncgroupID=0123456789"));
    assert!(
        !caps(&mut s).contains("Syncgroup"),
        "only the HELO right after serv carries it"
    );
    for bad in [
        &b"012345678"[..],
        b"01234567890",
        b"0123,Model",
        b"01234=6789",
    ] {
        s.on_server(serv(bad), now);
        assert!(!caps(&mut s).contains("Syncgroup"), "{bad:?}");
    }
    s.on_server(serv(b"9876543210"), now);
    s.on_server(serv(b""), now);
    assert!(!caps(&mut s).contains("Syncgroup"));
    s.on_server(serv(b"A1b2C3d4E5"), now);
    assert!(caps(&mut s).ends_with(",SyncgroupID=A1b2C3d4E5"));
}
