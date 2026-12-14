# Tâches : format des fiches et découpage

## Où vivent les fiches

- `docs/BOARD.md` : une ligne par tâche active ou à faire, moins de 20 Ko. Une tâche terminée
  sort du board et sa fiche part dans `docs/archive/tasks/`.
- `docs/tasks/<ID>.md` : la fiche, autonome, 2 à 3 pages maximum. ID `SQ-<n>`, ou `P-<n>` pour
  une évolution de l'outillage (`rules/archi.md`).
- `docs/tasks/<ID>.mut.json` : les mutants, uniquement si `mutation: true`.
- `scratch/<ID>/` : fichiers temporaires de la tâche (pack de review, diff, review, notes).
  Jamais versionné.
- Worktree : `.wt/<ID>-calaos-squeeze`, branche `sq-<n>-<mot>`, partant de `main`.

## Ligne de board

```
| ID | Tâche | Branche / PR | Dépend de | Agent (modèle) | Review | État | Prochaine action |
```

États : `📋` à faire · `🔨` en cours · `⏳` verify en cours · `👀` en review ·
`🔧` corrections · `✅` mergé (la ligne sort du board) · `🧑` needs-human · `💤` reporté ·
`⏸` en attente d'un événement externe (essai sur carte, pièces reçues).

## Fiche `tasks/<ID>.md`

```markdown
---
id: SQ-1
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-1-<mot>
base: main
depends: []
agent: implementer            # implementer | implementer-light | hw-designer | ui-designer | humain
model: opus                   # seulement si différent du modèle par défaut de l'agent
complexity: high              # low | medium | high
review: [reviewer]            # + embedded-reviewer, ui-reviewer, security-auditor, hw-reviewer
skills: [luckfox-bsp]
mutation: false
status: todo
---

# <ID> — <titre>

## Contexte
Pourquoi cette tâche, en 5 à 10 lignes. Pas d'historique.

## Contrat
L'extrait exact de la spec ou de la doc nécessaire, avec un lien vers la section complète
(`docs/software/lms.md#…`, `docs/design/ui/SPEC.md`). Jamais la copie intégrale.

## Travail attendu
Liste numérotée, fichiers ou modules concernés.

## Hors périmètre
Ce que l'agent ne touche pas, même s'il le voit.

## Critères de fin
Vérifiables : tests nommés, comportement observable, doc mise à jour. Si la tâche touche la
carte : d'abord ce que l'agent prouve (build, tests hôte), puis le protocole d'essai sur carte
que l'humain exécute (la tâche passe en ⏸ jusqu'à son retour).

## Tests attendus
Les tests à écrire, et la commande `bin/test` qui les lance.

## Invariants à protéger        (si mutation: true)
Les propriétés tirées de la spec qu'un mutant doit casser. L'implementer ne les traduit
pas en mutants : c'est le rôle de test-engineer ou de reviewer, après l'implémentation.

## Références
Liens vers les sections complètes de docs/, hw/ et src/.
```

## Mutants `tasks/<ID>.mut.json`

Écrit par test-engineer ou reviewer, jamais par l'implementer. Exécuté par `bin/verify` dès
que son runner existe (voir `bin/README.md`).

```json
{
  "task": "SQ-6",
  "repo": "calaos-squeeze",
  "mutants": [
    {
      "id": "M01",
      "file": "src/app/lms/cometd.rs",
      "old": "if attempt < MAX_BACKOFF {",
      "new": "if false {",
      "why": "la reconnexion Cometd reprend après une coupure du serveur",
      "expect": ["cometd_reconnect"]
    }
  ]
}
```

- `old` doit apparaître exactement une fois dans `file`, sinon le mutant est en erreur
  (« mutant introuvable », rouge dans summary.md). Il n'est jamais ignoré.
- `expect` : les tests lancés pour ce mutant ; il est tué si au moins un échoue.

## Taille

Une tâche demande au plus 100 tours d'agent environ. Au-delà, il faut la découper. Un agent
qui rend `blocked` parce que la tâche est trop grosse propose un découpage. L'orchestrateur
l'écrit dans le board au lieu de relancer le même agent avec plus de tours.

## Matériel et logiciel

- Une tâche « contrat » (doc seule) passe avant les tâches qui codent contre elle.
- Deux tâches parallèles ne modifient pas les mêmes fichiers. Points chauds :
  `docs/concept/index.html` (texte, budget, planches), `docs/hardware/nomenclature.md`,
  `hw/boitier-a/plan.py`. Si c'est inévitable, une dépendance les sérialise.
- Une tâche humaine (commande, mesure, essai sur carte, décision) a sa fiche comme les autres,
  `agent: humain`, état `🧑` ; l'orchestrateur la présente à l'humain au lieu de la lancer.
- Jamais de branche partant d'une autre branche non mergée.

## Prompt de découpage

À utiliser une fois un plan validé :

```
Découpe le plan <docs/…> en tâches pour docs/tasks/, selon docs/rules/tasks.md.

- Commence par les tâches « contrat », puis le code et le matériel, puis l'intégration.
- Chaque fiche est autonome (2 à 3 pages) : l'extrait du plan et du contrat nécessaire,
  avec un lien vers les sections complètes. Jamais de copie intégrale.
- Pour chaque tâche : agent, modèle si différent, branche, dépendances, complexité,
  reviewers, skills, mutation: true si la tâche protège un invariant (et liste-les).
- Vise au plus ~100 tours d'agent par tâche ; découpe au-delà.
- Deux tâches parallèles ne modifient pas les mêmes fichiers.
- Écris les fiches dans docs/tasks/, ajoute une ligne par tâche dans docs/BOARD.md, et rends
  la liste des tâches avec leurs dépendances (15 lignes max).
```
