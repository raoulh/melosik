# Audio

## Principle

A single board receives I2S from the Luckfox and drives the speaker: DAC, class-D amp and,
depending on the board, DSP in the same chip. About seven wires are enough: I2S, I2C, 3.3 V and
ground.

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
| Linux driver | pcm512x (the HiFiBerry DAC+ one) | tas5805m, in the kernel since 2022 | ma120x0p, Raspberry Pi kernel only: to be ported | ma120x0p | max98357a, in the kernel |
| Max sample rate | to be checked | to be checked | 48 kHz | 48 kHz, 24 bits | to be checked |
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
- It powers the Raspberry Pi back through its connector: on the Luckfox, connect only I2S, I2C,
  3.3 V and ground.
- `ma120x0p` driver (overlay `merus-amp`) only in the Raspberry Pi kernel: to be ported.
- Capped at 48 kHz: squeezelite must resample 44.1 kHz.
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

## Sources

- Amp4: https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/
- AMP Pro: https://github.com/INNO-MAKER/AMP-Pro and
  https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi
- Raspberry Pi overlays (merus-amp):
  https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/README
- Infineon: https://www.infineon.com/evaluation-board/KIT-40W-AMP-HAT-ZW (user manual
  and application note)
- Louder HAT: https://www.tindie.com/products/sonocotta/louder-raspberry-pi-hat
- RS100-4: https://www.daytonaudio.com/images/resources/295-378-dayton-audio-rs100-4-spec-sheet-revised.pdf
- DMA105-PR: https://www.daytonaudio.com/images/resources/295-597--dayton-audio-dma105-pr-specification-sheet.pdf
