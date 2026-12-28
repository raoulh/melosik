#!/bin/sh
# The board's update, confirm-guard and migrate-data scripts, run on a fake root with the
# U-Boot environment, rauc, logger and reboot stubbed. Neither reboots nor installs anything.
# usage: test_update.sh [shell]; without a shell, under dash then under BusyBox's ash, which the
# board runs, followed by the tests of the other scripts of the board.
set -eu
here=$(cd "$(dirname "$0")" && pwd)

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "update scripts under $s"
		sh "$0" "$s" || exit 1
	done
	for s in asound backlight bootcmd bridge clock supervise wifi_dhcp wifi_supervise cable_watch log_keep; do sh "$here/test_$s.sh" || exit 1; done
	exit 0
fi
shell=$1

board=$here/../board/pico-ultra-w/rootfs-overlay
libexec=$board/usr/libexec/melosik
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() { echo "FAILED: $*"; exit 1; }

mkdir -p "$t/bin"
# A new file: rewriting a program another process is starting fails with "Text file busy".
stub() {
	printf '#!/bin/sh\n%s\n' "$2" >"$t/bin/$1.new"
	chmod 755 "$t/bin/$1.new"
	mv "$t/bin/$1.new" "$t/bin/$1"
}
stub fw_printenv '[ "$1" = -n ] && cat "$STUB/env/$2" 2>/dev/null'
stub logger 'shift 3; echo "$*" >>"$STUB/log"'
stub sleep ':'
stub sync 'grep -q "^State:.Z" "/proc/$(cat "$STUB/feeder")/status" 2>/dev/null ||
	! kill -0 "$(cat "$STUB/feeder")" 2>/dev/null || echo "sync while fed" >>"$STUB/log"
echo sync >>"$STUB/reboot"'
stub reboot 'echo "reboot $*" >>"$STUB/reboot"'
stub timeout 'shift; exec "$@"'
stub rauc 'echo "$*" >>"$STUB/rauc"
case $1 in
	info) [ -f "$STUB/info" ] && cat "$STUB/info" ;;
	install) [ ! -f "$STUB/install-fails" ] ;;
esac'
PATH=$t/bin:$PATH
STUB=$t/stub
MELOSIK_ROOT=$t/root
export PATH STUB MELOSIK_ROOT

# reset <booted slot> <BOOT_ORDER> <A left> <B left>
reset() {
	rm -rf "$STUB" "$MELOSIK_ROOT"
	mkdir -p "$STUB/env" "$MELOSIK_ROOT/proc" "$MELOSIK_ROOT/etc/rauc" "$MELOSIK_ROOT/etc/melosik" \
		"$MELOSIK_ROOT/run" "$MELOSIK_ROOT/data" "$MELOSIK_ROOT/dev"
	: >"$STUB/log"
	cp "$board/etc/rauc/system.conf" "$MELOSIK_ROOT/etc/rauc/"
	echo "root=/dev/mmcblk0p6 rauc.slot=$1 panic=5" >"$MELOSIK_ROOT/proc/cmdline"
	echo "$2" >"$STUB/env/BOOT_ORDER"
	echo "$3" >"$STUB/env/BOOT_A_LEFT"
	echo "$4" >"$STUB/env/BOOT_B_LEFT"
	echo "0.12.0+g0123abcd" >"$MELOSIK_ROOT/etc/melosik/version"
	echo "url=https://example.org/melosik.raucb" >"$MELOSIK_ROOT/etc/melosik/update.conf"
}
bundle() { printf "RAUC_MF_COMPATIBLE='melosik-pico-ultra-w'\nRAUC_MF_VERSION='%s'\n" "$1" >"$STUB/info"; }
logged() { grep -qF -- "$1" "$STUB/log" || fail "$2: no '$1' in the log: $(cat "$STUB/log")"; }
installed() { grep -q '^install' "$STUB/rauc" 2>/dev/null; }
update() { $shell "$libexec/update" once || true; }

