#!/usr/bin/env python3
"""Generate FX sprite-sheet strips and HUD portraits for Bit-Swords.

Deterministic (fixed-seed) pure-stdlib generator. Outputs:
  assets/fx/slash.png      4 frames 48x48  (192x48)
  assets/fx/spark.png      4 frames 24x24  ( 96x24)
  assets/fx/dust.png       4 frames 16x16  ( 64x16)
  assets/fx/shockwave.png  3 frames 48x48  (144x48)
  assets/fx/glint.png      3 frames 24x24  ( 72x24)
  assets/portraits/p1.png  36x36 (head crop of FreeKnight Colour1 idle f0)
  assets/portraits/p2.png  36x36 (head crop of FreeKnight Colour2 idle f0)

Style: DawnBringer32 palette only, hard edges, Bayer ordered dithering for
transitions, dusk/night blue-cool FX with warm spark accents.
"""

import math
import os
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FX_DIR = os.path.join(ROOT, "assets", "fx")
PORTRAIT_DIR = os.path.join(ROOT, "assets", "portraits")

# ---------------------------------------------------------------- palette --
WHITE = (0xFF, 0xFF, 0xFF)
PALE = (0xCB, 0xDB, 0xFC)
CYAN = (0x5F, 0xCD, 0xE4)
SKY = (0x63, 0x9B, 0xFF)
BLUE = (0x5B, 0x6E, 0xE1)
NAVY = (0x3F, 0x3F, 0x74)
DEEP = (0x30, 0x60, 0x82)
DARK = (0x22, 0x20, 0x34)
YELLOW = (0xFB, 0xF2, 0x36)
ORANGE = (0xDF, 0x71, 0x26)
GOLD = (0xD9, 0xA0, 0x66)
GREY = (0x84, 0x7E, 0x87)
DGREY = (0x59, 0x56, 0x52)
MAROON = (0x45, 0x28, 0x3C)

BAYER4 = [
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
]


def bayer(x, y):
    """Ordered-dither threshold in [0,1) for pixel (x, y)."""
    return (BAYER4[y % 4][x % 4] + 0.5) / 16.0


def bayer2(x, y):
    """2x2 ordered-dither threshold in [0,1) — finer checker pattern."""
    return ([[0, 2], [3, 1]][y % 2][x % 2] + 0.5) / 4.0


# ------------------------------------------------------------ png helpers --
def write_png(path, w, h, rows):
    raw = b"".join(b"\x00" + bytes(r) for r in rows)

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    data = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(data)


