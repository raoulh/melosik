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

from envelopes import (ENVELOPES, VENDOR, luckfox_under, ribbon_path, screen_ribbon, ups_under,
                       vendor_models)
from params import *
from parts import (CEIL, PARTS, REAR, box, cyl_x, cyl_y, cyl_z, frame_screws, hole, lf_standoffs,
                   panel_box, panel_cyl, screen_ribs, snooze_angle, snooze_beams, snooze_pins,
                   snooze_stems, snooze_turn, ups_rails)

HW = Path(__file__).resolve().parent.parent
INSIDE = (56, 60, 60)  # a point of the acoustic chamber
OVERLAP = 0.01  # mm3, noise of the boolean operations
DEPTH_TOL = 0.01  # mm, the same noise on a depth deduced from a volume
STEEP = np.sin(np.radians(46))  # 45 degrees, plus the facets of the curved faces

# Pairs that touch or fit by design. They may be closer than GAP, never overlap.
CONTACTS = {
    ("front-shell", "chamber-back"): "sealed joint",
    ("front-shell", "top"): "sealed joint",
    ("chamber-back", "top"): "sealed joint",
    ("front-shell", "speaker-grille"): "ring on the panel, pegs in their holes",
    ("front-shell", "screen-frame"): "frame on its four bosses",
    ("front-shell", "speaker"): "flange on its gasket, body in its cutout",
    ("chamber-back", "radiator"): "flange on its gasket, frame in its cutout",
    ("front-shell", "screen"): "glass on its seat, between the ribs",
    ("top", "encoder"): "body in its pocket, bushing in its hole",
    ("top", "snooze-circuit"): "circuit on its posts",
    ("top", "snooze-switches"): "plungers in their openings",
    ("screen", "screen-adapter"): "adapter glued on the screen",
    ("screen", "screen-tail"): "tail bonded to the glass",
    ("screen-adapter", "screen-tail"): "tail in its connector",
    ("screen-adapter", "screen-ribbon"): "ribbon in its connector",
    ("screen-ribbon", "luckfox"): "ribbon in its connector",
    ("snooze-circuit", "snooze-switches"): "switches soldered on the circuit",
    ("front-shell", "drawer"): "rear plate on the shell, rails in the pocket of the floor",
    ("chamber-back", "drawer"): "seam between the two back plates",
    ("top", "drawer"): "rear plate under the top",
    ("snooze-bar", "top"): "stop, heel and leaf spring",
    ("snooze-bar", "snooze-switches"): "stems on the plungers",
    ("snooze-bar", "snooze-bracket"): "ears between the knuckles",
    ("snooze-bar", "snooze-pins"): "pins tight in the knuckles",
    ("snooze-bracket", "snooze-pins"): "pins free in the ears",
    ("snooze-bracket", "top"): "plate on its two posts",
    ("snooze-bracket", "snooze-screws"): "heads under the plate",
    ("top", "snooze-screws"): "screws in their inserts",
    ("drawer", "ups"): "board on its rails",
    ("drawer", "luckfox"): "board on its standoffs",
}

# The parts that seal the chamber. The ring of the grille would hide a peg hole that goes through.
SEAL = ("front-shell", "chamber-back", "top")

LOAD = ("drawer", "ups", "amp", "luckfox")  # what slides out with the drawer
HINGE_PLAY = 0.5  # between the bar pressed on its stop and the top around it
# MPa, estimated for printed PETG: the test piece of the tab decides.
PETG_E = 2000
PETG_BEND = 30
# M3 pitch 0.5: five threads, reached only if the gasket is not pressed at all.
MIN_THREAD = 2.5
SWEEP_STEP = 2.0  # below the depth of any wall or block standing in the way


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
        report.gap(label, a, b)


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
            report.gap(f"{label} / {name}", shape, {**parts, **bought}[name])
    report.gap("drawer rails, sliding / front-shell", ups_rails(), parts["front-shell"], UPS_RAIL_LIFT)
    # The boards rest on their supports: only what is under them can show a support too wide.
    report.gap("drawer rails / parts under the UPS module", ups_rails(), ups_under())
    report.gap("standoffs / parts under the Luckfox", lf_standoffs(), luckfox_under())


