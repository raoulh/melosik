use std::cell::RefCell;
use std::net::Ipv4Addr;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};

use jiff::tz::TimeZone;
use melosik::amp_log;
use melosik::art::{self, ArtHandle, ArtThread};
use melosik::clock;
use melosik::commands::{COMMAND_QUEUE, CommandQueue, Dropped};
use melosik::confirmed;
use melosik::controller::{self, Commands, Screen, Server};
use melosik::healthy;
use melosik::held;
use melosik::kept_pause::KeptPause;
use melosik::knob::Knob;
use melosik::metrics;
use melosik::milestones::{self, Milestones};
use melosik::network;
use melosik::night::Activity;
use melosik::output;
use melosik::player::{self, Fault};
use melosik::power::{Alarm, Standby};
use melosik::ready::{self, ReadyFile};
use melosik::searches::{self, Searches};
use melosik::server::{self, Lan, SERVER_QUEUE};
use melosik::settings::{self, Store};
use melosik::thumbs::{self, ThumbThread, Thumbs};
use melosik::ui::{self, Bridge, Fit};
use melosik::watchdog::{self, End, Watchdog};
use melosik::waveforms::{self, WaveformThread, Waveforms};
use melosik::zone;
use melosik::zone_list::{self, ZoneTimes};
use melosik::{Hardware, Launch, Roots, Start, alarm, battery, identity, keys, standby};
use melosik_alarm::POWER_ECHO;
use melosik_config::{Config, Display, Env};
use melosik_core::{CommandSink, Language, Mac, ServerTarget, SettingChange, UiUpdate};
use melosik_linux::keyboard::{KeyboardSink, WindowInput};
use melosik_linux::system::{self, RealtimeCpu};
use melosik_lms::CONNECT_HOLD;
use melosik_net::{CoverCache, HyperTransport};
use melosik_ui::browse_screen::{BrowseScreen, Thumbnails, wire_browse, wire_picker};
use melosik_ui::modes_screen::{ModesScreen, wire_modes};
use melosik_ui::queue_screen::{QueueScreen, wire_queue};
use melosik_ui::sheet_screen::{SheetScreen, wire_sheet};
use melosik_ui::transition::{self, Motion};
use melosik_ui::{AppWindow, Lang, Model};
use slint::ComponentHandle;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinSet;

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
    melosik::logs::init(&launch.config.log);
    let milestones = Arc::new(Milestones::new(started, system::uptime));
    milestones.reach(milestones::CONFIG_LOADED);
    let ready = Arc::new(ReadyFile::new(launch.ready_file.clone()));
    let saved = Arc::new(settings::Opened::new());
    let last_save = Arc::new(alarm::LastSave::new());
    let ended = run(*launch, milestones, started, &ready, &saved, &last_save);
    ready.end();
    alarm::before_exit(&last_save);
    settings::before_exit(&saved);
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("melosik: {err}");
            ExitCode::FAILURE
        }
    }
}

/// `serve` only returns when an io task has panicked.
async fn serve_then_exit(
    hw: Hardware,
    lux: watch::Sender<Option<f32>>,
    tasks: JoinSet<()>,
    ready: &ReadyFile,
) {
    melosik::serve(hw, lux, tasks).await;
    ready.end();
    stop(watchdog::EXIT_STALLED)
}

fn stop(code: u8) -> ! {
    std::process::exit(i32::from(code))
}

