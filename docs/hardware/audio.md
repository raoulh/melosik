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
| Status | second amp of the project (D-68), for the radio without a battery | cheaper alternative | amp of the first radio, from 9 V | lead for a PoE version | fallback if PoE takes priority |

The AMP Pro plays in the first radio. The Amp4 is the second amp of the project (D-68), not tried yet: one
bridge board serves both, each has its own drawer.

### HiFiBerry Amp4

- 65 × 56 mm; 13.85 mm above the circuit, 7 mm connector underneath; 12 mm standoffs in the
  HiFiBerry 3D model. Whether the board comes with standoffs is to be checked on receipt.
- **It has its own drawer**, on a 12 V adapter, without a battery: [the radio without a
  battery](enclosure-a.md#the-radio-without-a-battery). Its holes are not those of the AMP Pro, so neither
  board goes in the drawer of the other. That drawer has printed posts: the M3 × 12 standoffs are for the bench.
- Powered through the screw terminal, not the jack: a plug would stick out about 30 mm into the
  drawer.
- **It feeds the Luckfox, the screen and the bridge** by the 5 V of its header (D-68). HiFiBerry publishes no current
  for it: [to be measured first](power.md#what-to-measure-on-the-first-amp4).
- HiFiBerry DAC+ driver (pcm512x), proven. EQ possible in the chip's DSP.
- Price: €84.90 at Audiophonics (ref 19117), $64.90 at HiFiBerry.
- **To be checked**: the battery drops to 9 V and HiFiBerry states 12 V minimum. If the board
  does not hold over the whole discharge, take the AMP Pro or the Louder HAT.
- **Before a speaker is connected**: measure its gain, by
  [its first power-up](../../src/bridge/README.md#first-power-up-of-an-amp4). The bridge lowers this amp
  by 1.5 dB so that [one config fits both](#voltage-at-full-scale), on a gain not published.

### Innomaker HiFi AMP Pro

- Wired like the Amp4 for about $40. 9 to 24 V jack input (19 to 20 V advised): covers the 3S
  battery down to 3 V per cell.
- It powers the Raspberry Pi back through its connector: from the bridge, connect only I2S,
  I2C, ground and the 3.3 V to header pin 11 (booster); never feed its 5 V. Header pin 1 (3V3) is
  not needed.
- No Linux driver: the bridge sets the MA12070P up over I2C (D-30). The `ma120x0p` driver
  (overlay `merus-amp`) of the Raspberry Pi kernel is not used.
- The board takes 44.1 to 192 kHz (manual p.2); the bridge offers 44.1 and 48 kHz, so 44.1 kHz
  sources play without resampling.
- Innomaker calls it sensitive to overvoltage and hot-plugging. Wired permanently behind the
  battery module, it is never hot-plugged.
- Its page states 40 W peak on the Pi's 5 V: the sentence comes from the original Infineon
  board and does not apply to it.
- Size, measured by the human on the part, 2026-12-23: board 55 × 65 mm, 1.6 mm thick; 15.3 mm from
  the underside of the board to the top of the capacitors; header going 14 mm down under the board,
  its opening in the tray about 54 × 8 mm.
- Measured by the human on the part, 2026-12-27:

  | What | Value |
  |---|---|
  | Four mounting holes, one at each corner | Ø2.75, centre 3.4 mm from both edges: M2.5 screws, not M3 |
  | 40-pin header | 1.5 mm from its long edge |
  | Green terminal | on the opposite long edge, 6.8 mm from the short edge, the front one in the enclosure |
  | Tall parts | end 44 mm from the edge opposite the header |
  | Parts under the board, the header aside | 2.8 mm |

  Still open: [what the drawer takes for granted](enclosure-a.md#to-be-measured-on-receipt).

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
| Diameter, impedance, sensitivity | Ø 10 cm, 4 Ω, 87.5 dB at 2.83 V, 1 m |
| Bandwidth | 80 Hz to 20 kHz |
| Fs, Qts, Vas | 84.8 Hz; 0.53; 1.45 L |
| Qes, Qms | 0.66; 2.55 |
| Re, Le at 1 kHz, Bl | 3 Ω (2.96 in the measurement file); 0.28 mH; 3.18 T·m |
| Mms, Cms, Sd | 4.3 g (4.25 in the measurement file); 0.83 mm/N; 35.3 cm² |
| Rated power | 30 W RMS |
| Xmax, Vd | 4 mm; 14.1 cm³ |
| Flange | Ø98, 6 holes Ø4.3 on Ø90 |
| Cutout | Ø77.2 |
| Depth behind the front panel | 50 mm |
| Magnet | Ø70 × 23 |
| Terminals | 4.8 and 2.8 mm, inferred from a photo: **to be checked** |
| Price | €47.90, Audiophonics ref 4946 (13 Dec 2026) |

Source: Dayton datasheet and 3D model; electrical and mechanical parameters read on 22 Dec
2026 in the datasheet and in Dayton's measurement file (links in [Sources](#sources)). The
simulation takes the measurement file where it is more precise. The ND91-4 first planned is no longer in stock. The
RS100-4 goes up to 20 kHz, which matters for a single full-range driver. The cheaper TCP115-4
stops at 5 kHz and would only suit a 2-way.

## Passive radiator: Dayton DMA105-PR

| Parameter | Value |
|---|---|
| Flange | 104 mm square, 4 holes Ø3.8 on Ø128.7 (M3 screws) |
| Cutout | Ø98 |
| Depth | 51.9 mm with the wing nut |
| Sd, Vd, Xmax | 54.1 cm²; 48.7 cm³; 9 mm |
| Fs, Qms, Vas | 37.9 Hz; 7.80; 2.5 L |
| Mms, Cms, Rms | 29.3 g without added mass; 0.60 mm/N; 0.90 kg/s |
| Mass to add | none, see [Tuning](#tuning) |
| Threaded rod for the mass | thread, usable length, mass per washer: not published, **to be measured** |
| Price | €12.90, Audiophonics ref 13746, last units (13 Dec 2026) |

Source: Dayton datasheet, read on 22 Dec 2026. Vd is more than three times that of the RS100-4.

## Tuning

Result of the simulation `hw/acoustics/speaker_box.py` (run and options:
[hw/README.md](../../hw/README.md)). Nothing here is measured on the enclosure yet.

### Recommendation

- **High-pass 60 Hz, 4th-order Butterworth, mandatory.** Below the tuning the air spring no
  longer holds the cone. The player applies it from the board config, with a limiter
  ([below](#high-pass-filter)).
- **With the filter running: stay under 12 W, about 6.9 V RMS,** as long as the tuning is not
  measured. The limiter of the board config holds a sine under it with the AMP Pro. A square wave
  or very compressed music carries up to 3 dB more at the same peak. The start log tells whether
  both run: `equalizer on, with limiter`.
- **Without the filter: stay under 3.8 W, about 3.9 V RMS at the speaker.** Set the bridge
  mixer (`PCM`) at −16 dB or lower (`amixer -- sset PCM -16dB`): even a full-scale sine then
  stays under it, whatever the amp gives [at full scale](#voltage-at-full-scale). This is any
  sound that does not go through the player with its `[eq]` section: a bench tone
  (`speaker-test`, `aplay`), another player, a config without `[eq]`. At full power the cone
  would travel 8 to 9 mm each way, for an Xmax of 4 mm.
- **The local alarm ignores that mixer level.** The player puts the mixer back at 0 dB and
  applies the alarm volume itself, half a decibel per step below 100. With a config without
  `[eq]`, keep every alarm volume (the server's and `alarm.volume`) at 68 (−16 dB) or lower, or
  set no alarm.
- **Then measure the tuning** ([below](#measuring-the-tuning-without-a-microphone)). If it is as
  computed, the limit is about 22 W: the Amp4's full power fits, the AMP Pro's too but with
  almost no margin at 12.6 V (19.8 W). With a radiator 5 or 10 g lighter than its sheet, which
  is a real doubt, the limit drops to 16.9 or 12.8 W.
- **Radiator: no mass added** (0 g, no washer on its rod) for a tuning at about 68 Hz in the
  1.12 L net chamber. Add mass only if the measurement asks for it.
- **Bass boost: only with the limiter** above about 11 W. +3 dB below 150 Hz doubles the power.

With the nominal parameters and the filter, speaker limited around 114 Hz:

| Amp, supply | Power into 4 Ω | Speaker, peak (Xmax 4 mm) | Radiator, peak (Xmax 9 mm) | Level at 1 m, 70 / 100 Hz |
|---|---|---|---|---|
| Amp4, full battery at 12.6 V | 15.4 W | 3.3 mm (8.1 without filter) | 4.0 mm | 88 / 94 dB |
| Amp4, 12 V | 14 W | 3.2 mm (7.7) | 3.8 mm | 87 / 93 dB |
| Amp4, battery at 9 V | 7.9 W | 2.4 mm (5.8) | 2.9 mm | 85 / 91 dB |
| AMP Pro, full battery at 12.6 V | 19.8 W | 3.8 mm (9.2) | 4.6 mm | 89 / 95 dB |
| AMP Pro, 12 V | 18 W | 3.6 mm (8.7) | 4.3 mm | 89 / 94 dB |
| AMP Pro, battery at 9 V | 10.1 W | 2.7 mm (6.6) | 3.3 mm | 86 / 92 dB |

The 12.6 V and 9 V powers follow from the square of the voltage. Powers are nominal: the RMS
voltage that gives them into 4 Ω, for a sine. They are ceilings: what the supply allows before
the amp clips, not what a full-scale signal gives ([below](#voltage-at-full-scale)).

By ear, against a sealed 0.8 L chamber (enclosure 100 mm deep) at the same volume setting: more
body in bass guitar, kick drum and low male voices, about +4 dB from 70 to 80 Hz, +3.5 dB at
100 Hz, +1.6 dB at 150 Hz, no difference above 250 Hz. It is not deep bass: the level is 10 dB
down at 69 Hz, and below about 57 Hz the sealed chamber, unfiltered, plays louder.

![Level at 1 m](img/response.png)
![Peak excursion at 14 and 18 W](img/excursion.png)

### High-pass filter

The equalizer belongs to the player ([software/audio.md](../software/audio.md#equalization)),
which applies it to everything it plays, the alarm sound included. A 4th-order Butterworth is two
cascaded 2nd-order high-pass sections:

```toml
[eq]
filters = [
  { type = "highpass", freq_hz = 60.0, q = 0.5412, gain_db = 0.0 },
  { type = "highpass", freq_hz = 60.0, q = 1.3066, gain_db = 0.0 },
]
limiter.threshold_db = -9.5
```

The threshold keeps a sine under 12 W while the tuning is not measured. −9.5 dBFS comes from the
voltage measured at the terminals of the AMP Pro (below): 6.6 V RMS and 11 W into 4 Ω. That is the
threshold of the highest reading, less 0.3 dB for the multimeter, whose error is not known.

It holds for the Amp4 too, because the bridge lowers that amp by a fixed 1.5 dB
(`TAS5756M_TRIM_HALF_DB` in `src/bridge/core/src/amp.rs`, computed from `TAS5756M_FULL_SCALE_V` next
to it). The Amp4 is not measured: 1.5 dB brings the highest reading of its datasheet, 26 dBV + 1, to
18.9 V RMS at full scale, 0.4 dB under the AMP Pro, and to 10.0 W at the threshold, 0.8 dB under
12 W. That ±1 dB is only typical, so the gain is measured before a speaker is connected.

#### Voltage at full scale

Both amps have a fixed gain: 0 dBFS gives a voltage that does not depend on the supply. The
supply only sets where the amp clips, at most 12.6 V peak on a full battery (8.9 V RMS for a
sine). Neither datasheet states the voltage at 0 dBFS in full, and only the AMP Pro is measured:

- **AMP Pro (MA12070P)**: gain of about 25.6 dB, flat from 20 Hz to 5 kHz, the same at 1, 5 and
  10 W (datasheet p. 38, figures 10-25 to 10-28, read on the curves). The reference is not
  given: 1 V RMS or 1 V peak at 0 dBFS, 3 dB apart. The measurement settles it: 1 V RMS
  (19.1 V expected); 1 V peak would give 13.5 V.
- **Amp4 (TAS5756M)**: 20 or 26 dBV, typical variation ±1 dBV (datasheet p. 11), chosen by
  resistors on the board; TI recommends 20 dBV up to 13 V of supply and 26 dBV above (p. 52).
  HiFiBerry does not publish which one the Amp4 uses. The datasheet does not say either that
  dBV means volts RMS for a full-scale sine: it is read that way here.

A sine into 4 Ω, mixer at 0 dB, before the supply limits it, from the highest voltage to the
lowest. The last column is 20·log10(6.93 / V at 0 dBFS), the threshold that gives 12 W, rounded
down to stay under it:

| Amp, reading | At 0 dBFS | At −30 dBFS | At −9.5 dBFS | Threshold for 12 W |
|---|---|---|---|---|
| Amp4, 26 dBV + 1, without the trim | 22.4 V RMS | 0.71 V | 7.5 V, 14.1 W | −10.2 dBFS |
| **AMP Pro, measured at 200 Hz** | 19.8 V RMS | **0.627 V** | 6.6 V, 11.0 W | −9.2 dBFS |
| **AMP Pro, measured at 1 kHz** | 19.5 V RMS | **0.618 V** | 6.5 V, 10.7 W | −9.1 dBFS |
| AMP Pro, 25.6 dB over 1 V RMS | 19.1 V RMS | 0.60 V | 6.4 V, 10.2 W | −8.8 dBFS |
| Amp4, 26 dBV + 1, lowered by 1.5 dB | 18.9 V RMS | 0.60 V | 6.3 V, 10.0 W | −8.7 dBFS |
| Amp4, 26 dBV, lowered by 1.5 dB | 16.8 V RMS | 0.53 V | 5.6 V, 7.9 W | −7.7 dBFS |
| Amp4, 20 dBV, lowered by 1.5 dB | 8.4 V RMS | 0.27 V | 2.8 V, 2.0 W | −1.7 dBFS |

Measured on 2026-12-24: AMP Pro, speaker connected, 12 V supply, `PCM` at 0 dB, sines at −30 dBFS
played by `aplay`, multimeter in AC volts between L+ and L−. In these two rows the −30 dBFS column
is the reading; the others are computed from it
([bench log](bench-log.md#output-level-of-the-amp-pro)).

- Not known: the error of the multimeter, and the voltage at the threshold itself, which rests on
  the gain staying the same at 10 W, as the datasheet curves show.
- The margin holds for a sine only. A square wave at the same peak carries twice the power, up
  to 22 W with the AMP Pro, which is the limit with a tuning as computed and above it with a
  lighter radiator. For 12 W with a square wave too, the threshold is 3 dB lower.

**Measure it first**, before any listening, on an amp not measured yet. For the Amp4, follow
[its first power-up](../../src/bridge/README.md#first-power-up-of-an-amp4) instead: what changes
then is the trim of the bridge, never the threshold, which both amps share. For another amp:

1. Set the mixer at 0 dB: `amixer sset PCM 0dB`, then read it back with `amixer sget PCM`.
2. Play a 1 kHz sine at −30 dBFS. Through Melosik, with LMS at full volume and no replay gain, it
   comes out unchanged: the high-pass filter takes less than 0.001 dB at 1 kHz and the limiter
   does not act under its threshold. `aplay` gives the same, app stopped.
3. Read the AC voltage V between the two speaker terminals. Both are live (bridged output):
   battery-powered meter only, never a grounded probe. The meter must be specified at 1 kHz,
   otherwise use a 400 Hz sine.
4. V0 = 31.6 × V is the voltage at 0 dBFS, and the threshold is 20·log10(6.9 / V0), rounded
   down, less 0.3 dB if the error of the meter is not known.
5. Before anything else plays, put the mixer back at −16 dB or lower:
   `amixer -- sset PCM -16dB` (without `--`, `-16dB` is read as options), then read it back
   with `amixer sget PCM`.

Once the tuning too is measured as computed, the 12 W limit can rise, and the threshold with it.

CamillaDSP equivalent: `type: BiquadCombo`, `parameters: {type: ButterworthHighpass, freq: 60, order: 4}`.
For an amp's DSP, the raw coefficients, normalized to a0 = 1, with
y = b0·x + b1·x1 + b2·x2 − a1·y1 − a2·y2. Some DSPs store a1 and a2 with the opposite sign.

| Rate, section | b0 = b2 | b1 | a1 | a2 |
|---|---|---|---|---|
| 44.1 kHz, Q 0.5412 | 0.992146079812 | −1.984292159624 | −1.984255907290 | 0.984328411958 |
| 44.1 kHz, Q 1.3066 | 0.996721200037 | −1.993442400074 | −1.993405980568 | 0.993478819580 |
| 48 kHz, Q 0.5412 | 0.992780954267 | −1.985561908534 | −1.985531288358 | 0.985592528709 |
| 48 kHz, Q 1.3066 | 0.996988158272 | −1.993976316544 | −1.993945566607 | 0.994007066481 |

| Filter, 0 g added | Power before Xmax | SPL at 60 / 70 / 80 / 100 Hz, 2.83 V |
|---|---|---|
| none | 3.8 W | 77.2 / 80.1 / 81.9 / 84.7 dB |
| 2nd order, 60 Hz, Q 0.707 | 14.5 W | 74.2 / 78.2 / 80.7 / 84.2 dB |
| 2nd order, 65 Hz, Q 0.707 | 18.3 W | 73.4 / 77.7 / 80.3 / 84.0 dB |
| 2nd order, 70 Hz, Q 0.707 | 23.1 W | 72.6 / 77.1 / 79.9 / 83.8 dB |
| 4th order, 50 Hz | 9.5 W | 76.3 / 79.8 / 81.8 / 84.7 dB |
| 4th order, 55 Hz | 14.6 W | 75.4 / 79.5 / 81.7 / 84.7 dB |
| **4th order, 60 Hz** | **22.1 W** | **74.2 / 79.0 / 81.5 / 84.7 dB** |
| 4th order, 65 Hz | 22.2 W | 72.6 / 78.2 / 81.1 / 84.6 dB |

A single section (70 Hz, Q 0.707) protects as well and costs 1 to 2 dB from 60 to 80 Hz.

### Variants

At 2.83 V, 1 m, half space. F3 and F10 are the −3 and −10 dB points, with the 60 Hz filter.
Powers are searched from 15 Hz up. That bound sets the two unfiltered sealed ones: from 5 Hz up
they are 4.8 W (0.8 L) and 4.2 W (1.12 L). It does not change the 3.8 W.

| Chamber, mass added | Tuning | Power, no filter | Power, filter | F3 / F10 | SPL at 50 / 60 / 70 / 80 / 100 Hz, filter |
|---|---|---|---|---|---|
| **1.12 L, 0 g** | **68 Hz** | 3.8 W | 22.1 W | 109 / 69 Hz | 62.4 / 74.2 / 79.0 / 81.5 / 84.7 dB |
| 1.12 L, +5 g | 63 Hz | 3.5 W | 21.0 W | 112 / 70 Hz | 65.7 / 74.8 / 78.8 / 81.2 / 84.3 dB |
| 1.12 L, +10 g | 59 Hz | 3.2 W | 20.1 W | 114 / 71 Hz | 67.4 / 74.7 / 78.4 / 80.9 / 84.1 dB |
| 1.12 L, +20 g | 53 Hz | 2.8 W | 19.0 W | 116 / 72 Hz | 67.9 / 74.1 / 77.9 / 80.4 / 83.8 dB |
| 1.12 L, +30 g | 48 Hz | 2.4 W | 18.3 W | 118 / 73 Hz | 67.4 / 73.6 / 77.6 / 80.1 / 83.5 dB |
| Sealed 0.8 L | Fc 142 Hz, Qtc 0.89 | 13.4 W | 21.8 W | 137 / 87 Hz | 61.8 / 69.3 / 73.9 / 76.9 / 81.1 dB |
| Sealed 1.12 L | Fc 128 Hz, Qtc 0.80 | 9.9 W | 16.7 W | 129 / 80 Hz | 63.4 / 70.8 / 75.4 / 78.3 / 82.1 dB |

Added mass gains 3 to 5 dB at 50 Hz, where the level is already very low, 0.6 dB at most at
60 Hz, and costs up to 1.4 dB at 70 Hz. Washers would also eat into the 8.4 mm between the
rod's wing nut and the speaker magnet ([enclosure-a.md](enclosure-a.md)). The "about 130 Hz"
quoted so far for a sealed enclosure is the 1.12 L chamber; a 0.8 L one is at 142 Hz.

### Assumptions and their weight

Lumped model: rigid pistons, one air spring, half space, 20 °C, up to about 500 Hz. Parameters
come from the Dayton sheets (tables above); recomputing Fs, Vas, Qes, Qts, Vd and Rms from the
others agrees within 1 %. In the 1.12 L chamber the absolute level reads 3.1, 2.6, 2.3 and 2.2 dB
above Dayton's own measurement (`RS100-4@0.frd`) at 200, 300, 400 and 500 Hz; in a 50 L box,
without the chamber's own rise, 1.1 to 1.8 dB. Trust the differences between variants more than
the levels.

| Uncertain value | Taken | If wrong | Tuning | Power, 60 Hz filter | SPL at 60 / 70 Hz |
|---|---|---|---|---|---|
| reference | | | 68 Hz | 22.1 W | 74.2 / 79.0 dB |
| Net volume: the radiator's own volume, wires and damping are not deducted | 1.12 L; the 3D model now gives 1.11 L, 0.6 % less | −10 % | 71 Hz | 21.9 W | 73.2 / 78.3 dB |
| | | +10 % | 66 Hz | 20.4 W | 75.0 / 79.5 dB |
| Leakage and absorption Ql: **estimated**, a small printed box closed by a gasket | 10 | 5 | 68 Hz | 23.9 W | 73.4 / 78.2 dB |
| | | 20 | 68 Hz | 21.2 W | 74.6 / 79.4 dB |
| Radiator Qms | 7.80 | halved | 68 Hz | 22.5 W | 73.0 / 78.2 dB |
| Radiator Cms | 0.60 mm/N | −20 % / +20 % | 71 / 66 Hz | 18.6 / 22.0 W | |
| Speaker Cms | 0.83 mm/N | −20 % / +20 % | 68 Hz | 23.0 / 21.2 W | |
| Radiator moving mass Mms | 29.3 g, "no additional mass added" | 5 g lighter | 75 Hz | 16.9 W | 72.0 / 78.6 dB |
| | | 10 g lighter | 84 Hz | 12.8 W | 67.0 / 76.5 dB |

Without a filter, the 3.8 W limit moves between 3.2 W (speaker suspension 20 % softer) and 4.6 W
(20 % stiffer) over these cases.

The radiator mass weighs most. Dayton states 29.3 g without added mass, but a
[buyer's review](https://www.audiophonics.fr/en/loudspeakers/dayton-audio-dma105-pr-passive-radiator-1016cm-p-13746.html)
(15 May 2021) finds that the figures match the radiator with one weight and its screw. The 5
and 10 g steps are **estimated** to bracket that doubt. Putting the missing mass back gives
the reference result exactly. A stiffer radiator suspension gives almost the same impedance as a
lighter radiator, so the mass added in the measurement below corrects the tuning in both cases
but does not tell what the radiator weighs.

### Measuring the tuning without a microphone

Needed: a multimeter with a 2 V AC range or millivolt resolution (the voltages to read go down to
about 0.25 V, a 200 V range is useless), a 10 Ω 5 W resistor, a sine generator (for example
`speaker-test -t sine -f 71`, or test files), a scale to 0.1 g. Chamber closed and sealed,
speaker and radiator in place.

1. **Set the level first, speaker disconnected.** High-pass filter and EQ off, volume at zero,
   play a 71 Hz sine and raise the volume to 1 V AC at the amp output. A full-scale test tone
   may drive the amp up to its supply, about 9 V, too much for the speaker without its filter;
   1 V stays far below Xmax.
   With no signal the meter must read close to 0: some meters react to the amp's switching
   residue.
2. Leave the amp powered, stop the tone and, without touching the volume, wire the resistor in
   series between one amp output and the speaker. Do not let the two output wires touch. Both
   outputs of these amps are live: never connect one to ground, nor the ground clip of an
   oscilloscope. Restart the tone at 71 Hz and check that Vs + Vr is about 1 V before the sweep.
3. From 40 to 160 Hz, in 5 Hz steps, then 1 Hz steps around the extremes, note the voltage
   across the speaker, Vs, and across the resistor, Vr. The impedance is 10 × Vs / Vr ohm.
   Expected: a peak near **50 Hz** (about 8 Ω), a minimum near 71 Hz (about 3.5 Ω), a peak near
   137 Hz (about 13 Ω).
4. **Decide on the lower peak**, sharper than the minimum and almost independent of the chamber
   volume and of leaks. Confirm with the minimum. It is flat (within 2 % from 66 to 76 Hz), so
   rather note the two frequencies, one on each side, where the impedance is 5 Ω (Vs is half of
   Vr), and take their midpoint.

| Lower peak | Minimum | Midpoint at 5 Ω | Meaning | Action |
|---|---|---|---|---|
| under 48 Hz | under 70 Hz | under 77 Hz | radiator heavier or its suspension softer | add nothing |
| 48 to 51 Hz | 69 to 73 Hz | 76 to 81 Hz | as computed (50, 71 and 78 Hz) | add nothing |
| above 51, up to 56 Hz | 73 to 80 Hz | 80 to 85 Hz | radiator lighter (54, 77 and 83 Hz: 5 g), or its suspension stiffer | add mass, step 5 |
| above 56 Hz | over 80 Hz | over 85 Hz | radiator much lighter (59, 86 and 89 Hz: 10 g) | add mass, step 5 |

If the columns disagree, do the cross-check of step 6 first. If the speaker alone in free air is
not near 85 Hz, its suspension shifts the lower peak: then decide on the minimum. In doubt, stay
under 12 W with the filter running, 3.8 W without it.

5. Add weighed washers **2 g at a time** and stop as soon as the lower peak is back near 50 Hz,
   never 5 or 10 g in one go. If you decide on the minimum, stop instead when it is back near 71 Hz
   (midpoint at 5 Ω between 76 and 81 Hz): that target does not depend on the speaker's suspension.
   A suspension 20 % stiffer (lower peak near 52 Hz) needs only about 3 g, where a lighter radiator
   needs all its missing mass. Either way the filtered limit is back above 21 W. Weigh the washers
   and the nut together, and check the clearance to the speaker magnet.
6. Cross-check: the radiator held still by hand, without pushing it in, leaves a single peak
   near 129 Hz, and the bare speaker in free air a single peak near 85 Hz. If the first one is
   far off, the volume or a leak is to blame, not the radiator. Peaks clearly lower in ohms than
   expected point to a leak.
7. Put the high-pass filter and the limiter back, check the start log, then go back to the limits
   of the [recommendation](#recommendation). No loud playback without the filter.

![Impedance at the speaker terminals](img/impedance.png)

Still to be measured: the tuning; the radiator's rod (thread, usable length) and its mass as
delivered, not published; the net volume with the parts in place; the amp's real power
at 9 and 12.6 V. The response in the room is judged by ear or with a microphone when the
equalization is tuned.

A tweeter remains possible: the amp's two channels allow a 2-way with active filtering. To be
evaluated after listening to the full-range alone.

## USB to I2S bridge

The board sends audio over USB to an RP2040 that drives the amp in I2S (D-30); firmware and
bench protocol: [src/bridge/README.md](../../src/bridge/README.md). The same pins work on a
Raspberry Pi Pico (bench) and on the AYWHP RP2040-Zero (enclosure, a clone of the Waveshare
board whose schematic is cited below): the Zero brings out GPIO0-15 and GPIO26-29 on its edge,
and its WS2812 LED is on GPIO16.

This table is the bench wiring, with jumper wires. The board that replaces it is described in
[Bridge board](#bridge-board).

| Signal | RP2040 | Pico pin | RP2040-Zero pin | AMP Pro header pin |
|---|---|---|---|---|
| I2S data | GP1 | 2 | 2 | 40 (GPIO21, IIS_DOUT) |
| I2S bit clock | GP2 | 4 | 3 | 12 (GPIO18, IIS_BCLK) |
| I2S word clock | GP3 | 5 | 4 | 35 (GPIO19, IIS_LRCLK) |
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
R6), where the V3.2 board carries 22 Ω series resistors (R4, R6, R7 marked "220"). The
ground pins are 6, 9, 14, 20, 25, 30, 34 and 39 (same manual, section 3.2, p.4); pin 14 was
used on the bench (same
[bench log](bench-log.md#amp-pro-header-voltages-and-enable-current) entry).

### Bridge board

A board carries the RP2040-Zero, soldered under it, and plugs onto the 40-pin header of the AMP
Pro. Schematic,
values with their computation, parts and checks before ordering:
[hw/bridge-board/README.md](../../hw/bridge-board/README.md). Built by hand on a
prototyping board; its successor is a real PCB, ordered on 2027-01-02 and not received, which also takes the Amp4:
[below](#bridge-board-to-order). The I2S and I2C pins are those of the table above; the board also
wires the amp control pins:

| Signal | RP2040 | RP2040-Zero pin | AMP Pro header pin | Between the two | RP2040 in reset, in BOOTSEL or without USB |
|---|---|---|---|---|---|
| /ENABLE | GP8 | 9 | 8 | 2N3904, emitter to GND, collector on pin 8; GP8 high = amp enabled | amp disabled |
| /MUTE | GP9 | 10 | 10 | 1 kΩ in series, 10 kΩ to GND; GP9 high = mute released | muted |
| /ERROR | GP10, input with pull-down | 11 | 16 | 2.2 kΩ in series; high = amp supplied, no error | not read |
| booster | GP11 | 12 | 11 | 1 kΩ in series, 10 kΩ to GND; GP11 high = booster on | booster off |
| GND | GND | 22 | 6, 9, 14, 20, 25, 30, 34, 39 | direct | - |

- Firmware order, that of the `merus-amp` driver: I2S clocks, booster on, 200 ms, /ENABLE low (GP8
  high), 50 ms, then mute released.
- Supply order on the bench: the amp first, then USB; to stop, USB first. Into an unpowered amp each
  I2S line would push about 22 mA at its peaks, 33 mA on average for the three (computed), and
  no published limit covers it. The firmware therefore holds the clocks and the control lines low
  until the amp is seen supplied (/ERROR high, or an answer on I2C), and again once it is lost:
  [how and how fast](../../src/bridge/README.md#is-the-amp-supplied). The finished radio, whose
  single switch turns both supplies on at once ([power.md](power.md#battery-to-amp)), relies on it.
  **Not yet checked on the board**: until
  [the protocol](../../src/bridge/README.md#supplies-in-any-order) has passed, the bench order stays
  and the radio is not used closed.
  The I2C pull-ups still feed 1.2 mA each into an amp that is off:
  [state of the lines](../../hw/bridge-board/README.md#state-of-the-lines).
- Header pins 1, 2, 4 and 17 and the Zero 5V pin stay unconnected: this hand-built bridge is
  powered by USB only, the amp by its own supply. A bridge board that takes the 5 V of pins 2 and 4
  needs a diode there, and runs as soon as the amp is supplied.

The Amp4 is muted by header pin 7, GPIO4 of the Pi, low (HiFiBerry datasheet, "GPIO usage"): the
bridge drives it from GP12, set to 12 mA, together with /MUTE, through 150 Ω; driven high, the pin
is at about 2.8 V (computed), over the 2.31 V of a high level (70 % of DVDD, TAS5756M datasheet,
7.5). 150 Ω keeps the sum of the RP2040 pins under its 50 mA if the amp loses its supply while it
plays. On the amp side, 1 kΩ to GND keeps the pin low while nothing drives it. The Amp4 pulls this
line up by about 10 kΩ (measured 2027-01-01): 0.298 V with 1 kΩ, under the 0.33 V recommended for a
low (10 % of DVDD, 7.3), where 2.2 kΩ leaves 0.60 V. Read that day on the Amp4 alone, 12 V, no
speaker: pin 2 at 5 V, pin 1 at 0 V, pin 7 at 3.3 V with nothing on it. An Amp4 needs this wire in a
radio: without it, it is at full level until its registers are written. **The hand-built board above
does not bring it out: no Amp4 on it.** The AMP Pro leaves pin 7 free. Before 12 V, the Amp4 is
checked for continuity from "−" of its screw terminal to header pin 9
([first power-up](../../src/bridge/README.md#first-power-up-of-an-amp4)).

### Bridge board to order

The same bridge with a bare RP2040, ordered assembled at JLCPCB, for the AMP Pro **and** the Amp4:
[hw/pcb/bridge/README.md](../../hw/pcb/bridge/README.md). Ordered on 2027-01-02, not received. Same GPIO, same resistors
and same rule: the amp stays muted until the firmware runs. What differs from the board built by hand:

- **Pin 7** goes to GP12 through 150 Ω, with 1 kΩ to GND: low, it mutes the power stage of the
  Amp4 (HiFiBerry, "GPIO usage"). The Amp4 pulls it up to 3.3 V by about 10 kΩ, so left free it does not
  mute: 0.298 V with 1 kΩ, 0.60 V with 2.2 kΩ (measured 2027-01-01), for a recommended low of 0.33 V at most.
  150 Ω keeps the average sum of the RP2040 pins under its 50 mA if the amp loses its supply while it plays. The data
  sheet gives no averaging time: read literally, the peaks of about 71 mA exceed it, for 1.3 s at most, in this fault
  only. Accepted by judgement. The firmware sets GP12 to 12 mA
  ([levels](../../hw/pcb/bridge/README.md#r13-and-r14-the-level-of-pin-7)).
  The AMP Pro does not use this pin.
- **Pins 2 and 4**, the 5 V of the amp, are connected, in one direction only: the RP2040 takes its
  supply there through a diode, and nothing on the board feeds these pins. It is the load they are made
  for, a few tens of mA instead of a Raspberry Pi. The RP2040 then runs as soon as the amp is
  supplied, USB or not.
- The 5 V of the amp, of the Luckfox and of a computer each have their own diode: none feeds another.
- The 5 V of the amp is also on a 6-pin plug, for a radio without a battery. With a battery this plug
  **stays empty**.
- **Pins 1 and 17** stay open, and so does the solder jumper that could give them 3.3 V: on the Amp4 alone, pin 1
  reads 0 V while the amp pulls pin 7 up to 3.3 V, so it makes its own (measured 2027-01-01, pin 17
  not read; [detail](../../hw/pcb/bridge/README.md#solder-jumpers)).
- Two USB sockets on the same lines, **one at a time**: the Luckfox, or a computer.
- Every part, plug and button is on the face that looks up; only the 40-pin socket is under the board. With
  the drawer out of the radio and the amp in it, the USB-C and the BOOT and RUN buttons are within
  reach in the drawer without a battery. In the one with a battery, the amp comes out first.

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
  [bench log](bench-log.md#pll-lock), 2026-12-20). On the hand-built bridge board at
  12 V, the PLL is locked at 48 and at 44.1 kHz: `0x7C` reads `0x00` on every status line. After
  one change from 48 to 44.1 kHz, `check passed` came 0.2 s after the new rate, under the mute,
  with no `PLL settling` event
  ([bench log](bench-log.md#playback-from-lms-and-change-of-rate), 2026-12-24). The lock time at
  9.0 V: **to be measured** on the bridge's serial port (`PLL settling` then `check passed`
  event lines, [Diagnostics](../../src/bridge/README.md#diagnostics)); the i2c-scan watch phase
  gives a 5 ms resolution, not yet run on the bridge board. The MA12070P also keeps every
  error bit seen since its last clear in `0x6D`, cleared by setting then clearing bit 2 (`eh_clear`) of `0x2D`
  (datasheet V1.1, register map; same bit meanings as `0x7C`): the bridge shows it as
  `accumulated` and clears it on `c`. The same toggle also clears the error register that
  holds a DC protection shutdown and restarts the power stage (datasheet V1.1 p.17, DC
  protection; p.26; register `0x2D` p.77), so the bridge refuses `c` while `0x7C` is non-zero.
  On the bridge board `c` cleared the `0x4D` left by the power-up
  ([bench log](bench-log.md#error-registers-idle-and-playing), 2026-12-24) and the `0x04` left by
  the change of rate, which did not come back. The refusal, and the restart after a DC protection
  shutdown, are not yet checked on the board.
- On the board built by hand, **and with jumper wires**, do not connect the 5 V: the amp drives header pins 2 and 4 to
  power a Pi, and the 5V pin of the RP2040-Zero (VBUS of a Pico) is tied to the USB. These bridges take their power from USB only; the amp
  has its own 9 to 12.6 V supply. The AMP Pro minimum is 9 V in its readme and 12 V in its
  manual: **to be measured** at 9.0 V.
- Bench wiring: one GND wire, short, next to the I2S wires; the bridge board uses the eight
  ground pins. The USB ground, this link and, in the enclosure,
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
  breadboard wires, not proven. On the hand-soldered bridge board the firmware counted 0 failed
  transfers and 0 bus recoveries, so no failed first try either, over 1941 s of status lines,
  528 s of them playing (about 160 s at 48 kHz, 366 s at 44.1 kHz;
  [bench log](bench-log.md#playback-from-lms-and-change-of-rate), 2026-12-24). The i2c-scan
  watch run on that board (pass: 0 failures at 48 and 44.1 kHz) and the SDA and SCL rise time
  (under 1 µs, MA12070P datasheet V1.1, Table 8-13 p.25) are **to be measured**.
  On another board revision, measure SDA and SCL first, as in step 0 of the bench protocol: about 3.3 V needs no pull-ups; above 3.6 V
  needs a level shifter, the RP2040 pins not being 5 V tolerant (input high at most IOVDD +
  0.3 V, table 646).
- /ENABLE (pin 8) and booster (pin 11) must both be set, or the MA12070P stays off and does
  not answer on I2C at `0x20`. With the AMP-PRO V3.2 powered alone, pin 8 reads 4.2 V
  (/ENABLE pulled high: disabled), pin 10 0.2 V (/MUTE pulled low), pin 11 0 V and pin 16
  3 V (/ERROR, open drain, pulled up). Pin 11 at 3.3 V with pin 8 to GND took the amp supply
  from 0.000 A to 0.020 A and the amp answered (bench log:
  [enable current](bench-log.md#amp-pro-header-voltages-and-enable-current), 2026-12-19;
  [first contact](bench-log.md#i2c-pull-ups-and-read-errors), 2026-12-20). Bench wiring: a
  jumper from pin 8 to GND (pin 14) and a wire from pin 11 to the bridge 3V3; the bridge board
  drives both pins. On the bench
  pin 8 was grounded after power-up; the `merus-amp` driver sets the booster, waits 200 ms
  "until stable PVDD", then pulls /ENABLE low (`ma120x0p.c`, probe). Starting with pin 8 already
  grounded at power-up: **to be measured**. With the bridge board, GP9 high on pin 10 through
  about 1 kΩ, sound comes out of the speaker
  ([bench log](bench-log.md#error-registers-idle-and-playing), 2026-12-24); the level on pin 10
  was not read. On the jumper wiring pin 10 is left unwired, pulled low by the amp; whether the
  amp plays sound that way: **to be measured**. With 3.3 V on pin 10, measured on the header, the
  AMP-PRO V3.2 gave no sound on the jumper wiring
  ([bench log](bench-log.md#no-sound-from-the-amp-pro-v32), 2026-12-21). Whether header pin 10
  reaches pin 34 (/MUTE) of the MA12070P on the V3.2: **to be measured** (continuity,
  unpowered).
- Pin 8 must not be wired to GP8: its pull-up goes to a rail above 3.6 V (4.2 V read),
  beyond the RP2040 IO absolute maximum (IOVDD + 0.5 V, 3.8 V, RP2040 datasheet table 643).
  Neither an open drain nor a series resistor is enough: released, in reset, in BOOTSEL or
  with the bridge unpowered (the amp is powered first), the pin would still see the 4.2 V,
  and the RP2040 datasheet gives no injection current limit to size a resistor against.
  On the bridge board a 2N3904 pulls pin 8 to GND: GP8 drives its base through 2.2 kΩ, and
  4.7 kΩ from base to GND keep the amp disabled while the bridge is in reset or unpowered. GP8
  high therefore enables the amp. The value of the amp's pull-up and its rail are not
  published: the transistor holds pin 8 low with any pull-up down to 645 Ω at 4.2 V.
  **To be measured**: the current from pin 8 to GND through an ammeter, amp powered; above 6 mA
  the base resistor goes to 1 kΩ. On the bench wiring GP8 to GP11 stay unwired and the
  firmware mutes through the amp's I2C register.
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
- MA12070P (I2C pull-ups p.23, clock p.5, gain p.38):
  https://www.infineon.com/assets/row/public/documents/24/49/infineon-ma12070p-datasheet-en.pdf
- TAS5756M (SLAS988B, gain p.11 and p.51-52):
  https://www.ti.com/lit/ds/symlink/tas5756m.pdf
- RP2040 (digital IO characteristics, table 646):
  https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf
- Infineon: https://www.infineon.com/evaluation-board/KIT-40W-AMP-HAT-ZW (user manual
  and application note)
- Louder HAT: https://www.tindie.com/products/sonocotta/louder-raspberry-pi-hat
- RS100-4: https://www.daytonaudio.com/images/resources/295-378-dayton-audio-rs100-4-spec-sheet-revised.pdf
- DMA105-PR: https://www.daytonaudio.com/images/resources/295-597--dayton-audio-dma105-pr-specification-sheet.pdf
- Copies read on 22 Dec 2026, the Dayton site refusing automated downloads:
  RS100-4 https://docs.soundimports.eu/pdf_dayton%20audio_RS100-4_1.pdf,
  its measurement file (DATS and frequency response, 31 Oct 2014)
  https://docs.soundimports.eu/RS100-4%20Measurement%20File.zip,
  DMA105-PR https://docs.soundimports.eu/DMA105-PR-Datasheet.pdf
