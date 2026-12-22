#!/bin/sh
# Runs the app supervisor against a fake app on a fake clock: only the supervisor's own
# sleeps and the fake app move it. It is held from each launch to the restart unless the fake
# app lets it go, so that a slow runner changes no result.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
supervise=$here/../board/pico-ultra-w/rootfs-overlay/usr/libexec/melosik/supervise
t=$(mktemp -d)
sup=0
trap '[ $sup -eq 0 ] || kill $sup 2>/dev/null || :; rm -rf "$t"' EXIT

fail() {
	echo "FAILED: $1" >&2
	cat "$t/events" >&2
	exit 1
}

mkdir -p "$t/bin" "$t/usr/bin" "$t/proc"
# Past the stubs a caller may have put first in PATH.
REAL_SLEEP=$(command -p -v sleep)
REAL_MKFIFO=$(command -p -v mkfifo)
T=$t
export REAL_SLEEP REAL_MKFIFO T
echo "1000.00 0.00" >"$t/proc/uptime"
: >"$t/events"

stub() {
	cat >"$1"
	chmod +x "$1"
}

stub "$t/bin/now" <<'END'
#!/bin/sh
cut -d. -f1 "$T/proc/uptime"
END

stub "$t/bin/tick" <<'END'
#!/bin/sh
until mkdir "$T/lock" 2>/dev/null; do
	[ -d "$T" ] || exit 0
	"$REAL_SLEEP" 0.01
done
echo "$(($(now) + $1)).00 0.00" >"$T/proc/next"
mv "$T/proc/next" "$T/proc/uptime"
rmdir "$T/lock"
END

# The real pause lets the other processes run between two ticks. A parked supervisor is known
# to be inside its sleep, not between two reads of the files it polls.
stub "$t/bin/sleep" <<'END'
#!/bin/sh
echo "$(now) sleep $1" >>"$T/events"
"$REAL_SLEEP" 0.02
if [ -e "$T/park" ]; then
	: >"$T/parked"
	while [ -e "$T/park" ]; do "$REAL_SLEEP" 0.01; done
fi
[ -e "$T/hold" ] || tick "$1"
END

# Called by the supervisor just before each launch.
stub "$t/bin/mkfifo" <<'END'
#!/bin/sh
: >"$T/hold"
[ ! -e "$T/term_at_launch" ] || kill -TERM $PPID
exec "$REAL_MKFIFO" "$@"
END

stub "$t/bin/logger" <<'END'
#!/bin/sh
tag=$2
shift 2
if [ $# -gt 0 ]; then
	case $* in 'exited with '*) rm -f "$T/hold" ;; esac
	echo "$(now) $tag: $*" >>"$T/events"
else
	while IFS= read -r line; do echo "$(now) $tag: $line" >>"$T/events"; done
fi
END

# The milestone lines are the app's own output with NO_COLOR, in both log formats.
# A process that stays alive is exec'd: a child left behind would keep the log fifo open.
stub "$t/usr/bin/melosik" <<'END'
#!/bin/sh
n=$(($(cat "$T/runs" 2>/dev/null || echo 0) + 1))
echo $n >"$T/runs"
echo "run $n: $* NO_COLOR=${NO_COLOR:-}"
wait_until() {
	until eval "$1"; do
		[ -d "$T" ] || exit 0
		"$REAL_SLEEP" 0.01
	done
}
# The log reader forwards a line only once it has acted on it.
log_and_wait() {
	printf '%s\n' "$1"
	line=$1
	wait_until 'grep -qF -- "$line" "$T/events"'
}
ready_then_long_run() {
	: >"$T/park"
	wait_until '[ -e "$T/parked" ]'
	rm "$T/parked"
	log_and_wait "$1"
	if [ -e "$T/run/melosik/ready" ]; then tick 100; else rm "$T/hold"; fi
	rm "$T/park"
	# Not ready: stays until the supervisor kills it.
	wait_until '[ -e "$T/run/melosik/ready" ]'
	# Leaves a supervisor that still counts the time the chance to kill the app.
	"$REAL_SLEEP" 0.2
	exit 0
}
case $n in
	8) ready_then_long_run '2026-12-22T14:33:37.428769Z  INFO melosik::milestones: start-up milestone="running" since_start_ms=1019 uptime_s=75456.77' ;;
	9) ready_then_long_run '{"timestamp":"2026-12-22T14:33:45.980185Z","level":"INFO","fields":{"message":"start-up","milestone":"running","since_start_ms":"1018","uptime_s":75465.32},"target":"melosik::milestones"}' ;;
	10)
		rm "$T/hold"
		echo '2026-12-22T14:33:36.425043Z  INFO melosik::milestones: start-up milestone="audio_open" since_start_ms=16 uptime_s=75455.76'
		exec "$REAL_SLEEP" 600
		;;
	11)
		log_and_wait 'start-up milestone="running"'
		echo $$ >"$T/app.pid"
		exec "$REAL_SLEEP" 600
		;;
	*) exit 70 ;;
