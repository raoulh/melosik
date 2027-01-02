"""Checks of the controls: travel of the snooze pad, forces on its switches, seats, light sensor."""

import math

from build123d import Line, Pos

import controls
import snooze
from envelopes import light_at, snooze_switches
from fixings import light_seat
from front import hull
from measure import OVERLAP, overlap
from shapes import *  # noqa: F403

# Bending modulus and allowed stress of printed PETG, MPa. Estimated: the test piece decides.
PETG_E, PETG_BEND = 2000, 30
MARGIN = 0.1  # mm, smallest play of the plungers at rest and smallest travel left once they worked
TAB_ROOM_LEFT = 0.3  # mm, above a tab bent as far as it goes
STOP_AREA = 50  # mm2, smallest contact of the pressed pad with the frame
FLUSH = 0.05  # mm, largest step of the standby cap under the lowest edge of its hole
TURN = 10  # degrees, largest turn of the body of the encoder with its knob
PROBE = 12  # mm, looked at above the mouth of an insert hole
TOOL = 6.0  # mm, width looked at under a screw of the top, down to the floor
KEY = 87.5  # mm, long arm of a long 2.5 mm hexagon key, ISO 2936: the extra long one, 114.5, is too tall
LIGHT_WINDOW = 0.4  # mm, seen at least on each side of the centre of the BH1750: its datasheet
LIGHT_STOP = 0.01  # mm, largest step between the light sensor board and its front stop
# What the pad slides in or rests on, and what it only comes close to when it is pressed.
PAD_FITS = ("body", "snooze-stop", "snooze-circuit", "snooze-screws")
PAD_NEAR = ("snooze-plug", "encoder", "knob", "screen-clamp", "clamp-heads", "light-board")


def pad_travel():
    z = snooze.levels(hull())
    return z["base"] - z["board"] - TOUCH["stop"]


def pressed_pad(travel):
    """On its stop: the anchors stay, the leaves bend. The tabs are left out, the plungers hold them."""
    return Pos(0, 0, -travel) * snooze.snooze_pad(hull(), bend=snooze.PRELOAD + travel, with_tabs=False)


def check_pad(report, parts, bought, pad=None):
    travel = pad_travel()
    pad = pressed_pad(travel) if pad is None else pad
    solids = parts | bought
    for name in PAD_FITS:
        common = overlap(pad, solids[name])
        report.add(common <= OVERLAP, f"pad pressed by {travel:.2f} mm / {name}: overlap of {common:.2f} mm3")
    for name in PAD_NEAR:
        if name in solids:
            report.gap(f"pad pressed / {name}", pad, solids[name])
    # Seen from the pressed pad, the case of a switch is all that does not move.
    report.gap("pad pressed / case of the switches", pad, snooze_switches(0), GAP - TAB_ROOM_LEFT)
    area = overlap(Pos(0, 0, -0.1) * pad, parts["snooze-stop"]) / 0.1
    report.add(area >= STOP_AREA, f"pad on its stop over {area:.0f} mm2 (minimum {STOP_AREA})")


def check_switches(report):
    """Heights are over the board. The two ends of the tolerance on the operating point count."""
    t, s = TOUCH, D2F
    travel = pad_travel()
    rest, stop = t["stop"] + travel, t["stop"]
    first, last = s["op"] + s["op_tol"], s["op"] - s["op_tol"]
    stiffness = 16 * PETG_E * t["tab_w"] * t["tab_t"] ** 3 / t["tab_len"] ** 3
    play = rest - max(first + s["pt"], first + s["md"])
    report.add(play >= MARGIN - 1e-6, f"pad at rest: {play:.2f} mm between its tabs and the plungers")
    left = last - stop - s["force"] / stiffness
    report.add(left >= MARGIN, f"latest switch works {left:.2f} mm before the stop, its tab bent by {s['force']:g} N")
    excess = first - s["ot"] - stop
    stress = 12 * PETG_E * t["tab_t"] * excess / t["tab_len"] ** 2
    report.add(excess <= t["tab_room"] - TAB_ROOM_LEFT,
               f"tab bent by {excess:.2f} mm on a switch at its end ({t['tab_room']:g} mm free above it)")
    report.add(stress <= PETG_BEND, f"tab: {stress:.0f} MPa (estimated limit {PETG_BEND})")
    # Once bent down to the case of the switch, the tab pushes on the case and no more on the plunger.
    most = stiffness * min(excess, first - s["ot"] - s["body"][2])
    report.info(f"plunger at its end: {most:.1f} N at most, then the tab lies on the case")

    span = t["anchor"][0] - BOSS / 2 - t["lug"] / 2
    leaf = PETG_E * t["leaf_w"] * t["leaf_t"] ** 3 / span ** 3
    bend = travel + snooze.PRELOAD
    stress = 3 * PETG_E * t["leaf_t"] * bend / span ** 2
    report.add(stress <= PETG_BEND, f"leaves: {stress:.0f} MPa at the stop (estimated limit {PETG_BEND})")
    report.info(f"pad: {4 * leaf * snooze.PRELOAD:.2f} N against the roof at rest, "
                f"{4 * leaf * bend + 2 * s['force']:.1f} N "
                f"at the stop with both switches worked")


