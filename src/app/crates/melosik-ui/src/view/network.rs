//! The network page: the list, a join, the current network, and the choice offered at the first
//! start.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::time::Duration;

use melosik_core::{
    CurrentWifi, ForgetError, Join, JoinError, JoinState, Level, Mac, NetworkCommand, NetworkView,
    Password, Security, SettingChange, Ssid, UiCommand, Watch, Wifi, WifiNetwork, Wired,
};
use slint::{ModelRc, VecModel};

use super::Model;
use crate::keyboard::{FieldKind, Keyboard};
use crate::text::{Label, Lang};
use crate::{NetworkData, NetworkIcon, NetworkRow, NetworkStage};

/// How long the list says which network was just joined.
pub const JOINED: Duration = Duration::from_secs(4);

/// How long a new join waits for the service to show that the last one is dismissed. Past it the
/// join goes anyway: its outcome may then be the one of the last.
pub const DISMISSED: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
enum Stage {
    List,
    Typing {
        ssid: Ssid,
        keyboard: Keyboard,
    },
    Connecting {
        ssid: Ssid,
        /// None for an open network, or one the service already knows.
        typed: Option<Password>,
    },
    Failed {
        ssid: Ssid,
        typed: Option<Password>,
        why: JoinError,
    },
    /// Joined, but lost at the next start.
    NotSaved(Ssid),
    Unsupported(Ssid),
    Detail(Ssid),
    /// The question before the current network is forgotten.
    Asking(Ssid),
    ForgetFailed(Ssid, ForgetError),
}

/// The choice offered at the first start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum First {
    #[default]
    Deciding,
    Wanted,
    Over,
}

/// A search asked by hand, shown as such to its end: those the service makes by itself are not.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Asked {
    #[default]
    No,
    Sent,
    Running,
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Wired(Option<std::net::IpAddr>),
    Current {
        wifi: CurrentWifi,
        mixed: bool,
        locked: bool,
    },
    Other(WifiNetwork),
}

/// What the list has instead of networks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Without {
    Cable,
    Service,
    /// The first search has not ended.
    Answer,
    Network,
}

#[derive(Clone, Debug, Default)]
pub(super) struct NetworkState {
    /// None while the page is closed.
    stage: Option<Stage>,
    /// None as long as no service described a network.
    view: Option<NetworkView>,
    /// What the list shows while a finger is on it.
    held: Option<NetworkView>,
    /// What the screen shown needs of the service.
    watch: Watch,
    asked: Asked,
    /// The network just joined, and when to stop saying so.
    joined: Option<(Ssid, Duration)>,
    first: First,
    /// The settings were read: whether a network was ever chosen is known.
    told: bool,
    /// The first start is over: the page closes by itself.
    closing: bool,
    /// The choice was sent to the settings.
    kept: bool,
    /// In the order the service must take them, which refuses some when its queue is full.
    outbox: VecDeque<UiCommand>,
    /// The end of a join or a forget was dismissed: what the view says of it is old news as
    /// long as the service has not dropped it, until this time at most.
    dismissing: Option<Duration>,
}

/// The network the device talks through.
pub(super) struct InUse {
    /// None on a cable, and on a device whose config names no network.
    pub(super) wifi: Option<String>,
    pub(super) address: Option<IpAddr>,
    pub(super) mac: Option<Mac>,
}

fn is_join(command: &UiCommand) -> bool {
    matches!(command, UiCommand::Network(NetworkCommand::Join { .. }))
}

/// The rows of the list: the cable first, then the current network, then the others.
fn rows(view: &NetworkView) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(Wired::Connected { address, .. }) = view.wired {
        rows.push(Row::Wired(address));
    }
    let Some(wifi) = view.wifi.as_ref().filter(|w| w.ready) else {
        return rows;
    };
    let networks = wifi.networks.as_deref().unwrap_or_default();
    let current = wifi.current.as_ref();
    if let Some(current) = current {
        rows.push(Row::Current {
            wifi: current.clone(),
            mixed: networks.iter().any(|n| n.ssid == current.ssid && n.mixed),
            locked: networks
                .iter()
                .any(|n| n.ssid == current.ssid && n.security != Security::Open),
        });
    }
    let others = networks
        .iter()
        .filter(|n| current.is_none_or(|c| c.ssid != n.ssid));
    rows.extend(others.cloned().map(Row::Other));
    rows
}

