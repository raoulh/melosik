"""Assembly order walked on the solids: every part leaves its place, every screw its driver.

The order is walked backwards, from the closed enclosure to the bare body: what comes out along a
path goes in along the same one.
"""

import numpy as np
from build123d import Vector

import front
import snooze
from controls import standby_level
from envelopes import luckfox_screw
from fixings import FLOOR
from measure import OVERLAP, overlap, spread
from rear import amp_seats, radiator_screws
from shapes import *  # noqa: F403

STEP = 2.0  # mm, below the depth of any wall or block standing in the way
PASSAGE = 0.7  # mm, least room on a way walked by hand: under it, the error of the print can close it


def leaned(x, y, z):
    """Point or direction given on the upright front panel, once the panel leans back."""
    cos, sin = math.cos(d.TILT), math.sin(d.TILT)
    return x, y * cos + z * sin, z * cos - y * sin


FRONT = leaned(0, -1, 0)  # out of the front panel
SCREEN = ("screen", "screen-adapter", "screen-tail", "screen-tail-deep")
SNOOZE = ("snooze-pad", "snooze-stop", "snooze-circuit", "snooze-switches", "snooze-screws")
STANDBY_GROUP = ("standby-circuit", "standby-switch", "standby-screws", "standby-cap")
CLAMP_GROUP = ("screen-clamp", "clamp-foam", "clamp-heads")
BRIDGE = ("bridge", "button-plug", "rp2040")
USB_LINK = ("usb-joints", "usb-cable", "usb-plug")
CELL_HOLD = ("cell-plate", "cell-foam")
AMP_SUPPLY = ("amp-fuse", "amp-wires")
AMP_FRONT = ("amp-spacer", "amp-screw-front")
AMP_FIXING = (*AMP_FRONT, "amp-screw-rear")
LF_FIXING = tuple(f"luckfox-screw-{name}" for name in LF_HOLES)
DRAWER = ("drawer", *BRIDGE, *USB_LINK, "ups", *CELL_HOLD, "amp", *AMP_FIXING, *AMP_SUPPLY,
          "luckfox", *LF_FIXING, "luckfox-plug", "jack", "jack-clamp", "jack-screw", "switch")
FLEXIBLE = ("screen-ribbon", "button-wires", "light-wires")

# Blades of the drivers. No driver is chosen yet: sizes assumed, a longer blade only helps.
BLADE = 6.0  # mm, 2 or 2.5 mm hexagon key with its shank
REACH_OUT = 100.0  # mm, blade in front of a screw reached from outside
STUBBY = 80.0  # mm, driver under the screws of the top, held inside the emptied bay
BALL_BLADE = 4.0  # mm, ball-ended 2.5 mm key, held up to TILT away from its screw

# Way out of each group, as successive moves.
WAYS = (
    ("rear cap", ("rear-cap",), ((0, 40, 0),)),
    ("plinth", ("plinth", "feet"), ((0, 0, -20),)),
    ("loaded drawer", DRAWER, ((0, 112, 0),)),
    ("knob", ("knob",), ((0, 0, 30),)),
    ("encoder", ("encoder",), ((0, 0, -45), (0, 60, 0))),
    ("snooze group", SNOOZE, ((0, 0, -30), (0, 140, 0))),
    ("standby group", STANDBY_GROUP, ((0, 0, -30), (0, 60, 0))),
    ("light board", ("light-board",), ((0, 60, 0),)),
    ("screen clamp", CLAMP_GROUP, ((0, 140, 0),)),
    ("speaker ring", ("speaker-ring", "magnets"), (tuple(20 * v for v in FRONT),)),
    ("face with its screen", ("face", *SCREEN), (tuple(40 * v for v in FRONT),)),
    ("speaker", ("speaker", "speaker-heads"), (tuple(80 * v for v in FRONT),)),
    ("chamber back", ("chamber-back", "radiator"), ((0, 60, 0),)),
)
# On the bench: what leaves, from what. The folded tail of the screen is a flex: it is threaded
# through the face, not pushed through it as a solid. The cable of the bridge is unplugged and untied
# first, then follows the Luckfox by hand.
BENCH = (
    ("screen out of the face", SCREEN[:2], ("face",), (tuple(60 * v for v in FRONT),)),
    ("Luckfox and its joints", ("luckfox", "luckfox-plug", "usb-joints"),
     tuple(name for name in DRAWER if name not in USB_LINK), ((0, 0, 40),)),
)
# The UPS module comes out of its slit level, then slides out with its front raised by UPS_TILT, over the
# front seats: its plugs are out, and the wires of the amp laid aside. The amp stays, with its screws.
UPS_OUT = ("UPS", ("ups",), ("drawer", "amp-fuse", "amp", *AMP_FIXING, "jack", "jack-clamp", "jack-screw"),
           ((0, -4.7, 0), (0, 0, 0.8), (0, -60, 1.4), (0, -80, 0)))
