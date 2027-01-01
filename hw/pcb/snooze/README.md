# Snooze button board

The circuit of the Snooze button, ordered assembled at JLCPCB. It takes the place of the strip board
cut by hand, with the same outline, holes and switches: no printed part changes. Where it goes in the
radio: [docs/hardware/controls.md](../../../docs/hardware/controls.md#the-two-button-circuits).

Three parts, all on the upper face, no resistor:

| Part | Reference | LCSC | Role |
|---|---|---|---|
| SW1, SW2 | Omron D2F-01F, micro switch, pin plunger, gold contacts | C403989 | each joins SNOOZE to GND when its side is pressed |
| J1 | JST SM03B-SRSS-TB(LF)(SN), SH header, 3 pins, side entry | C160403 | plug to the bridge board |

| Pin of J1 | Signal |
|---|---|
| 1, on the left seen from above, the front at the bottom | GND |
| 2 | SNOOZE |
| 3 | GND |

The cable carries one housing JST SHR-03V-S at each end. Straight or crossed, it gives the same thing:
GND is on both outer pins.

## Places

mm, from the centre, X to the right, Y to the rear, seen from above, front at the bottom.

| What | Where | From |
|---|---|---|
| Outline | 70 × 46, corners R3, 1.6 thick, two copper layers | `TOUCH_FRAME`, `STRIP_T` in `hw/cad/params.py` |
| H1 to H4 | Ø3.4 at (±30.5, ±17.5), copper kept out of Ø8.6 | same |
| SW1, SW2 | middle pins at (±10.05, 0), plungers 1.95 further out; 3 holes of 1.2 each | same; pins from the [Omron drawing](https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf) |
| J1 | centre at X 21.2, its mouth at Y 1.5, to the front | in the window of the stop, see below |
| Slot | X 17.7 to 24.7, Y -6.0 to 0.0, corners R1 | the cable goes down through it |

The printed stop is screwed flat on this board: it covers it everywhere but in its window, ±26 by ±9.
J1 is in that window, between the right switch and the edge, with the slot right in front of it. So every
part is on one face, which the cheapest assembly asks for, and nothing but the terminals of the
switches stands under the board, 2.5 mm at most: 3.5 +0.4 in the Omron
drawings, through a board of 1.44, the thinnest of 1.6 ±10 %.

## Silkscreen

The lower face carries the name of the board, the Melosik logo, 48 × 6.1 mm with lines of 0.59 or more, and the
address of the repository, 1.8 mm high with lines of 0.3. It is the face seen once the radio is open: the upper one is
under the stop. JLCPCB prints from 1.0 mm high and lines of 0.15, 0.15 away from a pad
([capabilities](https://jlcpcb.com/capabilities/pcb-capabilities), read on 2027-01-01).

## Files

- `snooze.kicad_sch`, `.kicad_pcb`, `.kicad_pro`: the sources, KiCad 10. The footprints of the switches and of
  the holes are in `../buttons.pretty`, the logo in `../logo.pretty`; the one of J1 comes from the KiCad library.
- `fab/`: the three files to send. They come from the sources: make them again after any change.

## To order

Nothing here has been ordered yet. Five boards is the smallest quantity; the smallest for assembly is two.

**Before ordering**, measure a real cable: the slot is cut for wires of Ø0.8 that come 4 mm straight out of the
housing, then turn down. JST does not publish this bend. If they turn down more than 4.5 mm in front of the
housing, or if they are thicker, the slot is to be drawn again first.

1. On https://cart.jlcpcb.com/quote, drop `fab/snooze-gerbers.zip`. Check: 70 × 46 mm, 2 layers, thickness
   **1.6 mm**, and the slot on the drawing. Keep the rest as proposed.
2. Turn on "PCB Assembly": **Economic**, **Top side**, the quantity to assemble.
3. Drop `fab/snooze-bom.csv` and `fab/snooze-cpl.csv`.
4. In the list of parts, check C403989 and C160403 and their stock. Leave them all ticked:
   JLCPCB solders the switches as well.
5. In the preview, look at the three parts. The mouth of J1 must look **at the slot**, towards the edge
   marked FRONT. The plungers of the two switches must be **on the outer sides**, away from each other,
   where the white outline has its thick bar: a switch turned round also fits its holes, and puts the contact that
   opens in the place of the one that closes. If one is wrong, turn it there until it is not.
6. Look at the price, then order.

## To check on receipt

With an ohmmeter, before fitting it in the radio:

1. Between pad 2 (SNOOZE) of J1, the middle one, and pad 1 or 3: **open** at rest.
2. Same pads, pressing **the left switch only**: closed, under 1 ohm. Then **the right one only**: closed.
3. Between pads 1 and 3 of J1, and each of its large pads: closed.
4. Plug the cable, and measure 1 and 2 again at its other end.

Always closed: a solder bridge at J1, or a switch turned round. One side does not close: a pin of that
switch is not soldered.

Then look at the thickness, 1.6 mm ±10 %, and at the terminals under the board: no more than 2.5 mm.

## To fit

Plug the cable **before** the stop goes on the board, and pass it down through the slot. Once the stop
is screwed on, the plug cannot be reached: take the cable out at its other end, on the bridge board.

## License

GPL-3.0-or-later, like the project. The footprint and the symbols that come from the KiCad libraries are
CC-BY-SA 4.0 with the exception that lets a board use them under any license.
