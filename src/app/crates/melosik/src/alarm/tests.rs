use std::sync::mpsc::{Receiver, sync_channel};

use melosik_testkit::fake::FakeRtc;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::*;

/// Wednesday 2026-12-16, 06:59:50 UTC: ten seconds before the test alarm.
fn base() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_797_404_390)
}

fn seven(volume: Option<u8>) -> LocalAlarm {
    LocalAlarm {
        id: "a".into(),
        time_s: 7 * 3600,
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume,
    }
}

fn saved(alarms: Vec<LocalAlarm>) -> Saved {
    Saved {
        alarms,
        ..Saved::default()
    }
}

fn cfg() -> AlarmConfig {
    AlarmConfig {
        fallback_delay: Duration::from_secs(50),
        catch_up_max: Duration::from_secs(30 * 60),
        snooze: Duration::from_secs(9 * 60),
        ring_max: Duration::from_secs(60 * 60),
        volume: 70,
    }
}

struct Rig {
    engine: Receiver<EngineCommand>,
    inputs: mpsc::Sender<AlarmInput>,
    server: watch::Sender<Option<Ipv4Addr>>,
    status: Arc<EngineStatus>,
    ringing: watch::Receiver<bool>,
    rtc: FakeRtc,
    dir: TempDir,
    task: JoinHandle<()>,
}

impl Rig {
    fn path(&self) -> PathBuf {
        self.dir.path().join("data").join(FILE)
    }

    fn commands(&self) -> Vec<PlayerCommand> {
        self.engine
            .try_iter()
            .map(|c| match c {
                EngineCommand::Player(p) => p,
                EngineCommand::Stream(..) => panic!("unexpected stream command"),
            })
            .collect()
    }

    async fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        for _ in 0..600 {
            if done(self) {
                return;
            }
            tokio::time::sleep(TICK).await;
        }
        panic!("{what}: not within 600 ticks");
    }
}

/// `file`: written as the alarm file before the start. `rtc`: `(fake, rtc.wake)`.
async fn rig(file: Option<&str>, rtc: Option<(FakeRtc, bool)>, queue: usize) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join(FILE);
    if let Some(text) = file {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let (engine_tx, engine) = sync_channel(queue);
    let (inputs, received) = mpsc::channel(16);
    let (server, server_rx) = watch::channel(None);
    let (ringing_tx, ringing) = watch::channel(false);
    let status = Arc::new(EngineStatus::default());
    let fake = rtc
        .as_ref()
        .map_or_else(FakeRtc::default, |(r, _)| r.clone());
    let setup = Setup {
        path,
        sound: None,
        cfg: cfg(),
        wake: rtc.as_ref().is_some_and(|(_, w)| *w),
        rtc: rtc.map(|(r, _)| Box::new(r) as Box<dyn Rtc>),
        tz: TimeZone::UTC,
    };
    let start = tokio::time::Instant::now();
    let st = status.clone();
    let task = tokio::spawn(async move {
        let alarm = Alarm::start(setup, engine_tx, ringing_tx).await;
        alarm
            .run(received, server_rx, st, move || base() + start.elapsed())
            .await;
    });
    Rig {
        engine,
        inputs,
        server,
        status,
        ringing,
        rtc: fake,
        dir,
        task,
    }
}

fn toml_of(s: &Saved) -> String {
    toml::to_string(s).unwrap()
}

fn is_play(c: &PlayerCommand) -> bool {
    matches!(c, PlayerCommand::PlayLocal(_))
}

#[test]
fn alarm_gain_is_unity_at_full_volume_and_mute_at_zero() {
    assert_eq!(alarm_gain(100), Gain::UNITY);
    assert_eq!(alarm_gain(150), Gain::UNITY);
    assert_eq!(alarm_gain(0), Gain { left: 0, right: 0 });
    // 80: 10 dB down.
    assert_eq!(alarm_gain(80).left, 20724);
    // 1: 49.5 dB down.
    assert_eq!(alarm_gain(1).left, 220);
    for v in 1..100 {
        assert!(alarm_gain(v).left < alarm_gain(v + 1).left);
        assert_eq!(alarm_gain(v).left, alarm_gain(v).right);
    }
}

#[test]
fn built_in_sound_is_two_audible_beeps_then_silence() {
    let s = built_in_sound();
    assert_eq!((s.rate, s.channels), (BUILT_IN_RATE, 2));
    assert_eq!(s.samples.len(), BUILT_IN_RATE as usize * 2);
    assert_eq!((s.gain, s.ramp), (Gain::UNITY, RAMP));
    let peak = |range: std::ops::Range<f64>| {
        let at = |t: f64| (t * f64::from(BUILT_IN_RATE)) as usize * 2;
        s.samples[at(range.start)..at(range.end)]
            .iter()
            .map(|v| v.unsigned_abs())
            .max()
            .unwrap()
    };
    assert!(peak(0.0..0.15) > 1 << 29);
    assert!(peak(0.25..0.4) > 1 << 29);
    assert_eq!(peak(0.16..0.24), 0);
    assert_eq!(peak(0.41..1.0), 0);
    assert!(s.samples.iter().all(|v| v.unsigned_abs() <= 1 << 30));
    assert_eq!(s.samples[0], 0);
}