def check_grille(report, parts):
    """Only the seat of the ring and the pegs touch the shell."""
    at = d.SPK["x"], d.SPK["z"], 0, 0
    clear = parts["speaker-grille"] - panel_cyl(*at, GRILLE["ring_out"] + 1, -GAP, GRILLE["peg_len"] + 1)
    report.gap("grille without its seat / front-shell", clear, parts["front-shell"])


def check_frame(report, parts):
    """Only the four screw tabs touch the shell."""
    at, seat = (d.SCREEN["x"], d.SCREEN["z"]), FRAME["boss_n"]
    clear = parts["screen-frame"]
    for dx, v in frame_screws():
        clear -= panel_cyl(*at, dx, v, BOSS + 2 * GAP, seat - 1, seat + GAP)
    report.gap("frame without its seats / front-shell", clear, parts["front-shell"])


def check_seats(report, parts, bought):
    """A contact must not hide the rest of the pair: each part is checked again without its seat."""
    shell, top, back = parts["front-shell"], parts["top"], parts["chamber-back"]
    scr, spk, pr, enc, enc_top = d.SCREEN, d.SPK, d.PR, d.ENC, d.derived()["enc_mount"]
    posts = top - box(-1, d.W + 1, -1, d.D + 1, CEIL, d.H + 1)
    glass = panel_box(scr["x"], scr["z"], 0, 0, scr["glass"] + 1, scr["glass"] + 1, 0, d.E + GAP)
    bore = panel_cyl(spk["x"], spk["z"], 0, 0, hole(spk["cut"]), -d.GASKET, d.E + GAP)
    frame = cyl_y(pr["x"], pr["z"], hole(pr["cut"]), REAR - GAP, d.D + d.GASKET)
    w, h = ENC_BODY[0] / 2, ENC_BODY[1] / 2
    pocket = (box(enc["x"] - w, enc["x"] + w, enc["y"] - h, enc["y"] + h, CEIL - GAP, enc_top)
              + cyl_z(enc["x"], enc["y"], ENC_HOLE, enc_top, d.H + GAP))
    sn = SNOOZE
    screws = [cyl_z(x, sn["post_y"], BOSS + 2 * GAP, CEIL - 30, CEIL) for x in sn["posts_x"]]
    for label, shape, other in (
            ("posts of the top / front-shell", posts, shell),
            ("posts of the top / chamber-back", posts, back),
            ("screen without its seat / front-shell without its ribs", bought["screen"] - glass, shell - screen_ribs()),
            ("speaker without its cutout / front-shell", bought["speaker"] - bore, shell),
            ("radiator without its cutout / chamber-back", bought["radiator"] - frame, back),
            ("encoder without its pocket / top", bought["encoder"] - pocket, top),
            ("snooze circuit without its posts / top", bought["snooze-circuit"] - screws, top)):
        report.gap(label, shape, other)
    # The play of the seats themselves, smaller than GAP.
    report.gap("screen / its ribs", bought["screen"], screen_ribs(), SCREEN_FIT)
    body = bought["encoder"] & box(0, d.W, 0, d.D, CEIL - 1, enc_top - ENC_FIT)
    report.gap("encoder / sides of its pocket", body, top, ENC_FIT)