fn run(
    launch: Launch,
    milestones: Arc<Milestones>,
    started: Instant,
    ready: &Arc<ReadyFile>,
    saved: &Arc<settings::Opened>,
    last_save: &Arc<alarm::LastSave>,
) -> Result<(), Box<dyn std::error::Error>> {
    let Launch {
        mut config,
        cli_name,
        ..
    } = launch;
    let env = |name| std::env::var(name).ok();
    // A screen that cannot be opened leaves the player and the local alarm running headless.
    let display = config.display.clone();
    let screen = display.as_ref().and_then(|display| {
        let backend = env("SLINT_BACKEND");
        let slint = ui::SlintEnv {
            backend: backend.as_deref(),
            drm_device: env("SLINT_DRM_DEVICE").is_some(),
            linuxfb: env("SLINT_BACKEND_LINUXFB").is_some(),
        };
        match ui::backend(display, slint, Path::new(ui::DRI)) {
            Ok(name) => Some((display, name)),
            Err(e) => {
                tracing::error!("{e}; running without a screen");
                None
            }
        }
    });
    if let Some((display, _)) = screen
        && let Some(rotation) = ui::kms_rotation(display, env("SLINT_KMS_ROTATION").as_deref())
    {
        // SAFETY: no other thread exists yet, so none can read the environment meanwhile;
        // the watchdog, io and audio threads all start below.
        #[allow(unsafe_code)]
        unsafe {
            std::env::set_var("SLINT_KMS_ROTATION", rotation);
        }
    }
    let fault = Fault::parse(std::env::var(player::FAULT_VAR).ok().as_deref());
    let watchdog_limit = Duration::from_secs(u64::from(config.system.watchdog_s));
    let left = watchdog::start_left(fault.start_limit(), watchdog_limit, started.elapsed());
    let (starting, watched) = watchdog::starting("ready file");
    let on_stall = ready.clone();
    std::thread::Builder::new()
        .name("melosik-watchdog".into())
        .spawn(move || {
            let tick = || {
                std::thread::sleep(watchdog::PERIOD);
                Instant::now()
            };
            if watchdog::guard(&watched, left, tick, || on_stall.end()) != End::Abandoned {
                stop(watchdog::EXIT_STALLED)
            }
        })?;
    ready.clear();
    let (to_save, alarm_save) = (saved.clone(), last_save.clone());
    ready::on_stop_signal(ready, move || {
        alarm::before_exit(&alarm_save);
        settings::before_exit(&to_save);
        stop(0)
    });
    starting.step("io runtime");
    let realtime_cpu = RealtimeCpu::current();
    let rt = melosik::io_runtime(melosik::blocking_threads(&config))?;
    starting.step("hardware");
    let mut hw: Hardware = {
        let _io = rt.enter();
        melosik::hardware::open(&config, &Roots::default())
    };
    hw.leave_out_absent(&mut config);
    let sources = identity::Sources {
        config_mac: config.player.mac.clone(),
        cli_name,
        config_name: config.player.name.clone(),
        hostname: system::hostname(),
    };
    starting.step("identity");
    let (who, stored) = identity::load(&config.paths.data_dir, &sources);
    tracing::info!(mac = %who.mac, name = who.name, "player");
    starting.step("settings");
    let user = saved.get_or_init(|| Store::open(&config)).clone();
    if fault == Fault::UnsavedSetting {
        user.apply(SettingChange::Language(Language::French));
        tracing::info!("injected unsaved setting");
    }
    let lang = Lang::from(user.language());

    let spec = output::spec(&config.audio);
    let audio = config.audio.clone();
    let opened = milestones.clone();
    starting.step("audio output");
    let out = output::start(
        &config.audio.output,
        move || output::build(&spec, &audio),
        std::thread::sleep,
        move || opened.reach(milestones::AUDIO_OPEN),
    )?;
    starting.step("player and alarm");
    let engine = player::start_engine(out, &config.audio, config.eq.as_ref(), fault)?;
    let audio_beats = engine.status.clone();
    let alarm_engine = engine.commands.clone();

    let knob_taken = Arc::new(AtomicBool::new(false));
    let bridge = Bridge::new(|| {
        // Fails only before the event loop exists; the first refresh takes what came before.
        let _ = slint::invoke_from_event_loop(refresh);
    });
    // Covers are optional: without the art thread they show as missing, and the rest runs.
    let art = screen
        .is_some()
        .then(|| {
            ArtThread::spawn(Box::new(art::prepare), {
                let bridge = bridge.clone();
                Box::new(move |cover| bridge.post_cover(cover))
            })
            .inspect_err(
                |e| tracing::warn!(error = %e, "art: cannot start the thread; no cover art"),
            )
            .ok()
        })
        .flatten();
    let thumbs = screen
        .is_some()
        .then(|| {
            ThumbThread::spawn(Box::new(thumbs::prepare), {
                let bridge = bridge.clone();
                Box::new(move |key, thumb| bridge.post_thumb(key, thumb))
            })
            .inspect_err(
                |e| tracing::warn!(error = %e, "thumbnails: cannot start the thread; none shown"),
            )
            .ok()
        })
        .flatten();
    let mut tasks = JoinSet::new();
    let (lux, lux_rx) = watch::channel(None);
    let activity = Arc::new(Activity::default());
    let times = ZoneTimes::default();
    let (io_beats, alarm_beats, commands, to_network, to_clock, zone, waveforms) = {
        let _io = rt.enter();
        if fault == Fault::PanicIo {
            tasks.spawn(async { panic!("injected io fault") });
        }
        if fault == Fault::PanicIoOnSignal {
            // Installed before the app can be ready: an unhandled SIGUSR1 kills the process.
            let mut usr1 = signal(SignalKind::user_defined1())?;
            tasks.spawn(async move {
                usr1.recv().await;
                panic!("injected io fault");
            });
        }
        let status = engine.status.clone();
        if config.log.metrics {
            metrics::spawn(&mut tasks, &config.log, status.clone(), milestones.clone());
        }
        let (to_target, target) = watch::channel(server::first_target(&config, &user));
        let player::IoLinks {
            beats,
            server,
            gain,
            player_name,
            rename,
            name_lost,
            search_again,
            next_search,
        } = player::spawn_io(
            &mut tasks,
            &config,
            &who,
            stored,
            engine,
            target.clone(),
            milestones.clone(),
        );
        let (turns, turns_rx) = mpsc::channel(KNOB_QUEUE);
        let (to_lms, to_lms_rx) = mpsc::channel(COMMAND_QUEUE);
        let (tell_dropped, dropped) = watch::channel(Dropped::default());
        let (tell_alarm, news) = alarm::server_news();
        let tell_choice = tell_alarm.clone();
        let (named, names) = watch::channel(None);
        let zones = zone::spawn(&mut tasks, names);
        let zone = zones.used.clone();
        let link = alarm::AlarmLink {
            engine: alarm_engine,
            status: status.clone(),
            server: server.clone(),
            target: target.clone(),
            news,
            zone: zone.clone(),
        };
        let handle = alarm::spawn(&mut tasks, &config, who.mac, hw.rtc.take(), link);
        let _ = last_save.set(handle.last_save.clone());
        let http = config.server.http_port;
        let (grouped_at, pause_at) = (target.clone(), target.clone());
        let missing = bridge.clone();
        tasks.spawn(held::run(
            held::Followed {
                status: status.clone(),
                server: server.clone(),
                ringing: handle.ringing.clone(),
                snoozed: handle.snoozed.clone(),
            },
            move |ip| {
                let port = server::http_port(&grouped_at.borrow(), http);
                held::grouped(ip, port, who.mac)
            },
            move |ip| {
                let port = server::http_port(&pause_at.borrow(), http);
                alarm::tell_server(ip, port, who.mac, alarm::Told::Pause)
            },
            move |u| missing.post(u),
        ));
        let post = bridge.clone();
        let (to_preview, preview) = watch::channel(None);
        let tell = bridge.clone();
        let battery = battery::start(&mut tasks, hw.gauge.take(), move |u| tell.post(u));
        amp_log::start(&mut tasks, config.audio.status_port.clone());
        let (standby, power) = standby::spawn(
            &mut tasks,
            &config,
            standby::Parts {
                inputs: std::mem::take(&mut hw.inputs),
                backlight: hw.backlight.take(),
                lux: lux_rx,
                ringing: handle.ringing.clone(),
                snoozed: handle.snoozed.clone(),
                alarm: handle.inputs.clone(),
                activity: activity.clone(),
                idle_delay: user.turn_off_when_idle(),
                night_rules: user.night_rules(),
                preview,
                battery: battery.clone(),
                streams: Box::new({
                    let status = status.clone();
                    move || status.stream_playing.load(Relaxed)
                }),
            },
            move || zones.now(),
            move |u| post.post(u),
            ui::knob_to(
                turns,
                to_lms.clone(),
                activity.clone(),
                knob_taken.clone(),
                bridge.clone(),
                ui::RingKnob {
                    of: handle.knob.clone(),
                    turns: handle.turns.clone(),
                    alarm: Alarm {
                        ringing: handle.ringing.clone(),
                        snoozed: handle.snoozed.clone(),
                    },
                },
            ),
        );
        let waveforms = screen
            .is_some()
            .then(|| {
                let (bridge, ringing) = (bridge.clone(), handle.ringing.clone());
                waveforms::start(&config, &user, status, ringing, move |u| bridge.post(u))
            })
            .flatten();
        tasks.spawn(lms_controller(
            &config,
            target.clone(),
            server.clone(),
            who.mac,
            ToScreen {
                art: art.as_ref().map(ArtThread::handle),
                thumbs: thumbs.as_ref().map(ThumbThread::handle),
                waveforms: waveforms.as_ref().map(WaveformThread::handle),
                post: ui::post_with_resync(bridge.clone(), tell_alarm.clone()),
                alarm: tell_alarm,
                standby,
                knob: Knob::new(gain),
            },
            turns_rx,
            Commands::new(to_lms_rx, LMS_TIMEOUT).dropping(dropped),
        ));
        let (to_settings, changes) = mpsc::channel(settings::CHANGE_QUEUE);
        let known = settings::Known::new(
            &config,
            target,
            server.clone(),
            battery,
            player_name,
            name_lost,
            sources.name_is_fixed(),
        );
        let post = bridge.clone();
        tasks.spawn(settings::run(user, changes, known, move |u| post.post(u)));
        let post = bridge.clone();
        let player_link = search_again.clone();
        let to_server = screen.is_some().then(|| {
            let (to_server, choices) = mpsc::channel(SERVER_QUEUE);
            let links = server::Links {
                target: to_target,
                joined: server,
                search_again,
                next_search,
                alarm: tell_choice,
                locked: config.server.host.is_some(),
                http_port: config.server.http_port,
            };
            let lan = Lan::new(who.mac);
            tasks.spawn(server::run(choices, lan, links, move |u| post.post(u)));
            to_server
        });
        bridge.post(UiUpdate::About(melosik::about::read(
            config.system.version_file.as_deref(),
            &system::kernel(),
            who.mac,
        )));
        let post = bridge.clone();
        let class = Path::new(melosik_linux::NET_CLASS);
        let host = move || melosik_linux::wired::host(class);
        let (to_network, network) = network::service(&config.network, class, host, move |view| {
            post.post(UiUpdate::Networks(view));
        });
        tasks.spawn(network);
        let post = bridge.clone();
        let watched = Arc::new(Notify::new());
        let links = clock::Links {
            named,
            zone: zone.clone(),
            alarm: handle.inputs.clone(),
            watched: watched.clone(),
        };
        let clock_command = config.system.clock_command.as_deref();
        let clock = clock::service(clock_command, realtime_cpu, links, move |settings| {
            post.post(UiUpdate::Clock(settings));
        });
        let to_clock = clock.map(|(to_clock, service)| {
            tasks.spawn(service);
            let post = bridge.clone();
            tasks.spawn(zone_list::offer(watched, times.clone(), move |zones| {
                post.post(UiUpdate::Zones(zones));
            }));
            to_clock
        });
        let (to_searches, asked) = mpsc::channel(searches::SEARCH_QUEUE);
        let kept = Searches::open(config.paths.data_dir.join(searches::FILE));
        let (post, local) = (bridge.clone(), zone.clone());
        let today =
            move || ui::day_number(&jiff::Timestamp::now().to_zoned(local.borrow().clone()));
        tasks.spawn(searches::run(kept, asked, today, move |u| post.post(u)));
        let commands = CommandQueue::new(
            to_lms,
            handle.inputs.clone(),
            to_settings,
            rename,
            knob_taken.clone(),
            activity.clone(),
        )
        .with_network(Some(to_network.clone()))
        .with_clock(to_clock.clone())
        .with_dropped(tell_dropped)
        .with_preview(to_preview)
        .with_server(to_server)
        .with_power(power)
        .with_searches(to_searches)
        .with_player_link(player_link);
        tasks.spawn(ui::next_alarm_card(
            handle.upcoming,
            bridge.clone(),
            SystemTime::now,
        ));
        tasks.spawn(ui::alarm_screen(
            handle.alarms,
            handle.owner,
            handle.alarms_on,
            (handle.ringing, handle.snoozed),
            handle.snooze,
            handle.default_volume,
            bridge.clone(),
        ));
        (
            beats,
            handle.beats,
            commands,
            to_network,
            to_clock,
            zone,
            waveforms,
        )
    };

    let now = Instant::now();
    let mut dog = Watchdog::new(watchdog_limit);
    dog.watch("audio", move || audio_beats.beats.load(Relaxed), now);
    dog.watch("io", move || io_beats.load(Relaxed), now);
    let alarm_dog = alarm_beats.clone();
    dog.watch("alarm", move || alarm_dog.load(Relaxed), now);
    let ui_beats = Arc::new(AtomicU64::new(0));
    let ui_gone = Arc::new(AtomicBool::new(false));
    {
        let signals = healthy::Signals::new(
            config.display.as_ref(),
            ui_gone.clone(),
            ui_beats.clone(),
            alarm_beats.clone(),
            milestones.clone(),
        );
        let mut plan = healthy::Plan::new(
            config.system.healthy_command.clone(),
            tokio::time::Instant::from_std(started),
            config.system.watchdog_s,
            realtime_cpu,
        );
        plan.record =
            confirmed::Record::new(&config.paths.data_dir, config.system.version_file.clone());
        if fault == Fault::ShortConfirm {
            (plan.window, plan.hold) = healthy::SHORT_CONFIRM;
        }
        let ms = milestones.clone();
        let ready = ready.clone();
        let _io = rt.enter();
        tasks.spawn(async move {
            healthy::confirm(
                &plan,
                || signals.snapshot(),
                || {
                    ms.reach(milestones::RUNNING);
                    ready.create();
                },
            )
            .await;
        });
    }
    if screen.is_some() {
        let (ui, gone) = (ui_beats.clone(), ui_gone.clone());
        // Once the window has failed nothing beats for it, and the rest must keep running.
        dog.watch(
            "ui",
            move || {
                if gone.load(Relaxed) {
                    ui.fetch_add(1, Relaxed) + 1
                } else {
                    ui.load(Relaxed)
                }
            },
            now,
        );
    }
    starting.done(dog);

    let window = screen.and_then(|(display, name)| match open(display, name) {
        Ok(window) => Some((display, window)),
        Err(e) => {
            tracing::error!(error = %e, "display: cannot open the window; running without a screen");
            None
        }
    });
    let Some((display, window)) = window else {
        ui_gone.store(true, Relaxed);
        activity.no_screen();
        network::no_screen(to_network);
        clock::no_screen(to_clock);
        // Closes the handles too: no cover is fetched for a screen that is not there.
        drop(art);
        drop(thumbs);
        // Not dropped: the player and the alarm would wait for the disk it may be reading.
        if let Some(waveforms) = waveforms {
            waveforms.detach();
        }
        rt.block_on(serve_then_exit(hw, lux, tasks, ready));
        return Ok(());
    };
    let keyboard = hw.keyboard.take();
    let feeds = Feeds {
        bridge,
        art: art.as_ref().map(ArtThread::handle),
        thumbs: thumbs.as_ref().map(ThumbThread::handle),
        commands,
        zone,
        times,
    };
    let on_panic = ready.clone();
    let io = std::thread::Builder::new()
        .name("melosik-io".into())
        .spawn(move || rt.block_on(serve_then_exit(hw, lux, tasks, &on_panic)))?;
    let model = Model::new(lang, config.server.host.clone().unwrap_or_default())
        .with_snooze_min(config.alarm.snooze_min);
    // A panic in the UI must not take the player and the local alarm down with it.
    let shown = panic::catch_unwind(AssertUnwindSafe(|| {
        show(
            &window,
            display,
            keyboard,
            &ui_beats,
            &milestones,
            feeds,
            model,
        )
    }));
    match shown {
        Ok(Ok(())) => tracing::info!("display: the window closed; running without a screen"),
        Ok(Err(e)) => {
            tracing::error!(error = %e, "display: the window failed; running without a screen")
        }
        Err(_) => tracing::error!("display: the window panicked; running without a screen"),
    }
    ui_gone.store(true, Relaxed);
    // A screen that died holding the knob would leave the volume without it.
    knob_taken.store(false, Relaxed);
    activity.no_screen();
    // Headless from here on, so no cover is wanted; the io join only returns if io panics.
    drop(art);
    drop(thumbs);
    drop(waveforms);
    network::no_screen(to_network);
    clock::no_screen(to_clock);
    io.join().map_err(|_| "the io thread panicked")?;
    Ok(())
}

