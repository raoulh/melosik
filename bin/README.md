# bin/ contract

| Command | Contract |
|---|---|
| `bin/build <worktree> [-jN] [--target host\|aarch64\|armv7\|bridge]…` | release build of `src/app` in the Rust container; without `--target`, all three app targets when `src/app/Cargo.toml` exists and `bridge` when `src/bridge/Cargo.toml` exists (rc 3 if neither does): the RP2040 firmware of `src/bridge` for `thumbv6m-none-eabi`, the bridge and the bench tool `melosik-i2c-scan` converted by elf2uf2-rs into `melosik-bridge-grb.uf2`, `melosik-bridge-rgb.uf2`, `melosik-i2c-scan-grb.uf2` and `melosik-i2c-scan-rgb.uf2` (`-rgb`: feature `led-rgb`), one summary line per UF2 with its size. App targets: `host` (`<arch>-unknown-linux-gnu` of the machine), `aarch64` (`aarch64-unknown-linux-gnu`), `armv7` (`armv7-unknown-linux-gnueabihf`, hard-float). Full log in `scratch/logs/`; on screen: `file` of each binary, the float ABI of the armv7 one and the highest glibc symbol version it needs, the number of crates compiled, or the filtered errors (60 lines max) and the log path. Fails (rc 2) if the armv7 binary is not hard-float or needs a glibc above the board's (`SQ_ARMV7_GLIBC_MAX` in `bin/lib/rust.sh`, with its source) |
| `bin/test <worktree> [test…]` | all tests, or the named ones; same display, plus the summary |
| `bin/fmt <worktree>` | `cargo fmt` of `src/app` and `src/bridge`, in place; `bin/test` only checks them |
| `bin/verify <worktree>` | build, tests, advisories and mutants on the committed SHA; one-page `scratch/verify/melosik-<sha>/summary.md` whose rows are build, binaries, tests, coverage, LMS bench, advisories, mutants, cargo-mutants on the diff; does nothing if this SHA is already verified; refuses a tree with uncommitted changes |

Exit codes: 0 ok, 1 failing tests, 2 broken build or usage, 3 nothing to do locally. For
`bin/verify`, 3 also means INCOMPLETE: everything else passed but the advisory database could
not be fetched (network); that result is not cached, the next run redoes the SHA.

Binaries: `scratch/cache/target/<worktree>/<triple>/release/melosik`; bridge firmware:
`scratch/cache/target/<worktree>-bridge/thumbv6m-none-eabi/release/melosik-{bridge,i2c-scan}-{grb,rgb}.uf2`.

## Rust container

- Image built from `src/container/Dockerfile`, tagged `melosik-rust:<first 12 hex of the
  sha256 of the Dockerfile>`. Editing the Dockerfile builds a new image on the next run, once,
  under a lock (`scratch/cache/image.lock`); an old tag is never reused.
- Pinned in the Dockerfile: the Rust toolchain (with rustfmt, clippy, llvm-tools), the cross
  linkers and target libraries of aarch64 and armv7, the `thumbv6m-none-eabi` target,
  cargo-llvm-cov, cargo-mutants, cargo-deny and elf2uf2-rs.
- `src/bridge` is a second workspace: `SQ_RUST_DIR=bridge` makes `sq_rust` work there, with
  its own target dir `scratch/cache/target/<worktree>-bridge/`.
- Caches: `scratch/cache/cargo` (registry), `scratch/cache/home`, and one target dir per
  worktree, `scratch/cache/target/<worktree>/`. A second build without change compiles nothing.
- Git runs on the host, never in the container: the worktree's `.git` is a file that points
  outside the mount, and the repository uses SHA-256 object IDs. The short SHA reaches the
  build through `MELOSIK_GIT_SHA` (`melosik --version`).
- `-jN` or `SQ_JOBS` sets `CARGO_BUILD_JOBS` (default 16, see `docs/rules/build.md`).

## Current tests (`bin/lib/tests.sh`)

