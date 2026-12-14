# Logiciel

Aucun code n'existe encore. Cette doc reprend les choix de la page concept
([../concept/index.html](../concept/index.html)) et de la maquette UI
([../design/ui/SPEC.md](../design/ui/SPEC.md)). Ce qui n'a pas été mesuré ou décidé est
marqué « proposé » ou « à vérifier ». Le code ira dans [../../src/](../../src/README.md).

## Pile retenue

| Couche | Choix | État |
|---|---|---|
| Interface | Slint sur LinuxKMS, rendu logiciel, sans compositeur | à mesurer sur carte (SQ-2) |
| Client LMS | JSON-RPC, abonnement Cometd, menus SlimBrowse | à écrire (SQ-5) |
| Lecteur | squeezelite upstream sur ALSA | à intégrer (SQ-4) |
| Égalisation | CamillaDSP, puis peut-être le DSP de l'ampli | proposé |
| Réveil | réveils LMS, doublés d'un réveil local sur la RTC | à écrire (SQ-7) |
| Système | Buildroot sur le noyau du SDK Luckfox, rootfs en lecture seule | à monter (SQ-3) |
| Mise à jour | RAUC en A/B, bundles signés, retour automatique | à monter (SQ-8) |
| Langage de l'appli | Rust ou C++ | à trancher dans SQ-1 |

Cartes : Luckfox Pico Ultra W (RV1106G3, un cœur Cortex-A7, 256 Mo) pour le prototype,
Lyra Ultra W (RK3506B, trois cœurs, 512 Mo) en cible. Aucune n'a de GPU 3D.

## Processus (proposé)

```
                 LMS (Lyrion Music Server, sur le réseau)
                  ^ JSON-RPC + Cometd (HTTP 9000)     ^ SlimProto + flux audio
                  |                                    |
   +--------------+--------------+          +----------+----------+
   | squeeze-app                 |          | squeezelite         |
   |  UI Slint (LinuxKMS)        |          |  décodage, sync,    |
   |  client LMS                 |          |  gapless            |
   |  réveils, sonnerie locale   |          +----------+----------+
   +--+---------+---------+------+                     | ALSA (loopback)
      |         |         |                 +----------v----------+
     DRM      evdev     sysfs, RTC          | CamillaDSP          |  égalisation, limiteur
    écran   tactile,    rétroéclairage,     +----------+----------+
            encodeur,   capteur de lumière,            | ALSA, I2S0
            boutons     jauge batterie       ampli (HiFiBerry Amp4) -> haut-parleur

   rauc (service système) : installe les bundles dans le slot inactif, bascule au redémarrage
```

Le découpage en processus, l'IPC et la place du réveil local sont discutés dans
[architecture.md](architecture.md).

## Fichiers de ce dossier

| Fichier | Contenu |
|---|---|
| [architecture.md](architecture.md) | processus, flux, IPC candidates, contraintes, choix du langage |
| [ui.md](ui.md) | écrans, règles de rendu sans GPU, correspondance SPEC vers composants Slint |
| [lms.md](lms.md) | client LMS : JSON-RPC, Cometd, SlimBrowse, découverte, identité du lecteur |
| [audio.md](audio.md) | squeezelite, ALSA, pilote de l'ampli, CamillaDSP, options AirPlay et Spotify |
| [systeme.md](systeme.md) | Buildroot, device tree, partitions, RAUC, démarrage, console série |
| [reveil.md](reveil.md) | réveils LMS et réveil local, sonnerie, snooze, batterie |

## Questions ouvertes

- Fluidité sans GPU : banc Slint en 720×720 sur la Pico Ultra (SQ-2). Sous 40 i/s environ,
  passer au RK3566.
- Licence Slint : GPLv3 pour un projet libre, à confirmer pour l'embarqué.
- Forme d'onde de la progression : LMS ne la fournit pas en standard. Plugin côté serveur ou
  analyse côté lecteur ; sinon la barre simple de la SPEC.
- Sortie I2S0 du RV1106 : vérifier qu'elle reste libre une fois l'écran RGB câblé.
- Wi-Fi 2,4 GHz seul : suffisant pour du FLAC, à valider dans un environnement chargé.
