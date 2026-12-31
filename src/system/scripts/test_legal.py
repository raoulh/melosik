#!/usr/bin/env python3
"""legal.py on testdata/legal: the list is complete, and whatever lacks a licence, a text or an
owner stops the build with its name.

testdata/legal is cut from the `make legal-info` output of an image: eight packages of its manifest,
the first 20 lines of their long texts, and a few lines of packages-file-list.txt. The kernel,
U-Boot, Buildroot and the notices are made up here.
"""
import contextlib
import io
import os
import shutil
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True
import legal  # noqa: E402

DATA = HERE / "testdata/legal"
SYSTEM = HERE.parent
VERSION = "0.12.0+g0123abcd"
KERNEL = "5.10.160"
ELF = b"\x7fELF\x01\x01\x01"
STD = "The Rust standard library 1.100.1, linked into every Rust program.\n\nMIT text\n"
CRATES = "Melosik.\n\nCRATES\na 1 | MIT | [1]\nEND\n[1] Text of: a 1\n"


def put(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data if isinstance(data, bytes) else data.encode())


def add_sources(out, buildroot):
    """What post-build.sh reads beside the target tree, in the layout of the image build."""
    shutil.copytree(DATA / "legal-info", out / "buildroot/legal-info")
    put(out / "buildroot/build/packages-file-list.txt", (DATA / "packages-file-list.txt").read_bytes())
    put(out / "kernel-src/Makefile", "VERSION = 5\nPATCHLEVEL = 10\nSUBLEVEL = 160\nEXTRAVERSION =\n")
    put(out / "kernel-src/COPYING", "The Linux Kernel is provided under GPL-2.0 WITH Linux-syscall-note.\n")
    put(out / "kernel-src/LICENSES/preferred/GPL-2.0", "The licence of the kernel.\n")
    put(out / "kernel-src/LICENSES/exceptions/Linux-syscall-note", "User programs are not derived work.\n")
    put(out / "uboot-src/u-boot/Makefile", "VERSION = 2017\nPATCHLEVEL = 09\nSUBLEVEL =\nEXTRAVERSION =\n")
    put(out / "uboot-src/u-boot/Licenses/gpl-2.0.txt", "The licence of U-Boot.\n")
    put(out / "uboot-src/rkbin/LICENSE", "The licence of the Rockchip programs.\n")
    put(buildroot / "COPYING", "The licence of Buildroot.\n")


def make(root):
    """The arguments of legal.py for a complete image."""
    tree, out, notices = root / "tree", root / "out", root / "out/legal"
    add_sources(out, root / "br")
    modules = tree / "lib/modules" / KERNEL
    put(modules / "kernel/drivers/input/goodix.ko", ELF)
    put(modules / "extra/aic8800_fdrv.ko", ELF)
    put(modules / "modules.dep", "")
    put(tree / "lib/firmware/aic8800dc/fmacfw.bin", b"firmware")
    for rel in ("bin/busybox", "lib/libgcc_s.so.1", "usr/lib/libasound.so.2.0.0", "usr/lib/libz.so.1.4",
                "usr/bin/evtest", "usr/bin/melosik", "usr/bin/melosik-bridge"):
        put(tree / rel, ELF)
    (tree / "usr/lib/libz.so.1").symlink_to("libz.so.1.4")
    put(tree / "usr/lib/melosik/bridge/melosik-bridge-grb.uf2", b"UF2")
    put(tree / "usr/lib/melosik/bridge/version", "0.1.0+0123456789ab\n")
    put(tree / "etc/fstab", "")
    put(notices / "NOTICES-std.txt", STD)
    for name in ("NOTICES.txt", "NOTICES-bridge-firmware.txt", "NOTICES-bridge-tool.txt"):
        put(notices / name, CRATES)
    shutil.copytree(SYSTEM / "legal", root / "legal")
    return {"tree": tree, "legal-info": out / "buildroot/legal-info", "notices": notices,
            "packages-files": out / "buildroot/build/packages-file-list.txt",
            "parts": root / "legal/legal.toml",
            "dockerfile": SYSTEM / "container/Dockerfile", "version": VERSION,
            "out": notices / "LICENCES.txt",
            "root": [f"kernel={out / 'kernel-src'}", f"uboot={out / 'uboot-src'}",
                     f"buildroot={root / 'br'}", f"repo={SYSTEM.parents[1]}"]}


