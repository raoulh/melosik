//! The power of the player: what LMS tells, what the standby button asks.

use std::sync::Mutex;
use std::time::SystemTime;

use futures_util::stream;
use jiff::civil::date;
use jiff::tz::TimeZone;
use melosik_alarm::{AlarmConfig, Saved, Scheduler};
use melosik_core::alarm::SnoozeEnd;
use melosik_core::ui::{AmbientView, RingSound, Ringing};
use melosik_core::{ButtonId, HalEvent, IdleDelay, ServerAlarm, ServerAlarmState};
use melosik_hal::{EventStream, InputSource};
use melosik_testkit::fake::FakeBacklight;
use tokio::task::JoinSet;

use super::*;
use crate::night::Activity;
use crate::power::{POWER_HOLD, PowerPress, Standby};

pub(super) struct Bed {
    pub(super) lms: Lms,
    pub(super) posted: Posted,
    pub(super) press: mpsc::Sender<PowerPress>,
    pub(super) commands: mpsc::Sender<ToLms>,
    pub(super) standby: watch::Receiver<bool>,
    pub(super) state: watch::Sender<LmsState>,
    pub(super) ringing: watch::Sender<Option<Ringing>>,
    pub(super) snoozed: watch::Sender<Option<SnoozeEnd>>,
    pub(super) news: RefCell<crate::alarm::ServerNews>,
}

impl Bed {
    pub(super) async fn told(&self, power: Option<bool>) {
        let now = NowPlaying {
            power,
            ..playing("Old", None)
        };
        self.state.send_replace(connected(Some(now)));
        settle().await;
    }

    pub(super) async fn gone(&self) {
        self.state.send_replace(LmsState::default());
        settle().await;
    }

    pub(super) async fn back(&self) {
        self.state.send_replace(connected(None));
        settle().await;
    }

    pub(super) async fn press(&self, press: PowerPress) {
        self.press.send(press).await.unwrap();
        settle().await;
    }

    pub(super) async fn ask(&self, action: LmsAction) {
        self.commands.send(ask(1, action)).await.unwrap();
        settle().await;
    }

    pub(super) async fn rings(&self, on: bool) {
        self.ringing.send_replace(on.then(|| Ringing {
            id: "a".into(),
            sound: RingSound::Server,
        }));
        settle().await;
    }

    pub(super) async fn snoozes(&self, on: bool) {
        self.snoozed
            .send_replace(on.then_some(SnoozeEnd { hour: 7, minute: 9 }));
        settle().await;
    }

    /// What the local alarm was told since the last call.
    pub(super) fn heard(&self) -> Vec<AlarmInput> {
        let inputs = &mut self.news.borrow_mut().inputs;
        std::iter::from_fn(|| inputs.try_recv().ok().map(|n| n.input)).collect()
    }

    pub(super) fn in_standby(&self) -> bool {
        *self.standby.borrow()
    }

    pub(super) fn powers(&self) -> Vec<String> {
        let sent = self.lms.commands("power");
        sent.into_iter().map(|c| c[1..].join(" ")).collect()
    }

    /// Everything sent but the readings.
    pub(super) fn sent(&self) -> Vec<String> {
        let sent = self.lms.sent.borrow();
        let commands = sent.iter().filter(|c| c[0] != "status");
        commands.map(|c| c.join(" ")).collect()
    }

    /// The power the next readings of the status give.
    pub(super) fn holds(&self, on: bool) {
        self.lms.status.borrow_mut()["power"] = u8::from(on).into();
    }
}

/// Joined to an LMS whose player is on or off.
pub(super) async fn joined(on: bool, then: impl AsyncFnOnce(&Bed)) {
    let (press, presses) = mpsc::channel(4);
    let (shown, standby) = watch::channel(false);
    let wire = |rings, snoozes| {
        let power = Standby::new(presses, shown).with_alarm(rings, snoozes);
        (power, press)
    };
    joined_by(on, standby, wire, then).await;
}

type Wire = (Standby, mpsc::Sender<PowerPress>);

