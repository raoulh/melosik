use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::tz::TimeZone;
use melosik_config::{Backend, Display};
use melosik_core::{
    ButtonId, ConnectionState, HalEvent, Lane, LmsAnswer, LmsFailure, LmsReply, NowPlaying,
    RingSound, Ticket, UiUpdate,
};
use melosik_hal::InputSource;
use melosik_testkit::fake::FakeInput;
use melosik_ui::{Lang, Model};
use tokio::sync::{mpsc, watch};

use super::*;

fn rung(id: &str) -> Ringing {
    Ringing {
        id: id.into(),
        sound: RingSound::Unreachable,
    }
}

fn slint(backend: Option<&str>) -> SlintEnv<'_> {
    SlintEnv {
        backend,
        ..SlintEnv::default()
    }
}

fn display(backend: Backend) -> Display {
    Display {
        backend,
        ..Display::default()
    }
}

#[test]
fn linuxkms_without_a_drm_card_is_refused() {
    let none = tempfile::tempdir().unwrap();
    let missing = none.path().join("absent");
    let kms = display(Backend::Linuxkms);
    let err = backend(&kms, slint(None), none.path()).unwrap_err();
    assert!(err.contains("DRM"), "{err}");
    assert!(backend(&kms, slint(None), &missing).is_err());
    let auto = display(Backend::Auto);
    assert!(backend(&auto, slint(Some("linuxkms-software")), none.path()).is_err());
    assert_eq!(backend(&auto, slint(Some("winit")), none.path()), Ok(None));
    assert_eq!(backend(&auto, slint(None), none.path()), Ok(None));
    std::fs::write(none.path().join("renderD128"), "").unwrap();
    assert!(backend(&kms, slint(None), none.path()).is_err());
    std::fs::write(none.path().join("card0"), "").unwrap();
    assert_eq!(
        backend(&kms, slint(None), none.path()),
        Ok(Some("linuxkms"))
    );
    assert!(backend(&auto, slint(Some("linuxkms")), none.path()).is_ok());
}

#[test]
fn linuxkms_is_left_to_slint_when_it_is_told_where_to_draw() {
    let none = tempfile::tempdir().unwrap();
    let kms = display(Backend::Linuxkms);
    let device = SlintEnv {
        drm_device: true,
        ..SlintEnv::default()
    };
    assert_eq!(backend(&kms, device, none.path()), Ok(Some("linuxkms")));
    let fbdev = SlintEnv {
        linuxfb: true,
        ..SlintEnv::default()
    };
    assert_eq!(backend(&kms, fbdev, none.path()), Ok(Some("linuxkms")));
}

#[test]
fn the_config_backend_wins_over_the_environment() {
    let dir = tempfile::tempdir().unwrap();
    let winit = display(Backend::Winit);
    assert_eq!(
        backend(&winit, slint(Some("linuxkms")), dir.path()),
        Ok(Some("winit"))
    );
}

#[test]
fn rotation_goes_to_slint_unless_already_set() {
    let mut d = Display::default();
    assert_eq!(kms_rotation(&d, None), None);
    d.rotation = 90;
    assert_eq!(kms_rotation(&d, None).as_deref(), Some("90"));
    assert_eq!(kms_rotation(&d, Some("180")), None);
}

#[test]
fn screen_carries_the_diagonal_and_the_forced_scale() {
    let mut d = Display::default();
    let (info, forced) = screen(&d, 720, 720);
    assert_eq!(
        (info.width_px, info.height_px, info.diagonal_mm),
        (720, 720, None)
    );
    assert_eq!(forced, None);
    d.diagonal_mm = Some(101.6);
    d.scale = Some(1.5);
    let (info, forced) = screen(&d, 1280, 800);
    assert_eq!(info.width_px, 1280);
    assert!((info.diagonal_mm.unwrap() - 101.6).abs() < 1e-3);
    assert_eq!(forced, Some(1.5));
}

#[test]
fn fit_reports_a_new_size_once() {
    let mut fit = Fit::default();
    assert!(!fit.changed(0, 720));
    assert!(fit.changed(720, 720));
    assert!(!fit.changed(720, 720));
    assert!(fit.changed(1280, 720));
    assert!(!fit.changed(1280, 0));
}

#[test]
fn wall_clock_counts_weekdays_from_monday() {
    let monday: jiff::Zoned = "2026-11-30T06:42:00[UTC]".parse().unwrap();
    let w = wall_clock(&monday);
    assert_eq!(
        (w.weekday, w.day, w.month, w.hour, w.minute),
        (0, 30, 11, 6, 42)
    );
    let sunday: jiff::Zoned = "2026-12-06T23:05:00[UTC]".parse().unwrap();
    assert_eq!(wall_clock(&sunday).weekday, 6);
}

fn counting() -> (Arc<Bridge>, Arc<AtomicU32>) {
    let wakes = Arc::new(AtomicU32::new(0));
    let w = wakes.clone();
    (
        Bridge::new(move || {
            w.fetch_add(1, Relaxed);
        }),
        wakes,
    )
}

