#!/usr/bin/env python3
"""The boards of hw/pcb: the files to order, and what bin/test checks of them.

usage: pcb.py boards <worktree>                 <board>/<project>, one per line
       pcb.py private <worktree>                private data in the files that get published
       pcb.py fab <board> <export>              writes <export>/fab, from what kicad-cli made
       pcb.py check <worktree> <board> <export> ERC, DRC, and the committed fab/
Exit code: 0 ok, 1 at least one error.
"""
import csv
import getpass
import io
import json
import re
import subprocess
import sys
import zipfile
from collections import Counter, defaultdict
from pathlib import Path

DESIGN = (".kicad_pro", ".kicad_sch", ".kicad_pcb")
# Written by KiCad on each machine and kept out of git.
LOCAL = re.compile(r"\.kicad_prl$|^fp-info-cache$|-backups$|^build$|^_autosave-|^~.*\.lck$|^\.history$")

# The date and the KiCad version, in the header of a Gerber or of a drill file.
STAMP = re.compile(
    r"^(%TF\.(GenerationSoftware|CreationDate),|G04 Created by KiCad |"
    r"; DRILL file \{?KiCad |; #@! TF\.(GenerationSoftware|CreationDate),).*$",
    re.M,
)

# What KiCad itself ignores in a new project. Any other ignored check was turned off by hand, and
# its violations are in no report.
IGNORED_BY_DEFAULT = {
    "single_global_label", "four_way_junction", "simulation_model_issue", "footprint_filter",
    "missing_courtyard", "track_not_centered_on_via", "tuning_profile_track_geometries",
    "footprint_filters_mismatch", "footprint_type_mismatch",
}
# Errors even when the project or a custom rule lowers them to "warning": the board would not work,
# or the maker could not hold it.
ALWAYS_ERRORS = {
    "shorting_items", "clearance", "hole_clearance", "tracks_crossing", "copper_edge_clearance",
    "zones_intersect",
}
# A custom rule with this severity hides even a short, and no report says so.
IGNORING_RULE = re.compile(r"^(?!\s*#).*\(\s*severity\s+\"?ignore\b", re.M)

PRIVATE = {
    # /media is also a common folder of web sites: not after a host name.
    "path of a home folder": re.compile(
        r"/(?:home|Users)/[\w.-]+|(?<![\w.-])(?:/run)?/media/[\w.-]+|/root/|\b[A-Z]:[\\/]+Users\b", re.I),
    "e-mail address": re.compile(r"[\w.+-]+@(?:[\w-]+\.)+[A-Za-z]{2,}\b"),
}
# The public address of the project, printed on the boards. Its owner is a name to refuse anywhere
# else, a longer path or another site included. A line break in a KiCad text is the two characters \n.
REPOSITORY = re.compile(r"(?:(?<=\\n)|(?<![\w./:@%~+-]))github\.com/raoulh/melosik(?![\w./:@%~+?#&=-])")
OWNER = "raoulh"
SHARED_ACCOUNTS = {"root", "runner", "user", "ubuntu", "debian", "kicad", "builder"}


def boards(wt):
    """(name, project stem) of each board, and the errors of the folders that are not one."""
    found, errors = [], []
    for folder in sorted(p for p in (wt / "hw/pcb").glob("*") if p.is_dir()):
        files = {ext: sorted(p for p in folder.glob(f"*{ext}") if not LOCAL.search(p.name)) for ext in DESIGN}
        if not any(files.values()):
            continue
        if not re.fullmatch(r"[a-z0-9][a-z0-9_-]*", folder.name):
            errors.append(f"hw/pcb/{folder.name}: lower case, digits, - and _ only in the name of a board")
            continue
        if len(files[".kicad_pro"]) != 1:
            errors.append(f"hw/pcb/{folder.name}: one .kicad_pro expected, {len(files['.kicad_pro'])} there")
            continue
        project = files[".kicad_pro"][0]
        if not re.fullmatch(r"[\w.-]+", project.stem):
            errors.append(f"hw/pcb/{folder.name}: no space nor sign in the name of the project")
            continue
        missing = [e for e in DESIGN if not project.with_suffix(e).is_file()]
        errors += [f"hw/pcb/{folder.name}/{project.stem}{e} not found" for e in missing]
        errors += [f"{p.relative_to(wt)}: not the layout of {project.name}, never checked"
                   for p in files[".kicad_pcb"] if p.stem != project.stem]
        if not missing:
            found.append((folder.name, project.stem))
    return found, errors + strays(wt)


def strays(wt):
    """A project, a layout or a fab/ that no board holds: it would be ordered without a check.

    A schematic alone is fine anywhere, a board may keep its sub-sheets in a folder.
    """
    root, errors = wt / "hw/pcb", []
    for path in sorted(root.rglob("*")):
        parts = path.relative_to(root).parts
        if path.suffix not in (".kicad_pro", ".kicad_pcb") and not (path.name == "fab" and path.is_dir()):
            continue
        if any(LOCAL.search(p) for p in parts):
            continue
        in_board = len(parts) == 2 and any(
            p.suffix in DESIGN and not LOCAL.search(p.name) for p in path.parent.iterdir())
        if not in_board:
            errors.append(f"{path.relative_to(wt)}: in no board, a board is a folder hw/pcb/<board>/")
    return errors


