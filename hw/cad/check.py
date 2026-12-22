"""Checks of the 3D model: chamber seal and volume, clearances, printable meshes, plan.py.

    python3 check.py     exit 0 when everything passes, 1 otherwise
"""

import math
import subprocess
import sys
import tempfile
from itertools import combinations, pairwise
from pathlib import Path

import numpy as np
from build123d import Pos, Rot, export_stl

from envelopes import ENVELOPES, VENDOR, ribbon_path, screen_ribbon, vendor_models
from params import *
from params import d
from parts import PARTS, REAR, box, cyl_x, cyl_y, frame_screws, hole, lf_standoffs, panel_cyl, ups_rails

HW = Path(__file__).resolve().parent.parent
INSIDE = (56, 60, 60)  # a point of the acoustic chamber
OVERLAP = 0.01  # mm3, noise of the boolean operations
STEEP = np.sin(np.radians(46))  # 45 degrees, plus the facets of the curved faces

# Pairs that touch or fit by design. They may be closer than GAP, never overlap.
CONTACTS = {
    ("front-shell", "chamber-back"): "sealed joint",
    ("front-shell", "top"): "sealed joint",
    ("chamber-back", "top"): "sealed joint",
    ("front-shell", "speaker-grille"): "ring on the panel, pegs in their holes",
    ("front-shell", "screen-frame"): "frame on its four bosses",
    ("front-shell", "speaker"): "flange on the panel, body in its cutout",
    ("chamber-back", "radiator"): "flange on the back, frame in its cutout",
    ("front-shell", "screen"): "glass on its seat, between the ribs",
    ("top", "encoder"): "body in its pocket, bushing in its hole",
    ("top", "snooze-circuit"): "circuit on its posts",
    ("top", "snooze-switches"): "plungers in their openings",
    ("screen", "screen-adapter"): "adapter glued on the screen",
    ("screen-adapter", "screen-ribbon"): "ribbon in its connector",
    ("screen-ribbon", "luckfox"): "ribbon in its connector",
    ("snooze-circuit", "snooze-switches"): "switches soldered on the circuit",
    ("front-shell", "drawer"): "rear plate on the shell, rails in the pocket of the floor",
    ("chamber-back", "drawer"): "seam between the two back plates",
    ("top", "drawer"): "rear plate under the top",
    ("snooze-bar", "top"): "stop, heel and leaf spring",
    ("snooze-bar", "snooze-switches"): "stems on the plungers",
    ("drawer", "ups"): "board on its rails",
    ("drawer", "luckfox"): "board on its standoffs",
}

# The parts that seal the chamber. The ring of the grille would hide a peg hole that goes through.
SEAL = ("front-shell", "chamber-back", "top")

LOAD = ("drawer", "ups", "amp", "luckfox")  # what slides out with the drawer
SWEEP_STEP = 2.0  # below the depth of any wall or block standing in the way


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
    for name in SEAL:
        air -= parts[name]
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


def drawer_body(drawer):
    """The drawer without the rails and standoffs that carry the boards."""
    return drawer - ups_rails() - lf_standoffs()


def check_drawer(report, parts, bought):
    """The contacts of the drawer must not hide the rest of it: its body is checked alone."""
    body = drawer_body(parts["drawer"])
    inside = body - box(-1, d.W + 1, REAR, d.D + 1, -1, d.H + 1)
    for label, shape, others in (
            ("drawer without its plate", inside, ("front-shell", "chamber-back", "top")),
            ("drawer without its supports", body, ("ups", "luckfox"))):
        for name in others:
            gap = shape.distance_to({**parts, **bought}[name])
            report.add(gap >= GAP - 1e-6, f"{label} / {name}: {gap:.2f} mm (minimum {GAP:g})")
    rails = ups_rails()
    gap, common = rails.distance_to(parts["front-shell"]), overlap(rails, parts["front-shell"])
    report.add(common <= OVERLAP, f"drawer rails / front-shell: {gap:.2f} mm, sliding fit")


