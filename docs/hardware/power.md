# Power supply and battery

## Principle

Three 18650 cells in series supply the two rails: 9 to 12.6 V for the amp, regulated 5 V for
the Luckfox and the screen. The module switches to battery without a break, which keeps the
alarm going during a power cut, and reports the remaining charge over I2C.

```
mains ─▶ 12.6 V 2 A adapter ─▶ DC jack ─▶ UPS Module 3S ─┬─▶ battery output 9 to 12.6 V ─▶ amp (terminal)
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
| Battery output | XH2.54 connector, 9 to 12.6 V, 2 A per the wiki | Waveshare wiki |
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
- The amp takes the battery output on its screw terminal, not on its jack.

## Gauge

| Item | Value | Source |
|---|---|---|
| Bus | I2C2 of the Luckfox, header 1 pins 3 and 5 ([controls.md](controls.md#pins)) | device tree |
| Address | 0x41 | UPS schematic ("INA219 0x41"); Waveshare demo `INA219.py` (code archive of 2024-07-22) |
| Shunt | 10 mΩ, declared as `shunt-resistor = <10000>`; the schematic shows two 10 mΩ parts (R21, R22): whether both form the shunt (5 mΩ, currents read ×2) is **not checked** | Waveshare demo, UPS schematic |
| Linux | kernel `ina2xx` hwmon driver, device `ina219`: `in1_input` (bus voltage, mV), `curr1_input` (mA) | device tree, board config |

The LAFVIN unit is a clone: its address, its shunt and the sign of its current are **to be
checked** on the board (`i2cdetect -y 2`, `shunt_resistor` in sysfs, `curr1_input` against a
meter on a known load, on mains and on battery).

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
- Product page: https://www.waveshare.com/ups-module-3s.htm
- Dimensions: https://www.waveshare.com/img/devkit/accBoard/UPS-Module-3S/UPS-Module-3S-details-size.jpg
- Luckfox PoE module: https://wiki.luckfox.com/Luckfox-PoE-Module
- Waveshare demo code: https://files.waveshare.com/upload/e/ea/UPS_Module_3S_Code.zip
