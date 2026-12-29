"""Checks of the drawer: its supports, the ribbon, and the manufacturer models."""

import math
from itertools import pairwise, product

from build123d import FilletPolyline, GeomType

from check_assembly import DRAWER, way_out
from envelopes import (VENDOR, amp_under, amp_wire_paths, fuse_front, light_wires, luckfox_under,
                       ribbon_path, screen_ribbon, ups_under, usb_joints, usb_tie, vendor_models)
from measure import HW, OVERLAP, overlap, spread
from rear import REAR, amp_seats, lf_standoffs, ups_tray, vent_slots
from shapes import *  # noqa: F403


# Board and holes of the AMP Pro as measured on the part, 2026-12-27. Written a second time on purpose:
# the supports, the envelope and their screws all follow AMP_PRO_HOLES, and would hide its error.
AMP_MEASURED = dict(w=55.0, length=65.0, hole=3.4)


def check_amp_holes(report, parts):
    """The holes and the seat as built, against the measured board laid at its place."""
    m, r = AMP_MEASURED, hole(M25) / 2
    left, right = d.AMP["x0"] + m["hole"], d.AMP["x0"] + m["w"] - m["hole"]
    rear, front = (d.AMP["y1"] + d.BLOCK[0] + y for y in (-m["hole"], m["hole"] - m["length"]))
    for name, part, at in (("rear support", "drawer", (left, rear)), ("slot of the tray", "drawer", (left, front)),
                           ("loose spacer", "amp-spacer", (left, front))):
        axes = [face.axis_of_rotation for face in parts[part].faces()
                if face.geom_type == GeomType.CYLINDER and abs(face.radius - r) < 1e-3]
        off = min((math.dist(at, (axis.position.X, axis.position.Y)) for axis in axes
                   if abs(axis.direction.Z) > 0.999), default=math.inf)
        report.add(off <= 0.05, f"{name} of the amp: {off:.2f} mm off the measured hole")
    z, half = d.derived()["amp_pcb"] + d.BLOCK[1], AMP_REST["free"] / 2
    seat = (parts["drawer"] & box(right - half, right + half, rear, rear + m["hole"], z - 1, z)).bounding_box()
    off = abs(seat.center().X - right)
    report.add(off <= 0.05, f"rear seat of the amp: {off:.2f} mm off the measured hole")


def check_luckfox_nuts(report):
    corner = LF_SCREW["nut"] / math.sqrt(3)
    for name, room in LF_NUT_ROOM.items():
        text = f"nut of the Luckfox, {name}: {corner:.2f} mm to turn, {room:.2f} mm to the nearest part"
        if name == LF_NUT_TIGHT:
            report.info(f"{text}: to be tried on the board, a head of {LF_SCREW['head_d'] / 2:.2f} mm passes")
            report.add(LF_SCREW["head_d"] / 2 < room, f"head of a screw from above, {name}: passes")
        else:
            report.add(corner <= room, text)


def ups_rails(drawer):
    """Rails and seats, and what they become in the plate, round the slits."""
    u, floor = d.UPS, UPS_TRAY["z0"] + d.E
    slit = box(u["x0"] - GAP, u["x1"] + GAP, REAR, d.D, floor, CELL_SLOT[1] + d.E)
    return in_block(ups_tray() & box(-FAR, FAR, -FAR, REAR, floor, FAR)) + (drawer & in_block(slit))


def check_drawer(report, parts, bought):
    """The contacts of the drawer must not hide the rest of it: its body is checked alone."""
    rails = ups_rails(parts["drawer"])
    body = parts["drawer"] - rails - in_block(lf_standoffs()) - in_block(amp_seats())
    for name in ("ups", "luckfox", "amp"):
        report.gap(f"drawer without its supports / {name}", body, bought[name])
    # The boards rest on their supports: only what is under them can show a support too wide.
    report.gap("drawer rails / parts under the UPS module", rails, in_block(ups_under()))
    middle = (d.UPS["z0"] + d.UPS["pcb"] + CELL_SLOT[0]) / 2
    lip = rails & in_block(box(-FAR, FAR, -FAR, FAR, d.UPS["z0"] + 1, middle))
    report.gap("slit of the UPS module / its board", lip, bought["ups"], UPS_SLOT["play"])
    slit = parts["drawer"] & in_block(box(d.UPS["x0"] - d.E, d.UPS["x1"] + GAP, REAR, d.D, middle, d.SHELF1["z0"]))
    for name, z in (("low", CELL_PLATE["low"]), ("high", CELL_PLATE["high"])):
        plate = Pos(0, 0, z - d.derived()["cell_plate"]) * bought["cell-plate"]
        report.gap(f"slit of the plate of the cells / the plate, {name}", slit, plate, CELL_PLATE["play"])
    report.gap("standoffs / parts under the Luckfox", lf_standoffs(), luckfox_under())
    for name, support in (("rear seats", in_block(amp_seats())), ("loose spacer", parts["amp-spacer"])):
        report.gap(f"{name} of the amp / parts under its board", support, amp_under())
    lip = in_block(amp_seats() & box(-FAR, FAR, -FAR, REAR, d.derived()["amp_pcb"] + 1, FAR))
    report.gap("lip of the amp / its board", lip, bought["amp"], AMP_LIP["play"])
    # A slot that faces the closed part of the cap lets no air out.
    closed = overlap(in_block(vent_slots(REAR, FAR)), parts["rear-cap"])
    report.add(closed <= OVERLAP, f"slots of the plate, behind them: {closed:.1f} mm3 of the rear cap")


