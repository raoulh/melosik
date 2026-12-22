#!/usr/bin/env python3
"""Lumped-parameter simulation of the RS100-4 and the DMA105-PR in the chamber of enclosure A.

Usage:
    python3 hw/acoustics/speaker_box.py                    # prints the tables of docs/hardware/audio.md
    python3 hw/acoustics/speaker_box.py --check            # analytical cases and protection, error on a gap
    python3 hw/acoustics/speaker_box.py --plot DIR         # writes the PNG curves (needs matplotlib)
    python3 hw/acoustics/speaker_box.py --set box.volume=1.05e-3 [...]   # replaces a parameter

Standard library only, except --plot: see hw/README.md for its container.

Low-frequency model: rigid pistons, one air spring, half-space radiation at 1 m. It holds up to
about 500 Hz; above, the cone breaks up and the enclosure is no longer small.
SI units everywhere. Velocities are positive outwards; levels and voltages are RMS,
excursions are peak values, one way.
"""
import argparse
import cmath
import contextlib
import math
import os
import sys

RHO = 1.204  # kg/m3, dry air at 20 degC
C = 343.2    # m/s, same

# DATS measurement of Dayton (RS100-4_dats.txt in its measurement archive); the datasheet gives
# the same values rounded. Sd and Xmax come from the datasheet.
DRIVER = dict(re=2.96, le=0.28e-3, fs=84.79, qms=2.550, mms=4.25e-3, bl=3.18, sd=35.3e-4,
              xmax=4.0e-3)
# Dayton datasheet, "passive only with no additional mass added".
RADIATOR = dict(fs=37.9, qms=7.80, mms=29.3e-3, sd=54.1e-4, xmax=9.0e-3)
# volume: net chamber printed by hw/enclosure-a/plan.py. ql: estimated leakage Q, no
# measurement; audio.md gives what the result owes to it.
BOX = dict(volume=1.12e-3, ql=10.0)
SEALED_VOLUME = 0.80e-3  # enclosure 100 mm deep, no radiator
PARTS = dict(driver=DRIVER, radiator=RADIATOR, box=BOX)

# Values published next to those above, used only to cross-check them.
PUBLISHED = dict(qes=0.66, qts=0.53, vas=1.45e-3, cms=0.83e-3, vd=14.1e-6,
                 pr_cms=0.60e-3, pr_rms=0.90, pr_vas=2.5e-3, pr_vd=48.7e-6)
# Free-air impedance measured by Dayton (RS100-4.zma): frequency, ohms.
MEASURED_Z = [(40.317, 4.606), (60.408, 7.794), (69.792, 10.695), (85.43, 14.341),
              (98.701, 11.492), (120.816, 7.33), (197.403, 3.978)]

NOMINAL_OHMS = 4.0
SUPPLY = 12.0
BATTERY_LOW, BATTERY_FULL = 9.0, 12.6
AMP_POWERS = (14.0, 18.0)  # W into 4 ohms at 12 V: Amp4 datasheet, AMP Pro by calculation

# Recommendation of docs/hardware/audio.md: kg on the radiator, then a Butterworth of order 4 as
# two second-order sections (Hz, Q).
ADDED_MASS = 0.0
HIGHPASS = ((60.0, 0.5412), (60.0, 1.3066))


def tuning(added, volume=None):
    """Resonance of the radiator on the chamber air and its own suspension."""
    pr = RADIATOR
    stiffness = pr["mms"] * (2 * math.pi * pr["fs"]) ** 2
    stiffness += RHO * C * C * pr["sd"] ** 2 / (volume or BOX["volume"])
    return math.sqrt(stiffness / (pr["mms"] + added)) / (2 * math.pi)


def vas_qts():
    """Vas and Qts of the speaker, from its mechanical parameters."""
    d = DRIVER
    w = 2 * math.pi * d["fs"]
    cms = 1 / (w * w * d["mms"])
    qes = w * d["mms"] * d["re"] / d["bl"] ** 2
    return RHO * C * C * d["sd"] ** 2 * cms, d["qms"] * qes / (d["qms"] + qes)


def suspension(part, added=0.0):
    """Mass, compliance and resistance: the added mass changes neither of the last two."""
    w = 2 * math.pi * part["fs"]
    return part["mms"] + added, 1 / (w * w * part["mms"]), w * part["mms"] / part["qms"]


