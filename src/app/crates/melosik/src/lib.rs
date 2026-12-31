//! Start-up of the melosik binary, kept out of main.rs so that it is tested on the host.

// The UI loop, the art thread and the player catch panics: the alarm outlives a bug in a
// screen, an image or a decoder.
#[cfg(panic = "abort")]
compile_error!("melosik relies on catching panics: build it with panic = \"unwind\"");

pub mod about;
pub mod alarm;
pub mod amp_log;
pub mod art;
pub mod battery;
pub mod clock;
pub mod commands;
pub mod confirmed;
pub mod controller;
pub mod hardware;
pub mod healthy;
pub mod held;
pub mod identity;
pub mod idle;
pub mod item_menus;
pub mod kept_pause;
pub mod keys;
pub mod knob;
pub mod logs;
pub mod metrics;
pub mod milestones;
pub mod network;
pub mod night;
pub mod output;
pub mod pages;
pub mod player;
pub mod power;
pub mod process;
pub mod ready;
pub mod reopen;
pub mod searches;
pub mod server;
pub mod settings;
pub mod standby;
pub mod thumbs;
pub mod turns;
pub mod ui;
pub mod watchdog;
pub mod waveforms;
pub mod zone;
pub mod zone_list;

use std::fmt::Debug;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream::select_all;
use melosik_config::{Action, Config, DEFAULT_CONFIG, Env, USAGE, load_with, parse_args};
use melosik_core::HalEvent;
use melosik_hal::InputSource;

pub use hardware::{Hardware, Roots};

/// What `main` does once the command line is read.
#[derive(Debug)]
pub enum Start {
    /// Print on stdout and exit 0.
    Print(String),
    /// Print on stderr and exit 2: a command-line or config error.
    Fail(String),
    Run(Box<Launch>),
}

#[derive(Debug)]
pub struct Launch {
    pub config: Config,
    /// `-n`, kept apart: it is already merged into `config.player.name`, but it alone wins over
    /// a name set from LMS.
    pub cli_name: Option<String>,
    /// `--ready-file`.
    pub ready_file: Option<PathBuf>,
}

pub fn start<I: IntoIterator<Item = String>>(args: I, env: &Env) -> Start {
    let cli = match parse_args(args) {
        Ok(cli) => cli,
        Err(e) => return Start::Fail(format!("{e}\n{USAGE}")),
    };
    let config = match cli.action {
        Action::Help => return Start::Print(USAGE.into()),
        Action::Version => return Start::Print(version()),
        Action::PrintDefaultConfig => return Start::Print(DEFAULT_CONFIG.into()),
        Action::ListOutputs => {
            return Start::Print(output::listing(melosik_linux::alsa::list_alsa_outputs()));
        }
        Action::CheckConfig | Action::Run => match load_with(&cli, env) {
            Ok(config) => config,
            Err(e) => return Start::Fail(e.to_string()),
        },
    };
    if cli.action == Action::CheckConfig {
        return Start::Print(format!("{config:#?}"));
    }
    Start::Run(Box::new(Launch {
        config,
        cli_name: cli.set.name,
        ready_file: cli.ready_file,
    }))
}

/// Version line; the commit comes from bin/build, which knows the SHA-256 object ids.
pub fn version() -> String {
    format_version(env!("CARGO_PKG_VERSION"), option_env!("MELOSIK_GIT_SHA"))
}

fn format_version(version: &str, commit: Option<&str>) -> String {
    match commit {
        Some(sha) if !sha.is_empty() => format!("melosik {version} ({sha})"),
        _ => format!("melosik {version}"),
    }
}

/// Threads of the io runtime's blocking pool, which is shared: each sensor, the backlight, the
/// lookup of the server name and the one of a server being tried keep at most one call in flight,
/// so with one thread per device plus five, a hung driver and hung lookups together still leave a
/// thread for the save of the player name, one for the save of the settings and one for the read
/// or write of the record of confirmed versions. A backlight has one more, for the save of its
/// level.
pub fn blocking_threads(config: &Config) -> usize {
    let devices = [
        config.backlight.is_some(),
        config.backlight.is_some(),
        config.light_sensor.is_some(),
        config.battery.is_some(),
        config.rtc.is_some(),
        config.audio.status_port.is_some(),
    ];
    devices.iter().filter(|s| **s).count() + 5
}

/// A single core: the UI loop owns the main thread, everything else shares one async thread.
pub fn io_runtime(blocking: usize) -> io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(blocking)
        .build()
}

/// An io task panicked: the process stops so that the service manager restarts it.
#[derive(Debug)]
pub struct Panicked(pub String);

