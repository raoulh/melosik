#!/bin/sh
# Buildroot post-image: the flash set in the Luckfox tool layout (one image per partition,
# offsets in partitions.txt), and the licences of what it holds.
set -eu
: "${MELOSIK_KERNEL_OUT:?run through build-image.sh}"
img=$BINARIES_DIR
board=$BR2_EXTERNAL_MELOSIK_PATH/board/pico-ultra-w
out=$MELOSIK_KERNEL_OUT/flash
rm -rf "$out" && mkdir -p "$out"
u=$MELOSIK_KERNEL_OUT/uboot-src/u-boot
cp "$u"/*_download_v*.bin "$out/download.bin"
cp "$u"/*_idblock_v*.img "$out/idblock.img"
cp "$u/uboot.img" "$out/uboot.img"
cp "$MELOSIK_KERNEL_OUT/kernel/boot.img" "$out/boot.img"
cp "$img/rootfs.squashfs" "$out/rootfs.img"
python3 "$BR2_EXTERNAL_MELOSIK_PATH/scripts/image.py" env "$board/env.txt" "$out"
rm -rf "$MELOSIK_KERNEL_OUT/legal"
mv "$MELOSIK_KERNEL_OUT/legal-new" "$MELOSIK_KERNEL_OUT/legal"
