/// The physical buttons; the knob turns are `HalEvent::Knob`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonId {
    Snooze,
    Standby,
    KnobButton,
}

/// Where the power comes from, as far as the gauge can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerSource {
    Mains,
    Battery,
    /// No current reading configured: charge and discharge cannot be told apart.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatteryReading {
    pub voltage_mv: u32,
    /// Positive while charging, whatever the sign convention of the gauge.
    pub current_ma: Option<i32>,
    pub source: PowerSource,
    pub percent: u8,
}

/// adapters → io thread.
#[derive(Clone, Debug, PartialEq)]
pub enum HalEvent {
    Button { id: ButtonId, pressed: bool },
    Knob { delta: i32 },
    Light { lux: f32 },
    Battery(BatteryReading),
}
