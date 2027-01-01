//! What the user changes on the Settings page: `settings.toml`, over the config.
//! Contract: docs/software/architecture.md, "Persistent data".

use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, mpsc as sync_mpsc};
use std::time::Duration;

use melosik_config::{Config, store};
use melosik_core::{
    BatteryLevel, BatteryView, DateFormat, IdleDelay, Language, NightRules, NightTheme, NotKept,
    ServerAddress, ServerTarget, SettingChange, SettingsView, TimeFormat, UiUpdate,
};
use melosik_ui::keyboard::address;
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;
use toml::{Table, Value};

use crate::server::http_port;
use formats::{DATE_FORMAT, TIME_FORMAT};
use light::Light;

mod formats;
mod light;

pub const FILE: &str = "settings.toml";
const FILE_VERSION: i64 = 1;

const LANGUAGE: &str = "language";
const WAVEFORM: &str = "waveform";
const NIGHT_THEME: &str = "night_theme";
const TURN_OFF_WHEN_IDLE: &str = "turn_off_when_idle";
const NEVER: &str = "never";
const BATTERY_LEVEL: &str = "battery_level";
const NETWORK_CHOSEN: &str = "network_chosen";
const SERVER: &str = "server";
const SERVER_HOST: &str = "host";
const SERVER_PORT: &str = "http_port";

/// Changes waiting for the task: more taps than this at once are a stuck io thread.
pub const CHANGE_QUEUE: usize = 8;

/// Flash wear: a burst of taps is one write.
const SAVE_DELAY: Duration = Duration::from_secs(2);

/// After a failed write: rare enough not to matter on a partition that stays broken.
pub(crate) const RETRY_DELAY: Duration = Duration::from_secs(60);

/// A clean stop waits this long for the alarms, then as long again for the settings: a disk that
/// hangs must not hold the process past what a supervisor grants a stop.
pub(crate) const EXIT_WAIT: Duration = Duration::from_secs(2);

/// Filled once the settings are read; a stop asked before has nothing to write.
pub type Opened = OnceLock<Arc<Store>>;

/// The settings in memory and their file. The file is kept as a table: a missing key means
/// "never changed", and a key this version does not know is written back as it was read.
pub struct Store {
    path: PathBuf,
    default_waveform: bool,
    /// The data folder is known not to survive a restart.
    lost: bool,
    /// Files of the data folder may have been lost before this start.
    repaired: bool,
    /// The file belongs to a newer version: it is never overwritten.
    read_only: bool,
    state: Mutex<State>,
    /// Held during a write, so that a stop waits for the one in progress.
    writing: Mutex<()>,
    /// Told of each change of the waveform setting, before anything is written.
    waveform_switch: OnceLock<Box<dyn Fn(bool) + Send + Sync>>,
    idle_delay: watch::Sender<IdleDelay>,
    light: Light,
    night_rules: watch::Sender<NightRules>,
    /// Told each time a write is about to wait for `writing`.
    #[cfg(test)]
    entered: OnceLock<mpsc::UnboundedSender<()>>,
}

struct State {
    table: Table,
    unsaved: bool,
    /// The last write failed.
    failed: bool,
}

impl Store {
    /// Reads the file: at start-up only, before the window and the io tasks.
    pub fn open(config: &Config) -> Arc<Self> {
        let path = config.paths.data_dir.join(FILE);
        let loaded = store::load::<Table>(&path);
        if let Some(problem) = loaded.problem {
            tracing::error!("{problem}");
        }
        let mut table = loaded.value;
        // A version that cannot be read may be newer: the file is left alone.
        let read_only = table
            .get("version")
            .is_some_and(|v| v.as_integer().is_none_or(|v| v > FILE_VERSION));
        if read_only {
            tracing::error!(
                "{}: its version is newer than {FILE_VERSION} or not a number; kept as is, \
                 no saved setting used",
                path.display()
            );
            table.clear();
        }
        for (key, known) in [
            (LANGUAGE, language(&table).is_some()),
            (WAVEFORM, waveform(&table).is_some()),
            (NIGHT_THEME, night_theme(&table).is_some()),
            (TURN_OFF_WHEN_IDLE, turn_off_when_idle(&table).is_some()),
            (BATTERY_LEVEL, battery_level(&table).is_some()),
            (TIME_FORMAT, formats::time_format(&table).is_some()),
            (DATE_FORMAT, formats::date_format(&table).is_some()),
            (NETWORK_CHOSEN, network_chosen(&table).is_some()),
            (SERVER, server(&table).is_some()),
        ]
        .into_iter()
        .chain(light::known(&table))
        {
            if let Some(value) = table.get(key).filter(|_| !known) {
                tracing::warn!("{}: {key} = {value} ignored", path.display());
            }
        }
        let marked = |marker: &Option<PathBuf>| marker.as_ref().is_some_and(|m| m.exists());
        let lost = marked(&config.paths.data_unavailable);
        // A stand-in is not the folder that was repaired.
        let repaired = !lost && marked(&config.paths.data_repaired);
        if lost {
            tracing::warn!("settings: the data folder is not kept, changes are lost at restart");
        }
        if repaired {
            tracing::warn!("settings: the data folder was repaired, some settings may be missing");
        }
        let idle_delay = turn_off_when_idle(&table).unwrap_or_default();
        let light = Light::new(config);
        let night_rules = watch::Sender::new(light.rules(&table));
        Arc::new(Self {
            path,
            default_waveform: config.ui.waveform,
            lost,
            repaired,
            read_only,
            state: Mutex::new(State {
                table,
                unsaved: false,
                failed: false,
            }),
            writing: Mutex::new(()),
            waveform_switch: OnceLock::new(),
            idle_delay: watch::Sender::new(idle_delay),
            light,
            night_rules,
            #[cfg(test)]
            entered: OnceLock::new(),
        })
    }

    pub fn language(&self) -> Language {
        language(&lock(&self.state).table).unwrap_or_default()
    }

    pub fn waveform(&self) -> bool {
        waveform(&lock(&self.state).table).unwrap_or(self.default_waveform)
    }

    pub fn night_theme(&self) -> NightTheme {
        night_theme(&lock(&self.state).table).unwrap_or_default()
    }

    fn battery_level(&self) -> BatteryLevel {
        battery_level(&lock(&self.state).table).unwrap_or_default()
    }

    fn time_format(&self) -> TimeFormat {
        formats::time_format(&lock(&self.state).table).unwrap_or_default()
    }

    fn date_format(&self) -> Option<DateFormat> {
        formats::date_format(&lock(&self.state).table)
    }

