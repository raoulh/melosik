# Faire évoluer l'outillage

L'outillage du projet (`docs/rules/`, `bin/`, `.claude/`, `CLAUDE.md`, format des fiches) et
claude-config (agents et skills globaux, hooks) évoluent avec les tâches. Tout changement est
**proposé automatiquement** et **validé par l'humain** ; aucun agent ne contourne un manque.

## Comment un manque remonte
1. Un agent ne trouve pas l'outil, la règle ou la skill dont il a besoin, ou une règle le
   contredit : il remonte `[outillage]` dans POINTS REMONTÉS, sans script maison ni détour, et
   rend `blocked` s'il ne peut pas continuer.
2. Un hook refuse une action légitime : l'agent rend `blocked` avec le message du hook.
3. L'orchestrateur constate lui-même un manque (agent inadapté, étape répétée à la main,
   fiche trop grosse faute de règle de découpe…).

## Ce que fait l'orchestrateur
Il ajoute une entrée à `docs/PROPOSALS.md`, avant de passer à la suite :

```
## P-<n> — <titre court>                       état: proposée
- Dépôt : calaos-squeeze | claude-config
- Révélé par : <tâche>, <agent ou hook>, <date>
- Manque : <ce qui manque ou se contredit, 2 lignes>
- Proposition : <fichier(s) à créer ou modifier, contenu en 3-5 lignes>
- Impact : <tâches bloquées, risque, coût>
```

Puis il présente les propositions en attente à l'humain : immédiatement si une tâche est
bloquée, sinon à chaque jalon (merge, fin de série, reprise). Il ne modifie jamais lui-même
`docs/rules/`, `bin/`, `.claude/`, `CLAUDE.md` ni claude-config : le hook le refuse.

## Après la décision
- **Validée** : état `validée <date>` ; une fiche `docs/tasks/P-<n>.md` et une ligne dans le
  board ; implementer-light (ou implementer) dans `.wt/P-<n>-calaos-squeeze` (ou un worktree
  de claude-config) ; reviewer ; merge. État `appliquée <date> <sha>`.
- **Refusée** : état `refusée <date> : <raison>` ; la tâche bloquée est replanifiée autrement.
- Une tâche qui attend une proposition est `🧑` dans le board, avec le numéro P-<n>.

## Ce qui n'est pas une proposition
Une correction de fiche, du board, de REPRISE ou de DECISIONS : l'orchestrateur les écrit
lui-même, c'est son état.
