#!/usr/bin/env python3
"""Copies the published crates that the notices of an image name, each checked against Cargo.lock.

    crates.py --archive melosik.tar.gz --cache DIR --out DIR WORKSPACE=NOTICES...

Run by sources.sh. The archive is this repository at the commit of the image. A crate that Cargo
takes from a folder of the repository is not copied but printed, as `name version folder`: a file
of that name in the Cargo cache is the published crate, not the modified one in the image.
"""
import argparse
import hashlib
import posixpath
import shutil
import sys
import tarfile
import tomllib
from pathlib import Path


class Error(Exception):
    pass


class Archive:
    """The files of a `git archive`, named from the root of the repository."""

    def __init__(self, tar):
        self.tar = tar
        self.top = tar.next().name.split("/")[0]

    def toml(self, path):
        try:
            data = self.tar.extractfile(f"{self.top}/{path}").read()
        except KeyError:
            raise Error(f"no {path} at the commit of the image") from None
        return tomllib.loads(data.decode("utf-8"))


def crates_of(path):
    """The (name, version) of each crate of a notices file."""
    _, _, rest = path.read_text(encoding="utf-8").partition("\nCRATES\n")
    rows = rest.partition("\nEND\n")[0].splitlines()
    found = [tuple(row.split(" | ")[0].split()) for row in rows if not row.startswith("  note: ")]
    if not found or any(len(crate) != 2 for crate in found):
        raise Error(f"no crate in {path.name}")
    return found


def own_folder(archive, workspace, name, version):
    """The folder of the repository that replaces a published crate."""
    for patches in archive.toml(f"{workspace}/Cargo.toml").get("patch", {}).values():
        entry = patches.get(name)
        if isinstance(entry, dict) and "path" in entry:
            folder = posixpath.normpath(f"{workspace}/{entry['path']}")
            package = archive.toml(f"{folder}/Cargo.toml").get("package", {})
            if (package.get("name"), package.get("version")) != (name, version):
                raise Error(f"{folder} is not the crate {name} {version}")
            return folder
    raise Error(f"the crate {name} {version} has no registry and no [patch] folder in {workspace}")


def cached(cache, name, version, checksum):
    files = sorted(cache.glob(f"*/{name}-{version}.crate"))
    if not files:
        raise Error(f"no source of the crate {name} {version} in the Cargo cache")
    for path in files:
        if hashlib.sha256(path.read_bytes()).hexdigest() == checksum:
            return path
    raise Error(f"the crate {name} {version} of the Cargo cache does not match its checksum in Cargo.lock")


def gather(archive, workspace, notices, cache, out):
    """Copies the crates of one notices file; returns those of our own folders."""
    locked = {}
    for package in archive.toml(f"{workspace}/Cargo.lock")["package"]:
        name, version = package["name"], package["version"]
        if (name, version) in locked:
            raise Error(f"the crate {name} {version} is there twice in {workspace}/Cargo.lock")
        locked[name, version] = package
    ours = []
    for name, version in crates_of(notices):
        package = locked.get((name, version))
        if package is None:
            raise Error(f"the crate {name} {version} of {notices.name} is not in {workspace}/Cargo.lock")
        if "source" not in package:
            ours.append(f"{name} {version} {own_folder(archive, workspace, name, version)}")
        elif not package.get("checksum"):
            raise Error(f"the crate {name} {version} has no checksum in {workspace}/Cargo.lock")
        else:
            shutil.copy(cached(cache, name, version, package["checksum"]), out)
    return ours


def main():
    parser = argparse.ArgumentParser()
    for name in ("archive", "cache", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("notices", nargs="+", metavar="WORKSPACE=NOTICES")
    args = parser.parse_args()
    ours = []
    try:
        with tarfile.open(args.archive) as tar:
            archive = Archive(tar)
            for arg in args.notices:
                workspace, _, path = arg.partition("=")
                ours += gather(archive, workspace, Path(path), args.cache, args.out)
    except (Error, OSError, tarfile.TarError, tomllib.TOMLDecodeError) as error:
        print(f"FAILED: sources: {error}", file=sys.stderr)
        return 1
    print("\n".join(sorted(set(ours))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
