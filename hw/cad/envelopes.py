"""Space taken by the bought parts, at full travel, from the dimensions of dims.py.

The panel switch has no published size: its own is assumed. The places of the parts on the light
sensor board come from photos.
"""

import math
from functools import partial

from build123d import Axis, Circle, FilletPolyline, Part, Plane, Pos, Rectangle, Rot, fillet, import_step, sweep

import controls
import front
import snooze
from fixings import FLOOR, light_seat
from params import *
from rear import jack_flange, ups_front_holes
from shapes import (FAR, around_speaker, box, cyl_x, cyl_y, cyl_z, face_box, face_cyl, in_block, panel, panel_box,
                    panel_cyl, prism_z)

BEHIND = d.FRONT + d.SCREEN["thick"]  # back of the screen module
# Thickness reserved for the module before the part was measured. A flex that folds that far back
# takes a deeper loop below the glass: its fold is to be measured, so both paths have to fit.
DEEP_MODULE = 6.0


def speaker():
    s = d.SPK
    # The manufacturer contradicts itself: basket of 84 in the STEP file, cutout of 77.2 in the
    # datasheet. To be measured. The smaller is drawn, so no check can see a basket too wide.
    body = min(s["basket"], s["cut"])
    back = s["depth"] - d.GASKET
    at = s["x"], s["z"], 0, 0
    return (panel_cyl(*at, s["flange"], -s["flange_t"] - d.GASKET, -d.GASKET)
            + panel_cyl(*at, s["cut"], -s["flange_t"] - s["xmax"] - d.GASKET, -s["flange_t"] - d.GASKET)
            + panel_cyl(*at, body, -d.GASKET, back - s["magnet_l"])
            + panel_cyl(*at, s["magnet"], back - s["magnet_l"], back))


def radiator():
    """Swept volume of the passive radiator, cone and nut at full excursion."""
    p, x, z, half = d.PR, d.PR["x"], d.PR["z"], d.PR["flange"] / 2
    seat = d.D + d.GASKET
    inner = seat - p["frame"]
    face = seat + p["flange_t"]
    return (box(x - half, x + half, seat, seat + p["flange_t"], z - half, z + half)
            + cyl_y(x, z, p["cut"], face, face + p["xmax"] + 1)
            + cyl_y(x, z, p["cut"], inner, seat)
            + cyl_y(x, z, p["cone"], inner - p["cone_t"] - p["xmax"], inner)
            + cyl_y(x, z, p["nut"], d.derived()["pr_tip"] - p["xmax"], inner))


def screen():
    """The glass, larger than the display module behind it."""
    g, m, seat = front.GLASS, front.MODULE, d.FRONT + d.SCREEN["rim"]
    return (face_box(g["x0"], g["x1"], g["s0"], g["s1"], d.FRONT, seat)
            + face_box(m["x0"], m["x1"], m["s0"], m["s1"], seat - 0.01, BEHIND))


def adapter_top():
    return -d.SCREEN["glass"] / 2 + d.ADAPTER["low"] + d.ADAPTER["h"]


def screen_tail(thick=d.SCREEN["thick"]):
    """Folded below the glass, then flat behind it up to the adapter."""
    s, t, low = d.SCREEN, d.TAIL, -d.SCREEN["glass"] / 2
    behind, back = d.FRONT + thick, d.FRONT + thick + d.ADAPTER["t"]
    fold = (back - d.FRONT - t["n0"]) / 2
    dx, w = (t["x0"] + t["x1"]) / 2, t["x1"] - t["x0"]
    return (panel_box(s["x"], s["z"], dx, low - fold / 2, w, fold, d.FRONT + t["n0"], back)
            + panel_box(s["x"], s["z"], dx, low + d.ADAPTER["low"] / 2, w, d.ADAPTER["low"], behind, back))


def screen_tail_deep():
    return screen_tail(DEEP_MODULE)


def screen_adapter():
    s, a = d.SCREEN, d.ADAPTER
    return panel_box(s["x"], s["z"], 0, adapter_top() - a["h"] / 2, a["w"], a["h"], BEHIND, BEHIND + a["t"])


def speaker_heads():
    """The heads and all that is under them, on the flange of the speaker."""
    s, seat = Part(), -d.GASKET - d.SPK["flange_t"]
    for layer in (*UNDER_HEAD, dict(d=d.SPK_HEAD["d"], t=d.SPK_HEAD["k"])):
        s += [face_cyl(*at, layer["d"], seat - layer["t"], seat) for at in around_speaker(SPK_BOLT, SPK_SCREWS)]
        seat -= layer["t"]
    return s


def ring_magnets():
    """Against the floor of their pockets, over the screws of the speaker."""
    m, floor = d.MAGNET, RING_HEAD["n0"]
    return Part() + [face_cyl(*at, m["d"], floor - m["t"], floor) for at in around_speaker(MAGNET_BOLT, SPK_SCREWS)]