def read_png_rgba(path):
    """Minimal RGBA8 non-interlaced PNG reader (sufficient for FreeKnight)."""
    d = open(path, "rb").read()
    assert d[:8] == b"\x89PNG\r\n\x1a\n", "not a png"
    pos, w, h, idat = 8, 0, 0, b""
    while pos < len(d):
        (ln,) = struct.unpack(">I", d[pos : pos + 4])
        typ = d[pos + 4 : pos + 8]
        body = d[pos + 8 : pos + 8 + ln]
        if typ == b"IHDR":
            w, h, bd, ct, _, _, inter = struct.unpack(">IIBBBBB", body)
            assert (bd, ct, inter) == (8, 6, 0), "expected RGBA8 non-interlaced"
        elif typ == b"IDAT":
            idat += body
        elif typ == b"IEND":
            break
        pos += 12 + ln
    raw = zlib.decompress(idat)
    stride = w * 4
    px, prev = [], bytearray(stride)
    for y in range(h):
        ft = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - 4] if i >= 4 else 0
            b = prev[i]
            c = prev[i - 4] if i >= 4 else 0
            if ft == 1:
                line[i] = (line[i] + a) & 0xFF
            elif ft == 2:
                line[i] = (line[i] + b) & 0xFF
            elif ft == 3:
                line[i] = (line[i] + (a + b) // 2) & 0xFF
            elif ft == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 0xFF
        prev = line
        px.append([tuple(line[x * 4 : x * 4 + 4]) for x in range(w)])
    return w, h, px


# ----------------------------------------------------------------- canvas --
class Canvas:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.px = [[(0, 0, 0, 0) for _ in range(w)] for _ in range(h)]

    def put(self, x, y, rgb, a=255):
        if 0 <= x < self.w and 0 <= y < self.h:
            self.px[y][x] = (rgb[0], rgb[1], rgb[2], a)

    def rows(self):
        return [bytes(v for p in row for v in p) for row in self.px]


def hstrip(frames):
    """Join equal-size canvases into one horizontal strip canvas."""
    w, h = frames[0].w, frames[0].h
    out = Canvas(w * len(frames), h)
    for i, f in enumerate(frames):
        for y in range(h):
            for x in range(w):
                out.px[y][i * w + x] = f.px[y][x]
    return out


# ---------------------------------------------------------------- slash ----
# Rightward attack: arc center sits at the attacker's wrist (left of frame),
# blade sweeps top -> bottom on the right side.
def gen_slash():
    CX, CY = 11.0, 23.5
    RMID = 18.5
    frames = []

    def arc(c, a0, a1, max_ht, lead_white, body, trail, gaps=None, rshift=0.0):
        """Crescent band between angles a0..a1 (deg, 0=+x, +down)."""
        for y in range(48):
            for x in range(48):
                dx, dy = x - CX, y - CY
                r = math.hypot(dx, dy)
                ang = math.degrees(math.atan2(dy, dx))
                if not (a0 <= ang <= a1):
                    continue
                t = (ang - a0) / (a1 - a0)  # 0=trailing(top) 1=leading(bottom)
                ht = max(0.6, max_ht * math.sin(math.pi * (t ** 0.75)) ** 0.65)
                rm = RMID + rshift
                if not (rm - ht <= r <= rm + ht):
                    continue
                if gaps and any(g0 <= ang <= g1 for g0, g1 in gaps):
                    continue
                u = (r - (rm - ht)) / (2 * ht)  # 0=inner 1=outer edge
                # hard zones + bayer-dithered seams (no smooth gradients)
                tt = t + (bayer(x, y) - 0.5) * 0.22
                if tt > 0.72 and lead_white:
                    col = WHITE if u > 0.25 else body
                elif tt > 0.34:
                    col = body if u > 0.2 + (bayer(x, y) - 0.5) * 0.3 else trail
                else:
                    col = trail
                c.put(x, y, col)

    # f0 anticipation: thin bright sliver high up
    c = Canvas(48, 48)
    arc(c, -76, -38, 1.6, True, CYAN, SKY)
    frames.append(c)

    # f1 full crescent mid-swing
    c = Canvas(48, 48)
    arc(c, -64, 56, 4.6, True, CYAN, SKY)
    frames.append(c)

    # f2 breaking into trailing shards low in the swing: thin slivers w/ gaps
    c = Canvas(48, 48)
    arc(c, -16, 68, 1.9, True, CYAN, SKY,
        gaps=[(-4, 4), (16, 24), (38, 45), (56, 60)])
    # detached sliver shards flung outward, drawn along the arc tangent
    shards = [(-24, 4.0, 3, SKY), (-6, 3.0, 2, CYAN), (14, 4.5, 3, CYAN),
              (36, 3.5, 2, SKY), (52, 5.5, 3, WHITE), (66, 4.0, 2, CYAN)]
    for ang, off, ln, col in shards:
        a = math.radians(ang)
        sx = CX + (RMID + off) * math.cos(a)
        sy = CY + (RMID + off) * math.sin(a)
        tx, ty = -math.sin(a), math.cos(a)  # tangent (sweep direction)
        for i in range(ln):
            c.put(int(round(sx + tx * i)), int(round(sy + ty * i)), col)
    frames.append(c)

    # f3 fading specks along the lower end of the path
    c = Canvas(48, 48)
    specks = [
        (8, -1.5, SKY, 255), (16, 2.0, CYAN, 255), (24, -3.0, SKY, 255),
        (33, 1.0, NAVY, 255), (41, 3.5, SKY, 200), (50, -2.0, NAVY, 255),
        (58, 2.5, CYAN, 200), (66, 0.0, SKY, 255), (72, 4.0, NAVY, 160),
        (-6, 1.0, NAVY, 255), (45, 0.5, NAVY, 160), (62, -3.0, NAVY, 200),
    ]
    for ang, off, col, al in specks:
        a = math.radians(ang)
        sx = int(round(CX + (RMID + off) * math.cos(a)))
        sy = int(round(CY + (RMID + off) * math.sin(a)))
        c.put(sx, sy, col, al)
    frames.append(c)
    return frames


# ---------------------------------------------------------------- spark ----
def gen_spark():
    # 2x2 core spanning (11..12, 11..12) keeps the even canvas symmetric.
    def core(c, cols):
        for i, col in enumerate(cols):
            for y in range(11 - i, 13 + i):
                for x in range(11 - i, 13 + i):
                    # manhattan ring -> diamond-shaped core, not a box
                    dx = 11 - x if x < 11 else x - 12
                    dy = 11 - y if y < 11 else y - 12
                    if dx + dy == i:
                        c.put(x, y, col)

    def ray(c, dx, dy, start, length, col, dashes=None):
        for i in range(start, start + length):
            if dashes and (i % dashes[0]) in dashes[1]:
                continue
            # axis-aligned rays span both core rows/cols, taper to 1px tips
            wide = i <= start + length // 2
            if dx and not dy:
                xs = [11 + dx * i if dx < 0 else 12 + dx * i]
                ys = [11, 12] if wide else [11]
                for x in xs:
                    for y in ys:
                        c.put(x, y, col)
            elif dy and not dx:
                ys = [11 + dy * i if dy < 0 else 12 + dy * i]
                xs = [11, 12] if wide else [11]
                for y in ys:
                    for x in xs:
                        c.put(x, y, col)
            else:  # diagonal, always 1px
                x = (11 if dx < 0 else 12) + dx * i
                y = (11 if dy < 0 else 12) + dy * i
                c.put(x, y, col)

    frames = []
    # f0: small 4-point white star
    c = Canvas(24, 24)
    core(c, [WHITE])
    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        ray(c, dx, dy, 1, 4, WHITE)
    frames.append(c)

    # f1: large 8-point burst, white core + yellow points
    c = Canvas(24, 24)
    core(c, [WHITE, WHITE, YELLOW])
    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        ray(c, dx, dy, 1, 4, WHITE)
        ray(c, dx, dy, 5, 5, YELLOW)
    for dx, dy in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
        ray(c, dx, dy, 1, 3, WHITE)
        ray(c, dx, dy, 4, 3, YELLOW)
    frames.append(c)

    # f2: fragmenting — dashed rays, orange edges, shrunken core
    c = Canvas(24, 24)
    core(c, [WHITE, YELLOW])
    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        ray(c, dx, dy, 3, 3, YELLOW, dashes=(3, {1}))
        ray(c, dx, dy, 7, 3, ORANGE, dashes=(3, {0}))
    for dx, dy in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
        ray(c, dx, dy, 4, 3, ORANGE, dashes=(3, {2}))
    frames.append(c)

    # f3: sparse fading dots near former ray tips
    c = Canvas(24, 24)
    dots = [
        (11, 3, ORANGE, 255), (12, 20, ORANGE, 255), (3, 12, ORANGE, 255),
        (20, 11, ORANGE, 255), (17, 6, GOLD, 255), (6, 17, GOLD, 255),
        (5, 5, ORANGE, 160), (18, 18, ORANGE, 160), (12, 12, YELLOW, 255),
        (11, 11, YELLOW, 255),
    ]
    for x, y, col, a in dots:
        c.put(x, y, col, a)
    frames.append(c)
    return frames


# ----------------------------------------------------------------- dust ----
def gen_dust():
    def puff(c, blobs, notches, light_share, edge_alpha):
        inside = set()
        for y in range(16):
            for x in range(16):
                hit = any((x - bx) ** 2 + (y - by) ** 2 <= br * br for bx, by, br in blobs)
                cut = any((x - nx) ** 2 + (y - ny) ** 2 <= nr * nr for nx, ny, nr in notches)
                if hit and not cut:
                    inside.add((x, y))
        if not inside:
            return
        ys = [p[1] for p in inside]
        y0, y1 = min(ys), max(ys)
        for (x, y) in inside:
            edge = any((x + ox, y + oy) not in inside
                       for ox, oy in ((1, 0), (-1, 0), (0, 1), (0, -1)))
            # light on top of the puff, dark underside; bayer-dithered seam
            shade = (y - y0) / max(1, y1 - y0)
            col = GREY if shade + (bayer(x, y) - 0.5) * 0.55 < light_share else DGREY
            c.put(x, y, col, edge_alpha if edge else 255)

    frames = []
    c = Canvas(16, 16)
    puff(c, [(6.5, 11.5, 2.7), (9.5, 12.0, 2.1)], [(8.5, 14.5, 1.4)], 0.60, 150)
    frames.append(c)

    c = Canvas(16, 16)
    puff(c, [(6.0, 9.0, 3.4), (10.5, 10.0, 2.7), (4.0, 11.0, 1.9), (9.0, 7.0, 1.7)],
         [(7.5, 13.5, 1.6), (12.0, 13.0, 1.2)], 0.55, 140)
    frames.append(c)

    c = Canvas(16, 16)
    puff(c, [(4.5, 7.0, 2.5), (10.5, 6.0, 2.5), (7.5, 9.5, 1.7)],
         [(7.5, 12.0, 1.5), (7.0, 5.0, 1.0)], 0.45, 110)
    frames.append(c)

    c = Canvas(16, 16)
    for x, y, col, a in [
        (3, 5, DGREY, 130), (6, 3, GREY, 120), (10, 2, DGREY, 130),
        (13, 5, DGREY, 110), (8, 6, GREY, 100), (5, 8, DGREY, 100),
        (12, 8, DGREY, 90), (9, 4, DGREY, 110),
    ]:
        c.put(x, y, col, a)
    frames.append(c)
    return frames


# ------------------------------------------------------------- shockwave ---
def gen_shockwave():
    CX = CY = 23.5

    def ring(c, rin, rout, col, dash=None, hi=None):
        for y in range(48):
            for x in range(48):
                r = math.hypot(x - CX, y - CY)
                if rin <= r < rout:
                    if dash:
                        ang = math.degrees(math.atan2(y - CY, x - CX)) % 360
                        if int(ang // dash[0]) % dash[1] == 0:
                            continue
                    c.put(x, y, col)
        if hi:  # 1px highlights at the 4 cardinal points, just outside
            rr = (rin + rout) / 2
            for ax, ay in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                c.put(int(round(CX + ax * (rr + 1.6))), int(round(CY + ay * (rr + 1.6))), hi)

    frames = []
    c = Canvas(48, 48)
    ring(c, 5.2, 8.6, WHITE)
    for x, y in ((23, 23), (24, 24), (23, 24), (24, 23)):
        c.put(x, y, PALE)
    frames.append(c)

    c = Canvas(48, 48)
    ring(c, 13.4, 16.0, CYAN, hi=WHITE)
    frames.append(c)

    c = Canvas(48, 48)
    ring(c, 20.2, 21.4, NAVY, dash=(18, 5))
    frames.append(c)
    return frames


# ---------------------------------------------------------------- glint ----
def gen_glint():
    def plus(c, ln, inner, tip):
        for y in (11, 12):
            for x in (11, 12):
                c.put(x, y, WHITE)
        for d in range(1, ln + 1):
            col = inner if d <= ln // 2 else tip
            wide = d <= 2
            for s in (-1, 1):
                xs = 11 + s * d if s < 0 else 12 + s * d
                for yy in ((11, 12) if wide else (11,)):
                    c.put(xs, yy, col)
                ys = 11 + s * d if s < 0 else 12 + s * d
                for xx in ((11, 12) if wide else (11,)):
                    c.put(xx, ys, col)

    def ring(c, rin, rout, col, dash=None, alpha=255):
        for y in range(24):
            for x in range(24):
                r = math.hypot(x - 11.5, y - 11.5)
                if rin <= r < rout:
                    if dash:
                        ang = math.degrees(math.atan2(y - 11.5, x - 11.5)) % 360
                        if int(ang // dash[0]) % dash[1] == 0:
                            continue
                    c.put(x, y, col, alpha)

    frames = []
    c = Canvas(24, 24)
    plus(c, 4, WHITE, PALE)
    frames.append(c)

    c = Canvas(24, 24)
    plus(c, 8, WHITE, PALE)
    for s in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
        for d in range(1, 5):
            x = (11 if s[0] < 0 else 12) + s[0] * d
            y = (11 if s[1] < 0 else 12) + s[1] * d
            c.put(x, y, PALE if d <= 2 else BLUE)
    ring(c, 9.0, 10.4, BLUE)
    frames.append(c)

    c = Canvas(24, 24)
    for y in (11, 12):
        for x in (11, 12):
            c.put(x, y, PALE)
    for x, y, col, a in [
        (11, 7, BLUE, 255), (12, 16, BLUE, 255), (7, 11, BLUE, 255),
        (16, 12, BLUE, 255), (8, 8, BLUE, 180), (15, 15, BLUE, 180),
    ]:
        c.put(x, y, col, a)
    ring(c, 10.2, 11.2, BLUE, dash=(20, 2), alpha=170)
    frames.append(c)
    return frames


# ------------------------------------------------------------- portraits ---
def gen_portrait(idle_png, bg_rgb, out_path):
    w, h, px = read_png_rgba(idle_png)
    fw = 120  # frame 0 only

    def alpha(x, y):
        return px[y][x][3] if 0 <= x < fw and 0 <= y < h else 0

    # locate the knight's head: topmost opaque row of frame 0
    top = next(y for y in range(h) if any(alpha(x, y) > 64 for x in range(fw)))
    head_rows = range(top, min(top + 10, h))
    xs = [x for y in head_rows for x in range(fw) if alpha(x, y) > 64]
    head_cx = sum(xs) / len(xs)

    crop = 24  # head + shoulders box
    x0 = int(round(head_cx)) - crop // 2
    y0 = top - 3
    off = (36 - crop) // 2

    c = Canvas(36, 36)
    # subtle radial-dithered backdrop: bg color falling to DARK at corners,
    # fine 2x2 checker dither in a narrow transition band
    for y in range(36):
        for x in range(36):
            r = math.hypot(x - 17.5, y - 14.0) / 22.0
            c.put(x, y, DARK if r + (bayer2(x, y) - 0.5) * 0.22 > 0.80 else bg_rgb)
    # paste the knight crop (hard alpha threshold keeps edges crisp)
    for cy in range(crop):
        for cx in range(crop):
            sx, sy = x0 + cx, y0 + cy
            if 0 <= sx < fw and 0 <= sy < h and px[sy][sx][3] > 64:
                r, g, b, _ = px[sy][sx]
                c.put(off + cx, off + cy, (r, g, b))
    # 1px inner border
    for i in range(36):
        for bx, by in ((i, 0), (i, 35), (0, i), (35, i)):
            c.put(bx, by, DARK)
    write_png(out_path, 36, 36, c.rows())
    return c


# ----------------------------------------------------------------- main ----
def main():
    os.makedirs(FX_DIR, exist_ok=True)
    os.makedirs(PORTRAIT_DIR, exist_ok=True)

    sheets = {
        "slash.png": gen_slash(),
        "spark.png": gen_spark(),
        "dust.png": gen_dust(),
        "shockwave.png": gen_shockwave(),
        "glint.png": gen_glint(),
    }
    for name, frames in sheets.items():
        strip = hstrip(frames)
        write_png(os.path.join(FX_DIR, name), strip.w, strip.h, strip.rows())
        print(f"wrote assets/fx/{name}  {strip.w}x{strip.h} ({len(frames)} frames)")

    kn = os.path.join(ROOT, "assets", "FreeKnight_v1")
    gen_portrait(
        os.path.join(kn, "Colour1", "Outline", "120x80_PNGSheets", "_Idle.png"),
        NAVY, os.path.join(PORTRAIT_DIR, "p1.png"))
    gen_portrait(
        os.path.join(kn, "Colour2", "Outline", "120x80_PNGSheets", "_Idle.png"),
        MAROON, os.path.join(PORTRAIT_DIR, "p2.png"))
    print("wrote assets/portraits/p1.png 36x36")
    print("wrote assets/portraits/p2.png 36x36")


if __name__ == "__main__":
    main()
