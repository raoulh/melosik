"""Assembly order walked on the solids: every part leaves its place, every screw its driver.

The order is walked backwards, from the closed enclosure to the bare body: what comes out along a
path goes in along the same one.
"""

import numpy as np
from build123d import Vector

import front
import snooze
from controls import standby_level
from fixings import FLOOR
from measure import OVERLAP, overlap, spread
from rear import radiator_screws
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
BRIDGE = ("bridge", "rp2040")
USB_LINK = ("usb-joints", "usb-cable", "usb-plug")
AMP_SUPPLY = ("amp-fuse", "amp-wires")
DRAWER = ("drawer", *BRIDGE, *USB_LINK, "ups", "amp", *AMP_SUPPLY, "luckfox", "jack", "switch")
FLEXIBLE = ("screen-ribbon",)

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
    ("Luckfox and its joints", ("luckfox", "usb-joints"),
     tuple(name for name in DRAWER if name not in USB_LINK), ((0, 0, 40),)),
    # Its plugs are out, and the wires of the amp laid aside.
    ("UPS", ("ups",), ("drawer", "amp-fuse"), ((0, 0, 1), (0, -140, 0))),
)
# The bridge board has no room above it to leave the pins of the amp: the two go out as one.
AMP_OUT = ("amp and its bridge board", ("amp", *BRIDGE),
           ("drawer", "ups", *AMP_SUPPLY, "luckfox", "usb-joints"), ((0, 0, 0.5), (0, -140, 0)))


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
    for label, names, others, path in BENCH:
        way_out(report, f"bench, {label}", {n: every[n] for n in names},
                {n: every[n] for n in others if n not in names}, path)
    label, names, others, path = AMP_OUT
    passage(report, f"bench, {label}", {n: every[n] for n in names}, {n: every[n] for n in others}, path)
