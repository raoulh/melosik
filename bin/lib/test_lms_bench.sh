#!/usr/bin/env bash
# usage: test_lms_bench.sh <worktree>
# Offline tests of lms_bench.sh: up, down and the control loop run against a fake docker that
# records its arguments, in scratch/tmp/. No container, no network.
# shellcheck source=common.sh
. "$(dirname "$(readlink -f "$0")")/common.sh"
WT=$(sq_worktree "${1:-}")
FX=$SCRATCH/tmp/lms-bench-$(basename "$WT")
BENCH_SH=$SQ_LIB/lms_bench.sh
failed=0

rm -rf -- "$FX"
mkdir -p "$FX"
cat >"$FX/docker" <<'EOF'
#!/usr/bin/env bash
# Fake docker: logs its argv, keeps the started players in a file, answers serverstatus.
printf '%s\n' "$*" >>"$FAKE_DIR/calls"
case $1 in
    run)
        for a in "$@"; do
            case $a in lmscommunity/*) [ ! -f "$FAKE_DIR/no-lms-image" ] || exit 125 ;; esac
        done
        prev=
        for a in "$@"; do
            [ "$prev" = bench-player ] && echo "$a" >>"$FAKE_DIR/players"
            prev=$a
        done
        echo c1 >"$FAKE_DIR/ps"
        ;;
    exec)
        players=$(sed 's/.*/{"playerid":"&","connected":1}/' "$FAKE_DIR/players" 2>/dev/null |
            paste -s -d ,)
        printf '{"result":{"info total songs":3,"rescan":0,"players_loop":[%s]}}' "$players"
        ;;
    ps) cat "$FAKE_DIR/ps" 2>/dev/null ;;
    rm) rm -f "$FAKE_DIR/ps" ;;
    restart) [ ! -f "$FAKE_DIR/hang" ] || exec sleep 300 ;;
esac
exit 0
EOF
chmod +x "$FX/docker"
export FAKE_DIR=$FX SQ_BENCH_DOCKER=$FX/docker SQ_BENCH_DIR=$FX/bench SQ_BENCH_READY_TIMEOUT=5
export SQ_BENCH_REQ_TIMEOUT=3
CTL=$FX/bench/ctl

ok()   { echo "ok   $1"; }
fail() { echo "FAILED: $1"; failed=$((failed + 1)); }

# reply_of <id>: waits for the loop's answer and prints "ok|err <reply>", or "none".
reply_of() {
    local i kind
    for ((i = 0; i < 100; i++)); do
        for kind in ok err; do
            if [ -f "$CTL/$1.$kind" ] && [ ! -L "$CTL/$1.$kind" ]; then
                echo "$kind $(cat "$CTL/$1.$kind")"
                rm -f "$CTL/$1.$kind"
                return
            fi
        done
        sleep 0.1
    done
    echo "none"
}

# ask <id> <text>: writes a request the way the testkit does, then waits for its reply.
ask() {
    printf '%s' "$2" >"$CTL/$1.tmp" && mv "$CTL/$1.tmp" "$CTL/$1.req" && reply_of "$1"
}

# check <name>: passes if the last command succeeded.
check() { if [ $? -eq 0 ]; then ok "$1"; else fail "$1"; fi; }

expect() {  # expect <name> <glob> <actual>
    # shellcheck disable=SC2053 # $2 is a glob on purpose
    if [[ $3 == $2 ]]; then ok "$1"; else fail "$1: got '$3', want '$2'"; fi
}

calls() { wc -l <"$FX/calls"; }

touch "$FX/no-lms-image"
out=$(bash "$BENCH_SH" "$WT" up 2>&1)
rc=$?
if [ $rc -ne 0 ] && [[ $out == *"cannot start LMS"* ]] && [ ! -f "$FX/bench/loop.pid" ]; then
    ok "up fails when the LMS image cannot run"
else
    fail "up with no LMS image: rc=$rc, $out"
fi
rm -f "$FX/no-lms-image"

