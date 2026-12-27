# Bridge board

Board that carries the RP2040-Zero of the [USB to I2S bridge](../../docs/hardware/audio.md#usb-to-i2s-bridge)
and plugs onto the 40-pin header of the Innomaker AMP Pro, in place of the Dupont wires. It
takes its power from the USB of the RP2040-Zero only; the amp keeps its own supply. The buttons and
the encoder of the enclosure plug onto it too, on [J2](#j2-buttons-and-encoder).

The KiCad 10 project is the source: `bridge-board.kicad_pro`, one sheet, with the RP2040-Zero
symbol and footprint in the local libraries `bridge-board.kicad_sym` and `bridge-board.pretty`.
[bridge-board.pdf](bridge-board.pdf) is its export, made again after each change with
`kicad-cli sch export pdf -o bridge-board.pdf bridge-board.kicad_sch`. There is no PCB layout.

The board is built by hand on a prototyping board, from this schematic: no PCB is ordered. The
positions below hold for both. What names KiCad, layers or copper serves only if a PCB is drawn
one day.

**One board is built by hand and works** ([bench log](../../docs/hardware/bench-log.md#2026-12-24),
2026-12-24), the amp supplied first, then USB: the amp answers on I2C and reports no error, and the
sound comes out at 48 and 44.1 kHz with GP8, GP9 and GP11 driven by the firmware. On that board only
R8, R10 and R12 were read with an ohmmeter.

The other values below are computed from the sources listed at the end. No voltage, current or edge
was measured on the board: what is marked "to be measured" still is, and the levels are checked in the
[first power-up](../../src/bridge/README.md#first-power-up-of-the-bridge-board).

**The board in hand is not the outline of the PCB constraints below**: it is a perfboard of 30 × 70 mm, 22 mm
past the header edge of the amp and about 3 mm past each of its short edges (measured on the part, 2026-12-27).
In the frame of [Constraints for the PCB](#constraints-for-the-pcb):

| Point of the board in hand | Place | From |
|---|---|---|
| Outline | X 170 to 200, Y 51 to 121 | measured size and overhangs |
| J1, middle | X 174.0, Y 86 | header 1.5 mm from its edge, measured; about the middle along Y, **assumed** |
| RP2040-Zero | X 179 to 197, Y 90.7 to 114.2 | read on a photo, one hole of the board either way (2.5 mm) |
| Lying capacitor, solder side up | X 182.5 to 194, Y 94 to 102, 6.0 mm high reserved | photo, height **to be measured** |
| Two solder joints under a Luckfox screw | X 190.5 to 193, Y 115.2, 3.8 mm high at most | photo, height **to be measured** |
| J2, not soldered yet | pins at X 183.73 to 196.43, Y 56.79, holes A6 to A1 | hole grid read on the same photo |

The enclosure model has this board, 1.0 mm from the drawer plate at the back and 1.00 mm from the amp under the
RP2040-Zero. It goes in and out of the drawer on the amp, under the rear right screw of the Luckfox. Its lying
capacitor keeps the front right hole of the Luckfox empty, see
[the two zones](#two-zones-under-the-luckfox-screws).

J2 stands in front of tray 2, where nothing is above the board: with its plug it rises 16.7 mm, against 7.3 mm
free under the tray.

## Nets

Header pins use the Raspberry Pi numbering, as printed in the AMP Pro manual.

| Net | RP2040 | RP2040-Zero pin | Header pin | On the way |
|---|---|---|---|---|
| I2S_DATA | GP1 | 2 | 40 | R1 100 Ω, then jumper JP1 |
| I2S_BCLK | GP2 | 3 | 12 | R2 100 Ω |
| I2S_LRCLK | GP3 | 4 | 35 | R3 100 Ω |
| I2C_SDA | GP6 | 7 | 3 | R4 2.2 kΩ to 3V3, then jumper JP2 on the amp side |
| I2C_SCL | GP7 | 8 | 5 | R5 2.2 kΩ to 3V3 |
| AMP_EN, active high | GP8 | 9 | 8 (/ENABLE) | R6 2.2 kΩ to the base of Q1, R7 4.7 kΩ base to GND, collector on pin 8 |
| AMP_MUTE_N | GP9 | 10 | 10 (/MUTE) | R8 1 kΩ, then R9 10 kΩ to GND |
| AMP_ERROR_N | GP10 | 11 | 16 (/ERROR) | R12 2.2 kΩ; the pull-up is on the amp |
| AMP_BOOST | GP11 | 12 | 11 (booster) | R10 1 kΩ, then R11 10 kΩ to GND |
| 3V3 | 3V3 | 21 | not connected | C1 100 nF, C2 10 µF |
| GND | GND | 22 | 6, 9, 14, 20, 25, 30, 34, 39 | all wired |

- **Never connected**: header pins 1, 2, 4 and 17, and the 5V pin (23) of the RP2040-Zero. The
  amp drives 5 V on pins 2 and 4 to power a Raspberry Pi, and pin 23 is the USB VBUS.
- Header pin 24 (GPIO8) goes to the test point TP13 only. The other pins are not connected.
- JP1 and JP2 are normally closed. JP1 open cuts the audio with the clocks running; JP2 open
  cuts SDA from the amp and leaves SDA pulled up on the RP2040 side.
- Test points: TP1 DATA, TP2 BCLK, TP3 LRCLK, TP4 SDA, TP5 SCL, TP6 3V3, TP7 and TP8 GND,
  TP9 pin 8, TP10 pin 10, TP11 pin 11, TP12 pin 16, TP13 pin 24.
- The R4, R6 and R7 named in the bench log are 22 Ω resistors of the **amp**, not these.

### J2, buttons and encoder

Straight 1×6 male header, pins up, on the solder side of the board in hand. The plug on the wires is a
female 1×6 housing. Holes are named as on that board: letter from the front to the back, row from the
right to the left.

| J2 pin | Signal | RP2040-Zero pin | J2 hole | Wire on the board, from |
|---|---|---|---|---|
| 1, wall side | GP14, encoder A | 15 | A1 | W7 |
| 2 | GP15, encoder B | 16 | A2 | V7 |
| 3 | GP26, encoder click | 17 | A3 | U7 |
| 4 | GP27, snooze | 18 | A4 | T7 |
| 5 | GP28, standby | 19 | A5 | S7 |
| 6, USB cable side | GND | 22 | A6 | P7 |

- Every contact closes to GND, on the internal pull-ups of the RP2040: no resistor on the board nor in
  the wiring. GP29 (pin 20, hole R7) stays free.
- **No 3V3 nor 5V on J2**: plugged the wrong way round, the controls do not work and nothing is damaged.
  Mark GND on the board and on the plug.
- **Q7 (3V3) and O7 (5V) are on each side of P7**: a wire one hole off puts a supply on the plug. The
  holes are deduced from the photo and from the pin order of the Waveshare drawing: check each one
  with an ohmmeter against the marking of the module before soldering.
- Six insulated wires of 50 to 60 mm, flat on top of the board, under 6 mm high.
- **Under the board, cut the six joints to 0.7 mm at most**: the USB plug passes 1.76 mm under it.

## Q1: check the pinout of the part

| Part | Pin 1 | Pin 2 | Pin 3 | On this board |
|---|---|---|---|---|
| **2N3904** (chosen) | emitter | base | collector | flat side against the board |
| BC547 | collector | base | emitter | works too, turned round: flat side up |
| 2N2222 | depends on the version | base | depends on the version | read its datasheet first |

The KiCad symbol `Transistor_BJT:2N3904` and the pads of the footprint are numbered 1 E, 2 B,
3 C, like the onsemi datasheet. A PN2222A is E-B-C and a P2N2222A is C-B-E, both sold as
"2N2222". Fitted the wrong way round, the transistor has almost no gain and the amp may stay
disabled.

## Values

Limits used: MA12070P logic inputs, VIH 2 V min and VIL 0.8 V max (Table 6-1); RP2040 outputs,
2.62 V min high and 0.5 V max low, all I/O together 50 mA (Table 646). The RP2040 pads drive
4 mA after reset (Table 346).

### R1 to R3, I2S: 100 Ω

- They limit the current pushed into the amp when USB is there and the amp is off. The input
  of the unpowered amp is taken as a diode to its dead rail, 0.6 V: (3.3 − 0.6) / (100 + 22) =
  22 mA while a line is high, 11 mA on average for a line that is high half of the time, 33 mA for
  the three. With the 2.7 mA each of R8 and R10, the 1.2 mA each of R4 and R5 and the 0.8 to
  1.2 mA of GP8, 42 mA on average: under the 50 mA of the RP2040. With 33 Ω the I2S lines alone
  would reach 74 mA.
- That is an average, not a limit. If the three lines stay high, which a stalled PIO can do for up
  to 1 s before the watchdog of the firmware resets the chip, they take 66 mA alone, about 75 mA
  with the rest. This is an upper bound: the impedance of the outputs is left out.
- They round the edges without slowing the clock: the driver is worth (3.3 − 2.62) / 4 mA =
  170 Ω, plus 100 and 22 Ω, 292 Ω. With 30 pF of load (assumed) the time constant is 9 ns,
  against a BCLK half period of 163 ns at 48 kHz. The firmware takes 44.1 and 48 kHz; at 96 kHz,
  81 ns, it is margin only.
- The hand-built board plays at both rates without an amp error. That does not give the margin.
- **To be measured**: the edges on TP1 to TP3. The input capacitance and the setup and hold
  times of the MA12070P are not published. If an edge takes more than about 40 ns, change the
  firmware, not the resistors: fast slew first, then 8 mA of drive (today slow slew, 4 mA).

### R4 and R5, I2C pull-ups: 2.2 kΩ

- 1.5 mA at 3.3 V, under the 4 mA of the RP2040 pad. The MA12070P datasheet gives 2.2 kΩ for
  400 kHz. A 300 ns rise allows 300 / (0.847 × 2.2 k) = 161 pF of bus.
- The amp has none: SDA and SCL read about 1.15 V with the amp alone.
- On the hand-built board, no I2C failure while the bridge polls the amp, idle or playing
  ([bench log](../../docs/hardware/bench-log.md#playback-from-lms-and-change-of-rate)).

### Q1, R6 and R7, /ENABLE

Pin 8 is pulled up on the amp to a rail that read 4.2 V, above the 3.8 V absolute maximum of an
RP2040 pin. Q1 pulls it to GND and GP8 never sees it. The pull-up value is unknown, so the base
current is chosen for the smallest pull-up Q1 can hold low.

- Worst case, GP8 at 2.62 V and VBE at 0.85 V: (2.62 − 0.85) / 2.2 k − 0.85 / 4.7 k =
  0.80 − 0.18 = **0.62 mA into the base**.
- The datasheet gives VCE(sat) ≤ 0.2 V at IC / IB = 10, so 6.2 mA in the collector at 0.2 V, well
  under the 0.8 V of VIL. That holds a pull-up of **645 Ω or more to 4.2 V**, or 815 Ω or more to
  5.25 V, the highest rail of the amp logic. A usual 4.7 to 100 kΩ pull-up draws 1.1 mA at most.
- The gain is not the limit: at 1 mA it is at least 70 (VCE 1 V), and 1 mA with 0.62 mA of base
  asks for less than 2.
- GP8 gives 0.8 to 1.2 mA. It has no test point: measure it on its leg of R6 or on pin 9 of the
  module. It must never read above 3.6 V.
- Floating, GP8 leaks 1 µA at most: 1 µA × 4.7 k = 5 mV on the base, Q1 off, 50 nA in the
  collector. Even with the internal pull-up of the RP2040 (50 kΩ at least) the base stays at
  0.28 V.
- On the hand-built board Q1 enables the amp, which plays. The level of pin 8 was not read.
- **To be measured**: the current from pin 8 to GND, through an ammeter, amp powered. Above
  6 mA, fit 1 kΩ for R6.

### R8 to R11, /MUTE and booster: 1 kΩ and 10 kΩ

- High: 2.62 × 10 / 11 = 2.38 V in the worst case, 3.0 V nominal, over the 2 V of VIH.
- Floating: 1 µA × 11 k = 11 mV, so the amp is muted and its booster is off.
- The pull-downs are on the amp side of the series resistors, so they also hold the pin when
  the RP2040-Zero is not fitted.
- 2.2 kΩ and 4.7 kΩ, already in hand, do not work here: 2.62 × 4.7 / 6.9 = 1.78 V, under VIH.
  2.2 kΩ with 10 kΩ gives 2.15 V, a possible fallback.
- **To be measured** on pins 10 and 11, ohmmeter to GND, amp unpowered: a pull-down of the amp
  under 4.8 kΩ would bring the high level under 2 V. Then fit 470 Ω or less for R8 or R10.
- **To be measured**: what pin 11 needs. It drives the booster of the amp, not the MA12070P, and
  its threshold is not published. It is only known to start at 3.3 V and to be off at 0 V, and
  the amp plays with GP11 high through R10 and R11: 3.0 V computed, not read.
- Not proven: that header pin 10 reaches the /MUTE pin of the MA12070P on the V3.2. The amp plays
  with GP9 high, which does not show that GP9 low mutes it.

### R12, /ERROR: 2.2 kΩ

- Pin 16 reads 3 V with the amp alone. The RP2040 pins are of the fault-tolerant type: very
  little current flows under 3.63 V, even without supply. If that did not hold, R12 limits the
  current to (3 − 0.6 V) / 2.2 k = 1.1 mA.
- Low: a high-impedance input, so R12 adds nothing to the level.
- The pull-up of the amp makes this line the sign that the amp is supplied: the firmware keeps the
  internal pull-down of the RP2040, 50 to 80 kΩ, and starts nothing while the line reads low.
- That pull-down loads the pull-up of the amp, whose value is unknown. From 3 V, GP10 stays above
  the 2 V of VIH if it is about 22 kΩ or less: 3 × 50 / (50 + 2.2 + 22) = 2.0 V. **To be measured**:
  GP10 with the amp on and the firmware running.
- With an amp off whose dead 3V3 is lifted through R4 and R5, the line should stay near 0.7 V
  (computed), under the 0.8 V of VIL. **To be measured** too.
- On the hand-built board a firmware with the internal pull-up reads the line high, idle and
  playing. It has not been read with the pull-down, and no error was present, so the low level has not
  been seen.

### C1 and C2

100 nF next to pin 21 and 10 µF for the pull-ups and the wiring. The regulator and its own
capacitors are on the RP2040-Zero. The load of this board on 3V3 is 3 mA (R4 and R5 low).

### J2: no resistor

The internal pull-ups are 50 to 80 kΩ (Table 646): 41 to 66 µA in a closed contact, 0.4 mA at most
with the five closed. What that current means for each contact is in
[controls.md](../../docs/hardware/controls.md#pins).

## State of the lines

| State | Pin 8 /ENABLE | Pin 10 /MUTE | Pin 11 booster | I2S, I2C | Amp |
|---|---|---|---|---|---|
| Amp on, bridge without USB | 4.2 V, Q1 off | R9 to GND | R11 to GND | I2S: not driven; R4 and R5 leak 0.52 mA at most each into the dead 3V3 | disabled, muted, booster off |
| Amp on, bridge in reset or in BOOTSEL | 4.2 V, Q1 off | R9 and the RP2040 pull-down | R11 and the RP2040 pull-down | I2S low by the RP2040 pull-downs; SDA and SCL at 3.2 V | disabled, muted, booster off |
| Amp on, firmware before the start | 4.2 V, GP8 low | GP9 low | GP11 low | I2S low; I2C idle at 3.3 V | disabled, muted, booster off |
| Amp on, playing | under 0.2 V | 3.0 V | 3.0 V | running | on |
| USB on, amp off, as the firmware leaves the lines | 0 V | 0 V | 0 V | I2S low; R4 and R5: 1.2 mA each | off; 2.4 mA into the amp |
| USB on, amp off, lines high or running: the scan tool, an older firmware, or for a time after the amp has lost its supply (below) | 0 V | 2.7 mA at most | 2.7 mA at most | 22 mA peak a line, 33 mA on average for the three | off; 42 mA on average into the amp |
| Bridge not plugged | 4.2 V | 0.2 V read | 0 V read | - | disabled, muted, booster off |

- The last row and the 4.2 V of pin 8 were read on the amp alone. The other levels and currents are
  computed, not read on a board.
- An amp that loses its supply gets the clocks for 10 ms more while it plays, 0.67 s at most during
  its start; the booster line falls 0.2 s after them. If the bridge is refusing a rate change
  at that moment: 0.87 s at most for the clocks, 1.14 s for the booster
  ([every case](../../src/bridge/README.md#supply-sequences)).
- **Supply order on the bench: the amp first, then USB. To stop, USB first, then the amp.** Clocks
  running into an amp without supply push about 33 mA on average into it. The resistors keep the
  RP2040 under its limit; nothing published says what an unpowered MA12070P accepts on its inputs.
- The finished radio cannot rely on that order by hand. It relies on the firmware, which holds
  every line low until the amp is seen supplied, and again once it is not
  ([how](../../src/bridge/README.md#is-the-amp-supplied)). **Not yet checked on the board**: until
  [the protocol](../../src/bridge/README.md#supplies-in-any-order) has passed, the bench keeps the order
  and the radio is not used closed.
- The firmware cannot help R4 and R5: they feed 1.2 mA each into an amp that is off for as long as the
  USB is there.
- The dead 3V3 could be fed through R4 and R5 by about 1 mA at 1.15 V at most: too low to start
  the RP2040. **To be measured**: TP6 with the amp on and no USB.
- Start and stop order, from the Linux `merus-amp` driver: booster, then 200 ms, then /ENABLE,
  then 50 ms, then /MUTE released; to stop, the reverse. The I2S clocks run from before the booster
  until /ENABLE is high again.

## Bill of materials

Prices: about €5 in all without the prototyping board nor J2 (estimated); those of J2 are in
[bom.md](../../docs/hardware/bom.md#bridge-board). "Not noted": the
hand-built board exists, but the exact part soldered on it was not recorded.

| Reference | Value | Footprint | Qty | Part | In hand |
|---|---|---|---|---|---|
| U1 | RP2040-Zero | `bridge-board:RP2040-Zero`, on the **underside** | 1 | AYWHP RP2040-Zero, clone of the Waveshare | yes |
| J1 | 2×20 female, 2.54 mm | `PinSocket_2x20_P2.54mm_Vertical`, on the **underside** | 1 | socket, 8.5 mm high (assumed) | yes, not noted |
| Q1 | 2N3904 | `TO-92_W4.0mm_StaggerEven_Horizontal_FlatSideDown` | 1 | onsemi 2N3904 or equal, TO-92 | yes |
| R1, R2, R3 | 100 Ω | `R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal` | 3 | 1/4 W, 1 or 5 % | yes, not noted |
| R4, R5, R6, R12 | 2.2 kΩ | same | 4 | same | yes |
| R7 | 4.7 kΩ | same | 1 | same | yes |
| R8, R10 | 1 kΩ | same | 2 | same | yes |
| R9, R11 | 10 kΩ | same | 2 | same | yes, not noted |
| C1 | 100 nF | `C_Disc_D3.8mm_W2.6mm_P2.50mm` | 1 | KEMET C315C104K5R5TA (X7R), upright | yes, not noted |
| C2 | 10 µF, 25 V | `C_Disc_D5.0mm_W2.5mm_P2.50mm`, mounted **lying** | 1 | KEMET C320C106K3R5TA class (X7R) | yes, not noted |
| J2 | 1×6 male, 2.54 mm, straight | `PinHeader_1x06_P2.54mm_Vertical` | 1 | pin strip cut to 6; plastic 2.54 mm, pins 6.10 mm, as Harwin M20-999 | **to be confirmed** |
| for J2 | 1×6 female housing and 6 crimp contacts, 2.54 mm | - | 1 | as TE 926475-6, 15.24 × 14.2 × 5 mm | **to be confirmed** |
| JP1, JP2 | 1×2, 2.54 mm, right angle | `PinHeader_1x02_P2.54mm_Horizontal` | 2 | pin header and jumper cap | yes, not noted |
| TP1 to TP13 | pad, hole Ø1.0 mm | `TestPoint_THTPad_D2.0mm_Drill1.0mm` | 13 | none, bare pads | - |
| for U1 | male strip, 1 row, 2.54 mm | - | 1 | 23 pins, cut in 9 + 5 + 9; plastic 2.54 mm high, as Harwin M20-999 | yes, not noted |
| for U1 | USB cable that ends in USB-C, other end cut and [soldered under the Luckfox](../../docs/hardware/enclosure-a.md#route-of-the-usb-cable-of-the-bridge) | - | 1 | **to be chosen before U1 is placed**: its plug sets the place of U1 | to buy |

The footprint of C2 only gives its two holes; it draws an upright disc. KiCad has none for a radial
capacitor lying at this pitch: [draw its area by hand](#c2-lies-on-the-board).

## Constraints for the PCB

Positions are in the frame of enclosure A: X from left to right seen from the front, Y from front
to back, Z up. The header edge of the amp is at X 178: "+5" means 5 mm past it. Y and Z are those
of `hw/enclosure-a/dims.py`, before the boards and their drawer are moved together towards the front
(`BLOCK`): in the enclosure as drawn, every Y is 10.9 mm less and every Z 1.7 mm more. Nothing
changes between the boards.

These positions were worked out before the amp was measured. For a PCB, start again from the measured header
([audio.md](../../docs/hardware/audio.md#innomaker-hifi-amp-pro)); the board built by hand is described
[above](#bridge-board).

**In the PCB editor the front of the enclosure is at the bottom of the page.** KiCad shows the board
from above with y going down, while Y goes to the back: typed as they are, these positions give a
mirrored board. With x = X - 78 and y = 200 - Y:

| Point | Enclosure X, Y | KiCad x, y |
|---|---|---|
| Header edge of the amp | X 178 | x 100 |
| Front edge of the board | Y 60 | y 140 |
| Back edge of the board | **Y 121 at most** | y 79 |
| Right edge of the board | X 200 at most | x 122 |
| Left edge of the board, **assumed**, goes with J1 | X 171.5 | x 93.5 |
| J1, pin 1, **assumed** | 173.23, 110.63 | **95.23, 89.37**, B.Cu, orientation **180°** |
| J1, pin 40, to check, **assumed** | 175.77, 62.37 | 97.77, 137.63 |
| J1, body, **assumed** | X 172 to 177, Y 61 to 112 | x 94 to 99, y 88 to 139 |
| U1, pin 1, module at the front edge | 198.12, 62.79 | **120.12, 137.21**, B.Cu, orientation **0°** |
| U1, front left and back right corners, same place | 181.5, 61.2 and 199.5, 84.7 | 103.5, 138.8 and 121.5, 115.3 |
| U1, pin 1, module at Y 76 | 198.12, 77.59 | **120.12, 122.41**, B.Cu, orientation **0°** |
| U1, front left and back right corners, same place | 181.5, 76 and 199.5, 99.5 | 103.5, 124 and 121.5, 100.5 |
| Zone 1, zone 2 | 192.5, 72.5 and 192.5, 117.5 | 114.5, 127.5 and 114.5, 82.5 |

U1 has one of its two places: see [Placement](#placement). The anchor of both footprints is their
pin 1: flip them with F, then type the position and the orientation above.

**J1 follows the amp; the outline and the zones follow the enclosure.** Only the left
edge goes with J1. Once J1 is placed with the measured distances, check that its body stays between
Y 60 and Y 121: it runs from Y = 28.5 + b to 79.5 + b (b below). If it passes the front edge, move
that edge, which is a choice; the places of U1 and the area of the wing on this page are for Y 60.
The back edge cannot move past Y 121: if the body passes it, this board does not fit.

The place of J1 is **assumed: header placed as on a Raspberry Pi HAT, pin 1 at the back**. The amp
is not a HAT (55 × 65 mm): its header is **to be measured**. The assumption puts the middle of the
40 pins 3.5 mm from the header edge and at half of the 65 mm side, that is X 174.5, Y 86.5. With
the measured distances from that middle to the header edge (a) and to the front end of the circuit
of the amp (b), pin 1 is at X = 176.73 - a, Y = 78.13 + b, and the left edge at X = 175 - a.
If the amp header has pin 1 at the front, J1 pin 1 is at X = 179.27 - a, Y = 29.87 + b, orientation
0° (KiCad x = X - 78, y = 200 - Y). With pin 1 at the back, the same expression gives pin 40.

### Outline and heights

| Limit | Value | From |
|---|---|---|
| Right edge | X 200 at most, 22 mm past the header edge | wall of the drawer at X 203 |
| Back edge | **Y 121 at most**, 61 mm from the front edge | back plate of the drawer at Y 122, less 1 mm |
| Front edge | Y 60 | choice; J1 starts at Y 61 |
| Left edge | X 171.5: 1.73 mm past the axis of the inner row of J1, 0.9 mm past its pads | place of J1, assumed; capacitors of the amp, below |
| Board plane | Z 61.1 to 62.7 | socket 8.5 mm high (assumed), 1.6 mm board |
| Parts above the board | **6 mm at most** | tray 2 at Z 70, 7.3 mm above, less 1 mm |
| Parts above the board, under the Luckfox screws | **3.8 mm at most** | [two zones](#two-zones-under-the-luckfox-screws) |
| Under the wing | 22 mm free, to the tray | tray 1 at Z 39 |
| Under the board, over the amp | nothing but J1 | its capacitors rise 13.7 mm above its circuit |

The length of the pins that stick out above the amp is **to be measured**: it sets the socket, and
every height moves with it. The capacitors of the amp come higher than the board; their distance to
the header is **to be measured** too. The left edge at X 171.5 keeps its 1 mm only if they stay
2.8 mm or more from the axis of the inner row (the odd pins, if pin 1 is at the back). If they are
nearer, move the edge 0.4 mm towards J1, to X = 175.4 - a (171.9 with the assumed place), along the
body of J1, no further; nearer than 2.4 mm, this board does not fit.

Height of the parts above the board:

| Part | Height | Under the Luckfox screws |
|---|---|---|
| R1 to R12, lying | 2.5 mm (diameter of the footprint) | allowed |
| TP1 to TP13, bare pads | 0 | allowed |
| C1, upright | 3.14 + 1.52 mm of coating on the leads = 4.66 mm | **no** |
| C2, **lying** | 4.07 mm; upright it would be 7.36 mm, too high | **no** |
| Pins of U1, seen from the top | 4.5 mm | **no** |
| Q1, lying | **to be measured**, 6 mm at most | **no** |
| JP1, JP2 with the cap on its side | **to be measured**, 6 mm at most | **no** |
| J1, solder tails | **to be measured** on the socket bought, 6 mm at most | outside both zones |
| J2 with its plug | 16.7 mm (plastic 2.54 mm, housing 14.2 mm) | outside both zones, and in front of tray 2 on the board in hand; on this outline, **to be placed** |
| Wires from U1 to J2 | 6 mm at most | keep them out of both zones |

### C2 lies on the board

Bend its two leads and lay it flat. On `Dwgs.User`, draw the rectangle of its body:

- **5.1 mm wide**, centred between the two pads: the body of 5.08 mm;
- **8.9 mm long**, from the line of the pads: 1.5 mm for the bend, 1.52 mm of coating on the leads,
  5.84 mm of body. The 1.5 mm is a choice, KEMET gives no bend radius.

Keep every other part 1 mm away, that is 7.1 × 10.9 mm in all. The body hides the board: no pad
under it. The pads of C2 go towards the front, not towards the back edge, where their copper could
be 0.2 mm from the edge.

Its place is free on the wing, outside the two zones and the outline of the RP2040-Zero. One that fits with the module at either place, with the back edge at Y 121: that
area anywhere in X 178 to 188.5, Y 109.5 to 121 (KiCad x 100 to 110.5, y 79 to 90.5), its long side
along Y.

### Two zones under the Luckfox screws

Two holes of the Luckfox are over the wing. The rear right one has its M2.5 screw, its head under tray 2. **The
front right one stays empty**: the board slides in and out with the amp, and its lying capacitor, 6 mm high at
most, would hit a head there by 1.2 mm.

| Zone | Centre | Area | On the board if |
|---|---|---|---|
| 1 | X 192.5 (+14.5), Y 72.5 | radius 4 mm: X 188.5 to 196.5, Y 68.5 to 76.5 | always |
| 2 | X 192.5 (+14.5), Y 117.5 | radius 4 mm: X 188.5 to 196.5, Y 113.5 to 121.5 | the back edge is past Y 113.5: yes at Y 121 |

- Height: 7.3 mm under the tray, less a head of 2.5 mm, less 1 mm: **3.8 mm**.
- Radius: 2.25 mm of head, 0.2 mm of play in its Ø2.9 hole, 1 mm: 3.45 mm, rounded up to 4 mm.
- The head, Ø4.5 × 2.5 mm, is **to be measured** on the screws bought.
- Behind each screw, up to the rear edge, every part passes under its head when the board slides. The amp is then
  lifted by 0.2 mm: 0.8 mm is left over a part 3.8 mm high.
- A screw at the front right asks for parts of 3.6 mm at most in the whole strip X 188.5 to 196.5 behind it, for 1 mm
  of room on the way: C2, 4.07 mm lying, and the pins of U1, 4.5 mm, are over it. Zone 1 is kept for a lower
  board.

U1 stays clear of both: at Y 76 its nearest pin is 7.6 mm from the centre of zone 1. Over all the
places it may take (front edge at Y 61.2 to 88) no pin comes closer than 5.6 mm. It would enter
zone 1 with its front edge at Y 55 or less, zone 2 from Y 91.2.

### Nothing else holds the board

No screw, no hole, no printed support: the board is light and holds by its 40-pin header alone. J1 and
the solder joints of U1 take every push.

- Solder all 40 pins of J1.
- Hold the board by hand each time the USB-C is plugged or unplugged: the plug pushes 16 mm beside
  J1 and would twist it on the pins of the amp.
- The USB cable is tied to the tray above, so its weight and its pulls do not reach the board.

**The board is plugged on the amp, and unplugged, outside the drawer.** In the drawer it has 1.3 mm
above it, less than the length of the pins. The amp and the board slide together through the open front
of the drawer, the header pins of the amp in the opening of the lower tray. To take the board out: the
drawer out of the enclosure, the tie cut, the USB-C plug pulled forward, the wires and the screws of the amp
undone, the amp lifted 0.2 mm and slid forward. The gestures are in the
[assembly order](../../docs/hardware/enclosure-a.md#assembly-order).

### Placement

- Fix the place of U1 first, then the rest: the wing is **dense**. Of its 1342 mm² (22 × 61 mm),
  the module takes 423 and the parts about 585: **334 mm² are left** before the tracks. The tracks
  also run under the parts and on both faces.
- **Try the module at the front edge of the board first**: 36 mm of depth stay free behind it.
  Only a right-angle or short USB plug fits there (see [its place](#place-and-clearances)).
- With the module at Y 76, the band above the USB plug, about 220 mm², takes no through-hole part
  unless its leads are cut to 0.7 mm. The other parts then need almost all the rest of the wing:
  plan from the start which ones go in the band with trimmed leads. Tracks may cross it.
- USB-C towards the front of the enclosure, with room for the plug.
- No lead of a through-hole part inside the outlines of J1 and of the RP2040-Zero: both sit against
  the underside.
- I2S lines short, side by side, over a continuous ground plane; R1 to R3 next to the
  RP2040-Zero, R4 and R5 too, C1 next to pin 21, Q1 next to header pin 8.

### J1 and U1 are on the underside

J1 and U1 must be **placed on the bottom layer (B.Cu) with KiCad's flip (key F)**, never drawn on
top. On top, both are mirrored: the odd pins of J1 fall on the even pins and 5 V lands on 3.3 V;
the two side rows of the RP2040-Zero are swapped.

Checked by computation on the footprints, seen from above:

| | Pads on the pin of the same number, flipped (B.Cu) | Not flipped (F.Cu) |
|---|---|---|
| J1 | 40 of 40 | 20 of 40, the odd row |
| U1 | 23 of 23 | 9 of 23 |

- J1: with pin 1 at the origin and the pairs going down, the even pins of a Raspberry Pi header
  are at +2.54 mm on the right. That does not say which end of the amp header, front or back,
  carries pin 1: **to be read on the amp** before placing it. The positions of this page assume the
  back, as on a Raspberry Pi HAT: orientation 180° once on B.Cu. If the amp has pin 1 at the
  front, the amp is right: orientation 0°. With the assumed distances, pin 1 goes where the table
  puts pin 40; with measured ones, use the [formula](#constraints-for-the-pcb).
- After placing, compare pins 1 and 40 of J1 with the [table](#constraints-for-the-pcb) if J1 is at
  the assumed place, otherwise with the two [formulas](#constraints-for-the-pcb): with another
  orientation, pin 1 alone still falls right. With pin 1 at the front, pins 1 and 40 swap, in the
  table as in the formulas.
- U1: orientation 0° once on B.Cu. The parts of the module face down and its USB-C faces the
  front. Row **15 to 23 is on the side of J1**, row **1 to 9 on the side of the drawer wall**,
  10 to 14 at the back; pins 1 and 23 are the nearest to the front.
- For the routing: on the side of J1 there are 3V3 (21), GND (22) and the five lines of J2 (15 to 19). DATA, BCLK, LRCLK
  (2 to 4), SDA, SCL (7, 8) and AMP_EN (9) start from the far row and have to cross or go around
  the module.

### Mounting the RP2040-Zero

The module is soldered **under the board**, on an ordinary 2.54 mm male strip, its parts facing
down. The ground plane stays whole above it.

| From the underside of the board down | Thickness | Z |
|---|---|---|
| Underside of the board | - | 61.10 |
| Plastic of the strip | 2.54 mm | 58.56, back of the module |
| Board of the module | 1.09 mm | 57.47, its component face |
| USB-C | 3.25 mm | 54.22, axis at 55.84 |

That is 6.88 mm in all. The parts at the back of the module, 1.0 mm high, keep 1.54 mm to the
board.

#### Place and clearances

The whole module stays past the edge of the amp, at X 181.5 to 199.5. Along Y its front edge
clears everything from Y 61.2 (its USB-C at the front edge of the board) to Y 88. Two places are
worked out here, Y 61.2 and Y 76.

| Clearance | Module | USB-C |
|---|---|---|
| Bridge board, above | 2.54 mm | 3.63 mm |
| Side wall of the drawer | 3.5 mm | 7.7 mm |
| J1 | 4.5 mm | 8.7 mm |
| Circuit of the amp | 6.0 mm | 7.9 mm |
| Capacitors of the amp, position estimated | 8.5 mm | 12.7 mm |
| Tray, below | 18.5 mm | 15.2 mm |

The body of a USB-C plug is taken as 12.8 × 7.0 mm, the largest right-angle plug of the USB
specification, 30 to 35 mm long; the plug in hand is within 12.8 × 7 × 30 mm (measured,
2026-12-27). It passes 1.76 mm under
the board and 6.1 mm from the amp and from the drawer. Its position along Y is a choice:

- **At the front edge of the board** (Y 61.2), to be tried first: no lead can touch the plug, but
  the end of a 35 mm plug is 3.6 mm from the clamp of the screen: only a right-angle or short plug
  fits. The enclosure model has this place, with a 30 mm plug: 8.5 mm are left for the cable.
- **At Y 76**, there are 18.2 mm between that end and the clamp, but if the board starts at Y 60,
  the first 15 mm of the plug run under it. In that band, 14.8 mm wide and centred on the USB-C,
  put no through-hole part, or cut its leads to 0.7 mm.

The path of the USB cable is in the enclosure model:
[its route](../../docs/hardware/enclosure-a.md#route-of-the-usb-cable-of-the-bridge). So is the room of
the wires plugged on J2:
[their route](../../docs/hardware/enclosure-a.md#wires-of-the-buttons-and-of-the-encoder). The other wires
are not.

#### Soldering order

The pads of J1 and of U1 are soldered from the top. The other parts sit on top and are soldered
from below, where the module and J1 hide the board afterwards.

1. Parts of the top side: solder from below and cut the leads. None falls under the module or J1.
   Lay C2 down before soldering it.
2. Cut the strip in 9 + 5 + 9 pins and file the ends: nominally, the three pieces touch at the
   corners. Put them in the bridge board **from its underside, long side of the pins in the
   board**, to hold them square.
3. Solder the strips on the module, plastic against its back, short side of the pins through it.
4. Put the module under the board and solder from the top. The long side of the pins, 6.10 mm,
   stands 4.5 mm above the board, within the 6 mm; the short side, 3.00 mm, stands 1.9 mm under
   the module, less than the USB-C.
5. J1, from the top.

Solder the 23 pins, not a few: the plug pushes on the module, and only the solder holds it.

The plastic of the end strip passes 0.35 mm from the zone of the parts at the back of the module,
1.4 mm for the side strips. The footprint draws that zone on `Dwgs.User`: check it on the clone.

#### Seen and reached from below only

The LED, BOOT, RESET and the USB-C are under the board. In the enclosure, the tray is 18.5 mm
under them: the USB-C needs the drawer out, BOOT and RESET need the amp out of the drawer too, and the
LED faces the tray.

### The footprint comes from the Waveshare drawing

| Dimension | Drawing | Manufacturer's STEP |
|---|---|---|
| Outline | 18.00 × 23.50 mm | 18.02 × 23.52 mm |
| Between the two side rows | 15.24 mm | 15.24 mm |
| First hole to the USB edge | 1.59 mm | same within 0.02 mm |
| Pitch, holes | 2.54 mm | Ø0.90 mm |
| Board thickness, USB-C height | - | 1.09 mm, 3.25 mm |
| USB-C past the edge | - | 1.21 mm |

The board in hand is an AYWHP clone: **measure its outline, its pitch, the distance between the
rows and the pinout printed on it before drawing a PCB**. Its holes, if they are 0.90 mm like
the original, are tight for a square 0.64 mm pin (0.905 mm across the corners): try a strip
first.

## Before ordering the PCB

No PCB is ordered. The hand-built board works, but none of these measurements is recorded for it: go
through the list before a PCB is drawn or another board is built.

| To measure | Why | What changes |
|---|---|---|
| The RP2040-Zero in hand: outline, rows, pitch, holes, back parts | footprint from the original | footprint |
| Strip bought: height of the plastic, length of the pins | taken from the Harwin drawing | height of the module |
| USB cable: jacket Ø4.5 mm, plug within 12.8 × 7 × 30 mm | measured on the part, 2026-12-27 | place of the module along Y, route in the drawer |
| Head of the M2.5 screws of the Luckfox: diameter, height | taken from a search result, not from a datasheet | [the two low zones](#two-zones-under-the-luckfox-screws) |
| Jumper cap on its side, and Q1 lying: height | not published for the parts bought | place of JP1, JP2 and Q1, or a lower part above 6 mm |
| End of the amp header that carries pin 1 | not published; assumed at the back | placement of J1 |
| **Header pins of the amp**: axes of the end pins to both ends of the circuit, axis of each row to its edge | not published; the plastic is 1.5 mm from the edge (measured, 2026-12-27), the positions of this page still assume a HAT, 3.5 mm to the middle and centred on the 65 mm side | place of J1 and of the left edge against the rest of the board: zones and U1 stay fixed to the enclosure |
| Length of the pins above the amp | sets the socket | J1, board plane, every height |
| Capacitors of the amp to the pins of its header | estimated: the envelope taken overlaps J1 by 1 mm | left edge of the board; under 2.4 mm from the inner row, the board does not fit |
| Socket bought: height, length of its solder tails | 8.5 mm assumed; tails not published | board plane; tails cut above 6 mm |
| Housing of J2 in hand: length, thickness; plastic and pins of its header | taken from the TE and Harwin parts | clearance of the plug to the USB cable and to the drawer |
| Pin 8 to GND through an ammeter, amp on | pull-up unknown | R6 1 kΩ above 6 mA |
| Pins 10 and 11 to GND, ohmmeter, amp off | pull-downs unknown | R8, R10 if under 4.8 kΩ |
| Level of GP10 with the amp on and the firmware running | pull-up of /ERROR unknown, against the pull-down of the RP2040 | under 2.0 V: the firmware cannot see that the amp is supplied |
| Level of pin 11 with GP11 high | the amp plays with these values; threshold unknown | R10 |
| Continuity from header pin 10 to pin 34 of the MA12070P | mute not proven | the use of GP9 |

Pins 8, 10 and 11 to GND are read on the amp with the board unplugged, otherwise R9 and R11 are in
parallel with its pull-downs. The level of pin 11 is read with the board fitted.

## Before the first power-up

**Order of the supplies: the amp first, then USB. To stop, USB first, then the amp.** The AMP Pro
manual forbids plugging or unplugging its header with the power on: remove both supplies first. These
steps are for a board just built or rewired.

1. **Flash the firmware of this wiring before the board goes on the amp.** It must drive GP8 as an
   active-high enable. An older build, made for the bench wiring, holds GP8 high from its boot: Q1
   then enables the amp with the booster off, still muted by GP9.
2. **Board alone, no supply, ohmmeter.** Header pins 6, 9, 14, 20, 25, 30, 34 and 39 to GND:
   0 Ω. Pins 1, 2, 4 and 17 to GND and to 3V3: open. 3V3 to GND: no short. Collector of Q1 to
   pin 8, emitter to GND: 0 Ω.
   **Way round of the module**, before any USB: TP7 to the shell of its USB-C, 0 Ω; TP6 to its
   3V3 pin (21), 0 Ω; its 5V pin (23) to TP6, to TP7 and to every header pin, no short (0 Ω). The
   module links 5V to 3V3 and GND through its regulator and capacitors: there the reading may
   drift or show some kΩ. If TP7 or TP6 does not read 0 Ω, or if the 5V pin does, the module is
   mirrored: stop.
   **J2**: pin 6 to TP7, 0 Ω; pins 1 to 5 each to its pin of the module, 0 Ω, and to its neighbours,
   to GND, to TP6 and to the 5V pin, no short.
3. **Bridge alone, USB in BOOTSEL, not on the amp** (board turned over, hold BOOT while plugging
   USB). TP6: 3.3 V. TP10 and TP11: 0 V. Then Q1, with 10 kΩ from TP9 (header pin 8) to TP6, in
   place of the pull-up of the amp: TP9 at 3.3 V. Join TP6 to the GP8 leg of R6 through 1 kΩ: TP9
   falls under 0.2 V. Remove both resistors.
4. **Board on the amp, no supply, ohmmeter.** From GND of the bridge to the ground of the amp
   supply: 0 Ω. If not, the header is mirrored or shifted: stop. From TP9 to the header pin 8
   seen on the amp: 0 Ω. Pins 2 and 4 of the amp to TP1 to TP13: no 0 Ω anywhere
   (a pull-up of the amp may show some kΩ).
5. **Amp on, bridge fitted, no USB.** TP9: about 4.2 V. TP10 and TP11: under 0.2 V. TP12: about
   3 V. TP6: under 1.2 V. GP8, on its leg of R6: 0 V. Amp supply current: about 0 A.
6. **Amp on, then USB with the RP2040 in BOOTSEL.** Same values, except TP12, loaded by the
   RP2040: 2.0 V at least. TP6 at 3.3 V, TP4 and TP5 at about 3.2 V. The amp stays at 0 A.
7. **Amp on, then USB with the firmware**, on a PC, speaker unplugged, J2 empty: its buttons are the
   power and sleep keys of the PC
   ([bridge README](../../src/bridge/README.md#buttons-and-encoder)). TP12 stays above
   2.0 V, TP11 then TP9 change in that order, TP9 falls under 0.2 V, the amp answers at 0x20.

With a build that leaves GP8, GP9 and GP11 alone, the amp stays disabled.

## Sources

Datasheets and drawings are not in the repository; URLs in
[hw/vendor/README.md](../vendor/README.md).

- Header pins, 5 V on pins 2 and 4, grounds, "Don't hot swapping": AMP Pro manual V1.2,
  section 3.2 p.4 and p.6, https://github.com/INNO-MAKER/AMP-Pro.
- Voltages on the amp header, 22 Ω resistors:
  [bench log](../../docs/hardware/bench-log.md#amp-pro-header-voltages-and-enable-current),
  2026-12-19.
- Hand-built board, resistances and playback:
  [bench log](../../docs/hardware/bench-log.md#2026-12-24), 2026-12-24.
- MA12070P datasheet, Infineon V1.1 (2022-02-09): Table 6-1 p.8, I2C p.25-26.
- RP2040 datasheet: Table 346 p.292, Tables 635 and 636 p.588, Table 643 p.590-591,
  Table 646 p.591-592.
- 2N3904/D Rev. 3 (October 2024), BC550/D Rev. 6 (February 2026), PN2222/D Rev. 2
  (November 2018), P2N2222A/D Rev. 7 (January 2013), onsemi, read 2026-12-23.
- RP2040-Zero: drawing, pinout, schematic and STEP of Waveshare, read 2026-12-23.
- Capacitors: KEMET C1050 (2025-08-05), dimensions and note 1 of the C320 (thickness 4.07 mm from
  4.7 µF up), coating on the leads 1.52 mm at most, read 2026-12-23.
- M2.5 screw head, Ø4.5 × 2.5 mm: values shown by a search engine for the ISO 4762 pages of
  [MISUMI](https://us.misumi-ec.com/blog/metric-socket-head-cap-screws-dimensions/) and
  [Würth](https://eshop.wuerth.de/Hexagon-Socket-Head-Cap-Screw-SCR-CYL-ISO4762-A2-70-IH2-M25X4/009425%204.sku/en/US/EUR/),
  2026-12-23. The pages themselves could not be opened: to be measured.
- Male strip: Harwin drawing DRG-00479 (M20-999, issue 23), read 2026-12-23: plastic
  2.54 ± 0.10 mm, pins 0.64 mm square, 6.10 and 3.00 mm long.
- Plug of J2: TE 926475-6, 6 positions at 2.54 mm, 15.24 × 14.2 × 5 mm, read 2026-12-27,
  https://www.te.com/en/product-926475-6.html.
- USB-C plug: USB Type-C specification R2.5 (March 2026), figure 3-4 p.56, read 2026-12-23. It
  gives no section for the body of a straight plug, only a length of 35 mm (figure 3-3 p.53).
- Order of the lines: `ma120x0p.c` of the Raspberry Pi Linux kernel.
- AMP Pro 55 × 65 mm, header at the edge, capacitors 13.7 mm above the circuit: measured on the
  amp, 2026-12-22 and 2026-12-23.
- Place of the header, assumed: "Raspberry Pi HAT board mechanical specification", read
  2026-12-23, https://github.com/raspberrypi/hats/blob/master/hat-board-mechanical.pdf: header
  centred on the 65 mm side, its axis 3.5 mm from the edge on the 56 mm board. It does not mark
  pin 1.
- Pins, body and orientation of J1 and U1: computed on their KiCad footprints, on B.Cu.
- Outline (back plate at Y 122, wall at X 203), screw zones and clearances of the
  module: computed on the 3D model of enclosure A, 2026-12-23, not yet checked on a printed part.
