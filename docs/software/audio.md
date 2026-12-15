# Audio

Chaîne prévue : LMS → appli (lecteur intégré) → ALSA → I2S0 du Luckfox → ampli → haut-parleur.
Le matériel (ampli, haut-parleur, alimentation) est décrit dans
[../hardware/README.md](../hardware/README.md). Aucune carte d'ampli n'a encore été essayée sur
un Luckfox. Rôles et structure de l'appli : [architecture.md](architecture.md).

## Lecteur intégré

L'appli est elle-même le lecteur LMS (D-17) : elle remplace squeezelite. Elle parle SlimProto
au serveur, lit le flux HTTP qu'il lui désigne, décode, tamponne et écrit dans ALSA. Le
périphérique ALSA se règle dans la config (D-15) : un nom comme `default` sur un bureau, la
carte de l'ampli sur le Luckfox. La sortie est derrière un trait, pour que les tests écrivent
dans un fichier ou en mémoire.

Parité attendue avec squeezelite, par ordre de priorité :

| Priorité | Fonction | Tâche |
|---|---|---|
| 1 | SlimProto : annonce, commandes de lecture, état, volume, nom du lecteur | SQ-20 |
| 1 | flux HTTP, tampon, décodage FLAC, MP3 et PCM (WAV, AIFF) | SQ-20 |
| 1 | sortie ALSA, reprise après sous-alimentation du tampon | SQ-20 |
| 2 | gapless, transitions et fondus demandés par le serveur | SQ-21 |
| 2 | synchro de groupe avec d'autres lecteurs | SQ-21 |
| 2 | replay gain, métadonnées ICY des radios | SQ-21 |
| 2 | autres codecs (AAC, Vorbis, Opus, ALAC…) | SQ-21 |
| 3 | rééchantillonnage vers les fréquences acceptées par la sortie | SQ-21 |

- squeezelite n'est plus dans l'image. Il reste seulement le lecteur de référence des tests :
  synchro, sortie comparée sur les mêmes fichiers, comportement face au serveur.
- Références du protocole : le code de LMS (`Slim/Networking/Slimproto.pm`) et celui de
  squeezelite (`slimproto.c`). Les formats exacts se relèvent dans ces sources, pas de mémoire.
- Bibliothèques de décodage et d'ALSA : à évaluer dans SQ-1 (licence, codecs couverts,
  support armv7).
- Tampons et priorité : le RV1106 n'a qu'un cœur, partagé avec l'UI. Le fil audio ne bloque
  jamais sur le réseau ni sur l'UI. Les tailles de tampon et sa priorité sont à régler sur
  carte pour qu'un défilement de l'UI ne fasse pas craquer le son.

## Ampli et pilote

| Carte | Puce | Pilote Linux | Remarques |
|---|---|---|---|
| HiFiBerry Amp4 (proposée) | TI TAS5756M : DAC, ampli classe D, DSP | celui du HiFiBerry DAC+ (codec pcm512x) | compatible TAS5756M dans le noyau du SDK à vérifier |
| Innomaker HiFi AMP Pro (alternative) | Infineon MA12070P | ma120x0p, noyau Raspberry Pi seulement | à porter ; 48 kHz au plus |

Le choix de l'ampli est la tâche humaine SQ-13. Les deux se commandent par I2C et reçoivent
l'audio en I2S : seulement I2S, I2C, 3,3 V et masse vers le Luckfox. Leur alimentation vient
de la sortie batterie du module UPS, jamais du Luckfox. Pilote, DT et ALSA : SQ-5.

À vérifier sur la carte : adresse I2C du codec, maître d'horloge I2S (le Luckfox fournit-il
BCLK et LRCK, l'ampli tire-t-il son horloge interne de BCLK), fréquences acceptées.

## I2S0 du RV1106

Le bus I2S0 sort sur les broches 64 à 71 de la Pico Ultra W ; un utilisateur y a déjà branché un
MAX98357. Il faut vérifier que ces broches restent libres une fois l'écran RGB câblé (conflit de
multiplexage possible). Repli : un DAC USB. Le nœud I2S, le nœud du codec et la carte son
simple-audio-card sont décrits dans [systeme.md](systeme.md).

## Rééchantillonnage (AMP Pro seulement)

L'AMP Pro plafonne à 48 kHz : la musique en 44,1 kHz doit être rééchantillonnée. Proposé :
dans le lecteur, juste avant la sortie, quand la config déclare des fréquences limitées
(SQ-21). Le coût CPU sur un cœur A7 est à mesurer. L'Amp4 n'a pas cette contrainte
(fréquences exactes à vérifier).

## Égalisation

Correction du haut-parleur Dayton RS100-4 et du radiateur passif, filtre passe-haut sous
l'accord (environ 70 Hz d'après un calcul simple, à confirmer en simulation, SQ-11), limiteur
pour protéger le haut-parleur. Deux places possibles, tranchées dans SQ-1, réalisées dans SQ-18 :

| Option | Pour | Contre |
|---|---|---|
| Dans le lecteur (proposé) | filtres en cascade et limiteur dans le fil audio, même config sur toute machine, aucun processus ni loopback en plus | filtres et limiteur à écrire et à tester |
| CamillaDSP derrière le lecteur | outil éprouvé, config externe | loopback ALSA (`snd-aloop`) et un processus de plus sur un cœur unique |

Ensuite, peut-être : charger les mêmes filtres dans le DSP du TAS5756M par I2C, ce qui libère
le CPU. Outil et format des coefficients à étudier.

## Volume

- La molette envoie le volume à LMS (côté contrôleur). Le serveur renvoie le gain au lecteur
  intégré, qui l'applique en numérique.
- Le volume matériel du TAS5756M (mixeur ALSA) est une piste pour garder la résolution aux
  faibles niveaux : à étudier, et à déclarer dans la config s'il est retenu.
- La sonnerie locale, sans serveur, règle son volume elle-même ([reveil.md](reveil.md)).

## Options

Hors du prototype, à évaluer une fois la base stable : shairport-sync (AirPlay), librespot
(Spotify Connect), BlueZ (Bluetooth 5.2 de la carte). Chacun doit partager la sortie avec
l'appli sans la bloquer, ni bloquer la sonnerie du réveil.

## Validation sur carte

1. `dmesg` : le codec est sondé sans erreur ; `aplay -l` liste la carte.
2. `i2cdetect` sur le bus de l'ampli : le codec répond à l'adresse attendue.
3. `speaker-test` ou un fichier de test à 44,1 et 48 kHz : son propre, sans craquement.
4. L'appli contre le LMS du réseau : le lecteur apparaît dans LMS ; lecture, pause, volume,
   enchaînement des morceaux.
5. Défilement de l'UI pendant la lecture : aucun craquement.
6. Batterie à 9 V (fin de décharge) : l'ampli tient-il ? L'Amp4 est donnée pour 12 V minimum.
