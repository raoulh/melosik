# Melosik

Radio-réveil réseau libre, successeur de la Squeezebox Radio : une appli Rust qui est à la fois
lecteur et contrôleur Lyrion Music Server (LMS), en remplacement de squeezelite et de Jive ;
écran tactile 720×720, vrai haut-parleur, batterie de secours pour le réveil, boîtier imprimé
en 3D, modules du commerce. Prototype en cours : boîtier A sur Luckfox Pico Ultra W.

Index de la doc : [docs/README.md](docs/README.md). Page de présentation :
[docs/concept/index.html](docs/concept/index.html).

## Où est quoi

| Chemin | Contenu |
|---|---|
| `docs/BOARD.md` | tâches actives ou à faire, une ligne chacune |
| `docs/tasks/<ID>.md` | fiches de tâches (format : `docs/rules/tasks.md`) |
| `docs/REPRISE.md` | état courant, réinjecté au démarrage des sessions |
| `docs/DECISIONS.md` | décisions du projet, datées, avec leur raison |
| `docs/rules/` | règles de travail : tâches, review, merge, build, routage, évolution |
| `docs/hardware/` | matériel : cartes, audio, alimentation, boîtier, commandes, nomenclature |
| `docs/software/` | logiciel : architecture, UI, LMS, audio, système, réveil |
| `docs/design/ui/` | maquettes UI validées, SPEC de passation |
| `docs/concept/` | page concept (publiée en artifact), captures |
| `hw/` | projet matériel : générateur de plans, CAO, acoustique |
| `src/` | code : `app/` (workspace Rust portable : lecteur, contrôleur, UI, réveil) et `system/` (Buildroot, DT, RAUC, config de la carte) |
| `bin/` | `build`, `test`, `verify` (contrat : `bin/README.md`) |
| `logo/` | logo du projet (SVG source, PNG, favicon) |
| `scratch/`, `.wt/` | ignorés par git : fichiers de tâche, logs, verify ; worktrees des tâches |

## Travailler sur une tâche

- Session de pilotage : `claude --agent orchestrator` depuis la racine. Elle lit le board et
  délègue à des agents typés ; elle n'écrit ni code ni doc technique.
- Une tâche = une fiche, une branche `sq-<n>-<mot>`, un worktree `.wt/SQ-<n>-melosik`
  partant de `main`. Jamais de branche partant d'une branche non mergée.
- Agents de projet : `hw-designer` (matériel), `hw-reviewer` (relecture matériel). Skills de
  projet : `rust-app`, `slint-ui`, `lms-client`, `luckfox-bsp`, `enclosure-cad`.
- Tests : `bin/test <worktree>` ; vérification complète : `bin/verify <worktree>`
  (orchestrateur seulement).

## Dépôt

| Dépôt | Rôle | Langage | Build / test | Branche | Distant |
|---|---|---|---|---|---|
| melosik | tout le projet | Rust (`src/app/`), Python (`hw/`), Buildroot | `bin/build`, `bin/test` | `main` | `origin` : github.com/raoulh/melosik |

Contrats qui font foi :
- UI : [docs/design/ui/SPEC.md](docs/design/ui/SPEC.md) et `docs/design/ui/current.html`.
- Cotes du boîtier A : `hw/boitier-a/plan.py` (les planches de la page en sont générées) et
  [docs/hardware/boitier-a.md](docs/hardware/boitier-a.md).
- Architecture logicielle : [docs/software/architecture.md](docs/software/architecture.md).
  Les exigences D-14 à D-18 sont décidées ; la structure reste proposée tant que SQ-1 n'est
  pas mergée.

## Règles

- Docs et pages en français. Code, commentaires de code et messages de commit en anglais,
  sauf les générateurs de doc de `hw/`, en français comme la page qu'ils écrivent.
- Commentaires : le pourquoi et les pièges seulement, 1 à 3 lignes ; ni ticket, ni historique.
- Les décisions d'architecture vont dans `docs/`, pas dans le code.
- Matériel : chaque cote et chaque prix porte sa source (fiche, modèle 3D, page vendeur datée).
  Une cote non publiée n'est jamais devinée : elle est marquée « à mesurer ».
- Boîtier : jeu d'au moins 1 mm entre deux pièces ; `bin/test` le vérifie par
  `hw/boitier-a/plan.py --check`.
- `docs/concept/index.html` : les blocs `<!-- plan-a:… -->` sont générés par plan.py, ne pas
  les éditer à la main. La page est publiée en artifact ; la republier seulement à la demande
  de l'humain.
- Les agents n'ont pas accès au matériel. Ce qui ne se prouve pas par un build ou un test hôte
  est livré avec un protocole de validation sur carte, exécuté par l'humain.
- Rien ne s'installe sur l'hôte : chaîne Rust, SDK Luckfox, Buildroot, CAO et LMS de test
  tournent en conteneur Docker.
- Push et achats : jamais sans l'accord de l'humain.
- Licence GPL-3.0-or-later (D-21) : une dépendance nouvelle doit lui être compatible.

Appli (`src/app/`, décisions D-14 à D-18) :
- Elle tourne sur tout Linux. Aucun chemin de périphérique, numéro de GPIO, nom de carte son
  ni code propre à Rockchip : tout vient de la config ou des options de lancement. Le
  spécifique à la carte vit dans `src/system/`.
- UI : aucune dimension en pixels hors des tokens du thème. Les modèles ignorent la taille de
  l'écran, seules les dispositions la connaissent.
- Elle est lecteur et contrôleur LMS. squeezelite ne sert que de référence dans les tests.
- Tout code est testé en CI, avec une couverture bloquante. Le matériel passe par des
  adaptateurs minces derrière des traits, avec un faux pour les tests.

## Checklists de review

Matériel (hw-reviewer) :
- chaque cote nouvelle ou changée a une source ; les jeux de plan.py restent ≥ 1 mm ;
- nomenclature, plans, page concept et `docs/hardware/` disent la même chose ;
- bilan de puissance : rails 5 V et 9 à 12,6 V, courant crête de l'ampli, autonomie ;
- pièce imprimable : porte-à-faux, épaisseurs, accès des vis, ordre de montage.

Logiciel embarqué (embedded-reviewer, reviewer) :
- un seul cœur Cortex-A7 sur RV1106 : rien de bloquant sur le fil de l'UI, pas d'attente active ;
- le fil audio n'attend jamais le réseau ni l'UI ; un sous-débit se signale et se rattrape ;
- rien de propre à la carte en dur : le diff passe-t-il sur un bureau avec la config d'exemple ?
- chaque nouvel écran ou composant a ses captures à plusieurs tailles ;
- le code nouveau est couvert ; toute exclusion de couverture a sa raison ;
- 256 Mo de RAM : pochettes redimensionnées et mises en cache, pas de copie pleine image par trame ;
- rootfs en lecture seule : écritures seulement dans la partition data ;
- le réveil local sonne même sans réseau, sans LMS et sur batterie ;
- coupure secteur ou batterie vide : aucun état corrompu au redémarrage.
