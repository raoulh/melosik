use std::future::pending;
use std::io;
use std::net::IpAddr;
use std::time::Duration;

use melosik_core::{
    CurrentWifi, ForgetError, ForgetFailed, Join, JoinError, JoinState, NetworkCommand, Password,
    Security, Ssid, Watch, Wifi, WifiNetwork,
};
use tokio::select;
use tokio::time::{Instant, sleep_until};
use tracing::{info, warn};

use super::protocol::{
    Event, Known, MAX_ACCESS_POINTS, added, is_ok, parse_known, parse_scan, parse_status, rows,
    scan_results, set_password, set_ssid, storable,
};
use super::{Daemon, Link};

/// Between two readings of the state: events tell most changes, but not all.
const POLL: Duration = Duration::from_secs(5);
/// While a join runs or an address is awaited.
const FAST_POLL: Duration = Duration::from_secs(2);
/// Between two attempts to reach the service.
const RETRY: Duration = Duration::from_secs(2);
/// From the end of a search to the next one, while a screen shows the list.
const SEARCH_AGAIN: Duration = Duration::from_secs(15);
const SEARCH_TIME: Duration = Duration::from_secs(10);
/// A wrong password is told in a few seconds; joining a far access point takes longer.
const JOIN_TIME: Duration = Duration::from_secs(30);
/// Searches of the service that did not see the network. The first may have started before
/// the join.
const NOT_FOUND_LIMIT: u32 = 3;
/// How long the network of before is put back for when the service does not answer. Past that
/// it is most likely gone, and starts again from its file.
const UNDO_TIME: Duration = Duration::from_secs(60);
/// The address belongs to the interface: after a change of network, it stays the one of before
/// for as long as the DHCP client takes to follow.
const OLD_ADDRESS_TIME: Duration = Duration::from_secs(10);
/// Networks read from the config of the service.
const MAX_KNOWN: usize = 512;

/// A network of the service's config. Its number alone is not enough: the service gives it
/// again once it is free.
type Entry = (u32, Option<Ssid>);

fn entry(known: &Known) -> Entry {
    (known.id, known.ssid.clone())
}

fn is(known: &Known, entry: &Entry) -> bool {
    known.id == entry.0 && known.ssid == entry.1
}

/// Whether this is what the join works on. It has no name yet if giving it one has failed.
fn is_target(known: &Known, undo: &Undo) -> bool {
    is(known, &undo.target) || undo.added && known.id == undo.target.0 && known.ssid.is_none()
}

/// What a join has changed, to put it back.
#[derive(Clone)]
struct Undo {
    target: Entry,
    /// Added for this join rather than already known.
    added: bool,
    /// Added while the service had other entries of that name, which go once it is joined.
    replaces: bool,
    was_disabled: bool,
    previous: Option<Entry>,
    /// Joining one network disables all the others.
    enabled: Vec<Entry>,
}

/// What a join may have left in the service without anybody to put it back.
#[derive(Clone)]
enum Leftover {
    /// The app has just started, and may have stopped in the middle of a join.
    Unknown,
    /// Given up before the service answered.
    Undo(Undo),
}

struct Attempt {
    undo: Undo,
    deadline: Instant,
    not_found: u32,
    /// The access point was tried. The service then puts the network aside for a while, during
    /// which it tells it "not found".
    in_range: bool,
}

impl Attempt {
    fn new(undo: Undo) -> Self {
        Self {
            undo,
            deadline: Instant::now() + JOIN_TIME,
            not_found: 0,
            in_range: false,
        }
    }
}

/// What to handle next.
pub enum Wake {
    Event(io::Result<Event>),
    Due,
}