def run(args):
    argv = []
    for name, value in args.items():
        for v in value if isinstance(value, list) else [value]:
            argv += [f"--{name}", str(v)]
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        rc = legal.main(argv)
    return rc, out.getvalue()


def sub(path, old, new):
    text = path.read_text(encoding="utf-8")
    assert old in text, (path, old)
    path.write_text(text.replace(old, new), encoding="utf-8")


def exception(args, **changes):
    entry = {"name": "libzlib", "version": "1.4", "licence": "Zlib", "text": "data:zlib.txt",
             "reason": "The archive has no licence file.", "source": "https://example.org/zlib", **changes}
    with open(args["parts"], "a", encoding="utf-8") as f:
        f.write("\n[[exception]]\n" + "".join(f'{k} = "{v}"\n' for k, v in entry.items() if v))
    put(args["parts"].parent / "zlib.txt", "Zlib text from elsewhere.\n")


def manifest(args, old, new):
    sub(args["legal-info"] / "manifest.csv", old, new)


def no_text(args):
    shutil.rmtree(args["legal-info"] / "licenses/libzlib-1.4")


GOOD_LINES = [
    f"Licences of the Melosik board image {VERSION}.",
    "busybox 1.38.0 | GPL-2.0, bzip2-1.0.6 | rootfs.img | "
    "https://www.busybox.net/downloads/busybox-1.38.0.tar.bz2 | ",
    "gcc-final 15.3.0 | GPL-3.0-with-GCC-exception | rootfs.img | ",
    f"linux {KERNEL} | GPL-2.0 WITH Linux-syscall-note | boot.img and rootfs.img | "
    "https://github.com/LuckfoxTECH/luckfox-pico.git, commit ",
    "u-boot 2017.09 | ",
    "melosik-bridge 0.1.0+0123456789ab | ",
    "rust-std 1.100.1 | ",
    "sysdrv/drv_ko/wifi/aic8800dc/aic8800dc_fw | no text\n  note: Program of the AIC8800DC Wi-Fi chip",
    "/bin/busybox | busybox\n",
    "/lib/libgcc_s.so.1 | gcc-final\n",
    f"/lib/modules/{KERNEL}/extra/aic8800_fdrv.ko | aic8800-driver\n",
    f"/lib/modules/{KERNEL}/kernel/drivers/input/goodix.ko | linux\n",
    "/lib/firmware/aic8800dc/fmacfw.bin | aic8800-firmware\n",
    "/usr/bin/melosik | melosik, rust-std\n",
    "Text of: eudev 3.2.15, evtest 1.36\n",
]
ABSENT = ["/work/", "/etc/fstab", "/usr/lib/libz.so.1 |", "modules.dep"]

