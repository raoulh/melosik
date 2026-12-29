use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use melosik_core::{
    Mac, PcmParams, PlayerCommand, PlayerEvent, StreamFormat, StreamStart, Transition,
};
use melosik_slimproto::{
    ClientMessage, DEVICE_SQUEEZEPLAY, Helo, ServerMessage, Stat, Strm, StrmCommand,
};

use crate::status::EngineStatus;
use crate::volume::KnobGain;

const STAT_EVERY: Duration = Duration::from_secs(1);
/// A timed unpause further ahead than this is taken as already late, as squeezelite does.
const START_AHEAD_MS: i32 = 10_000;
/// LMS corrects a member by at most 10 s; a longer timed pause or skip is a bad command,
/// bounded so that it cannot silence the player or drain its stream for days.
const MAX_INTERVAL_MS: u32 = START_AHEAD_MS.unsigned_abs();
/// Length of the sync group id LMS sends in `serv`; anything else leaves the group.
const SYNC_GROUP_LEN: usize = 10;

fn interval(what: &str, ms: u32) -> Duration {
    if ms > MAX_INTERVAL_MS {
        tracing::warn!("{what} of {ms} ms bounded to {MAX_INTERVAL_MS} ms");
    }
    Duration::from_millis(u64::from(ms.min(MAX_INTERVAL_MS)))
}

/// The id goes into the HELO capabilities as is: a comma or an equals sign would forge one.
fn group_id(raw: &[u8]) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if raw.len() == SYNC_GROUP_LEN && raw.iter().all(u8::is_ascii_alphanumeric) {
        return Some(raw.iter().map(|&b| char::from(b)).collect());
    }
    tracing::warn!("sync group id {raw:?} ignored");
    None
}

