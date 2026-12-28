//! Puts memory.x on the linker search path; only the firmware target links with it. Gives the
//! firmware its version, with the LED order: the two are not interchangeable on a board.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("memory.x"), include_bytes!("memory.x")).expect("write memory.x");
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=memory.x");

    let version = env::var("MELOSIK_BRIDGE_VERSION")
        .unwrap_or_else(|_| concat!(env!("CARGO_PKG_VERSION"), "+dev").into());
    let led = match env::var_os("CARGO_FEATURE_LED_RGB") {
        Some(_) => "rgb",
        None => "grb",
    };
    println!("cargo:rustc-env=BRIDGE_VERSION={version}.{led}");
    println!("cargo:rerun-if-env-changed=MELOSIK_BRIDGE_VERSION");
}