def clamp_heads():
    seat = d.FRONT_ROOM + CLAMP["t"]
    return Part() + [face_cyl(*at, CLAMP["head_d"], seat, seat + CLAMP["head_k"]) for at in front.clamp_screws()]


def clamp_foam():
    """Squeezed between the pads of the clamp and the back of the module."""
    return Part() + [face_box(a, b, *front.pad_span(), BEHIND, d.FRONT_ROOM - PAD_H) for a, b in front.clamp_pads()]


def ups_under():
    """Pins and parts under the UPS module."""
    u = d.UPS
    return Part() + [box(u["x0"] + x0, u["x0"] + x1, u["y0"] + y0, u["y0"] + y1, u["z0"] - u["under"], u["z0"])
                     for x0, x1, y0, y1 in UPS_UNDER]


def ups():
    """Board, cells and connectors. What holds the plate over its cells is apart."""
    u = d.UPS
    x0, x1, y0, face = u["x0"], u["x1"], u["y0"], u["z0"] + u["pcb"]
    s = box(x0, x1, y0, u["y1"], u["z0"], face) + ups_under()
    s += box(x0, x1, y0 + u["cells"][0], y0 + u["cells"][1], face, d.derived()["ups_top"])
    for left, right, front, back, high in UPS_ABOVE:
        s += box(x0 + left, x0 + right, y0 + front, y0 + back, face, face + high)
    return in_block(s)


def ups_posts():
    """The two front standoffs of the plate, on the board. Their screws from below go through the tray."""
    z, r = d.UPS["z0"] + d.UPS["pcb"], d.UPS_PLATE["across"] / math.sqrt(3)
    corners = [(r * math.sin(i * math.pi / 3), r * math.cos(i * math.pi / 3)) for i in range(6)]
    return in_block(Part() + [prism_z([(x + a, y + b) for a, b in corners], z, z + d.UPS_PLATE["post"])
                              for x, y in ups_front_holes()])


def cell_plate():
    """Acrylic plate, against the cells on its standoffs, its rear edge in the plate of the drawer."""
    u, z = d.UPS, d.derived()["cell_plate"]
    return in_block(box(u["x0"], u["x1"], u["y0"], u["y1"], z, z + d.UPS_PLATE["t"]))


def plate_screws():
    """Heads of the screws, wholly above the plate, whose holes are not countersunk. The supplied nylon
    ones are 5.4 mm wide; the wider head of a bought M3 is drawn."""
    z = d.derived()["cell_plate"] + d.UPS_PLATE["t"]
    return in_block(Part() + [cyl_z(x, y, M3_HEAD, z, z + d.UPS_PLATE["head_k"]) for x, y in ups_front_holes()])


def fuse_axis():
    """Height of the holder, laid on the base stuck on the floor of the drawer."""
    return UPS_TRAY["z0"] + d.E + d.TIE_BASE["h"] + d.FUSE_HOLDER["d"] / 2


def fuse_front():
    """Half of the holder that is pulled off to change the fuse, collar included: it may turn."""
    h, x, y, z = d.FUSE_HOLDER, AMP_FUSE["x"], AMP_FUSE["y0"], fuse_axis()
    return in_block(cyl_y(x, z, h["d"], y, y + h["collar"][0])
                    + cyl_y(x, z, h["collar_d"], y + h["collar"][0], y + h["collar"][1]))


def amp_fuse():
    """Holder, base and its two cable ties, without the heads of the ties: they go above."""
    h, b, x, y, z = d.FUSE_HOLDER, d.TIE_BASE, AMP_FUSE["x"], AMP_FUSE["tie_y"], fuse_axis()
    half, floor = b["side"] / 2, UPS_TRAY["z0"] + d.E
    low, r, t = UPS_TRAY["z0"] + FUSE_SLOTS["groove"], h["d"] / 2, b["tie_t"]
    y0, y1 = FUSE_SLOTS["y"] - b["tie_w"] / 2, FUSE_SLOTS["y"] + b["tie_w"] / 2
    # Pulled round the edge of the slots, the strap keeps a bend: square corners would touch the body.
    turn, outer = t + 0.5, box(x - r - t, x + r + t, y0, y1, low - t, z)
    outer = fillet(outer.edges().filter_by(Axis.Y).group_by(Axis.Z)[0], turn)
    loop = outer - box(x - r, x + r, y0, y1, low, z) + cyl_y(x, z, h["d"] + 2 * t, y0, y1)
    return fuse_front() + in_block(
        loop +
        cyl_y(x, z, h["d"], AMP_FUSE["y0"] + h["collar"][1], AMP_FUSE["y0"] + h["length"])
        + cyl_y(x, z, h["d"] + 2 * b["tie_t"], y - b["tie_w"] / 2, y + b["tie_w"] / 2)
        + box(x - half, x + half, y - half, y + half, floor, floor + b["h"]))


