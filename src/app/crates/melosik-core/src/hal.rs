// Placeholders: filled by the hardware adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonId;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatteryReading;

/// adapters → io thread.
#[derive(Clone, Debug, PartialEq)]
pub enum HalEvent {
    Button { id: ButtonId, pressed: bool },
    Knob { delta: i32 },
    Light { lux: f32 },
    Battery(BatteryReading),
}
