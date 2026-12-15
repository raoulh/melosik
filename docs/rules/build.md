# Build, tests, verification

## Commands
| Command | Who | What |
|---|---|---|
| `bin/build <worktree> [-jN]` | agents | build, filtered errors, full log in `scratch/logs/` |
| `bin/test <worktree> [test…]` | agents | tests (all, or the named ones) |
| `bin/verify <worktree>` | orchestrator, in the background | build + tests (+ mutants when the runner exists); `scratch/verify/melosik-<sha>/summary.md`; nothing is redone if the SHA is already verified |

A subagent runs bin/build and bin/test in the foreground, in a single call (timeout up to
600000). A build that exceeds the tool timeout is not relaunched: `STATUS: waiting` with the
container name.

## Where
| Part | Environment |
|---|---|
| `hw/`, doc checks | host `python3`, standard library only |
| `src/` (application, system) | Luckfox SDK container, to be created by SQ-2 |
| CAD, acoustic simulation | container, to be created by the task that needs it |
| Test LMS | container, to be created by SQ-6 |

Nothing is installed on the host without the human. Exception: `python3` and `shellcheck`,
already present.

## Parallelism
Host: 64 cores, 62 GB of RAM. `-j16` by default; at most two Buildroot or SDK builds at the
same time (each takes several GB of disk and RAM). No wall-clock measurement is valid under
load: count events (rendered frames, samples) rather than milliseconds when a test measures
performance on the host.

## Containers
- Always `-u $(id -u):$(id -g)`: no root file in the worktrees.
- HOME and caches (ccache, Buildroot downloads) shared in `scratch/cache/`.
- Each container carries the label `melosik.task=<worktree>`; cleanup by label or by worktree
  mount, **never by image**: the image is shared.

## Files
- An agent deletes only the exact path it created, never a parent folder.
- The session scratchpad is common to all agents: what must survive goes in the worktree or
  in the task's scratch.
- No build tree in a tmpfs.
- Commits by explicit paths, never `git add -A` or `.`.
- `git stash` forbidden: it is shared between worktrees.
