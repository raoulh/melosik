# Merge

## Conditions (toutes)
1. Review close : APPROVE de chaque relecteur demandé par la fiche, ou points bloquants corrigés
   et revus.
2. `bin/verify` vert sur le **SHA final** (après le dernier rebase). Un rebase qui change le
   SHA impose un nouveau verify.
3. Tâche qui touche la carte : protocole d'essai exécuté par l'humain et résultat conforme,
   ou accord écrit de l'humain pour merger avant l'essai.
4. Plus tard, avec un dépôt distant : CI verte (`rtk proxy gh pr checks <n>`) et `mergeable`.

## Modes
| Cas | Mode | Qui |
|---|---|---|
| sans dépôt distant (actuel) | rebase sur `main` + `git merge --ff-only` | agent merger, puis l'orchestrateur vérifie |
| avec dépôt distant | `gh pr merge <n> --squash --delete-branch` | l'orchestrateur, en commande seule, après accord de l'humain pour le push |

Avec plusieurs branches prêtes, chacune est rebasée juste avant son merge. **Jamais de branche
partant d'une autre branche non mergée** : une tâche démarre après le merge de ses dépendances.

## Conflits connus
- `docs/concept/index.html`, blocs `<!-- plan-a:… -->` : ne pas résoudre à la main. Garder la
  version de `main`, puis relancer `python3 hw/boitier-a/plan.py` sur la branche rebasée et
  commiter le résultat.
- `docs/BOARD.md`, `docs/REPRISE.md`, `docs/DECISIONS.md` : écrits par l'orchestrateur seul ;
  une branche de tâche n'y touche pas.
- `docs/hardware/nomenclature.md` et le budget de la page : une seule tâche matérielle à la
  fois les modifie (dépendance dans le board).
- Une fenêtre de merge à la fois : ne pas commiter sur `main` pendant qu'un merger rebase.

## Après le merge
1. Vérifier que `main` contient le SHA attendu (`git log --oneline -1 main`).
2. `git worktree remove .wt/<ID>-calaos-squeeze`, puis `git worktree prune`, puis
   suppression de la branche par le merger.
3. Ligne du board retirée, fiche déplacée dans `docs/archive/tasks/`, une ligne dans
   `docs/DECISIONS.md` si le merge a tranché quelque chose, `docs/REPRISE.md` à jour au jalon.
