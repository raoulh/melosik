"""Checks of the 3D model: chamber seal and volume, clearances, printable meshes, plan.py.

    python3 check.py     exit 0 when everything passes, 1 otherwise
"""

import subprocess
import sys
import tempfile
from itertools import combinations
from math import dist
from pathlib import Path

import numpy as np
from build123d import export_stl

from check_assembly import check_assembly, check_ways_past
from check_controls import check_controls
from check_drawer import (check_amp_holes, check_amp_supply, check_button_wires, check_drawer,
                          check_light_wires, check_luckfox_nuts, check_ribbon, check_usb_link,
                          check_vendor)
from check_form import check_form
from check_ring import check_ring
from controls import heights, pill
from envelopes import ENVELOPES
from fixings import DRAWER_Y, FLOOR, light_relief, light_roof, light_seat
from front import SPK_AT, hull, shell
from measure import HW, OVERLAP, Report, overlap, spread
from parts import BODIES, MAINS_PARTS, PARTS, PRINTED, kept
from rear import PLATE, SPLIT, grille_holes, radiator_screws
from shapes import *  # noqa: F403
from snooze import bosses as snooze_bosses

INSIDE = (56, 60, 60)  # a point of the acoustic chamber
SKIN = 0.05  # mm, cut away so that two faces that touch are not measured
DEPTH_TOL = 0.01  # mm, noise of the boolean operations on a depth deduced from a volume
STEEP = np.sin(np.radians(46))  # 45 degrees, plus the facets of the curved faces
REAR = ("chamber-back", "drawer", "rear-cap")
NO_SUPPORT = {"rear-cap"}  # its edge above the bed is visible: supports would mark it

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
    ("bridge", "button-plug"): "header soldered on the board",
    ("button-plug", "button-wires"): "wires of the housing",
    ("rp2040", "usb-plug"): "plug in its connector",
    ("usb-plug", "usb-cable"): "cable of the plug",
    ("usb-joints", "usb-cable"): "wires out of the jacket",
    ("usb-joints", "luckfox"): "soldered under the USB-A port",
    ("screen-adapter", "screen-tail-deep"): "tail in its connector",
    ("body", "chamber-back"): "plate on its seat, sealant between them",
    ("body", "drawer"): "rear plate on its bosses",
    ("body", "rear-cap"): "rim against the body",
    ("body", "plinth"): "screwed under the floor",
    ("plinth", "feet"): "feet stuck under it",
    ("body", "light-board"): "board on its two lips, against its stop",
    ("light-board", "light-wires"): "wires through the board",
    ("luckfox", "luckfox-plug"): "housing on the header",
    ("luckfox-plug", "light-wires"): "wires of the housing",
    ("chamber-back", "radiator"): "flange on its gasket, body in its cutout",
    ("chamber-back", "rear-cap"): "pegs in their holes",
    ("drawer", "rear-cap"): "pegs in their sockets",
    ("drawer", "ups"): "board on its rails and in its slit",
    ("drawer", "cell-plate"): "rear edge of the plate in its slit",
    ("ups", "cell-plate"): "plate on the holder of the cells",
    ("ups", "ups-posts"): "standoffs on the board",
    ("ups-posts", "cell-plate"): "plate on its standoffs",
    ("cell-plate", "plate-screws"): "heads on the plate",
    ("drawer", "luckfox"): "board on its standoffs",
    **{("drawer", f"luckfox-screw-{name}"): "head under the upper tray, screw in its hole" for name in LF_HOLES},
    **{("luckfox", f"luckfox-screw-{name}"): "screw in its hole, nut on the board" for name in LF_HOLES},
    ("drawer", "amp"): "board on its rear seats, under the lip",
    ("drawer", "amp-spacer"): "loose spacer on the lower tray",
    ("drawer", "amp-screw-rear"): "screw in its support, nut in its slot",
    ("drawer", "amp-screw-front"): "nut in the groove of the lower tray",
    ("amp", "amp-spacer"): "board on its loose spacer",
    ("amp", "amp-screw-rear"): "head on the board",
    ("amp", "amp-screw-front"): "head on the board",
    ("amp-spacer", "amp-screw-front"): "screw through the spacer",
    ("drawer", "amp-fuse"): "base stuck on the floor, tie through its slots",
    ("drawer", "amp-wires"): "wires along the left wall",
    ("ups", "amp-wires"): "plug in the BAT connector",
    ("amp-fuse", "amp-wires"): "wires of the holder",
    ("drawer", "jack"): "flange in its pocket, against the lip",
    ("drawer", "jack-key"): "key in its groove",
    ("jack", "jack-key"): "key behind the flange, along the flats",
    ("jack", "charger-plug"): "grip against the ring of the jack",
    ("drawer", "charger-plug"): "grip against the ring, that stands out of the lip",
    ("drawer", "switch"): "in its hole of the plate",
    ("body", "snooze-pad"): "block in its opening, leaves on their bosses",
    ("body", "snooze-stop"): "both screwed on the bosses, the leaf between them",
    ("body", "snooze-screws"): "screws in their inserts",
    ("body", "encoder"): "body in its frame, bushing in its hole",
    ("body", "standby-circuit"): "board on its bosses",
    ("body", "standby-cap"): "cap in its hole, flange under the roof",
    ("body", "standby-screws"): "screws in their inserts",
    ("snooze-pad", "snooze-stop"): "leaves held on the frame",
    ("snooze-pad", "snooze-switches"): "tabs over the plungers",
    ("snooze-pad", "snooze-screws"): "screws through the leaves",
    ("snooze-stop", "snooze-circuit"): "board on the columns of the frame",
    ("snooze-stop", "snooze-screws"): "screws through the columns",
    ("snooze-circuit", "snooze-switches"): "switches soldered on the board",
    ("snooze-circuit", "snooze-plug"): "header soldered on the board",
    ("snooze-circuit", "snooze-screws"): "heads under the board",
    ("standby-cap", "standby-switch"): "cap resting on the plunger",
    ("standby-circuit", "standby-switch"): "switch soldered on the board",
    ("standby-circuit", "standby-screws"): "heads under the board",
    ("standby-circuit", "standby-plug"): "header soldered on the board",
    ("encoder", "knob"): "knob on the shaft, over the nut",
}
# The same tail, drawn at the two depths its fold may take.
SAME = {"screen-tail", "screen-tail-deep"}

