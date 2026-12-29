//! The power of the player in LMS, and what the standby button asks of it.

use std::sync::Arc;
use std::time::Duration;

use melosik_core::alarm::SnoozeEnd;
use melosik_core::ui::Ringing;
use tokio::sync::{mpsc, watch};

use crate::night::Activity;

/// How long a power command keeps the last word once LMS has taken it: LMS sends its status
/// 1.3 s later, and one sent before may still come.
pub const POWER_HOLD: Duration = Duration::from_millis(2500);

/// What the button, a screen or the idle count asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerPress {
    Toggle,
    On(bool),
    /// A touch while off: on, without music.
    Wake,
    /// Nobody uses the player: off, unless anything else says otherwise.
    Idle,
}

/// Who asked for the latest power.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    Person,
    Touch,
    Idle,
}

/// A power command for LMS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerOrder {
    Off,
    /// LMS may resume the music.
    On,
    OnSilently,
}

/// What the alarm of this device does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmPhase {
    Quiet,
    Rings,
    Snoozed,
}

/// The power shown: the one LMS tells, or the one asked here while LMS cannot tell yet.
#[derive(Debug)]
pub struct Power {
    on: bool,
    asked: Option<Asked>,
    by: By,
    /// The press asked waited for LMS to come back.
    kept: bool,
    /// A command that can start the music, and so turn the power on, has no answer yet.
    music: bool,
    /// The power went off after that command was sent: LMS may run it last.
    off_again: bool,
    /// What LMS says of the music, `None` until it says it again after an absence.
    playing: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    ToSend(bool),
    Sent(bool),
    Taken(bool),
    /// No good answer: LMS may have done it or not.
    Doubted(bool),
    /// The power goes on for some music, without a press.
    Waking,
}

impl Default for Power {
    /// On until something says otherwise: the screen must work without any server.
    fn default() -> Self {
        Self {
            on: true,
            asked: None,
            by: By::Person,
            kept: false,
            music: false,
            off_again: false,
            playing: None,
        }
    }
}

impl Power {
    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn press(&mut self, press: PowerPress) {
        let (on, by) = match press {
            PowerPress::Toggle => (!self.on, By::Person),
            PowerPress::On(on) => (on, By::Person),
            PowerPress::Wake if self.on => return,
            PowerPress::Wake => (true, By::Touch),
            PowerPress::Idle if !self.on || self.has_music() => return,
            PowerPress::Idle => (false, By::Idle),
        };
        self.on = on;
        self.by = by;
        // The power-on that goes before some music is already the one a touch asks for.
        if press != PowerPress::Wake || self.asked != Some(Asked::Waking) {
            self.asked = Some(Asked::ToSend(on));
        }
        self.kept = false;
        self.off_again = self.music && !on;
    }

    /// The power to send now: only the latest one. LMS ends its alarm on any of them: none
    /// leaves while the alarm rings here. One kept while LMS was away is old: it starts no
    /// music, and does not cut a snooze. Nor does one that nobody pressed.
    pub fn to_send(&mut self, alarm: AlarmPhase) -> Option<PowerOrder> {
        let Some(Asked::ToSend(on)) = self.asked else {
            return None;
        };
        let pressed = self.by == By::Person;
        let waits = match alarm {
            AlarmPhase::Rings => true,
            AlarmPhase::Snoozed => !pressed || (!on && self.kept),
            // LMS may come back with some music: it has to say that it plays none.
            AlarmPhase::Quiet => self.by == By::Idle && self.playing != Some(false),
        };
        if waits {
            return None;
        }
        let order = match on {
            false => PowerOrder::Off,
            true if pressed && !self.kept => PowerOrder::On,
            true => PowerOrder::OnSilently,
        };
        self.asked = Some(Asked::Sent(on));
        self.kept = false;
        Some(order)
    }

    /// What LMS says of the music.
    pub fn playing(&mut self, playing: bool) {
        self.playing = Some(playing);
        if playing {
            self.stay_on();
        }
    }

    /// Some music plays, or may be about to.
    fn has_music(&self) -> bool {
        self.music || self.playing == Some(true)
    }

