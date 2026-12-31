#!/usr/bin/env bash
# usage: build-image.sh <armv7 melosik binary> <RAUC keyring certificate> <version>
# Runs in the SDK container: kernel, U-Boot and Wi-Fi modules with the SDK toolchain, then the
# Buildroot rootfs, then the flash set in $MELOSIK_OUT/flash.
set -euo pipefail
bin=$1 keyring=$2 version=$3
: "${MELOSIK_OUT:?}" "${MELOSIK_SDK:?}" "${MELOSIK_BUILDROOT:?}"
jobs=${MELOSIK_JOBS:-16}
here=$(cd "$(dirname "$0")" && pwd)
ext=$(cd "$here/../.." && pwd)
sdk=$MELOSIK_SDK/sysdrv
cross=$MELOSIK_SDK/tools/linux/toolchain/arm-rockchip830-linux-uclibcgnueabihf/bin/arm-rockchip830-linux-uclibcgnueabihf-
dts=rv1106g-melosik-pico-ultra-w
[ -f "$bin" ] || { echo "no binary: $bin" >&2; exit 2; }
[ -f "$keyring" ] || { echo "no keyring: $keyring" >&2; exit 2; }
notices=$(dirname "$bin")/NOTICES.txt
for f in "$notices" "$(dirname "$bin")/NOTICES-std.txt"; do
    [ -s "$f" ] || { echo "no licence notices: $f" >&2; exit 2; }
done
bridge=$MELOSIK_OUT/bridge
[ -s "$bridge/SHA256SUMS" ] || { echo "no bridge firmware: $bridge" >&2; exit 2; }
mkdir -p "$MELOSIK_OUT"
cd "$MELOSIK_OUT"
# They describe the previous image: if this build fails, nothing must take them for its own.
rm -rf legal legal-new sources
export CCACHE_DIR=${BR_CACHE_DIR:-$MELOSIK_OUT/ccache}

# The SDK trees are read-only in the image and both builds write next to their sources.
rsync -a --delete "$sdk/source/kernel/" kernel-src/
cp "$here/$dts.dts" kernel-src/arch/arm/boot/dts/
cp "$here/melosik.config" kernel-src/arch/arm/configs/
cp "$here/logo_linux_clut224.ppm" kernel-src/drivers/video/logo/
kmake() { make -C kernel-src O="$MELOSIK_OUT/kernel" ARCH=arm CROSS_COMPILE="$cross" "$@"; }
kmake luckfox_rv1106_linux_defconfig rv1106-bt.config melosik.config
grep '^CONFIG_' "$here/melosik.config" | while read -r opt; do
    grep -qxF "$opt" kernel/.config || { echo "kernel .config lacks $opt" >&2; exit 1; }
done
kmake -j"$jobs" "$dts.img" BOOT_ITS="$MELOSIK_OUT/kernel-src/boot.its"
# The logo compiled in must be ours: the SDK's own file has the same name. Only the comment that
# names the source file may differ.
logo_diff=$(kernel/drivers/video/logo/pnmtologo -t clut224 -n logo_linux_clut224 \
    "$here/logo_linux_clut224.ppm" | diff -I 'automatically generated from' - \
    kernel/drivers/video/logo/logo_linux_clut224.c) ||
    { echo "the kernel does not hold logo_linux_clut224.ppm: $(echo "$logo_diff" | head -3)" >&2; exit 1; }
[ kernel/drivers/video/logo/logo_linux_clut224.o -nt kernel/drivers/video/logo/logo_linux_clut224.c ] ||
    { echo "the kernel was not built with its logo" >&2; exit 1; }
# For the host check of the device tree against the board config.
kernel/scripts/dtc/dtc -q -I dtb -O dts "kernel/arch/arm/boot/dts/$dts.dtb" >board.dts
cp kernel-src/include/uapi/linux/input-event-codes.h .
kmake -j"$jobs" modules
rm -rf kmod
kmake INSTALL_MOD_PATH="$MELOSIK_OUT/kmod" INSTALL_MOD_STRIP=1 modules_install
kver=$(cat kernel/include/config/kernel.release)