/// Runs the opened hardware next to `tasks`. Returns only when a task panics; a task that ends
/// normally, or no task at all, leaves the rest running. The RTC and the inputs are the alarm's:
/// see [`alarm::spawn`] and [`alarm::buttons`]. `lux` gets every reading of the light sensor,
/// for [`night::run`], which has the backlight. The gauge is read by [`battery::start`].
pub async fn serve(
    mut hw: Hardware,
    lux: tokio::sync::watch::Sender<Option<f32>>,
    mut tasks: tokio::task::JoinSet<()>,
) -> Panicked {
    if let Some((sensor, period)) = hw.light.take() {
        let sensor = Blocking::new(sensor, READ_TIMEOUT, |s| s.read_lux());
        tasks.spawn(poll("light_sensor", period, sensor, move |read| {
            tracing::debug!(lux = read, "light_sensor");
            lux.send_replace(Some(read));
        }));
    }
    tasks.spawn(watch(std::mem::take(&mut hw.inputs), |event| {
        tracing::debug!(?event, "input");
    }));
    while let Some(done) = tasks.join_next().await {
        if let Err(e) = done {
            tracing::error!(
                "io task ended: {e}; exiting with {}",
                watchdog::EXIT_STALLED
            );
            return Panicked(e.to_string());
        }
    }
    std::future::pending().await
}

/// Merges the input sources; a source that fails is logged and dropped, the others go on.
pub async fn watch(inputs: Vec<Box<dyn InputSource>>, mut report: impl FnMut(HalEvent)) {
    let mut events = select_all(inputs.into_iter().map(|input| input.events()));
    while let Some(event) = events.next().await {
        match event {
            Ok(event) => report(event),
            Err(e) => tracing::warn!("input lost: {e}"),
        }
    }
}

/// A sysfs or I2C read can hang in the driver; past this it counts as failed.
pub const READ_TIMEOUT: Duration = Duration::from_secs(2);

/// A device whose reads may block, read on the blocking pool so that the io thread never waits
/// on a driver. A read past the timeout keeps the device until it returns: reads asked in the
/// meantime fail at once rather than piling up blocked threads.
pub struct Blocking<D, T> {
    device: Option<D>,
    pending: Option<tokio::task::JoinHandle<(D, io::Result<T>)>>,
    timeout: Duration,
    read: fn(&mut D) -> io::Result<T>,
}

impl<D: Send + 'static, T: Send + 'static> Blocking<D, T> {
    pub fn new(device: D, timeout: Duration, read: fn(&mut D) -> io::Result<T>) -> Self {
        Self {
            device: Some(device),
            pending: None,
            timeout,
            read,
        }
    }

    pub async fn read(&mut self) -> io::Result<T> {
        self.run(self.read).await
    }

    /// Any other call on the device, under the same rules as [`Blocking::read`].
    pub async fn run(
        &mut self,
        op: impl FnOnce(&mut D) -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        let mut late_value = None;
        if let Some(late) = self.pending.take_if(|p| p.is_finished()) {
            self.device = late.await.ok().map(|(device, value)| {
                late_value = Some(value);
                device
            });
        }
        if self.pending.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the previous read has not returned",
            ));
        }
        let Some(mut device) = self.device.take() else {
            return Err(io::Error::other("lost after a panic in its driver"));
        };
        let mut task = tokio::task::spawn_blocking(move || {
            // It may be an open device, whose close waits on its driver.
            drop(late_value);
            let value = op(&mut device);
            (device, value)
        });
        match tokio::time::timeout(self.timeout, &mut task).await {
            Ok(Ok((device, value))) => {
                self.device = Some(device);
                value
            }
            Ok(Err(e)) => Err(io::Error::other(format!(
                "lost after a panic in its driver: {e}"
            ))),
            Err(_) => {
                self.pending = Some(task);
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("no answer within {:?}", self.timeout),
                ))
            }
        }
    }
}

/// Reads a sensor at a fixed period; logs only when it starts or stops failing, so that a
/// missing sensor cannot flood the log. `period` must not be zero; the config sets its floor.
pub async fn poll<D: Send + 'static, T: Debug + Send + 'static>(
    what: &'static str,
    period: Duration,
    mut device: Blocking<D, T>,
    mut report: impl FnMut(T),
) {
    let mut ticks = tokio::time::interval(period);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut failing = false;
    loop {
        ticks.tick().await;
        match device.read().await {
            Ok(value) => {
                if failing {
                    tracing::info!("{what}: readable again");
                    failing = false;
                }
                report(value);
            }
            Err(e) if !failing => {
                tracing::warn!("{what}: unreadable: {e}");
                failing = true;
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests;
