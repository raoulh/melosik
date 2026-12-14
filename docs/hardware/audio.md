# Audio

## Principe

Une seule carte reçoit l'I2S du Luckfox et attaque le haut-parleur : DAC, ampli classe D et,
selon la carte, DSP dans la même puce. Environ sept fils suffisent : I2S, I2C, 3,3 V et masse.

La tension fixe la puissance. À 5 V, aucun ampli sans élévateur ne dépasse environ 3 W sous
4 Ω (P = V²/2R). D'où l'alimentation de l'ampli sur la batterie 3S, 9 à 12,6 V
(voir [alimentation.md](alimentation.md)).

## Cartes ampli comparées

| | HiFiBerry Amp4 | Louder Raspberry HAT | Innomaker HiFi AMP Pro | Infineon KIT_40W_AMP_HAT_ZW | MAX98357A |
|---|---|---|---|---|---|
| Où | Audiophonics | Tindie, Elecrow (Sonocotta) | Innomaker | DigiKey | Adafruit et revendeurs |
| Puce | TI TAS5756M : DAC, ampli, DSP | TI TAS5805M : DAC, ampli, DSP | Infineon MA12070P : DAC, ampli, limiteur | MA12070P + élévateur TPS61178 | DAC et ampli mono |
| Puissance | 14 W/canal sous 4 Ω à 12 V | 25 W annoncés | ~18 W/canal sous 4 Ω à 12 V (calcul) | 7 W/canal continu, 20 W crête sous 4 Ω | 3,2 W sous 4 Ω à 5 V |
| Alimentation | 12 à 24 V, 12 à 20 V conseillés en 4 Ω | jusqu'à 28 V | jack 9 à 24 V, 19-20 V conseillés | 5 V, 2,5 A au minimum | 5 V |
| Pilote Linux | pcm512x (celui du HiFiBerry DAC+) | tas5805m, dans le noyau depuis 2022 | ma120x0p, noyau Raspberry Pi seulement : à porter | ma120x0p | max98357a, dans le noyau |
| Fréquence max | à vérifier | à vérifier | 48 kHz | 48 kHz, 24 bits | à vérifier |
| Prix | 84,90 € (Audiophonics, 13/12/2026) | environ 20 $ | 39 à 42 $ (site Innomaker, hors port) | environ 33 $, sans stock | 5 à 10 € |
| Statut | proposé | alternative moins chère | alternative dès 9 V | piste pour une version PoE | repli si le PoE prime |

Aucune de ces cartes n'a été essayée sur un Luckfox. Le choix entre Amp4 et AMP Pro revient à
l'humain.

### HiFiBerry Amp4

- 65 × 56 mm ; 13,85 mm au-dessus du circuit, connecteur de 7 mm dessous ; entretoises de
  12 mm fournies (modèle 3D HiFiBerry).
- Alimentation par le bornier à vis, pas par le jack : une fiche dépasserait d'environ 30 mm
  dans le tiroir.
- Pilote du HiFiBerry DAC+ (pcm512x), éprouvé. Égalisation possible dans le DSP de la puce.
- Prix : 84,90 € chez Audiophonics (réf 19117), 64,90 $ chez HiFiBerry.
- **À vérifier** : la batterie descend à 9 V et HiFiBerry donne 12 V minimum. Si la carte ne
  tient pas sur toute la décharge, prendre l'AMP Pro ou la Louder HAT.

### Innomaker HiFi AMP Pro

- Se câble comme l'Amp4 pour environ 40 $. Entrée jack 9 à 24 V (19 à 20 V conseillés) : couvre
  la batterie 3S jusqu'à 3 V par cellule.
- Elle alimente le Raspberry Pi en retour par son connecteur : sur le Luckfox, ne relier que
  I2S, I2C, 3,3 V et masse.
- Pilote `ma120x0p` (overlay `merus-amp`) seulement dans le noyau Raspberry Pi : à porter.
- Plafonne à 48 kHz : squeezelite doit rééchantillonner le 44,1 kHz.
- Innomaker la dit sensible aux surtensions et aux branchements à chaud. Câblée en permanence
  derrière le module batterie, elle n'est jamais branchée à chaud.
- Sa page annonce 40 W crête sur le 5 V du Pi : la phrase vient de la carte Infineon d'origine
  et ne vaut pas pour elle.
