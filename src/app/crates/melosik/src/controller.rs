//! The LMS controller: follows the server, keeps a Cometd session with it, and feeds the screen
//! with the connection, Now Playing and the cover; the knob's turns go to LMS as volume steps.

use std::future::pending;
use std::net::Ipv4Addr;
use std::pin::pin;

use futures_util::FutureExt;
use futures_util::future::{Fuse, FusedFuture};
use melosik_core::{ConnectionState, CoverImages, CoverRef, LmsAction, Mac, NowPlaying, UiUpdate};
use melosik_lms::{Backoff, Client, Latest, RpcError, Ticket, Transport};
use melosik_net::{CoverCache, CoverError, LmsState, run_cometd};
use tokio::sync::{mpsc, watch};

use crate::art::ArtHandle;
use crate::ui::KNOB_STEP;

/// Where covers go: the art thread, or nowhere without a screen.
pub trait Covers {
    /// Side to ask LMS for; None when no cover would be shown, so none is fetched.
    fn side(&self) -> Option<u32>;
    fn show(&self, images: CoverImages);
    fn clear(&self);
}

impl Covers for ArtHandle {
    fn side(&self) -> Option<u32> {
        self.cover_side()
    }
    fn show(&self, images: CoverImages) {
        self.request(images);
    }
    fn clear(&self) {
        ArtHandle::clear(self);
    }
}