fn open(display: &Display, backend: Option<&str>) -> Result<AppWindow, slint::PlatformError> {
    let mut selector = slint::BackendSelector::new().renderer_name("software".into());
    if let Some(name) = backend {
        selector = selector.backend_name(name.into());
    }
    selector.select()?;
    let window = melosik_ui::new_window()?;
    if let Some((width, height)) = display.size {
        window
            .window()
            .set_size(slint::PhysicalSize::new(width, height));
    }
    window.window().set_fullscreen(display.fullscreen);
    Ok(window)
}

/// Knob turns waiting for the LMS controller; more is a stuck io thread, and turns are dropped.
const KNOB_QUEUE: usize = 16;

/// A command or a cover past this counts as failed; Cometd's hold gets this much on top.
const LMS_TIMEOUT: Duration = Duration::from_secs(10);
// Otherwise the end of an alarm by a power command still waiting for its answer would count as
// someone's stop.
const _: () = assert!(POWER_ECHO.as_secs() > LMS_TIMEOUT.as_secs());

/// Covers live in their own folder: every file in it counts in the bound and is evicted
/// oldest first, except a `.part` being written, which its writer renames or removes.
const COVERS_DIR: &str = "covers";

/// What the controller feeds the screen through: the background workers, if they run, and the
/// bridge to the UI thread; with the volume it shows.
struct ToScreen<P> {
    art: Option<ArtHandle>,
    thumbs: Option<Thumbs>,
    waveforms: Option<Waveforms>,
    post: P,
    alarm: alarm::TellAlarm,
    standby: Standby,
    knob: Knob,
}

