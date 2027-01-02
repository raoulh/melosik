# Standby button board

The circuit of the Standby button, ordered **bare** at JLCPCB: the switch and two wires are soldered by hand. It takes the
place of the strip board cut by hand, with the same outline, holes and switch: the printed body does not change. Where it
goes in the radio: [docs/hardware/controls.md](../../../docs/hardware/controls.md#the-two-button-circuits).

No resistor, no connector on this board:

| On the board | What | Role |
|---|---|---|
| SW1 | Omron B3F-4055, tactile switch, 12 × 12 mm | joins STANDBY to GND when pressed |
| J1 | two holes for the wires of the cable | to plug J5 of the [bridge board](../bridge/README.md) |

| Mark on the board | Pin of the plug, bridge side |
|---|---|
| STANDBY 1 | 1, the button (GP28) |
| GND 2 | 2, GND |

The marks are on both faces, and stay readable with the switch in place. Swapped, the two wires give the same thing: the
switch only joins them.

## Places

mm, from the front left corner, seen from above, front at the bottom.

| What | Where | From |
|---|---|---|
| Outline | 34 × 24, 1.6 thick, two copper layers | `STANDBY_BOARD`, `STRIP_T` in `hw/cad/params.py` |
| H1, H2 | Ø3.4 at (5.4, 4.9) and (27.4, 19.0), copper kept out of Ø8.6, the bosses of the body | same |
| SW1 | centre at (14, 17); 4 holes of 1.2, 2 of 1.8 for its pegs | same; holes from the [Omron drawing](https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf), page 6 |
| J1, pads | STANDBY at (21.0, 7.1), GND at (21.0, 3.6); hole 0.8, pad Ø2.4 | `STANDBY_WIRES`; chosen: clear of the body, of the switch and of both screws |
| J1, relief holes | Ø1.5, not plated, 4 mm to the right of each pad | same |

Under the board: the terminals of the switch, 2.5 mm at most (3.5 +0.4 in the Omron drawing, through a board of 1.44, the
thinnest of 1.6 ±10 %), and the ends of the two wires, **cut to 2 mm**.

### The holes of the wires

Made for AWG 28, the wire of the ready-made JST SH cables. AWG 26 to 30 pass:

| AWG | Conductor | Insulation, [UL1571](https://www.letronic.de/de/produkte/kabel/pdf/368/ul-1571.pdf) | Insulation, [UL1007](https://www.remingtonindustries.com/content/UL1007%20Hook%20Up%20Wire%20Data%20Sheet.pdf), the thickest |
|---|---|---|---|
| 30 | 0.31 | 0.75 | |
| 28 | 0.38 | 0.85 | 1.17 |
| 26 | 0.48 | 0.98 | 1.27 |

JLCPCB makes a plated hole at +0.13 / -0.08, so 0.72 at least; it gives no tolerance for a hole that is not plated, and
±0.2 for a slot of that kind, so 1.3 is the thickest insulation to count on
([capabilities](https://jlcpcb.com/capabilities/pcb-capabilities), read on 2027-01-02). The contact of the plug takes AWG 28
to 32 and an insulation of 0.4 to 0.8 ([JST](http://www.jst-mfg.com/product/pdf/eng/eSH.pdf)): AWG 26 fits this board, not
a contact crimped by hand. Insulation of the wire in hand: **to be measured**, 1.3 at most.

The ring around the hole is 0.8 wide and the two pads are 1.1 apart: room for the iron, without a bridge.

**Relief of the joint.** A soldered wire breaks where the tin ends, when it is pulled or bent there. Here each wire comes
up through its own relief hole with its insulation, then goes down into its pad: the edge of the hole takes the pull,
not the joint. It needs no part, unlike a cable tie.

## Silkscreen

The lower face carries the name of the board, the Melosik logo, 22 × 2.8 mm with lines of 0.27 or more, and the
address of the repository, 1.0 mm high with lines of 0.15. It is the face seen once the radio is open: the upper one is
under the top of the body. JLCPCB prints from 1.0 mm high and lines of 0.15, 0.15 away from a pad
([capabilities](https://jlcpcb.com/capabilities/pcb-capabilities), read on 2027-01-02).

## Files

- `standby.kicad_sch`, `.kicad_pcb`, `.kicad_pro`: the sources, KiCad 10. The footprints of the switch, of the wires
  and of the mounting holes are in `../buttons.pretty`, the logo in `../logo.pretty`.
- `fab/standby-gerbers.zip`: the only file to send. It comes from the sources: make it again after any change.

## To order

Ordered on 2027-01-02, 15 bare boards for €6.35
([order](../../../docs/hardware/bom.md#order-of-2027-01-02-jlcpcb)), not received. The steps, for another order:

1. On https://cart.jlcpcb.com/quote, drop `fab/standby-gerbers.zip`. Check: 34 × 24 mm, **2 layers**.
2. Thickness **1.6 mm**, surface finish **LeadFree HASL**, quantity **10**. Keep the rest as proposed; the colour changes
   nothing for the radio.
3. Leave **PCB Assembly off**, and the stencil too: the board is bare, and there is no parts list to send.
4. Look at the price, then order.

To have at home, for each board:

- 1 Omron B3F-4055;
- 1 cable of 25 cm: a JST SHR-02V-S housing with its two wires AWG 28 on the bridge side, bare wires on the other. A ready-made SH
  cable with a plug at each end, cut, does it.

## To solder

1. **The bare board first**: look at its thickness, 1.6 mm ±10 %.
2. **The switch** from above, on the face marked with its outline, down to the board; its four terminals are soldered
   **below**. Its two pegs stop a quarter turn, which would close the button for good; a half turn changes nothing.
3. **The cable.** Cut the plug off one end, or crimp a housing at one end only. Find pin 1 on the plug that stays:
   **the colours of a ready-made cable do not tell the pin, count from pin 1**, the side of the small **1** printed
   next to J5 on the bridge board, and check with the ohmmeter which bare end it is.
4. Strip 4 mm of each bare end, twist and tin it. Bring each wire **from below, up** through its relief hole,
   then **down** into its pad: pin 1 in STANDBY 1, pin 2 in GND 2. The insulation stops on the upper face, and the loop stays low,
   3 mm at most.
5. Solder both wires **below**, beside the terminals of the switch, and cut what stands out to 2 mm at most.

Everything is soldered on the lower face, and all of it stays in reach once the switch is on.

## To check

With an ohmmeter on the plug, **before plugging it on the bridge board** and before fitting the circuit in the radio:

1. Between its two pins: **open** at rest, **closed** (under 1 ohm) when the button is pressed.
2. Between pin 1 and the STANDBY pad, and between pin 2 and the GND pad: closed.
3. Pull gently on the cable: the joints must not move.

Always closed: a solder bridge. Always open: a terminal of the switch or a wire is not soldered.

Then look under the board: terminals no more than 2.5 mm, wires no more than 2 mm.

## License

GPL-3.0-or-later, like the project. The symbols that come from the KiCad libraries are CC-BY-SA 4.0 with the exception
that lets a board use them under any license.
