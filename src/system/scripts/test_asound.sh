#!/bin/sh
# Loads the board's asound.conf with the real alsa-lib, after its own alsa.conf as on the board:
# without an error, the default device must be the card that the app opens. There is no sound
# card here: alsa-lib names the one that it looks for.
# usage: test_asound.sh [asound.conf]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
conf=${1:-$here/../board/pico-ultra-w/rootfs-overlay/etc/asound.conf}
export LC_ALL=C ALSA_CONFIG_PATH="/usr/share/alsa/alsa.conf:$conf"

fail() { echo "FAILED: $*" >&2; exit 1; }

want=$(sed -n 's/^output = "hw:CARD=\([^,"]*\).*/\1/p' "$here/../melosik/enclosure-a.toml")
[ -n "$want" ] || fail "no card name in audio.output"

err=$(aplay -L 2>&1 >/dev/null) || fail "aplay -L fails: $err"
[ -z "$err" ] || fail "alsa-lib refuses asound.conf: $err"

card() { sed -n "s/.*cannot find card '\(.*\)'.*/\1/p" | head -n 1; }
pcm=$(aplay -q -D default /dev/zero 2>&1 | card)
[ "$pcm" = "$want" ] || fail "the default PCM is on the card '$pcm', audio.output on '$want'"
ctl=$(amixer 2>&1 | card)
[ "$ctl" = "$want" ] || fail "the default mixer is on the card '$ctl', audio.output on '$want'"
echo "ok: alsa-lib takes asound.conf, the default card is the one of audio.output"