    /// Drops a power off that nobody pressed and that has not left.
    pub fn stay_on(&mut self) {
        if self.by == By::Idle && self.asked == Some(Asked::ToSend(false)) {
            self.asked = None;
            self.on = true;
        }
    }

    /// A power-on is asked and LMS has not confirmed it: some music may find the power off.
    pub fn coming_on(&self) -> bool {
        matches!(
            self.asked,
            Some(Asked::ToSend(true) | Asked::Sent(true) | Asked::Doubted(true))
        )
    }

    /// Some music is asked of LMS, after every press so far. `wake`: the power goes on first.
    /// A power-on that goes on waiting has no more music to start.
    pub fn music_sent(&mut self, wake: bool) {
        self.music = true;
        self.off_again = false;
        if wake {
            self.asked = Some(Asked::Waking);
            self.by = By::Person;
        } else if let Some(Asked::ToSend(on)) = self.asked {
            self.kept = on;
            self.asked = on.then_some(Asked::ToSend(on));
        }
    }

    /// The answer to the power-on that goes before the music. True when the power is on by it,
    /// for [`POWER_HOLD`]: a press made meanwhile stays the last word.
    pub fn woken(&mut self, taken: bool) -> bool {
        if self.asked != Some(Asked::Waking) {
            return false;
        }
        self.on |= taken;
        self.asked = taken.then_some(Asked::Taken(true));
        taken
    }

    /// The music asked is answered or given up. True when LMS may have turned the power on for
    /// it. A power off sent meanwhile is said again.
    pub fn music_ended(&mut self) -> bool {
        let music = std::mem::take(&mut self.music);
        if std::mem::take(&mut self.off_again) {
            self.press(PowerPress::On(false));
        }
        music && !self.on
    }

    /// The command sent has its answer. One pressed over it still has to leave.
    pub fn answered(&mut self, taken: bool) {
        if let Some(Asked::Sent(on)) = self.asked {
            self.asked = Some(if taken {
                Asked::Taken(on)
            } else {
                Asked::Doubted(on)
            });
        }
    }

    /// [`POWER_HOLD`] is over: LMS has the last word again. True when it did not have it.
    pub fn rest(&mut self) -> bool {
        let held = matches!(self.asked, Some(Asked::Taken(_)));
        if held {
            self.asked = None;
        }
        held
    }

    /// The power LMS holds. One that contradicts a press LMS has yet to answer, or has just
    /// taken, predates it.
    pub fn told(&mut self, on: bool) {
        match self.asked {
            Some(Asked::ToSend(_)) => return,
            Some(Asked::Sent(asked) | Asked::Taken(asked)) if asked != on => return,
            Some(Asked::Waking) => {
                // It says nothing of a touch made since.
                self.on |= on;
                return;
            }
            _ => {}
        }
        self.asked = None;
        self.on = on;
    }

    /// LMS is gone, or just back. A press it never confirmed is said again when it is there.
    pub fn lost(&mut self) {
        self.asked = match self.asked {
            Some(Asked::ToSend(on) | Asked::Sent(on) | Asked::Doubted(on)) => {
                Some(Asked::ToSend(on))
            }
            // A touch counted on it.
            Some(Asked::Waking) if self.on => Some(Asked::ToSend(true)),
            Some(Asked::Taken(_) | Asked::Waking) | None => None,
        };
        self.kept = self.asked.is_some();
        self.playing = None;
    }
}

/// The alarm of this device.
#[derive(Clone)]
pub struct Alarm {
    pub ringing: watch::Receiver<Option<Ringing>>,
    pub snoozed: watch::Receiver<Option<SnoozeEnd>>,
}

impl Alarm {
    /// The new phase is published before the old one is cleared: the ring stays borrowed so that
    /// it can neither start nor end before the snooze is read.
    pub fn phase(&self) -> AlarmPhase {
        let ringing = self.ringing.borrow();
        if ringing.is_some() {
            AlarmPhase::Rings
        } else if self.snoozed.borrow().is_some() {
            AlarmPhase::Snoozed
        } else {
            AlarmPhase::Quiet
        }
    }

