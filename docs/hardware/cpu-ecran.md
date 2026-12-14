# Carte de calcul et écran

## Choix

Linux sur Rockchip Cortex-A7, UI en Slint. Prototype : Luckfox Pico Ultra W (RV1106G3), déjà
en main. Cible probable : Luckfox Lyra Ultra W (RK3506B). Repli : un module RK3566 avec GPU si
la fluidité manque.

- squeezelite upstream tourne tel quel sous Linux : tous les codecs, lecture synchronisée,
  gapless, sans portage.
- RV1106 et RK3506 embarquent leur DDR3 (256 ou 512 Mo) : ils échappent à la hausse des prix
  mémoire qui a touché les Raspberry Pi.
- Aucune des deux n'a de GPU 3D. L'UI est rendue par le CPU, d'où une interface sobre et une
  mesure sur carte avant de s'engager (voir [../software/ui.md](../software/ui.md)).
- Les deux cartes Luckfox Ultra ont le même format, 8 Go d'eMMC, l'Ethernet 100 Mb et un module
  PoE 5 V optionnel : le boîtier ne change pas de l'une à l'autre.

## Comparatif

Repris de la page concept. Démarrage, consommation et fluidité sont des estimations : aucun
benchmark public de Slint sur ces puces n'existe.

| | ESP32-P4 | RV1106G3 (Pico Ultra W) | RK3506B (Lyra Ultra W) | RK3566 |
|---|---|---|---|---|
| CPU | 2 cœurs RISC-V 400 MHz | 1 cœur A7 1,2 GHz | 3 cœurs A7 1,2 GHz | 4 cœurs A55 1,6 GHz |
| RAM | 32 Mo PSRAM | 256 Mo intégrés | 512 Mo | 1 à 8 Go LPDDR4 |
| Rendu de l'UI | logiciel, bridé par la PSRAM | logiciel, partagé avec l'audio | logiciel, un cœur dédié | GPU Mali-G52 |
| Écran | DSI | RGB parallèle | DSI 2 voies, jusqu'à 1280×800 | DSI |
| Lecteur LMS | squeezelite-esp32 à porter | squeezelite upstream | squeezelite upstream | squeezelite upstream |
| Réseau | 100 Mb, Wi-Fi 6 par C6 | 100 Mb, Wi-Fi 6 2,4 GHz | 100 Mb, Wi-Fi 6 2,4 GHz | gigabit, Wi-Fi selon carte |
| Démarrage (estimé) | 1 à 2 s | 2 à 5 s | 3 à 5 s | 4 à 7 s |
| Conso au repos (estimée) | < 1 W | < 1 W | environ 1 W | 1,5 à 2,5 W |
| Noyau | ESP-IDF | BSP Rockchip 5.10 | BSP Rockchip 6.1 | mainline |
| Statut | écarté | prototype | cible probable | repli |

L'ESP32-P4 est écarté : Slint y fait un rendu logiciel comme LVGL, et le goulot reste de pousser
518 000 pixels par image dans de la PSRAM.

Le RV1106G3 est un bon prototype et une cible incertaine : son cœur unique rend l'UI et décode
l'audio en même temps, et il n'a pas de sortie DSI.

## Luckfox Pico Ultra W (RV1106G3)

Cotes relevées sur le modèle STEP Luckfox (`luckfox-pico-ultra_w.stp`, voir
[hw/vendor](../../hw/vendor/README.md)) :

| Élément | Valeur |
|---|---|
| Carte | 50 × 50 mm |
| Hauteur totale | 18,2 mm : USB-A 14,15 et RJ45 13,4 au-dessus du circuit, 2,46 dessous |
| Fixation | 4 trous Ø2,7, entraxe 45,1 mm |
| Bord arrière | RJ45 et USB-A côte à côte |
| Bord opposé | USB-C |
| Écran | connecteur FPC 40 broches au pas de 0,5 mm (RGB parallèle), le long du bord gauche |
| Wi-Fi | antenne externe sur prise IPEX |
| Broches | deux rangées 2 × 13 d'après le modèle 3D, brochage à reprendre du wiki |

