# Contrat de bin/

| Commande | Contrat |
|---|---|
| `bin/build <worktree> [-jN]` | build de `src/` en conteneur ; log complet dans `scratch/logs/` ; à l'écran : erreurs filtrées (60 lignes max) et chemin du log ; code de sortie conservé (2 = build cassé, 3 = rien à faire en local) |
| `bin/test <worktree> [test…]` | tous les tests, ou ceux nommés ; même affichage, plus le résumé |
| `bin/verify <worktree>` | build et tests sur le SHA commité ; `scratch/verify/calaos-squeeze-<sha>/summary.md` d'une page ; ne refait rien si ce SHA est déjà vérifié ; refuse un arbre avec des modifications non commitées |

Codes de sortie : 0 ok, 1 tests en échec, 2 build cassé ou usage, 3 rien à faire en local.

## Tests actuels (`bin/lib/tests.sh`)

| Test | Vérifie |
|---|---|
| `hw_plan` | `hw/boitier-a/plan.py --check` : jeux du boîtier A ≥ 1 mm, planches de la page à jour |
| `docs_links` | liens relatifs des `.md` de la racine, `docs/`, `hw/`, `src/`, `bin/` (sauf archives) |
| `docs_html` | balises ouvrantes et fermantes de `docs/concept/index.html` |

## À venir

- `src/build.sh` et ses tests, avec la chaîne de build du SDK Luckfox en conteneur (SQ-2).
  `bin/build` l'appelle dès qu'il existe.
- Mutants (`docs/tasks/<ID>.mut.json`) : runner à ajouter avec le premier code testable.

Conteneurs : `-u $(id -u):$(id -g)`, HOME et caches partagés dans `scratch/cache/`, label
`calaos-squeeze.task=<worktree>`. Nettoyage par label, jamais par image.
