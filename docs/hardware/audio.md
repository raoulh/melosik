# Audio

## Principle

A single board receives I2S and drives the speaker: DAC, class-D amp and, depending on the
board, DSP in the same chip. The I2S does not come from the Luckfox, whose I2S0 pins carry the
screen, but from a [USB to I2S bridge](#usb-to-i2s-bridge) (D-30). Seven wires: I2S, I2C,
ground and the bridge 3.3 V on the AMP Pro booster line, plus the I2C pull-ups on the bridge
side and a jumper from the amp /ENABLE to ground (AMP-PRO V3.2, measured 2026-12-19 and 20).

Voltage sets the power. At 5 V, no amp without a boost converter exceeds about 3 W into 4 Ω
(P = V²/2R). Hence the amp is powered from the 3S battery, 9 to 12.6 V
(see [power.md](power.md)).

## Amplifier boards compared

| | HiFiBerry Amp4 | Louder Raspberry HAT | Innomaker HiFi AMP Pro | Infineon KIT_40W_AMP_HAT_ZW | MAX98357A |
|---|---|---|---|---|---|
| Where | Audiophonics | Tindie, Elecrow (Sonocotta) | Innomaker | DigiKey | Adafruit and resellers |
| Chip | TI TAS5756M: DAC, amp, DSP | TI TAS5805M: DAC, amp, DSP | Infineon MA12070P: DAC, amp, limiter | MA12070P + TPS61178 boost converter | Mono DAC and amp |
| Power | 14 W/channel into 4 Ω at 12 V | 25 W stated | ~18 W/channel into 4 Ω at 12 V (calculated) | 7 W/channel continuous, 20 W peak into 4 Ω | 3.2 W into 4 Ω at 5 V |
| Supply | 12 to 24 V, 12 to 20 V advised in 4 Ω | up to 28 V | 9 to 24 V jack, 19-20 V advised | 5 V, 2.5 A minimum | 5 V |
| Linux driver | pcm512x (the HiFiBerry DAC+ one) | tas5805m, in the kernel since 2022 | none: configured by the bridge over I2C (D-30) | ma120x0p | max98357a, in the kernel |
| Max sample rate | to be checked | to be checked | 44.1 and 48 kHz through the bridge; board 44.1 to 192 kHz (manual p.2) | 48 kHz, 24 bits | to be checked |
| Price | €84.90 (Audiophonics, 13 Dec 2026) | about $20 | $39 to 42 (Innomaker site, excl. shipping) | about $33, out of stock | €5 to 10 |
| Status | proposed | cheaper alternative | alternative from 9 V | lead for a PoE version | fallback if PoE takes priority |

None of these boards has been tried on a Luckfox. The choice between Amp4 and AMP Pro is up to
the human.

### HiFiBerry Amp4

- 65 × 56 mm; 13.85 mm above the circuit, 7 mm connector underneath; 12 mm standoffs supplied
  (HiFiBerry 3D model).
- Powered through the screw terminal, not the jack: a plug would stick out about 30 mm into the
  drawer.
- HiFiBerry DAC+ driver (pcm512x), proven. EQ possible in the chip's DSP.
- Price: €84.90 at Audiophonics (ref 19117), $64.90 at HiFiBerry.
- **To be checked**: the battery drops to 9 V and HiFiBerry states 12 V minimum. If the board
  does not hold over the whole discharge, take the AMP Pro or the Louder HAT.

### Innomaker HiFi AMP Pro

- Wired like the Amp4 for about $40. 9 to 24 V jack input (19 to 20 V advised): covers the 3S
  battery down to 3 V per cell.
- It powers the Raspberry Pi back through its connector: from the bridge, connect only I2S,
  I2C, ground and the 3.3 V to header pin 11 (booster); never the 5 V. Header pin 1 (3V3) is
  not needed.
- No Linux driver: the bridge sets the MA12070P up over I2C (D-30). The `ma120x0p` driver
  (overlay `merus-amp`) of the Raspberry Pi kernel is not used.
- The board takes 44.1 to 192 kHz (manual p.2); the bridge offers 44.1 and 48 kHz, so 44.1 kHz
  sources play without resampling.
- Innomaker calls it sensitive to overvoltage and hot-plugging. Wired permanently behind the
  battery module, it is never hot-plugged.
- Its page states 40 W peak on the Pi's 5 V: the sentence comes from the original Infineon
  board and does not apply to it.
- Footprint **to be measured**: the middle level of the drawer leaves 31 mm, standoffs included.

### Louder Raspberry HAT (Sonocotta)

Same principle as the Amp4 for a third of the price, schematics published, but bought from
outside France. Its TAS5805M is the chip to reuse if a custom carrier board ever appears.

### Infineon KIT_40W_AMP_HAT_ZW

Original board of the AMP Pro. Its 5 → 20 V boost converter lets it run on the same 5 V as the
board. The Luckfox PoE module supplies barely 2.5 A for the board, the screen and the amp
together: the limiter would have to be throttled so that peaks do not make the 5 V sag.

### Ruled out

- ES9038Q2M DAC + Wondom TPA3110 amp (Audiophonics): two boards, analog link, software EQ only.
- Wondom JAB (ADAU1701 DSP, Bluetooth): analog input, 12 to 26 V, too big.

## Speaker: Dayton Audio RS100-4

| Parameter | Value |
|---|---|
| Diameter, impedance, sensitivity | Ø 10 cm, 4 Ω, 87 dB |
| Bandwidth | 80 Hz to 20 kHz |
| Fs, Qts, Vas | 84.8 Hz; 0.53; 1.45 L |
| Xmax, Vd | 4 mm; 14.1 cm³ |
| Flange | Ø98, 6 holes Ø4.3 on Ø90 |
| Cutout | Ø77.2 |
| Depth behind the front panel | 50 mm |
| Magnet | Ø70 × 23 |
| Terminals | 4.8 and 2.8 mm, inferred from a photo: **to be checked** |
| Price | €47.90, Audiophonics ref 4946 (13 Dec 2026) |

Source: Dayton datasheet and 3D model. The ND91-4 first planned is no longer in stock. The
RS100-4 goes up to 20 kHz, which matters for a single full-range driver. The cheaper TCP115-4
stops at 5 kHz and would only suit a 2-way.

## Passive radiator: Dayton DMA105-PR

| Parameter | Value |
|---|---|
| Flange | 104 mm square, 4 holes Ø3.8 on Ø128.7 (M3 screws) |
| Cutout | Ø98 |
| Depth | 51.9 mm with the wing nut |
| Sd, Vd, stroke | 54.1 cm²; 48.7 cm³; about 9 mm |
| Mass | adjustable (Dayton datasheet); mass to add given by the simulation |
| Price | €12.90, Audiophonics ref 13746, last units (13 Dec 2026) |

Source: Dayton datasheet. Vd is more than three times that of the RS100-4.

## Tuning

Chamber of enclosure A: about 1.12 L net (see [enclosure-a.md](enclosure-a.md)). A simple
calculation puts the tuning near 70 Hz with the DMA105-PR; sealed, without a radiator, the
cutoff would rise to about 130 Hz. Both values are **to be confirmed by simulation** (added
mass, losses), then by measurement. EQ first in software (CamillaDSP), before using the amp's
DSP.

A tweeter remains possible: the amp's two channels allow a 2-way with active filtering. To be
evaluated after listening to the full-range alone.

## USB to I2S bridge

The board sends audio over USB to an RP2040 that drives the amp in I2S (D-30); firmware and
bench protocol: [src/bridge/README.md](../../src/bridge/README.md). The same pins work on a
Raspberry Pi Pico (bench) and on the AYWHP RP2040-Zero (enclosure, a clone of the Waveshare
board whose schematic is cited below): the Zero brings out GPIO0-15 and GPIO26-29 on its edge,
and its WS2812 LED is on GPIO16.

| Signal | RP2040 | Pico pin | RP2040-Zero pin | AMP Pro header pin |
|---|---|---|---|---|
| I2S data | GP2 | 4 | 3 | 40 (GPIO21, IIS_DOUT) |
| I2S bit clock | GP3 | 5 | 4 | 12 (GPIO18, IIS_BCLK) |
| I2S word clock | GP4 | 6 | 5 | 35 (GPIO19, IIS_LRCLK) |
| I2C SDA | GP6 | 9 | 7 | 3 (SDA1) |
| I2C SCL | GP7 | 10 | 8 | 5 (SCL1) |
| amp booster | 3V3 | 36 (3V3(OUT)) | 21 | 11 (GPIO17) |
| amp /ENABLE | GP8, reserved, not wired | 11 | 9 | 8 (GPIO14), jumpered to GND (pin 14) |
| amp /MUTE | GP9, reserved, not wired | 12 | 10 | 10 (GPIO15), not wired |
| amp /ERROR | GP10, reserved, not wired | 14 | 11 | 16 (GPIO23), not wired |
| GND | GND | 3 | 22 | 6 |
| I2C pull-ups, 2.2 kΩ from SDA and from SCL | 3V3 | 36 (3V3(OUT)) | 21 | - |
| status LED | GP25 (Pico LED) | - | GP16 (WS2812, on board) | - |

Sources: RP2040-Zero schematic, "Pin Out" and "RGB" (header pins 1-16 are GPIO0-15, pin 21
is 3V3, pin 22 is GND): https://files.waveshare.com/upload/4/4c/RP2040_Zero.pdf; Pico pinout, pinout figure of
the Raspberry Pi Pico datasheet: https://datasheets.raspberrypi.com/pico/pico-datasheet.pdf;
AMP Pro header, "HIFI AMP PRO User Manual V1.2" p.4, section 3.2, in
https://github.com/INNO-MAKER/AMP-Pro, for pins 3, 5, 12, 35 and 40. Pins 8, 10, 11 and 16:
the `merus-amp` overlay the AMP Pro readme asks for (GPIO14 enable, GPIO15 mute, GPIO17
booster, GPIO23 error), and the voltages measured on the AMP-PRO V3.2 in hand
([bench log](bench-log.md#amp-pro-header-voltages-and-enable-current), 2026-12-19). The V1.2
manual is wrong for V3.2: it shows these four pins unconnected and 4.7 kΩ I2C pull-ups (R4,
R6), where the V3.2 board carries 22 Ω series resistors (R4, R6, R7 marked "220"). Pin 6 as
GND follows the Raspberry Pi 40-pin header; pin 14 as GND was used on the bench (same
[bench log](bench-log.md#amp-pro-header-voltages-and-enable-current) entry); the AMP Pro
manual does not list its ground pins.

Wiring rules and open points:
- No MCLK: the AMP Pro header has none. The MA12070P needs a CLK input locked to the audio
  (datasheet p.5); how the AMP Pro feeds it is not published (oscillator or derived from
  BCLK). On the bench it reports a PLL error (bit 2 of `0x7C`) for several seconds after the
  clocks start, then clears it: the bridge checks that bit again for 15 s after a power-up or
  a rate change before calling a fault (60 s in total since the last power-up or passing
  check, however often rate changes restart the window). The lock time is not published.
  First bench value, at 12.0 V: `0x7C` read `0x04` through the first scan cycles and `0x00`
  from about t = 13 s after the scan tool started, with and without clocks (scan tool at
  `00b628d`, [bench log](bench-log.md#pll-lock), 2026-12-20). The single-read `0x01` (FCOV,
  not tolerated: a non-zero read is confirmed by a second read) seen with the clocks running
  was gone on a re-read 430 µs later every time (scan tool at `a7ea089`, 0 of 9 confirmed,
  [bench log](bench-log.md#pll-lock), 2026-12-20). The lock time at 9.0 V and after a rate
  change: **to be measured** on the bridge's serial port (`PLL settling` then `check passed`
  event lines, [Diagnostics](../../src/bridge/README.md#diagnostics)), or with the i2c-scan
  watch phase for a 5 ms resolution. The MA12070P also keeps every error bit seen since its
  last clear in `0x6D`, cleared by setting then clearing bit 2 (`eh_clear`) of `0x2D`
  (datasheet V1.1, register map; same bit meanings as `0x7C`): the bridge shows it as
  `accumulated` and clears it on `c`. The same toggle also clears the error register that
  holds a DC protection shutdown and restarts the power stage (datasheet V1.1 p.17, DC
  protection; p.26; register `0x2D` p.77), so the bridge refuses `c` while `0x7C` is non-zero.
  Not yet checked on the board.
- Do not connect the 5 V: the AMP Pro drives header pins 2 and 4 to power a Pi, and the
  RP2040-Zero 5V pin is tied to USB VBUS. The bridge takes its power from USB only; the amp
  has its own 9 to 12.6 V supply. The AMP Pro minimum is 9 V in its readme and 12 V in its
  manual: **to be measured** at 9.0 V.
- One GND wire, short, next to the I2S wires. The USB ground, this wire and, in the enclosure,
  the battery ground shared by the amp and the board form a loop: if a hum shows at idle,
  note it with the setup.
- I2C pull-ups, mandatory: 2.2 kΩ from SDA and from SCL to the RP2040 3V3 (Pico pin 36,
  RP2040-Zero pin 21), fitted on the bridge side; SDA and SCL are wired directly, without a
  level shifter. The AMP-PRO V3.2 has no I2C pull-ups: with the amp powered alone, SDA and SCL
  float at about 1.15 V and header pin 1 reads 0 V, and R4, R6 and R7 are 22 Ω series
  resistors ([bench log](bench-log.md#amp-pro-header-voltages-and-enable-current),
  2026-12-19). Header pin 1 is therefore not needed. Why 2.2 kΩ: 1.5 mA at 3.3 V, under the
  3 mA sink of standard mode, and a faster rise than the 5 kΩ the MA12070P datasheet asks
  for (V1.1, p.23). The RP2040 internal pull-ups, which the firmware enables, are 50 to
  80 kΩ (RP2040 datasheet table 646, p.592): too weak on their own. Measured on a breadboard
  harness ([bench log](bench-log.md#i2c-pull-ups-and-read-errors), 2026-12-20): 0 read
  errors in 1600 with the clocks off; with the clocks running, 0.87 % with 2.2 kΩ against
  1.73 % with 4.7 kΩ, and 0.81 to 1.00 % at `a7ea089`, absorbed by the firmware retries. The rest is attributed to coupling between the
  breadboard wires, not proven: the error rate on a soldered harness (pass: 0 failures over a
  watch run at 48 and 44.1 kHz) and the SDA and SCL rise time (under 1 µs, MA12070P datasheet
  V1.1, Table 8-13 p.25) are **to be measured**. On another board revision, measure SDA and
  SCL first, as in step 0 of the bench protocol: about 3.3 V needs no pull-ups; above 3.6 V
  needs a level shifter, the RP2040 pins not being 5 V tolerant (input high at most IOVDD +
  0.3 V, table 646).
- /ENABLE (pin 8) and booster (pin 11) must both be set, or the MA12070P stays off and does
  not answer on I2C at `0x20`. With the AMP-PRO V3.2 powered alone, pin 8 reads 4.2 V
  (/ENABLE pulled high: disabled), pin 10 0.2 V (/MUTE pulled low), pin 11 0 V and pin 16
  3 V (/ERROR, open drain, pulled up). Pin 11 at 3.3 V with pin 8 to GND took the amp supply
  from 0.000 A to 0.020 A and the amp answered (bench log:
  [enable current](bench-log.md#amp-pro-header-voltages-and-enable-current), 2026-12-19;
  [first contact](bench-log.md#i2c-pull-ups-and-read-errors), 2026-12-20). Current wiring: a
  jumper from pin 8 to GND (pin 14) and a wire from pin 11 to the bridge 3V3. On the bench
  pin 8 was grounded after power-up; the `merus-amp` driver sets the booster, waits 200 ms
  "until stable PVDD", then pulls /ENABLE low (`ma120x0p.c`, probe). Starting with pin 8 already
  grounded at power-up: **to be measured**. Pin 10 is left unwired, pulled low by the board;
  whether the amp plays sound that way: **to be measured**. With 3.3 V on pin 10, measured on
  the header, the AMP-PRO V3.2 gave no sound
  ([bench log](bench-log.md#no-sound-from-the-amp-pro-v32), 2026-12-21). Whether header pin 10
  reaches pin 34 (/MUTE) of the MA12070P on the V3.2: **to be measured** (continuity,
  unpowered).
- Pin 8 must not be wired to GP8: its pull-up goes to a rail above 3.6 V (4.2 V read),
  beyond the RP2040 IO absolute maximum (IOVDD + 0.5 V, 3.8 V, RP2040 datasheet table 643).
  Neither an open drain nor a series resistor is enough: released, in reset, in BOOTSEL or
  with the bridge unpowered (the amp is powered first), the pin would still see the 4.2 V,
  and the RP2040 datasheet gives no injection current limit to size a resistor against.
  Driving /ENABLE from the bridge needs an external switch that keeps the 4.2 V off the
  RP2040 pin: an N-MOSFET (2N7002 class) or an NPN pulling pin 8 to GND, its gate or base
  driven by GP8, with a pull-down so that the amp stays disabled while the bridge is in reset
  or unpowered. The choice is made in the follow-up task, once the pull-up value and its rail
  are measured (**to be measured**: ohmmeter from pin 8 to pin 2 or 4, amp unpowered). The
  firmware drives GP8 push-pull high today; with the switch the polarity is inverted (switch
  on = /ENABLE low), so that line must change before any wire goes on GP8. Until then GP8 to
  GP10 stay reserved and unwired, the firmware muting through the amp's I2C register.
- The WS2812 of the RP2040-Zero runs at 3.3 V, below its rated supply; the standard WS2812B
  order is GRB (Worldsemi datasheet p.5). The AYWHP RP2040-Zero shows the right colours with
  the GRB image ([bench log](bench-log.md#led-colour-order), 2026-12-19: "no amp found" blinks red with GRB, green
  with the `led-rgb` image). The colour order of the Waveshare original is not verified: the
  human reports it as RGB, while third-party examples found online use GRB; Waveshare's wiki
  was unreachable on 2026-12-19. The `led-rgb` build is for a board wired that way. The
  Pico has no WS2812 (LED on GP25), so both images behave the same there.

## Sources

- Amp4: https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/
- AMP Pro: https://github.com/INNO-MAKER/AMP-Pro and
  https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi
- Raspberry Pi overlays (merus-amp):
  https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/README;
  pins of the overlay:
  https://raw.githubusercontent.com/raspberrypi/linux/rpi-6.12.y/arch/arm/boot/dts/overlays/merus-amp-overlay.dts;
  booster and enable order of the driver:
  https://raw.githubusercontent.com/raspberrypi/linux/rpi-6.12.y/sound/soc/codecs/ma120x0p.c
- MA12070P (I2C pull-ups p.23, clock p.5):
  https://www.infineon.com/assets/row/public/documents/24/49/infineon-ma12070p-datasheet-en.pdf
- RP2040 (digital IO characteristics, table 646):
  https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf
- Infineon: https://www.infineon.com/evaluation-board/KIT-40W-AMP-HAT-ZW (user manual
  and application note)
- Louder HAT: https://www.tindie.com/products/sonocotta/louder-raspberry-pi-hat
- RS100-4: https://www.daytonaudio.com/images/resources/295-378-dayton-audio-rs100-4-spec-sheet-revised.pdf
- DMA105-PR: https://www.daytonaudio.com/images/resources/295-597--dayton-audio-dma105-pr-specification-sheet.pdf
