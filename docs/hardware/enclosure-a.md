# Enclosure A · Bedside

244.5 mm wide, 142 mm high without its plinth, about 152 mm deep; mono, 4″ square screen. Speaker on
the left, screen on the right, as on the original Radio, in a rounded body whose front leans back 9°
to be read from the pillow. With its plinth, its feet and the volume knob it stands 162.4 mm
high.

Scale drawings: "Enclosure A" sheets of the [concept page](../concept/index.html), drawn by
[hw/enclosure-a/plan.py](../../hw/enclosure-a/plan.py). The dimensions of each bought part are in
[cpu-display.md](cpu-display.md), [audio.md](audio.md), [power.md](power.md) and
[controls.md](controls.md). The 3D model of the printed parts is in `hw/cad/`.

## Coordinate system

Millimetres. X goes from left to right seen from the front, Y from front to back, Z up. The origin is
on the plane where the gasket of the speaker sits, which leans back 9°: `Y = tan(9°) · Z`. The visible
front is 8 mm in front of that plane. The body goes from X -14.5 to 230 and from Z -9 to 133; the
plinth ends at Z -13, the feet at Z -18, the knob at Z 144.4.

Positions of bought parts are in [dims.py](../../hw/enclosure-a/dims.py), those of printed parts in
[params.py](../../hw/cad/params.py). When this page and those files differ, the files are right.

## Layout

