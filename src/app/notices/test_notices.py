#!/usr/bin/env python3
"""Tests of notices.py on crates made in a temporary folder."""
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import notices  # noqa: E402

ALLOWED = {"MIT", "Apache-2.0", "Unicode-3.0", "GPL-3.0-only"}


class Crates(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)

    def crate(self, name, licence, files):
        root = self.tmp / name
        for rel, text in {"Cargo.toml": "", **files}.items():
            (root / rel).parent.mkdir(parents=True, exist_ok=True)
            (root / rel).write_text(text, encoding="utf-8")
        return {"name": name, "version": "1.0.0", "license": licence,
                "manifest_path": str(root / "Cargo.toml")}

    def notice(self, package, exceptions=None):
        return notices.crate_notice(package, exceptions or {}, ALLOWED)

    def test_no_text_is_an_error_naming_the_crate(self):
        for files in ({}, {"COPYRIGHT": "c"}, {"LICENSE-APACHE": "a"}):
            package = self.crate("bare", "MIT", files)
            with self.assertRaisesRegex(notices.Error, "bare 1.0.0: no licence text"):
                self.notice(package)

    def test_one_of_several_licences(self):
        package = self.crate("dual", "Apache-2.0 OR MIT",
                             {"LICENSE-APACHE": "apache", "LICENSE-MIT": "mit", "NOTICE": "n"})
        self.assertEqual(self.notice(package), ("MIT", ["mit", "n"]))
        only = self.crate("only", "MIT/Apache-2.0", {"LICENSE-APACHE": "apache"})
        self.assertEqual(self.notice(only), ("Apache-2.0", ["apache"]))

    def test_all_licences_joined_by_and(self):
        package = self.crate("uni", "(MIT OR Apache-2.0) AND Unicode-3.0",
                             {"LICENSE-APACHE": "a", "LICENSE-MIT": "m", "LICENSE-UNICODE": "u"})
        self.assertEqual(self.notice(package), ("MIT AND Unicode-3.0", ["m", "u"]))

    def test_and_with_a_text_missing(self):
        package = self.crate("half", "MIT AND Unicode-3.0", {"LICENSE-MIT": "m"})
        with self.assertRaisesRegex(notices.Error, "half 1.0.0: no licence text"):
            self.notice(package)

    def test_empty_or_unreadable_text(self):
        with self.assertRaisesRegex(notices.Error, "blank 1.0.0: empty licence text"):
            self.notice(self.crate("blank", "MIT", {"LICENSE": " \n", "NOTICE": "n"}))
        package = self.crate("latin", "MIT", {"LICENSE": ""})
        (self.tmp / "latin" / "LICENSE").write_bytes(b"Copyright Ren\xe9")
        with self.assertRaisesRegex(notices.Error, "latin 1.0.0: LICENSE is not UTF-8"):
            self.notice(package)

    def test_licences_directory_and_refused_licence(self):
        package = self.crate("ui", "GPL-3.0-only OR LicenseRef-Other",
                             {"LICENSES/GPL-3.0-only.txt": "gpl",
                              "LICENSES/LicenseRef-Other.md": "other"})
        self.assertEqual(self.notice(package), ("GPL-3.0-only", ["gpl"]))
        with self.assertRaisesRegex(notices.Error, "no allowed licence"):
            self.notice(self.crate("closed", "LicenseRef-Other", {"LICENSE": "x"}))

    def test_bad_expression(self):
        for expression in ("MIT OR", "(MIT", "MIT Apache-2.0", "MIT WITH"):
            with self.assertRaisesRegex(notices.Error, "cannot read"):
                notices.alternatives(expression)

    def test_exception(self):
        given = {("bare", "1.0.0"): {"licence": "MIT", "body": "given\n"}}
        self.assertEqual(self.notice(self.crate("bare", "MIT", {}), given), ("MIT", ["given"]))
        with self.assertRaisesRegex(notices.Error, "remove its exception"):
            self.notice(self.crate("bare", "MIT", {"LICENSE": "x"}), given)
        for declared in ("Apache-2.0", "MIT AND Unicode-3.0"):
            with self.assertRaisesRegex(notices.Error, "other 1.0.0: exception licence 'MIT'"):
                self.notice(self.crate("other", declared, {}), {("other", "1.0.0"): given["bare", "1.0.0"]})

    def test_licence_file_alone_is_refused(self):
        package = self.crate("file", None, {"LICENSE": "x"})
        package["license_file"] = "LICENSE"
        with self.assertRaisesRegex(notices.Error, "file 1.0.0: declares no licence"):
            self.notice(package)

    def test_exception_without_reason(self):
        path = self.tmp / "exceptions.toml"
        path.write_text('[[crate]]\nname = "a"\nversion = "1"\nlicence = "MIT"\n'
                        'source = "s"\ntext = "t"\n', encoding="utf-8")
        with self.assertRaisesRegex(notices.Error, "a: missing reason"):
            notices.read_exceptions(path)

    def test_equal_texts_are_written_once(self):
        out = notices.render("t", [("a", "1", "MIT", ["same text"]),
                                   ("b", "2", "MIT", ["same text"])])
        self.assertEqual(out.count("same text"), 1)
        self.assertIn("Text of: a 1, b 2", out)
        self.assertEqual(notices.check(out, {("a", "1"), ("b", "2")}), [])

    def test_check_finds_missing_extra_and_textless(self):
        out = notices.render("t", [("a", "1", "MIT", ["text"]), ("b", "2", "MIT", [""])])
        self.assertEqual(notices.check(out, {("a", "1"), ("c", "3")}),
                         ["b 2: no text", "c 3: linked but not listed",
                          "b 2: listed but not linked"])


class Workspace(unittest.TestCase):
    def test_crate_used_only_by_tests_is_left_out(self):
        with tempfile.TemporaryDirectory() as tmp:
            meta = {"workspace_members": ["app"], "packages": [
                {"id": "app", "name": "app", "version": "1",
                 "targets": [{"name": "melosik", "kind": ["bin"]}]},
                {"id": "used", "name": "used", "version": "1", "targets": []},
                {"id": "tests", "name": "only-tests", "version": "1", "targets": []}]}
            calls = []

            def fake(*args):
                calls.append(args)
                if args[0] == "metadata":
                    return notices.json.dumps(meta)
                return f"app v1 ({tmp})\nused v1\nused v1 (*)\n"

            real, notices.cargo = notices.cargo, fake
            self.addCleanup(setattr, notices, "cargo", real)
            self.assertEqual([p["name"] for p in notices.linked_crates("t")], ["used"])
            # Dev and build dependencies are left to cargo tree's edge filter.
            self.assertIn("normal,no-proc-macro", calls[1])

    def test_exceptions_of_the_repository(self):
        lock = tomllib.loads((HERE.parent / "Cargo.lock").read_text(encoding="utf-8"))
        locked = {(p["name"], p["version"]) for p in lock["package"]}
        found = notices.read_exceptions(HERE / "exceptions.toml")
        self.assertEqual(sorted(set(found) - locked), [], "stale exceptions")
        for entry in found.values():
            self.assertIn("Copyright", entry["body"])


if __name__ == "__main__":
    unittest.main()
