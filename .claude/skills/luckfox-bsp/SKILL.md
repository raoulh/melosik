---
name: luckfox-bsp
description: Use to build, modify or review the Melosik system on Luckfox boards (Luckfox SDK, Buildroot external tree, Rockchip 5.10 and 6.1 kernels, device tree and overlays, ALSA and amp drivers, RAUC, flash and serial console).
---

# Luckfox and Buildroot: rules and pitfalls

Principle: the agent cannot reach the board. Anything that a build or a host test cannot prove
is delivered with an on-board validation protocol for the human, in the PR and in the task
scratch: exact commands, expected output, what proves failure.

References: [docs/software/system.md](../../../docs/software/system.md),
[docs/software/audio.md](../../../docs/software/audio.md), Luckfox wiki (Pico Ultra, Lyra),
LuckfoxTECH repositories on GitHub.

## Boards

| Board | SoC | SDK kernel | Screen | Role |
|---|---|---|---|---|
| Pico Ultra W | RV1106G3, 1 × A7, 256 MB | 5.10 | parallel RGB | prototype |
| Lyra Ultra W | RK3506B, 3 × A7, 512 MB | 6.1 | DSI only | target |

Same board format, 8 GB of eMMC, 100 Mb Ethernet, Wi-Fi 6 on 2.4 GHz, Bluetooth 5.2. A change
applies to both boards, or says explicitly which one it does not cover.

## Build

- Always in the project container, never on the host: the SDK pins its tools, and a toolchain
  installed on the host drifts without a commit. Nothing is installed on the host without the
  human.
- Container with `-u $(id -u):$(id -g)`, caches (Buildroot downloads, ccache) in
  `scratch/cache/`. A root-owned file in the worktree blocks `git worktree remove`.
- `bin/build` and `bin/test` in the foreground, in a single call. A full Buildroot build can
  exceed the tool timeout: return `STATUS: waiting` with the container name, do not relaunch
  it.
- External tree in `src/system/` (`BR2_EXTERNAL`). The versioned defconfigs are authoritative:
  a setting made through `menuconfig` without `savedefconfig` is lost. After a change, check
  the resulting value in the generated `.config`.
- SDK kernel and U-Boot pinned to a commit. A kernel patch goes in `src/system/` as a numbered
  patch, never by modifying the SDK tree in place.
- Toolchain: the RV1106 SDK one would be uClibc (to be checked), Rust target tier 3. Proposed:
  glibc or musl built by Buildroot. Set by SQ-2 and SQ-4; do not change it anywhere else.

## App and board config

- A single project package: the Rust app in `src/app/`, through Buildroot's Cargo
  infrastructure (to be checked in the pinned version). Neither squeezelite nor CamillaDSP,
  unless SQ-1 keeps CamillaDSP.
- Nothing specific to Rockchip or to the board in `src/app/` (D-15): everything goes in the
  board config, laid down by an overlay in `/etc/melosik/` (ALSA output, controls, sensors,
  RTC…). Schema: SQ-1, SQ-22; values for the Pico Ultra W: SQ-17.
- A DT node added or renamed is carried into this config in the same task, otherwise the app
  disables the feature and only logs it.

## Device tree

- One file per board; what is common to both goes in a shared `.dtsi`.
- Before adding a node, look for the driver in the SDK kernel (`compatible`, Kconfig option):
  the two kernels do not have the same drivers. Say so in the PR.
- Pin muxing: I2S0 comes out on pins 64 to 71 of the Pico Ultra W. Check in the RGB screen DTS
  that none of these pins is taken; a conflict only shows at boot (`pinctrl` error in
  `dmesg`), not at build.
- LF40-720720-ARK screen: RGB, timings and overlay on the Luckfox wiki "RGB-Screen". GT911
  touch on I2C. Does not work on the Lyra (DSI).
- No button nor encoder on the Luckfox (D-56): the knob, the snooze pad and the standby button are
  wired to the RP2040 of the bridge, with its internal pull-ups, and reach the board as a USB HID
  device that the app reads through evdev. No `gpio-keys` nor `rotary-encoder` node, no external
  pull-up; the wiring is in `docs/hardware/controls.md`.
- I2C: amp codec, INA219 of the UPS module, light sensor. Addresses to be checked on the
  datasheets before writing them.
- Memory: on 256 MB, check what the SDK DTS reserves (areas for the camera and the NPU, to be
  checked) and give it back if the project does not need it.

## Audio

- Amp4: TAS5756M codec, pcm512x driver of the HiFiBerry DAC+; exact compatible in the SDK
  kernel to be checked. AMP Pro: ma120x0p driver of the Raspberry Pi kernel, to be ported,
  48 kHz at most.
- Sound card as `simple-audio-card`: check the clock master (BCLK, LRCK) and the format.
- No amp power from the Luckfox: only I2S, I2C, 3.3 V and ground. An amp board that feeds 5 V
  back onto the connector must not be tied to the board's 5 V.
- Validation: `dmesg | grep -i -E "pcm512|tas57|i2s"`, `aplay -l`, `i2cdetect -y <bus>`,
  `speaker-test -c2 -r 48000`, then playback from LMS by the app on the output of the config.

## Rootfs and RAUC

- Read-only rootfs: nothing writes to `/etc` or `/var` at runtime. State goes on the data
  partition; `/tmp` and `/run` in bounded tmpfs.
- RAUC: signed bundles, private key outside the repository (never committed, even a reusable
  test one), public key in the rootfs. A/B slots, U-Boot try counter, marked "good" by the
  system once the app has started.
- Any change to the partition layout or the RAUC config needs the human's agreement: an error
  makes the board unbootable without a reflash.

## Flash, console and network

- Flash over USB-C in Rockchip download mode with the Luckfox tools; exact procedure to be
  checked on each board's wiki. The human flashes.
- Serial console on the debug UART (pins and speed to be checked). Boot logs requested from
  the human are filtered before being read.
- Wi-Fi 2.4 GHz only, SDK driver and firmware (presence to be checked in the image). SSH only
  in development images.

## Validation protocol (to deliver with every system task)

1. Image and flash procedure, target board.
2. Commands to run on the console, expected output, output that proves failure.
3. What remains unproven (timings, consumption, compatibility with the other board).