async fn joined_by(
    on: bool,
    standby: watch::Receiver<bool>,
    wire: impl FnOnce(watch::Receiver<Option<Ringing>>, watch::Receiver<Option<SnoozeEnd>>) -> Wire,
    then: impl AsyncFnOnce(&Bed),
) {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (ringing, rings) = watch::channel(None);
    let (snoozed, snoozes) = watch::channel(None);
    let press;
    (screen.standby, press) = wire(rings, snoozes);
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

#[tokio::test(start_paused = true)]
async fn the_second_power_off_waits_for_the_end_of_the_ring() {
    joined(true, async |b| {
        b.lms.hold("playlist");
        b.ask(LmsAction::Next).await;
        b.press(PowerPress::Toggle).await;
        assert_eq!(b.powers(), ["0"]);
        b.rings(true).await;
        b.lms.release();
        settle().await;
        assert_eq!(b.powers(), ["0"], "it would stop the ring");
        assert!(b.in_standby());
        b.rings(false).await;
        assert_eq!(b.powers(), ["0", "0"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_power_off_behind_another_power_waits_for_the_end_of_the_ring() {
    joined(true, async |b| {
        b.lms.hold("power");
        b.press(PowerPress::On(true)).await;
        b.press(PowerPress::On(false)).await;
        b.rings(true).await;
        b.lms.release();
        settle().await;
        assert_eq!(b.powers(), ["1"], "it would stop the ring");
        b.rings(false).await;
        assert_eq!(b.powers(), ["1", "0"]);
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_power_on_kept_for_lms_leaves_after_the_ring() {
    joined(false, async |b| {
        b.gone().await;
        b.press(PowerPress::Toggle).await;
        b.rings(true).await;
        b.back().await;
        assert!(b.powers().is_empty(), "it would stop the ring");
        b.rings(false).await;
        assert_eq!(b.powers(), ["1 1"]);
        assert!(!b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_snooze_lets_go_all_that_waited_but_a_kept_power_off() {
    for (on, kept, sent) in [
        (false, false, Some("0")),
        (false, true, None),
        (true, false, Some("1")),
        (true, true, Some("1 1")),
    ] {
        joined(!on, async |b| {
            if kept {
                b.gone().await;
            }
            b.rings(true).await;
            b.press(PowerPress::On(on)).await;
            if kept {
                b.back().await;
            }
            assert!(b.powers().is_empty(), "on {on}, kept {kept}");
            b.snoozes(true).await;
            assert!(b.powers().is_empty(), "on {on}, kept {kept}: still rings");
            b.rings(false).await;
            assert_eq!(b.powers(), Vec::from_iter(sent), "on {on}, kept {kept}");
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_last_press_before_the_end_of_the_ring_is_the_only_one_sent() {
    for (on, sent) in [(true, "1"), (false, "0")] {
        joined(on, async |b| {
            b.gone().await;
            b.press(PowerPress::On(!on)).await;
            b.rings(true).await;
            b.back().await;
            b.press(PowerPress::On(on)).await;
            assert!(b.powers().is_empty(), "it would stop the ring");
            b.rings(false).await;
            assert_eq!(b.powers(), [sent]);
            assert_eq!(b.in_standby(), !on);
        })
        .await;
    }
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
        heard
            .iter()
            .filter(|i| **i == AlarmInput::PowerAsked)
            .count()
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

/// The 7:00 alarm rings here and on the server, a second after the power off of the idle count left.
#[tokio::test(start_paused = true)]
async fn an_alarm_that_starts_as_the_player_turns_itself_off_goes_on_ringing() {
    let due = date(2026, 12, 16).at(7, 0, 0, 0);
    let due = SystemTime::from(due.to_zoned(TimeZone::UTC).unwrap());
    let after = |s| due + Duration::from_secs(s);
    let server = |state| {
        AlarmInput::ServerAlarm(Some(ServerAlarm {
            state: Some(state),
            ..ServerAlarm::default()
        }))
    };
    for answered_late in [false, true] {
        let alarm = LocalAlarm {
            id: "a".into(),
            time_s: 7 * 3600,
            days: (0..7).collect(),
            enabled: true,
            repeat: true,
            volume: None,
            url: None,
            station: None,
            shuffle: None,
        };
        let saved = Saved {
            alarms: vec![alarm],
            ..Saved::default()
        };
        let cfg = AlarmConfig {
            fallback_delay: Duration::from_secs(30),
            catch_up_max: Duration::from_secs(600),
            snooze: Duration::from_secs(540),
            ring_max: Duration::from_secs(3600),
            volume: 50,
        };
        let mut alarm = Scheduler::new(saved, cfg, TimeZone::UTC);
        let before = due - Duration::from_secs(60);
        alarm.on_input(AlarmInput::Server { connected: true }, before);
        alarm.on_input(AlarmInput::Boot, before);
        joined(true, async |b| {
            b.told(Some(true)).await;
            b.heard();
            if answered_late {
                b.lms.hold("power");
            }
            b.press(PowerPress::Idle).await;
            assert_eq!(b.powers(), ["0"]);
            let asked = b.heard();
            assert!(asked.contains(&AlarmInput::PowerAsked), "{asked:?}");
            for input in asked {
                alarm.on_input(input, due - Duration::from_secs(1));
            }
            alarm.on_input(AlarmInput::Tick, due);
            alarm.on_input(server(ServerAlarmState::Ringing), due);
            assert!(alarm.is_ringing());
            b.rings(true).await;

            b.holds(false);
            b.lms.release();
            b.told(Some(false)).await;
            for input in b.heard() {
                alarm.on_input(input, after(1));
            }
            alarm.on_input(server(ServerAlarmState::Idle), after(2));
            alarm.on_input(AlarmInput::Tick, after(2));
            assert!(alarm.is_ringing(), "answered late: {answered_late}");
            assert_eq!(b.powers(), ["0"]);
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
async fn the_durations_of_a_list_leave_the_standby_alone() {
    joined(false, async |b| {
        b.heard();
        b.commands.send(durations(1)).await.unwrap();
        settle().await;
        assert_eq!(answered(&b.posted), [(Lane::Durations, 1, true)]);
        assert!(b.powers().is_empty());
        assert!(b.in_standby());
        assert_eq!(b.heard(), [], "no music asked");
    })
    .await;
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

#[tokio::test(start_paused = true)]
async fn a_burst_of_touches_turns_the_player_on_once_and_without_music() {
    joined(false, async |b| {
        b.lms.hold("power");
        for _ in 0..3 {
            b.press(PowerPress::Wake).await;
            assert!(!b.in_standby(), "before the answer");
        }
        // Read before the touch, received after it.
        b.told(Some(false)).await;
        assert!(!b.in_standby());
        b.lms.release();
        settle().await;
        b.told(Some(false)).await;
        assert!(!b.in_standby(), "nor just after the answer");
        assert_eq!(b.sent(), ["power 1 1"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_touch_with_lms_away_is_told_at_its_return() {
    joined(false, async |b| {
        b.gone().await;
        b.press(PowerPress::Wake).await;
        assert!(!b.in_standby());
        assert!(b.sent().is_empty());
        b.back().await;
        assert!(!b.in_standby());
        assert_eq!(b.sent(), ["power 1 1"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_touch_lms_refuses_gives_back_the_off_state() {
    joined(false, async |b| {
        b.lms.refuse(Some("power"));
        b.press(PowerPress::Wake).await;
        assert_eq!(b.powers(), ["1 1"], "not sent again");
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_touch_that_counted_on_the_power_of_some_music_shows_its_refusal() {
    joined(false, async |b| {
        b.lms.hold("power");
        b.ask(LmsAction::Play).await;
        b.press(PowerPress::Wake).await;
        assert!(!b.in_standby());
        b.lms.refuse(Some("power"));
        b.lms.release();
        settle().await;
        assert_eq!(b.sent(), ["power 1 1"]);
        assert!(b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn play_just_after_a_touch_waits_for_the_power() {
    joined(false, async |b| {
        b.lms.hold("power");
        b.press(PowerPress::Wake).await;
        b.ask(LmsAction::Play).await;
        assert_eq!(b.sent(), ["power 1 1"]);
        b.lms.release();
        settle().await;
        assert_eq!(b.sent(), ["power 1 1", "play"]);
        assert!(!b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_player_nobody_uses_is_turned_off_unless_it_plays() {
    joined(true, async |b| {
        b.press(PowerPress::Idle).await;
        assert!(!b.in_standby(), "it plays");
        b.told(Some(true)).await;
        b.lms.hold("play");
        b.ask(LmsAction::Play).await;
        b.press(PowerPress::Idle).await;
        assert!(!b.in_standby(), "it may play soon");
        b.lms.release();
        settle().await;
        b.told(Some(true)).await;
        assert!(b.powers().is_empty());
        b.press(PowerPress::Idle).await;
        assert!(b.in_standby());
        assert_eq!(b.powers(), ["0"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn play_touched_as_the_player_turns_itself_off_plays() {
    joined(true, async |b| {
        b.told(Some(true)).await;
        b.lms.hold("power");
        b.press(PowerPress::Idle).await;
        b.ask(LmsAction::Play).await;
        b.lms.release();
        settle().await;
        assert_eq!(b.sent(), ["power 0", "power 1 1", "play"]);
        assert!(!b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_button_wins_over_the_idle_power_off() {
    joined(true, async |b| {
        b.told(Some(true)).await;
        b.lms.hold("power");
        b.press(PowerPress::Toggle).await;
        b.press(PowerPress::Idle).await;
        assert!(b.in_standby());
        b.press(PowerPress::Toggle).await;
        b.lms.release();
        settle().await;
        assert_eq!(b.powers(), ["0", "1"]);
        assert!(!b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_idle_power_off_kept_for_lms_leaves_only_if_nothing_plays() {
    for (mode, sent) in [("play", None), ("pause", Some("0")), ("stop", Some("0"))] {
        joined(true, async |b| {
            b.told(Some(true)).await;
            b.gone().await;
            b.press(PowerPress::Idle).await;
            assert!(b.in_standby(), "{mode}: the screen goes off all the same");
            assert!(b.powers().is_empty());
            b.lms.status.borrow_mut()["mode"] = mode.into();
            b.back().await;
            assert_eq!(b.powers(), Vec::from_iter(sent), "{mode}");
            assert_eq!(b.in_standby(), sent.is_some(), "{mode}");
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn an_alarm_that_starts_before_the_idle_power_off_leaves_drops_it() {
    joined(true, async |b| {
        b.told(Some(true)).await;
        b.gone().await;
        b.press(PowerPress::Idle).await;
        assert!(b.in_standby());
        b.rings(true).await;
        assert!(!b.in_standby());
        b.lms.status.borrow_mut()["mode"] = "stop".into();
        b.back().await;
        b.snoozes(true).await;
        b.rings(false).await;
        // Pressed by a count that had not seen the alarm yet.
        b.press(PowerPress::Idle).await;
        assert!(!b.in_standby());
        b.snoozes(false).await;
        assert!(b.powers().is_empty());
        assert!(!b.in_standby());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_idle_count_hears_of_the_music_and_of_what_may_start_some() {
    let (press, presses) = mpsc::channel(4);
    let (shown, standby) = watch::channel(false);
    let (music, plays) = watch::channel(false);
    let wire = |rings, snoozes| {
        let power = Standby::new(presses, shown).with_alarm(rings, snoozes);
        (power.with_music(music), press)
    };
    joined_by(true, standby, wire, async |b| {
        let plays = || *plays.borrow();
        assert!(plays(), "as soon as it is read");
        b.told(Some(true)).await;
        assert!(!plays());
        b.lms.hold("play");
        b.ask(LmsAction::Play).await;
        assert!(plays(), "it may start");
        b.lms.refuse(Some("play"));
        b.lms.release();
        settle().await;
        b.told(Some(true)).await;
        assert!(!plays(), "refused");
        b.gone().await;
        b.back().await;
        assert!(plays(), "read again");
        b.gone().await;
        assert!(!plays(), "LMS says nothing any more");
    })
    .await;
}

/// Buttons pressed by the test.
struct Pressed(mpsc::Receiver<HalEvent>);

impl InputSource for Pressed {
    fn events(self: Box<Self>) -> EventStream {
        Box::pin(stream::unfold(self.0, |mut presses| async {
            let event = presses.recv().await?;
            Some((Ok(event), presses))
        }))
    }
}

#[tokio::test(start_paused = true)]
async fn the_button_lms_the_screen_and_the_backlight_are_wired_together() {
    let data = tempfile::tempdir().unwrap();
    let mut config = crate::tests::config("version = 1\n[backlight]\npath = \"/b\"\n");
    config.paths.data_dir = data.path().into();
    let light = FakeBacklight::new(100).at(40);
    let (button, pressed) = mpsc::channel(4);
    let (alarm, mut to_alarm) = mpsc::channel(4);
    let (_lux, lux) = watch::channel(None);
    let views = Arc::new(Mutex::new(Vec::new()));
    let seen = views.clone();
    let mut tasks = JoinSet::new();
    let noon = date(2026, 6, 1).at(12, 0, 0, 0);
    let noon = noon.to_zoned(TimeZone::UTC).unwrap();
    let wire = |ringing, snoozed| {
        let parts = crate::standby::Parts {
            inputs: vec![Box::new(Pressed(pressed))],
            backlight: Some(Box::new(light.clone())),
            lux,
            ringing,
            snoozed,
            alarm,
            activity: Arc::new(Activity::default()),
            idle_delay: watch::channel(IdleDelay::default()).1,
            night_rules: watch::channel(crate::night::rules(&config)).1,
            preview: watch::channel(None).1,
            battery: watch::channel(None).1,
            streams: Box::new(|| false),
        };
        let post = move |update| {
            if let UiUpdate::Ambient(view) = update {
                seen.lock().unwrap().push(view);
            }
        };
        crate::standby::spawn(
            &mut tasks,
            &config,
            parts,
            move || noon.clone(),
            post,
            |_| (),
        )
    };
    let shown = || views.lock().unwrap().last().copied();
    let press = async || {
        let id = ButtonId::Standby;
        button
            .send(HalEvent::Button { id, pressed: true })
            .await
            .unwrap();
        settle().await;
        button
            .send(HalEvent::Button { id, pressed: false })
            .await
            .unwrap();
        settle().await;
    };
    // The view follows at the next tick of the night at the latest.
    let tick = || tokio::time::sleep(Duration::from_secs(2));
    let (_, unused) = watch::channel(false);
    joined_by(true, unused, wire, async |b| {
        tick().await;
        assert_eq!(shown(), Some(AmbientView::Awake));

        b.holds(false);
        press().await;
        assert_eq!(b.powers(), ["0"]);
        tick().await;
        assert_eq!(shown(), Some(AmbientView::OffDay));

        tokio::time::sleep(POWER_HOLD).await;
        b.told(Some(true)).await;
        tick().await;
        assert_eq!(shown(), Some(AmbientView::Awake));
        b.told(Some(false)).await;
        tick().await;
        assert_eq!(shown(), Some(AmbientView::OffDay));
        assert_eq!(b.powers(), ["0"], "LMS asked, nothing to tell it");

        b.rings(true).await;
        press().await;
        assert_eq!(to_alarm.try_recv(), Ok(AlarmInput::Stop));
        assert_eq!(
            b.powers(),
            ["0"],
            "the press stops the alarm and nothing else"
        );
    })
    .await;
    assert_eq!(light.levels().last(), Some(&100));
    let kept = std::fs::read_to_string(data.path().join("backlight")).unwrap();
    assert_eq!(kept, "100\n");
}

#[tokio::test(start_paused = true)]
async fn a_touch_reaches_the_power_off_that_waits_for_the_controller() {
    for touched in [false, true] {
        let data = tempfile::tempdir().unwrap();
        let mut config = crate::tests::config("version = 1\n");
        config.paths.data_dir = data.path().into();
        let activity = Arc::new(Activity::default());
        let parts = crate::standby::Parts {
            inputs: Vec::new(),
            backlight: None,
            lux: watch::channel(None).1,
            ringing: watch::channel(None).1,
            snoozed: watch::channel(None).1,
            alarm: mpsc::channel(1).0,
            activity: activity.clone(),
            idle_delay: watch::channel(IdleDelay::OneMinute).1,
            night_rules: watch::channel(crate::night::rules(&config)).1,
            preview: watch::channel(None).1,
            battery: watch::channel(None).1,
            streams: Box::new(|| false),
        };
        let noon = date(2026, 6, 1).at(12, 0, 0, 0);
        let noon = noon.to_zoned(TimeZone::UTC).unwrap();
        let mut tasks = JoinSet::new();
        let now = move || noon.clone();
        let (mut standby, _power) =
            crate::standby::spawn(&mut tasks, &config, parts, now, |_| (), |_| ());
        tokio::time::sleep(Duration::from_secs(61)).await;
        if touched {
            activity.touched();
        }
        let read = tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                standby.changed().await;
            }
        });
        assert!(read.await.is_err());
        assert_eq!(standby.power.is_on(), touched);
    }
}
