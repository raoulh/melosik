//! JSON-RPC (`POST /jsonrpc.js`, method `slim.request`). The player id is the MAC given at
//! construction; no public method takes another one, so no command can reach another player.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use melosik_core::{
    AlarmSpec, CURRENT_PLAYLIST, LmsAction, Mac, MenuCommand, MenuOf, NowPlaying, QueueSaved,
    Repeat, Shuffle, playlist_file_name,
};
use serde_json::{Value, json};

use crate::durations::{durations_args, durations_from_result};
use crate::found::{found_args, found_from_result};
use crate::item_menu::{item_menu_args, item_menu_from_slimbrowse, refused};
use crate::json::field_u32;
use crate::slimbrowse::{ModelError, menu_args, menu_from_slimbrowse};
use crate::status::{
    ALARM_PAGE, STATUS_TAGS, alarm_sounds_from_result, alarms_from_result, now_playing_from_status,
    queue_from_status, server_version,
};
use crate::{Transport, TransportError};

pub const JSONRPC_PATH: &str = "/jsonrpc.js";

const ALARM_SOUND_PAGE: usize = 100;
/// Bounds the reading when LMS keeps announcing more entries than it sends.
const ALARM_SOUND_PAGES: usize = 10;
const PLAYLIST_PAGE: usize = 100;
/// Bounds the reading against a server whose count never ends it.
const PLAYLIST_PAGES: usize = 100;

/// Some servers take a minute to give the menu of a track: docs/software/lms.md, "Menu of an
/// item".
const ITEM_MENU_WAIT: Duration = Duration::from_secs(90);

/// LMS writes 36 characters; the uuid is kept in a file.
const UUID_MAX: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RpcError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error("LMS reply is not valid JSON-RPC: {0}")]
    Malformed(String),
    #[error("LMS reply has id {got}, expected {expected}")]
    IdMismatch { expected: u64, got: String },
    #[error("this menu entry needs a text input")]
    MissingInput,
    #[error("an alarm needs at least one day, each from 0 to 6")]
    InvalidAlarm,
    #[error("LMS has no alarm {0}")]
    UnknownAlarm(String),
    #[error("LMS did not say its default alarm volume")]
    NoDefaultVolume,
    #[error("two alarms left, the copy is {copy}: {why}")]
    AlarmLeft { copy: String, why: String },
    #[error("alarm saved, the player's alarms not turned on: {why}")]
    AlarmsLeftOff { id: String, why: String },
}

/// Result of [`Client::perform`]; defined in core so that the screens can read it.
pub use melosik_core::LmsReply as Reply;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Server,
    Player,
}

pub struct Client<T: Transport> {
    transport: T,
    player: Mac,
    next_id: AtomicU64,
}

impl<T: Transport> Client<T> {
    pub fn new(transport: T, player: Mac) -> Self {
        Self {
            transport,
            player,
            next_id: AtomicU64::new(1),
        }
    }

    pub fn player(&self) -> Mac {
        self.player
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    async fn call(
        &self,
        target: Target,
        args: Vec<String>,
        wait: Option<Duration>,
    ) -> Result<Value, RpcError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let player = match target {
            Target::Player => self.player.to_string(),
            Target::Server => String::new(),
        };
        let body = json!({"id": id, "method": "slim.request", "params": [player, args]});
        let body = body.to_string().into_bytes();
        let reply = match wait {
            Some(wait) => self.transport.post_within(JSONRPC_PATH, body, wait).await,
            None => self.transport.post(JSONRPC_PATH, body).await,
        }?;
        parse_reply(&reply, id)
    }

    /// A command for the local player, e.g. `["mixer", "volume", "+5"]`.
    pub async fn player_request(&self, args: Vec<String>) -> Result<Value, RpcError> {
        self.call(Target::Player, args, None).await
    }

    /// The order is set first: LMS keeps the track playing in front of the queue it shuffles, so
    /// a list loaded before would always start with its first track.
    pub async fn load_shuffled(&self, command: &MenuCommand) -> Result<(), RpcError> {
        let load = menu_args(command, 0, 0, None).ok_or(RpcError::MissingInput)?;
        let shuffle = action_args(&LmsAction::SetShuffle(Shuffle::Tracks))?;
        self.player_request(shuffle).await?;
        refused(&self.player_request(load).await?)?;
        Ok(())
    }

    /// Whether a list just loaded shuffled plays so: Random Play refuses the order and answers
    /// success all the same.
    pub async fn order_played(&self) -> Reply {
        let order = self
            .player_request(strings(&["playlist", "shuffle", "?"]))
            .await;
        match order {
            Ok(order) if field_u32(&order, "_shuffle") != Some(1) => Reply::InOrder,
            Ok(_) => Reply::Done,
            Err(error) => {
                tracing::warn!(%error, "order of the list played not read");
                Reply::Done
            }
        }
    }

    async fn save_queue(&self, name: &str, replace: bool) -> Result<QueueSaved, RpcError> {
        // LMS refuses the command without a folder, and says no more than that.
        let folder = self
            .server_request(strings(&["pref", "playlistdir", "?"]))
            .await?;
        if crate::json::field_str(&folder, "_p2").is_none_or(|path| path.is_empty()) {
            return Ok(QueueSaved::NoFolder);
        }
        if !replace {
            // A scan hides the playlists it has not read back yet: the one of this name would
            // not be found, and would be replaced without a question.
            if self.scanning().await? {
                return Ok(QueueSaved::Scanning);
            }
            if self.has_playlist(&playlist_file_name(name)).await? {
                return Ok(QueueSaved::Exists);
            }
        }
        let save = LmsAction::QueueSave {
            name: name.into(),
            replace,
        };
        let saved = self.player_request(action_args(&save)?).await?;
        if saved.get("writeError").and_then(crate::json::as_bool) != Some(true) {
            return Ok(QueueSaved::Saved);
        }
        Ok(if self.scanning().await? {
            QueueSaved::Scanning
        } else {
            QueueSaved::NotWritten
        })
    }

    async fn scanning(&self) -> Result<bool, RpcError> {
        let status = self
            .server_request(strings(&["serverstatus", "0", "0"]))
            .await?;
        Ok(status.get("rescan").and_then(crate::json::as_bool) == Some(true))
    }

    /// Whether a playlist of the server is the file `<file_name>.m3u` or has this title, case
    /// left out: a file system may not tell two cases apart, and the title is all that is left of
    /// a file name that is not UTF-8.
    async fn has_playlist(&self, file_name: &str) -> Result<bool, RpcError> {
        let title = file_name.to_lowercase();
        let file = format!("{title}.m3u");
        let mut start = 0usize;
        let mut count = None;
        for _ in 0..PLAYLIST_PAGES {
            let r = self
                .server_request(vec![
                    "playlists".into(),
                    start.to_string(),
                    PLAYLIST_PAGE.to_string(),
                    "tags:u".into(),
                ])
                .await?;
            let rows = r
                .get("playlists_loop")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            for row in rows {
                let url = crate::json::field_str(row, "url")
                    .ok_or_else(|| RpcError::Malformed("a playlist without a url".into()))?;
                if String::from_utf8_lossy(&url_file_name(&url)).to_lowercase() == file
                    || crate::json::field_str(row, "playlist")
                        .is_some_and(|name| name.to_lowercase() == title)
                {
                    return Ok(true);
                }
            }
            // LMS leaves the count out when there is no playlist at all, and past the end too.
            if start == 0 && rows.is_empty() && r.is_object() && r.get("count").is_none() {
                return Ok(false);
            }
            start += rows.len();
            let total = crate::json::field_u32(&r, "count")
                .ok_or_else(|| RpcError::Malformed("playlists without a count".into()))?;
            // A list that changes between two pages can hide a playlist from both.
            if *count.get_or_insert(total) != total {
                return Err(RpcError::Malformed("the playlists changed".into()));
            }
            if start >= total as usize {
                return Ok(false);
            }
            if rows.is_empty() {
                break;
            }
        }
        // LMS replaces a playlist without a word: a list not read to its end is no answer.
        Err(RpcError::Malformed("the playlists never end".into()))
    }

    /// A command that concerns the server and no player, e.g. `["serverstatus", "0", "50"]`.
    pub async fn server_request(&self, args: Vec<String>) -> Result<Value, RpcError> {
        self.call(Target::Server, args, None).await
    }

    /// What tells this server from another, whatever its address. `None`: it has none.
    pub async fn server_uuid(&self) -> Result<Option<String>, RpcError> {
        let r = self
            .server_request(strings(&["serverstatus", "0", "0"]))
            .await?;
        let uuid = crate::json::field_str(&r, "uuid");
        Ok(uuid.filter(|uuid| uuid.len() <= UUID_MAX))
    }

    pub async fn version(&self) -> Result<String, RpcError> {
        let r = self.server_request(strings(&["version", "?"])).await?;
        server_version(&r).ok_or_else(|| RpcError::Malformed("no version".into()))
    }

    pub async fn now_playing(&self) -> Result<NowPlaying, RpcError> {
        let r = self
            .player_request(strings(&["status", "-", "2", STATUS_TAGS, "alarmData:1"]))
            .await?;
        Ok(now_playing_from_status(&r)?)
    }

    /// Whether the player is in a sync group: LMS names the master of one only there. Players
    /// that are off count too.
    pub async fn grouped(&self) -> Result<bool, RpcError> {
        let r = self.player_request(strings(&["status", "-", "1"])).await?;
        Ok(r.get("sync_master").is_some())
    }

    /// Snoozes or stops the alarm the server rings on this player; a no-op on the server when
    /// it rings none.
    pub async fn answer_alarm(&self, snooze: bool) -> Result<(), RpcError> {
        let arg = if snooze { "snooze:1" } else { "stop:1" };
        self.player_request(strings(&["jivealarm", arg]))
            .await
            .map(|_| ())
    }

