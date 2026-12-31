//! The alarm editor (D7-B): the time, the days and the volume of one alarm, sent to LMS on OK.
//! Pure: the caller owns the timer of the long press.

use std::time::Duration;

use melosik_core::{AlarmSpec, CURRENT_PLAYLIST, LmsAction, LmsAlarm, LmsFailure};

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

/// LMS gives the volume an alarm rings at: an own one equal to the default reads as the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlarmVolume {
    Default,
    Own(u8),
}

impl AlarmVolume {
    fn follows(self, default: Option<u8>) -> bool {
        match self {
            AlarmVolume::Default => true,
            AlarmVolume::Own(v) => Some(v) == default,
        }
    }

    fn of(alarm: &LmsAlarm, default: Option<u8>) -> Self {
        match alarm.spec.volume {
            Some(v) if Some(v) != default => AlarmVolume::Own(v),
            _ => AlarmVolume::Default,
        }
    }
}

/// The hour and the minute an alarm rings at.
fn clock(spec: &AlarmSpec) -> (u8, u8) {
    let minutes = spec.time.as_secs() / 60 % (24 * 60);
    ((minutes / 60) as u8, (minutes % 60) as u8)
}

/// Monday first, where LMS counts from Sunday.
fn week(spec: &AlarmSpec) -> [bool; 7] {
    let mut days = [false; 7];
    for d in spec.days.iter().filter(|d| **d < 7) {
        days[usize::from((d + 6) % 7)] = true;
    }
    days
}

/// What the user changed in this editor, a value put back included: the lists read later leave
/// it alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Touched {
    /// The hour and the minute are one value: following each alone would make a time nobody set.
    time: bool,
    days: bool,
    repeat: bool,
}

impl Touched {
    fn schedule(self) -> bool {
        self.time || self.days || self.repeat
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    /// None: a new alarm.
    id: Option<String>,
    /// What OK sends besides the time, the days and the volume.
    base: AlarmSpec,
    /// The name of the source, None when not known.
    station: Option<String>,
    /// The source was chosen in this editor.
    picked: bool,
    /// The volume LMS holds: OK sends a volume only when it moved from it. None once a request
    /// that carried a volume failed: LMS may have applied it.
    opened_volume: Option<AlarmVolume>,
    volume: AlarmVolume,
    /// The request without an answer yet carries a volume.
    volume_sent: bool,
    /// The alarm that already replaces this one, its deletion having failed.
    copy: Option<String>,
    hour: u8,
    minute: u8,
    /// Monday first.
    days: [bool; 7],
    touched: Touched,
    /// The alarm was on when the editor opened, or in a list read since.
    seen_on: bool,
    /// OK was sent and has no answer yet.
    pub(crate) saving: bool,
    pub(crate) failure: Option<LmsFailure>,
}

impl Editor {
    /// `default` is the default alarm volume, None while unknown.
    pub fn existing(alarm: &LmsAlarm, default: Option<u8>) -> Self {
        let volume = AlarmVolume::of(alarm, default);
        let (hour, minute) = clock(&alarm.spec);
        Self {
            id: Some(alarm.id.clone()),
            base: alarm.spec.clone(),
            station: alarm.station.clone(),
            picked: false,
            opened_volume: Some(volume),
            volume,
            volume_sent: false,
            copy: None,
            hour,
            minute,
            days: week(&alarm.spec),
            touched: Touched::default(),
            seen_on: alarm.spec.enabled,
            saving: false,
            failure: None,
        }
    }

    /// 07:00 from Monday to Friday, on and repeating, with the default volume and no URL.
    pub fn new_alarm() -> Self {
        Self {
            id: None,
            base: AlarmSpec {
                enabled: true,
                repeat: true,
                ..AlarmSpec::default()
            },
            station: None,
            picked: false,
            opened_volume: Some(AlarmVolume::Default),
            volume: AlarmVolume::Default,
            volume_sent: false,
            copy: None,
            hour: 7,
            minute: 0,
            days: [true, true, true, true, true, false, false],
            touched: Touched::default(),
            seen_on: true,
            saving: false,
            failure: None,
        }
    }

    /// None for a new alarm.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// Whether the server holds this alarm and the one that replaces it.
    pub(crate) fn half_replaced(&self) -> bool {
        self.copy.is_some()
    }

    /// What the alarm plays, None for the current playlist.
    pub fn url(&self) -> Option<&str> {
        self.base.url.as_deref()
    }

    pub fn station(&self) -> Option<&str> {
        self.station.as_deref()
    }

