// Shared by both binaries: each one includes its own generated UI as `crate::ui`.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::io::Write;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};

use melosik_bench::{
    Change, Command, FrameStats, Options, Pace, PowerLoop, PowerStep, Record, Scene, USAGE,
    change_at, clock_digits, clock_text, compute_scale, elapsed_text, frame_stats, is_wide,
    parse_proc_cpu_ticks, parse_status_kib, parse_system_ticks, picture_rgb, ping_pong,
    proc_cpu_percent, scene_offset, sheet_open, square_side, system_cpu_percent,
};
use melosik_ui::PowerWay;
use melosik_ui::transition::half_to_page;
use melosik_ui::waveform::Span;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{
    ComponentHandle, Image, ModelRc, PlatformError, Rgb8Pixel, SharedPixelBuffer, VecModel,
};

use crate::ui::{
    Bench, MenuClock, MenuData, MenuNow, NowData, NowState, PlayCard, PowerFrame, Row, Spin, Theme,
    TimeData, TrackData, UiTheme, WrittenTime,
};

type Res<T> = Result<T, Box<dyn Error>>;

const LIST_ROWS: u32 = 50;
const GRID_COVERS: u32 = 30;
const WAVE_BARS: u16 = 55;
const TRACK_SECONDS: u32 = 245;
/// Virtual frame period of the off-screen run, so that the motion matches a 60 Hz panel.
const OFFSCREEN_FRAME: Duration = Duration::from_nanos(16_666_667);

pub fn main(variant: &str) -> ExitCode {
    let opts = match melosik_bench::parse_args(std::env::args().skip(1)) {
        Ok(Command::Run(opts)) => opts,
        Ok(Command::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            eprintln!("melosik-bench: {err}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = if opts.offscreen() {
        run_offscreen(&opts, variant)
    } else {
        run_display(&opts, variant)
    };
    match result.and_then(|records| report(&opts, &records)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("melosik-bench: {err}");
            ExitCode::FAILURE
        }
    }
}

fn report(opts: &Options, records: &[Record]) -> Res<()> {
    for record in records {
        println!("{}", record.console_line());
    }
    if let Some(path) = &opts.csv {
        let new = std::fs::metadata(path)
            .map(|m| m.len() == 0)
            .unwrap_or(true);
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        if new {
            writeln!(file, "{}", melosik_bench::CSV_HEADER)?;
        }
        for record in records {
            writeln!(file, "{}", record.csv_line())?;
        }
    }
    Ok(())
}

/// CPU and memory readings around one scene.
struct Sampler {
    start: Instant,
    proc_ticks: u64,
    system: (u64, u64),
}

fn read_proc(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

impl Sampler {
    fn start() -> Self {
        Sampler {
            start: Instant::now(),
            proc_ticks: parse_proc_cpu_ticks(&read_proc("/proc/self/stat")).unwrap_or(0),
            system: parse_system_ticks(&read_proc("/proc/stat")).unwrap_or((0, 0)),
        }
    }

    fn finish(&self, base: Record, stats: FrameStats) -> Record {
        let wall = self.start.elapsed();
        let ticks = parse_proc_cpu_ticks(&read_proc("/proc/self/stat")).unwrap_or(0);
        let system = parse_system_ticks(&read_proc("/proc/stat")).unwrap_or((0, 0));
        Record {
            stats,
            seconds: wall.as_secs_f64(),
            proc_cpu_pct: proc_cpu_percent(ticks.saturating_sub(self.proc_ticks), wall),
            system_cpu_pct: system_cpu_percent(self.system, system),
            max_rss_kib: parse_status_kib(&read_proc("/proc/self/status"), "VmHWM").unwrap_or(0),
            ..base
        }
    }
}

fn image(seed: u32, side: u32) -> Image {
    let side = side.max(1);
    let pixels = picture_rgb(seed, side, side);
    Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
        &pixels, side, side,
    ))
}

