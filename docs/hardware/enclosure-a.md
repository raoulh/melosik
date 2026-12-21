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
0.20 L, upper bound). The depth went from 100 to 125 mm to fit the radiator behind the speaker;
without it, it would go back to 100 mm, sealed at about 0.8 L.

**On the right, the screen and the drawer.** The screen is wedged against the front panel
(centre X 159.5, Z 62). Behind it, a three-level printed drawer slides out the back with its
plate:

| Level | Z (mm) | Part | Footprint X × Y (mm) |
|---|---|---|---|
| Floor | board at 7, top of the cells at 30.1 | 3S UPS module | 125-185 × 27-120 |
| Tray 1 | 36 to 39 | Amp4 on 12 mm standoffs, circuit at 51, top at 66.25 | 124-180 × 54-119 |
| Tray 2 | 70 to 73 | Luckfox on 3.5 mm standoffs, circuit at 76.5, top at 92.25 | 145-195 × 70-120 |
| Top | 117 to 120 | controls, top thinned to 2 mm around the encoder | see [controls.md](controls.md) |

Tray 1 starts at Y 34 and tray 2 at Y 66: the space in front of them lets the screen ribbon
through. The Luckfox's RJ45 sits flush with the back plate.

## Clearances read by plan.py

| Between | Clearance (mm) |
|---|---|
| UPS module / amp tray | 5.90 |
| amp / Luckfox tray | 3.75 |
| underside of the Luckfox / its tray | 1.04 |
| Luckfox / encoder | 15.55 |
| back of the screen / UPS module | 9.20 |
| back of the screen / amp tray (ribbon passage) | 14.79 |
| speaker magnet / radiator wing nut at end of stroke | 5.39 |
| speaker flange / top | 9.60 |
| speaker flange / bottom | 13.60 |
| inner depth at the speaker centre | 109.14 |

The script rejects any clearance under 1 mm. The tightest, under the Luckfox, depends on the
height of its underside components (2.46 mm from the STEP).

## Wiring and assembly

- 5 V and I2C gauge: from the 2×4 connector of the UPS module to the Luckfox pins.
- Amp: battery output of the module to its power terminal.
- Luckfox to amp, through the USB to I2S bridge (D-30): a USB cable from the Luckfox USB-A port
  to the RP2040-Zero, which takes its power from it; then from the RP2040-Zero to the amp
  header, I2S (data, bit clock, word clock), I2C (SDA, SCL), ground and the bridge 3.3 V to
  the booster line (header pin 11), with 2.2 kΩ I2C pull-ups to 3.3 V on the bridge side and a
  jumper from the amp /ENABLE (header pin 8) to ground: without them the AMP-PRO V3.2 stays
  off. No 5 V between the bridge and the amp, and pin 8 never wired straight to the bridge (its
  pull-up reads 4.2 V). One GND wire, short, next to the I2S
  wires: with the USB ground and the battery ground shared by the amp and the board, it closes
  a loop; if a hum shows at idle, note it. Pin table and open points:
  [audio.md](audio.md#usb-to-i2s-bridge). The bridge is not on the drawings
  yet: its place, the USB cable and the wires to the amp are counted when it is laid out.
- Screen ribbon: runs up between the screen and the trays, then over the Luckfox tray. Plan on
  a 150 mm 40-pin ribbon.
- All controls are above the electronics compartment: the chamber is pierced only for the
  speaker wires.
- 12.6 V jack and UPS module switch: on the drawer plate (15 cm cables).
- External Wi-Fi antenna (IPEX): glued against the right wall.
- Chamber back glued, or screwed onto an EVA foam gasket. The speaker is mounted last, from the
  front; its 77 mm cutout lets the wadding through.
- Front shell in one piece with the partition. M3 inserts. Each part fits on a 256 mm print bed.
- Material: PETG or ASA.

## To be measured on receipt

- The screen thickness (taken as 6 mm) and the length of its ribbon.
- The height under the UPS module, and the diameter of the supplied jack and switch.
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
- The bore depth of the volume knob.

After measuring: correct the constants in plan.py, rerun the script, check the clearances.

## Enclosures B and C

Same boards, other shape; no layout drawing so far.

- **B · Bar**, 250 × 125 × 90 mm, stereo. 7.9″ 400×1280 DSI screen in landscape: needs the
  Lyra or an RK3566. Two 45 mm full-range drivers behind fabric, central passive radiator,
  battery in the base. The UI must be designed for a 3.2:1 ratio.
- **C · Cube**, 125 × 130 × 125 mm, mono 360°. 4″ screen tilted 11°, 2.5″ speaker facing down
  onto a diffuser cone, grille on four sides, about 0.5 L. Rotating ring for volume, the
  trickiest part to print.
