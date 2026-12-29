#!/bin/sh
# Runs the script that wpa_cli calls on a Wi-Fi event, with wpa_cli and start-stop-daemon
# stubbed: the DHCP client is a file that says whether it runs.
# usage: test_wifi_dhcp.sh [shell]; without a shell, under dash then under BusyBox's ash, which
# the board runs.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "wifi-dhcp under $s"
		sh "$0" "$s" || exit 1
	done
	exit 0
fi
shell=$1

here=$(cd "$(dirname "$0")" && pwd)
# WIFI_DHCP: another copy of the script to test.
script=${WIFI_DHCP:-$here/../board/pico-ultra-w/rootfs-overlay/usr/libexec/melosik/wifi-dhcp}
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT

fail() {
	echo "FAILED: $1" >&2
	cat "$t/events" >&2
	exit 1
}

mkdir -p "$t/bin" "$t/run" "$t/proc"
# A new file: rewriting a program another process is starting fails with "Text file busy".
stub() {
	cat >"$t/bin/$1.new"
	chmod +x "$t/bin/$1.new"
	mv "$t/bin/$1.new" "$t/bin/$1"
}

# Same answers as BusyBox: -K fails when nothing matches, -S when the client already runs.
stub start-stop-daemon <<'END'
#!/bin/sh
args=$*
case $args in
	*"-p $T/run/udhcpc.wlan0.pid -x /sbin/udhcpc"*) ;;
	*) echo "unexpected: $args" >>"$T/events"; exit 1 ;;
esac
case $args in
	-S*"-- -f -S -i wlan0")
		[ ! -e "$T/client" ] || { echo "already running" >>"$T/events"; exit 1; }
		[ ! -e "$T/slow" ] || /bin/sleep 0.3
		echo start >>"$T/events"
		# udhcpc removes the address of the interface when it starts.
		rm -f "$T/address"
		[ ! -e "$T/late" ] || exit 0
		: >"$T/client"
		# Lives until released; `lingered` also appears if it gives up first, after 30 s.
		[ ! -e "$T/lingers" ] || (
			i=0
			while [ ! -e "$T/release" ] && [ $i -lt 600 ]; do /bin/sleep 0.05; i=$((i + 1)); done
			: >"$T/lingered"
		) >/dev/null 2>&1 &
		;;
	-K*" -t") [ -e "$T/client" ] ;;
	-K*" -s USR1")
		[ -e "$T/client" ] || exit 1
		[ ! -e "$T/slow" ] || /bin/sleep 0.3
		echo renew >>"$T/events"
		;;
	-K*" -s KILL") echo kill >>"$T/events"; [ -e "$T/gone-after" ] || rm -f "$T/client" ;;
	-K*/udhcpc) echo stop >>"$T/events"; [ -e "$T/stuck" ] || rm -f "$T/client" ;;
	*) echo "unexpected: $args" >>"$T/events"; exit 1 ;;
esac
END
stub wpa_cli <<'END'
#!/bin/sh
[ "$*" = "-i wlan0 status" ] || { echo "unexpected: wpa_cli $*" >>"$T/events"; exit 1; }
[ ! -e "$T/no-daemon" ] || exit 255
: >"$T/asked"
while [ -e "$T/hangs" ]; do /bin/sleep 0.05; done
printf '%s\n' "bssid=02:00:00:00:00:01" "ssid=$(cat "$T/ssid")" "id=0" "wpa_state=COMPLETED"
END
stub ip <<'END'
#!/bin/sh
[ "$*" = "-4 addr show dev wlan0" ] || { echo "unexpected: ip $*" >>"$T/events"; exit 1; }
[ -e "$T/address" ] || exit 0
echo "3: wlan0: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500 qdisc mq qlen 1000"
echo "    inet 192.0.2.5/24 brd 192.0.2.255 scope global wlan0"
END
stub logger <<'END'
#!/bin/sh
echo "$*" >>"$T/log"
END
stub sleep <<'END'
#!/bin/sh
echo pause >>"$T/pauses"
if [ -e "$T/late" ] && [ "$(grep -c pause "$T/pauses")" = "$(cat "$T/late")" ]; then
	: >"$T/client"
fi
[ -e "$T/gone-after" ] || exit 0
[ "$(grep -c pause "$T/pauses")" -lt "$(cat "$T/gone-after")" ] || rm -f "$T/client"
END
PATH=$t/bin:$PATH
T=$t
MELOSIK_ROOT=$t
export PATH T MELOSIK_ROOT

# expect <case> <events...>: what the last event did to the client.
expect() {
	name=$1
	shift
	[ "$(tr '\n' ' ' <"$t/events")" = "${*:+$* }" ] || fail "$name: expected '$*'"
	echo "ok: $name"
}
event() {
	: >"$t/events"
	: >"$t/pauses"
	cat "$t/log" >>"$t/logs" 2>/dev/null || true
	: >"$t/log"
	$shell "$script" wlan0 "$1" || fail "$1 failed"
}
# Runs two events at once: the second one comes while the first one waits for wpa_cli.
twice() {
	: >"$t/events"
	rm -f "$t/asked"
	: >"$t/slow"
	: >"$t/hangs"
	$shell "$script" wlan0 CONNECTED &
	first=$!
	while [ ! -e "$t/asked" ]; do /bin/sleep 0.05; done
	$shell "$script" wlan0 CONNECTED &
	second=$!
	/bin/sleep 0.3
	rm "$t/hangs"
	wait "$first" || fail "first run failed"
	wait "$second" || fail "second run failed"
	rm "$t/slow"
}
on() { printf '%s' "$1" >"$t/ssid"; }
up=100
# later <seconds>
later() {
	up=$((up + $1))
	echo "$up.57 12.34" >"$t/proc/uptime"
}
# logged <case> <message>: the only one of the last event.
logged() {
	[ "$(cat "$t/log")" = "-t melosik-wifi $2" ] || { cat "$t/log" >&2; fail "log: $1"; }
	echo "ok: log: $1"
}
pauses() { [ "$(grep -c pause "$t/pauses")" = "$1" ] || fail "not $1 pauses"; }
later 0

