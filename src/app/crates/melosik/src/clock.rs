//! The time settings of the device, read and changed through the command the config names
//! (docs/software/config.md): the app knows neither the files nor the services behind it.

use std::collections::VecDeque;
use std::future::Future;
use std::path::Path;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::{self, TimeZone, TimeZoneDatabase};
use melosik_alarm::{AlarmInput, stepped};
use melosik_core::{ClockChange, ClockCommand, ClockSettings, ClockStep};
use melosik_linux::system::RealtimeCpu;
use tokio::sync::{Notify, mpsc, watch};
use tokio::time::{Instant, sleep, timeout};

use crate::{READ_TIMEOUT, process};

pub const COMMAND_QUEUE: usize = 16;
/// The command says it ends within 5 s, its wait for another call included.
const RUN_LIMIT: Duration = Duration::from_secs(8);
const REFRESH: Duration = Duration::from_secs(5);
/// Once the reading failed twice: a command that hangs would otherwise run most of the time.
const SLOW_REFRESH: Duration = Duration::from_secs(60);
/// A network time that has not come within this after its switch has no network: it is then waited
/// for at the slow pace.
const SYNC_SOON: Duration = Duration::from_secs(300);
/// The first reading of a start may come before the device is ready.
const START_TRIES: u32 = 4;
const START_RETRY: Duration = Duration::from_secs(10);
const STATUS: &str = "status";
pub(crate) const POSIX_ZONES: &str = "/usr/share/zoneinfo/posix";

pub struct Links {
    /// Where the zone the device names goes, `None` when the zone files do not know it.
    pub named: watch::Sender<Option<TimeZone>>,
    pub zone: watch::Receiver<TimeZone>,
    pub alarm: mpsc::Sender<AlarmInput>,
    /// Told at each page that opens.
    pub watched: Arc<Notify>,
}

/// `None` without a command: this device has no such settings, and no process is ever started.
pub fn service<P>(
    command: Option<&[String]>,
    realtime_cpu: RealtimeCpu,
    links: Links,
    post: P,
) -> Option<(
    mpsc::Sender<ClockCommand>,
    impl Future<Output = ()> + Send + use<P>,
)>
where
    P: Fn(Option<ClockSettings>) + Send + 'static,
{
    let Some((program, fixed)) = command.and_then(<[String]>::split_first) else {
        post(None);
        return None;
    };
    let (program, fixed) = (program.clone(), fixed.to_vec());
    let (sender, commands) = mpsc::channel(COMMAND_QUEUE);
    let call = move |added: Vec<String>| {
        let program = program.clone();
        // A service that a change starts may keep the output open: only a reading waits for it.
        let reads = added == [STATUS];
        let args = [fixed.clone(), added].concat();
        async move {
            match process::run(&program, &args, RUN_LIMIT, realtime_cpu).await {
                Ok(done) if reads => done.stdout().await.map_err(|f| f.why),
                Ok(_) => Ok(String::new()),
                Err(failure) => Err(failure.why),
            }
        }
    };
    Some((sender, run(call, commands, links, Timestamp::now, post)))
}

