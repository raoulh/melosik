"""Checks of the 3D model: chamber seal and volume, clearances, printable meshes, plan.py.

    python3 check.py     exit 0 when everything passes, 1 otherwise
"""

import subprocess
import sys
import tempfile
from itertools import combinations
from pathlib import Path

import numpy as np
from build123d import Rot, export_stl

from envelopes import ENVELOPES, VENDOR, vendor_models
from params import *
from params import d
from parts import PARTS, REAR, box, cyl_x, cyl_y, hole, panel_cyl

HW = Path(__file__).resolve().parent.parent
INSIDE = (56, 60, 60)  # a point of the acoustic chamber
OVERLAP = 0.01  # mm3, noise of the boolean operations
STEEP = np.sin(np.radians(46))  # 45 degrees, plus the facets of the curved faces

# Pairs that touch or fit by design. They may be closer than GAP, never overlap.
CONTACTS = {
    ("front-shell", "chamber-back"): "sealed joint",
    ("front-shell", "top"): "sealed joint",
    ("chamber-back", "top"): "sealed joint",
    ("front-shell", "speaker"): "flange on the panel, body in its cutout",
    ("chamber-back", "radiator"): "flange on the back, frame in its cutout",
    ("front-shell", "screen"): "glass on its seat, between the ribs",
    ("top", "encoder"): "body in its pocket, bushing in its hole",
    ("top", "snooze-circuit"): "circuit on its posts",
    ("top", "snooze-switches"): "plungers in their openings",
    ("screen", "screen-adapter"): "adapter glued on the screen",
    ("snooze-circuit", "snooze-switches"): "switches soldered on the circuit",
}


class Report:
    def __init__(self):
        self.failures = 0

    def add(self, good, text):
        self.failures += not good
        print(("ok   " if good else "FAIL ") + text)

    def info(self, text):
        print("     " + text)


def chamber(parts):
    """Gross volume of the chamber in litres, None when it opens to the outside.

    Only the three wanted openings are plugged, over the wall thickness and no wider: any
    other hole, a through insert or a gap between two parts joins the chamber to the outside.
    """
    w, s, p = WIRE_HOLE, d.SPK, d.PR
    air = box(-20, d.W + 20, -20, d.D + 20, -20, d.H + 20)
    for part in parts.values():
        air -= part
    air -= panel_cyl(s["x"], s["z"], 0, 0, hole(s["cut"]), 0, d.E)
    air -= cyl_y(p["x"], p["z"], hole(p["cut"]), REAR, d.D)
    air -= cyl_x(w["y"], w["z"], hole(w["d"]), *d.DIV_X)
    room = [solid for solid in air.solids() if solid.is_inside(INSIDE)]
    outside = air.bounding_box().min.X
    if len(room) != 1 or room[0].bounding_box().min.X <= outside + 1:
        return None
    return room[0].volume / 1e6


def check_chamber(report, parts):
    gross = chamber(parts)
    report.add(gross is not None, "chamber closed, its three openings plugged")
    if gross is None:
        return
    net = gross - d.CHAMBER_DISPLACEMENT_L
    gap = net / VOLUME_L - 1
    report.add(abs(gap) <= VOLUME_TOL,
               f"chamber {gross:.3f} L gross, {net:.3f} L net, {gap:+.1%} of {VOLUME_L} L "
               f"(limit {VOLUME_TOL:.0%})")


def spread(a, b):
    """Distance between two bounding boxes, a cheap lower bound of the real one."""
    p, q = a.bounding_box(), b.bounding_box()
    low = np.maximum(np.array(tuple(p.min)), tuple(q.min))
    high = np.minimum(np.array(tuple(p.max)), tuple(q.max))
    return np.linalg.norm(np.maximum(low - high, 0))


def overlap(a, b):
    common = a & b
    if common is None:
        return 0.0
    return sum(solid.volume for solid in common.solids())


def check_pair(report, names, a, b):
    reason = CONTACTS.get(names) or CONTACTS.get(names[::-1])
    label = " / ".join(names)
    if spread(a, b) >= GAP:
        return
    common = overlap(a, b)
    if common > OVERLAP:
        report.add(False, f"{label}: overlap of {common:.1f} mm3")
    elif reason:
        report.add(True, f"{label}: contact, {reason}")
    else:
        gap = a.distance_to(b)
        report.add(gap >= GAP - 1e-6, f"{label}: {gap:.2f} mm (minimum {GAP:g})")


def check_clearances(report, parts, bought):
    solids = parts | bought
    pairs = list(combinations(solids, 2))
    for names in pairs:
        check_pair(report, names, *(solids[name] for name in names))
    report.info(f"{len(pairs)} pairs, those not listed are at least {GAP:g} mm apart")


