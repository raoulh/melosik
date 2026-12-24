# Power supply and battery

## Principle

Three 18650 cells in series supply the two rails: 9 to 12.6 V for the amp, regulated 5 V for
the Luckfox and the screen. The module switches to battery without a break, which keeps the
alarm going during a power cut, and reports the remaining charge over I2C.

```
mains ─▶ 12.6 V 2 A adapter ─▶ DC jack ─▶ UPS Module 3S ─┬─▶ battery output 9 to 12.6 V ─▶ 3.15 A fuse ─▶ amp (terminal)
                                          3 × 18650       ├─▶ 5 V 5 A (2×4 connector) ─▶ Luckfox, screen
                                          INA219          └─▶ I2C (same connector) ─▶ Luckfox
```

## UPS Module 3S

Waveshare board, also sold under the LAFVIN brand (same board in appearance, identical
photos; not verified on a real unit).

| Item | Value | Source |
|---|---|---|
| Board | 60 × 93 mm | Waveshare CAD |
| Height | 23.1 mm with the cell holder, about 4 mm underneath | Waveshare CAD; underside **to be measured** |
| Mounting | 4 holes Ø3, 46 × 86 mm spacing | Waveshare CAD |
| Cells | 3 × 18650 in series, not supplied, about 32 Wh | Waveshare wiki |
| Battery output | XH2.54 connector marked BAT, 9 to 12.6 V, 2 A per the wiki; cut by the SWITCH connector, no fuse on it | Waveshare wiki, UPS schematic |
| 5 V output | 5 V 5 A, on USB-C and on a pin connector | Waveshare wiki |
| Gauge | INA219 on I2C (voltage, current) | Waveshare wiki |
| Input | 5.5 × 2.1 DC jack, push-button switch | Waveshare wiki |
| Price | $21.99 (Waveshare); €28 (LAFVIN, Amazon) | read in Dec 2026 |

Implementation points:

- **Cells without a protection circuit, 67 mm long at most**: a protected cell is too long for
  the holder.
