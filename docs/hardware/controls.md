# Controls and sensor

Three physical controls on the top, all above the electronics compartment: snooze bar,
standby button, volume knob. Position and holes: "top" sheet of the
[concept page](../concept/index.html) and constants `ENC`, `SNOOZE`, `STANDBY` of
[plan.py](../../hw/enclosure-a/plan.py) (coordinate system in [enclosure-a.md](enclosure-a.md)).

## Volume: Bourns PEC11R encoder

| Item | Value | Source |
|---|---|---|
| Part bought | Audiophonics 12121, €3 (13 Dec 2026) | Audiophonics |
| Exact Bourns reference | **to be checked** (Audiophonics does not give it) | |
| Detents | 24 detents, 12 pulses per turn, built-in push switch (click = pause) | Audiophonics |
| DigiKey equivalent | PEC11R-4215F-S0024 (24 detents, 24 pulses), €2.71 | DigiKey |
| Shaft | Ø6 flatted, 15 mm | Bourns datasheet |
| Bushing | M7 × 0.75, 5 mm long | Bourns datasheet |
| Body | 12.5 × 13.4 × 6.5 mm, 3.7 pins underneath | Bourns datasheet |
| Footprint under the top | 10.2 mm pins included | plan.py |
| Position | X 175, Y 92 | plan.py |

Mounting: the bushing sticks out only 5 mm. The top is thinned to 2 mm around the Ø7.5 hole,
with a 1 mm pocket in the shape of the encoder body: it leaves room for the washer and the nut,
and stops the encoder from turning. The shaft then sticks out 13 mm.

The DigiKey equivalent gives 24 pulses per turn instead of 12: the software must know which
part is fitted.

## Volume knob

| Reference | Description | Price (Audiophonics, 13 Dec 2026) |
|---|---|---|
| **18638 (chosen)** | black aluminium Ø35 × 16.3, Ø6 flatted shaft, set screw | €5.90 |
| 14332 | Ø25, smaller alternative | €4.20 |
| K006B 8009 | alternative | €8.50 |
| OKW A1432260 | alternative at TME, **ref to be checked** | not read |

Bore depth of the 18638 **to be measured**: it sets the knob height above the top (1 mm of
clearance planned, top of knob at Z 137.3 in plan.py).

## Snooze bar

| Item | Value | Source |
|---|---|---|
| Switches | 2 × Omron D2F-01F, 12.8 × 5.8 × 6.5 mm | Omron datasheet |
| Force | 0.74 N each | Omron datasheet |
| Overtravel | only 0.25 mm | Omron datasheet |
| Contacts | gold; minimum load 1 mA at 5 VDC, nothing published below 5 V: at 1.8 V **to be checked** | Omron D2F datasheet |
| Price | €1.53 (TME), €1.84 (DigiKey) | read in Dec 2026 |
| Bar | X 118 to 176, Y 28 to 46, 6 mm high | plan.py |
| Switch circuit | at Z 107, plunger at most 7.5 mm above | plan.py |
| Bar travel | 2.6 mm at the front edge, 1.26 mm at the plungers | model (`hw/cad/`), calculated |
| Left before the stop once a switch has worked | 0.26 to 0.86 mm of bar travel at the plunger | model, calculated from the Omron tolerances |
| Overtravel left with the latest switch | 0.14 mm | model, calculated |
| Finger force at the front edge | about 1.7 N | calculated, PETG at 2000 MPa (estimated) |
| Pivot | 2 steel pins Ø2 × 14 mm, tight in the bar, free in the bracket | model |

