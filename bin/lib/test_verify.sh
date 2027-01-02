#!/usr/bin/env bash
# usage: test_verify.sh <worktree>
# Checks bin/verify on a copy with stub steps and stubs of docker, gh and of what reads or uses
# the CPUs of the machine, in its own repository so that its scratch/ is not the real one.
# No container, no network, the same result whatever the number of CPUs.
# shellcheck source=common.sh
. "$(dirname "$(readlink -f "$0")")/common.sh"
# shellcheck source=tests.sh
. "$SQ_LIB/tests.sh"
# shellcheck source=lanes.sh
. "$SQ_LIB/lanes.sh"
# shellcheck source=bench_rule.sh
. "$SQ_LIB/bench_rule.sh"
# shellcheck source=report.sh
. "$SQ_LIB/report.sh"
# shellcheck source=expect.sh
. "$SQ_LIB/expect.sh"
WT=$(sq_worktree "${1:-}") || exit 2
PV=$SCRATCH/tmp/verify-contract-$(basename "$WT")
CTL=$PV/ctl
RESULTS=$PV/scratch/verify
# The git settings of the user (hooks, ignored files, rewritten addresses) are not under test.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null

check() {  # check <label> <cmd…>
    local label=$1
    shift
    if "$@"; then echo "ok   $label"; else echo "FAIL $label"; failed=1; fi
}
absent() { ! compgen -G "$1" >/dev/null; }
lacks() { ! grep -q -e "$1" "$2"; }

# The machine: 64 threads, n and n+32 on the same core.
threads() {
    local n=$1 i
    for ((i = 0; i < n / 2; i++)); do printf '%d\n%d\n' "$i" $((i + n / 2)); done
}
split() {  # split <threads> <bench>: "<bench list>|<steps list>"
    sq_split_cpus "$2" < <(threads "$1")
    echo "$SQ_CPUS_BENCH|$SQ_CPUS_STEPS"
}
expect 0 '^\|$' "split: 4 threads are not shared" split 4 1
expect 0 '^\|$' "split: nor are 14" split 14 1
expect 0 '^2,10,3,11\|4,12,5,13,6,14,7,15$' "split: 16 threads" split 16 1
expect 0 '^\|2,10,3,11,4,12,5,13,6,14,7,15$' "split: 16 threads without the bench" split 16 0
expect 0 '^8,40,9,41,.*,15,47\|16,48,.*,31,63$' "split: 64 threads" split 64 1
sq_split_cpus 1 < <(threads 64)
check "split: 16 threads for the bench" [ "$(sq_count_cpus "$SQ_CPUS_BENCH")" = 16 ]
check "split: 32 threads for the steps" [ "$(sq_count_cpus "$SQ_CPUS_STEPS")" = 32 ]

for p in src/app/Cargo.lock src/app/Cargo.toml src/app/crates/melosik-player/src/lib.rs \
    src/app/crates/melosik-ui/src/lib.rs src/container/Dockerfile bin/lib/lms_bench.sh \
    .github/workflows/verify.yml src/new/thing.c; do
    check "bench rule: $p asks for it" eval '! sq_bench_exempt "$p"'
done
for p in docs/rules/merge.md hw/enclosure-a/plan.py src/bridge/Cargo.lock README.md \
    src/system/rauc/system.conf src/app/crates/melosik-ui/ui/clock.slint; do
    check "bench rule: $p does not" sq_bench_exempt "$p"
done

for p in "${SQ_GATE_PATHS[@]}"; do
    check "gate paths: $p is in the merge rules" grep -qF "\`$p\`" "$WT/docs/rules/merge.md"
done

rm -rf "$PV" && mkdir -p "$PV"/{bin,fakebin,src/app,src/container,docs/tasks,.github/workflows}
echo 'name: verify' >"$PV/.github/workflows/verify.yml"
cp -r "$SQ_BIN/verify" "$SQ_LIB" "$PV/bin/"
rm -rf "$PV/bin/lib/__pycache__"
cp "$WT/src/container/Dockerfile" "$PV/src/container/"
# A workspace, so that the runner reaches the bench.
touch "$PV/src/app/Cargo.toml"
printf '/scratch/\n/ctl/\n' >"$PV/.gitignore"

