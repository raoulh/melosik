# shellcheck shell=bash
# Mutant runners of bin/verify, sourced after rust.sh. Contract: bin/README.md.

SQ_MUTANT_WORKERS=4
SQ_BASE=${SQ_BASE:-main}

# sq_task_id <worktree>: .wt/SQ-7-melosik is task SQ-7. Elsewhere (a CI checkout) SQ_TASK_ID
# gives it; without either, the folder name is used and finds no task file.
sq_task_id() {
    local b
    b=$(basename "$1")
    if [[ $b =~ ^SQ-[0-9]+-melosik$ ]]; then echo "${b%-melosik}"
    else echo "${SQ_TASK_ID:-${b%-melosik}}"; fi
}

# sq_task_file <worktree> <suffix>: <ID><suffix> in docs/tasks/, else in docs/archive/tasks/,
# relative to the worktree. The closing commit of a task moves its files and still runs the CI.
sq_task_file() {
    local d f
    for d in docs/tasks docs/archive/tasks; do
        f=$d/$(sq_task_id "$1")$2
        if [ -f "$1/$f" ]; then
            echo "$f"
            return
        fi
    done
    return 1
}

# sq_task_mutation <worktree>: the mutation flag of the task file, empty if no task file.
sq_task_mutation() {
    local f
    f=$(sq_task_file "$1" .md) && sed -n 's/^mutation: *\([a-z]*\).*/\1/p' "$1/$f" | head -1
}

# sq_mutant_runners <worktree>: "json diff", "json" or nothing. A mut.json file that exists is
# always run; mutation: true also asks for it, so that a missing file fails.
sq_mutant_runners() {
    if [ "$(sq_task_mutation "$1")" = true ]; then echo "json diff"
    elif sq_task_file "$1" .mut.json >/dev/null; then echo json
    fi
}

# sq_mutants_json <worktree>: the hand-written mutants of the task, applied to a mirror of
# src/app so that the worktree is never modified.
sq_mutants_json() {
    python3 -I "$SQ_LIB/mut_json.py" "$1" "$(sq_task_id "$1")" "$SCRATCH/tmp/mutants-$(basename "$1")"
}

# sq_mutants_diff <worktree>: cargo-mutants on the lines of src/app changed since $SQ_BASE.
# Each worker builds its own copy of the tree: CARGO_TARGET_DIR would make them share one, and
# the copies go to the cache disk, not to the container's /tmp.
sq_mutants_diff() {
    local wt=$1 name base diff
    name=$(basename "$wt")
    base=$(git -C "$wt" merge-base "$SQ_BASE" HEAD) || return 2
    diff=$SCRATCH/cache/target/$name/branch.diff
    mkdir -p "$SCRATCH/cache/target/$name" "$SCRATCH/cache/tmp/$name"
    git -C "$wt" diff --relative=src/app "$base" HEAD -- src/app >"$diff" || return 2
    if ! grep -q '^+++ .*\.rs$' "$diff"; then
        echo "summary: cargo-mutants: no Rust change since $SQ_BASE"
        return 0
    fi
    sq_rust "$wt" env -u CARGO_TARGET_DIR TMPDIR="/cache/tmp/$name" \
        cargo mutants --in-diff "/cache/target/$name/branch.diff" --output "/cache/target/$name" \
        --jobs "$SQ_MUTANT_WORKERS" --no-shuffle
    local rc=$?
    echo "summary: cargo-mutants (rc=$rc): see $SCRATCH/cache/target/$name/mutants.out"
    return $rc
}