def amp_wire_paths():
    """BAT to the holder, holder to the terminal of the amp, terminal to BAT.

    All cross the UPS module behind the standoffs of its plate: two under this plate, the third over it,
    which leaves it free to slide out. They go up between the left wall and the amp, below its board, and
    stop beside the terminal: unscrewed, they stay there while the amp slides out.
    """
    w, u, f, z = AMP_WIRES, d.UPS, AMP_FUSE, fuse_axis()
    top, y, back = u["z0"] + u["pcb"] + u["plug"], u["y0"] + sum(UPS_ABOVE[0][2:4]) / 2, w["behind"]
    rear, turn, high = f["y0"] + d.FUSE_HOLDER["length"], 6.0, d.derived()["amp_pcb"] + 5
    plus, minus, aside, under, over = w["bat"] + 1.25, w["bat"] - 1.25, 6.0, w["under"], w["over"]
    return {
        "BAT to fuse": ((plus, y, top), (plus, y, under), (plus + aside, back, under), (f["x"], back, under),
                        (f["x"], f["y0"] - 7.2, under), (f["x"], f["y0"] - 7.2, z), (f["x"], f["y0"], z)),
        "fuse to amp": ((f["x"], rear, z), (f["x"], rear + turn, z), (f["x"], rear + turn, over),
                        (f["x"], back, over), (w["plus"], back, over),
                        (w["plus"], back, 46), (w["plus"], w["end"], 46), (w["plus"], w["end"], high)),
        "amp to BAT": ((minus, y, top), (minus, y, under), (minus - aside, back, under), (w["minus"], back, under),
                       (w["minus"], back, 42), (w["minus"], w["end"] - 5, 42), (w["minus"], w["end"] - 5, high)),
    }


def amp_wires():
    wires = Part()
    for name, points in amp_wire_paths().items():
        path = FilletPolyline(*points, radius=AMP_WIRES["bend"])
        radius = d.AMP_WIRE["d"] / 2 + (d.AMP_SLEEVE["wall"] if name == "BAT to fuse" else 0)
        wires += sweep(Plane(path @ 0, z_dir=path % 0) * Circle(radius), path)
    return in_block(wires)


def off_holes(shape):
    """Without the squares taken as free of parts, round the holes of the amp in use."""
    half = AMP_REST["free"] / 2
    for x, y in AMP_PRO_HOLES.values():
        shape -= box(x - half, x + half, y - half, y + half, 0, 100)
    return shape


def amp_under():
    """Parts and header under the amp."""
    a, h, z = d.AMP, d.AMP_HEADER, d.derived()["amp_pcb"]
    return in_block(off_holes(box(a["x0"], a["x1"], a["y0"], a["y1"], z - a["under"], z))
                    + box(h["x0"], h["x1"], h["y0"], h["y1"], z - h["down"], z))


def amp():
    a, v = d.AMP, d.derived()
    z = v["amp_pcb"]
    board = box(a["x0"], a["x1"], a["y0"], a["y1"], z, z + a["pcb"])
    for x, y in AMP_PRO_HOLES.values():
        board -= cyl_z(x, y, AMP_HOLE["d"], z - 1, z + a["pcb"] + 1)
    return amp_under() + in_block(
        board + off_holes(box(a["x0"], a["tall_x1"], a["y0"], a["y1"], z + a["pcb"], v["amp_top"])))


def square(x, y, side, z0, z1):
    half = side / 2
    return box(x - half, x + half, y - half, y + half, z0, z1)


def amp_screw(name):
    """One screw of the amp with its nut, tightened."""
    x, y = AMP_PRO_HOLES[name]
    m, top = AMP_SCREW, d.derived()["amp_pcb"] + d.AMP["pcb"]
    nut = {"rear": AMP_NUT["slot_z"] + AMP_NUT["slot_h"], "front": d.SHELF1["z0"] + AMP_NUT["groove"]}[name]
    return in_block(cyl_z(x, y, m["d"], top - m["length"], top) + cyl_z(x, y, m["head_d"], top, top + m["head_k"])
                    + square(x, y, m["nut"], nut - m["nut_h"], nut))


def luckfox_screw(at, nut=True):
    """One screw of the Luckfox, tightened. at: one of its holes."""
    m, low, face = LF_SCREW, d.SHELF2["z0"], d.derived()["lf_face"]
    screw = cyl_z(*at, m["head_d"], low - m["head_k"], low) + cyl_z(*at, m["d"], low, low + m["length"])
    return in_block(screw + square(*at, m["nut"], face, face + m["nut_h"]) if nut else screw)


