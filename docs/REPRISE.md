# Resume: prototype A

State as of 2027-01-02.

## Where the project stands
- Concept validated: page [concept/index.html](concept/index.html), published as an artifact.
- UI mocked up and validated on 363 screens: [design/ui/SPEC.md](design/ui/SPEC.md);
  wide screens: [design/ui/SPEC-wide.md](design/ui/SPEC-wide.md); a 1280×400 strip:
  [design/ui/SPEC-strip.md](design/ui/SPEC-strip.md), coded, never seen on a real panel.
- Enclosure A dimensioned to scale by `hw/enclosure-a/plan.py` and modelled in 3D, with the Hublot
  form (SQ-110) and the choices of the human (SQ-111):
  `bin/build <worktree> --target cad` exports the parts to print; the body is printed since
  2026-12-25, in matt white for this prototype, and every other part since 2026-12-27, the
  drawer included, redrawn on the measured boards (SQ-118). The rear cap whose edge prints flat
  (SQ-156) is printed since 2026-12-30, and kept. The drawer is printed again with its new
  holds (SQ-178): the 12.6 V jack holds well in it, the module and its plate are being tried, then
  the whole is to be assembled. The speaker ring is to be printed again: the
  first one tore in front of the screw heads, its wall there is 1.4 mm now (SQ-170).
  The first printed face did not take the glass: its corners are square, the model follows (SQ-126).
- Most parts in hand, the Luckfox Pico Ultra W and the AMP Pro included; an Amp4 too.
- On the bench since 2026-12-25, the Luckfox runs the board image and plays through the bridge and the
  AMP Pro: picture, touch and sound checked by the human, 107 minutes in a row without a crackle nor an
  amp error. The board is on the battery module since 2026-12-27, its PoE module removed: a powered
  USB-C takes the only USB controller from the bridge.
  It runs `0.2767.0` (main after SQ-224) on slot B since 2026-12-31, confirmed; slot A keeps
  `0.2514.0` as a way back. On the same day it had gone back to slot A by itself, probably after
  power cuts shorter than the minute a start needs to be confirmed; the next image shortens it
  (SQ-230). The human validated on `0.2085.0` the menu of six tiles, the brightness, the night,
  the search with TuneIn, the off view and the sound. The first start of an image writes the
  firmware of the bridge over USB, at the first try and in half a second. The turns and the press
  of the knob reach the app, and so do the Standby and Snooze buttons since 2026-12-31; Snooze is
  still to be tried on an alarm that rings. The volume heard at once (SQ-198), the search of a
  better access point (SQ-199) and the battery corrections (SQ-164) are to be judged by the human.
  The light sensor answers since 2026-12-31, once the ADDR pin of its board was tied to GND: left
  free, it gives no valid address.