    async fn changed(&mut self) {
        tokio::select! {
            Ok(()) = self.ringing.changed() => {}
            Ok(()) = self.snoozed.changed() => {}
            else => std::future::pending().await,
        }
    }
}

/// [`Power`] with its two ends: the presses, and whoever shows the standby.
pub struct Standby {
    pub power: Power,
    presses: mpsc::Receiver<PowerPress>,
    shown: watch::Sender<bool>,
    music: watch::Sender<bool>,
    alarm: Option<Alarm>,
    activity: Arc<Activity>,
}

impl Default for Standby {
    /// Nothing presses it, and nobody looks.
    fn default() -> Self {
        Self::new(mpsc::channel(1).1, watch::channel(false).0)
    }
}

impl Standby {
    /// `shown` carries true in standby.
    pub fn new(presses: mpsc::Receiver<PowerPress>, shown: watch::Sender<bool>) -> Self {
        Self {
            power: Power::default(),
            presses,
            shown,
            music: watch::Sender::new(false),
            alarm: None,
            activity: Arc::default(),
        }
    }

    pub fn with_alarm(
        self,
        ringing: watch::Receiver<Option<Ringing>>,
        snoozed: watch::Receiver<Option<SnoozeEnd>>,
    ) -> Self {
        let alarm = Some(Alarm { ringing, snoozed });
        Self { alarm, ..self }
    }

    /// `music` carries true while LMS says that some plays, or may be about to say it.
    pub fn with_music(self, music: watch::Sender<bool>) -> Self {
        Self { music, ..self }
    }

    /// Where someone who comes while [`PowerPress::Idle`] waits its turn is seen.
    pub fn with_activity(self, activity: Arc<Activity>) -> Self {
        Self { activity, ..self }
    }

    /// Takes the next press, or returns when the alarm starts or ends: [`Self::to_send`] may
    /// then have something new.
    pub async fn changed(&mut self) {
        let alarm = &mut self.alarm;
        let alarm = async {
            match alarm {
                Some(alarm) => alarm.changed().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            Some(press) = self.presses.recv() => {
                if press == PowerPress::Idle && self.activity.used_since_idle() {
                    tracing::info!("power: someone is there, still on");
                } else {
                    self.power.press(press);
                }
            }
            () = alarm => {}
        }
        if self.phase() != AlarmPhase::Quiet {
            self.power.stay_on();
        }
        self.show();
    }

    /// The server is left, or not joined yet: nothing asked of it gets an answer.
    pub fn left(&mut self) {
        self.power.music_ended();
        self.power.lost();
        self.show();
    }

    pub(crate) fn phase(&self) -> AlarmPhase {
        self.alarm.as_ref().map_or(AlarmPhase::Quiet, Alarm::phase)
    }

    /// Whether some music asked now needs a silent power-on first. While the alarm rings, a
    /// power-on that waits goes on waiting: LMS would end its alarm on it.
    pub fn wakes_first(&self) -> bool {
        !self.power.is_on() || (self.power.coming_on() && self.phase() != AlarmPhase::Rings)
    }

    /// [`Power::to_send`], with the alarm of this device.
    pub fn to_send(&mut self) -> Option<PowerOrder> {
        let alarm = self.phase();
        self.power.to_send(alarm)
    }

    pub fn show(&self) {
        let standby = !self.power.is_on();
        if tell(&self.shown, standby) {
            tracing::info!(standby, "power");
        }
        tell(&self.music, self.power.has_music());
    }
}

/// True when it changes what was told.
fn tell(told: &watch::Sender<bool>, now: bool) -> bool {
    told.send_if_modified(|told| std::mem::replace(told, now) != now)
}

#[cfg(test)]
mod tests {
    use super::AlarmPhase::{Quiet, Rings, Snoozed};
    use super::*;

    fn pressed(press: PowerPress) -> Power {
        let mut power = Power::default();
        power.press(press);
        power
    }

