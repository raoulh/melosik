#!/bin/sh
# version.sh in a small repository: what must move the version, and what must not.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
b=$d/src/bridge
fail=0
version() { sh "$b/version.sh"; }
# name, moves|stays: the version against the one of the previous case.
check() {
    now=$(version)
    case $2 in
        moves) [ "$now" != "$last" ] || { echo "FAILED: version: $1: still $now"; fail=1; } ;;
        stays) [ "$now" = "$last" ] || { echo "FAILED: version: $1: $last became $now"; fail=1; } ;;
    esac
    last=$now
}

mkdir -p "$b/core/src" "$b/firmware/src" "$b/update/src" "$b/.cargo"
cp "$here/version.sh" "$b/"
printf '[workspace.package]\nedition = "2024"\nversion = "1.2.3"\n\n[x]\nversion = "9"\n' >"$b/Cargo.toml"
echo lock >"$b/Cargo.lock"
echo target >"$b/.cargo/config.toml"
echo core >"$b/core/src/lib.rs"
echo main >"$b/firmware/src/main.rs"
echo tool >"$b/update/src/main.rs"
echo '*.tmp' >"$d/.gitignore"
git -C "$d" init -q
git -C "$d" add .
git -C "$d" -c user.name=t -c user.email=t@localhost -c commit.gpgsign=false commit -qm one

last=$(version)
echo "$last" | grep -Eqx '1\.2\.3\+[0-9a-f]{12}' || { echo "FAILED: version: bad form $last"; fail=1; }
check again stays
echo other >"$b/update/src/main.rs"
echo text >"$b/README.md"
echo app >"$d/app.rs"
echo x >"$b/firmware/src/x.tmp"
check "files outside the firmware" stays
echo other >"$b/firmware/src/main.rs"
check "firmware source" moves
git -C "$d" add .
git -C "$d" -c user.name=t -c user.email=t@localhost -c commit.gpgsign=false commit -qm two
check "same source, committed" stays
echo more >"$b/core/src/more.rs"
check "new file" moves
mv "$b/core/src/more.rs" "$b/core/src/again.rs"
check "renamed file" moves
rm "$b/core/src/again.rs"
rm "$b/core/src/lib.rs"
check "deleted file" moves
echo other >"$b/Cargo.lock"
check "dependencies" moves
sed -i 's/1\.2\.3/1.2.4/' "$b/Cargo.toml"
check number moves
sed -i '/^version/d' "$b/Cargo.toml"
! version 2>/dev/null || { echo "FAILED: version: no error without a number"; fail=1; }
[ $fail -ne 0 ] || echo "firmware version: ok"
exit $fail
