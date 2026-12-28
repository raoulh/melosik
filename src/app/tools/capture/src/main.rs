//! Writes one PNG per simulated scene and screen size: `<out>/<scene>-<w>x<h>.png`.
//! `--count` prints the number of PNGs a run writes, without rendering.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use melosik_ui::scenes::{self, Scene, transition::Midway};
use melosik_ui::{Capture, capture_scene, offscreen_window};

/// 720 is compared to the mockups; 480 and 1080 must not overflow; the two wide screens must
/// not crash.
const SIZES: [(u32, u32); 5] = [
    (720, 720),
    (480, 480),
    (1080, 1080),
    (1280, 400),
    (800, 480),
];

/// The movement between the off view and the Clock is also drawn at the size of the wide screens.
const POWER_SIZE: (u32, u32) = (1024, 600);

fn sizes(scene: &Scene) -> impl Iterator<Item = (u32, u32)> {
    let power = matches!(scene.midway, Some(Midway::Power(..)));
    SIZES.into_iter().chain(power.then_some(POWER_SIZE))
}

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn write_png(path: &Path, cap: &Capture) -> Res<()> {
    let mut enc = png::Encoder::new(BufWriter::new(File::create(path)?), cap.width, cap.height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header()?;
    let data: Vec<u8> = cap.pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    writer.write_image_data(&data)?;
    Ok(())
}

fn run(out: &Path) -> Res<usize> {
    std::fs::create_dir_all(out)?;
    let ui = offscreen_window()?;
    let mut count = 0;
    for scene in scenes::all() {
        for (w, h) in sizes(&scene) {
            let cap = capture_scene(&ui, &scene, w, h)?;
            write_png(&out.join(format!("{}-{w}x{h}.png", scene.name)), &cap)?;
            count += 1;
        }
    }
    Ok(count)
}

fn main() -> ExitCode {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: melosik-capture <output folder> | --count");
        return ExitCode::from(2);
    };
    if out == Path::new("--count") {
        println!("{}", scenes::all().iter().flat_map(sizes).count());
        return ExitCode::SUCCESS;
    }
    match run(&out) {
        Ok(n) => {
            println!("{n} screenshots in {}", out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("melosik-capture: {e}");
            ExitCode::FAILURE
        }
    }
}