- Software requirements set on 2026-12-15 (D-14 to D-18):
  - app in Rust, portable to any Linux, hardware described by the config;
  - UI adaptable to the screen size;
  - replacement for squeezelite and Jive;
  - everything tested in CI.

  The contract is merged (SQ-1): [software/architecture.md](software/architecture.md),
  [config.md](software/config.md), [tests.md](software/tests.md); its four open choices are
  D-22 to D-25. The build chain is merged (SQ-2): Rust container, workspace `src/app/`, a
  Slint window, builds for x86_64, aarch64 and armv7, coverage at 100 %. Every contract crate
  exists as a skeleton, with the shared core types and a dependency graph check (SQ-25).
  The LMS controller client is merged (SQ-6): Cometd, JSON-RPC, SlimBrowse, discovery and
  cover cache, tested on recorded responses; its bench against a real LMS is merged (SQ-26):
  `bin/test <worktree> lms_bench`, outside the default list, run by `bin/verify`.
  The config and the portable hardware layer are merged (SQ-22): `melosik-config` (schema,
  command line, state store), debounce and quadrature in `melosik-hal`, the Linux adapters
  (sysfs, IIO, hwmon, RTC, evdev, GPIO, keyboard) and the binary that opens what the config
  describes; `mut.json` mutants now have a time bound per mutant.
  The basic player is merged (SQ-20, SQ-27, SQ-28, SQ-29): the binary is an LMS player
  (SlimProto, HTTP stream, decoding, ALSA, file and null outputs) with a persistent identity
  and a watchdog, tested on the host and against a real LMS (`lms_bench`).
  The local alarm is merged (SQ-8): it keeps a copy of the LMS alarms, arms the RTC wake,
  and plays a local sound when the server stream does not answer, without network or LMS:
  [software/alarm.md](software/alarm.md).
  Gapless playback and per-track replay gain are merged (SQ-31), measured against the
  reference squeezelite: [software/audio.md](software/audio.md).
  Radios are merged (SQ-34): ICY titles sent to LMS, endless streams, a direct stream held
  until LMS confirms it, a silent stream given up:
  [software/lms.md](software/lms.md#radios-icy-metadata-and-dropped-streams).
  AAC (MP4 and ADTS), ALAC and Ogg Vorbis are merged (SQ-35): played natively, an ADTS radio
  skips a corrupt frame, an Ogg radio follows its title changes:
  [software/audio.md](software/audio.md).
  Fades and crossfades asked by LMS are merged (SQ-32), measured against the reference
  squeezelite: [software/audio.md](software/audio.md#transitions).
  Rate conversion is merged (SQ-33): the rates missing from `audio.rates` are converted,
  `-u`, `-R` and `-C` are taken, the options are checked against squeezelite's:
  [software/audio.md](software/audio.md#rate-conversion).
  Opus is merged (SQ-36): Ogg Opus plays natively, and the Ogg page walk checks the page CRC
  and sequence: [software/audio.md](software/audio.md).
  Group sync, part 1, is merged (SQ-37): the timed commands of an LMS sync group are played,
  the last one winning as in squeezelite, and elapsed is reported net of the output delay:
  [software/lms.md](software/lms.md#group-sync).
  The group sync elapsed fixes are merged (SQ-38): elapsed is bounded by the audio already in
  the output and a STAT never goes back, across a stall, a timed pause, a skip or the alarm.
  Group sync drift is merged (SQ-41): under a drifting output crystal, elapsed follows the
  frames played net of the output delay, and the LMS pause or skip corrections move it once.
  Bench captures stamped on one clock are merged (SQ-39): the `file:` output and the
  reference capture carry the host monotonic time of their audio, a control run proves the
  zero of the method within 1.5 ms, and the 6 ms threshold on the corrected offset is kept,
  under LMS's 10 ms correction floor: [software/tests.md](software/tests.md#stamped-captures).
  The group offset on the bench is merged (SQ-40): grouped with the reference squeezelite,
  Melosik starts 0.2 to 2.2 ms ahead and holds within the threshold over a five-minute run
  (`bin/test <wt> lms_long`, also run in CI). Melosik announces accurate play points
  (SQ-46): after a group pause and resume it restarts 22 to 48 ms ahead and LMS corrects it
  at its first check, about 2 s later; why it restarts ahead waits for board measurements
  (SQ-49): [software/lms.md](software/lms.md#group-sync).
  The CI is merged (SQ-23): two GitHub Actions jobs, `bin/verify --no-bench` (about 40 minutes)
  and the LMS bench (29), run on `main` after each merge and on a PR that the PC of the human has
  not verified (P-12, D-58). The tests that failed on its 2-core runner wait on a deadline
  or measure again (SQ-45); a bench test that finds the host too loaded is run again alone, twice at
  most, and a sync defect stays red on the first try (SQ-50):
  [software/tests.md](software/tests.md). `bin/verify` keeps the UI captures of its SHA in its
  output folder (SQ-55).
  First run on the board on 2026-12-17, stock Luckfox image with a glibc bundle: the app
  shows its window and joins LMS; the Slint bench holds 40.6 to 50 fps, idle and while
  playing a FLAC. RV1106 kept and pre-rendered glyphs (D-26, D-27):
  [software/ui.md](software/ui.md#board-results).
  The Clock and Now Playing screens are merged in `melosik-ui` (SQ-7): theme, scale, layouts
  per screen size, captures in English and French rendered by `bin/test`. The binary runs
  them (SQ-47): pages slid by touch, the volume banner from LMS and the knob on every page,
  inputs reopened, and the player and the alarm kept running headless when the display fails.
  The Next alarm card on the Clock screen is fed by the local alarm (SQ-52): the next due time
  in local time, "No alarm" when none is enabled. The art thread is merged (SQ-51): the
  cover is checked from its header, decoded, resized, blurred and darkened off the UI thread,
  within 31 MiB per cover; a cover refused or undecodable shows the missing state:
  [software/ui.md](software/ui.md#art-thread). The binary runs the LMS controller (SQ-48):
  Clock and Now Playing show what LMS plays, with its cover asked at the screen size and kept
  in `paths.cache_dir` under its bound; a server down shows "Server unreachable", a network
  down the "No network" banner over the kept content; a page or a reading older than the last
  event is dropped; LMS strings are normalized to NFC; the knob sends the volume to LMS.
  Checked on the host and on the bench LMS:
  [software/ui.md](software/ui.md#lms-controller).
  What SQ-48 left is merged (SQ-58): a server given by host name shows the "No network"
  banner when no route leads out; the cover cache keeps its bound across a cancelled fetch
  and a body without a length; NFC runs on the io thread; a resize asks the cover again at
  the new side.
  The full-screen menu and the page navigation are merged (SQ-59): a page stack, the menu
  opened from every header, back never empties the stack, the Queue and Alarms subtitles
  from LMS and the local alarm; the entries of screens not built yet are inert:
  [software/ui.md](software/ui.md).
  Glyphs for Latin Extended, Greek and Cyrillic are merged (SQ-54, D-36, D-38): every glyph
  at every size, a 199.6 MB stripped binary and a 29.4 MiB `rootfs.img`; LMS text is composed
  to NFC once, on the io thread:
  [software/ui.md](software/ui.md#text-outside-the-embedded-glyphs).
  The command path from the UI to the io thread is merged (SQ-62): keys queued without
  blocking the UI thread, LMS commands performed one at a time in order, answered with a
  ticket, a stale command dropped; the Now Playing transport keys and Retry work:
  [software/ui.md](software/ui.md#command-path).
  A seek inside a track keeps playing (SQ-65): FLAC, MP3, AAC ADTS, Ogg Vorbis, Opus, WAV and
  AIFF play from the seek point; AAC in MP4 and ALAC are refused, the header LMS 9.1.2
  rebuilds being 16 bytes short: [software/audio.md](software/audio.md#seek).
  The thumbnail path for lists of covers is merged (SQ-64): covers asked by key and side,
  decoded and resized off the UI thread without blur, kept in an 8 MiB cache, dropped when
  they leave the visible window; no screen uses it yet:
  [software/ui.md](software/ui.md#thumbnails).
  The bounds of the covers hold in every case (SQ-79): a cached file too large is never read, a
  full data partition evicts the oldest covers, storing one costs one fsync and no folder scan,
  a cover too costly to decode is refused from its headers, Now playing goes before the
  thumbnails, and a thumbnail lost to a passing failure is asked again; under 100 MiB in all:
  [software/ui.md](software/ui.md#art-thread).
  The alarm data for the Alarms screens is merged (SQ-61): the local alarm posts its copy of
  the alarms and its ring state to the UI, with LMS down too; an alarm change LMS accepts is
  read back at once rather than within 60 s; each alarm keeps its URL:
  [software/alarm.md](software/alarm.md).
  The ringing alarm screen is merged (SQ-66): it opens over every page and overlay while the
  local alarm rings, LMS down too, and sends Snooze and Stop to the alarm's own queue; its
  48 px labels are a glyph subset built by `build.rs` (D-39):
  [software/ui.md](software/ui.md#ringing-screen).
  The local alarm follows the alarm state of the server (SQ-78): the player status pushes of
  Cometd say ring, snooze or stop, so a stop or a snooze made on another controller is taken at
  once, also in a sync group; a changed alarm is read within a few seconds; the snooze length is
  that of LMS, kept for the ring without a server:
  [software/alarm.md](software/alarm.md).
  An alarm is deleted from the screen (SQ-87): a row swiped left shows its Delete key, a
  question confirms, and the ring, the local copy and the RTC wake follow at once. LMS does not
  stop an alarm deleted while it rings, so the app tells it to. An incomplete list from LMS is
  a failed read, not a deletion. The header of the local ring says when the server is
  unreachable: [software/alarm.md](software/alarm.md).
  Night mode is merged (SQ-84): by the light sensor, or by the time without one, the Clock goes
  to black with the time in amber, dimmed white or dark red, and the backlight follows the room.
  The first touch only lights the day Clock; an alarm goes to full brightness at once. The lux
  thresholds are starting values: [software/ui.md](software/ui.md#night-mode).
  Back returns to the screen one came from, the menu included (SQ-94, D-42); the volume banner
  shows the volume of LMS, so a fade no longer opens it; Browse comes back at the place it was
  left: [software/ui.md](software/ui.md).
  A change of track is soft (SQ-96): cover, background and texts change together, the images
  fade in 0.3 s and the bars of the waveform rise from the plain bar; its frame rate on the board
  is not measured: [software/ui.md](software/ui.md).
  The player's "all alarms off" switch no longer erases the state of each alarm (SQ-89): an alarm
  rings when both are on, turning one on turns the switch on, and a change LMS accepted reaches
  the local alarm at once: [software/alarm.md](software/alarm.md).
  An alarm has its own volume or follows the default (SQ-83), set from its editor and from the
  Settings, by touch or with the knob: [software/alarm.md](software/alarm.md).
  The network service is merged (SQ-91), without its screens (SQ-92): Wi-Fi and wired state,
  search, join, cancel and forget through `wpa_supplicant`, a new address asked after a change of
  network: [software/architecture.md](software/architecture.md).
  The knob and LMS share one volume (SQ-107): the banner shows the number that is sent, and nothing
  is sent late after a network cut: [software/ui.md](software/ui.md).
  Wi-Fi is supervised (SQ-108): a daemon, event client or DHCP client that ends is started again
  within seconds, and a damaged configuration is replaced at boot by the default one:
  [software/system.md](software/system.md).
  A Wi-Fi join that was cut never reaches the saved file (SQ-109).
  The on-screen keyboard and the player name are merged (SQ-90): name, password and address fields,
  the knob moves the cursor, the name goes to LMS: [software/ui.md](software/ui.md).
  A night theme is chosen from its full-screen preview (SQ-93), walked by swipe or knob:
  [software/ui.md](software/ui.md).
  The source of an alarm is merged (SQ-88): the editor picks a favorite, a radio, a playlist, an
  album or the built-in sound, which the local alarm rings on the minute; Stop also silences the
  music LMS started: [software/alarm.md](software/alarm.md).
  Every key and row shows that it is pressed (SQ-95): one set of touch components carries the
  pressed state, a test refuses a touch area written elsewhere:
  [software/ui.md](software/ui.md#press-feedback).
  An alarm survives a restart and a server cut (SQ-112): the ring or the snooze in progress is
  saved and goes on after a restart, an answer given while LMS is away is told at its return:
  [software/alarm.md](software/alarm.md#after-a-restart).
  Without a server the Clock says so and searches again; the server is chosen in Settings and changed
  without a restart (SQ-85): [software/lms.md](software/lms.md#server-discovery).
  The menu of an item opens with a long press or its "⋯" key, in Browse and Now playing (SQ-103):
  [software/ui.md](software/ui.md#menu-of-an-item).
  The Network screens are merged (SQ-92): list, join with the keyboard, details, forget, and
  "Choose your network" at the first start: [software/ui.md](software/ui.md).
  The alarms belong to the usual server (SQ-113): another server found by the search does not replace
  them, they ring with the built-in sound and the screen says which server is missing:
  [software/alarm.md](software/alarm.md).
  The board image starts by itself (SQ-119): `/data`, interface names, ALSA config, backlight, stop of the
  app and the three tries of an update, all wrong at the first boot of 2026-12-25, are fixed and checked
  at build time: [software/system.md](software/system.md).
  The queue is edited on the screen (SQ-104): play, move, remove, clear, with the held track followed when
  the queue changes: [software/ui.md](software/ui.md).
  A snooze is stopped from the Clock, by day and at night, and an alarm can take the current
  playlist (SQ-115): [software/ui.md](software/ui.md).
  A change of track prepares the next cover ahead and fades without redrawing the page at each step
  (SQ-122): [software/ui.md](software/ui.md).
  The tools of the image reach the bridge without a device name (SQ-129), not yet tried on the board:
  [software/system.md](software/system.md).
  The display path redraws and copies only what changed, through a patched copy of Slint's LinuxKMS
  backend (SQ-128, D-49): [software/ui.md](software/ui.md).
  The volume banner sits between the two keys of the header and takes no touch (SQ-123):
  [software/ui.md](software/ui.md).
  The queue is saved as an LMS playlist (SQ-105), an existing one replaced only after a question:
  [software/lms.md](software/lms.md).
  Repeat and shuffle are set from Now Playing and from the queue (SQ-124):
  [software/ui.md](software/ui.md#playback-modes).
  An update installs on the board (SQ-130): RAUC mounts under `/run`, the bundle is zstd; a real
  install is still to be done: [software/system.md](software/system.md).
  An opened album, playlist or folder can be played whole, shuffled or added to the queue (SQ-125):
  [software/ui.md](software/ui.md), "Header of an opened list".
  The boot shows Melosik's logo and the light rises from dark to its last level (SQ-135):
  [software/system.md](software/system.md).
  Turned off in LMS, the player shows the Clock of the hour, and the light is kept for the next
  start (SQ-134): [software/ui.md](software/ui.md#standby).
  The image has a command that reads and sets the zone, the network time and the clock (SQ-138):
  [software/system.md](software/system.md#time).
  Settings is one scrolling list under four titles (SQ-140):
  [software/ui.md](software/ui.md#settings-screen).
  The spinners turn, and only while they are seen (SQ-132):
  [software/ui.md](software/ui.md#browse-screen).
  The app follows the state of its battery and tells its UI, which draws nothing of it yet (SQ-137):
  [software/architecture.md](software/architecture.md#battery).
  Settings has its About page, with the licences of what the app contains (SQ-141):
  [software/ui.md](software/ui.md#about).
  Off, a touch turns the player on; it turns itself off when nothing plays for 5 minutes (SQ-143).
  [software/ui.md](software/ui.md#turn-off-when-idle).
  A player that is off shows its own view, the menu turns it off and Settings holds the delay before
  it turns itself off (SQ-144): [software/ui.md](software/ui.md).
  The app reads and changes the zone, the network time and the clock of its device, and an alarm on
  the screen rings after such a change, but for the two rare cases named in
  [software/alarm.md](software/alarm.md#time-and-rtc) (SQ-139); its pages come with SQ-142:
  [software/architecture.md](software/architecture.md).
  The bridge drives no line into an amp without a supply (SQ-154), to prove on the bench:
  [src/bridge/README.md](../src/bridge/README.md).
  Each binary comes with the licence notices of its Rust libraries, made from `Cargo.lock` (SQ-153):
  [software/system.md](software/system.md).
  The menu of an item opens at once and asks LMS for the rest on "More…" only; a slow server is said
  and a list that ran out of time is asked again (SQ-131):
  [software/lms.md](software/lms.md#menu-of-an-item).
  The user's levels, the four modes of the night and the light that follows the room are in the
  engine (SQ-146), without a page yet: [software/config.md](software/config.md).
  The buttons and the encoder are read by the bridge and reach the app as a USB HID device
  (SQ-157, D-56); not run on a board yet: [hardware/controls.md](hardware/controls.md).
  The PC of the human verifies a pull request before the merge and GitHub runs the whole CI again
  on `main` (SQ-160, D-58): 8 minutes on the PC, 28 with the LMS bench:
  [rules/merge.md](rules/merge.md).
  The board image carries the firmware of the bridge and writes it at the start when it differs
  (SQ-158, D-57), proven on the board except a power cut during the writing:
  [software/system.md](software/system.md#bridge-firmware).
  An input unplugged and plugged back is heard again within about 2 s (SQ-161):
  [software/config.md](software/config.md).
  The battery is on the screen (SQ-148, D-53): icon by tens, percent or bar, low battery banner, day
  light capped at 50 % when it is low: [software/ui.md](software/ui.md).
  The menu is six tiles (SQ-149): the hour and the track in two large ones, the four others below:
  [software/ui.md](software/ui.md).
  Brightness and Night are set on the screen (SQ-147): two levels, the room light when there is a
  sensor, the hours or the mode, the theme: [software/ui.md](software/ui.md).
  Browse searches the library and the menus of LMS (SQ-121): a page with the last five searches, one
  row per category as its count comes: [software/ui.md](software/ui.md).
  The time zone, the network time and the clock are set from the screen (SQ-142), when the config
  gives a clock command: [software/ui.md](software/ui.md).
  The off view turns into the Clock and back (SQ-145): the time moves in five sizes, the cards rise,
  400 ms to wake and 250 ms to turn off: [software/ui.md](software/ui.md).
  A Wi-Fi that stays joined but no longer carries anything is joined again by itself (SQ-167): the
  gateway is asked every 10 s, and a silence of 30 to 45 s is enough. The cause of the silence, met
  four times on 2026-12-28, is not known yet.
  The board lets the address of a pulled cable go within five seconds, and keeps the logs of its
  last starts in `/data/log/` (SQ-173).
  Times are written in 24 h or in 12 h, and dates in four ways, at the choice of the user (SQ-150).
  A track that LMS cannot open is told on the screen, with its title (SQ-171).
  The volume knob turns the right way, one step a detent, by two keys of the config (SQ-179); its
  encoder and its push switch were checked on a PC.
  Wide screens are merged for the pages in use every day: ringing, snooze and off view (SQ-152),
  Now playing (SQ-174), lists, queue, alarms and sources (SQ-175), settings (SQ-176) and menu
  (SQ-177), night theme and alarm volume (SQ-196): [design/ui/SPEC-wide.md](design/ui/SPEC-wide.md).
  A version of the system that already worked is no longer rolled back when the sound card or the
  screen is missing (SQ-184).
  A group test that a stalled reference keeps from settling is told as host load (SQ-188).
  A sound card that goes away keeps the track instead of running through the queue; after ten
  seconds the music is paused and the screen says so (SQ-185, D-60).
  What LMS refuses is told: a list it could not get, a save during a scan, a default alarm volume;
  an edit cut by the network keeps the queue on screen (SQ-187).
  The last wide pages are merged: alarm editor (SQ-180), album grid and opened lists (SQ-181), menu
  of an item (SQ-182), keyboard and its pages (SQ-183). The wide form starts at 16:10.
  The knob sets the volume of a ring, never under 10 %; the built-in sound really rises for 20 s;
  an answer given to a late server or between two close alarms is not lost (SQ-186).
  `--metrics` writes one line per interval: rate in motion, drawing time, wait for the display,
  underruns, CPU and memory (SQ-190).
  The errors of the amp reach the log, a delay of the output can be set, and a repaired data
  partition is told on the Settings page (SQ-189).
  Two verifications on one computer no longer disturb each other, and the long bench run is tried
  again on a loaded host (SQ-195, P-15 and P-16).
  A flicked list stops when its page is left, nothing scrolls behind what covers a page (SQ-191).
  The group test of the LMS bench plays tracks long enough for LMS to fill the outputs, and a
  failed bench test keeps the log of the reference player (SQ-200).
  The board stays off Wi-Fi 6, whose frames silenced the network until a new join (SQ-168, D-63).
  A press of the knob plays or pauses, and a pause asked while the track loads holds (SQ-192).
  The board looks for a better access point when the signal is weak (SQ-199).
  The five-minute group test runs again when the reference player starved on a loaded host, never
  when Melosik did (SQ-201).
  The volume of the knob is heard at once, without waiting for LMS, and is sent to it as before
  (SQ-198): [software/lms.md](software/lms.md).
  The strip form 1280×400 has its canvas, its common parts, its Clock and its menu (SQ-197).
  The percentage of the battery follows a measured discharge curve (SQ-164).
  The volume comes back right after the bridge is plugged in again, and an alarm just after a notch
  for the music rings at its own level (SQ-213): [software/audio.md](software/audio.md).
  Six pages have their 1280×400 strip form, in one PR: Now playing with its queue (SQ-202), alarm
  ringing and snooze (SQ-203), lists (SQ-204), item menu and dialogs (SQ-205), keyboard (SQ-206),
  alarm editor (SQ-207).
  The glyphs leave the generated source of the interface (SQ-215): a build of the three targets
  holds 11 GB at worst, where the 16 GB of the machine of GitHub were not enough:
  [software/ui.md](software/ui.md#glyph-pixels).
  The 1280×400 strip has every page: albums (SQ-208), settings (SQ-209), night theme and alarm
  volume (SQ-210), battery at night (SQ-211), in one PR. A window of that shape gets the form by
  itself; it was never seen on a real panel: [software/ui.md](software/ui.md#strip-layout).
  The cells and the jack of the drawer are held by the shape of the parts (SQ-178): the drawer is
  being printed again; the rear cap of SQ-156 is printed and takes a notch cut by hand.
  The two checks that a slow machine turned red without a defect are corrected (SQ-216): the control
  of the group test is judged on the mean of 11 or 21 passes, against 1.5 ms:
  [software/tests.md](software/tests.md#control-run).
  An alarm is no longer left at the volume of the music by a sound card that refuses its volume, nor
  by a notch given just before it rings (SQ-217):
  [software/alarm.md](software/alarm.md#volume-of-a-ring).
  An alarm set "Once" that rang while the server was away is turned off there at its return, and the
  answer still owed to the server outlives a restart (SQ-218):
  [software/alarm.md](software/alarm.md#one-shot-alarm-rung-without-the-server).
  M4A files are finished (SQ-220): long ones have their waveform, a seek plays, and AAC tracks
  follow without a gap: [software/audio.md](software/audio.md).
  A freeze of the PC at the start of the group test runs it again instead of blaming Melosik
  (SQ-222): [software/tests.md](software/tests.md#group-offset).
  An alarm set "Once" rung early by a wrong clock rings again at its real time, one ring turns off
  every such alarm it covers, and a failed write of the alarm file is tried again (SQ-221):
  [software/alarm.md](software/alarm.md#time-and-rtc).
  The speaker is held by six steel screws M3 × 10 without a washer, each tried alone in its hole
  first (SQ-225): [hardware/enclosure-a.md](hardware/enclosure-a.md).
  The alarm editor sends back only what was changed on this device, and a station takes the name
  LMS gives it now (SQ-224): [software/alarm.md](software/alarm.md).
  The two front screws of the battery module enter from under the drawer (SQ-226);
  the drawer already printed is drilled for them:
  [hardware/enclosure-a.md](hardware/enclosure-a.md).
  The pages of the lists run beside the orders: a key no longer waits for a slow menu (SQ-228):
  [software/ui.md](software/ui.md).
  The parts under the top are described as they are mounted (SQ-227): the two button circuits, the
  ADDR pin of the light sensor on GND, the height left to set the inserts:
  [hardware/controls.md](hardware/controls.md).
  Every image carries the licences of all it holds, and one command gathers the sources to
  publish with it (SQ-229): [software/system.md](software/system.md).
  A version that was confirmed once is confirmed again a few seconds after it runs, instead of a
  minute after the start: three power cuts in that minute no longer bring an older version back
  (SQ-230, D-65). Not yet tried on the board.
  HE-AAC radios and files play with their treble, and in stereo for v2, decoded by our own copy of
  ruaac (SQ-223, D-66). The audio thread never works half a second without a wait any more.
  The built-in alarm sound gives way to a stream that ran dry and came back; without the server it
  goes on until the server is back (SQ-231).
  Pages slide (SQ-97): a page opened comes in from the right, Back sends it out, and the Queue is
  read ahead so that its rows are there at the first frame; its frame rate on the board is not
  measured: [software/ui.md](software/ui.md).
  The menu LMS gives an item is served to the UI (SQ-102), drawn by no screen yet: known actions,
  entries, queue commands: [software/lms.md](software/lms.md).
  The Settings and Language screens are merged (SQ-82): the waveform switch and the language
  apply at once and are kept in `settings.toml`, written 2 s after the last change and on a
  clean stop, tried again every 60 s when the disk refuses; a banner says when and why the
  changes are not kept. The rows of night theme, server, player and alarm volume are inert:
  [software/ui.md](software/ui.md), [software/config.md](software/config.md).
  The Alarms list is merged (SQ-67): one row per local alarm in time order, days read
  `Mon–Fri` or `Once`, the station name looked up from LMS once and kept in `alarms.toml`, so
  the list, the Clock card and the ringing header show it with LMS down; the switch sends the
  alarm with only `enabled` changed and follows the read-back; with the server unreachable a
  tap changes nothing; the 56 px times are a glyph subset (D-39):
  [software/ui.md](software/ui.md#alarms-screen).
  The alarm editor is merged (SQ-68): a row tap or "Add an alarm" opens it on the alarm's
  time and days (a new one at 07:00 Mon–Fri); ▲▼ step hours and minutes with no carry and
  repeat on a long press; OK sends the alarm with only its time and days changed, or adds one
  without a URL that plays the current playlist; with the server unreachable OK sends
  nothing; the 120 px digits are a glyph subset (D-39):
  [software/ui.md](software/ui.md#alarm-editor).
  The Browse data is merged (SQ-63): a model of the Browse levels with no Slint, read from LMS
  by pages of 100 entries around the visible window, one request at a time, stale answers
  dropped, rows a server did not serve shown "Unavailable"; no screen uses it yet:
  [software/ui.md](software/ui.md#browse-model).
  The Browse screen is merged (SQ-60): the menu entry and Now Playing's empty state open it;
  the LMS home and its levels as lists or grids of covers (the toggle kept for the session),
  rows read by pages around the view and thumbnails for the rows in view; a track tap plays
  and goes to Now Playing, a `do` runs on one tap; Loading, Empty, Error with Retry and the
  banners; the worst case of the cover paths is under 100 MiB, not yet checked on the board:
  [software/ui.md](software/ui.md).
  The Queue screen is merged (SQ-69): opened from Now Playing (back) or the menu (menu key),
  on the current track, rows read by pages with the window shared with Browse; a queue change
  reloads the rows in place, a track end moves the play mark without a request; a tap plays
  the track and goes to Now Playing. A hidden screen never asks for covers, and Browse asks
  a failed page again when the server is back: [software/ui.md](software/ui.md).
  Most SPEC gaps of these screens are closed (SQ-72, the rest is on the board): row rules in
  whole pixels at every size, two-line titles, a spinner while a Browse level loads, the
  grid/list button drawn, a banner of 4 s when a transport key fails, and "No network" worded
  for lists:
  [software/ui.md](software/ui.md).
  Now Playing draws the waveform of the track from 256 levels (SQ-80), tap to seek as on the
  bar. The app computes them (SQ-81): it downloads the track a second time from LMS, decodes it
  in a thread at nice 19 that waits while the player still fills its buffer or an alarm rings,
  and keeps them in `cache_dir/waveforms`. A radio keeps the plain bar; the switch of the
  Settings screen stops the computation too. Its cost on the board is not measured:
  [software/ui.md](software/ui.md).
  A decoder or a rate conversion that panics ends its track as a decode error, and a stuck
  start is cut (SQ-73): the audio thread goes on with the next track and the alarm:
  [software/audio.md](software/audio.md).
  The supervisor of the board reads a ready file instead of the log (SQ-75, `--ready-file`), and
  reboots the board when the app cannot be killed. If the eMMC hangs, that
  reboot ends in a hardware reset; a supervisor that dies comes back and takes the running app
  over (SQ-77):
  [software/system.md](software/system.md#pico-ultra-w-image).
  The equalizer and the limiter are merged (SQ-18): `[eq]` shapes the server stream and the
  local alarm; the board config sets the mandatory 60 Hz high-pass and a limiter at −9.5 dBFS,
  from the level measured on the AMP Pro (SQ-117):
  [software/audio.md](software/audio.md#equalization).
  Audio on the board is merged (SQ-5): the RP2040 bridge on the USB-A port in host mode
  (USB-C unplugged, or it takes the port), the card named `bridge` by a udev rule, the ALSA
  defaults on it; the board config plays to it with its `PCM` volume and closes the output
  after 5 s idle so the amp mutes; the image check proves the chain. The bridge and amp
  latency goes in LMS `playDelay` once measured:
  [software/audio.md](software/audio.md#amp-and-bridge).
  The bridge reports the amp state on a USB serial port (SQ-70): one line a second while the
  port is open, `d` dumps the amp registers, `c` clears the MA12070P error accumulator, `t`
  tells whether audio data reaches the amp, per channel (SQ-71, not tried on the bench yet);
  the board kernel has CDC ACM. It drives the booster, /ENABLE and /MUTE of the amp and cuts them
  on /ERROR (SQ-101, D-43), in the order of the Linux driver, and `bootsel` restarts it ready to
  flash, without the BOOT button (SQ-106); not run on a board yet:
  [src/bridge/README.md](../src/bridge/README.md#diagnostics).
  The board image is merged (SQ-4, D-34): Buildroot with the SDK's 5.10 kernel and U-Boot and
  a glibc toolchain, squashfs rootfs, ext4 `/data` checked at boot (repaired with `e2fsck -fy`
  when `-p` gives up, formatted only when no superblock is left, tmpfs as the last resort),
  A/B eMMC layout with slot A filled; `boot.img` 3.7 MiB, `rootfs.img` 17.2 MiB at SQ-4. It runs on
  the board since 2026-12-25, as built since SQ-119: [software/system.md](software/system.md#pico-ultra-w-image).
  A `/data` holding another filesystem is never formatted (SQ-56): BusyBox `blkid` runs
  before any repair, and a signature it knows (FAT, exFAT, NTFS, swap, LUKS…) puts a tmpfs
  on `/data` until the partition is reformatted by hand; unknown bytes and the head of an
  interrupted first format are formatted.
  The board controls and sensors are merged (SQ-17): buttons and encoder on the board, moved to the
  bridge since (SQ-157), the INA219 gauge and the BH1750 light sensor on I2C, the RTC set from NTP,
  and a U-Boot patch so a held knob click no longer stops the boot in download mode. Built
  and checked on the host only: [hardware/controls.md](hardware/controls.md).
  The app confirms its slot (SQ-53): once it is running and healthy (io, alarm, first frame or
  headless, audio opened, the configured screen drawing) and holds so for a minute, or for 5 s at
  least when that version was confirmed before (SQ-230), `system.healthy_command` runs, three
  tries at most, with no shell; `supervise` takes the app as ready on its `running` milestone, so
  the local alarm never waits for audio or LMS:
  [software/architecture.md](software/architecture.md).
  A/B updates are merged (SQ-9, D-37): RAUC 1.15 with the try counter in a redundant U-Boot
  environment, signed bundles built by `bin/build` with a development key kept in the
  scratch, an update service that streams a strictly newer bundle from the configured HTTPS
  URL once the booted slot is confirmed and never reboots by itself, and `/data` kept across
  updates with a versioned migration hook; `rootfs.img` is 25.5 MiB with the update stack.
  Built and checked on the host only:
  [software/system.md](software/system.md#ab-update).
  The hardware watchdog is armed (SQ-57): BusyBox `watchdog` feeds the RV1106 watchdog from
  the first init script, every 5 s for a 22 s period, so a hung kernel resets the board and
  the reset counts as a boot try of the slot; the app does not feed it, a blocked shutdown
  ends in a reset, and `poweroff` restarts the board about 22 s later. Built and checked on
  the host only: [software/system.md](software/system.md#hardware-watchdog).
- Amp decided on 2026-12-19 (D-28): the AMP Pro first, the Amp4 tried when it arrives, on
  the battery down to 9 V. The RGB screen takes the I2S0 pins of the Pico Ultra W, so the
  audio leaves the board over USB to an RP2040 bridge that drives the amp (D-30): a Pico on
  the bench, an AYWHP RP2040-Zero in the enclosure; firmware in Rust on embassy (D-33), merged
  (SQ-42); board side in SQ-5. The bridge is a small board plugged on the AMP Pro, which also drives
  /ENABLE, /MUTE and the booster (D-43, D-44, SQ-100): built by hand on a prototyping board, I2S on
  GP1 to GP3 (SQ-117), [hw/bridge-board/README.md](../hw/bridge-board/README.md). It plays at 48 and
  44.1 kHz since 2026-12-24, from a desktop.
- The app and the bridge firmware support the Amp4 (level, mute on GP12), never tried with sound on
  an Amp4; the human's readings on its pins 2, 1 and 7 are in [hardware/audio.md](hardware/audio.md).
- Project renamed Melosik, published at github.com/raoulh/melosik (D-19); English language
  (D-20); license GPL-3.0-or-later (D-21). Docs, task files, skills and `bin/` are
  translated, and so are the concept page, the mockups and the drawing generator
  (`hw/enclosure-a/`, SQ-24). On screen, English is the default with a complete French
  translation (D-29); the mockups and the concept images are in English, French on the
  screens that show the translation (SQ-43).

## Waiting on the human
- Next radio, SQ-232 to SQ-236 merged, nothing of it tried. The boards are ordered and paid at JLCPCB
  since 2027-01-02, 172.50 EUR ([what was ordered](hardware/bom.md#order-of-2027-01-02-jlcpcb)): 10 bridge
  boards assembled, 15 Standby and 15 Snooze bare. Nothing is received and no board was ever powered.
  To order: the 40-pin sockets, LCSC C22373925, one per bridge board. At reception: solder one socket,
  one Standby and one Snooze board, make their checks
  ([bridge](../hw/pcb/bridge/README.md#first-power-up-in-order),
  [Standby](../hw/pcb/standby/README.md#to-check), [Snooze](../hw/pcb/snooze/README.md#to-check)),
  then the [first power-up](../src/bridge/README.md#first-power-up-of-an-amp4) and the colours of the
  light. To measure: for the mains drawer the jack, its adapter and the rest of
  [SQ-233](tasks/SQ-233.md#closing).
- Not yet: the mains drawer printed before its measurements; a body without Snooze printed before
  SQ-240 and point 1 of [SQ-245](tasks/SQ-245.md); a speaker connected before the first power-up
  has passed.
- SQ-4: the image runs on the board; left in `scratch/SQ-4/notes.md`: power cuts, damaged `/data`, boot
  time, on the image now on the board. The player protocols below can be run.
- SQ-14: most parts in hand, the AMP Pro and an Amp4 included (D-28); note what
  was bought and what is missing in `scratch/SQ-14/commande.md`.
- SQ-15: measure the parts in hand into `scratch/SQ-15/mesures.md`; hw-designer carries them
  into `hw/enclosure-a/dims.py`.
- SQ-29: basic player merged; on-board protocol in `scratch/SQ-29/notes.md` (55 steps,
  includes those of SQ-27 and SQ-28), once the board image (SQ-4) and the amp (SQ-5) exist.
- SQ-87: the steps of `scratch/SQ-87/notes.md`, 17 and 18 first (an alarm deleted while it rings
  or is snoozed stays silent), then the swipe on the real panel.
- SQ-84: the steps of `scratch/SQ-84/notes.md`, once the light sensor is wired: lux readings
  first (they set `dark_lux` and `light_lux`), then the lowest comfortable level, an alarm in the
  dark, the CPU use at night.
- SQ-81: the steps of `scratch/SQ-81/notes.md`, B2, B3, B4, B8 and B9 first: time and CPU of an
  analysis, no gap in the sound, fps of a list meanwhile, an alarm on time, a mains cut. Its
  steps 13 to 16 are the legibility, fps and CPU steps of SQ-80.
- SQ-99 (merged): enclosure A, Hublot form and finish chosen (D-45, D-46); print the test pieces
  of `scratch/SQ-99/essais.md`, black and screen files first, and send the measures back.
- SQ-94: the 19 steps of `scratch/SQ-94/notes.md` (banner at pause and with the knob, Back from
  every screen, place kept in a long list).
- SQ-96: the steps of `scratch/SQ-96/notes.md` (frame rate of the fade, then the real app while a
  FLAC plays, memory over 20 tracks), and whether it looks right.
- SQ-89: the 28 steps of `scratch/SQ-89/notes.md` (switch turned off and on in LMS, without LMS, RTC
  wake, during a ring, power cut).
- SQ-83: the steps of `scratch/SQ-83/notes.md` (an alarm at its own volume, one at the default,
  with LMS then without network).
- SQ-91: part 1 of `scratch/SQ-91/notes.md` (two networks joined by hand and their addresses,
  short drops during a stream, channels and country of the driver, cable in and out).
- SQ-107: `scratch/SQ-107/notes.md` (knob at both ends, network cut while turning, mute, night),
  with a very quiet track.
- SQ-108: `scratch/SQ-108/notes.md`, from the serial console (programs killed, stop and start,
  damaged configuration, power cut during a join).
- SQ-90: `scratch/SQ-90/notes.md` (typing speed and missed keys first, then the knob, the name in LMS
  and after a restart).
- SQ-93: the 15 steps of `scratch/SQ-93/notes.md` (preview of the night themes; the last one in a dark
  room decides the dark red).
- SQ-110, SQ-111 (merged): the CAD has the Hublot form and the choices of D-47, and every part is
  printed. Buy the feet, the USB cable and its tie ([hardware/bom.md](hardware/bom.md)); measure the
  depth of the passive radiator before the back of the chamber is closed.
- SQ-88: the 43 steps of `scratch/SQ-88/notes.md` (sources, built-in sound without the network, Stop
  and Snooze, slow server, sync group).
- SQ-95: the 12 steps of `scratch/SQ-95/notes.md` (press feedback, the 100 ms delay, night screens,
  keyboard).
- SQ-112: the steps of `scratch/SQ-112/notes.md` (time kept without power, power cut during a ring
  and a snooze, Stop with the Wi-Fi cut).
- SQ-85: the 38 steps of `scratch/SQ-85/notes.md` (no server, address typed, change between two real
  servers, alarm rung during the change).
- SQ-103: the steps of `scratch/SQ-103/notes.md`, the hold time first, then the bench scene `sheet`.
- SQ-116: the amp is not connected to the battery before the parts are bought, the sizes read
  (`scratch/SQ-116/notes.md`) and the checks of
  [hardware/power.md](hardware/power.md#checks-before-the-first-power-up-on-battery) done.
- SQ-92: the steps of `scratch/SQ-92/notes.md` (join, wrong password, forget, first start), after
  part 1 of `scratch/SQ-91/notes.md`.
- SQ-113: the steps of `scratch/SQ-113/notes.md` with two servers (the usual one stopped, an alarm
  rings, Stop, its return).
- SQ-119: with the bridge unplugged (3.3), and `aplay` on the default device again (3.2); the rest
  of `scratch/SQ-119/notes.md` passed.
- SQ-104: the steps of `scratch/SQ-104/notes.md`, the move mode first.
- SQ-126: measure the glass of the screen and lay it in the face (`scratch/SQ-126/notes.md`).
- SQ-115: the steps of `scratch/SQ-115/notes.md`, the hold and the night key first.
- SQ-122: the steps of `scratch/SQ-122/notes.md`, with SQ-128 in the image: natural changes of track.
- SQ-129: the steps of `scratch/SQ-129/notes.md`; its kernel is in the image on the board.
- SQ-128: the steps of `scratch/SQ-128/notes.md`, with SQ-122 in the image: tearing, sound in slides.
- SQ-123: the steps of `scratch/SQ-123/notes.md`: the banner by day, at night and over an alarm.
- SQ-105: the steps of `scratch/SQ-105/notes.md`: a new name, the same name again, a long one.
- SQ-124: the steps of `scratch/SQ-124/notes.md`: pill, sheet, queue keys, "Playlist saved".
- SQ-130: say yes to a real update of the board, then the steps of `scratch/SQ-130/notes.md`.
- SQ-125: the steps of `scratch/SQ-125/notes.md`: header of a list, play all, shuffle, add to end.
- SQ-135: the steps of `scratch/SQ-135/notes.md`: logo, dark start, rise of the light, way back.
- SQ-134: the steps of `scratch/SQ-134/notes.md`: power from LMS by day and by night, button,
  alarm in standby, level of the light kept across a restart.
- SQ-138: the steps of `scratch/SQ-138/notes.md`: zone, network time off, time set by hand, restart,
  then the RTC without power.
- SQ-140: the steps of `scratch/SQ-140/notes.md`: scroll of the settings, press, network row absent.
- SQ-132: the steps of `scratch/SQ-132/notes.md`: a list that loads slowly, spinner and slides.
- SQ-137: the steps of `scratch/SQ-137/notes.md`: charger unplugged and plugged, module removed,
  loud music on battery.
- SQ-141: the steps of `scratch/SQ-141/notes.md`: About, QR code, long licence texts.
- SQ-143: the steps of `scratch/SQ-143/notes.md`: touch while off, turn-off after the delay, alarm.
- SQ-144: the off view at night and the delay (`scratch/SQ-144/notes.md`).
- SQ-139: the steps of `scratch/SQ-139/notes.md`: zone, clock moved past an alarm and back.
- SQ-154: flash the bridge, then "Supplies in any order" of
  [src/bridge/README.md](../src/bridge/README.md), before the radio is closed.
- SQ-118: the drawer: dry fit, then the assembly of `scratch/SQ-118/montage-tiroir.md`; cells in and
  BOOT pressed before the UPS module goes in.
- SQ-131: the steps of `scratch/SQ-131/notes.md`; "More…" once only, it may freeze LMS for a
  minute.
- SQ-157: solder the header (`scratch/SQ-157/header.md`), then the PC protocol of
  [src/bridge/README.md](../src/bridge/README.md) and the board steps of `scratch/SQ-157/notes.md`.
- SQ-158: the power cut during the writing and the bridge unplugged at start, before the drawer is
  closed for good.
- SQ-148: the low battery banner, at the end of the discharge that SQ-164 needs.
- SQ-142: zone, network time and clock set from the screen, steps of `scratch/SQ-142/notes.md`.
- SQ-145: the wake by eye and by the bench scene `power`, steps of `scratch/SQ-145/notes.md`.
- SQ-170: the new speaker ring printed and put on the speaker, steps of `scratch/SQ-170/notes.md`.
- SQ-167: the steps of `scratch/SQ-167/notes.md`: an artificial silence, the router off for five
  minutes, the cable unplugged with a radio playing, the CPU taken by the supervisor.
- SQ-173: the steps of `scratch/SQ-173/notes.md`: the cable pulled and plugged with a radio
  playing, the logs read after a restart and after a power cut.
- SQ-150: the short protocol of `scratch/SQ-150/notes.md`: 12 h then 24 h, one date format, an alarm
  set in 12 h, the settings kept across a restart.
- SQ-171: `scratch/SQ-171/notes.md`: a deleted file in a queue, the message read on the screen.
- SQ-179: the steps of `scratch/SQ-179/notes.md`: one detent, ten each way, a fast turn, the bridge
  unplugged and plugged again.
- SQ-184: the steps of `scratch/SQ-184/notes.md`: a start with the bridge, one without it, the
  record read back.
- SQ-185: the trials of `scratch/SQ-185/notes.md`: the bridge unplugged during a track, at rest,
  at the start, with an alarm and in a group.
- SQ-187: the trials of `scratch/SQ-187/notes.md`.
- SQ-186: the trials of `scratch/SQ-186/notes.md`, knob at 0 during a snooze first.
- SQ-190: the trial of `scratch/SQ-190/notes.md`, with an image that contains it.
- SQ-189: the trial of `scratch/SQ-189/notes.md`, with an image that contains it.
- SQ-192: the trials of `scratch/SQ-192/notes.md`, with an image that contains it.
- SQ-198: the trials of `scratch/SQ-198/notes.md`, with an image that contains it.
- SQ-164: loud music on battery and starts on mains, `scratch/SQ-164/notes.md`, with an image that
  contains it.
- SQ-213: the trials of `scratch/SQ-213/notes.md`, with an image that contains it.
- SQ-178: assemble the new drawer, `scratch/SQ-118/montage-tiroir.md`.
- SQ-217: the trials of `scratch/SQ-217/notes.md`, with an image that contains it.
- SQ-218: the trial of `scratch/SQ-218/notes.md`, with an image that contains it and the test LMS.
- SQ-221: the trial of `scratch/SQ-221/notes.md`, with an image that contains it and the test LMS.
- SQ-228: the trial of `scratch/SQ-228/notes.md` (4 min), with an image that contains it.
- SQ-230: the trial of `scratch/SQ-230/notes.md`, with an image that contains it.
- SQ-223: the trial of `scratch/SQ-223/notes.md`, with an image that contains it.
- SQ-97: the steps of `scratch/SQ-97/notes.md` (bench idle and with a FLAC, then the ten steps in
  the app, no underrun). Its figures decide whether the levels of Browse slide too.
- SQ-82: the 17 steps of `scratch/SQ-82/notes.md` (language and waveform kept across a mains
  cut, a full or read-only `/data`, a language change while a FLAC plays).
- SQ-78: the 21 steps of `scratch/SQ-78/notes.md` (alarm followed from another controller,
  LMS and Wi-Fi cuts, clock skew, power cut), LMS 9.1.2 and a second controller at hand.
- SQ-8: local alarm merged; on-board protocol in `scratch/SQ-8/notes.md` (21 cases), once
  the board image (SQ-4), the amp (SQ-5) and the controls (SQ-17) exist. Merged before the
  test with the human's approval.
- SQ-31: gapless and replay gain merged; on-board protocol in `scratch/SQ-31/notes.md`
  (13 steps), once the board image (SQ-4) and the amp (SQ-5) exist. Merged before the test
  with the human's approval.
- SQ-34: radios merged; on-board checks in `scratch/SQ-34/notes.md` (8 checks), once the
  board image (SQ-4) exists.
- SQ-35: AAC, ALAC and Ogg Vorbis merged; on-board protocol in `scratch/SQ-35/notes.md`
  (A1 to A11 and N3, B1 to B7, cases 8 to 18), once the board image (SQ-4) and the amp (SQ-5)
  exist.
- SQ-32: fades and crossfade merged; on-board protocol in `scratch/SQ-32/notes.md`
  (26 cases), once the board image (SQ-4) and the amp (SQ-5) exist.
- SQ-33: rate conversion and `-C` merged; on-board protocol in `scratch/SQ-33/notes.md`
  (cases A to F), once the board image (SQ-4) and the amp (SQ-5) exist. Conversion CPU and
  alarm-sound load first measured on the stock image on 2026-12-18.
- SQ-36: Opus merged; on-board protocol in `scratch/SQ-36/notes.md` (19 steps), once the
  board image (SQ-4) and the amp (SQ-5) exist.
- SQ-37: group sync part 1 merged; on-board protocol in `scratch/SQ-37/notes.md` (S1 to S10,
  P1 to P8), once the board image (SQ-4) and the amp (SQ-5) exist.
- SQ-38: group sync elapsed fixes merged; on-board protocol in `scratch/SQ-38/notes.md` (E1,
  E1b, E2 to E6, B3), once the board image (SQ-4) and the amp (SQ-5) exist.
- SQ-40: group offset merged; on-board protocol in `scratch/SQ-40/notes.md` (G1 to G4, O1,
  C1, D1, D1b, D2, D3). G4, C1, D2 and D3 run now with the board kit; the others once the
  board image (SQ-4) and the amp (SQ-5) exist.
- SQ-46: accurate play points merged; on-board protocol in `scratch/SQ-46/notes.md` (R0 to
  R11). R0, R3, R5 and R6 run with the board kit; the others once the board image (SQ-4)
  and the amp (SQ-5) exist.
- SQ-47: the UI in the binary merged; on-board protocol in `scratch/SQ-47/notes.md` (steps
  1 to 10) once the board image (SQ-4) is flashed.
- SQ-17: board controls merged; on-board protocol in `scratch/SQ-17/notes.md` once the board
  image (SQ-4) is flashed, wiring checks first (R10 removed, UPS I2C at 3.3 V, no RTC cell
  until its type is known); the BH1750 module (GY-302, €2.40) is approved, to order.
- SQ-52: the Next alarm card merged; on-board check in `scratch/SQ-52/notes.md` (steps 1 to
  9) once the board image (SQ-4) is flashed.
- SQ-9: A/B updates merged; build the image from `main`, flash the full set (`env.img`
  changed layout), then the on-board protocol in `scratch/SQ-9/notes.md` (sections 0 to 7,
  with 5b: update A to B, broken bundle back to A, older bundle refused, power cuts).
- SQ-53: slot confirmation merged; on-board protocol in `scratch/SQ-53/notes.md` (cases 1
  to 9), on the same image as SQ-9's protocol.
- SQ-57: hardware watchdog merged; on-board protocol in `scratch/SQ-57/notes.md` (sections 1
  to 8), on the same image as SQ-9's protocol.
- SQ-51: art thread merged; on-board protocol in `scratch/SQ-51/notes.md` (steps 1 to 13) once
  the board image (SQ-4) is flashed: fps while a cover is prepared, memory per cover type,
  hostile covers.
- SQ-48: LMS controller and covers merged; on-board protocol in `scratch/SQ-48/notes.md`
  (steps 1 to 13) once the board image (SQ-4) is flashed: cover of the playing track, server
  cut and return, network cut and return, local alarm without the server.
- SQ-58: on-board steps in `scratch/SQ-58/notes.md` (server by host name, Wi-Fi link down
  and back, access point off), with SQ-48's protocol.
- SQ-59: on-board steps in `scratch/SQ-59/notes.md`: the menu from each page, back, the knob
  over the menu, CPU with the menu open, smoothness with the SQ-3 protocol.
- SQ-62: on-board steps in `scratch/SQ-62/notes.md`: each transport key, tap-to-LMS time, CPU
  and fps while tapping, a frozen LMS, a full queue, Retry.
- SQ-56: `/data` guard merged; on-board protocol in `scratch/SQ-56/notes.md`, step 0 at the
  first flash over the Luckfox image, then steps 1 to 14.
- SQ-66: on-board steps in `scratch/SQ-66/notes.md`: rings with and without LMS or Wi-Fi,
  Snooze and Stop on screen and from the standby button, touches while ringing, mains cut
  and RAUC rollback with `alarms.toml`, the 48 px glyphs on the panel.
- SQ-67: on-board steps 1 to 12 in `scratch/SQ-67/notes.md` and the 11 board checks in
  [tasks/SQ-67.md](tasks/SQ-67.md#notes-at-merge): switches seen on LMS, LMS stopped, no
  write to `alarms.toml` at boot, a toggle during the first sync, smoothness with six alarms.
- SQ-68: on-board steps 1 to 8 in `scratch/SQ-68/notes.md` and the 9 board checks in
  [tasks/SQ-68.md](tasks/SQ-68.md#notes-at-merge): an alarm added and edited seen on LMS,
  ringing at the new time without network, a held ▲ for 5 s, slide-off and touch cancel,
  LMS stopped while editing.
- SQ-60: the 8 board checks in [tasks/SQ-60.md](tasks/SQ-60.md#notes-at-merge), steps in
  `scratch/SQ-60/notes.md`: fling fps in the first and last screens, peak RSS against the
  100 MiB worst case, a held row across a page and across back, prefetch stopped on leaving,
  LMS restart and network drop. To confirm: the list / grid toggle kept for the session only,
  a `do` row run on one tap.
- SQ-69: the 10 board checks in [tasks/SQ-69.md](tasks/SQ-69.md#notes-at-merge), steps in
  `scratch/SQ-69/notes.md`: open on the current track, fling fps, queue changed from the web
  interface, a held row across a change, LMS restart and Wi-Fi blips with covers, RSS.
- SQ-72: the 3 board checks in [tasks/SQ-72.md](tasks/SQ-72.md#notes-at-merge), steps in
  `scratch/SQ-72/notes.md`: CPU and fps with the Browse spinner, a transport key with LMS
  stopped, rules and titles by eye.
- SQ-76: with the steps of SQ-60 and SQ-69, the last rows of Browse and the Queue reached with the
  network cut.
- SQ-79: parts A to D of `scratch/SQ-79/notes.md` (memory while scrolling a covers grid with
  track skips, nearly full data partition, passing failures, cost of the writes) and the board
  points at the end of `scratch/SQ-79/review-emb-0b30f00.md`.
- SQ-80: step 5 of `scratch/SQ-80/notes.md`: the plain bar as before, a tap seeks. Its steps 1
  to 4 are done with SQ-81.
- SQ-73: the board checks in [tasks/SQ-73.md](tasks/SQ-73.md#notes-at-merge), steps in
  `scratch/SQ-73/notes.md`: bridge plugged late, time to the armed watchdog, CPU before and
  after, a spinning audio thread, limits of the child, a corrupt radio, an alarm meanwhile.
- SQ-74: steps 1 to 5 of `scratch/SQ-74/notes.md`: time to `running`, start blocked before and
  after the config is read, an alarm due meanwhile.
- SQ-75: steps 1 to 4 of `scratch/SQ-75/notes.md`: normal start, `log.level` at `error`, an app
  held, an app that cannot be killed (reboot at 5 minutes of uptime).
- SQ-77: sections 1 to 9 of `scratch/SQ-77/notes.md`: supervisor killed while an alarm rings, stop
  and start, an app that cannot be killed with a `sync` that hangs, length of a shutdown.
- SQ-5: the 10 board checks in [tasks/SQ-5.md](tasks/SQ-5.md#notes-at-merge), steps in
  `scratch/SQ-5/notes.md`: host mode and card, both channels, 30 minutes per rate, volume,
  pops and pause, replug, 9 V, the app, output delay, power order. USB-C unplugged.
- SQ-70: the 8 board checks in [tasks/SQ-70.md](tasks/SQ-70.md#notes-at-merge), steps in
  `scratch/SQ-70/notes.md`, from a desktop: enumeration, status line, 30 minutes per rate with
  the port open, port opened and closed mid-play, `d` and `c`, PVDD cut, port left unread.
- SQ-71: the board checks in [tasks/SQ-71.md](tasks/SQ-71.md#notes-at-merge), steps in
  `scratch/SQ-71/notes.md`, /MUTE before `t`.
- SQ-42, SQ-100, SQ-117: the bridge board plays through the AMP Pro (2026-12-24), records in
  `scratch/SQ-42/bench-2026-12-24/findings.md`. Left: the sounds of switching on
  and off, the latency, the board checks in [tasks/SQ-42.md](tasks/SQ-42.md#notes-at-merge). Power
  order: the amp first, then the USB of the bridge; to switch off, the USB first. An image built
  before SQ-117 must not run on this board.
- SQ-101: the levels of the lines on the header, steps 5 to 11 of `scratch/SQ-101/notes.md`. Then
  SQ-106: `scratch/SQ-106/notes.md` (restart in BOOTSEL while a sound plays).
- SQ-11: impedance measurement in
  [hardware/audio.md](hardware/audio.md#measuring-the-tuning-without-a-microphone), once the
  chamber is printed and closed. Stay under 12 W with the filter running, and under 3.8 W, about
  3.9 V RMS at the speaker, for any sound that does not go through the app's `[eq]`.
- SQ-18: the 8 steps of `scratch/SQ-18/notes.md`, once the amp bench plays. First, before any
  listening, the voltage at full scale of each amp: a 1 kHz tone at −30 dBFS, stop above 0.73 V.

## In progress
- SQ-21 (squeezelite parity) is split into SQ-30 to SQ-41, all merged: the bench captures the
  reference squeezelite at a forced rate, finds the PCM offset between two captures, and
  serves a fake radio (LMS probes the URL, then Melosik streams it itself); tracks play
  without a gap and with their replay gain; radios send their titles; AAC, ALAC, Vorbis and
  Opus play natively; LMS fades and crossfades are played; the rates the output lacks are
  converted; a sync group's timed commands are played, its reported elapsed never goes back
  and follows a drifting output; the bench captures are stamped on one clock and the group
  offset is measured; LMS takes a play point from each STAT (SQ-46). On 2026-12-28 the human heard
  the board, on Wi-Fi and battery, in sync with a squeezelite zone. SQ-49 follows: the pause
  accounting at a group resume, after board measurements.
- The remaining UI screens are mocked up (SQ-16): no server found, alarm volume, deletion and
  source, language. Their code is split in SQ-82 to SQ-88. Round 6 (SQ-86) drew the on-screen
  keyboard, the server, the player name, the network and the night theme preview: SQ-85 and
  SQ-90 to SQ-93.
- The human tried the UI on 2026-12-23: SQ-95 (press feedback), SQ-96 (soft track change) and
  SQ-97 (page slides, queue preloaded) come from there and are merged. Round 7
  (SQ-98) drew the menu of an item and the management of the queue, asked the same day: SQ-102
  (merged) to SQ-105. Round 8 (SQ-114), chosen on 2026-12-24, drew Stop during a snooze, "Current
  playlist" among the sources and the alarms of an absent server: SQ-115 and SQ-113.
  Rounds 9 and 10 (SQ-120), chosen on 2026-12-25 after the first use on the board, drew the volume
  banner, repeat and shuffle, the header of an opened list and the search: SQ-123, SQ-124, SQ-125 and
  SQ-121, in that order. Rounds 11, 13 and 14 (SQ-133), chosen on 2026-12-26, drew
  the grouped settings, brightness, night, date and time, About, the battery and the off view.
  Rounds 12, 15, 17 and 18 (SQ-136), chosen the same day, drew every page on a wide screen and the
  full-screen menu again, wide and square. Rounds 19 and 20 (SQ-193, SQ-194), chosen on 2026-12-29,
  drew the night theme and the alarm volume on a wide screen, and the app on a 1280×400 strip.

## Next launchable tasks
- Code, next: nothing is started. The opening of the AAC decoder is to be measured on the board
  (SQ-223), then the image `0.2854.0` (start, memory, frame rate) against `0.2514.0`. The guards
  of a gathered branch are SQ-247. The light sensor works on the bench and its
  hand test is to come (SQ-172). The cells of the battery module are held by the acrylic plate
  delivered with it, as the human asked, and the 12.6 V jack by a slide (SQ-178): to be assembled.
- Wide screens: every page of [SPEC-wide.md](design/ui/SPEC-wide.md) and of the 1280×400 strip of
  [SPEC-strip.md](design/ui/SPEC-strip.md) is done. The wide Clock (SQ-151) was validated by the
  human on the PC on 2026-12-28; the other pages are to be seen there, the strip included.
  SQ-49 and the SQ-5 follow-ups wait for board measurements.
- Hardware and design: the human refused the look of enclosure A on 2026-12-23 (too square,
  visible screws, proud speaker guard) and chose the Hublot form (D-45) and its finish (D-46).
  The CAD carries it (SQ-110, SQ-111, SQ-118) and its parts are printed; the assembly comes next.
  SQ-12 is launchable.
- Circuit boards: `bin/build <worktree> --target pcb` exports the files to order, and
  `bin/test <worktree> hw_pcb` checks them (P-20). SQ-238, what that check left over, is launchable.
- Next radio: SQ-248 (measures of the Amp4) is merged and the boards are ordered (SQ-251). SQ-240
  (slot of the light sensor), [SQ-244](tasks/SQ-244.md) (bridge) and [SQ-245](tasks/SQ-245.md)
  (checks) follow.
- Tooling, in this order: [SQ-249](tasks/SQ-249.md) (room on the disk) is pushed, its PR to open, then
  [SQ-243](tasks/SQ-243.md) (older holes of the guard), [SQ-246](tasks/SQ-246.md) (small
  corrections) and [SQ-247](tasks/SQ-247.md) (guards of a gathered branch).

## Watch points
- Agents have no access to the physical board: any test on hardware is a protocol handed back to the human (⏸).
- Remote repository `origin` on GitHub, CI merged (SQ-23): GitHub Actions runs `bin/verify` and
  the LMS bench on every PR and every push to `main`. `main` moves only through a PR with a
  green CI, merged by the session with `gh pr merge --merge`, board
  commits included (D-32); the session pushes
  the `sq-*` branches without asking. Force push, tags and other branches need the human.
- `docs/concept/index.html`: generated `plan-a` blocks, page published only on request.
- The repository uses SHA-256 object IDs: git in a container must support them, and tools
  reading git metadata through libgit2 may not.