#[test]
fn a_burst_costs_one_wake_and_keeps_the_latest_of_each_kind() {
    let (bridge, wakes) = counting();
    bridge.post(UiUpdate::Volume(10));
    bridge.post(UiUpdate::NextAlarm(None));
    bridge.post(UiUpdate::Volume(12));
    assert_eq!(wakes.load(Relaxed), 1);
    assert_eq!(
        bridge.take(),
        [UiUpdate::Volume(12), UiUpdate::NextAlarm(None)]
    );
    assert!(bridge.take().is_empty());
    bridge.post(UiUpdate::Volume(14));
    assert_eq!(wakes.load(Relaxed), 2);
}

/// The alarm posts from the io thread while the UI thread is busy elsewhere: the ring waits in
/// the bridge, beside a burst from the controller, and opens the screen at the next take.
#[test]
fn a_ring_posted_while_the_ui_is_busy_opens_the_screen_at_the_next_take() {
    let (bridge, wakes) = counting();
    let io = bridge.clone();
    std::thread::spawn(move || {
        for v in 0..50 {
            io.post(UiUpdate::Volume(v));
        }
        io.post(UiUpdate::AlarmRinging(Some(rung("a"))));
        io.post(UiUpdate::Network(false));
    })
    .join()
    .unwrap();
    assert_eq!(wakes.load(Relaxed), 1);
    let mut model = Model::new(Lang::En, "lms");
    for update in bridge.take() {
        model.apply(&update, Duration::ZERO);
    }
    assert!(model.ringing());
}

fn answer(lane: Lane, seq: u64) -> UiUpdate {
    UiUpdate::Answer(LmsAnswer {
        ticket: Ticket { lane, seq },
        result: if seq.is_multiple_of(2) {
            Ok(LmsReply::Done)
        } else {
            Err(LmsFailure::NotConnected)
        },
    })
}

#[test]
fn answers_keep_the_latest_of_each_lane_and_all_those_of_the_alarms() {
    let (bridge, _wakes) = counting();
    bridge.post(answer(Lane::Transport, 2));
    bridge.post(answer(Lane::Browse, 1));
    bridge.post(answer(Lane::Transport, 3));
    bridge.post(answer(Lane::Transport, 1));
    bridge.post(UiUpdate::Volume(10));
    bridge.post(answer(Lane::Alarms, 1));
    bridge.post(answer(Lane::Alarms, 2));
    assert_eq!(
        bridge.take(),
        [
            answer(Lane::Transport, 3),
            answer(Lane::Browse, 1),
            UiUpdate::Volume(10),
            answer(Lane::Alarms, 1),
            answer(Lane::Alarms, 2),
        ]
    );
}

fn pixels(side: u32) -> melosik_ui::CoverPixels {
    let buffer = || slint::SharedPixelBuffer::new(side, side);
    melosik_ui::CoverPixels {
        cover: buffer(),
        card: buffer(),
        backdrop: buffer(),
        of: None,
    }
}

#[test]
fn the_cover_keeps_only_the_latest_and_shares_the_wake() {
    let (bridge, wakes) = counting();
    assert!(bridge.take_cover().is_none());
    bridge.post_cover(Some(pixels(4)));
    bridge.post(UiUpdate::Volume(10));
    bridge.post_cover(Some(pixels(8)));
    assert_eq!(wakes.load(Relaxed), 1);
    assert_eq!(bridge.take(), [UiUpdate::Volume(10)]);
    let latest = bridge.take_cover().unwrap().unwrap();
    assert_eq!(latest.cover.width(), 8);
    assert!(bridge.take_cover().is_none());
    bridge.post_cover(None);
    assert_eq!(wakes.load(Relaxed), 2);
    assert!(bridge.take_cover().unwrap().is_none());
}

#[test]
fn one_call_takes_the_updates_and_the_cover() {
    let (bridge, wakes) = counting();
    bridge.post(UiUpdate::Volume(10));
    bridge.post_cover(Some(pixels(4)));
    let (updates, cover) = bridge.take_with_cover();
    assert_eq!(updates, [UiUpdate::Volume(10)]);
    assert_eq!(cover.unwrap().unwrap().cover.width(), 4);
    let (updates, cover) = bridge.take_with_cover();
    assert!(updates.is_empty() && cover.is_none());
    bridge.post_cover(None);
    assert_eq!(wakes.load(Relaxed), 2);
}

