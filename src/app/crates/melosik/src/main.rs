use std::cell::RefCell;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use melosik::milestones::{self, Milestones};
use melosik::output;
use melosik::player::{self, Fault};
use melosik::ui::{self, Bridge, Fit};
use melosik::watchdog::{self, Watchdog};
use melosik::{Hardware, Launch, Roots, Start, alarm, identity, keys};
use melosik_config::{Config, Display, Env, LogFormat};
use melosik_linux::keyboard::{KeyboardSink, WindowInput};
use melosik_linux::system;
use melosik_ui::{AppWindow, Lang, Model};
use slint::ComponentHandle;
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tracing_subscriber::EnvFilter;

thread_local! {
    /// Set once the window exists; the io thread reaches it through `invoke_from_event_loop`.
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

fn refresh() {
    if let Some(f) = REFRESH.with_borrow(Clone::clone) {
        f();
    }
}

fn main() -> ExitCode {
    let started = Instant::now();
    let launch = match melosik::start(std::env::args().skip(1), &Env::from_process()) {
        Start::Print(text) => {
            // The default config is a file's text: redirected, it must stay verbatim.
            if text.ends_with('\n') {
                print!("{text}");
            } else {
                println!("{text}");
            }
            return ExitCode::SUCCESS;
        }
        Start::Fail(text) => {
            eprintln!("{text}");
            return ExitCode::from(2);
        }
        Start::Run(launch) => launch,
    };
    init_logs(&launch.config);
    let milestones = Arc::new(Milestones::new(started, system::uptime));
    milestones.reach(milestones::CONFIG_LOADED);
    match run(*launch, milestones, started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("melosik: {err}");
            ExitCode::FAILURE
        }
    }
}

fn init_logs(config: &Config) {
    let filter = config
        .log
        .filter
        .clone()
        .unwrap_or_else(|| config.log.level.as_str().to_owned());
    let builder = tracing_subscriber::fmt().with_env_filter(EnvFilter::new(filter));
    match config.log.format {
        LogFormat::Text => builder.init(),
        LogFormat::Json => builder.json().init(),
    }
}

fn stop(code: u8) -> ! {
    std::process::exit(i32::from(code))
}

fn run(
    launch: Launch,
    milestones: Arc<Milestones>,
    started: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    let Launch { config, cli_name } = launch;
    if let Some(display) = &config.display {
        let env = |name| std::env::var(name).ok();
        ui::backend(
            display,
            env("SLINT_BACKEND").as_deref(),
            Path::new("/dev/dri"),
        )?;
        if let Some(rotation) = ui::kms_rotation(display, env("SLINT_KMS_ROTATION").as_deref()) {
            // Slint reads the rotation only from the environment. No other thread runs yet.
            #[allow(unsafe_code)]
            unsafe {
                std::env::set_var("SLINT_KMS_ROTATION", rotation);
            }
        }
    }
    let fault = Fault::parse(std::env::var(player::FAULT_VAR).ok().as_deref());
    let rt = melosik::io_runtime(melosik::blocking_threads(&config))?;
    let mut hw: Hardware = {
        let _io = rt.enter();
        melosik::hardware::open(&config, &Roots::default())
    };
    let sources = identity::Sources {
        config_mac: config.player.mac.clone(),
        cli_name,
        config_name: config.player.name.clone(),
        hostname: system::hostname(),
    };
    let (who, stored) = identity::load(&config.paths.data_dir, &sources);
    tracing::info!(mac = %who.mac, name = who.name, "player");

    let spec = output::spec(&config.audio);
    let audio = config.audio.clone();
    let opened = milestones.clone();
    let out = output::start(
        &config.audio.output,
        move || output::build(&spec, &audio),
        std::thread::sleep,
        move || opened.reach(milestones::AUDIO_OPEN),
    )?;
    let engine = player::start_engine(out, &config.audio, fault)?;
    let audio_beats = engine.status.clone();
    let alarm_engine = engine.commands.clone();

    let bridge = Bridge::new(|| {
        // Fails only before the event loop exists; the first refresh takes what came before.
        let _ = slint::invoke_from_event_loop(refresh);
    });
    let mut tasks = JoinSet::new();
    let (io_beats, alarm_beats) = {
        let _io = rt.enter();
        if fault == Fault::PanicIo {
            tasks.spawn(async { panic!("injected io fault") });
        }
        let status = engine.status.clone();
        let (beats, server, lms_volume) = player::spawn_io(
            &mut tasks,
            &config,
            &who,
            stored,
            engine,
            milestones.clone(),
            started,
        );
        let link = alarm::AlarmLink {
            engine: alarm_engine,
            status,
            server,
        };
        let handle = alarm::spawn(&mut tasks, &config, who.mac, hw.rtc.take(), link);
        let (turns, knob) = mpsc::channel(KNOB_QUEUE);
        tasks.spawn(ui::volume(lms_volume, knob, bridge.clone()));
        tasks.spawn(alarm::buttons(
            std::mem::take(&mut hw.inputs),
            handle.inputs,
            ui::knob_to(turns),
        ));
        (beats, handle.beats)
    };

    let now = Instant::now();
    let limit = Duration::from_secs(u64::from(config.system.watchdog_s));
    let mut dog = Watchdog::new(limit);
    dog.watch("audio", move || audio_beats.beats.load(Relaxed), now);
    dog.watch("io", move || io_beats.load(Relaxed), now);
    dog.watch("alarm", move || alarm_beats.load(Relaxed), now);
    let ui_beats = Arc::new(AtomicU64::new(0));
    if config.display.is_some() {
        let ui = ui_beats.clone();
        dog.watch("ui", move || ui.load(Relaxed), now);
    }
    std::thread::Builder::new()
        .name("melosik-watchdog".into())
        .spawn(move || {
            watchdog::supervise(dog, || {
                std::thread::sleep(watchdog::PERIOD);
                Instant::now()
            });
            stop(watchdog::EXIT_STALLED)
        })?;

    let Some(display) = &config.display else {
        rt.block_on(async {
            tokio::select! {
                _ = melosik::serve(hw, tasks) => stop(watchdog::EXIT_STALLED),
                _ = tokio::signal::ctrl_c() => {}
            }
        });
        return Ok(());
    };
    let keyboard = hw.keyboard.take();
    std::thread::Builder::new()
        .name("melosik-io".into())
        .spawn(move || {
            rt.block_on(melosik::serve(hw, tasks));
            stop(watchdog::EXIT_STALLED)
        })?;
    let model = Model::new(
        Lang::default(),
        config.server.host.clone().unwrap_or_default(),
    );
    show(display, keyboard, &ui_beats, &milestones, bridge, model)?;
    Ok(())
}