# in_group <what>: notes the process group, which is the lane that runs it.
cat >"$PV/fakebin/in_group" <<EOF
#!/usr/bin/env bash
read -r _ _ _ _ group _ </proc/self/stat
echo "\$group \$1" >>"$CTL/groups.log"
EOF
cat >"$PV/bin/build" <<EOF
#!/usr/bin/env bash
in_group build
echo "checked \${SQ_DISK_CHECKED:-no}" >>"$CTL/disk.log"
[ ! -e "$CTL/enospc-build" ] || echo "error: No space left on device (os error 28)"
[ ! -e "$CTL/fail-build" ] || exit 2
EOF
# fail-<test>, skip-<test>, part-<test>: this test fails, leaves no line, or leaves the line of
# a part of it, while the exit code stays 0. enospc-<test> and enospc-log-<test>: a full disk is
# named in its output, or in the log of its failure. fill-<test>: it leaves the disk full.
# no-summary, no-rc: this file of the result cannot be written.
cat >"$PV/bin/test" <<EOF
#!/usr/bin/env bash
. "$PV/bin/lib/tests.sh"
shift
in_group "\${1:-all}"
echo "\$*" >>"$CTL/calls.log"
echo "\${SQ_DOCKER_OPTS:-none} jobs=\${SQ_JOBS:-none}" >>"$CTL/opts.log"
flock -n -s "$RESULTS"/melosik-*.lock true || echo "\$1" >>"$CTL/reserved.log"
if [ "\${1:-}" = lms_bench ]; then
    echo "told \${SQ_BENCH_LOCKED:-nothing}" >>"$CTL/bench.log"
    flock -n "$RESULTS/bench.lock" true || echo held >>"$CTL/bench.log"
fi
[ ! -e "$CTL/dirty" ] || touch "$PV/left-behind"
# The lanes race for the lock of git: one commit is enough.
[ ! -e "$CTL/move" ] || git -C "$PV" commit -q --allow-empty -m moved 2>/dev/null
[ ! -e "$CTL/slow" ] || sleep 3
[ ! -e "$CTL/hang" ] || { echo \$\$ >>"$CTL/pids"; sleep 90; }
[ ! -e "$CTL/die" ] || [[ " \$* " != *" hw_cad "* ]] || kill -9 \$PPID
for d in "$RESULTS"/melosik-*/; do
    [[ \$d == *.lock/ ]] && continue
    [ ! -e "$CTL/no-summary" ] || mkdir -p "\${d}summary.md"
    [ ! -e "$CTL/no-rc" ] || mkdir -p "\${d}rc"
done
[ \$# -gt 0 ] || set -- \$SQ_TESTS
rc=0
for t; do
    [ ! -e "$CTL/fill-\$t" ] || echo 10 >"$CTL/free-mib"
    [ ! -e "$CTL/enospc-\$t" ] || echo "error: No space left on device"
    [ ! -e "$CTL/enospc-lower-\$t" ] || echo "write /var/lib/docker/x: no space left on device"
    log=none
    if [ -e "$CTL/enospc-log-\$t" ]; then
        log="$CTL/full.log"
        echo "cp: error writing 'x': No space left on device" >"\$log"
    elif [ -e "$CTL/enospc-logs-\$t" ]; then
        echo "cp: error writing 'x': No space left on device" >"$CTL/full.log"
        echo "error: 1 test failed" >"$CTL/other.log"
        log="$CTL/full.log; bridge: FAILED (rc=1), log: $CTL/other.log"
    fi
    if [ -e "$CTL/fail-\$t" ]; then echo "FAILED \$t (rc=1), log: \$log"; rc=1
    elif [ -e "$CTL/part-\$t" ]; then echo "ok     part of \$t"
    elif [ ! -e "$CTL/skip-\$t" ]; then echo "ok     \$t"; fi
done
echo "tests: \$#/\$# ok"
exit \$rc
EOF
cat >"$PV/bin/lib/mut_json.py" <<EOF
import os, sys
red = os.path.exists("$CTL/fail-mutants")
print("summary: mutants: 1 of 2 killed" if red else "summary: mutants: 2 of 2 killed")
sys.exit(red)
EOF
cat >"$PV/fakebin/docker" <<EOF
#!/usr/bin/env bash
in_group docker
echo "\$*" >>"$CTL/docker.log"
if [ "\$1" = ps ]; then
    lock=\$(echo "$RESULTS"/melosik-*.lock)
    [ ! -d "$CTL/late" ] || mv "$CTL/late" "\${lock%.lock}"
    [ ! -e "$CTL/mute" ] || { echo \$\$ >"$CTL/mute"; exec sleep 90; }
fi
[[ \$* != *"deny fetch"* ]] || [ ! -e "$CTL/fail-fetch" ]
EOF
# The CPUs of the fixture may not exist here, and the real taskset would then complain.
for tool in taskset renice; do
    printf '#!/usr/bin/env bash\necho "$*" >>"%s"\n' "$CTL/$tool.log" >"$PV/fakebin/$tool"
done
cat >"$PV/fakebin/df" <<EOF
#!/usr/bin/env bash
[ ! -e "$CTL/df-fails" ] || exit 1
[ ! -e "$CTL/df-garbled" ] || { printf 'Avail\n-\n'; exit 0; }
free=\$(cat "$CTL/free-mib" 2>/dev/null || echo 900000)
case "\$*" in
    *--output=avail*) printf 'Avail\n%s\n' "\$free" ;;
    # A device name may hold a space, which shifts every column of the full table.
    *) echo "Filesystem 1048576-blocks Used Available Capacity Mounted on"
        echo "fake share 1000000 0 \$free 0% /" ;;
