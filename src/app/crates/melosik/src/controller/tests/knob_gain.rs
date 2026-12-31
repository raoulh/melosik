//! The volume of the knob heard at the output, whatever LMS answers and when.

use std::net::Ipv4Addr;
use std::sync::mpsc::{Receiver, sync_channel};

use melosik_core::{Gain, PlayerCommand};
use melosik_hal::fake::MemoryOutput;
use melosik_player::{
    Action, Engine, EngineCommand, EngineConfig, EngineStatus, KnobGain, PlayerInfo, Session,
    lms_gain,
};
use melosik_slimproto::{Audg, ServerMessage};

use super::*;
use crate::knob::KNOB_KEEP;

/// The player next to the controller: the gains of LMS come through its session, those of the
/// knob straight, and both take one queue to the engine.
struct Sound {
    gain: KnobGain,
    queue: std::sync::mpsc::SyncSender<EngineCommand>,
    session: RefCell<Session>,
    engine: RefCell<(Engine<MemoryOutput>, Receiver<EngineCommand>)>,
    out: MemoryOutput,
}

impl Sound {
    fn new() -> Self {
        let mut out = MemoryOutput::new();
        out.hw_volume = true;
        let status = Arc::new(EngineStatus::default());
        let (queue, commands) = sync_channel(64);
        let (events, _) = sync_channel(64);
        let engine = Engine::new(out.clone(), EngineConfig::default(), status.clone(), events);
        let gain = KnobGain::new(queue.clone());
        let info = PlayerInfo {
            mac: MAC,
            name: "Kitchen".into(),
            max_rate: 48_000,
        };
        let mut session =
            Session::new(info, status, std::time::Instant::now()).with_gain(gain.clone());
        session.connected(Ipv4Addr::LOCALHOST, false);
        Self {
            gain,
            queue,
            session: RefCell::new(session),
            engine: RefCell::new((engine, commands)),
            out,
        }
    }

    fn audg(&self, audg: Audg) {
        let told = ServerMessage::Audg(audg);
        let actions = self
            .session
            .borrow_mut()
            .on_server(told, std::time::Instant::now());
        for action in actions {
            if let Action::Player(PlayerCommand::Volume(gain)) = action {
                self.gain.pass(gain, |command| {
                    self.queue.send(EngineCommand::Player(command)).is_ok()
                });
            }
        }
    }

    /// LMS sends the gain of `level`, once it ran the command of that number.
    fn lms(&self, level: u8, sequence: u32) {
        self.audg(of_curve(level, sequence));
    }

    /// The gains the output was given since the last call: an equal one is not given again.
    fn heard(&self) -> Vec<u32> {
        let (engine, commands) = &mut *self.engine.borrow_mut();
        while let Ok(command) = commands.try_recv() {
            engine.handle(command);
        }
        let given = self.out.with(|r| std::mem::take(&mut r.volumes));
        given
            .into_iter()
            .map(|Gain { left, right }| {
                assert_eq!(left, right);
                left
            })
            .collect()
    }
}

fn of_curve(level: u8, sequence: u32) -> Audg {
    Audg {
        old_gain: [0; 2],
        adjust: true,
        preamp: 255,
        gain: [lms_gain(level); 2],
        sequence: Some(sequence),
    }
}

fn gains<const N: usize>(levels: [u8; N]) -> [u32; N] {
    levels.map(lms_gain)
}

/// The number the last volume command had.
fn number(j: &Joined) -> Option<u32> {
    let sent = j.lms.commands("mixer");
    let number = sent.last()?.get(3)?.strip_prefix("seq_no:")?;
    number.parse().ok()
}

async fn playing_at(level: u8, then: impl AsyncFnOnce(&Joined, &Sound)) {
    ringing_at(level, crate::alarm::server_news().0, then).await;
}

async fn ringing_at(
    level: u8,
    alarm: crate::alarm::TellAlarm,
    then: impl AsyncFnOnce(&Joined, &Sound),
) {
    let sound = Sound::new();
    sound.lms(level, 0);
    let knob = Knob::new(sound.gain.clone());
    joined_heard(Lms::at(level), alarm, knob, async |j| {
        assert_eq!(sound.heard(), gains([level]));
        then(j, &sound).await;
    })
    .await;
}

impl Joined {
    async fn cut(&self) {
        self.state.send_replace(LmsState::default());
        settle().await;
    }

