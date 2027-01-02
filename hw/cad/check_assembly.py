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
from rear import PLATE, amp_seats, jack_flange, radiator_screws, ups_front_holes
from shapes import *  # noqa: F403

STEP = 2.0  # mm, below the depth of any wall or block standing in the way
PASSAGE = 0.7  # mm, least room on a way walked by hand: under it, the error of the print can close it


def leaned(x, y, z):
    """Point or direction given on the upright front panel, once the panel leans back."""
    cos, sin = math.cos(d.TILT), math.sin(d.TILT)
    return x, y * cos + z * sin, z * cos - y * sin


FRONT = leaned(0, -1, 0)  # out of the front panel
SCREEN = ("screen", "screen-adapter", "screen-tail", "screen-tail-deep")
SNOOZE = ("snooze-pad", "snooze-stop", "snooze-circuit", "snooze-wires", "snooze-switches", "snooze-screws")
STANDBY_GROUP = ("standby-circuit", "standby-wires", "standby-switch", "standby-screws", "standby-cap")
CLAMP_GROUP = ("screen-clamp", "clamp-foam", "clamp-heads")
BRIDGE = ("bridge", "button-plug", "rp2040")
USB_LINK = ("usb-joints", "usb-cable", "usb-plug")
CELL_HOLD = ("ups-posts", "cell-plate", "plate-screws")
AMP_SUPPLY = ("amp-fuse", "amp-wires")
AMP_FRONT = ("amp-spacer", "amp-screw-front")
AMP_FIXING = (*AMP_FRONT, "amp-screw-rear")
LF_FIXING = tuple(f"luckfox-screw-{name}" for name in LF_HOLES)
DRAWER = ("drawer", *BRIDGE, *USB_LINK, "ups", *CELL_HOLD, "amp", *AMP_FIXING, *AMP_SUPPLY,
          "luckfox", *LF_FIXING, "luckfox-plug", "jack", "jack-key", "switch")
FLEXIBLE = ("screen-ribbon", "button-wires", "light-wires")

# Blades of the drivers. No driver is chosen yet: sizes assumed, a longer blade only helps.
BLADE = 6.0  # mm, 2 or 2.5 mm hexagon key with its shank; wider than the cap heads, whose way it covers too
REACH_OUT = 100.0  # mm, blade in front of a screw reached from outside
STUBBY = 80.0  # mm, driver under the screws of the top, held inside the emptied bay
BALL_BLADE = 4.0  # mm, ball-ended 2.5 mm key, held up to TILT away from its screw
CLAMP_TRAVEL = 8.0  # mm, length of the screws of the clamp: out of their holes, they turn aside
M3_SUNK = 6.72  # mm, largest countersunk head of ISO 10642: wider than BLADE

