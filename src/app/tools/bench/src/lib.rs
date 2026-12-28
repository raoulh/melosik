//! Pure parts of the Slint benchmark: options, scale, scene motion, statistics, CSV, /proc
//! readings and generated images. The Slint driver lives in `driver.rs`, shared by both binaries.

use std::fmt;
use std::time::Duration;

use melosik_ui::scale::{Layout, layout_for};

pub const USAGE: &str = "\
usage: melosik-bench [options]
  --scene NAME         slide, list, grid, clock, queue, menu, fade, bars, sheet, change, tick,
                       uncover, spinner, power, open or all (default: all)
  --backend NAME       offscreen (bench platform, no display), linuxkms, winit…
                       (default: Slint's choice)
  --size WxH           window size, offscreen and winit (default: 720x720)
  --scale S            forced UI scale, otherwise computed from the size
  --diagonal-mm D      screen diagonal, for the density-based scale
  --frames N           frames per scene, offscreen (default: 300)
  --seconds S          seconds per scene, on a display (default: 20)
  --csv PATH           append the results to PATH (header written if new)
  --capture PATH       offscreen: PNG of the last frame of the scene (one scene only)
  --label TEXT         free text copied to the CSV, e.g. flac-load
  --help";

/// Reference density: the 720×720 screen with a 4" (101.6 mm) diagonal, in px/mm.
pub const REFERENCE_PX_PER_MM: f32 = 720.0 * std::f32::consts::SQRT_2 / 101.6;
pub const SCALE_MIN: f32 = 0.5;
pub const SCALE_MAX: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Slide,
    List,
    Grid,
    Clock,
    Queue,
    Menu,
    Fade,
    Bars,
    Sheet,
    Change,
    Tick,
    Uncover,
    Spinner,
    Power,
    Open,
}

impl Scene {
    pub const ALL: [Scene; 15] = [
        Scene::Slide,
        Scene::List,
        Scene::Grid,
        Scene::Clock,
        Scene::Queue,
        Scene::Menu,
        Scene::Fade,
        Scene::Bars,
        Scene::Sheet,
        Scene::Change,
        Scene::Tick,
        Scene::Uncover,
        Scene::Spinner,
        Scene::Power,
        Scene::Open,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Scene::Slide => "slide",
            Scene::List => "list",
            Scene::Grid => "grid",
            Scene::Clock => "clock",
            Scene::Queue => "queue",
            Scene::Menu => "menu",
            Scene::Fade => "fade",
            Scene::Bars => "bars",
            Scene::Sheet => "sheet",
            Scene::Change => "change",
            Scene::Tick => "tick",
            Scene::Uncover => "uncover",
            Scene::Spinner => "spinner",
            Scene::Power => "power",
            Scene::Open => "open",
        }
    }

    /// Index of the scene in `ui/bench.slint`.
    pub fn index(self) -> i32 {
        match self {
            Scene::Slide => 0,
            Scene::List => 1,
            Scene::Grid => 2,
            Scene::Clock => 3,
            Scene::Queue => 4,
            Scene::Menu => 5,
            Scene::Fade => 6,
            Scene::Bars => 7,
            Scene::Sheet => 8,
            Scene::Change => 9,
            Scene::Tick => 10,
            Scene::Uncover => 11,
            Scene::Spinner => 12,
            Scene::Power => 13,
            Scene::Open => 14,
        }
    }

    fn parse(s: &str) -> Option<Vec<Scene>> {
        if s == "all" {
            return Some(Scene::ALL.to_vec());
        }
        Scene::ALL
            .into_iter()
            .find(|scene| scene.name() == s)
            .map(|scene| vec![scene])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub scenes: Vec<Scene>,
    /// `None`: Slint picks the backend.
    pub backend: Option<String>,
    pub width: u32,
    pub height: u32,
    pub scale: Option<f32>,
    pub diagonal_mm: Option<f32>,
    pub frames: u32,
    pub seconds: f32,
    pub csv: Option<String>,
    pub capture: Option<String>,
    pub label: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            scenes: Scene::ALL.to_vec(),
            backend: None,
            width: 720,
            height: 720,
            scale: None,
            diagonal_mm: None,
            frames: 300,
            seconds: 20.0,
            csv: None,
            capture: None,
            label: String::new(),
        }
    }
}

