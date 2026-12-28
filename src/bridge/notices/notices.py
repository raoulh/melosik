#!/usr/bin/env python3
"""Writes the licence notices of the crates linked into the bridge firmware or its update tool.

    notices.py --target TRIPLE --out FILE     write the file (runs cargo)
    notices.py --target TRIPLE --check FILE   fail if FILE does not match cargo tree

Run from src/bridge. The work is done by the script of the app, on this workspace: only the
package, the title and the crates that ship no licence text differ.
"""
import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
# The target tells which of the two is linked.
PACKAGES = {"thumbv6m-none-eabi": ("melosik-bridge", "the Melosik bridge firmware"),
            "armv7-unknown-linux-gnueabihf": ("melosik-bridge-update", "melosik-bridge")}

spec = importlib.util.spec_from_file_location("app_notices",
                                              HERE.parents[1] / "app/notices/notices.py")
app = importlib.util.module_from_spec(spec)
spec.loader.exec_module(app)
app_render, app_files = app.render, app.licence_files


def linked_crates(target):
    if target not in PACKAGES:
        raise app.Error(f"nothing is linked for {target}")
    meta = json.loads(app.cargo("metadata", "--format-version", "1", "--locked",
                                "--filter-platform", target))
    members = set(meta["workspace_members"])
    tree = app.cargo("tree", "-p", PACKAGES[target][0], "--locked", "--target", target,
                     "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}")
    ours = {(p["name"], p["version"]) for p in meta["packages"] if p["id"] in members}
    by_pair = {(p["name"], p["version"]): p for p in meta["packages"]}
    return [by_pair[pair] for pair in sorted(app.parse_tree(tree) - ours)]


def licence_files(root):
    """An empty file counts for none: its crate then needs an exception."""
    return [(name, path) for name, path in app_files(root) if path.stat().st_size]


def render(target, notices):
    title, rest = app_render(target, notices).split("\n", 1)
    return f"{title.replace('into Melosik', 'into ' + PACKAGES[target][1])}\n{rest}"


app.HERE, app.linked_crates = HERE, linked_crates
app.licence_files, app.render = licence_files, render

if __name__ == "__main__":
    sys.exit(app.main())
