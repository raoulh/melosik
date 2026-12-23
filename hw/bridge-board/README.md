# Bridge board

Board that carries the RP2040-Zero of the [USB to I2S bridge](../../docs/hardware/audio.md#usb-to-i2s-bridge)
and plugs onto the 40-pin header of the Innomaker AMP Pro, in place of the Dupont wires. It
takes its power from the USB of the RP2040-Zero only; the amp keeps its own supply.

The KiCad 10 project is the source: `bridge-board.kicad_pro`, one sheet, with the RP2040-Zero
symbol and footprint in the local libraries `bridge-board.kicad_sym` and `bridge-board.pretty`.
[bridge-board.pdf](bridge-board.pdf) is its export. There is no PCB layout yet.

**The board has never been built.** The values below are computed from the sources listed at
the end; what no source gives is marked "to be measured".

## Nets

Header pins use the Raspberry Pi numbering, as printed in the AMP Pro manual.

| Net | RP2040 | RP2040-Zero pin | Header pin | On the way |
|---|---|---|---|---|
| I2S_DATA | GP2 | 3 | 40 | R1 100 Ω, then jumper JP1 |
| I2S_BCLK | GP3 | 4 | 12 | R2 100 Ω |
| I2S_LRCLK | GP4 | 5 | 35 | R3 100 Ω |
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
  22 mA while a line is high, 11 mA on average for a clock, 33 mA for the three. With the 2.7 mA
  each of R8 and R10 and the 1.2 mA each of R4 and R5, 41 mA: under the 50 mA of the RP2040. With
  33 Ω the I2S lines alone would reach 74 mA.
- They round the edges without slowing the clock: the driver is worth (3.3 − 2.62) / 4 mA =
  170 Ω, plus 100 and 22 Ω, 292 Ω. With 30 pF of load (assumed) the time constant is 9 ns,
  against a BCLK half period of 163 ns at 48 kHz and 81 ns at 96 kHz.
- **To be measured**: the edges on TP1 to TP3. The input capacitance and the setup and hold
  times of the MA12070P are not published. If an edge takes more than about 40 ns, go down to
  33 Ω, and then the firmware must hold the lines low while the amp is off.

### R4 and R5, I2C pull-ups: 2.2 kΩ

- 1.5 mA at 3.3 V, under the 4 mA of the RP2040 pad. The MA12070P datasheet gives 2.2 kΩ for
  400 kHz. A 300 ns rise allows 300 / (0.847 × 2.2 k) = 161 pF of bus.
- The amp has none: SDA and SCL read about 1.15 V with the amp alone.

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
- GP8 gives 0.8 to 1.2 mA.
- Floating, GP8 leaks 1 µA at most: 1 µA × 4.7 k = 5 mV on the base, Q1 off, 50 nA in the
  collector. Even with the internal pull-up of the RP2040 (50 kΩ at least) the base stays at
  0.28 V.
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
  its threshold is not published. It is only known to start at 3.3 V and to be off at 0 V.
- Not proven: that header pin 10 reaches the /MUTE pin of the MA12070P on the V3.2. With pin 10
  at 3.3 V the amp gave no sound on 2026-12-21
  ([bench log](../../docs/hardware/bench-log.md#no-sound-from-the-amp-pro-v32)).

### R12, /ERROR: 2.2 kΩ

- Pin 16 reads 3 V with the amp alone. The RP2040 pins are of the fault-tolerant type: very
  little current flows under 3.63 V, even without supply. If that did not hold, R12 limits the
  current to (3 − 0.6 V) / 2.2 k = 1.1 mA.
- Low: a high-impedance input, so R12 adds nothing to the level.
- The internal pull-down of the RP2040, on after a reset, loads the pull-up of the amp, whose
  value is unknown. The firmware must turn it off, and ignore /ERROR while the amp is off:
  the line then reads low.

### C1 and C2

100 nF next to pin 21 and 10 µF for the pull-ups and the wiring. The regulator and its own
capacitors are on the RP2040-Zero. The load of this board on 3V3 is 3 mA (R4 and R5 low).

## State of the lines

| State | Pin 8 /ENABLE | Pin 10 /MUTE | Pin 11 booster | I2S, I2C | Amp |
|---|---|---|---|---|---|
| Amp on, bridge without USB | 4.2 V, Q1 off | R9 to GND | R11 to GND | I2S: not driven; R4 and R5 leak 0.52 mA at most each into the dead 3V3 | disabled, muted, booster off |
| Amp on, bridge in reset or in BOOTSEL | 4.2 V, Q1 off | R9 and the RP2040 pull-down | R11 and the RP2040 pull-down | I2S low by the RP2040 pull-downs; SDA and SCL at 3.2 V | disabled, muted, booster off |
| Amp on, firmware before the start | 4.2 V, GP8 low | GP9 low | GP11 low | bus idle at 3.3 V | disabled, muted, booster off |
| Amp on, playing | under 0.2 V | 3.0 V | 3.0 V | running | on |
| USB on, amp off, lines low | 0 V | 0 V | 0 V | R4 and R5: 1.2 mA each | off; 2.4 mA into the amp |
| USB on, amp off, lines high or running | 0 V | 2.7 mA at most | 2.7 mA at most | 22 mA peak a line, 33 mA on average for the three | off; 41 mA into the amp |
| Bridge not plugged | 4.2 V | 0.2 V read | 0 V read | - | disabled, muted, booster off |

- No published figure says what an unpowered MA12070P accepts on its inputs. The resistors keep
  the RP2040 within its limits; the safe rule for the amp is that the firmware keeps every
  output low while the amp does not answer.
- The dead 3V3 could be fed through R4 and R5 by about 1 mA at 1.15 V at most: too low to start
  the RP2040. **To be measured**: TP6 with the amp on and no USB.
- Start and stop order, from the Linux `merus-amp` driver: booster, then 200 ms, then /ENABLE,
  then 50 ms, then /MUTE released; to stop, the reverse.

## Bill of materials

Prices: none was read; about €5 in all without the PCB (estimated).

| Reference | Value | Footprint | Qty | Part | In hand |
|---|---|---|---|---|---|
| U1 | RP2040-Zero | `bridge-board:RP2040-Zero` | 1 | AYWHP RP2040-Zero, clone of the Waveshare | yes |
| J1 | 2×20 female, 2.54 mm | `PinSocket_2x20_P2.54mm_Vertical`, on the **underside** | 1 | socket, 8.5 mm high (assumed) | to buy |
| Q1 | 2N3904 | `TO-92_W4.0mm_StaggerEven_Horizontal_FlatSideDown` | 1 | onsemi 2N3904 or equal, TO-92 | yes |
| R1, R2, R3 | 100 Ω | `R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal` | 3 | 1/4 W, 1 or 5 % | to buy |
| R4, R5, R6, R12 | 2.2 kΩ | same | 4 | same | yes |
| R7 | 4.7 kΩ | same | 1 | same | yes |
| R8, R10 | 1 kΩ | same | 2 | same | to buy |
| R9, R11 | 10 kΩ | same | 2 | same | to buy |
| C1 | 100 nF | `C_Disc_D3.8mm_W2.6mm_P2.50mm` | 1 | KEMET C315C104K5R5TA (X7R, 3.14 mm high) | to buy |
| C2 | 10 µF, 25 V | `C_Rect_L4.6mm_W4.6mm_P2.50mm_MKS02_FKP02` | 1 | KEMET C320C106K3R5TA class (X7R, 5.84 mm high) | to buy |
| JP1, JP2 | 1×2, 2.54 mm, right angle | `PinHeader_1x02_P2.54mm_Horizontal` | 2 | pin header and jumper cap | to buy |
| TP1 to TP13 | pad, hole Ø1.0 mm | `TestPoint_THTPad_D2.0mm_Drill1.0mm` | 13 | none, bare pads | - |
| for U1 | spacer 1.2 to 1.6 mm, male strip 2.54 mm | - | 1 | see below | to buy |

No electrolytic for C2: one of 10 µF lying flat takes more room, and the X7R part fits upright
with 0.16 mm of margin. Its body, 5.08 × 4.07 mm, is a little longer than the drawn one: leave
1 mm around.

## Constraints for the PCB

- Outline: 22 mm at most past the edge of the header, up to X 200 in the enclosure; 65 mm deep
  at most. The AMP Pro is 55 × 65 mm and its header edge is at X 178.
- Height: board plane at about Z 61.1 to 62.7; 6 mm at most above the board, 22 mm free under
  it past the edge of the amp. The capacitors of the amp rise 13.7 mm above its circuit.
- The height of the plane assumes a socket 8.5 mm high, mated with the pins that stick out above
  the amp. The length of those pins is **to be measured**: it sets the socket.
- USB-C towards the front of the enclosure, its shell at the board edge or past it, with room
  for the body of the plug.
- I2S lines short, side by side, over a continuous ground plane; R1 to R3 next to the
  RP2040-Zero, R4 and R5 too, C1 next to pin 21, Q1 next to header pin 8.
- Nothing taller than 6 mm: Q1 lying down, right-angle jumpers. The height of a jumper cap on
  its side is to be checked on the part.

### The header is on the underside

J1 must be **placed on the bottom layer (B.Cu) with KiCad's flip (key F)**, never drawn on top.
On top, its two rows are swapped: odd pins fall on even pins and 5 V lands on 3.3 V.

Checked by computation on the KiCad footprint: seen from above, with pin 1 at the origin and the
pairs going down, the even pins of a Raspberry Pi header are at +2.54 mm on the right. Pad 2 of
the socket footprint is at x = −2.54 mm on the top layer: only the 20 odd pads fall on their pin,
the even row is on the wrong side. Flipped to the bottom layer, pad 2 is at
+2.54 mm and the 40 pads fall on the pin of the same number. That does not say which end of the
amp header, front or back, carries pin 1: **to be read on the amp** before placing it.

### Mounting the RP2040-Zero

An ordinary strip with its 2.54 mm plastic would give 2.54 + 1.09 + 3.25 = 6.88 mm, over the
6 mm. Two ways fit:

| | Spacer of 1.2 to 1.6 mm | Flat on the board, over a cut-out |
|---|---|---|
| Height, to the top of the USB-C | 5.54 to 5.94 mm | 4.34 mm |
| Parts under the module, 1.0 mm high | over the board, 0.2 mm of air or more | in the cut-out |
| Ground plane | continuous | cut under the module |
| Pads | normal | 0.47 to 0.77 mm from the edge of the cut-out, on the far row |

The spacer is the proposal: only masked ground, no track and no via, under the parts at the back
of the module. The footprint draws their zone on the `Dwgs.User` layer. A plug pushes on the
USB-C, so the module is soldered on its 23 pins, not on a few.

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
rows and the pinout printed on it before ordering the PCB**. Its holes, if they are 0.90 mm like
the original, are tight for a square 0.64 mm pin (0.905 mm across the corners): try a strip
first.

## Before ordering the PCB

| To measure | Why | What changes |
|---|---|---|
| The RP2040-Zero in hand: outline, rows, pitch, holes, back parts | footprint from the original | footprint, spacer |
| End of the amp header that carries pin 1 | not published | placement of J1 |
| Length of the pins above the amp | sets the socket | J1, board plane |
| Pin 8 to GND through an ammeter, amp on | pull-up unknown | R6 1 kΩ above 6 mA |
| Pins 10 and 11 to GND, ohmmeter, amp off | pull-downs unknown | R8, R10 if under 4.8 kΩ |
| Booster with pin 11 through 1 kΩ, 10 kΩ to GND | threshold unknown | R10 |
| Continuity from header pin 10 to pin 34 of the MA12070P | mute not proven | the use of GP9 |

The three electrical tests of the values can be done on the breadboard with the same resistors.

## Before the first power-up

The AMP Pro manual forbids plugging or unplugging its header with the power on. Remove both
supplies each time.

1. **Board alone, no supply, ohmmeter.** Header pins 6, 9, 14, 20, 25, 30, 34 and 39 to GND:
   0 Ω. Pins 1, 2, 4 and 17 to GND and to 3V3: open. Pin 23 of the RP2040-Zero to every header
   pin: open. 3V3 to GND: no short. Collector of Q1 to pin 8, emitter to GND: 0 Ω.
2. **Board on the amp, no supply, ohmmeter.** From GND of the bridge to the ground of the amp
   supply: 0 Ω. If not, the header is mirrored or shifted: stop. From TP9 to the header pin 8
   seen on the amp: 0 Ω. Pins 2 and 4 of the amp to TP1 to TP13: no 0 Ω anywhere
   (a pull-up of the amp may show some kΩ).
3. **Bridge alone, USB only, before it goes on the amp.** TP6: 3.3 V. TP10 and TP11: 0 V in
   BOOTSEL (hold BOOT while plugging USB).
4. **Amp on, bridge fitted, no USB.** TP9: about 4.2 V. TP10 and TP11: under 0.2 V. TP12: about
   3 V. TP6: under 1.2 V. Amp supply current: about 0 A.
5. **Amp on, then USB with the RP2040 in BOOTSEL.** Same values, TP6 at 3.3 V, TP4 and TP5 at
   about 3.2 V. The amp stays at 0 A.
6. **Amp on, then USB with the firmware**, speaker unplugged: TP11 then TP9 change in that order,
   TP9 falls under 0.2 V, the amp answers at 0x20.

Firmware for this wiring only: with a build that leaves GP8, GP9 and GP11 alone, the amp stays
disabled.

## Sources

Datasheets and drawings are not in the repository; URLs in
[hw/vendor/README.md](../vendor/README.md).

- Header pins, 5 V on pins 2 and 4, grounds, "Don't hot swapping": AMP Pro manual V1.2,
  section 3.2 p.4 and p.6, https://github.com/INNO-MAKER/AMP-Pro.
- Voltages on the amp header, 22 Ω resistors:
  [bench log](../../docs/hardware/bench-log.md#amp-pro-header-voltages-and-enable-current),
  2026-12-19.
- MA12070P datasheet, Infineon V1.1 (2022-02-09): Table 6-1 p.8, I2C p.25-26.
- RP2040 datasheet: Table 346 p.292, Tables 635 and 636 p.588, Table 643 p.590-591,
  Table 646 p.591-592.
- 2N3904/D Rev. 3 (October 2024), BC550/D Rev. 6 (February 2026), PN2222/D Rev. 2
  (November 2018), P2N2222A/D Rev. 7 (January 2013), onsemi, read 2026-12-23.
- RP2040-Zero: drawing, pinout, schematic and STEP of Waveshare, read 2026-12-23.
- Capacitors: KEMET C1050 (2025-08-05), read 2026-12-23.
- Order of the lines: `ma120x0p.c` of the Raspberry Pi Linux kernel.
- AMP Pro 55 × 65 mm, header at the edge, capacitors 13.7 mm above the circuit: measured on the
  amp, 2026-12-22 and 2026-12-23.
- Dimensions of the wing (22 mm, 65 mm, Z 61.1 to 62.7, 6 mm): study of enclosure A, 2026-12-23,
  not yet checked on a printed part.
