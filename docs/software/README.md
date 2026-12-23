# Software

No code exists yet. This doc collects the choices from the concept page
([../concept/index.html](../concept/index.html)), the UI mockup
([../design/ui/SPEC.md](../design/ui/SPEC.md)) and requirements D-14 to D-18
([../DECISIONS.md](../DECISIONS.md)). Anything not yet measured or decided is marked
"proposed" or "to be checked". The code will go in [../../src/](../../src/README.md).

## Chosen stack

| Layer | Choice | Status |
|---|---|---|
| App language | Rust | decided (D-14) |
| Portability | any Linux; the hardware is described by a config file and command-line options | decided (D-15), hardware layer: SQ-22 |
| Interface | Slint: linuxkms with software rendering on the board, winit window on a desktop; layout chosen from the screen shape | decided (D-3, D-16), smoothness to be measured (SQ-3) |
| Player | built into the app: SlimProto, streaming, decoding, ALSA output; replaces squeezelite | decided (D-17), to be written (SQ-20, SQ-27 to SQ-29; parity with squeezelite: SQ-30 to SQ-37) |
| LMS controller | built into the app: JSON-RPC, Cometd, SlimBrowse menus; replaces Jive | to be written (SQ-6) |
| Equalization | in the player: filters and limiter on the audio thread | decided (D-23), built: [audio.md](audio.md#equalization) |
| Alarm | LMS alarms, backed by a local alarm in the app (option A) and the RTC | option A proposed by SQ-1, awaiting the human; to be written (SQ-8) |
| System | Buildroot on the Luckfox SDK kernel, read-only rootfs | to be set up (SQ-4) |
| Update | RAUC in A/B, signed bundles, automatic rollback | to be set up (SQ-9) |
| Tests | all code in CI, blocking coverage | decided (D-18); toolchain: SQ-2; forge: SQ-23 |

Boards: Luckfox Pico Ultra W (RV1106G3, one Cortex-A7 core, 256 MB) for the prototype,
Lyra Ultra W (RK3506B, three cores, 512 MB) as the target. Neither has a 3D GPU. The same app
also runs on a Linux development machine.

## Processes (proposed)

```
                 LMS (Lyrion Music Server, on the network)
                  ^ JSON-RPC + Cometd (HTTP 9000)      ^ SlimProto (TCP 3483) + HTTP stream
                  |                                     |
   +--------------+-------------------------------------+--------------+
   | Melosik app (Rust)                                          |
   |  controller: Slint UI, LMS client, alarms, local alarm sound       |
   |  player    : SlimProto, streaming, decoding, sync, equalization (?)|
   |  hardware  : adapters chosen by the config                         |
   +--+----------+-----------+-----------------------------+------------+
      |          |           |                             | ALSA, I2S0
     DRM       evdev,      sysfs, RTC                 amp (HiFiBerry Amp4) -> speaker
    screen     GPIO :      backlight,
               touch,      light sensor,
               encoder,    battery gauge
               buttons

   rauc (system service): installs bundles in the inactive slot, switches at reboot
```

The crates, the thread model and the place of the local alarm are fixed in
[architecture.md](architecture.md); the hardware config in [config.md](config.md).

## Files in this folder

| File | Contents |
|---|---|
| [architecture.md](architecture.md) | software contract: crates and their API, threads, player and controller, persistent data, logging, adaptable UI, libraries |
| [config.md](config.md) | config file schema, command-line options, squeezelite mapping, examples |
| [tests.md](tests.md) | test levels, CI order, coverage threshold and exclusions, mutants, screenshots |
| [ui.md](ui.md) | screens, screen adaptation, GPU-less rendering rules, SPEC to Slint mapping |
| [lms.md](lms.md) | LMS controller: JSON-RPC, Cometd, SlimBrowse, discovery, player identity |
| [audio.md](audio.md) | built-in player, ALSA, amp driver, equalization, volume |
| [system.md](system.md) | Buildroot, device tree, partitions, RAUC, boot, serial console |
| [alarm.md](alarm.md) | LMS alarms and local alarm, alarm sound, snooze, battery |

## Open questions

- Smoothness without a GPU: Slint benchmark at 720×720 on the Pico Ultra (SQ-3). Below about
  40 fps, switch to the RK3566.
- CPU cost of the built-in player (FLAC decoding, equalization), which shares a single core
  with the UI: to be measured (SQ-3, SQ-20).
- License: the project is GPL-3.0-or-later (D-21), which covers Slint under GPLv3, embedded
  use included.
- Image toolchain: the RV1106 SDK toolchain is uClibc, a tier 3 Rust target; SQ-1 proposes
  a glibc toolchain built by Buildroot, SQ-4 confirms.
- Progress waveform: LMS does not provide its levels, the app computes them in the background
  ([ui.md](ui.md#waveform-levels)); its cost on the board is to be measured.
- RV1106 I2S0 output: check that it stays free once the RGB screen is wired.
- 2.4 GHz-only Wi-Fi: enough for FLAC, to be validated in a busy environment.