/// None when the list has networks to show.
fn without(view: Option<&NetworkView>, asked: Asked) -> Option<Without> {
    let Some(view) = view else {
        return Some(Without::Service);
    };
    let Some(wifi) = &view.wifi else {
        let cable = matches!(view.wired, Some(Wired::Connected { .. }));
        return (!cable).then_some(Without::Cable);
    };
    if !wifi.ready {
        return Some(Without::Service);
    }
    if wifi.current.is_some() {
        return None;
    }
    match &wifi.networks {
        None => Some(Without::Answer),
        Some(networks) if networks.is_empty() => Some(match asked {
            Asked::No => Without::Network,
            Asked::Sent | Asked::Running => Without::Answer,
        }),
        Some(_) => None,
    }
}

fn level_icon(level: Level) -> NetworkIcon {
    match level {
        Level::Good => NetworkIcon::WifiGood,
        Level::Fair => NetworkIcon::WifiFair,
        Level::Weak => NetworkIcon::WifiWeak,
    }
}

impl Row {
    fn shown(&self, lang: Lang) -> NetworkRow {
        let label = |l| lang.label(l).into();
        match self {
            Row::Wired(address) => NetworkRow {
                label: label(Label::WiredNetwork),
                sub: match address {
                    Some(address) => lang.connected_at(address).into(),
                    None => label(Label::Connected),
                },
                icon: NetworkIcon::Lan,
                checked: true,
                fixed: true,
                ..Default::default()
            },
            Row::Current {
                wifi,
                mixed,
                locked,
            } => NetworkRow {
                label: wifi.ssid.to_string().into(),
                sub: label(if *mixed {
                    Label::ConnectedSeveral
                } else {
                    Label::Connected
                }),
                icon: level_icon(wifi.level.unwrap_or(Level::Good)),
                checked: true,
                locked: *locked,
                ..Default::default()
            },
            Row::Other(network) => NetworkRow {
                label: network.ssid.to_string().into(),
                sub: match (network.security, network.mixed) {
                    (Security::Open, false) => label(Label::OpenNetwork),
                    (Security::Open, true) => label(Label::OpenSeveral),
                    (Security::Password, false) => Default::default(),
                    (Security::Password, true) => label(Label::SeveralProtections),
                    (Security::Unsupported, _) => label(Label::NetworkUnsupported),
                },
                icon: level_icon(network.level),
                locked: network.security != Security::Open,
                dimmed: network.security == Security::Unsupported,
                ..Default::default()
            },
        }
    }
}

impl NetworkState {
    pub(super) fn typing(&self) -> Option<&Keyboard> {
        match &self.stage {
            Some(Stage::Typing { keyboard, .. }) => Some(keyboard),
            _ => None,
        }
    }

    pub(super) fn typing_mut(&mut self) -> Option<&mut Keyboard> {
        match &mut self.stage {
            Some(Stage::Typing { keyboard, .. }) => Some(keyboard),
            _ => None,
        }
    }

    /// The network whose password is asked.
    pub(super) fn typing_for(&self) -> Option<&Ssid> {
        match &self.stage {
            Some(Stage::Typing { ssid, .. }) => Some(ssid),
            _ => None,
        }
    }

    fn wifi(&self) -> Option<&Wifi> {
        self.view.as_ref()?.wifi.as_ref()
    }

    fn cable(&self) -> bool {
        let wired = self.view.as_ref().and_then(|v| v.wired);
        matches!(wired, Some(Wired::Connected { .. }))
    }

    /// The cable first, as the system routes. A link without an address yet gives way to one
    /// that has it.
    pub(super) fn in_use(&self) -> Option<InUse> {
        let view = self.view.as_ref()?;
        let wired = view.wired.and_then(|wired| match wired {
            Wired::Absent | Wired::NoCable => None,
            Wired::Connected { address, mac } => Some(InUse {
                wifi: None,
                address,
                mac,
            }),
        });
        let wifi = self.current().map(|current| InUse {
            wifi: Some(current.ssid.to_string()),
            address: current.address,
            mac: current.mac,
        });
        let host = view.host.as_ref().map(|host| InUse {
            wifi: None,
            address: Some(host.address),
            mac: host.mac,
        });
        let mut links: Vec<InUse> = [wired, wifi, host].into_iter().flatten().collect();
        if links.is_empty() {
            return None;
        }
        let used = links.iter().position(|link| link.address.is_some());
        Some(links.swap_remove(used.unwrap_or(0)))
    }

