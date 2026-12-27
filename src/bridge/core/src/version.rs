//! How a firmware file says which version it holds.

/// What comes right before the version in the firmware file, closed by a zero byte. The update
/// tool and the check of the board image look for it in the file.
pub const MARK: &str = "melosik-bridge-version=";
