# Décisions

Pas de round de direction : le style est fixé par la référence du brief.

## Retour round 1 (copié tel quel)
```
## Retour Calaos Squeeze — round 1
- D1 (Lecture en cours sur un carré) : B
- D2 (Navigation entre horloge, lecture, file, parcourir) : C
- D3 (Horloge / veille) : B — L'heure doit etre en grand centré et pas aligné a gauche, pareil pour la date
- D4 (Parcourir) : C
```

## Retour round 2 (copié tel quel)
```
## Retour Calaos Squeeze — round 2
- D5 (Progression du titre) : A — A et si pas possible B en replie. On verra l'aspect technique plus tard
- D6 (Retour visuel du volume) : A
- D9 (Mode nuit) : Les 3 sont ok. Ca sera configurable.
- D10 (Police) : Le preview est le meme dans mon browser, j'ai 2x les meme polices remplacé par mon browser.
- Q1 (Favori en 3 touches depuis l'horloge) : c'est ok
```

## Verrouillé
- D0 Style : fond flouté tiré de la pochette, texte blanc, pictogrammes pleins, selon
  `ref/style-reference-800x480.png`. Raison : demandé par l'utilisateur.
- D0b Format : écran carré 720×720. Raison : choix de l'utilisateur.
- D1 B : pochette à gauche, textes à droite, textes centrés dans la colonne (R2). Raison : choix de l'utilisateur.
- D2 C : menu plein écran. Raison : choix de l'utilisateur (R1).
- D3 B : heure + deux cartes ; heure ET date en grand, centrées. Raison : demandé par l'utilisateur.
- D4 C : liste (niveau 1) puis grille de pochettes (niveau 2). Raison : choix de l'utilisateur (R1).
- D5 A : progression en forme d'onde. Repli B (barre simple avec curseur) si l'onde est
  techniquement impossible ; les deux états sont dans current.html. Raison : choix de l'utilisateur (R2).
- D6 A : retour du volume en bandeau opaque en bas. Raison : choix de l'utilisateur (R2).
- D9 : les 3 couleurs de nuit (ambre, blanc atténué, rouge sombre) sont livrées comme thèmes
  sélectionnables dans les réglages. Raison : « les 3 sont ok, ce sera configurable » (R2).

## Rejeté
- R1 (raison non précisée) : D1 A, D1 C, D2 A, D2 B, D3 A, D3 C, D4 A, D4 B.

## Retour round 3 (copié tel quel)
D10 : C ; D7 : B ; D8 : A ; Q1 : C

## Verrouillé (R3)
- D10-C Cantarell (police par défaut du kit). Raison non donnée.
- D7-B boutons ▲▼ avec appui long pour l'édition de l'heure ; jours en pastilles de 88 px. Raison non donnée.
- D8-A deux blocs empilés : Répéter ambre en haut, Arrêter blanc en bas. Raison non donnée.
- Q1-C rien de plus : lancer un favori prend 4 touches (menu, Parcourir, Favoris, radio). La contrainte
  « trois touches au plus » du brief est levée par l'humain.

## Rejeté (R3)
- D10 A Titillium Web, B Red Hat Display. D7 A roues, C pavé numérique. D8 B toucher/glisser, C deux disques.
- Q1 A carte Favoris sur l'horloge, B ligne Favoris dans le menu. Aucune raison donnée.

## Ouvert (final)
- Question restée sans réponse : la touche Répéter ambre (#f0a030) de D8-A quand le thème de nuit est le rouge
  sombre. Non tranché ; rendu gardé tel que maquetté, repris dans SPEC.md comme question ouverte.

## Correctifs après le final
- kit.css : `--shade` .5 vers .6 et `--fg-dim` .86 vers .92. Raison : AA sur pochette blanche (`.art-w`), pire cas.
  Mesure pixel par pixel (titre 36 / artiste 32 / dim 28) : avant 4,54 / 4,00 / 3,42 ; après 6,4 / 5,7 / 5,16.
  Colorée : dim 11,8 ; sombre : 17,4. Aucun choix verrouillé touché.
- current.html écran 3 : bannière « Pas de réseau » ramenée de 136 à 78 px (top 316), entre la date et les cartes
  (y 400) ; elles ne bougent pas. Mêmes bannières écrans 21 et 46 : en capture, rien d'utile n'est recouvert
  (écran 46 : mord sur la marge basse de la 3e ligne, texte intact).

## Points en trop
- Aucun.
