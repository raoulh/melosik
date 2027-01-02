"""Printed parts of enclosure A. PARTS lists them; the coordinate system is in hw/README.md."""

import math
from functools import cache, partial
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

    @cache
    def shape(self):
        """The part in its place."""
        return self.build()

    @cache
    def flat(self):
        """The part as printed, not turned to the bed yet."""
        return self.printed() if self.printed else self.shape()


# One entry per printed part of the full version. The STL file is a-<name>.stl.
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

# Printed for the radio without a battery instead of the drawer, its spacer and its key.
MAINS_PARTS = {
    "drawer-mains": Printed(drawer_mains, (-90, 0, 0)),
    "amp-post": Printed(amp_post, (0, 0, 0)),
}

# Options of the body, by the name of its argument, and the parts that leave with each.
OPTIONS = {
    "snooze": ("snooze-pad", "snooze-stop", "snooze-circuit", "snooze-wires", "snooze-switches", "snooze-screws"),
    "light_sensor": ("light-board", "light-wires"),
}
# Bodies printed instead of "body", with the options they leave out.
BODIES = {
    "body-no-snooze": ("snooze",),
    "body-no-light-sensor": ("light_sensor",),
    "body-no-snooze-no-light-sensor": ("snooze", "light_sensor"),
}
PRINTED = PARTS | {name: Printed(partial(body, **dict.fromkeys(options, False)), PARTS["body"].turn)
                   for name, options in BODIES.items()}


def kept(name, solids):
    """What is left of these parts around the body of this name."""
    gone = {part for option in BODIES[name] for part in OPTIONS[option]}
    return {part: solid for part, solid in solids.items() if part not in gone}
