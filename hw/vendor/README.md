# hw/vendor/

Manufacturers' 3D models and datasheets. They are not versioned: too heavy (the STEP of the
Pico Ultra W is 18.6 MB, the Lyra one 35 MB zipped), and their redistribution terms have not
been checked. Download them here, one subfolder per manufacturer (`luckfox/`, `dayton/`,
`hifiberry/`…), ignored by git.

The dimensions taken from them are copied, with their source, into
[docs/hardware/](../../docs/hardware/README.md).

## 3D models

| Part | URL | Use |
|---|---|---|
| Luckfox Pico Ultra W | https://github.com/LuckfoxTECH/Luckfox-Pico-docs/raw/main/Hardware/3D-Models/luckfox-pico-ultra_w.stp | board dimensions, connector height, holes |
| Luckfox Lyra Ultra W | https://github.com/LuckfoxTECH/Luckfox-Lyra-docs | STEP, DXF and PoE module of the Lyra |
| Dayton RS100-4 | https://www.daytonaudio.com/images/resources/3D-Scans/rs100-4_and_-8_3D_Files.zip | speaker envelope, displaced volume |
| HiFiBerry Amp4 | https://www.hifiberry.com/wp-content/uploads/2023/09/amp4.zip | board and standoff dimensions |
| Waveshare UPS Module 3S | https://www.waveshare.com/img/devkit/accBoard/UPS-Module-3S/UPS-Module-3S-details-size.jpg | board dimensions (drawing) |
| Waveshare UPS Module 3S, STEP (read 2026-12-24) | https://files.waveshare.com/upload/3/38/UPS_Module_3Sstep.zip | cell holder, holes; the XH connectors are not in it |
| Waveshare UPS Module 3S, DXF (read 2026-12-24) | https://files.waveshare.com/upload/f/f6/UPS_Module_3Sdxf.zip | board outline, holes |
| Luckfox LF40-720720-ARK screen | https://www.luckfox.com/image/catalog/LCD-OLED/LF40-720720-ARK/LF40-720720-ARK-details-size.jpg | glass, active area, adapter board; tail scaled on the drawing (no STEP found) |

## Datasheets

