//! Front panel: three buttons and the volume encoder, turned into HID reports.

use crate::hid::{self, KEY_PUSH, KEY_SNOOZE, KEY_STANDBY, Report};

/// At the 60 turns per minute the PEC11R is rated for, two edges are about 20 ms apart: this
/// leaves room for turns well above it.
pub const SAMPLE_US: u64 = 1000;

/// A button changes state once this many more samples contradict it than confirm it: a worn
/// contact that opens now and then during a press only delays it. The Bourns datasheet gives no
/// bounce for the push switch; not yet checked on the board.
pub const DEBOUNCE_SAMPLES: u8 = 20;

/// Dial steps sent for one detent of the encoder.
pub const STEPS_PER_DETENT: i16 = 1;

/// Contacts read at one sample, true when closed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Contacts {
    pub a: bool,
    pub b: bool,
    pub push: bool,
    pub snooze: bool,
    pub standby: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    /// Closed, or not read yet: nothing is sent before it has been seen open.
    Ignored,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug)]
struct Button {
    key: Key,
    against: u8,
}

impl Button {
    const fn new() -> Self {
        Self {
            key: Key::Ignored,
            against: 0,
        }
    }

    fn sample(&mut self, closed: bool) {
        let next = match (self.key, closed) {
            (Key::Up, true) => Key::Down,
            (Key::Ignored | Key::Down, false) => Key::Up,
            _ => {
                self.against = self.against.saturating_sub(1);
                return;
            }
        };
        self.against += 1;
        if self.against == DEBOUNCE_SAMPLES {
            self.key = next;
            self.against = 0;
        }
    }

    fn ignore_press(&mut self) {
        if self.key == Key::Down {
            self.key = Key::Ignored;
        }
    }
}

/// The PEC11R with 24 detents and 12 pulses rests with both contacts open, then both closed,
/// in turn (quadrature table of the Bourns datasheet). A step is a rest position reached from
/// the other one, so a bounce or a half detent that comes back gives nothing.
#[derive(Clone, Copy, Debug)]
struct Knob {
    a: bool,
    b: bool,
    rest: Option<bool>,
}

impl Knob {
    const fn new() -> Self {
        Self {
            a: false,
            b: false,
            rest: None,
        }
    }

    /// Positive for a clockwise detent, where A changes before B.
    fn sample(&mut self, a: bool, b: bool) -> i16 {
        let moved = (a != self.a, b != self.b);
        (self.a, self.b) = (a, b);
        if a != b || self.rest == Some(a) {
            return 0;
        }
        match (self.rest.replace(a), moved) {
            (Some(_), (false, true)) => STEPS_PER_DETENT,
            (Some(_), (true, false)) => -STEPS_PER_DETENT,
            // First rest position, or both contacts changed since the last sample: the
            // direction is unknown.
            _ => 0,
        }
    }
}

