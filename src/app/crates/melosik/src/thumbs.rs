//! Thumbnails for lists of covers: fetched through the cover cache on the io thread, prepared on
//! their own worker, kept decoded in memory under a byte bound. Only the keys the screen wants
//! now are fetched, prepared and kept. Bounds: docs/software/ui.md, "Thumbnails".

use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use melosik_core::CoverRef;
use melosik_lms::{Backoff, Transport, TransportError};
use melosik_net::{CoverCache, CoverError};
use slint::{Rgb8Pixel, SharedPixelBuffer};
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::art::{self, turn::Rank};

/// Decoded thumbnails kept in memory; the reasoning is in ui.md.
pub const CACHE_BYTES: usize = 8 << 20;

/// A side asked over this is fetched and prepared at this side, and drawn scaled up.
pub const MAX_SIDE: u32 = 512;

/// What an entry costs besides its pixels and its name, which is stored twice.
const ENTRY_OVERHEAD: usize = 256;

/// Between a thumbnail not fetched and the next try, doubled at each failure in a row.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_CAP: Duration = Duration::from_secs(60);
// A 5xx that repeats is about the cover itself: asking on would never end.
const MAX_SERVER_ERRORS: u8 = 3;

/// As the art thread: a thumbnail may wait, a sound gap or a stalled socket may not.
const NICE: i32 = 10;

pub type ThumbPixels = SharedPixelBuffer<Rgb8Pixel>;
/// None: the missing state.
pub type Thumb = Option<ThumbPixels>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    pub cover: CoverRef,
    /// The side the layout draws it at, in pixels.
    pub side: u32,
}

impl ThumbKey {
    /// The side it is fetched and prepared at.
    fn side(&self) -> u32 {
        self.side.clamp(1, MAX_SIDE)
    }

    fn name_len(&self) -> usize {
        match &self.cover {
            CoverRef::Artwork(name) | CoverRef::Remote(name) | CoverRef::Server(name) => name.len(),
        }
    }

    /// The most its entry may cost in the cache.
    fn cost_bound(&self) -> usize {
        let side = self.side() as usize;
        ENTRY_OVERHEAD + 2 * self.name_len() + side * side * 3
    }
}

fn cost(key: &ThumbKey, thumb: &Thumb) -> usize {
    let pixels = thumb
        .as_ref()
        .map_or(0, |p| p.width() as usize * p.height() as usize * 3);
    ENTRY_OVERHEAD + 2 * key.name_len() + pixels
}

/// A thumbnail at `side`; None, logged, shows the missing state. It waits for the covers of the
/// art thread, so that the two peaks never add up.
pub fn prepare(bytes: &[u8], side: u32) -> Thumb {
    let _turn = art::TURN.take(Rank::Thumbnail);
    let source = art::decode(bytes)
        .inspect_err(|e| tracing::warn!("thumbnail: {e}"))
        .ok()?;
    let thumb = melosik_ui::art::thumbnail(source, side)?;
    Some(SharedPixelBuffer::clone_from_slice(
        &thumb.pixels,
        thumb.width,
        thumb.height,
    ))
}

pub type Prepare = Box<dyn Fn(&[u8], u32) -> Thumb + Send>;
pub type Deliver = Box<dyn Fn(ThumbKey, Thumb) + Send + Sync>;

