//! A `wpa_supplicant` in memory, down to what its commands do to the other networks, with the
//! address of its interface. Joining is immediate unless a test asks otherwise, and time only
//! passes where a test makes it pass.

use std::collections::VecDeque;
use std::fmt::Write;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::Notify;

use super::protocol::Event;
use super::{Daemon, Link};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub id: u32,
    pub ssid: Vec<u8>,
    pub psk: Option<Vec<u8>>,
    pub key_mgmt: String,
    pub disabled: bool,
    /// Put aside for a while after failures.
    held: bool,
}

struct AccessPoint {
    ssid: Vec<u8>,
    dbm: i32,
    password: Option<Vec<u8>>,
    /// Lets nobody in and says nothing.
    silent: bool,
}

#[derive(Default)]
pub struct State {
    /// `None` while the service is stopped, otherwise which start this is.
    running: Option<u32>,
    starts: u32,
    pub networks: Vec<Network>,
    pub saved: Vec<Network>,
    pub current: Option<u32>,
    pub completed: bool,
    /// The one of the interface: it outlives the connection.
    pub address: Option<&'static str>,
    /// The DHCP client does not follow the changes of network.
    pub late_dhcp: bool,
    /// A connection only completes at `complete`.
    pub slow: bool,
    air: Vec<AccessPoint>,
    events: VecDeque<Event>,
    /// Events are lost.
    pub mute: bool,
    /// The service answers `FAIL` to what starts so.
    pub refuse: Option<&'static str>,
    /// The service does what starts so, but its answer is lost.
    pub lose_reply: Option<&'static str>,
    /// The service stops when it receives what starts so.
    pub stop_at: Option<&'static str>,
    /// The service does not answer, but forgets nothing.
    pub hung: bool,
    pub commands: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Fake {
    state: Arc<Mutex<State>>,
    news: Arc<Notify>,
}

impl Fake {
    pub fn started() -> Self {
        let fake = Self::default();
        fake.start();
        fake
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn start(&self) {
        let mut state = self.state();
        state.starts += 1;
        state.running = Some(state.starts);
        state.stop_at = None;
        state.reload();
        self.news.notify_one();
    }

    pub fn stop(&self) {
        self.state().stop();
        self.news.notify_one();
    }

    pub fn send(&self, event: Event) {
        self.state().tell(event);
        self.news.notify_one();
    }

    pub fn access_point(&self, ssid: impl Into<Vec<u8>>, dbm: i32, password: Option<&str>) {
        self.state().air.push(AccessPoint {
            ssid: ssid.into(),
            dbm,
            password: password.map(|p| p.as_bytes().to_vec()),
            silent: false,
        });
    }

    pub fn silence(&self, ssid: &str) {
        for ap in &mut self.state().air {
            ap.silent |= ap.ssid == ssid.as_bytes();
        }
    }

    pub fn remove_access_point(&self, ssid: &str) {
        self.state().air.retain(|ap| ap.ssid != ssid.as_bytes());
    }

    /// A network already joined and saved.
    pub fn saved(&self, ssid: impl Into<Vec<u8>>, password: Option<&str>) -> u32 {
        let mut state = self.state();
        let id = state.free_id();
        state.networks.push(Network {
            id,
            ssid: ssid.into(),
            psk: password.map(|p| p.as_bytes().to_vec()),
            key_mgmt: if password.is_some() {
                "WPA-PSK"
            } else {
                "NONE"
            }
            .to_owned(),
            ..Network::default()
        });
        state.saved = state.networks.clone();
        if !state.completed {
            state.choose();
        }
        id
    }

    pub fn complete(&self) {
        self.state().complete();
        self.news.notify_one();
    }

    /// What the service does after several connections that failed.
    pub fn hold(&self, ssid: &str) {
        {
            let mut state = self.state();
            let network = state.networks.iter_mut();
            let network = network.rev().find(|n| n.ssid == ssid.as_bytes()).unwrap();
            network.held = true;
            let id = network.id;
            state.leave();
            state.tell(Event::Held { id });
        }
        self.news.notify_one();
    }

    pub fn count(&self, command: &str) -> usize {
        let state = self.state();
        state
            .commands
            .iter()
            .filter(|c| c.starts_with(command))
            .count()
    }

    pub fn names(&self) -> Vec<String> {
        names(&self.state().networks)
    }

    pub fn saved_names(&self) -> Vec<String> {
        names(&self.state().saved)
    }

    /// The name of the network in use.
    pub fn joined(&self) -> Option<String> {
        let state = self.state();
        let id = state.current.filter(|_| state.completed)?;
        let network = state.networks.iter().find(|n| n.id == id)?;
        Some(String::from_utf8_lossy(&network.ssid).into_owned())
    }
}

fn names(networks: &[Network]) -> Vec<String> {
    let name = |n: &Network| String::from_utf8_lossy(&n.ssid).into_owned();
    networks.iter().map(name).collect()
}

impl State {
    fn stop(&mut self) {
        self.running = None;
        self.events.clear();
        self.current = None;
        self.completed = false;
    }

