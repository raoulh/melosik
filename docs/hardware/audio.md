# Audio

## Principle

A single board receives I2S and drives the speaker: DAC, class-D amp and, depending on the
board, DSP in the same chip. The I2S does not come from the Luckfox, whose I2S0 pins carry the
screen, but from a [USB to I2S bridge](#usb-to-i2s-bridge) (D-30). Six wires are enough: I2S,
I2C and ground; seven if the AMP Pro needs 3.3 V for its I2C pull-ups (**to be measured**).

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
  I2C and ground, and 3.3 V only if the pull-up check asks for it; never the 5 V.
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
| amp /ENABLE (optional) | GP8 | 11 | 9 | not brought out |
| amp /MUTE (optional) | GP9 | 12 | 10 | not brought out |
| amp /ERROR (optional, pull-up) | GP10 | 14 | 11 | not brought out |
| GND | GND | 3 | 22 | 6 |
| 3.3 V (only if the pull-up check asks for it) | 3V3 | 36 (3V3(OUT)) | 21 | 1 (3V3) |
| status LED | GP25 (Pico LED) | - | GP16 (WS2812, on board) | - |

Sources: RP2040-Zero schematic, "Pin Out" and "RGB" (header pins 1-16 are GPIO0-15, pin 21
is 3V3, pin 22 is GND): https://files.waveshare.com/upload/4/4c/RP2040_Zero.pdf; Pico pinout, pinout figure of
the Raspberry Pi Pico datasheet: https://datasheets.raspberrypi.com/pico/pico-datasheet.pdf;
AMP Pro header, "HIFI AMP PRO User Manual V1.2" p.4, section 3.2, in
https://github.com/INNO-MAKER/AMP-Pro. Pin 6 as GND follows the Raspberry Pi 40-pin header;
the AMP Pro manual does not list its ground pins: check by continuity.

Wiring rules and open points:
- No MCLK: the AMP Pro header has none. The MA12070P needs a CLK input locked to the audio
  (datasheet p.5); how the AMP Pro feeds it is not published (oscillator or derived from
  BCLK). On the bench it reports a PLL error (bit 2 of `0x7C`) for several seconds after the
  clocks start, then clears it: the bridge checks bits 0 and 2 again for 15 s after a
  power-up or a rate change before calling a fault. The lock time is not published: **to be
  measured** with the i2c-scan watch phase.
- Do not connect the 5 V: the AMP Pro drives header pins 2 and 4 to power a Pi, and the
  RP2040-Zero 5V pin is tied to USB VBUS. The bridge takes its power from USB only; the amp
  has its own 9 to 12.6 V supply. The AMP Pro minimum is 9 V in its readme and 12 V in its
  manual: **to be measured** at 9.0 V.
- One GND wire, short, next to the I2S wires. The USB ground, this wire and, in the enclosure,
  the battery ground shared by the amp and the board form a loop: if a hum shows at idle,
  note it with the setup.
- I2C pull-ups, checked before wiring SDA and SCL. The MA12070P datasheet asks for 5 kΩ
  pull-ups to 3.3 to 5 V (p.23); whether the AMP Pro has them, and to which voltage, is not
  published (its SDA1 and SCL1 also serve its EEPROM, manual p.4). Power the AMP Pro alone and
  measure SDA and SCL against GND, **to be measured**:
  - about 3.3 V (3.0 to 3.6 V): wire them directly;
  - above 3.6 V: do not wire them, the RP2040 pins are not 5 V tolerant (input high at most
    IOVDD + 0.3 V, RP2040 datasheet table 646, p.592); fit a level shifter;
  - about 0 V or floating: the AMP Pro has no pull-ups; fit 4.7 kΩ from SDA and from SCL to
    the RP2040 3V3 (Pico pin 36, RP2040-Zero pin 21). The RP2040 internal pull-ups, which the
    firmware enables, are 50 to 80 kΩ (same table): too weak for 100 kHz on their own.

  Header pin 1 (3V3): with the AMP Pro powered alone and nothing else connected, first measure
  pin 1 against GND. If it carries a voltage, never wire it: the AMP Pro drives it, and the SDA
  and SCL reading of bench step 0 tells whether it also powers the pull-ups. Only at about 0 V,
  check with the meter the continuity from pin 1 to the EEPROM VCC and to the pull-ups, then
  wire it to the RP2040 3V3 as a seventh wire. Once wired, check the SCL rise time on the
  scope, as in step 0 of the bench protocol: under 1 us (MA12070P datasheet V1.1, Table 8-13
  p.25: SDA and SCL rise time max 1 us).
- /ENABLE, /MUTE and /ERROR are optional: the firmware mutes through the amp's I2C register
  when they are not wired. On an amp that brings them out, /ERROR needs its pull-up to 3.3 V.
- The WS2812 of the RP2040-Zero runs at 3.3 V, below its rated supply; the standard WS2812B
  order is GRB (Worldsemi datasheet p.5). The AYWHP RP2040-Zero shows the right colours with
  the GRB image (measured on the board, 2026-12-19: "no amp found" blinks red with GRB, green
  with the `led-rgb` image). The colour order of the Waveshare original is not verified: the
  human reports it as RGB, while third-party examples found online use GRB; Waveshare's wiki
  was unreachable on 2026-12-19. The `led-rgb` build is for a board wired that way. The
  Pico has no WS2812 (LED on GP25), so both images behave the same there.

## Sources

- Amp4: https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/
- AMP Pro: https://github.com/INNO-MAKER/AMP-Pro and
  https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi
- Raspberry Pi overlays (merus-amp):
  https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/README
- MA12070P (I2C pull-ups p.23, clock p.5):
  https://www.infineon.com/assets/row/public/documents/24/49/infineon-ma12070p-datasheet-en.pdf
- RP2040 (digital IO characteristics, table 646):
  https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf
- Infineon: https://www.infineon.com/evaluation-board/KIT-40W-AMP-HAT-ZW (user manual
  and application note)
- Louder HAT: https://www.tindie.com/products/sonocotta/louder-raspberry-pi-hat
- RS100-4: https://www.daytonaudio.com/images/resources/295-378-dayton-audio-rs100-4-spec-sheet-revised.pdf
- DMA105-PR: https://www.daytonaudio.com/images/resources/295-597--dayton-audio-dma105-pr-specification-sheet.pdf
