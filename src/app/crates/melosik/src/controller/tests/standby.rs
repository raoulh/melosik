//! The power of the player: what LMS tells, what the standby button asks.

use super::*;
use crate::power::{POWER_HOLD, PowerPress, Standby};

struct Bed {
    lms: Lms,
    posted: Posted,
    press: mpsc::Sender<PowerPress>,
    commands: mpsc::Sender<ToLms>,
    standby: watch::Receiver<bool>,
    state: watch::Sender<LmsState>,
}

impl Bed {
    async fn told(&self, power: Option<bool>) {
        let now = NowPlaying {
            power,
            ..playing("Old", None)
        };
        self.state.send_replace(connected(Some(now)));
        settle().await;
    }

    async fn gone(&self) {
        self.state.send_replace(LmsState::default());
        settle().await;
    }

    async fn back(&self) {
        self.state.send_replace(connected(None));
        settle().await;
    }

    async fn press(&self, press: PowerPress) {
        self.press.send(press).await.unwrap();
        settle().await;
    }

    async fn ask(&self, action: LmsAction) {
        self.commands.send(ask(1, action)).await.unwrap();
        settle().await;
    }

    fn in_standby(&self) -> bool {
        *self.standby.borrow()
    }

    fn powers(&self) -> Vec<String> {
        let sent = self.lms.commands("power");
        sent.into_iter().map(|c| c[1..].join(" ")).collect()
    }

    /// Everything sent but the readings.
    fn sent(&self) -> Vec<String> {
        let sent = self.lms.sent.borrow();
        let commands = sent.iter().filter(|c| c[0] != "status");
        commands.map(|c| c.join(" ")).collect()
    }

    /// The power the next readings of the status give.
    fn holds(&self, on: bool) {
        self.lms.status.borrow_mut()["power"] = u8::from(on).into();
    }
}

/// Joined to an LMS whose player is on or off.
async fn joined(on: bool, then: impl AsyncFnOnce(&Bed)) {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (press, presses) = mpsc::channel(4);
    let (shown, standby) = watch::channel(false);
    screen.standby = Standby::new(presses, shown);
    let (state, rx) = watch::channel(LmsState::default());
    let bed = Bed {
        lms: Lms::at(50),
        posted,
        press,
        commands,
        standby,
        state,
    };
    bed.holds(on);
    let rpc = Client::new(bed.lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, rx, &mut screen).await;
            });
            bed.back().await;
            then(&bed).await;
            drop(bed);
            task.await.unwrap();
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn the_power_of_lms_is_the_standby() {
    joined(false, async |b| {
        assert!(b.in_standby(), "off as soon as it is read");
        b.told(Some(true)).await;
        assert!(!b.in_standby());
        b.told(Some(false)).await;
        assert!(b.in_standby());
        b.told(None).await;
        assert!(b.in_standby(), "a status without the power tells nothing");
        assert!(b.sent().is_empty());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_button_shows_the_standby_at_once_and_lms_gets_the_power() {
    joined(true, async |b| {
        b.lms.hold("power");
        b.press(PowerPress::Toggle).await;
        assert!(b.in_standby(), "before the answer");
        // A status computed before the press.
        b.told(Some(true)).await;
        assert!(b.in_standby());
        b.press(PowerPress::Toggle).await;
        b.press(PowerPress::Toggle).await;
        assert_eq!(b.powers(), ["0"], "one command in flight");
        b.lms.release();
        settle().await;
        assert_eq!(b.powers(), ["0", "0"]);
        b.told(Some(false)).await;
        b.press(PowerPress::On(true)).await;
        assert!(!b.in_standby());
        assert_eq!(b.powers(), ["0", "0", "1"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_power_lms_already_had_is_read_again() {
    joined(true, async |b| {
        b.press(PowerPress::On(true)).await;
        let reads = b.lms.commands("status").len();
        b.holds(false);
        tokio::time::sleep(POWER_HOLD).await;
        settle().await;
        assert_eq!(b.lms.commands("status").len(), reads + 1);
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_power_lms_refuses_gives_back_the_one_it_holds() {
    joined(true, async |b| {
        b.lms.refuse(Some("power"));
        b.press(PowerPress::Toggle).await;
        assert_eq!(b.powers(), ["0"], "not sent again");
        assert!(!b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn without_lms_the_button_works_and_its_power_is_told_at_the_return() {
    joined(true, async |b| {
        b.gone().await;
        b.press(PowerPress::Toggle).await;
        assert!(b.in_standby());
        assert!(b.powers().is_empty());
        b.back().await;
        assert_eq!(b.powers(), ["0"]);
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn without_a_press_the_power_of_lms_wins_at_its_return() {
    for on in [true, false] {
        joined(on, async |b| {
            b.gone().await;
            assert_eq!(b.in_standby(), !on, "kept meanwhile");
            b.holds(!on);
            b.back().await;
            assert_eq!(b.in_standby(), on);
            assert!(b.powers().is_empty());
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_press_lost_with_the_connection_is_sent_at_the_return() {
    joined(true, async |b| {
        b.lms.hold("power");
        b.press(PowerPress::Toggle).await;
        b.gone().await;
        b.lms.release();
        b.back().await;
        assert_eq!(b.powers(), ["0", "0"]);
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn what_starts_the_music_turns_the_power_on_first() {
    let index = || LmsAction::QueuePlay(2);
    let wakes = [
        (LmsAction::Play, true),
        (LmsAction::Previous, true),
        (LmsAction::Seek(Duration::from_secs(9)), true),
        // LMS turns the power on by itself for these.
        (LmsAction::Next, false),
        (index(), false),
        (LmsAction::Pause, false),
        (LmsAction::SetVolume(20), false),
    ];
    for (action, wakes) in wakes {
        joined(false, async |b| {
            b.ask(action.clone()).await;
            let sent = b.sent();
            assert_eq!(b.powers().len(), usize::from(wakes), "{action:?}");
            assert_eq!(sent.len(), 1 + usize::from(wakes), "{action:?}");
            assert_eq!(sent[0] == "power 1 1", wakes, "{action:?}");
        })
        .await;
        joined(true, async |b| {
            b.ask(action.clone()).await;
            assert!(b.powers().is_empty(), "{action:?} with the power on");
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_power_refused_to_the_music_is_its_failure() {
    joined(false, async |b| {
        b.lms.refuse(Some("power"));
        b.ask(LmsAction::Play).await;
        assert_eq!(b.sent(), ["power 1 1"], "nothing plays in standby");
        let answers = answers(&b.posted);
        assert!(matches!(answers.as_slice(), [(1, Err(_))]), "{answers:?}");
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_button_works_with_no_server_to_join() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, _posted, _inputs) = commanded(dir.path(), Shown::default());
    let (press, presses) = mpsc::channel(1);
    let (shown, standby) = watch::channel(false);
    screen.standby = Standby::new(presses, shown);
    let (_joined_tx, joined) = watch::channel(None);
    let connect = |_: &Server| -> (Lms, Lms) { panic!("nothing to join") };
    let follower = follow(automatic(), joined, 9000, connect, MAC, screen);
    let driver = async {
        for expected in [true, false] {
            press.send(PowerPress::Toggle).await.unwrap();
            settle().await;
            assert_eq!(*standby.borrow(), expected);
        }
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
}
