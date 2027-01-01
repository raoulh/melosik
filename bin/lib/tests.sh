# shellcheck shell=bash
# Test registry for bin/test: one t_<name> function per test, run with the worktree as $1.
# shellcheck source=rust.sh
. "$SQ_LIB/rust.sh"

SQ_TESTS="hw_plan hw_acoustics hw_cad hw_pcb docs_links docs_html rust_fmt rust_lint rust_test rust_noopus rust_licenses rust_deps rust_notices app_config image_check update_scripts rauc_bundle ui_slint ui_captures bridge_fmt bridge_lint bridge_test bridge_licenses bridge_notices bridge_version bin_contract lms_ctl verify_contract ci_gate bin_shellcheck"

# The suites that take --only. Its filter goes in SQ_ONLY, never read from the environment: it
# would turn a complete run into a part of one.
SQ_ONLY_SUITES="rust_test lms_bench lms_long"
SQ_ONLY=

# sq_part <cmd…>: cargo test passes when no test has the name asked for.
sq_part() {
    local status
    "$@" | awk '{ print; fflush() } /^test result: / { ran += $4 + $6 } END { exit !ran }'
    status=("${PIPESTATUS[@]}")
    [ "${status[0]}" -eq 0 ] || return 1
    [ "${status[1]}" -eq 0 ] || { echo "FAILED: no test has a name with $SQ_ONLY"; return 1; }
}

t_hw_plan()    { python3 -I "$1/hw/enclosure-a/plan.py" --check; }
t_hw_acoustics() { python3 -I "$1/hw/acoustics/speaker_box.py" --check; }
t_hw_cad() {
    # shellcheck source=cad.sh
    . "$SQ_LIB/cad.sh"
    sq_cad "$1" "$SCRATCH/cache/cad/$(basename "$1")" python3 check.py
}
t_hw_pcb() {
    python3 -I "$SQ_LIB/test_pcb.py" || return 1
    # shellcheck source=kicad.sh
    . "$SQ_LIB/kicad.sh"
    sq_pcb_check "$1"
}
# Not in SQ_TESTS: it needs the KiCad image, several GB, even in a tree without a board.
t_hw_pcb_kicad() { bash "$SQ_LIB/test_pcb_kicad.sh" "$1"; }
t_docs_links() { python3 -I "$SQ_LIB/check_links.py" "$1"; }
t_docs_html()  { python3 -I "$SQ_LIB/check_html.py" "$1/docs/concept/index.html"; }

t_rust_fmt()  { sq_rust "$1" cargo fmt --all --check; }
t_rust_lint() { sq_rust "$1" cargo clippy --workspace --all-targets --locked -- -D warnings; }

# Tests run once under instrumentation; both reports reuse the profile data. The clean drops
# the profiles and objects of earlier runs (a moved file would be counted twice), not the deps.
t_rust_test() {
    local wt=$1 name re json rc
    if [ -n "$SQ_ONLY" ]; then
        sq_part sq_rust "$wt" cargo test --workspace --tests --locked --no-fail-fast -- "$SQ_ONLY" || return 1
        echo "summary: coverage not measured"
        return 0
    fi
    name=$(basename "$wt")
    re=$(sq_coverage_exclude "$wt") || return 1
    json=$SCRATCH/cache/target/$name/coverage.json
    rm -f "$json"
    sq_rust "$wt" cargo llvm-cov clean --workspace || return 1
    sq_rust "$wt" cargo llvm-cov --no-report --workspace --locked || return 1
    sq_rust "$wt" cargo llvm-cov report ${re:+--ignore-filename-regex "$re"} --show-missing-lines || return 1
    sq_rust "$wt" cargo llvm-cov report ${re:+--ignore-filename-regex "$re"} --json --summary-only \
        --output-path "/cache/target/$name/coverage.json" --fail-under-lines "$SQ_COVERAGE_MIN"
    rc=$?
    [ -f "$json" ] && python3 -I "$SQ_LIB/coverage_summary.py" "$json" "$SQ_COVERAGE_MIN"
    [ $rc -eq 0 ] || { echo "FAILED: coverage below ${SQ_COVERAGE_MIN}% of lines (rc=$rc)"; return 1; }
}