    pub fn source(&mut self, url: Option<String>, name: Option<String>) {
        self.base.url = url;
        self.base.picked.clone_from(&name);
        self.station = name;
        self.picked = true;
        self.failure = None;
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
        self.touched.time = true;
        self.failure = None;
    }

    /// The alarm rings on the next of its days, then turns itself off.
    pub fn once(&self) -> bool {
        !self.base.repeat
    }

    pub fn toggle_once(&mut self) {
        self.base.repeat = !self.base.repeat;
        self.touched.repeat = true;
        self.failure = None;
    }

    /// `index` counts from Monday.
    pub fn toggle_day(&mut self, index: usize) {
        if let Some(day) = self.days.get_mut(index) {
            *day = !*day;
            self.touched.days = true;
            self.failure = None;
        }
    }

    /// The volume the alarm rings at; None while the default it follows is unknown.
    pub fn volume(&self, default: Option<u8>) -> Option<u8> {
        match self.volume {
            AlarmVolume::Default => default,
            AlarmVolume::Own(v) => Some(v),
        }
    }

    pub fn follows(&self, default: Option<u8>) -> bool {
        self.volume.follows(default)
    }

    /// False when the volume did not move.
    pub fn step_volume(&mut self, delta: i32, default: Option<u8>) -> bool {
        let Some(volume) = self.volume(default) else {
            return false;
        };
        let next = stepped(volume, delta);
        if next == volume {
            return false;
        }
        self.volume = AlarmVolume::Own(next);
        self.failure = None;
        true
    }

    /// False when the alarm already follows the default.
    pub fn use_default(&mut self, default: u8) -> bool {
        if self.follows(Some(default)) {
            return false;
        }
        self.volume = AlarmVolume::Default;
        self.failure = None;
        true
    }

    /// Takes from the list read last all the user has not touched: OK sends it back, over what
    /// was changed elsewhere since the editor opened. `switched` is the state a switch of the list
    /// asked for and LMS has not confirmed: `alarms` may be older than it.
    ///
    /// Nothing shown moves while a request waits: the screen shows what was sent. After a
    /// failure LMS may hold that request or not, and the list tells which; what was touched is
    /// sent again.
    pub(crate) fn refresh(
        &mut self,
        alarms: &[LmsAlarm],
        default: Option<u8>,
        switched: Option<bool>,
    ) {
        let find = |id: Option<&str>| alarms.iter().find(|a| Some(a.id.as_str()) == id);
        let Some(alarm) = find(self.id.as_deref()) else {
            return;
        };
        // With a copy left behind, one of the two turned off elsewhere leaves the other to ring:
        // the next OK keeps only one, which must ring too.
        let copy_on = find(self.copy.as_deref()).is_some_and(|copy| copy.spec.enabled);
        let enabled = switched.unwrap_or(alarm.spec.enabled) || copy_on;
        // Also while a request waits: it may fail once the alarm has rung.
        self.seen_on |= enabled;
        if self.saving {
            return;
        }
        if !self.touched.time {
            (self.hour, self.minute) = clock(&alarm.spec);
        }
        if !self.touched.days {
            self.days = week(&alarm.spec);
        }
        if !self.touched.repeat {
            self.base.repeat = alarm.spec.repeat;
        }
        self.base.enabled = enabled;
        self.base.shuffle = alarm.spec.shuffle;
        if !self.picked {
            self.base.url.clone_from(&alarm.spec.url);
            self.station.clone_from(&alarm.station);
        }
        self.refresh_volume(alarms, default);
    }

    /// A default and the volumes read with it come in separate updates, and either may move
    /// alone: whether the alarm follows the default is only known by comparing the last of both.
    pub(crate) fn refresh_volume(&mut self, alarms: &[LmsAlarm], default: Option<u8>) {
        let Some(alarm) = alarms.iter().find(|a| Some(a.id.as_str()) == self.id()) else {
            return;
        };
        if !self.saving && self.opened_volume == Some(self.volume) {
            self.volume = AlarmVolume::of(alarm, default);
            self.opened_volume = Some(self.volume);
        }
    }

    /// The request of OK, the editor then waiting for its answer; None without a day.
    pub(crate) fn send(&mut self, default: Option<u8>) -> Option<LmsAction> {
        let action = self.action(default)?;
        self.volume_sent = match &action {
            LmsAction::AlarmUpdate { spec, .. } => spec.volume.is_some(),
            LmsAction::AlarmReplace { .. } => true,
            _ => false,
        };
        self.saving = true;
        self.failure = None;
        Some(action)
    }

