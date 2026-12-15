# System

Buildroot on the Luckfox SDK kernel, read-only rootfs, RAUC A/B updates. Everything is still
to be set up (SQ-4 for the base, SQ-9 for RAUC). What follows is the proposed target.

The app is portable (D-15): `src/system/` is the only place specific to Rockchip and the
Luckfox boards. Anything specific to the board reaches the app through its config, never
through code.

## Boards and kernels

| Board | SoC | SDK kernel | Screen |
|---|---|---|---|
| Luckfox Pico Ultra W (prototype) | RV1106G3, 1 × A7, 256 MB | Rockchip BSP 5.10 | parallel RGB, 40-pin ribbon |
| Luckfox Lyra Ultra W (target) | RK3506B, 3 × A7, 512 MB | Rockchip BSP 6.1 | DSI only |

Both have 8 GB of eMMC, 100 Mb Ethernet, 2.4 GHz Wi-Fi 6 and Bluetooth 5.2. The Luckfox
LF40-720720-ARK screen is RGB: it does not work on the Lyra, which will need a 720×720 DSI
screen.

## Build

- Buildroot external tree (`BR2_EXTERNAL`) in `src/system/`:
  - one defconfig per board;
  - a project package, the Rust app built from `src/app/`. Neither squeezelite nor
    CamillaDSP, unless SQ-1 picks CamillaDSP for equalization;
  - the board config, placed in `/etc/melosik/` by a rootfs overlay;
  - the rootfs overlays, the device trees and the RAUC configuration.
- Kernel and U-Boot: those of the Luckfox SDK, pinned to a commit. Two routes to compare in
  SQ-4: the Buildroot shipped in the SDK, or an upstream Buildroot that takes only the
  kernel, U-Boot and blobs from the SDK.
- Always in a container, never on the host, with `-u uid:gid`. The SDK pins tool versions that
  the host does not have.
- Toolchain: Rust is decided (D-14). The libc of the Luckfox images, checked on 2026-12-15:
  - the official Buildroot image of the Pico Ultra uses **uClibc**: its SDK toolchain is
    `arm-rockchip830-linux-uclibcgnueabihf`
    ([Luckfox wiki, cross-compile](https://wiki.luckfox.com/Luckfox-Pico-RV1106/Cross-Compile)).
    uClibc is a tier 3 Rust target, with no precompiled standard library;
  - the Pico Ultra series (Ultra, Ultra W) also has a third-party Ubuntu 22.04 image, for its
    eMMC ([Luckfox wiki, image overview](https://wiki.luckfox.com/Luckfox-Pico-RV1106/Getting-Started/overview),
    the page the [Pico Ultra flashing page](https://wiki.luckfox.com/Luckfox-Pico-Ultra/Flash-image)
    points to, read on 2026-12-15). Ubuntu 22.04 ships glibc 2.35
    ([libc6 in jammy](https://packages.ubuntu.com/jammy/libc6): 2.35-0ubuntu3 on armhf, read on
    2026-12-15). The glibc of the Luckfox image itself is **to be checked on the board**
    (`ldd --version`, first step of the SQ-2 board protocol).

  `bin/build` (SQ-2) produces `armv7-unknown-linux-gnueabihf`, a standard glibc target with
  hard-float arguments. Consequences:
  - this binary does not start on the official Buildroot image: its loader
    `/lib/ld-linux-armhf.so.3` and glibc are missing there;
  - until SQ-4, a board test of the app needs the Ubuntu image, with `libinput`, `libudev`,
    `libxkbcommon` and `libfontconfig` installed (`apt`);
  - the binary is linked on Debian bookworm (glibc 2.36) but may only use symbol versions up
    to the board's glibc: `bin/build` fails above `SQ_ARMV7_GLIBC_MAX` (2.35, in
    `bin/lib/rust.sh`);
  - SQ-4 builds its own Buildroot with a glibc (or musl) toolchain, which keeps the app on a
    standard Rust target. A static musl binary is not an easy way around it: the linuxkms
    backend needs libinput and libudev, built for musl too.

## Board config

- File read by the app at launch, shipped read-only with the image: `/etc/melosik/`. Format
  and schema: SQ-1 and SQ-22 ([architecture.md](architecture.md)).
- It describes what the code must not know: ALSA output, control sources (evdev or GPIO
  lines), backlight, light sensor, gauge, alarm RTC, screen diagonal.
- The Pico Ultra W values come from SQ-17. A feature missing from the config is disabled: the
  same app runs without these devices.
- The settings changeable from the UI live on the data partition, not here.

## Device tree

Nodes to write or enable, per board:

- RGB 720×720 screen (LF40-720720-ARK timings, see the Luckfox "RGB-Screen" wiki) and PWM
  backlight.
- GT911 touch on I2C, with its interrupt and reset pins.
- I2S0, amp codec on I2C, `simple-audio-card` sound card (SQ-5). Check that I2S0 pins 64 to 71
  are not taken by the RGB screen.
- I2C for the INA219 gauge of the UPS module and the light sensor (reference to be chosen).
- Inputs, two routes, to be chosen in SQ-17:
  - kernel drivers: `gpio-keys` for the snooze bar, the standby button and the encoder click,
    `rotary-encoder` for the A and B channels; the app reads evdev devices; presence of these
    drivers in the SDK kernel config to be checked;
  - GPIO lines left free in the DT and read by the app through the kernel character
    interface, with debouncing and encoder decoding in the app.

  In both cases: external 3.3 kΩ pull-ups, and the board config tells the app which route is
  used.
- RTC: the SoC's or an external module, to be confirmed. The UPS module keeps the board
  powered during a power cut, as long as the battery lasts.

## eMMC partitions (proposed)

| Partition | Contents |
|---|---|
| U-Boot and its environment | try counter for RAUC |
| boot A, boot B | kernel and DTB |
| rootfs A, rootfs B | read-only system (squashfs or ext4 mounted read-only), with the app and the board config |
| data | settings, local alarms, player identity, Wi-Fi, cover art cache, bounded logs |

Nothing writes to the rootfs at run time. `/tmp` and `/run` are tmpfs, with bounded sizes:
RAM is 256 MB on the RV1106.

## RAUC

- Signed bundles. The private key never goes in the repository; only the public key is in the
  rootfs.
- Background download, installation in the inactive slot, switch at reboot.
- Automatic rollback: U-Boot decrements a try counter; the new system marks itself "good" once
  the app has started and the network is seen. Otherwise, back to the previous slot.
- The reboot of an update never happens during an alarm or in the hour before it.

## Boot

- Target: clock displayed in 2 to 5 s (estimate from the concept page, not measured).
- Leads: useful drivers built into the kernel, no initramfs if possible, minimal init, app
  started early. It shows the clock before the network is there; player and controller
  connect afterwards. Measure before optimizing.
- A supervisor restarts the app if it stops (option A of the alarm, [alarm.md](alarm.md)).

## Network

Ethernet and 2.4 GHz Wi-Fi. Wi-Fi setup from the UI, stored on /data. Time from NTP when the
network is there, RTC otherwise. SSH access only in development images.

## Flash and console

- Flash the eMMC over USB-C in Rockchip download mode, with the Luckfox tools (exact tool and
  procedure to be checked on each board's wiki).
- Serial console on the debug UART (pins and speed to be checked on the wiki).
- The agent has no access to the board: each system task delivers a validation protocol for
  the human (see the luckfox-bsp skill).