# The default build has Opus: this runs the player's side with the feature off.
t_rust_noopus() { sq_rust "$1" cargo test -p melosik-player --no-default-features --locked; }

# Advisories need the network and change without any commit: bin/verify checks them.
t_rust_licenses() { sq_rust "$1" cargo deny --locked check licenses bans sources; }

# The allowed dependency graph: its own tests first, then the real workspace.
t_rust_deps() {
    local wt=$1 name json
    name=$(basename "$wt")
    json=$SCRATCH/cache/target/$name/metadata.json
    python3 -I "$SQ_LIB/test_check_deps.py" || return 1
    sq_rust "$wt" cargo metadata --format-version 1 --no-deps --locked >"$json" || return 1
    python3 -I "$SQ_LIB/check_deps.py" "$json"
}

# The notices of the three targets, each held against what cargo tree links for it.
t_rust_notices() {
    local wt=$1 name t out
    name=$(basename "$wt")
    python3 -I "$wt/src/app/notices/test_notices.py" || return 1
    for t in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf; do
        out=/cache/target/$name/notices-check/$t.txt
        sq_rust "$wt" python3 -I notices/notices.py --target "$t" --out "$out" || return 1
        sq_rust "$wt" python3 -I notices/notices.py --target "$t" --check "$out" || return 1
    done
}

