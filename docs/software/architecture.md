# Software architecture

This document is the software contract, set by SQ-1. The requirements come from D-14 to D-18
in [../DECISIONS.md](../DECISIONS.md). The config file and the command-line options are in
[config.md](config.md); the tests and the CI are in [tests.md](tests.md).

The human confirmed four of these choices on 2026-12-15: the alarm (D-22), the equalizer
(D-23), the coverage threshold (D-24) and the squeezelite options that are kept (D-25).

## Requirements (decided)

- **Rust** for the whole app (D-14).
- **Portable**: the app runs on any Linux, on a board or a desktop, with no Rockchip-specific
  code. Everything specific to a board comes from the config file or the command-line
  options: buttons, input devices, backlight, sensors, RTC and audio output (D-15).
- **Adaptable**: the UI adapts to the size and shape of the screen. 720×720 comes first,
  then 16:9 and 16:10 screens and the 1280×400 strip of enclosure B (D-16).
- **Replaces squeezelite and Jive**: one app is both the LMS player and the controller with a
  screen, like SqueezePlay on the Squeezebox Radio (D-17).
- **Tested in CI**: all code, with coverage that is measured and blocking (D-18).

## Hardware constraints

- RV1106G3: a single Cortex-A7 core at 1.2 GHz runs the UI, audio decoding, equalization and
  the network. 256 MB of built-in DDR3. No GPU, so the CPU renders the UI.
- RK3506B (target): three A7 cores and 512 MB. The same code, recompiled, must run on it.
- Audio comes before the UI: a sound dropout is worse than a lost frame.
- Fast boot: the clock shows within a few seconds (2 to 5 s estimated, not measured).
- The rootfs is read-only. State that changes lives on the data partition `/data`.
- The alarm sounds even if the server or the network does not answer, and during a power
  cut, on the 3S battery.

## Decisions of SQ-1