UPS_TILT = 1.6  # degrees, about its edge in the slit
# The pad of the cells goes out before the module, the amp in place: its loose cards, then the bars
# under their card, no longer crushed. The wires of the amp are flexible and laid aside.
PAD_OUT = ("amp", *AMP_FIXING, "ups", "drawer", "bridge", "amp-fuse", "luckfox", *LF_FIXING)
# The bridge board has no room above it to leave the pins of the amp: the two go out as one, with the
# loose spacer. The rear screw is out, and the front one loose. The lip leaves less than 0.4 mm to lift.
# Those of the Luckfox stay: lifted, the bridge board passes under their heads with less than GAP, but
# more than PASSAGE.
AMP_OUT = ("amp and its bridge board", ("amp", *BRIDGE),
           ("drawer", "ups", *CELL_HOLD, *AMP_SUPPLY, "luckfox", *LF_FIXING, "usb-joints"),
           ((0, 0, 0.2), (0, -140, 0)))


def along(path):
    """Points of the path, STEP apart at most."""
    at, points = np.zeros(3), []
    for move in path:
        move = np.array(move, float)
        count = int(np.ceil(np.linalg.norm(move) / STEP))
        points += [at + move * i / count for i in range(1, count + 1)]
        at = at + move
    return points


def way(shape, points):
    """Box swept by a part on its path."""
    low, high = (np.array(tuple(end)) for end in (shape.bounding_box().min, shape.bounding_box().max))
    low, high = low + np.min([(0, 0, 0), *points], axis=0), high + np.max([(0, 0, 0), *points], axis=0)
    return box(*(v for pair in zip(low - 1, high + 1) for v in pair))


def way_out(report, label, moving, fixed, path):
    points, hits = along(path), {}
    for name, shape in moving.items():
        swept = way(shape, points)
        for other, still in fixed.items():
            # Only the piece standing on the way: a whole body at every step takes minutes.
            near = still & swept if spread(still, swept) == 0 else None
            if not near or not near.solids():
                continue
            met = [at for at in points if spread(Pos(*at) * shape, near) == 0
                   and overlap(Pos(*at) * shape, near) > OVERLAP]
            if met:
                first, last = (" ".join(f"{v:.0f}" for v in p) for p in (met[0], met[-1]))
                hits[name, other] = f"from ({first}) to ({last})"
    for (name, other), where in hits.items():
        report.add(False, f"{label}: {name} hits {other} {where}")
    if not hits:
        moves = ", then ".join("(" + " ".join(f"{round(v, 1):g}" for v in m) + ")" for m in path)
        report.add(True, f"{label}: way out free, {moves} mm")


def passage(report, label, moving, fixed, path):
    """Least distance along the path, the start apart: the clearances at rest are checked elsewhere.

    Nothing near the path means a part out of its place, not a wide way.
    """
    points, least = along(path), (math.inf, "nothing within 1 mm")
    for name, shape in moving.items():
        swept = way(shape, points)
        for other, still in fixed.items():
            near = still & swept if spread(still, swept) == 0 else None
            if near and near.solids():
                for at in points:
                    there = Pos(*at) * shape
                    # The distance between boxes costs little and spares most of the real ones.
                    if spread(there, near) < least[0]:
                        least = min(least, (there.distance_to(near), f"{name} / {other}"))
    report.add(PASSAGE <= least[0] < math.inf,
               f"{label}: {least[0]:.2f} mm at the tightest of the way ({least[1]}), minimum {PASSAGE:g}")


