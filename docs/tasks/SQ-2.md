---
id: SQ-2
feature: prototype-a
repos: [melosik]
branch: sq-2-build-chain
base: main
depends: []
agent: implementer
complexity: high
review: [reviewer]
skills: [rust-app, docker-builds]
mutation: false
status: todo
---

# SQ-2 — Portable Rust chain: container, workspace, bin/, coverage

## Context
Initially, `bin/build` and `bin/test` only handle `hw/`, that is, the check of the enclosure
drawings. All code tasks need a Rust chain that compiles for the host and for the boards, and
that runs the tests and the coverage required by D-18. Nothing must be installed on the host.

The app is portable (D-15). This chain therefore uses the standard Rust targets, not the
Luckfox SDK toolchain. The SDK and the Buildroot image are task SQ-4.

When the project was set up, the human approved that this task extends `bin/` to `src/`
(D-13). The `bin/` contract remains the single entry point of CI: the remote CI (SQ-23) will
only call `bin/`.

## Contract
- `bin/` contract: `../../bin/README.md`. It covers build, test and verify, the exit codes,
  the full log in `scratch/logs/` and the filtered errors on screen.
- Container rules (`../rules/build.md`, section "Containers"):
  - always `-u uid:gid`;
  - HOME and caches in `scratch/cache/`;
  - a task label on every container;
  - never clean up by image.
- SQ-1 runs at the same time, at the human's request. Use the values proposed in
  `../software/architecture.md`: workspace in `src/app/`, a single binary crate `melosik`
  for now, coverage threshold 90 % of lines, cargo-llvm-cov for coverage, cargo-mutants for
  mutants, cargo-deny for licenses (compatible with GPL-3.0-or-later, D-21) and advisories.
  The Dockerfile location is yours to choose under `src/`, written in `bin/README.md`.
- SQ-1 owns `../software/architecture.md`, `../software/config.md`, `../software/tests.md`,
  `../../src/README.md` and `../DECISIONS.md`: do not edit them. A choice of this task that
  the contract should record goes in POINTS REMONTÉS. SQ-2 is merged after SQ-1 and adjusted
  if the contract changed a value used here.
- The repository uses SHA-256 object IDs (D-19). A worktree's `.git` is a file pointing to
  the main repository, so git does not work in a container that mounts only the worktree:
  `bin/` passes what it needs (the SHA) itself. Do not read git metadata through libgit2,
  which may not support SHA-256.
- Requirements: D-14 (Rust), D-15 (portable), D-18 (tests in CI) in `../DECISIONS.md`.

## Work
1. Write a versioned container image, with its Dockerfile at the location chosen above. It
   contains a pinned stable Rust toolchain, the aarch64 and armv7 hard-float targets, their
   linkers, and the coverage, mutant and license tools named above.
2. Create the minimal Cargo workspace in `src/app/` with a Slint "hello": an empty window in
   software rendering. The backend is chosen at launch: winit on the host, linuxkms on the
   board.
3. Extend `bin/build`, `bin/test`, `bin/verify` and their `lib/` to `src/`:
   - `bin/build`: x86_64 host build, aarch64 and armv7 hard-float cross builds;
   - `bin/test`: format, lint without warnings, tests, coverage with the blocking threshold
     above;
   - `bin/verify`: the same steps, plus the mutant runner for the task files marked
     `mutation: true` (SQ-6, SQ-20).

   The target is chosen by path or by option. Document this choice in `bin/README.md`.
4. Place the caches (cargo registry, `target` folders) in `scratch/cache/`, so that a second
   build is incremental.
5. Fill in two sections of `../rules/build.md`:
   - "Where": the environment of each target;
   - "Parallelism": 64-core host, default `-j`, number of heavy builds run at
     the same time.
6. Read off the libc of the original Luckfox image, uClibc or glibc, and note in
   `../software/system.md` what it implies for on-board validation.

## Out of scope
- The Luckfox SDK, its toolchain and the Buildroot image (SQ-4).
- The remote CI and its workflow (SQ-23).
- The Lyra: the chain is already portable, nothing more to plan.

## Done criteria
- `bin/build .wt/SQ-2-melosik` produces three binaries: x86_64, aarch64 and armv7. For the
  armv7, `file` reports ARM EABI5 hard-float. A second call without changes recompiles
  nothing.
- `bin/test .wt/SQ-2-melosik` runs the format, the lint, the tests and the coverage of
  `src/`, and the checks of `hw/`.
- `bin/verify` produces a `summary.md` whose coverage and mutants lines are filled in.
- No root-owned file in the worktree after the build, and nothing installed on the host.
- On-board validation, by the human (state ⏸ on the board after the PR). The armv7 binary,
  copied to the Pico Ultra W, starts and shows an empty window. The protocol is written in
  the PR: copy by scp or adb, command, expected result.

  To be checked: if the original image uses uClibc, a glibc binary does not start on it.
  Validation is then done with a static musl binary, if it can do without the libraries of
  the linuxkms backend, or it waits for the SQ-4 image. The PR says which.

## Expected tests
- A trivial unit test in `src/`, to prove the wiring.
- Tests of the `bin/` contract, run in a temporary directory of the scratch:
  - a broken build exits with code 2;
  - a lint warning turns `bin/test` red;
  - coverage below the threshold turns `bin/test` red.
- Command: `bin/test .wt/SQ-2-melosik`.

## References
- `../software/architecture.md`, `../software/system.md`, `../../src/README.md`
- `../../bin/README.md`, `../rules/build.md`
- Slint, backends and renderers:
  https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- Pico Ultra wiki: https://wiki.luckfox.com/Luckfox-Pico-Ultra/
- Skills `rust-app` and `docker-builds`
