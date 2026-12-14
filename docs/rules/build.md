# Build, tests, vérification

## Commandes
| Commande | Qui | Quoi |
|---|---|---|
| `bin/build <worktree> [-jN]` | agents | build, erreurs filtrées, log complet dans `scratch/logs/` |
| `bin/test <worktree> [test…]` | agents | tests (tous, ou ceux nommés) |
| `bin/verify <worktree>` | orchestrateur, en arrière-plan | build + tests (+ mutants quand le runner existera) ; `scratch/verify/calaos-squeeze-<sha>/summary.md` ; rien n'est refait si le SHA est déjà vérifié |

Un sous-agent lance bin/build et bin/test au premier plan, en un seul appel (timeout jusqu'à
600000). Un build qui dépasse le timeout de l'outil ne se relance pas : `STATUS: waiting` avec
le nom du conteneur.

## Où
| Partie | Environnement |
|---|---|
| `hw/`, contrôles de doc | `python3` de l'hôte, bibliothèque standard seulement |
| `src/` (application, système) | conteneur du SDK Luckfox, à créer par SQ-2 |
| CAO, simulation acoustique | conteneur, à créer par la tâche qui en a besoin |
| LMS de test | conteneur, à créer par SQ-6 |

Rien ne s'installe sur l'hôte sans l'humain. Exception : `python3` et `shellcheck`, déjà présents.

## Parallélisme
Hôte : 64 cœurs, 62 Go de RAM. `-j16` par défaut ; au plus deux builds Buildroot ou SDK
simultanés (chacun prend plusieurs Go de disque et de RAM). Aucune mesure d'horloge murale
n'est valide sous charge : compter des événements (trames rendues, échantillons) plutôt que
des millisecondes quand un test mesure une performance sur l'hôte.

## Conteneurs
- Toujours `-u $(id -u):$(id -g)` : aucun fichier root dans les worktrees.
- HOME et caches (ccache, téléchargements Buildroot) partagés dans `scratch/cache/`.
- Chaque conteneur porte le label `calaos-squeeze.task=<worktree>` ; nettoyage par label ou par
  montage du worktree, **jamais par image** : l'image est partagée.

## Fichiers
- Un agent ne supprime que le chemin exact qu'il a créé, jamais un dossier parent.
- Le scratchpad de session est commun à tous les agents : ce qui doit survivre va dans le
  worktree ou le scratch de la tâche.
- Pas d'arbre de build dans un tmpfs.
- Commits par chemins explicites, jamais `git add -A` ni `.`.
- `git stash` interdit : il est partagé entre les worktrees.
