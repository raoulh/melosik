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
status: done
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

## Notes at merge
Merged by PR #37 after two review cycles (reviewer, embedded-reviewer: APPROVE at `10cb640`).
- The bridge plays on the USB-A port, which the DT puts in host mode; USB-C takes that USB
  connection whenever it is powered (switch chip, Luckfox wiki), so the board runs from its
  5 V pins with USB-C unplugged.
- A udev rule names the card `bridge` from the firmware's VID:PID; `asound.conf` points the
  ALSA defaults at it; `enclosure-a.toml` plays to `hw:CARD=bridge,DEV=0` with the bridge's
  `PCM` volume and closes the output after 5 s stopped or paused, so the bridge mutes the amp.
- The bridge ring and the amp latency are outside the ALSA delay: once measured (bridge step
  11), their sum goes in LMS `playDelay`, not in the board config.
- The image check fails on a missing or partial `asound.conf`, a rule whose VID:PID is not
  the firmware's, and a USB controller not in host mode.
- The enclosure cannot keep the bench power order (amp supply first, then USB): open, settled
  by the measurement of check 10.

Board checks for the human (sections 0 to 10 of `scratch/SQ-5/notes.md`):
1. Host mode and card: with USB-C unplugged, `dmesg` shows xhci and the bridge, `aplay -l`
   lists `card 1: bridge`, `stream0` shows S16_LE and S24_3LE at 44.1 and 48 kHz.
2. Both channels: `speaker-test` at 48 and 44.1 kHz, with and without `-D`; with one speaker,
   swap the driver and the 4 Ohm load: each channel heard on its own output.
3. 30 minutes at 44.1 kHz and at 48 kHz through `aplay`, the app running: no crackle, no xrun.
4. `amixer -c bridge`: a `PCM` control from -100 to 0 dB, followed during playback; mute and
   unmute.
5. Pops: start, stop, gapless, a rate change, a pause in the first 5 s; after 5 s of pause the
   amp mutes (no hiss at 30 cm); resume without a pop; note the xrun count in the app log.
6. Replug during playback: the card comes back as `bridge`, speaker-test plays again; note
   whether the app resumes on its own; replugged then idle: no pop, the amp restarts muted.
7. Amp at 9 V, `PCM` at 0 dB, a dense track for 5 minutes: no shutdown, no protection cycling.
8. The app from the image: listed in LMS, plays an album, the LMS volume and the knob move
   `PCM` in dB, LMS volume 0 turns the `PCM` switch off, `hw_params` follows the track rate.
9. Output delay: bridge step 11, entered as the player's `playDelay` in LMS; send the value
   for `software/audio.md#output-delay`.
10. Power order: Luckfox on, amp supply off, bridge plugged: the AMP Pro 3.3 V rail stays near
    0 V (note the value), then the amp plays once powered; on the UPS as built, ten on/off
    cycles without a pop.