    /// The delay in use, then each change of it.
    pub fn turn_off_when_idle(&self) -> watch::Receiver<IdleDelay> {
        self.idle_delay.subscribe()
    }

    /// The night and the levels in use, then each change of them.
    pub fn night_rules(&self) -> watch::Receiver<NightRules> {
        self.night_rules.subscribe()
    }

    fn network_chosen(&self) -> bool {
        network_chosen(&lock(&self.state).table).unwrap_or_default()
    }

    /// The server chosen on the screen; `None` searches the network.
    pub fn server(&self) -> Option<ServerAddress> {
        server(&lock(&self.state).table)
    }

    fn set_server(&self, chosen: Option<&ServerAddress>) {
        let mut state = lock(&self.state);
        let kept = state.table.get(SERVER).cloned();
        match chosen {
            Some(ServerAddress { host, port }) => {
                let host = (SERVER_HOST.to_owned(), Value::from(host.as_str()));
                let port = (SERVER_PORT.to_owned(), Value::from(i64::from(*port)));
                let table = Table::from_iter([host, port]);
                state.table.insert(SERVER.into(), Value::Table(table));
            }
            None => {
                state.table.remove(SERVER);
            }
        }
        if state.table.get(SERVER) != kept.as_ref() {
            state.unsaved = !self.read_only;
        }
    }

    /// Calls `switch` with the setting at once, then on the io thread at each change of it. It
    /// must not block.
    pub(crate) fn follow_waveform(&self, switch: impl Fn(bool) + Send + Sync + 'static) {
        let switch = self.waveform_switch.get_or_init(|| Box::new(switch));
        switch(self.waveform());
    }

    fn failed(&self) -> bool {
        lock(&self.state).failed
    }

    /// Why a change would not outlive this run.
    fn not_kept(&self) -> Option<NotKept> {
        if self.read_only {
            Some(NotKept::NewerVersion)
        } else {
            (self.lost || self.failed()).then_some(NotKept::Storage)
        }
    }

    /// Memory only; the caller has it written later.
    pub fn apply(&self, change: SettingChange) {
        let (key, value) = match change {
            SettingChange::Language(l) => (LANGUAGE, Value::from(code(l))),
            SettingChange::Waveform(on) => (WAVEFORM, Value::from(on)),
            SettingChange::NightTheme(t) => (NIGHT_THEME, Value::from(theme_code(t))),
            SettingChange::TurnOffWhenIdle(d) => (TURN_OFF_WHEN_IDLE, idle_code(d)),
            SettingChange::BatteryLevel(l) => (BATTERY_LEVEL, Value::from(level_code(l))),
            SettingChange::TimeFormat(f) => formats::set_time_format(f),
            SettingChange::DateFormat(f) => formats::set_date_format(f),
            SettingChange::NetworkChosen => (NETWORK_CHOSEN, Value::from(true)),
            SettingChange::DayPercent(p) => light::day_percent(p),
            SettingChange::NightPercent(p) => light::night_percent(p),
            SettingChange::FollowRoom(on) => light::follow_room(on),
            SettingChange::NightMode(m) => light::night_mode(m),
            SettingChange::NightFrom(minutes) => light::night_from(minutes),
            SettingChange::NightTo(minutes) => light::night_to(minutes),
        };
        let mut state = lock(&self.state);
        // Flash wear: the value already in place is not a change.
        if state.table.insert(key.into(), value.clone()) != Some(value) {
            state.unsaved = !self.read_only;
        }
        let rules = self.light.rules(&state.table);
        drop(state);
        self.night_rules.send_if_modified(|now| {
            let new = *now != rules;
            *now = rules;
            new
        });
        match change {
            SettingChange::Waveform(on) => {
                if let Some(switch) = self.waveform_switch.get() {
                    switch(on);
                }
            }
            SettingChange::TurnOffWhenIdle(delay) => {
                self.idle_delay.send_replace(delay);
            }
            _ => {}
        }
    }

    /// Writes what is not written yet. Blocks on the disk.
    fn flush(&self) {
        #[cfg(test)]
        if let Some(entered) = self.entered.get() {
            let _ = entered.send(());
        }
        let _writing = lock(&self.writing);
        let mut table = {
            let mut state = lock(&self.state);
            if !std::mem::take(&mut state.unsaved) {
                return;
            }
            state.table.clone()
        };
        table.insert("version".into(), Value::from(FILE_VERSION));
        let written = self.write(&table);
        let mut state = lock(&self.state);
        // One line per series of failures: retries go on as long as the disk refuses.
        if let Err(e) = &written
            && !state.failed
        {
            tracing::error!("{}: settings not saved: {e}", self.path.display());
        }
        state.failed = written.is_err();
        state.unsaved |= state.failed;
    }

    fn write(&self, table: &Table) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        store::save(&self.path, table)
    }

    /// For a clean stop: writes the pending change, waiting `wait` at most.
    fn flush_within(self: &Arc<Self>, wait: Duration) {
        let store = self.clone();
        let (done, ended) = sync_mpsc::channel();
        // A failed spawn drops `done`: it is reported like a write that takes too long.
        let _ = std::thread::Builder::new()
            .name("melosik-save".into())
            .spawn(move || {
                store.flush();
                let _ = done.send(());
            });
        if ended.recv_timeout(wait).is_err() {
            tracing::error!("settings: the last change may be lost, the disk did not answer");
        }
    }
}

/// Called on every clean stop, whatever the state of the io thread.
pub fn before_exit(opened: &Opened) {
    if let Some(store) = opened.get() {
        store.flush_within(EXIT_WAIT);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn code(language: Language) -> &'static str {
    match language {
        Language::English => "en",
        Language::French => "fr",
    }
}

fn language(table: &Table) -> Option<Language> {
    let written = table.get(LANGUAGE)?.as_str()?;
    [Language::English, Language::French]
        .into_iter()
        .find(|l| code(*l) == written)
}

fn waveform(table: &Table) -> Option<bool> {
    table.get(WAVEFORM)?.as_bool()
}

fn theme_code(theme: NightTheme) -> &'static str {
    match theme {
        NightTheme::Amber => "amber",
        NightTheme::White => "white",
        NightTheme::Red => "red",
    }
}

fn night_theme(table: &Table) -> Option<NightTheme> {
    let written = table.get(NIGHT_THEME)?.as_str()?;
    [NightTheme::Amber, NightTheme::White, NightTheme::Red]
        .into_iter()
        .find(|t| theme_code(*t) == written)
}

