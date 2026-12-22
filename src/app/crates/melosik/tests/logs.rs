//! The global subscriber can only be installed once: this process installs the default one,
//! with the decoders named, and reads what it prints from outside.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::Command;

use melosik_config::Log;

/// Set in the child: the filter it installs, empty for the default.
const CHILD: &str = "MELOSIK_LOGS_CHILD";

/// Runs the test named `name` again as a child that logs, and returns its output.
fn printed(name: &str, filter: &str) -> String {
    let out = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env(CHILD, filter)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// In the child, logs as a decoder does on each packet of a corrupt stream.
fn child() -> bool {
    let Ok(filter) = std::env::var(CHILD) else {
        return false;
    };
    melosik::logs::init(&Log {
        filter: (!filter.is_empty()).then_some(filter),
        ..Log::default()
    });
    for packet in 0..5000 {
        log::warn!(target: "symphonia_bundle_flac::parser", "bad packet {packet}");
    }
    log::info!(target: "symphonia_core::probe", "probed");
    tracing::info!("the engine speaks");
    true
}

#[test]
fn a_corrupt_stream_logs_nothing_by_default() {
    if child() {
        return;
    }
    let text = printed("a_corrupt_stream_logs_nothing_by_default", "");
    assert!(!text.contains("bad packet"), "{text}");
    assert!(text.contains("the engine speaks"), "{text}");
}

#[test]
fn decoders_named_in_the_filter_are_shown_within_the_budget() {
    if child() {
        return;
    }
    let text = printed(
        "decoders_named_in_the_filter_are_shown_within_the_budget",
        "info,symphonia=warn",
    );
    assert!(
        text.contains("WARN symphonia_bundle_flac::parser: bad packet 0"),
        "{text}"
    );
    // The loop may cross a second or two on a loaded host, never five hundred.
    let shown = text.matches("bad packet").count();
    assert!((10..500).contains(&shown), "{shown} lines");
    assert!(!text.contains("probed"), "{text}");
    assert!(text.contains("the engine speaks"), "{text}");
}