/// A screen that died on a page of these settings would leave the command run for nobody.
/// Waits for a place, so not on the io thread.
pub fn no_screen(commands: Option<mpsc::Sender<ClockCommand>>) {
    if let Some(commands) = commands {
        // Refused only by a service that has ended.
        let _ = commands.blocking_send(ClockCommand::Watch(false));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Status {
    zone: String,
    network_time: bool,
    synced: bool,
}

impl Status {
    fn parse(text: &str) -> Result<Self, String> {
        let value = |key: &str| {
            text.lines()
                .filter_map(|line| line.trim().split_once('='))
                .find_map(|(k, v)| (k == key).then_some(v))
                .ok_or_else(|| format!("no {key} in its status"))
        };
        let either = |key: &str, yes: &str, no: &str| match value(key)? {
            v if v == yes => Ok(true),
            v if v == no => Ok(false),
            v => Err(format!("{key} is neither {yes} nor {no}: {v:?}")),
        };
        let zone = value("zone")?;
        if zone.is_empty() {
            return Err("empty zone in its status".into());
        }
        Ok(Self {
            zone: zone.into(),
            network_time: either("network_time", "on", "off")?,
            synced: either("synced", "yes", "no")?,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Job {
    Zone(String),
    NetworkTime(bool),
    Steps(Vec<ClockStep>),
}

/// What waits for its turn. Of two zones or two switches the last one asked wins, at the place
/// where it was asked: a step after the switch must not run before it.
#[derive(Debug, Default)]
struct Jobs(VecDeque<Job>);

impl Jobs {
    fn zone(&mut self, name: String) {
        self.0.retain(|j| !matches!(j, Job::Zone(_)));
        self.0.push_back(Job::Zone(name));
    }

    fn network_time(&mut self, on: bool) {
        self.0.retain(|j| !matches!(j, Job::NetworkTime(_)));
        self.0.push_back(Job::NetworkTime(on));
    }

    fn step(&mut self, step: ClockStep) {
        if let Some(Job::Steps(steps)) = self.0.back_mut() {
            steps.push(step);
        } else {
            self.0.push_back(Job::Steps(vec![step]));
        }
    }
}

struct Service<C, N, P> {
    call: C,
    commands: mpsc::Receiver<ClockCommand>,
    links: Links,
    clock: N,
    post: P,
    jobs: Jobs,
    watched: bool,
    /// The settings are to be read again now.
    asked: bool,
    status: Option<Status>,
    /// When a person turned network time on here, kept only while its first time is waited for:
    /// that one counts as set by hand.
    network_asked: Option<Instant>,
    failed: Option<ClockChange>,
    /// `failed` was taken by the device, and only the reading after it failed.
    unread: bool,
    changes: u32,
    posted: Option<ClockSettings>,
    /// The last name read, with what the zone files give for it.
    named: Option<(String, Option<TimeZone>)>,
    /// The reading fails, which is logged once.
    silent: bool,
    /// Readings that failed since the last good one or the last change.
    failures: u32,
}

/// Runs the command, one call at a time, until the last sender of `commands` is gone.
async fn run<C, R, N, P>(
    call: C,
    commands: mpsc::Receiver<ClockCommand>,
    links: Links,
    clock: N,
    post: P,
) where
    C: Fn(Vec<String>) -> R,
    R: Future<Output = Result<String, String>>,
    N: Fn() -> Timestamp,
    P: Fn(Option<ClockSettings>),
{
    let mut service = Service {
        call,
        commands,
        links,
        clock,
        post,
        jobs: Jobs::default(),
        watched: false,
        asked: false,
        status: None,
        network_asked: None,
        failed: None,
        unread: false,
        changes: 0,
        posted: None,
        named: None,
        silent: false,
        failures: 0,
    };
    if service.start().await {
        service.serve().await;
    } else {
        tracing::error!("clock command: no answer, no time settings until the next start");
        (service.post)(None);
    }
}

impl<C, R, N, P> Service<C, N, P>
where
    C: Fn(Vec<String>) -> R,
    R: Future<Output = Result<String, String>>,
    N: Fn() -> Timestamp,
    P: Fn(Option<ClockSettings>),
{
    async fn start(&mut self) -> bool {
        for attempt in 0..START_TRIES {
            if attempt > 0 {
                sleep(START_RETRY).await;
            }
            if self.read().await {
                self.show();
                return true;
            }
        }
        false
    }

    async fn serve(&mut self) {
        loop {
            while let Ok(command) = self.commands.try_recv() {
                self.take(command);
            }
            if let Some(job) = self.jobs.0.pop_front() {
                self.change(job).await;
                continue;
            }
            if std::mem::take(&mut self.asked) {
                self.read().await;
                self.show();
                continue;
            }
            let late = self.network_asked.is_some_and(|t| t.elapsed() > SYNC_SOON);
            let refresh = if self.failures > 1 || (late && !self.watched) {
                SLOW_REFRESH
            } else {
                REFRESH
            };
            let reads = self.watched || self.network_asked.is_some();
            tokio::select! {
                command = self.commands.recv() => match command {
                    Some(command) => self.take(command),
                    None => return,
                },
                () = sleep(refresh), if reads => self.asked = true,
            }
        }
    }

    fn take(&mut self, command: ClockCommand) {
        match command {
            ClockCommand::Watch(on) => {
                self.watched = on;
                self.asked = on;
                if on {
                    self.links.watched.notify_one();
                }
                // What failed on the page left is no news on the one that opens.
                if on && self.failed.take().is_some() {
                    self.show();
                }
                if !on {
                    // One sent late would move a time nobody looks at any more.
                    self.jobs.0.retain(|job| !matches!(job, Job::Steps(_)));
                }
            }
            ClockCommand::Zone(name) => {
                self.forget_failure();
                self.jobs.zone(name);
            }
            ClockCommand::NetworkTime(on) => {
                self.forget_failure();
                self.jobs.network_time(on);
            }
            ClockCommand::Step(step) => {
                self.forget_failure();
                self.jobs.step(step);
            }
        }
    }

    /// So that the same failure a second time is seen as new. Only one already told: the failure
    /// of a change still being read back has yet to be.
    fn forget_failure(&mut self) {
        if self.posted.as_ref().is_some_and(|p| p.failed.is_some()) {
            self.failed = None;
            self.show();
        }
    }

    /// Commands keep being taken while the call runs: a slow one must not refuse the next taps.
    async fn call(&mut self, args: Vec<String>) -> Result<String, String> {
        let mut running = pin!((self.call)(args));
        loop {
            tokio::select! {
                ended = &mut running => return ended,
                Some(command) = self.commands.recv() => self.take(command),
            }
        }
    }

    async fn change(&mut self, job: Job) {
        let (args, change) = match job {
            Job::Zone(name) => (vec!["zone".into(), name.clone()], ClockChange::Zone(name)),
            Job::NetworkTime(on) => {
                let switch = if on { "on" } else { "off" };
                let args = vec!["network".into(), switch.into()];
                (args, ClockChange::NetworkTime(on))
            }
            Job::Steps(steps) => {
                let to = stepped(&(self.clock)().to_zoned(self.zone()), &steps);
                let to = nearest_second(to).to_string();
                (vec!["set".into(), to], ClockChange::Time)
            }
        };
        let done = self.call(args).await;
        // A change asked during the reading below must not drop this one's failure untold.
        self.posted = None;
        if let Err(why) = &done {
            tracing::warn!(?change, why, "clock command: change not taken");
        }
        if change != ClockChange::Time {
            self.changes = self.changes.wrapping_add(1);
        }
        if change == ClockChange::Time {
            // Even after a failure: a command that ran out of time may have set the clock.
            self.clock_set(true).await;
        }
        if change == ClockChange::NetworkTime(true) {
            // Even after a failure, for the same reason: the reading tells whether it is on.
            self.network_asked = Some(Instant::now());
        }
        self.failed = done.is_err().then(|| change.clone());
        self.unread = false;
        self.failures = 0;
        if !self.read().await {
            self.failed = Some(change);
            self.unread = done.is_ok();
        }
        // Told even when nothing differs: the clock itself may have moved, and the screen shows it.
        self.posted = None;
        self.show();
    }

    fn zone(&self) -> TimeZone {
        let named = self.named.as_ref().and_then(|(_, zone)| zone.clone());
        named.unwrap_or_else(|| self.links.zone.borrow().clone())
    }

    async fn clock_set(&mut self, by_hand: bool) {
        let set = AlarmInput::ClockSet { by_hand };
        // Refused only by an alarm that has ended.
        let _ = self.links.alarm.send(set).await;
    }

    async fn read(&mut self) -> bool {
        let read = self.call(vec![STATUS.into()]).await;
        let status = match read.and_then(|text| Status::parse(&text)) {
            Ok(status) => status,
            Err(why) => {
                self.failures = self.failures.saturating_add(1);
                if !std::mem::replace(&mut self.silent, true) {
                    tracing::warn!(why, "clock command: settings not read");
                }
                return false;
            }
        };
        self.silent = false;
        self.failures = 0;
        self.name_zone(&status.zone).await;
        if std::mem::take(&mut self.unread) {
            self.failed = None;
        }
        // A command given up on may have done its work all the same.
        self.failed.take_if(|change| match change {
            ClockChange::Zone(name) => *name == status.zone,
            ClockChange::NetworkTime(on) => *on == status.network_time,
            ClockChange::Time => false,
        });
        if !status.network_time {
            self.network_asked = None;
        }
        let synced = status.synced;
        let before = self.status.replace(status);
        if synced {
            let by_hand = self.network_asked.take().is_some();
            if by_hand || before.is_some_and(|b| !b.synced) {
                self.clock_set(by_hand).await;
            }
        }
        true
    }

    async fn name_zone(&mut self, name: &str) {
        if self.named.as_ref().is_some_and(|(n, _)| n == name) {
            return;
        }
        let wanted = name.to_owned();
        let read = tokio::task::spawn_blocking(move || {
            find_zone(&wanted, tz::db(), Path::new(POSIX_ZONES))
        });
        // A read that hangs tells nothing about the name: asked again at the next reading.
        if let Ok(Ok(zone)) = timeout(READ_TIMEOUT, read).await {
            if let Err(error) = &zone {
                tracing::warn!(name, %error, "time zone of the device unknown: the system's is used");
            }
            let zone = zone.ok();
            self.links.named.send_replace(zone.clone());
            self.named = Some((name.to_owned(), zone));
        }
    }

    fn show(&mut self) {
        let settings = self.status.clone().map(|status| ClockSettings {
            zone: status.zone,
            network_time: status.network_time,
            synced: status.synced,
            failed: self.failed.clone(),
            changes: self.changes,
        });
        if settings != self.posted {
            (self.post)(settings.clone());
            self.posted = settings;
        }
    }
}

/// Buildroot keeps the zone files under `posix/` and links the folders above to them, and jiff
/// does not list the names behind a linked folder.
fn find_zone(name: &str, system: &TimeZoneDatabase, posix: &Path) -> Result<TimeZone, jiff::Error> {
    system.get(name).or_else(|unknown| {
        TimeZoneDatabase::from_dir(posix)
            .and_then(|posix| posix.get(name))
            .map_err(|_| unknown)
    })
}

/// The command takes whole seconds: cut, every step would lose half of one.
fn nearest_second(at: Timestamp) -> i64 {
    (at.as_millisecond() + 500).div_euclid(1000)
}

#[cfg(test)]
pub(crate) mod tests;