SEAL = ("body", "chamber-back")  # the parts that seal the chamber

GRILLE_CM2 = 16  # open area drawn by the design study


def chamber(parts):
    """Gross volume of the chamber in litres, None when it opens to the outside.

    Only the wanted openings are plugged, over the wall thickness and no wider: any other hole, a
    through insert or a gap between two parts joins the chamber to the outside.
    """
    f, w, room = d.FORM, WIRE_HOLE, d.CHAMBER
    air = box(f["x0"] - 20, f["x1"] + 20, -60, f["rear"] + 20, f["z0"] - 20, f["z1"] + 20)
    for name in SEAL:
        air -= parts[name]
    air -= face_cyl(*SPK_AT, SPK_CUT, 0, room["n0"])
    air -= cyl_x(w["y"], w["z"], hole(w["d"]), *d.DIV_X)
    air -= cyl_y(d.PR["x"], d.PR["z"], d.PR["cut"] + 1, room["y1"], room["y1"] + 1)
    found = [solid for solid in air.solids() if solid.is_inside(INSIDE)]
    outside = air.bounding_box().min.X
    if len(found) != 1 or found[0].bounding_box().min.X <= outside + 1:
        return None
    return found[0].volume / 1e6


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


def check_pair(report, names, a, b, contacts=CONTACTS):
    if set(names) == SAME:
        return
    reason = contacts.get(names) or contacts.get(names[::-1])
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
            ("glass / edge of its pocket", bought["screen"] & glass, face & glass, GLASS_GAP),
            ("heads on the flange of the speaker / ring", bought["speaker-heads"], ring, HEAD_PLAY),
            ("heads on the flange of the speaker / magnets", bought["speaker-heads"], bought["magnets"], HEAD_PLAY)):
        report.gap(label, shape, other, minimum)


