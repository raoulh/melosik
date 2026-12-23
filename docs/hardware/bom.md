# Prototype A bill of materials

Prices read on 12 and 13 Dec 2026, unless another date is given or marked "estimated". Reconfirm before each order:
stock and prices move (the ND91-4 first planned disappeared between two readings).

## Audiophonics

Basket checked on 13 Dec 2026: everything "In stock", shipping announced for 15 Dec 2026.

| Ref | Item | Qty | Unit price | Total |
|---|---|---|---|---|
| 4946 | Dayton Audio RS100-4, Ø10 cm 4 Ω full-range | 1 | €47.90 | €47.90 |
| 13746 | Dayton Audio DMA105-PR, passive radiator | 1 | €12.90 | €12.90 |
| 19117 | HiFiBerry Amp4 | 1 | €84.90 | €84.90 |
| 12121 | Bourns PEC11R, 24-detent encoder with push switch | 1 | €3.00 | €3.00 |
| 18638 | Black aluminium knob Ø35, Ø6 flatted shaft | 1 | €5.90 | €5.90 |
| 6272 | Visaton polyester wool 125 g | 1 | €5.90 | €5.90 |
| 13006 | EVA gasket 10 × 3 mm, per metre | 2 | €0.70 | €1.40 |
| 11090 | Elbac HP2075C speaker cable 2 × 0.75 mm², per metre | 1 | €0.60 | €0.60 |
| 13273 | 4.8 mm female flat terminals, bag of 10 | 1 | €1.00 | €1.00 |
| 6987 | 2.8 mm female flat terminals, bag of 2 | 1 | €0.40 | €0.40 |
| | **Total** | | | **€163.90** |
| 6208 | M4 × 16 stainless pan-head screws, bag of 10 (option, for the RS100-4) | 1 | €0.90 | €0.90 |
| | **Total with the screws** | | | **€164.80** |

Without the Amp4 (if the AMP Pro is chosen): €79.00.

Notes:

