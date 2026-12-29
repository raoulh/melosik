#!/bin/sh
# Runs S41wifi and wifi-supervise against stubbed programs that only stay alive or play the
# network, and the configuration repair of S00data on a scratch /data.
# usage: test_wifi_supervise.sh [shell]; without a shell, under dash then under BusyBox's ash,
# which the board runs.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "wifi-supervise under $s"
		sh "$0" "$s" || exit 1
	done
	exit 0
fi
shell=$1
# The first lines written below would name nothing, and another shell would run the scripts.
command -v "${shell%% *}" >/dev/null || { echo "no $shell to test under" >&2; exit 1; }
# One run at a time: S41wifi kills every process named wifi-dhcp, another run's included.
if command -v flock >/dev/null; then
	exec 9>"${TMPDIR:-/tmp}/test_wifi_supervise.lock"
	flock 9
fi

here=$(cd "$(dirname "$0")" && pwd)
overlay=$here/../board/pico-ultra-w/rootfs-overlay
t=$(mktemp -d)
cleanup() {
	# First: it would start the others again.
	kill -9 "$(cat "$t/run/melosik-wifi.pid" 2>/dev/null)" 2>/dev/null || true
	for f in "$t"/all/*; do
		[ ! -e "$f" ] || kill -9 "${f##*/}" 2>/dev/null || true
	done
	rm -rf "$t"
}
trap cleanup EXIT

fail() {
	echo "FAILED: $1" >&2
	for f in log starts dhcp dev/console; do
		[ ! -e "$t/$f" ] || { echo "-- $f" >&2; tail -n 20 "$t/$f" >&2; }
	done
	exit 1
}

mkdir -p "$t/bin" "$t/names" "$t/all" "$t/run" "$t/dev" "$t/etc/init.d" "$t/data/etc" \
	"$t/sys/class/net/wlan0" "$t/proc" \
	"$t/usr/libexec/melosik"
# A new file: rewriting a program another process is starting fails with "Text file busy".
stub() {
	cat >"$1.new"
	chmod +x "$1.new"
	mv "$1.new" "$1"
}

# The programs are told apart by their name.
for p in wpa_supplicant wpa_cli udhcpc arping; do ln -s /bin/sleep "$t/names/$p"; done

# The 5 s of the supervisor are shortened, and the waits of S41wifi when `quick` exists.
stub "$t/bin/sleep" <<'END'
#!/bin/sh
case $1 in
	5) set -- "$(cat "$T/tick")" ;;
	0.2)
		echo wait >>"$T/waits"
		[ ! -e "$T/quick" ] || set -- 0.01
		;;
esac
exec /bin/sleep "$1"
END
stub "$t/bin/modprobe" <<'END'
#!/bin/sh
: >"$T/loading"
while [ -e "$T/modprobe-slow" ]; do /bin/sleep 0.05; done
END
stub "$t/bin/start-stop-daemon" <<'END'
#!/bin/sh
[ "$*" = "-K -q -t -p $T/run/udhcpc.wlan0.pid -x /sbin/udhcpc" ] || {
	echo "unexpected: start-stop-daemon $*" >>"$T/log"
	exit 1
}
pid=$(cat "$T/run/udhcpc.wlan0.pid" 2>/dev/null) || exit 1
[ "$(cat "/proc/$pid/comm" 2>/dev/null)" = udhcpc ]
END
stub "$t/bin/logger" <<'END'
#!/bin/sh
echo "$3" >>"$T/log"
END
stub "$t/bin/wpa_supplicant" <<'END'
#!/bin/sh
echo daemon >>"$T/starts"
echo 'psk="secret"'
echo 'psk="secret"' >&2
[ ! -e "$T/daemon-ends" ] || exit 3
[ ! -e "$T/daemon-deaf" ] || trap '' TERM
: >"$T/all/$$"
exec "$T/names/wpa_supplicant" 60
END
stub "$t/bin/wpa_cli" <<'END'
#!/bin/sh
if [ "$1" != -r ]; then
	case $3 in
		status) cat "$T/status" ;;
		# With the number of probes left unanswered so far.
		reassociate)
			[ ! -e "$T/drops" ] || : >"$T/run/wifi-left.wlan0"
			grep -c silent "$T/probes" >>"$T/asks"
			;;
		# Each line of `readings` answers once, before `signal`.
		signal_poll)
			[ ! -e "$T/dropped" ] || mv "$T/dropped" "$T/status"
			if [ -s "$T/readings" ]; then
				line=$(sed 1q "$T/readings")
				sed -i 1d "$T/readings"
				[ "$line" != fails ] || exit 1
				echo "$line"
			else
				cat "$T/signal"
			fi
			;;
		# The daemon moves by itself when the search shows a better access point.
		scan)
			echo scan >>"$T/scans"
			[ ! -e "$T/better" ] || mv "$T/better" "$T/status"
			echo OK
			;;
		*) echo "unexpected: wpa_cli $*" >>"$T/log" ;;
	esac
	exit 0