def bridge():
    """Board with its parts, lower under the screws of the Luckfox, and its socket on the amp."""
    b, j, a = d.BRIDGE, d.BRIDGE_SOCKET, d.LF
    z = b["z0"] + b["pcb"]
    s = box(b["x0"], b["x1"], b["y0"], b["y1"], b["z0"], z + b["top"])
    for y in (a["y0"] + LF_HOLE_INSET, a["y1"] - LF_HOLE_INSET):
        s -= cyl_z(a["x1"] - LF_HOLE_INSET, y, 8, z + b["low_top"], z + b["top"] + 1)
    # The board leaves forward: all that is behind the rear screw passes under its head.
    x, y = LF_HOLES["rear-right"]
    s -= box(x - 4, x + 4, y, b["y1"] + 1, z + b["low_top"], z + b["top"] + 1)
    s -= box(b["x0"] - 1, b["x0"] + b["edge"], b["y0"] - 1, b["y1"] + 1, z + b["edge_top"], z + b["top"] + 1)
    s -= button_place(z, z + b["top"] + 1)
    amp_face = d.derived()["amp_pcb"] + d.AMP["pcb"]
    return in_block(s + box(j["x0"], j["x1"], j["y0"], j["y1"], amp_face, b["z0"]))


def button_place(z0, z1):
    """What the header of the buttons and the housing on it cover of the bridge board, seen from above."""
    h, p = d.BUTTON_HEADER, d.BUTTON_PLUG
    x = h["x"] + (h["pins"] - 1) * h["pitch"] / 2
    return box(x - p["w"] / 2, x + p["w"] / 2, h["y"] - p["t"] / 2, h["y"] + p["t"] / 2, z0, z1)


def button_plug():
    """Header of the buttons with its housing on it, and its joints under the board."""
    h, p, b = d.BUTTON_HEADER, d.BUTTON_PLUG, d.BRIDGE
    face, end, half = b["z0"] + b["pcb"], h["x"] + (h["pins"] - 1) * h["pitch"], h["pitch"] / 2
    return in_block(button_place(face, face + h["base"] + p["h"])
                    + box(h["x"] - half, end + half, h["y"] - half, h["y"] + half, b["z0"] - h["joint"], b["z0"]))


def button_wires():
    """Out of the housing, then in the room kept over the Luckfox, from where each one goes up to its part."""
    w, plug = BUTTON_WIRES, button_plug().bounding_box()
    x, y, z = plug.center().X, plug.center().Y, (w["z0"] + w["z1"]) / 2
    path = FilletPolyline((x, y, plug.max.Z), (x, y, z), (x, w["y0"], z), radius=w["bend"])
    # Six wires fit in a circle three wires across, as seven would.
    bundle = sweep(Plane(path @ 0, z_dir=path % 0) * Circle(1.5 * w["d"]), path)
    # Their room is cut around the plug of the I2C wires: their gap to it is given, not measured.
    b = luckfox_plug().bounding_box()
    return bundle + (box(*(w[k] for k in ("x0", "x1", "y0", "y1", "z0", "z1")))
                     - box(b.min.X - GAP, b.max.X + GAP, b.min.Y - GAP, b.max.Y + GAP,
                           b.min.Z, b.max.Z + GAP))


def luckfox_housing(z0=0.0, z1=None, x0=None):
    """Housing of the I2C wires on the header of the Luckfox, coordinates of the boards; z0, z1:
    above its bottom."""
    c, half = LF_I2C, LF_I2C["pitch"] / 2
    z = d.derived()["lf_face"] + c["base"]
    return box(c["x"] - half if x0 is None else x0, c["x"] + half,
               c["y"] - half, c["y"] + (c["pins"] - 1) * c["pitch"] + half,
               z + z0, z + (c["h"] if z1 is None else z1))


def luckfox_plug():
    """With its wires as far as the room of those of the sensor."""
    c = LF_I2C
    return in_block(luckfox_housing() + luckfox_housing(c["h"], c["h"] + c["bend"], c["x0"]))


def rp2040():
    r, u = d.RP2040, d.USB_C
    x = (r["x0"] + r["x1"]) / 2
    return in_block(box(r["x0"], r["x1"], r["y0"], r["y1"], r["z0"], d.BRIDGE["z0"])
                    + box(x - u["w"] / 2, x + u["w"] / 2, r["y0"], r["y0"] + 8, u["z0"], r["z0"]))


def usb_plug():
    """Plug of the cable to the Luckfox, in the USB-C of the RP2040-Zero."""
    r, u, p = d.RP2040, d.USB_C, d.USB_PLUG
    x = (r["x0"] + r["x1"]) / 2
    return in_block(box(x - p["w"] / 2, x + p["w"] / 2, r["y0"] - p["length"], r["y0"],
                        u["z"] - p["h"] / 2, u["z"] + p["h"] / 2))


