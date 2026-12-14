# Interface

La maquette fait foi. Documents de référence, dans [../design/ui/](../design/ui/) :

- [SPEC.md](../design/ui/SPEC.md) : décisions verrouillées, écrans, tokens, états, règles de
  rendu, contraste mesuré, questions ouvertes.
- [current.html](../design/ui/current.html) : les 60 écrans en 720×720, à ouvrir en `file://`.
- [kit/kit.css](../design/ui/kit/kit.css) : tokens et composants.
- [DECISIONS.md](../design/ui/DECISIONS.md) : retours des trois rounds, choix et rejets.
- [BRIEF.md](../design/ui/BRIEF.md) : usages, contraintes de départ.

Ce document ne répète pas la SPEC : il dit comment la passer en Slint.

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

## Règles de rendu sans GPU

- Le fond flouté et assombri est calculé une fois par morceau, hors du fil UI, puis affiché
  comme une image fixe. Jamais de flou recalculé pendant une animation.
- Seules des surfaces opaques bougent. Aucun panneau translucide en mouvement.
- Pas de zoom ni de rotation animés de la pochette.
- Animations permises : glissement de page entière, fondus courts, petites zones.
- Pochettes redimensionnées une fois aux tailles utilisées, puis mises en cache : le
  défilement ne fait que des copies opaques.

## États

Chargement (squelettes et indicateur, jamais d'écran vide), liste vide (icône, titre, action),
serveur injoignable (plein écran avec « Réessayer », ou bandeau si l'écran est déjà rempli),
réseau coupé (bandeau, contenu conservé), pochette absente, textes longs (deux lignes puis
points de suspension, jamais de défilement automatique permanent).

## Mode nuit

Fond #000, heure, date et prochain réveil seulement. Trois thèmes au choix : ambre #b8741a,
blanc atténué #8a8a8a, rouge sombre #a01818. Le capteur de luminosité bascule l'écran ; le
seuil et l'hystérésis sont à définir.

## Correspondance prévue SPEC vers Slint

| SPEC / kit.css | Slint (proposé) |
|---|---|
| tokens (`--touch` 88 px, corps 28, artiste 32, titre 36, horloge 200, `--gap` 24, rayon 20, couleurs) | un `global Theme` avec une propriété par token |
| `.row.m` 100 px, `.row.l` 120 px | composant `Row` avec une variante de hauteur |
| `.sw`, `.sel`, `.day`, `.btn` | `Switch`, `Select`, `DayPill`, `Button` |
| `.banner`, `.state`, `.spin`, `.skel` | `Banner`, `StateView`, `Spinner`, `Skeleton` |
| couverture, `.cover.none` | `Cover` avec un état « absente » |
| onde (D5-A), barre (D5-B) | `Waveform` et `ProgressBar`, choisis par réglage et par disponibilité des données |
| bandeau de volume (D6-A) | `VolumeBar` opaque, affiché par la molette |
| sprite SVG d'icônes | images SVG ou PNG embarquées, rendues aux tailles utilisées |
| écrans de current.html | un composant par écran, une pile de pages pour la navigation |

Police : Cantarell, embarquée dans le binaire. Avec le rendu logiciel, Slint pré-rend les
glyphes aux tailles utilisées par les fichiers `.slint` ; les tailles connues seulement à
l'exécution se déclarent à la compilation (voir la skill slint-ui).

## Vérifications à refaire en Slint

La maquette a été contrôlée en HTML : 60 écrans sans débordement, aucune cible sous 88 px,
aucun texte sous 28 px, libellés +30 % et anglais, contraste AA sur pochette blanche. Rien de
cela n'est prouvé pour le rendu Slint. Chaque tâche UI fournit des captures 720×720 rendues par
Slint pour ui-reviewer, et la fluidité se mesure sur la carte (SQ-2).

## Reste à faire

- Écrans non maquettés : sonnerie de secours sans serveur, suppression d'un réveil, choix du
  son ou de la station, choix de la langue, aperçu complet du thème (SQ-15, ui-designer).
- Touche Répéter ambre sur le thème de nuit rouge : garder ou teinter selon le thème.
- Source de la forme d'onde : plugin LMS ou analyse locale ; sinon barre simple.
- File d'attente et Réglages : montés avec les composants verrouillés, sans variantes.
