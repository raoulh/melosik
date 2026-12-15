# bin/ contract

| Command | Contract |
|---|---|
| `bin/build <worktree> [-jN]` | build of `src/` in a container; full log in `scratch/logs/`; on screen: filtered errors (60 lines max) and the log path; exit code preserved (2 = broken build, 3 = nothing to do locally) |
| `bin/test <worktree> [test…]` | all tests, or the named ones; same display, plus the summary |
| `bin/verify <worktree>` | build and tests on the committed SHA; one-page `scratch/verify/melosik-<sha>/summary.md`; does nothing if this SHA is already verified; refuses a tree with uncommitted changes |

Exit codes: 0 ok, 1 failing tests, 2 broken build or usage, 3 nothing to do locally.

## Current tests (`bin/lib/tests.sh`)

| Test | Checks |
|---|---|
| `hw_plan` | `hw/boitier-a/plan.py --check`: enclosure A clearances ≥ 1 mm, drawing sheets of the page up to date |
| `docs_links` | relative links of the `.md` files in the root, `docs/`, `hw/`, `src/`, `bin/` (except archives) |
| `docs_html` | opening and closing tags of `docs/concept/index.html` |

## To come

- `src/build.sh` and its tests, with the Luckfox SDK build toolchain in a container (SQ-2).
  `bin/build` calls it as soon as it exists.
- Mutants (`docs/tasks/<ID>.mut.json`): runner to add with the first testable code.

Containers: `-u $(id -u):$(id -g)`, HOME and caches shared in `scratch/cache/`, label
`melosik.task=<worktree>`. Cleanup by label, never by image.