    fn tell(&mut self, event: Event) {
        if !self.mute {
            self.events.push_back(event);
        }
    }

    fn reload(&mut self) {
        self.networks = self.saved.clone();
        for (id, network) in (0..).zip(&mut self.networks) {
            network.id = id;
        }
        self.leave();
        self.choose();
    }

    fn leave(&mut self) {
        if self.current.take().is_some() && std::mem::take(&mut self.completed) {
            self.tell(Event::Disconnected);
        }
    }

    fn free_id(&self) -> u32 {
        self.networks
            .iter()
            .map(|n| n.id + 1)
            .max()
            .unwrap_or_default()
    }

    /// The strongest network it may join, as the service does without priorities.
    fn choose(&mut self) {
        let best = self
            .networks
            .iter()
            .filter(|n| !n.disabled && !n.held)
            .filter_map(|n| {
                let seen = self.air.iter().filter(|ap| ap.ssid == n.ssid);
                seen.max_by_key(|ap| ap.dbm).map(|ap| (n, ap))
            })
            .max_by_key(|(_, ap)| ap.dbm);
        let Some((network, ap)) = best else {
            if self.networks.iter().any(|n| !n.disabled) {
                self.tell(Event::NetworkNotFound);
            }
            return;
        };
        let id = network.id;
        let open = network.key_mgmt == "NONE";
        let good = network.psk == ap.password && open == ap.password.is_none();
        let silent = ap.silent;
        self.current = Some(id);
        self.completed = false;
        if silent || good && self.slow {
            return;
        }
        if good {
            self.complete();
        } else {
            self.tell(Event::WrongPassword { id });
        }
    }

    fn complete(&mut self) {
        if let Some(id) = self.current {
            self.completed = true;
            if !self.late_dhcp {
                self.address = Some("192.168.1.20");
            }
            self.tell(Event::Connected { id });
        }
    }

    fn find(&mut self, id: &str) -> Option<&mut Network> {
        let id: u32 = id.parse().ok()?;
        self.networks.iter_mut().find(|n| n.id == id)
    }

    fn reply(&mut self, command: &[u8]) -> Option<Vec<u8>> {
        // The first two spaces separate; the value is the rest, whatever it holds.
        let mut parts = command.splitn(4, |b| *b == b' ');
        let mut word = || parts.next().and_then(|p| std::str::from_utf8(p).ok());
        let (verb, first, second) = (word()?, word().unwrap_or(""), word().unwrap_or(""));
        let value = parts.next().unwrap_or_default();
        match verb {
            "STATUS" => return Some(self.status()),
            "LIST_NETWORKS" => return Some(self.list(first)),
            "BSS" => return Some(self.results(first)),
            "ADD_NETWORK" => {
                let id = self.free_id();
                self.networks.push(Network {
                    id,
                    disabled: true,
                    ..Network::default()
                });
                return Some(format!("{id}\n").into_bytes());
            }
            "SET_NETWORK" => self.find(first)?.set(second, value)?,
            "SELECT_NETWORK" => {
                let network = self.find(first)?;
                network.held = false;
                let id = network.id;
                for network in &mut self.networks {
                    network.disabled = network.id != id;
                }
                if self.current != Some(id) || !self.completed {
                    self.leave();
                    self.choose();
                }
            }
            "ENABLE_NETWORK" => {
                self.find(first)?.disabled = false;
                if second != "no-connect" && self.current.is_none() {
                    self.choose();
                }
            }
            "DISABLE_NETWORK" => {
                let id = self.find(first)?.id;
                self.find(first)?.disabled = true;
                if self.current == Some(id) {
                    self.leave();
                }
            }
            "REMOVE_NETWORK" => {
                let id = self.find(first)?.id;
                self.networks.retain(|n| n.id != id);
                if self.current == Some(id) {
                    self.leave();
                }
            }
            "REASSOCIATE" => {
                self.leave();
                self.choose();
            }
            "SAVE_CONFIG" => self.saved = self.networks.clone(),
            "RECONFIGURE" => self.reload(),
            "SCAN" => {
                self.tell(Event::ScanDone);
                if first != "TYPE=ONLY" {
                    self.leave();
                    self.choose();
                }
            }
            _ => return None,
        }
        Some(b"OK\n".to_vec())
    }

    fn status(&self) -> Vec<u8> {
        let mut reply = String::new();
        let current = self.networks.iter().find(|n| Some(n.id) == self.current);
        if let Some(network) = current {
            let _ = writeln!(reply, "bssid=02:00:00:00:01:00\nfreq=2437");
            let _ = writeln!(reply, "ssid={}\nid={}", escape(&network.ssid), network.id);
        }
        let state = if self.completed {
            "COMPLETED"
        } else {
            "SCANNING"
        };
        let _ = writeln!(reply, "wpa_state={state}\naddress=02:00:00:00:00:02");
        if let Some(address) = self.address.filter(|_| self.completed) {
            let _ = writeln!(reply, "ip_address={address}");
        }
        reply.into_bytes()
    }

