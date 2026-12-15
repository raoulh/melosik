# Architecture logicielle

Les exigences sont décidées (D-14 à D-18 dans [../DECISIONS.md](../DECISIONS.md)). La
structure qui suit est proposée : la tâche SQ-1 la tranche et en fait le contrat. Après SQ-1,
ce document devient la référence.

## Exigences (décidées)

- **Rust** pour toute l'appli (D-14).
- **Portable** : l'appli tourne sur tout Linux, carte ou bureau, sans code propre à Rockchip.
  Le spécifique à une carte passe par un fichier de config et des options de lancement :
  GPIO des boutons, périphériques d'entrée, rétroéclairage, capteurs, RTC, sortie audio (D-15).
- **Adaptable** : l'UI s'adapte à la taille et à la forme de l'écran. Le 720×720 vient en
  premier ; le bandeau 1280×400 du boîtier B ou d'autres formats viendront plus tard (D-16).
- **Remplaçant de squeezelite et de Jive** : une appli qui est à la fois lecteur LMS et
  contrôleur avec écran, comme SqueezePlay sur la Squeezebox Radio (D-17).
- **Testée en CI** : tout le code, avec une couverture mesurée et bloquante (D-18).

## Contraintes matérielles

- RV1106G3 : un seul cœur Cortex-A7 à 1,2 GHz pour l'UI, le décodage audio, l'égalisation et
  le réseau. 256 Mo de DDR3 intégrée. Pas de GPU : l'UI est rendue par le CPU.
- RK3506B (cible) : trois cœurs A7, 512 Mo. Le même binaire, recompilé, doit y tourner.
- L'audio passe avant l'UI : une coupure du son est plus grave qu'une image perdue.
- Démarrage rapide : l'horloge s'affiche en quelques secondes (2 à 5 s estimés, non mesuré).
- Rootfs en lecture seule ; l'état modifiable vit sur une partition de données.
- Le réveil sonne même si le serveur ou le réseau ne répond pas, et pendant une coupure de
  courant (batterie 3S).

## Une appli, deux rôles

| Rôle | Remplace | Contenu |
|---|---|---|
| Lecteur | squeezelite | SlimProto vers LMS (TCP 3483), flux HTTP, décodage, tampon, sortie ALSA, volume, synchro de groupe, gapless |
| Contrôleur | Jive / SqueezePlay | Cometd et JSON-RPC (HTTP 9000), menus SlimBrowse, pochettes, UI Slint, commandes physiques, réveils |

- Comme sur la Radio, le contrôleur ne pilote pas le lecteur local en direct : il envoie ses
  commandes à LMS, qui pilote le lecteur par SlimProto. Le serveur reste la source de vérité,
  et les autres télécommandes restent à jour.
- Une seule exception : la sonnerie locale, quand le serveur ne répond pas. Elle passe par le
  même moteur audio, avec une source locale (fichier embarqué) au lieu du flux du serveur.
- Mode sans écran (proposé) : une option de lancement désactive l'UI. L'appli remplace alors
  squeezelite seul, sur un bureau ou un serveur.

Processus de l'image : l'appli, `rauc`, et peut-être un démon de réveil (option B
ci-dessous). Ni squeezelite ni CamillaDSP.

## Découpage proposé en crates

Un workspace Cargo dans `src/app/`. Les crates de logique ne font aucune entrée/sortie : le
réseau, l'audio et le matériel sont aux bords, derrière des traits, ce qui les rend testables
sans carte.

| Crate (nom proposé) | Rôle | Entrées/sorties |
|---|---|---|
| `squeeze-config` | fichier de config, options de lancement, valeurs par défaut, validation | lecture du fichier |
| `slimproto` | messages du protocole lecteur, codage binaire, machine à états | aucune |
| `squeeze-player` | flux, décodage, tampon, horloge et synchro, volume, sortie audio | sortie derrière un trait : ALSA, mémoire, fichier |
| `lms-client` | Cometd, JSON-RPC, SlimBrowse, découverte, pochettes | HTTP, UDP |
| `squeeze-hal` | commandes, rétroéclairage, lumière, jauge, RTC | adaptateurs Linux minces, faux pour les tests |
| `squeeze-alarm` | réveils locaux, rattrapage, sonnerie de secours | horloge injectée |
| `squeeze-ui` | thème, composants et dispositions Slint, modèles exposés à l'UI | aucune |
| `squeeze` (binaire) | assemblage, fils, journalisation | — |

