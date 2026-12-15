# shellcheck shell=bash
# Rust container of src/app, sourced after common.sh. Contract: bin/README.md.

SQ_COVERAGE_MIN=90
SQ_JOBS=${SQ_JOBS:-16}

# The tag is a hash of the Dockerfile: editing it builds a new image, never a stale one.
sq_image() {  # sq_image <worktree>
    local df=$1/src/container/Dockerfile tag
    [ -f "$df" ] || { echo "no $df" >&2; return 2; }
    tag=melosik-rust:$(sha256sum "$df" | cut -c1-12)
    if ! docker image inspect "$tag" >/dev/null 2>&1; then
        mkdir -p "$SCRATCH/cache"
        (
            flock 9
            docker image inspect "$tag" >/dev/null 2>&1 ||
                docker build --label "melosik.task=$(basename "$1")" -t "$tag" "$(dirname "$df")" >&2
        ) 9>"$SCRATCH/cache/image.lock" || return 2
    fi
    echo "$tag"
}

# Git runs on the host: in the container the worktree's .git file points nowhere.
sq_sha() { git -C "$1" rev-parse --short=12 HEAD 2>/dev/null || true; }

# sq_rust <worktree> <cmd…>: runs in <worktree>/src/app, caches in scratch/cache/.
sq_rust() {
    local wt=$1 tag name
    shift
    tag=$(sq_image "$wt") || return 2
    name=$(basename "$wt")
    mkdir -p "$SCRATCH/cache/home" "$SCRATCH/cache/cargo" "$SCRATCH/cache/target/$name"
    docker run --rm -u "$(id -u):$(id -g)" --label "melosik.task=$name" \
        -v "$wt:/work" -w /work/src/app -v "$SCRATCH/cache:/cache" \
        -e HOME=/cache/home -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR="/cache/target/$name" \
        -e CARGO_BUILD_JOBS="$SQ_JOBS" -e CARGO_TERM_COLOR=never -e MELOSIK_GIT_SHA="$(sq_sha "$wt")" \
        "$tag" "$@"
}

# Joins the regexes of src/app/coverage-exclude.txt, comments and blank lines skipped.
sq_coverage_exclude() {
    local f=$1/src/app/coverage-exclude.txt
    [ -f "$f" ] || return 0
    grep -v -E '^[[:space:]]*(#|$)' "$f" | paste -s -d '|'
}