rsync -a --delete "$sdk/source/uboot/" uboot-src/
# rsync has just put back any file an earlier build patched.
for p in "$here"/uboot/*.patch; do
    [ -e "$p" ] || continue
    patch -p1 -s --fuzz=0 --no-backup-if-mismatch -d uboot-src <"$p"
done
# Without this patch U-Boot boots the same slot whatever BOOT_ORDER says.
grep -qF 'env_get("boot_part")' uboot-src/u-boot/arch/arm/mach-rockchip/fit.c ||
    { echo "U-Boot lacks the boot_part patch" >&2; exit 1; }
(
    cd uboot-src/u-boot
    cp "$here/uboot/melosik.config" configs/melosik.config
    make luckfox_rv1106_uboot_defconfig rk-emmc.config rv1106-luckfox-rgb-reset.config melosik.config
    # A fragment line that Kconfig drops (unmet dependency) would change the env layout silently.
    grep '^CONFIG_' "$here/uboot/melosik.config" | while read -r opt; do
        grep -qxF "$opt" .config || { echo "U-Boot .config lacks $opt" >&2; exit 1; }
    done
    ./make.sh --spl-new CROSS_COMPILE="$cross"
)

# The driver Makefile asks for -j$(nproc); GNU nproc honours OMP_NUM_THREADS.
rsync -a --delete "$sdk/drv_ko/wifi/aic8800dc/" wifi-src/
OMP_NUM_THREADS=$jobs make -C kernel M="$MELOSIK_OUT/wifi-src" ARCH=arm CROSS_COMPILE="$cross" \
    CONFIG_AIC_FW_PATH=/lib/firmware/aic8800dc modules
mkdir -p "kmod/lib/modules/$kver/extra"
for m in aic8800_bsp aic8800_fdrv aic8800_btlpm; do
    "${cross}strip" --strip-debug -o "kmod/lib/modules/$kver/extra/$m.ko" "wifi-src/$m/$m.ko"
done
/sbin/depmod -b "$MELOSIK_OUT/kmod" "$kver"

br() {
    make -C "$MELOSIK_BUILDROOT" O="$MELOSIK_OUT/buildroot" BR2_EXTERNAL="$ext" \
        BR2_JLEVEL="$jobs" MELOSIK_BINARY="$bin" MELOSIK_KERNEL_OUT="$MELOSIK_OUT" \
        MELOSIK_WIFI_FW="$MELOSIK_OUT/wifi-src/aic8800dc_fw" MELOSIK_KEYRING="$keyring" \
        MELOSIK_VERSION="$version" MELOSIK_NOTICES="$notices" MELOSIK_BRIDGE="$bridge" "$@"
}
br melosik_pico_ultra_w_defconfig
# The app is a prebuilt binary: Buildroot cannot see it change.
br melosik-dirclean
# Buildroot does not see a change of the BusyBox fragment or of its patches either.
br busybox-dirclean
# Before the build: its post-build script reads the licences of the packages.
legal_start=$SECONDS
br legal-info
legal_time=$((SECONDS - legal_start))
br

# Kconfig silently drops a fragment line whose dependency is off; the board's init scripts rely on these.
bbcfg=$(ls buildroot/build/busybox-*/.config)
[ "$(echo "$bbcfg" | wc -l)" = 1 ] || { echo "not exactly one BusyBox .config: $bbcfg" >&2; exit 1; }
while IFS= read -r line; do
    case "$line" in CONFIG_*=* | "# CONFIG_"*" is not set") ;; *) continue ;; esac
    grep -qxF -- "$line" "$bbcfg" || { echo "busybox.fragment: $line is not in $bbcfg" >&2; exit 1; }
done <"$here/busybox.fragment"
for p in "$ext"/patches/busybox/*.patch; do
    [ -e "$p" ] || continue
    grep -qxF -- "$p" "$(dirname "$bbcfg")/.applied_patches_list" ||
        { echo "BusyBox was built without $p" >&2; exit 1; }
done

rm -rf rootfs-tree && unsquashfs -q -d rootfs-tree buildroot/images/rootfs.squashfs >/dev/null
unsquashfs -lln buildroot/images/rootfs.squashfs >rootfs.list
# MELOSIK_OUT is the container path; bin/build maps /cache back to scratch/cache.
echo "summary: image $MELOSIK_OUT/flash"
echo "summary: licences $MELOSIK_OUT/legal, $(sed -n '/^COMPONENTS$/,/^END$/p' legal/LICENCES.txt |
    grep -c ' | ') components, gathered in $legal_time s"
for f in boot.img rootfs.img; do
    echo "summary: $f $(du -k --apparent-size "flash/$f" | cut -f1) KiB"
done
