//! The time settings of the device: what the screens show and ask.

/// Read from the device. A device without them has no such setting, not an empty one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockSettings {
    /// IANA name, as the device gives it.
    pub zone: String,
    /// The network sets the clock: it takes no step by hand.
    pub network_time: bool,
    /// The network has set the clock since the device started.
    pub synced: bool,
    /// The last change, when the device did not take it.
    pub failed: Option<ClockChange>,
    /// Changes of the zone and of `network_time` that have ended since the start, taken or not: a
    /// screen waits for its own by it.
    pub changes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClockChange {
    Zone(String),
    NetworkTime(bool),
    Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockField {
    Hour,
    Minute,
    Day,
    Month,
    Year,
}

/// One notch of one field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockStep {
    pub field: ClockField,
    pub up: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClockCommand {
    /// A page shows these settings: they are read again now and then for as long as it does.
    Watch(bool),
    Zone(String),
    NetworkTime(bool),
    Step(ClockStep),
}
