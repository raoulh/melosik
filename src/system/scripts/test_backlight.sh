#!/bin/sh
# Runs the init script that raises the backlight on a fake /sys, /data and /proc. `sleep` is a
# stub that records each level and plays what happens meanwhile; it does not wait, so the
# timings are the counted delays.
# usage: test_backlight.sh [shell]; without a shell, under dash then under BusyBox's ash, which
# the board runs.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "backlight under $s"
		sh "$0" "$s" || exit 1
	done
	exit 0
fi
shell=$1

here=$(cd "$(dirname "$0")" && pwd)
# BACKLIGHT: another copy of the script to test.
script=${BACKLIGHT:-$here/../board/pico-ultra-w/rootfs-overlay/etc/init.d/S00backlight}
# The start light must not go under what the app allows on this board.
floor=$(sed -n 's/^min_percent = \([0-9]*\).*/\1/p' "$here/../melosik/enclosure-a.toml")
[ -n "$floor" ] && [ "$(sed -n 's/^MIN=\([0-9]*\)$/\1/p' "$script")" = "$floor" ] || {
	echo "FAILED: MIN of S00backlight is not the min_percent of enclosure-a.toml" >&2
	exit 1
}
base=$(mktemp -d)
trap 'rm -rf "$base"' EXIT
export MELOSIK_ROOT="$base/root" T="$base"
sys=$MELOSIK_ROOT/sys/class/backlight/backlight
level=$MELOSIK_ROOT/data/melosik/backlight

fail() {
	echo "FAILED: $1" >&2
	echo "levels: $(tr '\n' ' ' <"$base/levels")" >&2
	cat "$MELOSIK_ROOT/dev/kmsg" >&2
	exit 1
}

mkdir "$base/bin"
cat >"$base/bin/sleep" <<'END'
#!/bin/sh
echo "$1" >>"$T/sleeps"
n=$(wc -l <"$T/sleeps")
cat "$MELOSIK_ROOT/sys/class/backlight/backlight/brightness" >>"$T/levels" 2>/dev/null
[ ! -e "$T/on-$n" ] || . "$T/on-$n"
[ ! -e "$T/no-sleep" ]
END
chmod +x "$base/bin/sleep"
PATH=$base/bin:$PATH

# reset <present level> [max]: /data mounted, no file.
reset() {
	rm -rf "$MELOSIK_ROOT" "$base"/on-* "$base/no-sleep"
	mkdir -p "$sys" "${level%/*}" "$MELOSIK_ROOT/proc" "$MELOSIK_ROOT/dev"
	echo "$1" >"$sys/brightness"
	echo "${2:-255}" >"$sys/max_brightness"
	echo '/dev/mmcblk0p8 /data ext4 rw 0 0' >"$MELOSIK_ROOT/proc/mounts"
	: >"$MELOSIK_ROOT/dev/kmsg"
	: >"$base/sleeps"
	: >"$base/levels"
}

now() { cat "$sys/brightness"; }

# Its output is a pipe that the raise in the background must not keep open, then the end of the
# raise is its last line in the kernel log.
run() {
	out=$($shell "$script" start) || fail "$1: start failed"
	[ -z "$out" ] || fail "$1: start said: $out"
	i=0
	while ! grep -q "backlight at\|taken over\|: no " "$MELOSIK_ROOT/dev/kmsg"; do
		i=$((i + 1))
		[ $i -lt 200 ] || fail "$1: the raise does not end"
		/bin/sleep 0.05
	done
}

# expect <name> <final level>: never lowers the light on the way.
expect() {
	[ "$(now)" = "$2" ] || fail "$1: at $(now), not at $2"
	sort -n -c "$base/levels" 2>/dev/null || fail "$1: the light went down"
	echo "ok: $1"
}

# from_file <name> <printf format of the file> <final level>
from_file() {
	reset 0
	# shellcheck disable=SC2059
	printf -- "$2" >"$level"
	run "$1"
	expect "$1" "$3"
}

from_file "level 100" '100\n' 255
[ "$(sort -u "$base/levels" | wc -l)" = 20 ] || fail "level 100: not raised in 20 steps"
[ "$(sort -u "$base/sleeps")" = 0.05 ] && [ "$(wc -l <"$base/sleeps")" = 20 ] ||
	fail "level 100: the raise does not take 1 s"