esac
EOF
cat >"$PV/fakebin/lscpu" <<EOF
#!/usr/bin/env bash
n=\$(cat "$CTL/cpus")
echo "# CPU,Core"
for ((i = 0; i < n; i++)); do echo "\$i,\$((i % (n / 2)))"; done
EOF
cat >"$PV/fakebin/gh" <<EOF
#!/usr/bin/env bash
case "\$*" in
    *POST*) echo "\$*" >>"$CTL/gh.log" ;;
    *) [ -e "$CTL/pushed" ] || { echo "gh: Not Found (HTTP 404)"; exit 1; }
       git -C "$PV" rev-parse HEAD ;;
esac
EOF
chmod +x "$PV"/bin/{build,test} "$PV"/fakebin/*

git -C "$PV" init -q -b main
git -C "$PV" config user.name fixture
git -C "$PV" config user.email fixture@invalid
git -C "$PV" config commit.gpgsign false
git -C "$PV" remote add origin git@github.com:someone/thing.git
commit() { git -C "$PV" add -A && git -C "$PV" commit -q --allow-empty -m "$1"; }
commit one
git -C "$PV" update-ref refs/remotes/origin/main HEAD

setup() {  # setup <cpus> [control file…]: nothing verified yet, no log
    local f
    rm -rf "$PV/scratch" "$CTL"
    mkdir -p "$CTL"
    echo "$1" >"$CTL/cpus"
    shift
    for f; do touch "$CTL/$f"; done
}
PVENV=(-u GITHUB_ACTIONS -u GITHUB_STEP_SUMMARY -u GITHUB_HEAD_REF -u GITHUB_REF_NAME
    -u SQ_TASK_ID -u SQ_DOCKER_OPTS -u SQ_JOBS -u SQ_DISK_CHECKED "PATH=$PV/fakebin:$PATH")
pv() { env "${PVENV[@]}" "$PV/bin/verify" "$PV" "$@"; }
pv_task() { env "${PVENV[@]}" SQ_TASK_ID=SQ-9 "$PV/bin/verify" "$PV" "$@"; }
# The first line only: the durations have rows of the same name further down.
row() { grep -h -m 1 "^| $1 | " "$RESULTS"/*/summary.md; }
# The table of results, without the durations nor the dates.
table() { sed -n '/^| Step | Result |/,/^$/p' "$RESULTS"/*/summary.md; }
benched() { grep -q '^lms_bench lms_long$' "$CTL/calls.log"; }
# "<lane> start" and "<lane> <exit code>" of each lane, in alphabetical order.
lanes_log() {
    sed -nE 's/^[0-9:]{8} ([a-z]+): (start), CPUs [0-9,]+$/\1 \2/p
        s/^[0-9:]{8} ([a-z]+): end, rc=([0-9]+)$/\1 \2/p' "$RESULTS"/*/lanes.log | sort
}
both_ends() { for l; do printf '%s 0\n%s start\n' "$l" "$l"; done | sort; }

setup 4
expect 2 'usage: verify' "unknown option" pv --bogus
expect 2 'usage: verify' "--report decides about the bench" pv --report --no-bench
touch "$PV/untracked"
expect 2 'uncommitted changes' "an untracked file is refused" pv
rm "$PV/untracked"
echo x >>"$PV/src/app/Cargo.toml"
expect 2 'uncommitted changes' "a changed file is refused" pv
git -C "$PV" checkout -q -- src/app/Cargo.toml
# In ctl/, which the repository ignores: the tree of the commit stays clean.
cp -r "$PV/bin" "$CTL/bin"
echo '# changed' >>"$CTL/bin/lib/tests.sh"
expect 2 'this bin/ is not the one of the commit' "another bin/ is refused" \
    env "${PVENV[@]}" "$CTL/bin/verify" "$PV"
lock=$RESULTS/melosik-$(git -C "$PV" rev-parse --short=12 HEAD).lock
mkdir -p "$lock"
expect 2 'already running .*names no process' "a lock without an owner is refused" pv
check "it stays" [ -d "$lock" ]
# The owner is the one that holds the file: no process has the id of its text.
echo 4194305 >"$lock/owner"
exec 7<"$lock/owner" && flock 7
expect 2 'already running .*process 4194305' "a SHA verified by another run is refused" pv
check "the lock of the other run stays" grep -qx 4194305 "$lock/owner"
exec 7<&-
rm -r "$lock"
check "nothing ran before a refusal" absent "$CTL/calls.log"

