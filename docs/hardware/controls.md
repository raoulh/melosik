# Controls and sensor

Three physical controls on the top, all above the electronics compartment: snooze pad,
standby button, volume knob. Position and holes: "top" sheet of the
[concept page](../concept/index.html), constant `ENC` of
[dims.py](../../hw/enclosure-a/dims.py), and `KNOB`, `TOUCH`, `STANDBY`, `LIGHT` of
[params.py](../../hw/cad/params.py) (coordinate system in [enclosure-a.md](enclosure-a.md)).

## Volume: Bourns PEC11R encoder

| Item | Value | Source |
|---|---|---|
| Part bought | Audiophonics 12121, €3 (13 Dec 2026) | Audiophonics |
| Reference to order | **PEC11R-4215F-S0012**: rear pins, 24 detents, 15 mm flatted shaft, push switch, 12 pulses | Bourns datasheet, "How To Order" |
| Exact reference of the part bought | **to be checked** (Audiophonics does not give it) | |
| Detents | 24 detents, built-in push switch (click = pause); the vendor page says 12 pulses per turn | Audiophonics |
| Pulses of the part bought | behaves as **24 pulses** per turn: two steps a detent | [measured](#measured-on-the-part-bought) |
| Also usable | PEC11R-4215F-S0024 (24 detents, **24 pulses**): two steps a detent, set by `steps_per_notch = 2`; the S0012 would take 1 | DigiKey |
| Shaft | Ø6 flatted, 15 mm | Bourns datasheet |
| Bushing | M7 × 0.75, 5 mm long | Bourns datasheet |
| Body | 12.5 × 13.4 × 6.5 mm, 3.7 pins underneath | Bourns datasheet |
| Footprint under the top | 10.2 mm pins included | Bourns datasheet, 6.5 + 3.7 mm |
| Position | X 148, Y 102 | params.py |

Mounting: the bushing sticks out only 5 mm. The knob sits in a dish 6 mm deep, 2 mm wider than
the knob all around. The floor of the dish is thinned to 2 mm around the Ø7.5 hole and takes the
washer and the nut. A frame 1 mm high under it holds the encoder body on three sides and stops it
from turning; the fourth side would touch the drawer plate. The shaft sticks out 13 mm from the
floor.

Bourns does not recommend soldering it by hand: solder its wires fast, one lug at a time.

### Measured on the part bought

Measured on 2026-12-28 on a PC, the RP2040 alone on USB:

- a slow turn: 48 steps of `REL_DIAL`, in pairs 8 to 24 ms apart, then a pause;
- a fast turn: 48 steps to the left, 47 to the right;
- clockwise gives -1 with the present wiring;
- push switch: 22 presses, no bounce.

## Volume knob

| Reference | Description | Price (Audiophonics, 13 Dec 2026) |
|---|---|---|
| **18638 (chosen)** | black aluminium Ø35 × 16.3, Ø6 flatted shaft, set screw | €5.90 |
| 14332 | Ø25, smaller alternative | €4.20 |
| K006B 8009 | alternative | €8.50 |
| OKW A1432260 | alternative at TME, **ref to be checked** | not read |

Bore depth of the 18638 **to be measured**: it sets the knob height above the floor of its dish
(1 mm of clearance planned, top of knob at Z 144.4 in the model).

## Snooze pad

| Item | Value | Source |
|---|---|---|
| Switches | 2 × Omron D2F-01F, 12.8 × 5.8 × 6.5 mm | Omron datasheet |
| Force | 0.74 N each | Omron datasheet |
| Overtravel | only 0.25 mm | Omron datasheet |
| Contacts | gold; minimum load 1 mA at 5 VDC, nothing published below 5 V: at 3.3 V and 41 to 66 µA **to be checked**, see [Pins](#pins) | Omron D2F datasheet |
| Price | €1.53 (TME), €1.84 (DigiKey) | read in Dec 2026 |
| Pad | 46 × 24 mm, centre X 148, Y 52, hollow 1.0 mm deep, 0.5 mm of play in its opening | `TOUCH` |
| Plungers | 12 mm left and right of the centre of the pad | `TOUCH` |
| Travel of the pad | 1.50 mm to the stop, 6.4 mm above the switch circuit | model |
| Switch point | 7.0 ± 0.3 mm above the circuit, then 0.25 mm of overtravel | Omron datasheet |
| Finger force at the stop | about 4.2 N | calculated, stiffness of the plastic estimated |

Nothing in the "model" rows has been measured: the printed leaves come first, as a test piece,
see [enclosure-a.md](enclosure-a.md#printing-and-dry-fit).

Mechanical principle:

- The pad comes up from below through an opening in the top. It is held by four printed leaves,
  0.8 × 4 mm, anchored at its four screws and preloaded by 0.3 mm so that it does not rattle.
- It presses the two micro switches through two printed tabs, 0.8 mm thick. The D2F only allow
  0.25 mm of overtravel: the tab bends to take the rest, until the pad lands on its stop.
- The stop (`a-snooze-stop`) is between the pad and the circuit: a hard push goes into the top,
  not into the switches.
- Four M3 × 16 screws hold pad, stop and circuit together, from below.
- The two switches are wired in parallel on a single line of the header (see [Pins](#pins)). A
  dead switch is not detected; the pad still works from the other one.

## Standby

| Item | Value | Source |
|---|---|---|
| Button | Omron B3F-4055, 12 × 12 mm | Omron B3F datasheet |
| Contacts | rated 1 to 50 mA at 3 to 24 VDC; minimum load 10 µA at 1 VDC (reference value) | Omron B3F datasheet |
| Switch height | 7.3 ±0.2 mm above the board; case 4.3, plunger 3.8 across; click after 0.2 to 0.5 mm; total travel not published, 1.0 mm taken, to be measured | Omron B3F datasheet |
| Cap | printed, Ø11, flush with the lowest edge of its hole; a flange keeps it in the body | `hw/cad/params.py` |
| Hole | Ø12, 0.5 mm around the cap | `hw/cad/params.py` |
| Position | X 179, Y 102 | params.py |
| Circuit | strip board 34 × 24 mm, held by 2 M3 × 6 screws from below | params.py |
| Price | €0.48 | DigiKey, Dec 2026 |

## Pins

The buttons and the encoder go to the RP2040 of the USB to I2S bridge, not to the Luckfox
([D-56](../DECISIONS.md)). They plug onto header J2 of the
[bridge board](../../hw/bridge-board/README.md#j2-buttons-and-encoder), a 1×6 at 2.54 mm. The bridge
is then also a USB keyboard for the Luckfox, and for a PC: there, standby and snooze can switch it
off ([Buttons and encoder](../../src/bridge/README.md#buttons-and-encoder)).

| J2 pin | Signal | RP2040 | Key sent, evdev |
|---|---|---|---|
| 6, USB cable side | GND: encoder common, encoder click return, standby, snooze | GND | |
| 5 | Standby | GP28 | `KEY_POWER` |
| 4 | Snooze pad | GP27 | `KEY_SLEEP` |
| 3 | Encoder click | GP26 | `KEY_PLAYPAUSE` |
| 2 | Encoder B | GP15 | `REL_DIAL` |
| 1, drawer wall side | Encoder A | GP14 | `REL_DIAL` |

- **No resistor anywhere**: each contact closes to GND, on the internal pull-up of the RP2040, 50 to
  80 kΩ (RP2040 datasheet, Table 646).
- **No 3V3 nor 5V on the header**: plugged the wrong way round, the controls do not work and nothing is
  damaged. Mark GND on the plug and on the board.
- One GND wire comes up to the encoder: to the middle lug of its three (common) and to one lug of the
  click. Two bridges of 10 cm go on to standby and to snooze.
- Clockwise, A changes before B (Bourns datasheet). An encoder that turns the volume the wrong way is set by
  `reversed` in [`[inputs.knob]`](../software/config.md#inputscontrol-absent-control-missing): no wire is swapped.
- Without the bridge there is no button; the touchscreen still does everything.
- GP29 of the RP2040 stays free, and so do the Luckfox lines not in the table below.

Debounce, detents and what happens when the host sleeps are in the
[bridge firmware](../../src/bridge/README.md#front-panel). To check on the parts fitted:

- **Current in the contacts: 41 to 66 µA**, 3.3 V over 80 to 50 kΩ. The B3F of standby needs 10 µA. The
  D2F-01F of the snooze pad is given for 1 mA at 5 VDC, with nothing published below: its gold contacts
  are used under that figure, **to be checked** over many presses. If presses get lost, a resistor from
  the snooze line to 3V3, on the bridge board, raises the current; 3.3 kΩ gives 1 mA.
- **Steps per detent.** The bridge sends one step each time A and B become equal again, both open then both
  closed in turn (Bourns datasheet, "Quadrature Output Table"): once a detent with 12 pulses, twice with 24
  like the part bought. The app counts `steps_per_notch` steps into one notch. A step lost in a fast turn
  shifts the step of the pair that gives the notch, until the next change of direction.

### I2C lines of the Luckfox

| Signal | Board pin | SoC pin | Linux | Dir. | Level | Pull | Route | Source |
|---|---|---|---|---|---|---|---|---|
| Gauge, light sensor SCL | header 1 pin 3 | GPIO1_A0 (I2C2_SCL_M0) | `i2c-2` | out | 3.3 V | UPS pull-ups, 3.3 V only with JPAD3 on 3V3 ([power.md](power.md#gauge)) | kernel | P, S, D |
| Gauge, light sensor SDA | header 1 pin 5 | GPIO1_A1 (I2C2_SDA_M0) | `i2c-2` | in/out | 3.3 V | same | kernel | P, S, D |

Sources: P, the Luckfox pinout page (board pin); S, the Luckfox schematic (SoC function,
on-board parts); D, the SDK's `rv1106.dtsi` (`i2c2` at `ff450000`). On the schematic the Wi-Fi module
uses SDMMC (GPIO3_A*) and WL_EN (GPIO1_A2), not these lines.

Device tree: `src/system/board/pico-ultra-w/rv1106g-melosik-pico-ultra-w.dts`; board config:
`src/system/melosik/enclosure-a.toml`; `bin/test <wt> image` checks that the two agree, and that every
input reads the HID device of the bridge with a code its firmware declares.

## Light sensor

Used to switch to a night clock on a black background. It sits under the top, left of the knob,
behind the snooze pad
([D-41](../DECISIONS.md#d-41--light-sensor-under-the-top-behind-the-snooze-bar-2026-12-22-decided)),
under a Ø3.5 hole printed in the body at X, Y = 117, 102. The board slides from the rear into two
grooves, chip up and pins to the front: the chip is then 0.2 mm from the axis of the hole and 3.25 mm under
the surface. The lux test can still refuse the place. The place, the way round and the slot are described in
[enclosure-a.md](enclosure-a.md#places-for-the-light-sensor), the lead and its plug in
[Wires of the light sensor](enclosure-a.md#wires-of-the-light-sensor).

There the sensor sees the ceiling, not the screen. The threshold must still be readable: the lux
measured in the dark, with the screen off, on the night clock and on a bright screen, must all stay
below those of a lit room. A hand on the snooze pad or on the knob shades it for a moment, so a short
dark reading must not switch the clock.

Module: BH1750 on a GY-302, in hand ([bom.md](bom.md)), on I2C2 at 0x23 (ADDR left free, low on the module:
**to be checked** with an ohmmeter), kernel `bh1750` IIO driver.

| Board in hand | Value | Source |
|---|---|---|
| Length × width | 18.25 × 13.85 mm | caliper, 2026-12-28 |
| Whole thickness, from its bare back to the top of its tallest part | 2.62 mm at most | caliper, 2026-12-28 |
| Two holes | Ø2.9, 5.90 mm between their edges, centres 15.6 mm from the pin edge | caliper; photo for the 15.6 |
| Five pin holes, pitch 2.54, about 1.2 mm from the pin edge | VCC, GND, SCL, SDA, ADDR | read on the board |
| Centre of the chip | 11.5 mm from the pin edge, in the middle of the width | photo, ±0.3 |
| Regulator, taken to be the tallest part (**to be checked**) | 3.5 to 6.7 mm from the pin edge, 2.8 to 5.5 mm from the long edge of VCC | photo, ±0.3 |
| Thickness of the bare board | 1.6 mm, assumed | **to be measured** |

- Chip, BH1750FVI in its WSOF6I package (ROHM datasheet): 3.0 × 1.6 mm, 0.75 mm high at most, 2.4 to 3.6 V. Its
  light window is at least 0.4 mm around the centre in each direction.
- Supply: the **3V3** of the Luckfox, never its 5V nor the 3V3 of the UPS module. The board has its own
  regulator, which drops a little: the chip stays in its range.
- Two resistors marked 472 (4.7 kΩ) next to the pins are most likely the SDA and SCL pull-ups: **to be
  checked** with an ohmmeter. In parallel with the 4.7 kΩ of the UPS module they make 2.35 kΩ, or 1.4 mA per
  line, under the 3 mA of the I2C standard.

The SARADC is also an IIO device, so `iio:deviceN` follows probe order: a udev rule links the
sensor's sysfs directory to `/run/sensors/light`, read by the board config.

## I2C bus

I2C2 (`i2c@ff450000`, header 1 pins 3 and 5) carries the UPS gauge (INA219 at 0x41,
[power.md](power.md)) and the light sensor (0x23), at 100 kHz. The amp's I2C is on the RP2040
side (D-30).

## Sources

- Bourns PEC11R (rev. 04/26, read 2026-12-27): https://www.bourns.com/docs/Product-Datasheets/PEC11R.pdf
- Audiophonics encoder: https://www.audiophonics.fr/fr/encodeurs-rotatifs/bourns-pec11r-encodeur-numerique-rotatif-24-positions-bouton-poussoir-axe-meplat-p-12121.html
- Knob 18638: https://www.audiophonics.fr/fr/boutons-volume-6mm/bouton-aluminium-axe-meplat-40mm-o6mm-noir-p-18638.html
- Omron D2F: https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf
- Omron D2F and B3F contact ratings above: datasheets read 2026-12-19.
- Omron B3F: https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf
- DigiKey: https://www.digikey.fr/fr/products/detail/aratas-formerly-omron-components/D2F-01F/83266,
  https://www.digikey.fr/fr/products/detail/aratas-formerly-omron-components/B3F-4055/31799,
  https://www.digikey.fr/fr/products/detail/bourns-inc/PEC11R-4215F-S0024/4499665
- TME: https://www.tme.eu/fr/details/d2f-01f/
- Luckfox Pico Ultra pinout (read 2026-12-19): https://wiki.luckfox.com/Luckfox-Pico-Ultra/GPIO
- Luckfox Pico Ultra W schematic (PDF dated 2024-07-12):
  https://raw.githubusercontent.com/LuckfoxTECH/Luckfox-Pico-docs/main/Hardware/Schematic/Luckfox-Pico-Ultra-W.pdf
- Luckfox SDK, kernel `arch/arm/boot/dts/rv1106.dtsi`; revision pinned in
  [system.md](../software/system.md).
- RP2040 datasheet, internal pull-ups (Table 646, read 2026-12-27):
  https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf
- BH1750 GY-302 module (read 2026-12-19): https://www.berrybase.de/en/bh1750-digital-light-sensor
- ROHM BH1750FVI, Technical Note 2010.04 Rev.C, p. 14 to 17 (copy read 2026-12-28):
  https://www.elechouse.com/elechouse/images/product/Digital%20light%20Sensor/bh1750fvi-e.pdf