[ "$(head -1 "$base/levels")" -le 13 ] || fail "level 100: starts with a jump"
from_file "level 73" '73\n' 187
from_file "level 5, raised to 8" '5\n' 21
from_file "level 9" '9\n' 23
from_file "level 0, raised to 8" '0\n' 21
from_file "level 08, not octal" '08\n' 21
from_file "level 000" '000\n' 21
from_file "level without a newline" '73' 187
from_file "level above 100" '101\n' 128
from_file "level too long" '99999999999999999999\n' 128
from_file "negative level" '-20\n' 128
from_file "level with a fraction" '20.5\n' 128
from_file "level that is a word" 'full\n' 128
from_file "level that is a glob" '*\n' 128
from_file "empty file" '' 128
from_file "empty line" '\n20\n' 128
from_file "file of zeros, after a power cut" '\000\000\000' 128

reset 0
run "no file"
expect "no file" 128

reset 0
rm -rf "${level%/*}"
run "no folder"
expect "no folder" 128

reset 0
mkfifo "$level"
run "a pipe instead of the file"
expect "a pipe instead of the file" 128

reset 0
mkdir "$level"
run "a folder instead of the file"
expect "a folder instead of the file" 128

reset 200
echo 20 >"$level"
run "already brighter"
expect "already brighter" 200

reset 100
echo 100 >"$level"
run "from the present level"
expect "from the present level" 255
[ "$(head -1 "$base/levels")" -ge 100 ] || fail "from the present level: restarted from 0"

reset 0 10
echo 5 >"$level"
run "few levels"
expect "few levels" 1

reset 0
rm "$sys/max_brightness"
run "no max_brightness"
expect "no max_brightness" 128

reset 0
echo 100 >"$level"
echo 'echo 40 >"$MELOSIK_ROOT/sys/class/backlight/backlight/brightness"' >"$base/on-10"
run "the app takes over"
[ "$(now)" = 40 ] || fail "the app takes over: at $(now), not at the app's 40"
grep -q "taken over" "$MELOSIK_ROOT/dev/kmsg" || fail "the app takes over: not logged"
echo "ok: the app takes over"

# The level is in the file only once /data is mounted.
reset 0
: >"$MELOSIK_ROOT/proc/mounts"
cat >"$base/on-7" <<'END'
echo 100 >"$MELOSIK_ROOT/data/melosik/backlight"
echo 'tmpfs /data tmpfs rw 0 0' >"$MELOSIK_ROOT/proc/mounts"
END
run "/data mounted late"
expect "/data mounted late" 255
[ "$(grep -c '^0.1$' "$base/sleeps")" = 7 ] || fail "/data mounted late: not raised at once"

reset 0
: >"$MELOSIK_ROOT/proc/mounts"
run "/data never mounted"
expect "/data never mounted" 128
[ "$(grep -c '^0.1$' "$base/sleeps")" = 20 ] || fail "/data never mounted: not raised after 2 s"

reset 0
rm "$MELOSIK_ROOT/proc/mounts"
run "no /proc"
expect "no /proc" 128

reset 0
: >"$MELOSIK_ROOT/proc/mounts"
echo 'echo 200 >"$MELOSIK_ROOT/sys/class/backlight/backlight/brightness"' >"$base/on-3"
run "the app takes over during the wait"
expect "the app takes over during the wait" 200

reset 0
: >"$MELOSIK_ROOT/proc/mounts"
: >"$base/no-sleep"
run "sleep fails"
expect "sleep fails" 128

reset 0
rm "$sys/brightness"
echo 'echo 0 >"$MELOSIK_ROOT/sys/class/backlight/backlight/brightness"' >"$base/on-4"
run "backlight that appears late"
expect "backlight that appears late" 128

reset 0
rm -r "$sys"
run "no backlight"
grep -q ": no $sys" "$MELOSIK_ROOT/dev/kmsg" || fail "no backlight: not logged"
echo "ok: no backlight"

# The boot goes on while the light rises: the raise is held at its first step here.
reset 0
mkfifo "$base/hold"
echo 'read -r _ <"$T/hold"' >"$base/on-1"
timeout 5 $shell "$script" start || fail "start waits for the raise"
[ "$(now)" -lt 128 ] || fail "start waits for the raise"
echo >"$base/hold"
i=0
while [ "$(now)" != 128 ]; do
	i=$((i + 1))
	[ $i -lt 200 ] || fail "the raise does not go on"
	/bin/sleep 0.05
done
rm "$base/hold"
echo "ok: start returns at once"

reset 90
$shell "$script" stop || fail "stop failed"
[ "$(now)" = 90 ] || fail "stop changed the light"
if $shell "$script" restart >/dev/null; then fail "unknown argument accepted"; fi
echo "ok: stop"
