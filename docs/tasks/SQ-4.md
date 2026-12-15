---
id: SQ-4
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-4-buildroot
base: main
depends: [SQ-2]
agent: implementer
complexity: high
review: [reviewer]
skills: [luckfox-bsp, rust-app, docker-builds]
mutation: false
status: todo
---

# SQ-4 — Image Buildroot de la Pico Ultra W

## Contexte
Le produit tourne sur notre propre image Buildroot, pas sur l'image de démonstration Luckfox.
Cette image apporte :

- un rootfs en lecture seule ;
- un démarrage rapide ;
- une partition de données séparée ;
- une disposition de l'eMMC prête pour RAUC A/B (SQ-9) ;
- l'appli Rust, compilée par Buildroot, avec la config de la carte.

Elle part du noyau 5.10 et de l'U-Boot du SDK Luckfox. La carte est la Pico Ultra W :

- eMMC de 8 Go ;
- Ethernet 100 Mb ;
- Wi-Fi 2,4 GHz et Bluetooth ;
- écran RGB LF40-720720-ARK avec tactile GT911.

L'appli est portable (D-15) : tout ce qui est propre à Rockchip et à cette carte vit ici, dans
`src/system/`, jamais dans le code de l'appli. Il n'y a plus de squeezelite dans l'image
(D-17).

## Contrat
- Disposition de l'eMMC, rootfs et `/data` : `../software/systeme.md`.
- Écran, nappe et broches : `../hardware/cpu-ecran.md`.
- Arborescence de `src/` et emplacements de la config : ceux fixés par SQ-1
  (`../../src/README.md`, `../software/architecture.md`, section « Configuration du
  matériel »).
- Chaîne Rust et conteneurs : SQ-2 (`../../bin/README.md`, `../rules/build.md`).

## Travail attendu
1. Ajouter le SDK Luckfox RV1106, épinglé à un commit, dans une image de conteneur
   versionnée. Mêmes règles de conteneur que SQ-2.
2. Choisir la chaîne de l'image. La chaîne du SDK serait en uClibc, une cible Rust de niveau 3
   (à vérifier). Proposé : une chaîne glibc ou musl construite par Buildroot, avec le noyau
   et l'U-Boot du SDK. Justifier le choix dans `../software/systeme.md`.
3. Écrire un arbre externe Buildroot (BR2_EXTERNAL) dans `src/system/`. Il contient :
   - le defconfig de la carte ;
   - le noyau et l'U-Boot du SDK, épinglés ;
   - le paquet de l'appli Rust, construit depuis le workspace de `src/app/` ;
   - la config de la carte installée dans `/etc/calaos-squeeze/`. Elle commence avec
     l'écran et la sortie audio nulle ; SQ-5 et SQ-17 la complètent ;
   - l'overlay du rootfs ;
   - les scripts post-build et post-image.
4. Compléter le device tree de la carte :
   - écran RGB LF40, avec les timings du wiki Luckfox, et son rétroéclairage ;
   - tactile GT911 en I2C ;
   - Ethernet ;
   - Wi-Fi et Bluetooth, avec leur firmware.
5. Découper l'eMMC : U-Boot, deux emplacements système (A et B) dimensionnés pour RAUC, et
   `/data` en ext4. Seul l'emplacement A est rempli dans cette tâche.
6. Monter le rootfs en lecture seule : squashfs, ou ext4 monté en ro, choix à justifier.
   `/data` est monté en lecture-écriture. Seul ce qui doit changer à l'usage est modifiable
   dans `/etc` (réseau, fuseau horaire), et cette partie est stockée dans `/data`.
7. Configurer le réseau :
   - Ethernet en DHCP ;
   - Wi-Fi configurable, avec wpa_supplicant ou iwd (choix à justifier) ;
   - NTP et nom d'hôte ;
   - SSH pour le développement, désactivable.
8. Lancer l'appli au démarrage, relancée par le superviseur si elle meurt.
9. Mesurer le temps de démarrage jusqu'à l'écran allumé, et relever la taille de l'image.
10. Relever dans le DT si les broches I2S0 (64 à 71) restent libres avec l'écran RGB. Il
    s'agit seulement de le relever : le câblage de l'audio est SQ-5.

## Hors périmètre
- Audio (SQ-5), RAUC (SQ-9), écrans de l'appli (SQ-7).
- Commandes physiques, capteur de lumière, jauge et RTC (SQ-17). Si le DT doit leur réserver
  des broches, le signaler.

## Critères de fin
- `bin/build .wt/SQ-4-calaos-squeeze` produit une image au format attendu par l'outil de flash
  Luckfox. Le DT compile sans nouvel avertissement.
- Contrôles sur l'hôte :
  - la table de partitions est celle attendue ;
  - le rootfs est monté en ro dans fstab ;
  - aucun service n'écrit hors de `/data`, ce que vérifie un script sur l'arbre du rootfs ;
  - le binaire de l'appli et `/etc/calaos-squeeze/` sont présents, et la config est acceptée
    par la validation de l'appli.
- Validation sur carte, par l'humain (état ⏸ au board). Le protocole, écrit dans la PR,
  vérifie :
  - flash et console série ;
  - adresse IP obtenue en Ethernet, association Wi-Fi ;
  - l'appli démarre en plein écran, et le tactile est vu par `evtest` ;
  - écriture dans `/usr` refusée, contenu de `/data` conservé après un redémarrage ;
  - temps de démarrage.

## Tests attendus
- Un script hôte de contrôle de l'image : partitions, fstab, droits, présence de l'appli et de
  sa config.
- Commande : `bin/test .wt/SQ-4-calaos-squeeze`.

## Références
- `../software/systeme.md`, `../software/architecture.md`, `../hardware/cpu-ecran.md`
- SDK Luckfox Pico : https://github.com/LuckfoxTECH/luckfox-pico
- Device tree du RV1106 : https://wiki.luckfox.com/Luckfox-Pico-RV1106/SDK/Device-Tree/
- Écran RGB : https://wiki.luckfox.com/Luckfox-Pico-Ultra/RGB-Screen
- Manuel Buildroot : https://buildroot.org/downloads/manual/manual.html
- Skills `luckfox-bsp`, `rust-app` et `docker-builds`
