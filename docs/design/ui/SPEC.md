# SPEC — Calaos Squeeze (radio-réveil 720×720, client LMS/Lyrion)

Référence visuelle : `current.html` (60 écrans, ouvrable en `file://`), `kit/kit.css` (tokens et composants).
Écran carré 720×720 à l'échelle 1, tactile, sans GPU.

## 1. Décisions verrouillées
| Point | Choix | Raison |
|---|---|---|
| D0 | Style fond pochette floue, texte blanc | Cohérence avec la référence R2 |
| D0b | 720×720 | Écran cible |
| D1-B | Lecture : pochette à gauche, titre/artiste/album à droite, onde, 3 boutons | Pochette lisible sans zoom animé |
| D2-C | Menu plein écran (6 entrées) | Cibles 100 px, une seule surface opaque |
| D3-B | Horloge centrée, deux cartes (réveil, lecture) | Lisible de loin |
| D4-C | Parcourir : liste ou grille, bascule en en-tête | Les deux usages, un seul geste |
| D5-A | Onde de lecture (repli D5-B barre simple) | Onde précalculée ; barre si indisponible ou désactivée |
| D6-A | Volume : bandeau opaque en bas | Pas de panneau translucide mobile |
| D7-B | Édition réveil : ▲▼ heure/minute, appui long = défilement rapide, jours en pastilles 88 px | Pas de roue animée |
| D8-A | Sonnerie : Répéter (ambre) au-dessus, Arrêter (blanc) dessous | Gros blocs empilés, geste sûr à moitié réveillé |
| D9 | Trois thèmes de nuit sur #000 : ambre #b8741a, blanc atténué #8a8a8a, rouge sombre #a01818 | Choix au réglage, aperçu inclus |
| D10-C | Police Cantarell | Choix humain |
| Q1-C | Rien de plus à l'accueil | Voir contrainte ci-dessous |

Contrainte levée : le brief limitait à trois touches ; l'humain l'a levée. Q1-C laisse 4 touches (menu, Parcourir, Favoris, radio).

## 2. Écrans (sections de current.html)
- Horloge (10) : jour, sans réveil ni lecture, LMS injoignable, réseau coupé (bandeau), 3 nuits, nuit sans réveil, EN, +30 %.
- Lecture (14) : onde, repli barre, volume, pochette claire `.art-w`, sombre `.art-k`, textes longs, pochette absente, chargement, rien en lecture, LMS injoignable, réseau coupé, erreur en bandeau, EN.
- Menu (3), File d'attente (5), Parcourir (11), Réveils (9, dont édition D7-B), Réveil qui sonne (3), Réglages (6, dont choix du thème de nuit).
Navigation : menu depuis toute en-tête (`hdr-l`), retour `<` à gauche, action contextuelle à droite (`hdr-r`).

## 3. Kit et tokens (`kit/kit.css`)
- Cibles : `--touch` 88 px ; lignes `.row.m` 100 px, `.row.l` 120 px.
- Texte : corps 28 px, artiste 32 px, titre 36 px, horloge 200 px . Cantarell.
- Espacement `--gap` 24 px ; rayon 20 px.
- Fond : pochette floue, `--shade` .6, `--vignette` .55, `--base` #1a1214. Cartes `--card` rgba(0,0,0,.30) ou `--card-solid` #1f1618.
- Texte `--fg` #fff, `--fg-dim` blanc .92, `--line` blanc .18, `--disc` blanc .16.
- Composants : `.pl-*` (lecture), `.ck-*` et `.card` (horloge), `.row`, `.sw`/`.swt` (interrupteur), `.sel` (radio), `.day` (pastille jour), `.btn`, `.banner`, `.state`, `.spin`, `.skel`, `.ovl`, couvertures `.art-a..f`, `.art-w`, `.art-k`, `.art-none`/`.cover.none`.
- Icônes : sprite SVG plein `<use href="#i-...">`, dont stop, moon, plus, warn.

## 4. États et comportements
- Chargement : squelettes `.skel` + `.spin`, jamais d'écran vide. Vide : icône, titre, action (« Ajouter un réveil »). Erreur serveur : `.state` plein écran avec « Réessayer » ; sur un écran déjà rempli, bandeau opaque en bas. Réseau coupé : bandeau, contenu conservé.
- Textes longs : titre 2 lignes puis points de suspension ; jamais de défilement automatique permanent. Pochette absente : carré `.cover.none` avec note.
- Appui long ▲▼ : défilement rapide (indice affiché sous les jours).
- Sonnerie : fond noir, heure 200 px, Répéter ambre (durée et heure de reprise), Arrêter blanc.
- Nuit : #000, heure + date + prochain réveil seulement, couleur du thème choisi.

## 5. Règles de rendu sans GPU
- Flou de fond précalculé une fois par piste (image statique), jamais recalculé à l'animation.
- Aucun panneau translucide en mouvement ; seules des surfaces opaques glissent.
- Pas de zoom ni de rotation animés de la pochette.
- Permis : glissement de page entière, fondus courts, petites zones.
- Onde : repli D5-B (barre pleine) si les données manquent ou si le réglage est coupé.

## 6. Contraste mesuré (Chrome headless, pixel par pixel, pire pixel du rectangle de chaque texte)
Fond rendu sans texte, ratio WCAG avec le texte réel. Seuils : 4,5:1 texte normal, 3:1 grand texte (28 px et plus = grand).
| Pochette | Titre 36 | Artiste 32 | Album/dim 28 | Temps 28 |
|---|---|---|---|---|
| Blanche `.art-w` (pire cas), après correction | 6,4 | 5,7 | 5,16 | 8,0 |
| Blanche, avant correction (shade .5, dim .86) | 4,54 | 4,00 | 3,42 | non relevé |
| Sombre `.art-k` (avant correction) | >= 15 | >= 15 | >= 15 | >= 15 (20,6 en blanc plein) |
| Colorée `.art-a`, après correction | 14,4 | 13,7 | 11,8 | 15,6 |
Correction appliquée : `--shade` .5 vers .6 et `--fg-dim` .86 vers .92. Dim remesuré à .92 sur la pochette blanche : 5,16 (4,75 avec .86, valeur précédente). Sombre : 17,4 ; colorée : 11,8.
Non mesuré : texte sur les autres écrans (listes, grilles : fonds assombris de la même façon), thèmes de nuit (texte sur #000).

## 7. Vérifications
Faites : 60 écrans en 720×720 sans débordement ni cible sous 88 px ni texte sous 28 px (contrôle DOM headless) ; seule exception voulue, le clamp 2 lignes des textes longs ; libellés +30 % et EN sur les écrans principaux ; une capture regardée par section.
Non faites : rendu sur la cible Cortex-A7, polices Slint/LVGL réelles (Cantarell à embarquer), données LMS réelles, performance d'animation.

## 8. Questions ouvertes
1. Répéter ambre #f0a030 sur thème de nuit rouge sombre : non tranché, le rendu reste tel que maquetté (ambre vif sur la sonnerie quel que soit le thème). À décider : garder, ou teinter le bouton selon le thème.
2. Réveil quand LMS ou le réseau est injoignable à l'heure : son de repli local ? Non maquetté.
3. Suppression d'un réveil, choix du son ou de la station : non maquettés.
4. File d'attente et Réglages : montés avec les composants verrouillés, sans variantes.
5. Écrans Aperçu complet du thème et choix de langue : non maquettés.
6. Points supplémentaires listés dans DECISIONS.md.
