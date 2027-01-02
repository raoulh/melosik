# src/bridge

Firmware of the RP2040 that receives the board's audio over USB and sends it to the amp
over I2S (D-30), and reads the buttons and the volume encoder (D-56). It is a standard USB
Audio Class 1 and HID device: Linux drives it with snd-usb-audio and usbhid, no driver is needed.

- `core/` (`melosik-bridge-core`): UAC1 descriptors and class requests, the 10.14 feedback
  loop, the sample ring, the format table, the volume mapping, the amp register and supply
  sequences, the front panel and its HID reports.
  No hardware: tested on the host by `bin/test` (`bridge_test`).
- `firmware/` (`melosik-bridge`): embassy firmware for `thumbv6m-none-eabi`. The I2S runs on
  PIO0, fed from core 1; USB, I2C and the LED run on core 0.
- `update/` (`melosik-bridge-update`): `melosik-bridge`, the tool of the board image that writes
  this firmware over USB at start, when its version differs:
  [Bridge firmware](../../docs/software/system.md#bridge-firmware).

Build: `bin/build <worktree> --target bridge` writes `melosik-bridge-grb.uf2` (standard WS2812B
order: the AYWHP RP2040-Zero, measured 2026-12-19, and the
[JLCPCB board](../../hw/pcb/bridge/README.md), the bridge board to order assembled, whose light LED1
is an XL-2020RGBC-WS2812B, its colour order to be checked on the board; the Pico has no WS2812, so
both images behave the same there) and `melosik-bridge-rgb.uf2` (for a board whose LED is wired RGB).
The same build also writes `melosik-i2c-scan-grb.uf2` and `-rgb.uf2`, the I2C scan tool below.

On a board that runs the image, copy a `melosik-bridge-*.uf2` to it and give it to
`melosik-bridge flash`. Such a firmware lasts one session: the next start of the board writes the
one of its image back. Never the scan tool there: it answers neither to `bootsel` nor to the next
start, only the BOOT button brings the bridge back, and it is out of reach in a closed enclosure.
Hence the refusal of a file without the mark of the bridge, unless `--force`.

## Device

| | |
|---|---|
| USB | full speed, UAC1, VID:PID `1209:0001` (pid.codes test PID, not for a product) |
| Version | the USB serial number and the end of the status line, for example `0.1.0+59f99536522d.grb`: `version.sh` hashes the sources, the build adds the LED order |
| Formats | stereo, S16_LE (alt 1) and S24_3LE (alt 2), 44100 and 48000 Hz, in one PCM: both alternate settings share the data endpoint `0x01` and the feedback endpoint `0x81`, with a wMaxPacketSize of 196 and 294 bytes |
| Clock | the RP2040 is the I2S clock master; the host follows it through an asynchronous feedback endpoint (10.14, every 1 ms) |
| Buffer | 3 ms target in a 1024-frame ring, started once primed; flushed when the host stops |
| Volume | feature unit master volume, -100 to 0 dB in 1 dB steps, and mute, both mapped to the amp's digital volume and mute; on the MA12070P, -64 dB and below is muted (errata 1.4) |
| Mute | the amp's digital mute and its mute line, at power-up, while no stream runs, at stop and across a rate change: the registers are muted and ramp down before the line falls, the line rises before they are unmuted; the I2S sends zeros when idle, and nothing without an amp |
| Amp supply | on only while the USB host is there (configured, not suspended) and the amp has its own supply; until then every line of the bridge stays low, clocks included: [Is the amp supplied?](#is-the-amp-supplied) |
| Error line | in the 15 s that follow a power-up or a rate change, where a PLL error is expected, a fall of /ERROR has the registers checked at once (50 ms apart at least when it falls again), and only another error or no answer cuts the amp; outside them the fall itself cuts it: mute then disable, without I2C, then a new start after the backoff |
| Rate change | amp muted, ring flushed, then the I2S divider changes with the ring idle; the amp unmutes once the ring plays again |
| Amp supervision | every I2C transfer bounded to 20 ms; after a timeout or a bus error the controller is dropped, the bus released (up to 9 SCL pulses while SDA is held low, then a STOP) and the transfer tried once more on a fresh controller; registers read back every 300 ms (and the MA12070P error register `0x7C`); within 15 s of a power-up or a rate change, a PLL error alone (bit 2) is checked again instead of a fault, for 60 s at most since the last power-up or passing check; a non-zero `0x7C`, and any register read that differs from what was written, is read a second time and only the second value counts (a corrupted read does not repeat); one or two failed checks in a row keep the amp running, the third drops it; an amp that has reset after a passing check is set up again at once, its mute line held, without a cut or a backoff; a reset before any passing check since the power-up, and any other failure, cut the lines (mute, then disable) and start the amp again with a backoff, 0.25 s doubling up to 8 s, back to 0.25 s only once a periodic check passes at least 30 s after the last power-up or set-up again; looking for the supply of the amp does not raise the delay |
| Watchdog | 1 s, fed only while both the I2S feeder and the amp task make progress |
| Boot guard | five runs in a row that end in a panic or a watchdog reset before the host has configured the bridge: it restarts in the ROM's USB boot mode, to be flashed again without the BOOT button |
| Serial port | CDC ACM next to the audio function (`/dev/ttyACM0` on Linux): amplifier diagnostics, see [Diagnostics](#diagnostics); the audio endpoints keep their addresses |
| Buttons and encoder | HID device after the serial port, answering whatever the state of the amp: see [Front panel](#front-panel) |

The output delay to add for group sync is the ring target (3 ms) plus the amp's own latency:
measure it with the protocol below, then enter it in the app's config as
`audio.output_delay_ms` (`docs/software/audio.md#output-delay`). The feedback loop is
proportional only, so the ring settles off its target by the clock offset: about 0.1 ms at
100 ppm.

## Front panel

Three buttons and the encoder ([controls.md](../../docs/hardware/controls.md)). Every contact closes
to GND and uses the RP2040's internal pull-up: no resistor, no 3V3 nor 5V on their plugs. They plug:

- on the [hand-built board](../../hw/bridge-board/README.md#j2-buttons-and-encoder), onto one header, J2;
- on the [JLCPCB board](../../hw/pcb/bridge/README.md#plugs), onto three plugs, J3, J4 and J5.
  **J2 is there the USB of the Luckfox**, not the buttons.

| Contact | Hand-built board | JLCPCB board | RP2040 | HID usage | Linux |
|---|---|---|---|---|---|
| ground | J2 pin 6 | J3 pins 2 and 4, J4 pins 1 and 3, J5 pin 2 | GND | | |
| standby button | J2 pin 5 | J5 pin 1 | GP28 | Consumer Power | `KEY_POWER` |
| snooze pad | J2 pin 4 | J4 pin 2 | GP27 | Consumer Sleep | `KEY_SLEEP` |
| encoder push | J2 pin 3 | J3 pin 5 | GP26 | Consumer Play/Pause | `KEY_PLAYPAUSE` |
| encoder B | J2 pin 2 | J3 pin 3 | GP15 | Generic Desktop Dial, relative | `REL_DIAL` |
| encoder A | J2 pin 1 | J3 pin 1 | GP14 | same | same |

- The contacts are read every 1 ms. A button changes state once 20 more readings contradict it than
  confirm it: 20 ms after a clean press, a little later when the contact opens now and then during
  the press. Less than 20 ms of contact sends nothing, nor do short glitches that are there well
  under half of the time. The 20 ms are not yet checked on the board.
- A step is a position with A and B equal, both open or both closed, reached from the other one,
  positive when A changes first. A bounce, or a move that comes back before it, sends nothing.
  An encoder of 24 detents and 12 pulses gives one step a detent; the one fitted gives two, and
  -1 clockwise. The app sorts both out (`steps_per_notch` and `reversed` of `[inputs.knob]`).
- A key held when the bridge starts sends nothing before it is released once.
- When the host leaves or sleeps, every key is released and the turns are dropped. A key still
  held when the host is back sends nothing before it is released.
- The host polls every 8 ms. When it polls late, a press and its release that both came in between
  still reach it, as a press then a release.
- **On a PC, standby and snooze are its power and sleep keys**: a press can switch it off. Before
  plugging this firmware into a PC, leave J2 of the hand-built board, or J3, J4 and J5 of the JLCPCB
  board, empty, or follow [Buttons and encoder](#buttons-and-encoder).

## Status LED

| State | RP2040-Zero, LED1 of the JLCPCB board (WS2812) | Pico (GP25) |
|---|---|---|
| no amp found: no supply on it, or no answer on I2C | red, blinking at 1 Hz | blinking at 1 Hz |
| amp fault, until a check passes or the USB host leaves: error register non-zero (bit 2 alone only once 15 s have passed since the power-up or rate change, 60 s at most), registers lost again right after a power-up, or /ERROR low outside the 15 s window | solid red | blinking at 5 Hz |
| no USB host: the amp is kept off, and not looked for | dim grey | off |
| USB configured, not playing (also for the 0.3 s of an amp start, unless the host already plays: green) | blue | 0.1 s blip every 2 s |
| playing | green | on |
| underrun (the ring ran dry, then the host sent more without a stop or rate change in between) or overrun, one tick | yellow (underrun) or cyan (overrun) | inverted for 0.1 s |
| at least one panic or watchdog reset since power-on | magenta for 0.1 s every 3 s | inverted for 0.3 s every 3 s |

## Diagnostics

On a PC, leave the buttons unplugged: they are its power and sleep keys
([Buttons and encoder](#buttons-and-encoder)).

The bridge reports the amplifier on its serial port, without a reflash. Read it with
`stty -F /dev/ttyACM0 raw -echo` then `cat /dev/ttyACM0`, and send a command from another
terminal with `echo d > /dev/ttyACM0`; or use `picocom /dev/ttyACM0`. Without `-echo` the
tty sends every line back to the bridge, which refuses it as a command. A command
needs its newline (or a carriage return, what Enter sends in `picocom`): `printf d` alone gets
no answer. What was typed without one is dropped when the port is opened, closed or
reconfigured. The baud rate is ignored. Lines end with `\n` alone. Nothing is sent while no program holds the port open
(DTR low): what happens then is not kept. When the host stalls, a line may be cut; the next
text then starts with a newline.

On the device the app reads this port when `audio.status_port` is set, as on enclosure A, where
it is `/dev/melosik-bridge` ([system.md](../../docs/software/system.md)), and tells the errors in
its log (`logread | grep amplifier`,
[what it tells](../../docs/software/audio.md#errors-of-the-amp-in-the-log)). Two readers share the
lines, each one goes to one of them only. To read by hand there, stop the app
(`/etc/init.d/S99melosik stop`) or remove the key from its config and restart it. A command sent
while the app runs is taken, but its answer may go to the app, which drops it.

`melosik-bridge` works with the port held by the app: it only writes `bootsel` to it, reads no
answer and follows the bridge on the USB bus. At the start of the board it is done before the app
opens the port. By hand, stop the app first all the same, for the sound card
([system.md](../../docs/software/system.md#bridge-firmware)); if it was left running, it logs the
port as lost, then `back`.

One line a second, for example:

    t=12.345 amp=MA12070P@0x20 state=ok led=green: playing error-line=high error-falls=0 booster=on enable=on mute-line=released clocks=running errors=0x00 (no error) accumulated=0x04 (bit 2 PLL error) regs=[0x35=0x08 ok, 0x36=0x81 ok, 0x40=0x36 ok, 0x41=0x00 ok] rate=48000 format=24-bit volume=-30.00dB mute=no underruns=0 overruns=0 resets=0 i2c-failed=0 i2c-recoveries=0 failed-checks=0 dropped=0 version=0.1.0+59f99536522d.grb

| Field | Meaning |
|---|---|
| `t` | seconds since power-up |
| `event` | only on a line sent at once, see below |
| `amp` | model and I2C address, or `none` before the first probe answers |
| `state` | what the amp task reports: `ok`, `fault`, `missing`, or `off` while there is no USB host, and while the amp starts or stops |
| `led` | the LED colour and why, as in [Status LED](#status-led) |
| `error-line` | the /ERROR input: `high`, `low` (an error, or an amp without supply) or `unused` (low while the amp answers on I2C with everything off: the line is not wired, and is ignored) |
| `error-falls` | falls of /ERROR since power-up, those of a start or a stop included, and one each time the amp loses its supply |
| `booster`, `enable` | what the bridge drives, `on` or `off`; the bridge cannot tell whether the lines are wired |
| `mute-line` | `held` (/MUTE low) or `released`, as driven too; `held-by-test` on an Amp4 while `m` holds its pin 7 low |
| `clocks` | `running`, or `stopped`: BCLK, LRCLK and DATA held low |
| `errors` | the error register read by the last check (MA12070P `0x7C`, live), its bits decoded; `unread` before the first check, `failed` if the read failed |
| `accumulated` | MA12070P `0x6D`: every error bit set since the last clear, read once a second between checks; `unread` while the amp is not powered; `none` on the TAS5756M |
| `regs` | each register the last check read back: `ok`, or the value read and the value wanted |
| `rate`, `format` | I2S rate (`changing` during a rate change) and the host's sample format (`idle` with no stream) |
| `volume`, `mute` | what the host asked last |
| `underruns`, `overruns` | ring underruns and overruns since power-up |
| `resets` | panics and watchdog resets since power-on |
| `i2c-failed` | every transfer that failed after its retry: checks, probes, accumulator reads, dumps, `c` and `t` |
| `i2c-recoveries` | bus releases done (SCL pulses and STOP) |
| `failed-checks` | checks failed in a row; the third drops the amp |
| `dropped` | lines lost while the port was open: the host read too slowly (100 ms per packet) or the queue of 16 was full |
| `version` | version of the firmware, with the LED order of the build |

A change of the amp task's state sends a line at once, with `event=` after `t`: `starting` and
`started` (the two ends of the start sequence), `found`, `power-up` (registers written),
`power-down` (registers muted), `stopping` and `stopped` (the two ends of the stop sequence),
`rate 44100`, `check passed` (the first one after a power-up, a rate change or a fault),
`PLL settling` (bit 2 alone, checked again), `fault`, `error line fell` (/ERROR has cut the
amp), `amplifier reset` (registers differ from the writes), `I2C failed during <step>`. The
other fields are read when the line is sent, not when the event happened.

A normal start reads `starting`, `started`, `found`, `power-up`, then `check passed`. An amp
without supply gives no event: nothing is started. When the amp is supplied but does not answer,
each try reads `starting`, `started`, `stopping`, `stopped`.

Commands, each followed by Enter:

- `d`: dump the registers, by lines of eight: `dump 0x00=0x.. ... 0x07=0x..`, the last line
  ending in `end`. All of `0x00` to `0x7F` on the MA12070P; on the TAS5756M, the page-0
  registers the bridge uses. Read between two checks, never during a power-up or a rate
  change.
- `c`: clear the MA12070P accumulator (`0x2D` bit 2 written low, high, low, so there is an
  edge even if it was set), then read it again. The same toggle restarts a power stage shut
  down by DC protection (datasheet V1.1, p.17), hence two refusals: while `0x7C` is non-zero,
  and while `0x6D` bit 7 (DC protection) is set, which lasts until the amp is reset: /ENABLE
  cycled (the bridge does it at each stop, when the line is wired) or supply cut.
- `t`: test the I2S data, MA12070P only. See below.
- `m`: hold the mute pin of the Amp4, header pin 7, low for 10 s while the sound plays (TAS5756M
  only). The volume registers are left alone, which the normal mute writes too: silence then proves
  that the pin mutes by itself. It can only mute. It ends by itself; earlier when the sound stops,
  the amp faults, the USB goes away or the bridge restarts. A second `m` starts the 10 s again. It
  answers `mute test: pin held low for 10 s, the registers are left alone`, then `mute test: over,
  the normal mute applies again`.
- `bootsel`: restart the bridge in the ROM's USB boot mode, to flash it without the BOOT
  button: `echo bootsel > /dev/ttyACM0`. The bridge answers `bootsel: restarting` (it waits
  100 ms at most for the host to take it), turns the amp off with the stop sequence, then
  restarts: the serial port and the sound card go away and the `RPI-RP2` drive appears, with
  PICOBOOT. It is taken in every amp state. The answer shows only in a reader that is already
  open. The `resets` count starts again at 0 afterwards.
  In BOOTSEL every GPIO is in reset. The resistors of the
  [bridge board](../../hw/bridge-board/README.md) keep the amp disabled and muted. With GP8 to
  GP11 unconnected, only the I2C registers mute: the amp stays enabled in BOOTSEL. Stop the
  playback first.
  To leave without copying anything: [Restart and BOOTSEL by hand](#restart-and-bootsel-by-hand).

Answers of `c`:

| Answer | Meaning |
|---|---|
| `cleared accumulated=0x00 (no error)` | cleared; a bit set here came back at once; `failed`: cleared, but the read after it failed |
| `not cleared: a register was not read reliably, nothing written` | reads failed or kept changing; send it again |
| `not cleared: a register write failed, send c again` | the flag may still be raised: `c` again writes it low first |

`t` tells whether the amp receives audio, when nothing is heard. It turns the limiter of the amp
on with its thresholds at -100 dBFS (`0x7C` in `0x47` to `0x4A`, datasheet Tables 8-9 and
8-10), reads for about 0.2 s which channels the limiter acts on (`0x7E` bits 7 to 4), then
writes back the values read before. The level drops during the test, never rises. The limiter
sits after the volume: the test sees what the volume leaves. **Not yet checked on a board**: the
limiter's attack time is not published, and no `active` has been seen yet.

Failed reads are skipped. The whole command ends within 0.8 s even on a bad bus, 0.1 s less than
the watchdog allows. `none` and the one-channel answers need at least 16 good samples, then the
format, the limiter and the thresholds read back as written, and a stream that did not stop,
underrun or change rate; otherwise the answer is `not tested`.

| Answer | Meaning |
|---|---|
| `data: L+R active raw=0x30` | both channels carry audio. No sound: look at the mute and at the output (speaker, wiring) |
| `data: L active raw=0x10` | one channel only (`R`: `raw=0x20`) |
| `data: none (limiter saw nothing above -100 dBFS) raw=0x00` | silence, audio too quiet, or no data: see below before suspecting the wiring |
| `data: not tested, a register was not read reliably, nothing written` | send it again |
| `data: not tested, too many transfers failed` | send it again; if it lasts, look at the I2C wiring |
| `data: not tested, the amplifier was reset or muted during the test` | send it again once `state=ok`; if it lasts, look at the amp's supply |
| `data: not tested, the stream stopped or changed during the test` | send it again during a continuous sound |

`none` points to the wiring of GP1 to GP3 only when all of these hold:

- a continuous tone is playing, with the host volume well up;
- the status line shows `mute-line=released`, and /MUTE is high, measured at pin 34 of the
  chip: the datasheet does not say whether this pin acts before the limiter, and the bridge
  cannot read it;
- `t` has already answered `active` on this bench, which proves that the method works there.

`raw` is every sample ORed; a channel in `raw` but not named was seen once only, which a
corrupted read can do. `; restoring the registers failed, the bridge will write them again`
after an answer: the thresholds are written again until it works, and the check configures the
amp anew if `0x36` is not as it left it. How a GP1 left unconnected reads is not
known: noise may pass for audio.

A command answers before the next is read. Refusals:

| Answer | Command |
|---|---|
| `refused: amplifier not powered` | all, while the amp is not powered; a command sent during a start or a stop is answered after it |
| `refused: the error line fell and cut the amplifier during the command ...` | all; send it again once `state=ok` |
| `refused: amplifier reports an error ...` | `c` and `t`, while `0x7C` is non-zero |
| `refused: DC protection has tripped ...` | `c` |
| `refused: this amplifier has no error accumulator` | `c` on the TAS5756M |
| `refused: this amplifier has no data test` | `t` on the TAS5756M |
| `refused: this amplifier has no mute pin` | `m` on the MA12070P |
| `refused: amplifier already muted ...` | `m`: nothing plays or the volume is too low, there is no sound to silence |
| `refused: amplifier muted ...` | `t`: the bridge mutes the amp when nothing plays or the volume is too low, and the limiter then sees nothing |
| `refused: unknown command; ...`, `refused: line too long` | |

### Restart and BOOTSEL by hand

The RP2040 restarts only when **every** supply of it is cut. A bridge board that takes the 5 V of
the amp, on header pins 2 and 4, runs as soon as the amp is supplied: unplugging its USB alone
restarts nothing, and plugging it with BOOT held does not enter BOOTSEL. Not yet tried on a board.

| To | With a RUN button | Without |
|---|---|---|
| restart, or leave BOOTSEL | press RUN | cut every supply, the USB then the amp, and put them back, the amp then the USB |
| enter BOOTSEL | hold BOOT, press and release RUN, release BOOT | the same, with BOOTSEL held while they come back |

A board that only the USB supplies, as the one built by hand, needs only its USB unplugged: the amp
can stay on.

## Wiring

I2S, I2C, power and the sources of the header pins:
[docs/hardware/audio.md](../../docs/hardware/audio.md#usb-to-i2s-bridge). The control lines:

| Line | RP2040 | AMP Pro header pin | Levels at the RP2040 |
|---|---|---|---|
| enable | GP8, output | 8 (/ENABLE), through a transistor | high = transistor on, /ENABLE low, amp enabled |
| mute | GP9, output | 10 (/MUTE) | low = muted, high = playing |
| error | GP10, input with pull-down | 16 (/ERROR, open drain, pulled up by the amp) | high = amp supplied, no error |
| booster | GP11, output | 11 | high = power stage supply on |

The Amp4 has one control line, on header pin 7, which the AMP Pro leaves free:

| Line | RP2040 | Amp4 header pin | Levels at the RP2040 |
|---|---|---|---|
| mute | GP12, output, moves with GP9 | 7 (GPIO4 of the Pi), 150 Ω in series, 1 kΩ to GND on the amp side | low = power stage muted, high = playing |

GP8, GP9, GP11 and GP12 are low from the first instructions on. Before that, in reset, in BOOTSEL
and without supply, pull-downs on the board or on the wires must hold them low. On a board
without a wire on GP12, nothing changes.

**Never wire GP8 to header pin 8**, directly or through a resistor: it is pulled up
to 4.2 V on the AMP-PRO V3.2, above the RP2040 absolute maximum (IOVDD + 0.5 V, 3.8 V,
RP2040 datasheet table 643).

With loose wires, put 2.2 kΩ in series between GP10 and the /ERROR pin, as the bridge board
does: an amp powered before the RP2040 would otherwise feed it through this pin.

### Which firmware goes with which wiring

Older images drive GP8 with the opposite polarity (high = disabled) and leave GP11 alone. On the
bridge board they never supply the amp, and enable it when it should be off: **flash the board
with a current image before connecting the amp**. A current bridge shows `booster=` in its
status line, a current scan tool starts its report with `amp lines:`; without these, the image
is too old.

These two marks do not prove that the I2S pins match. Current images put data on GP1, BCLK on
GP2 and LRCLK on GP3; every older image, some with these marks, uses GP2, GP3 and GP4. An older
image on the bridge board gives the amp no bit clock on header pin 12, and a current image does
the same on wires left on GP2 to GP4. The MA12070P then keeps its PLL error (`0x7C` bit 2): the
events show `PLL settling`, then `fault` after 15 s, never `check passed`. Each rate change
restarts the 15 s, up to 60 s in total. No image prints its I2S pins: flash one built from this
tree.

| Wiring | Current images | Older images |
|---|---|---|
| bridge board: I2S on GP1 to GP3, the four lines driven, transistor on /ENABLE | yes | **no** |
| jumper wiring or Amp4 (TAS5756M), GP8 to GP11 unconnected, I2S on GP1 to GP3 | yes | no: no bit clock; an Amp4 plays 1.5 dB louder or stays muted by pin 7 |
| the same, I2S wires left on GP2 to GP4 | no: no bit clock | yes |

The jumper wiring also ties pin 8 to GND and pin 11 to 3V3. With the last two rows, the lines
are driven but reach nothing: only the I2C registers mute, and `booster`, `enable` and
`mute-line` do not describe the amp. An Amp4 with GP12 on pin 7 is the exception: `mute-line`
describes it.

### Is the amp supplied?

A line driven high into an amp without supply pushes current into it, through its input protection
diodes. So with the amp off, GP1 to GP3, GP8, GP9, GP11 and GP12 stay low. With a USB host, the bridge
starts the amp on the first of these signs:

- **/ERROR reads high.** The amp pulls it up from its own supply. GP10 has the pull-down of the
  RP2040, so that it reads low without that supply or without the wire.
- **The amp answers on I2C with every line low and no clock**, asked every 500 ms while /ERROR is
  low. `error-line` then reads `unused`, until it reads high three times in a row, at least 10 ms
  apart: the input floats on its pull-down there, and noise must not pass for a wired line.

| Wiring | Sign | Longest detection |
|---|---|---|
| bridge board | /ERROR; a disabled MA12070P does not answer on I2C | 0.35 s |
| jumper wiring | I2C: pin 8 is tied to GND | 0.9 s |
| Amp4 (TAS5756M) | I2C; **not yet checked on a board** that it answers without clocks | 0.9 s |

The detection comes before the 0.3 s of the start sequence. On the bridge board, an amp that holds
/ERROR low while it is disabled is taken for an amp without supply, and is not started.

The firmware cannot stop two currents: the I2C pull-ups of the bridge, 1.2 mA each, and, on the
jumper wiring, the wire from the bridge 3V3 to pin 11.

The internal pull-down is 50 to 80 kOhm: with a pull-up on the amp above about 22 kOhm, a supplied
amp might not read high, and the bridge would stay silent. The value of that pull-up is not
published: [measure the level first](#supplies-in-any-order).

### Supply sequences

The order of the Linux driver of the MA12070P (`ma120x0p.c`) and its delays, except the first
one. The first start waits until 200 ms after the boot: a watchdog reset drops the lines without
the stop sequence, and the booster needs that rest.

| Sequence | Steps |
|---|---|
| start: a USB host and a supplied amp, or a retry after the backoff | mute held, disabled, booster off, clocks on, 50 ms; booster on, 200 ms; enabled, 50 ms; then the first I2C access |
| stop: USB suspended or unconfigured, or no amp answers | registers muted if an amp runs; mute held, 30 ms; disabled, clocks off, 200 ms; booster off, 200 ms |
| cut: a fault, an error line that falls, an amp that no longer answers | mute held, disabled and clocks off at once, 200 ms; booster off, 200 ms |

"Clocks off" holds the three I2S pins low at the pads. Behind them the PIO goes on at the same
rate: the ring empties, the host gets its feedback and the rate changes as usual.

Longest time from the loss of the amp's supply to the last clock edge, from the host tests:

| Wiring | Clocks | Booster |
|---|---|---|
| bridge board, playing, more than 15 s after a start or a rate change | 10 ms | 0.21 s |
| bridge board, in these 15 s | 0.1 s | 0.3 s |
| bridge board, during a start, which runs to its end | 0.67 s | 0.87 s |
| bridge board, at worst, while the I2S feeder refuses a rate change | 0.87 s | 1.14 s |
| jumper wiring, Amp4: three failed checks on I2C | 1.1 s, 1.3 s while the I2S feeder refuses a rate change | not wired |

The feeder refuses a rate change when it does not take the new divider within 20 ms: a fault of the
bridge itself. The change is tried again between the other steps, which it delays.

On the jumper wiring, and on an Amp4 without a wire on pin 7, the amp has no mute or enable line.
When a supplied amp stops answering, its clocks stop without a mute first, which may be heard.

## Build check

`feed_i2s` must run from RAM: in the firmware ELF, `nm -C` lists it at an address from
`0x2000_0000` up, and its disassembly calls no function below `0x2000_0000` inside its loop.

## Bench protocol

Run by hand on a desktop Linux PC, a Raspberry Pi Pico and the AMP Pro wired as in the table, then
on the Amp4, which starts with [its own first power-up](#first-power-up-of-an-amp4) (step 17), and
the RP2040-Zero (step 20). Note each result with the date in the task folder.

**No button plugged, GP27 and GP28 free**: J2 of the hand-built board stays empty, J3, J4 and J5 of
the JLCPCB board too, in every step but those of [Buttons and encoder](#buttons-and-encoder). The
bridge is also a keyboard, whose standby and snooze buttons can switch the PC off.

Two wirings: the bridge board, which starts with
[its first power-up](#first-power-up-of-the-bridge-board), or the jumper wiring that follows. The
firmware is the same.

Jumper wiring: one short GND wire next to the I2S wires, the I2C lines with the pull-ups of
step 0, and on the AMP Pro header a jumper from pin 8 (/ENABLE) to GND (pin 14) and a wire from
the bridge 3V3 to pin 11 (booster). Without pin 8 low and pin 11 high the MA12070P stays off
and nothing answers at 0x20. GP8 to GP11 stay unconnected, and the amp faults show only through
I2C. On the measured setup the pin 8 jumper went in after the amp supply was on; starting with it
already in place is not yet checked.

Load: one RS100-4 driver on one output and a 4 Ohm resistor of at least 25 W on the other; swap
them to listen to the other channel.

Power order, every time: the amp supply first, then the bridge USB; unplug the USB first, then
the amp supply. The firmware holds its lines low in front of an amp without supply, but this is
**not yet checked on a board**: keep the order until [Supplies in any order](#supplies-in-any-order)
has passed on the bridge board. Keep it for good on the jumper wiring, where the bridge 3V3 feeds
pin 11 directly.

Amp supply: neither the AMP Pro readme (github.com/INNO-MAKER/AMP-Pro) nor its manual gives
the polarity of its DC jack, so the bench feeds the amp through the green screw terminal, whose
polarity is marked on the board; check the lab supply leads with the meter before connecting.
Steps 0 to 9: 12.0 V, current limit 3 A (above both published minimums, 9 V in the readme and
12 V in the manual). Step 10 sets 9.0 V and 12.6 V.

Test files, from any long FLAC (`in.flac`, at least 30 min), with sox:

    sox in.flac -b 16 -r 44100 long-44k.wav
    sox in.flac -b 24 -r 48000 long-48k.wav
    sox in.flac -b 24 -r 44100 short-44k-24.wav trim 0 60
    sox in.flac -b 16 -r 48000 short-48k-16.wav trim 0 60
    sox -n -r 48000 -b 16 -c 2 pink.wav synth 300 pinknoise
    sox -n -r 48000 -b 16 -c 2 click.wav synth 0.002 square 500 pad 1 2 remix 1 0
    sox click.wav -r 44100 click-44k.wav

`aplay` takes the format from the WAV header: do not pass `-f` with these files. Below,
`hw:...` is `hw:CARD=bridge,DEV=0` and `N` is the card number from `aplay -l`.

### First power-up of the bridge board

J2 of the hand-built board empty, or J3, J4 and J5 of the JLCPCB board: the buttons can switch the PC
off ([Buttons and encoder](#buttons-and-encoder)).
With a multimeter only, no speaker connected before the last step. DC voltages against GND
(header pin 14), on the AMP Pro header. On a hand-built board, the resistances from GP8 to GP11
to the header are read and the amp plays (docs/hardware/bench-log.md, 2026-12-24). **The levels
below are not yet measured on a board**: those of the amp off come from an AMP-PRO V3.2 alone
(docs/hardware/audio.md), the others follow from the circuit. "High" on pins 10 and 11 is the
bridge 3V3 behind a 1 kOhm / 10 kOhm divider: about 3.0 V, at least 2.38 V; on pin 16 it is the
amp's own level, about 3 V with nothing on it, lower once the pull-down of GP10 loads it. "Low" is
under 0.5 V.

| State | Pin 8 /ENABLE | Pin 10 /MUTE | Pin 11 booster | Pin 16 /ERROR |
|---|---|---|---|---|
| amp alone | 4.2 V | low | low | about 3 V |
| bridge in BOOTSEL, or running without a USB host, or USB suspended | 4.2 V | low | low | high, 2.0 V at least |
| bridge running, amp without supply | low | low | low | low |
| host connected, nothing playing, or paused, or muted by the host | low | low | high | high, see below |
| playing | low | high | high | high |
| cut by a fault, the first 0.2 s | 4.2 V | low | high | low while the error lasts |
| cut by a fault, then up to 8 s before the next start | 4.2 V | low | low | high; low, the amp is not started again |
| scan tool running | low | low | high | not known |

Pin 16 may be low for up to 15 s after a start or a rate change, while the amp reports a PLL
error: note whether it is.

1. Bridge board alone, unpowered: continuity from GP9 to header pin 10, GP10 to pin 16 and GP11
   to pin 11 (a series resistor shows its value); JP1 closed, about 100 Ohm from GP1 to pin 40,
   GP2 to pin 12 and GP3 to pin 35, about 150 Ohm from GP12 to pin 7 on a board that wires it; none
   from GP8 to pin 8, none from any of these pins to 3V3 or to GND (pull resistors show their
   value, 1 kOhm from pin 7 to GND).
2. Bridge board alone, a 10 kOhm resistor from header pin 8 to 3V3 (on the JLCPCB board the pad
   3V3, not header pin 1, which JP3 leaves open) in place of the amp's pull-up.
   Plug the USB with BOOTSEL held: pins 10 and 11 low, pin 8 high. Pin 8 low here means that the
   transistor conducts while the RP2040 is in reset: stop.
3. Copy the scan tool (`melosik-i2c-scan-grb.uf2`), which holds its levels, unlike the bridge
   which keeps them low without an amp: pin 11 high, pin 10 low, pin 8 low. Pin 8 high means that
   the transistor does not conduct: stop.
4. Copy `melosik-bridge-grb.uf2` and check that `/dev/ttyACM0` shows `booster=`. Unplug the USB,
   remove the resistor. The same image fits a board with a 16 MiB flash: it declares 2 MiB and uses
   no more.
5. Amp alone, 12.0 V, current limit 0.5 A, no load, not connected to the bridge: pins 8, 10, 11
   and 16 as in the first row. Pin 8 or pin 16 different: note it before going on. Switch off.
6. Connect the amp. Amp supply first, then the bridge from a USB charger, which is no host: the
   second row, LED dim grey. The amp must stay off: pin 11 low, pin 8 at 4.2 V. Pin 16 under 2.0 V:
   stop, the bridge may take this amp for one without supply; note the value.
7. Unplug the charger, plug the PC: third row, `state=ok`, LED blue. The events read `starting`,
   `started`, `found`, `power-up`. `check passed` must follow; `fault` after 15 s of
   `PLL settling`, up to 60 s if the rate changes meanwhile, means that the image or the I2S wires
   use [the wrong pins](#which-firmware-goes-with-which-wiring). LED blinking red: with pin 11 low
   all the time, the bridge sees no supply, look at pin 16; with pin 11 rising and falling, the
   amp is supplied but does not answer, flash the scan tool to measure at rest.
8. Play a file: pin 10 goes high; pause it, then mute it with `amixer`: pin 10 goes low each time.
9. Suspend the PC: the second row again. Resume: the third.
10. More than 15 s after the last start or rate change, while playing, pull pin 16 to GND through
    100 Ohm for less than 1 s: `error line fell` at once, `error-falls` grows, LED red, pin 8 back
    to 4.2 V and pin 10 low, then a new start. Then hold it low: the amp is cut and stays off, LED
    blinking red, since a low line also means an amp without supply. Release it: it starts again
    within 8 s.
11. Stop the sound. USB out, then amp off: connect the load. Current limit back to 3 A, amp on,
    then USB. The notification sounds of the PC off, its players closed. Before any sound:
    `amixer -c bridge -- sset PCM -30dB`, then `amixer -c bridge sget PCM` reads `[-30.00dB]`.
    **Anything else: stop, no sound.** Do both again each time the bridge comes back on the USB:
    the PC may put its own level back. Then the steps below, from step 2: the firmware is already
    in; step 0 is for the jumper wiring.

### First power-up of an Amp4

**No speaker until step 6**: the gain of the Amp4 is not published, and the limiter that protects
the speaker counts on it. Needed: a lab supply, a battery-powered multimeter, a PC.

J3, J4 and J5 of the JLCPCB board empty: the buttons can switch the PC off
([Buttons and encoder](#buttons-and-encoder)).

Connect, by one of the two:

- **A bridge board that wires pin 7**, on the 40-pin header of the Amp4. Write a current firmware
  first (`melosik-bridge-grb.uf2`, the image of this board), on a table, without an amp. Its solder
  jumper JP3, to pins 1 and 17, stays open.
- **Wires**, as short as possible, with GP8 to GP11 and header pins 1, 2, 4 and 17 unconnected:

  | RP2040 | GP1 | GP2 | GP3 | GP6 | GP7 | GP12 | GND |
  |---|---|---|---|---|---|---|---|
  | Amp4 pin | 40 | 12 | 35 | 3 | 5 | 7 | 9 |
  | Between | 100 Ω | 100 Ω | 100 Ω | direct | direct | 150 Ω, and 1 kΩ from pin 7 to GND | direct |

  The 1 kΩ goes on the amp side: it keeps the amp muted when the wire comes off. The Amp4 pulls
  pin 7 up by about 10 kΩ (measured 2027-01-01): left free, it does not mute, and 2.2 kΩ leaves
  0.60 V.

**On the JLCPCB board, the USB-C socket (J7) and the plug of the Luckfox (J2, or the holes J8) share
the same lines: one of the two at a time, never both.**

**In a radio, pin 7 must be wired**: without it the amp is not muted until its registers are
written, at full level.

Order, every time: the amp supply, then USB; to stop, USB, then the amp supply.

1. **Nothing powered, no speaker.**
   - First the amp alone: nothing on its header, nothing in its screw terminal.
   - The Amp4 has a second header on top. On the one you will use, find the ground pins with the
     ohmmeter: they beep together (6, 9, 14, 20, 25, 30, 34 and 39 of the Pi header). Their places
     give pin 1.
   - Clamp a bare wire in "−" of the screw terminal, screw tight: a loose screw makes no contact
     and reads as an open ground. From this wire to pin 9: under 1 Ω. **Anything else: stop**, no
     12 V and nothing on the header.
   - Take the wire out. On the bridge board or the wires: pins 3, 5, 7, 12, 35 and 40, to GND and
     between two of them. **Under 1 kΩ: stop**, it is a short, maybe behind a series resistor. One
     exception: from pin 7 to GND, about 1 kΩ is the resistor above (R14 of the bridge board).
     **Under 0.9 kΩ there: stop.**
   - + and − of the supply leads on the same marks of the screw terminal, screws tight: pull on each
     wire, it does not move. **Anything else: stop.**
2. **Amp alone**, nothing on its header, 12.0 V, limit 0.5 A until step 6.
   - Note the current. **Supply at its 0.5 A limit: stop**, switch off.
   - Pin 9 against "−" of the screw terminal: near 0 V. Pin 2 against pin 9: near 5 V. **Anything
     else: stop**, switch off, nothing on the header.
   - Note the voltages on pins 1, 2, 3, 5 and 7 against pin 9.
   - Pin 3, 5 or 7 **above 3.6 V: stop**, the RP2040 does not bear it.
   - Pin 1 at 0 V is what this amp gives (measured 2027-01-01): go on, and connect nothing to
     pins 1 and 17. On the bridge board JP3 stays open.
   - Pins 3 and 5 at 0 V or floating: 2.2 kΩ from each to the bridge 3V3 (the bridge board has
     them).
   - Switch off.
3. **Bridge connected.** Turn the notification sounds of the PC off and close its players, until the
   end of step 6.
   - Everything off: the bridge board on the header, pin 1 on pin 1, or the wires.
   - Amp supply on, **USB still out**. A bridge board runs already, on the 5 V of the amp; with wires,
     only the 1 kΩ holds pin 7. Pin 7: under 0.33 V; no AC voltage between the two terminals of
     each speaker output. **Anything else: stop.**
   - Then the USB from the PC, on J7 of the JLCPCB board.
   - Within 2 s the [status line](#diagnostics) shows `amp=TAS5756M@` and `0x4C` to `0x4F`,
     `state=ok`, `mute-line=held`. **Anything else: stop**; for `amp=none`, use the
     [scan tool](#i2c-scan-tool), which keeps this amp muted.
   - Pin 7: under 0.33 V (0.1 × 3.3 V, TAS5756M datasheet, 7.3). **0.33 V or more: stop**, the bridge
     does not hold the line.
   - `echo bootsel > /dev/ttyACM0`: only the 1 kΩ holds pin 7 now. Still under 0.33 V, about
     0.30 V. **0.33 V or more: stop**, this resistor (R14 of the bridge board) has a wrong value or
     a bad joint: no speaker and no radio until the reading is under 0.33 V.
   - Leave BOOTSEL: **press RUN.** No RUN button: unplug the USB, switch the amp supply off, then put
     back the amp supply, then the USB. Unplugging the USB alone is not enough: the amp also supplies
     the RP2040 of the bridge board. Not yet tried on a board.
   - Before going on, the proof: the `RPI-RP2` drive is gone, and the status line is back with a `t`
     that started again from 0, `state=ok` and `mute-line=held`. **Anything else: stop**, the bridge
     is still in BOOTSEL or does not find the amp.
4. **Mute line.** In a second terminal, open the reader first, and leave it open:
   `stty -F /dev/ttyACM0 raw -echo`, then `cat /dev/ttyACM0`. The answers show only there.

   Before any sound, the meter on AC volts between the two terminals of one output: note this
   reading, **idle**.

   If the multimeter is not specified at 1 kHz on AC volts, write 400 instead of
   1000:

       sox -n -r 48000 -b 24 -c 2 sine-30.wav synth 120 sine 1000 gain -30
       amixer -c bridge sset PCM 0dB
       aplay -D hw:CARD=bridge,DEV=0 sine-30.wav

   - During the sound: pin 7 at about 2.8 V, `mute-line=released`. **Under 2.64 V or `held`:
     stop.** 2.64 V is 80 % of 3.3 V, our choice; the chip takes a high from 70 %, 2.31 V
     (TAS5756M datasheet, 7.5).
   - **Proof that pin 7 alone mutes.** Nothing else holds the amp silent when the bridge restarts.
     Meter back on AC volts between the same two terminals: note the reading, **playing**. In a third
     terminal, `echo m > /dev/ttyACM0`. For 10 s, `mute-line=held-by-test`: note the reading,
     **during `m`**. Then the sound comes back by itself.
   - During `m`, the output must read as idle, and at most one hundredth of the playing reading.
     This limit is our choice, not a datasheet value. **Anything else: stop**, no speaker and no radio
     before an answer. `refused: amplifier already muted ...`: the sound has ended, play it again.
   - `m` once more, the meter on pin 7: under 0.33 V during these 10 s. **0.33 V or more: stop.**
   - When the sound ends: pin 7 under 0.33 V, `mute-line=held`. **Anything else: stop.**
5. **Gain.** A wrong mixer level gives a wrong gain, and a second measure does not show it. So
   first, the sound playing:
   - `amixer -c bridge sget PCM` reads `[0.00dB]`. **Anything else: stop.**
   - `echo d > /dev/ttyACM0`: the reader of step 4 shows `0x3d=0x33 0x3e=0x33`, that is 0x30
     less `TAS5756M_TRIM_HALF_DB`. **Anything else: stop** (0xff: the sound has ended, play it again).

   Then, between the two terminals of one output, then of the other. Both terminals are live: never
   a grounded probe.
   - DC: 15 mV at most at 26 dBV, 10 mV at 20 dBV (datasheet). More: note it, no speaker before an
     answer. **Above 50 mV: stop**, no speaker on this amp.
   - AC, the higher of the two, V:

     | V | Meaning | Then |
     |---|---|---|
     | **above 0.627 V** | louder than the AMP Pro: the limiter does not protect the speaker | **stop**: no speaker, no radio before the correction below |
     | 0.47 to 0.627 V | amp set to 26 dBV | go on; a correction gains 1.5 dB at most |
     | 0.24 to 0.30 V | amp set to 20 dBV: safe, about 7 dB quieter than the AMP Pro | go on, or correct |
     | **anything else** | not explained | **stop** |

   To correct, in `core/src/amp.rs`, both constants together:
   - `TAS5756M_FULL_SCALE_V` = 37.6 × V, V read with the registers at 0x33: 31.6 from −30 dBFS to full
     scale, and the 1.5 dB of the trim taken out.
   - `TAS5756M_TRIM_HALF_DB` = 40 × log10(19.8 / `TAS5756M_FULL_SCALE_V`), rounded down, then 1 less
     for the error of the meter. 0.53 V gives 19.9 and −2; 0.27 V gives 10.2 and 10.
   - A trim above 0 is a gain inside the amp: what is louder than −trim/2 dBFS clips there, −5 dBFS
     for 10. Without the correction the amp is quieter, but never clips. The build refuses more
     than 12.
   - Run the host tests, `bin/test <worktree> bridge_test`: they refuse a pair that makes the Amp4
     louder than the AMP Pro. The build alone does not.
   - Build, flash, do the whole of step 5 again. The registers now read 0x30 less the new trim
     (0x32 for −2, 0x26 for 10), and V is 0.55 to 0.60 V. **Anything else: stop.**
   - **Merge the correction, and install an image that has it, before the amp goes into a radio**:
     at its start the radio writes the firmware of its image back into the bridge.
6. **Speaker.** The limiter and the high-pass filter are in the radio, not in the PC: here only the
   mixer protects the speaker.
   - `amixer -c bridge -- sset PCM -30dB`
   - The notification sounds of the PC are still off, its players closed: one of them could play
     between the plug and the next line.
   - Stop, connect the speaker, start, in the order above.
   - **Set −30 dB again**, the PC may have put its own level back:
     `amixer -c bridge -- sset PCM -30dB`
   - `amixer -c bridge sget PCM` reads `[-30.00dB]`. **Anything else: stop, no sound.**
   - Only now, raise the current limit to 3 A: an amp short of current may reset, and comes back at
     full level.
   - Play `sine-30.wav`: very faint, clean.
   - Play music and go up slowly, **to −16 dB at most**.
   - Note any noise at start, pause, end and when the USB is unplugged.

Then [Supplies in any order](#supplies-in-any-order), step 9, before the amp goes into a radio, where
both supplies start at once.

In the radio, check the trim of its image with a silent stream:

    /etc/init.d/S99melosik stop
    amixer -c bridge sset PCM 0dB
    aplay -D hw:CARD=bridge,DEV=0 -f S16_LE -r 48000 -c 2 -d 30 /dev/zero &
    stty -F /dev/melosik-bridge raw -echo
    head -n 5 /dev/melosik-bridge
    amixer -c bridge -- sset PCM -30dB

- The last line shows `volume=0.00dB`, and `0x3d` and `0x3e` at 0x30 less the trim. **Anything else:
  do not start the app, power the radio off**: the image has another trim, and an alarm would ring by
  itself, at the wrong level.
- Only if all three are right: `/etc/init.d/S99melosik start`

### Steps

**As long as the driver is connected**, set the level before any sound: there is no limiter here, and
the PC may put back its own level, up to 0 dB, each time the bridge comes back on the USB, after a plug,
a flash or a restart. With only resistors connected, none of this applies.

- Connect it, swap it or remove it with everything off: sound stopped, USB out, then amp off.
- Before the first plug, turn the notification sounds of the PC off and close its players, until the
  end. Only the commands of the steps play. Stop the sound before any flash.
- Each time the bridge comes back, before any sound: `amixer -c bridge -- sset PCM -30dB`, then
  `amixer -c bridge sget PCM` reads `[-30.00dB]`. **Anything else: stop, no sound.**
- Then, if a step needs it, go up slowly, **to −16 dB at most**.

Where the level cannot be set and read before the sound, play only these two files: their peaks stay
under −20 dBFS whatever the level.

    sox long-48k.wav quiet-48k.wav gain -20
    sox long-44k.wav quiet-44k.wav gain -20

0. I2C pull-ups and amp enable, before wiring SDA and SCL. Power the AMP Pro alone and
   measure SDA and SCL against GND:
   - about 3.3 V (3.0 to 3.6 V): the board has its pull-ups; wire them directly;
   - above 3.6 V: stop, the RP2040 pins are not 5 V tolerant; fit a level shifter;
   - about 0 V or floating: the AMP Pro has no pull-ups; fit 2.2 kOhm from SDA and from SCL
     to the RP2040 3V3 (Pico pin 36, RP2040-Zero pin 21): 1.5 mA at 3.3 V, under the 3 mA of
     standard mode, and a faster rise than the 5 kOhm of the MA12070P datasheet. The RP2040
     internal pull-ups, which the firmware enables, are 50 to 80 kOhm: too weak on their own.

   Measured on an AMP-PRO V3.2, 2026-12-19: SDA and SCL float at about 1.15 V, so 2.2 kOhm
   are fitted; header pin 1 reads 0 V and is not needed. On that board the amp also needs pin 8
   low and pin 11 high, by the bridge board or by the jumper wiring, or 0x20 does not answer
   whatever the pull-ups.

   Once wired, the SCL rise time on the scope stays under 1 us (MA12070P datasheet V1.1,
   Table 8-13 p.25: SDA and SCL rise time max 1 us), not yet measured. On a breadboard, with
   the clocks running, about 1 % of the I2C reads fail and are absorbed by the firmware
   retries (measured on an AMP-PRO V3.2, 2026-12-20); a hand-soldered board
   gave none over 32 min of status lines, 9 min of them playing (2026-12-24), not yet checked
   with the scan tool. Sources and figures: docs/hardware/audio.md.
1. Flash: with a bridge firmware already running, send `echo bootsel > /dev/ttyACM0`. With
   the jumper wiring, stop the playback first: the amp stays enabled in BOOTSEL. On a blank or
   broken board, [enter BOOTSEL by hand](#restart-and-bootsel-by-hand). Then copy
   `melosik-bridge-grb.uf2` to the `RPI-RP2` drive.
   With the amp supplied, the LED shows "USB configured" (see the LED table); with the amp
   supply off, "no amp found". From a USB charger it stays dim grey, amp supplied or not. The
   panic blink (magenta, or the Pico LED inverted for 0.3 s
   every 3 s) must never show in the whole protocol: note the step where it first does.
2. `aplay -l` lists `Melosik USB-I2S bridge` with a single device, `0`; `cat
   /proc/asound/cardN/stream0` lists the two formats (`S16_LE` on altset 1, `S24_3LE` on
   altset 2), each with both rates, `Endpoint: 0x01 (1 OUT) (ASYNC)` and the sync endpoint
   `0x81`. There is no `stream1`.
3. `lsusb -v -d 1209:0001` shows, in both alternate settings, the data endpoint `0x01`
   (wMaxPacketSize 196 in alt 1, 294 in alt 2) and the feedback endpoint `0x81`
   (`Usage Type Feedback`, 3 bytes).
4. `speaker-test -D hw:... -c 2 -t wav -r 48000` then `-r 44100`: "Front Left" is heard
   from the driver only when it is on the left output; swap driver and resistor, everything
   off, set the level again and check "Front Right" the same way.
5. Unsupported rate: `speaker-test -D hw:... -r 96000` is refused by ALSA (not advertised).
6. 30 min of `aplay -D hw:... long-44k.wav`, then 30 min of `long-48k.wav`, then one minute
   each of `short-44k-24.wav` and `short-48k-16.wav`, so both formats play at both rates.
   During each run, `watch -n 10 cat /proc/asound/cardN/stream0`: after the first minute,
   `Momentary freq` stays within 200 ppm of the nominal rate (47990 to 48010 Hz, 44091 to
   44109 Hz) and does not drift. No crackle, no dropout, no `xrun` or `underrun` from
   `aplay` or in `dmesg`, no underrun or overrun flash on the LED.
7. Underrun: stop and restart the playback ten times, and pause it with the CPU loaded
   (`stress -c $(nproc)`): no pop at start or stop. An underrun flash is allowed while the
   host starves the bridge; the LED goes back to "playing" or "USB configured" afterwards.
8. Volume: `amixer -c N` lists a `PCM` volume with dB range -100 to 0 and a switch.
   - Sweep it with `amixer -c N set PCM 1dB-` during playback: the level drops smoothly, no
     zipper noise or pop; on the AMP Pro the sound is muted from -64 dB down.
   - `amixer -c N set PCM mute` then `unmute`: no pop.
   - Flood during playback: `for i in $(seq 50); do amixer -c N set PCM 1dB-; done`, then
     `amixer -c N set PCM 70%`, then stop the stream at once. The amp ends at the last volume
     set and mutes; the next playback starts at that volume.
9. Unplug and replug the USB during playback: no pop, the amp restarts muted. Set the level
   again before the next sound.
10. Amp supply. Load: 4 Ohm resistors of at least 25 W, one per channel, or the driver in a
    closed box, at −16 dB at most; wear hearing protection. Set 9.0 V
    on the screw terminal with the current limit at 3 A, power the amp, then plug the USB
    (power order above). Hum: at idle, no stream, default amp volume, USB on a laptop on
    battery then on mains, listen at 30 cm and note any hum with the setup (supply, USB host,
    GND wire). At 9.0 V,
    then 12.6 V, play `pink.wav` for 5 min at the highest volume the load allows: no reset,
    the LED never shows a fault, note the supply current. The AMP Pro's documentation
    disagrees on its minimum (9 V or 12 V): a failure at 9.0 V is a finding, not a fault of
    the bridge.
11. Latency, on one scope time base: probe 1 on GP1 (I2S data) or GP3 (LRCLK); the amp
    output measured differentially, with two probes on the two terminals of one channel and
    A-B math, or a differential probe. The output is bridged: never put a ground clip on a
    speaker terminal. Keep the load connected and the volume low (-30 dB). Play `click.wav`,
    trigger on the first data edge of the click: the delay to the click at the amp output is
    the amp latency. Add the ring level (about 3 ms) for the bridge: expected 3 to 5 ms plus
    the amp latency. Ten times at each rate (`click-44k.wav` for 44.1 kHz); report the mean
    and the spread. The mean, rounded to the millisecond, goes in the app's config as
    `audio.output_delay_ms` (`docs/software/audio.md#output-delay`).
12. Rate and format switches without replugging: `long-48k.wav` (S24, 48 kHz), then
    `short-44k-24.wav` (S24, 44.1 kHz), then `short-48k-16.wav` (S16, 48 kHz). Once with a
    pause between files, once by killing `aplay` and starting the next file at once, and once
    mid-play from a player that reopens the device (`mpv --audio-device=alsa/hw:...` on a
    playlist of the three files). No pop, the LED never shows a fault, `stream0` shows each
    new rate, no file starts at the wrong speed, `Momentary freq` back within 200 ppm within
    a few seconds.
13. Scope on the I2S lines at both rates: BCLK at 64 times the rate (3.072 MHz,
    2.8224 MHz), LRCLK at the rate; BCLK period jitter from the fractional divider within
    about 8 ns; data changes on the falling BCLK edge, the MSB one BCLK after the LRCLK edge
    (standard I2S).
14. Faults, during playback at -30 dB. The first two break the power order on purpose: they
    mirror an amp brown-out on battery and an amp powered after the Luckfox; keep -30 dB. On the
    bridge board only, once [Supplies in any order](#supplies-in-any-order) has passed.
    - cut the amp supply for 5 s and restore it: the LED shows "no amp found" then comes
      back; the sound returns at -30 dB, not louder;
    - start the bridge with the amp supply off, play, then power the amp: it plays at the
      volume set;
    - short SDA to GND for 1 s through 100 Ohm, then SCL the same way: the bridge recovers
      without a reset (no panic blink), the amp plays again, muted first then unmuted;
    - the amp stops answering while the bridge stays on the bus: move the bridge end of the
      wire to AMP header pin 3 (SDA) from the GP6 row to a GND row for 30 s, then put it back.
      The bridge keeps its pull-up and reads NACKs; the amp sees SDA held low, so no stray
      START. Expected: three failed checks (300 ms apart), then the amp is dropped: the LED
      shows "no amp found" (red blinking at 1 Hz). The sound stops at the third failed check. On
      the bridge board the amp is muted and disabled first, and the starts then back off from
      0.25 s, doubling up to 8 s. On the jumper wiring only the clocks stop: note whether it pops.
      Once the wire is back, the amp is found
      within 9 s, powered up muted, then plays at -30 dB, not louder; no panic blink.
15. Suspend and resume: `systemctl suspend` with the bridge playing `quiet-48k.wav`: the sound
    comes back before the level can be read. While suspended the amp is
    muted (no hiss); with the bridge board it is also disabled and its power stage off (the
    supply current drops); on resume the playback restarts muted,
    then unmutes. No panic blink.
16. MA12070P registers, on the serial port ([Diagnostics](#diagnostics)). The bridge reads
    `0x7C` and the registers it wrote every 300 ms. After power-up and after each switch of
    step 12, the LED shows no fault, `errors=0x00` (the amp locks on BCLK at 64 fs, without
    MCLK) and `regs=` shows `ok` for `0x35`, `0x36`, `0x40`, `0x41`; the `PLL settling` and
    `check passed` event lines give the lock time. If `errors` or `accumulated` is non-zero,
    note the line (its bits are decoded), then `c` and watch whether `accumulated` comes back.
    While a stream plays, `t` answers `data: L+R active`, and the level is the same after it.
    A logic analyser on SDA and SCL is needed only to see the transfers themselves. The
    MA12070P defines all eight
    (datasheet V1.1, Table 8-14 p.26): bit 0 flying capacitor over-voltage, 1 over-current,
    2 PLL error, 3 PVDD under-voltage, 4 over-temperature warning, 5 over-temperature error,
    6 pin-to-pin low impedance, 7 DC protection. Bit 2 alone shows a fault on the LED only if
    still set 15 s after the power-up or the switch (60 s in total since the last power-up or
    passing check); any other set bit shows it at once. Bit 4 is only a warning, so note
    whether the amp still plays while the LED shows it.
17. Amp4 (TAS5756M), once [its first power-up](#first-power-up-of-an-amp4) has passed: steps 1, 4,
    7, 8 and 9. The decoded I2C shows `0x0D` (PLL reference) at `0x10`
    (BCK; SCK is not wired), `0x28` at `0x03`, `0x02` at `0x00`, and `0x3D`, `0x3E` following
    the volume, `0x6F` at −30 dB with a trim of −1.5 dB (0 dB was read in step 5 of that
    power-up, without the speaker: do not set it here); the amp plays without SCK. Then stop the
    stream and note the idle supply current: the bridge does not put the TAS5756M in standby.
    The datasheet puts the standby request at `0x02` bit 5, the Linux driver at bit 4:
    - take the bridge off the bus: amp supply on, unplug the bridge's SDA and SCL wires and
      leave its USB plugged. The LED shows "no amp found" and `clocks=stopped`: note the supply
      current again, as the reference of the next steps. They compare the two bits without the
      clocks; what standby saves with the clocks running is not measured here;
    - wire a Raspberry Pi to the Amp4 SDA, SCL and GND (Pi pins 3, 5 and 6, bus 1).
      `i2cdetect -y 1` shows the amp at its strapped address, one of the `Amp::Tas5756m`
      entries of `amp::PROBE` (`0x4C` to `0x4F`), written `<addr>` below;
    - `i2cset -y 1 <addr> 0x00 0x00` (page 0), then `i2cset -y 1 <addr> 0x02 0x10`;
      `i2cget -y 1 <addr> 0x02` reads `0x10`; note the current. Then the same with `0x20`
      (reads `0x20`), note it again, and `0x02` = `0x00` to finish. The standby bit is the one
      that drops the current well below that reference; say which, or that neither does;
    - bring the bridge back: unwire the Pi, reconnect the bridge's SDA and SCL, then
      [restart the bridge](#restart-and-bootsel-by-hand). The LED goes back to "USB configured";
      play `short-48k-16.wav` and say whether the amp plays.
18. Windows and macOS: turn the notification sounds of the system off, plug, play
    `quiet-48k.wav` then `quiet-44k.wav` from the system player, with the system output rate set
    to each. No other file: there is no `amixer` here to set and read the level. No wrong-speed
    start, no crackle in the first seconds.
19. Long run: 2 h of `long-48k.wav` in a loop. No underrun or overrun flash, no panic blink,
    `Momentary freq` within 200 ppm all along.
20. RP2040-Zero: repeat steps 1, 2, 4, 8 and 14 with the RP2040-Zero wired the same way; the
    LED colours follow the table. If blue shows red, flash the other image
    (`melosik-bridge-rgb.uf2`).
    If the board does not show up after the UF2 copy (no card in `aplay -l`, LED off), note
    the marking of its flash chip: the image starts with the W25Q080 boot stage, and the
    flash chip of this clone is not documented.

### Supplies in any order

On the bridge board, J2 of the hand-built one empty, or J3, J4 and J5 of the JLCPCB one (the buttons
can switch the PC off: [Buttons and encoder](#buttons-and-encoder)), with the amp and the speaker of
the steps above. It checks that the bridge pushes nothing into an amp without supply; until it has
passed, keep the power order. Its steps go from the safest to the least safe: **stop at the first
one that fails**. A reading marked "note only" has no limit and stops nothing. DC meter against GND
(header pin 14); a scope on pin 12 is better than the meter where it is named.

The amp is on the table, fed by the lab supply on its screw terminal, 12.0 V, current limit 3 A; the
bridge is fed by the charger or the PC, never by the battery module. On the JLCPCB board, unplug the
4-pin plug of J2 before the charger or the PC goes on J7: they share the data lines. If the wires of that module are on
the terminal, take them off first, and do its checks 7 to 10 again when they go back
([Battery to amp](../../docs/hardware/power.md#checks-before-the-first-power-up-on-battery)). "Amp off"
is the output of the lab supply switched off, never a wire pulled from the terminal with the power on,
and less than 0.1 V left between the two terminals before the USB is plugged.

**No loud signal may reach the speaker**: there is no limiter here, and the PC may put back its own
level, up to 0 dB, each time the bridge comes back. Before the first plug, turn the notification sounds
of the PC off and close its players. Then play only this file, except in step 7: its peaks stay under
−20 dBFS whatever the level. At −30 dB it is faint, listen close to the speaker.

    sox long-48k.wav quiet-48k.wav gain -20

0. **The right image.** Amp on first, then the bridge on the PC, and read the status line
   ([Diagnostics](#diagnostics)): it must carry the field `clocks=`. **No such field, or no status
   line: do not switch the amp off.** It is not this image; an older one runs its clocks into an amp
   without supply, and step 1 would pass with it all the same. Leave the amp on, flash
   `melosik-bridge` (`echo bootsel > /dev/ttyACM0`, or
   [by hand](#restart-and-bootsel-by-hand)), then do this step again. Do it again too after any other
   flash or change of module.
1. **The sign of the supply.** Amp on, bridge on a USB charger, which is no host, `melosik-bridge`
   running. Read pin 16, then the GP10 pin of the module (on the JLCPCB board, the end
   of R12 that does not beep with pin 16): 2.0 V or more on GP10 (VIH of the RP2040),
   with 2.4 V a comfortable margin. Less: the bridge cannot tell that this amp is supplied. Note
   only: pin 16, then pin 16 again without the bridge board, about 3 V (USB unplugged, then amp off,
   to take the board off and to put it back). With the three values, the pull-up of the amp is 2.2 kOhm x (pin 16 without the bridge - pin 16 with
   it) / (pin 16 with it - GP10), 2.2 kOhm being R12.
2. **Amp off, no host.** Unplug the USB, switch the amp off, then plug the charger. Pins 10, 11, 12,
   35 and 40: under 0.1 V, no edge on the scope. GP10: under 0.8 V (VIL of the RP2040). Note only,
   since nothing published says what an MA12070P without supply accepts:
   - pins 3 and 5: (3.3 V - reading) / 2.2 kOhm is the current of each I2C pull-up into the amp,
     1.2 mA computed;
   - the screw terminal: the voltage that these two currents lift on the supply of the amp. The lab
     supply, still connected, may hold it down.
3. **Amp off, host playing.** Plug a PC instead of the charger. Before any sound, the amp still off:
   `amixer -c bridge -- sset PCM -30dB`, then `amixer -c bridge sget PCM` reads `[-30.00dB]`.
   **Anything else: stop, leave the amp off.** Play `quiet-48k.wav`. LED blinking red; the status
   line reads `error-line=low booster=off enable=off mute-line=held clocks=stopped`, with no event
   line. Same levels as in step 2, for 5 min. `aplay` runs without an
   error, `Momentary freq` stays within 200 ppm. The current of a line is the voltage across its series
   resistor divided by its value (100 Ohm for R1 to R3, 1 kOhm for R8 and R10): 0 V on each.
4. **The amp comes after.** Still playing, at -30 dB, switch the amp on. It plays within about 1 s,
   muted first; `clocks=running` and `error-line=high`. Note only, with a scope: the level of pin 16
   while the amp is supplied but still disabled and the clocks run, that is for about 250 ms from
   the first edge on pin 12 to the fall of pin 8. Say whether it stays high all that time: the
   firmware does not count on it, and lets a start go to its end when the line falls.
5. **The amp goes first.** More than 15 s later, still playing, switch the amp off. `error-falls`
   grows by one, then `clocks=stopped`. With a scope, one channel on pin 12 and the other on pin 16:
   the clock stops within 10 ms of the fall of pin 16. Note only: how long pin 16 takes to fall
   after the switch, the time the capacitors of the amp keep it supplied. Same levels as in step 2
   afterwards.
6. **Together.** The amp supply and a powered USB hub that carries the bridge on one switched power
   strip, the PC playing `quiet-48k.wav` in a loop (`aplay` started again if it stops), **no other
   file**: the sound comes back before the level can be read. On for 20 s, off for
   10 s, ten times, listening close to the speaker: no click, no pop, no panic blink, the sound
   comes back each time. Then ten times without a stream.
7. **Rate change.** The files of this step are not quiet. So first, nothing playing, set −30 dB and
   read it back as in step 3, **anything else: stop**; do it again after any unplug of the USB. Then
   step 12 of the list above, then once more with the amp switched off during the
   change and on again 5 s later: the new file plays at the right speed.
8. **One hour** of `quiet-48k.wav`, amp on: no dropout, `clocks=running` all along, `error-falls`,
   `underruns` and `overruns` unchanged.
9. **Amp4**, if there is one, GP8 to GP11 unconnected. **No speaker at the start of this step**: USB
   out and amp off, then unplug it. The PC may put its level back to 0 dB at the plug, and any sound
   of the PC lifts the mute: its notification sounds stay off and its players closed until the end of
   this step. Then amp first, then USB. `amp=TAS5756M` and `state=ok` within 2 s, `mute-line=held`,
   `error-line=unused`, and `clocks=` is there; note `version=`. If it stays at `amp=none`, the
   TAS5756M does not answer without clocks: note it, this wiring is not usable with this firmware.

   **Without a host**, which steps 1 and 2 do not cover for this amp: USB out, then amp off, the
   speaker still unplugged. Pin 7 under 0.33 V at each reading. **0.33 V or more: stop**, no radio
   before an answer.
   - Amp on, USB out.
   - The Luckfox in place of the PC, on J2 of the JLCPCB board with nothing in its USB-C, supplied
     **after** the amp: a bridge board already runs, and
     feeds a little current into the USB lines of a board that is off. The Luckfox starts as usual,
     and `/dev/melosik-bridge` is there. **It does not start, or the bridge is missing: stop.** Its
     image must carry this firmware: at its start it writes its own into the bridge.
   - `poweroff` on the Luckfox, then pin 7; cut its supply, the amp still on, then pin 7 again.

   The Luckfox has written the firmware of its image into the bridge. So, the speaker still unplugged,
   unplug J2, then amp on, then the PC on J7: `version=` is the one noted at the start of this step. **Another one: stop**,
   no speaker, flash this firmware again. Then USB out and amp off, connect the speaker. Then steps 3
   to 5 with the PC: the level is set and read back before any sound, as step 3 says. The differences:
   - these readings do not exist, since the lines are not wired: pins 8, 10, 11 and 16, GP10,
     `error-falls`, and the voltage across the series resistors of the bridge board. `booster` and
     `enable` tell only what the bridge drives. Pin 7 is read in place of pin 10: low whenever
     `mute-line=held`;
   - `error-line` reads `low` as long as the amp has never answered, then `unused`, never `high`;
   - pins 12, 35 and 40 are read as in step 2;
   - in step 5, `clocks=stopped` comes 1.1 s at most after the amp stops answering, 1.3 s if the
     I2S feeder refuses a rate change at that moment. Note only: the time from the switch, which
     adds what the capacitors of the amp hold.

### Buttons and encoder

**For the PC, the bridge is a keyboard with a power key and a sleep key.** Standby (GP28) sends
`KEY_POWER`, snooze (GP27) sends `KEY_SLEEP`: without the precautions below, a press switches the
PC off or puts it to sleep.

Below, "the button plugs" are J2 on the hand-built board, and J3, J4 and J5 on the JLCPCB board, whose
J2 is the USB of the Luckfox.

Before step 0, with the bridge unplugged:

1. Save your work and close what must not be lost.
2. In a **first terminal** of the desktop session (not over SSH, where the lock may be refused):

       systemd-inhibit --what=handle-power-key:handle-suspend-key --mode=block sleep infinity

   It prints nothing and does not return. Leave it alone until the end of the protocol, step 5
   included. If it returns, there is no lock: stop here.
3. In a second terminal, `systemd-inhibit --list` shows a line with
   `handle-power-key:handle-suspend-key` and `block`. No such line: stop here.

After **each** plug of the bridge, in the **second terminal**:

- `grep -A4 Melosik /proc/bus/input/devices`: the `Handlers=` line gives the `eventN` of the
  device `Melosik Melosik USB-I2S bridge`. `N` may change at each plug.
- `sudo evtest --grab /dev/input/eventN`, with that number. `--grab` keeps the keys from every
  other program. It holds only while `evtest` runs: it ends when the bridge is unplugged, and with
  Ctrl+C.

**What this does not cover.** The lock stops systemd only. While `evtest --grab` is not running, a
desktop may handle the key itself and switch the PC off all the same. So, up to the end:

- never touch GP28 nor GP27, by a button or by a wire, unless `evtest --grab` is running;
- plug the USB with the button plugs empty or every contact open. The one exception is the encoder
  push (GP26) in step 5: its key, play/pause, at worst starts or pauses a music player;
- plug or unplug the button plugs with the USB unplugged and the amp supply off: either may supply
  the bridge;
- after a plug, press the encoder push first (GP26 to GND). No `KEY_PLAYPAUSE` line in the second
  terminal: `evtest` is not on the bridge, do not touch the other two;
- watch the second terminal while you press: each press prints its lines before the next one. No new
  line, or `evtest` back at the prompt (the bridge restarted): hands off, start `evtest --grab`
  again first.

Other commands (`lsusb`, `aplay`) go in a third terminal.

0. **Nothing plugged.** The button plugs empty, plug the bridge and start `evtest --grab`: it lists
   `KEY_POWER`, `KEY_SLEEP`, `KEY_PLAYPAUSE` and `REL_DIAL`, and no event comes in 10 minutes,
   `quiet-48k.wav` of [Steps](#steps) playing. An event here comes without a hand: unplug the USB
   and stop the protocol.
   `aplay -l` and the serial port read as in steps 2 and 3 of the first list.
   `sudo lsusb -v -d 1209:0001` reads `wTotalLength` 0x0117 (279 bytes), `bNumInterfaces` 5, and an
   endpoint 0x84 IN, interrupt, `wMaxPacketSize` 2 bytes, `bInterval` 8.
1. **A wire for a contact.** `evtest --grab` still running. From GND to GP26, then GP27, then GP28,
   one at a time: `KEY_PLAYPAUSE`, `KEY_SLEEP`, `KEY_POWER`, down while the wire touches and up when
   it leaves. Take the wire off.
2. **Without the amp**, only once [Supplies in any order](#supplies-in-any-order) has passed. Unplug
   the USB, switch the amp supply off, plug the USB, start `evtest --grab` again. LED blinking red:
   step 1 gives the same events, with no visible delay.
3. **Buttons.** Take the wire off, unplug the USB, the amp supply still off, plug the buttons and
   the encoder on the button plugs, hands off. Switch the amp supply on, plug the USB, start
   `evtest --grab` again. No event for 1 minute, then twenty short presses on each button, the encoder
   push first: twenty presses and twenty releases, never two for one.
4. **Encoder.** With the encoder fitted, one turn clockwise, detent by detent: 48 times
   `REL_DIAL` -1, two a detent. One turn back: 48 times 1. A turn as fast as the hand can: the
   sum of the values is about twice the number of detents (47 has been seen for 48). The sign
   and the two steps are corrected by the app, not here: swap no wire.
5. **Held keys, with the encoder push only.** `evtest` cannot run at the moment of a plug, so
   standby and snooze stay untouched in this whole step; the bridge treats the three buttons alike.
   The first terminal keeps its lock.
   - Held at unplug: hold the encoder push (`KEY_PLAYPAUSE` 1) and unplug the USB. `evtest` ends.
     Let go.
   - Held at plug: hold the encoder push, plug the USB, start `evtest --grab` again while holding.
     No event. Let go: still no event. Press again: one press, one release.
   - Held when the PC goes to sleep: `evtest --grab` running, hold the encoder push and type
     `systemctl suspend` in the third terminal. Once the PC sleeps, let go, then wake it with its
     own keyboard. If `evtest` has ended, find `N` and start it again. The key is up: no event
     comes, apart from a release that was still to be read. Press again: one press, one release.
6. **During music, with the knob and the encoder push only.** A restart of the bridge would end
   `evtest` in the middle of the presses: standby and snooze stay untouched. `evtest --grab`
   running, `quiet-48k.wav` for 10 minutes while the knob is turned and pushed without a stop: no
   dropout, no underrun or overrun flash, `Momentary freq` within 200 ppm. Then, only once
   [Supplies in any order](#supplies-in-any-order) has passed, switch the amp off as in its step 5,
   the knob turning: the clocks stop as fast.
7. **End, in this order.** Hands off the buttons, unplug the USB: `evtest` ends. Only then, Ctrl+C
   in the first terminal: the power and sleep keys of the PC work again.

## I2C scan tool

**The amp supply first, always, even once the bridge itself accepts any order**: this tool raises
the booster and enable lines from its boot, without looking at the supply.

A bench tool, not part of the product: `melosik-i2c-scan` looks at the amplifier I2C bus
(GP6 SDA, GP7 SCL) and tells why the bridge's probe gets no answer. At boot it runs the start
sequence of the bridge on GP8, GP9 and GP11, then keeps the amp supplied, enabled and muted by
its mute line, GP12 low for an Amp4. It works on the bridge board and on the jumper wiring, where the pin 8 jumper to
GND and the pin 11 wire to 3V3 must be in place, or the AMP Pro stays off and 0x20 does not
answer. Unlike the bridge, it enables the amp before it runs the I2S clocks, and it reports
the level of /ERROR but never cuts the amp on it. To read the error
register of an amp the bridge already drives, the bridge's own serial port
([Diagnostics](#diagnostics)) suffices; the scan tool is for a bus that does not answer and
for the 5 ms watch below.

1. Flash: [enter BOOTSEL by hand](#restart-and-bootsel-by-hand), copy `melosik-i2c-scan-grb.uf2`
   (or `-rgb.uf2`, same rule as the bridge) to the RPI-RP2 drive.
2. Read: a serial port `Melosik I2C scan` (1209:0002) appears. `cat /dev/ttyACM0`, after
   `stty -F /dev/ttyACM0 raw` if the terminal mangles the lines. A report comes every 2 s.
3. Return to the bridge: unplug the USB, switch the amp supply off and, on a PC, empty J2 of the
   hand-built board, or J3, J4 and J5 of the JLCPCB board, because the buttons become the PC's power
   and sleep keys as soon as the bridge firmware runs ([Buttons and encoder](#buttons-and-encoder)).
   Then the amp supply, the USB, BOOTSEL again, and copy `melosik-bridge-grb.uf2`.

LED: blue if at least one address answered in the last scan, red otherwise.

Each report starts with the state of the amp lines, what the tool drives and the level of
/ERROR:

    amp lines: booster=on enable=on mute-line=held error-line=high

Then come a GPIO line test, run before the controller scan with the internal pulls off, and the
scan. Report, for a bus held low on SCL:

    pull SCL low 20 us: reads low; released, still low after 2000 us
    pull SDA low 20 us: reads low; released, high after 12 us
    foreign activity, 5 ms, lines released: SDA low 0/100, SCL low 100/100
    probe 0x20, 10 kHz open drain: SCL held low at idle (over 5000 us); clock stretch max 0 us
    probe 0x21, 10 kHz open drain: SCL held low at idle (over 5000 us); clock stretch max 0 us
    probe 0x22, 10 kHz open drain: SCL held low at idle (over 5000 us); clock stretch max 0 us
    probe 0x23, 10 kHz open drain: SCL held low at idle (over 5000 us); clock stretch max 0 us
    verdict: the board holds SCL low (endless clock stretch or a short); the lines do pull low

and, for an empty bus, the scan part:

    t=4012 ms
    idle lines (no pull): SDA high, SCL high
    scan 0x08-0x77, 100 kHz, 1-byte read: nothing answered
      no ack 0, arbitration lost 0, timeout 0, other 0
    bridge probe (write_read [0x00]): 0x20 no ack; 0x21 no ack; 0x22 no ack; 0x23 no ack;

- `pull X low`: the RP2040 drives the line low for 20 us (12 mA) and reads it. `reads high
  (driven by the board)` means something stronger than the RP2040 holds it high, for example
  a level shifter that is not powered. The release part is the time to rise back, bounded at
  2 ms: `still low` means the line is held low or the pull-up is missing.
- `foreign activity`: both lines released and sampled 100 times over 5 ms; the counts are the
  samples read low. Not 0 on a line nobody uses means something toggles or holds it.
- `probe 0x20..0x23`: START, address + W, ACK clock and STOP by hand at 10 kHz, open drain
  only (drive low or release, never force high). `ack` or `nack`; `clock stretch max` is the
  longest wait for SCL to rise after a release, bounded at 5 ms, and `SCL held low at <bit>`
  names where it stayed low (`idle`, `bit 0` to `bit 7` sent MSB first, `ack clock`, `stop`).
  `first mismatch at <bit>, SDA expected 0, read 1` is the first level read back that
  differs from the one sent, with the line. After a failed probe the bus is freed with nine
  clock pulses and a STOP.
- `verdict`: in this order, a line that reads high while pulled low (the board drives it),
  a line held low or an SCL that never rises, activity on released lines, then whether any
  of 0x20 to 0x23 acknowledged.
- `t`: milliseconds since boot.
- `idle lines`: SDA and SCL read as plain inputs, no pull, just before the scan. A line low
  here is held by a device or a short; both low with nothing wired means the pull-ups are
  missing or the pins are swapped.
- `SDA low at idle: 9 SCL pulses sent, ...`: a device held SDA low, nine clock pulses were
  sent to release it and the lines were read again.
- `scan`: addresses that acknowledged a 1-byte read, at 100 kHz with the internal pull-ups on
  as a backstop. The next line counts the failures: no ack (nobody there), arbitration lost
  (another master or a line stuck), timeout (no end of transfer, e.g. clock stretching held),
  other.
- `bridge probe`: the bridge's own probe (`write_read` of register 0x00) at 0x20 to 0x23 and
  its result: a value, or the failure class.
- `MA12070P 0x20: [0x7c]=...`: shown when one of 0x20 to 0x23 answers. The registers are the
  ones the bridge reads: ERRORS_LIVE 0x7c, I2S_FORMAT 0x35, I2S_CONFIG 0x36, VOL_DB 0x40,
  VOL_LSB 0x41.

After the scan, when an MA12070P answered, the report runs an I2S phase at 48000 Hz and
again at 44100 Hz. It starts the bridge's I2S clocks (same PIO program, 64 BCLK per frame,
data held at 0, GP1 data, GP2 BCLK, GP3 LRCLK), reads the error register, applies the
bridge's power-up writes, then reads back the registers the bridge checks. The clocks stop
before the next phase. Without an amp the phase is replaced by
`I2S phase skipped: no MA12070P answered at 0x20 to 0x23`.

    I2S 48000 Hz, 64 BCLK per frame, data 0
      50 ms after the clocks start: [0x7c]=0x04 (bit 2 PLL error)
      10 ms after the power-up writes: [0x7c]=0x04 (bit 2 PLL error)
        [0x36] wrote 0x81, read 0x01 mismatch
        [0x35] wrote 0x08, read 0x08
        [0x40] wrote 0x36, read 0x36
        [0x41] wrote 0x00, read 0x00
        judge: Reset, registers differ from the writes
      100 ms after the power-up writes: ...
      500 ms after the power-up writes: ...

- `50 ms after the clocks start`: ERRORS_LIVE 0x7c with the clocks running and nothing
  written yet. Bits (MA12070P datasheet V1.1, table 8-14): 0 flying capacitor
  over-voltage, 1 over-current, 2 PLL error, 3 PVDD under-voltage, 4 over-temperature
  warning, 5 over-temperature error, 6 pin-to-pin low impedance, 7 DC protection.
- `after the power-up writes`: the same register read at about 10, 100 and 500 ms after the
  bridge's writes. Each written register shows the value written and the value read;
  `mismatch` means they differ.
- `judge`: what the bridge's own check concludes from that reading: `Done` (it would run),
  `Failed` (an I2C read failed), `Reset` (registers differ from the writes), `Settling` (only
  bit 2 set: checked again for 15 s after the power-up or rate change, 60 s at most, a fault
  past that), `Fault` (any other bit set). A bridge in Fault with a non-zero 0x7c here, or a
  mismatch, names the cause.

After the I2S phases comes a watch phase: the error register `0x7C` is read every 5 ms
through the bridge's own transfer path (fresh controller, 20 ms bound, recovery and one more
try), across five windows: 1 s with the clocks off, 2 s at 48000 Hz, 2 s after a switch to
44100 Hz (divider changed with the clocks running, as the bridge does), 1 s with the clocks
off again, 2 s at 48000 Hz with the I2S pins at 2 mA instead of 4 mA (set again at
the next start of the clocks). It writes nothing. Without an amp:
`watch: skipped, no MA12070P answered`.

    watch [0x7c] at 0x20 every 5 ms, through the bridge's transfer and recovery:
    clocks on at 48 kHz, 2000 ms: reads 380, failed 0; tries ok 380, no ack 0, timeout 2, other 0; recoveries 2
      values: 0x00 x378 0x04 x2; first 0x00 at 45 ms
      non-zero reads 2: read again at once, same 0, other value 0, 0x00 2, failed 0
        50 ms: 0x04 then 0x00, 1180 us apart
      lines after failures: SDA low SCL high x2;
      40 ms: timeout, SDA low, SCL high; recovery 2 pulses, then SDA high, SCL high

- `reads`, `failed`: register reads, and those that still failed after both tries. `tries`
  count each attempt: `ok`, `no ack`, `timeout`, `other` (arbitration lost included).
  `recoveries`: bus releases done.
- `values`: each distinct value read with its count (`x N`), in order of value (16 at most,
  then `+N more`); `first 0x00`: milliseconds from the window start to the first clean read.
- `non-zero reads`: every non-zero first read is read again at once. `same`: the second read
  gives the same value (a real amp error); `0x00`: the second read is clean (the first was
  corrupted in transit, I2C cannot tell); `other value`: another non-zero value; `failed`:
  the second transfer failed. The lines below list the first pairs: time in the window,
  both values and the delay between the two reads. Compare the 4 mA and the 2 mA windows.
- `lines after failures`: SDA and SCL levels read just after each failed try, counted.
- the lines that follow list the first failures of the window with their time, levels and
  recovery: pulses sent, `SCL stuck low` if SCL never rose, levels after.
