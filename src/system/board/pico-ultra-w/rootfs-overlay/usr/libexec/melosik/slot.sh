# Sourced by the update scripts: the A/B slot state, read from the kernel command line and the
# U-Boot environment. The caller's $ROOT prefixes the files.

booted_slot() {
	for w in $(cat "$ROOT/proc/cmdline" 2>/dev/null); do
		case $w in rauc.slot=A | rauc.slot=B) echo "${w#rauc.slot=}" ;; esac
	done
}

# In decimal. The bootcmd takes a try off with setexpr, which leaves a 0x form; RAUC writes hex
# without prefix, the same text as decimal while boot-attempts stays below 10.
slot_left() {
	left=$(fw_printenv -n "BOOT_$1_LEFT" 2>/dev/null)
	case $left in
	0[xX]*)
		case ${left#0?} in '' | *[!0-9a-fA-F]*) return 1 ;; esac
		left=$((left))
		;;
	'' | *[!0-9]*) return 1 ;;
	esac
	echo "$left"
}

# The bootcmd takes one try off the slot before booting it, and only RAUC's mark-good sets it
# back to boot-attempts: the counter equals boot-attempts once this boot is confirmed.
slot_confirmed() {
	tries=$(sed -n 's/^boot-attempts=\([1-9]\)$/\1/p' "$ROOT/etc/rauc/system.conf")
	[ -n "$tries" ] && [ "$(slot_left "$1")" = "$tries" ]
}

# Another slot that the bootcmd would still boot: listed in BOOT_ORDER with tries left.
fallback_slot() {
	for s in $(fw_printenv -n BOOT_ORDER 2>/dev/null); do
		case $s in A | B) [ "$s" != "$1" ] || continue ;; *) continue ;; esac
		left=$(slot_left "$s") || continue
		[ "$left" -gt 0 ] && { echo "$s"; return 0; }
	done
	return 1
}
