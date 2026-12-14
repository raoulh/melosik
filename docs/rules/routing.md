# Routage et push

## Où tourne une tâche
| Travail | Où |
|---|---|
| par défaut, et toutes les reviews | sous-agents locaux |
| build du SDK Luckfox, Buildroot, CAO, LMS de test | conteneurs Docker locaux, via `bin/` |
| essai sur la carte, écoute, mesure, impression | l'humain, sur protocole rendu par la tâche (état ⏸) |

Aucune machine distante pour l'instant. Si une carte devient accessible à distance (console
série, SSH), l'outil exact et ses limites s'ajoutent ici par une proposition (`rules/archi.md`).

## Matériel
- Les agents n'ont pas la carte. Une tâche qui la touche rend un protocole d'essai : commandes
  exactes, résultat attendu, ce qu'il faut renvoyer (log filtré, mesure, photo).
- Le retour de l'humain s'écrit dans `scratch/<ID>/essai.md` ; l'orchestrateur relance alors
  un nouvel agent avec ce fichier si des corrections sont nécessaires.

## Push et dépôt distant
- Pas encore de dépôt distant : les branches restent locales et se mergent en ff-only
  (`rules/merge.md`).
- Création du dépôt distant, premier push, et **tout push ensuite : jamais sans l'accord de
  l'humain**, sauf ce que `docs/DECISIONS.md` autorise explicitement.
- Une autorisation donnée pour un push ne vaut pas pour le suivant.
- Publication de la page concept (artifact) et toute commande de pièces : toujours avec
  l'accord de l'humain.
