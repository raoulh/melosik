# shellcheck shell=bash
# How a full verification shares the machine between steps that run side by side, and with a
# bin/test beside it. Sourced after common.sh and tests.sh. Contract: bin/README.md.

# Under this many hardware threads the steps run one after the other, without any limit.
SQ_PARALLEL_MIN=16

# Two cargo runs on one target folder wait for each other, so no two lanes below share one
# (release and bridge, llvm-cov-target, debug). The LMS bench does share debug: while it
# compiles its tests, it and the debug lane may wait. What no lane names goes to "rest".
SQ_LANE_RELEASE=(app_config ui_captures bridge_lint bridge_test)
SQ_LANE_COVERAGE=(rust_test)
SQ_LANE_DEBUG=(rust_lint rust_noopus)
SQ_LANE_CAD=(hw_cad)

sq_lane_rest() {
    local t named
    named=" ${SQ_LANE_RELEASE[*]} ${SQ_LANE_COVERAGE[*]} ${SQ_LANE_DEBUG[*]} ${SQ_LANE_CAD[*]} "
    for t in $SQ_TESTS; do
        case $named in
            *" $t "*) ;;
            *) echo "$t" ;;
        esac
    done | paste -s -d ' '
}

# The hardware threads of one core on consecutive lines, so that a share never splits a core.
sq_cpu_list() {
    lscpu -p=CPU,CORE 2>/dev/null | grep -v '^#' | sort -t, -k2,2n -k1,1n | cut -d, -f1
}

# sq_split_cpus <1 if the LMS bench runs, else 0>, the CPU list on stdin: sets SQ_CPUS_BENCH
# and SQ_CPUS_STEPS. A quarter of the machine is in neither: it stays with whoever works on it.
# Both are empty when the machine is too small to share.
sq_split_cpus() {
    local cpus quarter from IFS=,
    SQ_CPUS_BENCH=
    SQ_CPUS_STEPS=
    mapfile -t cpus
    [ ${#cpus[@]} -ge $SQ_PARALLEL_MIN ] || return 0
    quarter=$((${#cpus[@]} / 8 * 2))
    from=$quarter
    if [ "$1" = 1 ]; then
        SQ_CPUS_BENCH="${cpus[*]:quarter:quarter}"
        from=$((quarter * 2))
    fi
    SQ_CPUS_STEPS="${cpus[*]:from}"
}

# Whether a full verification with its bench apart runs now. Each one locks its own folder: the
# folder stays after a kill -9, the lock does not.
sq_bench_reserved() {
    local folder
    for folder in "$SCRATCH"/verify/melosik-*.lock; do
        [ -d "$folder" ] || continue
        # Shared, so that two bin/test asking at once do not take each other for a verification.
        flock -n -s -E 75 "$folder" true
        [ $? -ne 75 ] || return 0
    done
    return 1
}

sq_count_cpus() { tr ',' '\n' <<<"$1" | grep -c .; }
