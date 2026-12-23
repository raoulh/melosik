# Enclosure A · Bedside

210 × 120 × 125 mm (W × H × D), mono, 4″ square screen. The layout of the original Radio:
speaker on the left, screen on the right, front panel tilted 9° to be read from the pillow.
It is the simplest to print and tune, hence the first to prototype.

Scale drawings: "Enclosure A" sheets of the [concept page](../concept/index.html), drawn by
[hw/enclosure-a/plan.py](../../hw/enclosure-a/plan.py). The dimensions of each part are in
[cpu-display.md](cpu-display.md), [audio.md](audio.md), [power.md](power.md) and
[controls.md](controls.md).

## Coordinate system

In mm: X left to right seen from the front, Y front to back, Z upward. Origin at the lower
edge of the front panel, left side. Walls 3 mm thick.

## Layout

A partition (X 109 to 112) separates two compartments.

**On the left, the sealed chamber.** The speaker screws onto the front panel (centre X 56,
Z 62), the passive radiator onto the back (centre X 56, Z 60). Only the two speaker wires
pass through it. Volume: 1.32 L gross, 1.12 L net after the speaker (envelope of its STEP,
0.20 L, upper bound); the 3D model gives 1.31 L and 1.11 L. The 125 mm depth fits the radiator
behind the speaker; without a radiator, 100 mm would do, sealed at about 0.8 L.

**On the right, the screen and the drawer.** The screen is wedged against the front panel
(centre X 159.5, Z 62). Behind it, a three-level printed drawer, in one piece with its
back plate, slides out the back:

| Level | Z (mm) | Part | Footprint X × Y (mm) |
|---|---|---|---|
| Floor | board at 7, top of the cells at 30.1 | 3S UPS module | 125-185 × 27-120 |
| Tray 1 | 36 to 39 | Amp4 on 12 mm standoffs, circuit at 51, top at 66.25 | 124-180 × 54-119 |
| Tray 2 | 70 to 73 | Luckfox on 3.5 mm standoffs, circuit at 76.5, top at 92.25 | 145-195 × 70-120 |
| Top | 117 to 120 | controls, top thinned to 2 mm around the encoder | see [controls.md](controls.md) |

Tray 1 starts at Y 34 and tray 2 at Y 66: the space in front of them lets the screen ribbon
through. The USB-A and RJ45 of the Luckfox share one opening in the plate and stop 0.23 and
0.35 mm short of its inner face (Y 122): they are recessed by about 3 mm.

## Clearances read by plan.py

| Between | Clearance (mm) |
|---|---|
| UPS module / amp tray | 5.90 |
| amp / Luckfox tray | 3.75 |
| underside of the Luckfox / its tray | 1.04 |
| Luckfox / encoder | 15.55 |
| back of the screen / UPS module | 9.20 |
| back of the screen / amp tray (ribbon passage) | 14.79 |
| speaker magnet / radiator wing nut at end of stroke | 8.41 |
| speaker flange / top | 9.60 |
| speaker flange / bottom | 13.60 |
| inner depth at the speaker centre | 109.14 |

The script rejects any clearance under 1 mm. The tightest, under the Luckfox, depends on the
height of its underside components (2.46 mm from the STEP). In the 3D model, the UPS rails
and the Luckfox standoffs are at exactly 1.00 mm from the parts beside them on the boards: no
margin for the print.

## Wiring and assembly