def highpass(f, sections):
    """Gain of a cascade of second-order high-pass sections, each (frequency, Q)."""
    gain = 1.0
    for freq, q in sections:
        s = 1j * f / freq
        gain *= s * s / (s * s + s / q + 1)
    return gain


def solve(f, volts=1.0, added=0.0, volume=None, sealed=False, hp=(), ql=None, le=None,
          free_air=False, lossless=False, held=False):
    """State of the system at f. added: kg on the radiator. hp: high-pass sections.

    held: radiator blocked by hand. Same chamber as with it moving, so the same leak, whereas
    Ql of a sealed box refers to its own resonance.
    """
    w = 2 * math.pi * f
    d = DRIVER
    volume = volume or BOX["volume"]
    ql = ql or BOX["ql"]
    m, cms, rms = suspension(d)
    mp, cmp_, rmp = suspension(RADIATOR, added)
    cab = volume / (RHO * C * C)
    if sealed:
        vas, _ = vas_qts()
        fbox = d["fs"] * math.sqrt(1 + vas / volume)
    else:
        fbox = tuning(added, volume)
    leak = 2 * math.pi * fbox * cab / ql
    if lossless:
        rms = rmp = leak = 0.0
    zp = rmp + 1j * w * mp + 1 / (1j * w * cmp_)
    zd = rms + 1j * w * m + 1 / (1j * w * cms)
    y = leak + 1j * w * cab + (0 if sealed or held else RADIATOR["sd"] ** 2 / zp)
    load = zd if free_air else zd + d["sd"] ** 2 / y
    z = d["re"] + 1j * w * (d["le"] if le is None else le) + d["bl"] ** 2 / load
    v = volts * highpass(f, hp)
    i = v / z
    u = d["bl"] * i / load
    p = 0 if free_air else -d["sd"] * u / y
    up = 0 if sealed or held or free_air else RADIATOR["sd"] * p / zp
    flow = d["sd"] * u + RADIATOR["sd"] * up + leak * p
    pressure = RHO * w * abs(flow) / (2 * math.pi)
    return dict(v=v, i=i, z=z, u=u, up=up, p=p, flow=flow, rms=rms, rmp=rmp, leak=leak,
                spl=20 * math.log10(max(pressure, 1e-12) / 20e-6),
                x=math.sqrt(2) * abs(u) / w, xp=math.sqrt(2) * abs(up) / w)


def grid(lo=15.0, hi=500.0, per_octave=96):
    n = int(math.log2(hi / lo) * per_octave)
    return [lo * 2 ** (k / per_octave) for k in range(n + 1)]


def volts_for(power):
    return math.sqrt(power * NOMINAL_OHMS)


def peak(key, lo=15.0, hi=500.0, **kw):
    """Largest value of one output and its frequency."""
    return max((solve(f, **kw)[key], f) for f in grid(lo, hi))


def max_power(**kw):
    """Sine power into the nominal load at which the speaker, or the radiator, reaches Xmax."""
    kw = dict(kw, volts=1.0)
    x, f = peak("x", **kw)
    xp, fp = peak("xp", **kw)
    limits = [((DRIVER["xmax"] / x) ** 2 / NOMINAL_OHMS, "speaker", f)]
    if xp:
        limits.append(((RADIATOR["xmax"] / xp) ** 2 / NOMINAL_OHMS, "radiator", fp))
    return min(limits)


def response(**kw):
    """Level at 300 Hz, F3 and F10 relative to it, highest bump below it."""
    curve = [(f, solve(f, volts=2.83, **kw)["spl"]) for f in grid(15, 300)]
    ref = curve[-1][1]

    def corner(drop):
        for (f0, a), (f1, b) in zip(curve[::-1][1:], curve[::-1]):
            if a < ref - drop:
                return f0 + (f1 - f0) * (ref - drop - a) / (b - a)
        return float("nan")

    top, ftop = max((s, f) for f, s in curve)
    return dict(ref=ref, f3=corner(3), f10=corner(10), bump=top - ref, fbump=ftop)


@contextlib.contextmanager
def replaced(part, **values):
    """Runs a block with other values of a part."""
    kept = dict(part)
    part.update(values)
    try:
        yield
    finally:
        part.update(kept)


