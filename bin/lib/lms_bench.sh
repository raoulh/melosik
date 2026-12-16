#!/usr/bin/env bash
# usage: lms_bench.sh <worktree> up|down
# The LMS test bench, run on the host (contract: docs/software/tests.md, "LMS bench"). `up`
# starts a labelled internal network, LMS with a generated library, and the control loop that
# answers the requests the tests write in the ctl folder. `down` stops all of it, by label.
# No container ever gets the Docker socket: only this host script starts or stops containers.
# shellcheck source=common.sh
. "$(dirname "$(readlink -f "$0")")/common.sh"
set -u
SELF=$(readlink -f "$0")
WT=$(sq_worktree "${1:-}")
NAME=$(basename "$WT")
BENCH=${SQ_BENCH_DIR:-$SCRATCH/cache/bench/$NAME}
CTL=$BENCH/ctl
# Never mounted in a container: requests are moved here before they are read.
WORK=$BENCH/work
LABEL=melosik.task=$NAME
NET=melosik-$NAME-bench
LMS=melosik-$NAME-lms
DOCKER=${SQ_BENCH_DOCKER:-docker}
LMS_IMAGE=lmscommunity/lyrionmusicserver:9.1.2@sha256:260891cfdd507d67eff7da38bb4bf012fdb2c5a2f7700916760c6bdba7e53b38
# The loop exits on its own after TTL seconds, even if `down` never comes.
TTL=${SQ_BENCH_TTL:-3600}
REQ_TIMEOUT=${SQ_BENCH_REQ_TIMEOUT:-120}
READY_TIMEOUT=${SQ_BENCH_READY_TIMEOUT:-90}
SONGS=3
ACTION=
MAC_RE='^[0-9a-f]{2}(:[0-9a-f]{2}){5}$'
export LC_ALL=C

log() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*"; }

bench_tag() {
    local dir=$WT/src/container/bench
    # The whole folder is the build context: any file in it changes the image.
    echo "melosik-bench:$(cat "$dir"/* | sha256sum | cut -c1-12)"
}

bench_image() {
    local tag
    tag=$(bench_tag)
    "$DOCKER" image inspect "$tag" >/dev/null 2>&1 && return 0
    mkdir -p "$SCRATCH/cache"
    (
        flock 9
        "$DOCKER" image inspect "$tag" >/dev/null 2>&1 ||
            "$DOCKER" build --label melosik.image=bench -t "$tag" "$WT/src/container/bench"
    ) 9>"$SCRATCH/cache/bench-image.lock"
}

# Containers of the bench and the network, selected by the task label, never by image.
cleanup() {
    local ids
    ids=$("$DOCKER" ps -aq --filter "label=$LABEL" --filter label=melosik.bench)
    # shellcheck disable=SC2086 # ids are docker hex ids, one per word
    [ -z "$ids" ] || "$DOCKER" rm -f $ids >/dev/null
    ids=$("$DOCKER" network ls -q --filter "label=$LABEL")
    # shellcheck disable=SC2086
    [ -z "$ids" ] || "$DOCKER" network rm $ids >/dev/null
}

rpc() {
    "$DOCKER" exec "$LMS" curl -s -m 3 -H 'Content-Type: application/json' \
        --data-binary "$1" http://127.0.0.1:9000/jsonrpc.js
}

# Prints "<songs> <scanning> <connected player ids…>" from serverstatus, nothing if LMS is down.
lms_status() {
    rpc '{"id":1,"method":"slim.request","params":["",["serverstatus","0","50"]]}' |
        python3 -I -c '
import json, sys
try:
    r = json.load(sys.stdin)["result"]
    ids = [p["playerid"] for p in r.get("players_loop", []) if p.get("connected") == 1]
    print(int(r.get("info total songs", 0)), int(r.get("rescan", 0)), *ids)
except Exception:
    pass'
}