# Partial and complete results, on a machine too small to share.
expect 0 'GREEN \(partial: LMS bench not run\)' "--no-bench" pv --no-bench
check "a partial run leaves no complete result" absent "$RESULTS/*/rc"
check "--no-bench does not run the bench" eval '! benched'
check "the summary says so" grep -qF 'not run here (--no-bench)' <<<"$(row 'LMS bench')"
expect 0 '^already verified' "a partial result serves another --no-bench" pv --no-bench

# The lock of a run that is gone, after a power cut or a kill -9.
taken_over() {  # taken_over <label> <text of the owner file> <regex>
    setup 4
    mkdir -p "$lock"
    printf '%s' "$2" >"$lock/owner"
    expect 0 "$3" "$1: taken over" pv --no-bench
    check "$1: the run goes to its end" [ -e "${lock%.lock}/rc.nobench" ]
    check "$1: its own lock is given back" absent "$lock"
}
sleep 90 &
other=$!
taken_over "a dead owner" 4194305$'\n' 'taking over the lock .*process 4194305'
check "the containers it left are looked for" \
    grep -q 'ps .*label=melosik.verify=.*-4194305$' "$CTL/docker.log"
taken_over "a process id used again" "$other"$'\n' "taking over the lock .*process $other"
check "the program that has it now is left alone" kill -0 "$other"
taken_over "an owner file cut short" '' 'taking over the lock .*process unknown'
kill "$other"
wait "$other" 2>/dev/null

# Another run ends between the first look at the results and the lock: the stub of docker, called
# while the lock is taken over, puts its result in place.
rm "$CTL/calls.log"
mv "${lock%.lock}" "$CTL/late"
mkdir -p "$lock"
echo 4194305 >"$lock/owner"
expect 0 'already verified' "a result that comes before the lock is reused" pv --no-bench
check "a result that comes before the lock: nothing runs" absent "$CTL/calls.log"
check "a result that comes before the lock: it stays" [ -e "${lock%.lock}/rc.nobench" ]
check "a result that comes before the lock: no lock left" absent "$lock"

# A docker that does not answer, while the locks of every SHA wait.
setup 4 mute
mkdir -p "$lock"
echo 4194305 >"$lock/owner"
expect 0 'docker did not stop' "a mute docker: the run goes on, and says so" timeout 60 \
    env "${PVENV[@]}" "$PV/bin/verify" "$PV" --no-bench
check "a mute docker: its client is stopped" eval '! kill -0 "$(cat "$CTL/mute")" 2>/dev/null'
check "a mute docker: no lock left" absent "$lock"

# Two starts at the same moment on the lock of a dead run.
for i in 1 2 3 4 5; do
    setup 4 slow
    mkdir -p "$lock"
    echo 4194305 >"$lock/owner"
    pv --no-bench >"$CTL/a.out" 2>&1 &
    a=$!
    pv --no-bench >"$CTL/b.out" 2>&1 &
    b=$!
    wait "$a"
    rcs=$?
    wait "$b"
    rcs=$(printf '%s\n' "$rcs" $? | sort | xargs)
    check "two starts at once, try $i: one runs, one is refused" [ "$rcs" = "0 2" ]
    check "two starts at once, try $i: it says why" \
        grep -q 'already running' "$CTL/a.out" "$CTL/b.out"
    check "two starts at once, try $i: bin/test ran once" [ "$(wc -l <"$CTL/calls.log")" = 1 ]
done