def usb_joints():
    """Joints under the USB-A of the Luckfox and the four wires spread from the end of the jacket."""
    c, j = USB_CABLE, USB_JOINTS
    half = c["d"] / 2
    return in_block(box(c["x"] - half, c["x"] + half, j["y0"], j["y1"], c["z"] - half, d.derived()["lf_bottom"]))


def usb_cable():
    """From the joints to the plug: out of the slot, down in front of the bridge board, then back under it."""
    c, u, r = USB_CABLE, d.USB_C, d.RP2040
    plug, back = (r["x0"] + r["x1"]) / 2, r["y0"] - d.USB_PLUG["length"]
    # The tie brings it to the middle of the tray. It then goes round the loop of the screen ribbon, a
    # little higher to clear the parts of the bridge board, and down in front of that board.
    tied = (d.SHELF2["z0"] + d.SHELF2["z1"]) / 2
    over, side = tied + 0.9, plug - 2 * c["bend"] - 0.4
    down = min(d.AMP["y0"], d.BRIDGE["y0"]) - GAP - c["d"] / 2 - 0.6
    path = FilletPolyline((c["x"], USB_JOINTS["y0"], c["z"]), (c["x"], d.LF["y0"], c["z"]),
                          (c["x"], USB_TIE["hole"][3], tied), (c["x"], USB_TIE["y0"], over),
                          (side, down, over), (side, down, u["z"]), (plug, down, u["z"]), (plug, back, u["z"]),
                          radius=c["bend"])
    return in_block(sweep(Plane(path @ 0, z_dir=path % 0) * Circle(c["d"] / 2), path))


def usb_tie():
    """Loop of the cable tie, filled, without its head: the head goes above."""
    c, tie, tray = USB_CABLE, USB_TIE, d.SHELF2
    x0, _, y0, y1 = tie["hole"]
    middle, y, r = (tray["z0"] + tray["z1"]) / 2, (y0 + y1) / 2, c["d"] / 2 + tie["t"]
    front, back = y - tie["w"] / 2, y + tie["w"] / 2
    # Round where it goes over the cable: the corners of a box would be in the bridge board.
    return in_block(box(x0, c["x"], front, back, middle - r, middle + r)
                    + cyl_y(c["x"], middle, 2 * r, front, back))


def luckfox_under():
    """Parts under the Luckfox, out of the zones left free around its four holes."""
    a, v, tails, front = d.LF, d.derived(), LF_TAILS, LF_FREE["front"]
    s = box(a["x0"], a["x1"], a["y0"], a["y1"], v["lf_bottom"], v["lf_pcb"])
    for edge, side in ((a["x0"], 1), (a["x1"], -1)):
        for w, y0, y1, top in ((front, -1, tails["inner"][1], 1),
                               (tails["inner"][0], -1, tails["outer_y"], 1),
                               (front, -1, front, -tails["down"]),
                               (LF_FREE["rear"], LF_REAR_PARTS, a["y1"] - a["y0"] + 1, 1)):
            s -= box(*sorted((edge - side, edge + side * w)), a["y0"] + y0, a["y0"] + y1,
                     v["lf_bottom"] - 1, v["lf_pcb"] + top)
    return s


def luckfox():
    """The parts above the board leave room for the ribbon and for the nuts."""
    a, v, fpc = d.LF, d.derived(), LF_FPC
    low = v["lf_face"] + LF_LOW["top"]
    at = a["x0"], a["x1"], a["y0"], a["y1"]
    x, y, half = a["x0"] + fpc["x"], a["y0"] + fpc["y"], RIBBON["w"] / 2 + GAP
    above = (box(*at, v["lf_pcb"], v["lf_top"])
             - box(a["x0"] - 1, a["x1"] + 1, a["y0"] - 1, a["y0"] + LF_LOW["y"], low, v["lf_top"] + 1)
             - box(x - fpc["w"] / 2, x + fpc["w"] / 2, y - half, y + half, v["lf_face"] + fpc["top"], low + 1))
    # Luckfox STEP file: nothing above the board nearer than half a nut across its flats. LF_NUT_ROOM
    # tells where its corners do not turn.
    for at in (*LF_HOLES.values(), LF_EMPTY_HOLE):
        above -= (square(*at, LF_SCREW["nut"], v["lf_face"], v["lf_top"] + 1)
                  + cyl_z(*at, LF_HOLE_D, v["lf_pcb"] - 1, v["lf_face"] + 1))
    # The pins go into this housing.
    above -= luckfox_housing()
    ports = Part() + [box(a["x0"] + p["x0"], a["x0"] + p["x1"], a["y1"] - 1, a["y1"] + p["out"],
                          v["lf_face"], v["lf_face"] + p["z1"]) for p in (d.LF_RJ45, d.LF_USB_A)]
    return in_block(above + ports + luckfox_under())


