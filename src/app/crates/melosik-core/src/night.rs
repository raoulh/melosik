//! When the screen shows the night Clock, and how bright it is. No clock, sensor or screen
//! here: every call brings the time since the start of the app.
//! Contract: docs/software/ui.md, "Night mode".

use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NightRules {
    /// It gets dark at or below this reading, light at or above the next one. In between, the
    /// reading says nothing: that gap absorbs its noise.
    pub dark_lux: f32,
    pub light_lux: f32,
    /// A hand over the sensor is shorter than this.
    pub hold: Duration,
    /// Without a reading for that long, the time decides.
    pub silence: Duration,
    /// How long a sensor has to give its first reading after the start; zero without a sensor.
    pub first_wait: Duration,
    /// Local minutes since midnight. Equal, they are an empty window.
    pub from: u16,
    pub to: u16,
    pub idle: Duration,
    pub min_percent: u8,
    pub max_percent: u8,
}

/// The day, a touch at night, a ringing alarm.
pub const FULL_PERCENT: u8 = 100;

/// The backlight wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glow {
    pub percent: u8,
    /// Someone is waiting for the screen, or must wake up: no fade.
    pub at_once: bool,
}

/// The finger that stopped the alarm lifts, taps twice, or its button bounces, after the alarm or
/// its snooze ended.
const RING_SETTLE: Duration = Duration::from_secs(1);

/// The noise of the reading must not move the backlight all night.
const LEVEL_NOISE: u8 = 2;

const FADE_DOWN: u8 = 4;
const FADE_UP: u8 = 5;

#[derive(Clone, Debug)]
pub struct Night {
    rules: NightRules,
    /// `None` at start, before a reading or the time has decided.
    night: Option<bool>,
    reading: Option<(Duration, f32)>,
    /// Since when the readings have contradicted `night`.
    opposed: Option<Duration>,
    touched: Option<Duration>,
    ringing: bool,
    /// End of the last ring or snooze.
    answered: Option<Duration>,
    /// Touched less than the idle time ago.
    awake: bool,
    asleep: bool,
    standby: bool,
    snoozed: bool,
    dimmed: u8,
}

impl Night {
    /// Nobody has touched it: a device that restarts at night must not light the room.
    pub fn new(rules: NightRules) -> Self {
        Self {
            rules,
            night: None,
            reading: None,
            opposed: None,
            touched: None,
            ringing: false,
            answered: None,
            awake: false,
            asleep: false,
            standby: false,
            snoozed: false,
            dimmed: rules.min_percent,
        }
    }

    /// The first reading decides at once, there is no change to hold back. After it, only a
    /// reading ends the hold time: a single dark one, however old, proves nothing.
    pub fn light(&mut self, at: Duration, lux: f32) {
        // A driver in trouble may give a NaN, which would stand for "in between" for ever.
        if !lux.is_finite() {
            return;
        }
        // The time decided until now, what opposed the light before is over.
        if self.silent(at) {
            self.opposed = None;
        }
        self.reading = Some((at, lux));
        let (dark, light) = (lux <= self.rules.dark_lux, lux >= self.rules.light_lux);
        let Some(night) = self.night else {
            self.night = (dark || light).then_some(dark);
            return;
        };
        let opposed = if night { light } else { dark };
        if !opposed {
            self.opposed = None;
        } else if at.saturating_sub(*self.opposed.get_or_insert(at)) >= self.rules.hold {
            self.night = Some(!night);
            self.opposed = None;
        }
    }

    /// Whether this touch asks for the player to come on.
    pub fn touch(&mut self, at: Duration) -> bool {
        let settling = self
            .answered
            .is_some_and(|end| at.saturating_sub(end) < RING_SETTLE);
        if self.ringing || settling {
            return false;
        }
        self.touched = Some(at);
        self.off()
    }

    pub fn ring(&mut self, at: Duration, ringing: bool) {
        if self.ringing && !ringing {
            self.answered = Some(at);
        }
        self.ringing = ringing;
    }

    /// The touches made before the power went off do not hold the Clock back.
    pub fn standby(&mut self, on: bool) {
        if on && !self.standby {
            self.touched = None;
        }
        self.standby = on;
    }

    pub fn snooze(&mut self, at: Duration, on: bool) {
        if self.snoozed && !on {
            self.answered = Some(at);
        }
        self.snoozed = on;
    }

    /// The player is off. A snooze comes first: a touch must find its Stop key, and turning the
    /// player on would end the alarm in LMS.
    pub fn off(&self) -> bool {
        self.standby && !self.snoozed
    }

