use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use melosik_alarm::{Accepted, AlarmInput, LocalAlarm};
use melosik_core::{
    ActionKind, AlarmSpec, HalEvent, ItemEntry, ItemMenuRequests, Lane, LmsAlarm, MENU_PAGE,
    MenuCommand, MenuItem, MenuOf, MenuPage, OpenedKind, SearchCategory, Track, UiCommand,
    WaveformKey, Words,
};
use melosik_lms::TransportError;
use melosik_net::{Chunks, TrackError, WaveformCache};
use melosik_ui::browse::{Browse, HomeEntry, Status};
use melosik_ui::{Lang, Model};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::LocalSet;

use super::*;
use crate::alarm::CopyOwner;
use crate::waveforms::{Timing, WaveformThread};

mod kept_pause;
mod knob_gain;
mod pages;
mod standby;

const MAC: Mac = Mac([0, 4, 32, 1, 2, 3]);
/// A track of 5.12 s.
const STEPS: &[u8] = include_bytes!("../../../melosik-player/tests/fixtures/steps.flac");
/// How long a request may wait in the queue, as the command timeout in the app.
const EXPIRY: Duration = Duration::from_secs(10);

/// LMS answering `status` and `mixer`, each held until the test lets one through.
#[derive(Clone)]
struct Lms {
    status: Rc<RefCell<Value>>,
    sent: Rc<RefCell<Vec<Vec<String>>>>,
    gets: Rc<RefCell<Vec<String>>>,
    gate: Rc<Semaphore>,
    no_covers: Rc<Cell<bool>>,
    /// The covers wait for their answer.
    slow_covers: Rc<watch::Sender<bool>>,
    /// Refuses the alarm commands.
    no_alarms: Rc<Cell<bool>>,
    /// The one command that gets an error.
    refused: Rc<Cell<Option<&'static str>>>,
    /// The one command that waits for its answer, by its first words.
    held: Rc<watch::Sender<Option<&'static str>>>,
    /// The volume, or its absence, of the next `status` answer only: an answer computed
    /// before the latest change.
    late: Rc<Cell<Option<Option<u8>>>>,
    /// Refuses the player's switch for all its alarms.
    no_switch: Rc<Cell<bool>>,
    /// The URL LMS has for its alarm.
    alarm_url: Rc<RefCell<Option<String>>>,
    /// Answers a pause and goes on playing.
    deaf: Rc<Cell<bool>>,
}

impl Default for Lms {
    fn default() -> Self {
        Self {
            status: Rc::default(),
            sent: Rc::default(),
            gets: Rc::default(),
            gate: Rc::new(Semaphore::new(0)),
            no_covers: Rc::default(),
            slow_covers: Rc::new(watch::channel(false).0),
            no_alarms: Rc::default(),
            refused: Rc::default(),
            held: Rc::new(watch::channel(None).0),
            late: Rc::default(),
            no_switch: Rc::default(),
            alarm_url: Rc::default(),
            deaf: Rc::default(),
        }
    }
}

impl Lms {
    fn open() -> Self {
        let lms = Self::default();
        lms.gate.add_permits(Semaphore::MAX_PERMITS);
        lms
    }

    fn at(volume: u8) -> Self {
        let lms = Self::open();
        *lms.status.borrow_mut() = old_status();
        lms.set_volume(volume);
        lms
    }

    fn volume(&self) -> u8 {
        let volume = self.status.borrow()["mixer volume"].as_u64().unwrap();
        u8::try_from(volume).unwrap()
    }

    fn set_volume(&self, volume: u8) {
        self.status.borrow_mut()["mixer volume"] = volume.into();
    }

    fn remove_volume(&self) {
        let mut status = self.status.borrow_mut();
        status.as_object_mut().unwrap().remove("mixer volume");
    }

    fn answer_status(&self) -> Value {
        let mut status = self.status.borrow().clone();
        if let Some(late) = self.late.take() {
            let fields = status.as_object_mut().unwrap();
            match late {
                Some(volume) => fields.insert("mixer volume".into(), volume.into()),
                None => fields.remove("mixer volume"),
            };
        }
        status
    }

    /// As LMS does it: without effect on a track that loads.
    fn pause(&self) {
        let mut status = self.status.borrow_mut();
        let loads = status["waitingToPlay"] == 1;
        if status["mode"] == "play" && !loads && !self.deaf.get() {
            status["mode"] = "pause".into();
        }
    }

    fn refuse(&self, verb: Option<&'static str>) {
        self.refused.set(verb);
    }

    fn hold(&self, verb: &'static str) {
        self.held.send_replace(Some(verb));
    }

    fn release(&self) {
        self.held.send_replace(None);
    }

    fn commands(&self, verb: &str) -> Vec<Vec<String>> {
        let sent = self.sent.borrow();
        sent.iter().filter(|c| c[0] == verb).cloned().collect()
    }
}

impl Transport for Lms {
    fn post(
        &self,
        _path: &str,
        body: Vec<u8>,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        let me = self.clone();
        async move {
            let body: Value = serde_json::from_slice(&body).unwrap();
            // A Cometd handshake never answers: these tests drive the state by hand.
            let Ok(cmd) = serde_json::from_value::<Vec<String>>(body["params"][1].clone()) else {
                return std::future::pending().await;
            };
            me.sent.borrow_mut().push(cmd.clone());
            me.gate.acquire().await.unwrap().forget();
            let mut held = me.held.subscribe();
            let words = cmd.join(" ") + " ";
            held.wait_for(|h| h.is_none_or(|h| !words.starts_with(&format!("{h} "))))
                .await
                .unwrap();
            if me.refused.get() == Some(cmd[0].as_str()) {
                return Err(TransportError::Status(500));
            }
            let result = match cmd[0].as_str() {
                "mixer" if cmd[1] == "volume" => {
                    me.set_volume(cmd[2].parse().unwrap());
                    json!({})
                }
                "alarm" if me.no_alarms.get() => return Err(TransportError::Status(500)),
                "playerpref" if me.no_switch.get() => return Err(TransportError::Status(500)),
                "alarm" if cmd[1] == "add" => json!({"id": "new1"}),
                "alarm" if cmd[1] == "update" => json!({"id": cmd[2].strip_prefix("id:")}),
                "alarms" => {
                    let mut alarm = json!({"id": "a", "time": 25200, "dow": "1"});
                    if let Some(url) = me.alarm_url.borrow().as_deref() {
                        alarm["url"] = url.into();
                    }
                    json!({"count": 1, "alarms_loop": [alarm]})
                }
                "status" => me.answer_status(),
                "pause" => {
                    me.pause();
                    json!({})
                }
                "menu" | "radios" => json!({
                    "count": 1,
                    "offset": 0,
                    "item_loop": [{
                        "id": "radios",
                        "node": "home",
                        "text": "E\u{301}te\u{301} a\u{300} Zu\u{308}rich",
                        "input": {"len": 1, "title": "Cherche\u{301}"},
                    }],
                }),
                "artists" => json!({
                    "count": 1,
                    "artists_loop": [{"id": 4, "artist": "Nun\u{303}ez"}],
                }),
                "trackinfo" => json!({
                    "count": 1,
                    "window": {"text": "Nin\u{303}o"},
                    "item_loop": [{
                        "text": "Plus d\u{2019}e\u{301}te\u{301}",
                        "actions": {"go": {"cmd": ["trackinfo", "items"]}},
                    }],
                }),
                "playlist" => json!({"networkerror": "Re\u{301}seau coupe\u{301}"}),
                "titles" => json!({"count": 1, "titles_loop": [{"duration": 60}]}),
                _ => json!({}),
            };
            Ok(serde_json::to_vec(&json!({"id": body["id"], "result": result})).unwrap())
        }
    }

    fn get(
        &self,
        path: &str,
        _limit: usize,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        self.gets.borrow_mut().push(path.to_owned());
        let reply = if self.no_covers.get() {
            Err(TransportError::Status(404))
        } else {
            Ok(path.as_bytes().to_vec())
        };
        let mut slow = self.slow_covers.subscribe();
        async move {
            slow.wait_for(|slow| !slow).await.unwrap();
            reply
        }
    }
}

/// A file sent in one chunk.
struct File(Option<Vec<u8>>);

impl Chunks for File {
    type Chunk = Vec<u8>;

    async fn chunk(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        Ok(self.0.take())
    }
}

impl Download for Lms {
    type Body = File;

    async fn download(&self, path: &str) -> Result<File, TransportError> {
        self.gets.borrow_mut().push(path.to_owned());
        Ok(File(Some(STEPS.to_vec())))
    }
}

/// LMS behind a transport that gives a request up, as the one of the app does.
struct Patient(Lms);

impl Transport for Patient {
    async fn post(&self, path: &str, body: Vec<u8>) -> Result<Vec<u8>, TransportError> {
        let answer = tokio::time::timeout(EXPIRY, self.0.post(path, body)).await;
        answer.unwrap_or(Err(TransportError::Timeout))
    }

    async fn get(&self, path: &str, limit: usize) -> Result<Vec<u8>, TransportError> {
        self.0.get(path, limit).await
    }
}

impl Download for Patient {
    type Body = File;

    async fn download(&self, path: &str) -> Result<File, TransportError> {
        self.0.download(path).await
    }
}

/// What was shown, the cover side the screen asks for, and its change signal.
#[derive(Clone)]
struct Shown(
    Rc<RefCell<Vec<String>>>,
    Rc<Cell<u32>>,
    Rc<watch::Sender<()>>,
);

impl Default for Shown {
    fn default() -> Self {
        Self(
            Rc::default(),
            Rc::new(Cell::new(300)),
            Rc::new(watch::channel(()).0),
        )
    }
}

impl Shown {
    fn resize(&self, side: u32) {
        self.1.set(side);
        self.2.send_replace(());
    }
}

impl Covers for Shown {
    fn side(&self) -> Option<u32> {
        Some(self.1.get())
    }
    fn resizes(&self) -> Option<watch::Receiver<()>> {
        Some(self.2.subscribe())
    }
    fn show(&self, images: CoverImages) {
        let what = format!("show {:?} {}", images.cover, images.size);
        self.0.borrow_mut().push(what);
    }
    fn ahead(&self, images: CoverImages) {
        let what = format!("ahead {:?} {}", images.cover, images.size);
        self.0.borrow_mut().push(what);
    }
    fn clear(&self) {
        self.0.borrow_mut().push("clear".into());
    }
}

type Posted = Rc<RefCell<Vec<UiUpdate>>>;
/// The knob notches and the screens' commands.
type Inputs = (mpsc::Sender<i32>, mpsc::Sender<ToLms>);

fn screen(
    dir: &std::path::Path,
    covers: Shown,
) -> (
    Screen<Shown, impl Fn(UiUpdate) + use<>>,
    Posted,
    mpsc::Sender<i32>,
) {
    let (screen, posted, (turns, _commands)) = commanded(dir, covers);
    (screen, posted, turns)
}

fn commanded(
    dir: &std::path::Path,
    covers: Shown,
) -> (Screen<Shown, impl Fn(UiUpdate) + use<>>, Posted, Inputs) {
    let posted = Posted::default();
    let (turns_tx, turns) = mpsc::channel(8);
    let (commands_tx, commands) = mpsc::channel(8);
    let screen = Screen {
        covers,
        cache: CoverCache::new(dir, 1, |b| !b.is_empty()),
        post: {
            let posted = posted.clone();
            move |u| posted.borrow_mut().push(u)
        },
        turns,
        commands: Commands::new(commands, EXPIRY),
        thumbs: None,
        waveforms: None,
        alarm: crate::alarm::server_news().0,
        standby: Standby::default(),
        kept: KeptPause::default(),
        knob: Knob::default(),
    };
    (screen, posted, (turns_tx, commands_tx))
}

fn playing(title: &str, cover: Option<&str>) -> NowPlaying {
    NowPlaying {
        player_name: "Kitchen".into(),
        track: Some(Track {
            title: title.into(),
            cover: cover.map(|c| CoverRef::Artwork(c.into())),
            ..Track::default()
        }),
        ..NowPlaying::default()
    }
}

fn connected(now_playing: Option<NowPlaying>) -> LmsState {
    LmsState {
        connection: ConnectionState::Connected {
            version: "9.0.2".into(),
        },
        now_playing,
        no_network: false,
        track_error: None,
    }
}

fn titles(posted: &Posted) -> Vec<String> {
    let posted = posted.borrow();
    posted
        .iter()
        .filter_map(|u| match u {
            UiUpdate::NowPlaying(np) => np.track.as_ref().map(|t| t.title.clone()),
            _ => None,
        })
        .collect()
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(10)).await;
}

fn old_status() -> Value {
    json!({"mode": "play", "playlist_cur_index": "0", "playlist_loop": [
        {"playlist index": 0, "title": "Old", "coverart": "1", "coverid": "c0"}]})
}

