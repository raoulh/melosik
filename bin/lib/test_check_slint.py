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
    width: Theme.touch * 2;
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
        self.assert_rejected(edit("screen.slint", "Theme.touch * 2", "40px"), "screen.slint:6: length 40px")
        for value in ("-2.5phx", "12mm", "1cm", "1in", "20pt", "2rem"):
            with self.subTest(value=value):
                self.assert_rejected(edit("screen.slint", "Theme.touch * 2", value), f"length {value} outside")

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

    def test_rejects_an_import_from_outside_the_folder(self):
        self.assert_rejected(edit("screen.slint", 'import { Theme } from "theme.slint";',
                                  'import { Theme } from "theme.slint";\nimport { Button } from "std-widgets.slint";'),
                             "screen.slint:2: import of std-widgets.slint, not a file of the ui folder")

    def test_rejects_a_minimum_size_under_touch(self):
        cases = [
            ("screen.slint", "        height: Theme.touch;\n        Rect", "        min-height: Theme.gap;\n        Rect",
             "screen.slint:10: Tap min-height is not a Theme token of at least touch"),
            ("screen.slint", "    width: Theme.wide;\n}", "    width: Theme.wide;\n    min-height: Theme.gap;\n}",
             "screen.slint:4: Tap min-height is not a Theme token of at least touch"),
            ("components.slint", "export component Label",
             "export component Small inherits Tap { min-width: Theme.gap; }\nexport component Label",
             "components.slint:8: Tap min-width is not a Theme token of at least touch"),
        ]
        for name, old, new, text in cases:
            with self.subTest(new=new):
                self.assert_rejected(edit(name, old, new), text)

    def test_rejects_a_property_bound_to_a_font_size(self):
        self.assert_rejected(edit("components.slint", "    text:", "    in property <length> size <=> self.font-size;\n    text:"),
                             "components.slint:10: property bound to a font-size")
        self.assert_rejected(edit("components.slint", "    text:", "    in property <length> size <=> root.gap;\n    text:"),
                             "components.slint:10: Label is a Text with a <=> length property")

    def test_rejects_a_font_token_the_theme_does_not_validate(self):
        cases = [
            "in-out property <length> fs-tiny;",
            "out property <length> fs-tiny <=> gap;",
            "out property < length > fs-tiny: 10px;",
            "in property <length> fs-tiny: 30px * scale;",
        ]
        for decl in cases:
            with self.subTest(decl=decl):
                files = edit("theme.slint", "    out property <length> fs-big", f"    {decl}\n    out property <length> fs-big")
                errors = check_slint.check(files)
                self.assertTrue(any("theme.slint:6: fs-tiny is not" in e for e in errors), errors)
                files["screen.slint"] = files["screen.slint"].replace("Theme.fs-big;", "Theme.fs-tiny;")
                self.assert_rejected(files, "screen.slint:7: font-size not from a Theme.fs-* token")

    def test_rejects_a_tap_shrunk_in_a_state(self):
        self.assert_rejected(edit("screen.slint", "    Wide { height: Theme.touch; }",
                                  "    w := Wide { height: Theme.touch; }\n    states [ s when true : { w.height: Theme.gap; } ]"),
                             "screen.slint:14: Wide height is not a Theme token of at least touch")

    def test_rejects_a_parent_or_a_holder_under_touch(self):
        self.assert_rejected(edit("screen.slint", "    Wide { height: Theme.touch; }", "    Rectangle { height: Theme.gap; Tap { } }"),
                             "screen.slint:13: parent of Tap height is under touch")
        self.assert_rejected(edit("screen.slint", "    Wide { height: Theme.touch; }",
                                  "    Row { height: Theme.gap; }\n}\ncomponent Row inherits Rectangle { Tap { } "),
                             "screen.slint:13: Row (holds a tap) height is under touch")

    def test_rejects_a_size_assigned_in_a_handler(self):
        for op in ("=", "+=", "-="):
            with self.subTest(op=op):
                self.assert_rejected(edit("screen.slint", "Wide { height: Theme.touch; }",
                                          f"Wide {{ height: Theme.touch; init => {{ self.min-height {op} Theme.gap; }} }}"),
                                     "screen.slint:13: Wide min-height is not a Theme token of at least touch")
        self.assert_rejected(edit("screen.slint", "Wide { height: Theme.touch; }",
                                  "Wide { height: Theme.touch; init => { width = Theme.gap; } }"),
                             "screen.slint:13: Wide width is not a Theme token of at least touch")
        self.assert_rejected(edit("screen.slint", "Text { font-size: Theme.fs-big; }",
                                  "Text { font-size: Theme.fs-big; init => { self.font-size = Theme.gap; } }"),
                             "screen.slint:7: font-size not from a Theme.fs-* token")
        same = edit("screen.slint", "Wide { height: Theme.touch; }",
                    "Wide { height: Theme.touch; init => { if (self.height == Theme.touch) { } } }")
        self.assertEqual(check_slint.check(same), [])

    def test_rejects_a_renamed_import(self):
        files = edit("screen.slint", 'import { Theme } from "theme.slint";',
                     'import { Theme } from "theme.slint";\nimport { Tap as Btn } from "components.slint";')
        files["screen.slint"] = files["screen.slint"].replace("Wide { height: Theme.touch; }", "Btn { min-height: Theme.gap; }")
        self.assert_rejected(files, "screen.slint:2: renamed import or export")

    def test_rejects_std_widgets_reexported(self):
        for line in ('export { Button } from "std-widgets.slint";', 'export * from "std-widgets.slint";'):
            with self.subTest(line=line):
                self.assert_rejected(edit("components.slint", "export component Tap", f"{line}\nexport component Tap"),
                                     "components.slint:2: std-widgets used")

    def test_rejects_a_second_theme(self):
        files = dict(GOOD)
        files["sub/theme.slint"] = ('import { Theme } from "../theme.slint";\n'
                                    "export global Theme { out property <length> fs-body: 28px * scale; }\n")
        self.assert_rejected(files, "sub/theme.slint:2: a second global Theme")
        self.assert_rejected(edit("theme.slint", "}\n", "}\nglobal Theme { }\n"), "theme.slint:11: a second global Theme")

    def test_rejects_a_touch_area_with_its_own_geometry(self):
        self.assert_rejected(edit("components.slint", "    TouchArea {", "    TouchArea { height: Theme.gap;"),
                             "components.slint:6: TouchArea with its own geometry")

    def test_an_empty_touch_area_only_stops_the_pointer(self):
        files = edit("components.slint", "export component Label",
                     "export component Shade inherits Rectangle { height: Theme.gap; TouchArea { } }\nexport component Label")
        files["screen.slint"] = files["screen.slint"].replace("    Wide {", "    Shade { height: Theme.gap; }\n    Wide {")
        self.assertEqual(check_slint.check(files), [])
        self.assert_rejected(edit("components.slint", "export component Label",
                                  "export component Shade inherits Rectangle { t := TouchArea { } }\nexport component Label"),
                             "Shade has a TouchArea but no min-width")

    def test_a_member_read_in_a_ternary_is_not_a_binding(self):
        files = edit("screen.slint", "    Wide {", "    Tap { x: root.shown ? -parent.width : 0; width: Theme.touch; height: Theme.touch; }\n    Wide {")
        self.assertEqual(check_slint.check(files), [])

    def test_a_member_read_in_a_touch_area_is_not_geometry(self):
        files = edit("components.slint", "    TouchArea {", "    TouchArea { opacity: root.shown ? parent.x : 0; }\n    TouchArea {")
        self.assertEqual(check_slint.check(files), [])

    def test_still_rejects_a_real_zero_size(self):
        for prop in ("width", "min-width"):
            with self.subTest(prop=prop):
                self.assert_rejected(edit("screen.slint", "    Wide {", "    Tap { %s: 0; }\n    Wide {" % prop), "Tap " + prop)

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
                    fh.write(text.replace("Theme.touch * 2", "40px") if sub else text)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(check_slint.main(["check_slint.py", folder]), 1)
            self.assertIn("screens/screen.slint:6: length 40px", out.getvalue())


if __name__ == "__main__":
    unittest.main()