fn wav(rate: u32, frames: usize) -> Vec<u8> {
    let data = frames * 4;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&u32::try_from(36 + data).unwrap().to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&u32::try_from(data).unwrap().to_le_bytes());
    for i in 0..frames {
        let v = i16::try_from(i % 1000).unwrap().to_le_bytes();
        b.extend_from_slice(&v);
        b.extend_from_slice(&v);
    }
    b
}

#[test]
fn configured_sound_is_decoded_with_the_alarm_ramp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bell.wav");
    std::fs::write(&path, wav(22_050, 1000)).unwrap();
    let s = load_sound(Some(&path));
    assert_eq!((s.rate, s.channels), (22_050, 2));
    assert_eq!(s.samples.len(), 2000);
    assert_eq!((s.gain, s.ramp), (Gain::UNITY, RAMP));
}

#[test]
fn missing_or_broken_sound_falls_back_to_the_built_in_one() {
    let dir = tempfile::tempdir().unwrap();
    let built_in = built_in_sound().samples;
    assert_eq!(load_sound(None).samples, built_in);
    assert_eq!(
        load_sound(Some(&dir.path().join("none.wav"))).samples,
        built_in
    );
    let junk = dir.path().join("junk.wav");
    std::fs::write(&junk, b"not a sound file").unwrap();
    assert_eq!(load_sound(Some(&junk)).samples, built_in);
}

#[test]
fn saved_alarms_are_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    assert_eq!(load_saved(&path), (Saved::default(), true));
    let s = saved(vec![seven(Some(40))]);
    std::fs::write(&path, toml_of(&s)).unwrap();
    assert_eq!(load_saved(&path), (s, true));
}

#[test]
fn unreadable_alarm_file_is_set_aside_and_defaults_are_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    std::fs::write(&path, "alarms = {{ broken").unwrap();
    assert_eq!(load_saved(&path), (Saved::default(), true));
    assert!(!path.exists());
    let bad = dir.path().join(format!("{FILE}.bad"));
    assert_eq!(std::fs::read_to_string(bad).unwrap(), "alarms = {{ broken");
}

#[test]
fn alarm_file_from_a_newer_app_is_kept_and_not_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    let newer = format!("version = {}\nfuture = true\n", FILE_VERSION + 1);
    std::fs::write(&path, &newer).unwrap();
    assert_eq!(load_saved(&path), (Saved::default(), false));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
}

#[test]
fn snooze_bar_snoozes_and_standby_stops() {
    let press = |id, pressed| HalEvent::Button { id, pressed };
    assert_eq!(
        from_event(&press(ButtonId::Snooze, true)),
        Some(AlarmInput::Snooze)
    );
    assert_eq!(
        from_event(&press(ButtonId::Standby, true)),
        Some(AlarmInput::Stop)
    );
    assert_eq!(from_event(&press(ButtonId::Snooze, false)), None);
    assert_eq!(from_event(&press(ButtonId::Standby, false)), None);
    assert_eq!(from_event(&press(ButtonId::KnobButton, true)), None);
    assert_eq!(from_command(&UiCommand::Snooze), Some(AlarmInput::Snooze));
    assert_eq!(from_command(&UiCommand::StopAlarm), Some(AlarmInput::Stop));
    assert_eq!(from_command(&UiCommand::Standby(true)), None);
}

#[test]
fn config_minutes_and_seconds_become_durations() {
    let config = melosik_config::Alarm {
        fallback_delay_s: 50,
        catch_up_max_min: 30,
        snooze_min: 9,
        ring_max_min: 60,
        volume: 70,
        ..melosik_config::Alarm::default()
    };
    let c = alarm_config(&config);
    assert_eq!(c.fallback_delay, Duration::from_secs(50));
    assert_eq!(c.catch_up_max, Duration::from_secs(1800));
    assert_eq!(c.snooze, Duration::from_secs(540));
    assert_eq!(c.ring_max, Duration::from_secs(3600));
    assert_eq!(c.volume, 70);
}