def around(places):
    """What touches a boss: its foot is square on the side it prints from."""
    r = BOSS / 2 + 1.5
    return Part() + [box(x - r, x + r, y - r, y + r, -FAR, FAR) for x, y in places]


def below(z):
    return box(-FAR, FAR, -FAR, FAR, -FAR, z)


def check_pad_seats(report, parts, bought):
    """Each part of a contact again, without what touches."""
    body, pad, stop = (parts[name] for name in ("body", "snooze-pad", "snooze-stop"))
    z = snooze.levels(hull())
    anchors = around(snooze.ANCHORS)
    block = snooze.rounded(PAD["x"] - TOUCH["half_x"], PAD["x"] + TOUCH["half_x"], PAD["y"] - TOUCH["half_y"],
                           PAD["y"] + TOUCH["half_y"], TOUCH["corner"], z["base"], z["roof"] - TOUCH["relief"])
    # The plug is soldered on the board: only its wires, in front of the housing, must keep clear of it.
    cable = bought["snooze-plug"] & box(-FAR, FAR, -FAR, PAD["y"] + SNOOZE_PLUG["y"] - SH["out"], -FAR, FAR)
    for label, shape, other, minimum in (
            ("snooze pad in its opening / body", pad - below(z["roof"] + 0.05), body, TOUCH["play"] - 0.01),
            ("block of the snooze pad / body", pad & block, body, GAP / 2),
            ("snooze pad at rest / frame without its columns", pad, stop - anchors, GAP),
            ("snooze frame without its columns / body", stop - anchors, body, GAP),
            ("snooze circuit / body", bought["snooze-circuit"], body, GAP),
            ("cable of the snooze plug / slot of its board", cable, bought["snooze-circuit"], GAP)):
        report.gap(label, shape, other, minimum)


def check_control_seats(report, parts, bought):
    """The same for the encoder and the standby button, that every body has."""
    body, plane = parts["body"], controls.heights(hull())["encoder"]
    for label, shape, other, minimum in (
            ("standby board away from its bosses / body",
             bought["standby-circuit"] - around(STANDBY_BOARD["screws"]), body, GAP),
            ("standby switch / body", bought["standby-switch"], body, GAP),
            ("encoder in its frame / body", bought["encoder"] & below(plane - ENC_FIT - 0.1), body, ENC_FIT - 0.01)):
        report.gap(label, shape, other, minimum)
    opened = controls.openings(hull(), "snooze-pad" in parts, "light-board" in bought)[1]
    left = overlap(body, opened)
    report.add(left <= OVERLAP, f"material of the body in the openings of the top: {left:.2f} mm3")
    report.gap("inserts of the standby board / openings of the top", controls.fixings_on_top(hull())[1], opened,
               INSERT["wall"])
    axis = Pos(KNOB["x"], KNOB["y"], 0)
    for side in (-1, 1):
        turned = axis * Rot(0, 0, side * TURN) * axis.inverse() * bought["encoder"]
        report.add(overlap(turned, body) > OVERLAP, f"encoder held by its frame before {side * TURN:+d} degrees")


