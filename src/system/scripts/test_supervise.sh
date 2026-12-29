#!/bin/sh
# Runs the app supervisor against fake apps on a fake clock: only the supervisor's own sleeps
# and the fake apps move it. It is held from each launch until the fake app lets it go, so that
# a slow runner changes no result.
# usage: test_supervise.sh [shell]; without a shell, under dash then under BusyBox's ash, which
# the board runs.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "supervise under $s"
		sh "$0" "$s" || exit 1
	done
	exit 0
fi
shell=$1

here=$(cd "$(dirname "$0")" && pwd)
overlay=$here/../board/pico-ultra-w/rootfs-overlay
# SUPERVISE: another copy of the script to test.
SUPERVISE=${SUPERVISE:-$overlay/usr/libexec/melosik/supervise}
export SUPERVISE
base=$(mktemp -d)
t=$base
cases=0
sup=0
# A stub can outlive the supervisor and write in $base while it is removed. Nothing here may
# fail: under `set -e` it would become the status of the script.
cleanup() {
	[ $sup -eq 0 ] || kill $sup 2>/dev/null || :
	reap || :
	tries=0
	until rm -rf "$base" 2>/dev/null; do
		tries=$((tries + 1))
		if [ $tries -ge 50 ]; then
			echo "left behind: $base" >&2
			break
		fi
		command -p sleep 0.1 || :
	done
}
trap cleanup EXIT

fail() {
	echo "FAILED: $1" >&2
	cat "$t/events" >&2
	exit 1
}

mkdir -p "$base/bin" "$base/usr/bin" "$base/odd"
# Past the stubs a caller may have put first in PATH.
REAL_SLEEP=$(command -p -v sleep)
REAL_MKFIFO=$(command -p -v mkfifo)
export REAL_SLEEP REAL_MKFIFO

# A new file: rewriting a program another process is starting fails with "Text file busy".
stub() {
	cat >"$1.new"
	chmod +x "$1.new"
	mv "$1.new" "$1"
}

stub "$base/bin/now" <<'END'
#!/bin/sh
cut -d. -f1 "$T/clock"
END

stub "$base/bin/tick" <<'END'
#!/bin/sh
until mkdir "$T/lock" 2>/dev/null; do
	[ -d "$T" ] || exit 0
	"$REAL_SLEEP" 0.01
done
echo "$(($(now) + $1)).00 0.00" >"$T/next"
mv "$T/next" "$T/clock"
rmdir "$T/lock"
END

# The real pause lets the other processes run between two ticks. A parked sleep lasts for ever.
stub "$base/bin/sleep" <<'END'
#!/bin/sh
settle $PPID $$
echo "$(now) sleep $1" >>"$T/events"
# A 60 s wait follows a reboot, which runs next to it: not a tick before it is written.
while [ $1 = 60 ] && ! grep -q '^[0-9]* reboot' "$T/events"; do "$REAL_SLEEP" 0.01; done
# The shutdown that `reboot` starts sends TERM to the supervisor during that wait.
if [ $1 = 60 ] && [ -e "$T/shutdown" ]; then
	rm "$T/shutdown"
	pid=$(cat "$T/run/melosik-supervise.pid")
	kill -TERM $pid
	while grep -qs '^State:.[^Z]' /proc/$pid/status; do "$REAL_SLEEP" 0.01; done
fi
"$REAL_SLEEP" ${PAUSE:-0.02}
if [ -e "$T/park_restart" ] && grep -q "exited with" "$T/events"; then : >"$T/park"; fi
if [ -e "$T/park" ]; then
	echo $$ >"$T/parking"
	mv "$T/parking" "$T/parked"
	while [ -e "$T/park" ]; do "$REAL_SLEEP" 0.01; done
fi
[ -e "$T/hold" ] || tick "$1"
END

