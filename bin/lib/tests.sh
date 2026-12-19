# shellcheck shell=bash
# Test registry for bin/test: one t_<name> function per test, run with the worktree as $1.
# shellcheck source=rust.sh
. "$SQ_LIB/rust.sh"

SQ_TESTS="hw_plan docs_links docs_html rust_fmt rust_lint rust_test rust_noopus rust_licenses rust_deps app_config image_check update_scripts rauc_bundle ui_slint ui_captures bin_contract lms_ctl"

t_hw_plan()    { python3 -I "$1/hw/enclosure-a/plan.py" --check; }
t_docs_links() { python3 -I "$SQ_LIB/check_links.py" "$1"; }
t_docs_html()  { python3 -I "$SQ_LIB/check_html.py" "$1/docs/concept/index.html"; }

t_rust_fmt()  { sq_rust "$1" cargo fmt --all --check; }
t_rust_lint() { sq_rust "$1" cargo clippy --workspace --all-targets --locked -- -D warnings; }

# Tests run once under instrumentation; both reports reuse the profile data. The clean drops
# the profiles and objects of earlier runs (a moved file would be counted twice), not the deps.
t_rust_test() {
    local wt=$1 name re json rc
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
# The PNGs stay in the task cache for ui-reviewer.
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

t_bin_contract() { bash "$SQ_LIB/bin_contract.sh" "$1"; }

# The bench control loop against a fake docker: offline.
t_lms_ctl() { bash "$SQ_LIB/test_lms_bench.sh" "$1"; }

# Not in SQ_TESTS: needs Docker images and runs for minutes; bin/verify runs it. The tests are
# built first on the default network, the bench network has no way out.
SQ_BENCH_TESTS=(-p melosik-net -p melosik --test lms_bench --test lms_player)
# The group offset held over minutes, left to t_lms_long.
SQ_BENCH_LONG=melosik_holds_its_group_offset_over_minutes

# sq_bench <worktree> <what> <cargo test args...> -- <test binary args...>
sq_bench() {
    local wt=$1 what=$2 bench=$SQ_LIB/lms_bench.sh net ctl rc args=() run=()
    shift 2
    while [ $# -gt 0 ] && [ "$1" != -- ]; do args+=("$1"); shift; done
    [ $# -gt 0 ] && shift
    run=("$@")
    sq_rust "$wt" cargo test "${args[@]}" --locked --no-run || return 1
    (
        # Interrupted or not, the bench goes down: LMS must not outlive the run.
        trap 'bash "$bench" "$wt" down >/dev/null 2>&1' EXIT
        trap 'exit 130' INT TERM
        read -r net ctl <<<"$(bash "$bench" "$wt" paths)"
        bash "$bench" "$wt" up || exit 1
        SQ_BENCH_NET=$net SQ_BENCH_CTL=$ctl \
            sq_rust "$wt" cargo test "${args[@]}" --frozen -- --ignored --test-threads=1 "${run[@]}"
        rc=$?
        trap - EXIT
        bash "$bench" "$wt" down || rc=1
        [ $rc -eq 0 ] || { echo "FAILED: $what (rc=$rc)"; exit 1; }
    )
}

t_lms_bench() {
    sq_bench "$1" "LMS bench tests" "${SQ_BENCH_TESTS[@]}" -- --skip "$SQ_BENCH_LONG"
}

# Not in SQ_TESTS either: one sync group for about six minutes, up to sixteen on a loaded host
# (three minutes left out, each waiting a minute more to be quiet, and those waiting minutes
# count too); bin/verify runs it. Its offsets per minute stay in the log even when it passes.
t_lms_long() {
    local status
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
    local out
    out=$SCRATCH/cache/image/$(basename "$1")
    [ -d "$out/rootfs-tree" ] || { echo "FAILED: no image in $out, run bin/build --target image"; return 1; }
    python3 -I "$1/src/system/scripts/image.py" check --tree "$out/rootfs-tree" \
        --listing "$out/rootfs.list" --env "$out/flash/env.img" --flash "$out/flash" \
        --config-ref "$1/src/system/melosik/enclosure-a.toml"
}

# The RAUC container is built once (a few minutes cold), then the run takes seconds.
t_rauc_bundle() {
    # shellcheck source=rauc.sh
    . "$SQ_LIB/rauc.sh"
    sq_rauc "$1" none sh /work/src/system/scripts/test_bundle.sh
}

# Debian's dash in the RAUC container rather than the host's sh: closer to the board's ash.
t_update_scripts() {
    # shellcheck source=rauc.sh
    . "$SQ_LIB/rauc.sh"
    sq_rauc "$1" none sh /work/src/system/scripts/test_update.sh
}
