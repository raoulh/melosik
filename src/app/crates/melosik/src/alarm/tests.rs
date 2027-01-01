use std::sync::mpsc::{Receiver, sync_channel};

use futures_util::FutureExt;
use melosik_alarm::SavedRing;
use melosik_core::{BUILT_IN_SOUND, RingSound, ServerAlarmState};
use melosik_testkit::fake::FakeRtc;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::*;

mod saving;
mod turn_off;
mod usual_server;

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
        url: None,
        station: None,
        shuffle: None,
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

/// What the engine gets when a ring with the local sound is stopped here.
const SILENCED: [PlayerCommand; 2] = [PlayerCommand::Stop, PlayerCommand::StopLocal];
/// The same with a server that is not the usual one: LMS would answer the end of its stream
/// with the next track.
const SILENCED_UNTOLD: [PlayerCommand; 2] = [PlayerCommand::Discard, PlayerCommand::StopLocal];

struct Rig {
    engine: Receiver<EngineCommand>,
    /// Shares the engine queue with the alarm.
    engine_tx: SyncSender<EngineCommand>,
    beats: Arc<AtomicU64>,
    tells: Arc<Mutex<Vec<(Ipv4Addr, Told)>>>,
    inputs: mpsc::Sender<AlarmInput>,
    server: watch::Sender<Option<Ipv4Addr>>,
    status: Arc<EngineStatus>,
    ringing: watch::Receiver<Option<Ringing>>,
    knob: watch::Receiver<KnobOf>,
    snoozed: watch::Receiver<Option<SnoozeEnd>>,
    upcoming: watch::Receiver<Option<Upcoming>>,
    alarms: watch::Receiver<Vec<LocalAlarm>>,
    alarms_on: watch::Receiver<bool>,
    owner: watch::Receiver<AlarmsOwner>,
    /// What the controller tells of the server's alarms.
    news: Said,
    tell: TellAlarm,
    snooze: watch::Receiver<Duration>,
    default_volume: watch::Receiver<Option<u8>>,
    kept: watch::Receiver<Vec<String>>,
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

    fn ring_knob(&self) -> crate::ui::RingKnob {
        crate::ui::RingKnob {
            of: self.knob.clone(),
            turns: self.tell.turns.clone(),
            alarm: crate::power::Alarm {
                ringing: self.ringing.clone(),
                snoozed: self.snoozed.clone(),
            },
        }
    }