setup 4
expect 0 'GREEN \(partial' "a partial result again" pv --no-bench
expect 0 '^GREEN: ' "a full run after a partial one runs again" pv
check "a full run runs the bench" benched
check "it holds the lock of the bench and tells bin/test" [ "$(xargs <"$CTL/bench.log")" = "told 1 held" ]
check "the bench is green in the summary" [ "$(row 'LMS bench')" = "| LMS bench | ok |" ]
check "a small machine runs the tests in one call" grep -qx '' "$CTL/calls.log"
check "a small machine sets no limit" lacks 'cpuset' "$CTL/opts.log"
check "a small machine keeps no cores for its bench" absent "$CTL/reserved.log"
check "a small machine moves no process" absent "$CTL/taskset.log"
expect 0 '^already verified' "a full result is reused" pv
expect 0 '^already verified' "a full result serves --no-bench" pv --no-bench
rm "$RESULTS"/*/sha
expect 0 '^GREEN: ' "a result without its full SHA is not reused" pv
alone=$(table)

setup 64
expect 0 '^GREEN: ' "side by side" pv
check "side by side: same table as one after the other" [ "$(table)" = "$alone" ]
check "every test ran once" [ \
    "$(grep -v lms_bench "$CTL/calls.log" | tr ' ' '\n' | sort)" = "$(tr ' ' '\n' <<<"$SQ_TESTS" | sort)" ]
check "no test ran in part" lacks 'only' "$CTL/calls.log"
check "every step is on its own CPUs" lacks '^none' "$CTL/opts.log"
check "every step sees that the bench has its own" [ \
    "$(wc -l <"$CTL/reserved.log")" = "$(wc -l <"$CTL/opts.log")" ]
check "the bench has its share" grep -q 'cpuset-cpus 8,40,.*jobs=16$' "$CTL/opts.log"
check "the tests have theirs" grep -q 'cpuset-cpus 16,48,.*jobs=8$' "$CTL/opts.log"
check "the containers of the runner itself too" \
    grep -q 'run .*--cpuset-cpus 16,48,.*cargo deny' "$CTL/docker.log"
IFS='|' read -r bench_cpus steps_cpus < <(split 64 1)
# "<what> <CPUs of its lane>", from the calls of taskset.
lane_cpus() {
    awk 'NR == FNR { if ($1 == "-pc") cpus[$3] = $2; next } { print $2, cpus[$1] }' \
        "$CTL/taskset.log" "$CTL/groups.log" | sort -u
}
wanted_cpus() {
    local what
    echo "lms_bench $bench_cpus"
    for what in build docker "${SQ_LANE_RELEASE[0]}" "${SQ_LANE_COVERAGE[0]}" "${SQ_LANE_DEBUG[0]}" \
        "${SQ_LANE_CAD[0]}" "$(sq_lane_rest | cut -d ' ' -f 1)"; do
        echo "$what $steps_cpus"
    done
}
check "the processes of each lane are on its CPUs" [ "$(lane_cpus)" = "$(wanted_cpus | sort -u)" ]
check "one call of taskset for each lane" [ "$(wc -l <"$CTL/taskset.log")" = 7 ]
check "every lane but the bench gives way" [ "$(sort "$CTL/renice.log")" = \
    "$(awk -v cpus="$steps_cpus" '$2 == cpus { print "-n 19 " $3 }' "$CTL/taskset.log" | sort)" ]
check "lanes.log: start, end and exit code of each lane" [ \
    "$(lanes_log)" = "$(both_ends advisories bench cad coverage debug release rest)" ]
check "lanes.log: nothing else" [ "$(wc -l < <(cat "$RESULTS"/*/lanes.log))" = 14 ]
check "the count adds up" grep -qE "^tests: ([0-9]+)/\1 ok$" "$(compgen -G "$RESULTS/*/test.txt")"
expect 0 '^already verified' "side by side: the result is reused" pv

for cpus in 4 64; do
    setup "$cpus" fail-rust_test
    expect 1 '^RED: ' "$cpus threads: a red test" pv
    check "$cpus threads: the coverage is red" grep -q 'FAILED' <<<"$(row coverage)"
    check "$cpus threads: the other steps ran" benched
    expect 1 '^already verified' "$cpus threads: a red result is kept" pv

    setup "$cpus" fail-lms_bench
    expect 1 '^RED: ' "$cpus threads: a red bench" pv
    check "$cpus threads: the tests are green beside it" [ "$(row tests)" = "| tests | ok |" ]

    setup "$cpus" fail-build
    expect 2 '^RED: ' "$cpus threads: a red build" pv
    check "$cpus threads: the tests ran after it" [ "$(row tests)" = "| tests | ok |" ]

    setup "$cpus" skip-hw_plan
    expect 1 '^RED: ' "$cpus threads: a test that left no line" pv
    check "$cpus threads: the summary names it" grep -q 'not run: hw_plan ' <<<"$(row tests)"

    setup "$cpus" part-hw_plan
    expect 1 '^RED: ' "$cpus threads: a part of a test is no result" pv
    check "$cpus threads: the summary names it too" grep -q 'not run: hw_plan ' <<<"$(row tests)"

    for suite in lms_bench lms_long; do
        for left in skip part; do
            setup "$cpus" "$left-$suite"
            expect 1 '^RED: ' "$cpus threads: $suite, $left, is no result" pv
            check "$cpus threads: the summary names $suite, $left" \
                grep -q "FAILED, not run: $suite" <<<"$(row 'LMS bench')"
        done
    done

    setup "$cpus" fail-fetch
    expect 3 '^INCOMPLETE: ' "$cpus threads: no advisory database" pv
    check "$cpus threads: nothing is kept then" absent "$RESULTS/*/rc*"

    setup "$cpus" dirty
    expect 2 'changed during the run' "$cpus threads: a tree changed during the run" pv
    check "$cpus threads: no result for it" absent "$RESULTS/*/rc*"
    rm "$PV/left-behind"

    setup "$cpus" move
    expect 2 'changed during the run' "$cpus threads: another commit checked out during the run" pv
    check "$cpus threads: no result for either" absent "$RESULTS/*/rc*"
