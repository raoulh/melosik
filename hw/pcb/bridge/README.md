# Bridge board

The USB to I2S bridge of the radio, ordered assembled at JLCPCB. One part is left to solder, the
40-pin socket. It plugs onto the 40-pin header of a HiFiBerry Amp4 or of an Innomaker AMP Pro, and
the wires of the radio plug into it. Same signals and same firmware as the
[board built by hand](../../bridge-board/README.md), whose README computes the resistors
of the amp lines.

30.5 × 62 × 1.6 mm, two copper layers. The parts, the plugs, the buttons and the names are on the
upper face, in sight once the board is on the amp. Under it, only the socket.

**Not ordered nor tried yet**: everything below comes from data sheets and from KiCad.

## What is on it

| Part | Reference | LCSC | Role |
|---|---|---|---|
| U1 | RP2040 | C2040 | the bridge |
| U2 | W25Q128JVSIQ | C97521 | flash, 16 MiB; the firmware uses 2 |
| U3 | AP2112K-3.3 | C51118 | 3.3 V |
| Y1 | ABM8-272-T3, 12 MHz | C20625731 | the crystal the RP2040 guide was tried with |
| D1, D2, D3 | B5819W | C8598 | one for each source of 5 V: none feeds another |
| LED1 | XL-2020RGBC-WS2812B | C5349955 | status light, colours in the order G, R, B |
| J1 | HC-PM254-8.5H-2x20PZ | C22373925 | socket for the amp, 8.5 mm high, through the board |

The whole list is in `fab/bridge-bom.csv`, but for J1, which is bought apart.

### Plugs

All JST SH, 1.0 mm pitch, side entry. Each has its own number of pins, so none fits in the place of
another. Pin 1 is on the left seen from the front of the radio, board in place; a small **1** is printed
next to it.

| Plug | Name on the board | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| J5 | STANDBY | button (GP28) | GND | | | | |
| J4 | SNOOZE | GND | button (GP27) | GND | | | |
| J2 | LUCKFOX | 5 V | D− | D+ | GND | | |
| J3 | ENCODER | A (GP14) | GND | B (GP15) | GND | click (GP26) | |
| J6 | 5V OUT | 5 V | 5 V | 5 V | GND | GND | GND |

- Ready-made cables exist straight or crossed. **For J2 and J6, check the order of the wires with a
  meter before connecting anything**: a crossed one swaps 5 V and GND. Standby and Snooze work both
  ways; the encoder does no harm but exchanges A and the click.