def blade(at, way, dia, length):
    """Straight driver from the bottom of a screw head."""
    way = Vector(*way).normalized()
    return Plane(origin=Vector(*at), z_dir=way) * Pos(0, 0, length / 2) * Cylinder(dia / 2, length)


def on_face(places, depth):
    return [leaned(x, depth, s) for x, s in places]


def tool(report, label, blades, solids):
    hits = {name for one in blades for name, still in solids.items()
            if spread(one, still) == 0 and overlap(one, still) > OVERLAP}
    report.add(not hits, f"driver of the {label}: {len(blades)} screws reached"
                         + (f", stopped by {', '.join(sorted(hits))}" if hits else ""))


def drivers(outer):
    """Blades per step of WAYS, with the parts still in place when they work."""
    back = d.FORM["split"]
    under = snooze.levels(outer)["board"] - STRIP_T - M3_CAP["h"]
    standby = standby_level(outer) - STRIP_T - M3_CAP["h"]
    foot = FLOOR - PLINTH["h"]
    flange = d.D + d.GASKET + d.PR["flange_t"] + M3_CAP["h"]
    clamp = d.FRONT_ROOM + CLAMP["t"] + CLAMP["head_k"]
    low, high = front.clamp_screws()[::2], front.clamp_screws()[1::2]
    # The edge of a leaning blade would dip into the head it drives: half a millimetre off it.
    off = clamp + 0.5
    axis = tuple(-v for v in FRONT)
    return {
        "plinth": [("plinth", [blade((x, y, foot), (0, 0, -1), BLADE, REACH_OUT)
                               for x, y in PLINTH_SCREWS])],
        "loaded drawer": [("drawer", [blade((x, back, z), (0, 1, 0), BLADE, REACH_OUT)
                                      for x, z in DRAWER_SCREWS])],
        "screen clamp": [
            ("clamp, upper row, along the screws",
             [blade(at, axis, BALL_BLADE, 150) for at in on_face(high, clamp)]),
            ("clamp, lower row, level, 9 degrees off the screws",
             [blade(at, (0, 1, 0), BALL_BLADE, 150) for at in on_face(low, off)])],
        "snooze group": [("snooze pad", [blade((x, y, under), (0, 0, -1), BLADE, STUBBY)
                                         for x, y in snooze.ANCHORS])],
        "standby group": [("standby button", [blade((x, y, standby), (0, 0, -1), BLADE, STUBBY)
                                              for x, y in STANDBY_BOARD["screws"]])],
        "speaker": [("speaker", [blade(at, FRONT, BLADE, REACH_OUT) for at in on_face(
            around_speaker(SPK_BOLT, SPK_SCREWS), -d.GASKET - d.SPK["flange_t"] - d.SPK_HEAD["k"])])],
        "chamber back": [
            ("chamber back", [blade((x, back, z), (0, 1, 0), BLADE, REACH_OUT)
                              for x, z in BACK_SCREWS]),
            ("radiator", [blade((x, flange, z), (0, 1, 0), BLADE, REACH_OUT)
                          for x, z in radiator_screws()])],
    }


