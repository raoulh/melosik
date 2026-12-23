# Sourced by the scripts that reboot the board on their own: once the eMMC no longer answers,
# a script it holds may not load, so the way to the reset is in memory from the start.
# The caller sets ROOT and defines a log that does not wait.

# A zombie no longer holds the device. Another name: the number is no longer the daemon's.
fed() {
	stat=
	read -r stat 2>/dev/null <"/proc/$feeder/stat"
	case $stat in *'(watchdog) '[!Z]*) return 0 ;; esac
	return 1
}

# Whatever hangs once the hardware watchdog is no longer fed, its reset follows within 22 s.
forced_reboot() {  # forced_reboot <reason>
	feeder= unfed=
	read -r feeder 2>/dev/null <"$ROOT/run/watchdog.pid"
	# A daemon already gone proves nothing: ended by TERM, it leaves the kernel feeding.
	if [ -n "$feeder" ] && fed; then
		kill -9 "$feeder"
		n=0
		while fed && [ $n -lt 5 ]; do
			sleep 1
			n=$((n + 1))
		done
		fed || unfed=1
	fi
	log "$1"
	if [ -n "$unfed" ]; then
		sync
		reboot
	else
		# Nothing would cut a sync that hangs, reboot's own included; the shutdown syncs /data.
		log "the hardware watchdog may still be fed: no sync before the reboot"
		# The shutdown ends the caller before the steps that may hang.
		trap '' TERM
		reboot -n &
		sleep 60
		reboot -n -f
	fi
}
