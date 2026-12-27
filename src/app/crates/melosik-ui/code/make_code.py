#!/usr/bin/env python3
"""Writes project-code.png, the QR code of the About page: one pixel per module.

Version 3, error correction M, byte mode (ISO/IEC 18004). Standard library only; the picture is
committed, this script runs only when the address changes:

    python3 make_code.py
"""

import struct
import zlib
from pathlib import Path

TEXT = b"https://github.com/raoulh/melosik"

VERSION = 3
SIZE = 17 + 4 * VERSION
QUIET = 4
DATA = 44
CORRECTION = 26
ALIGNMENT = 22
LEVEL_M = 0b00


def tables():
    exp, log, x = [0] * 512, [0] * 256, 1
    for i in range(255):
        exp[i] = exp[i + 255] = x
        log[x] = i
        x <<= 1
        if x & 0x100:
            x ^= 0x11D
    return exp, log


EXP, LOG = tables()


def times(a, b):
    return EXP[LOG[a] + LOG[b]] if a and b else 0


def correction(data):
    generator = [1]
    for i in range(CORRECTION):
        shifted = generator + [0]
        for j, g in enumerate(generator):
            shifted[j + 1] ^= times(g, EXP[i])
        generator = shifted
    rest = list(data) + [0] * CORRECTION
    for i in range(len(data)):
        for j, g in enumerate(generator):
            rest[i + j] ^= times(g, rest[i]) if j else 0
    return rest[len(data) :]


def codewords(text):
    if len(text) > DATA - 2:
        raise ValueError("the text does not fit version 3-M")
    bits = f"0100{len(text):08b}" + "".join(f"{b:08b}" for b in text) + "0000"
    data = [int(bits[i : i + 8], 2) for i in range(0, len(bits), 8)]
    data += [(0xEC, 0x11)[i % 2] for i in range(DATA - len(data))]
    return data + correction(data)


def format_bits(mask):
    value = (LEVEL_M << 3 | mask) << 10
    rest = value
    for shift in range(14, 9, -1):
        if rest >> shift & 1:
            rest ^= 0x537 << (shift - 10)
    return (value | rest) ^ 0x5412


def fixed():
    """The modules that carry no data; the place of the format is kept, not filled."""
    grid = [[None] * SIZE for _ in range(SIZE)]
    for top, left in ((0, 0), (0, SIZE - 7), (SIZE - 7, 0)):
        for y in range(-1, 8):
            for x in range(-1, 8):
                if 0 <= top + y < SIZE and 0 <= left + x < SIZE:
                    ring = max(abs(y - 3), abs(x - 3))
                    grid[top + y][left + x] = ring not in (2, 4)
    for y in range(-2, 3):
        for x in range(-2, 3):
            grid[ALIGNMENT + y][ALIGNMENT + x] = max(abs(y), abs(x)) != 1
    for i in range(8, SIZE - 8):
        grid[6][i] = grid[i][6] = i % 2 == 0
    put_format(grid, 0)
    return grid


def put_format(grid, bits):
    for i in range(15):
        dark = bool(bits >> i & 1)
        grid[i + (i > 5) if i < 8 else SIZE - 15 + i][8] = dark
        grid[8][SIZE - 1 - i if i < 8 else 14 - i + (i == 8)] = dark
    grid[SIZE - 8][8] = True


MASKS = (
    lambda y, x: (y + x) % 2 == 0,
    lambda y, x: y % 2 == 0,
    lambda y, x: x % 3 == 0,
    lambda y, x: (y + x) % 3 == 0,
    lambda y, x: (y // 2 + x // 3) % 2 == 0,
    lambda y, x: y * x % 2 + y * x % 3 == 0,
    lambda y, x: (y * x % 2 + y * x % 3) % 2 == 0,
    lambda y, x: ((y + x) % 2 + y * x % 3) % 2 == 0,
)


def drawn(words, mask):
    grid = fixed()
    bits = iter("".join(f"{w:08b}" for w in words))
    up = True
    for right in (*range(SIZE - 1, 6, -2), 5, 3, 1):
        for y in range(SIZE - 1, -1, -1) if up else range(SIZE):
            for x in (right, right - 1):
                if grid[y][x] is None:
                    grid[y][x] = (next(bits, "0") == "1") != MASKS[mask](y, x)
        up = not up
    put_format(grid, format_bits(mask))
    return grid


def penalty(grid):
    lines = grid + [list(column) for column in zip(*grid)]
    total = 0
    for line in lines:
        text = "".join("#" if dark else "." for dark in line)
        run = 1
        for a, b in zip(text, text[1:] + " "):
            if a == b:
                run += 1
                continue
            total += run - 2 if run >= 5 else 0
            run = 1
        for i in range(SIZE - 10):
            total += 40 * (text[i : i + 11] in ("#.###.#....", "....#.###.#"))
    for y in range(SIZE - 1):
        for x in range(SIZE - 1):
            square = {grid[y][x], grid[y][x + 1], grid[y + 1][x], grid[y + 1][x + 1]}
            total += 3 * (len(square) == 1)
    dark = sum(map(sum, grid))
    return total + 10 * (abs(dark * 100 // SIZE**2 - 50) // 5)


def png(grid):
    side = SIZE + 2 * QUIET
    rows = [[False] * side] * QUIET
    rows += [[False] * QUIET + row + [False] * QUIET for row in grid]
    rows += [[False] * side] * QUIET
    pixels = b"".join(b"\0" + bytes(0 if dark else 255 for dark in row) for row in rows)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", side, side, 8, 0, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(pixels, 9))
        + chunk(b"IEND", b"")
    )


def main():
    words = codewords(TEXT)
    grid = min((drawn(words, mask) for mask in range(8)), key=penalty)
    Path(__file__).with_name("project-code.png").write_bytes(png(grid))


if __name__ == "__main__":
    main()