/// The backgrounds of a fade between two pictures, mixed ahead as the app does.
fn backdrops(from: u32, to: u32, side: u32) -> [Image; 2] {
    let [from, to] = [from, to].map(|seed| picture_rgb(seed, side, side));
    [1, 2].map(|half: u16| {
        let pixels: Vec<u8> = from
            .iter()
            .zip(&to)
            .map(|(a, b)| ((u16::from(*a) * (2 - half) + u16::from(*b) * half) / 2) as u8)
            .collect();
        Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
            &pixels, side, side,
        ))
    })
}

fn show_backdrop(ui: &Bench, track: &Track, fade: f32) {
    ui.set_backdrop(track.backdrops[usize::from(fade > 0.5)].clone());
}

/// What the Now playing page shows of a track, ready before it is needed.
struct Track {
    title: &'static str,
    cover: Image,
    /// The mixed one that leads to it from the other track, then its own.
    backdrops: [Image; 2],
    heights: ModelRc<f32>,
}

/// Logical size of the square layout and its UI scale.
struct Geometry {
    side: f32,
    /// What the page slide goes by: the whole width in the wide layout.
    slide_range: f32,
    wide: bool,
    scale: f32,
    content_list: f32,
    content_grid: f32,
    fade: Pace,
    rise: Pace,
    slide_seconds: f32,
    menu_seconds: f32,
    tracks: [Track; 2],
    /// Half way between the page without a background and that of the first track.
    half_page: Image,
    /// The two ways of the power scene, in seconds, and where it is.
    wake_seconds: f32,
    turn_off_seconds: f32,
    power: Cell<PowerLoop>,
}

/// Sizes the UI for a `width`×`height` window and loads the pictures, decoded once at their
/// display size as the app will cache them.
fn setup(ui: &Bench, opts: &Options, width: u32, height: u32) -> Geometry {
    let scale = compute_scale(width, height, opts.diagonal_mm, opts.scale);
    let side = square_side(width, height);
    let wide = is_wide(width, height);
    ui.global::<Theme>().set_scale(scale);
    ui.set_side(side as f32);
    ui.set_wide(wide);
    ui.set_backdrop(image(0, side));
    let cover = ui.global::<Theme>().get_cover().round() as u32;
    ui.set_cover(image(99, cover));
    // Read back from the theme so the pictures always match the layout's sizes.
    let thumb = ui.global::<Theme>().get_thumb().round() as u32;
    let rows: Vec<Row> = (0..LIST_ROWS)
        .map(|i| Row {
            title: format!("Morceau {:02} · Écoute", i + 1).into(),
            artist: format!("Artiste {} — Album {}", i % 7 + 1, i % 5 + 1).into(),
            cover: image(i + 1, thumb),
        })
        .collect();
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    let cell = ui.get_cell().round() as u32;
    let covers: Vec<Image> = (0..GRID_COVERS).map(|i| image(100 + i, cell)).collect();
    ui.set_covers(ModelRc::new(VecModel::from(covers)));
    let (fade, rise, tracks) = setup_now_playing(ui, scale, side);
    let theme = ui.global::<UiTheme>();
    ui.set_card_cover(image(98, theme.get_card_cover().round() as u32));
    if wide {
        ui.set_wide_cover(image(200, theme.get_pl_wide_cover().round() as u32));
        let around = theme.get_pl_wide_x() + theme.get_gap() + 2.0 * theme.get_touch();
        let bars = Span::of((width as f32 - around) / theme.get_pl_wave_pitch()).bars();
        ui.set_wide_heights(levels(bars as u16, 17));
    }
    setup_menu(ui);
    Geometry {
        side: side as f32,
        slide_range: if wide { width } else { side } as f32,
        wide,
        scale,
        content_list: ui.get_list_height(),
        content_grid: ui.get_grid_height(),
        fade,
        rise,
        slide_seconds: ui.global::<UiTheme>().get_slide_time() as f32 / 1000.0,
        menu_seconds: theme.get_menu_fade_time() as f32 / 1000.0,
        half_page: half_page(&tracks[0].backdrops[1]),
        wake_seconds: theme.get_wake_time() as f32 / 1000.0,
        turn_off_seconds: theme.get_turn_off_time() as f32 / 1000.0,
        power: Cell::default(),
        tracks,
    }
}