# Way out of each group, as successive moves.
WAYS = (
    ("plug of the charger", ("charger-plug",), ((0, 40, 0),)),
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
UPS_OUT = ("UPS", ("ups",), ("drawer", "amp-fuse", "amp", *AMP_FIXING, "jack", "jack-key"),
           ((0, -4.9, 0), (0, 0, 0.8), (0, -60, 1.4), (0, -80, 0)))
UPS_TILT = 1.6  # degrees, about its edge in the slit
# Before it, the plate of the cells slides out between the wires of the amp, all in place, then the
# standoffs come off, their screws out.
PLATE_OUT = ("amp", *AMP_FIXING, *AMP_SUPPLY, "ups", "drawer", *BRIDGE, "luckfox", *LF_FIXING, "jack", "jack-key")
# The bridge board has no room above it to leave the pins of the amp: the two go out as one, with the
# loose spacer. The rear screw is out, and the front one loose: its tip passes where the screws of the
# plate over the cells and the wire above it were, both off first. The lip leaves less than 0.4 mm to lift.
# Those of the Luckfox stay: lifted, the bridge board passes under their heads with less than GAP, but
# more than PASSAGE.
AMP_OUT = ("amp and its bridge board", ("amp", *BRIDGE),
           ("drawer", "ups", "ups-posts", "cell-plate", "amp-fuse", "luckfox", *LF_FIXING, "usb-joints"),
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


def sunk(at, way, length=REACH_OUT):
    """Largest countersunk head and its driver, all the way in: from its seat, at the wide end of the cone.

    Started at the surface of the part, it would miss a bore narrower than the head.
    """
    cone = (M3_SUNK - M3) / 2
    way = Vector(*way).normalized()
    return Plane(origin=Vector(*at), z_dir=way) * (
        Pos(0, 0, -cone / 2) * Cone(M3 / 2, M3_SUNK / 2, cone) + Pos(0, 0, length / 2) * Cylinder(M3_SUNK / 2, length))


def on_face(places, depth):
    return [leaned(x, depth, s) for x, s in places]


def tool(report, label, blades, solids):
    hits = {name for one in blades for name, still in solids.items()
            if spread(one, still) == 0 and overlap(one, still) > OVERLAP}
    report.add(not hits, f"way in of the {label}: {len(blades)} heads and drivers"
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
        "plinth": [("plinth", [sunk((x, y, foot), (0, 0, -1)) for x, y in PLINTH_SCREWS])],
        "loaded drawer": [("drawer", [sunk((x, PLATE, z), (0, 1, 0)) for x, z in DRAWER_SCREWS])],
        "screen clamp": [
            ("clamp, upper row, along the screws",
             [blade(at, axis, BALL_BLADE, 150) for at in on_face(high, clamp)]),
            ("clamp, lower row, level, 9 degrees off the screws",
             [blade(at, (0, 1, 0), BALL_BLADE, 150) for at in on_face(low, off)]),
            ("clamp, heads along the screws",
             [blade(at, axis, CLAMP["head_d"], CLAMP_TRAVEL) for at in on_face(low + high, clamp)])],
        "snooze group": [("snooze pad", [blade((x, y, under), (0, 0, -1), BLADE, STUBBY)
                                         for x, y in snooze.ANCHORS])],
        "standby group": [("standby button", [blade((x, y, standby), (0, 0, -1), BLADE, STUBBY)
                                              for x, y in STANDBY_BOARD["screws"]])],
        "speaker": [("speaker", [blade(at, FRONT, BLADE, REACH_OUT) for at in on_face(
            around_speaker(SPK_BOLT, SPK_SCREWS),
            -d.GASKET - d.SPK["flange_t"] - UNDER_HEAD_T - d.SPK_HEAD["k"])])],
        "chamber back": [
            ("chamber back", [sunk((x, back, z), (0, 1, 0)) for x, z in BACK_SCREWS]),
            ("radiator", [blade((x, flange, z), (0, 1, 0), BLADE, REACH_OUT)
                          for x, z in radiator_screws()])],
    }


def check_cell_plate(report, every):
    """Screws, plate, then standoffs, the amp in place."""
    fixed, top = {n: every[n] for n in PLATE_OUT}, every["plate-screws"].bounding_box().max.Z
    places = [(x, y + d.BLOCK[0]) for x, y in ups_front_holes()]
    drawer = {n: every[n] for n in DRAWER}
    tool(report, "plate of the cells, drawer out",
         [blade((*at, top), (0, 0, 1), M3_SUNK, REACH_OUT) for at in places], drawer)
    seat, slot = d.UPS["z0"] - UPS_SCREW["seat"] + d.BLOCK[1], UPS_RAILS["slot"]
    tool(report, "standoffs of the plate, from under the drawer, anywhere in their slots",
         [sunk((x, y - slot, seat), (0, 0, -1)) + sunk((x, y + slot, seat), (0, 0, -1)) for x, y in places], drawer)
    way_out(report, "bench, plate of the cells", {"plate": every["cell-plate"]},
            {**fixed, "standoffs": every["ups-posts"]}, ((0, -130, 0),))
    way_out(report, "bench, standoffs of the plate", {"standoffs": every["ups-posts"]}, fixed,
            ((0, 0, 0.5), (0, -40, 0)))


def turned_jack(shape, angle):
    """Turned about the axis of the jack."""
    x, z = d.JACK["x"], d.JACK["z"] + d.BLOCK[1]
    return Pos(x, 0, z) * Rot(0, angle, 0) * Pos(-x, 0, -z) * shape


def check_jack(report, every):
    """The key goes out by the place of the UPS module, then the jack by the groove of the key."""
    key, drawer = every["jack-key"], every["drawer"]
    others = {n: every[n] for n in ("drawer", "amp", "amp-fuse")}
    path = ((-20, 0, 0), (0, -140, 0))
    way_out(report, "bench, key of the jack, UPS module out", {"key": key}, {**others, "jack": every["jack"]}, path)
    # Its wires bend: only what is rigid is walked.
    y = jack_flange() - d.JACK["thread"] - d.JACK["smooth"][1]
    rigid = every["jack"] & in_block(box(-FAR, FAR, y, FAR, -FAR, FAR))
    way_out(report, "bench, jack, its key out", {"jack": rigid}, others, ((0, -12, 0), (-25, 0, 0)))
    held = {n: every[n] for n in ("ups", "cell-plate") if overlap(Pos(-2, 0, 0) * key, every[n]) > OVERLAP}
    report.add(len(held) == 2, f"key of the jack, UPS module in: stopped by {' and '.join(held) or 'nothing'}")
    # Its flats look alike: the key must take it either way up, even if the drawing of the jack is wrong.
    room = min(JACK_KEY["flat"], JACK_SEAT["axial"])
    for name, angle in (("one way up", 0), ("turned over", 180)):
        shape = turned_jack(rigid, angle)
        least = min((Pos(*at) * key).distance_to(shape) for at in (np.zeros(3), *along(path[:1])))
        report.add(least > room - 0.01, f"fork of the key slid along the jack, {name}: {least:.2f} mm from it at "
                   f"the tightest, play {room:g}")
    for name, angle in (("one way", 15), ("the other way", -15)):
        report.add(overlap(turned_jack(rigid, angle), key) > OVERLAP,
                   f"jack turned by 15 degrees {name}: stopped by its key")
    for name, move, stop in (("pull", 0.5, drawer), ("push", -0.5, key)):
        report.add(overlap(Pos(0, move, 0) * rigid, stop) > OVERLAP, f"jack under a {name}: stopped at once")
    loss = JACK_SEAT["lip"] + JACK_SEAT["axial"] + JACK_KEY["play"] - d.JACK["ring"]
    report.add(loss <= JACK_SEAT["loss"], f"ring of the jack, pushed onto its key: {loss:.2f} mm below the rear "
               f"face, lost by the plug (at most {JACK_SEAT['loss']:g})")


def check_ways_past(report, solids, changed):
    """The same ways and drivers again, past what another body has of its own."""
    blades = drivers(front.hull())
    for label, names, path in WAYS:
        moving = {name: solids[name] for name in names if name in solids}
        if moving:
            for what, group in blades.get(label, ()):
                tool(report, what, group, changed)
            way_out(report, label, moving, changed, path)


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
    check_cell_plate(report, every)
    check_jack(report, every)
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
    under = d.SHELF2["z0"] - LF_SCREW["head_k"] + d.BLOCK[1]
    # Tray 1 is under these heads: no straight driver, an angled key holds them while the nut turns.
    drop = LF_SCREW["length"] + 0.5
    tool(report, "Luckfox, between the trays, drawer still empty",
         [blade((x, y + d.BLOCK[0], under), (0, 0, -1), BLADE, drop) for x, y in LF_HOLES.values()],
         {"drawer": every["drawer"]})
    way_out(report, "bench, screws of the Luckfox", {n: bare[n] for n in LF_FIXING}, {"drawer": every["drawer"]},
            ((0, 0, -drop), (0, -140, 0)))
    head = d.derived()["amp_pcb"] + d.AMP["pcb"] + AMP_SCREW["head_k"] + d.BLOCK[1]
    tool(report, "amp, drawer out", [blade((x, y + d.BLOCK[0], head), (0, 0, 1), BLADE, REACH_OUT)
                                     for x, y in (AMP_PRO_HOLES["rear"], AMP_PRO_HOLES["front"])],
         {n: every[n] for n in DRAWER})
