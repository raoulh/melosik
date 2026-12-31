#!/usr/bin/env python3
"""Turns AAC-LC ADTS frames into HE-AAC ones.

No free encoder writes HE-AAC. The core comes from ffmpeg, at half the rate; this adds what the
high band and the stereo need, at the end of each frame.

    he_aac.py CORE.aac OUT.aac [once]          ADTS, which cannot say that it holds SBR;
                                               `once`: only its first frame describes the band
    he_aac.py CORE.aac OUT.m4a FRAMES [core]   MP4 which says it, FRAMES long once decoded;
                                               `core`: its media clock is the core's

A stereo core becomes HE-AAC v1, a mono one HE-AAC v2.
"""

import struct
import sys

RATES = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000]
CORE = 1024
# The delay an encoder writes for its core, then the one of the SBR filters at the doubled rate.
PRIMING = 2 * CORE + 962

# SBR band tables: 16 bands of two QMF bands from the middle of the spectrum to its end, so
# that everything above the core's own band is SBR's and nothing else is.
START, STOP, HIGH_BANDS = 15, 14, 16
# Level of the high band (1.5 dB steps), all of it noise: a sine leaves nothing to copy up.
LEVEL, ALL_NOISE = 36, 0
# Intensity difference of the parametric stereo: 10 dB, as four steps of the coarse table.
IID_STEPS, IID_FIRST = 10, (61, 6)


class Bits:
    def __init__(self):
        self.bits = []

    def put(self, value, width):
        self.bits += [(value >> i) & 1 for i in range(width - 1, -1, -1)]
        return self

    def bytes(self):
        bits = self.bits + [0] * (-len(self.bits) % 8)
        return bytes(sum(b << (7 - i) for i, b in enumerate(bits[at : at + 8]))
                     for at in range(0, len(bits), 8))


def sbr_header(out):
    out.put(0, 1).put(START, 4).put(STOP, 4).put(0, 3).put(0, 2)
    # Extra fields: linear bands two QMF bands wide, a single noise band; default limiter.
    out.put(1, 1).put(0, 1).put(0, 2).put(1, 1).put(0, 2)


def grid(out):
    # FIXFIX, one envelope, high resolution.
    out.put(0, 2).put(0, 2).put(1, 1)


def envelope(out):
    out.put(LEVEL, 7)
    for _ in range(HIGH_BANDS - 1):
        out.put(0, 2)


def parametric_stereo():
    out = Bits().put(1, 1)
    out.put(1, 1).put(0, 3)  # intensity differences, 10 bands, coarse
    out.put(0, 1).put(0, 1)  # no coherence, no extension
    out.put(0, 1).put(1, 2)  # fixed borders, one envelope
    out.put(0, 1).put(*IID_FIRST)
    for _ in range(IID_STEPS - 1):
        out.put(0, 1)
    return out.bytes()


def sbr(channels, header):
    out = Bits().put(13, 4).put(header, 1)
    if header:
        sbr_header(out)
    out.put(0, 1)  # no reserved data
    if channels == 2:
        out.put(0, 1)  # not coupled
    for part in (
        grid,
        lambda o: o.put(0, 2),  # envelope and noise coded along frequency
        lambda o: o.put(0, 2),  # no inverse filtering
        envelope,
        lambda o: o.put(ALL_NOISE, 5),
        lambda o: o.put(0, 1),  # no added sine
    ):
        for _ in range(channels):
            part(out)
    if channels == 2:
        out.put(0, 1)
    else:
        ps = parametric_stereo()
        # The size covers the two bits of the identifier.
        data = Bits().put(2, 2)
        for byte in ps:
            data.put(byte, 8)
        data = data.bytes()
        assert len(data) < 15
        out.put(1, 1).put(len(data), 4)
        for byte in data:
            out.put(byte, 8)
    return out.bytes()


def fill_element(payload):
    out = Bits().put(6, 3)
    if len(payload) < 15:
        out.put(len(payload), 4)
    else:
        out.put(15, 4).put(len(payload) - 14, 8)
    for byte in payload:
        out.put(byte, 8)
    return out.bits


def widen(unit, channels, header):
    bits = Bits()
    for byte in unit:
        bits.put(byte, 8)
    # The END element is the last three bits set, before the alignment.
    end = len(bits.bits) - bits.bits[::-1].index(1)
    assert bits.bits[end - 3 : end] == [1, 1, 1]
    bits.bits = bits.bits[: end - 3] + fill_element(sbr(channels, header)) + [1, 1, 1]
    return bits.bytes()


