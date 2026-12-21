# Bench log

Measurements taken on the bench and cited by the other hardware docs. One section per session,
one entry per measurement: setup, method, values. Values read on the parts in hand; nothing
here is a datasheet figure.

## 2026-12-19

### LED colour order

- Setup: AYWHP RP2040-Zero alone on USB, Fedora desktop (kernel 7.3.9), no amp.
- Method: flash the bridge image built with the RGB order (`0de2003`), then with the GRB order
  (`e8ddb68`); read the colour of the "no amp found" blink by eye.
- Values: the RGB image blinks green at 1 Hz, the GRB image blinks red at 1 Hz. This board
  takes the standard GRB order.

### AMP Pro header voltages and enable current

- Setup: Innomaker AMP-PRO V3.2 (U1 marked MERUS MA12070P), 12 V / 3 A lab supply,
  breadboard wires to its 40-pin header, multimeter.
- Method, amp powered alone, nothing wired to the header: DC voltage of header pins 1, 3
  (SDA), 5 (SCL), 8, 10, 11 and 16 against GND. Amp unpowered: continuity from pin 1 to SDA,
  SCL and GND. Board markings read under a loupe.
- Values:

  | Header pin | Line | Voltage |
  |---|---|---|
  | 1 | 3V3 of the Pi | 0 V |
  | 3, 5 | SDA, SCL | about 1.15 V (no pull-up on the board) |
  | 8 | /ENABLE | 4.2 V (pull-up) |
  | 10 | /MUTE | 0.2 V |
  | 11 | booster | 0 V |
  | 16 | /ERROR | 3 V (open drain) |

  Unpowered, pin 1 is open to SDA, SCL and GND. R4, R6 and R7 are marked "220" (22 Ω series
  resistors).
- Enable current: with the RP2040-Zero 3V3 on pin 11 and pin 8 jumpered to GND (pin 14)
  after power-up, the supply current read on the lab supply went from 0.000 A to 0.020 A.
- The I2C pull-ups fitted in this session later measured 5.3 Ω (mislabelled pack): no I2C
  reading of this session is kept. The voltages and the current above are not affected.

## 2026-12-20

### I2C pull-ups and read errors

- Setup: AYWHP RP2040-Zero and AMP-PRO V3.2, 12 V / 3 A lab supply, breadboard wires:
  GP6 to pin 3 (SDA), GP7 to pin 5 (SCL), Zero 3V3 to pin 11, pin 8 to GND after power-up,
  GP2 to pin 40, GP3 to pin 12, GP4 to pin 35, Zero GND (its pin 22) to pin 6. Pull-ups from
  SDA and SCL to the Zero 3V3, 4.7 kΩ then 2.2 kΩ, values measured.
- Method: the i2c-scan tool reads register `0x7C` every 5 ms, in cycles of clocks off 1 s,
  48 kHz 2 s, 44.1 kHz 2 s, clocks off 1 s (BCLK 64 fs, no MCLK); a failed read is a missing
  ack, a timeout or any other bus error.
- Values, first contact (`16d2bed`): `0x20` acks, `0x21` to `0x23` do not; registers without
  clocks `0x7C` = `0x04`, `0x35` = `0x01`, `0x36` = `0x01`, `0x40` = `0x18`, `0x41` = `0x00`.
- Values, read errors:

  | Firmware | Pull-ups | Clocks off | Clocks on |
  |---|---|---|---|
  | `ba6b39e` | 4.7 kΩ | 0 in 2000 | 69 in 3984 (1.73 %) |
  | `ba6b39e` | 2.2 kΩ | 0 in 1600 | 28 in 3206 (0.87 %) |
  | `a7ea089` | 2.2 kΩ | 0 in 1600 | 43 in 4805 (0.89 %) |

  At `a7ea089`, by rate: 48 kHz with GP2 to GP4 at 4 mA drive 13 in 1602 (0.81 %), 44.1 kHz
  16 in 1598 (1.00 %), 48 kHz with GP2 to GP4 at 2 mA drive 14 in 1605 (0.87 %).

### PLL lock

- Setup: as in "I2C pull-ups and read errors", 2.2 kΩ pull-ups, supply at 12.0 V.
- Method: the i2c-scan tool watches `0x7C` (bit 0 FCOV, bit 2 PLL error) from its start,
  through its I2S phase at 48 and 44.1 kHz. A non-zero read is read again 430 µs later.
- Values: at `00b628d`, `0x7C` read `0x04` in the first cycles at both rates, then `0x00`
  from about t = 13 s after the tool started, with and without clocks. At `a7ea089`, `0x01`
  was read 9 times, only with the clocks running, and the re-read gave `0x00` every time
  (0 of 9 confirmed).

### LED run with the bridge firmware

- Setup: as in "I2C pull-ups and read errors", 2.2 kΩ pull-ups, bridge firmware `a7ea089`
  with the GRB order, no speaker, host on USB.
- Method: a 440 Hz sine played at 70 % PCM volume, three 20 s cycles at 48 kHz then
  44.1 kHz, 10 s apart; LED read by eye. Stream rate measured from the host as in the short
  form of step 6 of [src/bridge/README.md](../../src/bridge/README.md): 150 s per rate,
  sampled every 10 s after the first minute.
- Values: blue, green, blue, green on each cycle, no red flash. Rate 48005 Hz (+104 ppm) and
  44101 Hz (+23 ppm), steady.