def between(y0, y1):
    return box(-FAR, FAR, y0, y1, -FAR, FAR)


def check_rear_seats(report, parts, bought):
    """The same for the parts of the rear, each against what it sits on."""
    body, back, drawer, cap = (parts[name] for name in ("body", "chamber-back", "drawer", "rear-cap"))
    seat = d.CHAMBER["y1"]
    pegs = {name: sum((cyl_y(x, z, CAP_PEG["d"] + SKIN, -FAR, SPLIT) for x, z in places), Part())
            for name, places in CAP_PEGS.items()}
    sockets = sum((cyl_y(x, z, CAP_PEG["d"] + SKIN, -FAR, PLATE + GAP)
                   for x, z in CAP_PEGS["drawer"]), Part())
    for label, shape, other, minimum in (
            ("bosses of the chamber back / body", back & between(-FAR, seat - SKIN), body, GAP),
            ("drawer without its plate / body", drawer & between(-FAR, DRAWER_Y - SKIN), body, GAP),
            ("rear cap without its pegs / drawer", cap - sockets, drawer, GAP),
            ("notch of the rear cap / plate of the cells", cap, bought["cell-plate"], CELL_PLATE["cap"]),
            # The play of the seats themselves, smaller than GAP.
            ("chamber back / edge of its seat", back & between(seat + SKIN, FAR), body & between(seat + SKIN, FAR),
             BACK_GAP),
            ("drawer plate / edge of its opening", drawer & between(DRAWER_Y + SKIN, FAR),
             body & between(DRAWER_Y + SKIN, FAR), BACK_GAP),
            ("pegs of the cap / chamber back", cap & pegs["body"], back, CAP_PEG["play"]),
            ("pegs of the cap / body", cap & pegs["body"], body, CAP_PEG["end"]),
            ("pegs of the cap / drawer", cap & sockets, drawer, min(CAP_PEG["play"], CAP_PEG["end"])),
            ("radiator in its cutout / chamber back", bought["radiator"] & between(-FAR, SPLIT - SKIN), back, 0.5)):
        report.gap(label, shape, other, minimum)


def check_screws(report, parts):
    """Screws past the mouth of the insert hole, over the range of each gasket, the longest and the
    shortest screw included.

    The bottom of the holes is probed on the part that carries them.
    """
    speaker = [face_cyl(x, s, 1, 0, INSERT["depth"] + 1) for x, s in around_speaker(SPK_BOLT, SPK_SCREWS)]
    radiator = [cyl_y(x, z, 1, SPLIT - PR_HOLE - 1, SPLIT) for x, z in radiator_screws()]
    for name, part, length, held, gaskets, reach, probes in (
            ("speaker", "body", SPK_SCREW, UNDER_HEAD_T + d.SPK["flange_t"], SPK_GASKET_RANGE,
             INSERT["depth"] + 1, speaker),
            ("radiator", "chamber-back", PR_SCREW, d.PR["flange_t"], PR_GASKET_RANGE, PR_HOLE + 1, radiator)):
        most, least = (length + tol - held - gasket
                       for tol, gasket in zip((SCREW_LENGTH_TOL, -SCREW_LENGTH_TOL), gaskets))
        bottom = min(reach * (1 - overlap(probe, parts[part]) / probe.volume) for probe in probes)
        report.add(most < bottom - DEPTH_TOL and least >= MIN_THREAD,
                   f"{name} screws M3 x {length:g}, gasket of {gaskets[0]:g} to {gaskets[1]:g}: "
                   f"{least:.2f} to {most:.2f} mm past the mouth of the "
                   f"insert hole (minimum {MIN_THREAD:g}, bottom at {bottom:.1f})")


