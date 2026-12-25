# Merge

`main` moves only through a PR whose CI is green on its head (D-32): the two jobs, `verify`
and `lms-bench`. `main` is protected on GitHub: the `verify` check is required (not
`lms-bench`: check it before merging), the branch must contain the latest `main`, no direct
or force push, administrators included. The session merges; the local `bin/verify` is not a
merge condition, it stays the tool to reproduce a red CI run.

## Conditions (all)
1. Review closed: APPROVE from every reviewer requested by the task file, or blocking points
   fixed and reviewed. The approval covers the task's own diff: a merge of `main` without
   conflict keeps it, while a merge whose conflicts were resolved by hand, or a new task
   commit, needs a short re-review of that part on the new SHA.
2. CI green on the PR head, both jobs (`rtk proxy gh pr checks <n>`). The CI runs the full
   check on the head of the PR, not on its merge with `main`.
3. Branch up to date with `main` (GitHub enforces it). Any new commit, a merge of `main`
   included, runs the CI again.

## Board protocol
A task that touches the board is merged once everything is green on the host. It stays ⏸ on
the board with its test protocol, run by the human. A failure on the board becomes a fix
task, not a revert of the merge.

## Flow
- A branch behind `main` is brought up to date by a merge of `main`, never a rebase. Pushing
  that merge is a task-branch push, allowed without asking (`rules/routing.md`).
- The orchestrator writes the closing commit (board row removed, `REPRISE.md`, task file
  moved to `docs/archive/tasks/`, a line in `DECISIONS.md` if the merge settled something) as
  the last commit of the PR, before its final CI. It is made in the task worktree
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
