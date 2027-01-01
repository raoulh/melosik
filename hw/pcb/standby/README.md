# Standby button board

The circuit of the Standby button, ordered assembled at JLCPCB. It takes the place of the strip
board cut by hand, with the same outline, holes and switch: the printed body does not change. Where it
goes in the radio: [docs/hardware/controls.md](../../../docs/hardware/controls.md#the-two-button-circuits).

Two parts, both on the upper face, no resistor:

| Part | Reference | LCSC | Role |
|---|---|---|---|
| SW1 | Omron B3F-4055, tactile switch, 12 × 12 mm | C84931 | joins STANDBY to GND when pressed |
| J1 | JST SM02B-SRSS-TB(LF)(SN), SH header, 2 pins, side entry | C160402 | plug to the bridge board |

| Pin of J1 | Signal |
|---|---|
| 1, on the left seen from above, the front at the bottom | STANDBY |
| 2 | GND |

The cable carries one housing JST SHR-02V-S at each end. Straight or crossed, the button works: the switch
only joins the two wires.

## Places

mm, from the front left corner, seen from above, front at the bottom.

| What | Where | From |
|---|---|---|
| Outline | 34 × 24, 1.6 thick, two copper layers | `STANDBY_BOARD`, `STRIP_T` in `hw/cad/params.py` |
| H1, H2 | Ø3.4 at (5.4, 4.9) and (27.4, 19.0), copper kept out of Ø8.6, the bosses of the body | same |
| SW1 | centre at (14, 17); 4 holes of 1.2, 2 of 1.8 for its pegs | same; holes from the [Omron drawing](https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf), page 6 |
| J1 | centre at X 22.5, its mouth 0.7 behind the front edge | chosen: the plug and its wires keep clear of the body and of both screws |

The plug enters from the front; its housing ends 1.3 mm in front of the board. Nothing but the
terminals of the switch stands under it, 2.5 mm at most: 3.5 +0.4 in the Omron
drawing, through a board of 1.44, the thinnest of 1.6 ±10 %.

## Silkscreen

The lower face carries the name of the board, the Melosik logo, 22 × 2.8 mm with lines of 0.27 or more, and the
address of the repository, 1.1 mm high with lines of 0.18. It is the face seen once the radio is open: the upper one is
under the top of the body. JLCPCB prints from 1.0 mm high and lines of 0.15, 0.15 away from a pad
([capabilities](https://jlcpcb.com/capabilities/pcb-capabilities), read on 2027-01-01).

## Files

- `standby.kicad_sch`, `.kicad_pcb`, `.kicad_pro`: the sources, KiCad 10. The footprints of the switch and of the
  holes are in `../buttons.pretty`, the logo in `../logo.pretty`; the one of J1 comes from the KiCad library.
- `fab/`: the three files to send. They come from the sources: make them again after any change.

## To order

Nothing here has been ordered yet. Five boards is the smallest quantity; the smallest for assembly is two.

1. On https://cart.jlcpcb.com/quote, drop `fab/standby-gerbers.zip`. Check: 34 × 24 mm, 2 layers, thickness
   **1.6 mm**. Keep the rest as proposed; the colour changes nothing for the radio.
2. Turn on "PCB Assembly": **Economic**, **Top side**, the quantity to assemble.
3. Drop `fab/standby-bom.csv` and `fab/standby-cpl.csv`.
4. In the list of parts, check C84931 and C160402 and their stock. Leave both ticked:
   JLCPCB solders the switch as well.
5. In the preview, look at the two parts. The mouth of J1 must look **out of the front edge**, the one marked FRONT,
   and its two small pads must be towards the switch. If not, turn it there until it does. SW1 sits over
   its holes; a half turn changes nothing for it.
6. Look at the price, then order.

## To check on receipt

With an ohmmeter, before fitting it in the radio:

1. Between the two small pads of J1: **open** at rest, **closed** (under 1 ohm) when the button is pressed.
2. Between pad 2 (GND) and each of the two large pads of J1: closed.
3. Between pad 1 (STANDBY) and the large pads: open at rest.
4. Plug the cable, and measure 1 again at its other end.

Always closed: a solder bridge between the two small pads, or a switch fitted a quarter turn
off. Always open: a pin of the switch or of J1 is not soldered.

Then look at the thickness, 1.6 mm ±10 %, and at the terminals under the board: no more than 2.5 mm.

## License

GPL-3.0-or-later, like the project. The footprint and the symbols that come from the KiCad libraries are
CC-BY-SA 4.0 with the exception that lets a board use them under any license.
