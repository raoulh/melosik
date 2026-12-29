#!/bin/sh
# Runs S03logs and log-keep on a scratch /data with a stubbed log ring.
# usage: test_log_keep.sh [shell]; without a shell, under dash then under BusyBox's ash,
# which the board runs.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "log-keep under $s"
		sh "$0" "$s" || exit 1
	done
	exit 0
fi
shell=$1

here=$(cd "$(dirname "$0")" && pwd)
overlay=$here/../board/pico-ultra-w/rootfs-overlay
t=$(mktemp -d)
cleanup() {
	kill -9 "$(cat "$t/run/log-keep.pid" 2>/dev/null)" 2>/dev/null || true
	rm -rf "$t"
}
trap cleanup EXIT

fail() {
	echo "FAILED: $1" >&2
	ls -l "$t/data/log" >&2 || true
	[ ! -e "$t/calls" ] || { echo "-- calls" >&2; tail -n 20 "$t/calls" >&2; }
	exit 1
}

mkdir -p "$t/bin" "$t/run" "$t/data" "$t/etc/init.d" "$t/usr/libexec/melosik"
# A new file: rewriting a program another process is starting fails with "Text file busy".
stub() {
	cat >"$1.new"
	chmod +x "$1.new"
	mv "$1.new" "$1"
}
real_gzip=$(command -v gzip)
real_mv=$(command -v mv)

# The ten minutes are shortened to what `tick` holds, the one-second waits on the lock are
# counted while `nowait` is there; any other wait is taken as asked.
stub "$t/bin/sleep" <<'END'
#!/bin/sh
[ "$1" != 600 ] || set -- "$(cat "$T/tick")"
if [ "$1" = 1 ] && [ -e "$T/nowait" ]; then
	echo wait >>"$T/calls"
	set -- 0.01
fi
exec /bin/sleep "$1"
END
stub "$t/bin/logread" <<'END'
#!/bin/sh
cat "$T/ring"
END
stub "$t/bin/mountpoint" <<'END'
#!/bin/sh
[ ! -e "$T/unmounted" ]
END
stub "$t/bin/sync" <<'END'
#!/bin/sh
echo "sync $*" >>"$T/calls"
END
stub "$t/bin/gzip" <<END
#!/bin/sh
echo "gzip \$(nice)" >>"\$T/calls"
# A full /data: part of the file is written.
[ ! -e "\$T/full" ] || { echo partial; exit 1; }
exec "$real_gzip" "\$@"
END
stub "$t/bin/mv" <<END
#!/bin/sh
echo "mv \$*" >>"\$T/calls"
# The power goes before the move: nothing after it runs.
[ ! -e "\$T/power-cut" ] || { kill -9 \$PPID; exit 1; }
exec "$real_mv" "\$@"
END
stub "$t/bin/start-stop-daemon" <<'END'
#!/bin/sh
case "$*" in
	"-K -q -t -p $T/run/log-keep.pid -n log-keep") test_only=1 ;;
	"-K -q -p $T/run/log-keep.pid -n log-keep") test_only= ;;
	*) echo "unexpected: start-stop-daemon $*" >>"$T/calls"; exit 1 ;;