- When first connecting the cells, press BOOT (Waveshare wiki).
- The DC jack and the switch are delivered on cables of about 15 cm: they mount on the back
  plate of the drawer, the jack in the niche of the rear cap, the switch behind the cap, which comes
  off to reach it. Their sizes are **to be measured** (plan.py uses holes of Ø10.9 and Ø16 meanwhile):
  [largest sizes accepted](enclosure-a.md#jack-and-switch).
- The 5 V and the gauge's I2C go from the 2×4 connector to the Luckfox pins. A USB-C cable
  would have no room to bend in front of the board.
- The I2C lines of the 2×4 connector go through level shifters with 4.7 kΩ pull-ups (R32,
  R34) to a VCC chosen by the solder jumper JPAD3 (3V3, VCC or 5V; UPS schematic). The
  Luckfox pins are 3.3 V: **JPAD3 must be on 3V3**. Its factory position, on the Waveshare
  board and on the clone, is not known: measure idle SCL and SDA on the connector (at most
  3.3 V) before wiring them to the Luckfox.
- The amp takes the battery output on its screw terminal, not on its jack:
  [Battery to amp](#battery-to-amp).

## Battery to amp

Retained: AWG 22 wire (0.33 mm²) on a pre-crimped JST XH lead, a 3.15 A time-lag ceramic 5 × 20 mm
fuse in an in-line holder on the plus wire. The place and the route are in
[enclosure-a.md](enclosure-a.md#wires-and-fuse-of-the-amp), the references and the prices in
[bom.md](bom.md#battery-to-amp).

### Current

The current is highest with the battery low. The limiter of the bridge is set so that the speaker
gets 12 W into 4 Ω at most.

| Case | Current | From |
|---|---|---|
| 12 W into 4 Ω at 9 V, continuous sine | 1.7 A at 80 % efficiency, 1.8 A at 74 % | 12 W / efficiency / 9 V |
| Peak of a full-scale signal, limiter off, 12.6 V | 3.0 A | 12.6 V / (4 Ω + about 0.25 Ω of amp and wires) |
| Clipped square wave, limiter off, 12.6 V | 3.0 A continuous | same |
| Same, on the 3 Ω DC resistance of the speaker | 3.9 A | 12.6 V / (3 Ω + 0.25 Ω) |

- Efficiency: MA12070P datasheet V1.1, figures 14-9 to 14-12, 4 Ω + 22 µH, read at about 12 W:
  80 % in power modes PMP0 and PMP1, 74 % in PMP2, 83 to 84 % in PMP4. These curves are at 21 V,
  the lowest supply it plots: **nothing is published at 9 to 12.6 V**. 74 % is taken.
- 9 V cannot give 12 W unclipped into 4 Ω: that takes a peak of 9.8 V. The first line is a bound.
- The 2 A of the wiki hold for the sine under the limiter. They do not hold for a clipped signal
  without it: such a signal is a fault, not a use.

### Connector and wire

| Item | Value | Source |
|---|---|---|
| Connector of the module | JST XH type, 2 pins, 2.5 mm pitch, sold as "XH2.54" | Waveshare wiki, JST XH datasheet |
| Contact | 3 A with AWG 22, 10 mΩ at most new, 20 mΩ after the tests | JST XH datasheet |
| Wire the contact takes | AWG 28 to 22, 0.33 mm² at most, insulation Ø1.9 at most | JST XH datasheet |
| AWG 22 copper wire | 59.4 mΩ/m, 11 A in free air at 30 °C | Belden 9921, used as the reference |

AWG 22 is the largest wire the contact takes. The 2 × 0.75 mm² cable of the speaker does not fit it.
The connector on the module is taken as a genuine JST one: its maker is not published.

Voltage lost, 547 mm of wire out and back (longest route in the 3D model):

| Part | Resistance |
|---|---|
| Wire, 547 mm | 33 mΩ |
| Fuse, cold | 28 mΩ |
| Holder | 5 mΩ at most |
| Two XH contacts | 20 to 40 mΩ |
| **Total** | **86 to 106 mΩ** |

That is 0.16 to 0.19 V at 1.8 A, 0.26 to 0.32 V at 3 A: 2 % of a 9 V battery at the current of the
limiter. The amp stops at 4.1 V (undervoltage lockout, MA12070P datasheet).

### Why the module does not protect the wire

The S-8254A of the module cuts the battery on overcurrent. It is there for the cells:

| Threshold | Trips at | Delay |
|---|---|---|
| Overcurrent 1, 0.05 to 0.30 V by variant | 5 to 30 A | 0.11 to 0.33 s, with the 2.2 µF of the schematic |
| Overcurrent 2, 0.5 V | about 50 A | 1 ms |

These currents take a 10 mΩ sense resistor, two parts marked R020 in parallel on a photo of the board.
The schematic draws two 10 mΩ parts, which doubles the currents. The variant of the chip is not known. A
fault of 5 to 10 A may therefore last. The 3 A resettable fuse of the schematic is on the charge
input, not on this output.

### Fuse

Littelfuse 215, 3.15 A, 5 × 20 mm, ceramic, time-lag (IEC 60127-2, sheet 5), code 0215 3.15.

| Item | Value (datasheet) |
|---|---|
| Holds | 4.7 A (150 %) for 60 min at least |
| Opens | 6.6 A (210 %): within 30 min; 8.7 A (275 %): 0.75 to 80 s; 12.6 A (400 %): 0.095 to 5 s; 31.5 A (1000 %): 10 to 150 ms |
| Breaking capacity | 1500 A at 250 V AC. In DC, 1000 A at 72 V is published for 4 to 6.3 A only, **nothing for 3.15 A** |
| Cold resistance | 28.3 mΩ |
| Melting I²t | 43 A²s |

- **Rating**: above the 3.0 A of a clipped signal, so it does not blow in use. It does not hold the XH
  contact to its 3 A: between 3.15 and 6.6 A the contact is over its rating and the fuse is slow. This
  needs the limiter off and a clipped signal, or a fault in the amp.
- **The wire is protected**: the longest overloads, 6.6 A for 30 min and 8.7 A for 80 s, stay under the
  11 A of the reference wire. In a dead short, 31.5 A for 150 ms (149 A²s) heats AWG 22 copper by 8 °C,
  without counting any cooling.
- **Ceramic, not glass**: a glass fuse of this size breaks 35 A. Three 18650 cells in a dead short can
  give more; their current is not measured. The missing DC figure is accepted: 12.6 V is far under
  the 72 V of the neighbouring ratings of the same series.
- **Inrush**: the capacitors of the amp charge when the switch of the module closes. The capacitance of
  the AMP Pro is not published: **to be measured** (read the marking of the large capacitors, add them
  up). The energy they put in the fuse is C·V² / 2R, all of it if the fuse is alone in the circuit with
  a resistance R. With R = 0.1 Ω (wires and fuse, without the cells) the fuse melts from about
  54 000 µF at 12.6 V. Up to 10 000 µF it sees less than a fifth of its melting I²t. Beyond, the inrush
  may also last over 1 ms above 50 A and make the module cut: do not switch on, report it first.

### Checks before the first power-up on battery

With a multimeter. **The amp is never plugged or unplugged live**: its manual forbids it, and says that
the board can burn. The switch of the module is off for every step that touches a wire.

1. On the lead alone, before it is plugged: continuity of each wire from its XH contact to its free
   end, and none between the two wires.
2. With the fuse in its holder: less than 1 Ω from the XH contact to the end of the fused wire (the
   leads of the meter count for most of it). Without the fuse: open circuit.
3. Switch off, plug the lead on **BAT**, the amp not connected, the two free ends held apart (one in a
   terminal block, or taped). BAT, SWITCH, INPUT and 5V have the same connector: read the marking.
4. Switch on. DC volts, red probe on the end of the **fused** wire, black on the other: **+9 to
   +12.6 V**. A minus sign means that the lead is crossed: switch off, swap the contacts in the housing,
   and start again. The colours of a bought lead prove nothing. The schematic puts minus on pin 1 and
   plus on pin 2 of the connector.
5. Switch off. Check that the voltage at the free ends is back under 1 V.
6. On the amp alone, ohms between pin 1 and pin 2 of its green terminal: the value rises while the
   capacitors charge. A value that stays under a few ohms is a short: do not go on.
7. Screw the **fused wire on pin 1 (+)** and the other on **pin 2 (−)** of the green terminal, the end next to
   the jack. Pull on each wire. Read the voltage direction again on the screws in step 8.
8. Keep the speaker disconnected. Switch on: +9 to +12.6 V from pin 1 to pin 2, the fuse holder and the
   wires stay cold. Then switch off and connect the speaker.

If the fuse blows at step 8, do not put a larger one: switch off and look for the short.

## Gauge

| Item | Value | Source |
|---|---|---|
| Bus | I2C2 of the Luckfox, header 1 pins 3 and 5 ([controls.md](controls.md#pins)) | device tree |
| Address | 0x41 | UPS schematic ("INA219 0x41"); Waveshare demo `INA219.py` (code archive of 2024-07-22) |
| Shunt | R2, 10 mΩ, declared as `shunt-resistor = <10000>` (µΩ). The schematic draws R2 as 0.1 Ω, see below | part: UPS schematic; value: Waveshare demo (0.01 Ω), marking R010 on the photo of the product page |
| Linux | kernel `ina2xx` hwmon driver, device `ina219`: `in1_input` (bus voltage, mV), `curr1_input` (mA) | device tree, board config |

Three readings of R2, which do not agree:

| Where | R2 |
|---|---|
| Waveshare schematic | 0.1 Ω, 1 % |
| Waveshare demo `INA219.py` | 0.01 Ω |
| photo of the product page, marking | R010, i.e. 10 mΩ |

10 mΩ is kept: the photo shows the part fitted on a Waveshare module, and the maker's own code
computes its currents with that value; only the drawing differs. This is not a reading of the unit in hand:
**read the marking of its R2 before trusting any current**. With 0.1 Ω on the board and 10 mΩ
declared, every current would read ten times too high.

R21 and R22 are not the shunt of the gauge: they are the sense resistors of the
[battery protection](#why-the-module-does-not-protect-the-wire).

The LAFVIN unit is a clone: its address, its shunt and the sign of its current are **to be
checked** on the board: `i2cdetect -y 2`; the marking of R2 (R010 is 10 mΩ, R100 is 0.1 Ω);
`curr1_input` against a meter on a known load, on mains and on battery. `shunt_resistor` in sysfs
only gives back the declared value.

For the app (`[battery]` of the board config):

- Charge: linear between 9.0 V (empty, 3.0 V per cell) and 12.6 V (full, 4.2 V per cell),
  as in the Waveshare demo (`(V − 9) / 3.6`). Coarse under load: the amp's peaks pull the
  voltage down.
- Mains or battery: the module gives no mains signal. The app reads the current, its sign set
  by `current_sign` (positive while charging is assumed, **to be checked**: it depends on the
  shunt orientation): a discharge beyond a small threshold means battery,
  anything else (charging, or full and idle on mains) means mains.

## Mains adapter

12.6 V, 2 A, 5.5 × 2.1 plug. Model not chosen, price estimated at €10.

## The amp over the whole discharge

The battery output goes from 12.6 V (full charge) to about 9 V (end of discharge, 3 V per
cell). HiFiBerry states the Amp4 for 12 to 24 V and advises 12 to 20 V into 4 Ω.

**To be checked** on a real unit: behaviour of the Amp4 under 12 V (cutoff, protection,
distortion). If it drops out, two ways out: the Innomaker AMP Pro, stated from 9 V, or the
Louder Raspberry HAT. See [audio.md](audio.md).

## Power draw

Not measured. Concept page estimates: under 1 W idle for the Pico Ultra W, about 1 W for the
Lyra. The screen, the idle amp and the module's efficiency remain to be measured before
announcing a battery runtime.

## PoE

The Luckfox PoE module supplies only 5 V and 12.5 W: too little for a 12 V amp. With the
battery, the device uses a mains adapter.

A battery-less version can keep PoE:

- a 12 V PoE splitter for the amp, and the 5 V from a regulator;
- or everything at 5 V, with a MAX98357A (3 W, no DSP) or the Infineon board with a boost
  converter (7 W continuous, uncertain stock), throttling its limiter so that peaks do not make
  the 5 V shared with the board and the screen sag.

PoE or battery choice: open.

## Sources

- Waveshare UPS Module 3S wiki: https://www.waveshare.com/wiki/UPS_Module_3S; the UPS
  schematic is linked from it (read 2026-12-19)
- Product page: https://www.waveshare.com/ups-module-3s.htm (photos of the board read 2026-12-24)
- Dimensions: https://www.waveshare.com/img/devkit/accBoard/UPS-Module-3S/UPS-Module-3S-details-size.jpg
- Luckfox PoE module: https://wiki.luckfox.com/Luckfox-PoE-Module
- Waveshare demo code: https://files.waveshare.com/upload/e/ea/UPS_Module_3S_Code.zip
- UPS schematic: https://files.waveshare.com/wiki/UPS%20Module%203S/Ups01.pdf (read 2026-12-24)
- S-8254A, overcurrent protection:
  https://www.ablic.com/en/doc/datasheet/battery_protection/S8254A_E.pdf (Rev. 5.4, read 2026-12-24)
- MA12070P efficiency and undervoltage lockout: datasheet V1.1, link in [audio.md](audio.md)
- AMP Pro terminal and warnings: manual V1.2, https://github.com/INNO-MAKER/AMP-Pro (read 2026-12-24)
- JST XH: https://pcb.mit.edu/labs/lab_01_Altium/eXH.pdf (copy of the JST datasheet, read 2026-12-24)
- AWG 22 wire: Belden 9921, https://catalog.belden.com/techdata/EN/9921_techdata.pdf (read 2026-12-24)
- Fuse: Littelfuse 215, https://elog.ph.ed.ac.uk/AIDA/180623_023435/2290195.pdf (copy of the datasheet,
  marked "Revised: 01/12/17", read 2026-12-24)
- Holder: ESKA 121710,
  https://cdn-reichelt.de/documents/datenblatt/C400/ESKA-SICHERUNGSHALTER.pdf (read 2026-12-24)
- Glass fuses that break 35 A: ESKA 522.022, Schurter 0001.2509, Reichelt pages (read 2026-12-24)