## Configuration du matériel (proposé)

- Deux niveaux :
  - la config de la carte, en lecture seule, livrée avec l'image (`/etc/calaos-squeeze/`) ou
    écrite par l'utilisateur sur un bureau (`$XDG_CONFIG_HOME/calaos-squeeze/`) ;
  - les réglages modifiables depuis l'UI, sur la partition de données ou dans
    `$XDG_DATA_HOME`.
- Les options de lancement priment sur le fichier, et `--config` désigne un autre fichier.
  Reprendre les options de squeezelite qui ont le même sens (nom, MAC, serveur, sortie)
  faciliterait le remplacement. À trancher dans SQ-1.
- Une section absente désactive la fonction : sans jauge, pas d'indicateur de batterie ; sans
  capteur, le mode nuit suit l'heure ; sans RTC de réveil, le réveil local ne sonne que si
  l'appli tourne. Une config mal formée arrête l'appli avec un message qui nomme la clé. Un
  périphérique absent désactive sa fonction et le journalise.
- Chaque commande physique accepte deux sources :
  - un périphérique evdev, si un pilote du noyau (gpio-keys, rotary-encoder) ou un clavier
    la fournit ;
  - une ligne GPIO lue par l'interface caractère du noyau, avec anti-rebond et décodage de
    l'encodeur dans l'appli.
- Sur un bureau, clavier et souris remplacent les commandes ; les touches sont configurables.

Exemple de forme, à fixer par SQ-1 et SQ-22 ; les valeurs de la carte viennent de SQ-17 :

```toml
[display]
backend = "linuxkms"            # "winit" sur un bureau ; absent : choix par défaut de Slint
diagonal_mm = 101               # sert au calcul de l'échelle

[audio]
output = "default"              # nom de périphérique ALSA

[inputs.snooze]
source = "gpio"
chip = "<gpiochip>"
line = 0                        # à relever par SQ-17
active_low = true

[inputs.volume]
source = "evdev"
device = "/dev/input/by-path/<…>"

[battery]
source = "hwmon"
path = "/sys/class/hwmon/<…>"
```

## UI adaptable (D-16)

- Les modèles (lecture en cours, menus, file, réveils, réglages) ne connaissent pas la taille
  de l'écran. Seules les dispositions Slint la connaissent.
- Les tokens de la SPEC (cible 88, corps 28, horloge 200…) sont définis pour le 720×720 de
  4″. Ils sont multipliés par une échelle calculée au lancement. Proposé : l'échelle vient de
  la densité de l'écran (diagonale de la config), pour qu'une cible tactile garde la même
  taille au doigt. À défaut de diagonale, elle vient du petit côté rapporté à 720. Slint
  travaille en pixels logiques avec un facteur d'échelle de fenêtre, ce qui peut servir de
  mécanisme.
- La disposition se choisit selon le rapport largeur/hauteur : carrée (celle de la SPEC),
  bandeau (à maquetter pour le boîtier B), et un repli pour les autres formats (disposition
  carrée centrée). Sur un bureau, redimensionner la fenêtre rechoisit la disposition.
- Une nouvelle disposition commence par un round de maquettes (ui-designer) et une section
  de la SPEC, puis s'implémente sans toucher aux modèles.
- Piège des polices : en rendu logiciel, les glyphes embarqués sont pré-rendus aux tailles
  écrites dans les `.slint`. Une échelle calculée à l'exécution sort de ces tailles. Il faut
  soit déclarer à la compilation les tailles de chaque échelle prévue, soit laisser Slint lire
  les polices installées (fonction `software-renderer-systemfonts`). Ce choix est à mesurer
  sur carte.

## Modèle de fils (proposé)

