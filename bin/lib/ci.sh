#!/usr/bin/env bash
# usage: bin/lib/ci.sh save-images|bench-deps <worktree>
#        bin/lib/ci.sh stamp|prune <cache> <worktree>
#        bin/lib/ci.sh load-images|size [cache]
# The steps of .github/workflows/verify.yml around scratch/cache.
# shellcheck source=common.sh
. "$(dirname "$(readlink -f "$0")")/common.sh"

# GitHub keeps 10 GB of cache per repository and drops what goes past it.
SQ_CI_CACHE_WARN=9000000000

# Cargo never removes the crates a lock file or a toolchain no longer names: start the build
# folders again when one of them changes, or they pile up from one saved cache to the next.
ci_stamp() {
    local cache=$1 wt=$2 f want files
    files=("$wt/src/container/Dockerfile" "$wt/src/app/Cargo.lock" "$wt/src/bridge/Cargo.lock")
    for f in "${files[@]}"; do
        [ -f "$f" ] || die "missing $f: nothing dropped"
    done
    want=$(set -o pipefail; cat "${files[@]}" | sha256sum) || return 1
    [ "$(cat "$cache/stamp" 2>/dev/null)" = "$want" ] && return 0
    echo "toolchain or dependencies changed: dropping the cached build and registry folders"
    rm -rf -- "$cache/target" "$cache/cargo" || return 1
    mkdir -p "$cache" && echo "$want" >"$cache/stamp"
}