#[test]
fn thumbnails_keep_the_latest_of_each_key_apart_from_the_cover() {
    let (bridge, wakes) = counting();
    let key = |id: &str| ThumbKey {
        cover: melosik_core::CoverRef::Artwork(id.into()),
        side: 72,
    };
    assert!(bridge.take_thumbs().is_empty());
    bridge.post_thumb(key("a"), None);
    bridge.post_cover(Some(pixels(4)));
    bridge.post_thumb(key("b"), None);
    bridge.post_thumb(key("a"), Some(slint::SharedPixelBuffer::new(6, 6)));
    assert_eq!(wakes.load(Relaxed), 1);
    let thumbs = bridge.take_thumbs();
    assert_eq!(thumbs.len(), 2);
    assert_eq!(thumbs[&key("a")].as_ref().map(|t| t.width()), Some(6));
    assert!(thumbs[&key("b")].is_none());
    assert!(bridge.take_thumbs().is_empty());
    assert_eq!(bridge.take_cover().unwrap().unwrap().cover.width(), 4);
    bridge.post_thumb(key("a"), None);
    assert_eq!(wakes.load(Relaxed), 2);
}

fn status(volume: u8) -> UiUpdate {
    UiUpdate::NowPlaying(NowPlaying {
        volume,
        ..NowPlaying::default()
    })
}

fn connected() -> UiUpdate {
    UiUpdate::Connection(ConnectionState::Connected {
        version: "9.1.2".into(),
    })
}

fn told(level: u8) -> LmsVolume {
    LmsVolume {
        losses: 0,
        level: Some(level),
    }
}

#[test]
fn shown_volume_waits_for_lms_then_follows_the_knob() {
    let mut v = ShownVolume::default();
    assert_eq!(v.turn(1), None);
    assert_eq!(v.lms(told(40)), None);
    assert_eq!(v.lms(told(40)), None);
    assert_eq!(v.lms(told(42)), Some(42));
    assert_eq!(v.turn(3), Some(48));
    assert_eq!(v.turn(-100), Some(0));
    assert_eq!(v.turn(100), Some(100));
}

#[test]
fn a_status_never_moves_the_volume_while_the_knob_turns() {
    let mut v = ShownVolume::default();
    v.lms(told(40));
    assert_eq!(v.turn(1), Some(42));
    assert_eq!(v.lms(told(41)), None, "older than the notch");
    assert_eq!(v.turn(1), Some(44), "from the volume shown");
    assert_eq!(v.lms(told(44)), None);
    assert_eq!(v.settle(), None, "LMS agrees");
    assert_eq!(v.lms(told(30)), Some(30));

    assert_eq!(v.turn(1), Some(32));
    assert_eq!(v.settle(), Some(30), "LMS never took the step");
    assert_eq!(v.turn(1), Some(32));
}

#[test]
fn a_server_joined_again_is_heard_in_silence_even_when_the_loss_went_unseen() {
    let mut now = LmsVolume::default();
    assert!(!now.follow(&connected()));
    assert!(!now.follow(&UiUpdate::Connection(ConnectionState::Connecting)));
    assert!(now.follow(&status(40)));
    assert!(!now.follow(&status(40)));
    assert!(!now.follow(&connected()));
    assert!(!now.follow(&UiUpdate::Network(false)));
    let mut v = ShownVolume::default();
    assert_eq!(v.lms(now), None);
    assert_eq!(v.turn(1), Some(42));

    assert!(now.follow(&UiUpdate::Connection(ConnectionState::Disconnected)));
    let lost = now;
    assert!(now.follow(&status(60)));
    let mut seen = ShownVolume::default();
    seen.lms(told(40));
    assert_eq!(seen.lms(lost), None);
    assert_eq!(seen.turn(1), None, "no volume to start from");
    assert_eq!(seen.lms(now), None);
    assert_eq!(v.lms(now), None);
    assert_eq!(v.turn(1), Some(62));
}

const SILENT: [u8; 0] = [];

/// The banner task fed as in the app: the updates of the controller on one side, the knob on
/// the other.
struct Banner {
    bridge: Arc<Bridge>,
    post: Box<dyn Fn(UiUpdate)>,
    knob: mpsc::Sender<i32>,
}

impl Banner {
    fn start() -> Self {
        let (bridge, _) = counting();
        let (tell, lms) = watch::channel(LmsVolume::default());
        let (knob, turns) = mpsc::channel(8);
        tokio::spawn(volume(lms, turns, bridge.clone()));
        let alarm = crate::alarm::server_news().0;
        let post = Box::new(post_with_resync(bridge.clone(), alarm, tell));
        Self { bridge, post, knob }
    }

    async fn told(&self, update: UiUpdate) -> Vec<u8> {
        (self.post)(update);
        self.shown().await
    }

    async fn turned(&self, notches: i32) -> Vec<u8> {
        self.knob.send(notches).await.unwrap();
        self.shown().await
    }

    async fn after(&self, time: Duration) -> Vec<u8> {
        tokio::time::sleep(time).await;
        self.shown().await
    }

    async fn shown(&self) -> Vec<u8> {
        tokio::task::yield_now().await;
        let volume = |u| match u {
            UiUpdate::Volume(v) => Some(v),
            _ => None,
        };
        self.bridge.take().into_iter().filter_map(volume).collect()
    }
}

