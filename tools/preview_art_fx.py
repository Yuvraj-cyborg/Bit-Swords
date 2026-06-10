#!/usr/bin/env python3
"""Build an upscaled (4x nearest-neighbor) contact sheet of the FX strips and
portraits at /tmp/bsw_preview_fx.png for visual review. Pure stdlib."""

import os
import struct
import sys
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gen_art_fx import read_png_rgba, write_png  # noqa: E402

SCALE = 4
BG = (38, 36, 54)        # dark plum backdrop so glow/alpha reads
GRID = (60, 58, 82)      # frame separators
ITEMS = [
    ("assets/fx/slash.png", 48),
    ("assets/fx/spark.png", 24),
    ("assets/fx/dust.png", 16),
    ("assets/fx/shockwave.png", 48),
    ("assets/fx/glint.png", 24),
    ("assets/portraits/p1.png", 36),
    ("assets/portraits/p2.png", 36),
]
PAD = 12


def main():
    loaded = []
    for rel, fr in ITEMS:
        w, h, px = read_png_rgba(os.path.join(ROOT, rel))
        loaded.append((rel, fr, w, h, px))

    out_w = max(it[2] for it in loaded) * SCALE + 2 * PAD
    out_h = sum(it[3] * SCALE + PAD for it in loaded) + PAD
    img = [[BG for _ in range(out_w)] for _ in range(out_h)]

    ty = PAD
    for rel, fr, w, h, px in loaded:
        for y in range(h * SCALE):
            for x in range(w * SCALE):
                r, g, b, a = px[y // SCALE][x // SCALE]
                if a == 0:
                    continue
                base = img[ty + y][PAD + x]
                na = a / 255.0
                img[ty + y][PAD + x] = (
                    int(r * na + base[0] * (1 - na)),
                    int(g * na + base[1] * (1 - na)),
                    int(b * na + base[2] * (1 - na)),
                )
        # frame separator ticks
        for fx in range(fr, w, fr):
            for y in range(h * SCALE):
                img[ty + y][PAD + fx * SCALE - 1] = GRID
        ty += h * SCALE + PAD

    rows = [bytes(v for p in row for v in (p[0], p[1], p[2], 255)) for row in img]
    write_png("/tmp/bsw_preview_fx.png", out_w, out_h, rows)
    print(f"/tmp/bsw_preview_fx.png {out_w}x{out_h}")


if __name__ == "__main__":
    main()