- Mémoire : 256 Mo de DDR3 dans la puce, 8 Go d'eMMC.
- Réseau : Ethernet 100 Mb, Wi-Fi 6 en 2,4 GHz seulement, Bluetooth 5.2.
- Noyau : BSP Rockchip 5.10 du SDK Luckfox.
- Audio : le bus I2S0 sort sur les broches 64 à 71, où un utilisateur a déjà branché un
  MAX98357. **À vérifier** : que ces broches restent libres une fois l'écran RGB câblé. Sinon,
  repli sur un DAC USB.
- Wi-Fi 2,4 GHz seul : suffisant pour du FLAC, à valider dans un environnement radio chargé.

## Luckfox Lyra Ultra W (RK3506B)

- Même format que la Pico Ultra W. La position exacte de chaque connecteur est à comparer sur
  son modèle 3D (dépôt `Luckfox-Lyra-docs`) avant de figer la plaque arrière du tiroir.
- 3 cœurs A7 à 1,2 GHz, 512 Mo, noyau BSP 6.1.
- **Sortie écran en DSI seulement** (2 voies, jusqu'à 1280×800) : elle ne peut pas piloter le
  LF40-720720-ARK, qui est en RGB. Passer à la Lyra demande un écran 720×720 DSI, à trouver.
- I2S documenté sur le wiki Luckfox (page Lyra pinout I2S).

## Repli RK3566

Module avec GPU Mali-G52 : la même UI Slint passe en rendu GPU. À prendre si le banc de la Pico
Ultra donne moins de 40 i/s environ sur un swipe plein écran. Candidat cité : Luckfox Core3566
(non étudié).

## Écran Luckfox LF40-720720-ARK

| Élément | Valeur | Source |
|---|---|---|
| Dalle | IPS 4″ 720×720, tactile capacitif | Luckfox |
| Tactile | GT911, I2C | Luckfox |
| Interface | RGB parallèle, FPC 40 broches 0,5 mm | Luckfox |
| Verre | 84 × 84 mm | plan Luckfox |
| Zone active | 71,93 × 71,93 mm | plan Luckfox |
| Nappe | sort du bord bas, 15 mm sous le verre | plan Luckfox |
| Carte adaptateur | 35 × 21 mm | plan Luckfox |
| Fixation | aucun trou : l'écran se cale dans la façade | plan Luckfox |
| Épaisseur | **non publiée**, prise à 6 mm dans plan.py | à mesurer |
| Prix | 29,99 $ | Waveshare, décembre 2026 |

La nappe remonte derrière l'écran jusqu'au Luckfox : prévoir une nappe 40 broches de 150 mm
(longueur à confirmer à réception, voir [boitier-a.md](boitier-a.md)).

## Sources

- Wiki Luckfox Pico Ultra : https://wiki.luckfox.com/Luckfox-Pico-Ultra/ (pages RGB-Screen,
  Audio) ; arbre de périphériques : https://wiki.luckfox.com/Luckfox-Pico-RV1106/SDK/Device-Tree/
- Wiki Lyra, I2S : https://wiki.luckfox.com/Luckfox-Lyra/Buildroot/Lyra-pinout/I2S/
- Écran : https://www.luckfox.com/Displays/LCD-Panel/LF40-720720-ARK et
  https://www.waveshare.com/lf40-720720-ark.htm
- Cartes : https://www.waveshare.com/luckfox-pico-ultra.htm,
  https://www.waveshare.com/luckfox-lyra-ultra.htm
- Module PoE : https://wiki.luckfox.com/Luckfox-PoE-Module
- Modèles 3D : [hw/vendor/README.md](../../hw/vendor/README.md)
