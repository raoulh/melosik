"""Checks of the drawer: its supports, the ribbon, and the manufacturer models."""

import math
from itertools import pairwise

from envelopes import VENDOR, luckfox_under, ribbon_path, screen_ribbon, ups_under, vendor_models
from measure import HW, OVERLAP, overlap, spread
from rear import REAR, lf_standoffs, ups_tray
from shapes import *  # noqa: F403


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