    fn current(&self) -> Option<&CurrentWifi> {
        self.wifi()?.current.as_ref()
    }

    fn listed(&self) -> Option<&NetworkView> {
        self.held.as_ref().or(self.view.as_ref())
    }

    fn send(&mut self, command: NetworkCommand) {
        self.outbox.push_back(UiCommand::Network(command));
    }

    fn dismissing(&self, at: Duration) -> bool {
        self.dismissing.is_some_and(|end| at < end)
    }

    /// Ends the running join, or drops how the last one or the last forget ended.
    fn cancel(&mut self, at: Duration) {
        if self.outbox.iter().any(is_join) {
            self.outbox.retain(|c| !is_join(c));
            return;
        }
        self.send(NetworkCommand::Cancel);
        self.dismissing = Some(at + DISMISSED);
    }

    fn join(&mut self, ssid: Ssid, typed: Option<Password>, at: Duration) {
        // An outcome equal to the last one would not be told again.
        if !self.dismissing(at) && self.wifi().is_some_and(|w| w.join.is_some()) {
            self.cancel(at);
        }
        self.send(NetworkCommand::Join {
            ssid: ssid.clone(),
            password: typed.clone(),
        });
        self.stage = Some(Stage::Connecting { ssid, typed });
    }

    /// The keyboard for the password of `ssid`, on what was already typed.
    fn ask_password(&mut self, ssid: Ssid, typed: Option<&Password>) {
        let text = typed.and_then(|p| std::str::from_utf8(p.as_bytes()).ok());
        let keyboard = Keyboard::new(FieldKind::Password, text.unwrap_or_default());
        self.stage = Some(Stage::Typing { ssid, keyboard });
    }

    /// The end of the join shown, or of the last forget, becomes a page of its own and is
    /// dismissed at once: what is asked next does not have to.
    fn take_outcome(&mut self, at: Duration) {
        if self.stage.is_none() || self.dismissing(at) || self.outbox.iter().any(is_join) {
            return;
        }
        let Some(wifi) = self.wifi() else { return };
        let (join, forget, ready) = (wifi.join.clone(), wifi.forget_failed.clone(), wifi.ready);
        let waited = match &self.stage {
            Some(Stage::Connecting { ssid, typed }) => Some((ssid.clone(), typed.clone())),
            _ => None,
        };
        match (join, waited) {
            (Some(join), _) if join.state == JoinState::Connecting => {}
            (Some(Join { ssid, state }), Some((waited, typed))) if ssid == waited => {
                self.stage = Some(match state {
                    JoinState::Joined { saved: false } => Stage::NotSaved(ssid),
                    JoinState::Failed(why) => Stage::Failed { ssid, typed, why },
                    JoinState::Joined { saved: true } | JoinState::Connecting => {
                        self.joined = Some((ssid, at + JOINED));
                        Stage::List
                    }
                });
                self.cancel(at);
            }
            // Not the one waited for: its cancel would end the other.
            (Some(_), Some(_)) => {}
            (Some(_), None) => self.cancel(at),
            (None, Some((ssid, typed))) if !ready => {
                let why = JoinError::Unavailable;
                self.stage = Some(Stage::Failed { ssid, typed, why });
            }
            (None, _) => {
                let shown = match self.stage {
                    Some(Stage::List) => self.held.is_none(),
                    Some(Stage::Detail(_)) => true,
                    _ => false,
                };
                if let Some(forget) = forget.filter(|_| shown) {
                    self.stage = Some(Stage::ForgetFailed(forget.ssid, forget.error));
                    self.cancel(at);
                }
            }
        }
    }

