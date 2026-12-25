#!/bin/sh
# Runs the bootcmd of env.txt with U-Boot's commands stubbed, boot after boot from the saved
# environment, and with the board's slot.sh deciding whether an unconfirmed slot reboots.
# usage: test_bootcmd.sh [shell]; without a shell, under dash then under BusyBox's ash, which
# the board runs.
set -eu

if [ $# -eq 0 ]; then
	for s in dash 'busybox ash'; do
		echo "bootcmd under $s"
		$s "$0" "$s" || exit 1
	done
	exit 0
fi

here=$(cd "$(dirname "$0")" && pwd)
board=$here/../board/pico-ultra-w
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
ROOT=$t/root
env=$t/env
mkdir -p "$ROOT/proc" "$ROOT/etc/rauc" "$env"
cp "$board/rootfs-overlay/etc/rauc/system.conf" "$ROOT/etc/rauc/"
. "$board/rootfs-overlay/usr/libexec/melosik/slot.sh"
fw_printenv() { cat "$env/$2"; }

# Joined as image.py does for the flashed environment.
bootcmd=$(awk '/^bootcmd=/ { on = 1; sub(/^bootcmd=/, "") }
	on { more = sub(/\\$/, ""); gsub(/^[ \t]+|[ \t]+$/, "")
		printf "%s%s", $0, more ? " " : ""; if (!more) exit }' "$board/env.txt")
# hush splits a quoted variable into words, a POSIX shell does not.
bootcmd=$(printf '%s\n' "$bootcmd" | sed 's/ in "\${BOOT_ORDER}"; do/ in ${BOOT_ORDER}; do/')
case $bootcmd in *' in ${BOOT_ORDER}; do'*boot_fit*) ;; *) echo "FAILED: bootcmd not read: $bootcmd"; exit 1 ;; esac

# U-Boot's commands. They differ from the shell's on numbers, which is the point of these stubs:
# setexpr reads base 16 and writes 0x2, where test reads base 10 up to the first other
# character, so 0.
base10() { n=${1%%[!0-9]*}; echo "${n:-0}"; }
base16() { n=${1#0[xX]}; n=${n%%[!0-9a-fA-F]*}; echo "$((0x${n:-0}))"; }
test() {
	case ${2-} in
	-eq | -ne | -lt | -le | -gt | -ge) [ "$(base10 "$1")" "$2" "$(base10 "$3")" ] ;;
	*) [ "$@" ] ;;
	esac
}
setexpr() { eval "$1=\$(printf '0x%x' \$((\$(base16 \"\$2\") $3 \$(base16 \"\$4\"))))"; }
setenv() { name=$1; shift; eval "$name=\$*"; }
saveenv() { for v in BOOT_ORDER BOOT_A_LEFT BOOT_B_LEFT; do eval "echo \"\$$v\"" >"$env/$v"; done; }
reset() { echo reset; exit 0; }
boot_fit() {
	echo "$sys_bootargs" >"$ROOT/proc/cmdline"
	case $(booted_slot)$boot_part in
	Aboot | Bboot_b) booted_slot ;;
	*) echo "$boot_part with $sys_bootargs" ;;
	esac
	exit 0
}

# Only what saveenv wrote reaches the next run, as after a power cut.
run() (
	set +e
	BOOT_ORDER=$(cat "$env/BOOT_ORDER") BOOT_A_LEFT=$(cat "$env/BOOT_A_LEFT")
	BOOT_B_LEFT=$(cat "$env/BOOT_B_LEFT")
	eval "$bootcmd"
	echo "end of bootcmd"
)
# runs <n>: what n runs in a row do
runs() {
	i=0 did=
	while [ $i -lt "$1" ]; do i=$((i + 1)) did="$did $(run)"; done
	echo "${did# }"
}
state() { echo "$1" >"$env/BOOT_ORDER"; echo "$2" >"$env/BOOT_A_LEFT"; echo "$3" >"$env/BOOT_B_LEFT"; }
saved() { echo "$(cat "$env/BOOT_ORDER"):$(cat "$env/BOOT_A_LEFT"):$(cat "$env/BOOT_B_LEFT")"; }

failed=0
check() {  # check <name> <expected> <found>
	[ "$2" = "$3" ] && return
	echo "FAILED: $1: expected '$2', found '$3'"
	failed=1
}

check "the stubbed test reads 0x2 as 0" 0 "$(test 0x2 -gt 0 && echo 1 || echo 0)"

state A 3 3
check "A alone, never confirmed" "A A A reset A" "$(runs 5)"
state A 3 3
runs 4 >/dev/null
check "A alone, out of tries" A:3:3 "$(saved)"

state "B A" 3 3
check "B then A, never confirmed" "B B B A A A reset B" "$(runs 8)"

state "B A" 3 3
did=
for i in 1 2 3 4 5; do
	did="$did $(run)"
	# RAUC's mark-good.
	echo 3 >"$env/BOOT_B_LEFT"
done
check "B confirmed after each boot" " B B B B B" "$did"

for spent in 0 0x0; do
	state "A B" $spent 3
	check "A at $spent" "B A" "$(run) $(echo 3 >"$env/BOOT_A_LEFT"; run)"
	state "A B" $spent $spent
	check "both at $spent" "reset A" "$(runs 2)"
done
state "A B" "" 3
check "A without a counter" A:A\ B:0x2:3 "$(run):$(saved)"
state "" 3 3
check "empty order" A:A:0x2:3 "$(run):$(saved)"
state C 3 3
check "order with an unknown slot only" "reset A" "$(runs 2)"
state "C B" 3 3
check "order with an unknown slot first" B "$(run)"

# The board restarts by itself as long as the guard finds a slot to fall back to.
for order in "B A" "A B"; do
	state "$order" 3 3
	did= n=0
	while [ $n -lt 12 ]; do
		n=$((n + 1)) what=$(run)
		did="$did $what"
		[ "$what" = reset ] && continue
		slot=$(booted_slot)
		slot_confirmed "$slot" || fallback_slot "$slot" >/dev/null || break
	done
	[ $n -lt 12 ] || did="$did and still restarting"
	case $order in B*) want=" B B B A" ;; *) want=" A A A B" ;; esac
	check "order $order with the guard" "$want" "$did"
done

[ $failed = 0 ] || exit 1
echo "ok: each slot has its three tries, then the board stays on the last one"