/// Mixed by the app itself, so that its pass over the background is the one measured.
fn half_page(background: &Image) -> Image {
    background
        .to_rgb8()
        .map(|background| Image::from_rgb8(half_to_page(&background)))
        .unwrap_or_default()
}

/// The sizes of the time between the off view and the Clock are fonts of their own in the app.
/// Not for the other variant: with no other embedded font, they would serve every text.
fn new_bench(variant: &str) -> Res<Bench> {
    let ui = Bench::new()?;
    if variant == "embedded" {
        melosik_ui::fonts::register();
    }
    Ok(ui)
}

fn levels(bars: u16, step: u16) -> ModelRc<f32> {
    let levels: Vec<f32> = (0..bars)
        .map(|i| f32::from(i * step % bars) / f32::from(bars))
        .collect();
    ModelRc::new(VecModel::from(levels))
}

/// Loads the app's Now playing page with two tracks. Returns the pace the app gives to a fade
/// and to a rise of the bars, and the tracks.
fn setup_now_playing(ui: &Bench, scale: f32, side: u32) -> (Pace, Pace, [Track; 2]) {
    let theme = ui.global::<UiTheme>();
    theme.set_scale(scale);
    let cover = theme.get_pl_cover().round() as u32;
    let track = |title, seed, step| Track {
        title,
        cover: image(200 + seed, cover),
        backdrops: backdrops(1 - seed, seed, side),
        heights: levels(WAVE_BARS, step),
    };
    let tracks = [
        track("Écoute en cours", 0, 17),
        track("Un autre morceau", 1, 23),
    ];
    show_track(ui, &tracks, 0, 1.0);
    ui.set_now(NowData {
        state: NowState::Playing,
        playing: true,
        ..Default::default()
    });
    ui.set_now_track(TrackData {
        title: tracks[0].title.into(),
        artist: "Artiste".into(),
        album: "Album".into(),
        total: "4:05".into(),
    });
    ui.set_now_time(TimeData {
        elapsed: "2:41".into(),
        progress: 0.66,
    });
    let pace = |ms: i64, steps: i32| Pace {
        seconds: ms as f32 / 1000.0,
        steps: u16::try_from(steps).unwrap_or(1),
    };
    let fade = pace(theme.get_fade_time(), theme.get_fade_steps());
    let rise = pace(theme.get_wave_rise_time(), theme.get_wave_rise_steps());
    (fade, rise, tracks)
}

/// The app's menu, in French.
fn setup_menu(ui: &Bench) {
    let cover = ui.global::<UiTheme>().get_mn_cover().round() as u32;
    ui.set_menu_cover(image(200, cover));
    ui.set_menu(MenuData {
        title: "Menu".into(),
        turn_off: "Éteindre".into(),
        clock: "Horloge".into(),
        now: "Lecture en cours".into(),
        queue: "File d’attente".into(),
        browse: "Parcourir".into(),
        alarms: "Réveils".into(),
        settings: "Réglages".into(),
    });
    ui.set_menu_queue_sub("12 titres".into());
    ui.set_menu_alarms_sub("Aujourd’hui 06:45".into());
    ui.set_menu_clock(MenuClock {
        time: WrittenTime {
            hour: "07".into(),
            minute: 42,
            ..Default::default()
        },
        date: "samedi 26 décembre".into(),
    });
    ui.set_menu_card(PlayCard::Track);
    ui.set_menu_now(MenuNow {
        live: false,
        title: "Un morceau au titre assez long".into(),
        artist: "Artiste".into(),
    });
}

/// The images and the bars of the track numbered `index`, and those of the one it follows.
fn show_track(ui: &Bench, tracks: &[Track; 2], index: u32, fade: f32) {
    let shown = index as usize % 2;
    let (new, old) = (&tracks[shown], &tracks[1 - shown]);
    ui.set_cover(new.cover.clone());
    show_backdrop(ui, new, fade);
    ui.set_heights(new.heights.clone());
    ui.set_old_cover(old.cover.clone());
    ui.set_old_heights(old.heights.clone());
}

