# Review

## Who reviews
- An agent that did not write the work: `reviewer` for code and software docs,
  `hw-reviewer` for hardware; in addition, when the task file asks for it (`review:`):
  `embedded-reviewer` (device tree, drivers, ALSA, boot, power loss), `ui-reviewer`
  (screens), `security-auditor` (update, signatures, network, root), `test-engineer`
  (tests and mutants).
- The agent that does the work never reviews its own work.
- The model of the task file applies (`security-auditor:fable` = model fable, for the first
  audit only: re-audits go to opus).

## On what
Never a worktree or a build for a review. The reviewer reads:
1. the task file `docs/tasks/<ID>.md` (`docs/archive/tasks/` once the task is closed);
2. the diff: `gh pr diff <n>` if a PR exists, otherwise `scratch/<ID>/diff.patch`, written by
   explorer with `git diff main...<branch>`;
3. the pack prepared by explorer: `scratch/<ID>/pack.md`;
4. the `bin/verify` summary of the PR head: `scratch/verify/melosik-<sha>/summary.md` when the PC
   verified it, otherwise the one printed in the log of the CI run (`gh run view <run> --log`);
5. for UI and hardware: the screenshots in the task's scratch.

The review starts after a green verification of this SHA, by the PC or by the CI. Red or missing:
no review, the orchestrator first waits for it or launches ci-fixer.

## Graded review
The depth is decided at split time, in the task file, not by the reviewer.

| Task file | Review |
|---|---|
| contract, doc, simple UI (`complexity: low`) | reviewer `model: sonnet`, effort medium |
| code that reaches the user or a contract | reviewer opus, effort high |
| code that touches the board (DT, drivers, ALSA, boot, RTC) | + embedded-reviewer |
| update, signatures, network, root | + security-auditor |
| UI | + ui-reviewer, 720×720 screenshots mandatory |
| hardware (dimensions, parts, bill of materials, CAD, acoustics) | hw-reviewer |
| `mutation: true`, or a `mut.json` file | the mutants must be killed in summary.md; a survivor is blocking. An equivalent mutant (no test can kill it) is removed from `mut.json`, its reason written in the review |

The proof is read in summary.md: the reviewer does not replay the campaign. What can only be
proven on the board is checked in the test protocol: complete, runnable as is, expected result
explicit.

## Result
- `scratch/<ID>/review.md` (or `hw-review.md`, `ui-review.md`, `security-review.md`): APPROVE
  or REQUEST CHANGES, SHA reviewed, `[blocking]` / `[nit]` findings with file:line.
- With `mutation: true`, test-engineer writes `docs/tasks/<ID>.mut.json` before the review:
  without the file `bin/verify` is red and nothing is reviewed.
- Otherwise, when the task has guards to prove, the reviewer writes it with its first review.
  The orchestrator commits it with the fixes or with the closing commit, so that it costs no
  extra verification.
- REQUEST CHANGES: the orchestrator launches a **new** agent on the existing branch with the
  review file. The previous agent is never woken up. After three review cycles the
  orchestrator chooses between a short fourth round and a follow-up task, and tells the
  human (D-32).
- Unfixed `[nit]` items become a "Noted follow-ups" line in the board.
- After fixes: new verification, then incremental re-review: the reviewer receives the SHA of its
  review, the numbered list of its points and `scratch/<ID>/diff-<cycle>.patch`
  (`git diff <sha_review>..<branch>`); it checks each point without rereading all the work.

## Code comments
The reviewer applies the "Comments" section of CLAUDE.md to every file of the diff (code,
configs, scripts, build files and their READMEs). A task ID, a review reference, a note to an
agent or a description of what the code does is a point to fix before the merge, never left
as a nit.