| Zone | Place | Content |
|---|---|---|
| Speaker | front left, centre X 56, Z 62 | on its gasket, behind a printed ring, Ø104 outside and Ø81 inside, held by 6 magnets; the cone is visible |
| Chamber | left, X up to the partition at 109 to 112 | 1.31 L gross, 1.11 L net once the envelope of the speaker is taken out (0.20 L, an upper bound read on its STEP file) |
| Passive radiator | on the chamber back, centre X 56, Z 60 | faces the rear cap |
| Screen | front right, centre X 159.5, Z 62 | 84 mm glass in the face, 74 mm window |
| Electronics | right of the partition, on the drawer | from the bottom: UPS module, tray 1 with the amp, bridge board on the header of the amp, tray 2 with the Luckfox. Without a battery: [another drawer](#the-radio-without-a-battery) |
| Top | in the body | snooze pad (148, 52), volume knob (148, 102) in its dish, standby (179, 102) with its flush printed cap, light hole (117, 102), as (X, Y) |
| Rear | cap from Y 125 | grille of 283 holes, 16 cm², in front of the radiator; niche X 126 to 201 around the jack and the ports; the switch is behind the cap, X 216.5, Z 58 |

The rear cap comes off by hand: four pegs hold it, the edge of the niche is the finger grip. Behind it
are the four screws of the drawer. The drawer leaves by the rear in one straight move of 110 mm. It is
first pulled out by 56 mm, where the screen ribbon and the wires are unplugged.

With the cap on, the 12.6 V jack and the RJ45 stay within reach. Two things do not:

- **The switch of the UPS module** is on the drawer plate, behind the closed part of the cap, on the
  right seen from the front. It cuts the battery and is rarely used: take the cap off to reach it.
- **The rear USB-A port is closed off** by the drawer plate: its pads feed the bridge board, and the
  Luckfox has [no second one](cpu-display.md#audio-output). The connector stays on its board, unused.

Air enters under the plinth, by 5 slots in the floor (about 840 mm²), and leaves at the rear by two
rows of slots in the drawer plate and the niche of the cap (about 690 mm²). Nothing opens on the top,
nor in the chamber. Both rows open entirely into the niche: 420 mm² low, X 129 to 160, and 270 mm²
high.

**The air inlet needs its four feet**: without them the plinth lies on the table and closes it. The
feet drawn, Ø20.6 × 5 mm, leave 915 mm² around the edge of the openings of the plinth. Under 4.6 mm of
height, less air would pass there than through the slots.

## Clearances read by plan.py

`python3 hw/enclosure-a/plan.py` prints them and fails under 1 mm.

| Between | Clearance (mm) |
|---|---|
| Screen clamp / UPS module, plate of its cells included | 1.16 |
| Cells of the UPS module / amp tray | 7.00 |
| [Plate of the cells](#plate-of-the-cells) / amp tray | 5.20 |
| Screws of that plate / amp tray | 3.50 |
| Slit of the UPS module / slit of that plate, in the drawer plate | 19.40 |
| Tall parts of the UPS module / drawer plate | 2.60 |
| Rear edge of the UPS module, past the plate / wall of the niche | 3.90 |
| Header of the AMP Pro, pins down / plate of the cells | 6.20 |
| Tallest part of the AMP Pro / Luckfox tray | 3.70 |
| AMP Pro / drawer plate | 4.00 |
| Tall parts of the AMP Pro / bridge board, sideways | 3.00 |
| AMP Pro / RP2040-Zero | 1.00, no margin |
| Bridge board / Luckfox tray | 1.30 |
| Underside of the Luckfox / its tray | 1.04, no margin |
| Luckfox / drawer plate | 2.00 |
| Top of the Luckfox / pins of the encoder | 20.95 |
| Top of the Luckfox / screws of the snooze circuit | 15.90 |
| Volume knob / standby cap | 8.00 |
| Radiator at full travel / magnet of the speaker | 8.41 |
| Radiator at full travel / rear cap | 1.50 |
| Key of the jack / UPS module | 1.00, no margin |
| Plug of the charger / edge of the niche | 3.41 |
| Switch / right wall of the drawer | 2.40 |
| Switch / sockets of the cap pegs | 5.08 |

These gaps are under 1 mm on purpose, where the drawer holds a part: 0.40 mm in height in the slit of the
UPS module; 0.20 mm under and over the plate of the cells in its own slit; 0.40 mm between the lip of tray 1 and the
board of the amp; 0.20 mm around the [flange and the key of the jack](#jack-and-switch).

Surround of the speaker / opening of the ring (Ø81): 1 mm all around with the ring centred, 0.6 mm on one side
at worst, since only its magnets hold it and it has 0.4 mm of play in the face. Not checked by plan.py. This
is for a surround of **Ø79**: the real one fits within it (confirmed by the human, 2026-12-28). Its exact
diameter was not given and is not in the datasheet: about Ø75.4, and about 2.9 mm in front of the
flange, are read on its drawing scaled on the Ø98 flange, which would leave about 2.8 mm, centred. The cone
moves along its axis, so 4 mm out it keeps this distance.

The USB-A and RJ45 ports of the Luckfox stop 0.2 to 0.4 mm in front of the drawer plate. This is not
one of the clearances above. The RJ45 faces its opening, 1 mm larger all around. The USB-A faces a
pocket 0.8 mm deep in the front of the plate, 1.15 mm away: 2.2 mm of plastic stay behind it, and
nothing shows outside. The two ports are 0.88 mm apart, so the RJ45 opening passes 0.12 mm over the
shell of the USB-A: too little to plug anything.

The soldered USB link is measured on the solids too, with the sizes of
[its section](#route-of-the-usb-cable-of-the-bridge):

| Between | Clearance (mm) |
|---|---|
| Solder joints under the USB-A / edges of the slot of tray 2 | 1.25 |
| Solder joints under the USB-A / bridge board | 2.07 |
| USB cable / Luckfox | 1.22 |
| USB cable / tray 2 | 1.25 |
| USB cable / bridge board | 1.30 |
| USB cable / amp | 1.98 |
| USB cable / loop of the screen ribbon | 2.14 |
| Cable tie / bridge board | 2.31 |
| Cable tie / amp | 1.65 |
| USB-C plug / bridge board | 1.76 |
| USB-C plug / drawer | 8.60 |

The first five have little margin and the cable is flexible: its real path is checked on the dry fit.

Plug of the buttons and of the encoder on the bridge board, and its wires, checked on the 3D model, drawer in:

| Between | Clearance (mm) |
|---|---|
| Plug / USB cable | 2.31 |
| Plug / drawer | 5.30 |
| Plug / screen ribbon | 13.50 |
| Wires / Luckfox | 2.03 |
| Wires / drawer | 3.00 |
| Wires / screws of the snooze circuit, the circuit itself | 3.08 / 4.49 |
| Wires / screen ribbon | 5.47 |
| Wires / body | 8.70 |

They hold for the wires on [their path](#wires-of-the-buttons-and-of-the-encoder), not elsewhere: further left,
they come under the screws of the snooze circuit.

Standby cap, feet and way out of the amp, checked on the 3D model:

| Between | Clearance (mm) |
|---|---|
| Standby cap / body, all around, at rest and pressed 1 mm | 0.50, on purpose: the cap slides in its hole |
| Standby circuit / body | 1.06 |
| Plug and cable of the ordered standby board / body, the nearest part | 4.79 |
| Plug of the ordered snooze board / its right switch, frame of the stop, pad pressed | 1.75 / 1.80 / 3.45 |
| Cable of the ordered snooze board / rear edge, front edge of its slot | 1.19 / 1.50 |
| Standby switch / body | 2.14 |
| Feet / screw heads of the plinth, edges of the plinth | 1.30 / 1.04 |
| Amp and bridge board, plugged together, on their way out of the drawer | 1.00, amp / drawer |

The way out is a movement of the hand, not a position: it may go under 1 mm. The check fails under
0.7 mm, where the error of the print could close it, and when it finds nothing near the way.

Fuse holder and wires of the amp, checked on the 3D model:

| Between | Clearance (mm) |
|---|---|
| Fuse holder / UPS module | 1.05, at the collar |
| Fuse holder / body | 1.02 |
| Fuse holder / drawer, its floor apart | 1.50 |
| Fuse holder / jack | 11.06 |
| Fuse holder / amp | 23.13 |
| Wires of the amp / screen clamp | 1.21, sleeve included |
| Wires of the amp / plate of the cells | 1.45 |
| Wires of the amp / standoffs of that plate | 1.57 |
| Wires of the amp / loose spacer of the amp | 1.65 |
| Wires of the amp / screws of that plate | 1.74 |
| Wires of the amp / amp | 2.25 |
| Wires of the amp / jack | 2.85 |
| Wires of the amp / body | 4.25 |
| Front half of the holder, on its way out to change the fuse | free over 60 mm |

The wires are flexible: their gaps hold for the drawn route, checked on the dry fit.

`bin/test <worktree> hw_cad` checks the solids too: no part inside another, 1 mm around the bought
parts, screw lengths, walls, room for the tools. It follows the screen ribbon with the drawer in and
at the position where it is plugged, and that the cap covers no slot of the drawer plate. It follows
the soldered USB cable of the bridge, from its joints to its plug. It presses the standby cap to the end
of its travel, takes the amp out of the drawer with the bridge board on its header and the two supply
wires laid along the left wall, and compares the air that passes between the feet with the slots of
the floor. It keeps the room of the wires of the buttons and of the encoder, checks that their plug is outside
the body with the drawer out, and that they reach it. On that way out the bridge board passes under
the heads of the three screws of the Luckfox, and a fourth one would stop it. The two screws of the plate of the
cells and the wire that crosses over it are taken away first. The UPS module leaves with the amp in place, the plate
of its cells first: 4.9 mm forward out of its slit, its front edge raised by about 1.5 mm, then forward. The
12.6 V jack is pushed, pulled and turned in its pocket, and its key slides out only once the module and the
plate are away. The check does not see the other wires, the other plugged connectors, the barrel jack of the amp, nor the
strength of the prints.

## Wiring

- 5 V and I2C gauge: from the 2×4 connector of the UPS module to the Luckfox pins. SCL and SDA share their two
  pins with the light sensor: [the joint](#wires-of-the-light-sensor).
- Amp: battery output of the module to its green terminal, two AWG 22 wires, a 3.15 A fuse on the plus:
  [their route](#wires-and-fuse-of-the-amp).
- Luckfox to amp, through the USB to I2S bridge (D-30): four wires (5 V, D-, D+, ground) soldered
  under the USB-A port of the Luckfox, then the USB-C plug of the RP2040-Zero of the
  [bridge board](../../hw/bridge-board/README.md), which takes its power from it. The board plugs onto the
  40-pin header of the amp and carries I2S, I2C with its pull-ups, the booster, /ENABLE and /MUTE lines. The
  bench uses wires instead: [audio.md](audio.md#usb-to-i2s-bridge). No 5 V between the bridge and the amp,
  and pin 8 (/ENABLE, its pull-up reads 4.2 V) never wired straight to the RP2040. The USB ground and the
  battery ground shared by the amp and the Luckfox close a loop: if a hum shows at idle, note it.
- That USB cable stays inside the drawer. It goes down through a slot of tray 2 and is tied to that
  tray: [its route](#route-of-the-usb-cable-of-the-bridge).
- Screen ribbon (200 mm, 40 pins): up between the screen and the trays, then over the Luckfox tray. It
  takes 143 mm with the drawer in, its two plugged ends of 4 mm included, and 199 mm at the position
  where it is plugged. With the drawer in, the spare 57 mm hangs in a loop between the screen
  and the amp.
- 12.6 V jack and switch of the UPS module: on the drawer plate, on their 15 cm cables. The cable of
  the switch goes back to the module by a 16 × 14 mm opening in the right wall of the drawer.
- Buttons and encoder: one plug on the bridge board, plugged with the drawer **fully out**:
  [their wires](#wires-of-the-buttons-and-of-the-encoder).
- Light sensor: a plug on the line, plugged with the drawer pulled out by 56 mm: [its lead](#wires-of-the-light-sensor).
- **Other wires between the body and the drawer** (speaker, Wi-Fi antenna): each
  needs its path with the drawer in, plus 60 mm free, to be plugged with the drawer pulled out by
  56 mm. Glue or tie them beyond these 60 mm, and keep the spare length above the Luckfox or beside
  the trays. Their paths are not modelled.
- Wi-Fi antenna (IPEX): glued against the right wall, its last 60 mm left free.
- Speaker: its two wires are the only thing that crosses the chamber, by a Ø5 hole sealed afterwards.
  They go to the **speaker output of the AMP Pro**, on the lower tray: the same green 6-pin screw terminal
  as its supply, pins 3 to 6 (manual V1.2). It starts 6.8 mm from the front edge of the amp, on its left
  edge (measured on the part, 2026-12-27). The amp leaves with the drawer, so the wires must reach the
  terminal with the drawer pulled out by 56 mm. If the hand cannot reach it there, a two-pin connector on a
  lead from the amp comes back to the rear opening.

The temperature inside at full power is to be measured on the assembled radio.

## Wires of the buttons and of the encoder

Six wires end in one 1×6 plug, on header J2 of the
[bridge board](../../hw/bridge-board/README.md#j2-buttons-and-encoder): its order, its GND mark and the
signals are in [controls.md](controls.md#pins). The header stands on the board, pins up, in front of tray 2,
on the right.

The plug goes in and out **with the drawer fully out**: it is then 30 mm behind the body. At 56 mm, where the
ribbon and the speaker are plugged, it is still inside, behind the Luckfox, out of reach.

| Wire | Soldered on | Straight line at most, drawer 112 mm out (mm) | Cut at (cm) |
|---|---|---|---|
| Encoder A, B, click, GND | encoder | 92 | 25 |
| Snooze | snooze circuit; plugged on the ordered board | 154 | 25 |
| Standby | standby circuit; plugged on the ordered board | 86 | 25 |
| GND bridges, encoder to standby and to snooze | in the top | | 10 each |

Six equal wires are the simplest: trim them at the top, once the plug has been tried with the drawer out.

**Path**: from the plug straight up in front of tray 2, then to the rear above the Luckfox, **right of the
snooze circuit**, X 184 to 200, and about 8 mm above the Luckfox. The model keeps this room free, up to Z 108.5
and Y 108.
- Tie the six wires together, and fix the bundle under the top so that it comes down at X 190, not
  under the snooze circuit: its four screw heads hang there, and a wire could be pinched. The cable of the ordered
  snooze board comes down through its slot, X 166 to 173, Y 46 to 52: take it straight to the right from there,
  halfway between the two right heads.
- The spare length stays in that room, in a flat loop. Not in front of the plug, not on the ribbon, not on the
  top edge of the right wall of the drawer.
- Keep them right of the USB cable of the bridge, away from the speaker wires.

Nothing here has been tried on the parts: look at the path through the rear opening at the first closing,
before the rear cap goes on.

## Wires of the light sensor

Four wires of 26 to 28 AWG, on the pads printed VCC, GND, SCL and SDA. ADDR has none: it is
[tied to GND on the board](#wire-from-addr-to-gnd).

**On the board**: the wires come from the bare back, their stripped ends go through the holes and are soldered on
the **chip side**, then cut at 0.8 mm at most over the bare board. The roof of the slot stops at 1.0 mm there, just
under the top of the regulator.
- The right lip covers 1.4 mm of the board from its long edge, and the pad of VCC starts 0.7 mm from this edge:
  a joint on the back would lie on the lip. The bare wire of VCC leans to the middle of the board as it leaves
  its hole; its insulation starts there. About 0.3 mm is left to the lip, 0 at worst with the 0.3 mm of
  the photos.
- No lip is cut. If the VCC wire rubs, shave 0.3 mm off the inner edge of the right lip, over the first 5 mm behind
  the front stop: nothing more, this lip is a rail only 1.5 mm thick.

### Wire from ADDR to GND

Why: [Light sensor](controls.md#light-sensor). An insulated wire, on the chip side, flat on the board:

```
   rear        regulator and small parts
               ADDR   .-----------------.
   the wire      |                      |        about 3 mm from the pin edge
   pins        ADDR   SDA    SCL       GND   VCC
   front stop  =================================
```

| | Value | From |
|---|---|---|
| Between the two pins | 7.62 mm | three pitches of 2.54 |
| Length of the wire along this path | 10.5 mm, plus the two ends that enter the holes | 7.62 + 2 × 1.45, from the row of the pins, 1.2 mm from the edge, to the axis of the wire, 2.65: `LIGHT_BOARD`, `LIGHT_ADDR` |
| Free band behind the joints of SDA and SCL, up to the regulator | 2.05 to 3.5 mm from the pin edge, 1.15 mm wide once the 0.3 mm of the photo are taken off | `LIGHT_BOARD` |
| Height under the roof as printed, over the bare board | 1.0 mm for a board of 1.6 mm, **to be measured** | `LIGHT_SEAT` |
| **Largest wire, insulation included, and largest joint** | **0.8 mm**, 0.2 mm is left under the roof | `LIGHT_ADDR`, checked by `hw/cad` |

- **Which wire**: solid 30 AWG for wire wrapping is 0.51 mm over its insulation ([McMaster-Carr
  3113N6](https://www.mcmaster.com/product/3113N6/), read 2026-12-31). The 26 to 28 AWG of the leads, Ø1.5 mm
  taken, does **not** pass.
- The row of the pins is read on photos, within 0.3 mm: the wire may touch the joints of SDA and SCL, so its insulation
  stays whole there. It goes behind them, never over them.
- **Check with a caliper**, whatever the thickness of the bare board: from the bare back to the top of the wire and of
  each joint, **2.4 mm at most**. That is the slot as drawn, 2.6 mm, less 0.2: if the printed one is lower, count from
  its measured height.
- The whole way in counts: the board slides from the rear, and the wire goes under all the roof. The sanded strip,
  X 117.7 to 121.7, covers the way of the regulator, not that of the wire.
- The tape on the chip is 8 mm behind: the wire does not touch it.
- **Nothing stands out of the back at ADDR.** On this side the board does not lie on a lip of 1.5 mm but on the wall
  of the chamber, solid up to X 112: it covers 1.9 mm of the board, and about 0.2 mm of the hole of ADDR.
  Solder the end from above, cut it flush below. At GND, the wire shares the pad with the lead, which comes from
  below.

If it jams, on the printed body, in this order: flatten the joints with a file; take a thinner wire;
last, sand the roof by 0.2 mm, the same depth as for the regulator, on a wider strip: X 111 to 121.7, from the rear
to Y 91. The lips and the wall of the chamber are not cut.

### Path of the lead

**Path**: under the board, below the right rail, then to the right, taped under the flat of the knob dish (X 128
to 138, Y 90 to 100), before the encoder. From there it drops to its plug above the Luckfox. It passes neither
above the screen nor along the speaker wires. The model keeps the room X 122 to 183, Y 76 to 94, Z 97 to 112
free for the plug and the slack.

**Not in the model**, to be looked at during the dry fit: the four wires taped under the top, the single wires on
the back of the board, the 80 mm tail, the wires of the gauge at the Y. The lead pulled out is compared with
the body, the encoder and the knob (1.04 mm at least), not with the drawer nor with what it carries: watch
that it catches nothing there while the drawer slides.

**Room shared with the wires of the buttons**: the housing on the Luckfox and its wires stand up to Z 98.4, in the
room of these wires, which starts at Z 96. Above the housing they keep 9.1 mm of height, Z 99.4 to 108.5, instead of
12.5. Their room is drawn 1 mm around the housing: this gap is a choice of the drawing, not a result.

| Branch | From, to | Length (mm) |
|---|---|---|
| Lead of the sensor | its board to the plug, about 15 mm of it before the tape | 150 |
| Tail | the plug to the housing on the Luckfox | 80 |
| Gauge: SCL, SDA, and GND if it has its own (**to be checked**) | the 2×4 connector of the UPS module to the joints on the tail, 30, 40 and 50 mm from the housing on the Luckfox | its own wires, cut there |

The lead takes 78 mm drawer home and 123 mm with the drawer pulled out by 56 mm, by square corners. The plug is then
11 mm behind the body.

**Plug**: Dupont contacts, a male (sensor) and a female (Luckfox) 1×4 housing, in the order of the sensor
board: **VCC, GND, SCL, SDA**, both marked with a dot of paint on the VCC side. Plugged back to front it puts VCC
on SDA and GND on SCL: no 5 V is there and no supply is reversed, so it does not work but should break nothing.

**On the Luckfox**: one 1×5 female housing on the column of the header along the edge of the board, from the corner next
to the USB-C.

| Printed on the Luckfox | Wire |
|---|---|
| 3V3 | VCC of the sensor |
| GPIO1_A0 (I2C2_SCL) | SCL of the sensor **and** of the gauge |
| GPIO1_A1 (I2C2_SDA) | SDA of the sensor **and** of the gauge |
| GPIO1_B0 | empty |
| GND | GND of the sensor; that of the gauge, if it has its own, joins it on the tail |

- This column is on the header where GPIO1_A0 and GPIO1_A1 are printed: the other header of the board also has a
  column along an edge. A dot of paint marks the 3V3 end of the housing too: turned round, it puts VCC of the sensor on
  the GND pin and its GND on 3V3.
- The gauge is already wired to this column. Everything off and the 2×4 connector unplugged, mark its wires, then take
  their contacts off before the housing goes on. Tape each free end at once: no loose contact stays next to 5V.
- The Y is made of one joint per wire of the gauge, SCL, SDA, and GND if it has its own: strip 5 mm of the tail 30 mm
  from the housing, wrap the wire of the gauge around, solder, one heat-shrink sleeve each, the joints 10 mm apart. No
  contact takes two wires: one alone is easier to crimp. The sleeves go on the wires of the tail **before** the
  contacts of the second end are crimped: no sleeve passes a contact.
- If that GND wire is the only one between the module and the Luckfox, it also carries the return of the 5 V: it does
  not go on the thin tail, and its place is to be settled first.
- The **5V** pins of the other column are 2.54 mm from 3V3 and SCL. Before the first power-up, with an ohmmeter
  and nothing powered, one probe on the plug of the sensor, the other on the **solder joint of the pin under the
  Luckfox**, which proves the row of the housing: VCC to 3V3, GND to GND, SCL to GPIO1_A0, SDA to GPIO1_A1 beep;
  VCC to 5V, VCC to GND, SCL to 5V, SDA to 5V do not. The joints are out of reach once the Luckfox is on its three
  screws: do it before, or take the board off again.
- Then, powered and without the sensor: +3.3 V between VCC (red) and GND (black) of the plug. 5 V or a negative
  value: the housing is on the wrong column or turned round, the sensor stays unplugged.

Nothing here has been tried on the parts.

## Wires and fuse of the amp

The reasons for the gauge and the fuse, and **the checks with a multimeter before the first power-up**,
are in [power.md](power.md#battery-to-amp).

**Module**: its four vertical XH connectors go **to the front** of the drawer. Facing that edge, they read
5V, BAT, SWITCH, INPUT from left to right (photo of the part in hand, 2026-12-27). SWITCH and
INPUT then fall on the side of the switch and the jack.

**Fuse holder**: in the bay between the module and the right wall of the drawer, lying from front to back,
its axis at X 193.05, from Y 26 to 83. Two cable ties hold its rear tube: one on an adhesive base stuck on
the floor at Y 77, one through two slots of the floor at Y 67.3, which does not depend on the adhesive. The
second one runs in a groove under the floor, with only 1.0 mm of plastic above it: tighten it by hand, no
more.

**Sleeve**: the holder is as near to the module as the bay allows, so 90 mm of the plus wire, its ends
included, are ahead of the fuse. Rubbed through against the minus wire, this length would short the battery
with no fuse to stop it. It gets a [heat-shrink sleeve](bom.md#battery-to-amp), from the housing of the
connector to the mouth of the holder.
- Thread the sleeve on the wire **before** crimping the contact of the holder.
- Shrink it on the bench, never in the drawer: it needs 115 °C all along, the matt PLA softens from 52 °C.
- How much it shortens is not read: cut it 10 mm too long, trim it once shrunk.
- **Each time the drawer is out**, look at it from end to end. Cut, flattened or rubbed through: switch off,
  unplug the lead from BAT, make this wire again.

| Wire | Route | Length used |
|---|---|---|
| Plus, BAT to holder | to the right across the module, under the plate of the cells and **behind** its front right standoff, into the front of the holder | 90 mm |
| Plus, holder to amp, pin 1 | out of the rear of the holder, back to the front above it, to the left **over** the plate of the cells, just behind its two screws, then along the left wall of the drawer, below the board of the amp | 263 mm |
| Minus, BAT to amp, pin 2 | to the left across the module, under the plate and behind its front left standoff, up, then along the left wall | 143 mm |

- Lengths come from the 3D model, 10 mm of ends at each side included, up to the rear end of the green
  terminal, at Y 94. The second wire leaves 37 mm in a lead sold as "about 30 cm". **Measure the lead first.**
- No wire between the cells and their plate, nor under the edge of the plate in its slit.
- The green terminal is on the edge of the amp opposite its header, on the left, the DC jack behind it.
  Pin 1 is next to the jack. The jack and the terminal are never used together.
- The cable of the switch enters the bay above the holder, by its opening in the right wall. It must
  not lie on the collar of the holder.
- **Before touching the fuse, the green terminal or the amp**, in this order: mains adapter unplugged; switch
  of the module off, which also cuts the 5 V of the bridge board; drawer out of the enclosure; then DC volts
  between pins 1 and 2 of the green terminal: **wait for under 1 V**. Steady above 8 V: the switch is not off.
  If the Luckfox or the bridge board is powered by anything else than the module, stop that first.
- **To change the fuse**: do the above. Hold the rear tube, pull the front half off towards the front, change
  the fuse, close it again. No tool, no soldering iron. A fuse that blew has a cause: look for it with steps 6
  to 9 of [the checks](power.md#checks-before-the-first-power-up-on-battery) before fitting another.
- **To take the amp out**: do the above. Take the two screws of the [plate of the cells](#plate-of-the-cells) out and let the
  wire that crosses over it hang in front of the plate: both are in the way. Unscrew pins 1 and 2, lay the two wires along the left wall below the
  board of the amp, tape their ends apart. To put it back: steps 7 to 10 of the same checks.

## Printed parts

First prototype in matt PLA: body and ring in the sand colour, face in matt black, as printed. It is
for the fit and the look only: matt PLA softens between 52 °C (1.8 MPa) and 58 °C (0.45 MPa).
The final material, PETG or ASA, is not chosen.

Every part fits the bed of the printer (Bambu Lab H2D: 325 × 320 mm with one nozzle, 300 mm wide with
two, 325 mm high, [vendor page](https://bambulab.com/es/h2d/tech-specs) read 2026-12-23).
`bin/build <worktree> --target cad` writes the STL files already turned as below. Sizes and volumes
are those of the STL files. Masses are **solid, before infill**: volume × 1.31 g/cm³ (matt PLA,
[data sheet](https://www.additive-x.com/shop/mpattachments/file/viewonline/id/513/product_id/2261)
read 2026-12-24, which also gives the two temperatures). A real print is lighter.

| Part | Size on the bed (mm) | Mass (g) | On the bed | Supports |
|---|---|---|---|---|
| `a-body` | 244.5 × 159.8 × 132.9 | 936 | front | yes, see below |
| `a-face` | 230.5 × 129.8 × 4.0 | 58 | back | the lip over the tail of the screen (55 × 5 mm), hidden |
| `a-rear-cap` | 244.5 × 142.0 × 31.6 | 130 | outer face | none, the rounded edge ends in a 45° facet |
| `a-drawer` | 113.7 × 133.8 × 106.4 | 162 | rear plate | none |
| `a-amp-spacer` | 8.0 × 8.0 × 12.0 | 0.5 | end | none |
| `a-jack-key` | 14.0 × 16.0 × 3.4 | 0.6 | face turned to the front of the drawer | none |
| `a-drawer-mains`, [without a battery](#the-radio-without-a-battery), instead of `a-drawer` and `a-amp-spacer` | 113.7 × 133.8 × 81.0 | 115 | rear plate | none |
| `a-amp-post`, with that drawer | 6.0 × 5.6 × 11.0 | 0.3 | end | none |
| `a-chamber-back` | 123.1 × 138.6 × 9.5 | 34 | rear face | none |
| `a-plinth` | 136.0 × 110.0 × 5.0 | 69 | underside | none |
| `a-speaker-ring` | 104.0 × 104.0 × 6.0 | 23 | back | none, 6.2 mm bridges over the screw heads |
| `a-snooze-pad` | 69.6 × 43.6 × 11.2 | 18 | underside | none, two 7.8 mm bridges |
| `a-snooze-stop` | 70.0 × 46.0 × 8.2 | 19 | underside | none |
| `a-screen-clamp` | 75.0 × 111.4 × 5.8 | 17 | rear face | none |
| `a-standby-cap` | 15.0 × 15.0 × 5.5 | 1 | flange | none |

The slicer gives 145 g and 3 h 26 min for the drawer, 0.6 g and 7 min for the key of its jack, 120 g and 3 h 52 min for the rear cap
(Bambu Studio, H2D, 2026-12-29). **A printed part does not change any more**: one that does not fit is corrected by
hand, or by one of the small loose parts. **The drawer, the rear cap and the speaker ring are the exceptions**,
redrawn. As of 2026-12-30:

- **Drawer**: being printed again. The one of 2026-12-27 holds neither the cells nor the jack: its cells had nothing
  over them, and the jack came out of its clamp when the charger was unplugged. The key of the jack is new, and the one
  of its [test piece](#test-pieces) is the final part; the spacer of the amp is kept.
- **Rear cap**: printed again with its [new edge](#choices-of-the-print), and kept. No position of the bed gave a good
  one with the former edge, a full 14 mm rounding. This print has no notch for the rear edge of the plate of the
  cells: it is [cut by hand](#notch-of-the-printed-rear-cap).
- **Speaker ring**: [redrawn](#choices-of-the-print), to be printed again. The first one tore in front of the screw
  heads.

| Former rear cap, printed | Edge | Joint with the body (seen on the parts, 2026-12-27) |
|---|---|---|
| outer face down | ruined, the filament does not hold on the first layers of the rounding | closed |
| standing, with supports | clean | bent: its top edge stands 0.5 to 1.1 mm off the body, measured without the drawer |

About 1.47 kg in all, solid. The plinth is 4 mm under the lowest point of the body, up to 5 mm
because its top follows the rounded underside.

Supports of the body, read as the surfaces past 45°. Sliced on 2026-12-24 with tree supports at 30°:
511 g of filament.

| Where | Seen once assembled |
|---|---|
| floor of the recess of the face, 231 × 130 mm at 4 mm above the bed | no, under the face |
| edge of the speaker opening, 8 mm above the bed | no, under the ring |
| rounded front edge, first 1.7 mm | **yes** |
| dish of the knob, hole of the standby cap | in part |
| snooze opening, ends in a flat bridge of 22 mm | under the pad |
| two screw bosses at X 176 | no |

The body touches the bed by its rim only, about 12 cm².

Weak points to look at on the first prints: 1.4 mm of wall, three lines, between the opening of the
speaker ring and the pockets of the screw heads; the screen clamp held by 2 mm of thread in the face; the glass kept on its
ledge by its own tape only; the leaves of the snooze pad, preloaded by 0.3 mm, which may creep; 0.8 mm of wall in the
drawer, between each front bore of the UPS module and the front edge of the floor: check that it is whole and that the supplied
head goes up to the cone by itself.

### Bodies without an option

The Snooze button and the light sensor are options, each on its own (D-67). The top of a radio without one is closed there,
as thick as the rest: nothing is drilled nor blanked. Four bodies, **one to print**; every other part is the same for all, and
the standby button and the encoder are in all of them. Each takes either drawer, with a battery or
[without](#the-radio-without-a-battery).

| File | Snooze | Light sensor | Mass, solid (g) |
|---|---|---|---|
| `a-body` | yes | yes | 936 |
| `a-body-no-snooze` | no | yes | 938 |
| `a-body-no-light-sensor` | yes | no | 937 |
| `a-body-no-snooze-no-light-sensor` | no | no | 938 |

What each option left out removes:

| | Without Snooze | Without the light sensor |
|---|---|---|
| In the body | opening of the pad, its rim, four bosses | Ø3.5 hole, the two grooves and their stop |
| Printed parts | `a-snooze-pad`, `a-snooze-stop`, and the [test piece](#test-pieces) of the leaves | none |
| Screws and inserts | 4 M3 × 16, 4 of the 30 inserts | none |
| Bought parts | the snooze circuit: the [ordered board](../../hw/pcb/snooze/README.md) and its cable, or 2 D2F-01F and the 70 × 46 mm strip board | GY-302, its wire from ADDR to GND, its tape, its dot of glue |
| Wires | the Snooze wire, 25 cm, pin 4 of J2 left empty; the GND bridge of 10 cm from the encoder to snooze | the lead with its 1×4 plug; on the tail, VCC and the GND of the sensor. The 1×5 housing on the Luckfox stays, for [the gauge](#wires-of-the-light-sensor) |
| [Assembly](#assembly-order) | step 1: only the two standby [inserts under the top](#inserts-of-the-top); before step 7: no snooze circuit to solder or to plug; step 7: stop after the standby circuit | step 6, and its plug in step 10 |

- The notch of `a-chamber-back` for the slot of the sensor stays in every version: it is the same part.
- The supports under the opening of the pad go with it. Those of the dish of the knob stay.

Prices taken off: [bom.md](bom.md#options).

### Notch of the printed rear cap

The rear edge of the plate of the cells stands out of the drawer by 1.7 mm, in front of the free edge of the left wall
of the niche, the one on the side of the grille. The cap does not close without a notch there. The model draws it; the
cap printed on 2026-12-30 was exported before and takes it by hand:

| Notch | Value, from the model |
|---|---|
| Start | 13.1 mm above the inside bottom of the niche |
| Height | 5.2 mm: the plate and 1.5 mm on each side |
| Depth | 2.2 mm from the free edge of the wall |
| Through | the whole wall, 1.5 mm thick |

**Cut it last, with the drawer and the plate of the cells mounted**: bring the cap to its place, mark the real height of
the plate on the wall, and use the 13.1 mm as a check only. The outline of the plate was read on a photo and its height
follows the assumed thickness of the board of the module. Take the cap away from the radio to cut it: no chips over the
boards.

## Screws and inserts

M3 × 5.7 heat-set inserts in Ø4.0 × 6.7 mm holes, with 2 mm of wall: diameter from the vendor page of
the insert (RS PRO 204-0616), depth from the guide of a printer maker (insert + 1 mm), both read
2026-12-22 and listed in [hw/vendor/README.md](../../hw/vendor/README.md). 30 inserts: 6 speaker,
4 radiator, 6 chamber back, 4 drawer, 4 plinth, 4 snooze, 2 standby. 26 [without Snooze](#bodies-without-an-option).

| Use | Number | Screw | Into |
|---|---|---|---|
| Speaker | 6 | M3 × 10 button head ISO 7380-1, **steel**, [no washer](#screws-of-the-speaker) | insert |
| Radiator on the chamber back | 4 | M3 × 10 ISO 4762, no washer | insert |
| Chamber back | 6 | M3 × 8 countersunk ISO 10642 | insert |
| Drawer plate | 4 | M3 × 8 countersunk ISO 10642 | insert |
| Plinth | 4 | M3 × 8 countersunk ISO 10642 | insert |
| Snooze stop, circuit and pad | 4 | M3 × 16 ISO 4762 | insert |
| Standby circuit | 2 | M3 × 6 ISO 4762 | insert |
| Screen clamp | 4 | M3 × 8 ISO 4762 | the plastic of the face, Ø2.5 hole |
| UPS module, front edge | 2 | nylon screw supplied with the module, thread Ø2.8, **cut to 10 mm**, or M3 × 8 or 10 countersunk | from below the floor, through the board, into the front standoffs |
| Plate of the cells | 2 | the same screw, cut to 10 mm too | from above, into the same standoffs |
| Amp, rear left | 1 | M2.5 × 20 ISO 4762 and nut | from above, the nut in the slot of its support |
| Amp, front left | 1 | M2.5 × 20 ISO 4762 and nut | from above, through the loose `a-amp-spacer`, the nut in the groove under tray 1 |
| Luckfox, front left and both rear holes | 3 | M2.5 × 14 and nut | **from below, before the amp goes in**, the nut on the board; crosses 10.1 mm: tray 3, standoff 3.5, board 1.6, nut 2 |

- **UPS module**: its rear edge slides into a slit of the drawer plate, 2.0 mm high for a board taken at
  1.6 mm. Its two rear holes get no screw. The two front holes of the floor are slotted by ±0.6 mm from
  front to back. No nut: each screw goes into a standoff of the [plate of the cells](#plate-of-the-cells).
  - **Which screws**: the supplied ones are 15 mm long, head included, measured by the human on 2026-12-30. One at each
    end of a standoff, they meet: the bottom one enters by 12.1 mm and the top one by 11.5 mm, 23.6 for a standoff of 20.
    Two ways out, for the four screws:
    - **the supplied ones cut to 10 mm**, head included, with a cutter or side cutters, the end deburred. They
      enter by 7.1 mm below and 6.5 mm above, 6.4 mm stay between their ends. 8 to 11 mm does as well;
    - or **M3 countersunk screws of 8 or 10 mm**, head included, nylon rather than steel, under the condition below.
      ISO 10642 ones enter by at least 4.4 or 6.4 mm below and 4.3 or 6.3 mm above.
  - **How far they enter**: 2.0 mm of floor stay between the bore of the head and the board, and the board is 1.6 mm
    thick. A bottom screw enters by its length less 2.9 mm with the supplied head of Ø5.4, which sits 0.7 mm up in the
    countersink, and less 3.6 mm at most with a head of Ø6.72. A top one enters by its length less the height of its
    head and the 1.8 mm of the plate, and 0.4 mm less until it is tight if the plate stands on the cells.
  - **Head**: the supplied one is Ø5.4 (measured on 2026-12-30) and 1.7 mm high (2026-12-29). The countersink takes Ø6.8. An
    ISO 10642 M3 head is Ø6.72 at most and 1.86 mm high at most
    ([Fabory](https://www.fabory.com/en_GB/hexagon-socket-countersunk-head-screw-iso-10642-steel-plain-010-9-m3x8/p/07400030008)
    for the height, read 2026-12-30): it fits the countersink. Both go up a bore 6.0 mm deep, open from
    below the floor and 6.8 mm wide all along the slot; nothing stands out under the floor. A head of Ø6.72 has only
    0.04 mm per side in this bore, on the drawing: to be tried on the printed part. The bore leaves 0.8 mm of
    plastic to the front edge of the floor and 1.6 mm to its side. Above the plate, the ISO 10642 head takes 0.16 mm of the
    3.50 mm left under the tray of the amp.
  - **Tightening**: by hand, without forcing: the thread of the standoff is nylon, and a steel screw strips it more
    easily. Screwdriver from under the drawer, straight up the bore, the drawer out of the body and laid on its side.
  - **A drawer printed before 2026-12-31 has to be drilled**: its two bores were closed, but for a slit of 6.8 × 1.2 mm, and
    no head goes in. The cone is right, behind the slit. All from below, by hand or at low speed:
    1. Take the module out first, with its plate and its standoffs: the drill comes up right under its board. No chips over
       the boards.
    2. Pilot hole of 4 mm in the middle of the slit, then 7 mm. Both stop **7 mm deep, tip included**: tape on the drill.
       The 2.0 mm of floor that hold the cone stay whole. Do not go deeper.
    3. 1.3 mm of plastic is left in front and 1.5 mm on the side, with the drill well centred.
    4. Try the screw: its head goes up to the cone by itself.

    In a drilled drawer, use the supplied screws only, cut: they keep the ±0.6 mm of the slot. A bought head of Ø6.72 may
    catch on the lip of 0.1 mm left at this depth. A drill of 6.5 mm does for the heads of Ø5.4 only.
  - **A bought M3 is tried in the bare board first**, the module off: the holes are Ø2.9 and an M3 thread is Ø2.874 to 2.980
    (class 6g, [AmesWeb](https://amesweb.info/Screws/metric-external-thread-dimensions-chart.aspx) after
    ASME B1.13M, read 2026-12-29), when the supplied ones are Ø2.8. It is good for the bottom only if it drops through by
    itself. It is not screwed through the board, and the holes of the board are not drilled. If it does not pass, cut
    the supplied ones.
  - **Steel joins nothing**: under the board, both front holes stand in a ring of bare laminate of about Ø6, without
    pad nor track (read on a photo of the part, 2026-12-30). The head of the bottom screw is in the plastic of the floor, its end in a
    nylon standoff; the top one touches only the plate and that standoff. The two do not touch each other. The plus
    wire of the amp passes behind the top heads: with its insulation cut there it would touch an isolated screw. The
    top face of the board around the holes and its inner layers are not checked.
- **Amp**: three supports, two screws. The rear right corner sits on its seat under a lip, without a screw:
  its hole is out of reach once the bridge board is on. The front right corner has nothing, the opening for
  the header is there. The front spacer is loose, because a fixed one would stop the amp on its way in.
- **Luckfox**: three screws of its four, heads under tray 2, right above the amp and the bridge board.
  - They go in first, in the empty drawer: with the amp in, neither a hand nor a driver reaches them. A thin tape
    or a drop of glue holds each head until the nuts are on: tray 1 is 28.5 mm below, an angled key fits there, not a straight
    driver.
  - **The front right hole (X 192.5, Y 72.5) stays empty.** The bridge board slides under it with the amp, and
    its lying capacitor, 6 mm high at most, would hit a head by 1.2 mm, 1.4 mm with the amp lifted; a nut by
    0.7 and 0.9 mm. Once this capacitor is measured, the fourth screw may come back if it is at most 3.6 mm
    high under a head, 4.1 mm under a nut.
  - **0.8 mm is left under the rear right head while the amp slides**, lifted by 0.2 mm, instead of the 1 mm kept
    everywhere else; 1.0 mm under the two left heads. It is a passage made by hand, not a place where two parts
    stay; the 1 mm is back once the amp is down. Tape or glue below the head takes from it.
  - **Never an M2.5 × 14 from above with the amp in place**: its tip would come 5.9 mm below tray 2, among the
    joints of the bridge board and the tall parts of the amp.
  - Other way, if the screws do not hold from below: three M2.5 nuts glued under tray 2 before the amp goes in,
    and at the end M2.5 × 10 from above, or × 14 cut to 10. The front right hole stays empty there too.
  - **Try the front left nut on the bare Luckfox first**, a screw through the hole. The small connector on its right
    is 2.63 mm from the axis (Luckfox STEP file) and 3.3 mm high; a nut 5 mm across flats needs up to 2.89 mm to
    turn. If it does not go down to the board, do this hole the other way: nut glued under tray 2, M2.5 × 10 from
    above, whose head (2.25 mm from the axis) passes. The two rear holes have at least 3.37 mm.

- The speaker screws are in steel and go in without a washer: [Screws of the speaker](#screws-of-the-speaker).
- Radiator: 5.5 mm of screw in the hole with the 1.5 mm assumed for a tightened gasket, 4.0 mm if it
  stays at 3 mm, 7.0 mm without gasket (7.29 mm for the longest screw); its holes are 7.5 mm deep.
- Gaskets are cut from a 10 × 3 mm EVA strip. The flange of the radiator is 104 mm square over a
  Ø98 mm opening: only 3 mm of it is flat in the middle of each side, cut the strip there.
- The clamp taps the face only: a thread in the wall and in the face at once can hold a gap open
  between them.

### Inserts of the top

Six inserts are set from below, under the top: four for snooze, two for standby, these two alone without Snooze.
The floor of the body is in the way of an iron. Bare body: the heights are given by `hw_cad`, over a tool of Ø6;
the last line is the edge of the body, Y 125, less the Y of the holes:

| | Snooze | Standby |
|---|---|---|
| From the floor to the mouth of the insert hole | 127.6 to 129.3 mm | 123.7 and 126.0 mm |
| From the floor to the screw heads, circuit in place | 114.0 mm at least | 119.1 mm at least |
| From the rear opening to the hole | 55.5 and 90.5 mm | 21 and 35.1 mm |

**An iron does not stand upright there**: the shortest whose size was found is 155 mm long with its tip ([Pinecil
V2](https://pine64.org/documentation/Pinecil/Further_information/Specifications/), read 2026-12-31), without its
cable. No maker's page was found for a bent tip nor for another way in.

**Not tried.** No sure way is known. To be tried in this order, on a printed scrap first: a boss of Ø8.6 at least
with a blind hole of Ø4.0 × 6.7, in the same plastic, under a board held 124 mm above it. One boss per trial.
Before any heat, try the iron **cold** in the empty body: does it reach the six holes without touching a wall?

1. **Iron lying flat.** The body is upside down, its top on a cloth: the holes look up and the insert stands in its hole.
   Before that, screw the insert on an M3 × 16, a nut locked against it, the end of the screw level with the end of the
   insert: the hole is only 1 mm deeper. The iron comes in level through the rear opening and lies on the **head
   of the screw**, 13 mm above the boss at the end of the push. Hold the screw upright with pliers and push gently,
   until the nut touches the boss.
2. **Screw heated outside.** The same screw, nut and insert, held in pliers, heated by the iron outside the body, then
   brought in and pushed at once. It cools on the way: likely too cold for the two front holes.
3. **Glue**, if the first two fail: an epoxy around a cold insert, in a hole opened until it goes in by hand. Keep it
   out of the thread.

- **Burns**: the screw, the nut and the pliers get as hot as the iron, and stay so for a while. Air the room.
- Each time: let it cool completely, hold the screw while undoing the nut, then take the screw out. Good if the insert
  is straight and level, the boss not split, and it does not turn with a tightened screw.
- The heat and the time are not known: note them on the scrap. A steel screw is slower than the insert
  alone. PLA softens from 52 °C: the barrel of the iron stays away from the walls.
- For the two left snooze holes, X 117.5, come from their right: a boss of the drawer stands behind them.
- Do these six **first**, in the empty body. Start with the two of standby, the nearest to the rear opening.

**Key for their screws**: a 2.5 mm hexagon key, bent, its long arm up. ISO 2936 gives 58.5 mm for the normal one and
87.5 mm for the long one ([fasten.it](https://fasten.it/en/Norms/Norm/DIN%20ISO%202936), read 2026-12-31): both
pass. The extra long one, 114.5 mm, does not pass under the snooze screws. A straight driver passes up to about 110 mm,
handle included.

### Screws of the speaker

Six M3 × 10 button head screws ISO 7380-1, in steel, **without a washer**. The pocket of the ring is
1.95 mm deep over the flange and the head takes 1.65 mm of it: a 0.5 mm washer lifts the ring off the
flange, and a Ø7 one does not fit in the Ø7 pocket, 0.4 mm off the axis of the screw. The model draws
all that stands on the flange under the ring, and `hw_cad` asks for 0.2 mm around it, not the usual
1 mm: the largest head leaves 0.25 mm on the side of its pocket and 0.30 mm above.

**How deep they go.** The hole is 6.7 mm deep, with 1.3 mm of plastic behind it. A screw that touches
its bottom no longer presses the flange, and can push that plastic out. An M3 × 10 screw is 9.71 to
10.29 mm long, and at least 2.5 mm of it (five threads) must be in the hole: a choice of the
project, no source gives a minimum.

| Tightened gasket | Screw in the hole | With the length tolerance |
|---|---|---|
| 3.0 mm, not pressed | 4.0 mm | 3.71 mm at least |
| 1.5 mm, assumed | 5.5 mm | 5.21 to 5.79 mm |
| 1.0 mm, flange flush with the wall around it | 6.0 mm | 6.29 mm at most, 0.41 mm from the bottom |
| 0.3 mm | 6.7 mm: **at the bottom** | the longest screw is there from 0.59 mm |

The check covers 1.0 to 3.0 mm. Nothing in the parts stops the gasket at 1.0 mm: **stop there by hand**.
Before the face is on, look at the front of the flange and the wall of the body around it. With the
gasket at 1.5 mm the flange stands 0.5 mm in front; it must never go below. Flush, 6.0 mm of screw is
in the hole, whatever the thickness of the flange and of the gasket. Any lower, the ring rests on the
wall instead of the flange.

Before the speaker goes in, turn each screw by hand, alone, into the insert where it will be
mounted: it must go down until at most 3.7 mm is left under its head. If it stops earlier, plastic
pushed by the insert fills the hole: clear it, do not force. Keep each screw with its hole: a short
one does not prove the hole deep enough for a longer one.

**What the head bears on.** The hole of the flange is Ø4.3 ([datasheet](audio.md)) and the smallest
head Ø5.4: 0.55 mm of width all around when the screw is centred, 8.4 mm² at most. Off centre, one side
bears on less, down to nothing if the screw touches the edge of its hole: turn the six screws in
loosely, centre the speaker, then tighten in a star, a little at a time. That this width holds the
speaker in the long run is not proven.

**Steel or stainless.** The heads hold the ring by its magnets. Try each screw on one of them before
mounting it, and compare with a screw known to be steel (8.8 or 10.9 marked on its head or its bag):

- plain, black or zinc-plated steel pulls as hard as the known screw: good. Hanging from the magnet
  is not enough, so light a screw may hang in stainless too;
- stainless (A2, A4) barely sticks or not at all: it will not hold the ring. A light pull does not
  make it steel, stainless takes a little magnetism when it is shaped cold.

The colour proves nothing: there is black stainless, and zinc-plated steel is as bright as stainless.
A2-70 or A4-70 on the bag means stainless; 8.8 or 10.9 means steel.

Heads (Ø5.4 to 5.7, 1.65 mm at most) and lengths: table of a fastener vendor, read 2026-12-31, in
[hw/vendor/README.md](../../hw/vendor/README.md).

## Plate of the cells

The three cells are in series: one that leaves its contacts cuts the whole radio at once, without any warning
from the module. Its holder has a wall at each end and nothing above. On 2026-12-28 the middle cell came
out on the table; whether it left alone is not known, so the cells are held as if it had.

They are held by **the acrylic plate supplied with the module**, which bears on the three cells: tried by the human,
2026-12-29. No foam, no strap, no printed part of its own.

| Part | Size (mm), measured by the human, 2026-12-29 |
|---|---|
| Acrylic plate | 1.8 thick; taken as wide and as long as the board, 60 × 107.5, read on a photo, **to be measured** |
| Its holes | plain, not countersunk: the heads of the screws stand out above, 1.7 at most for the supplied ones |
| Four nylon standoffs, female at both ends | 20 long, 5.34 across the flats; an M3 screw goes in |
| Nylon screws, countersunk head | thread Ø2.8, head 1.7 high; head Ø5.4, 15 long, head included (2026-12-30): [too long as supplied](#screws-and-inserts) |

**In the drawer**, the two front standoffs only. The two rear ones would stand inside the rear plate of the drawer,
which starts at 122 mm: they are taken off. The rear edge of the plate goes into a slit of the rear plate, above that of the
board, and stands out of it by 1.7 mm like the board; the rear cap has a
[notch](#notch-of-the-printed-rear-cap) there.

| Height above the floor of the drawer block (mm) | Holder of the cells at 20.0, as the standoffs | Holder at 20.4, as measured on 2026-12-27 |
|---|---|---|
| Plate | 28.6 to 30.4 | 29.0 to 30.8 |
| Plate / tray of the amp | 5.60 | 5.20 |
| Heads of its screws / tray of the amp | 3.90 | 3.50 |

The two readings differ by 0.4 mm, so the plate rests on the cells or on the standoffs. The slit takes both, with 0.20 mm on
each side, and the clearances above are those of the worst case. If the plate stands on the cells, the front screws pull it
down by 0.4 mm at most over the front standoffs: tighten them by hand until the head touches, no more.

- **Why not all four standoffs, as supplied**: no room at the rear, see above. **Why not a printed plate**: the supplied one
  fits. **Why the slit**: held by its front edge alone, the plate would bend and leave the rear of the cells free.
- **Heat**: the plate covers the three cells and leaves their long sides open to the air. Temperature of the middle
  cell: [to be measured](#to-be-measured-on-receipt).
- **Strength of nylon**: the thread of a standoff strips easily. By hand, a short screwdriver, without forcing.

**On the table**, before the drawer: the plate on its four standoffs, as supplied, its four screws in and four
under the board. Two whole screws of 15 mm meet in a standoff there too: one of the two is a cut one. BOOT, on the long edge, and the WARNING LEDs stay reachable and visible: look at it once, the plate covers the
board. It is fitted with the module off, the mains adapter and every lead unplugged from it, never on a running
module. **A cell pushed by a finger does not move.** The two rear standoffs come off just before the module goes in the
drawer.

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
| Fold, reserve taken | 3.17 mm | assumed, kept above the measured value |

The two sources agree on the width (49 and 48 mm) but not on the place: the measured tail is about
3.3 mm further left than the drawn one. Nothing tells which one is right, so the reserve covers both.
The adapter board and its ribbon are drawn centred on the glass; if the connector of the tail follows
the measured place, both sit about 3.3 mm further left, 3.8 mm at most. The place of the connector is
to be measured.

If the tail is found outside the reserve, change `TAIL` in `dims.py` before printing the face and the
clamp.

## Assembly order

For the full radio. What to skip without Snooze or without the light sensor:
[bodies without an option](#bodies-without-an-option).

1. **Body**: the inserts, each from its own side, the six [under the top](#inserts-of-the-top) first.
2. **Radiator** on the chamber back, with its gasket and 4 screws; then the back into the body, with
   sealant and 6 screws.
3. **Speaker** from the front: wadding through its opening, gasket, wires through their hole, then
   sealed, 6 screws, no washer: tried on a magnet first, tightened no further than the flange flush with
   the wall around it ([Screws of the speaker](#screws-of-the-speaker)).
4. **Screen**, on the bench: into the face from the front, the tail passed by hand.
5. **Face** on the body, speaker ring on its magnets. The clamp from the rear opening: two upper
   screws straight, two lower ones with a ball-ended key, 9° off.
6. **Light sensor**, its four wires and [the one from ADDR to GND](#wire-from-addr-to-gnd) soldered and its slot tried
   with the bare board before that ([Places for the light sensor](#places-for-the-light-sensor)): from the rear
   into its two grooves, chip up, pins to the front, up to its stop; a dot of glue at its rear edge, its lead taped under the top.

   Before steps 7 and 8, on the bench: solder [their wires](#wires-of-the-buttons-and-of-the-encoder) on the
   standby and snooze circuits and on the encoder (an ordered board takes a plug, snooze before its stop goes on), and try them on the bridge board.
7. **Standby** cap from below, its flange inside, then its circuit, 2 screws from below; then snooze pad,
   stop and circuit, 4 screws from below: [the circuits and their order](controls.md#the-two-button-circuits).
8. **Encoder** from below, its nut on the floor of the dish, then the knob.
9. **Drawer**, on the bench, in this order:
   - The three M2.5 × 14 of the Luckfox, from below in tray 2: the two left holes and the rear right one, held
     by a thin tape or a drop of glue under the head. The front right hole stays empty, and the front left nut is
     tried on the bare board before: [screws](#screws-and-inserts).
   - The switch, from the rear: its cable first, its nut from inside, the cable through the opening of the
     right wall. It is **off**.
   - The [jack](#jack-and-switch), **from inside**, its plug hole first: its flange goes into the pocket of the rear plate,
     the two flats of its thread level, one up, one down. Then `a-jack-key`, its open end first, slid from the side of the UPS module across the back
     of the flange, to the bottom of its groove. No screw: the UPS module, once in, stands 1 mm from its end.
   - The fuse holder: its adhesive base on the floor, one tie on the base, one through the two slots.
   - The UPS module, its XH connectors to the front. **Before it goes in**: put the cells in, look at the
     WARNING LEDs, press BOOT once ([check 0](power.md#checks-before-the-first-power-up-on-battery)). In the
     drawer, BOOT is under the tray of the amp and out of reach.
   - Take the [plate of the cells](#plate-of-the-cells) and the four standoffs off, nothing plugged on the module. The three
     cells lie at the bottom of their holder.
   - A drawer printed before 2026-12-31 is [drilled first](#screws-and-inserts), the module out.
   - Lower its board on the rails, its front edge slightly raised, push it 5 mm to the rear into the slit of
     the rear plate. Hold a standoff on each front hole of the board, put its screw, [10 mm long at most](#screws-and-inserts), in from below the floor.
     By hand, without forcing.
   - The plate of the cells, once the wires that pass under it are laid, below: its rear edge into its slit, from the
     front, then its two screws, as short, from above into the same standoffs. It bears on the three cells. A cell that rose
     while the module went in may have cut it: check 4 then reads 0 V, and BOOT asks to take the module out again.

   **The first power-up of the amp on battery is done here**, on the table, the drawer outside the
   enclosure: the module, the fuse, the switch and the amp are all in the drawer, and the Luckfox with
   its USB cable is not there yet. If the cable is already laid in the drawer, its Luckfox stays without any
   supply until check 10. Keep
   [the checks with a multimeter](power.md#checks-before-the-first-power-up-on-battery) open beside the
   drawer, their steps 0 to 9 come in this order:
   - Checks 0, 1 and 2, the module out of the drawer for check 0, the [supply
     lead](#wires-and-fuse-of-the-amp) in the hand, plugged nowhere.
   - Tie the fuse holder on its base and through the two slots, lay the two wires on
     [their route](#wires-and-fuse-of-the-amp): first the ones that cross under the plate of the cells, then the plate and
     its two screws, then the one that crosses over it.
   - Checks 3, 4 and 5: the lead goes on BAT at check 3, not before.
   - Header J2 is on the bridge board by now, its six wires soldered and
     [checked with an ohmmeter](../../hw/bridge-board/README.md#test-before-plugging-the-amp): no short between
     neighbours. The buttons and the encoder, plugged on it on the bench, have answered.
   - Plug the bridge board on the header of the amp, outside the drawer, then check 6: the marking to read is
     under the board of the amp.

   The amp then goes in **with the bridge board already on its header**: tray 2 stops the bridge board
   1.3 mm up, it cannot be plugged or unplugged in the drawer.
   - Put a nut in the slot of the rear left support. Hang the spacer under the front left hole of the amp by
     its screw and its nut, two turns only.
   - Slide the pair in from the front, 0.2 mm above its place, over about 140 mm. The header pins pass
     through the opening of tray 1, open at the front, the nut of the spacer in the groove under that tray,
     the rear right corner under its lip. 0.8 mm at the tightest, under the rear right screw of the Luckfox: go
     slowly. The barrel jack of the amp must not catch the two wires of the left wall.
   - Set it down, put the rear left screw in, tighten it, then the front left one.
   - Checks 7, 8 and 9: the two supply wires go on the green terminal at check 7, the amp gets its first
     voltage at check 9. BOOT is out of reach by then:
     [what to do if the module stays off](power.md#checks-before-the-first-power-up-on-battery). Then switch
     off, and wait for under 1 V between pins 1 and 2.
   - Check 10, the speaker, waits for step 10 below: its wires come from the body.

   The Luckfox comes last, with its USB cable, the switch still off and the mains adapter unplugged:
   - Solder the cable with the Luckfox upside down, beside the drawer. The board must work on the
     bench before it goes in: under the drawer plate, the joints are out of reach.
   - Lower the cable through the open front of the slot of tray 2, plug it into the RP2040-Zero while
     holding the bridge board, then lay the Luckfox on its three screws and put the three nuts on it. No screw
     goes in from above.
   - Tie the cable to tray 2 last, without pulling on the joints.
   - The supply wires may have been pushed: look at the sleeve, pull on the two wires at the terminal. With
     the 2×4 connector of the UPS module still free and no other USB cable or supply on the Luckfox, so that the
     bridge board gets nothing, switch on: +9 to +12.6 V, red probe on pin 1, black on pin 2. Any other
     reading: switch off, fuse out, checks 7 to 9 again.
   - **Not before [the bench protocol](../../src/bridge/README.md#supplies-in-any-order) of the bridge has
     passed**: from the next step on, the switch turns on the amp and the bridge board together, and only the
     firmware then protects the amp ([why](power.md#battery-to-amp)). The protocol reads the header pins: run it
     on the table, before the pair goes in the drawer.
   - Switch off, wait for under 1 V between pins 1 and 2, then plug the wires of the Luckfox on the 2×4
     connector. It is reached from the front, on the right of the module, between the floor and tray 1, with
     the amp in place.
   - **From this moment, never a PoE network cable nor a powered USB-C cable on the Luckfox again**, the bench
     habits included: the UPS module feeds it, and two 5 V sources would push into each other. An
     ordinary network cable, from a port without PoE, stays allowed. To go back to one of them, first
     switch off and unplug the 2×4 connector.

   **To take the bridge board out**, mains adapter unplugged, switch of the UPS module off, the drawer out of
   the enclosure:
   - Cut the tie, hold the bridge board and pull the USB-C plug forward out of the RP2040-Zero. The cable
     stays soldered to the Luckfox: keep it out of the way of the amp.
   - DC volts between pins 1 and 2 of the green terminal: **wait for under 1 V**. Unscrew the supply and
     speaker wires from the terminal, lay the supply wires along the left wall, their ends taped apart, then
     take the rear left screw of the amp out and loosen the front left one by two turns: its spacer leaves
     with the amp.
   - Take the two screws of the [plate of the cells](#plate-of-the-cells) out, from the front, and let the wire that crosses
     over it hang in front: both are on the way of the amp.
   - The Luckfox and its three screws stay. Lift the amp 0.2 mm, no more: the lip holds it, and 0.8 mm is left
     under the rear right screw. Slide it forward over about 140 mm, the bridge board on it.
   - Unplug the bridge board from the header, outside the drawer.
   - To put the pair back: checks 7 to 9 once it is screwed down, before the USB-C plug goes in.

   **To take the UPS module out**, for its BOOT button or its cells, mains adapter unplugged, switch off:
   - Fuse out, then unplug BAT first, then the 2×4 connector and the other XH leads. Lay the wire that crosses
     over the plate of the cells aside, and the cable of the switch.
   - Take the two screws of the [plate](#plate-of-the-cells) out, from above, and pull the plate out to the front. From here,
     nothing holds the cells. Lay the wires that crossed under it aside.
   - Take its two front screws out, from below, and the two standoffs with them. Slide it 5 mm forward out of the slit, raise its front edge by about
     1.5 mm, then pull it out to the front. The amp stays in place, with its screws.
   - It goes back as in the list above, then the checks of power.md start again at step 3.
10. **Plug the ribbon and the wires, then close the drawer.** The ribbon is already on the adapter of
    the screen.
    - The drawer behind the body, on a support at its height, **fully out**, mains adapter unplugged, switch
      off. Plug the buttons and the encoder on the bridge board, the GND mark on the side of the USB cable. A finger
      under the board holds it: only its header on the amp does. Lay the wires on
      [their path](#wires-of-the-buttons-and-of-the-encoder).
    - Slide the drawer in and stop **56 mm before the end**. The ribbon connector of the Luckfox then
      sits in the rear opening: 14 of its 21 mm are past the edge of the body, with 20 mm free above.
    - Mains adapter unplugged, switch off, DC volts between pins 1 and 2 of the green terminal: under 1 V.
      Only then screw the speaker wires on their two terminals, never on the two marked "+" and "−", without
      moving the supply wires.
    - Plug the ribbon, close its latch, plug the other wires, the lead of the
      [light sensor](#wires-of-the-light-sensor) among them, paint mark on paint mark. The switch stays
      off until the drawer is screwed.
    - Push the drawer home, guiding the ribbon so that its spare length drops between the screen and
      the amp. Then the 4 screws.
    - To remove it: mains adapter unplugged, switch off, rear cap, 4 screws, pull the drawer out by 56 mm and
      no further, the ribbon has 1 mm left. DC volts between pins 1 and 2 of the green terminal: under 1 V.
      Only then unscrew the speaker wires, unplug the ribbon, the light sensor and the rest, and pull it
      out **gently**: the buttons and the encoder are still plugged. Unplug them with the drawer out, a
      finger under the board.
11. Plinth from below, 4 screws, then the feet. Rear cap last: mark and cut its
    [notch](#notch-of-the-printed-rear-cap) first.

The screen and the face come out only once the top controls are out. The tool room was checked with an
**assumed** 80 mm driver; the compartment leaves 114.0 mm at least ([key](#inserts-of-the-top)).

## Printing and dry fit

### Test pieces

There is no STL for them: in the slicer, cut the zone out of the real part and keep its orientation.
Parameters are in `hw/cad/params.py`.

| Test | Zone to cut | Look at | If it fails |
|---|---|---|---|
| Insert hole Ø4.0 | `a-chamber-back`, one radiator boss | insert straight and flush, boss not split, no turning when tightened | `INSERT`, `HOLE_ALLOWANCE` |
| Inserts of the top, set from below: **not tried** | a scrap with bosses of Ø8.6 and blind holes of Ø4.0 × 6.7, under a board 124 mm above | the same, by one of the [three ways](#inserts-of-the-top) | the next way |
| Ø3.4 hole and countersink | `a-drawer`, one corner of the plate | the screw passes freely, its head is flush | `HOLE_ALLOWANCE`, `M3_HEAD` |
| Speaker boss | `a-body`, around one hole of the speaker, first 20 mm above the bed | insert flush, no split | `SPK_BOSS_N`, `INSERT` |
| Leaves of the snooze pad, 0.8 × 4 mm | `a-snooze-pad`, whole | bent 1.5 mm several hundred times: no crack, no set | `TOUCH` |
| Pocket of the glass | `a-face`, whole | the glass goes in, flush, and holds by its tape; a printed corner radius up to about 1.0 mm still lets it in, about 0.7 mm if each side closes by 0.1 mm (computed, not printed) | `GLASS_GAP`, `POCKET` |
| Pocket of an `a-face` printed with rounded corners (1.3 mm) | none: correct the printed part | the glass, whose corners are square, stops on the four corners | open the four corners by about 0.5 mm with a small square file, down to the floor of the pocket; do not touch the sides |
| Pads of the clamp | `a-screen-clamp`, whole | they press the foam only, on the free strips of the module | `PAD_H`, `CLAMP` |
| Peg and magnet | `a-rear-cap`, one peg, and `a-drawer`, one of its sockets | goes in without forcing, magnet flush, the pull is enough | `CAP_PEG`, `MAGNET_SEAT` |
| Luckfox standoff Ø5.2 | `a-drawer`, one standoff with its tray and its piece of plate | wall complete, the M2.5 screw passes, no break when tightened | `LF_STANDOFF`, `M25` |
| **Slide of the jack, before the whole drawer**: validated by the human on 2026-12-30, no figure noted | `a-drawer`, a block 30 × 27 mm around the jack, rear face on the bed, 11 mm high, with a whole `a-jack-key`: 16 min and 5 g in all | the flange goes to the bottom of its pocket, its metal ring through the lip; the key slides in by hand and goes to its end, held there with a finger: in the drawer the UPS module does it; the jack does not turn; the plug of the charger goes home; **a pull of 4 kg on the plug, then twenty plugs and unplugs**: nothing moves, no white line, no crack | `JACK_SEAT`, `JACK_KEY` |
| **12 V jack, before the whole `a-drawer-mains`: not printed yet** | `a-drawer-mains`, a block 31 × 29 mm around the jack, rear face on the bed, 20 mm high: 7.5 g printed solid | the flange goes to the bottom of its pocket; the washer and the nut go on by hand, then with a socket, the body of the jack held from inside; the plug of the 12 V adapter goes in to its end and its grip does not touch the nut; **a pull of 4 kg on the plug, then twenty plugs and unplugs**: the jack neither moves nor turns; the iron reaches the two tags | `JACK_SEAT_MAINS`, `HOLE_ALLOWANCE` |
| UPS rails and both slits | `a-drawer`, the slits with 20 mm of rear plate and of rails | the rear edge of the board enters its slit and lies flat, that of the plate of the cells enters the one above | `UPS_RAILS`, `UPS_SLOT`, `CELL_PLATE` |
| Wall of 1.4 mm at the screw heads of the ring, front over the magnets | `a-speaker-ring`, one pocket of a screw head with 15 mm of ring on each side, printed solid | the wall is closed, no notch on the inner edge; the head goes in without pushing on it; with the magnet in place on its white dot, nothing shows on the front | `RING`, `RING_HEAD`; a grey mark: another coat of white, or the paper instead of the paint |
| Standby cap | `a-standby-cap`, whole, and `a-body`, 30 × 30 mm of the top around its hole | it slides without rubbing and comes back by itself; it is flush; the finger makes the switch click | `STANDBY_CAP` |
| Thread of 2 mm of the clamp | `a-face`, one hole of the clamp with 10 mm around it | the M3 screw cuts its thread and holds at hand torque, after 5 screwings; the front of the face shows nothing | `CLAMP` |

### Print order and dry fit

1. **Test pieces and measurements first.** Every value below is assumed, read on a photo or taken from a
   drawing alone: measure it before printing the part. Once the part is printed, the value can no longer
   change it: it tells where to look when the part does not fit. The [test pieces](#test-pieces) come on top.

   | Before printing | To be measured (value taken) | If it is off |
   |---|---|---|
   | `a-face` | side of the glass (84 mm, 0.3 mm of gap all around) | above 84.2 mm, do not print and give the value: the pocket is 84.6 mm nominal, 84.4 mm if each side closes by 0.1 mm in print (assumed), and the glass may not go in; smaller, its gap shows |
   | | module behind the glass: size (76.4 × 78.5 mm) and offsets from the left and bottom edges of the glass (4.2 and 0.5 mm), read on photos | the module stops on the edge of its window, 0.6 mm around it: the glass is not flush |
   | | [tail](#screen-tail): distance behind the front of the glass (1 mm), left and right ends, fold | the tail is pinched below the glass |
   | `a-screen-clamp` | the same module and tail | the clamp presses the tail or does not sit around the module |
   | | strips of the module free for the pads, read on photos | a pad presses a part of the module |
   | | adapter board: height and place | it touches the edge of the opening of the clamp, 7.5 mm around it |
   | | foam under the pads (1.0 mm, nominal) | thinner, the module is held by the tape alone; thicker, the clamp pushes the glass out |
   | `a-body` | tightened gasket of the speaker (1.5 mm) | speaker and ring stand out or sink by as much |
   | | **diameter of the speaker basket behind its flange**, for an opening of 78.2 mm; angle of the six holes | the speaker does not go in, to be filed; the screws miss their inserts |
   | | same module and tail of the screen as `a-face` | they touch the edge of the window of the body, 1.5 mm around the module |
   | | B3F and D2F: height once soldered; thickness of the boards, ordered or strip board (1.6 mm) | standby cap and snooze pad stand proud, sink or do not click: correct them on `a-standby-cap` and `a-snooze-stop` |
   | | knob: depth of its recess over the encoder nut, and its bore | the knob rubs on its dish or stands high |
   | | light sensor: height of its slot, drawn at 2.6 mm in the first body, sanded by hand to 2.8; 2.95 proposed for the next one, not in the model | the board, 2.62 mm, does not go in its seat |
   | `a-chamber-back` | radiator: its holes (Ø128.7 mm) and its opening (99 mm), from the datasheet: lay the part on them. Nothing else is assumed: any gasket up to 3 mm is covered | the screws miss their inserts, the surround rubs |
   | `a-speaker-ring` | tightened gasket of the speaker (1.5 mm) | the ring stands out more or less than its 2.5 mm, by the difference |
   | | angle of the six holes, once the speaker is screwed down | the screw heads miss their pockets, the ring does not sit flat |
   | | rest position of the cone | 4 mm out, the surround stands more or less in front of the ring, about 0.9 mm from the drawing of the datasheet: harmless, it keeps its distance to the ring |
   | `a-snooze-stop` | D2F: height once soldered (7.0 mm, ±0.3 in its datasheet) | beyond that tolerance: 0.10 mm higher, a switch stays pressed; 0.18 mm lower, the pad stops before the click |
   | `a-snooze-pad` | same D2F height; strength of the flexed leaves, on the test piece | the pad does not come back, or a leaf cracks |
   | `a-standby-cap` | B3F: height once soldered (7.3 mm, datasheet), total travel (1.0 mm, not published) | the cap stands proud or sinks by as much, to be corrected on the cap; a longer travel uses up its 2.00 mm to the case of the switch |
   | `a-plinth` | nothing assumed in its shape. The feet set the air under it: height (5 mm, 4.6 at least), diameter (20.6 mm) | lower, less air than through the slots; wider, they pass the edge, 1.04 mm away |
   | `a-rear-cap` | radiator: depth, height of its surround (1 mm); its tightened gasket (1.5 mm) | the radiator hits the cap: 1.50 mm left at full travel |
   | | thickness of its flange, its real travel | the same 1.50 mm |
   | `a-drawer` | UPS module: thickness of its board (1.6 mm), for a slit of 2.0 mm | above 1.9 mm it does not enter: file the top of the slit |
   | | plate of the cells: its length and its width (107.5 × 60 mm, on a photo), its holes over those of the board | it does not reach its slit, or it touches the screen clamp |
   | | screws bought instead of the supplied nylon ones, whose length and head are measured: they drop through the Ø2.9 holes of the board | cut the supplied ones to 10 mm, do not drill the board |
   | | jack: diameter of the metal ring in front of the flange, 8.2 mm at most; diameter of its thread, 8.2 mm at most for a slot whose end is a round of 8.3 mm; 6.4 to 6.8 mm between its two flats (6.6 measured), both whole up to the flange; what stands behind the thread | the ring does not pass the lip; the key does not go in, or stops before its end; under 6.4 mm the jack turns by more than 6°; the solder tabs touch the key |
   | | connector at the end of the cable of the switch (XH, 5.75 × 7.4 mm, assumed) | it does not pass through the hole or the opening of the wall |
   | | AMP Pro: underside, within 3.5 mm of the axis of its two left holes and of the rear right one | a part or a joint rests on a support |
   | | bridge board: place of its RP2040-Zero; height of its lying capacitor (6 mm at most) and of its rear solder joints (3.8 mm at most) | they touch the amp, tray 2 or the screws of the Luckfox |
   | | bend of the [USB cable](#route-of-the-usb-cable-of-the-bridge) (5 mm) | it rubs on the bridge board or the amp |
   | | ribbon: width, thickness, fold; height of the screw heads of the Luckfox | the ribbon creases; the heads touch the bridge board |

2. **Chamber**: `a-body`, `a-chamber-back`. Close it alone, with the speaker and the radiator, and
   measure the tightened gaskets.
3. Measure the tuning: [Measuring the tuning without a
   microphone](audio.md#measuring-the-tuning-without-a-microphone), with a multimeter, a 10 Ω
   resistor and a sine wave, the amp on the bench. Expected: lower peak near 50 Hz, minimum near
   71 Hz. Correct the leaks and the mass of the radiator before printing the rest.
4. Print the other parts; the drawer last.
5. Fit everything once without glue, sealant or battery, and check:

| Check | Expected (model) |
|---|---|
| Drawer slides in, plate flat on the body | no rubbing over the 110 mm |
| Amp, beside the RP2040-Zero of the bridge board | 1.00 mm, no margin for the print |
| Under the Luckfox | 1.04 mm above its tray |
| Jack behind its key | pulled and pushed as with the plug of the charger, it does not move nor turn; 1.00 mm between the key and the UPS module, no margin for the print |
| UPS module, pushed into the slit of the plate | lies flat on its rails, its two front holes over those of the floor; 3.9 mm between its rear edge and the cap |
| Plate of the cells, module screwed, its cells in, nothing plugged on it | its rear edge enters its slit by hand; it bears on the three cells; the drawer turned over above a cushion, no cell moves |
| Plate of the cells, amp in place | seen from the front with a lamp, 3.5 mm at least between the heads of its screws and the tray of the amp |
| Rear cap on the drawer | its notch, cut by hand on the cap of 2026-12-30, stays clear of the rear edge of the plate of the cells: 1.5 mm aimed at, 1 mm at least; the cap closes without standing off the body |
| Wires on the 2×4 connector of the UPS module | they leave to the front, under the plate of the cells |
| Switch, rear cap off | a finger reaches it, 10 mm between its axis and the wall of the body |
| Drawer stopped 56 mm before the end | the ribbon reaches its connector without pulling, fingers close the latch |
| Plug of the buttons and of the encoder, drawer fully out | goes on with a finger under the bridge board, the wires do not pull |
| Wires of the buttons, drawer in, seen from the rear opening | right of the snooze circuit, above the Luckfox; none under a screw head, none on the edge of the drawer |
| Radiator pushed by hand to 9 mm, both ways | touches nothing, 1.50 mm left to the rear cap |
| Speaker cone pushed out 4 mm, the ring pushed to each side of its play | the surround touches nothing: 1 mm all around with the ring centred, 0.6 mm at worst. It may stand about 0.9 mm in front of the ring, which is harmless |
| Snooze pad pressed at its centre and at both ends | both switches click before the stop |
| Ribbon path, drawer in | no crease, no pull on the connectors, its loop does not touch the amp |
| RJ45 plug through its opening | goes fully in and locks |
| Amp with the bridge board on it, in and out of the drawer, the three screws of the Luckfox in place, no Luckfox | slides over 140 mm without forcing, the header pins pass in the opening of tray 1, nothing rubs under the three heads (0.8 mm at the rear right). The plate of the cells without its screws |
| Barrel jack of the amp, on the same way | touches neither the wires of the left wall nor the wall: up to 5.7 mm may pass the long edge of the board |
| Fuse holder, with its wires | 1.05 mm beside the UPS module, 1.02 mm to the body; its front half pulls off and goes back without touching the module |
| Supply wires of the amp, drawer in and out | they stay below the board of the amp and do not rub on the plate of the cells or the body |
| Standby cap | flush with the lowest edge of its hole, clicks under the finger, comes back |
| Body on its feet, volume knob pushed | stands flat, does not tip |
| USB cable of the bridge, tied, pulled by hand | the joints do not move; the cable touches neither the ribbon nor the amp |
| Bridge board, held by its header alone, cable tied | the cable neither pushes nor lifts the board; the header does not move during a loud sound |

6. Before taking the dry fit apart, with the screen running, do the lux test of the
   [light sensor](#places-for-the-light-sensor). There is still no battery: power the Luckfox from a
   5 V bench supply, on its 5 V and ground pins. A USB-C cable
   [has no room to bend](power.md#ups-module-3s) in front of the board.
   - Unplug the 2×4 connector of the UPS module first: never two 5 V sources at once. Whether the
     module gives 5 V without cells, or accepts 5 V on its output, is not documented.
   - This also removes the I2C pull-ups of the UPS module. Check first that the sensor module
     [has its own](controls.md#light-sensor), to 3.3 V.
   - Before this, with the drawer out, pull the plug of the USB to I2S bridge: the amp has no supply,
     and the bridge must not drive it.

## To be measured on receipt

**Nine gaps are at the minimum, with no margin for the print**: the amp beside the RP2040-Zero, the key of the jack
beside the UPS module, the rails of the drawer beside the
parts under the UPS module (1.00 mm each), the
rear joints of the bridge board under the rear right screw of the Luckfox (1.0 mm, 0.8 mm while the amp slides),
the body beside the fuse holder (1.02 mm), the underside of the Luckfox above its tray and the feet at the
edges of the plinth (1.04 mm each), the UPS module beside the fuse holder (1.05 mm), the standby circuit beside the body (1.06 mm).

- **Screen**: distance of the tail behind the front of the glass (taken as 1 mm); left and right ends
  of its connector; side of the glass (84 mm, from the Luckfox drawing alone); size of the module behind
  it and its offsets from the edges of the glass, read on photos; height and place of the adapter board;
  strips free for the pads of the clamp, read on photos; thickness of the foam under them (1.0 mm,
  nominal); width, thickness and fold of the ribbon (taken as 21, 0.5 and 2 mm).
- **UPS module**: measured on 2026-12-27, sizes in [power.md](power.md#ups-module-3s). Left: thickness of its
  board (1.6 mm taken, slit of 2.0), centring of its holes across its length (the slots of the floor take
  1 mm), place of BAT, BOOT and the 2×4 connector, read on photos to ±0.5 mm, polarity of BAT.
- **Plate of the cells**: its outline and the place of its holes (taken as those of the board); height of the top of the
  cells above the board, 20.4 mm measured on 2026-12-27, 20.0 by the standoffs it rests on; axes of the cells across
  the module (11.4, 30.1 and 48.7 mm from its left edge, read on a photo to ±0.5 mm); temperature of the middle cell, away from its ends, and of the plate above it,
  after an hour of music on battery and at the end of a charge (under 60 °C). **Height a cell must rise to lose its contact**: not published. Everything
  unplugged from the module, meter on BAT in DC volts, a wooden stick under the middle cell, raise it on
  cards slid one by one: the height is that of the cards when the voltage falls.
- **Supply of the amp**: length, insulation (Ø1.9 mm taken, the largest of the contact), gauge and colours of
  the lead; wire that the crimp contacts of the fuse holder take (not published), holder closed on
  its fuse (Ø9 × 57 mm, collar 14 mm taken, from its datasheet); hold of the adhesive base on matt PLA;
  whether the UPS module cuts when the capacitors of the amp charge, 880 µF read on 2026-12-27
  ([inrush](power.md#fuse)); time to fall under
  1 V between pins 1 and 2 once the switch is off; sleeve: whether it slides over the insulation and is tight
  once shrunk (Ø2.7 mm taken over it).
- **Jack and switch**: [the sizes below](#jack-and-switch).
- **AMP Pro**: measured on 2026-12-27, sizes in [audio.md](audio.md#innomaker-hifi-amp-pro). Left: its
  underside around the three supported corners (7 × 7 mm taken as free), the centring of its header along its
  long edge. Its barrel jack passes the left edge: 2 mm taken, 5.7 mm at most before it reaches the body. How far, at
  which height and where along the edge is not measured, so the model does not draw it: it is a dry check, against
  the two wires laid along the left wall.
- **USB cable of the bridge**: jacket Ø4.5 mm and plug 12.8 × 7 × 30 mm at most, measured on 2026-12-27.
  Left: its bend and the height of the joints: [its route](#route-of-the-usb-cable-of-the-bridge).
- **Bridge board**: 30 × 70 mm, measured on 2026-12-27. Left: its height above the amp, the place of the
  RP2040-Zero (±2.5 mm, one hole of the board), the height of its lying capacitor and of its rear joints.
  The list is in [the README of the board](../../hw/bridge-board/README.md#before-ordering-the-pcb).
- **Luckfox**: heads of its M2.5 screws (taken as Ø4.5 × 2.5 mm), one of them hangs over the bridge
  board, two over the amp.
- **Speaker**: basket, 84 mm in its STEP file for a 77.2 mm cutout in its datasheet, which no check can
  settle (the opening of the body is 78.2 mm and can be filed); angle of its six
  holes; rest position of the cone. The surround fits within Ø79, which the ring needs; its exact diameter and its
  height in front of the flange (about 75.4 and 2.9 mm) are only read on the drawing of the datasheet.
- **Radiator**: real depth, height of its surround at rest.
- **Gasket** once tightened, on the speaker and on the radiator (1.5 mm assumed). On the speaker, without
  taking it out: the flange stands in front of the wall around it by the gasket less 1.0 mm.
- **Holes of the speaker inserts**: depth left once the insert is in (6.7 mm drawn), each with its
  own screw alone.
- **Heads of the speaker screws**: Ø5.7 × 1.65 mm at most, the size of ISO 7380-1, which the page
  of the vendor does not state. A flanged head (ISO 7380-2) is wider and does not fit in the pocket.
- **Plug of the buttons and of the encoder**: its housing (14.2 mm long and 5 mm thick taken, TE 926475-6; the
  one in hand may be thicker), the height of its header (2.54 + 6.1 mm taken), the insulation of the wires
  (Ø1.5 mm taken), the room for a finger under the bridge board.
- **Controls**: height of the D2F and B3F once soldered, total travel of the B3F (not published, 1.0 mm
  taken), depth of the recess of the knob over the encoder nut and of its bore.
- **Button circuits**: thickness of the boards, ordered or strip board (1.6 mm taken), length of the 2.5 mm key.
- **Cable of the ordered button boards**, JST SH, not published: bend behind the plug (4 mm straight out of the
  housing, then 8 mm down taken) and insulation of the wires (Ø0.8 mm taken). Two clearances depend on it: 1.19 and
  1.50 mm to the edges of the snooze slot, 4.79 mm from the standby plug and cable to the body. Measure it on a real
  cable before ordering the snooze board, whose slot is cut for it: wires that turn down more than 4.5 mm in front
  of the housing come within 1 mm of the front edge.
- **Feet**: height, 5 mm taken. The [vendor page](bom.md#screws-inserts-and-small-hardware) gives 5 and 6 mm;
  4.6 mm at least. Diameter, 20.6 mm taken, 1.04 mm to the edges of the plinth.
- **Light sensor**: height of the printed slot, thickness of the bare board (1.6 mm taken), which part is the
  tallest, height of the edge capacitor (0.9 mm taken), insulation of its wires (Ø1.5 mm taken), height over the
  [wire from ADDR to GND](#wire-from-addr-to-gnd) (2.4 mm at most from the back), pull-ups
  ([controls.md](controls.md#light-sensor)).
- **Housing of the I2C wires on the Luckfox**: 14.2 mm high taken, that of the plug of the buttons; room of its
  wires above it, 3.6 mm taken. The place of its pins comes from the STEP file of the Luckfox.
- **AMP Pro, electrical**: the V3.2 in hand has no I2C pull-ups (SDA and SCL float at about 1.15 V,
  header pin 1 at 0 V and not needed), so 2.2 kΩ pull-ups to the RP2040 3V3 are fitted; it stays off
  until /ENABLE is low and the booster high (bench log:
  [header and enable current](bench-log.md#amp-pro-header-voltages-and-enable-current), 2026-12-19;
  [pull-ups](bench-log.md#i2c-pull-ups-and-read-errors), 2026-12-20). Still to be measured: the
  /ENABLE pull-up (ohmmeter from pin 8 to pin 2 or 4, amp unpowered), the I2C rise time and an
  i2c-scan run on the hand-soldered bridge board (its firmware counted no I2C failure,
  [bench log](bench-log.md#playback-from-lms-and-change-of-rate), 2026-12-24), how its MA12070P
  gets its clock without MCLK, and whether it plays at 9.0 V (9 V minimum in its readme, 12 V in
  its manual). See [audio.md](audio.md#usb-to-i2s-bridge).

### Jack and switch

Both come with the UPS module, on 15 cm cables; their sizes are not published. Measured on the parts by the human, the
jack on 2026-12-29, the switch on 2026-12-27, unless marked:

| | Jack | Switch |
|---|---|---|
| Hole in the plate | Ø8.4, for its metal ring, whose diameter is **to be measured** (8 mm assumed) | Ø11.7 |
| Behind the flange or the plate | thread 7.86 mm long, 6.6 mm between its two opposite flats, its diameter **to be measured** (8 mm assumed); behind the thread, a smooth part 2 mm long, Ø6.93; **no nut comes with it** | nut 14 mm across flats, taken at 16.2 mm across corners |
| Flange | Ø10.25, 3.20 mm thick | Ø13.7, 16.2 mm reserved |
| In front | the metal ring, 1.11 mm proud of the flange (4.31 mm with it) | 5 mm, assumed, 5.9 mm more to the cap |
| Length behind the plate | 30 mm, assumed, over 80 mm free | 30 mm, assumed, over 80 mm free |

Plug of the charger, same day: grip Ø9.18; metal barrel 10.25 mm long; length of the grip **to be measured**, 30 mm assumed.

- **The jack is held by its flange, between two shoulders of plastic.** It goes in from inside, wires soldered: the flange lies
  in a pocket of the rear plate, behind a lip of 1.0 mm that takes the pull of the plug. `a-jack-key`, slid in
  a groove across the back of the flange, takes the push. It is a fork: a prong lies along each flat of the thread, with 0.15 mm of play, and the jack cannot
  turn by more than 4° for the 6.6 mm measured. Both ways up are the same. Nothing grips the thread and nothing is tightened.
- **The flats must reach the flange**, within the 0.2 mm of play: the slot of the key, 6.9 mm, is narrower than the round
  thread. A photo shows one of them, whole up to the flange. If the other stopped before, the key would not go in;
  the test piece was validated with this key.
- **The key cannot leave**: the UPS module and the plate of its cells stand 1 mm from its end. To change the jack, take the
  module out, then push the key out with a small screwdriver in its nick.
- **The plug loses 0.3 mm at most of its 10.25.** At rest the metal ring stands 0.11 mm out of the lip. A push takes
  the 0.2 mm of play of the jack and the 0.2 of its key: the ring then ends 0.09 to 0.29 mm below the rear face, and
  the grip of the plug bears on the plastic. The human validated the [test piece](#test-pieces) on 2026-12-30.
- **Strength**, for a pull of 40 N (assumed, about 4 kg): 8.6 MPa of bending in the lip, whose layers are parallel to the rear
  face, 2.7 MPa of pressure under the flange. Matt PLA breaks at 53 MPa in bending along its layers, 32 across them (its
  [data sheet](https://www.additive-x.com/shop/mpattachments/file/viewonline/id/513/product_id/2261), read
  2026-12-29). For a push of the same 40 N, half on each lip of the groove of the key: about 10 MPa **across the
  layers** at the foot of its lower wall, 2.4 mm thick over 14 mm, the outward thrust of the 45° slopes counted
  without friction; 2 MPa in the lips, along the layers. The flange bears on 8.8 mm² of each prong, 17.6 in all:
  2.3 MPa, and about 4 MPa of bending in the prongs, along their layers. **Computed by hand, not measured**:
  the human validated the [test piece](#test-pieces) on 2026-12-30, without a force noted. Nor does it prove the stop of
  the key by the UPS module, where a finger held the key: **to be checked on the drawer**.
- **Not kept**: `a-jack-clamp`, the split clamp of 2026-12-27, which gripped the ribs and let go when the plug was pulled; a nut on the
  thread, whose pitch is not known.
- The cables end in a connector taken as an XH housing, 5.75 × 7.4 mm (JST XH datasheet, **to be checked on the
  part**). That of the jack stays inside and passes nowhere. The
  switch passes its own through its hole, then through the 16 × 14 mm opening of the right wall. If one does
  not pass, cut the cable and join it again inside.
- The plug of the charger stands in the open niche of the rear cap, 3.41 mm from its edge.

After measuring, correct [dims.py](../../hw/enclosure-a/dims.py) (or `hw/cad/params.py` for a value of
the 3D model only), then run:

1. `python3 hw/enclosure-a/plan.py`: redraws the sheets and checks the clearances;
2. `bin/test <worktree> hw_plan hw_cad`: checks the drawings and the 3D model;
3. `bin/build <worktree> --target cad`: writes the STL files again.

## Choices of the print

The model draws the first option of each line. Every part of this prototype is printed: the other options are
for another print.

| Choice | Drawn | Other options |
|---|---|---|
| Face on the bed | visible side up, support hidden under a lip | visible side down: finish of the plate, but the ledge of the glass needs supports |
| Length and plugging of the screen ribbon | 200 mm, plugged with the drawer pulled out by 56 mm | 250 mm: the drawer comes almost fully out, but 107 mm of ribbon to store once it is in |

Decided, and in print since 2026-12-24:

- **Body on the bed**: front down, tree supports at 30°, most of them hidden by the face.

Decided on 2026-12-27 from the first prints, and drawn:

- **Rear cap on the bed**: outer face down, without supports. Printed on its side with supports it bends,
  its top edge stands 0.5 to 1.1 mm off the body; rim down, it would stand on its pegs. A full rounding
  hangs over the bed and prints badly: the 14 mm arc stops at 45°, 4.1 mm from the outer face, and a
  straight facet goes on to that face, 8.2 mm from the side. It adds 1.15 mm at most outside, nothing
  inside. The edge on the bed stays visible: set the first layer so that it is not squashed, or deburr it
  lightly. To be confirmed by the print: a clean edge all around above the bed, and the gap at the joint
  with the body, mainly along the top edge, against the 0.5 to 1.1 mm of the former cap.

Drawn on 2026-12-28 from the first print of the speaker ring:

- **Opening of the ring**: Ø81 instead of Ø83. The wall in front of each screw head goes from 0.4 to
  1.4 mm. A wall of one line tore and left a notch on the inner edge. `hw_cad` now fails under
  1.2 mm around these pockets, and under 2.0 mm in front of the magnets.
- **Front of the ring**: flat down to Ø86.8, then a chamfer of 2.9 × 2.4 mm to the opening. The former
  hollow started over the magnets and left 0.7 to 2.0 mm of plastic in front of them, so they showed as
  grey marks. They now have 2.0 mm everywhere, for the same thickness and the same pull. More plastic
  would need a thicker ring, or magnets further from the heads.
- **Print of the ring**: matt white, back on the bed, no supports, three walls, **100 % infill**. A
  sparse infill beside a pocket can change the shade of the front. Wall generator **Arachne**: with the
  classic one, the slicer leaves a hole of 0.6 mm between two single lines in front of each screw head;
  Arachne lays three or four lines there, two wide ones on the first layer. 23 g, 39 min
  (Bambu Studio, 0.20 mm, H2D, read 2026-12-28).
- **Magnets of the ring**: 2.0 mm of white PLA may still let a dark magnet show. Before gluing, put a
  white dot at the bottom of each hole: two thin coats of white paint, or a disc of white paper of
  Ø6 mm, 0.1 mm thick at most. The magnet is 2.0 mm thick in a hole of 2.05 mm. At the
  bottom of it, it is 0.35 mm from the head of its screw: with the paper it stands out by 0.05 mm and keeps 0.25 mm. Neither is tried yet.

Decided (D-47), and drawn:

- **Standby cap** printed, flush with the lowest edge of its hole; the top is curved there, its highest
  edge is 0.38 mm above the cap. It rests on the B3F-4055, its flange keeps it in the body.
- **Rear cap** on 4 pegs, held by 8 magnets Ø6 × 2 facing each other. Vendor pull: about 740 g each, on
  thick steel and in contact ([bom.md](bom.md), read 2026-12-24); magnet to magnet through the prints, to
  be tried on the test piece.
- **Four stick-on feet** Ø20.6 × 5 mm under the plinth.
- **Chamber back** separate, 6 screws and sealant. Printed with the body, it would need a 45° cone that
  takes about 38 cm³ from the chamber and changes its tuning.
- **Switch of the UPS module** behind the closed part of the rear cap, X 216.5, Z 58: more than 80 mm are
  free behind it, and the cap comes off to use it.
- **USB cable of the bridge** soldered under the Luckfox, below.

## Route of the USB cable of the bridge

**Soldered under the Luckfox.** The USB-A port faces the rear, so a cable plugged there would
leave the enclosure. Its four pads are used from below instead, and the plate closes the port.

1. Take a USB cable that ends in USB-C and cut its other end. Solder its four wires (5 V, D-, D+,
   ground) on the pins of the USB-A connector, under the Luckfox. Read the order of the pins on the
   board with a meter, before soldering.
2. The joints and the cable hang in a slot of tray 2, 7 mm wide and open at the front.
3. The cable comes forward under the Luckfox, is tied to tray 2, then goes round the loop of the screen
   ribbon and down in front of the amp and of the bridge board.
4. It ends in the USB-C of the RP2040-Zero, by a normal plug: the bridge can be unplugged, and
   flashed from a computer. Unplug the buttons from J2 first: once flashed, they are the power and
   sleep keys of that computer ([bridge README](../../src/bridge/README.md#buttons-and-encoder)).

- **Tie**: an eyelet beside the slot, in the thickness of tray 2, for a cable tie of 2.5 × 1.3 mm at
  most. The tie takes the pull, not the pads. The pins pass 1.2 to 1.9 mm under the board (STEP of the
  Luckfox), in the 3.5 mm of the standoffs.
- **Plug**: drawn 30 mm long. In front of it the cable turns with a bend radius of 5 mm at its centre. This is
  tight for a Ø4.5 mm jacket: if it does not follow, strip the jacket after the tie.
- **To flash the bridge**: take the drawer out, then pull the plug forward while holding the bridge
  board. Only [its header](../../hw/bridge-board/README.md#nothing-else-holds-the-board) holds it.
- With a powered cable in the USB-C of the Luckfox, the USB-A pads are cut off and the sound stops:
  [cpu-display.md](cpu-display.md#audio-output).

Set aside:

- Angled plug in the niche, loop behind the cap, return through a hole of the plate: a standard cable,
  but a visible plug beside the RJ45 and a second hole.
- Loop fully outside: visible, and it catches.
- Luckfox set back with an angled plug: needs 20 to 30 mm, buries the RJ45, redraws tray 2 and shortens
  the room of the ribbon.
- Another port: there is none, the Luckfox has one USB controller behind a switch.

Measured on the cable in hand, 2026-12-27: jacket Ø4.5 mm; plug within 12.8 × 7 × 30 mm. To be checked on the
dry fit:

- how tight it bends (5 mm taken);
- the joints and the spread wires: the model keeps for them 4.5 mm in width and 8.2 mm under the
  board, between Y 100 and Y 111 (coordinates of the boards);
- the tie: 2.5 × 1.3 mm at most.

## The radio without a battery

A second drawer, `a-drawer-mains`, for the HiFiBerry Amp4 on a 12 V adapter: no battery module, no switch, no
fuse. It goes into any of the [four bodies](#bodies-without-an-option), behind the same rear cap, with the same four screws; its jack, another model, and
its network socket are at the same places. The body, the face, the cap, the plinth and the drawer of the battery version do
not change. Supply, budget and measurements: [power.md](power.md#radio-without-a-battery); parts to buy:
[bom.md](bom.md#radio-without-a-battery).

Printed for it: `a-drawer-mains` and one `a-amp-post`, instead of `a-drawer`, `a-amp-spacer` and `a-jack-key`. The next radio
(D-68) has no Snooze button and keeps the light sensor: its body is `a-body-no-snooze`, without `a-snooze-pad` nor
`a-snooze-stop`. Do not print that body yet: the height of its [slot for the light sensor](#places-for-the-light-sensor)
is still drawn at 2.60 mm, for a board of 2.62 mm, and waits for the measurement of a test piece. The other parts are
those of the [list](#printed-parts).

| From the bottom | Place |
|---|---|
| Lower tray | 3 mm thick, 11 mm above the floor of the boards, two ribs under it, three slots for cable ties |
| Amp4 | 11 mm above that tray, its terminals to the partition, its header to the right wall |
| Bridge board | on the upper header of the amp, its plugs to the front |
| Free room | 60 × 25 × 16 mm under the upper tray, at the rear right of the bridge board |
| Luckfox | on the upper tray, at the height it has in the other drawer |

The right wall has a window of 39 × 27 mm in front of the right edge of the bridge board. With the drawer
out and the amp in place, a USB-C plug enters the board through its front half, and a stick or a finger
reaches BOOT and RUN through its rear half. In the closed radio, nothing of that is within reach, and the
USB plug of the Luckfox comes off before a computer is plugged in: one USB at a time.

**The AMP Pro does not go in this drawer.** Its holes are 4.9 mm further to the left than those of the Amp4, its
terminals and its jack are elsewhere. The same tray would need eight holes, two sets of posts, and posts in the
way of its parts. The AMP Pro without a battery would be a third drawer.

### Screws of that drawer

Every head is on top, every nut is in a hexagonal pocket under its tray, kept by a drop of glue: one hand is
enough.

| Screw | Where | Tool, and clear space around it on the exported mesh |
|---|---|---|
| ISO 4762 M3 × 16, four, with four M3 nuts | amp, through the board, its post and the lower tray | 2.5 mm key. Three heads with the Luckfox in place: 4.0 mm at least around a shaft Ø6. Rear right head with the Luckfox taken off, through the Ø8 hole of the upper tray: 1.0 mm around a shaft Ø6; or the short arm of an L key, which turns by 110° with the Luckfox in place |
| M2.5 × 10, three, with three M2.5 nuts | Luckfox, its front right hole left empty | straight from above, head Ø4.5: 2.2 mm at least |
| Screws of the six ways of the terminals | amp | blade Ø4, straight from above, drawer out: 5.0 mm at least |
| ISO 10642 M3 × 8, four, those of the other drawer | rear plate, behind the cap | straight from behind |

Three posts of the amp belong to the drawer. The front right one is a loose part, `a-amp-post`, glued in its
rim: fixed, it would close the way of the jack, which comes in from the front.

### Jack of that drawer

Same Sky PJ-005A, sizes of its [datasheet](https://www.sameskydevices.com/product/resource/pj-005a.pdf) (rev. 1.09,
read 2027-01-01). It publishes no panel cut-out: the seat is drawn from the sizes of the part.

| | Jack | Seat |
|---|---|---|
| Thread | 5/16″-32, Ø7.94, 5.7 ± 0.2 mm in front of the flange | hole Ø8.2 through a lip of 2.4 mm |
| Flange | round, Ø10.8 ± 0.3 × 2.5 ± 0.2 mm, no flat | pocket Ø11.3 behind the lip |
| Washer, then nut | Ø10.9 × 0.5; 10.8 across corners × 2.0 | outer face of the plate, in the niche of the cap |
| Body and tags | end 15.5 ± 0.5 mm behind the front of the flange | 16.0 mm kept free |

- The lip takes the pull of the plug, the nut takes its push. With the shortest thread, 0.6 mm of it still
  stands out of the nut.
- **Nothing stops the jack turning in its seat**: hold its body with pliers from inside while the nut is
  tightened. The nut is reached with the cap off: the end of a socket of Ø16 (assumed) stops 0.6 mm from the plate,
  nothing closer on its sides.
- PLA creeps under a tight nut, which can then work loose. Once the test of the block is good, a small drop of glue
  across the nut and the end of the thread; no threadlocker before a try on a scrap. After a few weeks, check
  that the nut is still tight.
- The plug goes in to its end, [figures](power.md#adapter). Its grip then stops in front of the nut.
- Print [its block](#test-pieces) first, with the real jack and the real plug.

### Wires of that drawer

Lengths read on the model from one contact to the other, then the length to cut. Colours are a proposal, except
red for plus and black for minus.

| Wire | From | To | On the model | To cut | Wire and colour |
|---|---|---|---|---|---|
| 12 V | tags of the panel jack, soldered and sleeved | supply ways of the amp, bare end or ferrule | 124 mm | 150 mm | AWG 22: red on terminal 1 of the jack, its pin; black on terminal 2, its barrel. Terminal 3 stays free |
| 5 V | 6-pin JST SH plug of the bridge board | female housing 1×3 on pins 2, 4 (5 V) and 6 (GND) of the Luckfox | 95 mm | 120 mm | AWG 28, three red in two contacts, three black in one |
| USB | 4-pin JST SH plug of the bridge board | joints under the USB-A of the Luckfox, [as in the other drawer](#route-of-the-usb-cable-of-the-bridge) | 106 mm | 130 mm | AWG 28: D− white, D+ green, GND black. **5 V is not connected there**: the 6-pin plug brings it |
| Encoder | 5-pin JST SH plug | encoder, under the top | 190 mm | 250 mm | AWG 28: A, GND, B, GND, CLICK |
| Standby | 2-pin JST SH plug | standby circuit | 190 mm | 250 mm | AWG 28: STANDBY, GND |
| Light sensor | female housing 1×5 on the Luckfox | sensor | | | [as in the other drawer](#wires-of-the-light-sensor) |
| Speaker | ways L+ and L− of the amp | flat terminals of the speaker | | 200 mm free beyond the partition | 2 × 0.75 mm² |

- The two 12 V wires lie on the lower tray and are tied through its slots. They leave the terminal to the
  left.
- **Order of the ways of the amp**, from the front of the drawer: R+, R−, L−, L+, minus, plus. Read on the board on
  2027-01-02, as on the photo of HiFiBerry. The wires enter 3.5 mm above the board (measured the same day).
- **The speaker goes on L+ and L−, the middle block, never on the minus of the supply**: both ways are live, each
  at about half the supply at rest. Look at the white marks behind the terminals before wiring. Then, power
  off, an ohmmeter between each speaker wire and GND: no short.
- **The plugs of 4 and 6 pins carry 5 V. Check them with a meter before the Luckfox is connected**:
  cables sold with both plugs on exist with the pins in both orders.
- The housing on pins 2, 4, 6 stands beside that of the sensor: a shift by one pin puts 5 V on GND. Mark pin
  1.
- The Snooze plug of 3 pins stays empty on a radio without that button.

### Assembly of that drawer

1. Nuts in their pockets, a drop of glue on each, the screw in place while it sets.
2. Solder the two 12 V wires on the jack, sleeves on: red on terminal 1, black on terminal 2. The jack from
   inside, its plug hole first, [into its seat](#jack-of-that-drawer); washer and nut from outside, its body held
   with pliers.
3. The loose post in its rim, front right, glued.
4. The amp on its four posts, from above, then its four screws.
5. **The free ends of the 12 V wires first, away from the amp**: adapter plugged in, read 12 V and which one is
   plus with a meter, mark it, unplug the adapter. Only then the wires in their terminal, plus at the rear, tied
   on the tray. **First power-up here**, on the table, without bridge board nor Luckfox: the 5 V of the header
   ([measurements](power.md#what-to-measure-on-the-first-amp4)).
6. The bridge board straight down on the header, its 40 pins engaged; its firmware by the USB-C, amp
   unpowered.
7. The USB wires soldered under the Luckfox, board upside down beside the drawer. The Luckfox on its tray,
   three screws.
8. The USB plug. Then the 5 V plug on the bridge board: [no short](power.md#no-fuse) between its wires, adapter
   plugged in, 5 V read with a meter at the Luckfox end, **adapter unplugged again**, and only then the housing
   on the header.
9. At the body: screen ribbon, encoder, standby, light sensor, speaker wires in their ways, drawer pulled
   out. Then the drawer home and its four screws.

Each board comes out without the others, screws aside: the Luckfox upwards, the bridge board 8 mm up then
forwards under the upper tray, the amp 9 mm up then forwards once the bridge board is off. Only the rear right
screw of the amp asks for the Luckfox to be taken off, or for the short arm of an L key.

### Clearances of that drawer

Measured on the exported mesh of the drawer, `bin/test <worktree> hw_cad` fails under 1 mm.

| Between | mm |
|---|---|
| Bridge board / right wall | 3.0 |
| Luckfox header housings / drawer | 4.3 |
| Room of the bridge board and its plugs, up to 17 mm over the amp / right wall | 3.0 |
| USB wires / drawer | 1.6 |
| 5 V wires / drawer | 6.5 |
| Button wires / drawer | 3.0 |
| Screen ribbon / drawer | 6.7 |
| USB-C plug, 12.8 × 7 mm, 3 mm of play either way along the depth / window | 1.6 |
| Stick Ø5 to BOOT or RUN, from the right / window | 2.5 |
| The same, from the front / drawer | 4.7 |
| End of the socket Ø16 on the nut of the jack / plate, nothing closer on its sides, at least 0.5 asked | 0.6 |
| Free room of 60 × 25 × 16 mm / right wall | 2.0 |
| Loaded drawer / body, all along its way out | 2.7 |

The least distance between any two parts of the loaded drawer is 1.00 mm. The manufacturer's model
of the Amp4 does not cut the drawer, the posts, the bridge board nor the wires.

That model lacks the two output coils and the highest part near the header. The drawer is checked with both, as
measured on the board on 2027-01-02:

- the coils, 10 mm high, at X 141 to 151 and Y 64 to 92 in the coordinates of the boards in `dims.py`: **places scaled
  on the photo** of HiFiBerry, to about 1 mm. Nearest to them: the drawer at 8.9 mm, the heads of the amp screws at
  9.9, the 12 V wires at 10.5, the free room above at 12.6, the bridge board at 18.5;
- the part, 3.33 mm high, its place not noted: a layer of that height stands over the board, except in front of the
  terminals and at the ends of the 40-pin header, where the photo shows no part. 7.7 mm are left between it and the
  bridge board.

### To be measured on the first Amp4

Points 1 to 4 are done, points 5 and 6 are left: **the drawer is not printed before them.**

1. **Ground**, done on 2027-01-01: the ground pins beep with the minus way. To do it again on another board:
   amp unpowered, **the screw of the minus way tightened first**: loose, it makes no contact and nothing
   beeps. A meter on that screw, then on each of the 40 pins of the header: 6, 9, 14, 20, 25, 30, 34 and 39
   must beep, and no other. Eight other pins that beep mean that pin 1 was taken at the wrong place. If none
   beeps with that screw tight, stop: neither the bridge board nor the Luckfox goes on it.
2. Under the board, done on 2027-01-02: no part beside the tails and the socket, as in the model of the maker.
3. Terminals, done on 2027-01-02: [order of the ways](#wires-of-that-drawer), and 3.5 mm from the board to the wire.
4. Output coils behind the terminals, done on 2027-01-02: 10 mm high. Their places stay those of the photo.
5. The jack, once bought: flange, nut across its flats (not published), tags with their wires and sleeves, which
   keep 16 mm behind the front of the flange, then leave straight.
6. Grip of the plug of the adapter, not published: taken as that of the 12.6 V charger, diameter and length.

Then, before the drawer is called final:

- 5 V: voltage and current ([power.md](power.md#what-to-measure-on-the-first-amp4)). It decides whether the free
  room takes a converter.
- Insulation of the AWG 28 wires: Ø1.0 mm taken.
- Head of the M2.5 × 10 screws: Ø4.5 at most.
- Luckfox, front left hole: a part stands 0.4 mm from a head Ø4.5. Try the screw by hand before tightening;
  a smaller head, or that hole left empty, is the way out.

## Enclosures B and C

Same boards, other shape; no layout drawing so far.

- **B · Bar**, 250 × 125 × 90 mm, stereo. 7.9″ 400×1280 DSI screen in landscape: needs the
  Lyra or an RK3566. Two 45 mm full-range drivers behind fabric, central passive radiator,
  battery in the base. The UI must be designed for a 3.2:1 ratio.
- **C · Cube**, 125 × 130 × 125 mm, mono 360°. 4″ screen tilted 11°, 2.5″ speaker facing down
  onto a diffuser cone, grille on four sides, about 0.5 L. Rotating ring for volume, the
  trickiest part to print.

## Places for the light sensor

The GY-302 board slides from the rear into two printed grooves under the top. Its chip looks up through
a Ø3.5 mm hole at (117, 102), 3.25 mm under the surface. The hole is printed in the body
([D-41](../DECISIONS.md#d-41--light-sensor-under-the-top-behind-the-snooze-bar-2026-12-22-decided)
gives the reason for the top).

- On the top it sees the ceiling light directly and never the screen. On the front it would measure
  the screen.
- A hand on the snooze pad or on the knob shades it for a moment: the app must not switch to the
  night clock on one short dark reading.
- A shelf, a book or a cloth above the radio hides it for good.
- **Dust cover**: a piece of clear adhesive tape, about 5 × 5 mm, on the board over the chip, not under the
  top. It is 0.055 mm thick ([bom.md](bom.md)); up to 0.27 mm would stay under the top of the regulator, with a
  bare board of 1.6 mm. A plate does not fit.

**Way round**, sizes of the board in [controls.md](controls.md#light-sensor):

| Chip up | Chip at Y | Off the axis of the hole | Left around the light window |
|---|---|---|---|
| pins to the front, board against its stop | 102.2 | 0.2 mm | 0.36 mm |
| pins to the rear | 97.45 | 4.55 mm | none, the chip is under the solid top |

The 0.36 mm is what is left of the radius of the hole after the offset, the light window (0.4 mm on both axes), half
of the hole allowance and the doubt (0.3 mm of the photo along the board, 0.3 mm and the side play across).

**Slot**: it is 14.1 mm wide and 2.60 mm high in the printed body, and the board is 13.85 mm wide and 2.62 mm thick.
- Side play: 0.12 mm on each side.
- Height: **0.02 mm is missing** on paper, over the regulator. It stands under the flat of the top, at X 118.4 to
  121.1, Y 94.2 to 97.4, between the two lips and clear of the hole: the whole 2.62 mm counts.
- The real slot is **to be measured**. The body prints face down, so its height is drawn in the plane of the
  layers: the width of the line and the shrinkage decide, the layers add only a step of about 0.03 mm (0.20 mm
  layers, assumed). A printed gap is most often smaller than drawn: 2.4 to 2.6 mm is supposed.
- So the bare board is tried first, by hand, without forcing. If it jams, **sand the top of the slot** between the
  lips, body upside down: a strip 4 mm wide, X 117.7 to 121.7, its middle 2.7 mm from the axis of the hole towards
  the volume knob, from Y 93.7 to the rear opening, by 0.2 mm. **2.8 mm is the target by hand**, 0.18 mm over the
  board; under 2.72 mm go on sanding. The wall above keeps at least 2.66 mm.
- This only helps if the regulator is the tallest part. The capacitor on the VCC edge stands at X 122.7 to 123.8,
  outside the strip, over the right lip: 2.5 mm from the back of the board with the 1.6 and 0.9 mm taken, so 0.1 mm
  under the roof as printed. If it is the tallest, or if the bare board is thicker, the board still jams once the strip
  is sanded: stop there and measure both.
- Brush the dust out of the slot and of the hole before the board, with its tape, goes in for good.
- Do not touch the lips nor the front stop, do not widen the hole (the strip crosses its inner rim), and do not
  file the regulator.
- **2.95 mm is for the next body only**: 2.62 mm plus a play of 0.3 mm, rounded up. Proposed, not in the model:
  the printed body would no longer be the drawn one.

`hw_cad` checks the board on this slot: it states the missing 0.02 mm, counts the sanding for the
clearance only, and fails if less than 0.1 mm is left over the board or if the hole misses the chip. No exported part
carries the sanding.

Lux test, in a dark room, screen running: read the sensor with the screen off, with the night clock,
then with a bright screen; then with the bedside lamp, then with the ceiling light. The night threshold
must stay between the three dark readings and the two lit ones. If it cannot, the sensor moves.