def csv_rows(path):
    with open(path, encoding="utf-8-sig", newline="") as f:
        return list(csv.DictReader(f))


def natural(ref):
    return [int(p) if p.isdigit() else p for p in re.split(r"(\d+)", ref)]


def order_files(parts, placement):
    """The BOM and placement rows of JLCPCB, the parts left to solder by hand, the errors.

    The maker refuses a placement file that names a part absent from the BOM: both hold the
    same parts, those of KiCad's position file.
    """
    errors = []
    by_ref = {p["Reference"]: p for p in parts}
    groups = defaultdict(list)
    for ref in sorted({p["Ref"] for p in placement}, key=natural):
        part = by_ref.get(ref)
        if part is None:
            errors.append(f"{ref} is in the position file, not in the bill of materials")
            continue
        number = part["LCSC"].strip()
        if not re.fullmatch(r"C\d+", number):
            errors.append(
                f"{ref}: field LCSC is '{number}', a number like C25804 expected (a part soldered"
                " by hand: tick 'Exclude from position files' in its symbol, then update the layout)"
            )
        groups[part["Value"], part["Footprint"].rpartition(":")[2], number].append(ref)
    bom = [["Comment", "Designator", "Footprint", "LCSC Part #"]]
    for (value, footprint, number), refs in groups.items():
        bom.append([value, ",".join(refs), footprint, number])
    cpl = [["Designator", "Mid X", "Mid Y", "Layer", "Rotation"]]
    for p in sorted(placement, key=lambda p: natural(p["Ref"])):
        cpl.append([p["Ref"], f"{float(p['PosX']):.4f}mm", f"{float(p['PosY']):.4f}mm",
                    p["Side"].capitalize(), f"{float(p['Rot']):g}"])
    placed = {p["Ref"] for p in placement}
    return bom, cpl, sorted(set(by_ref) - placed, key=natural), errors


def write_csv(path, rows):
    with open(path, "w", encoding="utf-8", newline="") as f:
        csv.writer(f, lineterminator="\n").writerows(rows)


def write_fab(name, export):
    gerbers = sorted(p for p in (export / "gerbers").glob("*") if p.suffix != ".gbrjob")
    if not gerbers or not all((export / f).is_file() for f in ("parts.csv", "placement.csv")):
        return [], ["nothing to order: the export failed"]
    bom, cpl, by_hand, errors = order_files(
        csv_rows(export / "parts.csv"), csv_rows(export / "placement.csv"))
    fab = export / "fab"
    fab.mkdir(exist_ok=True)
    for path, rows in ((fab / f"{name}-bom.csv", bom), (fab / f"{name}-cpl.csv", cpl)):
        # Without a part to place, the board is ordered bare: two headers alone would ask for an assembly.
        if len(cpl) > 1:
            write_csv(path, rows)
        else:
            path.unlink(missing_ok=True)
    with zipfile.ZipFile(fab / f"{name}-gerbers.zip", "w", zipfile.ZIP_DEFLATED) as z:
        for g in gerbers:
            # A fixed date: the same board gives the same archive.
            z.writestr(zipfile.ZipInfo(g.name), g.read_bytes(), zipfile.ZIP_DEFLATED)
    return by_hand, errors


def content(path):
    """{member: text without its date and version}; a plain file is its own only member."""
    if path.suffix != ".zip":
        return {"": path.read_text("utf-8", "replace").replace("\r\n", "\n")}
    with zipfile.ZipFile(path) as z:
        return {i.filename: STAMP.sub("", z.read(i).decode("utf-8", "replace").replace("\r\n", "\n"))
                for i in z.infolist()}


def compare_fab(committed, fresh):
    """What tells the committed fab/ from the one just made."""
    errors = []
    names = {p.name for p in fresh.glob("*")}
    there = {p.name for p in committed.glob("*")} if committed.is_dir() else set()
    errors += [f"fab/{n} not found" for n in sorted(names - there)]
    errors += [f"fab/{n}: not a file to order" for n in sorted(there - names)]
    for n in sorted(names & there):
        try:
            old, new = content(committed / n), content(fresh / n)
        except (OSError, zipfile.BadZipFile) as e:
            errors.append(f"fab/{n}: broken: {e}")
            continue
        differ = sorted(m for m in old.keys() | new.keys() if old.get(m) != new.get(m))
        if differ:
            inside = f" ({', '.join(differ)})" if differ != [""] else ""
            errors.append(f"fab/{n} is out of date{inside}")
    return errors


def violations(export):
    """(check, violation, is an error) of the ERC and DRC reports."""
    erc = json.loads((export / "erc.json").read_text("utf-8"))
    drc = json.loads((export / "drc.json").read_text("utf-8"))
    for sheet in erc["sheets"]:
        for v in sheet["violations"]:
            yield "ERC", v, v["severity"] == "error"
    for v in drc["violations"]:
        yield "DRC", v, v["severity"] == "error" or v["type"] in ALWAYS_ERRORS
    # KiCad reports a layout that does not follow its schematic as a mere warning.
    for v in drc["unconnected_items"] + drc["schematic_parity"]:
        yield "DRC", v, True