| Part | URL |
|---|---|
| LF40-720720-ARK screen | https://www.luckfox.com/Displays/LCD-Panel/LF40-720720-ARK |
| Pico Ultra wiki (RGB screen, audio) | https://wiki.luckfox.com/Luckfox-Pico-Ultra/ |
| Lyra wiki, I2S | https://wiki.luckfox.com/Luckfox-Lyra/Buildroot/Lyra-pinout/I2S/ |
| Luckfox PoE module | https://wiki.luckfox.com/Luckfox-PoE-Module |
| HiFiBerry Amp4 | https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/ |
| Amp4 pinout | https://www.hifiberry.com/wp-content/uploads/2023/09/amp4-connections.jpg |
| Innomaker AMP Pro | https://github.com/INNO-MAKER/AMP-Pro |
| Innomaker AMP HAT (driver, overlay) | https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi |
| Infineon MA12070P | https://www.infineon.com/assets/row/public/documents/24/49/infineon-ma12070p-datasheet-en.pdf |
| Raspberry Pi RP2040 | https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf |
| Raspberry Pi Pico | https://datasheets.raspberrypi.com/pico/pico-datasheet.pdf |
| Waveshare RP2040-Zero, schematic | https://files.waveshare.com/upload/4/4c/RP2040_Zero.pdf |
| Infineon KIT_40W_AMP_HAT_ZW, user manual | https://www.infineon.com/assets/row/public/documents/24/44/infineon-class-d-audio-amplifier-evaluation-board-kit-40w-amp-hat-zw-usermanual-en.pdf |
| Infineon KIT_40W_AMP_HAT_ZW, application note | https://www.mouser.com/datasheet/2/196/Infineon-KIT_40W_AMP_HAT_ZW-ApplicationNotes-v01_0-1775652.pdf |
| Waveshare UPS Module 3S | https://www.waveshare.com/wiki/UPS_Module_3S |
| Waveshare UPS Module 3S, schematic (read 2026-12-24) | https://files.waveshare.com/wiki/UPS%20Module%203S/Ups01.pdf |
| ABLIC S-8254A, battery protection of that module (read 2026-12-24) | https://www.ablic.com/en/doc/datasheet/battery_protection/S8254A_E.pdf |
| JST XH connector (copy, read 2026-12-24) | https://pcb.mit.edu/labs/lab_01_Altium/eXH.pdf |
| Littelfuse 215 fuse (copy, read 2026-12-24) | https://elog.ph.ed.ac.uk/AIDA/180623_023435/2290195.pdf |
| ESKA 121710 fuse holder (read 2026-12-24) | https://cdn-reichelt.de/documents/datenblatt/C400/ESKA-SICHERUNGSHALTER.pdf |
| HellermannTyton MB2APT-A adhesive base (read 2026-12-24) | https://cdn-reichelt.de/documents/datenblatt/C700/HT%20151-02243.pdf |
| Belden 9921, AWG 22 reference wire (read 2026-12-24) | https://catalog.belden.com/techdata/EN/9921_techdata.pdf |
| Mean Well GST36E, 12 V 3 A adapter (read 2027-01-01) | https://meanwellaustralia.com.au/sites/default/files/2024-11/MEAN%20WELL%20GST36E%20Data%20Sheet.pdf |
| HCTL HC-DC022B-F-2WB-2.0 panel jack, not chosen (read 2027-01-01) | https://datasheet.lcsc.com/datasheet/pdf/80e407c7b14e468e084fab4b61e52a4d.pdf |
| XKB DC-022B-2.0 panel jack, not chosen (read 2027-01-01) | https://datasheet.lcsc.com/datasheet/pdf/70bfb7767eacf8fb8e5aa128291e3c14.pdf |
| Same Sky PJ-005A panel jack of the radio without a battery (read 2027-01-01) | https://www.sameskydevices.com/product/resource/pj-005a.pdf |
| PX-55 heat-shrink sleeve, FREI SDH 3,2 SW (read 2026-12-24) | https://cdn-reichelt.de/documents/datenblatt/D800/DATENBLATTPX55.pdf |
| Dayton RS100-4 | https://www.daytonaudio.com/images/resources/295-378-dayton-audio-rs100-4-spec-sheet-revised.pdf |
| Dayton DMA105-PR | https://www.daytonaudio.com/images/resources/295-597--dayton-audio-dma105-pr-specification-sheet.pdf |
| Dayton RS100-4, copy read on 22 Dec 2026 | https://docs.soundimports.eu/pdf_dayton%20audio_RS100-4_1.pdf |
| Dayton RS100-4 measurement file, read on 22 Dec 2026 | https://docs.soundimports.eu/RS100-4%20Measurement%20File.zip |
| Dayton DMA105-PR, copy read on 22 Dec 2026 | https://docs.soundimports.eu/DMA105-PR-Datasheet.pdf |
| Bourns PEC11R | https://www.bourns.com/docs/Product-Datasheets/PEC11R.pdf |
| Omron D2F | https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf |
| ROHM BH1750FVI light sensor, 2010.04 Rev.C (copy at a vendor, read 2026-12-28) | https://www.elechouse.com/elechouse/images/product/Digital%20light%20Sensor/bh1750fvi-e.pdf |
| Omron B3F | https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf |
| JST SH connector, header and housing (read 2027-01-01) | http://www.jst-mfg.com/product/pdf/eng/eSH.pdf |
| UL1571 wire, conductor and insulation (read 2027-01-02) | https://www.letronic.de/de/produkte/kabel/pdf/368/ul-1571.pdf |
| UL1061 wire, Remington (read 2027-01-02) | https://www.remingtonindustries.com/content/UL1061%20Hook%20Up%20Wire%20Data%20Sheet.pdf |
| UL1007 wire, Remington (read 2027-01-02) | https://www.remingtonindustries.com/content/UL1007%20Hook%20Up%20Wire%20Data%20Sheet.pdf |
| FREI GF 62-6 stick-on foot, Ø20.6 (vendor page, read 2026-12-24; gives both 5 and 6 mm high) | https://www.reichelt.com/de/en/shop/product/adhesive_feet_20_6_mm_5_mm_black_6-pack-53677 |
| ruthex RX-M3x5.7 heat-set insert (candidate, vendor page, read 2026-12-22) | https://www.3djake.com/ruthex/threaded-insert-m3-100-pieces |
| RS PRO 204-0616 heat-set insert (hole diameter, vendor page, read 2026-12-22) | https://uk.rs-online.com/web/p/threaded-inserts/2040616 |
| ISO 7380-1 button head screws, dimensions and length tolerance (fastener vendor's table, read 2026-12-31) | https://westfieldfasteners.co.uk/Standards/ScrewBolt_SHBtn_M.html |
| DIN 912 cap screws, close to ISO 4762, length tolerance (same vendor, read 2026-12-31) | https://westfieldfasteners.co.uk/Standards/ScrewBolt_SHCap_M.html |
| Depth of a blind insert hole (printer maker's guide, read 2026-12-22) | https://qidi3d.com/blogs/guides/heat-set-inserts-3d-prints |
| Hexagon keys, arm lengths after DIN ISO 2936 (fastener site's table, read 2026-12-31) | https://fasten.it/en/Norms/Norm/DIN%20ISO%202936 |
| Pinecil soldering iron, length with its tip (maker's page, read 2026-12-31) | https://pine64.org/documentation/Pinecil/Further_information/Specifications/ |
| Solid 30 AWG wire-wrap wire, outside diameter 0.02 in (vendor page, read 2026-12-31) | https://www.mcmaster.com/product/3113N6/ |
| Waveshare RP2040-Zero, dimension drawing (read 2026-12-23) | https://www.waveshare.com/w/upload/f/f4/900px-RP2040-Zero-details-size.jpg |
| Waveshare RP2040-Zero, pinout (read 2026-12-23) | https://www.waveshare.com/w/upload/1/1f/900px-RP2040-Zero-details-7.jpg |
| Waveshare RP2040-Zero, STEP model (read 2026-12-23) | https://files.waveshare.com/upload/f/f7/RP2040_Zero_stp.zip |
| Waveshare RP2040-Zero, schematic (read 2026-12-23) | https://files.waveshare.com/upload/4/4c/RP2040_Zero.pdf |
| onsemi 2N3904 datasheet, 2N3904/D (read 2026-12-23) | https://www.onsemi.com/download/data-sheet/pdf/2n3904-d.pdf |
| onsemi BC547 family datasheet, BC550/D (read 2026-12-23) | https://www.onsemi.com/pdf/datasheet/bc550-d.pdf |
| onsemi PN2222A datasheet, PN2222/D (read 2026-12-23) | https://www.onsemi.com/download/data-sheet/pdf/pn2222-d.pdf |
| onsemi P2N2222A datasheet, P2N2222A/D (read 2026-12-23) | https://www.onsemi.com/download/data-sheet/pdf/p2n2222a-d.pdf |
| KEMET radial X7R capacitors, C1050 (read 2026-12-23) | https://content.kemet.com/datasheets/KEM_C1050_GOLDMAX_X7R.pdf |
| Harwin M20-999 male pin strip, drawing DRG-00479 (read 2026-12-23) | https://content.harwin.com/m/0df15f6e0f9f48e2/original/DRG-00479-Technical-Drawing-Datasheet-M20-999-pdf.pdf |
| Harwin M20-9990646, 1×6 male header (seen in a search result of 2026-12-27, page not opened) | https://www.digikey.co.uk/en/products/detail/harwin-inc/M20-9990646/3728234 |
| TE 926475-6, 1×6 female housing (read 2026-12-27) | https://www.te.com/en/product-926475-6.html |
| USB Type-C specification R2.5, plug dimensions (read 2026-12-23) | https://www.usb.org/sites/default/files/USB%20Type-C%202.5%20Release%20202603.zip |
| Hardware design with RP2040 (read 2027-01-01) | https://datasheets.raspberrypi.com/rp2040/hardware-design-with-rp2040.pdf |
| Winbond W25Q128JV flash (read 2027-01-01) | https://www.lcsc.com/datasheet/lcsc_datasheet_1811142111_Winbond-Elec-W25Q128JVSIQ_C97521.pdf |
| Abracon ABM8-272-T3 crystal (read 2027-01-01) | https://www.lcsc.com/datasheet/lcsc_datasheet_2410121909_Abracon-LLC-ABM8-272-T3_C20625731.pdf |
| Diodes AP2112K-3.3 regulator (read 2027-01-01) | https://www.lcsc.com/datasheet/lcsc_datasheet_2304140030_Diodes-Incorporated-AP2112K-3-3TRG1_C51118.pdf |
| B5819W diode (read 2027-01-01) | https://www.lcsc.com/datasheet/lcsc_datasheet_2304140030_Jiangsu-Changjing-Electronics-Technology-Co---Ltd--B5819W-SL_C8598.pdf |
| MMBT3904 transistor (read 2027-01-01) | https://www.lcsc.com/datasheet/lcsc_datasheet_2207041900_Jiangsu-Changjing-Electronics-Technology-Co---Ltd--MMBT3904-RANGE-100-300_C20526.pdf |
| OPSCO SK6805-EC20 light (read 2027-01-02) | https://wmsc.lcsc.com/wmsc/upload/file/pdf/v2/lcsc/2108251530_OPSCO-Optoelectronics-SK6805-EC20_C2890036.pdf |
| HC-PM254-8.5H-2x20PZ socket (read 2027-01-01) | https://datasheet.lcsc.com/datasheet/pdf/32de9893f6bfcd91c60a6fffe2b6d608.pdf?productCode=C22373925 |
| TYPE-C 16PIN 2MD(073) USB-C socket (read 2027-01-01) | https://datasheet.lcsc.com/datasheet/pdf/2d53d8d8199c9dd6666d9bc9ac7c3a1e.pdf?productCode=C2765186 |
| TS-1187A-B-A-B button (read 2027-01-01) | https://www.lcsc.com/datasheet/lcsc_datasheet_2304140030_XKB-Connection-TS-1187A-B-A-B_C318884.pdf |
| JST SH connector (read 2027-01-01) | http://www.jst-mfg.com/product/pdf/eng/eSH.pdf |
| TI TAS5756M, amp chip of the Amp4 (read 2027-01-01) | https://www.ti.com/lit/ds/symlink/tas5756m.pdf |
| PLA Matte data sheet, density, heat deflection (read 2026-12-24) and strength (read 2026-12-29) | https://www.additive-x.com/shop/mpattachments/file/viewonline/id/513/product_id/2261 |

A dead URL is replaced here, with the date of the new reading; a dimension that changes is
carried over into docs/hardware and `hw/enclosure-a/dims.py`.
