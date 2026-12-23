"""Printed parts of enclosure A. PARTS lists them; the coordinate system is in hw/README.md."""

import math
from typing import Callable, NamedTuple

from build123d import Axis, Part, Pos, Rot

from front import body, face, screen_clamp, speaker_ring
from shapes import *  # noqa: F403

REAR = d.D - d.E  # plane of the rear plate of the drawer
CEIL = d.H - d.E


# --- drawer ------------------------------------------------------------------------------------------
def drawer_plate():
    return box(d.DIV_X[1] + BACK_GAP, d.W, REAR, d.D, 0, CEIL - PLATE_TOP_GAP)


def ups_rails():
    """Rails under the UPS module, sliding in the pocket of the floor."""
    u, (dx, dy) = d.UPS, UPS_HOLES
    x, y = (u["x0"] + u["x1"]) / 2, (u["y0"] + u["y1"]) / 2
    z0 = d.E - UPS_POCKET + UPS_RAIL_LIFT
    rails = Part()
    for i in (-1, 1):
        at = x + i * dx / 2
        rails += box(at - UPS_RAIL_W / 2, at + UPS_RAIL_W / 2, u["y0"], REAR, z0, u["z0"])
        for j in (-1, 1):
            rails -= Pos(at, y + j * dy / 2, z0) * Rot(180, 0, 0) * countersink(hole(M3), M3_HEAD)
    return rails


def lf_standoffs():
    """The rear ones end in the plate, for the print. The front ones are cut back to clear the tails
    of the pin headers, which leaves a short overhang above their 45° ramp."""
    lf, half = d.LF, LF_STANDOFF / 2
    low, high = d.SHELF2["z1"], d.derived()["lf_pcb"]
    front, rear = lf["y0"] + LF_HOLE_INSET, lf["y1"] - LF_HOLE_INSET
    tails, diagonal = LF_TAILS, GAP * 2 ** 0.5
    back = lf["y0"] + tails["outer_y"] - GAP
    ramp = lf["y0"] + tails["outer_y"] + high - tails["down"] - diagonal  # y + z along it
    corner = sum(tails["inner"]) - 2 * LF_HOLE_INSET - diagonal  # |x| + y from the hole
    posts = Part()
    for x in (lf["x0"] + LF_HOLE_INSET, lf["x1"] - LF_HOLE_INSET):
        post = prism_x([(front - half, low), (front - half, high), (back, high),
                        (back, ramp - back), (ramp - low, low)], x - half, x + half)
        posts += post & prism_z([(x - corner - half, front - half), (x, front + corner),
                                 (x + corner + half, front - half)], low, high)
        posts += box(x - half, x + half, lf["y0"] + LF_REAR_PARTS + GAP, REAR, low, high)
        for y in (front, rear):
            posts -= cyl_z(x, y, hole(M25), low - 1, high + 1)
    return posts


def drawer():
    low, high, left, right = d.SHELF1, d.SHELF2, DRAWER_LEFT, DRAWER_RIGHT
    s = drawer_plate()
    s += box(left["x0"], right["x1"], low["y0"], REAR, low["z0"], low["z1"])
    s += box(high["x0"], right["x1"], high["y0"], REAR, high["z0"], high["z1"])
    s += box(high["x0"], high["x0"] + d.E, high["y0"], REAR, high["z1"], high["z1"] + TRAY_RIB)
    s += box(left["x0"], left["x1"], low["y0"], REAR, DRAWER_WALL_Z0, left["z1"])
    step = high["y0"] - low["y0"]
    s += prism_x([(low["y0"], DRAWER_WALL_Z0), (low["y0"], right["front_z"]),
                  (high["y0"], right["front_z"] + step), (high["y0"], right["z1"]),
                  (REAR, right["z1"]), (REAR, DRAWER_WALL_Z0)], right["x0"], right["x1"])
    s += ups_rails() + lf_standoffs()

    a = d.AMP
    x, y = (a["x0"] + a["x1"]) / 2, (a["y0"] + a["y1"]) / 2
    amp4 = [(x + i * AMP4_HOLES[0] / 2, y + j * AMP4_HOLES[1] / 2, M3)
            for i in (-1, 1) for j in (-1, 1)]
    for x, y, dia in amp4 + AMP_PRO_HOLES + BRIDGE_HOLES + WIRING_HOLES:
        s -= cyl_z(x, y, hole(dia), low["z0"] - 1, low["z1"] + 1)
    lf = d.LF
    for x in (lf["x0"] + LF_HOLE_INSET, lf["x1"] - LF_HOLE_INSET):
        for y in (lf["y0"] + LF_HOLE_INSET, lf["y1"] - LF_HOLE_INSET):
            s -= cyl_z(x, y, hole(M25), high["z0"] - 1, high["z1"] + 1)

    s -= box(lf["x0"] + PORTS["x0"], lf["x0"] + PORTS["x1"], REAR, d.D + 1, high["z1"],
             d.derived()["lf_face"] + PORTS["z1"])
    for part in (d.JACK, d.SWITCH):
        s -= cyl_y(part["x"], part["z"], hole(part["d"]), REAR - 1, d.D + 1)
    for i in range(d.VENTS["count"]):
        x = d.VENTS["x0"] + i * d.VENTS["pitch"]
        s -= box(x, x + d.VENTS["w"], REAR - 1, d.D + 1, d.VENTS["z0"], d.VENTS["z1"])
    for x, z in d.PLATE_SCREWS:
        s -= Pos(x, d.D, z) * Rot(-90, 0, 0) * countersink(hole(M3), M3_HEAD)
    return single(s, "drawer")


