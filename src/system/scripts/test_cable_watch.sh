#!/bin/sh
# Runs S40network and cable-watch against a fake /sys and stubbed programs.
# usage: test_cable_watch.sh [shell]; without a shell, under dash then under BusyBox's ash,
# which the board runs.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "cable-watch under $s"
		sh "$0" "$s" || exit 1
	done
	exit 0
fi
shell=$1

here=$(cd "$(dirname "$0")" && pwd)
overlay=$here/../board/pico-ultra-w/rootfs-overlay
t=$(mktemp -d)
cleanup() {
	# First: it would start the client again.
	kill -9 "$(cat "$t/run/cable-watch.eth0.pid" 2>/dev/null)" 2>/dev/null || true
	for f in "$t"/all/*; do
		[ ! -e "$f" ] || kill -9 "${f##*/}" 2>/dev/null || true
	done
	rm -rf "$t"
}
trap cleanup EXIT

fail() {
	echo "FAILED: $1" >&2
	for f in log calls etc/resolv.conf; do
		[ ! -e "$t/$f" ] || { echo "-- $f" >&2; tail -n 20 "$t/$f" >&2; }
	done
	exit 1
}

net=$t/sys/class/net/eth0
mkdir -p "$t/bin" "$t/names" "$t/all" "$t/run" "$t/etc/init.d" "$t/usr/libexec/melosik" \
	"$t/usr/share/udhcpc" "$net" \
	"$t/proc/sys/net/ipv4/conf/eth0"
# A new file: rewriting a program another process is starting fails with "Text file busy".
stub() {
	cat >"$1.new"
	chmod +x "$1.new"
	mv "$1.new" "$1"
}

ln -s /bin/sleep "$t/names/udhcpc"

# The tick of the watcher is shortened; any other long wait would fail the waits below.
stub "$t/bin/sleep" <<'END'
#!/bin/sh
case $1 in
	1)
		echo tick >>"$T/ticks"
		# A link that moves between every two looks.
		if [ -e "$T/bounce" ]; then
			read -r n <"$T/sys/class/net/eth0/carrier_changes"
			echo $((n + 2)) >"$T/sys/class/net/eth0/carrier_changes"
		fi
		set -- 0.05 ;;
	0.2) set -- 0.02 ;;
esac
exec /bin/sleep "$1"
END
stub "$t/bin/ip" <<'END'
#!/bin/sh
[ "$3" = lo ] || [ -d "$T/sys/class/net/$3" ]
END
stub "$t/bin/logger" <<'END'
#!/bin/sh
echo "$3" >>"$T/log"
END
stub "$t/bin/start-stop-daemon" <<'END'
#!/bin/sh
mode= pidfile= name= sig=TERM test_only= quiet=
while [ $# -gt 0 ]; do
	case $1 in
		-S | -K) mode=$1 ;;
		-q) quiet=1 ;;
		-b | -m) ;;
		-t) test_only=1 ;;
		-s) sig=$2; shift ;;
		-p) pidfile=$2; shift ;;
		-n) name=$2; shift ;;
		-x) name=${2##*/}; shift ;;
		--) shift; break ;;
	esac
	shift
done
pid=$(cat "$pidfile" 2>/dev/null)
alive=
if [ -n "$pid" ] && [ "$(cat "/proc/$pid/comm" 2>/dev/null)" = "$name" ] &&
	! grep -q '^State:.*Z' "/proc/$pid/status" 2>/dev/null; then
	alive=1
fi
if [ "$mode" = -S ]; then
	[ -z "$alive" ] || exit 1
	[ ! -e "$T/deaf" ] || trap '' TERM
	"$T/names/$name" 60 </dev/null >/dev/null 2>&1 &
	echo $! >"$pidfile"
	: >"$T/all/$!"
	# Last: a test that sees the line reads the pid file.
	echo "start $*" >>"$T/calls"
	exit 0
