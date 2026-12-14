# Architecture logicielle (proposée)

Rien n'est décidé ici : ce document prépare la tâche SQ-1, qui tranche les processus, l'IPC
et le langage et écrit le contrat logiciel. Après SQ-1, il devient la référence.

## Contraintes

- RV1106G3 : un seul cœur Cortex-A7 à 1,2 GHz pour l'UI, le décodage audio, l'égalisation et
  le réseau. 256 Mo de DDR3 intégrée. Pas de GPU : l'UI est rendue par le CPU.
- RK3506B (cible) : trois cœurs A7, 512 Mo. Le même logiciel doit y tourner sans fork.
- L'audio passe avant l'UI : une coupure du son est plus grave qu'une image perdue.
- Démarrage rapide : l'horloge doit s'afficher en quelques secondes (2 à 5 s estimés sur le
  RV1106, non mesuré).
- Rootfs en lecture seule ; l'état modifiable (réglages, réveils locaux, cache des pochettes,
  identité du lecteur, Wi-Fi) vit sur une partition de données séparée.
- Le réveil doit sonner même si l'UI plante, si le serveur ou le réseau ne répond pas, ou
  pendant une coupure de courant (batterie 3S).

## Processus

| Processus | Rôle | Origine |
|---|---|---|
| squeezelite | lecteur LMS : SlimProto, décodage, synchro, gapless | upstream, inchangé |
| CamillaDSP | égalisation du haut-parleur, limiteur, filtre | upstream, configuration à écrire |
| squeeze-app | UI Slint, client LMS, gestion des commandes physiques | à écrire |
| réveil local | planification sur la RTC, sonnerie de secours | à écrire, place à trancher |
| rauc | installation des mises à jour | upstream |

### Option A : une seule appli

squeeze-app contient l'UI, le client LMS et le réveil local. Moins de RAM, pas d'IPC, un seul
binaire à déboguer. Risque : un plantage de l'UI empêche le réveil, sauf si un superviseur
(init) la relance assez vite et qu'elle rattrape un réveil manqué au démarrage.

### Option B : un démon de réveil séparé

Un petit démon possède la RTC, la liste des réveils locaux et la sonnerie de secours.
squeeze-app lui envoie les réveils (copie de ceux de LMS) et reçoit les événements (sonnerie,
snooze, arrêt). Plus robuste, au prix d'un contrat d'IPC à maintenir.

Proposé : option B si son coût reste faible, car le réveil est la fonction qui ne doit jamais
manquer. À trancher dans SQ-1.

## Flux

- squeeze-app parle à LMS en JSON-RPC (commandes) et Cometd (état en temps réel). Elle ne
  parle pas à squeezelite : tout passe par le serveur, comme sur la Squeezebox Radio.
- squeezelite reçoit le flux du serveur et écrit dans ALSA. Avec CamillaDSP, il écrit dans un
  périphérique loopback que CamillaDSP lit avant d'attaquer la carte de l'ampli.
- La molette envoie le volume à LMS (`mixer volume`), pour que le serveur et les autres
  télécommandes restent à jour. Sans serveur, la sonnerie locale règle le mixeur ALSA
  directement.
- Écran tactile, encodeur et boutons arrivent comme événements d'entrée du noyau (pilotes
  gpio-keys, rotary-encoder, GT911, à vérifier dans la config du SDK).
- Capteur de lumière, rétroéclairage et jauge de batterie (INA219 du module UPS) se lisent
  par sysfs ou I2C.

## IPC candidates (si option B)

| Moyen | Pour | Contre |
|---|---|---|
| Socket Unix, messages JSON en lignes | simple, aucune dépendance, testable avec socat | format à documenter soi-même |
| D-Bus | introspection, déjà présent si RAUC l'utilise | lourd à écrire en C++ comme en Rust, démon en plus |
| Fichiers sur /data + inotify | trivial pour la liste des réveils | pas d'événements dans l'autre sens |

Proposé : socket Unix avec messages JSON, un contrat versionné dans docs/software/.

## Langage de squeeze-app : à trancher dans SQ-1

| Critère | Rust | C++ |
|---|---|---|
| Slint | API native (le cœur de Slint est en Rust) | API C++ officielle, compilée depuis le cœur Rust via CMake : la chaîne Rust est nécessaire quand même, sauf binaires précompilés armhf (à vérifier) |
| Chaîne de compilation | Buildroot sait compiler du Rust pour armv7 glibc ; la chaîne uClibc du SDK RV1106 serait une cible Rust de tier 3 (à vérifier) | chaîne du SDK ou de Buildroot, sans contrainte |
| HTTP, JSON, Cometd | crates matures (serde, HTTP) ; client Cometd à écrire | libcurl et une lib JSON ; client Cometd à écrire |
| Taille et mémoire | binaire de quelques Mo, à mesurer | comparable, à mesurer |
| Compétences | pas de skill Rust dans la config des agents | habitude de l'équipe (calaos_base) ; skills cpp existantes |

Quel que soit le choix, le client LMS se teste sur l'hôte contre un LMS en conteneur, sans
la carte ([lms.md](lms.md)).

## À trancher dans SQ-1

1. Option A ou B pour le réveil local.
2. IPC et format des messages si B.
3. Langage de squeeze-app, et chaîne de compilation (celle du SDK ou celle de Buildroot).
4. Arborescence de `src/app/` et commandes `bin/build` et `bin/test` correspondantes.
