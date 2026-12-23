"""Checks of the drawer, the snooze bar and the parts they carry.

check.py does not run them: they are written for the flat box, and neither the drawer nor the snooze
bar of parts.py is in PARTS until it fits this body.
"""

import math
from itertools import pairwise

import numpy as np
from build123d import Pos, Rot

from check import HW, OVERLAP, overlap, spread
from envelopes import VENDOR, luckfox_under, ribbon_path, screen_ribbon, ups_under, vendor_models
from params import *
from parts import (CEIL, REAR, lf_standoffs, snooze_angle, snooze_beams, snooze_pins, snooze_stems,
                   snooze_turn, ups_rails)
from shapes import box, cyl_z

HINGE_PLAY = 0.5  # between the bar pressed on its stop and the top around it
# MPa, estimated for printed PETG: the test piece of the tab decides.
PETG_E = 2000
PETG_BEND = 30
LOAD = ("drawer", "ups", "amp", "luckfox")  # what slides out with the drawer
SWEEP_STEP = 2.0  # below the depth of any wall or block standing in the way

CONTACTS = {
    ("top", "encoder"): "body in its pocket, bushing in its hole",
    ("top", "snooze-circuit"): "circuit on its posts",
    ("top", "snooze-switches"): "plungers in their openings",
    ("screen-adapter", "screen-ribbon"): "ribbon in its connector",
    ("screen-ribbon", "luckfox"): "ribbon in its connector",
    ("snooze-circuit", "snooze-switches"): "switches soldered on the circuit",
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
