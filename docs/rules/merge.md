# Merge

## Conditions (all)
1. Review closed: APPROVE from every reviewer requested by the task file, or blocking points
   fixed and reviewed. The approval covers the task's own diff: a merge of `main` without
   conflict keeps it (CI and `bin/verify` still run on the new head), while a merge whose
   conflicts were resolved by hand, or a new task commit, needs a short re-review of that
   part on the new SHA.
2. `bin/verify` green on the **final SHA**. Any new commit on the branch, a merge of `main`
   included, requires a new verify.
3. Task that touches the board: test protocol run by the human with a conforming result, or
   written approval from the human to merge before the test.
4. CI green on the PR head (`rtk proxy gh pr checks <n>`). The CI runs the full check on the head
   of the PR, not on its merge with `main`.

## Flow (D-31)
- A branch behind `main` is brought up to date by a merge of `main`, never a rebase. Pushing
  that merge is a task-branch push, allowed without asking (`rules/routing.md`).
- The merge is local, on `main`: `git merge --ff-only <branch>`. No `gh pr merge`, no squash.
  The merger agent does it, then the orchestrator checks.
- The human pushes `main`; GitHub then marks the PR merged, because `main` contains its head.
- With several branches ready, each is brought up to date and verified right before its
  merge. **Never a branch starting from another unmerged branch**: a task starts after the
  merge of its dependencies.
- If GitHub is unavailable: the same flow without PR and without the CI condition.

## Known conflicts
- `docs/concept/index.html`, `<!-- plan-a:… -->` blocks: do not resolve by hand. Keep the
  version from `main`, then rerun `python3 hw/enclosure-a/plan.py` on the merged branch and
  commit the result.
- `docs/BOARD.md`, `docs/REPRISE.md`, `docs/DECISIONS.md`: written by the orchestrator alone;
  a task branch does not touch them.
- `docs/hardware/bom.md` and the budget of the page: only one hardware task at a time
  modifies them (dependency in the board).
- One merge window at a time: do not commit on `main` while a merger is merging.

## After the merge
1. Check that `main` contains the branch head SHA
   (`git merge-base --is-ancestor <sha> main`).
2. `git worktree remove .wt/<ID>-melosik`, then `git worktree prune`, then deletion of the
   local branch by the merger.
3. The remote branch is deleted only after the human has pushed `main` (deleting a remote
   `sq-*` branch is a push allowed by D-31).
4. Board line removed, task file moved to `docs/archive/tasks/`, a line in
   `docs/DECISIONS.md` if the merge settled something, `docs/REPRISE.md` updated at the
   milestone.