#[tokio::test(start_paused = true)]
async fn alarm_rings_locally_at_its_volume_without_a_server() {
    let r = rig(Some(&toml_of(&saved(vec![seven(Some(40))]))), None, 8).await;
    r.until("ringing", |r| *r.ringing.borrow()).await;
    let played = r.commands();
    let [PlayerCommand::PlayLocal(sound)] = played.as_slice() else {
        panic!("expected one local sound, got {played:?}");
    };
    assert_eq!(sound.gain, alarm_gain(40));
    assert_eq!(sound.samples, built_in_sound().samples);
    // The occurrence that rang is saved: a restart does not ring it again.
    let back = load_saved(&r.path()).0;
    assert!(back.last_fired.is_some());
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn server_stream_keeps_the_local_sound_off_until_it_stops() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.status.stream_playing.store(true, Relaxed);
    r.until("ringing", |r| *r.ringing.borrow()).await;
    tokio::time::sleep(cfg().fallback_delay * 2).await;
    assert_eq!(r.commands(), vec![]);
    r.status.stream_playing.store(false, Relaxed);
    tokio::time::sleep(cfg().fallback_delay + TICK * 2).await;
    let played = r.commands();
    assert_eq!(played.len(), 1);
    assert!(is_play(&played[0]));
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn snooze_then_stop_from_the_inputs() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.until("ringing", |r| *r.ringing.borrow()).await;
    assert!(is_play(&r.commands()[0]));
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    r.until("snoozed", |r| !*r.ringing.borrow()).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    tokio::time::sleep(cfg().snooze).await;
    r.until("rings again", |r| *r.ringing.borrow()).await;
    assert!(is_play(&r.commands()[0]));
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| !*r.ringing.borrow()).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    // Still enabled for tomorrow.
    assert!(load_saved(&r.path()).0.alarms[0].enabled);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_full_engine_queue_gets_the_command_at_the_next_tick() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 1).await;
    r.until("ringing", |r| *r.ringing.borrow()).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| !*r.ringing.borrow()).await;
    // Play took the only slot; Stop waits for it.
    assert!(is_play(&r.commands()[0]));
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn alarms_from_the_server_arm_the_rtc_and_are_saved() {
    let rtc = FakeRtc::new(base());
    let r = rig(None, Some((rtc, true)), 8).await;
    tokio::time::sleep(TICK).await;
    assert_eq!(r.rtc.wake(), None);
    r.inputs
        .send(AlarmInput::Synced(vec![seven(None)]))
        .await
        .unwrap();
    let at = base() + Duration::from_secs(10);
    r.until("armed", |r| r.rtc.wake() == Some(at)).await;
    r.until("saved", |r| r.path().exists()).await;
    assert_eq!(load_saved(&r.path()).0.alarms, vec![seven(None)]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn rtc_without_wake_is_never_armed() {
    let rtc = FakeRtc::new(base());
    let r = rig(
        Some(&toml_of(&saved(vec![seven(None)]))),
        Some((rtc, false)),
        8,
    )
    .await;
    r.until("ringing", |r| *r.ringing.borrow()).await;
    assert_eq!(r.rtc.wake(), None);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn refused_rtc_wake_is_retried_and_the_alarm_still_rings() {
    // An RTC an hour ahead refuses the 07:00 wake as past.
    let rtc = FakeRtc::new(base() + Duration::from_secs(3600));
    let r = rig(
        Some(&toml_of(&saved(vec![seven(None)]))),
        Some((rtc, true)),
        8,
    )
    .await;
    r.until("ringing", |r| *r.ringing.borrow()).await;
    assert!(is_play(&r.commands()[0]));
    assert_eq!(r.rtc.wake(), None);
    // Tomorrow's 07:00 is after the RTC's time: the retry arms it.
    tokio::time::sleep(melosik_alarm::RTC_RETRY + TICK * 2).await;
    let tomorrow = base() + Duration::from_secs(10 + 24 * 3600);
    assert_eq!(r.rtc.wake(), Some(tomorrow));
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn newer_alarm_file_is_never_overwritten() {
    let newer = format!("version = {}\n", FILE_VERSION + 1);
    let r = rig(Some(&newer), None, 8).await;
    r.inputs
        .send(AlarmInput::Synced(vec![seven(None)]))
        .await
        .unwrap();
    r.until("ringing", |r| *r.ringing.borrow()).await;
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(std::fs::read_to_string(r.path()).unwrap(), newer);
    r.task.abort();
}

fn lms(id: &str) -> LmsAlarm {
    LmsAlarm {
        id: id.into(),
        spec: melosik_core::AlarmSpec {
            time: Duration::from_secs(7 * 3600),
            days: vec![1],
            enabled: true,
            repeat: true,
            volume: None,
            url: None,
        },
    }
}

#[tokio::test(start_paused = true)]
async fn sync_reads_at_each_connection_and_every_period() {
    let (server, rx) = watch::channel(None);
    let (tx, mut got) = mpsc::channel(4);
    let calls = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = calls.clone();
    let task = tokio::spawn(sync(
        rx,
        move |ip| {
            let n = counted.fetch_add(1, Relaxed);
            async move {
                assert_eq!(ip, Ipv4Addr::LOCALHOST);
                if n == 1 {
                    Err("refused".to_string())
                } else {
                    Ok(vec![lms("x")])
                }
            }
        },
        tx,
    ));
    tokio::time::sleep(SYNC_PERIOD * 2).await;
    assert_eq!(calls.load(Relaxed), 0);
    server.send_replace(Some(Ipv4Addr::LOCALHOST));
    let Some(AlarmInput::Synced(alarms)) = got.recv().await else {
        panic!("no sync");
    };
    assert_eq!(alarms, vec![LocalAlarm::from(&lms("x"))]);
    // The second read fails and sends nothing; the third, a period later, succeeds.
    tokio::time::sleep(SYNC_PERIOD + TICK).await;
    assert_eq!(calls.load(Relaxed), 2);
    assert!(got.try_recv().is_err());
    tokio::time::sleep(SYNC_PERIOD).await;
    assert!(matches!(got.recv().await, Some(AlarmInput::Synced(_))));
    // A new connection reads at once.
    server.send_replace(None);
    server.send_replace(Some(Ipv4Addr::LOCALHOST));
    tokio::time::sleep(TICK).await;
    assert_eq!(calls.load(Relaxed), 4);
    drop(server);
    tokio::time::timeout(SYNC_PERIOD * 2, task)
        .await
        .expect("sync ends with the server link")
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn sync_ends_when_the_alarm_is_gone() {
    let (_server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (tx, got) = mpsc::channel(4);
    drop(got);
    let task = tokio::spawn(sync(rx, |_| async { Ok(vec![]) }, tx));
    tokio::time::timeout(TICK, task)
        .await
        .expect("sync ends with the alarm")
        .unwrap();
}

async fn serve_once(body: &'static str) -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut seen = Vec::new();
        let mut buf = [0; 4096];
        loop {
            let n = sock.read(&mut buf).await.unwrap();
            assert!(n > 0, "request cut short");
            seen.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&seen);
            if let Some(end) = text.find("\r\n\r\n") {
                let length = text[..end]
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if seen.len() >= end + 4 + length {
                    break;
                }
            }
        }
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
        sock.write_all(reply.as_bytes()).await.unwrap();
    });
    port
}

#[tokio::test]
async fn server_alarms_are_read_over_json_rpc() {
    let body = include_str!("../../../melosik-lms/fixtures/alarms_one.json");
    let port = serve_once(body).await;
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let alarms = fetch_alarms(Ipv4Addr::LOCALHOST, port, mac).await.unwrap();
    assert_eq!(alarms.len(), 1);
    assert_eq!(alarms[0].id, "e1f43ade");
    assert_eq!(alarms[0].spec.time, Duration::from_secs(25200));
}

#[tokio::test]
async fn unreachable_server_alarms_are_an_error() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    assert!(fetch_alarms(Ipv4Addr::LOCALHOST, port, mac).await.is_err());
}

#[tokio::test]
async fn garbled_reply_is_an_error() {
    let port = serve_once("not json").await;
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let e = fetch_alarms(Ipv4Addr::LOCALHOST, port, mac).await;
    assert!(e.is_err(), "{e:?}");
}

#[tokio::test(start_paused = true)]
async fn corrupt_alarm_file_is_set_aside_and_the_alarm_still_rings() {
    let r = rig(Some("alarms = {{ broken"), None, 8).await;
    r.inputs
        .send(AlarmInput::Synced(vec![seven(Some(40))]))
        .await
        .unwrap();
    r.until("ringing", |r| *r.ringing.borrow()).await;
    assert!(is_play(&r.commands()[0]));
    let bad = r.dir.path().join("data").join(format!("{FILE}.bad"));
    assert_eq!(std::fs::read_to_string(bad).unwrap(), "alarms = {{ broken");
    r.until("saved", |r| {
        load_saved(&r.path()).0.alarms == vec![seven(Some(40))]
    })
    .await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_ring_stops_after_the_maximum_duration() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.until("ringing", |r| *r.ringing.borrow()).await;
    assert!(is_play(&r.commands()[0]));
    tokio::time::sleep(cfg().ring_max - Duration::from_secs(120)).await;
    assert!(*r.ringing.borrow());
    assert_eq!(r.commands(), vec![]);
    r.until("ring ended", |r| !*r.ringing.borrow()).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_alarm_disabled_while_ringing_goes_silent() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.until("ringing", |r| *r.ringing.borrow()).await;
    assert!(is_play(&r.commands()[0]));
    let mut off = seven(None);
    off.enabled = false;
    r.inputs.send(AlarmInput::Synced(vec![off])).await.unwrap();
    r.until("silent", |r| !*r.ringing.borrow()).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    r.task.abort();
}
