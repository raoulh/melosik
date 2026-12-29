//! A press of the knob, from the control to the screen or to the controller.

use super::*;

struct Knob {
    hear: Box<dyn FnMut(&HalEvent)>,
    turns: mpsc::Receiver<i32>,
    lms: mpsc::Receiver<ToLms>,
    bridge: Arc<Bridge>,
    activity: Arc<Activity>,
    taken: Arc<AtomicBool>,
    of: watch::Sender<KnobOf>,
    ringing: watch::Sender<Option<Ringing>>,
    snoozed: watch::Sender<Option<SnoozeEnd>>,
}

impl Knob {
    fn new() -> Self {
        let (turns_tx, turns) = mpsc::channel(4);
        let (to_lms, lms) = mpsc::channel(1);
        let bridge = counting().0;
        let activity = Arc::<Activity>::default();
        let taken = Arc::<AtomicBool>::default();
        let (mut ring, of, _) = ring_knob(KnobOf::Music);
        let (ringing, rings) = watch::channel(None);
        let (snoozed, snoozes) = watch::channel(None);
        ring.alarm = Alarm {
            ringing: rings,
            snoozed: snoozes,
        };
        let hear = Box::new(knob_to(
            turns_tx,
            to_lms,
            activity.clone(),
            taken.clone(),
            bridge.clone(),
            ring,
        ));
        Self {
            hear,
            turns,
            lms,
            bridge,
            activity,
            taken,
            of,
            ringing,
            snoozed,
        }
    }

    fn button(&mut self, id: ButtonId, pressed: bool) {
        (self.hear)(&HalEvent::Button { id, pressed });
    }

    fn press(&mut self) {
        self.button(ButtonId::KnobButton, true);
    }

    fn toggles(&mut self) -> usize {
        std::iter::from_fn(|| self.lms.try_recv().ok())
            .inspect(|sent| assert!(matches!(sent, ToLms::Toggle(_))))
            .count()
    }

    /// Nothing went anywhere since the last look.
    fn assert_idle(&mut self) {
        assert_eq!(self.bridge.take(), []);
        assert_eq!(self.toggles(), 0);
        assert!(self.turns.try_recv().is_err());
    }
}

#[test]
fn a_press_acts_once_when_the_knob_goes_down_on_every_page() {
    let mut knob = Knob::new();
    for taken in [false, true] {
        knob.taken.store(taken, Relaxed);
        knob.press();
        assert_eq!(knob.bridge.take(), [UiUpdate::PlayPause], "taken: {taken}");
        knob.assert_idle();
        knob.button(ButtonId::KnobButton, false);
        knob.assert_idle();
    }
}

#[test]
fn no_other_button_plays_or_pauses() {
    let mut knob = Knob::new();
    for id in [ButtonId::Snooze, ButtonId::Standby] {
        knob.button(id, true);
        knob.assert_idle();
    }
}

#[test]
fn the_press_that_lights_the_screen_does_nothing_else() {
    let mut knob = Knob::new();
    knob.activity.wakes.store(true, Relaxed);
    knob.press();
    knob.assert_idle();
    knob.activity.wakes.store(false, Relaxed);
    knob.press();
    assert_eq!(knob.bridge.take(), [UiUpdate::PlayPause]);
}

#[test]
fn a_press_from_the_ring_to_the_end_of_the_alarm_is_a_touch_and_no_more() {
    for screen in [true, false] {
        let mut knob = Knob::new();
        if !screen {
            knob.activity.no_screen();
        }
        let end = SnoozeEnd { hour: 6, minute: 9 };
        for (of, rings, snoozed) in [
            (KnobOf::Ring, Some(rung("1")), None),
            (KnobOf::ServerRing, Some(rung("1")), None),
            (KnobOf::Music, None, Some(end)),
            (KnobOf::Ring, Some(rung("1")), None),
        ] {
            knob.of.send_replace(of);
            knob.ringing.send_replace(rings);
            knob.snoozed.send_replace(snoozed);
            let uses = knob.activity.uses.load(Relaxed);
            knob.press();
            knob.assert_idle();
            assert_eq!(knob.activity.uses.load(Relaxed), uses + 1);
        }
        knob.of.send_replace(KnobOf::Music);
        knob.ringing.send_replace(None);
        knob.press();
        assert_eq!(knob.bridge.take().len() + knob.toggles(), 1, "ended");
    }
}

#[test]
fn without_a_screen_a_press_goes_to_the_controller() {
    let mut knob = Knob::new();
    knob.activity.no_screen();
    // Nothing lights, whatever the night says.
    knob.activity.wakes.store(true, Relaxed);
    knob.press();
    assert_eq!(knob.toggles(), 1);
    knob.assert_idle();
    knob.press();
    knob.press();
    assert_eq!(knob.toggles(), 1, "a full queue drops the press");
    knob.assert_idle();
}
