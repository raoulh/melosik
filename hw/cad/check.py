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

from envelopes import ENVELOPES
from front import SPK_AT
from params import *
from parts import PARTS
from shapes import FAR, around_speaker, box, cyl_x, face_cyl, hole, slab

HW = Path(__file__).resolve().parent.parent
INSIDE = (56, 60, 60)  # a point of the acoustic chamber
OVERLAP = 0.01  # mm3, noise of the boolean operations
SKIN = 0.05  # mm, cut away so that two faces that touch are not measured
DEPTH_TOL = 0.01  # mm, noise of the boolean operations on a depth deduced from a volume
STEEP = np.sin(np.radians(46))  # 45 degrees, plus the facets of the curved faces

# Pairs that touch or fit by design. They may be closer than GAP, never overlap.
CONTACTS = {
    ("body", "face"): "face laid in its recess",
    ("body", "speaker-ring"): "ring in front of the wall",
    ("body", "screen-clamp"): "seat of the clamp on the wall",
    ("body", "speaker"): "flange on its gasket, body in its cutout",
    ("face", "speaker-ring"): "ring in its opening",
    ("face", "screen"): "glass on its lip",
    ("face", "screen-tail"): "tail folded behind the lip",
    ("face", "screen-tail-deep"): "tail folded behind the lip",
    ("speaker-ring", "speaker"): "ring over the flange",
    ("speaker-ring", "speaker-heads"): "heads in the pockets of the ring",
    ("speaker-ring", "magnets"): "magnets glued in the ring",
    ("screen-clamp", "screen"): "module pressed through the foam",
    ("screen-clamp", "clamp-heads"): "heads on the clamp",
    ("screen-clamp", "clamp-foam"): "foam glued on the clamp",
    ("speaker", "speaker-heads"): "heads on the flange",
    ("speaker-heads", "magnets"): "magnets over the steel heads",
    ("screen", "screen-adapter"): "adapter glued on the screen",
    ("screen", "screen-tail"): "tail bonded to the glass",
    ("screen", "screen-tail-deep"): "tail bonded to the glass",
    ("screen", "clamp-foam"): "foam pressed on the module",
    ("screen-adapter", "screen-tail"): "tail in its connector",
    ("screen-adapter", "screen-ribbon"): "ribbon in its connector",
    ("screen-ribbon", "luckfox"): "ribbon in its connector",
    ("amp", "bridge"): "socket on the header of the amp",
    ("bridge", "rp2040"): "module soldered under the board",
    ("rp2040", "usb-plug"): "plug in its connector",
    ("screen-adapter", "screen-tail-deep"): "tail in its connector",
}
# The same tail, drawn at the two depths its fold may take.
SAME = {"screen-tail", "screen-tail-deep"}

SEAL = ("body",)  # the parts that seal the chamber

# M3 pitch 0.5: five threads, reached only if the gasket is not pressed at all.
MIN_THREAD = 2.5


class Report:
    def __init__(self):
        self.failures = 0

    def add(self, good, text):
        self.failures += not good
        print(("ok   " if good else "FAIL ") + text)

    def gap(self, label, a, b, minimum=GAP):
        gap = a.distance_to(b)
        self.add(gap >= minimum - 1e-6, f"{label}: {gap:.2f} mm (minimum {minimum:g})")

    def info(self, text):
        print("     " + text)