fi
echo events >>"$T/starts"
: >"$T/all/$$"
exec "$T/names/wpa_cli" 60
END
stub "$t/usr/libexec/melosik/wifi-dhcp" <<'END'
#!/bin/sh
echo "$2" >>"$T/dhcp"
# No client is left running, so that each round calls; the second call for a network hangs.
if [ -e "$T/dhcp-second" ]; then
	if [ "$2" = CONNECTED ] && [ -e "$T/called" ]; then
		: >"$T/all/$$"
		: >"$T/hang-begin"
		while [ -e "$T/dhcp-second" ]; do /bin/sleep 0.05; done
	fi
	[ "$2" != CONNECTED ] || : >"$T/called"
	exit 0
fi
if [ -e "$T/dhcp-slow" ] && [ "$2" = CONNECTED ]; then
	: >"$T/slow-begin"
	/bin/sleep 1
	: >"$T/slow-done"
fi
if [ -e "$T/dhcp-hangs" ] && [ "$2" = CONNECTED ]; then
	: >"$T/all/$$"
	: >"$T/hang-begin"
	while [ -e "$T/dhcp-hangs" ]; do /bin/sleep 0.05; done
fi
if ! start-stop-daemon -K -q -t -p "$T/run/udhcpc.$1.pid" -x /sbin/udhcpc; then
	"$T/names/udhcpc" 60 </dev/null >/dev/null 2>&1 &
	echo $! >"$T/run/udhcpc.$1.pid"
	: >"$T/all/$!"
fi
END
stub "$t/bin/timeout" <<'END'
#!/bin/sh
if [ -e "$T/uncut" ]; then
	shift
	exec "$@"
fi
exec /usr/bin/timeout "$@"
END
stub "$t/bin/ip" <<'END'
#!/bin/sh
case $* in
	# Once per probe of a network joined.
	'route show')
		echo >>"$T/looks"
		cat "$T/routes"
		;;
	'-4 neigh show dev wlan0') cat "$T/neigh" ;;
	*) echo "unexpected: ip $*" >>"$T/log" ;;
esac
END
# The gateway 192.0.2.1 is silent while `silent` exists, or for as many probes as `failing` says;
# 192.0.2.2 answers only once `second-answers` exists. The neighbour 192.0.2.7 answers while
# `peer-answers` exists.
stub "$t/bin/arping" <<'END'
#!/bin/sh
case $* in
	'-q -f -c 2 -w 2 -I wlan0 192.0.2.1') ;;
	'-q -f -c 2 -w 2 -I wlan0 192.0.2.2')
		if [ -e "$T/second-answers" ]; then
			echo answered >>"$T/probes"
			exit 0
		fi
		echo silent >>"$T/probes"
		exit 1
		;;
	'-q -f -c 2 -w 2 -I wlan0 192.0.2.7')
		echo >>"$T/peers"
		[ -e "$T/peer-answers" ]
		exit
		;;
	*)
		echo "unexpected: arping $*" >>"$T/log"
		exit 1
		;;
esac
if [ -e "$T/arping-hangs" ]; then
	: >"$T/all/$$"
	echo hang >>"$T/probes"
	exec "$T/names/arping" 60
fi
# The link is lost during the probe, and the board is elsewhere at the next one.
if [ -e "$T/drop" ]; then
	: >"$T/run/wifi-left.wlan0"
	mv "$T/drop" "$T/dropped"
fi
left=$(cat "$T/failing" 2>/dev/null || echo 0)
if [ -e "$T/silent" ] || [ "$left" -gt 0 ]; then
	[ "$left" -eq 0 ] || echo $((left - 1)) >"$T/failing"
	echo silent >>"$T/probes"
	# The app changes network while the gateway is being asked, at the probe counted down to.
	if [ -e "$T/change" ]; then
		change=$(($(cat "$T/change") - 1))
		echo $change >"$T/change"
		if [ $change -eq 0 ]; then
			cat "$T/changed" >"$T/status.change"
			mv "$T/status.change" "$T/status"
		fi
	fi
	exit 1