def connector(port):
    """What faces a connector of the Luckfox, through the drawer plate."""
    x, face = d.LF["x0"], d.derived()["lf_face"]
    return in_block(box(x + port["x0"], x + port["x1"], REAR, d.D, face, face + port["z1"]))


def check_usb_link(report, parts, bought):
    drawer = parts["drawer"]
    ahead = connector(d.LF_USB_A)
    left = drawer & ahead
    # The opening of the RJ45 bites 0.12 mm into the width of the USB-A.
    size, thick = ahead.bounding_box().size, d.E - USB_A_POCKET["depth"]
    open_part = 1 - left.volume / (size.X * size.Z * thick)
    report.add(open_part <= 0.02, f"plate behind the USB-A: {thick:.1f} mm thick, {100 * open_part:.1f} % open")
    report.add(overlap(connector(d.LF_RJ45), drawer) <= OVERLAP, "plate open behind the RJ45")
    tails, v = LF_USB_TAILS, d.derived()
    x, y = d.LF["x0"] + tails["x"], d.LF["y0"]
    under = in_block(box(x - 0.5, x + 0.5, y + tails["y0"], y + tails["y1"], v["lf_bottom"] - 1, v["lf_bottom"]))
    report.add(overlap(under, usb_joints()) >= under.volume - OVERLAP, "joints under all the tails of the USB-A")
    tie = usb_tie()
    # The hole and the slot leave only the strip in the loop.
    x0, x1, y0, y1 = USB_TIE["hole"]
    tray = d.SHELF2
    strip = in_block(box(x1, USB_SLOT["x0"], y0, y1, tray["z0"], tray["z1"]))
    report.add(overlap(strip, drawer) >= strip.volume - OVERLAP and overlap(tie, drawer) <= strip.volume,
               f"strip of the cable tie: {USB_SLOT['x0'] - x1:g} mm wide")
    for name in ("amp", "bridge", "rp2040", "luckfox"):
        report.gap(f"cable tie / {name}", tie, bought[name])
    report.gap("cable tie / loop of the ribbon", tie, ribbon_loop())


def check_button_wires(report, bought):
    """Plugged with the drawer out, they still reach each part, and the housing is then behind the body."""
    w, plug = BUTTON_WIRES, bought["button-plug"].bounding_box()
    past = plug.min.Y + w["out"] - d.FORM["split"]
    report.add(past >= GAP, f"plug of the buttons, drawer pulled by {w['out']:g} mm: {past:.1f} mm behind the body")
    start = plug.center().X, plug.center().Y + w["out"], plug.max.Z
    for name in ("encoder", "snooze-circuit", "standby-circuit"):
        b = bought[name].bounding_box()
        far = max(math.dist(start, at) for at in product((b.min.X, b.max.X), (b.min.Y, b.max.Y), (b.min.Z, b.max.Z)))
        report.add(far <= w["length"], f"wires of the {name}, drawer pulled: {far:.0f} mm at most, straight, for "
                                       f"{w['length']:g} mm")