impl<C: Covers> Covers for Option<C> {
    fn side(&self) -> Option<u32> {
        self.as_ref().and_then(C::side)
    }
    fn show(&self, images: CoverImages) {
        if let Some(c) = self {
            c.show(images);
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

pub struct Screen<C, P> {
    pub covers: C,
    pub cache: CoverCache,
    pub post: P,
    /// Knob notches; each one is [`KNOB_STEP`] points of volume.
    pub turns: mpsc::Receiver<i32>,
}

/// Follows `configured` when set, else the server the player joined. A lost server keeps its
/// session, which retries on its own; only a different server replaces it. `connect` gives the
/// command transport and the Cometd one, whose timeout must outlast the Cometd hold.
pub async fn follow<T, F, C, P>(
    configured: Option<Server>,
    mut joined: watch::Receiver<Option<Ipv4Addr>>,
    port: u16,
    connect: F,
    player: Mac,
    mut screen: Screen<C, P>,
) where
    T: Transport,
    F: Fn(&Server) -> (T, T),
    C: Covers,
    P: Fn(UiUpdate),
{
    if let Err(e) = screen.cache.clean().await {
        tracing::warn!("cover cache: cannot clean: {e}");
    }
    let fixed = configured.is_some();
    let mut target = configured.or_else(|| joined_server(*joined.borrow_and_update(), port));
    loop {
        let Some(server) = target.clone() else {
            // Notches turned with no server would step the volume of the next one.
            tokio::select! {
                changed = joined.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    target = joined_server(*joined.borrow_and_update(), port);
                }
                Some(_) = screen.turns.recv() => tracing::debug!("lms: no server, knob notch dropped"),
            }
            continue;
        };
        tracing::info!(host = server.host, port = server.port, "lms: following");
        let (rpc, cometd) = connect(&server);
        let (state_tx, state) = watch::channel(LmsState::default());
        tokio::select! {
            () = run_cometd(cometd, player, Backoff::default(), state_tx) => return,
            () = session(Client::new(rpc, player), state, &mut screen) => return,
            next = next_server(&mut joined, &server, port, fixed) => target = Some(next),
        }
    }
}

fn joined_server(ip: Option<Ipv4Addr>, port: u16) -> Option<Server> {
    ip.map(|ip| Server {
        host: ip.to_string(),
        port,
    })
}

async fn next_server(
    joined: &mut watch::Receiver<Option<Ipv4Addr>>,
    current: &Server,
    port: u16,
    fixed: bool,
) -> Server {
    if fixed {
        return pending().await;
    }
    loop {
        if joined.changed().await.is_err() {
            return pending().await;
        }
        if let Some(next) = joined_server(*joined.borrow_and_update(), port)
            && next != *current
        {
            return next;
        }
    }
}

/// Feeds the screen from one server's Cometd state until that state ends.
pub(crate) async fn session<T, C, P>(
    rpc: Client<T>,
    mut state: watch::Receiver<LmsState>,
    screen: &mut Screen<C, P>,
) where
    T: Transport,
    C: Covers,
    P: Fn(UiUpdate),
{
    let Screen {
        covers,
        cache,
        post,
        turns,
    } = screen;
    let mut read = pin!(Fuse::terminated());
    let mut cover = pin!(Fuse::terminated());
    let mut step = pin!(Fuse::terminated());
    let mut latest = Latest::default();
    let mut last = LmsState::default();
    // The screen still shows what the previous server's session posted.
    let mut first = true;
    // None until the first track is known, so that the first one always sets the cover.
    let mut shown: Option<Option<CoverRef>> = None;
    let mut notches = 0i32;
    loop {
        let fresh = tokio::select! {
            changed = state.changed() => {
                if changed.is_err() {
                    return;
                }
                let now = state.borrow_and_update().clone();
                if first || now.connection != last.connection {
                    post(UiUpdate::Connection(now.connection.clone()));
                    let connected = |c: &ConnectionState| matches!(c, ConnectionState::Connected { .. });
                    if connected(&now.connection) && !connected(&last.connection) {
                        read.set(now_playing(&rpc, latest.begin()).fuse());
                    }
                }
                if first || now.no_network != last.no_network {
                    post(UiUpdate::Network(!now.no_network));
                }
                first = false;
                let fresh = now.now_playing.clone().filter(|np| last.now_playing.as_ref() != Some(np));
                last = now;
                fresh
            }
            (ticket, result) = &mut read => match result {
                Ok(np) if latest.accepts(ticket) => Some(np),
                Ok(_) => {
                    tracing::debug!("lms: status read older than the last event, dropped");
                    None
                }
                Err(e) => {
                    tracing::warn!("lms: status: {e}");
                    None
                }
            },
            (key, result) = &mut cover => {
                match result {
                    Ok(images) => {
                        tracing::debug!(cover = ?key, "cover: fetched");
                        covers.show(images);
                    }
                    Err(e) => {
                        tracing::warn!(cover = ?key, "cover: {e}");
                        covers.clear();
                    }
                }
                None
            }
            Some(delta) = turns.recv() => {
                if matches!(last.connection, ConnectionState::Connected { .. }) {
                    notches = notches.saturating_add(delta);
                    if step.is_terminated() {
                        step.set(step_volume(&rpc, std::mem::take(&mut notches)).fuse());
                    }
                } else {
                    tracing::debug!("lms: not connected, knob notch dropped");
                }
                None
            }
            () = &mut step => {
                if notches != 0 {
                    step.set(step_volume(&rpc, std::mem::take(&mut notches)).fuse());
                }
                None
            }
        };
        let Some(np) = fresh else { continue };
        // Whatever a read in flight brings back is older than this.
        latest.cancel();
        let want = np.track.as_ref().and_then(|t| t.cover.clone());
        post(UiUpdate::NowPlaying(np));
        if shown.as_ref() == Some(&want) {
            continue;
        }
        shown = Some(want.clone());
        cover.set(Fuse::terminated());
        match (want, covers.side()) {
            (Some(key), Some(side)) => cover.set(fetch(cache, rpc.transport(), key, side).fuse()),
            (Some(_), None) => {}
            (None, _) => covers.clear(),
        }
    }
}

async fn now_playing<T: Transport>(
    rpc: &Client<T>,
    ticket: Ticket,
) -> (Ticket, Result<NowPlaying, RpcError>) {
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

/// One step in flight at most: notches turned meanwhile are summed into the next one.
async fn step_volume<T: Transport>(rpc: &Client<T>, notches: i32) {
    let points = notches.saturating_mul(KNOB_STEP).clamp(-100, 100);
    let step = i8::try_from(points).unwrap_or_default();
    if let Err(e) = rpc.perform(&LmsAction::StepVolume(step)).await {
        tracing::debug!("lms: volume step: {e}");
    }
}

#[cfg(test)]
mod tests;
