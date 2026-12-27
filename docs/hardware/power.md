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

The switch of the module cuts BAT and the 5 V together (UPS schematic). In the finished radio it therefore
turns on the amp and the 5 V behind the USB of the bridge board at the same time: the order "amp first, USB
next" cannot be kept by hand there. The radio relies on the firmware of the bridge, which holds its lines
low until the amp is supplied ([supply order](audio.md#bridge-board)). **Not yet checked on the board**: leave
the two supplies separate, and keep the order, until
[the bench protocol](../../src/bridge/README.md#supplies-in-any-order) has passed.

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
| Overcurrent 2, 0.4 to 0.6 V | 40 to 60 A | 0.4 to 1.6 ms |
| Overcurrent 3, output 0.9 to 1.5 V under the battery | not known: depends on the transistors | 0.1 to 0.6 ms |

Voltages and delays: S-8254A datasheet; the last delay is given with a 2000 pF gate.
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
  54 000 µF at 12.6 V. Up to 10 000 µF it sees less than a fifth of its melting I²t. Beyond,
  do not switch on, report it first. The module may cut on the inrush well before that: its overcurrent levels
  2 and 3 trip in 0.1 to 1.6 ms, so a charge shorter than 1 ms or a capacitance under 10 000 µF does not
  rule it out. Such a cut harms nothing; step 9 below says how to release it.

### Checks before the first power-up on battery

They take a multimeter, on the table, the drawer outside the enclosure. Follow the order. When a reading is
not the one given, do what the step says for it and do not go on.

**The amp is never plugged or unplugged live**: its manual forbids it, and says that the board can burn.
No source says that it survives a supply the wrong way round either: the wires are proved before it gets any
voltage. The bridge board stays on the header of the amp, without its USB cable: it touches none of the header
pins 1, 2, 4 and 17, so it changes no reading between the two supply terminals.

"Module" is the UPS module, "switch" the push-button of the module, "pin 1" and "pin 2" those of the green
terminal of the amp. "No reading" is what the meter shows with its probes in the air, often "OL".

0. **Everything unplugged.** All of this stays so to the end of step 10:
   - USB-C cable out of the RP2040-Zero, Luckfox off;
   - 12 V lab supply off, its wires removed from the amp;
   - nothing in the DC jack of the amp, nothing in its green terminal: no supply wire, no speaker;
   - mains adapter unplugged from the module, nothing on its 5V connector nor on its 2×4 connector;
   - the cells are in the module and none of its WARNING LEDs is lit. One lit: a cell is the wrong way
     round, take it out;
   - the cable of the push-button is on the connector marked **SWITCH**, and the switch is **off**;
   - red lead of the meter in the socket marked **V/Ω**, never in the 10 A one: there the meter is a short
     circuit.
1. **The lead alone, plugged nowhere.** Ohms, from each metal contact in the white connector to the bare end
   of its wire: less than 1 Ω. From one bare end to the other: no reading.
   - The tip of a probe may be too thick for the contact: hold a needle against the tip.
   - Anything else: do not use this lead.
2. **The fuse.** Ohms, from the contact in the white connector to the bare end of the wire that goes through
   the fuse holder. Fuse in place: less than 1 Ω, most of it from the leads of the meter. Fuse out: no reading.
   - Still a reading with the fuse out: the holder is bypassed, do not use it.
   - **Put the fuse back and close the holder.**
3. **Plug the lead on BAT**, switch off, the two bare ends held apart (one in a terminal block, or taped).
   BAT, SWITCH, INPUT and 5V have the same connector: read the marking on the board.
   - Before switching on, DC volts between the two bare ends: under 1 V.
   - More: the switch is on, or the lead is not on BAT. Switch off; if the voltage stays, unplug the lead, read
     the marking again and start this step again.
4. **Direction of the voltage.** Switch on. DC volts, red probe on the end of the wire **with the fuse**, black
   on the other: **+9 to +12.6 V**.
   - Right reading: stick a label **"+"** on the end of the wire with the fuse and **"−"** on the other,
     now, before anything else. The colours of a bought lead prove nothing.
   - Minus sign: the lead is crossed. Switch off, unplug it, swap the two contacts in the white connector,
     start again at step 1.
   - 0 V: switch off, then look, in this order, at the marking of the connector (BAT), at the fuse (out of the
     holder, less than 1 Ω; it blows if the bare ends have touched), at the plug of the push-button. If the
     cells have just been fitted, press the BOOT button of the module once. Then switch on again. Still 0 V:
     stop, report it.
   - About 5 V: the lead is on the 5V connector. Switch off, move it to BAT, start again at step 3.
   - Over 12.6 V: switch off and stop there, something is wrong in the module or the meter.
5. **Back to zero.** Switch off, the meter still on the two ends: the voltage falls under 1 V.
   - It may fall slowly, while the capacitors of the module empty themselves (time **to be measured**): wait as
     long as it goes down.
   - It stays steady above 8 V: the switch does not cut this lead, which is therefore not on BAT. Unplug the lead,
     stop, read the marking again, start again at step 3.
   - It stays steady between 1 and 8 V: stop, report it.
6. **The amp alone**, no wire on its green terminal.
   - The USB-C socket of the bridge board is empty. A cable in it: take it out before any reading.
   - DC volts between pins 1 and 2: under 1 V. More: its capacitors are still charged, wait.
   - Turn the board over and read the order of the terminals, printed underneath. Pin 1 is plus and is at the
     end next to the DC jack, pin 2 is minus, just beside it. Mark "+" and "−" on the terminal itself.
   - Ohms, from pin 2 to the metal shell of the USB-C socket of the bridge board, which is the ground of the
     amp: less than 1 Ω. If not, the terminals were counted from the wrong end: stop.
   - Ohms, red probe on pin 1, black on pin 2: the value climbs past 10 Ω while the capacitors charge. It stays
     under 10 Ω: short circuit, stop. No source gives this limit of 10 Ω, it is a choice.
   - No reading at all from the start: the probes do not touch the metal. Tighten the two screws and measure
     again. The same again: stop, report it.
   - Read the µF printed on the large capacitors and add them up. Over **10 000 µF**: go no further and
     report it.
7. **The two wires on the amp.** In this order:
   - switch off, DC volts between the two labelled ends, fuse still in: under 1 V. Otherwise wait, as in step 5;
   - then **take the fuse out**. It stays out to step 9: if the switch is touched, the amp gets nothing;
   - screw the "+" wire on pin 1 and the "−" wire on pin 2. Pull on each. No loose strand may show.
8. **Direction of the wires, before any voltage.** Switch off, fuse out. The ground of the module is taken on
   its free **5V** connector: of its two contacts, the one on the same side as the "−" wire on BAT, beside it.
   "Less than 1 Ω" means steady: a value that starts low and climbs is a capacitor, not a contact.
   - DC volts between the two contacts of that 5V connector: under 1 V. About 5 V: the switch is on, turn it
     off.
   - Ohms, from pin 2 to that ground: less than 1 Ω. If not, try **once** the other contact of the 5V
     connector and keep it for the next lines. Neither gives less than 1 Ω: the wires are wrong. A pin marked
     GND on the 2×4 connector is the same ground, as long as the module is out of the drawer.
   - Ohms, from the metal shell of the USB-C socket of the bridge board to the same ground: less than 1 Ω.
   - Ohms, from pin 1 to the metal contact inside the half of the fuse holder whose wire goes to the amp:
     less than 1 Ω.
   - Ohms, from pin 1 to the ground of the module: the value climbs past 10 Ω, as in step 6.
   - Ohms, red on pin 1, black on pin 2: the value climbs past 10 Ω. It stays lower: a strand joins the two
     terminals.
   - Compare once more: the "+" wire on the terminal marked "+", the "−" wire on the one marked "−".
   - **One line that is not right: unscrew both wires and start again at step 7. No voltage before all are right.**
9. **First voltage on the amp.**
   - DC volts between the two contacts of the 5V connector: under 1 V, so the switch is off. Only then put
     the fuse back and close the holder.
   - Red probe on pin 1, black on pin 2, DC volts. Switch on: **+9 to +12.6 V**. After one minute the wires
     and the holder are still cold.
   - Minus sign, or something hot: switch off at once and stop.
   - 0 V: switch off, take the fuse out, measure it in ohms. Over 1 Ω, it is blown: do not fit a larger one,
     look for the short circuit, start again at step 6. Under 1 Ω, it is good: the module may have cut by itself
     when the capacitors charged, which harms nothing. Put the fuse back as above, press the BOOT button of the
     module (edge opposite its white connectors), switch on again. Not yet tried on this module. Still 0 V, or it
     cuts again: switch off, stop, report it.
10. **The speaker.** Switch off. DC volts between pins 1 and 2: **wait for under 1 V** (time **to be
    measured**), then connect the speaker to its two terminals, among pins 3 to 6: never on
    the two marked "+" and "−" at step 6. Never join pins 1 and 2 to go faster.
    Steady above 8 V: the switch is not off. If the speaker is already in the enclosure, this step waits for
    the drawer to go in, with the same reading.

**From then on, every time: the amp first, the USB next. To stop: the USB first, the amp next.** The USB-C cable
goes in the RP2040-Zero only once the amp has its voltage, and comes out before the switch goes off: a bridge
board powered in front of an amp that is off can push current into it. This holds until
[the bench protocol](../../src/bridge/README.md#supplies-in-any-order) of its firmware has passed. The first time the bridge board itself
runs has its own list: [Before the first power-up](../../hw/bridge-board/README.md#before-the-first-power-up).

Before any later work on the terminal, the amp or the fuse: USB out, mains adapter out, switch off, under 1 V
between pins 1 and 2. If a supply wire has moved, take the fuse out and do steps 7 to 10 again.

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
declared, every current would read ten times too high. R2 is also in the path from the battery to the amp:
at 0.1 Ω it would take 0.3 V more from the amp at 3 A.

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
- AMP Pro terminal, its order printed under the board, and warnings: readme and manual V1.2,
  https://github.com/INNO-MAKER/AMP-Pro (read 2026-12-24)
- JST XH: https://pcb.mit.edu/labs/lab_01_Altium/eXH.pdf (copy of the JST datasheet, read 2026-12-24)
- AWG 22 wire: Belden 9921, https://catalog.belden.com/techdata/EN/9921_techdata.pdf (read 2026-12-24)
- Fuse: Littelfuse 215, https://elog.ph.ed.ac.uk/AIDA/180623_023435/2290195.pdf (copy of the datasheet,
  marked "Revised: 01/12/17", read 2026-12-24)
- Holder: ESKA 121710,
  https://cdn-reichelt.de/documents/datenblatt/C400/ESKA-SICHERUNGSHALTER.pdf (read 2026-12-24)
- Glass fuses that break 35 A: ESKA 522.022, Schurter 0001.2509, Reichelt pages (read 2026-12-24)