fi
echo answered >>"$T/probes"
END
: >"$t/routes"
: >"$t/neigh"
: >"$t/probes"
: >"$t/asks"
: >"$t/looks"
: >"$t/peers"
: >"$t/signal"
: >"$t/scans"
printf 'wpa_state=COMPLETED\nssid=Changed\n' >"$t/changed"
# Run by their first line, as on the board: S41wifi knows them by the name this gives. The line
# has to name the shell under test.
args=
[ "$shell" = "${shell#* }" ] || args=${shell#* }
for f in etc/init.d/S41wifi usr/libexec/melosik/wifi-supervise; do
	sed "1s|.*|#!$(command -v "${shell%% *}") $args|" "$overlay/$f" >"$t/$f"
	chmod +x "$t/$f"
done

export T="$t" MELOSIK_ROOT="$t" PATH="$t/bin:$PATH"
# Without the lock: a program left behind would hold it for good.
wifi() { "$t/etc/init.d/S41wifi" "$1" 9>&-; }
await() {
	i=0
	while ! "$@"; do
		[ $i -lt 100 ] || return 1
		/bin/sleep 0.05
		i=$((i + 1))
	done
}
count() { grep -c -- "$2" "$t/$1" 2>/dev/null || true; }
at_least() { [ "$(count "$1" "$2")" -ge "$3" ]; }
pid_of() { cat "$t/run/$1.pid" 2>/dev/null || true; }
dead() { [ ! -e "/proc/$1" ] || grep -q '^State:.*Z' "/proc/$1/status" 2>/dev/null; }
replaced() {
	new=$(pid_of "$1")
	[ -n "$new" ] && [ "$new" != "$2" ] && ! dead "$new"
}
# How many processes started by the test bear this name.
living() {
	n=0
	for f in "$t"/all/*; do
		pid=${f##*/}
		if [ "$(cat "/proc/$pid/comm" 2>/dev/null)" = "$1" ] && ! dead "$pid"; then
			n=$((n + 1))
		fi
	done
	echo $n
}
none_left() { for f in "$t"/all/*; do dead "${f##*/}" || fail "process ${f##*/} left"; done; }
running="melosik-wifi wpa_supplicant wpa_cli.wlan0 udhcpc.wlan0"
all_up() {
	for p in $running; do
		pid=$(pid_of $p)
		[ -n "$pid" ] && ! dead "$pid" || return 1
	done
}
# Stops, then checks that everything started before is gone and stays so.
stop_all() {
	pids=
	for p in $running; do pids="$pids $(pid_of $p)"; done
	wifi stop
	for pid in $pids; do dead "$pid" || fail "process $pid alive after stop"; done
	starts=$(count starts .)
	/bin/sleep 0.5
	[ "$(count starts .)" = "$starts" ] || fail "a program was started after stop"
	for p in $running; do [ ! -e "$t/run/$p.pid" ] || fail "$p.pid left after stop"; done
}
reset() { : >"$t/starts"; : >"$t/dhcp"; : >"$t/log"; }

echo 0.1 >"$t/tick"
echo wpa_state=COMPLETED >"$t/status"
reset

wifi start
await all_up || fail "not everything started"
[ ! -e "$t/waits" ] || fail "the first start waited"
# Joined before the event client listens: no event tells of this network.
await at_least dhcp CONNECTED 1 || fail "network joined at start not told"
/bin/sleep 0.5
[ "$(tr '\n' ' ' <"$t/dhcp")" = "start CONNECTED " ] || fail "network joined at start told again"

old=$(pid_of wpa_supplicant)
kill "$old"
await replaced wpa_supplicant "$old" || fail "daemon not started again"
await at_least dhcp CONNECTED 2 || fail "network not told after a daemon restart"
/bin/sleep 0.5
[ "$(count dhcp CONNECTED)" = 2 ] || fail "network told more than once"
[ "$(count log 'wpa_supplicant ended')" = 1 ] || fail "daemon end not logged once"

old=$(pid_of wpa_cli.wlan0)
kill "$old"
await replaced wpa_cli.wlan0 "$old" || fail "event client not started again"
await at_least dhcp CONNECTED 3 || fail "network not told after an event client restart"

old=$(pid_of udhcpc.wlan0)
kill "$old"
await replaced udhcpc.wlan0 "$old" || fail "DHCP client not started again"

supervisor=$(pid_of melosik-wifi)
wifi start | grep -q 'already running' || fail "a second start ran"
[ "$(pid_of melosik-wifi)" = "$supervisor" ] || fail "second supervisor"

stop_all
[ "$(count log secret)" = 0 ] || fail "output of the daemon in the log"
[ "$(count dev/console secret)" = 0 ] || fail "output of the daemon on the console"

# A supervisor killed outright leaves its programs: the next start replaces them.
reset
wifi start
await all_up || fail "start"
pids=
for p in $running; do pids="$pids $(pid_of $p)"; done
kill -9 "$(pid_of melosik-wifi)"
await dead "$(pid_of melosik-wifi)" || fail "supervisor not killed"
wifi start
for pid in $pids; do dead "$pid" || fail "process $pid of the dead supervisor left"; done
await all_up || fail "start after the death of the supervisor"
/bin/sleep 0.3
for p in wpa_supplicant wpa_cli udhcpc; do
	[ "$(living $p)" = 1 ] || fail "$(living $p) $p after the death of the supervisor"
done
stop_all
none_left

# The numbers of the pid files now belong to another program.
reset
/bin/sleep 60 &
other=$!
: >"$t/all/$other"
for p in $running; do echo "$other" >"$t/run/$p.pid"; done
: >"$t/run/wifi-probe.wlan0"
: >"$t/run/wifi-left.wlan0"
wifi stop
[ ! -e "$t/run/wifi-probe.wlan0" ] || fail "answer of a dead supervisor left"
[ ! -e "$t/run/wifi-left.wlan0" ] || fail "lost link of a dead supervisor left"
! dead "$other" || fail "stop killed another program"
for p in $running; do [ ! -e "$t/run/$p.pid" ] || fail "$p.pid of another program left"; done
echo "$other" >"$t/run/melosik-wifi.pid"
wifi start
await replaced melosik-wifi "$other" || fail "another program taken for the supervisor"
await all_up || fail "start"
echo wpa_state=SCANNING >"$t/status"
/bin/sleep 0.3
kill "$(pid_of udhcpc.wlan0)"
echo "$other" >"$t/run/udhcpc.wlan0.pid"
echo wpa_state=COMPLETED >"$t/status"
await replaced udhcpc.wlan0 "$other" || fail "another program taken for the DHCP client"
stop_all
! dead "$other" || fail "another program killed"
kill "$other"
wait "$other" || true

: >"$t/quick"
reset
rmdir "$t/sys/class/net/wlan0"
# Held in modprobe, so that the wait for wlan0 cannot be over before the pid file is looked at.
: >"$t/modprobe-slow"
rm -f "$t/loading"
wifi start
await test -e "$t/loading" || fail "modules not loaded"
[ -e "$t/run/melosik-wifi.pid" ] || fail "no pid file while waiting for wlan0"
rm "$t/modprobe-slow"
await test ! -e "$t/run/melosik-wifi.pid" || fail "pid file left without wlan0"
[ "$(count dev/console 'no wlan0')" = 1 ] || fail "wlan0 missing and not told"
[ ! -s "$t/starts" ] || fail "a program was started without wlan0"
mkdir "$t/sys/class/net/wlan0"

# Stopped while the modules load.
rm -f "$t/loading"
: >"$t/modprobe-slow"
wifi start
await test -e "$t/loading" || fail "modules not loaded"
wifi start | grep -q 'already running' || fail "a second start ran while the modules load"
loader=$(pid_of melosik-wifi)
wifi stop
dead "$loader" || fail "still loading after stop"
[ ! -e "$t/run/melosik-wifi.pid" ] || fail "pid file left by a stop while the modules load"
rm "$t/modprobe-slow"
/bin/sleep 0.3
[ ! -s "$t/starts" ] || fail "a program was started after a stop while the modules load"

# A wifi-dhcp that does not end is killed: it would start a client after stop.
wifi start
await all_up || fail "start after a stop while the modules load"
: >"$t/dhcp-hangs"
kill "$(pid_of wpa_supplicant)"
await test -e "$t/hang-begin" || fail "wifi-dhcp not called"
wifi stop
rm "$t/dhcp-hangs"
/bin/sleep 0.3
none_left
rm "$t/quick"

# Not joined: no DHCP client is started.
reset
echo wpa_state=SCANNING >"$t/status"
wifi start
await all_up || fail "start right after stop"
/bin/sleep 0.5
[ "$(cat "$t/dhcp")" = start ] || fail "told of a network not joined"
echo wpa_state=COMPLETED >"$t/status"
await at_least dhcp CONNECTED 1 || fail "network joined late not told"
/bin/sleep 0.5
[ "$(count dhcp CONNECTED)" = 1 ] || fail "network joined late told again"
echo wpa_state=SCANNING >"$t/status"
/bin/sleep 0.3
old=$(pid_of udhcpc.wlan0)
told=$(count dhcp .)
kill "$old"
/bin/sleep 0.6
[ "$(count dhcp .)" = "$told" ] || fail "DHCP client started while not joined"
wifi stop
echo wpa_state=COMPLETED >"$t/status"

# A daemon deaf to TERM is still gone when stop returns.
reset
: >"$t/daemon-deaf"
: >"$t/quick"
wifi start
await all_up || fail "start"
/bin/sleep 0.3
stop_all
rm "$t/daemon-deaf" "$t/quick"
wifi start
await all_up || fail "start after a kill"
stop_all

# A daemon that cannot start: one start per delay, one line in the log.
reset
: >"$t/daemon-ends"
wifi start
await at_least starts daemon 4 || fail "daemon not tried again"
[ "$(count log 'wpa_supplicant ended (3)')" = 1 ] || fail "failing daemon not logged once"
echo 5 >"$t/tick"
/bin/sleep 0.5
starts=$(count starts daemon)
/bin/sleep 1
[ "$(count starts daemon)" = "$starts" ] || fail "no delay between two starts"
before=$(date +%s)
wifi stop
[ $(($(date +%s) - before)) -le 2 ] || fail "stop waited for the delay"
/bin/sleep 4
[ "$(count starts daemon)" = "$starts" ] || fail "daemon started after stop"
rm "$t/daemon-ends"
echo 0.1 >"$t/tick"

# A wifi-dhcp still running is waited for.
reset
wifi start
await all_up || fail "start"
: >"$t/dhcp-slow"
kill "$(pid_of wpa_supplicant)"
await test -e "$t/slow-begin" || fail "wifi-dhcp not called"
rm -f "$t/waits"
wifi stop
[ -e "$t/slow-done" ] || {
	# Tells apart a wait that reached its bound, a wait that never ran and a killed wifi-dhcp.
	echo "waits during stop: $(count waits wait)" >&2
	/bin/sleep 2
	[ ! -e "$t/slow-done" ] || echo "wifi-dhcp ended after stop returned" >&2
	fail "stop did not wait for wifi-dhcp"
}
rm "$t/dhcp-slow"
none_left

# The probe of the link. Files read by the stubs are replaced at once, never seen half written.
put() {
	printf '%s\n' "$2" >"$t/$1.new"
	mv "$t/$1.new" "$t/$1"
}
at_uptime() { put proc/uptime "$1.00 0.00"; }
join() { put status "$(printf 'wpa_state=%s\nssid=%s' "$1" "$2")"; }
# Waits until $1 more probes have been made and acted on.
rounds() { await at_least looks '' $(($(count looks '') + $1 + 1)) || fail "no more probes"; }
asked() { [ "$(count asks .)" = "$1" ] || fail "$2: $(count asks .) attempts, not $1"; }
# The attempt number $2 comes at the uptime $1, not a second earlier.
attempt_at() {
	at_uptime $(($1 - 1))
	rounds 3
	asked $(($2 - 1)) "before $1 s"
	at_uptime "$1"
	await at_least asks . "$2" || fail "no attempt at $1 s"
	rounds 3
	asked "$2" "at $1 s"
}
quiet() {
	/bin/sleep 0.3
	probes=$(count probes .)
	/bin/sleep 0.8
	[ "$(count probes .)" = "$probes" ] || fail "$1: probed"
}
wlan_route="default via 192.0.2.1 dev wlan0  metric 600"
wired_route="default via 198.51.100.1 dev eth0"
peer="192.0.2.7 lladdr 02:00:00:00:00:07 ref 1 used 363/1/363 probes 4"

reset
echo 0.02 >"$t/tick"
put routes "$(printf '%s\n%s' "$wired_route" "$wlan_route")"
join COMPLETED Home
at_uptime 100
: >"$t/silent"
wifi start
await all_up || fail "start"
rounds 5
asked 0 "gateway never answered"

rm "$t/silent"
rounds 1
: >"$t/probes"
: >"$t/silent"
await at_least asks . 1 || fail "no attempt after failures"
rounds 5
asked 1 "uptime standing"
[ "$(cat "$t/asks")" = 3 ] || fail "asked after $(cat "$t/asks") failures"
# The DHCP client gave up its lease: no route left, and the same delays.
put routes "$wired_route"
attempt_at 160 2
attempt_at 280 3
put routes "$(printf '%s\n%s' "$wired_route" "$wlan_route")"
attempt_at 520 4
attempt_at 1000 5
attempt_at 1600 6
attempt_at 2200 7
[ "$(count log 'gateway is silent')" = 1 ] || fail "not one line for a series of attempts"
at_uptime 2230
rm "$t/silent"
await at_least log 'answers again after 2130 s' 1 || fail "return not logged with its duration"

: >"$t/silent"
await at_least asks . 8 || fail "the delay did not start over"
attempt_at 2290 9
rm "$t/silent"
rounds 1

for _ in 1 2; do
	put failing 2
	rounds 4
done
asked 9 "two failures then an answer"

# The gateway, still in the table, is not the neighbour asked.
gateway_entry="192.0.2.1 lladdr 02:00:00:00:00:01 ref 1 used 3/3/3 probes 4 REACHABLE"
put neigh "$(printf '%s\n%s' "$gateway_entry" "$peer REACHABLE")"
: >"$t/peer-answers"
: >"$t/silent"
rounds 5
asked 9 "a neighbour answering"
at_least peers '' 1 || fail "the neighbour was not asked"
rm "$t/peer-answers"
await at_least asks . 10 || fail "a mute neighbour taken as a proof"
rm "$t/silent"
rounds 1

put neigh "$peer STALE"
: >"$t/peer-answers"
: >"$t/silent"
await at_least asks . 11 || fail "a stale neighbour taken as a proof"
rm "$t/silent"
rounds 1

# No router handed out any more, with a server of the network still answering.
put neigh "$peer REACHABLE"
put routes "$wired_route"
rounds 6
asked 11 "no route, a neighbour answering"
put neigh ""
await at_least asks . 12 || fail "no route and no neighbour not counted"
put routes "$(printf '%s\n%s' "$wired_route" "$wlan_route")"
rm "$t/peer-answers"
rounds 1

# The gateway changes during a silence: its end is still told, with its whole length.
: >"$t/silent"
await at_least asks . 13 || fail "no attempt before the change of gateway"
put routes "default via 192.0.2.2 dev wlan0"
rounds 3
at_uptime 2360
: >"$t/second-answers"
await at_least log 'answers again after 70 s' 1 || fail "end lost with the change of gateway"
put routes "$(printf '%s\n%s' "$wired_route" "$wlan_route")"
rm "$t/second-answers" "$t/silent"
rounds 1

join SCANNING Home
quiet "network not joined"
: >"$t/silent"
join COMPLETED Home
await at_least asks . 14 || fail "what was learned lost with the connection"
rm "$t/silent"
rounds 1

: >"$t/silent"
join COMPLETED Elsewhere
rounds 6
asked 14 "another network"
[ "$(count log Home)$(count log Elsewhere)" = 00 ] || fail "a network name in the log"
link_only="192.0.2.0/24 dev wlan0 scope link src 192.0.2.7"
put routes "$(printf '%s\n%s' "$wired_route" "$link_only")"
quiet "no gateway on wlan0"
rounds 6
asked 14 "no route and no proof"
put routes "$wlan_route"

# The same network name with another gateway, which never answered.
rm "$t/silent"
join COMPLETED Home
rounds 1
put routes "default via 192.0.2.2 dev wlan0"
rounds 6
asked 14 "another gateway"
put routes "$link_only"
rounds 6
asked 14 "proof of another gateway kept"
put routes "$wlan_route"
rounds 1

# The third failure in a row finds the network changed: nothing is asked of the new one.
put change 3
: >"$t/silent"
await grep -qx 0 "$t/change" || fail "network not changed during a probe"
rounds 3
asked 14 "network changed during a probe"
rm "$t/silent" "$t/change"
join COMPLETED Home
rounds 1

: >"$t/arping-hangs"
await at_least probes hang 1 || fail "no probe"
old=$(pid_of wpa_supplicant)
kill "$old"
await replaced wpa_supplicant "$old" || fail "daemon not started again during a probe"
await at_least probes hang 2 || fail "a probe that hangs is not cut"

# A probe that nothing cuts: a stop that waits for it leaves it behind.
: >"$t/uncut"
await at_least probes hang 3 || fail "probes stopped"
wifi stop
no_probe() { [ "$(living arping)" = 0 ]; }
await no_probe || fail "a probe left after stop"
none_left
[ "$(count log unexpected)" = 0 ] || fail "unexpected command"
[ ! -e "$t/run/wifi-probe.wlan0" ] || fail "answer of the probe left after stop"
rm "$t/arping-hangs" "$t/uncut"
: >"$t/routes"
join COMPLETED Home

# A stop while the supervisor waits for wifi-dhcp, at a round that probes: no probe follows.
put routes "$wlan_route"
: >"$t/probes"
: >"$t/looks"
: >"$t/dhcp-second"
rm -f "$t/called" "$t/hang-begin"
: >"$t/quick"
wifi start
await test -e "$t/hang-begin" || fail "wifi-dhcp not called twice"
wifi stop
[ "$(count probes .)$(count looks '')" = 00 ] || fail "probed after stop"
rm "$t/dhcp-second" "$t/quick"
none_left
: >"$t/routes"
echo 0.1 >"$t/tick"

# The search for a better access point.
far=02:00:00:00:00:0a
near=02:00:00:00:00:0b
other=02:00:00:00:00:0c
on_ap() { printf 'bssid=%s\nssid=%s\nwpa_state=COMPLETED\n' "$1" "${2:-Home}"; }
signal() { put signal "$(printf 'RSSI=%s\nLINKSPEED=65\nNOISE=9999\nFREQUENCY=2437' "$1")"; }
scans() { [ "$(count scans .)" = "$1" ] || fail "$2: $(count scans .) scans, not $1"; }
# The scan number $2 comes at the uptime $1, not a second earlier.
scan_at() {
	at_uptime $(($1 - 1))
	rounds 3
	scans $(($2 - 1)) "before $1 s"
	at_uptime "$1"
	await at_least scans . "$2" || fail "no scan at $1 s"
	rounds 3
	scans "$2" "at $1 s"
}
reset
echo 0.02 >"$t/tick"
printf 'ctrl_interface=/run/wpa_supplicant\nupdate_config=1\nnetwork={\n\tssid="Home"\n}\n' \
	>"$t/data/etc/wpa_supplicant.conf"
cp "$t/data/etc/wpa_supplicant.conf" "$t/saved"
put routes "$wlan_route"
put status "$(on_ap $far)"
signal -50
at_uptime 100
wifi start
await all_up || fail "start"
rounds 3
at_uptime 5000
rounds 5
signal -62
rounds 5
scans 0 "good link"
for s in FAIL RSSI=-9999 RSSI=0 RSSI= UNKNOWN; do
	put signal "$s"
	rounds 3
	scans 0 "signal unknown ($s)"
done
signal -50
rounds 1
put readings RSSI=-75
rounds 4
scans 0 "a single weak reading"
put readings "$(printf 'RSSI=-75\nfails\nRSSI=-75')"
rounds 5
[ ! -s "$t/readings" ] || fail "signal not read"
scans 0 "two weak readings with a failed one in between"

# Joined again after another network, so that the delays start here.
put status "$(on_ap $other Elsewhere)"
rounds 2
at_uptime 10000
put status "$(on_ap $far)"
rounds 1
signal -63
scan_at 10030 1
scan_at 10060 2
scan_at 10090 3
scan_at 10120 4
scan_at 10150 5
scan_at 10210 6
scan_at 10270 7
# A signal around the limit does not bring the next scan forward.
signal -50
rounds 2
signal -70
scan_at 10330 8
scan_at 10390 9

on_ap $near >"$t/better"
at_uptime 10450
await at_least log 'moved to another access point' 1 || fail "no move to the better access point"
signal -50
rounds 1
n=$(count scans .)
at_uptime 20000
rounds 5
scans "$n" "after the move"
asked 14 "a move with the gateway answering"

# $1: uptime. $2: access point, joined with nothing told lost, or after a lost link with $3.
turn() {
	at_uptime "$1"
	rounds 3
	: >"$t/scans"
	[ -z "${3:-}" ] || : >"$t/run/wifi-left.wlan0"
	put status "$(on_ap "$2")"
	rounds 3
	[ ! -e "$t/run/wifi-left.wlan0" ] || fail "a lost link is not seen at $1 s"
}
# The link is lost between two looks, and comes back on the same access point.
lose() {
	at_uptime "$1"
	rounds 3
	: >"$t/scans"
	: >"$t/run/wifi-left.wlan0"
	rounds 3
	[ ! -e "$t/run/wifi-left.wlan0" ] || fail "a lost link is not seen at $1 s"
}

# Two weak access points that take turns: each move soon after another delays the search more.
signal -67
turn 21000 $far
scan_at 21030 1
turn 21040 $near
scan_at 21070 1
turn 21080 $far
scan_at 21140 1
# A move that also lost the link counts once.
turn 21150 $near lost
scan_at 21270 1
# Even when the lost link is seen first.
at_uptime 21300
rounds 3
: >"$t/scans"
put drop "$(on_ap $far)"
rounds 4
grep -q $far "$t/status" || fail "no move after a lost link"
scan_at 21540 1
turn 21600 $near
scan_at 22080 1
turn 22100 $far
# The bound counts from the last scan.
scan_at 22680 1
# Ten minutes after the previous one, a move delays nothing more.
turn 22700 $near
scan_at 22730 1
turn 23299 $far
scan_at 23899 1

# A link that stays good for ten minutes starts over.
signal -50
at_uptime 24000
rounds 3
at_uptime 24600
rounds 3
signal -67
rounds 3
# Lost links: an access point missing from the first scan is looked for again soon.
lose 24700
scan_at 24730 1
scan_at 24760 2
lose 24800
scan_at 24860 1
scan_at 24890 2
lose 24900
scan_at 25020 1
lose 25100
scan_at 25340 1
lose 25400
scan_at 25880 1
lose 26000
scan_at 26600 1
lose 26700
scan_at 27300 1
# A good link shorter than ten minutes changes nothing.
at_uptime 27310
signal -50
rounds 3
at_uptime 27909
rounds 3
signal -67
# The signal is read before the uptime: a good one must not be counted at the next second. The scan
# due comes here too, so the time of the last one is known.
rounds 3
lose 27910
scan_at 28509 1
# An hour without a lost link starts over, on a weak link too.
lose 31509
scan_at 32109 1
lose 35109
scan_at 35139 1

# Another network too, and leaving the previous one is not a lost link.
at_uptime 36000
signal -50
rounds 3
: >"$t/run/wifi-left.wlan0"
put status "$(on_ap $other Elsewhere)"
rounds 3
signal -67
: >"$t/scans"
scan_at 36030 1
# A signal that comes and goes around the limit ends at one scan a minute.
k=1
for at in 36060 36090 36120 36150 36210 36270; do
	k=$((k + 1))
	signal -50
	rounds 2
	put signal FAIL
	rounds 2
	signal -67
	scan_at $at $k
done
signal -50
at_uptime 36300
rounds 3
at_uptime 36900
rounds 3
signal -67
await at_least scans . 8 || fail "no scan after a good link"
scan_at 36930 9
at_uptime 37100
rounds 3
: >"$t/scans"
: >"$t/run/wifi-left.wlan0"
rounds 3
[ ! -e "$t/run/wifi-left.wlan0" ] || fail "a link lost on another network is not seen"
scan_at 37130 1

# The near one accepts the board, then drops it: going there and coming back both count.
at_uptime 38000
put status "$(on_ap $far)"
rounds 3
turn 38100 $near
turn 38130 $far lost
scan_at 38160 1
turn 38170 $near
turn 38200 $far lost
scan_at 38320 1

# Failures of the gateway before a move are not those of the access point joined.
for n in 2 3; do
	put status "$(on_ap $far)"
	rounds 2
	on_ap $near >"$t/changed"
	: >"$t/asks"
	: >"$t/probes"
	put change $n
	: >"$t/silent"
	await at_least asks . 1 || fail "no attempt after a move"
	rm "$t/silent" "$t/change"
	[ "$(sed 1q "$t/asks")" = $((n + 3)) ] ||
		fail "joined again $(sed 1q "$t/asks") failures after $n before a move"
	rounds 2
done

# No scan while the network is being joined again.
put status "$(on_ap $far)"
rounds 1
at_uptime 40000
signal -70
rounds 4
n=$(count scans .)
at_uptime 40029
: >"$t/asks"
: >"$t/drops"
: >"$t/silent"
await at_least asks . 1 || fail "no attempt on a weak link"
rm "$t/silent" "$t/drops"
# The link lost by the attempt itself does not delay the search.
await test ! -e "$t/run/wifi-left.wlan0" || fail "a link lost by an attempt is not seen"
# Nor when it is told late.
at_uptime 40050
: >"$t/run/wifi-left.wlan0"
await test ! -e "$t/run/wifi-left.wlan0" || fail "a link lost late by an attempt is not seen"
scan_at 40059 $((n + 1))
lose 40060
scan_at 40659 1
# Lost more often than the delay, for more than an hour: the search still comes back.
for at in 40670 41270 41870 42470 43070 43670 44270; do
	lose $at
	lose $((at + 300))
	scan_at $((at + 589)) 1
done

[ "$(count log '02:00:00')$(count log Home)" = 00 ] || fail "an address or a name in the log"
cmp -s "$t/data/etc/wpa_supplicant.conf" "$t/saved" || fail "the saved networks were changed"
rm "$t/data/etc/wpa_supplicant.conf" "$t/saved"
[ "$(count log unexpected)" = 0 ] || fail "unexpected command"
stop_all
: >"$t/routes"
: >"$t/signal"
join COMPLETED Home
echo 0.1 >"$t/tick"

# With the real wifi-dhcp: a daemon that ends just after a renewal, then the network again.
reset
wifi start
await all_up || fail "start"
await at_least dhcp CONNECTED 1 || fail "network joined at start not told"
/bin/sleep 0.3
mkdir "$t/real"
sed "1s|.*|#!$(command -v "${shell%% *}") $args|" "$overlay/usr/libexec/melosik/wifi-dhcp" \
	>"$t/real/wifi-dhcp"
chmod +x "$t/real/wifi-dhcp"
stub "$t/usr/libexec/melosik/wifi-dhcp" <<'END'
#!/bin/sh
"$T/real/wifi-dhcp" "$@"
echo "$2" >>"$T/dhcp"
END
stub "$t/bin/start-stop-daemon" <<'END'
#!/bin/sh
case $* in
	*"-p $T/run/udhcpc.wlan0.pid -x /sbin/udhcpc"*) ;;
	*) echo "unexpected: start-stop-daemon $*" >>"$T/log"; exit 1 ;;
