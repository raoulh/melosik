# shellcheck shell=bash
# Rust container of src/app, sourced after common.sh. Contract: bin/README.md.

SQ_COVERAGE_MIN=90
SQ_JOBS=${SQ_JOBS:-16}
# Highest glibc symbol version the armv7 binary may need: glibc of the board's Ubuntu 22.04
# image, libc6 2.35-0ubuntu3 (packages.ubuntu.com/jammy/libc6, 2026-12-15).
SQ_ARMV7_GLIBC_MAX=${SQ_ARMV7_GLIBC_MAX:-2.35}

# The tag is a hash of the Dockerfile: editing it builds a new image, never a stale one.
sq_image_tag() {  # sq_image_tag <worktree>
    local df=$1/src/container/Dockerfile
    [ -f "$df" ] || { echo "no $df" >&2; return 2; }
    echo "melosik-rust:$(sha256sum "$df" | cut -c1-12)"
}

# The images a run of this worktree uses, one reference per line, built or not: what a CI
# cache must keep.
sq_current_images() {  # sq_current_images <worktree>
    sq_image_tag "$1" || return 2
    # shellcheck source=rauc.sh
    (. "$SQ_LIB/rauc.sh" && sq_rauc_image_tag "$1") || return 2
    # shellcheck source=cad.sh
    (. "$SQ_LIB/cad.sh" && sq_cad_image_tag "$1") || return 2
    bash "$SQ_LIB/lms_bench.sh" "$1" _images
}

sq_image() {  # sq_image <worktree>
    local df=$1/src/container/Dockerfile tag
    tag=$(sq_image_tag "$1") || return 2
    if ! docker image inspect "$tag" >/dev/null 2>&1; then
        mkdir -p "$SCRATCH/cache"
        (
            flock 9
            docker image inspect "$tag" >/dev/null 2>&1 ||
                docker build --label melosik.image=rust -t "$tag" "$(dirname "$df")" >&2
        ) 9>"$SCRATCH/cache/image.lock" || return 2
    fi
    echo "$tag"
}

# Git runs on the host: in the container the worktree's .git file points nowhere.
sq_sha() { git -C "$1" rev-parse --short=12 HEAD 2>/dev/null || true; }

# sq_rust <worktree> <cmd…>: runs in <worktree>/src/app, caches in scratch/cache/.
# SQ_RUST_DIR=bridge runs in src/bridge instead, with its own target dir.
# With SQ_BENCH_NET and SQ_BENCH_CTL set, joins the LMS bench network, mounts the bench's ctl
# folder and none of its private state, and the worktree read-only: the host reads it while
# the bench runs (bin/lib/lms_bench.sh).
sq_rust() {
    local wt=$1 tag name dir=${SQ_RUST_DIR:-app} target bench=() ro=
    shift
    tag=$(sq_image "$wt") || return 2
    name=$(basename "$wt")
    target=$name
    [ "$dir" = app ] || target=$name-$dir
    mkdir -p "$SCRATCH/cache/home" "$SCRATCH/cache/cargo" "$SCRATCH/cache/target/$target"
    [ -z "${SQ_BENCH_NET:-}" ] || bench=(--network "$SQ_BENCH_NET" -v "$SQ_BENCH_CTL:/bench/ctl"
        -e MELOSIK_BENCH_CTL=/bench/ctl -e MELOSIK_BENCH_LMS=lms:9000) ro=:ro
    # Desktop programs run at 200: at the default of 0, the kernel kills the user's session
    # before the build that fills the memory.
    docker run --rm --oom-score-adj 500 "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --label "melosik.task=$name" \
        --name "melosik-$name-$$-${SRANDOM:-$RANDOM}" "${bench[@]}" \
        -v "$wt:/work$ro" -w "/work/src/$dir" -v "$SCRATCH/cache:/cache" \
        -e HOME=/cache/home -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR="/cache/target/$target" \
        ${CARGO_INCREMENTAL:+-e "CARGO_INCREMENTAL=$CARGO_INCREMENTAL"} \
        -e CARGO_BUILD_JOBS="$SQ_JOBS" -e CARGO_TERM_COLOR=never -e MELOSIK_GIT_SHA="$(sq_sha "$wt")" \
        "$tag" "$@"
}

# Joins the regexes of src/app/coverage-exclude.txt, comments and blank lines skipped. Fails if
# a regex is not right under a comment: each exclusion carries its reason.
sq_coverage_exclude() {
    local f=$1/src/app/coverage-exclude.txt
    [ -f "$f" ] || return 0
    awk '/^[[:space:]]*$/ { prev = ""; next }
         /^[[:space:]]*#/ { prev = "#"; next }
         prev != "#" { printf "FAILED: %s:%d: exclusion without a reason comment right above\n", FILENAME, FNR > "/dev/stderr"; bad = 1 }
         { prev = "re" }
         END { exit bad }' "$f" || return 2
    grep -v -E '^[[:space:]]*(#|$)' "$f" | paste -s -d '|'
}

# sq_glibc_max <worktree> <binary in the container>: highest GLIBC_ symbol version it needs.
sq_glibc_max() {
    local out
    out=$(sq_rust "$1" readelf -W --version-info "$2") || return 2
    grep -o -E 'GLIBC_[0-9]+(\.[0-9]+)+' <<<"$out" | sed 's/^GLIBC_//' | sort -u -V | tail -1
}
