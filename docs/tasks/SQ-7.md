---
id: SQ-7
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-7-ui-horloge-lecture
base: main
depends: [SQ-3, SQ-6, SQ-22]
agent: implementer
complexity: high
review: [reviewer, ui-reviewer]
skills: [slint-ui, rust-app]
mutation: false
status: todo
---

# SQ-7 — UI : Horloge et Lecture en cours

## Contexte
Cette tâche écrit les premiers écrans réels : l'Horloge et la Lecture en cours, conformes à
la SPEC, et le bandeau de volume. Ils sont branchés sur le client LMS (SQ-6). Les 60 écrans
de la maquette sont dans `current.html`. Le banc SQ-3 a montré ce que le rendu logiciel
permet sur la carte, et quelle stratégie de polices tient une échelle calculée.

L'UI doit s'adapter à la taille de l'écran (D-16). Le 720×720 est la seule disposition
maquettée. Cette tâche pose donc l'échelle des tokens, le choix de la disposition et un
repli, pour que la disposition en bandeau du boîtier B s'ajoute plus tard sans toucher aux
modèles.

## Contrat
Extraits de `../design/ui/SPEC.md` (complet : sections 1 à 5).

Décisions :

- D3-B Horloge : heure et date en grand, centrées, et deux cartes (prochain réveil, lecture
  en cours).
- D1-B Lecture : pochette à gauche, titre, artiste et album à droite, progression,
  trois boutons.
- D5 Progression : onde (D5-A), avec repli sur une barre simple (D5-B). La source de l'onde
  n'est pas tranchée. Donc D5-B d'abord, et D5-A seulement si des données d'onde sont
  disponibles.
- D6-A Volume : bandeau opaque en bas.

Tokens, pour le 720×720 :

- cibles tactiles de 88 px ;
- texte : corps 28 px, artiste 32 px, titre 36 px, horloge 200 px, police Cantarell ;
- fond : pochette floutée et assombrie, précalculée.

États :

- chargement, avec des squelettes ;
- rien en lecture ;
- pochette absente ;
- LMS injoignable, en plein écran ;
- réseau coupé, en bandeau ;
- textes longs : deux lignes, puis points de suspension.

Adaptation : `../software/architecture.md`, section « UI adaptable (D-16) ». Les tokens
sont multipliés par l'échelle ; la disposition se choisit au rapport largeur/hauteur.

Écrans de référence : sections Horloge et Lecture de `../design/ui/current.html`. Tokens :
`../design/ui/kit/kit.css`.

## Travail attendu
1. Traduire les tokens et les composants du kit en Slint, dans un seul fichier de thème. Les
   tokens y sont multipliés par l'échelle calculée au lancement (règle fixée par SQ-1). Aucune
   taille en pixels hors du thème.
2. Sélection de la disposition au rapport largeur/hauteur : la carrée de la SPEC est
   implémentée ; tout autre format retombe sur la carrée centrée. Sur un bureau, un
   redimensionnement de fenêtre rechoisit la disposition. Les modèles ne connaissent pas la
   taille.
3. Écran Horloge et ses états : jour, sans réveil ni lecture, LMS injoignable, réseau coupé.
4. Écran Lecture et ses états de la SPEC. Les textes sont extraits pour la traduction, en
   français et en anglais.
5. Navigation entre Horloge et Lecture par glissement de page entière. L'en-tête donne accès
   au menu ; l'écran du menu reste vide dans cette tâche.
6. Fond : flou et assombrissement calculés une fois par piste hors du fil UI, puis affichés
   comme une image fixe.
7. Bandeau de volume : il apparaît quand le volume change, dans LMS ou par une commande
   locale, puis disparaît après un délai. Les commandes locales arrivent comme événements
   de `squeeze-hal` (SQ-22) : clavier sur un bureau, evdev ou GPIO sur la carte selon la
   config.
8. Backend choisi au lancement (config ou `SLINT_BACKEND`) : winit sur un bureau, linuxkms
   sur la carte. Le même binaire tourne sur les deux.
9. Mode capture : rendre un état donné en PNG, à une taille donnée, hors écran, avec des
   données simulées, pour ui-reviewer et la CI. Si le contrat de `bin/` ne prévoit pas où
   déposer ces captures, le remonter en `[outillage]`, avec une proposition dans
   `docs/PROPOSALS.md`.

## Hors périmètre
- Menu, Parcourir, File d'attente, Réveils, Réglages.
- Mode nuit et écran du réveil qui sonne.
- La disposition en bandeau (1280×400) : maquette d'abord, puis sa propre tâche.
- Les adaptateurs d'entrée et la config des commandes (SQ-22, SQ-17).

## Critères de fin
- `bin/build` compile pour l'hôte, aarch64 et armv7 hard-float ; `bin/test` est vert, et la
  couverture atteint le seuil fixé par SQ-1.
- Captures de chaque état listé, rendues par `bin/test` :
  - 720×720 : ui-reviewer les compare à `current.html` ;
  - 480×480 et 1080×1080 : aucun texte ni composant ne déborde ;
  - 1280×400 et 800×480 : l'appli démarre sur le repli centré, sans plantage.
- Aucune cible sous 88 px et aucun texte sous 28 px à l'échelle 1, sauf le clamp volontaire
  des textes longs. Aux autres échelles, les mêmes tokens multipliés. Le contrôle est
  automatique sur l'arbre de composants si Slint le permet, sinon sur les captures.
- Aucune taille en pixels dans les `.slint` hors du fichier de thème : contrôle automatique
  dans `bin/test`.
- Validation sur carte, par l'humain (état « en attente » au board). Avec un LMS réel, le
  protocole vérifie :
  - lecture d'un album et affichage des pochettes ;
  - volume, depuis LMS et depuis la molette ;
  - coupure du serveur, puis retour ;
  - relevé des images par seconde du glissement.

## Tests attendus
- Tests de la logique de vue : à partir d'un état du client LMS, les bonnes propriétés sont
  affichées.
- Calcul de l'échelle et choix de la disposition pour les cinq tailles ci-dessus.
- Un rendu hors écran par état et par taille, sans erreur.
- Bandeau de volume déclenché par un faux événement de `squeeze-hal`.
- Commande : `bin/test .wt/SQ-7-calaos-squeeze`.

## Références
- `../design/ui/SPEC.md`, `../design/ui/current.html`, `../design/ui/kit/kit.css`,
  `../design/ui/DECISIONS.md`
- `../software/ui.md` (avec les mesures de SQ-3), `../software/architecture.md`,
  `../DECISIONS.md` (D-16)
- Skills `slint-ui`, `rust-app`