# The loggers are not waited for: the next event is held until they have written theirs. One left
# by its subshell is no child any more, and has the supervisor's command line before its exec. The
# app's log reader is given the time to end once its app is gone, as the restart delay does.
stub "$base/bin/settle" <<'END'
#!/bin/sh
main=$(cat "$T/run/melosik-supervise.pid" 2>/dev/null)
# Listed again after a wait: a subshell may have forked its logger after the list was taken.
passes=0
waited=1
while [ -n "$waited" ] && [ $passes -lt 100 ]; do
	waited=
	passes=$((passes + 1))
	for c in $(grep -lzx -e melosik-supervise -e '.*/supervise' /proc/[0-9]*/cmdline 2>/dev/null); do
		c=${c#/proc/}
		c=${c%/cmdline}
		while [ $c != $1 ] && [ $c != $2 ] && [ $c != "$main" ] && [ ! -e "$T/logger_hangs" ] &&
			grep -qzx "T=$T" /proc/$c/environ 2>/dev/null &&
			grep -qzx -e melosik-supervise -e '.*/supervise' /proc/$c/cmdline 2>/dev/null; do
			waited=1
			"$REAL_SLEEP" 0.01
		done
	done
	for c in $(cat "/proc/$1/task/$1/children" 2>/dev/null); do
		while [ $c != $2 ] && [ ! -e "$T/reader_hangs" ] && [ -s "$T/app.pid" ] &&
			[ ! -e "/proc/$(cat "$T/app.pid")" ] && grep -qzx melosik /proc/$c/cmdline 2>/dev/null; do
			waited=1
			"$REAL_SLEEP" 0.01
		done
	done
done
END

# Called by the supervisor just before each launch.
stub "$base/bin/mkfifo" <<'END'
#!/bin/sh
: >"$T/hold"
cat "$T/proc/self/oom_score_adj" >>"$T/oom"
[ ! -e "$T/term_at_launch" ] || kill -TERM $PPID
exec "$REAL_MKFIFO" "$@"
END

stub "$base/bin/logger" <<'END'
#!/bin/sh
tag=$2
shift 2
if [ $# -gt 0 ]; then
	case $* in
		'exited with '*) rm -f "$T/hold" ;;
		'cannot be killed'*) [ ! -e "$T/noclock_at_giveup" ] || rm "$T/proc/uptime" ;;
	esac
	echo "$(now) $tag: $*" >>"$T/events"
	while [ -e "$T/logger_hangs" ]; do "$REAL_SLEEP" 0.01; done
else
	[ ! -e "$T/reader_slow" ] || "$REAL_SLEEP" 0.3
	while [ -e "$T/reader_hangs" ]; do "$REAL_SLEEP" 0.01; done
	while IFS= read -r line; do echo "$(now) $tag: $line" >>"$T/events"; done
fi
END

for command in sync reboot; do
	stub "$base/bin/$command" <<'END'
#!/bin/sh
settle $PPID $$
echo "$(now) ${0##*/}${*:+ $*}" >>"$T/events"
while [ -e "$T/${0##*/}_hangs" ]; do "$REAL_SLEEP" 0.01; done
END
done

for command in start-stop-daemon pidof; do
	stub "$base/bin/$command" <<'END'
