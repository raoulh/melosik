# Build, tests, verification

## Commands
| Command | Who | What |
|---|---|---|
| `bin/build <worktree> [-jN]` | agents | build, filtered errors, full log in `scratch/logs/` |
| `bin/test <worktree> [test…]` | agents | tests (all, or the named ones) |
| `bin/fmt <worktree>` | agents | formats `src/app` in place |
| `bin/verify <worktree>` | orchestrator, in the background | build + tests + LMS bench + advisories (+ mutants); `scratch/verify/melosik-<sha>/summary.md`; nothing is redone if the SHA is already verified |
| `bin/verify --report <worktree>` | orchestrator, in the background | the same, then tells GitHub the result, which the merge waits for (`rules/merge.md`) |

A subagent runs bin/build and bin/test in the foreground, in a single call (timeout up to
600000). A build that exceeds the tool timeout is not relaunched: `STATUS: waiting` with the
container name.

## Where
| Part | Environment |
|---|---|
| `hw/`, doc checks | host `python3`, standard library only |
| `src/app/` (application) | Rust container built from `src/container/Dockerfile` (SQ-2): pinned Rust, cross linkers for aarch64 and armv7 hard-float, coverage, mutant and license tools |
| `src/system/` (Buildroot, kernel) | Luckfox SDK container, to be created by SQ-4 |
| `hw/cad/` (enclosure model) | CAD container built from `hw/cad/Dockerfile` (build123d, locked packages), `bin/lib/cad.sh` |
| `hw/pcb/` (circuit boards) | official KiCad images pinned by digest, `bin/lib/kicad.sh` ([bin/README.md](../../bin/README.md#circuit-boards)) |
| Acoustic simulation | container, to be created by the task that needs it |
| `shellcheck` | its own image, pinned by digest (`bin/lib/tests.sh`) |
| Test LMS | LMS bench: `lmscommunity/lyrionmusicserver` pinned by digest, and `src/container/bench/` (squeezelite, library tools), started by `bin/lib/lms_bench.sh` ([tests.md](../software/tests.md#lms-bench)) |

Nothing is installed on the host without the human. Exception: `python3`, already present.

## Parallelism
Host, since 2027-01-01: a virtual machine with 48 threads and 62 GB of RAM. No board is plugged
into it: flashing and the serial console are done from the PC of the human. `-j16` by default
(`SQ_JOBS`, or `bin/build <wt> -jN`): three heavy builds at the same time fill the threads. At most
four Rust builds run together, and at most two Buildroot or SDK builds (each takes several GB of
disk and RAM).
The Rust image is built once per Dockerfile version, under a lock, and shared; each worktree
has its own Cargo target dir in `scratch/cache/target/<worktree>/`, so a second build without
change compiles nothing.

`bin/verify` runs its steps side by side on three quarters of the cores and leaves the last
quarter free: one verify at a time, and count it as four builds. The LMS bench has a quarter for
itself, and `bin/test` keeps off it meanwhile; `bin/build` does not, and the bench is only sure
when no other build runs on those cores.
Measured on 2026-12-28, with two other agents at work on the host and no mutants: 27 min 45 s in
full, the LMS bench being the longest step (27 min 44 s). Everything else had ended after
7 min 45 s, the coverage tests last. On 2026-12-27 a full run left at least 24.8 GB of RAM
available.

No wall-clock measurement is valid under
load: count events (rendered frames, samples) rather than milliseconds when a test measures
performance on the host.

## Containers
- Always `-u $(id -u):$(id -g)`: no root file in the worktrees.
- HOME and caches (ccache, Buildroot downloads) shared in `scratch/cache/`.
- Each container carries the label `melosik.task=<worktree>` and the name
  `melosik-<worktree>-<pid>-<random>` (the name to give in a `STATUS: waiting`); cleanup by
  label or by worktree mount, **never by image**: the image is shared. The Rust image itself
  carries `melosik.image=rust`.
- The Rust image tag hashes the text of `src/container/Dockerfile`, not what it installs: the
  apt packages are not pinned, so a rebuild of the same tag (new host, pruned image) can pick
  newer Debian bookworm packages. Accepted: bookworm only takes security and point-release
  fixes. The Rust toolchain (image digest) and the cargo tools (versions, `--locked`) stay
  pinned.

## Files
- An agent deletes only the exact path it created, never a parent folder.
- The session scratchpad is common to all agents: what must survive goes in the worktree or
  in the task's scratch.
- No build tree in a tmpfs.
- Commits by explicit paths, never `git add -A` or `.`.
- `git stash` forbidden: it is shared between worktrees.
