#!/usr/bin/env bash
# usage: lms_bench.sh <worktree> up|down|paths
# The LMS test bench, run on the host (contract: docs/software/tests.md, "LMS bench"). `up`
# starts a labelled internal network, LMS with a generated library, and the control loop that
# answers the requests the tests write in the ctl folder. `down` stops all of it, by label.
# `paths` prints the bench network and the ctl folder, the only part a test container mounts.
# No container ever gets the Docker socket: only this host script starts or stops containers.
# shellcheck source=common.sh
. "$(dirname "$(readlink -f "$0")")/common.sh"
set -u
umask 077
SELF=$(readlink -f "$0")
WT=$(sq_worktree "${1:-}") || exit 2
NAME=$(basename "$WT")
# Two checkouts may have worktrees of the same name on one Docker host.
RUN=${SQ_BENCH_RUN:-$NAME-$(printf '%s' "$SCRATCH" | sha256sum | cut -c1-8)}
# Outside scratch/cache, which every Rust container mounts read-write.
BENCH=${SQ_BENCH_DIR:-$SCRATCH/bench/$NAME}
CTL=$BENCH/ctl
# Private to the host, like the rest of BENCH: requests are moved here before they are read.
WORK=$BENCH/work
# `up` copies this script here; the loop and its actions run that copy, not the worktree.
COPY=$BENCH/bin/lms_bench.sh
LABEL=melosik.task=$NAME
RUN_LABEL=melosik.bench.run=$RUN
NET=melosik-$RUN-bench
LMS=melosik-$RUN-lms
DOCKER=${SQ_BENCH_DOCKER:-docker}
LMS_IMAGE=lmscommunity/lyrionmusicserver:9.1.2@sha256:260891cfdd507d67eff7da38bb4bf012fdb2c5a2f7700916760c6bdba7e53b38
# The loop exits on its own after TTL seconds, and takes LMS down with it, even if `down`
# never comes.
TTL=${SQ_BENCH_TTL:-3600}
REQ_TIMEOUT=${SQ_BENCH_REQ_TIMEOUT:-120}
READY_TIMEOUT=${SQ_BENCH_READY_TIMEOUT:-90}
# LMS log levels, as its --logging option takes them: "player.sync=debug,player.source=info".
LMS_LOG=${SQ_BENCH_LMS_LOG:-}
LOG_ITEM='[a-z][a-z0-9._]*(=(debug|info|warn|error|fatal|off))?'
LMS_LOG_RE="^$LOG_ITEM(,$LOG_ITEM)*\$"
# Where `down` keeps LMS's own log, beside the step logs.
LOGS=${SQ_BENCH_LOGS:-$SCRATCH/logs}
# The generated library and the decoder fixtures copied by `up`.
SONGS=255
ACTION=
MAC_RE='^[0-9a-f]{2}(:[0-9a-f]{2}){5}$'
# Options of the reference squeezelite after the MAC, in this order: output sample width and
# supported rate. Nothing else reaches its command line.
OPTS_RE='^( -a (16|32))?( -r [0-9]{4,6})?$'
MAX_REQ=128
# PCM of each reference player, written in the bench and read by the tests through ctl.
CAP=$CTL/cap
export LC_ALL=C

log() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*"; }

# The whole folder is the build context. A canonical archive hashes names, boundaries and
# subfolders too, so two different contexts never share a tag.
bench_tag() {
    local dir=${1:-$WT/src/container/bench} sum
    [ -d "$dir" ] || die "no bench image context: $dir"
    sum=$(tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -cf - -C "$dir" . |
        sha256sum)
    echo "melosik-bench:${sum:0:12}"
}

bench_image() {
    local tag
    tag=$(bench_tag) || return 2
    "$DOCKER" image inspect "$tag" >/dev/null 2>&1 && return 0
    (
        flock 9
        "$DOCKER" image inspect "$tag" >/dev/null 2>&1 ||
            "$DOCKER" build --label melosik.image=bench -t "$tag" "$WT/src/container/bench"
    ) 9>"$(dirname "$BENCH")/image.lock"
}

# This run's containers and network only, selected by label, never by image.
cleanup() {
    local ids
    ids=$("$DOCKER" ps -aq --filter "label=$LABEL" --filter label=melosik.bench \
        --filter "label=$RUN_LABEL")
    # shellcheck disable=SC2086 # ids are docker hex ids, one per word
    [ -z "$ids" ] || "$DOCKER" rm -f $ids >/dev/null
    ids=$("$DOCKER" network ls -q --filter "label=$LABEL" --filter label=melosik.bench \
        --filter "label=$RUN_LABEL")
    # shellcheck disable=SC2086
    [ -z "$ids" ] || "$DOCKER" network rm $ids >/dev/null
}