impl Options {
    pub fn offscreen(&self) -> bool {
        self.backend.as_deref() == Some("offscreen")
    }
}

#[derive(Debug, PartialEq)]
pub enum Command {
    Run(Options),
    Help,
}

#[derive(Debug, PartialEq)]
pub enum ArgError {
    Unknown(String),
    MissingValue(String),
    Invalid(String, String),
    CaptureNeedsOneOffscreenScene,
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgError::Unknown(arg) => write!(f, "unknown argument: {arg}"),
            ArgError::MissingValue(opt) => write!(f, "{opt} needs a value"),
            ArgError::Invalid(opt, value) => write!(f, "invalid value for {opt}: {value}"),
            ArgError::CaptureNeedsOneOffscreenScene => {
                write!(
                    f,
                    "--capture needs --backend offscreen and a single --scene"
                )
            }
        }
    }
}

impl std::error::Error for ArgError {}

fn parse_positive<T: std::str::FromStr + PartialOrd + Default>(
    opt: &str,
    value: &str,
) -> Result<T, ArgError> {
    match value.parse::<T>() {
        Ok(v) if v > T::default() => Ok(v),
        _ => Err(ArgError::Invalid(opt.into(), value.into())),
    }
}

fn parse_size(value: &str) -> Option<(u32, u32)> {
    let (w, h) = value.split_once('x')?;
    let (w, h) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Command, ArgError> {
    let mut opts = Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--help" || arg == "-h" {
            return Ok(Command::Help);
        }
        let known = [
            "--scene",
            "--backend",
            "--size",
            "--scale",
            "--diagonal-mm",
            "--frames",
            "--seconds",
            "--csv",
            "--capture",
            "--label",
        ];
        if !known.contains(&arg.as_str()) {
            return Err(ArgError::Unknown(arg));
        }
        let value = args
            .next()
            .ok_or_else(|| ArgError::MissingValue(arg.clone()))?;
        let invalid = || ArgError::Invalid(arg.clone(), value.clone());
        match arg.as_str() {
            "--scene" => opts.scenes = Scene::parse(&value).ok_or_else(invalid)?,
            "--backend" => opts.backend = Some(value),
            "--size" => (opts.width, opts.height) = parse_size(&value).ok_or_else(invalid)?,
            "--scale" => opts.scale = Some(parse_positive(&arg, &value)?),
            "--diagonal-mm" => opts.diagonal_mm = Some(parse_positive(&arg, &value)?),
            "--frames" => opts.frames = parse_positive(&arg, &value)?,
            "--seconds" => opts.seconds = parse_positive(&arg, &value)?,
            "--csv" => opts.csv = Some(value),
            "--capture" => opts.capture = Some(value),
            _ => opts.label = value,
        }
    }
    if opts.capture.is_some() && (!opts.offscreen() || opts.scenes.len() != 1) {
        return Err(ArgError::CaptureNeedsOneOffscreenScene);
    }
    Ok(Command::Run(opts))
}

/// UI scale: forced, else from the density when the diagonal is known, else short side / 720.
pub fn compute_scale(
    width: u32,
    height: u32,
    diagonal_mm: Option<f32>,
    forced: Option<f32>,
) -> f32 {
    let scale = match (forced, diagonal_mm) {
        (Some(scale), _) => scale,
        (None, Some(diag)) => {
            let diag_px = (width as f32).hypot(height as f32);
            diag_px / diag / REFERENCE_PX_PER_MM
        }
        (None, None) => width.min(height) as f32 / 720.0,
    };
    scale.clamp(SCALE_MIN, SCALE_MAX)
}

