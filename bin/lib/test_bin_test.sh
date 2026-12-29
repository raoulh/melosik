#!/usr/bin/env bash
# usage: test_bin_test.sh <worktree>
# Checks how bin/test runs its steps, on a copy in its own repository so that its scratch/ and
# its locks are not the real ones, with a stub of docker, cargo and the LMS bench. No container.
# shellcheck source=common.sh
. "$(dirname "$(readlink -f "$0")")/common.sh"
# shellcheck source=expect.sh
. "$SQ_LIB/expect.sh"
WT=$(sq_worktree "${1:-}") || exit 2
TT=$SCRATCH/tmp/test-contract-$(basename "$WT")
CTL=$TT/ctl
OUT=$TT/out
RESULTS=$TT/scratch/verify
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null

check() {  # check <label> <cmd…>
    local label=$1
    shift
    if "$@"; then echo "ok   $label"; else echo "FAIL $label"; failed=1; fi
}
# within <cmd…>: true once the command is, within 15 s.
within() {
    local i
    for ((i = 0; i < 150; i++)); do "$@" && return 0; sleep 0.1; done
    return 1
}
said() { grep -q -e "$1" "$OUT"; }
logged() { grep -q -e "$1" "$CTL/$2.log" 2>/dev/null; }
silent() { ! logged "$@"; }
lacks() { ! said "$1"; }
running() { compgen -G "$CTL/containers/c*" >/dev/null; }
stopped() { ! running; }

rm -rf "$TT" && mkdir -p "$TT/bin" "$TT/fakebin" "$TT/wt" "$RESULTS"
cp -r "$SQ_BIN/test" "$SQ_LIB" "$TT/bin/"
: >"$TT/loops"
git -C "$TT" init -q
# A copy of the repository above would share the locks of the real runs.
[ -d "$TT/.git" ] || die "no repository in $TT"

# The stub of cargo prints a result with $CTL/ran tests passed, and the one of the bench leaves
# a process behind, as the control loop of the real one.
cat >>"$TT/bin/lib/tests.sh" <<EOF
sq_rust() {
    shift
    echo "\$*" >>"$CTL/cargo.log"
    case " \$* " in *" --no-run "*) return 0 ;; esac
    flock -n "$RESULTS/bench.lock" true || echo held >>"$CTL/lock.log"
    echo "running \$(cat "$CTL/ran") test"
    echo "test result: ok. \$(cat "$CTL/ran") passed; 0 failed; 3 ignored; 0 measured; 9 filtered out; finished in 0s"
}
t_opts() { echo "\$SQ_DOCKER_OPTS" >>"$CTL/opts.log"; }
t_hold() {
    echo "\$SQ_DOCKER_OPTS" >>"$CTL/opts.log"
    docker run --rm "\${SQ_DOCKER_ARGS[@]}" --label melosik.task=wt image
    echo after >>"$CTL/after.log"
}
EOF
cat >"$TT/bin/lib/lms_bench.sh" <<EOF
echo "\$2" >>"$CTL/bench.log"
case \$2 in
    paths) echo "net ctl" ;;
    up) nohup sleep 60 >/dev/null 2>&1 &
        echo \$! >>"$TT/loops" ;;
esac
EOF
# A container is a file with its options: "run" lasts as long as the file.
cat >"$TT/fakebin/docker" <<EOF
#!/usr/bin/env bash
echo "\$*" >>"$CTL/docker.log"
cd "$CTL/containers" || exit 1
verb=\$1
filter=\${*: -1}
shift
case \$verb in
    run) echo "\$*" >"c\$\$"
        # As the client of a container whose first process ignores the signal.
        trap '' TERM INT
        for ((i = 0; i < 600; i++)); do [ -e "c\$\$" ] || break; sleep 0.1; done
        exit 137 ;;
    ps) grep -l -F -e "\${filter#label=}" -- * 2>/dev/null ;;
    rm) shift; rm -f -- "\$@" ;;
