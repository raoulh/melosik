# Bridge board

The USB to I2S bridge of the radio, ordered assembled at JLCPCB: nothing to solder. It plugs onto
the 40-pin header of a HiFiBerry Amp4 or of an Innomaker AMP Pro, and the wires of the radio plug
into it. Same signals and same firmware as the
[board built by hand](../../bridge-board/README.md), whose README computes the resistors
of the amp lines.

30.5 × 62 × 1.6 mm, two copper layers. Every part is on one face, the one that looks at the amp.

**Not ordered nor tried yet**: everything below comes from data sheets and from KiCad.

## What is on it

| Part | Reference | LCSC | Role |
|---|---|---|---|
| U1 | RP2040 | C2040 | the bridge |
| U2 | W25Q128JVSIQ | C97521 | flash, 16 MiB; the firmware uses 2 |
| U3 | AP2112K-3.3 | C51118 | 3.3 V |
| Y1 | ABM8-272-T3, 12 MHz | C20625731 | the crystal the RP2040 guide was tried with |
| D1, D2, D3 | B5819W | C8598 | one for each source of 5 V: none feeds another |
| LED1 | WS2812B-2020 | C5349955 | status light, colours in the order G, R, B |
| J1 | HC-PM254-8.5H-2x20PS | C22436166 | socket for the amp |

The whole list is in `fab/bridge-bom.csv`.

### Plugs

All JST SH, 1.0 mm pitch, side entry. Each has its own number of pins, so none fits in the place of
another. Pin 1 is on the right seen from the front of the radio, board in place, parts down.

| Plug | Name on the board | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| J5 | STANDBY | button (GP28) | GND | | | | |
| J4 | SNOOZE | GND | button (GP27) | GND | | | |
| J2 | LUCKFOX USB | 5 V | D− | D+ | GND | | |
| J3 | ENCODER | A (GP14) | GND | B (GP15) | GND | click (GP26) | |
| J6 | 5V OUT | 5 V | 5 V | 5 V | GND | GND | GND |

- Ready-made cables exist straight or crossed. **For J2 and J6, check the order of the wires with a
  meter before connecting anything**: a crossed one swaps 5 V and GND. Standby and Snooze work both
  ways; the encoder does no harm but exchanges A and the click.