event start
expect "the client starts at boot" start
[ ! -e "$t/run/wifi-left.wlan0" ] || fail "a lost link told at boot"
on Home
event CONNECTED
expect "the first network starts it again" stop start
logged "the first network" "asking for an address"
event DISCONNECTED
expect "a lost link leaves it alone"
[ -e "$t/run/wifi-left.wlan0" ] || fail "the supervisor is not told of a lost link"
later 15
event CONNECTED
expect "the same network renews the address" renew
[ ! -s "$t/log" ] || fail "a renewal is logged"
later 14
event CONNECTED
expect "a second drop does not disturb the renewal"
later 1
event CONNECTED
expect "a later one renews again" renew
on Cabin
event CONNECTED
expect "another network does not wait" stop start
logged "another network" "another network, asking for an address"
later 15
event CONNECTED
expect "the new network is the one remembered" renew
renewed=$t/run/udhcpc.wlan0.renewed
[ -e "$renewed" ] || fail "no renewal to forget"
rm -f "$t/client"
event start
# Before the next event, which removes the file too.
[ ! -e "$renewed" ] || fail "a restart of Wi-Fi forgets the last renewal"
event CONNECTED
expect "a restart of Wi-Fi forgets the network" stop start
later 15
event CONNECTED
expect "and the next drop renews" renew
event CTRL-EVENT-CHANNEL-SWITCH
expect "another event does nothing"

# The board may have its address before anyone tells the network it has joined.
restart() {
	rm -f "$t/client"
	event start
	expect "Wi-Fi starts again" start
	: >"$t/address"
}
restart
on Home
event CONNECTED
expect "a network told after its address keeps the client" renew
[ ! -s "$t/log" ] || fail "a renewal is logged"
event CONNECTED
expect "the same network told twice renews once"
later 15
event CONNECTED
expect "the first change of access point keeps the client" renew
on Cabin
event CONNECTED
expect "a network left after the first one was told" stop start
restart
rm "$t/client"
event CONNECTED
expect "a client that has died before the network was told is started" stop start
restart
: >"$t/no-daemon"
event CONNECTED
expect "an address of an unknown network is not kept" stop start
rm "$t/no-daemon"
on Home
event CONNECTED
expect "a client without an address asks at once" stop start
logged "a client without an address" "asking for an address"

# As wpa_cli escapes a name with a quote, a backslash, a line end and a byte that is not UTF-8.
on '$(touch $T/run/x) `id` \" \\ \n \xff *'
event CONNECTED
expect "a hostile name is another network" stop start
later 15
event CONNECTED
expect "a hostile name is recognised" renew
[ ! -e "$t/run/x" ] || fail "a name was run"
on '$(touch $T/run/x) `id` \" \\ \n \xff **'
event CONNECTED
expect "a name is not a pattern" stop start
if grep -q -e touch -e Home -e Cabin "$t/log" "$t/logs"; then fail "a name is in the log"; fi

rm -f "$t/client"
event CONNECTED
expect "a client that has died is started" stop start
logged "a client that has died" "asking for an address"
later 15
event CONNECTED
expect "it is renewed" renew
rm -f "$t/client"
event CONNECTED
expect "a client that has died during a renewal is started" stop start
: >"$t/no-daemon"
event CONNECTED
expect "an unknown name asks for a new address" stop start
logged "an unknown name" "asking for an address"
rm "$t/no-daemon"
event CONNECTED
expect "and is not remembered" stop start

: >"$t/stuck"
on Home
event CONNECTED
expect "a client that does not end is killed" stop kill start
pauses 26
echo 28 >"$t/gone-after"
on Cabin
event CONNECTED
expect "a client slow to die is waited for" stop kill start
pauses 28
echo 99 >"$t/gone-after"
on Home
event CONNECTED
expect "a client that does not die is not waited for" stop kill "already running"
pauses 30
rm "$t/gone-after" "$t/stuck"
event CONNECTED
expect "and the next event tries again" stop start
event CONNECTED
expect "a client just started is not disturbed"

later 15
twice
expect "two events at once renew once" renew
rm -f "$t/client"
twice
expect "two events at once start one client" stop start
on Cabin
twice
expect "two events at once change network once" stop start

# start-stop-daemon returns before the client has its pid file.
echo 2 >"$t/late"
on Home
event CONNECTED
expect "a client slow to appear" stop start
pauses 2
event CONNECTED
expect "a client slow to appear is not started twice"
echo 99 >"$t/late"
on Cabin
event CONNECTED
expect "a client that does not appear" stop start
pauses 10
rm "$t/late"

# The client lives on: it must not keep the lock.
: >"$t/lingers"
on Home
event CONNECTED
rm "$t/lingers"
event CONNECTED
[ ! -e "$t/lingered" ] || fail "an event waited for the client to end"
: >"$t/release"
while [ ! -e "$t/lingered" ]; do /bin/sleep 0.05; done
echo "ok: an event after a start does not wait"

rm -f "$t/asked"
: >"$t/hangs"
$shell "$script" wlan0 CONNECTED &
first=$!
while [ ! -e "$t/asked" ]; do /bin/sleep 0.05; done
kill -9 "$first"
wait "$first" || true
flock -n "$t/run/udhcpc.wlan0.lock" true || fail "a killed run keeps the lock"
rm "$t/hangs"
echo "ok: a killed run frees the lock"
