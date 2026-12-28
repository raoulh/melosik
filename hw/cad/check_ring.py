"""Wall of the magnetic ring around the pockets of the screw heads and of the magnets."""

from front import SPK_AT
from shapes import *  # noqa: F403

RING_WALL = 1.2  # three lines of a 0.4 mm nozzle: with fewer the pockets print open
RING_COVER = 2.0  # a dark magnet shows through a thinner front


def check_ring(report, parts):
    """Measured on the built part: the air it leaves in front of the flange, once cut out, is the
    outside plus one closed pocket per screw. A pierced wall joins the two."""
    outer, inner, back = d.RING["outer"], d.RING["inner"], d.RING["n1"]
    front = d.FRONT - d.RING["proud"]
    air = face_cyl(*SPK_AT, outer + 20, front - 10, back) - parts["speaker-ring"]
    outside, *pockets = sorted(air.solids(), key=lambda solid: solid.volume, reverse=True)
    report.add(len(pockets) == SPK_SCREWS, f"ring: {len(pockets)} closed pockets for {SPK_SCREWS} screws")
    if not pockets:
        return
    opening = face_cyl(*SPK_AT, inner, front - 10, back)
    ahead = face_cyl(*SPK_AT, outer, front - 10, back) - opening
    around = face_cyl(*SPK_AT, outer + 20, front - 10, back) - face_cyl(*SPK_AT, outer, front - 10, back)
    for label, side in (("opening", opening), ("front", ahead), ("outer edge", around)):
        space = outside & side
        wall = min(pocket.distance_to(space) for pocket in pockets)
        report.add(wall >= RING_WALL - 1e-6,
                   f"ring, wall between its pockets and its {label}: {wall:.2f} mm (minimum {RING_WALL:g})")
    covers = []
    for at in around_speaker(MAGNET_BOLT, SPK_SCREWS):
        space = outside & face_cyl(*at, MAGNET_HOLE["d"], front - 10, back)
        covers.append(min(pocket.distance_to(space) for pocket in pockets))
    report.add(min(covers) >= RING_COVER - 1e-6,
               f"ring, front over its magnets: {min(covers):.2f} mm (minimum {RING_COVER:g})")