# curl in the LMS image predates 8.4 and does not bound a chunked answer with --max-filesize.
rpc() {
    "$DOCKER" exec "$LMS" curl -s -m 3 --max-filesize 1M -H 'Content-Type: application/json' \
        --data-binary "$1" http://127.0.0.1:9000/jsonrpc.js | head -c 1048576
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
    echo "LMS not ready after ${READY_TIMEOUT}s, songs/rescan: ${st[*]:0:2}, want $SONGS/0" \
        "(logs: $BENCH/config/logs)" >&2
    return 1
}

player_name() { echo "melosik-$RUN-sl-${1//:/}"; }

act_restart_lms() {
    "$DOCKER" restart -t 5 "$LMS" >/dev/null && wait_ready
}

act_stop_player() {
    local ids
    ids=$("$DOCKER" ps -aq --filter "label=$LABEL" --filter "label=$RUN_LABEL" \
        --filter "label=melosik.bench.mac=$1")
    # shellcheck disable=SC2086
    [ -z "$ids" ] || "$DOCKER" rm -f $ids >/dev/null
}

# Ready when LMS lists the player as connected. The other arguments are its options.
act_start_player() {
    local mac=$1 end=$((SECONDS + READY_TIMEOUT)) st pcm=${1//:/}.pcm tag
    shift
    tag=$(bench_tag) || return 1
    [ -d "$CAP" ] && [ ! -L "$CAP" ] || { echo "no capture folder $CAP" >&2; return 1; }
    act_stop_player "$mac" || return 1
    rm -f -- "${CAP:?}/$pcm" "${CAP:?}/${pcm%.pcm}.rec"
    "$DOCKER" run -d "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --name "$(player_name "$mac")" \
        --label "$LABEL" --label "$RUN_LABEL" --label melosik.bench=player \
        --label "melosik.bench.mac=$mac" --network "$NET" -v "$CAP:/cap" "$tag" \
        bench-player "$mac" "bench-${mac//:/}" "/cap/$pcm" "$@" >/dev/null || return 1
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
    rm -rf -- "$tmp"
    if ! { printf '%s\n' "$3" >"$tmp" && mv -f -T -- "$tmp" "$CTL/$1.$2"; }; then
        log "$1: cannot write the reply"
    fi
}

refuse() { reply "$1" err "refused: $2"; log "$1 refused: $2"; }

# A request is one line: "restart-lms", "start-player <mac> [-a 16|32] [-r <rate>]" or
# "stop-player <mac>". Anything
# else is refused; the text is never passed to a shell nor to docker, only matched.
handle() {
    local id=${1##*/} req in body verb mac rest opts rc
    id=${id%.req}
    if ! [[ $id =~ ^[A-Za-z0-9_-]{1,64}$ ]]; then
        rm -rf -- "$1"
        log "refused: bad request name"
        return
    fi
    req=$WORK/$id.req
    in=$WORK/$id.in
    rm -rf -- "$req" "$in"
    # rename(2) moves a link or a FIFO as is; once in WORK, no container can swap it.
    mv -T -- "$1" "$req" || return
    if [ -L "$req" ] || [ ! -f "$req" ]; then
        rm -rf -- "$req"
        refuse "$id" "not a regular file"
        return
    fi
    # One bounded read: the writer may still hold the file open and keep appending.
    head -c $((MAX_REQ + 1)) -- "$req" >"$in"
    rm -f -- "$req"
    if [ "$(stat -c %s -- "$in")" -gt "$MAX_REQ" ] || [ "$(tr -d -c '\000' <"$in" | wc -c)" -ne 0 ]; then
        rm -f -- "$in"
        refuse "$id" "malformed request"
        return
    fi
    body=$(<"$in")
    rm -f -- "$in"
    verb=
    if [ "$body" = restart-lms ]; then
        verb=restart-lms
    elif [[ $body =~ ^(start|stop)-player\ (.*)$ ]]; then
        rest=${BASH_REMATCH[2]}
        mac=${rest%% *}
        opts=${rest#"$mac"}
        [[ $mac =~ $MAC_RE ]] && [[ $opts =~ $OPTS_RE ]] && verb=${body%% *}
        [ "$verb" != stop-player ] || [ -z "$opts" ] || verb=
    fi
    if [ -z "$verb" ]; then
        refuse "$id" "unknown request"
        return
    fi
    log "$id $verb ${mac:-}${opts:-}"
    # shellcheck disable=SC2206
    opts=(${opts:-})
    # Each action runs in its own process under a deadline; its argv is fixed or a valid MAC.
    timeout -k 5 "$REQ_TIMEOUT" bash "$COPY" "$WT" "_$verb" ${mac:+"$mac"} "${opts[@]}" >>"$BENCH/actions.log" 2>&1 &
    ACTION=$!
    echo "$ACTION" >"$BENCH/action.pid"
    wait "$ACTION"
    rc=$?
    ACTION=
    rm -f -- "$BENCH/action.pid"
    case $rc in
        0) reply "$id" ok ok ;;
        124 | 137) reply "$id" err "timed out after ${REQ_TIMEOUT}s" ;;
        *) reply "$id" err "failed (rc=$rc)" ;;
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
        [ "$(head -c 20 -- "$BENCH/loop.pid" 2>/dev/null)" = "$$" ]; do
        for req in "$CTL"/*.req; do handle "$req"; done
        sleep 0.2
    done
    if [ $SECONDS -ge $end ] && [ "$(head -c 20 -- "$BENCH/loop.pid" 2>/dev/null)" = "$$" ]; then
        rm -f -- "$BENCH/loop.pid"
        cleanup
        n=$?
        rm -rf -- "$CTL" "$WORK"
        log "loop $$ ttl expired, bench cleaned up (rc=$n)"
        return
    fi
    log "loop $$ down"
}

# owned <pid> <text>: the process still runs that command line (pids get reused).
owned() {
    [[ $1 =~ ^[0-9]+$ ]] && tr '\0' ' ' 2>/dev/null <"/proc/$1/cmdline" | grep -q -F -- "$2"
}

alive() {
    local p
    for p in "$@"; do kill -0 "$p" 2>/dev/null && return 0; done
    return 1
}

# Stops the loop and its running action if the pid files still name them; TERM, then KILL.
# Fails if one survives.
stop_loop() {
    local pid apid sig i pids=()
    pid=$(head -c 20 -- "$BENCH/loop.pid" 2>/dev/null)
    apid=$(head -c 20 -- "$BENCH/action.pid" 2>/dev/null)
    rm -f -- "$BENCH/loop.pid" "$BENCH/action.pid"
    ! owned "$pid" "$COPY $WT loop" || pids+=("$pid")
    ! owned "$apid" "$COPY $WT _" || pids+=("$apid")
    [ ${#pids[@]} -gt 0 ] || return 0
    for sig in TERM KILL; do
        kill -"$sig" "${pids[@]}" 2>/dev/null
        # timeout leads its own process group: the group takes the docker client with it.
        [ -z "$apid" ] || kill -"$sig" -- "-$apid" 2>/dev/null
        for ((i = 0; i < 10; i++)); do alive "${pids[@]}" || return 0; sleep 0.2; done
    done
    echo "FAILED: bench loop still alive after KILL: ${pids[*]}" >&2
    return 1
}

up() {
    local tag logging=()
    if [ -n "$LMS_LOG" ]; then
        [[ $LMS_LOG =~ $LMS_LOG_RE ]] ||
            { echo "FAILED: bad SQ_BENCH_LMS_LOG: $LMS_LOG" >&2; return 2; }
        logging=(--logging "$LMS_LOG")
    fi
    stop_loop || return 2
    cleanup || return 2
    mkdir -p -- "$BENCH" && chmod 700 -- "$BENCH" || return 2
    # rm -rf removes a planted link itself, never its target.
    rm -rf -- "$CTL" "$WORK" "$BENCH/config" "$BENCH/music" "${BENCH:?}/bin" "$BENCH/actions.log"
    mkdir -- "$CTL" "$CAP" "$WORK" "$BENCH/config" "$BENCH/config/prefs" "$BENCH/music" "$BENCH/bin" &&
        cp -- "$SELF" "$(dirname "$SELF")/common.sh" "$BENCH/bin/" || return 2
    printf -- '---\nmediadirs:\n- /music\nwizardDone: 1\n' >"$BENCH/config/prefs/server.prefs"
    "$DOCKER" network create --internal --label "$LABEL" --label "$RUN_LABEL" \
        --label melosik.bench=network "$NET" >/dev/null || return 2
    bench_image || { echo "FAILED: bench image" >&2; return 2; }
    tag=$(bench_tag) || return 2
    "$DOCKER" run --rm "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --label "$LABEL" --label "$RUN_LABEL" \
        --label melosik.bench=library --network none -v "$BENCH/music:/out" "$tag" \
        make-library /out || { echo "FAILED: library generation" >&2; return 2; }
    # The bench image has no AAC, Vorbis or Opus encoder: these formats come from the
    # committed decoder fixtures.
    # A folder cover, so the controller has album art to fetch.
    mkdir -p -- "$BENCH/music/album" &&
        cp -- "$WT/src/app/crates/melosik/tests/fixtures/progressive-420-2048.jpg" \
            "$BENCH/music/album/cover.jpg" || return 2
    mkdir -- "$BENCH/music/codecs" || return 2
    for f in sine-aac.m4a sine.aac sine-alac.m4a sine.ogg sine.opus; do
        cp -- "$WT/src/app/crates/melosik-player/tests/fixtures/$f" "$BENCH/music/codecs/" ||
            return 2
    done
    "$DOCKER" run -d "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --name "$LMS" \
        --label "$LABEL" --label "$RUN_LABEL" --label melosik.bench=lms \
        --network "$NET" --network-alias lms \
        -e HOME=/config -v "$BENCH/config:/config" -v "$BENCH/music:/music:ro" \
        --entrypoint /usr/bin/perl "$LMS_IMAGE" /lms/slimserver.pl --prefsdir /config/prefs \
        --logdir /config/logs --cachedir /config/cache --httpport 9000 "${logging[@]}" >/dev/null ||
        { echo "FAILED: cannot start LMS ($LMS_IMAGE)" >&2; return 2; }
    wait_ready || { echo "FAILED: LMS did not become ready" >&2; return 2; }
    SQ_BENCH_DIR=$BENCH SQ_BENCH_RUN=$RUN \
        nohup bash "$COPY" "$WT" loop >>"$BENCH/loop.log" 2>&1 </dev/null &
    echo $! >"$BENCH/loop.pid"
    echo "summary: LMS bench up: network $NET, LMS $LMS, ctl $CTL"
}

# The next `up` recreates the config folder: LMS's log is copied out once LMS has stopped.
keep_lms_log() {
    local src=$BENCH/config/logs/server.log dst
    [ -f "$src" ] && [ ! -L "$src" ] || return 0
    mkdir -p -- "$LOGS" && dst=$LOGS/$NAME-lms-server-$(date +%Y%m%d-%H%M%S).log &&
        cp -- "$src" "$dst" && echo "summary: LMS log: $dst"
}

down() {
    local rc=0 left
    stop_loop || rc=1
    cleanup || { echo "FAILED: cleanup of run $RUN" >&2; rc=1; }
    keep_lms_log || { echo "FAILED: cannot keep the LMS log" >&2; rc=1; }
    rm -rf -- "$CTL" "$WORK"
    left=$("$DOCKER" ps -aq --filter "label=$LABEL" --filter "label=$RUN_LABEL")
    left+=$("$DOCKER" network ls -q --filter "label=$LABEL" --filter "label=$RUN_LABEL")
    [ -z "$left" ] || { echo "FAILED: bench objects left with label $RUN_LABEL" >&2; rc=1; }
    [ $rc -ne 0 ] || echo "summary: LMS bench down, nothing left with label $RUN_LABEL"
    return $rc
}

case ${2:-} in
    up)
        # Interrupted, `up` must not leave LMS running with no loop to bound it.
        trap 'trap - INT TERM; down >/dev/null 2>&1; exit 130' INT TERM
        up || { rc=$?; down >/dev/null 2>&1; exit $rc; }
        ;;
    down) down ;;
    paths) echo "$NET $CTL" ;;
    loop) ctl_loop ;;
    _tag) bench_tag "${3:?}" ;;
    _images) bench_tag ;;
    _build) mkdir -p "$(dirname "$BENCH")" && bench_image ;;
    _restart-lms) act_restart_lms ;;
    _start-player | _stop-player)
        [[ ${3:-} =~ $MAC_RE ]] || die "bad MAC"
        [ -z "${*:4}" ] || [[ " ${*:4}" =~ $OPTS_RE ]] || die "bad options"
        if [ "$2" = _start-player ]; then act_start_player "${@:3}"; else act_stop_player "$3"; fi
        ;;
    *) die "usage: $(basename "$0") <worktree> up|down|paths" ;;
esac