# slot.sh
ab() { ROOT=$MELOSIK_ROOT $shell -c '. "$0/slot.sh"; "$@"' "$libexec" "$@"; }
for v in 0:0 2:2 3:3 0x0:0 0x2:2 0X3:3 0xa:10; do
	reset B "B A" "${v%:*}" 3
	got=$(ab slot_left A) || fail "slot_left refuses ${v%:*}"
	[ "$got" = "${v#*:}" ] || fail "slot_left reads ${v%:*} as $got"
done
for v in '' 0x 0X x2 0xg 2x -1 0x-1 '0x2 3' '2;3'; do
	reset B "B A" "$v" 3
	! got=$(ab slot_left A) || fail "slot_left reads '$v' as '$got'"
	! ab fallback_slot B >/dev/null || fail "a slot with the counter '$v' is a fallback"
	! ab slot_confirmed A || fail "a slot with the counter '$v' is confirmed"
done
rm "$STUB/env/BOOT_A_LEFT"
! ab slot_left A || fail "slot_left reads a missing counter"
for v in 3 0x3; do
	reset B "B A" 0 $v
	ab slot_confirmed B || fail "a slot with $v tries is not confirmed"
done
for v in 0 2 0x0 0x2 0x33; do
	reset B "B A" 3 $v
	! ab slot_confirmed B || fail "a slot with $v tries is confirmed"
done
for v in 1 0x1 0x2; do
	reset B "B A" $v 0x2
	[ "$(ab fallback_slot B)" = A ] || fail "a slot with $v tries is no fallback"
done
for v in 0 0x0; do
	reset B "B A" $v 0x2
	! ab fallback_slot B || fail "a slot with $v tries is a fallback"
done
echo "ok: the try counters are read in decimal and in the 0x form of the bootcmd"

# update
reset A A 3 0
bundle 0.13.0+gfedcba987654
update
installed || fail "newer bundle not installed: $(cat "$STUB/log")"
grep -qxF 'install -- https://example.org/melosik.raucb' "$STUB/rauc" || fail "install argument: $(cat "$STUB/rauc")"
grep -qxF 0.13.0+gfedcba987654 "$MELOSIK_ROOT/data/melosik/update.installed" || fail "installed version not recorded"
rm "$STUB/rauc"
update
installed && fail "the same bundle installed twice"
# After a fallback from that bundle: /data still has its record, slot A is confirmed again.
mv "$MELOSIK_ROOT/data/melosik/update.installed" "$t/installed"
reset A "B A" 3 0
mkdir -p "$MELOSIK_ROOT/data/melosik"
mv "$t/installed" "$MELOSIK_ROOT/data/melosik/update.installed"
bundle 0.13.0+gfedcba987654
update
installed && fail "the bundle that fell back installed again"
bundle 0.13.1+g0123456789ab
update
installed || fail "a newer bundle after a fallback not installed"
echo "ok: update installs a newer bundle, once, even across a fallback"

for v in 0.11.9+gfedcba987654 0.9.99 0.12.0+gfedcba987654; do
	reset A A 3 0
	bundle "$v"
	update
	installed && fail "bundle $v installed over 0.12.0"
	[ "${v%%+*}" = 0.12.0 ] || logged "refused: version $v is not newer than 0.12.0+g0123abcd" "older bundle"
done
reset A A 3 0
bundle 1.0
update
installed && fail "bundle without a patch number installed"
echo "ok: update refuses an older, equal or malformed version"

reset A "A B" 2 3
bundle 0.13.0
update
installed && fail "installed from an unconfirmed slot"
logged "waiting: the booted slot A is not confirmed yet" "unconfirmed slot"
reset B "B A" 3 0
echo "root=/dev/mmcblk0p7" >"$MELOSIK_ROOT/proc/cmdline"
bundle 0.13.0
update
installed && fail "installed without a booted slot"
echo "ok: update waits until the booted slot is confirmed"