/// The volume set by the user stays in every status of a fade, whatever plays meanwhile.
#[tokio::test(start_paused = true)]
async fn a_fade_shows_no_banner_and_a_change_made_elsewhere_shows_one() {
    let b = Banner::start();
    b.told(connected()).await;
    assert_eq!(b.told(status(40)).await, SILENT, "the first status");
    for _ in 0..20 {
        assert_eq!(b.told(status(40)).await, SILENT);
        assert_eq!(b.after(Duration::from_millis(50)).await, SILENT);
    }
    assert_eq!(b.told(status(55)).await, [55]);
}

#[tokio::test(start_paused = true)]
async fn the_banner_ends_on_the_volume_of_lms_in_every_order() {
    const STATUS: Duration = Duration::from_millis(1300);
    let b = Banner::start();
    b.told(status(40)).await;

    assert_eq!(b.turned(1).await, [42]);
    assert_eq!(b.told(status(40)).await, SILENT, "a status from before");
    assert_eq!(b.after(STATUS).await, SILENT);
    assert_eq!(b.turned(1).await, [44]);
    assert_eq!(b.told(status(42)).await, SILENT, "the first notch");
    assert_eq!(b.after(STATUS).await, SILENT);
    assert_eq!(b.told(status(44)).await, SILENT);
    assert_eq!(b.after(KNOB_HOLD).await, SILENT);

    assert_eq!(b.turned(1).await, [46]);
    assert_eq!(b.told(status(20)).await, SILENT, "set elsewhere meanwhile");
    assert_eq!(b.after(KNOB_HOLD).await, [20]);
    assert_eq!(b.turned(1).await, [22]);
}

#[tokio::test(start_paused = true)]
async fn a_reconnection_shows_no_banner() {
    let b = Banner::start();
    b.told(status(40)).await;
    b.turned(1).await;
    (b.post)(UiUpdate::Connection(ConnectionState::Disconnected));
    (b.post)(connected());
    assert_eq!(b.told(status(70)).await, SILENT);
    assert_eq!(b.after(KNOB_HOLD).await, SILENT);
    assert_eq!(b.told(status(71)).await, [71]);
}

#[tokio::test(start_paused = true)]
async fn knob_to_forwards_only_turns() {
    let (tx, mut rx) = mpsc::channel(1);
    let (both, mut other) = mpsc::channel(4);
    let (bridge, _) = counting();
    let activity = Arc::new(Activity::default());
    let mut f = knob_to(
        vec![tx, both],
        activity.clone(),
        Arc::default(),
        bridge.clone(),
    );
    f(&HalEvent::Button {
        id: ButtonId::Snooze,
        pressed: true,
    });
    tokio::time::timeout(Duration::from_secs(1), activity.seen.notified())
        .await
        .expect("a button is a use of the radio");
    f(&HalEvent::Knob { delta: -2 });
    f(&HalEvent::Knob { delta: 5 });
    assert_eq!(rx.try_recv(), Ok(-2));
    assert_eq!(other.try_recv(), Ok(-2));
    assert_eq!(other.try_recv(), Ok(5));
    assert!(rx.try_recv().is_err());
    assert_eq!(bridge.take(), []);
}

#[test]
fn a_screen_that_takes_the_knob_gets_every_notch_and_the_player_none() {
    let (tx, mut player) = mpsc::channel(4);
    let (bridge, _) = counting();
    let taken = Arc::new(AtomicBool::new(true));
    let mut f = knob_to(vec![tx], Arc::default(), taken.clone(), bridge.clone());
    f(&HalEvent::Knob { delta: 3 });
    f(&HalEvent::Knob { delta: -1 });
    f(&HalEvent::Knob { delta: 2 });
    assert_eq!(bridge.take(), [UiUpdate::Knob(4)]);
    assert!(player.try_recv().is_err());
    taken.store(false, Relaxed);
    f(&HalEvent::Knob { delta: 1 });
    assert_eq!(bridge.take(), []);
    assert_eq!(player.try_recv(), Ok(1));
}

#[test]
fn the_turn_that_lights_the_screen_leaves_the_volume() {
    let (tx, mut rx) = mpsc::channel(4);
    let activity = Arc::new(Activity::default());
    let mut f = knob_to(vec![tx], activity.clone(), Arc::default(), counting().0);
    activity.wakes.store(true, Relaxed);
    f(&HalEvent::Knob { delta: 1 });
    assert!(rx.try_recv().is_err());
    activity.wakes.store(false, Relaxed);
    f(&HalEvent::Knob { delta: 2 });
    assert_eq!(rx.try_recv(), Ok(2));
    activity.wakes.store(true, Relaxed);
    activity.no_screen();
    f(&HalEvent::Knob { delta: 3 });
    assert_eq!(rx.try_recv(), Ok(3), "no screen to light");
}

