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
- Kernel and U-Boot: those of the Luckfox SDK, pinned to a commit. Route chosen: an upstream
  Buildroot that takes only the kernel, U-Boot and the Wi-Fi driver from the SDK
  ([Pico Ultra W image](#pico-ultra-w-image)).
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
  - the board image builds its own glibc with Buildroot, which keeps the app on this standard
    Rust target ([Pico Ultra W image](#pico-ultra-w-image)). A static musl binary is not an
    easy way around it: the linuxkms backend needs libinput and libudev, built for musl too.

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
- I2C2 (header 1, pins 3 and 5) for the INA219 gauge of the UPS module (0x41) and the BH1750
  light sensor (0x23): [power.md](../hardware/power.md#gauge) and
  [controls.md](../hardware/controls.md#light-sensor).
- Inputs: the encoder A and B channels are GPIO lines read by the app (debounce and
  quadrature in the app); the encoder click, the snooze bar and the standby button are
  `adc-keys` on the SARADC, read by the app as evdev devices. Pins, levels and pull-ups:
  [controls.md](../hardware/controls.md#pins).
- U-Boot ignores its download key, which shares SARADC_IN0 with the knob click:
  [controls.md](../hardware/controls.md#buttons-adc-keys-on-the-saradc).
- RTC: the SoC's (`/dev/rtc0`), set from NTP: [cpu-display.md](../hardware/cpu-display.md#rtc).
  The UPS module keeps the board powered during a power cut, as long as the battery lasts.

## eMMC partitions

| Partition | Contents |
|---|---|
| U-Boot and its environment | try counter for RAUC |
| boot A, boot B | kernel and DTB |
| rootfs A, rootfs B | read-only system (squashfs or ext4 mounted read-only), with the app and the board config |
| data | settings, local alarms, player identity, Wi-Fi, cover art cache, bounded logs |

Nothing writes to the rootfs at run time. `/tmp` and `/run` are tmpfs, with bounded sizes:
RAM is 256 MB on the RV1106. Sizes and offsets on the Pico Ultra W:
[Pico Ultra W image](#pico-ultra-w-image).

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

## Pico Ultra W image

This is a development image: dropbear runs and root has an empty password, for the serial
console and SSH on the bench. A release image drops dropbear and sets no login on root.

`bin/build <worktree> --target image` builds it in the SDK container
(`src/system/container/Dockerfile`); `bin/test <worktree> image` checks the result
(`src/system/scripts/image.py`). The CI does not build the image: a cold build took 27 min on
2026-12-19 on the development host, and more on the 2-core runner. The CI only runs
`image_check`, which checks the checker on a fixture.

Sources, pinned:
- Luckfox SDK `824b817f889c2cbff1d48fcdb18ab494a68f69d1`, sparse checkout: kernel 5.10,
  U-Boot, AIC8800DC Wi-Fi and Bluetooth driver, and the SDK's uClibc toolchain, used only for
  the kernel, U-Boot and the Wi-Fi modules. Board settings taken from
  `BoardConfig-EMMC-Buildroot-RV1106_Luckfox_Pico_Ultra-IPC.mk`.
- Buildroot 2026.11, tarball checked by its sha256.

Patches: `board/pico-ultra-w/uboot/*.patch` are applied in order to a copy of the SDK U-Boot;
a patch that no longer applies fails the build. `0001` makes U-Boot ignore its download key,
which shares SARADC_IN0 with the knob click
([controls.md](../hardware/controls.md#buttons-adc-keys-on-the-saradc)).

Toolchain: Buildroot builds its own glibc toolchain (Cortex-A7, NEON-VFPv4, hard-float, kernel
headers 5.10). The app is not built by Buildroot: the Rust container cross-builds it for
`armv7-unknown-linux-gnueabihf` in the `image` profile (stripped, fat LTO), and the `melosik`
package installs the binary. One Rust toolchain for CI and the image, and a glibc above the
2.35 the binary is limited to. The SDK's own Buildroot is not used: it is uClibc and an older
Buildroot.

Device tree: `rv1106g-melosik-pico-ultra-w.dts` includes the SDK's
`rv1106g-luckfox-pico-ultra.dts`, which already has the LF40 RGB screen, its PWM backlight, the
GT911 touch on I2C3, Ethernet and the SDIO Wi-Fi. It disables the camera chain (CSI, CIF, ISP,
I2C4): no camera on Melosik, and its memory is given back. Not yet checked on the board: no
`pinctrl` or probe error after the camera nodes are disabled.
- **I2S0 is not free**: pins 64 to 71 (GPIO2_A0 to A7) are `lcd_d8` to `lcd_d15` of the RGB
  screen. Hence the USB audio bridge (D-30).
- USB: `&usbdrd_dwc3` is `dr_mode = "peripheral"` in the SDK; the DWC3 controller does host
  mode too, `dr_mode = "host"` in the board DT turns it into a host port for the RP2040 bridge
  (SQ-5). The USB-C port then no longer serves ADB; download mode is in the boot ROM and is not
  affected.

Partitions (`board/pico-ultra-w/env.txt`, `blkdevparts` passed by U-Boot):

| Partition | Device | Size | Contents |
|---|---|---|---|
| env | — | 32 KiB | U-Boot environment |
| idblock | — | 512 KiB at 32 KiB | SPL and DDR init |
| uboot | — | 256 KiB | U-Boot |
| boot, boot_b | p4, p5 | 32 MiB each | kernel and DTB (FIT) |
| rootfs, rootfs_b | p6, p7 | 512 MiB each | squashfs |
| data | p8 | rest of the 8 GB | ext4 |

Only slot A is written; slot B and the U-Boot switch between slots come with RAUC (SQ-9).
`post-image.sh` writes the flash set in `flash/`: `download.bin`, `env.img`, `idblock.img`,
`uboot.img`, `boot.img`, `rootfs.img`, and `partitions.txt` (name, first sector, size in
sectors, file) for the Luckfox flash tools.

Rootfs: squashfs with zstd, mounted read-only by the kernel (`root=/dev/mmcblk0p6 ro`).
Squashfs rather than ext4 read-only: it cannot be remounted read-write by mistake, it is about
half the size, and RAUC writes a whole image per slot anyway. Writable state lives on `/data`:
- `S00data` checks `/dev/mmcblk0p8` at every boot, in this order:
  1. An ext4 primary superblock: `e2fsck -p` first; when it gives up (exit 4 or more),
     `e2fsck -fy`. The device has no administrator to run that by hand, and `-y` keeps more of
     `/data` than a tmpfs at every boot; files it detaches go to `lost+found`, and
     `/run/data-repaired` tells the app that a `-y` repair happened.
  2. No primary superblock: BusyBox `blkid` runs first, and a foreign signature wins over
     everything else. The types it recognizes are exactly the `FEATURE_VOLUMEID_*` lines of the
     BusyBox fragment and of its defaults: EXT (ext2/3/4), FAT, exFAT, NTFS, btrfs, XFS, f2fs,
     erofs, squashfs, minix, ubifs, Linux swap and LUKS (swap and LUKS are off in Buildroot's
     BusyBox, the fragment turns them on). The kernel log names the type
     (`holds a filesystem of type vfat, not formatting it`) and a tmpfs takes `/data`: a FAT
     written over an old ext4 is neither repaired nor formatted. Without `blkid` in the
     image the partition is not formatted either.
  3. No signature: the backup superblocks at blocks 32768, 98304 and 163840 are read
     directly (BusyBox `blkid` only knows the primary). A damaged primary is restored from the
     first backup that `-p` or `-fy` can repair. When a backup exists but nothing repairs it,
     the partition is left as is.
  4. Nothing recognized: the partition is formatted, `mkfs.ext4` running with stdin from
     `/dev/null`. This includes bytes with no known signature and the head an interrupted
     first `mkfs.ext4` leaves (see below): refusing a non-blank head would keep `/data` on a
     tmpfs for good after a power cut during that first format.

  Why `blkid` must know swap and LUKS: measured with e2fsprogs 1.46.5 in a container (the
  image has 1.47.4), `mke2fs -q -t ext4` with stdin not a terminal overwrote a swap header
  and a LUKS header without asking and returned 0. On a terminal it probes the signatures and
  asks "Proceed anyway?" with no timeout, which would hold the boot on the serial console;
  hence stdin from `/dev/null`, and `blkid` as the only guard.

  Interrupted first format. mke2fs 1.47.4 on a 6 GiB image was stopped before each of the
  1191 writes it issues (an `LD_PRELOAD` interposer on `pwrite64`), N = 1, 2, 8, 9, 20, 38,
  39, 300, 800, 1170, 1173, 1174, 1176 to 1178, 1184, 1190 and 1191. Cuts before the first
  backup superblock (up to N = 1176) leave a non-zero head with no superblock anywhere: the
  next boot formats again and gets a clean ext4 (`e2fsck -fn`). Cuts from N = 1177 leave a
  backup: the next boot restores the primary from it with `e2fsck`. N = 1191 is complete. The
  harness is not a host test (it needs the e2fsprogs sources and a preload library built
  against them); `bin/test <worktree> image` instead reproduces the state it leaves (case
  `interrupted-mkfs`).

  Residual risks. A signature at the end of the device (RAID 0.90 metadata, some ZFS labels)
  is not looked for, and data that BusyBox does not recognize (HFS, UDF, ISO 9660, JFS,
  ReiserFS, RAID members, bcachefs, unknown bytes) is formatted. BusyBox `blkid` returns 0
  whatever happens and skips a device it cannot read, so a read failure looks like "no
  signature": the `dd` of the primary superblock narrows that (an unreadable partition goes
  to the tmpfs), no more. The host test runs util-linux `blkid`, not BusyBox's: it proves the
  script's logic. That every line of the BusyBox fragment is in the built BusyBox `.config`
  is checked by `build-image.sh` (a dropped line fails the build, as `bin/test <worktree>
  image_check` does on a built image: Kconfig dropped `FEATURE_VOLUMEID_SQUASHFS` without
  `FEATURE_BLKID_TYPE`); that BusyBox really reports swap and LUKS is measured on the board.

  Every decision goes to the kernel log, with the first 20 lines of each e2fsck run; the full
  output is in `/run/data-fsck.log`. When a superblock exists but nothing repairs it, a
  foreign signature is found, or the partition cannot be read, the
  partition is left as is and a tmpfs takes `/data` at every boot until /data is
  reformatted by hand (`mkfs.ext4 -F`, see the recovery below), so that the system and the alarm still start. When even `-y` cannot repair from the
  primary, `/data` is mounted read-only. In all cases `/run/data-unavailable` says why, for
  the app, and it wins over `/run/data-repaired` when both exist. Then, unless `/data` is
  read-only, `S00data` creates `/data/etc`, `/data/var` and `/data/melosik`. fstab mounts
  `/data` with `errors=remount-ro`.

  Recovery, once the content of the partition is known to be disposable (`/data` is the
  partition 8 of the table above, `/dev/mmcblk0p8`, the end of the disk): from the serial
  console, first `mount | grep /data`. On a tmpfs (the partition is not mounted),
  `umount /data` is harmless. On a mounted ext4, the partition is in use: `umount` fails
  while the app runs, so `/etc/init.d/S99melosik stop` first, and never format it while
  mounted. Then
  `mkfs.ext4 -F -q -L data /dev/mmcblk0p8` (the options of `S00data`; `-F` is the human's
  deliberate overwrite) and `reboot`. The next boot finds a healthy ext4: neither repaired nor
  tmpfs. Erasing offsets by hand is not a recovery: the backup superblocks sit at places that
  depend on the partition size, and one left behind is restored by the next boot. Zeroing the
  head (`dd if=/dev/zero of=/dev/mmcblk0p8 bs=1M count=1`) only serves to test the first
  formatting on a blank partition, and only when no backup superblock is left (a
  freshly flashed board, or after a `mkfs.vfat` on a partition that never held an ext4). The
  flash set has no image for `data` (`partitions.txt` lists it without a file): a first flash over the
  original Luckfox image may leave an old filesystem there: one `blkid` recognizes is kept off
  `/data` on a tmpfs, anything else is formatted. Whether the flash tool erases that partition is not checked; the
  on-board protocol runs the recovery on it before the first boot of a new layout.
- `/etc/localtime`, `/etc/timezone`, `/etc/dropbear` (host keys), `/root/.ssh` and the seedrng
  seed are links into `/data`; the time zone defaults to `Etc/UTC`, the zone files are in the
  image;
- `/tmp` (32 MiB), `/run` (8 MiB) and `/dev/shm` (8 MiB) are tmpfs; `/var/log` goes to the
  BusyBox syslog ring buffer (`logread`), never to flash.

Init: BusyBox init and `/etc/init.d` scripts, enough for a handful of services; systemd costs
RAM and boot time the board does not have.
- Network: `udhcpc` on `eth0`; Wi-Fi with `wpa_supplicant` and `wpa_cli` on
  `/data/etc/wpa_supplicant.conf`. Not iwd: it needs D-Bus and the kernel crypto API, and
  `wpa_supplicant` is what the AIC8800 driver is tested with.
- Time: BusyBox `ntpd` on `pool.ntp.org`. Hostname `melosik`.
- SSH (development image): dropbear; `touch /data/etc/ssh-disabled` turns it off at the next
  boot.
- App: `S99melosik` starts `/usr/libexec/melosik/supervise`, which runs
  `melosik --config /etc/melosik/melosik.toml`, sends its log to syslog and restarts it with a
  back-off (1 s doubling to 32 s). The app arms its own watchdog only once started, so the
  supervisor gives the start 30 s to log its first milestone and kills it otherwise. On stop,
  `S99melosik` waits for the app to exit (10 s, then KILL and up to 3 s more for the process
  to go) before `S00data` unmounts `/data`.

Board config: `src/system/melosik/enclosure-a.toml`, installed as
`/etc/melosik/melosik.toml`. Its audio output is `null` until the USB audio bridge exists.

Wi-Fi firmware: the AIC8800DC firmware comes from the SDK driver tree, which carries no
license file for it. Images are published with it as the SDK ships it (D-35,
[DECISIONS.md](../DECISIONS.md)).

Boot time and image size: not measured yet; the build prints the size of `boot.img` and
`rootfs.img`, the on-board protocol measures the boot.