def check_vendor(report, parts):
    """The boxes of envelopes.py against the manufacturer models, when they are downloaded."""
    models, missing = vendor_models(HW / "vendor")
    for name, model in models.items():
        for other, part in parts.items():
            if spread(model, part) < GAP:
                gap = model.distance_to(part)
                report.add(gap >= GAP - 1e-6, f"{name} model / {other}: {gap:.2f} mm")
        report.info(f"{name} model checked: {VENDOR[name][0]}")
    for path in missing:
        report.info(f"hw/vendor/{path} not downloaded: only its envelope is checked")


def on_bed(name, shape):
    """The part as printed: turned, then laid on Z = 0."""
    turned = Rot(*PARTS[name].turn) * shape
    low = turned.bounding_box().min
    return turned.translate((-low.X, -low.Y, -low.Z))


def read_stl(path):
    """Triangles of a binary STL, as an (n, 3, 3) array."""
    raw = path.read_bytes()
    count = int.from_bytes(raw[80:84], "little")
    record = np.dtype([("normal", "<f4", 3), ("corners", "<f4", (3, 3)), ("flags", "<u2")])
    return np.frombuffer(raw, record, count, 84)["corners"].astype(float)


def open_edges(triangles):
    """Edges that do not join exactly two triangles of the same orientation."""
    # Rounded to 0.1 um: laid on the bed, a same corner comes out as 0, -0 or 1e-15.
    corners = np.round(triangles.reshape(-1, 3), 4) + 0.0
    _, ids = np.unique(corners, axis=0, return_inverse=True)
    ids = ids.reshape(-1, 3)
    ids = ids[(ids != np.roll(ids, 1, axis=1)).all(axis=1)]
    edges = np.concatenate([ids[:, [0, 1]], ids[:, [1, 2]], ids[:, [2, 0]]])
    ways, counts = np.unique(edges, axis=0, return_counts=True)
    both = {tuple(way) for way in ways}
    return int((counts > 1).sum()) + sum((b, a) not in both for a, b in both)


def overhang(triangles):
    """Area in mm2 of the faces beyond 45 degrees that do not lie on the bed."""
    a, b, c = triangles[:, 0], triangles[:, 1], triangles[:, 2]
    normals = np.cross(b - a, c - a)
    double = np.linalg.norm(normals, axis=1)
    down = normals[:, 2] < -STEEP * double
    return double[down & (triangles[:, :, 2].max(axis=1) > 0.05)].sum() / 2


def check_mesh(report, name, shape, path):
    triangles = read_stl(path)
    size = np.ptp(triangles.reshape(-1, 3), axis=0)
    report.add((size <= BED).all(),
               f"{name}: {' x '.join(f'{v:.1f}' for v in size)} mm in a {BED:g} mm cube")
    a, b, c = triangles[:, 0], triangles[:, 1], triangles[:, 2]
    volume = np.einsum("ij,ij->i", a, np.cross(b, c)).sum() / 6
    bad = open_edges(triangles)
    report.add(bad == 0, f"{name}: closed and manifold mesh ({bad} faulty edges)")
    report.add(abs(volume / shape.volume - 1) < 0.005,
               f"{name}: mesh of {volume / 1000:.1f} cm3, solid of {shape.volume / 1000:.1f} cm3")
    report.info(f"{name}: {overhang(triangles):.0f} mm2 of bridges and overhangs beyond 45 degrees")


def write_stl(folder, name, shape):
    path = folder / f"a-{name}.stl"
    if not export_stl(on_bed(name, shape), str(path), tolerance=0.05, angular_tolerance=0.2):
        raise RuntimeError(f"{path}: export failed")
    return path


def run(parts, folder, vendor=False):
    """Runs every check on the built parts, whose STL files are in folder. True if all pass."""
    report = Report()
    check_chamber(report, parts)
    check_clearances(report, parts, {name: make() for name, make in ENVELOPES.items()})
    # Over a minute, and the models are not in the repository: a test must not depend on them.
    if vendor:
        check_vendor(report, parts)
    for name, shape in parts.items():
        check_mesh(report, name, shape, folder / f"a-{name}.stl")
    plan = subprocess.run([sys.executable, HW / "enclosure-a" / "plan.py", "--check"],
                          capture_output=True, text=True)
    report.add(plan.returncode == 0, "plan.py --check")
    if plan.returncode:
        print(plan.stdout[-2000:] + plan.stderr[-2000:])
    print(f"{report.failures} failure(s)")
    return report.failures == 0


def main():
    parts = {name: part.build() for name, part in PARTS.items()}
    with tempfile.TemporaryDirectory() as folder:
        for name, shape in parts.items():
            write_stl(Path(folder), name, shape)
        return 0 if run(parts, Path(folder)) else 1


if __name__ == "__main__":
    sys.exit(main())
