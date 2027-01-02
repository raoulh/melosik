# Bridge board

The USB to I2S bridge of the radio, ordered assembled at JLCPCB. One part is left to solder, the
40-pin socket. It plugs onto the 40-pin header of a HiFiBerry Amp4 or of an Innomaker AMP Pro, and
the wires of the radio plug into it. Same signals and same firmware as the
[board built by hand](../../bridge-board/README.md), whose README computes the resistors
of the amp lines.

30.5 × 62 × 1.6 mm, two copper layers. The parts, the plugs, the buttons and the names are on the
upper face, in sight once the board is on the amp. Under it, only the socket.

**Ten ordered on 2027-01-02, not received nor tried**: everything below comes from data sheets and from KiCad.

## What is on it

| Part | Reference | LCSC | Role |
|---|---|---|---|
| U1 | RP2040 | C2040 | the bridge |
| U2 | W25Q128JVSIQ | C97521 | flash, 16 MiB; the firmware uses 2 |
| U3 | AP2112K-3.3 | C51118 | 3.3 V |
| Y1 | ABM8-272-T3, 12 MHz | C20625731 | the crystal the RP2040 guide was tried with |
| D1, D2, D3 | B5819W | C8598 | one for each source of 5 V: none feeds another |
| LED1 | SK6805-EC20 | C2890036 | status light; pins 1 GND, 2 DIN, 3 VDD, 4 DOUT; colours in the order G, R, B on its data sheet, to be checked on the board |
| J1 | HC-PM254-8.5H-2x20PZ | C22373925 | socket for the amp, 8.5 mm high, through the board |

The whole list is in `fab/bridge-bom.csv`, but for J1, which is bought apart.

### Data level of the light

