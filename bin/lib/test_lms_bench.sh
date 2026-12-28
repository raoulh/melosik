#!/usr/bin/env bash
# usage: test_lms_bench.sh <worktree>
# Offline tests of lms_bench.sh: up, down and the control loop run against a fake docker that
# records its arguments, in scratch/tmp/. No container, no network.
# The checks below read the whole command line of docker.
unset SQ_DOCKER_OPTS
# shellcheck source=common.sh
. "$(dirname "$(readlink -f "$0")")/common.sh"
WT=$(sq_worktree "${1:-}") || exit 2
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
        if [ -f "$FAKE_DIR/flood" ]; then
            rm -f "$FAKE_DIR/flood"
            head -c 3000000 /dev/zero || touch "$FAKE_DIR/cut"
            exit 0
        fi
        players=$(sed 's/.*/{"playerid":"&","connected":1}/' "$FAKE_DIR/players" 2>/dev/null |
            paste -s -d ,)
        printf '{"result":{"info total songs":%s,"rescan":0,"players_loop":[%s]}}' "$FAKE_SONGS" "$players"
        ;;
    ps) cat "$FAKE_DIR/ps" 2>/dev/null ;;
    rm) rm -f "$FAKE_DIR/ps" ;;
    restart)
        [ ! -f "$FAKE_DIR/hang" ] || exec sleep 300
        [ ! -f "$FAKE_DIR/fail" ] || exit 1
        ;;
esac
exit 0
EOF
chmod +x "$FX/docker"
# The fake LMS reports the library size the bench waits for, so the count lives in one place.
FAKE_SONGS=$(sed -n 's/^SONGS=//p' "$BENCH_SH")
: "${FAKE_SONGS:?no SONGS= line in $BENCH_SH}"
export FAKE_DIR=$FX FAKE_SONGS SQ_BENCH_DOCKER=$FX/docker SQ_BENCH_DIR=$FX/bench
export SQ_BENCH_READY_TIMEOUT=5
export SQ_BENCH_REQ_TIMEOUT=3 SQ_BENCH_TTL=60 SQ_BENCH_LOGS=$FX/logs
CTL=$FX/bench/ctl
COPY=$FX/bench/bin/lms_bench.sh
# A failed assertion must not leave a loop behind.
trap 'bash "$BENCH_SH" "$WT" down >/dev/null 2>&1' EXIT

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

n=$(calls 2>/dev/null || echo 0)
out=$(SQ_BENCH_LMS_LOG='player.sync=debug;rm' bash "$BENCH_SH" "$WT" up 2>&1)
rc=$?
[ $rc -ne 0 ] && [[ $out == *"bad SQ_BENCH_LMS_LOG"* ]] &&
    ! tail -n +"$((n + 1))" "$FX/calls" | grep -q "lmscommunity/"
check "a bad LMS log spec is refused before LMS starts"

touch "$FX/flood"
spec=player.sync=debug,player.source=info
if SQ_BENCH_LMS_LOG=$spec bash "$BENCH_SH" "$WT" up >"$FX/up.log" 2>&1
then ok "up"; else fail "up: $(tail -5 "$FX/up.log")"; fi
grep "lmscommunity/" "$FX/calls" | tail -1 | grep -q -- "--httpport 9000 --logging $spec\$"
check "the LMS log spec reaches LMS as --logging"
[ -f "$FX/cut" ]
check "an LMS answer is cut on the host side at 1 MiB"
pid=$(cat "$FX/bench/loop.pid" 2>/dev/null)
if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then ok "loop running"; else fail "loop not running"; fi
grep -q -- "--internal --label melosik.task=" "$FX/calls"
check "network is internal and labelled"
grep "lmscommunity/" "$FX/calls" | grep -q -- "-u $(id -u):$(id -g) "
check "LMS runs as the user"
grep -q "lyrionmusicserver:9.1.2@sha256:" "$FX/calls"
check "LMS image pinned by digest"
run="$(basename "$WT")-[0-9a-f]{8}"
grep -q -E -- "--name melosik-$run-lms --label melosik.task=.* --label melosik.bench.run=$run " \
    "$FX/calls" &&
    grep -q -E -- "--label melosik.bench.run=$run --label melosik.bench=network melosik-$run-bench" \
        "$FX/calls"
check "names and labels carry a per-checkout discriminator"
[[ $(bash "$BENCH_SH" "$WT" paths) =~ ^melosik-$run-bench\ $CTL$ ]]
check "paths prints the network and the ctl folder"
[ "$(stat -c %a "$FX/bench" "$CTL" "$FX/bench/work" "$FX/bench/config" | sort -u)" = 700 ]
check "bench folders are private to the user"
# The loop is forked by `up` and may not have run its exec yet.
line=
for ((i = 0; i < 50; i++)); do
    line=$(tr '\0' ' ' 2>/dev/null <"/proc/$pid/cmdline")
    [[ $line == *"bash $COPY $WT loop"* ]] && break
    sleep 0.1
