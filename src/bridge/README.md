# src/bridge

Firmware of the RP2040 that receives the board's audio over USB and sends it to the amp
over I2S (D-30). It is a standard USB Audio Class 1 device: Linux drives it with
snd-usb-audio, no driver is needed.

- `core/` (`melosik-bridge-core`): UAC1 descriptors and class requests, the 10.14 feedback
  loop, the sample ring, the format table, the volume mapping and the amp register sequences.
  No hardware: tested on the host by `bin/test` (`bridge_test`).
- `firmware/` (`melosik-bridge`): embassy firmware for `thumbv6m-none-eabi`. The I2S runs on
  PIO0, fed from core 1; USB, I2C and the LED run on core 0.

Build: `bin/build <worktree> --target bridge` writes `melosik-bridge-grb.uf2` (Pico,
Waveshare RP2040-Zero) and `melosik-bridge-rgb.uf2` (RP2040-Zero clones whose LED is RGB).

## Device

| | |
|---|---|
| USB | full speed, UAC1, VID:PID `1209:0001` (pid.codes test PID, not for a product) |
| Formats | stereo, S16_LE (alt 1) and S24_3LE (alt 2), 44100 and 48000 Hz |
| Clock | the RP2040 is the I2S clock master; the host follows it through an asynchronous feedback endpoint (10.14, every 1 ms) |
| Buffer | 3 ms target in a 1024-frame ring, started once primed; flushed when the host stops |
| Volume | feature unit master volume, -100 to 0 dB in 1 dB steps, and mute, both mapped to the amp's digital volume and mute |
| Mute | the amp's digital mute at power-up, while no stream runs and at stop; the I2S sends zeros when idle |

The output delay to add for group sync is the ring target (3 ms) plus the amp's own latency:
measure it with the protocol below before setting it in the board config.

## Wiring

See [docs/hardware/audio.md](../../docs/hardware/audio.md#usb-to-i2s-bridge).

## Bench protocol

Run by hand on a desktop Linux PC, a Raspberry Pi Pico (or RP2040-Zero) and the AMP Pro
wired as in the table. Note each result with the date in the task folder.

0. Before wiring I2C: power the AMP Pro alone and measure SDA and SCL against GND. Above
   3.3 V, stop: the RP2040 pins are not 5 V tolerant (see the wiring section).
1. Flash: hold BOOTSEL, plug the USB, copy `melosik-bridge-grb.uf2` to the `RPI-RP2` drive.
   The LED turns blue once the host has configured the device (grey: no USB; red: no amp
   found on I2C, or the amp's /ERROR line is low).
2. `aplay -l` lists `Melosik USB-I2S bridge`; `cat /proc/asound/cardN/stream0` lists the
   two formats and both rates, with `Endpoint: ... ASYNC` and a sync endpoint.
3. `lsusb -v -d 1209:0001` shows the feedback endpoint (`Usage Type Feedback`, 3 bytes).
4. `speaker-test -D hw:CARD=bridge,DEV=0 -c 2 -t wav -r 48000` then `-r 44100`: left then
   right, from the right speaker each time.
5. Unsupported rate: `speaker-test -D hw:... -r 96000` is refused by ALSA (not advertised).
6. 30 min at 44.1 kHz then 30 min at 48 kHz: `aplay -D hw:... long-44k.wav` (S16) and
   `aplay -D hw:... -f S24_3LE long-48k.wav`. No crackle, no dropout. During each run,
   `watch -n 10 cat /proc/asound/cardN/stream0`: `Momentary freq` stays within 0.1 % of the
   nominal rate and does not drift away over the run.
7. Underrun: stop and restart the playback ten times, and pause it with the CPU loaded
   (`stress -c $(nproc)`): no pop at start or stop, the LED goes back to blue when idle.
8. Volume: `amixer -c N` lists a `PCM` volume with dB range -100 to 0 and a switch.
   Sweep it with `amixer -c N set PCM 1dB-` during playback: the level drops smoothly, no
   zipper noise or pop. `amixer -c N set PCM mute` then `unmute`: no pop.
9. Unplug and replug the USB during playback: no pop, the amp restarts muted.
10. Amp supply: lab supply at 9.0 V, then 12.6 V, current limit at 3 A. At each voltage,
    5 min of pink noise at maximum volume: no reset, no /ERROR (LED never red), note the
    supply current. The AMP Pro's documentation disagrees on its minimum (9 V or 12 V): a
    failure at 9.0 V is a finding, not a fault of the bridge.
11. Latency: play a file with a single click on the left channel and record both the
    analog output of the host (or a loopback of the same file) and the amp output on two
    channels of a sound card or an oscilloscope. The delay between both clicks, minus the
    host's own output delay, is the bridge plus amp latency. Repeat ten times at each rate;
    report the mean and the spread. The value goes in the board config for group sync.
12. RP2040-Zero: repeat steps 1, 2, 4 and 8 with the RP2040-Zero wired the same way; if the
    LED colours are wrong (blue shows red), flash `melosik-bridge-rgb.uf2` instead.
