# Prototype A bill of materials

Prices read on 12 and 13 Dec 2026, unless marked "estimated". Reconfirm before each order:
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

- The DMA105-PR mounts with M3 (Ø3.8 holes): M3 screws to be bought elsewhere.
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

## To choose or to buy elsewhere

| Item | Price | Note |
|---|---|---|
| 3 unprotected 18650 cells, 67 mm at most | about €18 (estimated) | module + cells budgeted at €46 |
| 12.6 V 2 A mains adapter, 5.5 × 2.1 plug | €10 (estimated) | model not chosen |
| 40-pin 0.5 mm pitch FFC ribbon, 150 mm | estimated in the wiring line | contact direction to be checked |
| Ambient light sensor: BH1750 on a GY-302 module (proposed, not bought) | €2.40 incl. VAT (BerryBase, read 2026-12-19) | I2C 0x23, [controls.md](controls.md#light-sensor); alternatives Adafruit 4681 €4.50, M5Stack U136 €6.50 (BerryBase, same day) |
| 3.3 kΩ (×2) and 820 Ω (×2) resistors, wires, Dupont connectors | estimated in the wiring line | [controls.md](controls.md#pins) |
| 2 × 2.2 kΩ I2C pull-ups, a jumper and a wire for the AMP Pro /ENABLE and booster | estimated in the wiring line | mandatory: the AMP-PRO V3.2 has no I2C pull-ups and stays off without /ENABLE low and the booster high; no level shifter ([audio.md](audio.md#usb-to-i2s-bridge)) |
| M3 screws for the DMA105-PR, M3 inserts | estimated | |
| PETG or ASA filament, front panel fabric | €15 (estimated) | |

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
| Filament, inserts, fabric | €15 |
| **Total** | **€295** |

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