#!/bin/sh
exec busybox ${0##*/} "$@"
END
done

# Its main thread ends while another one stays, as when a killed app has a thread stuck in the
# kernel.
cat >"$base/leader.c" <<'END'
#include <pthread.h>
#include <sys/syscall.h>
#include <unistd.h>
static void *stay(void *arg) { for (;;) pause(); return arg; }
int main(void) {
	pthread_t thread;
	if (pthread_create(&thread, 0, stay, 0)) return 1;
	syscall(SYS_exit, 0);
}
END
gcc -pthread -o "$base/bin/leader" "$base/leader.c"
ln -s "$REAL_SLEEP" "$base/odd/a) Z 1 (b c"
ln -s "$REAL_SLEEP" "$base/odd/melosik"
ln -s "$REAL_SLEEP" "$base/odd/watchdog"

# What each run does is a word of $T/plan. The milestone lines are the app's own output with
# NO_COLOR, in both log formats.
# A process that stays alive is exec'd: a child left behind would keep the log fifo open.
stub "$base/usr/bin/melosik" <<'END'
#!/bin/sh
n=$(($(cat "$T/runs") + 1))
echo $n >"$T/runs"
echo $$ >"$T/app.pid"
cat "$T/proc/self/oom_score_adj" >>"$T/oom"
kind=$(cut -d' ' -f$n "$T/plan")
echo "run $n: $* NO_COLOR=${NO_COLOR:-}"
ready=$4
wait_until() {
	until eval "$1"; do
		[ -d "$T" ] || exit 0
		"$REAL_SLEEP" 0.01
	done
}
event() { echo "$(now) app: $1" >>"$T/events"; }
go() { event "$kind"; rm "$T/hold"; }
hold() { : >"$T/hold"; }
run_for() {
	end=$(($(now) + $1))
	wait_until '[ $(now) -ge $end ]'
}
sleeps() { grep -c " sleep $1\$" "$T/events"; }
# The supervisor looks at least once more: a sleep that starts now comes after a look.
seen() {
	want=$(($(sleeps $1) + 2))
	wait_until '[ $(sleeps '$1') -ge $want ]'
}
# Drives the clock itself, so that the supervisor sees each second but no more than eight.
eight_seconds() {
	for i in 1 2 3 4 5 6 7 8; do seen 1; tick 1; done
	seen 1
}
stay() { exec "$T/../odd/melosik" 600; }
case $kind in
	crash) exit 70 ;;
	panic)
		echo "thread 'main' panicked at the end"
		exit 101
		;;
	long)
		: >"$ready"
		go
		run_for 100
		hold
		rm "$ready"
		exit 0
		;;
	late_clock)
		: >"$ready"
		seen 5
		ln -s ../clock "$T/proc/uptime"
		go
		run_for 100
		hold
		rm "$ready"
		exit 0
		;;
	leaves_file)
		: >"$ready"
		go
		run_for 10
		hold
		exit 1
		;;
	silent)
		echo '2026-12-22T14:33:37.428769Z  INFO melosik::milestones: start-up milestone="running" since_start_ms=1019 uptime_s=75456.77'
		echo '{"timestamp":"2026-12-22T14:33:45.980185Z","level":"INFO","fields":{"message":"start-up","milestone":"running","since_start_ms":"1018","uptime_s":75465.32},"target":"melosik::milestones"}'
		go
		stay
		;;
	slow_end)
		: >"$ready"
		go
		run_for 10
		hold
		rm "$ready"
		eight_seconds
		exit 3
		;;
	slow_term)
		asked=
		trap 'asked=1' TERM
		: >"$ready"
		go
		wait_until '[ -n "$asked" ]'
		hold
		if [ ! -e "$T/proc/uptime" ]; then
			seen 1
			ln -s ../clock "$T/proc/uptime"
		fi
		eight_seconds
		: >"$T/stopped"
		exit 0
		;;
	deaf)
		trap '' TERM
		: >"$ready"
		go
		stay
		;;
	stuck_start)
		trap '' TERM
		go
		stay
		;;
	stuck_end)
		trap '' TERM
		: >"$ready"
		go
		run_for 10
		hold
		event 'ready file gone'
		rm "$ready"
		rm "$T/hold"
		stay
		;;
	stuck_thread)
		: >"$ready"
		go
		exec leader
		;;
	late_end)
		trap '' TERM
		go
		wait_until 'grep -q "cannot be killed" "$T/events"'
		seen 5
		hold
		exit 5
		;;
	odd_name)
		: >"$ready"
		go
		exec "$T/../odd/a) Z 1 (b c" 600
		;;
	late_ready)
		seen 1
		ln -s ../clock "$T/proc/uptime"
		seen 1
		: >"$ready"
		go
		stay
		;;
	polite)
		trap 'event "ended by TERM"; exit 0' TERM
		: >"$ready"
		go
		wait_until false
		;;
	up)
		: >"$ready"
		go
		stay
		;;
esac
END

# No process outlives a real KILL here, so the supervisor's one is dropped when asked to. The
# app then gets ready just too late, which must not save it.
# In a file with the name of the real script, as the process then has it too.
ln -s "$overlay/usr/libexec/melosik/reboot.sh" "$base/reboot.sh"
{ echo "#!$(command -v ${shell%% *})${shell#"${shell%% *}"}" && cat <<'END'; } | stub "$base/supervise"
# Only the app record has a space: S99melosik's flag then comes between the launch and the app.
echo() {
	command echo "$@"
	case $* in *' '*) [ ! -e "$T/stop_at_launch" ] || : >"$T/run/melosik-stopped" ;; esac
}
kill() {
	if [ "$2" = "$(command cat "$T/run/watchdog.pid")" ]; then
		command echo "$(command now) feeding stopped" >>"$T/events"
		[ -e "$T/always_fed" ] || command kill "$@"
		return
	fi
	[ "$1" != -9 ] || command settle $$ 0
	command echo "$(command now) kill $*" >>"$T/events"
	if [ "$1" = -9 ] && [ -e "$T/unkillable" ]; then
		: >"$T/run/melosik/ready"
	else
		command kill "$@"
	fi
}
. "$SUPERVISE"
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

# A zombie is not running, whoever has to reap it.
running() {
	case $(sed 's/.*) //' "/proc/$1/stat" 2>/dev/null) in '' | Z*) return 1 ;; esac
}

reap_app() {
	[ ! -s "$t/app.pid" ] || kill -9 "$(cat "$t/app.pid")" 2>/dev/null || :
}

reap() {
	reap_app
	[ ! -s "$t/run/watchdog.pid" ] || kill -9 "$(cat "$t/run/watchdog.pid")" 2>/dev/null || :
}

