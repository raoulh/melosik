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
        "dependencies": [{"name": d[0], "kind": d[1], "features": list(d[2:])} for d in deps],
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
    pkg("melosik-testkit", [("melosik-core", None), ("melosik-hal", None, "fake")]),
    pkg("melosik", [("melosik-net", None), ("melosik-ui", None), ("slint", None), ("tokio", None)]),
    pkg("melosik-bench", [("melosik-ui", None), ("melosik-hal", None, "fake"), ("slint", None)], tool=True),
)


def with_dep(name, dep, kind=None, features=()):
    m = copy.deepcopy(GOOD)
    next(p for p in m["packages"] if p["name"] == name)["dependencies"].append(
        {"name": dep, "kind": kind, "features": list(features)}
    )
    return m


def without_features(name, dep):
    m = copy.deepcopy(GOOD)
    for d in next(p for p in m["packages"] if p["name"] == name)["dependencies"]:
        if d["name"] == dep:
            d["features"] = []
    return m


class CheckDeps(unittest.TestCase):
    def test_accepts_the_contract_graph(self):
        self.assertEqual(check_deps.check(GOOD), [])

    def assert_rejected(self, meta_, text):
        errors = check_deps.check(meta_)
        self.assertTrue(any(text in e for e in errors), errors)

    def test_rejects_edge_outside_the_graph(self):
        self.assert_rejected(with_dep("melosik-hal", "melosik-net"), "melosik-hal -> melosik-net: edge outside")
        self.assert_rejected(with_dep("melosik-core", "melosik-hal"), "melosik-core -> melosik-hal: edge outside")
        self.assert_rejected(with_dep("melosik-player", "melosik-net", "dev"), "melosik-player -> melosik-net: edge outside")

    def test_rejects_tool_edge_outside_its_line(self):
        self.assert_rejected(with_dep("melosik-bench", "melosik-net"), "melosik-bench -> melosik-net: edge outside")

    def test_rejects_a_crate_depending_on_itself(self):
        self.assert_rejected(with_dep("melosik-hal", "melosik-hal", "dev"), "melosik-hal -> melosik-hal: edge outside")

    def test_rejects_normal_tokio_in_a_logic_crate(self):
        self.assert_rejected(with_dep("melosik-player", "tokio"), "melosik-player: tokio as a normal dependency")
        self.assert_rejected(with_dep("melosik-hal", "tokio", "build"), "melosik-hal: tokio as a normal dependency")

    def test_rejects_normal_tokio_in_a_tool(self):
        self.assert_rejected(with_dep("melosik-bench", "tokio"), "melosik-bench: tokio as a normal dependency")

    def test_rejects_slint_outside_ui_binary_and_tools(self):
        self.assert_rejected(with_dep("melosik-core", "slint"), "melosik-core: slint outside ui")
        self.assert_rejected(with_dep("melosik-hal", "slint-build", "build"), "melosik-hal: slint-build outside ui")

    def test_rejects_testkit_as_a_normal_dependency(self):
        self.assert_rejected(with_dep("melosik-player", "melosik-testkit"), "melosik-testkit only as a dev-dependency")
        self.assert_rejected(with_dep("melosik", "melosik-testkit"), "melosik-testkit only as a dev-dependency")

    def test_rejects_testkit_in_tools(self):
        self.assert_rejected(with_dep("melosik-bench", "melosik-testkit", "dev"), "tools may not use melosik-testkit")

    def test_rejects_a_crate_missing_from_the_table(self):
        m = copy.deepcopy(GOOD)
        m["packages"].append(pkg("melosik-new"))
        m["workspace_members"].append("melosik-new")
        self.assert_rejected(m, "melosik-new: not in the dependency table")

    def test_accepts_dev_tokio_and_dev_testkit(self):
        self.assertEqual(check_deps.check(with_dep("melosik-player", "tokio", "dev")), [])
        self.assertEqual(check_deps.check(with_dep("melosik-player", "melosik-testkit", "dev")), [])

    def test_rejects_test_only_crates_without_the_fake_feature(self):
        self.assert_rejected(without_features("melosik-testkit", "melosik-hal"), "melosik-testkit -> melosik-hal: test-only")
        self.assert_rejected(without_features("melosik-bench", "melosik-hal"), "melosik-bench -> melosik-hal: test-only")

    def test_rejects_the_fake_feature_in_a_product_dependency(self):
        m = copy.deepcopy(GOOD)
        for d in next(p for p in m["packages"] if p["name"] == "melosik-linux")["dependencies"]:
            if d["name"] == "melosik-hal":
                d["features"] = ["fake"]
        self.assert_rejected(m, "melosik-linux -> melosik-hal: fake feature in a product")
        self.assert_rejected(with_dep("melosik", "melosik-hal", "build", ["fake"]), "melosik -> melosik-hal: fake feature")

    def test_accepts_the_fake_feature_in_a_dev_dependency(self):
        self.assertEqual(check_deps.check(with_dep("melosik-player", "melosik-hal", "dev", ["fake"])), [])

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