#[test]
fn the_turn_that_lights_the_screen_does_not_reach_a_page_that_holds_the_knob() {
    let (tx, mut player) = mpsc::channel(4);
    let (bridge, _) = counting();
    let activity = Arc::new(Activity::default());
    let taken = Arc::new(AtomicBool::new(true));
    let mut f = knob_to(vec![tx], activity.clone(), taken, bridge.clone());
    activity.wakes.store(true, Relaxed);
    f(&HalEvent::Knob { delta: 3 });
    assert_eq!(bridge.take(), []);
    activity.wakes.store(false, Relaxed);
    f(&HalEvent::Knob { delta: 2 });
    assert_eq!(bridge.take(), [UiUpdate::Knob(2)]);
    assert!(player.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn the_banner_counts_from_the_value_shown_after_the_waking_notch() {
    let (bridge, _) = counting();
    let (lms_tx, lms) = watch::channel(LmsVolume::default());
    let (turns_tx, turns) = mpsc::channel(8);
    let shown = tokio::spawn(volume(lms, turns, bridge.clone()));
    lms_tx.send_replace(told(50));
    tokio::task::yield_now().await;
    let activity = Arc::new(Activity::default());
    let mut f = knob_to(
        vec![turns_tx],
        activity.clone(),
        Arc::default(),
        bridge.clone(),
    );
    activity.wakes.store(true, Relaxed);
    f(&HalEvent::Knob { delta: 5 });
    activity.wakes.store(false, Relaxed);
    f(&HalEvent::Knob { delta: 1 });
    drop((f, lms_tx));
    shown.await.unwrap();
    assert_eq!(bridge.take(), [UiUpdate::Volume(52)]);
}

#[tokio::test(start_paused = true)]
async fn the_notches_of_a_page_that_holds_the_knob_leave_the_player_banner() {
    let (bridge, _) = counting();
    let (lms_tx, lms) = watch::channel(LmsVolume::default());
    let (turns_tx, turns) = mpsc::channel(8);
    let shown = tokio::spawn(volume(lms, turns, bridge.clone()));
    lms_tx.send_replace(told(50));
    tokio::task::yield_now().await;
    let taken = Arc::new(AtomicBool::new(true));
    let mut f = knob_to(
        vec![turns_tx],
        Arc::default(),
        taken.clone(),
        bridge.clone(),
    );
    f(&HalEvent::Knob { delta: 5 });
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::Knob(5)], "no banner");
    taken.store(false, Relaxed);
    f(&HalEvent::Knob { delta: 1 });
    drop((f, lms_tx));
    shown.await.unwrap();
    assert_eq!(bridge.take(), [UiUpdate::Volume(52)]);
}

/// Fake knob → alarm button task → volume task → bridge → the model the UI thread presents.
#[tokio::test(start_paused = true)]
async fn a_knob_turn_shows_the_volume_banner() {
    let (bridge, _) = counting();
    let (lms_tx, lms) = watch::channel(LmsVolume::default());
    let (turns_tx, turns) = mpsc::channel(8);
    let (alarm, _alarm_rx) = mpsc::channel(8);
    let shown = tokio::spawn(volume(lms, turns, bridge.clone()));
    lms_tx.send_replace(told(50));
    tokio::task::yield_now().await;
    let knob: Box<dyn InputSource> = Box::new(FakeInput::new([Ok(HalEvent::Knob { delta: 1 })]));
    let to = knob_to(
        vec![turns_tx],
        Arc::default(),
        Arc::default(),
        bridge.clone(),
    );
    crate::alarm::buttons(vec![knob], alarm, to).await;
    drop(lms_tx);
    shown.await.unwrap();

    let updates = bridge.take();
    assert_eq!(updates, [UiUpdate::Volume(52)]);
    let mut model = Model::new(Lang::En, "lms");
    let at = Duration::from_secs(5);
    assert_eq!(model.volume_hide_at(), None);
    for u in &updates {
        model.apply(u, at);
    }
    assert!(model.volume_hide_at().is_some_and(|t| t > at));
}

#[tokio::test(start_paused = true)]
async fn an_lms_change_shows_the_banner_and_a_closed_player_does_not_stop_the_knob() {
    let (bridge, _) = counting();
    let (lms_tx, lms) = watch::channel(told(30));
    let (turns_tx, turns) = mpsc::channel(8);
    let shown = tokio::spawn(volume(lms, turns, bridge.clone()));
    tokio::task::yield_now().await;
    lms_tx.send_replace(told(30));
    tokio::task::yield_now().await;
    lms_tx.send_replace(told(35));
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::Volume(35)]);
    drop(lms_tx);
    tokio::task::yield_now().await;
    turns_tx.send(-1).await.unwrap();
    drop(turns_tx);
    shown.await.unwrap();
    assert_eq!(bridge.take(), [UiUpdate::Volume(33)]);
}

#[tokio::test]
async fn with_no_input_an_lms_change_still_shows_the_banner() {
    let (bridge, _) = counting();
    let (lms_tx, lms) = watch::channel(told(30));
    let (turns_tx, turns) = mpsc::channel(8);
    drop(turns_tx);
    let shown = tokio::spawn(volume(lms, turns, bridge.clone()));
    tokio::task::yield_now().await;
    lms_tx.send_replace(told(30));
    tokio::task::yield_now().await;
    lms_tx.send_replace(told(40));
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::Volume(40)]);
    assert!(!shown.is_finished());
    drop(lms_tx);
    shown.await.unwrap();
}