/// The first track alternates with one that has no cover. As in the app, the way to the page
/// without a background is mixed in its first frame, and the way back is mixed ahead.
fn show_uncover(ui: &Bench, geo: &Geometry, change: Change) {
    let bare = change.track.is_multiple_of(2);
    let track = &geo.tracks[0];
    if ui.get_has_cover() == bare {
        ui.set_has_cover(!bare);
        ui.set_had_cover(bare);
        ui.set_cover(track.cover.clone());
        ui.set_old_cover(track.cover.clone());
        ui.set_backdrop(if bare {
            half_page(&track.backdrops[1])
        } else {
            geo.half_page.clone()
        });
        ui.set_has_backdrop(true);
    }
    if change.fade > 0.5 {
        ui.set_has_backdrop(!bare);
        ui.set_backdrop(if bare {
            Image::default()
        } else {
            track.backdrops[1].clone()
        });
    }
    ui.set_heights(track.heights.clone());
    ui.set_old_heights(geo.tracks[1].heights.clone());
    ui.set_fade(change.fade);
    ui.set_rise(change.rise);
}

/// As in the app, the half-way background is mixed in the frame that shows it.
fn show_power(ui: &Bench, geo: &Geometry, t: f32) {
    let power = geo
        .power
        .get()
        .next(t, geo.wake_seconds, geo.turn_off_seconds);
    geo.power.set(power);
    let background = &geo.tracks[0].backdrops[1];
    let moving = match power.step() {
        PowerStep::Wake(passed) => Some((PowerWay::Wake, passed)),
        PowerStep::TurnOff(passed) => Some((PowerWay::Off, passed)),
        PowerStep::Half => {
            ui.set_backdrop(half_page(background));
            None
        }
        PowerStep::Clock => {
            ui.set_backdrop(background.clone());
            None
        }
        PowerStep::Off => None,
    };
    if let Some((way, passed)) = moving {
        let frame = melosik_ui::power_motion::frame(way, passed * 1000.0);
        ui.set_power_frame(PowerFrame {
            travel: frame.travel,
            size_step: frame.size_step,
            left: frame.left,
            right: frame.right,
            menu: frame.menu,
            notice: frame.notice,
            line: frame.line,
        });
    }
    ui.set_power_moves(moving.is_some());
    ui.set_power_off(power.step() == PowerStep::Off);
}

/// `frame` counts the frames of the scene from 0, for the scenes whose frames are the steps the
/// app draws, whatever time they take.
fn apply_frame(ui: &Bench, geo: &Geometry, scene: Scene, t: Duration, frame: u32) {
    let content = match scene {
        Scene::List => geo.content_list,
        Scene::Grid => geo.content_grid,
        _ => 0.0,
    };
    let range = match scene {
        Scene::Slide => geo.slide_range,
        _ => geo.side,
    };
    ui.set_offset(scene_offset(scene, t.as_secs_f32(), range, content));
    // A new step at every frame: the frame time is that of a drawn step.
    match scene {
        Scene::Fade => {
            let step = ping_pong(t.as_secs_f32(), 1.0 / geo.fade.seconds, 1.0);
            show_backdrop(ui, &geo.tracks[0], step);
            ui.set_fade(step);
            ui.set_rise(step);
        }
        Scene::Open => {
            ui.set_menu_shown(ping_pong(t.as_secs_f32(), 1.0 / geo.menu_seconds, 1.0));
        }
        Scene::Bars => {
            ui.set_fade(1.0);
            ui.set_rise(ping_pong(t.as_secs_f32(), 1.0 / geo.rise.seconds, 1.0));
        }
        Scene::Change => {
            let change = change_at(frame, geo.fade, geo.rise);
            let mut track = ui.get_now_track();
            track.title = geo.tracks[change.track as usize % 2].title.into();
            ui.set_now_track(track);
            show_track(ui, &geo.tracks, change.track, change.fade);
            ui.set_fade(change.fade);
            ui.set_rise(change.rise);
        }
        Scene::Uncover => {
            show_uncover(ui, geo, change_at(frame, geo.fade, geo.rise));
        }
        Scene::Tick if geo.wide => {
            let minutes = Duration::from_secs(60 * u64::from(frame));
            let (hour, minute) = clock_digits(minutes);
            ui.set_tick_time(WrittenTime {
                hour: hour.into(),
                minute,
                suffix: "".into(),
            });
        }
        Scene::Tick => {
            let elapsed = frame % TRACK_SECONDS;
            let progress = elapsed as f32 / TRACK_SECONDS as f32;
            ui.set_now_time(TimeData {
                elapsed: elapsed_text(elapsed).into(),
                progress,
            });
            ui.set_played((progress * f32::from(WAVE_BARS)) as i32 + 1);
            ui.set_fade(1.0);
            ui.set_rise(1.0);
        }
        Scene::Spinner => {
            let spin = ui.global::<Spin>();
            spin.set_step((frame % spin.get_steps() as u32) as i32);
        }
        Scene::Power => show_power(ui, geo, t.as_secs_f32()),
        Scene::Sheet => ui.set_sheet_open(sheet_open(t.as_secs_f32(), geo.slide_seconds)),
        _ => {}
    }
    if scene == Scene::Clock {
        ui.set_time(clock_text(t).into());
    }
}

