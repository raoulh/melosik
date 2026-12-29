#!/bin/sh
# Runs the clock command with S49ntp, ntp-rtc and the zone repair of S00data. ntpd is a script
# that runs the hook when told; date and hwclock only write down what they are asked.
# usage: test_clock.sh [shell]; without a shell, under dash then under BusyBox's ash, which the
# board runs. BusyBox's ash also gets the BusyBox tools.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "clock under $s"
		sh "$0" "$s" || exit 1
	done
	exit 0
fi
shell=$1

here=$(cd "$(dirname "$0")" && pwd)
overlay=$here/../board/pico-ultra-w/rootfs-overlay
t=$(mktemp -d)
etc=$t/data/etc
zones=$t/usr/share/zoneinfo
ntpd_pid() { cat "$t/run/ntpd.pid" 2>/dev/null; }
finish() {
	p=$(ntpd_pid) && kill -9 "$p" 2>/dev/null
	rm -rf "$t"
}
trap finish EXIT

fail() {
	echo "FAILED: $1" >&2
	cat "$t/events" "$t/out" "$t/err" >&2 2>/dev/null
	exit 1
}
ok() { echo "ok: $1"; }

mkdir -p "$t/bin" "$t/bb" "$t/run" "$t/sbin" "$t/etc/init.d" "$etc" "$zones/Europe" "$zones/Etc" \
	"$zones/America/Argentina" "$zones/posix"
# A new file: rewriting a program another process is starting fails with "Text file busy".
stub() {
	cat >"$t/$1.new"
	chmod +x "$t/$1.new"
	mv "$t/$1.new" "$t/$1"
}

for z in Europe/Paris Etc/UTC Etc/GMT+1 Etc/GMT-14 America/Argentina/Buenos_Aires posix/Rome; do
	printf 'TZif2\000\000%s' "$z" >"$zones/$z"
done
ln -s ../posix/Rome "$zones/Europe/Rome"
ln -s /proc "$t/proc"
printf '# zones\nFR\t+4852+00220\tEurope/Paris\n' >"$zones/zone.tab"
printf 'TZ' >"$zones/short"
printf 'TZif2' >"$zones/a.b"

# ntpd's child is the hook, whose $PPID says which ntpd runs it.
stub ntpd <<END
#!/bin/sh
while [ -d "$t" ]; do
	if [ -e "$t/event" ]; then
		$shell "$overlay/usr/libexec/melosik/ntp-rtc" "\$(cat "$t/event")"
		rm -f "$t/event"
	fi
	/bin/sleep 0.05
done
END
# Same answers as BusyBox: -K fails when nothing matches, -S when ntpd already runs. The pid file is
# there when -S returns, but the process may not be named ntpd yet: $T/late holds it back.
stub bin/start-stop-daemon <<'END'
#!/bin/sh
args=$*
p=$(cat "$T/run/ntpd.pid" 2>/dev/null)
alive() {
	[ -n "$p" ] && [ "$(cat "/proc/$p/comm" 2>/dev/null)" = ntpd ] &&
		! grep -q '^State:.Z' "/proc/$p/status" 2>/dev/null
}
case $args in
	"-S -q -b -m -p $T/run/ntpd.pid -x /usr/sbin/ntpd -- -n -S /usr/libexec/melosik/ntp-rtc -p pool.ntp.org")
		alive && exit 1
		echo start >>"$T/events"
		(
			[ ! -e "$T/absent" ] || exit 1
			[ ! -e "$T/stuck" ] || trap '' TERM
			while [ -e "$T/late" ]; do /bin/sleep 0.05; done
			exec "$T/ntpd"
		) >/dev/null 2>&1 </dev/null &
		echo $! >"$T/run/ntpd.pid"
		echo $! >"$T/launched"
		;;
	"-K -q -p $T/run/ntpd.pid -x /usr/sbin/ntpd -t") alive ;;
	"-K -q -p $T/run/ntpd.pid -x /usr/sbin/ntpd")
		alive || exit 1
		echo stop >>"$T/events"
		kill "$p"
		;;
	"-K -q -p $T/run/ntpd.pid -x /usr/sbin/ntpd -s KILL")
		alive || exit 1
		echo kill >>"$T/events"
		[ -e "$T/undead" ] || kill -9 "$p"
		;;
	*) echo "unexpected: $args" >>"$T/events"; exit 1 ;;
