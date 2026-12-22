"""Printed parts of enclosure A, in the coordinate system of hw/README.md."""

import math
from typing import Callable, NamedTuple

from build123d import Box, Cone, Cylinder, Plane, Polygon, Pos, Rot, Solid, extrude

from params import *  # noqa: F403
from params import d

REAR = d.D - d.E  # the two back plates close the shell here
CEIL = d.H - d.E


# --- shapes ---------------------------------------------------------------------------------------
def box(x0, x1, y0, y1, z0, z1):
    return Pos((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2) * Box(x1 - x0, y1 - y0, z1 - z0)


def prism_x(points, x0, x1):
    """Polygon given as (y, z), extruded along X. The normal of a face depends on the winding of
    its points, hence the explicit direction."""
    return extrude(Plane.YZ.offset(x0) * Polygon(*points, align=None), x1 - x0, dir=(1, 0, 0))


def prism_z(points, z0, z1):
    return extrude(Plane.XY.offset(z0) * Polygon(*points, align=None), z1 - z0, dir=(0, 0, 1))


def cyl_x(y, z, dia, x0, x1):
    return Pos((x0 + x1) / 2, y, z) * Rot(0, 90, 0) * Cylinder(dia / 2, x1 - x0)


def cyl_y(x, z, dia, y0, y1):
    return Pos(x, (y0 + y1) / 2, z) * Rot(90, 0, 0) * Cylinder(dia / 2, y1 - y0)


def cyl_z(x, y, dia, z0, z1):
    return Pos(x, y, (z0 + z1) / 2) * Cylinder(dia / 2, z1 - z0)


def panel(x, z):
    """Frame of the front panel: X, down the panel, then inward from the outside face."""
    return Plane(origin=(x, d.face_y(z), z), x_dir=(1, 0, 0), z_dir=(0, *d.INWARD)).location


def on_panel(x, z, dx, s, n0, n1, shape):
    """shape(length) placed at dx and s (upwards) from (x, z), between the depths n0 and n1."""
    return panel(x, z) * Pos(dx, -s, (n0 + n1) / 2) * shape(n1 - n0)


def panel_cyl(x, z, dx, s, dia, n0, n1):
    return on_panel(x, z, dx, s, n0, n1, lambda h: Cylinder(dia / 2, h))


def panel_box(x, z, dx, s, w, h, n0, n1):
    return on_panel(x, z, dx, s, n0, n1, lambda t: Box(w, h, t))


def countersink(dia, head):
    """Clearance hole with its countersink, head at Z 0, going down."""
    depth = (head - dia) / 2
    return (Pos(0, 0, -20) * Cylinder(dia / 2, 40)
            + Pos(0, 0, -depth / 2) * Cone(dia / 2, head / 2, depth)
            + Pos(0, 0, 0.5) * Cylinder(head / 2, 1))


def hole(dia):
    return dia + HOLE_ALLOWANCE


def single(shape, label):
    solids = shape.solids()
    if len(solids) != 1:
        raise ValueError(f"{label}: {len(solids)} separate solids")
    solid = Solid(solids[0].wrapped)
    solid.label = label
    return solid


# --- front shell ------------------------------------------------------------------------------------
def rear_block(x0, x1, z0, z1, wall, depth=9.0):
    """Block of a rear screw. Its front side is a 45° ramp: the shell prints front panel down."""
    run = x1 - x0
    near, far = (x0, x1) if wall == "left" else (x1, x0)
    return prism_z([(near, REAR), (far, REAR), (far, REAR - depth), (near, REAR - depth - run)], z0, z1)


def front_shell():
    s = prism_x([(0, 0), (REAR, 0), (REAR, CEIL), (d.face_y(CEIL), CEIL)], 0, d.W)
    inside = [(d.face_y(d.E, True), d.E), (REAR + 1, d.E), (REAR + 1, CEIL + 1), (d.face_y(CEIL + 1, True), CEIL + 1)]
    s -= prism_x(inside, d.E, d.DIV_X[0]) + prism_x(inside, d.DIV_X[1], d.W - d.E)

    pr, half = d.PR, d.PR["bolt"] / math.sqrt(8)
    room = prism_x(inside, 0, d.W)
    blocks, rear_holes = [], []
    for z, z0, z1 in ((pr["z"] - half, d.E - 1, 19.0), (pr["z"] + half, 101.0, CEIL)):
        blocks += [rear_block(d.E - 1, 15.0, z0, z1, "left"),
                   rear_block(97.0, d.DIV_X[0] + 1, z0, z1, "right")]
        rear_holes += [(pr["x"] - half, z), (pr["x"] + half, z)]
    for (x, z) in d.PLATE_SCREWS:
        z0, z1 = (d.E - 1, z + 4.5) if z < d.H / 2 else (z - 5.0, CEIL)
        blocks.append(rear_block(d.DIV_X[1] - 1, x + 5.0, z0, z1, "left") if x < d.W * 0.75
                      else rear_block(x - 5.0, d.W - d.E + 1, z0, z1, "right"))
        rear_holes.append((x, z))
    for (x, y) in TOP_SCREWS:
        left = x < 50 or d.DIV_X[1] < x < 160
        x0, x1 = (x - 6.0, x + 5.0) if left else (x - 5.0, x + 6.0)
        z0 = CEIL - TOP_BLOCK_H
        if y < 40:
            blocks.append(box(x0, x1, d.face_y(z0) + 1, y + 5.0, z0, CEIL) & room)
        else:
            near, far = (x0, x1) if left else (x1, x0)
            blocks.append(prism_z([(near, y + 5), (far, y + 5), (far, y - 5), (near, y - 5 - (x1 - x0))], z0, CEIL))
    for b in blocks:
        s += b

    spk, scr = d.SPK, d.SCREEN
    ring = [(SPK_BOLT / 2 * math.cos(a), SPK_BOLT / 2 * math.sin(a))
            for a in (2 * math.pi * k / SPK_SCREWS for k in range(SPK_SCREWS))]
    r_peg = (GRILLE["ring_in"] + GRILLE["ring_out"]) / 4
    pegs = [(r_peg * math.cos(math.radians(a)), r_peg * math.sin(math.radians(a))) for a in GRILLE["peg_angles"]]
    for dx, v in ring:
        s += panel_cyl(spk["x"], spk["z"], dx, v, BOSS, d.E - 1, SPK_BOSS_N)
    for dx, v in pegs:
        s += panel_cyl(spk["x"], spk["z"], dx, v, GRILLE["peg"] + 4, d.E - 1, GRILLE["peg_len"] + 2)
    at = (scr["x"], scr["z"])
    half_g = scr["glass"] / 2 + SCREEN_FIT + SCREEN_RIB / 2
    rib_n = d.E + scr["thick"] - 2
    for v in (-25, 25):
        for side in (-1, 1):
            s += panel_box(*at, side * half_g, v, SCREEN_RIB, 14, d.E - 1, rib_n)
            s += panel_box(*at, v, side * half_g, 14, SCREEN_RIB, d.E - 1, rib_n)
    frame_at = frame_screws()
    for dx, v in frame_at:
        s += panel_cyl(*at, dx, v, BOSS, d.E - 1, FRAME["boss_n"])

    s -= panel_cyl(spk["x"], spk["z"], 0, 0, spk["cut"], -1, SPK_BOSS_N + 1)
    s -= panel_box(*at, 0, 0, scr["window"], scr["window"], -1, d.E + 1)
    for dx, v in ring:
        s -= panel_cyl(spk["x"], spk["z"], dx, v, INSERT["d"], -1, INSERT["depth"])
    for dx, v in pegs:
        s -= panel_cyl(spk["x"], spk["z"], dx, v, GRILLE["peg"] + GRILLE["peg_fit"], -1, GRILLE["peg_len"] + 0.5)
    for dx, v in frame_at:
        s -= panel_cyl(*at, dx, v, INSERT["d"], FRAME["boss_n"] - INSERT["depth"], FRAME["boss_n"] + 1)
    s -= panel_cyl(d.SENSOR["x"], d.SENSOR["z"], 0, 0, hole(LIGHT_WINDOW), -1, d.E + 1)
    for x, z in rear_holes:
        s -= cyl_y(x, z, INSERT["d"], REAR - INSERT["depth"], REAR + 1)
    for x, y in TOP_SCREWS:
        s -= cyl_z(x, y, INSERT["d"], CEIL - INSERT["depth"], CEIL + 1)
    s -= cyl_x(WIRE_HOLE["y"], WIRE_HOLE["z"], hole(WIRE_HOLE["d"]), d.DIV_X[0] - 1, d.DIV_X[1] + 1)
    ups = d.UPS
    s -= box(ups["x0"] - 1, ups["x1"] + 1, ups["y0"] - 1, REAR + 1, d.E - UPS_POCKET, d.E + 1)
    return single(s, "front-shell")


# --- chamber back --------------------------------------------------------------------------------------
def chamber_back():
    pr, half = d.PR, d.PR["bolt"] / math.sqrt(8)
    s = box(0, d.DIV_X[1] - BACK_GAP, REAR, d.D, 0, CEIL)
    s -= cyl_y(pr["x"], pr["z"], pr["cut"], REAR - 1, d.D + 1)
    for dx in (-half, half):
        for dz in (-half, half):
            s -= cyl_y(pr["x"] + dx, pr["z"] + dz, hole(M3), REAR - 1, d.D + 1)
    return single(s, "chamber-back")


# --- top ---------------------------------------------------------------------------------------------------
def top():
    s = prism_x([(d.face_y(CEIL), CEIL), (d.D, CEIL), (d.D, d.H), (d.face_y(d.H), d.H)], 0, d.W)
    enc, sn, z = d.ENC, SNOOZE, d.H
    posts = [(x, sn["post_y"], CEIL - d.SNOOZE["sw_pcb"] - sn["pcb_t"]) for x in sn["posts_x"]]
    posts += [(x, sn["bracket_screw_y"], INSERT["depth"]) for x in sn["bracket_screws"]]
    posts += [(x, y, STANDBY_POST_H) for x, y in STANDBY_POSTS]
    for x, y, h in posts:
        s += cyl_z(x, y, BOSS, CEIL - h, CEIL + 1)
        s -= cyl_z(x, y, INSERT["d"], CEIL - h - 1, CEIL - h + INSERT["depth"])

    w, dep = ENC_BODY
    s -= box(enc["x"] - w / 2 - 0.5, enc["x"] + w / 2 + 0.5, enc["y"] - dep / 2 - 0.5, enc["y"] + dep / 2 + 0.5,
             CEIL - 1, z - enc["panel_local"])
    s -= cyl_z(enc["x"], enc["y"], hole(ENC_HOLE), CEIL - 1, z + 1)
    s -= cyl_z(d.STANDBY["x"], d.STANDBY["y"], hole(STANDBY_HOLE), CEIL - 1, z + 1)
    for x, y in TOP_SCREWS:
        s -= Pos(x, y, z) * countersink(hole(M3), M3_HEAD)

    for a, b in snooze_slots():
        s -= box(a, b, sn["pivot_y"] - sn["knuckle"] - GAP, sn["pivot_y"] + sn["knuckle"] + GAP, CEIL - 1, z + 1)
    for x in sn["switches_x"]:
        g = sn["tab_stem"] / 2 + GAP
        s -= box(x - g, x + g, sn["plunger_y"] - g - 0.8, sn["plunger_y"] + g + 0.8, CEIL - 1, z + 1)
    x1, y0, y1 = sn["leaf_x"], sn["leaf_y"] - sn["leaf_w"] / 2, sn["leaf_y"] + sn["leaf_w"] / 2
    x0 = x1 - sn["leaf_len"]
    s -= box(x0 - GAP, x1, y0 - GAP, y1 + GAP, CEIL - 1, z + 1)
    s += box(x0, x1 + 0.5, y0, y1, z - sn["leaf_t"], z)
    return single(s, "top")


def snooze_slots():
    """Openings of the top under the knuckles and the ears, as X ranges."""
    sn, mid = SNOOZE, (d.SNOOZE["x0"] + d.SNOOZE["x1"]) / 2
    left = (d.SNOOZE["x0"] - GAP, d.SNOOZE["x0"] + sn["pin_len"] + GAP + 1)
    return [left, (2 * mid - left[1], 2 * mid - left[0])]


def frame_screws():
    """(dx, s) of the screws of the screen frame, from the centre of the screen."""
    x = d.SCREEN["x"]
    return ([(v - x, FRAME["boss_s"]) for v in FRAME["top_x"]] + [(v - x, -FRAME["boss_s"]) for v in FRAME["low_x"]])


class Printed(NamedTuple):
    build: Callable
    turn: tuple  # rotation about X, Y, Z that puts the printed-down face on the bed


# One entry per printed part. The STL file is a-<name>.stl.
PARTS = {
    "front-shell": Printed(front_shell, (90 + math.degrees(d.TILT), 0, 0)),
    "chamber-back": Printed(chamber_back, (-90, 0, 0)),
    "top": Printed(top, (180, 0, 0)),
}
