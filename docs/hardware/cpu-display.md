# Compute board and screen

## Choice

Linux on Rockchip Cortex-A7, UI in Slint. Prototype: Luckfox Pico Ultra W (RV1106G3), already
in hand. Likely target: Luckfox Lyra Ultra W (RK3506B). Fallback: an RK3566 module with a GPU
if smoothness is lacking.

- Upstream squeezelite runs as is under Linux: all codecs, synchronized playback, gapless,
  no porting.
- RV1106 and RK3506 embed their DDR3 (256 or 512 MB): they escape the memory price increase
  that hit the Raspberry Pi.
- Neither has a 3D GPU. The UI is rendered by the CPU, hence a plain interface and a
  measurement on the board before committing (see [../software/ui.md](../software/ui.md)).
- Both Luckfox Ultra boards have the same form factor, 8 GB of eMMC, 100 Mb Ethernet and an
  optional 5 V PoE module: the enclosure does not change from one to the other.

## Comparison

Taken from the concept page. Boot time, power draw and smoothness are estimates: no public
Slint benchmark exists on these chips.

| | ESP32-P4 | RV1106G3 (Pico Ultra W) | RK3506B (Lyra Ultra W) | RK3566 |
|---|---|---|---|---|
| CPU | 2 RISC-V cores 400 MHz | 1 A7 core 1.2 GHz | 3 A7 cores 1.2 GHz | 4 A55 cores 1.6 GHz |
| RAM | 32 MB PSRAM | 256 MB integrated | 512 MB | 1 to 8 GB LPDDR4 |
| UI rendering | software, limited by the PSRAM | software, shared with audio | software, one dedicated core | Mali-G52 GPU |
| Screen | DSI | parallel RGB | 2-lane DSI, up to 1280×800 | DSI |
| LMS player | squeezelite-esp32 to be ported | upstream squeezelite | upstream squeezelite | upstream squeezelite |
| Network | 100 Mb, Wi-Fi 6 via C6 | 100 Mb, Wi-Fi 6 2.4 GHz | 100 Mb, Wi-Fi 6 2.4 GHz | gigabit, Wi-Fi depends on board |
| Boot (estimated) | 1 to 2 s | 2 to 5 s | 3 to 5 s | 4 to 7 s |
| Idle power (estimated) | < 1 W | < 1 W | about 1 W | 1.5 to 2.5 W |
| Kernel | ESP-IDF | Rockchip BSP 5.10 | Rockchip BSP 6.1 | mainline |
| Status | ruled out | prototype | likely target | fallback |

The ESP32-P4 is ruled out: Slint does software rendering there as LVGL does, and the
bottleneck remains pushing 518,000 pixels per frame into PSRAM.

The RV1106G3 is a good prototype and an uncertain target: its single core renders the UI and
decodes audio at the same time, and it has no DSI output.

## Luckfox Pico Ultra W (RV1106G3)

Dimensions read off the Luckfox STEP model (`luckfox-pico-ultra_w.stp`, see
[hw/vendor](../../hw/vendor/README.md)):

