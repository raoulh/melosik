---
id: SQ-5
feature: prototype-a
repos: [melosik]
branch: sq-5-audio
base: main
depends: [SQ-4, SQ-42]
agent: implementer
complexity: medium
review: [reviewer, embedded-reviewer]
skills: [luckfox-bsp, docker-builds]
mutation: false
status: todo
---

# SQ-5 — Audio on the board: USB audio card, ALSA, board config

## Context
The RGB screen takes the I2S0 pins of the Pico Ultra W, so the audio leaves the board over USB
(D-30). The RP2040 bridge of SQ-42 shows up as a standard USB audio card and drives the amp:
the AMP Pro first, then the Amp4 (D-28). The board needs neither I2S in its device tree nor an
amp driver.

The LMS player is the app itself (D-17): there is no squeezelite in the image. This task
delivers a working ALSA card and tells the app, through the board config, which device and
which controls to use (D-15).

## Contract
- Software chain, ALSA and volume: `../software/audio.md`.
- Board config keys (audio section): `../software/architecture.md`, section "Hardware
  configuration", as fixed by SQ-1 and SQ-22.
- Bridge: formats, fixed latency and controls as delivered by SQ-42 (`src/bridge/README.md`:
  UAC1, a `PCM` feature unit volume from -100 to 0 dB with a mute switch, the amp muted by the
  bridge while no stream runs). The output delay is the ring target (3 ms) plus the amp's own
  latency, not yet measured on the bench (README step 11): take the value the README gives,
  marked "to be measured", and say where the human enters the measurement.

## Work
1. Kernel of the SDK: USB host on the USB-A port, and `snd-usb-audio` (UAC1 and UAC2).
2. ALSA: a stable card name whatever the USB enumeration order, and the bridge's volume
   control exposed.
3. Board config in `/etc/melosik/`: ALSA device, hardware volume control, accepted rates,
   and the bridge's output delay.
4. Start and stop without pop: say what the app must do between two tracks, given what the
   bridge already mutes on its own.

## Out of scope
- The bridge firmware: SQ-42.
- The LMS player (SQ-20, SQ-30 to SQ-41) and equalization (SQ-18).
- The local alarm sound (SQ-8).
- AirPlay, Spotify Connect, Bluetooth.

## Done criteria
- `bin/build` produces the image with `snd-usb-audio`.
- Checks on the host: the kernel config has the USB audio driver, the ALSA configuration is
  in the rootfs, and the board config names the audio output and passes the app's validation.
- On-board validation, by the human (state ⏸ on the board). The protocol, written in the PR,
  checks:
  - `aplay -l` lists the bridge with the RGB screen on, and `speaker-test` plays on both
    channels;
  - a 44.1 kHz then 48 kHz FLAC, decoded to WAV and played by `aplay` for 30 minutes each,
    goes through without crackle;
  - the hardware volume control works (`amixer`);
  - there is no pop at start or stop;
  - the bridge unplugged then plugged back while playing: the card comes back under the same
    name;
  - on the battery at 9 V, at maximum volume for 5 minutes, the amp does not shut down.
- The same protocol, with the app running from the image (SQ-29 is merged): the app shows up
  as a player in LMS, plays an album, and the volume set in LMS takes effect on the bridge's
  `PCM` control.

## Expected tests
- Kernel config and ALSA configuration present in the rootfs tree, board config validated.
- Command: `bin/test .wt/SQ-5-melosik`.

## References
- `../hardware/audio.md`, `../hardware/power.md`, `../software/audio.md`,
  `../software/architecture.md`, D-28, D-30
- Innomaker AMP Pro: https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi
- HiFiBerry Amp4: https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/
