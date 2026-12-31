//! The LMS controller: follows the server, keeps a Cometd session with it, and feeds the screen
//! with the connection, Now Playing and the cover; the volume the knob sets goes to the banner
//! and to LMS, and the screens' orders are performed one at a time, their pages beside them.

use std::future::pending;
use std::net::Ipv4Addr;
use std::pin::pin;
use std::time::Duration;

use futures_util::future::{Fuse, FusedFuture, abortable, join};
use futures_util::stream::FuturesUnordered;
use futures_util::{FutureExt, StreamExt};
use melosik_alarm::{Accepted, KnobOf, LocalAlarm, MIN_RING_VOLUME};
use melosik_core::{
    AlarmSpec, CURRENT_PLAYLIST, ConnectionState, CoverImages, CoverRef, ItemMenu, Lane, LmsAction,
    LmsAlarm, LmsAnswer, LmsFailure, LmsReply, LmsRequest, MENU_PAGE, Mac, MenuPage, NowPlaying,
    PlayMode, ServerAddress, ServerTarget, Ticket, UiUpdate,
};
use melosik_lms::{
    Backoff, Client, Latest, RpcError, Ticket as ReadTicket, Transport, TransportError,
};
use melosik_net::{CoverCache, CoverError, Download, LmsState, run_cometd};
use melosik_ui::queue_screen::ANSWER_LOST;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, timeout_at};
use unicode_normalization::{UnicodeNormalization, is_nfc};

use crate::alarm::TellAlarm;
use crate::art::ArtHandle;
use crate::commands::{Dropped, ToLms};
use crate::item_menus::{Asked, ItemMenus};
use crate::kept_pause::{Heard, KeptPause};
use crate::knob::{KNOB_HOLD, KNOB_STEP, Knob};
use crate::pages::Pages;
use crate::power::{AlarmPhase, POWER_HOLD, PowerOrder, Standby};
use crate::thumbs::Thumbs;
use crate::waveforms::{Source, Waveforms};

/// Where covers go: the art thread, or nowhere without a screen.
pub trait Covers {
    /// Side to ask LMS for; None when no cover would be shown, so none is fetched.
    fn side(&self) -> Option<u32>;
    /// Marked changed when [`Covers::side`] changes; None for a screen that never resizes.
    fn resizes(&self) -> Option<watch::Receiver<()>>;
    fn show(&self, images: CoverImages);
    /// The cover of the next track, kept ready for [`Covers::show`].
    fn ahead(&self, images: CoverImages);
    fn clear(&self);
}

impl Covers for ArtHandle {
    fn side(&self) -> Option<u32> {
        self.cover_side()
    }
    fn resizes(&self) -> Option<watch::Receiver<()>> {
        Some(self.side_changes())
    }
    fn show(&self, images: CoverImages) {
        self.request(images);
    }
    fn ahead(&self, images: CoverImages) {
        ArtHandle::ahead(self, images);
    }
    fn clear(&self) {
        ArtHandle::clear(self);
    }
}

