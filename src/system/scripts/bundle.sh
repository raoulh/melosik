#!/bin/sh
# usage: bundle.sh <flash dir> <version> <certificate> <key> <bundle>
# Runs in the RAUC container: a verity bundle of boot.img and rootfs.img, signed, then checked
# against the certificate it was signed with.
set -eu
flash=$1 version=$2 cert=$3 key=$4 out=$5
conf=$(dirname "$0")/../board/pico-ultra-w/rootfs-overlay/etc/rauc/system.conf
compatible=$(sed -n 's/^compatible=//p' "$conf")
[ -n "$compatible" ] || { echo "no compatible in $conf" >&2; exit 2; }
case $version in *[!A-Za-z0-9._+-]*|'') echo "bad version: $version" >&2; exit 2 ;; esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/content"
cp "$flash/boot.img" "$flash/rootfs.img" "$work/content/"
cat >"$work/content/manifest.raucm" <<MANIFEST
[update]
compatible=$compatible
version=$version

[bundle]
format=verity

[image.boot]
filename=boot.img

[image.rootfs]
filename=rootfs.img
MANIFEST
rm -f "$out"
# The board kernel does not read mksquashfs's default, zlib.
rauc bundle --mksquashfs-args="-comp zstd" \
    --cert="$cert" --key="$key" --keyring="$cert" "$work/content" "$out"
rauc info --keyring="$cert" "$out" >/dev/null
echo "summary: bundle $out $(du -k --apparent-size "$out" | cut -f1) KiB, version $version"