esac
pid=$(cat "$T/run/udhcpc.wlan0.pid" 2>/dev/null) || exit 1
[ "$(cat "/proc/$pid/comm" 2>/dev/null)" = udhcpc ] || exit 1
case $* in
	*"-s USR1") echo renew >>"$T/signals" ;;
	*" -t"*) ;;
	*) echo "unexpected: start-stop-daemon $*" >>"$T/log"; exit 1 ;;
esac
END
: >"$t/signals"
# The uptime stands still: the renewal stays recent however slow the host is.
echo "100.00 1.00" >"$t/proc/uptime"
echo Home >"$t/run/udhcpc.wlan0.network"
echo 100 >"$t/run/udhcpc.wlan0.renewed"
printf 'ssid=Home\nwpa_state=SCANNING\n' >"$t/status"
old=$(pid_of wpa_supplicant)
kill "$old"
await replaced wpa_supplicant "$old" || fail "daemon not started again"
"$t/usr/libexec/melosik/wifi-dhcp" wlan0 CONNECTED
[ "$(count signals renew)" = 1 ] || fail "no renewal after the end of the daemon"
printf 'ssid=Home\nwpa_state=COMPLETED\n' >"$t/status"
await at_least dhcp CONNECTED 3 || fail "network not told after the daemon restart"
[ "$(count signals renew)" = 1 ] || fail "renewal asked twice"
[ "$(count log unexpected)" = 0 ] || fail "unexpected call"
stop_all

