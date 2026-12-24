"""Checks of the drawer: its supports, the ribbon, and the manufacturer models."""

import math
from itertools import pairwise

from check_assembly import DRAWER
from envelopes import VENDOR, luckfox_under, ribbon_path, screen_ribbon, ups_under, vendor_models
from measure import HW, OVERLAP, overlap, spread
from rear import REAR, lf_standoffs, ups_tray, vent_slots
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
    # A slot that faces the closed part of the cap lets no air out.
    closed = overlap(in_block(vent_slots(REAR, FAR)), parts["rear-cap"])
    report.add(closed <= OVERLAP, f"slots of the plate, behind them: {closed:.1f} mm3 of the rear cap")


def ribbon_used(out):
    """Square corners: the bends are shorter."""
    legs = sum(math.dist(a, b) for leg in ribbon_path(out) for a, b in pairwise(map(tuple, leg)))
    return legs + 2 * RIBBON["plug"]


def ribbon_loop():
    """Room of the length left with the drawer home, below the first leg of the ribbon."""
    x, _, z = ribbon_path()[1][0]
    half, deep = RIBBON["w"] / 2, (RIBBON["length"] - ribbon_used(0)) / 2
    return box(x - half, x + half, RIBBON_LOOP["y0"], RIBBON_LOOP["y1"], z - deep, z)


def check_ribbon(report, parts, bought):
    """Away from its two connectors, the ribbon keeps its distance from the parts they are on."""
    between = screen_ribbon(RIBBON_END)
    for name in ("screen-adapter", "luckfox"):
        report.gap(f"ribbon between its connectors / {name}", between, bought[name])
    used, centre = ribbon_used(RIBBON_OUT), ribbon_path(RIBBON_OUT)[1][-1][1]
    report.add(used <= RIBBON["length"],
               f"ribbon, drawer pulled by {RIBBON_OUT:g} mm: path of {used:.0f} mm for {RIBBON['length']:g} mm")
    past = centre - d.FORM["split"]
    report.add(past >= GAP, f"ribbon, drawer pulled: middle of its connector {past:.1f} mm behind the body")
    pulled, loop = screen_ribbon(RIBBON_END, RIBBON_OUT), ribbon_loop()
    # The rear cap is off, and the ribbon rests on the drawer as it does once home.
    skipped = (*DRAWER, "screen-ribbon", "rear-cap")
    for name, shape in {**parts, **bought}.items():
        if name not in skipped and spread(pulled, shape) < GAP:
            report.gap(f"ribbon, drawer pulled / {name}", pulled, shape)
    for name, shape in {**parts, **bought}.items():
        if name != "screen-ribbon" and spread(loop, shape) < GAP:
            report.gap(f"loop of the ribbon / {name}", loop, shape)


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
