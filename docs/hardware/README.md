# Matériel

Le prototype A est un radio-réveil de chevet construit avec des modules du commerce : une carte
Luckfox, un écran tactile 4″ carré, une carte ampli I2S, un haut-parleur large bande avec un
radiateur passif, un module batterie 3S et trois commandes physiques, dans un boîtier imprimé
en 3D. La page [concept](../concept/index.html) en donne la présentation illustrée ; ce dossier
en garde les cotes, les références et les sources.

Aucune pièce n'a encore été essayée ensemble. Ce qui n'est publié par aucun fabricant est
marqué « à mesurer » ou « à vérifier ».

## Schéma de principe

```
 bloc secteur 12,6 V 2 A
          │ jack DC 5,5 × 2,1
          ▼
 ┌─────────────────────┐   9 à 12,6 V (bornier)   ┌──────────────────────┐
 │ UPS Module 3S       │─────────────────────────▶│ HiFiBerry Amp4       │──▶ RS100-4 4 Ω
 │ 3 × 18650, INA219   │                          │ TAS5756M DAC+ampli   │    + DMA105-PR
 └─────────────────────┘                          └──────────────────────┘
          │ 5 V + I2C (connecteur 2×4)                     ▲ I2S, I2C, 3,3 V, masse
          ▼                                                │
 ┌──────────────────────────────────────────────────────────┴──┐
 │ Luckfox Pico Ultra W (RV1106G3), Ethernet, Wi-Fi 6, eMMC    │
 │  ├─ nappe RGB 40 broches ──▶ écran LF40-720720-ARK + GT911  │
 │  ├─ GPIO ◀── encodeur PEC11R (A, B, clic)                    │
 │  ├─ GPIO ◀── barre snooze (2 × D2F-01F), veille (B3F-4055)   │
 │  ├─ I2C ◀── capteur de lumière (à choisir), jauge INA219     │
 │  └─ RTC sauvegardée (pile ou supercap : à vérifier)          │
 └─────────────────────────────────────────────────────────────┘
```

Deux rails sortent du module batterie : 9 à 12,6 V pour l'ampli, 5 V régulés pour la carte et
l'écran. Le Luckfox ne fournit à l'ampli que le signal I2S et la commande I2C.

## Fichiers

| Fichier | Contenu |
|---|---|
| [cpu-ecran.md](cpu-ecran.md) | Cartes Luckfox (prototype et cible), repli RK3566, écran 720×720 |
| [audio.md](audio.md) | Cartes ampli comparées, haut-parleur, radiateur passif |
| [alimentation.md](alimentation.md) | Module UPS 3S, cellules, rails, bloc secteur, PoE |
| [boitier-a.md](boitier-a.md) | Boîtier A : implantation, jeux, câblage, montage ; B et C en bref |
| [commandes.md](commandes.md) | Encodeur et bouton de volume, barre snooze, veille, capteur |
| [nomenclature.md](nomenclature.md) | Liste d'achat par fournisseur, prix relevés, budget |

Les plans cotés sont générés par [hw/boitier-a/plan.py](../../hw/boitier-a/plan.py), qui
réécrit les planches de la page concept et refuse tout jeu de moins de 1 mm. Les modèles 3D et
fiches des constructeurs sont listés dans [hw/vendor/README.md](../../hw/vendor/README.md).

## Choix arrêtés

- Prototype sur Luckfox Pico Ultra W, déjà en main ; cible probable Luckfox Lyra Ultra W.
- Écran Luckfox LF40-720720-ARK, 4″ 720×720, RGB parallèle.
- Ampli HiFiBerry Amp4 proposé ; Innomaker AMP Pro en alternative (choix humain en attente).
- Haut-parleur Dayton RS100-4 (le ND91-4 prévu d'abord n'est plus en stock) et radiateur
  passif Dayton DMA105-PR.
- Batterie : UPS Module 3S, Waveshare ou son clone LAFVIN.
- Boîtier A, 210 × 120 × 125 mm, premier à prototyper.

## Questions ouvertes côté matériel

- Fluidité de l'UI sans GPU : banc Slint sur la Pico Ultra avant de figer la carte.
- Écran DSI 720×720 pour la Lyra, qui n'a pas de sortie RGB : à trouver.
- Amp4 sur toute la décharge de la batterie (9 V en fin de décharge, 12 V minimum annoncé).
- Bus I2S0 de la Pico Ultra W encore libre une fois l'écran RGB câblé : à vérifier.
- PoE ou batterie ; jack casque ; tweeter en 2 voies après écoute du large bande seul.
