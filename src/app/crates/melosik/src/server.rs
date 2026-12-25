//! The choice of the LMS server: lists the servers of the network and tries the one chosen on
//! the screen. The player and the controller move to it only once it has answered.
//! Rules: `docs/software/lms.md`, "Server discovery".

use std::future::{Future, pending};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use melosik_config::Config;
use melosik_core::{
    ListedServer, Mac, NextSearch, ServerAddress, ServerCommand, ServerOutcome, ServerTarget,
    ServerView, UiUpdate,
};
use melosik_lms::Client;
use melosik_lms::discovery::{DISCOVERY_PORT, ServerInfo};
use melosik_net::{HyperTransport, Resolver, discover, discover_all};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::time::timeout;

use crate::alarm::TellAlarm;
use crate::settings::Store;

/// Commands waiting for the task: more than this at once is a stuck io thread.
pub const SERVER_QUEUE: usize = 8;

/// Servers answer a broadcast at once: longer only keeps the user waiting for an empty list.
const LIST_WAIT: Duration = Duration::from_secs(2);
/// The name alone is not worth a longer wait.
pub(crate) const NAME_WAIT: Duration = Duration::from_secs(1);
/// The lookup of the name and the first answer of a server that is being tried.
const TRY_TIMEOUT: Duration = Duration::from_secs(10);

/// The server of the config or of an option, which wins over the one chosen on the screen.
pub fn first_target(config: &Config, store: &Store) -> ServerTarget {
    let port = config.server.http_port;
    let fixed = config.server.host.clone();
    ServerTarget {
        address: fixed
            .map(|host| ServerAddress { host, port })
            .or_else(|| store.server()),
        answered: None,
    }
}

/// `default` is the port of a server found by the player, which does not know it.
pub fn http_port(target: &ServerTarget, default: u16) -> u16 {
    target.address.as_ref().map_or(default, |a| a.port)
}

pub type Answer<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What the choice asks to the network.
pub trait Network {
    fn list(&self) -> Answer<Vec<ListedServer>>;
    /// Where the server answers, `None` when it does not.
    fn probe(&self, server: &ServerAddress) -> Answer<Option<Ipv4Addr>>;
    fn name(&self, ip: Ipv4Addr) -> Answer<Option<String>>;
}

pub struct Lan {
    broadcast: SocketAddr,
    /// UDP port a known server answers on.
    port: u16,
    player: Mac,
    resolver: Resolver,
    timeout: Duration,
    /// Held by a name lookup, which cannot be stopped: a DNS server that hangs holds one
    /// thread of the blocking pool, however many addresses are tried.
    lookup: Arc<Semaphore>,
}

impl Lan {
    pub fn new(player: Mac) -> Self {
        Self {
            broadcast: (Ipv4Addr::BROADCAST, DISCOVERY_PORT).into(),
            port: DISCOVERY_PORT,
            player,
            resolver: |host, port| {
                Ok(std::net::ToSocketAddrs::to_socket_addrs(&(host, port))?.collect())
            },
            timeout: TRY_TIMEOUT,
            lookup: Arc::new(Semaphore::new(1)),
        }
    }
}

async fn resolve(
    ServerAddress { host, port }: ServerAddress,
    resolver: Resolver,
    lookup: Arc<Semaphore>,
) -> Option<Ipv4Addr> {
    if let Ok(ip) = host.parse() {
        return Some(ip);
    }
    let alone = lookup.acquire_owned().await.ok()?;
    let found = tokio::task::spawn_blocking(move || {
        let _alone = alone;
        resolver(&host, port)
            .inspect_err(|e| tracing::info!(host, error = %e, "server name not resolved"))
    });
    let found = found.await.ok()?.ok()?;
    found.iter().find_map(|a| match a.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    })
}

fn listed(info: ServerInfo) -> ListedServer {
    ListedServer {
        name: info.name,
        address: ServerAddress {
            host: info.ip,
            port: info.http_port,
        },
    }
}

impl Network for Lan {
    fn list(&self) -> Answer<Vec<ListedServer>> {
        let broadcast = self.broadcast;
        Box::pin(async move {
            let found = discover_all(broadcast, LIST_WAIT).await;
            let found = found.unwrap_or_else(|e| {
                tracing::info!(error = %e, "cannot search for servers");
                Vec::new()
            });
            found.into_iter().map(listed).collect()
        })
    }

    fn probe(&self, server: &ServerAddress) -> Answer<Option<Ipv4Addr>> {
        let (server, port, player) = (server.clone(), server.port, self.player);
        let (resolver, lookup, wait) = (self.resolver, self.lookup.clone(), self.timeout);
        Box::pin(async move {
            let answer = timeout(wait, async {
                let ip = resolve(server, resolver, lookup).await?;
                let transport = HyperTransport::new(&ip.to_string(), port, wait);
                let version = Client::new(transport, player).version().await;
                version
                    .inspect_err(|e| tracing::info!(%ip, port, error = %e, "not an LMS server"))
                    .is_ok()
                    .then_some(ip)
            });
            answer.await.ok().flatten()
        })
    }