    pub(crate) fn failed(&mut self, failure: &LmsFailure) {
        // A busy queue and an expired request never reached LMS.
        let reached = !matches!(failure, LmsFailure::Busy | LmsFailure::Expired);
        if reached && self.volume_sent {
            self.opened_volume = None;
        }
        if let LmsFailure::AlarmLeft { copy, .. } = failure {
            self.copy = Some(copy.clone());
        }
        self.saving = false;
        self.failure = Some(failure.clone());
    }

    /// What OK sends; None without a day. An existing alarm keeps all but what was edited. One that
    /// was seen on since the editor opened, and went off, by its ring or from elsewhere, is turned
    /// on again with a new time, day or repeat: whoever set them expects it to ring.
    pub(crate) fn action(&self, default: Option<u8>) -> Option<LmsAction> {
        // LMS counts from Sunday.
        let days: Vec<u8> = (0..7u8)
            .filter(|lms| self.days[usize::from((lms + 6) % 7)])
            .collect();
        if days.is_empty() {
            return None;
        }
        let follows = self.volume.follows(default);
        let moved = self
            .opened_volume
            .is_none_or(|opened| self.volume != opened && !(follows && opened.follows(default)));
        let mut spec = AlarmSpec {
            time: Duration::from_secs(u64::from(self.hour) * 3600 + u64::from(self.minute) * 60),
            days,
            volume: match self.volume {
                AlarmVolume::Own(v) if moved && !follows => Some(v),
                _ => None,
            },
            enabled: self.base.enabled || (self.seen_on && self.touched.schedule()),
            ..self.base.clone()
        };
        // A URL left out keeps the one LMS has.
        if self.picked && spec.url.is_none() {
            spec.url = Some(CURRENT_PLAYLIST.to_owned());
        }
        let Some(id) = self.id.clone() else {
            return Some(LmsAction::AlarmAdd(spec));
        };
        // With a copy left behind, an update would leave two alarms ringing.
        Some(if self.copy.is_some() || (moved && follows) {
            LmsAction::AlarmReplace {
                id,
                copy: self.copy.clone(),
                spec,
                default,
                keep: false,
            }
        } else {
            LmsAction::AlarmUpdate { id, spec }
        })
    }
}

/// The least the user can set, so that an alarm is heard. Another controller may set less.
pub(crate) const MIN_VOLUME: u8 = 10;

/// `volume` moved by `delta`, kept within the minimum and 100. One already under the minimum
/// only goes up, to it.
pub(crate) fn stepped(volume: u8, delta: i32) -> u8 {
    if volume < MIN_VOLUME {
        return if delta > 0 { MIN_VOLUME } else { volume };
    }
    let moved = i32::from(volume).saturating_add(delta);
    moved.clamp(i32::from(MIN_VOLUME), 100) as u8
}

/// Period of the timer that repeats a held key.
pub const REPEAT_TICK: Duration = Duration::from_millis(50);
/// Held this long, a key starts to repeat.
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_SLOW: Duration = Duration::from_millis(150);
/// Repeats at the slow pace before the fast one.
const SLOW_REPEATS: u32 = 10;
const REPEAT_FAST: Duration = Duration::from_millis(50);

/// The repeats of a held key, counted in timer ticks: a late tick slows the scroll down
/// rather than making it jump.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repeat {
    ticks: u32,
    done: u32,
}

impl Repeat {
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
    use melosik_core::BUILT_IN_SOUND;

    use super::*;