    fn tells(&self) -> Vec<(Ipv4Addr, Told)> {
        self.tells.lock().unwrap().clone()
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

async fn rig(file: Option<&str>, rtc: Option<(FakeRtc, bool)>, queue: usize) -> Rig {
    rig_with(
        file,
        rtc,
        queue,
        Arc::new(|path, saved| Box::pin(save_file(path, saved))),
    )
    .await
}

/// The server is told nothing: what it would be told is recorded, and the telling never ends.
async fn rig_with(
    file: Option<&str>,
    rtc: Option<(FakeRtc, bool)>,
    queue: usize,
    save: Saver,
) -> Rig {
    let tell: Teller = Arc::new(|_, _| Box::pin(std::future::pending()));
    rig_full(file, rtc, queue, save, tell, |_| {}).await
}

/// `file`: written as the alarm file before the start. `rtc`: `(fake, rtc.wake)`. `prepare`: run
/// on the alarm before its first tick.
async fn rig_full(
    file: Option<&str>,
    rtc: Option<(FakeRtc, bool)>,
    queue: usize,
    save: Saver,
    tell_server: Teller,
    prepare: impl FnOnce(&mut Alarm) + Send + 'static,
) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join(FILE);
    if let Some(text) = file {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let (engine_tx, engine) = sync_channel(queue);
    let (inputs, received) = mpsc::channel(16);
    let (server, server_rx) = watch::channel(None);
    let (ringing_tx, ringing) = watch::channel(None);
    let (snoozed_tx, snoozed) = watch::channel(None);
    let (upcoming_tx, upcoming) = watch::channel(None);
    let (alarms_tx, alarms) = watch::channel(Vec::new());
    let (alarms_on_tx, alarms_on) = watch::channel(true);
    let (tell, news) = server_news();
    let news_rx = news.inputs;
    let (owner_tx, owner) = watch::channel(AlarmsOwner::Unread);
    let (snooze_tx, snooze) = watch::channel(cfg().snooze);
    let (default_tx, default_volume) = watch::channel(None);
    let (kept_tx, kept) = watch::channel(Vec::new());
    let status = Arc::new(EngineStatus::default());
    let fake = rtc
        .as_ref()
        .map_or_else(FakeRtc::default, |(r, _)| r.clone());
    let tells = Arc::new(Mutex::new(Vec::new()));
    let told = tells.clone();
    let (saves, wanted) = watch::channel(None);
    tokio::spawn(writer(wanted, mpsc::channel(1).1, path.clone(), save));
    let setup = Setup {
        path,
        sound: None,
        rates: Vec::new(),
        resample: true,
        cfg: cfg(),
        wake: rtc.as_ref().is_some_and(|(_, w)| *w),
        rtc: rtc.map(|(r, _)| Box::new(r) as Box<dyn Rtc>),
        tz: TimeZone::UTC,
        saves,
        upcoming: upcoming_tx,
        alarms: alarms_tx,
        alarms_on: alarms_on_tx,
        snooze: snooze_tx,
        default_volume: default_tx,
        kept: kept_tx,
        copy: news.copy,
        knob: news.knob,
        volume_sent: news.volume_sent,
        volume_owed: news.volume_owed,
        turns: tell.turns.clone(),
        owner: owner_tx,
        tell: Arc::new(move |ip, what| {
            told.lock().unwrap().push((ip, what.clone()));
            tell_server(ip, what)
        }),
        news: tell.clone(),
        start_timeout: START_TIMEOUT,
        sound_timeout: START_TIMEOUT,
        snoozed: snoozed_tx,
    };
    let start = tokio::time::Instant::now();
    let st = status.clone();
    let beats = Arc::new(AtomicU64::new(0));
    let beat = beats.clone();
    let queue_tx = engine_tx.clone();
    let task = tokio::spawn(async move {
        let mut alarm = Alarm::start(setup, engine_tx, ringing_tx).await;
        prepare(&mut alarm);
        alarm
            .run(received, news_rx, server_rx, st, beat, move || {
                base() + start.elapsed()
            })
            .await;
    });
    Rig {
        engine,
        engine_tx: queue_tx,
        beats,
        tells,
        inputs,
        server,
        status,
        ringing,
        knob: tell.knob.clone(),
        snoozed,
        upcoming,
        alarms,
        alarms_on,
        owner,
        news: Said(tell.clone()),
        tell,
        snooze,
        default_volume,
        kept,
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
    let s = built_in_sound(&[], true);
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
    let s = load_sound(Some(&path), &[], true);
    assert_eq!((s.rate, s.channels), (22_050, 2));
    assert_eq!(s.samples.len(), 2000);
    assert_eq!((s.gain, s.ramp), (Gain::UNITY, RAMP));
}

#[test]
fn sound_at_a_rate_missing_from_rates_is_converted_to_a_listed_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bell.wav");
    std::fs::write(&path, wav(44_100, 44_100)).unwrap();
    for (rates, rate) in [([48_000], 48_000), ([96_000], 96_000)] {
        let s = load_sound(Some(&path), &rates, true);
        assert_eq!((s.rate, s.channels), (rate, 2));
        assert_eq!(
            s.samples.len(),
            rate as usize * 2,
            "one second at {rate} Hz"
        );
        let beeps = beeps(OutputFormat { rate, channels: 2 });
        assert_ne!(s.samples[..], beeps[..], "the file, not the beeps");
        assert_eq!((s.gain, s.ramp), (Gain::UNITY, RAMP));
    }
}

#[test]
fn sound_at_a_listed_rate_or_without_conversion_is_kept_as_decoded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bell.wav");
    std::fs::write(&path, wav(44_100, 4410)).unwrap();
    let decoded = load_sound(Some(&path), &[], true);
    for (rates, resample) in [
        (&[44_100, 48_000][..], true),
        (&[96_000], false),
        (&[], true),
    ] {
        let s = fit_sound(decoded.clone(), rates, resample);
        assert_eq!(s.rate, 44_100);
        assert_eq!(s.samples, decoded.samples);
    }
}

#[test]
fn sound_converted_up_in_rate_stays_within_its_bound() {
    // 120 s of 8 kHz mono: six times the bound once at 48 kHz, if it were not cut first.
    let sound = LocalSound {
        rate: 8_000,
        channels: 1,
        samples: (0..MAX_SOUND_SAMPLES)
            .map(|i| i32::try_from(i % 1000).unwrap() << 16)
            .collect(),
        gain: Gain::UNITY,
        ramp: RAMP,
    };
    let s = fit_sound(sound, &[48_000], true);
    let chunk = melosik_player::EngineConfig::default().chunk_frames;
    assert_eq!((s.rate, s.channels), (48_000, 1));
    assert!(s.samples.len() <= MAX_SOUND_SAMPLES, "{}", s.samples.len());
    assert!(s.samples.len() >= MAX_SOUND_SAMPLES - 2 * chunk);
}

#[test]
fn sound_the_filter_cannot_convert_is_left_as_decoded() {
    let sound = LocalSound {
        rate: 0,
        ..built_in_sound(&[], true)
    };
    let s = fit_sound(sound.clone(), &[48_000], true);
    assert_eq!(s.rate, 0);
    assert_eq!(s.samples, sound.samples);
}

#[test]
fn built_in_sound_is_made_at_the_rate_a_track_is_converted_to() {
    for (rates, resample, rate) in [
        (&[48_000][..], true, 48_000),
        (&[48_000], false, BUILT_IN_RATE),
        (&[], true, BUILT_IN_RATE),
    ] {
        let s = built_in_sound(rates, resample);
        assert_eq!((s.rate, s.channels), (rate, 2));
        assert_eq!(s.samples, beeps(OutputFormat { rate, channels: 2 }));
        let dir = tempfile::tempdir().unwrap();
        let junk = dir.path().join("junk.wav");
        std::fs::write(&junk, b"not a sound file").unwrap();
        assert_eq!(load_sound(None, rates, resample).rate, rate);
        assert_eq!(load_sound(Some(&junk), rates, resample).rate, rate);
    }
}

#[test]
fn local_sound_follows_the_audio_rates_and_resampling() {
    let mut audio = melosik_config::Audio::default();
    assert_eq!(sound_rates(&audio), (Vec::new(), true));
    audio.rates = Some(vec![48_000, 96_000]);
    audio.resample = Resample::Off;
    assert_eq!(sound_rates(&audio), (vec![48_000, 96_000], false));
}

#[test]
fn missing_or_broken_sound_falls_back_to_the_built_in_one() {
    let dir = tempfile::tempdir().unwrap();
    let built_in = built_in_sound(&[], true).samples;
    assert_eq!(load_sound(None, &[], true).samples, built_in);
    assert_eq!(
        load_sound(Some(&dir.path().join("none.wav")), &[], true).samples,
        built_in
    );
    let junk = dir.path().join("junk.wav");
    std::fs::write(&junk, b"not a sound file").unwrap();
    assert_eq!(load_sound(Some(&junk), &[], true).samples, built_in);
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

/// The standby button with an alarm that rings or not, in standby or not.
fn standby_button(
    rings: bool,
    in_standby: bool,
) -> (StandbyButton, mpsc::Receiver<PowerPress>, Arc<Activity>) {
    let ringing = rings.then(|| Ringing {
        id: "a".into(),
        sound: RingSound::BuiltIn,
    });
    let (power, presses) = mpsc::channel(1);
    let activity = Arc::new(Activity::default());
    let button = StandbyButton {
        ringing: watch::channel(ringing).1,
        power,
        standby: watch::channel(in_standby).1,
        activity: activity.clone(),
    };
    (button, presses, activity)
}

fn touched(activity: &Activity) -> bool {
    activity.seen.notified().now_or_never().is_some()
}

#[test]
fn the_standby_button_stops_a_ring_or_switches_the_power() {
    let press = HalEvent::Button {
        id: ButtonId::Standby,
        pressed: true,
    };
    for in_standby in [false, true] {
        let (button, mut presses, activity) = standby_button(true, in_standby);
        assert_eq!(from_event(&press, &button), Some(AlarmInput::Stop));
        assert!(touched(&activity));
        assert!(presses.try_recv().is_err(), "the ring takes the press");

        let (button, mut presses, activity) = standby_button(false, in_standby);
        assert_eq!(from_event(&press, &button), None, "a snooze is kept");
        assert_eq!(touched(&activity), in_standby, "only the way out lights");
        assert_eq!(presses.try_recv(), Ok(PowerPress::Toggle));
    }
    let (button, mut presses, _) = standby_button(false, false);
    assert_eq!(from_event(&press, &button), None);
    assert_eq!(from_event(&press, &button), None, "a full queue drops it");
    assert_eq!(presses.try_recv(), Ok(PowerPress::Toggle));
    assert!(presses.try_recv().is_err());
}

#[test]
fn the_snooze_bar_snoozes_and_the_other_buttons_leave_the_alarm_alone() {
    let press = |id, pressed| HalEvent::Button { id, pressed };
    let (button, mut presses, _) = standby_button(false, false);
    let from_event = |event| from_event(&event, &button);
    assert_eq!(
        from_event(press(ButtonId::Snooze, true)),
        Some(AlarmInput::Snooze)
    );
    assert_eq!(from_event(press(ButtonId::Snooze, false)), None);
    assert_eq!(from_event(press(ButtonId::Standby, false)), None);
    assert_eq!(from_event(press(ButtonId::KnobButton, true)), None);
    assert!(presses.try_recv().is_err());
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
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    let played = r.commands();
    let [PlayerCommand::PlayLocal(sound)] = played.as_slice() else {
        panic!("expected one local sound, got {played:?}");
    };
    assert_eq!(sound.gain, alarm_gain(40));
    assert_eq!(sound.samples, built_in_sound(&[], true).samples);
    assert_eq!(*r.alarms.borrow(), vec![seven(Some(40))]);
    // The occurrence that rang is saved: a restart does not ring it again.
    r.until("saved", |r| load_saved(&r.path()).0.last_fired.is_some())
        .await;
    r.task.abort();
}

/// The default given by a server survives a restart without one, and applies to the alarms
/// without their own volume.
#[tokio::test(start_paused = true)]
async fn the_default_volume_is_kept_and_rings_an_alarm_without_its_own() {
    let r = rig(None, None, 8).await;
    assert_eq!(*r.default_volume.borrow(), None);
    r.inputs.send(AlarmInput::DefaultVolume(30)).await.unwrap();
    r.until("saved", |r| {
        load_saved(&r.path()).0.default_volume == Some(30)
    })
    .await;
    assert_eq!(*r.default_volume.borrow(), Some(30));
    let mut kept = load_saved(&r.path()).0;
    r.task.abort();

    kept.alarms = vec![seven(None)];
    let r = rig(Some(&toml_of(&kept)), None, 8).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert_eq!(*r.default_volume.borrow(), Some(30));
    let played = r.commands();
    let [PlayerCommand::PlayLocal(sound)] = played.as_slice() else {
        panic!("expected one local sound, got {played:?}");
    };
    assert_eq!(sound.gain, alarm_gain(30));
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_alarm_keeps_its_id_from_just_before_its_ring_until_it_stops() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    let mut changes = r.kept.clone();
    r.until("about to ring", |r| *r.kept.borrow() == ["a"])
        .await;
    assert_eq!(*r.ringing.borrow(), None);
    changes.mark_unchanged();
    tokio::time::sleep(TICK * 3).await;
    assert!(!changes.has_changed().unwrap(), "told again at each tick");
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert_eq!(*r.kept.borrow(), ["a"]);
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    r.until("snoozed", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(*r.kept.borrow(), ["a"]);
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| r.kept.borrow().is_empty()).await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn server_stream_keeps_the_local_sound_off_until_it_stops() {
    // The radio plays from well before the ring: it is not the server's own alarm.
    let alarm = LocalAlarm {
        time_s: 7 * 3600 + 60,
        ..seven(None)
    };
    let r = rig(Some(&toml_of(&saved(vec![alarm]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    tokio::time::sleep(cfg().fallback_delay * 2).await;
    assert_eq!(r.commands(), vec![]);
    r.status.stream_playing.store(false, Relaxed);
    r.status.stream_audible.store(false, Relaxed);
    tokio::time::sleep(cfg().fallback_delay + TICK * 2).await;
    let played = r.commands();
    assert_eq!(played.len(), 1);
    assert!(is_play(&played[0]));
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn snooze_then_stop_from_the_inputs() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert!(is_play(&r.commands()[0]));
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    r.until("snoozed", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    tokio::time::sleep(cfg().snooze).await;
    r.until("rings again", |r| r.ringing.borrow().is_some())
        .await;
    assert!(is_play(&r.commands()[0]));
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), SILENCED);
    // Still enabled for tomorrow.
    assert!(load_saved(&r.path()).0.alarms[0].enabled);
    // No server: nothing to tell.
    assert_eq!(r.tells(), vec![]);
    r.task.abort();
}

/// The screen repeats what the Snooze button would; the standby button still stops.
#[tokio::test(start_paused = true)]
async fn an_alarm_is_repeated_and_stopped_without_a_snooze_button() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    let repeat = from_command(&UiCommand::Snooze).unwrap();
    let on_screen = from_command(&UiCommand::StopAlarm).unwrap();
    let press = HalEvent::Button {
        id: ButtonId::Standby,
        pressed: true,
    };
    let (button, _presses, _) = standby_button(true, false);
    let on_standby = from_event(&press, &button).unwrap();
    assert_eq!(on_standby, on_screen);

    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.inputs.send(repeat).await.unwrap();
    r.until("snoozed", |r| r.ringing.borrow().is_none()).await;
    tokio::time::sleep(cfg().snooze).await;
    r.until("rings again", |r| r.ringing.borrow().is_some())
        .await;
    r.commands();
    r.inputs.send(on_standby).await.unwrap();
    r.until("stopped", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), SILENCED);
    r.task.abort();
}

/// With a server too: only what this alarm plays is turned.
#[tokio::test(start_paused = true)]
async fn the_knob_turns_the_sound_of_a_ring_with_and_without_a_server() {
    for server in [None, Some(Ipv4Addr::LOCALHOST)] {
        let r = rig(Some(&toml_of(&saved(vec![seven(Some(40))]))), None, 8).await;
        r.server.send_replace(server);
        assert_eq!(*r.knob.borrow(), KnobOf::Music);
        r.until("its sound", |r| *r.knob.borrow() == KnobOf::Ring)
            .await;
        // Longer than the wait for the server's sound.
        tokio::time::sleep(cfg().fallback_delay + TICK * 2).await;
        assert!(r.commands().iter().any(is_play));
        for by in [2, -100] {
            r.inputs.send(AlarmInput::Turn(by)).await.unwrap();
        }
        tokio::time::sleep(TICK).await;
        let turned = [42, 10].map(|v| PlayerCommand::LocalVolume(alarm_gain(v)));
        assert_eq!(r.commands(), turned);
        // Kept for the ring after the snooze, during which the knob is the music's.
        r.inputs.send(AlarmInput::Snooze).await.unwrap();
        r.until("snoozed", |r| *r.knob.borrow() == KnobOf::Music)
            .await;
        r.commands();
        tokio::time::sleep(cfg().snooze).await;
        r.until("rings again", |r| *r.knob.borrow() == KnobOf::Ring)
            .await;
        tokio::time::sleep(cfg().fallback_delay + TICK * 2).await;
        let played = r.commands();
        let Some(PlayerCommand::PlayLocal(sound)) = played.iter().find(|c| is_play(c)) else {
            panic!("no sound: {played:?}");
        };
        assert_eq!(sound.gain, alarm_gain(10));
        assert_eq!(r.alarms.borrow()[0].volume, Some(40));
        assert!(!whats(&r).iter().any(|w| matches!(w, Told::Volume(_))));
        r.task.abort();
    }
}

/// More notches than any queue holds, while the task gets no time to run.
#[tokio::test(start_paused = true)]
async fn a_stop_passes_whatever_the_knob_turned_before_it() {
    let r = rig(Some(&toml_of(&saved(vec![seven(Some(40))]))), None, 8).await;
    r.until("its sound", |r| *r.knob.borrow() == KnobOf::Ring)
        .await;
    tokio::time::sleep(TICK * 2).await;
    r.commands();
    let mut knob = crate::ui::knob_to(
        mpsc::channel(1).0,
        mpsc::channel(1).0,
        Arc::default(),
        Arc::default(),
        crate::ui::Bridge::new(|| {}),
        r.ring_knob(),
    );
    for _ in 0..100 {
        knob(&HalEvent::Knob { delta: 1 });
        knob(&HalEvent::Knob { delta: -1 });
    }
    knob(&HalEvent::Knob { delta: 1 });
    assert!(r.inputs.try_send(AlarmInput::Stop).is_ok(), "Stop refused");
    r.until("stopped", |r| r.ringing.borrow().is_none()).await;
    let heard = r.commands();
    assert_eq!(heard[0], PlayerCommand::LocalVolume(alarm_gain(42)));
    assert_eq!(heard[1..], SILENCED);
    r.task.abort();
}

/// The knob must not count from the volume the server still tells.
#[tokio::test(start_paused = true)]
async fn the_volume_sent_for_a_ring_is_published_as_long_as_the_server_does_not_tell_it() {
    let r = rig(Some(&toml_of(&saved(vec![seven(Some(40))]))), None, 8).await;
    let tell = |volume| {
        AlarmInput::ServerAlarm(Some(ServerAlarm {
            state: Some(ServerAlarmState::Ringing),
            next: None,
            snooze: None,
            playing: true,
            volume: Some(volume),
        }))
    };
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("a ring", |r| *r.knob.borrow() == KnobOf::Ring)
        .await;
    r.inputs.send(AlarmInput::Turn(-10)).await.unwrap();
    r.news.send(tell(40)).unwrap();
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    r.until("the server's", |r| *r.knob.borrow() == KnobOf::ServerRing)
        .await;
    assert_eq!(r.tell.volume_on_its_way(), Some(30));
    r.news.send(tell(30)).unwrap();
    tokio::time::sleep(TICK).await;
    assert_eq!(r.tell.volume_on_its_way(), None);
    r.task.abort();
}

/// After a ring the knob counts from the volume of the music, that the server does not tell yet.
#[tokio::test(start_paused = true)]
async fn the_volume_owed_to_the_music_is_published_until_the_server_tells_one() {
    let r = rig(Some(&toml_of(&saved(vec![seven(Some(80))]))), None, 8).await;
    let tell = |state, volume| {
        AlarmInput::ServerAlarm(Some(ServerAlarm {
            state: Some(state),
            next: None,
            snooze: None,
            playing: state == ServerAlarmState::Ringing,
            volume: Some(volume),
        }))
    };
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.news.send(tell(ServerAlarmState::Idle, 40)).unwrap();
    r.until("a ring", |r| *r.knob.borrow() != KnobOf::Music)
        .await;
    r.news.send(tell(ServerAlarmState::Ringing, 80)).unwrap();
    tokio::time::sleep(TICK).await;
    assert_eq!(r.tell.volume_owed(), None, "the ring has the volume");
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("the end", |r| *r.knob.borrow() == KnobOf::Music)
        .await;
    assert_eq!(r.tell.volume_owed(), Some(40));
    r.tell.chosen(42);
    tokio::time::sleep(TICK).await;
    assert_eq!(r.tell.volume_owed(), Some(42));
    r.news.send(tell(ServerAlarmState::Idle, 42)).unwrap();
    tokio::time::sleep(TICK).await;
    assert_eq!(r.tell.volume_owed(), None);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_volume_never_takes_the_place_of_a_start_or_a_stop_the_engine_refused() {
    let quiet = alarm_gain(20);
    for refused in [
        PlayerCommand::PlayLocal(built_in_sound(&[], true)),
        PlayerCommand::StopLocal,
    ] {
        // Nobody waits on it: a queue without a slot refuses everything.
        let (full, _reader) = sync_channel(0);
        let cmd = refused.clone();
        let r = rig_full(
            None,
            None,
            8,
            Arc::new(|path, saved| Box::pin(save_file(path, saved))),
            Arc::new(|_, _| Box::pin(std::future::pending())),
            move |alarm| {
                let engine = std::mem::replace(&mut alarm.engine, full);
                alarm.send(cmd);
                alarm.send_local_volume(quiet);
                alarm.engine = engine;
            },
        )
        .await;
        tokio::time::sleep(TICK * 2).await;
        let expected = match refused {
            PlayerCommand::PlayLocal(sound) => PlayerCommand::PlayLocal(LocalSound {
                gain: quiet,
                ..sound
            }),
            stop => stop,
        };
        assert_eq!(r.commands(), [expected]);
        r.task.abort();
    }
}

/// One the server does not take is given up, not owed.
#[tokio::test(start_paused = true)]
async fn the_volume_of_a_ring_follows_it_to_the_server() {
    for refuses in [false, true] {
        let teller: Teller = Arc::new(move |_, _| {
            Box::pin(async move {
                (!refuses)
                    .then_some(())
                    .ok_or_else(|| "refused".to_string())
            })
        });
        let r = rig_told(teller).await;
        r.until("its sound", |r| *r.knob.borrow() == KnobOf::Ring)
            .await;
        r.inputs.send(AlarmInput::Turn(-20)).await.unwrap();
        tokio::time::sleep(TICK).await;
        r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
        r.news
            .send(told(ServerAlarmState::Ringing, cfg().snooze))
            .unwrap();
        r.status.stream_playing.store(true, Relaxed);
        r.status.stream_audible.store(true, Relaxed);
        r.until("the server's", |r| *r.knob.borrow() == KnobOf::ServerRing)
            .await;
        tokio::time::sleep(TICK * 4).await;
        let turned: Vec<_> = r
            .commands()
            .into_iter()
            .filter(|c| matches!(c, PlayerCommand::LocalVolume(_)))
            .collect();
        let sent: Vec<_> = whats(&r)
            .into_iter()
            .filter_map(|w| match w {
                Told::Volume(v) => Some(PlayerCommand::LocalVolume(alarm_gain(v))),
                _ => None,
            })
            .collect();
        assert_eq!(turned.len(), 1);
        assert_eq!(sent, turned, "refuses: {refuses}");
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_full_engine_queue_gets_the_command_at_the_next_tick() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 1).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| r.ringing.borrow().is_none()).await;
    // Play took the only slot; both stops wait for it.
    assert!(is_play(&r.commands()[0]));
    let mut seen = Vec::new();
    for _ in 0..4 {
        tokio::time::sleep(TICK).await;
        seen.extend(r.commands());
    }
    assert_eq!(seen, SILENCED);
    r.task.abort();
}

/// The stream is stopped first all the same: the end of the local sound would uncover it.
#[tokio::test(start_paused = true)]
async fn a_stop_the_queue_takes_does_not_drop_the_one_it_refused() {
    let [stream, local] = SILENCED;
    for (refused, taken) in [(stream.clone(), local.clone()), (local, stream)] {
        // Nobody waits on it: a queue without a slot refuses everything.
        let (full, _reader) = sync_channel(0);
        let r = rig_full(
            None,
            None,
            8,
            Arc::new(|path, saved| Box::pin(save_file(path, saved))),
            Arc::new(|_, _| Box::pin(std::future::pending())),
            move |alarm| {
                let engine = std::mem::replace(&mut alarm.engine, full);
                alarm.send(refused);
                alarm.engine = engine;
                alarm.send(taken);
            },
        )
        .await;
        tokio::time::sleep(TICK * 2).await;
        assert_eq!(r.commands(), SILENCED);
        r.task.abort();
    }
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
    assert_eq!(*r.alarms.borrow(), vec![seven(None)]);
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
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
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
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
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
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(std::fs::read_to_string(r.path()).unwrap(), newer);
    r.task.abort();
}

fn all(alarms: Vec<LmsAlarm>) -> ServerAlarms {
    ServerAlarms {
        server: KnownServer {
            uuid: Some("one".into()),
            address: Ipv4Addr::LOCALHOST,
            name: None,
            chosen: None,
        },
        choice: 0,
        alarms,
        alarms_on: true,
        unread: Vec::new(),
        default_volume: None,
        default_volume_error: None,
    }
}

fn lms(id: &str) -> LmsAlarm {
    LmsAlarm {
        id: id.into(),
        station: None,
        spec: melosik_core::AlarmSpec {
            time: Duration::from_secs(7 * 3600),
            days: vec![1],
            enabled: true,
            repeat: true,
            volume: None,
            url: None,
            shuffle: None,
            picked: None,
        },
    }
}

/// The next list `sync` sends, after the player's switch it is read with.
async fn synced(got: &mut Got) -> Vec<LocalAlarm> {
    assert_eq!(got.recv().await, Some(AlarmInput::AlarmsOn(true)));
    match got.recv().await {
        Some(AlarmInput::Synced(alarms)) => alarms,
        other => panic!("not a list: {other:?}"),
    }
}

/// The other way round, an alarm switched off for the player would be armed for a moment.
#[tokio::test(start_paused = true)]
async fn the_default_volume_and_the_switch_come_before_the_alarms_they_apply_to() {
    let (_server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (tell, mut got) = tell_all();
    let task = tokio::spawn(sync(
        rx,
        |_| async {
            Ok(ServerAlarms {
                default_volume: Some(35),
                alarms_on: false,
                ..all(vec![lms("x")])
            })
        },
        no_names,
        watch::channel(Vec::new()).1,
        tell,
    ));
    assert_eq!(got.recv().await, Some(AlarmInput::DefaultVolume(35)));
    assert_eq!(got.recv().await, Some(AlarmInput::AlarmsOn(false)));
    assert_eq!(
        got.recv().await,
        Some(AlarmInput::Synced(vec![LocalAlarm::from(&lms("x"))])),
        "the alarm keeps its own state"
    );
    task.abort();
}

#[test]
fn an_unreadable_default_volume_is_logged_once_and_never_holds_the_alarms() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let ((), log) = crate::tests::logged(|| {
        rt.block_on(async {
            let (_server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
            let (tell, mut got) = tell_all();
            let reads = std::cell::Cell::new(0);
            // Unreadable three times, readable twice, then unreadable again.
            let fetch = |_| {
                let n = reads.replace(reads.get() + 1);
                let readable = (3..5).contains(&n);
                std::future::ready(Ok(ServerAlarms {
                    default_volume: readable.then_some(35),
                    default_volume_error: (!readable).then(|| "timeout".into()),
                    ..all(vec![lms("x")])
                }))
            };
            let known = watch::channel(Vec::new()).1;
            let reading = sync(rx, fetch, no_names, known, tell);
            let inputs = async {
                let mut synced = 0;
                while synced < 7 {
                    match got.recv().await {
                        Some(AlarmInput::Synced(_)) => synced += 1,
                        Some(AlarmInput::DefaultVolume(35) | AlarmInput::AlarmsOn(true)) => {}
                        other => panic!("{other:?}"),
                    }
                }
            };
            tokio::select! {
                () = reading => panic!("sync ended"),
                () = inputs => {}
            }
        });
    });
    let count = |text: &str| log.matches(text).count();
    let failed = "cannot read the default alarm volume: timeout";
    assert_eq!(count(failed), 2, "{log}");
    assert_eq!(count("default alarm volume readable again"), 1, "{log}");
}

/// What `sync` logs over the connections `steps`, each with its server and whether the read
/// works. `whole`: all of it fails, else only the default volume.
fn sync_log(steps: &[(Ipv4Addr, bool)], whole: bool) -> String {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let ((), log) = crate::tests::logged(|| {
        rt.block_on(async {
            let (server, rx) = watch::channel(None);
            let (tell, _got) = tell_all();
            let readable = std::cell::Cell::new(true);
            let fetch = |_| {
                let ok = readable.get();
                std::future::ready(if whole && !ok {
                    Err("timeout".into())
                } else {
                    Ok(ServerAlarms {
                        default_volume: ok.then_some(35),
                        default_volume_error: (!ok).then(|| "timeout".into()),
                        ..all(vec![lms("x")])
                    })
                })
            };
            let known = watch::channel(Vec::new()).1;
            let connections = async {
                for &(ip, ok) in steps {
                    readable.set(ok);
                    server.send_replace(None);
                    tokio::time::sleep(TICK).await;
                    server.send_replace(Some(ip));
                    tokio::time::sleep(TICK).await;
                }
            };
            tokio::select! {
                () = sync(rx, fetch, no_names, known, tell) => panic!("sync ended"),
                () = connections => {}
            }
        });
    });
    log
}

#[test]
fn a_failure_of_one_server_is_neither_held_against_the_next_nor_ended_by_it() {
    let same = Ipv4Addr::LOCALHOST;
    // How many failures are told, then how many returns.
    let cases = [
        ([(same, false), (OTHER, false)], (2, 0)),
        ([(same, false), (OTHER, true)], (1, 0)),
        ([(same, false), (same, false)], (1, 0)),
        ([(same, false), (same, true)], (1, 1)),
    ];
    for (steps, told) in cases {
        for (whole, read) in [(true, "server alarms"), (false, "default alarm volume")] {
            let log = sync_log(&steps, whole);
            let count = |text: String| log.matches(&text).count();
            let failures = count(format!("cannot read the {read}"));
            let returns = count(format!("{read} readable again"));
            assert_eq!((failures, returns), told, "{steps:?}: {log}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn sync_reads_at_each_connection_and_every_period() {
    let (server, rx) = watch::channel(None);
    let (tell, mut got) = tell_all();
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
                    Ok(all(vec![lms("x")]))
                }
            }
        },
        no_names,
        watch::channel(Vec::new()).1,
        tell,
    ));
    tokio::time::sleep(SYNC_PERIOD * 2).await;
    assert_eq!(calls.load(Relaxed), 0);
    server.send_replace(Some(Ipv4Addr::LOCALHOST));
    assert_eq!(synced(&mut got).await, vec![LocalAlarm::from(&lms("x"))]);
    // The second read fails and sends nothing; the third, a period later, succeeds.
    tokio::time::sleep(SYNC_PERIOD + TICK).await;
    assert_eq!(calls.load(Relaxed), 2);
    assert!(got.try_recv().is_err());
    tokio::time::sleep(SYNC_PERIOD).await;
    synced(&mut got).await;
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
async fn the_list_of_a_server_left_meanwhile_is_dropped() {
    let new = Ipv4Addr::new(10, 0, 0, 2);
    let (server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (tell, mut got) = tell_all();
    let task = tokio::spawn(sync(
        rx,
        move |ip| async move {
            tokio::time::sleep(TICK).await;
            Ok(all(vec![lms(if ip == new { "new" } else { "old" })]))
        },
        no_names,
        watch::channel(Vec::new()).1,
        tell,
    ));
    tokio::time::sleep(TICK / 2).await;
    server.send_replace(Some(new));
    assert_eq!(synced(&mut got).await, vec![LocalAlarm::from(&lms("new"))]);
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn sync_ends_when_the_alarm_is_gone() {
    let (_server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (tell, ServerNews { inputs: got, .. }) = server_news();
    drop(got);
    let task = tokio::spawn(sync(
        rx,
        |_| async { Ok(all(vec![])) },
        no_names,
        watch::channel(Vec::new()).1,
        tell,
    ));
    tokio::time::timeout(TICK, task)
        .await
        .expect("sync ends with the alarm")
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn sync_reads_again_at_once_when_told() {
    let (_server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (tell, mut got) = tell_all();
    let task = tokio::spawn(sync(
        rx,
        |_| async { Ok(all(vec![lms("x")])) },
        no_names,
        watch::channel(Vec::new()).1,
        tell.clone(),
    ));
    synced(&mut got).await;
    tokio::time::sleep(SYNC_GAP + TICK).await;
    tell.resync();
    tokio::time::timeout(TICK, synced(&mut got))
        .await
        .expect("read again before the period");
    task.abort();
}

/// The server's list as a counter: each read gives how many changes it has had.
#[tokio::test(start_paused = true)]
async fn a_burst_of_changes_is_read_once_or_twice_with_the_last_one_kept() {
    let (_server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (tell, mut got) = tell_all();
    let changes = Arc::new(AtomicU64::new(0));
    let list = changes.clone();
    let task = tokio::spawn(sync(
        rx,
        move |_| {
            let read = list.load(Relaxed);
            async move {
                // Slow: a change during the read is not in its reply.
                tokio::time::sleep(TICK / 10).await;
                Ok(all(vec![lms(&read.to_string())]))
            }
        },
        no_names,
        watch::channel(Vec::new()).1,
        tell.clone(),
    ));
    assert_eq!(synced(&mut got).await[0].id, "0");
    tokio::time::sleep(SYNC_GAP * 2).await;
    for _ in 0..20 {
        changes.fetch_add(1, Relaxed);
        tell.server_alarm(Some(ServerAlarm::default()));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(SYNC_PERIOD / 2).await;
    let mut reads = Vec::new();
    while let Ok(input) = got.try_recv() {
        if let AlarmInput::Synced(alarms) = input {
            reads.push(alarms[0].id.clone());
        }
    }
    assert!((1..=2).contains(&reads.len()), "{reads:?}");
    assert_eq!(reads.last().map(String::as_str), Some("20"));
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_status_of_the_server_has_its_alarms_read_and_a_lost_connection_does_not() {
    let (tell, mut news) = server_news();
    let asked = async |news: &ServerNews| {
        tokio::time::timeout(TICK, news.tell.resync.notified())
            .await
            .is_ok()
    };
    tell.server_alarm(None);
    assert!(!asked(&news).await);
    tell.server_alarm(Some(ServerAlarm::default()));
    assert!(asked(&news).await);
    tell.deleted("a".into());
    for input in [
        AlarmInput::ServerAlarm(None),
        AlarmInput::ServerAlarm(Some(ServerAlarm::default())),
        AlarmInput::Deleted("a".into()),
    ] {
        assert_eq!(news.inputs.recv().await.map(|n| n.input), Some(input));
    }
}

async fn no_names(_: Ipv4Addr) -> Result<Vec<(String, String)>, String> {
    panic!("no alarm URL to name")
}

fn on(id: &str, url: Option<&str>) -> LmsAlarm {
    let mut a = lms(id);
    a.spec.url = url.map(str::to_owned);
    a
}

fn kept(id: &str, url: &str, station: &str) -> LocalAlarm {
    let mut a = LocalAlarm::from(&on(id, Some(url)));
    a.station = Some(station.into());
    a
}

/// Runs `reads` reads of `alarms`, one per period, against `known`, with `sounds` as LMS
/// lists them after `lag`; returns per read the names of each list sent, and how many times
/// LMS was asked.
async fn named(
    alarms: Vec<LmsAlarm>,
    known: Vec<LocalAlarm>,
    sounds: Result<Vec<(String, String)>, String>,
    lag: Duration,
    reads: u32,
) -> (Vec<Vec<Vec<Option<String>>>>, u32) {
    let (_server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (tell, mut got) = tell_all();
    let asked = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = asked.clone();
    let (_known, known) = watch::channel(known);
    let start = tokio::time::Instant::now();
    let task = tokio::spawn(sync(
        rx,
        move |_| {
            let alarms = alarms.clone();
            async move { Ok(all(alarms)) }
        },
        move |_| {
            counted.fetch_add(1, Relaxed);
            let sounds = sounds.clone();
            async move {
                tokio::time::sleep(lag).await;
                sounds
            }
        },
        known,
        tell,
    ));
    let mut names = vec![Vec::new(); reads as usize];
    let end = start + SYNC_PERIOD * (reads - 1) + SYNC_PERIOD / 2;
    while let Ok(Some(input)) = tokio::time::timeout_at(end, got.recv()).await {
        let read = (start.elapsed().as_secs() / SYNC_PERIOD.as_secs()) as usize;
        names[read].push(match input {
            AlarmInput::AlarmsOn(true) => continue,
            AlarmInput::Synced(alarms) => alarms.into_iter().map(|a| a.station).collect(),
            AlarmInput::Named(pairs) => pairs.into_iter().map(|(_, n)| Some(n)).collect(),
            other => panic!("unexpected {other:?}"),
        });
    }
    task.abort();
    (names, asked.load(Relaxed))
}

fn sounds(list: &[(&str, &str)]) -> Result<Vec<(String, String)>, String> {
    Ok(list
        .iter()
        .map(|(u, t)| ((*u).to_owned(), (*t).to_owned()))
        .collect())
}

/// The alarms go out at once; the name follows when LMS gives it.
#[tokio::test(start_paused = true)]
async fn sync_names_an_alarm_url_from_the_alarm_sounds() {
    let nova = "http://nova.example/live";
    let (names, asked) = named(
        vec![on("a", Some(nova)), on("b", None)],
        Vec::new(),
        sounds(&[("loop://x", "Beep"), (nova, "Radio Nova")]),
        SYNC_TIMEOUT / 2,
        1,
    )
    .await;
    assert_eq!(
        names,
        [[vec![None, None], vec![Some("Radio Nova".to_owned())]]]
    );
    assert_eq!(asked, 1);
}

/// A lookup that does not answer in time names nothing and is asked again at the next read;
/// the alarms went out before it.
#[tokio::test(start_paused = true)]
async fn sync_sends_the_alarms_while_the_names_lag() {
    let (tell, mut got) = tell_all();
    let (_server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let task = tokio::spawn(sync(
        rx,
        |_| async { Ok(all(vec![on("a", Some("u"))])) },
        |_| std::future::pending(),
        watch::channel(Vec::new()).1,
        tell,
    ));
    let start = tokio::time::Instant::now();
    synced(&mut got).await;
    assert_eq!(start.elapsed(), Duration::ZERO);
    task.abort();

    let (names, asked) = named(
        vec![on("a", Some("u"))],
        Vec::new(),
        sounds(&[("u", "Late")]),
        SYNC_TIMEOUT * 2,
        2,
    )
    .await;
    assert_eq!(names, vec![vec![vec![None]]; 2]);
    assert_eq!(asked, 2);
}

#[tokio::test(start_paused = true)]
async fn a_kept_name_stays_when_lms_does_not_give_one_and_is_asked_once() {
    for sounds in [Err("refused".into()), sounds(&[("loop://x", "Beep")])] {
        let (names, asked) = named(
            vec![on("a", Some("u")), on("b", None)],
            vec![kept("old", "u", "Kept")],
            sounds,
            Duration::ZERO,
            3,
        )
        .await;
        assert_eq!(names, vec![vec![vec![Some("Kept".to_owned()), None]]; 3]);
        assert_eq!(asked, 1);
    }
}

#[tokio::test(start_paused = true)]
async fn sync_does_not_ask_lms_when_no_alarm_plays_a_source() {
    let (_, asked) = named(
        vec![on("a", None), on("b", Some(BUILT_IN_SOUND))],
        Vec::new(),
        Err("not asked".into()),
        Duration::ZERO,
        2,
    )
    .await;
    assert_eq!(asked, 0);
}

/// The kept name goes out first, the new one with a list read again; the other alarm of the
/// same source follows, and the list is not asked again.
#[tokio::test(start_paused = true)]
async fn a_station_renamed_in_lms_takes_its_new_name() {
    let (names, asked) = named(
        vec![on("a", Some("u")), on("b", Some("v")), on("c", Some("u"))],
        vec![kept("a", "u", "Old"), kept("b", "v", "Same")],
        sounds(&[("u", "New"), ("v", "Same")]),
        Duration::ZERO,
        2,
    )
    .await;
    let list = |u: &str| [u, "Same", u].map(|n| Some(n.to_owned())).to_vec();
    assert_eq!(names, [vec![list("Old"), list("New")], vec![list("New")]]);
    assert_eq!(asked, 1);
}

#[tokio::test(start_paused = true)]
async fn an_alarm_listed_but_unreadable_takes_the_new_name_too() {
    let (server, rx) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (tell, mut got) = tell_all();
    let said = Arc::new(Mutex::new("First"));
    let answer = said.clone();
    let task = tokio::spawn(sync(
        rx,
        |_| async {
            Ok(ServerAlarms {
                unread: vec!["a".into()],
                ..all(Vec::new())
            })
        },
        move |_| std::future::ready(sounds(&[("u", *answer.lock().unwrap())])),
        watch::channel(vec![kept("a", "u", "Old")]).1,
        tell,
    ));
    let mut name = async || synced(&mut got).await[0].station.clone().unwrap();
    assert_eq!(name().await, "Old");
    assert_eq!(name().await, "First");
    // A name changed since is read at the next connection only.
    *said.lock().unwrap() = "Second";
    assert_eq!(name().await, "First");
    server.send_replace(None);
    tokio::time::sleep(TICK).await;
    server.send_replace(Some(Ipv4Addr::LOCALHOST));
    assert_eq!(name().await, "Old");
    assert_eq!(name().await, "Second");
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn sync_asks_once_for_a_url_lms_does_not_list() {
    let (names, asked) = named(
        vec![on("a", Some("http://unknown"))],
        Vec::new(),
        sounds(&[("loop://x", "Beep")]),
        Duration::ZERO,
        3,
    )
    .await;
    assert_eq!(names, vec![vec![vec![None]]; 3]);
    assert_eq!(asked, 1);
}

#[tokio::test(start_paused = true)]
async fn sync_asks_again_after_a_failed_lookup() {
    let (names, asked) = named(
        vec![on("a", Some("u"))],
        Vec::new(),
        Err("refused".into()),
        Duration::ZERO,
        2,
    )
    .await;
    assert_eq!(names, vec![vec![vec![None]]; 2]);
    assert_eq!(asked, 2);
}

/// In real time, for what must not be reached: a machine that stops for seconds stays under it.
const NEVER: Duration = Duration::from_secs(60);

async fn serve_once(body: &'static str) -> u16 {
    serve(vec![body]).await.0
}

async fn nobody_listens() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    listener.local_addr().unwrap().port()
}

/// Answers each connection with the next of `bodies`, and hands over the requests.
async fn serve(bodies: Vec<&'static str>) -> (u16, mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (requests, seen_rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        for body in bodies {
            let (sock, _) = listener.accept().await.unwrap();
            let request = answer(sock, body).await;
            let _ = requests.send(request);
        }
    });
    (port, seen_rx)
}

/// `None` when the client gives up before the end of its request.
async fn request(sock: &mut tokio::net::TcpStream) -> Option<String> {
    let mut seen = Vec::new();
    let mut buf = [0; 4096];
    loop {
        let n = sock.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            return None;
        }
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
                return Some(text.into_owned());
            }
        }
    }
}

async fn answer(mut sock: tokio::net::TcpStream, body: &str) -> String {
    let request = request(&mut sock).await.expect("request cut short");
    reply(&mut sock, body).await;
    request
}

async fn reply(sock: &mut tokio::net::TcpStream, body: &str) {
    let reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    sock.write_all(reply.as_bytes()).await.unwrap();
}

const UUID: &str = r#"{"id": 4, "result": {"uuid": "one"}}"#;

#[tokio::test]
async fn server_alarms_are_read_over_json_rpc() {
    let body = include_str!("../../../melosik-lms/fixtures/alarms_one.json");
    let on = include_str!("../../../melosik-lms/fixtures/alarms_enabled_on.json");
    let volume = include_str!("../../../melosik-lms/fixtures/alarm_default_volume.json");
    let (port, _) = serve(vec![body, on, volume, UUID]).await;
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let read = fetch_alarms(Ipv4Addr::LOCALHOST, port, mac).await.unwrap();
    assert_eq!(read.default_volume, Some(50));
    let one = KnownServer {
        uuid: Some("one".into()),
        address: Ipv4Addr::LOCALHOST,
        name: None,
        chosen: None,
    };
    assert_eq!((read.server, read.choice), (one, 0));
    assert_eq!(read.default_volume_error, None);
    assert!(read.alarms_on);
    let alarms = read.alarms;
    assert_eq!(alarms.len(), 1);
    assert_eq!(alarms[0].id, "e1f43ade");
    assert_eq!(alarms[0].spec.time, Duration::from_secs(25200));
    assert!(alarms[0].spec.enabled);
}

/// Its alarms could be taken for those of the usual server.
#[tokio::test]
async fn the_alarms_of_a_server_that_does_not_say_who_it_is_are_not_read() {
    let body = include_str!("../../../melosik-lms/fixtures/alarms_one.json");
    let on = include_str!("../../../melosik-lms/fixtures/alarms_enabled_on.json");
    let volume = include_str!("../../../melosik-lms/fixtures/alarm_default_volume.json");
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let (port, _) = serve(vec![body, on, volume, "not json"]).await;
    let read = fetch_alarms(Ipv4Addr::LOCALHOST, port, mac).await;
    assert!(read.is_err(), "{read:?}");
    let without = r#"{"id": 4, "result": {}}"#;
    let (port, _) = serve(vec![body, on, volume, without]).await;
    let read = fetch_alarms(Ipv4Addr::LOCALHOST, port, mac).await.unwrap();
    assert_eq!(read.server.uuid, None);
}

#[tokio::test]
async fn the_alarms_are_kept_when_only_the_default_volume_is_unreadable() {
    let body = include_str!("../../../melosik-lms/fixtures/alarms_one.json");
    let on = include_str!("../../../melosik-lms/fixtures/alarms_enabled_on.json");
    let (port, mut requests) = serve(vec![body, on, "not json", UUID]).await;
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let read = fetch_alarms(Ipv4Addr::LOCALHOST, port, mac).await.unwrap();
    assert_eq!(read.alarms.len(), 1);
    assert!(read.alarms[0].spec.enabled);
    assert_eq!(read.default_volume, None);
    assert!(read.default_volume_error.is_some());
    requests.recv().await.unwrap();
    requests.recv().await.unwrap();
    assert!(
        requests
            .recv()
            .await
            .unwrap()
            .contains("alarmDefaultVolume")
    );
}

#[tokio::test]
async fn alarms_switched_off_for_the_player_keep_their_own_state() {
    let body = include_str!("../../../melosik-lms/fixtures/alarms_one.json");
    let off = include_str!("../../../melosik-lms/fixtures/alarms_enabled_off.json");
    let volume = include_str!("../../../melosik-lms/fixtures/alarm_default_volume.json");
    let (port, mut requests) = serve(vec![body, off, volume, UUID]).await;
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let read = fetch_alarms(Ipv4Addr::LOCALHOST, port, mac).await.unwrap();
    assert!(!read.alarms_on);
    assert_eq!(read.alarms.len(), 1);
    assert!(read.alarms[0].spec.enabled);
    requests.recv().await.unwrap();
    assert!(requests.recv().await.unwrap().contains("alarmsEnabled"));
}

/// What LMS answers to the first, second and third command of a client.
const DONE: [&str; 3] = [
    include_str!("../../../melosik-lms/fixtures/jivealarm_stop.json"),
    r#"{"id": 2, "result": {}}"#,
    r#"{"id": 3, "result": {}}"#,
];

/// Tells a server at `port`, which has `end` to end its alarm and all its time for the rest.
async fn tell_at(port: u16, told: Told, end: Duration) -> Result<(), String> {
    let transport = HyperTransport::new("127.0.0.1", port, NEVER);
    tell(&Client::new(transport, Mac([2, 0, 0, 0, 0, 1])), told, end).await
}

#[tokio::test]
async fn what_an_alarm_does_here_reaches_the_server_as_player_commands() {
    const PLAYING: &str = r#"{"id": 2, "result": {"mode": "play"}}"#;
    const PAUSED: &str = r#"{"id": 2, "result": {"mode": "pause"}}"#;
    let snooze = include_str!("../../../melosik-lms/fixtures/jivealarm_snooze.json");
    let end = r#"["jivealarm","stop:1"]"#;
    let stop = r#"["stop"]"#;
    let pause = r#"["pause","1"]"#;
    let off = r#"["alarm","update","id:a1","enabled:0"]"#;
    let status = r#"["status","-","2","#;
    for (told, exchange) in [
        (Told::Snoozed, vec![(r#"["jivealarm","snooze:1"]"#, snooze)]),
        (Told::SnoozeStopped, vec![(end, DONE[0])]),
        (Told::Stopped, vec![(end, DONE[0]), (stop, DONE[1])]),
        (Told::Pause, vec![(pause, DONE[0]), (status, PAUSED)]),
        (
            Told::Pause,
            vec![(pause, DONE[0]), (status, PLAYING), (stop, DONE[2])],
        ),
        (
            Told::TurnedOff("a1".into()),
            vec![(off, r#"{"id":1,"result":{"id":"a1"}}"#)],
        ),
    ] {
        // One reply more than expected, so that a request too many would be seen.
        let bodies = exchange.iter().map(|(_, body)| *body);
        let (port, mut requests) = serve(bodies.chain([DONE[0]]).collect()).await;
        tell_at(port, told.clone(), NEVER).await.unwrap();
        for (args, _) in exchange {
            let request = requests.recv().await.unwrap();
            assert!(request.contains(args), "{told:?}: {request}");
        }
        assert!(requests.try_recv().is_err(), "{told:?}: one request more");
    }
}

#[tokio::test(start_paused = true)]
async fn a_snooze_is_told_to_the_server_at_its_address() {
    // A paused clock moves only when every task rests: with this one, no time limit is reached.
    tokio::spawn(async {
        loop {
            tokio::task::yield_now().await;
        }
    });
    let snooze = include_str!("../../../melosik-lms/fixtures/jivealarm_snooze.json");
    let (port, mut requests) = serve(vec![snooze]).await;
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let told = tell_server(Ipv4Addr::LOCALHOST, port, mac, Told::Snoozed).await;
    let request = requests.recv().await.unwrap();
    assert!(
        request.contains(r#""02:00:00:00:00:01",["jivealarm","snooze:1"]"#),
        "{request}"
    );
    told.unwrap();
}

#[tokio::test]
async fn the_music_is_stopped_even_when_the_server_does_not_end_its_alarm() {
    let (port, mut requests) = serve(vec!["not json", DONE[1]]).await;
    let refused = tell_at(port, Told::Stopped, NEVER).await;
    assert!(refused.unwrap_err().contains("not valid JSON"));
    assert!(requests.recv().await.unwrap().contains("jivealarm"));
    assert!(requests.recv().await.unwrap().contains(r#"["stop"]"#));

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let mut unanswered = Vec::new();
        loop {
            let (mut sock, _) = listener.accept().await.unwrap();
            let asked = request(&mut sock).await;
            if asked.is_some_and(|r| r.contains(r#"["stop"]"#)) {
                reply(&mut sock, DONE[1]).await;
                return;
            }
            unanswered.push(sock);
        }
    });
    let late = tell_at(port, Told::Stopped, END_TIMEOUT).await;
    assert!(late.unwrap_err().contains("not ended"));
    server.await.unwrap();
    assert!(END_TIMEOUT * 2 < TELL_TIMEOUT, "it would not be cut first");
}

#[tokio::test]
async fn a_server_that_cannot_be_told_is_an_error() {
    let port = nobody_listens().await;
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let told = tell_server(Ipv4Addr::LOCALHOST, port, mac, Told::Snoozed).await;
    assert!(told.is_err());
}

#[tokio::test]
async fn alarm_sound_names_are_read_over_json_rpc() {
    let body = include_str!("../../../melosik-lms/fixtures/alarm_playlists.json");
    let (port, mut requests) = serve(vec![body]).await;
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let names = fetch_sound_names(Ipv4Addr::LOCALHOST, port, mac)
        .await
        .unwrap();
    assert_eq!(names.len(), 93);
    let request = requests.recv().await.unwrap();
    assert!(
        request.contains(r#"["alarm","playlists","0","100"]"#),
        "{request}"
    );
    let port = serve_once("not json").await;
    assert!(
        fetch_sound_names(Ipv4Addr::LOCALHOST, port, mac)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn unreachable_server_alarms_are_an_error() {
    let port = nobody_listens().await;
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
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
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
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert!(is_play(&r.commands()[0]));
    tokio::time::sleep(cfg().ring_max - Duration::from_secs(120)).await;
    assert!(r.ringing.borrow().is_some());
    assert_eq!(r.commands(), vec![]);
    r.until("ring ended", |r| r.ringing.borrow().is_none())
        .await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_alarm_disabled_while_ringing_goes_silent() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert!(is_play(&r.commands()[0]));
    let mut off = seven(None);
    off.enabled = false;
    r.inputs.send(AlarmInput::Synced(vec![off])).await.unwrap();
    r.until("silent", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), SILENCED);
    r.task.abort();
}

/// What the controller says of whichever server is joined.
struct Said(TellAlarm);

impl Said {
    fn send(&self, input: AlarmInput) -> Result<(), ()> {
        self.0.tell(input);
        Ok(())
    }
}

/// What reaches the scheduler, but for who the server is.
struct Got(mpsc::UnboundedReceiver<News>);

impl Got {
    async fn recv(&mut self) -> Option<AlarmInput> {
        loop {
            let input = self.0.recv().await?.input;
            if !matches!(input, AlarmInput::Identified { .. }) {
                return Some(input);
            }
        }
    }

    fn try_recv(&mut self) -> Result<AlarmInput, mpsc::error::TryRecvError> {
        loop {
            let input = self.0.try_recv()?.input;
            if !matches!(input, AlarmInput::Identified { .. }) {
                return Ok(input);
            }
        }
    }
}

/// The way of the changes and reads to the scheduler, and what it carried.
fn tell_all() -> (TellAlarm, Got) {
    let (tell, news) = server_news();
    (tell, Got(news.inputs))
}

fn upcoming_at(r: &Rig) -> Option<SystemTime> {
    r.upcoming.borrow().as_ref().map(|u| u.at)
}

#[tokio::test(start_paused = true)]
async fn the_next_deadline_is_published_at_start_and_after_each_change() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    let at_seven = base() + Duration::from_secs(10);
    r.until("published", |r| upcoming_at(r).is_some()).await;
    assert_eq!(upcoming_at(&r), Some(at_seven));
    assert_eq!(r.upcoming.borrow().as_ref().unwrap().zone, TimeZone::UTC);

    let later = LocalAlarm {
        time_s: 8 * 3600,
        ..seven(None)
    };
    r.inputs
        .send(AlarmInput::Synced(vec![later]))
        .await
        .unwrap();
    r.until("moved", |r| {
        upcoming_at(r) == Some(at_seven + Duration::from_secs(3600))
    })
    .await;

    r.inputs.send(AlarmInput::Synced(vec![])).await.unwrap();
    r.until("cleared", |r| upcoming_at(r).is_none()).await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_player_switch_disarms_every_alarm_and_arms_them_again_as_they_were() {
    let mut off = seven(None);
    off.id = "b".into();
    off.enabled = false;
    let list = vec![seven(None), off];
    let r = rig(Some(&toml_of(&saved(list.clone()))), None, 8).await;
    let at_seven = base() + Duration::from_secs(10);
    r.until("armed", |r| upcoming_at(r) == Some(at_seven)).await;
    let on_disk = |r: &Rig, on: bool| {
        std::fs::read_to_string(r.path())
            .ok()
            .and_then(|t| toml::from_str::<Saved>(&t).ok())
            .is_some_and(|s| s.alarms_on == on && s.alarms == list)
    };
    r.inputs.send(AlarmInput::AlarmsOn(false)).await.unwrap();
    r.until("disarmed", |r| upcoming_at(r).is_none()).await;
    r.until("saved", |r| on_disk(r, false)).await;
    assert!(!*r.alarms_on.borrow());
    assert_eq!(*r.alarms.borrow(), list, "each keeps its own state");
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(*r.ringing.borrow(), None);
    assert_eq!(r.commands(), vec![]);

    // The time went by while off: the alarm comes back for the next day.
    r.tell.accepted(taken(seven(None), true));
    r.until("armed again", |r| {
        upcoming_at(r) == Some(at_seven + Duration::from_secs(24 * 3600))
    })
    .await;
    r.until("saved", |r| on_disk(r, true)).await;
    assert!(*r.alarms_on.borrow());
    assert_eq!(*r.ringing.borrow(), None);
    r.task.abort();
}

fn taken(alarm: LocalAlarm, turned_on: bool) -> Accepted {
    Accepted {
        alarm,
        replaces: Vec::new(),
        turned_on,
    }
}

fn at_seven() -> SystemTime {
    base() + Duration::from_secs(10)
}

/// `sync` on the rig, with `fetch` for its reads.
fn reading<F, Fut>(r: &Rig, fetch: F) -> JoinHandle<()>
where
    F: Fn(Ipv4Addr) -> Fut + Send + 'static,
    Fut: Future<Output = Result<ServerAlarms, String>> + Send + 'static,
{
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    tokio::spawn(sync(
        r.server.subscribe(),
        fetch,
        no_names,
        r.alarms.clone(),
        r.tell.clone(),
    ))
}

async fn unreadable(_: Ipv4Addr) -> Result<ServerAlarms, String> {
    Err("timeout".into())
}

/// The copy the rig left, once it holds `alarms`, the switch on.
async fn stored(r: &Rig, alarms: &[LocalAlarm]) -> String {
    let read = |r: &Rig| std::fs::read_to_string(r.path()).ok();
    r.until("saved", |r| {
        read(r)
            .and_then(|t| toml::from_str::<Saved>(&t).ok())
            .is_some_and(|s| s.alarms_on && s.alarms == alarms)
    })
    .await;
    read(r).unwrap()
}

#[tokio::test(start_paused = true)]
async fn an_alarm_the_server_took_rings_and_survives_a_restart_without_any_read() {
    let mut off = seven(Some(30));
    off.enabled = false;
    off.station = Some("Radio".into());
    off.url = Some("u".into());
    let on = LocalAlarm {
        enabled: true,
        ..off.clone()
    };
    let new = seven(None);
    // Turned on, the switch with it; then added to an empty list.
    let known = Saved {
        alarms_on: false,
        ..saved(vec![off])
    };
    let sent = LocalAlarm {
        station: None,
        volume: None,
        ..on.clone()
    };
    for (known, sent, held) in [(known, sent, on), (saved(Vec::new()), new.clone(), new)] {
        let r = rig(Some(&toml_of(&known)), None, 8).await;
        let reads = reading(&r, unreadable);
        tokio::time::sleep(TICK).await;
        assert_eq!(upcoming_at(&r), None);
        r.tell.accepted(taken(sent, true));
        r.until("armed", |r| upcoming_at(r) == Some(at_seven()))
            .await;
        assert!(*r.alarms_on.borrow());
        let list = [held];
        assert_eq!(*r.alarms.borrow(), list);
        let copy = stored(&r, &list).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        reads.abort();
        r.task.abort();

        let restarted = rig(Some(&copy), None, 8).await;
        restarted
            .until("armed", |r| upcoming_at(r) == Some(at_seven()))
            .await;
        restarted.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn only_the_new_time_of_an_alarm_rings_without_any_read() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    let reads = reading(&r, unreadable);
    r.until("armed", |r| upcoming_at(r) == Some(at_seven()))
        .await;
    let mut later = seven(None);
    later.time_s += 60;
    r.tell.accepted(taken(later, false));
    let minute = Duration::from_secs(60);
    r.until("moved", |r| upcoming_at(r) == Some(at_seven() + minute))
        .await;
    tokio::time::sleep(minute).await;
    assert_eq!(*r.ringing.borrow(), None);
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    reads.abort();
    r.task.abort();
}

/// The alarms and the player's switch, `None` when the read fails.
type Answer = Option<(Vec<LmsAlarm>, bool)>;

/// Each read gives the answer the server had when the read began.
#[derive(Clone)]
struct SlowServer {
    answer: Arc<Mutex<Answer>>,
    reads: Arc<Mutex<Vec<tokio::time::Instant>>>,
}

const SLOW: Duration = Duration::from_secs(1);

impl SlowServer {
    fn new(alarm: &LocalAlarm, alarms_on: bool) -> Self {
        Self {
            answer: Arc::new(Mutex::new(Some((vec![LmsAlarm::from(alarm)], alarms_on)))),
            reads: Arc::default(),
        }
    }

    fn read(&self, r: &Rig) -> JoinHandle<()> {
        let server = self.clone();
        reading(r, move |_| {
            let begun = tokio::time::Instant::now();
            server.reads.lock().unwrap().push(begun);
            let answer = server.answer.lock().unwrap().clone();
            async move {
                tokio::time::sleep(SLOW).await;
                let (alarms, alarms_on) = answer.ok_or("timeout")?;
                Ok(ServerAlarms {
                    alarms_on,
                    ..all(alarms)
                })
            }
        })
    }
}

#[tokio::test(start_paused = true)]
async fn a_read_begun_before_the_server_took_an_alarm_does_not_undo_it() {
    let mut off = seven(None);
    off.enabled = false;
    let on = Some((vec![LmsAlarm::from(&seven(None))], true));
    for next in [on, None] {
        let known = Saved {
            alarms_on: false,
            ..saved(vec![off.clone()])
        };
        let r = rig(Some(&toml_of(&known)), None, 8).await;
        let server = SlowServer::new(&off, false);
        let reads = server.read(&r);
        tokio::time::sleep(SLOW / 2).await;
        *server.answer.lock().unwrap() = next;
        r.tell.accepted(taken(seven(None), true));
        r.until("armed", |r| upcoming_at(r) == Some(at_seven()))
            .await;
        // Past the old answer, then past the next one.
        for wait in [SLOW, SYNC_GAP + SLOW] {
            tokio::time::sleep(wait).await;
            assert_eq!(upcoming_at(&r), Some(at_seven()));
            assert!(*r.alarms_on.borrow());
            assert_eq!(*r.alarms.borrow(), [seven(None)]);
        }
        assert_eq!(server.reads.lock().unwrap().len(), 2);
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        reads.abort();
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_read_begun_before_a_deletion_does_not_bring_the_alarm_back() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    let server = SlowServer::new(&seven(None), true);
    let reads = server.read(&r);
    tokio::time::sleep(SLOW / 2).await;
    *server.answer.lock().unwrap() = None;
    r.tell.deleted("a".into());
    r.until("deleted", |r| r.alarms.borrow().is_empty()).await;
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert!(r.alarms.borrow().is_empty());
    assert_eq!(upcoming_at(&r), None);
    assert_eq!(*r.ringing.borrow(), None);
    assert_eq!(server.reads.lock().unwrap().len(), 2);
    reads.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn reads_that_changes_keep_overtaking_stay_apart() {
    let r = rig(None, None, 8).await;
    let server = SlowServer::new(&seven(None), true);
    let reads = server.read(&r);
    let mut later = seven(None);
    for _ in 0..40 {
        later.time_s += 60;
        r.tell.accepted(taken(later.clone(), false));
        tokio::time::sleep(SLOW / 2).await;
        assert_eq!(*r.alarms.borrow(), [later.clone()]);
    }
    let begun = server.reads.lock().unwrap().clone();
    assert!(begun.len() > 3, "{begun:?}");
    for pair in begun.windows(2) {
        assert!(pair[1] - pair[0] >= SYNC_GAP, "{begun:?}");
    }
    reads.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_ringing_alarm_replaced_by_an_unlike_one_stops_on_the_server_too() {
    for (time_s, stopped) in [(7 * 3600, false), (8 * 3600, true)] {
        let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
        r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        let mut copy = seven(None);
        copy.id = "b".into();
        copy.time_s = time_s;
        r.tell.accepted(Accepted {
            replaces: vec!["a".into()],
            ..taken(copy.clone(), false)
        });
        r.until("replaced", |r| *r.alarms.borrow() == [copy.clone()])
            .await;
        assert_eq!(r.ringing.borrow().is_none(), stopped);
        let told = stopped.then_some((Ipv4Addr::LOCALHOST, Told::Stopped));
        assert_eq!(r.tells(), Vec::from_iter(told));
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_restart_with_the_player_switch_off_arms_nothing() {
    let copy = Saved {
        alarms_on: false,
        ..saved(vec![seven(None)])
    };
    let r = rig(Some(&toml_of(&copy)), None, 8).await;
    r.until("published", |r| !r.alarms.borrow().is_empty())
        .await;
    assert!(!*r.alarms_on.borrow());
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(upcoming_at(&r), None);
    assert_eq!(*r.ringing.borrow(), None);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_deadline_moves_to_the_next_day_after_a_ring() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    let tomorrow = base() + Duration::from_secs(10 + 24 * 3600);
    r.until("next day", |r| upcoming_at(r) == Some(tomorrow))
        .await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_new_zone_moves_the_published_deadline() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    let ny = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
    r.inputs.send(AlarmInput::Zone(ny.clone())).await.unwrap();
    r.until("new zone", |r| {
        r.upcoming.borrow().as_ref().map(|u| &u.zone) == Some(&ny)
    })
    .await;
    // 07:00 at UTC-5 is 12:00 UTC, five hours after 07:00 UTC.
    let at = base() + Duration::from_secs(10 + 5 * 3600);
    assert_eq!(upcoming_at(&r), Some(at));
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_alarm_rings_with_nobody_reading_the_deadline() {
    let mut r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    let (_, gone) = watch::channel(None);
    r.upcoming = gone;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_latest_command_wins_over_one_the_full_queue_refused() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 1).await;
    // Something else holds the only slot when the alarm rings.
    r.engine_tx
        .try_send(EngineCommand::Player(PlayerCommand::Pause))
        .unwrap();
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    tokio::time::sleep(TICK / 2).await;
    assert_eq!(r.commands(), vec![PlayerCommand::Pause]);
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    let mut seen = Vec::new();
    for _ in 0..4 {
        tokio::time::sleep(TICK).await;
        seen.extend(r.commands());
    }
    assert_eq!(seen, SILENCED);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_save_that_never_returns_holds_neither_the_sound_nor_the_buttons() {
    let r = rig_with(
        Some(&toml_of(&saved(vec![seven(None)]))),
        None,
        8,
        Arc::new(|_, _| Box::pin(std::future::pending())),
    )
    .await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert!(is_play(&r.commands()[0]));
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    r.until("snoozed", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    tokio::time::sleep(cfg().snooze).await;
    r.until("rings again", |r| r.ringing.borrow().is_some())
        .await;
    assert!(is_play(&r.commands()[0]));
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), SILENCED);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn saves_during_a_slow_write_keep_only_the_latest() {
    let (wanted, rx) = watch::channel(None);
    let written = Arc::new(Mutex::new(Vec::new()));
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    let (w, g) = (written.clone(), gate.clone());
    let save: Saver = Arc::new(move |_, saved: Saved| {
        let (w, g) = (w.clone(), g.clone());
        Box::pin(async move {
            g.acquire().await.unwrap().forget();
            w.lock().unwrap().push(saved.last_fired);
            Ok(())
        })
    });
    let task = tokio::spawn(writer(
        rx,
        mpsc::channel(1).1,
        PathBuf::from("unused"),
        save,
    ));
    let state = |n| {
        Some(Saved {
            last_fired: Some(n),
            ..Saved::default()
        })
    };
    wanted.send_replace(state(1));
    tokio::time::sleep(TICK).await;
    wanted.send_replace(state(2));
    wanted.send_replace(state(3));
    // Past the timeout the first write is still awaited, never doubled.
    tokio::time::sleep(SAVE_TIMEOUT * 2).await;
    assert_eq!(*written.lock().unwrap(), vec![]);
    gate.add_permits(2);
    tokio::time::sleep(TICK).await;
    assert_eq!(*written.lock().unwrap(), vec![Some(1), Some(3)]);
    drop(wanted);
    tokio::time::timeout(TICK, task)
        .await
        .expect("the writer ends with the alarm")
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn alarm_beats_at_each_tick() {
    let r = rig(None, None, 8).await;
    tokio::time::sleep(TICK / 2).await;
    let before = r.beats.load(Relaxed);
    tokio::time::sleep(TICK * 3).await;
    assert_eq!(r.beats.load(Relaxed), before + 3);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn muted_server_stream_gets_the_local_sound_after_the_delay() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.status.stream_playing.store(true, Relaxed);
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert_eq!(r.commands(), vec![]);
    tokio::time::sleep(cfg().fallback_delay + TICK * 2).await;
    let played = r.commands();
    assert_eq!(played.len(), 1);
    assert!(is_play(&played[0]));
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn snooze_and_stop_are_told_to_the_server_without_waiting_for_it() {
    let (tell, _) = slow_server();
    let r = rig_told(tell).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    tokio::time::sleep(cfg().fallback_delay + TICK * 2).await;
    assert!(is_play(&r.commands()[0]));
    // The server is slow to answer: the local sound stops all the same.
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    r.until("snoozed", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    assert_eq!(r.tells(), vec![(Ipv4Addr::LOCALHOST, Told::Snoozed)]);
    // Stopped while snoozed: the server may still hold its own snooze.
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("told", |r| r.tells().len() == 2).await;
    assert_eq!(r.tells()[1], (Ipv4Addr::LOCALHOST, Told::SnoozeStopped));
    // Neither ringing nor snoozed: nothing more to tell.
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(r.tells().len(), 2);
    assert_eq!(r.commands(), vec![], "music started since goes on");
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn stop_silences_the_music_of_the_alarm_here_and_on_the_server() {
    for server in [Some(Ipv4Addr::LOCALHOST), None] {
        let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
        r.server.send_replace(server);
        r.status.stream_playing.store(true, Relaxed);
        r.status.stream_audible.store(true, Relaxed);
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        r.until("stopped", |r| r.ringing.borrow().is_none()).await;
        assert_eq!(r.commands(), vec![PlayerCommand::Stop]);
        let told: Vec<_> = server.map(|ip| (ip, Told::Stopped)).into_iter().collect();
        assert_eq!(r.tells(), told);
        r.task.abort();
    }
}

/// The server sends the stop back to the player and says that its alarm ended.
#[tokio::test(start_paused = true)]
async fn the_echo_of_a_stop_touches_neither_the_next_alarm_nor_its_snooze() {
    let next = LocalAlarm {
        id: "b".into(),
        time_s: 7 * 3600 + 60,
        ..seven(None)
    };
    let snooze = cfg().snooze;
    let r = rig(Some(&toml_of(&saved(vec![seven(None), next]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.news.send(told(ServerAlarmState::Idle, snooze)).unwrap();
    let play = |on| {
        r.status.stream_playing.store(on, Relaxed);
        r.status.stream_audible.store(on, Relaxed);
    };
    let echo = || {
        r.status.server_stops.fetch_add(1, Relaxed);
        play(false);
        r.news.send(told(ServerAlarmState::Idle, snooze)).unwrap();
    };
    let rings = |r: &Rig| r.ringing.borrow().as_ref().map(|ring| ring.id.clone());
    r.until("the first alarm", |r| rings(r).as_deref() == Some("a"))
        .await;
    r.news
        .send(told(ServerAlarmState::Ringing, snooze))
        .unwrap();
    play(true);
    tokio::time::sleep(TICK * 3).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| rings(r).is_none()).await;
    echo();
    r.until("the next alarm", |r| rings(r).as_deref() == Some("b"))
        .await;
    tokio::time::sleep(TICK * 3).await;
    assert_eq!(rings(&r).as_deref(), Some("b"));

    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    r.until("snoozed", |r| rings(r).is_none()).await;
    echo();
    tokio::time::sleep(snooze + TICK * 3).await;
    assert_eq!(rings(&r).as_deref(), Some("b"), "rings again");
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_built_in_sound_pauses_what_plays_here_and_on_the_server() {
    let built_in = LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        ..seven(None)
    };
    for server in [Some(Ipv4Addr::LOCALHOST), None] {
        let r = rig(Some(&toml_of(&saved(vec![built_in.clone()]))), None, 8).await;
        r.server.send_replace(server);
        r.status.stream_playing.store(true, Relaxed);
        r.status.stream_audible.store(true, Relaxed);
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        tokio::time::sleep(TICK * 2).await;
        let sent = r.commands();
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(sent[0], PlayerCommand::Pause);
        assert!(is_play(&sent[1]));
        let told: Vec<_> = server.map(|ip| (ip, Told::Pause)).into_iter().collect();
        assert_eq!(r.tells(), told);
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        r.until("stopped", |r| r.ringing.borrow().is_none()).await;
        assert_eq!(r.commands(), SILENCED);
        r.task.abort();
    }
}

/// A server that acts on an order 2.5 s after it was told, and what it acted on.
fn slow_server() -> (Teller, Arc<Mutex<Vec<Told>>>) {
    let done = Arc::new(Mutex::new(Vec::new()));
    let acted = done.clone();
    let tell: Teller = Arc::new(move |_, what| {
        let acted = acted.clone();
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(2500)).await;
            acted.lock().unwrap().push(what);
            Ok(())
        })
    });
    (tell, done)
}

async fn rig_told(tell: Teller) -> Rig {
    rig_full(
        Some(&toml_of(&saved(vec![seven(None)]))),
        None,
        8,
        Arc::new(|path, saved| Box::pin(save_file(path, saved))),
        tell,
        |_| {},
    )
    .await
}

async fn rig_slow(alarms: Vec<LocalAlarm>) -> (Rig, Arc<Mutex<Vec<Told>>>) {
    let (tell, done) = slow_server();
    let r = rig_full(
        Some(&toml_of(&saved(alarms))),
        None,
        8,
        Arc::new(|path, saved| Box::pin(save_file(path, saved))),
        tell,
        |_| {},
    )
    .await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    (r, done)
}

#[tokio::test(start_paused = true)]
async fn a_slow_stop_does_not_reach_the_alarm_that_rings_after_it() {
    let next = LocalAlarm {
        id: "b".into(),
        time_s: 7 * 3600 + 2,
        ..seven(None)
    };
    for (alarms, acted) in [
        (vec![seven(None)], vec![Told::Stopped]),
        (vec![seven(None), next], vec![]),
    ] {
        let second = alarms.len() == 2;
        let (r, done) = rig_slow(alarms).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        tokio::time::sleep(TICK * 6).await;
        assert_eq!(r.ringing.borrow().is_some(), second);
        assert_eq!(r.tells(), [(Ipv4Addr::LOCALHOST, Told::Stopped)]);
        assert_eq!(*done.lock().unwrap(), acted);
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_stop_replaces_the_slow_pause_of_its_own_ring() {
    let built_in = LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        ..seven(None)
    };
    let (r, done) = rig_slow(vec![built_in]).await;
    r.until("told", |r| r.tells().len() == 1).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    tokio::time::sleep(TICK * 6).await;
    let tells: Vec<_> = r.tells().into_iter().map(|(_, what)| what).collect();
    assert_eq!(tells, [Told::Pause, Told::Stopped]);
    assert_eq!(*done.lock().unwrap(), [Told::Stopped]);
    r.task.abort();
}

fn whats(r: &Rig) -> Vec<Told> {
    r.tells().into_iter().map(|(_, what)| what).collect()
}

#[tokio::test(start_paused = true)]
async fn a_snooze_waits_for_the_slow_pause_of_its_ring() {
    let built_in = LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        ..seven(None)
    };
    let (r, done) = rig_slow(vec![built_in]).await;
    r.until("told", |r| r.tells().len() == 1).await;
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    tokio::time::sleep(TICK * 12).await;
    assert_eq!(whats(&r), [Told::Pause, Told::Snoozed]);
    assert_eq!(*done.lock().unwrap(), [Told::Pause, Told::Snoozed]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_end_of_a_snooze_waits_for_the_slow_snooze() {
    for end in [AlarmInput::Deleted("a".into()), AlarmInput::Stop] {
        let (r, done) = rig_slow(vec![seven(None)]).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.inputs.send(AlarmInput::Snooze).await.unwrap();
        r.inputs.send(end).await.unwrap();
        tokio::time::sleep(TICK * 12).await;
        assert_eq!(*done.lock().unwrap(), [Told::Snoozed, Told::SnoozeStopped]);
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_stop_the_engine_refused_does_not_cut_the_ring_after_it() {
    let next = LocalAlarm {
        id: "b".into(),
        time_s: 7 * 3600 + 2,
        ..seven(None)
    };
    let (r, _) = rig_slow(vec![seven(None), next]).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    while r
        .engine_tx
        .try_send(EngineCommand::Player(PlayerCommand::Pause))
        .is_ok()
    {}
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| r.ringing.borrow().is_none()).await;
    r.until("ringing again", |r| r.ringing.borrow().is_some())
        .await;
    r.commands();
    tokio::time::sleep(TICK * 4).await;
    assert_eq!(r.commands(), []);
    r.task.abort();
}

/// A server that refuses the first orders, then takes them.
async fn rig_deaf(refused: usize) -> Rig {
    let left = Arc::new(Mutex::new(refused));
    let teller: Teller = Arc::new(move |_, _| {
        let mut left = left.lock().unwrap();
        let ok = *left == 0;
        *left = left.saturating_sub(1);
        Box::pin(async move { ok.then_some(()).ok_or_else(|| "unreachable".to_string()) })
    });
    let r = rig_full(
        Some(&toml_of(&saved(vec![seven(None)]))),
        None,
        8,
        Arc::new(|path, saved| Box::pin(save_file(path, saved))),
        teller,
        |_| {},
    )
    .await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    r
}

#[tokio::test(start_paused = true)]
async fn an_answer_given_with_the_server_away_is_told_once_at_its_return() {
    for (input, what) in [
        (AlarmInput::Stop, Told::Stopped),
        (AlarmInput::Snooze, Told::Snoozed),
        (AlarmInput::Deleted("a".into()), Told::Stopped),
        (AlarmInput::AlarmsOn(false), Told::Stopped),
    ] {
        let r = rig_deaf(0).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.server.send_replace(None);
        r.news.send(AlarmInput::ServerAlarm(None)).unwrap();
        tokio::time::sleep(TICK).await;
        r.inputs.send(input).await.unwrap();
        r.until("answered", |r| r.ringing.borrow().is_none()).await;
        tokio::time::sleep(TICK * 4).await;
        assert_eq!(whats(&r), []);
        r.commands();

        r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
        for _ in 0..3 {
            let state = told(ServerAlarmState::Ringing, cfg().snooze);
            r.news.send(state).unwrap();
            tokio::time::sleep(TICK).await;
        }
        assert_eq!(whats(&r), std::slice::from_ref(&what), "{what:?}");
        let cut = if what == Told::Stopped {
            vec![PlayerCommand::Stop]
        } else {
            vec![]
        };
        assert_eq!(r.commands(), cut, "{what:?}");
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_snooze_the_server_refused_is_told_again_while_it_still_rings() {
    let r = rig_deaf(1).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    tokio::time::sleep(TICK * 4).await;
    assert_eq!(whats(&r), [Told::Snoozed]);
    for _ in 0..3 {
        let state = told(ServerAlarmState::Ringing, cfg().snooze);
        r.news.send(state).unwrap();
        tokio::time::sleep(TICK * 4).await;
        assert_eq!(whats(&r), vec![Told::Snoozed; 2]);
    }
    assert!(r.snoozed.borrow().is_some(), "and here it goes on");
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_answer_the_server_did_not_take_is_told_again_when_it_says_its_state() {
    let r = rig_deaf(2).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    tokio::time::sleep(TICK * 4).await;
    assert_eq!(whats(&r), [Told::Stopped]);
    for tells in [2, 3, 3] {
        let state = told(ServerAlarmState::Ringing, cfg().snooze);
        r.news.send(state).unwrap();
        tokio::time::sleep(TICK * 4).await;
        assert_eq!(whats(&r), vec![Told::Stopped; tells]);
    }
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_answer_the_server_always_refuses_is_given_up() {
    let r = rig_deaf(usize::MAX).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    for _ in 0..8 {
        tokio::time::sleep(TICK * 2).await;
        let state = told(ServerAlarmState::Ringing, cfg().snooze);
        r.news.send(state).unwrap();
    }
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(whats(&r), vec![Told::Stopped; 5]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_answer_with_no_reply_is_told_again_after_its_time_limit() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    tokio::time::sleep(TELL_TIMEOUT / 2).await;
    let state = told(ServerAlarmState::Ringing, cfg().snooze);
    r.news.send(state).unwrap();
    tokio::time::sleep(TICK).await;
    assert_eq!(whats(&r), [Told::Snoozed]);
    tokio::time::sleep(TELL_TIMEOUT).await;
    assert_eq!(whats(&r), vec![Told::Snoozed; 2]);
    r.task.abort();
}

/// Arrêter over a snooze the server did not get: it still plays.
#[tokio::test(start_paused = true)]
async fn the_end_of_a_snooze_that_failed_stops_the_music_too() {
    for wait in [Duration::ZERO, TICK * 2] {
        let r = rig_deaf(1).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.inputs.send(AlarmInput::Snooze).await.unwrap();
        tokio::time::sleep(wait).await;
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        tokio::time::sleep(TICK * 4).await;
        assert_eq!(whats(&r), [Told::Snoozed, Told::Stopped], "{wait:?}");
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn an_order_replaced_by_the_next_leaves_nothing_to_tell() {
    let built_in = LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        ..seven(None)
    };
    let (r, done) = rig_slow(vec![built_in]).await;
    r.until("told", |r| r.tells().len() == 1).await;
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    tokio::time::sleep(TICK * 12).await;
    let playing = ServerAlarm {
        state: Some(ServerAlarmState::Idle),
        playing: true,
        ..ServerAlarm::default()
    };
    let state = AlarmInput::ServerAlarm(Some(playing));
    r.news.send(state).unwrap();
    tokio::time::sleep(TICK * 12).await;
    assert_eq!(whats(&r), [Told::Pause, Told::Stopped]);
    assert_eq!(*done.lock().unwrap(), [Told::Stopped]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn music_asked_from_the_screen_is_not_stopped_at_the_return_of_the_server() {
    for asked in [false, true] {
        let r = rig_deaf(0).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.server.send_replace(None);
        r.news.send(AlarmInput::ServerAlarm(None)).unwrap();
        tokio::time::sleep(TICK).await;
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        tokio::time::sleep(TICK).await;
        if asked {
            r.tell.asked();
        }
        tokio::time::sleep(TICK).await;
        r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
        tokio::time::sleep(TICK).await;
        let playing = ServerAlarm {
            state: Some(ServerAlarmState::Idle),
            playing: true,
            ..ServerAlarm::default()
        };
        let state = AlarmInput::ServerAlarm(Some(playing));
        r.news.send(state).unwrap();
        tokio::time::sleep(TICK).await;
        assert_eq!(whats(&r).len(), usize::from(!asked));
        r.task.abort();
    }
}

/// Killed ten minutes after the alarm was due, during its ring or its snooze.
fn killed(from: SystemTime) -> Saved {
    let unix = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    let due = unix(base()) - 600;
    let alarm = LocalAlarm {
        time_s: 6 * 3600 + 49 * 60 + 50,
        ..seven(None)
    };
    Saved {
        last_fired: Some(due),
        ring: Some(SavedRing {
            id: "a".into(),
            due,
            from: unix(from),
            foreign: None,
            turned: None,
        }),
        ..saved(vec![alarm])
    }
}

#[tokio::test(start_paused = true)]
async fn a_ring_cut_by_a_restart_starts_again_without_server_or_screen() {
    let file = toml_of(&killed(base() - Duration::from_secs(600)));
    let r = rig(Some(&file), None, 8).await;
    // A screen that comes late reads the ring from the channel.
    let late = r.ringing.clone();
    let start = tokio::time::Instant::now();
    let mut played = false;
    while !played && start.elapsed() < TICK * 4 {
        tokio::time::sleep(TICK / 2).await;
        played = r.commands().iter().any(is_play);
    }
    assert!(played);
    assert!(late.borrow().is_some());
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| r.ringing.borrow().is_none()).await;
    r.until("saved", |r| {
        let text = std::fs::read_to_string(r.path()).unwrap();
        toml::from_str::<Saved>(&text).unwrap().ring.is_none()
    })
    .await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_snooze_cut_by_a_restart_arms_the_rtc_for_its_end_then_rings() {
    let end = base() + Duration::from_secs(120);
    let rtc = Some((FakeRtc::default(), true));
    let r = rig(Some(&toml_of(&killed(end))), rtc, 8).await;
    r.until("armed", |r| r.rtc.wake() == Some(end)).await;
    tokio::time::sleep(Duration::from_secs(110)).await;
    assert!(r.ringing.borrow().is_none());
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.task.abort();
}

const OTHER: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 2);

#[tokio::test(start_paused = true)]
async fn an_order_on_its_way_is_dropped_by_another_server_only() {
    let same = Some(Ipv4Addr::LOCALHOST);
    for (seen, acted) in [
        (vec![Some(OTHER)], vec![]),
        (vec![None, Some(OTHER)], vec![]),
        (vec![None, same], vec![Told::Stopped]),
    ] {
        let (r, done) = rig_slow(vec![seven(None)]).await;
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        r.until("told", |r| r.tells().len() == 1).await;
        for server in &seen {
            r.server.send_replace(*server);
            tokio::time::sleep(TICK / 10).await;
        }
        assert!(done.lock().unwrap().is_empty(), "changed too late");
        tokio::time::sleep(TICK * 6).await;
        assert_eq!(*done.lock().unwrap(), acted, "{seen:?}");
        assert_eq!(r.tells(), [(Ipv4Addr::LOCALHOST, Told::Stopped)]);
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_refused_stream_command_does_not_outlive_its_server_but_the_local_stop_does() {
    let built_in = LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        ..seven(None)
    };
    let same = Some(Ipv4Addr::LOCALHOST);
    for (seen, sent) in [
        (vec![None, Some(OTHER)], &SILENCED[1..]),
        (vec![None, same], &SILENCED[..]),
    ] {
        let r = rig(Some(&toml_of(&saved(vec![built_in.clone()]))), None, 1).await;
        r.server.send_replace(same);
        r.status.stream_playing.store(true, Relaxed);
        r.status.stream_audible.store(true, Relaxed);
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        let mut before = Vec::new();
        for _ in 0..4 {
            before.extend(r.commands());
            tokio::time::sleep(TICK).await;
        }
        assert!(before.iter().any(is_play), "{before:?}");

        let filler = PlayerCommand::Pause;
        r.engine_tx
            .try_send(EngineCommand::Player(filler.clone()))
            .unwrap();
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        r.until("stopped", |r| r.ringing.borrow().is_none()).await;
        for server in &seen {
            r.server.send_replace(*server);
            tokio::time::sleep(TICK / 10).await;
        }
        assert_eq!(r.commands(), [filler]);
        let mut after = Vec::new();
        for _ in 0..4 {
            tokio::time::sleep(TICK).await;
            after.extend(r.commands());
        }
        assert_eq!(after, sent, "{seen:?}");
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn the_built_in_sound_pauses_the_server_chosen_last() {
    let built_in = LocalAlarm {
        url: Some(BUILT_IN_SOUND.into()),
        time_s: 7 * 3600 + 5,
        ..seven(None)
    };
    let (r, _) = rig_slow(vec![built_in]).await;
    tokio::time::sleep(TICK).await;
    assert!(r.tells().is_empty());
    r.server.send_replace(Some(OTHER));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    tokio::time::sleep(TICK).await;
    assert_eq!(r.tells(), [(OTHER, Told::Pause)]);
    r.task.abort();
}

#[tokio::test]
async fn stuck_sound_file_gives_the_built_in_sound_and_keeps_the_saved_alarms() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    std::fs::write(&path, toml_of(&saved(vec![seven(None)]))).unwrap();
    // Opening a FIFO for reading blocks until a writer comes: a disk that never answers.
    let fifo = fifo(&dir, "sound.wav");
    let (mut setup, _wanted) = stuck_setup(path, Some(fifo.clone()));
    let _unblock = Unblock(fifo);
    setup.sound_timeout = Duration::from_millis(200);
    setup.rates = vec![48_000];
    let (engine, queue) = sync_channel(4);
    let (ringing, _rung) = watch::channel(None);
    let mut alarm = tokio::time::timeout(NEVER / 2, Alarm::start(setup, engine, ringing))
        .await
        .expect("the start does not wait for the sound");
    assert_eq!(alarm.scheduler.alarms(), [seven(None)]);
    assert!(alarm.writable);
    alarm.feed(AlarmInput::Boot, base()).await;
    alarm.feed(AlarmInput::Tick, base() + TICK * 10).await;
    let Ok(EngineCommand::Player(PlayerCommand::PlayLocal(sound))) = queue.try_recv() else {
        panic!("the known alarm rings locally");
    };
    assert_eq!(
        sound.rate, 48_000,
        "at the rate a track would be converted to"
    );
    assert_eq!(sound.samples, built_in_sound(&[48_000], true).samples);
}

fn fifo(dir: &TempDir, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    path
}

/// Ends the hung read of a [`fifo`] even when an assert fails: the runtime waits for it at
/// shutdown. The alarm file is read again after an empty write, not after a newer version.
struct Unblock(PathBuf);

impl Drop for Unblock {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.0, format!("version = {}\n", u32::MAX));
    }
}

fn stuck_setup(path: PathBuf, sound: Option<PathBuf>) -> (Setup, watch::Receiver<Option<Saved>>) {
    let (saves, wanted) = watch::channel(None);
    let setup = Setup {
        path,
        sound,
        rates: Vec::new(),
        resample: true,
        cfg: cfg(),
        rtc: None,
        wake: false,
        tz: TimeZone::UTC,
        saves,
        upcoming: watch::channel(None).0,
        alarms: watch::channel(Vec::new()).0,
        snooze: watch::channel(cfg().snooze).0,
        snoozed: watch::channel(None).0,
        default_volume: watch::channel(None).0,
        alarms_on: watch::channel(true).0,
        kept: watch::channel(Vec::new()).0,
        copy: watch::channel(CopyOwner::default()).0,
        knob: watch::channel(KnobOf::default()).0,
        volume_sent: watch::channel(None).0,
        volume_owed: watch::channel(None).0,
        turns: Arc::default(),
        owner: watch::channel(AlarmsOwner::Unread).0,
        tell: Arc::new(|_, _| Box::pin(async { Ok(()) })),
        news: server_news().0,
        start_timeout: NEVER,
        sound_timeout: NEVER,
    };
    (setup, wanted)
}

#[tokio::test]
async fn stuck_alarm_file_gives_the_defaults_and_is_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = fifo(&dir, FILE);
    let (mut setup, wanted) = stuck_setup(path.clone(), None);
    let _unblock = Unblock(path);
    setup.start_timeout = Duration::from_millis(200);
    let (engine, _queue) = sync_channel(4);
    let (ringing, _rung) = watch::channel(None);
    let mut alarm = tokio::time::timeout(NEVER / 2, Alarm::start(setup, engine, ringing))
        .await
        .expect("the start does not wait for the alarm file");
    assert_eq!(alarm.scheduler.alarms(), []);
    alarm.feed(AlarmInput::Boot, base()).await;
    alarm
        .feed(AlarmInput::Synced(vec![seven(None)]), base())
        .await;
    assert_eq!(alarm.scheduler.alarms(), [seven(None)]);
    assert!(!wanted.has_changed().unwrap(), "nothing goes to the writer");
}

#[tokio::test(start_paused = true)]
async fn start_up_beats_while_its_reads_hang() {
    let beats = AtomicU64::new(0);
    let hung = beating(&beats, std::future::pending::<()>());
    assert!(tokio::time::timeout(TICK * 10, hung).await.is_err());
    assert!(beats.load(Relaxed) >= 10, "{}", beats.load(Relaxed));
    assert_eq!(beating(&beats, async { 7 }).await, 7);
}

#[tokio::test]
async fn the_alarms_are_read_at_the_port_of_the_server_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let env = melosik_config::Env {
        home: Some(dir.path().into()),
        ..melosik_config::Env::default()
    };
    let mut config = melosik_config::parse("version = 1\n", None, &env).unwrap();
    config.paths.data_dir = dir.path().into();
    let old = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let new = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let at = |lms: &TcpListener| ServerTarget {
        address: Some(melosik_core::ServerAddress {
            host: "127.0.0.1".to_owned(),
            port: lms.local_addr().unwrap().port(),
        }),
        answered: Some(Ipv4Addr::LOCALHOST),
    };
    let (target, targets) = watch::channel(at(&old));
    let (server, watched) = watch::channel(Some(Ipv4Addr::LOCALHOST));
    let (engine, _queue) = sync_channel(4);
    let (_tell, news) = server_news();
    let link = AlarmLink {
        engine,
        status: Arc::default(),
        server: watched,
        target: targets,
        news,
        zone: watch::channel(TimeZone::UTC).1,
    };
    let mut tasks = JoinSet::new();
    let _handle = spawn(&mut tasks, &config, Mac([2, 0, 0, 0, 0, 1]), None, link);
    let asked = |lms: TcpListener| async move {
        let (mut stream, _) = tokio::time::timeout(Duration::from_secs(10), lms.accept())
            .await
            .expect("the alarms are not asked")
            .unwrap();
        let mut head = [0; 18];
        stream.read_exact(&mut head).await.unwrap();
        assert_eq!(&head, b"POST /jsonrpc.js H");
    };
    asked(old).await;

    server.send_replace(None);
    target.send_replace(at(&new));
    server.send_replace(Some(Ipv4Addr::LOCALHOST));
    asked(new).await;
    tasks.abort_all();
}

#[tokio::test]
async fn the_spawned_alarm_follows_the_zone_of_the_process() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(FILE), toml_of(&saved(vec![seven(None)]))).unwrap();
    let env = melosik_config::Env {
        home: Some(dir.path().into()),
        ..melosik_config::Env::default()
    };
    let mut config = melosik_config::parse("version = 1\n", None, &env).unwrap();
    config.paths.data_dir = dir.path().into();
    let (engine, _queue) = sync_channel(4);
    let (_server, watched) = watch::channel(None);
    let (zone, zones) = watch::channel(TimeZone::UTC);
    let link = AlarmLink {
        engine,
        status: Arc::default(),
        server: watched,
        target: watch::channel(ServerTarget::default()).1,
        news: server_news().1,
        zone: zones,
    };
    let mut tasks = JoinSet::new();
    let handle = spawn(&mut tasks, &config, Mac([2, 0, 0, 0, 0, 1]), None, link);
    let mut upcoming = handle.upcoming;
    let mut due_in = async |tz: TimeZone| {
        let told = upcoming.wait_for(|u| u.as_ref().is_some_and(|u| u.zone == tz));
        let told = tokio::time::timeout(Duration::from_secs(10), told).await;
        told.expect("the zone is not followed").unwrap().clone()
    };
    due_in(TimeZone::UTC).await;
    let east = TimeZone::fixed(jiff::tz::offset(5));
    zone.send_replace(east.clone());
    due_in(east).await;
    tasks.abort_all();
}

#[tokio::test]
async fn spawned_alarm_beats_while_its_alarm_file_hangs() {
    let dir = tempfile::tempdir().unwrap();
    let path = fifo(&dir, FILE);
    let env = melosik_config::Env {
        home: Some(dir.path().into()),
        ..melosik_config::Env::default()
    };
    let mut config = melosik_config::parse("version = 1\n", None, &env).unwrap();
    config.paths.data_dir = dir.path().into();
    let (engine, _queue) = sync_channel(4);
    let (_server, watched) = watch::channel(None);
    let mut tasks = JoinSet::new();
    let link = AlarmLink {
        engine,
        status: Arc::default(),
        server: watched,
        target: watch::channel(ServerTarget::default()).1,
        news: server_news().1,
        zone: watch::channel(TimeZone::UTC).1,
    };
    let _unblock = Unblock(path);
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let handle = spawn_within(NEVER, &mut tasks, &config, mac, None, link);
    // Real time: the read is a blocking task, which holds a paused clock still. Within half the
    // limit of the read, the beats can only come from the start.
    let beats = async {
        while handle.beats.load(Relaxed) < 3 {
            tokio::time::sleep(TICK / 100).await;
        }
    };
    let beat = tokio::time::timeout(NEVER / 2, beats).await;
    assert!(beat.is_ok(), "{}", handle.beats.load(Relaxed));
    tasks.abort_all();
}

#[tokio::test(start_paused = true)]
async fn server_alarm_answered_on_the_server_rings_nothing_locally() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    tokio::time::advance(TICK * 3).await;
    r.status.server_stops.fetch_add(1, Relaxed);
    r.status.stream_playing.store(false, Relaxed);
    r.status.stream_audible.store(false, Relaxed);
    r.until("answered", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), vec![]);
    assert_eq!(r.tells(), vec![]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn server_alarm_that_goes_silent_while_connected_gets_the_local_sound() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    tokio::time::advance(TICK * 3).await;
    r.status.stream_playing.store(false, Relaxed);
    r.status.stream_audible.store(false, Relaxed);
    tokio::time::advance(TICK * 3).await;
    assert!(
        r.ringing.borrow().is_some(),
        "a starved stream is no answer"
    );
    assert_eq!(r.commands(), vec![]);
    tokio::time::sleep(cfg().fallback_delay + TICK * 5).await;
    let played = r.commands();
    assert_eq!(played.len(), 1);
    assert!(is_play(&played[0]));
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(r.commands(), vec![PlayerCommand::StopLocal]);
    r.task.abort();
}

/// The player that leaves its server stops the stream without a stop from the server.
/// Chosen on the screen, or found by itself after the first one went down.
#[tokio::test(start_paused = true)]
async fn a_change_of_server_during_a_ring_gets_the_local_sound() {
    for lost in [false, true] {
        let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
        r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.status.stream_playing.store(true, Relaxed);
        r.status.stream_audible.store(true, Relaxed);
        tokio::time::sleep(TICK * 3).await;
        r.status.stream_playing.store(false, Relaxed);
        r.status.stream_audible.store(false, Relaxed);
        if lost {
            r.server.send_replace(None);
            tokio::time::sleep(TICK * 3).await;
        }
        r.server.send_replace(Some(OTHER));
        // Both are ready at once: the list must be taken for the one of the new server.
        r.inputs.send(AlarmInput::AlarmsOn(false)).await.unwrap();
        r.inputs.send(AlarmInput::Synced(vec![])).await.unwrap();
        tokio::time::sleep(cfg().fallback_delay + TICK * 5).await;
        assert!(r.alarms.borrow().is_empty());
        let played = r.commands();
        // What is left of the server before must not be heard once the local sound ends.
        assert_eq!(played.len(), 2, "{lost}");
        let (drop, play) = if lost { (1, 0) } else { (0, 1) };
        assert_eq!(played[drop], PlayerCommand::Discard, "{lost}");
        assert!(is_play(&played[play]) && r.ringing.borrow().is_some());

        r.status.stream_playing.store(true, Relaxed);
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        r.until("stopped", |r| r.ringing.borrow().is_none()).await;
        tokio::time::sleep(TICK * 3).await;
        assert_eq!(r.commands(), [PlayerCommand::StopLocal]);
        assert_eq!(r.tells(), []);
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_stop_made_without_a_server_is_told_to_the_one_that_rang_only() {
    let same = Ipv4Addr::LOCALHOST;
    for (back, expected) in [(OTHER, vec![]), (same, vec![(same, Told::Stopped)])] {
        let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
        r.server.send_replace(Some(same));
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.server.send_replace(None);
        tokio::time::sleep(TICK * 3).await;
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        r.until("stopped", |r| r.ringing.borrow().is_none()).await;
        assert_eq!(r.tells(), []);

        r.server.send_replace(Some(back));
        r.news
            .send(told(ServerAlarmState::Ringing, cfg().snooze))
            .unwrap();
        tokio::time::sleep(TICK * 3).await;
        assert_eq!(r.tells(), expected);
        r.task.abort();
    }
}

/// The Clock sends the same command as the alarm screen. Its Stop must work wherever the server
/// of the snooze is by then, and reach no other server.
#[tokio::test(start_paused = true)]
async fn a_stop_from_the_clock_ends_the_snooze_wherever_its_server_is() {
    let same = Ipv4Addr::LOCALHOST;
    let snoozed = (same, Told::Snoozed);
    let stopped = (same, Told::SnoozeStopped);
    for (rang, then, expected) in [
        (Some(same), Some(same), vec![snoozed.clone(), stopped]),
        (Some(same), None, vec![snoozed.clone()]),
        (Some(same), Some(OTHER), vec![snoozed]),
        (None, None, vec![]),
        // This copy names no usual server: the first one joined is it, and is owed the answer.
        (None, Some(OTHER), vec![(OTHER, Told::Stopped)]),
    ] {
        let r = rig_told(Arc::new(|_, _| Box::pin(async { Ok(()) }))).await;
        r.server.send_replace(rang);
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        assert_eq!(*r.snoozed.borrow(), None);
        r.inputs.send(AlarmInput::Snooze).await.unwrap();
        r.until("snoozed", |r| r.snoozed.borrow().is_some()).await;
        assert_eq!(*r.ringing.borrow(), None);
        r.server.send_replace(then);
        tokio::time::sleep(TICK * 3).await;
        let stop = from_command(&UiCommand::StopAlarm).unwrap();
        r.inputs.send(stop).await.unwrap();
        r.until("stopped", |r| r.snoozed.borrow().is_none()).await;
        let mut rung = r.ringing.clone();
        rung.mark_unchanged();
        tokio::time::sleep(cfg().snooze * 3).await;
        assert!(!rung.has_changed().unwrap(), "rung again: {then:?}");
        assert_eq!(r.tells(), expected, "{rang:?} then {then:?}");
        r.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn the_screen_is_told_of_a_snooze_kept_across_a_restart() {
    let end = base() + Duration::from_secs(120);
    let r = rig(Some(&toml_of(&killed(end))), None, 8).await;
    r.until("snoozed", |r| r.snoozed.borrow().is_some()).await;
    assert_eq!(*r.ringing.borrow(), None);
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.until("not snoozed", |r| r.snoozed.borrow().is_none())
        .await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_failed_order_is_not_told_again_once_its_server_is_left() {
    for (other, told_again) in [(false, true), (true, false)] {
        let r = rig_deaf(1).await;
        r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
        r.until("ringing", |r| r.ringing.borrow().is_some()).await;
        r.inputs.send(AlarmInput::Stop).await.unwrap();
        r.until("told", |r| r.tells().len() == 1).await;
        if other {
            r.server.send_replace(Some(OTHER));
        }
        for _ in 0..3 {
            tokio::time::sleep(TICK).await;
            r.news
                .send(told(ServerAlarmState::Ringing, cfg().snooze))
                .unwrap();
        }
        tokio::time::sleep(TICK * 3).await;
        assert_eq!(r.tells().len() > 1, told_again, "{:?}", r.tells());
        assert!(r.tells().iter().all(|(ip, _)| *ip == Ipv4Addr::LOCALHOST));
        r.task.abort();
    }
}

fn told(state: ServerAlarmState, snooze: Duration) -> AlarmInput {
    AlarmInput::ServerAlarm(Some(ServerAlarm {
        state: Some(state),
        next: None,
        snooze: Some(snooze),
        playing: state == ServerAlarmState::Ringing,
        volume: None,
    }))
}

/// The stream stop comes first, as another client's Snooze makes it: it answers nothing, the
/// state that follows does, for the server's duration.
#[tokio::test(start_paused = true)]
async fn a_snooze_told_by_the_server_reaches_the_alarm_and_the_screen() {
    let theirs = Duration::from_secs(90);
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    assert_eq!(*r.snooze.borrow(), cfg().snooze);
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.news.send(AlarmInput::ServerAlarm(None)).unwrap();
    r.news.send(told(ServerAlarmState::Idle, theirs)).unwrap();
    r.until("the snooze of the server", |r| *r.snooze.borrow() == theirs)
        .await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.news
        .send(told(ServerAlarmState::Ringing, theirs))
        .unwrap();
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    tokio::time::sleep(TICK * 3).await;
    r.status.server_stops.fetch_add(1, Relaxed);
    r.status.stream_playing.store(false, Relaxed);
    r.status.stream_audible.store(false, Relaxed);
    tokio::time::sleep(TICK * 3).await;
    assert!(r.ringing.borrow().is_some(), "a stream stop is no answer");
    r.news
        .send(told(ServerAlarmState::Snoozed, theirs))
        .unwrap();
    tokio::time::sleep(TICK).await;
    assert!(r.ringing.borrow().is_none());
    tokio::time::sleep(theirs - TICK * 2).await;
    assert!(r.ringing.borrow().is_none());
    tokio::time::sleep(TICK * 3).await;
    assert!(r.ringing.borrow().is_some(), "rings again");
    // The answer came from the server: it is not told back.
    assert_eq!(r.tells(), vec![]);
    assert_eq!(r.commands(), vec![]);
    let (kept, _) = load_saved(&r.path());
    assert_eq!(kept.snooze_s, Some(theirs.as_secs()));
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_snooze_of_the_server_is_kept_across_a_restart_without_it() {
    let file = Saved {
        snooze_s: Some(300),
        ..saved(vec![seven(None)])
    };
    let r = rig(Some(&toml_of(&file)), None, 8).await;
    r.until("published", |r| {
        *r.snooze.borrow() == Duration::from_secs(300)
    })
    .await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_alarm_goes_on_when_the_controller_is_gone() {
    let mut r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.news = Said(server_news().0);
    r.tell = server_news().0;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert!(is_play(&r.commands()[0]));
    r.task.abort();
}

fn sound(r: &Rig) -> Option<RingSound> {
    r.ringing.borrow().as_ref().map(|ring| ring.sound)
}

#[tokio::test(start_paused = true)]
async fn a_ring_ends_at_once_when_the_server_deleted_its_alarm() {
    let rtc = FakeRtc::new(base());
    let next = LocalAlarm {
        id: "b".into(),
        time_s: 8 * 3600,
        ..seven(None)
    };
    let file = toml_of(&saved(vec![seven(None), next]));
    let r = rig(Some(&file), Some((rtc, true)), 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    tokio::time::sleep(cfg().fallback_delay + TICK * 2).await;
    assert!(is_play(&r.commands()[0]));
    r.news.send(AlarmInput::Deleted("a".into())).unwrap();
    r.until("ended", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), SILENCED);
    assert_eq!(r.tells(), vec![(Ipv4Addr::LOCALHOST, Told::Stopped)]);
    r.until("the wake is for the next alarm", |r| {
        r.rtc.wake() == Some(base() + Duration::from_secs(3610))
    })
    .await;
    assert_eq!(r.alarms.borrow().len(), 1);
    r.until("written", |r| load_saved(&r.path()).0.alarms.len() == 1)
        .await;
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_server_is_told_to_stop_only_when_the_current_alarm_is_gone() {
    let r = rig_told(Arc::new(|_, _| Box::pin(async { Ok(()) }))).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    r.news.send(AlarmInput::Deleted("b".into())).unwrap();
    r.inputs
        .send(AlarmInput::Synced(vec![seven(None)]))
        .await
        .unwrap();
    tokio::time::sleep(TICK * 2).await;
    assert!(r.ringing.borrow().is_some());
    assert_eq!(r.tells(), vec![]);
    r.inputs.send(AlarmInput::Snooze).await.unwrap();
    r.until("snoozed", |r| r.ringing.borrow().is_none()).await;
    // Deleted from another client: only the list says it, and the server still holds its snooze.
    r.inputs.send(AlarmInput::Synced(vec![])).await.unwrap();
    r.until("told", |r| r.tells().len() == 2).await;
    assert_eq!(r.tells()[1], (Ipv4Addr::LOCALHOST, Told::SnoozeStopped));
    tokio::time::sleep(cfg().snooze + TICK * 2).await;
    assert!(r.ringing.borrow().is_none());
    assert_eq!(r.commands(), vec![], "music started since goes on");
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_alarm_turned_off_while_it_rings_or_is_snoozed_stops_on_the_server_too() {
    let mut off = seven(None);
    off.enabled = false;
    for input in [
        AlarmInput::Synced(vec![off.clone()]),
        AlarmInput::Accepted(taken(off.clone(), false)),
        AlarmInput::AlarmsOn(false),
    ] {
        for snoozed in [false, true] {
            let case = format!("{input:?}, snoozed: {snoozed}");
            let r = rig_told(Arc::new(|_, _| Box::pin(async { Ok(()) }))).await;
            r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
            r.until("ringing", |r| r.ringing.borrow().is_some()).await;
            if snoozed {
                r.inputs.send(AlarmInput::Snooze).await.unwrap();
                r.until("snoozed", |r| r.ringing.borrow().is_none()).await;
                assert_eq!(r.tells().len(), 1, "{case}");
            }
            r.inputs.send(input.clone()).await.unwrap();
            tokio::time::sleep(TICK * 2).await;
            assert_eq!(*r.ringing.borrow(), None, "{case}");
            let (told, sent) = if snoozed {
                (Told::SnoozeStopped, vec![])
            } else {
                (Told::Stopped, vec![PlayerCommand::Stop])
            };
            let tells = r.tells();
            assert_eq!(tells.last(), Some(&(Ipv4Addr::LOCALHOST, told)), "{case}");
            assert_eq!(r.commands(), sent, "{case}");
            assert_eq!(tells.len(), 1 + usize::from(snoozed), "{case}");
            r.task.abort();
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_one_shot_alarm_disabled_by_its_own_ring_is_not_stopped_on_the_server() {
    let mut once = seven(None);
    once.repeat = false;
    let r = rig(Some(&toml_of(&saved(vec![once.clone()]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    once.enabled = false;
    r.inputs.send(AlarmInput::Synced(vec![once])).await.unwrap();
    tokio::time::sleep(TICK * 2).await;
    assert!(r.ringing.borrow().is_some());
    assert_eq!(r.tells(), vec![]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_ring_goes_on_with_the_copy_of_its_alarm_and_the_server_is_not_stopped() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    tokio::time::sleep(cfg().fallback_delay + TICK * 2).await;
    assert!(is_play(&r.commands()[0]));
    let copy = LocalAlarm {
        id: "c".into(),
        ..seven(None)
    };
    r.inputs.send(AlarmInput::Synced(vec![copy])).await.unwrap();
    let rings = |r: &Rig, id: &str| {
        r.ringing
            .borrow()
            .as_ref()
            .is_some_and(|ring| ring.id == id)
    };
    r.until("the ring has the new id", |r| rings(r, "c")).await;
    assert_eq!(*r.kept.borrow(), ["c"]);
    assert_eq!(r.commands(), vec![]);
    assert_eq!(r.tells(), vec![]);
    r.inputs.send(AlarmInput::Stop).await.unwrap();
    r.until("stopped", |r| r.ringing.borrow().is_none()).await;
    assert_eq!(r.commands(), SILENCED);
    assert_eq!(r.tells(), vec![(Ipv4Addr::LOCALHOST, Told::Stopped)]);
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_replaced_alarm_is_forgotten_when_the_list_is_read_again() {
    let r = rig(None, None, 8).await;
    let at_eight = |id: &str| {
        let mut a = lms(id);
        a.spec.time = Duration::from_secs(8 * 3600);
        a
    };
    let list = Arc::new(Mutex::new(vec![at_eight("a")]));
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    let reads = tokio::spawn(sync(
        r.server.subscribe(),
        {
            let list = list.clone();
            move |_| std::future::ready(Ok(all(list.lock().unwrap().clone())))
        },
        no_names,
        r.alarms.clone(),
        r.tell.clone(),
    ));
    let ids = |r: &Rig| -> Vec<String> { r.alarms.borrow().iter().map(|a| a.id.clone()).collect() };
    r.until("read", |r| ids(r) == ["a"]).await;
    *list.lock().unwrap() = vec![at_eight("new1")];
    r.tell.resync();
    tokio::time::sleep(SYNC_GAP + TICK * 2).await;
    assert_eq!(ids(&r), ["new1"]);
    reads.abort();
    r.task.abort();
}

/// Rings alarm "a", then reads server lists without it, which name it in `unread` or not.
async fn ring_then_read(unread: Vec<String>) -> (Rig, tokio::task::JoinHandle<()>) {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    let reads = tokio::spawn(sync(
        r.server.subscribe(),
        move |_| {
            let unread = unread.clone();
            async move {
                Ok(ServerAlarms {
                    unread,
                    ..all(Vec::new())
                })
            }
        },
        no_names,
        r.alarms.clone(),
        r.tell.clone(),
    ));
    tokio::time::sleep(SYNC_PERIOD * 2).await;
    (r, reads)
}

#[tokio::test(start_paused = true)]
async fn a_ring_goes_on_when_its_alarm_is_listed_but_unreadable() {
    let (r, reads) = ring_then_read(vec!["a".into()]).await;
    assert!(r.ringing.borrow().is_some());
    assert_eq!(r.tells(), vec![]);
    assert_eq!(*r.alarms.borrow(), [seven(None)]);
    reads.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_ring_ends_when_the_server_list_is_empty() {
    let (r, reads) = ring_then_read(Vec::new()).await;
    assert!(r.ringing.borrow().is_none());
    assert_eq!(r.tells(), vec![(Ipv4Addr::LOCALHOST, Told::Stopped)]);
    assert!(r.alarms.borrow().is_empty());
    reads.abort();
    r.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_screen_learns_which_sound_rings_and_when_it_changes() {
    let r = rig(Some(&toml_of(&saved(vec![seven(None)]))), None, 8).await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    assert_eq!(sound(&r), Some(RingSound::Server));
    r.until("silent server", |r| sound(r) == Some(RingSound::BuiltIn))
        .await;
    r.server.send_replace(None);
    r.until("lost", |r| sound(r) == Some(RingSound::Unreachable))
        .await;
    r.server.send_replace(Some(Ipv4Addr::LOCALHOST));
    r.until("back", |r| sound(r) == Some(RingSound::BuiltIn))
        .await;
    r.status.stream_playing.store(true, Relaxed);
    r.status.stream_audible.store(true, Relaxed);
    r.until("the station", |r| sound(r) == Some(RingSound::Server))
        .await;
    r.task.abort();
}