done

setup 64 fail-build fail-rust_test fail-lms_bench
expect 2 '^RED: ' "three red lanes" pv
check "lanes.log: their exit codes, a red build included" [ \
    "$(lanes_log | grep -v ' start$' | xargs)" = \
    "advisories 0 bench 1 cad 0 coverage 1 debug 0 release 2 rest 0" ]

setup 64 die
expect 1 '^RED: ' "a lane killed from outside" pv
check "its step did not finish" grep -q 'did not finish' <<<"$(row tests)"
check "lanes.log: it has no end" [ "$(lanes_log | grep '^cad ')" = "cad start" ]

# A process that ended but that nobody has waited for yet is not running.
running() { grep -q '^State:[[:space:]]*[^ZX[:space:]]' "/proc/$1/status" 2>/dev/null; }
# Whether every step has ended, within 10 s: a killed step is no child of the runner, which can
# exit before it. Left alone they sleep for 90 s.
steps_ended() {
    local p i
    while read -r p; do
        for ((i = 0; i < 100; i++)); do running "$p" || continue 2; sleep 0.1; done
        return 1
    done <"$CTL/pids"
}
# An interrupted run stops its steps, keeps no result and gives the SHA back.
interruption() {  # interruption <cpus> <calls of bin/test at once> [--report]
    local pid i rc start how="$1 threads${3:+, $3}"
    setup "$1" hang pushed
    env "${PVENV[@]}" "$PV/bin/verify" "$PV" ${3:+"$3"} >/dev/null 2>&1 &
    pid=$!
    for ((i = 0; i < 300; i++)); do
        [ "$(wc -l 2>/dev/null <"$CTL/pids")" = "$2" ] && break
        sleep 0.1
    done
    check "$how: calls of bin/test at once: $2" [ "$(wc -l <"$CTL/pids")" = "$2" ]
    start=$SECONDS
    kill -TERM "$pid"
    wait "$pid"
    rc=$?
    check "$how: an interrupted run exits 130" [ $rc = 130 ]
    check "$how: at once, not after the step" [ $((SECONDS - start)) -lt 60 ]
    check "$how: its steps are stopped" steps_ended
    check "$how: its containers have the label" grep -q 'label melosik.verify=' "$CTL/opts.log"
    check "$how: they are looked for by it" \
        grep -q 'ps .*label=melosik.verify=' "$CTL/docker.log"
    check "$how: no result" absent "$RESULTS/*/rc*"
    check "$how: no lock left" absent "$RESULTS/melosik-*.lock"
    check "$how: GitHub is told nothing" absent "$CTL/gh.log"
}
interruption 4 1
interruption 64 6
interruption 4 1 --report

# kill -9 of the run alone: its steps go on, and write in its folder.
killed() {  # killed <cpus> <calls of bin/test at once>
    local pid i p how="$1 threads, kill -9"
    setup "$1" hang
    env "${PVENV[@]}" "$PV/bin/verify" "$PV" >/dev/null 2>&1 &
    pid=$!
    for ((i = 0; i < 300; i++)); do
        [ "$(wc -l 2>/dev/null <"$CTL/pids")" = "$2" ] && break
        sleep 0.1
    done
    check "$how: calls of bin/test at once: $2" [ "$(wc -l <"$CTL/pids")" = "$2" ]
    expect 2 "already running .*process $pid" "$how: refused while it runs" pv
    kill -9 "$pid"
    wait "$pid" 2>/dev/null
    expect 2 "already running .*process $pid" "$how: refused while its steps run" pv
    while read -r p; do
        kill -9 -- "-$(ps -o pgid= -p "$p" | tr -d ' ')"
    done <"$CTL/pids"
    check "$how: its steps are gone" steps_ended
    rm "$CTL/hang"
    expect 0 "taking over the lock .*process $pid" "$how: then taken over" pv
    check "$how: no lock left" absent "$RESULTS/melosik-*.lock"
}
killed 4 1
killed 64 6
interruption 64 6 --report

