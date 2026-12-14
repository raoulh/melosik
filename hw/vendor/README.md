# hw/vendor/

Modèles 3D et fiches des constructeurs. Ils ne sont pas versionnés : trop lourds (le STEP de la
Pico Ultra W fait 18,6 Mo, celui de la Lyra 35 Mo zippé), et leurs conditions de
redistribution n'ont pas été vérifiées. On les télécharge ici, un sous-dossier par constructeur (`luckfox/`, `dayton/`,
`hifiberry/`…), ignoré par git.

Les cotes qui en sont tirées sont recopiées, avec leur source, dans
[docs/hardware/](../../docs/hardware/README.md).

## Modèles 3D

| Pièce | URL | Usage |
|---|---|---|
| Luckfox Pico Ultra W | https://github.com/LuckfoxTECH/Luckfox-Pico-docs/raw/main/Hardware/3D-Models/luckfox-pico-ultra_w.stp | cotes de la carte, hauteur des connecteurs, trous |
| Luckfox Lyra Ultra W | https://github.com/LuckfoxTECH/Luckfox-Lyra-docs | STEP, DXF et module PoE de la Lyra |
| Dayton RS100-4 | https://www.daytonaudio.com/images/resources/3D-Scans/rs100-4_and_-8_3D_Files.zip | enveloppe du haut-parleur, volume déplacé |
| HiFiBerry Amp4 | https://www.hifiberry.com/wp-content/uploads/2023/09/amp4.zip | cotes de la carte et des entretoises |
| Waveshare UPS Module 3S | https://www.waveshare.com/img/devkit/accBoard/UPS-Module-3S/UPS-Module-3S-details-size.jpg | cotes de la carte (dessin, pas de STEP relevé) |

## Fiches techniques

| Pièce | URL |
|---|---|
| Écran LF40-720720-ARK | https://www.luckfox.com/Displays/LCD-Panel/LF40-720720-ARK |
| Wiki Pico Ultra (écran RGB, audio) | https://wiki.luckfox.com/Luckfox-Pico-Ultra/ |
| Wiki Lyra, I2S | https://wiki.luckfox.com/Luckfox-Lyra/Buildroot/Lyra-pinout/I2S/ |
| Module PoE Luckfox | https://wiki.luckfox.com/Luckfox-PoE-Module |
| HiFiBerry Amp4 | https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/ |
| Brochage Amp4 | https://www.hifiberry.com/wp-content/uploads/2023/09/amp4-connections.jpg |
| Innomaker AMP Pro | https://github.com/INNO-MAKER/AMP-Pro |
| Innomaker AMP HAT (pilote, overlay) | https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi |
| Infineon KIT_40W_AMP_HAT_ZW, notice | https://www.infineon.com/assets/row/public/documents/24/44/infineon-class-d-audio-amplifier-evaluation-board-kit-40w-amp-hat-zw-usermanual-en.pdf |
| Infineon KIT_40W_AMP_HAT_ZW, note d'application | https://www.mouser.com/datasheet/2/196/Infineon-KIT_40W_AMP_HAT_ZW-ApplicationNotes-v01_0-1775652.pdf |
| Waveshare UPS Module 3S | https://www.waveshare.com/wiki/UPS_Module_3S |
| Dayton RS100-4 | https://www.daytonaudio.com/images/resources/295-378-dayton-audio-rs100-4-spec-sheet-revised.pdf |
| Dayton DMA105-PR | https://www.daytonaudio.com/images/resources/295-597--dayton-audio-dma105-pr-specification-sheet.pdf |
| Bourns PEC11R | https://www.bourns.com/docs/Product-Datasheets/PEC11R.pdf |
| Omron D2F | https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf |
| Omron B3F | https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf |
| Omron B32 | https://omronfs.omron.com/en_US/ecb/products/pdf/en-b32.pdf |

Une URL morte se remplace ici, avec la date du nouveau relevé ; une cote qui change se reporte
dans docs/hardware et dans plan.py.