impl<C: Covers> Covers for Option<C> {
    fn side(&self) -> Option<u32> {
        self.as_ref().and_then(C::side)
    }
    fn resizes(&self) -> Option<watch::Receiver<()>> {
        self.as_ref().and_then(C::resizes)
    }
    fn show(&self, images: CoverImages) {
        if let Some(c) = self {
            c.show(images);
        }
    }
    fn ahead(&self, images: CoverImages) {
        if let Some(c) = self {
            c.ahead(images);
        }
    }
    fn clear(&self) {
        if let Some(c) = self {
            c.clear();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
}

impl From<ServerAddress> for Server {
    fn from(address: ServerAddress) -> Self {
        Self {
            host: address.host,
            port: address.port,
        }
    }
}

pub struct Screen<C, P> {
    pub covers: C,
    pub cache: CoverCache,
    pub post: P,
    /// Knob notches.
    pub turns: mpsc::Receiver<i32>,
    pub commands: Commands,
    /// None without a screen.
    pub thumbs: Option<Thumbs>,
    /// None without a screen.
    pub waveforms: Option<Waveforms>,
    pub alarm: TellAlarm,
    pub standby: Standby,
    pub kept: KeptPause,
    pub knob: Knob,
}

/// The screens' requests, and those LMS works on: whoever drops the session answers these.
pub struct Commands {
    rx: mpsc::Receiver<ToLms>,
    in_flight: Option<Ticket>,
    /// The durations being read: beside the other requests, which never wait for them.
    durations: Option<Ticket>,
    /// The item menu being read, beside the others too: LMS can take a minute to give one.
    menus: ItemMenus,
    pages: Pages,
    dropped: watch::Receiver<Dropped>,
    /// A request queued longer than this is answered `Expired` instead of performed: taps
    /// made while LMS was stalled would otherwise all replay once it answers again.
    expiry: Duration,
}

impl Commands {
    pub fn new(rx: mpsc::Receiver<ToLms>, expiry: Duration) -> Self {
        Self {
            rx,
            in_flight: None,
            durations: None,
            menus: ItemMenus::default(),
            pages: Pages::default(),
            dropped: watch::channel(Dropped::default()).1,
            expiry,
        }
    }

    /// `dropped`: see [`crate::commands::CommandQueue::with_dropped`].
    pub fn dropping(self, dropped: watch::Receiver<Dropped>) -> Self {
        Self { dropped, ..self }
    }

    /// Only what reads for a screen: a command asked before the screen was left still counts.
    fn is_dropped(&self, request: &LmsRequest) -> bool {
        (is_page(&request.action) || matches!(request.action, LmsAction::ItemMenu(_)))
            && is_left(&self.dropped.borrow(), request.ticket)
    }

    /// Gives up what a screen left no longer waits for. To call before an answer is posted as
    /// well: it may be ready in the same turn of the loop as the news that its screen was left.
    fn leave(&mut self) {
        let dropped = self.dropped.borrow_and_update();
        self.menus.leave(|ticket| is_left(&dropped, ticket));
        self.pages.leave(|ticket| is_left(&dropped, ticket));
    }

    /// Answers at once a request that cannot reach LMS; a reconnect has nothing to cut short.
    fn refuse(command: ToLms, post: &impl Fn(UiUpdate)) {
        match command {
            ToLms::Perform(request, _) => post(not_connected(request.ticket)),
            ToLms::Reconnect => tracing::debug!("lms: not waiting to reconnect, retry ignored"),
            ToLms::Toggle(_) => tracing::debug!("lms: not connected, press dropped"),
        }
    }

    /// Answers the command in flight, which LMS may have performed, and returns its ticket.
    fn abandon(&mut self, post: &impl Fn(UiUpdate)) -> Option<Ticket> {
        self.leave();
        let reads = self.durations.take().into_iter().chain(self.menus.clear());
        for ticket in reads.chain(self.pages.clear()) {
            post(not_connected(ticket));
        }
        let ticket = self.in_flight.take()?;
        // Not `NotConnected`, which the screens read as never sent.
        post(failed(ticket, LmsFailure::Failed(CUT.into())));
        Some(ticket)
    }
}

/// Why the command in flight failed when its session was given up.
const CUT: &str = "the connection was given up before LMS answered";

/// A page of a list, which changes nothing in LMS: no order waits for it.
fn is_page(action: &LmsAction) -> bool {
    match action {
        LmsAction::RootMenu { .. } | LmsAction::Found { .. } | LmsAction::QueuePage { .. } => true,
        LmsAction::Menu { command, .. } => command.paged,
        _ => false,
    }
}

fn is_left(dropped: &Dropped, ticket: Ticket) -> bool {
    dropped
        .get(&ticket.lane)
        .is_some_and(|last| ticket.seq <= *last)
}

fn not_connected(ticket: Ticket) -> UiUpdate {
    failed(ticket, LmsFailure::NotConnected)
}

fn failed(ticket: Ticket, why: LmsFailure) -> UiUpdate {
    UiUpdate::Answer(LmsAnswer {
        ticket,
        result: Err(why),
    })
}

/// The ticket of what no screen asked: a screen numbers its own from 1.
const NOBODY: Ticket = Ticket {
    lane: Lane::Transport,
    seq: 0,
};

/// First and longest wait before a failed status read is asked again on a live connection.
const REREAD: (Duration, Duration) = (Duration::from_millis(500), Duration::from_secs(5));

/// Why a session gave up its server.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// The Cometd state is gone: nothing left to follow.
    Closed,
    /// Asked while waiting to reconnect: start over with a fresh backoff.
    Reconnect,
}

/// The server to follow: the one the target names, else the one the player joined.
struct Followed {
    target: watch::Receiver<ServerTarget>,
    joined: watch::Receiver<Option<Ipv4Addr>>,
    /// HTTP port of a server the player joined by itself.
    port: u16,
    /// Nobody can choose a server any more.
    fixed: bool,
}

impl Followed {
    fn now(&mut self) -> Option<Server> {
        let named = self.target.borrow_and_update().address.clone();
        let joined = *self.joined.borrow_and_update();
        named.map(Server::from).or_else(|| self.at(joined))
    }

    fn at(&self, ip: Option<Ipv4Addr>) -> Option<Server> {
        ip.map(|ip| Server {
            host: ip.to_string(),
            port: self.port,
        })
    }