# A truncated tar is dropped: a cache problem must not turn the job red.
ci_load_images() {
    local f
    for f in "$SCRATCH"/cache/images/*.tar; do
        [ -f "$f" ] || continue
        docker load --quiet --input "$f" || rm -f "$f"
    done
    return 0
}

# Only the images bin/ uses for this commit, so the entry does not grow with every Dockerfile.
ci_save_images() {
    local wt=$1 dir=$SCRATCH/cache/images list ref name keep=() f
    # shellcheck source=rust.sh
    . "$SQ_LIB/rust.sh"
    mkdir -p "$dir"
    # The whole list first: if it fails, stop before the purge.
    list=$(sq_current_images "$wt") || return 1
    while read -r ref; do
        name=$(echo "$ref" | tr ':/' '__').tar
        keep+=("$name")
        [ -f "$dir/$name" ] || ! docker image inspect "$ref" >/dev/null 2>&1 ||
            docker save --output "$dir/$name" "$ref" || rm -f "$dir/$name"
    done <<<"$list"
    for f in "$dir"/*.tar; do
        [ -f "$f" ] || continue
        printf '%s\n' "${keep[@]}" | grep -qxF "$(basename "$f")" || rm -f "$f"
    done
}

# What the LMS bench compiles and runs in, for the job that restores this cache.
ci_bench_deps() {
    local wt=$1
    # shellcheck source=rust.sh
    . "$SQ_LIB/rust.sh"
    # shellcheck source=tests.sh
    . "$SQ_LIB/tests.sh"
    sq_rust "$wt" cargo test "${SQ_BENCH_TESTS[@]}" --locked --no-run || return 1
    # One package alone may unify other features than two, hence other builds of the deps.
    sq_rust "$wt" cargo test -p melosik --test lms_player --locked --no-run || return 1
    bash "$SQ_LIB/lms_bench.sh" "$wt" _build
}

ci_packages() {
    find "$1/src" \( -path "$1/src/app/*" -o -path "$1/src/bridge/*" \) \
        -name Cargo.toml -not -path '*/target/*' -exec awk '
        FNR == 1 { p = 0 }
        /^\[/ { p = ($0 == "[package]") }
        p && /^name[ \t]*=/ { split($0, q, "\""); print q[2] }' {} +
}

# ci_remove <label> <path…>
ci_remove() {
    local label=$1 size
    shift
    [ $# -gt 0 ] || return 0
    size=$(du -sch -- "$@" | tail -1 | cut -f1)
    rm -rf -- "$@" || return 1
    echo "removed $label: $size"
}

# Leaves the dependencies; what the project's own sources produce is rebuilt anyway.
ci_prune() {
    local cache=$1 wt=$2 names profiles paths p n left
    [ -d "$cache/target" ] || { echo "nothing to prune: no $cache/target"; return 0; }
    names=$(ci_packages "$wt") && [ -n "$names" ] || die "no package found in $wt/src"
    mapfile -t profiles < <(find "$cache/target" -name .cargo-lock -printf '%h\n' | sort)

    paths=()
    for p in "${profiles[@]}"; do
        for n in $names; do
            [ -d "$p/build/$n" ] && paths+=("$p/build/$n")
        done
    done
    ci_remove "build folders of the project's crates" "${paths[@]}" || return 1

    paths=()
    for p in "${profiles[@]}"; do
        for n in "$p/incremental" "$p/examples"; do
            [ -d "$n" ] && paths+=("$n")
        done
    done
    ci_remove "incremental and examples folders" "${paths[@]}" || return 1

    paths=()
    if [ ${#profiles[@]} -gt 0 ]; then
        mapfile -t paths < <(find "${profiles[@]}" -maxdepth 1 -type f ! -name '.*')
    fi
    ci_remove "binaries and libraries of the profile folders" "${paths[@]}" || return 1

    # Depth bounded: a dependency may use these names inside its own build output.
    mapfile -t paths < <(
        find "$cache/target" -maxdepth 3 \( -type d \( -name captures -o -name tmp \
            -o -name config-check \) -prune -print \) -o \( -type f \
            \( -name coverage.json -o -name metadata.json \) -print \)
        find "$cache/target" -type f \( -name '*.profraw' -o -name '*.profdata' \) -print)
    ci_remove "captures, coverage data and temporary files" "${paths[@]}" || return 1

    paths=()
    for n in "$cache/tmp" "$cache/image"; do
        [ -d "$n" ] && paths+=("$n")
    done
    ci_remove "mutant copies and built images" "${paths[@]}" || return 1

    if [ ${#profiles[@]} -eq 0 ]; then
        echo "::warning::no cargo profile folder under $cache/target: nothing pruned"
        return 0
    fi
    # A layout of cargo this does not know would otherwise grow the cache silently.
    left=$(for p in "${profiles[@]}"; do
        for n in $names; do
            find "$p" -mindepth 1 \( -name "$n" -o -name "${n//-/_}-*" -o -name "lib${n//-/_}-*" \) -print -quit
        done
    done)
    [ -z "$left" ] || echo "::warning::files of the project's crates left in the cache: $(head -3 <<<"$left" | tr '\n' ' ')"
}

# actions/cache stores tar through zstd; piped, so that no second copy is written.
ci_size() {
    local cache=$1 disk bytes
    [ -d "$cache" ] || { echo "no cache folder"; return 0; }
    disk=$(du -sh -- "$cache" | cut -f1)
    command -v zstd >/dev/null || { echo "cache to save: $disk on disk, zstd not found"; return 0; }
    bytes=$(set -o pipefail
        tar -C "$(dirname "$cache")" -cf - "$(basename "$cache")" | zstd -q -T0 --long=30 -c |
            wc -c) || return 1
    echo "cache to save: $((bytes / 1000000)) MB compressed, $disk on disk"
    [ "$bytes" -le "$SQ_CI_CACHE_WARN" ] ||
        echo "::warning::cache of $((bytes / 1000000)) MB: GitHub drops it past 10 GB"
}

# Resolved on its own line: inside the arguments of a call, a failure would not stop the script.
worktree() {
    wt=$(sq_worktree "$1") || exit 2
}

case ${1:-} in
    stamp)
        worktree "${3:-}"
        ci_stamp "${2:?cache folder}" "$wt"
        ;;
    load-images) ci_load_images ;;
    save-images)
        worktree "${2:-}"
        ci_save_images "$wt"
        ;;
    bench-deps)
        worktree "${2:-}"
        ci_bench_deps "$wt"
        ;;
    prune)
        worktree "${3:-}"
        ci_prune "${2:?cache folder}" "$wt"
        ;;
    size) ci_size "${2:-$SCRATCH/cache}" ;;
    *) die "usage: ci.sh stamp|load-images|save-images|bench-deps|prune|size" ;;
esac
