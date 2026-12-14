---
name: slint-ui
description: Utiliser pour écrire, relire ou mesurer l'UI Slint de Calaos Squeeze (LinuxKMS en rendu logiciel, 720×720 sans GPU, règles de rendu de la SPEC, polices embarquées, cache des pochettes et du flou, mesures d'images par seconde, captures pour ui-reviewer).
---

# Slint sur LinuxKMS sans GPU : règles et pièges

Principe : la carte n'est pas accessible à l'agent. La fluidité ne se prouve que sur la carte :
chaque tâche UI livre des captures 720×720 rendues par Slint sur l'hôte, et un protocole de
mesure sur carte pour l'humain.

Références : [docs/design/ui/SPEC.md](../../../docs/design/ui/SPEC.md) (fait foi),
[docs/software/ui.md](../../../docs/software/ui.md), documentation Slint (docs.slint.dev).
Vérifier l'API dans la documentation de la version épinglée avant de l'utiliser : elle change
entre versions mineures.

## Backend et renderer

- Backend LinuxKMS : plein écran, sans Wayland ni X11. Le renderer se choisit avec la variable
  `SLINT_BACKEND` ; pour nous `linuxkms-software` (rendu logiciel, aucune API graphique).
- Le rendu logiciel poste ses images par des dumb buffers DRM ; si le pilote ne les gère pas,
  Slint retombe sur le framebuffer `/dev/fbX` (`SLINT_BACKEND_LINUXFB=1` pour le forcer).
- Sortie et mode : `SLINT_DRM_OUTPUT` et `SLINT_DRM_MODE` (valeur `list` pour lister). Rotation :
  `SLINT_KMS_ROTATION` (0, 90, 180, 270) ; elle ne tourne pas le tactile, à corriger côté
  libinput (`LIBINPUT_CALIBRATION_MATRIX` par règle udev).
- Rust : `default-features = false`, `compat-1-18`, `backend-linuxkms`,
  `backend-linuxkms-libinput` (tactile, sans libseat), `renderer-software`.
  `backend-linuxkms-noseat` est déprécié. C++ : `SLINT_FEATURE_BACKEND_LINUXKMS_LIBINPUT` et le
  renderer logiciel dans CMake. Noms vérifiés sur la doc Slint 1.19 ; revérifier pour la version
  épinglée.

## Règles de rendu (SPEC, section 5)

- Le flou de fond est calculé une fois par morceau, hors du fil UI, et affiché comme une image
  fixe. Jamais de flou ni d'ombre calculés à chaque image.
- Aucun panneau translucide en mouvement : seules des surfaces opaques glissent.
- Pas de zoom ni de rotation animés de la pochette.
- Animations permises : glissement de page entière, fondus courts, petites zones.
- Toute animation nouvelle demande une mesure sur carte avant d'être gardée.

## Images et cache

- Une pochette est décodée et redimensionnée une fois, aux tailles affichées (plein écran flouté,
  pochette de lecture, vignettes de liste et de grille), puis gardée en cache. Le défilement ne
  doit faire que des copies.
- Le décodage et le flou tournent hors du fil UI ; le résultat est passé au fil UI par
  l'event loop de Slint (`invoke_from_event_loop` ou équivalent), jamais en touchant les
  propriétés depuis un autre fil.
- Demander à LMS des pochettes déjà réduites (voir la skill lms-client) plutôt que de décoder
  de grandes images sur un A7.
- Cache borné en taille ; sur la partition data s'il doit survivre au redémarrage, sinon en RAM
  bornée (256 Mo en tout sur le RV1106).

## Polices

- Cantarell, embarquée dans le binaire. Avec le rendu logiciel, le compilateur Slint pré-rend
  les glyphes aux tailles utilisées dans les `.slint` : en Rust,
  `EmbedResourcesKind::EmbedForSoftwareRenderer` dans le build script ; en C++,
  `SLINT_EMBED_RESOURCES` à `embed-for-software-renderer`.
- Une taille connue seulement à l'exécution se déclare à la compilation par `SLINT_FONT_SIZES`.
  Sinon, le texte à cette taille manque ou passe par une police système.
- Tailles de la SPEC : 28 (corps), 32 (artiste), 36 (titre), 200 (horloge). Chaque taille de plus
  grossit le binaire.
- Vérifier les caractères accentués et les libellés +30 % en français et en anglais.

## Composants

- Un `global Theme` porte les tokens de `kit/kit.css` (cible 88 px, tailles de texte, `--gap`
  24 px, rayon 20 px, couleurs). Pas de valeur en dur dans les écrans.
- Correspondance kit vers composants : [docs/software/ui.md](../../../docs/software/ui.md).
- Cible tactile : 88 px au moins, partout. Texte : 28 px au moins.
- États de la SPEC (chargement, vide, erreur, réseau coupé, pochette absente) présents pour
  chaque écran qui charge des données.

## Entrées physiques

- Tactile GT911 par libinput. Encodeur et boutons arrivent comme événements d'entrée du noyau
  (`rotary-encoder`, `gpio-keys`) ; la façon de les recevoir dans l'appli (libinput via Slint ou
  lecture evdev directe) est fixée par SQ-1. Ne pas en introduire une autre dans une tâche.

## Mesurer

- Sur l'hôte : captures seulement, aucune mesure de fluidité (le CPU n'est pas comparable).
- Sur la carte, par l'humain : compter les images réellement présentées pendant un swipe de page
  plein écran et un défilement de liste avec pochettes, en 720×720. Compter des événements,
  jamais une durée murale sous charge. Seuil de la page concept : environ 40 i/s, en dessous on
  passe au RK3566.
- Noter la charge CPU pendant la lecture audio : l'UI et squeezelite partagent un cœur sur le
  RV1106.

## Captures pour ui-reviewer

- Rendu hors écran du composant à 720×720 avec le renderer logiciel (par exemple une
  `MinimalSoftwareWindow` et sa capture `take_snapshot` en Rust ; équivalent C++ à vérifier),
  données simulées, polices embarquées.
- Une capture par état de la SPEC touché par la tâche, nommée d'après l'écran de `current.html`.
- Les captures vont là où bin/verify les attend ; ui-reviewer les compare à `current.html`.