def check_grille(report, parts):
    """Only the seat of the ring and the pegs touch the shell."""
    at = d.SPK["x"], d.SPK["z"], 0, 0
    clear = parts["speaker-grille"] - panel_cyl(*at, GRILLE["ring_out"] + 1, -GAP, GRILLE["peg_len"] + 1)
    gap = clear.distance_to(parts["front-shell"])
    report.add(gap >= GAP - 1e-6, f"grille without its seat / front-shell: {gap:.2f} mm (minimum {GAP:g})")


def check_frame(report, parts):
    """Only the four screw tabs touch the shell."""
    at, seat = (d.SCREEN["x"], d.SCREEN["z"]), FRAME["boss_n"]
    clear = parts["screen-frame"]
    for dx, v in frame_screws():
        clear -= panel_cyl(*at, dx, v, BOSS + 2 * GAP, seat - 1, seat + GAP)
    gap = clear.distance_to(parts["front-shell"])
    report.add(gap >= GAP - 1e-6, f"frame without its seats / front-shell: {gap:.2f} mm (minimum {GAP:g})")


def check_ribbon(report, bought):
    """Away from its two connectors, the ribbon keeps its distance from the parts they are on."""
    between = screen_ribbon(RIBBON_END)
    for name in ("screen-adapter", "luckfox"):
        gap = between.distance_to(bought[name])
        report.add(gap >= GAP - 1e-6, f"ribbon between its connectors / {name}: {gap:.2f} mm (minimum {GAP:g})")
    # Square corners: the bends are shorter, the ends in the connectors are not counted.
    used = sum(math.dist(a, b) for leg in ribbon_path() for a, b in pairwise(map(tuple, leg)))
    report.add(used <= RIBBON["length"], f"ribbon: path of {used:.0f} mm for {RIBBON['length']:g} mm")


def check_sweep(report, parts, bought):
    """Pulls the loaded drawer out of the back, step by step."""
    solids = {**parts, **bought}
    del solids["screen-ribbon"]  # it follows the drawer
    moving = {name: solids.pop(name) for name in LOAD}
    travel = d.D - min(shape.bounding_box().min.Y for shape in moving.values())
    steps = int(np.ceil(travel / SWEEP_STEP))
    hits = {}
    for i in range(1, steps + 1):
        for name, shape in moving.items():
            moved = Pos(0, i * SWEEP_STEP, 0) * shape
            for other, fixed in solids.items():
                if spread(moved, fixed) == 0 and overlap(moved, fixed) > OVERLAP:
                    hits.setdefault((name, other), []).append(i * SWEEP_STEP)
    for (name, other), at in hits.items():
        report.add(False, f"drawer way out: {name} hits {other} from {at[0]:g} to {at[-1]:g} mm out")
    report.add(not hits, f"drawer way out: loaded drawer pulled {steps * SWEEP_STEP:g} mm out in "
                         f"steps of {SWEEP_STEP:g} mm, {len(hits)} pair(s) hit")
    report.info("drawer way out: flexible ribbon and wires not checked")


def check_vendor(report, parts):
    """The boxes of envelopes.py against the manufacturer models, when they are downloaded."""
    models, missing = vendor_models(HW / "vendor")
    for name, model in models.items():
        for other, part in parts.items():
            if (other, name) == ("drawer", "luckfox"):
                common = overlap(model, part)
                report.add(common <= OVERLAP, f"{name} model / drawer: overlap of {common:.1f} mm3")
                board = d.derived()["lf_pcb"]
                under = [s for s in model.solids() if s.bounding_box().min.Z < board - 0.05]
                near = [s.distance_to(post) for post in lf_standoffs().solids() for s in under
                        if spread(s, post) < 2 * GAP]
                gap = min(near, default=2 * GAP)
                report.add(gap >= GAP - 1e-6, f"parts under the {name} model / standoffs: {gap:.2f} mm")
                part = drawer_body(part)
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
    bought = {name: make() for name, make in ENVELOPES.items()}
    check_clearances(report, parts, bought)
    check_drawer(report, parts, bought)
    check_grille(report, parts)
    check_frame(report, parts)
    check_ribbon(report, bought)
    check_sweep(report, parts, bought)
    # Over a minute, and the models are not in the repository: a test must not depend on them.
    if vendor:
        check_vendor(report, {**parts, "screen-ribbon": screen_ribbon(RIBBON_END)})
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
