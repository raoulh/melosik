//! The firmware the board image carries.

use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::uf2::Firmware;

pub const LEDS: [&str; 2] = ["grb", "rgb"];

pub struct Image {
    pub firmware: Firmware,
    pub version: String,
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Order of the colors of the status LED on the bridge of this board: `led=` in bridge.conf.
pub fn led(conf: &Path) -> Result<String, String> {
    let text = read(conf)?;
    let value = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("led="))
        .map(str::trim);
    match value {
        Some(led) if LEDS.contains(&led) => Ok(led.to_owned()),
        _ => Err(format!("{}: led= must be grb or rgb", conf.display())),
    }
}

pub fn load(dir: &Path, led: &str) -> Result<Image, String> {
    let name = format!("melosik-bridge-{led}.uf2");
    let path = dir.join(&name);
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let sums = read(&dir.join("SHA256SUMS"))?;
    let sum: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !sums
        .lines()
        .any(|line| line.split_once("  ") == Some((&sum, &name)))
    {
        return Err(format!("{name}: wrong checksum"));
    }
    let firmware = Firmware::parse(&bytes).map_err(|e| format!("{name}: {e}"))?;
    let version = format!("{}.{led}", read(&dir.join("version"))?.trim());
    if firmware.version.as_deref() != Some(&version) {
        return Err(format!("{name}: does not say it is version {version}"));
    }
    Ok(Image { firmware, version })
}