fn lms_controller<P: Fn(UiUpdate) + Send + 'static>(
    config: &Config,
    target: watch::Receiver<ServerTarget>,
    joined: watch::Receiver<Option<Ipv4Addr>>,
    player: Mac,
    to_screen: ToScreen<P>,
    turns: mpsc::Receiver<i32>,
    commands: Commands,
) -> impl Future<Output = ()> + Send + 'static {
    let port = config.server.http_port;
    let ToScreen {
        art,
        thumbs,
        waveforms,
        post,
        alarm,
        standby,
        knob,
    } = to_screen;
    let screen = Screen {
        covers: art,
        cache: CoverCache::new(
            config.paths.cache_dir.join(COVERS_DIR),
            config.paths.cover_cache_mb,
            art::readable,
        ),
        post,
        turns,
        commands,
        thumbs,
        waveforms,
        alarm,
        standby,
        kept: KeptPause::default(),
        knob,
    };
    let connect = |s: &Server| {
        (
            HyperTransport::new(&s.host, s.port, LMS_TIMEOUT),
            HyperTransport::new(&s.host, s.port, CONNECT_HOLD + LMS_TIMEOUT),
        )
    };
    controller::follow(target, joined, port, connect, player, screen)
}

/// The clock minute and a resized window are picked up within this.
const TICK: Duration = Duration::from_secs(1);

