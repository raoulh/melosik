"""Report of the checks, and the distances and volumes they compare."""

from pathlib import Path

import numpy as np

from params import GAP

HW = Path(__file__).resolve().parent.parent
OVERLAP = 0.01  # mm3, noise of the boolean operations


class Report:
    def __init__(self):
        self.failures = 0

    def add(self, good, text):
        self.failures += not good
        print(("ok   " if good else "FAIL ") + text)

    def gap(self, label, a, b, minimum=GAP):
        gap = a.distance_to(b)
        self.add(gap >= minimum - 1e-6, f"{label}: {gap:.2f} mm (minimum {minimum:g})")

    def info(self, text):
        print("     " + text)


def spread(a, b):
    """Distance between two bounding boxes, a cheap lower bound of the real one."""
    p, q = a.bounding_box(), b.bounding_box()
    low = np.maximum(np.array(tuple(p.min)), tuple(q.min))
    high = np.minimum(np.array(tuple(p.max)), tuple(q.max))
    return np.linalg.norm(np.maximum(low - high, 0))


def overlap(a, b):
    common = a & b
    if common is None:
        return 0.0
    return sum(solid.volume for solid in common.solids())
