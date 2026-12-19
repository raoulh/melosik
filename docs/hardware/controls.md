# Controls and sensor

Three physical controls on the top, all above the electronics compartment: snooze bar,
standby button, volume knob. Position and holes: "top" sheet of the
[concept page](../concept/index.html) and constants `ENC`, `SNOOZE`, `STANDBY` of
[plan.py](../../hw/enclosure-a/plan.py) (coordinate system in [enclosure-a.md](enclosure-a.md)).

## Volume: Bourns PEC11R encoder

| Item | Value | Source |
|---|---|---|
| Part bought | Audiophonics 12121, €3 (13 Dec 2026) | Audiophonics |
| Exact Bourns reference | **to be checked** (Audiophonics does not give it) | |
| Detents | 24 detents, 12 pulses per turn, built-in push switch (click = pause) | Audiophonics |
| DigiKey equivalent | PEC11R-4215F-S0024 (24 detents, 24 pulses), €2.71 | DigiKey |
| Shaft | Ø6 flatted, 15 mm | Bourns datasheet |
| Bushing | M7 × 0.75, 5 mm long | Bourns datasheet |
| Body | 12.5 × 13.4 × 6.5 mm, 3.7 pins underneath | Bourns datasheet |
| Footprint under the top | 10.2 mm pins included | plan.py |
| Position | X 175, Y 92 | plan.py |

Mounting: the bushing sticks out only 5 mm. The top is thinned to 2 mm around the Ø7.5 hole,
with a 1 mm pocket in the shape of the encoder body: it leaves room for the washer and the nut,
and stops the encoder from turning. The shaft then sticks out 13 mm.

The DigiKey equivalent gives 24 pulses per turn instead of 12: the software must know which
part is fitted.

## Volume knob

| Reference | Description | Price (Audiophonics, 13 Dec 2026) |
|---|---|---|
| **18638 (chosen)** | black aluminium Ø35 × 16.3, Ø6 flatted shaft, set screw | €5.90 |
| 14332 | Ø25, smaller alternative | €4.20 |
| K006B 8009 | alternative | €8.50 |
| OKW A1432260 | alternative at TME, **ref to be checked** | not read |

Bore depth of the 18638 **to be measured**: it sets the knob height above the top (1 mm of
clearance planned, top of knob at Z 137.3 in plan.py).

## Snooze bar

| Item | Value | Source |
|---|---|---|
| Switches | 2 × Omron D2F-01F, 12.8 × 5.8 × 6.5 mm | Omron datasheet |
| Force | 0.74 N each | Omron datasheet |
| Overtravel | only 0.25 mm | Omron datasheet |
| Contacts | gold, minimum current about 1 mA | Omron datasheet |
| Price | €1.53 (TME), €1.84 (DigiKey) | read in Dec 2026 |
| Bar | X 118 to 176, Y 28 to 46, 6 mm high | plan.py |
| Switch circuit | at Z 107, plunger at most 7.5 mm above | plan.py |

Mechanical principle:

- The bar pivots on its rear edge: it does not jam when tapped at one end.
- It presses the two micro switches through flexible printed tabs, and stops against the top:
  the D2F only allow 0.25 mm of overtravel.
- A printed leaf spring lifts it back.
- The two switches are wired to two inputs, or in parallel on a single one: **to be decided**
  with the software (two inputs allow detecting a dead switch).

## Standby

| Item | Value | Source |
|---|---|---|
| Button | Omron B3F-4055, 12 × 12 mm | Omron B3F datasheet |
| Cap | Omron B32-1610, Ø9.5 | Omron B32 datasheet |
| Hole | Ø9.7; cap 3 mm above the top | plan.py |
| Position | X 192, Y 37 | plan.py |
| Price | €0.48 and €0.46 | DigiKey, Dec 2026 |

## Input wiring

3.3 kΩ pull-ups to 3.3 V on each input: 1 mA at 3.3 V, the minimum for the gold contacts of
the D2F. The SoC's internal pull-ups are too weak to clean these contacts. Debounce in
software. Exact GPIOs **to be chosen** from the Luckfox pinout, away from the RGB screen pins
(the I2S0 pins among them, see [cpu-display.md](cpu-display.md#audio-output)).

## Light sensor

Used to switch to a night clock on a black background. Placed above the screen, in the front
panel (X 200, Z 110 in plan.py). Model **to be chosen** (an I2C sensor would share the gauge's
bus), with a window in the front panel.

## Sources

- Bourns PEC11R: https://www.bourns.com/docs/Product-Datasheets/PEC11R.pdf
- Audiophonics encoder: https://www.audiophonics.fr/fr/encodeurs-rotatifs/bourns-pec11r-encodeur-numerique-rotatif-24-positions-bouton-poussoir-axe-meplat-p-12121.html
- Knob 18638: https://www.audiophonics.fr/fr/boutons-volume-6mm/bouton-aluminium-axe-meplat-40mm-o6mm-noir-p-18638.html
- Omron D2F: https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf
- Omron B3F: https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf
- Omron B32: https://omronfs.omron.com/en_US/ecb/products/pdf/en-b32.pdf
- DigiKey: https://www.digikey.fr/fr/products/detail/aratas-formerly-omron-components/D2F-01F/83266,
  https://www.digikey.fr/fr/products/detail/aratas-formerly-omron-components/B3F-4055/31799,
  https://www.digikey.fr/fr/products/detail/omron-electronics-inc-emc-div/B32-1610/735482,
  https://www.digikey.fr/fr/products/detail/bourns-inc/PEC11R-4215F-S0024/4499665
- TME: https://www.tme.eu/fr/details/d2f-01f/
