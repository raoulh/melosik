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
| Contacts | gold, minimum current about 1 mA | Omron datasheet |
| Price | €1.53 (TME), €1.84 (DigiKey) | read in Dec 2026 |
| Bar | X 118 to 176, Y 28 to 46, 6 mm high | plan.py |
| Switch circuit | at Z 107, plunger at most 7.5 mm above | plan.py |

Mechanical principle:

- The bar pivots on its rear edge: it does not jam when tapped at one end.
- It presses the two micro switches through flexible printed tabs, and stops against the top:
  the D2F only allow 0.25 mm of overtravel.
- A printed leaf spring lifts it back.
- The two switches are wired in parallel on a single input: the board has no second free
  input for them (see "Pins"). A dead switch is not detected; the bar still works from the
  other one.

## Standby

| Item | Value | Source |
|---|---|---|
| Button | Omron B3F-4055, 12 × 12 mm | Omron B3F datasheet |
| Cap | Omron B32-1610, Ø9.5 | Omron B32 datasheet |
| Hole | Ø9.7; cap 3 mm above the top | plan.py |
| Position | X 192, Y 37 | plan.py |
| Price | €0.48 and €0.46 | DigiKey, Dec 2026 |

## Pins

With the RGB screen fitted (it takes I2S0, GPIO2_A0 to A7, and the LCD pins) and the debug
console on UART2, the Luckfox Pico Ultra W leaves six usable lines: GPIO1_A0/A1, GPIO1_B0/B1
and the two SARADC inputs. Three buttons and an encoder need five, plus an I2C bus for the
gauge and the light sensor, so the three buttons share the two ADC inputs.

| Signal | Board pin | SoC pin | Linux | Dir. | Level | Pull | Route |
|---|---|---|---|---|---|---|---|
| Gauge, light sensor SCL | header 1 pin 3 | GPIO1_A0 (I2C2_SCL_M0) | `i2c-2` | out | 3.3 V | module pull-ups, **to be checked** | kernel |
| Gauge, light sensor SDA | header 1 pin 5 | GPIO1_A1 (I2C2_SDA_M0) | `i2c-2` | in/out | 3.3 V | module pull-ups, **to be checked** | kernel |
| Encoder A | header 1 pin 7 | GPIO1_B0 (gpio 40) | chip `gpio1` line 8 | in | 3.3 V | 3.3 kΩ to 3.3 V, internal one off | app |
| Encoder B | header 1 pin 11 | GPIO1_B1 (gpio 41) | chip `gpio1` line 9 | in | 3.3 V | 3.3 kΩ to 3.3 V, internal one off | app |
| Encoder click | header 2 pin 6 | SARADC_IN0 | evdev `knob-keys`, `KEY_PLAYPAUSE` | in | 1.8 V | the board's RECOVERY pull-up, value **to be measured** | kernel |
| Snooze bar, standby | header 2 pin 8 | SARADC_IN1 | evdev `panel-keys`, `KEY_SLEEP`, `KEY_POWER` | in | 1.8 V | 1.8 kΩ to 1V8 (header 2 pin 2) | kernel |
| Encoder common, switch commons | header 1 pin 9, header 2 pin 4 | GND | | | | | |
| Encoder pull-ups | header 1 pin 1 | 3V3 | | | | | |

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
- Fallback if the edge interrupts misbehave: none on this board, both lines are the only free
  GPIOs; the encoder would move to the RP2040 bridge.

### Buttons: `adc-keys` on the SARADC

- The kernel `adc-keys` driver polls the input every 20 ms and sends the key whose threshold
  is closest to the reading: a bounce shorter than the poll period is not seen, a longer one
  can repeat a press. Bounce to be checked on the board with `evtest`.
- SARADC_IN1 ladder: at rest 1.8 V; snooze shorts the input to ground (0 V, threshold 0);
  standby pulls it down through 1.8 kΩ (0.9 V, threshold 0.9 V). The 1.8 kΩ pull-up gives the
  D2F gold contacts their 1 mA at 1.8 V. If both are pressed, snooze wins. Readings to be
  measured.
- SARADC_IN0 is also the board's RECOVERY key: holding the knob down while power comes up
  stops the boot in the Rockchip loader. The click is the control least likely to be held
  at power-up, hence this input. Its on-board pull-up sets the switch current, **to be
  measured** (Luckfox schematic).
- R10 sits on SARADC_IN1 on the Luckfox schematic, next to a "CDS+" mark (a light-dependent
  resistor footprint): whether it is fitted is **to be checked**; a fitted part would shift the
  ladder.

## Light sensor

Used to switch to a night clock on a black background. Placed above the screen, in the front
panel (X 200, Z 110 in plan.py), with a window in the front panel.

Proposed: BH1750 on a GY-302 module (purchase to be decided, [bom.md](bom.md)), on I2C2 at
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
- BH1750 GY-302 module (read 2026-12-19): https://www.berrybase.de/en/bh1750-digital-light-sensor
