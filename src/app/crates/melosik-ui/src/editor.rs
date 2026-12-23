//! The alarm editor (D7-B): the time and the days of one alarm, sent to LMS on OK. Pure: the
//! caller owns the timer of the long press.

use std::time::Duration;

use melosik_core::{AlarmSpec, LmsAction, LmsAlarm, LmsFailure};

/// A time field of the editor, stepped by its ▲▼ keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Hour,
    Minute,
}

impl Field {
    fn span(self) -> i32 {
        match self {
            Field::Hour => 24,
            Field::Minute => 60,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    /// None: a new alarm.
    id: Option<String>,
    /// What OK sends besides the time and the days.
    base: AlarmSpec,
    hour: u8,
    minute: u8,
    /// Monday first.
    days: [bool; 7],
    /// OK was sent and has no answer yet.
    pub(crate) saving: bool,
    pub(crate) failure: Option<LmsFailure>,
}

impl Editor {
    pub fn existing(alarm: &LmsAlarm) -> Self {
        let minutes = alarm.spec.time.as_secs() / 60 % (24 * 60);
        let mut days = [false; 7];
        for d in alarm.spec.days.iter().filter(|d| **d < 7) {
            days[usize::from((d + 6) % 7)] = true;
        }
        Self {
            id: Some(alarm.id.clone()),
            base: alarm.spec.clone(),
            hour: (minutes / 60) as u8,
            minute: (minutes % 60) as u8,
            days,
            saving: false,
            failure: None,
        }
    }

    /// 07:00 from Monday to Friday, on and repeating, with the player's volume and no URL.
    pub fn new_alarm() -> Self {
        Self {
            id: None,
            base: AlarmSpec {
                enabled: true,
                repeat: true,
                ..AlarmSpec::default()
            },
            hour: 7,
            minute: 0,
            days: [true, true, true, true, true, false, false],
            saving: false,
            failure: None,
        }
    }

    pub fn hour(&self) -> u8 {
        self.hour
    }

    pub fn minute(&self) -> u8 {
        self.minute
    }

    /// Monday first.
    pub fn days(&self) -> [bool; 7] {
        self.days
    }

    /// Wraps within the field: the minutes never carry into the hour.
    pub fn step(&mut self, field: Field, delta: i32) {
        let value = match field {
            Field::Hour => &mut self.hour,
            Field::Minute => &mut self.minute,
        };
        *value = (i32::from(*value) + delta % field.span()).rem_euclid(field.span()) as u8;
    }

    /// `index` counts from Monday.
    pub fn toggle_day(&mut self, index: usize) {
        if let Some(day) = self.days.get_mut(index) {
            *day = !*day;
        }
    }

    /// What OK sends; None without a day. An existing alarm keeps all but its time and days.
    pub fn action(&self) -> Option<LmsAction> {
        // LMS counts from Sunday.
        let days: Vec<u8> = (0..7u8)
            .filter(|lms| self.days[usize::from((lms + 6) % 7)])
            .collect();
        if days.is_empty() {
            return None;
        }
        let spec = AlarmSpec {
            time: Duration::from_secs(u64::from(self.hour) * 3600 + u64::from(self.minute) * 60),
            days,
            ..self.base.clone()
        };
        Some(match &self.id {
            Some(id) => LmsAction::AlarmUpdate {
                id: id.clone(),
                spec,
            },
            None => LmsAction::AlarmAdd(spec),
        })
    }
}

/// Period of the timer that repeats a held ▲▼ key.
pub const REPEAT_TICK: Duration = Duration::from_millis(50);
/// Held this long, a key starts to repeat.
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_SLOW: Duration = Duration::from_millis(150);
/// Repeats at the slow pace before the fast one.
const SLOW_REPEATS: u32 = 10;
const REPEAT_FAST: Duration = Duration::from_millis(50);

/// The repeats of a held key, counted in timer ticks: a late tick slows the scroll down
/// rather than making it jump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeat {
    pub field: Field,
    pub delta: i32,
    ticks: u32,
    done: u32,
}

impl Repeat {
    pub fn new(field: Field, delta: i32) -> Self {
        Self {
            field,
            delta,
            ticks: 0,
            done: 0,
        }
    }

