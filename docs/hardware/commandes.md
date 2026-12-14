# Commandes et capteur

Trois commandes physiques sur le dessus, toutes au-dessus du compartiment électronique : barre
snooze, bouton veille, molette de volume. Position et perçages : planche « dessus » de la
[page concept](../concept/index.html) et constantes `ENC`, `SNOOZE`, `STANDBY` de
[plan.py](../../hw/boitier-a/plan.py) (repère dans [boitier-a.md](boitier-a.md)).

## Volume : encodeur Bourns PEC11R

| Élément | Valeur | Source |
|---|---|---|
| Référence achetée | Audiophonics 12121, 3 € (13/12/2026) | Audiophonics |
| Référence Bourns exacte | **à vérifier** (Audiophonics ne la donne pas) | |
| Crans | 24 crans, 12 impulsions par tour, poussoir intégré (clic = pause) | Audiophonics |
| Équivalent DigiKey | PEC11R-4215F-S0024 (24 crans, 24 impulsions), 2,71 € | DigiKey |
| Axe | Ø6 à méplat, 15 mm | fiche Bourns |
| Canon | M7 × 0,75, 5 mm de long | fiche Bourns |
| Corps | 12,5 × 13,4 × 6,5 mm, broches de 3,7 dessous | fiche Bourns |
| Encombrement sous le dessus | 10,2 mm broches comprises | plan.py |
| Position | X 175, Y 92 | plan.py |

Montage : le canon ne dépasse que de 5 mm. Le dessus est aminci à 2 mm autour du trou Ø7,5,
avec une poche de 1 mm à la forme du corps de l'encodeur : elle laisse la place à la rondelle et
à l'écrou, et empêche l'encodeur de tourner. L'axe dépasse alors de 13 mm.

L'équivalent DigiKey donne 24 impulsions par tour au lieu de 12 : le logiciel doit connaître
la référence montée.

## Bouton de volume

| Référence | Description | Prix (Audiophonics, 13/12/2026) |
|---|---|---|
| **18638 (retenu)** | aluminium noir Ø35 × 16,3, axe Ø6 à méplat, vis de blocage | 5,90 € |
| 14332 | Ø25, alternative plus petite | 4,20 € |
| K006B 8009 | alternative | 8,50 € |
| OKW A1432260 | alternative chez TME, **réf à vérifier** | non relevé |

Profondeur d'alésage du 18638 **à mesurer** : elle fixe la hauteur du bouton au-dessus du
dessus (1 mm de jeu prévu, haut du bouton à Z 137,3 dans plan.py).

## Barre snooze

| Élément | Valeur | Source |
|---|---|---|
| Interrupteurs | 2 × Omron D2F-01F, 12,8 × 5,8 × 6,5 mm | fiche Omron |
| Force | 0,74 N chacun | fiche Omron |
| Surcourse | 0,25 mm seulement | fiche Omron |
| Contacts | dorés, courant minimal d'environ 1 mA | fiche Omron |
| Prix | 1,53 € (TME), 1,84 € (DigiKey) | relevés en décembre 2026 |
| Barre | X 118 à 176, Y 28 à 46, 6 mm de haut | plan.py |
| Circuit des interrupteurs | à Z 107, poussoir à 7,5 mm au plus au-dessus | plan.py |

Principe mécanique :

- La barre pivote sur son bord arrière : elle ne se coince pas quand on tape sur un bout.
- Elle appuie sur les deux micro-rupteurs par des languettes souples imprimées, et bute sur
  le dessus : les D2F n'admettent que 0,25 mm de surcourse.
- Un ressort lame imprimé la remonte.
- Les deux rupteurs sont câblés sur deux entrées, ou en parallèle sur une seule : **à
  décider** avec le logiciel (deux entrées permettent de détecter un rupteur mort).

## Veille

| Élément | Valeur | Source |
|---|---|---|
| Bouton | Omron B3F-4055, 12 × 12 mm | fiche Omron B3F |
| Capuchon | Omron B32-1610, Ø9,5 | fiche Omron B32 |
| Perçage | Ø9,7 ; capuchon 3 mm au-dessus du dessus | plan.py |
| Position | X 192, Y 37 | plan.py |
| Prix | 0,48 € et 0,46 € | DigiKey, décembre 2026 |

## Câblage des entrées

Rappels de 3,3 kΩ vers le 3,3 V sur chaque entrée : 1 mA sous 3,3 V, le minimum des contacts
dorés des D2F. Les rappels internes du SoC, trop faibles, ne suffisent pas à nettoyer ces
contacts. Anti-rebond en logiciel. GPIO exacts **à choisir** sur le brochage du Luckfox, hors
des broches de l'écran RGB et de l'I2S.

## Capteur de lumière

Sert à passer en horloge de nuit sur fond noir. Placé au-dessus de l'écran, en façade
(X 200, Z 110 dans plan.py). Modèle **à choisir** (un capteur I2C partagerait le bus de la
jauge), avec une fenêtre dans la façade.

## Sources

- Bourns PEC11R : https://www.bourns.com/docs/Product-Datasheets/PEC11R.pdf
- Encodeur Audiophonics : https://www.audiophonics.fr/fr/encodeurs-rotatifs/bourns-pec11r-encodeur-numerique-rotatif-24-positions-bouton-poussoir-axe-meplat-p-12121.html
- Bouton 18638 : https://www.audiophonics.fr/fr/boutons-volume-6mm/bouton-aluminium-axe-meplat-40mm-o6mm-noir-p-18638.html
- Omron D2F : https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf
- Omron B3F : https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf
- Omron B32 : https://omronfs.omron.com/en_US/ecb/products/pdf/en-b32.pdf
- DigiKey : https://www.digikey.fr/fr/products/detail/aratas-formerly-omron-components/D2F-01F/83266,
  https://www.digikey.fr/fr/products/detail/aratas-formerly-omron-components/B3F-4055/31799,
  https://www.digikey.fr/fr/products/detail/omron-electronics-inc-emc-div/B32-1610/735482,
  https://www.digikey.fr/fr/products/detail/bourns-inc/PEC11R-4215F-S0024/4499665
- TME : https://www.tme.eu/fr/details/d2f-01f/
