---
id: SQ-4
feature: prototype-a
repos: [melosik]
branch: sq-4-buildroot
base: main
depends: [SQ-2]
agent: implementer
complexity: high
review: [reviewer]
skills: [luckfox-bsp, rust-app, docker-builds]
mutation: false
status: todo
---

# SQ-4 — Buildroot image for the Pico Ultra W

## Context
The product runs on our own Buildroot image, not on the Luckfox demo image. This image
provides:

- a read-only rootfs;
- a fast boot;
- a separate data partition;
- an eMMC layout ready for RAUC A/B (SQ-9);
- the Rust app, built by Buildroot, with the board config.

It starts from the 5.10 kernel and the U-Boot of the Luckfox SDK. The board is the Pico
Ultra W:

- 8 GB eMMC;
- 100 Mb Ethernet;
- 2.4 GHz Wi-Fi and Bluetooth;
- LF40-720720-ARK RGB screen with GT911 touch.

The app is portable (D-15): everything specific to Rockchip and to this board lives here, in
`src/system/`, never in the app code. There is no squeezelite in the image any more (D-17).

## Contract
- eMMC layout, rootfs and `/data`: `../software/system.md`.
- Screen, ribbon cable and pins: `../hardware/cpu-display.md`.
- `src/` tree and config locations: those fixed by SQ-1
  (`../../src/README.md`, `../software/architecture.md`, section "Hardware
  configuration").
- Rust chain and containers: SQ-2 (`../../bin/README.md`, `../rules/build.md`).

## Work
1. Add the Luckfox RV1106 SDK, pinned to a commit, in a versioned container image. Same
   container rules as SQ-2.
2. Choose the toolchain of the image. The SDK toolchain would be uClibc, a Rust tier 3 target
   (to be checked). Proposed: a glibc or musl toolchain built by Buildroot, with the SDK's
   kernel and U-Boot. Justify the choice in `../software/system.md`.
3. Write a Buildroot external tree (BR2_EXTERNAL) in `src/system/`. It contains:
   - the board defconfig;
   - the SDK's kernel and U-Boot, pinned;
   - the Rust app package, built from the `src/app/` workspace; it links `libasound`, so the
     image carries alsa-lib (`BR2_PACKAGE_ALSA_LIB`);
   - the board config installed in `/etc/melosik/`. It starts with the screen and the null
     audio output; SQ-5 and SQ-17 complete it;
   - the rootfs overlay;
   - the post-build and post-image scripts.
4. Complete the board's device tree:
   - LF40 RGB screen, with the timings from the Luckfox wiki, and its backlight;
   - GT911 touch on I2C;
   - Ethernet;
   - Wi-Fi and Bluetooth, with their firmware.
5. Partition the eMMC: U-Boot, two system slots (A and B) sized for RAUC, and `/data` in
   ext4. Only slot A is filled in this task.
6. Mount the rootfs read-only: squashfs, or ext4 mounted ro, choice to be justified. `/data`
   is mounted read-write. Only what must change in use is writable in `/etc` (network,
   time zone), and this part is stored in `/data`.
7. Configure the network:
   - Ethernet with DHCP;
   - configurable Wi-Fi, with wpa_supplicant or iwd (choice to be justified);
   - NTP and hostname;
   - SSH for development, can be disabled.
8. Start the app at boot, restarted by the supervisor if it dies.
9. Measure the boot time until the screen is on, and record the image size.
10. Read off in the DT whether the I2S0 pins (64 to 71) stay free with the RGB screen. This is
    only to be read off: the audio wiring is SQ-5.

## Out of scope
- Audio (SQ-5), RAUC (SQ-9), app screens (SQ-7).
- Physical controls, light sensor, battery gauge and RTC (SQ-17). If the DT must reserve pins
  for them, flag it.

## Done criteria
- `bin/build .wt/SQ-4-melosik` produces an image in the format expected by the Luckfox flash
  tool. The DT compiles without new warnings.
- Checks on the host:
  - the partition table is the expected one;
  - the rootfs is mounted ro in fstab;
  - no service writes outside `/data`, which a script checks on the rootfs tree;
  - the app binary and `/etc/melosik/` are present, and the config is accepted by the app's
    validation.
- On-board validation, by the human (state ⏸ on the board). The protocol, written in the PR,
  checks:
  - flash and serial console;
  - IP address obtained over Ethernet, Wi-Fi association;
  - the app starts full screen, and the touch is seen by `evtest`;
  - writing to `/usr` refused, contents of `/data` kept after a reboot;
  - boot time.

## Expected tests
- A host script that checks the image: partitions, fstab, permissions, presence of the app,
  of its config and of `libasound.so.2`.
- Command: `bin/test .wt/SQ-4-melosik`.

## References
- `../software/system.md`, `../software/architecture.md`, `../hardware/cpu-display.md`
- Luckfox Pico SDK: https://github.com/LuckfoxTECH/luckfox-pico
- RV1106 device tree: https://wiki.luckfox.com/Luckfox-Pico-RV1106/SDK/Device-Tree/
- RGB screen: https://wiki.luckfox.com/Luckfox-Pico-Ultra/RGB-Screen
- Buildroot manual: https://buildroot.org/downloads/manual/manual.html
- Skills `luckfox-bsp`, `rust-app` and `docker-builds`