    /// Whether the first start asks for a network: once the settings and the service told
    /// enough.
    fn decide(&mut self, chosen: bool) {
        if self.first != First::Deciding || !self.told {
            return;
        }
        if chosen {
            self.first = First::Over;
        }
        let Some(view) = &self.view else { return };
        let Some(wifi) = &view.wifi else {
            self.first = First::Over;
            return;
        };
        if self.cable() || wifi.current.is_some() {
            self.first = First::Over;
        } else if let Some(networks) = wifi.networks.as_ref().filter(|_| wifi.ready)
            && self.first == First::Deciding
        {
            self.first = if networks.iter().any(|n| n.known) {
                First::Over
            } else {
                First::Wanted
            };
        }
    }

    fn keep_choice(&mut self) {
        if !self.kept {
            self.kept = true;
            let chosen = UiCommand::Setting(SettingChange::NetworkChosen);
            self.outbox.push_back(chosen);
        }
    }
}

impl Model {
    pub(super) fn network_apply(&mut self, view: &NetworkView, at: Duration) {
        let state = &mut self.network;
        if state.view.is_none() && state.watch != Watch::Nothing {
            state.send(NetworkCommand::Watch(state.watch));
        }
        state.view = Some(view.clone());
        let wifi = view.wifi.as_ref();
        if wifi.is_none_or(|w| w.join.is_none() && w.forget_failed.is_none()) {
            state.dismissing = None;
        }
        state.asked = match (state.asked, wifi) {
            (Asked::Sent | Asked::Running, Some(w)) if w.ready && w.searching => Asked::Running,
            (Asked::Sent, Some(w)) if w.ready => Asked::Sent,
            _ => Asked::No,
        };
        self.network_settle(at);
    }

    /// The settings were read, or have changed.
    pub(super) fn network_told(&mut self, at: Duration) {
        self.network.told = true;
        self.network_settle(at);
    }

    /// After each view, touch or setting: what follows from them all.
    fn network_settle(&mut self, at: Duration) {
        let chosen = self.settings.network_chosen;
        let state = &mut self.network;
        state.take_outcome(at);
        state.decide(chosen);
        let current = state.current().map(|c| c.ssid.clone());
        if state.told && !chosen && current.is_some() {
            state.keep_choice();
        }
        if matches!(&state.stage, Some(Stage::Detail(ssid)) if Some(ssid) != current.as_ref()) {
            state.stage = Some(Stage::List);
        }
        if !matches!(state.stage, Some(Stage::List)) {
            state.held = None;
        }
        // A page that leaves under the finger would hand the touch to the one below.
        let still = matches!(state.stage, Some(Stage::List) | None) && state.held.is_none();
        let online = current.is_some() || state.joined.is_some() || state.cable();
        if state.first == First::Wanted && still && online {
            state.first = First::Over;
            state.closing = state.stage.is_some();
        }
    }

    /// The page was opened.
    pub fn network_open(&mut self, at: Duration) {
        let state = &mut self.network;
        state.joined = None;
        state.asked = Asked::No;
        state.closing = false;
        state.stage = Some(Stage::List);
        // The end of a join left behind is dismissed; one that still runs is shown.
        if let Some(join) = state.wifi().and_then(|w| w.join.clone())
            && join.state == JoinState::Connecting
            && !state.dismissing(at)
        {
            let (ssid, typed) = (join.ssid, None);
            state.stage = Some(Stage::Connecting { ssid, typed });
        }
        self.network_settle(at);
    }

    /// The page was left, and the password typed with it. A join already asked goes on.
    pub fn network_leave(&mut self) {
        let state = &mut self.network;
        state.stage = None;
        state.held = None;
        state.closing = false;
        state.outbox.retain(|c| !is_join(c));
    }

    /// What the screen shown needs of the service.
    pub fn network_watch(&mut self, watch: Watch) {
        self.network.watch = watch;
        // Without a view, no service would take the command: it leaves with the first one.
        if self.network.view.is_none() {
            return;
        }
        let outbox = &mut self.network.outbox;
        if let Some(UiCommand::Network(NetworkCommand::Watch(last))) = outbox.back_mut() {
            *last = watch;
        } else {
            self.network.send(NetworkCommand::Watch(watch));
        }
    }

    /// A finger landed on the list, or left it.
    pub fn network_held(&mut self, held: bool, at: Duration) {
        let state = &mut self.network;
        state.held = state.view.clone().filter(|_| held);
        self.network_settle(at);
    }