esac
END

# Up to 30 s of real time.
wait_for() {
	i=0
	until eval "$1"; do
		i=$((i + 1))
		[ $i -lt 3000 ] || fail "$2"
		# A signal sent to the whole group reaches this pause too.
		"$REAL_SLEEP" 0.01 || :
	done
}

start_supervisor() {
	MELOSIK_ROOT=$t PATH=$t/bin:$PATH sh "$supervise" &
	sup=$!
}

: >"$t/term_at_launch"
group_signalled=0
trap 'group_signalled=1' TERM
start_supervisor
wait_for '! kill -0 $sup 2>/dev/null' "the supervisor ignores a TERM before the first launch"
rc=0
wait $sup || rc=$?
sup=0
trap - TERM
[ $group_signalled -eq 0 ] || fail "a TERM before the first launch signals the whole process group"
[ $rc -eq 0 ] || fail "the supervisor exits with $rc on a TERM before the first launch"
[ ! -e "$t/runs" ] || fail "the app is launched after a TERM"
rm "$t/term_at_launch"
: >"$t/events"
echo "ok: a TERM before the first launch ends the supervisor alone"

start_supervisor
wait_for '[ -s "$t/app.pid" ]' "the eleventh start never comes"
app=$(cat "$t/app.pid")
kill -TERM $sup
wait_for '! kill -0 $sup 2>/dev/null' "the supervisor ignores TERM"
rc=0
wait $sup || rc=$?
sup=0
[ $rc -eq 0 ] || fail "the supervisor exits with $rc on TERM"
! kill -0 "$app" 2>/dev/null || fail "TERM leaves the app running"
echo "ok: TERM ends the app and the supervisor"

grep -q "melosik: run 1: --config $t/etc/melosik/melosik.toml NO_COLOR=1$" "$t/events" ||
	fail "the app's command line or its log is wrong"
echo "ok: the app gets its config, its log goes to syslog without colors"

# One line per restart: run, exit code, announced delay, slept delay, run time.
awk '
	BEGIN { start = 1000 }
	/ melosik-supervise: exited with / {
		end = $1; code = $5 + 0; said = $8 + 0
		getline
		print ++n, code, said, $3, end - start
		start = $1 + $3
	}
' "$t/events" >"$t/restarts"

expect() {
	got=$(awk -v n="$1" '$1 == n { print $2, $3, $4 }' "$t/restarts")
	[ "$got" = "$2" ] ||
		fail "run $1${3:+, $3}: exit code, announced and slept delays are '$got', not '$2'"
}

i=0
for d in 1 2 4 8 16 32 32; do
	i=$((i + 1))
	expect $i "70 $d $d"
done
echo "ok: an app exiting by itself is restarted, its code logged, after 1 to 32 s"

expect 8 "0 1 1" "running line in the text format"
expect 9 "0 1 1" "running line in the JSON format"
for n in 8 9; do
	[ "$(awk -v n=$n '$1 == n { print ($5 >= 100) }' "$t/restarts")" = 1 ] ||
		fail "run $n: the ready app was cut short"
done
echo "ok: the running milestone lifts the limit in both log formats"
echo "ok: a run longer than a minute brings the delay back to 1 s"

expect 10 "137 2 2"
[ "$(awk '$1 == 10 { print $5 }' "$t/restarts")" = 40 ] || fail "a stuck start is not killed at 40 s"
[ "$(grep -c 'not ready after 40s, killing' "$t/events")" -eq 1 ] || fail "more than the stuck start was killed"
echo "ok: a start without the milestone is killed at 40 s and restarted"
