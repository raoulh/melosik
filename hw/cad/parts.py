"""Printed parts of enclosure A. PARTS lists them; the coordinate system is in hw/README.md."""

import math
from typing import Callable, NamedTuple

from controls import standby_cap
from front import body, face, hull, screen_clamp, speaker_ring
from mains import amp_post, drawer_mains
from rear import amp_spacer, chamber_back, drawer, jack_key, plinth, rear_cap
from shapes import *  # noqa: F403
from snooze import snooze_pad, snooze_stop


class Printed(NamedTuple):
    build: Callable
    turn: tuple  # rotation about X, Y, Z that puts the printed-down face on the bed
    printed: Callable | None = None  # shape as printed, when the assembly bends the part

    def flat(self):
        """The part as printed, not turned to the bed yet."""
        return (self.printed or self.build)()


# One entry per printed part. The STL file is a-<name>.stl.
PARTS = {
    "body": Printed(body, (90 + math.degrees(d.TILT), 0, 0)),
    "face": Printed(face, (math.degrees(d.TILT) - 90, 0, 0)),
    "speaker-ring": Printed(speaker_ring, (math.degrees(d.TILT) - 90, 0, 0)),
    "screen-clamp": Printed(screen_clamp, (math.degrees(d.TILT) - 90, 0, 0)),
    "chamber-back": Printed(chamber_back, (-90, 0, 0)),
    "drawer": Printed(drawer, (-90, 0, 0)),
    "amp-spacer": Printed(amp_spacer, (0, 0, 0)),
    "jack-key": Printed(jack_key, (-90, 0, 0)),
    "rear-cap": Printed(rear_cap, (-90, 0, 0)),
    "plinth": Printed(plinth, (0, 0, 0)),
    "snooze-pad": Printed(lambda: snooze_pad(hull()), (0, 0, 0), lambda: snooze_pad(hull(), bend=0)),
    "snooze-stop": Printed(lambda: snooze_stop(hull()), (0, 0, 0)),
    "standby-cap": Printed(lambda: standby_cap(hull()), (0, 0, 0)),
}

# Printed for the radio without a battery instead of the drawer and its spacer. Two posts: one file, twice.
MAINS_PARTS = {
    "drawer-mains": Printed(drawer_mains, (-90, 0, 0)),
    "amp-post": Printed(amp_post, (0, 0, 0)),
}