# Ready when LMS answers and has scanned the whole library; a fresh config needs one rescan.
wait_ready() {
    local end=$((SECONDS + READY_TIMEOUT)) st rescanned=0
    while [ $SECONDS -lt $end ]; do
        read -r -a st <<<"$(lms_status)"
        if [ ${#st[@]} -ge 2 ]; then
            [ "${st[0]}" -eq $SONGS ] && [ "${st[1]}" -eq 0 ] && return 0
            if [ "${st[0]}" -eq 0 ] && [ "${st[1]}" -eq 0 ] && [ $rescanned -eq 0 ]; then
                rpc '{"id":2,"method":"slim.request","params":["",["rescan"]]}' >/dev/null
                rescanned=1
            fi
        fi
        sleep 0.5
    done
    echo "LMS not ready after ${READY_TIMEOUT}s (logs: $BENCH/config/logs)" >&2
    return 1
}

player_name() { echo "melosik-$NAME-sl-${1//:/}"; }

act_restart_lms() {
    "$DOCKER" restart -t 5 "$LMS" >/dev/null && wait_ready
}

act_stop_player() {
    local ids
    ids=$("$DOCKER" ps -aq --filter "label=$LABEL" --filter "label=melosik.bench.mac=$1")
    # shellcheck disable=SC2086
    [ -z "$ids" ] || "$DOCKER" rm -f $ids >/dev/null
}

# Ready when LMS lists the player as connected.
act_start_player() {
    local mac=$1 end=$((SECONDS + READY_TIMEOUT)) st
    act_stop_player "$mac" || return 1
    "$DOCKER" run -d -u "$(id -u):$(id -g)" --name "$(player_name "$mac")" \
        --label "$LABEL" --label melosik.bench=player --label "melosik.bench.mac=$mac" \
        --network "$NET" "$(bench_tag)" \
        bench-player "$mac" "bench-${mac//:/}" >/dev/null || return 1
    while [ $SECONDS -lt $end ]; do
        read -r -a st <<<"$(lms_status)"
        for id in "${st[@]:2}"; do [ "$id" = "$mac" ] && return 0; done
        sleep 0.5
    done
    echo "player $mac not seen by LMS after ${READY_TIMEOUT}s" >&2
    return 1
}

# reply <id> ok|err <text>: written in WORK then renamed, so a link planted in ctl is
# replaced, never followed.
reply() {
    local tmp=$WORK/$1.reply
    if ! { printf '%s\n' "$3" >"$tmp" && mv -f -T -- "$tmp" "$CTL/$1.$2"; }; then
        log "$1: cannot write the reply"
    fi
}

# A request is one line: "restart-lms", "start-player <mac>" or "stop-player <mac>". Anything
# else is refused; the text is never passed to a shell nor to docker, only matched.
handle() {
    local req=$1 id body size verb mac rc
    id=$(basename -- "$req" .req)
    if ! [[ $id =~ ^[A-Za-z0-9_-]{1,64}$ ]]; then
        rm -rf -- "$req"
        log "refused: bad request name"
        return
    fi
    rm -rf -- "${WORK:?}/$id.req"
    mv -T -- "$req" "$WORK/$id.req" || return
    req=$WORK/$id.req
    if [ -L "$req" ] || [ ! -f "$req" ]; then
        rm -rf -- "$req"
        reply "$id" err "refused: not a regular file"
        log "$id refused: not a regular file"
        return
    fi
    size=$(stat -c %s -- "$req")
    if [ "$size" -gt 64 ] || [ "$(tr -d -c '\000' <"$req" | wc -c)" -ne 0 ]; then
        rm -f -- "$req"
        reply "$id" err "refused: malformed request"
        log "$id refused: malformed"
        return
    fi
    body=$(cat -- "$req")
    rm -f -- "$req"
    verb=
    if [ "$body" = restart-lms ]; then
        verb=restart-lms
    elif [[ $body =~ ^(start|stop)-player\ (.*)$ ]]; then
        mac=${BASH_REMATCH[2]}
        [[ $mac =~ $MAC_RE ]] && verb=${body%% *}
    fi
    if [ -z "$verb" ]; then
        reply "$id" err "refused: unknown request"
        log "$id refused: unknown request"
        return
    fi
    log "$id $verb ${mac:-}"
    # Each action runs in its own process under a deadline; its argv is fixed or a valid MAC.
    timeout -k 5 "$REQ_TIMEOUT" bash "$SELF" "$WT" "_$verb" ${mac:+"$mac"} >>"$BENCH/actions.log" 2>&1 &
    ACTION=$!
    wait "$ACTION"
    rc=$?
    ACTION=
    case $rc in
        0) reply "$id" ok ok ;;
        124 | 137) reply "$id" err "timed out after ${REQ_TIMEOUT}s" ;;
        *) reply "$id" err "failed (rc=$rc), log: $BENCH/actions.log" ;;
    esac
    log "$id rc=$rc"
}