    async fn back(&self) {
        self.state.send_replace(connected(None));
        settle().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_notch_is_heard_before_lms_answers_and_its_answer_moves_nothing() {
    playing_at(60, async |j, sound| {
        j.lms.hold("mixer");
        j.turn(&[1]).await;
        assert_eq!(sound.heard(), gains([62]));
        assert_eq!(j.banners(), [62]);
        assert_eq!(j.sent(), ["62"]);
        let sequence = number(j).unwrap();
        j.lms.release();
        settle().await;
        sound.lms(62, sequence);
        assert_eq!(sound.heard(), [0; 0]);
        j.after(KNOB_HOLD).await;
        assert_eq!(sound.heard(), [0; 0]);
        assert_eq!(j.sent(), ["62"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_server_that_answers_after_5_s_does_not_step_the_volume_back() {
    playing_at(60, async |j, sound| {
        j.lms.hold("mixer");
        let mut level = 60;
        for _ in 0..10 {
            j.turn(&[1]).await;
            level += 2;
            assert_eq!(sound.heard(), gains([level]));
            j.after(Duration::from_millis(480)).await;
        }
        assert_eq!(j.sent(), ["62"], "one command at a time");
        let first = number(j).unwrap();
        j.lms.release();
        settle().await;
        sound.lms(62, first);
        j.told(62, "Old").await;
        assert_eq!(sound.heard(), [0; 0], "the answer to the first notch");
        assert_eq!(j.sent(), ["62", "80"]);
        assert_eq!(j.banners().last(), Some(&80));

        let last = number(j).unwrap();
        assert!(last > first);
        sound.lms(80, last);
        assert_eq!(sound.heard(), [0; 0]);
        j.after(KNOB_HOLD).await;
        assert_eq!(j.banners().last(), Some(&80));
        assert_eq!(j.lms.volume(), 80);

        sound.lms(30, last);
        assert_eq!(sound.heard(), gains([30]), "someone else, later");
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_volume_never_taken_is_sent_again_for_a_minute_and_then_lms_wins() {
    playing_at(60, async |j, sound| {
        j.lms.hold("mixer");
        j.turn(&[1, 1]).await;
        assert_eq!(sound.heard(), gains([62, 64]));
        j.after(KNOB_KEEP - Duration::from_secs(1)).await;
        assert_eq!(sound.heard(), [0; 0]);
        assert_eq!(j.banners(), [62, 64]);
        let sent = j.sent();
        assert_eq!(sent[0], "62");
        assert!(sent.len() > 2 && sent[1..].iter().all(|v| v == "64"));
        assert!(sent.len() < 30, "{} commands", sent.len());

        j.turn(&[1]).await;
        assert_eq!(sound.heard(), gains([66]), "the knob still turns");
        j.after(KNOB_KEEP + KNOB_HOLD * 2).await;
        assert_eq!(sound.heard(), gains([60]));
        assert_eq!(j.banners(), [62, 64, 66, 60]);
        let sent = j.sent().len();
        j.after(KNOB_KEEP).await;
        assert_eq!(j.sent().len(), sent);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_knob_turns_without_a_connection_and_lms_takes_its_volume_once_back() {
    playing_at(60, async |j, sound| {
        j.cut().await;
        j.turn(&[-1, -1]).await;
        assert_eq!(sound.heard(), gains([58, 56]));
        assert_eq!(j.banners(), [58, 56]);
        assert_eq!(j.sent(), [""; 0]);
        j.after(Duration::from_secs(50)).await;
        // LMS sends the volume it holds to a player that comes back.
        sound.lms(60, 0);
        j.back().await;
        assert_eq!(sound.heard(), [0; 0]);
        assert_eq!(j.sent(), ["56"]);
        assert_eq!(j.lms.volume(), 56);
        sound.lms(56, number(j).unwrap());
        j.after(KNOB_HOLD).await;
        assert_eq!(sound.heard(), [0; 0]);
        assert_eq!(j.banners(), [58, 56]);
        assert_eq!(j.sent(), ["56"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_command_cut_before_its_answer_is_sent_again() {
    playing_at(60, async |j, sound| {
        j.lms.hold("mixer");
        j.turn(&[1, 1]).await;
        j.cut().await;
        // LMS ran the first command, whose answer was lost.
        j.lms.release();
        j.lms.set_volume(62);
        sound.lms(62, 1);
        j.back().await;
        assert_eq!(sound.heard(), gains([62, 64]));
        assert_eq!(j.sent(), ["62", "64"]);
        assert_eq!(j.lms.volume(), 64);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_volume_chosen_elsewhere_while_lms_was_silent_wins() {
    playing_at(60, async |j, sound| {
        j.cut().await;
        j.turn(&[1, 1]).await;
        assert_eq!(sound.heard(), gains([62, 64]));
        j.lms.set_volume(30);
        sound.lms(30, 0);
        assert_eq!(sound.heard(), [0; 0], "not known as another choice yet");
        j.back().await;
        assert_eq!(sound.heard(), gains([30]));
        assert_eq!(j.banners(), [62, 64, 30]);
        assert_eq!(j.sent(), [""; 0]);
        j.turn(&[1]).await;
        assert_eq!(sound.heard(), gains([32]));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_server_silent_for_more_than_a_minute_wins_when_it_comes_back() {
    playing_at(60, async |j, sound| {
        j.cut().await;
        j.turn(&[1, 1]).await;
        j.after(KNOB_KEEP).await;
        assert_eq!(sound.heard(), gains([62, 64]), "nothing moves by itself");
        sound.lms(60, 0);
        assert_eq!(sound.heard(), gains([60]));
        j.back().await;
        j.after(KNOB_HOLD).await;
        assert_eq!(sound.heard(), [0; 0]);
        assert_eq!(j.banners(), [62, 64, 60]);
        assert_eq!(j.sent(), [""; 0]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_refused_volume_stays_heard_and_is_not_sent_in_a_loop() {
    playing_at(60, async |j, sound| {
        j.lms.refuse(Some("mixer"));
        j.turn(&[1]).await;
        j.after(Duration::from_secs(10)).await;
        assert_eq!(sound.heard(), gains([62]));
        assert!((2..=6).contains(&j.sent().len()), "{:?}", j.sent());
        j.lms.refuse(None);
        j.after(KNOB_HOLD * 2).await;
        assert_eq!(j.lms.volume(), 62);
        assert_eq!(j.banners(), [62]);
        assert_eq!(sound.heard(), [0; 0]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_ring_of_the_server_is_heard_at_once_and_the_music_gets_its_volume_back() {
    let (tell, news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::ServerRing);
    ringing_at(14, tell, async |j, sound| {
        j.lms.hold("mixer");
        j.turn(&[-1, -1, -1]).await;
        assert_eq!(sound.heard(), gains([12, 10]));
        let sequence = number(j).unwrap();

        // The ring ends with its last volume unsent, and the alarm puts the music back.
        news.knob.send_replace(KnobOf::Music);
        j.lms.release();
        settle().await;
        assert_eq!(j.sent(), ["12"], "nothing of the ring is sent after it");
        j.lms.set_volume(60);
        sound.lms(60, sequence);
        j.told(60, "Old").await;
        j.after(KNOB_HOLD).await;
        assert_eq!(sound.heard().last(), Some(&lms_gain(60)));
        assert_eq!(j.lms.volume(), 60);
        j.turn(&[-1]).await;
        assert_eq!(sound.heard(), gains([58]));
    })
    .await;
}

/// One notch up from `level`, taken by LMS: the knob still has the last word when it changes
/// owner.
async fn answered_notch(j: &Joined, sound: &Sound, level: u8) {
    j.turn(&[1]).await;
    sound.lms(level + 2, number(j).unwrap());
    assert_eq!(sound.heard().last(), Some(&lms_gain(level + 2)));
    assert_eq!(j.sent(), [(level + 2).to_string()]);
}

async fn told_at(j: &Joined, sound: &Sound, level: u8) {
    j.lms.set_volume(level);
    sound.lms(level, number(j).unwrap());
    j.told(level, "Old").await;
    sound.heard();
}

#[tokio::test(start_paused = true)]
async fn a_notch_after_an_answered_ring_counts_from_the_volume_of_the_music() {
    let (tell, news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::ServerRing);
    ringing_at(14, tell, async |j, sound| {
        answered_notch(j, sound, 14).await;
        news.knob.send_replace(KnobOf::Music);
        settle().await;
        told_at(j, sound, 40).await;
        j.turn(&[1]).await;
        assert_eq!(sound.heard(), gains([42]));
        assert_eq!(j.sent(), ["16", "42"]);
    })
    .await;
}

/// The volumes the alarm was told as chosen for the music.
fn chosen(news: &mut crate::alarm::ServerNews) -> Vec<u8> {
    std::iter::from_fn(|| news.inputs.try_recv().ok())
        .filter_map(|told| match told.input {
            AlarmInput::Chosen(volume) => Some(volume),
            _ => None,
        })
        .collect()
}

/// A ring of LMS that follows it needs to know when, whether a volume was owed or not.
#[tokio::test(start_paused = true)]
async fn each_volume_chosen_for_the_music_is_told_to_the_alarm_but_none_of_a_ring() {
    use AlarmInput::{Chosen, VolumeChosen};
    let cases = [
        (
            KnobOf::Music,
            None,
            vec![VolumeChosen(42), VolumeChosen(44)],
        ),
        (KnobOf::Music, Some(20), vec![Chosen(22), Chosen(24)]),
        (KnobOf::ServerRing, None, vec![]),
        (KnobOf::Ring, None, vec![]),
    ];
    for (of, owed, expected) in cases {
        let (tell, mut news) = crate::alarm::server_news();
        news.knob.send_replace(of);
        news.volume_owed.send_replace(owed);
        ringing_at(40, tell, async |j, _| j.turn(&[1, 1]).await).await;
        let told: Vec<_> = std::iter::from_fn(|| news.inputs.try_recv().ok())
            .map(|told| told.input)
            .filter(|input| matches!(input, Chosen(_) | VolumeChosen(_)))
            .collect();
        assert_eq!(told, expected, "{of:?}, {owed:?}");
    }
}

/// Its order leaves long after its notch, maybe during the first seconds of a ring.
#[tokio::test(start_paused = true)]
async fn a_volume_kept_without_a_connection_is_told_to_the_alarm_again_when_it_leaves() {
    use AlarmInput::{Chosen, VolumeChosen};
    let cases = [
        (KnobOf::Music, None, vec![VolumeChosen(56)]),
        (KnobOf::Music, Some(60), vec![Chosen(56)]),
        (KnobOf::ServerRing, None, vec![]),
    ];
    for (of, owed, expected) in cases {
        let (tell, mut news) = crate::alarm::server_news();
        ringing_at(60, tell, async |j, sound| {
            j.cut().await;
            j.turn(&[-1, -1]).await;
            j.after(Duration::from_secs(50)).await;
            while news.inputs.try_recv().is_ok() {}
            news.volume_owed.send_replace(owed);
            news.knob.send_replace(of);
            sound.lms(60, 0);
            j.back().await;
            j.after(KNOB_HOLD).await;
        })
        .await;
        let told: Vec<_> = std::iter::from_fn(|| news.inputs.try_recv().ok())
            .map(|told| told.input)
            .filter(|input| matches!(input, Chosen(_) | VolumeChosen(_)))
            .collect();
        assert_eq!(told, expected, "{of:?}, {owed:?}");
    }
}

/// A ring at 80 was just stopped, over a music at 40: LMS has not told a volume since.
#[tokio::test(start_paused = true)]
async fn a_notch_right_after_a_ring_counts_from_the_volume_owed_to_the_music() {
    for ring in [KnobOf::ServerRing, KnobOf::Ring] {
        for (notches, levels) in [([1, 1], [42, 44]), ([-1, -1], [38, 36])] {
            let (tell, mut news) = crate::alarm::server_news();
            news.knob.send_replace(ring);
            ringing_at(80, tell, async |j, sound| {
                news.volume_owed.send_replace(Some(40));
                news.knob.send_replace(KnobOf::Music);
                settle().await;
                j.turn(&notches).await;
                assert_eq!(sound.heard(), gains(levels));
                assert_eq!(j.banners(), levels);
                assert_eq!(j.sent(), levels.map(|level| level.to_string()));
            })
            .await;
            assert_eq!(chosen(&mut news), levels, "{ring:?}");
        }
    }
}

/// Nobody chose for the music the volume of the ring that LMS still holds.
#[tokio::test(start_paused = true)]
async fn the_volume_of_a_ring_told_late_does_not_replace_the_one_just_chosen() {
    let (tell, news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::ServerRing);
    ringing_at(80, tell, async |j, sound| {
        news.volume_owed.send_replace(Some(40));
        news.knob.send_replace(KnobOf::Music);
        settle().await;
        j.lms.hold("mixer");
        j.turn(&[1]).await;
        assert_eq!(sound.heard(), gains([42]));
        j.cut().await;
        j.lms.release();
        j.lms.set_volume(80);
        sound.lms(80, 0);
        j.back().await;
        assert_eq!(sound.heard(), [0; 0]);
        assert_eq!(j.sent(), ["42", "42"]);
        assert_eq!(j.banners(), [42]);
        assert_eq!(j.lms.volume(), 42);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_notch_after_a_ring_without_a_volume_owed_counts_from_the_one_of_lms() {
    let (tell, mut news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::ServerRing);
    ringing_at(80, tell, async |j, sound| {
        news.knob.send_replace(KnobOf::Music);
        settle().await;
        j.turn(&[1]).await;
        assert_eq!(sound.heard(), gains([82]));
        assert_eq!(j.sent(), ["82"]);
    })
    .await;
    assert_eq!(chosen(&mut news), [0; 0]);
}

#[tokio::test(start_paused = true)]
async fn a_volume_of_the_music_told_before_the_ring_is_over_is_the_one_counted_from() {
    let (tell, news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::ServerRing);
    ringing_at(14, tell, async |j, sound| {
        answered_notch(j, sound, 14).await;
        told_at(j, sound, 40).await;
        news.knob.send_replace(KnobOf::Music);
        settle().await;
        j.turn(&[1]).await;
        assert_eq!(sound.heard(), gains([42]));
        assert_eq!(j.sent(), ["16", "42"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_notch_of_a_ring_does_not_count_from_the_music_just_turned() {
    let (tell, news) = crate::alarm::server_news();
    ringing_at(40, tell, async |j, sound| {
        answered_notch(j, sound, 40).await;
        news.knob.send_replace(KnobOf::ServerRing);
        settle().await;
        told_at(j, sound, 14).await;
        j.turn(&[1]).await;
        assert_eq!(sound.heard(), gains([16]));
        assert_eq!(j.sent(), ["42", "16"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_ring_heard_here_is_not_turned_by_the_gain_of_the_music() {
    let (tell, news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::Ring);
    ringing_at(60, tell, async |j, sound| {
        j.turn(&[-1, 1, 1]).await;
        assert_eq!(sound.heard(), [0; 0]);
        assert_eq!(j.sent(), [""; 0]);
        assert_eq!(news.tell.turns.take(), 2);
    })
    .await;
}

/// The volume goes the way it went: sent alone, and heard when LMS sends its gain.
#[tokio::test(start_paused = true)]
async fn a_gain_that_is_not_the_one_of_the_volume_told_leaves_the_volume_to_lms() {
    let half = lms_gain(60) / 2;
    let foreign = [
        // A balance.
        Audg {
            gain: [lms_gain(60), half],
            ..of_curve(60, 0)
        },
        // Another curve.
        Audg {
            gain: [half; 2],
            ..of_curve(60, 0)
        },
        // A fixed volume.
        Audg {
            adjust: false,
            ..of_curve(60, 0)
        },
        // Another server: the answers could not be told apart.
        Audg {
            sequence: None,
            ..of_curve(60, 0)
        },
    ];
    for audg in foreign {
        let sound = Sound::new();
        sound.audg(audg);
        let knob = Knob::new(sound.gain.clone());
        let alarm = crate::alarm::server_news().0;
        joined_heard(Lms::at(60), alarm, knob, async |j| {
            sound.out.with(|r| r.volumes.clear());
            let next = || sound.engine.borrow_mut().1.try_recv();
            assert!(next().is_ok(), "{audg:?}");
            j.turn(&[1]).await;
            assert!(next().is_err(), "{audg:?}");
            assert_eq!(j.lms.commands("mixer"), [["mixer", "volume", "62"]]);
            assert_eq!(j.banners(), [62]);
            j.after(KNOB_HOLD).await;
            j.cut().await;
            j.turn(&[1]).await;
            assert_eq!(j.banners(), [62], "no volume is known");
            assert!(next().is_err(), "{audg:?}");
        })
        .await;
    }
}

/// The status of a muted player tells 0, and the gain LMS sends it is the one of 0.
#[tokio::test(start_paused = true)]
async fn a_muted_player_is_turned_by_lms_alone() {
    playing_at(60, async |j, sound| {
        let muted = NowPlaying {
            volume: Some(0),
            muted: true,
            ..playing("Old", None)
        };
        j.state.send_replace(connected(Some(muted)));
        settle().await;
        sound.lms(0, 0);
        assert_eq!(sound.heard(), [0]);
        j.turn(&[1]).await;
        assert_eq!(sound.heard(), [0; 0]);
        assert_eq!(number(j), None);
        assert_eq!(j.sent(), ["2"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_gain_alone_does_not_make_the_volume_known() {
    let sound = Sound::new();
    sound.lms(60, 0);
    let lms = Lms::at(60);
    lms.remove_volume();
    let knob = Knob::new(sound.gain.clone());
    joined_heard(lms, crate::alarm::server_news().0, knob, async |j| {
        j.turn(&[1, 1]).await;
        assert_eq!(sound.heard(), gains([60]));
        assert_eq!(j.sent(), [""; 0]);
        assert_eq!(j.banners(), [0; 0]);
    })
    .await;
}