    /// The row at `index` of the list.
    pub fn network_pick(&mut self, index: usize, at: Duration) {
        let state = &mut self.network;
        if !matches!(state.stage, Some(Stage::List)) {
            return;
        }
        let row = state.listed().and_then(|v| rows(v).into_iter().nth(index));
        match row {
            None | Some(Row::Wired(_)) => {}
            Some(Row::Current { wifi, .. }) => state.stage = Some(Stage::Detail(wifi.ssid)),
            Some(Row::Other(network)) => match network.security {
                _ if network.known => state.join(network.ssid, None, at),
                Security::Open => state.join(network.ssid, None, at),
                Security::Password => state.ask_password(network.ssid, None),
                Security::Unsupported => state.stage = Some(Stage::Unsupported(network.ssid)),
            },
        }
        self.network_settle(at);
    }

    /// The strong button.
    pub fn network_main(&mut self, at: Duration) {
        let state = &mut self.network;
        match state.stage.clone() {
            Some(Stage::List) => {
                let searching = state.wifi().is_some_and(|w| w.searching);
                state.asked = if searching {
                    Asked::Running
                } else {
                    Asked::Sent
                };
                // One that still waits will do: a second would search again behind it.
                let search = UiCommand::Network(NetworkCommand::Search);
                if !state.outbox.contains(&search) {
                    state.outbox.push_back(search);
                }
            }
            Some(Stage::Failed { ssid, typed, why }) => match why {
                JoinError::WrongPassword => state.ask_password(ssid, typed.as_ref()),
                _ => state.join(ssid, typed, at),
            },
            Some(Stage::Asking(ssid)) => {
                state.send(NetworkCommand::Forget(ssid));
                state.stage = Some(Stage::List);
            }
            Some(Stage::NotSaved(_) | Stage::Unsupported(_) | Stage::ForgetFailed(..)) => {
                state.stage = Some(Stage::List);
            }
            Some(Stage::Typing { .. } | Stage::Connecting { .. } | Stage::Detail(_)) | None => {}
        }
        self.network_settle(at);
    }

    /// The other button.
    pub fn network_other(&mut self, at: Duration) {
        match self.network.stage.clone() {
            // "Skip"
            Some(Stage::List) => {
                let state = &mut self.network;
                state.first = First::Over;
                state.closing = true;
                state.keep_choice();
            }
            Some(Stage::Detail(ssid)) => self.network.stage = Some(Stage::Asking(ssid)),
            _ => {
                self.network_back(at);
            }
        }
    }

    /// Back, or the close key of the keyboard: whether the page itself is left.
    pub fn network_back(&mut self, at: Duration) -> bool {
        let state = &mut self.network;
        let back = match state.stage.take() {
            None => return true,
            Some(Stage::List) => {
                state.stage = Some(Stage::List);
                return true;
            }
            Some(Stage::Connecting { .. }) => {
                state.cancel(at);
                Stage::List
            }
            Some(Stage::Asking(ssid)) => Stage::Detail(ssid),
            Some(_) => Stage::List,
        };
        state.stage = Some(back);
        self.network_settle(at);
        false
    }

    /// The password the keyboard sends, which it has checked.
    pub(super) fn network_send(&mut self, text: String, at: Duration) {
        let Some(ssid) = self.network.typing_for().cloned() else {
            return;
        };
        if let Ok(password) = Password::new(text) {
            self.network.join(ssid, Some(password), at);
        }
    }

    /// The next command the service can take.
    pub fn network_next(&self, at: Duration) -> Option<&UiCommand> {
        let state = &self.network;
        state
            .outbox
            .front()
            .filter(|c| !(is_join(c) && state.dismissing(at)))
    }

    pub fn network_sent(&mut self) {
        self.network.outbox.pop_front();
    }

    /// Whether a command waits for its turn.
    pub fn network_due(&self) -> bool {
        !self.network.outbox.is_empty()
    }

    /// When the list stops saying "Connected to".
    pub fn network_hide_at(&self, at: Duration) -> Option<Duration> {
        let end = self.network.joined.as_ref()?.1;
        (end > at).then_some(end)
    }

    /// Whether the config describes a network: without one, nothing leads to its page.
    pub(super) fn network_there(&self) -> bool {
        let view = self.network.view.as_ref();
        view.is_some_and(|v| v.wired.is_some() || v.wifi.is_some())
    }

