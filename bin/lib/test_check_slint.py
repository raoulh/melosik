#!/usr/bin/env python3
"""Tests of check_slint.py: one accepted set of files, one rejected case per rule and per way
around it."""
import contextlib
import io
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import check_slint  # noqa: E402

THEME = """export global Theme {
    in property <float> scale: 1.0;
    // A comment with 3px is ignored.
    out property <color> base: #1a1214;
    out property <length> fs-body: 28px * scale;
    out property <length> fs-big: 80px * scale;
    out property <length> touch: 88px * scale;
    out property <length> wide: 300px * scale;
    out property <length> gap: 24px * scale;
}
"""
COMPONENTS = """import { Theme } from "theme.slint";
export component Tap inherits Rectangle {
    callback clicked;
    min-width: Theme.touch;
    min-height: Theme.touch;
    TouchArea { clicked => { root.clicked(); } }
}
export component Label inherits Text {
    font-size: Theme.fs-body;
    text: "12px in a string";
}
"""
SCREEN = """import { Theme } from "theme.slint";
component Wide inherits Tap {
    width: Theme.wide;
}
export component Screen inherits Rectangle {
    width: Theme.gap * 2;
    Text { font-size: Theme.fs-big; }
    Tap {
        width: Theme.touch;
        height: Theme.touch;
        Rectangle { width: Theme.gap; height: parent.height / 2; }
    }
    Wide { height: Theme.touch; }
}
"""
APP = """import { Theme } from "theme.slint";
export component App inherits Window {
    default-font-size: Theme.fs-body;
    background: Theme.base;
    Screen { }
}
"""
GOOD = {"theme.slint": THEME, "components.slint": COMPONENTS, "screen.slint": SCREEN, "app.slint": APP}


def edit(name, old, new):
    files = dict(GOOD)
    assert old in files[name], old
    files[name] = files[name].replace(old, new)
    return files


class CheckSlint(unittest.TestCase):
    def test_accepts_the_good_files(self):
        self.assertEqual(check_slint.check(GOOD), [])

    def assert_rejected(self, files, text):
        errors = check_slint.check(files)
        self.assertTrue(any(text in e for e in errors), errors)

    def test_rejects_a_length_outside_the_theme(self):
        self.assert_rejected(edit("screen.slint", "Theme.gap * 2", "40px"), "screen.slint:6: length 40px")
        for value in ("-2.5phx", "12mm", "1cm", "1in", "20pt", "2rem"):
            with self.subTest(value=value):
                self.assert_rejected(edit("screen.slint", "Theme.gap * 2", value), f"length {value} outside")

    def test_rejects_a_theme_length_not_in_px_times_scale(self):
        self.assert_rejected(edit("theme.slint", "fs-body: 28px * scale", "fs-body: 10mm * scale"),
                             "fs-body is not a px value times scale")
        self.assert_rejected(edit("theme.slint", "fs-body: 28px * scale", "fs-body: 10mm * scale"),
                             "length 10mm not in px")
        self.assert_rejected(edit("theme.slint", "touch: 88px * scale", "touch: 88px"),
                             "touch is not a px value times scale")
        self.assert_rejected(edit("theme.slint", "gap: 24px * scale", "gap: fs-body / 2"),
                             "gap is not a px value times scale")

    def test_rejects_text_under_the_minimum(self):
        self.assert_rejected(edit("theme.slint", "fs-body: 28px", "fs-body: 26px"), "fs-body is 26px, under 28px")

    def test_rejects_a_theme_without_font_tokens(self):
        files = edit("theme.slint", "fs-body: 28px", "body: 28px")
        files["theme.slint"] = files["theme.slint"].replace("fs-big", "big")
        self.assert_rejected(files, "no fs-* font size token")

    def test_rejects_a_font_size_not_from_a_token(self):
        self.assert_rejected(edit("screen.slint", "Theme.fs-big;", "Theme.gap;"), "font-size not from a Theme.fs-* token")
        self.assert_rejected(edit("screen.slint", "font-size: Theme.fs-big;", "font-size <=> root.size;"),
                             "font-size not from a Theme.fs-* token")
        self.assert_rejected(edit("theme.slint", "    in property", "    font-size: 12px;\n    in property"), "font-size set in the theme")

    def test_rejects_a_window_without_a_token_default_font_size(self):
        self.assert_rejected(edit("app.slint", "    default-font-size: Theme.fs-body;\n", ""),
                             "App has no default-font-size")
        self.assert_rejected(edit("app.slint", "default-font-size: Theme.fs-body;", "default-font-size: Theme.gap;"),
                             "font-size not from a Theme.fs-* token")
        files = dict(GOOD)
        del files["app.slint"]
        self.assert_rejected(files, "no component inherits Window")

    def test_rejects_a_small_or_missing_touch_token(self):
        self.assert_rejected(edit("theme.slint", "touch: 88px", "touch: 64px"), "touch token missing or under 88px")
        self.assert_rejected(edit("theme.slint", "touch: 88px", "tap: 88px"), "touch token missing")

    def test_rejects_a_touch_area_outside_the_components(self):
        self.assert_rejected(edit("screen.slint", "    Text {", "    TouchArea {}\n    Text {"), "screen.slint:7: TouchArea outside")

    def test_rejects_a_touch_area_without_the_minimum_sizes(self):
        self.assert_rejected(edit("components.slint", "    min-height: Theme.touch;\n", ""), "Tap has a TouchArea but no min-height")
        self.assert_rejected(edit("components.slint", "    min-width: Theme.touch;\n", ""), "Tap has a TouchArea but no min-width")

    def test_rejects_a_tap_shrunk_where_it_is_used(self):
        cases = [
            ("        height: Theme.touch;\n        Rect", "        height: Theme.gap;\n        Rect", "Tap height"),
            ("        width: Theme.touch;", "        width: parent.width / 4;", "Tap width"),
            ("        width: Theme.touch;", "        width <=> root.w;", "Tap width"),
            ("        width: Theme.touch;", "        max-width: Theme.gap;", "Tap max-width"),
            ("Wide { height: Theme.touch; }", "Wide { height: Theme.gap; }", "Wide height"),
            ("    width: Theme.wide;", "    width: Theme.gap;", "Tap width"),
        ]
        for old, new, text in cases:
            with self.subTest(new=new):
                self.assert_rejected(edit("screen.slint", old, new), text)

    def test_rejects_a_missing_theme(self):
        files = dict(GOOD)
        del files["theme.slint"]
        self.assert_rejected(files, "theme.slint: missing")

    def test_scans_sub_folders(self):
        with tempfile.TemporaryDirectory() as folder:
            os.mkdir(os.path.join(folder, "screens"))
            for name, text in GOOD.items():
                sub = "screens" if name == "screen.slint" else ""
                with open(os.path.join(folder, sub, name), "w", encoding="utf-8") as fh:
                    fh.write(text.replace("Theme.gap * 2", "40px") if sub else text)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(check_slint.main(["check_slint.py", folder]), 1)
            self.assertIn("screens/screen.slint:6: length 40px", out.getvalue())


if __name__ == "__main__":
    unittest.main()
