#!/usr/bin/env bash
# usage: src/system/scripts/sources.sh <worktree>
# Gathers the sources to publish with the board image last built from <worktree>, in the
# sources/ folder of its output. Large and slow: no build runs it.
set -euo pipefail

fail() { echo "FAILED: sources: $*" >&2; exit 1; }

rows_of() {  # rows_of <section> <file>: "<name> <version>" of each row
    sed -n "/^$1\$/,/^END\$/{/^  note: /d;s/ | .*//p}" "$2"
}

# Runs in the SDK container, where the SDK trees and Buildroot are.
gather() {
    local out=$MELOSIK_OUT/sources legal=$MELOSIK_OUT/legal
    local info=$MELOSIK_OUT/buildroot/legal-info sdk=$MELOSIK_SDK/sysdrv
    local rows name version from side f
    pack() {  # pack <folder> <archive name>
        [ -d "$1" ] || fail "no folder $1"
        tar --sort=name --owner=0 --group=0 --numeric-owner -C "$(dirname "$1")" -cf - \
            "$(basename "$1")" | xz -T"${MELOSIK_JOBS:-4}" >"$out/$2.tar.xz"
    }
    mkdir -p "$out/packages"

    rows=$(rows_of COMPONENTS "$legal/LICENCES.txt")
    [ -n "$rows" ] || fail "no component in LICENCES.txt"
    while read -r name version; do
        case $name in
            linux) pack "$sdk/source/kernel" "$name-$version" ;;
            u-boot) pack "$sdk/source/uboot" "$name-$version" ;;
            aic8800-driver) pack "$sdk/drv_ko/wifi/aic8800dc" "$name-$version" ;;
            buildroot) pack "$MELOSIK_BUILDROOT" "$name-$version" ;;
            # The first two lie in the folders of U-Boot and of the driver, the next two in the
            # archive of this repository; the README says where the last one is.
            rockchip-rkbin | aic8800-firmware | melosik | melosik-bridge | rust-std) ;;
            *)
                from=
                for side in sources host-sources; do
                    f=$info/$side/$name${version:+-$version}
                    if [ -n "$(ls -A "$f" 2>/dev/null)" ]; then
                        from=$f
                        break
                    fi
                done
                [ -n "$from" ] || fail "no source of $name $version in legal-info"
                cp -rL "$from" "$out/packages/"
                ;;
        esac
    done <<<"$rows"
}

