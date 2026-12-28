# shellcheck shell=bash
# Whether a branch can change what the LMS bench measures.

# The only list of the rule. A path that matches nothing here makes the bench run, so a new
# folder is measured until somebody decides otherwise. The bench starts the binary without a
# display: the .slint files are compiled in, never shown.
SQ_BENCH_EXEMPT=(
    'docs/*' 'hw/*' 'logo/*' '*.md' 'LICENSE'
    'src/bridge/*' 'src/system/*'
    'src/app/crates/melosik-ui/ui/*'
)

sq_bench_exempt() {  # sq_bench_exempt <path>
    local p
    for p in "${SQ_BENCH_EXEMPT[@]}"; do
        # shellcheck disable=SC2053  # the right side is a pattern
        [[ $1 == $p ]] && return 0
    done
    return 1
}

# sq_bench_needed <worktree> [base]: true unless every file changed since the merge base is
# exempt. No base, no change or a git error: the bench runs.
sq_bench_needed() {
    local wt=$1 base f list=()
    base=$(git -C "$wt" merge-base "${2:-origin/main}" HEAD 2>/dev/null) || return 0
    # Without rename detection both names of a moved file are listed.
    mapfile -d '' -t list < <(
        git -C "$wt" diff -z --name-only --no-renames "$base" HEAD || printf 'git failed\0'
    )
    [ ${#list[@]} -gt 0 ] || return 0
    for f in "${list[@]}"; do
        sq_bench_exempt "$f" || return 0
    done
    return 1
}