def check_light_wires(report, parts, bought):
    """The plug on the line stays in the room of its wires, and comes out with the drawer. The parts
    of the drawer are not compared with the pulled lead, which lies on them."""
    w, p, housing = LIGHT_WIRES, LIGHT_PLUG, d.BUTTON_PLUG["h"]
    x, y, z, half = p["x"], p["y"], p["z"], p["w"] / 2
    plug = box(x - housing, x + housing, y - half, y + half, z - p["t"] / 2, z + p["t"] / 2)
    room = box(*(w[k] for k in ("x0", "x1", "y0", "y1", "z0", "z1")))
    report.add(overlap(plug, room) >= plug.volume - OVERLAP,
               "plug of the light sensor in the room of its wires")
    past = y - half + w["out"] - d.FORM["split"]
    report.add(past >= GAP,
               f"plug of the light sensor, drawer pulled by {w['out']:g} mm: "
               f"{past:.1f} mm behind the body")
    start = bought["light-board"].bounding_box()
    for what, out, spare in (("home", 0, w["free"]), ("pulled", w["out"], 0)):
        # Square corners, from the hole of the board that is farthest from the plug.
        legs = start.max.Z - z, x - housing - start.min.X, abs(y + out - start.min.Y)
        report.add(sum(legs) + spare <= w["length"],
                   f"lead of the light sensor, drawer {what}: {sum(legs):.0f} mm"
                   + (f" and {spare:g} mm free" if spare else "") + f", for {w['length']:g} mm")
    pulled = light_wires(w["out"])
    skipped = (*DRAWER, "screen-ribbon", "button-wires", "light-wires", "light-board", "rear-cap")
    for name, shape in {**parts, **bought}.items():
        if name not in skipped and spread(pulled, shape) < GAP:
            report.gap(f"lead of the light sensor, drawer pulled / {name}", pulled, shape)


def check_amp_supply(report, parts, bought):
    fuse, drawer = bought["amp-fuse"], parts["drawer"]
    for name in ("amp", "ups", "jack"):
        report.gap(f"fuse holder of the amp / {name}", fuse, bought[name])
    floor, half, b = UPS_TRAY["z0"] + d.E, d.TIE_BASE["side"] / 2, AMP_FUSE
    # It touches the floor by design: the rest of the drawer is checked without the slab under it.
    slab = in_block(box(b["x"] - 15, b["x"] + 15, -FAR, FAR, -FAR, floor))
    report.gap("fuse holder of the amp / drawer, its floor apart", fuse, drawer - slab)
    under = in_block(box(b["x"] - half, b["x"] + half, b["tie_y"] - half, b["tie_y"] + half, floor - 1, floor))
    report.add(overlap(under, drawer) >= under.volume - OVERLAP, "plain floor under the whole base of the holder")
    # The rear half stays tied: the front one needs room for the fuse to leave it.
    way_out(report, "bench, fuse of the amp", {"front half of its holder": fuse_front()},
            {"drawer": drawer, "ups": bought["ups"], "amp": bought["amp"]}, ((0, -60, 0),))
    for name, points in amp_wire_paths().items():
        used = FilletPolyline(*points, radius=AMP_WIRES["bend"]).length + 2 * AMP_WIRES["strip"]
        report.add(used <= d.AMP_WIRE["length"],
                   f"wire {name}: {used:.0f} mm with its ends, in a lead of {d.AMP_WIRE['length']:g} mm")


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


def near_pieces(model, part):
    """Solids of the model, each with what the part has within GAP of its box.

    One call on the whole model, with its tens of thousands of faces, takes more than 20 minutes.
    """
    for solid in model.solids():
        b = solid.bounding_box()
        around = box(b.min.X - GAP, b.max.X + GAP, b.min.Y - GAP, b.max.Y + GAP, b.min.Z - GAP, b.max.Z + GAP)
        if spread(around, part) == 0:
            piece = around & part
            if piece is not None and piece.solids():
                yield solid, piece


def check_vendor(report, parts, bought):
    """The boxes of envelopes.py against the manufacturer models, when they are downloaded."""
    models, missing = vendor_models(HW / "vendor")
    posts = in_block(lf_standoffs())
    screws = {name: shape for name, shape in bought.items() if name.startswith("luckfox-screw-")}
    for name, model in models.items():
        for other, part in parts.items():
            if (other, name) == ("drawer", "luckfox"):
                common = sum(overlap(*pair) for pair in near_pieces(model, part))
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
                gaps = [a.distance_to(b) for a, b in near_pieces(model, part)]
                found = f"{min(gaps):.2f} mm" if gaps else "nothing near"
                report.add(not gaps or min(gaps) >= GAP - 1e-6, f"{name} model / {other}: {found} (minimum {GAP:g})")
        for screw, shape in screws.items():
            common = overlap(shape, model)
            report.add(common <= OVERLAP, f"{name} model / {screw}: overlap of {common:.1f} mm3")
        report.info(f"{name} model checked: {VENDOR[name][0]}")
    for path in missing:
        report.info(f"hw/vendor/{path} not downloaded: only its envelope is checked")
