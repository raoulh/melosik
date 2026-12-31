#!/usr/bin/env python3
"""crates.py and sources.sh on a small repository made here, without container nor network: the
sources published are those of the image, or the script stops and says which one is not.

The steps of the image build that keep legal/ and sources/ in step with flash/ are run here too.
"""
import hashlib
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True
from test_legal import put, sub  # noqa: E402

BOARD = HERE.parent / "board/pico-ultra-w"
NAME = "SQ-1-melosik"
INDEX = "cache/cargo/registry/cache/index.crates.io-0"
CRATES = {"app-lib": "1.0.0", "both": "2.0.0", "bridge-lib": "3.0.0", "tool-lib": "4.0.0"}
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
OURS = 'name = "ours"\nversion = "1.19.1"\n'
COMMON_SH = 'SCRATCH=$(dirname "$wt")/scratch\nsq_duration() { echo "$1 s"; }\n'
# The container of the image build, replaced by the same variables on local folders.
IMAGE_SH = """sq_sdk() {
    local top; top=$(dirname "$1")
    [ "$*" = "$1 bash scripts/sources.sh --gather" ] || return 9
    MELOSIK_OUT=$top/scratch/cache/image/$(basename "$1") MELOSIK_SDK=$top/sdk MELOSIK_JOBS=1 \\
        MELOSIK_BUILDROOT=$top/buildroot bash "$SOURCES_SH" --gather
}
"""
ENV = {**{k: v for k, v in os.environ.items() if not k.startswith("GIT_")}, "GIT_CONFIG_GLOBAL": os.devnull,
       "GIT_CONFIG_NOSYSTEM": "1", "SOURCES_SH": str(HERE / "sources.sh")}


def crate(name):
    return f"the published crate {name}\n".encode()


def lock(*names, own=""):
    rows = [f'[[package]]\nname = "{n}"\nversion = "{CRATES[n]}"\nsource = "{REGISTRY}"\n'
            f'checksum = "{hashlib.sha256(crate(n)).hexdigest()}"\n' for n in names]
    return "version = 4\n\n" + "\n".join(rows + ([f"[[package]]\n{own}"] if own else []))


def notices(*rows):
    return "Notices.\n\nCRATES\n" + "".join(f"{row} | MIT | [1]\n" for row in rows) + "END\n[1] Text\n"


def git(wt, *args):
    return subprocess.run(["git", "-C", wt, "-c", "user.name=test", "-c", "user.email=test@example.org", *args],
                          env=ENV, check=True, capture_output=True, text=True).stdout.strip()


def commit(wt):
    git(wt, "add", ".")
    git(wt, "commit", "-q", "-m", "change")
    return git(wt, "rev-parse", "HEAD")


def listed(top, version):
    """The list of an image: its version is that of melosik."""
    rows = ["aic8800-driver 1", "aic8800-firmware 1", "buildroot 1", "evtest 1.36", "linux 5",
            f"melosik {version}", "melosik-bridge 1", "rockchip-rkbin 1", "rust-std 1.100.1", "u-boot 2017"]
    put(top / f"scratch/cache/image/{NAME}/legal/LICENCES.txt",
        "COMPONENTS\n" + "".join(f"{row} | MIT | rootfs.img | x | [1]\n" for row in rows)
        + "  note: a note | and no row\nEND\n")


def make(top):
    """A repository, the output of its image and a Cargo cache, as sources.sh finds them."""
    wt, image = top / NAME, top / f"scratch/cache/image/{NAME}"
    put(wt / "bin/lib/common.sh", COMMON_SH)
    put(wt / "bin/lib/image.sh", IMAGE_SH)
    put(wt / "src/system/container/Dockerfile", (HERE.parent / "container/Dockerfile").read_bytes())
    put(wt / "src/app/Cargo.toml", '[patch.crates-io]\nours = { path = "vendor/ours" }\n')
    put(wt / "src/app/Cargo.lock", lock("app-lib", "both", own=OURS))
    put(wt / "src/app/vendor/ours/Cargo.toml", f"[package]\n{OURS}")
    put(wt / "src/bridge/Cargo.toml", "[workspace]\n")
    put(wt / "src/bridge/Cargo.lock", lock("both", "bridge-lib", "tool-lib"))
    git(top, "init", "-q", str(wt))
    listed(top, f"0.1.0+g{commit(wt)[:12]}")
    put(image / "legal/NOTICES.txt", notices("app-lib 1.0.0", "both 2.0.0", "ours 1.19.1"))
    put(image / "legal/NOTICES-bridge-firmware.txt", notices("both 2.0.0", "bridge-lib 3.0.0"))
    put(image / "legal/NOTICES-bridge-tool.txt", notices("tool-lib 4.0.0"))
    put(image / "buildroot/legal-info/sources/evtest-1.36/evtest.tar.gz", "evtest\n")
    put(image / "sources/stale", "of another image\n")
    for name, version in CRATES.items():
        put(top / f"scratch/{INDEX}/{name}-{version}.crate", crate(name))
    # The published crate of the same version as our modified copy.
    put(top / f"scratch/{INDEX}/ours-1.19.1.crate", crate("ours"))
    for folder in ("sdk/sysdrv/source/kernel", "sdk/sysdrv/source/uboot", "sdk/sysdrv/drv_ko/wifi/aic8800dc",
                   "buildroot"):
        put(top / folder / "file", f"{folder}\n")
    return top