# The report. A green result is told only for a pushed commit, and only when it is complete.
setup 64
expect 2 'is not on GitHub: push the branch' "report: a commit GitHub does not have" pv --report
check "report: nothing ran for it" absent "$CTL/calls.log"
touch "$CTL/pushed"
expect 0 '' "report: verifies first" pv --report
posted() { grep -q -- "$1" "$CTL/gh.log"; }
HEAD=$(git -C "$PV" rev-parse HEAD)
check "report: this SHA, green" posted "repos/someone/thing/statuses/$HEAD .*state=success"
check "report: its own name" posted 'context=pc/verify'
check "report: the bench is included" posted 'LMS bench included'
# The whole text, so that no path nor host name can be in it, whatever they are here.
check "report: nothing else is told" [ "$(sed 's/ --jq .*//' "$CTL/gh.log")" = \
    "api -X POST repos/someone/thing/statuses/$HEAD -f state=success -f context=pc/verify -f description=bin/verify is green, LMS bench included" ]
: >"$CTL/calls.log"
expect 0 'already verified' "report: a known result" pv --report
check "report: a known result runs nothing" [ ! -s "$CTL/calls.log" ]

setup 64 pushed fail-rust_test
expect 1 '' "report: a red result" pv --report
check "report: told as red" posted 'state=failure'
check "report: never as green" lacks success "$CTL/gh.log"

setup 64 pushed fail-fetch
expect 3 'GitHub is told nothing' "report: an incomplete result" pv --report
check "report: nothing told" absent "$CTL/gh.log"

# A branch that changes what decides a merge is never reported, however green it is.
git -C "$PV" update-ref refs/remotes/origin/main HEAD
refused() {  # refused <label>: the commit of the moment, then back to main
    setup 64 pushed
    expect 2 'only the full CI may verify it' "report: $1" pv --report
    check "report: $1: nothing ran, nothing told" absent "$CTL/*.log"
    git -C "$PV" checkout -q main
}
for p in .github/workflows/verify.yml .github/workflows/other.yml bin/lib/ci.sh bin/lib/pr_gate.py \
    bin/lib/bench_rule.sh bin/lib/report.sh; do
    git -C "$PV" checkout -q --detach
    echo '# changed' >>"$PV/$p"
    commit gate
    sha=$(git -C "$PV" rev-parse HEAD)
    refused "$p changed"
done
expect 1 'only the full CI may verify it' "report: the SHA to tell is compared, not HEAD" \
    sq_check_gate_untouched "$PV" "$sha"
git -C "$PV" checkout -q --detach
git -C "$PV" mv .github/workflows/verify.yml docs/verify.yml
commit gate
refused "a workflow moved away"
git -C "$PV" checkout -q --detach
echo '# changed' >>"$PV/bin/lib/lanes.sh"
commit other
setup 64 pushed
expect 0 '' "report: another script of bin/ may be reported" pv --report
check "report: and it is told" posted 'state=success'
git -C "$PV" checkout -q main
git -C "$PV" update-ref -d refs/remotes/origin/main
setup 64 pushed
expect 2 'cannot compare this branch with origin/main' "report: no origin/main" pv --report
check "report: nothing told without a base" absent "$CTL/*.log"
git -C "$PV" update-ref refs/remotes/origin/main HEAD

echo text >"$PV/docs/page.md"
commit two
setup 64 pushed
expect 0 '' "report: a change that cannot affect the bench" pv --report
check "report: the bench did not run" eval '! benched'
check "report: and the text says so" posted 'LMS bench not run'
check "report: green all the same" posted 'state=success'
check "bench rule: a documentation change" eval '! sq_bench_needed "$PV"'
check "bench rule: no base" sq_bench_needed "$PV" origin/nothing
check "bench rule: no change" sq_bench_needed "$PV" HEAD
git -C "$PV" mv src/app/Cargo.toml docs/Cargo.toml
commit moved
check "bench rule: a file moved out of the app" sq_bench_needed "$PV"
git -C "$PV" mv docs/Cargo.toml src/app/Cargo.toml

echo '{}' >"$PV/docs/tasks/SQ-9.mut.json"
commit mutants
setup 64
expect 0 '^GREEN: ' "mutants of the task" pv_task
check "mutants: in the summary" grep -q '2 of 2 killed' <<<"$(row mutants)"
setup 64 fail-mutants
expect 1 '^RED: ' "mutants: a survivor is red" pv_task
check "mutants: red in the summary" grep -q 'FAILED: .*1 of 2 killed' <<<"$(row mutants)"
check "mutants: red in lanes.log" grep -qx 'mutants 1' <<<"$(lanes_log)"