- The DMA105-PR mounts with M3 (Ø3.8 holes): see
  [Screws, inserts and small hardware](#screws-inserts-and-small-hardware).
- The enclosure model also holds the RS100-4 with M3 screws, washers and inserts: the M4 screws
  (6208) do not fit it.
- The 4.8 and 2.8 mm terminals are inferred from a photo of the RS100-4 terminals: to be
  checked.
- Adhesive EVA gasket possible instead of 13006: ref 14669, €9.90.

## DigiKey or TME

| Reference | Item | Qty | Price read |
|---|---|---|---|
| Omron D2F-01F | snooze bar micro switch | 2 | €1.53 (TME), €1.84 (DigiKey) |
| Omron B3F-4055 | 12 × 12 tactile button, standby | 1 | €0.48 (DigiKey) |
| Omron B32-1610 | Ø9.5 cap for B3F | 1 | €0.46 (DigiKey) |
| Bourns PEC11R-4215F-S0024 | spare encoder (24 pulses per turn) | option | €2.71 (DigiKey) |

About €4 for the four switches and the cap, excl. shipping.

## Amazon

| Item | Price read | Note |
|---|---|---|
| LAFVIN UPS Module 3S | €28 | clone of the Waveshare board, without cells |

The original Waveshare board costs $21.99 on the Waveshare site.

## Luckfox / Waveshare

| Item | Price | Note |
|---|---|---|
| Luckfox Pico Ultra W | about €25 (estimated) | already in hand |
| Luckfox LF40-720720-ARK screen | $29.99 | Waveshare, Dec 2026 |
| Luckfox Lyra Ultra W | not read | target, not ordered yet; needs a DSI screen |

## USB to I2S bridge

The audio leaves the Luckfox over USB to an RP2040 that drives the amp (D-30, see
[audio.md](audio.md#usb-to-i2s-bridge)). Both boards are already in hand.

| Item | Price | Note |
|---|---|---|
| Raspberry Pi Pico | from $4 (raspberrypi.com, read 2026-12-19) | already in hand; bench only |
| AYWHP RP2040-Zero | €9.90 for a pack of 3, i.e. €3.30 a board (price paid, Amazon.fr ASIN B0H3ZXGPP2, reported 2026-12-19) | already in hand; in the enclosure. 2 MB flash per the Amazon.fr listing ASIN B0H3ZXGPP2 (read date not recorded; flash chip marking not checked), no headers. Clone of the Waveshare RP2040-Zero ($3.99 to $4.99 on waveshare.com, read 2026-12-19), the human reports its LED red and green swapped compared with the Waveshare (not verified); measured 2026-12-19: it takes the standard GRB image |

The WS2812 LED of the RP2040-Zero is powered at 3.3 V, below the 4.5 to 5.5 V of its
datasheet; it is only a status light. It lights correctly at 3.3 V with the GRB order (D-30)
on the AYWHP board: red blinking for "no amp found" (2026-12-19,
[bench log](bench-log.md#led-colour-order)), then the blue and green cycle of the bridge at
`a7ea089` with no red flash (2026-12-20,
[bench log](bench-log.md#led-run-with-the-bridge-firmware)).

### Bridge board

Parts of the board that plugs the RP2040-Zero onto the AMP Pro
([hw/bridge-board](../../hw/bridge-board/README.md): values, footprints and computations). It
has not been laid out or ordered. Prices not read: about €5 (estimated), inside the wiring line
of the budget; the PCB itself is not priced.

| Part | Qty | Status |
|---|---|---|
| 2N3904 transistor, TO-92 | 1 | in hand |
| 2.2 kΩ resistor | 4 | in hand |
| 4.7 kΩ resistor | 1 | in hand |
| 100 Ω resistor | 3 | to buy |
| 1 kΩ resistor | 2 | to buy |
| 10 kΩ resistor | 2 | to buy |
| 100 nF X7R capacitor, 2.5 mm pitch | 1 | to buy |
| 10 µF 25 V X7R capacitor, 2.5 mm pitch, 4.07 mm thick at most, mounted lying (KEMET C320 class) | 1 | to buy |
| 2×20 female header, 2.54 mm | 1 | to buy, once the pins above the amp are measured |
| right-angle 1×2 pin header with its jumper cap | 2 | to buy |
| male strip 2.54 mm, 23 pins cut in 9 + 5 + 9, for the RP2040-Zero | 1 | to buy |
| USB cable, USB-A to USB-C, from the Luckfox to the RP2040-Zero | 1 | to be chosen before the layout: its plug sets the place of the module |
| M2.5 screws and printed support that hold the board | - | not decided |

## Screws, inserts and small hardware

Nothing here is bought. Quantities come from the 3D model; where each one goes:
[enclosure-a.md](enclosure-a.md#screws-and-inserts). Prices read on 2026-12-22, incl. VAT, excl.
shipping; "not read" means no vendor page was read, and the line is not in the budget.

| Item | Needed | Pack read | Price |
|---|---|---|---|
| M3 × 5.7 heat-set insert, hole Ø4.0 × 6.7 mm | 30 | ruthex RX-M3x5.7, bag of 100 (3DJake) | €8.99 |
| ISO 10642 countersunk screw M3 × 8 | 14 | Audiophonics 10932, 2 bags of 10 at €1.90 | €3.80 |
| ISO 10642 countersunk screw M3 × 10 | 4 | Audiophonics 6202, bag of 10, last items | €0.50 |
| ISO 4762 cap screw M3 × 6 | 10 | Audiophonics 14737, bag of 10, last items | €0.51 |
| ISO 4762 cap screw M3 × 8 | 2 | Audiophonics 8109, bag of 10, last items | €0.60 |
| Female/female M3 × 12 mm standoff, for the Amp4 | 4 | Audiophonics 14754, brass, bag of 10 | €1.30 |
| | | **Total read** | **€15.70** |
| ISO 4762 cap screw M3 × 10, speaker | 6 | | not read |
| ISO 4762 cap screw M3 × 12, radiator | 4 | | not read |
| ISO 4762 cap screw M3, standby circuit | 2 | length to be chosen with the board | not read |
| ISO 4762 cap screw M2.5 × 12 | 4 | | not read |
| M3 nut, 2.4 mm high | 4 | | not read |
| M2.5 nut, 2 mm high | 4 | | not read |
| M3 washer, 0.5 mm thick (ISO 7089), speaker and radiator, covering a Ø4.3 hole on the speaker | 10 | | not read |
| Steel pin Ø2 × 14 mm, snooze bar pivot | 2 | | not read |
| Foam 1 mm thick, behind the screen | 1 | | not read |
| Glue for the chamber back, removable sealant for the top and the wire hole | 1 each | | not read |

- The model takes its insert hole diameter from the RS PRO 204-0616 vendor page. The price of
  that insert could not be read. The ruthex page gives the same length (5.7 mm) and diameters of
  3.9, 4.0 and 4.6 mm, but no hole: to be tried on the insert test piece before the shell is
  printed.
- Audiophonics 6202: the page says M3 × 10 in its title and M3 × 16 in one heading, to be checked
  on receipt.

## To choose or to buy elsewhere

| Item | Price | Note |
|---|---|---|
| 3 unprotected 18650 cells, 67 mm at most | about €18 (estimated) | module + cells budgeted at €46 |
| 12.6 V 2 A mains adapter, 5.5 × 2.1 plug | €10 (estimated) | model not chosen |
| 40-pin 0.5 mm pitch FFC ribbon, 150 mm | estimated in the wiring line | contact direction to be checked |
| Ambient light sensor: BH1750 on a GY-302 module (purchase accepted on 2026-12-19, not ordered yet) | €2.40 incl. VAT (BerryBase, read 2026-12-19) | I2C 0x23, [controls.md](controls.md#light-sensor); alternatives Adafruit 4681 €4.50, M5Stack U136 €6.50 (BerryBase, same day) |
| 3.3 kΩ (×2) and 820 Ω (×2) resistors, wires, Dupont connectors | estimated in the wiring line | [controls.md](controls.md#pins) |
| 2 × 2.2 kΩ I2C pull-ups, a jumper and a wire for the AMP Pro /ENABLE and booster | estimated in the wiring line | bench wiring, replaced by the [bridge board](#bridge-board); mandatory: the AMP-PRO V3.2 has no I2C pull-ups and stays off without /ENABLE low and the booster high; no level shifter ([audio.md](audio.md#usb-to-i2s-bridge)) |
| PETG or ASA filament, front panel fabric | €15 (estimated) | the 3D model has a printed grille and uses no fabric |

Innomaker HiFi AMP Pro, if it replaces the Amp4: $39 to 42 on the Innomaker site, excl.
shipping.

## Budget

| Item | About |
|---|---|
| Luckfox Pico Ultra W (already in hand) | €25 |
| RP2040-Zero USB to I2S bridge (already in hand) | €3 |
| 4″ 720×720 touchscreen | €30 |
| HiFiBerry Amp4 | €85 |
| Dayton Audio RS100-4 | €48 |
| Dayton DMA105-PR passive radiator | €13 |
| UPS Module 3S (LAFVIN) and 3 18650 cells | €46 |
| 12.6 V mains adapter | €10 |
| Encoder, volume knob, switches, sensor, wiring | €20 |
| Filament, fabric | €15 |
| Inserts, screws, standoffs (read prices only) | €16 |
| **Total** | **€311** |

With the Louder Raspberry HAT instead of the Amp4: about €65 less. With the Innomaker
AMP Pro: about €45 less. The budget still counts the Amp4, but the prototype starts with the
AMP Pro, already in hand, and tries the Amp4 when it arrives (D-28).

## Links

- Audiophonics: https://www.audiophonics.fr (product pages cited in [audio.md](audio.md) and
  [controls.md](controls.md))
- Waveshare UPS 3S: https://www.waveshare.com/ups-module-3s.htm
- Screen: https://www.waveshare.com/lf40-720720-ark.htm
- Innomaker AMP Pro: https://github.com/INNO-MAKER/AMP-Pro
- Raspberry Pi Pico: https://www.raspberrypi.com/products/raspberry-pi-pico/
- RP2040-Zero: https://www.waveshare.com/rp2040-zero.htm (original); AYWHP pack of 3 bought:
  https://www.amazon.fr/dp/B0H3ZXGPP2
- BH1750 GY-302: https://www.berrybase.de/en/bh1750-digital-light-sensor
- ruthex M3 × 5.7 inserts: https://www.3djake.com/ruthex/threaded-insert-m3-100-pieces
- RS PRO 204-0616 insert: https://uk.rs-online.com/web/p/threaded-inserts/2040616
- Screws and standoffs at Audiophonics:
  [10932](https://www.audiophonics.fr/en/screwing-c-96.html) (category page),
  [6202](https://www.audiophonics.fr/en/countersunk-head-screw/screw-tfhc-countersunk-head-inox-a2-btr-m3x10mm-x10-p-6202.html),
  [14737](https://www.audiophonics.fr/en/cylindrical-head-screw/tchc-screw-cylindrical-head-inox-a2-btr-m3x6mm-x10-p-14737.html),
  [8109](https://www.audiophonics.fr/en/cylindrical-head-screw/screw-tchc-cylindrical-head-inox-a2-btr-m3x8mm-x10-p-8109.html),
  [14754](https://www.audiophonics.fr/en/spacers/brass-spacers-female-female-m3x12mm-x10-p-14754.html)