fi
[ -n "$alive" ] || exit 1
[ -n "$test_only" ] || kill -s "$sig" "$pid"
END
# Stands for BusyBox's script: it drops the DNS servers of the interface it is given.
stub "$t/usr/share/udhcpc/default.script" <<'END'
#!/bin/sh
sed -i "/# $interface\$/d" "$T/etc/resolv.conf"
# Last: a test that sees the line reads resolv.conf.
echo "$1 $interface" >>"$T/calls"
END
# Run by their first line, as on the board: the watcher is known by the name this gives.
args=
[ "$shell" = "${shell#* }" ] || args=${shell#* }
for f in etc/init.d/S40network usr/libexec/melosik/cable-watch; do
	sed "1s|.*|#!$(command -v "${shell%% *}") $args|" "$overlay/$f" >"$t/$f"
	chmod +x "$t/$f"
done

export T="$t" MELOSIK_ROOT="$t" PATH="$t/bin:$PATH"
network() { "$t/etc/init.d/S40network" "$1"; }
await() {
	i=0
	while ! "$@"; do
		[ $i -lt 100 ] || return 1
		/bin/sleep 0.05
		i=$((i + 1))
	done
}
count() { grep -c -- "$2" "$t/$1" 2>/dev/null || true; }
is() { [ "$(count "$1" "$2")" = "$3" ]; }
pid_of() { cat "$t/run/$1.pid" 2>/dev/null || true; }
dead() { [ ! -e "/proc/$1" ] || grep -q '^State:.*Z' "/proc/$1/status" 2>/dev/null; }
# Returns once the watcher has looked at the cable a few more times.
looked() {
	seen=$(($(count ticks .) + 3))
	await at_least_ticks "$seen" || fail "the watcher stopped looking"
}
at_least_ticks() { [ "$(count ticks .)" -ge "$1" ]; }
put() {
	echo "$2" >"$t/put"
	mv "$t/put" "$net/$1"
}
resolv() {
	printf 'nameserver 192.0.2.1 # eth0\nnameserver 198.51.100.1 # wlan0\n' >"$t/etc/resolv.conf"
}
wifi_dns_kept() {
	[ "$(cat "$t/etc/resolv.conf")" = 'nameserver 198.51.100.1 # wlan0' ] ||
		fail "the DNS servers are not those of the Wi-Fi alone"
}
reset() { : >"$t/calls"; : >"$t/log"; }
started='^start -f -S -i eth0$'
: >"$t/ticks"

reset
resolv
put carrier 0
put carrier_changes 1
network start
[ "$(cat "$t/proc/sys/net/ipv4/conf/eth0/ignore_routes_with_linkdown" 2>/dev/null)" = 1 ] ||
	fail "the route of a pulled cable is not set aside"
looked
is calls '^deconfig eth0$' 1 && is calls . 1 || fail "eth0 is not released at start, or a client is run without a cable"
[ ! -s "$t/log" ] || fail "something was logged without a cable"
reset

watcher=$(pid_of cable-watch.eth0)
network start
[ "$(pid_of cable-watch.eth0)" = "$watcher" ] || fail "a second start started a second watcher"

put carrier_changes 2
put carrier 1
await is calls "$started" 1 || fail "no request after the cable was plugged"
looked
is calls . 1 || fail "the client was started more than once"
is log . 1 || fail "plugging is not one line"
client=$(pid_of udhcpc.eth0)

resolv
put carrier 0
await is calls '^deconfig eth0$' 1 || fail "the address was not dropped when the cable was pulled"
put carrier_changes 3
looked
dead "$client" || fail "client alive without a cable"
wifi_dns_kept
is calls . 2 || fail "something else was run after the cable was pulled"
is log . 2 || fail "pulling is not one line"
is log 'cable out' 1 || fail "pulling not logged"

put carrier_changes 4
put carrier 1
await is calls "$started" 2 || fail "no request after the cable was plugged again"
looked
is log . 3 || fail "plugging again is not one line"

# Pulled and plugged back between two looks.
client=$(pid_of udhcpc.eth0)
reset
resolv
put carrier_changes 6
await is calls "$started" 1 || fail "no new request after the cable moved"
looked
dead "$client" || fail "old client alive after the cable moved"
is calls '^deconfig eth0$' 1 || fail "the old address was kept after the cable moved"
wifi_dns_kept
is log . 1 || fail "a moved cable is not one line"

# Interface taken down: carrier cannot be read.
reset
rm "$net/carrier"
await is calls '^deconfig eth0$' 1 || fail "address kept on an interface that is down"
put carrier 1
await is calls "$started" 1 || fail "no request once the interface is up again"

watcher=$(pid_of cable-watch.eth0)
client=$(pid_of udhcpc.eth0)
reset
network stop
dead "$watcher" || fail "watcher alive after stop"
await dead "$client" || fail "client alive after stop"
/bin/sleep 0.3
[ ! -s "$t/calls" ] || fail "something was run at stop or after it"

# Stopped, the cable pulled, started: nobody saw the link go.
put carrier 0
resolv
network start
await is calls '^deconfig eth0$' 1 || fail "the address left by a stop is kept without a cable"
wifi_dns_kept
looked
is calls . 1 || fail "something else was run at a start without a cable"

# A cable that does not stay: no request until it does.
reset
: >"$t/bounce"
looked
put carrier 1
looked
looked
[ ! -s "$t/calls" ] && [ ! -s "$t/log" ] || fail "a request on a link that keeps moving"
rm "$t/bounce"
await is calls "$started" 1 || fail "no request once the link stays"
looked
is calls . 1 || fail "the client was started more than once after a bouncing link"
network stop

# A client that ignores the signal.
reset
: >"$t/deaf"
network start
await is calls "$started" 1 || fail "no request at a start with a cable"
reset
client=$(pid_of udhcpc.eth0)
put carrier 0
await is calls '^deconfig eth0$' 1 || fail "address kept with a deaf client"
await dead "$client" || fail "deaf client alive"
rm "$t/deaf"

# A watcher killed leaves its client: the next one releases it.
put carrier 1
await is calls "$started" 1 || fail "no request after the deaf client"
client=$(pid_of udhcpc.eth0)
watcher=$(pid_of cable-watch.eth0)
kill -9 "$watcher"
await dead "$watcher" || fail "watcher not killed"
reset
network start
await is calls "$started" 1 || fail "no client from the next watcher"
dead "$client" || fail "client of the killed watcher alive"
is calls '^deconfig eth0$' 1 || fail "address of the killed watcher's client kept"
network stop

rm -r "$net"
reset
rm -f "$t/run/cable-watch.eth0.pid"
network start || true
/bin/sleep 0.3
[ ! -e "$t/run/cable-watch.eth0.pid" ] || fail "a watcher without an interface"
[ ! -s "$t/calls" ] && [ ! -s "$t/log" ] || fail "something was done without an interface"
for f in "$t"/all/*; do dead "${f##*/}" || fail "process ${f##*/} left"; done
