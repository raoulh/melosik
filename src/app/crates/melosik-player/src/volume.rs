//! The gain of a volume chosen on this device, heard without waiting for LMS.

use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use melosik_core::{Gain, PlayerCommand};
use melosik_slimproto::Audg;

use crate::engine::EngineCommand;

/// The gain LMS 9.1.2 sends for `level`, 16.16 fixed point: `getVolumeParameters` of
/// `Slim/Player/SqueezePlay.pm`, `getVolume` and `dBToFixed` of `Slim/Player/Squeezebox2.pm`.
pub fn lms_gain(level: u8) -> u32 {
    if level == 0 {
        return 0;
    }
    let level = f64::from(level.min(100));
    let db = if level > 25.0 {
        (level - 100.0) * 37.0 / 75.0
    } else {
        level * 37.0 / 25.0 - 74.0
    };
    let gain = 10f64.powf(db / 20.0);
    // LMS keeps 8 bits of the loud gains and 16 of the others.
    if db >= -30.0 {
        (gain * 256.0 + 0.5) as u32 * 256
    } else {
        (gain * 65536.0 + 0.5) as u32
    }
}

/// Where the gains LMS sends and the volumes it tells meet the notches of the knob. A clone is
/// another handle on the same state: the SlimProto session has one, the knob the other.
#[derive(Clone, Debug, Default)]
pub struct KnobGain {
    /// None where nothing plays: no gain is ever heard ahead of LMS.
    engine: Option<SyncSender<EngineCommand>>,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    /// The last gain LMS sent, played or not.
    last: Option<Audg>,
    /// The last volume LMS told; None too while it mutes the player.
    told: Option<u8>,
    /// Number of the last volume command.
    sequence: u32,
    /// Heard ahead of LMS, which has not answered it.
    heard: Option<Heard>,
    /// The last volume sent among those heard.
    sent: Option<Heard>,
    /// LMS was silent for too long: whatever it says next is taken.
    over: bool,
    /// A gain of LMS the engine did not take.
    owed: Option<Gain>,
}

#[derive(Clone, Copy, Debug)]
struct Heard {
    level: u8,
    sequence: u32,
}

impl State {
    fn proven(&self) -> bool {
        self.heard.is_some() || self.proven_by_last()
    }

    fn proven_by_last(&self) -> bool {
        self.last
            .zip(self.told)
            .is_some_and(|(last, told)| follows_curve(&last, told))
    }

    fn settle(&mut self) {
        self.heard = None;
        self.sent = None;
        self.over = false;
    }
}

/// Without its number, the answer to a notch could not be told from the one before.
fn follows_curve(audg: &Audg, level: u8) -> bool {
    audg.adjust && audg.sequence.is_some() && audg.gain == [lms_gain(level); 2]
}

fn raw(a: &Audg) -> Gain {
    if a.adjust {
        Gain {
            left: a.gain[0],
            right: a.gain[1],
        }
    } else {
        Gain::UNITY
    }
}

impl KnobGain {
    /// `engine`: the queue the gains of LMS take too, so that the last one pushed wins.
    pub fn new(engine: SyncSender<EngineCommand>) -> Self {
        Self {
            engine: Some(engine),
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn play(&self, volume: PlayerCommand) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|engine| engine.try_send(EngineCommand::Player(volume)).is_ok())
    }

    /// What was heard is given up: back to the last gain of LMS.
    fn give_up(&self, state: &mut State) {
        if state.heard.is_none() {
            return;
        }
        state.settle();
        let last = state.last.as_ref().map(raw);
        state.owed = last.filter(|gain| !self.play(PlayerCommand::Volume(*gain)));
        if state.owed.is_some() {
            tracing::warn!("volume: the engine did not take the gain of LMS, offered again later");
        }
    }

    /// A gain LMS sent. Returns the one to play: none for the answer to an earlier notch, which
    /// would be heard as a step back.
    pub(crate) fn received(&self, audg: &Audg) -> Option<Gain> {
        let mut state = self.state();
        state.last = Some(*audg);
        // Never back: LMS counts from 0 again after a restart, and a late answer to a number
        // used twice would pass for the new one. A number no knob can reach would end the count.
        let number = audg.sequence.filter(|n| *n < u32::MAX / 2).unwrap_or(0);
        state.sequence = state.sequence.max(number);
        let Some(heard) = state.heard else {
            return Some(raw(audg));
        };
        let refuted = state.sent.is_some_and(|sent| {
            audg.sequence == Some(sent.sequence) && !follows_curve(audg, sent.level)
        });
        if audg.sequence == Some(heard.sequence) && !refuted {
            state.told = Some(heard.level);
        } else if !refuted && !state.over {
            return None;
        }
        state.settle();
        Some(raw(audg))
    }

