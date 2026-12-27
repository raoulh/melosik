#!/bin/sh
# Draws the boot logo of the kernel from the project's SVG. Its result is committed: the build
# container has neither Inkscape nor ImageMagick. Needs both.
# usage: boot_logo.sh [width]
set -eu
width=${1:-360}
here=$(cd "$(dirname "$0")" && pwd)
svg=$here/../../../logo/svg/transparent/melosik-horizontal-blanc-ambre.svg
ppm=$here/../board/pico-ultra-w/logo_linux_clut224.ppm

png=$(mktemp --suffix=.png)
trap 'rm -f "$png"' EXIT
inkscape "$svg" --export-type=png --export-filename="$png" -w "$width" \
	--export-background='#000000' --export-background-opacity=1
# The kernel's converter takes a plain-text PPM of 224 colours at most.
magick "$png" -alpha off -depth 8 +dither -colors 224 -strip -compress none "ppm:$ppm"
