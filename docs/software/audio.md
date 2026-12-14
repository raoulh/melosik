# Audio

Chaîne prévue : LMS → squeezelite → (CamillaDSP) → ALSA → I2S0 du Luckfox → ampli → haut-parleur.
Le matériel (ampli, haut-parleur, alimentation) est décrit dans
[../hardware/README.md](../hardware/README.md). Aucune carte d'ampli n'a encore été essayée sur
un Luckfox.

## squeezelite

- Upstream (ralph-irving), compilé par Buildroot. Il tourne tel quel sous Linux : tous les
  codecs, lecture synchronisée, gapless. Aucun portage.
- Options utiles : `-o <périphérique ALSA>` (`-l` pour les lister), `-m <MAC>` et `-n` / `-N`
  pour l'identité ([lms.md](lms.md)), `-s <serveur>`, `-r <fréquences>` pour annoncer à LMS ce
  que la sortie accepte, `-a` pour les tampons ALSA, `-R` / `-u` pour le rééchantillonnage
  par libsoxr (seulement si squeezelite est compilé avec `-DRESAMPLE`).
- Tampons : le RV1106 n'a qu'un cœur, partagé avec l'UI. Les tailles de tampon et la priorité
  du processus sont à régler sur carte pour qu'un défilement de l'UI ne fasse pas craquer le son.

## Ampli et pilote

| Carte | Puce | Pilote Linux | Remarques |
|---|---|---|---|
| HiFiBerry Amp4 (proposée) | TI TAS5756M : DAC, ampli classe D, DSP | celui du HiFiBerry DAC+ (codec pcm512x) | compatible TAS5756M dans le noyau du SDK à vérifier |
| Innomaker HiFi AMP Pro (alternative) | Infineon MA12070P | ma120x0p, noyau Raspberry Pi seulement | à porter ; 48 kHz au plus |

Le choix de l'ampli est la tâche humaine SQ-13. Les deux se commandent par I2C et reçoivent
l'audio en I2S : seulement I2S, I2C, 3,3 V et masse vers le Luckfox. Leur alimentation vient
de la sortie batterie du module UPS, jamais du Luckfox.

À vérifier sur la carte : adresse I2C du codec, maître d'horloge I2S (le Luckfox fournit-il
BCLK et LRCK, l'ampli tire-t-il son horloge interne de BCLK), fréquences acceptées.

## I2S0 du RV1106

Le bus I2S0 sort sur les broches 64 à 71 de la Pico Ultra W ; un utilisateur y a déjà branché un
MAX98357. Il faut vérifier que ces broches restent libres une fois l'écran RGB câblé (conflit de
multiplexage possible). Repli : un DAC USB. Le nœud I2S, le nœud du codec et la carte son
simple-audio-card sont décrits dans [systeme.md](systeme.md).

## Rééchantillonnage (AMP Pro seulement)

L'AMP Pro plafonne à 48 kHz : la musique en 44,1 kHz doit être rééchantillonnée. Deux voies :
squeezelite avec `-r 48000` et `-R` (libsoxr, sur la carte), ou CamillaDSP qui rééchantillonne
dans sa chaîne. Le coût CPU sur un cœur A7 est à mesurer avant de choisir. L'Amp4 n'a pas cette
contrainte (fréquences exactes à vérifier).

## Égalisation

- D'abord en logiciel avec CamillaDSP : correction du haut-parleur Dayton RS100-4 et du
  radiateur passif, filtre passe-haut sous l'accord (environ 70 Hz d'après un calcul simple,
  à confirmer en simulation), limiteur pour protéger le haut-parleur.
- Montage proposé : squeezelite écrit dans un périphérique ALSA loopback (`snd-aloop`),
  CamillaDSP le lit et sort vers la carte de l'ampli. Le coût CPU et la latence sont à mesurer.
- Ensuite, peut-être : charger les mêmes filtres dans le DSP du TAS5756M par I2C, ce qui libère
  le CPU. Outil et format des coefficients à étudier.

## Volume

- La molette envoie le volume à LMS ; squeezelite l'applique en numérique ou sur un mixeur ALSA
  si on lui en donne un (option à vérifier). Le volume matériel du TAS5756M est une piste pour
  garder la résolution aux faibles niveaux.
- La sonnerie locale, sans serveur, règle son volume elle-même ([reveil.md](reveil.md)).

## Options

Hors du prototype, à évaluer une fois la base stable : shairport-sync (AirPlay), librespot
(Spotify Connect), BlueZ (Bluetooth 5.2 de la carte). Chacun doit partager la sortie avec
squeezelite sans le bloquer.

## Validation sur carte

1. `dmesg` : le codec est sondé sans erreur ; `aplay -l` liste la carte.
2. `i2cdetect` sur le bus de l'ampli : le codec répond à l'adresse attendue.
3. `speaker-test` ou un fichier de test à 44,1 et 48 kHz : son propre, sans craquement.
4. squeezelite contre le LMS du réseau : lecture, pause, volume, enchaînement gapless.
5. Défilement de l'UI pendant la lecture : aucun craquement.
6. Batterie à 9 V (fin de décharge) : l'ampli tient-il ? L'Amp4 est donnée pour 12 V minimum.
