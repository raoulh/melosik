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

The unit in hand is a LAFVIN "UPS Module 3S". It has the functions and the connectors of the Waveshare module
of the same name but **not its size**: the board is 14.5 mm longer and its holes are elsewhere. Sizes below are
those of the LAFVIN; the CAD file of Waveshare does not describe it.

| Item | Value | Source |
|---|---|---|
| Board | 60 × 107.5 mm | measured on the part, 2026-12-27 |
| Height | 24 mm, cell holder and parts underneath included, 2 mm of it underneath | measured on the part, 2026-12-27 |
| Mounting | 4 holes Ø2.9, 52 × 99.1 mm between centres (102 mm outer edge to outer edge along the length) | measured on the part, 2026-12-27 |
| Places on the board | XH connectors on one short edge, BOOT near one long edge, 2×4 connector near the other | photos of the part, ±0.5 mm: [`dims.py`](../../hw/enclosure-a/dims.py) |
| Cells | 3 × 18650 in series, not supplied, about 32 Wh | Waveshare wiki |
| Battery output | XH2.54 connector marked BAT, 9 to 12.6 V, 2 A per the wiki; 8.2 V measured when the power went off ([below](#the-amp-over-the-whole-discharge)); cut by the SWITCH connector, no fuse on it | Waveshare wiki, UPS schematic; measured on the board, 2026-12-29 |
| 5 V output | 5 V 5 A, on USB-C and on a pin connector | Waveshare wiki |
| Gauge | INA219 on I2C (voltage, current) | Waveshare wiki |
| Input | 5.5 × 2.1 DC jack, push-button switch | Waveshare wiki |
| Price | $21.99 (Waveshare); €28 (LAFVIN, Amazon) | read in Dec 2026 |

Implementation points:

- **Cells without a protection circuit, 67 mm long at most**: a protected cell is too long for
  the holder.
- When first connecting the cells, press BOOT (Waveshare wiki). In the drawer BOOT is under the tray of the
  amp: the cells go in and BOOT is pressed **before** the module goes in the drawer.
- The DC jack and the switch are delivered on cables of about 15 cm: they mount on the back
  plate of the drawer, the jack in the niche of the rear cap, the switch behind the cap, which comes
  off to reach it. The jack came without a nut: its flange is held in a pocket of the
  drawer by a printed key; the switch has its nut, in a hole of Ø11.7: [jack and
  switch](enclosure-a.md#jack-and-switch).
- An acrylic plate, 1.8 mm thick, comes with the module on four nylon standoffs of 20 mm. It bears on the three cells and
  holds them, on the table and in the drawer: [plate of the cells](enclosure-a.md#plate-of-the-cells).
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
low until the amp is supplied ([supply order](audio.md#bridge-board)). **Not yet checked on the board**: until
[the bench protocol](../../src/bridge/README.md#supplies-in-any-order) has passed, keep the order, leave the 5V
and 2×4 connectors of the module free, and do not use the radio closed.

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

Voltage lost, 513 mm of wire out and back (route in the 3D model, ends included):

| Part | Resistance |
|---|---|
| Wire, 513 mm | 30 mΩ |
| Fuse, cold | 28 mΩ |
| Holder | 5 mΩ at most |
| Two XH contacts | 20 to 40 mΩ |
| **Total** | **83 to 103 mΩ** |

That is 0.15 to 0.19 V at 1.8 A, 0.25 to 0.31 V at 3 A: 2 % of a 9 V battery at the current of the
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
- **Inrush**: the capacitors of the amp charge when the switch of the module closes. The AMP Pro carries
  4 × 220 µF, **880 µF** in all (marking read on the board, 2026-12-27; its small ceramic capacitors are not
  counted). The I²t they put through the fuse is C·V² / 2R, with R the resistance of the circuit. With
  R = 0.1 Ω (wires and fuse, without the cells) and 12.6 V, that is about **0.7 A²s**, under 2 % of the
  43 A²s that melt the fuse. The limit is a fifth of the melting I²t, about 10 000 µF. For a fuse whose
  melting I²t is not published it is 4 000 µF, taken from a fast glass one (Littelfuse 217, 3.15 A,
  18.2 A²s): 880 µF is under both.
- **The module may still cut on the inrush**: its overcurrent levels 2 and 3 trip in 0.1 to 1.6 ms, and the
  charge lasts a few tenths of a millisecond, so the calculation does not settle it. **To be seen** at the
  first voltage. Such a cut harms nothing; step 9 below says how to release it.

### Checks before the first power-up on battery

They take a multimeter, on the table, the drawer outside the enclosure. Follow the order. When a reading is
not the one given, do what the step says for it and do not go on.

**The amp is never plugged or unplugged live**: its manual forbids it, and says that the board can burn.
No source says that it survives a supply the wrong way round either: the wires are proved before it gets any
voltage. The bridge board stays on the header of the amp, without its USB cable: it touches none of the header
pins 1, 2, 4 and 17, so it changes no reading between the two supply terminals.

"Module" is the UPS module, "switch" the push-button of the module, "pin 1" and "pin 2" those of the green
terminal of the amp. "No reading" is what the meter shows with its probes in the air, often "OL".

0. **Everything unplugged, the module out of the drawer.** All of this stays so to the end of step 10, except
   what a step asks to change:
   - USB-C cable out of the RP2040-Zero, Luckfox off;
   - 12 V lab supply off, its wires removed from the amp;
   - nothing in the DC jack of the amp, nothing in its green terminal: no supply wire, no speaker;
   - mains adapter unplugged from the module, nothing on its 5V connector nor on its 2×4 connector;
   - the cells are in the module and none of its WARNING LEDs is lit. One lit: a cell is the wrong way
     round, take it out;
   - the [plate](enclosure-a.md#plate-of-the-cells) supplied with the module is on its four standoffs, its screws in: **a cell pushed
     by a finger does not move**. A cell that leaves its contacts cuts everything at once, and no signal of the
     module announces it;
   - then press **BOOT** once, on the long edge of the module: in the drawer it is out of reach;
   - the cable of the push-button is on the connector marked **SWITCH**, and the switch is **off**;
   - red lead of the meter in the socket marked **V/Ω**, never in the 10 A one: there the meter is a short
     circuit.

   The module may now go in the drawer: [assembly order](enclosure-a.md#assembly-order), step 9. The plate of
   the cells and its standoffs come off just before; it goes back just after, on the two front ones.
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
     holder, less than 1 Ω; it blows if the bare ends have touched), at the plug of the push-button. Then
     switch on again. Still 0 V: press BOOT, [the module out of the drawer](#the-module-stays-off). 0 V
     again: stop, report it.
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
   - Count the large capacitors and read the µF printed on them: 4 × 220 µF, **880 µF** in all, was read on
     2026-12-27. Another count or another value: add them up, and over **4 000 µF** go no further and report
     it ([inrush](#fuse)).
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
     GND on the 2×4 connector is the same ground, within reach from the front of the drawer.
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
     when the capacitors charged, which harms nothing. Put the fuse back as above and switch on again. Still
     0 V: press BOOT, [the module out of the drawer](#the-module-stays-off). Still 0 V after that, or it cuts again:
     switch off, stop, report it.
10. **The speaker.** Switch off. DC volts between pins 1 and 2: **wait for under 1 V** (time **to be
    measured**), then connect the speaker to its two terminals, among pins 3 to 6: never on
    the two marked "+" and "−" at step 6. Never join pins 1 and 2 to go faster.
    Steady above 8 V: the switch is not off. If the speaker is already in the enclosure, this step waits for
    the drawer to go in, with the same reading.
    By then the Luckfox and its cable may be in the drawer, the USB-C plugged in the RP2040-Zero: that is allowed as
    long as nothing powers the Luckfox (2×4 connector free or switch off, no other USB cable, no PoE).

**From then on, every time: the amp first, the USB next. To stop: the USB first, the amp next.** The USB-C cable
goes in the RP2040-Zero only once the amp has its voltage, and comes out before the switch goes off: a bridge
board powered in front of an amp that is off can push current into it. The rule holds until
[the bench protocol](../../src/bridge/README.md#supplies-in-any-order) of its firmware has passed.

**It can be kept on the table only.** In the assembled radio the USB-C stays plugged behind the screwed
drawer, and one switch turns on the amp and the 5 V of the Luckfox, so of the bridge board, at the same time.
The answer is in the firmware ([Battery to amp](#battery-to-amp)), not yet checked on the board: **do not use the
radio closed before that protocol has passed**.

The first time the bridge board itself runs has its own list:
[Before the first power-up](../../hw/bridge-board/README.md#before-the-first-power-up).

Before any later work on the terminal, the amp or the fuse: USB out, mains adapter out, switch off, under 1 V
between pins 1 and 2. If a supply wire has moved, take the fuse out and do steps 7 to 10 again.

#### The module stays off

BOOT wakes the module after its cells are fitted, or perhaps after it has cut by itself; the second is **to be
checked** on this module. It is on the left long edge, under the tray of the amp, 3.5 mm behind the front edge of
that tray: no finger reaches it in the drawer.

1. Mains adapter unplugged, switch off, fuse out.
2. Take the module out of the drawer: [the gestures](enclosure-a.md#assembly-order), end of step 9. The amp
   stays in place. Lay the two supply wires aside, their ends still on the amp.
3. No WARNING LED lit, then press BOOT once.
4. Put the module back, then the [plate of its cells](enclosure-a.md#plate-of-the-cells), the lead still off BAT, and start again at step 3. If the supply wires are already on
   the amp, the fuse stays out: plug the lead on BAT, then steps 8 and 9.

## Gauge

| Item | Value | Source |
|---|---|---|
| Bus | I2C2 of the Luckfox, header 1 pins 3 and 5 ([controls.md](controls.md#pins)) | device tree |
| Address | 0x41 | read on the board, 2026-12-26; same in the UPS schematic and the Waveshare demo |
| Shunt | R2, 10 mΩ, declared as `shunt-resistor = <10000>` (µΩ) | marking R010 read on the part, 2026-12-26 |
| Sign | positive while charging, negative on battery | read on the board, 2026-12-26 |
| Linux | kernel `ina2xx` hwmon driver, device `ina219`: `in1_input` (bus voltage, mV), `curr1_input` (mA) | device tree, board config |

The Waveshare schematic draws R2 as 0.1 Ω, 1 %. The part fitted is 10 mΩ, as in the Waveshare demo: the
currents read are right as they are. R2 is also in the path from the battery to the amp: 30 mV at 3 A.

R21 and R22 are not the shunt of the gauge: they are the sense resistors of the
[battery protection](#why-the-module-does-not-protect-the-wire).

Read on the board on 2026-12-26: +1.6 A while charging, at 11.71 to 11.73 V. The module on at power-up, the
driver binds by itself. The current was not compared with a meter. `shunt_resistor` in sysfs only gives back the
declared value.

For the app (`[battery]` of the board config):

- Charge: the discharge curve `curve_mv`, eleven voltages under load from 0 to 100 %, and not
  the line of the Waveshare demo (`(V − 9) / 3.6`). The charger stops at 12.51 V and a full pack
  under load is at about 12.26 V, both read on the board: 12.6 V is never seen. The amp's peaks pull
  the voltage down.
- Measured on the board, 2026-12-28/29, on one full discharge: 3.6 Ah from 100 % (12.26 V) to 0 %
  (8.5 V), in about 18 h at 0.2 A on average; the power went off 12 minutes later, at 8.2 V. The record
  has one hole, whose 0.12 Ah and 37 minutes are estimated:
  [system.md](../software/system.md#discharge-curve-of-the-battery).
- Mains or battery: the module gives no mains signal. The app reads the current, its sign set
  by `current_sign` (positive while charging, read on the board): a discharge beyond 50 mA means battery,
  anything else (charging, or full and idle on mains) means mains. Full on mains, the gauge was read
  from −9 to +18 mA.

## Mains adapter

12.6 V, 2 A, 5.5 × 2.1 plug. Model not chosen, price estimated at €10. The radio without a battery takes
[another one](#adapter), 12 V with the same plug: do not exchange them.

## The amp over the whole discharge

The battery output goes from 12.5 V (full charge) to 8.2 V, where the power went off in the discharge
measured on 2026-12-28/29. It was under 9 V for the last 50 minutes. HiFiBerry states the Amp4 for
12 to 24 V and advises 12 to 20 V into 4 Ω.

**To be checked** on a real unit: behaviour of the Amp4 under 12 V (cutoff, protection,
distortion). If it drops out, two ways out: the Innomaker AMP Pro, stated from 9 V, or the
Louder Raspberry HAT. See [audio.md](audio.md).

## Power draw

Whole radio on the cells, read by the gauge during the discharge of 2026-12-28/29: 0.20 A on average
with the light at full, 0.17 A with it dimmed. What was playing is not in the record.

The parts are not measured one by one. Concept page estimates: under 1 W idle for the Pico Ultra W,
about 1 W for the Lyra. The screen, the idle amp and the module's efficiency remain to be measured
before announcing a battery runtime.

## Radio without a battery

The radio of D-68: 12 V from a mains adapter to the amp, and the amp feeds everything else by the 5 V of its
40-pin header. No battery module, no charger, no switch, no gauge. A power cut stops it: no alarm then.

```
mains ─▶ 12 V 3 A adapter ─▶ panel jack ─▶ Amp4 (terminal) ─▶ 5 V of its header ─▶ bridge board ─▶ Luckfox, screen
```

**The two adapters have the same plug and are not interchangeable.** The 12.6 V one charges cells; the 12 V
one does not charge them, and its plug enters the battery radio just as well. Mark each adapter and each
radio.

### Adapter

Mean Well GST36E12-P1J, decided (D-68): 12 V, 3 A, plug 5.5 × 2.1 × 11 mm, centre positive. It limits its
overload at 110 to 150 % of its rating, by hiccup, and starts again by itself (datasheet, read 2027-01-01).
Another 12 V adapter may replace it only if its datasheet states an overload limit of 5 A at most and the same
plug.

**Its jack is not that of the battery module**: Same Sky PJ-005A, 24 V, 5 A, decided too. The plug fits, by
both datasheets:

| | Plug of the adapter | Jack | Left |
|---|---|---|---|
| Outside | Ø5.5 | bore Ø5.70 ± 0.1 | 0.1 to 0.3 mm |
| Inside | Ø2.1 | pin Ø2.0, +0/−0.1 | 0.1 to 0.2 mm |
| Length | 11 ± 0.5 mm | takes 10.1 mm | the barrel goes to the end; its grip stops 0.4 to 1.4 mm before the jack |
| Polarity | centre plus | terminal 1 is the pin | **1 is plus, 2 is minus, 3 stays free** |

Its seat is in [enclosure-a.md](enclosure-a.md#jack-of-that-drawer), its price in
[bom.md](bom.md#radio-without-a-battery).

### No fuse

The 3.15 A fuse of the other radio is there because a [3S pack gives tens of
amperes](#why-the-module-does-not-protect-the-wire) into a short circuit. Here the source limits itself:

- at most 3 × 1.5 = 4.5 A, then cuts and retries (Mean Well datasheet);
- the AWG 22 wire takes 11 A in free air (Belden 9921): 4.5 A does not harm it;
- a 3.15 A time-lag fuse would not even blow: 4.5 A is 1.43 times its rating, and the 215 series holds 1.5
  times for an hour at least (Littelfuse 215);
- the jack carries 5 A (Same Sky PJ-005A): 4.5 A does not harm it either, even if it lasts.

So no fuse, **as long as the adapter is one that limits its current at 5 A or less**. A fault that stays shows
as a radio that does not start.

This covers the 12 V only. Behind the converter of the amp, a short on the 5 V wires (AWG 28, JST SH contacts) sees
a current limit that HiFiBerry does not publish. **Before the first start with these wires, check with an ohmmeter
that 5 V and GND are not shorted**, and never try a short on purpose.

### Budget

| Rail | Draw | Source |
|---|---|---|
| 12 V, amp at 14 W into 4 Ω, one channel | 1.3 to 1.4 A | 14 W (HiFiBerry) at 85 to 90 % (estimated) |
| 12 V, for the 5 V loads | 0.2 A | whole battery radio: 0.20 A at about 11 V on average, [measured](#power-draw); it includes an amp |
| **12 V, total on a full sine** | **about 1.6 A** | half of the 3 A of the adapter |
| 5 V, Luckfox, screen and bridge together | 0.45 A on average at most, peaks **to be measured** | the same 2.2 W, all counted on the 5 V |

| Amp | 12 V input | 5 V it gives | Source, read 2027-01-01 |
|---|---|---|---|
| HiFiBerry Amp4 | 12 to 24 V, 12 to 20 V advised | "powerful enough for any Pi up to the Pi4B"; displays and disks "might require an external power supply"; **no current published** | [datasheet](https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/) |
| Innomaker AMP Pro | 9 to 24 V | feeds the Raspberry Pi; **no current published** | [readme](https://github.com/INNO-MAKER/AMP-Pro) |
| HiFiBerry Amp4 Pro, for comparison | - | up to 5 A | [datasheet](https://www.hifiberry.com/docs/data-sheets/datasheet-amp4-pro/) |

HiFiBerry also writes that a board "might become unstable if too much additional current is drawn" from the
5 V of the header ([page](https://hifiberry.com/?p=199816)). Nothing published forbids this use, nothing
proves it: the measurement decides.

### What to measure on the first Amp4

On the table, drawer out, with the 12 V adapter and a multimeter. Stop at the first value outside its limit.

1. **Terminal, amp not connected**: 12 V, and which wire is plus.
2. **Amp alone**: between pins 2 and 6 of its header, 4.75 to 5.25 V. The same after 10 minutes.
3. **Ends of the 5 V wires**, bridge board on, Luckfox not connected: 5 V on pins 2 and 4, GND on 6.
4. **Luckfox, screen at full brightness, Wi-Fi on**, the ammeter in series in the 5 V wires: average, and
   maximum. Then the voltage on pins 2 and 6 of the Luckfox: 4.75 V at least.
5. **The same while it plays loud**, one hour: voltage again, no restart of the Luckfox, no cut of the
   sound. Temperature of the 5 V converter of the amp, by a probe: write it down, no limit is published.

4.75 V is the lower limit of a USB host port; the Luckfox and the screen publish none.

### If the 5 V is too weak

A small 12 V to 5 V converter takes over, fed from the same terminal: its place, 60 × 25 × 16 mm, is kept
free under the upper tray. The 5 V of the amp then stays on its header and **must not meet that of the
converter**: the 5 V wires leave the bridge board, and only GND stays common. No converter is chosen.

### PoE in that place

A module of about 60 × 25 × 16 mm fits there, 2 mm from the drawer on every side. What it would need on the
network socket, its heat and its connectors are not studied. Filled, this place hides BOOT and RUN from a
finger; the USB-C plug still enters.

## PoE

The Luckfox PoE module supplies only 5 V and 12.5 W: too little for a 12 V amp. With the
battery, the device uses a mains adapter.

A battery-less version can keep PoE:

- a 12 V PoE splitter for the amp, and the 5 V from a regulator;
- or everything at 5 V, with a MAX98357A (3 W, no DSP) or the Infineon board with a boost
  converter (7 W continuous, uncertain stock), throttling its limiter so that peaks do not make
  the 5 V shared with the board and the screen sag.

Radios without a battery are decided, on a 12 V adapter (D-68). PoE goes inside only if a small module fits:
[the place kept for it](#poe-in-that-place).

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
- Fast glass fuse taken for the lower limit: Littelfuse 217, 3.15 A, 18.2 A²s,
  https://mouser.com/datasheet/2/240/227-1317328.pdf (read through a search result, 2026-12-27)
- Holder: ESKA 121710,
  https://cdn-reichelt.de/documents/datenblatt/C400/ESKA-SICHERUNGSHALTER.pdf (read 2026-12-24)
- Mean Well GST36E12: [datasheet of the GST36E series](https://meanwellaustralia.com.au/sites/default/files/2024-11/MEAN%20WELL%20GST36E%20Data%20Sheet.pdf)
  (read 2027-01-01)
- Panel jack Same Sky PJ-005A: [datasheet](https://www.sameskydevices.com/product/resource/pj-005a.pdf), rev. 1.09
  (read 2027-01-01)
- Amp4 and the 5 V it gives: [datasheet](https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/),
  [warning on the 5 V of the header](https://hifiberry.com/?p=199816) (read 2027-01-01)
- Glass fuses that break 35 A: ESKA 522.022, Schurter 0001.2509, Reichelt pages (read 2026-12-24)
