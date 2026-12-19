# Merge

## Conditions (all)
1. Review closed: APPROVE from every reviewer requested by the task file, or blocking points
   fixed and reviewed.
2. `bin/verify` green on the **final SHA** (after the last rebase). A rebase that changes the
   SHA requires a new verify.
3. Task that touches the board: test protocol run by the human with a conforming result, or
   written approval from the human to merge before the test.
4. CI green (`rtk proxy gh pr checks <n>`) and `mergeable`. The CI runs `bin/verify` on the head
   of the PR, not on its merge with `main`: a branch behind `main` is brought up to date by a
   merge, then verified again.

## Modes
| Case | Mode | Who |
|---|---|---|
| local branches, no PR (only if GitHub is unavailable) | rebase on `main` + `git merge --ff-only` | merger agent, then the orchestrator checks |
| pull requests on GitHub (default) | `gh pr merge <n> --squash --delete-branch` | the orchestrator, as a single command, after the human's approval for the push |

With several branches ready, each is rebased right before its merge. **Never a branch
starting from another unmerged branch**: a task starts after the merge of its dependencies.

## Known conflicts
- `docs/concept/index.html`, `<!-- plan-a:… -->` blocks: do not resolve by hand. Keep the
  version from `main`, then rerun `python3 hw/boitier-a/plan.py` on the rebased branch and
  commit the result.
- `docs/BOARD.md`, `docs/REPRISE.md`, `docs/DECISIONS.md`: written by the orchestrator alone;
  a task branch does not touch them.
- `docs/hardware/bom.md` and the budget of the page: only one hardware task at a time
  modifies them (dependency in the board).
- One merge window at a time: do not commit on `main` while a merger is rebasing.

## After the merge
1. Check that `main` contains the expected SHA (`git log --oneline -1 main`).
2. `git worktree remove .wt/<ID>-melosik`, then `git worktree prune`, then deletion of the
   branch by the merger.
3. Board line removed, task file moved to `docs/archive/tasks/`, a line in
   `docs/DECISIONS.md` if the merge settled something, `docs/REPRISE.md` updated at the
   milestone.