    #[test]
    fn lms_has_the_last_word_while_nothing_is_pressed() {
        let mut power = Power::default();
        assert!(power.is_on());
        power.told(false);
        assert!(!power.is_on());
        assert_eq!(power.to_send(Quiet), None, "what LMS says is not sent back");
        power.lost();
        assert!(!power.is_on(), "the state is kept while LMS is away");
        assert_eq!(power.to_send(Quiet), None);
        power.told(true);
        assert!(power.is_on());
    }

    #[test]
    fn a_press_shows_at_once_and_is_sent_once() {
        let mut power = pressed(PowerPress::Toggle);
        assert!(!power.is_on());
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        assert_eq!(power.to_send(Quiet), None);
        power.press(PowerPress::Toggle);
        assert!(power.is_on());
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::On));
    }

    #[test]
    fn a_power_asked_by_its_value_does_not_toggle() {
        let mut power = pressed(PowerPress::On(true));
        assert!(power.is_on());
        let sent = power.to_send(Quiet);
        assert_eq!(sent, Some(PowerOrder::On), "LMS may hold another one");
        power.press(PowerPress::On(false));
        assert!(!power.is_on());
    }

    fn off() -> Power {
        let mut power = Power::default();
        power.told(false);
        power
    }

    #[test]
    fn a_touch_turns_the_player_on_once_and_without_music() {
        let mut power = off();
        power.press(PowerPress::Wake);
        assert!(power.is_on());
        power.told(false);
        assert!(power.is_on(), "a status read before the touch");
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::OnSilently));
        for _ in 0..3 {
            power.press(PowerPress::Wake);
            assert_eq!(power.to_send(Quiet), None, "the rest of the burst");
        }
        power.told(false);
        power.answered(true);
        power.told(false);
        power.press(PowerPress::Wake);
        assert!(power.is_on());
        assert_eq!(power.to_send(Quiet), None);
    }

    #[test]
    fn a_touch_lms_refuses_shows_what_it_holds() {
        let mut power = off();
        power.press(PowerPress::Wake);
        power.to_send(Quiet);
        power.answered(false);
        power.told(false);
        assert!(!power.is_on());
        power.press(PowerPress::Wake);
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::OnSilently));
    }

    #[test]
    fn a_touch_while_lms_is_away_is_kept() {
        for away_before in [false, true] {
            let mut power = off();
            if away_before {
                power.lost();
            }
            power.press(PowerPress::Wake);
            power.lost();
            power.told(false);
            assert!(power.is_on());
            assert_eq!(power.to_send(Rings), None);
            assert_eq!(power.to_send(Snoozed), None, "LMS would end its alarm");
            assert_eq!(power.to_send(Quiet), Some(PowerOrder::OnSilently));
        }
    }

    #[test]
    fn a_touch_wins_over_a_power_off_to_say_again_after_the_music() {
        let mut power = Power::default();
        power.music_sent(false);
        power.press(PowerPress::On(false));
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        power.press(PowerPress::Wake);
        power.music_ended();
        assert!(power.is_on());
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::OnSilently));
    }

    #[test]
    fn a_touch_during_the_wake_for_some_music_sends_nothing_more() {
        let waking = || {
            let mut power = off();
            power.music_sent(true);
            power.press(PowerPress::Wake);
            power.told(false);
            assert!(power.is_on());
            assert_eq!(power.to_send(Quiet), None);
            power
        };
        assert!(waking().woken(true));
        let mut power = waking();
        assert!(!power.woken(false));
        power.told(false);
        assert!(!power.is_on(), "LMS did not do it");
        let mut power = waking();
        power.lost();
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::OnSilently), "kept");
    }

    #[test]
    fn a_power_on_is_coming_as_long_as_lms_has_not_confirmed_it() {
        let mut power = off();
        assert!(!power.coming_on());
        power.press(PowerPress::Wake);
        assert!(power.coming_on(), "not sent");
        power.to_send(Quiet);
        assert!(power.coming_on(), "not answered");
        power.answered(true);
        assert!(!power.coming_on());
        power.press(PowerPress::On(true));
        power.to_send(Quiet);
        power.answered(false);
        assert!(power.coming_on(), "no good answer");
        power.told(true);
        assert!(!power.coming_on());
        power.press(PowerPress::On(false));
        assert!(!power.coming_on());
    }

    #[test]
    fn a_power_on_that_waits_behind_some_music_starts_none_itself() {
        let mut power = pressed(PowerPress::On(true));
        assert_eq!(power.to_send(Rings), None);
        power.music_sent(false);
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::OnSilently));
    }

    /// On, silent, and LMS says so.
    fn unused() -> Power {
        let mut power = Power::default();
        power.told(true);
        power.playing(false);
        power
    }

    #[test]
    fn a_player_nobody_uses_goes_off() {
        let mut power = unused();
        power.press(PowerPress::Idle);
        assert!(!power.is_on());
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        power.playing(true);
        assert!(!power.is_on(), "it has left");
        power.answered(true);
        power.told(false);
        power.press(PowerPress::Idle);
        assert_eq!(power.to_send(Quiet), None, "already off");
    }

    #[test]
    fn the_idle_count_yields_to_the_music_and_to_the_alarm() {
        let mut power = unused();
        power.playing(true);
        power.press(PowerPress::Idle);
        assert!(power.is_on());
        let mut power = unused();
        power.music_sent(false);
        power.press(PowerPress::Idle);
        assert!(power.is_on(), "LMS has yet to answer");
        assert_eq!(power.to_send(Quiet), None);
        let mut power = unused();
        power.press(PowerPress::Idle);
        assert_eq!(power.to_send(Rings), None);
        assert_eq!(power.to_send(Snoozed), None);
        power.stay_on();
        assert!(power.is_on());
        assert_eq!(power.to_send(Quiet), None);
    }

    #[test]
    fn an_idle_power_off_kept_for_lms_waits_for_what_it_plays() {
        for playing in [false, true] {
            let mut power = unused();
            power.lost();
            power.press(PowerPress::Idle);
            assert!(!power.is_on(), "the screen goes off without LMS");
            power.lost();
            assert_eq!(power.to_send(Quiet), None, "LMS has said nothing yet");
            power.playing(playing);
            power.told(true);
            assert_eq!(power.is_on(), playing);
            let expected = (!playing).then_some(PowerOrder::Off);
            assert_eq!(power.to_send(Quiet), expected);
        }
    }

    #[test]
    fn a_power_off_someone_pressed_does_not_yield() {
        for idle_before in [false, true] {
            let mut power = unused();
            power.lost();
            if idle_before {
                power.press(PowerPress::Idle);
            }
            power.press(PowerPress::On(false));
            power.playing(true);
            power.stay_on();
            power.told(true);
            assert!(!power.is_on());
            assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        }
    }

    #[test]
    fn a_touch_or_a_press_after_the_idle_power_off_turns_it_on() {
        for (press, order) in [
            (PowerPress::Wake, PowerOrder::OnSilently),
            (PowerPress::Toggle, PowerOrder::On),
        ] {
            let mut power = unused();
            power.press(PowerPress::Idle);
            power.press(press);
            assert!(power.is_on());
            assert_eq!(power.to_send(Quiet), Some(order));
        }
    }

    #[tokio::test]
    async fn an_alarm_that_starts_drops_the_idle_power_off() {
        let (press, presses) = mpsc::channel(1);
        let (ringing, rings) = watch::channel(None);
        let (_snoozed, snoozes) = watch::channel(None);
        let (shown, off) = watch::channel(false);
        let mut standby = Standby::new(presses, shown).with_alarm(rings, snoozes);
        press.send(PowerPress::Idle).await.unwrap();
        standby.changed().await;
        assert!(*off.borrow());
        ringing.send_replace(Some(Ringing {
            id: "1".into(),
            sound: melosik_core::ui::RingSound::Server,
        }));
        standby.changed().await;
        assert!(!*off.borrow());
        press.send(PowerPress::Idle).await.unwrap();
        standby.changed().await;
        assert!(!*off.borrow());
        press.send(PowerPress::On(true)).await.unwrap();
        standby.changed().await;
        assert!(!standby.wakes_first(), "it waits for the end of the ring");
        ringing.send_replace(None);
        standby.changed().await;
        assert!(standby.wakes_first());
    }

    #[test]
    fn only_the_last_of_quick_presses_is_sent() {
        let mut power = pressed(PowerPress::Toggle);
        power.press(PowerPress::Toggle);
        power.press(PowerPress::Toggle);
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        assert_eq!(power.to_send(Quiet), None);
    }

    #[test]
    fn a_status_older_than_the_press_changes_nothing() {
        let mut power = pressed(PowerPress::Toggle);
        power.told(true);
        assert!(!power.is_on(), "not sent yet");
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        power.told(true);
        assert!(!power.is_on(), "not answered yet");
        power.answered(true);
        power.told(true);
        assert!(!power.is_on(), "just taken");
        assert!(power.rest());
        assert!(!power.rest());
        power.told(true);
        assert!(power.is_on(), "LMS insists");
    }

    #[test]
    fn a_status_that_agrees_gives_the_last_word_back_at_once() {
        for answered in [false, true] {
            let mut power = pressed(PowerPress::Toggle);
            assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
            if answered {
                power.answered(true);
            }
            power.told(false);
            power.told(true);
            assert!(power.is_on());
            power.answered(true);
            power.told(false);
            assert!(!power.is_on(), "a late answer holds nothing");
        }
    }

    #[test]
    fn a_press_over_a_command_in_flight_leaves_after_it() {
        let mut power = pressed(PowerPress::Toggle);
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        power.press(PowerPress::Toggle);
        power.answered(true);
        power.told(false);
        assert!(power.is_on());
        power.rest();
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::On));
    }

    #[test]
    fn after_a_failure_lms_says_what_it_holds() {
        let mut power = pressed(PowerPress::Toggle);
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        power.answered(false);
        power.rest();
        assert!(!power.is_on());
        let sent = power.to_send(Quiet);
        assert_eq!(sent, None, "not sent again while LMS is there");
        power.told(true);
        assert!(power.is_on());
    }

    #[test]
    fn a_press_lms_never_confirmed_is_sent_at_its_return() {
        let presses: [fn(&mut Power); 3] = [
            |_| {},
            |power| assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off)),
            |power| {
                assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
                power.answered(false);
            },
        ];
        for sent in presses {
            let mut power = pressed(PowerPress::Toggle);
            sent(&mut power);
            power.lost();
            power.told(true);
            assert!(!power.is_on(), "the button was used while LMS was away");
            assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        }
    }

    #[test]
    fn a_press_lms_took_is_not_said_again() {
        let mut power = pressed(PowerPress::Toggle);
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
        power.answered(true);
        power.lost();
        assert_eq!(power.to_send(Quiet), None);
        power.told(true);
        assert!(power.is_on());
    }

    #[tokio::test]
    async fn the_standby_is_told_on_a_change_only() {
        let (press, presses) = mpsc::channel(1);
        let (shown, mut standby) = watch::channel(false);
        let mut power = Standby::new(presses, shown);
        power.show();
        assert!(!standby.has_changed().unwrap());
        press.send(PowerPress::Toggle).await.unwrap();
        power.changed().await;
        assert!(*standby.borrow_and_update());
        power.show();
        assert!(!standby.has_changed().unwrap());
    }

    #[test]
    fn a_power_on_kept_for_lms_starts_no_music() {
        let mut power = pressed(PowerPress::On(true));
        power.lost();
        assert_eq!(power.to_send(Snoozed), Some(PowerOrder::OnSilently));
        power.press(PowerPress::On(true));
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::On), "a new press");
    }

    #[test]
    fn a_power_off_kept_for_lms_waits_for_the_end_of_the_alarm() {
        let mut power = pressed(PowerPress::On(false));
        assert_eq!(power.to_send(Snoozed), Some(PowerOrder::Off), "pressed now");
        power.lost();
        assert_eq!(power.to_send(Snoozed), None);
        power.told(true);
        assert!(!power.is_on());
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
    }

    #[test]
    fn no_power_leaves_while_the_alarm_rings() {
        for (on, order, kept_order) in [
            (false, PowerOrder::Off, PowerOrder::Off),
            (true, PowerOrder::On, PowerOrder::OnSilently),
        ] {
            for kept in [false, true] {
                let mut power = pressed(PowerPress::On(on));
                if kept {
                    power.lost();
                }
                assert_eq!(power.to_send(Rings), None);
                assert_eq!(power.is_on(), on);
                let expected = if kept { kept_order } else { order };
                assert_eq!(power.to_send(Quiet), Some(expected), "as it was");
            }
        }
    }

    #[test]
    fn the_music_is_asked_after_a_power_off_still_kept() {
        for wake in [false, true] {
            let mut power = pressed(PowerPress::On(false));
            power.lost();
            power.music_sent(wake);
            assert_eq!(power.to_send(Quiet), None);
        }
    }

    #[test]
    fn a_power_off_pressed_during_the_music_command_is_said_twice() {
        for wake in [false, true] {
            let mut power = Power::default();
            power.music_sent(wake);
            power.press(PowerPress::On(false));
            assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
            power.answered(true);
            power.rest();
            power.told(true);
            power.music_ended();
            assert!(!power.is_on());
            assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
            power.music_ended();
            assert_eq!(power.to_send(Quiet), None);
        }
    }

    #[test]
    fn a_later_power_on_or_music_cancels_the_second_power_off() {
        let later: [fn(&mut Power); 2] = [
            |power| power.press(PowerPress::On(true)),
            |power| power.music_sent(false),
        ];
        for later in later {
            let mut power = Power::default();
            power.music_sent(false);
            power.press(PowerPress::On(false));
            power.to_send(Quiet);
            later(&mut power);
            power.to_send(Quiet);
            power.music_ended();
            assert_eq!(power.to_send(Quiet), None);
        }
    }

    #[test]
    fn the_power_is_on_once_the_music_woke_lms() {
        let mut power = Power::default();
        power.told(false);
        power.music_sent(true);
        assert!(!power.is_on());
        assert!(power.woken(true));
        power.told(false);
        assert!(power.is_on(), "a status from before");
        assert!(!power.music_ended());
        power.press(PowerPress::Toggle);
        assert_eq!(power.to_send(Quiet), Some(PowerOrder::Off));
    }

    #[test]
    fn a_wake_that_fails_leaves_the_word_to_lms() {
        let mut power = Power::default();
        power.told(false);
        power.music_sent(true);
        power.told(false);
        assert!(!power.woken(false));
        assert!(!power.is_on());
        power.music_sent(true);
        power.told(true);
        assert!(!power.woken(false));
        assert!(power.is_on());
        power.told(false);
        assert!(!power.is_on());
    }

    #[test]
    fn a_press_during_the_wake_stays_the_last_word() {
        let mut power = Power::default();
        power.told(false);
        power.music_sent(true);
        power.press(PowerPress::On(false));
        power.to_send(Quiet);
        assert!(!power.woken(true));
        assert!(!power.is_on());
    }

    #[test]
    fn a_wake_drops_the_press_lms_did_not_answer() {
        let mut power = pressed(PowerPress::On(false));
        power.to_send(Quiet);
        power.answered(false);
        power.music_sent(true);
        power.lost();
        assert_eq!(power.to_send(Quiet), None);
    }

    #[test]
    fn the_music_in_standby_may_have_turned_the_power_on() {
        for on in [false, true] {
            let mut power = Power::default();
            power.told(on);
            assert!(!power.music_ended(), "none was asked");
            power.music_sent(false);
            assert_eq!(power.music_ended(), !on);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_button_no_press_ever_comes() {
        let (press, presses) = mpsc::channel(1);
        let (ringing, rings) = watch::channel(None);
        let (snoozed, snoozes) = watch::channel(None);
        let mut standby = Standby::new(presses, watch::channel(false).0).with_alarm(rings, snoozes);
        drop((press, ringing, snoozed));
        let wait = tokio::time::timeout(Duration::from_secs(60), standby.changed());
        assert!(wait.await.is_err());
    }
}