# In its own folder: a clock tick may outlive the supervisor that asked for it.
start_supervisor() {  # start_supervisor <uptime> <plan> [flags]
	reap
	cases=$((cases + 1))
	t=$base/$cases
	T=$t
	export T
	mkdir -p "$t/proc/self" "$t/run"
	ln -s "$base/usr" "$t/usr"
	for flag in ${3:-}; do : >"$t/$flag"; done
	echo "$1.00 0.00" >"$t/clock"
	[ -e "$t/noclock" ] || ln -s ../clock "$t/proc/uptime"
	echo "$2" >"$t/plan"
	echo 0 >"$t/runs"
	: >"$t/events"
	"$base/odd/watchdog" 600 &
	echo $! >"$t/run/watchdog.pid"
	# The shell forks before it execs, and a forced reboot only kills a process named watchdog.
	wait_for 'grep -q "(watchdog) " "/proc/$(cat "$t/run/watchdog.pid")/stat" 2>/dev/null' \
		"the fake watchdog never starts"
	launch
}

launch() {
	MELOSIK_ROOT=$t PATH=$base/bin:$PATH "$base/supervise" &
	sup=$!
}

# The supervisor has looked at the app since.
app_is() {
	kind=$1
	wait_for 'sed "0,/ app: $kind\$/d" "$t/events" | grep -q " sleep "' \
		"the supervisor never gets to the '$kind' app"
}

supervisor_ends() {  # supervisor_ends <when>
	wait_for '! running $sup' "the supervisor does not end on a TERM $1"
	rc=0
	wait $sup || rc=$?
	sup=0
	[ $rc -eq 0 ] || fail "the supervisor exits with $rc on a TERM $1"
}

term() {
	kill -TERM $sup
	supervisor_ends "$1"
}

# A tick already started outlives the nap that TERM kills: none is left once a nap begun
# under the hold is seen.
hold_clock() {
	wait_for '[ ! -e "$t/hold" ]' "the app never lets the clock run"
	: >"$t/hold"
	held=$(($(count ' sleep 5$') + 1))
	wait_for '[ $(count " sleep 5$") -ge $held ]' "the clock is never held"
}

dies() {
	kill -9 $sup
	wait $sup 2>/dev/null || :
	sup=0
}

# With real pauses long enough for what it waits for.
service() {
	MELOSIK_ROOT=$t PATH=$base/bin:$PATH PAUSE=0.2 $shell "$overlay/etc/init.d/S99melosik" "$1" ||
		fail "S99melosik $1 fails"
}

runs() { cat "$t/runs"; }

# The supervisor goes on waiting, five times more.
stays_stopped() {  # stays_stopped <runs>
	naps=$(($(count ' sleep 1$') + 5))
	wait_for '[ $(count " sleep 1$") -ge $naps ]' "a stopped supervisor does not wait"
	[ "$(runs)" = "$1" ] || fail "the app is launched while stopped"
}

at() { awk -v text="$1" 'index($0, text) { print $1; exit }' "$t/events"; }
count() { grep -c -- "$1" "$t/events" || :; }

group_signalled=0
trap 'group_signalled=1' TERM
start_supervisor 1000 'up' term_at_launch
supervisor_ends "before the first launch"
trap - TERM
[ $group_signalled -eq 0 ] || fail "a TERM before the first launch signals the whole process group"
[ "$(cat "$t/runs")" = 0 ] || fail "the app is launched after a TERM"
echo "ok: a TERM before the first launch ends the supervisor alone"

start_supervisor 1000 'crash crash crash crash crash crash crash long silent leaves_file silent up'
app_is up
app=$(cat "$t/app.pid")
zombies() {
	for c in $(cat "/proc/$sup/task/$sup/children"); do grep -s '^State:.Z' "/proc/$c/status" || :; done
}
wait_for '[ -z "$(zombies)" ]' "an ended child is never reaped"
term "while the app runs"
! running "$app" || fail "TERM leaves the app running"
echo "ok: TERM ends the app and the supervisor"

grep -q "melosik: run 1: --config $t/etc/melosik/melosik.toml --ready-file $t/run/melosik/ready NO_COLOR=1$" "$t/events" ||
	fail "the app's command line or its log is wrong"
[ "$(count 'melosik: .*milestone.*running')" -eq 4 ] || fail "log lines are lost"
echo "ok: the app gets its config and its ready file, its log goes to syslog without colors"