    fn name(&self, ip: Ipv4Addr) -> Answer<Option<String>> {
        let to = (ip, self.port).into();
        Box::pin(async move {
            let info = discover(to, NAME_WAIT).await.ok().flatten()?;
            (!info.name.is_empty()).then_some(info.name)
        })
    }
}

/// What the choice shares with the player.
pub struct Links {
    pub target: watch::Sender<ServerTarget>,
    /// Address of the server the player joined.
    pub joined: watch::Receiver<Option<Ipv4Addr>>,
    pub search_again: watch::Sender<()>,
    pub next_search: watch::Receiver<Option<NextSearch>>,
    /// Told of each server chosen, which becomes the usual one.
    pub alarm: TellAlarm,
    /// The server comes from the config or an option: the screen cannot change it.
    pub locked: bool,
    /// HTTP port of a server the player found by itself.
    pub http_port: u16,
}

enum Tried {
    /// Where the server answered, and its name when it gave one.
    Server(ServerAddress, Option<(Ipv4Addr, Option<String>)>),
    Search(Vec<ListedServer>),
}

struct Chooser<N> {
    net: N,
    links: Links,
    listing: Option<Answer<Vec<ListedServer>>>,
    attempt: Option<(u32, Answer<Tried>)>,
    naming: Option<(Ipv4Addr, Answer<Option<String>>)>,
    /// The last server named by an answer to `naming` or by an attempt.
    named: Option<(Ipv4Addr, String)>,
    /// Chosen, and not joined by the player yet.
    expected: Option<Ipv4Addr>,
    /// `next_search` still speaks of the search that the last choice ended: the player clears it
    /// when it takes the choice, after the outcome is shown.
    outdated: bool,
    found: Vec<ListedServer>,
    outcome: Option<(u32, ServerOutcome)>,
}

/// Runs until the screen is gone. `post` gets the state at once, then each time it changes.
pub async fn run<N: Network>(
    mut commands: mpsc::Receiver<ServerCommand>,
    net: N,
    links: Links,
    post: impl Fn(UiUpdate),
) {
    let mut chooser = Chooser {
        net,
        links,
        listing: None,
        attempt: None,
        naming: None,
        named: None,
        expected: None,
        outdated: false,
        found: Vec::new(),
        outcome: None,
    };
    let mut posted = None;
    chooser.look_up_name();
    loop {
        let view = chooser.view();
        if posted.as_ref() != Some(&view) {
            post(UiUpdate::Server(view.clone()));
            posted = Some(view);
        }
        if !chooser.step(&mut commands).await {
            return;
        }
    }
}

async fn ready<T>(answer: Option<&mut Answer<T>>) -> T {
    match answer {
        Some(answer) => answer.await,
        None => pending().await,
    }
}

impl<N: Network> Chooser<N> {
    /// False once the screen is gone.
    async fn step(&mut self, commands: &mut mpsc::Receiver<ServerCommand>) -> bool {
        tokio::select! {
            command = commands.recv() => match command {
                Some(command) => self.obey(command),
                None => return false,
            },
            found = ready(self.listing.as_mut()) => {
                self.listing = None;
                self.found = found;
                self.look_up_name();
            }
            tried = ready(self.attempt.as_mut().map(|(_, a)| a)) => {
                if let Some((id, _)) = self.attempt.take() {
                    let outcome = self.conclude(tried);
                    self.outcome = Some((id, outcome));
                }
            }
            name = ready(self.naming.as_mut().map(|(_, a)| a)) => {
                if let Some((ip, _)) = self.naming.take() {
                    // Without a name the address is shown: not asked again before the next join.
                    self.named = Some((ip, name.unwrap_or_default()));
                }
            }
            Ok(()) = self.links.joined.changed() => {
                let joined = *self.links.joined.borrow_and_update();
                // The player may join the old server just before it takes the choice. A server it
                // is free to choose may on the contrary never be the expected one.
                let free = self.links.target.borrow().address.is_none();
                if joined.is_some() && (free || joined == self.expected) {
                    self.expected = None;
                }
                self.look_up_name();
            }
            Ok(()) = self.links.next_search.changed() => self.outdated = false,
        }
        true
    }