/// The worker's owner: dropping it stops the worker and waits for the thumbnail in progress,
/// so it must not be dropped during the UI event loop.
pub struct ThumbThread {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

/// One fetch and one preparation at a time, with a single slot between them: the work never
/// queues past what the screen wants now. A call never waits for a fetch or a preparation.
#[derive(Clone)]
pub struct Thumbs {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    /// Wakes the worker.
    work: Condvar,
    /// Wakes the fetches on the io thread.
    fetch: Notify,
    deliver: Deliver,
}

struct State {
    /// In the order the screen asked them, the visible rows first.
    wanted: Vec<ThumbKey>,
    /// The same keys, for membership: a screen names a few hundred of them.
    wanted_set: HashSet<ThumbKey>,
    kept: Lru,
    /// Not fetched for a reason that stays: asked again once the screen wants them anew.
    failed: HashSet<ThumbKey>,
    /// Not fetched for a reason that may pass, each with its place in the queue of retries.
    /// Only wanted keys.
    retry: HashMap<ThumbKey, u64>,
    retries: u64,
    /// Looked for on the disk while the server was silent, and not there. Only wanted keys.
    absent: HashSet<ThumbKey>,
    /// The 5xx answered in a row for a cover.
    server_errors: HashMap<ThumbKey, u8>,
    /// Fetched, waiting for the worker.
    fetched: Option<(ThumbKey, Vec<u8>)>,
    /// Taken away when the cover is not to be kept any more.
    preparing: Option<ThumbKey>,
    closed: bool,
}

/// What the io thread has to do next for the thumbnails.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    Fetch(ThumbKey),
    /// To be shown if the disk has it, without asking the server.
    OnDisk(ThumbKey),
    /// Something is wanted, but not before the end of the pause.
    At(Instant),
    Idle,
}

/// The delay before the thumbnails not fetched are asked again, one for all of them.
struct Pause {
    backoff: Backoff,
    /// The last delay the backoff gave.
    step: Duration,
    until: Option<Instant>,
    /// The server gave no answer to the last fetch that ended.
    silent: bool,
}

#[derive(Clone, Copy)]
struct Current {
    until: Instant,
    /// Nothing else is asked from the server meanwhile.
    silent: bool,
}

/// Why a fetch may succeed later without the screen asking anew.
enum Passing {
    /// The server answers, but not with this cover.
    Refused,
    Silent,
}

fn passing(error: &CoverError) -> Option<Passing> {
    let CoverError::Transport(error) = error else {
        return None;
    };
    match error {
        TransportError::Connect(_) | TransportError::NoNetwork(_) | TransportError::Timeout => {
            Some(Passing::Silent)
        }
        // A body cut short is an HTTP error.
        TransportError::Empty | TransportError::Http(_) | TransportError::Status(500..=599) => {
            Some(Passing::Refused)
        }
        _ => None,
    }
}

impl Pause {
    fn new() -> Self {
        Self {
            backoff: Backoff::new(RETRY_FIRST, RETRY_CAP),
            step: RETRY_FIRST,
            until: None,
            silent: false,
        }
    }

    fn at(&mut self, now: Instant) -> Option<Current> {
        self.until = self.until.filter(|until| now < *until);
        let silent = self.silent;
        self.until.map(|until| Current { until, silent })
    }

    /// `result` is None for a fetch dropped before its end.
    fn record(&mut self, now: Instant, result: Option<&Result<Vec<u8>, CoverError>>) {
        let reason = match result {
            // Otherwise each step of a scroll would send one more request to a silent server.
            None if self.silent => {
                self.until = Some(now + self.step);
                return;
            }
            None => return,
            Some(Ok(_)) => {
                self.backoff.success();
                self.step = RETRY_FIRST;
                self.silent = false;
                self.until = self.until.map(|until| until.min(now + RETRY_FIRST));
                return;
            }
            Some(Err(e)) => passing(e),
        };
        self.silent = matches!(reason, Some(Passing::Silent));
        // A failure during a pause does not push its end back.
        if reason.is_some() && self.until.is_none() {
            self.step = self.backoff.failure();
            self.until = Some(now + self.step);
        }
    }
}

impl State {
    fn wants(&self, key: &ThumbKey) -> bool {
        self.wanted_set.contains(key)
    }