    /// To call after every event and at least every second: `minute` is the local time, in
    /// minutes since midnight.
    pub fn update(&mut self, at: Duration, minute: u16) {
        let by_time = self.in_window(minute);
        let undecided = self.night.is_none();
        let waiting = undecided && self.reading.is_none() && at < self.rules.first_wait;
        // A first reading between the two thresholds leaves the choice to the time.
        if (undecided || self.silent(at)) && !waiting {
            self.night = Some(by_time);
        }
        let used = self
            .touched
            .is_some_and(|last| at.saturating_sub(last) < self.rules.idle);
        // Off, a touch lights the screen through the player it turns on.
        self.awake = used && !self.off();
        // Undecided, the screen already has something to show: what the time says.
        self.asleep = self.night.unwrap_or(by_time) && !self.awake;
        let wanted = self.wanted(at);
        let edge = [self.rules.min_percent, self.rules.max_percent].contains(&wanted);
        if edge || wanted.abs_diff(self.dimmed) >= LEVEL_NOISE {
            self.dimmed = wanted;
        }
    }

    /// The night Clock is on, under the alarm screen if an alarm rings.
    pub fn asleep(&self) -> bool {
        self.asleep
    }

    /// Nothing but a Clock is shown: the night one when asleep, the day one in standby by day.
    pub fn at_rest(&self) -> bool {
        self.asleep || (self.standby && !self.awake)
    }

    /// The next touch or turn of the knob is spent on lighting the screen, or on turning the
    /// player on.
    pub fn wakes_on_touch(&self) -> bool {
        (self.asleep || self.off()) && !self.ringing
    }

    /// `None` at start, before anything has decided between day and night.
    pub fn night(&self) -> Option<bool> {
        self.night
    }

    /// `None` leaves the backlight as it is: nothing has decided yet.
    pub fn glow(&self) -> Option<Glow> {
        let at_once = self.ringing || self.awake;
        if self.night.is_none() && !at_once {
            return None;
        }
        let percent = if self.asleep && !self.ringing {
            self.dimmed
        } else {
            FULL_PERCENT
        };
        Some(Glow { percent, at_once })
    }

    fn silent(&self, at: Duration) -> bool {
        self.reading
            .is_none_or(|(read, _)| at.saturating_sub(read) >= self.rules.silence)
    }

    fn in_window(&self, minute: u16) -> bool {
        let (from, to) = (self.rules.from, self.rules.to);
        if from <= to {
            (from..to).contains(&minute)
        } else {
            minute >= from || minute < to
        }
    }

    /// Without a sensor nothing says that the room is not dark: the lowest level.
    fn wanted(&self, at: Duration) -> u8 {
        let (min, max) = (self.rules.min_percent, self.rules.max_percent);
        let lux = match self.reading {
            Some((_, lux)) if !self.silent(at) => lux,
            _ => return min,
        };
        let share = (lux / self.rules.light_lux).clamp(0.0, 1.0);
        min + (f32::from(max.saturating_sub(min)) * share).round() as u8
    }
}

