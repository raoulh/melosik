// The helpers below are not #[test] functions, which clippy.toml exempts.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::Command;

use melosik_bench::{CSV_HEADER, Scene};

fn temp_path(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path
}

fn run_offscreen(binary: &str, variant: &str) {
    let csv = temp_path(&format!("{variant}.csv"));
    let output = Command::new(binary)
        .args([
            "--backend",
            "offscreen",
            "--frames",
            "12",
            "--size",
            "480x480",
            "--label",
            "test",
        ])
        .arg("--csv")
        .arg(&csv)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let text = std::fs::read_to_string(&csv).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(CSV_HEADER));
    let columns = CSV_HEADER.split(',').count();
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), Scene::ALL.len());
    for (row, scene) in rows.iter().zip(Scene::ALL) {
        assert_eq!(row.len(), columns, "{row:?}");
        assert_eq!(row[0], variant);
        assert_eq!(row[1], "test");
        assert_eq!(row[2], "offscreen");
        assert_eq!(row[3], scene.name());
        assert_eq!(row[7], "12", "every frame must be redrawn: {row:?}");
        let mean: f64 = row[10].parse().unwrap();
        assert!(mean > 0.0, "{row:?}");
    }
    let console = String::from_utf8_lossy(&output.stdout);
    assert_eq!(console.lines().count(), Scene::ALL.len(), "{console}");
}

#[test]
fn embedded_variant_runs_every_scene() {
    run_offscreen(env!("CARGO_BIN_EXE_melosik-bench"), "embedded");
}

#[test]
fn sysfonts_variant_runs_every_scene() {
    run_offscreen(env!("CARGO_BIN_EXE_melosik-bench-sysfonts"), "sysfonts");
}

#[test]
fn capture_writes_a_png_of_the_requested_size() {
    let png = temp_path("clock.png");
    let status = Command::new(env!("CARGO_BIN_EXE_melosik-bench"))
        .args([
            "--backend",
            "offscreen",
            "--scene",
            "clock",
            "--frames",
            "2",
            "--size",
            "320x240",
        ])
        .arg("--capture")
        .arg(&png)
        .status()
        .unwrap();
    assert!(status.success());
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&png).unwrap()));
    let info = decoder.read_info().unwrap();
    assert_eq!((info.info().width, info.info().height), (320, 240));
}

#[test]
fn the_scenes_with_a_wide_form_run_to_their_end_at_a_wide_size() {
    for scene in ["tick", "slide", "open"] {
        let csv = temp_path(&format!("wide-{scene}.csv"));
        let status = Command::new(env!("CARGO_BIN_EXE_melosik-bench"))
            .args(["--backend", "offscreen", "--scene", scene])
            .args(["--frames", "12", "--size", "800x480"])
            .arg("--csv")
            .arg(&csv)
            .status()
            .unwrap();
        assert!(status.success());
        let text = std::fs::read_to_string(&csv).unwrap();
        let row: Vec<&str> = text.lines().nth(1).unwrap().split(',').collect();
        assert_eq!((row[3], row[7]), (scene, "12"));
    }
}

#[test]
fn bad_option_exits_with_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_melosik-bench"))
        .arg("--nope")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage:"));
}