| Test | Checks |
|---|---|
| `hw_plan` | `hw/enclosure-a/plan.py --check`: enclosure A clearances ≥ 1 mm, drawing sheets of the page up to date |
| `docs_links` | relative links of the `.md` files in the root, `docs/`, `hw/`, `src/`, `bin/` (except archives) |
| `docs_html` | opening and closing tags of `docs/concept/index.html` |
| `rust_fmt` | `cargo fmt --all --check` |
| `rust_lint` | `cargo clippy --workspace --all-targets --locked -- -D warnings`: any warning is red |
| `rust_test` | the workspace tests, run once under cargo-llvm-cov; blocking threshold of 90 % of lines (`SQ_COVERAGE_MIN` in `bin/lib/rust.sh`); missing lines listed in the log; red if an exclusion has no reason |
| `rust_noopus` | `cargo test -p melosik-player --no-default-features --locked`: the player built without the `opus` feature (no `ops` capability, the Opus letter refused), outside coverage |
| `rust_licenses` | `cargo deny check licenses bans sources` with `src/app/deny.toml`: licenses compatible with GPL-3.0-or-later, crates.io only, no wildcard version |
| `rust_deps` | `bin/lib/check_deps.py` on `cargo metadata --no-deps`: workspace edges inside the allowed graph, tokio as a normal dependency only in net, linux and the binary, Slint only in ui, the binary and `tools/`, testkit as a dev-dependency only, the `fake` feature of melosik-hal enabled by every testkit and `tools/` edge and by no normal or build edge of a product crate; its own tests (`bin/lib/test_check_deps.py`, one rejected case per rule) run first |
| `app_config` | the host release binary (same build as `bin/build --target host`), run in the container: `--check-config` on `src/system/melosik/enclosure-a.toml` and `src/app/config/desktop.toml`; the `--print-default-config` output is one of the toml blocks of `docs/software/config.md`, verbatim; `--check-config` on each other block of that doc (`bin/lib/config_blocks.py`). Red, never skipped, when a file, the defaults block or the examples are missing. The crates' own tests read nothing outside `src/app` |
| `bridge_fmt` | `cargo fmt --all --check` in `src/bridge` |
| `bridge_lint` | clippy `-D warnings` on `melosik-bridge-core` (host, all targets) and on the firmware for `thumbv6m-none-eabi`, with and without `led-rgb` |
| `bridge_test` | the `melosik-bridge-core` tests under cargo-llvm-cov, same `SQ_COVERAGE_MIN` threshold; the firmware crate is hardware glue, checked by the bench protocol of `src/bridge/README.md` |
| `bridge_licenses` | `cargo deny check licenses bans sources` with `src/bridge/deny.toml` |
| `bin_contract` | exit codes of `bin/build`, `bin/test` and the mut.json runner on a small crate in `scratch/tmp/bin-contract-<worktree>/`: bad option, `--target bridge` without `src/bridge` (rc 3), clean crate, syntax error, armv7 glibc above the limit, lint warning, coverage under the threshold, exclusion without reason, killed, surviving, missing and hanging (timeout) mutants of mut.json, cargo-mutants `--in-diff` on a fixture repo with a surviving mutant |
| `lms_ctl` | `bin/lib/test_lms_bench.sh`, offline with a fake `docker`: the bench control loop accepts only `restart-lms`, `start-player <mac> [-a 16|32] [-r <rate>]` and `stop-player <mac>`, refuses anything else (bad MAC, bad name, symlink, FIFO, directory, oversize, NUL, unknown verb), times out an action, stops on `down` (KILL if TERM is ignored) and after its TTL, cleans up this run only, by label, runs a private copy of itself, cuts LMS answers at 1 MiB, tags the bench image by file names and contents |
| `lms_bench` | not in the default list: `bin/lib/lms_bench.sh up`, the `#[ignore]` tests of `melosik-net/tests/lms_bench.rs` and `melosik/tests/lms_player.rs` with `--ignored` on the bench network, then `down` whatever the result ([LMS bench](../docs/software/tests.md#lms-bench)); red, never skipped, when the bench does not start |

Coverage exclusions: `src/app/coverage-exclude.txt`, one regex per line on the source path,
each right under a comment that gives its reason. The same files are excluded from cargo-mutants in
`src/app/.cargo/mutants.toml`.

Security advisories need the network and change without any commit: `bin/verify` checks them
(`cargo deny fetch db`, then the offline `cargo deny --frozen check advisories` in `src/app` and
in `src/bridge`), `bin/test` does not. Duplicate crate versions are reported as warnings (`multiple-versions = "warn"`).

## Mutants (`bin/verify`, tasks with `mutation: true`)

- `docs/tasks/<ID>.mut.json` (format: `docs/rules/tasks.md`), `<ID>` taken from the worktree
  name `.wt/<ID>-melosik`: each mutant is applied to a mirror of `src/app` in
  `scratch/tmp/mutants-<worktree>/`, never to the worktree, then its `expect` tests run.
  Killed if one of them fails; a survivor, a missing `old` or a mutant that does not compile
  turns verify red. The build is not bounded; the tests then run under `timeout` inside the
  container: 180 s per mutant (`SQ_MUT_TIMEOUT`), 900 s for the run without a mutant. A mutant
  past its bound is reported `killed (timeout)` and counted as killed, as cargo-mutants does;
  the run without a mutant past its bound is an error.
- cargo-mutants on the lines of `src/app` changed since the merge base with `SQ_BASE`
  (default `main`) (`--in-diff`), four workers.
  Its survivors are listed in summary.md and judged by the review (`docs/rules/review.md`);
  they do not change the exit code by themselves. Output in
  `scratch/cache/target/<worktree>/mutants.out/`.

Containers: `-u $(id -u):$(id -g)`, HOME and caches shared in `scratch/cache/`, label
`melosik.task=<worktree>`, name `melosik-<worktree>-<pid>-<random>`. Cleanup by label, never
by image. The image carries `melosik.image=rust`.

## CI (`.github/workflows/verify.yml`)

- One job on `ubuntu-24.04` runs `bin/verify` on the checkout, nothing else: PRs to `main` and
  pushes on `main`, `contents: read`, no secret, actions pinned by commit SHA.
- Checkout by `git` in shell, not `actions/checkout`, which initialises a SHA-1 repository.
  A PR is checked out at its head (fetched by its SHA, checked against
  `pull_request.head.sha`), not at its merge with `main`.
- The runner builds the images from the Dockerfiles. `scratch/cache` (cargo registry, target
  dirs) and the images of the current commit (`sq_current_images`: Rust and bench, via
  `docker save`) are cached. The pinned LMS image is not: pulled by digest it has no tag,
  and `docker save` then writes no name, so after a `docker load` it is pulled again.
- Only a push on `main` saves the cache; a PR restores it. A PR is therefore cold until `main`
  has saved a cache, and a PR never evicts `main`'s entry from the 10 GB budget.
- Exit 3 (advisories unavailable, INCOMPLETE) turns the CI red: re-run it.
- The mutants of a `mutation: true` task run on 4 vCPUs within the 90-minute job timeout.
- Task id: a folder not named `SQ-<n>-melosik` takes it from `SQ_TASK_ID`, set from a branch
  `sq-<n>-…`. Without an id (push on `main`), the mutant rows say "not run".
- `bin/verify` appends its summary to `$GITHUB_STEP_SUMMARY` and prints it on stdout (bounded)
  under Actions; it carries the tail of each red step. A failed or cancelled job uploads
  `scratch/verify` and `scratch/logs` (the full step logs, where a panic message or an
  assertion can be read) as an artifact, kept 7 days.
- Pushes: the session pushes `sq-*` branches, opens their PRs and merges them once the CI is
  green; `main` is never pushed directly (D-32, `docs/rules/merge.md`). A branch behind
  `main` is updated by a merge.