#[tokio::test(start_paused = true)]
async fn now_playing_and_its_cover_come_from_a_cometd_event_and_a_later_read_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::default();
    *lms.status.borrow_mut() = old_status();
    let shown = Shown::default();
    let (mut screen, posted, _turns) = screen(dir.path(), shown.clone());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            assert_eq!(lms.commands("status").len(), 1, "a read starts on connect");
            state_tx.send_replace(connected(Some(playing("Première lueur", Some("c1")))));
            settle().await;
            lms.gate.add_permits(1);
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    assert_eq!(titles(&posted), ["Première lueur"]);
    assert_eq!(
        posted.borrow()[0],
        UiUpdate::Connection(ConnectionState::Connected {
            version: "9.0.2".into()
        })
    );
    assert_eq!(*shown.0.borrow(), ["show Artwork(\"c1\") 300"]);
    assert!(lms.gets.borrow()[0].contains("c1"));
}

#[tokio::test(start_paused = true)]
async fn the_read_on_connect_shows_the_track_when_no_event_came_first() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    *lms.status.borrow_mut() = old_status();
    let (mut screen, posted, _turns) = screen(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    assert_eq!(titles(&posted), ["Old"]);
}

#[tokio::test(start_paused = true)]
async fn the_banner_follows_the_network_and_a_track_without_cover_clears_it() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    lms.no_covers.set(true);
    let shown = Shown::default();
    let (mut screen, posted, _turns) = screen(dir.path(), shown.clone());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            let lost = LmsState {
                connection: ConnectionState::Retrying {
                    attempt: 1,
                    delay: Duration::from_secs(1),
                },
                now_playing: None,
                no_network: true,
                track_error: None,
            };
            state_tx.send_replace(lost);
            settle().await;
            state_tx.send_replace(connected(Some(playing("A", Some("gone")))));
            settle().await;
            state_tx.send_replace(connected(Some(playing("B", None))));
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let posted = posted.borrow();
    let banner: Vec<_> = posted
        .iter()
        .filter(|u| matches!(u, UiUpdate::Network(_)))
        .collect();
    assert_eq!(
        banner,
        [&UiUpdate::Network(false), &UiUpdate::Network(true)]
    );
    assert_eq!(*shown.0.borrow(), ["clear", "clear"]);
}