def scaled(part, mass=1.0, compliance=1.0):
    """fs and Qms of a part whose mass or compliance is off by a factor, same resistance."""
    return dict(mms=part["mms"] * mass, fs=part["fs"] / math.sqrt(mass * compliance),
                qms=part["qms"] * math.sqrt(mass / compliance))


def biquad(freq, q, rate):
    """Coefficients of a high-pass section by the bilinear transform, a0 = 1."""
    w = 2 * math.pi * freq / rate
    alpha, cos = math.sin(w) / (2 * q), math.cos(w)
    b0 = (1 + cos) / 2 / (1 + alpha)
    return dict(b0=b0, b1=-2 * b0, b2=b0, a1=-2 * cos / (1 + alpha), a2=(1 - alpha) / (1 + alpha))


def impedance_marks(**kw):
    """Lower peak, minimum and upper peak of the impedance: (Hz, ohms) each."""
    curve = [(f, abs(solve(f, **kw)["z"])) for f in grid(15, 250, 384)]
    found = [b for a, b, c in zip(curve, curve[1:], curve[2:]) if (b[1] - a[1]) * (c[1] - b[1]) < 0]
    return found[:3]


def midpoint(ohms, **kw):
    """Middle of the two frequencies where the impedance crosses this value around its minimum."""
    curve = [(f, abs(solve(f, **kw)["z"])) for f in grid(15, 250, 384)]
    bottom = impedance_marks(**kw)[1][0]
    below = max(f for f, z in curve if f < bottom and z > ohms)
    above = min(f for f, z in curve if f > bottom and z > ohms)
    return (below + above) / 2


def spl_cells(freqs, **kw):
    return ["%.1f" % solve(f, volts=2.83, **kw)["spl"] for f in freqs]


def table(title, header, rows):
    print("\n%s\n" % title)
    print("| %s |" % " | ".join(header))
    print("|%s" % ("---|" * len(header)))
    for row in rows:
        print("| %s |" % " | ".join(str(cell) for cell in row))


def consistency():
    """(name, published, recomputed from the other parameters)."""
    d, pr = DRIVER, RADIATOR
    vas, qts = vas_qts()
    _, cms, _ = suspension(d)
    _, pr_cms, pr_rms = suspension(pr)
    fs = lambda m, c: 1 / (2 * math.pi * math.sqrt(m * c))
    return [
        ("RS100-4 Fs from Mms and Cms (Hz)", d["fs"], fs(d["mms"], PUBLISHED["cms"])),
        ("RS100-4 Cms from Fs and Mms (mm/N)", PUBLISHED["cms"] * 1e3, cms * 1e3),
        ("RS100-4 Vas from Cms and Sd (L)", PUBLISHED["vas"] * 1e3, vas * 1e3),
        ("RS100-4 Qes from Re, Bl, Mms (-)", PUBLISHED["qes"],
         2 * math.pi * d["fs"] * d["mms"] * d["re"] / d["bl"] ** 2),
        ("RS100-4 Qts from Qms and Qes (-)", PUBLISHED["qts"], qts),
        ("RS100-4 Vd from Sd and Xmax (cm3)", PUBLISHED["vd"] * 1e6, d["sd"] * d["xmax"] * 1e6),
        ("DMA105-PR Fs from Mms and Cms (Hz)", pr["fs"], fs(pr["mms"], PUBLISHED["pr_cms"])),
        ("DMA105-PR Rms from Fs, Mms, Qms (kg/s)", PUBLISHED["pr_rms"], pr_rms),
        ("DMA105-PR Vas from Cms and Sd (L)", PUBLISHED["pr_vas"] * 1e3,
         RHO * C * C * pr["sd"] ** 2 * pr_cms * 1e3),
        ("DMA105-PR Vd from Sd and Xmax (cm3)", PUBLISHED["pr_vd"] * 1e6,
         pr["sd"] * pr["xmax"] * 1e6),
    ]


FREQS = (50, 60, 70, 80, 100, 150)
SPL_HEADER = ["%d Hz" % f for f in FREQS]
SEALED = dict(sealed=True, volume=SEALED_VOLUME)


def limit(**kw):
    power, part, f = max_power(**kw)
    return "%.1f W (%s, %.0f Hz)" % (power, part, f)