# The configuration repair of S00data.
body=$(sed '/^case "\$1" in/,$d' "$overlay/etc/init.d/S00data")
conf=$t/data/etc/wpa_supplicant.conf
repair_conf() {
	: >"$t/log"
	$shell -c "$body
log() { echo \"\$*\" >>\"\$T/log\"; }
wifi_config" >>"$t/log" 2>&1
}
printf 'ctrl_interface=/run/wpa_supplicant\nupdate_config=1\n' >"$t/etc/wpa_supplicant.conf.default"
is_default() { cmp -s "$conf" "$t/etc/wpa_supplicant.conf.default"; }
mode() { stat -c %a "$1"; }
# $1: the case; the file must be replaced, and kept aside when $2 is not empty.
replaces() {
	repair_conf
	is_default || fail "$1: default not installed"
	[ "$(mode "$conf")" = 600 ] || fail "$1: mode"
	[ ! -e "$conf.new" ] || fail "$1: temporary file left"
}
keeps() {
	cp "$conf" "$t/before"
	repair_conf
	cmp -s "$conf" "$t/before" || fail "$1: file changed"
	[ ! -e "$conf.damaged" ] || fail "$1: file kept aside"
	[ ! -s "$t/log" ] || fail "$1: logged"
}

replaces absent
[ ! -e "$conf.damaged" ] || fail "absent: something kept aside"

printf 'ctrl_interface=/run/wpa_supplicant\nnetwork={\n\tssid="a"\n\tpsk="secret"\n}\n' >"$conf"
: >"$conf.tmp-4f2a"
keeps whole
[ ! -e "$conf.tmp-4f2a" ] || fail "temporary file of a save left"

printf 'ctrl_interface=/run/wpa_supplicant\nnetwork={\n\tpsk="sec' >"$conf"
keeps "cut after ctrl_interface"

: >"$conf"
replaces empty
[ ! -e "$conf.damaged" ] || fail "empty: kept aside"

printf 'network={\n\tpsk="secret"\n}\nctrl_int' >"$conf"
cp "$conf" "$t/before"
chmod 660 "$conf"
replaces "cut before ctrl_interface"
cmp -s "$conf.damaged" "$t/before" || fail "damaged file not kept"
[ "$(mode "$conf.damaged")" = 600 ] || fail "damaged file readable"
[ "$(count log 'no ctrl_interface')" = 1 ] || fail "repair not logged"
[ "$(count log secret)" = 0 ] || fail "password logged"

printf 'psk="other"' >"$conf"
replaces "damaged again"
cmp -s "$conf.damaged" "$t/before" || fail "first damaged file overwritten"

# /data full or read-only: nothing can be written, the file is left as it is.
stub "$t/bin/install" <<'END'
#!/bin/sh
exit 1
END
rm "$conf.damaged"
printf 'psk="secret"' >"$conf"
cp "$conf" "$t/before"
repair_conf
cmp -s "$conf" "$t/before" || fail "unwritable: file changed"
[ ! -e "$conf.damaged" ] || fail "unwritable: file moved"
[ "$(count log 'cannot write')" = 1 ] || fail "unwritable: not logged"
