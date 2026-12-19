// Placeholders: filled by the alarm scheduler.
#[derive(Clone, Debug, PartialEq)]
pub struct AlarmEdit;
#[derive(Clone, Debug, PartialEq)]
pub struct AlarmView;

/// Day of the next alarm, relative to the local date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlarmDay {
    Today,
    Tomorrow,
    /// 0 is Monday.
    Weekday(u8),
}

/// The next alarm that will ring, as shown on the clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextAlarm {
    pub hour: u8,
    pub minute: u8,
    pub day: AlarmDay,
    /// Station or playlist it plays; empty for the local sound.
    pub source: String,
}
