#!/usr/bin/env python3
"""Tests of pcb.py, without KiCad: small folders and reports cut from those of kicad-cli 10."""
import contextlib
import io
import json
import os
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pcb  # noqa: E402


def part(ref, value="10k", lcsc="C25804", footprint="Resistor_SMD:R_0603_1608Metric"):
    return {"Reference": ref, "Value": value, "Footprint": footprint, "LCSC": lcsc}


def placed(ref, x="113.0", y="-106.0", rot="90.000000", side="top"):
    return {"Ref": ref, "Val": "", "Package": "", "PosX": x, "PosY": y, "Rot": rot, "Side": side}


def violation(kind, severity, **more):
    items = [{"description": "Pad 1 of R1", "pos": {"x": 112.175, "y": 106}, "uuid": "u"}]
    return {"type": kind, "severity": severity, "description": kind, "items": items, **more}


class Tree(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.wt = Path(tmp.name)

    def write(self, path, data=""):
        file = self.wt / path
        file.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(data, dict):
            with zipfile.ZipFile(file, "w") as z:
                for name, text in data.items():
                    z.writestr(name, text)
        else:
            file.write_text(data, "utf-8")
        return file


class Boards(Tree):
    def board(self, folder, stem="sample", without=None):
        for ext in pcb.DESIGN:
            if ext != without:
                self.write(f"hw/pcb/{folder}/{stem}{ext}")

    def test_no_board(self):
        self.assertEqual(pcb.boards(self.wt), ([], []))
        self.write("hw/pcb/README.md")
        self.write("hw/pcb/notes/pinout.txt")
        self.assertEqual(pcb.boards(self.wt), ([], []))

    def test_boards_in_order(self):
        self.board("snooze")
        self.board("bridge", "bridge-board")
        self.assertEqual(pcb.boards(self.wt), ([("bridge", "bridge-board"), ("snooze", "sample")], []))

    def test_a_board_half_there_is_an_error_not_a_skip(self):
        for ext in pcb.DESIGN:
            with self.subTest(ext):
                self.board("x" + ext[-3:], without=ext)
        found, errors = pcb.boards(self.wt)
        self.assertEqual((found, len(errors)), ([], 3))

    def test_names(self):
        self.board("My Board")
        self.board("ok", "two words")
        self.assertEqual(len(pcb.boards(self.wt)[1]), 2)

    def test_two_projects_in_one_folder(self):
        self.board("bridge", "a")
        self.board("bridge", "b")
        self.assertIn("one .kicad_pro expected, 2 there", pcb.boards(self.wt)[1][0])

    def test_files_of_no_board(self):
        self.board("good")
        for path in ("loose.kicad_pro", "loose.kicad_pcb", "fab/x-bom.csv", "ordered/fab/x-bom.csv",
                     "good/v2/v2.kicad_pcb", "good/v2/v2.kicad_pro", "good/v2/fab/x-bom.csv",
                     "good/old.kicad_pcb"):
            with self.subTest(path):
                file = self.write(f"hw/pcb/{path}")
                found, errors = pcb.boards(self.wt)
                self.assertEqual((found, len(errors)), ([("good", "sample")], 1))
                named = path.partition("/x-bom")[0]
                self.assertTrue(errors[0].startswith(f"hw/pcb/{named}: "), errors)
                file.unlink()
                if file.parent.name == "fab":
                    file.parent.rmdir()

    def test_a_local_file_does_not_make_a_board(self):
        self.write("hw/pcb/old/_autosave-old.kicad_pcb")
        self.write("hw/pcb/old/fab/old-bom.csv")
        found, errors = pcb.boards(self.wt)
        self.assertEqual((found, len(errors)), ([], 1))
        self.assertTrue(errors[0].startswith("hw/pcb/old/fab: "), errors)

    def test_what_may_stay_beside_a_board(self):
        self.board("good")
        for path in ("good/fab/good-bom.csv", "good/sheets/power.kicad_sch", "good/power.kicad_sch",
                     "buttons.pretty/a.kicad_mod", "buttons.3dshapes/a.step", "good/fp-lib-table",
                     "good/.history/good.kicad_pcb", "good/sample-backups/sample.kicad_pro",
                     "good/_autosave-sample.kicad_pcb"):
            self.write(f"hw/pcb/{path}")
        self.assertEqual(pcb.boards(self.wt), ([("good", "sample")], []))


class Order(unittest.TestCase):
    def test_rows(self):
        bom, cpl, by_hand, errors = pcb.order_files(
            [part("R10"), part("R2"), part("C1", "100n", "C14663"), part("J1", lcsc="")],
            [placed("R10"), placed("R2", side="bottom", rot="0.0"), placed("C1")])
        self.assertEqual(errors, [])
        self.assertEqual(by_hand, ["J1"])
        self.assertEqual(bom, [
            ["Comment", "Designator", "Footprint", "LCSC Part #"],
            ["100n", "C1", "R_0603_1608Metric", "C14663"],
            ["10k", "R2,R10", "R_0603_1608Metric", "C25804"]])
        self.assertEqual(cpl[0], ["Designator", "Mid X", "Mid Y", "Layer", "Rotation"])
        self.assertEqual(cpl[2], ["R2", "113.0000mm", "-106.0000mm", "Bottom", "0"])

    def test_part_without_a_number(self):
        for number in ("", "25804", "C25804 C1"):
            with self.subTest(number):
                errors = pcb.order_files([part("R1", lcsc=number)], [placed("R1")])[3]
                self.assertRegex(errors[0], "^R1: field LCSC")

    def test_part_absent_from_the_schematic(self):
        self.assertEqual(len(pcb.order_files([], [placed("R1")])[3]), 1)


class Fab(Tree):
    def compare(self):
        return pcb.compare_fab(self.wt / "fab", self.wt / "fresh")

    def gerber(self, date, version="10.0.9", x="1"):
        return (f"%TF.GenerationSoftware,KiCad,Pcbnew,{version}*%\n%TF.CreationDate,{date}*%\n"
                f"G04 Created by KiCad (PCBNEW {version}) date {date}*\nX{x}Y2D01*\n")

    def drill(self, date, size="1.0"):
        return (f"M48\n; DRILL file KiCad 10.0.9 date {date}\n; #@! TF.CreationDate,{date}\n"
                f"; #@! TF.GenerationSoftware,Kicad,Pcbnew,10.0.9\nT1C{size}\n")

    def test_dates_and_versions_do_not_count(self):
        self.write("fab/b-gerbers.zip", {"a.gtl": self.gerber("2027-01-01"), "a.drl": self.drill("2027-01-01")})
        self.write("fresh/b-gerbers.zip",
                   {"a.gtl": self.gerber("2027-02-02", "10.1.0"), "a.drl": self.drill("2027-02-02")})
        self.write("fab/b-bom.csv", "a\r\n")
        self.write("fresh/b-bom.csv", "a\n")
        self.assertEqual(self.compare(), [])

    def test_a_change_counts(self):
        self.write("fab/b-gerbers.zip", {"a.gtl": self.gerber("d"), "a.drl": self.drill("d"), "old": ""})
        self.write("fresh/b-gerbers.zip", {"a.gtl": self.gerber("d", x="3"), "a.drl": self.drill("d", "1.1")})
        self.write("fab/b-bom.csv", "a\n")
        self.write("fresh/b-bom.csv", "b\n")
        self.assertEqual(self.compare(), [
            "fab/b-bom.csv is out of date", "fab/b-gerbers.zip is out of date (a.drl, a.gtl, old)"])

    def test_missing_extra_and_broken_files(self):
        self.write("fresh/b-bom.csv", "a\n")
        self.assertEqual(self.compare(), ["fab/b-bom.csv not found"])
        self.write("fab/old-bom.csv", "a\n")
        self.write("fab/b-gerbers.zip", "not an archive")
        self.write("fresh/b-gerbers.zip", {"a.gtl": ""})
        errors = self.compare()
        self.assertEqual(len(errors), 3)
        self.assertIn("fab/old-bom.csv: not a file to order", errors)
        self.assertRegex(errors[-1], "b-gerbers.zip: broken")

    def export(self, *placement):
        head = "Ref,Val,Package,PosX,PosY,Rot,Side\n"
        self.write("out/gerbers/b.gtl", self.gerber("d"))
        self.write("out/parts.csv", "Reference,Value,Footprint,LCSC\nR1,10k,R_0603,C25804\nJ1,wires,Wires_2x,\n")
        self.write("out/placement.csv", head + "".join(f"{p}\n" for p in placement))
        by_hand, errors = pcb.write_fab("b", self.wt / "out")
        return by_hand, errors, sorted(p.name for p in (self.wt / "out/fab").iterdir())

    def test_a_board_without_a_part_to_place_is_ordered_bare(self):
        placed_too = self.export("R1,10k,R_0603,1.0,-2.0,0.0,top")
        self.assertEqual(placed_too, (["J1"], [], ["b-bom.csv", "b-cpl.csv", "b-gerbers.zip"]))
        self.assertEqual(self.export(), (["J1", "R1"], [], ["b-gerbers.zip"]))

    def test_an_export_without_gerbers_orders_nothing(self):
        self.assertEqual(pcb.write_fab("b", self.wt)[1], ["nothing to order: the export failed"])


class Check(Tree):
    def check(self, erc=(), drc=(), unconnected=(), parity=(), ignored=()):
        self.write("out/fab/b-bom.csv", "a\n")
        self.write("hw/pcb/b/fab/b-bom.csv", "a\n")
        self.write("out/erc.json", json.dumps({
            "sheets": [{"path": "/", "violations": []}, {"path": "/sub", "violations": list(erc)}],
            "ignored_checks": [{"key": "four_way_junction", "description": "Four points"}]}))
        self.write("out/drc.json", json.dumps({
            "violations": list(drc), "unconnected_items": list(unconnected),
            "schematic_parity": list(parity),
            "ignored_checks": [{"key": k, "description": k} for k in ignored]}))
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            errors = pcb.check(self.wt, "b", self.wt / "out")
        return errors, said.getvalue()

    def test_clean(self):
        errors, said = self.check()
        self.assertEqual(errors, [])
        self.assertIn("summary: b: 0 ERC and DRC errors; fab/ up to date", said)
        self.assertIn("ignored check: b: ERC four_way_junction", said)

    def test_errors_of_each_kind(self):
        errors, _ = self.check(
            erc=[violation("pin_not_connected", "error")], drc=[violation("clearance", "error")],
            unconnected=[violation("unconnected_items", "warning")],
            parity=[violation("net_conflict", "warning")])
        self.assertEqual([e.split(":")[0] for e in errors], [
            "ERC pin_not_connected", "DRC clearance", "DRC unconnected_items", "DRC net_conflict"])
        self.assertIn("[Pad 1 of R1 @ 112.175, 106]", errors[0])

    def test_warnings_are_listed(self):
        errors, said = self.check(erc=[violation("lib_symbol_mismatch", "warning")],
                                  drc=[violation("hole_to_hole", "warning")])
        self.assertEqual(errors, [])
        self.assertIn("warning: b: DRC hole_to_hole", said)
        self.assertIn("warning: b: ERC lib_symbol_mismatch", said)
        self.assertIn("warnings: 1 hole_to_hole, 1 lib_symbol_mismatch", said)

    def test_errors_lowered_to_warning(self):
        for kind in ("shorting_items", "clearance", "hole_clearance", "tracks_crossing",
                     "copper_edge_clearance", "zones_intersect"):
            with self.subTest(kind):
                errors, said = self.check(drc=[violation(kind, "warning")])
                self.assertEqual([e.split(":")[0] for e in errors], [f"DRC {kind}"])
                self.assertNotIn("warning", said)
                errors, said = self.check(drc=[violation(kind, "warning", excluded=True)])
                self.assertEqual(errors, [])
                self.assertIn(f"excluded: 1 {kind}", said)

    def test_an_ignored_check_is_an_error(self):
        for key in ("unconnected_items", "net_conflict", "shorting_items", "clearance", "silk_overlap"):
            with self.subTest(key):
                errors, said = self.check(ignored=["missing_courtyard", key])
                self.assertEqual(errors, [f"ignored check: DRC {key}: {key}"])
                self.assertIn("ignored check: b: DRC missing_courtyard", said)

    def test_a_custom_rule_that_ignores_is_an_error(self):
        for severity, refused in (("(severity ignore)", 1), ('( severity\t"ignore" )', 1),
                                  ("(severity error)", 0), ("\n# (severity ignore)\n", 0)):
            with self.subTest(severity):
                self.write("hw/pcb/b/b.kicad_dru", f'(version 1)\n(rule "a" {severity} (constraint clearance))')
                self.assertEqual(len(self.check()[0]), refused)

    def test_exclusions_are_listed(self):
        errors, said = self.check(
            drc=[violation("clearance", "error", excluded=True, comment="same net on the module"),
                 violation("silk_overlap", "exclusion")],
            parity=[violation("extra_footprint", "warning", excluded=True)])
        self.assertEqual(errors, [])
        self.assertIn("excluded: 1 clearance, 1 extra_footprint, 1 silk_overlap", said)
        self.assertRegex(said, "DRC clearance: .*: same net on the module\n")
        self.assertRegex(said, "DRC silk_overlap: .*: no reason given\n")

    def test_no_report_is_an_error(self):
        self.assertEqual(pcb.check(self.wt, "b", self.wt / "none"), ["not checked: the export failed"])


class Private(Tree):
    def found(self, text, path="hw/pcb/b/b.kicad_sch", names=("someone", "Some One")):
        self.write(path, text)
        return pcb.private_data(self.wt, set(names))

    def test_refused(self):
        for text, kind in (
            ('(model "/home/abc/x.step")', "path of a home folder"),
            ('(model "/Users/abc/x.step")', "path of a home folder"),
            ('"C:\\\\Users\\\\abc\\\\x.step"', "path of a home folder"),
            ('(model "/root/x.step")', "path of a home folder"),
            ('(model "/media/abc/x.step")', "path of a home folder"),
            ('(model "/run/media/abc/x.step")', "path of a home folder"),
            ('(company "a.b@example.org")', "e-mail address"),
            ('(comment 1 "by some one")', "user name"),
            ('(company "Someone")', "user name"),
        ):
            with self.subTest(text):
                self.assertEqual(self.found("\n" + text), [f"hw/pcb/b/b.kicad_sch:2: {kind}"])

    def test_accepted(self):
        for text in ("10uF@6.3V", "100MHz@3.3V", "${KICAD10_3DMODEL_DIR}/a.step", "/home", "/GND/root",
                     "github.com/someoneh/melosik", "https://www.lcsc.com/C25804.html",
                     "https://example.org/media/a.pdf"):
            with self.subTest(text):
                self.assertEqual(self.found(text), [])

    def test_the_address_of_the_repository(self):
        address = "github.com/raoulh/melosik"
        names = ("raoul", "raoulh")
        for text in (address, f'(gr_text "{address}"', f'(gr_text "Melosik\\n{address}\\nrev A"'):
            with self.subTest(text):
                self.assertEqual(self.found(text, names=names), [])
                self.assertEqual(self.found(text, names=()), [])
        for text in (
            "raoulh", "by raoulh", '"Melosik\\nraoulh"', f"{address} raoulh", f"{address}/issues", f"{address}.git",
            f"{address}-old", f"{address}2", f"{address}?a=b", f"https://{address}", f"www.{address}",
            f"not{address}", "github.com/raoulh", "github.com/raoulh/other", "gitlab.com/raoulh/melosik",
            "GitHub.com/raoulh/melosik", "github.com/Raoulh/melosik",
        ):
            with self.subTest(text):
                # Without a name from the machine, as in the CI.
                self.assertEqual(self.found(text, names=()), ["hw/pcb/b/b.kicad_sch:1: user name"])

    def test_the_address_does_not_cover_the_rest_of_the_file(self):
        text = '(gr_text "github.com/raoulh/melosik")\n(company "raoulh")\n(model "/home/raoulh/a.step")'
        self.assertEqual(self.found(text, names=()), [
            "hw/pcb/b/b.kicad_sch:2: user name",
            "hw/pcb/b/b.kicad_sch:3: path of a home folder",
            "hw/pcb/b/b.kicad_sch:3: user name",
        ])

    def test_inside_the_archive_to_order(self):
        errors = self.found({"a.gtl": "G04 /home/abc/b.kicad_pcb*"}, "hw/pcb/b/fab/b-gerbers.zip")
        self.assertEqual(errors, ["hw/pcb/b/fab/b-gerbers.zip(a.gtl):1: path of a home folder"])

    def test_any_text_file(self):
        for path in ("b/README.md", "b/parts.csv", "b/shapes/a.step", "buttons.pretty/a.kicad_mod"):
            with self.subTest(path):
                self.assertIn(f"hw/pcb/{path}:1: path of a home folder", self.found("/home/abc", f"hw/pcb/{path}"))

    def test_files_that_are_not_published(self):
        for path in ("b.kicad_prl", "b-backups/x.kicad_sch", ".history/b.kicad_sch", "_autosave-b.kicad_sch"):
            with self.subTest(path):
                self.assertEqual(self.found("/home/abc", f"hw/pcb/b/{path}"), [])

    def test_binary_file(self):
        self.assertEqual(self.found("\0\n/home/abc", "hw/pcb/b/top.png"), [])

    def test_the_value_is_not_repeated(self):
        self.assertNotIn("abc", self.found("/home/abc")[0])


if __name__ == "__main__":
    unittest.main()
