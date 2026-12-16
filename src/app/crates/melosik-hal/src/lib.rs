//! Hardware traits, one module per domain.

pub mod audio;
pub mod backlight;
#[cfg(feature = "fake")]
pub mod fake;
pub mod gauge;
pub mod input;
pub mod light;
pub mod rtc;

pub use audio::*;
pub use backlight::*;
pub use gauge::*;
pub use input::*;
pub use light::*;
pub use rtc::*;