/// In minutes.
fn idle_code(delay: IdleDelay) -> Value {
    delay
        .minutes()
        .map_or(Value::from(NEVER), |m| Value::from(i64::from(m)))
}

fn turn_off_when_idle(table: &Table) -> Option<IdleDelay> {
    let written = table.get(TURN_OFF_WHEN_IDLE)?;
    IdleDelay::ALL
        .into_iter()
        .find(|d| idle_code(*d) == *written)
}

fn level_code(level: BatteryLevel) -> &'static str {
    match level {
        BatteryLevel::Bar => "bar",
        BatteryLevel::Percent => "percent",
    }
}

fn battery_level(table: &Table) -> Option<BatteryLevel> {
    let written = table.get(BATTERY_LEVEL)?.as_str()?;
    [BatteryLevel::Bar, BatteryLevel::Percent]
        .into_iter()
        .find(|l| level_code(*l) == written)
}

fn network_chosen(table: &Table) -> Option<bool> {
    table.get(NETWORK_CHOSEN)?.as_bool()
}

/// Checked like an address typed on the screen: the file can be edited by hand.
fn server(table: &Table) -> Option<ServerAddress> {
    let written = table.get(SERVER)?.as_table()?;
    let host = written.get(SERVER_HOST)?.as_str()?;
    let port = written.get(SERVER_PORT)?.as_integer()?;
    address::parse(&format!("{host}:{port}")).ok()
}

/// What the page shows and other tasks know.
pub struct Known {
    target: watch::Receiver<ServerTarget>,
    /// The server comes from the config or an option: it is not a choice to keep.
    server_locked: bool,
    http_port: u16,
    joined: watch::Receiver<Option<Ipv4Addr>>,
    battery: watch::Receiver<Option<BatteryView>>,
    /// The platform offers the choice, but nothing says yet that the radio has a battery.
    battery_awaited: bool,
    battery_offered: bool,
    player: watch::Receiver<String>,
    /// The disk refuses the player name, kept apart from the settings.
    name_lost: watch::Receiver<bool>,
    player_locked: bool,
    knob: bool,
}

impl Known {
    /// `player_locked`: the name was given on the command line, the screen cannot change it.
    pub fn new(
        config: &Config,
        target: watch::Receiver<ServerTarget>,
        joined: watch::Receiver<Option<Ipv4Addr>>,
        battery: watch::Receiver<Option<BatteryView>>,
        player: watch::Receiver<String>,
        name_lost: watch::Receiver<bool>,
        player_locked: bool,
    ) -> Self {
        Self {
            target,
            server_locked: config.server.host.is_some(),
            http_port: config.server.http_port,
            joined,
            battery,
            battery_awaited: config.battery.as_ref().is_some_and(|b| b.in_settings),
            battery_offered: false,
            player,
            name_lost,
            player_locked,
            knob: config.inputs.knob.is_some(),
        }
    }

    /// Hands the server in use to the store; true when it was not the one kept.
    fn keep_server(&mut self, store: &Store) -> bool {
        let chosen = self.target.borrow_and_update().address.clone();
        let new = !self.server_locked && chosen != store.server();
        if new {
            store.set_server(chosen.as_ref());
        }
        new
    }

    fn view(&mut self, store: &Store) -> SettingsView {
        let joined = *self.joined.borrow_and_update();
        let target = self.target.borrow().clone();
        let port = http_port(&target, self.http_port);
        let night = *store.night_rules.borrow();
        SettingsView {
            language: store.language(),
            waveform: store.waveform(),
            night_theme: store.night_theme(),
            turn_off_when_idle: *store.idle_delay.borrow(),
            battery_level: if self.battery_awaited || self.battery_offered {
                store.battery_level()
            } else {
                BatteryLevel::default()
            },
            battery_offered: self.battery_offered,
            time_format: store.time_format(),
            date_format: store.date_format(),
            network_chosen: store.network_chosen(),
            light: store.light.light_view(&night),
            night: store.light.night_view(&night),
            knob: self.knob,
            player_locked: self.player_locked,
            player_name: self.player.borrow_and_update().clone(),
            server: target.address.or_else(|| {
                joined.map(|ip| ServerAddress {
                    host: ip.to_string(),
                    port,
                })
            }),
            server_locked: self.server_locked,
            not_kept: store.not_kept().or_else(|| {
                self.name_lost
                    .borrow_and_update()
                    .then_some(NotKept::Storage)
            }),
            repaired: store.repaired,
        }
    }
}

/// Applies the changes of the screen, posts the view at once and after each of them, and has
/// them written. Ends when the screen is gone, once everything is written.
pub async fn run(
    store: Arc<Store>,
    changes: mpsc::Receiver<SettingChange>,
    known: Known,
    post: impl Fn(UiUpdate),
) {
    let (changed, to_save) = watch::channel(());
    let (health, health_changed) = watch::channel(());
    tokio::join!(
        apply_each(&store, changes, known, post, changed, health_changed),
        save_when_quiet(&store, to_save, health),
    );
}

/// Ends when the gauge has said something; never without a gauge.
async fn known_battery(battery: &mut watch::Receiver<Option<BatteryView>>) {
    if battery.wait_for(Option::is_some).await.is_err() {
        std::future::pending::<()>().await;
    }
}

async fn apply_each(
    store: &Store,
    mut changes: mpsc::Receiver<SettingChange>,
    mut known: Known,
    post: impl Fn(UiUpdate),
    changed: watch::Sender<()>,
    mut health: watch::Receiver<()>,
) {
    loop {
        post(UiUpdate::Settings(known.view(store)));
        tokio::select! {
            change = changes.recv() => {
                let Some(change) = change else {
                    if known.keep_server(store) {
                        changed.send_replace(());
                    }
                    return;
                };
                store.apply(change);
                changed.send_replace(());
            }
            Ok(()) = known.target.changed() => {
                if known.keep_server(store) {
                    changed.send_replace(());
                }
            }
            Ok(()) = known.joined.changed() => {}
            Ok(()) = known.player.changed() => {}
            Ok(()) = known.name_lost.changed() => {}
            () = known_battery(&mut known.battery), if known.battery_awaited => {
                known.battery_awaited = false;
                known.battery_offered = true;
            }
            Ok(()) = health.changed() => {}
        }
    }
}