/// The state of the Wi-Fi as the screens show it, kept current only while one asks for it.
pub struct Client<D: Daemon> {
    daemon: D,
    link: Option<D::Link>,
    watch: Watch,
    view: Wifi,
    found: Vec<WifiNetwork>,
    known: Vec<Known>,
    attempt: Option<Attempt>,
    undo: Option<(Undo, Instant)>,
    leftover: Option<Leftover>,
    /// Networks a join has left and the service refused to drop, and whether to remove them
    /// rather than disable them. The file must not get them.
    unwanted: Vec<(Entry, bool)>,
    /// The service may hold a change that its file does not.
    unsaved: bool,
    /// The last network in use, to go back to when the link is down as a join starts.
    last: Option<Entry>,
    /// The last address read on `last`.
    address: Option<IpAddr>,
    /// The address of the network before `last`, and until when it is not believed.
    old_address: Option<(Option<IpAddr>, Instant)>,
    /// Events may have been missed since the address was last read: nothing listened to the
    /// service for a while.
    unwatched: bool,
    /// The next reading of the state, or attempt to reach the service.
    poll_at: Instant,
    search_at: Option<Instant>,
    search_end: Option<Instant>,
    away: bool,
}

impl<D: Daemon> Client<D> {
    pub fn new(daemon: D) -> Self {
        Self {
            daemon,
            link: None,
            watch: Watch::Nothing,
            view: Wifi::default(),
            found: Vec::new(),
            known: Vec::new(),
            attempt: None,
            undo: None,
            leftover: Some(Leftover::Unknown),
            unwanted: Vec::new(),
            // One may date from before the app started.
            unsaved: true,
            last: None,
            address: None,
            old_address: None,
            unwatched: false,
            poll_at: Instant::now(),
            search_at: None,
            search_end: None,
            away: false,
        }
    }

    pub fn view(&self) -> &Wifi {
        &self.view
    }

    /// Drops a join the app stopped in the middle of, without waiting for a screen to ask.
    pub async fn start(&mut self) {
        let result = self.connect().await;
        self.settle(result);
    }

    /// Waits for something to handle, forever if no screen asks. Can be dropped at any time;
    /// `handle` cannot.
    pub async fn wait(&mut self) -> Wake {
        if !self.active() {
            return pending().await;
        }
        let due = self.next_due();
        let Some(link) = &mut self.link else {
            sleep_until(due).await;
            return Wake::Due;
        };
        select! {
            event = link.event() => Wake::Event(event),
            () = sleep_until(due) => Wake::Due,
        }
    }

    pub async fn handle(&mut self, wake: Wake) {
        let result = match wake {
            Wake::Event(Ok(event)) => self.event(event).await,
            Wake::Event(Err(error)) => Err(error),
            Wake::Due => self.due().await,
        };
        self.settle(result);
    }

    pub async fn command(&mut self, command: NetworkCommand) {
        let result = match command {
            NetworkCommand::Watch(watch) => {
                self.set_watch(watch);
                Ok(())
            }
            NetworkCommand::Search => {
                if self.watch == Watch::Networks && self.search_end.is_none() {
                    self.search_at = Some(Instant::now());
                }
                Ok(())
            }
            NetworkCommand::Join { ssid, password } => {
                // A second one would take the first for the network to go back to.
                if self.attempt.is_none() {
                    self.join(ssid, password).await;
                }
                Ok(())
            }
            NetworkCommand::Cancel => {
                self.view.join = None;
                self.view.forget_failed = None;
                self.take_back().await
            }
            NetworkCommand::Forget(ssid) => self.forget(ssid).await,
        };
        self.settle(result);
    }

    fn active(&self) -> bool {
        self.watch != Watch::Nothing || self.attempt.is_some() || self.undo.is_some()
    }

    fn next_due(&self) -> Instant {
        let mut due = self.poll_at;
        if let Some(attempt) = &self.attempt {
            due = due.min(attempt.deadline);
        }
        if self.link.is_some() {
            if let Some(end) = self.search_end {
                due = due.min(end);
            } else if let (Some(at), None) = (self.search_at, &self.attempt) {
                due = due.min(at);
            }
        }
        due
    }

