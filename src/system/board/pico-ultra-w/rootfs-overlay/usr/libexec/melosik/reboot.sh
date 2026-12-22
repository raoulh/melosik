# Sourced by the scripts that reboot the board on their own: once the eMMC no longer answers,
# a script it holds may not load, so the way to the reset is in memory from the start.
# The caller sets ROOT and defines log.

# A zombie no longer holds the device.
fed() {
	stat=
	read -r stat 2>/dev/null <"/proc/$feeder/stat"
	case ${stat##*) } in '' | Z*) return 1 ;; esac
}

# Whatever hangs once the hardware watchdog is no longer fed, its reset follows within 22 s.
forced_reboot() {  # forced_reboot <reason>
	feeder=
	read -r feeder 2>/dev/null <"$ROOT/run/watchdog.pid"
	if [ -n "$feeder" ]; then
		kill -9 "$feeder"
		n=0
		while fed && [ $n -lt 5 ]; do
			sleep 1
			n=$((n + 1))
		done
	fi
	log "$1"
	if [ -n "$feeder" ] && ! fed; then
		sync
	else
		# Nothing would cut a sync that hangs; the shutdown syncs /data too.
		log "the hardware watchdog may still be fed: no sync before the reboot"
	fi
	reboot
}