def check_screws(report, shell):
    """Screw past the mouth of the insert hole, from the gasket fully pressed to not pressed at all.

    The bottom of the holes is probed on the shell. The gasket is under the flange: outside the
    mouth on the speaker, outside the chamber back on the radiator.
    """
    spk, pr, half = d.SPK, d.PR, d.PR["bolt"] / math.sqrt(8)
    reach = INSERT["depth"] + 1
    ring = [math.radians(k * 360 / SPK_SCREWS) for k in range(SPK_SCREWS)]
    for name, length, held, probes in (
            ("speaker", SPK_SCREW, spk["flange_t"],
             [panel_cyl(spk["x"], spk["z"], SPK_BOLT / 2 * math.cos(a), SPK_BOLT / 2 * math.sin(a), 1, 0, reach)
              for a in ring]),
            ("radiator", PR_SCREW, pr["flange_t"] + d.E,
             [cyl_y(pr["x"] + dx, pr["z"] + dz, 1, REAR - reach, REAR)
              for dx in (-half, half) for dz in (-half, half)])):
        most, least = (length - WASHER_T - held - gasket for gasket in GASKET_RANGE)
        bottom = min(reach * (1 - overlap(probe, shell) / probe.volume) for probe in probes)
        report.add(most < bottom - DEPTH_TOL and least >= MIN_THREAD,
                   f"{name} screws M3 x {length:g}: {least:.1f} to {most:.1f} mm past the mouth of the "
                   f"insert hole (minimum {MIN_THREAD:g}, bottom at {bottom:.1f})")


def check_ribbon(report, bought):
    """Away from its two connectors, the ribbon keeps its distance from the parts they are on."""
    between = screen_ribbon(RIBBON_END)
    for name in ("screen-adapter", "luckfox"):
        report.gap(f"ribbon between its connectors / {name}", between, bought[name])
    # Square corners: the bends are shorter, the ends in the connectors are not counted.
    used = sum(math.dist(a, b) for leg in ribbon_path() for a, b in pairwise(map(tuple, leg)))
    report.add(used <= RIBBON["length"], f"ribbon: path of {used:.0f} mm for {RIBBON['length']:g} mm")


def check_snooze(report, parts, bought):
    """The bar turns from rest to its stop without touching anything else, and works both switches."""
    sn, c = SNOOZE, d.SNOOZE
    bar, top, bracket, switches = parts["snooze-bar"], parts["top"], parts["snooze-bracket"], bought["snooze-switches"]
    angle, front = snooze_angle(), c["y0"] + sn["skin"]

    # The leaf spring bends with the bar: it leaves the top, and is checked at the end of its stroke.
    x, y, w = sn["leaf_x"], sn["leaf_y"], sn["leaf_w"] / 2
    fixed = top - box(x - sn["leaf_len"], x, y - w, y + w, CEIL - 1, d.H + 1)
    stems = snooze_stems()
    pressed = snooze_turn(bar - box(c["x0"], c["x1"], y - 9, sn["pivot_y"] - 3, d.H - 9, d.H - 0.01), angle)
    for name, other in {"top": fixed, "snooze-bracket": bracket, **bought}.items():
        common = overlap(pressed, other)
        report.add(common <= OVERLAP, f"bar pressed / {name}: overlap of {common:.2f} mm3")
    for name, stem in zip(("left", "right"), stems, strict=True):
        gap = min(stem.distance_to(fixed), snooze_turn(stem, angle).distance_to(fixed))
        report.add(gap >= GAP - 1e-6, f"{name} stem / its opening: {gap:.2f} mm (minimum {GAP:g})")

    seat = box(c["x0"], c["x1"], c["y0"] - 1, front, d.H - 1, d.H + 1)
    area = overlap(Pos(0, 0, -0.1) * pressed & seat, fixed) / 0.1
    report.add(area > 50, f"stop of the bar: {area:.0f} mm2 on the top (minimum 50)")
    heel = overlap(snooze_turn(bar, -3), fixed)
    report.add(heel > OVERLAP, "the heel stops the bar before 3 degrees upwards")

    # Out of the stop, the heel and the opening of the leaf spring, only a play has to remain.
    clear = pressed - box(c["x0"] - 1, c["x1"] + 1, c["y0"] - 1, front, d.H - 3, d.H + 9)
    clear -= box(*sn["heel_x"], sn["pivot_y"], sn["pivot_y"] + 9, d.H - 3, d.H + 9)
    clear -= box(x - sn["leaf_len"], x, y - 3, y + 3, d.H - 9, d.H + 9)
    report.gap("bar pressed without its stop / top", clear, fixed, HINGE_PLAY)

    sag = (sn["pivot_y"] - y) * math.sin(math.radians(angle))
    bent = Pos(x, 0, d.H) * Rot(0, -math.degrees(math.asin(sag / sn["leaf_len"])), 0) * box(
        -sn["leaf_len"], 0, y - w, y + w, -sn["leaf_t"], 0)
    gap = min(bent.distance_to(switches), bent.distance_to(bought["snooze-circuit"]))
    report.add(gap >= GAP - 1e-6, f"leaf spring pressed / switches: {gap:.2f} mm (minimum {GAP:g})")

    plate = bracket - box(0, d.W, 0, d.D, CEIL - 1, d.H + 9)
    report.gap("bracket without its ears / bar", plate, bar)
    seated = bracket
    for sx in sn["bracket_screws"]:
        z = CEIL - INSERT["depth"]
        seated -= cyl_z(sx, sn["bracket_screw_y"], BOSS + 2 * GAP, z - GAP, z + 1)
    report.gap("bracket without its seats / top", seated, top)

    way = [Pos(side * (sn["pin_len"] + 1), 0, 0) * pin for side, pin in zip((-1, 1), snooze_pins(sn["pin"]), strict=True)]
    common = sum(overlap(pin, other) for pin in way for other in (parts | bought).values())
    report.add(common <= OVERLAP, f"way in of the pins from the ends of the bar: overlap of {common:.2f} mm3")
    check_snooze_travel(report, stems[0], snooze_turn(stems[0], angle))


