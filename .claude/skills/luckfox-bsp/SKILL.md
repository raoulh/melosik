---
name: luckfox-bsp
description: Utiliser pour builder, modifier ou relire le système de Calaos Squeeze sur cartes Luckfox (SDK Luckfox, arbre externe Buildroot, noyaux Rockchip 5.10 et 6.1, device tree et overlays, ALSA et pilotes d'ampli, RAUC, flash et console série).
---

# Luckfox et Buildroot : règles et pièges

Principe : la carte n'est pas accessible à l'agent. Tout ce qui ne se prouve pas par un build
ou un test hôte est livré avec un protocole de validation sur carte pour l'humain, dans la PR
et dans le scratch de la tâche : commandes exactes, sortie attendue, ce qui prouve l'échec.

Références : [docs/software/systeme.md](../../../docs/software/systeme.md),
[docs/software/audio.md](../../../docs/software/audio.md), wiki Luckfox (Pico Ultra, Lyra),
dépôts LuckfoxTECH sur GitHub.

## Cartes

| Carte | SoC | Noyau SDK | Écran | Rôle |
|---|---|---|---|---|
| Pico Ultra W | RV1106G3, 1 × A7, 256 Mo | 5.10 | RGB parallèle | prototype |
| Lyra Ultra W | RK3506B, 3 × A7, 512 Mo | 6.1 | DSI seulement | cible |

Même format de carte, 8 Go d'eMMC, Ethernet 100 Mb, Wi-Fi 6 en 2,4 GHz, Bluetooth 5.2. Un
changement vaut pour les deux cartes, ou dit explicitement laquelle il ne couvre pas.

## Build

- Toujours dans le conteneur du projet, jamais sur l'hôte : le SDK épingle ses outils, une
  chaîne installée sur l'hôte dérive sans commit. Rien ne s'installe sur l'hôte sans l'humain.
- Conteneur en `-u $(id -u):$(id -g)`, caches (téléchargements Buildroot, ccache) dans
  `scratch/cache/`. Un fichier root dans le worktree bloque `git worktree remove`.
- `bin/build` et `bin/test` au premier plan, en un seul appel. Un build Buildroot complet peut
  dépasser le timeout de l'outil : rendre `STATUS: waiting` avec le nom du conteneur, ne pas le
  relancer.
- Arbre externe dans `src/system/` (`BR2_EXTERNAL`). Les defconfigs versionnés font foi : un
  réglage fait par `menuconfig` sans `savedefconfig` est perdu. Après un changement, vérifier
  la valeur obtenue dans le `.config` généré.
- Noyau et U-Boot du SDK épinglés à un commit. Un patch du noyau va dans `src/system/` sous forme
  de patch numéroté, jamais en modifiant l'arbre du SDK sur place.
- Chaîne : celle du SDK RV1106 serait en uClibc (à vérifier), cible Rust de niveau 3. Proposé :
  glibc ou musl construite par Buildroot. Fixée par SQ-2 et SQ-4 ; n'en changer nulle part
  ailleurs.

## Appli et config de la carte

- Un seul paquet du projet : l'appli Rust de `src/app/`, par l'infrastructure Cargo de
  Buildroot (à vérifier dans la version épinglée). Ni squeezelite ni CamillaDSP, sauf si SQ-1
  retient CamillaDSP.
- Rien de propre à Rockchip ni à la carte dans `src/app/` (D-15) : tout va dans la config de
  la carte, posée par un overlay dans `/etc/calaos-squeeze/` (sortie ALSA, commandes, capteurs,
  RTC…). Schéma : SQ-1, SQ-22 ; valeurs de la Pico Ultra W : SQ-17.
- Un nœud de DT ajouté ou renommé se reporte dans cette config dans la même tâche, sinon
  l'appli désactive la fonction et ne fait que le journaliser.

## Device tree

- Un fichier par carte ; ce qui est commun aux deux va dans un `.dtsi` partagé.
- Avant d'ajouter un nœud, chercher le pilote dans le noyau du SDK (`compatible`, option
  Kconfig) : les deux noyaux n'ont pas les mêmes pilotes. Le dire dans la PR.
- Multiplexage : l'I2S0 sort sur les broches 64 à 71 de la Pico Ultra W. Vérifier dans le DTS
  de l'écran RGB qu'aucune de ces broches n'est prise ; un conflit ne se voit qu'au boot
  (`pinctrl` en erreur dans `dmesg`), pas au build.
- Écran LF40-720720-ARK : RGB, timings et overlay sur le wiki Luckfox « RGB-Screen ». Tactile
  GT911 en I2C. Ne marche pas sur la Lyra (DSI).
- Commandes, deux voies, choisies par SQ-17 et déclarées dans la config de la carte :
  `gpio-keys` (snooze, veille, clic) et `rotary-encoder` (voies A et B), lus par l'appli en
  evdev ; ou lignes GPIO laissées libres, lues par l'appli par l'interface caractère du noyau.
  Rappels externes de 3,3 kΩ, donc pas de pull-up interne en plus.
- I2C : codec de l'ampli, INA219 du module UPS, capteur de lumière. Adresses à vérifier sur les
  fiches avant de les écrire.
- Mémoire : sur 256 Mo, vérifier ce que le DTS du SDK réserve (zones pour la caméra et le NPU,
  à vérifier) et le rendre si le projet n'en a pas besoin.

## Audio

- Amp4 : codec TAS5756M, pilote pcm512x du HiFiBerry DAC+ ; compatible exact dans le noyau du
  SDK à vérifier. AMP Pro : pilote ma120x0p du noyau Raspberry Pi, à porter, 48 kHz au plus.
- Carte son en `simple-audio-card` : vérifier le maître d'horloge (BCLK, LRCK) et le format.
- Aucune alimentation de l'ampli par le Luckfox : seulement I2S, I2C, 3,3 V et masse. Une carte
  d'ampli qui renvoie du 5 V sur le connecteur ne doit pas être reliée au 5 V de la carte.
- Validation : `dmesg | grep -i -E "pcm512|tas57|i2s"`, `aplay -l`, `i2cdetect -y <bus>`,
  `speaker-test -c2 -r 48000`, puis lecture depuis LMS par l'appli sur la sortie de la config.

## Rootfs et RAUC

- Rootfs en lecture seule : rien n'écrit dans `/etc` ou `/var` à l'exécution. L'état va sur la
  partition data ; `/tmp` et `/run` en tmpfs bornés.
- RAUC : bundles signés, clé privée hors du dépôt (jamais commitée, même de test réutilisable),
  clé publique dans le rootfs. Slots A/B, compteur d'essais U-Boot, marquage « bon » par le
  système une fois l'appli démarrée.
- Toute modification du schéma de partitions ou de la config RAUC demande l'accord de l'humain :
  une erreur rend la carte non démarrable sans reflash.

## Flash, console et réseau

- Flash par USB-C en mode de téléchargement Rockchip avec les outils Luckfox ; procédure exacte
  à vérifier sur le wiki de chaque carte. C'est l'humain qui flashe.
- Console série sur l'UART de debug (broches et vitesse à vérifier). Les journaux de boot
  demandés à l'humain sont filtrés avant d'être lus.
- Wi-Fi 2,4 GHz seulement, pilote et firmware du SDK (présence à vérifier dans l'image). SSH
  seulement dans les images de développement.

## Protocole de validation (à livrer avec chaque tâche système)

1. Image et procédure de flash, carte visée.
2. Commandes à lancer sur la console, sortie attendue, sortie qui prouve l'échec.
3. Ce qui reste non prouvé (timings, consommation, compatibilité avec l'autre carte).