- Fil UI (boucle Slint) : rendu et événements, rien d'autre. L'état lui arrive par messages,
  postés dans sa boucle.
- Un runtime asynchrone pour le réseau : SlimProto, flux HTTP, Cometd, JSON-RPC, pochettes.
- Un fil audio : décodage et écriture ALSA depuis un tampon. Il ne bloque jamais sur le
  réseau ni sur l'UI ; sa priorité est à régler sur carte pour qu'un défilement ne fasse pas
  craquer le son.
- Pochettes : décodage, redimensionnement et flou sur un fil de travail, résultats en cache.

## Questions héritées de l'ébauche

- **Réveil local.**
  - Option A : tout dans l'appli. Un superviseur la relance, et elle rattrape un réveil
    manqué au redémarrage.
  - Option B : un démon séparé possède la RTC et la sonnerie. Il a alors besoin de sa propre
    sortie audio, ou d'un partage avec l'appli.

  Avec le lecteur intégré, l'option A coûte moins cher ; l'option B protège mieux le réveil
  contre un plantage de l'UI. Voir [reveil.md](reveil.md).
- **Égalisation.**
  - Dans le lecteur : des filtres en cascade et un limiteur, avec la même config sur toutes les
    machines. Pas de loopback ALSA ni de processus en plus.
  - Par CamillaDSP derrière le lecteur : éprouvé, mais un processus de plus et un loopback
    sur un cœur unique.

  Proposé : dans le lecteur.

## Tests et CI (D-18)

| Niveau | Contenu | Où |
|---|---|---|
| Unitaires | protocoles, machines à états, config, logique de réveil, calcul d'échelle | CI |
| Adaptateurs | sysfs simulé dans un dossier temporaire, sources d'entrée et sortie audio remplacées par des faux | CI |
| Intégration | LMS en conteneur. Le lecteur joue des fichiers générés vers une sortie fichier, et la sortie se compare à une référence ; synchro avec un squeezelite de référence ; le contrôleur suit l'état | CI |
| UI | captures rendues sans écran à plusieurs tailles : 720×720 comparée à la référence, 480×480 et 1080×1080 sans débordement, 1280×400 et 800×480 sans plantage | CI |
| Carte | protocoles exécutés par l'humain | hors CI |

- Couverture mesurée sur tout le workspace, avec un seuil bloquant (proposé : 90 % des
  lignes, puis jamais en baisse). Les exclusions sont listées une par une, avec leur raison.
- Mutants sur les crates de logique : `slimproto`, état du lecteur, `lms-client`,
  `squeeze-alarm`.
- Builds croisés en CI : x86_64, aarch64 et armv7 hard-float. L'image Buildroot reste hors de
  la CI au début, car elle est trop lourde.
- Licences et avis de sécurité des dépendances vérifiés en CI ; les licences doivent rester
  compatibles avec la licence de Slint retenue.
- La CI distante n'appelle que `bin/` : un vert local vaut un vert en CI.

## Chaîne de compilation

- Rust stable épinglé, dans une image de conteneur : rien ne s'installe sur l'hôte.
- Les builds croisés de la CI utilisent les cibles Rust standard.
- Pour l'image de la carte, Buildroot compile l'appli avec sa propre chaîne. La chaîne du SDK
  RV1106 serait en uClibc, une cible Rust de niveau 3. Il faut le vérifier, et proposer une
  chaîne glibc ou musl construite par Buildroot (SQ-2, SQ-4).

## À trancher dans SQ-1

1. Crates, noms et arborescence de `src/`.
2. Réveil local : option A ou B, et l'IPC si B.
3. Égalisation : dans le lecteur ou par CamillaDSP.
4. Runtime asynchrone, fils et priorité du fil audio.
5. Config : schéma, emplacements, options de lancement, compatibilité avec squeezelite.
6. Échelle de l'UI, choix de la disposition, stratégie des polices.
7. Seuil de couverture, exclusions, outils de couverture, de mutants et de licences.
8. Bibliothèques à évaluer : décodage, ALSA, HTTP, evdev, GPIO. Pour chacune : licence,
   maturité, support armv7, codecs couverts.