    /// Pauses what plays; LMS leaves as it is a player stopped or paused, and also one whose
    /// stream still fills its buffer, without an error.
    pub async fn pause(&self) -> Result<(), RpcError> {
        self.player_request(strings(&["pause", "1"]))
            .await
            .map(|_| ())
    }

    /// Stops what plays, a stream that still fills its buffer too.
    pub async fn stop(&self) -> Result<(), RpcError> {
        self.player_request(strings(&["stop"])).await.map(|_| ())
    }

    /// LMS gives `sequence` back with the gain it sends to the player.
    pub async fn set_volume(&self, level: u8, sequence: Option<u32>) -> Result<(), RpcError> {
        let mut args = action_args(&LmsAction::SetVolume(level))?;
        args.extend(sequence.map(|n| format!("seq_no:{n}")));
        self.player_request(args).await.map(|_| ())
    }

    /// Off, LMS pauses what plays; on, it may play it again.
    pub async fn power(&self, on: bool) -> Result<(), RpcError> {
        let on = if on { "1" } else { "0" };
        self.player_request(strings(&["power", on]))
            .await
            .map(|_| ())
    }

    /// On without the music LMS would play again by itself: what is asked next says what plays.
    pub async fn power_on_silently(&self) -> Result<(), RpcError> {
        self.player_request(strings(&["power", "1", "1"]))
            .await
            .map(|_| ())
    }

    /// The player's switch for all its alarms. Only an explicit 0 reads as off: a reply
    /// without the value must not silence the local alarm.
    pub async fn alarms_enabled(&self) -> Result<bool, RpcError> {
        let r = self
            .player_request(strings(&["playerpref", "alarmsEnabled", "?"]))
            .await?;
        Ok(r.get("_p2").and_then(crate::json::as_bool).unwrap_or(true))
    }

    /// Only once LMS took the alarm: turned on first, the others would ring again for an alarm
    /// that was not saved.
    async fn turn_alarms_on(&self, id: &str) -> Result<(), RpcError> {
        self.player_request(strings(&["playerpref", "alarmsEnabled", "1"]))
            .await
            .map(|_| ())
            .map_err(|e| RpcError::AlarmsLeftOff {
                id: id.into(),
                why: e.to_string(),
            })
    }

    /// The volume of the alarms without their own, 0 to 100; None when LMS does not say.
    pub async fn alarm_default_volume(&self) -> Result<Option<u8>, RpcError> {
        let r = self
            .player_request(strings(&["playerpref", "alarmDefaultVolume", "?"]))
            .await?;
        Ok(crate::json::field_u32(&r, "_p2").map(|v| v.min(100) as u8))
    }

    async fn alarm_add(&self, spec: &AlarmSpec) -> Result<String, RpcError> {
        let result = self.player_request(add_args(spec)?).await?;
        crate::json::field_str(&result, "id")
            .ok_or_else(|| RpcError::Malformed("no alarm id".into()))
    }

    /// LMS answers "success" for an alarm it does not have: only the id in its reply says that
    /// the update was applied.
    async fn alarm_update(&self, id: &str, spec: &AlarmSpec) -> Result<String, RpcError> {
        self.alarm_change(id, update_args(id, spec)?).await
    }

    async fn alarm_change(&self, id: &str, args: Vec<String>) -> Result<String, RpcError> {
        let result = self.player_request(args).await?;
        crate::json::field_str(&result, "id").ok_or_else(|| RpcError::UnknownAlarm(id.into()))
    }

    /// Deletes `id` only once LMS gave the id of the alarm that replaces it: a failure leaves
    /// two alarms at worst, never none. A `copy` may have a volume of its own, which an update
    /// cannot take back: it gets the value of the default.
    async fn alarm_replace(
        &self,
        id: &str,
        copy: Option<&str>,
        spec: &AlarmSpec,
        default: Option<u8>,
    ) -> Result<String, RpcError> {
        let updated = match copy {
            Some(copy) => match self.alarm_update(copy, &with_volume(spec, default)?).await {
                Err(RpcError::UnknownAlarm(_)) => None,
                updated => Some(updated?),
            },
            None => None,
        };
        let copy = match updated {
            Some(copy) => copy,
            None => {
                let mut spec = spec.clone();
                // Read without a copy in any case: LMS answers "success" when it deletes an
                // alarm it does not have, so replacing one that is gone would bring it back.
                if copy.is_none() || spec.url.is_none() {
                    let kept = self.alarm_source(id).await?;
                    spec.url = spec.url.or(kept);
                }
                self.alarm_add(&spec).await?
            }
        };
        self.delete_twin(id, &copy).await?;
        Ok(copy)
    }

    /// The source LMS has for this alarm, which fails when it is gone. None for the current
    /// playlist, and for an alarm that cannot be read.
    async fn alarm_source(&self, id: &str) -> Result<Option<String>, RpcError> {
        let result = self
            .player_request(action_args(&LmsAction::Alarms)?)
            .await?;
        let (alarms, unread) = alarms_from_result(&result)?;
        match alarms.into_iter().find(|a| a.id == id) {
            Some(alarm) => Ok(alarm.spec.url),
            None if unread.iter().any(|u| u == id) => Ok(None),
            None => Err(RpcError::UnknownAlarm(id.into())),
        }
    }

    /// The other way round: `id` stays and the copy of a previous try goes.
    async fn alarm_keep(
        &self,
        id: &str,
        copy: Option<&str>,
        spec: &AlarmSpec,
    ) -> Result<String, RpcError> {
        let id = self.alarm_update(id, spec).await?;
        if let Some(copy) = copy {
            self.delete_twin(copy, copy).await?;
        }
        Ok(id)
    }

    /// Deletes one of an alarm and its `copy`; a failure names the copy for the next try.
    async fn delete_twin(&self, id: &str, copy: &str) -> Result<(), RpcError> {
        let delete = vec!["alarm".into(), "delete".into(), format!("id:{id}")];
        match self.player_request(delete).await {
            Ok(_) => Ok(()),
            Err(e) => Err(RpcError::AlarmLeft {
                copy: copy.into(),
                why: e.to_string(),
            }),
        }
    }

    /// URL and name of every sound LMS offers for an alarm (`alarm playlists`), the only place
    /// it names an alarm's URL. Read by pages, at most `ALARM_SOUND_PAGES` of them.
    pub async fn alarm_sounds(&self) -> Result<Vec<(String, String)>, RpcError> {
        let mut sounds = Vec::new();
        let mut start = 0usize;
        for _ in 0..ALARM_SOUND_PAGES {
            let r = self
                .player_request(vec![
                    "alarm".into(),
                    "playlists".into(),
                    start.to_string(),
                    ALARM_SOUND_PAGE.to_string(),
                ])
                .await?;
            // A server that sends more than asked must not grow the list past its bound.
            let page = alarm_sounds_from_result(&r)?;
            sounds.extend(page.sounds.into_iter().take(ALARM_SOUND_PAGE));
            start += page.read.min(ALARM_SOUND_PAGE);
            if page.read == 0 || start >= page.total as usize {
                break;
            }
        }
        Ok(sounds)
    }

    pub async fn perform(&self, action: &LmsAction) -> Result<Reply, RpcError> {
        match action {
            LmsAction::AlarmAdd(spec) => {
                let id = self.alarm_add(spec).await?;
                if spec.enabled {
                    self.turn_alarms_on(&id).await?;
                }
                return Ok(Reply::AlarmId(id));
            }
            LmsAction::AlarmTurnOn { id, spec } => {
                self.alarm_update(id, spec).await?;
                self.turn_alarms_on(id).await?;
                return Ok(Reply::Done);
            }
            LmsAction::AlarmUpdate { id, spec } => {
                return self.alarm_update(id, spec).await.map(|_| Reply::Done);
            }
            LmsAction::AlarmTurnOff { id } => {
                return self
                    .alarm_change(id, action_args(action)?)
                    .await
                    .map(|_| Reply::Done);
            }
            LmsAction::AlarmReplace {
                id,
                copy,
                spec,
                default,
                keep,
            } => {
                let copy = copy.as_deref();
                let left = if *keep {
                    self.alarm_keep(id, copy, &with_volume(spec, *default)?)
                        .await
                } else {
                    self.alarm_replace(id, copy, spec, *default).await
                };
                return left.map(Reply::AlarmId);
            }
            _ => {}
        }
        if let LmsAction::QueueSave { name, replace } = action {
            return self.save_queue(name, *replace).await.map(Reply::QueueSaved);
        }
        if let LmsAction::PlayShuffled(command) = action {
            self.load_shuffled(command).await?;
            return Ok(self.order_played().await);
        }
        let args = action_args(action)?;
        let wait = matches!(action, LmsAction::ItemMenu(_)).then_some(ITEM_MENU_WAIT);
        let result = self.call(Target::Player, args, wait).await?;
        Ok(match action {
            LmsAction::RootMenu { start, .. } => {
                Reply::Menu(menu_from_slimbrowse(&result, *start)?)
            }
            LmsAction::Menu { command, start, .. } if command.paged => {
                Reply::Menu(menu_from_slimbrowse(&result, *start)?)
            }
            LmsAction::Menu { .. } => {
                refused(&result)?;
                Reply::Done
            }
            LmsAction::ItemMenu(of) => {
                let queued = match of {
                    MenuOf::Queued { index, .. } => Some(*index),
                    MenuOf::Row(_) => None,
                };
                Reply::ItemMenu(item_menu_from_slimbrowse(&result, queued)?)
            }
            LmsAction::Found { category, .. } => {
                Reply::Found(found_from_result(*category, &result)?)
            }
            LmsAction::QueuePage { .. } => Reply::Queue(queue_from_status(&result)?),
            LmsAction::Durations { kind, .. } => {
                Reply::Durations(durations_from_result(*kind, &result)?)
            }
            LmsAction::Alarms => {
                let (alarms, unread) = alarms_from_result(&result)?;
                Reply::Alarms(alarms, unread)
            }
            _ => Reply::Done,
        })
    }
}

