---
id: SQ-5
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-5-audio
base: main
depends: [SQ-4, SQ-13, SQ-17]
agent: implementer
complexity: high
review: [reviewer, embedded-reviewer]
skills: [luckfox-bsp, docker-builds]
mutation: false
status: todo
---

# SQ-5 — Audio : I2S0, pilote de l'ampli, ALSA

## Contexte
Le Luckfox envoie à l'ampli l'I2S et la commande I2C. L'ampli est alimenté par la sortie
batterie du module UPS, entre 9 et 12,6 V.

L'ampli est choisi dans SQ-13 parmi trois cartes :

- HiFiBerry Amp4 : puce TAS5756M, pilote pcm512x du HiFiBerry DAC+ ;
- Innomaker AMP Pro : puce MA12070P, pilote ma120x0p présent seulement dans le noyau
  Raspberry Pi, donc à porter, et 48 kHz au plus ;
- Louder Raspberry HAT : puce TAS5805M, pilote tas5805m dans le noyau principal depuis 2022,
  donc absent du noyau 5.10 du SDK, à rétroporter.

Le bus I2S0 de la Pico Ultra W sort sur les broches 64 à 71. SQ-4 a relevé s'il reste libre
quand l'écran RGB est câblé.

Le lecteur LMS est l'appli elle-même (D-17) : il n'y a pas de squeezelite dans l'image. Cette
tâche livre une carte son ALSA qui marche, et dit à l'appli, par la config de la carte, quel
périphérique et quels contrôles utiliser (D-15).

## Contrat
- Câblage : `../hardware/audio.md`. Il ne passe que l'I2S, l'I2C, le 3,3 V et la masse ;
  l'ampli est alimenté sur son bornier.
- Chaîne logicielle, ALSA et volume : `../software/audio.md`.
- Clés de la config de la carte (section audio) : `../software/architecture.md`, section
  « Configuration du matériel », telle que fixée par SQ-1 et SQ-22.
- Rails d'alimentation : `../hardware/alimentation.md`.

## Travail attendu
1. Dans le DT, activer I2S0, horloges fournies par le RV1106. Déclarer une carte son avec le
   codec de l'ampli choisi, à l'adresse I2C relevée sur la fiche du fabricant.
2. Pilote :
   - Amp4 : activer pcm512x dans le noyau du SDK ;
   - AMP Pro : porter ma120x0p du noyau Raspberry Pi vers le 5.10 du SDK, en patch versionné
     dans l'arbre externe, licence GPL conservée ;
   - Louder : rétroporter tas5805m de la même façon.
3. Configurer ALSA : nom stable de la carte, et contrôle de volume matériel exposé. Si la
   carte plafonne à 48 kHz, le noter : le rééchantillonnage se fait dans le lecteur (SQ-21).
4. Compléter la config de la carte dans `/etc/calaos-squeeze/` : nom du périphérique ALSA,
   contrôle de volume matériel s'il existe, fréquences acceptées, ligne de sourdine de l'ampli
   s'il y en a une.
5. Éviter les claquements au démarrage et à l'arrêt, en pilotant la sourdine de l'ampli si la
   carte le permet. Décrire ce que l'appli doit faire entre deux morceaux.

## Hors périmètre
- Le lecteur LMS (SQ-20, SQ-21) et l'égalisation (SQ-18).
- Entrées physiques, capteur de lumière, jauge et RTC : SQ-17, déjà mergée (même DT de carte).
- Le DSP intégré de l'ampli.
- La sonnerie du réveil local (SQ-8).
- AirPlay, Spotify Connect, Bluetooth.

## Critères de fin
- `bin/build` produit l'image avec le pilote. Le DT compile, et le patch du pilote compile
  s'il y en a un.
- Contrôles sur l'hôte : la configuration ALSA est présente dans le rootfs, et la config de la
  carte nomme la sortie audio et passe la validation de l'appli.
- Validation sur carte, par l'humain (état « en attente » au board). Le protocole, écrit dans la PR,
  vérifie :
  - `aplay -l` liste la carte, et `speaker-test` joue sur les deux canaux ;
  - un FLAC 44,1 kHz puis 48 kHz, décodé en WAV sur l'hôte et joué par `aplay` pendant
    30 minutes, passe sans craquement ;
  - le contrôle de volume matériel agit (`amixer`) ;
  - aucun claquement au démarrage ni à l'arrêt ;
  - l'I2S fonctionne écran RGB allumé ;
  - sous alimentation de laboratoire à 9,0 V puis 12,6 V, au volume maximal pendant
    5 minutes, l'ampli ne se coupe pas. C'est la question « L'Amp4 sous 12 V » de la page
    concept.
- La PR contient aussi un second protocole, à exécuter quand SQ-20 sera mergée : l'appli
  apparaît comme lecteur dans LMS, lit un album, et le volume réglé dans LMS agit.

## Tests attendus
- Contrôle du DTB compilé : décompilé avec dtc, il contient les nœuds attendus (I2S0, codec,
  carte son).
- Présence de la configuration ALSA dans l'arbre du rootfs, et validation de la config de la
  carte.
- Commande : `bin/test .wt/SQ-5-calaos-squeeze`.

## Références
- `../hardware/audio.md`, `../hardware/alimentation.md`, `../software/audio.md`,
  `../software/architecture.md`
- Audio de la Pico Ultra : https://wiki.luckfox.com/Luckfox-Pico-Ultra/Audio/
- HiFiBerry Amp4 : https://www.hifiberry.com/docs/data-sheets/datasheet-amp4/
- Innomaker AMP Pro : https://github.com/INNO-MAKER/AMP-Hat-For-Raspberry-Pi
- Overlays Raspberry Pi (merus-amp) :
  https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/README
- Louder Raspberry HAT : https://www.tindie.com/products/sonocotta/louder-raspberry-pi-hat
