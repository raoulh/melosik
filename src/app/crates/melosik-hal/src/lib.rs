//! Hardware traits, one module per domain.

pub mod audio;
pub mod backlight;
pub mod debounce;
#[cfg(feature = "fake")]
pub mod fake;
pub mod gauge;
pub mod input;
pub mod light;
pub mod notch;
pub mod quadrature;
pub mod rtc;
pub mod status_port;

pub use audio::*;
pub use backlight::*;
pub use debounce::Debouncer;
pub use gauge::*;
pub use input::*;
pub use light::*;
pub use notch::NotchCounter;
pub use quadrature::QuadratureDecoder;
pub use rtc::*;
pub use status_port::*;
