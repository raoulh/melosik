# Système

Buildroot sur le noyau du SDK Luckfox, rootfs en lecture seule, mises à jour RAUC en A/B.
Tout est à monter (SQ-3 pour la base, SQ-8 pour RAUC). Ce qui suit est la cible proposée.

## Cartes et noyaux

| Carte | SoC | Noyau du SDK | Écran |
|---|---|---|---|
| Luckfox Pico Ultra W (prototype) | RV1106G3, 1 × A7, 256 Mo | BSP Rockchip 5.10 | RGB parallèle, nappe 40 broches |
| Luckfox Lyra Ultra W (cible) | RK3506B, 3 × A7, 512 Mo | BSP Rockchip 6.1 | DSI seulement |

Les deux ont 8 Go d'eMMC, l'Ethernet 100 Mb, le Wi-Fi 6 en 2,4 GHz et le Bluetooth 5.2. L'écran
Luckfox LF40-720720-ARK est en RGB : il ne marche pas sur la Lyra, qui demandera un écran 720×720
en DSI.

## Build

- Arbre externe Buildroot (`BR2_EXTERNAL`) dans `src/system/` : defconfig par carte, paquets
  du projet (squeeze-app, configuration de squeezelite et CamillaDSP), overlays de rootfs,
  device trees, configuration RAUC.
- Noyau et U-Boot : ceux du SDK Luckfox, épinglés à un commit. Deux voies à comparer dans SQ-3 :
  le Buildroot livré dans le SDK, ou un Buildroot upstream qui ne prend du SDK que le noyau,
  U-Boot et les blobs.
- Toujours en conteneur, jamais sur l'hôte, avec `-u uid:gid`. Le SDK fixe des versions d'outils
  que l'hôte n'a pas.
- Chaîne de compilation : la chaîne du SDK RV1106 serait basée sur uClibc (à vérifier) ; une
  chaîne glibc construite par Buildroot simplifie Rust et les paquets courants. À trancher avec
  le langage dans SQ-1.

## Device tree

Nœuds à écrire ou à activer, par carte :

- Écran RGB 720×720 (timings du LF40-720720-ARK, voir le wiki Luckfox « RGB-Screen ») et
  rétroéclairage PWM.
- Tactile GT911 sur I2C, avec ses broches d'interruption et de reset.
- I2S0, codec de l'ampli sur I2C, carte son `simple-audio-card`. Vérifier que les broches 64 à
  71 de l'I2S0 ne sont pas prises par l'écran RGB.
- I2C pour la jauge INA219 du module UPS et le capteur de lumière (référence à choisir).
- Entrées : `gpio-keys` pour la barre snooze, le bouton veille et le clic de l'encodeur ;
  `rotary-encoder` pour les voies A et B. Rappels de 3,3 kΩ externes. Présence de ces pilotes
  dans la config du noyau du SDK à vérifier.
- RTC : celle du SoC ou un module externe, à confirmer. Le module UPS garde la carte alimentée
  pendant une coupure, tant que la batterie tient.

## Partitions de l'eMMC (proposé)

| Partition | Contenu |
|---|---|
| U-Boot et son environnement | compteur d'essais pour RAUC |
| boot A, boot B | noyau et DTB |
| rootfs A, rootfs B | système en lecture seule (squashfs ou ext4 monté en lecture seule) |
| data | réglages, réveils locaux, identité du lecteur, Wi-Fi, cache des pochettes, journaux bornés |

Rien n'écrit sur le rootfs à l'exécution. `/tmp` et `/run` en tmpfs, tailles bornées : la RAM
est de 256 Mo sur le RV1106.

## RAUC

- Bundles signés. La clé privée ne va jamais dans le dépôt ; seule la clé publique est dans le
  rootfs.
- Téléchargement en tâche de fond, installation dans le slot inactif, bascule au redémarrage.
- Retour automatique : U-Boot décrémente un compteur d'essais ; le nouveau système se marque
  « bon » une fois l'appli démarrée et le réseau vu. Sinon, retour au slot précédent.
- Le redémarrage d'une mise à jour ne se fait jamais pendant un réveil ni dans l'heure qui le
  précède.

## Démarrage

- Cible : horloge affichée en 2 à 5 s (estimation de la page concept, non mesurée).
- Pistes : pilotes utiles compilés dans le noyau, pas d'initramfs si possible, init minimal,
  squeeze-app lancée tôt, réseau et squeezelite en parallèle. Mesurer avant d'optimiser.

## Réseau

Ethernet et Wi-Fi 2,4 GHz. Configuration du Wi-Fi depuis l'UI, stockée sur /data. Heure par NTP
quand le réseau est là, RTC sinon. Accès SSH seulement dans les images de développement.

## Flash et console

- Flash de l'eMMC par USB-C en mode de téléchargement Rockchip, avec les outils Luckfox (outil et
  procédure exacts à vérifier sur le wiki de chaque carte).
- Console série sur l'UART de debug (broches et vitesse à vérifier sur le wiki).
- L'agent n'a pas accès à la carte : chaque tâche système livre un protocole de validation pour
  l'humain (voir la skill luckfox-bsp).
