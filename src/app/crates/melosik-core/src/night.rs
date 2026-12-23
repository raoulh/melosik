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
    /// Local minutes since midnight. Equal, they are an empty window.
    pub from: u16,
    pub to: u16,
    pub idle: Duration,
    pub min_percent: u8,
    pub max_percent: u8,
}

/// The day, a touch at night, a ringing alarm.
pub const FULL_PERCENT: u8 = 100;

/// The finger that stopped the alarm lifts, and its button bounces, after the alarm ended.
const RING_SETTLE: Duration = Duration::from_secs(1);

/// The noise of the reading must not move the backlight all night.
const LEVEL_NOISE: u8 = 2;

const FADE_STEP: u8 = 4;

#[derive(Clone, Debug)]
pub struct Night {
    rules: NightRules,
    night: bool,
    reading: Option<(Duration, f32)>,
    /// Since when the readings have contradicted `night`.
    opposed: Option<Duration>,
    touched: Duration,
    ringing: bool,
    rang: Option<Duration>,
    asleep: bool,
    dimmed: u8,
}

impl Night {
    /// Day, as if just touched: the screen of a device that starts is looked at.
    pub fn new(rules: NightRules) -> Self {
        Self {
            rules,
            night: false,
            reading: None,
            opposed: None,
            touched: Duration::ZERO,
            ringing: false,
            rang: None,
            asleep: false,
            dimmed: rules.min_percent,
        }
    }