def chamber(parts):
    """Gross volume of the chamber in litres, None when it opens to the outside.

    Only the wanted openings are plugged, over the wall thickness and no wider: any other hole, a
    through insert or a gap between two parts joins the chamber to the outside. The back of the
    chamber is not modelled: a plate stands in for it.
    """
    f, w, room = d.FORM, WIRE_HOLE, d.CHAMBER
    air = box(f["x0"] - 20, f["x1"] + 20, -60, f["rear"] + 20, f["z0"] - 20, f["z1"] + 20)
    for name in SEAL:
        air -= parts[name]
    air -= face_cyl(*SPK_AT, SPK_CUT, 0, room["n0"])
    air -= cyl_x(w["y"], w["z"], hole(w["d"]), *d.DIV_X)
    air -= box(room["x0"] - 1, room["x1"] + 1, room["y1"], room["y1"] + 1, room["z0"] - 1, room["z1"] + 1)
    found = [solid for solid in air.solids() if solid.is_inside(INSIDE)]
    outside = air.bounding_box().min.X
    if len(found) != 1 or found[0].bounding_box().min.X <= outside + 1:
        return None
    return found[0].volume / 1e6


def check_chamber(report, parts):
    gross = chamber(parts)
    report.add(gross is not None, "chamber closed, its openings plugged and a plate at its back")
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
    if set(names) == SAME:
        return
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
        report.gap(label, a, b)


def check_clearances(report, parts, bought):
    solids = parts | bought
    pairs = list(combinations(solids, 2))
    for names in pairs:
        check_pair(report, names, *(solids[name] for name in names))
    report.info(f"{len(pairs)} pairs, those not listed are at least {GAP:g} mm apart")


def check_seats(report, parts, bought):
    """A contact must not hide the rest of the pair: each part is checked again without its seat."""
    body, face, ring, clamp = (parts[name] for name in ("body", "face", "speaker-ring", "screen-clamp"))
    glass = slab(-FAR, d.FRONT + POCKET - SKIN)
    recess = slab(-FAR, d.FRONT + d.FACE["t"] - SKIN)
    front, behind = slab(-FAR, d.FRONT_ROOM + SKIN / 5), slab(d.FRONT_ROOM + SKIN, FAR)
    seat = face_cyl(*SPK_AT, SPK_CUT, -FAR, d.E + GAP) + face_cyl(*SPK_AT, SPK_FLANGE, -FAR, 0)
    for label, shape, other, minimum in (
            ("speaker without its cutout / body", bought["speaker"] - seat, body, GAP),
            ("clamp behind its seat / sides of the body", clamp & behind, body - front, GAP),
            # The play of the seats themselves, smaller than GAP.
            ("face / rim of its recess", face & recess, body & recess, d.FACE["gap"]),
            ("ring / edge of its opening", ring, face, RING_GAP),
            ("glass / edge of its pocket", bought["screen"] & glass, face & glass, GLASS_GAP)):
        report.gap(label, shape, other, minimum)


def check_screws(report, parts):
    """Speaker screws past the mouth of the insert hole, from the gasket fully pressed to not at all.

    The bottom of the holes is probed on the body.
    """
    reach = INSERT["depth"] + 1
    probes = [face_cyl(x, s, 1, 0, reach) for x, s in around_speaker(SPK_BOLT, SPK_SCREWS)]
    most, least = (SPK_SCREW - WASHER_T - d.SPK["flange_t"] - gasket for gasket in GASKET_RANGE)
    bottom = min(reach * (1 - overlap(probe, parts["body"]) / probe.volume) for probe in probes)
    report.add(most < bottom - DEPTH_TOL and least >= MIN_THREAD,
               f"speaker screws M3 x {SPK_SCREW:g}: {least:.1f} to {most:.1f} mm past the mouth of the "
               f"insert hole (minimum {MIN_THREAD:g}, bottom at {bottom:.1f})")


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
    dims, bed = (" x ".join(f"{v:.5g}" for v in values) for values in (size, BED))
    report.add((size <= BED).all(), f"{name}: {dims} mm in {bed} mm")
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


def run(parts, folder):
    """Runs every check on the built parts, whose STL files are in folder. True if all pass."""
    report = Report()
    check_chamber(report, parts)
    bought = {name: make() for name, make in ENVELOPES.items()}
    check_clearances(report, parts, bought)
    check_seats(report, parts, bought)
    check_screws(report, parts)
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