def variant(name, **kw):
    r = response(**kw)
    fb = "-" if kw.get("sealed") else "%.1f" % tuning(kw.get("added", 0.0), kw.get("volume"))
    return [name, fb, limit(**kw), "%.0f" % r["f3"], "%.0f" % r["f10"]] + spl_cells(FREQS, **kw)


VARIANT_HEADER = ["Variant", "Fb (Hz)", "Power at Xmax", "F3 (Hz)", "F10 (Hz)"] + SPL_HEADER


def sensitivities():
    """Variants of the recommendation: (name, part, replaced values, added mass)."""
    d, pr, box = DRIVER, RADIATOR, BOX
    lighter = [scaled(pr, mass=(pr["mms"] - g) / pr["mms"]) for g in (5e-3, 10e-3)]
    return [
        ("nominal", box, {}, 0.0),
        ("net volume -10 %", box, dict(volume=box["volume"] * 0.9), 0.0),
        ("net volume +10 %", box, dict(volume=box["volume"] * 1.1), 0.0),
        ("leakage Ql 5", box, dict(ql=5.0), 0.0),
        ("leakage Ql 20", box, dict(ql=20.0), 0.0),
        ("radiator Qms halved", pr, dict(qms=pr["qms"] / 2), 0.0),
        ("radiator compliance -20 %", pr, scaled(pr, compliance=0.8), 0.0),
        ("radiator compliance +20 %", pr, scaled(pr, compliance=1.2), 0.0),
        ("speaker compliance -20 %", d, scaled(d, compliance=0.8), 0.0),
        ("speaker compliance +20 %", d, scaled(d, compliance=1.2), 0.0),
        ("radiator 5 g lighter", pr, lighter[0], 0.0),
        ("same, 5 g added back", pr, lighter[0], 5e-3),
        ("radiator 10 g lighter", pr, lighter[1], 0.0),
        ("same, 10 g added back", pr, lighter[1], 10e-3),
    ]


def print_tables():
    table("Published values against each other", ["Relation", "Published", "Recomputed", "Gap"],
          [[n, "%.4g" % a, "%.4g" % b, "%+.1f %%" % (100 * (b / a - 1))]
           for n, a, b in consistency()])

    masses = (0, 5, 10, 15, 20, 30)
    table("Added mass, no filter, SPL in dB at 2.83 V", VARIANT_HEADER,
          [variant("+%d g" % g, added=g * 1e-3) for g in masses]
          + [variant("sealed 0.8 L", **SEALED), variant("sealed 1.12 L", sealed=True)])
    table("Added mass, recommended filter", VARIANT_HEADER,
          [variant("+%d g" % g, added=g * 1e-3, hp=HIGHPASS) for g in masses]
          + [variant("sealed 0.8 L", hp=HIGHPASS, **SEALED),
             variant("sealed 1.12 L", sealed=True, hp=HIGHPASS)])

    filters = [("none", ())]
    filters += [("order 2, %d Hz, Q 0.707" % f, ((f, 0.7071),)) for f in (60, 65, 70)]
    filters += [("order 4 Butterworth, %d Hz" % f, tuple((f, q) for _, q in HIGHPASS))
                for f in (50, 55, 60, 65)]
    table("High-pass, %g g added" % (ADDED_MASS * 1e3), VARIANT_HEADER,
          [variant(n, added=ADDED_MASS, hp=hp) for n, hp in filters])

    rows = []
    for p in AMP_POWERS:
        for supply in (BATTERY_FULL, SUPPLY, BATTERY_LOW):
            power = p * (supply / SUPPLY) ** 2
            row = ["%g W at 12 V" % p, "%g V" % supply, "%.1f" % power]
            for kw in (dict(added=ADDED_MASS), dict(added=ADDED_MASS, hp=HIGHPASS), SEALED):
                for key in ("x", "xp"):
                    if key == "x" or not kw.get("sealed"):
                        row.append("%.1f" % (peak(key, volts=volts_for(power), **kw)[0] * 1e3))
            at70 = solve(70, volts=volts_for(power), added=ADDED_MASS, hp=HIGHPASS)["spl"]
            rows.append(row + ["%.0f" % at70])
    table("Peak excursion in mm, one way", ["Amp", "Supply", "Power (W)", "speaker, no filter",
          "radiator, no filter", "speaker, filter", "radiator, filter", "speaker, sealed 0.8 L",
          "SPL at 70 Hz, filter (dB)"], rows)

    rows = []
    for g in (0, 5e-3, 10e-3):
        with replaced(RADIATOR, **scaled(RADIATOR, mass=1 - g / RADIATOR["mms"])):
            for p in AMP_POWERS:
                for supply in (BATTERY_FULL, SUPPLY):
                    power = p * (supply / SUPPLY) ** 2
                    rows.append(["%g g" % (g * 1e3), "%g V" % supply, "%.1f" % power]
                                + ["%.2f" % (peak(key, volts=volts_for(power), hp=HIGHPASS)[0] * 1e3)
                                   for key in ("x", "xp")])
    table("Peak excursion in mm with the recommended filter, radiator lighter than its datasheet",
          ["Missing mass", "Supply", "Power (W)", "speaker", "radiator"], rows)

    rows = []
    for name, part, values, added in sensitivities():
        with replaced(part, **values):
            rows.append(variant(name, added=added, hp=HIGHPASS))
    table("Sensitivity of the recommendation", VARIANT_HEADER, rows)

    rows = []
    for name, part, values, added in sensitivities():
        with replaced(part, **values):
            marks = impedance_marks(added=added)
            rows.append([name, "%.1f" % tuning(added)]
                        + ["%.0f Hz, %.1f ohm" % mark for mark in marks]
                        + ["%.0f Hz" % midpoint(5.0, added=added)])
    top = max((abs(solve(f, held=True)["z"]), f) for f in grid(60, 250, 384))
    rows.append(["radiator held still", "-", "-", "-", "%.0f Hz, %.1f ohm" % top[::-1], "-"])
    table("Impedance landmarks", ["Case", "Fb (Hz)", "Lower peak", "Minimum", "Upper peak",
          "Midpoint at 5 ohm"], rows)

    rows = [["%g" % rate, "%g Hz, Q %.4f" % section] + ["%.12f" % c for c in biquad(*section, rate).values()]
            for rate in (44100, 48000) for section in HIGHPASS]
    table("Recommended filter: y = b0 x + b1 x1 + b2 x2 - a1 y1 - a2 y2",
          ["Rate", "Section", "b0", "b1", "b2", "a1", "a2"], rows)


