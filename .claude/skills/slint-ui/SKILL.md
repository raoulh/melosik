---
name: slint-ui
description: Utiliser pour écrire, relire ou mesurer l'UI Slint de Calaos Squeeze (Rust, LinuxKMS en rendu logiciel sans GPU, fenêtre winit sur un bureau, UI adaptable à la taille de l'écran, règles de rendu de la SPEC, polices embarquées, cache des pochettes et du flou, mesures d'images par seconde, captures multi-tailles pour ui-reviewer).
---

# Slint en Rust, sans GPU, à toutes les tailles : règles et pièges

Principe : la carte n'est pas accessible à l'agent. La fluidité ne se prouve que sur la carte :
chaque tâche UI livre des captures rendues par Slint sur l'hôte, à plusieurs tailles, et un
protocole de mesure sur carte pour l'humain.

Références : [SPEC.md](../../../docs/design/ui/SPEC.md) (fait foi),
[ui.md](../../../docs/software/ui.md), [architecture.md](../../../docs/software/architecture.md)
(D-15, D-16), documentation Slint (docs.slint.dev). Vérifier l'API dans la documentation de la
version épinglée avant de l'utiliser : elle change entre versions mineures.

## Portable d'abord (D-15)

- Le même binaire tourne sur la carte et sur un bureau. Rien de propre à Rockchip dans l'UI.
- Le backend se choisit à l'exécution (`SLINT_BACKEND`, ou la clé de la config) : sur la carte
  `linuxkms-software`, sur un bureau une fenêtre winit (`winit-software` pour rester proche du
  rendu de la carte). Ne jamais coder un backend en dur.
- Features Rust : `default-features = false`, `compat-1-18`, `backend-linuxkms`,
  `backend-linuxkms-libinput` (tactile, sans libseat), `renderer-software`, plus winit pour le
  bureau. `backend-linuxkms-noseat` est déprécié. Noms vérifiés sur la doc Slint 1.19 ;
  revérifier pour la version épinglée.
- LinuxKMS : le rendu logiciel poste par des dumb buffers DRM, sinon retombe sur `/dev/fbX`
  (`SLINT_BACKEND_LINUXFB=1` pour le forcer). Sortie et mode : `SLINT_DRM_OUTPUT`,
  `SLINT_DRM_MODE` (`list` pour lister). `SLINT_KMS_ROTATION` ne tourne pas le tactile : à
  corriger côté libinput (`LIBINPUT_CALIBRATION_MATRIX` par règle udev).

## Adaptable (D-16)

- Aucune taille en pixels dans un écran ou un composant : tout passe par le `global Theme`, dont
  chaque token vaut la valeur de la SPEC (définie pour 720×720 en 4″) × l'échelle calculée au
  lancement. Échelle et choix de la disposition : SQ-1.
- La disposition se choisit par la forme de l'écran : carrée (SPEC, seule implémentée), bandeau
  (boîtier B, à maquetter d'abord), repli carré centré. Redimensionner la fenêtre la rechoisit.
- Les modèles exposés à l'UI (lecture, menus, file, réveils, réglages) ne connaissent ni la
  taille ni la disposition. Une disposition nouvelle ne touche pas aux modèles.
- Une disposition nouvelle commence par un round ui-designer et une section de la SPEC, jamais
  par du code.

## Règles de rendu (SPEC, section 5)

- Le flou de fond est calculé une fois par morceau, hors du fil UI, et affiché comme une image
  fixe. Jamais de flou ni d'ombre calculés à chaque image.
- Aucun panneau translucide en mouvement : seules des surfaces opaques glissent.
- Pas de zoom ni de rotation animés de la pochette.
- Animations permises : glissement de page entière, fondus courts, petites zones. Toute
  animation nouvelle demande une mesure sur carte avant d'être gardée.

## Images et cache

- Une pochette est décodée et redimensionnée une fois, aux tailles affichées à l'échelle
  courante, puis gardée en cache. Le défilement ne fait que des copies.
- Décodage et flou hors du fil UI ; résultat passé au fil UI par `invoke_from_event_loop` (ou
  `Weak::upgrade_in_event_loop`), jamais en touchant les propriétés depuis un autre fil.
- Demander à LMS des pochettes déjà réduites (skill lms-client) plutôt que de décoder de
  grandes images sur un A7. Cache borné : 256 Mo de RAM en tout sur le RV1106.

## Polices : le piège de l'échelle

- Cantarell embarquée : `EmbedResourcesKind::EmbedForSoftwareRenderer` dans le build script.
  Les glyphes sont pré-rendus aux tailles écrites dans les `.slint`.
- Une taille calculée à l'exécution (token × échelle) sort de ces tailles. Deux parades, à
  mesurer sur carte (SQ-3) : déclarer à la compilation les tailles de chaque échelle prévue
  (`SLINT_FONT_SIZES`), ou laisser le renderer lire les polices installées
  (`software-renderer-systemfonts`). Chaque taille embarquée grossit le binaire.
- Vérifier les caractères accentués et les libellés +30 % en français et en anglais.

## Entrées physiques

- Tactile par libinput (Slint) ; sur un bureau, souris et clavier.
- Molette et boutons ne passent pas par Slint : ils viennent de la couche matérielle de
  l'appli (evdev ou ligne GPIO, selon la config, SQ-22) et arrivent au fil UI comme des
  messages. Aucun chemin `/dev`, numéro de GPIO ni code de touche en dur dans l'UI.

## Mesurer

- Sur l'hôte : captures seulement, aucune mesure de fluidité (le CPU n'est pas comparable).
- Sur la carte, par l'humain : compter les images réellement présentées pendant un swipe de page
  et un défilement de liste avec pochettes. Compter des événements, jamais une durée murale
  sous charge. Seuil de la page concept : environ 40 i/s.
- Mesurer pendant une lecture : l'UI et le lecteur intégré partagent un cœur sur le RV1106, et
  le fil audio passe avant l'UI.

## Captures pour ui-reviewer

- Rendu hors écran avec le renderer logiciel (`MinimalSoftwareWindow`, puis
  `Window::take_snapshot`), données simulées, polices embarquées.
- Tailles : 720×720 comparée à la référence, 480×480 et 1080×1080 sans débordement, 1280×400 et
  800×480 sans plantage. Liste fixée par SQ-1 ; commande exacte fixée par SQ-2.
- Une capture par état de la SPEC touché par la tâche, nommée d'après l'écran de `current.html`,
  là où bin/verify les attend.