    fn list(&self, after: &str) -> Vec<u8> {
        let after: Option<u32> = after.strip_prefix("LAST_ID=").and_then(|a| a.parse().ok());
        let mut reply = String::from("network id / ssid / bssid / flags\n");
        for network in self.networks.iter().filter(|n| Some(n.id) > after) {
            if reply.len() > 7000 {
                break;
            }
            let mut flags = String::new();
            if self.current == Some(network.id) {
                flags.push_str("[CURRENT]");
            }
            if network.disabled {
                flags.push_str("[DISABLED]");
            }
            if network.held {
                flags.push_str("[TEMP-DISABLED]");
            }
            let name = escape(&network.ssid);
            let _ = writeln!(reply, "{}\t{name}\tany\t{flags}", network.id);
        }
        reply.into_bytes()
    }

    fn results(&self, range: &str) -> Vec<u8> {
        let from = range
            .strip_prefix("RANGE=")
            .and_then(|r| r.strip_suffix('-'));
        let from: usize = from.and_then(|f| f.parse().ok()).unwrap();
        let mut reply = String::new();
        // Two at a time, to have the list read in several times.
        for (id, ap) in self.air.iter().enumerate().skip(from).take(2) {
            let keys = if ap.password.is_some() {
                "[WPA2-PSK-CCMP]"
            } else {
                ""
            };
            let _ = writeln!(reply, "id={id}\nlevel={}\nflags={keys}[ESS]", ap.dbm);
            let _ = writeln!(reply, "ssid={}\n====", escape(&ap.ssid));
        }
        if from + 2 >= self.air.len() {
            let end = reply.trim_end().trim_end_matches('=').len();
            reply.truncate(end);
            reply.push_str("####\n");
        }
        reply.into_bytes()
    }
}

impl Network {
    fn set(&mut self, name: &str, value: &[u8]) -> Option<()> {
        match name {
            "ssid" => {
                let digits = std::str::from_utf8(value).ok()?;
                let bytes = (0..digits.len()).step_by(2);
                let bytes = bytes.map(|i| u8::from_str_radix(digits.get(i..i + 2)?, 16).ok());
                self.ssid = bytes.collect::<Option<_>>()?;
            }
            "psk" => {
                let quoted = value.strip_prefix(b"\"")?.strip_suffix(b"\"")?;
                (8..=63).contains(&quoted.len()).then_some(())?;
                self.psk = Some(quoted.to_vec());
            }
            "key_mgmt" => self.key_mgmt = std::str::from_utf8(value).ok()?.to_owned(),
            _ => return None,
        }
        Some(())
    }
}

fn escape(ssid: &[u8]) -> String {
    let mut text = String::new();
    for byte in ssid {
        match byte {
            b'"' | b'\\' => {
                text.push('\\');
                text.push(char::from(*byte));
            }
            b' '..=b'~' => text.push(char::from(*byte)),
            _ => {
                let _ = write!(text, "\\x{byte:02x}");
            }
        }
    }
    text
}

impl Daemon for Fake {
    type Link = FakeLink;

    async fn connect(&mut self) -> io::Result<FakeLink> {
        let mut state = self.state();
        let start = state.running.ok_or(io::ErrorKind::NotFound)?;
        if state.hung {
            return Err(io::ErrorKind::TimedOut.into());
        }
        state.events.clear();
        Ok(FakeLink {
            fake: self.clone(),
            start,
        })
    }
}

pub struct FakeLink {
    fake: Fake,
    start: u32,
}

impl FakeLink {
    fn state(&self) -> io::Result<MutexGuard<'_, State>> {
        let state = self.fake.state();
        if state.running == Some(self.start) {
            Ok(state)
        } else {
            Err(io::ErrorKind::ConnectionRefused.into())
        }
    }
}

impl Link for FakeLink {
    async fn request(&mut self, command: &[u8]) -> io::Result<Vec<u8>> {
        let mut state = self.state()?;
        let text = String::from_utf8_lossy(command).into_owned();
        let is = |start: Option<&str>| start.is_some_and(|s| text.starts_with(s));
        let (stop, refuse) = (is(state.stop_at), is(state.refuse));
        let lost = is(state.lose_reply);
        if state.hung {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if stop {
            state.stop();
            return Err(io::ErrorKind::TimedOut.into());
        }
        state.commands.push(text);
        let reply = if refuse { None } else { state.reply(command) };
        if lost {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(reply.unwrap_or_else(|| b"FAIL\n".to_vec()))
    }

    async fn event(&mut self) -> io::Result<Event> {
        loop {
            if let Some(event) = self.state()?.events.pop_front() {
                return Ok(event);
            }
            self.fake.news.notified().await;
        }
    }

    fn clear(&mut self) {
        self.fake.state().events.clear();
    }
}