# The files the crates may not read (board config, contract doc) checked with the host
# release binary, run in the container where its libraries are. Same build as bin/build host.
t_app_config() {
    local wt=$1 name triple out bin f
    name=$(basename "$wt")
    triple=$(uname -m)-unknown-linux-gnu
    out=$SCRATCH/cache/target/$name/config-check
    bin=/cache/target/$name/$triple/release/melosik
    sq_rust "$wt" cargo build --release --locked --target="$triple" || return 2
    rm -rf "$out" && mkdir -p "$out" || return 2
    sq_rust "$wt" "$bin" --print-default-config >"$out/default.toml" || return 1
    python3 -I "$SQ_LIB/config_blocks.py" "$wt/docs/software/config.md" "$out/default.toml" "$out" || return 1
    for f in src/system/melosik/enclosure-a.toml src/app/config/desktop.toml; do
        [ -f "$wt/$f" ] || { echo "FAILED: $f not found"; return 1; }
        sq_rust "$wt" "$bin" --config "/work/$f" --check-config || { echo "FAILED: $f"; return 1; }
    done
    for f in "$out"/example-*.toml; do
        n=${f##*example-}; n=${n%.toml}
        sq_rust "$wt" "$bin" --config "/cache/target/$name/config-check/$(basename "$f")" --check-config ||
            { echo "FAILED: docs/software/config.md block at line $n"; return 1; }
    done
}

# The board image checker, on a fixture rootfs built from the overlay and the post-build script.
t_image_check() { python3 -I "$1/src/system/scripts/test_image.py"; }

# Size rules of the .slint files: its own tests first, then melosik-ui.
t_ui_slint() {
    python3 -I "$SQ_LIB/test_check_slint.py" || return 1
    python3 -I "$SQ_LIB/check_slint.py" "$1/src/app/crates/melosik-ui/ui"
}

# Every screen state at every size, rendered headless: a state that fails to render is red.
# The PNGs stay in the task cache; the verify run keeps them per SHA.
t_ui_captures() {
    local wt=$1 name triple out tool expected got
    name=$(basename "$wt")
    triple=$(uname -m)-unknown-linux-gnu
    out=$SCRATCH/cache/target/$name/captures
    tool=/cache/target/$name/$triple/release/melosik-capture
    sq_rust "$wt" cargo build --release --locked --target="$triple" -p melosik-capture || return 2
    rm -rf "$out" && mkdir -p "$out" || return 2
    expected=$(sq_rust "$wt" "$tool" --count) || return 2
    expected=${expected//[[:space:]]/}
    sq_rust "$wt" "$tool" "/cache/target/$name/captures" || return 1
    # Two scenes with the same name would overwrite each other's PNGs.
    got=$(find "$out" -name '*.png' | wc -l)
    echo "captures: $out ($got files, $expected expected)"
    [ "$got" -eq "$expected" ] && [ "$got" -gt 0 ]
}

# The RP2040 bridge: its core crate runs on the host, the firmware only builds for
# thumbv6m-none-eabi, once per LED colour order.
sq_bridge() { SQ_RUST_DIR=bridge sq_rust "$@"; }
t_bridge_fmt() { sq_bridge "$1" cargo fmt --all --check; }
t_bridge_lint() {
    local wt=$1
    sq_bridge "$wt" cargo clippy --all-targets --locked -- -D warnings || return 1
    sq_bridge "$wt" cargo clippy --release -p melosik-bridge --target thumbv6m-none-eabi --locked \
        -- -D warnings || return 1
    sq_bridge "$wt" cargo clippy --release -p melosik-bridge --target thumbv6m-none-eabi --locked \
        --features led-rgb -- -D warnings
}
# The firmware is hardware glue, validated by the protocol of src/bridge/README.md; the
# logic it runs lives in the core crate, held to the same threshold as src/app. So is the update
# tool, but for its two files that open the USB bus and the serial port, replaced by a fake.
t_bridge_test() {
    local wt=$1 rc name json glue='update/src/(main|usb)\.rs$'
    local pkgs=(-p melosik-bridge-core -p melosik-bridge-update)
    name=$(basename "$wt")-bridge
    json=$SCRATCH/cache/target/$name/coverage.json
    rm -f "$json"
    sq_bridge "$wt" cargo llvm-cov clean --workspace || return 1
    sq_bridge "$wt" cargo llvm-cov "${pkgs[@]}" --locked --show-missing-lines \
        --ignore-filename-regex "$glue" --fail-under-lines "$SQ_COVERAGE_MIN"
    rc=$?
    sq_bridge "$wt" cargo llvm-cov report "${pkgs[@]}" --json --summary-only \
        --ignore-filename-regex "$glue" \
        --output-path "/cache/target/$name/coverage.json" >/dev/null
    [ -f "$json" ] && python3 -I "$SQ_LIB/coverage_summary.py" "$json" "$SQ_COVERAGE_MIN" |
        sed 's/^summary: coverage/summary: bridge coverage/'
    [ $rc -eq 0 ] || { echo "FAILED: bridge tests or coverage below ${SQ_COVERAGE_MIN}% of lines (rc=$rc)"; return 1; }
}
t_bridge_licenses() { sq_bridge "$1" cargo deny --locked check licenses bans sources; }
t_bridge_notices() {
    local wt=$1 t out
    for t in thumbv6m-none-eabi armv7-unknown-linux-gnueabihf; do
        out=/cache/target/$(basename "$wt")-bridge/notices-check/$t.txt
        sq_bridge "$wt" python3 -I notices/notices.py --target "$t" --out "$out" || return 1
        sq_bridge "$wt" python3 -I notices/notices.py --target "$t" --check "$out" || return 1
    done
}
t_bridge_version() { sh "$1/src/bridge/test_version.sh"; }

t_bin_contract() {
    local rc=0
    bash "$SQ_LIB/bin_contract.sh" "$1" || rc=1
    bash "$SQ_LIB/test_bin_test.sh" "$1" || rc=1
    return "$rc"
}

# The bench control loop against a fake docker: offline.
t_lms_ctl() { bash "$SQ_LIB/test_lms_bench.sh" "$1"; }

# bin/verify on stub steps, and the decision of the pull request workflow: offline.
t_verify_contract() { bash "$SQ_LIB/test_verify.sh" "$1"; }
t_ci_gate() { python3 -I "$SQ_LIB/test_pr_gate.py"; }

# The Alpine variant, for its shell.
SQ_SHELLCHECK_IMAGE=koalaman/shellcheck-alpine:v0.11.0@sha256:9955be09ea7f0dbf7ae942ac1f2094355bb30d96fffba0ec09f5432207544002

# One file at a time, or the files given together are read as sourced by each other. SC2034 is a
# variable the sourcing script reads.
t_bin_shellcheck() {
    docker run --rm "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --network none \
        --label "melosik.task=$(basename "$1")" -v "$1:/work:ro" -w /work/bin \
        "$SQ_SHELLCHECK_IMAGE" sh -c '
            rc=0
            for f in build test verify fmt lib/*.sh; do
                shellcheck -S warning -e SC2034 "$f" || rc=1
            done
            exit $rc'
}

# Not in SQ_TESTS: needs Docker images and runs for minutes; bin/verify runs it, and in CI the
# job lms-bench. The tests are built first on the default network, the bench network has no way out.
SQ_BENCH_TESTS=(-p melosik-net -p melosik --test lms_bench --test lms_player)
# The group offset held over minutes, left to t_lms_long.
SQ_BENCH_LONG=melosik_holds_its_group_offset_over_minutes

# Panic messages of the bench tests that start with this concluded "the host was too loaded to
# measure" (lms_player.rs, LOAD_VERDICT). Only those are run again; the thresholds are not touched.
SQ_LOAD_MARK='[bench-load]'
SQ_LOAD_RETRIES=${SQ_LOAD_RETRIES:-2}
# A try of the long run takes up to ten minutes: no retry starts past this many seconds.
SQ_LOAD_WINDOW=${SQ_LOAD_WINDOW:-1500}

# Test binaries a log must show, each from its "Running" line to its "test result:" line; 0 skips
# the check. A binary that never ran or died without a result hides tests behind a green rerun.
SQ_LOAD_BINARIES=0

# sq_load_verdicts <log>: the tests that failed in a cargo test log, one per line, if every one
# of them failed with a load verdict. Returns 1 (and prints nothing) otherwise, when no test
# is named as failed (a build error, a crash), or when a binary did not finish.
sq_load_verdicts() {
    local log=$1 names n
    awk -v want="$SQ_LOAD_BINARIES" '
        /^ *Running / { if (open) bad = 1; open = 1; run++ }
        /^test result:/ { if (open) { open = 0; done++ } }
        END { exit !(want == 0 || (!bad && !open && run == want && done == want)) }' "$log" || return 1
    # The names come from the list that ends the run of a binary: with --nocapture, the messages
    # of a test stand between its name and its FAILED. The first "failures:" opens the captured
    # messages, the last one the list, which has to name as many tests as the result counts.
    names=$(awk '
        /^failures:$/ { n = 0; next }
        /^    [^ ]/ { name[++n] = substr($0, 5) }
        /^test result: FAILED/ {
            match($0, /[0-9]+ failed/)
            if (substr($0, RSTART, RLENGTH) + 0 != n) bad = 1
            for (i = 1; i <= n; i++) print name[i]
        }
        END { exit bad }' "$log") || return 1
    [ -n "$names" ] || return 1
    while IFS= read -r n; do
        awk -v n="$n" -v mark="$SQ_LOAD_MARK" '
            want { if (index($0, mark) == 1) ok = 1; want = 0 }
            index($0, "thread \047" n "\047") == 1 && /panicked at/ { want = 1 }
            END { exit !ok }' "$log" || return 1
    done <<<"$names"
    printf '%s\n' "$names"
}

# sq_load_retry <log of the failed run> <scratch file> <runner...>: runs again, alone, each test
# that ended on a load verdict, as `runner <test name>`, at most SQ_LOAD_RETRIES times each
# within SQ_LOAD_WINDOW seconds. The scratch file belongs to the caller, who removes it.
# Returns 0 when they all pass; 1 when one stays red, when another test failed for another
# reason, or when the bounds are spent.
sq_load_retry() {
    local log=$1 out=$2 names name n rc start=$SECONDS why
    shift 2
    names=$(sq_load_verdicts "$log") || return 1
    : >"$out"
    while IFS= read -r name; do
        n=0
        while :; do
            if [ "$n" -ge "$SQ_LOAD_RETRIES" ] || [ $((SECONDS - start)) -ge "$SQ_LOAD_WINDOW" ]; then
                echo "FAILED: $name still too loaded after $n retries"
                echo "summary: lms bench: $name too loaded, still red after $n retries"
                return 1
            fi
            n=$((n + 1))
            why=$(grep -h -A1 "^thread '$name'.*panicked at" "$log" "$out" | grep -F "$SQ_LOAD_MARK" | tail -1)
            echo "RETRY $name: try $n of $SQ_LOAD_RETRIES after: ${why:0:200}"
            "$@" "$name" 2>&1 | tee "$out"
            rc=${PIPESTATUS[0]}
            [ "$rc" -eq 0 ] && break
            sq_load_verdicts "$out" >/dev/null || {
                echo "FAILED: $name failed again, not on load"
                echo "summary: lms bench: $name too loaded, then failed on retry $n"
                return 1
            }
        done
        echo "summary: lms bench: $name too loaded, passed on retry $n of $SQ_LOAD_RETRIES"
    done <<<"$names"
}

# Two benches at once would each measure the load of the other. The lock stays with descriptor 9
# and is free as soon as its last holder is dead; the file itself is never removed.
sq_bench_lock() {
    mkdir -p "$SCRATCH/verify" && exec 9>"$SCRATCH/verify/bench.lock" || return 1
    flock -n 9 && return 0
    echo "waiting for the LMS bench of another run"
    # In the background: bash runs a trap only once the command in the foreground has ended.
    flock 9 &
    wait "$!"
}

# sq_bench <worktree> <what> <cargo test args...> -- <test binary args...>
sq_bench() {
    local wt=$1 what=$2 bench=$SQ_LIB/lms_bench.sh net ctl rc args=() run=() extra=() log out
    shift 2
    while [ $# -gt 0 ] && [ "$1" != -- ]; do args+=("$1"); shift; done
    [ $# -gt 0 ] && shift
    run=("$@")
    # Each `--test` target is one binary the run must have finished. Adding `--lib`, or a test
    # name present in two `-p` packages, would break the count and turn every load verdict red.
    local bins=0 a
    for a in "${args[@]}"; do [ "$a" = --test ] && bins=$((bins + 1)); done
    # The long run's awk reads the per-minute lines only with --nocapture, retries included.
    [[ " ${run[*]} " == *" --nocapture "* ]] && extra=(--nocapture)
    sq_rust "$wt" cargo test "${args[@]}" --locked --no-run || return 1
    log=$(mktemp "${TMPDIR:-/tmp}/sq-bench.XXXXXX") || return 1
    out=$(mktemp "${TMPDIR:-/tmp}/sq-load-retry.XXXXXX") || { rm -f "$log"; return 1; }
    (
        # Interrupted or not, the bench goes down: LMS must not outlive the run.
        trap 'bash "$bench" "$wt" down >/dev/null 2>&1; rm -f "$log" "$out"' EXIT
        trap 'exit 130' INT TERM
        SQ_LOAD_BINARIES=$bins
        read -r net ctl <<<"$(bash "$bench" "$wt" paths)"
        # Its control loop outlives a killed run: it must not inherit the lock.
        bash "$bench" "$wt" up 9>&- || exit 1
        # Without --no-fail-fast cargo skips the test binaries after the first red one, and a
        # green retry of a load verdict would then hide tests that never ran.
        sq_bench_run() {
            SQ_BENCH_NET=$net SQ_BENCH_CTL=$ctl sq_rust "$wt" cargo test "${args[@]}" --frozen \
                --no-fail-fast -- --ignored --test-threads=1 "$@"
        }
        sq_bench_one() { sq_bench_run --exact "$1" "${extra[@]}"; }
        sq_bench_run "${run[@]}" 2>&1 | tee "$log"
        rc=${PIPESTATUS[0]}
        if [ $rc -ne 0 ] && sq_load_verdicts "$log" >/dev/null; then
            sq_load_retry "$log" "$out" sq_bench_one
            rc=$?
        fi
        trap 'rm -f "$log" "$out"' EXIT
        bash "$bench" "$wt" down || rc=1
        [ $rc -eq 0 ] || { echo "FAILED: $what (rc=$rc)"; exit 1; }
    )
}

t_lms_bench() {
    local run=(sq_bench "$1" "LMS bench tests" "${SQ_BENCH_TESTS[@]}" -- --skip "$SQ_BENCH_LONG")
    if [ -n "$SQ_ONLY" ]; then sq_part "${run[@]}" "$SQ_ONLY"; else "${run[@]}"; fi
}

# Not in SQ_TESTS either: one sync group for about six minutes, up to sixteen on a loaded host
# (three minutes left out, each waiting a minute more to be quiet, and those waiting minutes
# count too); run by the same callers as t_lms_bench. Its offsets per minute stay in the log even
# when it passes.
t_lms_long() {
    local status
    [[ $SQ_BENCH_LONG == *"$SQ_ONLY"* ]] || { echo "FAILED: no test has a name with $SQ_ONLY"; return 1; }
    # A renamed test matches nothing, and cargo passes a run of 0 tests.
    sq_bench "$1" "LMS long run" -p melosik --test lms_player \
        -- --exact "$SQ_BENCH_LONG" --nocapture |
        awk '{ print; fflush() } /^running 1 test$/ { ran = 1 } END { exit !ran }'
    status=("${PIPESTATUS[@]}")
    [ "${status[0]}" -eq 0 ] || return 1
    [ "${status[1]}" -eq 0 ] || { echo "FAILED: LMS long run ran no test"; return 1; }
}

# Not in SQ_TESTS: needs the image of bin/build --target image, 27 min of Buildroot cold
# (measured on 2026-12-19).
t_image() {
    local out bb n
    out=$SCRATCH/cache/image/$(basename "$1")
    [ -d "$out/rootfs-tree" ] || { echo "FAILED: no image in $out, run bin/build --target image"; return 1; }
    # A stale build tree of another BusyBox version would be compared by mistake: refuse.
    n=$(ls "$out"/buildroot/build/busybox-*/.config 2>/dev/null | wc -l)
    [ "$n" -le 1 ] || { echo "FAILED: $n BusyBox build trees in $out/buildroot/build, remove the stale ones"; return 1; }
    bb=$(ls "$out"/buildroot/build/busybox-*/.config 2>/dev/null)
    python3 -I "$1/src/system/scripts/image.py" check --tree "$out/rootfs-tree" \
        --listing "$out/rootfs.list" --env "$out/flash/env.img" --flash "$out/flash" \
        --config-ref "$1/src/system/melosik/enclosure-a.toml" --dts "$out/board.dts" \
        --input-codes "$out/input-event-codes.h" --kernel-config "$out/kernel/.config" \
        --busybox-fragment "$1/src/system/board/pico-ultra-w/busybox.fragment" \
        --busybox-config "${bb:-$out/buildroot/build/busybox/.config}" \
        --busybox-tested "$1/src/system/container/rauc/Dockerfile"
}

# The RAUC container is built once (a few minutes cold), then the run takes seconds.
t_rauc_bundle() {
    # shellcheck source=rauc.sh
    . "$SQ_LIB/rauc.sh"
    sq_rauc "$1" none sh /work/src/system/scripts/test_bundle.sh
}

# In the RAUC container: dash, and the BusyBox of the image, whose ash runs them on the board.
t_update_scripts() {
    # shellcheck source=rauc.sh
    . "$SQ_LIB/rauc.sh"
    sq_rauc "$1" none sh /work/src/system/scripts/test_update.sh
}