def frames(adts):
    at = 0
    while at < len(adts):
        head = adts[at : at + 7]
        assert head[0] == 0xFF and head[1] == 0xF1, "ADTS without a CRC expected"
        size = (head[3] & 3) << 11 | head[4] << 3 | head[5] >> 5
        yield head, adts[at + 7 : at + size]
        at += size


def adts_frame(head, unit):
    size = 7 + len(unit)
    head = bytearray(head)
    head[3] = head[3] & 0xFC | size >> 11
    head[4] = size >> 3 & 0xFF
    head[5] = (size & 7) << 5 | head[5] & 0x1F
    return bytes(head) + unit


def box(name, *parts):
    body = b"".join(parts)
    return struct.pack(">I4s", 8 + len(body), name) + body


def words(*values):
    return struct.pack(f">{len(values)}I", *values)


def descriptor(tag, body):
    return bytes([tag, len(body)]) + body


def mp4(units, index, channels, length, core_clock):
    rate = 2 * RATES[index]
    ps = channels == 1
    config = Bits().put(29 if ps else 5, 5).put(index, 4).put(channels, 4)
    config.put(RATES.index(rate), 4).put(2, 5).put(0, 3)
    # Everything below counts in the media clock.
    half = 2 if core_clock else 1
    clock, step = rate // half, 2 * CORE // half
    priming, length = PRIMING // half, length // half
    last = priming + length - (len(units) - 1) * step
    assert 0 < last <= step, "the units do not hold that many frames"
    ms = round(length * 1000 / clock)
    matrix = words(1 << 16, 0, 0, 0, 1 << 16, 0, 0, 0, 1 << 30)
    esds = descriptor(3, b"\0\1\0" + descriptor(
        4, b"\x40\x15" + bytes(11) + descriptor(5, config.bytes())) + descriptor(6, b"\2"))
    entry = box(b"mp4a", bytes(6), b"\0\1", bytes(8), struct.pack(">HHHH", 2, 16, 0, 0),
                words(rate << 16), box(b"esds", words(0), esds))
    ftyp = box(b"ftyp", b"M4A ", words(0x200), b"M4A isom")

    def moov(at):
        table = box(
            b"stbl",
            box(b"stsd", words(0, 1), entry),
            box(b"stts", words(0, 2, len(units) - 1, step, 1, last)),
            box(b"stsc", words(0, 1, 1, len(units), 1)),
            box(b"stsz", words(0, 0, len(units), *map(len, units))),
            box(b"stco", words(0, 1, at)),
        )
        media = box(
            b"mdia",
            box(b"mdhd", words(0, 0, 0, clock, priming + length), b"\x55\xc4\0\0"),
            box(b"hdlr", words(0, 0), b"soun", bytes(12), b"\0"),
            box(b"minf", box(b"smhd", words(0, 0)),
                box(b"dinf", box(b"dref", words(0, 1), box(b"url ", words(1)))), table),
        )
        track = box(
            b"trak",
            box(b"tkhd", words(3, 0, 0, 1, 0, ms, 0, 0), b"\0\0\0\0\1\0\0\0", matrix, words(0, 0)),
            box(b"edts", box(b"elst", words(0, 1, ms, priming, 1 << 16))),
            media,
        )
        head = box(b"mvhd", words(0, 0, 0, 1000, ms, 1 << 16, 1 << 24, 0, 0), matrix, bytes(24),
                   words(2))
        return box(b"moov", head, track)

    start = len(ftyp) + len(moov(0)) + 8
    return ftyp + moov(start) + box(b"mdat", *units)


def main():
    source, target, *more = sys.argv[1:]
    with open(source, "rb") as f:
        core = list(frames(f.read()))
    head = core[0][0]
    index, channels = head[2] >> 2 & 15, (head[2] & 1) << 2 | head[3] >> 6
    assert channels in (1, 2)
    once = "once" in more
    units = [widen(unit, channels, not (once and i)) for i, (_, unit) in enumerate(core)]
    if target.endswith(".m4a"):
        out = mp4(units, index, channels, int(more[0]), "core" in more[1:])
    else:
        out = b"".join(adts_frame(h, u) for (h, _), u in zip(core, units))
    with open(target, "wb") as f:
        f.write(out)


main()