esac
END
stub etc/init.d/S49ntp <<END
#!/bin/sh
exec $shell "$overlay/etc/init.d/S49ntp" "\$@"
END
stub bin/date <<'END'
#!/bin/sh
echo "date $*" >>"$T/events"
echo "Thu Jan  1 00:00:00 UTC 1970"
[ ! -e "$T/date-fails" ] || { echo "date: can't set date" >&2; exit 1; }
END
stub sbin/hwclock <<'END'
#!/bin/sh
echo "hwclock $*" >>"$T/events"
[ ! -e "$T/rtc-fails" ] || { echo "hwclock: can't open '/dev/misc/rtc'" >&2; exit 1; }
[ -e "$T/rtc-hangs" ] || exit 0
/bin/sleep 20
: >"$T/lingered"
END
# Slow to end, as with a syslogd that does not read: nobody may wait for it.
stub bin/logger <<'END'
#!/bin/sh
echo "$*" >>"$T/logged"
while [ -e "$T/log-hangs" ]; do /bin/sleep 0.05; done
END
# $T/late may hold the number of the pause that ends with ntpd up.
stub bin/sleep <<'END'
#!/bin/sh
echo pause >>"$T/pauses"
if [ "$(cat "$T/late" 2>/dev/null)" = "$(grep -c . "$T/pauses")" ]; then
	/bin/rm "$T/late"
	comm=/proc/$(cat "$T/launched")/comm
	while [ -e "$comm" ] && [ "$(cat "$comm")" != ntpd ]; do /bin/sleep 0.05; done
fi
exec /bin/sleep "$@"
END
# The tools that touch the files. A power cut is the end of the caller before the call number
# $T/cut. The call written in $T/refuse fails.
for s in ln mv rm sync; do
	stub bin/$s <<'END'