/// Apart from the changes, which must not wait for a disk that hangs. `health` is told when
/// writes start or stop failing.
async fn save_when_quiet(
    store: &Arc<Store>,
    mut changed: watch::Receiver<()>,
    health: watch::Sender<()>,
) {
    let mut failed = false;
    loop {
        let woken = if failed {
            timeout(RETRY_DELAY, changed.changed()).await.ok()
        } else {
            Some(changed.changed().await)
        };
        match woken {
            Some(Err(_)) => return,
            // Each change starts the delay again; the end of the changes cuts it short.
            Some(Ok(())) => while let Ok(Ok(())) = timeout(SAVE_DELAY, changed.changed()).await {},
            None => {}
        }
        let writer = store.clone();
        let _ = tokio::task::spawn_blocking(move || writer.flush()).await;
        if store.failed() != failed {
            failed = !failed;
            health.send_replace(());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;

    use melosik_core::{BatteryState, NightMode};
    use tempfile::TempDir;
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::*;
    use crate::tests::{config, logged};

    const FRENCH: SettingChange = SettingChange::Language(Language::French);

    fn settings(dir: &Path, more: &str) -> Config {
        config(&format!(
            "version = 1\n{more}\n[paths]\ndata_dir = {dir:?}\ncache_dir = {dir:?}\n\
             data_unavailable = {:?}\ndata_repaired = {:?}\n",
            dir.join("marker"),
            dir.join("repaired")
        ))
    }

    fn open(dir: &Path) -> Arc<Store> {
        Store::open(&settings(dir, ""))
    }

    fn file(dir: &Path) -> String {
        fs::read_to_string(dir.join(FILE)).unwrap_or_default()
    }

    /// The task over `store`, with what it posts.
    struct Task {
        changes: Option<mpsc::Sender<SettingChange>>,
        target: watch::Sender<ServerTarget>,
        joined: watch::Sender<Option<Ipv4Addr>>,
        player: watch::Sender<String>,
        name_lost: watch::Sender<bool>,
        battery: watch::Sender<Option<BatteryView>>,
        posts: UnboundedReceiver<SettingsView>,
        task: tokio::task::JoinHandle<()>,
    }

    fn start(store: &Arc<Store>, config: &Config) -> Task {
        start_named(store, config, false)
    }

    fn start_named(store: &Arc<Store>, config: &Config, locked: bool) -> Task {
        let (changes, changes_rx) = mpsc::channel(CHANGE_QUEUE);
        let (target, target_rx) = watch::channel(crate::server::first_target(config, store));
        let (joined, joined_rx) = watch::channel(None);
        let (player, player_rx) = watch::channel("Kitchen".to_owned());
        let (name_lost, lost_rx) = watch::channel(false);
        let (battery, battery_rx) = watch::channel(None);
        let (post, posts) = mpsc::unbounded_channel();
        let known = Known::new(
            config, target_rx, joined_rx, battery_rx, player_rx, lost_rx, locked,
        );
        let task = tokio::spawn(run(store.clone(), changes_rx, known, move |u| {
            if let UiUpdate::Settings(view) = u {
                let _ = post.send(view);
            }
        }));
        Task {
            changes: Some(changes),
            target,
            joined,
            player,
            name_lost,
            battery,
            posts,
            task,
        }
    }

    fn battery_at(percent: u8) -> Option<BatteryView> {
        Some(BatteryView {
            state: BatteryState::OnBattery,
            percent: Some(percent),
            low: false,
        })
    }

    impl Task {
        async fn change(&mut self, change: SettingChange) -> SettingsView {
            self.changes.as_ref().unwrap().send(change).await.unwrap();
            self.posts.recv().await.unwrap()
        }
    }

    #[test]
    fn without_a_file_the_defaults_and_the_config_apply() {
        let dir = TempDir::new().unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert_eq!(store.language(), Language::English);
        assert!(store.waveform());
        assert_eq!(store.not_kept(), None);
        assert!(log.is_empty(), "{log}");
        let off = Store::open(&settings(dir.path(), "[ui]\nwaveform = false"));
        assert!(!off.waveform());
        off.flush();
        assert!(!dir.path().join(FILE).exists(), "nothing was changed");
    }

    #[test]
    fn a_change_survives_a_restart_and_the_rest_follows_the_config() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir.path().join("made"));
        store.apply(FRENCH);
        store.flush();
        let text = file(&dir.path().join("made"));
        assert_eq!(text, "language = \"fr\"\nversion = 1\n");
        let off = settings(&dir.path().join("made"), "[ui]\nwaveform = false");
        let store = Store::open(&off);
        assert_eq!(store.language(), Language::French);
        assert!(!store.waveform(), "never changed: the config decides");
        store.apply(SettingChange::Waveform(true));
        store.flush();
        assert!(Store::open(&off).waveform(), "changed: the file decides");
    }

    #[test]
    fn each_night_theme_is_read_back_and_amber_is_the_first() {
        let dir = TempDir::new().unwrap();
        assert_eq!(open(dir.path()).night_theme(), NightTheme::Amber);
        for (theme, written) in [
            (NightTheme::Red, "red"),
            (NightTheme::White, "white"),
            (NightTheme::Amber, "amber"),
        ] {
            let store = open(dir.path());
            store.apply(SettingChange::NightTheme(theme));
            store.flush();
            let text = file(dir.path());
            assert_eq!(text, format!("night_theme = \"{written}\"\nversion = 1\n"));
            assert_eq!(open(dir.path()).night_theme(), theme);
        }
    }

    #[test]
    fn each_idle_delay_is_read_back_and_five_minutes_is_the_first() {
        let dir = TempDir::new().unwrap();
        let read = || *open(dir.path()).turn_off_when_idle().borrow();
        assert_eq!(read(), IdleDelay::FiveMinutes, "no file");
        for delay in IdleDelay::ALL {
            let store = open(dir.path());
            let followed = store.turn_off_when_idle();
            store.apply(SettingChange::TurnOffWhenIdle(delay));
            assert_eq!(*followed.borrow(), delay, "at once");
            store.flush();
            let written = delay
                .minutes()
                .map_or("\"never\"".into(), |m| m.to_string());
            let text = format!("turn_off_when_idle = {written}\nversion = 1\n");
            assert_eq!(file(dir.path()), text);
            assert_eq!(read(), delay);
        }
    }

    #[test]
    fn each_battery_level_is_read_back_and_the_bar_is_the_first() {
        let dir = TempDir::new().unwrap();
        assert_eq!(open(dir.path()).battery_level(), BatteryLevel::Bar);
        for (level, written) in [
            (BatteryLevel::Percent, "percent"),
            (BatteryLevel::Bar, "bar"),
        ] {
            let store = open(dir.path());
            store.apply(SettingChange::BatteryLevel(level));
            store.flush();
            let text = file(dir.path());
            assert_eq!(
                text,
                format!("battery_level = \"{written}\"\nversion = 1\n")
            );
            assert_eq!(open(dir.path()).battery_level(), level);
        }
    }

    #[test]
    fn an_unknown_battery_level_is_the_bar_and_told_once() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join(FILE), "battery_level = 60\nversion = 1\n").unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert_eq!(store.battery_level(), BatteryLevel::Bar);
        assert_eq!(log.matches("battery_level = 60 ignored").count(), 1);
    }

    #[test]
    fn each_format_is_read_back_and_none_is_chosen_at_first() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        assert_eq!(store.time_format(), TimeFormat::H24);
        assert_eq!(store.date_format(), None);
        for (format, written) in [(TimeFormat::H12, "12h"), (TimeFormat::H24, "24h")] {
            store.apply(SettingChange::TimeFormat(format));
            store.flush();
            let text = format!("time_format = \"{written}\"\nversion = 1\n");
            assert_eq!(file(dir.path()), text);
            assert_eq!(open(dir.path()).time_format(), format);
        }
        for (format, written) in [
            (DateFormat::LongMonthFirst, "long-month-first"),
            (DateFormat::LongDayFirst, "long-day-first"),
            (DateFormat::DayMonthYear, "day-month-year"),
            (DateFormat::Iso, "iso"),
        ] {
            store.apply(SettingChange::DateFormat(format));
            store.flush();
            let text = format!("date_format = \"{written}\"\ntime_format = \"24h\"\nversion = 1\n");
            assert_eq!(file(dir.path()), text);
            assert_eq!(open(dir.path()).date_format(), Some(format));
        }
    }

    #[test]
    fn an_unknown_format_is_no_choice_and_told_once() {
        let dir = TempDir::new().unwrap();
        let text = "date_format = \"us\"\ntime_format = 12\nversion = 1\n";
        fs::write(dir.path().join(FILE), text).unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert_eq!(store.time_format(), TimeFormat::H24);
        assert_eq!(store.date_format(), None);
        assert_eq!(log.matches("time_format = 12 ignored").count(), 1);
        assert_eq!(log.matches("date_format = \"us\" ignored").count(), 1);
        store.apply(FRENCH);
        store.flush();
        assert_eq!(
            file(dir.path()),
            "date_format = \"us\"\nlanguage = \"fr\"\ntime_format = 12\nversion = 1\n"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_format_reaches_the_screen_at_once_and_after_a_restart() {
        let dir = TempDir::new().unwrap();
        let config = settings(dir.path(), "");
        let mut task = start(&open(dir.path()), &config);
        let first = task.posts.recv().await.unwrap();
        assert_eq!(first.time_format, TimeFormat::H24);
        assert_eq!(first.date_format, None);
        let h12 = SettingChange::TimeFormat(TimeFormat::H12);
        assert_eq!(task.change(h12).await.time_format, TimeFormat::H12);
        let iso = SettingChange::DateFormat(DateFormat::Iso);
        assert_eq!(task.change(iso).await.date_format, Some(DateFormat::Iso));
        task.changes = None;
        task.task.await.unwrap();
        let mut task = start(&open(dir.path()), &config);
        let again = task.posts.recv().await.unwrap();
        assert_eq!(again.time_format, TimeFormat::H12);
        assert_eq!(again.date_format, Some(DateFormat::Iso));
    }

    #[tokio::test(start_paused = true)]
    async fn the_battery_level_is_offered_with_a_battery_the_platform_does_not_hide() {
        let gauge = "[battery]\nhwmon_name = \"ina219\"\nempty_mv = 9000\nfull_mv = 12600\n";
        for (more, offered) in [
            (String::new(), false),
            (gauge.to_owned(), true),
            (format!("{gauge}in_settings = false\n"), false),
        ] {
            let dir = TempDir::new().unwrap();
            let config = settings(dir.path(), &more);
            let mut task = start(&Store::open(&config), &config);
            let first = task.posts.recv().await.unwrap();
            assert!(!first.battery_offered, "{more}: no gauge has answered yet");
            assert_eq!(first.battery_level, BatteryLevel::Bar);
            task.battery.send_replace(battery_at(60));
            if offered {
                assert!(task.posts.recv().await.unwrap().battery_offered);
            }
            let changed = task
                .change(SettingChange::BatteryLevel(BatteryLevel::Percent))
                .await;
            let shown = if offered {
                BatteryLevel::Percent
            } else {
                BatteryLevel::Bar
            };
            assert_eq!(changed.battery_level, shown, "{more}");
            assert_eq!(changed.battery_offered, offered, "{more}");
            task.battery.send_replace(battery_at(50));
            tokio::time::sleep(Duration::from_secs(1)).await;
            let more_posts = task.posts.try_recv().is_ok();
            assert!(!more_posts, "{more}: a percent is no news for the settings");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_battery_level_kept_is_told_before_the_gauge_answers() {
        let dir = TempDir::new().unwrap();
        let gauge = "[battery]\nhwmon_name = \"ina219\"\nempty_mv = 9000\nfull_mv = 12600\n";
        let config = settings(dir.path(), gauge);
        let store = Store::open(&config);
        store.apply(SettingChange::BatteryLevel(BatteryLevel::Percent));
        let mut task = start(&store, &config);
        let first = task.posts.recv().await.unwrap();
        assert!(!first.battery_offered);
        assert_eq!(first.battery_level, BatteryLevel::Percent);
        task.battery.send_replace(battery_at(60));
        let found = task.posts.recv().await.unwrap();
        assert!(found.battery_offered);
        assert_eq!(found.battery_level, BatteryLevel::Percent);
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_gauge_task_the_battery_level_is_never_offered() {
        let dir = TempDir::new().unwrap();
        let gauge = "[battery]\nhwmon_name = \"ina219\"\nempty_mv = 9000\nfull_mv = 12600\n";
        let config = settings(dir.path(), gauge);
        let mut task = start(&Store::open(&config), &config);
        assert!(!task.posts.recv().await.unwrap().battery_offered);
        // Replacing the sender closes the channel the settings listen to.
        task.battery = watch::channel(None).0;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(task.posts.try_recv().is_err());
        let changed = task
            .change(SettingChange::BatteryLevel(BatteryLevel::Percent))
            .await;
        assert!(!changed.battery_offered);
    }

    #[test]
    fn an_unknown_idle_delay_is_five_minutes_and_told_once() {
        let dir = TempDir::new().unwrap();
        for written in ["7", "0", "-5", "\"5\"", "\"Never\"", "false"] {
            let text = format!("turn_off_when_idle = {written}\nversion = 1\n");
            fs::write(dir.path().join(FILE), text).unwrap();
            let (delay, log) = logged(|| {
                let store = open(dir.path());
                let known = store.turn_off_when_idle();
                store.apply(SettingChange::Waveform(false));
                *known.borrow()
            });
            assert_eq!(delay, IdleDelay::FiveMinutes, "{written}");
            let told = log.matches("turn_off_when_idle").count();
            assert_eq!(told, 1, "{written}: {log}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_view_carries_the_idle_delay() {
        let dir = TempDir::new().unwrap();
        let mut task = start(&open(dir.path()), &settings(dir.path(), ""));
        let first = task.posts.recv().await.unwrap();
        assert_eq!(first.turn_off_when_idle, IdleDelay::FiveMinutes);
        let changed = task
            .change(SettingChange::TurnOffWhenIdle(IdleDelay::Never))
            .await;
        assert_eq!(changed.turn_off_when_idle, IdleDelay::Never);
    }

    #[tokio::test(start_paused = true)]
    async fn the_view_carries_the_light_and_the_night() {
        let dir = TempDir::new().unwrap();
        let config = settings(dir.path(), "[backlight]\npath = \"/b\"");
        let mut task = start(&Store::open(&config), &config);
        let first = task.posts.recv().await.unwrap();
        assert_eq!(first.light.unwrap().day.percent, 100);
        assert_eq!(first.night.mode, NightMode::Hours);
        let changed = task.change(SettingChange::DayPercent(1)).await;
        assert_eq!(changed.light.unwrap().day.percent, 5);
        let changed = task
            .change(SettingChange::NightMode(NightMode::Always))
            .await;
        assert_eq!(changed.night.mode, NightMode::Always);
    }

    #[tokio::test(start_paused = true)]
    async fn a_network_chosen_once_is_told_and_kept_across_a_restart() {
        let dir = TempDir::new().unwrap();
        let config = settings(dir.path(), "");
        let mut task = start(&open(dir.path()), &config);
        assert!(!task.posts.recv().await.unwrap().network_chosen);
        assert!(
            task.change(SettingChange::NetworkChosen)
                .await
                .network_chosen
        );
        task.changes = None;
        task.task.await.unwrap();
        assert_eq!(file(dir.path()), "network_chosen = true\nversion = 1\n");
        let mut task = start(&open(dir.path()), &config);
        assert!(task.posts.recv().await.unwrap().network_chosen);
    }

    fn address(host: &str, port: u16) -> ServerAddress {
        ServerAddress {
            host: host.into(),
            port,
        }
    }

    fn chosen(host: &str, port: u16) -> ServerTarget {
        ServerTarget {
            address: Some(address(host, port)),
            answered: Some(Ipv4Addr::LOCALHOST),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_chosen_server_is_kept_across_a_restart_and_the_automatic_search_too() {
        let dir = TempDir::new().unwrap();
        let config = settings(dir.path(), "");
        let store = open(dir.path());
        let mut task = start(&store, &config);
        assert_eq!(task.posts.recv().await.unwrap().server, None);
        task.target.send_replace(chosen("nas.lan", 9001));
        let view = task.posts.recv().await.unwrap();
        assert_eq!(view.server, Some(address("nas.lan", 9001)));
        assert!(!view.server_locked);
        task.changes = None;
        task.task.await.unwrap();
        let text = file(dir.path());
        assert!(
            text.contains("[server]\nhost = \"nas.lan\"\nhttp_port = 9001\n"),
            "{text}"
        );

        let store = open(dir.path());
        assert_eq!(store.server(), Some(address("nas.lan", 9001)));
        let mut task = start(&store, &config);
        // The screen is gone at once: the choice before it still counts.
        task.target.send_replace(ServerTarget::default());
        task.changes = None;
        task.task.await.unwrap();
        assert_eq!(open(dir.path()).server(), None);
        assert!(!file(dir.path()).contains("server"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_server_of_the_config_is_shown_locked_and_never_replaces_the_choice() {
        let dir = TempDir::new().unwrap();
        open(dir.path()).set_server(None);
        let store = open(dir.path());
        store.set_server(Some(&address("10.0.0.2", 9000)));
        store.flush();
        let config = settings(dir.path(), "[server]\nhost = \"lms.lan\"\nhttp_port = 9002");
        let store = Store::open(&config);
        let mut task = start(&store, &config);
        let view = task.posts.recv().await.unwrap();
        assert_eq!(view.server, Some(address("lms.lan", 9002)));
        assert!(view.server_locked);
        task.changes = None;
        task.task.await.unwrap();
        assert_eq!(open(dir.path()).server(), Some(address("10.0.0.2", 9000)));
    }

    #[test]
    fn a_server_written_by_hand_is_checked() {
        for (written, ignored) in [
            ("server = \"10.0.0.2\"", true),
            ("[server]\nhost = \"10.0.0\"\nhttp_port = 9000", true),
            ("[server]\nhost = \"10.0.0.2:1\"\nhttp_port = 9000", true),
            ("[server]\nhost = \"10.0.0.2\"\nhttp_port = 0", true),
            ("[server]\nhost = \"10.0.0.2\"\nhttp_port = 70000", true),
            ("[server]\nhost = \"10.0.0.2\"\nhttp_port = 9000", false),
        ] {
            let dir = TempDir::new().unwrap();
            fs::write(dir.path().join(FILE), written).unwrap();
            let (store, log) = logged(|| open(dir.path()));
            assert_eq!(store.server().is_none(), ignored, "{written}");
            assert_eq!(log.contains("ignored"), ignored, "{log}");
        }
    }

    #[test]
    fn the_server_already_kept_is_not_written_again() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        store.set_server(None);
        assert!(!lock(&store.state).unsaved);
        store.set_server(Some(&address("10.0.0.2", 9000)));
        store.flush();
        store.set_server(Some(&address("10.0.0.2", 9000)));
        assert!(!lock(&store.state).unsaved);
    }

    #[test]
    fn the_waveform_switch_follows_the_value_that_counts_before_any_write() {
        let dir = TempDir::new().unwrap();
        let store = Store::open(&settings(dir.path(), "[ui]\nwaveform = false"));
        // A disk that does not answer.
        let _writing = lock(&store.writing);
        let (switched, switches) = sync_mpsc::channel();
        let follower = store.clone();
        store.follow_waveform(move |on| {
            // Called without the lock of the settings.
            assert_eq!(follower.waveform(), on);
            switched.send(on).unwrap();
        });
        store.apply(FRENCH);
        store.apply(SettingChange::Waveform(true));
        store.apply(SettingChange::Waveform(false));
        let got: Vec<bool> = switches.try_iter().collect();
        assert_eq!(got, [false, true, false]);
        assert!(!dir.path().join(FILE).exists());
    }

    #[test]
    fn a_key_of_a_newer_version_is_kept() {
        let dir = TempDir::new().unwrap();
        let text = "version = 1\nlanguage = \"fr\"\nnight = \"amber\"\n";
        fs::write(dir.path().join(FILE), text).unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert!(log.is_empty(), "{log}");
        store.apply(SettingChange::Language(Language::English));
        store.flush();
        assert_eq!(
            file(dir.path()),
            "language = \"en\"\nnight = \"amber\"\nversion = 1\n"
        );
    }

    #[test]
    fn a_value_that_cannot_be_used_counts_as_never_changed() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join(FILE),
            "version = 1\nlanguage = \"xx\"\nwaveform = 3\nnight_theme = \"blue\"\n",
        )
        .unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert_eq!(store.language(), Language::English);
        assert!(store.waveform());
        assert_eq!(store.night_theme(), NightTheme::Amber);
        assert!(log.contains("night_theme = \"blue\" ignored"), "{log}");
        assert!(log.contains("language = \"xx\" ignored"), "{log}");
        assert!(log.contains("waveform = 3 ignored"), "{log}");
    }

    #[test]
    fn a_damaged_file_goes_aside() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join(FILE), "language = \"f").unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert_eq!(store.language(), Language::English);
        assert!(log.contains("ERROR"), "{log}");
        assert!(!dir.path().join(FILE).exists());
        assert!(dir.path().join("settings.toml.bad").exists());
        store.apply(FRENCH);
        store.flush();
        assert_eq!(open(dir.path()).language(), Language::French);
    }

    #[test]
    fn the_file_of_a_newer_version_is_never_overwritten() {
        let dir = TempDir::new().unwrap();
        let text = "version = 2\nlanguage = \"fr\"\n";
        fs::write(dir.path().join(FILE), text).unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert_eq!(store.language(), Language::English);
        assert_eq!(store.not_kept(), Some(NotKept::NewerVersion));
        assert!(log.contains("newer than 1"), "{log}");
        store.apply(FRENCH);
        assert_eq!(store.language(), Language::French, "for this run");
        store.flush();
        assert_eq!(file(dir.path()), text);
    }

    #[test]
    fn a_version_that_is_not_a_number_is_never_overwritten() {
        for version in ["\"2\"", "1.5", "true"] {
            let dir = TempDir::new().unwrap();
            let text = format!("version = {version}\nlanguage = \"fr\"\n");
            fs::write(dir.path().join(FILE), &text).unwrap();
            let store = open(dir.path());
            assert_eq!(store.language(), Language::English, "{version}");
            assert_eq!(store.not_kept(), Some(NotKept::NewerVersion));
            store.apply(FRENCH);
            store.flush();
            assert_eq!(file(dir.path()), text);
        }
    }

    #[test]
    fn the_value_in_place_is_not_written_again() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        // The default, but absent from the file: the choice is kept.
        store.apply(SettingChange::Language(Language::English));
        store.flush();
        assert!(file(dir.path()).contains("en"));
        fs::remove_file(dir.path().join(FILE)).unwrap();
        store.apply(SettingChange::Language(Language::English));
        store.flush();
        assert!(!dir.path().join(FILE).exists());
    }

    #[test]
    fn the_marker_of_a_lost_partition_is_seen() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("marker"), "").unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert_eq!(store.not_kept(), Some(NotKept::Storage));
        assert!(log.contains("lost at restart"), "{log}");
        store.apply(FRENCH);
        store.flush();
        assert!(file(dir.path()).contains("fr"), "kept while the app runs");
    }

    #[test]
    fn a_series_of_write_errors_is_logged_once() {
        let dir = TempDir::new().unwrap();
        let data = dir.path().join("data");
        fs::write(&data, "not a folder").unwrap();
        let store = open(&data);
        store.apply(FRENCH);
        let ((), log) = logged(|| {
            store.flush();
            store.flush();
        });
        assert_eq!(log.matches("settings not saved").count(), 1, "{log}");
        assert!(log.contains("ERROR"), "{log}");
        assert_eq!(store.not_kept(), Some(NotKept::Storage));
        assert_eq!(store.language(), Language::French);
        fs::remove_file(&data).unwrap();
        store.flush();
        assert!(file(&data).contains("fr"));
        assert_eq!(store.not_kept(), None);
        fs::remove_dir_all(&data).unwrap();
        fs::write(&data, "not a folder").unwrap();
        store.apply(SettingChange::Waveform(false));
        let ((), log) = logged(|| store.flush());
        assert!(log.contains("settings not saved"), "{log}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_write_is_retried_alone_and_shown_meanwhile() {
        let dir = TempDir::new().unwrap();
        let data = dir.path().join("data");
        fs::write(&data, "not a folder").unwrap();
        let store = open(&data);
        let mut task = start(&store, &settings(&data, ""));
        task.posts.recv().await.unwrap();
        assert_eq!(task.change(FRENCH).await.not_kept, None);
        let view = task.posts.recv().await.unwrap();
        assert_eq!(view.not_kept, Some(NotKept::Storage));
        fs::remove_file(&data).unwrap();
        let failed_at = tokio::time::Instant::now();
        let view = timeout(RETRY_DELAY * 2, task.posts.recv()).await;
        assert_eq!(view.expect("no retry").unwrap().not_kept, None);
        assert!(failed_at.elapsed() >= RETRY_DELAY);
        assert!(file(&data).contains("fr"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_repaired_folder_is_told_until_the_restart_and_keeps_the_changes() {
        let dir = TempDir::new().unwrap();
        let marker = dir.path().join("repaired");
        fs::write(&marker, "repaired").unwrap();
        let (store, log) = logged(|| open(dir.path()));
        assert_eq!(log.matches("was repaired").count(), 1, "{log}");
        fs::remove_file(&marker).unwrap();
        let mut task = start(&store, &settings(dir.path(), ""));
        let view = task.posts.recv().await.unwrap();
        assert_eq!((view.repaired, view.not_kept), (true, None));
        let view = task.change(FRENCH).await;
        assert_eq!((view.repaired, view.not_kept), (true, None));
        store.flush();
        assert!(file(dir.path()).contains("fr"));

        let store = open(dir.path());
        let mut task = start(&store, &settings(dir.path(), ""));
        assert!(!task.posts.recv().await.unwrap().repaired);
        assert_eq!(store.language(), Language::French);
    }

    #[tokio::test]
    async fn a_repaired_folder_that_is_not_kept_is_told_as_not_kept() {
        let dir = TempDir::new().unwrap();
        for name in ["marker", "repaired"] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        let (store, log) = logged(|| open(dir.path()));
        assert!(log.contains("not kept"), "{log}");
        assert!(!log.contains("was repaired"), "{log}");
        let mut task = start(&store, &settings(dir.path(), ""));
        let view = task.posts.recv().await.unwrap();
        assert_eq!(
            (view.repaired, view.not_kept),
            (false, Some(NotKept::Storage))
        );
    }

    #[tokio::test]
    async fn a_name_the_disk_refuses_is_shown_until_written() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        let mut task = start(&store, &settings(dir.path(), ""));
        assert_eq!(task.posts.recv().await.unwrap().not_kept, None);
        task.name_lost.send_replace(true);
        let view = task.posts.recv().await.unwrap();
        assert_eq!(view.not_kept, Some(NotKept::Storage));
        task.name_lost.send_replace(false);
        assert_eq!(task.posts.recv().await.unwrap().not_kept, None);
    }

    #[test]
    fn a_clean_stop_writes_the_pending_change() {
        let dir = TempDir::new().unwrap();
        let opened = Opened::new();
        before_exit(&opened);
        let store = opened.get_or_init(|| open(dir.path())).clone();
        store.apply(FRENCH);
        assert_eq!(file(dir.path()), "");
        before_exit(&opened);
        assert!(file(dir.path()).contains("fr"));
    }

    #[test]
    fn a_clean_stop_does_not_wait_for_a_hung_disk() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        store.apply(FRENCH);
        let hung = lock(&store.writing);
        let ((), log) = logged(|| store.flush_within(Duration::from_millis(1)));
        assert!(log.contains("may be lost"), "{log}");
        drop(hung);
    }

    #[tokio::test(start_paused = true)]
    async fn ten_changes_in_a_row_write_once_after_the_last() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        let mut task = start(&store, &settings(dir.path(), ""));
        assert!(task.posts.recv().await.unwrap().waveform);
        for i in 0..10 {
            let on = i % 2 == 1;
            let view = task.change(SettingChange::Waveform(on)).await;
            assert_eq!(view.waveform, on);
            tokio::time::sleep(Duration::from_millis(190)).await;
            assert_eq!(file(dir.path()), "", "nothing is written during a burst");
        }
        tokio::time::sleep(Duration::from_millis(1800)).await;
        assert_eq!(
            file(dir.path()),
            "",
            "2 s after the last change, not before"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(file(dir.path()), "version = 1\nwaveform = true\n");
        // A second write would bring the file back.
        fs::remove_file(dir.path().join(FILE)).unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert_eq!(file(dir.path()), "");
    }

    #[tokio::test(start_paused = true)]
    async fn the_end_of_the_changes_writes_the_last_one_and_ends_the_task() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        let mut task = start(&store, &settings(dir.path(), ""));
        task.posts.recv().await.unwrap();
        assert_eq!(task.change(FRENCH).await.language, Language::French);
        task.changes = None;
        task.task.await.unwrap();
        assert!(file(dir.path()).contains("fr"));
    }

    #[tokio::test(start_paused = true)]
    async fn the_server_joined_and_the_player_name_are_followed() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        let mut task = start(&store, &settings(dir.path(), "[server]\nhttp_port = 9001"));
        let view = task.posts.recv().await.unwrap();
        assert_eq!((view.server, view.player_name.as_str()), (None, "Kitchen"));
        task.joined
            .send_replace(Some(Ipv4Addr::new(192, 168, 1, 20)));
        let server = task.posts.recv().await.unwrap().server.unwrap();
        assert_eq!((server.host.as_str(), server.port), ("192.168.1.20", 9001));
        task.player.send_replace("Bedroom".into());
        assert_eq!(task.posts.recv().await.unwrap().player_name, "Bedroom");
    }

    #[tokio::test(start_paused = true)]
    async fn a_name_given_on_the_command_line_is_shown_locked() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        for locked in [false, true] {
            let mut task = start_named(&store, &settings(dir.path(), ""), locked);
            assert_eq!(task.posts.recv().await.unwrap().player_locked, locked);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_knob_is_told_when_the_config_has_one() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        let knob = "[display]\nbackend = \"winit\"\n[inputs.knob]\nsource = \"keyboard\"\nkeys = [\"Up\", \"Down\"]";
        for (config, told) in [("", false), (knob, true)] {
            let mut task = start(&store, &settings(dir.path(), config));
            assert_eq!(task.posts.recv().await.unwrap().knob, told);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_configured_server_is_shown_before_it_is_joined() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        let config = settings(dir.path(), "[server]\nhost = \"lms.local\"");
        let mut task = start(&store, &config);
        let server = task.posts.recv().await.unwrap().server.unwrap();
        assert_eq!((server.host.as_str(), server.port), ("lms.local", 9000));
    }

    #[tokio::test(start_paused = true)]
    async fn a_hung_write_does_not_hold_the_next_changes() {
        let dir = TempDir::new().unwrap();
        let store = open(dir.path());
        let mut task = start(&store, &settings(dir.path(), ""));
        task.posts.recv().await.unwrap();
        let (entered_tx, mut entered) = mpsc::unbounded_channel();
        store.entered.set(entered_tx).unwrap();
        let (release, hung) = sync_mpsc::channel::<()>();
        let (held, is_held) = sync_mpsc::channel();
        let holder = {
            let store = store.clone();
            std::thread::spawn(move || {
                let _writing = lock(&store.writing);
                held.send(()).unwrap();
                // Bounded so that changes waiting for the disk fail the test, not hang it.
                let _ = hung.recv_timeout(Duration::from_secs(10));
            })
        };
        is_held.recv().unwrap();
        task.change(FRENCH).await;
        entered.recv().await.unwrap();
        assert!(!task.change(SettingChange::Waveform(false)).await.waveform);
        assert_eq!(file(dir.path()), "");
        release.send(()).unwrap();
        holder.join().unwrap();
        task.changes = None;
        task.task.await.unwrap();
        let text = file(dir.path());
        assert!(
            text.contains("fr") && text.contains("waveform = false"),
            "{text}"
        );
    }
}