    /// Hands to the engine, through `offer`, a gain `received` returned. A notch may have been
    /// heard since, while the session waited for the network: that gain is then too old.
    pub fn pass(&self, gain: Gain, offer: impl FnOnce(PlayerCommand) -> bool) {
        let mut state = self.state();
        if state.heard.is_none() {
            state.owed = (!offer(PlayerCommand::Volume(gain))).then_some(gain);
        }
    }

    /// A gain of LMS the engine did not take, to offer again.
    pub(crate) fn owed(&self) -> Option<Gain> {
        self.state().owed
    }

    /// Another server was chosen: its curve and its count are to be learnt again.
    pub(crate) fn left(&self) {
        *self.state() = State::default();
    }

    /// The volume LMS tells while the knob rests, None when it mutes the player. Another volume
    /// than the one heard was chosen elsewhere, and its gain is played.
    pub fn told(&self, level: Option<u8>) {
        let mut state = self.state();
        state.told = level;
        match state.heard {
            Some(heard) if level != Some(heard.level) => self.give_up(&mut state),
            Some(_) if state.over => state.settle(),
            _ => {}
        }
    }

    /// The volume LMS tells while the knob turns: it proves the curve, and moves nothing.
    pub fn noted(&self, level: Option<u8>) {
        let mut state = self.state();
        if state.heard.is_none() {
            state.told = level;
        }
    }

    /// The curve holds for this player: a volume can be heard before LMS answers.
    pub fn proven(&self) -> bool {
        self.engine.is_some() && self.state().proven()
    }

    /// Plays the gain of `level` at once. False when only LMS can tell it.
    pub fn hear(&self, level: u8) -> bool {
        // Held while the engine is offered the gain: one of LMS never comes in between.
        let mut state = self.state();
        if !state.proven() {
            return false;
        }
        let gain = lms_gain(level);
        let played = self.play(PlayerCommand::Volume(Gain {
            left: gain,
            right: gain,
        }));
        if played {
            state.sequence = state.sequence.wrapping_add(1);
            state.heard = Some(Heard {
                level,
                sequence: state.sequence,
            });
            state.over = false;
            state.owed = None;
        }
        // Refused, the volume heard before stays the one LMS has to take or to undo.
        played
    }

    /// The number the command of `level` takes, for LMS to give it back with its gain. None when
    /// that volume was not heard ahead.
    pub fn sending(&self, level: u8) -> Option<u32> {
        let mut state = self.state();
        state.sent = state.heard.filter(|heard| heard.level == level);
        state.sent.map(|sent| sent.sequence)
    }

    /// LMS was silent for too long: the next gain or volume it says is taken. What is heard stays
    /// until then, a step without a reason would be worse. A volume it told already is settled, and
    /// has the gain it sent, which another balance makes different.
    pub fn expired(&self) {
        let mut state = self.state();
        match state.heard {
            Some(heard) if state.told == Some(heard.level) => {
                if state.proven_by_last() {
                    state.settle();
                } else {
                    self.give_up(&mut state);
                }
            }
            Some(_) => state.over = true,
            None => {}
        }
    }

    /// What was heard does not count any more: back to the last gain of LMS.
    pub fn release(&self) {
        self.give_up(&mut self.state());
    }

    /// LMS tells no volume any more.
    pub fn forget(&self) {
        self.told(None);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, sync_channel};

    use super::*;

    /// Sent by LMS 9.1.2 to this player for the volumes 0 to 100, both channels alike.
    #[rustfmt::skip]
    const RECORDED: [u32; 101] = [
        0, 16, 18, 22, 26, 31, 36, 43, 51, 61,
        72, 85, 101, 120, 142, 168, 200, 237, 281, 333,
        395, 468, 555, 658, 781, 926, 980, 1037, 1098, 1162,
        1230, 1302, 1378, 1458, 1543, 1634, 1729, 1830, 1937, 2050,
        2048, 2304, 2304, 2560, 2816, 2816, 3072, 3328, 3328, 3584,
        3840, 4096, 4352, 4608, 4864, 5120, 5376, 5632, 6144, 6400,
        6656, 7168, 7680, 7936, 8448, 8960, 9472, 9984, 10752, 11264,
        12032, 12544, 13312, 14080, 14848, 15872, 16640, 17664, 18688, 19968,
        20992, 22272, 23552, 24832, 26368, 27904, 29696, 31232, 33024, 35072,
        37120, 39424, 41728, 44032, 46592, 49408, 52224, 55296, 58624, 61952,
        65536,
    ];

    fn both(gain: u32) -> Gain {
        Gain {
            left: gain,
            right: gain,
        }
    }

    fn audg(level: u8, sequence: u32) -> Audg {
        Audg {
            old_gain: [0; 2],
            adjust: true,
            preamp: 255,
            gain: [lms_gain(level); 2],
            sequence: Some(sequence),
        }
    }