BROKEN = {
    "package without a licence": (lambda a: manifest(a, '"Zlib"', '""'), "libzlib 1.4: no licence"),
    "unknown licence": (lambda a: manifest(a, '"Zlib"', '"unknown"'), "libzlib 1.4: no licence"),
    "package without a text": (no_text, "libzlib 1.4: no licence text"),
    "empty text": (lambda a: put(a["legal-info"] / "licenses/libzlib-1.4/LICENSE", " \n"),
                   "libzlib 1.4: empty licence text LICENSE"),
    "package without a source": (lambda a: manifest(a, '"zlib-1.4.tar.xz"', '"not saved"'),
                                 "libzlib 1.4: no public source"),
    "package from a folder": (lambda a: manifest(a, '"https://www.zlib.net"', '"/work/zlib"'),
                              "libzlib 1.4: no public source"),
    "empty manifest": (lambda a: put(a["legal-info"] / "manifest.csv", ""), "not a legal-info manifest"),
    "package there twice": (lambda a: manifest(a, '"libzlib","1.4"', '"evtest","1.4"'),
                            "manifest.csv: evtest is there twice"),
    "no legal-info": (lambda a: shutil.rmtree(a["legal-info"]), "no manifest.csv"),
    "program of no package": (lambda a: put(a["tree"] / "usr/bin/stray", ELF),
                              "/usr/bin/stray: belongs to no component"),
    "module of no part": (lambda a: put(a["tree"] / "lib/modules/other.ko", b""),
                          "/lib/modules/other.ko: belongs to no component"),
    "program of a package absent from the manifest": (
        lambda a: manifest(a, '"evtest","1.36"', '"other","1.36"'),
        "/usr/bin/evtest: belongs to no component"),
    "part whose files are gone": (lambda a: shutil.rmtree(a["tree"] / "lib/firmware"),
                                  "aic8800-firmware: no file lib/firmware/aic8800dc/*"),
    "part without its text": (lambda a: os.remove(a["legal-info"].parents[1] / "kernel-src/COPYING"),
                              "linux: no licence text kernel:COPYING"),
    "part without its notices": (lambda a: put(a["notices"] / "NOTICES-bridge-tool.txt", ""),
                                 "melosik-bridge: no NOTICES-bridge-tool.txt"),
    "part whose lack of text is not declared": (lambda a: sub(a["parts"], "without_text = true\n", ""),
                                                "aic8800-firmware: no licence text"),
    "part without a text nor a reason": (
        lambda a: sub(a["parts"], 'without_text = true\nreason = "Program', 'without_text = true\n# "Program'),
        "aic8800-firmware: without_text needs a reason"),
    "part declared without its text": (
        lambda a: sub(a["parts"], 'notices = ["NOTICES-std.txt"]', 'notices = ["NOTICES-std.txt"]\nwithout_text = true'),
        "rust-std: has a text, remove its without_text"),
    "exception no longer needed": (exception, "libzlib 1.4: states a licence and has a text"),
    "exception of an absent package": (lambda a: exception(a, version="1.3"),
                                       "libzlib 1.3: has an exception but is not in the image"),
    "exception without a reason": (lambda a: (no_text(a), exception(a, reason="")), "missing ['reason']"),
    "exception for another licence": (lambda a: (no_text(a), exception(a, licence="MIT")),
                                      "is under 'Zlib', its exception says 'MIT'"),
}


def main():
    failures = 0

    def fail(name, out):
        nonlocal failures
        failures += 1
        print(f"FAILED: legal: {name}\n{out}")

    with tempfile.TemporaryDirectory() as top:
        args = make(Path(top) / "good")
        rc, out = run(args)
        text = args["out"].read_text(encoding="utf-8") if rc == 0 else ""
        for line in GOOD_LINES:
            if line not in text:
                fail(f"no line '{line}'", out)
        for line in ABSENT:
            if line in text:
                fail(f"'{line}' has no place in the list", out)
        # The same text in two packages is written once.
        shared = (DATA / "legal-info/licenses/evtest-1.36/COPYING").read_text(encoding="utf-8")
        if text.count(legal.clean(shared.encode())) != 1:
            fail("a shared text is not there once", out)
        if top in text:
            fail("a path of the build machine is in the list", out)

        args = make(Path(top) / "excepted")
        no_text(args)
        exception(args)
        rc, out = run(args)
        text = args["out"].read_text(encoding="utf-8") if rc == 0 else ""
        for part in ("note: The archive has no licence file. Text from https://example.org/zlib",
                     "Zlib text from elsewhere."):
            if part not in text:
                fail(f"exception: no '{part}'", out)

        for name, (mutate, expect) in BROKEN.items():
            args = make(Path(top) / name.replace(" ", "-"))
            mutate(args)
            rc, out = run(args)
            if rc == 0 or expect not in out or args["out"].exists():
                fail(f"{name}: expected '{expect}'", out)
    return failures


if __name__ == "__main__":
    bad = main()
    print(f"summary: legal: {len(BROKEN)} refusals, {bad} failure(s)")
    sys.exit(1 if bad else 0)