fn strings(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

/// Checks the reply belongs to request `id` and returns its `result`.
pub fn parse_reply(reply: &[u8], id: u64) -> Result<Value, RpcError> {
    if reply.is_empty() {
        return Err(TransportError::Empty.into());
    }
    let mut v: Value =
        serde_json::from_slice(reply).map_err(|e| RpcError::Malformed(e.to_string()))?;
    let got = v.get("id").cloned().unwrap_or(Value::Null);
    if crate::json::as_f64(&got) != Some(id as f64) {
        return Err(RpcError::IdMismatch {
            expected: id,
            got: got.to_string(),
        });
    }
    match v.get_mut("result") {
        Some(r) => Ok(r.take()),
        None => Err(RpcError::Malformed("no result".into())),
    }
}

fn add_args(spec: &AlarmSpec) -> Result<Vec<String>, RpcError> {
    let mut args = strings(&["alarm", "add"]);
    alarm_args(spec, &mut args)?;
    // Without a URL, LMS would take its own default: `url:0` is the current playlist.
    if spec.url.is_none() {
        args.push(format!("url:{CURRENT_PLAYLIST}"));
    }
    Ok(args)
}

fn alarm_args(spec: &AlarmSpec, args: &mut Vec<String>) -> Result<(), RpcError> {
    if spec.days.is_empty() || spec.days.iter().any(|d| *d > 6) {
        return Err(RpcError::InvalidAlarm);
    }
    let days: Vec<String> = spec.days.iter().map(u8::to_string).collect();
    args.push(format!("time:{}", spec.time.as_secs()));
    args.push(format!("dow:{}", days.join(",")));
    args.push(format!("enabled:{}", u8::from(spec.enabled)));
    args.push(format!("repeat:{}", u8::from(spec.repeat)));
    if let Some(v) = spec.volume {
        args.push(format!("volume:{}", v.min(100)));
    }
    if let Some(mode) = spec.shuffle {
        args.push(format!("shufflemode:{mode}"));
    }
    // Left out, an update keeps the source LMS has.
    if let Some(url) = &spec.url {
        args.push(format!("url:{url}"));
    }
    Ok(())
}

/// The last segment of a `file:` URL, its percent escapes undone.
fn url_file_name(url: &str) -> Vec<u8> {
    let mut rest = url.rsplit('/').next().unwrap_or_default().as_bytes();
    let mut name = Vec::with_capacity(rest.len());
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = (first == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        name.push(escaped.unwrap_or(first));
        rest = if escaped.is_some() { &tail[2..] } else { tail };
    }
    name
}

/// The LMS command of an action, the first one when it takes several. Every action targets the
/// local player.
pub fn action_args(action: &LmsAction) -> Result<Vec<String>, RpcError> {
    let n = |v: &u32| v.to_string();
    Ok(match action {
        LmsAction::Play => strings(&["play"]),
        LmsAction::Pause => strings(&["pause", "1"]),
        LmsAction::Next => strings(&["playlist", "index", "+1"]),
        // Like the Radio: back one track at the start of a track, otherwise restart it.
        LmsAction::Previous => strings(&["button", "jump_rew"]),
        LmsAction::SetVolume(v) => vec!["mixer".into(), "volume".into(), (*v).min(100).to_string()],
        LmsAction::Seek(at) => vec!["time".into(), format!("{:.3}", at.as_secs_f64())],
        LmsAction::QueuePlay(i) => vec!["playlist".into(), "index".into(), n(i)],
        LmsAction::QueueMove { from, to } => vec!["playlist".into(), "move".into(), n(from), n(to)],
        LmsAction::QueueRemove(i) => vec!["playlist".into(), "delete".into(), n(i)],
        LmsAction::QueueClear => strings(&["playlist", "clear"]),
        LmsAction::QueueSave { name, .. } => vec![
            "playlist".into(),
            "save".into(),
            name.clone(),
            "silent:1".into(),
        ],
        LmsAction::QueuePage { start, count } => {
            vec!["status".into(), n(start), n(count), STATUS_TAGS.into()]
        }
        LmsAction::RootMenu { start, count } => {
            vec!["menu".into(), n(start), n(count), "direct:1".into()]
        }
        LmsAction::Menu {
            command,
            input,
            start,
            count,
        } => menu_args(command, *start, *count, input.as_deref()).ok_or(RpcError::MissingInput)?,
        LmsAction::Found { category, words } => found_args(*category, words),
        LmsAction::ItemMenu(of) => item_menu_args(of).ok_or(RpcError::MissingInput)?,
        LmsAction::Alarms => strings(&["alarms", "0", &ALARM_PAGE.to_string(), "filter:all"]),
        LmsAction::AlarmAdd(spec) => add_args(spec)?,
        LmsAction::AlarmUpdate { id, spec } | LmsAction::AlarmTurnOn { id, spec } => {
            update_args(id, spec)?
        }
        LmsAction::AlarmTurnOff { id } => vec![
            "alarm".into(),
            "update".into(),
            format!("id:{id}"),
            "enabled:0".into(),
        ],
        LmsAction::AlarmDelete { id } => vec!["alarm".into(), "delete".into(), format!("id:{id}")],
        LmsAction::AlarmDefaultVolume(v) => vec![
            "alarm".into(),
            "defaultvolume".into(),
            format!("volume:{}", (*v).min(100)),
        ],
        LmsAction::Rename(name) => vec!["name".into(), name.clone()],
        LmsAction::AlarmReplace {
            id,
            spec,
            default,
            keep: true,
            ..
        } => update_args(id, &with_volume(spec, *default)?)?,
        LmsAction::AlarmReplace { spec, .. } => {
            return action_args(&LmsAction::AlarmAdd(spec.clone()));
        }
        LmsAction::SetRepeat(mode) => {
            let mode = match mode {
                Repeat::Off => "0",
                Repeat::One => "1",
                Repeat::All => "2",
            };
            strings(&["playlist", "repeat", mode])
        }
        LmsAction::SetShuffle(mode) => {
            let mode = match mode {
                Shuffle::Off => "0",
                Shuffle::Tracks => "1",
                Shuffle::Albums => "2",
            };
            strings(&["playlist", "shuffle", mode])
        }
        LmsAction::PlayShuffled(_) => return action_args(&LmsAction::SetShuffle(Shuffle::Tracks)),
        LmsAction::Durations {
            kind,
            of,
            start,
            count,
        } => durations_args(*kind, of, *start, *count),
    })
}

fn update_args(id: &str, spec: &AlarmSpec) -> Result<Vec<String>, RpcError> {
    let mut args = vec!["alarm".into(), "update".into(), format!("id:{id}")];
    alarm_args(spec, &mut args)?;
    Ok(args)
}

/// `spec`, with `default` as its own volume when it has none. Sent without a volume, an update
/// would leave the alarm the one it has, and LMS would answer that all went well.
fn with_volume(spec: &AlarmSpec, default: Option<u8>) -> Result<AlarmSpec, RpcError> {
    let volume = spec.volume.or(default).ok_or(RpcError::NoDefaultVolume)?;
    Ok(AlarmSpec {
        volume: Some(volume),
        ..spec.clone()
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::future::{Future, ready};
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};
    use std::time::Duration;

    use melosik_core::{Durations, ItemMenuRequests, KnownAction, MenuOf, OpenedKind, PlayMode};

    use super::*;

    /// Records each request and answers from a queue; `None` echoes `{"id", "result": {}}`.
    #[derive(Default)]
    pub(crate) struct FakeTransport {
        pub sent: RefCell<Vec<(String, Value)>>,
        pub replies: RefCell<VecDeque<Result<Option<Value>, TransportError>>>,
        /// Of the posts that have a wait of their own.
        pub waits: RefCell<Vec<Duration>>,
    }

    impl Transport for FakeTransport {
        fn post(
            &self,
            path: &str,
            body: Vec<u8>,
        ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
            let req: Value = serde_json::from_slice(&body).unwrap();
            self.sent.borrow_mut().push((path.to_owned(), req.clone()));
            let reply = match self.replies.borrow_mut().pop_front() {
                Some(Err(e)) => Err(e),
                Some(Ok(Some(result))) => Ok(json!({"id": req["id"], "result": result})
                    .to_string()
                    .into_bytes()),
                _ => Ok(json!({"id": req["id"], "result": {}})
                    .to_string()
                    .into_bytes()),
            };
            ready(reply)
        }

        fn post_within(
            &self,
            path: &str,
            body: Vec<u8>,
            wait: Duration,
        ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
            self.waits.borrow_mut().push(wait);
            self.post(path, body)
        }

        fn get(
            &self,
            _path: &str,
            _limit: usize,
        ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
            ready(Err(TransportError::Status(404)))
        }
    }

    /// The fake transport never pends: one poll completes the future.
    pub(crate) fn block<F: Future>(f: F) -> F::Output {
        let mut f = pin!(f);
        match f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(v) => v,
            Poll::Pending => panic!("fake transport pended"),
        }
    }

    const MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0x01]);

    fn every_action() -> Vec<LmsAction> {
        let spec = AlarmSpec {
            time: Duration::from_secs(25200),
            days: vec![1, 2],
            enabled: true,
            ..Default::default()
        };
        let go = MenuCommand {
            cmd: vec!["x".into()],
            paged: true,
            ..Default::default()
        };
        vec![
            LmsAction::Play,
            LmsAction::Pause,
            LmsAction::Next,
            LmsAction::Previous,
            LmsAction::SetVolume(150),
            LmsAction::Seek(Duration::from_millis(1500)),
            LmsAction::QueuePlay(2),
            LmsAction::QueueMove { from: 1, to: 3 },
            LmsAction::QueueRemove(4),
            LmsAction::QueuePage {
                start: 0,
                count: 10,
            },
            LmsAction::RootMenu {
                start: 0,
                count: 100,
            },
            LmsAction::Menu {
                command: go,
                input: None,
                start: 0,
                count: 5,
            },
            LmsAction::Alarms,
            LmsAction::AlarmAdd(spec.clone()),
            LmsAction::AlarmUpdate {
                id: "e1".into(),
                spec: spec.clone(),
            },
            LmsAction::AlarmTurnOn {
                id: "e1".into(),
                spec,
            },
            LmsAction::AlarmDelete { id: "e1".into() },
            LmsAction::AlarmDefaultVolume(120),
            LmsAction::QueueClear,
            LmsAction::ItemMenu(MenuOf::Queued {
                track: -1,
                index: 0,
            }),
            LmsAction::Rename("Chambre d'été".into()),
            LmsAction::SetRepeat(Repeat::One),
            LmsAction::SetShuffle(Shuffle::Albums),
            LmsAction::Durations {
                kind: OpenedKind::Folder,
                of: vec![("folder_id".into(), "4".into())],
                start: 100,
                count: 100,
            },
            LmsAction::AlarmTurnOff { id: "e1".into() },
        ]
    }

    #[test]
    fn every_command_targets_the_configured_player() {
        let client = Client::new(FakeTransport::default(), MAC);
        assert_eq!(client.player(), MAC);
        for action in every_action() {
            let reply = match action {
                LmsAction::AlarmAdd(_) => Some(json!({"id": "e9"})),
                LmsAction::AlarmUpdate { .. }
                | LmsAction::AlarmTurnOn { .. }
                | LmsAction::AlarmTurnOff { .. } => Some(json!({"id": "e1"})),
                LmsAction::Alarms | LmsAction::Durations { .. } => Some(json!({"count": 0})),
                _ => None,
            };
            client.transport().replies.borrow_mut().push_back(Ok(reply));
            block(client.perform(&action)).unwrap();
        }
        let sent = client.transport().sent.borrow();
        // An alarm added or turned on takes the switch of the player with it.
        assert_eq!(sent.len(), every_action().len() + 2);
        for (path, req) in sent.iter() {
            assert_eq!(path, JSONRPC_PATH);
            assert_eq!(req["method"], "slim.request");
            assert_eq!(req["params"][0], "02:00:00:00:00:01", "{req}");
        }
    }

    #[test]
    fn an_item_menu_is_asked_and_its_entry_run_without_page_numbers() {
        let client = Client::new(FakeTransport::default(), MAC);
        let recorded: Value =
            serde_json::from_str(include_str!("../fixtures/item_menu_queue_last.json")).unwrap();
        client
            .transport()
            .replies
            .borrow_mut()
            .push_back(Ok(Some(recorded["result"].clone())));
        let of = MenuOf::Queued { track: 4, index: 3 };
        let Reply::ItemMenu(menu) = block(client.perform(&LmsAction::ItemMenu(of))).unwrap() else {
            panic!("not a menu");
        };
        block(client.perform(&LmsAction::Pause)).unwrap();
        assert_eq!(
            *client.transport().waits.borrow(),
            [ITEM_MENU_WAIT],
            "of the menu only"
        );
        let mut requests = ItemMenuRequests::default();
        let run = |command: &MenuCommand, requests: &mut ItemMenuRequests| {
            block(client.perform(&requests.run(command).action)).unwrap()
        };
        let next = menu.known(KnownAction::PlayNext).unwrap();
        assert_eq!(run(next, &mut requests), Reply::Done);
        let save = &menu.entries[0].command;
        assert_eq!(run(save, &mut requests), Reply::Done);
        let sent = client.transport().sent.borrow();
        assert_eq!(
            sent[2].1["params"][1],
            json!(["playlist", "move", "3", "2"])
        );
        assert_eq!(
            sent[3].1["params"][1],
            json!([
                "favorites",
                "add",
                "title:Clicks",
                "url:file:///music/album/04.flac"
            ])
        );
    }

    #[test]
    fn a_command_that_acts_and_fails_is_an_error() {
        let command = MenuCommand {
            cmd: strings(&["favorites", "playlist", "play"]),
            ..MenuCommand::default()
        };
        let action = ItemMenuRequests::default().run(&command).action;
        let client = Client::new(FakeTransport::default(), MAC);
        client.transport().replies.borrow_mut().extend([
            Ok(Some(json!({"networkerror": "timed out", "count": 0}))),
            Err(TransportError::Empty),
        ]);
        let why = block(client.perform(&action)).unwrap_err();
        assert_eq!(why.to_string(), "LMS could not answer: timed out");
        assert!(matches!(
            block(client.perform(&action)),
            Err(RpcError::Transport(TransportError::Empty))
        ));
    }

    #[test]
    fn server_commands_carry_no_player() {
        let client = Client::new(FakeTransport::default(), MAC);
        client
            .transport()
            .replies
            .borrow_mut()
            .push_back(Ok(Some(json!({"_version": "9.1.2"}))));
        assert_eq!(block(client.version()).unwrap(), "9.1.2");
        assert_eq!(
            client.transport().sent.borrow()[0].1["params"],
            json!(["", ["version", "?"]])
        );
        client
            .transport()
            .replies
            .borrow_mut()
            .push_back(Ok(Some(json!({}))));
        assert!(matches!(
            block(client.version()),
            Err(RpcError::Malformed(_))
        ));
    }

    #[test]
    fn a_player_is_grouped_when_its_status_names_a_master() {
        let client = Client::new(FakeTransport::default(), MAC);
        for (status, grouped) in [
            (json!({"mode": "play"}), false),
            (
                json!({
                    "mode": "play",
                    "sync_master": "02:00:00:00:00:09",
                    "sync_slaves": MAC.to_string(),
                }),
                true,
            ),
        ] {
            let mut replies = client.transport().replies.borrow_mut();
            replies.push_back(Ok(Some(status)));
            drop(replies);
            assert_eq!(block(client.grouped()).unwrap(), grouped);
        }
        assert_eq!(
            client.transport().sent.borrow()[0].1["params"],
            json!([MAC.to_string(), ["status", "-", "1"]])
        );
    }

    #[test]
    fn alarm_answers_use_the_jive_alarm_command_of_the_player() {
        let client = Client::new(FakeTransport::default(), MAC);
        block(client.answer_alarm(true)).unwrap();
        block(client.answer_alarm(false)).unwrap();
        let sent = client.transport().sent.borrow();
        assert_eq!(
            sent[0].1["params"],
            json!([MAC.to_string(), ["jivealarm", "snooze:1"]])
        );
        assert_eq!(
            sent[1].1["params"],
            json!([MAC.to_string(), ["jivealarm", "stop:1"]])
        );
    }

    #[test]
    fn power_is_a_command_of_the_player() {
        let client = Client::new(FakeTransport::default(), MAC);
        block(client.power(false)).unwrap();
        block(client.power(true)).unwrap();
        block(client.power_on_silently()).unwrap();
        let sent = client.transport().sent.borrow();
        let expected = [
            json!(["power", "0"]),
            json!(["power", "1"]),
            json!(["power", "1", "1"]),
        ];
        assert_eq!(sent.len(), expected.len());
        for (sent, command) in sent.iter().zip(expected) {
            assert_eq!(sent.1["params"], json!([MAC.to_string(), command]));
        }
    }

    #[test]
    fn pause_and_stop_are_commands_of_the_player() {
        let client = Client::new(FakeTransport::default(), MAC);
        block(client.pause()).unwrap();
        block(client.stop()).unwrap();
        let sent = client.transport().sent.borrow();
        assert_eq!(
            sent[0].1["params"],
            json!([MAC.to_string(), ["pause", "1"]])
        );
        assert_eq!(sent[1].1["params"], json!([MAC.to_string(), ["stop"]]));
    }

    #[test]
    fn a_volume_carries_its_number_when_it_has_one() {
        let client = Client::new(FakeTransport::default(), MAC);
        block(client.set_volume(42, Some(7))).unwrap();
        block(client.set_volume(150, None)).unwrap();
        let sent = client.transport().sent.borrow();
        assert_eq!(
            sent[0].1["params"],
            json!([MAC.to_string(), ["mixer", "volume", "42", "seq_no:7"]])
        );
        assert_eq!(
            sent[1].1["params"],
            json!([MAC.to_string(), ["mixer", "volume", "100"]])
        );
    }

    #[test]
    fn alarms_are_off_only_on_an_explicit_zero() {
        let recorded = |text| {
            let mut reply: Value = serde_json::from_str(text).unwrap();
            reply["result"].take()
        };
        let client = Client::new(FakeTransport::default(), MAC);
        for (result, enabled) in [
            (json!({"_p2": "0"}), false),
            (json!({"_p2": 0}), false),
            (
                recorded(include_str!("../fixtures/alarms_enabled_off.json")),
                false,
            ),
            (
                recorded(include_str!("../fixtures/alarms_enabled_on.json")),
                true,
            ),
            (
                recorded(include_str!("../fixtures/alarms_enabled_default.json")),
                true,
            ),
            (json!({"_p2": ""}), true),
            (json!({}), true),
        ] {
            client
                .transport()
                .replies
                .borrow_mut()
                .push_back(Ok(Some(result.clone())));
            assert_eq!(block(client.alarms_enabled()).unwrap(), enabled, "{result}");
        }
        assert_eq!(
            client.transport().sent.borrow()[0].1["params"],
            json!([MAC.to_string(), ["playerpref", "alarmsEnabled", "?"]])
        );
    }

    #[test]
    fn alarm_sounds_are_read_page_by_page() {
        let client = Client::new(FakeTransport::default(), MAC);
        let item = |n: u32| json!({"url": format!("u{n}"), "title": format!("t{n}")});
        let replies = [
            json!({"count": 3, "item_loop": [item(0), item(1)]}),
            json!({"count": 3, "item_loop": [item(2)]}),
        ];
        for r in replies {
            client
                .transport()
                .replies
                .borrow_mut()
                .push_back(Ok(Some(r)));
        }
        let sounds = block(client.alarm_sounds()).unwrap();
        assert_eq!(
            sounds,
            [("u0", "t0"), ("u1", "t1"), ("u2", "t2")].map(|(u, t)| (u.to_owned(), t.to_owned()))
        );
        let sent = client.transport().sent.borrow();
        assert_eq!(
            sent[1].1["params"],
            json!([MAC.to_string(), ["alarm", "playlists", "2", "100"]])
        );
    }

    #[test]
    fn alarm_sounds_stop_on_an_empty_page_or_the_page_bound() {
        let client = Client::new(FakeTransport::default(), MAC);
        client
            .transport()
            .replies
            .borrow_mut()
            .push_back(Ok(Some(json!({"count": 50, "item_loop": []}))));
        assert!(block(client.alarm_sounds()).unwrap().is_empty());
        assert_eq!(client.transport().sent.borrow().len(), 1);

        let endless = Client::new(FakeTransport::default(), MAC);
        for _ in 0..ALARM_SOUND_PAGES + 2 {
            endless.transport().replies.borrow_mut().push_back(Ok(Some(
                json!({"count": 100_000, "item_loop": [{"url": "u", "title": "t"}]}),
            )));
        }
        assert_eq!(
            block(endless.alarm_sounds()).unwrap().len(),
            ALARM_SOUND_PAGES
        );
        assert_eq!(endless.transport().sent.borrow().len(), ALARM_SOUND_PAGES);

        let oversized = Client::new(FakeTransport::default(), MAC);
        let items: Vec<_> = (0..ALARM_SOUND_PAGE + 50)
            .map(|n| json!({"url": format!("u{n}"), "title": "t"}))
            .collect();
        for _ in 0..ALARM_SOUND_PAGES + 2 {
            oversized
                .transport()
                .replies
                .borrow_mut()
                .push_back(Ok(Some(
                    json!({"count": 100_000, "item_loop": items.clone()}),
                )));
        }
        assert_eq!(
            block(oversized.alarm_sounds()).unwrap().len(),
            ALARM_SOUND_PAGES * ALARM_SOUND_PAGE
        );
        assert_eq!(
            oversized.transport().sent.borrow()[1].1["params"],
            json!([MAC.to_string(), ["alarm", "playlists", "100", "100"]])
        );

        let malformed = Client::new(FakeTransport::default(), MAC);
        malformed
            .transport()
            .replies
            .borrow_mut()
            .push_back(Ok(Some(json!([]))));
        assert!(block(malformed.alarm_sounds()).is_err());
    }

    fn shuffled(
        replies: Vec<Result<Option<Value>, TransportError>>,
    ) -> (Result<Reply, RpcError>, Vec<Value>) {
        let client = Client::new(FakeTransport::default(), MAC);
        client.transport().replies.borrow_mut().extend(replies);
        let command = MenuCommand {
            cmd: vec!["playlistcontrol".into()],
            params: vec![
                ("cmd".into(), "load".into()),
                ("album_id".into(), "7".into()),
            ],
            paged: false,
            next_window: Some("nowPlaying".into()),
        };
        let played = block(client.perform(&LmsAction::PlayShuffled(command)));
        let sent = client.transport().sent.borrow();
        let sent = sent.iter().map(|s| s.1["params"][1].clone()).collect();
        (played, sent)
    }

    #[test]
    fn the_durations_of_a_list_are_read_or_refused() {
        let client = Client::new(FakeTransport::default(), MAC);
        let page = json!({"count": 130, "titles_loop": [{"duration": 60}, {"duration": 30}]});
        let replies = [Ok(Some(page)), Ok(Some(json!({"titles_loop": []})))];
        client.transport().replies.borrow_mut().extend(replies);
        let action = LmsAction::Durations {
            kind: OpenedKind::Album,
            of: vec![("album_id".into(), "7".into())],
            start: 100,
            count: 100,
        };
        assert_eq!(
            block(client.perform(&action)).unwrap(),
            Reply::Durations(Durations {
                total: 130,
                read: 2,
                sum: Some(Duration::from_secs(90)),
            })
        );
        assert!(matches!(
            block(client.perform(&action)),
            Err(RpcError::Model(_))
        ));
        let sent = client.transport().sent.borrow();
        assert_eq!(
            sent[0].1["params"][1],
            json!(["titles", "100", "100", "album_id:7", "tags:d"])
        );
    }

    fn load_shuffled() -> Vec<Value> {
        vec![
            json!(["playlist", "shuffle", "1"]),
            json!(["playlistcontrol", "cmd:load", "album_id:7"]),
            json!(["playlist", "shuffle", "?"]),
        ]
    }

    #[test]
    fn a_list_is_shuffled_before_it_is_loaded() {
        for order in [json!({"_shuffle": 1}), json!({"_shuffle": "1"})] {
            let (played, sent) = shuffled(vec![
                Ok(Some(json!({}))),
                Ok(Some(json!({"count": 12}))),
                Ok(Some(order)),
            ]);
            assert_eq!(played.unwrap(), Reply::Done);
            assert_eq!(sent, load_shuffled());
        }
    }

    #[test]
    fn a_list_the_server_did_not_shuffle_plays_in_order() {
        for order in [json!({"_shuffle": 0}), json!({"_shuffle": 2}), json!({})] {
            let (played, sent) = shuffled(vec![
                Ok(Some(json!({}))),
                Ok(Some(json!({"count": 12}))),
                Ok(Some(order)),
            ]);
            assert_eq!(played.unwrap(), Reply::InOrder);
            assert_eq!(sent, load_shuffled());
        }
    }

    #[test]
    fn a_list_is_not_loaded_when_its_order_is_not_set() {
        let (played, sent) = shuffled(vec![Err(TransportError::Timeout)]);
        assert!(played.is_err());
        assert_eq!(sent, load_shuffled()[..1]);
    }

    #[test]
    fn a_list_the_server_refuses_to_load_is_a_failure() {
        let refusal = json!({"networkerror": "no"});
        let (played, sent) = shuffled(vec![Ok(Some(json!({}))), Ok(Some(refusal))]);
        assert!(played.is_err());
        assert_eq!(sent, load_shuffled()[..2]);
    }

    #[test]
    fn a_list_that_plays_is_played_whether_or_not_its_order_is_read() {
        let (played, sent) = shuffled(vec![
            Ok(Some(json!({}))),
            Ok(Some(json!({"count": 12}))),
            Err(TransportError::Timeout),
        ]);
        assert_eq!(played.unwrap(), Reply::Done);
        assert_eq!(sent, load_shuffled());
    }

    fn saving(replies: Vec<Value>, replace: bool) -> (Result<QueueSaved, RpcError>, Vec<Value>) {
        saving_as("AC/DC", replies, replace)
    }

    fn saving_as(
        name: &str,
        replies: Vec<Value>,
        replace: bool,
    ) -> (Result<QueueSaved, RpcError>, Vec<Value>) {
        let client = Client::new(FakeTransport::default(), MAC);
        let replies = replies.into_iter().map(|r| Ok(Some(r)));
        client.transport().replies.borrow_mut().extend(replies);
        let action = LmsAction::QueueSave {
            name: name.into(),
            replace,
        };
        let saved = block(client.perform(&action)).map(|reply| match reply {
            Reply::QueueSaved(saved) => saved,
            other => panic!("{other:?}"),
        });
        let sent = client.transport().sent.borrow();
        let sent = sent.iter().map(|s| s.1["params"].clone()).collect();
        (saved, sent)
    }

    fn folder() -> Value {
        json!({"_p2": "/music/lists"})
    }

    /// The status of a server that is not scanning.
    fn idle() -> Value {
        json!({})
    }

    fn save_params() -> Value {
        json!([MAC.to_string(), ["playlist", "save", "AC/DC", "silent:1"]])
    }

    #[test]
    fn a_queue_is_saved_under_a_new_name() {
        let other = json!({"id": 1, "playlist": "AC", "url": "file:///music/lists/AC%20D.m3u"});
        let list = json!({"count": 1, "playlists_loop": [other]});
        let (saved, sent) = saving(vec![folder(), idle(), list, json!({})], false);
        assert_eq!(saved, Ok(QueueSaved::Saved));
        assert_eq!(
            sent,
            [
                json!(["", ["pref", "playlistdir", "?"]]),
                json!(["", ["serverstatus", "0", "0"]]),
                json!(["", ["playlists", "0", "100", "tags:u"]]),
                save_params(),
            ]
        );
    }

    #[test]
    fn a_playlist_of_the_same_file_is_not_replaced_unasked() {
        let row =
            |file: &str| json!({"id": 1, "playlist": "Hells", "url": format!("file:///l/{file}")});
        let first = json!({"count": 2, "playlists_loop": [row("a.m3u")]});
        let second = json!({"count": 2, "playlists_loop": [row("AC%20DC.m3u")]});
        let (saved, sent) = saving(vec![folder(), idle(), first, second], false);
        assert_eq!(saved, Ok(QueueSaved::Exists));
        assert_eq!(sent[3], json!(["", ["playlists", "1", "100", "tags:u"]]));
        assert_eq!(sent.len(), 4);

        let (saved, sent) = saving(vec![folder(), json!({})], true);
        assert_eq!(saved, Ok(QueueSaved::Saved));
        assert_eq!(sent[1..], [save_params()]);
    }

    #[test]
    fn a_playlist_of_nearly_the_same_name_is_not_replaced_unasked() {
        let cases = [
            ("AC/DC", "Hells", "ac%20dc.m3u"),
            ("AC/DC", "ac dc", "hells.m3u"),
            ("Été", "Summer", "%C3%A9t%C3%89.m3u"),
            // A file named by another program, in Latin-1.
            ("Été", "Été", "%C9t%E9.m3u"),
        ];
        let answers = cases.map(|(name, title, file)| {
            let row = json!({"id": 1, "playlist": title, "url": format!("file:///l/{file}")});
            let list = json!({"count": 1, "playlists_loop": [row]});
            let (saved, sent) = saving_as(name, vec![folder(), idle(), list, json!({})], false);
            (saved, sent.len())
        });
        assert_eq!(answers, [const { (Ok(QueueSaved::Exists), 3) }; 4]);
    }

    #[test]
    fn a_playlist_list_not_read_to_its_end_saves_nothing() {
        let row = json!({"id": 1, "url": "file:///l/a.m3u"});
        let page = json!({"count": 100_000, "playlists_loop": [row]});
        let first = json!({"count": 2, "playlists_loop": [row]});
        let grown = json!({"count": 3, "playlists_loop": [row, row]});
        let mut endless = vec![page; PLAYLIST_PAGES + 2];
        endless.insert(0, idle());
        endless.insert(0, folder());
        for (replies, asked) in [
            (vec![folder(), idle(), json!([])], 3),
            (vec![folder(), idle(), json!({"count": 5})], 3),
            (vec![folder(), idle(), json!({"count": "many"})], 3),
            (vec![folder(), idle(), json!({"playlists_loop": [row]})], 3),
            // LMS answers so past the end: the list got shorter while it was read.
            (vec![folder(), idle(), first.clone(), json!({})], 4),
            (vec![folder(), idle(), first, grown], 4),
            (endless, PLAYLIST_PAGES + 2),
        ] {
            let (saved, sent) = saving(replies, false);
            assert!(matches!(saved, Err(RpcError::Malformed(_))), "{saved:?}");
            assert_eq!(sent.len(), asked);
            assert!(!sent.contains(&save_params()));
        }
    }

    #[test]
    fn a_playlist_without_its_url_saves_nothing() {
        let list = json!({"count": 1, "playlists_loop": [{"id": 1, "playlist": "a"}]});
        let (saved, sent) = saving(vec![folder(), idle(), list, json!({})], false);
        assert!(matches!(saved, Err(RpcError::Malformed(_))), "{saved:?}");
        assert_eq!(sent.len(), 3);
    }

    #[test]
    fn a_first_playlist_is_saved_on_a_server_that_has_none() {
        let (saved, sent) = saving(vec![folder(), idle(), json!({}), json!({})], false);
        assert_eq!(saved, Ok(QueueSaved::Saved));
        assert_eq!(sent[3], save_params());

        let scan = json!({"rescan": 1});
        let failed = json!({"writeError": 1});
        let (saved, _) = saving(vec![folder(), idle(), json!({}), failed, scan], false);
        assert_eq!(saved, Ok(QueueSaved::Scanning));
    }

    #[test]
    fn a_scan_is_told_before_anything_is_written() {
        let (saved, sent) = saving(vec![folder(), json!({"rescan": 1}), json!({})], false);
        assert_eq!(saved, Ok(QueueSaved::Scanning));
        assert_eq!(sent[1], json!(["", ["serverstatus", "0", "0"]]));
        assert_eq!(sent.len(), 2);

        // A replacement the user confirmed is tried all the same.
        let (saved, sent) = saving(vec![folder(), json!({})], true);
        assert_eq!(saved, Ok(QueueSaved::Saved));
        assert_eq!(sent[1..], [save_params()]);
    }

    #[test]
    fn a_save_that_wrote_nothing_says_why() {
        for none in [json!({"_p2": ""}), json!({"_p2": null}), json!({})] {
            let (saved, sent) = saving(vec![none], false);
            assert_eq!(saved, Ok(QueueSaved::NoFolder));
            assert_eq!(sent.len(), 1);
        }
        let failed = json!({"writeError": 1});
        for (status, why) in [
            (json!({"rescan": "1"}), QueueSaved::Scanning),
            (json!({"lastscan": "1"}), QueueSaved::NotWritten),
        ] {
            let (saved, sent) = saving(vec![folder(), failed.clone(), status], true);
            assert_eq!(saved, Ok(why));
            assert_eq!(sent[2], json!(["", ["serverstatus", "0", "0"]]));
        }
    }

    #[test]
    fn a_file_name_is_read_from_its_url() {
        for (url, name) in [
            ("file:///l/AC%20DC.m3u", "AC DC.m3u"),
            ("file:///l/%C3%89t%c3%a9.m3u", "Été.m3u"),
            ("file:///l/100%.m3u", "100%.m3u"),
            ("file:///l/a%4", "a%4"),
            ("file:///l/a%zzb", "a%zzb"),
            ("plain", "plain"),
            ("", ""),
        ] {
            assert_eq!(url_file_name(url), name.as_bytes(), "{url}");
        }
    }

    #[test]
    fn each_playback_mode_has_the_number_lms_gives_it() {
        let sent = |action| action_args(&action).unwrap()[1..].join(" ");
        for (repeat, line) in [
            (Repeat::Off, "repeat 0"),
            (Repeat::One, "repeat 1"),
            (Repeat::All, "repeat 2"),
        ] {
            assert_eq!(sent(LmsAction::SetRepeat(repeat)), line);
        }
        for (shuffle, line) in [
            (Shuffle::Off, "shuffle 0"),
            (Shuffle::Tracks, "shuffle 1"),
            (Shuffle::Albums, "shuffle 2"),
        ] {
            assert_eq!(sent(LmsAction::SetShuffle(shuffle)), line);
        }
    }

    #[test]
    fn command_lines_follow_the_lms_cli() {
        let args: Vec<Vec<String>> = every_action()
            .iter()
            .map(|a| action_args(a).unwrap())
            .collect();
        assert_eq!(args[0], ["play"]);
        assert_eq!(args[1], ["pause", "1"]);
        assert_eq!(args[2], ["playlist", "index", "+1"]);
        assert_eq!(args[3], ["button", "jump_rew"]);
        assert_eq!(args[4], ["mixer", "volume", "100"]);
        assert_eq!(args[5], ["time", "1.500"]);
        assert_eq!(args[6], ["playlist", "index", "2"]);
        assert_eq!(args[7], ["playlist", "move", "1", "3"]);
        assert_eq!(args[8], ["playlist", "delete", "4"]);
        assert_eq!(args[9], ["status", "0", "10", STATUS_TAGS]);
        assert_eq!(args[10], ["menu", "0", "100", "direct:1"]);
        assert_eq!(args[11], ["x", "0", "5"]);
        assert_eq!(args[18], ["playlist", "clear"]);
        assert_eq!(args[19][..2], ["trackinfo", "items"]);
        assert_eq!(
            args[13],
            [
                "alarm",
                "add",
                "time:25200",
                "dow:1,2",
                "enabled:1",
                "repeat:0",
                "url:0"
            ]
        );
        assert_eq!(args[14][..3], ["alarm", "update", "id:e1"]);
        assert_eq!(args[15][..3], ["alarm", "update", "id:e1"]);
        assert_eq!(args[16], ["alarm", "delete", "id:e1"]);
        assert_eq!(args[17], ["alarm", "defaultvolume", "volume:100"]);
        assert_eq!(args[20], ["name", "Chambre d'été"]);
        assert_eq!(
            args.last().unwrap()[..],
            ["alarm", "update", "id:e1", "enabled:0"]
        );
        let full = AlarmSpec {
            days: vec![0],
            volume: Some(120),
            url: Some("file:///a.m3u".into()),
            shuffle: Some(2),
            ..Default::default()
        };
        let args = action_args(&LmsAction::AlarmAdd(full.clone())).unwrap();
        assert_eq!(
            args[6..],
            ["volume:100", "shufflemode:2", "url:file:///a.m3u"]
        );
        let replace = |keep| LmsAction::AlarmReplace {
            id: "e1".into(),
            copy: None,
            spec: AlarmSpec {
                volume: None,
                ..full.clone()
            },
            default: Some(35),
            keep,
        };
        let args = action_args(&replace(false)).unwrap();
        assert_eq!(args[..2], ["alarm", "add"]);
        assert_eq!(args[6..], ["shufflemode:2", "url:file:///a.m3u"]);
        let args = action_args(&replace(true)).unwrap();
        assert_eq!(args[..3], ["alarm", "update", "id:e1"]);
        assert_eq!(
            args[7..],
            ["volume:35", "shufflemode:2", "url:file:///a.m3u"]
        );
    }

    type Answer = Result<Option<Value>, TransportError>;

    /// Performs `AlarmReplace` of e1, the default being 35; the commands sent, without their
    /// player.
    fn replaced(
        copy: Option<&str>,
        volume: Option<u8>,
        keep: bool,
        replies: Vec<Answer>,
    ) -> (Result<Reply, RpcError>, Vec<Value>) {
        replaced_with(Some(35), copy, volume, keep, replies)
    }

    fn uuid_from(serverstatus: Value) -> Option<String> {
        let client = Client::new(FakeTransport::default(), MAC);
        let reply = Ok(Some(serverstatus));
        client.transport().replies.borrow_mut().push_back(reply);
        let uuid = block(client.server_uuid()).unwrap();
        let sent = client.transport().sent.borrow();
        assert_eq!(sent[0].1["params"], json!(["", ["serverstatus", "0", "0"]]));
        uuid
    }

    #[test]
    fn a_server_is_known_by_the_uuid_of_its_status() {
        let uuid = "6a1c3b52-0e3d-4b51-9c0e-0a8f5f0d2b11";
        let status = json!({"version": "9.1.2", "uuid": uuid, "player count": 1});
        assert_eq!(uuid_from(status).as_deref(), Some(uuid));
        assert_eq!(uuid_from(json!({"version": "7.7.2"})), None);
        assert_eq!(uuid_from(json!({"uuid": "x".repeat(UUID_MAX + 1)})), None);
    }

    fn replaced_with(
        default: Option<u8>,
        copy: Option<&str>,
        volume: Option<u8>,
        keep: bool,
        replies: Vec<Answer>,
    ) -> (Result<Reply, RpcError>, Vec<Value>) {
        let client = Client::new(FakeTransport::default(), MAC);
        client.transport().replies.borrow_mut().extend(replies);
        let result = block(client.perform(&LmsAction::AlarmReplace {
            id: "e1".into(),
            copy: copy.map(Into::into),
            spec: AlarmSpec {
                time: Duration::from_secs(60),
                days: vec![1],
                volume,
                shuffle: Some(1),
                url: Some("file:///a.m3u".into()),
                ..Default::default()
            },
            default,
            keep,
        }));
        let sent = client.transport().sent.borrow();
        let commands = sent.iter().map(|(_, r)| r["params"][1].clone()).collect();
        (result, commands)
    }

    fn spec_args(head: &[&str], volume: Option<&str>) -> Value {
        let times = ["time:60", "dow:1", "enabled:0", "repeat:0"];
        let sound = ["shufflemode:1", "url:file:///a.m3u"];
        json!([head, &times[..], volume.as_slice(), &sound[..]].concat())
    }

    fn id(id: &str) -> Answer {
        Ok(Some(json!({"id": id})))
    }

    /// The alarms LMS has: e1 when `there`, and another one.
    fn listed(there: bool) -> Answer {
        let ids: &[&str] = if there { &["e9", "e1"] } else { &["e9"] };
        let alarms: Vec<_> = ids
            .iter()
            .map(|id| json!({"id": id, "time": 60, "dow": "1"}))
            .collect();
        Ok(Some(json!({"count": alarms.len(), "alarms_loop": alarms})))
    }

    fn list_args() -> Value {
        json!(["alarms", "0", "100", "filter:all"])
    }

    const ADD: &[&str] = &["alarm", "add"];
    const UPDATE_OLD: &[&str] = &["alarm", "update", "id:e1"];
    const UPDATE_COPY: &[&str] = &["alarm", "update", "id:e2"];

    #[test]
    fn a_replaced_alarm_is_added_again_then_the_old_one_is_deleted() {
        for (volume, arg) in [(None, None), (Some(70), Some("volume:70"))] {
            let replies = vec![listed(true), id("e2"), Ok(None)];
            let (result, sent) = replaced(None, volume, false, replies);
            assert_eq!(result, Ok(Reply::AlarmId("e2".into())));
            assert_eq!(
                sent,
                [
                    list_args(),
                    spec_args(ADD, arg),
                    json!(["alarm", "delete", "id:e1"])
                ]
            );
        }
    }

    #[test]
    fn an_alarm_lms_no_longer_has_is_not_added_again() {
        let (result, sent) = replaced(None, None, false, vec![listed(false), id("e2")]);
        assert_eq!(result, Err(RpcError::UnknownAlarm("e1".into())));
        assert_eq!(sent, [list_args()]);

        // An entry that cannot be read is still an alarm LMS has.
        let unread = Ok(Some(json!({"count": 1, "alarms_loop": [{"id": "e1"}]})));
        let (result, _) = replaced(None, None, false, vec![unread, id("e2"), Ok(None)]);
        assert_eq!(result, Ok(Reply::AlarmId("e2".into())));

        for unknown in [Ok(None), Err(TransportError::Timeout)] {
            let (result, sent) = replaced(None, None, false, vec![unknown, id("e2")]);
            assert!(result.is_err());
            assert_eq!(sent, [list_args()]);
        }
    }

    #[test]
    fn an_alarm_is_turned_off_alone_and_only_when_lms_has_it() {
        let off = LmsAction::AlarmTurnOff { id: "e1".into() };
        let unknown = Err(RpcError::UnknownAlarm("e1".into()));
        for (reply, expected) in [(id("e1"), Ok(Reply::Done)), (Ok(None), unknown)] {
            let (result, sent) = performed(&off, vec![reply]);
            assert_eq!(result, expected);
            assert_eq!(sent, [json!(["alarm", "update", "id:e1", "enabled:0"])]);
        }
    }

    #[test]
    fn an_alarm_that_was_not_added_deletes_nothing() {
        let lost = || TransportError::Timeout;
        for reply in [Ok(None), Ok(Some(json!({"count": 1}))), Err(lost())] {
            let (result, sent) = replaced(None, None, false, vec![listed(true), reply]);
            assert!(result.is_err());
            assert_eq!(sent, [list_args(), spec_args(ADD, None)]);
        }
        let (result, sent) = replaced(Some("e2"), None, false, vec![Err(lost())]);
        assert!(result.is_err());
        assert_eq!(sent, [spec_args(UPDATE_COPY, Some("volume:35"))]);
    }

    #[test]
    fn a_copy_given_back_to_the_default_takes_its_value() {
        let found = vec![id("e2"), Ok(None)];
        let (result, sent) = replaced(Some("e2"), None, false, found);
        assert_eq!(result, Ok(Reply::AlarmId("e2".into())));
        assert_eq!(
            sent,
            [
                spec_args(UPDATE_COPY, Some("volume:35")),
                json!(["alarm", "delete", "id:e1"])
            ]
        );
    }

    #[test]
    fn an_alarm_is_not_left_at_its_volume_when_the_default_is_unknown() {
        for (copy, keep) in [(None, true), (Some("e2"), true), (Some("e2"), false)] {
            let replies = || vec![id("e1"), Ok(None)];
            let (result, sent) = replaced_with(None, copy, None, keep, replies());
            assert_eq!(result, Err(RpcError::NoDefaultVolume), "{copy:?} {keep}");
            assert_eq!(sent, Vec::<Value>::new());
            let (result, _) = replaced_with(None, copy, Some(70), keep, replies());
            assert!(result.is_ok(), "{copy:?} {keep}: {result:?}");
        }
        // A new alarm follows the default, known or not.
        let replies = vec![listed(true), id("e2"), Ok(None)];
        let (result, _) = replaced_with(None, None, None, false, replies);
        assert_eq!(result, Ok(Reply::AlarmId("e2".into())));
    }

    #[test]
    fn a_failed_delete_names_the_copy_and_a_new_try_uses_it() {
        let failed = vec![listed(true), id("e2"), Err(TransportError::Timeout)];
        let (result, _) = replaced(None, None, false, failed);
        let Err(RpcError::AlarmLeft { copy, .. }) = result else {
            panic!("{result:?}");
        };
        assert_eq!(copy, "e2");
        let delete = json!(["alarm", "delete", "id:e1"]);
        let own = Some("volume:70");
        let found = vec![id("e2"), Ok(None)];
        let (result, sent) = replaced(Some(&copy), Some(70), false, found);
        assert_eq!(result, Ok(Reply::AlarmId("e2".into())));
        assert_eq!(sent, [spec_args(UPDATE_COPY, own), delete.clone()]);
        let gone = vec![Ok(None), id("e3"), Ok(None)];
        let (result, sent) = replaced(Some(&copy), None, false, gone);
        assert_eq!(result, Ok(Reply::AlarmId("e3".into())));
        assert_eq!(
            sent,
            [
                spec_args(UPDATE_COPY, Some("volume:35")),
                spec_args(ADD, None),
                delete
            ]
        );
    }

    #[test]
    fn a_kept_alarm_takes_a_volume_of_its_own_and_its_copy_is_deleted() {
        let done = Ok(Reply::AlarmId("e1".into()));
        let (result, sent) = replaced(None, None, true, vec![id("e1")]);
        assert_eq!(result, done);
        assert_eq!(sent, [spec_args(UPDATE_OLD, Some("volume:35"))]);

        let (result, sent) = replaced(Some("e2"), Some(70), true, vec![id("e1"), Ok(None)]);
        assert_eq!(result, done);
        assert_eq!(
            sent,
            [
                spec_args(UPDATE_OLD, Some("volume:70")),
                json!(["alarm", "delete", "id:e2"])
            ]
        );

        let failed = vec![id("e1"), Err(TransportError::Timeout)];
        let (result, _) = replaced(Some("e2"), None, true, failed);
        assert!(
            matches!(&result, Err(RpcError::AlarmLeft { copy, .. }) if copy == "e2"),
            "{result:?}"
        );

        let (result, sent) = replaced(Some("e2"), None, true, vec![Ok(None)]);
        assert_eq!(result, Err(RpcError::UnknownAlarm("e1".into())));
        assert_eq!(sent.len(), 1, "the copy is the only alarm left");
    }

    /// An alarm without a URL leaves the one LMS has: the local copy drops a long one.
    #[test]
    fn an_update_without_a_source_does_not_name_one() {
        let spec = AlarmSpec {
            days: vec![1],
            ..Default::default()
        };
        let id = || "e1".to_string();
        for action in [
            LmsAction::AlarmUpdate {
                id: id(),
                spec: spec.clone(),
            },
            LmsAction::AlarmTurnOn {
                id: id(),
                spec: spec.clone(),
            },
        ] {
            let args = action_args(&action).unwrap();
            assert!(!args.iter().any(|a| a.starts_with("url:")), "{args:?}");
        }
    }

    #[test]
    fn a_replacement_without_a_source_keeps_the_one_lms_has_whole() {
        let long = format!("file:///{}", "a".repeat(5000));
        for (read, sent_url) in [
            (json!(long), format!("url:{long}")),
            (json!("CURRENT_PLAYLIST"), "url:0".to_owned()),
        ] {
            let alarm = json!({"id": "e1", "time": 60, "dow": "1", "url": read});
            let list = || Ok(Some(json!({"count": 1, "alarms_loop": [alarm.clone()]})));
            // Without a copy, then with one LMS no longer has.
            for (copy, replies) in [
                (None, vec![list(), id("e2"), Ok(None)]),
                (Some("e2"), vec![Ok(None), list(), id("e3"), Ok(None)]),
            ] {
                let action = LmsAction::AlarmReplace {
                    id: "e1".into(),
                    copy: copy.map(Into::into),
                    spec: AlarmSpec {
                        days: vec![1],
                        ..Default::default()
                    },
                    default: Some(35),
                    keep: false,
                };
                let (result, sent) = performed(&action, replies);
                assert!(result.is_ok(), "{result:?}");
                let add = &sent[sent.len() - 2];
                assert_eq!(add[1], "add");
                assert_eq!(add.as_array().unwrap().last().unwrap(), sent_url.as_str());
            }
        }
    }

    #[test]
    fn an_update_answered_without_an_id_is_an_error() {
        let client = Client::new(FakeTransport::default(), MAC);
        let update = LmsAction::AlarmUpdate {
            id: "e1".into(),
            spec: AlarmSpec {
                days: vec![1],
                ..Default::default()
            },
        };
        assert_eq!(
            block(client.perform(&update)),
            Err(RpcError::UnknownAlarm("e1".into()))
        );
        client.transport().replies.borrow_mut().push_back(id("e1"));
        assert_eq!(block(client.perform(&update)), Ok(Reply::Done));
    }

    /// What `perform` answers and the commands it sent.
    fn performed(
        action: &LmsAction,
        replies: Vec<Result<Option<Value>, TransportError>>,
    ) -> (Result<Reply, RpcError>, Vec<Value>) {
        let client = Client::new(FakeTransport::default(), MAC);
        client.transport().replies.borrow_mut().extend(replies);
        let result = block(client.perform(action));
        let sent = client.transport().sent.borrow();
        let commands = sent.iter().map(|(_, r)| r["params"][1].clone()).collect();
        (result, commands)
    }

    #[test]
    fn an_alarm_turned_on_turns_the_switch_of_the_player_on_after_it() {
        let spec = AlarmSpec {
            days: vec![1],
            enabled: true,
            ..Default::default()
        };
        let turn_on = LmsAction::AlarmTurnOn {
            id: "e1".into(),
            spec: spec.clone(),
        };
        let switch = json!(["playerpref", "alarmsEnabled", "1"]);
        for (action, reply) in [
            (LmsAction::AlarmAdd(spec), Reply::AlarmId("e1".into())),
            (turn_on, Reply::Done),
        ] {
            let (result, sent) = performed(&action, vec![id("e1"), Ok(None)]);
            assert_eq!(result, Ok(reply));
            assert_eq!(sent, [json!(action_args(&action).unwrap()), switch.clone()]);

            // Refused, the alarm leaves the switch alone.
            for refused in [Ok(None), Err(TransportError::Timeout)] {
                let (result, sent) = performed(&action, vec![refused]);
                assert!(result.is_err());
                assert_eq!(sent.len(), 1, "{action:?}");
            }

            let lost = vec![id("e1"), Err(TransportError::Timeout)];
            let (result, sent) = performed(&action, lost);
            assert_eq!(
                result,
                Err(RpcError::AlarmsLeftOff {
                    id: "e1".into(),
                    why: TransportError::Timeout.to_string(),
                })
            );
            assert_eq!(sent.len(), 2);
        }
    }

    #[test]
    fn a_saved_alarm_leaves_the_switch_of_the_player_alone() {
        let on = AlarmSpec {
            days: vec![1],
            enabled: true,
            ..Default::default()
        };
        let off = AlarmSpec {
            enabled: false,
            ..on.clone()
        };
        for action in [
            LmsAction::AlarmUpdate {
                id: "e1".into(),
                spec: on,
            },
            LmsAction::AlarmAdd(off),
        ] {
            let (result, sent) = performed(&action, vec![id("e1")]);
            assert!(result.is_ok(), "{result:?}");
            assert_eq!(sent, [json!(action_args(&action).unwrap())]);
        }
    }

    #[test]
    fn a_replaced_alarm_keeps_its_state_and_leaves_the_switch_of_the_player_alone() {
        for (enabled, own) in [(true, "enabled:1"), (false, "enabled:0")] {
            let action = LmsAction::AlarmReplace {
                id: "e1".into(),
                copy: None,
                spec: AlarmSpec {
                    days: vec![1],
                    enabled,
                    ..Default::default()
                },
                default: Some(35),
                keep: false,
            };
            let (result, sent) = performed(&action, vec![listed(true), id("e2"), Ok(None)]);
            assert_eq!(result, Ok(Reply::AlarmId("e2".into())));
            assert_eq!(sent.len(), 3, "the list, the addition, the deletion");
            assert!(sent[1].as_array().unwrap().contains(&json!(own)));
            assert!(!json!(sent).to_string().contains("alarmsEnabled"));
        }
    }

    #[test]
    fn the_default_alarm_volume_is_a_player_preference() {
        let client = Client::new(FakeTransport::default(), MAC);
        for (result, volume) in [
            (json!({"_p2": "35"}), Some(35)),
            (json!({"_p2": 0}), Some(0)),
            (json!({"_p2": 300}), Some(100)),
            (json!({"_p2": ""}), None),
            (json!({}), None),
        ] {
            client
                .transport()
                .replies
                .borrow_mut()
                .push_back(Ok(Some(result.clone())));
            assert_eq!(
                block(client.alarm_default_volume()).unwrap(),
                volume,
                "{result}"
            );
        }
        assert_eq!(
            client.transport().sent.borrow()[0].1["params"],
            json!([MAC.to_string(), ["playerpref", "alarmDefaultVolume", "?"]])
        );
    }

    #[test]
    fn invalid_actions_send_nothing() {
        let client = Client::new(FakeTransport::default(), MAC);
        let bad_days = AlarmSpec {
            days: vec![7],
            ..Default::default()
        };
        let no_days = AlarmSpec::default();
        let needs_input = MenuCommand {
            cmd: vec!["search".into()],
            params: vec![("q".into(), "__INPUT__".into())],
            ..Default::default()
        };
        for action in [
            LmsAction::AlarmAdd(no_days),
            LmsAction::AlarmUpdate {
                id: "x".into(),
                spec: bad_days,
            },
            LmsAction::Menu {
                command: needs_input,
                input: None,
                start: 0,
                count: 1,
            },
        ] {
            assert!(block(client.perform(&action)).is_err());
        }
        assert!(client.transport().sent.borrow().is_empty());
    }

    #[test]
    fn replies_are_matched_to_their_request_id() {
        assert_eq!(
            parse_reply(br#"{"id":7,"result":{"a":1}}"#, 7).unwrap(),
            json!({"a": 1})
        );
        assert_eq!(
            parse_reply(br#"{"id":"7","result":{}}"#, 7).unwrap(),
            json!({})
        );
        assert!(matches!(
            parse_reply(br#"{"id":6,"result":{}}"#, 7),
            Err(RpcError::IdMismatch { expected: 7, .. })
        ));
        assert!(matches!(
            parse_reply(br#"{"result":{}}"#, 7),
            Err(RpcError::IdMismatch { .. })
        ));
        assert!(matches!(
            parse_reply(br#"{"id":7}"#, 7),
            Err(RpcError::Malformed(_))
        ));
        assert!(matches!(
            parse_reply(b"<html>", 7),
            Err(RpcError::Malformed(_))
        ));
        assert_eq!(
            parse_reply(b"", 7),
            Err(RpcError::Transport(TransportError::Empty))
        );
    }

    #[test]
    fn request_ids_increase() {
        let client = Client::new(FakeTransport::default(), MAC);
        block(client.player_request(vec!["play".into()])).unwrap();
        block(client.server_request(vec!["rescan".into()])).unwrap();
        let sent = client.transport().sent.borrow();
        assert_eq!(
            (sent[0].1["id"].as_u64(), sent[1].1["id"].as_u64()),
            (Some(1), Some(2))
        );
    }

    #[test]
    fn replies_are_decoded_by_action() {
        let client = Client::new(FakeTransport::default(), MAC);
        let fx = |t: &str| serde_json::from_str::<Value>(t).unwrap()["result"].clone();
        let q = client.transport();
        q.replies.borrow_mut().extend([
            Ok(Some(fx(include_str!("../fixtures/menu_home.json")))),
            Ok(Some(fx(include_str!("../fixtures/status_queue.json")))),
            Ok(Some(fx(include_str!("../fixtures/alarms_one.json")))),
            Ok(Some(fx(include_str!("../fixtures/status_queue.json")))),
            Err(TransportError::Timeout),
            Ok(Some(json!({}))),
        ]);
        let Reply::Menu(menu) = block(client.perform(&LmsAction::RootMenu {
            start: 0,
            count: 100,
        }))
        .unwrap() else {
            panic!("menu expected")
        };
        assert_eq!(menu.total, 51);
        let Reply::Queue(queue) = block(client.perform(&LmsAction::QueuePage {
            start: 0,
            count: 10,
        }))
        .unwrap() else {
            panic!("queue expected")
        };
        assert_eq!(queue.items.len(), 3);
        let Reply::Alarms(alarms, _) = block(client.perform(&LmsAction::Alarms)).unwrap() else {
            panic!("alarms expected")
        };
        assert_eq!(alarms[0].id, "e1f43ade");
        assert_eq!(block(client.now_playing()).unwrap().mode, PlayMode::Play);
        assert_eq!(
            block(client.perform(&LmsAction::Play)),
            Err(RpcError::Transport(TransportError::Timeout))
        );
        let add = LmsAction::AlarmAdd(AlarmSpec {
            days: vec![1],
            ..Default::default()
        });
        assert!(matches!(
            block(client.perform(&add)),
            Err(RpcError::Malformed(_))
        ));
        assert_eq!(
            block(client.transport().get("/x", 1)),
            Err(TransportError::Status(404))
        );
    }
}
