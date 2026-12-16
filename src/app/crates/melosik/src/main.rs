use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use melosik::milestones::{self, Milestones};
use melosik::output::{self, OutputSpec};
use melosik::player::{self, Fault};
use melosik::watchdog::{self, Watchdog};
use melosik::{Hardware, Launch, Roots, Start, alarm, identity, keys};
use melosik_config::{Backend, Config, Display, Env, LogFormat};
use melosik_linux::keyboard::{KeyboardSink, WindowInput};
use melosik_linux::system;
use slint::ComponentHandle;
use tokio::task::JoinSet;
use tracing_subscriber::EnvFilter;

slint::slint! {
    #[edition = "1.19"]
    export component MainWindow inherits Window {
        title: "Melosik";
        // A colour no default style uses: the board test can tell the app from a blank screen.
        background: #008080;
        callback key(string, bool);
        callback wheel(float);
        TouchArea {
            scroll-event(event) => {
                root.wheel(event.delta-y / 1px);
                return accept;
            }
        }
        FocusScope {
            key-pressed(event) => {
                root.key(event.text, true);
                return accept;
            }
            key-released(event) => {
                root.key(event.text, false);
                return accept;
            }
        }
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

    let spec = OutputSpec::parse(&config.audio.output);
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

    let mut tasks = JoinSet::new();
    let (io_beats, alarm_beats) = {
        let _io = rt.enter();
        if fault == Fault::PanicIo {
            tasks.spawn(async { panic!("injected io fault") });
        }
        let status = engine.status.clone();
        let (beats, server) = player::spawn_io(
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
        tasks.spawn(alarm::buttons(
            std::mem::take(&mut hw.inputs),
            handle.inputs,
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
    show(display, keyboard, &ui_beats, &milestones)?;
    Ok(())
}

fn show(
    display: &Display,
    keyboard: Option<KeyboardSink>,
    beats: &Arc<AtomicU64>,
    milestones: &Arc<Milestones>,
) -> Result<(), slint::PlatformError> {
    let mut selector = slint::BackendSelector::new().renderer_name("software".into());
    match display.backend {
        Backend::Auto => {}
        Backend::Linuxkms => selector = selector.backend_name("linuxkms".into()),
        Backend::Winit => selector = selector.backend_name("winit".into()),
    }
    selector.select()?;
    let window = MainWindow::new()?;
    if let Some((width, height)) = display.size {
        window
            .window()
            .set_size(slint::PhysicalSize::new(width, height));
    }
    window.window().set_fullscreen(display.fullscreen);
    if let Some(sink) = keyboard {
        let sink = std::rc::Rc::new(sink);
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
    let beats = beats.clone();
    let beat = slint::Timer::default();
    beat.start(slint::TimerMode::Repeated, watchdog::PERIOD, move || {
        beats.fetch_add(1, Relaxed);
    });
    // Fires on the first turn of the event loop, assumed to follow the first frame; not yet
    // checked on the board. A start-up figure, not a vsync timestamp.
    let shown = milestones.clone();
    slint::Timer::single_shot(Duration::ZERO, move || shown.reach(milestones::FIRST_FRAME));
    window.run()
}
