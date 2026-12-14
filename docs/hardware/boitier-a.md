# Boîtier A · Chevet

210 × 120 × 125 mm (L × H × P), mono, écran 4″ carré. La disposition de la Radio d'origine :
haut-parleur à gauche, écran à droite, façade inclinée de 9° pour être lue depuis l'oreiller.
C'est le plus simple à imprimer et à accorder, donc le premier à prototyper.

Plans à l'échelle : planches « Boîtier A » de la [page concept](../concept/index.html), tracées
par [hw/boitier-a/plan.py](../../hw/boitier-a/plan.py). Les cotes de chaque pièce sont dans
[cpu-ecran.md](cpu-ecran.md), [audio.md](audio.md), [alimentation.md](alimentation.md) et
[commandes.md](commandes.md).

## Repère

En mm : X de gauche à droite vu de face, Y de l'avant vers l'arrière, Z vers le haut. Origine
à l'arête basse de la façade, côté gauche. Parois de 3 mm.

## Implantation

Une cloison (X 109 à 112) sépare deux compartiments.

**À gauche, la chambre close.** Le haut-parleur se visse en façade (centre X 56, Z 62), le
radiateur passif sur le fond (centre X 56, Z 60). Seuls les deux fils du haut-parleur la
traversent. Volume : 1,32 L brut, 1,12 L net après le haut-parleur (enveloppe de son STEP,
0,20 L, borne haute). La profondeur est passée de 100 à 125 mm pour loger le radiateur derrière
le haut-parleur ; sans lui, elle reviendrait à 100 mm, en clos d'environ 0,8 L.

**À droite, l'écran et le tiroir.** L'écran est calé contre la façade (centre X 159,5, Z 62).
Derrière lui, un tiroir imprimé à trois étages sort par l'arrière avec sa plaque :

| Étage | Z (mm) | Pièce | Emprise X × Y (mm) |
|---|---|---|---|
| Plancher | carte à 7, haut des cellules à 30,1 | module UPS 3S | 125-185 × 27-120 |
| Plateau 1 | 36 à 39 | Amp4 sur entretoises de 12, circuit à 51, haut à 66,25 | 124-180 × 54-119 |
| Plateau 2 | 70 à 73 | Luckfox sur entretoises de 3,5, circuit à 76,5, haut à 92,25 | 145-195 × 70-120 |
| Dessus | 117 à 120 | commandes, dessus aminci à 2 mm autour de l'encodeur | voir [commandes.md](commandes.md) |

Le plateau 1 commence à Y 34 et le plateau 2 à Y 66 : l'espace devant eux laisse passer la
nappe de l'écran. Le RJ45 du Luckfox arrive au ras de la plaque arrière.

## Jeux relevés par plan.py

| Entre | Jeu (mm) |
|---|---|
| module UPS / plateau de l'ampli | 5,90 |
| ampli / plateau du Luckfox | 3,75 |
| dessous du Luckfox / son plateau | 1,04 |
| Luckfox / encodeur | 15,55 |
| dos de l'écran / module UPS | 9,20 |
| dos de l'écran / plateau de l'ampli (passage de la nappe) | 14,79 |
| aimant du HP / écrou du radiateur en fin de course | 5,39 |
| bride du HP / dessus | 9,60 |
| bride du HP / dessous | 13,60 |
| profondeur intérieure au centre du HP | 109,14 |

Le script refuse tout jeu sous 1 mm. Le plus serré, sous le Luckfox, dépend de la hauteur de
ses composants de dessous (2,46 mm d'après le STEP).

## Câblage et montage

- 5 V et jauge I2C : du connecteur 2×4 du module UPS aux broches du Luckfox.
- Ampli : sortie batterie du module sur son bornier d'alimentation.
- Luckfox vers ampli : I2S, I2C, 3,3 V et masse. Les fils montent le long de la cloison, là où
  le plateau du Luckfox s'arrête.
- Nappe de l'écran : remonte entre l'écran et les plateaux, puis passe au-dessus du plateau du
  Luckfox. Prévoir une nappe 40 broches de 150 mm.
- Toutes les commandes sont au-dessus du compartiment électronique : la chambre n'est percée
  que pour les fils du haut-parleur.
- Jack 12,6 V et interrupteur du module UPS : sur la plaque du tiroir (câbles de 15 cm).
- Antenne Wi-Fi externe (IPEX) : collée contre la paroi droite.
- Fond de chambre collé, ou vissé sur un joint mousse EVA. Le haut-parleur se monte en dernier,
  par l'avant ; sa découpe de 77 mm laisse passer la ouate.
- Coque avant d'une pièce avec la cloison. Inserts M3. Chaque pièce tient sur un plateau
  d'impression de 256 mm.
- Matière : PETG ou ASA.

## À mesurer à réception

- L'épaisseur de l'écran (prise à 6 mm) et la longueur de sa nappe.
- La hauteur sous le module UPS, et le diamètre du jack et de l'interrupteur fournis.
- La profondeur réelle du radiateur passif, tige comprise. Si elle dépasse, une bague de 5 mm
  derrière le fond recule le radiateur.
- L'encombrement de l'AMP Pro si elle remplace l'Amp4 : l'étage du milieu laisse 31 mm,
  entretoises comprises.
- La profondeur d'alésage du bouton de volume.

Après mesure : corriger les constantes de plan.py, relancer le script, vérifier les jeux.

## Boîtiers B et C

Mêmes cartes, autre forme ; aucun plan d'implantation à ce jour.

- **B · Barre**, 250 × 125 × 90 mm, stéréo. Écran 7,9″ 400×1280 DSI en paysage : demande la
  Lyra ou un RK3566. Deux large bande de 45 mm derrière un tissu, radiateur passif central,
  batterie dans le socle. L'UI doit être pensée pour un ratio 3,2:1.
- **C · Cube**, 125 × 130 × 125 mm, mono 360°. Écran 4″ incliné de 11°, haut-parleur 2,5″
  tourné vers le bas sur un cône diffuseur, grille sur quatre faces, environ 0,5 L. Bague
  rotative pour le volume, la pièce la plus délicate à imprimer.
