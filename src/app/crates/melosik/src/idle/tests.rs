use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use melosik_core::RingSound;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use super::*;
use crate::power::{PowerOrder, Standby};

const S: fn(u64) -> Duration = Duration::from_secs;

struct Bed {
    standby: watch::Sender<bool>,
    music: watch::Sender<bool>,
    ringing: watch::Sender<Option<Ringing>>,
    snoozed: watch::Sender<Option<SnoozeEnd>>,
    delay: watch::Sender<IdleDelay>,
    activity: Arc<Activity>,
    streams: Arc<AtomicBool>,
    power: mpsc::Sender<PowerPress>,
    presses: mpsc::Receiver<PowerPress>,
    start: Instant,
    task: JoinSet<()>,
}

impl Bed {
    /// On, silent, and set to turn itself off after five minutes.
    fn new() -> Self {
        Self::with_queue(1)
    }

    fn with_queue(places: usize) -> Self {
        let (power, presses) = mpsc::channel(places);
        let mut bed = Self {
            standby: watch::Sender::new(false),
            music: watch::Sender::new(false),
            ringing: watch::Sender::new(None),
            snoozed: watch::Sender::new(None),
            delay: watch::Sender::new(IdleDelay::default()),
            activity: Arc::default(),
            streams: Arc::default(),
            power: power.clone(),
            presses,
            start: Instant::now(),
            task: JoinSet::new(),
        };
        let followed = Followed {
            standby: bed.standby.subscribe(),
            music: bed.music.subscribe(),
            ringing: bed.ringing.subscribe(),
            snoozed: bed.snoozed.subscribe(),
            delay: bed.delay.subscribe(),
            activity: bed.activity.clone(),
            power,
        };
        let streams = bed.streams.clone();
        bed.task.spawn(run(followed, move || streams.load(Relaxed)));
        bed
    }

    async fn at(&self, second: u64) {
        sleep_until(self.start + S(second)).await;
    }

    /// The second of the next press, in the two hours that follow.
    async fn turned_off(&mut self) -> Option<u64> {
        let press = timeout(S(7200), self.presses.recv()).await.ok()?;
        assert_eq!(press, Some(PowerPress::Idle));
        Some(self.start.elapsed().as_secs())
    }

    /// The power off is asked, and its queue is read only after `then`.
    async fn read_after(then: impl FnOnce(&Self)) -> Standby {
        let bed = Self::with_queue(2);
        bed.at(301).await;
        then(&bed);
        sleep(S(1)).await;
        let shown = watch::Sender::new(false);
        let mut standby = Standby::new(bed.presses, shown).with_activity(bed.activity);
        standby.power.playing(false);
        while timeout(S(1), standby.changed()).await.is_ok() {}
        standby
    }

    fn ring(&self, on: bool) {
        self.ringing.send_replace(on.then(|| Ringing {
            id: "a1".into(),
            sound: RingSound::Server,
        }));
    }

    fn snooze(&self, on: bool) {
        let end = SnoozeEnd { hour: 7, minute: 9 };
        self.snoozed.send_replace(on.then_some(end));
    }
}

#[tokio::test(start_paused = true)]
async fn a_player_nobody_uses_turns_itself_off() {
    let mut bed = Bed::new();
    assert_eq!(bed.turned_off().await, Some(300));
    bed.standby.send_replace(true);
    assert_eq!(bed.turned_off().await, None, "it is off");
    let on = bed.start.elapsed().as_secs();
    bed.standby.send_replace(false);
    assert_eq!(bed.turned_off().await, Some(on + 300), "on by anyone");
}

#[tokio::test(start_paused = true)]
async fn a_touch_a_notch_or_a_button_starts_the_count_again() {
    let mut bed = Bed::new();
    bed.at(200).await;
    assert!(!bed.activity.touched());
    bed.at(400).await;
    bed.activity.button(false);
    bed.at(600).await;
    bed.activity.button(true);
    assert_eq!(bed.turned_off().await, Some(900));
}

#[tokio::test(start_paused = true)]
async fn music_holds_the_count_and_its_end_starts_it_again() {
    let mut bed = Bed::new();
    bed.at(299).await;
    bed.music.send_replace(true);
    bed.at(4000).await;
    bed.activity.touched();
    bed.at(5000).await;
    assert!(bed.presses.try_recv().is_err(), "longer than the delay");
    bed.music.send_replace(false);
    assert_eq!(bed.turned_off().await, Some(5300));
}

