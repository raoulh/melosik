# shellcheck shell=bash
# Shared by bin/build, bin/test and bin/verify. Sourced, never executed.
# Exit codes: 0 ok, 1 tests failed, 2 build failed or bad usage, 3 nothing to do locally.

SQ_BIN=$(readlink -f "$(dirname "${BASH_SOURCE[0]}")/..")
SQ_LIB=$SQ_BIN/lib
# scratch/ belongs to the main checkout, so every worktree shares logs and verify results.
if SQ_MAIN=$(git -C "$SQ_BIN" rev-parse --path-format=absolute --git-common-dir 2>/dev/null); then
    SQ_MAIN=$(dirname "$SQ_MAIN")
else
    SQ_MAIN=$(dirname "$SQ_BIN")
fi
SCRATCH=$SQ_MAIN/scratch

die() { echo "$*" >&2; exit "${2:-2}"; }

# One full verification, measured on 2027-01-02: 19948 MiB of build cache and 765 MiB of results
# for its SHA. The rest of the floor is a margin for what was not measured (temporary files,
# container layers).
SQ_FREE_FLOOR_MIB=25600

sq_free_mib() {  # MiB free for scratch/; fails if df cannot tell
    local mib
    mkdir -p "$SCRATCH" 2>/dev/null
    # Not the full table: a device name with a space shifts its columns.
    mib=$(df -m --output=avail "$SCRATCH" 2>/dev/null | awk 'NR == 2 { print $1 }')
    [[ $mib =~ ^[0-9]+$ ]] && echo "$mib"
}

# The cache folders named after a task whose worktree is gone, largest first. What every task
# shares never has such a name.
sq_orphan_caches() {
    local dir name orphans=()
    for dir in "$SCRATCH"/cache/{target,tmp,image,cad,pcb}/*; do
        name=${dir##*/}
        name=${name#bin-contract-mut-}
        name=${name#bin-contract-}
        name=${name#mutants-}
        name=${name%.lock}
        name=${name%-bridge}
        [[ -e $dir && $name =~ ^[A-Z]+[0-9]*(-[0-9]+)?-melosik$ ]] || continue
        [ -d "$SQ_MAIN/.wt/$name" ] || orphans+=("$dir")
    done
    [ ${#orphans[@]} -gt 0 ] || return 0
    du -sm "${orphans[@]}" 2>/dev/null | sort -rn | head -5 |
        awk -F '\t' '{ print "  " $1 " MiB " $2 }'
}

# Refuses to start a run that would fill the disk. Not in CI, whose runners are thrown away, nor
# inside a run that has already checked: it would stop half way on its own cache.
sq_check_free_space() {
    local free caches
    [ -z "${GITHUB_ACTIONS:-}${SQ_DISK_CHECKED:-}" ] || return 0
    free=$(sq_free_mib) || return 0
    [ "$free" -lt "$SQ_FREE_FLOOR_MIB" ] || return 0
    caches=$(sq_orphan_caches)
    {
        echo "not enough room: $free MiB free for $SCRATCH, $SQ_FREE_FLOOR_MIB MiB needed"
        echo "Nothing is deleted here."
        [ -z "$caches" ] || printf 'Largest caches without a worktree (docs/rules/merge.md):\n%s\n' "$caches"
    } >&2
    return 1
}

sq_worktree() {
    [ -n "${1:-}" ] || die "usage: $(basename "$0") <worktree> …"
    [ -d "$1" ] || die "worktree not found: $1"
    readlink -f "$1"
}

sq_duration() {  # sq_duration <seconds>
    if [ "$1" -lt 60 ]; then echo "$1 s"; else printf '%d min %02d s\n' $(($1 / 60)) $(($1 % 60)); fi
}

sq_log() {  # sq_log <worktree> <step>
    mkdir -p "$SCRATCH/logs"
    echo "$SCRATCH/logs/$(basename "$1")-$2-$(date +%Y%m%d-%H%M%S).log"
}

# sq_keep_captures <worktree> <out>: copies the UI captures of bin/test into <out>/captures and
# prints the summary.md cell. A missing or empty folder is a result, not an error.
sq_keep_captures() {
    local src n=0
    src=$SCRATCH/cache/target/$(basename "$1")/captures
    rm -rf "$2/captures"
    [ -d "$src" ] && n=$(find "$src" -name '*.png' | wc -l)
    if [ "$n" -eq 0 ]; then
        echo "none (step ui_captures skipped or failed)"
        return 0
    fi
    mkdir -p "$2/captures" && cp -a "$src/." "$2/captures/" ||
        { echo "none (copy from $src failed)"; return 0; }
    echo "$n PNG files in $2/captures"
}

# Options every container takes: how a full verification keeps each step on its own cores.
read -r -a SQ_DOCKER_ARGS <<<"${SQ_DOCKER_OPTS:-}"

# run_step <name> <log> <cmd…>: full output to the log, a filtered excerpt on screen.
run_step() {
    local name=$1 log=$2 rc
    shift 2
    "$@" >"$log" 2>&1
    rc=$?
    if [ $rc -eq 0 ]; then
        echo "ok     $name"
        sed -n 's/^summary: /       /p' "$log"
    else
        echo "FAILED $name (rc=$rc), log: $log"
        sed -n 's/^summary: /       /p' "$log"
        # Passing tests named after errors would fill the excerpt and hide the real failure.
        grep -i -E 'error|fail|broken|not found|differ|too small|out of date|traceback' "$log" |
            grep -v -E '^test .* \.\.\. ok$|^test result: ok\.' | head -60
    fi
    return $rc
}