fn base_record(
    variant: &str,
    opts: &Options,
    backend: &str,
    scene: Scene,
    size: (u32, u32),
    scale: f32,
) -> Record {
    Record {
        variant: variant.into(),
        label: opts.label.clone(),
        backend: backend.into(),
        scene,
        width: size.0,
        height: size.1,
        scale,
        stats: frame_stats(&[]),
        seconds: 0.0,
        proc_cpu_pct: 0.0,
        system_cpu_pct: 0.0,
        max_rss_kib: 0,
    }
}

struct OffscreenPlatform {
    window: Rc<MinimalSoftwareWindow>,
    now: Rc<Cell<Duration>>,
}

impl Platform for OffscreenPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.now.get()
    }
}

/// Renders N frames per scene into a memory buffer: the cost of the software renderer alone,
/// without presenting. Works without any display, on the host and on the board.
fn run_offscreen(opts: &Options, variant: &str) -> Res<Vec<Record>> {
    let (w, h) = (opts.width, opts.height);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    let now = Rc::new(Cell::new(Duration::ZERO));
    slint::platform::set_platform(Box::new(OffscreenPlatform {
        window: window.clone(),
        now: now.clone(),
    }))
    .map_err(|e| e.to_string())?;
    window.set_size(slint::PhysicalSize::new(w, h));
    let ui = new_bench(variant)?;
    ui.show()?;
    let geo = setup(&ui, opts, w, h);
    let mut buffer = vec![Rgb8Pixel::default(); (w * h) as usize];
    let render = |buffer: &mut [Rgb8Pixel]| {
        window.draw_if_needed(|r| {
            r.render(buffer, w as usize);
        })
    };

    let mut records = Vec::new();
    for &scene in &opts.scenes {
        ui.set_scene(scene.index());
        apply_frame(&ui, &geo, scene, Duration::ZERO, 0);
        slint::platform::update_timers_and_animations();
        render(&mut buffer);
        let sampler = Sampler::start();
        let mut times = Vec::with_capacity(opts.frames as usize);
        for i in 1..=opts.frames {
            now.set(now.get() + OFFSCREEN_FRAME);
            // The clock at rest only redraws when the minute changes: one minute per frame.
            let t = if scene == Scene::Clock {
                Duration::from_secs(60 * u64::from(i))
            } else {
                OFFSCREEN_FRAME * i
            };
            let applied = Instant::now();
            apply_frame(&ui, &geo, scene, t, i);
            slint::platform::update_timers_and_animations();
            // Mixing the background is part of the frame there.
            let start = if matches!(scene, Scene::Uncover | Scene::Power) {
                applied
            } else {
                Instant::now()
            };
            if render(&mut buffer) {
                times.push(start.elapsed());
            }
        }
        let base = base_record(variant, opts, "offscreen", scene, (w, h), geo.scale);
        records.push(sampler.finish(base, frame_stats(&times)));
    }
    if let Some(path) = &opts.capture {
        write_png(path, &buffer, w, h)?;
    }
    Ok(records)
}