    /// Shares what a session and a knob share, at a volume LMS sent and told.
    fn at(level: u8) -> (KnobGain, Receiver<EngineCommand>) {
        let (tx, rx) = sync_channel(8);
        let gain = KnobGain::new(tx);
        assert_eq!(gain.received(&audg(level, 5)), Some(both(lms_gain(level))));
        gain.told(Some(level));
        assert_eq!(heard(&rx), []);
        (gain, rx)
    }

    fn heard(rx: &Receiver<EngineCommand>) -> Vec<Gain> {
        rx.try_iter()
            .map(|command| match command {
                EngineCommand::Player(PlayerCommand::Volume(gain)) => gain,
                _ => panic!("only volumes are sent"),
            })
            .collect()
    }

    fn of(level: u8) -> Gain {
        both(lms_gain(level))
    }

    #[test]
    fn the_curve_is_the_one_lms_sends() {
        for (level, gain) in (0..).zip(RECORDED) {
            assert_eq!(lms_gain(level), gain, "volume {level}");
        }
        assert_eq!(lms_gain(200), 65536);
    }

    #[test]
    fn a_notch_is_heard_before_lms_and_its_answer_changes_nothing() {
        let (gain, rx) = at(40);
        assert!(gain.hear(42));
        assert_eq!(heard(&rx), [of(42)]);
        assert_eq!(gain.sending(42), Some(6), "after the last number of LMS");
        assert_eq!(gain.received(&audg(42, 6)), Some(of(42)));
        assert!(gain.proven());
        assert_eq!(
            gain.received(&audg(30, 6)),
            Some(of(30)),
            "chosen elsewhere"
        );
        assert!(!gain.proven(), "not told yet");
    }

    #[test]
    fn an_answer_to_an_earlier_notch_is_no_step_back() {
        let (gain, rx) = at(40);
        gain.hear(42);
        assert_eq!(gain.sending(42), Some(6));
        gain.hear(44);
        gain.hear(46);
        assert_eq!(gain.received(&audg(42, 6)), None);
        assert_eq!(gain.received(&audg(40, 5)), None, "a frame out of order");
        assert_eq!(gain.sending(46), Some(8));
        assert_eq!(gain.received(&audg(42, 6)), None, "LMS sends each twice");
        assert_eq!(gain.received(&audg(46, 8)), Some(of(46)));
        assert_eq!(gain.received(&audg(46, 8)), Some(of(46)));
        assert_eq!(heard(&rx), [of(42), of(44), of(46)]);
    }

    #[test]
    fn only_a_proven_curve_is_heard_ahead() {
        let refused = [
            (
                "another gain",
                Audg {
                    gain: [5000; 2],
                    ..audg(40, 5)
                },
            ),
            (
                "balance",
                Audg {
                    gain: [2048, 1229],
                    ..audg(40, 5)
                },
            ),
            (
                "fixed volume",
                Audg {
                    adjust: false,
                    ..audg(40, 5)
                },
            ),
            (
                "no number",
                Audg {
                    sequence: None,
                    ..audg(40, 5)
                },
            ),
        ];
        for (what, frame) in refused {
            let (gain, rx) = at(40);
            let plays = if frame.adjust {
                Gain {
                    left: frame.gain[0],
                    right: frame.gain[1],
                }
            } else {
                Gain::UNITY
            };
            assert_eq!(gain.received(&frame), Some(plays), "{what}");
            assert!(!gain.hear(42), "{what}");
            assert_eq!(gain.sending(42), None, "{what}");
            assert_eq!(heard(&rx), [], "{what}");
        }
        let (gain, _rx) = at(40);
        gain.told(None);
        assert!(!gain.hear(42), "muted");
        assert!(!KnobGain::default().hear(42), "nothing plays");
    }

    #[test]
    fn a_curve_refuted_by_the_answer_gives_way_to_lms() {
        let (gain, rx) = at(0);
        assert!(gain.hear(2), "every curve is silent at 0");
        assert_eq!(gain.sending(2), Some(6));
        gain.hear(4);
        let foreign = Audg {
            gain: [900; 2],
            ..audg(2, 6)
        };
        assert_eq!(gain.received(&foreign), Some(both(900)));
        assert!(!gain.hear(6));
        assert_eq!(heard(&rx), [of(2), of(4)]);
    }

