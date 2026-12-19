#!/bin/sh
# Buildroot post-build: $1 is the target tree. Kernel modules and Wi-Fi firmware come from the
# SDK build of build-image.sh; the writable parts of /etc are links into /data.
set -eu
t=$1
: "${MELOSIK_KERNEL_OUT:?run through build-image.sh}" "${MELOSIK_WIFI_FW:?}"
: "${MELOSIK_KEYRING:?}" "${MELOSIK_VERSION:?}"
mkdir -p "$t/lib/modules" "$t/lib/firmware/aic8800dc"
cp -a "$MELOSIK_KERNEL_OUT/kmod/lib/modules/." "$t/lib/modules/"
find "$t/lib/modules" -maxdepth 2 \( -name build -o -name source \) -type l -exec rm -f {} +
cp -a "$MELOSIK_WIFI_FW/." "$t/lib/firmware/aic8800dc/"

link() { rm -rf "$t$2"; mkdir -p "$(dirname "$t$2")"; ln -s "$1" "$t$2"; }
link /data/etc/localtime /etc/localtime
link /data/etc/timezone /etc/timezone
link /data/etc/dropbear /etc/dropbear
link /data/etc/ssh-root /root/.ssh
link /data/var/lib/seedrng /var/lib/seedrng

# Public certificate only: the signing key never enters the build tree.
install -D -m 0644 "$MELOSIK_KEYRING" "$t/etc/rauc/keyring.pem"
mkdir -p "$t/etc/melosik"
printf '%s\n' "$MELOSIK_VERSION" >"$t/etc/melosik/version"