def on_plate(part):
    """Switch: body in front of the plate, flange and nut on each side of it."""
    x, z, front = part["x"], part["z"], part["front"]
    return in_block(cyl_y(x, z, part["body"], d.D - d.E - part["back"], d.D - d.E)
                    + cyl_y(x, z, part["flange"], d.D - d.E - front, d.D - d.E)
                    + cyl_y(x, z, part["d"], d.D - d.E, d.D)
                    + cyl_y(x, z, part["flange"], d.D, d.D + front))


def jack():
    """Flange against the lip of the plate, its metal ring through it; thread and smooth part, cut by two
    opposite flats up to the flange, then the tabs with the first bend of the wires."""
    j, back = d.JACK, jack_flange()
    x, z, front, end = j["x"], j["z"], back + j["flange_t"], back - j["thread"]
    s = cyl_y(x, z, j["flange"], back, front) + cyl_y(x, z, j["ring_d"], front, front + j["ring"])
    smooth, length = j["smooth"]
    half = j["flats"] / 2
    s += ((cyl_y(x, z, j["d"], end, back) + cyl_y(x, z, smooth, end - length, end))
          & box(x - FAR, x + FAR, end - length - 1, back, z - half, z + half))
    return in_block(s + cyl_y(x, z, smooth, back - j["back"], end - length))


def charger_plug():
    """Grip of the plug of the charger, home against the metal ring of the jack."""
    j, c, y = d.JACK, d.CHARGER, jack_flange() + d.JACK["flange_t"] + d.JACK["ring"]
    return in_block(cyl_y(j["x"], j["z"], c["grip"], y, y + c["grip_l"]))


def switch():
    return on_plate(d.SWITCH)


def ribbon_path(out=0.0):
    """Centre lines of the two legs of the screen ribbon, on each side of its 45 degree fold.
    out: how far the drawer is pulled."""
    r, scr = RIBBON, d.SCREEN
    # Lowest pass over the pin headers of the Luckfox.
    dy, dz = d.BLOCK
    board = d.derived()["lf_face"] + dz
    z = board + LF_LOW["top"] + GAP + r["fold"] / 2
    s, n = adapter_top(), BEHIND + d.ADAPTER["t"] / 2
    face = panel(scr["x"], scr["z"])
    start = (face * Pos(0, -s, n)).position
    up = (face * Pos(0, -1, 0)).position - face.position
    turn = start + up * ((z - start.Z) / up.Z)
    x, y = d.LF["x0"] + LF_FPC["x"], d.LF["y0"] + LF_FPC["y"] + dy + out
    return ((start, turn, (scr["x"], y, z)),
            ((scr["x"], y, z), (x, y, z), (x, y, board + LF_FPC["top"])))


def screen_ribbon(end=0.0, out=0.0):
    """Shorter by end next to its two connectors, for the clearances of the rest of it."""
    r = RIBBON
    first, second = (FilletPolyline(*leg, radius=r["bend"]) for leg in ribbon_path(out))
    first, second = first.trim(end / first.length, 1), second.trim(0, 1 - end / second.length)
    x, y, z = ribbon_path(out)[1][0]
    half = r["w"] / 2
    s = box(x - half, x + half, y - half, y + half, z - r["fold"] / 2, z + r["fold"] / 2)
    for path, across in ((first, (1, 0, 0)), (second, (0, 1, 0))):
        s += sweep(Plane(path @ 0, x_dir=across, z_dir=path % 0) * Rectangle(r["w"], r["t"]), path)
    return s


def light_at(u, v):
    """(x, y) of a point of the light sensor board: pins to the front, VCC on the right."""
    b = d.LIGHT_BOARD
    return b["x"] + b["w"] / 2 - v, b["y0"] + u


def light_board():
    """On its two lips, chip up."""
    b, back = d.LIGHT_BOARD, light_seat(front.hull())[1].bounding_box().min.Z
    face = back + b["pcb"]

    def part(u0, u1, v0, v1, top):
        (x1, y0), (x0, y1) = light_at(u0, v0), light_at(u1, v1)
        return box(x0, x1, y0, y1, back, top)

    s = part(0, b["l"], 0, b["w"], face) + part(*b["regulator"], back + b["t"])
    s += part(*b["cap"][:4], face + b["cap"][4])
    u, v, (across, along, high) = b["chip_u"], b["w"] / 2, b["chip"]
    s += part(u - along / 2, u + along / 2, v - across / 2, v + across / 2, face + high)
    for i in range(b["pins"]):
        at = light_at(b["pin"][0], b["pin"][1] + i * b["pitch"])
        s -= cyl_z(*at, b["pin_d"], back - 1, face + 1)
    for side in (-1, 1):
        at = light_at(b["holes_u"], b["w"] / 2 + side * (b["gap"] + b["hole"]) / 2)
        s -= cyl_z(*at, b["hole"], back - 1, face + 1)
    w, u = LIGHT_ADDR, b["pin"][0]
    ends = [b["pin"][1] + i * b["pitch"] for i in w["on"]]
    r = w["d"] / 2
    s += box(*sorted(light_at(0, v)[0] for v in ends), *(light_at(w["u"] + side, 0)[1] for side in (-r, r)),
             face, face + w["d"])
    for v in ends:
        x, y = light_at(u, v)
        s += cyl_z(x, y, b["pad"], face, face + w["d"])
        s += box(x - r, x + r, y, light_at(w["u"] + r, v)[1], face, face + w["d"])
    return s