def check_cap(report, parts, bought):
    """Standby cap: flush, off the plunger at rest, free down to the stop, kept in its hole."""
    cap, body, switch = parts["standby-cap"], parts["body"], bought["standby-switch"]
    size, play = STANDBY_CAP, STANDBY_CAP["play"]
    ends = cap.bounding_box()
    edges = controls.rim(hull())
    step = min(edges) - ends.max.Z
    report.add(0 <= round(step, 3) <= FLUSH, f"standby cap {step:.2f} mm under the lowest edge of its hole")
    report.info(f"standby cap {max(edges) - ends.max.Z:.2f} mm under the highest edge of its hole")
    report.gap("standby cap at rest / body", cap, body, play - 0.01)
    report.add(overlap(cap, switch) <= OVERLAP < overlap(Pos(0, 0, -0.1) * cap, switch),
               "standby cap on the plunger, which it does not press")
    down = Pos(0, 0, -size["travel"]) * cap
    report.gap(f"standby cap pressed by {size['travel']:g} mm / body", down, body, play - 0.01)
    case = switch & below(bought["standby-circuit"].bounding_box().max.Z + B3F["case_h"])
    report.gap("standby cap pressed / case of its switch", down, case)
    turns = [math.radians(90 * i) for i in range(4)]
    held = [overlap(Pos(play * math.cos(a), play * math.sin(a), size["lift"] + 0.2) * cap, body) for a in turns]
    report.add(min(held) > OVERLAP, "standby cap kept in by its flange, wherever it stands in its hole")
    # Pressed on its edge, the cap turns about the opposite edge of its flange, stopped by the roof.
    r, face = STANDBY["hole"] / 2 + size["lap"], ends.min.Z + size["flange"]
    lean = math.atan((size["lift"] + B3F["pretravel"]) / r)
    # Leaning, its head goes towards the finger: the hole pushes the foot back by half of that.
    back = (ends.max.Z - face) / 2 * math.sin(lean)
    jammed = []
    for a in turns:
        ux, uy = math.cos(a), math.sin(a)
        edge = Pos(STANDBY["x"] - r * ux, STANDBY["y"] - r * uy, face)
        turn = Rot(0, 0, math.degrees(a)) * Rot(0, math.degrees(lean), 0) * Rot(0, 0, -math.degrees(a))
        leaning = Pos(-back * ux, -back * uy, size["lift"]) * edge * turn * edge.inverse() * cap
        jammed.append(overlap(leaning, body))
    report.add(max(jammed) <= OVERLAP, f"standby cap pressed on its edge, leaning by {math.degrees(lean):.1f} "
                                       f"degrees: {max(jammed):.2f} mm3 in the body")


def check_control_screws(report, parts, bought):
    """Thread in the inserts, bottom of their holes probed on the body, height left under them for a tool."""
    for name, places, mouth in (
            ("snooze", snooze.ANCHORS, snooze.levels(hull())["boss"]),
            ("standby", STANDBY_BOARD["screws"], bought["standby-circuit"].bounding_box().max.Z)):
        if f"{name}-screws" not in bought:
            continue
        tip = bought[f"{name}-screws"].bounding_box().max.Z - mouth
        probes = [cyl_z(x, y, 1, mouth, mouth + PROBE) for x, y in places]
        bottom = min(PROBE * (1 - overlap(probe, parts["body"]) / probe.volume) for probe in probes)
        report.add(MIN_THREAD <= tip < bottom, f"{name} screws: {tip:.1f} mm in the insert hole "
                                               f"(minimum {MIN_THREAD:g}, bottom at {bottom:.1f})")
        head = bought[f"{name}-screws"].bounding_box().min.Z
        floors = [(parts["body"] & cyl_z(x, y, TOOL, d.FORM["z0"] - 20, head)).bounding_box().max.Z
                  for x, y in places]
        report.add(head - max(floors) >= KEY,
                   f"{name}, bare body: {mouth - max(floors):.1f} to {mouth - min(floors):.1f} mm from the floor "
                   f"to the insert holes, {head - max(floors):.1f} mm at least under the heads "
                   f"(key of {KEY:g} mm)")


def check_addr(report, slot):
    """The wire from ADDR to GND, under the roof as printed: only the way of the regulator is sanded."""
    b, w = d.LIGHT_BOARD, LIGHT_ADDR
    left = slot.size.Z - b["pcb"] - w["d"]
    report.add(left >= LIGHT_RELIEF["room"] - 1e-6,
               f"wire from ADDR to GND, {w['d']:g} mm high: {left:.2f} mm under the roof as printed "
               f"(minimum {LIGHT_RELIEF['room']:g})")
    joints = w["u"] - w["d"] / 2 - b["pin"][0] - b["pad"] / 2
    regulator = b["regulator"][0] - b["photo"] - w["u"] - w["d"] / 2
    report.add(min(joints, regulator) >= 0,
               f"wire from ADDR to GND: {joints:.2f} mm to the pads of SCL and SDA, {regulator:.2f} mm to the "
               f"regulator, {b['photo']:g} mm of doubt counted")
    x, _ = light_at(0, b["pin"][1] + w["on"][1] * b["pitch"])
    report.info(f"hole of ADDR {d.DIV_X[1] - x + b['pin_d'] / 2:+.2f} mm over the wall of the chamber: "
                f"nothing may stand out below it")