    fn set_watch(&mut self, watch: Watch) {
        if self.watch == watch {
            return;
        }
        let now = Instant::now();
        if self.watch == Watch::Nothing {
            self.poll_at = now;
        }
        self.search_at = (watch == Watch::Networks).then_some(now);
        if watch != Watch::Networks {
            self.search_end = None;
            self.view.searching = false;
            self.view.networks = None;
            self.found = Vec::new();
            self.show();
        }
        if watch == Watch::Nothing {
            self.view.forget_failed = None;
            if self.attempt.is_none() {
                self.view.join = None;
            }
        }
        self.watch = watch;
    }

    /// After each step: an error ends the conversation, and one nobody needs is closed.
    fn settle(&mut self, result: io::Result<()>) {
        if let Err(error) = result {
            if !self.away {
                self.away = true;
                warn!(%error, "the Wi-Fi service does not answer");
            }
            self.link = None;
            self.view.ready = false;
            self.view.current = None;
            self.view.searching = false;
            self.search_end = None;
            self.poll_at = Instant::now() + RETRY;
        }
        if !self.active() {
            self.link = None;
            self.known = Vec::new();
        }
    }

    async fn connect(&mut self) -> io::Result<()> {
        if self.link.is_some() {
            return Ok(());
        }
        self.link = Some(self.daemon.connect().await?);
        self.unwatched = true;
        self.view.ready = true;
        if std::mem::take(&mut self.away) {
            info!("the Wi-Fi service answers");
        }
        let now = Instant::now();
        self.poll_at = now;
        if self.watch == Watch::Networks {
            self.search_at = Some(now);
        }
        self.put_back().await?;
        // A service that has restarted knows nothing of the join.
        if let Some(attempt) = &self.attempt {
            let undo = attempt.undo.clone();
            if !self.list().await?.iter().any(|k| is_target(k, &undo)) {
                self.attempt = None;
                self.end_join(JoinState::Failed(JoinError::NoAnswer));
            }
        }
        if self.attempt.is_none() {
            self.drop_leftover().await?;
        }
        Ok(())
    }

    /// A join disables all the other networks, but writes the file last: it still holds the
    /// state of before. Reading it cuts the link, so it is done once, and only for what a join
    /// can have left.
    async fn drop_leftover(&mut self) -> io::Result<()> {
        let Some(leftover) = self.leftover.clone() else {
            return Ok(());
        };
        let left = |known: &Known| match &leftover {
            Leftover::Unknown => !known.enabled,
            Leftover::Undo(undo) if is_target(known, undo) => {
                undo.added || undo.was_disabled && known.enabled
            }
            Leftover::Undo(undo) => !known.enabled && undo.enabled.iter().any(|e| is(known, e)),
        };
        let known = self.list().await?;
        if known.iter().any(left) {
            info!("Wi-Fi networks are disabled, reading the saved ones again");
            if self.accepted("RECONFIGURE").await? {
                self.unsaved = false;
                self.unwanted.clear();
            } else {
                let kept = match &leftover {
                    Leftover::Unknown => false,
                    Leftover::Undo(undo) => self.undo_target(undo, &known).await?,
                };
                let disabled = known.iter().filter(|k| !k.enabled);
                for known in disabled.filter(|k| match &leftover {
                    Leftover::Unknown => k.ssid.is_some(),
                    Leftover::Undo(undo) => {
                        kept && is(k, &undo.target) || undo.enabled.iter().any(|e| is(k, e))
                    }
                }) {
                    let command = format!("ENABLE_NETWORK {}", known.id);
                    self.accepted(&command).await?;
                }
            }
        }
        self.leftover = None;
        Ok(())
    }

    /// Removes or disables again the target of a join, as it was before. Whether it is kept
    /// instead: once the entry it replaces is gone, nothing else is left of that network.
    async fn undo_target(&mut self, undo: &Undo, known: &[Known]) -> io::Result<bool> {
        let Some(target) = known.iter().find(|k| is_target(k, undo)) else {
            return Ok(false);
        };
        let named = target.ssid.is_some();
        let mut others = known.iter().filter(|k| k.id != target.id);
        if undo.replaces && named && !others.any(|k| k.ssid == target.ssid) {
            self.unsaved = true;
            return Ok(true);
        }
        if !undo.added && !(undo.was_disabled && target.enabled) {
            return Ok(false);
        }
        let unwanted = (entry(target), undo.added);
        // `save` looks for those without a name by itself.
        if !self.drop_network(&unwanted).await? && named && !self.unwanted.contains(&unwanted) {
            self.unwanted.push(unwanted);
        }
        Ok(false)
    }

