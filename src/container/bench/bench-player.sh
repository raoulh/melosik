#!/bin/sh
# Reference player for the bench: bench-player <mac> <name>.
# ALSA's null device has no clock: squeezelite drains a track in a fraction of a second, reports
# an underrun and LMS stops. Raw 16-bit stereo 44.1 kHz on stdout, paced to real time, plays.
set -eu
squeezelite -s lms -m "$1" -n "$2" -o - -a 16 | pv -q -L 176400 >/dev/null
