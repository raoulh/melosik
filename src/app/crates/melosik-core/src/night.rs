//! When the screen shows the night Clock, and how bright it is. No clock, sensor or screen
//! here: every call brings the time since the start of the app.
//! Contract: docs/software/ui.md, "Night mode".

use std::cmp::Ordering;
use std::time::Duration;

/// What decides that it is night.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NightMode {
    #[default]
    Hours,
    /// The light of the room, and the hours while the sensor is silent.
    Room,
    Always,
    Never,
}

/// What said whether it is night now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NightSource {
    Hours,
    Room,
    /// [`NightMode::Always`] or [`NightMode::Never`].
    Mode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NightNow {
    pub night: bool,
    pub said_by: NightSource,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NightRules {
    pub mode: NightMode,
    /// It gets dark at or below this reading, light at or above the next one. In between, the
    /// reading says nothing: that gap absorbs its noise.
    pub dark_lux: f32,
    pub light_lux: f32,
    /// The screen is at its day level from this reading up when it follows the room.
    pub bright_lux: f32,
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
    /// The two levels chosen. Used through [`NightRules::day`] and [`NightRules::night`], which
    /// bring them back within their bounds.
    pub day_percent: u8,
    pub night_percent: u8,
    /// The bounds of the night level.
    pub min_percent: u8,
    pub max_percent: u8,
    /// The two levels are those of a bright and of a dark room, with the light in between.
    pub follow: bool,
    /// The most a page is lit on a low battery.
    pub low_battery_percent: u8,
}

impl NightRules {
    /// The lowest level of a page: the platform's minimum if it is higher than the readable one.
    pub fn page_floor(&self) -> u8 {
        self.min_percent.clamp(PAGE_MIN_PERCENT, FULL_PERCENT)
    }

    pub fn day(&self) -> u8 {
        self.day_percent.clamp(self.page_floor(), FULL_PERCENT)
    }

    pub fn night(&self) -> u8 {
        self.night_percent
            .min(self.max_percent)
            .max(self.min_percent)
    }

    /// Between the two levels. A night level above the day one would light a dark room more than
    /// a bright one: it stops at the day level.
    fn between(&self, share: f32) -> u8 {
        let (dark, bright) = (self.night().min(self.day()), self.day());
        dark + (f32::from(bright - dark) * share).round() as u8
    }

    /// The eye compares lights by their ratio, hence the logarithm. A dark threshold of 0 has
    /// none: three decades under `bright_lux` stand for it.
    fn share(&self, lux: f32) -> f32 {
        let dark = self.dark_lux.max(self.bright_lux / 1000.0);
        if lux <= dark {
            0.0
        } else {
            ((lux / dark).ln() / (self.bright_lux / dark).ln()).clamp(0.0, 1.0)
        }
    }
}

/// A ringing alarm.
pub const FULL_PERCENT: u8 = 100;

/// A page in use stays readable: below, nobody could find the setting that lights it again.
pub const PAGE_MIN_PERCENT: u8 = 5;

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

/// The noise of the reading must not move the backlight all night: a share of the way between
/// the two levels.
const ROOM_NOISE: f32 = 0.02;
/// A hand over the sensor or a lamp just switched on must not make the page blink.
const ROOM_HOLD: Duration = Duration::from_secs(3);

/// The screen must not keep the level of a slider whose page is gone without a word.
const PREVIEW_LASTS: Duration = Duration::from_secs(10);

const FADE_DOWN: u8 = 4;
const FADE_UP: u8 = 5;

/// How bright the room is, from 0 to 1, once its noise and its short changes are gone.
#[derive(Clone, Debug, Default)]
struct Room {
    /// `None` while the sensor is silent.
    share: Option<f32>,
    /// The way the readings have gone from `share`, and since when.
    way: Option<(Ordering, Duration)>,
}

impl Room {
    /// True when the share moved.
    fn read(&mut self, at: Duration, wanted: f32) -> bool {
        let way = match self.share {
            Some(share) => {
                let edge = wanted == 0.0 || wanted == 1.0;
                if wanted == share || (!edge && (wanted - share).abs() < ROOM_NOISE) {
                    self.way = None;
                    return false;
                }
                wanted.total_cmp(&share)
            }
            None => Ordering::Equal,
        };
        let since = match self.way {
            Some((before, since)) if before == way => since,
            _ => at,
        };
        let moves = at.saturating_sub(since) >= ROOM_HOLD;
        if moves {
            self.share = Some(wanted);
            self.way = None;
        } else {
            self.way = Some((way, since));
        }
        moves
    }
}

#[derive(Clone, Debug)]
pub struct Night {
    rules: NightRules,
    /// `None` at start, before a reading or the time has decided.
    night: Option<bool>,
    said_by: NightSource,
    reading: Option<(Duration, f32)>,
    /// A sensor still has time to give its first reading.
    waiting: bool,
    /// Since when the readings have contradicted `night`.
    opposed: Option<Duration>,
    room: Room,
    /// The room or the battery moved the level since the screen was lit: nobody waits for that
    /// change.
    gliding: bool,
    battery_low: bool,
    preview: Option<(Duration, u8)>,
    touched: Option<Duration>,
    ringing: bool,
    /// End of the last ring or snooze.
    answered: Option<Duration>,
    /// Touched less than the idle time ago.
    awake: bool,
    asleep: bool,
    standby: bool,
    snoozed: bool,
}

impl Night {
    /// Nobody has touched it: a device that restarts at night must not light the room.
    pub fn new(rules: NightRules) -> Self {
        Self {
            rules,
            night: None,
            said_by: NightSource::Hours,
            reading: None,
            waiting: false,
            opposed: None,
            room: Room::default(),
            gliding: false,
            battery_low: false,
            preview: None,
            touched: None,
            ringing: false,
            answered: None,
            awake: false,
            asleep: false,
            standby: false,
            snoozed: false,
        }
    }

    /// The user chose something else. What was touched, rings or is off stays so.
    pub fn set_rules(&mut self, at: Duration, rules: NightRules) {
        let to_room = rules.mode == NightMode::Room && self.rules.mode != NightMode::Room;
        self.rules = rules;
        self.gliding = false;
        if to_room {
            self.night = None;
            self.opposed = None;
            // The room did not just change, the question did: no hold time.
            if let Some((_, lux)) = self.reading
                && !self.silent(at)
            {
                self.decide(lux);
            }
        }
    }

    pub fn rules(&self) -> &NightRules {
        &self.rules
    }

    /// The first reading decides at once, there is no change to hold back. After it, only a
    /// reading ends the hold time: a single dark one, however old, proves nothing.
    pub fn light(&mut self, at: Duration, lux: f32) {
        // A driver in trouble may give a NaN, which would stand for "in between" for ever.
        if !lux.is_finite() {
            return;
        }
        let share = self.rules.share(lux);
        // Later, the screen already has a level, which someone may be looking at.
        if self.reading.is_none() && at < self.rules.first_wait {
            self.room.share = Some(share);
        } else {
            // The time decided until now, what opposed the light before is over.
            if self.silent(at) {
                self.opposed = None;
                self.room = Room::default();
            }
            self.gliding |= self.room.read(at, share);
        }
        self.reading = Some((at, lux));
        if self.rules.mode != NightMode::Room {
            return;
        }
        let Some(night) = self.night else {
            self.decide(lux);
            return;
        };
        let (dark, light) = self.dark_or_light(lux);
        let (opposed, agrees) = if night { (light, dark) } else { (dark, light) };
        if agrees {
            self.said_by = NightSource::Room;
        }
        if !opposed {
            self.opposed = None;
        } else if at.saturating_sub(*self.opposed.get_or_insert(at)) >= self.rules.hold {
            self.decide(lux);
            self.opposed = None;
        }
    }

    fn dark_or_light(&self, lux: f32) -> (bool, bool) {
        (lux <= self.rules.dark_lux, lux >= self.rules.light_lux)
    }

    fn decide(&mut self, lux: f32) {
        let (dark, light) = self.dark_or_light(lux);
        if dark || light {
            self.night = Some(dark);
            self.said_by = NightSource::Room;
        }
    }

    /// Shows a level under the finger that chooses it; `None` ends it.
    pub fn preview(&mut self, at: Duration, percent: Option<u8>) {
        let least = self.rules.min_percent.min(FULL_PERCENT);
        match percent {
            Some(p) => self.preview = Some((at, p.clamp(least, FULL_PERCENT))),
            None => self.end_preview(),
        }
    }

    /// The finger is off the slider: the page takes its level back at once, even if the room
    /// moved it meanwhile.
    fn end_preview(&mut self) {
        if self.preview.take().is_some() {
            self.gliding = false;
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

    pub fn battery(&mut self, low: bool) {
        self.gliding |= low != self.battery_low;
        self.battery_low = low;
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
        let silent = self.silent(at);
        let in_room = self.rules.mode == NightMode::Room;
        self.waiting =
            self.reading.is_none() && at < self.rules.first_wait && (in_room || self.rules.follow);
        let said = match self.rules.mode {
            NightMode::Hours => Some((by_time, NightSource::Hours)),
            NightMode::Always => Some((true, NightSource::Mode)),
            NightMode::Never => Some((false, NightSource::Mode)),
            // Readings between the two thresholds leave the choice to the time, until one of
            // them decides.
            NightMode::Room => {
                let undecided = self.night.is_none() || self.said_by == NightSource::Hours;
                ((undecided || silent) && !self.waiting).then_some((by_time, NightSource::Hours))
            }
        };
        if let Some((night, said_by)) = said {
            // What opposed the night may agree with the day.
            if self.night != Some(night) {
                self.opposed = None;
            }
            (self.night, self.said_by) = (Some(night), said_by);
        }
        if silent && self.room.share.is_some() {
            self.room = Room::default();
            self.gliding = true;
        }
        let used = self
            .touched
            .is_some_and(|last| at.saturating_sub(last) < self.rules.idle);
        // Off, a touch lights the screen through the player it turns on.
        let awake = used && !self.off();
        if awake && !self.awake {
            self.gliding = false;
        }
        self.awake = awake;
        // Undecided, the screen already has something to show: what the time says.
        self.asleep = self.night.unwrap_or(by_time) && !self.awake;
        let old = self
            .preview
            .is_some_and(|(last, _)| at.saturating_sub(last) >= PREVIEW_LASTS);
        if old || self.ringing || self.asleep || self.off() {
            self.end_preview();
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
    pub fn night(&self) -> Option<NightNow> {
        self.night.map(|night| NightNow {
            night,
            said_by: self.said_by,
        })
    }

    /// `None` leaves the backlight as it is: nothing has decided yet.
    pub fn glow(&self) -> Option<Glow> {
        let waited_for = self.ringing || self.awake || self.preview.is_some();
        if (self.night.is_none() || self.waiting) && !waited_for {
            return None;
        }
        let percent = match self.preview {
            _ if self.ringing => FULL_PERCENT,
            Some((_, percent)) => percent,
            None if self.asleep => self.clock_level(),
            None => self.page_level(),
        };
        let glides = self.gliding && !self.ringing && self.preview.is_none();
        Some(Glow {
            percent,
            at_once: waited_for && !glides,
        })
    }

    /// The level of the screen when nobody uses it and nothing rings: the one a start should
    /// light.
    pub fn resting_level(&self) -> Option<u8> {
        self.night.map(|night| {
            if night {
                self.clock_level()
            } else {
                self.page_level()
            }
        })
    }

    /// The pages and the day Clock. Every day level goes through here: a limit on it has its
    /// place here, under the floor that keeps a page readable.
    fn page_level(&self) -> u8 {
        let most = if self.battery_low {
            self.rules.low_battery_percent
        } else {
            FULL_PERCENT
        };
        self.followed()
            .unwrap_or(self.rules.day())
            .min(most)
            .max(self.rules.page_floor())
    }

    fn clock_level(&self) -> u8 {
        self.followed()
            .unwrap_or(self.rules.night())
            .min(self.rules.max_percent)
            .max(self.rules.min_percent)
    }

    fn followed(&self) -> Option<u8> {
        let share = self.room.share.filter(|_| self.rules.follow)?;
        Some(self.rules.between(share))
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
        mode: NightMode::Room,
        dark_lux: 2.0,
        light_lux: 6.0,
        bright_lux: 200.0,
        hold: Duration::from_secs(30),
        silence: Duration::from_secs(60),
        first_wait: Duration::from_secs(3),
        from: 22 * 60,
        to: 7 * 60,
        idle: Duration::from_secs(60),
        day_percent: 100,
        night_percent: 5,
        min_percent: 5,
        max_percent: 20,
        follow: false,
        low_battery_percent: 50,
    };
    const FOLLOW: NightRules = NightRules {
        day_percent: 80,
        night_percent: 10,
        follow: true,
        ..RULES
    };
    const HOURS: NightRules = NightRules {
        mode: NightMode::Hours,
        ..RULES
    };
    const EVENING: u16 = 22 * 60;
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
            Self::with(RULES, minute)
        }

        fn with(rules: NightRules, minute: u16) -> Self {
            Self {
                night: Night::new(rules),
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

        fn set(&mut self, change: impl FnOnce(&mut NightRules)) {
            let mut rules = *self.night.rules();
            change(&mut rules);
            self.night.set_rules(self.at(), rules);
            self.update();
        }

        fn preview(&mut self, percent: Option<u8>) {
            self.night.preview(self.at(), percent);
            self.update();
        }

        fn source(&self) -> NightSource {
            self.night.night().unwrap().said_by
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

    /// Readings on both sides of a threshold in turn.
    fn near(threshold: f32) -> impl Fn(u64) -> Option<f32> {
        move |i| {
            Some(if i.is_multiple_of(2) {
                threshold - 0.3
            } else {
                threshold + 0.3
            })
        }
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
            assert_eq!((sim.night.night, sim.night.glow()), (None, None));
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
        assert_eq!(sim.night.night, Some(true));
        sim.lux(31, RULES.light_lux);
        assert_eq!(sim.night.night, Some(false));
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
            n.night.unwrap()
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
            n.night.unwrap()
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
        assert_eq!(sim.night.night, Some(false), "lit at midnight");
        sim.run(59, |_| None);
        assert_eq!(sim.night.night, Some(false), "a few readings missed");
        sim.run(1, |_| None);
        assert_eq!(sim.night.night, Some(true), "the time says night");
        sim.lux(30, 50.0);
        assert_eq!(sim.night.night, Some(true), "back, but held");
        sim.lux(1, 50.0);
        assert_eq!(sim.night.night, Some(false), "the light decides again");
    }

    #[test]
    fn what_opposed_before_a_silence_does_not_count_after_it() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 40.0);
        sim.lux(20, 0.0);
        sim.run(60, |_| None);
        sim.lux(1, 0.0);
        assert_eq!(sim.night.night, Some(false));
        sim.lux(30, 0.0);
        assert_eq!(sim.night.night, Some(true));
    }

    #[test]
    fn a_reading_that_is_not_a_number_is_a_missing_one() {
        let mut sim = Sim::new(MIDNIGHT);
        sim.lux(100, 50.0);
        sim.lux(60, f32::NAN);
        assert_eq!(sim.night.night, Some(true), "the time decides");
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
    fn each_mode_across_midnight() {
        for (mode, evening, midnight, morning) in [
            (NightMode::Hours, false, true, false),
            (NightMode::Room, false, true, false),
            (NightMode::Always, true, true, true),
            (NightMode::Never, false, false, false),
        ] {
            let mut sim = Sim::with(NightRules { mode, ..RULES }, EVENING - 1);
            sim.run(3, |_| None);
            assert_eq!(sim.night.asleep(), evening, "{mode:?} in the evening");
            for minute in [EVENING, 1439, MIDNIGHT, 7 * 60 - 1] {
                sim.minute = minute;
                sim.update();
                assert_eq!(sim.night.asleep(), midnight, "{mode:?} at {minute}");
            }
            sim.minute = 7 * 60;
            sim.update();
            assert_eq!(sim.night.asleep(), morning, "{mode:?} in the morning");
        }
    }

    #[test]
    fn only_the_room_mode_listens_to_the_light() {
        for (mode, minute, lux, night, said_by) in [
            (NightMode::Hours, NOON, 0.0, false, NightSource::Hours),
            (NightMode::Hours, MIDNIGHT, 900.0, true, NightSource::Hours),
            (NightMode::Room, NOON, 0.0, true, NightSource::Room),
            (NightMode::Room, MIDNIGHT, 900.0, false, NightSource::Room),
            (NightMode::Always, NOON, 900.0, true, NightSource::Mode),
            (NightMode::Never, MIDNIGHT, 0.0, false, NightSource::Mode),
        ] {
            let mut sim = Sim::with(NightRules { mode, ..RULES }, minute);
            sim.lux(100, lux);
            assert_eq!(
                sim.night.night(),
                Some(NightNow { night, said_by }),
                "{mode:?} at {minute}, {lux} lux"
            );
        }
    }

    #[test]
    fn the_hours_of_an_equal_window_are_never_night() {
        for minute in [0, 419, 420, 421, 1439] {
            let hours = NightRules {
                from: 420,
                to: 420,
                ..HOURS
            };
            let mut sim = Sim::with(hours, minute);
            sim.update();
            assert!(!sim.night.asleep(), "{minute}");
        }
    }

    #[test]
    fn the_source_goes_from_the_hours_to_the_room_and_back() {
        let mut sim = Sim::new(MIDNIGHT);
        assert_eq!(sim.night.night(), None);
        sim.lux(1, 4.0);
        assert_eq!(sim.source(), NightSource::Hours, "in between says nothing");
        sim.lux(1, 0.0);
        assert_eq!(sim.source(), NightSource::Room, "dark, as the hours said");
        sim.lux(5, 4.0);
        assert_eq!(sim.source(), NightSource::Room);
        sim.run(60, |_| None);
        assert_eq!(sim.source(), NightSource::Hours, "silent");
        sim.lux(30, 50.0);
        assert_eq!(sim.source(), NightSource::Hours, "held");
        sim.lux(1, 50.0);
        assert_eq!(
            sim.night.night(),
            Some(NightNow {
                night: false,
                said_by: NightSource::Room
            })
        );
    }

    #[test]
    fn the_hours_go_on_deciding_while_the_light_says_nothing() {
        let by_hours = |night| {
            Some(NightNow {
                night,
                said_by: NightSource::Hours,
            })
        };
        let started = Sim::new(MIDNIGHT);
        let mut back = Sim::new(MIDNIGHT);
        back.lux(1, 50.0);
        back.run(60, |_| None);
        for mut sim in [started, back] {
            sim.lux(10, 4.0);
            assert_eq!(sim.night.night(), by_hours(true));
            sim.minute = 7 * 60;
            sim.lux(1, 4.0);
            assert_eq!(sim.night.night(), by_hours(false));
            sim.minute = EVENING;
            sim.lux(1, 4.0);
            assert_eq!(sim.night.night(), by_hours(true));
            sim.lux(1, 0.0);
            sim.minute = 7 * 60;
            sim.lux(100, 4.0);
            assert_eq!(
                sim.night.night(),
                Some(NightNow {
                    night: true,
                    said_by: NightSource::Room
                }),
                "a reading decided, the hours no longer count"
            );
        }
    }

    #[test]
    fn a_reading_around_a_threshold_does_not_blink_when_the_hours_change() {
        const MORNING: u16 = 7 * 60;
        for (before, after, threshold, changes) in [
            (EVENING - 1, EVENING, RULES.dark_lux, 2),
            (EVENING - 1, EVENING, RULES.light_lux, 1),
            (MORNING - 1, MORNING, RULES.dark_lux, 1),
            (MORNING - 1, MORNING, RULES.light_lux, 2),
        ] {
            let mut sim = Sim::new(before);
            sim.run(3, |_| None);
            for minute in [before, after, before, after] {
                sim.minute = minute;
                sim.run(600, near(threshold));
            }
            assert_eq!(sim.changes.len(), changes, "{after}, {threshold} lux");
        }
    }

    #[test]
    fn what_opposed_the_hours_before_they_changed_does_not_count_after() {
        let mut sim = Sim::new(EVENING - 1);
        sim.run(3, |_| None);
        sim.lux(1, 0.0);
        sim.minute = EVENING;
        sim.run(40, |_| None);
        sim.lux(30, 80.0);
        assert_eq!(sim.changes, [(3, Some(false)), (5, Some(true))]);
        sim.lux(1, 80.0);
        assert_eq!(sim.changes[2..], [(75, Some(false))]);
    }

    #[test]
    fn a_mode_changed_on_a_page_waits_for_the_end_of_its_use() {
        let mut sim = Sim::with(HOURS, NOON);
        sim.run(10, |_| None);
        sim.touch();
        sim.run(20, |_| None);
        sim.set(|r| r.mode = NightMode::Always);
        assert!(!sim.night.asleep(), "the page is under the finger");
        assert!(sim.night.night.unwrap(), "and it is night already");
        sim.run(39, |_| None);
        assert!(!sim.night.asleep());
        sim.run(1, |_| None);
        assert!(
            sim.night.asleep(),
            "a minute after the touch, not the choice"
        );
    }

    #[test]
    fn a_mode_changed_on_the_night_clock_counts_at_once() {
        let mut sim = Sim::with(HOURS, MIDNIGHT);
        sim.run(5, |_| None);
        assert!(sim.night.asleep());
        sim.set(|r| r.mode = NightMode::Never);
        assert!(!sim.night.asleep());
        assert_eq!(sim.night.glow(), full(false));
        sim.set(|r| r.mode = NightMode::Hours);
        assert!(sim.night.asleep());
        sim.set(|r| r.from = 60);
        assert!(!sim.night.asleep());
    }

    #[test]
    fn the_room_asked_again_answers_with_its_last_reading() {
        for (lux, minute, night, said_by) in [
            (0.0, NOON, true, NightSource::Room),
            (50.0, MIDNIGHT, false, NightSource::Room),
            (4.0, MIDNIGHT, true, NightSource::Hours),
        ] {
            let mut sim = Sim::with(HOURS, minute);
            sim.lux(5, lux);
            sim.set(|r| r.mode = NightMode::Room);
            assert_eq!(
                sim.night.night(),
                Some(NightNow { night, said_by }),
                "{lux}"
            );
        }
        let mut sim = Sim::with(HOURS, NOON);
        sim.lux(1, 0.0);
        sim.run(60, |_| None);
        sim.set(|r| r.mode = NightMode::Room);
        assert_eq!(sim.source(), NightSource::Hours, "too old to say anything");
        assert!(!sim.night.asleep());
    }

    #[test]
    fn a_change_that_keeps_the_room_mode_keeps_its_night() {
        let mut sim = Sim::asleep();
        sim.lux(1, 4.0);
        sim.set(|r| r.night_percent = 12);
        assert_eq!(sim.night.glow(), dim(12), "between the thresholds at noon");
    }

    #[test]
    fn a_mode_changed_during_a_ring_or_in_standby_loses_neither() {
        let mut sim = Sim::with(HOURS, NOON);
        sim.run(5, |_| None);
        sim.ring(true);
        sim.set(|r| r.mode = NightMode::Always);
        assert_eq!(sim.night.glow(), full(true));
        assert!(!sim.night.wakes_on_touch());
        sim.ring(false);
        assert!(sim.night.asleep());

        let mut sim = Sim::with(HOURS, NOON);
        sim.night.standby(true);
        sim.update();
        assert!(sim.night.off() && !sim.night.asleep());
        sim.set(|r| r.mode = NightMode::Always);
        assert!(sim.night.off() && sim.night.asleep());
        assert!(sim.night.touch(sim.at()), "a touch still turns it on");
    }

    #[test]
    fn each_level_shows_where_it_belongs() {
        let mut sim = Sim::with(HOURS, NOON);
        sim.run(1, |_| None);
        sim.set(|r| (r.day_percent, r.night_percent) = (60, 12));
        assert_eq!(sim.night.glow(), dim(60), "a page by day");
        sim.touch();
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 60,
                at_once: true
            })
        );
        sim.night.standby(true);
        sim.update();
        assert_eq!(sim.night.glow(), dim(60), "the day Clock");
        sim.night.standby(false);
        sim.minute = MIDNIGHT;
        sim.run(60, |_| None);
        assert_eq!(sim.night.glow(), dim(12));
        sim.touch();
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 60,
                at_once: true
            })
        );
        sim.ring(true);
        assert_eq!(sim.night.glow(), full(true));
        sim.ring(false);
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 60,
                at_once: true
            })
        );
    }

    #[test]
    fn a_level_out_of_its_bounds_is_brought_back() {
        let levels = |day_percent, night_percent| {
            let r = NightRules {
                day_percent,
                night_percent,
                ..RULES
            };
            (r.day(), r.night())
        };
        assert_eq!(levels(0, 0), (5, 5));
        assert_eq!(levels(4, 4), (5, 5));
        assert_eq!(levels(5, 20), (5, 20));
        assert_eq!(levels(101, 21), (100, 20));
        assert_eq!(levels(255, 255), (100, 20));
        let dark = NightRules {
            min_percent: 0,
            night_percent: 0,
            ..HOURS
        };
        let mut sim = Sim::with(dark, MIDNIGHT);
        sim.update();
        assert_eq!(sim.percent(), 0, "the platform lets it go dark");
    }

    #[test]
    fn the_share_grows_with_the_logarithm_of_the_light() {
        let share = |lux| FOLLOW.share(lux);
        assert_eq!([0.0, -1.0, 2.0].map(share), [0.0; 3]);
        assert_eq!([200.0, 5000.0].map(share), [1.0; 2]);
        assert!((share(20.0) - 0.5).abs() < 1e-3, "the middle of 2 and 200");
        let from_nothing = NightRules {
            dark_lux: 0.0,
            ..FOLLOW
        };
        assert_eq!(from_nothing.share(0.0), 0.0);
        assert_eq!(from_nothing.share(0.2), 0.0);
        assert!((from_nothing.share(2.0) - 1.0 / 3.0).abs() < 1e-3);
    }

    #[test]
    fn a_page_goes_from_the_night_level_to_the_day_one() {
        for (lux, percent) in [(0.0, 10), (2.0, 10), (20.0, 45), (200.0, 80), (9e9, 80)] {
            let mut sim = Sim::with(FOLLOW, NOON);
            sim.touch();
            sim.lux(1, lux);
            assert_eq!(sim.percent(), percent, "{lux} lux");
        }
    }

    #[test]
    fn the_night_clock_follows_the_room_up_to_its_cap() {
        for (lux, percent) in [(0.0, 10), (2.6, 14), (20.0, 20), (900.0, 20)] {
            let hours = NightRules {
                mode: NightMode::Hours,
                ..FOLLOW
            };
            let mut sim = Sim::with(hours, MIDNIGHT);
            sim.lux(1, lux);
            assert!(sim.night.asleep());
            assert_eq!(sim.night.glow(), dim(percent), "{lux} lux");
        }
    }

    #[test]
    fn a_page_that_follows_stays_readable() {
        let black = NightRules {
            min_percent: 0,
            night_percent: 0,
            ..FOLLOW
        };
        let mut sim = Sim::with(black, NOON);
        sim.lux(1, 0.0);
        assert_eq!(sim.percent(), 0, "the night Clock");
        sim.touch();
        assert_eq!(sim.percent(), PAGE_MIN_PERCENT);
    }

    #[test]
    fn nothing_goes_under_a_platform_minimum_above_the_readable_one() {
        let rules = NightRules {
            day_percent: 5,
            night_percent: 0,
            min_percent: 8,
            ..FOLLOW
        };
        assert_eq!((rules.page_floor(), rules.day(), rules.night()), (8, 8, 8));
        let mut sim = Sim::with(rules, NOON);
        sim.lux(1, 0.0);
        sim.touch();
        assert_eq!(sim.percent(), 8, "a page in a dark room");
        sim.preview(Some(3));
        assert_eq!(sim.percent(), 8, "under the finger");
        let none = NightRules {
            min_percent: 0,
            ..rules
        };
        assert_eq!(none.page_floor(), PAGE_MIN_PERCENT);
    }

    #[test]
    fn a_night_level_above_the_day_one_never_lights_a_dark_room_more() {
        let upside_down = NightRules {
            day_percent: 8,
            night_percent: 20,
            ..FOLLOW
        };
        let mut sim = Sim::with(upside_down, NOON);
        sim.touch();
        for lux in [0.0, 20.0, 900.0] {
            sim.lux(5, lux);
            assert_eq!(sim.percent(), 8, "{lux} lux");
        }
        sim.set(|r| r.follow = false);
        assert_eq!(sim.percent(), 8);
        sim.lux(60, 0.0);
        assert_eq!(sim.night.glow(), dim(20), "each as chosen");
    }

    #[test]
    fn a_hand_or_a_lamp_moves_the_page_after_three_seconds_only() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(5, 200.0);
        sim.touch();
        sim.lux(3, 0.0);
        assert_eq!(sim.percent(), 80, "a hand");
        sim.lux(1, 200.0);
        sim.lux(3, 0.0);
        assert_eq!(sim.percent(), 80, "the count starts again");
        sim.lux(1, 0.0);
        assert_eq!(sim.night.glow(), dim(10), "nobody waits for it: it fades");
        sim.lux(3, 200.0);
        assert_eq!(sim.percent(), 10, "a lamp");
        sim.lux(1, 200.0);
        assert_eq!(sim.percent(), 80);
    }

    #[test]
    fn a_first_reading_after_the_wait_moves_the_page_like_another() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.run(5, |_| None);
        sim.touch();
        assert_eq!(sim.percent(), 80);
        sim.lux(3, 20.0);
        assert_eq!(sim.percent(), 80, "held");
        sim.lux(1, 20.0);
        assert_eq!(sim.night.glow(), dim(45), "then it fades");
    }

    #[test]
    fn readings_that_go_both_ways_move_nothing() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(1, 20.0);
        sim.run(60, |i| Some(if i % 3 == 0 { 40.0 } else { 10.0 }));
        assert_eq!(sim.percent(), 45);
    }

    #[test]
    fn the_noise_of_the_sensor_moves_nothing_but_both_ends_are_reached() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(1, 20.0);
        sim.lux(20, 21.5);
        assert_eq!(sim.night.room.share, Some(FOLLOW.share(20.0)));
        sim.lux(4, 22.0);
        assert_eq!(sim.night.room.share, Some(FOLLOW.share(22.0)));
        sim.lux(4, 199.0);
        sim.lux(4, 200.0);
        assert_eq!(sim.night.room.share, Some(1.0));
        sim.lux(4, 2.01);
        sim.lux(4, 2.0);
        assert_eq!(sim.night.room.share, Some(0.0));
    }

    #[test]
    fn a_slow_sunset_lowers_the_page_by_small_steps() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(1, 300.0);
        sim.touch();
        let mut last = sim.percent();
        assert_eq!(last, 80);
        for minute in 0..60_i16 {
            for second in 0..60_i16 {
                let share = f32::from(minute * 60 + second) / 3600.0;
                sim.lux(1, 300.0 * (1.0_f32 / 300.0).powf(share));
                let now = sim.percent();
                assert!(now <= last && last - now <= 2, "{last} to {now}");
                last = now;
                sim.night.touched = Some(sim.at());
            }
        }
        assert_eq!(last, 10);
    }

    #[test]
    fn a_silent_sensor_gives_the_two_levels_back_until_it_answers() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(1, 20.0);
        sim.night.touched = Some(Duration::from_secs(50));
        sim.run(59, |_| Some(f32::NAN));
        assert_eq!(sim.percent(), 45, "a few readings missed");
        sim.run(1, |_| None);
        assert_eq!(sim.night.glow(), dim(80), "silent, and nobody asked for it");
        sim.lux(3, 20.0);
        assert_eq!(sim.percent(), 80, "back, but held");
        sim.lux(1, 20.0);
        assert_eq!(sim.night.glow(), dim(45));
        sim.run(60, |_| None);
        sim.minute = MIDNIGHT;
        sim.run(1, |_| None);
        assert_eq!(sim.night.glow(), dim(10), "the night Clock");
    }

    #[test]
    fn what_the_room_did_before_a_silence_does_not_count_after_it() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(1, 200.0);
        sim.lux(3, 20.0);
        sim.now += 60;
        sim.lux(3, 20.0);
        assert_eq!(sim.percent(), 80);
        sim.lux(1, 20.0);
        assert_eq!(sim.percent(), 45);
    }

    #[test]
    fn a_touch_in_the_dark_lights_the_page_at_once_even_after_the_room_moved() {
        let black = NightRules {
            night_percent: 5,
            ..FOLLOW
        };
        let mut sim = Sim::with(black, MIDNIGHT);
        sim.lux(1, 200.0);
        sim.lux(40, 2.0);
        assert!(sim.night.asleep() && sim.night.gliding);
        sim.ring(true);
        assert_eq!(sim.night.glow(), full(true), "a ring never glides");
        sim.ring(false);
        sim.now += 2;
        sim.touch();
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 5,
                at_once: true
            })
        );
    }

    #[test]
    fn a_choice_counts_at_once_after_the_room_moved_the_page() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(1, 200.0);
        sim.touch();
        sim.lux(4, 20.0);
        assert_eq!(sim.night.glow(), dim(45));
        sim.set(|r| r.follow = false);
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 80,
                at_once: true
            })
        );
        sim.set(|r| r.follow = true);
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 45,
                at_once: true
            })
        );
    }

    #[test]
    fn the_first_reading_is_waited_for_when_only_the_level_needs_it() {
        let hours = NightRules {
            mode: NightMode::Hours,
            ..FOLLOW
        };
        let mut sim = Sim::with(hours, NOON);
        sim.run(2, |_| None);
        assert_eq!(sim.night.glow(), None);
        assert_eq!(sim.source(), NightSource::Hours, "the night is known");
        sim.run(1, |_| None);
        assert_eq!(sim.night.glow(), dim(80));
        let mut sim = Sim::with(HOURS, NOON);
        sim.update();
        assert_eq!(sim.night.glow(), full(false), "nothing to wait for");
    }

    #[test]
    fn a_preview_shows_at_once_and_ends_with_none_or_by_itself() {
        let mut sim = Sim::with(HOURS, NOON);
        sim.run(1, |_| None);
        for percent in [40, 12, 7] {
            sim.preview(Some(percent));
        }
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 7,
                at_once: true
            })
        );
        assert_eq!(sim.night.resting_level(), Some(100), "nothing is kept");
        sim.preview(None);
        assert_eq!(sim.night.glow(), full(false));
        sim.preview(Some(7));
        sim.run(9, |_| None);
        sim.preview(Some(7));
        sim.run(9, |_| None);
        assert_eq!(sim.percent(), 7, "ten seconds after the last one");
        sim.run(1, |_| None);
        assert_eq!(sim.night.glow(), full(false), "its end was lost");
    }

    #[test]
    fn a_preview_never_outlives_its_page() {
        let page = || {
            let mut sim = Sim::with(HOURS, MIDNIGHT);
            sim.run(5, |_| None);
            sim.touch();
            sim.preview(Some(50));
            assert_eq!(sim.percent(), 50);
            sim
        };
        let mut sim = page();
        sim.ring(true);
        assert_eq!(sim.night.glow(), full(true));
        sim.preview(Some(50));
        assert_eq!(sim.night.glow(), full(true));
        sim.ring(false);
        assert_eq!(sim.percent(), 100, "not back after the alarm");

        let mut sim = page();
        sim.night.standby(true);
        sim.update();
        assert_eq!(sim.night.glow(), dim(5), "off at night");
        sim.preview(Some(50));
        assert_eq!(sim.night.glow(), dim(5));

        let mut sim = page();
        sim.minute = NOON;
        sim.night.standby(true);
        sim.update();
        assert_eq!(sim.night.glow(), full(false), "off by day");

        let mut sim = page();
        sim.run(55, |_| None);
        sim.preview(Some(50));
        sim.run(5, |_| None);
        assert_eq!(sim.night.glow(), dim(5), "the night Clock came first");
        sim.touch();
        assert_eq!(sim.percent(), 100, "and the next touch does not find it");
    }

    #[test]
    fn a_preview_stays_within_the_two_ranges() {
        let shown = |min_percent, percent| {
            let mut sim = Sim::with(
                NightRules {
                    min_percent,
                    ..HOURS
                },
                NOON,
            );
            sim.preview(Some(percent));
            sim.percent()
        };
        assert_eq!([0, 5, 100, 255].map(|p| shown(5, p)), [5, 5, 100, 100]);
        assert_eq!([0, 255].map(|p| shown(0, p)), [0, 100]);
        assert_eq!(shown(10, 5), 10, "the platform's minimum");
    }

    #[test]
    fn a_preview_in_a_room_that_moves_is_still_at_once() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(1, 200.0);
        sim.touch();
        sim.lux(4, 20.0);
        sim.preview(Some(30));
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 30,
                at_once: true
            })
        );
    }

    #[test]
    fn the_end_of_a_preview_is_at_once_even_when_the_room_moved() {
        let page = || {
            let mut sim = Sim::with(FOLLOW, NOON);
            sim.lux(1, 200.0);
            sim.touch();
            sim
        };
        let back = Some(Glow {
            percent: 45,
            at_once: true,
        });
        let mut sim = page();
        sim.lux(4, 20.0);
        sim.preview(Some(30));
        sim.preview(None);
        assert_eq!(sim.night.glow(), back, "moved before");

        let mut sim = page();
        sim.preview(Some(30));
        sim.lux(4, 20.0);
        sim.preview(None);
        assert_eq!(sim.night.glow(), back, "moved during");

        let mut sim = page();
        sim.preview(Some(30));
        sim.lux(10, 20.0);
        assert_eq!(sim.night.glow(), back, "ended by itself");

        let mut sim = page();
        sim.lux(4, 20.0);
        sim.preview(None);
        assert_eq!(sim.night.glow(), dim(45), "no preview to end");
    }

    #[test]
    fn the_resting_level_forgets_who_uses_the_screen() {
        let mut sim = Sim::with(HOURS, MIDNIGHT);
        assert_eq!(sim.night.resting_level(), None);
        sim.run(1, |_| None);
        sim.set(|r| r.day_percent = 60);
        sim.touch();
        assert_eq!(sim.night.resting_level(), Some(5));
        sim.ring(true);
        assert_eq!(sim.night.resting_level(), Some(5));
        sim.minute = NOON;
        sim.update();
        assert_eq!(sim.night.resting_level(), Some(60));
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

    #[test]
    fn a_low_battery_limits_the_day_level_and_keeps_a_lower_one() {
        for (day, shown) in [(100, 50), (51, 50), (50, 50), (49, 49), (20, 20)] {
            let rules = NightRules {
                day_percent: day,
                ..RULES
            };
            let mut sim = Sim::with(rules, NOON);
            sim.lux(1, 80.0);
            assert_eq!(sim.night.glow(), dim(day));
            sim.night.battery(true);
            assert_eq!(sim.night.glow(), dim(shown), "a level of {day}");
            assert_eq!(sim.night.resting_level(), Some(shown));
            sim.night.battery(false);
            assert_eq!(sim.night.glow(), dim(day));
        }
    }

    #[test]
    fn the_limit_of_a_low_battery_stays_above_the_floor_of_a_page() {
        for (limit, min, shown) in [(5, 0, PAGE_MIN_PERCENT), (5, 12, 12), (12, 5, 12)] {
            let rules = NightRules {
                low_battery_percent: limit,
                min_percent: min,
                ..RULES
            };
            let mut sim = Sim::with(rules, NOON);
            sim.lux(1, 80.0);
            sim.night.battery(true);
            assert_eq!(sim.percent(), shown, "{limit} over {min}");
        }
    }

    #[test]
    fn a_low_battery_dims_a_page_in_use_by_a_fade() {
        let mut sim = Sim::new(NOON);
        sim.lux(1, 80.0);
        sim.touch();
        assert_eq!(sim.night.glow(), full(true));
        for (low, percent) in [(true, 50), (false, FULL_PERCENT)] {
            sim.night.battery(low);
            sim.update();
            assert_eq!(sim.night.glow(), dim(percent));
        }
        // Said again, it is no change: what comes next is still at once.
        sim.set(|r| r.day_percent = 90);
        sim.night.battery(false);
        assert_eq!(
            sim.night.glow(),
            Some(Glow {
                percent: 90,
                at_once: true
            })
        );
    }

    #[test]
    fn a_low_battery_changes_neither_the_night_nor_an_alarm_nor_a_preview() {
        let mut night = Sim::asleep();
        let before = night.night.glow();
        night.night.battery(true);
        night.update();
        assert_eq!(night.night.glow(), before);
        assert_eq!(night.night.resting_level(), Some(5));
        night.ring(true);
        assert_eq!(night.night.glow(), full(true));

        let mut day = Sim::new(NOON);
        day.lux(1, 80.0);
        day.night.battery(true);
        day.ring(true);
        assert_eq!(day.night.glow(), full(true));
        day.ring(false);
        assert_eq!(day.percent(), 50);
        day.lux(2, 80.0);
        day.touch();
        day.preview(Some(90));
        assert_eq!(
            day.night.glow(),
            Some(Glow {
                percent: 90,
                at_once: true
            })
        );
        day.preview(None);
        assert_eq!(day.percent(), 50);
    }

    #[test]
    fn a_low_battery_that_ends_gives_the_level_of_the_room_back() {
        let mut sim = Sim::with(FOLLOW, NOON);
        sim.lux(1, 300.0);
        assert_eq!(sim.percent(), 80);
        sim.night.battery(true);
        assert_eq!(sim.percent(), 50);
        // Darker, the room asks for less than the limit.
        sim.lux(10, 8.0);
        let room = sim.percent();
        assert!((10..50).contains(&room), "{room} %");
        sim.lux(10, 300.0);
        assert_eq!(sim.percent(), 50);
        sim.night.battery(false);
        assert_eq!(sim.night.glow(), dim(80));
    }
}
