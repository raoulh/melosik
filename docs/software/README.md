# Logiciel

Aucun code n'existe encore. Cette doc reprend les choix de la page concept
([../concept/index.html](../concept/index.html)), de la maquette UI
([../design/ui/SPEC.md](../design/ui/SPEC.md)) et les exigences D-14 à D-18
([../DECISIONS.md](../DECISIONS.md)). Ce qui n'a pas été mesuré ou décidé est marqué
« proposé » ou « à vérifier ». Le code ira dans [../../src/](../../src/README.md).

## Pile retenue

| Couche | Choix | État |
|---|---|---|
| Langage de l'appli | Rust | décidé (D-14) |
| Portabilité | tout Linux ; le matériel est décrit par un fichier de config et des options de lancement | décidé (D-15), couche matérielle : SQ-22 |
| Interface | Slint : linuxkms en rendu logiciel sur la carte, fenêtre winit sur un bureau ; disposition choisie selon la forme de l'écran | décidé (D-3, D-16), fluidité à mesurer (SQ-3) |
| Lecteur | intégré à l'appli : SlimProto, flux, décodage, sortie ALSA ; remplace squeezelite | décidé (D-17), à écrire (SQ-20, SQ-21) |
| Contrôleur LMS | intégré à l'appli : JSON-RPC, Cometd, menus SlimBrowse ; remplace Jive | à écrire (SQ-6) |
| Égalisation | dans le lecteur (proposé) ou par CamillaDSP | à trancher (SQ-1), puis SQ-18 |
| Réveil | réveils LMS, doublés d'un réveil local sur la RTC | à écrire (SQ-8) |
| Système | Buildroot sur le noyau du SDK Luckfox, rootfs en lecture seule | à monter (SQ-4) |
| Mise à jour | RAUC en A/B, bundles signés, retour automatique | à monter (SQ-9) |
| Tests | tout le code en CI, couverture bloquante | décidé (D-18) ; chaîne : SQ-2 ; forge : SQ-23 |

Cartes : Luckfox Pico Ultra W (RV1106G3, un cœur Cortex-A7, 256 Mo) pour le prototype,
Lyra Ultra W (RK3506B, trois cœurs, 512 Mo) en cible. Aucune n'a de GPU 3D. La même appli
tourne aussi sur un poste Linux de développement.

## Processus (proposé)

```
                 LMS (Lyrion Music Server, sur le réseau)
                  ^ JSON-RPC + Cometd (HTTP 9000)      ^ SlimProto (TCP 3483) + flux HTTP
                  |                                     |
   +--------------+-------------------------------------+--------------+
   | appli Melosik (Rust)                                        |
   |  contrôleur : UI Slint, client LMS, réveils, sonnerie locale       |
   |  lecteur    : SlimProto, flux, décodage, synchro, égalisation (?)  |
   |  matériel   : adaptateurs choisis par la config                    |
   +--+----------+-----------+-----------------------------+------------+
      |          |           |                             | ALSA, I2S0
     DRM       evdev,      sysfs, RTC                 ampli (HiFiBerry Amp4) -> haut-parleur
    écran      GPIO :      rétroéclairage,
               tactile,    capteur de lumière,
               encodeur,   jauge batterie
               boutons

   rauc (service système) : installe les bundles dans le slot inactif, bascule au redémarrage
```

Les crates, le modèle de fils, la config du matériel et la place du réveil local sont
discutés dans [architecture.md](architecture.md).

## Fichiers de ce dossier

| Fichier | Contenu |
|---|---|
| [architecture.md](architecture.md) | exigences, rôles de l'appli, crates, config, UI adaptable, fils, tests et CI |
| [ui.md](ui.md) | écrans, adaptation à l'écran, règles de rendu sans GPU, correspondance SPEC vers Slint |
| [lms.md](lms.md) | contrôleur LMS : JSON-RPC, Cometd, SlimBrowse, découverte, identité du lecteur |
| [audio.md](audio.md) | lecteur intégré, ALSA, pilote de l'ampli, égalisation, volume |
| [systeme.md](systeme.md) | Buildroot, device tree, partitions, RAUC, démarrage, console série |
| [reveil.md](reveil.md) | réveils LMS et réveil local, sonnerie, snooze, batterie |

## Questions ouvertes

- Fluidité sans GPU : banc Slint en 720×720 sur la Pico Ultra (SQ-3). Sous 40 i/s environ,
  passer au RK3566.
- Coût CPU du lecteur intégré (décodage FLAC, égalisation), qui partage un seul cœur avec
  l'UI : à mesurer (SQ-3, SQ-20).
- Licence : projet sous GPL-3.0-or-later (D-21), ce qui couvre Slint sous GPLv3, embarqué compris.
- Chaîne de compilation de l'image : celle du SDK RV1106 serait en uClibc, une cible Rust de
  niveau 3 (à vérifier, SQ-2 et SQ-4).
- Forme d'onde de la progression : LMS ne la fournit pas en standard. Le lecteur intégré voit
  les échantillons et pourrait la calculer (proposé) ; sinon la barre simple de la SPEC.
- Sortie I2S0 du RV1106 : vérifier qu'elle reste libre une fois l'écran RGB câblé.
- Wi-Fi 2,4 GHz seul : suffisant pour du FLAC, à valider dans un environnement chargé.