fn write_png(path: &str, pixels: &[Rgb8Pixel], w: u32, h: u32) -> Res<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&bytes)?;
    writer.finish()?;
    Ok(())
}

/// State of the run on a real display, advanced by a timer.
struct DisplayRun {
    scenes: Vec<Scene>,
    current: usize,
    started: bool,
    scene_start: Instant,
    last_tick: Option<Instant>,
    /// Number of the next frame of the scene. One more than the times: the first has none.
    frame: u32,
    times: Vec<Duration>,
    sampler: Sampler,
    records: Vec<Record>,
}

/// On LinuxKMS each event-loop turn runs the due timers, then renders and presents once: with a
/// timer due on every turn, one tick is one presented frame and the gap between two ticks is
/// the frame time. That holds for DRM only: the fbdev fallback presents without vsync, so it
/// counts rendered frames, and on winit the count is only indicative.
fn run_display(opts: &Options, variant: &str) -> Res<Vec<Record>> {
    let mut selector = slint::BackendSelector::new().renderer_name("software".into());
    if let Some(backend) = &opts.backend {
        selector = selector.backend_name(backend.clone());
    }
    selector.select()?;
    let ui = new_bench(variant)?;
    ui.window()
        .set_size(slint::PhysicalSize::new(opts.width, opts.height));
    ui.show()?;
    let physical = ui.window().size();
    let factor = ui.window().scale_factor().max(0.1);
    let (w, h) = (
        (physical.width as f32 / factor) as u32,
        (physical.height as f32 / factor) as u32,
    );
    let geo = setup(&ui, opts, w, h);
    let backend = opts.backend.clone().unwrap_or_else(|| "default".into());

    let state = Rc::new(RefCell::new(DisplayRun {
        scenes: opts.scenes.clone(),
        current: 0,
        started: false,
        scene_start: Instant::now(),
        last_tick: None,
        frame: 0,
        times: Vec::new(),
        sampler: Sampler::start(),
        records: Vec::new(),
    }));
    let timer = Rc::new(slint::Timer::default());
    let interval = |scene: Scene| {
        // The clock at rest wakes once a second, as the real one will.
        if scene == Scene::Clock {
            Duration::from_secs(1)
        } else {
            Duration::from_millis(1)
        }
    };
    let first = opts.scenes.first().copied().unwrap_or(Scene::Clock);
    ui.set_scene(first.index());
    let duration = Duration::from_secs_f32(opts.seconds);
    let (weak_ui, weak_timer, tick_state) = (ui.as_weak(), Rc::downgrade(&timer), state.clone());
    let opts_c = opts.clone();
    let variant = variant.to_string();
    timer.start(slint::TimerMode::Repeated, interval(first), move || {
        let (Some(ui), Some(timer)) = (weak_ui.upgrade(), weak_timer.upgrade()) else {
            return;
        };
        let mut st = tick_state.borrow_mut();
        let now = Instant::now();
        // Window and DRM setup must not count in the first scene's CPU.
        if !st.started {
            st.started = true;
            st.scene_start = now;
            st.sampler = Sampler::start();
        }
        let scene = st.scenes[st.current];
        if now - st.scene_start < duration {
            apply_frame(&ui, &geo, scene, now - st.scene_start, st.frame);
            st.frame += 1;
            if let Some(last) = st.last_tick.replace(now)
                && scene != Scene::Clock
            {
                st.times.push(now - last);
            }
            return;
        }
        let stats = frame_stats(&st.times);
        let base = base_record(&variant, &opts_c, &backend, scene, (w, h), geo.scale);
        let record = st.sampler.finish(base, stats);
        st.records.push(record);
        st.current += 1;
        let Some(&next) = st.scenes.get(st.current) else {
            timer.stop();
            let _ = slint::quit_event_loop();
            return;
        };
        ui.set_scene(next.index());
        timer.set_interval(interval(next));
        st.times.clear();
        st.last_tick = None;
        st.frame = 0;
        st.scene_start = Instant::now();
        st.sampler = Sampler::start();
    });
    slint::run_event_loop()?;
    ui.hide()?;
    let records = std::mem::take(&mut state.borrow_mut().records);
    Ok(records)
}