    #[test]
    fn another_volume_told_puts_the_gain_of_lms_back() {
        let (gain, rx) = at(40);
        gain.hear(42);
        assert_eq!(gain.received(&audg(20, 5)), None);
        gain.told(Some(20));
        assert_eq!(heard(&rx), [of(42), of(20)]);
        assert!(gain.hear(22), "proven by the same gain");
        gain.told(Some(22));
        assert_eq!(heard(&rx), [of(22)]);
        assert!(gain.hear(24), "still unanswered");
        gain.told(None);
        assert_eq!(heard(&rx), [of(24), of(20)]);
        gain.noted(Some(20));
        assert!(gain.hear(22), "told while the knob turns");
        gain.noted(Some(60));
        assert!(gain.proven());
    }

    #[test]
    fn after_a_long_silence_the_next_word_of_lms_wins() {
        let (gain, rx) = at(40);
        gain.expired();
        gain.hear(42);
        gain.expired();
        assert_eq!(heard(&rx), [of(42)], "nothing moves in the silence");
        assert_eq!(gain.received(&audg(40, 5)), Some(of(40)));

        gain.hear(42);
        gain.expired();
        gain.told(Some(42));
        assert_eq!(heard(&rx), [of(42)]);
        assert_eq!(gain.received(&audg(40, 5)), Some(of(40)), "over by then");

        gain.told(Some(40));
        gain.hear(42);
        gain.told(Some(42));
        gain.expired();
        assert_eq!(heard(&rx), [of(42), of(40)], "told, its gain never sent");
        assert_eq!(gain.received(&audg(40, 5)), Some(of(40)));
        gain.expired();
        assert_eq!(heard(&rx), []);

        gain.told(Some(40));
        gain.hear(42);
        gain.expired();
        gain.hear(44);
        assert_eq!(gain.received(&audg(40, 5)), None, "a notch starts it again");
    }

    #[test]
    fn what_is_released_goes_back_to_lms_once() {
        let (gain, rx) = at(40);
        gain.release();
        assert_eq!(heard(&rx), []);
        gain.hear(60);
        gain.release();
        gain.release();
        assert_eq!(heard(&rx), [of(60), of(40)]);
        gain.hear(60);
        gain.forget();
        assert_eq!(heard(&rx), [of(60), of(40)]);
        assert!(!gain.hear(60));
    }

    #[test]
    fn a_volume_heard_is_given_up_even_after_one_the_engine_did_not_take() {
        let (tx, rx) = sync_channel(1);
        let gain = KnobGain::new(tx);
        gain.received(&audg(40, 5));
        gain.told(Some(40));
        heard(&rx);
        assert!(gain.hear(42));
        assert!(!gain.hear(44), "its queue is full");
        assert_eq!(heard(&rx), [of(42)]);
        gain.told(Some(40));
        assert_eq!(heard(&rx), [of(40)], "LMS took neither");
    }

    #[test]
    fn an_engine_that_takes_nothing_leaves_the_volume_to_lms() {
        let (tx, rx) = sync_channel(1);
        let gain = KnobGain::new(tx);
        gain.received(&audg(40, 5));
        gain.told(Some(40));
        assert!(gain.hear(42));
        assert!(!gain.hear(44), "its queue is full");
        assert_eq!(gain.received(&audg(42, 6)), Some(of(42)));
        gain.told(Some(42));
        assert_eq!(heard(&rx), [of(42)]);
    }

    #[test]
    fn a_gain_of_lms_the_engine_did_not_take_is_offered_again() {
        let (tx, rx) = sync_channel(1);
        let gain = KnobGain::new(tx);
        let offer = |level| gain.pass(of(level), |command| gain.play(command));
        gain.received(&audg(40, 5));
        gain.told(Some(40));
        offer(40);
        assert_eq!(heard(&rx), [of(40)]);
        assert_eq!(gain.owed(), None);

        gain.hear(44);
        gain.release();
        assert_eq!(heard(&rx), [of(44)], "its queue was full");
        assert_eq!(gain.owed(), Some(of(40)));
        offer(40);
        assert_eq!(heard(&rx), [of(40)]);
        assert_eq!(gain.owed(), None);

        gain.hear(44);
        gain.told(Some(40));
        assert_eq!(gain.owed(), Some(of(40)));
        heard(&rx);
        gain.hear(46);
        assert_eq!(gain.owed(), None, "a notch is newer");
        offer(40);
        assert_eq!(heard(&rx), [of(46)]);

        gain.hear(48);
        assert_eq!(gain.received(&audg(48, 9)), Some(of(48)));
        offer(48);
        assert_eq!(gain.owed(), Some(of(48)));
        gain.left();
        assert_eq!(gain.owed(), None, "of another server");
    }

    #[test]
    fn a_number_too_large_from_elsewhere_does_not_stop_the_count() {
        let (gain, _rx) = at(40);
        gain.received(&audg(40, u32::MAX));
        gain.hear(42);
        assert_eq!(gain.sending(42), Some(6));
        gain.received(&audg(40, u32::MAX));
        gain.hear(44);
        assert_eq!(gain.sending(44), Some(7));
    }
}