#[tokio::test(start_paused = true)]
async fn each_track_error_is_posted_once_and_before_the_track_of_the_same_wake() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, _turns) = screen(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    let failed = |count, title: Option<&str>, track| LmsState {
        track_error: Some(TrackError {
            count,
            title: title.map(Into::into),
        }),
        ..connected(Some(playing(track, None)))
    };
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(Some(playing("A", None))));
            settle().await;
            for told in [
                failed(1, Some("E\u{301}te\u{301}"), "B"),
                failed(1, Some("E\u{301}te\u{301}"), "C"),
                failed(2, Some("E\u{301}te\u{301}"), "C"),
                failed(3, None, "C"),
            ] {
                state_tx.send_replace(told);
                settle().await;
            }
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let told: Vec<String> = posted
        .borrow()
        .iter()
        .filter_map(|u| match u {
            UiUpdate::NowPlaying(np) => np.track.as_ref().map(|t| t.title.clone()),
            UiUpdate::TrackError { title } => Some(format!("error {title:?}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        told,
        [
            "A",
            "error Some(\"\u{c9}t\u{e9}\")",
            "B",
            "C",
            "error Some(\"\u{c9}t\u{e9}\")",
            "error None",
        ]
    );
}

/// A session joined to a player, its knob, and what the banner was asked to show.
struct Joined {
    lms: Lms,
    posted: Posted,
    turns: mpsc::Sender<i32>,
    state: watch::Sender<LmsState>,
}

impl Joined {
    async fn turn(&self, notches: &[i32]) {
        for n in notches {
            self.turns.send(*n).await.unwrap();
            settle().await;
        }
    }

    /// A status pushed by LMS.
    async fn told(&self, volume: u8, title: &str) {
        let now = NowPlaying {
            volume: Some(volume),
            ..playing(title, None)
        };
        self.state.send_replace(connected(Some(now)));
        settle().await;
    }

    async fn told_without_volume(&self, title: &str) {
        let now = NowPlaying {
            volume: None,
            ..playing(title, None)
        };
        self.state.send_replace(connected(Some(now)));
        settle().await;
    }

    async fn after(&self, wait: Duration) {
        tokio::time::sleep(wait).await;
        settle().await;
    }

    fn banners(&self) -> Vec<u8> {
        let posted = self.posted.borrow();
        posted
            .iter()
            .filter_map(|u| match u {
                UiUpdate::Volume(v) => Some(*v),
                _ => None,
            })
            .collect()
    }

    fn sent(&self) -> Vec<String> {
        let sent = self.lms.commands("mixer");
        sent.into_iter().map(|c| c[2].clone()).collect()
    }

    fn reads(&self) -> usize {
        self.lms.commands("status").len()
    }
}

async fn joined_to(lms: Lms, then: impl AsyncFnOnce(&Joined)) {
    joined_with(lms, crate::alarm::server_news().0, then).await;
}

async fn joined_with(lms: Lms, alarm: crate::alarm::TellAlarm, then: impl AsyncFnOnce(&Joined)) {
    joined_heard(lms, alarm, Knob::default(), then).await;
}

async fn joined_heard(
    lms: Lms,
    alarm: crate::alarm::TellAlarm,
    knob: Knob,
    then: impl AsyncFnOnce(&Joined),
) {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, posted, turns) = screen(dir.path(), Shown::default());
    screen.alarm = alarm;
    screen.knob = knob;
    let (state, rx) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    let joined = Joined {
        lms,
        posted,
        turns,
        state,
    };
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, rx, &mut screen).await;
            });
            joined.state.send_replace(connected(None));
            settle().await;
            then(&joined).await;
            drop(joined);
            task.await.unwrap();
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn notches_against_an_end_leave_lms_and_the_banner_on_the_same_volume() {
    for (from, back, there, end) in [(4, -1, 1, 6), (96, 1, -1, 94)] {
        joined_to(Lms::at(from), async |j| {
            j.turn(&[back; 5]).await;
            j.turn(&[there; 3]).await;
            assert_eq!(j.banners().last(), Some(&end));
            assert_eq!(j.lms.volume(), end);
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_ring_of_the_server_is_turned_in_lms_down_to_its_floor_and_the_alarm_is_told() {
    for (from, notches, sent, told) in [
        (50, [1, 1], ["52", "54"], vec![52, 54]),
        (12, [-1, -1], ["10", "10"], vec![10, 10]),
        // Set under the floor in LMS: down leaves it, up brings it back.
        (4, [-1, 1], ["4", "10"], vec![10]),
    ] {
        let (tell, mut news) = crate::alarm::server_news();
        news.knob.send_replace(KnobOf::ServerRing);
        joined_with(Lms::at(from), tell, async |j| {
            j.turn(&notches).await;
            assert_eq!(j.sent(), sent, "from {from}");
        })
        .await;
        let turned: Vec<_> = std::iter::from_fn(|| news.inputs.try_recv().ok())
            .filter_map(|n| match n.input {
                AlarmInput::Turned(v) => Some(v),
                _ => None,
            })
            .collect();
        assert_eq!(turned, told, "from {from}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_ring_the_server_still_tells_the_old_volume_of_is_turned_from_its_level() {
    let (tell, news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::ServerRing);
    news.volume_sent.send_replace(Some(50));
    joined_with(Lms::at(70), tell, async |j| {
        j.turn(&[-1]).await;
        assert_eq!(j.sent(), ["48"]);
        assert_eq!(j.banners(), [48]);
    })
    .await;
}

/// The knob gave it for the sound of the server, which ended before it was taken.
#[tokio::test(start_paused = true)]
async fn a_notch_taken_once_the_ring_is_heard_here_goes_to_the_alarm() {
    let (tell, news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::Ring);
    joined_with(Lms::at(50), tell, async |j| {
        j.turn(&[-1, -1, 1]).await;
        assert_eq!(j.sent(), [""; 0]);
        assert!(j.banners().is_empty());
    })
    .await;
    assert_eq!(news.tell.turns.take(), -2);
}

#[tokio::test(start_paused = true)]
async fn a_ring_of_the_server_is_turned_by_the_alarm_while_its_volume_is_not_known() {
    let (tell, news) = crate::alarm::server_news();
    news.knob.send_replace(KnobOf::ServerRing);
    joined_with(Lms::at(50), tell, async |j| {
        j.told_without_volume("Morning").await;
        // Only one: it has the volume read again.
        j.turn(&[-1]).await;
        assert_eq!(j.sent(), [""; 0]);
    })
    .await;
    assert_eq!(news.tell.turns.take(), -2);
}

#[tokio::test(start_paused = true)]
async fn the_music_is_turned_down_to_nothing_and_the_alarm_hears_nothing_of_it() {
    let (tell, mut news) = crate::alarm::server_news();
    joined_with(Lms::at(4), tell, async |j| {
        j.turn(&[-1, -1]).await;
        assert_eq!(j.sent(), ["2", "0"]);
    })
    .await;
    while let Ok(told) = news.inputs.try_recv() {
        assert!(!matches!(told.input, AlarmInput::Turned(_)));
    }
}

#[tokio::test(start_paused = true)]
async fn notches_turned_during_a_command_send_only_the_last_volume() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("mixer");
        j.turn(&[1, 1, 1, 1, 1, 1]).await;
        assert_eq!(j.sent(), ["52"], "one command in flight");
        assert_eq!(j.banners(), [52, 54, 56, 58, 60, 62]);
        j.lms.release();
        settle().await;
        assert_eq!(j.sent(), ["52", "62"]);
        assert_eq!(j.lms.volume(), 62);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_command_that_fails_while_the_knob_turns_drops_what_waited() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("mixer");
        for _ in 0..10 {
            j.turn(&[3]).await;
            j.after(Duration::from_secs(1)).await;
        }
        assert_eq!(j.banners().last(), Some(&100));
        j.lms.refuse(Some("mixer"));
        j.lms.release();
        settle().await;
        assert_eq!(j.sent(), ["56"], "nothing that waited leaves");
        assert_eq!(j.banners().last(), Some(&50), "back to the volume of LMS");
        j.lms.refuse(None);
        j.after(Duration::from_secs(30)).await;
        assert_eq!(j.sent(), ["56"]);
        j.turn(&[1]).await;
        assert_eq!(j.lms.volume(), 52);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn after_a_failure_the_notches_wait_for_the_volume_of_lms() {
    joined_to(Lms::at(60), async |j| {
        j.lms.hold("mixer");
        j.turn(&[-20]).await;
        j.lms.refuse(Some("status"));
        j.after(KNOB_HOLD).await;
        let shown = j.banners();
        j.turn(&[1, 1]).await;
        assert_eq!(j.banners(), shown);
        assert_eq!(j.sent(), ["20"]);
        // The command had reached LMS all the same.
        j.lms.set_volume(20);
        j.lms.release();
        j.lms.refuse(None);
        j.after(REREAD.1).await;
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["20", "22"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn nothing_leaves_once_the_knob_is_let_go_and_lms_is_silent() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("mixer");
        j.turn(&[1, 10]).await;
        j.after(KNOB_HOLD).await;
        assert_eq!(j.banners(), [52, 72, 50]);
        j.lms.release();
        j.after(Duration::from_secs(30)).await;
        assert_eq!(j.sent(), ["52"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_lost_server_drops_what_waited_and_its_return_shows_no_banner() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("mixer");
        j.turn(&[1, 10]).await;
        j.state.send_replace(LmsState::default());
        settle().await;
        j.lms.release();
        j.turn(&[5]).await;
        j.lms.set_volume(30);
        j.state.send_replace(connected(None));
        j.after(Duration::from_secs(30)).await;
        assert_eq!(j.sent(), ["52"]);
        assert_eq!(j.banners(), [52, 72]);
        j.turn(&[1]).await;
        assert_eq!(j.banners(), [52, 72, 32]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_failed_status_read_is_asked_again_less_and_less_often() {
    let lms = Lms::at(50);
    lms.refuse(Some("status"));
    joined_to(lms, async |j| {
        assert_eq!(j.reads(), 1);
        j.after(REREAD.0).await;
        assert_eq!(j.reads(), 2);
        j.after(REREAD.0).await;
        assert_eq!(j.reads(), 2, "the wait grows");
        j.after(REREAD.0).await;
        assert_eq!(j.reads(), 3);
        assert!(j.sent().is_empty());
        assert!(j.banners().is_empty());
        j.lms.refuse(None);
        j.after(REREAD.1).await;
        assert_eq!(j.reads(), 4);
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52"]);
        assert_eq!(j.banners(), [52]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_status_read_is_not_asked_again_without_a_server() {
    let lms = Lms::at(50);
    lms.refuse(Some("status"));
    joined_to(lms, async |j| {
        j.state.send_replace(LmsState::default());
        j.after(Duration::from_secs(60)).await;
        assert_eq!(j.reads(), 1);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_knob_wins_over_another_controller_while_it_turns() {
    joined_to(Lms::at(50), async |j| {
        j.turn(&[1]).await;
        j.lms.set_volume(30);
        j.told(30, "One").await;
        assert_eq!(j.banners(), [52]);
        j.turn(&[1]).await;
        assert_eq!(j.lms.volume(), 54);
        assert_eq!(j.banners(), [52, 54]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn another_controller_wins_once_the_knob_rests() {
    joined_to(Lms::at(50), async |j| {
        j.turn(&[1]).await;
        j.lms.set_volume(30);
        j.told(30, "One").await;
        j.after(KNOB_HOLD).await;
        assert_eq!(j.banners(), [52, 30]);
        assert_eq!(j.sent(), ["52"], "the knob does not insist");
        j.turn(&[1]).await;
        assert_eq!(j.lms.volume(), 32);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_volume_set_elsewhere_shows_one_banner_and_a_repeated_one_none() {
    joined_to(Lms::at(50), async |j| {
        for track in 0..20 {
            j.told(50, &format!("Track {track}")).await;
        }
        assert!(j.banners().is_empty());
        for track in 0..20 {
            j.told(30, &format!("Track {track}")).await;
        }
        assert_eq!(j.banners(), [30]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_read_asked_before_a_volume_is_set_is_asked_again() {
    let lms = Lms::at(50);
    lms.hold("status");
    joined_to(lms, async |j| {
        j.told(50, "One").await;
        assert_eq!(j.reads(), 1);
        j.turn(&[1]).await;
        assert_eq!(j.reads(), 2);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_status_pushed_after_a_failure_shows_but_does_not_end_the_doubt() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("status");
        j.lms.refuse(Some("mixer"));
        j.turn(&[1]).await;
        j.lms.refuse(None);
        // Pushed before LMS applied the command.
        j.told(50, "One").await;
        assert_eq!(j.banners(), [52, 50]);
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52"]);
        j.lms.set_volume(52);
        j.lms.release();
        settle().await;
        assert_eq!(j.banners(), [52, 50, 52]);
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52", "54"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn statuses_pushed_in_a_row_leave_the_read_that_ends_the_doubt() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("status");
        j.lms.refuse(Some("mixer"));
        j.turn(&[1]).await;
        j.lms.refuse(None);
        for track in 0..5 {
            j.told(50, &format!("Track {track}")).await;
        }
        assert_eq!(j.reads(), 2);
        j.lms.release();
        settle().await;
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52", "52"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_overtaken_read_does_not_leave_an_older_volume() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("status");
        j.lms.refuse(Some("mixer"));
        j.turn(&[1]).await;
        j.lms.refuse(None);
        j.lms.set_volume(30);
        j.told(30, "One").await;
        j.lms.late.set(Some(Some(50)));
        j.lms.release();
        settle().await;
        assert_eq!(j.banners(), [52, 30, 50, 30]);
        assert_eq!(j.reads(), 3);
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52", "32"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_overtaken_read_without_a_volume_in_doubt_is_asked_again() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("status");
        j.lms.refuse(Some("mixer"));
        j.turn(&[1]).await;
        j.lms.refuse(None);
        j.told(50, "One").await;
        j.lms.late.set(Some(None));
        j.lms.release();
        settle().await;
        assert_eq!(j.reads(), 3);
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52", "52"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_volume_setting_turned_off_stops_the_knob_until_it_is_back() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("mixer");
        j.turn(&[1, 1]).await;
        j.lms.remove_volume();
        j.told_without_volume("One").await;
        j.lms.release();
        j.turn(&[1]).await;
        j.after(Duration::from_secs(30)).await;
        assert_eq!(j.sent(), ["52"]);
        assert_eq!(j.banners(), [52, 54]);
        j.lms.status.borrow_mut()["mixer volume"] = 40.into();
        j.told(40, "Two").await;
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52", "42"]);
        assert_eq!(j.banners(), [52, 54, 42]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_doubt_ends_with_the_volume_setting() {
    joined_to(Lms::at(50), async |j| {
        j.lms.refuse(Some("mixer"));
        j.lms.remove_volume();
        j.turn(&[1]).await;
        for track in 0..10 {
            j.told_without_volume(&format!("Track {track}")).await;
            j.after(Duration::from_secs(1)).await;
        }
        assert_eq!(j.reads(), 2);
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52"]);
        assert_eq!(j.banners(), [52]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_overtaken_read_that_fails_in_doubt_is_asked_again() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("status");
        j.lms.refuse(Some("mixer"));
        j.turn(&[1]).await;
        j.told(50, "One").await;
        j.lms.refuse(Some("status"));
        j.lms.release();
        settle().await;
        assert_eq!(j.reads(), 2);
        j.lms.refuse(None);
        j.after(REREAD.0).await;
        assert_eq!(j.reads(), 3);
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52", "52"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_status_pushed_while_a_retry_waits_asks_a_new_read_at_once() {
    joined_to(Lms::at(50), async |j| {
        j.lms.hold("mixer");
        j.turn(&[1]).await;
        j.lms.refuse(Some("status"));
        j.after(KNOB_HOLD).await;
        let reads = j.reads();
        j.lms.refuse(None);
        j.lms.release();
        j.lms.set_volume(52);
        j.told(50, "One").await;
        assert_eq!(j.reads(), reads + 1);
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52", "54"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_dropped_notch_asks_the_status_at_once_one_read_at_a_time() {
    let lms = Lms::at(50);
    lms.refuse(Some("status"));
    joined_to(lms, async |j| {
        j.lms.refuse(None);
        j.lms.hold("status");
        j.turn(&[3, 4, 5]).await;
        assert_eq!(j.reads(), 2);
        j.lms.release();
        settle().await;
        assert!(j.sent().is_empty(), "the dropped notches stay dropped");
        assert!(j.banners().is_empty());
        j.turn(&[1]).await;
        assert_eq!(j.sent(), ["52"]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_status_without_a_volume_leaves_the_notches_dead() {
    let lms = Lms::at(50);
    lms.status
        .borrow_mut()
        .as_object_mut()
        .unwrap()
        .remove("mixer volume");
    joined_to(lms, async |j| {
        j.turn(&[1]).await;
        assert!(j.sent().is_empty());
        assert!(j.banners().is_empty());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_notch_on_a_muted_player_sets_a_volume_from_zero() {
    for (notch, to) in [(1, 2), (-1, 0)] {
        let lms = Lms::at(50);
        lms.status.borrow_mut()["mixer volume"] = json!(-40);
        joined_to(lms, async |j| {
            j.turn(&[notch]).await;
            assert_eq!(j.banners(), [to]);
            assert_eq!(j.sent(), [to.to_string()]);
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_notch_of_the_knob_reaches_the_banner_of_the_screen() {
    joined_to(Lms::at(50), async |j| {
        let bridge = crate::ui::Bridge::new(|| {});
        let ring = crate::ui::RingKnob {
            of: watch::channel(KnobOf::Music).1,
            turns: Arc::default(),
            alarm: crate::power::Alarm {
                ringing: watch::channel(None).1,
                snoozed: watch::channel(None).1,
            },
        };
        let (turns, to_lms) = (j.turns.clone(), mpsc::channel(1).0);
        let mut knob =
            crate::ui::knob_to(turns, to_lms, Arc::default(), Arc::default(), bridge, ring);
        knob(&HalEvent::Knob { delta: 1 });
        settle().await;
        let mut model = Model::new(Lang::En, "");
        for update in j.posted.borrow().iter() {
            model.apply(update, Duration::ZERO);
        }
        assert_eq!(j.sent(), ["52"]);
        assert!(model.volume_shown(Duration::ZERO));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn knob_notches_with_no_server_to_join_are_drained() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, _posted, turns) = screen(dir.path(), Shown::default());
    let (_joined_tx, joined) = watch::channel(None);
    let connect = |_: &Server| -> (Lms, Lms) { panic!("nothing to join") };
    let follower = follow(automatic(), joined, 9000, connect, MAC, screen);
    let driver = async {
        settle().await;
        for _ in 0..turns.max_capacity() {
            turns.send(1).await.unwrap();
        }
        settle().await;
        assert_eq!(turns.capacity(), turns.max_capacity());
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
}

#[tokio::test(start_paused = true)]
async fn a_new_session_shows_its_own_network_state() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, _turns) = screen(dir.path(), Shown::default());
    let offline = LmsState {
        connection: ConnectionState::Retrying {
            attempt: 1,
            delay: Duration::from_secs(1),
        },
        now_playing: None,
        no_network: true,
        track_error: None,
    };
    LocalSet::new()
        .run_until(async {
            for state in [offline, connected(None)] {
                let (state_tx, rx) = watch::channel(LmsState::default());
                let rpc = Client::new(lms.clone(), MAC);
                let screen = &mut screen;
                let task = async move { session(rpc, rx, screen).await };
                let driver = async move {
                    state_tx.send_replace(state);
                    settle().await;
                };
                tokio::join!(task, driver);
            }
        })
        .await;
    let banner: Vec<_> = posted
        .borrow()
        .iter()
        .filter(|u| matches!(u, UiUpdate::Network(_)))
        .cloned()
        .collect();
    assert_eq!(banner, [UiUpdate::Network(false), UiUpdate::Network(true)]);
}

#[tokio::test(start_paused = true)]
async fn the_controller_moves_only_to_a_different_server() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, _posted, _turns) = screen(dir.path(), Shown::default());
    let (joined_tx, joined) = watch::channel(None);
    let hosts = Rc::new(RefCell::new(Vec::new()));
    let connect = {
        let hosts = hosts.clone();
        move |s: &Server| {
            hosts.borrow_mut().push(format!("{}:{}", s.host, s.port));
            (Lms::default(), Lms::default())
        }
    };
    let follower = follow(automatic(), joined, 9000, connect, MAC, screen);
    let driver = async {
        settle().await;
        for ip in [
            Some([10, 0, 0, 1]),
            None,
            Some([10, 0, 0, 1]),
            Some([10, 0, 0, 2]),
        ] {
            joined_tx.send_replace(ip.map(Ipv4Addr::from));
            settle().await;
        }
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
    assert_eq!(*hosts.borrow(), ["10.0.0.1:9000", "10.0.0.2:9000"]);
}

#[tokio::test(start_paused = true)]
async fn a_configured_server_is_kept_and_a_gone_player_ends_the_wait() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, _posted, _turns) = screen(dir.path(), Shown::default());
    let (joined_tx, joined) = watch::channel(None);
    let hosts = Rc::new(RefCell::new(Vec::new()));
    let connect = {
        let hosts = hosts.clone();
        move |s: &Server| {
            hosts.borrow_mut().push(s.host.clone());
            (Lms::default(), Lms::default())
        }
    };
    let follower = follow(named("lms.local"), joined, 9000, connect, MAC, screen);
    let driver = async {
        settle().await;
        joined_tx.send_replace(Some(Ipv4Addr::new(10, 0, 0, 9)));
        settle().await;
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
    assert_eq!(*hosts.borrow(), ["lms.local"]);

    let (screen, _posted, _turns) = screen_again(dir.path());
    let (joined_tx, joined) = watch::channel(None);
    drop(joined_tx);
    let connect = |_: &Server| -> (Lms, Lms) { panic!("nothing to join") };
    follow(automatic(), joined, 9000, connect, MAC, screen).await;
}

/// The server the player found.
fn automatic() -> watch::Receiver<ServerTarget> {
    watch::channel(ServerTarget::default()).1
}

fn chosen(host: &str) -> ServerTarget {
    ServerTarget {
        address: Some(ServerAddress {
            host: host.into(),
            port: 9000,
        }),
        answered: None,
    }
}

fn named(host: &str) -> watch::Receiver<ServerTarget> {
    watch::channel(chosen(host)).1
}

/// The hosts `follow` connects to.
fn hosts_of(hosts: &Rc<RefCell<Vec<String>>>) -> impl Fn(&Server) -> (Lms, Lms) + use<> {
    let hosts = hosts.clone();
    move |s| {
        hosts.borrow_mut().push(s.host.clone());
        (Lms::default(), Lms::default())
    }
}

#[tokio::test(start_paused = true)]
async fn a_chosen_server_replaces_the_joined_one_and_the_search_takes_over_again() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, _posted, _turns) = screen(dir.path(), Shown::default());
    let (joined_tx, joined) = watch::channel(Some(Ipv4Addr::new(10, 0, 0, 1)));
    let (target_tx, target) = watch::channel(ServerTarget::default());
    let hosts = Rc::new(RefCell::new(Vec::new()));
    let follower = follow(target, joined, 9000, hosts_of(&hosts), MAC, screen);
    let driver = async {
        settle().await;
        target_tx.send_replace(chosen("nas.lan"));
        settle().await;
        assert_eq!(*hosts.borrow(), ["10.0.0.1", "nas.lan"]);
        // The player joins the chosen server: it is already followed.
        joined_tx.send_replace(None);
        joined_tx.send_replace(Some(Ipv4Addr::new(10, 0, 0, 2)));
        settle().await;
        assert_eq!(hosts.borrow().len(), 2);
        target_tx.send_replace(ServerTarget {
            address: None,
            answered: Some(Ipv4Addr::new(10, 0, 0, 3)),
        });
        settle().await;
        assert_eq!(hosts.borrow()[2..], ["10.0.0.3"]);
        drop(target_tx);
        joined_tx.send_replace(Some(Ipv4Addr::new(10, 0, 0, 4)));
        settle().await;
        assert_eq!(hosts.borrow()[3..], ["10.0.0.4"]);
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
}

#[tokio::test(start_paused = true)]
async fn another_server_drops_all_that_belongs_to_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, posted, (turns, commands)) = commanded(dir.path(), Shown::default());
    screen.commands.in_flight = Some(Ticket {
        lane: Lane::Transport,
        seq: 1,
    });
    let cover = dir.path().join("cover");
    let (joined_tx, joined) = watch::channel(Some(Ipv4Addr::new(10, 0, 0, 1)));
    let connect = |_: &Server| (Lms::default(), Lms::default());
    let follower = follow(automatic(), joined, 9000, connect, MAC, screen);
    let emptied = |posted: &Posted| {
        let posted = posted.borrow();
        let at = posted
            .iter()
            .position(|u| matches!(u, UiUpdate::ServerChanged));
        at.map(|at| {
            posted[at + 1..]
                .iter()
                .any(|u| *u == UiUpdate::NowPlaying(NowPlaying::default()))
        })
    };
    let driver = async {
        settle().await;
        std::fs::write(&cover, "old").unwrap();
        // The same server after a cut: nothing is dropped.
        joined_tx.send_replace(None);
        joined_tx.send_replace(Some(Ipv4Addr::new(10, 0, 0, 1)));
        settle().await;
        assert_eq!(emptied(&posted), None);
        assert!(answers(&posted).is_empty());
        assert!(cover.exists());
        turns.send(3).await.unwrap();
        commands.send(ask(2, LmsAction::Play)).await.unwrap();
        joined_tx.send_replace(Some(Ipv4Addr::new(10, 0, 0, 2)));
        settle().await;
        assert_eq!(emptied(&posted), Some(true));
        let cut = Err(LmsFailure::Failed(CUT.into()));
        let refused = Err(LmsFailure::NotConnected);
        assert_eq!(answers(&posted), [(1, cut), (2, refused)]);
        assert_eq!(turns.capacity(), turns.max_capacity());
        assert!(!cover.exists());
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
}

#[tokio::test(start_paused = true)]
async fn what_the_sheet_asked_of_the_old_server_never_reaches_the_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let new = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let mut sheet = ItemMenuRequests::default();
    let action = MenuCommand {
        cmd: vec!["playlistcontrol".into()],
        ..MenuCommand::default()
    };
    let queued = |request| ToLms::Perform(request, tokio::time::Instant::now());
    let menu = sheet.open(MenuOf::Queued { track: 7, index: 0 });
    commands.send(queued(sheet.run(&action))).await.unwrap();
    commands.send(queued(menu)).await.unwrap();
    screen.leave();
    let refused = Err(LmsFailure::NotConnected);
    assert_eq!(answers(&posted), [(1, refused.clone()), (1, refused)]);
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(new.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            assert!(new.commands("playlistcontrol").is_empty());
            assert!(new.commands("trackinfo").is_empty());
            // The same action asked of the new server goes through.
            commands.send(queued(sheet.run(&action))).await.unwrap();
            settle().await;
            assert_eq!(new.commands("playlistcontrol").len(), 1);
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
}

fn screen_again(
    dir: &std::path::Path,
) -> (
    Screen<Shown, impl Fn(UiUpdate) + use<>>,
    Posted,
    mpsc::Sender<i32>,
) {
    screen(dir, Shown::default())
}

#[test]
fn no_screen_fetches_no_cover() {
    let none: Option<Shown> = None;
    assert_eq!(none.side(), None);
    assert!(none.resizes().is_none());
    none.clear();
    let images = CoverImages {
        cover: CoverRef::Artwork("c1".into()),
        size: 300,
        bytes: Vec::new(),
    };
    none.ahead(images.clone());
    let some = Some(Shown::default());
    assert_eq!(some.side(), Some(300));
    assert!(some.resizes().is_some());
    some.clear();
    some.ahead(images);
    assert_eq!(
        *some.as_ref().unwrap().0.borrow(),
        ["clear", "ahead Artwork(\"c1\") 300"]
    );
}

/// A session that shows `c1` at side 300, then runs `then` before it ends.
async fn playing_c1(lms: &Lms, shown: &Shown, then: impl AsyncFnOnce()) -> Posted {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, posted, _turns) = screen(dir.path(), shown.clone());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(Some(playing("A", Some("c1")))));
            settle().await;
            then().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    posted
}

#[tokio::test(start_paused = true)]
async fn a_resize_asks_the_cover_again_at_the_new_side_and_keeps_the_old_one_meanwhile() {
    let lms = Lms::default();
    let shown = Shown::default();
    playing_c1(&lms, &shown, async || {
        // A signal with the side unchanged asks nothing.
        shown.resize(300);
        settle().await;
        shown.resize(450);
        settle().await;
    })
    .await;
    assert_eq!(
        *shown.0.borrow(),
        ["show Artwork(\"c1\") 300", "show Artwork(\"c1\") 450"]
    );
    let gets = lms.gets.borrow();
    assert_eq!(gets.len(), 2);
    assert!(gets[1].contains("450"), "{gets:?}");
}

#[tokio::test(start_paused = true)]
async fn a_cover_not_found_at_the_new_side_keeps_the_one_shown() {
    let lms = Lms::default();
    let shown = Shown::default();
    playing_c1(&lms, &shown, async || {
        lms.no_covers.set(true);
        shown.resize(450);
        settle().await;
    })
    .await;
    assert_eq!(*shown.0.borrow(), ["show Artwork(\"c1\") 300"]);
    assert_eq!(lms.gets.borrow().len(), 2);
}

/// A session whose player state `then` drives.
async fn followed(lms: &Lms, shown: &Shown, then: impl AsyncFnOnce(&watch::Sender<LmsState>)) {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, _posted, _turns) = screen(dir.path(), shown.clone());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            then(&state_tx).await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
}

fn before(cover: &str, next: Option<&str>) -> LmsState {
    connected(Some(NowPlaying {
        next_cover: next.map(|c| CoverRef::Artwork(c.into())),
        ..playing(cover, Some(cover))
    }))
}

#[tokio::test(start_paused = true)]
async fn the_next_cover_is_ready_before_its_track_and_read_from_the_server_once() {
    let (lms, shown) = (Lms::default(), Shown::default());
    followed(&lms, &shown, async |state| {
        state.send_replace(before("c1", Some("c2")));
        tokio::time::sleep(AHEAD_AFTER - Duration::from_millis(1)).await;
        assert_eq!(*shown.0.borrow(), ["show Artwork(\"c1\") 300"]);
        settle().await;
        assert_eq!(shown.0.borrow()[1..], ["ahead Artwork(\"c2\") 300"]);
        state.send_replace(before("c2", None));
        settle().await;
        tokio::time::sleep(2 * AHEAD_AFTER).await;
    })
    .await;
    assert_eq!(shown.0.borrow()[2..], ["show Artwork(\"c2\") 300"]);
    assert_eq!(lms.gets.borrow().len(), 2);
}

/// Two files of 8 MiB at once would pass the memory bound.
#[tokio::test(start_paused = true)]
async fn the_next_cover_is_not_read_while_the_current_one_is() {
    let (lms, shown) = (Lms::default(), Shown::default());
    followed(&lms, &shown, async |state| {
        lms.slow_covers.send_replace(true);
        state.send_replace(before("c1", Some("c2")));
        tokio::time::sleep(4 * AHEAD_AFTER).await;
        assert_eq!(lms.gets.borrow().len(), 1);
        lms.slow_covers.send_replace(false);
        tokio::time::sleep(2 * AHEAD_AFTER).await;
    })
    .await;
    assert_eq!(
        *shown.0.borrow(),
        ["show Artwork(\"c1\") 300", "ahead Artwork(\"c2\") 300"]
    );
}

#[tokio::test(start_paused = true)]
async fn an_edited_queue_changes_the_next_cover() {
    let (lms, shown) = (Lms::default(), Shown::default());
    followed(&lms, &shown, async |state| {
        state.send_replace(before("c1", Some("c2")));
        tokio::time::sleep(AHEAD_AFTER / 2).await;
        state.send_replace(before("c1", Some("c3")));
        tokio::time::sleep(2 * AHEAD_AFTER).await;
        state.send_replace(before("c1", Some("c4")));
        tokio::time::sleep(2 * AHEAD_AFTER).await;
        state.send_replace(before("c1", None));
        tokio::time::sleep(2 * AHEAD_AFTER).await;
    })
    .await;
    assert_eq!(
        *shown.0.borrow(),
        [
            "show Artwork(\"c1\") 300",
            "ahead Artwork(\"c3\") 300",
            "ahead Artwork(\"c4\") 300",
        ]
    );
    assert_eq!(lms.gets.borrow().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn tracks_skipped_quickly_ask_no_next_cover_but_the_last_one() {
    let (lms, shown) = (Lms::default(), Shown::default());
    followed(&lms, &shown, async |state| {
        for i in 0..10 {
            state.send_replace(before(&format!("c{i}"), Some(&format!("c{}", i + 1))));
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        tokio::time::sleep(2 * AHEAD_AFTER).await;
    })
    .await;
    let mut want: Vec<_> = (0..10)
        .map(|i| format!("show Artwork(\"c{i}\") 300"))
        .collect();
    want.push("ahead Artwork(\"c10\") 300".into());
    assert_eq!(*shown.0.borrow(), want);
}

#[tokio::test(start_paused = true)]
async fn no_next_cover_is_asked_for_the_same_picture_nor_after_a_failure() {
    let (lms, shown) = (Lms::default(), Shown::default());
    followed(&lms, &shown, async |state| {
        state.send_replace(before("c1", Some("c1")));
        tokio::time::sleep(2 * AHEAD_AFTER).await;
        assert_eq!(lms.gets.borrow().len(), 1);
        lms.no_covers.set(true);
        state.send_replace(before("c1", Some("c2")));
        tokio::time::sleep(4 * AHEAD_AFTER).await;
        assert_eq!(lms.gets.borrow().len(), 2);
        lms.no_covers.set(false);
        state.send_replace(before("c2", None));
        settle().await;
    })
    .await;
    assert_eq!(
        *shown.0.borrow(),
        ["show Artwork(\"c1\") 300", "show Artwork(\"c2\") 300"]
    );
}

#[tokio::test(start_paused = true)]
async fn a_resize_asks_the_next_cover_again_at_the_new_side() {
    let (lms, shown) = (Lms::default(), Shown::default());
    followed(&lms, &shown, async |state| {
        state.send_replace(before("c1", Some("c2")));
        tokio::time::sleep(2 * AHEAD_AFTER).await;
        shown.resize(450);
        tokio::time::sleep(2 * AHEAD_AFTER).await;
    })
    .await;
    assert_eq!(
        *shown.0.borrow(),
        [
            "show Artwork(\"c1\") 300",
            "ahead Artwork(\"c2\") 300",
            "show Artwork(\"c1\") 450",
            "ahead Artwork(\"c2\") 450",
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn the_update_leaving_the_io_thread_is_already_composed() {
    let lms = Lms::open();
    let shown = Shown::default();
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, posted, _turns) = screen(dir.path(), shown.clone());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    let mut np = playing("Premie\u{300}re lueur", None);
    np.player_name = "Cuisine\u{301}".into();
    let track = np.track.as_mut().unwrap();
    track.artist = "O\u{308}rjan Nu\u{301}n\u{303}ez".into();
    track.album = "E\u{301}te\u{301} a\u{300} Zu\u{308}rich".into();
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(Some(np)));
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let posted = posted.borrow();
    let Some(UiUpdate::NowPlaying(np)) =
        posted.iter().find(|u| matches!(u, UiUpdate::NowPlaying(_)))
    else {
        panic!("no now playing in {posted:?}");
    };
    let track = np.track.as_ref().unwrap();
    assert_eq!(np.player_name, "Cuisin\u{e9}");
    assert_eq!(track.title, "Premi\u{e8}re lueur");
    assert_eq!(track.artist, "\u{d6}rjan N\u{fa}\u{f1}ez");
    assert_eq!(track.album, "\u{c9}t\u{e9} \u{e0} Z\u{fc}rich");
}

#[test]
fn a_string_already_composed_is_not_copied() {
    let mut np = playing("Premi\u{e8}re lueur", None);
    let before = np.track.as_ref().unwrap().title.as_ptr();
    composed(&mut np);
    assert_eq!(np.track.as_ref().unwrap().title.as_ptr(), before);
    let mut np = NowPlaying::default();
    composed(&mut np);
    assert_eq!(np, NowPlaying::default());
}

#[tokio::test(start_paused = true)]
async fn a_browse_menu_leaves_the_io_thread_composed() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            let root = LmsAction::RootMenu { start: 0, count: 1 };
            commands.send(ask(1, root)).await.unwrap();
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let answers = answers(&posted);
    let [(1, Ok(LmsReply::Menu(page)))] = answers.as_slice() else {
        panic!("no menu answer in {answers:?}");
    };
    assert_eq!(page.items[0].text, "\u{c9}t\u{e9} \u{e0} Z\u{fc}rich");
    let input = page.items[0].input.as_ref().unwrap();
    assert_eq!(input.title.as_deref(), Some("Cherch\u{e9}"));
}

#[test]
fn a_menu_title_is_composed() {
    let mut page = MenuPage {
        title: Some("Re\u{301}cents".into()),
        items: vec![MenuItem {
            text: "Nin\u{303}o".into(),
            ..MenuItem::default()
        }],
        ..MenuPage::default()
    };
    composed_menu(&mut page);
    assert_eq!(page.title.as_deref(), Some("R\u{e9}cents"));
    assert_eq!(page.items[0].text, "Ni\u{f1}o");
}

#[test]
fn the_texts_of_an_item_menu_are_composed() {
    let mut menu = ItemMenu {
        title: Some("Re\u{301}cents".into()),
        entries: vec![ItemEntry {
            text: "Nin\u{303}o".into(),
            command: MenuCommand::default(),
        }],
        ..ItemMenu::default()
    };
    composed_item_menu(&mut menu);
    assert_eq!(menu.title.as_deref(), Some("R\u{e9}cents"));
    assert_eq!(menu.entries[0].text, "Ni\u{f1}o");
}

#[tokio::test]
async fn the_first_name_found_comes_back_composed() {
    let rpc = Client::new(Lms::open(), MAC);
    let request = LmsRequest {
        ticket: transport(1),
        action: LmsAction::Found {
            category: SearchCategory::Artists,
            words: "nunez".into(),
        },
    };
    let (_, _, result) = run(&rpc, request, Instant::now(), Ok(())).await;
    let Ok(LmsReply::Found(found)) = result else {
        panic!("{result:?}");
    };
    assert_eq!(found.count, 1);
    assert_eq!(found.first.as_deref(), Some("Nu\u{f1}ez"));
}

#[tokio::test]
async fn an_item_menu_and_a_refusal_come_back_composed() {
    let rpc = Client::new(Lms::open(), MAC);
    let mut requests = ItemMenuRequests::default();
    let open = requests.open(MenuOf::Queued { track: 7, index: 0 });
    let (_, _, result) = run(&rpc, open, Instant::now(), Ok(())).await;
    let Ok(LmsReply::ItemMenu(menu)) = result else {
        panic!("{result:?}");
    };
    assert_eq!(menu.entries[0].text, "Plus d\u{2019}\u{e9}t\u{e9}");

    let delete = requests.run(&MenuCommand {
        cmd: vec!["playlist".into(), "delete".into(), "0".into()],
        ..MenuCommand::default()
    });
    let (_, _, result) = run(&rpc, delete, Instant::now(), Ok(())).await;
    let Err(LmsFailure::Failed(why)) = result else {
        panic!("{result:?}");
    };
    assert!(why.contains("R\u{e9}seau coup\u{e9}"), "{why}");
}

#[test]
fn a_menu_page_over_the_page_size_is_cut() {
    let mut page = MenuPage {
        items: vec![MenuItem::default(); MENU_PAGE as usize + 5],
        ..MenuPage::default()
    };
    composed_menu(&mut page);
    assert_eq!(page.items.len(), MENU_PAGE as usize);
}

fn ask(seq: u64, action: LmsAction) -> ToLms {
    let request = LmsRequest {
        ticket: transport(seq),
        action,
    };
    ToLms::Perform(request, tokio::time::Instant::now())
}

fn transport(seq: u64) -> Ticket {
    Ticket {
        lane: Lane::Transport,
        seq,
    }
}

fn answers(posted: &Posted) -> Vec<(u64, Result<LmsReply, LmsFailure>)> {
    let posted = posted.borrow();
    posted
        .iter()
        .filter_map(|u| match u {
            UiUpdate::Answer(a) => Some((a.ticket.seq, a.result.clone())),
            _ => None,
        })
        .collect()
}

fn retrying() -> LmsState {
    LmsState {
        connection: ConnectionState::Retrying {
            attempt: 1,
            delay: Duration::from_secs(30),
        },
        ..LmsState::default()
    }
}

#[tokio::test(start_paused = true)]
async fn commands_reach_lms_one_at_a_time_in_the_order_asked() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::default();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            commands.send(ask(1, LmsAction::Pause)).await.unwrap();
            commands.send(ask(2, LmsAction::Next)).await.unwrap();
            commands
                .send(ask(3, LmsAction::Seek(Duration::from_millis(61_500))))
                .await
                .unwrap();
            settle().await;
            // The read on connect and the first command only: the others wait their turn.
            assert_eq!(lms.sent.borrow().len(), 2);
            // The status after the pause goes before the next command.
            for answered in [0, 1, 1, 2] {
                lms.gate.add_permits(1);
                settle().await;
                assert_eq!(answers(&posted).len(), answered);
            }
            lms.gate.add_permits(1);
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let sent: Vec<Vec<String>> = lms.sent.borrow()[1..].to_vec();
    assert_eq!(
        sent,
        [
            vec!["pause", "1"],
            vec!["status", "-", "2", "tags:aAlKcdju", "alarmData:1"],
            vec!["playlist", "index", "+1"],
            vec!["time", "61.500"],
            vec!["status", "-", "2", "tags:aAlKcdju", "alarmData:1"],
        ]
    );
    let done = |seq| (seq, Ok(LmsReply::Done));
    assert_eq!(answers(&posted), [done(1), done(2), done(3)]);
}

#[tokio::test(start_paused = true)]
async fn the_alarm_learns_of_a_deletion_the_server_did_and_of_no_other() {
    let dir = tempfile::tempdir().unwrap();
    for (fail, told) in [
        (false, Some(AlarmInput::Deleted("b1e5".into()))),
        (true, None),
    ] {
        let lms = Lms::open();
        lms.no_alarms.set(fail);
        let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
        let (tell, mut news) = crate::alarm::server_news();
        screen.alarm = tell;
        let (state_tx, state) = watch::channel(LmsState::default());
        let rpc = Client::new(lms.clone(), MAC);
        LocalSet::new()
            .run_until(async {
                let task = tokio::task::spawn_local(async move {
                    session(rpc, state, &mut screen).await;
                });
                state_tx.send_replace(connected(None));
                settle().await;
                let id = "b1e5".to_owned();
                commands
                    .send(ask(1, LmsAction::AlarmDelete { id }))
                    .await
                    .unwrap();
                settle().await;
                drop(state_tx);
                task.await.unwrap();
            })
            .await;
        assert_eq!(answers(&posted).len(), 1);
        assert_eq!(answers(&posted)[0].1.is_err(), fail);
        let deleted = std::iter::from_fn(|| news.inputs.try_recv().ok().map(|n| n.input))
            .find(|i| matches!(i, AlarmInput::Deleted(_)));
        assert_eq!(deleted, told, "{fail}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_alarm_is_given_what_lms_took_with_the_switch_and_nothing_when_refused() {
    let dir = tempfile::tempdir().unwrap();
    let off = AlarmSpec {
        days: vec![1],
        ..AlarmSpec::default()
    };
    let on = AlarmSpec {
        enabled: true,
        ..off.clone()
    };
    let turn_on = LmsAction::AlarmTurnOn {
        id: "a".into(),
        spec: on.clone(),
    };
    let left_off =
        |answer: &Result<LmsReply, LmsFailure>| matches!(answer, Err(LmsFailure::AlarmsLeftOff(_)));
    let update = LmsAction::AlarmUpdate {
        id: "a".into(),
        spec: on.clone(),
    };
    let took = |id: &str, spec: &AlarmSpec, turned_on| {
        let alarm = LmsAlarm {
            id: id.into(),
            station: None,
            spec: spec.clone(),
        };
        AlarmInput::Accepted(Accepted {
            alarm: LocalAlarm::from(&alarm),
            replaces: Vec::new(),
            turned_on,
        })
    };
    let add = LmsAction::AlarmAdd;
    let current = AlarmSpec {
        url: Some(melosik_core::CURRENT_PLAYLIST.into()),
        ..on.clone()
    };
    for (action, no_alarms, no_switch, told) in [
        (turn_on.clone(), false, false, Some(took("a", &on, true))),
        (turn_on.clone(), false, true, Some(took("a", &on, false))),
        (turn_on, true, false, None),
        (add(on.clone()), false, false, Some(took("new1", &on, true))),
        // The copy keeps the current playlist as LMS lists it: no URL.
        (add(current), false, false, Some(took("new1", &on, true))),
        (add(on.clone()), false, true, Some(took("new1", &on, false))),
        (add(on.clone()), true, false, None),
        (
            add(off.clone()),
            false,
            false,
            Some(took("new1", &off, false)),
        ),
        (update.clone(), false, false, Some(took("a", &on, false))),
        (update, true, false, None),
    ] {
        let lms = Lms::open();
        lms.no_alarms.set(no_alarms);
        lms.no_switch.set(no_switch);
        let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
        let (tell, mut news) = crate::alarm::server_news();
        screen.alarm = tell;
        let (state_tx, state) = watch::channel(LmsState::default());
        let rpc = Client::new(lms.clone(), MAC);
        let sent = action.clone();
        LocalSet::new()
            .run_until(async {
                let task = tokio::task::spawn_local(async move {
                    session(rpc, state, &mut screen).await;
                });
                state_tx.send_replace(connected(None));
                settle().await;
                commands.send(ask(1, sent)).await.unwrap();
                settle().await;
                drop(state_tx);
                task.await.unwrap();
            })
            .await;
        let answers = answers(&posted);
        assert_eq!(answers.len(), 1, "{action:?}");
        assert_eq!(answers[0].1.is_err(), no_alarms || no_switch, "{action:?}");
        assert_eq!(left_off(&answers[0].1), no_switch, "{action:?}");
        let heard: Vec<_> =
            std::iter::from_fn(|| news.inputs.try_recv().ok().map(|n| n.input)).collect();
        // Told of the change before LMS is asked, whatever LMS answers.
        let changing = (!matches!(action, LmsAction::AlarmAdd(_)))
            .then(|| AlarmInput::Changing("a".to_owned()));
        let expected: Vec<_> = changing.into_iter().chain(told.clone()).collect();
        assert_eq!(heard, expected, "{action:?}");
        let on = matches!(&told, Some(AlarmInput::Accepted(a)) if a.turned_on);
        let switched = lms.commands("playerpref").len();
        assert_eq!(switched, usize::from(on || no_switch), "{action:?}");
    }
}

/// The other way round, the screen would drop its own state before the copy has the new one.
#[tokio::test(start_paused = true)]
async fn the_alarm_has_what_lms_took_before_the_screen_is_answered() {
    let id = || "a".to_owned();
    let update = LmsAction::AlarmUpdate {
        id: id(),
        spec: AlarmSpec {
            days: vec![1],
            ..AlarmSpec::default()
        },
    };
    for action in [update, LmsAction::AlarmDelete { id: id() }] {
        let dir = tempfile::tempdir().unwrap();
        let (screen, _, (_turns, commands)) = commanded(dir.path(), Shown::default());
        let (alarm, news) = crate::alarm::server_news();
        let inputs = RefCell::new(news.inputs);
        let heard = Rc::new(RefCell::new(Vec::new()));
        let at_answer = heard.clone();
        let mut screen = Screen {
            covers: screen.covers,
            cache: screen.cache,
            post: move |u| {
                if matches!(u, UiUpdate::Answer(_)) {
                    let mut inputs = inputs.borrow_mut();
                    let changing = inputs.try_recv().ok().map(|n| n.input);
                    assert_eq!(changing, Some(AlarmInput::Changing("a".into())));
                    let told = inputs.try_recv().ok().map(|n| n.input);
                    at_answer.borrow_mut().push(told);
                }
            },
            turns: screen.turns,
            commands: screen.commands,
            thumbs: None,
            waveforms: None,
            alarm,
            standby: Standby::default(),
            kept: KeptPause::default(),
            knob: Knob::default(),
        };
        let (state_tx, state) = watch::channel(LmsState::default());
        let rpc = Client::new(Lms::open(), MAC);
        LocalSet::new()
            .run_until(async {
                let task = tokio::task::spawn_local(async move {
                    session(rpc, state, &mut screen).await;
                });
                state_tx.send_replace(connected(None));
                settle().await;
                commands.send(ask(1, action.clone())).await.unwrap();
                settle().await;
                drop(state_tx);
                task.await.unwrap();
            })
            .await;
        let heard = heard.take();
        assert!(
            matches!(
                heard[..],
                [Some(AlarmInput::Accepted(_) | AlarmInput::Deleted(_))]
            ),
            "{action:?}: {heard:?}"
        );
    }
}

/// The alarm turns off by itself, over another connection, what rang without the server.
#[tokio::test(start_paused = true)]
async fn an_alarm_is_changed_once_the_order_of_the_alarm_itself_is_over() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let rpc = Client::new(lms.clone(), MAC);
    let (mut screen, _posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let alarm = screen.alarm.clone();
    let order = alarm.changing(Vec::new()).await;
    let (state_tx, state) = watch::channel(LmsState::default());
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            let delete = LmsAction::AlarmDelete { id: "a".into() };
            commands.send(ask(1, delete)).await.unwrap();
            settle().await;
            assert_eq!(lms.commands("alarm").len(), 0);
            drop(order);
            settle().await;
            assert_eq!(lms.commands("alarm").len(), 1);
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
}

#[test]
fn a_replacement_changes_the_alarm_and_the_copy_left_of_it() {
    let replace = |copy: Option<&str>| LmsAction::AlarmReplace {
        id: "a".into(),
        copy: copy.map(Into::into),
        spec: AlarmSpec::default(),
        default: Some(35),
        keep: false,
    };
    assert_eq!(changed_alarms(&replace(None)), ["a"]);
    assert_eq!(changed_alarms(&replace(Some("b"))), ["b", "a"]);
    let add = LmsAction::AlarmAdd(AlarmSpec::default());
    assert_eq!(changed_alarms(&add), [""; 0]);
}

#[test]
fn the_alarm_learns_which_alarms_a_replacement_left() {
    let replace = |copy: Option<&str>, keep| LmsAction::AlarmReplace {
        id: "a".into(),
        copy: copy.map(Into::into),
        spec: AlarmSpec::default(),
        default: Some(35),
        keep,
    };
    let done = |id: &str| Ok(LmsReply::AlarmId(id.into()));
    let left = |copy: &str| {
        Err(RpcError::AlarmLeft {
            copy: copy.into(),
            why: "timeout".into(),
        })
    };
    // The alarm LMS has now, its volume, and those deleted for it.
    for (action, result, id, volume, gone) in [
        (replace(None, false), done("new1"), "new1", None, vec!["a"]),
        (
            replace(Some("b"), false),
            done("b"),
            "b",
            Some(35),
            vec!["a"],
        ),
        // The copy of the last try was gone too, a new one was added.
        (
            replace(Some("b"), false),
            done("new1"),
            "new1",
            None,
            vec!["b", "a"],
        ),
        (replace(None, true), done("a"), "a", Some(35), vec![]),
        (
            replace(Some("b"), true),
            done("a"),
            "a",
            Some(35),
            vec!["b"],
        ),
        (replace(None, false), left("new1"), "new1", None, vec![]),
        (replace(Some("b"), false), left("b"), "b", Some(35), vec![]),
        (replace(Some("b"), true), left("b"), "a", Some(35), vec![]),
    ] {
        let case = format!("{action:?} {result:?}");
        let After::Accepted(accepted) = after(action, &result) else {
            panic!("{case}");
        };
        assert_eq!(accepted.alarm.id, id, "{case}");
        assert_eq!(accepted.alarm.volume, volume, "{case}");
        assert_eq!(accepted.replaces, gone, "{case}");
        assert!(!accepted.turned_on, "{case}");
    }
    let refused = Err(RpcError::UnknownAlarm("a".into()));
    assert!(matches!(
        after(replace(None, false), &refused),
        After::Nothing
    ));
}

#[test]
fn a_source_picked_reaches_the_local_alarm_with_its_name() {
    let spec = AlarmSpec {
        url: Some("db:album.title=Kind".into()),
        picked: Some("Kind of Blue".into()),
        ..AlarmSpec::default()
    };
    let update = LmsAction::AlarmUpdate {
        id: "a".into(),
        spec: spec.clone(),
    };
    let replace = LmsAction::AlarmReplace {
        id: "a".into(),
        copy: None,
        spec: spec.clone(),
        default: Some(35),
        keep: false,
    };
    for (action, reply) in [
        (LmsAction::AlarmAdd(spec), LmsReply::AlarmId("a".into())),
        (update, LmsReply::Done),
        (replace, LmsReply::AlarmId("new1".into())),
    ] {
        let After::Accepted(accepted) = after(action, &Ok(reply)) else {
            panic!("not accepted");
        };
        assert_eq!(accepted.alarm.url.as_deref(), Some("db:album.title=Kind"));
        assert_eq!(accepted.alarm.station.as_deref(), Some("Kind of Blue"));
    }
}

/// The alarm "a" given back to the default volume.
fn replace_a() -> LmsAction {
    LmsAction::AlarmReplace {
        id: "a".into(),
        copy: None,
        spec: AlarmSpec {
            time: Duration::from_secs(7 * 3600),
            days: vec![1],
            enabled: true,
            repeat: true,
            volume: None,
            url: Some("u".into()),
            shuffle: Some(1),
            picked: None,
        },
        default: Some(35),
        keep: false,
    }
}

#[tokio::test(start_paused = true)]
async fn an_alarm_that_sounds_when_its_command_leaves_the_queue_is_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let args = |head: &[&str], volume: &[&str]| {
        let times = ["time:25200", "dow:1", "enabled:1", "repeat:1"];
        [head, &times, volume, &["shufflemode:1", "url:u"]]
            .concat()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let delete = ["alarm", "delete", "id:a"].map(str::to_owned).to_vec();
    for (kept, id, expected) in [
        (
            "a",
            "a",
            vec![args(&["alarm", "update", "id:a"], &["volume:35"])],
        ),
        ("b", "new1", vec![args(&["alarm", "add"], &[]), delete]),
    ] {
        let lms = Lms::default();
        let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
        let (tell, mut news) = crate::alarm::server_news();
        screen.alarm = tell;
        let (state_tx, state) = watch::channel(LmsState::default());
        let rpc = Client::new(lms.clone(), MAC);
        LocalSet::new()
            .run_until(async {
                let task = tokio::task::spawn_local(async move {
                    session(rpc, state, &mut screen).await;
                });
                state_tx.send_replace(connected(None));
                settle().await;
                commands.send(ask(1, LmsAction::Pause)).await.unwrap();
                commands.send(ask(2, replace_a())).await.unwrap();
                settle().await;
                // It starts to sound while its command waits behind the first one.
                news.kept.send_replace(vec![kept.into()]);
                lms.gate.add_permits(Semaphore::MAX_PERMITS);
                settle().await;
                drop(state_tx);
                task.await.unwrap();
            })
            .await;
        assert_eq!(lms.commands("alarm"), expected);
        assert_eq!(answers(&posted)[1], (2, Ok(LmsReply::AlarmId(id.into()))));
        let deleted = std::iter::from_fn(|| news.inputs.try_recv().ok().map(|n| n.input))
            .any(|i| matches!(i, AlarmInput::Deleted(_)));
        assert!(!deleted, "the next list hands the ring over");
    }
}

#[tokio::test(start_paused = true)]
async fn an_alarm_command_cut_with_its_session_reads_the_alarms_again() {
    for (lane, read) in [
        (Lane::Alarms, true),
        (Lane::AlarmDefault, true),
        (Lane::Transport, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut screen, posted, _inputs) = commanded(dir.path(), Shown::default());
        let (tell, news) = crate::alarm::server_news();
        screen.alarm = tell;
        screen.commands.in_flight = Some(Ticket { lane, seq: 7 });
        let (joined_tx, joined) = watch::channel(Some(Ipv4Addr::new(10, 0, 0, 1)));
        let connect = |_: &Server| (Lms::default(), Lms::default());
        let follower = follow(automatic(), joined, 9000, connect, MAC, screen);
        let driver = async {
            settle().await;
            assert_eq!(answers(&posted), []);
            joined_tx.send_replace(Some(Ipv4Addr::new(10, 0, 0, 2)));
            settle().await;
            let cut = Err(LmsFailure::Failed(CUT.into()));
            assert_eq!(answers(&posted), [(7, cut)]);
            let resync =
                tokio::time::timeout(Duration::from_millis(1), news.tell.resync.notified());
            assert_eq!(resync.await.is_ok(), read, "{lane:?}");
        };
        tokio::select! {
            () = follower => panic!("follow ended"),
            () = driver => {}
        }
    }
}

/// The usual server of the copy, at `10.0.0.<at>`.
fn usual(at: u8) -> CopyOwner {
    let address = std::net::Ipv4Addr::new(10, 0, 0, at);
    CopyOwner {
        usual: Some(melosik_alarm::KnownServer {
            uuid: Some("a".into()),
            address,
            name: Some("Salon".into()),
            chosen: None,
        }),
        ..CopyOwner::default()
    }
}

fn delete_alarm(seq: u64, lane: Lane) -> ToLms {
    let ToLms::Perform(mut request, at) = ask(seq, LmsAction::AlarmDelete { id: "a1".into() })
    else {
        unreachable!()
    };
    request.ticket.lane = lane;
    ToLms::Perform(request, at)
}

#[tokio::test(start_paused = true)]
async fn only_the_usual_server_is_asked_to_change_an_alarm() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (tell, news) = crate::alarm::server_news();
    let here = std::net::Ipv4Addr::new(10, 0, 0, 9);
    screen.alarm = tell.of(here);
    news.copy.send_replace(CopyOwner {
        away: true,
        ..usual(1)
    });
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            for command in [
                delete_alarm(1, Lane::Alarms),
                delete_alarm(2, Lane::AlarmDefault),
                ask(3, LmsAction::Next),
            ] {
                commands.send(command).await.unwrap();
                settle().await;
            }
            assert!(lms.commands("alarm").is_empty());
            // The usual server is at this address now.
            news.copy.send_replace(CopyOwner {
                at: Some(here),
                ..usual(9)
            });
            commands.send(delete_alarm(4, Lane::Alarms)).await.unwrap();
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    assert_eq!(lms.commands("alarm").len(), 1);
    let refused = |seq| (seq, Err(LmsFailure::NotConnected));
    let answers = answers(&posted);
    assert_eq!(answers[..2], [refused(1), refused(2)]);
    assert!(answers[2..].iter().all(|(_, a)| a.is_ok()), "{answers:?}");
    assert_eq!(answers.len(), 4);
}

#[test]
fn what_a_session_says_names_its_server() {
    let (tell, mut news) = crate::alarm::server_news();
    let ip = std::net::Ipv4Addr::new(10, 0, 0, 9);
    tell.of(ip).server_alarm(None);
    tell.server_alarm(None);
    let from: Vec<_> = std::iter::from_fn(|| news.inputs.try_recv().ok().map(|n| n.from)).collect();
    assert_eq!(from, [Some(ip), None]);
}

#[tokio::test(start_paused = true)]
async fn a_command_while_not_connected_is_answered_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(LmsState {
                connection: ConnectionState::Connecting,
                ..LmsState::default()
            });
            settle().await;
            commands.send(ask(1, LmsAction::Play)).await.unwrap();
            commands.send(ToLms::Reconnect).await.unwrap();
            commands.send(ask(2, LmsAction::Next)).await.unwrap();
            settle().await;
            assert_eq!(commands.capacity(), commands.max_capacity());
            state_tx.send_replace(connected(None));
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let failed = |seq| (seq, Err(LmsFailure::NotConnected));
    assert_eq!(answers(&posted), [failed(1), failed(2)]);
    assert!(lms.commands("play").is_empty());
    assert!(lms.commands("playlist").is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_failed_command_is_answered_with_why() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            // The fake answers {} where the new alarm's id is expected.
            let action = LmsAction::AlarmAdd(AlarmSpec::default());
            commands.send(ask(7, action)).await.unwrap();
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let answers = answers(&posted);
    assert_eq!(answers.len(), 1);
    assert!(matches!(&answers[0], (7, Err(LmsFailure::Failed(_)))));
}

fn at(seconds: &str) -> Value {
    json!({"mode": "play", "time": seconds, "playlist_cur_index": "0", "playlist_loop": [
        {"playlist index": 0, "title": "Long", "duration": "60"}]})
}

fn elapsed(posted: &Posted) -> Vec<Duration> {
    let posted = posted.borrow();
    posted
        .iter()
        .filter_map(|u| match u {
            UiUpdate::NowPlaying(np) => Some(np.elapsed),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_seek_done_reads_the_status_again_since_lms_pushes_none() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    *lms.status.borrow_mut() = at("3");
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            commands.send(ask(1, LmsAction::Next)).await.unwrap();
            settle().await;
            assert_eq!(lms.commands("status").len(), 1, "no read after a next");
            *lms.status.borrow_mut() = at("48.2");
            commands
                .send(ask(2, LmsAction::Seek(Duration::from_secs(48))))
                .await
                .unwrap();
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    assert_eq!(lms.commands("status").len(), 2);
    assert_eq!(
        elapsed(&posted),
        [Duration::from_secs(3), Duration::from_millis(48_200)]
    );
    let done = |seq| (seq, Ok(LmsReply::Done));
    assert_eq!(answers(&posted), [done(1), done(2)]);
}

#[tokio::test(start_paused = true)]
async fn a_request_that_waited_past_the_timeout_is_answered_expired_unsent() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::default();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            // A stalled LMS: the first next hangs while the user keeps tapping.
            commands.send(ask(1, LmsAction::Next)).await.unwrap();
            commands.send(ask(2, LmsAction::Next)).await.unwrap();
            tokio::time::sleep(EXPIRY - Duration::from_secs(1)).await;
            commands.send(ask(3, LmsAction::Next)).await.unwrap();
            tokio::time::sleep(Duration::from_secs(2)).await;
            // LMS answers again: the read on connect, then the first next.
            lms.gate.add_permits(Semaphore::MAX_PERMITS);
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    assert_eq!(
        lms.commands("playlist").len(),
        2,
        "the first and the recent one"
    );
    assert_eq!(
        answers(&posted),
        [
            (1, Ok(LmsReply::Done)),
            (2, Err(LmsFailure::Expired)),
            (3, Ok(LmsReply::Done)),
        ]
    );
}

fn item_menu(seq: u64) -> ToLms {
    menu_of(seq, 7)
}

fn menu_of(seq: u64, track: i64) -> ToLms {
    let request = LmsRequest {
        ticket: Ticket {
            lane: Lane::ItemMenu,
            seq,
        },
        action: LmsAction::ItemMenu(MenuOf::Queued { track, index: 0 }),
    };
    ToLms::Perform(request, tokio::time::Instant::now())
}

#[tokio::test(start_paused = true)]
async fn a_menu_holds_up_no_key_and_dropped_takes_no_other_command_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::default();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (tell, dropped) = watch::channel(Dropped::default());
    screen.commands = screen.commands.dropping(dropped);
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
                screen.commands.abandon(&screen.post)
            });
            state_tx.send_replace(connected(None));
            settle().await;
            // LMS answers nothing below but what a permit lets through.
            commands.send(item_menu(1)).await.unwrap();
            commands.send(item_menu(2)).await.unwrap();
            commands.send(ask(1, LmsAction::Pause)).await.unwrap();
            settle().await;
            assert_eq!(lms.commands("pause").len(), 1, "beside the menu");
            let given_up = [(Lane::ItemMenu, 1, false)];
            assert_eq!(answered(&posted), given_up, "for the second");

            // The menu closes while the command is performed: the command stays.
            tell.send_replace(Dropped::from([(Lane::ItemMenu, 2)]));
            settle().await;
            lms.gate.add_permits(100);
            settle().await;
            assert_eq!(answered(&posted)[1..], [(Lane::Transport, 1, true)]);
            assert_eq!(lms.commands("trackinfo").len(), 1, "the same item");

            // One that LMS refuses is answered, one the session leaves behind too.
            lms.refuse(Some("trackinfo"));
            commands.send(item_menu(3)).await.unwrap();
            settle().await;
            assert_eq!(answered(&posted)[2..], [(Lane::ItemMenu, 3, false)]);
            lms.hold("trackinfo");
            commands.send(item_menu(4)).await.unwrap();
            settle().await;
            drop(state_tx);
            assert_eq!(task.await.unwrap(), None);
            assert_eq!(answered(&posted)[3..], [(Lane::ItemMenu, 4, false)]);
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn two_item_menus_are_never_asked_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (tell, dropped) = watch::channel(Dropped::default());
    screen.commands = screen.commands.dropping(dropped);
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            tokio::task::spawn_local(async move { session(rpc, state, &mut screen).await });
            state_tx.send_replace(connected(None));
            settle().await;
            lms.hold("trackinfo");
            commands.send(menu_of(1, 7)).await.unwrap();
            commands.send(menu_of(2, 8)).await.unwrap();
            settle().await;
            assert_eq!(answered(&posted), [(Lane::ItemMenu, 1, false)]);
            // Longer than a command waits to be sent: its turn comes all the same.
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert_eq!(lms.commands("trackinfo").len(), 1);
            lms.release();
            settle().await;
            assert_eq!(answered(&posted)[1..], [(Lane::ItemMenu, 2, true)]);
            let sent = lms.commands("trackinfo");
            assert_eq!(sent.len(), 2);
            assert!(sent[1].contains(&"track_id:8".to_owned()), "{sent:?}");

            // The sheet of a waiting item is left: LMS is never asked for it.
            lms.hold("trackinfo");
            commands.send(menu_of(3, 7)).await.unwrap();
            commands.send(menu_of(4, 8)).await.unwrap();
            settle().await;
            tell.send_replace(Dropped::from([(Lane::ItemMenu, 4)]));
            settle().await;
            lms.release();
            settle().await;
            assert_eq!(answered(&posted)[2..], [(Lane::ItemMenu, 3, false)]);
            assert_eq!(lms.commands("trackinfo").len(), 3);
        })
        .await;
}

#[test]
fn what_a_person_typed_is_not_in_the_log() {
    let typed = "zyx";
    let command = MenuCommand {
        cmd: vec!["browselibrary".into(), "items".into()],
        params: vec![("search".into(), typed.into())],
        paged: true,
        next_window: None,
    };
    let menu = |input: Option<Words>| LmsAction::Menu {
        command: command.clone(),
        input,
        start: 0,
        count: 1,
    };
    for (action, expected) in [
        (menu(Some(typed.into())), "Menu browselibrary"),
        (LmsAction::PlayShuffled(command.clone()), "PlayShuffled"),
        (
            LmsAction::QueueSave {
                name: typed.into(),
                replace: false,
            },
            "QueueSave",
        ),
        (LmsAction::Rename(typed.into()), "Rename"),
        (LmsAction::Pause, "Pause"),
    ] {
        assert_eq!(logged(&action), expected);
    }
    let found = LmsAction::Found {
        category: SearchCategory::Albums,
        words: typed.into(),
    };
    let found = logged(&found);
    assert!(
        found.starts_with("Found") && !found.contains(typed),
        "{found}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_menu_that_takes_a_minute_comes_across_a_lost_connection_and_holds_up_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            tokio::task::spawn_local(async move { session(rpc, state, &mut screen).await });
            state_tx.send_replace(connected(None));
            settle().await;
            lms.hold("trackinfo");
            commands.send(item_menu(1)).await.unwrap();
            settle().await;
            commands.send(ask(1, LmsAction::Pause)).await.unwrap();
            let root = LmsAction::RootMenu {
                start: 0,
                count: MENU_PAGE,
            };
            commands.send(page(Lane::Browse, 1, root)).await.unwrap();
            settle().await;
            let others = [(Lane::Transport, 1, true), (Lane::Browse, 1, true)];
            assert_eq!(answered(&posted), others);

            // Events are lost before a server that busy gives its menu.
            state_tx.send_replace(retrying());
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert_eq!(answered(&posted), others, "still awaited");
            lms.release();
            settle().await;
            assert_eq!(answered(&posted)[2..], [(Lane::ItemMenu, 1, true)]);
        })
        .await;
}

/// Sends `lms` one permit every 9 s, as a server that slow would answer.
async fn nine_seconds_each(lms: Lms, requests: usize) {
    for _ in 0..requests {
        tokio::time::sleep(Duration::from_secs(9)).await;
        lms.gate.add_permits(1);
    }
}

fn shuffled(seq: u64) -> ToLms {
    ask(
        seq,
        LmsAction::PlayShuffled(MenuCommand {
            cmd: vec!["playlistcontrol".into()],
            params: vec![("cmd".into(), "load".into())],
            paged: false,
            next_window: Some("nowPlaying".into()),
        }),
    )
}

#[tokio::test(start_paused = true)]
async fn a_list_played_shuffled_is_answered_before_the_queue_gives_up_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::default();
    // A status that cannot be read is asked again, and would take a permit of the list.
    *lms.status.borrow_mut() = old_status();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            // What is read on connect is answered at once, nothing after it.
            lms.gate.add_permits(100);
            state_tx.send_replace(connected(None));
            settle().await;
            lms.gate.forget_permits(100);
            commands.send(shuffled(1)).await.unwrap();
            tokio::task::spawn_local(nine_seconds_each(lms.clone(), 2));
            tokio::time::sleep(SHUFFLED_BY - Duration::from_secs(1)).await;
            assert!(answers(&posted).is_empty());
            assert_eq!(lms.commands("playlistcontrol").len(), 1);
            tokio::time::sleep(ANSWER_LOST - SHUFFLED_BY).await;
            settle().await;
            // Loaded: only the order it plays in was not read.
            assert_eq!(
                answers(&posted),
                [(1, Ok(LmsReply::Done))],
                "{:?}",
                lms.sent.borrow()
            );

            commands.send(shuffled(2)).await.unwrap();
            tokio::time::sleep(ANSWER_LOST).await;
            assert_eq!(answers(&posted)[1..], [(2, Err(LmsFailure::TimedOut))]);
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
}

fn page(lane: Lane, seq: u64, action: LmsAction) -> ToLms {
    let request = LmsRequest {
        ticket: Ticket { lane, seq },
        action,
    };
    ToLms::Perform(request, tokio::time::Instant::now())
}

#[tokio::test(start_paused = true)]
async fn a_page_left_before_it_is_sent_never_is_and_a_command_of_its_screen_stays() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (tell, dropped) = watch::channel(Dropped::default());
    screen.commands = screen.commands.dropping(dropped);
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            lms.hold("pause");
            let menu = |paged| LmsAction::Menu {
                command: MenuCommand {
                    cmd: vec![if paged { "albums" } else { "playlistcontrol" }.into()],
                    params: vec![],
                    paged,
                    next_window: None,
                },
                input: None,
                start: 0,
                count: 1,
            };
            let root = LmsAction::RootMenu { start: 0, count: 1 };
            let queue = LmsAction::QueuePage { start: 0, count: 1 };
            for asked in [
                ask(1, LmsAction::Pause),
                page(Lane::Browse, 1, menu(false)),
                page(
                    Lane::Browse,
                    2,
                    LmsAction::Found {
                        category: SearchCategory::Albums,
                        words: "jazz".into(),
                    },
                ),
                page(Lane::Browse, 2, menu(true)),
                page(Lane::Pick, 1, root.clone()),
                page(Lane::Queue, 1, queue),
                page(Lane::Pick, 2, root),
            ] {
                commands.send(asked).await.unwrap();
            }
            settle().await;
            tell.send_replace(Dropped::from([
                (Lane::Browse, 2),
                (Lane::Pick, 1),
                (Lane::Queue, 1),
            ]));
            settle().await;
            lms.release();
            settle().await;
            assert_eq!(
                answered(&posted),
                [
                    (Lane::Transport, 1, true),
                    (Lane::Browse, 1, true),
                    (Lane::Pick, 2, true),
                ]
            );
            assert!(lms.commands("albums").is_empty());
            assert_eq!(lms.commands("menu").len(), 1);
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
}

/// The home of Browse, with the radios alone.
fn browse_home() -> Browse {
    let go = MenuCommand {
        cmd: vec!["radios".into()],
        paged: true,
        ..MenuCommand::default()
    };
    let root = MenuPage {
        total: 1,
        items: vec![MenuItem {
            id: Some("radios".into()),
            node: Some("home".into()),
            actions: vec![(ActionKind::Go, go)],
            ..MenuItem::default()
        }],
        ..MenuPage::default()
    };
    let mut browse = Browse::new(Lang::En);
    browse.enter();
    let Some(UiCommand::Lms(asked)) = browse.next_command() else {
        panic!("the home is not asked");
    };
    browse.answer(LmsAnswer {
        ticket: asked.ticket,
        result: Ok(LmsReply::Menu(root)),
    });
    browse
}

#[tokio::test(start_paused = true)]
async fn a_list_opened_on_a_frozen_server_comes_without_another_touch() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(Patient(lms.clone()), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;

            let mut browse = browse_home();
            let mut next = browse.open_home(HomeEntry::Radios);
            lms.hold("radios");
            let opened = tokio::time::Instant::now();
            let frozen = lms.clone();
            tokio::task::spawn_local(async move {
                tokio::time::sleep(Duration::from_secs(25)).await;
                frozen.release();
            });
            while let Some(UiCommand::Lms(request)) = next {
                assert_eq!(browse.status(), Status::Loading);
                let ticket = request.ticket;
                let asked = ToLms::Perform(request, tokio::time::Instant::now());
                commands.send(asked).await.unwrap();
                let answer = loop {
                    settle().await;
                    let answer = posted.borrow().iter().find_map(|update| match update {
                        UiUpdate::Answer(a) if a.ticket == ticket => Some(a.clone()),
                        _ => None,
                    });
                    if let Some(answer) = answer {
                        break answer;
                    }
                    assert!(opened.elapsed() < Duration::from_secs(60), "no answer");
                };
                browse.answer(answer);
                next = browse.next_command();
            }
            assert_eq!(browse.status(), Status::Ready);
            assert_eq!(lms.commands("radios").len(), 3);
            let waited = opened.elapsed();
            assert!(waited >= Duration::from_secs(25) && waited < Duration::from_secs(26));
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
}

fn durations(seq: u64) -> ToLms {
    let request = LmsRequest {
        ticket: Ticket {
            lane: Lane::Durations,
            seq,
        },
        action: LmsAction::Durations {
            kind: OpenedKind::Album,
            of: vec![("album_id".into(), seq.to_string())],
            start: 0,
            count: 100,
        },
    };
    ToLms::Perform(request, tokio::time::Instant::now())
}

fn answered(posted: &Posted) -> Vec<(Lane, u64, bool)> {
    let posted = posted.borrow();
    let answers = posted.iter().filter_map(|update| match update {
        UiUpdate::Answer(a) => Some((a.ticket.lane, a.ticket.seq, a.result.is_ok())),
        _ => None,
    });
    answers.collect()
}

#[tokio::test(start_paused = true)]
async fn the_durations_of_a_list_hold_up_no_key_and_give_way_to_the_next_list() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
                screen.commands.abandon(&screen.post)
            });
            state_tx.send_replace(connected(None));
            settle().await;
            lms.hold("titles");
            commands.send(durations(1)).await.unwrap();
            commands.send(ask(1, LmsAction::Pause)).await.unwrap();
            settle().await;
            assert_eq!(lms.commands("titles").len(), 1);
            assert_eq!(answered(&posted), [(Lane::Transport, 1, true)]);

            commands.send(durations(2)).await.unwrap();
            settle().await;
            assert_eq!(answered(&posted)[1..], [(Lane::Durations, 1, false)]);
            lms.release();
            settle().await;
            assert_eq!(answered(&posted)[2..], [(Lane::Durations, 2, true)]);

            // One that LMS refuses is answered, one the session leaves behind too.
            lms.refuse(Some("titles"));
            commands.send(durations(3)).await.unwrap();
            settle().await;
            assert_eq!(answered(&posted)[3..], [(Lane::Durations, 3, false)]);
            lms.hold("titles");
            commands.send(durations(4)).await.unwrap();
            settle().await;
            drop(state_tx);
            assert_eq!(task.await.unwrap(), None);
            assert_eq!(answered(&posted)[4..], [(Lane::Durations, 4, false)]);
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_slow_command_holds_up_neither_cometd_nor_the_knob() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::default();
    let (mut screen, posted, (turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            commands.send(ask(1, LmsAction::Next)).await.unwrap();
            settle().await;
            // Neither the read on connect nor the command is let through.
            state_tx.send_replace(connected(Some(NowPlaying {
                volume: Some(0),
                ..playing("Next one", None)
            })));
            settle().await;
            turns.send(1).await.unwrap();
            settle().await;
            assert_eq!(titles(&posted), ["Next one"]);
            assert_eq!(lms.commands("mixer").len(), 1);
            assert!(answers(&posted).is_empty());
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn retry_while_waiting_ends_the_session_and_is_ignored_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (mut screen, _posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    let end = LocalSet::new()
        .run_until(async {
            let task =
                tokio::task::spawn_local(async move { session(rpc, state, &mut screen).await });
            state_tx.send_replace(connected(None));
            settle().await;
            commands.send(ToLms::Reconnect).await.unwrap();
            settle().await;
            assert!(!task.is_finished());
            state_tx.send_replace(retrying());
            settle().await;
            assert!(!task.is_finished());
            commands.send(ToLms::Reconnect).await.unwrap();
            task.await.unwrap()
        })
        .await;
    assert_eq!(end, End::Reconnect);
}

#[tokio::test(start_paused = true)]
async fn retry_restarts_the_session_on_the_same_server_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (_joined_tx, joined) = watch::channel(Some(Ipv4Addr::new(10, 0, 0, 1)));
    let hosts = Rc::new(RefCell::new(Vec::new()));
    let connect = {
        let hosts = hosts.clone();
        move |s: &Server| {
            hosts.borrow_mut().push(s.host.clone());
            (Down, Down)
        }
    };
    let follower = follow(automatic(), joined, 9000, connect, MAC, screen);
    let driver = async {
        settle().await;
        let waiting = |posted: &Posted| {
            posted
                .borrow()
                .iter()
                .filter(|u| matches!(u, UiUpdate::Connection(ConnectionState::Retrying { .. })))
                .count()
        };
        assert_eq!(waiting(&posted), 1);
        commands.send(ToLms::Reconnect).await.unwrap();
        settle().await;
        // At once, not after the backoff's wait.
        assert_eq!(waiting(&posted), 2);
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
    assert_eq!(*hosts.borrow(), ["10.0.0.1", "10.0.0.1"]);
}

/// A Cometd endpoint that refuses every connection.
#[derive(Clone)]
struct Down;

impl Transport for Down {
    fn post(&self, _: &str, _: Vec<u8>) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        std::future::ready(Err(TransportError::Status(503)))
    }
    fn get(&self, _: &str, _: usize) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        std::future::ready(Err(TransportError::Status(503)))
    }
}

impl Download for Down {
    type Body = File;

    async fn download(&self, _: &str) -> Result<File, TransportError> {
        Err(TransportError::Status(503))
    }
}

/// No route out of the board, found after a moment: the session sees `Connecting` first.
#[derive(Clone)]
struct NoRoute;

async fn no_route() -> Result<Vec<u8>, TransportError> {
    tokio::time::sleep(Duration::from_millis(1)).await;
    Err(TransportError::NoNetwork("unreachable".into()))
}

impl Transport for NoRoute {
    fn post(&self, _: &str, _: Vec<u8>) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        no_route()
    }
    fn get(&self, _: &str, _: usize) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        no_route()
    }
}

impl Download for NoRoute {
    type Body = File;

    async fn download(&self, _: &str) -> Result<File, TransportError> {
        no_route().await.map(|_| File(None))
    }
}

#[tokio::test(start_paused = true)]
async fn retry_with_no_network_keeps_the_banner_during_the_attempt() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (_joined_tx, joined) = watch::channel(Some(Ipv4Addr::new(10, 0, 0, 1)));
    let follower = follow(
        automatic(),
        joined,
        9000,
        |_: &Server| (NoRoute, NoRoute),
        MAC,
        screen,
    );
    let banner = |posted: &Posted| -> Vec<bool> {
        posted
            .borrow()
            .iter()
            .filter_map(|u| match u {
                UiUpdate::Network(up) => Some(*up),
                _ => None,
            })
            .collect()
    };
    let driver = async {
        settle().await;
        assert_eq!(banner(&posted), [true, false]);
        commands.send(ToLms::Reconnect).await.unwrap();
        settle().await;
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
    let retries = posted
        .borrow()
        .iter()
        .filter(|u| matches!(u, UiUpdate::Connection(ConnectionState::Retrying { .. })))
        .count();
    assert_eq!(retries, 2, "the retry made a second attempt");
    assert_eq!(banner(&posted), [true, false, false]);
}

#[tokio::test(start_paused = true)]
async fn commands_with_no_server_to_join_are_answered_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (_joined_tx, joined) = watch::channel(None);
    let connect = |_: &Server| -> (Lms, Lms) { panic!("nothing to join") };
    let follower = follow(automatic(), joined, 9000, connect, MAC, screen);
    let driver = async {
        commands.send(ask(1, LmsAction::Play)).await.unwrap();
        commands.send(ToLms::Reconnect).await.unwrap();
        settle().await;
        assert_eq!(answers(&posted), [(1, Err(LmsFailure::NotConnected))]);
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
}

#[test]
fn abandoning_answers_the_command_in_flight_once() {
    let (_tx, rx) = mpsc::channel(1);
    let mut commands = Commands::new(rx, EXPIRY);
    let posted = Posted::default();
    let post = |u| posted.borrow_mut().push(u);
    assert_eq!(commands.abandon(&post), None);
    commands.in_flight = Some(transport(4));
    assert_eq!(commands.abandon(&post), Some(transport(4)));
    assert_eq!(commands.abandon(&post), None);
    // Sent already: "not connected" would read as never sent.
    let cut = Err(LmsFailure::Failed(CUT.into()));
    assert_eq!(answers(&posted), [(4, cut)]);
}

#[tokio::test]
async fn the_session_fetches_the_thumbnails_the_screen_wants() {
    use crate::thumbs::{Thumb, ThumbKey, ThumbThread};

    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (deliver, delivered) = std::sync::mpsc::channel();
    let thread = ThumbThread::spawn(
        Box::new(|bytes: &[u8], side: u32| {
            (!bytes.is_empty()).then(|| slint::SharedPixelBuffer::new(side, side))
        }),
        Box::new(move |key, thumb: Thumb| {
            let _ = deliver.send((key, thumb.map(|t| t.width())));
        }),
    )
    .unwrap();
    let (mut screen, _posted, _inputs) = commanded(dir.path(), Shown::default());
    screen.thumbs = Some(thread.handle());
    let key = ThumbKey {
        cover: CoverRef::Artwork("t1".into()),
        side: 72,
    };
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            thread.handle().want([key.clone()]);
            let got = tokio::task::spawn_blocking(move || {
                delivered.recv_timeout(Duration::from_secs(10)).unwrap()
            });
            assert_eq!(got.await.unwrap(), (key, Some(72)));
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    assert!(
        lms.gets
            .borrow()
            .contains(&"/music/t1/cover_72x72_m".to_owned())
    );
}

/// Analyses without delay, in `dir`.
fn waveforms(
    dir: &std::path::Path,
    open: bool,
) -> (WaveformThread, std::sync::mpsc::Receiver<WaveformKey>) {
    let (deliver, delivered) = std::sync::mpsc::channel();
    let thread = WaveformThread::spawn(
        WaveformCache::new(dir.join("waveforms")),
        Box::new(move || open),
        Box::new(move |key, _| {
            let _ = deliver.send(key);
        }),
        Timing {
            delay: Duration::ZERO,
            poll: Duration::from_millis(1),
        },
    )
    .unwrap();
    thread.handle().enable(true);
    (thread, delivered)
}

fn library_track(id: i64) -> Track {
    Track {
        id: Some(id),
        url: Some(format!("file:///music/{id}.flac")),
        duration: Some(Duration::from_millis(5120)),
        ..Track::default()
    }
}

fn on_track(track: Track, mode: PlayMode) -> LmsState {
    connected(Some(NowPlaying {
        track: Some(track),
        mode,
        ..NowPlaying::default()
    }))
}

#[tokio::test]
async fn the_session_computes_the_waveform_of_the_library_track_that_plays() {
    let dir = tempfile::tempdir().unwrap();
    let lms = Lms::open();
    let (thread, delivered) = waveforms(dir.path(), true);
    let (mut screen, _posted, _inputs) = commanded(dir.path(), Shown::default());
    screen.waveforms = Some(thread.handle());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    let downloads = || {
        let gets = lms.gets.borrow();
        let files = gets.iter().filter(|p| p.ends_with("/download"));
        files.cloned().collect::<Vec<_>>()
    };
    let set = LocalSet::new();
    let played = set.run_until(async {
        let task = tokio::task::spawn_local(async move {
            session(rpc, state, &mut screen).await;
        });
        state_tx.send_replace(on_track(library_track(6), PlayMode::Stop));
        while !thread.handle().has_track() {
            tokio::task::yield_now().await;
        }
        state_tx.send_replace(on_track(library_track(7), PlayMode::Play));
        let got = tokio::task::spawn_blocking(move || {
            delivered.recv_timeout(Duration::from_secs(10)).unwrap()
        });
        let key = WaveformKey::of(&library_track(7));
        assert_eq!(Some(got.await.unwrap()), key);
        let radio = Track {
            id: Some(-1),
            ..library_track(8)
        };
        state_tx.send_replace(on_track(radio, PlayMode::Play));
        while thread.handle().has_track() {
            tokio::task::yield_now().await;
        }
        drop(state_tx);
        task.await.unwrap();
    });
    let bound = Duration::from_secs(20);
    tokio::time::timeout(bound, played)
        .await
        .expect("a track is not followed");
    assert_eq!(downloads(), ["/music/7/download"]);
}

#[tokio::test(start_paused = true)]
async fn the_track_of_a_server_is_forgotten_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let (thread, _delivered) = waveforms(dir.path(), false);
    let waves = thread.handle();
    let (mut screen, _posted, _inputs) = commanded(dir.path(), Shown::default());
    screen.waveforms = Some(waves.clone());
    let (joined_tx, joined) = watch::channel(Some(Ipv4Addr::new(10, 0, 0, 1)));
    let connect = |_: &Server| (Lms::default(), Lms::default());
    let follower = follow(automatic(), joined, 9000, connect, MAC, screen);
    let driver = async {
        settle().await;
        waves.current(Source::of(&library_track(7)), true);
        settle().await;
        assert!(waves.has_track());
        joined_tx.send_replace(Some(Ipv4Addr::new(10, 0, 0, 2)));
        settle().await;
        assert!(!waves.has_track());
    };
    tokio::select! {
        () = follower => panic!("follow ended"),
        () = driver => {}
    }
}

#[tokio::test(start_paused = true)]
async fn a_source_the_local_copy_could_not_keep_is_not_lost_by_a_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let long = format!("file:///{}", "a".repeat(5000));
    let LmsAction::AlarmReplace { spec, .. } = replace_a() else {
        unreachable!();
    };
    let listed = LmsAlarm {
        id: "a".into(),
        station: None,
        spec,
    };
    let mut kept = LocalAlarm::from(&listed);
    kept.url = None;
    let replace = LmsAction::AlarmReplace {
        id: "a".into(),
        copy: None,
        spec: LmsAlarm::from(&kept).spec,
        default: Some(35),
        keep: false,
    };
    let lms = Lms::open();
    lms.alarm_url.replace(Some(long.clone()));
    let (mut screen, _posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (state_tx, state) = watch::channel(LmsState::default());
    let rpc = Client::new(lms.clone(), MAC);
    LocalSet::new()
        .run_until(async {
            let task = tokio::task::spawn_local(async move {
                session(rpc, state, &mut screen).await;
            });
            state_tx.send_replace(connected(None));
            settle().await;
            commands.send(ask(1, replace)).await.unwrap();
            settle().await;
            drop(state_tx);
            task.await.unwrap();
        })
        .await;
    let sent = lms.commands("alarm");
    assert_eq!(sent[0][1], "add");
    assert_eq!(sent[0].last(), Some(&format!("url:{long}")));
}