readme() {  # readme <version> <commit> <Dockerfile> <rust version> <crates of our folders>
    local sdk_url sdk_commit name version folder
    sdk_url=$(sed -n 's/.*git remote add origin \([^ ]*\).*/\1/p' <<<"$3")
    sdk_commit=$(sed -n 's/^ARG SDK_COMMIT=//p' <<<"$3")
    [ -n "$sdk_url" ] && [ -n "$sdk_commit" ] || fail "no SDK repository or commit in the Dockerfile"
    cat <<README
Sources of the Melosik board image $1

Melosik: https://github.com/raoulh/melosik
commit $2

legal/                    the licence list of the image and its notices
melosik-*.tar.gz          Melosik at that commit: the app, the bridge firmware, the board files
linux-*.tar.xz            the kernel, as the SDK ships it
u-boot-*.tar.xz           U-Boot and the Rockchip programs (rkbin), as the SDK ships them
aic8800-driver-*.tar.xz   the Wi-Fi driver and its firmware, as the SDK ships them
buildroot-*.tar.xz        Buildroot, which builds the packages
packages/                 archive and patches of each package, as Buildroot applied them
crates/                   the Rust libraries of the app, of the bridge firmware and of its tool,
                          as published on crates.io
SHA256SUMS                checksums of all these files

The SDK is $sdk_url
commit $sdk_commit
  linux            sysdrv/source/kernel
  u-boot           sysdrv/source/uboot
  aic8800-driver   sysdrv/drv_ko/wifi/aic8800dc

What Melosik adds to them is in its own archive, folder src/system/board/pico-ultra-w:
  linux            rv1106g-melosik-pico-ultra-w.dts, melosik.config, logo_linux_clut224.ppm
  u-boot           uboot/*.patch, uboot/melosik.config
  packages         src/system/configs, src/system/package, src/system/patches, busybox.fragment
build-image.sh, in the same folder, applies them and runs the whole build.

The Rust standard library is not modified. Its sources:
https://static.rust-lang.org/dist/rustc-$4-src.tar.xz
README
    [ -n "$5" ] || return 0
    printf '\n%s\n%s\n' "These Rust libraries are not in crates/: the image holds a copy modified by Melosik. The" \
        "sources of the copy are in melosik-$1.tar.gz:"
    while read -r name version folder; do
        echo "  $name $version   melosik-$1/$folder"
    done <<<"$5"
}

if [ "${1:-}" = --gather ]; then
    gather
    exit
fi

[ $# -eq 1 ] && [ -d "$1" ] || { echo "usage: $(basename "$0") <worktree>" >&2; exit 2; }
wt=$(readlink -f "$1")
# shellcheck source=../../../bin/lib/common.sh
. "$wt/bin/lib/common.sh"
# shellcheck source=../../../bin/lib/image.sh
. "$wt/bin/lib/image.sh"

built=$SCRATCH/cache/image/$(basename "$wt")
out=$built/sources
list=$built/legal/LICENCES.txt
[ -s "$list" ] || fail "no $list: build the image first"
version=$(rows_of COMPONENTS "$list" | sed -n 's/^melosik //p')
rust=$(rows_of COMPONENTS "$list" | sed -n 's/^rust-std //p')
[ -n "$version" ] && [ -n "$rust" ] || fail "no version of melosik or of rust-std in $list"

case $version in
    *.dirty) fail "the image $version was built from modified files: no commit holds its sources" ;;
    *+g*) ;;
    *) fail "the image version $version names no commit" ;;
esac
commit=$(git -C "$wt" rev-parse -q --verify "${version##*+g}^{commit}") ||
    fail "the commit of the image $version is not in this repository"
[ -z "$(git -C "$wt" status --porcelain --untracked-files=no)" ] ||
    fail "tracked files of $wt are modified"
# The SDK and Buildroot come from the container of the worktree, not from the one of the image.
git -C "$wt" diff --quiet "$commit" HEAD -- src/system/container ||
    fail "the container changed since the image $version: build the image again"
dockerfile=$(git -C "$wt" show "$commit:src/system/container/Dockerfile")

start=$SECONDS
rm -rf "$out"
mkdir -p "$out/crates" "$out/legal"
cp "$built"/legal/*.txt "$out/legal/"
git -C "$wt" archive --format=tar.gz --prefix="melosik-$version/" \
    -o "$out/melosik-$version.tar.gz" "$commit"
ours=$(python3 -I "$(dirname "$0")/crates.py" --archive "$out/melosik-$version.tar.gz" \
    --cache "$SCRATCH/cache/cargo/registry/cache" --out "$out/crates" \
    "src/app=$out/legal/NOTICES.txt" "src/bridge=$out/legal/NOTICES-bridge-firmware.txt" \
    "src/bridge=$out/legal/NOTICES-bridge-tool.txt")
sq_sdk "$wt" bash scripts/sources.sh --gather
readme "$version" "$commit" "$dockerfile" "$rust" "$ours" >"$out/README.txt"
# Written last: a run cut short leaves no SHA256SUMS.
sums=$(cd "$out" && find . -type f -print0 | sort -z | xargs -0 sha256sum)
echo "$sums" >"$out/SHA256SUMS"
echo "summary: sources $out, commit $commit, $(du -sh --apparent-size "$out" | cut -f1)," \
    "$(find "$out/packages" -mindepth 1 -maxdepth 1 | wc -l) packages," \
    "$(find "$out/crates" -type f | wc -l) crates, $(sq_duration $((SECONDS - start)))"