def light_wires(out=0):
    """Lead of the sensor: under the board, then to the right to its plug on the line, and its
    slack. Pulled out with the drawer, it is drawn without this slack."""
    w, p, b = LIGHT_WIRES, LIGHT_PLUG, d.LIGHT_BOARD
    x, y = light_at(b["pin"][0], b["pin"][1] + 1.5 * b["pitch"])
    end = (w["x0"] + 1, p["y"], w["drop"])
    if out:
        end = (p["x"] - d.BUTTON_PLUG["h"], p["y"] + out, p["z"])
    top = light_seat(front.hull())[1].bounding_box().min.Z
    path = FilletPolyline((x, y, top), (x, y, w["drop"]), end, radius=w["bend"] if out else 3)
    # Four round wires fit in a circle of 1 + sqrt(2) times their diameter.
    bundle = sweep(Plane(path @ 0, z_dir=path % 0) * Circle((1 + 2 ** 0.5) / 2 * w["d"]), path)
    return bundle if out else bundle + box(*(w[k] for k in ("x0", "x1", "y0", "y1", "z0", "z1")))


def encoder():
    e, x, y = d.ENC, KNOB["x"], KNOB["y"]
    z = controls.heights(front.hull())
    top = z["encoder"]
    w, h = ENC_BODY[0] / 2, ENC_BODY[1] / 2
    return (box(x - w, x + w, y - h, y + h, top - e["body"], top)
            + box(x - w, x + w, y - 3, y + 3, top - e["body"] - e["pins"], top - e["body"])
            + cyl_z(x, y, 7.0, top, z["dish"] + e["knob_gap"]))


def knob():
    z = controls.heights(front.hull())["dish"] + d.ENC["knob_gap"]
    return cyl_z(KNOB["x"], KNOB["y"], d.ENC["knob"], z, z + d.ENC["knob_h"])


def screws_from_below(places, z, length):
    """M3 cap screws, heads under a board whose underside is at z."""
    s = None
    for x, y in places:
        one = cyl_z(x, y, M3_CAP["d"], z - M3_CAP["h"], z) + cyl_z(x, y, 3, z, z + length)
        s = one if s is None else s + one
    return s


def switch_places():
    """Plunger and centre of the body, along X: the bodies are turned towards each other."""
    (left, right), dx = (PAD["x"] + x for x in TOUCH["plungers"]), D2F["dx"]
    return (left, left + dx), (right, right - dx)


def circuit_wires(wires, x0, y0, z):
    """Wires soldered on a board whose upper face is at z, from (x0, y0): loop over it, joint and hanging end under it."""
    w, half, under = CIRCUIT_WIRES, CIRCUIT_WIRES["d"] / 2, z - STRIP_T
    s = Part()
    for (rx, ry), (px, py) in wires:
        s += box(x0 + min(rx, px) - half, x0 + max(rx, px) + half, y0 + min(ry, py) - half, y0 + max(ry, py) + half,
                 z, z + w["loop"])
        s += cyl_z(x0 + px, y0 + py, w["pad"], under - w["tail"], under)
        s += cyl_z(x0 + rx, y0 + ry, w["d"], under - w["drop"], z)
    return s


def relief_holes(wires, x0, y0, z):
    """Holes of the ordered boards that the wires go through, in a board whose upper face is at z."""
    return Part() + [cyl_z(x0 + rx, y0 + ry, CIRCUIT_WIRES["relief"], z - STRIP_T - 1, z + 1) for (rx, ry), _ in wires]


def snooze_circuit():
    """With the pins of the switches below it, and the holes of its wires."""
    z = snooze.levels(front.hull())["board"] - STRIP_T
    s, h = snooze.snooze_circuit(front.hull()), D2F["body"][1] / 2
    for _, x in switch_places():
        half = D2F["body"][0] / 2
        s += box(x - half, x + half, PAD["y"] - h, PAD["y"] + h, z - PIN_TAIL, z)
    return s - relief_holes(SNOOZE_WIRES, PAD["x"], PAD["y"], z + STRIP_T)


def snooze_wires():
    return circuit_wires(SNOOZE_WIRES, PAD["x"], PAD["y"], snooze.levels(front.hull())["board"])