Nothing in the "model" rows has been measured: printed test pieces of the tab and of the
leaf spring come first, see
[enclosure-a.md](enclosure-a.md#printing-and-dry-fit).

Mechanical principle:

- The bar pivots on its rear edge: it does not jam when tapped at one end.
- It presses the two micro switches through two printed tabs, 0.8 mm thick and held at both
  ends. The D2F only allow 0.25 mm of overtravel: the tab bends to take the rest, up to 0.61 mm
  with the earliest switch (0.70 mm allowed), until the bar meets its stop.
- A leaf spring cut in the top, 1 × 5 × 19 mm (model), presses on a foot of the bar and lifts it
  back; a heel stops it upwards.
- The bracket that carries the pins and the switch circuit are screwed under the top.
- The two switches are wired in parallel on a single input: the board has no second free
  input for them (see "Pins"). A dead switch is not detected; the bar still works from the
  other one.

## Standby

| Item | Value | Source |
|---|---|---|
| Button | Omron B3F-4055, 12 × 12 mm | Omron B3F datasheet |
| Contacts | rated 1 to 50 mA at 3 to 24 VDC; minimum load 10 µA at 1 VDC (reference value) | Omron B3F datasheet |
| Cap | Omron B32-1610, Ø9.5 | Omron B32 datasheet |
| Hole | Ø9.7; cap 3 mm above the top | plan.py |
| Position | X 192, Y 37 | plan.py |
| Price | €0.48 and €0.46 | DigiKey, Dec 2026 |

## Pins

With the RGB screen fitted (it takes I2S0, GPIO2_A0 to A7, and the LCD pins; see
[cpu-display.md](cpu-display.md#audio-output)) and the debug
console on UART2, the Luckfox Pico Ultra W leaves six usable lines: GPIO1_A0/A1, GPIO1_B0/B1
and the two SARADC inputs. Three buttons and an encoder need five, plus an I2C bus for the
gauge and the light sensor, so the three buttons share the two ADC inputs.

| Signal | Board pin | SoC pin | Linux | Dir. | Level | Pull | Route | Source |
|---|---|---|---|---|---|---|---|---|
| Gauge, light sensor SCL | header 1 pin 3 | GPIO1_A0 (I2C2_SCL_M0) | `i2c-2` | out | 3.3 V | UPS pull-ups, 3.3 V only with JPAD3 on 3V3 ([power.md](power.md#gauge)) | kernel | P, S, D |
| Gauge, light sensor SDA | header 1 pin 5 | GPIO1_A1 (I2C2_SDA_M0) | `i2c-2` | in/out | 3.3 V | same | kernel | P, S, D |
| Encoder A | header 1 pin 7 | GPIO1_B0 (gpio 40) | chip `gpio1` line 8 | in | 3.3 V | 3.3 kΩ to 3.3 V, internal one off | app | P, S, D |
| Encoder B | header 1 pin 11 | GPIO1_B1 (gpio 41) | chip `gpio1` line 9 | in | 3.3 V | 3.3 kΩ to 3.3 V, internal one off | app | P, S, D |
| Encoder click | header 2 pin 6 | SARADC_IN0 | evdev `knob-keys`, `KEY_PLAYPAUSE` | in | 1.8 V | the board's RECOVERY pull-up, value **to be measured** | kernel | P, S |
| Snooze bar, standby | header 2 pin 8 | SARADC_IN1 | evdev `panel-keys`, `KEY_SLEEP`, `KEY_POWER` | in | 1.8 V | 820 Ω to 1V8 (header 2 pin 2) | kernel | P, S |
| Encoder common, switch commons | header 1 pin 9, header 2 pin 4 | GND | | | | | | P |
| Encoder pull-ups | header 1 pin 1 | 3V3 | | | | | | P |

Sources: P, the Luckfox pinout page (board pin); S, the Luckfox schematic (SoC function,
on-board parts); D, the SDK's `rv1106.dtsi` (`gpio1` at `ff530000`, `i2c2` at `ff450000`).
The evdev names and the pull-up values are this design's
(`rv1106g-melosik-pico-ultra-w.dts`).

The other lines were checked free of the Wi-Fi module: on the schematic it uses SDMMC
(GPIO3_A*) and WL_EN (GPIO1_A2), none of the lines above.

The SARADC inputs take at most 1.8 V: nothing on them may be pulled to 3.3 V. Device tree:
`src/system/board/pico-ultra-w/rv1106g-melosik-pico-ultra-w.dts`; board config:
`src/system/melosik/enclosure-a.toml`; `bin/test <wt> image` checks that the two agree.

### Encoder: GPIO lines read by the app

- The SDK kernel does not build `rotary-encoder`, and that driver has no debounce.
- The app reads both lines through the GPIO character device: the kernel stamps and queues
  every edge, so a busy UI thread delays steps but does not lose them. Debounce and
  quadrature decoding are in `melosik-hal`, tested on the host.
- The PEC11R gives 12 pulses over 24 detents: `steps_per_notch = 2`, **to be checked** on the
  part fitted (the DigiKey equivalent needs 4).
- If the encoder rests with A or B closed at a detent, each 3.3 kΩ pull-up draws 1 mA
  (6.6 mW for both): negligible, but the detent state is **to be checked** on the part.
- Fallback if the edge interrupts misbehave: none on this board, both lines are the only free
  GPIOs; the encoder would move to the RP2040 bridge.

### Buttons: `adc-keys` on the SARADC

- The kernel `adc-keys` driver polls the input every 40 ms and sends the key whose threshold
  is closest to the reading, without debounce: a bounce shorter than the poll period is not
  seen, a longer one can repeat a press. Bounce to be checked on the board with `evtest`.
- SARADC_IN1 ladder, 820 Ω to 1V8: at rest 1.8 V; standby shorts the input to ground (0 V,
  threshold 0, `KEY_POWER`); snooze pulls it down through 820 Ω (0.9 V, threshold 0.9 V,
  `KEY_SLEEP`). If both are pressed, standby wins.
  - A sample taken while the level moves from rest to 0.9 V can only read as snooze: a snooze
    press never sends `KEY_POWER`. A standby press may send a stray `KEY_SLEEP` on its way down.
    `bin/test <wt> image` checks that `KEY_POWER` has the threshold farthest from rest.
  - With 5 % resistors snooze reads 0.855 to 0.945 V, far from both other levels. The ladder
    is ratiometric only if 1V8 is the SARADC reference: **to be checked**.
  - Contact currents: 2.2 mA through the B3F (standby, inside its rating, though at 1.8 V
    below its 3 V rated range), 1.1 mA through the D2F (snooze, above the 1 mA it needs at
    5 V; nothing is published at 1.8 V, **to be checked**). Readings to be measured.
- SARADC_IN0 is also the board's RECOVERY key ("SARADC_IN0 must always be pulled-up" on the
  schematic). The stock U-Boot reads it at every boot, RAUC and watchdog reboots included:
  a held or stuck click would stop the board in the Rockchip download mode with no one
  there. The board's U-Boot patch `0001-ignore-download-key.patch` makes
  `rockchip_dnl_key_pressed()` (`arch/arm/mach-rockchip/boot_rkimg.c`) return false; the SDK's
  `rv1106-evb.dts` binds that key to `<&saradc 0>`. Recovery still goes through the BOOT
  button (maskrom) or `reboot loader`, which sets the boot mode register. The on-board
  pull-up sets the click current, **to be measured**.
- R10 sits on SARADC_IN1 on the Luckfox schematic, next to a "CDS+" mark (a light-dependent
  resistor footprint): whether it is fitted is **to be checked** before wiring the ladder, and
  a fitted part removed. A light-dependent resistor to ground drops to a few hundred ohms in
  bright light: a snooze press then reads below the midpoint and sends `KEY_POWER`, and below
  about 400 Ω IN1 stays on `KEY_POWER` at rest. `check_ladder` cannot see it.

## Light sensor

Used to switch to a night clock on a black background. It sits under the top, window at X, Y =
136, 90, behind the snooze bar, left of the knob
([D-41](../DECISIONS.md#d-41--light-sensor-under-the-top-behind-the-snooze-bar-2026-12-22-decided)).
The 3D model cuts no window and has no fixing for it: the top is printed without waiting, and the
Ø6 mm window is drilled by hand once the place of the chip on the module is measured and the lux test
passed. The test can still refuse the place. It is described in
[enclosure-a.md](enclosure-a.md#places-for-the-light-sensor), with the two fallback places and the
reason why the front panel has none.

There the sensor sees the ceiling, not the screen. The threshold must still be readable: the lux
measured in the dark, with the screen off, on the night clock and on a bright screen, must all stay
below those of a lit room. A hand on the snooze bar or on the knob shades it for a moment, so a short
dark reading must not switch the clock.

Module: BH1750 on a GY-302 (purchase accepted on 2026-12-19, not ordered yet, [bom.md](bom.md)), on I2C2 at
0x23 (ADDR low), kernel `bh1750` IIO driver. 3 to 5 V supply, 18.5 × 13.5 × 2.3 mm (BerryBase,
read 2026-12-19); the ADDR level and the pull-ups fitted on the module are **to be checked**.
The SARADC is also an IIO device, so `iio:deviceN` follows probe order: a udev rule links the
sensor's sysfs directory to `/run/sensors/light`, read by the board config.

## I2C bus

I2C2 (`i2c@ff450000`, header 1 pins 3 and 5) carries the UPS gauge (INA219 at 0x41,
[power.md](power.md)) and the light sensor (0x23), at 100 kHz. The amp's I2C is on the RP2040
side (D-30).

## Sources

- Bourns PEC11R: https://www.bourns.com/docs/Product-Datasheets/PEC11R.pdf
- Audiophonics encoder: https://www.audiophonics.fr/fr/encodeurs-rotatifs/bourns-pec11r-encodeur-numerique-rotatif-24-positions-bouton-poussoir-axe-meplat-p-12121.html
- Knob 18638: https://www.audiophonics.fr/fr/boutons-volume-6mm/bouton-aluminium-axe-meplat-40mm-o6mm-noir-p-18638.html
- Omron D2F: https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf
- Omron D2F and B3F contact ratings above: datasheets read 2026-12-19.
- Omron B3F: https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf
- Omron B32: https://omronfs.omron.com/en_US/ecb/products/pdf/en-b32.pdf
- DigiKey: https://www.digikey.fr/fr/products/detail/aratas-formerly-omron-components/D2F-01F/83266,
  https://www.digikey.fr/fr/products/detail/aratas-formerly-omron-components/B3F-4055/31799,
  https://www.digikey.fr/fr/products/detail/omron-electronics-inc-emc-div/B32-1610/735482,
  https://www.digikey.fr/fr/products/detail/bourns-inc/PEC11R-4215F-S0024/4499665
- TME: https://www.tme.eu/fr/details/d2f-01f/
- Luckfox Pico Ultra pinout (read 2026-12-19): https://wiki.luckfox.com/Luckfox-Pico-Ultra/GPIO
- Luckfox Pico Ultra W schematic (PDF dated 2024-07-12):
  https://raw.githubusercontent.com/LuckfoxTECH/Luckfox-Pico-docs/main/Hardware/Schematic/Luckfox-Pico-Ultra-W.pdf
- Luckfox SDK (U-Boot and kernel sources): `sysdrv/source/uboot/u-boot/arch/arm/mach-rockchip/boot_rkimg.c`
  (`rockchip_dnl_key_pressed`, `setup_download_mode`), `.../u-boot/arch/arm/dts/rv1106-evb.dts`
  (adc-keys on `<&saradc 0>`), kernel `arch/arm/boot/dts/rv1106.dtsi`; revision pinned in
  [system.md](../software/system.md).
- BH1750 GY-302 module (read 2026-12-19): https://www.berrybase.de/en/bh1750-digital-light-sensor