| Item | Value |
|---|---|
| Board | 50 × 50 mm |
| Total height | 18.2 mm: USB-A 14.15 and RJ45 13.4 above the circuit, 2.46 below |
| Mounting | 4 holes Ø2.7, 45.1 mm spacing |
| Rear edge | RJ45 and USB-A side by side |
| Opposite edge | USB-C |
| Screen | 40-pin FPC connector at 0.5 mm pitch (parallel RGB), along the left edge |
| Wi-Fi | external antenna on an IPEX socket |
| Pins | two 2 × 13 rows from the 3D model; pins used: [controls.md](controls.md#pins) |

- Memory: 256 MB of DDR3 in the chip, 8 GB of eMMC.
- Network: 100 Mb Ethernet, Wi-Fi 6 on 2.4 GHz only, Bluetooth 5.2.
- Kernel: Rockchip BSP 5.10 from the Luckfox SDK.
- 2.4 GHz Wi-Fi only: enough for FLAC, to be validated in a crowded radio environment.

### Audio output

The I2S0 bus is not available once the RGB screen is wired: its eight pins are data lines of
the screen. The RV1106 has a single pin mux for I2S0, function 2 on GPIO2_A0-A7 (Linux GPIO
64 to 71); the screen group `lcd_pins` takes the same pins in function 3 as LCD_D8-D15
(SDK `rv1106-pinctrl.dtsi`). The board device tree enables the screen with the full 18-bit
`lcd_pins` group, and the wiki labels these pins LCD_D8-D15 and states that the image is
configured by default for the RGB screen.

| GPIO | Linux # | I2S0 (function 2) | Screen (function 3) | Header position (wiki image) |
|---|---|---|---|---|
| GPIO2_A0 | 64 | SCLK | LCD_D8 | lower 15 |
| GPIO2_A1 | 65 | LRCK | LCD_D9 | lower 13 |
| GPIO2_A2 | 66 | MCLK | LCD_D10 | lower 21 |
| GPIO2_A3 | 67 | SDO3/SDI1 | LCD_D11 | lower 23 |
| GPIO2_A4 | 68 | SDO0 | LCD_D12 | lower 19 |
| GPIO2_A5 | 69 | SDI0 | LCD_D13 | lower 17 |
| GPIO2_A6 | 70 | SDO2/SDI2 | LCD_D14 | upper 18 |
| GPIO2_A7 | 71 | SDO1/SDI3 | LCD_D15 | upper 16 |

- The header positions are counted from the "1 2" and "25 26" marks of the wiki pinout image,
  which does not number each pin: **to be checked** on the board.
- The only I2S controller, `i2s0_8ch` at 0xffae0000 (`rv1106.dtsi`), serves the internal
  audio codec in the board device tree (card `rv1106-acodec`, mclk-fs 256, amp enable on
  GPIO0_A0). Whether that path can run while the external pins carry the screen is not
  published; it is not used.
- Hence the audio leaves the board over USB: the pads of the USB-A port feed an RP2040 seen as
  a standard USB sound card, which drives the amp in I2S (D-30). Wiring and open points:
  [audio.md](audio.md#usb-to-i2s-bridge).
- **The board has one usable USB host port, and the bridge takes it.** A switch connects the only
  USB controller to the USB-A or to the USB-C, never both, and a powered USB-C takes it from the
  USB-A: plugging a USB-C supply or a computer cuts the sound
  ([Luckfox wiki](https://wiki.luckfox.com/Luckfox-Pico-Ultra/USB/), read 2026-12-24). In
  enclosure A the wires of the bridge are soldered under the USB-A port and the drawer plate closes
  it: [route](enclosure-a.md#route-of-the-usb-cable-of-the-bridge).

### RTC

| Item | Value | Source |
|---|---|---|
| RTC | the RV1106's own, kernel `rtc-rockchip`, `/dev/rtc0` | SDK kernel config |
| Clock | 32.768 kHz crystal on the board | Luckfox schematic |
| Backup | `VCC3V3_RTC` feeds `RTC_AVDD3V3` through R14 (100 Ω, 5 %), no diode found; a 2-pin SH1.0 connector marked RTC | Luckfox schematic, pinout photo |
| Cell type | **not known**: no part or chemistry is given for the RTC connector | |
| Holds without 5 V | **to be measured**, without a cell first | |
| Wake alarm | **to be checked**: `/sys/class/rtc/rtc0/wakealarm` present, and which wake it gives (resume from suspend, or power-on); with the UPS the board keeps its 5 V, so resume from suspend is the likely need | |

No cell goes on the RTC connector until its type is known and the charge through R14 is
measured: if the connector sees the 3.3 V domain through 100 Ω, it charges whatever is fitted,
at up to a few mA, and the cell feeds the board back once 5 V is off. **Never fit a
non-rechargeable CR lithium cell (CR1220, CR2032…)** there: charging one is not allowed for
that chemistry. Measure the voltage on the connector with nothing fitted first.

Boot sets the system time from the RTC before the network (`CONFIG_RTC_HCTOSYS`). The kernel
then copies the system time to the RTC every 11 minutes (`CONFIG_RTC_SYSTOHC`), but only once
ntpd has cleared its unsync flag; ntpd's hook `/usr/libexec/melosik/ntp-rtc` writes it
(`hwclock -w`) as soon as the first sync, on the `step` and `stratum` events.

If the RTC does not hold without 5 V, a proposal only (nothing bought, no price checked): a
DS3231 module on I2C2 at 0x68, free on that bus. The common ZS-042 module is reported to
charge its cell through a resistor and a diode (**to be checked** on the module bought): with
a CR2032 that charge path would have to be removed.

## Luckfox Lyra Ultra W (RK3506B)

- Same form factor as the Pico Ultra W. The exact position of each connector is to be compared
  on its 3D model (`Luckfox-Lyra-docs` repository) before fixing the drawer's back plate.
- 3 A7 cores at 1.2 GHz, 512 MB, BSP 6.1 kernel.
- **Display output in DSI only** (2 lanes, up to 1280×800): it cannot drive the
  LF40-720720-ARK, which is RGB. Moving to the Lyra requires a 720×720 DSI screen, to be found.
- I2S documented on the Luckfox wiki (Lyra pinout I2S page).

## RK3566 fallback

Module with a Mali-G52 GPU: the same Slint UI switches to GPU rendering. To be taken if the
Pico Ultra benchmark gives less than about 40 fps on a full-screen swipe. Candidate cited:
Luckfox Core3566 (not studied).

## Luckfox LF40-720720-ARK screen

| Item | Value | Source |
|---|---|---|
| Panel | 4″ IPS 720×720, capacitive touch | Luckfox |
| Touch | GT911, I2C | Luckfox |
| Interface | parallel RGB, 40-pin 0.5 mm FPC | Luckfox |
| Glass | 84 × 84 mm | Luckfox drawing alone, not measured on the part: **to be measured** |
| Corners of the glass | square | seen on the part by the human, 2026-12-25 |
| Active area | 71.93 × 71.93 mm | Luckfox drawing |
| Tail (flat cable) | leaves the bottom edge; bottom of its connector about 15 mm below the glass when flat | scaled on the Luckfox drawing, ±0.5 mm: **to be measured** |
| Tail, width and place, on the part | 49 mm, -22 to +27 mm from the axis of the glass, seen from the front, touch part and chip included | measured by the human, 2026-12-22 |
| Tail, width and place, on the drawing | 48 mm, -18.2 to +29.8 mm: 3.3 mm further right on average; the enclosure [covers both](enclosure-a.md#screen-tail) | scaled on the Luckfox drawing, ±0.5 mm |
| Tail, fold below the glass | less than 1 mm, folded back | measured by the human, 2026-12-22 |
| Adapter board | 35 × 21 mm | Luckfox drawing |
| Mounting | no holes on the screen: enclosure A holds it in its face with a printed clamp | Luckfox drawing, [enclosure-a.md](enclosure-a.md) |
| Thickness | 3.34 mm for the whole screen, 1.35 mm at the rim of the glass with its adhesive tape | not published; measured by the human, 2026-12-23 ([D-46](../DECISIONS.md)) |
| Price | $29.99 | Waveshare, Dec 2026 |

The ribbon runs back behind the screen to the Luckfox: plan on a 200 mm 40-pin ribbon,
long enough to be plugged with the drawer partly out
([enclosure-a.md](enclosure-a.md#assembly-order), step 10).

## Sources

- Luckfox Pico Ultra wiki: https://wiki.luckfox.com/Luckfox-Pico-Ultra/ (RGB-Screen and Audio
  pages); device tree: https://wiki.luckfox.com/Luckfox-Pico-RV1106/SDK/Device-Tree/
- Pico Ultra pinout and GPIO numbering: https://wiki.luckfox.com/Luckfox-Pico-Ultra/GPIO
  (read 2026-12-19)
- I2S0 and screen pin mux, read 2026-12-19 on branch `main` at 824b817f889c of
  https://github.com/LuckfoxTECH/luckfox-pico, in `sysdrv/source/kernel/arch/arm/boot/dts/`:
  `rv1106-pinctrl.dtsi` (nodes `i2s0_pins` and `lcd_pins`), `rv1106.dtsi` (`i2s0_8ch`) and
  `rv1106-luckfox-pico-ultra-ipc.dtsi` (`&rgb`, acodec card)
- Lyra wiki, I2S: https://wiki.luckfox.com/Luckfox-Lyra/Buildroot/Lyra-pinout/I2S/
- Screen: https://www.luckfox.com/Displays/LCD-Panel/LF40-720720-ARK and
  https://www.waveshare.com/lf40-720720-ark.htm
- Boards: https://www.waveshare.com/luckfox-pico-ultra.htm,
  https://www.waveshare.com/luckfox-lyra-ultra.htm
- PoE module: https://wiki.luckfox.com/Luckfox-PoE-Module
- Luckfox Pico Ultra W schematic (PDF dated 2024-07-12):
  https://raw.githubusercontent.com/LuckfoxTECH/Luckfox-Pico-docs/main/Hardware/Schematic/Luckfox-Pico-Ultra-W.pdf
- RTC page of the wiki: https://wiki.luckfox.com/Luckfox-Pico-Ultra/RTC
- 3D models: [hw/vendor/README.md](../../hw/vendor/README.md)