def check_cell_pad(report, every):
    """The two moves of the pad, one after the other."""
    fixed, card = {n: every[n] for n in PAD_OUT}, d.CARD["t"]
    out = ((0, -(CELL_PAD["y0"] + d.CARD["l"]), 0),)
    p, top = CELL_PAD, d.SHELF1["z0"]
    loose = in_block(box(p["x0"], p["x0"] + d.CARD["w"], p["y0"], p["y0"] + d.CARD["l"],
                         top - CELL_PLATE + card, top))
    way_out(report, "bench, loose cards of the cell pad", {"cards": loose},
            {**fixed, "carrier": every["cell-plate"] - loose}, out)
    low = d.derived()["ups_top"] + (top - d.derived()["ups_top"] - CELL_FOAM - card) / 2
    free = in_block(box(p["x0"], p["x0"] + d.CARD["w"], p["y0"], p["y0"] + d.CARD["l"],
                        low + CELL_FOAM, low + CELL_FOAM + card)
                    + [box(p["x0"], p["x0"] + d.CARD["w"], y, y + d.EVA_W, low, low + CELL_FOAM) for y in p["bars"]])
    way_out(report, "bench, carrier of the cell pad", {"card and bars": free}, fixed, out)


def check_assembly(report, parts, bought):
    solids = {**parts, **bought}
    for name in FLEXIBLE:
        del solids[name]
    blades = drivers(front.hull())
    for label, names, path in WAYS:
        for what, group in blades.get(label, ()):
            tool(report, what, group, solids)
        moving = {name: solids.pop(name) for name in names}
        way_out(report, label, moving, solids, path)
    report.add(set(solids) == {"body"}, f"left at the end: {', '.join(sorted(solids))}")
    every = {**parts, **bought}
    # The nuts are off when the Luckfox goes, its screws still stand in the tray.
    bare = {**every, **{f"luckfox-screw-{name}": luckfox_screw(at, nut=False) for name, at in LF_HOLES.items()}}
    for label, names, others, path in BENCH:
        way_out(report, f"bench, {label}", {n: every[n] for n in names},
                {n: bare[n] for n in others if n not in names}, path)
    check_cell_pad(report, every)
    label, names, others, path = UPS_OUT
    y, z = d.D - d.E + d.BLOCK[0], d.UPS["z0"] + d.BLOCK[1]
    raised = Pos(0, y, z + 0.2) * Rot(-UPS_TILT, 0, 0) * Pos(0, -y, -z) * every["ups"]
    way_out(report, f"bench, {label}", {"ups": raised}, {n: every[n] for n in others}, path)
    label, names, others, path = AMP_OUT
    fixed = {n: every[n] for n in others}
    way_out(report, f"bench, {label}", {
        **{n: every[n] for n in names}, "amp-spacer": every["amp-spacer"],
        "amp-screw-front": Pos(0, 0, -0.4) * every["amp-screw-front"]}, fixed, path)
    # The seats touch the board by design, and the screw slides in its slot: the rest needs its room.
    passage(report, f"bench, {label}", {n: every[n] for n in names},
            {**fixed, "drawer": every["drawer"] - in_block(amp_seats())}, path)
    heads = {n: every[n] for n in LF_FIXING}
    passage(report, f"bench, {label}, under the screws of the Luckfox", {n: every[n] for n in names}, heads, path)
    fourth = luckfox_screw(LF_EMPTY_HOLE)
    stopped = [at for at in along(path) if overlap(Pos(*at) * every["bridge"], fourth) > OVERLAP]
    report.add(bool(stopped), "front right hole of the Luckfox: a head there would "
                              + ("stop the bridge board, no screw" if stopped else "let the bridge board pass"))
    head = d.derived()["amp_pcb"] + d.AMP["pcb"] + AMP_SCREW["head_k"] + d.BLOCK[1]
    tool(report, "amp, drawer out", [blade((x, y + d.BLOCK[0], head), (0, 0, 1), BLADE, REACH_OUT)
                                     for x, y in (AMP_PRO_HOLES["rear"], AMP_PRO_HOLES["front"])],
         {n: every[n] for n in DRAWER})
    c, x = JACK_CLAMP, d.JACK["x"]
    at = x - c["left"], d.D - d.E - c["l"] / 2 + d.BLOCK[0], c["screw_z"] + d.BLOCK[1]
    tool(report, "clamp of the jack, UPS module out", [blade(at, (-1, 0, 0), BLADE, REACH_OUT)],
         {n: every[n] for n in DRAWER if n != "ups"})