def checks():
    """(name, value, expected, relative tolerance)."""
    out = [("published values: " + n, b, a, 0.02) for n, a, b in consistency()]
    out += [("free-air impedance at %.0f Hz against the Dayton measurement" % f,
             abs(solve(f, free_air=True)["z"]), z, 0.04) for f, z in MEASURED_Z]

    # Le and the leak are left out: the textbook formulas ignore them.
    ideal = dict(sealed=True, le=0.0, ql=1e9)
    for volume in (SEALED_VOLUME, BOX["volume"]):
        ratio = math.sqrt(1 + PUBLISHED["vas"] / volume)
        fc = DRIVER["fs"] * ratio
        label = "sealed %.2f L: " % (volume * 1e3)
        _, f = max((abs(solve(f, volume=volume, **ideal)["z"]), f) for f in grid(60, 300, 1200))
        out.append((label + "Fc = Fs sqrt(1 + Vas/Vb)", f, fc, 0.01))
        # In a second-order high-pass the gain at Fc, relative to the passband, is Qtc.
        qtc = abs(solve(f, volume=volume, **ideal)["flow"]) * f
        qtc /= abs(solve(1e5, volume=volume, **ideal)["flow"]) * 1e5
        out.append((label + "Qtc = Qts sqrt(1 + Vas/Vb)", qtc, PUBLISHED["qts"] * ratio, 0.02))

    fb = RADIATOR["fs"] * math.sqrt(1 + PUBLISHED["pr_vas"] / BOX["volume"])
    still = min(grid(40, 120, 2400), key=lambda f: abs(solve(f, lossless=True)["u"]))
    out.append(("cone stands still at Fb = Fp sqrt(1 + Vap/Vb)", still, fb, 0.01))

    # The suspension of the radiator takes its share of the pressure, so the offset is complete
    # only when it is slack; with a leak, the total output also vanishes towards 0 Hz.
    share = PUBLISHED["pr_vas"] / (PUBLISHED["pr_vas"] + BOX["volume"])
    opposed = lambda s: -(RADIATOR["sd"] * s["up"] / (DRIVER["sd"] * s["u"])).real
    out.append(("1 Hz, lossless: radiator over speaker volume velocity",
                opposed(solve(1.0, lossless=True)), share, 0.01))
    with replaced(RADIATOR, fs=1e-3):
        out.append(("same, slack radiator suspension", opposed(solve(1.0, lossless=True)), 1.0, 0.001))
    s = solve(0.01)
    out.append(("0.01 Hz, leak: total over speaker volume velocity, plus 1",
                1 + abs(s["flow"]) / (DRIVER["sd"] * abs(s["u"])), 1.0, 0.002))

    for lossless in (True, False):
        gap = 0.0
        for f in grid(5, 500, 12):
            s = solve(f, lossless=lossless)
            spent = DRIVER["re"] * abs(s["i"]) ** 2 + s["rms"] * abs(s["u"]) ** 2
            spent += s["rmp"] * abs(s["up"]) ** 2 + s["leak"] * abs(s["p"]) ** 2
            drawn = (s["v"] * s["i"].conjugate()).real
            gap = max(gap, abs(spent / drawn - 1))
        out.append(("energy balance, 5 to 500 Hz, %s: spent over drawn"
                    % ("lossless" if lossless else "with losses"), 1 + gap, 1.0, 1e-9))

    for freq, q in HIGHPASS:
        c = biquad(freq, q, 48000)
        z = cmath.exp(-2j * math.pi * 60 / 48000)
        digital = (c["b0"] + c["b1"] * z + c["b2"] * z * z) / (1 + c["a1"] * z + c["a2"] * z * z)
        out.append(("biquad Q %.4f at 60 Hz against its analog model" % q,
                    abs(digital), abs(highpass(60, ((freq, q),))), 0.001))
    return out


