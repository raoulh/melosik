#!/bin/sh
# Runs S98bridge: the update of the bridge must never keep the app from starting. The tool is a
# script that does what the case asks, logger one that writes down what it reads.
# usage: test_bridge.sh [shell]; without a shell, under dash then under BusyBox's ash, which the
# board runs. BusyBox's ash also gets the BusyBox timeout.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "bridge start script under $s"
		sh "$0" "$s" || exit 1
	done
	exit 0
fi
shell=$1

here=$(cd "$(dirname "$0")" && pwd)
init=$here/../board/pico-ultra-w/rootfs-overlay/etc/init.d/S98bridge
t=$(mktemp -d)
finish() {
	touch "$t/release"
	rm -rf "$t"
}
trap finish EXIT

fail() {
	echo "FAILED: $1" >&2
	cat "$t/run/melosik-bridge.log" "$t/logged" "$t/calls" >&2 2>/dev/null
	exit 1
}
ok() { echo "ok: $1"; }

mkdir -p "$t/bin" "$t/run"
cat >"$t/bin/melosik-bridge" <<'END'
#!/bin/sh
echo "$*" >>"$T/calls"
echo "said on stdout"
echo "said on stderr" >&2
if [ -e "$T/hangs" ]; then
	trap '' TERM
	while [ ! -e "$T/release" ]; do /bin/sleep 0.05; done
fi
exit "$(cat "$T/rc")"
END
cat >"$t/bin/logger" <<'END'
#!/bin/sh
while [ -e "$T/logger-hangs" ] && [ ! -e "$T/release" ]; do /bin/sleep 0.05; done
echo "$*" >"$T/args"
cat >"$T/logging"
mv "$T/logging" "$T/logged"
END
chmod +x "$t/bin/melosik-bridge" "$t/bin/logger"
case "$shell" in
	busybox*) ln -s "$(command -v busybox)" "$t/bin/timeout" ;;
esac

run() {
	rm -f "$t/calls" "$t/logged" "$t/args" "$t/run/melosik-bridge.log"
	rc=0
	T=$t MELOSIK_ROOT=$t PATH=$t/bin:$PATH $shell "${script:-$init}" "$1" || rc=$?
}
logged() {
	n=0
	while [ ! -e "$t/logged" ]; do
		n=$((n + 1))
		[ $n -lt 600 ] || fail "$1: nothing reached the log"
		/bin/sleep 0.05
	done
}

for code in 0 1 2; do
	echo $code >"$t/rc"
	run start
	[ $rc -eq 0 ] || fail "code $code of the tool: the script ends with $rc"
	[ "$(cat "$t/calls")" = update ] || fail "code $code: the tool was not run once with update"
	logged "code $code"
	[ "$(cat "$t/args")" = "-t melosik-bridge" ] || fail "logged under another name"
	[ "$(cat "$t/logged")" = "said on stdout
said on stderr" ] || fail "code $code: the log is not what the tool said"
done
ok "the app starts whatever the tool answers, and the log keeps its words"

echo 101 >"$t/rc"
run start
logged "crash"
[ $rc -eq 0 ] || fail "a crash of the tool ends the script with $rc"
grep -q "stopped with code 101" "$t/logged" || fail "a crash of the tool is not logged"
ok "a crash of the tool is logged"

echo 0 >"$t/rc"
touch "$t/run/data-unavailable"
run start
logged "no data partition"
[ $rc -eq 0 ] || fail "no data partition: the script ends with $rc"
[ ! -e "$t/calls" ] || fail "the tool ran with nowhere to count the tries"
grep -q "no data partition" "$t/logged" || fail "the skipped update is not logged"
rm "$t/run/data-unavailable"
ok "without the data partition the bridge is left alone"

# The bound of the script alone, shortened: a tool deaf to TERM must be killed.
sed -e 's/^LIMIT=.*/LIMIT=1/' -e 's/timeout -k 5/timeout -k 1/' "$init" >"$t/short"
grep -q '^LIMIT=1$' "$t/short" && grep -q 'timeout -k 1 ' "$t/short" || fail "the bound was not shortened"
script=$t/short
touch "$t/hangs"
run start
[ $rc -eq 0 ] || fail "a tool that hangs ends the script with $rc"
logged "hang"
grep -q "stopped with code" "$t/logged" || fail "the end of a tool that hangs is not logged"
rm "$t/hangs"
script=
ok "a tool that hangs is killed"

touch "$t/logger-hangs"
run start
[ $rc -eq 0 ] || fail "a logger that hangs ends the script with $rc"
[ ! -e "$t/logged" ] || fail "the logger did not hang"
rm "$t/logger-hangs"
logged "late logger"
ok "a logger that hangs does not hold the start"

run stop
[ $rc -eq 0 ] && [ ! -e "$t/calls" ] || fail "stop touches the bridge"
run restart >/dev/null
[ $rc -eq 1 ] || fail "an unknown argument ends with $rc"
ok "stop does nothing"
