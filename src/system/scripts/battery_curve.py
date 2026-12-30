#!/usr/bin/env python3
"""The curve_mv of [battery] from the record of one full discharge.
usage: battery_curve.py <record> [--settle <seconds>] [--empty <mV>]

One reading per line: time in seconds, mV, mA (negative while discharging), then anything.
100 % is the first reading once the pack has been under load for --settle seconds, 0 % the
first one at --empty or the last of the record. How to make the record:
docs/software/system.md, "Discharge curve of the battery".
"""
import argparse
import statistics
import sys

# The bound of the app: closer to zero is the offset of the gauge.
DISCHARGING_MA = -50
# A longer hole hides what the pack gave, or is a clock that was set.
MAX_GAP_S = 300
# Readings on each side of the median: a peak of the amplifier pulls down one or two in a row.
SIDE = 2


class Bad(Exception):
    pass


def parse(text):
    lines = [(n, line) for n, line in enumerate(text.splitlines(), 1) if line.strip()]
    readings = []
    for n, line in lines:
        try:
            seconds, mv, ma = (int(field) for field in line.split()[:3])
        except ValueError:
            if n == lines[-1][0]:
                break  # half written when the power went
            raise Bad(f"line {n}: not a time, mV and mA: {line!r}") from None
        readings.append((n, seconds, mv, ma))
    return readings


def median(values):
    """The window shrinks at both ends, so that the first and last values stay their own."""
    last = len(values) - 1
    sides = [min(SIDE, i, last - i) for i in range(len(values))]
    return [statistics.median(values[i - s:i + s + 1]) for i, s in enumerate(sides)]


def discharge(readings, settle_s, empty_mv):
    """The part of the record between 100 % and 0 %: line, time, smoothed mV, mA."""
    mvs = median([r[2] for r in readings])
    mas = median([r[3] for r in readings])
    loaded_at = next((r[1] for r, ma in zip(readings, mas) if ma < DISCHARGING_MA), None)
    if loaded_at is None:
        raise Bad("the pack never discharges in this record")
    kept = []
    before = None
    for (n, seconds, _, ma), mv, smooth_ma in zip(readings, mvs, mas):
        if before is None and smooth_ma >= DISCHARGING_MA:
            continue
        if smooth_ma >= DISCHARGING_MA:
            raise Bad(f"line {n}: no longer discharging; keep one discharge only")
        if before is not None and not 0 < seconds - before <= MAX_GAP_S:
            raise Bad(f"line {n}: {seconds - before} s after the line before it")
        before = seconds
        if seconds < loaded_at + settle_s:
            continue
        kept.append((n, seconds, mv, ma))
        if mv <= empty_mv:
            break
    if len(kept) < 11:
        raise Bad("too short a discharge")
    return kept


def curve(kept):
    """The voltage at each tenth of the charge given, 0 % first, and that charge in mAh."""
    given = [0.0]
    for (_, t0, _, ma0), (_, t1, _, ma1) in zip(kept, kept[1:]):
        given.append(given[-1] - (ma0 + ma1) / 2 * (t1 - t0) / 3600)
    total = given[-1]
    steps = []
    for tenth in range(11):
        at = total * (10 - tenth) / 10
        i = next((i for i, g in enumerate(given) if g >= at), len(given) - 1)
        i = max(i, 1)
        span = given[i] - given[i - 1]
        part = (at - given[i - 1]) / span if span else 0
        steps.append(round(kept[i - 1][2] + (kept[i][2] - kept[i - 1][2]) * part))
    for tenth in range(10):
        if steps[tenth] >= steps[tenth + 1]:
            raise Bad(f"{steps[tenth]} mV at {tenth * 10} % and {steps[tenth + 1]} mV at "
                      f"{tenth * 10 + 10} %: the load changed too much, record at an even one")
    return steps, total


def main(argv):
    parser = argparse.ArgumentParser(description="curve_mv from the record of a discharge")
    parser.add_argument("record")
    parser.add_argument("--settle", type=int, default=900)
    parser.add_argument("--empty", type=int, default=8500)
    args = parser.parse_args(argv)
    try:
        with open(args.record, errors="replace") as f:
            readings = parse(f.read())
        kept = discharge(readings, args.settle, args.empty)
        steps, total = curve(kept)
    except (OSError, Bad) as e:
        print(f"{args.record}: {e}", file=sys.stderr)
        return 1
    print(f"lines {kept[0][0]} to {kept[-1][0]}, {(kept[-1][1] - kept[0][1]) / 3600:.1f} h, "
          f"{total:.0f} mAh", file=sys.stderr)
    if readings[0][3] < DISCHARGING_MA:
        print("already discharges at the first line: right only if the pack was full there",
              file=sys.stderr)
    if kept[-1][2] > args.empty:
        print(f"ends at {kept[-1][2]:.0f} mV, above {args.empty}: right only if the module "
              "cut there", file=sys.stderr)
    print(f"curve_mv = {steps}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
