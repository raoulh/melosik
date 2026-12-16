use std::process::ExitCode;

use melosik::{Hardware, Roots, Start, keys};
use melosik_config::{Backend, Config, Display, Env, LogFormat};
use melosik_linux::keyboard::{KeyboardSink, WindowInput};
use slint::ComponentHandle;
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
    let config = match melosik::start(std::env::args().skip(1), &Env::from_process()) {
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
        Start::Run(config) => config,
    };
    init_logs(&config);
    match run(&config) {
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

fn run(config: &Config) -> Result<(), Box<dyn std::error::Error>> {
    // A single core: the UI loop owns the main thread, everything else shares one async thread.
    // Sensor reads run on blocking threads, one in flight per device: two cover light and battery.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(2)
        .build()?;
    let mut hw: Hardware = {
        let _io = rt.enter();
        melosik::hardware::open(config, &Roots::default())
    };
    let Some(display) = &config.display else {
        rt.block_on(async {
            tokio::select! {
                () = melosik::serve(hw) => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        });
        return Ok(());
    };
    let keyboard = hw.keyboard.take();
    std::thread::Builder::new()
        .name("melosik-io".into())
        .spawn(move || {
            rt.block_on(async {
                melosik::serve(hw).await;
                std::future::pending::<()>().await
            })
        })?;
    show(display, keyboard)?;
    Ok(())
}

fn show(display: &Display, keyboard: Option<KeyboardSink>) -> Result<(), slint::PlatformError> {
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
    window.run()
}
