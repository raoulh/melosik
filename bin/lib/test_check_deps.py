#!/usr/bin/env python3
"""Tests of check_deps.py: one accepted workspace, one rejected case per rule."""
import copy
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import check_deps  # noqa: E402

ROOT = "/w/src/app"


def pkg(name, deps=(), tool=False):
    where = "tools" if tool else "crates"
    return {
        "id": name,
        "name": name,
        "manifest_path": f"{ROOT}/{where}/{name}/Cargo.toml",
        "dependencies": [{"name": d, "kind": k} for d, k in deps],
    }


def meta(*pkgs):
    return {"workspace_root": ROOT, "workspace_members": [p["id"] for p in pkgs], "packages": list(pkgs)}


GOOD = meta(
    pkg("melosik-core", [("thiserror", None), ("melosik-testkit", "dev")]),
    pkg("melosik-hal", [("melosik-core", None), ("futures-core", None)]),
    pkg("melosik-slimproto", [("melosik-core", None)]),
    pkg("melosik-lms", [("melosik-core", None), ("tokio", "dev")]),
    pkg("melosik-player", [("melosik-core", None), ("melosik-slimproto", None), ("melosik-hal", None)]),
    pkg("melosik-net", [("melosik-core", None), ("melosik-player", None), ("tokio", None)]),
    pkg("melosik-linux", [("melosik-hal", None), ("tokio", None)]),
    pkg("melosik-ui", [("melosik-core", None), ("slint", None)]),
    pkg("melosik-testkit", [("melosik-core", None), ("melosik-hal", None)]),
    pkg("melosik", [("melosik-net", None), ("melosik-ui", None), ("slint", None), ("tokio", None)]),
    pkg("melosik-bench", [("melosik-ui", None), ("melosik-hal", None), ("slint", None)], tool=True),
)


def with_dep(name, dep, kind=None):
    m = copy.deepcopy(GOOD)
    next(p for p in m["packages"] if p["name"] == name)["dependencies"].append({"name": dep, "kind": kind})
    return m


class CheckDeps(unittest.TestCase):
    def test_accepts_the_contract_graph(self):
        self.assertEqual(check_deps.check(GOOD), [])

    def test_rejects_edge_outside_the_graph(self):
        self.assertTrue(check_deps.check(with_dep("melosik-hal", "melosik-net")))
        self.assertTrue(check_deps.check(with_dep("melosik-core", "melosik-hal")))
        self.assertTrue(check_deps.check(with_dep("melosik-player", "melosik-net", "dev")))

    def test_rejects_tool_edge_outside_its_line(self):
        self.assertTrue(check_deps.check(with_dep("melosik-bench", "melosik-net")))

    def test_rejects_normal_tokio_in_a_logic_crate(self):
        self.assertTrue(check_deps.check(with_dep("melosik-player", "tokio")))
        self.assertTrue(check_deps.check(with_dep("melosik-hal", "tokio", "build")))

    def test_rejects_slint_outside_ui_binary_and_tools(self):
        self.assertTrue(check_deps.check(with_dep("melosik-core", "slint")))
        self.assertTrue(check_deps.check(with_dep("melosik-hal", "slint-build", "build")))

    def test_rejects_testkit_as_a_normal_dependency(self):
        self.assertTrue(check_deps.check(with_dep("melosik-player", "melosik-testkit")))
        self.assertTrue(check_deps.check(with_dep("melosik", "melosik-testkit")))

    def test_rejects_testkit_in_tools(self):
        self.assertTrue(check_deps.check(with_dep("melosik-bench", "melosik-testkit", "dev")))

    def test_rejects_a_crate_missing_from_the_table(self):
        m = copy.deepcopy(GOOD)
        m["packages"].append(pkg("melosik-new"))
        m["workspace_members"].append("melosik-new")
        self.assertTrue(check_deps.check(m))

    def test_accepts_dev_tokio_and_dev_testkit(self):
        self.assertEqual(check_deps.check(with_dep("melosik-player", "tokio", "dev")), [])
        self.assertEqual(check_deps.check(with_dep("melosik-player", "melosik-testkit", "dev")), [])

    def test_main_exit_codes(self):
        import json
        import tempfile

        for m, rc in ((GOOD, 0), (with_dep("melosik-core", "slint"), 1)):
            with tempfile.NamedTemporaryFile("w", suffix=".json") as f:
                json.dump(m, f)
                f.flush()
                self.assertEqual(check_deps.main(["x", f.name]), rc)
        self.assertEqual(check_deps.main(["x"]), 2)


if __name__ == "__main__":
    unittest.main()