def run_checks():
    failed = 0
    for name, value, expected, tolerance in checks():
        ok = abs(value / expected - 1) <= tolerance
        failed += not ok
        print("%s  %-68s %10.5g  expected %.5g +/- %g %%"
              % ("ok  " if ok else "FAIL", name, value, expected, tolerance * 100))
    power, part, f = max_power(added=ADDED_MASS, hp=HIGHPASS)
    for p in AMP_POWERS:
        p *= (BATTERY_FULL / SUPPLY) ** 2
        ok = power >= p
        failed += not ok
        print("%s  %.1f W (full battery) holds below Xmax with the recommended filter: %.1f W (%s, %.0f Hz)"
              % ("ok  " if ok else "FAIL", p, power, part, f))
    print("%d failed" % failed if failed else "all checks passed")
    return 1 if failed else 0


BLUE, ORANGE, AQUA = "#257de0", "#f47230", "#00b894"
INK, MUTED, GRID = "#191919", "#666666", "#e7e7e7"


def plot(folder):
    from matplotlib import ticker
    from matplotlib.figure import Figure

    radiator = dict(added=ADDED_MASS)
    filtered = dict(radiator, hp=HIGHPASS)
    hp_name = "%g Hz order-%d high-pass" % (HIGHPASS[0][0], 2 * len(HIGHPASS))

    def frame(ax, title, ylabel, ylim, lo, hi):
        ax.set_xscale("log")
        ax.set_xlim(lo, hi)
        ax.set_ylim(*ylim)
        ticks = [t for t in (20, 30, 40, 50, 60, 80, 100, 150, 200, 300, 500) if lo <= t <= hi]
        ax.xaxis.set_major_locator(ticker.FixedLocator(ticks))
        ax.xaxis.set_major_formatter(ticker.FixedFormatter([str(t) for t in ticks]))
        ax.xaxis.set_minor_locator(ticker.NullLocator())
        ax.grid(color=GRID, linewidth=0.8)
        ax.set_axisbelow(True)
        ax.tick_params(colors=MUTED, length=0, labelsize=9)
        for side in ax.spines.values():
            side.set_visible(False)
        ax.set_title(title, loc="left", color=INK, fontsize=10.5)
        ax.set_xlabel("Frequency (Hz)", color=MUTED, fontsize=9)
        ax.set_ylabel(ylabel, color=MUTED, fontsize=9)

    def legend(where, **kw):
        where.legend(frameon=False, labelcolor=MUTED, fontsize=9, **kw)

    def save(fig, name):
        path = os.path.join(folder, name)
        fig.savefig(path, dpi=120, facecolor="white")
        print(path)

    def curve(ax, key, lo, hi, color, label, scale=1.0, style="-", **kw):
        fs = grid(lo, hi)
        ax.plot(fs, [abs(solve(f, **kw)[key]) * scale for f in fs], color=color, linewidth=2,
                linestyle=style, label=label)

    fig = Figure(figsize=(8, 4.8), layout="constrained")
    ax = fig.subplots()
    for color, label, kw in ((BLUE, "radiator, " + hp_name, filtered),
                             (ORANGE, "radiator, no filter", radiator),
                             (AQUA, "sealed 0.8 L, no filter", SEALED)):
        curve(ax, "spl", 30, 500, color, label, volts=2.83, **kw)
    frame(ax, "Level at 1 m for 2.83 V, half space (model)", "SPL (dB)", (55, 95), 30, 500)
    legend(ax, loc="lower right")
    save(fig, "response.png")

    fig = Figure(figsize=(9, 7), layout="constrained")
    axes = fig.subplots(2, 2, sharey="row")
    for col, power in enumerate(AMP_POWERS):
        for row, (key, part, name, top) in enumerate((("x", DRIVER, "Speaker", 12),
                                                      ("xp", RADIATOR, "Radiator", 12))):
            ax = axes[row][col]
            shown = [(BLUE, "radiator, " + hp_name, filtered), (ORANGE, "radiator, no filter", radiator)]
            if key == "x":
                shown.append((AQUA, "sealed 0.8 L, no filter", SEALED))
            for color, label, kw in shown:
                curve(ax, key, 20, 300, color, label, scale=1e3, volts=volts_for(power), **kw)
            frame(ax, "%s at %g W" % (name, power), "Peak excursion, one way (mm)", (0, top), 20, 300)
            ax.axhline(part["xmax"] * 1e3, color=INK, linewidth=1.2, linestyle="--")
            ax.annotate("Xmax %g mm" % (part["xmax"] * 1e3), (290, part["xmax"] * 1e3), xytext=(0, 4),
                        textcoords="offset points", ha="right", color=INK, fontsize=9)
    handles, labels = axes[0][0].get_legend_handles_labels()
    fig.legend(handles, labels, loc="outside upper center", ncols=3, frameon=False,
               labelcolor=MUTED, fontsize=9)
    save(fig, "excursion.png")

    fig = Figure(figsize=(8, 4.8), layout="constrained")
    ax = fig.subplots()
    curve(ax, "z", 20, 300, BLUE, "in the chamber, with the radiator", **radiator)
    curve(ax, "z", 20, 300, AQUA, "in the chamber, radiator held still", held=True)
    curve(ax, "z", 20, 300, MUTED, "speaker in free air", style=":", free_air=True)
    ax.plot(*zip(*MEASURED_Z), "o", color=INK, markersize=5, label="free air, measured by Dayton")
    frame(ax, "Impedance at the speaker terminals (model)", "Impedance (ohm)", (0, 18), 20, 300)
    _, (f, z), _ = impedance_marks(**radiator)
    ax.annotate("minimum %.0f Hz (tuning %.0f Hz)" % (f, tuning(ADDED_MASS)), (f, z), xytext=(0, -26), textcoords="offset points",
                ha="center", color=INK, fontsize=9, arrowprops=dict(arrowstyle="-", color=MUTED),
                bbox=dict(facecolor="white", edgecolor="none", pad=1))
    legend(ax, loc="upper right")
    save(fig, "impedance.png")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--plot", metavar="DIR")
    ap.add_argument("--set", metavar="PART.NAME=VALUE", nargs="+", default=[])
    args = ap.parse_args()
    for item in args.set:
        try:
            path, value = item.split("=")
            part, name = path.split(".")
            PARTS[part][name]
            PARTS[part][name] = float(value)
        except (ValueError, KeyError):
            ap.error("%s: expected PART.NAME=VALUE, in SI units, PART among %s" % (item, ", ".join(PARTS)))
    if args.check:
        return run_checks()
    if args.plot:
        plot(args.plot)
        return 0
    print_tables()
    return 0


if __name__ == "__main__":
    sys.exit(main())
