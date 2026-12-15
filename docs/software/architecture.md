# Software architecture

The requirements are decided (D-14 to D-18 in [../DECISIONS.md](../DECISIONS.md)). The
structure below is proposed: task SQ-1 decides it and makes it the contract. After SQ-1, this
document becomes the reference.

## Requirements (decided)

- **Rust** for the whole app (D-14).
- **Portable**: the app runs on any Linux, board or desktop, with no Rockchip-specific code.
  Anything specific to a board goes through a config file and command-line options:
  button GPIOs, input devices, backlight, sensors, RTC, audio output (D-15).
- **Adaptable**: the UI adapts to the screen size and shape. 720×720 comes first; the
  1280×400 strip of enclosure B and other formats will come later (D-16).
- **Replaces squeezelite and Jive**: one app that is both an LMS player and a controller with
  a screen, like SqueezePlay on the Squeezebox Radio (D-17).
- **Tested in CI**: all code, with measured and blocking coverage (D-18).

## Hardware constraints

- RV1106G3: a single Cortex-A7 core at 1.2 GHz for the UI, audio decoding, equalization and
  network. 256 MB of built-in DDR3. No GPU: the UI is rendered by the CPU.
- RK3506B (target): three A7 cores, 512 MB. The same binary, recompiled, must run on it.
- Audio comes before the UI: a sound dropout is worse than a lost frame.
- Fast boot: the clock shows within a few seconds (2 to 5 s estimated, not measured).
- Read-only rootfs; changeable state lives on a data partition.
- The alarm sounds even if the server or the network does not answer, and during a power
  cut (3S battery).

## One app, two roles

| Role | Replaces | Contents |
|---|---|---|
| Player | squeezelite | SlimProto to LMS (TCP 3483), HTTP stream, decoding, buffer, ALSA output, volume, group sync, gapless |
| Controller | Jive / SqueezePlay | Cometd and JSON-RPC (HTTP 9000), SlimBrowse menus, cover art, Slint UI, physical controls, alarms |

- As on the Radio, the controller does not drive the local player directly: it sends its
  commands to LMS, which drives the player over SlimProto. The server stays the source of
  truth, and the other remotes stay up to date.
- One exception: the local alarm sound, when the server does not answer. It goes through the
  same audio engine, with a local source (embedded file) instead of the server stream.
- Headless mode (proposed): a command-line option turns off the UI. The app then replaces
  squeezelite alone, on a desktop or a server.

Processes of the image: the app, `rauc`, and maybe an alarm daemon (option B below). Neither
squeezelite nor CamillaDSP.

## Proposed crate split

A Cargo workspace in `src/app/`. The logic crates do no input/output: network, audio and
hardware sit at the edges, behind traits, which makes them testable without a board.

| Crate (proposed name) | Role | Input/output |
|---|---|---|
| `melosik-config` | config file, command-line options, defaults, validation | file read |
| `slimproto` | player protocol messages, binary encoding, state machine | none |
| `melosik-player` | streaming, decoding, buffer, clock and sync, volume, audio output | output behind a trait: ALSA, memory, file |
| `lms-client` | Cometd, JSON-RPC, SlimBrowse, discovery, cover art | HTTP, UDP |
| `melosik-hal` | controls, backlight, light, gauge, RTC | thin Linux adapters, fakes for tests |
| `melosik-alarm` | local alarms, catch-up, fallback alarm sound | injected clock |
| `melosik-ui` | theme, Slint components and layouts, models exposed to the UI | none |
| `melosik` (binary) | assembly, threads, logging | — |

## Hardware configuration (proposed)

- Two levels:
  - the board config, read-only, shipped with the image (`/etc/melosik/`) or written by the
    user on a desktop (`$XDG_CONFIG_HOME/melosik/`);
  - the settings changeable from the UI, on the data partition or in `$XDG_DATA_HOME`.
- Command-line options override the file, and `--config` points to another file. Reusing the
  squeezelite options that mean the same thing (name, MAC, server, output) would make the
  replacement easier. To be decided in SQ-1.
- A missing section disables the feature: without a gauge, no battery indicator; without a
  sensor, night mode follows the time; without an alarm RTC, the local alarm sounds only if
  the app is running. A malformed config stops the app with a message that names the key. A
  missing device disables its feature and logs it.
- Each physical control accepts two sources:
  - an evdev device, if a kernel driver (gpio-keys, rotary-encoder) or a keyboard provides
    it;
  - a GPIO line read through the kernel character interface, with debouncing and encoder
    decoding in the app.
- On a desktop, keyboard and mouse replace the controls; the keys are configurable.

Example of the shape, to be fixed by SQ-1 and SQ-22; the board values come from SQ-17:

```toml
[display]
backend = "linuxkms"            # "winit" on a desktop; absent: Slint's default choice
diagonal_mm = 101               # used to compute the scale

[audio]
output = "default"              # ALSA device name

[inputs.snooze]
source = "gpio"
chip = "<gpiochip>"
line = 0                        # to be read off by SQ-17
active_low = true

[inputs.volume]
source = "evdev"
device = "/dev/input/by-path/<…>"

[battery]
source = "hwmon"
path = "/sys/class/hwmon/<…>"
```

## Adaptable UI (D-16)

- The models (now playing, menus, queue, alarms, settings) do not know the screen size. Only
  the Slint layouts do.
- The SPEC tokens (target 88, body 28, clock 200…) are defined for the 4″ 720×720 screen.
  They are multiplied by a scale computed at launch. Proposed: the scale comes from the
  screen density (diagonal from the config), so a touch target keeps the same size under the
  finger. Without a diagonal, it comes from the short side relative to 720. Slint works in
  logical pixels with a window scale factor, which can serve as the mechanism.
- The layout is chosen from the width/height ratio: square (the SPEC one), strip (to be
  mocked up for enclosure B), and a fallback for other formats (centered square layout). On a
  desktop, resizing the window picks the layout again.
- A new layout starts with a round of mockups (ui-designer) and a SPEC section, then is
  implemented without touching the models.
- Font pitfall: with software rendering, the embedded glyphs are pre-rendered at the sizes
  written in the `.slint` files. A scale computed at run time falls outside those sizes. Either
  declare at compile time the sizes of each planned scale, or let Slint read the installed
  fonts (`software-renderer-systemfonts` feature). This choice is to be measured on the board.

## Thread model (proposed)

- UI thread (Slint loop): rendering and events, nothing else. State reaches it by messages,
  posted into its loop.
- An async runtime for the network: SlimProto, HTTP stream, Cometd, JSON-RPC, cover art.
- An audio thread: decoding and ALSA writes from a buffer. It never blocks on the network or
  on the UI; its priority is to be tuned on the board so that scrolling does not make the
  sound crackle.
- Cover art: decoding, resizing and blur on a worker thread, results cached.

## Questions inherited from the draft

- **Local alarm.**
  - Option A: everything in the app. A supervisor restarts it, and it catches up a missed
    alarm at reboot.
  - Option B: a separate daemon owns the RTC and the alarm sound. It then needs its own audio
    output, or a share with the app.

  With the built-in player, option A costs less; option B protects the alarm better against a
  UI crash. See [alarm.md](alarm.md).
- **Equalization.**
  - In the player: cascaded filters and a limiter, with the same config on all machines. No
    ALSA loopback and no extra process.
  - Through CamillaDSP behind the player: proven, but one more process and a loopback on a
    single core.

  Proposed: in the player.

## Tests and CI (D-18)

| Level | Contents | Where |
|---|---|---|
| Unit | protocols, state machines, config, alarm logic, scale computation | CI |
| Adapters | simulated sysfs in a temporary folder, input sources and audio output replaced by fakes | CI |
| Integration | LMS in a container. The player plays generated files to a file output, and the output is compared with a reference; sync with a reference squeezelite; the controller follows the state | CI |
| UI | screenshots rendered headless at several sizes: 720×720 compared with the reference, 480×480 and 1080×1080 without overflow, 1280×400 and 800×480 without crashing | CI |
| Board | protocols run by the human | outside CI |

- Coverage measured over the whole workspace, with a blocking threshold (proposed: 90% of
  lines, then never decreasing). Exclusions are listed one by one, with their reason.
- Mutants on the logic crates: `slimproto`, player state, `lms-client`, `melosik-alarm`.
- Cross builds in CI: x86_64, aarch64 and armv7 hard-float. The Buildroot image stays out of
  CI at first, because it is too heavy.
- Dependency licenses and security advisories checked in CI; the licenses must stay
  compatible with the project's GPL-3.0-or-later (D-21).
- Remote CI only calls `bin/`: a local green equals a green in CI.

## Toolchain

- Stable Rust, pinned, in a container image: nothing is installed on the host.
- The CI cross builds use the standard Rust targets.
- For the board image, Buildroot builds the app with its own toolchain. The RV1106 SDK
  toolchain would be uClibc, a tier 3 Rust target. This must be checked, and a glibc or musl
  toolchain built by Buildroot proposed (SQ-2, SQ-4).

## To be decided in SQ-1

1. Crates, names and layout of `src/`.
2. Local alarm: option A or B, and the IPC if B.
3. Equalization: in the player or through CamillaDSP.
4. Async runtime, threads and audio thread priority.
5. Config: schema, locations, command-line options, compatibility with squeezelite.
6. UI scale, layout choice, font strategy.
7. Coverage threshold, exclusions, coverage, mutant and license tools.
8. Libraries to evaluate: decoding, ALSA, HTTP, evdev, GPIO. For each: license, maturity,
   armv7 support, codecs covered.
