#!/bin/sh
# Buildroot post-build: $1 is the target tree. Kernel modules and Wi-Fi firmware come from the
# SDK build of build-image.sh; the writable parts of /etc are links into /data.
set -eu
t=$1
: "${MELOSIK_KERNEL_OUT:?run through build-image.sh}" "${MELOSIK_WIFI_FW:?}"
: "${MELOSIK_KEYRING:?}" "${MELOSIK_VERSION:?}" "${MELOSIK_NOTICES:?}" "${MELOSIK_BRIDGE:?}"
: "${MELOSIK_BUILDROOT:?}"
ext=$(cd "$(dirname "$0")/../.." && pwd)
# The mount point of the data partition: git does not keep an empty directory in the overlay.
mkdir -p "$t/data" "$t/lib/modules" "$t/lib/firmware/aic8800dc"
cp -a "$MELOSIK_KERNEL_OUT/kmod/lib/modules/." "$t/lib/modules/"
find "$t/lib/modules" -maxdepth 2 \( -name build -o -name source \) -type l -exec rm -f {} +
cp -a "$MELOSIK_WIFI_FW/." "$t/lib/firmware/aic8800dc/"

link() { rm -rf "$t$2"; mkdir -p "$(dirname "$t$2")"; ln -s "$1" "$t$2"; }
link /data/etc/localtime /etc/localtime
link /data/etc/timezone /etc/timezone
link /data/etc/dropbear /etc/dropbear
link /data/etc/ssh-root /root/.ssh
link /data/var/lib/seedrng /var/lib/seedrng

# Appended here rather than a whole inittab in the overlay, which would undo Buildroot's own
# edits. The tree is reused from one build to the next.
sed -i '/melosik\/supervise$/d' "$t/etc/inittab"
echo 'null::respawn:/usr/libexec/melosik/supervise' >>"$t/etc/inittab"

install -D -m 0755 "$MELOSIK_BRIDGE/melosik-bridge" "$t/usr/bin/melosik-bridge"
rm -rf "$t/usr/lib/melosik/bridge"
mkdir -p "$t/usr/lib/melosik/bridge"
for f in melosik-bridge-grb.uf2 melosik-bridge-rgb.uf2 version SHA256SUMS; do
    install -m 0644 "$MELOSIK_BRIDGE/$f" "$t/usr/lib/melosik/bridge/$f"
done

# Public certificate only: the signing key never enters the build tree.
install -D -m 0644 "$MELOSIK_KEYRING" "$t/etc/rauc/keyring.pem"
mkdir -p "$t/etc/melosik"
printf '%s\n' "$MELOSIK_VERSION" >"$t/etc/melosik/version"
# RAUC refuses a bundle older than the running system (semver, the part after "+" ignored).
case $MELOSIK_VERSION in
    *[!0-9A-Za-z.+-]*) echo "bad version: $MELOSIK_VERSION" >&2; exit 1 ;;
    [0-9]*.[0-9]*.[0-9]*) ;;
    *) echo "bad version: $MELOSIK_VERSION" >&2; exit 1 ;;
esac
sed -i -e '/^min-bundle-version=/d' -e "/^\[system\]\$/a min-bundle-version=$MELOSIK_VERSION" \
    "$t/etc/rauc/system.conf"

# The licences ask for their texts with every copy of the programs: the same files go beside the
# flash set and into the image. Last, once every file of the tree is in place. post-image.sh gives
# the folder its name, with the flash set it describes.
legal=$MELOSIK_KERNEL_OUT/legal-new
rm -rf "$legal"
mkdir -p "$legal"
cp "$MELOSIK_NOTICES" "$(dirname "$MELOSIK_NOTICES")/NOTICES-std.txt" "$legal/"
for f in firmware tool; do
    cp "$MELOSIK_BRIDGE/NOTICES-$f.txt" "$legal/NOTICES-bridge-$f.txt"
done
# Buildroot's own Python: the one of the build container is too old for tomllib.
"${HOST_DIR:+$HOST_DIR/bin/}python3" -I "$ext/scripts/legal.py" --tree "$t" \
    --legal-info "$MELOSIK_KERNEL_OUT/buildroot/legal-info" \
    --packages-files "$MELOSIK_KERNEL_OUT/buildroot/build/packages-file-list.txt" \
    --parts "$ext/legal/legal.toml" --notices "$legal" --dockerfile "$ext/container/Dockerfile" \
    --version "$MELOSIK_VERSION" --root "kernel=$MELOSIK_KERNEL_OUT/kernel-src" \
    --root "uboot=$MELOSIK_KERNEL_OUT/uboot-src" --root "buildroot=$MELOSIK_BUILDROOT" \
    --root "repo=$ext/../.." --out "$legal/LICENCES.txt"
rm -rf "$t/usr/share/doc/melosik"
mkdir -p "$t/usr/share/doc/melosik"
for f in "$legal"/*.txt; do
    gzip -9nc "$f" >"$t/usr/share/doc/melosik/${f##*/}.gz"
done