# One line per restart: run, exit code, announced delay, slept delay, run time.
# The logger is not waited for: its line comes on either side of the wait's, at the same time.
awk '
	{ at[NR] = $1 }
	$2 == "sleep" { nap[NR] = $3 }
	/ melosik-supervise: exited with / { line[++n] = NR; code[n] = $5 + 0; said[n] = $8 + 0 }
	END {
		start = 1000
		for (i = 1; i <= n; i++) {
			l = line[i]
			end = at[l]
			slept = "none"
			if (at[l - 1] == end && (l - 1) in nap) slept = nap[l - 1]
			if (at[l + 1] == end && (l + 1) in nap) slept = nap[l + 1]
			print i, code[i], said[i], slept, end - start
			start = end + slept
		}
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

expect 8 "0 1 1" "ready for more than a minute"
[ "$(awk '$1 == 8 { print ($5 >= 100) }' "$t/restarts")" = 1 ] || fail "the ready app was cut short"
echo "ok: the ready file lifts the limit, a run longer than a minute brings the delay back to 1 s"

expect 9 "137 2 2" "running line in the log, no ready file"
expect 10 "1 4 4" "ended without removing its ready file"
expect 11 "137 8 8" "ready file of the previous run"
[ "$(awk '
	$2 == "app:" { start = $1 }
	/not ready after 40s, killing/ { print $1 - start }
' "$t/events" | tr '\n' ' ')" = "40 40 " ] || fail "a start without a ready file is not killed at 40 s"
[ "$(count ' kill -9 ')" -eq 2 ] || fail "more than the two stuck starts were killed"
echo "ok: a start without its own ready file is killed at 40 s, whatever its log says"

start_supervisor 1000 'slow_end up'
app_is up
[ "$(count 'exited with 3,')" -eq 1 ] || fail "an app that takes 8 s to end is cut short"
[ "$(count ' kill ')" -eq 0 ] || fail "an app that takes 8 s to end is signalled"
term "after a slow end"
echo "ok: an app that ends 8 s after its ready file went is left alone"

start_supervisor 1000 'slow_term'
app_is slow_term
# The app drives the clock once it has the TERM: a loaded host must not tick before that.
hold_clock
term "with a slow app"
[ -e "$t/stopped" ] || fail "the supervisor ends before the app it stops"
[ "$(count ' kill -9 ')" -eq 0 ] || fail "an app that takes 8 s to stop is killed"
echo "ok: a stop that takes 8 s is waited for, without a kill"

start_supervisor 1000 'deaf'
app_is deaf
app=$(cat "$t/app.pid")
hold_clock
waits=$(count ' sleep 1$')
kill -TERM $sup
# Its wait says the supervisor has read the clock: nothing may move it before.
wait_for '[ $(count " sleep 1$") -gt $waits ]' "a deaf app is not waited for"
rm "$t/hold"
supervisor_ends "with a deaf app"
wait_for '! running $app' "an app deaf to TERM survives the supervisor"
[ $(($(at ' kill -9 ') - $(at " kill $app"))) -eq 10 ] || fail "a deaf app is not killed 10 s after TERM"
echo "ok: a stop kills after 10 s an app deaf to TERM"

start_supervisor 1000 'odd_name up'
app_is odd_name
wait_for '[ $(count " sleep 5$") -ge 3 ]' "the name of the process is taken for its state"
reap_app
app_is up
[ "$(count 'exited with 137,')" -eq 1 ] || fail "a killed app is not reported as such"
term "after a killed app"
echo "ok: a process name with spaces and parentheses is not taken for its state"

start_supervisor 20 'stuck_start' unkillable
wait_for 'grep -q " reboot$" "$t/events"' "an app that cannot be killed does not reboot the board"
got=$(sed -n -e '/ melosik-supervise: /p' -e '/ kill -9 /s/ [0-9]*$//p' \
	-e '/ feeding stopped$/p' -e '/ sync$/p' -e '/ reboot$/p' "$t/events" | sed '/ feeding /,$s/^30[0-9] /300 /')
want='60 melosik-supervise: not ready after 40s, killing
60 kill -9
70 melosik-supervise: still there after 10s, killing
70 kill -9
80 melosik-supervise: cannot be killed, rebooting once up for 300s
300 feeding stopped
300 melosik-supervise: rebooting
300 sync
300 reboot'
# A logger is not waited for: its line and another of the same instant come in either order.
echo "$got" | sort -n -c -s -k1,1 &&
	[ "$(echo "$got" | sort)" = "$(echo "$want" | sort)" ] &&
	[ "$(echo "$got" | sed -n -e '/ feeding stopped$/p' -e '/ sync$/p' -e '/ reboot$/p')" = '300 feeding stopped
300 sync
300 reboot' ] || fail "the way to the reboot is wrong"
! running "$(cat "$t/run/watchdog.pid")" || fail "the hardware watchdog is still fed"
echo "ok: a start that cannot be killed reboots the board, no longer fed, synced, not before 300 s of uptime"
reap_app
wait_for '[ $(count " sleep 60$") -ge 3 ]' "the supervisor goes on after the reboot"
[ "$(cat "$t/runs")" = 1 ] || fail "the app is started again while the board goes down"
term "after the reboot"
echo "ok: nothing is started once the reboot is asked"

for command in sync reboot; do
	start_supervisor 1000 stuck_end "unkillable ${command}_hangs"
	wait_for 'grep -q " $command$" "$t/events"' "$command is not run"
	! running "$(cat "$t/run/watchdog.pid")" || fail "$command hangs with the hardware watchdog still fed"
	[ "$(cat "$t/runs")" = 1 ] || fail "the app is started again while $command hangs"
	term "while $command hangs"
	[ $command = reboot ] || [ "$(count ' reboot$')" -eq 0 ] || fail "a hanging sync is not waited for"
	rm "$t/${command}_hangs"
done
echo "ok: a sync or a reboot that hangs leaves the board to its hardware watchdog"

# No sync, reboot's own included, and a forced reboot when the first one did not end the board.
unsure() {  # unsure <case>
	wait_for 'grep -q " reboot -n -f$" "$t/events"' "$1: no forced reboot after the first one"
	[ "$(count 'may still be fed')" -eq 1 ] || fail "$1: a watchdog maybe still fed is not logged"
	[ "$(count ' sync$')" -eq 0 ] || fail "$1: a sync that nothing would cut is run"
	[ "$(sed -n 's/^[0-9]* reboot//p' "$t/events" | tr '\n' ,)" = " -n, -n -f," ] || fail "$1: wrong reboots"
	[ $(($(at ' reboot -n -f') - $(at ' reboot -n'))) -ge 60 ] || fail "$1: a normal shutdown is cut short"
	term "after the reboot"
}
start_supervisor 1000 stuck_end 'unkillable always_fed'
unsure "feeding not stopped"
start_supervisor 1000 stuck_end unkillable
daemon=$(cat "$t/run/watchdog.pid")
: >"$t/run/watchdog.pid"
unsure "no number"
kill $daemon
start_supervisor 1000 stuck_end unkillable
daemon=$(cat "$t/run/watchdog.pid")
"$REAL_SLEEP" 600 &
echo $! >"$t/run/watchdog.pid"
kill $daemon
unsure "another process"
[ "$(count 'feeding stopped')" -eq 0 ] || fail "a process that got the daemon's number is killed"
start_supervisor 1000 stuck_end unkillable
kill "$(cat "$t/run/watchdog.pid")"
: &
gone=$!
wait $gone
echo $gone >"$t/run/watchdog.pid"
unsure "daemon gone"
[ "$(count 'feeding stopped')" -eq 0 ] || fail "a number that no process has is killed"
start_supervisor 1000 stuck_end 'unkillable always_fed reboot_hangs'
unsure "a reboot that hangs"
rm "$t/reboot_hangs"
start_supervisor 1000 stuck_end 'unkillable always_fed shutdown'
wait_for 'grep -q " reboot -n -f$" "$t/events"' "the TERM of the shutdown loses the forced reboot"
supervisor_ends "from the shutdown"
echo "ok: a hardware watchdog maybe still fed gets no sync, and a forced reboot 60 s later"

for flags in 'unkillable logger_hangs' 'unkillable always_fed logger_hangs'; do
	start_supervisor 1000 stuck_end "$flags"
	wait_for 'grep -q "^[0-9]* reboot" "$t/events"' "$flags: a logger that blocks holds the reboot"
	wait_for 'grep -q "still there after" "$t/events" && grep -q "cannot be killed" "$t/events"' \
		"$flags: the loggers are not run"
	case $flags in *always_fed*)
		wait_for 'grep -q " reboot -n -f$" "$t/events"' "$flags: a logger that blocks holds the forced reboot"
		;;
	esac
	term "with loggers that block"
	rm "$t/logger_hangs"
done
start_supervisor 1000 'crash up' logger_hangs
wait_for '[ "$(runs)" = 2 ]' "a logger that blocks holds the restart"
term "with loggers that block"
rm "$t/logger_hangs"
echo "ok: a logger that blocks holds neither the reboot nor a restart"

start_supervisor 1000 'panic up' reader_slow
app_is up
grep -q "melosik: thread 'main' panicked at the end$" "$t/events" || fail "the app's last lines are lost"
[ "$(count 'exited with 101,')" -eq 1 ] || fail "the app's exit code is lost"
term "after a panic"
echo "ok: the app's last lines and its exit code reach the log"

# The log readers of the running supervisor.
readers() {
	for c in $(cat "/proc/$sup/task/$sup/children" 2>/dev/null); do
		! grep -qzx melosik "/proc/$c/cmdline" 2>/dev/null || echo $c
	done
}
start_supervisor 1000 'crash crash up' reader_hangs
app_is up
wait_for '[ $(readers | wc -l) -eq 1 ]' "blocked log readers pile up with the restarts"
reader=$(readers)
term "with a blocked log reader"
wait_for '! running $reader' "TERM leaves a blocked log reader"
rm "$t/reader_hangs"
start_supervisor 1000 'crash up' 'reader_hangs park_restart'
wait_for '[ -e "$t/parked" ]' "a blocked log reader holds the restart delay"
wait_for '[ $(readers | wc -l) -eq 1 ]' "the log reader is not left the restart delay"
reader=$(readers)
term "during the restart delay"
wait_for '! running $reader' "TERM during the restart delay leaves a blocked log reader"
rm "$t/reader_hangs" "$t/park" "$t/park_restart"
echo "ok: a blocked log reader holds no restart and does not outlive it"

start_supervisor 1000 'up' stop_at_launch
wait_for 'grep -q "exited with" "$t/events"' "the launch of a stopped app is not seen to end"
stays_stopped 0
term "after a launch stopped"
echo "ok: an app stopped between the fork and its exec is not started"

for kind in stuck_end stuck_thread; do
	start_supervisor 1000 $kind unkillable
	wait_for 'grep -q " reboot$" "$t/events"' "$kind: no reboot"
	[ "$(count ' kill -9 ')" -eq 1 ] || fail "$kind: not one kill"
	[ $(($(at 'feeding stopped') - $(at ' kill -9 '))) -eq 10 ] || fail "$kind: no reboot 10 s after the kill"
	term "after the reboot"
done
start_supervisor 1000 stuck_end unkillable
wait_for 'grep -q " kill -9 " "$t/events"' "an app that stays without its ready file is not killed"
after=$(($(at ' kill -9 ') - $(at 'ready file gone')))
[ $after -ge 10 ] && [ $after -le 15 ] || fail "an app that stays without its ready file is killed after $after s"
term "after a kill"
echo "ok: an app that stays 10 s without its ready file is killed, then the board reboots"
echo "ok: a thread that outlives the main one is not taken for a gone app"

start_supervisor 20 'late_end up' unkillable
app_is up
[ "$(count 'exited with 5,')" -eq 1 ] || fail "the end of an app given up is not seen"
[ "$(count ' reboot$')" -eq 0 ] || fail "the board reboots for an app that is gone"
term "after a late end"
echo "ok: an app that ends before the reboot is restarted instead"

start_supervisor 20 'stuck_start' unkillable
wait_for 'grep -q "cannot be killed" "$t/events"' "the app is not given up"
: >"$t/park"
wait_for '[ -e "$t/parked" ]' "no wait before the reboot"
term "while it waits to reboot"
nap=$(cat "$t/parked")
wait_for '! running $nap' "a sleep outlives the supervisor"
[ "$(count ' reboot$')" -eq 0 ] || fail "a stopped supervisor reboots the board"
echo "ok: a TERM during the wait before the reboot ends the supervisor at once"

start_supervisor 1000 'late_ready' noclock
app_is late_ready
[ "$(count ' kill ')" -eq 0 ] || fail "an app is killed because the clock could not be read at its launch"
term "after an unreadable clock"
echo "ok: a clock unreadable at a launch does not cut the start short"

start_supervisor 1000 'crash crash crash late_clock up' noclock
app_is up
[ "$(count 'exited with 70, restart in 4s')" -eq 1 ] || fail "the restart delay does not grow without a clock"
[ "$(count 'exited with 0, restart in 1s')" -eq 1 ] ||
	fail "a long run whose launch had no clock does not bring the delay back to 1 s"
term "after a late clock"
echo "ok: a clock unreadable up to the ready file still brings the delay back to 1 s"

start_supervisor 1000 'slow_term' noclock
app_is slow_term
hold_clock
term "without a clock"
[ -e "$t/stopped" ] || fail "an app is not given its time to stop because the clock cannot be read"
[ "$(count ' kill -9 ')" -eq 0 ] || fail "an app stopped without a clock is killed"
echo "ok: a stop without a clock, then with one, still gives the app its 10 s"

start_supervisor 20 'stuck_start' 'unkillable noclock_at_giveup'
# 350 s of waits, past the 300 s.
wait_for '[ $(count " sleep 5$") -ge 70 ]' "the wait before the reboot ends without a clock"
[ "$(count ' reboot$')" -eq 0 ] || fail "the board reboots on an unreadable clock"
ln -s ../clock "$t/proc/uptime"
wait_for 'grep -q " reboot$" "$t/events"' "no reboot once the clock is back"
term "after the reboot"
echo "ok: an unreadable clock holds the reboot until it can be read"

start_supervisor 1000 'up up'
app_is up
[ "$(tr '\n' ' ' <"$t/oom")" = "-1000 0 " ] ||
	fail "OOM settings of the supervisor and of the app: $(tr '\n' ' ' <"$t/oom")"
app=$(cat "$t/app.pid")
dies
launch
wait_for 'grep -q "taking over the app" "$t/events"' "the app left alone is not taken over"
looks=$(($(count ' sleep 5$') + 3))
wait_for '[ $(count " sleep 5$") -ge $looks ]' "the app taken over is not watched"
running "$app" || fail "the app taken over is ended"
[ "$(runs)" = 1 ] || fail "a second app runs next to the one left alone"
kill "$app"
wait_for '[ "$(runs)" = 2 ]' "the app taken over is not started again once it ends"
[ "$(count 'exited with an unknown code, restart in 1s')" -eq 1 ] || fail "the end of the app taken over is not logged"
term "after a takeover"
! running "$(cat "$t/app.pid")" || fail "TERM leaves the second app running"
echo "ok: a supervisor killed leaves its app to the next one, which watches it; the OOM killer picks the app first"

start_supervisor 1000 'up up'
app_is up
app=$(cat "$t/app.pid")
dies
launch
wait_for 'grep -q "taking over the app" "$t/events"' "the app left alone is not taken over"
term "with an app taken over"
! running "$app" || fail "TERM leaves the app taken over running"
start_supervisor 1000 'up'
app_is up
app=$(cat "$t/app.pid")
dies
: >"$t/run/melosik-stopped"
launch
stays_stopped 1
term "while stopped"
! running "$app" || fail "TERM before the takeover leaves the app running"
echo "ok: TERM ends the app of a previous supervisor, taken over or not"

start_supervisor 1000 'stuck_start up'
app_is stuck_start
dies
launch
wait_for '[ "$(runs)" = 2 ]' "a stuck start is not cut after a takeover"
[ "$(count 'not ready after 40s, killing')" -eq 1 ] && [ "$(count ' kill -9 ')" -eq 1 ] ||
	fail "a stuck start taken over is not killed once, at 40 s"
term "after a stuck start taken over"
echo "ok: an app taken over keeps the time limits"

start_supervisor 1000 'up up'
app_is up
dies
reap_app
"$REAL_SLEEP" 600 &
other=$!
echo "$other 1" >"$t/run/melosik/app"
launch
wait_for '[ "$(runs)" = 2 ]' "a reused number is taken for the app"
term "after a reused number"
echo "$other 1" >"$t/run/melosik/app"
: >"$t/run/melosik-stopped"
launch
stays_stopped 2
term "while stopped"
running $other || fail "a process that got the app's number is ended"
kill $other
echo "ok: a process that got the number of an ended app is left alone"

start_supervisor 1000 'up up'
app_is up
app=$(cat "$t/app.pid")
service stop
supervisor_ends "from S99melosik"
! running "$app" || fail "S99melosik stop leaves the app running"
launch
stays_stopped 1
service start
wait_for '[ "$(runs)" = 2 ]' "S99melosik start does not bring the app back"
app_is up
term "after a stop then a start"
echo "ok: after S99melosik stop neither init nor the supervisor brings the app back, start does"

start_supervisor 1000 'polite up'
app_is polite
service stop
[ "$(count 'app: ended by TERM')" -eq 1 ] || fail "the TERM of S99melosik stop does not reach the app"
supervisor_ends "from S99melosik"
[ "$(count ' kill -9 ')" -eq 0 ] || fail "an app that ends on TERM is killed"
service start
launch
wait_for '[ "$(runs)" = 2 ]' "the app is not back after a stop then a start"
app_is up
term "after a stop then a start"
echo "ok: S99melosik stop reaches the app with a TERM, and the app is back after start"

for kind in polite deaf; do
	start_supervisor 1000 "$kind up"
	app_is $kind
	app=$(cat "$t/app.pid")
	dies
	service stop
	! running "$app" || fail "S99melosik stop leaves an app without supervisor running"
	[ $kind = deaf ] || [ "$(count 'app: ended by TERM')" -eq 1 ] || fail "S99melosik stop kills the app without a TERM"
	launch
	stays_stopped 1
	term "while stopped"
done
start_supervisor 1000 'up'
app_is up
app=$(cat "$t/app.pid")
dies
"$REAL_SLEEP" 600 &
other=$!
echo $other >"$t/run/melosik-supervise.pid"
service stop
running $other || fail "S99melosik stop ends a process that got the supervisor's number"
! running "$app" || fail "S99melosik stop misses the app when the supervisor's number was reused"
kill $other
echo "ok: S99melosik stop ends an app whose supervisor is dead"