    /// The steps due at this tick.
    pub fn tick(&mut self) -> u32 {
        self.ticks += 1;
        let due = due(REPEAT_TICK * self.ticks);
        let steps = due - self.done;
        self.done = due;
        steps
    }
}

/// The repeats due after a key was held for `held`.
fn due(held: Duration) -> u32 {
    let Some(past) = held.checked_sub(REPEAT_DELAY) else {
        return 0;
    };
    let slow_span = REPEAT_SLOW * SLOW_REPEATS;
    match past.checked_sub(slow_span) {
        None => 1 + (past.as_millis() / REPEAT_SLOW.as_millis()) as u32,
        Some(fast) => SLOW_REPEATS + 1 + (fast.as_millis() / REPEAT_FAST.as_millis()) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alarm() -> LmsAlarm {
        LmsAlarm {
            id: "a1".into(),
            station: Some("Radio Nova".into()),
            spec: AlarmSpec {
                time: Duration::from_secs(6 * 3600 + 45 * 60),
                days: vec![1, 2, 3, 4, 5],
                enabled: false,
                repeat: true,
                volume: Some(35),
                url: Some("http://radio/nova".into()),
                shuffle: None,
            },
        }
    }

    #[test]
    fn an_existing_alarm_opens_on_its_time_and_days() {
        let editor = Editor::existing(&alarm());
        assert_eq!((editor.hour(), editor.minute()), (6, 45));
        assert_eq!(editor.days(), [true, true, true, true, true, false, false]);
        let mut sunday = alarm();
        sunday.spec.days = vec![0, 9];
        assert_eq!(
            Editor::existing(&sunday).days(),
            [false, false, false, false, false, false, true]
        );
    }

    #[test]
    fn a_new_alarm_is_seven_on_weekdays() {
        let editor = Editor::new_alarm();
        assert_eq!((editor.hour(), editor.minute()), (7, 0));
        assert_eq!(editor.days(), [true, true, true, true, true, false, false]);
        assert_eq!(
            editor.action(),
            Some(LmsAction::AlarmAdd(AlarmSpec {
                time: Duration::from_secs(7 * 3600),
                days: vec![1, 2, 3, 4, 5],
                enabled: true,
                repeat: true,
                volume: None,
                url: None,
                shuffle: None,
            }))
        );
    }

    #[test]
    fn steps_wrap_without_carry() {
        let mut editor = Editor::existing(&alarm());
        editor.step(Field::Minute, 14);
        assert_eq!((editor.hour(), editor.minute()), (6, 59));
        editor.step(Field::Minute, 1);
        assert_eq!((editor.hour(), editor.minute()), (6, 0));
        editor.step(Field::Minute, -1);
        assert_eq!((editor.hour(), editor.minute()), (6, 59));
        editor.step(Field::Hour, 17);
        assert_eq!((editor.hour(), editor.minute()), (23, 59));
        editor.step(Field::Hour, 1);
        assert_eq!((editor.hour(), editor.minute()), (0, 59));
        editor.step(Field::Hour, -1);
        assert_eq!(editor.hour(), 23);
        editor.step(Field::Minute, -125);
        assert_eq!((editor.hour(), editor.minute()), (23, 54));
        editor.step(Field::Hour, i32::MIN);
        assert!(editor.hour() < 24);
    }

    #[test]
    fn a_tap_toggles_one_day() {
        let mut editor = Editor::existing(&alarm());
        editor.toggle_day(6);
        editor.toggle_day(0);
        editor.toggle_day(7);
        assert_eq!(editor.days(), [false, true, true, true, true, false, true]);
        editor.toggle_day(6);
        assert_eq!(editor.days(), [false, true, true, true, true, false, false]);
    }

    #[test]
    fn ok_keeps_all_but_the_time_and_days() {
        let mut editor = Editor::existing(&alarm());
        editor.step(Field::Hour, 1);
        editor.step(Field::Minute, 1);
        editor.toggle_day(0);
        editor.toggle_day(6);
        let mut spec = alarm().spec;
        spec.time = Duration::from_secs(7 * 3600 + 46 * 60);
        spec.days = vec![0, 2, 3, 4, 5];
        assert_eq!(
            editor.action(),
            Some(LmsAction::AlarmUpdate {
                id: "a1".into(),
                spec
            })
        );
    }

    #[test]
    fn ok_without_a_day_sends_nothing() {
        let mut editor = Editor::new_alarm();
        for day in 0..5 {
            editor.toggle_day(day);
        }
        assert_eq!(editor.action(), None);
    }

    fn run(ticks: u32) -> Vec<u32> {
        let mut repeat = Repeat::new(Field::Hour, 1);
        (0..ticks).map(|_| repeat.tick()).collect()
    }

    #[test]
    fn a_held_key_waits_then_repeats_faster() {
        let steps = run(80);
        let first = steps.iter().position(|s| *s > 0).unwrap();
        assert_eq!(REPEAT_TICK * (first as u32 + 1), REPEAT_DELAY);
        // Ticks between the repeats: three while slow, then one.
        let at: Vec<usize> = steps
            .iter()
            .enumerate()
            .filter(|(_, s)| **s > 0)
            .map(|(i, _)| i)
            .collect();
        let gaps: Vec<usize> = at.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(
            gaps[..SLOW_REPEATS as usize].iter().all(|g| *g == 3),
            "{gaps:?}"
        );
        assert!(
            gaps[SLOW_REPEATS as usize..].iter().all(|g| *g == 1),
            "{gaps:?}"
        );
        assert!(steps.iter().all(|s| *s <= 1));
        assert_eq!(steps.iter().sum::<u32>(), due(REPEAT_TICK * 80));
    }

    #[test]
    fn no_repeat_before_the_delay() {
        assert_eq!(due(Duration::ZERO), 0);
        assert_eq!(due(REPEAT_DELAY - Duration::from_millis(1)), 0);
        assert_eq!(due(REPEAT_DELAY), 1);
        assert_eq!(due(REPEAT_DELAY + REPEAT_SLOW), 2);
    }
}
