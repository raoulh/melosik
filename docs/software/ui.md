# Interface

La maquette fait foi. Documents de référence, dans [../design/ui/](../design/ui/) :

- [SPEC.md](../design/ui/SPEC.md) : décisions verrouillées, écrans, tokens, états, règles de
  rendu, contraste mesuré, questions ouvertes.
- [current.html](../design/ui/current.html) : les 60 écrans en 720×720, à ouvrir en `file://`.
- [kit/kit.css](../design/ui/kit/kit.css) : tokens et composants.
- [DECISIONS.md](../design/ui/DECISIONS.md) : retours des trois rounds, choix et rejets.
- [BRIEF.md](../design/ui/BRIEF.md) : usages, contraintes de départ.

Ce document ne répète pas la SPEC : il dit comment la passer en Slint, à toutes les tailles
d'écran.

## Écrans

| Écran | Contenu | Décision |
|---|---|---|
| Horloge | heure et date centrées, prochain réveil, lecture en cours | D3-B |
| Lecture en cours | pochette à gauche, textes à droite, onde, trois boutons | D1-B, D5-A |
| Volume | bandeau opaque en bas quand la molette tourne | D6-A |
| Menu | plein écran, ouvert depuis l'en-tête de chaque vue | D2-C |
| Parcourir | menus LMS en liste au premier niveau, grille de pochettes ensuite | D4-C |
| File d'attente | vignette, titre, artiste, titre en cours marqué | — |
| Réveils | heure, jours, source, activation en un geste | — |
| Édition d'un réveil | ▲▼, appui long pour défiler vite, jours en pastilles de 88 px | D7-B |
| Réveil qui sonne | Répéter (ambre) en haut, Arrêter (blanc) en bas | D8-A |
| Réglages | thème de nuit, onde, serveur, lecteur, volume du réveil, langue | — |

Navigation : menu depuis toute en-tête, retour `<` à gauche, action contextuelle à droite.

## Adaptation à l'écran

L'UI s'adapte à la taille et à la forme de l'écran (D-16). La structure est proposée dans
[architecture.md](architecture.md#ui-adaptable-d-16) et tranchée par SQ-1.

- **Tokens × échelle.** Les valeurs de la SPEC (cible 88, corps 28, horloge 200…) valent pour
  le 720×720 de 4″. Elles sont multipliées par une échelle calculée au lancement, à partir de
  la diagonale donnée par la config, ou à défaut du petit côté rapporté à 720.
- **Dispositions par forme.** Le rapport largeur/hauteur choisit la disposition :
  - carrée : celle de la SPEC, la seule implémentée pour l'instant ;
  - bandeau 1280×400 du boîtier B : à maquetter plus tard par un round ui-designer et une
    section de la SPEC, avant tout code ;
  - autres formats : repli sur la disposition carrée, centrée.
- **Modèles indépendants de l'écran.** Lecture en cours, menus, file, réveils et réglages ne
  connaissent ni la taille ni la disposition. Une nouvelle disposition ne touche pas aux
  modèles.
- **Sur un bureau**, redimensionner la fenêtre recalcule l'échelle et rechoisit la
  disposition.
- **Captures en CI** à plusieurs tailles (D-18) : 720×720 comparée à la référence, 480×480 et
  1080×1080 sans débordement, 1280×400 et 800×480 sans plantage.

## Règles de rendu sans GPU

- Le fond flouté et assombri est calculé une fois par morceau, hors du fil UI, puis affiché
  comme une image fixe. Jamais de flou recalculé pendant une animation.
- Seules des surfaces opaques bougent. Aucun panneau translucide en mouvement.
- Pas de zoom ni de rotation animés de la pochette.
- Animations permises : glissement de page entière, fondus courts, petites zones.
- Pochettes redimensionnées une fois aux tailles utilisées à l'échelle courante, puis mises en
  cache : le défilement ne fait que des copies opaques.

## États

Chargement (squelettes et indicateur, jamais d'écran vide), liste vide (icône, titre, action),
serveur injoignable (plein écran avec « Réessayer », ou bandeau si l'écran est déjà rempli),
réseau coupé (bandeau, contenu conservé), pochette absente, textes longs (deux lignes puis
points de suspension, jamais de défilement automatique permanent).

## Mode nuit

Fond #000, heure, date et prochain réveil seulement. Trois thèmes au choix : ambre #b8741a,
blanc atténué #8a8a8a, rouge sombre #a01818. Le capteur de luminosité bascule l'écran ; le
seuil et l'hystérésis sont à définir. Sans capteur dans la config, le mode nuit suit l'heure
(D-15).

## Correspondance prévue SPEC vers Slint

| SPEC / kit.css | Slint (proposé) |
|---|---|
| tokens (`--touch` 88 px, corps 28, artiste 32, titre 36, horloge 200, `--gap` 24, rayon 20, couleurs) | un `global Theme` : une propriété par token, valeur de la SPEC × échelle ; les couleurs ne changent pas |
| `.row.m` 100 px, `.row.l` 120 px | composant `Row` avec une variante de hauteur, en tokens |
| `.sw`, `.sel`, `.day`, `.btn` | `Switch`, `Select`, `DayPill`, `Button` |
| `.banner`, `.state`, `.spin`, `.skel` | `Banner`, `StateView`, `Spinner`, `Skeleton` |
| couverture, `.cover.none` | `Cover` avec un état « absente » |
| onde (D5-A), barre (D5-B) | `Waveform` et `ProgressBar`, choisis par réglage et par disponibilité des données |
| bandeau de volume (D6-A) | `VolumeBar` opaque, affiché par la molette |
| sprite SVG d'icônes | images SVG ou PNG embarquées, rendues aux tailles utilisées |
| écrans de current.html | un composant par écran et par disposition, une pile de pages pour la navigation |

Aucune taille en pixels n'est écrite en dur dans un composant : tout passe par `Theme`.

Police : Cantarell, embarquée dans le binaire. Piège : avec le rendu logiciel, Slint pré-rend
les glyphes aux tailles écrites dans les `.slint`, et une échelle calculée à l'exécution en
sort. Les deux parades et leur mesure sont décrites dans
[architecture.md](architecture.md#ui-adaptable-d-16) et dans la skill slint-ui.

## Vérifications à refaire en Slint

La maquette a été contrôlée en HTML : 60 écrans sans débordement, aucune cible sous 88 px,
aucun texte sous 28 px, libellés +30 % et anglais, contraste AA sur pochette blanche. Rien de
cela n'est prouvé pour le rendu Slint. Chaque tâche UI fournit les captures rendues par Slint
aux tailles listées plus haut, pour ui-reviewer. La fluidité se mesure sur la carte (SQ-3).

## Reste à faire

- Écrans non maquettés : sonnerie de secours sans serveur, suppression d'un réveil, choix du
  son ou de la station, choix de la langue, aperçu complet du thème (SQ-16).
- Disposition en bandeau pour le boîtier B : round de maquettes à ouvrir le moment venu.
- Touche Répéter ambre sur le thème de nuit rouge : garder ou teinter selon le thème.
- Source de la forme d'onde : plugin LMS, ou calcul par le lecteur intégré qui décode déjà
  le flux ; sinon barre simple.
- File d'attente et Réglages : montés avec les composants verrouillés, sans variantes.