- 5 V and I2C gauge: from the 2×4 connector of the UPS module to the Luckfox pins.
- Amp: battery output of the module to its power terminal.
- Luckfox to amp, through the USB to I2S bridge (D-30): a USB cable from the Luckfox USB-A port to
  the RP2040-Zero of the [bridge board](../../hw/bridge-board/README.md), which takes its power from
  it. The board plugs onto the 40-pin header of the amp and carries I2S, I2C with its pull-ups, the
  booster, /ENABLE and /MUTE lines: no loose wire between the two. The bench, on a breadboard, uses
  wires instead: [audio.md](audio.md#usb-to-i2s-bridge). No 5 V between the bridge and the amp, and
  pin 8 (/ENABLE, its pull-up reads 4.2 V) never wired straight to the RP2040. The USB ground and
  the battery ground shared by the amp and the Luckfox close a loop: if a hum shows at idle, note
  it. The bridge board is not on the drawings yet: the heights, areas and holes it was given are in
  its [constraints for the PCB](../../hw/bridge-board/README.md#constraints-for-the-pcb).
- **The USB cable of the bridge has no route.** The USB-A port faces the rear opening: a cable
  plugged there comes out of the enclosure and has no way back in. `a-drawer` is not printed
  before a route is chosen: [three options](#choices-to-confirm-before-printing).
- Screen ribbon: runs up between the screen and the trays, then over the Luckfox tray. 150 mm
  40-pin ribbon: its path takes 133 mm in the model, with a fold at 45°.
- The model has no cable passage through tray 1: the open space is in front of the trays.
- All controls are above the electronics compartment: the chamber is pierced only for the
  speaker wires.
- 12.6 V jack and UPS module switch: on the drawer plate (15 cm cables).
- External Wi-Fi antenna (IPEX): glued against the right wall.
- Chamber back glued and screwed. The top closes the chamber too, on a seal that can be removed.
  The speaker is mounted last, from the front; its 77.4 mm cutout (77.2 in the
  datasheet, 0.2 for the print) lets the wadding through.

### Limits of the model

- No air outlet at the top of the electronics compartment: the only slots, in the drawer plate, stop
  at Z 70. Measure the inside temperature at full power before freezing the drawer.
- The wire gauge and the fuse between the UPS module and the amp are not defined.
- The feet are not modelled.

## Printed parts

PETG or ASA, walls 3 mm. Every part fits on a 256 mm bed. "Model" below means the 3D model of
[hw/cad/](../../hw/README.md#cad-tool); `bin/build <worktree> --target cad` writes the STL files,
already turned with the listed face on the bed. Sizes and volumes are read on these files. The
mass is for solid PETG at 1.27 g/cm³, an upper bound: about 590 g in all.

| STL | Size (mm) | Mass (g) | Face on the bed | Remark |
|---|---|---|---|---|
| `a-front-shell` | 210.0 × 134.6 × 120.5 | 318 | front panel | one piece with the partition |
| `a-chamber-back` | 111.8 × 117.0 × 3.0 | 21 | outer face | carries the passive radiator |
| `a-top` | 210.0 × 106.5 × 11.4 | 85 | outer face | also closes the chamber; the leaf spring of the snooze bar is cut in it, 1 mm thick |
| `a-drawer` | 97.8 × 116.7 × 98.0 | 131 | outer face of the plate | one piece with the plate, no inner rear wall |
| `a-speaker-grille` | 105.9 × 106.0 × 16.5 | 22 | visible face | 2.4 × 2 mm bars, supple |
| `a-screen-frame` | 90.0 × 104.6 × 3.0 | 6 | rear face | presses the screen through 1 mm of foam |
| `a-snooze-bar` | 58.0 × 22.7 × 9.7 | 4 | top face | flexible tabs |
| `a-snooze-bracket` | 49.0 × 16.6 × 16.8 | 3 | plate | its ears are loaded across the layers |

## Screws and inserts

30 inserts, all M3 × 5.7 heat-set in a Ø4.0 × 6.7 mm hole: diameter from the
RS PRO 204-0616 vendor page, depth from a printer maker's guide (insert + 1 mm), both read on
2026-12-22 and listed in [hw/vendor/README.md](../../hw/vendor/README.md). 24 are in the front
shell, 6 under the top.
Positions and thicknesses come from the model. The length is the thickness crossed plus 2.5 to
6.5 mm in the insert hole; the model check measures the hole on the part, for these two bounds.

| Location | Qty | Screw | Into | Length |
|---|---|---|---|---|
| Speaker, Ø90 circle | 6 | ISO 4762 M3 × 10 + washer | insert, from the front | washer 0.5 + flange 3 + gasket 1.5, 5 left; the washer covers the Ø4.3 hole of the flange |
| Radiator and chamber back, X 56 ± 45.5, Z 60 ± 45.5 | 4 | ISO 4762 M3 × 12 + washer | insert at Y 122, from the rear | washer 0.5 + flange 3 + gasket 1.5 + back 3, 4 left |
| Top, X, Y = 8, 27 · 104, 27 · 8, 108 · 117, 108 · 202, 108 · 202, 52 | 6 | ISO 10642 M3 × 8 | insert at Z 117, from above | top 3, 5 left |
| Drawer plate, X, Z = 118, 8 · 204, 8 · 118, 112 · 204, 112 | 4 | ISO 10642 M3 × 8 | insert at Y 122, from the rear | plate 3, 5 left |
| Screen frame, X 124 and 187 above, 124 and 195 below | 4 | ISO 10642 M3 × 8 | insert, from behind the screen | frame 3, 5 left |
| Snooze bracket, X 140 and 154, Y 55 | 2 | ISO 4762 M3 × 8 | insert under the top | plate 3, 5 left |
| Snooze circuit, X 121 and 173, Y 37 | 2 | ISO 4762 M3 × 6 | insert under the top | circuit 1.6, 4.4 left |
| Standby circuit, X, Y = 183.6, 37 · 191.5, 50 | 2 | ISO 4762 M3 | insert under the top | to be chosen: depends on the board and on the washers that set the cap height |
| Amp4 on tray 1, X 127.5 and 176.5, Y 57.5 and 115.5 | 8 | ISO 4762 M3 × 6 | 4 female/female M3 × 12 standoffs | tray 3, 3 left below; circuit 1.4, 4.6 left above |
| UPS module on the drawer rails, X 132 and 178, Y 30.5 and 116.5 | 4 | ISO 10642 M3 × 10 + nut | through hole, from below | rail 4.8 + board 1.6 + nut 2.4 = 8.8; the two rear nuts sit under tray 1, hard to reach |
| Luckfox on tray 2, X 147.5 and 192.5, Y 72.5 and 117.5 | 4 | ISO 4762 M2.5 × 12 + nut | through hole, head under the tray | tray 3 + standoff 3.5 + board 1.6 + nut 2 = 10.1 |

The speaker and the radiator each sit on an EVA gasket, cut from a 10 × 3 mm strip. Its tightened
thickness is assumed to be 1.5 mm, **to be measured**. It sets the length left in the insert (at
least 2.5 mm, hole bottom at 6.7 mm):

| Screw, with a 0.5 mm washer (ISO 7089) | No gasket | Gasket 1.5 mm | Gasket 3 mm, not compressed |
|---|---|---|---|
| Speaker, M3 × 10 | 6.5 | 5.0 | 3.5 |
| Radiator, M3 × 12 | 5.5 | 4.0 | 2.5, the minimum |

On the speaker, M3 × 8 leaves 3.0 mm once the gasket is at 1.5 mm, but only 1.5 mm while it is not
compressed: too short to start tightening. On the radiator, M3 × 16 reaches the bottom of the
hole.

The radiator flange is a 104 mm square over a Ø98 mm cutout: only 3 mm of flat is left in the middle
of each side. Cut the 10 mm strip down there, so that it does not hang into the cutout, where the
moving part of the radiator would touch it.

No screw for the grille (four Ø2.8 pegs in Ø3.0 holes) nor for the bar (two steel pins Ø2 × 14).
The encoder, the jack and the switch hold by their own nuts. The model has no fixing yet for the
light sensor, the RP2040-Zero and the AMP Pro, whose holes are to be measured. The light sensor
has no window either: its [place is chosen](#places-for-the-light-sensor), the window is drilled by
hand after a test.

## Screen tail

The flat cable of the screen (its tail) leaves the bottom edge of the glass and folds back behind the
screen. It is wide and off-centre, so nothing may stand under most of the glass. The model reserves a
volume for it, checked at 1 mm from every part:

| Seen from the front, from the axis of the glass | Value | Source |
|---|---|---|
| Whole tail, on the part | -22 to +27 mm | measured by the human, 2026-12-22: 49 mm at its widest, chip included, its left edge 20 mm from that of the glass (84 mm wide); precision not given, taken as ±1 mm |
| LCD part, on the drawing | -18.2 to +16.5 mm | scaled on the [vendor drawing](https://www.luckfox.com/image/catalog/LCD-OLED/LF40-720720-ARK/LF40-720720-ARK-details-size.jpg), read 2026-12-22, ±0.5 mm |
| Touch part with its chip, on the drawing | +16.6 to +29.8 mm | same |
| Reserve taken | -23 to +30.3 mm | the measured left edge, 1 mm wider, and the right edge of the drawing, 0.5 mm wider: the error of each source |
| Front of the tail, behind the front face of the glass | 1 mm | assumed, **to be measured** |
| Fold, below the glass | less than 1 mm | measured by the human, 2026-12-22, tail folded back |
| Fold, reserve taken | 4.5 mm | assumed, kept above the measured value |

The two sources agree on the width (49 and 48 mm) but not on the place: against the drawing, the
measured tail is 3.8 mm further left on its left edge and 2.8 mm on its right edge, 3.3 mm on average.
Nothing tells which one is right, so the reserve covers both. The 4.5 mm of the fold are kept because
they cost nothing: every clearance holds with them, and the tail need not be pressed flat.

The glass still rests on something from below: two ribs of the front shell, one in each lower corner,
at -34 to -24 mm and +31.3 to +42 mm from the axis, 0.5 mm below the glass. They stop 1 mm from the
reserve. The frame then clamps the glass from behind through its foam. The lower opening of the frame
follows the reserve, -24 to +31.3 mm: it is off-centre too.

The adapter board is drawn centred on the glass, and so is its ribbon. If the connector of the tail
follows the measured place, both sit about 3.3 mm further left: 2.8 mm by the right edges of the tail,
3.8 mm by the left ones. The opening of the frame allows it: the board keeps 3.2 mm to its left edge
with a shift of 3.3 mm, 2.7 mm with 3.8 mm. The model does not check the path of the ribbon at this
shifted place. The place of the connector is to be measured.

The smallest clearance is 1.00 mm, reserve to front shell, ribs included, and reserve to frame. It
holds over the whole error of both sources: a left edge at -23 mm is still in the reserve. If the tail
is found outside the reserve, change `TAIL` in `dims.py` before printing the shell and the frame: the
ribs and the opening follow.

## Assembly order

1. Fit the 30 inserts, with the front shell and the top empty.
2. Thread the two speaker wires through the partition hole (Y 60, Z 56), with enough slack to
   come out of the speaker cutout on one side and to reach the amp with the drawer out on the
   other. Plug the hole with sealant.
3. Glue the chamber back on its 3 mm land, then fit the radiator and its gasket from outside: its
   four screws, with their washers, also clamp the back. Fill the corner where shell, back and
   top meet (Y 122, Z 117).
4. From the open rear of the right compartment: screen, 1 mm foam, frame, four screws. Fold
   the tail back through the lower opening of the frame before tightening, then plug the ribbon on
   the screen side.
5. Prepare the top upside down on the bench:
   - snooze bar from above, its stems and knuckles through the openings;
   - bracket from below, two screws;
   - the two pins, from both ends of the bar, 0.5 mm above the top: tight in the bar, free in the
     ears; a drop of glue if one is loose;
   - snooze circuit on its posts, then the standby circuit and the encoder.
6. Load the drawer in this order, each part hiding the screws of the previous one:
   - Luckfox: heads under tray 2, nuts on the board;
   - amp: the four standoffs screwed to it on the bench, then slid onto tray 1 from the front and
     screwed from below;
   - UPS module: screws under the rails, nuts on the board. The two rear nuts (Y 116.5) go under
     tray 1: captive nuts or inserts are [to be decided](#choices-to-confirm-before-printing);
   - jack and switch on the plate, then the wiring.
7. Connect the speaker wires to the amp, slide the drawer in, fit the four plate screws.
8. Plug the ribbon and the wires of the controls on the Luckfox, through the open top.
9. Lay a seal that can be removed on the 3 mm land around the chamber (Z 117), lower the top, fit
   its six screws. The chamber is closed only now.
10. Through the speaker cutout: wadding, then the speaker wires on their terminals. Screw the
    speaker on its gasket, six screws and washers, then push the grille in.

To open: top, ribbon and control wires, plate screws, then the drawer, then the speaker wires.
The ribbon has 17 mm of slack for 98 mm of travel. The seal of the top is laid again each time.

## Printing and dry fit

### Test pieces

There is no STL for them: in the slicer, cut the zone out of the real part and keep its
orientation. Zones are in enclosure coordinates. In the STL, X starts at the left edge of the
part (112.2 for the drawer, 118 for the bar, 122.5 for the bracket, 0 for the others); the height
above the bed is 125 − Y for the drawer, 120 − Z for the top, and the depth behind the front
panel for the shell. Parameters are in `hw/cad/params.py`, unless noted.

| Test | Zone to cut | Look at | If it fails |
|---|---|---|---|
| Ø4.0 insert hole | `a-top`, snooze bracket posts, X 134-160, Y 49-61 | insert straight and flush, boss not split, no turning when tightened | `INSERT["d"]`, `BOSS` |
| Ø3.4 clearance hole and countersink | `a-drawer`, plate corner, X 198-210, Z 0-14 | the screw passes freely, its head is flush | `HOLE_ALLOWANCE`, `M3_HEAD` |
| Speaker boss, insert fitted from the visible face | `a-front-shell`, around X 101, Z 62, first 12 mm of height | insert flush, visible face not deformed, the 1.3 mm of plastic behind it still closed: the chamber is on that side | `SPK_BOSS_N`, `INSERT["depth"]` |
| Flexible tab, 0.8 × 4 × 26 mm | `a-snooze-bar`, left half, X 118-147 | tab bent 0.6 mm several hundred times: no crack, no set; bridge sagging under 0.4 mm | `SNOOZE["tab_t"]`, `SNOOZE["tab_w"]` |
| Leaf spring, 1 × 5 × 19 mm | `a-top`, X 134-161, Y 26-36 | springs back after being bent several hundred times as far as the bar pushes it: no crack, no set | `SNOOZE["leaf_t"]`, `SNOOZE["leaf_w"]`, `SNOOZE["leaf_len"]` |
| Ø2 pins | `a-snooze-bar` near X 124, and one ear of `a-snooze-bracket` | tight in the bar (Ø2.0), free in the ear (Ø2.2) | `SNOOZE["pin_tight"]`, `SNOOZE["pin_hole"]` |
| Luckfox standoff, wall about 0.6 mm | `a-drawer`, X 144-151, Y 69-125, Z 70-77, with its piece of plate | wall complete, M2.5 screw passes, no break when tightened | `LF_STANDOFF`, `M25` |
| UPS rail, 95 mm tall, and its groove | `a-drawer`, X 127-137, Z 0-8, whole height; `a-front-shell`, floor, X 122-142, Z 0-6 | rail straight, slides in the pocket without forcing or rocking | `UPS_RAIL_W`, `UPS_RAIL_LIFT` |
| Grille bars | `a-speaker-grille`, a sector with one peg | bars clean, no buzz when flicked, peg holds in its hole | `GRILLE["bar"]`, `GRILLE["face"]`, `GRILLE["peg_fit"]` |

### Print order and dry fit

1. **Test pieces and measurements first.** Print the test pieces above. Then take the measurements
   that block each part, listed in [To be measured on receipt](#to-be-measured-on-receipt):

   | Before printing | Measure or decide |
   |---|---|
   | `a-front-shell` | screen thickness; distance of the screen tail behind the front face of the glass; left and right edges of the tail, compared with the [reserve](#screen-tail) (-23 to +30.3 mm from the axis of the glass); speaker basket and flange holes; height under the UPS module, which sets the floor pocket |
   | `a-chamber-back` | depth of the passive radiator |
   | `a-top` | height of the switches; bore of the volume knob |
   | `a-drawer` | height under the UPS module, which sets the rails; its free strips and holes; what holds the [bridge board](../../hw/bridge-board/README.md#two-holes-to-hold-the-board), decided (two holes are reserved in it, a support would rise from tray 1); jack and switch; holes of the amp used; route of the USB cable and rear UPS nuts, decided |
   | `a-speaker-grille` | tightened gasket of the speaker; rest position of the cone |

2. **Chamber**: `a-front-shell`, `a-chamber-back`, `a-top`. Fit the inserts, close the chamber
   alone with the speaker, the radiator and the top on its seal, the holes of the controls being
   outside it. Measure the tightened gaskets of the speaker and of the radiator.
3. Measure the tuning: [Measuring the tuning without a
   microphone](audio.md#measuring-the-tuning-without-a-microphone), with a multimeter, a 10 Ω
   resistor and a sine wave, the amp on the bench. Expected: lower peak near 50 Hz, minimum near
   71 Hz. Correct leaks and radiator mass before printing the rest.
4. Print the screen frame, once the distance of the screen tail behind the front face of the glass is
   measured and its edges are compared with the reserve, the snooze bar and the bracket.
5. Print the grille, only once the tightened gasket is measured: `GASKET` in `dims.py` sets its
   height.
6. Print the drawer, only once the route of the USB cable is chosen and the strips under the UPS
   module are checked on the board.
7. Fit the rest once without glue, sealant or battery, and check:

| Check | Expected (model) |
|---|---|
| Drawer slides in, plate flat on the shell | 1.00 mm between drawer and shell |
| Pins under the UPS module | 1.00 mm above the floor |
| UPS rails (centred on X 132 and 178), beside the pins under the board | 1.00 mm, no margin for the print |
| Jack body, beside the UPS module | 1.55 mm; no automatic check covers it |
| Under the Luckfox | 1.04 mm above its tray |
| Luckfox standoffs, beside the parts under the board | 1.00 mm, no margin for the print |
| Radiator pushed by hand to 9 mm, both ways | touches nothing |
| Grille in front of the speaker, cone pushed out 4 mm | 1.00 mm left with a 1.5 mm gasket |
| Snooze bar pressed at the centre and at both ends | both switches click before the stop; 0.60 mm left above the top. If one does not click: a shim between its body and the circuit, 0.20 mm at most (the play at rest). The switches are soldered: fit the shim before soldering, or unsolder the switch. Otherwise the `SNOOZE` parameters |
| Ribbon path, top removed | no crease, no pull on the connectors |
| Plugs through the common USB-A and RJ45 opening | go fully in, connectors being recessed by about 3 mm |

8. Before taking the dry fit apart, with the screen running, do the lux test of the
   [light sensor](#places-for-the-light-sensor). Then take the top off and drill its window on the
   bench, before the final assembly.

   There is still no battery: power the Luckfox from a 5 V bench supply, on its 5 V and ground pins.
   A USB-C cable [has no room to bend](power.md#ups-module-3s) in front of the board.
   - Unplug the 2×4 connector of the UPS module first: never two 5 V sources at once. Whether the
     module gives 5 V without cells, or accepts 5 V on its output, is not documented.
   - This also removes the I2C pull-ups of the UPS module. To read the sensor on the Luckfox, check
     first that its module [has its own](controls.md#light-sensor), to 3.3 V.
   - Leave the USB to I2S bridge unplugged: the amp has no supply, and the bridge must not drive it.

## To be measured on receipt

- The screen thickness (taken as 6 mm) and the length of its ribbon.
- The tail of the screen: distance behind the front face of the glass (taken as 1 mm). Its width,
  position and fold are measured, see [Screen tail](#screen-tail).
- The connector of the tail: its left and right ends from the axis of the glass, and the distance from
  the glass to its bottom. They place the adapter board, drawn centred: it may sit about 3.3 mm further
  left.
- The width, thickness and fold height of the ribbon (taken as 21, 0.5 and 2 mm): they set its
  passage over the Luckfox.
- The height under the UPS module (assumed 4 mm: it sets the floor pocket of the front shell and the
  drawer rails), its hole positions and thread, and the diameter of the
  supplied jack and switch.
- The depth of the switch body behind the plate (X 168, Z 24): the UPS module leaves about 2 mm,
  a collision is likely. Fallback: on the plate above the UPS module, height to be verified.
- The depth of the jack body (X 192, Z 24): it passes 1.55 mm beside the UPS module, and no check
  covers it.
- The place of the chip on the GY-302 module (18.5 × 13.5 × 2.3 mm,
  [controls.md](controls.md#light-sensor)), before its window is drilled, and the height of its pin header and wires.
- The thickness of the EVA gasket once tightened, on the speaker and on the radiator (assumed to
  be 1.5 mm): it sets the grille and the screws.
- The speaker basket: 84 mm in its STEP file, for a 77.2 mm cutout in the datasheet. The two do not
  agree.
- The strips free of pins under the UPS module, X 126.5 to 137.5 and 172.5 to 183.5 (assumed): the
  drawer rails stand on them. To be checked on the board before the drawer is printed.
- The rest position of the speaker cone (taken level with its flange): it sets the gap of the
  grille. The angle of its six holes is not published either.
- The jack of the Amp4: it reaches X 181.71 in the STEP file, 180 in the plan. The plug beside it
  has 1.71 mm less than drawn.
- The height of the D2F once soldered: only 0.14 mm is left with the latest switch.
- The height of the B3F and its cap: it sets the washers under the standby circuit.
- The real depth of the passive radiator, rod included. If it sticks out, a 5 mm ring behind
  the back moves the radiator back.
- The footprint of the AMP Pro if it replaces the Amp4: the middle level leaves 31 mm,
  standoffs included.
- On the AMP Pro: measured on the V3.2 in hand, it has no I2C pull-ups (SDA and SCL float at
  about 1.15 V, header pin 1 at 0 V and not needed), so 2.2 kΩ pull-ups to the RP2040 3V3 are
  fitted; it stays off until /ENABLE is low and the booster high (bench log:
  [header and enable current](bench-log.md#amp-pro-header-voltages-and-enable-current),
  2026-12-19; [pull-ups](bench-log.md#i2c-pull-ups-and-read-errors), 2026-12-20). Still to be measured: the
  value of the /ENABLE pull-up (ohmmeter from pin 8 to pin 2 or 4, amp unpowered), and the
  I2C error rate and rise time on a soldered harness. See
  [audio.md](audio.md#usb-to-i2s-bridge).
- On the AMP Pro wired to the bridge: how its MA12070P gets its clock without MCLK on the
  header, and whether it plays at 9.0 V (9 V minimum in its readme, 12 V in its manual). See
  [audio.md](audio.md#usb-to-i2s-bridge).
- The head of the M2.5 screws that hold the Luckfox, diameter and height (taken as Ø4.5 × 2.5 mm):
  two of them hang over the bridge board and limit its parts to 3.8 mm.
- For the bridge board: the length of the pins above the AMP Pro, the distance from its capacitors
  to its header, and the plug of the USB cable. The whole list is in
  [before ordering the PCB](../../hw/bridge-board/README.md#before-ordering-the-pcb).
- The bore depth of the volume knob.

After measuring, correct [hw/enclosure-a/dims.py](../../hw/enclosure-a/dims.py) (or
`hw/cad/params.py` for a value of the 3D model only), then run:

1. `python3 hw/enclosure-a/plan.py`: redraws the sheets and checks the clearances;
2. `bin/test <worktree> hw_plan hw_cad`: checks the drawings and the 3D model;
3. `bin/build <worktree> --target cad`: writes the STL files again.

## Choices to confirm before printing

| Choice in the model | Consequence | Alternative |
|---|---|---|
| Light sensor under the top at X 136, Y 90, not in the model: no window, no fixing | the top is printed without waiting; the Ø6 mm window is drilled by hand after the test; the fixing is still to be designed, glued or a separate part | [two other places under the top](#places-for-the-light-sensor) if the test refuses this one, none behind the front panel; or no light sensor |
| USB cable of the bridge: no route; the socket faces the front, under the [bridge board](../../hw/bridge-board/README.md#place-and-clearances) | `a-drawer` is not printed before the choice | three options, none checked: (1) a notch in the plate and a short loop outside: cable visible, one more opening; (2) wires soldered on the USB-A pads under the board: soldering on the Luckfox, port no longer free; (3) Luckfox set back from the plate, with an angled plug: tray 2, the plate opening and the access to the RJ45 to be redrawn |
| Rear UPS nuts loose under tray 1 | hard to hold while the screw is tightened | captive nuts or inserts in the rails, to be designed |
| EVA gasket, 10 × 3 mm strip, under the speaker and the radiator | its tightened thickness sets the grille and the screws | another gasket: `GASKET`, the grille and the screws to be checked again |
| Grille face 11.5 mm in front of the panel (flange 3, gap 6.5, bars 2) | visible relief, needed by the cone at full travel | none without moving the speaker back |
| Top held by six countersunk screws | visible from above | hidden fixing, to be designed |
| Chamber back glued and screwed | airtight, not removable | screws on a foam gasket: removable, may leak |
| Top closes the chamber | its seal is broken and laid again to reach the ribbon | longer ribbon, or a separate ceiling for the chamber (new shape) |
| Drawer and plate in one piece | stiff, no extra screws; printed again as a whole if a connector moves | plate screwed to the trays |
| Ribbon unplugged before the drawer comes out | the top comes off first | longer ribbon, folded behind the screen: room to be verified |
| 0.60 mm under the pressed snooze bar | less than the 1 mm rule, between a moving part and the top it comes down on | higher bar |

## Enclosures B and C

Same boards, other shape; no layout drawing so far.

- **B · Bar**, 250 × 125 × 90 mm, stereo. 7.9″ 400×1280 DSI screen in landscape: needs the
  Lyra or an RK3566. Two 45 mm full-range drivers behind fabric, central passive radiator,
  battery in the base. The UI must be designed for a 3.2:1 ratio.
- **C · Cube**, 125 × 130 × 125 mm, mono 360°. 4″ screen tilted 11°, 2.5″ speaker facing down
  onto a diffuser cone, grille on four sides, about 0.5 L. Rotating ring for volume, the
  trickiest part to print.

## Places for the light sensor

**Place 1 is retained** ([D-41](../DECISIONS.md#d-41--light-sensor-under-the-top-behind-the-snooze-bar-2026-12-22-decided)):
window centred on X 136, Y 90, behind the snooze bar, left of the knob. It has the most room around
the module. The other two places are the fallback, if the test below refuses place 1.

**The top is printed without waiting.** The model cuts no window: the Ø6 mm hole is drilled by hand,
once the place of the chip on the module is measured and the test passed. At the three places the top
of the model is a plain 3 mm plate, with no post or rib over the module, and the hole stays outside
the chamber and its seal. If the test refuses place 1, the hole is drilled at another place, after the
same test there.

The top is already on for the test, so it comes off again to be drilled: six screws, then the wires of
the controls. The ribbon stays plugged: it runs from the screen to the Luckfox and is not tied to the
top. The seal of the top is made to be removed, and is laid again each time. Drill on the
bench, from the outside, with a piece of wood against the underside, and brush the chips off before the
top goes back. Never drill in place: the amp is right below places 1 and 2, the Luckfox below place 3,
and the chips would fall on them.

The places were searched for a GY-302 module, 18.5 × 13.5 × 2.3 mm, flat against the wall in both
directions, behind a Ø6 mm window at its centre, at 1 mm at least from every part of the model.

**Front panel: none.** The search covers the electronics side, X 118 to 205, every 1 mm in X and 0.5 to
1.5 mm in Z. The glass and its frame leave no strip wide enough above and beside the screen, and the
[screen tail](#screen-tail) takes the strip below it.

**Under the top: three places.** The clearances count 12.5 mm behind the module for the pin header and
the wires. This height is assumed: it covers a header and a soldered wire, not a straight female
connector. The wires themselves, the fixing and the exact place of the chip are not modelled.

| Place, X, Y of the window | Smallest clearance | Next to it on the top | Defects |
|---|---|---|---|
| **1, retained**: 136, 90, behind the snooze bar, left of the knob | 7.8 mm (partition) | snooze bar 39 mm in front, knob 21 mm to the right | visible from above; a hand on the snooze bar passes over it |
| 2: 134, 104, rear left | 2.8 mm (partition) | snooze bar 53 mm in front, knob 25 mm away | nearest to the wall: a shelf or a headboard shades it most; farthest from the hands |
| 3: 190, 69, front right (module turned by 90°) | 2.8 mm (side wall) | knob 10 mm away, 17 mm tall | the knob hides a large part of the sky on one side; the hand on the knob covers it |

What the top changes, compared with the front panel:

- The ceiling light reaches the sensor directly, and the screen is never in its view. Its glow only
  comes back from the ceiling or the wall.
- The snooze bar is 6 mm above the top, pressed or not: from place 1 it hides less than 10° above the
  horizon. The knob, 17 mm tall, hides more, up to 60° on one side at place 3.
- A hand on the bar or on the knob shades the sensor for a moment. The app must not switch to the
  night clock on a short dark reading.
- A shelf above, a book or a cloth laid on the top hides it for good: the clock would then stay in
  night mode.
- The window looks up: it needs a clear cover against dust and liquids.
- The sensor is fitted with the snooze circuit and the knob, on the same part: no wire goes to the
  front shell.

Test before drilling, during the dry fit, with the top on and the module on wires. The bare module sees
more light than it will under the top, so hold it against the underside of a 3 mm printed offcut, its
chip centred under a Ø6 mm hole, and hold both level just above place 1, facing up. Note the lux in the
dark room, with the screen off, then on the night clock, then on a bright screen; then with the
bedside lamp and the ceiling light. The threshold of the night clock must stay between the three dark
readings and the two lit ones. If a dark reading with the bright screen passes the lamp reading, the
place is refused: run the test again at place 2 or 3.
