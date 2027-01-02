# Controls and sensor

Three physical controls on the top, all above the electronics compartment: snooze pad,
standby button, volume knob. Position and holes: "top" sheet of the
[concept page](../concept/index.html), constant `ENC` of
[dims.py](../../hw/enclosure-a/dims.py), and `KNOB`, `TOUCH`, `STANDBY`, `LIGHT` of
[params.py](../../hw/cad/params.py) (coordinate system in [enclosure-a.md](enclosure-a.md)).

The snooze pad and the light sensor are options (D-67): a radio is built without either, or without both, with a
body whose top is closed there. The standby button and the encoder are in every version. What each option removes, from the
inserts to the steps of the assembly: [bodies without an option](enclosure-a.md#bodies-without-an-option).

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

An option. Without it: no pad, stop, circuit, switches nor wires; pin 4 of [J2](#pins) stays empty, its line held up by
the RP2040, so no key is ever sent.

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
| Circuit | board 34 × 24 × 1.6 mm, [ordered bare](../../hw/pcb/standby/README.md) or cut from strip board, held by 2 M3 × 6 screws from below | params.py |
| Price | €0.48 | DigiKey, Dec 2026 |

## The two button circuits

Two ways to make them, same places and same switches:

- **Ordered, first choice**: a bare printed circuit made at JLCPCB; the switches and two wires are soldered by hand, every joint on
  its lower face: [hw/pcb/standby](../../hw/pcb/standby/README.md) and [hw/pcb/snooze](../../hw/pcb/snooze/README.md), file
  to send, steps to order, to solder and to check. Ordered on 2027-01-02, not received.
- **By hand**: a piece of strip board, cut, drilled and wired as below.

In both, the wires are **soldered on the circuit** and have a plug at the bridge board only.

The wires of the ordered boards, in the 3D model with their loops and joints:

| | Snooze | Standby |
|---|---|---|
| Plug, bridge side | 3 pins, JST SHR-03V-S: GND, SNOOZE, GND | 2 pins, JST SHR-02V-S: STANDBY, GND. Neither enters the socket of the other |
| Wires | **2**: pin 2, and pin 1 or 3. The switches are in parallel; the third pin only tells the two plugs apart | 2 |
| Pads, Ø2.4, hole 0.8 | in the window of the stop: SNOOZE 2 at (22.3, 1.75), GND 1/3 at (22.3, -1.75) | right of the switch: STANDBY 1 at (21.0, 7.1), GND 2 at (21.0, 3.6) |
| Relief holes, Ø1.5 | 4 mm to the left of each pad | 4 mm to the right of each pad |

Each wire comes from below, up through its relief hole with its insulation, over the upper face, then down into its pad, where it
is soldered below and cut to 2 mm: a pull stops at the hole, not at the joint. AWG 26 to 30, insulation of 1.3 mm at most
([sizes and sources](../../hw/pcb/standby/README.md#the-holes-of-the-wires)). Switches first, then wires, then the
ohmmeter at the plug.

Places in mm, **seen from above**, the side of the switches,
the front of the radio at the bottom; X to the right, Y to the rear. Sizes and screw holes come from
`TOUCH_FRAME`, `TOUCH`, `STANDBY` and `STANDBY_BOARD` in `hw/cad/params.py`, the holes of the switches from the
drawings of the Omron datasheets ([D2F](https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf),
[B3F](https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf)).

| | Snooze circuit, from its **centre** | Standby circuit, from its **front left corner** |
|---|---|---|
| Outline | 70 × 46, corners rounded by 3 | 34 × 24 |
| Thickness | 1.6 ±10 % when ordered ([JLCPCB](https://jlcpcb.com/capabilities/pcb-capabilities)); strip board 1.6 taken, **to be measured** | the same |
| Screw holes | 4 × Ø3.4 at X ±30.5, Y ±17.5 | 2 × Ø3.4 at (5.4, 4.9) and (27.4, 19.0) |
| Switch | 2 × D2F-01F, on Y 0, bodies centred at X ±10.05, 12.8 × 5.8 | B3F-4055 centred at (14, 17), 12 × 12 |
| Plungers | X ±12, on the outer side of each body | centre of the switch |
| Pins | 3 per switch, 5.08 apart on Y 0, holes Ø1.2: X ±15.13, ±10.05, ±4.97 | 4, holes Ø1.2, at ±6.25 in X and ±2.5 in Y from the centre |
| Pegs | none on the D2F-01F | 2 × Ø1.8 holes at ±4.5 in Y from the centre, for pegs of Ø1.6 |
| To GND | the outer pin of each switch, COM | the two rear pins |
| To the signal wire | the middle pin of each, NO, both joined: Snooze | the two front pins: Standby |
| Left free | the inner pin of each, NC | |

- **D2F**: its COM pin is on the side of the plunger, and C, NO and NC are moulded on its case: read them before
  soldering. The two switches are turned towards each other, plungers outwards.
- **B3F**: the two pins that face each other over the 12.5 mm are one contact, joined inside. A half turn
  changes nothing; the pegs stop a quarter turn, which would short the button for good.
- **Strip board, copper along X**: right for standby, the two pins of a strip are already one contact. On the snooze circuit
  they join the three pins of a switch: cut them between the pins. Strips along Y are right for snooze, but they join
  GND to Standby under the B3F: cut them between its two rows.
- **Strip board, strips and screws of the standby circuit**: along X, the hole at (27.4, 19.0) cuts the GND strip of the rear pins:
  solder the GND wire between the hole and the switch. Along Y, the head at (5.4, 4.9) touches the
  strip of the left pins: no GND on the other strips under this head.
- **Strip board drilled at 2.54**: the pins of a D2F fall on the holes, the two bodies 8 steps apart, 20.32 instead of
  20.1: each plunger is 0.11 mm further out, under its tab all the same. The pins of the B3F fall
  0.1 mm off in X and 0.04 mm in Y; its two pegs fall between the holes, to be drilled. Open the
  holes of the pins to 1.2 if they do not enter.
- With an ohmmeter, before fitting: open at rest, closed when pressed, between GND and the signal.

Order of the stack, from the top down. The screws come from below, into the inserts of the body:

| | Snooze, 4 × M3 × 16 | Standby, 2 × M3 × 6 |
|---|---|---|
| 1 | bosses of the body, with their inserts | bosses of the body, with their inserts |
| 2 | `a-snooze-pad`, its leaves 0.8 thick on the bosses | `a-standby-cap`, its flange inside, on the plunger |
| 3 | `a-snooze-stop`, its four posts 8.2 high | |
| 4 | circuit, switches up | circuit, switch up, **right against the bosses** |
| 5 | screw heads, 3.0 high | screw heads, 3.0 high |

- The frame of the stop, 6.4 mm high, lies on the snooze circuit. On the upper face, joints and wires stay in its
  window: X ±26, Y ±9. Everything else goes below, clear of the four heads. The pins stand out by 2.5 mm at
  most there, the wires by 2: 3.5 +0.4 in the Omron drawings, through a board of 1.44, the thinnest of 1.6 ±10 %.
- The upper face of the standby circuit stays bare around its two screw holes, over the Ø8.6 of the bosses.
- Screw left in the insert hole: 5.4 mm for snooze and 4.4 mm for standby, less if the boards are thicker than 1.6; the
  holes are 6.7 deep.

How the inserts go in, and which key turns the screws:
[Inserts of the top](enclosure-a.md#inserts-of-the-top).

## Pins

The buttons and the encoder go to the RP2040 of the USB to I2S bridge, not to the Luckfox
([D-56](../DECISIONS.md)). On the board built by hand, they plug onto header J2 of the
[bridge board](../../hw/bridge-board/README.md#j2-buttons-and-encoder), a 1×6 at 2.54 mm, described
below. On the JLCPCB board they plug onto J3, J4 and J5, **never onto J2, which carries 5 V**:
[its README](../../hw/pcb/bridge/README.md). The bridge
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
  click. Two bridges of 10 cm go on to standby and to snooze. The ordered boards need no bridge: each has its own
  two wires, signal and GND, to the JST SH plugs of the ordered bridge board. With header J2, the same two wires go there instead:
  STANDBY to pin 5, SNOOZE to pin 4, GND to pin 6.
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

An option. Without it: no board, lead nor plug. The gauge stays alone on the [I2C bus](#i2c-bus), with the pull-ups of the
UPS module, and keeps its 1×5 housing on the Luckfox. Night mode then follows the time, with no
[`[light_sensor]`](../software/config.md#light_sensor-absent-night-mode-by-the-time) section in the config.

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

Module: BH1750 on a GY-302, in hand ([bom.md](bom.md)), on I2C2 at 0x23, kernel `bh1750` IIO driver.

**ADDR is tied to GND on the board**, by a short wire ([where it runs and its length](enclosure-a.md#wire-from-addr-to-gnd)).
Tried on 2026-12-31 on the board in hand: with ADDR free, it answered neither at 0x23 nor at 0x5C; with ADDR on GND
it answered at 0x23 40 times out of 40, and the driver found it by itself at both starts that followed. The
chip wants a firm level on this pin: low gives 0x23, high 0x5C (ROHM datasheet).

Another GY-302 may be wired otherwise. Before soldering its leads, unpowered, with an ohmmeter:

- **ADDR to GND**: a few kΩ, or less: the module pulls it low by itself, the wire is not needed, and does no harm.
  Open: solder the wire.
- **ADDR to VCC**: a few kΩ: this module pulls it high. The wire may be soldered all the same, it wins and gives 0x23.
  A short: do not solder it, it would join VCC to GND; find the link first.
- If both readings give a few kΩ, one goes through the rest of the board: the lower one is the real link.
- Once the wire is on: ADDR to GND beeps, ADDR to VCC and VCC to GND do not.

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