free() { echo "$1" >"$CTL/free-mib"; }
kept() { compgen -G "$RESULTS/*/rc" >/dev/null; }
# cache_of <kind> <name>: a cache folder in the fixture scratch.
cache_of() { mkdir -p "$PV/scratch/cache/$1/$2" && echo x >"$PV/scratch/cache/$1/$2/file"; }

setup 64
free 25599
cache_of target SQ-1-melosik
cache_of target SQ-3-melosik-bridge
cache_of tmp bin-contract-SQ-4-melosik
cache_of target mutants-SQ-5-melosik
cache_of target bin-contract-mut-SQ-6-melosik
cache_of target SQ-2-melosik
cache_of pcb tree
mkdir -p "$PV/.wt/SQ-2-melosik"
out=$(pv 2>&1); rc=$?
check "floor: refused under it" [ "$rc" -eq 2 ]
check "floor: the free space and the floor are told" grep -q '25599 MiB free.*25600 MiB' <<<"$out"
for c in target/SQ-1-melosik target/SQ-3-melosik-bridge tmp/bin-contract-SQ-4-melosik \
    target/mutants-SQ-5-melosik target/bin-contract-mut-SQ-6-melosik; do
    check "floor: $c has no worktree and is named" grep -qF "cache/$c" <<<"$out"
done
check "floor: a live cache and a shared one are not named" \
    eval '! grep -qE "cache/(target/SQ-2-melosik|pcb/tree)" <<<"$out"'
for c in target/SQ-1-melosik target/SQ-3-melosik-bridge tmp/bin-contract-SQ-4-melosik; do
    check "floor: $c is not deleted" [ -f "$PV/scratch/cache/$c/file" ]
done
check "floor: no step ran" [ ! -e "$CTL/calls.log" ]

setup 64
free 100
out=$(pv 2>&1); rc=$?
check "floor: refused with no cache to name" [ "$rc" -eq 2 ]
check "floor: no list is announced" eval '! grep -q "Largest caches" <<<"$out"'
for c in df-fails df-garbled; do
    setup 64 "$c"
    free 100
    expect 0 '^GREEN: ' "floor: the run starts when $c" pv
done

setup 64
free 25600
expect 0 '^GREEN: ' "floor: exactly the floor starts" pv
check "floor: the build inside does not check again" grep -qx 'checked 1' "$CTL/disk.log"
free 100
expect 0 '^already verified' "floor: a kept result is still served" pv
setup 64
free 100
expect 0 '^GREEN: ' "floor: CI is not held" env "${PVENV[@]}" GITHUB_ACTIONS=true "$PV/bin/verify" "$PV"

full_disk_red() {  # full_disk_red <exit code> <label> <control file…>
    local want=$1 label=$2
    shift 2
    setup 64 "$@"
    expect "$want" 'disk was full' "full disk: $label" pv
    check "full disk: $label, not kept for the SHA" eval '! kept'
    check "full disk: $label, said in the summary" \
        grep -q 'disk was full.*not kept' "$RESULTS"/*/summary.md
}
full_disk_red 1 "named by a step" fail-rust_lint enospc-rust_lint
full_disk_red 1 "named by the log of a failure" fail-rust_lint enospc-log-rust_lint
full_disk_red 1 "named in lower case" fail-rust_lint enospc-lower-rust_lint
full_disk_red 1 "named by one of two logs of a line" fail-rust_lint enospc-logs-rust_lint
full_disk_red 2 "named by the build" fail-build enospc-build
full_disk_red 1 "no room left at the end" fail-rust_lint fill-rust_lint
setup 64 fail-rust_lint enospc-rust_lint pushed
expect 1 'GitHub is told nothing' "full disk: report" pv --report
check "full disk: no status" [ ! -e "$CTL/gh.log" ]

other_red() {  # other_red <exit code> <label> <control file…>
    local want=$1 label=$2
    shift 2
    setup 64 "$@"
    expect "$want" '^RED: ' "other red: $label" pv
    expect "$want" '^already verified' "other red: $label, kept for the SHA" pv
}
other_red 2 "a broken build" fail-build
other_red 1 "a failing test" fail-rust_lint
other_red 1 "a passing step names a full disk" fail-rust_lint enospc-hw_cad
setup 64 fill-rust_lint
expect 0 '^GREEN: ' "full disk: a green run on a disk left full" pv
check "full disk: that green result is kept" kept
for c in no-summary no-rc; do
    setup 64 "$c"
    expect 0 'GREEN: ' "result: $c, still reported" pv
    check "result: $c, no SHA is recorded" absent "$RESULTS/*/sha"
done
setup 64 no-summary
expect 0 'not kept for the SHA' "result: no summary, told" pv
check "result: no summary, no exit code is recorded" eval '! kept'

rm -rf "$PV"
[ $failed -eq 0 ] || exit 1