reset B "B A" 3 3
bundle 0.13.0
: >"$MELOSIK_ROOT/run/data-unavailable"
update
installed && fail "installed while /data is a tmpfs"
logged "waiting: /data is a tmpfs stand-in" "tmpfs fallback"
echo "ok: update installs nothing while /data is a tmpfs"

reset B "B A" 3 3
bundle 0.13.0
update
installed || fail "not installed from a confirmed slot B: $(cat "$STUB/log")"
reset A A 3 0
bundle 0.13.0
touch "$STUB/install-fails"
update
logged "install of version 0.13.0 failed" "failed install"
[ -e "$MELOSIK_ROOT/data/melosik/update.installed" ] && fail "a failed install recorded"
echo "ok: update follows slot B and logs a failed install"

for url in http://example.org/b.raucb 'https://example.org/a b' 'file:///data/b.raucb'; do
	reset A A 3 0
	bundle 0.13.0
	echo "url=$url" >"$MELOSIK_ROOT/etc/melosik/update.conf"
	update
	[ -e "$STUB/rauc" ] && fail "rauc called for $url"
	logged "refused: " "url $url"
done
reset A A 3 0
bundle 0.13.0
rm "$MELOSIK_ROOT/etc/melosik/update.conf"
update
[ -e "$STUB/rauc" ] && fail "rauc called without a URL"
reset A A 3 0
mkdir -p "$MELOSIK_ROOT/data/melosik"
echo "url=http://local.example/b.raucb" >"$MELOSIK_ROOT/data/melosik/update.conf"
bundle 0.13.0
update
[ -e "$STUB/rauc" ] && fail "the /data URL did not override the system one"
echo "ok: update calls rauc for an https URL only"

# confirm-guard
# The guard does not wait for its logger: the pipe holds until every line is written.
guard() {
	{ rc=0; $shell "$libexec/confirm-guard" || rc=$?; echo $rc >"$t/guard.rc"; } | cat
	return "$(cat "$t/guard.rc")"
}
reset A A 2 0
guard
[ -e "$STUB/reboot" ] && fail "guard rebooted a board with one slot"
logged "no other slot to fall back to" "one slot"
reset B "B A" 3 3
guard
[ -e "$STUB/reboot" ] && fail "guard rebooted a confirmed slot"
reset B "B A" 3 2
ln -s "$(command -p -v sleep)" "$t/watchdog"
"$t/watchdog" 600 &
echo $! | tee "$STUB/feeder" >"$MELOSIK_ROOT/run/watchdog.pid"
# The shell forks before it execs, and guard only kills a process already named watchdog.
n=0
until grep -q '(watchdog) ' "/proc/$!/stat" 2>/dev/null; do
	n=$((n + 1))
	[ $n -lt 3000 ] || fail "the fake watchdog never starts"
	command -p sleep 0.01
done
# guard gives the killed process five of these to die: an instant one leaves it no time.
stub sleep '[ $1 != 1 ] || command -p sleep 0.2'
guard
stub sleep ':'
# A dead process not yet reaped still takes a signal.
stat=
read -r stat 2>/dev/null <"/proc/$!/stat" || :
case $stat in *') '[!Z]*) fail "guard rebooted with the hardware watchdog fed" ;; esac
[ -e "$STUB/reboot" ] || fail "guard kept an unconfirmed slot with a fallback"
logged "rebooting towards slot A" "fallback"
[ "$(cat "$STUB/reboot")" = "$(printf 'sync\nreboot ')" ] && ! grep -q "while fed" "$STUB/log" ||
	fail "guard does not stop the feeding, sync, then reboot: $(cat "$STUB/reboot" "$STUB/log")"
reset B "B A" 3 2
: >"$MELOSIK_ROOT/run/watchdog.pid"
# The forced reboot must not overtake the plain one, which runs next to it.
stub sleep '[ $1 != 60 ] || while [ ! -s "$STUB/reboot" ]; do command -p sleep 0.01; done'
guard
stub sleep ':'
[ "$(cat "$STUB/reboot")" = "$(printf 'reboot -n\nreboot -n -f')" ] ||
	fail "guard does not force the reboot of a board maybe still fed: $(cat "$STUB/reboot")"