/// Whether the scenes that have a wide form draw it: the choice of the app.
pub fn is_wide(width: u32, height: u32) -> bool {
    layout_for(width, height) == Layout::Wide
}

/// Side of the square the other scenes are drawn in, whatever the layout.
pub fn square_side(width: u32, height: u32) -> u32 {
    width.min(height)
}

/// Goes from 0 to `range` and back, `speed` units per second.
pub fn ping_pong(t: f32, speed: f32, range: f32) -> f32 {
    if range <= 0.0 {
        return 0.0;
    }
    let pos = (t * speed).rem_euclid(2.0 * range);
    if pos <= range { pos } else { 2.0 * range - pos }
}

/// Offset of the moving part at `t` seconds: a page swipe every 300 ms, a fling at
/// 1.5 screens per second for the list and the grid, nothing for the others.
pub fn scene_offset(scene: Scene, t: f32, side: f32, content: f32) -> f32 {
    match scene {
        Scene::Slide | Scene::Queue | Scene::Menu => ping_pong(t, side / 0.3, side),
        Scene::List | Scene::Grid => ping_pong(t, 1.5 * side, content - side),
        Scene::Clock
        | Scene::Fade
        | Scene::Bars
        | Scene::Sheet
        | Scene::Change
        | Scene::Tick
        | Scene::Uncover
        | Scene::Spinner
        | Scene::Power
        | Scene::Open => 0.0,
    }
}

/// Whether the sheet is asked up at `t` seconds: the other way as soon as a slide is over. It
/// goes down first: an animation only runs from a value already drawn, and it is drawn up.
pub fn sheet_open(t: f32, slide: f32) -> bool {
    let phase = (t / slide).rem_euclid(2.0);
    phase == 0.0 || phase > 1.0
}

/// A movement of the app: its time in seconds and the number of steps drawn in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub seconds: f32,
    pub steps: u16,
}

/// State of a change of track repeated without a rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    /// Number of the track shown, from 0.
    pub track: u32,
    /// From 0 to 1, as the app gives them to its pages.
    pub fade: f32,
    pub rise: f32,
}

/// The change at one frame per step of the bars, the longest of the two movements: each frame
/// has something to draw, and the first one of a track carries all that changes with it.
pub fn change_at(frame: u32, fade: Pace, rise: Pace) -> Change {
    let steps = u32::from(rise.steps.max(1));
    let step = frame % steps;
    let passed = step as f32 / steps as f32 * rise.seconds;
    let fade_steps = f32::from(fade.steps.max(1));
    let faded = (passed / fade.seconds * fade_steps + 1e-3).floor() + 1.0;
    Change {
        track: frame / steps,
        fade: faded.min(fade_steps) / fade_steps,
        rise: (step + 1) as f32 / steps as f32,
    }
}

/// What one frame of the power scene shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PowerStep {
    Off,
    /// Seconds since the start of the wake.
    Wake(f32),
    /// The Clock with the half-way background, then with its own.
    Half,
    Clock,
    /// Seconds since the start of the way back.
    TurnOff(f32),
}

/// The off view that turns into the Clock and back, without a rest. The movements follow the
/// time; what stands still lasts one frame, so that each frame has something to draw.
#[derive(Clone, Copy, Debug)]
pub struct PowerLoop {
    step: PowerStep,
    since: f32,
}

impl Default for PowerLoop {
    fn default() -> Self {
        PowerLoop {
            step: PowerStep::Off,
            since: 0.0,
        }
    }
}

impl PowerLoop {
    /// The frame after this one, at `t` seconds, for ways of `wake` and `off` seconds.
    #[must_use]
    pub fn next(self, t: f32, wake: f32, off: f32) -> PowerLoop {
        let passed = t - self.since;
        let step = match self.step {
            PowerStep::Off => PowerStep::Wake(0.0),
            PowerStep::Wake(_) if passed < wake => PowerStep::Wake(passed),
            PowerStep::Wake(_) => PowerStep::Half,
            PowerStep::Half => PowerStep::Clock,
            PowerStep::Clock => PowerStep::TurnOff(0.0),
            PowerStep::TurnOff(_) if passed < off => PowerStep::TurnOff(passed),
            PowerStep::TurnOff(_) => PowerStep::Off,
        };
        let starts = matches!(self.step, PowerStep::Off | PowerStep::Clock);
        PowerLoop {
            step,
            since: if starts { t } else { self.since },
        }
    }