    const DEFAULT: Option<u8> = Some(40);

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
                picked: None,
            },
        }
    }

    #[test]
    fn an_existing_alarm_opens_on_its_time_and_days() {
        let editor = Editor::existing(&alarm(), DEFAULT);
        assert_eq!((editor.hour(), editor.minute()), (6, 45));
        assert_eq!(editor.days(), [true, true, true, true, true, false, false]);
        let mut sunday = alarm();
        sunday.spec.days = vec![0, 9];
        assert_eq!(
            Editor::existing(&sunday, DEFAULT).days(),
            [false, false, false, false, false, false, true]
        );
    }

    #[test]
    fn a_new_alarm_is_seven_on_weekdays() {
        let editor = Editor::new_alarm();
        assert_eq!((editor.hour(), editor.minute()), (7, 0));
        assert_eq!(editor.days(), [true, true, true, true, true, false, false]);
        assert_eq!(
            editor.action(DEFAULT),
            Some(LmsAction::AlarmAdd(AlarmSpec {
                time: Duration::from_secs(7 * 3600),
                days: vec![1, 2, 3, 4, 5],
                enabled: true,
                repeat: true,
                volume: None,
                url: None,
                shuffle: None,
                picked: None,
            }))
        );
    }

    #[test]
    fn steps_wrap_without_carry() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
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
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        editor.toggle_day(6);
        editor.toggle_day(0);
        editor.toggle_day(7);
        assert_eq!(editor.days(), [false, true, true, true, true, false, true]);
        editor.toggle_day(6);
        assert_eq!(editor.days(), [false, true, true, true, true, false, false]);
    }

    #[test]
    fn once_is_sent_with_the_days_as_they_are() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        assert!(!editor.once());
        editor.toggle_once();
        assert!(editor.once());
        let Some(LmsAction::AlarmUpdate { spec, .. }) = editor.action(DEFAULT) else {
            panic!("an existing alarm is updated");
        };
        assert!(!spec.repeat);
        assert_eq!(spec.days, vec![1, 2, 3, 4, 5]);
        editor.toggle_once();
        assert!(!editor.once());
    }

    #[test]
    fn ok_keeps_all_but_the_time_and_days() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        editor.step(Field::Hour, 1);
        editor.step(Field::Minute, 1);
        editor.toggle_day(0);
        editor.toggle_day(6);
        let mut spec = alarm().spec;
        spec.time = Duration::from_secs(7 * 3600 + 46 * 60);
        spec.days = vec![0, 2, 3, 4, 5];
        // Sent back, the volume read would become the alarm's own.
        spec.volume = None;
        assert_eq!(
            editor.action(DEFAULT),
            Some(LmsAction::AlarmUpdate {
                id: "a1".into(),
                spec
            })
        );
    }

    #[test]
    fn a_source_picked_leaves_with_ok_and_its_name() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        assert_eq!(editor.url(), Some("http://radio/nova"));
        editor.source(
            Some("db:album.title=Kind".into()),
            Some("Kind of Blue".into()),
        );
        assert_eq!(editor.station(), Some("Kind of Blue"));
        let mut spec = alarm().spec;
        spec.volume = None;
        spec.url = Some("db:album.title=Kind".into());
        spec.picked = Some("Kind of Blue".into());
        assert_eq!(
            editor.action(DEFAULT),
            Some(LmsAction::AlarmUpdate {
                id: "a1".into(),
                spec
            })
        );
        // A second choice leaves nothing of the first one's name.
        editor.source(Some(BUILT_IN_SOUND.into()), None);
        assert_eq!(editor.station(), None);
        let Some(LmsAction::AlarmUpdate { spec, .. }) = editor.action(DEFAULT) else {
            panic!("no update");
        };
        assert_eq!(
            (spec.url.as_deref(), spec.picked),
            (Some(BUILT_IN_SOUND), None)
        );
    }

    fn sent_volume(editor: &Editor, default: Option<u8>) -> Option<u8> {
        match editor.action(default) {
            Some(LmsAction::AlarmUpdate { id, spec }) if id == "a1" => spec.volume,
            other => panic!("not an update: {other:?}"),
        }
    }

    #[test]
    fn ok_sends_a_volume_only_when_it_moved() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        assert_eq!(editor.volume(DEFAULT), Some(35));
        assert!(!editor.follows(DEFAULT));
        assert_eq!(sent_volume(&editor, DEFAULT), None);
        assert!(editor.step_volume(2, DEFAULT));
        assert_eq!(editor.volume(DEFAULT), Some(37));
        assert_eq!(sent_volume(&editor, DEFAULT), Some(37));
        assert!(editor.step_volume(-2, DEFAULT));
        assert_eq!(sent_volume(&editor, DEFAULT), None, "back where it opened");
    }

    #[test]
    fn an_alarm_at_the_default_follows_it_until_moved() {
        let mut editor = Editor::existing(&alarm(), Some(35));
        assert!(editor.follows(Some(35)));
        assert_eq!(editor.volume(Some(50)), Some(50), "the default moved");
        assert_eq!(sent_volume(&editor, Some(50)), None);
        assert!(!editor.use_default(35), "already on");
        assert!(editor.step_volume(-2, Some(35)));
        assert_eq!(sent_volume(&editor, Some(35)), Some(33));
        assert!(editor.use_default(35));
        assert_eq!(sent_volume(&editor, Some(35)), None);
        assert!(editor.step_volume(-2, Some(35)));
        assert!(editor.step_volume(2, Some(35)));
        assert!(editor.follows(Some(35)));
        assert_eq!(sent_volume(&editor, Some(35)), None);
    }

    #[test]
    fn use_default_replaces_the_alarm_and_does_not_send_a_volume() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        assert!(editor.use_default(40));
        assert!(editor.follows(DEFAULT));
        let mut spec = alarm().spec;
        spec.volume = None;
        let replaced = Some(LmsAction::AlarmReplace {
            id: "a1".into(),
            copy: None,
            spec,
            default: Some(40),
            keep: false,
        });
        assert_eq!(editor.action(DEFAULT), replaced);
        // Stepped onto the default, the switch shows on: OK does the same.
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        assert!(editor.step_volume(5, DEFAULT));
        assert_eq!(editor.action(DEFAULT), replaced);
    }

    fn failed_with(editor: &mut Editor, failure: LmsFailure) {
        assert!(editor.send(DEFAULT).is_some());
        assert!(editor.saving);
        editor.failed(&failure);
        assert!(!editor.saving);
        assert_eq!(editor.failure, Some(failure));
    }

    fn refused() -> LmsFailure {
        LmsFailure::Failed("no".into())
    }

    #[test]
    fn after_a_failed_volume_change_ok_sends_what_is_shown() {
        for failure in [refused(), LmsFailure::NotConnected] {
            let mut editor = Editor::existing(&alarm(), DEFAULT);
            assert!(editor.step_volume(10, DEFAULT));
            failed_with(&mut editor, failure.clone());
            assert!(editor.step_volume(-10, DEFAULT));
            assert_eq!(sent_volume(&editor, DEFAULT), Some(35));
            // Still unknown after a failure of another kind.
            failed_with(&mut editor, LmsFailure::Busy);
            assert_eq!(sent_volume(&editor, DEFAULT), Some(35));

            let mut editor = Editor::existing(&alarm(), Some(35));
            assert!(editor.step_volume(10, Some(35)));
            failed_with(&mut editor, failure);
            assert!(editor.use_default(35));
            let mut spec = alarm().spec;
            spec.volume = None;
            for default in [Some(35), None] {
                assert_eq!(
                    editor.action(default),
                    Some(LmsAction::AlarmReplace {
                        id: "a1".into(),
                        copy: None,
                        spec: spec.clone(),
                        default,
                        keep: false,
                    })
                );
            }
        }
    }

    #[test]
    fn a_request_not_sent_or_without_a_volume_forgets_nothing() {
        for failure in [LmsFailure::Busy, LmsFailure::Expired] {
            let mut editor = Editor::existing(&alarm(), DEFAULT);
            assert!(editor.step_volume(10, DEFAULT));
            failed_with(&mut editor, failure);
            assert_eq!(sent_volume(&editor, DEFAULT), Some(45));
            assert!(editor.step_volume(-10, DEFAULT));
            assert_eq!(sent_volume(&editor, DEFAULT), None);
        }
        for failure in [refused(), LmsFailure::NotConnected] {
            let mut editor = Editor::existing(&alarm(), DEFAULT);
            editor.step(Field::Hour, 1);
            failed_with(&mut editor, failure);
            assert_eq!(sent_volume(&editor, DEFAULT), None);
        }
    }

    #[test]
    fn a_copy_left_behind_serves_every_later_ok() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        assert!(editor.use_default(40));
        failed_with(
            &mut editor,
            LmsFailure::AlarmLeft {
                copy: "a2".into(),
                why: "no".into(),
            },
        );
        let replaced = |editor: &Editor| match editor.action(DEFAULT) {
            Some(LmsAction::AlarmReplace {
                id,
                copy: Some(copy),
                spec,
                default: Some(40),
                keep: false,
            }) => (id, copy, spec.volume),
            other => panic!("not a replacement by the copy: {other:?}"),
        };
        let sent = |volume| ("a1".to_string(), "a2".to_string(), volume);
        assert_eq!(replaced(&editor), sent(None));
        for failure in [refused(), LmsFailure::NotConnected, LmsFailure::Busy] {
            failed_with(&mut editor, failure);
            assert_eq!(replaced(&editor), sent(None));
        }
        // The volume it opened on: the copy does not have it.
        assert!(editor.step_volume(-5, DEFAULT));
        assert_eq!(replaced(&editor), sent(Some(35)));
        assert!(editor.step_volume(-5, DEFAULT));
        assert_eq!(replaced(&editor), sent(Some(30)));
    }

    #[test]
    fn a_list_read_later_corrects_only_an_untouched_volume() {
        let at = |id: &str, volume| {
            let mut read = alarm();
            read.id = id.into();
            read.spec.volume = Some(volume);
            read.spec.time = Duration::from_secs(60);
            read
        };
        let new = Some(50);
        let list = [at("a0", 20), at("a1", 50)];
        // The default is already the new one, the alarm still reads the old one.
        let mut editor = Editor::existing(&at("a1", 40), new);
        editor.step(Field::Hour, 5);
        assert!(!editor.follows(new));
        editor.refresh(&list, new, None);
        assert!(editor.follows(new));
        assert_eq!((editor.hour(), editor.minute()), (5, 1));
        assert_eq!(sent_volume(&editor, new), None);

        let mut touched = Editor::existing(&at("a1", 40), new);
        assert!(touched.step_volume(2, new));
        let mut unknown = Editor::existing(&at("a1", 40), new);
        assert!(unknown.step_volume(2, new));
        failed_with(&mut unknown, refused());
        let mut deleted = Editor::existing(&at("a9", 40), new);
        let mut added = Editor::new_alarm();
        for editor in [&mut touched, &mut unknown, &mut deleted, &mut added] {
            let before = editor.clone();
            editor.refresh(&list, new, None);
            assert_eq!(*editor, before);
        }
    }

    #[test]
    fn only_a_current_playlist_picked_is_sent() {
        let url = |editor: &Editor| match editor.action(DEFAULT) {
            Some(LmsAction::AlarmUpdate { spec, .. }) => spec.url,
            other => panic!("not an update: {other:?}"),
        };
        let mut read = alarm();
        read.spec.url = None;
        let mut editor = Editor::existing(&read, DEFAULT);
        editor.step(Field::Hour, 1);
        assert_eq!(url(&editor), None);
        editor.source(None, None);
        assert_eq!(url(&editor).as_deref(), Some("0"));
        assert_eq!(editor.url(), None);
    }

    #[test]
    fn a_list_read_later_changes_the_source_until_one_is_picked() {
        let mut read = alarm();
        read.spec.url = Some("db:album.title=Dummy".into());
        read.station = Some("Dummy".into());
        let list = [read];
        let sent = |editor: &Editor| match editor.action(DEFAULT) {
            Some(LmsAction::AlarmUpdate { spec, .. }) => (spec.url, spec.picked),
            other => panic!("not an update: {other:?}"),
        };
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        editor.step(Field::Hour, 1);
        assert!(editor.step_volume(2, DEFAULT));
        editor.refresh(&list, DEFAULT, None);
        assert_eq!(editor.station(), Some("Dummy"));
        assert_eq!(sent(&editor), (Some("db:album.title=Dummy".into()), None));

        // Also a source whose name is not known.
        let kind = Some("db:album.title=Kind".to_owned());
        for (url, name) in [
            (kind.clone(), Some("Kind of Blue".to_owned())),
            (kind, None),
            (None, None),
        ] {
            let mut picked = Editor::existing(&alarm(), DEFAULT);
            picked.source(url.clone(), name.clone());
            picked.refresh(&list, DEFAULT, None);
            assert_eq!(picked.station(), name.as_deref());
            // The current playlist is asked for by name: left out, LMS keeps the source.
            assert_eq!(sent(&picked), (url.or(Some("0".into())), name));
        }
    }

    fn at(hour: u64, minute: u64) -> Duration {
        Duration::from_secs((hour * 60 + minute) * 60)
    }

    /// `alarm()` after another controller changed all of it.
    fn theirs() -> LmsAlarm {
        LmsAlarm {
            id: "a1".into(),
            station: Some("Dummy".into()),
            spec: AlarmSpec {
                time: at(9, 30),
                days: vec![0, 6],
                enabled: true,
                repeat: false,
                volume: Some(60),
                url: Some("db:album.title=Dummy".into()),
                shuffle: Some(1),
                picked: None,
            },
        }
    }

    /// What OK sends when it leaves the volume alone.
    fn update_to(spec: AlarmSpec) -> Option<LmsAction> {
        Some(LmsAction::AlarmUpdate {
            id: "a1".into(),
            spec: AlarmSpec {
                volume: None,
                ..spec
            },
        })
    }

    /// A change made in the editor, and what it makes of a list read later.
    type Edit = (fn(&mut Editor), fn(&mut AlarmSpec));

    /// Each change of the time, the days or the repeat.
    const EDITS: [Edit; 6] = [
        (|e| e.step(Field::Hour, 1), |s| s.time = at(7, 45)),
        (|e| e.step(Field::Minute, 5), |s| s.time = at(6, 50)),
        (|e| e.toggle_day(6), |s| s.days = vec![0, 1, 2, 3, 4, 5]),
        (Editor::toggle_once, |s| s.repeat = false),
        // Put back where it was, a value is still the user's.
        (
            |e| {
                e.step(Field::Minute, 5);
                e.step(Field::Minute, -5);
            },
            |s| s.time = at(6, 45),
        ),
        (
            |e| {
                e.toggle_day(0);
                e.toggle_day(0);
            },
            |s| s.days = vec![1, 2, 3, 4, 5],
        ),
    ];

    #[test]
    fn ok_sends_back_what_was_changed_elsewhere() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        editor.toggle_day(7);
        editor.refresh(&[theirs()], DEFAULT, None);
        assert_eq!((editor.hour(), editor.minute()), (9, 30));
        assert_eq!(
            editor.days(),
            [false, false, false, false, false, true, true]
        );
        assert!(editor.once());
        assert_eq!(editor.action(DEFAULT), update_to(theirs().spec));
        // And back again: following a list is not a change of the user.
        editor.refresh(&[alarm()], DEFAULT, None);
        assert_eq!(editor.action(DEFAULT), update_to(alarm().spec));
    }

    #[test]
    fn ok_sends_what_was_changed_here_over_the_list() {
        for (index, (edit, change)) in EDITS.into_iter().enumerate() {
            let mut editor = Editor::existing(&alarm(), DEFAULT);
            edit(&mut editor);
            let mut alone = alarm().spec;
            change(&mut alone);
            editor.refresh(&[alarm()], DEFAULT, None);
            assert_eq!(editor.action(DEFAULT), update_to(alone), "edit {index}");
            let mut both = theirs().spec;
            change(&mut both);
            editor.refresh(&[theirs()], DEFAULT, None);
            assert_eq!(editor.action(DEFAULT), update_to(both), "edit {index}");
        }
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        editor.toggle_once();
        editor.toggle_once();
        editor.refresh(&[theirs()], DEFAULT, None);
        assert!(!editor.once(), "put back to every week");
    }

    fn turned(on: bool) -> LmsAlarm {
        let mut read = alarm();
        read.spec.enabled = on;
        read
    }

    /// Each edit, made before and after the lists `reads`, sends the alarm `sent`.
    fn sent_on(opened: bool, reads: &[bool], sent: bool) {
        for (index, (edit, change)) in EDITS.into_iter().enumerate() {
            let mut before = Editor::existing(&turned(opened), DEFAULT);
            edit(&mut before);
            let mut after = Editor::existing(&turned(opened), DEFAULT);
            for read in reads {
                before.refresh(&[turned(*read)], DEFAULT, None);
                after.refresh(&[turned(*read)], DEFAULT, None);
            }
            edit(&mut after);
            let mut spec = turned(sent).spec;
            change(&mut spec);
            for editor in [before, after] {
                assert_eq!(
                    editor.action(DEFAULT),
                    update_to(spec.clone()),
                    "edit {index}, opened {opened}, read {reads:?}"
                );
            }
        }
    }

    #[test]
    fn an_alarm_never_seen_on_stays_off() {
        sent_on(false, &[], false);
        sent_on(false, &[false], false);
        sent_on(false, &[false, false], false);
    }

    /// Off at the opening, turned on elsewhere, then off by its only ring.
    #[test]
    fn an_alarm_turned_on_elsewhere_that_rang_since_is_sent_on() {
        sent_on(false, &[true], true);
        sent_on(false, &[true, false], true);
        sent_on(false, &[true, false, false], true);

        let mut editor = Editor::existing(&turned(false), DEFAULT);
        editor.step(Field::Hour, 1);
        assert!(editor.send(DEFAULT).is_some());
        editor.refresh(&[turned(true)], DEFAULT, None);
        editor.refresh(&[turned(false)], DEFAULT, None);
        editor.failed(&LmsFailure::Expired);
        let mut spec = turned(true).spec;
        spec.time = at(7, 45);
        assert_eq!(editor.action(DEFAULT), update_to(spec), "on while saving");
    }

    /// A one-shot alarm rings while its owner sets its next time: LMS turns it off.
    #[test]
    fn an_alarm_gone_off_since_the_opening_is_sent_on_with_a_new_schedule_only() {
        sent_on(true, &[true], true);
        sent_on(true, &[false], true);

        let mut editor = Editor::existing(&turned(true), DEFAULT);
        editor.refresh(&[turned(false)], DEFAULT, None);
        assert_eq!(editor.action(DEFAULT), update_to(turned(false).spec));
        assert!(editor.step_volume(2, DEFAULT));
        editor.source(None, None);
        let mut spec = turned(false).spec;
        spec.volume = Some(37);
        spec.url = Some(CURRENT_PLAYLIST.into());
        assert_eq!(
            editor.action(DEFAULT),
            Some(LmsAction::AlarmUpdate {
                id: "a1".into(),
                spec
            })
        );
    }

    /// The list may be older than a switch moved just before the editor opened.
    #[test]
    fn a_switch_not_confirmed_yet_counts_more_than_the_list() {
        for on in [true, false] {
            let mut opened = alarm();
            opened.spec.enabled = on;
            let mut read = theirs();
            read.spec.enabled = !on;
            let mut editor = Editor::existing(&opened, DEFAULT);
            editor.refresh(&[read.clone()], DEFAULT, Some(on));
            let mut spec = read.spec.clone();
            spec.enabled = on;
            assert_eq!(editor.action(DEFAULT), update_to(spec));
            editor.refresh(&[read.clone()], DEFAULT, None);
            assert_eq!(editor.action(DEFAULT), update_to(read.spec));
        }
    }

    #[test]
    fn a_list_read_while_saving_waits_for_the_failure() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        editor.step(Field::Hour, 1);
        assert!(editor.send(DEFAULT).is_some());
        let mut waiting = editor.clone();
        waiting.seen_on = true;
        editor.refresh(&[theirs()], DEFAULT, None);
        assert_eq!(editor, waiting);
        for failure in [refused(), LmsFailure::NotConnected, LmsFailure::Expired] {
            editor.failed(&failure);
            editor.refresh(&[theirs()], DEFAULT, None);
            assert_eq!(editor.failure, Some(failure));
            // The time is sent again whether LMS holds it or not.
            let mut spec = theirs().spec;
            spec.time = at(7, 45);
            assert_eq!(editor.action(DEFAULT), update_to(spec));
        }
    }

    #[test]
    fn with_a_copy_left_behind_the_alarm_is_off_only_when_both_are() {
        for (original, copy, sent) in [
            (false, Some(true), true),
            (true, Some(false), true),
            (false, Some(false), false),
            (false, None, false),
        ] {
            let mut opened = alarm();
            opened.spec.enabled = true;
            let mut editor = Editor::existing(&opened, DEFAULT);
            assert!(editor.use_default(40));
            failed_with(
                &mut editor,
                LmsFailure::AlarmLeft {
                    copy: "a2".into(),
                    why: "no".into(),
                },
            );
            let mut list = vec![alarm()];
            list[0].spec.enabled = original;
            list.extend(copy.map(|enabled| {
                let mut left = theirs();
                left.id = "a2".into();
                left.spec.enabled = enabled;
                left
            }));
            editor.refresh(&list, DEFAULT, None);
            let mut spec = alarm().spec;
            spec.volume = None;
            spec.enabled = sent;
            assert_eq!(
                editor.action(DEFAULT),
                Some(LmsAction::AlarmReplace {
                    id: "a1".into(),
                    copy: Some("a2".into()),
                    spec,
                    default: DEFAULT,
                    keep: false,
                }),
                "original {original}, copy {copy:?}"
            );
        }
    }

    #[test]
    fn a_new_alarm_sends_only_an_own_volume() {
        let volume = |e: &Editor| match e.action(DEFAULT) {
            Some(LmsAction::AlarmAdd(spec)) => spec.volume,
            other => panic!("not an add: {other:?}"),
        };
        let mut editor = Editor::new_alarm();
        assert!(editor.step_volume(-10, DEFAULT));
        assert_eq!(volume(&editor), Some(30));
        assert!(editor.use_default(40));
        assert_eq!(volume(&editor), None);
    }

    #[test]
    fn the_volume_stays_within_its_range_and_needs_a_known_default() {
        let mut editor = Editor::existing(&alarm(), DEFAULT);
        assert!(editor.step_volume(i32::MIN, DEFAULT));
        assert_eq!(editor.volume(DEFAULT), Some(MIN_VOLUME));
        assert!(!editor.step_volume(-2, DEFAULT));
        assert!(editor.step_volume(i32::MAX, DEFAULT));
        assert_eq!(editor.volume(DEFAULT), Some(100));
        let mut editor = Editor::new_alarm();
        assert_eq!(editor.volume(None), None);
        assert!(!editor.step_volume(2, None));
    }

    #[test]
    fn any_edit_takes_the_failure_away() {
        let edits: [fn(&mut Editor) -> bool; 5] = [
            |e| {
                e.step(Field::Hour, 1);
                true
            },
            |e| {
                e.toggle_day(0);
                true
            },
            |e| {
                e.toggle_once();
                true
            },
            |e| e.step_volume(2, DEFAULT),
            |e| e.use_default(40),
        ];
        for edit in edits {
            let mut editor = Editor::existing(&alarm(), DEFAULT);
            editor.failure = Some(LmsFailure::Busy);
            assert!(edit(&mut editor));
            assert_eq!(editor.failure, None);
        }
    }

    #[test]
    fn ok_without_a_day_sends_nothing() {
        let mut editor = Editor::new_alarm();
        for day in 0..5 {
            editor.toggle_day(day);
        }
        assert_eq!(editor.action(DEFAULT), None);
    }

    fn run(ticks: u32) -> Vec<u32> {
        let mut repeat = Repeat::default();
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
