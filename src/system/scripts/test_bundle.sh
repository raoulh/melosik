#!/bin/sh
# Runs in the RAUC container: a bundle made by bundle.sh is accepted with its own certificate
# only; an unsigned, foreign-signed or truncated bundle is refused before anything is read.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
conf=$here/../board/pico-ultra-w/rootfs-overlay/etc/rauc/system.conf
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() { echo "FAILED: $*"; exit 1; }
refused() {  # refused <what> <bundle> <reason> [rauc option]
    if rauc info --keyring="$t/a.cert" ${4:+"$4"} "$2" >"$t/out" 2>&1; then fail "$1 accepted"; fi
    grep -qiF -- "$3" "$t/out" || fail "$1 refused, but not for '$3': $(cat "$t/out")"
    echo "ok: $1 refused"
}

for k in a b; do
    openssl req -x509 -newkey rsa:2048 -nodes -keyout "$t/$k.key" -out "$t/$k.cert" \
        -days 60 -subj "/CN=test $k" 2>/dev/null
done
mkdir -p "$t/flash" "$t/root/etc"
echo test >"$t/root/etc/hostname"
mksquashfs "$t/root" "$t/flash/rootfs.img" -quiet -noappend >/dev/null
head -c 65536 /dev/urandom >"$t/flash/boot.img"

sh "$here/bundle.sh" "$t/flash" 0.12.0+g0123abcd "$t/a.cert" "$t/a.key" "$t/good.raucb" >/dev/null
rauc info --keyring="$t/a.cert" --output-format=shell "$t/good.raucb" >"$t/info" 2>/dev/null ||
    fail "signed bundle refused"
want=$(sed -n 's/^compatible=//p' "$conf")
grep -qxF "RAUC_MF_COMPATIBLE='$want'" "$t/info" || fail "bundle compatible is not '$want'"
grep -qxF "RAUC_MF_FORMAT='verity'" "$t/info" || fail "bundle is not verity"
grep -qxF "RAUC_MF_VERSION='0.12.0+g0123abcd'" "$t/info" || fail "bundle version lost"
for img in boot rootfs; do
    grep -q "^RAUC_IMAGE_CLASS_[0-9]*='$img'" "$t/info" || fail "no $img image in the bundle"
done
echo "ok: signed bundle accepted"

# The squashfs starts the bundle and names its compressor at byte 20 (16 bits, little-endian).
id=$(od -An -tu2 -j20 -N2 "$t/good.raucb" | tr -d ' ')
case $id in
    1) comp=ZLIB ;;
    4) comp=XZ ;;
    6) comp=ZSTD ;;
    *) fail "unknown squashfs compressor $id" ;;
esac
grep -qx "CONFIG_SQUASHFS_$comp=y" "$here/../board/pico-ultra-w/melosik.config" ||
    fail "bundle compressed with $comp, which melosik.config does not ask for"
echo "ok: the kernel reads the $comp bundle"

sh "$here/bundle.sh" "$t/flash" 0.12.0+g0123abcd "$t/b.cert" "$t/b.key" "$t/foreign.raucb" >/dev/null
refused "bundle signed by another key" "$t/foreign.raucb" "signature verification failed"

mkdir "$t/plain"
cp "$t/flash/boot.img" "$t/flash/rootfs.img" "$t/plain/"
mksquashfs "$t/plain" "$t/unsigned.raucb" -quiet -noappend >/dev/null
refused "unsigned bundle" "$t/unsigned.raucb" "Signature size is 0"

size=$(stat -c %s "$t/good.raucb")
head -c $((size - 64)) "$t/good.raucb" >"$t/truncated.raucb"
refused "truncated signature" "$t/truncated.raucb" "exceeds bundle size"

# The board's system.conf, keyring aside, takes only verity bundles.
mkdir "$t/plain-content"
cp "$t/flash/boot.img" "$t/flash/rootfs.img" "$t/plain-content/"
printf '[update]\ncompatible=%s\nversion=1.0.0\n\n[bundle]\nformat=plain\n\n[image.boot]\nfilename=boot.img\n\n[image.rootfs]\nfilename=rootfs.img\n' \
    "$want" >"$t/plain-content/manifest.raucm"
rauc bundle --cert="$t/a.cert" --key="$t/a.key" "$t/plain-content" "$t/plain.raucb" >/dev/null 2>&1 ||
    fail "rauc bundle made no plain bundle"
rauc info --keyring="$t/a.cert" "$t/plain.raucb" >/dev/null 2>&1 || fail "plain bundle refused without the board config"
sed "s|^data-directory=.*|data-directory=$t/rauc|" "$conf" >"$t/system.conf"
refused "plain bundle" "$t/plain.raucb" "Bundle format 'plain' not allowed" "--conf=$t/system.conf"

if sh "$here/bundle.sh" "$t/flash" '1.0;reboot' "$t/a.cert" "$t/a.key" "$t/bad.raucb" \
    >/dev/null 2>&1; then fail "bundle.sh took a version with a shell character"; fi
echo "ok: shell characters in the version refused"
