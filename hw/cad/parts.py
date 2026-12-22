"""Printed parts of enclosure A, in the coordinate system of hw/README.md."""

import math
from typing import Callable, NamedTuple

from build123d import Axis, Box, Cone, Cylinder, Part, Plane, Polygon, Pos, Rot, Solid, extrude

from params import *  # noqa: F403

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


def screen_ribs():
    """They center the glass, SCREEN_FIT away from it. The lower ones carry it, clear of its tail."""
    scr = d.SCREEN
    at, half = (scr["x"], scr["z"]), scr["glass"] / 2 + SCREEN_FIT + SCREEN_RIB / 2
    end = d.E + scr["thick"] - 2
    places = [(side * half, v, SCREEN_RIB, 14) for v in (-25, 25) for side in (-1, 1)]
    places += [(v, half, 14, SCREEN_RIB) for v in (-25, 25)]
    places += [((a + b) / 2, -half, b - a, SCREEN_RIB) for a, b in SCREEN_LOW_RIBS]
    return sum((panel_box(*at, *place, d.E - 1, end) for place in places), Part())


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
    pegs = grille_pegs()
    for dx, v in ring:
        s += panel_cyl(spk["x"], spk["z"], dx, v, BOSS, d.E - 1, SPK_BOSS_N)
    for dx, v in pegs:
        s += panel_cyl(spk["x"], spk["z"], dx, v, GRILLE["peg"] + 4, d.E - 1, GRILLE["peg_len"] + 2)
    at = (scr["x"], scr["z"])
    s += screen_ribs()
    frame_at = frame_screws()
    for dx, v in frame_at:
        s += panel_cyl(*at, dx, v, BOSS, d.E - 1, FRAME["boss_n"])

    s -= panel_cyl(spk["x"], spk["z"], 0, 0, hole(spk["cut"]), -1, SPK_BOSS_N + 1)
    s -= panel_box(*at, 0, 0, scr["window"], scr["window"], -1, d.E + 1)
    for dx, v in ring:
        s -= panel_cyl(spk["x"], spk["z"], dx, v, INSERT["d"], -1, INSERT["depth"])
    for dx, v in pegs:
        s -= panel_cyl(spk["x"], spk["z"], dx, v, GRILLE["peg"] + GRILLE["peg_fit"], -1, GRILLE["peg_len"] + 0.5)
    for dx, v in frame_at:
        s -= panel_cyl(*at, dx, v, INSERT["d"], FRAME["boss_n"] - INSERT["depth"], FRAME["boss_n"] + 1)
    for x, z in rear_holes:
        s -= cyl_y(x, z, INSERT["d"], REAR - INSERT["depth"], REAR + 1)
    for x, y in TOP_SCREWS:
        s -= cyl_z(x, y, INSERT["d"], CEIL - INSERT["depth"], CEIL + 1)
    s -= cyl_x(WIRE_HOLE["y"], WIRE_HOLE["z"], hole(WIRE_HOLE["d"]), d.DIV_X[0] - 1, d.DIV_X[1] + 1)
    ups = d.UPS
    s -= box(ups["x0"] - 1, ups["x1"] + 1, ups["y0"] - 1, REAR + 1, d.E - UPS_POCKET, d.E + 1)
    return single(s, "front-shell")


# --- speaker grille -------------------------------------------------------------------------------------
def speaker_grille():
    g, at = GRILLE, (d.SPK["x"], d.SPK["z"])
    back = -d.SPK["flange_t"] - g["gap"]
    front = back - g["face"]
    s = panel_cyl(*at, 0, 0, g["ring_out"], front, 0) - panel_cyl(*at, 0, 0, g["ring_in"], back, 1)
    pitch = g["slot"] + g["bar"]
    rows = int(g["ring_in"] / 2 // pitch) + 1
    slots = Part()
    for i in range(-rows, rows):
        slots += panel_box(*at, 0, (i + 0.5) * pitch, g["ring_in"], g["slot"], front - 1, back + 1)
    slots -= panel_box(*at, 0, 0, g["spine"], g["ring_in"], front - 2, back + 2)
    s -= slots & panel_cyl(*at, 0, 0, g["ring_in"], front - 1, back + 1)
    for dx, v in grille_pegs():
        s += panel_cyl(*at, dx, v, g["peg"], -1, g["peg_len"])
    return single(s, "speaker-grille")


# --- screen frame ----------------------------------------------------------------------------------------
def screen_frame():
    """Open at the bottom, where the tail of the screen folds back to its adapter."""
    f, scr = FRAME, d.SCREEN
    at = scr["x"], scr["z"]
    seat, back = f["boss_n"], f["boss_n"] + f["t"]
    lip, room = scr["glass"] - 2 * f["overlap"], scr["glass"] + 2 * GAP
    side = room + 2 * f["rim"]
    s = panel_box(*at, 0, 0, side, side, seat, back)
    for dx, v in frame_screws():
        tab = side / 2 - 1
        s += panel_cyl(*at, dx, v, BOSS, seat, back)
        s += panel_box(*at, dx, math.copysign((tab + abs(v)) / 2, v), BOSS, abs(v) - tab, seat, back)
    s -= panel_box(*at, 0, 0, room, room, seat - 1, seat + f["foam"])
    s -= panel_box(*at, 0, 0, lip, lip, seat - 1, back + 1)
    tail = d.TAIL
    s -= panel_box(*at, (tail["x0"] + tail["x1"]) / 2, -side / 2, tail["x1"] - tail["x0"] + 2 * GAP,
                   side / 2, seat - 1, back + 1)
    for dx, v in frame_screws():
        s -= panel(*at) * Pos(dx, -v, back) * countersink(hole(M3), M3_HEAD)
    return single(s, "screen-frame")


# --- chamber back --------------------------------------------------------------------------------------
def chamber_back():
    pr, half = d.PR, d.PR["bolt"] / math.sqrt(8)
    s = box(0, d.DIV_X[1] - BACK_GAP, REAR, d.D, 0, CEIL)
    s -= cyl_y(pr["x"], pr["z"], hole(pr["cut"]), REAR - 1, d.D + 1)
    for dx in (-half, half):
        for dz in (-half, half):
            s -= cyl_y(pr["x"] + dx, pr["z"] + dz, hole(M3), REAR - 1, d.D + 1)
    return single(s, "chamber-back")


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
    s -= box(enc["x"] - w / 2 - ENC_FIT, enc["x"] + w / 2 + ENC_FIT,
             enc["y"] - dep / 2 - ENC_FIT, enc["y"] + dep / 2 + ENC_FIT, CEIL - 1, z - enc["panel_local"])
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


def grille_pegs():
    """(dx, s) of the pegs of the grille, from the axis of the speaker."""
    r = (GRILLE["ring_in"] + GRILLE["ring_out"]) / 4
    return [(r * math.cos(math.radians(a)), r * math.sin(math.radians(a))) for a in GRILLE["peg_angles"]]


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
    "speaker-grille": Printed(speaker_grille, (90 + math.degrees(d.TILT), 0, 0)),
    "screen-frame": Printed(screen_frame, (math.degrees(d.TILT) - 90, 0, 0)),
    "chamber-back": Printed(chamber_back, (-90, 0, 0)),
    "top": Printed(top, (180, 0, 0)),
    "drawer": Printed(drawer, (-90, 0, 0)),
    "snooze-bar": Printed(snooze_bar, (180, 0, 0)),
    "snooze-bracket": Printed(snooze_bracket, (0, 0, 0)),
}