def ignored(export, folder):
    """(line, is an error) of each check turned off, in the project or by a custom rule."""
    for report in ("erc.json", "drc.json"):
        for c in json.loads((export / report).read_text("utf-8"))["ignored_checks"]:
            line = f"{report[:3].upper()} {c['key']}: {c['description']}"
            yield line, c["key"] not in IGNORED_BY_DEFAULT
    for rules in sorted(folder.glob("*.kicad_dru")):
        if IGNORING_RULE.search(rules.read_text("utf-8", "replace")):
            yield f"{rules.name}: a rule with the severity 'ignore' hides what it finds", True


def describe(v):
    items = "; ".join(
        i["description"] + (f" @ {i['pos']['x']:g}, {i['pos']['y']:g}" if "pos" in i else "")
        for i in v.get("items", []))
    return f"{v['type']}: {v['description']}" + (f" [{items}]" if items else "")


def check(wt, name, export):
    if not all((export / f).is_file() for f in ("erc.json", "drc.json")) or not (export / "fab").is_dir():
        return ["not checked: the export failed"]
    errors, warned, excluded = [], Counter(), Counter()
    for source, v, is_error in violations(export):
        line = f"{source} {describe(v)}"
        if v.get("excluded") or v["severity"] == "exclusion":
            excluded[v["type"]] += 1
            print(f"excluded: {name}: {line}: {v.get('comment') or 'no reason given'}")
        elif is_error:
            errors.append(line)
        else:
            warned[v["type"]] += 1
            print(f"warning: {name}: {line}")
    for line, is_error in ignored(export, wt / "hw/pcb" / name):
        if is_error:
            errors.append(f"ignored check: {line}")
        else:
            print(f"ignored check: {name}: {line}")
    stale = compare_fab(wt / "hw/pcb" / name / "fab", export / "fab")
    if stale:
        stale.append(f"to update it: cp {export}/fab/* {wt}/hw/pcb/{name}/fab/")
    counts = [f"{len(errors)} ERC and DRC errors"]
    for title, c in (("warnings", warned), ("excluded", excluded)):
        if c:
            counts.append(f"{title}: " + ", ".join(f"{n} {t}" for t, n in sorted(c.items())))
    print(f"summary: {name}: {'; '.join(counts)}; fab/ {'out of date' if stale else 'up to date'}")
    return errors + stale


def user_names(wt):
    names = set()
    try:
        names.add(getpass.getuser())
    except (KeyError, OSError):
        pass
    git = subprocess.run(["git", "-C", str(wt), "config", "user.name"], capture_output=True, text=True)
    names.add(git.stdout.strip())
    return {n for n in names if len(n) > 2 and n.lower() not in SHARED_ACCOUNTS}


def private_data(wt, names):
    """file:line and kind; the value itself stays out of a log that the CI publishes."""
    kinds = dict(PRIVATE)
    kinds["user name"] = re.compile(
        r"(?:(?<=\\n)|(?<![\w-]))(?:" + "|".join(re.escape(n) for n in sorted({OWNER, *names}))
        + r")(?![\w-])", re.I)
    errors = []
    root = wt / "hw/pcb"
    for path in sorted(root.rglob("*")):
        parts = path.relative_to(root).parts
        if not path.is_file() or any(LOCAL.search(p) for p in parts):
            continue
        where, texts = path.relative_to(wt), {}
        try:
            if zipfile.is_zipfile(path):
                with zipfile.ZipFile(path) as z:
                    texts = {f"{where}({i.filename})": z.read(i) for i in z.infolist()}
            else:
                texts = {str(where): path.read_bytes()}
        except (OSError, zipfile.BadZipFile) as e:
            errors.append(f"{where}: broken: {e}")
        for label, data in texts.items():
            if b"\0" in data:
                continue
            for number, line in enumerate(data.decode("utf-8", "replace").splitlines(), 1):
                line = REPOSITORY.sub(" ", line)
                errors += [f"{label}:{number}: {kind}" for kind, r in kinds.items() if r.search(line)]
    return errors


def main(argv):
    command, args = argv[0], argv[1:]
    if command == "boards":
        found, errors = boards(Path(args[0]))
        if not errors:
            for name, project in found:
                print(f"{name}/{project}")
    elif command == "private":
        errors = private_data(Path(args[0]), user_names(args[0]))
    elif command == "fab":
        by_hand, errors = write_fab(args[0], Path(args[1]))
        errors = [f"{args[0]}: {e}" for e in errors]
        if by_hand:
            print(f"summary: {args[0]}: left out of the order, to solder by hand: {', '.join(by_hand)}")
    elif command == "check":
        errors = [f"{args[1]}: {e}" for e in check(Path(args[0]), args[1], Path(args[2]))]
    else:
        sys.exit(__doc__)
    for e in errors:
        print(f"error: {e}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