    /// The next server that is not `current`: a server only lost keeps its session. None once
    /// the player is gone.
    async fn next(&mut self, current: Option<&Server>) -> Option<Server> {
        loop {
            // The player leaves the old server after the target has changed: the server it says
            // it joined before that is taken first, the target has the last word.
            let next = tokio::select! {
                biased;
                changed = self.joined.changed() => {
                    changed.ok()?;
                    let ip = *self.joined.borrow_and_update();
                    if self.target.borrow().address.is_some() {
                        continue;
                    }
                    self.at(ip)
                }
                changed = self.target.changed(), if !self.fixed => {
                    if changed.is_err() {
                        self.fixed = true;
                        continue;
                    }
                    let target = self.target.borrow_and_update().clone();
                    target.address.map(Server::from).or_else(|| self.at(target.answered))
                }
            };
            if next.is_some() && next.as_ref() != current {
                return next;
            }
        }
    }
}

/// Follows the server `target` names, else the server the player joined. A lost server keeps
/// its session, which retries on its own; only a different server replaces it, and nothing of
/// the old one stays on screen. `connect` gives the command transport and the Cometd one,
/// whose timeout must outlast the Cometd hold.
pub async fn follow<T, F, C, P>(
    target: watch::Receiver<ServerTarget>,
    joined: watch::Receiver<Option<Ipv4Addr>>,
    port: u16,
    connect: F,
    player: Mac,
    mut screen: Screen<C, P>,
) where
    T: Transport + Download,
    F: Fn(&Server) -> (T, T),
    C: Covers,
    P: Fn(UiUpdate),
{
    if let Err(e) = screen.cache.clean().await {
        tracing::warn!("cover cache: cannot clean: {e}");
    }
    let mut followed = Followed {
        target,
        joined,
        port,
        fixed: false,
    };
    let mut server = followed.now();
    let mut no_network = false;
    let whichever = screen.alarm.clone();
    loop {
        let Some(current) = server.clone() else {
            // A notch left in the queue would count as soon as the next server tells its
            // volume.
            tokio::select! {
                next = followed.next(None) => {
                    if next.is_none() {
                        return;
                    }
                    server = next;
                }
                Some(_) = screen.turns.recv() => tracing::debug!("lms: no server, knob notch dropped"),
                Some(command) = screen.commands.rx.recv() => Commands::refuse(command, &screen.post),
                () = screen.standby.changed() => {}
            }
            continue;
        };
        tracing::info!(host = current.host, port = current.port, "lms: following");
        // Some covers are named after a track number, which is another track on another server.
        // Checked at each session: the server may have changed while the power was off.
        let owner = format!("{}:{}", current.host, current.port);
        if let Err(e) = screen.cache.belong_to(&owner).await {
            tracing::warn!("cover cache: cannot change server: {e}");
        }
        let (rpc, cometd) = connect(&current);
        // A known missing route stays on screen while the next session tries again.
        let (state_tx, state) = watch::channel(LmsState {
            no_network,
            ..LmsState::default()
        });
        let seen = state_tx.subscribe();
        // A host given by name has no address to say before the player joins it.
        let from = current.host.parse().ok();
        screen.alarm = match from.or_else(|| followed.target.borrow().answered) {
            Some(ip) => whichever.of(ip),
            None => whichever.clone(),
        };
        let alarm = screen.alarm.clone();
        let told = |a| alarm.server_alarm(a);
        let mut moved = false;
        // The old server gets no command queued before the change.
        let carry_on = tokio::select! {
            biased;
            next = another(&mut followed, &current) => {
                server = Some(next);
                moved = true;
                true
            }
            () = run_cometd(cometd, player, Backoff::default(), state_tx, told) => false,
            end = session(Client::new(rpc, player), state, &mut screen) => end == End::Reconnect,
        };
        no_network = seen.borrow().no_network;
        screen.standby.left();
        if let Some(Lane::Alarms | Lane::AlarmDefault) =
            screen.commands.abandon(&screen.post).map(|t| t.lane)
        {
            screen.alarm.resync();
        }
        // The next server may not have the track, and a new session says it again if it does.
        if let Some(waveforms) = &screen.waveforms {
            waveforms.current(None, false);
        }
        if moved {
            screen.alarm.server_alarm(None);
            screen.leave();
        }
        if !carry_on {
            return;
        }
    }
}

/// Tells the alarm that this volume goes to LMS for the music.
fn chose(alarm: &TellAlarm, owed: Option<u8>, level: u8) {
    match owed {
        Some(_) => alarm.chosen(level),
        None => alarm.volume_chosen(level),
    }
}

async fn another(followed: &mut Followed, current: &Server) -> Server {
    match followed.next(Some(current)).await {
        Some(next) => next,
        None => pending().await,
    }
}

impl<C: Covers, P: Fn(UiUpdate)> Screen<C, P> {
    /// Drops what the screen shows or has queued for a server that is replaced.
    fn leave(&mut self) {
        while self.turns.try_recv().is_ok() {}
        while let Ok(command) = self.commands.rx.try_recv() {
            Commands::refuse(command, &self.post);
        }
        (self.post)(UiUpdate::ServerChanged);
        (self.post)(UiUpdate::NowPlaying(NowPlaying::default()));
        self.covers.clear();
        if let Some(thumbs) = &self.thumbs {
            thumbs.forget();
        }
        self.kept.forget();
        self.knob.forget();
    }
}

/// Feeds the screen from one server's Cometd state until that state ends or a reconnect is
/// asked while waiting for one.
pub(crate) async fn session<T, C, P>(
    rpc: Client<T>,
    mut state: watch::Receiver<LmsState>,
    screen: &mut Screen<C, P>,
) -> End
where
    T: Transport + Download,
    C: Covers,
    P: Fn(UiUpdate),
{
    let Screen {
        covers,
        cache,
        post,
        turns,
        commands,
        thumbs,
        alarm,
        waveforms,
        standby,
        kept,
        knob,
    } = screen;
    let waveforms = waveforms.as_ref();
    let mut read = pin!(Fuse::terminated());
    let mut again = pin!(Fuse::terminated());
    let mut retries = Backoff::new(REREAD.0, REREAD.1);
    // One order at a time keeps them in the order they were asked.
    let mut perform = pin!(Fuse::terminated());
    let mut durations = pin!(Fuse::terminated());
    let mut menu = pin!(Fuse::terminated());
    let mut pages = FuturesUnordered::new();
    let mut cover = pin!(Fuse::terminated());
    let mut ahead = pin!(Fuse::terminated());
    let mut volume = pin!(Fuse::terminated());
    let mut hold = pin!(Fuse::terminated());
    let mut powering = pin!(Fuse::terminated());
    let mut waking = pin!(Fuse::terminated());
    let mut power_hold = pin!(Fuse::terminated());
    let mut pausing = pin!(Fuse::terminated());
    // The last session may have ended with a command in flight.
    standby.left();
    kept.left();
    knob.lost();
    let mut serving = pin!(
        join(
            async {
                if let Some(thumbs) = thumbs {
                    thumbs.serve(cache, rpc.transport()).await;
                }
            },
            async {
                if let Some(waveforms) = waveforms {
                    waveforms.serve(rpc.transport()).await;
                }
            },
        )
        .fuse()
    );
    let mut latest = Latest::default();
    let mut last = LmsState::default();
    // The screen still shows what the previous server's session posted.
    let mut first = true;
    // None until the first track is known, so that the first one always sets the cover.
    let mut shown: Option<Option<CoverRef>> = None;
    // The side the current cover was last asked at, and whether it is on screen: a failed ask
    // after a resize keeps it there, rescaled by the art thread.
    let mut asked: Option<u32> = None;
    let mut on_screen = false;
    // The cover of the next track, None when it is the one shown.
    let mut next: Option<CoverRef> = None;
    let mut resizes = covers.resizes();
    // What LMS last told, and when: the screen may show it paused before LMS says so.
    let mut heard: Option<(NowPlaying, Instant)> = None;
    let mut shown_paused = kept.is_kept();
    loop {
        // First: every way through the loop may leave a volume to send.
        if volume.is_terminated()
            && connected(&last.connection)
            && let Some(level) = knob.to_send()
        {
            let sequence = knob.sequence_of(level);
            volume.set(set_volume(&rpc, level, sequence).fuse());
            if hold.is_terminated() {
                // Long after its notch: the volume of a ring may be set just before this one.
                if alarm.knob() == KnobOf::Music {
                    chose(alarm, alarm.volume_owed(), level);
                }
                hold.set(tokio::time::sleep(KNOB_HOLD).fuse());
            }
        }
        let mut reread = false;
        // `fresh` comes from a read this session asked for.
        let mut answered = false;
        let fresh: Option<NowPlaying> = tokio::select! {
            changed = state.changed() => {
                if changed.is_err() {
                    return End::Closed;
                }
                let now = state.borrow_and_update().clone();
                if first || now.connection != last.connection {
                    post(UiUpdate::Connection(now.connection.clone()));
                    reread = connected(&now.connection) && !connected(&last.connection);
                    if reread {
                        // What was turned without LMS waits for the volume it tells first.
                        knob.rest();
                        hold.set(Fuse::terminated());
                        standby.power.lost();
                    }
                    if !connected(&now.connection) {
                        knob.lost();
                        volume.set(Fuse::terminated());
                        hold.set(Fuse::terminated());
                        standby.power.lost();
                        powering.set(Fuse::terminated());
                        power_hold.set(Fuse::terminated());
                        again.set(Fuse::terminated());
                        retries.success();
                    }
                    standby.show();
                }
                if first || now.no_network != last.no_network {
                    post(UiUpdate::Network(!now.no_network));
                }
                first = false;
                if now.track_error != last.track_error {
                    let title = now.track_error.as_ref().and_then(|e| e.title.clone());
                    post(UiUpdate::TrackError {
                        title: title.map(|t| t.nfc().collect()),
                    });
                }
                let fresh = now.now_playing.clone().filter(|np| last.now_playing.as_ref() != Some(np));
                last = now;
                fresh
            }
            (ticket, result) = &mut read => match result {
                Ok(np) if latest.accepts(ticket) => {
                    answered = true;
                    Some(np)
                }
                Ok(np) => {
                    tracing::debug!("lms: status read older than the last event, dropped");
                    // Still asked after the failure: waiting for a newer one would leave
                    // the knob dead for as long as LMS keeps pushing. The event that
                    // overtook it may hold a newer volume, so one more read follows.
                    if knob.doubted() {
                        if np.volume.is_some() {
                            knob.confirmed();
                            if let Some(level) = knob.told_by(&np) {
                                post(UiUpdate::Volume(level));
                            }
                        }
                        reread = true;
                    }
                    kept.heard(&np, Heard::Overtaken);
                    reread |= kept.is_doubted();
                    None
                }
                Err(e) => {
                    if connected(&last.connection)
                        && (latest.accepts(ticket) || knob.doubted() || kept.is_doubted())
                    {
                        again.set(tokio::time::sleep(retries.failure()).fuse());
                    }
                    if retries.failures() <= 1 {
                        tracing::warn!("lms: status: {e}");
                    } else {
                        tracing::debug!("lms: status, asked again: {e}");
                    }
                    None
                }
            },
            () = &mut again => {
                reread = true;
                None
            }
            (key, result) = &mut cover => {
                match result {
                    Ok(images) => {
                        tracing::debug!(cover = ?key, "cover: fetched");
                        covers.show(images);
                        on_screen = true;
                    }
                    Err(e) => {
                        tracing::warn!(cover = ?key, "cover: {e}");
                        if !on_screen {
                            covers.clear();
                        }
                    }
                }
                None
            }
            // One file read at a time, the current cover first: each may hold 8 MiB.
            (key, result) = &mut ahead, if cover.is_terminated() => {
                match result {
                    Ok(images) => {
                        tracing::debug!(cover = ?key, "cover: next one fetched");
                        covers.ahead(images);
                    }
                    // Asked again when its track starts.
                    Err(e) => tracing::debug!(cover = ?key, "cover: next one: {e}"),
                }
                None
            }
            () = resized(&mut resizes) => {
                if let (Some(Some(key)), Some(side)) = (&shown, covers.side())
                    && asked != Some(side)
                {
                    tracing::debug!(cover = ?key, side, "cover: asked again at the new side");
                    asked = Some(side);
                    cover.set(fetch(cache, rpc.transport(), key.clone(), side).fuse());
                }
                if let (Some(key), Some(side)) = (&next, covers.side()) {
                    ahead.set(fetch_ahead(cache, rpc.transport(), key.clone(), side).fuse());
                }
                None
            }
            _ = &mut serving => None,
            Some(notches) = turns.recv() => {
                let of = alarm.knob();
                knob.belongs(of);
                let rings = of == KnobOf::ServerRing;
                let owed = alarm.volume_owed();
                let level = match of {
                    KnobOf::Music => knob.turn_music(notches, owed),
                    KnobOf::ServerRing => knob.turn_ring(notches, alarm.volume_on_its_way()),
                    KnobOf::Ring => None,
                };
                // The alarm knows the level of a ring, and turns one the server went silent on.
                if level.is_none() && of != KnobOf::Music {
                    alarm.turns.add(notches.saturating_mul(KNOB_STEP));
                }
                if let Some(level) = level {
                    knob.hear(Instant::now());
                    // Under it, the notch moved nothing. Told before the server takes it: the
                    // sound of the next ring may not be the server's.
                    if rings && level >= MIN_RING_VOLUME {
                        alarm.turned(level);
                    }
                    if of == KnobOf::Music {
                        chose(alarm, owed, level);
                    }
                    post(UiUpdate::Volume(level));
                    hold.set(tokio::time::sleep(KNOB_HOLD).fuse());
                } else if of != KnobOf::Ring {
                    tracing::debug!("lms: volume not known");
                    reread = connected(&last.connection) && read.is_terminated();
                }
                None
            }
            result = &mut volume => {
                match result {
                    // A status asked before the change may carry the volume from before.
                    Ok(()) => {
                        knob.answered();
                        reread = !read.is_terminated();
                    }
                    // Sent again once the hold is over: at once, a server that refuses would
                    // be asked in a loop.
                    Err(e) if knob.is_kept() => tracing::warn!("lms: volume: {e}, kept"),
                    Err(e) => {
                        tracing::warn!("lms: volume: {e}");
                        knob.failed();
                        hold.set(Fuse::terminated());
                        reread = true;
                    }
                }
                None
            }
            () = &mut hold => {
                if volume.is_terminated() {
                    knob.rest();
                } else {
                    tracing::warn!("lms: volume: no answer, given up");
                    volume.set(Fuse::terminated());
                    knob.failed();
                }
                // LMS pushes no status for a volume set back to what it last pushed.
                reread = connected(&last.connection);
                None
            }
            () = knob.expiry() => {
                knob.expired();
                None
            }
            () = standby.changed() => None,
            result = &mut powering => {
                // The alarm counts from here: LMS may have been slow to run it.
                alarm.power_asked();
                match result {
                    Ok(_) => {
                        standby.power.answered(true);
                        power_hold.set(tokio::time::sleep(POWER_HOLD).fuse());
                    }
                    Err(e) => {
                        tracing::warn!("lms: power: {e}");
                        standby.power.answered(false);
                        reread = true;
                    }
                }
                None
            }
            () = &mut power_hold => {
                // LMS pushes no status for a power it already had.
                reread = standby.power.rest();
                None
            }
            (request, asked, woken) = &mut waking => {
                alarm.power_asked();
                if standby.power.woken(Result::is_ok(&woken)) {
                    power_hold.set(tokio::time::sleep(POWER_HOLD).fuse());
                    standby.show();
                } else if woken.is_err() {
                    // A touch may have shown the power on, counting on it.
                    reread = true;
                }
                perform.set(ask(alarm, &rpc, request, asked, woken).fuse());
                None
            }
            (ticket, after, result) = &mut perform => {
                commands.in_flight = None;
                // The music may have turned the power on: the next press needs it at once.
                reread = standby.power.music_ended() && result.is_ok();
                standby.show();
                if let Err(e) = &result {
                    tracing::warn!(?ticket, "lms: command: {e}");
                }
                match after {
                    // LMS pushes no status for a seek: without a read the bar keeps counting
                    // from the old position until the next event, maybe the end of the track.
                    After::Reread => {
                        reread = true;
                    }
                    After::Deleted(id) => alarm.deleted(id),
                    After::Accepted(accepted) => alarm.accepted(accepted),
                    After::Nothing => {}
                }
                post(UiUpdate::Answer(LmsAnswer { ticket, result }));
                None
            }
            (ticket, _, result) = &mut pausing => {
                commands.in_flight = None;
                if let Err(e) = &result {
                    tracing::warn!(?ticket, "lms: pause: {e}");
                }
                kept.answered(result.is_ok());
                reread = kept.is_doubted() && connected(&last.connection);
                post(UiUpdate::Answer(LmsAnswer { ticket, result }));
                None
            }
            () = kept.expired() => None,
            (ticket, _, result) = &mut durations => {
                commands.durations = None;
                if let Err(e) = &result {
                    tracing::debug!(?ticket, "lms: durations: {e}");
                }
                post(UiUpdate::Answer(LmsAnswer { ticket, result }));
                None
            }
            (_, _, result) = &mut menu => {
                if let Err(e) = &result {
                    tracing::warn!("lms: item menu: {e}");
                }
                if let Some(ticket) = commands.menus.answered() {
                    post(UiUpdate::Answer(LmsAnswer { ticket, result }));
                }
                if let Some(request) = commands.menus.next_turn() {
                    menu.set(run(&rpc, request, Instant::now(), Ok(())).fuse());
                }
                None
            }
            Some(page) = pages.next() => {
                commands.leave();
                // One given up ends too, without a result.
                if let Ok((ticket, _, result)) = page
                    && commands.pages.answered(ticket)
                {
                    if let Err(e) = &result {
                        tracing::warn!(?ticket, "lms: page: {e}");
                    }
                    post(UiUpdate::Answer(LmsAnswer { ticket, result }));
                }
                None
            }
            Ok(()) = commands.dropped.changed() => {
                commands.leave();
                None
            }
            // Not connected, the queue is drained and answered at once rather than kept. Whether
            // LMS took a pause is known before the next command: the answer to `Play` depends on
            // it. A page waits for the order before it too, whose effect it must show.
            Some(command) = commands.rx.recv(), if (waking.is_terminated()
                && perform.is_terminated()
                && powering.is_terminated()
                && pausing.is_terminated()
                && !(kept.is_doubted() && !read.is_terminated()))
                || !connected(&last.connection) =>
            {
                let command = match command {
                    ToLms::Toggle(asked) if connected(&last.connection) => {
                        let shown = heard
                            .as_ref()
                            .map(|(np, _)| displayed(np, kept.is_kept(), Duration::ZERO).mode);
                        let action = LmsAction::toggle(shown);
                        ToLms::Perform(LmsRequest { ticket: NOBODY, action }, asked)
                    }
                    command => command,
                };
                match command {
                    ToLms::Perform(request, _) if commands.is_dropped(&request) => {
                        tracing::debug!(ticket = ?request.ticket, "lms: left before its request was sent");
                    }
                    ToLms::Perform(mut request, asked) if connected(&last.connection) => {
                        if asked.elapsed() > commands.expiry {
                            tracing::debug!(ticket = ?request.ticket, "lms: command waited too long, dropped");
                            post(failed(request.ticket, LmsFailure::Expired));
                        } else if matches!(request.ticket.lane, Lane::Alarms | Lane::AlarmDefault)
                            && !alarm.takes_alarms()
                        {
                            tracing::debug!(ticket = ?request.ticket, "lms: not the server of these alarms");
                            post(not_connected(request.ticket));
                        } else if request.ticket.lane == Lane::Durations {
                            // Another list is shown: how long the one before plays is nothing to it.
                            if let Some(left) = commands.durations.replace(request.ticket) {
                                post(failed(left, LmsFailure::Expired));
                            }
                            durations.set(run(&rpc, request, asked, Ok(())).fuse());
                        } else if request.ticket.lane == Lane::ItemMenu {
                            let Asked { send, given_up } = commands.menus.ask(request);
                            for left in given_up {
                                post(failed(left, LmsFailure::Expired));
                            }
                            if let Some(request) = send {
                                menu.set(run(&rpc, request, asked, Ok(())).fuse());
                            }
                        } else if is_page(&request.action) {
                            tracing::debug!(ticket = ?request.ticket, action = logged(&request.action), "lms: page");
                            let ticket = request.ticket;
                            let (page, handle) = abortable(run(&rpc, request, asked, Ok(())));
                            commands.leave();
                            if let Some(left) = commands.pages.sent(ticket, handle) {
                                post(failed(left, LmsFailure::Expired));
                            }
                            pages.push(page);
                        } else if request.action == LmsAction::Pause {
                            kept.asked(request.ticket, Instant::now());
                        } else if request.action == LmsAction::Play
                            && kept.undone()
                            && !standby.wakes_first()
                        {
                            alarm.asked();
                            let result = Ok(LmsReply::Done);
                            let ticket = request.ticket;
                            post(UiUpdate::Answer(LmsAnswer { ticket, result }));
                        } else {
                            tracing::debug!(ticket = ?request.ticket, action = logged(&request.action), "lms: command");
                            commands.in_flight = Some(request.ticket);
                            keep_id(&mut request.action, |id| alarm.keeps_id(id));
                            let wake = standby.wakes_first() && needs_power(&request.action);
                            if request.action.may_play() {
                                kept.forget();
                                alarm.asked();
                                standby.power.music_sent(wake);
                                standby.show();
                            }
                            if wake {
                                alarm.power_asked();
                                waking.set(wake_for(&rpc, request, asked).fuse());
                            } else {
                                perform.set(ask(alarm, &rpc, request, asked, Ok(())).fuse());
                            }
                        }
                    }
                    ToLms::Reconnect if matches!(last.connection, ConnectionState::Retrying { .. }) => {
                        tracing::info!("lms: reconnecting now");
                        return End::Reconnect;
                    }
                    command => Commands::refuse(command, &*post),
                }
                None
            }
        };
        if reread {
            again.set(Fuse::terminated());
            read.set(now_playing(&rpc, latest.begin()).fuse());
        }
        knob.belongs(alarm.knob());
        if let Some(np) = &fresh
            && connected(&last.connection)
        {
            standby.power.playing(np.mode == PlayMode::Play);
            if let Some(on) = np.power {
                standby.power.told(on);
            }
            standby.show();
            kept.heard(np, if answered { Heard::Read } else { Heard::Event });
        }
        if standby.phase() == AlarmPhase::Rings
            && let Some(ticket) = kept.rings()
        {
            let result = Ok(LmsReply::Done);
            post(UiUpdate::Answer(LmsAnswer { ticket, result }));
        }
        if connected(&last.connection)
            && pausing.is_terminated()
            && perform.is_terminated()
            && waking.is_terminated()
            && let Some(ticket) = kept.to_send(Instant::now())
        {
            tracing::debug!(?ticket, "lms: pause");
            commands.in_flight = Some(ticket);
            let request = LmsRequest {
                ticket,
                action: LmsAction::Pause,
            };
            pausing.set(run(&rpc, request, Instant::now(), Ok(())).fuse());
        }
        if connected(&last.connection)
            && powering.is_terminated()
            && let Some(order) = standby.to_send()
        {
            tracing::debug!(?order, "lms: power");
            kept.forget();
            alarm.power_asked();
            if order == PowerOrder::On {
                alarm.asked();
            }
            power_hold.set(Fuse::terminated());
            powering.set(set_power(&rpc, order).fuse());
        }
        if shown_paused != kept.is_kept() {
            shown_paused = kept.is_kept();
            if let Some((np, at)) = &heard
                && fresh.is_none()
            {
                post(UiUpdate::NowPlaying(displayed(
                    np,
                    kept.is_kept(),
                    at.elapsed(),
                )));
            }
        }
        let Some(mut np) = fresh else { continue };
        // Whatever a read in flight brings back is older than this.
        latest.cancel();
        again.set(Fuse::terminated());
        retries.success();
        let want = np.track.as_ref().and_then(|t| t.cover.clone());
        let after = np.next_cover.clone().filter(|c| want.as_ref() != Some(c));
        composed(&mut np);
        let source = np.track.as_ref().and_then(Source::of);
        let playing = np.mode != PlayMode::Stop;
        post(UiUpdate::NowPlaying(displayed(
            &np,
            kept.is_kept(),
            Duration::ZERO,
        )));
        if connected(&last.connection) {
            if np.volume.is_some() {
                if answered {
                    knob.confirmed();
                }
                if let Some(level) = knob.told_by(&np) {
                    post(UiUpdate::Volume(level));
                }
            } else {
                // The player has no volume setting, or no longer has one.
                knob.forget();
                volume.set(Fuse::terminated());
                hold.set(Fuse::terminated());
            }
        }
        heard = Some((np, Instant::now()));
        // A doubt must end: a read is in flight, or one is asked.
        if (knob.doubted() || kept.is_doubted()) && read.is_terminated() {
            read.set(now_playing(&rpc, latest.begin()).fuse());
        }
        if let Some(waveforms) = waveforms {
            waveforms.current(source, playing);
        }
        if next != after || shown.as_ref() != Some(&want) {
            ahead.set(match (&after, covers.side()) {
                (Some(key), Some(side)) => {
                    fetch_ahead(cache, rpc.transport(), key.clone(), side).fuse()
                }
                _ => Fuse::terminated(),
            });
            next = after;
        }
        if shown.as_ref() == Some(&want) {
            continue;
        }
        shown = Some(want.clone());
        cover.set(Fuse::terminated());
        on_screen = false;
        asked = None;
        match (want, covers.side()) {
            (Some(key), Some(side)) => {
                asked = Some(side);
                cover.set(fetch(cache, rpc.transport(), key, side).fuse());
            }
            (Some(_), None) => {}
            (None, _) => covers.clear(),
        }
    }
}

fn connected(c: &ConnectionState) -> bool {
    matches!(c, ConnectionState::Connected { .. })
}

/// Pending forever once the screen is gone or never resizes.
async fn resized(resizes: &mut Option<watch::Receiver<()>>) {
    if let Some(rx) = resizes
        && rx.changed().await.is_ok()
    {
        return;
    }
    *resizes = None;
    pending().await
}

/// What the log keeps of a request: a parameter may hold words a person typed, and LMS copies
/// those of a search into every row it gives.
fn logged(action: &LmsAction) -> String {
    match action {
        LmsAction::Menu { command, .. } => {
            format!("Menu {}", command.cmd.first().map_or("", String::as_str))
        }
        LmsAction::PlayShuffled(_)
        | LmsAction::ItemMenu(_)
        | LmsAction::Durations { .. }
        | LmsAction::QueueSave { .. }
        | LmsAction::Rename(_) => {
            let mut name = format!("{action:?}");
            name.truncate(name.find([' ', '(']).unwrap_or(name.len()));
            name
        }
        _ => format!("{action:?}"),
    }
}

/// Tags may be in NFD while the embedded glyphs only hold precomposed accents. Done here
/// rather than on the UI thread; a string already composed keeps its buffer.
fn composed(now: &mut NowPlaying) {
    compose(&mut now.player_name);
    if let Some(track) = &mut now.track {
        compose(&mut track.title);
        compose(&mut track.artist);
        compose(&mut track.album);
    }
}

/// Browse text is shown as the server sends it, file names included. A plugin may ignore the
/// count it was given: what no row can show is not kept, nor composed.
fn composed_menu(page: &mut MenuPage) {
    page.items.truncate(MENU_PAGE as usize);
    if let Some(title) = &mut page.title {
        compose(title);
    }
    for item in &mut page.items {
        compose(&mut item.text);
        if let Some(title) = item.input.as_mut().and_then(|i| i.title.as_mut()) {
            compose(title);
        }
    }
}

fn composed_item_menu(menu: &mut ItemMenu) {
    if let Some(title) = &mut menu.title {
        compose(title);
    }
    for entry in &mut menu.entries {
        compose(&mut entry.text);
    }
}

fn compose(s: &mut String) {
    if !is_nfc(s) {
        *s = s.nfc().collect();
    }
}

async fn now_playing<T: Transport>(
    rpc: &Client<T>,
    ticket: ReadTicket,
) -> (ReadTicket, Result<NowPlaying, RpcError>) {
    (ticket, rpc.now_playing().await)
}

async fn fetch<T: Transport>(
    cache: &CoverCache,
    transport: &T,
    cover: CoverRef,
    size: u32,
) -> (CoverRef, Result<CoverImages, CoverError>) {
    let result = cache.fetch(transport, &cover, size).await;
    let images = result.map(|bytes| CoverImages {
        cover: cover.clone(),
        size,
        bytes,
    });
    (cover, images)
}

/// How long a track has been current before the cover of the next one is asked: past the fade
/// to it, and past the next press of someone who skips tracks.
const AHEAD_AFTER: Duration = Duration::from_secs(3);

async fn fetch_ahead<T: Transport>(
    cache: &CoverCache,
    transport: &T,
    cover: CoverRef,
    size: u32,
) -> (CoverRef, Result<CoverImages, CoverError>) {
    tokio::time::sleep(AHEAD_AFTER).await;
    fetch(cache, transport, cover, size).await
}

/// What a command that LMS accepted, even in part, leaves to do here.
enum After {
    Nothing,
    /// A seek is the one change LMS sends no event for.
    Reread,
    Deleted(String),
    Accepted(Accepted),
}

fn after(action: LmsAction, result: &Result<LmsReply, RpcError>) -> After {
    let accepted = |id: &str, mut spec: AlarmSpec, replaces, turned_on| {
        spec.url.take_if(|url| url == CURRENT_PLAYLIST);
        let alarm = LmsAlarm {
            id: id.to_owned(),
            station: spec.picked.take(),
            spec,
        };
        After::Accepted(Accepted {
            alarm: LocalAlarm::from(&alarm),
            replaces,
            turned_on,
        })
    };
    match (action, result) {
        (LmsAction::Seek(_), Ok(_)) => After::Reread,
        (LmsAction::AlarmDelete { id }, Ok(_)) => After::Deleted(id),
        (LmsAction::AlarmAdd(spec), Ok(LmsReply::AlarmId(id))) => {
            let on = spec.enabled;
            accepted(id, spec, Vec::new(), on)
        }
        (LmsAction::AlarmTurnOn { id, spec }, Ok(_)) => accepted(&id, spec, Vec::new(), true),
        (LmsAction::AlarmUpdate { id, spec }, Ok(_)) => accepted(&id, spec, Vec::new(), false),
        (
            LmsAction::AlarmAdd(spec) | LmsAction::AlarmTurnOn { spec, .. },
            Err(RpcError::AlarmsLeftOff { id, .. }),
        ) => accepted(id, spec, Vec::new(), false),
        (
            LmsAction::AlarmReplace {
                id,
                copy,
                mut spec,
                default,
                keep,
            },
            Ok(LmsReply::AlarmId(new)),
        ) => {
            // An alarm LMS already had got the value of the default, a new one follows it.
            if *new == id || copy.as_ref() == Some(new) {
                spec.volume = spec.volume.or(default);
            }
            let mut replaces = Vec::from_iter(copy);
            if !keep {
                replaces.push(id);
            }
            replaces.retain(|gone| gone != new);
            accepted(new, spec, replaces, false)
        }
        // The delete failed: LMS has both.
        (
            LmsAction::AlarmReplace {
                id,
                copy,
                mut spec,
                default,
                keep,
            },
            Err(RpcError::AlarmLeft { copy: left, .. }),
        ) => {
            if keep || copy.as_ref() == Some(left) {
                spec.volume = spec.volume.or(default);
            }
            accepted(if keep { &id } else { left }, spec, Vec::new(), false)
        }
        _ => After::Nothing,
    }
}

/// An alarm that rings, is snoozed or is about to ring here is not replaced: LMS and the local
/// alarm both know the current ring by its id.
fn keep_id(action: &mut LmsAction, kept: impl Fn(&str) -> bool) {
    if let LmsAction::AlarmReplace { id, keep, .. } = action {
        *keep = kept(id);
    }
}

/// The alarms LMS has that `action` changes or deletes.
fn changed_alarms(action: &LmsAction) -> Vec<String> {
    match action {
        LmsAction::AlarmUpdate { id, .. }
        | LmsAction::AlarmTurnOn { id, .. }
        | LmsAction::AlarmDelete { id } => vec![id.clone()],
        LmsAction::AlarmReplace { id, copy, .. } => copy.iter().chain([id]).cloned().collect(),
        _ => Vec::new(),
    }
}

/// What LMS told `since`, with the pause it has not taken yet.
fn displayed(np: &NowPlaying, kept: bool, since: Duration) -> NowPlaying {
    let mut np = np.clone();
    if np.mode == PlayMode::Play {
        if !np.waiting {
            np.elapsed += since;
        }
        if kept {
            np.mode = PlayMode::Pause;
        }
    }
    np
}

/// With the power off, LMS would play the track again from its beginning: docs/software/lms.md,
/// "Power".
fn needs_power(action: &LmsAction) -> bool {
    matches!(action, LmsAction::Play)
}

async fn set_power<T: Transport>(rpc: &Client<T>, order: PowerOrder) -> Result<(), RpcError> {
    match order {
        PowerOrder::Off => rpc.power(false).await,
        PowerOrder::On => rpc.power(true).await,
        PowerOrder::OnSilently => rpc.power_on_silently().await,
    }
}

async fn wake_for<T: Transport>(
    rpc: &Client<T>,
    request: LmsRequest,
    asked: Instant,
) -> (LmsRequest, Instant, Result<(), RpcError>) {
    let woken = rpc.power_on_silently().await;
    (request, asked, woken)
}

/// Playing a whole list shuffled takes three requests: from the touch, all of them must end
/// before the queue stops waiting for the list that replaces it.
const SHUFFLED_BY: Duration = Duration::from_secs(24);
const _: () = assert!(SHUFFLED_BY.as_secs() < ANSWER_LOST.as_secs());

async fn perform_by<T: Transport>(
    rpc: &Client<T>,
    action: &LmsAction,
    asked: Instant,
) -> Result<LmsReply, RpcError> {
    let LmsAction::PlayShuffled(command) = action else {
        return rpc.perform(action).await;
    };
    let end = asked + SHUFFLED_BY;
    timeout_at(end, rpc.load_shuffled(command))
        .await
        .unwrap_or(Err(TransportError::Timeout.into()))?;
    // The list plays all the same: only its order is not known.
    Ok(timeout_at(end, rpc.order_played())
        .await
        .unwrap_or(LmsReply::Done))
}

/// [`run`], for what the screen asks: the alarm must not turn off meanwhile an alarm changed here.
async fn ask<T: Transport>(
    alarm: &TellAlarm,
    rpc: &Client<T>,
    request: LmsRequest,
    asked: Instant,
    woken: Result<(), RpcError>,
) -> (Ticket, After, Result<LmsReply, LmsFailure>) {
    let changed = changed_alarms(&request.action);
    let _turn = if changed.is_empty() {
        None
    } else {
        Some(alarm.changing(changed).await)
    };
    run(rpc, request, asked, woken).await
}

/// `woken`: the power-on that goes before the request, whose failure is the request's.
async fn run<T: Transport>(
    rpc: &Client<T>,
    request: LmsRequest,
    asked: Instant,
    woken: Result<(), RpcError>,
) -> (Ticket, After, Result<LmsReply, LmsFailure>) {
    let mut result = match woken {
        Ok(()) => perform_by(rpc, &request.action, asked).await,
        Err(e) => Err(e),
    };
    if let Ok(LmsReply::Menu(page)) = &mut result {
        composed_menu(page);
    }
    if let Ok(LmsReply::Found(found)) = &mut result {
        found.first.iter_mut().for_each(compose);
    }
    if let Ok(LmsReply::ItemMenu(menu)) = &mut result {
        composed_item_menu(menu);
    }
    let after = after(request.action, &result);
    (
        request.ticket,
        after,
        result.map_err(|e| match e {
            RpcError::AlarmLeft { copy, why } => LmsFailure::AlarmLeft { copy, why },
            RpcError::AlarmsLeftOff { mut why, .. } => {
                compose(&mut why);
                LmsFailure::AlarmsLeftOff(why)
            }
            RpcError::Transport(TransportError::Timeout) => LmsFailure::TimedOut,
            e => {
                let mut why = e.to_string();
                compose(&mut why);
                LmsFailure::Failed(why)
            }
        }),
    )
}

async fn set_volume<T: Transport>(
    rpc: &Client<T>,
    level: u8,
    sequence: Option<u32>,
) -> Result<(), RpcError> {
    rpc.set_volume(level, sequence).await
}

#[cfg(test)]
mod tests;