reset B "B A" 0 2
guard
[ -e "$STUB/reboot" ] && fail "guard rebooted towards a slot without tries"
reset B "B A" 0x0 0x2
guard
[ -e "$STUB/reboot" ] && fail "guard rebooted towards a slot whose tries are all spent"
reset B "B A" 0x2 0x2
guard
[ -e "$STUB/reboot" ] || fail "guard ignores a fallback that spent a try"
reset B "B A" 0x2 0x3
guard
[ -e "$STUB/reboot" ] && fail "guard rebooted a slot confirmed in the 0x form"
reset B B 3 2
guard
[ -e "$STUB/reboot" ] && fail "guard rebooted towards a slot out of BOOT_ORDER"
echo "ok: confirm-guard reboots only an unconfirmed slot with a fallback"

# migrate-data, three formats: 1 and 3 count their runs, 2 is cut on its first run.
mig=$MELOSIK_ROOT/usr/libexec/melosik
migrate() { $shell "$mig/migrate-data" >/dev/null 2>&1; }
setup_migrations() {
	mkdir -p "$mig/migrations"
	sed 's/^FORMAT=1$/FORMAT=3/' "$libexec/migrate-data" >"$mig/migrate-data"
	grep -qx 'FORMAT=3' "$mig/migrate-data" || fail "migrate-data has no FORMAT=1 line"
	for n in 1 3; do stub_mig "$n" 'echo x >>"$STUB/ran-'"$n"'"'; done
	stub_mig 2 'echo x >>"$STUB/ran-2"
[ -e "$STUB/cut" ] && exit 0
touch "$STUB/cut"
kill -9 $PPID'
}
stub_mig() { printf '#!/bin/sh\n%s\n' "$2" >"$mig/migrations/$1"; chmod 755 "$mig/migrations/$1"; }
runs() { [ -f "$STUB/ran-$1" ] && wc -l <"$STUB/ran-$1" | tr -d ' ' || echo 0; }

reset A A 3 0
setup_migrations
if (migrate) 2>/dev/null; then fail "migrate-data survived its kill"; fi
[ "$(cat "$MELOSIK_ROOT/data/.format")" = 1 ] || fail "format after the cut is not 1"
migrate || fail "migrate-data failed after a cut"
[ "$(cat "$MELOSIK_ROOT/data/.format")" = 3 ] || fail "format after the rerun is not 3"
[ "$(runs 1)" = 1 ] && [ "$(runs 2)" = 2 ] && [ "$(runs 3)" = 1 ] ||
	fail "runs after a cut: $(runs 1) $(runs 2) $(runs 3), want 1 2 1"
echo "ok: migrate-data redoes only the migration a cut interrupted"

reset A A 3 0
setup_migrations
touch "$STUB/cut"
echo 1 >"$MELOSIK_ROOT/data/.format"
echo 9 >"$MELOSIK_ROOT/data/.format.tmp"
migrate || fail "migrate-data failed on a stale .format.tmp"
[ "$(cat "$MELOSIK_ROOT/data/.format")" = 3 ] || fail "stale .format.tmp taken"
[ "$(runs 1)" = 0 ] || fail "migration 1 run again from format 1"
echo 7 >"$MELOSIK_ROOT/data/.format"
migrate || fail "migrate-data failed on a newer format"
[ "$(cat "$MELOSIK_ROOT/data/.format")" = 7 ] || fail "newer format changed"
[ "$(runs 3)" = 1 ] || fail "migration run on a newer format"
stub_mig 2 'exit 1'
echo 1 >"$MELOSIK_ROOT/data/.format"
migrate && fail "a failed migration passed"
[ "$(cat "$MELOSIK_ROOT/data/.format")" = 1 ] || fail "format moved past a failed migration"
echo "ok: migrate-data skips a stale record, keeps a newer format, stops on a failure"