#[tokio::test(start_paused = true)]
async fn music_left_in_the_buffer_with_lms_away_is_music() {
    let mut bed = Bed::new();
    bed.music.send_replace(true);
    bed.streams.store(true, Relaxed);
    bed.at(100).await;
    bed.music.send_replace(false);
    bed.at(1000).await;
    assert!(bed.presses.try_recv().is_err());
    bed.streams.store(false, Relaxed);
    let off = bed.turned_off().await.unwrap();
    assert!((1300..=1305).contains(&off), "{off}");
}

#[tokio::test(start_paused = true)]
async fn music_that_starts_here_just_before_the_end_is_not_cut() {
    let mut bed = Bed::new();
    bed.at(299).await;
    bed.streams.store(true, Relaxed);
    assert_eq!(bed.turned_off().await, None);
}

#[tokio::test(start_paused = true)]
async fn an_alarm_holds_the_count_until_it_is_over_snoozes_included() {
    let mut bed = Bed::new();
    bed.at(250).await;
    bed.ring(true);
    bed.at(1000).await;
    bed.snooze(true);
    bed.ring(false);
    bed.at(2000).await;
    bed.ring(true);
    bed.snooze(false);
    bed.at(3000).await;
    assert!(bed.presses.try_recv().is_err());
    bed.ring(false);
    assert_eq!(bed.turned_off().await, Some(3300));
}

#[tokio::test(start_paused = true)]
async fn a_delay_chosen_applies_to_the_count_in_progress() {
    let mut bed = Bed::new();
    bed.delay.send_replace(IdleDelay::HalfHour);
    bed.at(1000).await;
    // The finger that chooses, then the setting.
    bed.activity.touched();
    bed.delay.send_replace(IdleDelay::OneMinute);
    assert_eq!(bed.turned_off().await, Some(1060));
    bed.at(1090).await;
    bed.delay.send_replace(IdleDelay::FiveMinutes);
    assert_eq!(bed.turned_off().await, Some(1360), "not from the change");
}

#[tokio::test(start_paused = true)]
async fn never_is_never_until_another_delay_is_chosen() {
    let mut bed = Bed::new();
    bed.delay.send_replace(IdleDelay::Never);
    assert_eq!(bed.turned_off().await, None);
    let chosen = bed.start.elapsed().as_secs();
    bed.activity.touched();
    bed.delay.send_replace(IdleDelay::OneMinute);
    assert_eq!(bed.turned_off().await, Some(chosen + 60));
}

#[tokio::test(start_paused = true)]
async fn someone_who_comes_before_the_power_off_is_read_finds_the_player_on() {
    let mut unused = Bed::read_after(|_| ()).await;
    assert_eq!(unused.to_send(), Some(PowerOrder::Off));
    let mut touched = Bed::read_after(|bed| {
        bed.activity.touched();
    })
    .await;
    assert!(touched.power.is_on());
    assert_eq!(touched.to_send(), None);
    let mut pressed = Bed::read_after(|bed| {
        bed.activity.button(false);
        bed.power.try_send(PowerPress::Toggle).unwrap();
    })
    .await;
    assert!(!pressed.power.is_on(), "the button turns it off, not on");
    assert_eq!(pressed.to_send(), Some(PowerOrder::Off));
}

#[tokio::test(start_paused = true)]
async fn after_a_touch_that_kept_it_on_the_player_goes_off_a_delay_later() {
    let bed = Bed::with_queue(2);
    let shown = watch::Sender::new(false);
    bed.at(301).await;
    bed.activity.touched();
    let mut standby = Standby::new(bed.presses, shown).with_activity(bed.activity);
    standby.changed().await;
    assert!(standby.power.is_on());
    standby.changed().await;
    assert!(!standby.power.is_on());
    assert_eq!(bed.start.elapsed().as_secs(), 601);
}

#[tokio::test(start_paused = true)]
async fn without_a_screen_nothing_is_counted() {
    let mut bed = Bed::new();
    bed.at(100).await;
    bed.activity.no_screen();
    assert_eq!(bed.turned_off().await, None);
}

#[tokio::test(start_paused = true)]
async fn a_press_that_changes_nothing_is_said_again_a_delay_later_only() {
    let mut bed = Bed::new();
    bed.at(650).await;
    assert_eq!(bed.presses.try_recv().unwrap(), PowerPress::Idle);
    assert!(bed.presses.try_recv().is_err(), "the queue was full");
    bed.presses.close();
    // Without anybody to hear it, it neither stops nor spins.
    sleep(S(1000)).await;
}