| # | Subject | Choice | Reason |
|---|---|---|---|
| 1 | Crates and layout of `src/` | Cargo workspace `src/app/`, crates `melosik-*` in `src/app/crates/`, tools in `src/app/tools/`, board files in `src/system/` ([crates](#crates)) | Logic without input/output is testable without a board; the adapters stay thin. |
| 2 | Local alarm | **Option A**, everything in the app, with a supervisor, an internal watchdog and catch-up at start (D-22) | The player is built in, so option B would need a second audio output or a shared one. A restart within seconds plus catch-up covers the crash case. |
| 3 | Equalization | **In the player**: biquad filters and a limiter on the audio thread (D-23) | No ALSA loopback and no second process on a single core; the same config on every machine. |
| 4 | Runtime, threads, audio priority | tokio current-thread runtime on one network thread; separate UI, audio and cover art threads; audio priority optional `SCHED_FIFO` ([threads](#threads)) | One network thread is enough for a single player and keeps the memory low; audio never waits on the network. |
| 5 | Config | One TOML file, the CLI overrides it, squeezelite short options kept where they mean the same thing (D-25, [config.md](config.md)) | One format for the board and the desktop; squeezelite users keep their command lines. |
| 6 | UI scale, layout, fonts | Scale from the screen density, layout from the aspect ratio, glyphs rasterized at run time ([Adaptable UI](#adaptable-ui-d-16)) | A touch target keeps the same physical size; one layout per shape; a scale computed at run time needs glyphs at any size. |
| 7 | Coverage and tools | 90 % of lines over the workspace, blocking (D-24); cargo-llvm-cov, cargo-mutants, cargo-deny ([tests.md](tests.md)) | The logic is written to be tested; the exclusions are few and listed in `src/app/coverage-exclude.txt`. |
| 8 | Libraries | symphonia, alsa, hyper, own Cometd client, evdev, gpiocdev ([comparison](#library-comparison)) | Licenses compatible with D-21, maintained, armv7 supported, pure Rust where possible. |

## One app, two roles

| Role | Replaces | Contents |
|---|---|---|
| Player | squeezelite | SlimProto to LMS (TCP 3483), HTTP stream, decoding, buffers, ALSA output, volume, equalizer, group sync, gapless |
| Controller | Jive / SqueezePlay | Cometd and JSON-RPC (HTTP 9000), SlimBrowse menus, cover art, Slint UI, physical controls, local alarms |

Headless mode (`--headless`, or a config file without `[display]`) runs the player alone:
the app then replaces squeezelite on a desktop or a server. The UI thread and the cover art
thread do not start.

Processes of the board image: the app, its supervisor and `rauc`. Neither squeezelite nor
CamillaDSP nor an alarm daemon.

## Crates

A Cargo workspace in `src/app/`. The logic crates do no input/output. Network, audio and
hardware sit at the edges, behind traits, so the logic is tested without a board.

| Crate | Kind | Role |
|---|---|---|
| `melosik-core` | logic | shared types: messages between threads, models shown by the UI, player identity, `Clock`; one module per domain (`identity`, `clock`, `player`, `lms`, `hal`, `amp_status`, `alarm`, `network`, `ui`) |
| `melosik-slimproto` | logic | SlimProto messages: binary encoding and decoding, without input/output |
| `melosik-hal` | logic | hardware traits, debouncing and encoder decoding, fakes (`fake` feature) |
| `melosik-player` | logic | audio engine (stream buffer, decoding, equalizer, volume, sources) and the SlimProto player session |
| `melosik-lms` | logic | JSON-RPC requests, Cometd session, SlimBrowse menus, discovery packets, cover art URLs |
| `melosik-alarm` | logic | local alarms, snooze, catch-up, fallback sound decision |
| `melosik-scanout` | logic | frame kept in ordinary memory and the rectangles each screen buffer misses ([ui.md](ui.md#display-path)); times of the frames shown |
| `melosik-ui` | UI | Slint components, theme, layouts, models bound to the UI, scale and layout choice |
| `melosik-config` | edge | config file, command-line options, validation, atomic writing of the state files |
| `melosik-linux` | adapter | Linux implementations of the `melosik-hal` traits: sysfs, IIO, hwmon, RTC, evdev, GPIO, ALSA, file output, serial port of the amp bridge; link state of the wired interface |
| `melosik-net` | adapter | sockets: SlimProto TCP, HTTP stream, JSON-RPC and Cometd over HTTP, UDP discovery, cover art downloads, control socket of `wpa_supplicant` |
| `melosik` | binary | wiring, threads, logging, signals, watchdog, headless mode |
| `melosik-testkit` | tests only | fake clock, LMS container control, reference squeezelite, PCM comparison |

Tools, outside the coverage: `melosik-bench` in `src/app/tools/bench/` (SQ-3) and
`melosik-capture` in `src/app/tools/capture/` (SQ-7).

### Allowed dependencies

```text
melosik-core        → (none of the workspace)
melosik-slimproto   → core
melosik-hal         → core
melosik-lms         → core
melosik-alarm       → core
melosik-player      → core, slimproto, hal
melosik-ui          → core
melosik-config      → core
melosik-scanout     → (none of the workspace)
melosik-linux       → core, hal
melosik-net         → core, slimproto, lms, player
melosik (binary)    → all of the above
melosik-testkit     → core, hal (fake), slimproto        (dev-dependency only)
tools               → ui, player, core, hal (fake)
```

Rules, checked in review and by the `rust_deps` step of `bin/test` (`bin/lib/check_deps.py`,
which reads `cargo metadata`; the graph above is its data table):

- `melosik-scanout` is called by our copy of Slint's `linuxkms` backend, outside the workspace
  (`src/app/vendor/`); the binary reads from it the frames that the copy counted.
- The graph has no cycle. A logic crate never depends on an adapter (`melosik-linux`,
  `melosik-net`) nor on the binary.
- tokio appears only in `melosik-net`, `melosik-linux` (async sources) and the binary; a logic
  crate may have it as a dev-dependency. Logic crates expose `futures-core` streams or plain
  functions, not tokio types.
- Slint appears only in `melosik-ui`, the binary and the tools (bench and capture).
- Nothing names a device path, a GPIO number, a sound card or a SoC. Those values come from
  `melosik-config` and are passed to the adapters by the binary (D-15).

### Public API

Signatures are the contract; the variants marked `…` are filled by the task that owns them
(SQ-6, SQ-7, SQ-8, SQ-20, SQ-22). Errors use `thiserror` in libraries and are logged by the
binary.

**`melosik-core`**

```rust
pub struct Mac(pub [u8; 6]);                    // Display: "ab:cd:ef:12:34:56"
pub struct PlayerIdentity { pub mac: Mac, pub name: String }

pub trait Clock: Send + Sync {
    fn now(&self) -> std::time::SystemTime;
    fn monotonic(&self) -> std::time::Instant;
}

pub enum PlayerCommand {          // io thread → audio thread
    Pause, Unpause { at: Option<Instant> }, Stop, Discard, Flush,
    Skip(Duration), Volume(Gain), SetEq(EqSettings),
    PlayLocal(LocalSound), StopLocal, …
}
pub enum PlayerEvent {            // audio thread → io thread
    DecoderReady, TrackStarted, DecodeComplete, DecodeError(String), PlaybackEnded,
    OutputUnderrun, StreamStarved, LocalSoundEnded,
    OutputRefused(String), OutputLost(String), OutputBack,
}
pub enum UiCommand {              // UI thread → io thread
    Lms(LmsRequest), Setting(SettingChange), Network(NetworkCommand),
    Snooze, StopAlarm, Touched, Standby(bool), Backlight(u8), …
}
pub enum UiUpdate {               // io thread → UI thread
    Connection(ConnectionState), NowPlaying(NowPlaying), Menu(MenuPage), Queue(QueuePage),
    Alarms(Vec<LmsAlarm>), Settings(SettingsView), Battery(Option<BatteryView>),
    Ambient(AmbientView), AlarmRinging(bool), Networks(NetworkView), …
}
pub enum HalEvent {               // adapters → io thread
    Button { id: ButtonId, pressed: bool }, Knob { delta: i32 },
    Light { lux: f32 }, Battery(BatteryReading), …
}
pub trait CommandSink: Send { fn send(&self, cmd: UiCommand) -> Result<(), Busy>; }
```

The models (`NowPlaying`, `MenuPage`, `QueuePage`…) carry no size and no pixel: only text,
numbers and image handles.

```rust
pub struct BatteryView { pub state: BatteryState, pub percent: Option<u8>, pub low: bool }
pub enum BatteryState { Mains, Charging, OnBattery, Unknown, NotResponding }
```

`BatteryView` says what is true of the battery, never what to show ([Battery](#battery)). The
UI gets one only on a device with `[battery]`, and never `None` there.

**`melosik-slimproto`**

```rust
pub enum ServerMessage {
    Strm(Strm), Audg(Audg), Aude { spdif: bool, dac: bool }, Setd { id: u8, data: Vec<u8> },
    Serv { ip: Ipv4Addr, sync_group: Vec<u8> }, Cont { metaint: u32, loop_count: u8 },
    Vers(String), Unknown { opcode: [u8; 4], … },
}
pub enum ClientMessage {
    Helo(Helo), Stat(Stat), Resp(Vec<u8>), Meta(Vec<u8>), Setd { id: u8, data: Vec<u8> }, Dsco(u8),
}
pub fn encode(msg: &ClientMessage, out: &mut Vec<u8>);
pub struct Decoder;                              // reassembles frames from a byte stream
impl Decoder {
    pub fn push(&mut self, bytes: &[u8]);
    pub fn next_message(&mut self) -> Result<Option<ServerMessage>, ProtocolError>;
}
```

**`melosik-hal`**

```rust
pub type EventStream = Pin<Box<dyn Stream<Item = io::Result<HalEvent>> + Send>>;
pub trait InputSource: Send { fn events(self: Box<Self>) -> EventStream; }
pub trait Backlight: Send { fn max(&self) -> u32; fn set(&mut self, level: u32) -> io::Result<()>; }
pub trait LightSensor: Send { fn read_lux(&mut self) -> io::Result<f32>; }
pub trait Gauge: Send { fn read(&mut self) -> io::Result<BatteryReading>; }
pub trait Rtc: Send {
    fn read_time(&mut self) -> io::Result<SystemTime>;
    fn set_wake(&mut self, at: SystemTime) -> io::Result<()>;
    fn clear_wake(&mut self) -> io::Result<()>;
}
pub trait AudioOutput: Send {
    fn open(&mut self, wanted: OutputFormat) -> Result<OutputFormat, AudioError>; // negotiated
    fn write(&mut self, frames: &[i32]) -> Result<usize, AudioError>; // interleaved, blocks for room;
                                      // writes every frame or fails: a short count is an error
    fn take_xruns(&mut self) -> u32;  // xruns recovered since the last call
    fn delay_frames(&mut self) -> Result<u64, AudioError>;
    fn set_hw_volume(&mut self, gain: Gain) -> Result<bool, AudioError>;
                                      // false: no mixer, or one that failed before
    fn retry_hw_volume(&mut self);    // the next set tries a mixer that failed again
    fn close(&mut self);
}
pub type ChunkStream = Pin<Box<dyn Stream<Item = io::Result<Vec<u8>>> + Send>>;
pub trait StatusPort: Send { fn chunks(self: Box<Self>) -> ChunkStream; } // only listened to
pub struct Debouncer;           // pure: (level, Instant) → Option<pressed>
pub struct QuadratureDecoder;   // pure: (a, b) → steps, steps_per_notch → detents
#[cfg(feature = "fake")] pub mod fake; // FakeInput, FakeGauge, MemoryOutput, …
```

**`melosik-player`**

```rust
pub fn stream_ring(bytes: usize) -> (StreamProducer, StreamConsumer); // SPSC byte ring
pub struct EngineStatus;        // atomics: elapsed, buffer fills, bytes received, underruns
                                // (xruns), starvations, events_lost, events_dropped, beats
pub struct EngineConfig {       // output_buffer_bytes, ramp_ms, chunk_frames,
    …                           // restart_ms: queued audio before a restart after starvation,
}                               // reopen_ms: first retry delay of a failed output, doubled up to 16×
pub enum EngineCommand {        // each stream brings its own ring, so a new track can be
    Player(PlayerCommand),      // decoded while the previous one is still playing
    Stream(StreamStart, StreamConsumer),
}
pub struct Engine<O: AudioOutput> { … }
impl<O: AudioOutput> Engine<O> {
    pub fn new(output: O, cfg: EngineConfig, status: Arc<EngineStatus>,
               events: SyncSender<PlayerEvent>) -> Self;
    pub fn run(self, commands: &Receiver<EngineCommand>); // the audio thread's loop
    pub fn handle(&mut self, cmd: EngineCommand);
    pub fn step(&mut self) -> Step;   // Step::Wrote(frames) | Step::Idle(Duration)
}
pub struct Session { … }          // SlimProto player session, without input/output
impl Session {
    pub fn new(info: PlayerInfo, status: Arc<EngineStatus>, epoch: Instant) -> Self;
    pub fn connected(&mut self, server: Ipv4Addr, reconnect: bool) -> ClientMessage; // HELO
    pub fn on_server(&mut self, msg: ServerMessage, now: Instant) -> Vec<Action>;
    pub fn on_player(&mut self, ev: &PlayerEvent, now: Instant) -> Vec<Action>;
    pub fn on_stream(&mut self, ev: StreamEvent, now: Instant) -> Vec<Action>;
    pub fn on_tick(&mut self, now: Instant) -> Vec<Action>;
}
pub enum Action {
    Send(ClientMessage), Player(PlayerCommand),
    OpenStream { ip, port, request, start }, CloseStream, Rename(String), Reconnect(Ipv4Addr),
}
```

**`melosik-lms`**

```rust
pub trait Transport {            // implemented by melosik-net, faked in tests
    fn post(&self, path: &str, body: Vec<u8>)
        -> impl Future<Output = Result<Vec<u8>, TransportError>>;
    fn get(&self, path: &str) -> impl Future<Output = Result<Vec<u8>, TransportError>>;
}
// The futures are not `Send` on purpose: everything runs on the single-threaded io runtime.
pub const CONNECT_HOLD: Duration;   // 60 s: how long LMS holds a Cometd `connect`
pub struct Client<T: Transport> { … }   // JSON-RPC; every player command carries `player`
impl<T: Transport> Client<T> {
    pub fn new(transport: T, player: Mac) -> Self;
    pub async fn perform(&self, action: &LmsAction) -> Result<Reply, RpcError>;
    pub async fn now_playing(&self) -> Result<NowPlaying, RpcError>;
    pub async fn version(&self) -> Result<String, RpcError>;
}
pub struct CometdSession { … }          // handshake, connect, subscribe; no input/output
impl CometdSession {
    pub fn new(player: Mac) -> Self;
    pub fn handshake(&mut self) -> Vec<u8>;
    pub fn on_response(&mut self, body: &[u8]) -> Result<Vec<CometdEvent>, CometdError>;
    pub fn next_request(&mut self) -> Option<Vec<u8>>;
}
pub fn menu_from_slimbrowse(json: &serde_json::Value) -> Result<MenuPage, ModelError>;
pub mod discovery { pub fn request() -> Vec<u8>; pub fn parse(packet: &[u8]) -> Option<ServerInfo>; }
pub fn cover_url(cover: &CoverRef, size: u32) -> String; // LMS resizes before sending
pub fn cover_cache_key(cover: &CoverRef, size: u32) -> String;
pub struct Backoff { … }   // new(base, cap); failure() -> next delay; success() restarts from zero
pub struct Latest { … }    // begin() -> Ticket; a reply whose ticket is no longer current is dropped
```

**`melosik-alarm`**

```rust
pub struct Scheduler { … }
impl Scheduler {
    pub fn new(saved: Saved, cfg: AlarmConfig, tz: jiff::tz::TimeZone) -> Self;
    pub fn on_input(&mut self, input: AlarmInput, now: SystemTime) -> Vec<AlarmAction>;
    pub fn next_deadline(&self, now: SystemTime) -> Option<SystemTime>;
    pub fn saved(&self) -> Saved;  // the alarm file: alarms and last occurrence that rang
}
pub enum AlarmInput  { Tick, Boot, Player { playing: bool }, Server { connected: bool },
                       Synced(Vec<LocalAlarm>), Snooze, Stop, RtcFailed,
                       Turn(i32), Turned(u8),
                       Zone(jiff::tz::TimeZone), ClockSet { by_hand: bool } }
pub enum AlarmAction { PlayLocal { volume: u8 }, StopLocal, Ringing(bool),
                       LocalVolume { volume: u8 }, ServerVolume { volume: u8 },
                       SetRtcWake(SystemTime), ClearRtcWake, Persist }
```

The rules are in [alarm.md](alarm.md). The time zone crate is `jiff`; the zone is the
one of the process ([Time settings and time zone](#time-settings-and-time-zone)). In the
binary, `alarm::spawn` feeds the scheduler every second from the system clock, the engine's
`stream_playing` flag and the server address published by SlimProto
(`PlayerLink.connected: watch::Sender<Option<Ipv4Addr>>`), reads the server alarms over
JSON-RPC, and owns the RTC. The local sound is a `LocalSound { rate, channels, samples, gain,
ramp }` decoded once by `melosik_player::decode_sound` on the blocking pool and looped by the
engine.

**`melosik-ui`**

```rust
pub struct ScreenInfo { pub width_px: u32, pub height_px: u32, pub diagonal_mm: Option<f32> }
pub fn scale_for(screen: ScreenInfo, forced: Option<f32>) -> f32;
pub enum Layout { Square, Wide, Strip, CenteredSquare }
pub fn layout_for(width_px: u32, height_px: u32) -> Layout;
pub struct Ui { … }
impl Ui {
    pub fn new(opts: UiOptions, commands: Box<dyn CommandSink>) -> Result<Self, UiError>;
    pub fn handle(&self) -> UiHandle;             // Clone + Send
    pub fn run(self) -> Result<(), UiError>;      // Slint event loop, main thread
}
impl UiHandle { pub fn apply(&self, update: UiUpdate); } // posts into the Slint loop
pub fn render_capture(size: (u32, u32), state: &UiState) -> Result<Rgba8Image, UiError>;
```

**`melosik-config`**

```rust
pub fn load(args: impl IntoIterator<Item = OsString>, env: &Env) -> Result<Config, ConfigError>;
pub struct Config { pub player: Player, pub server: Server, pub audio: Audio,
                    pub alarm: Alarm, pub eq: Option<Eq>, pub display: Option<Display>,
                    pub backlight: Option<Backlight>, pub light_sensor: Option<LightSensor>,
                    pub battery: Option<Battery>, pub rtc: Option<Rtc>,
                    pub inputs: Inputs, pub paths: Paths, pub log: Log, pub system: System }
pub struct ConfigError { pub file: Option<PathBuf>, pub line: Option<u32>, pub col: Option<u32>,
                         pub key: String, pub problem: String }
pub mod store {               // state files: settings, alarms, identity
    pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T; // corrupt file kept as .bad
    pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()>; // atomic
}
```

**`melosik-linux`**: `SysfsBacklight`, `IioLight`, `HwmonGauge` (found by hwmon name),
`RtcDevice`, `EvdevInput`, `GpioInput`, `KeyboardInput` (desktop, through the UI),
`AlsaOutput`, `FileOutput` (WAV or raw), `WiredInterface`, `list_alsa_outputs()`. Each constructor takes plain
values (path, line, code) and returns `io::Result<Self>`.

**`melosik-net`**: `HyperTransport` (implements `Transport`), `run_slimproto(…)`,
`run_stream(…)`, `run_cometd(…)`, `discover(…)`, `fetch_cover(…)`, `wifi::run(…)`
([Network service](#network-service)). They are async functions run on the io thread; they only move bytes between sockets and the sessions of the logic
crates.

```rust
// Runs until `link.events` closes: reconnects with `cfg.backoff`, leaves a server silent for
// `cfg.silence`, searches the network when `cfg.host` is `None`. `session` shares `link.status`.
pub async fn run_slimproto(cfg: SlimprotoConfig, session: Session, link: PlayerLink);
pub struct SlimprotoConfig { pub host: Option<String>, pub port: u16,
                             pub discovery: SocketAddr, pub discovery_wait: Duration,
                             pub connect_timeout: Duration, pub silence: Duration,
                             pub write_timeout: Duration, pub stream_ring_bytes: usize,
                             pub backoff: Backoff }
impl SlimprotoConfig { pub fn new(host: Option<String>, port: u16, stream_ring_bytes: usize) -> Self; }
pub struct PlayerLink { pub engine: SyncSender<EngineCommand>,
                        pub events: mpsc::Receiver<PlayerEvent>,
                        pub status: Arc<EngineStatus>,
                        pub name: watch::Sender<String> }   // name set from LMS
// One track into the ring; ends with `StreamEvent::Closed`. Dropping it closes the socket.
// Reads stop while the ring is full; headers over `MAX_HEADER` end it with a local reset.
pub async fn run_stream(req: StreamRequest, ring: StreamProducer, status: Arc<EngineStatus>,
                        events: mpsc::Sender<StreamEvent>);
pub struct StreamRequest { pub addr: SocketAddr, pub request: Vec<u8> } // request from strm
pub const MAX_HEADER: usize = 4096;
impl HyperTransport { pub fn new(host: &str, port: u16, timeout: Duration) -> Self; }
// The transport used by `run_cometd` needs a `timeout` above `melosik_lms::CONNECT_HOLD`,
// or every held `connect` ends as a timeout.
pub async fn run_cometd<T: Transport>(transport: T, player: Mac, backoff: Backoff,
                                      state: watch::Sender<LmsState>);
pub async fn discover(target: SocketAddr, wait: Duration) -> io::Result<Option<ServerInfo>>;
pub async fn fetch_cover<T: Transport>(transport: &T, cache_dir: &Path, cover: &CoverRef,
                                       size: u32) -> Result<Vec<u8>, CoverError>;
```

**`melosik-testkit`** (dev-dependency only; std only, no tokio):

```rust
pub struct FakeClock { … }               // implements Clock; advanced by the test
pub struct LmsBench { … }                // LMS of the bench, started by bin/lib on the host
impl LmsBench {
    pub fn from_env() -> Result<Self, BenchError>;   // fails, never skips, if LMS is absent
    pub fn host(&self) -> &str;
    pub fn http_port(&self) -> u16;
    pub fn restart_lms(&self, timeout: Duration) -> Result<(), BenchError>;
}
pub struct ReferencePlayer { … }         // squeezelite of the bench, MAC chosen by the test
impl ReferencePlayer {
    pub fn start(bench: &LmsBench, mac: Mac, timeout: Duration) -> Result<Self, BenchError>;
    pub fn mac(&self) -> Mac;
}                                        // stopped on drop
pub enum BenchError {
    MissingEnv(&'static str),            // MELOSIK_BENCH_LMS (host:port) or MELOSIK_BENCH_CTL
    BadEnv { var: &'static str, value: String, reason: &'static str },
    Unreachable { addr: String, source: io::Error },
    Io { op: &'static str, path: PathBuf, source: io::Error },
    Request { request: String, reason: String },   // the host refused or failed it
    Timeout { request: String, after: Duration },
}
```

The bench containers are started and stopped by `bin/lib` on the host, never from a
container: the test asks for a restart or a player through a control file of the bench
folder, and the host side answers in it ([tests.md](tests.md#lms-bench)).

## Threads

| Thread | Contents | Priority |
|---|---|---|
| main (UI) | Slint event loop: rendering, touch, keyboard on a desktop. Nothing else. | normal |
| io | tokio current-thread runtime: SlimProto, HTTP stream, the LMS controller (JSON-RPC, Cometd, cover downloads and their cache, [lms.md](lms.md#expected-behavior)), discovery, input sources, sensor polling, alarm timer, [network service](#network-service), state writes | normal |
| audio | engine: stream buffer → decoding → replay gain → equalizer (filters, limiter) → volume → `AudioOutput::write` | `SCHED_FIFO` if `audio.realtime_priority` is set (squeezelite `-p`), otherwise normal |
| art | cover art: decoding, resizing, blur once per track, in memory ([ui.md](ui.md#art-thread)). Started by main before the window opens when a screen is configured, its handle passed to the controller, fed through `ArtHandle` clones, stopped and joined by main as soon as the event loop has ended (the app goes on headless, and later requests do nothing), never by the UI or audio thread | nice 10 |
| thumbs | thumbnails for lists of covers: decoding and resizing at the side drawn, without blur, in a bounded memory cache ([ui.md](ui.md#thumbnails)). Started and stopped by main like art; its fetches run on the io thread, its preparations never overlap art's, which go first | nice 10 |
| melosik-waves | levels of the waveform of the current track: decoding of a second download of its file, and their cache on disk ([ui.md](ui.md#waveform-levels)). Started and stopped by main like art, but never waited for when the display fails; its download runs on the io thread. It sleeps while the Playback waveform setting is off, and waits while the player's stream is under half full and while an alarm rings | nice 19 |
| audio-events | blocks on the audio event channel and forwards each event to io; nothing else | normal |
| watchdog | started before every other thread: bounds the start, then wakes every second and checks the heartbeat of the others (audio, io, the alarm task, and UI when a screen is shown) | normal |

- The tokio blocking pool runs file reads and writes, sysfs reads and the server name lookups
  (`spawn_blocking`). It is shared, with one thread per configured device (`[light_sensor]`,
  `[battery]`, `[rtc]`, `audio.status_port`, and two for `[backlight]`, one of them for the save of
  its level) plus five. Each sensor, the backlight, the lookup of the server name and the one of a
  server being tried keep at most one call in flight: a lookup past its timeout is awaited again by
  the next attempt instead of being doubled. So a hung driver and hung lookups together still leave
  a thread for the save of the player name, one for the save of the settings and one for the read or
  write of the record of confirmed versions. No long-lived loop runs in it.
- The battery is followed by its own io task, whose reads run in the blocking pool: a gauge
  that hangs holds only that task ([Battery](#battery)).
- The status lines of the amp bridge are followed by their own io task too, which only writes
  to the log ([audio.md](audio.md#errors-of-the-amp-in-the-log)). Only the open of the port runs
  in the blocking pool; its bytes are awaited.
- Without a screen (`--headless`, or no `[display]`) io runs on the main thread; with one, io
  runs on a `melosik-io` thread and the main thread runs the Slint loop.
- Audio events go through a dedicated `audio-events` thread rather than a `spawn_blocking`
  loop, which would hold a pool thread forever. It costs one blocked thread with a
  small stack, and the audio thread keeps a single lock-free `try_send`.
- Failure to get `SCHED_FIFO` (no right) logs a warning and the app goes on.
- The audio thread blocks in one place only: the ALSA write, or the wait on the command
  channel between steps (500 ms when idle, 5 ms while it waits for stream bytes, for the
  heartbeat and so a command is handled within about 100 ms; 1 ms between two steps that have
  work, when the first wrote nothing or met a packet without sound, as a wait of zero does not
  block; while a failed output waits for its reopen, until the reopen time, at most 500 ms). No
  busy wait anywhere.
- One audio thread does decoding and output. Reads of the stream ring never wait, so a slow
  network can never hold the output or a command. Each step decodes a bounded batch (four
  output chunks), so decoding cannot starve the output either. A second thread would add a
  queue and a lock for no measured gain on a single core.
- A symphonia decoder that runs dry inside a packet cannot resume it. So a packet is decoded
  only once the ring holds the codec's worst-case packet (from its parameters: the MPEG
  frame at the top bitrate, the FLAC STREAMINFO maximum frame, 64 KiB when unknown) plus
  1 KiB, or the stream has ended: the lag is about one packet, a few KiB on a 32 kbit/s
  radio. symphonia reads the ring 2 KiB at a time, so that its own buffer does not hold
  seconds of a low-bitrate stream out of that count. A skipped corrupt packet waits like any
  other before the next one. Free-format MPEG above 384 kbit/s can exceed the bound.
- Until the format is recognised, every attempt parses all the bytes received so far again: a
  failed attempt waits for the ring to grow by 2 KiB or an eighth of those bytes, whichever is
  larger, or for the end of the stream.
- Starvation (`StreamStarved`, STMo) counts only once the output has played audio since
  playback started, as in squeezelite: a stream still filling before its first sound is not
  starved and does not wait for the `restart_ms` refill level.

### Channels

| From → to | Channel | When full |
|---|---|---|
| UI → io | tokio `mpsc`, one per consumer (LMS and settings: 8, alarm: 16, network: 8, clock: 16), `try_send` | the UI drops the command and logs it; no wait on the UI thread |
| io → UI | `slint::invoke_from_event_loop` | updates are coalesced on the io side: one pending update per kind |
| io → audio, bytes | SPSC byte ring (`stream_ring`, crate `rtrb`) | the stream reader stops reading the socket |
| io → audio, commands | `std::sync::mpsc::sync_channel(32)`, read with `try_recv` between periods | `try_send` fails, logged; does not happen in normal use |
| audio → io, status | atomics in `EngineStatus` (elapsed, buffer fill, underruns, starvations), read on each STAT; the fill is also read by melosik-waves | — |
| audio → io, events | `sync_channel(64)`, `try_send`; the `audio-events` thread reads it with `recv` and forwards to io over a tokio `mpsc` | `DecodeComplete` and `PlaybackEnded` are held (up to 16) and sent again on the next steps; any other event is dropped, counted in `events_dropped`, and `events_lost` makes the session send a STAT at once; the audio thread never waits |
| io → art | `ArtHandle`, a clonable handle on a one-slot mailbox (`Mutex<Slot>` + `Condvar`, `melosik::art`): `request` overwrites the slot and notifies, `clear` shows the missing state at once, `resize` is called by the UI on a scale change | a pending request is replaced, the latest track wins; a caller never waits for a preparation, only for a delivery in progress (the bridge post, done under the lock so a stale result cannot overwrite a newer clear) |
| art → UI | the UI bridge: one cover slot, sharing the wake (`invoke_from_event_loop`) of the io updates; a result whose track changed meanwhile is dropped by art | the latest cover replaces a pending one |
| io → melosik-waves | `Waveforms`, a clonable handle on one job (`Mutex<State>` + `Condvar`, `melosik::waveforms`): the current track; the bytes of its file go through a 64 KiB queue of blocks, handed over under the same lock, copied and decoded outside it, like the look at the player's stream and at the alarm | a new track replaces the job and empties the queue; when it is full the download stops reading the socket |
| settings → melosik-waves | `Store::follow_waveform` calls `Waveforms::enable` with the value that counts at once, then on the io thread at each change and before the settings file is written | off drops the analysis and its download but keeps the track, on takes it up again |
| melosik-waves → UI | the UI bridge, sharing the wake of the io updates; levels whose track changed meanwhile are dropped | the latest levels replace pending ones |
| any → watchdog | one heartbeat counter per thread (atomic) | — |

### Watchdog and "app alive"

- Each thread bumps its own counter even when idle: a `slint::Timer` on the UI thread and a
  tokio `interval` on io, both every second; the audio thread on each period or on its ≤ 1 s
  idle wait timeout. An idle Slint loop or runtime does not tick by itself, so without them
  the app would restart every night.
- The alarm task on io bumps a counter of its own at each of its one-second checks, watched
  as `alarm`: a stuck alarm task is caught even while the rest of io runs.
- The start is bounded too. The watchdog thread is the first one started, and the start must
  hand it the counters within 30 s of the process start, or within `system.watchdog_s` when
  that is longer; past it, the app logs the step it is stuck at (io runtime, hardware,
  identity, settings, audio output, player and alarm) and exits with code 70. 30 s is the window in
  which a start may still confirm its slot (below): a cold flash takes a few seconds, and a
  sound card that is not there yet fails its first probe at once and is retried later. The
  config is read and the display chosen before that thread exists: on the board, the
  supervisor bounds them ([system.md](system.md)). Its 40 s run from the launch to the ready
  file (below), so the watchdog's 30 s end first and name the step; with `system.watchdog_s`
  above 40 s the supervisor cuts first. A start slower than 30 s that ends up running is
  reported as `running` when it does, so the supervisor keeps it if that comes before its 40 s;
  it never confirms its slot. The 30 s limit covers the start up to the handover to the
  per-thread beats; after a late handover, a stall just behind it (the window opening) may be
  cut by the beat check or by the supervisor. A start that fails by itself keeps its own exit
  code.
- The watchdog checks every second that the UI, io, audio and alarm counters move. If one
  stops for more than `system.watchdog_s` (default 10 s, at least 3), it logs the thread at
  `ERROR` and exits with code 70. An io task that panics, or the io runtime that returns, also
  exits with code 70. The supervisor restarts the app, which catches up the missed alarm
  (option A).
- A real-time audio thread that spins without blocking for 500 ms of CPU gets `SIGXCPU`
  (`RLIMIT_RTTIME`), which ends the process: its counter keeps moving, so the watchdog alone
  would not see it, while it starves every other thread of the single core. Only the soft
  limit is lowered. The kernel's `SIGKILL` at the hard limit is given up: a hard limit once
  lowered cannot be raised back without `CAP_SYS_RESOURCE`, and `healthy_command` and
  `clock_command` run with the limit the app was started with.
- The audio output is probed once during the start, then on its own thread: a missing or busy
  device logs a `WARN` naming `audio.output` and is retried every second, never an exit. Until it opens, a track is
  held ([audio.md](audio.md#a-sound-output-that-goes-away)) and the volume stays in software.
- Two levels, decided in `healthy.rs`:
  - **running**: the io runtime and the local alarm task answer, and the display has beaten
    once (`ui_beats > 0`, the first-frame timer alone fires before the first render) or has
    failed and the app runs headless. Audio is not required. The milestone `running` is then
    logged and the ready file created, and the supervisor stops waiting: without a screen and
    without LMS the app is not killed in a loop, so the local alarm rings.
  - **healthy**: running, the audio output open and, when a display is configured, a working
    one. A configured display that failed and fell back to headless never confirms: a release
    that breaks the screen rolls back. No display is needed only when the config declares none.
- **A version confirmed before only has to reach running.** The two criteria of the healthy
  level judge a new release; a screen or a sound card that fails later is a fault of the board,
  and going back to another version does not repair it. The window is the same, the hold is short
  (below). A display that failed or an audio output that never opened gives a `WARN` naming them
  and does not prevent the confirmation.
  - The version is the one the Settings page shows, read from `system.version_file`. Once
    `healthy_command` has succeeded at the healthy level, the app writes it in
    `confirmed.toml` ([Persistent data](#persistent-data)), only if it is not there yet; the
    last four are kept. A confirmation at the running level writes nothing.
  - The version is all the record compares: two images built from one uncommitted tree carry
    the same one ([system.md](system.md#versions-and-anti-rollback)).
  - Every doubt asks for the healthy level and the long hold: no version file, a version that
    cannot be read, a record that is absent, damaged, too long or of a newer format. A record
    that cannot be written gives a `WARN`; the confirmation stands.
  - What remains: a new version installed while the sound card is missing or the configured
    screen does not open is not confirmed. The board falls back after three tries and does not
    install it again ([system.md](system.md#confirmation-and-fallback)).
- Stability: the criteria of the level asked for must be met within 30 s of the process start
  (an `Instant` taken first thing in `main`), then hold. A criterion that drops gives a `WARN`
  naming it and no confirmation.
  - **A new version** holds until `max(60 s, 2 x system.watchdog_s)` after that start: the UI and
    alarm counters keep advancing, and the audio output stays open. A counter is stalled when it
    has not moved for `max(5 s, system.watchdog_s)`: what the watchdog would kill for, so the hold
    never refuses a slot the watchdog accepts. The audio criterion is the sticky `audio_open`
    milestone: a later loss of the device is not seen.
  - **A version confirmed before** holds for 5 s after `running`, so that short power cuts do not
    use its boot tries ([system.md](system.md#power-cuts-during-the-start)). That is too short to
    call a counter stalled, so each of the two must have moved since `running`; the UI counter is
    not asked for without a working display. They beat every second, so both have moved by then
    on a healthy start. After a longer gap on the single core, the confirmation waits for the
    missing beat, and is refused only once the stall limit above has passed since `running`. A
    `running` reached at the end of the 30 s keeps its whole hold, however long the record takes to
    be read.
- It then runs `system.healthy_command` (on the board: `rauc status mark-good`): no shell,
  stdin closed, stdout and stderr piped and logged on failure, at most 30 s per attempt, up to
  3 attempts 10 s apart (rauc or D-Bus may not be ready at boot), then a `WARN`. Without this
  key, nothing is run, but `running` is still reported.
- The **ready file** (`--ready-file <path>`, an option and not a config key: only the
  supervisor that starts the app knows the path) tells a supervisor that the app runs. The log
  cannot: its level, filter or format may drop or change the milestone.
  - The app removes the file of a previous run at its start, creates it when it reaches
    `running`, and removes it as soon as it decides to end: the watchdog's exit, an io task that
    panics, a normal stop, `SIGTERM` or `SIGINT`. A file that is gone while the process is still
    there therefore means an exit that does not complete, for instance a thread stuck in the
    kernel.
  - It is created on a thread of its own and removed without a lock or a log line, so a slow or
    hung disk delays neither the alarm nor the watchdog. A path that cannot be written gives a
    `WARN` naming the option and the path, and the app goes on.
  - A process killed from outside (`SIGKILL`, `SIGXCPU`, out of memory) or that crashes leaves
    the file: the supervisor watches the process too, and removes the file before each start.
  - With or without the option, the app handles `SIGTERM` and `SIGINT` itself: it writes the
    pending settings (2 s at most, a hung disk does not hold the stop) and exits with
    code 0.

## Player and controller

- The controller does not drive the local player: it sends its commands to LMS through
  JSON-RPC and Cometd, with the local MAC as the player ID. LMS drives the player over
  SlimProto. LMS stays the source of truth and the other remotes stay up to date.
- Inside the app, the controller and the player share only `melosik-core` types and the io
  thread. There is no shortcut from the UI to the engine, with three exceptions:
  - `PlayLocal` and `StopLocal`, sent by the alarm logic when LMS does not answer;
  - the volume of the local alarm sound;
  - the backlight, which is not LMS state.
- **Audio output shared with the alarm.** One engine owns the ALSA device and has two sources:
  the server stream and a local sound. The local sound has priority: `PlayLocal` pauses the
  server stream and plays the local sound in a loop until `StopLocal`; the output stays open
  in between. The equalizer, the limiter and the volume apply to both sources.
- The default alarm sound is built into the binary (`include_bytes!`, a short FLAC or WAV
  file, license compatible with D-21). `alarm.sound` replaces it with a file; an unreadable
  file is logged and the built-in sound plays. The io thread reads the file and passes the
  bytes in `LocalSound`: the engine reads no file.

## Network service

Reads and changes the networks of the machine for the settings screens. It exists only if the
config has a `[network]` section ([config.md](config.md)); a desktop leaves it out and the app
then touches no network.

- **Wi-Fi** goes through the control socket of `wpa_supplicant`, never through `wpa_cli`: no
  command line carries a name or a password. `melosik_net::wifi` holds the text of the
  protocol (`protocol`), the state and the join (`Client`) and the loop (`run`), behind the
  `Daemon` and `Link` traits that a fake daemon implements in tests. **The cable** is read from
  the kernel's interface folder by `melosik_linux::wired`.
- **Nothing runs unasked.** `NetworkCommand::Watch` says what the screen on display needs:
  nothing, the state, or the state and the list. Only the list starts searches, one 15 s after
  the end of the last. The state follows the events of the service, and is read again every
  5 s because some changes have no event and an event can be lost. While the state is watched,
  a service that is absent is tried again every 2 s.
- **One join at a time**; a second one is ignored until the first ends. It ends as joined, or
  as wrong password, not found, no answer (30 s), refused or unavailable. A name neither known
  nor in the list is not found at once, and nothing is added: there is no support for hidden
  networks, and the screen that asks for a password must keep watching the list. Once the access
  point has been tried, a join that goes on failing ends as no answer, not as not found.
- **A file that could not be saved is told.** A join then ends as joined with `saved` false: the
  link is kept, but the network is lost at the next start. A forget that is not saved, or that
  the service refused or did not answer, is told by `forget_failed`. Asking again for the same
  thing tries again. The limit: an entry without a name, or the network of a cut join, that the
  service never agrees to remove blocks every save, and the user reads "not saved" at each
  request.
- **A join that does not succeed leaves no trace.** The service saves its file only once the
  new network is joined, and writes it to a temporary file that it renames. On a failure or a
  cancel, the added network is removed, a known one gets back its state, the other networks
  are enabled again and the one of before is joined, even if its link was down as the join
  started. If the app stops halfway, or if the service does not answer for 60 s, the next contact
  looks for networks left disabled, and only then makes the service read its file again: this
  cuts the link, so it is done once. With no screen open, that contact is the next screen that
  asks or the next start of the app. This reading also loses a network joined but never saved, and
  a file that itself holds a disabled network makes the link drop once at each start of the app.
  If the service refuses to read its file, the disabled networks are only enabled again, and
  the network the cut join added is removed, one it had enabled being disabled again. If the
  service refuses that too, the file is not written while that network is there: each save tries
  again first, without cutting the link when that network is the one in use, and it is saved
  only once the user joins it. One exception: a join with a new password removes the old entry
  just before the save. Cut there, the new entry is the only one left of that network: it is
  kept, enabled, unless the silence lasts more than 60 s and the service then accepts to read
  its file again, which cuts the link and brings back the old password: the new one has to be
  typed again. After a restart of the app the added network is not known any more: it stays
  in the service and can be saved with the next change.
- **The address is that of the interface**, not of the network. After a change of network the
  one of before is not shown: the address stays empty until it changes, for 10 s at most. If
  that of before was never read, the first one read is taken for it. The limit: when the app
  knows no address at all, as when it starts or when the first screen opens, the first one read
  is shown at once, even if the service has just changed network. An address that changed
  while no screen was open waits the same way, even when the network is the same: the service
  may have gone elsewhere and back unseen.
- **One row per name.** When its access points do not have the same protection, the row is
  `mixed` and shows the highest protection this device can join. The limit: a name is all there
  is to tell a network from its copy. An open row may be the twin of a network this device cannot
  join, which only `mixed` tells, and an access point with the same name and the same protection
  cannot be told apart.
- **Names and passwords are hostile input.** A name is bytes, not text: it is sent in
  hexadecimal and compared as bytes, and the screens show its lossy UTF-8. A password is 8 to
  63 bytes without control characters. The service's file cannot hold every pair of quote and
  `#`: a name or password it would not read back is refused before anything is sent, rather
  than lost at the next boot.
- **The password is never kept.** `Password` shows nothing in `Debug`, no command is logged,
  and its bytes are cleared when the last holder drops it, on a best effort basis: copies made
  by the kernel or by a text field are out of reach.
- Networks other than open and WPA or WPA2 with a password (mixed WPA2/WPA3 included) are
  listed as unsupported, for the screens to offer no join: one asked for anyway fails and is
  undone. `wpa_supplicant` picks a known network by its signal at start: the app sets no
  priority between them.

## Time settings and time zone

- **One zone for the process.** `zone.rs` holds it in a `watch`; the Clock, the night hours and the
  alarm read this one and never ask the system, so they cannot disagree, and the UI thread reads no
  file. It is the zone the device names through its command when there is one, otherwise the
  system's, read every minute. The name is looked up in the system's zone database, then in
  `/usr/share/zoneinfo/posix`: Buildroot keeps the files there and links to them, and `jiff` does
  not list the names behind a linked folder. A name found in neither is logged once and the
  system's zone is used.
- **The device has the settings only through a command**, `system.clock_command`
  ([config.md](config.md)); the board's is described in [system.md](system.md). `clock.rs` adds the
  verb and the value as arguments, never through a shell. Without this key no process is ever
  started and `UiUpdate::Clock(None)` tells the screens that there is nothing to set.
- **Changes** (`UiCommand::Clock`) run one after the other on the io thread. During a call, of two
  zones or two switches the last one asked stays, and steps in a row add up into one `set`. Steps
  still waiting when the pages of the clock are left are dropped. The
  steps are computed on the local date and time (`melosik_alarm::stepped`): the day stays in the
  month, and an hour skipped by daylight saving moves on. After each change the settings are read
  again: the screens show what the device says, not what was asked.
- **Nothing runs unasked**: `status` runs at the start, after each change, and every 5 s only as
  long as a page asks (`ClockCommand::Watch`); after two failures in a row, every 60 s until a
  reading succeeds or a change is asked. After network time is turned on from the app, it also runs
  every 5 s, then every 60 s after 5 minutes, until the network has given the time
  ([why](alarm.md#time-and-rtc)). So a zone changed outside the app, over SSH for example, is
  seen at the next of these readings only.
- **List of zones** (`zone_list.rs`): read once, off the UI thread, the first time a page asks
  (`ClockCommand::Watch`), and posted as `UiUpdate::Zones`. It joins the names of the system's
  database and those of `/usr/share/zoneinfo/posix`, each once, and keeps those of the table
  `zone.tab` of the folder above when it is there. The rules of the zones listed are
  kept, so that the time of a city in sight costs no disk access. A reading that failed is tried
  again the next time a page asks.
- **Failures.** A call is given up and killed after 8 s. A failed change is logged and told in
  `ClockSettings::failed` until another change is asked or the device shows it was made after all. A change
  taken whose reading failed is told the same way, until the next good reading. The settings already
  read stay. `ClockSettings::changes` counts the changes of zone and of network time that have
  ended, taken or not: a page waits for its own by it. A page that opens does not tell the failure
  of the one left before. At the start, a command that does not answer is tried four times, 10 s
  apart, then the settings do not exist until the next start. The alarm never waits for this
  service.

## Battery

`battery::start` follows the gauge of `[battery]` from an io task, one reading every
`battery.poll_s`. Without that section nothing runs and nothing is told. The latest
`BatteryView` is kept in a `tokio::sync::watch` channel for the rest of the app; each change
goes to the UI as `UiUpdate::Battery`, and `low` to the night task, which limits the day level.
What the screen makes of it: [ui.md](ui.md#battery).

| State | When | Percent |
|---|---|---|
| `Charging` | more than 50 mA into the battery | none |
| `OnBattery` | more than 50 mA out of it | mean |
| `Mains` | in between | none |
| `Unknown` | the gauge gives no current | mean |
| `NotResponding` | three failed readings, none accepted in between | none |

A gauge whose device has never been found since the start has no state: the radio has no battery, and
nothing is told but one `WARN` ([config.md](config.md#parts-left-out)).

- A reading that gives another state than the current one is checked by a second reading 1 s
  later. When both agree the state changes, and the first of the two opens the new mean.
  Otherwise both are ignored, for the state and for the mean: one wrong current neither ends
  `low` nor empties the mean. When the second reading fails, it counts as any failed reading.
  A reading not confirmed does not end a run of failures.
  The first state after the start needs the same two readings: before that nothing is told, so
  nothing shows. A start on battery shows about 1 s after the first reading.
  The first reading after `NotResponding` is accepted at once.
- The bound is 50 mA both ways because of the offset of the gauge: full on mains, the charger
  stopped, the board read from −9 to +18 mA.
- The percent follows the discharge curve `curve_mv`, or a straight line between `empty_mv` and
  `full_mv`. A lithium-ion pack does not discharge in a straight line, and it never reads its
  charging voltage under load: with the line a full pack read 90 % two minutes after the charger
  was pulled. While charging, the charger
  raises the voltage: on the board the same battery read 81 % on the charger and 60 % just
  after it was unplugged. So no percent is given then.
- The mean covers the last eight readings of the current state. A reading whose current moved by
  more than 150 mA since the previous one is left out: an amplifier peak pulls the voltage down.
  After two left out in a row the next one is kept whatever its current: loud music can step the
  current at every reading, and the percent and `low` must still follow the battery. A change of
  state empties the mean and starts that count again.
- `low` is only judged when there is a percent, from three readings on: it starts at or below
  `low_percent` and ends more than 3 points above it, or on `Mains` or `Charging`. The mean is
  then taken without the reading most in favour of the change, so one bad reading never moves
  `low`.
- A lost gauge does not end `low`: it says nothing of the charge, and the light would go up and
  down with a bad contact. `low` then stays true in `NotResponding`, and in `OnBattery` or
  `Unknown` after it, until three readings can judge it again. The same goes for a gauge which
  stops or starts giving a current.
- A failed reading drops the gauge, and the next period looks for its device again: a driver
  bound after the start is picked up without a restart. One or two failures in a row change
  nothing.
- Log: a `WARN` when the gauge is lost, otherwise one `INFO` line per change of state or of
  `low`, then one each time the percent has moved by 10 points.

## Persistent data

| Data | Format | Board | Desktop |
|---|---|---|---|
| Board config | TOML, read-only ([config.md](config.md)) | `/etc/melosik/melosik.toml` | `$XDG_CONFIG_HOME/melosik/melosik.toml` |
| Settings changed from the UI | TOML `settings.toml` | `/data/melosik/` | `$XDG_DATA_HOME/melosik/` |
| Local alarms | TOML `alarms.toml` | `/data/melosik/` | `$XDG_DATA_HOME/melosik/` |
| Player identity (MAC, name renamed by LMS) | TOML `identity.toml` | `/data/melosik/` | `$XDG_DATA_HOME/melosik/` |
| Last searches | TOML `searches.toml` | `/data/melosik/` | `$XDG_DATA_HOME/melosik/` |
| Versions confirmed | TOML `confirmed.toml`: `confirmed`, the last four | `/data/melosik/` | `$XDG_DATA_HOME/melosik/` |
| Cover art cache | image as served by LMS (JPEG or PNG), at the side shown, bounded by `cover_cache_mb` ([config.md](config.md)) | `/data/melosik/cache/covers/` | `$XDG_CACHE_HOME/melosik/covers/` |

- The board config sets `paths.data_dir = "/data/melosik"`; the desktop uses the XDG defaults
  (`~/.local/share`, `~/.cache` when the variables are unset). The app writes nowhere else.
- Each state file starts with `version = 1`. A newer version than the app knows is refused
  (the file is kept, defaults are used, an error is logged); an older one is migrated in code.
  This is the hook SQ-9 needs to migrate `/data`.
- **Safe writing**: write `name.tmp`, `fsync` it, `rename` it over `name`, `fsync` the
  directory. At start, leftover `.tmp` files are removed. A file that does not parse is
  renamed `name.bad` (the previous `.bad` is replaced) and the defaults are used, with an
  error in the log. A power cut thus leaves either the old or the new file, never a mix.
  The cover cache skips the directory `fsync`: a cover lost by a power cut is fetched again.
- Settings writes are delayed 2 s after the last change, so a knob turn does not write ten
  files, and done at once on a clean stop. Alarm and identity writes are immediate.
- **`settings.toml`** holds only what the user changed: a missing key means "never
  changed", and the config or the built-in default decides. Keys: `language` (`"en"` or
  `"fr"`, default English), `network_chosen` (true once a network was joined from the screen, or
  the choice skipped, at the first start), `night_theme` (`"amber"`, `"white"` or `"red"`,
  default amber), `waveform` (boolean, over `ui.waveform`), `turn_off_when_idle` (minutes `1`,
  `5`, `15`, `30` or `60`, or `"never"`, default 5: [ui.md](ui.md#turn-off-when-idle)),
  `battery_level` (`"bar"` or `"percent"`, default the bar: [ui.md](ui.md#battery)), `time_format`
  and `date_format` ([ui.md](ui.md#written-times-and-dates)), and those
  of the light and of the night, `day_percent`, `night_percent`, `follow_room`, `night_mode`,
  `night_from` and `night_to` ([config.md](config.md#what-the-user-chooses)).
  - A known key with an unusable value counts as never changed, with a warning in the log.
  - An unknown key is ignored, kept, and written back as it was read. Adding a key
    therefore does not change `version`: going back to an older app loses nothing.
  - A file from a newer `version`, or whose `version` is not an integer, is never overwritten: changes apply until the restart,
    and the Settings page says they are not kept.
  - A write error is logged and the Settings page says that changes are not kept; the write
    is tried again 60 s later, at the next change and at the clean stop.
  - Choosing the value already in place writes nothing.
  - `paths.data_unavailable` names a marker file ([config.md](config.md)): when it exists
    at start-up, the Settings page says that changes will not be kept.
  - `paths.data_repaired` names another one, read the same way: the Settings page says that some
    settings may be missing, and the changes are kept. `paths.data_unavailable` wins over it.
- A power cut or an exit with code 70 (watchdog, panic) loses only the changes not yet
  written: those of the last run of changes less than 2 s apart. While the storage refuses
  writes, it loses every setting changed since the last write that succeeded. Either way, the
  file on disk stays the previous valid one, never a corrupted one.
- **`searches.toml`** holds the last five searches ([ui.md](ui.md#search)), one list for the player:
  `[[search]]` tables with `words` (256 bytes at most) and `day`, the local day of the search
  counted from 1970-01-01. It is written at each search. A damaged file, or one over 16 KiB,
  loses the list and nothing else: it is kept aside as `searches.toml.bad`. The log names the
  file, never what was typed.
- **Identity**: the MAC comes from `player.mac` or `-m`; otherwise from `identity.toml`;
  otherwise a random locally administered unicast MAC is drawn at the first start and saved.
  The name: `-n` > the name set by LMS (saved in `identity.toml`) > `player.name` > the host
  name > `Melosik`. A corrupt `identity.toml` is logged and replaced, never fatal. This replaces squeezelite's `-N`.
- **Cover art cache**: limited by `paths.cover_cache_mb` (default 32 MB), files written first
  removed first, down to a margin below it ([config.md](config.md)). In memory, at most the
  previous, current and next covers, already decoded and at screen size (about 2 MB each at
  720×720), plus their blurred backgrounds in RGB (about 1.5 MB each): about 10 MB in all. A
  cache entry that does not decode, or over 8 MiB, is removed and
  downloaded again. No full-size image is kept (256 MB of RAM).
- **Waveforms**: `waveforms/` in `paths.cache_dir`, 2000 files of 261 bytes at most, outside
  `paths.cover_cache_mb`. In memory, the levels of one track, and about 1 MiB while they are
  computed, plus up to 3.2 MiB of tables for a long MP4 ([ui.md](ui.md#waveform-levels)).

## Logging and measurements

- `tracing` with `tracing-subscriber`, on stderr (the supervisor collects it). Text format by
  default, JSON with `log.format = "json"`. Level from `log.level`, per-module filter from
  `log.filter` or `MELOSIK_LOG`.
- **Boot time**: one `INFO` line per milestone with the time since the process start and the
  system uptime (`/proc/uptime`): `config_loaded`, `first_frame`, `audio_open`,
  `lms_connected`, `player_ready`, `running`. SQ-3 and SQ-9 read them. `player_ready` is
  logged once both `audio_open` and `lms_connected` are reached. `first_frame` is taken from a
  single-shot Slint timer armed before the loop starts, so it is close to, not exactly, the
  first render.
- **Frames per second**: with `log.metrics = true`, one `INFO` line every
  `log.metrics_interval_s` (default 10 s); its fields are in [config.md](config.md#log).
  - The frames are counted where they are shown: `render_and_present`, in our copy of Slint's
    `linuxkms` backend, passes the start of each frame, the time to draw and copy it and the time
    to hand it to the display. Every frame counts, whatever moved it, on DRM and on `/dev/fb0`,
    with or without the [display path](ui.md#display-path). Slint's rendering notifier cannot
    do it: the software renderer does not support it.
  - The UI thread stores these three numbers in a queue allocated at the start
    (`melosik_scanout::frames`, 4096 frames, 64 KiB) and never waits. A task of the io thread
    empties it every 20 s at most, does the calculations and writes the line.
  - A page that does not move draws nothing, so frames over time would say nothing: the rate is
    taken over the runs of frames less than 100 ms apart. A motion slower than 10 fps is
    therefore not a run, and only shows in the longest time to draw.
  - A desktop window goes through another backend, which counts nothing: the log says so once.
  - With metrics off, there is no queue, no task and no reading of `/proc`: the display code
    tests one flag per frame.
- **Audio underruns**: two separate counters, device xruns (`OutputUnderrun`, `underruns`)
  and stream starvation (`StreamStarved`, `starvations`: the buffer emptied while playing).
  Each one is logged at `WARN` with the buffer fill and counted in `EngineStatus`. As in
  squeezelite, only starvation reaches LMS (STMo); an xrun is recovered by the output and
  stays local. The end of playback is a separate event, `PlaybackEnded` (STMu).
- **Output failures**, two kinds that must not be confused:
  - `OutputLost`: the device does not open, or a write fails or is short. LMS is told nothing:
    the track is held and the engine retries the open after `reopen_ms`, doubling up to 16×, or
    every 30 s when nothing waits for the device.
    The first failure of a series emits the event, the retries only log, and `OutputBack` says
    that the device opened again. `Stop`, `Flush`, a skip and a new stream do not wait for the
    end of the backoff. `EngineStatus` says whether the output is missing and whether a track
    waits for it; `melosik/src/held.rs` reads both and silences LMS after 10 s:
    [audio.md](audio.md#a-sound-output-that-goes-away).
  - `OutputRefused`: the device answers and does not take the format, or opens with another rate
    or channel count than the one asked for. The track is dropped (STMn, once) and not retried:
    the device would answer the same again.
- With metrics on, on the same line: underruns and starvations since the previous line, CPU time,
  RSS and its peak, from `/proc/self`.
- The app never writes metrics to `/data`: they go to the log only. The board copies that log to
  `/data` when it has changed, so metrics left on there do cause writes:
  [config.md](config.md#log).

## Adaptable UI (D-16)

- The models (now playing, menus, queue, alarms, settings) do not know the screen size. Only
  the Slint layouts do.
- **Tokens and scale.** The SPEC tokens (touch target 88, body 28, clock 200…) are defined
  for the 4″ 720×720 screen. A global `Theme` exposes each token multiplied by
  `Theme.scale`. No `.slint` file writes a size in pixels outside `Theme`. Reason for a theme
  property rather than Slint's window scale factor: it behaves the same on every backend and
  in headless captures.
- **Scale**: `display.scale` (or `--scale`) if set. Otherwise, with `display.diagonal_mm`, the
  pixel density divided by the reference density, so a touch target keeps the same size under
  the finger. Otherwise the short side divided by 720. The result is clamped to [0.5, 3].
  The reference is the 720×720 screen with a 4″ (101.6 mm) diagonal: 720 / (101.6 / √2) ≈
  10.0 px/mm. A strip follows neither: its scale is height / 594, whatever the diagonal and the
  forced scale.
- **Layout** from the ratio r = width / height:
  - 0.8 ≤ r ≤ 1.25: `Square` (the SPEC layout);
  - 1.59 ≤ r ≤ 1.8: `Wide` ([SPEC-wide](../design/ui/SPEC-wide.md)), from 16:10 to 16:9 with a
    small margin, since 1366×768 is a hair wider than 16:9. One unit is height / 720. A page
    without a wide form is drawn in the centered square: [ui.md](ui.md#wide-layout);
  - 2.8 ≤ r ≤ 3.6: `Strip` ([SPEC-strip](../design/ui/SPEC-strip.md)), such as the 1280×400 panel of
    enclosure B: [ui.md](ui.md#strip-layout);
  - otherwise (portrait, 4:3, 3:2, or between two of the ranges above): `CenteredSquare`, a
    square of side min(width, height), centered.
- On a desktop, resizing the window picks the layout again; the scale is computed again
  without `diagonal_mm` and without a forced scale, and always for a strip, or when the window
  stops being one.
- A new layout starts with a round of mockups (ui-designer) and a SPEC section, then is
  implemented without touching the models.
- **Fonts**: the software renderer pre-renders the embedded glyphs at the sizes written in the
  `.slint` files; a scale computed at run time falls outside them. Choice: the installed font
  is rasterized at run time (`software-renderer-systemfonts` feature), and the image installs
  the font. SQ-3 measures the cost on the board; if it is too high, the board runs at scale 1
  with embedded glyphs, and other scales keep run-time rasterization.
- GPU-less rules (SPEC section 5): the blur is computed once per track on the art thread, only
  opaque surfaces move, no zoom nor rotation of the cover.
- Backend: `display.backend` (`linuxkms` on the board, `winit` on a desktop), otherwise
  `SLINT_BACKEND`, otherwise Slint's choice. Software renderer on both.

## Library comparison

Checked on 2026-12-15 against crates.io, the repositories and the upstream docs. "To be
checked" marks what was not verified. "Size" is qualitative: SQ-3 measures the binary.

| Need | Candidate | License | Maturity | armv7 | Codecs / scope | Size | Verdict |
|---|---|---|---|---|---|---|---|
| Decoding | **symphonia** 0.6.1 | MPL-2.0 | maintained, release 2026-08 | pure Rust; NEON option is AArch64 only | FLAC, MP1/2/3, PCM, WAV, AIFF, CAF, MP4, MKV, Ogg, AAC-LC, ALAC, Vorbis, ADPCM; no Opus, WavPack nor HE-AAC | per-codec features | **chosen** |
| Decoding | **ruaac** 0.2.0, copied into `src/app/vendor/` with our changes | MIT | young; the copy is ours to update | pure Rust, no `unsafe` in the copy | HE-AAC v1 and v2; its AAC-LC is not used | small | **chosen** for HE-AAC ([why](../../src/app/vendor/README.md)) |
| Decoding | symphonia-adapter-libopus 0.3.0 | MIT/Apache-2.0 (bundles libopus, BSD-3) | young | C build, to be checked on armv7 | Opus into symphonia | C library | candidate for Opus (SQ-36) |
| Decoding | claxon 0.4.3 | Apache-2.0 | no release since 2020 | pure Rust | FLAC only | small | rejected: unmaintained |
| Decoding | minimp3 0.6.1 / nanomp3 0.2.0 | MIT / MIT-Apache | C wrapper, borderline / young pure Rust port | yes | MP3 | small | fallback if symphonia's MP3 is too slow (SQ-3) |
| Decoding | lewton 0.10.2 | MIT/Apache-2.0 | unmaintained since 2021 | pure Rust | Vorbis | small | rejected |
| Decoding | ffmpeg-next 9.1.0 | WTFPL; FFmpeg LGPL-2.1+ or GPL-2+ | maintained | needs FFmpeg cross-built | everything | heavy for 256 MB | rejected: size |
| ALSA | **alsa** 0.12.2 | Apache-2.0/MIT; links libasound (LGPL-2.1+, to be checked) | maintained, release 2026-12 | yes | full PCM and mixer API, period and buffer control | thin | **chosen** |
| ALSA | cpal 0.18.2 | Apache-2.0 | maintained | yes | portable, but `BufferSize::Fixed` gives no guarantee; no period control | larger | rejected: no buffer control |
| HTTP | **hyper** 1.13.1 + hyper-util 0.1.22 | MIT | maintained | yes | HTTP/1 client, no TLS | small with `http1` and `client` only | **chosen** |
| HTTP | reqwest 0.13.5 | MIT/Apache-2.0 | maintained | yes | client with TLS (rustls + aws-lc-rs by default) | larger | rejected: weight we do not need |
| HTTP | ureq 3.6.0 | MIT/Apache-2.0 | maintained | yes | blocking client | small | rejected: one thread per request |
| TLS | rustls 0.23.49 with ring 0.17.14 | Apache-2.0/ISC/MIT | maintained | ring tested on armv7 gnueabihf and musleabihf | TLS | medium | only if SQ-34 finds that LMS does not proxy HTTPS streams (to be checked) |
| Cometd | cometd 0.1.2, cometd-client 0.3.6 | MIT; Apache-2.0 | unmaintained (2019, 2023) | — | — | — | rejected |
| Cometd | **own client** in `melosik-lms` | GPL-3.0-or-later | ours | yes | handshake, connect, subscribe: the subset LMS uses | small | **chosen** |
| evdev | **evdev** 0.13.2 | Apache-2.0/MIT | maintained, release 2025-09 | pure Rust | events, `tokio` feature | small | **chosen** |
| evdev | input-linux 0.7.1 | MIT | no release since 2024 | yes | events | small | rejected |
| GPIO | **gpiocdev** 0.8.0 | Apache-2.0/MIT | maintained, release 2025-11 | pure Rust | character device uAPI v2, `async_tokio` | small | **chosen** |
| GPIO | gpio-cdev 0.6.0 | Apache-2.0/MIT | release 2023; uAPI v2 support to be checked | yes | uAPI v1 documented | small | rejected |
| GPIO | libgpiod 1.0.0 | Apache-2.0/BSD-3 (wrapper); C library license to be checked | maintained | needs libgpiod ≥ 2.0 | full | C library | rejected: C dependency without need |
| Display | **i-slint-backend-linuxkms** 1.19.1, copied into `src/app/vendor/` with our changes | GPL-3.0-only (or Slint's other licenses) | maintained with Slint; the copy is ours to update | yes | KMS output of Slint; the software renderer draws in ordinary memory first | same as the published crate | **chosen** while Slint draws straight into the DRM buffers ([why](../../src/app/vendor/README.md)) |

Other dependencies, same date, licenses from crates.io: tokio 1.54.2 (MIT, `rt`
current-thread; MSRV 1.85), tracing 0.1.45 and tracing-subscriber 0.3.24 (MIT); toml 1.2.3,
serde 1.0.230, clap 4.6.10, image 0.25.10, fast_image_resize 6.2.0 (NEON on armv7 to be
checked), rubato 5.1.1 for resampling (SQ-33), own filters for the equalizer
([audio.md](audio.md#equalization)), rtrb 0.4.1 (byte chunks through `write_chunk_uninit` and `read_chunk`) (all
MIT/Apache-2.0); zune-jpeg 0.5.15 for JPEG (MIT/Apache-2.0/Zlib). All are compatible with
GPL-3.0-or-later; `cargo deny check licenses` in `bin/test` (SQ-2) keeps checking the whole tree. Slint 1.19.1 is under GPL-3.0-only (or Slint's other licenses): the combined binary
is therefore distributed under GPL-3.0, which GPL-3.0-or-later allows; see the question raised
with SQ-1.

Codecs: SQ-20 enables FLAC, MP3, PCM, WAV and AIFF; SQ-35 adds AAC, ALAC, MP4, Ogg and Vorbis;
SQ-223 adds HE-AAC.
The player announces only what it decodes, so LMS transcodes the rest (Opus and WavPack
through LMS transcoding rules, to be checked by SQ-35 and SQ-36).

## Toolchain

- Stable Rust, pinned, in a container image: nothing is installed on the host (SQ-2).
- CI builds x86_64 and cross-builds `aarch64-unknown-linux-gnu` and
  `armv7-unknown-linux-gnueabihf` (tier 2 with host tools).
- Board image: Buildroot builds a glibc toolchain for the rootfs; the app is cross-built by
  the Rust container for `armv7-unknown-linux-gnueabihf` and installed as a binary. The uClibc
  toolchain of the RV1106 SDK is kept for the kernel and U-Boot only:
  `armv7-unknown-linux-uclibceabihf` is tier 3
  ([system.md](system.md#pico-ultra-w-image)).
