---
id: SQ-2
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-2-chaine-build
base: main
depends: [SQ-1]
agent: implementer
complexity: high
review: [reviewer]
skills: [rust-app, docker-builds]
mutation: false
status: todo
---

# SQ-2 — Chaîne Rust portable : conteneur, workspace, bin/, couverture

## Contexte
Au départ, `bin/build` et `bin/test` ne traitent que `hw/`, c'est-à-dire le contrôle des plans
du boîtier. Toutes les tâches de code ont besoin d'une chaîne Rust qui compile pour l'hôte et
pour les cartes, et qui lance les tests et la couverture exigés par D-18. Rien ne doit être
installé sur l'hôte.

L'appli est portable (D-15). Cette chaîne utilise donc les cibles Rust standard, pas la chaîne
du SDK Luckfox. Le SDK et l'image Buildroot sont la tâche SQ-4.

À la mise en place du projet, l'humain a approuvé que cette tâche étende `bin/` à `src/`
(D-13). Le contrat de `bin/` reste l'entrée unique de la CI : la CI distante (SQ-23) ne fera
qu'appeler `bin/`.

## Contrat
- Contrat de `bin/` : `../../bin/README.md`. Il couvre build, test et verify, les codes de
  sortie, le log complet dans `scratch/logs/` et les erreurs filtrées à l'écran.
- Règles des conteneurs (`../rules/build.md`, section « Conteneurs ») :
  - toujours `-u uid:gid` ;
  - HOME et caches dans `scratch/cache/` ;
  - un label de tâche sur chaque conteneur ;
  - jamais de nettoyage par image.
- Crates, arborescence de `src/`, seuil de couverture et outils : ceux fixés par SQ-1
  (`../software/architecture.md`, `../../src/README.md`).
- Exigences : D-14 (Rust), D-15 (portable), D-18 (tests en CI) dans `../DECISIONS.md`.

## Travail attendu
1. Écrire une image de conteneur versionnée, avec son Dockerfile à l'emplacement fixé par
   SQ-1. Elle contient une chaîne Rust stable épinglée, les cibles aarch64 et armv7
   hard-float, leurs éditeurs de liens, et les outils de couverture, de mutants et de
   licences retenus par SQ-1.
2. Créer le workspace Cargo minimal dans `src/app/` avec un « hello » Slint : une fenêtre vide
   en rendu logiciel. Le backend se choisit au lancement : winit sur l'hôte, linuxkms sur la
   carte.
3. Étendre `bin/build`, `bin/test`, `bin/verify` et leur `lib/` à `src/` :
   - `bin/build` : build hôte x86_64, builds croisés aarch64 et armv7 hard-float ;
   - `bin/test` : format, lint sans avertissement, tests, couverture avec le seuil bloquant
     de SQ-1 ;
   - `bin/verify` : les mêmes étapes, plus le runner de mutants pour les fiches marquées
     `mutation: true` (SQ-6, SQ-20).

   La cible se choisit par chemin ou par option. Documenter ce choix dans `bin/README.md`.
4. Placer les caches (registre cargo, dossiers `target`) dans `scratch/cache/`, pour qu'un
   second build soit incrémental.
5. Remplir deux sections de `../rules/build.md` :
   - « Où » : l'environnement de chaque cible ;
   - « Parallélisme » : hôte de 64 cœurs, `-j` par défaut, nombre de builds lourds lancés en
     même temps.
6. Relever la libc de l'image Luckfox d'origine, uClibc ou glibc, et noter dans
   `../software/systeme.md` ce qu'elle implique pour la validation sur carte.

## Hors périmètre
- Le SDK Luckfox, sa chaîne et l'image Buildroot (SQ-4).
- La CI distante et son workflow (SQ-23).
- La Lyra : la chaîne est déjà portable, rien de plus à prévoir.

## Critères de fin
- `bin/build .wt/SQ-2-calaos-squeeze` produit trois binaires : x86_64, aarch64 et armv7. Pour
  l'armv7, `file` indique ARM EABI5 hard-float. Un second appel sans changement ne recompile
  rien.
- `bin/test .wt/SQ-2-calaos-squeeze` lance le format, le lint, les tests et la couverture de
  `src/`, et les contrôles de `hw/`.
- `bin/verify` produit un `summary.md` dont les lignes couverture et mutants sont remplies.
- Aucun fichier root dans le worktree après le build, et rien d'installé sur l'hôte.
- Validation sur carte, par l'humain (état ⏸ au board après la PR). Le binaire armv7, copié
  sur la Pico Ultra W, démarre et affiche une fenêtre vide. Le protocole est écrit dans la PR :
  copie par scp ou adb, commande, résultat attendu.

  À vérifier : si l'image d'origine est en uClibc, un binaire glibc n'y démarre pas. La
  validation se fait alors avec un binaire statique musl, s'il peut se passer des
  bibliothèques du backend linuxkms, ou elle attend l'image de SQ-4. La PR dit lequel.

## Tests attendus
- Un test unitaire trivial dans `src/`, pour prouver le câblage.
- Tests du contrat de `bin/`, lancés dans un répertoire temporaire du scratch :
  - un build cassé sort avec le code 2 ;
  - un avertissement de lint rend `bin/test` rouge ;
  - une couverture sous le seuil rend `bin/test` rouge.
- Commande : `bin/test .wt/SQ-2-calaos-squeeze`.

## Références
- `../software/architecture.md`, `../software/systeme.md`, `../../src/README.md`
- `../../bin/README.md`, `../rules/build.md`
- Slint, backends et rendus :
  https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- Wiki de la Pico Ultra : https://wiki.luckfox.com/Luckfox-Pico-Ultra/
- Skills `rust-app` et `docker-builds`