    pub fn step(self) -> PowerStep {
        self.step
    }
}

/// Elapsed time of `seconds`, `m:ss`.
pub fn elapsed_text(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Text of the clock at `t` seconds: it changes once a minute, like the real clock.
pub fn clock_text(t: Duration) -> String {
    let (hour, minute) = clock_digits(t);
    format!("{hour}:{minute:02}")
}

/// The hour as the Clock writes it, and the minute.
pub fn clock_digits(t: Duration) -> (String, i32) {
    let minutes = 7 * 60 + 30 + t.as_secs() / 60;
    let hour = format!("{:02}", (minutes / 60) % 24);
    (hour, (minutes % 60) as i32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameStats {
    pub frames: usize,
    pub mean_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

/// Mean, 95th percentile (nearest rank) and maximum of the frame times.
pub fn frame_stats(times: &[Duration]) -> FrameStats {
    if times.is_empty() {
        return FrameStats {
            frames: 0,
            mean_ms: 0.0,
            p95_ms: 0.0,
            max_ms: 0.0,
        };
    }
    let mut ms: Vec<f64> = times.iter().map(|t| t.as_secs_f64() * 1000.0).collect();
    ms.sort_by(f64::total_cmp);
    let rank = (0.95 * ms.len() as f64).ceil() as usize;
    FrameStats {
        frames: ms.len(),
        mean_ms: ms.iter().sum::<f64>() / ms.len() as f64,
        p95_ms: ms[rank.clamp(1, ms.len()) - 1],
        max_ms: ms[ms.len() - 1],
    }
}

/// CPU time of the process, in clock ticks, from `/proc/self/stat` (utime + stime).
pub fn parse_proc_cpu_ticks(stat: &str) -> Option<u64> {
    // The command name may hold spaces and parentheses: the fields start after the last ')'.
    let fields: Vec<&str> = stat
        .get(stat.rfind(')')? + 1..)?
        .split_whitespace()
        .collect();
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    Some(utime + stime)
}

/// (busy, total) ticks of all CPUs from the first line of `/proc/stat`.
pub fn parse_system_ticks(stat: &str) -> Option<(u64, u64)> {
    let mut fields = stat.lines().next()?.split_whitespace();
    (fields.next()? == "cpu").then_some(())?;
    let values: Vec<u64> = fields.map(|f| f.parse().ok()).collect::<Option<_>>()?;
    let total: u64 = values.iter().take(8).sum();
    let idle = values.get(3)? + values.get(4).unwrap_or(&0);
    Some((total - idle, total))
}

/// A `kB` line of `/proc/self/status`, such as `VmHWM`.
pub fn parse_status_kib(status: &str, key: &str) -> Option<u64> {
    status.lines().find_map(|line| {
        let rest = line.strip_prefix(key)?.strip_prefix(':')?;
        rest.split_whitespace().next()?.parse().ok()
    })
}

/// Linux user-space clock tick: fixed at 100 Hz on every architecture the board may use.
pub const USER_HZ: f64 = 100.0;

/// Share of one CPU used by the process, in percent.
pub fn proc_cpu_percent(ticks: u64, wall: Duration) -> f64 {
    let wall = wall.as_secs_f64();
    if wall <= 0.0 {
        0.0
    } else {
        ticks as f64 / USER_HZ / wall * 100.0
    }
}

/// Share of all CPUs busy between two `/proc/stat` readings, in percent.
pub fn system_cpu_percent(before: (u64, u64), after: (u64, u64)) -> f64 {
    let busy = after.0.saturating_sub(before.0);
    let total = after.1.saturating_sub(before.1);
    if total == 0 {
        0.0
    } else {
        busy as f64 / total as f64 * 100.0
    }
}

pub const CSV_HEADER: &str = "variant,label,backend,scene,width,height,scale,frames,seconds,fps,\
mean_ms,p95_ms,max_ms,proc_cpu_pct,system_cpu_pct,max_rss_kib";

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub variant: String,
    pub label: String,
    pub backend: String,
    pub scene: Scene,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub stats: FrameStats,
    pub seconds: f64,
    pub proc_cpu_pct: f64,
    pub system_cpu_pct: f64,
    pub max_rss_kib: u64,
}

impl Record {
    pub fn fps(&self) -> f64 {
        if self.seconds > 0.0 {
            self.stats.frames as f64 / self.seconds
        } else {
            0.0
        }
    }

    pub fn csv_line(&self) -> String {
        let clean = |s: &str| s.replace([',', '\n', '\r'], " ");
        format!(
            "{},{},{},{},{},{},{:.4},{},{:.3},{:.1},{:.2},{:.2},{:.2},{:.1},{:.1},{}",
            clean(&self.variant),
            clean(&self.label),
            clean(&self.backend),
            self.scene.name(),
            self.width,
            self.height,
            self.scale,
            self.stats.frames,
            self.seconds,
            self.fps(),
            self.stats.mean_ms,
            self.stats.p95_ms,
            self.stats.max_ms,
            self.proc_cpu_pct,
            self.system_cpu_pct,
            self.max_rss_kib
        )
    }

    pub fn console_line(&self) -> String {
        format!(
            "{:<6} {:>4}x{:<4} {:>6.1} fps  mean {:>6.2} ms  p95 {:>6.2} ms  max {:>6.2} ms  \
             cpu {:>5.1} % (system {:>5.1} %)  rss {} KiB",
            self.scene.name(),
            self.width,
            self.height,
            self.fps(),
            self.stats.mean_ms,
            self.stats.p95_ms,
            self.stats.max_ms,
            self.proc_cpu_pct,
            self.system_cpu_pct,
            self.max_rss_kib
        )
    }
}

/// RGB8 pixels of a generated picture: a diagonal two-colour gradient picked by `seed`,
/// standing for a cover already decoded and resized, or for the fixed blurred background.
pub fn picture_rgb(seed: u32, width: u32, height: u32) -> Vec<u8> {
    let hue = |k: u32| -> [u8; 3] {
        let h = seed.wrapping_mul(2654435761) ^ k.wrapping_mul(0x9E37_79B9);
        [
            (h >> 8) as u8 | 0x30,
            (h >> 16) as u8 | 0x20,
            (h >> 24) as u8 | 0x40,
        ]
    };
    let (a, b) = (hue(1), hue(2));
    let span = (width + height).max(2) - 2;
    let mut px = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let t = (x + y) as f32 / span.max(1) as f32;
            for c in 0..3 {
                px.push((a[c] as f32 + (b[c] as f32 - a[c] as f32) * t) as u8);
            }
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn run(list: &[&str]) -> Options {
        match parse_args(args(list)) {
            Ok(Command::Run(opts)) => opts,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn scale_follows_the_short_side() {
        assert_eq!(compute_scale(720, 720, None, None), 1.0);
        assert_eq!(compute_scale(480, 480, None, None), 480.0 / 720.0);
        assert_eq!(compute_scale(1080, 1080, None, None), 1.5);
        assert_eq!(compute_scale(1280, 400, None, None), 400.0 / 720.0);
        assert_eq!(compute_scale(320, 240, None, None), SCALE_MIN);
        assert_eq!(compute_scale(800, 480, None, None), 480.0 / 720.0);
    }

    #[test]
    fn scale_from_the_density_keeps_the_reference_at_one() {
        let s = compute_scale(720, 720, Some(101.6), None);
        assert!((s - 1.0).abs() < 1e-4, "{s}");
        // Same pixels on a screen twice as large: half the density.
        let s = compute_scale(720, 720, Some(203.2), None);
        assert!((s - 0.5).abs() < 1e-4, "{s}");
        let s = compute_scale(1080, 1080, Some(101.6), None);
        assert!((s - 1.5).abs() < 1e-4, "{s}");
    }

    #[test]
    fn forced_scale_wins_and_every_scale_is_clamped() {
        assert_eq!(compute_scale(720, 720, Some(50.0), Some(1.25)), 1.25);
        assert_eq!(compute_scale(720, 720, None, Some(10.0)), SCALE_MAX);
        assert_eq!(compute_scale(720, 720, None, Some(0.1)), SCALE_MIN);
        assert_eq!(compute_scale(100, 100, None, None), SCALE_MIN);
        assert_eq!(compute_scale(4000, 4000, None, None), SCALE_MAX);
        assert_eq!(compute_scale(720, 720, Some(10.0), None), SCALE_MAX);
    }

    #[test]
    fn layout_from_the_ratio() {
        for (width, height) in [(1280, 720), (1024, 600), (800, 480)] {
            assert!(is_wide(width, height), "{width}x{height}");
        }
        for (width, height) in [(720, 720), (801, 640), (640, 800), (1280, 400)] {
            assert!(!is_wide(width, height), "{width}x{height}");
        }
        assert_eq!(square_side(1280, 400), 400);
    }

    #[test]
    fn parses_every_option() {
        let o = run(&[
            "--scene",
            "grid",
            "--backend",
            "offscreen",
            "--size",
            "480x480",
            "--scale",
            "1.5",
            "--diagonal-mm",
            "101.6",
            "--frames",
            "10",
            "--seconds",
            "2.5",
            "--csv",
            "a.csv",
            "--capture",
            "a.png",
            "--label",
            "flac",
        ]);
        assert_eq!(o.scenes, vec![Scene::Grid]);
        assert!(o.offscreen());
        assert_eq!((o.width, o.height), (480, 480));
        assert_eq!(o.scale, Some(1.5));
        assert_eq!(o.diagonal_mm, Some(101.6));
        assert_eq!((o.frames, o.seconds), (10, 2.5));
        assert_eq!(o.csv.as_deref(), Some("a.csv"));
        assert_eq!(o.capture.as_deref(), Some("a.png"));
        assert_eq!(o.label, "flac");
        assert_eq!(run(&[]), Options::default());
        assert_eq!(run(&["--scene", "all"]).scenes, Scene::ALL.to_vec());
        assert_eq!(
            parse_args(args(&["--frames", "1", "-h"])),
            Ok(Command::Help)
        );
    }

    #[test]
    fn rejects_bad_arguments() {
        let err = |list: &[&str]| parse_args(args(list)).err();
        assert_eq!(err(&["--fps"]), Some(ArgError::Unknown("--fps".into())));
        assert_eq!(
            err(&["--frames"]),
            Some(ArgError::MissingValue("--frames".into()))
        );
        for (opt, value) in [
            ("--frames", "0"),
            ("--frames", "x"),
            ("--seconds", "-1"),
            ("--scale", "0"),
            ("--size", "720"),
            ("--size", "0x720"),
            ("--size", "ax720"),
            ("--scene", "radio"),
        ] {
            assert_eq!(
                err(&[opt, value]),
                Some(ArgError::Invalid(opt.into(), value.into()))
            );
        }
        assert_eq!(
            err(&["--capture", "a.png"]),
            Some(ArgError::CaptureNeedsOneOffscreenScene)
        );
        assert_eq!(
            err(&["--capture", "a.png", "--backend", "offscreen"]),
            Some(ArgError::CaptureNeedsOneOffscreenScene)
        );
        for e in [
            ArgError::Unknown("x".into()),
            ArgError::MissingValue("x".into()),
            ArgError::Invalid("x".into(), "y".into()),
            ArgError::CaptureNeedsOneOffscreenScene,
        ] {
            assert!(!e.to_string().is_empty());
        }
    }

    #[test]
    fn scene_names_and_indices() {
        let names: Vec<_> = Scene::ALL.iter().map(|s| s.name()).collect();
        assert_eq!(
            names,
            [
                "slide", "list", "grid", "clock", "queue", "menu", "fade", "bars", "sheet",
                "change", "tick", "uncover", "spinner", "power", "open"
            ]
        );
        let indices: Vec<_> = Scene::ALL.iter().map(|s| s.index()).collect();
        assert_eq!(indices, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]);
    }

    #[test]
    fn the_power_scene_follows_the_time_and_never_rests() {
        let mut power = PowerLoop::default();
        let mut seen = |t| {
            power = power.next(t, 0.5, 0.25);
            power.step()
        };
        assert_eq!(seen(1.0), PowerStep::Wake(0.0));
        assert_eq!(seen(1.25), PowerStep::Wake(0.25));
        assert_eq!(seen(1.5), PowerStep::Half);
        assert_eq!(seen(1.625), PowerStep::Clock);
        assert_eq!(seen(1.75), PowerStep::TurnOff(0.0));
        assert_eq!(seen(1.875), PowerStep::TurnOff(0.125));
        assert_eq!(seen(3.0), PowerStep::Off);
        assert_eq!(seen(3.5), PowerStep::Wake(0.0));
    }

    #[test]
    fn a_change_starts_with_the_track_and_ends_at_rest() {
        let pace = |seconds, steps| Pace { seconds, steps };
        let at = |frame| change_at(frame, pace(0.3, 8), pace(0.4, 16));
        let change = |track, fade, rise| Change { track, fade, rise };
        assert_eq!(at(0), change(0, 0.125, 0.0625));
        assert_eq!(at(1).fade, 0.125);
        assert_eq!(at(3).fade, 0.375);
        assert_eq!(at(15), change(0, 1.0, 1.0));
        assert_eq!(at(16), change(1, 0.125, 0.0625));
        let none = change_at(3, pace(0.3, 0), pace(0.4, 0));
        assert_eq!(none, change(3, 1.0, 1.0));
        assert_eq!([59, 60, 245].map(elapsed_text), ["0:59", "1:00", "4:05"]);
    }

    #[test]
    fn motion_stays_in_range() {
        assert_eq!(ping_pong(1.0, 10.0, 0.0), 0.0);
        let asked = [0.0, 0.29, 0.31, 0.59, 0.61].map(|t| sheet_open(t, 0.3));
        assert_eq!(asked, [true, false, true, true, false]);
        assert_eq!(ping_pong(0.5, 10.0, 10.0), 5.0);
        assert_eq!(ping_pong(1.5, 10.0, 10.0), 5.0);
        assert_eq!(ping_pong(2.0, 10.0, 10.0), 0.0);
        for i in 0..200 {
            let t = i as f32 / 60.0;
            let slide = scene_offset(Scene::Slide, t, 720.0, 0.0);
            assert!((0.0..=720.0).contains(&slide));
            assert_eq!(scene_offset(Scene::Queue, t, 720.0, 0.0), slide);
            assert_eq!(scene_offset(Scene::Menu, t, 720.0, 0.0), slide);
            let list = scene_offset(Scene::List, t, 720.0, 5000.0);
            assert!((0.0..=4280.0).contains(&list));
            assert_eq!(scene_offset(Scene::Clock, t, 720.0, 0.0), 0.0);
        }
        assert_eq!(scene_offset(Scene::Grid, 1.0, 720.0, 500.0), 0.0);
        // A swipe crosses the whole page in 300 ms.
        assert!((scene_offset(Scene::Slide, 0.3, 720.0, 0.0) - 720.0).abs() < 1e-3);
    }

    #[test]
    fn clock_changes_once_a_minute() {
        assert_eq!(clock_text(Duration::ZERO), "07:30");
        assert_eq!(clock_text(Duration::from_secs(59)), "07:30");
        assert_eq!(clock_text(Duration::from_secs(60)), "07:31");
        assert_eq!(clock_text(Duration::from_secs(30 * 60)), "08:00");
        assert_eq!(clock_text(Duration::from_secs(17 * 3600)), "00:30");
        assert_eq!(clock_digits(Duration::from_secs(90 * 60)), ("09".into(), 0));
    }

    #[test]
    fn stats_mean_p95_max() {
        assert_eq!(frame_stats(&[]).frames, 0);
        let times: Vec<_> = (1..=100).map(Duration::from_millis).collect();
        let s = frame_stats(&times);
        assert_eq!(s.frames, 100);
        assert!((s.mean_ms - 50.5).abs() < 1e-9);
        assert!((s.p95_ms - 95.0).abs() < 1e-9);
        assert!((s.max_ms - 100.0).abs() < 1e-9);
        let one = frame_stats(&[Duration::from_millis(7)]);
        assert!((one.p95_ms - 7.0).abs() < 1e-9);
    }

    #[test]
    fn parses_proc_files() {
        let stat = "1234 (my (odd) bench) R 1 1 1 0 -1 4194304 100 0 0 0 250 50 0 0 20 0 1 0";
        assert_eq!(parse_proc_cpu_ticks(stat), Some(300));
        assert_eq!(parse_proc_cpu_ticks("garbage"), None);
        assert_eq!(parse_proc_cpu_ticks("1 (x) R 1"), None);

        let sys = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 100 0 50 800 50 0 0 0 0 0\n";
        assert_eq!(parse_system_ticks(sys), Some((150, 1000)));
        assert_eq!(parse_system_ticks("intr 1 2"), None);
        assert_eq!(parse_system_ticks("cpu 1 x"), None);
        assert_eq!(parse_system_ticks(""), None);

        let status = "Name:\tbench\nVmHWM:\t   12345 kB\nVmRSS:\t  999 kB\n";
        assert_eq!(parse_status_kib(status, "VmHWM"), Some(12345));
        assert_eq!(parse_status_kib(status, "VmRSS"), Some(999));
        assert_eq!(parse_status_kib(status, "VmPeak"), None);
    }

    #[test]
    fn cpu_percentages() {
        assert_eq!(proc_cpu_percent(50, Duration::from_secs(1)), 50.0);
        assert_eq!(proc_cpu_percent(50, Duration::ZERO), 0.0);
        assert_eq!(system_cpu_percent((100, 1000), (150, 1100)), 50.0);
        assert_eq!(system_cpu_percent((100, 1000), (100, 1000)), 0.0);
    }

    #[test]
    fn csv_line_matches_the_header() {
        let mut r = Record {
            variant: "embedded".into(),
            label: "flac, load".into(),
            backend: "offscreen".into(),
            scene: Scene::List,
            width: 720,
            height: 720,
            scale: 1.0,
            stats: frame_stats(&[Duration::from_millis(10), Duration::from_millis(20)]),
            seconds: 0.5,
            proc_cpu_pct: 90.0,
            system_cpu_pct: 95.0,
            max_rss_kib: 4096,
        };
        let line = r.csv_line();
        assert_eq!(line.split(',').count(), CSV_HEADER.split(',').count());
        assert!(line.starts_with("embedded,flac  load,offscreen,list,720,720,1.0000,2,0.500,4.0,"));
        assert!(r.console_line().contains("4.0 fps"));
        r.seconds = 0.0;
        assert_eq!(r.fps(), 0.0);
    }

    #[test]
    fn pictures_have_the_requested_size_and_differ_by_seed() {
        let a = picture_rgb(1, 8, 4);
        assert_eq!(a.len(), 8 * 4 * 3);
        assert_eq!(a, picture_rgb(1, 8, 4));
        assert_ne!(a, picture_rgb(2, 8, 4));
        assert_eq!(picture_rgb(3, 1, 1).len(), 3);
        assert!(!USAGE.is_empty());
    }
}