def check_snooze_travel(report, rest, pressed):
    """Heights of the tip of a stem against the travel of the switch, over its whole tolerance range."""
    sn, board = SNOOZE, d.SNOOZE["sw_pcb"] + SNOOZE["pcb_t"]
    high, low = (board + D2F["op"] + side * D2F["op_tol"] for side in (1, -1))
    z0, z1 = (stem.bounding_box().min.Z for stem in (rest, pressed))
    # Beam held at both ends, its middle stiffened by the stem, pushed in its middle.
    span = snooze_beams()[0][1] - snooze_beams()[0][0] - sn["tab_stem"]
    stiffness = 16 * PETG_E * sn["tab_w"] * sn["tab_t"] ** 3 / span ** 3
    excess = high - D2F["ot"] - z1
    stress = 12 * PETG_E * sn["tab_t"] * excess / span ** 2
    room = d.H + d.SNOOZE["h"] - sn["skin"] - sn["tab_z"] - sn["tab_t"]
    report.info(f"stem: {z0 - z1:.2f} mm of travel, tab {stiffness:.1f} N/mm, switch between {low - z1:.2f} and "
                f"{high - z1:.2f} mm before the stop")
    play = z0 - max(d.SNOOZE["sw_top"], high + D2F["md"])
    report.add(play >= 0.1, f"at rest, stem above the free plunger: {play:.2f} mm (minimum 0.1)")
    left = low - z1 - D2F["force"] / stiffness
    report.add(left >= 0.1, f"travel left once the latest switch has worked, tab bent: {left:.2f} mm (minimum 0.1)")
    report.add(excess <= room - 0.3, f"overtravel taken by the tab: {excess:.2f} mm for {room - 0.3:.2f} mm")
    report.add(stress <= PETG_BEND, f"tab: {excess * stiffness:.1f} N, {stress:.0f} MPa (maximum {PETG_BEND:g})")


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
                # A model placed too high would have nothing under the board, and pass.
                report.add(bool(under) and gap >= GAP - 1e-6,
                           f"{len(under)} parts under the {name} model / standoffs: {gap:.2f} mm")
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
    check_seats(report, parts, bought)
    check_screws(report, parts["front-shell"])
    check_ribbon(report, bought)
    check_snooze(report, parts, bought)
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