LED1 takes its supply from VSYS, the 5 V less one diode, and its data from GP16 at 3.3 V. Its
[data sheet](https://wmsc.lcsc.com/wmsc/upload/file/pdf/v2/lcsc/2108251530_OPSCO-Optoelectronics-SK6805-EC20_C2890036.pdf)
(section 9, electrical parameters) asks for a high of 0.6 × VDD at least. Computed, not measured:

| Case | VSYS | High needed | High given | Margin |
|---|---|---|---|---|
| usual, diode drop of about 0.3 V (estimated) | 4.7 V | 2.82 V | 3.25 V | 0.43 V |
| worst: 5.25 V source, no drop, regulator at its lowest | 5.25 V | 3.15 V | 3.25 V | 0.10 V |

3.25 V is the lowest of the 3.3 V regulator. Enough in both; on the first board, measure VSYS with the light on.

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

**JP3 stays open, on both amps.**
- Measured on the Amp4 alone ([readings](#amp4-measured-under-12-v)): header pin 1 at 0 V while pin 7 is pulled up
  to 3.3 V. Pin 17 was not read.
- Deduced: the amp makes a 3.3 V of its own, which it does not put on pin 1. It should need none from the
  header, and nothing calls for a second supply there.
- Not proven before the first power-up: the status line of the firmware then shows `amp=TAS5756M`, the amplifier
  chip answers without JP3. If it does not, leave JP3 open and report it.

Never close it with an AMP Pro.

## What each amp gets

| Header pin | Signal | AMP Pro | Amp4 |
|---|---|---|---|
| 12, 35, 40 | I2S: clock, left/right, data, 100 Ω each | used | used |
| 3, 5 | I2C, 2.2 kΩ to 3.3 V | used | used |
| 7 | GP12 through 150 Ω (R13), 1 kΩ to GND (R14) | free, does nothing | low = power stage muted |
| 8 | /ENABLE, through the transistor Q1 | used | not in the list of HiFiBerry |
| 10, 11 | mute, booster, 10 kΩ to GND | used | not in the list |
| 16 | /ERROR, 2.2 kΩ | used | not in the list |
| 2, 4 | 5 V of the amp, **taken** through D1 | see below | same |
| 1, 17 | 3.3 V | open | open, JP3 |

The names of the Amp4 pins come from its
[data sheet](https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/), section "GPIO usage".

- **Silent until the firmware says so.** In reset, blank or in BOOTSEL, the resistors to GND hold mute,
  booster and pin 7 low, and Q1 is off. The firmware raises GP12 only once the amp is set up and
  plays. The Amp4 pulls pin 7 up by itself: R14 is what keeps it muted until then.
- **Pins 2 and 4 do an AMP Pro no harm.** It drives them to power a Raspberry Pi; the board only takes
  current there, through a diode which lets none back. It uses a few tens of mA, where a Raspberry Pi
  takes hundreds. So the RP2040 runs as soon as the amp is supplied, even without USB: it then has no
  host and keeps every line low.
- **An amp without supply**: the firmware keeps its lines low until it sees the amp supplied
  ([how](../../../src/bridge/README.md#is-the-amp-supplied)). The two I2C pull-ups still push 1.2 mA each
  into it, as on the board built by hand.

## To order

Five boards is the smallest quantity, two the smallest to assemble. Ten go through the same steps.

**The Amp4 is measured**, and nothing read on it holds the order: [Before ordering](#before-ordering). Then:

1. On https://cart.jlcpcb.com/quote, drop `fab/bridge-gerbers.zip`. Check: 30.5 × 62 mm, **2 layers**,
   thickness **1.6 mm**, quantity 5 or 10. Surface finish: **LeadFree HASL**, where the form proposes OSP (seen on
   2027-01-02): tinned holes are easier for the socket, soldered by hand later. A gold finish (ENIG) is flatter
   under the fine pins of the RP2040, but not required. Keep the rest as proposed.
2. Turn on "PCB Assembly": **Economic**, **Top side**, the quantity to assemble, and **"Confirm Parts Placement": yes**.
3. Drop `fab/bridge-bom.csv` and `fab/bridge-cpl.csv`.
4. In the list of parts, every line must be found, in stock and at the quantity of the boards, **not at 0**. A part out of stock: take the same value in
   the same package. U1, U2, Y1, J7 and LED1 have no free replacement: wait, or ask the project. R13 and R14
   keep their values. LED1 is easy to get wrong: most lights of its size are "Standard Only" at JLCPCB, and the
   pins are not in the same places from one to the next. If JLCPCB says that the 40 holes of J1 have no part, that is expected.
5. In the preview, turn and move the parts that need it: next section. **Do not pay before.**
6. Look at the price, then order.
7. Order the sockets apart, for instance at [LCSC](https://www.lcsc.com/product-detail/C22373925.html): C22373925 (the part number ends in PZ, through
   the board; PS is surface mounted), one a board. Another one fits if it
   has 2 × 20 contacts at 2.54 mm, straight legs for a board and a body **8.5 mm** high.

Taxes of an order to France: the 150 EUR limit is on the
[goods alone](https://vat-one-stop-shop.ec.europa.eu/document/download/774b31ca-03c6-4fb1-8209-9e447aeeb1e9_en?filename=Explanatory+Notes_revised_1Jan2027_0.pdf),
without shipping nor taxes. Below it, a [customs duty of 3 EUR per tariff line](https://commission.europa.eu/news-and-media/news/ensuring-fairness-and-safety-eur3-customs-duty-low-value-parcels-2026-06-29_en)
(since 1 July 2026) and a [handling fee of 2 EUR per item](https://eur-lex.europa.eu/eli/reg_del/2026/2152/oj)
(since 1 November 2026) apply; JLCPCB [says how it collects them](https://jlcpcb.com/help/article/eu-customs-reform-faq).

Why the socket is apart: it sits on the other face than the parts, and JLCPCB solders two faces only with its
"Standard" assembly ([limits](https://jlcpcb.com/capabilities/pcb-assembly-capabilities), read 2027-01-01), about twice the price, for a
board of 70 × 70 mm at least, so in a panel. These files are not made for it.

### Before ordering

The boards are ordered on the measurements of the **Amp4**, made on 2027-01-01 and 2027-01-02:
[nothing powered](#amp4-nothing-powered) and [5 V under load](#amp4-5-v-under-load). They prove nothing for an AMP Pro: its
own list comes first, before one of these boards is plugged on it. The circuit itself is proven only by the
[first power-up](../../../src/bridge/README.md#first-power-up-of-an-amp4).

#### Find pin 1, on both amps

Without counting pins: their numbers are known only once pin 1 is found. Amp **unplugged from everything**, meter on
continuity. The eight ground pins beep with each other: no need of the supply terminal to find them.

1. Find two pins that beep together, and leave one probe on the first.
2. Put the other probe on each of the other pins in turn. Write down the places that beep, and the one of the first probe.

Seen from above, G beeps and · does not:

```
place    1  2  3  4  5  6  7  8  9 10 11 12 13 14 15 16 17 18 19 20

pin 2 →  ·  ·  G  ·  ·  ·  G  ·  ·  G  ·  ·  ·  ·  G  ·  G  ·  ·  ·  ← pin 40
pin 1 →  ·  ·  ·  ·  G  ·  ·  ·  ·  ·  ·  ·  G  ·  ·  ·  ·  ·  ·  G  ← pin 39
```

- One row beeps 3 times, at places 5, 13 and 20: pins 9, 25 and 39. The other 5 times, at places 3, 7, 10,
  15 and 17: pins 6, 14, 20, 30 and 34.
- **Pin 1 is in the row of 3, at the end that does not beep.** Mark it on the amp.
- On the amp, the row of 3 must be the one towards the middle of the amp: the board is drawn for that.
- **Any other pattern**: pins 2 and 4, or 1 and 17, may also beep together. Start again from another pair. If no pair
  gives the eight places: stop, do not power the amp, do not order, and report the places that beep.

Then check that pin 9 beeps with the − of the supply terminal. **Tighten its screw first**: a loose screw touches
nothing, and no pin beeps. Put the probe on the tightened screw, or on a bare wire clamped under it. Still no beep: stop, do not
power the amp, and report it.

#### Amp4, nothing powered

Done on 2027-01-01: pin 1 found, the ground pins beep with the − once the screw is tight, and the header on top beeps with
the socket below. The rest on 2027-01-02:

| On the Amp4 | Limit | Measured |
|---|---|---|
| Plastic base of the 40 pins | 2.54 mm, as in the [3D model](../../vendor/README.md) of HiFiBerry: another height moves the board by as much | 2.54 mm |
| Pins above that plastic | not published, see below | 6 mm |
| Highest part under the board, whose underside is 11.04 mm over the amp | 10 mm at most | 3.33 mm, 7.7 left |
| From the 40-pin header to the 2 × 2 header | 3.9 mm at least, to its plastic, see below | 5 mm |

**The 6 mm pins fit the socket** C22373925. Its data sheet gives a body of 8.5 ± 0.15 mm and no insertion depth. The rest is
**scaled on its drawing**: the contact starts about 2 mm from the mouth and pinches at 2.5 to 3 mm, the slot ends at about
6.6 mm. The pins go about 3 mm past the pinch point and stop about 0.6 mm before the end of the slot. That is little for a
figure taken on a drawing: **before soldering, push the socket fully on the amp by hand, plastic against plastic. If they
do not touch, do not solder it.**

**The 2 × 2 header** is the small block of four pins beside the 40-pin header, towards the middle of the amp. It is as high
as the 40 pins and stands outside the left edge of the board, the one with the 40 holes. Measure from the side of
the nearest pins, the row of pin 1, to the near face of its plastic: the edge of the board is at 2.9 mm, so 3.9 mm leave
1 mm. The 3D model has 4.19 mm. It was not noted whether the 5 mm go to the plastic, which leaves 2.1 mm, or to the pins in it,
which leaves about 1.1 mm: both are enough. Once the board is on the amp, check that at least 1 mm is there.

#### Amp4, 5 V under load

**Read on 2027-01-02: 5 V** on pin 2 with two resistors of 220 Ω to ground, about 45 mA. Pin 17 was not read: it is
optional. To do it again on another Amp4: amp alone, **no speaker**, nothing on its header but two
female Dupont wires. No probe on the header itself while the amp is supplied: **pins 2 and 4 carry 5 V**.

1. Supply off. One wire on pin 2, the first of the row of **5**, at the end where pin 1 is. The other on pin 9, the first place
   that beeps in the row of **3**. With the meter: the wire of pin 9 beeps with the −, the one of pin 2 does not.
2. Two resistors of 220 Ω side by side between the far ends of the wires: about 45 mA, 0.11 W in each.
3. Supply on, 12 V: voltage across the resistors. **Under 4.5 V: do not order**, report it.
4. Optional: supply off, take the resistors off and move the wire of pin 2 to pin 17, the ninth place of the row of **3**
   from the end where pin 1 is. Supply on: voltage between the two wires, 0 V expected. Anything else: report it.

4.5 V is a limit chosen here: D1 drops 0.6 V at most (at 1 A), which leaves 3.9 V, and the regulator needs 3.55 V, its
3.35 V at most plus the 0.2 V it loses at 300 mA. This load stands for the board alone, not for what J6 can supply.

#### Amp4, measured under 12 V

Read on 2027-01-01, amp alone, no speaker, nothing else on the header, black probe on pin 39:

| Header pin | Voltage |
|---|---|
| 2 | 5 V |
| 1 | 0 V |
| 7 | 3.3 V |
| 7, with 2.2 kΩ to pin 9 | 0.60 V |
| 7, with 1 kΩ to pin 9 | 0.298 V |

Both readings of pin 7 with a resistor give the same pull-up in the amp: 9.9 and 10.1 kΩ to 3.3 V. **Left free, pin 7 does not mute
the Amp4.**

#### R13 and R14, the level of pin 7

The amplifier chip ([TAS5756M](https://www.ti.com/lit/ds/symlink/tas5756m.pdf)) gives two pairs of limits, in parts of its 3.3 V:

| | Low, at most | High, at least |
|---|---|---|
| thresholds (7.5, electrical characteristics) | 30 %, 0.99 V | 70 %, 2.31 V |
| recommended (7.3, operating conditions) | 10 %, 0.33 V | 90 %, 2.97 V |

The first is what the chip is specified to recognise. The board keeps the low under the second, since it is what mutes, and the
high between the two: a high that is too low leaves the amp muted, which is the safe side.

**Low: R14 = 1 kΩ**, on the amp side of R13 so that R13 adds nothing to it. RP2040 without supply, in reset or in
BOOTSEL: **0.298 V, 9.0 %, measured**. At worst 9.7 %, computed with 5 % on the resistor of that reading, 1 % on R14
and 1 µA of leakage in the RP2040. 2.2 kΩ leaves 18 %.

**High: R13 = 150 Ω and GP12 set to 12 mA** in the firmware. The case that sets R13 is an Amp4 that loses its supply while it plays:
for 1.1 s, 1.3 s at most, until three checks on I2C have failed, GP12 stays high and the three I2S lines run into an amp that is
off. The RP2040 allows 50 mA for all its pins together, a maximum, where the 90 % of TI is a recommendation. So R13 is the smallest
value, among the parts that JLCPCB mounts without a fee for the reel, that keeps the sum at about 45 mA and the high above 80 %.

Computed, not measured. "Typical" is read on figure 172 of the
[RP2040 data sheet](https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf), "guaranteed" comes from its table 646, 2.62 V at
the full current of each setting, both with 3.3 V on each side. "At worst" adds 1 % on the resistors, 3.25 V on the board, and
3.35 V taken for the amp, whose own is not published:

| R13 | GP12 set to | High, typical | guaranteed | at worst | All pins, amp without supply |
|---|---|---|---|---|---|
| 27 Ω | 12 mA | 3.14 V, 95.3 % | 3.05 V, 92.3 % | 89.5 % | 79 mA |
| 100 Ω | 12 mA | 2.94 V, 89.2 % | 2.86 V, 86.6 % | 83.9 % | 50 mA |
| 120 Ω | 12 mA | 2.89 V, 87.6 % | 2.81 V, 85.2 % | 82.5 % | 47 mA |
| **150 Ω** | **12 mA** | **2.82 V, 85.5 %** | **2.74 V, 83.2 %** | **80.4 %** | **44 mA** |
| 150 Ω | 4 mA | 2.77 V, 84.0 % | 2.52 V, 76.3 % | 73.8 % | 42 mA |
| 180 Ω | 12 mA | 2.75 V, 83.4 % | 2.68 V, 81.2 % | 78.5 % | 42 mA |

- The sum: 15.6 mA for GP12, 26.9 mA for the three I2S lines, set to 4 mA by the firmware, each high half of the time, and
  about 1.5 mA for GP8, GP9 and GP11 (estimated). The input of the amp is taken as a diode to its dead rail, 0.6 V, without any
  resistor in the amp; the 22 Ω counted in the [board built by hand](../../bridge-board/README.md) would give 41 mA.
- It is an average, with typical outputs: the data sheet gives no strongest one. 1 % on the resistors and 3.35 V on the board give
  45.1 mA, a diode of 0.3 V 48.5 mA. While the three I2S lines are high together it is about 71 mA, 54 mA of them from the I2S,
  whatever R13 is. The data sheet gives no averaging time: read literally, the peaks of about 71 mA exceed it, for 1.3 s at
  most, in this fault only. Accepted by judgement.
- With GP12 at 4 mA, the high would stay above the specified 70 %, even at worst. The firmware sets the 12 mA itself: a pin for
  which it sets nothing gets 2 mA from embassy, its library, and nothing is computed here for 2 mA.
- R14 takes 10 mW, for a part of 62.5 mW. R13 is [C25082](https://jlcpcb.com/partdetail/25825-0402WGF1500TCE/C25082), 428,694 in
  stock, an extended part of the "promotional" list, which pays
  [no fee for its reel](https://jlcpcb.com/help/article/pcb-assembly-faqs) in Economic assembly; R14 is C11702, 17.7 million, already
  on the board. Read 2027-01-01.
- On an AMP Pro pin 7 is free: neither does anything there.

#### AMP Pro, before a board goes on it

1. Pin 1, as above. Innomaker does not publish its corner; the board built by hand plays with pin 1 at the back.
2. Height of the plastic base of the 40 pins. It sets what is left under the tray of the Luckfox: 4.1 mm
   with no base, 1.56 mm with a base of 2.54 mm. **Above 3.1 mm of base, less than 1 mm is left: do not
   order for this amp.**
3. Length of the pins above that base. To be checked with the socket in hand, pins fully seated and plastic against
   plastic, before soldering it.
4. Middle of the 40 pins, front to back: 86.0 mm in the [drawing of the enclosure](../../enclosure-a/dims.py).
5. Nothing above 7.5 mm, part or screw head, within 4.5 mm of the middle of the pins, towards the middle of
   the amp.

#### Both, before plugging the cables

The order of the wires of the J2 and J6 cables, with the meter: [Plugs](#plugs).

### Parts to correct in the preview

`bridge-cpl.csv` gives the angles and places of KiCad. JLCPCB draws each part with its own model, whose zero angle and
origin are not always those. Seen in the preview on 2027-01-02 with the files of `fab/`, **four parts to correct**:

| Part | To correct |
|---|---|
| **U2**, flash | turn 90° clockwise: angle 270 |
| **U3**, regulator | turn 90° clockwise: angle 270 |
| **Q1**, transistor | turn half a turn: angle 180 |
| **J7**, USB-C | move about **1.3 mm to the left**, without turning it: its two pegs in the two holes, its contacts on the pads |

Select the part, then use the rotate buttons or the four arrows. The other parts need nothing, U1 and LED1 included.
**Loading the files again may lose the corrections**: look again before paying.

The **place of pin 1** below is what counts. The preview marks pin 1 of its models with a pink dot. Seen from above, the
four plugs of the front at the bottom and the 40 holes of the socket on the left:

| Part | Pin 1 or mark | Angle in the file | Angle in the preview |
|---|---|---|---|
| **U1**, RP2040 | pin 1 at the **top right** | -90 | unchanged |
| **U2**, flash | pin 1 at the **top left** | 0 | 270 |
| **U3**, regulator | pin 1 at the **top left**; three pins on the left, two on the right | 0 | 270 |
| **Q1**, transistor | pin 1 at the **top left**; two pins on the left, one on the right | 0 | 180 |
| **LED1** | pin 1 (GND, marked "-" in the preview) at the **bottom left**, next to the white dot of the board; turned by a half turn, its supply is reversed | 90 | unchanged |
| **D1** | band (cathode) on the **right** | 180 | unchanged |
| **D2** and **D3** | band (cathode) on the **left** | 0 | unchanged |
| **J7**, USB-C | mouth on the **right** edge of the board | 90 | unchanged, moved |
| **J2** to **J6**, SH plugs | mouth to the **bottom**, small contacts at the top | 0 | unchanged |
| Y1, SW1, SW2 | on their pads; turned by a half turn it is the same | 180, 0, 0 | unchanged |

A white triangle on the board marks pin 1 of U1, U2, U3 and Q1, a white dot the one of LED1. An angle can also be written
in the column "Rotation" of a copy of the file, dropped again. Resistors and capacitors have no way round.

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
   socket pin 2 (5V). Between the pad 3V3 and socket pin 1: open, JP3 is not closed. IO4 to GND: about 1 kΩ.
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
2. Unplug. **Nothing on the amp yet**: the steps below start with the amp and the board apart, and say when to join them.
   When they say so, everything off: pin 1 on pin 1, the square joint, in the corner marked 3V3.
3. The steps of [src/bridge/README.md](../../../src/bridge/README.md): "First power-up of the bridge board" for an AMP Pro,
   "First power-up of an Amp4" for an Amp4. **No speaker before they say so.** The amp supply first, then the USB; to stop, the USB first.
4. Speaker unplugged, whichever the amp. Unplug J7 before J2 goes in: they share the data lines, which no diode protects.
   Amp supplied first, the Luckfox after, on J2: the Luckfox starts and sees the bridge. Until then the RP2040 is the only one
   running, and its USB pull-up sends about 2 mA into D+ of a Luckfox that is off.
5. Unplug J2 before anything goes on J7 again. For an AMP Pro: everything off, the speaker back, then
   "[Supplies in any order](../../../src/bridge/README.md#supplies-in-any-order)", before the radio is closed: there, both supplies start at once.
   For an Amp4, its step 9 only, already done if you followed the guide to its end: it holds the test of step 4 too.
6. Everything off, connect the speaker; with an Amp4, only after the check of the trim in the radio
   ([its guide](../../../src/bridge/README.md#first-power-up-of-an-amp4)). In the radio: nothing in the USB-C, the Luckfox on J2, and J6 empty if there is a battery.

One difference with the board built by hand: here the 5 V of the amp supplies the RP2040. Where those steps say
"amp on, bridge without USB", the RP2040 runs, and the pad 3V3 reads 3.3 V.

## Files

- `bridge.kicad_sch`, `.kicad_pcb`, `.kicad_pro`: the sources, KiCad 10.
- `bridge.pretty`: the footprints KiCad does not have, after the drawings of
  the socket, the USB-C and the light (addresses in [hw/vendor](../../vendor/README.md)).
- `../logo.pretty`: the logo of the project for the silkscreen, drawn from [logo/](../../../logo/).
- `bridge.3dshapes`: three simple shapes, **drawn for this project** with build123d from the outer dimensions of the data sheets; no
  manufacturer's model is copied. mm:

  | Shape | Dimensions |
  |---|---|
  | USB-C | 8.94 × 7.35 × 3.16 |
  | button TS-1187A | 5.1 × 5.1 × 1.5 |
  | LED SK6805-EC20 | 2.0 × 2.0 × 0.65 |

  The shapes of the other parts are those of the KiCad library: the project names them, and does not copy them.
- `fab/`: the three files to send. They come from the sources: make them again after any change.

## License

GPL-3.0-or-later, like the project, the three shapes included. The footprints and the symbols that come from the KiCad libraries are
CC-BY-SA 4.0 with the exception that lets a board use them under any license.