    async fn drop_network(&mut self, (entry, added): &(Entry, bool)) -> io::Result<bool> {
        let verb = if *added {
            "REMOVE_NETWORK"
        } else {
            "DISABLE_NETWORK"
        };
        self.accepted(&format!("{verb} {}", entry.0)).await
    }

    /// Tries again to drop what a join has left; whether nothing is left. The network in use
    /// stays: a save must not cut the link.
    async fn drop_unwanted(&mut self) -> io::Result<bool> {
        while let Some(unwanted) = self.unwanted.last().cloned() {
            let (entry, added) = &unwanted;
            let known = self.list().await?;
            let left = known.iter().find(|k| is(k, entry));
            if let Some(left) = left.filter(|k| *added || k.enabled)
                && (left.current || !self.drop_network(&unwanted).await?)
            {
                return Ok(false);
            }
            self.unwanted.pop();
        }
        Ok(true)
    }

    /// The user has joined this network: it is to be saved, even if a cut join had left it.
    fn want(&mut self, network: &Entry) {
        let before = self.unwanted.len();
        self.unwanted.retain(|(entry, _)| entry != network);
        self.unsaved |= self.unwanted.len() != before;
    }

    async fn ask(&mut self, command: &[u8]) -> io::Result<Vec<u8>> {
        match &mut self.link {
            Some(link) => link.request(command).await,
            None => Err(io::ErrorKind::NotConnected.into()),
        }
    }

    /// Only the verb is logged: what follows may be the name of a network.
    async fn accepted(&mut self, command: &str) -> io::Result<bool> {
        let accepted = is_ok(&self.ask(command.as_bytes()).await?);
        if !accepted {
            let verb = command.split(' ').next();
            warn!(verb, "the Wi-Fi service refuses a command");
        }
        Ok(accepted)
    }

    /// Whether the file now holds the state of the service. The disabled entries of `known`
    /// without a name go first: a join cut before it gave the name leaves one, and the file
    /// must not get it. `unsaved` stays set if one does not go, or if one of `unwanted` is left.
    async fn save(&mut self, known: Vec<&Known>) -> io::Result<bool> {
        self.unsaved = true;
        if !self.drop_unwanted().await? {
            return Ok(false);
        }
        for entry in known {
            if entry.ssid.is_none() && !entry.enabled {
                let command = format!("REMOVE_NETWORK {}", entry.id);
                if !self.accepted(&command).await? {
                    return Ok(false);
                }
            }
        }
        self.unsaved = !self.accepted("SAVE_CONFIG").await?;
        Ok(!self.unsaved)
    }

    async fn list(&mut self) -> io::Result<Vec<Known>> {
        let mut known = Vec::new();
        let mut after = None;
        loop {
            let command = match after {
                Some(id) => format!("LIST_NETWORKS LAST_ID={id}"),
                None => "LIST_NETWORKS".to_owned(),
            };
            let page = parse_known(&self.ask(command.as_bytes()).await?);
            known.extend(page.networks);
            if page.after <= after || known.len() >= MAX_KNOWN {
                return Ok(known);
            }
            after = page.after;
        }
    }

