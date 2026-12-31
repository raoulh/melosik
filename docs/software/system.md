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

Both have 8 GB of eMMC, 100 Mb Ethernet, 2.4 GHz Wi-Fi 6 (turned off, see
[Network](#network)) and Bluetooth 5.2. The Luckfox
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

### Licence notices

The licences of the Rust libraries ask for their notice with every copy of a binary.
`src/app/notices/notices.py` writes it as `NOTICES.txt`: each linked crate with its version and
the licence chosen, then each text once with the crates that share it.

- Source: `cargo metadata` and `cargo tree` for the target and its features. Dev and build
  dependencies and procedural macros are not linked and are left out.
- `bin/build` writes it next to the binary of each target. The board image holds it at
  `/usr/share/doc/melosik/NOTICES.txt.gz`.
- A crate that ships no licence text stops the build and is named. An entry of
  `src/app/notices/exceptions.toml` then gives the text, its source and the reason.
- The firmware of the bridge and the tool that writes it have their own files,
  `NOTICES-bridge-firmware.txt.gz` and `NOTICES-bridge-tool.txt.gz`, from
  `src/bridge/notices/notices.py`, with the same rules.
- The Rust standard library is linked into every program and is no crate of the lock file: the
  same script writes its notices as `NOTICES-std.txt`, from the texts of the toolchain.
- The rest of the image has its own list: [Licences of the image](#licences-of-the-image).

### Licences of the image

The image build writes a folder `legal/` beside `flash/`; the image holds the same files,
compressed, in `/usr/share/doc/melosik/`.

| File | Content |
|---|---|
| `LICENCES.txt` | each component with its version, licence, image file and source; the owner of each program, library, kernel module and firmware; then each licence text once |
| `NOTICES.txt`, `NOTICES-bridge-*.txt` | the Rust libraries of the app, of the bridge firmware and of its tool |
| `NOTICES-std.txt` | the Rust standard library |

- `src/system/scripts/legal.py` writes the list at the end of `post-build.sh`. The packages come
  from Buildroot's `make legal-info`; the kernel, U-Boot, the Rockchip programs, the Wi-Fi driver
  and its firmware, Buildroot and our programs come from `src/system/legal/legal.toml`.
- A package without a licence, without a text or without a public source stops the build and is
  named. An `[[exception]]` of `legal.toml` then gives the text, its source and the reason, for one
  version.
- A program, library, module or firmware that no component owns stops the build too. If no package
  installs it, it needs a `[[part]]` of `legal.toml` that names it in `files`.
- A part without a text says so with `without_text = true` and a `reason`: only the Wi-Fi firmware
  does. The list then says `no text`.
- `image.py check` reads the list again in the built tree, without the code that wrote it. It also
  asks for the parts that own no file there, such as U-Boot, and for the packages of data.
- An image build removes the `legal/` and `sources/` of the previous image, and puts the new
  `legal/` in place with `flash/`.
- The owner is not given for scripts, configuration, links and data files: they carry no mark
  that tells them apart from files made by the build. Their packages are in the list all the same.

The sources to publish with an image are gathered apart, from the output of its build:

```sh
src/system/scripts/sources.sh <worktree>
```

It writes `sources/` beside `legal/`, in `scratch/cache/image/<worktree name>/`: the archive and
the patches of each package, the Rust libraries, the SDK trees of the kernel, of U-Boot and of
the Wi-Fi driver, Buildroot, this repository at the commit of the image, a `README.txt` that says
what each file is, and `SHA256SUMS`, written last. It refuses an image built from modified
files, a worktree with modified files, and a container changed since the image.

Each Rust library is compared with its checksum in the `Cargo.lock` of the image. One that the
image takes from a folder of this repository, such as `src/app/vendor/i-slint-backend-linuxkms` or
`src/app/vendor/ruaac`, is not in `crates/`: the published one is not the one in the image.
`README.txt` names it, with its
folder in the archive of this repository.

The first publication of an image must join:
- the content of `legal/`, beside the image;
- the content of `sources/`, at the same place as the image and for as long as the image is there;
- the commit of the image, on the public repository.

The Wi-Fi firmware is published in the image although no licence is stated for it (D-35). To be
confirmed before publishing: the archives of the driver and of U-Boot also hold this firmware and
the Rockchip programs, as the SDK ships them.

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
- Audio: on the Pico Ultra W, I2S0 is taken by the RGB screen and the audio goes out through
  the RP2040 USB bridge on the USB-A port (D-30): USB host mode and `snd-usb-audio`, no amp
  node ([audio.md](audio.md#amp-and-bridge)).
- I2C2 (header 1, pins 3 and 5) for the INA219 gauge of the UPS module (0x41) and the BH1750
  light sensor (0x23): [power.md](../hardware/power.md#gauge) and
  [controls.md](../hardware/controls.md#light-sensor).
- Inputs: no node. The encoder, its push, the snooze pad and the standby button are wired to the
  RP2040 bridge (D-56), which shows them as one USB HID device: [Controls](#controls). The SDK's
  `adc-keys` node is deleted: nothing is wired to its ADC input.
- RTC: the SoC's (`/dev/rtc0`), set from NTP: [cpu-display.md](../hardware/cpu-display.md#rtc).
  The UPS module keeps the board powered during a power cut, as long as the battery lasts.

## eMMC partitions

| Partition | Contents |
|---|---|
| U-Boot and its environment | try counter for RAUC |
| boot A, boot B | kernel and DTB |
| rootfs A, rootfs B | read-only system (squashfs or ext4 mounted read-only), with the app and the board config |
| data | settings, local alarms, player identity, Wi-Fi, time zone, network time switch, cover art cache, bounded logs, tries of the bridge update |

Nothing writes to the rootfs at run time. `/tmp` and `/run` are tmpfs, with bounded sizes:
RAM is 256 MB on the RV1106. Sizes and offsets on the Pico Ultra W:
[Pico Ultra W image](#pico-ultra-w-image).

## RAUC

- Signed bundles. The private key never goes in the repository; only the public key is in the
  rootfs.
- Background download, installation in the inactive slot, switch at reboot. Mechanism, service
  and signing: [A/B update](#ab-update).
- Automatic rollback: U-Boot decrements a try counter; the new system marks itself "good" once
  the app is alive, by the criterion of
  [architecture.md](architecture.md#watchdog-and-app-alive): first frame rendered, audio
  output open, io runtime answering. The network is not required. Otherwise, back to the
  previous slot: [Confirmation and fallback](#confirmation-and-fallback).
- Never an older bundle: [Versions and anti-rollback](#versions-and-anti-rollback).
- The reboot of an update never happens during an alarm or in the hour before it.

## Boot

- Target: clock displayed in 2 to 5 s (estimate from the concept page, not measured).
- Leads: useful drivers built into the kernel, no initramfs if possible, minimal init, app
  started early. It shows the clock before the network is there; player and controller
  connect afterwards. Measure before optimizing.
- A supervisor restarts the app if it stops (option A of the alarm, [alarm.md](alarm.md)).
- The app starts after the check of the bridge firmware, which adds 3 s without a bridge and up to
  80 s when it has to write it: [Bridge firmware](#bridge-firmware).

### What the screen shows

From power to the app on the Pico Ultra W: a dark screen, then Melosik's logo that fades in, then
the Clock. Times of a cold boot recorded on 2026-12-26 on the serial console, with the image
before this sequence; the lines marked "expected" come from the code and are not yet checked on the
board. The kernel times count from its first line.

| Time | What happens | Screen |
|---|---|---|
| power | boot ROM, U-Boot: no picture | dark if the backlight pin rests low, not yet checked |
| power + about 2.7 s | first line of the kernel (its time 0) | same |
| 1.20 s | the display is bound; the backlight is unblanked at level 0 | dark |
| 1.25 s | the console draws the logo on the framebuffer | dark, the logo is behind it |
| 1.37 s | `/sbin/init` starts; `S00backlight` waits for `/data` | dark |
| 1.85 s | `/data` is mounted, the backlight starts to rise | the logo fades in (expected) |
| about 2.9 s | the backlight is at its level | logo (expected) |
| about 5 s | init has run its scripts, the app starts and draws the Clock | Clock; the time of its first picture is not in the log |

- **Dark start.** The board DT sets `default-brightness-level = <0>`. In the SDK's `pwm-backlight`
  driver, level 0 is a duty cycle of 0 with the PWM disabled; turning the panel on only unblanks the
  backlight at the level it finds, so 0 stays dark until something writes `brightness`. The logo was
  seen moving at power-up with the former start at 255. The reason is not known; the hypothesis is
  that the RGB panel rolls while it locks on the sync signals, with the light already on. A dark
  start hides that; if the logo still moves once lit, the hypothesis is wrong.
- **Fade in.** `/etc/init.d/S00backlight` raises the backlight to the percentage in
  `/data/melosik/backlight` (one line, an integer from 0 to 100, written by the app), in 20 steps
  over about 1 s. File absent, empty or damaged: 50 %. Below 8: 8 %, under which the panel is
  black. It rounds up to a raw level, as the app does. It never lowers the light, and stops as soon
  as it reads a level it did not write: the app has taken over. The path of the backlight and the
  lowest level are the variables `LIGHT` and `MIN` of the script; another board changes them.
- **`/data` slow or lost.** The script sorts before `S00data`, which may repair for minutes, and
  runs in the background: neither the boot nor the light waits for the other. It waits for a mount on
  `/data`, partition, read-only or tmpfs, for 2 s at most, then lights at 50 % without the file: full light
  about 3 s after the start of init, 4.5 s after the start of the kernel. The outcome is in
  `dmesg | grep S00backlight`. The confirmation of the slot does not look at any of this. When init
  itself does not run, the screen stays dark: the kernel panics and the board restarts, on the other
  slot once the tries are used up.
- **Logo.** The framebuffer console of the kernel draws `logo_linux_clut224.ppm`, centred on black, and
  the logo stays until the app's first picture. The file is a copy of ours over the SDK's one, in the
  copy of the kernel sources: 360×55, half the width of the screen, 224 colours at most. It is drawn from
  `logo/svg/transparent/melosik-horizontal-blanc-ambre.svg` by `src/system/scripts/boot_logo.sh`, which
  needs Inkscape and ImageMagick, and is committed since the build container has neither.
  `build-image.sh` fails when the logo compiled in the kernel is not this file.
- **Text over the logo.** None is expected: the kernel log and init go to the serial console
  (`console=ttyFIQ0` alone), and no login runs on `tty1`. Text written by hand to `/dev/tty1` would go
  below the logo. The cursor of the console is hidden by `vt.global_cursor_default=0`. Do not add
  `quiet` to the kernel arguments: the kernel then draws no logo.

## Network

Ethernet and 2.4 GHz Wi-Fi. Wi-Fi setup from the UI, stored on /data. Time from NTP when the
network is there, RTC otherwise ([Time](#time)). SSH access only in development images.

Wi-Fi 6 is off on the Pico Ultra W: `/etc/modprobe.d/aic8800.conf` loads `aic8800_fdrv` with
`he_on=0`. In Wi-Fi 6, the firmware of the chip (AIC8800DC) may send an unacknowledged frame again
with an HT Control field that its header does not announce. The access point acknowledges it, then
acknowledges and drops all that follows in this traffic class, until the board associates again and
gets new keys. Probable reason, not seen: it reads the encryption header 4 bytes too early, takes a
packet number far too high, and its replay check refuses the rest. `wpa_cli` then shows Wi-Fi 4; the
link rate measured on the board is 65 to 78 Mbit/s instead of 114, where a FLAC stream needs about 1
Mbit/s. On the board, `/sys/module/aic8800_fdrv/parameters/he_on` reads `N` and `wpa_cli status`
shows `wifi_generation=4`. Try Wi-Fi 6 again only with a new firmware of the chip, with a capture in
the air that shows the field either announced or gone.

- `S40network` leaves `/usr/libexec/melosik/cable-watch` in the background for `eth0`. It reads
  `carrier` once a second: the image has neither `ifplugd` nor `ip monitor`.
  - when it starts, it releases the address, routes and DNS servers of `eth0`: after a stop or a
    killed watcher, nothing says whether the cable stayed;
  - with a cable it starts `udhcpc`, once the link has stayed one look without moving; without one
    nothing is asked nor logged. A cable that keeps bouncing is released once and asks nothing
    until it has held for one look;
  - when the cable is pulled it ends the client and runs the `deconfig` of its script, since
    `udhcpc` killed leaves the address, the routes and the DNS servers. Those of `wlan0` stay;
  - a cable pulled and plugged back between two looks shows in `carrier_changes`, and the
    address is asked again: the cable may have moved to another network;
  - each change is one line in the log, under `melosik-net`.

  A `udhcpc` that dies by itself is an accepted limit: it is not started again before the cable is
  pulled, and its address stays until then.

- The app joins and forgets networks through the control socket of `wpa_supplicant`,
  `/run/wpa_supplicant/wlan0`, set as `network.wpa_socket` in the board config
  ([architecture.md](architecture.md#network-service)). `update_config=1` in
  `/data/etc/wpa_supplicant.conf` lets the service save a joined network.
- `wpa_supplicant` does not tell the DHCP client that the network has changed. A `wpa_cli` in
  the background runs `/usr/libexec/melosik/wifi-dhcp` at each connection:
  - back on the same network, `udhcpc` renews its lease. The address stays if the DHCP server
    answers, so a short drop does not cut the stream. If the server is silent, `udhcpc` asks
    for about 12 s, then removes the address and goes on asking;
  - a second renewal before the server has answered the first would remove the address at once:
    none is asked within 15 s of the last, nor of the start of the client, unless
    `wpa_supplicant` has ended since: a clean end takes the default route with it;
  - on another network, `udhcpc` is started again without waiting: an address of the old network
    would be kept until its lease ends;
  - at the first network told after a start, an address already obtained is renewed, not dropped.
    If the network changed in between, `udhcpc` asks for another address after about 12 s without
    an answer: it ignores the refusal of a server it does not know. Without an address `udhcpc`
    is started again: it ignores a renewal then, and may be waiting 20 s before it asks again;
  - the supervisor below runs it too, so a lock (`/run/udhcpc.wlan0.lock`) lets one run at a
    time. The next one waits for the first, about 24 s at most when `wpa_supplicant` hangs;
  - at a lost link it only leaves `/run/wifi-left.wlan0`, for the search below.
- `S41wifi` leaves `/usr/libexec/melosik/wifi-supervise` in the background. It starts
  `wpa_supplicant`, the DHCP client and `wpa_cli`, then looks at them every 5 s:
  - `wpa_supplicant` or `wpa_cli` gone is started again, one start per 5 s at most for a program
    that cannot start. Only the first end of a series is logged (tag `melosik-wifi`);
  - `wpa_cli` misses the events sent while it or the daemon is away: after either start, the
    DHCP client is told of the network joined, changed or not. The first start counts: the board
    often joins its network before `wpa_cli` listens, and an unknown network would cost the
    address at the first change of access point;
  - a DHCP client gone while a network is joined is started again;
  - while the daemon keeps failing, the two clients are not looked at.
- The link can stay joined while nothing sent leaves the chip any more, with no disconnect
  event. So every other round the supervisor, while a network is joined, asks the Wi-Fi default
  gateway with `arping` (2 s; each command of the probe is cut after 3 s):
  - when the gateway is silent, the first other IPv4 neighbour of `wlan0` that the kernel holds
    `REACHABLE` is asked too, and the probe fails unless it answers. The state alone is no
    proof: a connection in another Wi-Fi traffic class can keep it while ordinary traffic is
    mute. Three failures in a row ask `wpa_cli reassociate`, about 30 to 45 s after the link
    falls silent;
  - a gateway that never answered is no proof: some ignore such requests. The proof holds for
    one address on one network. A new gateway protects nothing until it answers, normally at
    the next probe;
  - without a default route through `wlan0`, once a gateway has answered on the network joined,
    the neighbour alone decides: the DHCP client drops the route with the address when a renewal
    gets no reply, but a server of the network may still answer when no router is handed out any
    more. Before any answer nothing is probed;
  - the next attempt waits 1 min, then twice as long each time, 10 min at most; an answer of
    the gateway starts over;
  - the log tells the first attempt of a series, then the answer that ends it with how long the
    silence lasted;
  - a router that is off behind a separate access point cannot be told from a mute chip when no
    other neighbour answers: the network is joined again, and the address can be lost until the
    router is back;
  - on another access point of the same network, the failures counted on the previous one no longer
    count, and no attempt is made if the access point has changed during the probe.
- By itself, `wpa_supplicant` stays on the access point it has joined until the link breaks, however
  weak it is. So the supervisor also looks for a better one of the same network. After each probe, every
  10 s, it reads the signal with `wpa_cli signal_poll`, which asks the chip and scans nothing:
  - below -62 dBm twice in a row (a reading that fails starts the count over), it asks `wpa_cli
    scan`: 30 s after the access point was joined at the earliest, then every 30 s for the first five
    scans, then every minute. `wpa_supplicant` chooses on the result, and moves by itself when the
    other access point is clearly better: faster by its own estimate, or about 5 dB stronger. The
    address stays, the lease is not asked again unless the link was lost;
  - from a link that stays weak, the board is on the better access point within two minutes when the
    join succeeds and no delay below is running, after a lost link or repeated moves. On the board
    about four joins in ten failed: each one costs this delay;
  - the close scans come back only after ten minutes on a good link, on another access point or
    network, or after a lost link: a signal that comes and goes around the limit ends at one scan a
    minute;
  - no scan is asked for 30 s after the supervisor has asked to join the network again;
  - several scans follow each other because one is not enough: on the board, one active scan in four
    missed the near access point. A passive scan never showed it. Do not use `bss_flush` before a
    passive scan: `wpa_supplicant` then leaves the access point it is on;
  - the limit lies between the two access points measured on the board: the far one gave -63 to
    -69 dBm, 14 to 21 Mbit/s and one ping lost in nine, the near one -50 to -57 dBm and up to
    114 Mbit/s. At -70 dBm the search would never have started;
  - the log says `moved to another access point`, with neither name nor address;
  - nothing is written in the configuration: networks already saved have it, and the app may rewrite
    the file.
- On a good link no scan is asked at all. The chip has one radio: during a scan it leaves the channel of
  the link to listen to each 2.4 GHz channel in turn, and the audio comes from the buffers
  ([audio.md](audio.md)). The driver leaves the time spent on each channel to the firmware: how long
  a scan lasts is not yet measured on the board. A scan that misses the access point in use can also
  make `wpa_supplicant` leave it for a weaker one: one more reason not to scan on a good link.
  - `bgscan` of `wpa_supplicant` is not used: `simple` goes back to its long interval after a few
    short ones even if the link stays weak, scans on a good link too, and would have to be added to each
    saved network. The driver does carry the signal reports it relies on (`set_cqm_rssi_config`, then
    `cfg80211_cqm_rssi_notify`), but whether the firmware sends them is not yet checked on the board.
- An access point can refuse the board, or accept it and drop it about 30 s later (reason 34 seen on
  the board, too many frames not acknowledged). Two things keep the board from going back and forth:
  - `wpa_supplicant` ignores an access point that failed for 10 s, twice, then 1, 2, 10 and 30 min.
    This list is left alone: it is enough for an access point that refuses each time. When nothing
    else is in range `wpa_supplicant` empties it, so the board never stays without a link because
    of it;
  - it forgets the failures of an access point that accepts the board, so one that accepts then drops
    would be tried at each scan. For this one the supervisor delays its own search: 30 s after a
    lost link or a join that failed, then 1, 2, 4 and 8 min, 10 at most. The scans then follow each
    other as above. Ten minutes on a good link, another network, or an hour without a new delay start
    over. New losses never put the search off beyond ten minutes after the last scan, or 30 s after
    the loss if this is later;
  - a move less than ten minutes after the previous one uses the same growing delay, even when it
    succeeds: otherwise two weak access points would take turns for ever. A move that also lost the
    link counts once. An access point that accepts the board then drops it makes two moves each time,
    there and back: the search comes back 30 s after the first drop, then 2, 8 and 10 min after the
    next ones;
  - the delay holds for every access point, not only the one that dropped the board: a third one waits
    too. A link lost within 30 s of an attempt of the supervisor to join again does not count;
  - after a few disconnect reasons (4, 6 and 7), `wpa_supplicant` goes straight back to the same access
    point without a scan: one that keeps dropping the board this way keeps it.
- Nothing restarts the supervisor. Without it Wi-Fi goes on, but a program that ends is not
  started again until the next boot or `/etc/init.d/S41wifi start`, which first stops what the
  dead supervisor left.
- `/etc/init.d/S41wifi stop` stops everything until the next `start` or boot, and waits for the
  programs to end (10 s each, then KILL), so that `start` may follow at once. Killing
  `wpa_supplicant` alone restarts it.
- The output of `wpa_supplicant` is discarded: its parse errors quote the configuration line,
  which may hold a password. Never add `-K` to it, nor send its output to the log. To read it,
  from the serial console: `/etc/init.d/S41wifi stop`, then
  `wpa_supplicant -i wlan0 -c /data/etc/wpa_supplicant.conf`, Ctrl-C and
  `/etc/init.d/S41wifi start`. Do not copy this output anywhere: it may show a password.
- After a boot, or when several known networks are in range, `wpa_supplicant` picks one by its
  signal, not the last one joined. Forgetting the unwanted one is the only choice today.
- Cable and Wi-Fi can be up together. Nothing chooses between two that work, but
  `ignore_routes_with_linkdown` is set on `eth0`: with the cable unplugged, the kernel leaves
  its route aside and the Wi-Fi one is used.

## Time

One command of the image, run as root, reads and changes the time settings of the board:
`/usr/libexec/melosik/clock <verb> [value]`.

| Call | Effect |
|---|---|
| `status` | prints `zone=<name>`, `network_time=on` or `off`, `synced=yes` or `no`, one per line |
| `zone <name>` | sets the time zone, `Europe/Paris` for example, kept across restarts |
| `network on`, `network off` | starts or stops the network time, now and at the next starts |
| `set <seconds>` | sets the clock to this Unix time (UTC, 2020 to 2099), then the RTC; refused while the network time is on |

The exit code is 0 when the call is done. Otherwise it is not 0, one line on stderr says why, and
nothing has changed. If only the RTC fails, `set` says so on stderr and in the system log
(`melosik-clock`) and still returns 0: the clock is right until the next power cut. A call ends
within 5 s, with or without a network; a second call at the same time waits up to 1 s, then is
refused. `status` never waits.

| File | Content |
|---|---|
| `/data/etc/localtime` | link to a file of `/usr/share/zoneinfo`, whose path gives the name of the zone |
| `/data/etc/timezone` | the same name, as text |
| `/data/etc/ntp-disabled` | there when the network time is off: `S49ntp` then starts nothing |
| `/run/ntp-synced` | the process number of the `ntpd` that has set the clock |

- Zone: the two files are written under another name, flushed to the eMMC, then moved into place,
  the link first. A power cut leaves the old zone or the new one, at worst with the old name in
  `timezone`; the next boot makes both agree. If the second move fails, the old link is put back. A
  program that is running may keep the old zone. The app does not: it takes the name that
  `clock status` gives after each change ([architecture.md](architecture.md#time-settings-and-time-zone)).
- Only `/data` is flushed (`sync -f`): during an update, a flush of everything could take longer
  than the call may last.
- `/etc/localtime` is a link to this link: a program that follows only the first one gets the right
  time but no name. `clock status` gives the name.
- A zone name with a dot is refused, so no name leads out of the zone folder. The names under
  `right/` are accepted but not to be used: they count the leap seconds, and the board would show
  a time 27 s late.
- An update may drop or rename a zone: at boot, `S00data` replaces a link that leads nowhere with
  `Etc/UTC` and logs it. It also writes the name of the link into a `timezone` that is missing, empty
  or different: the programs follow the link.
- `synced` is `yes` once `ntpd` has set the clock since the service started, and `no` again when it
  loses its servers. `ntpd` runs the `ntp-rtc` hook without waiting for it, so the process number
  tells a late hook of a stopped `ntpd` from a current one. This number must also be that of a
  process named `ntpd`: once `ntpd` has died, another program may get it.
- During a name lookup, `ntpd` only acts on a stop signal when the lookup ends, about 10 s without a
  network: `S49ntp stop` kills it after 1.6 s. `S49ntp start` waits up to 1 s for `ntpd` to be there;
  after that it kills what it launched and fails, so that no `ntpd` runs after a refused call.

## Logs

`syslogd` keeps the log in a ring of 128 KiB in RAM, read with `logread`. It is the only place
written line by line. The ring is lost at each restart, and a fault of the night is often found
after one, so `/usr/libexec/melosik/log-keep` (started by `S03logs`) copies it compressed to
`/data/log/`:

- at a clean stop or restart, and every ten minutes, only if the ring has changed: the eMMC is
  not written otherwise. A power cut loses at most the last ten minutes;
- `log.gz` is the copy of the current start, `log.1.gz` to `log.3.gz` those of the three before
  it. A start that saved nothing drops none;
- at most 192 KiB of ring per file before compression, so under 1 MB in all;
- a file is written aside, synced, then moved over the old one. `gzip` runs at the lowest
  priority, and a copy waits 30 s at most for one in progress, so a stop cannot hang on it;
- nothing is written when `/data` is not mounted, is read-only or is the tmpfs stand-in. On a
  full `/data` the previous copy stays.

Read them with `zcat /data/log/log.gz`. The copy holds what the ring holds, which includes
names of networks and addresses: remove them before passing it on.

## Flash and console

The agent has no access to the board: each system task delivers a validation protocol for the
human (see the luckfox-bsp skill). What follows is for the Pico Ultra W.

### Flash over USB-C

This writes the whole eMMC layout and slot A. It is needed for a blank board, a new partition
layout, or a board whose environment or U-Boot is lost.

1. Unplug the board, hold BOOT, plug USB-C, release BOOT. `lsusb` lists `2207:110c`: the boot ROM
   waits for a loader.
2. Use `rkdeveloptool` 1.32, the Debian trixie package, in a container that sees
   `/dev/bus/usb` (`docker run -v /dev/bus/usb:/dev/bus/usb --device-cgroup-rule 'c 189:* rmw'`)
   and the `flash/` folder of the image. The `rkdeveloptool` 1.2 and the `upgrade_tool` 1.54 of the
   SDK do not know the `LDR ` header of our `download.bin`.
3. `rkdeveloptool db download.bin` loads the loader into RAM, once: a second `db` fails until the
   board is unplugged. `rkdeveloptool rfi` tells whether it already runs.
4. `rkdeveloptool wl <first sector> <file>` for each line of `partitions.txt` that names a file.
   Only these sectors are written: `boot_b`, `rootfs_b` and `data` keep what they held.
5. Read each partition back before the restart: `rkdeveloptool rl <first sector> <length> <file>`,
   then compare with `cmp -n <size of the image>`. The length is in bytes, a multiple of 512, where
   `wl` counts sectors. The tool can end with 0 after a failure: read its output too.
6. `rkdeveloptool rd` restarts the board.

### Serial console

115200 baud, 8N1, 3.3 V levels, on header 1: pin 8 is the board's TX, pin 10 its RX, pin 9 the
ground. Login `root`, without password on a development image. The port is `ttyFIQ0`: a serial
break opens the kernel's FIQ debugger instead of reaching the shell, so never send one.

### Writing an image on the other slot

No cable and no BOOT button, and the running slot stays as a fallback. `rauc.slot=` in
`/proc/cmdline` names the running slot; never write that one. For slot B, from the host, with
`boot.img` and `rootfs.img` of the flash set. The first line leaves only the running slot in the
order: a power cut during the copy, or a copy that failed, must not lead to a half-written slot.

```sh
ssh root@<board> 'fw_setenv BOOT_ORDER A && fw_printenv BOOT_ORDER'
ssh root@<board> 'cat >/dev/mmcblk0p5' <boot.img
ssh root@<board> 'cat >/dev/mmcblk0p7' <rootfs.img
ssh root@<board> 'sync; echo 3 >/proc/sys/vm/drop_caches'
ssh root@<board> "head -c $(stat -c %s boot.img) /dev/mmcblk0p5 | sha256sum"
ssh root@<board> "head -c $(stat -c %s rootfs.img) /dev/mmcblk0p7 | sha256sum"
sha256sum boot.img rootfs.img
```

Only when both sums are those of the files, on the board, the order last:

```sh
fw_setenv BOOT_B_LEFT 3
fw_setenv BOOT_ORDER "B A"
reboot
```

To write slot A (p4 and p6) from a running slot B: the order `B` before the copy, then
`BOOT_A_LEFT` and the order `"A B"`. The images are not copied to
`/tmp` first: the rootfs is larger than this tmpfs. Nothing checks a signature or a version on
this path; the normal one is [`rauc install`](#ab-update).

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
read on SARADC_IN0, to which nothing is wired. `0002` makes it load the FIT from the partition
named by `boot_part`, set by the A/B boot script. The kernel has no patch: the build copies the
board DT, its config fragment and the [boot logo](#what-the-screen-shows) into its sources.

`src/system/patches/<package>/*.patch` are applied by Buildroot (`BR2_GLOBAL_PATCH_DIR`).
Buildroot patches a package only when it extracts it, so `build-image.sh` extracts BusyBox again at
each build, and fails when a patch of the folder was not applied. The BusyBox patch fixes `read`
in ash 1.38.0: once a trap has run for a caught signal, every later `read` of the shell spins at
100 % CPU. `supervise` reads files after its TERM trap. The container of the script tests builds the
same version with the same patch, and `image.py check` fails when the image has another version: a
new Buildroot changes both. Once its BusyBox has the fix, delete the `.patch` file; the builds
work with no patch, but the container copies the folder, so keep it in git with a `.gitkeep`.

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
- Backlight: the board DT adds `backlight = <&backlight>` to the SDK's `panel` node. The DT is built
  with symbols (`dtc -@`), so every labelled node has a phandle, and `pwm-backlight` then stays off
  at probe, waiting for a panel driver to turn it on. Without the link the VOP scans the picture out
  behind a dark screen; `echo 0 >/sys/class/backlight/backlight/bl_power` lights it by hand.
  `image.py check` fails when the enabled `simple-panel` does not name an enabled `pwm-backlight`,
  when that one does not start at 0, or when no init script lights it before `S00data`
  ([What the screen shows](#what-the-screen-shows)).
- Touch: the GT911 takes its I2C address from its INT line when reset is released, 0x14 high,
  0x5d low. The board DT gives the SDK's node `irq-gpios` and `reset-gpios`, so the driver redoes
  this at each start and the address does not depend on the state a restart left the lines in.
  Both are `GPIO_ACTIVE_HIGH`: the driver writes logical values, and the SDK's active-low reset
  would invert the sequence. With both lines the driver also looks for `goodix_911_cfg.bin`, which
  the image does not have: `Direct firmware load ... failed with error -2` is expected, and the
  chip keeps its own configuration. `image.py check` fails when an enabled `goodix,gt911` node
  lacks a line, has one active low, names another INT pin than its interrupt, or has a `reg` other
  than 0x14 or 0x5d. On an image without the two lines, a chip stuck at 0x5d is brought back by
  hand (GPIO 3 is INT, 4 is reset):

  ```sh
  cd /sys/class/gpio
  echo 3 >export; echo 4 >export
  echo low >gpio4/direction; usleep 20000
  echo high >gpio3/direction; usleep 1000
  echo high >gpio4/direction; usleep 8000
  echo in >gpio4/direction
  echo low >gpio3/direction; usleep 60000
  echo in >gpio3/direction
  echo 3 >unexport; echo 4 >unexport
  echo 3-0014 >/sys/bus/i2c/drivers/Goodix-TS/bind
  ```
- **I2S0 is not free**: pins 64 to 71 (GPIO2_A0 to A7) are `lcd_d8` to `lcd_d15` of the RGB
  screen. Hence the USB audio bridge (D-30).
- USB: `&usbdrd_dwc3` is `dr_mode = "peripheral"` in the SDK; the board DT sets
  `dr_mode = "host"` for the RP2040 bridge on the USB-A port, and the kernel fragment
  `melosik.config` builds in the xHCI host and `snd-usb-audio`. The USB-C port then no longer
  serves ADB; download mode is in the boot ROM and is not affected. A switch chip routes the
  single USB port to USB-C whenever USB-C is powered
  ([Luckfox wiki, Pico Ultra USB page](https://wiki.luckfox.com/Luckfox-Pico-Ultra/USB), read on
  2026-12-21): the bridge is seen only while the board takes its 5 V from the pins.
- Sound card: card 0 is the SoC's codec, unused. The udev rule
  `/etc/udev/rules.d/60-melosik-audio.rules` names the bridge's card `bridge` from its VID:PID
  (1209:0001), whatever its number, and `/etc/asound.conf` makes it the default device of
  `aplay`, `amixer` and `speaker-test`, which the image carries (alsa-utils) for the board
  checks. alsa-lib opens that device through `dmix`, which takes its clock from the PCM timer: the
  kernel needs `CONFIG_SND_PCM_TIMER=y`, or it fails with "unable to open timer". The file must
  write `defaults.pcm.!card`: the entry is a number in `alsa.conf`, and without the `!` a name is
  refused, which drops the whole ALSA configuration: every device then fails to open, `hw:` ones
  included. `bin/test <worktree> update_scripts` loads it with a real alsa-lib.
  `image.py check` fails when `audio.output` names a card id no udev rule sets or whose
  rule does not match the bridge's VID:PID (read from the firmware), when `asound.conf` is
  missing, lacks `defaults.pcm.!card` or `defaults.ctl.!card`, or names another card, when one of
  these tools is missing, and for a USB card, when no enabled `snps,dwc3` node is in
  `dr_mode = "host"` (no ID pin or role switch on that port: `otg` is refused) or
  `CONFIG_SND_USB_AUDIO` is off; and when `asound.conf` names a default card while
  `CONFIG_SND_PCM_TIMER` is off.
- The bridge's diagnostics serial port ([bridge README](../../src/bridge/README.md#diagnostics))
  is `/dev/melosik-bridge` on the board, a link the udev rule
  `/etc/udev/rules.d/60-melosik-bridge-port.rules` sets from the bridge's VID:PID, whatever
  number the kernel gave to the `ttyACM` port (`CONFIG_USB_ACM=y`). The check fails when
  `audio.output` is the bridge and the option is off, and when no rule links `audio.status_port`
  to the bridge. The board uses the port too, found in sysfs without the link, to
  [update the firmware](#bridge-firmware), and the app listens to it for the
  [errors of the amp](audio.md#errors-of-the-amp-in-the-log) (`audio.status_port`).

Partitions (`board/pico-ultra-w/env.txt`, `blkdevparts` passed by U-Boot):

| Partition | Device | Size | Contents |
|---|---|---|---|
| env | — | 32 KiB | U-Boot environment |
| idblock | — | 512 KiB at 32 KiB | SPL and DDR init |
| uboot | — | 256 KiB | U-Boot |
| boot, boot_b | p4, p5 | 32 MiB each | kernel and DTB (FIT) |
| rootfs, rootfs_b | p6, p7 | 512 MiB each | squashfs |
| data | p8 | rest of the 8 GB | ext4 |

The flash set fills slot A; slot B is written by the first update: [A/B update](#ab-update).
`post-image.sh` writes the flash set in `flash/`: `download.bin`, `env.img`, `idblock.img`,
`uboot.img`, `boot.img`, `rootfs.img`, and `partitions.txt` (name, first sector, size in
sectors, file) for the Luckfox flash tools. With the RAUC update stack, built on the host:
`boot.img` 3829 KiB, `rootfs.img` 39452 KiB (40398848 bytes), `melosik.raucb` 43395 KiB.

Rootfs: squashfs with zstd, mounted read-only by the kernel (`root=/dev/mmcblk0p6 ro`).
Squashfs rather than ext4 read-only: it cannot be remounted read-write by mistake, it is about
half the size, and RAUC writes a whole image per slot anyway. The mount points of `/etc/fstab` have
to be in the image: `post-build.sh` creates `/data`, since git does not keep an empty folder in the
overlay, and `image.py check` fails when one is missing. Writable state lives on `/data`:
- `S00data` checks `/dev/mmcblk0p8` at every boot, in this order:
  1. An ext4 primary superblock: `e2fsck -p` first; when it gives up (exit 4 or more),
     `e2fsck -fy`. The device has no administrator to run that by hand, and `-y` keeps more of
     `/data` than a tmpfs at every boot; files it detaches go to `lost+found`, and
     `/run/data-repaired` tells the app that a `-y` repair happened
     (`paths.data_repaired`: the Settings page says that some settings may be missing).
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
  the app (`paths.data_unavailable`: the Settings page warns), and it wins over `/run/data-repaired` when both exist. Then, unless `/data` is
  read-only, `S00data` creates `/data/etc`, `/data/var` and `/data/melosik`. fstab mounts
  `/data` with `errors=remount-ro`.

  In `/data/etc`, `S00data` removes the `wpa_supplicant.conf.tmp-*` files a power cut leaves
  during a save. It installs the default `wpa_supplicant.conf` when the file is absent, and
  when it has no `ctrl_interface` line: without it, neither the app nor `wpa_cli` reaches the
  daemon. The new file is synced before it takes the name. The replaced file, unless empty, is
  kept once as `wpa_supplicant.conf.damaged` (mode 600, may hold passwords, never logged); a
  later damaged file does not overwrite it. A file with the line is never replaced, even if it
  was cut further down: `wpa_supplicant` may then refuse it at each start, and Wi-Fi stays down.
  Recovery, from the serial console or over Ethernet: `/etc/init.d/S41wifi stop`,
  `rm /data/etc/wpa_supplicant.conf`, `reboot`. The boot installs the default file, and the
  networks have to be joined again.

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
  `/data` on a tmpfs, anything else is formatted. The flash leaves that partition as it is; the
  on-board protocol runs the recovery on it before the first boot of a new layout.
- `/etc/localtime`, `/etc/timezone`, `/etc/dropbear` (host keys), `/root/.ssh` and the seedrng
  seed are links into `/data`; the time zone defaults to `Etc/UTC`, the zone files are in the
  image ([Time](#time));
- `/tmp` (32 MiB), `/run` (8 MiB) and `/dev/shm` (8 MiB) are tmpfs; `/var/log` goes to the
  BusyBox syslog ring buffer (`logread`), copied to `/data` now and then ([Logs](#logs)).

Init: BusyBox init and `/etc/init.d` scripts, enough for a handful of services; systemd costs
RAM and boot time the board does not have.
- Interface names: the scripts name `eth0` and `wlan0`, as the kernel does. eudev's
  `80-net-name-slot.rules` would rename them after their MAC address (`enx…`, `wlx…`), so
  `/etc/udev/rules.d` holds a file of the same name without any rule. `image.py check` fails when a
  rule of the image renames an interface that an init script names.
- Network: `udhcpc` on `eth0` while a cable is plugged; Wi-Fi with `wpa_supplicant` on `/data/etc/wpa_supplicant.conf`
  and `udhcpc` on `wlan0`, renewed or restarted by `wifi-dhcp` ([Network](#network)). Not iwd: it needs D-Bus and the kernel crypto API, and
  `wpa_supplicant` is what the AIC8800 driver is tested with.
- Time: BusyBox `ntpd` on `pool.ntp.org`, on or off by command ([Time](#time)). Hostname `melosik`.
- SSH (development image): dropbear; `touch /data/etc/ssh-disabled` turns it off at the next
  boot.
- App: init runs `/usr/libexec/melosik/supervise` once the init scripts are done (`respawn` line
  of `/etc/inittab`, added by `post-build.sh`), which runs
  `melosik --config /etc/melosik/melosik.toml --ready-file /run/melosik/ready`, sends its log to
  syslog and restarts it with a back-off (1 s doubling to 32 s). It never reads the log: the
  [ready file](architecture.md#watchdog-and-app-alive) says that the app runs, whatever
  `log.level` is. Nor does it wait for the `logger` that reads it: that one has the restart delay
  to pass the last lines on, and is then ended, so a blocked syslog holds no restart.
  `/run/melosik/log` is the named pipe to `logger`, not a file to read: the messages are in
  `logread`.

  `S99melosik stop` waits for it to exit (10 s, then KILL and up to 3 s more
  for the process to go) before `S00data` unmounts `/data`. The app stays stopped until
  `S99melosik start` or the next boot: the stop leaves `/run/melosik-stopped`, and the
  `supervise` that init brings back only waits while that file is there. One window of a few
  microseconds remains: if `supervise` has died during a launch and the stop writes the file
  between the test of it and the `exec` of the app, the app starts although stopped.

  What `supervise` does with a start, all times read from `/proc/uptime`:

  | What it sees | What it does |
  |---|---|
  | no ready file 40 s after the launch | KILL. The app bounds its own start only once its config is read and its display chosen; its 30 s limit ends first and logs the step it is stuck at, unless `system.watchdog_s` is above 40 s |
  | ready file there, process alive | nothing; it looks every 5 s |
  | process gone | logs the exit code, restarts it after the back-off |
  | ready file gone, or main thread ended, and the process still there | the app is ending: 10 s to go, then KILL |
  | still there 10 s after the KILL | logs that it cannot be killed, then, once the board has been up for 5 minutes, stops feeding the [hardware watchdog](#hardware-watchdog), `sync` and `reboot` (without `sync` when the hardware watchdog [may still be fed](#hardware-watchdog)). If the process goes in the meantime, it is restarted instead |

  "Gone" means that the shell has reaped the process: `/proc/<pid>` no longer exists or has
  another parent (another start time, for an app taken over from a previous `supervise`). A
  process with a thread stuck in the kernel (state `D`) keeps its entry, as `Z` when the main
  thread has ended; `kill -0` still succeeds on it, and `wait` would never return.
  Five minutes leave the time to log in over SSH after each reboot of a board that does it every
  time.

  If `supervise` itself ends (killed, script error), init starts it again, at most once a second.
  The new one takes over the app that the previous one left rather than restart it: an alarm
  that rings goes on without a gap, where a restart would cut the sound until the app is back
  ([alarm.md](alarm.md#after-a-restart)). It knows the app from `/run/melosik/app`, the number and the start time
  of its process, so a reused number is not mistaken for it. An app taken over gets the same
  bounds, its 40 s counted from the takeover, and its exit code is logged as unknown.
  `supervise` runs with `oom_score_adj` -1000 and sets the app back to 0: short of memory, the
  kernel ends the app, which comes back, rather than what brings it back.

  Not covered: a fork that fails in init itself. BusyBox then never runs the line again before
  the next boot.

Board config: `src/system/melosik/enclosure-a.toml`, installed as
`/etc/melosik/melosik.toml`. Its audio output is the bridge, `hw:CARD=bridge,DEV=0`, with its
`PCM` control as the mixer ([audio.md](audio.md#amp-and-bridge)).

Wi-Fi firmware: the AIC8800DC firmware comes from the SDK driver tree, which carries no
license file for it. Images are published with it as the SDK ships it (D-35,
[DECISIONS.md](../DECISIONS.md)).

Boot time and image size: not measured yet; the build prints the size of `boot.img` and
`rootfs.img`, the on-board protocol measures the boot.

### Bridge firmware

The image holds the firmware of the RP2040 bridge and writes it over USB, without opening the
enclosure. The firmware of the bridge is then always the one of the running slot.

| File | Contents |
|---|---|
| `/usr/lib/melosik/bridge/` | `melosik-bridge-grb.uf2`, `melosik-bridge-rgb.uf2`, `version`, `SHA256SUMS` |
| `/etc/melosik/bridge.conf` | `led=grb` or `led=rgb`: the build that the bridge of this board takes |
| `/usr/bin/melosik-bridge` | the tool, `src/bridge/update/` |
| `/data/melosik/bridge-tries` | the version being tried and how many times |
| `/run/melosik-bridge.log` | what the last start did, also in the system log |

**Version.** `src/bridge/version.sh` prints `<version of Cargo.toml>+<12 hex digits>`, a hash of
the sources of the firmware, uncommitted changes included. It changes with `core/`, `firmware/`,
`.cargo/`, `Cargo.toml` or `Cargo.lock`, not with each image: two images with the same firmware
write nothing. The build adds the LED order, for example `0.1.0+59f99536522d.grb`. The bridge
gives this text as its USB serial number, read in sysfs without opening the device, and at the end
of its [status line](../../src/bridge/README.md#diagnostics). Three consequences:
- the tool shares `Cargo.lock` with the firmware: a change of its dependencies changes the version;
- the Rust toolchain is not in the hash: a new one alone does not reach the bridge;
- a firmware built without `bin/build` says `0.1.0+dev.<led>`, which no image has.

**When.** `S98bridge` runs `melosik-bridge update` before the app opens the sound card. The bridge
is written when its version differs from the one of the image, older or newer, so a fallback to the
other slot takes its firmware back too. A bridge that reports no version, as before this mechanism,
is updated as well. A firmware flashed by hand is replaced at the next start unless it is the one
of the image.

**How.** The tool sends `bootsel` on the serial port of the bridge, which stops the amp and
restarts in the bootloader of the RP2040's ROM, then speaks its PICOBOOT protocol. The ROM
only starts a flash whose first 256 bytes carry the right checksum, so the order is:
1. erase the first sector: from here on, a power cut leaves the bridge in its bootloader;
2. erase, write and read back every other sector;
3. write and read back the first sector, its first page last;
4. restart, and wait for the bridge to come back with the expected version.

After a cut the next start finds the bootloader and finishes the work. One window is left: a cut
in the very first moment of the erase of step 1 may leave a page that still passes its checksum.
During the whole update the RP2040 drives no pin, and the resistors of the
[bridge board](../../hw/bridge-board/README.md) keep the amp muted and disabled. The jumper wiring
ties the enable line to GND instead: there the amp stays enabled in the bootloader and may click.

**What it touches.** Only `1209:0001` with the manufacturer and product names of the bridge, or the
bootloader `2e8a:0003`. A bootloader does not say which board it is on: with more than one
device, bridge or bootloader, nothing is written.

**Bounded tries.** Each try is recorded in `/data`, synced, before the bridge is touched. One start
makes up to three for one version, power cuts included, 1.5 s apart. Once they are used up, or when
`/data` cannot be written:
- a bridge that runs keeps its firmware: it still plays;
- a bridge in its bootloader gets one try at each start, not counted. In that state the radio and
  the local alarm are mute, and its BOOT button is out of reach in the enclosure, so it is never
  given up.

Then the app starts and the log says why. The count goes back to zero once the bridge runs the
version of the image, and another version has its own three tries. The way out by hand is
`melosik-bridge flash <file>`, which does not count.

**Bounded time.** What the app waits for, at most:

| Case | Delay |
|---|---|
| bridge already at the version of the image | one read of sysfs |
| no bridge on the bus | 3 s |
| update | 60 s for the writes, all tries of one start together, then 10 s for the bridge to come back |
| tool stuck in a USB transfer | 80 s: `S98bridge` ends it at 75 s, kills it 5 s later |

A new try starts only with 20 s left of the 60. The 5 minutes of
[Confirmation and fallback](#confirmation-and-fallback) stay out of reach: `image.py check` refuses
a limit of `S98bridge` above a third of them. The time of a real update is not yet measured on the
board.

**Firmware that does not start.** A firmware that fails before USB works cannot take `bootsel`.
The bridge counts its runs that end in a panic or a watchdog reset before the host has configured
it; after five in a row, about 5 s, it goes to the bootloader by itself, and the tool or the next
start writes again. A missing host is not a failure. The guard cannot catch a crash in the clock
setup that comes before it, nor a firmware that configures USB and then fails each time: the
first needs the BOOT button.

**By hand**, over SSH:

```sh
melosik-bridge status                        # version of the bridge, of the image, tries used
melosik-bridge update                        # what the start does
melosik-bridge flash <file.uf2> [--force]    # any file; --force also takes one of another build
```

Stop the app first (`/etc/init.d/S99melosik stop`): it holds the sound card, which goes away.
`update` and `flash` hold a lock, `/run/melosik-bridge.lock`: a second run says that another one is
under way and writes nothing. `--force` with a file that is not a bridge firmware may leave the
bridge out of reach of everything but its BOOT button.
The exit code is 0 when the bridge runs what was asked, 1 when it does not, 2 for a wrong command
line.

**Why a tool of our own.** picotool was the other candidate:

| | picotool 2.1.1 | `melosik-bridge` |
|---|---|---|
| Size on the board | 1525 kB, plus libusb 160 kB and libstdc++ 2249 kB if absent ([Debian trixie, armhf](https://packages.debian.org/trixie/picotool), installed sizes read on 2026-12-27) | 450 kB, glibc only |
| Build | C++, a Buildroot package to write, the pico-sdk sources and libusb | 8 s, in the container and the workspace of the firmware |
| Write order | no option sets it | first sector last, checked by a test |
| Rules above | a script around it | in the tool, tested against a fake bootloader |
| Licence | BSD-3-Clause, libusb LGPL-2.1-or-later | GPL-3.0-or-later, crates checked by `cargo deny` |

The USB access is the `nusb` crate, in pure Rust. The notices of the firmware and of the tool are
in the image, `/usr/share/doc/melosik/NOTICES-bridge-firmware.txt.gz` and
`NOTICES-bridge-tool.txt.gz`.

`image.py check` recomputes the checksums, checks that each UF2 carries the version of the
`version` file with its own LED order, that `bridge.conf` names one of the two, and that the tool
runs on the board's libraries.

### Controls

The kernel makes one evdev device of the bridge's HID function, named after its USB strings:
`Melosik Melosik USB-I2S bridge`. `/etc/melosik/melosik.toml` reads it by that name, since
`/dev/input/eventN` changes when the bridge is plugged back.

| Control | HID usage | evdev |
|---|---|---|
| snooze pad | Consumer 0x32, Sleep | `KEY_SLEEP` |
| standby button | Consumer 0x30, Power | `KEY_POWER` |
| encoder push | Consumer 0xCD, Play/Pause | `KEY_PLAYPAUSE` |
| encoder, one step (one or two a detent, by the part) | Generic Desktop 0x37, Dial, relative | `REL_DIAL`, ±1 |

- Kernel: `CONFIG_HID`, `CONFIG_HID_GENERIC` and `CONFIG_USB_HID`, all off in the SDK, are set in
  `melosik.config`.
- Debounce, quadrature and the keys held at start or at unplug are handled by the bridge:
  [bridge README](../../src/bridge/README.md#front-panel).
- Without the bridge, or while USB-C is powered, there is neither sound nor button: the touch
  screen stays. The app tries the device again every 2 s: a bridge that comes back is read within
  about 2 s. The inputs that read it share one listing of `/dev/input`.
- `image.py check` fails when one of the four controls is missing from the config, when an input
  reads another device than the bridge, a code or an axis the bridge does not send (name and usages
  are read from its firmware), when one of the three kernel options is off, and when an `adc-keys`
  node is enabled.

### Discharge curve of the battery

`battery.curve_mv` ([config.md](config.md#battery-absent-no-battery-indicator)) belongs to one
pack under one load. The values of enclosure A are measured on the board, 2026-12-28/29, on one
discharge from the full pack to the cut, and rounded to 10 mV:

- 100 % is 12 264 mV, 15 minutes after the charger was pulled. The voltage falls fast until then,
  from 12 380 mV, for about 50 mAh.
- 0 % is 8.5 V, 12 minutes before the power went off, at 8 208 mV.
- Between the two, 3.6 Ah in about 18 hours, at 0.2 A on average.
- The record has a hole from 11 568 to 11 468 mV. The charge given there, 122 mAh, is estimated from
  the slope on both sides. With nothing or twice as much there, the percentage moves by less than
  3 points.

Another load moves the voltage: when the light went down near the end, the current fell from 230 to
170 mA and the voltage rose by 48 mV. Loud music is not in the record: the voltage drops under its
load, so the low battery alert may come earlier.

The app takes less than 50 mA out of the pack as mains. The reading closest to that bound is
-133 mA, with the backlight at 51 out of 255; the current with the screen off is not measured.

To record the curve of a pack, over one full discharge (several hours, the board goes off at the
end):

1. Charge the pack to the end, and leave the board on mains.
2. Do not start if `/run/data-unavailable` exists on the board: `/data` is then in RAM, and the
   record is lost at the power cut. Otherwise `mkdir -p /data/bench`, put this script there as
   `gauge-log.sh` and start it with `nohup sh /data/bench/gauge-log.sh >/dev/null 2>&1 &`, so that
   it outlives the SSH session. It writes a line every 30 s: time, mV, mA, backlight. Stop it
   before a reboot: it keeps a file of `/data` open.

   ```sh
   #!/bin/sh
   OUT=/data/bench/discharge.txt
   h=$(dirname "$(grep -l ina219 /sys/class/hwmon/hwmon*/name)")
   while :; do
       echo "$(date +%s) $(cat "$h/in1_input") $(cat "$h/curr1_input") $(cat /sys/class/backlight/*/brightness)" >>"$OUT"
       sync "$OUT"
       sleep 30
   done
   ```

3. Unplug the charger. Keep the load of ordinary use, as even as possible: music at the usual
   volume, the screen lit. Do not plug the charger again before the module cuts the power.
4. Plug the charger, start the board and copy the record to the PC before starting the script
   again: `ssh root@<board> 'cat /data/bench/discharge.txt' > discharge.txt`.
5. `python3 src/system/scripts/battery_curve.py discharge.txt` prints the `curve_mv` line to put
   in the board config. It sums the current over time from 100 %, the first reading 15 minutes
   after the charger is pulled (`--settle`, in seconds), to 0 %, 8.5 V (`--empty`, in mV) or the end of
   the record, whichever comes first. It refuses, with the line at fault, a clock set during the
   record, a hole of more than five minutes and a charger plugged in. It warns when the first line
   already discharges: the pack may not have been full.

The record must have the sign of the INA219 of this board: negative while discharging.

## A/B update

RAUC 1.15 from Buildroot, without its D-Bus service: `rauc install` and `rauc status` run
directly as root. Its mount points are under `/run/rauc` (`mountprefix`): the default,
`/mnt/rauc`, cannot be created on the read-only rootfs.

Checked on the board on 2026-12-26: a local bundle, installed with `rauc --mount=/run/rauc
install`, wrote `boot_b` and `rootfs_b`, both read back equal to the images, and U-Boot then
started slot B with the env that `fw_setenv` and RAUC had written. A bundle read from a URL had
its signature checked and both images read in full through NBD (`rauc info` and `rauc mount`,
not an install). The on-board protocol of the rest is in the task notes.

A board running an image up to `0.1640.0` has no `mountprefix`: its next update needs
`rauc --mount=/run/rauc install <bundle>`, and its update service cannot install one.

### Slots and boot selection

| RAUC slot | Partition | Boot name | Parent |
|---|---|---|---|
| `rootfs.0` | p6 `rootfs` | A | |
| `rootfs.1` | p7 `rootfs_b` | B | |
| `boot.0` | p4 `boot` | | `rootfs.0` |
| `boot.1` | p5 `boot_b` | | `rootfs.1` |

The SDK U-Boot has no `bootcount` and no `boot_fit` argument for the partition: it reads the
FIT image from the partition named `boot`. Two changes make it A/B:
- a one-line patch (`board/pico-ultra-w/uboot/0002-…`) reads the partition from the env
  variable `boot_part` when it is set; recovery mode still uses `recovery`;
- `bootcmd` lives in the env partition (`env.txt`) instead of the U-Boot binary, so that
  RAUC's variables sit next to it. The SDK only reads and saves the variables listed in
  `CONFIG_ENVF_LIST`; the fragment `uboot/melosik.config` adds `bootcmd`, `BOOT_ORDER`,
  `BOOT_A_LEFT` and `BOOT_B_LEFT`, and `setexpr`.

A freshly flashed env has `BOOT_ORDER=A`: slot B is empty, so it is not in the order and never
boots. It enters the order only when `rauc install` writes it, first with 3 tries
(`boot-attempts-primary`); `rauc status mark-bad` takes a slot out of it.

At each boot, the script walks `BOOT_ORDER` and takes the first listed slot with tries left; a
slot not listed never boots, whatever its counter. It decrements that counter, saves the env,
then boots the slot's FIT with `root=` and `rauc.slot=` set in `sys_bootargs`. The counter is
saved before the kernel starts: a slot that hangs or is cut off during its boot has used its
try. When every listed slot is out of tries, the counters go back to 3 and the board resets
on the first slot of the order: a device whose slots failed three times each keeps trying
rather than stopping, since an alarm clock that stops booting is worse than one that loops.
An order that names no known slot (damaged env) is set back to `A`.
`rauc status mark-good` sets the booted slot's counter back to 3 (`boot-attempts`).

The script compares a counter as text, with `0` and `0x0`. `setexpr` leaves `0x2`, and U-Boot's
`test` reads its numbers in base 10, where `0x2` is 0: with `test -gt 0` a slot would have one try
instead of three, and the guard below would restart the board without end. `image.py check` refuses
a numeric comparison, and `src/system/scripts/test_bootcmd.sh` runs the script itself, with the
U-Boot commands simulated, together with the board's `slot.sh`.

Both bootargs carry `panic=5`: the SDK kernel has `CONFIG_PANIC_TIMEOUT=0`, so without it a
kernel panic (rootfs that does not mount, init that dies) would hang the board instead of
resetting it into the next try.

Env layout, changed from the SDK default: two copies of 16 KiB in the 32 KiB env partition
(`CONFIG_ENV_OFFSET_REDUND`). The script writes the env on every boot; a power cut during
that write leaves the other copy, which U-Boot reads when the first fails its CRC. Linux
writes the first copy only (`/etc/fw_env.config`): if that write is cut, U-Boot boots on the
second copy, which has the previous counters.

An update writes the slots, not the env partition: a board already flashed keeps its `bootcmd`. To
change it, flash over USB-C, or write that one variable from Linux. From the host, at the root of
the repository:

```sh
python3 -I src/system/scripts/image.py bootcmd src/system/board/pico-ultra-w/env.txt >bootcmd.txt
ssh root@<board> 'cat >/tmp/bootcmd.txt' <bootcmd.txt
ssh root@<board> 'fw_setenv -s /tmp/bootcmd.txt && fw_printenv bootcmd'
```

The last command must print `bootcmd=` and the text of `bootcmd.txt` after its first word. The
script takes effect at the next boot, where U-Boot copies it to the second env copy when it saves
the counters. If the write is cut, U-Boot boots on the second copy, with the previous script. This
procedure is not yet checked on the board.

`build-image.sh` checks that every line of the U-Boot and kernel fragments reached the
`.config`: a dropped line (unmet dependency) would change the env layout without an error.
`image.py check` compares `system.conf`, the boot script and `fw_env.config` to the
partition table, both env copies and their CRC, checks that `BOOT_ORDER` starts as `A`, that
the script only boots listed slots and that both bootargs carry `panic=`, and fails on any
private key (PEM, encrypted PEM or DER) in the rootfs or in `boot.img`.

### Confirmation and fallback

A slot is confirmed when the app, once alive, runs `rauc status mark-good` (its
`system.healthy_command`, [architecture.md](architecture.md#watchdog-and-app-alive)). U-Boot
alone only catches a slot that does not reach Linux; a slot whose kernel boots but whose app
never comes up would stay forever. `S94confirm` closes that gap: five minutes after the boot,
`/usr/libexec/melosik/confirm-guard` checks the booted slot and, when it is not confirmed and
another slot of `BOOT_ORDER` has tries left, logs it and reboots. Each such reboot uses one of
the 3 tries, so a broken slot falls back to the other one after about 15 minutes.

The guard never reboots a board that has a single slot in its order, or whose other slot is
out of tries: there is nothing to fall back to, and a freshly flashed board whose app does
not confirm would otherwise reboot every five minutes.

`supervise` also reboots, the same way (`/usr/libexec/melosik/reboot.sh`), when the app cannot
be killed (above), on a single slot too: the app is dead there, and only a reboot brings the
alarm back. When both want to, `supervise` goes first: it counts 5 minutes from the kernel
start, the guard from its own. The effect on the slot is the same, one try used by an
unconfirmed slot, and a second `reboot` during the shutdown changes nothing. Both first stop
the feeding of the hardware watchdog, so that the reboot takes place even if the shutdown hangs
([below](#hardware-watchdog)). The guard reads the env on the eMMC before it decides: on an eMMC
that no longer answers it never gets that far.

"Confirmed since this boot" is read from the env, without a state file: U-Boot decrements the
counter at each boot and `mark-good` writes it back to `boot-attempts`, so the booted slot is
confirmed when its counter equals `boot-attempts`. The counter has two forms: U-Boot's `setexpr`
leaves `0x2`, RAUC writes `3`, in hex without a prefix. `slot.sh` reads both; the second is taken
as decimal, which holds while `boot-attempts` stays below 10. `image.py` checks
that `boot-attempts` and `boot-attempts-primary` are equal, between 1 and 9, and equal to the
value the boot script resets the counters to.

The app confirms the slot through `system.healthy_command` ([architecture.md](architecture.md),
"Watchdog and app alive"); without it no slot is ever confirmed: a freshly flashed board stays
on A (single slot, no guard reboot) and never installs an update (see below).

A version the app has confirmed once is confirmed again as soon as it runs, without the sound
card or the display ([architecture.md](architecture.md#watchdog-and-app-alive)). A board whose
audio bridge is unplugged, or whose screen has died, thus keeps its version and is not rebooted
by the guard. An app that does not run is still not confirmed. The record is
`/data/melosik/confirmed.toml`: without `/data`, or before the first confirmation by a version
that writes it, the app asks for both.

The two are not confirmed at the same time either: a version confirmed before is 5 s after
`running`, or a few seconds later when the UI or the alarm task is late to beat; a new one 60 s
after the start of the app at the earliest, or twice `system.watchdog_s` when that is longer.

A new version is different: installed while the sound card is missing or the configured screen
does not open (by the automatic update too, which can now run in that case), it is not
confirmed, falls back after three tries, and is not installed again (`update.installed`,
[below](#download-and-install)).

The price is that a version confirmed before which has gone bad but still runs stays confirmed,
and nothing falls back from it. It is the same for one that crashes in a loop, or resets the
board, more than 5 s after `running`: its first run confirms the slot, and the guard has nothing
left to do. `supervise` starts the app again after each crash, about 40 s later at most, and an
alarm in progress [sounds again](alarm.md#after-a-restart) at each start, in pieces. One that
crashes earlier than that at each start still falls back.

The slot being confirmed, an update may also replace the other slot, and with it the version to go
back to.

Once the other slot is known to hold a complete image, it is booted by hand with the last
commands of [Writing an image on the other slot](#writing-an-image-on-the-other-slot), with the
names of that slot. Deleting `/data/melosik/confirmed.toml` makes the app ask for both again.

#### Power cuts during the start

U-Boot takes a try at each boot and only the confirmation gives them back: three starts in a row
cut before it, by a bad contact for instance, bring the other slot back, whatever the version.

Measured on the board on 2026-12-31, on the first start of a new version (`0.2767.0`), in seconds
after the start of the kernel:

| Moment | Time |
|---|---|
| the app starts | 5.3 |
| `config_loaded` | 5.47 |
| `audio_open` | 5.67 |
| `first_frame` | 6.62 |
| `running` | 7.27 |
| confirmed, as a new version | about 65.5 |

A version confirmed before is confirmed at least 5 s after `running`: **about 12.5 s after the start
of the kernel** at the earliest, computed from this start and not yet measured on the board. The
time U-Boot takes before the kernel comes on top of every figure here, and is not measured.

What remains:

- a start cut before that moment still uses a try: three in a row, and the other slot starts;
- a new version cut three times before its confirmation, in about its first minute, falls back as
  one that does not work.

### Hardware watchdog

The RV1106 watchdog (`watchdog@ff5a0000`, `snps,dw-wdt`) is enabled in the board DT and its
driver `CONFIG_DW_WATCHDOG` is built in. BusyBox `watchdog -F -T 22 -t 5 /dev/watchdog0`
feeds it, started by `S00-watchdog`: it sorts before `S00data` (BusyBox has no locale, so the
init glob is in byte order), so a kernel or scheduler hang while `/data` is checked or repaired
resets the board, and `rcK` stops it last. A userland loop does not: an `e2fsck` that spins
keeps the daemon scheduled and fed, so no reset. The daemon runs with `oom_score_adj` -1000,
set by the script before it starts it. The app does not feed it: a stuck app is handled by its
own watchdog and by `supervise` ([architecture.md](architecture.md#watchdog-and-app-alive)),
and a crash loop must not turn into a reboot loop that hides the board from SSH.

Timeout: 22.37 s. The driver only knows 16 periods of 2^16 to 2^31 cycles of its clock and
rounds a request up to the next one; the clock is the 24 MHz `xin24m`. 2^29 cycles give
22.37 s, the next period (2^30) 44.74 s, the longest (2^31) 89.48 s. 22 is the longest under
the 30 s cap; the feed period, 5 s, stays under a quarter of it. Sources, in the SDK kernel
(`sysdrv/source/kernel`):
- `arch/arm/boot/dts/rv1106.dtsi:1107-1114`: the node, `status = "disabled"`, clocks
  `TCLK_WDT_NS` and `PCLK_WDT_NS`, no `resets`; lines 91-95: `xin24m` at 24000000 Hz.
- `drivers/clk/rockchip/clk-rv1106.c:701`: `TCLK_WDT_NS` fed by `xin24m`.
- `drivers/watchdog/dw_wdt.c`: periods `1 << (16 + i)` (lines 52-65), rounding up in
  `dw_wdt_find_best_top` (124-143), timeout set in `dw_wdt_set_timeout` (199-241).
- `arch/arm/configs/luckfox_rv1106_linux_defconfig:316-317`: `CONFIG_WATCHDOG`,
  `CONFIG_DW_WATCHDOG`; `CONFIG_WATCHDOG_NOWAYOUT` is not set.

Stopping: without a reset line in the node the driver cannot stop the hardware once started
(`dw_wdt.c:286-298`). On TERM, BusyBox `watchdog` writes the magic `V` and closes the device;
the watchdog core then feeds the hardware itself until the restart
(`drivers/watchdog/watchdog_dev.c`, `watchdog_need_worker`). A KILL or a STOP leaves it unfed
("watchdog did not stop!") and the board resets after the timeout. `S00-watchdog stop` uses
KILL on purpose, and waits up to 5 s for the daemon to exit so a following `start` does not
find the device busy. A clean `reboot` goes
through the CRU global reset (`drivers/clk/rockchip/clk.c`, `rockchip_restart_handler`,
registered before the watchdog's handler of equal priority), not through a watchdog timeout.
U-Boot does not arm it (`CONFIG_WDT` and `CONFIG_SPL_WATCHDOG_SUPPORT` are not set).

Effect on a stuck shutdown: `rcK` stops the daemon last with KILL, so from that point the
board resets about 22 s later unless the restart comes first. A hang in `umount -a -r` or in
a driver shutdown therefore ends in a reset instead of a dead board with a silent alarm.

A reboot that `supervise` or `confirm-guard` decides does not wait for that point: the daemon is
killed first, then come `sync` and `reboot`, and the board resets within 22 s of the last
feeding whatever hangs next, a `sync` on an eMMC that no longer answers included. The code is
loaded when the script starts, since a script on such an eMMC may not load any more; it does not
run `S00-watchdog stop` for that reason.

The feeding may not have stopped: the number of the daemon is unknown, the number belongs to
no process, or to another one (a daemon ended by TERM leaves the kernel feeding), or the daemon
survives KILL.
Nothing would then cut a `sync` that hangs: it is skipped, this is logged, `reboot -n` is asked,
and 60 s later `reboot -n -f` resets without going through init.

Otherwise the whole shutdown must hold in what is left of the timeout: 16.4 s at worst, since
the last feeding can be 5 s old when the daemon is killed, and up to 1 s can pass before it is
seen gone. It takes about 4 s for `S99melosik stop` on a stuck app, the `sync` and `umount` of
`S00data`, and 3 s of pauses in init. The tight
case is a reboot by `confirm-guard` with an app that ignores TERM: `S99melosik stop` then takes
13 s. None of this is measured on the board. A reset in the middle costs a journal replay of
`/data` at the next boot, its content having been synced before `reboot` when the eMMC answers.

`poweroff` and `halt` cannot leave the board off: there is no PMIC to cut the supply, so the
kernel halts, nothing feeds the watchdog any more, and the board restarts about 22 s after
"reboot: Power down" (5 s through `panic=5` if init itself exits). Powering it off means
removing the supply.

What it does not cover:
- an app stuck while its process still runs: the app's own watchdog and `supervise` handle it,
  up to a reboot when the process cannot be killed;
- an app killed from outside or crashed (the ready file stays) whose main thread is itself stuck
  in the kernel: `supervise` still sees a running process;
- a reboot asked by anything else (typed by hand) while the eMMC hangs: `sync`, in `reboot` or in
  `S00data stop`, never returns, and the daemon goes on feeding because `S00-watchdog stop` comes
  after it. `kill -9 $(cat /run/watchdog.pid)` first resets the board;
- a hang before `S00-watchdog` starts (kernel boot): the device is not yet open;
- a userland loop that stays schedulable, `e2fsck` included;
- a userland that still schedules a normal-priority daemon every 5 s but does nothing useful;
- the waits of `supervise` and `confirm-guard` before a reset: `sleep` is still a program run
  from the eMMC, which may never return once the eMMC no longer answers;
- the `rm` and `mkfifo` that `supervise` runs before each launch, waited for in the same way: if
  one never returns, there is no app and no reboot, while the daemon still feeds;
- programs that fail at once instead of hanging (an eMMC in error) when the watchdog may still
  be fed: `reboot -n`, the pause and `reboot -n -f` all fail, and nothing resets the board;
- a driver shutdown that hangs in `reboot -n -f` while the daemon still feeds.

`image.py check` fails when no init script runs `watchdog` on `/dev/watchdog0`, when that
script sorts after `S00data`, when the applet is missing, when `-T` gives a hardware period
above 30 s (rounded up as the driver does) or `-t` is above a quarter of it, and when the DT
has no enabled `snps,dw-wdt` node. It
also fails when the script does not stop the daemon with KILL or does not set
`oom_score_adj` to -1000, and when `supervise` or `confirm-guard` does not load `reboot.sh` or
`reboot.sh` reads another pid file than the script writes. For the supervisor, it fails when
`/etc/inittab` does not respawn `supervise` exactly once, when `supervise` and `S99melosik` do not
name the same pid file and stop flag, both under `/run`, or when the `oom_score_adj` of
`supervise` or of the app is not the one above.

Not yet checked on the board: the measured delay of a reset, the watchdog state left by the
boot ROM, that a watchdog reset counts as a boot try (`BOOT_B_LEFT` goes down) like any other
reset, and the length of a normal shutdown.

### Download and install

RAUC streaming rather than a download to `/data`: the bundle never needs 25 MiB of free
space on `/data`, the signature is checked before any byte is written to a slot, and the
HTTP client runs as `nobody` (`[streaming] sandbox-user`) with certificates checked against
`/etc/ssl/certs/ca-certificates.crt`. Bundles are `verity` only (`bundle-formats=-plain`):
every block read during the install is checked against the signed hash tree. The kernel
gets device mapper, verity, loop and NBD for that. The bundle's squashfs is compressed with
zstd: the kernel does not read zlib, the default of `mksquashfs`. `image.py check` asks the
image's kernel for all of these.

`S95update` starts `/usr/libexec/melosik/update` under `nice -n 19`. Five minutes after the
boot and then every `interval` seconds, it reads `url` from `/etc/melosik/update.conf`, then
from `/data/melosik/update.conf`, line by line, never sourced. An empty URL disables updates;
only `https://` is accepted, and a URL with a blank or a control character is refused. While
the booted slot is not confirmed it only logs that it waits: installing then would overwrite
the other slot, the only one known to work; it does the same while `/run/data-unavailable`
exists, because the install record is on `/data` and a tmpfs stand-in loses it at every boot.
Otherwise it runs `rauc info` on the URL (300 s
at most), and `rauc install` (an hour at most) when the bundle version is strictly newer than
`/etc/melosik/version` and is not the last version it installed, recorded in
`/data/melosik/update.installed`. That record outlives a fallback: a bundle that never got
confirmed is not installed again, a newer one is. URL and version go to `rauc` as arguments
after `--`, never through a shell. It never reboots: the app chooses the moment, away from an
alarm. The service runs as root because RAUC without its D-Bus service needs root to write
the slots; only the HTTP client, RAUC's helper, faces the network, as `nobody`.

### Versions and anti-rollback

`bin/build` versions the image `0.<commits on HEAD>.0+g<12-char hash>`, with `.dirty` appended
when the tree has uncommitted changes. It is a semantic version, so RAUC and the update script
can order it: the commit count orders it, the `+` part only names the build.
`post-build.sh` writes it to `/etc/melosik/version`, to the bundle manifest, and as
`min-bundle-version` in the `[system]` section of `system.conf` (RAUC 1.12 and later). RAUC
then refuses, during the install, a bundle whose version is lower than the running image's:
"Version mismatch: Expected at least …". An equal version passes, and the `+` part is
ignored; the update script already skips both. `rauc install --ignore-version-limit` lifts the
check by hand, for a deliberate downgrade.

The script refuses a URL that is not `https://`, but RAUC's HTTP client follows redirects, to
`http://` too. A redirected bundle still has to carry a valid signature and pass
`min-bundle-version`, so it cannot install anything older or unsigned; the redirect only shows
the bundle's path and version to the network.

`bin/build --target image` refuses a shallow clone: the commit count of a shallow history is
not the real one (`0.1.0` on a depth-1 checkout), and `min-bundle-version` would then let an
older image in. The Rust targets build from a shallow clone as before.

RAUC checks the limit after it has mounted the bundle, so the host tests cover the script's
refusal and `image.py` checks that the image's `min-bundle-version` equals its version; RAUC's
own refusal is part of the on-board protocol.

This adds a line to `system.conf`, which an error can make un-updatable without a reflash. The
human agreed to it with the rest of the update config on 2026-12-19 (D-37): redundant env of
2 × 16 KiB, 3 tries per slot reset to 3, older bundles refused, full reflash to install.

Pitfalls of the commit count: it counts the commits reachable from the built head, so a build
from a branch with more commits than `main` outranks the next `main` builds until `main`
catches up, and a board that ran it refuses them. Boards that receive updates take only
`main` builds. A `.dirty` build has the same rank as its commit.

### Signing

- Development: `bin/build <worktree> --target image` creates a key and a self-signed
  certificate in `scratch/keys/rauc-dev/` on first use (never versioned, `scratch/` is
  ignored), puts the certificate in the image as `/etc/rauc/keyring.pem`, and signs
  `scratch/cache/image/<worktree>/melosik.raucb` with the key. A board flashed with a
  development image accepts only bundles signed by that key.
- Production: the key stays with the human, off the build host. The image is built with the
  production certificate as keyring (the second argument of `build-image.sh`; `bin/build`
  always passes the development one), then the development bundle is re-signed on the
  machine that holds the key:
  `rauc resign --cert=prod.cert.pem --key=prod.key.pem --keyring=prod.cert.pem in.raucb out.raucb`.
  A board with the development keyring refuses production bundles and the reverse; moving a
  board from one to the other means a reflash, or an intermediate bundle whose rootfs carries
  the new keyring, signed with the old key.

### `/data` across updates

`/data` is never touched by an install. Its format is a number in `/data/.format`; at boot,
`S00data` runs `/usr/libexec/melosik/migrate-data`, which runs
`/usr/libexec/melosik/migrations/<n>` for each format above the recorded one and records each
step (write, `sync`, rename). A power cut redoes at most the interrupted step, so a migration
must be safe to run twice. After a fallback to the older slot, `/data` may hold a newer format:
it is left as is, so a migration must keep what the previous format reads. Format 1 is the
first one and has no migration.

### Pitfalls

- An install does not write the firmware of the bridge: the new slot does it at its first start,
  and a fallback writes the previous one again, unless that slot holds an image without `S98bridge`
  ([Bridge firmware](#bridge-firmware)).
- With both env copies lost, U-Boot uses its built-in env: no `blkdevparts`, no root, no
  boot. Reflash `env.img`.
- `rauc info` checks the signature of a bundle, not its payload: a payload altered after
  signing is caught by verity during the install.
- The partition layout and `system.conf` cannot change through an update: a new layout needs
  a reflash.
- The confirm guard can reboot the board during an alarm, when the app of a new slot does
  not confirm. The app catches up a missed alarm at its next start
  ([alarm.md](alarm.md)), not yet checked across a reboot.
- Not yet checked on the board: an install by streaming, RAUC's `min-bundle-version` refusal,
  and `panic=5` and the confirm guard after a bad slot.