/// The next level on the way to `glow`.
pub fn fade(now: u8, glow: Glow) -> u8 {
    if glow.at_once {
        glow.percent
    } else {
        glow.percent
            .clamp(now.saturating_sub(FADE_DOWN), now.saturating_add(FADE_UP))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: NightRules = NightRules {
        dark_lux: 2.0,
        light_lux: 6.0,
        hold: Duration::from_secs(30),
        silence: Duration::from_secs(60),
        first_wait: Duration::from_secs(3),
        from: 22 * 60,
        to: 7 * 60,
        idle: Duration::from_secs(60),
        min_percent: 5,
        max_percent: 20,
    };
    const NOON: u16 = 12 * 60;
    const MIDNIGHT: u16 = 0;

    /// One second at a time, as the app does.
    struct Sim {
        night: Night,
        now: u64,
        minute: u16,
        changes: Vec<(u64, Option<bool>)>,
    }

    impl Sim {
        fn new(minute: u16) -> Self {
            Self {
                night: Night::new(RULES),
                now: 0,
                minute,
                changes: Vec::new(),
            }
        }

        fn at(&self) -> Duration {
            Duration::from_secs(self.now)
        }

        fn run(&mut self, seconds: u64, lux: impl Fn(u64) -> Option<f32>) {
            for i in 0..seconds {
                self.now += 1;
                let before = self.night.night;
                if let Some(lux) = lux(i) {
                    self.night.light(self.at(), lux);
                }
                self.night.update(self.at(), self.minute);
                if self.night.night != before {
                    self.changes.push((self.now, self.night.night));
                }
            }
        }

        fn lux(&mut self, seconds: u64, lux: f32) {
            self.run(seconds, |_| Some(lux));
        }

        fn update(&mut self) {
            self.night.update(self.at(), self.minute);
        }

        fn touch(&mut self) {
            self.night.touch(self.at());
            self.update();
        }

        fn ring(&mut self, on: bool) {
            self.night.ring(self.at(), on);
            self.update();
        }

        fn percent(&self) -> u8 {
            self.night.glow().unwrap().percent
        }

        fn asleep() -> Self {
            let mut sim = Sim::new(NOON);
            sim.lux(1, 0.0);
            assert!(sim.night.asleep());
            sim
        }
    }

    fn full(at_once: bool) -> Option<Glow> {
        Some(Glow {
            percent: FULL_PERCENT,
            at_once,
        })
    }

    fn dim(percent: u8) -> Option<Glow> {
        Some(Glow {
            percent,
            at_once: false,
        })
    }

    #[test]
    fn the_first_reading_decides_at_once() {
        for (lux, minute, night) in [
            (0.0, NOON, true),
            (RULES.dark_lux, NOON, true),
            (4.0, NOON, false),
            (4.0, MIDNIGHT, true),
            (RULES.light_lux, MIDNIGHT, false),
            (80.0, MIDNIGHT, false),
        ] {
            let mut sim = Sim::new(minute);
            sim.lux(1, lux);
            assert_eq!(sim.changes, [(1, Some(night))], "{lux} lux at {minute}");
            assert_eq!(sim.night.asleep(), night);
            assert_eq!(sim.night.glow().unwrap().percent < FULL_PERCENT, night);
        }
    }

    #[test]
    fn a_first_reading_is_waited_for_a_moment_and_the_backlight_is_left_alone() {
        for (minute, night) in [(NOON, false), (MIDNIGHT, true)] {
            let mut sim = Sim::new(minute);
            sim.run(2, |_| None);
            assert_eq!((sim.night.night(), sim.night.glow()), (None, None));
            assert_eq!(
                sim.night.asleep(),
                night,
                "the Clock of that time meanwhile"
            );
            sim.run(1, |_| None);
            assert_eq!(sim.changes, [(3, Some(night))]);
            assert!(sim.night.glow().is_some());
        }
    }

    #[test]
    fn a_first_reading_after_the_time_decided_is_a_change_like_another() {
        let mut sim = Sim::new(MIDNIGHT);
        sim.run(10, |_| None);
        sim.lux(31, 80.0);
        assert_eq!(sim.changes, [(3, Some(true)), (41, Some(false))]);
    }

    #[test]
    fn a_touch_or_a_ring_lights_the_screen_before_anything_has_decided() {
        let mut sim = Sim::new(MIDNIGHT);
        sim.touch();
        assert_eq!(sim.night.glow(), full(true));
        assert!(!sim.night.asleep());
        let mut sim = Sim::new(MIDNIGHT);
        sim.ring(true);
        assert_eq!(sim.night.glow(), full(true));
        sim.ring(false);
        assert_eq!(sim.night.glow(), None);
    }

    #[test]
    fn lights_on_then_off_are_one_change_each() {
        let mut sim = Sim::new(NOON);
        sim.lux(100, 80.0);
        assert_eq!(sim.changes, [(1, Some(false))], "a lit room by day");
        sim.lux(100, 0.5);
        sim.lux(100, 12.0);
        sim.lux(100, 0.5);
        assert_eq!(
            sim.changes[1..],
            [(131, Some(true)), (231, Some(false)), (331, Some(true))]
        );
    }

    #[test]
    fn a_reading_around_a_threshold_does_not_blink() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 80.0);
        let near = |t: f32| {
            move |i: u64| {
                Some(if i.is_multiple_of(2) {
                    t - 0.3
                } else {
                    t + 0.3
                })
            }
        };
        sim.run(600, near(RULES.dark_lux));
        assert_eq!(sim.changes.len(), 1, "never dark for the hold time");
        sim.lux(31, 0.0);
        assert_eq!(sim.changes.len(), 2);
        sim.run(600, near(RULES.dark_lux));
        sim.run(600, near(RULES.light_lux));
        assert_eq!(sim.changes.len(), 2, "never light for the hold time");
    }

    #[test]
    fn the_thresholds_themselves_count() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 80.0);
        sim.lux(31, RULES.dark_lux);
        assert_eq!(sim.night.night(), Some(true));
        sim.lux(31, RULES.light_lux);
        assert_eq!(sim.night.night(), Some(false));
    }

    #[test]
    fn a_hand_over_the_sensor_changes_nothing() {
        let mut sim = Sim::new(NOON);
        for _ in 0..5 {
            sim.lux(1, 40.0);
            sim.lux(29, 0.0);
        }
        assert_eq!(sim.changes, [(1, Some(false))]);
    }

    #[test]
    fn one_reading_does_not_hold_by_itself() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 40.0);
        sim.lux(1, 0.0);
        sim.run(40, |_| None);
        assert_eq!(sim.changes.len(), 1);
        sim.lux(1, 0.0);
        assert_eq!(sim.changes[1..], [(43, Some(true))]);
    }

    #[test]
    fn without_a_sensor_the_window_decides_at_once_and_goes_across_midnight() {
        let night = |minute: u16| {
            let mut n = Night::new(NightRules {
                first_wait: Duration::ZERO,
                ..RULES
            });
            n.update(Duration::ZERO, minute);
            n.night().unwrap()
        };
        assert!(!night(21 * 60 + 59));
        assert!(night(22 * 60));
        assert!(night(MIDNIGHT));
        assert!(night(6 * 60 + 59));
        assert!(!night(7 * 60));
    }

    #[test]
    fn a_window_inside_a_day_and_an_empty_one() {
        let night = |from: u16, to: u16, minute: u16| {
            let mut n = Night::new(NightRules { from, to, ..RULES });
            n.update(RULES.first_wait, minute);
            n.night().unwrap()
        };
        assert_eq!(
            [59, 60, 419, 420].map(|m| night(60, 420, m)),
            [false, true, true, false]
        );
        assert!(!night(420, 420, 420));
        assert!(!night(420, 420, 419));
    }

    #[test]
    fn a_silent_sensor_falls_back_to_the_time_and_comes_back() {
        let mut sim = Sim::new(MIDNIGHT);
        sim.lux(100, 50.0);
        assert_eq!(sim.night.night(), Some(false), "lit at midnight");
        sim.run(59, |_| None);
        assert_eq!(sim.night.night(), Some(false), "a few readings missed");
        sim.run(1, |_| None);
        assert_eq!(sim.night.night(), Some(true), "the time says night");
        sim.lux(30, 50.0);
        assert_eq!(sim.night.night(), Some(true), "back, but held");
        sim.lux(1, 50.0);
        assert_eq!(sim.night.night(), Some(false), "the light decides again");
    }

    #[test]
    fn what_opposed_before_a_silence_does_not_count_after_it() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 40.0);
        sim.lux(20, 0.0);
        sim.run(60, |_| None);
        sim.lux(1, 0.0);
        assert_eq!(sim.night.night(), Some(false));
        sim.lux(30, 0.0);
        assert_eq!(sim.night.night(), Some(true));
    }

    #[test]
    fn a_reading_that_is_not_a_number_is_a_missing_one() {
        let mut sim = Sim::new(MIDNIGHT);
        sim.lux(100, 50.0);
        sim.lux(60, f32::NAN);
        assert_eq!(sim.night.night(), Some(true), "the time decides");
    }

    #[test]
    fn the_screen_starts_asleep_and_a_touch_wakes_it_for_the_delay() {
        let mut sim = Sim::new(MIDNIGHT);
        sim.run(3, |_| None);
        assert!(sim.night.asleep() && sim.night.wakes_on_touch());
        assert_eq!(sim.night.glow(), dim(5));
        sim.touch();
        assert!(!sim.night.asleep() && !sim.night.wakes_on_touch());
        assert_eq!(sim.night.glow(), full(true));
        sim.run(59, |_| None);
        assert!(!sim.night.asleep());
        sim.run(1, |_| None);
        assert!(sim.night.asleep());
        assert_eq!(sim.night.glow(), dim(5));
    }

    #[test]
    fn a_screen_never_sleeps_by_day() {
        let mut sim = Sim::new(NOON);
        sim.run(10_000, |_| None);
        assert!(!sim.night.asleep());
        assert_eq!(sim.night.glow(), full(false), "nobody asked for it");
    }

    #[test]
    fn an_alarm_lights_the_screen_and_the_night_comes_back() {
        let mut sim = Sim::asleep();
        sim.ring(true);
        assert_eq!(sim.night.glow(), full(true));
        assert!(!sim.night.wakes_on_touch(), "Snooze must work at once");
        sim.lux(5, 0.0);
        sim.touch();
        sim.ring(false);
        sim.touch();
        assert!(sim.night.asleep(), "the finger that stopped it lifts");
        assert_eq!(sim.night.glow(), dim(5));
        sim.lux(1, 0.0);
        sim.touch();
        assert!(!sim.night.asleep(), "a touch of its own");
    }

    #[test]
    fn an_alarm_lights_a_screen_by_day_too() {
        let mut sim = Sim::new(NOON);
        sim.run(3, |_| None);
        sim.ring(true);
        assert_eq!(sim.night.glow(), full(true));
        sim.ring(false);
        assert_eq!(sim.night.glow(), full(false));
        assert!(!sim.night.asleep());
    }

    #[test]
    fn the_night_level_follows_the_light_between_its_bounds() {
        let mut sim = Sim::asleep();
        assert_eq!(sim.percent(), 5);
        sim.lux(1, 2.0);
        assert_eq!(sim.percent(), 10);
        sim.lux(1, 2.4);
        assert_eq!(sim.percent(), 10, "one point is noise");
        sim.lux(1, 2.8);
        assert_eq!(sim.percent(), 12);
        sim.lux(1, 900.0);
        assert_eq!(sim.percent(), 20, "the cap, during the hold time");
        sim.lux(1, 5.6);
        assert_eq!(sim.percent(), 20, "one point is noise");
        sim.lux(1, 0.4);
        assert_eq!(sim.percent(), 6);
        sim.lux(1, 0.0);
        assert_eq!(sim.percent(), 5, "the lowest level is always reached");
    }

    #[test]
    fn a_fade_goes_by_small_steps_unless_someone_waits() {
        let to = |now, percent, at_once| fade(now, Glow { percent, at_once });
        assert_eq!(to(100, 5, false), 96);
        assert_eq!(to(7, 5, false), 5);
        assert_eq!(to(5, 20, false), 10);
        assert_eq!(to(18, 20, false), 20);
        assert_eq!(to(2, 0, false), 0);
        assert_eq!(to(5, 100, false), 10);
        assert_eq!(to(5, 100, true), 100);
        assert_eq!(to(20, 20, false), 20);
    }

    #[test]
    fn standby_by_day_is_the_day_clock_at_the_level_of_the_day() {
        let mut sim = Sim::new(NOON);
        sim.lux(5, 900.0);
        assert!(!sim.night.at_rest());
        sim.night.standby(true);
        sim.update();
        assert!(sim.night.at_rest() && !sim.night.asleep());
        assert_eq!(sim.night.glow(), full(false));
        assert!(sim.night.wakes_on_touch(), "it only turns the player on");
        sim.night.standby(false);
        sim.update();
        assert!(!sim.night.at_rest() && !sim.night.wakes_on_touch());
    }

    #[test]
    fn standby_at_night_does_not_wait_for_the_idle_time() {
        let mut sim = Sim::asleep();
        sim.touch();
        assert!(!sim.night.at_rest());
        sim.night.standby(true);
        sim.update();
        assert!(sim.night.at_rest() && sim.night.asleep());
        assert_eq!(sim.night.glow(), dim(5));
        assert!(sim.night.wakes_on_touch());
    }

    #[test]
    fn a_touch_while_off_asks_for_the_player_and_shows_it_once_on() {
        for (minute, lux) in [(NOON, 900.0), (MIDNIGHT, 0.0)] {
            let mut sim = Sim::new(minute);
            sim.lux(1, lux);
            assert!(!sim.night.touch(sim.at()), "on, it asks for nothing");
            sim.night.standby(true);
            sim.lux(5, lux);
            assert!(sim.night.touch(sim.at()));
            sim.update();
            assert!(sim.night.off() && sim.night.at_rest());
            assert_eq!(sim.night.asleep(), minute == MIDNIGHT);
            sim.night.standby(false);
            sim.update();
            assert!(!sim.night.at_rest() && !sim.night.wakes_on_touch());
            assert_eq!(sim.night.glow(), full(true));
            assert!(!sim.night.touch(sim.at()), "the rest of the burst");
        }
    }

    #[test]
    fn a_touch_during_a_snooze_leaves_the_player_off_and_its_clock_for_the_idle_time() {
        for (minute, lux) in [(NOON, 900.0), (MIDNIGHT, 0.0)] {
            let mut sim = Sim::new(minute);
            sim.lux(1, lux);
            sim.night.standby(true);
            sim.night.snooze(sim.at(), true);
            sim.lux(5, lux);
            assert!(sim.night.at_rest() && !sim.night.off());
            assert_eq!(sim.night.wakes_on_touch(), minute == MIDNIGHT);
            assert!(!sim.night.touch(sim.at()));
            sim.update();
            assert!(!sim.night.at_rest() && !sim.night.asleep());
            sim.night.standby(true);
            sim.lux(59, lux);
            assert!(!sim.night.at_rest(), "said again, it changes nothing");
            sim.lux(1, lux);
            assert!(sim.night.at_rest());
            assert_eq!(sim.night.asleep(), minute == MIDNIGHT);
        }
    }

    #[test]
    fn the_end_of_a_snooze_shows_the_player_off_at_once() {
        let mut sim = Sim::new(NOON);
        sim.night.standby(true);
        sim.night.snooze(sim.at(), true);
        sim.lux(1, 900.0);
        sim.touch();
        assert!(!sim.night.at_rest());
        sim.night.snooze(sim.at(), false);
        sim.update();
        assert!(sim.night.off() && sim.night.at_rest() && sim.night.wakes_on_touch());
    }

    #[test]
    fn the_finger_that_stopped_the_alarm_does_not_turn_the_player_on() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 900.0);
        sim.night.standby(true);
        sim.ring(true);
        assert!(!sim.night.touch(sim.at()));
        sim.ring(false);
        assert!(!sim.night.touch(sim.at()));
        sim.lux(1, 900.0);
        assert!(sim.night.touch(sim.at()));
    }

    #[test]
    fn a_second_tap_on_stop_during_a_snooze_does_not_turn_the_player_on() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 900.0);
        sim.night.standby(true);
        sim.night.snooze(sim.at(), true);
        assert!(!sim.night.touch(sim.at()));
        sim.night.snooze(sim.at(), false);
        assert!(!sim.night.touch(sim.at()));
        sim.night.snooze(sim.at(), false);
        sim.lux(1, 900.0);
        sim.night.snooze(sim.at(), false);
        assert!(sim.night.touch(sim.at()), "a touch of its own");
    }

    #[test]
    fn a_snooze_that_rings_again_leaves_no_wait_to_its_end() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 900.0);
        sim.night.standby(true);
        sim.night.snooze(sim.at(), true);
        sim.ring(true);
        sim.night.snooze(sim.at(), false);
        assert_eq!(sim.night.glow(), full(true));
        assert!(!sim.night.wakes_on_touch(), "Snooze must work at once");
        sim.night.snooze(sim.at(), true);
        sim.ring(false);
        sim.lux(1, 900.0);
        assert!(!sim.night.touch(sim.at()));
        sim.update();
        assert!(!sim.night.at_rest(), "the touch shows the Stop key");
    }

    #[test]
    fn the_clock_of_standby_follows_the_night() {
        let mut sim = Sim::new(21 * 60 + 59);
        sim.night.standby(true);
        sim.run(5, |_| None);
        assert!(sim.night.at_rest() && !sim.night.asleep());
        sim.minute = 22 * 60;
        sim.run(1, |_| None);
        assert!(sim.night.at_rest() && sim.night.asleep());
        sim.minute = 7 * 60;
        sim.run(1, |_| None);
        assert!(sim.night.at_rest() && !sim.night.asleep());
    }

    #[test]
    fn a_ring_in_standby_lights_the_screen_and_standby_comes_back() {
        for (minute, after) in [(NOON, full(false)), (MIDNIGHT, dim(5))] {
            let mut sim = Sim::new(minute);
            sim.run(4, |_| None);
            sim.night.standby(true);
            sim.update();
            sim.ring(true);
            assert_eq!(sim.night.glow(), full(true));
            assert!(!sim.night.wakes_on_touch());
            sim.touch();
            sim.ring(false);
            assert!(sim.night.at_rest());
            assert_eq!(sim.night.glow(), after);
        }
    }

    #[test]
    fn leaving_standby_keeps_the_touch_that_asked_for_it() {
        let mut sim = Sim::asleep();
        sim.night.standby(true);
        sim.lux(5, 0.0);
        sim.touch();
        sim.night.standby(false);
        sim.lux(30, 0.0);
        assert!(!sim.night.at_rest());
        sim.lux(30, 0.0);
        assert!(sim.night.asleep());
    }
}