done
if [[ $line == *"bash $COPY $WT loop"* ]]; then ok "the loop runs from its private copy"
else fail "the loop runs from its private copy: command line '$line'"; fi
cmp -s "$COPY" "$BENCH_SH"
check "the private copy is identical to the script"
grep -q -- "^exec .* curl -s -m 3 --max-filesize 1M " "$FX/calls"
check "LMS answers are bounded in size"

expect "restart-lms" "ok*" "$(ask r1 restart-lms)"
grep -q "^restart -t 5 " "$FX/calls"
check "restart-lms restarts LMS"

mac=0a:1b:2c:3d:4e:5f
expect "start-player" "ok*" "$(ask p1 "start-player $mac")"
grep -q -- "--label melosik.bench.mac=$mac .*bench-player $mac bench-${mac//:/}" "$FX/calls"
check "start-player runs the reference player with that MAC"
grep -q -- "-v $CTL/cap:/cap .*bench-player $mac bench-${mac//:/} /cap/${mac//:/}.pcm\$" "$FX/calls"
check "the capture folder is mounted and the capture file named after the MAC"
[ -d "$CTL/cap" ]
check "up creates the capture folder"
touch "$CTL/cap/${mac//:/}.pcm" "$CTL/cap/${mac//:/}.rec"
expect "start-player with options" "ok*" "$(ask p3 "start-player $mac -a 32 -r 48000")"
grep -q -- "bench-player $mac bench-${mac//:/} /cap/${mac//:/}.pcm -a 32 -r 48000\$" "$FX/calls"
check "options reach the player's argv, one word each"
[ ! -e "$CTL/cap/${mac//:/}.pcm" ] && [ ! -e "$CTL/cap/${mac//:/}.rec" ]
check "start-player removes the previous capture and its stamps"
expect "start-player with one option" "ok*" "$(ask p4 "start-player $mac -r 22050")"
grep -q -- "/cap/${mac//:/}.pcm -r 22050\$" "$FX/calls"
check "a single option is passed alone"
expect "stop-player" "ok*" "$(ask p2 "stop-player $mac")"
grep -q -E -- "^ps -aq --filter label=melosik.task=.* --filter label=melosik.bench.run=$run --filter label=melosik.bench.mac=$mac" "$FX/calls"
check "stop-player selects this run's player only"
touch "$FX/fail"
expect "a failed action replies its rc only" "err failed (rc=1)" "$(ask f1 restart-lms)"
rm -f "$FX/fail"

n=$(calls)
for req in "rm -rf /" "restart-lms;id" "restart-lms; touch $FX/pwned" "\$(touch $FX/pwned)" "start-player" \
    "start-player 0A:1B:2C:3D:4E:5F" "start-player 0a:1b:2c:3d:4e" "stop-player $mac x" \
    "start-player $mac;touch $FX/pwned" "start-player $mac -a 24" "start-player $mac -a 16 -a 32" \
    "start-player $mac -r 48000 -a 32" "start-player $mac -r 12" "start-player $mac -r 1234567" \
    "start-player $mac -o /tmp/x" "start-player $mac -a 16;touch $FX/pwned" "start-player $mac -a" \
    "start-player $mac -a 16 -r \$(id)" "start-player $mac  -a 16" "stop-player $mac -a 16" "restart-lms
start-player $mac" "pause" "start-player ../../$mac" "stop-player $mac/../.."; do
    expect "refused: ${req//$'\n'/\\n}" "err refused: *" "$(ask u1 "$req")"
done
[ "$(calls)" -eq "$n" ] && [ ! -e "$FX/pwned" ]
check "refused requests reach neither docker nor a shell"

expect "oversized request" "err refused: malformed*" "$(ask big "$(printf 'restart-lms%0200d' 0)")"
printf 'restart-lms\0' >"$CTL/nul.tmp" && mv "$CTL/nul.tmp" "$CTL/nul.req"
expect "request with a NUL byte" "err refused: malformed*" "$(reply_of nul)"
head -c 10000000 /dev/zero >"$CTL/huge.tmp" && mv "$CTL/huge.tmp" "$CTL/huge.req"
expect "huge request" "err refused: malformed*" "$(reply_of huge)"
n=$(calls)
printf 'restart-lms' >"$FX/target-req"
ln -s "$FX/target-req" "$CTL/lnk.req"
expect "symlink request" "err refused: not a regular file" "$(reply_of lnk)"
[ "$(cat "$FX/target-req")" = restart-lms ] && [ "$(calls)" -eq "$n" ]
check "symlink target neither moved nor acted on"
mkfifo "$CTL/fifo.req"
expect "FIFO request" "err refused: not a regular file" "$(reply_of fifo)"
mkdir "$CTL/dir.req"
expect "directory request" "err refused: not a regular file" "$(reply_of dir)"
for bad in "bad.name" "x..y" "a b" "$(printf 'x%.0s' {1..65})"; do
    touch "$CTL/$bad.req"
    for ((i = 0; i < 20; i++)); do [ -e "$CTL/$bad.req" ] || break; sleep 0.1; done
    [ ! -e "$CTL/$bad.req" ]
    check "badly named request dropped: ${bad:0:12}"
