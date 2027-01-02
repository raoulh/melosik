# Prototype A bill of materials

Prices read on 12 and 13 Dec 2026, unless another date is given or marked "estimated". Reconfirm before each order:
stock and prices move (the ND91-4 first planned disappeared between two readings).

The quantities are those of the full radio. **[Snooze]** and **[Light sensor]** mark the rows of an option, not bought
for a radio without it: [what each option takes off](#options).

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
- The enclosure model also holds the RS100-4 with M3 screws and inserts: the M4 screws
  (6208) do not fit it.
- The 4.8 and 2.8 mm terminals are inferred from a photo of the RS100-4 terminals: to be
  checked.
- Adhesive EVA gasket possible instead of 13006: ref 14669, €9.90.

## DigiKey or TME

| Reference | Item | Qty | Price read |
|---|---|---|---|
| Omron D2F-01F | **[Snooze]** micro switch of the pad | 2 | €1.53 (TME), €1.84 (DigiKey) |
| Omron B3F-4055 | 12 × 12 tactile button, standby | 1 | €0.48 (DigiKey) |
| Bourns PEC11R-4215F-S0012 | spare encoder, 12 pulses per turn: it takes [`steps_per_notch = 1`](controls.md#volume-bourns-pec11r-encoder), the part bought 2 | option | £1.47 excl. VAT ([Farnell UK](https://uk.farnell.com/bourns/pec11r-4215f-s0012/incremental-encoder-2ch-12pulse/dp/2474845), seen in a search result of 2026-12-27, page not opened) |

€3.5 to 4.2 for the three switches, excl. shipping; €0.48 without Snooze. They are soldered by hand on the boards below or on
strip board. The standby cap is printed.

## Standby button board, JLCPCB

First choice for the standby circuit, **ordered on 2027-01-02**, not received: [files and steps](../../hw/pcb/standby/README.md). Ordered
**bare**: the switch above and the wires are soldered by hand
([D-72](../DECISIONS.md#d-72--button-boards-ordered-bare-wires-soldered-on-them-2027-01-02-decided)). Strip board stays the way to do
it without an order.

| Item | Per order, or per radio | Price |
|---|---|---|
| Board 34 × 24 × 1.6 mm, two layers, LeadFree HASL, no assembly | 15 | **€6.35** the fifteen (JLCPCB, 2027-01-02) |
| Cable to the bridge board: JST SHR-02V-S housing with two AWG 28 wires, bare at the other end; or a ready-made SH cable, cut | 1 cable, 25 cm | not read |

## Snooze button board, JLCPCB

**[Snooze]** First choice for the snooze circuit, **ordered on 2027-01-02**, not received: [files and steps](../../hw/pcb/snooze/README.md). Ordered
**bare** too: the two switches above and the wires are soldered by hand.

| Item | Per order, or per radio | Price |
|---|---|---|
| Board 70 × 46 × 1.6 mm, two layers, LeadFree HASL, no assembly | 15 | **€9.48** the fifteen (JLCPCB, 2027-01-02) |
| Cable to the bridge board: JST SHR-03V-S housing with two AWG 28 wires, the third pin empty, bare at the other end; or a ready-made SH cable, cut | 1 cable, 25 cm | not read |

## Order of 2027-01-02, JLCPCB

The total includes French VAT, customs duty and the handling fee. Nothing is received yet. The 40-pin
sockets of the bridge boards are not part of it: to order apart, see [Bridge board](#bridge-board-jlcpcb).

| Line | Quantity | EUR |
|---|---|---|
| Bridge board, bare | 10 | 5.87 |
| Bridge board, assembly: top side, Economic, LeadFree HASL | 10 | 97.43 |
| Standby board, bare | 15 | 6.35 |
| Snooze board, bare | 15 | 9.48 |
| Goods | | **119.13** |
| Shipping, Global Standard Direct Line | | 16.05 |
| VAT | | 27.04 |
| Customs duty | | 6.17 |
| Union handling fee | | 4.11 |
| **Total paid** | | **172.50** |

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
is built by hand on a prototyping board and plays
([bench log](bench-log.md#2026-12-24)); the one to order is [below](#bridge-board-jlcpcb). "Fitted part not noted": the board is
built, but the exact part soldered on it was not recorded. Prices not read: about €5 (estimated),
inside the wiring line of the budget; the prototyping board itself is not priced.

| Part | Qty | Status |
|---|---|---|
| 2N3904 transistor, TO-92 | 1 | in hand |
| 2.2 kΩ resistor | 4 | in hand |
| 4.7 kΩ resistor | 1 | in hand |
| 100 Ω resistor | 3 | in hand, fitted part not noted |
| 1 kΩ resistor | 2 | in hand, about 1 kΩ read on the board |
| 10 kΩ resistor | 2 | in hand, fitted part not noted |
| 100 nF X7R capacitor, 2.5 mm pitch | 1 | in hand, fitted part not noted |
| 10 µF 25 V X7R capacitor, 2.5 mm pitch, 4.07 mm thick at most, mounted lying (KEMET C320 class) | 1 | in hand, fitted part not noted: its thickness and place are to be measured |
| 2×20 female header, 2.54 mm | 1 | in hand, fitted part not noted: its height is to be measured |
| right-angle 1×2 pin header with its jumper cap | 2 | in hand, fitted part not noted |
| male strip 2.54 mm, 23 pins cut in 9 + 5 + 9, for the RP2040-Zero | 1 | in hand, fitted part not noted |
| USB cable that ends in USB-C, other end cut and [soldered under the Luckfox](enclosure-a.md#route-of-the-usb-cable-of-the-bridge) | 1 | to buy: with data wires, thin and supple, short or right-angle USB-C plug; about 100 mm are used, plus slack; price not read |
| cable tie, 2.5 × 1.3 mm at most, holds that cable on tray 2 | 1 | to buy, price not read |
| J2: straight male header 1×6, 2.54 mm, cut from a strip | 1 | in hand or to buy: [Pololu 965](https://www.pololu.com/product/965), 1×40, US$0.95 (read 2026-12-27) |
| female housing 1×6, 2.54 mm, "Dupont" type, for the buttons and the encoder | 1 | in hand or to buy: [Pololu 1905](https://www.pololu.com/product/1905), 10 for US$2.54 (read 2026-12-27) |
| female crimp contacts for it, 22 to 28 AWG | 6 | in hand or to buy: [Pololu 1930](https://www.pololu.com/product/1930), 100 for US$11.95 (read 2026-12-27); they need a crimping tool |
| supple wire, 26 to 28 AWG, six colours, 25 cm each, plus two bridges of 10 cm | 6 + 2 | in hand or to buy, not priced |

Without a crimping tool: six ready-made female Dupont wires, 25 cm at least from the contact to the cut, their
contacts moved into the 1×6 housing. Not priced. The bill of the project keeps one line for all of this,
"Encoder, volume knob, switches, sensor, wiring".

### Bridge board, JLCPCB

Replaces the board above and its RP2040-Zero, and also takes the Amp4. **Ten ordered on 2027-01-02**, not received
([order](#order-of-2027-01-02-jlcpcb)):
[files and steps](../../hw/pcb/bridge/README.md). JLCPCB solders everything but the 40-pin
socket, bought apart; the full list of what it solders is in `hw/pcb/bridge/fab/bridge-bom.csv`. All parts in stock there on 2027-01-01, the status light
on 2027-01-02.

Estimate made before the order, for five boards assembled: about **$80.2**, $16.0 each, of which $78.32 at JLCPCB and $1.89 for the
five sockets. Without shipping, VAT nor customs fees. Computed from the
[rates of JLCPCB](https://jlcpcb.com/help/article/pcb-assembly-price) and its parts library, read on 2027-01-01, with
another status light, under the same fee: only its quote is final.

| Reference | Item | Per board |
|---|---|---|
| Board 30.5 × 62 × 1.6 mm, two layers | assembled on its upper face | 1 |
| Raspberry Pi RP2040, LCSC C2040 | bridge | 1 |
| Winbond W25Q128JVSIQ, LCSC C97521 | flash | 1 |
| Abracon ABM8-272-T3, LCSC C20625731 | 12 MHz crystal | 1 |
| Diodes AP2112K-3.3, LCSC C51118 | 3.3 V regulator | 1 |
| B5819W, LCSC C8598 | diode, one for each source of 5 V | 3 |
| SK6805-EC20, LCSC C2890036 | status light | 1 |
| HC-PM254-8.5H-2x20PZ, LCSC C22373925, $0.38 by 5 (2027-01-01) | socket for the 40 pins of the amp, under the board, to solder by hand from above | 1 |
| TYPE-C 16PIN 2MD(073), LCSC C2765186 | USB-C, for a computer | 1 |
| JST SM02B to SM06B-SRSS-TB(LF)(SN), LCSC C160402, C160403, C160404, C136657, C160405 | SH headers, 2 to 6 pins, side entry | 1 of each |
| TS-1187A-B-A-B, LCSC C318884 | BOOTSEL and RUN buttons | 2 |
| Ready-made SH cables, 2, 3, 4 and 5 pins | to the buttons, the Luckfox and the encoder | 1 of each, in hand (wire order to be checked) |

## Battery to amp

Reasons in [power.md](power.md#battery-to-amp), place in
[enclosure-a.md](enclosure-a.md#wires-and-fuse-of-the-amp). Nothing here is bought. Prices read on
2026-12-24, incl. 20 % VAT, excl. shipping.

| Item | Qty | Shop, reference | Unit price | Total |
|---|---|---|---|---|
| JST XH 2-pin lead, AWG 22, about 30 cm, pack of 2 | 1 | UUGear (NL, ships worldwide), "JST XH2.54 2-Pin Connector Plug Wire Cable 22AWG 30cm" | €1.80 (€1.50 excl. VAT) | €1.80 |
| In-line fuse holder 5 × 20 mm, 6.3 A | 1 | Reichelt, ESKA 121710 | €1.11 | €1.11 |
| Fuse 5 × 20 mm, 3.15 A time-lag ceramic: one fitted, two spares | 3 | Reichelt, LITT 02153.15MXP | €0.76 | €2.28 |
| Adhesive base for a cable tie, 13 × 13 mm | 1 | Reichelt, HT 151-02243 (MB2APT-A) | €1.06 | €1.06 |
| Heat-shrink sleeve 3.2 → 1.6 mm, black, 200 mm, pack of 10: one piece cut to length | 1 | Reichelt, FREI SDH 3,2 SW | €0.33 | €0.33 |
| | | | **Total** | **€6.58** |
| Cable tie, 2.5 × 1.0 mm at most: one on the adhesive base, one through the two slots of the floor | 2 | | not read | |

- The first lead of the pack plugs on BAT, its minus wire goes to the amp. The second gives the plus wire from
  the holder to the amp; its connector is cut off.
- The page of the lead gives neither its colours, nor its insulation, nor the maker of its contacts: to be
  checked on receipt. Its shipping cost was not read.
- The Waveshare module comes with one XH lead of about 15 cm with a connector at each end, gauge not published:
  a spare, not the choice.
- The holder comes without leads, its contacts are crimped. The wire they take is not published: try AWG 22,
  its strands folded back if they are too thin, or crimp and solder on the bench.
- The sleeve covers the plus wire between the module and the holder, the length that no fuse protects. Its wall is
  0.40 mm once shrunk; it starts to shrink at 70 °C and is done at 115 °C (datasheet PX-55).
- The speaker cable 11090 stays: 2 × 0.75 mm² does not enter an XH contact (0.33 mm² at most), it serves the
  speaker only.

## Screws, inserts and small hardware

Nothing here is bought. Quantities come from the 3D model; where each one goes:
[enclosure-a.md](enclosure-a.md#screws-and-inserts). Prices incl. VAT, excl. shipping, with the
date they were read; "not read" means no vendor page was read, and the line is not in the budget.

| Item | Needed | Pack read | Price | Read |
|---|---|---|---|---|
| M3 × 5.7 heat-set insert, hole Ø4.0 × 6.7 mm | 30, of which 4 **[Snooze]** | ruthex RX-M3x5.7, bag of 100 (3DJake) | €8.99 | 2026-12-22 |
| ISO 10642 countersunk screw M3 × 8: chamber back, drawer, plinth | 14 | Audiophonics 10932, 2 bags of 10 at €1.90 | €3.80 | 2026-12-24 |
| ISO 4762 cap screw M3 × 6: standby circuit | 2 | Audiophonics 14737, bag of 10 | €0.51 | 2026-12-24 |
| ISO 4762 cap screw M3 × 8: screen clamp | 4 | Audiophonics 8109, bag of 10, last items | €0.60 | 2026-12-22 |
| ISO 4762 cap screw M3 × 10: radiator | 4 | Audiophonics 6212, stainless, bag of 10 | €0.70 | 2026-12-24 |
| **[Snooze]** ISO 4762 cap screw M3 × 16: pad, stop and circuit; also the amp of the [radio without a battery](#radio-without-a-battery) | 4 | Audiophonics 12328, black steel 8.8, bag of 10 | €1.80 | 2026-12-24 |
| ISO 7380-1 button head screw M3 × 10, **steel**: speaker | 6 | Audiophonics 6210, black steel 10.9, bag of 10 | €1.20 | 2026-12-24 |
| M2.5 nut, 2 mm high: Luckfox (3), amp (2) | 5 | Audiophonics 10274, stainless DIN 934, bag of 10 | €0.70 | 2026-12-24 |
| Female/female M3 × 12 mm standoff, for the Amp4 | 4 | Audiophonics 14754, brass, bag of 10 | €1.30 | 2026-12-24 |
| Magnet Ø6 × 2 mm: speaker ring (6), rear cap (8) | 14 | supermagnete S-06-02-N, 2 packs of 10 at €0.31 each | €6.20 | 2026-12-24 |
| Stick-on foot Ø20.6 × 5 mm, black polyurethane, under the plinth | 4 | Reichelt, FREI GF 62-6, pack of 6 | €1.90 | 2026-12-24 |
| | | **Total read**, without the "not read" lines below | **€27.70** | |
| ISO 4762 cap screw M2.5 × 20: AMP Pro | 2 | | not read | |
| M2.5 × 14 screw: Luckfox, its front right hole left empty | 3 | | not read | |
| Foam 1 mm thick, behind the screen | 1 | | not read | |
| Sealant for the chamber back and the wire hole; **[Light sensor]** glue dot for its board | 1 each | | not read | |
| Strip board 1.6 mm, for the standby circuit (34 × 24 mm) and, **[Snooze]**, the snooze circuit (70 × 46 mm), if their boards are not ordered | 1 | | not read | |

- The speaker screws must be steel: the magnets of the ring stick to their heads. A stainless A2
  or A4 screw does not hold them: [how to tell](enclosure-a.md#screws-of-the-speaker). They go in
  without a washer, the ring has no room for one. The page of the vendor gives neither the standard
  nor the size of the head: [to be measured](enclosure-a.md#to-be-measured-on-receipt).
- Magnet pull: about 740 g each, on thick steel and in contact (page of the S-06-02-N, read
  2026-12-24). It is not the pull of the cap, magnet to magnet through the prints: to be tried.
- 12328, the M3 × 16 screws: the address of the page says "wood screw", its title an M3 cap screw.
  Check the thread on receipt.
- Feet: the page gives 5 mm in its title and 6 mm in its technical data. 5 mm is drawn; at least 4.6 mm
  is needed for the [air inlet](enclosure-a.md#layout). To be measured on receipt.
- The bag of 10 M2.5 nuts covers the five, with five to spare.
- The UPS module and the [plate of its cells](enclosure-a.md#plate-of-the-cells) are held by what comes with the module: the plate,
  two of its four nylon standoffs, four of its nylon screws cut from 15 to 10 mm. Nothing to buy. The jack is held by a
  printed key, without a screw.
- Instead of cutting them: four countersunk M3 screws of 8 or 10 mm, only if they
  [drop through the holes of the module](enclosure-a.md#screws-and-inserts). The two bags of ISO 10642 M3 × 8 above leave six. In
  nylon, preferred: M3 × 10 DIN 963, RND, RS 490-924, bag of 50, €4.19 incl. VAT, **estimated**: seen in a search
  result on 2026-12-30, the page of the shop did not open. Not in the total.
- The M2.5 screws are not in the total: no vendor page with a price was read for these two lines on
  2026-12-27. The nearest one read is a button head M2.5 × 20, black steel, for the amp: Audiophonics
  [13506](https://www.audiophonics.fr/en/button-head-screw/tbhc-buttonhead-screw-iso-7380-steel-109-black-m25x20mm-x10-p-13506.html),
  bag of 10 at €1.60; the page does not give the size of its head.
- The M3 × 12 standoffs are for the Amp4 on the bench: the drawer of the AMP Pro does not take it, and the
  [one of the Amp4](#radio-without-a-battery) has printed posts.
- Not needed in the radio with a battery: the M3 nuts (Audiophonics 4483) of the UPS module, its countersunk screws, M3 or
  M2.5 × 12, with those of the clamp of the jack, the M3 × 12 of the radiator, the two Ø2 × 14 steel pins of the snooze bar,
  the screws and the removable sealant of the separate top, the M3 × 8 of the screen frame.
- The model takes its insert hole diameter from the RS PRO 204-0616 vendor page. The price of
  that insert could not be read. The ruthex page gives the same length (5.7 mm) and diameters of
  3.9, 4.0 and 4.6 mm, but no hole: to be tried on the insert test piece before the body is
  printed.

## To choose or to buy elsewhere

| Item | Price | Note |
|---|---|---|
| 3 unprotected 18650 cells, 67 mm at most | about €18 (estimated) | module + cells budgeted at €46 |
| 12.6 V 2 A mains adapter, 5.5 × 2.1 plug | €10 (estimated) | model not chosen |
| 40-pin 0.5 mm pitch FFC ribbon, **200 mm**, not bought yet | estimated in the wiring line, price not read | for example [LCSC C6936368](https://www.lcsc.com/product-detail/C6936368.html), contacts on the same side (page read 2026-12-24, no price shown). Contact direction to be checked on the two connectors first. 250 mm if the connector cannot be reached: [enclosure-a.md](enclosure-a.md#choices-of-the-print) |
| **[Light sensor]** Ambient light sensor: BH1750 on a GY-302 module, received, measured on 2026-12-28 | €2.40 incl. VAT (BerryBase, read 2026-12-19) | I2C 0x23, [controls.md](controls.md#light-sensor); alternatives Adafruit 4681 €4.50, M5Stack U136 €6.50 (BerryBase, same day) |
| **[Light sensor]** Lead of the light sensor: four supple wires 26 to 28 AWG, 15 cm to the plug and 8 cm after it; Dupont housings 1×4 male, 1×4 female and 1×5 female with their contacts; two heat-shrink sleeves, three if the gauge has its own GND wire | in the wiring line | in hand, or ready-made Dupont wires held side by side by tape. To buy only if a housing is missing: [Pololu 1904](https://www.pololu.com/product/1904), 1×5, 10 for US$2.24; male contacts [Pololu 1931](https://www.pololu.com/product/1931), 100 for US$17.95 (both read 2026-12-28); female contacts under [Bridge board](#bridge-board). [Its route](enclosure-a.md#wires-of-the-light-sensor) |
| **[Light sensor]** Dust cover of the light sensor: 5 × 5 mm of clear adhesive tape, 0.055 mm thick | in the wiring line | any clear office tape in hand; the thickness is that of tesafilm crystal clear [57315](https://www.tesa.com/en-sg/industry/tesafilm-57315-crystal-clear.html), 15 mm × 10 m at [€2.73 incl. VAT](https://www.office-partner.de/tesa-klebefilm-15-mm-x-10-m-kristall-klar-309611), shipping from €5.99 (both read 2026-12-28) |
| Wires and connectors of the buttons and of the encoder | in the wiring line | parts and prices under [Bridge board](#bridge-board); no resistor, [controls.md](controls.md#pins) |
| 2 × 2.2 kΩ I2C pull-ups, a jumper and a wire for the AMP Pro /ENABLE and booster | estimated in the wiring line | bench wiring, replaced by the [bridge board](#bridge-board); mandatory: the AMP-PRO V3.2 has no I2C pull-ups and stays off without /ENABLE low and the booster high; no level shifter ([audio.md](audio.md#usb-to-i2s-bridge)) |
| Matt PLA filament, 2 spools of 1 kg: sand and black | €60 (estimated) | from Spectrum PLA Matte at €29.99 a spool, 3DJake, read 2026-12-24; brand and sand colour not chosen. The parts weigh 1.46 kg if printed solid, less with infill; supports are not counted. The material of the final enclosure (PETG or ASA) is still open. No fabric: the grille is printed |

Innomaker HiFi AMP Pro, if it replaces the Amp4: $39 to 42 on the Innomaker site, excl.
shipping.

## Radio without a battery

What changes for the [drawer of the Amp4](enclosure-a.md#the-radio-without-a-battery) on a 12 V adapter, reasons in
[power.md](power.md#radio-without-a-battery). Nothing here is bought. Read on 2027-01-01.

| Item | Needed | Reference | Price |
|---|---|---|---|
| 12 V 3 A adapter, 5.5 × 2.1 plug, centre positive, European mains plug | 1 | Mean Well GST36E12-P1J. [BerryBase](https://www.berrybase.de/meanwell-schaltnetzteil-12v-dc-3-0a-mit-hohlstecker-5-5x2-1mm), 37 in stock. Also [DigiKey](https://www.digikey.fr/en/products/detail/mean-well-usa-inc/GST36E12-P1J/7703693), €17.26 incl. VAT, none in stock, 60 expected on 2027-01-18 | €16.90 incl. VAT |
| Panel jack 5.5 × 2.1, 24 V 5 A, with its nut and its washer | 1 | Same Sky PJ-005A, [DigiKey](https://www.digikey.fr/en/products/detail/same-sky-formerly-cui-devices/PJ-005A/165838), 13,585 in stock | €3.46 incl. VAT |
| M3 nut: amp | 4 | Audiophonics 4483, bag of 10, last items | €0.80 |
| ISO 4762 cap screw M3 × 16: amp | 4 | Audiophonics 12328, the bag of 10 of the snooze pad: it covers both, and is bought without Snooze too | in the list above |
| M2.5 nut: Luckfox | 3 | Audiophonics 10274, in the list above | in the list above |
| M2.5 × 10 screw, head Ø4.5 at most: Luckfox | 3 | [Audiophonics 13504](https://audiophonics.fr/en/button-head-screw/tbhc-buttonhead-screw-iso-7380-steel-109-black-m25x10mm-x10-p-13504.html), button head, bag of 10, last items. Its head is not on the page: **to be measured**. Otherwise a cap screw DIN 912, head Ø4.5: [Accu SSCF-M2.5-10-A2](https://accu-components.com/fr/vis-a-tete-cylindrique-a-douille-metrique/3806-SSCF-M2-5-10-A2), price not read | €1.40 incl. VAT the bag |
| Supple AWG 22 wire, red and black, 150 mm each, two heat-shrink sleeves | 1 | the kind of [Battery to amp](#battery-to-amp) | not read |
| Ready-made JST SH 1.0 mm leads, AWG 28, 305 mm, a contact at each end: 6 for the 5 V, 3 for the USB, 5 for the encoder, 2 for Standby. Cut in two for the short ones | 12 | JST [ASSHSSH28K305](https://www.digikey.fr/en/products/detail/jst-sales-america-inc/ASSHSSH28K305/6009453), DigiKey, 20,990 in stock; €0.61 for one | €6.34 incl. VAT |
| JST SH housings of 2, 4, 5 and 6 pins for these leads | 1 of each: the Standby wires are soldered at their other end | DigiKey, in stock: [SHR-02V-S-B](https://www.digikey.fr/en/products/detail/jst-sales-america-inc/SHR-02V-S-B/759866) 67,723, [SHR-05V-S-B](https://www.digikey.fr/en/products/detail/jst-sales-america-inc/SHR-05V-S-B/759869) 9,067, [SHR-06V-S-B](https://www.digikey.fr/en/products/detail/jst-sales-america-inc/SHR-06V-S-B/759870) 459. **[SHR-04V-S-B](https://www.digikey.fr/en/products/detail/jst-sales-america-inc/SHR-04V-S-B/759868), for the USB: none**, 2,000 expected on 2027-01-18 | €0.48 |
| Female housing 1×3, 2.54 mm, with three contacts: 5 V on the Luckfox | 1 | [Bridge board](#bridge-board) gives the kind | in the wiring line |

Not bought for that radio: the UPS module and its cells, the 12.6 V adapter, the fuse, its holder and its
wires, the M2.5 × 20 screws of the AMP Pro, the M3 × 12 standoffs.

The jack carries more than the adapter gives before it limits itself: [no fuse](power.md#no-fuse). The leads are put
in their housings by hand, in the order of the board: no doubt then on the order of the pins of a ready-made cable.

## Options

The [budget](#budget) below is that of the full radio. Each option is taken off on its own; what it removes from the
enclosure is in [enclosure-a.md](enclosure-a.md#bodies-without-an-option).

| Left out | Rows | Read prices taken off |
|---|---|---|
| Snooze | 2 D2F-01F, €3.06 (TME) to €3.68 (DigiKey); the bag of M3 × 16, €1.80 | **€4.86 to 5.48** |
| Light sensor | the GY-302 module | **€2.40** |
| Both | | **€7.26 to 7.88** |

The [ordered Snooze board](#snooze-button-board-jlcpcb) and its cable are left out as well: €9.48 for fifteen boards (2027-01-02),
not counted here; no price read for the cable.

Nothing is taken off for the rest: the bag of 100 inserts, the strip board and the two spools are bought anyway, and the
wires, the housings, the tape and the glue have no price read. The pad and the stop are 37 g of filament, solid. The
Luckfox end of the lead of the light sensor, its 1×5 housing, stays for the fuel gauge.

On a [radio without a battery](#radio-without-a-battery) the bag of M3 × 16 stays, for the four screws of the amp:
without Snooze, only the two switches come off, **€3.06 to 3.68**; without the light sensor either, €5.46 to 6.08.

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
| Fuse, holder and wires from the battery to the amp | €7 |
| Encoder, volume knob, switches, sensor, wiring | €20 |
| Filament, 2 spools | €60 |
| Inserts, screws, standoffs, magnets, feet (read prices only, the M2.5 screws are not in it) | €28 |
| **Total**, without the [lines "not read"](#screws-inserts-and-small-hardware) | **€375** |

With the Louder Raspberry HAT instead of the Amp4: about €65 less. With the Innomaker
AMP Pro: about €45 less. The budget still counts the Amp4, but the prototype starts with the
AMP Pro, already in hand, and tries the Amp4 when it arrives (D-28).

[Radio without a battery](#radio-without-a-battery), Amp4: €375, less €46 of module and cells, €10 of adapter and
€7 of fuse and wires, plus €29.38 for the parts above: **about €341**, without shipping nor the AWG 22 wire, whose
price is not read. The parts of the Snooze button are still counted in it: see [Options](#options).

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
  [10932](https://www.audiophonics.fr/en/countersunk-head-screw/9-steel-nickel-plated-tfhc-screw-m3x8mm-silver-x10-p-10932.html),
  [14737](https://www.audiophonics.fr/en/cylindrical-head-screw/tchc-screw-cylindrical-head-inox-a2-btr-m3x6mm-x10-p-14737.html),
  [8109](https://www.audiophonics.fr/en/cylindrical-head-screw/screw-tchc-cylindrical-head-inox-a2-btr-m3x8mm-x10-p-8109.html),
  [14754](https://www.audiophonics.fr/en/spacers/brass-spacers-female-female-m3x12mm-x10-p-14754.html),
  [6212](https://www.audiophonics.fr/en/cylindrical-head-screw/tchc-screw-cylindrical-head-inox-btr-m3x10mm-x10-p-6212.html),
  [12328](https://www.audiophonics.fr/en/cylindrical-head-screw/hexagon-socket-cylindrical-head-wood-screw-m3x16mm-88-steel-black-x10-p-12328.html),
  [6210](https://www.audiophonics.fr/en/button-head-screw/screw-tbhc-crowned-head-steel-109-black-btr-m3x10mm-x10-p-6210.html),
  [4483](https://www.audiophonics.fr/en/visserie-ecrous/nut-metal-m3-din-934-8-x10-p-4483.html),
  [10274](https://www.audiophonics.fr/en/visserie-ecrous/inox-hex-nuts-a2-din934-m25x2mm-x10-p-10274.html)
- Magnets: https://www.supermagnete.fr/eng/disc-magnets-neodymium/disc-magnet-6mm-2mm_S-06-02-N
- Feet: https://www.reichelt.com/de/en/shop/product/adhesive_feet_20_6_mm_5_mm_black_6-pack-53677
- Battery to amp:
  [lead](https://www.uugear.com/product/jst-xh2-54-2-pin-connector-plug-wire-cable-22awg-30cm-2pcs),
  [fuse holder](https://www.reichelt.com/fr/fr/shop/produit/porte-fusible_en_ligne_5_x_20_6_3_x_32_mm-376905),
  [fuse](https://www.reichelt.com/fr/fr/shop/produit/fusible_5x20mm_3_15a_a_action_retardee_215-241931),
  [adhesive base](https://www.reichelt.com/fr/fr/shop/produit/embase_adhesive_13x13_mb2apt-a_noire-341110),
  [heat-shrink sleeve](https://www.reichelt.com/fr/fr/shop/produit/pack_de_10_gaines_thermoretractables_2_1_3_2_mm_noir-17406)
- Matt PLA: https://www.3djake.com/bambu-lab/pla-matte