    async fn event(&mut self, event: Event) -> io::Result<()> {
        let joining = self.attempt.as_ref().map(|a| a.undo.target.0);
        match event {
            Event::Connected { id } if joining == Some(id) => self.joined().await,
            Event::WrongPassword { id } if joining == Some(id) => {
                self.failed(JoinError::WrongPassword).await
            }
            Event::Held { id } => {
                if let Some(attempt) = self.attempt.as_mut().filter(|a| a.undo.target.0 == id) {
                    attempt.in_range = true;
                }
                Ok(())
            }
            Event::NetworkNotFound => {
                let Some(attempt) = &mut self.attempt else {
                    return Ok(());
                };
                attempt.not_found += 1;
                if attempt.not_found < NOT_FOUND_LIMIT || self.in_range().await? {
                    return Ok(());
                }
                self.failed(JoinError::NotFound).await
            }
            Event::Connected { .. } | Event::Disconnected => {
                self.poll_at = Instant::now();
                Ok(())
            }
            Event::ScanDone | Event::ScanFailed if self.watch == Watch::Networks => {
                self.end_search().await
            }
            Event::ScanDone | Event::ScanFailed | Event::WrongPassword { .. } => Ok(()),
            Event::Terminating => Err(io::ErrorKind::ConnectionAborted.into()),
        }
    }

    async fn due(&mut self) -> io::Result<()> {
        let now = Instant::now();
        if let Some((undo, _)) = self.undo.take_if(|(_, until)| *until <= now) {
            self.leftover = Some(Leftover::Undo(undo));
        }
        let late = self.attempt.as_ref().filter(|a| a.deadline <= now);
        if let Some(not_found) = late.map(|a| a.not_found) {
            let in_range = match self.in_range().await {
                Ok(in_range) => in_range,
                Err(error) => {
                    self.settle(Err(error));
                    true
                }
            };
            let error = if not_found > 0 && !in_range {
                JoinError::NotFound
            } else {
                JoinError::NoAnswer
            };
            self.failed(error).await?;
        }
        if self.link.is_none() {
            if self.poll_at > now || !self.active() {
                return Ok(());
            }
            self.connect().await?;
        }
        if self.search_end.is_some_and(|end| end <= now) {
            self.end_search().await?;
        }
        if self.search_at.is_some_and(|at| at <= now) && self.attempt.is_none() {
            self.search().await?;
        }
        if self.poll_at <= now {
            self.poll().await?;
        }
        Ok(())
    }

    /// Whether the network being joined was tried, even if the event that tells it was lost.
    async fn in_range(&mut self) -> io::Result<bool> {
        let Some(undo) = self.attempt.as_ref().map(|a| a.undo.clone()) else {
            return Ok(false);
        };
        let held = self.link.is_some()
            && self
                .list()
                .await?
                .iter()
                .any(|k| k.held && is_target(k, &undo));
        Ok(self.attempt.as_mut().is_some_and(|a| {
            a.in_range |= held;
            a.in_range
        }))
    }

    fn now_on(&mut self, network: Entry) {
        if self.last.as_ref().is_some_and(|last| last.1 != network.1) {
            let until = Instant::now() + OLD_ADDRESS_TIME;
            self.old_address = Some((self.address.take(), until));
        }
        self.last = Some(network);
    }

    /// The address of the interface, once it is the one of the network in use.
    fn own_address(&mut self, address: Option<IpAddr>) -> Option<IpAddr> {
        let now = Instant::now();
        self.old_address.take_if(|(_, until)| *until <= now);
        // Unwatched, the service may have gone to another network and come back, and the
        // interface still have the address of that one: a changed address waits too.
        let changed = address.is_some() && self.address.is_some_and(|a| Some(a) != address);
        if std::mem::take(&mut self.unwatched) && self.old_address.is_none() && changed {
            self.old_address = Some((address, now + OLD_ADDRESS_TIME));
            self.address = address;
        }
        // When the network left had no address read, the first one read may still be its own.
        self.old_address
            .take_if(|(old, _)| address.is_some_and(|new| *old.get_or_insert(new) != new));
        if self.old_address.is_some() {
            return None;
        }
        self.address = address;
        address
    }

