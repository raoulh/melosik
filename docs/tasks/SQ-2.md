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
skills: [luckfox-bsp, docker-builds]
mutation: false
status: todo
---

# SQ-2 — Chaîne de build du logiciel

## Contexte
Au départ, `bin/build` et `bin/test` ne traitent que `hw/`, c'est-à-dire le contrôle des plans
du boîtier. Toutes les tâches de code ont besoin de deux choses : une compilation croisée pour
la Pico Ultra W (RV1106G3, Cortex-A7, armhf) et des tests sur l'hôte. Rien ne doit être
installé sur l'hôte.

À la mise en place du projet, l'humain a approuvé que cette tâche étende `bin/` à `src/`. La
Lyra (RK3506B) viendra plus tard avec son propre SDK : la chaîne doit pouvoir accueillir une
deuxième cible sans être réécrite.

## Contrat
- Contrat de `bin/` : `../../bin/README.md`. Il couvre build, test et verify, les codes de
  sortie, le log complet dans `scratch/logs/` et les erreurs filtrées à l'écran.
- Règles des conteneurs (`../rules/build.md`, section « Conteneurs ») :
  - toujours `-u uid:gid` ;
  - HOME et caches dans `scratch/cache/` ;
  - un label de tâche sur chaque conteneur ;
  - jamais de nettoyage par image.
- Langage et arborescence de `src/` : ceux fixés par SQ-1 (`../software/architecture.md`,
  `../../src/README.md`).

## Travail attendu
1. Écrire une image de conteneur versionnée, avec son Dockerfile à l'emplacement fixé par
   SQ-1. Elle contient :
   - le SDK Luckfox RV1106, épinglé à un commit ;
   - sa chaîne armhf ;
   - la chaîne du langage retenu : Rust avec la cible correspondante, ou C++ avec CMake.

   Identifier la libc de la chaîne (uClibc ou glibc) et noter dans `../software/systeme.md`
   ce qu'elle implique.
2. Écrire dans `src/` un « hello » minimal : une appli Slint vide qui ouvre une fenêtre
   720×720 en rendu logiciel. Il compile pour l'hôte et pour armhf.
3. Étendre `bin/build`, `bin/test` et leur `lib/` à `src/` : build hôte, build croisé, tests
   unitaires sur l'hôte. Le dépôt est unique, donc la cible se choisit par chemin ou par
   option. Documenter ce choix dans `bin/README.md`.
4. Placer les caches (registre cargo ou ccache, SDK extrait) dans `scratch/cache/`, pour
   qu'un second build soit incrémental.
5. Remplir deux sections de `../rules/build.md` :
   - « Où » : l'environnement de chaque cible ;
   - « Parallélisme » : hôte de 64 cœurs, `-j` par défaut, nombre de builds lourds lancés en
     même temps.

## Hors périmètre
- L'image système Buildroot complète (SQ-4). Ici, seulement de quoi compiler l'appli.
- `bin/verify` au-delà du build et des tests (couverture, mutants, captures). Si c'est
  nécessaire, l'ajouter par une proposition dans `docs/PROPOSALS.md`.
- La Lyra : un point d'extension documenté suffit.

## Critères de fin
- `bin/build .wt/SQ-2-calaos-squeeze` produit un binaire pour l'hôte et un binaire armhf.
  Pour l'armhf, `file` indique ARM EABI5 hard-float. Un second appel sans changement ne
  recompile rien.
- `bin/test .wt/SQ-2-calaos-squeeze` lance les tests hôte de `src/` et les contrôles de
  `hw/`.
- Aucun fichier root dans le worktree après le build, et rien d'installé sur l'hôte.
- Validation sur carte, par l'humain (état « en attente » au board après la PR) : le binaire armhf, copié sur la
  Pico Ultra W avec l'image Luckfox d'origine, démarre et affiche une fenêtre vide. Le
  protocole est écrit dans la PR : copie par scp ou adb, commande, résultat attendu.

## Tests attendus
- Un test unitaire trivial sur l'hôte dans `src/`, pour prouver le câblage.
- Un test du contrat de `bin/` : un build cassé, lancé dans un répertoire temporaire du
  scratch, sort avec le code 2.
- Commande : `bin/test .wt/SQ-2-calaos-squeeze`.

## Références
- `../software/systeme.md`, `../software/architecture.md`, `../../src/README.md`
- `../../bin/README.md`, `../rules/build.md`
- SDK Luckfox Pico : https://github.com/LuckfoxTECH/luckfox-pico
- Wiki de la Pico Ultra : https://wiki.luckfox.com/Luckfox-Pico-Ultra/
- Skills `luckfox-bsp` et `docker-builds`