# Bounded by TTL; stops as soon as `down` removes the pid file or the ctl folder.
ctl_loop() {
    local end=$((SECONDS + TTL)) req n=0
    shopt -s nullglob
    # `down` must not leave an action running: it would start a container after the cleanup.
    trap '[ -z "$ACTION" ] || kill "$ACTION" 2>/dev/null; log "loop $$ stopped"; exit 0' TERM
    # `up` writes the pid file just after starting the loop.
    while [ ! -s "$BENCH/loop.pid" ] && [ $n -lt 50 ]; do sleep 0.1; n=$((n + 1)); done
    log "loop $$ up, ttl ${TTL}s"
    while [ $SECONDS -lt $end ] && [ -d "$CTL" ] &&
        [ "$(cat "$BENCH/loop.pid" 2>/dev/null)" = "$$" ]; do
        for req in "$CTL"/*.req; do handle "$req"; done
        sleep 0.2
    done
    log "loop $$ down"
}

# Kills the loop only if the pid file still names this script's loop for this bench.
stop_loop() {
    local pid
    pid=$(cat "$BENCH/loop.pid" 2>/dev/null) || return 0
    rm -f -- "$BENCH/loop.pid"
    [[ $pid =~ ^[0-9]+$ ]] || return 0
    if tr '\0' ' ' <"/proc/$pid/cmdline" 2>/dev/null | grep -q -F "$SELF $WT loop"; then
        kill "$pid" 2>/dev/null
        for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$pid" 2>/dev/null || break; sleep 0.2; done
    fi
}

up() {
    stop_loop
    cleanup || return 2
    rm -rf -- "$CTL" "$WORK" "$BENCH/config" "$BENCH/actions.log"
    mkdir -p "$CTL" "$WORK" "$BENCH/config/prefs" "$BENCH/music" || return 2
    printf -- '---\nmediadirs:\n- /music\nwizardDone: 1\n' >"$BENCH/config/prefs/server.prefs"
    "$DOCKER" network create --internal --label "$LABEL" "$NET" >/dev/null || return 2
    bench_image || { echo "FAILED: bench image" >&2; return 2; }
    local tag
    tag=$(bench_tag)
    if [ "$(cat "$BENCH/music/.made-by" 2>/dev/null)" != "$tag" ]; then
        rm -rf -- "$BENCH/music/album"
        "$DOCKER" run --rm -u "$(id -u):$(id -g)" --label "$LABEL" --label melosik.bench=library \
            --network none -v "$BENCH/music:/out" "$tag" make-library /out ||
            { echo "FAILED: library generation" >&2; return 2; }
        echo "$tag" >"$BENCH/music/.made-by"
    fi
    "$DOCKER" run -d -u "$(id -u):$(id -g)" --name "$LMS" \
        --label "$LABEL" --label melosik.bench=lms --network "$NET" --network-alias lms \
        -e HOME=/config -v "$BENCH/config:/config" -v "$BENCH/music:/music:ro" \
        --entrypoint /usr/bin/perl "$LMS_IMAGE" /lms/slimserver.pl --prefsdir /config/prefs \
        --logdir /config/logs --cachedir /config/cache --httpport 9000 >/dev/null ||
        { echo "FAILED: cannot start LMS ($LMS_IMAGE)" >&2; return 2; }
    wait_ready || { echo "FAILED: LMS did not become ready" >&2; return 2; }
    nohup bash "$SELF" "$WT" loop >>"$BENCH/loop.log" 2>&1 </dev/null &
    echo $! >"$BENCH/loop.pid"
    echo "summary: LMS bench up: network $NET, LMS $LMS, ctl $CTL"
}

down() {
    stop_loop
    cleanup || { echo "FAILED: cleanup by label $LABEL" >&2; return 1; }
    rm -rf -- "$CTL" "$WORK"
    local left
    left=$("$DOCKER" ps -aq --filter "label=$LABEL" --filter label=melosik.bench)
    left+=$("$DOCKER" network ls -q --filter "label=$LABEL")
    [ -z "$left" ] || { echo "FAILED: bench objects left with label $LABEL" >&2; return 1; }
    echo "summary: LMS bench down, nothing left with label $LABEL"
}

case ${2:-} in
    up) up || { rc=$?; down >/dev/null 2>&1; exit $rc; } ;;
    down) down ;;
    loop) ctl_loop ;;
    _restart-lms) act_restart_lms ;;
    _start-player | _stop-player)
        [[ ${3:-} =~ $MAC_RE ]] || die "bad MAC"
        if [ "$2" = _start-player ]; then act_start_player "$3"; else act_stop_player "$3"; fi
        ;;
    *) die "usage: $(basename "$0") <worktree> up|down" ;;
esac