    async fn poll(&mut self) -> io::Result<()> {
        let mut status = parse_status(&self.ask(b"STATUS").await?);
        self.known = self.list().await?;
        if let Some((id, ssid)) = &status.connected {
            self.now_on((*id, Some(ssid.clone())));
            status.address = self.own_address(status.address);
        }
        self.view.current = status.connected.as_ref().map(|(_, ssid)| CurrentWifi {
            ssid: ssid.clone(),
            level: None,
            address: status.address,
            mac: status.mac,
        });
        self.show();
        let settled = status.connected.is_none() || status.address.is_some();
        let period = if self.attempt.is_none() && settled {
            POLL
        } else {
            FAST_POLL
        };
        self.poll_at = Instant::now() + period;
        // The event may have been lost.
        let target = self.attempt.as_ref().map(|a| &a.undo.target);
        if target.is_some_and(|t| status.is_on(t)) {
            self.joined().await?;
        }
        Ok(())
    }

    /// Puts together the last search, the networks already joined and the one in use.
    fn show(&mut self) {
        // One being tried is not known yet.
        let trying = self.attempt.as_ref().filter(|a| a.undo.added);
        let trying = trying.map(|a| &a.undo.target);
        for row in &mut self.found {
            row.known = self
                .known
                .iter()
                .any(|k| k.ssid.as_ref() == Some(&row.ssid) && trying.is_none_or(|t| !is(k, t)));
        }
        if let Some(current) = &mut self.view.current {
            let row = self.found.iter().find(|row| row.ssid == current.ssid);
            current.level = row.map(|row| row.level);
        }
        if self.view.networks.is_some() {
            self.view.networks = Some(self.found.clone());
        }
    }

    async fn search(&mut self) -> io::Result<()> {
        self.search_at = None;
        // A plain search ends with the choice of the best known network: it would leave the
        // one in use for a stronger one. But one made for its results only takes the place of
        // the search the service makes to connect, and it would then stay without a network.
        let status = parse_status(&self.ask(b"STATUS").await?);
        let command = match status.connected {
            Some(_) => "SCAN TYPE=ONLY",
            None => "SCAN",
        };
        // Refused when one already runs, whose end is told too.
        self.ask(command.as_bytes()).await?;
        self.view.searching = true;
        self.search_end = Some(Instant::now() + SEARCH_TIME);
        Ok(())
    }

    async fn end_search(&mut self) -> io::Result<()> {
        let mut found = Vec::new();
        let mut from = 0;
        loop {
            let page = parse_scan(&self.ask(scan_results(from).as_bytes()).await?);
            let room = MAX_ACCESS_POINTS - found.len();
            found.extend(page.found.into_iter().take(room));
            match page.next {
                Some(next) if next > from && found.len() < MAX_ACCESS_POINTS => from = next,
                _ => break,
            }
        }
        self.found = rows(found);
        self.view.networks = Some(Vec::new());
        self.view.searching = false;
        self.search_end = None;
        self.search_at = Some(Instant::now() + SEARCH_AGAIN);
        self.show();
        Ok(())
    }

    async fn join(&mut self, ssid: Ssid, password: Option<Password>) {
        self.view.join = Some(Join {
            ssid: ssid.clone(),
            state: JoinState::Connecting,
        });
        self.view.forget_failed = None;
        if !storable(&ssid, password.as_ref()) {
            info!("the Wi-Fi service could not save this network name or password");
            self.end_join(JoinState::Failed(JoinError::Refused));
            return;
        }
        let result = match self.try_join(ssid, password).await {
            Ok(None) => Ok(()),
            Ok(Some(JoinState::Failed(error))) => self.failed(error).await,
            Ok(Some(state)) => {
                self.end_join(state);
                Ok(())
            }
            Err(error) => {
                self.settle(Err(error));
                self.failed(JoinError::Unavailable).await
            }
        };
        self.settle(result);
    }

