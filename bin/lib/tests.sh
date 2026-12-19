# shellcheck shell=bash
# Test registry for bin/test: one t_<name> function per test, run with the worktree as $1.
# shellcheck source=rust.sh
. "$SQ_LIB/rust.sh"

SQ_TESTS="hw_plan docs_links docs_html rust_fmt rust_lint rust_test rust_noopus rust_licenses rust_deps app_config bridge_fmt bridge_lint bridge_test bridge_licenses bin_contract lms_ctl"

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

# The RP2040 bridge: its core crate runs on the host, the firmware only builds for
# thumbv6m-none-eabi, once per LED colour order.
sq_bridge() { SQ_RUST_DIR=bridge sq_rust "$@"; }
t_bridge_fmt() { sq_bridge "$1" cargo fmt --all --check; }
t_bridge_lint() {
    local wt=$1
    sq_bridge "$wt" cargo clippy -p melosik-bridge-core --all-targets --locked -- -D warnings || return 1
    sq_bridge "$wt" cargo clippy --release -p melosik-bridge --target thumbv6m-none-eabi --locked \
        -- -D warnings || return 1
    sq_bridge "$wt" cargo clippy --release -p melosik-bridge --target thumbv6m-none-eabi --locked \
        --features led-rgb -- -D warnings
}
# The firmware is hardware glue, validated by the protocol of src/bridge/README.md; the
# logic it runs lives in the core crate, held to the same threshold as src/app.
t_bridge_test() {
    local wt=$1 rc name json
    name=$(basename "$wt")-bridge
    json=$SCRATCH/cache/target/$name/coverage.json
    rm -f "$json"
    sq_bridge "$wt" cargo llvm-cov clean -p melosik-bridge-core || return 1
    sq_bridge "$wt" cargo llvm-cov -p melosik-bridge-core --locked --show-missing-lines \
        --fail-under-lines "$SQ_COVERAGE_MIN"
    rc=$?
    sq_bridge "$wt" cargo llvm-cov report -p melosik-bridge-core --json --summary-only \
        --output-path "/cache/target/$name/coverage.json" >/dev/null
    [ -f "$json" ] && python3 -I "$SQ_LIB/coverage_summary.py" "$json" "$SQ_COVERAGE_MIN" |
        sed 's/^summary: coverage/summary: bridge core coverage/'
    [ $rc -eq 0 ] || { echo "FAILED: bridge core tests or coverage below ${SQ_COVERAGE_MIN}% of lines (rc=$rc)"; return 1; }
}
t_bridge_licenses() { sq_bridge "$1" cargo deny --locked check licenses bans sources; }

t_bin_contract() { bash "$SQ_LIB/bin_contract.sh" "$1"; }

# The bench control loop against a fake docker: offline.
t_lms_ctl() { bash "$SQ_LIB/test_lms_bench.sh" "$1"; }

# Not in SQ_TESTS: needs Docker images and runs for minutes; bin/verify runs it. The tests are
# built first on the default network, the bench network has no way out.
SQ_BENCH_TESTS=(-p melosik-net -p melosik --test lms_bench --test lms_player)
t_lms_bench() {
    local wt=$1 bench=$SQ_LIB/lms_bench.sh net ctl rc
    sq_rust "$wt" cargo test "${SQ_BENCH_TESTS[@]}" --locked --no-run || return 1
    (
        # Interrupted or not, the bench goes down: LMS must not outlive the run.
        trap 'bash "$bench" "$wt" down >/dev/null 2>&1' EXIT
        trap 'exit 130' INT TERM
        read -r net ctl <<<"$(bash "$bench" "$wt" paths)"
        bash "$bench" "$wt" up || exit 1
        SQ_BENCH_NET=$net SQ_BENCH_CTL=$ctl \
            sq_rust "$wt" cargo test "${SQ_BENCH_TESTS[@]}" --frozen -- --ignored --test-threads=1
        rc=$?
        trap - EXIT
        bash "$bench" "$wt" down || rc=1
        [ $rc -eq 0 ] || { echo "FAILED: LMS bench tests (rc=$rc)"; exit 1; }
    )
}