    /// The Network row of the settings: what it says, and its icon.
    pub(super) fn network_summary(&self) -> (String, NetworkIcon) {
        let label = |l| self.lang.label(l).to_owned();
        let state = &self.network;
        if state.cable() {
            return (label(Label::Wired), NetworkIcon::Lan);
        }
        let Some(wifi) = state.wifi() else {
            return (label(Label::NotConnected), NetworkIcon::Lan);
        };
        match &wifi.current {
            _ if !wifi.ready => (label(Label::Unavailable), NetworkIcon::WifiWeak),
            None => (label(Label::NotConnected), NetworkIcon::WifiWeak),
            Some(current) => {
                let level = current.level.unwrap_or(Level::Good);
                (current.ssid.to_string(), level_icon(level))
            }
        }
    }

    pub fn network_view(&self, at: Duration) -> NetworkData {
        self.network_page(|| self.network_list(at))
    }

    /// The page while it slides in: the rows of the list are built once it is still.
    pub fn network_entering(&self) -> NetworkData {
        self.network_page(|| self.network_list_entering())
    }

    fn network_page(&self, list: impl FnOnce() -> NetworkData) -> NetworkData {
        let state = &self.network;
        let shown = match &state.stage {
            Some(Stage::List) => list(),
            Some(stage) => stage_data(stage, state, self.lang),
            None => NetworkData::default(),
        };
        let waits = state.first == First::Deciding && state.told;
        NetworkData {
            wanted: state.first == First::Wanted,
            first: waits || state.first == First::Wanted,
            done: state.closing,
            due: self.network_due(),
            ..shown
        }
    }

    fn network_list_header(&self) -> NetworkData {
        let label = |l| self.lang.label(l).into();
        let first = self.network.first == First::Wanted || self.network.closing;
        NetworkData {
            stage: NetworkStage::List,
            title: label(if first {
                Label::ChooseNetwork
            } else {
                Label::Network
            }),
            bare: first,
            other: match first {
                true => label(Label::Skip),
                false => Default::default(),
            },
            ..Default::default()
        }
    }

    fn network_list_entering(&self) -> NetworkData {
        let header = NetworkData {
            stage: NetworkStage::State,
            entering: true,
            ..self.network_list_header()
        };
        // A player without Wi-Fi looks for nothing.
        if self.network.listed().is_some_and(|v| v.wifi.is_none()) {
            return header;
        }
        NetworkData {
            icon: NetworkIcon::Spinner,
            head: self.lang.label(Label::SearchingNetworks).into(),
            ..header
        }
    }

    fn network_list(&self, at: Duration) -> NetworkData {
        let lang = self.lang;
        let label = |l| lang.label(l).into();
        let state = &self.network;
        let view = state.listed();
        let shown = view.map(rows).unwrap_or_default();
        let rows: Vec<_> = shown.iter().map(|row| row.shown(lang)).collect();
        let header = self.network_list_header();
        let list = NetworkData {
            rows: ModelRc::new(VecModel::from(rows)),
            toast: match &state.joined {
                Some((ssid, end)) if at < *end && !header.bare => {
                    lang.connected_to(&ssid.to_string()).into()
                }
                _ => Default::default(),
            },
            ..header
        };
        let (icon, head, text) = match without(view, state.asked) {
            None => return list,
            Some(Without::Cable) => (NetworkIcon::Lan, Label::NoCable, Some(Label::NoCableNote)),
            Some(Without::Service) => (
                NetworkIcon::Warn,
                Label::WifiUnavailable,
                Some(Label::WifiUnavailableNote),
            ),
            Some(Without::Answer) => (NetworkIcon::Spinner, Label::SearchingNetworks, None),
            Some(Without::Network) => (
                NetworkIcon::WifiWeak,
                Label::NoNetworkInRange,
                Some(Label::NoNetworkInRangeNote),
            ),
        };
        NetworkData {
            stage: NetworkStage::State,
            icon: if shown.is_empty() {
                icon
            } else {
                NetworkIcon::None
            },
            head: label(head),
            text: text.map(label).unwrap_or_default(),
            main: match icon {
                NetworkIcon::WifiWeak => label(Label::SearchAgain),
                _ => Default::default(),
            },
            ..list
        }
    }
}