    /// Starts a join; the state it already ended with, if any.
    async fn try_join(
        &mut self,
        ssid: Ssid,
        password: Option<Password>,
    ) -> io::Result<Option<JoinState>> {
        const REFUSED: Option<JoinState> = Some(JoinState::Failed(JoinError::Refused));
        self.connect().await?;
        let known = self.list().await?;
        let status = parse_status(&self.ask(b"STATUS").await?);
        let current = known.iter().find(|k| k.current);
        let last = || {
            let last = self.last.as_ref()?;
            // A service that has restarted numbers its networks again.
            let same_name = known.iter().filter(|k| k.ssid == last.1);
            same_name.min_by_key(|k| (!k.enabled, k.id != last.0))
        };
        let previous = current.or_else(last).map(entry);
        let enabled = known.iter().filter(|k| k.enabled).map(entry).collect();

        let same_name = || known.iter().filter(|k| k.ssid.as_ref() == Some(&ssid));
        let target = same_name()
            .find(|k| k.current)
            .or_else(|| same_name().find(|k| k.enabled))
            .or_else(|| same_name().next())
            .filter(|_| password.is_none());
        let id = if let Some(target) = target {
            if status.is_on(&entry(target)) {
                self.want(&entry(target));
                let saved = !self.unsaved || self.save(known.iter().collect()).await?;
                return Ok(Some(JoinState::Joined { saved }));
            }
            self.attempt = Some(Attempt::new(Undo {
                target: entry(target),
                added: false,
                replaces: false,
                was_disabled: !target.enabled,
                previous,
                enabled,
            }));
            target.id
        } else {
            let row = self.found.iter().find(|row| row.ssid == ssid);
            let security = row.map(|row| row.security);
            // Adding a name nothing has shown would save a network that may not exist.
            if security.is_none() && same_name().next().is_none() {
                return Ok(Some(JoinState::Failed(JoinError::NotFound)));
            }
            let wanted = match password {
                Some(_) => Security::Password,
                None => Security::Open,
            };
            if security.is_some_and(|s| s != wanted) {
                return Ok(REFUSED);
            }
            let Some(id) = added(&self.ask(b"ADD_NETWORK").await?) else {
                return Ok(REFUSED);
            };
            self.attempt = Some(Attempt::new(Undo {
                target: (id, Some(ssid.clone())),
                added: true,
                replaces: same_name().next().is_some(),
                was_disabled: true,
                previous,
                enabled,
            }));
            if !self.describe(id, &ssid, password).await? {
                return Ok(REFUSED);
            }
            id
        };
        // The number may be the one of a failed join, whose events must not end this one.
        if let Some(link) = &mut self.link {
            link.clear();
        }
        if !self.accepted(&format!("SELECT_NETWORK {id}")).await? {
            return Ok(REFUSED);
        }
        self.poll_at = Instant::now() + FAST_POLL;
        Ok(None)
    }

    /// Fills the network just added. The password is dropped on return.
    async fn describe(
        &mut self,
        id: u32,
        ssid: &Ssid,
        password: Option<Password>,
    ) -> io::Result<bool> {
        if !self.accepted(&set_ssid(id, ssid)).await? {
            return Ok(false);
        }
        let keys = match password {
            Some(password) => {
                let command = set_password(id, &password);
                if !is_ok(&self.ask(command.as_bytes()).await?) {
                    warn!("the Wi-Fi service refuses the password");
                    return Ok(false);
                }
                "WPA-PSK"
            }
            None => "NONE",
        };
        self.accepted(&format!("SET_NETWORK {id} key_mgmt {keys}"))
            .await
    }

    /// Every step can run again: the join is over once the last one is.
    async fn joined(&mut self) -> io::Result<()> {
        let Some(attempt) = &self.attempt else {
            return Ok(());
        };
        let undo = attempt.undo.clone();
        let known = self.list().await?;
        for known in &known {
            let id = known.id;
            if is(known, &undo.target) {
                continue;
            }
            if undo.added && known.ssid == undo.target.1 {
                self.accepted(&format!("REMOVE_NETWORK {id}")).await?;
            } else if !known.enabled && undo.enabled.iter().any(|e| is(known, e)) {
                let command = format!("ENABLE_NETWORK {id} no-connect");
                self.accepted(&command).await?;
            }
        }
        // `known` still shows as disabled those just enabled again.
        let others = known
            .iter()
            .filter(|k| !undo.enabled.iter().any(|e| is(k, e)))
            .collect();
        self.want(&undo.target);
        let saved = self.save(others).await?;
        self.attempt = None;
        self.now_on(undo.target);
        self.end_join(JoinState::Joined { saved });
        self.poll_at = Instant::now();
        Ok(())
    }