def check_grille(report):
    holes = grille_holes()
    area = sum(np.pi / 4 * dia ** 2 for _, _, dia in holes) / 100
    report.add(area >= GRILLE_CM2, f"grille of the radiator: {len(holes)} holes, {area:.1f} cm2 "
                                   f"(minimum {GRILLE_CM2:g})")


def on_bed(name, shape):
    """The part as printed: turned, then laid on Z = 0."""
    turned = Rot(*{**PRINTED, **MAINS_PARTS}[name].turn) * shape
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
    over = overhang(triangles)
    text = f"{name}: {over:.0f} mm2 of bridges and overhangs beyond 45 degrees"
    if name in NO_SUPPORT:
        report.add(over < 1, f"{text} (none allowed)")
    else:
        report.info(text)


def write_stl(folder, name, shape):
    path = folder / f"a-{name}.stl"
    if not export_stl(on_bed(name, shape), str(path), tolerance=0.05, angular_tolerance=0.1):
        raise RuntimeError(f"{path}: export failed")
    return path


def check_feet(report, parts):
    """The feet stick on plain material, and leave under the plinth the section of the slots of the floor."""
    low, r, slot, air = FLOOR - PLINTH["h"], d.FOOT["d"] / 2, INLET, PLINTH_AIR
    around = box(PLINTH["x0"] - 20, PLINTH["x1"] + 20, PLINTH["y0"] - 20, PLINTH["y1"] + 20, low, low + 0.2)
    empty = around - parts["plinth"]
    for x, y in FEET:
        report.gap(f"foot at {x:g}, {y:g} / edge, screws and opening of the plinth",
                   cyl_z(x, y, d.FOOT["d"], low, low + 0.2), empty)
    # Shortest line around the opening: along each of its edges, or through a foot when that is shorter.
    corners = [(air[i], air[j]) for i, j in (("x0", "y0"), ("x1", "y0"), ("x1", "y1"), ("x0", "y1"))]
    line = sum(min([dist(a, b)] + [dist(a, foot) + dist(b, foot) - 2 * r for foot in FEET])
               for a, b in zip(corners, corners[1:] + corners[:1]))
    section, need = line * d.FOOT["h"], slot["count"] * slot["w"] * (slot["y1"] - slot["y0"])
    report.add(section >= need, f"air under the plinth, between the feet: {section:.0f} mm2 "
                                f"(slots of the floor {need:.0f} mm2)")


def option_places():
    """Where each option stands in a body that has it. Not read from a body: one whose option could not be
    left out would show no difference with the full one, and nowhere to look."""
    outer = hull()
    return {
        "snooze": pill(PAD, PAD["rim"], heights(outer)["pad"], FAR) + snooze_bosses(outer)[0],
        "light_sensor": sum(light_seat(outer), cyl_z(LIGHT["x"], LIGHT["y"], LIGHT["d"], light_roof(outer), FAR)),
    }


def check_closed(report, name, body, changed):
    """Nothing but the plain wall where an option was: no hole left, nothing hanging under it."""
    plain, places = shell(), option_places()
    # The dish of the knob and the material under it, in every body, reach over the seat of the light sensor.
    knob = cyl_z(KNOB["x"], KNOB["y"], KNOB["land"] + SKIN, heights(hull())["encoder"] - SKIN, FAR)
    spots = {f"at the place of {option}": [places[option]] for option in BODIES[name]}
    for where, pieces in (spots | {"where it differs from the full body": changed.solids()}).items():
        missing, extra = 0.0, 0.0
        for piece in pieces:
            b = piece.bounding_box()
            place = box(b.min.X, b.max.X, b.min.Y, b.max.Y, b.min.Z, FAR) - knob
            here, wall = body & place, plain & place
            missing += sum(solid.volume for solid in (wall - here).solids())
            extra += sum(solid.volume for solid in (here - wall).solids())
        report.add(max(missing, extra) <= OVERLAP,
                   f"{name}: plain wall {where} ({missing:.2f} mm3 missing, {extra:.2f} mm3 too many)")
    if "snooze" in BODIES[name]:
        probe = cyl_z(PAD["x"], PAD["y"], 1, 90, FAR)
        thick = overlap(body, probe) / (np.pi / 4)
        report.add(thick >= d.E - DEPTH_TOL,
                   f"{name}: top {thick:.2f} mm thick, upright, in the middle of the place of the pad (at least {d.E:g})")