/// The other threads' side of the screen: their updates, the cover art worker if it runs, and
/// where the screen's commands go.
struct Feeds {
    bridge: Arc<Bridge>,
    art: Option<ArtHandle>,
    thumbs: Option<Thumbs>,
    commands: CommandQueue,
    zone: watch::Receiver<TimeZone>,
    times: ZoneTimes,
}

fn show(
    window: &AppWindow,
    display: &Display,
    keyboard: Option<KeyboardSink>,
    beats: &Arc<AtomicU64>,
    milestones: &Arc<Milestones>,
    feeds: Feeds,
    mut model: Model,
) -> Result<(), slint::PlatformError> {
    let Feeds {
        bridge,
        art,
        thumbs,
        commands,
        zone,
        times,
    } = feeds;
    let commands: Rc<dyn CommandSink> = Rc::new(commands);
    let lang = model.lang();
    model.set_motion(Motion::of(window));
    let model = Rc::new(RefCell::new(model));
    let thumbs = thumbs.map(|t| Rc::new(t) as Rc<dyn Thumbnails>);
    let browse = wire_browse(
        window,
        BrowseScreen::new(lang, commands.clone(), thumbs.clone()),
    );
    let queue = wire_queue(
        window,
        QueueScreen::new(lang, commands.clone(), thumbs.clone()),
    );
    let started = Instant::now();
    let picker = wire_picker(
        window,
        BrowseScreen::picker(lang, commands.clone(), thumbs),
        model.clone(),
        move || started.elapsed(),
    );
    melosik_ui::hold::wire_hold(window, Rc::new(move || started.elapsed()));
    let sheet = wire_sheet(
        window,
        SheetScreen::new(lang, commands.clone(), move || started.elapsed()),
        browse.clone(),
        queue.clone(),
        model.clone(),
    );
    let modes = wire_modes(
        window,
        ModesScreen::new(lang, commands.clone()),
        queue.clone(),
        sheet.clone(),
    );
    let screens = melosik_ui::wire_pages(window, browse, queue)
        .with_picker(picker)
        .with_sheet(sheet)
        .with_modes(modes);
    melosik_ui::wire_navigation(window, melosik_ui::Navigator::default());
    melosik_ui::wire_commands(window, model.clone(), commands, move || started.elapsed());
    melosik_ui::wire_zone_times(window, move |zone| times.at(zone, jiff::Timestamp::now()));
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

    let weak = window.as_weak();
    let display = display.clone();
    let fit = RefCell::new(Fit::default());
    let hide = slint::Timer::default();
    let update: Rc<dyn Fn()> = Rc::new(move || {
        let Some(ui) = weak.upgrade() else { return };
        let at = started.elapsed();
        let model = &mut *model.borrow_mut();
        let fit = &mut *fit.borrow_mut();
        let (updates, cover) = bridge.take_with_cover();
        for u in updates {
            screens.update(&ui, model, u, at);
        }
        let unreachable = model.unreachable_detail(at);
        screens.set_server(&ui, unreachable);
        let thumbs = bridge.take_thumbs();
        if !thumbs.is_empty() {
            let arrived: Vec<_> = thumbs
                .into_iter()
                .map(|(k, t)| (k.cover, k.side, t))
                .collect();
            screens.thumbs(&ui, arrived);
        }
        let size = ui.window().size();
        if fit.changed(size.width, size.height) {
            let (screen, forced) = ui::screen(&display, size.width, size.height);
            let (layout, scale) = melosik_ui::set_screen(&ui, screen, forced);
            tracing::info!(?layout, scale, size.width, size.height, "screen");
            if let Some(art) = &art {
                art.resize(melosik_ui::cover_sizes(&ui, size.width, size.height));
            }
        }
        transition::follow(&ui, model, cover, at);
        let now = jiff::Timestamp::now().to_zoned(zone.borrow().clone());
        screens.set_today(&ui, ui::day_number(&now));
        let wall = ui::wall_clock(&now);
        melosik_ui::power_motion::follow(&ui, model, &wall, at);
        melosik_ui::present(&ui, model, &wall, at);
        melosik_ui::arm_hide(&hide, model, at, refresh);
    });
    REFRESH.with_borrow_mut(|r| *r = Some(update));
    let tick = slint::Timer::default();
    tick.start(slint::TimerMode::Repeated, TICK, refresh);

    let beats = beats.clone();
    let beat = slint::Timer::default();
    beat.start(slint::TimerMode::Repeated, watchdog::PERIOD, move || {
        beats.fetch_add(1, Relaxed);
    });
    // Before the first frame, which must already be the night Clock at night.
    refresh();
    // Fires on the first turn of the event loop, assumed to follow the first frame; not yet
    // checked on the board. A start-up figure, not a vsync timestamp.
    let shown = milestones.clone();
    slint::Timer::single_shot(Duration::ZERO, move || {
        refresh();
        shown.reach(milestones::FIRST_FRAME);
    });
    window.run()
}