fn instant(text: &str) -> SystemTime {
    SystemTime::from(text.parse::<Timestamp>().unwrap())
}

fn card(hour: u8, minute: u8, day: AlarmDay) -> NextAlarm {
    NextAlarm {
        hour,
        minute,
        day,
        source: String::new(),
        built_in: false,
    }
}

fn card_at(at: SystemTime, now: SystemTime, zone: &TimeZone) -> Option<NextAlarm> {
    next_alarm(
        &Upcoming {
            at,
            zone: zone.clone(),
            station: None,
            built_in: false,
        },
        now,
    )
}

#[test]
fn the_card_names_the_station_of_the_alarm() {
    let next = Upcoming {
        at: instant("2026-12-16T07:00:00Z"),
        zone: TimeZone::UTC,
        station: Some("Radio Nova".into()),
        built_in: false,
    };
    let shown = next_alarm(&next, instant("2026-12-16T06:00:00Z")).unwrap();
    assert_eq!(shown.source, "Radio Nova");
}

#[test]
fn the_card_names_the_day_relative_to_the_local_date() {
    let now = instant("2026-12-16T06:59:50Z");
    let utc = TimeZone::UTC;
    let at = |s| card_at(instant(s), now, &utc);
    assert_eq!(
        at("2026-12-16T07:00:00Z"),
        Some(card(7, 0, AlarmDay::Today))
    );
    assert_eq!(
        at("2026-12-17T07:30:00Z"),
        Some(card(7, 30, AlarmDay::Tomorrow))
    );
    // 2026-12-19 is a Saturday.
    assert_eq!(
        at("2026-12-19T07:00:00Z"),
        Some(card(7, 0, AlarmDay::Weekday(5)))
    );
}

#[test]
fn the_card_uses_the_local_date_not_the_utc_one() {
    let paris = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
    // 23:30 in Paris on the 16th; the ring is 00:30 on the 17th there, still the 16th in UTC.
    let now = instant("2026-12-16T22:30:00Z");
    let at = instant("2026-12-16T23:30:00Z");
    assert_eq!(
        card_at(at, now, &paris),
        Some(card(0, 30, AlarmDay::Tomorrow))
    );
}

#[test]
fn the_card_shows_local_time_across_a_dst_change() {
    let ny = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
    // Clocks go forward on 2026-03-08: the same 08:00 is 13:00 UTC before and 12:00 after.
    let now = instant("2026-03-07T10:00:00Z");
    assert_eq!(
        card_at(instant("2026-03-08T12:00:00Z"), now, &ny),
        Some(card(8, 0, AlarmDay::Tomorrow))
    );
    assert_eq!(
        card_at(instant("2026-03-07T13:00:00Z"), now, &ny),
        Some(card(8, 0, AlarmDay::Today))
    );
}

#[test]
fn the_epoch_is_midnight_in_utc() {
    assert_eq!(
        card_at(
            SystemTime::UNIX_EPOCH,
            SystemTime::UNIX_EPOCH,
            &TimeZone::UTC
        ),
        Some(card(0, 0, AlarmDay::Today))
    );
}

#[test]
fn a_time_out_of_range_gives_no_card() {
    let far = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000_000);
    assert_eq!(card_at(far, SystemTime::UNIX_EPOCH, &TimeZone::UTC), None);
}

