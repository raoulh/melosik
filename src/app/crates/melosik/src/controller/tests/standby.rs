//! The power of the player: what LMS tells, what the standby button asks.

use melosik_core::alarm::SnoozeEnd;
use melosik_core::ui::{RingSound, Ringing};

use super::*;
use crate::power::{POWER_HOLD, PowerPress, Standby};

struct Bed {
    lms: Lms,
    posted: Posted,
    press: mpsc::Sender<PowerPress>,
    commands: mpsc::Sender<ToLms>,
    standby: watch::Receiver<bool>,
    state: watch::Sender<LmsState>,
    ringing: watch::Sender<Option<Ringing>>,
    snoozed: watch::Sender<Option<SnoozeEnd>>,
    news: RefCell<crate::alarm::ServerNews>,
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

    async fn rings(&self, on: bool) {
        self.ringing.send_replace(on.then(|| Ringing {
            id: "a".into(),
            sound: RingSound::Server,
        }));
        settle().await;
    }

    async fn snoozes(&self, on: bool) {
        self.snoozed.send_replace(on.then_some(SnoozeEnd { hour: 7, minute: 9 }));
        settle().await;
    }

    /// What the local alarm was told since the last call.
    fn heard(&self) -> Vec<AlarmInput> {
        let inputs = &mut self.news.borrow_mut().inputs;
        std::iter::from_fn(|| inputs.try_recv().ok().map(|n| n.input)).collect()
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
    let (ringing, rings) = watch::channel(None);
    let (snoozed, snoozes) = watch::channel(None);
    screen.standby = Standby::new(presses, shown).with_alarm(rings, snoozes);
    let (tell, news) = crate::alarm::server_news();
    screen.alarm = tell;
    let (state, rx) = watch::channel(LmsState::default());
    let bed = Bed {
        lms: Lms::at(50),
        posted,
        press,
        commands,
        standby,
        state,
        ringing,
        snoozed,
        news: RefCell::new(news),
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
async fn a_power_on_kept_for_lms_resumes_no_music() {
    joined(false, async |b| {
        b.gone().await;
        b.press(PowerPress::Toggle).await;
        assert!(!b.in_standby());
        b.heard();
        b.back().await;
        assert_eq!(b.powers(), ["1 1"]);
        let heard = b.heard();
        assert!(!heard.contains(&AlarmInput::Asked), "{heard:?}");
        b.press(PowerPress::On(true)).await;
        assert_eq!(b.powers(), ["1 1", "1"], "pressed with LMS there");
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_power_off_kept_for_lms_leaves_after_the_alarm() {
    joined(true, async |b| {
        b.gone().await;
        b.press(PowerPress::Toggle).await;
        b.rings(true).await;
        b.back().await;
        assert!(b.powers().is_empty(), "it would stop the ring");
        assert!(b.in_standby());
        b.snoozes(true).await;
        b.rings(false).await;
        assert!(b.powers().is_empty(), "it would cancel the snooze");
        b.snoozes(false).await;
        assert_eq!(b.powers(), ["0"]);
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_power_off_pressed_with_lms_there_does_not_wait_for_the_alarm() {
    joined(true, async |b| {
        b.snoozes(true).await;
        b.press(PowerPress::Toggle).await;
        assert_eq!(b.powers(), ["0"]);
    })
    .await;
}

/// An entry of a menu that plays.
fn play_a_list() -> LmsAction {
    LmsAction::Menu {
        command: MenuCommand {
            cmd: vec!["playlistcontrol".into()],
            params: vec![("cmd".into(), "load".into())],
            paged: false,
            next_window: None,
        },
        input: None,
        start: 0,
        count: 0,
    }
}

#[tokio::test(start_paused = true)]
async fn a_power_off_over_a_music_command_is_said_again_after_it() {
    for (action, verb) in [
        (LmsAction::Play, "play"),
        (LmsAction::Next, "playlist"),
        (LmsAction::QueuePlay(2), "playlist"),
        (play_a_list(), "playlistcontrol"),
    ] {
        for refused in [None, Some(verb)] {
            joined(true, async |b| {
                b.lms.hold(verb);
                b.lms.refuse(refused);
                b.ask(action.clone()).await;
                b.press(PowerPress::Toggle).await;
                assert_eq!(b.powers(), ["0"], "{action:?}: at once");
                b.told(Some(true)).await;
                b.lms.release();
                settle().await;
                assert_eq!(b.powers(), ["0", "0"], "{action:?}");
                b.told(Some(true)).await;
                assert!(b.in_standby(), "{action:?}: a status from before");
            })
            .await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_power_off_over_another_command_is_said_once() {
    joined(true, async |b| {
        b.lms.hold("pause");
        b.ask(LmsAction::Pause).await;
        b.press(PowerPress::Toggle).await;
        b.lms.release();
        settle().await;
        assert_eq!(b.powers(), ["0"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_power_off_over_a_music_command_cut_with_the_connection_is_kept() {
    joined(true, async |b| {
        b.lms.hold("play");
        b.ask(LmsAction::Play).await;
        b.press(PowerPress::Toggle).await;
        b.gone().await;
        b.lms.release();
        settle().await;
        assert_eq!(b.powers(), ["0"]);
        b.back().await;
        assert_eq!(b.powers(), ["0", "0"]);
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_press_just_after_play_in_standby_turns_the_power_off() {
    joined(false, async |b| {
        b.lms.hold("play");
        b.ask(LmsAction::Play).await;
        assert!(!b.in_standby(), "on as soon as LMS took it");
        b.told(Some(false)).await;
        assert!(!b.in_standby(), "a status from before");
        b.press(PowerPress::Toggle).await;
        assert!(b.in_standby());
        assert_eq!(b.powers(), ["1 1", "0"]);
        b.lms.release();
        settle().await;
        assert_eq!(b.powers(), ["1 1", "0", "0"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_power_off_pressed_while_the_power_goes_on_for_play_wins() {
    joined(false, async |b| {
        b.lms.hold("power");
        b.ask(LmsAction::Play).await;
        assert!(b.in_standby());
        b.press(PowerPress::On(false)).await;
        b.lms.release();
        settle().await;
        assert_eq!(b.powers(), ["1 1", "0", "0"]);
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_power_lms_turns_on_by_itself_is_read_at_once() {
    let actions = [
        LmsAction::Next,
        LmsAction::Previous,
        LmsAction::QueuePlay(2),
        play_a_list(),
    ];
    for action in actions {
        for on in [false, true] {
            joined(on, async |b| {
                let reads = b.lms.commands("status").len();
                b.holds(true);
                b.ask(action.clone()).await;
                let read = b.lms.commands("status").len() - reads;
                assert_eq!(read, usize::from(!on), "{action:?}");
                assert!(!b.in_standby(), "{action:?}");
                b.press(PowerPress::Toggle).await;
                assert_eq!(b.powers(), ["0"], "{action:?}");
            })
            .await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_alarm_hears_of_a_power_command_again_at_its_answer() {
    let asked = |b: &Bed| {
        let heard = b.heard();
        heard.iter().filter(|i| **i == AlarmInput::PowerAsked).count()
    };
    for (on, play) in [(true, false), (false, true)] {
        joined(on, async |b| {
            b.lms.hold("power");
            if play {
                b.ask(LmsAction::Play).await;
            } else {
                b.press(PowerPress::Toggle).await;
            }
            assert_eq!(asked(b), 1);
            b.lms.release();
            settle().await;
            assert_eq!(asked(b), 1);
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn only_play_turns_the_power_on_first() {
    let index = || LmsAction::QueuePlay(2);
    let wakes = [
        (LmsAction::Play, true),
        // LMS turns the power on by itself for these.
        (LmsAction::Previous, false),
        (LmsAction::Next, false),
        (index(), false),
        (LmsAction::Seek(Duration::from_secs(9)), false),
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
