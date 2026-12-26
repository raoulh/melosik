//! The power of the player in LMS, and what the standby button asks of it.

use std::time::Duration;

use tokio::sync::{mpsc, watch};

/// How long a power command keeps the last word once LMS has taken it: LMS sends its status
/// 1.3 s later, and one sent before may still come.
pub const POWER_HOLD: Duration = Duration::from_millis(2500);

/// What the button or a screen asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerPress {
    Toggle,
    On(bool),
}

/// The power shown: the one LMS tells, or the one asked here while LMS cannot tell yet.
#[derive(Debug)]
pub struct Power {
    on: bool,
    asked: Option<Asked>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    ToSend(bool),
    Sent(bool),
    Taken(bool),
    /// No good answer: LMS may have done it or not.
    Doubted(bool),
}

impl Default for Power {
    /// On until something says otherwise: the screen must work without any server.
    fn default() -> Self {
        Self {
            on: true,
            asked: None,
        }
    }
}

impl Power {
    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn press(&mut self, press: PowerPress) {
        self.on = match press {
            PowerPress::Toggle => !self.on,
            PowerPress::On(on) => on,
        };
        self.asked = Some(Asked::ToSend(self.on));
    }

    /// The power to send now: only the latest one.
    pub fn to_send(&mut self) -> Option<bool> {
        let Some(Asked::ToSend(on)) = self.asked else {
            return None;
        };
        self.asked = Some(Asked::Sent(on));
        Some(on)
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

    /// LMS has the last word again: [`POWER_HOLD`] is over, or what is asked next changes the
    /// power itself. True when it did not have it.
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
            _ => {}
        }
        self.asked = None;
        self.on = on;
    }

    /// LMS is gone. A press it never confirmed is said again when it comes back.
    pub fn lost(&mut self) {
        self.asked = match self.asked {
            Some(Asked::ToSend(on) | Asked::Sent(on) | Asked::Doubted(on)) => {
                Some(Asked::ToSend(on))
            }
            Some(Asked::Taken(_)) | None => None,
        };
    }
}

/// [`Power`] with its two ends: the presses, and whoever shows the standby.
pub struct Standby {
    pub power: Power,
    presses: mpsc::Receiver<PowerPress>,
    shown: watch::Sender<bool>,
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
        }
    }

    /// The next press. Never comes once nothing can press any more.
    pub async fn pressed(&mut self) -> PowerPress {
        match self.presses.recv().await {
            Some(press) => press,
            None => std::future::pending().await,
        }
    }

    pub fn press(&mut self, press: PowerPress) {
        self.power.press(press);
        self.show();
    }

    pub fn show(&self) {
        let standby = !self.power.is_on();
        let changed = self.shown.send_if_modified(|shown| {
            let changed = *shown != standby;
            *shown = standby;
            changed
        });
        if changed {
            tracing::info!(standby, "power");
        }
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(power.to_send(), None, "what LMS says is not sent back");
        power.lost();
        assert!(!power.is_on(), "the state is kept while LMS is away");
        assert_eq!(power.to_send(), None);
        power.told(true);
        assert!(power.is_on());
    }

    #[test]
    fn a_press_shows_at_once_and_is_sent_once() {
        let mut power = pressed(PowerPress::Toggle);
        assert!(!power.is_on());
        assert_eq!(power.to_send(), Some(false));
        assert_eq!(power.to_send(), None);
        power.press(PowerPress::Toggle);
        assert!(power.is_on());
        assert_eq!(power.to_send(), Some(true));
    }

    #[test]
    fn a_power_asked_by_its_value_does_not_toggle() {
        let mut power = pressed(PowerPress::On(true));
        assert!(power.is_on());
        assert_eq!(power.to_send(), Some(true), "LMS may hold another one");
        power.press(PowerPress::On(false));
        assert!(!power.is_on());
    }

    #[test]
    fn only_the_last_of_quick_presses_is_sent() {
        let mut power = pressed(PowerPress::Toggle);
        power.press(PowerPress::Toggle);
        power.press(PowerPress::Toggle);
        assert_eq!(power.to_send(), Some(false));
        assert_eq!(power.to_send(), None);
    }

    #[test]
    fn a_status_older_than_the_press_changes_nothing() {
        let mut power = pressed(PowerPress::Toggle);
        power.told(true);
        assert!(!power.is_on(), "not sent yet");
        assert_eq!(power.to_send(), Some(false));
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
            assert_eq!(power.to_send(), Some(false));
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
        assert_eq!(power.to_send(), Some(false));
        power.press(PowerPress::Toggle);
        power.answered(true);
        power.told(false);
        assert!(power.is_on());
        power.rest();
        assert_eq!(power.to_send(), Some(true));
    }

    #[test]
    fn after_a_failure_lms_says_what_it_holds() {
        let mut power = pressed(PowerPress::Toggle);
        assert_eq!(power.to_send(), Some(false));
        power.answered(false);
        power.rest();
        assert!(!power.is_on());
        assert_eq!(power.to_send(), None, "not sent again while LMS is there");
        power.told(true);
        assert!(power.is_on());
    }

    #[test]
    fn a_press_lms_never_confirmed_is_sent_at_its_return() {
        let presses: [fn(&mut Power); 3] = [
            |_| {},
            |power| assert_eq!(power.to_send(), Some(false)),
            |power| {
                assert_eq!(power.to_send(), Some(false));
                power.answered(false);
            },
        ];
        for sent in presses {
            let mut power = pressed(PowerPress::Toggle);
            sent(&mut power);
            power.lost();
            power.told(true);
            assert!(!power.is_on(), "the button was used while LMS was away");
            assert_eq!(power.to_send(), Some(false));
        }
    }

    #[test]
    fn a_press_lms_took_is_not_said_again() {
        let mut power = pressed(PowerPress::Toggle);
        assert_eq!(power.to_send(), Some(false));
        power.answered(true);
        power.lost();
        assert_eq!(power.to_send(), None);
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
        let toggled = power.pressed().await;
        power.press(toggled);
        assert!(*standby.borrow_and_update());
        power.show();
        assert!(!standby.has_changed().unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_button_no_press_ever_comes() {
        let (press, presses) = mpsc::channel(1);
        let mut standby = Standby::new(presses, watch::channel(false).0);
        drop(press);
        let wait = tokio::time::timeout(Duration::from_secs(60), standby.pressed());
        assert!(wait.await.is_err());
    }
}