#[tokio::test(start_paused = true)]
async fn the_card_follows_the_deadline_and_hides_without_alarm() {
    let (bridge, _) = counting();
    let now = instant("2026-12-16T06:59:50Z");
    let ring = Upcoming {
        at: instant("2026-12-16T07:00:00Z"),
        zone: TimeZone::UTC,
        station: None,
        built_in: false,
    };
    let (tx, rx) = watch::channel(Some(ring.clone()));
    let task = tokio::spawn(next_alarm_card(rx, bridge.clone(), move || now));
    tokio::task::yield_now().await;
    assert_eq!(
        bridge.take(),
        [UiUpdate::NextAlarm(Some(card(7, 0, AlarmDay::Today)))]
    );

    tx.send_replace(Some(ring));
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), []);

    tx.send_replace(None);
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::NextAlarm(None)]);
    drop(tx);
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn no_refresh_tick_runs_while_there_is_no_card() {
    let (bridge, _) = counting();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = calls.clone();
    let far = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000_000);
    let (tx, rx) = watch::channel(Some(Upcoming {
        at: far,
        zone: TimeZone::UTC,
        station: None,
        built_in: false,
    }));
    let task = tokio::spawn(next_alarm_card(rx, bridge.clone(), move || {
        counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        SystemTime::UNIX_EPOCH
    }));
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::NextAlarm(None)]);
    tokio::time::sleep(NEXT_ALARM_REFRESH * 3).await;
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    drop(tx);
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_card_day_changes_at_midnight_without_a_new_deadline() {
    let (bridge, _) = counting();
    let now = Arc::new(Mutex::new(instant("2026-12-16T23:59:30Z")));
    let clock = now.clone();
    let (tx, rx) = watch::channel(Some(Upcoming {
        at: instant("2026-12-17T07:00:00Z"),
        zone: TimeZone::UTC,
        station: None,
        built_in: false,
    }));
    let task = tokio::spawn(next_alarm_card(rx, bridge.clone(), move || {
        *clock.lock().unwrap()
    }));
    tokio::task::yield_now().await;
    assert_eq!(
        bridge.take(),
        [UiUpdate::NextAlarm(Some(card(7, 0, AlarmDay::Tomorrow)))]
    );
    *now.lock().unwrap() = instant("2026-12-17T00:00:30Z");
    tokio::time::sleep(NEXT_ALARM_REFRESH + Duration::from_secs(1)).await;
    assert_eq!(
        bridge.take(),
        [UiUpdate::NextAlarm(Some(card(7, 0, AlarmDay::Today)))]
    );
    drop(tx);
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_alarm_list_and_the_ring_reach_the_screen() {
    let (bridge, _) = counting();
    let alarm = melosik_alarm::LocalAlarm {
        id: "a".into(),
        time_s: 7 * 3600,
        days: vec![1, 2],
        enabled: true,
        repeat: true,
        volume: None,
        url: Some("radio://x".into()),
        station: Some("X".into()),
        shuffle: None,
    };
    let (list, alarms) = watch::channel(vec![alarm.clone()]);
    let (ring, ringing) = watch::channel(None);
    let (_snoozes, snooze) = watch::channel(Duration::from_secs(9 * 60));
    let (_volumes, default) = watch::channel(None);
    let (_switch, alarms_on) = watch::channel(true);
    let task = tokio::spawn(alarm_screen(
        alarms,
        alarms_on,
        ringing,
        snooze,
        default,
        bridge.clone(),
    ));
    tokio::task::yield_now().await;
    let mut got = bridge.take();
    got.sort_by_key(|u| match u {
        UiUpdate::Alarms(_) => 0,
        UiUpdate::AlarmRinging(_) => 1,
        UiUpdate::SnoozeMinutes(_) => 2,
        UiUpdate::AlarmDefaultVolume(_) => 3,
        _ => 4,
    });
    assert_eq!(
        got,
        [
            UiUpdate::Alarms(vec![melosik_core::LmsAlarm::from(&alarm)]),
            UiUpdate::AlarmRinging(None),
            UiUpdate::SnoozeMinutes(9),
            UiUpdate::AlarmDefaultVolume(None),
            UiUpdate::AlarmsOn(true),
        ]
    );
    ring.send_replace(Some(rung("a")));
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::AlarmRinging(Some(rung("a")))]);
    list.send_replace(Vec::new());
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::Alarms(Vec::new())]);
    drop(list);
    task.await.unwrap();
    drop(ring);
}

#[tokio::test(start_paused = true)]
async fn the_ring_screen_hears_the_end_of_the_ring_and_the_task_ends_with_the_alarm() {
    let (bridge, _) = counting();
    let (_list, alarms) = watch::channel(Vec::new());
    let (ring, ringing) = watch::channel(None);
    let (_snoozes, snooze) = watch::channel(Duration::from_secs(9 * 60));
    let (_volumes, default) = watch::channel(None);
    let (_switch, alarms_on) = watch::channel(true);
    let task = tokio::spawn(alarm_screen(
        alarms,
        alarms_on,
        ringing,
        snooze,
        default,
        bridge.clone(),
    ));
    tokio::task::yield_now().await;
    bridge.take();
    ring.send_replace(Some(rung("a")));
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::AlarmRinging(Some(rung("a")))]);
    let other = Ringing {
        sound: RingSound::BuiltIn,
        ..rung("a")
    };
    ring.send_replace(Some(other.clone()));
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::AlarmRinging(Some(other))]);
    ring.send_replace(None);
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::AlarmRinging(None)]);
    drop(ring);
    task.await.unwrap();
}