def run(top, *args):
    done = subprocess.run(["bash", str(HERE / "sources.sh"), *(args or [str(top / NAME)])], env=ENV,
                          capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr


def out_of(top):
    return top / f"scratch/cache/image/{NAME}/sources"


def cached(top, name):
    return top / f"scratch/{INDEX}/{name}-{CRATES[name]}.crate"


def recommit(top, path, old, new):
    """The image is that of a commit with one change."""
    sub(top / NAME / path, old, new)
    listed(top, f"0.1.0+g{commit(top / NAME)[:12]}")


def container_changed(top):
    put(top / NAME / "src/system/container/Dockerfile", "FROM scratch\n")
    commit(top / NAME)


def no_sdk_commit(top):
    recommit(top, "src/system/container/Dockerfile", "ARG SDK_COMMIT=", "ARG OTHER=")


def two_registries(top):
    recommit(top, "src/app/Cargo.lock", "version = 4\n",
             'version = 4\n\n[[package]]\nname = "both"\nversion = "2.0.0"\nsource = "registry+https://example.org"\n')


LEGAL = f"scratch/cache/image/{NAME}/legal"
BROKEN = {
    "empty cache": (lambda t: shutil.rmtree(t / "scratch/cache/cargo"),
                    "no source of the crate app-lib 1.0.0 in the Cargo cache"),
    "crate of the app with another checksum": (
        lambda t: put(cached(t, "app-lib"), "modified\n"), "the crate app-lib 1.0.0 of the Cargo cache does not match"),
    "crate of the bridge with another checksum": (
        lambda t: put(cached(t, "bridge-lib"), "modified\n"), "the crate bridge-lib 3.0.0 of the Cargo cache does not"),
    "crate of the tool absent": (lambda t: cached(t, "tool-lib").unlink(), "no source of the crate tool-lib 4.0.0"),
    "crate without a checksum": (lambda t: recommit(t, "src/bridge/Cargo.lock", "checksum", "other"),
                                 "the crate both 2.0.0 has no checksum in src/bridge/Cargo.lock"),
    "crate of two registries": (two_registries, "the crate both 2.0.0 is there twice in src/app/Cargo.lock"),
    "crate absent from Cargo.lock": (lambda t: put(t / LEGAL / "NOTICES-bridge-tool.txt", notices("app-lib 1.0.0")),
                                     "the crate app-lib 1.0.0 of NOTICES-bridge-tool.txt is not in src/bridge/Cargo.lock"),
    "notices without a crate": (lambda t: put(t / LEGAL / "NOTICES-bridge-tool.txt", notices()),
                                "no crate in NOTICES-bridge-tool.txt"),
    "our copy without a folder": (lambda t: recommit(t, "src/app/Cargo.toml", "vendor/ours", "vendor/gone"),
                                  "no src/app/vendor/gone/Cargo.toml at the commit of the image"),
    "our copy of another version": (lambda t: recommit(t, "src/app/vendor/ours/Cargo.toml", "1.19.1", "1.20.0"),
                                    "src/app/vendor/ours is not the crate ours 1.19.1"),
    "our copy not declared": (lambda t: recommit(t, "src/app/Cargo.toml", "ours =", "other ="),
                              "the crate ours 1.19.1 has no registry and no [patch] folder in src/app"),
    "no image": (lambda t: shutil.rmtree(t / LEGAL), "build the image first"),
    "list without melosik": (lambda t: sub(t / LEGAL / "LICENCES.txt", "\nmelosik ", "\nother "),
                             "no version of melosik or of rust-std"),
    "image of modified files": (lambda t: listed(t, "0.1.0+g0123456789ab.dirty"), "was built from modified files"),
    "image without a commit": (lambda t: listed(t, "0.1.0"), "names no commit"),
    "image of an unknown commit": (lambda t: listed(t, "0.1.0+g0123456789ab"), "is not in this repository"),
    "modified worktree": (lambda t: put(t / NAME / "src/bridge/Cargo.toml", ""), "are modified"),
    "container changed since": (container_changed, "the container changed since the image"),
    "Dockerfile without the SDK commit": (no_sdk_commit, "no SDK repository or commit in the Dockerfile"),
    "package without its archive": (
        lambda t: shutil.rmtree(t / f"scratch/cache/image/{NAME}/buildroot/legal-info/sources/evtest-1.36"),
        "no source of evtest 1.36 in legal-info"),
    "no kernel source": (lambda t: shutil.rmtree(t / "sdk/sysdrv/source/kernel"), "no folder"),
}


def check_good(top, fail):
    make(top)
    rc, out = run(top)
    if rc != 0 or "summary: sources " not in out:
        fail("good repository", out)
        return
    made, version = out_of(top), git(top / NAME, "rev-parse", "HEAD")[:12]
    archive = f"melosik-0.1.0+g{version}"
    crates = sorted(f.name for f in (made / "crates").iterdir())
    if crates != sorted(f"{name}-{version}.crate" for name, version in CRATES.items()):
        fail(f"crates/ holds {crates}", out)
    if f"  ours 1.19.1   {archive}/src/app/vendor/ours\n" not in (made / "README.txt").read_text(encoding="utf-8"):
        fail("the README does not say where our copy is", out)
    with tarfile.open(made / f"{archive}.tar.gz") as tar:
        if f"{archive}/src/app/vendor/ours/Cargo.toml" not in tar.getnames():
            fail("our copy is not where the README says", out)
    sums = dict(reversed(line.split("  ")) for line in (made / "SHA256SUMS").read_text().splitlines())
    files = {f"./{f.relative_to(made)}": hashlib.sha256(f.read_bytes()).hexdigest()
             for f in made.rglob("*") if f.is_file() and f.name != "SHA256SUMS"}
    if sums != files or "./packages/evtest-1.36/evtest.tar.gz" not in files or "./stale" in files:
        fail("SHA256SUMS is not that of the files gathered", "\n".join(sorted(files)))


def check_build_steps(top, fail):
    """legal/ is replaced with flash/, and a build that fails leaves neither legal/ nor sources/."""
    built, binaries = top / "built", top / "images"
    for rel in ("uboot-src/u-boot/a_download_v1.bin", "uboot-src/u-boot/a_idblock_v1.img",
                "uboot-src/u-boot/uboot.img", "kernel/boot.img", "legal-new/new", "legal/old", "flash/old"):
        put(built / rel, "x")
    put(binaries / "rootfs.squashfs", "x")
    done = subprocess.run(["sh", str(BOARD / "post-image.sh")], capture_output=True, text=True, env={
        **os.environ, "MELOSIK_KERNEL_OUT": str(built), "BINARIES_DIR": str(binaries),
        "BR2_EXTERNAL_MELOSIK_PATH": str(HERE.parent)})
    if done.returncode or os.listdir(built / "legal") != ["new"] or (built / "legal-new").exists() \
            or not (built / "flash/rootfs.img").is_file() or (built / "flash/old").exists():
        fail("post-image.sh: legal/ is not replaced with flash/", done.stdout + done.stderr)

    for rel in ("app/melosik", "app/NOTICES.txt", "app/NOTICES-std.txt", "keyring.pem"):
        put(top / rel, "x")
    put(built / "bridge/SHA256SUMS", "x")
    put(built / "sources/old", "x")
    # Without the SDK, the build stops at its first copy.
    done = subprocess.run(["bash", str(BOARD / "build-image.sh"), str(top / "app/melosik"), str(top / "keyring.pem"),
                           "0.1.0"], capture_output=True, text=True, env={
        **os.environ, "MELOSIK_OUT": str(built), "MELOSIK_SDK": str(top / "none"),
        "MELOSIK_BUILDROOT": str(top / "none")})
    if not done.returncode or (built / "legal").exists() or (built / "sources").exists():
        fail("build-image.sh: legal/ or sources/ of the previous image is left", done.stdout + done.stderr)


def main():
    failures = 0

    def fail(name, out):
        nonlocal failures
        failures += 1
        print(f"FAILED: sources: {name}\n{out}")

    with tempfile.TemporaryDirectory() as tmp:
        top = Path(tmp).resolve()
        check_good(top / "good", fail)
        check_build_steps(top / "steps", fail)
        rc, out = run(top, str(top / "none"))
        if rc != 2 or "usage: " not in out:
            fail("folder that does not exist", out)
        for name, (change, expect) in BROKEN.items():
            case = make(top / name.replace(" ", "-"))
            change(case)
            rc, out = run(case)
            if rc == 0 or expect not in out or (out_of(case) / "SHA256SUMS").exists():
                fail(f"{name}: expected '{expect}'", out)
    return failures


if __name__ == "__main__":
    bad = main()
    print(f"summary: sources: {len(BROKEN)} refusals, {bad} failure(s)")
    sys.exit(1 if bad else 0)