/// Owns the state of the controls and of what the host was told.
#[derive(Clone, Debug)]
pub struct Panel {
    push: Button,
    snooze: Button,
    standby: Button,
    knob: Knob,
    steps: i16,
    sent: u8,
    /// Keys that changed since the last report: a press and its release both reach a host
    /// that polls late.
    changed: u8,
    host: bool,
    announce: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl Panel {
    pub const fn new() -> Self {
        Self {
            push: Button::new(),
            snooze: Button::new(),
            standby: Button::new(),
            knob: Knob::new(),
            steps: 0,
            sent: 0,
            changed: 0,
            host: false,
            announce: false,
        }
    }

    /// To call every `SAMPLE_US`. `host` is true while a host has the bridge configured and
    /// awake. Returns whether a report is waiting.
    pub fn sample(&mut self, contacts: Contacts, host: bool) -> bool {
        let before = self.keys();
        self.push.sample(contacts.push);
        self.snooze.sample(contacts.snooze);
        self.standby.sample(contacts.standby);
        let steps = self.knob.sample(contacts.a, contacts.b);
        if host {
            self.changed |= before ^ self.keys();
            self.steps = self.steps.saturating_add(steps);
            // A host that wakes up may still hold a key it saw pressed.
            self.announce |= !self.host;
        } else {
            self.push.ignore_press();
            self.snooze.ignore_press();
            self.standby.ignore_press();
            (self.steps, self.sent, self.changed) = (0, 0, 0);
            self.announce = false;
        }
        self.host = host;
        self.announce || self.changed != 0 || self.steps != 0
    }

    /// Offers the next report to `write`, which tells whether it took it. A report refused is
    /// built again at the next call: it never outlives the host it was meant for.
    pub fn offer(&mut self, write: impl FnOnce(&Report) -> bool) {
        let before = self.clone();
        if let Some(report) = self.take()
            && !write(&report)
        {
            *self = before;
        }
    }

    fn take(&mut self) -> Option<Report> {
        if !self.announce && self.changed == 0 && self.steps == 0 {
            return None;
        }
        self.announce = false;
        self.sent ^= self.changed;
        self.changed = self.sent ^ self.keys();
        Some(hid::report(self.sent, &mut self.steps))
    }

    fn keys(&self) -> u8 {
        [
            (&self.push, KEY_PUSH),
            (&self.snooze, KEY_SNOOZE),
            (&self.standby, KEY_STANDBY),
        ]
        .iter()
        .filter(|(button, _)| button.key == Key::Down)
        .fold(0, |keys, (_, bit)| keys | bit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: Contacts = Contacts {
        a: false,
        b: false,
        push: false,
        snooze: false,
        standby: false,
    };
    const SNOOZE: Contacts = Contacts {
        snooze: true,
        ..OPEN
    };

    /// Clockwise from both contacts open, two detents.
    const CLOCKWISE: [(bool, bool); 4] =
        [(true, false), (true, true), (false, true), (false, false)];
    const COUNTER: [(bool, bool); 4] = [(false, true), (true, true), (true, false), (false, false)];

    fn drain(panel: &mut Panel) -> Vec<Report> {
        std::iter::from_fn(|| panel.take()).collect()
    }

    fn hold(panel: &mut Panel, contacts: Contacts, samples: u32) -> Vec<Report> {
        let mut out = Vec::new();
        for _ in 0..samples {
            if panel.sample(contacts, true) {
                out.extend(drain(panel));
            }
            assert_eq!(panel.take(), None);
        }
        out
    }

    /// Feeds the encoder contacts, one pair per sample, and returns the steps sent.
    fn turn(panel: &mut Panel, contacts: &[(bool, bool)]) -> Vec<i8> {
        contacts
            .iter()
            .flat_map(|&(a, b)| hold(panel, Contacts { a, b, ..OPEN }, 1))
            .map(|[keys, dial]| {
                assert_eq!(keys, 0);
                dial as i8
            })
            .collect()
    }

    /// Host present, every button seen open.
    fn ready() -> Panel {
        let mut panel = Panel::default();
        assert_eq!(hold(&mut panel, OPEN, 50), [[0, 0]]);
        panel
    }

    #[test]
    fn each_button_sends_its_key() {
        let cases = [
            (Contacts { push: true, ..OPEN }, KEY_PUSH),
            (SNOOZE, KEY_SNOOZE),
            (
                Contacts {
                    standby: true,
                    ..OPEN
                },
                KEY_STANDBY,
            ),
        ];
        for (contacts, key) in cases {
            let mut panel = ready();
            assert_eq!(hold(&mut panel, contacts, 500), [[key, 0]]);
            assert_eq!(hold(&mut panel, OPEN, 500), [[0, 0]]);
        }
    }

    #[test]
    fn two_buttons_are_held_together() {
        let mut panel = ready();
        let both = Contacts {
            push: true,
            ..SNOOZE
        };
        assert_eq!(hold(&mut panel, SNOOZE, 30), [[KEY_SNOOZE, 0]]);
        assert_eq!(hold(&mut panel, both, 30), [[KEY_SNOOZE | KEY_PUSH, 0]]);
        assert_eq!(hold(&mut panel, SNOOZE, 30), [[KEY_SNOOZE, 0]]);
    }

    #[test]
    fn a_bounce_gives_one_press_and_one_release() {
        let mut panel = ready();
        let mut out = Vec::new();
        for (contacts, samples) in [
            (SNOOZE, 1),
            (OPEN, 2),
            (SNOOZE, 3),
            (OPEN, 1),
            (SNOOZE, 200),
            (OPEN, 2),
            (SNOOZE, 1),
            (OPEN, 200),
        ] {
            out.extend(hold(&mut panel, contacts, samples));
        }
        assert_eq!(out, [[KEY_SNOOZE, 0], [0, 0]]);
    }

    #[test]
    fn a_level_counts_after_the_debounce_time() {
        let mut panel = ready();
        let short = u32::from(DEBOUNCE_SAMPLES) - 1;
        for (contacts, report) in [(SNOOZE, [KEY_SNOOZE, 0]), (OPEN, [0, 0])] {
            assert_eq!(hold(&mut panel, contacts, short), [] as [Report; 0]);
            assert_eq!(hold(&mut panel, contacts, 1), [report]);
        }
    }

    #[test]
    fn a_short_press_leaves_nothing_to_the_next_one() {
        let mut panel = ready();
        let short = u32::from(DEBOUNCE_SAMPLES) - 1;
        for _ in 0..3 {
            assert_eq!(hold(&mut panel, SNOOZE, short), [] as [Report; 0]);
            assert_eq!(hold(&mut panel, OPEN, short), [] as [Report; 0]);
        }
        // Open far longer than the count went up: it stops at zero.
        assert_eq!(hold(&mut panel, OPEN, 500), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, SNOOZE, short), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, SNOOZE, 1), [[KEY_SNOOZE, 0]]);
    }

    #[test]
    fn an_opening_takes_back_one_sample() {
        let mut panel = ready();
        let short = u32::from(DEBOUNCE_SAMPLES) - 1;
        assert_eq!(hold(&mut panel, SNOOZE, short), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, OPEN, 1), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, SNOOZE, 1), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, SNOOZE, 1), [[KEY_SNOOZE, 0]]);
    }

    /// `rare` once every ten samples, `usual` the rest of the time.
    fn flicker(panel: &mut Panel, usual: Contacts, rare: Contacts, samples: u32) -> Vec<Report> {
        (1..=samples)
            .flat_map(|n| hold(panel, if n % 10 == 0 { rare } else { usual }, 1))
            .collect()
    }

    #[test]
    fn a_contact_that_opens_during_the_press_gives_one_press() {
        let mut panel = ready();
        // 9 closed and 1 open leave 8, twice, then 4 closed.
        assert_eq!(flicker(&mut panel, SNOOZE, OPEN, 23), [] as [Report; 0]);
        let mut panel = ready();
        assert_eq!(flicker(&mut panel, SNOOZE, OPEN, 24), [[KEY_SNOOZE, 0]]);
        assert_eq!(flicker(&mut panel, SNOOZE, OPEN, 10_000), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, OPEN, 100), [[0, 0]]);
    }

    #[test]
    fn a_repeated_glitch_gives_no_press() {
        let mut panel = ready();
        assert_eq!(flicker(&mut panel, OPEN, SNOOZE, 10_000), [] as [Report; 0]);
    }

    #[test]
    fn a_release_that_bounces_is_one_release() {
        let mut panel = ready();
        assert_eq!(hold(&mut panel, SNOOZE, 100), [[KEY_SNOOZE, 0]]);
        assert_eq!(flicker(&mut panel, OPEN, SNOOZE, 23), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, OPEN, 1), [[0, 0]]);
        assert_eq!(flicker(&mut panel, OPEN, SNOOZE, 10_000), [] as [Report; 0]);
    }

    #[test]
    fn a_key_held_at_start_is_not_released_by_a_glitch() {
        let mut panel = Panel::new();
        assert_eq!(hold(&mut panel, SNOOZE, 100), [[0, 0]]);
        assert_eq!(flicker(&mut panel, SNOOZE, OPEN, 10_000), [] as [Report; 0]);
        // Released by a contact that bounces, then pressed.
        assert_eq!(flicker(&mut panel, OPEN, SNOOZE, 24), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, SNOOZE, 20), [[KEY_SNOOZE, 0]]);
    }

    #[test]
    fn a_key_held_at_start_waits_for_its_release() {
        let mut panel = Panel::new();
        assert_eq!(hold(&mut panel, SNOOZE, 5000), [[0, 0]]);
        assert_eq!(hold(&mut panel, OPEN, 100), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, SNOOZE, 100), [[KEY_SNOOZE, 0]]);
    }

    #[test]
    fn a_key_held_at_unplug_is_released() {
        let mut panel = ready();
        assert_eq!(hold(&mut panel, SNOOZE, 100), [[KEY_SNOOZE, 0]]);
        for _ in 0..100 {
            assert!(!panel.sample(SNOOZE, false));
            assert_eq!(panel.take(), None);
        }
        // Plugged back, still held.
        assert_eq!(hold(&mut panel, SNOOZE, 100), [[0, 0]]);
        assert_eq!(hold(&mut panel, OPEN, 100), [] as [Report; 0]);
        assert_eq!(hold(&mut panel, SNOOZE, 100), [[KEY_SNOOZE, 0]]);
    }

    #[test]
    fn nothing_done_without_a_host_is_sent_later() {
        let mut panel = ready();
        for (a, b) in CLOCKWISE {
            assert!(!panel.sample(Contacts { a, b, ..SNOOZE }, false));
        }
        for _ in 0..100 {
            assert!(!panel.sample(SNOOZE, false));
        }
        assert_eq!(hold(&mut panel, SNOOZE, 100), [[0, 0]]);
    }

    #[test]
    fn a_report_not_taken_is_dropped_with_the_host() {
        let mut panel = ready();
        for _ in 0..30 {
            panel.sample(SNOOZE, true);
        }
        panel.sample(Contacts { a: true, ..SNOOZE }, true);
        assert!(panel.sample(
            Contacts {
                a: true,
                b: true,
                ..SNOOZE
            },
            true
        ));
        assert!(!panel.sample(OPEN, false));
        assert_eq!(panel.take(), None);
    }

    #[test]
    fn a_report_refused_is_offered_again_with_what_followed() {
        let mut panel = ready();
        hold(&mut panel, Contacts { a: true, ..OPEN }, 1);
        let both = Contacts {
            a: true,
            b: true,
            ..OPEN
        };
        assert!(panel.sample(both, true));
        panel.offer(|report| {
            assert_eq!(report, &[0, 1]);
            false
        });
        assert!(panel.sample(Contacts { b: true, ..OPEN }, true));
        assert!(panel.sample(OPEN, true));
        let mut sent = None;
        panel.offer(|report| {
            sent = Some(*report);
            true
        });
        assert_eq!(sent, Some([0, 2]));
        assert!(!panel.sample(OPEN, true));
    }

    #[test]
    fn a_report_refused_is_dropped_with_the_host() {
        let mut panel = ready();
        for _ in 0..30 {
            panel.sample(SNOOZE, true);
            panel.offer(|_| false);
        }
        assert!(!panel.sample(SNOOZE, false));
        assert_eq!(hold(&mut panel, SNOOZE, 100), [[0, 0]]);
    }

    #[test]
    fn open_contacts_send_no_key() {
        let mut panel = Panel::new();
        assert_eq!(hold(&mut panel, OPEN, 60_000), [[0, 0]]);
    }

    #[test]
    fn a_late_host_sees_the_press_and_the_release() {
        let mut panel = ready();
        for contacts in [SNOOZE, OPEN] {
            for _ in 0..30 {
                panel.sample(contacts, true);
            }
        }
        assert_eq!(drain(&mut panel), [[KEY_SNOOZE, 0], [0, 0]]);
    }

    #[test]
    fn one_detent_is_one_step() {
        let mut panel = ready();
        assert_eq!(turn(&mut panel, &CLOCKWISE), [1, 1]);
        assert_eq!(turn(&mut panel, &COUNTER), [-1, -1]);
    }

    #[test]
    fn a_bouncing_contact_adds_no_step() {
        let mut panel = ready();
        let up = [
            (true, false),
            (false, false),
            (true, false),
            (true, true),
            (true, false),
            (true, true),
        ];
        assert_eq!(turn(&mut panel, &up), [1]);
        let down = [
            (true, false),
            (true, true),
            (true, false),
            (false, false),
            (true, false),
            (false, false),
        ];
        assert_eq!(turn(&mut panel, &down), [-1]);
    }

    #[test]
    fn a_half_detent_that_comes_back_gives_nothing() {
        let mut panel = ready();
        assert_eq!(turn(&mut panel, &[(true, false), (false, false)]), []);
        assert_eq!(turn(&mut panel, &[(false, true), (false, false)]), []);
        assert_eq!(turn(&mut panel, &CLOCKWISE), [1, 1]);
    }

    #[test]
    fn a_turn_back_is_counted_from_the_last_detent() {
        let mut panel = ready();
        let seq = [
            (true, false),
            (true, true),
            (false, true),
            (true, true),
            (true, false),
            (false, false),
        ];
        assert_eq!(turn(&mut panel, &seq), [1, -1]);
    }

    #[test]
    fn a_fast_turn_keeps_every_step_for_a_host_that_polls_late() {
        for (edges, sign) in [(CLOCKWISE, 1), (COUNTER, -1)] {
            let mut panel = ready();
            for _ in 0..75 {
                for (a, b) in edges {
                    panel.sample(Contacts { a, b, ..OPEN }, true);
                }
            }
            let sent: Vec<_> = drain(&mut panel).iter().map(|r| r[1] as i8).collect();
            assert_eq!(sent, [127 * sign, 23 * sign]);
        }
    }

    #[test]
    fn an_edge_missed_does_not_shift_the_next_detents() {
        let mut panel = ready();
        assert_eq!(turn(&mut panel, &[(true, true)]), []);
        assert_eq!(turn(&mut panel, &[(false, true), (false, false)]), [1]);
        assert_eq!(turn(&mut panel, &CLOCKWISE), [1, 1]);
    }

    #[test]
    fn the_position_at_start_gives_no_step() {
        let mut panel = Panel::new();
        let closed = Contacts {
            a: true,
            b: true,
            ..OPEN
        };
        assert_eq!(hold(&mut panel, closed, 50), [[0, 0]]);
        assert_eq!(turn(&mut panel, &[(false, true), (false, false)]), [1]);
        // Started between two detents.
        let mut panel = Panel::new();
        let between = Contacts { a: true, ..OPEN };
        assert_eq!(hold(&mut panel, between, 50), [[0, 0]]);
        assert_eq!(
            turn(&mut panel, &[(true, true), (false, true), (false, false)]),
            [1]
        );
    }
}