esac
pid=$(cat "$T/run/log-keep.pid" 2>/dev/null) || exit 1
[ "$(cat "/proc/$pid/comm" 2>/dev/null)" = log-keep ] || exit 1
! grep -q '^State:.*Z' "/proc/$pid/status" 2>/dev/null || exit 1
[ -n "$test_only" ] || kill "$pid"
END
args=
[ "$shell" = "${shell#* }" ] || args=${shell#* }
for f in etc/init.d/S03logs usr/libexec/melosik/log-keep; do
	sed "1s|.*|#!$(command -v "${shell%% *}") $args|" "$overlay/$f" >"$t/$f"
	chmod +x "$t/$f"
done

export T="$t" MELOSIK_ROOT="$t" PATH="$t/bin:$PATH"
logs() { "$t/etc/init.d/S03logs" "$1"; }
keep() { "$t/usr/libexec/melosik/log-keep" "$1"; }
ring() { echo "$1" >"$t/ring"; }
# Not zcat: it may be a script that runs the stubbed gzip.
held() { "$real_gzip" -cd "$t/data/log/$1" 2>/dev/null || true; }
holds() { [ "$(held "$1")" = "$2" ]; }
await() {
	i=0
	while ! "$@"; do
		[ $i -lt 100 ] || return 1
		/bin/sleep 0.05
		i=$((i + 1))
	done
}
count() { grep -c -- "$1" "$t/calls" 2>/dev/null || true; }
files() { ls "$t/data/log" | tr '\n' ' '; }
dead() { [ ! -e "/proc/$1" ] || grep -q '^State:.*Z' "/proc/$1/status" 2>/dev/null; }

echo 0.05 >"$t/tick"
ring first
logs start
await holds log.gz first || fail "no copy while running"
runner=$(cat "$t/run/log-keep.pid")
logs start >/dev/null
[ "$(cat "$t/run/log-keep.pid")" = "$runner" ] || fail "a second start started a second copier"
/bin/sleep 0.5
[ "$(count gzip)" = 1 ] || fail "written again with nothing new"
ring second
await holds log.gz second || fail "a change was not copied"
[ "$(files)" = 'log.gz ' ] || fail "files left beside the copy: $(files)"
# The file is synced, then moved.
[ "$(grep -E '^(sync|mv .*log\.gz)' "$t/calls" | tail -n 2 | cut -d' ' -f1 | tr '\n' ' ')" = 'sync mv ' ] ||
	fail "not synced before the move"

echo 60 >"$t/tick"
/bin/sleep 0.3
ring at-stop
logs stop
holds log.gz at-stop || fail "no copy at a clean stop"
await dead "$runner" || fail "copier alive after stop"
gzips=$(count gzip)
logs stop
[ "$(count gzip)" = "$gzips" ] || fail "a stop with nothing new wrote"

boot() {
	keep rotate
	ring "$1"
	keep save
}
rm -r "$t/data/log"
boot boot1
boot boot2
boot boot3
boot boot4
[ "$(files)" = 'log.1.gz log.2.gz log.3.gz log.gz ' ] || fail "not four files: $(files)"
holds log.gz boot4 && holds log.3.gz boot1 || fail "wrong order"
boot boot5
[ "$(files)" = 'log.1.gz log.2.gz log.3.gz log.gz ' ] || fail "not four files: $(files)"
holds log.3.gz boot2 && holds log.1.gz boot4 || fail "the oldest was not the one dropped"
# A start that saves nothing costs no old file.
keep rotate
keep rotate
holds log.1.gz boot5 && holds log.3.gz boot3 || fail "an empty start dropped a file"
# The same log after a restart is written again: the current file is new.
keep save
holds log.gz boot5 || fail "nothing written in the new file"

ring cut
: >"$t/power-cut"
keep save 2>/dev/null && fail "the power cut did not happen"
rm "$t/power-cut"
holds log.gz boot5 || fail "the previous file is not whole after a power cut"
keep rotate
[ ! -e "$t/data/log/log.tmp" ] || fail "the unfinished file was left"
holds log.1.gz boot5 || fail "the previous file was not kept after a power cut"

ring kept
keep save
ring too-much
: >"$t/full"
keep save && fail "a failed write is not reported"
holds log.gz kept || fail "the previous file is not whole on a full /data"
[ ! -e "$t/data/log/log.tmp" ] || fail "part of a file left on a full /data"
rm "$t/full"
keep save
holds log.gz too-much || fail "not copied once there is room again"

# Behind the music, on the only core.
grep -q '^gzip 19$' "$t/calls" || fail "gzip is not niced"

# A copy that never ends must not hang a stop: the next one gives up.
ring locked
: >"$t/nowait"
: >"$t/calls"
exec 8>"$t/run/log-keep.lock"
flock 8
status=0
timeout 20 "$t/usr/libexec/melosik/log-keep" save || status=$?
[ "$status" = 1 ] || fail "lock held: save ends with $status"
[ "$(count wait)" = 30 ] || fail "lock held: $(count wait) waits"
holds log.gz too-much || fail "written without the lock"
# And it does wait for one that ends, in real seconds: a loaded host must not run out of them.
rm "$t/nowait"
# Not through `keep`: dash keeps a copy of a descriptor closed for a function, and the lock with it.
"$t/usr/libexec/melosik/log-keep" save 8>&- &
waiter=$!
/bin/sleep 0.1
exec 8>&-
wait "$waiter" || fail "gave up on a copy that ended"
holds log.gz locked || fail "not copied after the wait"

# Read-only or missing /data, as S00data marks them, then /data not mounted at all.
ring lost
before=$(ls -li "$t/data/log")
for why in run/data-unavailable unmounted; do
	: >"$t/$why"
	: >"$t/calls"
	keep save || fail "$why: save fails"
	keep rotate || fail "$why: rotate fails"
	[ ! -s "$t/calls" ] || fail "$why: something was done"
	[ "$(ls -li "$t/data/log")" = "$before" ] || fail "$why: /data was changed"
	rm "$t/$why"
done
rm -r "$t/data"
: >"$t/unmounted"
keep save || fail "no /data: save fails"
[ ! -e "$t/data" ] || fail "no /data: something was created"
rm "$t/unmounted"
mkdir "$t/data"

# A ring that does not compress, far larger than the bound.
for i in 1 2 3 4 5; do
	keep rotate
	head -c 1000000 /dev/urandom >"$t/ring"
	keep save
done
cp "$t/data/log/log.gz" "$t/data/log/log.tmp"
total=0
for f in "$t"/data/log/*; do total=$((total + $(wc -c <"$f"))); done
[ "$total" -lt 1048576 ] || fail "$total bytes kept"
tail -c 1000 "$t/ring" >"$t/end"
"$real_gzip" -cd "$t/data/log/log.gz" | tail -c 1000 | cmp -s - "$t/end" || fail "the last lines are not the ones kept"