def snooze_switches(top=D2F["op"] + D2F["op_tol"] + D2F["pt"]):
    """Plungers up to top above the board: by default free, at the highest of the datasheet."""
    (w, h, t), (pw, ph) = D2F["body"], D2F["plunger"]
    z, y = snooze.levels(front.hull())["board"], PAD["y"]
    s = None
    for plunger, x in switch_places():
        one = box(x - w / 2, x + w / 2, y - h / 2, y + h / 2, z, z + t)
        if top > t:
            one += box(plunger - pw / 2, plunger + pw / 2, y - ph / 2, y + ph / 2, z + t - 1, z + top)
        s = one if s is None else s + one
    return s


def snooze_screws():
    z = snooze.levels(front.hull())["board"] - STRIP_T
    return screws_from_below(snooze.ANCHORS, z, TOUCH_SCREW)


def standby_circuit():
    """With the pins of the switch below it, and the holes of its wires."""
    z, half, pins = controls.standby_level(front.hull()) - STRIP_T, B3F["side"] / 2, B3F["pins"] / 2
    x, y, b = STANDBY["x"], STANDBY["y"], STANDBY_BOARD
    return (controls.standby_circuit(front.hull())
            + box(x - pins, x + pins, y - half, y + half, z - PIN_TAIL, z)
            - relief_holes(STANDBY_WIRES, b["x0"], b["y0"], z + STRIP_T))


def standby_wires():
    b = STANDBY_BOARD
    return circuit_wires(STANDBY_WIRES, b["x0"], b["y0"], controls.standby_level(front.hull()))


def standby_switch():
    z, half = controls.standby_level(front.hull()), B3F["side"] / 2
    x, y, head = STANDBY["x"], STANDBY["y"], B3F["plunger"] / 2
    return (box(x - half, x + half, y - half, y + half, z, z + B3F["case_h"])
            + box(x - head, x + head, y - head, y + head, z + B3F["case_h"], z + B3F["top"]))


def standby_screws():
    return screws_from_below(STANDBY_BOARD["screws"], controls.standby_level(front.hull()) - STRIP_T, STANDBY_SCREW)


def feet():
    foot = d.FOOT
    low = FLOOR - PLINTH["h"]
    return Part() + [cyl_z(x, y, foot["d"], low - foot["h"], low) for x, y in FEET]


ENVELOPES = {
    "speaker": speaker,
    "speaker-heads": speaker_heads,
    "magnets": ring_magnets,
    "screen": screen,
    "screen-adapter": screen_adapter,
    "screen-tail": screen_tail,
    "screen-tail-deep": screen_tail_deep,
    "clamp-heads": clamp_heads,
    "clamp-foam": clamp_foam,
    "radiator": radiator,
    "screen-ribbon": screen_ribbon,
    "ups": ups,
    "cell-plate": cell_plate,
    "ups-posts": ups_posts,
    "plate-screws": plate_screws,
    "amp": amp,
    "amp-screw-rear": lambda: amp_screw("rear"),
    "amp-screw-front": lambda: amp_screw("front"),
    "amp-fuse": amp_fuse,
    "amp-wires": amp_wires,
    "bridge": bridge,
    "button-plug": button_plug,
    "button-wires": button_wires,
    "rp2040": rp2040,
    "usb-plug": usb_plug,
    "usb-joints": usb_joints,
    "usb-cable": usb_cable,
    "luckfox": luckfox,
    "luckfox-plug": luckfox_plug,
    **{f"luckfox-screw-{name}": partial(luckfox_screw, at) for name, at in LF_HOLES.items()},
    "jack": jack,
    "charger-plug": charger_plug,
    "switch": switch,
    "light-board": light_board,
    "light-wires": light_wires,
    "encoder": encoder,
    "knob": knob,
    "snooze-circuit": snooze_circuit,
    "snooze-wires": snooze_wires,
    "snooze-switches": snooze_switches,
    "snooze-screws": snooze_screws,
    "standby-circuit": standby_circuit,
    "standby-wires": standby_wires,
    "standby-switch": standby_switch,
    "standby-screws": standby_screws,
    "feet": feet,
}

# Manufacturer models: path below hw/vendor/, rotation about Z, then position of the file's
# origin in the block of the boards: a corner of the board on its top face.
VENDOR = {
    "luckfox": ("luckfox/luckfox-pico-ultra_w.stp", 180, (d.LF["x1"], d.LF["y1"], d.derived()["lf_face"])),
}


def vendor_models(folder):
    """Placed manufacturer models, and the names of those that are not downloaded."""
    found, missing = {}, []
    for name, (path, turn, at) in VENDOR.items():
        if (folder / path).is_file():
            found[name] = Pos(0, *d.BLOCK) * Pos(*at) * Rot(0, 0, turn) * import_step(str(folder / path))
        else:
            missing.append(path)
    return found, missing