def check_light(report, parts, bought):
    """The board fits in its slot, right under the wall, and its chip looks out through the hole."""
    b, relief, x, y = d.LIGHT_BOARD, LIGHT_RELIEF, LIGHT["x"], LIGHT["y"]
    axis = Line((x, y, d.FORM["z0"] - 20), (x, y, d.FORM["z1"] + 20))
    top = (axis & hull()).bounding_box().max.Z
    board, slot = bought["light-board"], light_seat(hull())[1].bounding_box()
    depth = top - board.bounding_box().max.Z
    report.add(0 < depth <= d.E + 0.1,
               f"light sensor board {depth:.2f} mm under the surface (wall of {d.E:g} mm)")

    printed = slot.size.Z - b["t"]
    left = printed + relief["depth"]
    report.info(f"slot of the light sensor as printed: {printed:+.2f} mm over its board"
                + (", to be sanded by hand" if printed < relief["room"] else ""))
    report.add(left >= relief["room"] - 1e-6,
               f"slot of the light sensor, sanded by {relief['depth']:g} mm: {left:+.2f} mm "
               f"over its board of {b['t']:g} mm (minimum {relief['room']:g})")
    check_addr(report, slot)
    side = (slot.size.X - b["w"]) / 2
    report.add(side > 0, f"light sensor board in its grooves: {side:.2f} mm on each side")
    u0, u1, v0, v1 = b["regulator"]
    (right, front), (left_x, _), off = light_at(u0, v0), light_at(u1, v1), b["photo"] + side
    report.add(relief["x0"] <= left_x - off and right + off <= relief["x1"]
               and relief["y0"] <= front - b["photo"],
               f"sanded strip over the whole way of the regulator, {off:.2f} mm of doubt counted")
    # Looked for at the height of the bare board: higher, the roof cuts the regulator until sanded.
    edge, back = board.bounding_box(), slot.min.Z
    ahead = parts["body"] & box(edge.min.X, edge.max.X, edge.min.Y - PROBE, edge.max.Y,
                                back + 0.2 * b["pcb"], back + 0.8 * b["pcb"])
    stop = max((s.bounding_box().max.Y for s in ahead.solids()), default=-FAR) if ahead else -FAR
    gap = round(edge.min.Y - stop, 3) + 0.0
    report.add(abs(gap) <= LIGHT_STOP, f"light sensor board {gap:+.2f} mm behind its front stop")

    # Worst place of the chip, and what it must see from there, through a hole that prints smaller.
    cx, cy = light_at(b["chip_u"], b["w"] / 2)
    away, doubt = math.hypot(cx - x, cy - y), math.hypot(b["photo"], off)
    seen = doubt + math.hypot(LIGHT_WINDOW, LIGHT_WINDOW)
    chip = slot.min.Z + b["pcb"] + b["chip"][2]
    common = overlap(cyl_z(cx, cy, 2 * seen + HOLE_ALLOWANCE, chip + 0.01, top + 5), parts["body"])
    left = (LIGHT["d"] - HOLE_ALLOWANCE) / 2 - away - seen
    report.add(common <= OVERLAP,
               f"chip under the light hole: {away:.2f} mm off its axis, {doubt:.2f} of doubt, "
               f"{left:+.2f} mm left ({common:.2f} mm3 of the body over it)")
    angle = math.degrees(math.atan((LIGHT["d"] / 2 - away) / (top - chip)))
    room = b["t"] - b["pcb"] - b["chip"][2]
    report.info(f"chip {top - chip:.2f} mm under the surface, sees {angle:.0f} degrees on each "
                f"side; {room:.2f} mm for its tape of {LIGHT_TAPE:g} under the top of the board")


def check_controls(report, parts, bought):
    """The controls these parts hold: a body may come without the snooze pad or the light sensor."""
    if "snooze-pad" in parts:
        check_pad(report, parts, bought)
        check_switches(report)
        check_pad_seats(report, parts, bought)
    check_cap(report, parts, bought)
    check_control_seats(report, parts, bought)
    check_control_screws(report, parts, bought)
    if "light-board" in bought:
        check_light(report, parts, bought)
