---
id: SQ-5
feature: prototype-a
repos: [melosik]
branch: sq-5-audio
base: main
depends: [SQ-4, SQ-13, SQ-17]
agent: implementer
complexity: high
review: [reviewer, embedded-reviewer]
skills: [luckfox-bsp, docker-builds]
mutation: false
status: todo
---

# SQ-5 — Audio: I2S0, amplifier driver, ALSA

## Context
The Luckfox sends I2S and I2C control to the amplifier. The amplifier is powered from the
battery output of the UPS module, between 9 and 12.6 V.

The amplifier is decided (D-28): the Amp4 first, tested on the battery down to 9 V; the
AMP Pro, also in hand, only if the Amp4 drops out. The boards considered in SQ-13 were:

- HiFiBerry Amp4: TAS5756M chip, pcm512x driver of the HiFiBerry DAC+;
- Innomaker AMP Pro: MA12070P chip, ma120x0p driver found only in the Raspberry Pi kernel,
  so it must be ported, and 48 kHz at most;
- Louder Raspberry HAT: TAS5805M chip, tas5805m driver in the mainline kernel since 2022,
  so absent from the SDK's 5.10 kernel, and to be backported.

The human also has RP2040 boards to test a USB to I2S bridge: the board would see a USB
audio card, and the RP2040 would drive the amplifier's I2S. Its use (fallback if I2S0 is not
free, or path in its own right) is to be set with the human before step 1.

The I2S0 bus of the Pico Ultra W comes out on pins 64 to 71. SQ-4 read off whether it stays
free when the RGB screen is wired.

The LMS player is the app itself (D-17): there is no squeezelite in the image. This task
delivers a working ALSA sound card, and tells the app, through the board config, which
device and which controls to use (D-15).

## Contract
- Wiring: `../hardware/audio.md`. It carries only I2S, I2C, 3.3 V and ground; the amplifier
  is powered on its terminal block.
- Software chain, ALSA and volume: `../software/audio.md`.
- Board config keys (audio section): `../software/architecture.md`, section
  "Hardware configuration", as fixed by SQ-1 and SQ-22.
- Power rails: `../hardware/power.md`.

## Work
1. In the DT, enable I2S0, with clocks provided by the RV1106. Declare a sound card with the
   codec of the chosen amplifier, at the I2C address read off from the manufacturer's
   datasheet.
2. Driver:
   - Amp4: enable pcm512x in the SDK kernel;
   - AMP Pro: port ma120x0p from the Raspberry Pi kernel to the SDK's 5.10, as a versioned
     patch in the external tree, GPL license kept;
   - Louder: backport tas5805m the same way.
3. Configure ALSA: stable card name, and exposed hardware volume control. If the card is
   limited to 48 kHz, note it: resampling is done in the player (SQ-33).
4. Complete the board config in `/etc/melosik/`: ALSA device name, hardware volume control if
   there is one, accepted sample rates, the amplifier's mute line if there is one.
5. Avoid pops at start and stop, by driving the amplifier's mute if the board allows it.
   Describe what the app must do between two tracks.

## Out of scope
- The LMS player (SQ-20, SQ-30 to SQ-37) and equalization (SQ-18).
- Physical inputs, light sensor, battery gauge and RTC: SQ-17, already merged (same board DT).
- The amplifier's built-in DSP.
- The local alarm sound (SQ-8).
- AirPlay, Spotify Connect, Bluetooth.

## Done criteria
- `bin/build` produces the image with the driver. The DT compiles, and the driver patch
  compiles if there is one.
- Checks on the host: the ALSA configuration is present in the rootfs, and the board config
  names the audio output and passes the app's validation.
- On-board validation, by the human (state "waiting" on the board). The protocol, written in
  the PR, checks:
  - `aplay -l` lists the card, and `speaker-test` plays on both channels;
  - a 44.1 kHz then 48 kHz FLAC, decoded to WAV on the host and played by `aplay` for
    30 minutes, goes through without crackle;
  - the hardware volume control works (`amixer`);
  - no pop at start or stop;
  - I2S works with the RGB screen on;
  - on a lab power supply at 9.0 V then 12.6 V, at maximum volume for 5 minutes, the
    amplifier does not shut down. This is the question "L'Amp4 sous 12 V" of the concept
    page.
- The PR also contains a second protocol, to run once SQ-29 is merged: the app shows up as a
  player in LMS, plays an album, and the volume set in LMS takes effect.

## Expected tests
- Check of the compiled DTB: decompiled with dtc, it contains the expected nodes (I2S0, codec,
  sound card).
- Presence of the ALSA configuration in the rootfs tree, and validation of the board config.
- Command: `bin/test .wt/SQ-5-melosik`.

## References
- `../hardware/audio.md`, `../hardware/power.md`, `../software/audio.md`,
  `../software/architecture.md`
- Pico Ultra audio: https://wiki.luckfox.com/Luckfox-Pico-Ultra/Audio/
- HiFiBerry Amp4: https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/
- Innomaker AMP Pro: https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi
- Raspberry Pi overlays (merus-amp):
  https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/README
- Louder Raspberry HAT: https://www.tindie.com/products/sonocotta/louder-raspberry-pi-hat