/// The pages other than the list, all about one network.
fn stage_data(stage: &Stage, state: &NetworkState, lang: Lang) -> NetworkData {
    let label = |l| lang.label(l).into();
    let page = |ssid: &Ssid| NetworkData {
        stage: NetworkStage::State,
        title: ssid.to_string().into(),
        ..Default::default()
    };
    let told = |ssid: &Ssid, head: slint::SharedString, text: slint::SharedString| NetworkData {
        icon: NetworkIcon::Warn,
        head,
        text,
        main: label(Label::Ok),
        ..page(ssid)
    };
    match stage {
        // The keyboard covers the page.
        Stage::List | Stage::Typing { .. } => NetworkData::default(),
        Stage::Connecting { ssid, .. } => NetworkData {
            icon: NetworkIcon::Spinner,
            head: label(Label::Connecting),
            other: label(Label::Cancel),
            ..page(ssid)
        },
        Stage::Failed { ssid, typed, why } => {
            let name = ssid.to_string();
            let (head, text) = match why {
                JoinError::WrongPassword if typed.is_some() => {
                    (Label::WrongPassword, lang.password_refused(&name))
                }
                JoinError::WrongPassword => {
                    (Label::WrongPassword, lang.saved_password_refused(&name))
                }
                JoinError::NotFound => (Label::NetworkNotFound, lang.out_of_range(&name)),
                JoinError::NoAnswer => (Label::NoAnswer, lang.no_answer(&name)),
                JoinError::Unavailable => (
                    Label::WifiUnavailable,
                    lang.label(Label::WifiUnavailableNote).to_owned(),
                ),
                JoinError::Refused => (
                    Label::NetworkRefused,
                    lang.label(Label::NetworkRefusedNote).to_owned(),
                ),
            };
            let wrong = *why == JoinError::WrongPassword;
            NetworkData {
                icon: if wrong {
                    NetworkIcon::Lock
                } else {
                    NetworkIcon::Warn
                },
                head: label(head),
                text: text.into(),
                main: label(if wrong {
                    Label::CorrectIt
                } else {
                    Label::Retry
                }),
                other: label(Label::Cancel),
                ..page(ssid)
            }
        }
        Stage::NotSaved(ssid) => told(
            ssid,
            lang.connected_to(&ssid.to_string()).into(),
            label(Label::NetworkNotSaved),
        ),
        Stage::Unsupported(ssid) => told(
            ssid,
            label(Label::NetworkRefused),
            lang.unsupported(&ssid.to_string()).into(),
        ),
        Stage::ForgetFailed(ssid, error) => {
            let name = ssid.to_string();
            let (head, text) = match error {
                ForgetError::NotSaved => (Label::ForgetNotSaved, lang.forget_not_saved(&name)),
                ForgetError::Unavailable => (Label::NotForgotten, lang.not_forgotten(&name)),
            };
            told(ssid, label(head), text.into())
        }
        Stage::Detail(ssid) => {
            let current = state.current();
            let level = current.and_then(|c| c.level);
            let mut text = match current.and_then(|c| c.address) {
                Some(address) => lang.ip_address(&address),
                None => lang.label(Label::NoAddressYet).to_owned(),
            };
            let networks = state.wifi().and_then(|w| w.networks.as_ref());
            if networks.is_some_and(|n| n.iter().any(|n| n.ssid == *ssid && n.mixed)) {
                text.push('\n');
                text.push_str(lang.label(Label::SeveralProtections));
            }
            NetworkData {
                stage: NetworkStage::Detail,
                icon: level_icon(level.unwrap_or(Level::Good)),
                head: label(match level {
                    Some(Level::Good) => Label::SignalGood,
                    Some(Level::Fair) => Label::SignalFair,
                    Some(Level::Weak) => Label::SignalWeak,
                    None => Label::Connected,
                }),
                text: text.into(),
                other: label(Label::ForgetNetwork),
                ..page(ssid)
            }
        }
        Stage::Asking(ssid) => NetworkData {
            stage: NetworkStage::Asking,
            head: lang.forget_ask(&ssid.to_string()).into(),
            text: label(Label::ForgetNote),
            main: label(Label::Forget),
            other: label(Label::Cancel),
            ..page(ssid)
        },
    }
}

#[cfg(test)]
mod tests;