/// Knob turns waiting for the volume task; more is a stuck io thread, and turns are dropped.
const KNOB_QUEUE: usize = 16;

/// The clock minute and a resized window are picked up within this.
const TICK: Duration = Duration::from_secs(1);

fn show(
    display: &Display,
    keyboard: Option<KeyboardSink>,
    beats: &Arc<AtomicU64>,
    milestones: &Arc<Milestones>,
    bridge: Arc<Bridge>,
    model: Model,
) -> Result<(), slint::PlatformError> {
    let mut selector = slint::BackendSelector::new().renderer_name("software".into());
    let env = std::env::var("SLINT_BACKEND").ok();
    if let Ok(Some(name)) = ui::backend(display, env.as_deref(), Path::new("/dev/dri")) {
        selector = selector.backend_name(name.into());
    }
    selector.select()?;
    let window = AppWindow::new()?;
    if let Some((width, height)) = display.size {
        window
            .window()
            .set_size(slint::PhysicalSize::new(width, height));
    }
    window.window().set_fullscreen(display.fullscreen);
    if let Some(sink) = keyboard {
        let sink = Rc::new(sink);
        let keys_sink = sink.clone();
        window.on_key(move |text: slint::SharedString, pressed| {
            if let Some(name) = keys::from_text(&text) {
                keys_sink.post(WindowInput::Key { name, pressed });
            }
        });
        window.on_wheel(move |delta_y| {
            let delta = keys::wheel_steps(delta_y);
            if delta != 0 {
                sink.post(WindowInput::Wheel { delta });
            }
        });
    }

    let started = Instant::now();
    let weak = window.as_weak();
    let display = display.clone();
    let state = RefCell::new((model, Fit::default()));
    let hide = slint::Timer::default();
    let update: Rc<dyn Fn()> = Rc::new(move || {
        let Some(ui) = weak.upgrade() else { return };
        let at = started.elapsed();
        let (model, fit) = &mut *state.borrow_mut();
        for u in bridge.take() {
            model.apply(&u, at);
        }
        let size = ui.window().size();
        if fit.changed(size.width, size.height) {
            let (screen, forced) = ui::screen(&display, size.width, size.height);
            let (layout, scale) = melosik_ui::set_screen(&ui, screen, forced);
            tracing::info!(?layout, scale, size.width, size.height, "screen");
        }
        let wall = ui::wall_clock(&jiff::Zoned::now());
        melosik_ui::present(&ui, model, &wall, at);
        if let Some(when) = model.volume_hide_at().filter(|t| *t > at) {
            hide.start(slint::TimerMode::SingleShot, when - at, refresh);
        }
    });
    REFRESH.with_borrow_mut(|r| *r = Some(update));
    let tick = slint::Timer::default();
    tick.start(slint::TimerMode::Repeated, TICK, refresh);

    let beats = beats.clone();
    let beat = slint::Timer::default();
    beat.start(slint::TimerMode::Repeated, watchdog::PERIOD, move || {
        beats.fetch_add(1, Relaxed);
    });
    // Fires on the first turn of the event loop, assumed to follow the first frame; not yet
    // checked on the board. A start-up figure, not a vsync timestamp.
    let shown = milestones.clone();
    slint::Timer::single_shot(Duration::ZERO, move || {
        refresh();
        shown.reach(milestones::FIRST_FRAME);
    });
    window.run()
}