- Encombrement **à mesurer** : l'étage du milieu du tiroir laisse 31 mm, entretoises comprises.

### Louder Raspberry HAT (Sonocotta)

Même principe que l'Amp4 pour un tiers du prix, schémas publiés, mais achat hors de France.
Son TAS5805M est la puce à reprendre si une carte porteuse sur mesure voit le jour.

### Infineon KIT_40W_AMP_HAT_ZW

Carte d'origine de l'AMP Pro. Son élévateur 5 → 20 V la fait tourner sur le même 5 V que la
carte. Le module PoE Luckfox fournit tout juste 2,5 A pour la carte, l'écran et l'ampli
ensemble : il faudrait brider le limiteur pour que les crêtes ne fassent pas chuter le 5 V.

### Écartés

- DAC ES9038Q2M + ampli Wondom TPA3110 (Audiophonics) : deux cartes, liaison analogique,
  égalisation logicielle seulement.
- Wondom JAB (DSP ADAU1701, Bluetooth) : entrée analogique, 12 à 26 V, trop grosses.

## Haut-parleur : Dayton Audio RS100-4

| Paramètre | Valeur |
|---|---|
| Diamètre, impédance, sensibilité | Ø 10 cm, 4 Ω, 87 dB |
| Bande | 80 Hz à 20 kHz |
| Fs, Qts, Vas | 84,8 Hz ; 0,53 ; 1,45 L |
| Xmax, Vd | 4 mm ; 14,1 cm³ |
| Bride | Ø98, 6 trous Ø4,3 sur Ø90 |
| Découpe | Ø77,2 |
| Profondeur derrière la façade | 50 mm |
| Aimant | Ø70 × 23 |
| Cosses | 4,8 et 2,8 mm, déduites d'une photo : **à vérifier** |
| Prix | 47,90 €, Audiophonics réf 4946 (13/12/2026) |

Source : fiche et modèle 3D Dayton. Le ND91-4 prévu d'abord n'est plus en stock. Le RS100-4
monte jusqu'à 20 kHz, ce qui compte pour un seul large bande. Le TCP115-4, moins cher, s'arrête
à 5 kHz et ne servirait que dans un 2 voies.

## Radiateur passif : Dayton DMA105-PR

| Paramètre | Valeur |
|---|---|
| Bride | carrée 104 mm, 4 trous Ø3,8 sur Ø128,7 (vis M3) |
| Découpe | Ø98 |
| Profondeur | 51,9 mm avec l'écrou papillon |
| Sd, Vd, course | 54,1 cm² ; 48,7 cm³ ; environ 9 mm |
| Masse | réglable (fiche Dayton) ; masse à ajouter donnée par la simulation |
| Prix | 12,90 €, Audiophonics réf 13746, derniers exemplaires (13/12/2026) |

Source : fiche Dayton. Vd vaut plus de trois fois celui du RS100-4.

## Accord

Chambre du boîtier A : environ 1,12 L net (voir [boitier-a.md](boitier-a.md)). Un calcul simple
place l'accord vers 70 Hz avec le DMA105-PR ; en clos, sans radiateur, la coupure remonterait
vers 130 Hz. Ces deux valeurs sont **à confirmer en simulation** (masse ajoutée, pertes),
puis par mesure. Égalisation d'abord en logiciel (CamillaDSP), avant d'exploiter le DSP de
l'ampli.

Un tweeter reste possible : les deux canaux de l'ampli permettent un 2 voies à filtrage actif.
À évaluer après écoute du large bande seul.

## Sources

- Amp4 : https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/
- AMP Pro : https://github.com/INNO-MAKER/AMP-Pro et
  https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi
- Overlays Raspberry Pi (merus-amp) :
  https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/README
- Infineon : https://www.infineon.com/evaluation-board/KIT-40W-AMP-HAT-ZW (notice utilisateur
  et note d'application)
- Louder HAT : https://www.tindie.com/products/sonocotta/louder-raspberry-pi-hat
- RS100-4 : https://www.daytonaudio.com/images/resources/295-378-dayton-audio-rs100-4-spec-sheet-revised.pdf
- DMA105-PR : https://www.daytonaudio.com/images/resources/295-597--dayton-audio-dma105-pr-specification-sheet.pdf
