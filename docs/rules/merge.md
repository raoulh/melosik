# Merge

`main` moves only through a PR whose check `merge-gate` is green on its head (D-32, D-58). One of
two results makes it green: `bin/verify --report` on that exact commit on the PC, or the full CI
(jobs `verify` and `lms-bench`). `main` is protected on GitHub: `merge-gate` is required, the
branch must contain the latest `main`, no direct or force push, administrators included. The
session merges. After each merge the CI runs everything on `main`.

## Conditions (all)
1. Review closed: APPROVE from every reviewer requested by the task file, or blocking points
   fixed and reviewed. The approval covers the task's own diff: a merge of `main` without
   conflict keeps it, while a merge whose conflicts were resolved by hand, or a new task
   commit, needs a short re-review of that part on the new SHA.
2. `merge-gate` green on the PR head (`rtk proxy gh pr checks <n>`). The head of the PR is
   verified, not its merge with `main`.
3. Branch up to date with `main` (GitHub enforces it). Any new commit, a merge of `main`
   included, is verified again.
4. The last CI run of `main` is not red. Red: no merge but the one that fixes it. Still
   running: the merge may go on.

## Who verifies
| PR | Verified by |
|---|---|
| `sq-*` branch, PC on | the PC: the orchestrator runs `bin/verify`, then `--report` |
| `sq-*` branch, PC off | the full CI, which starts by itself |
| from someone else | the full CI only; its branch never runs on the PC, since `bin/` runs on the host |
| changes the workflow or the gate: `.github/workflows/`, `bin/lib/ci.sh`, `bin/lib/pr_gate.py`, `bin/lib/bench_rule.sh`, `bin/lib/report.sh` | the full CI only, never told from the PC: `bin/verify` without `--report`, which refuses |

The last row is the whole list, `SQ_GATE_PATHS` in `bin/lib/report.sh`. A PR that changes another
script of `bin/` may be told from the PC.

With the PC:
- PR not open yet: commit, push, `bin/verify --report <worktree>`, then open the PR. A push
  without a PR starts no CI. The CI of the PR finds the result and skips its two long jobs.
- PR already open: a push starts the CI, which waits two minutes for the PC, then runs in full.
  So commit, `bin/verify <worktree>`, push, then `--report` at once, which reuses the result.
  Add `--no-bench` to the first run when every changed path is in the list of
  `bin/lib/bench_rule.sh`.
- Result told too late: `gh run cancel <run>`, then `gh run rerun <run>` once it has stopped.
- A PR that changes `bin/` is verified by its own copy, `<worktree>/bin/verify`; another copy
  refuses.
- A red result of the PC keeps the gate red, even with a green CI. If the cause was the PC
  itself (disk, network), move `scratch/verify/melosik-<sha>/` aside and run `--report` again.
- A red result told after the gate turned green does not change the gate by itself: run the job
  `merge-gate` again before any merge.

## Board protocol
A task that touches the board is merged once everything is green on the host. It stays ⏸ on
the board with its test protocol, run by the human. A failure on the board becomes a fix
task, not a revert of the merge.

## Flow
- A branch behind `main` is brought up to date by a merge of `main`, never a rebase. Pushing
  that merge is a task-branch push, allowed without asking (`rules/routing.md`).
- The orchestrator writes the closing commit (board row removed, `REPRISE.md`, task file
  moved to `docs/archive/tasks/`, a line in `DECISIONS.md` if the merge settled something) as
  the last commit of the PR, verified like any other. It is made in the task worktree
  (`.wt/SQ-<n>-melosik/docs/`), staged and committed with `git -C`.
- `gh pr merge <n> --merge --delete-branch`: a merge commit, no squash, so that the local
  `main` follows `origin/main` by fast-forward.
- Then `git pull --no-rebase --no-edit` on the local `main`: a fast-forward, unless the local
  `main` holds board commits not yet in a PR. Never a rebase or a reset.
- Board updates between two PRs are committed on the local `main` and travel with the next
  PR that merges `main`.
- With several branches ready, each is brought up to date right before its merge. **Never a
  branch starting from another unmerged branch**: a task starts after the merge of its
  dependencies.
- GitHub unavailable: no merge, the task waits.

## Known conflicts
- `docs/concept/index.html`, `<!-- plan-a:… -->` blocks: do not resolve by hand. Keep the
  version from `main`, then rerun `python3 hw/enclosure-a/plan.py` on the merged branch and
  commit the result.
- `docs/BOARD.md`, `docs/REPRISE.md`, `docs/DECISIONS.md`: written by the orchestrator alone,
  on the local `main` or in the closing commit of a task branch; agents never touch them.
- `docs/hardware/bom.md` and the budget of the page: only one hardware task at a time
  modifies them (dependency in the board).
- One merge window at a time: do not commit on the local `main` between `gh pr merge` and
  `git pull`.

## After the merge
1. Check that `origin/main` contains the branch head
   (`git merge-base --is-ancestor <head> origin/main`).
2. `git worktree remove .wt/<ID>-melosik`, then `git worktree prune`, then deletion of the
   local branch. `--delete-branch` already removed the remote one.
3. Remove by hand the build caches of the closed task, which the removal of its worktree leaves
   behind and which fill the disk. No script deletes them. With `<name>` = `<ID>-melosik`, under
   `scratch/` of the main checkout:
   - `cache/target/<name>` and `cache/target/<name>-bridge`;
   - `cache/target/bin-contract-<name>` and `cache/target/bin-contract-<name>-bridge`, left by
     the contract tests;
   - `cache/tmp/<name>`, `cache/image/<name>`, `cache/cad/<name>`, `cache/pcb/<name>` and
     `cache/pcb/<name>.lock`;
   - `cache/target/mutants-<name>`, `cache/target/bin-contract-mut-<name>` and
     `cache/tmp/bin-contract-<name>`;
   - `tmp/mutants-<name>`, `tmp/bin-contract*-<name>`, `tmp/verify-contract-<name>`,
     `tmp/test-contract-<name>` and `tmp/lms-bench-<name>`;
   - left by a test that was killed: `tmp/pcb-kicad-<name>`, `cache/pcb/pcb-kicad-<name>`,
     `cache/pcb/pcb-kicad-<name>.lock`, `cache/target/pcb-kicad-<name>` and
     `cache/target/wt-caps-<name>`.

   The rest of `cache/` is shared by every task and stays. Remove nothing of a task whose worktree
   still exists.
