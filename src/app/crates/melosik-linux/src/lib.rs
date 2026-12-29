pub mod alsa;
pub mod backlight;
pub mod evdev;
pub mod file_output;
pub mod gauge;
pub mod gpio;
pub mod keyboard;
pub mod light;
pub mod rtc;
pub mod serial;
mod sysfs;
pub mod system;
pub mod usage;
pub mod wired;

/// Standard sysfs class directories, not board paths: the devices in them come from the config.
pub const HWMON_CLASS: &str = "/sys/class/hwmon";
pub const RTC_CLASS: &str = "/sys/class/rtc";
pub const NET_CLASS: &str = "/sys/class/net";