/// Disconnect reasons of DSCO, as squeezelite numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Dsco {
    Ok = 0,
    LocalReset = 1,
    RemoteReset = 2,
    Unreachable = 3,
    Timeout = 4,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerInfo {
    pub mac: Mac,
    pub name: String,
    pub max_rate: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamEvent {
    Connected,
    Headers(Vec<u8>),
    /// A non-empty ICY metadata block, as read between two audio blocks.
    Meta(Vec<u8>),
    Closed(Dsco),
}

#[derive(Debug, PartialEq)]
pub enum Action {
    Send(ClientMessage),
    Player(PlayerCommand),
    OpenStream {
        ip: Ipv4Addr,
        port: u16,
        request: Vec<u8>,
        start: StreamStart,
        /// A direct stream: its body waits for `cont`, which may carry the metadata interval
        /// (the one of the response headers wins).
        direct: bool,
    },
    /// The metadata interval from `cont`, for the open stream.
    Metaint(u32),
    CloseStream,
    Rename(String),
    Reconnect(Ipv4Addr),
}

/// SlimProto state of the player: turns server messages, engine events and stream events into
/// replies and commands. Holds no socket, so every transition is tested without one.
pub struct Session {
    info: PlayerInfo,
    status: Arc<EngineStatus>,
    epoch: Instant,
    server: Ipv4Addr,
    active: bool,
    last_stat: Option<Instant>,
    last_meta: Option<Vec<u8>>,
    hold: Option<Hold>,
    /// `cont` came before the decoder was ready: readiness starts the playback.
    start_when_ready: bool,
    /// Given back in the next HELO, so that LMS puts the player back in its group.
    sync_group: Option<String>,
    gain: KnobGain,
}

/// A direct stream does not start before `cont`, as in squeezelite: LMS sends it once it has
/// read the RESP, so a `cont` before that answers an earlier stream. One that comes after
/// the next stream's RESP is not told apart; LMS sends `cont` right after the RESP it answers.
#[derive(Clone, Copy, Debug)]
struct Hold {
    autostart: bool,
    resp_sent: bool,
    ready: bool,
}

impl Session {
    pub fn new(info: PlayerInfo, status: Arc<EngineStatus>, epoch: Instant) -> Self {
        Self {
            info,
            status,
            epoch,
            server: Ipv4Addr::UNSPECIFIED,
            active: false,
            last_stat: None,
            last_meta: None,
            hold: None,
            start_when_ready: false,
            sync_group: None,
            gain: KnobGain::default(),
        }
    }

    /// The knob hears its gains through `gain`, and the ones of LMS go through it too.
    pub fn with_gain(mut self, gain: KnobGain) -> Self {
        self.gain = gain;
        self
    }

    pub fn gain(&self) -> &KnobGain {
        &self.gain
    }

    pub fn name(&self) -> &str {
        &self.info.name
    }

    /// A name chosen on the player. LMS asks for the name at each connection, so it is not
    /// told here.
    pub fn rename(&mut self, name: String) -> Vec<Action> {
        self.info.name.clone_from(&name);
        vec![Action::Rename(name)]
    }

    /// The HELO that opens a connection to `server`.
    pub fn connected(&mut self, server: Ipv4Addr, reconnect: bool) -> ClientMessage {
        self.server = server;
        // A new connection may be a restarted LMS, which has forgotten the title.
        self.last_meta.take();
        ClientMessage::Helo(Helo {
            device_id: DEVICE_SQUEEZEPLAY,
            revision: 0,
            mac: self.info.mac,
            reconnect,
            bytes_received: self.status.bytes_received.load(Relaxed),
            // AccuratePlayPoints: LMS then trusts each STAT's jiffies and elapsed as the audio
            // heard at that instant (docs/software/lms.md#group-sync).
            capabilities: format!(
                "Model=squeezelite,ModelName=Melosik,AccuratePlayPoints=1,MaxSampleRate={},{}{}",
                self.info.max_rate,
                FORMATS
                    .iter()
                    .map(|(_, cap)| *cap)
                    .collect::<Vec<_>>()
                    .join(","),
                self.sync_group
                    .take()
                    .map_or(String::new(), |g| format!(",SyncgroupID={g}"))
            ),
        })
    }

    /// Another server was chosen on the player: nothing the last one asked for goes on, and its
    /// sync group means nothing to the next one. Not a `Stop`: it would pass for the server
    /// stopping its alarm, and the local sound would not take over.
    pub fn leave(&mut self) -> Vec<Action> {
        self.active = false;
        self.hold = None;
        self.start_when_ready = false;
        self.last_stat = None;
        self.sync_group = None;
        self.gain.left();
        vec![Action::Player(PlayerCommand::Flush), Action::CloseStream]
    }

    fn jiffies(&self, now: Instant) -> u32 {
        let ms = now.saturating_duration_since(self.epoch).as_millis();
        u32::try_from(ms % (1 << 32)).unwrap_or(0)
    }

    /// When a timed unpause wants its first frame heard, `now` when it is late. Jiffies wrap, so
    /// the target is compared as a signed distance: one behind is late, never 49 days ahead.
    fn start_time(&self, target: u32, now: Instant) -> Instant {
        let ahead = target.wrapping_sub(self.jiffies(now)).cast_signed();
        tracing::info!(ahead_ms = ahead, "timed unpause");
        if ahead > 0 && ahead <= START_AHEAD_MS {
            now + Duration::from_millis(u64::from(ahead.unsigned_abs()))
        } else {
            now
        }
    }

    fn stat(&self, event: &[u8; 4], now: Instant, server_timestamp: u32) -> Action {
        let s = &self.status;
        let elapsed_ms = s.elapsed_now(now);
        Action::Send(ClientMessage::Stat(Stat {
            event: *event,
            stream_buffer_size: EngineStatus::get(&s.stream_size),
            stream_buffer_fullness: EngineStatus::get(&s.stream_fill),
            bytes_received: s.bytes_received.load(Relaxed),
            jiffies: self.jiffies(now),
            output_buffer_size: EngineStatus::get(&s.output_size),
            output_buffer_fullness: EngineStatus::get(&s.output_fill),
            elapsed_seconds: elapsed_ms / 1000,
            elapsed_ms,
            server_timestamp,
            ..Stat::default()
        }))
    }

    pub fn on_server(&mut self, msg: ServerMessage, now: Instant) -> Vec<Action> {
        match msg {
            ServerMessage::Strm(s) => self.on_strm(s, now),
            ServerMessage::Audg(a) => self
                .gain
                .received(&a)
                .map(|gain| Action::Player(PlayerCommand::Volume(gain)))
                .into_iter()
                .collect(),
            ServerMessage::Setd { id: 0, data } if data.is_empty() => {
                vec![Action::Send(self.name_reply())]
            }
            ServerMessage::Setd { id: 0, data } => {
                let end = data.iter().position(|b| *b == 0).unwrap_or(data.len());
                self.info.name = String::from_utf8_lossy(&data[..end]).into_owned();
                vec![
                    Action::Rename(self.info.name.clone()),
                    Action::Send(self.name_reply()),
                ]
            }
            ServerMessage::Serv { ip, sync_group } => {
                self.sync_group = group_id(&sync_group);
                vec![Action::Reconnect(ip)]
            }
            ServerMessage::Cont { metaint, .. } => self.on_cont(metaint, now),
            _ => Vec::new(),
        }
    }

    fn on_cont(&mut self, metaint: u32, now: Instant) -> Vec<Action> {
        let Some(hold) = self.hold.filter(|h| h.resp_sent) else {
            return Vec::new();
        };
        self.hold = None;
        let mut out = vec![Action::Metaint(metaint)];
        match (hold.ready, hold.autostart) {
            (true, true) => out.push(Action::Player(PlayerCommand::Unpause { at: None })),
            (true, false) => out.push(self.stat(b"STMl", now, 0)),
            (false, autostart) => self.start_when_ready = autostart,
        }
        out
    }

    fn name_reply(&self) -> ClientMessage {
        let mut data = self.info.name.as_bytes().to_vec();
        data.push(0);
        ClientMessage::Setd { id: 0, data }
    }

    fn on_strm(&mut self, s: Strm, now: Instant) -> Vec<Action> {
        match s.command {
            StrmCommand::Status => vec![self.stat(b"STMt", now, s.replay_gain)],
            StrmCommand::Start => {
                let mut out = vec![self.stat(b"STMf", now, 0)];
                let Some(format) = stream_format(&s) else {
                    tracing::warn!("unsupported stream format {:?}", char::from(s.format));
                    out.push(self.stat(b"STMn", now, 0));
                    return out;
                };
                let ip = if s.server_ip.is_unspecified() {
                    self.server
                } else {
                    s.server_ip
                };
                self.active = true;
                self.last_meta = None;
                // 2 and 3 are 0 and 1 for a direct stream.
                let autostart = s.autostart.wrapping_sub(b'0') & 1 == 1;
                let direct = s.autostart >= b'2';
                self.hold = direct.then_some(Hold {
                    autostart,
                    resp_sent: false,
                    ready: false,
                });
                self.start_when_ready = false;
                let transition = transition(s.transition_type);
                if transition != Transition::None {
                    tracing::info!(?transition, secs = s.transition_period, "stream transition");
                }
                out.push(Action::OpenStream {
                    ip,
                    port: s.server_port,
                    request: s.header,
                    start: StreamStart {
                        format,
                        autostart: autostart && !direct,
                        threshold: usize::from(s.threshold_kb) * 1024,
                        replay_gain: s.replay_gain,
                        transition,
                        transition_secs: s.transition_period,
                    },
                    direct,
                });
                out.push(self.stat(b"STMc", now, 0));
                out
            }
            StrmCommand::Stop | StrmCommand::Flush => {
                self.active = false;
                self.hold = None;
                self.start_when_ready = false;
                let cmd = if s.command == StrmCommand::Stop {
                    PlayerCommand::Stop
                } else {
                    PlayerCommand::Flush
                };
                vec![
                    Action::Player(cmd),
                    Action::CloseStream,
                    self.stat(b"STMf", now, 0),
                ]
            }
            // LMS times these to resync the members of a sync group; a timed pause is
            // silence, not a pause, and LMS awaits no STMp for it.
            StrmCommand::Pause if s.replay_gain != 0 => vec![Action::Player(
                PlayerCommand::PauseFor(interval("timed pause", s.replay_gain)),
            )],
            StrmCommand::Pause => vec![
                Action::Player(PlayerCommand::Pause),
                self.stat(b"STMp", now, 0),
            ],
            StrmCommand::Unpause => {
                let at = (s.replay_gain != 0).then(|| self.start_time(s.replay_gain, now));
                vec![
                    Action::Player(PlayerCommand::Unpause { at }),
                    self.stat(b"STMr", now, 0),
                ]
            }
            StrmCommand::Skip => vec![Action::Player(PlayerCommand::Skip(interval(
                "skip",
                s.replay_gain,
            )))],
            _ => Vec::new(),
        }
    }

    pub fn on_player(&mut self, ev: &PlayerEvent, now: Instant) -> Vec<Action> {
        if *ev == PlayerEvent::DecoderReady {
            if let Some(hold) = self.hold.as_mut() {
                hold.ready = true;
                return Vec::new();
            }
            if std::mem::take(&mut self.start_when_ready) {
                return vec![Action::Player(PlayerCommand::Unpause { at: None })];
            }
        }
        let code = match ev {
            PlayerEvent::DecoderReady => b"STMl",
            PlayerEvent::TrackStarted => b"STMs",
            PlayerEvent::DecodeComplete => b"STMd",
            PlayerEvent::DecodeError(_) => b"STMn",
            PlayerEvent::StreamStarved => b"STMo",
            PlayerEvent::PlaybackEnded => {
                self.active = false;
                b"STMu"
            }
            // The track is dropped: STMn makes LMS move on.
            PlayerEvent::OutputRefused(e) => {
                tracing::error!("audio output: {e}");
                b"STMn"
            }
            // STMn for a missing device would make LMS try the next track, and run through the
            // whole queue. Squeezelite does not report xruns either.
            PlayerEvent::OutputLost(_)
            | PlayerEvent::OutputBack
            | PlayerEvent::OutputUnderrun
            | PlayerEvent::LocalSoundEnded => return Vec::new(),
        };
        vec![self.stat(code, now, 0)]
    }

    pub fn on_stream(&mut self, ev: StreamEvent, now: Instant) -> Vec<Action> {
        match ev {
            StreamEvent::Connected => vec![self.stat(b"STMe", now, 0)],
            StreamEvent::Headers(h) => {
                if let Some(hold) = self.hold.as_mut() {
                    hold.resp_sent = true;
                }
                vec![Action::Send(ClientMessage::Resp(h))]
            }
            // Radios repeat the current title in every block; squeezelite forwards each one,
            // this player only a change.
            StreamEvent::Meta(m) if self.last_meta.as_ref() == Some(&m) => Vec::new(),
            StreamEvent::Meta(m) => {
                self.last_meta = Some(m.clone());
                vec![Action::Send(ClientMessage::Meta(m))]
            }
            StreamEvent::Closed(r) => vec![Action::Send(ClientMessage::Dsco(r as u8))],
        }
    }

    /// The periodic STMt LMS uses to follow the play position.
    /// A lost player event also triggers one at once, so that LMS sees the current state.
    pub fn on_tick(&mut self, now: Instant) -> Vec<Action> {
        let owed = self.gain.owed().map(PlayerCommand::Volume);
        let mut actions: Vec<Action> = owed.map(Action::Player).into_iter().collect();
        let lost = self.status.events_lost.swap(false, Relaxed);
        let due = self
            .last_stat
            .is_none_or(|t| now.saturating_duration_since(t) >= STAT_EVERY);
        if lost || (self.active && due) {
            self.last_stat = Some(now);
            actions.push(self.stat(b"STMt", now, 0));
        }
        actions
    }
}

// Codes as squeezelite pcm.c reads them.
const PCM_RATES: [u32; 15] = [
    11_025, 22_050, 32_000, 44_100, 48_000, 8_000, 12_000, 16_000, 24_000, 96_000, 88_200, 176_400,
    192_000, 352_800, 384_000,
];

/// `strm` letter and HELO capability of each format the decoder is built with. LMS only
/// streams a format, or transcodes to it, when the capability is listed.
///
/// Order matters: for an AAC file in MP4, which matches no capability by name, LMS takes the
/// first listed format it has a rule for, so `aac` must come before `flc` or the file is
/// transcoded to FLAC.
pub(crate) const FORMATS: &[(u8, &str)] = &[
    (b'l', "alc"),
    (b'a', "aac"),
    (b'o', "ogg"),
    #[cfg(feature = "opus")]
    (b'u', "ops"),
    (b'f', "flc"),
    (b'm', "mp3"),
    (b'p', "pcm"),
];

// '5', an immediate crossfade, is not implemented by squeezelite either.
fn transition(code: u8) -> Transition {
    match code {
        b'0' => Transition::None,
        b'1' => Transition::Crossfade,
        b'2' => Transition::FadeIn,
        b'3' => Transition::FadeOut,
        b'4' => Transition::FadeInOut,
        other => {
            tracing::info!("transition type {:?} ignored", char::from(other));
            Transition::None
        }
    }
}

pub(crate) fn stream_format(s: &Strm) -> Option<StreamFormat> {
    let code = |c: u8| (c != b'?').then(|| c.wrapping_sub(b'0'));
    match s.format {
        b'f' => Some(StreamFormat::Flac),
        b'm' => Some(StreamFormat::Mp3),
        b'a' => Some(StreamFormat::Aac),
        b'l' => Some(StreamFormat::Alac),
        b'o' => Some(StreamFormat::Vorbis),
        #[cfg(feature = "opus")]
        b'u' => Some(StreamFormat::Opus),
        b'p' => Some(StreamFormat::Pcm(PcmParams {
            bits: code(s.pcm_sample_size).and_then(|c| c.checked_add(1)?.checked_mul(8)),
            rate: code(s.pcm_sample_rate).and_then(|c| PCM_RATES.get(usize::from(c)).copied()),
            channels: code(s.pcm_channels),
            big_endian: s.pcm_endianness == b'0',
        })),
        _ => None,
    }
}