def difference(full, body):
    return Part() + [*(full - body).solids(), *(body - full).solids()]


def check_body(report, name, parts, bought):
    """A body without an option. What it shares with the full one is checked there: only what differs is
    measured against the parts that stay. Away from it, they keep their seats and their ways."""
    full, body = parts["body"], PRINTED[name].shape()
    report.info(f"--- {name}")
    changed = difference(full, body)
    check_closed(report, name, body, changed)
    parts, bought = kept(name, parts | {"body": body}), kept(name, bought)
    around = {other: solid for other, solid in (parts | bought).items() if other != "body"}
    for other, solid in around.items():
        # The slot of the light sensor is open to the rear: closed, its end is part of the seats there.
        check_pair(report, ("body" if other in REAR else name, other), changed, solid)
    report.info(f"{name}: {len(around)} parts, those not listed are at least {GAP:g} mm from what changes")
    check_chamber(report, parts)
    check_rear_seats(report, parts, bought)
    check_controls(report, parts, bought)
    check_ways_past(report, around, {name: changed})


def run(parts, folder):
    """Runs every check on the built parts, whose STL files are in folder. True if all pass."""
    report = Report()
    check_chamber(report, parts)
    bought = {name: make() for name, make in ENVELOPES.items()}
    # The sensor board only enters a body whose slot was sanded; the exported part does not show it.
    sanded = {**parts, "body": parts["body"] - light_relief(hull())}
    check_clearances(report, sanded, bought)
    check_seats(report, parts, bought)
    check_rear_seats(report, parts, bought)
    check_screws(report, parts)
    check_ring(report, parts)
    check_grille(report)
    check_feet(report, parts)
    # Drawn at full excursion.
    report.gap("radiator at full travel / rear cap", bought["radiator"], parts["rear-cap"])
    check_drawer(report, parts, bought)
    check_amp_holes(report, parts)
    check_luckfox_nuts(report)
    check_usb_link(report, parts, bought)
    check_ribbon(report, parts, bought)
    check_button_wires(report, bought)
    check_light_wires(report, parts, bought)
    check_amp_supply(report, parts, bought)
    check_vendor(report, parts, bought)
    check_controls(report, parts, bought)
    check_assembly(report, sanded, bought)
    for name in BODIES:
        check_body(report, name, parts, bought)
    for name, part in PRINTED.items():
        check_mesh(report, name, part.flat(), folder / f"a-{name}.stl")
    from check_mains import check_mains  # imports this module
    print("drawer without a battery:")
    check_mains(report, sanded, folder)
    check_form(report)
    plan = subprocess.run([sys.executable, HW / "enclosure-a" / "plan.py", "--check"],
                          capture_output=True, text=True)
    report.add(plan.returncode == 0, "plan.py --check")
    if plan.returncode:
        print(plan.stdout[-2000:] + plan.stderr[-2000:])
    print(f"{report.failures} failure(s)")
    return report.failures == 0


def main():
    parts = {name: part.shape() for name, part in PARTS.items()}
    with tempfile.TemporaryDirectory() as folder:
        for name, part in PRINTED.items():
            write_stl(Path(folder), name, part.flat())
        return 0 if run(parts, Path(folder)) else 1


if __name__ == "__main__":
    sys.exit(main())
