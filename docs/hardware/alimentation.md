# Alimentation et batterie

## Principe

Trois cellules 18650 en série fournissent les deux rails : 9 à 12,6 V pour l'ampli, 5 V
régulés pour le Luckfox et l'écran. Le module passe sur batterie sans coupure, ce qui garde le
réveil en cas de coupure de courant, et donne la charge restante par I2C.

```
secteur ─▶ bloc 12,6 V 2 A ─▶ jack DC ─▶ UPS Module 3S ─┬─▶ sortie batterie 9 à 12,6 V ─▶ ampli (bornier)
                                          3 × 18650     ├─▶ 5 V 5 A (connecteur 2×4) ─▶ Luckfox, écran
                                          INA219        └─▶ I2C (même connecteur) ─▶ Luckfox
```

## UPS Module 3S

Carte Waveshare, vendue aussi sous la marque LAFVIN (même carte en apparence, photos
identiques ; non vérifié sur pièce).

| Élément | Valeur | Source |
|---|---|---|
| Carte | 60 × 93 mm | CAO Waveshare |
| Hauteur | 23,1 mm avec le support des cellules, environ 4 mm dessous | CAO Waveshare ; dessous **à mesurer** |
| Fixation | 4 trous Ø3, entraxe 46 × 86 mm | CAO Waveshare |
| Cellules | 3 × 18650 en série, non fournies, environ 32 Wh | wiki Waveshare |
| Sortie batterie | connecteur XH2,54, 9 à 12,6 V, 2 A d'après le wiki | wiki Waveshare |
| Sortie 5 V | 5 V 5 A, sur USB-C et sur connecteur à broches | wiki Waveshare |
| Jauge | INA219 sur I2C (tension, courant) | wiki Waveshare |
| Entrée | jack DC 5,5 × 2,1, interrupteur à poussoir | wiki Waveshare |
| Prix | 21,99 $ (Waveshare) ; 28 € (LAFVIN, Amazon) | relevés en décembre 2026 |

Points de mise en œuvre :

- **Cellules sans circuit de protection, 67 mm de long au plus** : une cellule protégée est
  trop longue pour le support.
- Au premier branchement des cellules, appuyer sur BOOT (wiki Waveshare).
- Le jack DC et l'interrupteur sont livrés au bout de câbles d'environ 15 cm : ils se fixent
  sur la plaque arrière du tiroir. Diamètre de perçage de l'un et l'autre **à mesurer**
  (plan.py prend Ø10,9 et Ø16 en attendant).
- Le 5 V et l'I2C de la jauge passent du connecteur 2×4 aux broches du Luckfox. Un câble USB-C
  n'aurait pas la place de se courber devant la carte.
- L'ampli prend la sortie batterie sur son bornier à vis, pas sur son jack.

## Bloc secteur

12,6 V, 2 A, fiche 5,5 × 2,1. Modèle non choisi, prix estimé à 10 €.

## L'ampli sur toute la décharge

La sortie batterie va de 12,6 V (pleine charge) à 9 V environ (fin de décharge, 3 V par
cellule). HiFiBerry donne l'Amp4 pour 12 à 24 V et conseille 12 à 20 V sous 4 Ω.

**À vérifier** sur pièce : comportement de l'Amp4 sous 12 V (coupure, protection,
distorsion). Si elle décroche, deux issues : l'Innomaker AMP Pro, donnée à partir de 9 V, ou la
Louder Raspberry HAT. Voir [audio.md](audio.md).

## Consommation

Non mesurée. Estimations de la page concept : moins de 1 W au repos pour la Pico Ultra W,
environ 1 W pour la Lyra. L'écran, l'ampli au repos et le rendement du module restent à
mesurer avant d'annoncer une autonomie.

## PoE

Le module PoE Luckfox ne fournit que 5 V et 12,5 W : trop peu pour un ampli 12 V. Avec la
batterie, l'appareil passe par un bloc secteur.

Une version sans batterie peut garder le PoE :

- un séparateur PoE 12 V pour l'ampli, et le 5 V par un régulateur ;
- ou tout en 5 V, avec un MAX98357A (3 W, sans DSP) ou la carte Infineon à élévateur (7 W en
  continu, stock incertain), en bridant son limiteur pour que les crêtes ne fassent pas chuter
  le 5 V partagé avec la carte et l'écran.

Choix PoE ou batterie : ouvert.

## Sources

- Wiki Waveshare UPS Module 3S : https://www.waveshare.com/wiki/UPS_Module_3S
- Page produit : https://www.waveshare.com/ups-module-3s.htm
- Cotes : https://www.waveshare.com/img/devkit/accBoard/UPS-Module-3S/UPS-Module-3S-details-size.jpg
- Module PoE Luckfox : https://wiki.luckfox.com/Luckfox-PoE-Module