    async fn failed(&mut self, error: JoinError) -> io::Result<()> {
        self.end_join(JoinState::Failed(error));
        self.take_back().await
    }

    /// The name of a network is personal: the log only tells how the join ended.
    fn end_join(&mut self, state: JoinState) {
        info!(?state, "Wi-Fi join ended");
        if let Some(join) = &mut self.view.join {
            join.state = state;
        }
        if self.watch == Watch::Nothing {
            self.view.join = None;
        }
    }

    /// Ends the join that runs, if any, and goes back to the network of before.
    async fn take_back(&mut self) -> io::Result<()> {
        if let Some(attempt) = self.attempt.take() {
            self.undo = Some((attempt.undo, Instant::now() + UNDO_TIME));
        }
        if self.link.is_none() {
            return Ok(());
        }
        self.put_back().await
    }

    async fn put_back(&mut self) -> io::Result<()> {
        let Some((undo, _)) = self.undo.clone() else {
            return Ok(());
        };
        let known = self.list().await?;
        let there = |entry: &Entry| known.iter().any(|k| is(k, entry));
        let kept = self.undo_target(&undo, &known).await?;
        let previous = undo.previous.filter(|p| there(p)).map(|p| p.0);
        // Without a network to go back to, the service chooses among those it may join.
        let how = match previous {
            Some(id) => {
                self.accepted(&format!("SELECT_NETWORK {id}")).await?;
                " no-connect"
            }
            None => "",
        };
        // Going back to the previous one has disabled the target too.
        let kept = kept.then_some(&undo.target);
        for (id, _) in undo.enabled.iter().chain(kept).filter(|e| there(e)) {
            if previous != Some(*id) {
                self.accepted(&format!("ENABLE_NETWORK {id}{how}")).await?;
            }
        }
        self.undo = None;
        self.poll_at = Instant::now();
        Ok(())
    }

    async fn forget(&mut self, ssid: Ssid) -> io::Result<()> {
        self.view.forget_failed = None;
        if self.attempt.is_some() || self.view.join.as_ref().is_some_and(|j| j.ssid == ssid) {
            self.view.join = None;
        }
        let result = self.remove(&ssid).await;
        let error = match &result {
            Ok(removed) => removed.error,
            Err(_) => Some(ForgetError::Unavailable),
        };
        if self.watch != Watch::Nothing {
            self.view.forget_failed = error.map(|error| ForgetFailed { ssid, error });
        }
        // The service leaves the network but does not look for another one by itself.
        if result?.look_for_another {
            self.accepted("REASSOCIATE").await?;
        }
        self.poll().await
    }

    async fn remove(&mut self, ssid: &Ssid) -> io::Result<Removed> {
        self.take_back().await?;
        self.connect().await?;
        let (forgotten, kept): (Vec<_>, Vec<_>) = self
            .list()
            .await?
            .into_iter()
            .partition(|k| k.ssid.as_ref() == Some(ssid));
        let mut refused = false;
        let mut left = false;
        if !forgotten.is_empty() {
            // Even if its answer is lost, the service may have removed the network.
            self.unsaved = true;
            for known in &forgotten {
                let command = format!("REMOVE_NETWORK {}", known.id);
                if self.accepted(&command).await? {
                    left |= known.current;
                } else {
                    refused = true;
                }
            }
        }
        let error = if refused {
            Some(ForgetError::Unavailable)
        } else if !self.unsaved || self.save(kept.iter().collect()).await? {
            None
        } else {
            Some(ForgetError::NotSaved)
        };
        Ok(Removed {
            error,
            look_for_another: left && kept.iter().any(|k| k.enabled),
        })
    }
}

struct Removed {
    error: Option<ForgetError>,
    look_for_another: bool,
}