esac
EOF
printf '#!/usr/bin/env bash\necho "$*" >>"%s"\n' "$CTL/taskset.log" >"$TT/fakebin/taskset"
cat >"$TT/fakebin/lscpu" <<EOF
#!/usr/bin/env bash
n=\$(cat "$CTL/cpus")
echo "# CPU,Core"
for ((i = 0; i < n; i++)); do echo "\$i,\$((i % (n / 2)))"; done
EOF
chmod +x "$TT"/fakebin/*

TTENV=(-u SQ_DOCKER_OPTS -u SQ_JOBS -u SQ_ONLY -u SQ_BENCH_LOCKED "PATH=$TT/fakebin:$PATH")
setup() {  # setup <cpus>: no log, no container
    rm -rf "$CTL"
    mkdir -p "$CTL/containers"
    echo "$1" >"$CTL/cpus"
    echo 1 >"$CTL/ran"
}
# tt [VAR=value…] <args of bin/test>: output in $OUT too.
tt() {
    local vars=()
    while [[ ${1:-} == *=* ]]; do vars+=("$1"); shift; done
    env "${TTENV[@]}" "${vars[@]}" "$TT/bin/test" "$TT/wt" "$@" 2>&1 | tee "$OUT"
    return "${PIPESTATUS[0]}"
}
# start <args of bin/test>: in the background, in $pid. Its own process group: bash would make
# it ignore SIGINT otherwise.
start() {
    set -m
    env "${TTENV[@]}" "$TT/bin/test" "$TT/wt" "$@" >"$OUT" 2>&1 &
    pid=$!
    set +m
}
# hold <file or folder>: another process holds its lock, in $holder.
hold() {
    exec 7<"$1"
    flock 7
    sleep 60 &
    holder=$!
    exec 7<&-
}
release() { kill -9 "$holder"; wait "$holder"; } 2>/dev/null
last_is() { tail -1 "$OUT" | grep -q -E "$1"; }

# --- a part of a suite
setup 4
expect 2 'usage: .*--only' "only: a suite that refuses it" tt bin_contract --only name
expect 2 'usage: .*--only' "only: two suites" tt rust_test lms_bench --only name
expect 2 'usage: .*--only' "only: no suite" tt --only name
expect 2 'usage: .*--only' "only: no filter" tt rust_test --only
expect 2 'usage: .*--only' "only: a test beside it" tt rust_test --only name opts
expect 2 'usage: .*--only' "only: an option in place of a name" tt rust_test --only --ignored
check "only: nothing ran for the refused ones" [ ! -e "$CTL/cargo.log" ]
part='^part of [a-z_]+, --only [a-z_]+: (ok|FAILED), not a result for bin/verify$'
expect 0 '' "only: rust_test" tt rust_test --only name
check "only: the filter reaches the tests" logged '^cargo test --workspace .* -- name$' cargo
check "only: the last line says that it is a part" last_is "$part"
check "only: no line of a complete suite" lacks '^ok     rust_test$\|^tests: '
expect 0 '' "only: lms_bench" tt lms_bench --only name
check "only: lms_bench keeps the long run out" \
    logged '-- --ignored --test-threads=1 --skip melosik_holds.* name$' cargo
check "only: lms_bench, a part" last_is "$part"
expect 0 '' "only: lms_long" tt lms_long --only group_offset
check "only: lms_long, a part" last_is "$part"
setup 4
expect 1 '' "only: lms_long, no match" tt lms_long --only name
check "only: lms_long, no match, no bench" [ ! -e "$CTL/bench.log" ]
check "only: lms_long, no match, a part" last_is "$part"
echo 0 >"$CTL/ran"
expect 1 'no test .*name' "only: rust_test, no match" tt rust_test --only name
check "only: no match, a part" last_is "$part"
expect 1 'no test .*name' "only: lms_bench, no match" tt lms_bench --only name
setup 4
tt SQ_ONLY=name rust_test >/dev/null
check "only: not taken from the environment" silent ' name$' cargo
check "only: a complete suite measures the coverage" logged 'llvm-cov --no-report' cargo

# --- the lock of the bench
LOCK=$RESULTS/bench.lock
waits='^waiting for the LMS bench of another run$'
touch "$LOCK"
for suite in lms_bench lms_long; do
    setup 4
    hold "$LOCK"
    start "$suite"
    check "lock: a second $suite says that it waits" within said "$waits"
    check "lock: a second $suite does not start" [ ! -e "$CTL/bench.log" ]
    release
    wait "$pid"
    check "lock: $suite runs once the first one has ended" said "^ok     $suite\$"
    check "lock: $suite holds it" logged held lock
    check "lock: free after $suite, its control loop still there" flock -n "$LOCK" true
done
setup 4
expect 0 '' "lock: a process that died leaves nothing" tt lms_bench
check "lock: no wait after it" lacks "$waits"
hold "$LOCK"
expect 0 '' "lock: another test does not take it" tt opts
check "lock: nor waits for it" lacks "$waits"
expect 0 '' "lock: held by the caller" timeout 20 env "${TTENV[@]}" SQ_BENCH_LOCKED=1 \
    "$TT/bin/test" "$TT/wt" lms_bench lms_long
release

# --- a stopped run
for signal in TERM INT HUP; do
    setup 4
    echo "--label melosik.task=wt image" >"$CTL/containers/other"
    start hold opts
    check "stop, $signal: a container runs" within running
    since=$SECONDS
    kill -"$signal" "$pid"
    # A run that does not stop would last as long as its container.
    within eval '! kill -0 "$pid" 2>/dev/null' || rm -f "$CTL"/containers/c*
    wait "$pid"
    rc=$?
    check "stop, $signal: exit code 130" [ $rc = 130 ]
    check "stop, $signal: at once" [ $((SECONDS - since)) -lt 10 ]
    check "stop, $signal: its container is removed" stopped
    check "stop, $signal: the one of another run stays" [ -e "$CTL/containers/other" ]
    check "stop, $signal: the step does not go on" [ ! -e "$CTL/after.log" ]
    check "stop, $signal: nor the next one" [ "$(wc -l <"$CTL/opts.log")" = 1 ]
    rm -f "$CTL"/containers/c*
done

# --- the cores of the bench. With 64 threads, n and n+32 on one core, they are 8-15 and 40-47.
off=$(printf '%s\n' {0..7} {16..31} | while read -r n; do printf '%s\n%s\n' "$n" $((n + 32)); done | paste -s -d ,)
all=$(for n in {0..31}; do printf '%s\n%s\n' "$n" $((n + 32)); done | paste -s -d ,)
V=$RESULTS/melosik-0123456789ab.lock
setup 64
expect 0 '' "cores: no verification" tt opts
check "cores: the whole machine then" silent cpuset opts
check "cores: and no process moved" [ ! -e "$CTL/taskset.log" ]
mkdir "$V"
expect 0 '' "cores: a verification killed long ago" tt opts
check "cores: its folder does not count" silent cpuset opts
hold "$V"
expect 0 '' "cores: a verification runs" tt opts
check "cores: its bench is alone on its own" logged "--cpuset-cpus $off\( \|\$\)" opts
check "cores: the processes of the host too" logged "^-a -pc $off " taskset
setup 64
expect 0 '' "cores: under the verification itself" \
    tt "SQ_DOCKER_OPTS=--cpuset-cpus 1,2 --label melosik.verify=x" opts
check "cores: its lane keeps its own" silent "cpuset.*cpuset\|$off" opts
setup 8
expect 0 '' "cores: a small machine" tt opts
check "cores: not shared" silent cpuset opts
release
setup 64
echo "--label melosik.task=wt image" >"$CTL/containers/other"
start hold
check "cores: a container runs first" within running
hold "$V"
check "cores: moved off when a verification starts" within logged "^update --cpuset-cpus $off c" docker
check "cores: the one of another run stays where it is" silent "^update.*other" docker
check "cores: its processes too" logged "^-a -pc $off " taskset
release
check "cores: given back when it ends" within logged "^update --cpuset-cpus $all c" docker
rm -f "$CTL"/containers/c*
wait "$pid"
rmdir "$V"

while read -r p; do kill "$p" 2>/dev/null; done <"$TT/loops"
exit "$failed"