    /// Only a reading ends the hold time: a single dark one, however old, proves nothing.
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
        let opposed = (lux <= self.rules.dark_lux && !self.night)
            || (lux >= self.rules.light_lux && self.night);
        if !opposed {
            self.opposed = None;
        } else if at.saturating_sub(*self.opposed.get_or_insert(at)) >= self.rules.hold {
            self.night = !self.night;
            self.opposed = None;
        }
    }

    pub fn touch(&mut self, at: Duration) {
        let settling = self
            .rang
            .is_some_and(|end| at.saturating_sub(end) < RING_SETTLE);
        if !self.ringing && !settling {
            self.touched = at;
        }
    }

    pub fn ring(&mut self, at: Duration, ringing: bool) {
        if self.ringing && !ringing {
            self.rang = Some(at);
        }
        self.ringing = ringing;
    }

    /// To call after every event and at least every second: `minute` is the local time, in
    /// minutes since midnight.
    pub fn update(&mut self, at: Duration, minute: u16) {
        if self.silent(at) {
            self.night = self.in_window(minute);
        }
        self.asleep = self.night && at.saturating_sub(self.touched) >= self.rules.idle;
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

    /// The next touch or turn of the knob is spent on lighting the screen.
    pub fn wakes_on_touch(&self) -> bool {
        self.asleep && !self.ringing
    }

    /// The backlight wanted, in percent.
    pub fn percent(&self) -> u8 {
        if self.asleep && !self.ringing {
            self.dimmed
        } else {
            FULL_PERCENT
        }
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

/// The next level on the way to `wanted`. Lighting up fully is never a fade: someone is
/// waiting for the screen, or must wake up.
pub fn fade(now: u8, wanted: u8) -> u8 {
    if wanted >= FULL_PERCENT {
        wanted
    } else {
        wanted.clamp(now.saturating_sub(FADE_STEP), now.saturating_add(FADE_STEP))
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
        changes: Vec<(u64, bool)>,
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

        fn asleep() -> Self {
            let mut sim = Sim::new(NOON);
            sim.lux(100, 0.0);
            assert!(sim.night.asleep());
            sim
        }
    }

    #[test]
    fn lights_on_then_off_are_one_change_each() {
        let mut sim = Sim::new(NOON);
        sim.lux(100, 80.0);
        assert_eq!(sim.changes, [], "a lit room by day");
        sim.lux(100, 0.5);
        sim.lux(100, 12.0);
        sim.lux(100, 0.5);
        assert_eq!(sim.changes, [(131, true), (231, false), (331, true)]);
    }

    #[test]
    fn a_reading_around_a_threshold_does_not_blink() {
        let mut sim = Sim::new(NOON);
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
        assert_eq!(sim.changes, [], "never dark for the hold time");
        sim.lux(31, 0.0);
        assert_eq!(sim.changes.len(), 1);
        sim.run(600, near(RULES.dark_lux));
        sim.run(600, near(RULES.light_lux));
        assert_eq!(sim.changes.len(), 1, "never light for the hold time");
    }

    #[test]
    fn the_thresholds_themselves_count() {
        let mut sim = Sim::new(NOON);
        sim.lux(31, RULES.dark_lux);
        assert!(sim.night.night);
        sim.lux(31, RULES.light_lux);
        assert!(!sim.night.night);
    }

    #[test]
    fn a_hand_over_the_sensor_changes_nothing() {
        let mut sim = Sim::new(NOON);
        for _ in 0..5 {
            sim.lux(29, 0.0);
            sim.lux(1, 40.0);
        }
        assert_eq!(sim.changes, []);
    }

    #[test]
    fn one_reading_does_not_hold_by_itself() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 0.0);
        sim.run(40, |_| None);
        assert_eq!(sim.changes, []);
        sim.lux(1, 0.0);
        assert_eq!(sim.changes, [(42, true)]);
    }

    #[test]
    fn without_a_sensor_the_window_goes_across_midnight() {
        let night = |minute: u16| {
            let mut n = Night::new(RULES);
            n.update(Duration::ZERO, minute);
            n.night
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
            n.update(Duration::ZERO, minute);
            n.night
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
        assert!(!sim.night.night, "lit at midnight");
        sim.run(59, |_| None);
        assert!(!sim.night.night, "a few readings missed");
        sim.run(1, |_| None);
        assert!(sim.night.night, "the time says night");
        sim.lux(30, 50.0);
        assert!(sim.night.night, "back, but held");
        sim.lux(1, 50.0);
        assert!(!sim.night.night, "the light decides again");
    }

    #[test]
    fn what_opposed_before_a_silence_does_not_count_after_it() {
        let mut sim = Sim::new(NOON);
        sim.lux(20, 0.0);
        sim.run(60, |_| None);
        sim.lux(1, 0.0);
        assert!(!sim.night.night);
        sim.lux(30, 0.0);
        assert!(sim.night.night);
    }

    #[test]
    fn a_reading_that_is_not_a_number_is_a_missing_one() {
        let mut sim = Sim::new(MIDNIGHT);
        sim.lux(100, 50.0);
        sim.lux(60, f32::NAN);
        assert!(sim.night.night, "the time decides");
    }

    #[test]
    fn the_screen_sleeps_after_the_delay_and_a_touch_wakes_it() {
        let mut sim = Sim::new(MIDNIGHT);
        sim.run(59, |_| None);
        assert!(!sim.night.asleep());
        assert_eq!(sim.night.percent(), FULL_PERCENT);
        sim.run(1, |_| None);
        assert!(sim.night.asleep() && sim.night.wakes_on_touch());
        assert_eq!(sim.night.percent(), 5);
        sim.touch();
        assert!(!sim.night.asleep() && !sim.night.wakes_on_touch());
        assert_eq!(sim.night.percent(), FULL_PERCENT);
        sim.run(59, |_| None);
        assert!(!sim.night.asleep());
        sim.run(1, |_| None);
        assert!(sim.night.asleep());
    }

    #[test]
    fn a_screen_never_sleeps_by_day() {
        let mut sim = Sim::new(NOON);
        sim.run(10_000, |_| None);
        assert!(!sim.night.asleep());
        assert_eq!(sim.night.percent(), FULL_PERCENT);
    }

    #[test]
    fn an_alarm_lights_the_screen_and_the_night_comes_back() {
        let mut sim = Sim::asleep();
        sim.ring(true);
        assert_eq!(sim.night.percent(), FULL_PERCENT);
        assert!(!sim.night.wakes_on_touch(), "Snooze must work at once");
        sim.lux(5, 0.0);
        sim.touch();
        sim.ring(false);
        sim.touch();
        assert!(sim.night.asleep(), "the finger that stopped it lifts");
        assert_eq!(sim.night.percent(), 5);
        sim.lux(1, 0.0);
        sim.touch();
        assert!(!sim.night.asleep(), "a touch of its own");
    }

    #[test]
    fn an_alarm_lights_a_screen_by_day_too() {
        let mut sim = Sim::new(NOON);
        sim.ring(true);
        assert_eq!(sim.night.percent(), FULL_PERCENT);
        sim.ring(false);
        assert_eq!(sim.night.percent(), FULL_PERCENT);
        assert!(!sim.night.asleep());
    }

    #[test]
    fn the_night_level_follows_the_light_between_its_bounds() {
        let mut sim = Sim::asleep();
        assert_eq!(sim.night.percent(), 5);
        sim.lux(1, 2.0);
        assert_eq!(sim.night.percent(), 10);
        sim.lux(1, 2.4);
        assert_eq!(sim.night.percent(), 10, "one point is noise");
        sim.lux(1, 2.8);
        assert_eq!(sim.night.percent(), 12);
        sim.lux(1, 900.0);
        assert_eq!(sim.night.percent(), 20, "the cap, during the hold time");
        sim.lux(1, 5.6);
        assert_eq!(sim.night.percent(), 20, "one point is noise");
        sim.lux(1, 0.4);
        assert_eq!(sim.night.percent(), 6);
        sim.lux(1, 0.0);
        assert_eq!(sim.night.percent(), 5, "the lowest level is always reached");
    }

    #[test]
    fn a_fade_goes_by_small_steps_but_full_is_at_once() {
        assert_eq!(fade(100, 5), 96);
        assert_eq!(fade(7, 5), 5);
        assert_eq!(fade(5, 20), 9);
        assert_eq!(fade(18, 20), 20);
        assert_eq!(fade(2, 0), 0);
        assert_eq!(fade(5, 100), 100);
        assert_eq!(fade(20, 20), 20);
    }
}