#!/bin/sh
tool=${0##*/}
echo "$tool" >>"$T/calls"
[ "$tool" != sync ] || echo "$*" >>"$T/syncs"
if [ "$tool $*" = "$(cat "$T/refuse" 2>/dev/null)" ]; then
	echo "$tool: I/O error" >&2
	exit 1
fi
if [ -e "$T/cut" ] && [ "$(grep -c . "$T/calls")" = "$(cat "$T/cut")" ]; then
	: >"$T/was-cut"
	kill -9 "$PPID"
	exit 1
fi
PATH=${PATH#*:}
exec "$tool" "$@"
END
done
case $shell in
	busybox*)
		for s in cat flock head ln mkdir mv readlink rm sync timeout touch; do
			ln -s "$(command -v busybox)" "$t/bb/$s"
		done
		;;
esac
path=$PATH
T=$t
MELOSIK_ROOT=$t
export T MELOSIK_ROOT

# Runs a command of the board with the stubs; its exit code goes to $rc.
board() {
	: >"$t/events"
	: >"$t/pauses"
	: >"$t/calls"
	rc=0
	PATH=$t/bin:$t/bb:$path "$@" >"$t/out" 2>"$t/err" || rc=$?
}
clock() { board $shell "$overlay/usr/libexec/melosik/clock" "$@"; }
ntp() { board "$t/etc/init.d/S49ntp" "$1"; }
passes() {
	name=$1
	shift
	clock "$@"
	[ $rc = 0 ] && [ ! -s "$t/err" ] && [ ! -s "$t/out" ] || fail "$name: code $rc"
	ok "$name"
}
events() { [ "$(tr '\n' ' ' <"$t/events")" = "${*:+$* }" ] || fail "events are not '$*'"; }
calls() { [ "$(tr '\n' ' ' <"$t/calls")" = "$* " ] || fail "calls are not '$*'"; }
# Everything a call can change, but the lock.
state() {
	ls "$etc"
	ls -l --time-style=full-iso "$etc/localtime" "$etc/timezone"
	cat "$etc/timezone"
	ls "$t/run"
	ntpd_pid || true
}
# refused <case> <words of the message> <arguments...>
refused() {
	name=$1
	words=$2
	shift 2
	: >"$t/run/clock.lock"
	state >"$t/before"
	clock "$@"
	state >"$t/after"
	[ $rc != 0 ] || fail "$name: accepted"
	[ ! -s "$t/out" ] || fail "$name: text on stdout"
	[ "$(wc -l <"$t/err")" = 1 ] || fail "$name: not one line on stderr"
	grep -q "^clock: .*$words" "$t/err" || fail "$name: message"
	cmp -s "$t/before" "$t/after" || { diff "$t/before" "$t/after" >&2 || true; fail "$name: something changed"; }
	ok "refused: $name"
}
# status_is <case> <zone> <on|off> <yes|no>
status_is() {
	clock status
	[ $rc = 0 ] && [ ! -s "$t/err" ] || fail "$1: status fails"
	[ "$(cat "$t/out")" = "zone=$2
network_time=$3
synced=$4" ] || fail "$1: status"
	ok "status: $1"
}
zone_is() {
	[ "$(readlink "$etc/localtime")" = "$zones/$1" ] || fail "localtime is not $1"
	[ "$(cat "$etc/timezone")" = "$1" ] || fail "timezone is not $1"
	[ "$(ls "$etc")" = "$(printf 'localtime\ntimezone')" ] || fail "a file is left in /data/etc"
}
leads_to_a_zone() { [ -L "$etc/localtime" ] && [ "$(head -c 4 "$etc/localtime")" = TZif ]; }
# Waits for the shell condition $1, 10 s at most.
await() {
	n=0
	while ! eval "$1"; do
		[ $n -lt 200 ] || fail "never: $1"
		n=$((n + 1))
		/bin/sleep 0.05
	done
}
ntp_event() {
	: >"$t/events"
	echo "$1" >"$t/event.new"
	mv "$t/event.new" "$t/event"
	await '[ ! -e "$t/event" ]'
}

# The zone repair of S00data, at boot.
body=$(sed '/^case "\$1" in/,$d' "$overlay/etc/init.d/S00data")
boot() {
	: >"$t/log"
	board $shell -c "$body
log() { echo \"\$*\" >>\"\$T/log\"; }
zone_config"
}
booted() {
	boot
	[ $rc = 0 ] && [ ! -s "$t/err" ] || fail "$1: S00data fails"
	ok "boot: $1"
}
booted "a new board"
zone_is Etc/UTC
[ ! -s "$t/log" ] || fail "a new board is logged"
status_is "a new board" Etc/UTC on no

passes "a zone" zone Europe/Paris
zone_is Europe/Paris
calls rm ln sync mv mv sync
status_is "the zone" Europe/Paris on no
for z in Etc/GMT+1 Etc/GMT-14 America/Argentina/Buenos_Aires Europe/Rome Europe/Paris Europe/Paris; do
	passes "zone $z" zone "$z"
	zone_is "$z"
done
booted "a good zone is kept"
zone_is Europe/Paris
[ ! -s "$t/log" ] || fail "a good zone is logged"

refused "a name that leaves the folder" "bad zone name" zone ../../etc/passwd
refused "an absolute name" "bad zone name" zone /etc/passwd
refused "an empty name" "bad zone name" zone ""
refused "a dot in a name" "bad zone name" zone a.b
refused "a name with a space" "bad zone name" zone "Europe/Paris Etc/UTC"
refused "a name with a line end" "bad zone name" zone "Europe/Paris
"
refused "a name with a shell command" "bad zone name" zone 'Europe/$(id)'
refused "a slash at the end" "bad zone name" zone Europe/
refused "two slashes" "bad zone name" zone Europe//Paris
refused "a folder" "unknown zone" zone Europe
refused "a zone that does not exist" "unknown zone" zone Europe/Atlantis
refused "a file that is no zone" "bad zone name" zone zone.tab
mv "$zones/zone.tab" "$zones/zonetab"
refused "a file that is no zone, under a good name" "unknown zone" zone zonetab
refused "a file shorter than the mark of a zone" "unknown zone" zone short
refused "no verb" usage
refused "an unknown verb" usage date
refused "no zone" usage zone
refused "two zones" usage zone Europe/Paris Etc/UTC
refused "status with a value" usage status all
refused "network without a value" usage network
refused "another value for network" "on or off" network maybe
refused "set without a value" usage set

chmod 555 "$etc"
refused "a zone, /data read-only" "cannot write" zone Etc/UTC
refused "network off, /data read-only" "cannot write" network off
chmod 755 "$etc"

for f in localtime timezone; do
	echo "mv -fT $etc/$f.new $etc/$f" >"$t/refuse"
	clock zone Etc/GMT+1
	rm "$t/refuse"
	[ $rc != 0 ] && [ "$(cat "$t/err")" = "clock: cannot write in $etc" ] || fail "$f cannot be moved: accepted"
	zone_is Europe/Paris
	ok "refused: $f cannot be moved"
done

# A power cut before each call that touches the files, from either side.
cuts=0
halves=0
while :; do
	passes "the zone before cut $((cuts + 1))" zone Europe/Paris
	echo $((cuts + 1)) >"$t/cut"
	rm -f "$t/was-cut"
	clock zone Etc/GMT+1
	rm "$t/cut"
	[ -e "$t/was-cut" ] || break
	cuts=$((cuts + 1))
	leads_to_a_zone || fail "cut $cuts: no zone"
	[ -s "$etc/timezone" ] || fail "cut $cuts: empty timezone"
	z=$(readlink "$etc/localtime")
	z=${z#"$zones/"}
	[ "$z" = "$(cat "$etc/timezone")" ] || halves=$((halves + 1))
	status_is "after cut $cuts" "$z" on no
	cp -a "$etc" "$t/etc-cut"
	passes "the next call after cut $cuts" zone Etc/GMT+1
	zone_is Etc/GMT+1
	rm -r "$etc"
	mv "$t/etc-cut" "$etc"
	booted "after cut $cuts"
	zone_is "$z"
done
[ $cuts = 6 ] && [ $halves = 1 ] || fail "$cuts cuts, $halves between the two files"
[ $rc = 0 ] || fail "the call without a cut fails"

# An update removed the zone.
ln -sfn "$zones/Europe/Gone" "$etc/localtime"
echo Europe/Gone >"$etc/timezone"
clock status
[ $rc != 0 ] && [ "$(wc -l <"$t/err")" = 1 ] && [ ! -s "$t/out" ] || fail "status of a missing zone"
booted "a link to a missing zone"
zone_is Etc/UTC
grep -q "unknown zone $zones/Europe/Gone" "$t/log" || fail "a missing zone is not logged"
rm "$etc/localtime"
echo Europe/Paris >"$etc/timezone"
booted "a missing link"
zone_is Etc/UTC
rm "$etc/timezone"
booted "a missing timezone"
zone_is Etc/UTC
: >"$etc/timezone"
booted "an empty timezone"
zone_is Etc/UTC
ln -sfn "$zones/Europe/Paris" "$etc/localtime"
for name in missing '' Etc/UTC; do
	printf '%s' "$name" >"$etc/timezone"
	[ "$name" != missing ] || rm "$etc/timezone"
	booted "a link to Paris, timezone '$name'"
	zone_is Europe/Paris
	[ ! -s "$t/log" ] || fail "a good zone is logged"
done
cuts=0
while :; do
	ln -sfn "$zones/Europe/Gone" "$etc/localtime"
	echo Europe/Gone >"$etc/timezone"
	echo $((cuts + 1)) >"$t/cut"
	rm -f "$t/was-cut"
	boot
	rm "$t/cut"
	[ -e "$t/was-cut" ] || break
	cuts=$((cuts + 1))
	booted "after cut $cuts of the repair"
	zone_is Etc/UTC
done
[ $cuts = 5 ] || fail "$cuts cuts of the repair"

passes "the zone for what follows" zone Europe/Paris
ntp start
[ $rc = 0 ] || fail "the service does not start"
events start
status_is "ntpd without an answer" Europe/Paris on no
ntp_event periodic
status_is "a periodic event" Europe/Paris on no
ntp_event step
events "hwclock -w -u"
status_is "the clock is set" Europe/Paris on yes
ntp start
events
[ $rc = 0 ] || fail "a second start fails"
status_is "a second start keeps the mark" Europe/Paris on yes
passes "network on, already on" network on
events
status_is "network on, already on" Europe/Paris on yes
ntp_event unsync
events
status_is "the servers are lost" Europe/Paris on no
ntp_event stratum
events "hwclock -w -u"
status_is "the servers are back" Europe/Paris on yes
refused "set while network time is on" "network time is on" set 1800000000
events

first=$(ntpd_pid)
kill -9 "$first"
await '[ ! -d /proc/$first ]'
status_is "ntpd has died" Europe/Paris on no
/bin/sleep 60 &
other=$!
echo $other >"$t/run/ntpd.pid"
echo $other >"$t/run/ntp-synced"
status_is "another program has the number of ntpd" Europe/Paris on no
ntp start
events start
[ ! -e "$t/run/ntp-synced" ] || fail "a start keeps the mark of the ntpd before"
status_is "ntpd starts again" Europe/Paris on no
echo $other >"$t/run/ntp-synced"
status_is "a late hook of the ntpd before" Europe/Paris on no
kill $other
wait $other || true
ntp_event step
status_is "ntpd has set the clock again" Europe/Paris on yes
: >"$etc/ntp-disabled"
status_is "network time off with ntpd still there" Europe/Paris off no
rm "$etc/ntp-disabled"

passes "network off" network off
events stop
calls sync rm
[ -e "$etc/ntp-disabled" ] || fail "no flag"
status_is "network off" Europe/Paris off no
passes "network off twice" network off
events
ntp start
[ $rc = 0 ] || fail "a start while off fails"
events
status_is "a start while off" Europe/Paris off no
ntp stop
[ $rc = 0 ] || fail "a stop while stopped fails"

passes "set" set 1800000000
flock -n "$t/run/clock.lock" true || fail "set leaves the lock taken"
events "date -u -s @1800000000" "hwclock -w -u"
passes "the first time" set 1577836800
passes "the last time" set 4102444799
[ ! -e "$t/logged" ] || fail "a good set is logged"
refused "a time too early" "outside" set 1577836799
refused "a time too late" "outside" set 4102444800
refused "a huge time" "bad time" set 99999999999999999999
refused "letters" "bad time" set 18000x0000
refused "a negative time" "bad time" set -1800000000
refused "a time with a sign" "bad time" set +1800000000
refused "a fraction" "bad time" set 1800000000.5
refused "an empty time" "bad time" set ""
refused "a date" "bad time" set "2027-01-15 08:00:00"
refused "a time with a line end" "bad time" set "1800000000
"
refused "a leading zero" "bad time" set 01800000000
refused "a leading zero, ten digits" "bad time" set 0180000000
events
: >"$t/date-fails"
refused "a clock that cannot be set" "cannot set the clock" set 1800000000
events "date -u -s @1800000000"
rm "$t/date-fails"
for s in fails hangs; do
	: >"$t/rtc-$s"
	: >"$t/log-hangs"
	clock set 1800000000
	[ $rc = 0 ] || fail "an RTC that $s: code $rc"
	[ "$(cat "$t/err")" = "clock: set, but not the RTC" ] || fail "an RTC that $s: message"
	events "date -u -s @1800000000" "hwclock -w -u"
	[ ! -e "$t/lingered" ] || fail "an RTC that $s: waited for"
	rm "$t/rtc-$s"
	# The logger, in the background, may not have closed its copy of the lock yet.
	await 'flock -n "$t/run/clock.lock" true'
	await '[ -s "$t/logged" ]'
	[ "$(cat "$t/logged")" = "-t melosik-clock -- set, but not the RTC" ] ||
		fail "an RTC that $s: log"
	rm "$t/logged" "$t/log-hangs"
	ok "an RTC that $s"
done

# What the start launched is gone, and would not come up as ntpd.
nothing_launched() {
	rm -f "$t/late"
	await '[ ! -d "/proc/$(cat "$t/launched")" ]'
}
: >"$t/absent"
refused "an ntpd that does not appear" "does not start" network on
events start
[ "$(grep -c pause "$t/pauses")" = 5 ] || fail "not 5 pauses for the start"
calls rm sync rm rm rm sync
rm "$t/absent"
: >"$t/late"
refused "an ntpd that would appear too late" "does not start" network on
nothing_launched
status_is "after an ntpd too late" Europe/Paris off no
rm "$etc/ntp-disabled"
: >"$t/late"
refused "the same with network time on" "does not start" network on
nothing_launched
status_is "after the same with network time on" Europe/Paris on no
passes "network off, nothing to stop" network off
echo 2 >"$t/late"
passes "an ntpd slow to appear" network on
calls rm sync rm
[ ! -e "$t/late" ] || fail "this ntpd was not slow"
status_is "network on" Europe/Paris on no
flock -n "$t/run/clock.lock" true || fail "ntpd holds the lock"
passes "network off at once" network off
events stop

: >"$t/stuck"
passes "network on, for an ntpd in a name lookup" network on
passes "an ntpd that does not end is killed" network off
events stop kill
: >"$t/undead"
passes "network on again" network on
ntp_event step
refused "an ntpd that does not die" "does not stop" network off
# With the 5 pauses of the lock, 3.4 s.
[ "$(grep -c pause "$t/pauses")" = 12 ] || fail "not 12 pauses"
calls sync rm sync
status_is "an ntpd that does not die" Europe/Paris on yes
: >"$etc/ntp-disabled"
refused "an ntpd that does not die, network time off" "does not stop" network off
rm "$etc/ntp-disabled"
rm "$t/undead" "$t/stuck"
passes "and the next call stops it" network off
status_is "and the next call stops it" Europe/Paris off no

# Another call in progress.
hold() {
	flock "$t/run/clock.lock" sh -c ": >'$t/held'; while [ -e '$t/held' ]; do /bin/sleep 0.05; done" &
	holder=$!
	await '[ -e "$t/held" ]'
}
release() {
	rm -f "$t/held"
	wait "$holder" || true
}
hold
refused "a zone during another call" "another call" zone Etc/UTC
[ "$(grep -c pause "$t/pauses")" = 5 ] || fail "not 5 pauses"
refused "set during another call" "another call" set 1800000000
events
refused "network during another call" "another call" network on
events
status_is "during another call" Europe/Paris off no
release
passes "and after it" zone Etc/UTC
rm "$etc/ntp-disabled"
n=0
while [ $n -lt 10 ]; do
	n=$((n + 1))
	PATH=$t/bin:$t/bb:$path $shell "$overlay/usr/libexec/melosik/clock" zone Europe/Paris 2>/dev/null &
	one=$!
	PATH=$t/bin:$t/bb:$path $shell "$overlay/usr/libexec/melosik/clock" zone Etc/UTC 2>/dev/null &
	two=$!
	done_calls=0
	! wait "$one" || done_calls=1
	! wait "$two" || done_calls=$((done_calls + 1))
	[ $done_calls != 0 ] || fail "two calls at once: both refused"
	z=$(cat "$etc/timezone")
	zone_is "$z"
done
ok "two calls at once do not mix"
[ "$(sort -u "$t/syncs")" = "-f $etc" ] || fail "a sync of more than /data"