done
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

mkdir -p "$FX/bench/config/logs" && echo "lms line" >"$FX/bench/config/logs/server.log"
if bash "$BENCH_SH" "$WT" down >"$FX/down.log" 2>&1; then ok "down"; else fail "down: $(cat "$FX/down.log")"; fi
kept=$(sed -n 's/^summary: LMS log: //p' "$FX/down.log")
[[ $kept == "$FX/logs/$(basename "$WT")-lms-server-"*.log ]] && [ "$(cat "$kept")" = "lms line" ]
check "down keeps the LMS log beside the step logs"
! kill -0 "$pid" 2>/dev/null
check "down stops the loop"
[ ! -e "$FX/bench/loop.pid" ] && [ ! -e "$CTL" ]
check "down removes the pid file and ctl"
rm -f "$FX/stuck.ready"
bash -c 'trap "" TERM; : >"$1"; while :; do sleep 0.2; done' "$COPY $WT loop" "$FX/stuck.ready" &
stuck=$!
disown $stuck
echo $stuck >"$FX/bench/loop.pid"
# A TERM that lands before the trap would end it, and the case would pass without a KILL.
for ((i = 0; i < 50; i++)); do
    [ -e "$FX/stuck.ready" ] && break
    sleep 0.1
done
[ -e "$FX/stuck.ready" ]
check "the stuck loop ignores TERM"
bash "$BENCH_SH" "$WT" down >"$FX/down.log" 2>&1
! kill -0 $stuck 2>/dev/null
check "down kills a loop that ignores TERM"
kill -KILL $stuck 2>/dev/null
grep -q "^ps -aq --filter label=melosik.task=.* --filter label=melosik.bench" "$FX/calls" &&
    grep -q "^network ls -q --filter label=melosik.task=" "$FX/calls" &&
    ! grep -q -E "ancestor=|^rm .*lmscommunity" "$FX/calls"
check "cleanup selects by label, never by image"

mkdir -p "$FX/outside"
touch "$FX/outside/keep"
for d in music config; do rm -rf "${FX:?}/bench/$d" && ln -s "$FX/outside" "$FX/bench/$d"; done
SQ_BENCH_TTL=1 bash "$BENCH_SH" "$WT" up >"$FX/up2.log" 2>&1
[ -d "$FX/bench/music" ] && [ ! -L "$FX/bench/music" ] && [ ! -L "$FX/bench/config" ] &&
    [ -e "$FX/outside/keep" ] && [ ! -e "$FX/outside/prefs" ]
check "up recreates music and config, never following a planted link"
pid=$(cat "$FX/bench/loop.pid" 2>/dev/null)
n=$(calls)
for ((i = 0; i < 60; i++)); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
[ -n "$pid" ] && ! kill -0 "$pid" 2>/dev/null
check "loop stops after its TTL"
tail -n +"$((n + 1))" "$FX/calls" | grep -q "^network ls -q --filter label=melosik.task=" &&
    [ ! -e "$CTL" ] && [ ! -e "$FX/bench/loop.pid" ]
check "TTL expiry cleans the bench up"
bash "$BENCH_SH" "$WT" down >/dev/null 2>&1

mkdir -p "$FX/ctx1" "$FX/ctx2" "$FX/ctx3"
printf 12 >"$FX/ctx1/a" && printf 3 >"$FX/ctx1/b"
printf 1 >"$FX/ctx2/a" && printf 23 >"$FX/ctx2/b"
cp -r "$FX/ctx1/." "$FX/ctx3/" && touch -d @1 "$FX/ctx3/a"
t1=$(bash "$BENCH_SH" "$WT" _tag "$FX/ctx1")
[[ $t1 =~ ^melosik-bench:[0-9a-f]{12}$ ]] && [ "$t1" != "$(bash "$BENCH_SH" "$WT" _tag "$FX/ctx2")" ] &&
    [ "$t1" = "$(bash "$BENCH_SH" "$WT" _tag "$FX/ctx3")" ]
check "the image tag hashes file names and boundaries, not dates"

echo "summary: lms bench control: $failed failed"
[ $failed -eq 0 ]