# --- snooze bar ---------------------------------------------------------------------------------------
def snooze_slots():
    """Openings of the top under the knuckles and the ears, as X ranges."""
    sn, mid = SNOOZE, (d.SNOOZE["x0"] + d.SNOOZE["x1"]) / 2
    left = (d.SNOOZE["x0"] - GAP, d.SNOOZE["x0"] + sn["pin_len"] + GAP + 1)
    return [left, (2 * mid - left[1], 2 * mid - left[0])]


def snooze_angle():
    """Rotation of the bar from rest to its stop, in degrees."""
    return math.degrees(math.asin(SNOOZE["stroke"] / (SNOOZE["pivot_y"] - d.SNOOZE["y0"])))


def snooze_turn(shape, angle):
    """The bar, or a part of it, pressed by this angle."""
    y, z = SNOOZE["pivot_y"], SNOOZE["pivot_z"]
    return Pos(0, y, z) * Rot(angle, 0, 0) * Pos(0, -y, -z) * shape


def snooze_pins(dia):
    sn, a, b = SNOOZE, d.SNOOZE["x0"], d.SNOOZE["x1"]
    return [cyl_x(sn["pivot_y"], sn["pivot_z"], dia, *x) for x in ((a, a + sn["pin_len"]), (b - sn["pin_len"], b))]


def snooze_beams():
    """X ranges of the two flexible tabs, between the inner faces of the walls and of the middle rib."""
    a, b, t = d.SNOOZE["x0"], d.SNOOZE["x1"], SNOOZE["skin"]
    mid = (a + b) / 2
    return [(a + t, mid - t / 2), (mid + t / 2, b - t)]


def snooze_stems():
    """Stems of the tabs. The round tip keeps the push on the axis of the plunger while the bar turns."""
    sn, stems = SNOOZE, []
    r, y = sn["tab_stem"] / 2, sn["plunger_y"]
    tip = d.SNOOZE["sw_top"] + sn["tab_gap"] + r
    for x in sn["switches_x"]:
        stems.append(box(x - r, x + r, y - r, y + r, tip, sn["tab_z"] + sn["tab_t"]) + cyl_x(y, tip, 2 * r, x - r, x + r))
    return stems