    /// A cover already refused comes after those never asked, and the last refused after the
    /// others: one that always fails holds nobody up.
    fn next_fetch(&self, pause: Option<Current>) -> Next {
        if self.fetched.is_some() {
            return Next::Idle;
        }
        let mut fresh = self.wanted.iter().filter(|k| {
            !self.kept.contains(k)
                && !self.failed.contains(*k)
                && !self.retry.contains_key(*k)
                && self.preparing.as_ref() != Some(*k)
        });
        let again = || {
            let (key, _) = self.retry.iter().min_by_key(|(_, place)| **place)?;
            Some(key)
        };
        let fetch = |key: &ThumbKey| Next::Fetch(key.clone());
        match pause {
            // A cover to ask again was looked for on the disk by the fetch that failed.
            Some(pause) if pause.silent => {
                match fresh.clone().find(|k| !self.absent.contains(*k)) {
                    Some(key) => Next::OnDisk(key.clone()),
                    None if fresh.next().or_else(again).is_some() => Next::At(pause.until),
                    None => Next::Idle,
                }
            }
            Some(pause) => match (fresh.next(), again()) {
                (Some(key), _) => fetch(key),
                (None, Some(_)) => Next::At(pause.until),
                (None, None) => Next::Idle,
            },
            None => fresh.next().or_else(again).map_or(Next::Idle, fetch),
        }
    }

    /// The keys name covers of one server: nothing asked, kept or under way outlives it.
    fn forget(&mut self) {
        self.wanted.clear();
        self.wanted_set.clear();
        self.kept.clear();
        self.failed.clear();
        self.retry.clear();
        self.absent.clear();
        self.server_errors.clear();
        self.fetched = None;
        self.preparing = None;
    }

    fn keep(&mut self, key: ThumbKey, thumb: Thumb) {
        self.kept.insert(key, thumb, &self.wanted_set);
    }
}

impl ThumbThread {
    pub fn spawn(prepare: Prepare, deliver: Deliver) -> std::io::Result<Self> {
        Self::with_budget(prepare, deliver, CACHE_BYTES)
    }

    fn with_budget(prepare: Prepare, deliver: Deliver, budget: usize) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                wanted: Vec::new(),
                wanted_set: HashSet::new(),
                kept: Lru::new(budget),
                failed: HashSet::new(),
                retry: HashMap::new(),
                retries: 0,
                absent: HashSet::new(),
                server_errors: HashMap::new(),
                fetched: None,
                preparing: None,
                closed: false,
            }),
            work: Condvar::new(),
            fetch: Notify::new(),
            deliver,
        });
        let worker = std::thread::Builder::new()
            .name("melosik-thumbs".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    if let Err(e) = melosik_linux::system::set_nice(NICE) {
                        tracing::warn!("thumbnail thread: nice {NICE}: {e}");
                    }
                    run(&shared, &prepare);
                }
            })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    pub fn handle(&self) -> Thumbs {
        Thumbs {
            shared: self.shared.clone(),
        }
    }
}

impl melosik_ui::browse_screen::Thumbnails for Thumbs {
    fn want(&self, covers: Vec<(CoverRef, u32)>) -> Vec<(CoverRef, u32, Thumb)> {
        let keys = covers
            .into_iter()
            .map(|(cover, side)| ThumbKey { cover, side });
        Thumbs::want(self, keys)
            .into_iter()
            .map(|(key, thumb)| (key.cover, key.side, thumb))
            .collect()
    }
}