if bash "$BENCH_SH" "$WT" up >"$FX/up.log" 2>&1; then ok "up"; else fail "up: $(tail -5 "$FX/up.log")"; fi
pid=$(cat "$FX/bench/loop.pid" 2>/dev/null)
if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then ok "loop running"; else fail "loop not running"; fi
grep -q -- "--internal --label melosik.task=" "$FX/calls"
check "network is internal and labelled"
grep "lmscommunity/" "$FX/calls" | grep -q -- "-u $(id -u):$(id -g) "
check "LMS runs as the user"
grep -q "lyrionmusicserver:9.1.2@sha256:" "$FX/calls"
check "LMS image pinned by digest"

expect "restart-lms" "ok*" "$(ask r1 restart-lms)"
grep -q "^restart -t 5 " "$FX/calls"
check "restart-lms restarts LMS"

mac=0a:1b:2c:3d:4e:5f
expect "start-player" "ok*" "$(ask p1 "start-player $mac")"
grep -q -- "--label melosik.bench.mac=$mac .*bench-player $mac bench-${mac//:/}" "$FX/calls"
check "start-player runs the reference player with that MAC"
expect "stop-player" "ok*" "$(ask p2 "stop-player $mac")"

n=$(calls)
for req in "rm -rf /" "restart-lms;id" "restart-lms; touch $FX/pwned" "\$(touch $FX/pwned)" "start-player" \
    "start-player 0A:1B:2C:3D:4E:5F" "start-player 0a:1b:2c:3d:4e" "stop-player $mac x" \
    "start-player $mac;touch $FX/pwned" "restart-lms
start-player $mac" "pause"; do
    expect "refused: ${req//$'\n'/\\n}" "err refused: *" "$(ask u1 "$req")"
done
[ "$(calls)" -eq "$n" ] && [ ! -e "$FX/pwned" ]
check "refused requests reach neither docker nor a shell"

expect "oversized request" "err refused: malformed*" "$(ask big "$(printf 'restart-lms%0200d' 0)")"
printf 'restart-lms\0' >"$CTL/nul.tmp" && mv "$CTL/nul.tmp" "$CTL/nul.req"
expect "request with a NUL byte" "err refused: malformed*" "$(reply_of nul)"
ln -s /etc/hostname "$CTL/lnk.req"
expect "symlink request" "err refused: not a regular file" "$(reply_of lnk)"
touch "$CTL/bad.name.req"
for ((i = 0; i < 20; i++)); do [ -e "$CTL/bad.name.req" ] || break; sleep 0.1; done
[ ! -e "$CTL/bad.name.req" ]
check "badly named request dropped"
ln -s "$FX/target" "$CTL/lnk2.err"
expect "reply replaces a planted link" "err*" "$(ask lnk2 pause)"
[ ! -e "$FX/target" ]
check "planted link not followed"

touch "$FX/hang"
t0=$SECONDS
expect "stuck request times out" "err timed out after 3s" "$(ask h1 restart-lms)"
[ $((SECONDS - t0)) -lt 9 ]
check "timeout is bounded"
rm -f "$FX/hang"
expect "loop still answers after a timeout" "ok*" "$(ask r2 restart-lms)"

if bash "$BENCH_SH" "$WT" down >"$FX/down.log" 2>&1; then ok "down"; else fail "down: $(cat "$FX/down.log")"; fi
! kill -0 "$pid" 2>/dev/null
check "down stops the loop"
[ ! -e "$FX/bench/loop.pid" ] && [ ! -e "$CTL" ]
check "down removes the pid file and ctl"
grep -q "^ps -aq --filter label=melosik.task=.* --filter label=melosik.bench" "$FX/calls" &&
    grep -q "^network ls -q --filter label=melosik.task=" "$FX/calls" &&
    ! grep -q -E "ancestor=|^rm .*lmscommunity" "$FX/calls"
check "cleanup selects by label, never by image"

SQ_BENCH_TTL=1 bash "$BENCH_SH" "$WT" up >"$FX/up2.log" 2>&1
pid=$(cat "$FX/bench/loop.pid" 2>/dev/null)
for ((i = 0; i < 60; i++)); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
[ -n "$pid" ] && ! kill -0 "$pid" 2>/dev/null
check "loop stops after its TTL"
bash "$BENCH_SH" "$WT" down >/dev/null 2>&1

echo "summary: lms bench control: $failed failed"
[ $failed -eq 0 ]
