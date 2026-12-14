# Review

## Qui relit
- Un agent qui n'a pas écrit le travail : `reviewer` pour le code et les docs logiciels,
  `hw-reviewer` pour le matériel ; en plus, quand la fiche le demande (`review:`) :
  `embedded-reviewer` (device tree, pilotes, ALSA, démarrage, coupures), `ui-reviewer`
  (écrans), `security-auditor` (mise à jour, signatures, réseau, root), `test-engineer`
  (tests et mutants).
- L'agent qui réalise ne relit jamais son propre travail.
- Le modèle de la fiche s'applique (`security-auditor:fable` = model fable, pour le premier
  audit seulement : les re-audits passent en opus).

## Sur quoi
Jamais de worktree ni de build pour une review. Le relecteur lit :
1. la fiche `docs/tasks/<ID>.md` ;
2. le diff : `gh pr diff <n>` si une PR existe, sinon `scratch/<ID>/diff.patch`, écrit par
   explorer avec `git diff main...<branche>` ;
3. le pack préparé par explorer : `scratch/<ID>/pack.md` ;
4. `scratch/verify/calaos-squeeze-<sha>/summary.md` pour le SHA de tête de la branche ;
5. pour l'UI et le matériel : les captures du scratch de la tâche.

Verify rouge ou absent pour ce SHA : pas de review, l'orchestrateur relance d'abord verify ou
ci-fixer.

## Revue graduée
La profondeur se décide à la découpe, dans la fiche, pas par le relecteur.

| Fiche | Review |
|---|---|
| contrat, doc, UI simple (`complexity: low`) | reviewer `model: sonnet`, effort medium |
| code qui atteint l'utilisateur ou un contrat | reviewer opus, effort high |
| code qui touche la carte (DT, pilotes, ALSA, boot, RTC) | + embedded-reviewer |
| mise à jour, signatures, réseau, root | + security-auditor |
| UI | + ui-reviewer, captures 720×720 obligatoires |
| matériel (cotes, pièces, nomenclature, CAO, acoustique) | hw-reviewer |
| `mutation: true` | les mutants doivent être tués dans summary.md ; un survivant est bloquant sauf justification écrite dans la review |

La preuve se lit dans summary.md : le relecteur ne rejoue pas la campagne. Ce qui ne peut être
prouvé que sur la carte est vérifié dans le protocole d'essai : complet, exécutable tel quel,
résultat attendu explicite.

## Résultat
- `scratch/<ID>/review.md` (ou `hw-review.md`, `ui-review.md`, `security-review.md`) : APPROVE
  ou REQUEST CHANGES, SHA relu, constats `[blocking]` / `[nit]` avec fichier:ligne.
- REQUEST CHANGES : l'orchestrateur lance un **nouvel** agent sur la branche existante avec le
  fichier de review. 3 cycles de review au plus par tâche, puis needs-human. On ne réveille
  jamais l'agent précédent.
- Les `[nit]` non corrigés deviennent une ligne « Suivis notés » du board.
- Après correction : nouveau verify, puis re-review incrémentale : le relecteur reçoit le SHA de
  sa review, la liste numérotée de ses points et `scratch/<ID>/diff-<cycle>.patch`
  (`git diff <sha_review>..<branche>`) ; il vérifie chaque point sans relire tout le travail.

## Commentaires de code
Le relecteur applique les règles de commentaires de CLAUDE.md : le pourquoi et les pièges
seulement, 1 à 3 lignes, pas d'identifiant de tâche, pas d'historique.
