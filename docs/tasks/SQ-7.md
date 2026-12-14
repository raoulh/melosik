---
id: SQ-7
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-7-ui-horloge-lecture
base: main
depends: [SQ-3, SQ-6]
agent: implementer
complexity: high
review: [reviewer, ui-reviewer]
skills: [slint-ui]
mutation: false
status: todo
---

# SQ-7 — UI : Horloge et Lecture en cours

## Contexte
Cette tâche écrit les premiers écrans réels : l'Horloge et la Lecture en cours, conformes à
la SPEC, et le bandeau de volume. Ils sont branchés sur le client LMS (SQ-6). Les 60 écrans
de la maquette sont dans `current.html`. Le banc SQ-3 a montré ce que le rendu logiciel
permet sur la carte.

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

Tokens :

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

Écrans de référence : sections Horloge et Lecture de `../design/ui/current.html`. Tokens :
`../design/ui/kit/kit.css`.

## Travail attendu
1. Traduire les tokens et les composants du kit en Slint, dans un seul fichier de thème.
2. Écran Horloge et ses états : jour, sans réveil ni lecture, LMS injoignable, réseau coupé.
3. Écran Lecture et ses états de la SPEC. Les textes sont extraits pour la traduction, en
   français et en anglais.
4. Navigation entre Horloge et Lecture par glissement de page entière. L'en-tête donne accès
   au menu ; l'écran du menu reste vide dans cette tâche.
5. Fond : flou et assombrissement calculés une fois par piste hors du fil UI, puis affichés
   comme une image fixe.
6. Bandeau de volume : il apparaît quand le volume change, dans LMS ou par une entrée locale,
   puis disparaît après un délai. L'entrée locale est abstraite : clavier sur l'hôte, evdev
   sur la carte quand le DT des commandes existera.
7. Mode capture : rendre un état donné en PNG 720×720, hors écran, avec des données
   simulées, pour ui-reviewer. Si le contrat de `bin/` ne prévoit pas de lancer ces
   captures, le remonter en `[outillage]`, avec une proposition dans `docs/PROPOSALS.md`.

## Hors périmètre
- Menu, Parcourir, File d'attente, Réveils, Réglages.
- Mode nuit et écran du réveil qui sonne.
- DT des commandes physiques.

## Critères de fin
- `bin/build` compile pour l'hôte et pour armhf, et `bin/test` est vert.
- Il existe une capture 720×720 de chaque état listé. ui-reviewer les compare à
  `current.html`.
- Aucune cible sous 88 px et aucun texte sous 28 px, sauf le clamp volontaire des textes
  longs. Le contrôle est automatique sur l'arbre de composants si Slint le permet, sinon sur
  les captures.
- Validation sur carte, par l'humain (état « en attente » au board). Avec un LMS réel, le protocole vérifie :
  - lecture d'un album et affichage des pochettes ;
  - volume ;
  - coupure du serveur, puis retour ;
  - relevé des images par seconde du glissement.

## Tests attendus
- Tests de la logique de vue : à partir d'un état du client LMS, les bonnes propriétés sont
  affichées.
- Un rendu hors écran par état, sans erreur.
- Commande : `bin/test .wt/SQ-7-calaos-squeeze`.

## Références
- `../design/ui/SPEC.md`, `../design/ui/current.html`, `../design/ui/kit/kit.css`,
  `../design/ui/DECISIONS.md`
- `../software/ui.md` (avec les mesures de SQ-3), `../software/architecture.md`
- Skill `slint-ui`
