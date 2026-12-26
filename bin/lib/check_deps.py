#!/usr/bin/env python3
"""Checks `cargo metadata --no-deps` of src/app against the dependency contract of
docs/software/architecture.md ("Allowed dependencies"). Usage: check_deps.py <metadata.json>"""
import json
import sys

# Workspace edges allowed for each crate (any kind). The graph lives only here.
CORE = {"melosik-core"}
ALLOWED = {
    "melosik-core": set(),
    "melosik-slimproto": CORE,
    "melosik-hal": CORE,
    "melosik-lms": CORE,
    "melosik-alarm": CORE,
    "melosik-ui": CORE,
    "melosik-config": CORE,
    "melosik-scanout": set(),
    "melosik-player": CORE | {"melosik-slimproto", "melosik-hal"},
    "melosik-linux": CORE | {"melosik-hal"},
    "melosik-net": CORE | {"melosik-slimproto", "melosik-lms", "melosik-player"},
    "melosik-testkit": CORE | {"melosik-hal", "melosik-slimproto"},
}
ALLOWED["melosik"] = set(ALLOWED) - {"melosik-testkit"}
# Crates under tools/ are not listed: they share one line.
TOOLS_ALLOWED = {"melosik-ui", "melosik-player", "melosik-core", "melosik-hal"}

TESTKIT = "melosik-testkit"
HAL = "melosik-hal"
# The fakes are compiled into whoever enables this feature: test-only crates must, product
# crates must not outside dev-dependencies (a release build never unifies dev features).
FAKE = "fake"
TOKIO_CRATES = {"melosik-net", "melosik-linux", "melosik"}
SLINT_CRATES = {"melosik-ui", "melosik"}


def is_slint(name):
    return name == "slint" or name.startswith("slint-")


def check(meta):
    """Returns the list of violations, empty when the workspace respects the contract."""
    root = meta["workspace_root"].rstrip("/") + "/"
    pkgs = [p for p in meta["packages"] if p["id"] in set(meta["workspace_members"])]
    names = {p["name"] for p in pkgs}
    errors = []
    for p in pkgs:
        name = p["name"]
        path = p["manifest_path"]
        is_tool = path.startswith(root + "tools/")
        if not is_tool and name not in ALLOWED:
            errors.append(f"{name}: not in the dependency table of check_deps.py")
            continue
        allowed = TOOLS_ALLOWED if is_tool else ALLOWED[name]
        for d in p["dependencies"]:
            dep, kind = d["name"], d["kind"]  # kind: None (normal), "dev" or "build"
            if dep in names:
                if dep == TESTKIT and kind != "dev":
                    errors.append(f"{name}: {TESTKIT} only as a dev-dependency")
                elif dep == TESTKIT and is_tool:
                    errors.append(f"{name}: tools may not use {TESTKIT}")
                elif dep != TESTKIT and dep not in allowed:
                    errors.append(f"{name} -> {dep}: edge outside the allowed graph")
            if dep == HAL and dep != name:
                fake = FAKE in d.get("features", [])
                if (is_tool or name == TESTKIT) and not fake:
                    errors.append(f"{name} -> {HAL}: test-only crates enable the {FAKE} feature")
                elif not (is_tool or name == TESTKIT) and fake and kind != "dev":
                    errors.append(f"{name} -> {HAL}: {FAKE} feature in a product dependency")
            if dep == "tokio" and kind != "dev" and name not in TOKIO_CRATES:
                errors.append(f"{name}: tokio as a normal dependency (only net, linux, binary)")
            if is_slint(dep) and not (is_tool or name in SLINT_CRATES):
                errors.append(f"{name}: {dep} outside ui, the binary and tools/")
    return errors


def main(argv):
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    with open(argv[1]) as f:
        errors = check(json.load(f))
    for e in errors:
        print(f"FAILED: {e}")
    if not errors:
        print("summary: workspace dependencies match the contract")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
