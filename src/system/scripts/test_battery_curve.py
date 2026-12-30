#!/usr/bin/env python3
"""battery_curve.py on discharges made up from a known curve: the curve comes back, and a record
that cannot give one is refused with its reason."""
import contextlib
import io
import os
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.dont_write_bytecode = True
import battery_curve  # noqa: E402

PACK = [8500, 9720, 10200, 10490, 10710, 10900, 11220, 11550, 11840, 12070, 12260]
MAH = 2600
START = 1_766_900_000
SETTLE = 900


def voltage(left):
    """The pack at this part of its charge, from 0 to 1."""
    tenth = min(int(left * 10), 9)
    return PACK[tenth] + (PACK[tenth + 1] - PACK[tenth]) * (left * 10 - tenth)


def record(load=lambda hours: -250, stop=0.0, head=()):
    """`head`, a voltage still falling, then the pack down to `stop`."""
    lines = [f"{START + 30 * i} {mv} {ma} 255" for i, (mv, ma) in enumerate(head)]
    t = START + 30 * len(head)
    for i in range(SETTLE // 30):
        lines.append(f"{t} {12500 - 8 * i} {load(0)} 255")
        t += 30
    begin, left = t, 1.0
    while left > stop:
        ma = load((t - begin) / 3600)
        lines.append(f"{t} {round(voltage(left))} {ma} 255")
        left += ma * 30 / 3600 / MAH
        t += 30
    lines.append(f"{t} {round(voltage(stop))} {ma} 255")
    return lines


def run(lines, *options):
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "discharge.txt")
        with open(path, "w") as f:
            f.write("\n".join(lines) + "\n")
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = battery_curve.main([path, *options])
        return code, out.getvalue(), err.getvalue()


def peaks(lines):
    """A peak of the amplifier on two readings in a row out of twenty."""
    lines = list(lines)
    for i in range(20, len(lines) - 20):
        if i % 20 < 2:
            t, mv, _, light = lines[i].split()
            lines[i] = f"{t} {int(mv) - 600} -1500 {light}"
    return lines


def edited(lines, at, line):
    return lines[:at] + [line] + lines[at + 1:]


def main():
    failed = []

    def gives(name, lines, expected, *options, within=5, says="", never="\0"):
        code, out, err = run(lines, *options)
        steps = [int(v) for v in out.partition("[")[2].partition("]")[0].split(",") if v.strip()]
        near = len(steps) == 11 and all(abs(a - b) <= within for a, b in zip(steps, expected))
        if code or not near or says not in err or never in err:
            failed.append(f"{name}: {code} {out}{err}")

    def refused(name, lines, says):
        code, out, err = run(lines)
        if code != 1 or out or says not in err:
            failed.append(f"{name}: {code} {out}{err}")

    plain = record()
    gives("even load", plain, PACK, says="mAh")
    # Half the time at three times the current: a curve over the time would be far off.
    gives("bright then dim", record(lambda hours: -600 if hours < 2 else -200), PACK)
    gives("starts on mains", record(head=[(12512, -9)] * 20), PACK, never="already discharges")
    gives("starts in discharge", plain, PACK, says="already discharges")
    gives("starts charging", record(head=[(12400, 1600)] * 20), PACK)
    # The charge of the peaks is counted, their voltage is not.
    gives("amplifier peaks", peaks(plain), PACK, within=60)
    gives("half a line at the end", plain + [plain[-1][:12]], PACK)
    gives("goes on under the bound", plain + [
        f"{int(plain[-1].split()[0]) + 30 * i} {PACK[0] - 40 * i} -250 255" for i in range(1, 9)
    ], PACK)
    cut = [round(voltage(0.1 + 0.09 * tenth)) for tenth in range(11)]
    gives("the module cuts first", record(stop=0.1), cut, says="right only if the module cut")
    # Two readings are 10 mV apart there, and 0 % is the first one under the bound.
    gives("another bound", plain, cut, "--empty", str(round(voltage(0.1))), within=10)

    middle = len(plain) // 2
    t, mv, ma, light = plain[middle].split()
    refused("never discharges", [f"{START + 30 * i} 12512 -12 255" for i in range(100)],
            "never discharges")
    refused("empty", [], "never discharges")
    refused("short", plain[:12], "too short")
    refused("garbage", edited(plain, middle, "12 volts"), f"line {middle + 1}: not a time")
    refused("clock set back", edited(plain, middle, f"{int(t) - 3600} {mv} {ma} {light}"),
            f"line {middle + 1}: -")
    refused("hole", plain[:middle] + plain[middle + 20:], "s after the line before it")
    late = [" ".join([str(int(line.split()[0]) + 7200), *line.split()[1:]]) for line in plain[10:]]
    refused("clock set forward while it settles", plain[:10] + late,
            "line 11: 7230 s after the line before it")
    back = [f"{line.split()[0]} 12400 1600 255" for line in plain[10:20]]
    refused("charger plugged while it settles", plain[:10] + back + plain[20:],
            "line 11: no longer discharging")
    plugged = [f"{int(t) + 30 * i} 11900 1600 255" for i in range(40)]
    refused("charger plugged", plain[:middle] + plugged, "no longer discharging")
    refused("uneven load", record(lambda hours: -250)[:middle] + [
        " ".join([line.split()[0], str(int(line.split()[1]) + 700), *line.split()[2:]])
        for line in plain[middle:]
    ], "the load changed too much")

    code, _, err = run(plain, "--settle", "999999")
    if code != 1 or "too short" not in err:
        failed.append(f"settles for longer than the record: {code} {err}")

    for line in failed:
        print(f"FAILED: {line}")
    if failed:
        return 1
    print("battery curve fixtures: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