- J8, four holes next to J2: the same four lines, for USB wires soldered instead of plugged.
- J6 gives the 5 V of the amp, for a radio **without** a battery: 1 A at most in each contact
  ([JST SH](http://www.jst-mfg.com/product/pdf/eng/eSH.pdf)). What the amp itself can give there is not
  counted here. **In a radio with a battery it stays empty**: the 5 V of the battery module and the one
  of the amp must never meet.

### Two ways in for the USB, one at a time

| Socket | For |
|---|---|
| J2, or the holes J8 | the Luckfox, in the radio |
| J7, USB-C, marked USB PC | a computer, on a table: to write the firmware or to measure |

Both are on the same two data lines. **Never plug both**: two hosts would drive the same wires. The
diodes keep the two 5 V apart, they do not protect the data lines. What the unused socket adds to the line,
about 21 mm for J2 and 10 mm at most for J7, does not matter at 12 Mbit/s.

### Solder jumpers, on the bare face

| Jumper | As delivered | What it is for |
|---|---|---|
| JP1, DATA | closed | cut it to take the I2S data off the amp |
| JP2, SDA | closed | cut it to take the I2C off the amp |
| **JP3, 3V3 TO AMP** | **open** | gives the 3.3 V of the board to header pins 1 and 17 |

**JP3 stays open.** HiFiBerry does not say whether the Amp4 waits for 3.3 V from the Raspberry Pi. To
know: Amp4 alone, supplied, nothing on its header, and read pin 1 against pin 9.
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

**Before ordering**, measure on the amp you have:
- the 40 pins: on the AMP Pro, how long they are and how high their plastic base is (the socket takes
  the pins through 8.5 mm of plastic, and puts the board 8.9 mm above that base);
- what stands near the front end of the header, under plug J3: on the AMP Pro, no part nor screw head
  above 4.9 mm;
- which corner is pin 1, with a meter: a ground pin (6, 9, 14, 20, 25, 30, 34, 39) reads 0 Ω to the − of
  the supply terminal, pins 1, 2 and 4 do not.

Then:

1. On https://cart.jlcpcb.com/quote, drop `fab/bridge-gerbers.zip`. Check: 30.5 × 62 mm, **2 layers**,
   thickness **1.6 mm**, quantity 5. Keep the rest as proposed. A gold finish (ENIG) is flatter under the fine
   pins of the RP2040, but not required.
2. Turn on "PCB Assembly": **Economic**, **Top side**, the quantity to assemble, and **"Confirm Parts Placement": yes**.
3. Drop `fab/bridge-bom.csv` and `fab/bridge-cpl.csv`.
4. In the list of parts, every line must be found and in stock. A part out of stock: take the same value in
   the same package. U1, U2, Y1, J1 and J7 have no free replacement: wait, or ask the project.
5. In the preview, check how the parts are turned: next section. **Do not pay before.**
6. Look at the price, then order.

### Parts to look at in the preview

`bridge-cpl.csv` gives the angles of KiCad. JLCPCB counts its own from the way each part lies in its
reel, and does not publish them part by part. The table of
[JLCKicadTools](https://github.com/matthewlai/JLCKicadTools) (`jlc_kicad_tools/cpl_rotations_db.csv`, read 2027-01-01)
gives a correction for four of these parts and for another footprint of the RP2040; other tables
disagree with it. So the eye decides: the **place of pin 1** below is sure, the angles are only a help.

Seen from the face with the parts, the four plugs of the front at the bottom and the long socket on the
right:

| Part | Pin 1 or mark | Angle in the file | Angle with the correction |
|---|---|---|---|
| **U1**, RP2040 | pin 1 at the **bottom right** | 180 | 90 |
| **U2**, flash | pin 1 at the **top right** | -90 | 180 |
| **U3**, regulator | pin 1 at the **bottom right**; two pins on the left, three on the right | 180 | 90 |
| **Q1**, transistor | pin 1 at the **top left**; two pins on the left, one on the right | 0 | 270 |
| **LED1** | pin 1 at the **top left** | 0 | 90 |
| **D1** and **D3** | band (cathode) on the **left** | 0 | not in the table |
| **D2** | band (cathode) on the **right** | 180 | not in the table |
| **J7**, USB-C | mouth on the **left** edge of the board | -90 | not in the table |
| **J2** to **J6**, SH plugs | mouth to the **bottom**, small contacts at the top | 0 | not in the table |
| **J1**, 40 pins | pads on their copper; turned round it is the same | 0 | not in the table |
| Y1, SW1, SW2 | on their pads; turned by a half turn it is the same | 90, 0, 0 | not in the table |

A white triangle on the board marks pin 1 of U1, U2, U3 and Q1. If a part is wrong, turn it in the preview, or write the right
angle in the column "Rotation" of a copy of the file and drop it again. Resistors and capacitors have no way round.

## Before it goes on an amp

Board alone, on a table. The pads named here are on the bare face.

1. **Nothing plugged, ohmmeter.** No short (more than 100 Ω once the reading is still) between GND and each of: 3V3, VSYS, and 5V of "AMP
   PINS". Between 3V3 and the 3V3 of "AMP PINS": open, JP3 is not closed. IO4 to GND: about 2.2 kΩ.
   Socket pins 6, 9, 14, 20, 25, 30, 34 and 39 to GND: 0 Ω.
2. **Cable of J2**, with the meter: 5 V, D−, D+ and GND arrive where they should at its other end.
   Do not plug it.
3. **USB-C to a computer.** 3V3: 3.2 to 3.4 V. VSYS: between 4 and 5 V. Then 1 kΩ between the 5V of "AMP
   PINS" and GND: under 1 V across it. The same between 5V and G of the four holes. About 4 V: a diode is turned
   round or shorted, stop. (The data sheet of the diode allows 1 mA of leakage.)
4. The computer shows a drive named `RPI-RP2`: the RP2040 and its crystal work, and its flash is
   still empty. MUTE, BST and IO4 to GND: under 0.2 V.

## Firmware

A new board holds none: its RP2040 waits on USB for one. Two ways:
- **computer**: USB-C plugged, copy `melosik-bridge-grb.uf2` on the drive `RPI-RP2`. Later, to get this drive back: hold
  BOOT, press and release RUN, release BOOT;
- **radio**: at its start it writes the firmware of its own image when the version differs
  ([how](../../../docs/software/system.md#bridge-firmware)). `/etc/melosik/bridge.conf` must say `led=grb`.

Use the first one before the board meets an amp. The firmware and its build:
[src/bridge/README.md](../../../src/bridge/README.md).

## First power-up, in order

1. The four checks above, then the firmware from a computer.
2. Unplug. Board on the amp, nothing supplied. Pin 1 on pin 1: the corner "3V3" of "AMP PINS".
3. The steps of [src/bridge/README.md](../../../src/bridge/README.md): "First power-up of the bridge board" for an AMP Pro,
   "First power-up of an Amp4" for an Amp4. **No speaker before they say so.** The amp supply first, then the USB; to stop, the USB first.
4. "[Supplies in any order](../../../src/bridge/README.md#supplies-in-any-order)", before the radio is
   closed: there, both supplies start at once.
5. In the radio: nothing in the USB-C, the Luckfox on J2, and J6 empty if there is a battery.

One difference with the board built by hand: here the 5 V of the amp supplies the RP2040. Where those steps say
"amp on, bridge without USB", the RP2040 runs, and the 3V3 pad reads 3.3 V.

## Files

- `bridge.kicad_sch`, `.kicad_pcb`, `.kicad_pro`: the sources, KiCad 10.
- `bridge.pretty`: the footprints KiCad does not have, after the drawings of
  [the socket](https://www.lcsc.com/datasheet/lcsc_datasheet_2405281112_Hong-Cheng-HC-PM254-8-5H-2x20PS_C22436166.pdf) and
  the USB-C (addresses in [hw/vendor](../../vendor/README.md)).
- `bridge.3dshapes`: four simple shapes, **drawn for this project** with build123d from the outer dimensions of the data sheets; no
  manufacturer's model is copied. mm:

  | Shape | Dimensions |
  |---|---|
  | socket | 5.0 × 51.3, mouth 8.9 above the board |
  | USB-C | 8.94 × 7.35 × 3.16 |
  | button TS-1187A | 5.1 × 5.1 × 1.5 |
  | LED | 2.0 × 2.0 × 0.65 |

  The shapes of the other parts are those of the KiCad library: the project names them, and does not copy them.
- `fab/`: the three files to send. They come from the sources: make them again after any change.

## License

GPL-3.0-or-later, like the project, the four shapes included. The footprints and the symbols that come from the KiCad libraries are
CC-BY-SA 4.0 with the exception that lets a board use them under any license.
