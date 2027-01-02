# bin/ contract

| Command | Contract |
|---|---|
| `bin/build <worktree> [-jN] [--target host\|aarch64\|armv7\|bridge\|image\|cad\|pcb]…` | release build of `src/app` in the Rust container; without `--target`, the three Rust targets when `src/app/Cargo.toml` exists and `bridge` when `src/bridge/Cargo.toml` exists (rc 3 if neither does; never `image`, `cad` nor `pcb`): `host` (`<arch>-unknown-linux-gnu` of the machine), `aarch64` (`aarch64-unknown-linux-gnu`), `armv7` (`armv7-unknown-linux-gnueabihf`, hard-float), `bridge` (the RP2040 firmware of `src/bridge` for `thumbv6m-none-eabi`, its version from `src/bridge/version.sh`: the bridge and the bench tool `melosik-i2c-scan` converted by elf2uf2-rs into `melosik-bridge-grb.uf2`, `melosik-bridge-rgb.uf2`, `melosik-i2c-scan-grb.uf2` and `melosik-i2c-scan-rgb.uf2` (`-rgb`: feature `led-rgb`), one summary line per UF2 with its size). Next to each binary, `NOTICES.txt` holds the licence notices of the crates linked into it (`src/app/notices/notices.py`; rc 2 if it cannot be made). Full log in `scratch/logs/`; on screen: `file` of each binary, the float ABI of the armv7 one and the highest glibc symbol version it needs, the number of crates compiled, or the filtered errors (60 lines max) and the log path. Fails (rc 2) if the armv7 binary is not hard-float or needs a glibc above the board's (`SQ_ARMV7_GLIBC_MAX` in `bin/lib/rust.sh`, with its source). `image`, never by default, refused (rc 2, before any container) on a shallow clone, whose commit count would make a wrong version: the armv7 binary in the `image` profile (stripped, LTO), the bridge firmware as with `--target bridge` and its update tool `melosik-bridge` for armv7, both with their licence notices, then `src/system/board/pico-ultra-w/build-image.sh` in the SDK container (`src/system/container/Dockerfile`, tag from its hash, `bin/lib/image.sh`): kernel, U-Boot (with the patches of `board/pico-ultra-w/uboot/`, a patch that no longer applies fails the build) and Wi-Fi modules from the pinned Luckfox SDK, Buildroot rootfs, flash set in `scratch/cache/image/<worktree>/flash/`, the decompiled board device tree `board.dts` and the kernel's `input-event-codes.h` next to it; at most 16 jobs under `nice -n 19`; on screen the flash path and the boot and rootfs sizes. Then the RAUC bundle `scratch/cache/image/<worktree>/melosik.raucb` (verity, `boot.img` and `rootfs.img`, version `0.<commit count>.0+g<hash>`, `.dirty` with uncommitted changes, also written as the image's `min-bundle-version`), made by `src/system/scripts/bundle.sh` in the RAUC container and signed with the development key `scratch/keys/rauc-dev/` (created on first use, never versioned, `SQ_RAUC_KEYS` overrides the directory; its certificate is copied to `scratch/cache/image/<worktree>/keyring.pem` and goes in the image as the keyring); on screen the bundle path, size and version. `cad`, never by default (rc 3 without `hw/cad/Dockerfile`): `hw/cad/build.py` in the CAD container (`bin/lib/cad.sh`, tag `melosik-cad:<hash>` of its Dockerfile and `requirements.txt`, no network, worktree read-only): one STEP and one STL in print orientation per part, a STEP of the assembly and the PNG views, in `hw/cad/build/` (ignored by git); it runs the checks of `hw_cad`, and compares the envelopes with the manufacturer models found in `hw/vendor/`. `pcb`, never by default (rc 3 without a board in `hw/pcb/`, rc 2 when a board misses its project, schematic or layout): for each board, in `scratch/cache/target/<worktree>/pcb/<board>/`, `fab/` (the files to order, [below](#circuit-boards)), the schematic in PDF, the STEP and a picture of each face, made by `kicad-cli` in the KiCad container (`bin/lib/kicad.sh`, official `-full` image, which has the 3D models, pinned by digest, 1.45 GB to download, 7.55 GB once unpacked, pulled when it is not there; no network, worktree read-only) |
| `bin/test <worktree> [test…]` | all tests, or the named ones; same display, the duration of each, plus the summary. It keeps off the cores of the bench while a `bin/verify` runs ([Beside a verification](#beside-a-verification)) |
| `bin/test <worktree> <suite> --only <filter>` | the tests of `rust_test`, `lms_bench` or `lms_long` whose name contains the filter (letters, digits, `_` and `:`); another suite refuses the option (rc 2), a filter that matches no test is a failure (rc 1). `rust_test` then measures no coverage. The last line says that it was a part of the suite, the log is `<suite>-only`. `bin/verify` never uses it, and is red when its bench step ran only a part |
| `bin/fmt <worktree>` | `cargo fmt` of `src/app` and `src/bridge`, in place; `bin/test` only checks them |
| `bin/verify [--report] <worktree> [--no-bench]` | build, tests, advisories and mutants on the committed SHA; one-page `scratch/verify/melosik-<sha>/summary.md` whose rows are build, binaries, tests, UI captures (count and path, or why there are none; not a failure), coverage, LMS bench, advisories, mutants, cargo-mutants on the diff, then the duration of each step; `--no-bench` leaves the LMS bench out: the summary says so, the verdict is partial and the SHA is not marked verified, so a later full run redoes it; does nothing if this SHA is already verified; refuses a tree with uncommitted or untracked files, before the run and after it, a SHA being verified by another run, and a worktree whose `bin/` differs from its own. `--report` then tells GitHub the result ([Report](#report-to-github)) |

Exit codes: 0 ok, 1 failing tests, 2 broken build or usage, 3 nothing to do locally. For
`bin/verify`, 3 also means INCOMPLETE: everything else passed but the advisory database could
not be fetched (network); that result is not cached, the next run redoes the SHA. 130,
for `bin/test` and `bin/verify`: interrupted, its containers removed, no result. With `--report`, 2 also means that GitHub was
told nothing: commit not pushed, `gh` missing or refused, or a branch that changes the workflow
or the gate.

`bin/build` and `bin/verify` refuse to start (rc 2) under 25 GiB (25600 MiB) free for
`scratch/`, and name the largest caches left without a worktree: nothing is deleted. One full
verification, measured on 2027-01-02, takes 19948 MiB of build cache and 765 MiB of results for
its SHA; the rest is a margin for what was not measured (temporary files, container layers). A
SHA already verified is still served, and CI (`GITHUB_ACTIONS`) is not held. Only the file
system of `scratch/` is checked: docker's data folder, if it is on another one, is not.
`bin/build --target cad` or `pcb` alone is not held: the floor comes from a full verification.
A red `bin/verify` is not kept for the SHA, so the next run redoes it, when less than 1 GiB is
free at its end or when a failed step says "No space left on device" (in any case), itself or in
a log it names; `summary.md` then says so. Its exit code does not change, and `--report` tells
GitHub nothing. The whole result is released, even if another step has a real defect: the price
is one more run. Nothing is kept either when `summary.md` cannot be written.

A power cut or a `kill -9` leaves the lock of the SHA, `scratch/verify/melosik-<sha>.lock`: the
next `bin/verify` of that SHA says that its process is gone and takes it over. Its steps hold the
lock too: after a `kill -9` of `bin/verify` alone, the answer stays "verify already running" until
they end. A lock without an `owner` file names no process: an older `bin/verify` made it, or a run
was cut in the instant between the folder and its `owner`, when it started or when it ended. It
stays refused: `rmdir` it when no `bin/verify` of that SHA runs.
`scratch/verify/owners.lock` and `bench.lock` end with their process and are never to be removed.

Binaries: `scratch/cache/target/<worktree>/<triple>/release/melosik`; bridge firmware:
`scratch/cache/target/<worktree>-bridge/thumbv6m-none-eabi/release/melosik-{bridge,i2c-scan}-{grb,rgb}.uf2`.

UI captures: `bin/test` writes them to `scratch/cache/target/<worktree>/captures/`, where the
next run overwrites them. `bin/verify` copies that folder to
`scratch/verify/melosik-<sha>/captures/`, the stable path for a given commit.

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
- `-jN` or `SQ_JOBS` sets `CARGO_BUILD_JOBS` (default 16, see `docs/rules/build.md`; a
  `bin/verify` that runs its steps side by side sets it from the cores of the step).

## Current tests (`bin/lib/tests.sh`)

| Test | Checks |
|---|---|
| `hw_plan` | `hw/enclosure-a/plan.py --check`: enclosure A clearances ≥ 1 mm, drawing sheets of the page up to date |
| `hw_acoustics` | `hw/acoustics/speaker_box.py --check`: the speaker model matches its analytical cases and the protection limits hold |
| `hw_cad` | `hw/cad/check.py` in the CAD container, on the 3D model of enclosure A, with its drawer and with the one of the radio without a battery: the acoustic chamber is closed once its openings are plugged, its net volume is within 5 % of the target, no two solids (parts and component envelopes) overlap or come closer than 1 mm except the contacts listed in `CONTACTS`, each part fits the bed of the printer (`BED` in `hw/cad/params.py`), each STL is closed and manifold, and `plan.py --check` passes on the same dimensions. The bodies without an option are checked the same way, on what the option changes, and their top is closed there; the drawer without a battery is checked in each of them. On that drawer, the clearances and the path of every screwdriver are measured on its exported mesh. Overhangs beyond 45° are reported, not blocking. The manufacturer models are not needed |
| `hw_pcb` | `bin/lib/test_pcb.py`, offline, then the boards of `hw/pcb/`, about 5 s each ([below](#circuit-boards)): no ERC nor DRC error, a layout that follows its schematic, a committed `fab/` that matches the sources, no private data. Warnings, excluded violations and the checks that KiCad ignores by default are listed in the log; any other ignored check is an error. In the official image without the 3D models, 0.82 GB to download, 3.5 GB once unpacked. Without a board it says so, is green, and pulls no image |
| `docs_links` | relative links of the `.md` files in the root, `docs/`, `hw/`, `src/`, `bin/` (except archives) |
| `docs_html` | opening and closing tags of `docs/concept/index.html` |
| `rust_fmt` | `cargo fmt --all --check` |
| `rust_lint` | `cargo clippy --workspace --all-targets --locked -- -D warnings`: any warning is red |
| `rust_test` | the workspace tests, run once under cargo-llvm-cov; blocking threshold of 90 % of lines (`SQ_COVERAGE_MIN` in `bin/lib/rust.sh`); missing lines listed in the log; red if an exclusion has no reason |
| `rust_noopus` | `cargo test -p melosik-player --no-default-features --locked`: the player built without the `opus` feature (no `ops` capability, the Opus letter refused), outside coverage |
| `rust_licenses` | `cargo deny check licenses bans sources` with `src/app/deny.toml`: licenses compatible with GPL-3.0-or-later, crates.io only, no wildcard version |
| `rust_deps` | `bin/lib/check_deps.py` on `cargo metadata --no-deps`: workspace edges inside the allowed graph, tokio as a normal dependency only in net, linux and the binary, Slint only in ui, the binary and `tools/`, testkit as a dev-dependency only, the `fake` feature of melosik-hal enabled by every testkit and `tools/` edge and by no normal or build edge of a product crate; its own tests (`bin/lib/test_check_deps.py`, one rejected case per rule) run first |
| `rust_notices` | `src/app/notices/test_notices.py`, then `notices.py` for the three targets: each file is made and held against what `cargo tree` links for that target; a linked crate without a licence text is an error that names it |
| `app_config` | the host release binary (same build as `bin/build --target host`), run in the container: `--check-config` on `src/system/melosik/enclosure-a.toml` and `src/app/config/desktop.toml`; the `--print-default-config` output is one of the toml blocks of `docs/software/config.md`, verbatim; `--check-config` on each other block of that doc (`bin/lib/config_blocks.py`). Red, never skipped, when a file, the defaults block or the examples are missing. The crates' own tests read nothing outside `src/app` |
| `image_check` | `src/system/scripts/test_image.py`: the board image checker on a fixture rootfs built from the overlay and `post-build.sh`; the good fixture passes, each broken one (partition overlap, rootfs read-write, a service writing outside `/data`, missing library, wrong config, bad modes, `supervise` not run again by init or not naming the same files as `S99melosik`, and on a fixture device tree: an input node or key code missing, an encoder line not muxed or taken, a missing I2C device or kernel driver, a button ladder where a key sits farther from rest than `KEY_POWER`, an unreadable `--dts`, `--input-codes` or `--kernel-config`…) fails on its own message |
| `ui_slint` | `bin/lib/check_slint.py` on `src/app/crates/melosik-ui/ui`: pixel values only in `theme.slint`, as `out` tokens worth `N px * scale`; every `font-size` from a `Theme.fs-*` token, those tokens at least 28 px and `touch` at least 88 px at scale 1; imports only from the ui folder, never renamed, no `std-widgets`, one `global Theme`; `TouchArea` only in `components.slint`, and a tappable component never sized under `Theme.touch` where it is defined, used, inherited or named, nor inside an element sized under it (limits: `docs/software/ui.md`); its own tests (`bin/lib/test_check_slint.py`) run first |
| `ui_captures` | `melosik-capture`, host release build run in the container: every screen state of `melosik-ui/src/scenes.rs` at 720×720, 480×480, 1080×1080, 1280×400 and 800×480, as PNG in `scratch/cache/target/<worktree>/captures/`; red if a state fails to render |
| `bridge_fmt` | `cargo fmt --all --check` in `src/bridge` |
| `bridge_lint` | clippy `-D warnings` on `melosik-bridge-core` and the update tool `melosik-bridge-update` (host, all targets) and on the firmware for `thumbv6m-none-eabi`, with and without `led-rgb` |
| `bridge_test` | the `melosik-bridge-core` and `melosik-bridge-update` tests under cargo-llvm-cov, same `SQ_COVERAGE_MIN` threshold, without `main.rs` and `usb.rs` of the tool, which open the USB bus and the serial port; the firmware crate is hardware glue, checked by the bench protocol of `src/bridge/README.md` |
| `bridge_licenses` | `cargo deny check licenses bans sources` with `src/bridge/deny.toml` |
| `bridge_notices` | `src/bridge/notices/notices.py` for the firmware (`thumbv6m-none-eabi`) and the update tool (armv7): each file is made and held against what cargo links for that target |
| `bridge_version` | `src/bridge/test_version.sh`: the text of `version.sh` in a small git repository: a source of the firmware, a dependency or the number changes it, a commit, the tool or a doc does not |
| `bin_contract` | exit codes of `bin/build`, `bin/test` and the mut.json runner on a small crate in `scratch/tmp/bin-contract-<worktree>/`, made anew at each run: missing or unknown worktree (rc 2, nothing run), bad option, `--target bridge` without `src/bridge` (rc 3), clean crate, syntax error, armv7 glibc above the limit, `--target image` on a fake docker (image profile, image script with the keyring, bundle signed with a fixture key directory), `--target cad` without a model (rc 3) and on the fake docker, `--target pcb` the same way, lint warning, coverage under the threshold, exclusion without reason, killed, surviving, missing and hanging (timeout) mutants of mut.json, the same list run twice on the same sources, cargo-mutants `--in-diff` on a fixture repo with a surviving mutant, choice of the mutant runners from the flag and the file, in `docs/tasks/` and in `docs/archive/tasks/`, empty or unreadable mutant list refused, the CI cache pruning on a fixture (a dependency kept, a crate of the project removed), the stale cache folders (missing worktree or lock file refused with nothing dropped, dropped on the first run and on a changed lock file only). Then `bin/lib/test_bin_test.sh`, `bin/test` on a copy with a stub `docker`, `cargo`, `lscpu` and `taskset`: a part of a suite, the lock of the bench, a stopped run, the cores during a verification |
| `update_scripts` | `src/system/scripts/test_update.sh` in the RAUC container (dash, no network), with `rauc`, `fw_printenv`, `logger`, `sleep` and `reboot` stubbed on a fake root: `update` installs a newer bundle once, refuses an older, equal or malformed version, a non-https URL or one with a blank, and waits while the booted slot is not confirmed; `confirm-guard` reboots an unconfirmed slot only when another slot of `BOOT_ORDER` has tries left, the hardware watchdog no longer fed; `migrate-data`, killed during a migration, redoes only that step, ignores a stale `.format.tmp`, keeps a newer format and stops on a failed migration; then `test_supervise.sh`, run under dash and under BusyBox ash with fake apps: `supervise` learns from the ready file that the app runs, kills a start that never gets there, restarts an app that ends, and reboots the board when the app survives KILL, not before 5 minutes of uptime, the hardware watchdog no longer fed before a `sync` that may hang; a new `supervise` takes over the app left by the previous one; `S99melosik stop` keeps both stopped until `start`; then `test_bridge.sh`, under the same two shells with a fake tool: `S98bridge` ends with 0 whatever the tool answers, kills one that hangs, and does not wait for the log |
| `rauc_bundle` | `src/system/scripts/test_bundle.sh` in the RAUC container (`src/system/container/rauc/Dockerfile`, RAUC built from its pinned release, tag `melosik-rauc:<hash>`, `bin/lib/rauc.sh`, no network): a bundle made by `bundle.sh` passes `rauc info` with its own certificate and carries the `compatible` of `system.conf`, the verity format, the version and both images; a bundle signed by another key, an unsigned squashfs and a truncated signature are refused, each on RAUC's own reason; a plain bundle, valid otherwise, is refused under the board's `system.conf`; a version with a shell character is refused |
| `lms_ctl` | `bin/lib/test_lms_bench.sh`, offline with a fake `docker`: the bench control loop accepts only `restart-lms`, `start-player <mac> [-a 16|32] [-r <rate>]` and `stop-player <mac>`, refuses anything else (bad MAC, bad name, symlink, FIFO, directory, oversize, NUL, unknown verb), times out an action, stops on `down` (KILL if TERM is ignored) and after its TTL, cleans up this run only, by label, runs a private copy of itself, cuts LMS answers at 1 MiB, tags the bench image by file names and contents |
| `verify_contract` | `bin/lib/test_verify.sh`: `bin/verify` on a copy with stub steps and a stub `docker`, `gh` and `lscpu`. The split of the cores; every test in one lane and one only; same table of results side by side and one after the other; a red, missing or killed step is red; partial and complete results, their reuse, the refusals, an interrupted run; a bench step that ran nothing or only a part; the locks it holds; what `--report` sends and when it sends nothing; the paths that need the LMS bench |
| `ci_gate` | `bin/lib/test_pr_gate.py`, offline: the decisions of the CI workflow (`bin/lib/pr_gate.py`). Which status of the PC counts, how long it is waited for, and the verdict of `merge-gate` for each outcome of the jobs, for a PR of this repository, of a fork, and for `main` |
| `bin_shellcheck` | shellcheck, warnings included, on every shell script of `bin/`, in its own container (pinned by digest, no network) |
| `lms_bench` | not in the default list: `bin/lib/lms_bench.sh up`, the `#[ignore]` tests of `melosik-net/tests/lms_bench.rs` and `melosik/tests/lms_player.rs` with `--ignored` on the bench network, then `down` whatever the result, without the long group run ([LMS bench](../docs/software/tests.md#lms-bench)); red, never skipped, when the bench does not start. It takes the lock of the bench ([Beside a verification](#beside-a-verification)). `SQ_BENCH_LMS_LOG` sets LMS's log levels in its `--logging` form (`player.sync=debug`), refused by `up` otherwise; `down` keeps LMS's `server.log` in `SQ_BENCH_LOGS` (default `scratch/logs`) and prints its path |
| `image` | not in the default list: `src/system/scripts/image.py check` on the image of `bin/build --target image` (partitions, read-only fstab, no write outside `/data`, app and its libraries, board config, ownership and modes), and the board config against the image's `board.dts`, `input-event-codes.h` and kernel `.config`: input nodes and key codes, button ladders, encoder lines, I2C devices and their drivers, the lines, address and driver of the touch controller, the PCM timer behind a default sound card, the udev link of the light sensor; red when there is no image, or when the image predates these files (rebuild with `bin/build --target image`) |
| `lms_long` | not in the default list: the long group run of `melosik/tests/lms_player.rs` alone on the LMS bench, Melosik and the reference squeezelite in one sync group for about six minutes, up to sixteen on a loaded host ([group offset](../docs/software/tests.md#group-offset)); run by `bin/verify` and the CI job `lms-bench` after `lms_bench`, under the same lock |
| `hw_pcb_kicad` | not in the default list, it needs the KiCad image even in a tree without a board: `bin/lib/test_pcb_kicad.sh`, the checks of `hw_pcb` and `--target pcb` with the real KiCad on the small board of `bin/lib/testdata/pcb/`. Green as it is, red with a short circuit, an open pin, a layout that does not follow its schematic, an old `fab/`, a path of a home folder, a comparison with the schematic that did not run, a short lowered to "warning", or a short or an unconnected item hidden by an ignored check. About 1 min; it belongs in the validation steps of any PR that touches `bin/lib/kicad*.sh`, `pcb.py` or the digest of an image, since nothing else runs these checks with the real KiCad |

Coverage exclusions: `src/app/coverage-exclude.txt`, one regex per line on the source path,
each right under a comment that gives its reason. The same files are excluded from cargo-mutants in
`src/app/.cargo/mutants.toml`.

Security advisories need the network and change without any commit: `bin/verify` checks them
(`cargo deny fetch db`, then the offline `cargo deny --frozen check advisories` in `src/app` and
in `src/bridge`), `bin/test` does not. Duplicate crate versions are reported as warnings (`multiple-versions = "warn"`).

## Steps side by side (`bin/verify`)

- From 16 hardware threads (`SQ_PARALLEL_MIN` in `bin/lib/lanes.sh`), the tests run in lanes,
  next to the mutants and the LMS bench. Below, one step after the other, without any limit.
- A lane holds the tests that share a Cargo profile folder: Cargo locks it, two of them at once
  would only wait. The bench still compiles in the folder of the debug lane, and either may wait
  for the other then. A test of `SQ_TESTS` named in no lane goes to the last one.
- Whole cores: a quarter is left to the other programs of the machine, a quarter goes to the
  bench alone when it runs, since it plays in real time, and the rest to the other steps. These
  run at the lowest priority, the tests before the build of the mutants.
- The output folder keeps one log per lane (`test-<lane>.txt`), `build.txt`, `bench.txt`,
  `mutants.txt` and `lanes.log`: the start, the end and the exit code of each lane, the bench
  included. `summary.md` keeps its order of rows.

## Beside a verification

- While a `bin/verify` runs with its bench on cores of its own, `bin/test` leaves these cores to
  it and uses all the others; without a verification it takes the whole machine. A `bin/test`
  already running when the verification starts moves off them within about two seconds, its
  containers included, and takes them back at the end. A machine under `SQ_PARALLEL_MIN` threads
  has no split.
- `bin/verify` tells it by a `flock` on its own `scratch/verify/melosik-<sha>.lock`: `bin/test`
  sees a verification only when both come from a `bin/` that has this lock.
- Not moved: `bin/build`, the build of an image, and a caller that gives its own `--cpuset-cpus`
  in `SQ_DOCKER_OPTS`. Nor `lms_bench` and `lms_long`, which keep the cores they started with: a
  move would disturb their measure, and the bench of the verification waits for them anyway.
- When Docker refuses to move a container, `bin/test` says it once per run in a line that starts
  with `warning:`, tries again, and the result of the tests does not change.
- There is one LMS bench at a time: `lms_bench`, `lms_long` and the bench of `bin/verify` take
  `scratch/verify/bench.lock`. The second one says that it waits, and its duration starts after
  the wait. `bin/verify` holds the lock for both suites and sets `SQ_BENCH_LOCKED` for them.

## Report to GitHub

- `bin/verify --report <worktree>` writes the commit status `pc/verify` on the pushed commit:
  `success` or `failure`, and whether the LMS bench ran. The status is public: it holds a fixed
  sentence, no path, no host name, no log.
- It decides about the bench itself: left out only when every path changed since `origin/main`
  is in `SQ_BENCH_EXEMPT` (`bin/lib/bench_rule.sh`). No `origin/main`, or any error: it runs.
- Nothing is told for an incomplete, partial or interrupted run.
- It refuses, before it runs or tells anything, a branch that changed one of `SQ_GATE_PATHS`
  (`bin/lib/report.sh`) since `origin/main`: such a branch decides itself whether the result of
  the PC is enough, so only the full CI verifies it.

## Mutants (`bin/verify`)

- `docs/tasks/<ID>.mut.json` (format: `docs/rules/tasks.md`) runs whenever the file exists,
  whatever the `mutation` flag of the task; with `mutation: true` and no file the run is red,
  as with an empty or unreadable list.
  `<ID>` is taken from the worktree name `.wt/<ID>-melosik`. The task file and `mut.json` are
  read from `docs/tasks/`, else from `docs/archive/tasks/`, where the closing commit moves
  them. Each mutant is applied to a mirror
  of `src/app` in
  `scratch/tmp/mutants-<worktree>/`, never to the worktree, then its `expect` tests run. The
  files of the mirror take the date of the copy: with the dates of the worktree, a second run
  would keep the build of the last mutant.
  Killed if one of them fails; a survivor, a missing `old` or a mutant that does not compile
  turns verify red. The build is not bounded; the tests then run under `timeout` inside the
  container: 180 s per mutant (`SQ_MUT_TIMEOUT`), 900 s for the run without a mutant. A mutant
  past its bound is reported `killed (timeout)` and counted as killed, as cargo-mutants does;
  the run without a mutant past its bound is an error.
- With `mutation: true` only, cargo-mutants on the lines of `src/app` changed since the merge base with `SQ_BASE`
  (default `main`) (`--in-diff`), four workers.
  Its survivors are listed in summary.md and judged by the review (`docs/rules/review.md`);
  they do not change the exit code by themselves. Output in
  `scratch/cache/target/<worktree>/mutants.out/`.

Containers: `-u $(id -u):$(id -g)`, HOME and caches shared in `scratch/cache/`, label
`melosik.task=<worktree>`, name `melosik-<worktree>-<pid>-<random>`. Those of a `bin/test` also
carry `melosik.test=<pid>-<random>`: a run stopped by Ctrl-C or TERM removes them, and no other
of the same worktree. Cleanup by label, never by image. The image carries `melosik.image=rust` (`cad` for the CAD one).

## Circuit boards

A board is a folder `hw/pcb/<board>/` (lower case, digits, `-` and `_`) with one KiCad project, its
schematic and its layout under the same name, and `fab/`, which holds the files sent to JLCPCB and
nothing else. A board without a part to place is ordered bare: its `fab/` holds the archive alone.

| File | Content |
|---|---|
| `<board>-gerbers.zip` | Gerber and drill files |
| `<board>-bom.csv` | `Comment`, `Designator`, `Footprint`, `LCSC Part #` |
| `<board>-cpl.csv` | `Designator`, `Mid X`, `Mid Y`, `Layer`, `Rotation` |

- `bin/build <worktree> --target pcb` makes them; copy its `fab/` over the committed one after each
  change of the board. `hw_pcb` makes them again and compares, the dates and the KiCad version of
  the headers left out.
- The part number of JLCPCB is the symbol field `LCSC` (`C25804`), required on every placed part.
- A part soldered by hand: tick "Exclude from position files" in its symbol, then update the layout
  from the schematic. It leaves both CSV files; when all do, neither file is made, and the board is
  ordered bare. A part not fitted: "Do not populate".
- JLCPCB turns some footprints by 90 or 180 degrees against KiCad. Nothing corrects it here: check
  the preview of the order.
- Errors whatever their severity in KiCad: an unconnected item, a difference between schematic and
  layout, a short, two tracks or two zones that cross, a clearance or hole clearance too small,
  copper too close to the edge. Any other violation lowered to "warning" is listed, not red. A
  violation is accepted by excluding it in KiCad, with its reason as comment.
- The DRC passes only if `kicad-cli` prints `Found N schematic parity issues`. When it skips the
  comparison with the schematic it still ends with rc 0, and its report looks like one without a
  difference.
- A check set to "ignore" is an error, except those that KiCad ignores in a new project
  (`IGNORED_BY_DEFAULT` in `bin/lib/pcb.py`): its violations would be in no report. So is a custom
  rule (`.kicad_dru`) with `(severity ignore)`, which hides even a short.
- A project, a layout or a `fab/` under `hw/pcb/` that belongs to no board is an error. Sub-sheets,
  shared footprints and 3D models may be in folders of their own.
- Private data is looked for in every text file of `hw/pcb/` and in the archives: path of a home
  folder or of a mounted disk, name of the user (account and git name, so only on the machine of
  the author; that of the owner of the repository everywhere), e-mail address. Only the exact
  text `github.com/raoulh/melosik` is accepted, for the silkscreen: `https://` before it or a longer
  path is an error. Paths use `${KIPRJMOD}` and `${KICAD10_3DMODEL_DIR}`. Not searched: file names,
  binary files such as pictures and PDF, and what KiCad embeds compressed in its files.

## CI (`.github/workflows/verify.yml`)

- On `ubuntu-24.04`, for PRs to `main` and pushes on `main`: `pc-status` looks for the status
  `pc/verify` of the head, for two minutes at most. Then two jobs in parallel, skipped when it
  is green: `verify` runs `bin/verify --no-bench` (limit 120 min), `lms-bench` runs
  `bin/test <checkout> lms_bench lms_long` (limit 75 min). `contents: read`, no secret, actions
  pinned by commit SHA; `statuses: read` for the two small jobs.
- `merge-gate` always runs and gives the only result a merge waits for: green when the PC is
  green or when both jobs passed; red when either job failed, or when the PC is red even if both
  passed. It reads the status again, so a result told during the run counts.
- The status is neither looked for nor used on `main` and for a PR from a fork: both jobs run.
  Only the latest status on this very SHA counts. One that no user account wrote is an error, and
  the gate is red: read as absent, it would hide a red result of the PC.
- A new push cancels the CI of its PR. Each commit of `main` has its own run, never cancelled.
- A skipped job counts as passed for the branch protection of GitHub: `main` must require
  `merge-gate`, not the two jobs.
- Checkout by `git` in shell, not `actions/checkout`, which initialises a SHA-1 repository.
  A PR is checked out at its head (fetched by its SHA, checked against
  `pull_request.head.sha`), not at its merge with `main`.
- The runner builds the images from the Dockerfiles. Both jobs restore `scratch/cache` (cargo
  registry, target dirs, and the images of the current commit, `sq_current_images`: Rust, RAUC,
  CAD and bench, via `docker save`). The pinned LMS image is not cached: pulled by digest it has
  no tag, and `docker save` then writes no name, so after a `docker load` it is pulled again.
  A restore or load that fails or times out leaves the job cold, not red: the half-extracted
  folders are removed.
- Only a push on `main` saves the cache, from the job `verify`; a PR restores it. A PR is
  therefore cold until `main` has saved a cache, and a PR never evicts `main`'s entry. Without
  a cache `lms-bench` builds the Rust image and the dependencies itself.
- GitHub drops an entry past 10 GB, so before saving (`bin/lib/ci.sh`): the job builds what
  the bench needs (`bench-deps`), removes what the project's own crates produced, the binaries
  and the coverage data (`prune`), and prints the compressed size, with a warning above 9 GB.
  Incremental compilation is off (`CARGO_INCREMENTAL=0`). Cargo never removes old crates, so a
  changed Dockerfile or lock file starts the build and registry folders again (`stamp`). None
  of these steps turns the job red.
- Exit 3 (advisories unavailable, INCOMPLETE) turns the CI red: re-run it.
- The mutants of a `mut.json` file or of a `mutation: true` task run on 4 vCPUs within the 120-minute timeout of the job `verify`.
- Task id: a folder not named `SQ-<n>-melosik` takes it from `SQ_TASK_ID`, set from a branch
  `sq-<n>-…`. Without an id (push on `main`), the mutant rows say "not run".
- `bin/verify` appends its summary to `$GITHUB_STEP_SUMMARY` and prints it on stdout (bounded)
  under Actions; it carries the tail of each red step. A failed or cancelled job uploads
  `scratch/verify` and `scratch/logs` (the full step logs, where a panic message or an
  assertion can be read) as an artifact, kept 7 days; `lms-bench` uploads its own.
- Pushes: the session pushes `sq-*` branches, opens their PRs and merges them once `merge-gate`
  is green; `main` is never pushed directly (D-32, D-58, `docs/rules/merge.md`). A branch behind
  `main` is updated by a merge.
