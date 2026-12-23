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

mkdir -p "$t/bin" "$t/run"
stub() {
	cat >"$t/bin/$1"
	chmod +x "$t/bin/$1"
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
		echo start >>"$T/events"
		: >"$T/client"
		;;
	-K*" -t") [ -e "$T/client" ] ;;
	-K*" -s USR1") [ -e "$T/client" ] && echo renew >>"$T/events" ;;
	-K*" -s KILL") echo kill >>"$T/events"; rm -f "$T/client" ;;
	-K*/udhcpc) echo stop >>"$T/events"; [ -e "$T/stuck" ] || rm -f "$T/client" ;;
	*) echo "unexpected: $args" >>"$T/events"; exit 1 ;;
esac
END
stub wpa_cli <<'END'
#!/bin/sh
[ "$*" = "-i wlan0 status" ] || { echo "unexpected: wpa_cli $*" >>"$T/events"; exit 1; }
[ ! -e "$T/no-daemon" ] || exit 255
printf '%s\n' "bssid=02:00:00:00:00:01" "ssid=$(cat "$T/ssid")" "id=0" "wpa_state=COMPLETED"
END
stub logger <<'END'
#!/bin/sh
echo "$*" >>"$T/log"
END
stub sleep <<'END'
#!/bin/sh
echo pause >>"$T/pauses"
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
	$shell "$script" wlan0 "$1" || fail "$1 failed"
}
on() { printf '%s' "$1" >"$t/ssid"; }

event start
expect "the client starts at boot" start
on Home
event CONNECTED
expect "the first network starts it again" stop start
event DISCONNECTED
expect "a lost link leaves it alone"
event CONNECTED
expect "the same network renews the address" renew
on Cabin
event CONNECTED
expect "another network asks for a new address" stop start
event CONNECTED
expect "the new network is the one remembered" renew
event CTRL-EVENT-CHANNEL-SWITCH
expect "another event does nothing"

# As wpa_cli escapes a name with a quote, a backslash, a line end and a byte that is not UTF-8.
on '$(touch $T/run/x) `id` \" \\ \n \xff *'
event CONNECTED
expect "a hostile name is another network" stop start
event CONNECTED
expect "a hostile name is recognised" renew
[ ! -e "$t/run/x" ] || fail "a name was run"
on '$(touch $T/run/x) `id` \" \\ \n \xff **'
event CONNECTED
expect "a name is not a pattern" stop start
if grep -q -e touch -e Home -e Cabin "$t/log"; then fail "a name is in the log"; fi

rm -f "$t/client"
event CONNECTED
expect "a client that has died is started" stop start
: >"$t/no-daemon"
event CONNECTED
expect "an unknown name asks for a new address" stop start
rm "$t/no-daemon"
event CONNECTED
expect "and is not remembered" stop start

: >"$t/stuck"
on Home
event CONNECTED
expect "a client that does not end is killed" stop kill start
[ "$(grep -c pause "$t/pauses")" = 25 ] || fail "the wait is not bounded to 5 s"