/// The other way round, the list would show alarms on for the time of one paint.
#[tokio::test(start_paused = true)]
async fn the_player_switch_reaches_the_screen_before_the_list_it_masks() {
    let (bridge, _) = counting();
    let (list, alarms) = watch::channel(Vec::new());
    let (switch, alarms_on) = watch::channel(false);
    let (_ring, ringing) = watch::channel(None);
    let (_snoozes, snooze) = watch::channel(Duration::from_secs(60));
    let (_volumes, default) = watch::channel(None);
    let task = tokio::spawn(alarm_screen(
        alarms,
        alarms_on,
        ringing,
        snooze,
        default,
        bridge.clone(),
    ));
    tokio::task::yield_now().await;
    let first = bridge.take();
    assert_eq!(
        first[..2],
        [UiUpdate::AlarmsOn(false), UiUpdate::Alarms(Vec::new())]
    );
    // An order left to chance would come out right half of the time.
    for _ in 0..32 {
        switch.send_replace(true);
        list.send_replace(Vec::new());
        tokio::task::yield_now().await;
        assert_eq!(
            bridge.take(),
            [UiUpdate::AlarmsOn(true), UiUpdate::Alarms(Vec::new())]
        );
    }
    // Off and on again before the screen looked: a switch moved by a tap is put right by it.
    switch.send_replace(false);
    switch.send_replace(true);
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::AlarmsOn(true)]);
    drop(switch);
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_default_alarm_volume_reaches_the_screen() {
    let (bridge, _) = counting();
    let (_list, alarms) = watch::channel(Vec::new());
    let (_ring, ringing) = watch::channel(None);
    let (_snoozes, snooze) = watch::channel(Duration::from_secs(60));
    let (volumes, default) = watch::channel(None);
    let (_switch, alarms_on) = watch::channel(true);
    let task = tokio::spawn(alarm_screen(
        alarms,
        alarms_on,
        ringing,
        snooze,
        default,
        bridge.clone(),
    ));
    tokio::task::yield_now().await;
    assert!(bridge.take().contains(&UiUpdate::AlarmDefaultVolume(None)));
    volumes.send_replace(Some(35));
    tokio::task::yield_now().await;
    assert_eq!(bridge.take(), [UiUpdate::AlarmDefaultVolume(Some(35))]);
    drop(volumes);
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_snooze_length_reaches_the_screen_in_minutes_rounded_up() {
    let (bridge, _) = counting();
    let (_list, alarms) = watch::channel(Vec::new());
    let (_ring, ringing) = watch::channel(None);
    let (snoozes, snooze) = watch::channel(Duration::from_secs(10));
    let (_volumes, default) = watch::channel(None);
    let (_switch, alarms_on) = watch::channel(true);
    let task = tokio::spawn(alarm_screen(
        alarms,
        alarms_on,
        ringing,
        snooze,
        default,
        bridge.clone(),
    ));
    let mut shown = Vec::new();
    for secs in [10, 60, 61, 540] {
        snoozes.send_replace(Duration::from_secs(secs));
        tokio::task::yield_now().await;
        shown.extend(bridge.take().into_iter().filter_map(|u| match u {
            UiUpdate::SnoozeMinutes(m) => Some(m),
            _ => None,
        }));
    }
    assert_eq!(shown, [1, 1, 2, 9]);
    drop(snoozes);
    task.await.unwrap();
}

#[test]
fn only_an_alarm_change_that_reached_lms_reads_the_alarms_again() {
    let answer = |lane, result| {
        UiUpdate::Answer(LmsAnswer {
            ticket: Ticket { lane, seq: 1 },
            result,
        })
    };
    assert!(alarms_changed(&answer(Lane::Alarms, Ok(LmsReply::Done))));
    assert!(alarms_changed(&answer(
        Lane::AlarmDefault,
        Ok(LmsReply::Done)
    )));
    assert!(alarms_changed(&answer(
        Lane::Alarms,
        Ok(LmsReply::AlarmId("a".into()))
    )));
    assert!(!alarms_changed(&answer(
        Lane::Alarms,
        Ok(LmsReply::Alarms(Vec::new(), Vec::new()))
    )));
    assert!(!alarms_changed(&answer(
        Lane::Alarms,
        Err(LmsFailure::NotConnected)
    )));
    assert!(alarms_changed(&answer(
        Lane::Alarms,
        Err(LmsFailure::Failed("refused".into()))
    )));
    assert!(alarms_changed(&answer(
        Lane::Alarms,
        Err(LmsFailure::AlarmLeft {
            copy: "b".into(),
            why: "timeout".into(),
        })
    )));
    assert!(alarms_changed(&answer(
        Lane::Alarms,
        Err(LmsFailure::AlarmsLeftOff("timeout".into()))
    )));
    assert!(!alarms_changed(&answer(
        Lane::Transport,
        Ok(LmsReply::Done)
    )));
    assert!(!alarms_changed(&UiUpdate::AlarmRinging(Some(rung("a")))));
}

#[tokio::test(start_paused = true)]
async fn an_accepted_alarm_change_wakes_the_alarm_sync_and_still_reaches_the_screen() {
    let (bridge, _) = counting();
    let (tell, news) = crate::alarm::server_news();
    let resync = news.tell.resync;
    let post = post_with_resync(bridge.clone(), tell, watch::channel(LmsVolume::default()).0);
    post(UiUpdate::AlarmRinging(Some(rung("a"))));
    let woken = tokio::time::timeout(Duration::from_millis(50), resync.notified()).await;
    assert!(woken.is_err());
    let done = UiUpdate::Answer(LmsAnswer {
        ticket: Ticket {
            lane: Lane::Alarms,
            seq: 2,
        },
        result: Ok(LmsReply::Done),
    });
    post(done.clone());
    tokio::time::timeout(Duration::from_secs(1), resync.notified())
        .await
        .expect("the alarm sync is woken");
    assert_eq!(
        bridge.take(),
        vec![UiUpdate::AlarmRinging(Some(rung("a"))), done]
    );
}