def snooze_bar():
    c, sn = d.SNOOZE, SNOOZE
    a, b, y0, y1, top_z = c["x0"], c["x1"], c["y0"], c["y1"], d.H + c["h"]
    mid, t, py, pz, k = (a + b) / 2, sn["skin"], sn["pivot_y"], sn["pivot_z"], sn["knuckle"]

    s = box(a, b, y0, y1, d.H, top_z)
    s = s.fillet(sn["corner"], s.edges().filter_by(Axis.Z))
    # A bevel and not a fillet: this face is on the bed, a fillet would start flat over it.
    s = s.chamfer(sn["bevel"], None, s.faces().sort_by(Axis.Z)[-1].edges())
    rear = y1 - k
    for x0, x1 in snooze_beams():
        s -= box(x0, x1, y0 + t, rear, d.H - 1, top_z - t)
    s -= box(a - 1, b + 1, rear, y1 + 1, d.H - 1, pz)
    # The front wall lands flat on the top, the rest of the edge stays above it.
    s -= snooze_turn(box(a - 9, b + 9, y0 - 9, y0 + t, d.H - 9, d.H), -snooze_angle())
    s -= snooze_turn(box(a - 9, b + 9, y0 + t, y1, d.H - 9, d.H + sn["relief"]), -snooze_angle())

    for x, (x0, x1) in zip(sn["ears_x"], ((a, a + sn["pin_len"] + 1), (b - sn["pin_len"] - 1, b)), strict=True):
        s += cyl_x(py, pz, 2 * k, x0, x1)
        out = k * math.sqrt(2)  # 45 degree flank tangent to the knuckle
        s += prism_x([(rear, pz), (py, pz), (py + out / 2, pz + out / 2), (py + pz + out - top_z, top_z), (rear, top_z)],
                     x0, x1)
        w = sn["ear_t"] / 2 + sn["ear_play"]
        s -= cyl_x(py, pz, 2 * k + 1.2, x - w, x + w)
    # Heel on the top behind the pivot: nothing else stops the bar when the leaf spring or a hand lifts it.
    z, flank = d.H + sn["heel_gap"], y1 - sn["bevel"] + top_z
    s += prism_x([(rear, top_z), (flank - top_z, top_z), (flank - z, z), (py + 2.5, z), (py + 1.1, pz), (rear, pz)],
                 *sn["heel_x"])

    for (x0, x1), stem in zip(snooze_beams(), snooze_stems(), strict=True):
        s += box(x0 - 0.5, x1 + 0.5, sn["plunger_y"] - sn["tab_w"] / 2, sn["plunger_y"] + sn["tab_w"] / 2,
                 sn["tab_z"], sn["tab_z"] + sn["tab_t"])
        s += stem
    x, y = sn["leaf_x"] - sn["leaf_len"] + 2, sn["leaf_y"]
    s += box(x - 1, x + 1, y - 1.5, y + 1.5, d.H, top_z - t)
    for pin in snooze_pins(sn["pin_tight"]):
        s -= pin
    return single(s, "snooze-bar")


def snooze_bracket():
    """Plate under the top, with the two ears that carry the pins of the bar."""
    sn = SNOOZE
    (y0, y1), py, pz, k = sn["bracket_y"], sn["pivot_y"], sn["pivot_z"], sn["knuckle"]
    z1 = CEIL - INSERT["depth"]
    z0 = z1 - sn["bracket_t"]
    w = sn["ear_t"] / 2
    s = box(sn["ears_x"][0] - w, sn["ears_x"][1] + w, y0, y1, z0, z1)
    front, rear = py - k, py + k
    for x in sn["ears_x"]:
        # The foot starts behind the snooze circuit, the ear leans forward above it.
        s += prism_x([(y0, z0), (rear, z0), (rear, pz), (front, pz), (front, z1 + y0 - front), (y0, z1)], x - w, x + w)
        s += prism_x([(rear - 1, z1 - 1), (rear + 6, z1 - 1), (rear + 6, z1), (rear, z1 + 6), (rear - 1, z1 + 6)],
                     x - w, x + w)
        s += cyl_x(py, pz, 2 * k, x - w, x + w)
        s -= cyl_x(py, pz, sn["pin_hole"], x - w - 1, x + w + 1)
    for x in sn["bracket_screws"]:
        s -= cyl_z(x, sn["bracket_screw_y"], hole(M3), z0 - 1, z1 + 1)
    return single(s, "snooze-bracket")


class Printed(NamedTuple):
    build: Callable
    turn: tuple  # rotation about X, Y, Z that puts the printed-down face on the bed


# One entry per printed part. The STL file is a-<name>.stl. The drawer and the snooze bar above still
# have the shape of a flat box: they are not in the list until they fit this body.
PARTS = {
    "body": Printed(body, (90 + math.degrees(d.TILT), 0, 0)),
    "face": Printed(face, (math.degrees(d.TILT) - 90, 0, 0)),
    "speaker-ring": Printed(speaker_ring, (math.degrees(d.TILT) - 90, 0, 0)),
    "screen-clamp": Printed(screen_clamp, (math.degrees(d.TILT) - 90, 0, 0)),
}
