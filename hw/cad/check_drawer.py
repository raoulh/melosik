"""Checks of the drawer: its supports, the ribbon, its way out, and the manufacturer models."""

import math
from itertools import pairwise

import numpy as np

from envelopes import VENDOR, luckfox_under, ribbon_path, screen_ribbon, ups_under, vendor_models
from measure import HW, OVERLAP, overlap, spread
from rear import REAR, lf_standoffs, ups_tray
from shapes import *  # noqa: F403

# What slides out with the drawer.
LOAD = ("drawer", "bridge-support", "ups", "amp", "bridge", "rp2040", "usb-plug", "luckfox")
SWEEP_STEP = 2.0  # below the depth of any wall or block standing in the way


def ups_rails():
    return ups_tray() & box(-FAR, FAR, -FAR, REAR, UPS_TRAY["z0"] + d.E, FAR)


def check_drawer(report, parts, bought):
    """The contacts of the drawer must not hide the rest of it: its body is checked alone."""
    body = parts["drawer"] - in_block(ups_rails()) - in_block(lf_standoffs())
    for name in ("ups", "luckfox"):
        report.gap(f"drawer without its supports / {name}", body, bought[name])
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


def check_sweep(report, parts, bought):
    """Rear cap off, pulls the loaded drawer out of the back, step by step."""
    solids = {**parts, **bought}
    del solids["screen-ribbon"]  # it follows the drawer
    del solids["rear-cap"]
    moving = {name: solids.pop(name) for name in LOAD}
    travel = d.FORM["split"] - min(shape.bounding_box().min.Y for shape in moving.values())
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
    posts = in_block(lf_standoffs())
    for name, model in models.items():
        for other, part in parts.items():
            if (other, name) == ("drawer", "luckfox"):
                common = overlap(model, part)
                report.add(common <= OVERLAP, f"{name} model / drawer: overlap of {common:.1f} mm3")
                board = d.derived()["lf_pcb"] + d.BLOCK[1]
                under = [s for s in model.solids() if s.bounding_box().min.Z < board - 0.05]
                near = [s.distance_to(post) for post in posts.solids() for s in under
                        if spread(s, post) < 2 * GAP]
                gap = min(near, default=2 * GAP)
                # A model placed too high would have nothing under the board, and pass.
                report.add(bool(under) and gap >= GAP - 1e-6,
                           f"{len(under)} parts under the {name} model / standoffs: {gap:.2f} mm")
                part = part - posts
            if spread(model, part) < GAP:
                report.gap(f"{name} model / {other}", model, part)
        report.info(f"{name} model checked: {VENDOR[name][0]}")
    for path in missing:
        report.info(f"hw/vendor/{path} not downloaded: only its envelope is checked")