- J8, four holes behind J2, marked 5V D- D+ G: the same four lines, for USB wires soldered instead of plugged.
- J6 gives the 5 V of the amp, for a radio **without** a battery: 1 A at most in each contact
  ([JST SH](http://www.jst-mfg.com/product/pdf/eng/eSH.pdf)). What the amp itself can give there is not
  counted here. **In a radio with a battery it stays empty**: the 5 V of the battery module and the one
  of the amp must never meet.

### Two ways in for the USB, one at a time

| Socket | For |
|---|---|
| J2, or the holes J8 | the Luckfox, in the radio |
| J7, USB-C, marked USB PC | a computer: to write the firmware or to measure |

Both are on the same two data lines. **Never plug both**: two hosts would drive the same wires. The
diodes keep the two 5 V apart, they do not protect the data lines. What the unused socket adds to the line,
about 20 mm of copper for J2 and 8.5 mm at most for J7, does not matter at 12 Mbit/s.

No part protects the USB-C from static discharge, by choice: it is a bench socket, used with the drawer out,
and the Raspberry Pi Pico has none either.

With the drawer out of the radio and the board on its amp, the USB-C and the buttons are within reach
in the drawer without a battery. In the one with a battery they are not: a wall and the tray of the
Luckfox hide them, and the amp comes out first, with its board.

### Solder jumpers

| Jumper | As delivered | What it is for |
|---|---|---|
| JP1 | closed | cut it to take the I2S data off the amp |
| JP2 | closed | cut it to take the I2C off the amp |
| **JP3, AMP 3V3 OPEN** | **open** | gives the 3.3 V of the board to header pins 1 and 17 |

**JP3 stays open.** HiFiBerry does not say whether the Amp4 waits for 3.3 V from the Raspberry Pi. To
know: read pin 1 against pin 9 on the Amp4 alone, [with wires](#amp4-under-12-v-pins-1-and-7).
- About 3.3 V: the amp makes its own. Leave JP3 open: closed, two supplies would fight.
- 0 V: leave it open as well, go no further and report the value. The amp may wait for 3.3 V there; a
  drop of solder on JP3, everything unplugged, would then give it.

Never close it with an AMP Pro.

## What each amp gets

| Header pin | Signal | AMP Pro | Amp4 |
|---|---|---|---|
| 12, 35, 40 | I2S: clock, left/right, data, 100 Ω each | used | used |
| 3, 5 | I2C, 2.2 kΩ to 3.3 V | used | used |
| 7 | GP12 through 100 Ω, 2.2 kΩ to GND | free, does nothing | low = power stage muted |
| 8 | /ENABLE, through the transistor Q1 | used | not in the list of HiFiBerry |
| 10, 11 | mute, booster, 10 kΩ to GND | used | not in the list |
| 16 | /ERROR, 2.2 kΩ | used | not in the list |
| 2, 4 | 5 V of the amp, **taken** through D1 | see below | same |
| 1, 17 | 3.3 V | open | open, JP3 |

The names of the Amp4 pins come from its
[data sheet](https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/), section "GPIO usage".

- **Silent until the firmware says so.** In reset, blank or in BOOTSEL, the resistors to GND hold mute,
  booster and pin 7 low, and Q1 is off. The firmware raises GP12 only once the amp is set up and
  plays.
- **Pins 2 and 4 do an AMP Pro no harm.** It drives them to power a Raspberry Pi; the board only takes
  current there, through a diode which lets none back. It uses a few tens of mA, where a Raspberry Pi
  takes hundreds. So the RP2040 runs as soon as the amp is supplied, even without USB: it then has no
  host and keeps every line low.
- **An amp without supply**: the firmware keeps its lines low until it sees the amp supplied
  ([how](../../../src/bridge/README.md#is-the-amp-supplied)). The two I2C pull-ups still push 1.2 mA each
  into it, as on the board built by hand.

## To order

Five boards is the smallest quantity, two the smallest to assemble.

**First measure the amp**: [Before ordering](#before-ordering). Then:

1. On https://cart.jlcpcb.com/quote, drop `fab/bridge-gerbers.zip`. Check: 30.5 × 62 mm, **2 layers**,
   thickness **1.6 mm**, quantity 5. Keep the rest as proposed. A gold finish (ENIG) is flatter under the fine
   pins of the RP2040, but not required.
2. Turn on "PCB Assembly": **Economic**, **Top side**, the quantity to assemble, and **"Confirm Parts Placement": yes**.
3. Drop `fab/bridge-bom.csv` and `fab/bridge-cpl.csv`.
4. In the list of parts, every line must be found and in stock. A part out of stock: take the same value in
   the same package. U1, U2, Y1 and J7 have no free replacement: wait, or ask the project. If JLCPCB says that
   the 40 holes of J1 have no part, that is expected.
5. In the preview, check how the parts are turned: next section. **Do not pay before.**
6. Look at the price, then order.
7. Order the sockets apart, for instance at [LCSC](https://www.lcsc.com/product-detail/C22373925.html): C22373925, one a board. Another one fits if it
   has 2 × 20 contacts at 2.54 mm, straight legs for a board and a body **8.5 mm** high.

Why the socket is apart: it sits on the other face than the parts, and JLCPCB solders two faces only with its
"Standard" assembly ([limits](https://jlcpcb.com/capabilities/pcb-assembly-capabilities), read 2027-01-01), about twice the price, for a
board of 70 × 70 mm at least, so in a panel. These files are not made for it.

### Before ordering

The boards are ordered on the measurements of the **Amp4**. They prove nothing for an AMP Pro: its own list
comes first, before one of these boards is plugged on it.

#### Find pin 1, on both amps

Without counting pins: their numbers are known only once pin 1 is found. Amp **unplugged from everything**, meter on continuity.
One probe stays on the − of the supply terminal, the other goes on each of the 40 pins in turn. Write down the
places that beep. Seen from above, G beeps and · does not:

```
place    1  2  3  4  5  6  7  8  9 10 11 12 13 14 15 16 17 18 19 20

pin 2 →  ·  ·  G  ·  ·  ·  G  ·  ·  G  ·  ·  ·  ·  G  ·  G  ·  ·  ·  ← pin 40
pin 1 →  ·  ·  ·  ·  G  ·  ·  ·  ·  ·  ·  ·  G  ·  ·  ·  ·  ·  ·  G  ← pin 39
```

- One row beeps 3 times, at places 5, 13 and 20: pins 9, 25 and 39. The other 5 times, at places 3, 7, 10,
  15 and 17: pins 6, 14, 20, 30 and 34.
- **Pin 1 is in the row of 3, at the end that does not beep.** Mark it on the amp.
- On the amp, the row of 3 must be the one towards the middle of the amp: the board is drawn for that.
- **Any other pattern, or none: stop.** Do not power the amp, do not order, and report the places that beep.

#### Amp4, nothing powered

1. Pin 1, as above.
2. Continuity from the header on top to the socket below, same numbers: at least 1, 3, 12, 35 and 40. One
   missing: report it before ordering.
3. Height of the plastic base of the 40 pins, 2.54 mm in the
   [3D model](../../vendor/README.md) of HiFiBerry, and length of the pins above it. The socket takes them through 8.5 mm of plastic.
   Another height moves the board by as much: report it before ordering.
4. What the board will cover: its underside is 11.04 mm over the amp with that base. Anything above 10 mm
   there leaves less than 1 mm: do not order. The 2 × 2 header is 1.3 mm outside the left edge of the board in the
   model: less than 1 mm on the amp, do not order.

#### Amp4, under 12 V: pins 1 and 7

Only once pin 1 is found. Amp alone: **no speaker**, nothing on its header but the wires below.

How not to touch **pins 2 and 4, which carry 5 V**: they are the first two of the row of **5**. Pins 1, 7 and 9 are all in
the row of **3**: pin 1 at its end, pin 9 at its first place that beeps, pin 7 just before pin 9 on the side of pin 1.
Supply off, push a female Dupont wire on each of the three, and check with the meter that the one of pin 9
beeps with the −. The meter and the resistor go on the far ends of the wires, which touch nothing else. No
probe on the header itself while the amp is supplied; supply off before each change.

1. Supply on: voltage of pin 7 against pin 9, V0, and of pin 1 against pin 9 (see [JP3](#solder-jumpers)).
   - V0 under 0.33 V: nothing pulls pin 7 up, R14 stays at 2.2 kΩ. Done.
   - V0 above 3.3 V: stop, do not order, report it.
2. Otherwise, supply off, 2.2 kΩ between the wires of pins 7 and 9, supply on: the same voltage, V1.
   - V1 under 0.33 V: R14 stays at 2.2 kΩ.
   - **V1 at 0.33 V or more: R14 is lowered before the order.** It must be at most

     R14 = 2.2 kΩ × (V0 − V1) / V1 × 0.33 / (V0 − 0.33)

     Take the largest of 1.5, 1.2 and 1 kΩ that is not above the result, and make `fab/` again. Example, V0 = 3.3 V
     and V1 = 0.6 V: 1.1 kΩ at most, so 1 kΩ.
   - Result under 1 kΩ (with V0 = 3.3 V, V1 above about 0.65 V): no value suits. Do not order, report V0 and V1.

Why these limits. The amplifier chip takes pin 7 for low for sure up to 10 % of its 3.3 V, 0.33 V, and for high from
90 %, 2.97 V ([TAS5756M](https://www.ti.com/lit/ds/symlink/tas5756m.pdf), 7.3). GP12 drives the pin through 100 Ω:

| R14 | Pin 7 when GP12 is high, 3.3 × R14 / (R14 + 100 Ω) |
|---|---|
| 2.2 kΩ | 3.16 V |
| 1.5 kΩ | 3.09 V |
| 1.2 kΩ | 3.05 V |
| 1 kΩ | 3.00 V |
| 0.9 kΩ | 2.97 V, the limit |

This counts no loss in the RP2040, whose data sheet promises less: the high is measured on the finished board,
in the steps of the firmware.

#### AMP Pro, before a board goes on it

1. Pin 1, as above. Innomaker does not publish its corner; the board built by hand plays with pin 1 at the back.
2. Height of the plastic base of the 40 pins. It sets what is left under the tray of the Luckfox: 4.1 mm
   with no base, 1.56 mm with a base of 2.54 mm. **Above 3.1 mm of base, less than 1 mm is left: do not
   order for this amp.**
3. Length of the pins above that base: the socket takes them through 8.5 mm of plastic.
4. Middle of the 40 pins, front to back: 86.0 mm in the [drawing of the enclosure](../../enclosure-a/dims.py).
5. Nothing above 7.5 mm, part or screw head, within 4.5 mm of the middle of the pins, towards the middle of
   the amp.

#### Both, before plugging the cables

The order of the wires of the J2 and J6 cables, with the meter: [Plugs](#plugs).

### Parts to look at in the preview

`bridge-cpl.csv` gives the angles of KiCad. JLCPCB counts its own from the way each part lies in its
reel, and does not publish them part by part. The table of
[JLCKicadTools](https://github.com/matthewlai/JLCKicadTools) (`jlc_kicad_tools/cpl_rotations_db.csv`, read 2027-01-01)
gives a correction for four of these parts and for another footprint of the RP2040; other tables
disagree with it. So the eye decides: the **place of pin 1** below is sure, the angles are only a help.

Seen from above, the four plugs of the front at the bottom and the 40 holes of the socket on the left:

| Part | Pin 1 or mark | Angle in the file | Angle with the correction |
|---|---|---|---|
| **U1**, RP2040 | pin 1 at the **top right** | -90 | 180 |
| **U2**, flash | pin 1 at the **top left** | 0 | 270 |
| **U3**, regulator | pin 1 at the **top left**; three pins on the left, two on the right | 0 | 270 |
| **Q1**, transistor | pin 1 at the **top left**; two pins on the left, one on the right | 0 | 270 |
| **LED1** | round dot, at pin 1 (DO), at the **top left**; turned by a half turn, its supply is reversed | 0 | 90 |
| **D1** | band (cathode) on the **right** | 180 | not in the table |
| **D2** and **D3** | band (cathode) on the **left** | 0 | not in the table |
| **J7**, USB-C | mouth on the **right** edge of the board | 90 | not in the table |
| **J2** to **J6**, SH plugs | mouth to the **bottom**, small contacts at the top | 0 | not in the table |
| Y1, SW1, SW2 | on their pads; turned by a half turn it is the same | 180, 0, 0 | not in the table |

A white triangle on the board marks pin 1 of U1, U2, U3 and Q1. If a part is wrong, turn it in the preview, or write the right
angle in the column "Rotation" of a copy of the file and drop it again. Resistors and capacitors have no way round.

## Solder the socket

The body goes **under** the board, on the face with the large logo; the legs come out on top, and the 40 joints
are made there.

1. Put the socket in from below, flat against the board. Plugged on a spare row of pins, it stays straight.
2. Solder one leg at each end. Look from the side: the body touches the board along its whole length. If not, heat one
   and press.
3. Solder the others. The [data sheet](https://datasheet.lcsc.com/datasheet/pdf/32de9893f6bfcd91c60a6fffe2b6d608.pdf?productCode=C22373925)
   allows the plastic 255 °C for 5 s: a short touch on each leg, then the next one further on.
4. With a magnifier: no bridge between two joints, nor to the small parts beside them.

## Before it goes on an amp

Board alone, on a table, its socket soldered. Everything is measured from above: the round pads marked CLK to VSYS,
and the 40 joints of the socket. The names of the lines used are beside the joints; the square one is pin 1.

1. **Nothing plugged, ohmmeter.** No short (more than 100 Ω once the reading is still) between GND and each of: the pads 3V3 and VSYS, and
   socket pin 2 (5V). Between the pad 3V3 and socket pin 1: open, JP3 is not closed. IO4 to GND: about 2.2 kΩ.
   Socket pins 6, 9, 14, 20, 25, 30, 34 and 39 to GND: 0 Ω.
2. **Cable of J2**, with the meter: 5 V, D−, D+ and GND arrive where they should at its other end.
   Do not plug it.
3. **USB-C to a computer.** Pad 3V3: 3.2 to 3.4 V. VSYS: between 4 and 5 V. Then 1 kΩ between socket
   pin 2 and GND: under 1 V across it. The same between 5V and G of the four holes. About 4 V: a diode is turned
   round or shorted, stop. (The data sheet of the diode allows 1 mA of leakage.)
4. The computer shows a drive named `RPI-RP2`: the RP2040 and its crystal work, and its flash is
   still empty. MUTE, BST and IO4 to GND: under 0.2 V.

## Firmware

A new board holds none: its RP2040 waits on USB for one. Two ways:
- **computer**: USB-C plugged, copy `melosik-bridge-grb.uf2` on the drive `RPI-RP2`. Later, to get this drive back: hold
  BOOT, press and release RUN, release BOOT. To leave it without writing anything, press RUN: unplugging the USB is not
  enough once an amp supplies the board;
- **radio**: at its start it writes the firmware of its own image when the version differs
  ([how](../../../docs/software/system.md#bridge-firmware)). `/etc/melosik/bridge.conf` must say `led=grb`.

Use the first one before the board meets an amp. The firmware and its build:
[src/bridge/README.md](../../../src/bridge/README.md).

## First power-up, in order

1. The four checks above, then the firmware from a computer.
2. Unplug. Board on the amp, nothing supplied. Pin 1 on pin 1: the square joint, in the corner marked 3V3.
3. The steps of [src/bridge/README.md](../../../src/bridge/README.md): "First power-up of the bridge board" for an AMP Pro,
   "First power-up of an Amp4" for an Amp4. **No speaker before they say so.** The amp supply first, then the USB; to stop, the USB first.
4. Amp supplied first, the Luckfox after, on J2: the Luckfox starts and sees the bridge. Until then the RP2040 is the only one
   running, and its USB pull-up sends about 2 mA into D+ of a Luckfox that is off.
5. "[Supplies in any order](../../../src/bridge/README.md#supplies-in-any-order)", before the radio is
   closed: there, both supplies start at once.
6. In the radio: nothing in the USB-C, the Luckfox on J2, and J6 empty if there is a battery.

One difference with the board built by hand: here the 5 V of the amp supplies the RP2040. Where those steps say
"amp on, bridge without USB", the RP2040 runs, and the pad 3V3 reads 3.3 V.

## Files

- `bridge.kicad_sch`, `.kicad_pcb`, `.kicad_pro`: the sources, KiCad 10.
- `bridge.pretty`: the footprints KiCad does not have, after the drawings of
  the socket and the USB-C (addresses in [hw/vendor](../../vendor/README.md)).
- `../logo.pretty`: the logo of the project for the silkscreen, drawn from [logo/](../../../logo/).
- `bridge.3dshapes`: three simple shapes, **drawn for this project** with build123d from the outer dimensions of the data sheets; no
  manufacturer's model is copied. mm:

  | Shape | Dimensions |
  |---|---|
  | USB-C | 8.94 × 7.35 × 3.16 |
  | button TS-1187A | 5.1 × 5.1 × 1.5 |
  | LED | 2.0 × 2.0 × 0.65 |

  The shapes of the other parts are those of the KiCad library: the project names them, and does not copy them.
- `fab/`: the three files to send. They come from the sources: make them again after any change.

## License

GPL-3.0-or-later, like the project, the three shapes included. The footprints and the symbols that come from the KiCad libraries are
CC-BY-SA 4.0 with the exception that lets a board use them under any license.
