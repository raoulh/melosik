# Snooze button board

The circuit of the Snooze button, ordered **bare** at JLCPCB: the two switches and two wires are soldered by hand. It takes
the place of the strip board cut by hand, with the same outline, holes and switches: no printed part changes. Where it goes
in the radio: [docs/hardware/controls.md](../../../docs/hardware/controls.md#the-two-button-circuits).

No resistor, no connector on this board:

| On the board | What | Role |
|---|---|---|
| SW1, SW2 | Omron D2F-01F, micro switch, pin plunger, gold contacts | each joins SNOOZE to GND when its side is pressed |
| J1 | two holes for the wires of the cable | to plug J4 of the [bridge board](../bridge/README.md) |

| Mark on the board | Pin of the plug, bridge side |
|---|---|
| SNOOZE 2 | 2, the middle one, the button (GP27) |
| GND 1/3 | 1 or 3, GND on both: one is enough |

The marks are on both faces, and stay readable with the switches in place.

**Two wires, not three.** The switches are in parallel, they need two wires. The plug has a third pin only so that it does
not enter the socket of Standby: leave that wire out of the plug, or cut it short and insulate its end.

## Places

mm, from the centre, X to the right, Y to the rear, seen from above, front at the bottom.

| What | Where | From |
|---|---|---|
| Outline | 70 × 46, corners R3, 1.6 thick, two copper layers | `TOUCH_FRAME`, `STRIP_T` in `hw/cad/params.py` |
| H1 to H4 | Ø3.4 at (±30.5, ±17.5), copper kept out of Ø8.6 | same |
| SW1, SW2 | middle pins at (±10.05, 0), plungers 1.95 further out; 3 holes of 1.2 each | same; pins from the [Omron drawing](https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf) |
| J1, pads | SNOOZE at (22.3, 1.75), GND at (22.3, -1.75); hole 0.8, pad Ø2.4 | `SNOOZE_WIRES`; in the window of the stop, see below |
| J1, relief holes | Ø1.5, not plated, 4 mm to the left of each pad | same |

The printed stop is screwed flat on this board: it covers it everywhere but in its window, ±26 by ±9.
The two loops of wire are in that window, between the right switch and the edge. Under the board: the terminals of the switches,
2.5 mm at most (3.5 +0.4 in the Omron drawings, through a board of 1.44, the thinnest of 1.6 ±10 %), and the ends of the
two wires, **cut to 2 mm**.

The holes take the same wires as on the Standby board, AWG 26 to 30, 28 meant, with an insulation of **1.3 mm at most**, and
hold them the same way: [sizes, sources and relief of the joint](../standby/README.md#the-holes-of-the-wires).

There is no slot: it was cut for a plug on this board. The wires go down through their relief holes. The bend of a JST SH
cable behind its plug no longer matters here, and no measurement holds the order; only the insulation of the wire is **to
be measured** before soldering.

## Silkscreen

The lower face carries the name of the board, the Melosik logo, 48 × 6.1 mm with lines of 0.59 or more, and the
address of the repository, 1.8 mm high with lines of 0.3. It is the face seen once the radio is open: the upper one is
under the stop. JLCPCB prints from 1.0 mm high and lines of 0.15, 0.15 away from a pad
([capabilities](https://jlcpcb.com/capabilities/pcb-capabilities), read on 2027-01-02).

## Files

- `snooze.kicad_sch`, `.kicad_pcb`, `.kicad_pro`: the sources, KiCad 10. The footprints of the switches, of the wires
  and of the mounting holes are in `../buttons.pretty`, the logo in `../logo.pretty`.
- `fab/snooze-gerbers.zip`: the only file to send. It comes from the sources: make it again after any change.

## To order

Ordered on 2027-01-02, 15 bare boards for €9.48
([order](../../../docs/hardware/bom.md#order-of-2027-01-02-jlcpcb)), not received. The steps, for another order:

1. On https://cart.jlcpcb.com/quote, drop `fab/snooze-gerbers.zip`. Check: 70 × 46 mm, **2 layers**, no slot on the drawing.
2. Thickness **1.6 mm**, surface finish **LeadFree HASL**, quantity **10**. Keep the rest as proposed.
3. Leave **PCB Assembly off**, and the stencil too: the board is bare, and there is no parts list to send.
4. Look at the price, then order.

To have at home, for each board:

- 2 Omron D2F-01F;
- 1 cable of 25 cm: a JST SHR-03V-S housing with two wires AWG 28, pins 2 and 1 or 3, on the bridge side, bare wires on the other.
  A ready-made SH cable with a plug at each end, cut, does it.

## To solder

1. **The bare board first**: look at its thickness, 1.6 mm ±10 %.
2. **The two switches** from above, down to the board, their plungers **on the outer sides**, away from each other,
   where the white outline has its thick bar. **A switch turned round also fits its holes**, and puts the contact that
   opens in the place of the one that closes: look at C, NO and NC on its case before soldering. Solder the
   three terminals of each **below**.
3. **The cable.** Cut the plug off one end, or crimp a housing at one end only. **The colours of a ready-made cable do
   not tell the pin: count from pin 1** of the plug that stays, the side of the small **1** printed next to J4 on the bridge
   board. SNOOZE is the middle one. Check with the ohmmeter which bare end it is.
4. Strip 4 mm of both ends, twist and tin them. Bring each wire **from below, up** through its relief hole,
   then **down** into its pad: pin 2 in SNOOZE 2, pin 1 or 3 in GND 1/3. The insulation stops on the upper face, and the loop
   stays low, 3 mm at most: the pad comes down above it.
5. Solder both wires **below**, and cut what stands out to 2 mm at most.
6. Check as below, then fit it in the radio with its stop. The joints are all on the lower face: the stop covers none.

## To check

With an ohmmeter on the plug, **before plugging it on the bridge board** and before fitting the circuit in the radio:

1. Between its pin 2 and the GND pin that is wired: **open** at rest.
2. Same pins, pressing **the left switch only**: closed, under 1 ohm. Then **the right one only**: closed.
3. Between pin 2 and the SNOOZE pad: closed.
4. Pull gently on the cable: the joints must not move.

Always closed: a solder bridge, or a switch turned round. One side does not close: a terminal of that
switch is not soldered.

Then look under the board: terminals no more than 2.5 mm, wires no more than 2 mm.

## License

GPL-3.0-or-later, like the project. The symbols that come from the KiCad libraries are CC-BY-SA 4.0 with the exception
that lets a board use them under any license.
