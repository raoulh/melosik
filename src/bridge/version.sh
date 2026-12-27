#!/bin/sh
# usage: version.sh
# Version of the firmware: the one of the workspace, then a hash of the files it is built from.
# It moves when the firmware may have moved, not with each image, so that a board already up to
# date writes nothing.
set -eu
export LC_ALL=C
cd "$(dirname "$0")"
number=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
[ -n "$number" ] || { echo "no version in $PWD/Cargo.toml" >&2; exit 1; }
# A file not committed yet counts too; one deleted from the tree is still listed by git.
files=$(git ls-files -co --exclude-standard -- core firmware .cargo Cargo.toml Cargo.lock | sort)
[ -n "$files" ] || { echo "no firmware sources in $PWD" >&2; exit 1; }
hash=$(printf '%s\n' "$files" | while IFS= read -r f; do
    [ ! -f "$f" ] || sha256sum "$f"
done | sha256sum)
printf '%s+%.12s\n' "$number" "$hash"