    fn obey(&mut self, command: ServerCommand) {
        match command {
            ServerCommand::Search => {
                self.links.search_again.send_replace(());
                if self.listing.is_none() {
                    self.listing = Some(self.net.list());
                }
            }
            ServerCommand::Cancel => self.attempt = None,
            ServerCommand::Choose { .. } if self.links.locked => {
                tracing::debug!("the server is set at start-up, choice ignored");
            }
            ServerCommand::Choose { attempt, server } => {
                let work: Answer<Tried> = match server {
                    None => {
                        let list = self.net.list();
                        Box::pin(async move { Tried::Search(list.await) })
                    }
                    Some(server) => self.try_server(server),
                };
                self.attempt = Some((attempt, work));
            }
        }
    }

    fn try_server(&self, server: ServerAddress) -> Answer<Tried> {
        let probe = self.net.probe(&server);
        let known = self.found.iter().find(|s| s.address == server);
        let known = known.map(|s| s.name.clone()).filter(|n| !n.is_empty());
        // Asked at once, since only the probe knows the address of a host name.
        let early = server.host.parse().ok().map(|ip| self.net.name(ip));
        Box::pin(async move {
            let Some(ip) = probe.await else {
                return Tried::Server(server, None);
            };
            let name = match (known, early) {
                (Some(name), _) => Some(name),
                (None, Some(name)) => name.await,
                (None, None) => None,
            };
            Tried::Server(server, Some((ip, name)))
        })
    }

    fn conclude(&mut self, tried: Tried) -> ServerOutcome {
        let (address, ip, name) = match tried {
            Tried::Server(_, None) => return ServerOutcome::NotAnswering,
            Tried::Server(address, Some((ip, name))) => (Some(address), ip, name),
            Tried::Search(found) => {
                self.found = found;
                let ips = self.found.iter().filter_map(|s| Some((ip_of(s)?, &s.name)));
                let joined = *self.links.joined.borrow();
                // The server in use is kept when it is still there.
                let best = ips.clone().find(|(ip, _)| Some(*ip) == joined);
                let Some((ip, name)) = best.or_else(|| ips.clone().next()) else {
                    return ServerOutcome::NotFound;
                };
                (None, ip, Some(name.clone()).filter(|n| !n.is_empty()))
            }
        };
        let shown = name.clone().unwrap_or_else(|| match &address {
            Some(a) => format!("{}:{}", a.host, a.port),
            None => ip.to_string(),
        });
        tracing::info!(%ip, name = shown, automatic = address.is_none(), "LMS server chosen");
        if let Some(name) = name {
            self.named = Some((ip, name));
        }
        let in_use = *self.links.joined.borrow() == Some(ip);
        if !in_use {
            self.expected = Some(ip);
        }
        let by_hand = address.is_some();
        let target = ServerTarget {
            address,
            answered: Some(ip),
        };
        let moved = self.links.target.send_if_modified(|now| {
            let new = *now != target;
            *now = target;
            new
        });
        if by_hand {
            self.links.alarm.server_chosen();
        }
        if moved {
            self.outdated = self.links.next_search.borrow().is_some();
        } else if !in_use {
            // The same choice again tells the player nothing: it would sit out its delay before
            // it joins a server that has just answered.
            self.links.search_again.send_replace(());
        }
        self.look_up_name();
        ServerOutcome::Connected(shown)
    }

    fn in_use(&self) -> Option<Ipv4Addr> {
        self.expected.or(*self.links.joined.borrow())
    }

    fn name_of(&self, ip: Ipv4Addr) -> Option<&str> {
        let found = self.found.iter().find(|s| ip_of(s) == Some(ip));
        let named = self.named.as_ref().filter(|(of, _)| *of == ip);
        found
            .map(|s| s.name.as_str())
            .filter(|n| !n.is_empty())
            .or(named.map(|(_, n)| n.as_str()))
    }

    fn look_up_name(&mut self) {
        let Some(ip) = self.in_use() else { return };
        let asked = self.naming.as_ref().is_some_and(|(of, _)| *of == ip);
        if !asked && self.name_of(ip).is_none() {
            self.naming = Some((ip, self.net.name(ip)));
        }
    }

    fn view(&self) -> ServerView {
        let chosen = self.links.target.borrow().address.clone();
        let joined = self.in_use().map(|ip| ListedServer {
            name: self.name_of(ip).unwrap_or_default().to_owned(),
            address: chosen.clone().unwrap_or_else(|| ServerAddress {
                host: ip.to_string(),
                port: self.links.http_port,
            }),
        });
        ServerView {
            chosen,
            joined,
            found: self.found.clone(),
            searching: self.listing.is_some(),
            missing: self.links.next_search.borrow().filter(|_| !self.outdated),
            outcome: self.outcome.clone(),
        }
    }
}

fn ip_of(server: &ListedServer) -> Option<Ipv4Addr> {
    server.address.host.parse().ok()
}

#[cfg(test)]
mod tests;