impl Drop for ThumbThread {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.closed = true;
        // Handles may outlive the worker: they must keep neither pixels nor encoded bytes.
        state.forget();
        drop(state);
        self.shared.work.notify_one();
        self.shared.fetch.notify_one();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Thumbs {
    /// The keys the screen shows or is about to, the visible ones first. A key it no longer
    /// names is dropped, fetched or not, and keys past what the cache holds are ignored.
    /// Returns those already in memory; the others are delivered once ready.
    pub fn want(&self, keys: impl IntoIterator<Item = ThumbKey>) -> Vec<(ThumbKey, Thumb)> {
        let mut state = self.shared.lock();
        if state.closed {
            return Vec::new();
        }
        let mut wanted: Vec<ThumbKey> = Vec::new();
        let mut set: HashSet<ThumbKey> = HashSet::new();
        // The wanted keys are never evicted: together they must fit, or they would push each
        // other out and be fetched again in turn.
        let mut room = state.kept.budget;
        for key in keys {
            if set.contains(&key) {
                continue;
            }
            let Some(left) = room.checked_sub(key.cost_bound()) else {
                break;
            };
            room = left;
            set.insert(key.clone());
            wanted.push(key);
        }
        let hits = wanted
            .iter()
            .filter_map(|k| state.kept.get(k).map(|thumb| (k.clone(), thumb)))
            .collect();
        state.failed.retain(|k| set.contains(k));
        state.retry.retain(|k, _| set.contains(k));
        state.absent.retain(|k| set.contains(k));
        state.server_errors.retain(|k, _| set.contains(k));
        if state
            .fetched
            .as_ref()
            .is_some_and(|(k, _)| !set.contains(k))
        {
            state.fetched = None;
        }
        state.wanted = wanted;
        state.wanted_set = set;
        drop(state);
        self.shared.fetch.notify_one();
        hits
    }

    /// Drops every thumbnail, those of a server that is replaced: the same name is another
    /// picture on the next one.
    pub fn forget(&self) {
        self.shared.lock().forget();
    }

    /// Fetches the wanted thumbnails one at a time through `cache`, until the thread is gone.
    /// A fetch whose key the screen no longer wants is dropped where it stands.
    pub async fn serve<T: Transport>(&self, cache: &CoverCache, transport: &T) {
        // Another server, or the same one back: what failed may be there now.
        {
            let mut state = self.shared.lock();
            state.failed.clear();
            state.retry.clear();
            state.absent.clear();
            state.server_errors.clear();
        }
        let mut pause = Pause::new();
        loop {
            let wake = self.shared.fetch.notified();
            let current = pause.at(Instant::now());
            let (closed, next) = {
                let state = self.shared.lock();
                (state.closed, state.next_fetch(current))
            };
            if closed {
                return;
            }
            let key = match next {
                Next::Fetch(key) => key,
                Next::OnDisk(key) => {
                    // Not recorded in the pause: a cover of the disk says nothing of the server.
                    match cache.on_disk(&key.cover, key.side()).await {
                        Some(bytes) => self.fetched(key, Some(Ok(bytes))),
                        None => self.absent(key),
                    }
                    continue;
                }
                Next::At(until) => {
                    tokio::select! {
                        () = wake => {}
                        () = tokio::time::sleep_until(until) => {}
                    }
                    continue;
                }
                Next::Idle => {
                    wake.await;
                    continue;
                }
            };
            drop(wake);
            let result = tokio::select! {
                result = cache.fetch(transport, &key.cover, key.side()) => Some(result),
                () = self.dropped(&key) => None,
            };
            pause.record(Instant::now(), result.as_ref());
            self.fetched(key, result);
        }
    }

    fn absent(&self, key: ThumbKey) {
        let mut state = self.shared.lock();
        if state.wants(&key) {
            state.absent.insert(key);
        }
    }

    async fn dropped(&self, key: &ThumbKey) {
        loop {
            let wake = self.shared.fetch.notified();
            let wanted = self.shared.lock().wants(key);
            if !wanted {
                return;
            }
            wake.await;
        }
    }

    fn fetched(&self, key: ThumbKey, result: Option<Result<Vec<u8>, CoverError>>) {
        let mut state = self.shared.lock();
        let Some(result) = result.filter(|_| state.wants(&key)) else {
            tracing::debug!(?key, "thumbnail: no longer wanted, fetch dropped");
            return;
        };
        let shown_missing = state.retry.remove(&key).is_some();
        let mut server_errors = state.server_errors.remove(&key).unwrap_or(0);
        if let Err(CoverError::Transport(TransportError::Status(500..=599))) = result {
            server_errors += 1;
        } else {
            server_errors = 0;
        }
        match result {
            Ok(bytes) => {
                state.fetched = Some((key, bytes));
                self.shared.work.notify_one();
            }
            Err(e) => {
                tracing::warn!(?key, "thumbnail: {e}");
                // Bytes refused by the cache would be refused again: the missing state stays.
                if matches!(e, CoverError::Unreadable | CoverError::TooLarge(_)) {
                    state.keep(key.clone(), None);
                } else if passing(&e).is_some() && server_errors < MAX_SERVER_ERRORS {
                    if server_errors > 0 {
                        state.server_errors.insert(key.clone(), server_errors);
                    }
                    state.retries += 1;
                    let place = state.retries;
                    state.retry.insert(key.clone(), place);
                } else {
                    state.failed.insert(key.clone());
                }
                if !shown_missing {
                    (self.shared.deliver)(key, None);
                }
            }
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn run(shared: &Shared, prepare: &Prepare) {
    let mut state = shared.lock();
    loop {
        if state.closed {
            return;
        }
        let Some((key, bytes)) = state.fetched.take() else {
            state = shared
                .work
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        state.preparing = Some(key.clone());
        drop(state);
        shared.fetch.notify_one();
        // A decoder bug on a hostile file must not end the thread; the lock is not held here.
        let thumb = panic::catch_unwind(AssertUnwindSafe(|| prepare(&bytes, key.side())))
            .unwrap_or_else(|_| {
                tracing::warn!(
                    ?key,
                    "thumbnail: the preparation panicked; shown as missing"
                );
                None
            });
        drop(bytes);
        state = shared.lock();
        let asked = state.preparing.take().is_some();
        shared.fetch.notify_one();
        // Delivered under the lock, so a screen that stopped wanting the key in the meantime
        // never gets it after that.
        if asked && state.wants(&key) {
            state.keep(key.clone(), thumb.clone());
            (shared.deliver)(key, thumb);
        } else {
            tracing::debug!(?key, "thumbnail: no longer wanted, preparation dropped");
        }
    }
}

/// Least recently used out first, but never a wanted key.
struct Lru {
    entries: HashMap<ThumbKey, Entry>,
    /// Last use to key, oldest first.
    order: BTreeMap<u64, ThumbKey>,
    tick: u64,
    bytes: usize,
    budget: usize,
}

struct Entry {
    thumb: Thumb,
    used: u64,
    cost: usize,
}

impl Lru {
    fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: BTreeMap::new(),
            tick: 0,
            bytes: 0,
            budget,
        }
    }

    fn contains(&self, key: &ThumbKey) -> bool {
        self.entries.contains_key(key)
    }

    fn get(&mut self, key: &ThumbKey) -> Option<Thumb> {
        let entry = self.entries.get_mut(key)?;
        self.tick += 1;
        self.order.remove(&entry.used);
        self.order.insert(self.tick, key.clone());
        entry.used = self.tick;
        Some(entry.thumb.clone())
    }

    fn insert(&mut self, key: ThumbKey, thumb: Thumb, pinned: &HashSet<ThumbKey>) {
        self.remove(&key);
        self.tick += 1;
        let cost = cost(&key, &thumb);
        self.bytes += cost;
        self.order.insert(self.tick, key.clone());
        self.entries.insert(
            key,
            Entry {
                thumb,
                used: self.tick,
                cost,
            },
        );
        let mut bytes = self.bytes;
        let mut out = Vec::new();
        for key in self.order.values() {
            if bytes <= self.budget {
                break;
            }
            if let Some(entry) = self.entries.get(key)
                && !pinned.contains(key)
            {
                bytes -= entry.cost;
                out.push(key.clone());
            }
        }
        for key in out {
            self.remove(&key);
        }
    }

    fn remove(&mut self, key: &ThumbKey) {
        if let Some(entry) = self.entries.remove(key) {
            self.order.remove(&entry.used);
            self.bytes -= entry.cost;
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.bytes = 0;
    }
}

#[cfg(test)]
mod tests;
