#!/usr/bin/env python3
"""Generate parallax stage backdrops for Bit-Swords.

Two stages, four 480x270 RGBA layers each (rendered in-game at 4x):
  assets/stages/dusk_citadel/{sky,far,mid,ground}.png
  assets/stages/moonlit_ruins/{sky,far,mid,ground}.png

Layer contract:
  - sky is fully opaque; far/mid/ground transparent except art.
  - ground is transparent above row 200; floor TOP surface is exactly row 200.
  - mid keeps the central ~50% (x 120..360) clean above the floor.

Style: DawnBringer32 palette only for opaque pixels (reduced alpha allowed for
baked glow FX), hard edges, 4x4 Bayer ordered dithering for gradients.

Deterministic: fixed seeds everywhere. Re-running reproduces committed PNGs.
Also writes nearest-neighbour upscaled previews to /tmp/bsw_preview_stages*.png
"""
import os, zlib, struct, math, random

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
W, H = 480, 270
FLOOR = 200  # fighters' feet line

# ---------------------------------------------------------------- palette --
def C(h, a=255):
    h = h.lstrip('#')
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a)

BLACK   = C('000000'); NIGHT  = C('222034'); MAROON = C('45283c')
BROWN   = C('663931'); BROWNL = C('8f563b'); ORANGE = C('df7126')
TAN     = C('d9a066'); PALE   = C('eec39a'); YELLOW = C('fbf236')
LIME    = C('99e550'); GREEN  = C('6abe30'); SEA    = C('37946e')
LEAF    = C('4b692f'); OLIVE  = C('524b24'); SLATE  = C('323c39')
INDIGO  = C('3f3f74'); DUSK   = C('306082'); BLUE   = C('5b6ee1')
SKYBLUE = C('639bff'); CYAN   = C('5fcde4'); PALEBL = C('cbdbfc')
WHITE   = C('ffffff'); GREYL  = C('9badb7'); GREY   = C('847e87')
GREYM   = C('696a6a'); GREYD  = C('595652'); PURPLE = C('76428a')
RED     = C('ac3232'); ROSE   = C('d95763'); PINK   = C('d77bba')
MOSSY   = C('8f974a'); GOLDD  = C('8a6f30')

# ------------------------------------------------------------------- png ---
def write_png(path, w, h, rows):
    raw = b''.join(b'\x00' + bytes(r) for r in rows)
    def chunk(t, d):
        return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
    data = (b'\x89PNG\r\n\x1a\n'
            + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))
    open(path, 'wb').write(data)

# ---------------------------------------------------------------- canvas ---
def canvas(w=W, h=H):
    return [[(0, 0, 0, 0)] * w for _ in range(h)]

def P(c, x, y, col):
    if 0 <= x < len(c[0]) and 0 <= y < len(c):
        c[y][x] = col

def G(c, x, y):
    if 0 <= x < len(c[0]) and 0 <= y < len(c):
        return c[y][x]
    return (0, 0, 0, 0)

def blend_px(c, x, y, col):
    """src-over blend col onto canvas pixel."""
    if not (0 <= x < len(c[0]) and 0 <= y < len(c)):
        return
    sr, sg, sb, sa = col
    if sa == 255:
        c[y][x] = col
        return
    dr, dg, db, da = c[y][x]
    a = sa + da * (255 - sa) // 255
    if a == 0:
        return
    r = (sr * sa + dr * da * (255 - sa) // 255) // a
    g = (sg * sa + dg * da * (255 - sa) // 255) // a
    b = (sb * sa + db * da * (255 - sa) // 255) // a
    c[y][x] = (r, g, b, a)

def rect(c, x0, y0, x1, y1, col):
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            P(c, x, y, col)

def disk(c, cx, cy, r, col):
    for y in range(cy - r, cy + r + 1):
        for x in range(cx - r, cx + r + 1):
            if (x - cx) ** 2 + (y - cy) ** 2 <= r * r:
                P(c, x, y, col)

def line(c, x0, y0, x1, y1, col):
    dx, dy = abs(x1 - x0), -abs(y1 - y0)
    sx, sy = (1 if x0 < x1 else -1), (1 if y0 < y1 else -1)
    err = dx + dy
    while True:
        P(c, x0, y0, col)
        if x0 == x1 and y0 == y1:
            break
        e2 = 2 * err
        if e2 >= dy:
            err += dy; x0 += sx
        if e2 <= dx:
            err += dx; y0 += sy

B4 = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]
def bayer(x, y):
    return (B4[y & 3][x & 3] + 0.5) / 16.0

def vgrad(c, stops):
    """Vertical Bayer-dithered gradient. stops: [(y, color), ...] sorted."""
    for y in range(len(c)):
        # find segment
        i = 0
        while i + 1 < len(stops) and stops[i + 1][0] < y:
            i += 1
        if i + 1 >= len(stops):
            ca = cb = stops[-1][1]; t = 0.0
        else:
            (y0, ca), (y1, cb) = stops[i], stops[i + 1]
            t = 0.0 if y1 == y0 else max(0.0, min(1.0, (y - y0) / (y1 - y0)))
        for x in range(len(c[0])):
            c[y][x] = cb if t > bayer(x, y) else ca

# ---------------------------------------------------------------- pieces ---
def moon(c, cx, cy, r, craters):
    disk(c, cx, cy, r, PALEBL)
    disk(c, cx - r // 4, cy - r // 4, int(r * 0.62), WHITE)
    for dx, dy, cr, col in craters:
        disk(c, cx + dx, cy + dy, cr, col)

def stars(c, rng, n, ymax, avoid, big_frac=0.12, cold=False):
    for _ in range(n):
        x, y = rng.randrange(W), rng.randrange(ymax)
        if y > ymax * 0.7 and rng.random() < 0.6:
            continue  # thin out near horizon
        ax, ay, ar = avoid
        if (x - ax) ** 2 + (y - ay) ** 2 < (ar + 10) ** 2:
            continue
        roll = rng.random()
        col = WHITE if roll < 0.25 else (CYAN if cold and roll < 0.38 else PALEBL)
        P(c, x, y, col)
        if rng.random() < big_frac:  # 2px / cross stars
            if rng.random() < 0.5:
                P(c, x + 1, y, col)
            else:
                for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                    P(c, x + dx, y + dy, PALEBL)

def ridge_fill(c, pts, col, bottom=H - 1):
    """Fill below a piecewise-linear ridge line down to bottom."""
    for x in range(W):
        i = 0
        while i + 1 < len(pts) and pts[i + 1][0] < x:
            i += 1
        if i + 1 >= len(pts):
            y = pts[-1][1]
        else:
            (x0, y0), (x1, y1) = pts[i], pts[i + 1]
            y = y0 if x1 == x0 else round(y0 + (y1 - y0) * (x - x0) / (x1 - x0))
        for yy in range(max(0, y), bottom + 1):
            P(c, x, yy, col)

def crenellate(c, x0, x1, ytop, col, tooth=3, gap=3, hh=3):
    x = x0
    while x <= x1:
        rect(c, x, ytop - hh, min(x + tooth - 1, x1), ytop, col)
        x += tooth + gap

# ------------------------------------------------------------ DUSK: sky ----
def dusk_sky():
    c = canvas()
    vgrad(c, [(0, NIGHT), (118, INDIGO), (220, DUSK), (269, DUSK)])
    mx, my, mr = 372, 56, 20
    # faint cold halo ring (opaque palette dither into sky)
    for y in range(my - mr - 9, my + mr + 10):
        for x in range(mx - mr - 9, mx + mr + 10):
            d = math.hypot(x - mx, y - my)
            if mr < d < mr + 9:
                t = 1.0 - (d - mr) / 9.0
                if t * 0.55 > bayer(x, y):
                    P(c, x, y, INDIGO)
    moon(c, mx, my, mr, [(-6, -2, 3, PALEBL), (3, 5, 2, GREYL), (8, -5, 2, GREYL),
                         (-2, 9, 1, GREYL), (-11, 4, 1, GREYL), (1, -9, 1, PALEBL)])
    stars(c, random.Random(101), 85, 170, (mx, my, mr))
    # thin cloud streaks
    rng = random.Random(202)
    for cy_, ln, colr in ((66, 120, INDIGO), (92, 80, INDIGO), (132, 150, DUSK),
                          (150, 95, DUSK), (108, 60, INDIGO)):
        x0 = rng.randrange(20, W - ln - 20)
        for i in range(ln):
            x = x0 + i
            y = cy_ + round(1.5 * math.sin(i * 0.07 + cy_))
            taper = min(i, ln - i)
            P(c, x, y, colr)
            if taper > 10 and bayer(x, y + 1) < 0.45:
                P(c, x, y + 1, colr)
            if taper > 25 and bayer(x, y - 1) < 0.3:
                P(c, x, y - 1, colr)
    return c

# ------------------------------------------------------------ DUSK: far ----
def spire(c, x0, x1, ytop, h, col):
    """Conical spire above a tower: triangle from full width at ytop to apex."""
    w = x1 - x0
    cx2 = x0 + x1  # 2*center
    for i in range(h + 1):
        half = max(0, round(w * (h - i) / (2.0 * h)))
        rect(c, (cx2 + 1) // 2 - half, ytop - i, cx2 // 2 + half, ytop - i, col)
    P(c, cx2 // 2, ytop - h - 1, col)  # finial

def dusk_far():
    c = canvas()
    pts = [(0, 170), (22, 146), (40, 166), (62, 136), (84, 162), (108, 146),
           (128, 168), (152, 138), (170, 160), (192, 132), (214, 158),
           (238, 146), (256, 166), (274, 152), (290, 162), (300, 158),
           (312, 148), (322, 142), (350, 142), (362, 148), (372, 158),
           (388, 166), (404, 140), (426, 164), (444, 150), (462, 168), (479, 154)]
    ridge_fill(c, pts, NIGHT)
    # distant watchtower on the (62,136) peak
    rect(c, 58, 122, 66, 140, NIGHT)
    spire(c, 58, 66, 122, 6, NIGHT)
    P(c, 62, 130, YELLOW)
    # --- citadel on the mound (x300..372, crest y142) ---
    rect(c, 302, 132, 370, 146, NIGHT)            # curtain wall
    crenellate(c, 302, 370, 132, NIGHT, 2, 3, 3)
    rect(c, 306, 104, 316, 134, NIGHT)            # left tower
    spire(c, 305, 317, 104, 11, NIGHT)
    rect(c, 356, 110, 366, 134, NIGHT)            # right tower
    spire(c, 355, 367, 110, 10, NIGHT)
    rect(c, 324, 116, 348, 134, NIGHT)            # keep
    crenellate(c, 324, 348, 116, NIGHT, 2, 3, 3)
    rect(c, 332, 94, 341, 118, NIGHT)             # great spire tower
    spire(c, 331, 342, 94, 12, NIGHT)
    line(c, 336, 81, 336, 76, NIGHT)              # pennant
    P(c, 337, 77, NIGHT); P(c, 338, 78, NIGHT); P(c, 337, 78, NIGHT)
    rect(c, 320, 124, 323, 134, NIGHT)            # small turret
    spire(c, 319, 324, 124, 5, NIGHT)
    # tiny lit windows
    for wx, wy in ((310, 112), (312, 122), (309, 128), (336, 100), (334, 108),
                   (338, 112), (328, 122), (331, 128), (343, 126), (360, 116),
                   (362, 124), (358, 130), (314, 140), (354, 140), (336, 140),
                   (321, 129)):
        P(c, wx, wy, YELLOW)
    return c

# --------------------------------------------------- shared mid helpers ----
def stone_seams(c, x0, y0, x1, y1, sh, step, rng):
    y = y0 + step
    while y < y1:
        for x in range(x0, x1 + 1):
            if bayer(x, y) < 0.7:
                P(c, x, y, sh)
        y += step + rng.randrange(-1, 2)

def speckle(c, x0, y0, x1, y1, cols, rng, density=0.04):
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            if rng.random() < density and G(c, x, y)[3] == 255:
                P(c, x, y, rng.choice(cols))

def column(c, x0, x1, ytop, ybase, rng, body=SLATE, hi=GREYD, sh=MAROON,
           broken=False, capital=True, hi_side='left'):
    """Classical column with plinth; ytop is top of shaft/capital."""
    # plinth (two slabs)
    rect(c, x0 - 3, ybase - 14, x1 + 3, ybase - 8, body)
    rect(c, x0 - 5, ybase - 7, x1 + 5, ybase, body)
    for xx in range(x0 - 3, x1 + 4):
        P(c, xx, ybase - 14, hi)
    for xx in range(x0 - 5, x1 + 6):
        P(c, xx, ybase - 7, hi)
        P(c, xx, ybase, sh)
    shaft_top = ytop
    if capital and not broken:
        rect(c, x0 - 3, ytop, x1 + 3, ytop + 5, body)
        for xx in range(x0 - 3, x1 + 4):
            P(c, xx, ytop, hi)
            P(c, xx, ytop + 5, sh)
        shaft_top = ytop + 6
    # shaft
    rect(c, x0, shaft_top, x1, ybase - 15, body)
    if broken:  # jagged top
        for xx in range(x0, x1 + 1):
            cut = rng.randrange(0, 7)
            for yy in range(shaft_top, shaft_top + cut):
                P(c, xx, yy, (0, 0, 0, 0))
            P(c, xx, shaft_top + cut, hi)
    # drum seams + edge shading (2px shadow side for contrast)
    stone_seams(c, x0 + 1, shaft_top + 4, x1 - 1, ybase - 16, sh, 13, rng)
    for yy in range(shaft_top, ybase - 14):
        if G(c, x0, yy)[3] == 255:
            if hi_side == 'left':
                P(c, x0, yy, hi); P(c, x0 + 1, yy, hi if bayer(x0, yy) < 0.5 else body)
                P(c, x1, yy, NIGHT); P(c, x1 - 1, yy, sh)
            else:
                P(c, x1, yy, hi); P(c, x1 - 1, yy, hi if bayer(x1, yy) < 0.5 else body)
                P(c, x0, yy, NIGHT); P(c, x0 + 1, yy, sh)
    speckle(c, x0, shaft_top, x1, ybase, [sh, NIGHT], rng, 0.05)

def entablature(c, x0, x1, y0, y1, rng, broken_end, body=SLATE, hi=GREYD, sh=MAROON):
    """Horizontal beam; broken_end='left'|'right' gets a jagged edge."""
    rect(c, x0, y0, x1, y1, body)
    for y in range(y0, y1 + 1):
        ext = rng.randrange(0, 8)
        if broken_end == 'right':
            for x in range(x1 - ext, x1 + 1):
                P(c, x, y, (0, 0, 0, 0))
            P(c, x1 - ext - 1, y, sh)
        else:
            for x in range(x0, x0 + ext + 1):
                P(c, x, y, (0, 0, 0, 0))
            P(c, x0 + ext + 1, y, hi)
    for x in range(x0, x1 + 1):
        if G(c, x, y0)[3] == 255:
            P(c, x, y0, hi)
        if G(c, x, y1)[3] == 255:
            P(c, x, y1, sh)
    # block seams
    for x in range(x0 + 9, x1, 14):
        for y in range(y0 + 1, y1):
            if G(c, x, y)[3] == 255 and bayer(x, y) < 0.7:
                P(c, x, y, sh)
    speckle(c, x0, y0, x1, y1, [sh], rng, 0.04)

def banner(c, x0, x1, ytop, rng, col, fold, length=34):
    # torn bottom: smooth random-walk profile with two deep notches
    wdt = x1 - x0 + 1
    jag, j = [], 2
    for _ in range(wdt):
        j = max(0, min(9, j + rng.choice((-1, -1, 0, 0, 1, 1, 2))))
        jag.append(j)
    for nx in (wdt // 3, (2 * wdt) // 3 + 1):
        for k in (-1, 0, 1):
            if 0 <= nx + k < wdt:
                jag[nx + k] += 7 - 2 * abs(k)
    for i, x in enumerate(range(x0, x1 + 1)):
        ln = max(8, length - jag[i])
        for y in range(ytop, ytop + ln):
            P(c, x, y, col)
        P(c, x, ytop + ln - 1, fold)
    # vertical fold shading
    for fx in range(x0 + 2, x1, 4):
        for y in range(ytop + 1, ytop + length - 10):
            if G(c, fx, y)[3] == 255 and bayer(fx, y) < 0.6:
                P(c, fx, y, fold)
    # ragged holes
    for _ in range(2):
        hx = rng.randrange(x0 + 1, x1)
        hy = ytop + 8 + rng.randrange(0, length - 18)
        P(c, hx, hy, (0, 0, 0, 0)); P(c, hx + 1, hy, (0, 0, 0, 0))
    for x in range(x0 - 1, x1 + 2):  # hanging rod
        P(c, x, ytop - 1, GREYD)

WARM_MAP = {GREYD: GOLDD, GREYM: GOLDD, SLATE: OLIVE, MAROON: BROWN,
            GREY: TAN, NIGHT: MAROON}

def torch(c, fx, fy, bracket_dir=1):
    """Wall torch: bracket, flame, baked warm halo (alpha over transparency,
    palette-warmed remap over opaque stone)."""
    # warm the stone nearby (ordered-dither remap)
    R = 21
    for y in range(fy - R, fy + R + 1):
        for x in range(fx - R, fx + R + 1):
            d = math.hypot(x - fx, y - fy)
            if d >= R:
                continue
            p = (1.0 - d / R) * 1.25
            px = G(c, x, y)
            if px[3] == 255 and px in WARM_MAP and p > bayer(x, y):
                P(c, x, y, WARM_MAP[px])
    # translucent halo over empty air
    for y in range(fy - R, fy + R + 1):
        for x in range(fx - R, fx + R + 1):
            d = math.hypot(x - fx, y - fy)
            if d >= R - 4 or G(c, x, y)[3] != 0:
                continue
            af = (1.0 - d / (R - 4))
            lvl = af * 150
            lo = int(lvl // 30) * 30
            a = lo + 30 if (lvl - lo) / 30 > bayer(x, y) else lo
            if a > 0:
                P(c, x, y, (ORANGE[0], ORANGE[1], ORANGE[2], min(a, 140)))
    # bracket
    for i in range(5):
        P(c, fx - bracket_dir * i, fy + 6 + (i + 1) // 2, GREYD)
    rect(c, fx - 1, fy + 4, fx + 1, fy + 6, GREYD)
    P(c, fx - 1, fy + 4, GREYL)
    # flame (orange body, yellow heart + tip)
    rect(c, fx - 1, fy - 1, fx + 1, fy + 3, ORANGE)
    P(c, fx - 2, fy + 1, ORANGE); P(c, fx + 2, fy + 1, ORANGE)
    P(c, fx - 2, fy + 2, ORANGE); P(c, fx + 2, fy + 2, ORANGE)
    P(c, fx, fy + 2, YELLOW); P(c, fx, fy + 1, YELLOW)
    P(c, fx, fy, YELLOW); P(c, fx, fy - 1, YELLOW)
    P(c, fx, fy - 2, YELLOW); P(c, fx, fy - 3, ORANGE)
    P(c, fx, fy - 4, ORANGE)

# ------------------------------------------------------------ DUSK: mid ----
def dusk_mid():
    c = canvas()
    rng = random.Random(303)
    BASE = 222  # below floor line for parallax slack
    # left group
    entablature(c, 18, 96, 80, 90, rng, 'right')
    column(c, 26, 40, 92, BASE, rng)                      # intact, holds beam
    column(c, 66, 79, 126, BASE, rng, broken=True, capital=False)
    # right group
    entablature(c, 388, 462, 72, 82, rng, 'left')
    column(c, 442, 456, 84, BASE, rng, hi_side='right')
    column(c, 402, 415, 118, BASE, rng, broken=True, capital=False, hi_side='right')
    # banners hung from entablature undersides
    banner(c, 84, 94, 92, rng, RED, MAROON, 36)
    banner(c, 390, 400, 84, rng, PURPLE, INDIGO, 40)
    # rubble at column feet
    for rx, ry in ((50, 219), (56, 221), (94, 220), (390, 221), (424, 219), (430, 221)):
        rect(c, rx, ry, rx + 3 + rng.randrange(0, 3), 222, SLATE)
        P(c, rx + 1, ry, GREYD)
    # torches on inner faces of the tall columns
    torch(c, 48, 142, bracket_dir=1)
    torch(c, 434, 142, bracket_dir=-1)
    return c

# ------------------------------------------------------- ground (shared) ---
DARKER = {GREYL: GREY, GREY: GREYM, GREYM: GREYD, GREYD: SLATE, MAROON: SLATE,
          SLATE: NIGHT, OLIVE: SLATE, LEAF: OLIVE, SEA: LEAF, MOSSY: OLIVE,
          BROWN: MAROON, BROWNL: BROWN, NIGHT: NIGHT, GOLDD: OLIVE}

def flagstones(c, rng, mossy=False):
    courses = [(200, 220), (222, 242), (244, 264), (266, 269)]
    joints = [221, 243, 265]
    dirt_cols = set()
    moss_top = set()
    # stones
    for ci, (y0, y1) in enumerate(courses):
        x = -rng.randrange(0, 34)
        prev_dirt = True  # no dirt pocket flush against the stage edge
        while x < W:
            w = rng.randrange(40, 74)
            x1 = min(x + w, W - 1)
            xs = max(x, 0)
            is_dirt = mossy and not prev_dirt and rng.random() < 0.22
            prev_dirt = is_dirt
            if is_dirt:
                rect(c, xs, y0, x1, y1, MAROON)  # dark earth base
                for _ in range(max(2, w // 12)):  # soil blobs
                    bx_, by_ = rng.randrange(xs, x1 + 1), rng.randrange(y0, y1 + 1)
                    for _ in range(rng.randrange(10, 26)):
                        if xs <= bx_ <= x1 and y0 <= by_ <= y1:
                            P(c, bx_, by_, BROWN)
                        bx_ += rng.choice((-1, 0, 1))
                        by_ += rng.choice((-1, 0, 1))
                for _ in range(w // 4):  # sparse olive flecks
                    P(c, rng.randrange(xs, x1 + 1), rng.randrange(y0, y1 + 1), OLIVE)
                if ci == 0:  # lit lip, only where the pocket meets the arena edge
                    for xx in range(xs, x1 + 1):
                        if bayer(xx, y0) < 0.6:
                            P(c, xx, y0, BROWNL)
                if ci == 0:
                    dirt_cols.update(range(xs, x1 + 1))
                for _ in range(w // 9):  # buried pebbles
                    px_, py_ = rng.randrange(xs, x1 + 1), rng.randrange(y0 + 1, y1)
                    P(c, px_, py_, GREYD)
            else:
                roll = rng.random()
                base = GREYD if roll < 0.72 else GREYM
                worn = roll >= 0.92
                for yy in range(y0, y1 + 1):
                    for xx in range(xs, x1 + 1):
                        P(c, xx, yy, base)
                if worn:  # elliptical patch of deeper wear (chunky 2x2 dither)
                    ex_, ey_ = (xs + x1) / 2.0, (y0 + y1) / 2.0
                    erx, ery = (x1 - xs) * 0.36, (y1 - y0) * 0.42
                    for yy in range(y0 + 2, y1):
                        for xx in range(xs + 2, x1 - 1):
                            if (((xx - ex_) / erx) ** 2 + ((yy - ey_) / ery) ** 2 <= 1.0
                                    and bayer(xx // 2, yy // 2) < 0.4):
                                P(c, xx, yy, SLATE)
                hi = GREYM if base == GREYD else GREY
                for xx in range(xs, x1 + 1):
                    P(c, xx, y0, hi)
                    P(c, xx, y1, SLATE)
                for yy in range(y0, y1 + 1):  # vertical joint
                    P(c, x1, yy, NIGHT)
                    if bayer(x1 - 1, yy) < 0.5:
                        P(c, x1 - 1, yy, SLATE)
                for _ in range(w // 6):  # wear speckles
                    px_, py_ = rng.randrange(xs, x1 + 1), rng.randrange(y0 + 1, y1)
                    P(c, px_, py_, rng.choice([SLATE, GREYM if base == GREYD else GREYD]))
            x += w + 1
    for jy in joints:  # horizontal joints
        for x in range(W):
            P(c, x, jy, NIGHT if bayer(x, jy) < 0.85 else SLATE)
    # cracks
    for _ in range(9 if mossy else 6):
        cx_, cy_ = rng.randrange(10, W - 10), rng.randrange(202, 240)
        for _ in range(rng.randrange(8, 22)):
            P(c, cx_, cy_, NIGHT)
            if rng.random() < 0.25:
                P(c, cx_ + rng.choice((-1, 1)), cy_, MAROON)
            cx_ += rng.choice((-1, 0, 1))
            cy_ += rng.choice((0, 1, 1))
            if cy_ > 268:
                break
    # moss blobs (moonlit)
    if mossy:
        for _ in range(20):
            mx_ = rng.randrange(4, W - 4)
            my_ = 200 + min(rng.randrange(0, 40), rng.randrange(0, 40))
            px_, py_ = mx_, my_
            pts = set()
            for _ in range(rng.randrange(10, 26)):
                pts.add((px_, py_))
                px_ += rng.choice((-1, -1, 0, 1, 1))
                py_ += rng.choice((-1, 0, 0, 1))
                py_ = max(200, min(268, py_))
            for (px_, py_) in pts:
                P(c, px_, py_, SEA if bayer(px_, py_) < 0.3 else LEAF)
            for (px_, py_) in pts:  # top highlight
                if (px_, py_ - 1) not in pts:
                    if py_ == 200:
                        moss_top.add(px_)
                    if bayer(px_, py_) < 0.6:
                        P(c, px_, py_, MOSSY)
    # depth falloff toward bottom
    for y in range(214, H):
        t = (y - 214) / (H - 1 - 214)
        for x in range(W):
            px = G(c, x, y)
            if px[3] == 255 and bayer(x, y) < t * 0.9:
                P(c, x, y, DARKER.get(px, px))
            if y > 252 and px[3] == 255 and bayer(x + 2, y + 1) < (t - 0.55) * 1.4:
                px2 = G(c, x, y)
                P(c, x, y, DARKER.get(px2, px2))
    # arena edge highlight (the feet line) — exactly row 200
    for x in range(W):
        if x in moss_top:
            P(c, x, FLOOR, MOSSY)
        elif x in dirt_cols:
            P(c, x, FLOOR, GREY)
        else:
            P(c, x, FLOOR, GREYL)
    # notches where course-0 vertical joints meet the edge
    for x in range(W):
        if G(c, x, 201) == NIGHT and x not in dirt_cols:
            P(c, x, FLOOR, GREYM)
    # pebbles sitting against the edge
    for _ in range(6 if mossy else 8):
        px_ = rng.randrange(8, W - 8)
        P(c, px_, 200, GREYM); P(c, px_ + 1, 200, GREYM)
        P(c, px_, 201, GREYD); P(c, px_ + 1, 201, MAROON)
    # grass tufts hugging the edge
    tuft_cols = (LEAF, MOSSY) if not mossy else (LEAF, SEA)
    for _ in range(5 if not mossy else 4):
        tx = rng.randrange(12, W - 12)
        for i, hgt in enumerate((2, 3, 2, 3, 2)):
            for yy in range(200, 200 + hgt):
                P(c, tx + i - 2, yy, tuft_cols[0])
            P(c, tx + i - 2, 200, tuft_cols[1] if i % 2 == 0 else tuft_cols[0])
    return c

def dusk_ground():
    return flagstones(canvas(), random.Random(404), mossy=False)

# --------------------------------------------------------- MOONLIT: sky ----
def moon_sky():
    c = canvas()
    vgrad(c, [(0, BLACK), (150, NIGHT), (269, NIGHT)])
    mx, my, mr = 140, 64, 27
    for y in range(my - mr - 13, my + mr + 14):  # cold halo
        for x in range(mx - mr - 13, mx + mr + 14):
            d = math.hypot(x - mx, y - my)
            if mr < d < mr + 13:
                t = 1.0 - (d - mr) / 13.0
                if t * 0.6 > bayer(x, y):
                    P(c, x, y, INDIGO)
    moon(c, mx, my, mr, [(-9, -4, 4, PALEBL), (6, 7, 3, GREYL), (12, -6, 2, GREYL),
                         (-4, 13, 2, GREYL), (-15, 6, 2, GREYL), (2, -12, 2, PALEBL),
                         (9, 1, 1, GREYL), (-7, 5, 1, GREYL)])
    stars(c, random.Random(505), 150, 190, (mx, my, mr), big_frac=0.15, cold=True)
    return c

# --------------------------------------------------------- MOONLIT: far ----
def dead_tree(c, rng, bx, by, h):
    lean = rng.randrange(-3, 4)
    # tapering trunk
    line(c, bx, by, bx + lean, by - h, BLACK)
    line(c, bx + 1, by, bx + lean + 1, by - h // 2, BLACK)
    line(c, bx - 1, by, bx, by - h // 3, BLACK)
    for i in range(rng.randrange(3, 5)):
        t = 0.35 + 0.16 * i + rng.random() * 0.08
        sx = round(bx + lean * t)
        sy = round(by - h * t)
        side = rng.choice((-1, 1))
        ln = max(4, round(h * (0.42 - 0.09 * i)))
        ex = sx + side * ln
        ey = sy - rng.randrange(2, max(3, ln // 2 + 1))
        line(c, sx, sy, ex, ey, BLACK)
        # twig
        mx_, my_ = (sx + ex) // 2, (sy + ey) // 2
        line(c, mx_, my_, mx_ + side * 3, my_ - rng.randrange(2, 5), BLACK)
        line(c, ex, ey, ex + side * 2, ey - 2, BLACK)

def moon_far():
    c = canvas()
    rng = random.Random(606)
    pts = [(0, 196), (60, 192), (120, 197), (200, 193), (260, 198),
           (330, 192), (400, 197), (479, 193)]
    ridge_fill(c, pts, BLACK)
    # broken abbey, gable rising across the moon glow
    # right wall (lower, broken)
    for x in range(166, 214):
        top = 130 + (x - 166) // 3 + (rng.randrange(0, 4) if x > 196 else 0)
        for y in range(top, H):
            P(c, x, y, BLACK)
    # gable
    for x in range(112, 190):
        apex = 150
        top = 76 + abs(x - apex) * 7 // 10
        for y in range(min(top, 132), H):
            P(c, x, y, BLACK)
    # rose window (punched hole shows sky/moon)
    for y in range(88, 110):
        for x in range(140, 162):
            d2 = (x - 150) ** 2 + (y - 98) ** 2
            if d2 <= 49:
                P(c, x, y, (0, 0, 0, 0))
    # spokes of tracery
    for ang in range(0, 360, 60):
        a = math.radians(ang)
        line(c, 150, 98, 150 + round(7 * math.cos(a)), 98 - round(7 * math.sin(a)), BLACK)
    P(c, 150, 98, BLACK)
    # lancet window holes
    for lx in (128, 146, 164):
        for y in range(142, 158):
            for x in range(lx, lx + 4):
                peak = 142 + abs(x - lx - 1)
                if y >= peak:
                    P(c, x, y, (0, 0, 0, 0))
    # ruined wall fragment further right
    for x in range(224, 252):
        top = 168 - (6 if 232 < x < 244 else 0) + rng.randrange(0, 3)
        for y in range(top, H):
            P(c, x, y, BLACK)
    # dead forest
    for bx, h in ((34, 64), (70, 84), (262, 70), (300, 92), (348, 60),
                  (414, 88), (455, 68), (102, 52)):
        # ground y at bx
        i = 0
        while i + 1 < len(pts) and pts[i + 1][0] < bx:
            i += 1
        (x0, y0), (x1, y1) = pts[i], pts[min(i + 1, len(pts) - 1)]
        gy = y0 if x1 == x0 else round(y0 + (y1 - y0) * (bx - x0) / (x1 - x0))
        dead_tree(c, rng, bx, gy + 2, h)
    return c

# --------------------------------------------------------- MOONLIT: mid ----
def vine(c, x0, y0, length, rng, phase=0.0):
    for t in range(length):
        x = x0 + round(1.4 * math.sin(t * 0.33 + phase))
        y = y0 + t
        P(c, x, y, LEAF)
        if t % 5 == 2:
            side = 1 if (t // 5) % 2 == 0 else -1
            P(c, x + side, y, SEA)
            P(c, x + side, y + 1, LEAF)
    P(c, x0 + round(1.4 * math.sin((length - 1) * 0.33 + phase)), y0 + length - 1, MOSSY)

def overhang(c, rng, x0, x1):
    """Clumpy foliage canopy hanging from the top edge of the frame."""
    clumps = []
    n = max(2, (x1 - x0) // 24)
    for i in range(n + 1):
        cx = x0 + i * (x1 - x0) // n + rng.randrange(-6, 7)
        cy = rng.randrange(-6, 3)
        rx = rng.randrange(11, 18)
        ry = rng.randrange(7, 12)
        clumps.append((cx, cy, rx, ry))
    lo = {}
    for cx, cy, rx, ry in clumps:
        for y in range(0, cy + ry + 1):
            for x in range(max(0, cx - rx), min(W - 1, cx + rx) + 1):
                if ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1.0:
                    P(c, x, y, SLATE if bayer(x, y) < 0.45 else LEAF)
                    lo[x] = max(lo.get(x, 0), y)
    # ragged fringe: highlights, dips and drips
    for x, y in sorted(lo.items()):
        b = bayer(x, 7)
        if b < 0.3:
            P(c, x, y, MOSSY)
        elif b < 0.55:
            P(c, x, y, SEA)
        if rng.random() < 0.18:
            P(c, x, y + 1, LEAF)
            if rng.random() < 0.4:
                P(c, x, y + 2, LEAF)
                P(c, x, y + 3, SEA)
        elif rng.random() < 0.15:
            P(c, x, y, (0, 0, 0, 0))  # nibble the edge

def moss_patch(c, rng, cx, cy, n):
    px_, py_ = cx, cy
    for _ in range(n):
        if G(c, px_, py_)[3] == 255:
            P(c, px_, py_, SEA if bayer(px_, py_) < 0.35 else LEAF)
        px_ += rng.choice((-1, 0, 1))
        py_ += rng.choice((-1, 0, 1, 1))

def ruin_pillar(c, x0, x1, ytop, ybase, rng, hi_side='left'):
    body, hi, sh = SLATE, GREYD, MAROON
    rect(c, x0, ytop, x1, ybase, body)
    # jagged broken top
    for xx in range(x0, x1 + 1):
        cut = rng.randrange(0, 8)
        for yy in range(ytop, ytop + cut):
            P(c, xx, yy, (0, 0, 0, 0))
        P(c, xx, ytop + cut, hi)
    # block courses
    y = ytop + 10
    while y < ybase - 4:
        for xx in range(x0, x1 + 1):
            if bayer(xx, y) < 0.65:
                P(c, xx, y, sh)
        # vertical block seam, alternating
        sx = x0 + ((x1 - x0) // 2 + (5 if (y // 10) % 2 else 0)) % max(1, x1 - x0)
        for yy in range(y - 9, y):
            if G(c, x0 + sx % (x1 - x0), yy)[3] == 255 and bayer(sx, yy) < 0.5:
                P(c, x0 + sx % (x1 - x0), yy, sh)
        y += 10
    for yy in range(ytop, ybase + 1):
        if hi_side == 'left':
            if G(c, x0, yy)[3] == 255:
                P(c, x0, yy, hi); P(c, x1, yy, sh)
        else:
            if G(c, x1, yy)[3] == 255:
                P(c, x1, yy, hi); P(c, x0, yy, sh)
    speckle(c, x0, ytop, x1, ybase, [sh, NIGHT], rng, 0.05)

def moon_mid():
    c = canvas()
    rng = random.Random(707)
    BASE = 222
    # left ruin pillar + broken lintel
    ruin_pillar(c, 26, 44, 72, BASE, rng)
    entablature(c, 14, 66, 62, 71, rng, 'right', body=SLATE, hi=GREYD, sh=MAROON)
    ruin_pillar(c, 80, 96, 154, BASE, rng)
    # right pillars
    ruin_pillar(c, 436, 454, 84, BASE, rng, hi_side='right')
    ruin_pillar(c, 386, 401, 144, BASE, rng, hi_side='right')
    entablature(c, 428, 474, 74, 83, rng, 'left', body=SLATE, hi=GREYD, sh=MAROON)
    # moss on pillars
    for cx_, cy_, n in ((30, 90, 26), (40, 130, 30), (33, 180, 22), (88, 160, 24),
                        (90, 200, 20), (442, 100, 28), (450, 150, 26), (446, 196, 22),
                        (392, 152, 22), (396, 190, 18), (30, 210, 18), (448, 212, 18)):
        moss_patch(c, rng, cx_, cy_, n)
    # foliage overhang, top corners: clumpy ragged canopy
    overhang(c, rng, -8, 86)
    overhang(c, rng, 400, 492)
    # hanging vines (edges only — keep duel zone clean)
    vine(c, 12, 12, 46, rng, 0.0)
    vine(c, 30, 10, 64, rng, 1.3)
    vine(c, 48, 8, 38, rng, 2.1)
    vine(c, 64, 66, 30, rng, 0.7)   # from lintel
    vine(c, 58, 70, 48, rng, 2.6)
    vine(c, 418, 9, 56, rng, 1.9)
    vine(c, 436, 12, 40, rng, 0.4)
    vine(c, 462, 10, 70, rng, 2.9)
    vine(c, 430, 80, 42, rng, 1.1)  # from lintel
    # vines wrapping pillars
    for t in range(0, 130, 2):
        x = 35 + round(8 * math.sin(t * 0.16))
        y = 84 + t
        if G(c, x, y)[3] == 255 and bayer(x, y) < 0.7:
            P(c, x, y, LEAF)
            if t % 8 == 0:
                P(c, x + 1, y, SEA)
    for t in range(0, 120, 2):
        x = 445 + round(7 * math.sin(t * 0.18 + 1.0))
        y = 96 + t
        if G(c, x, y)[3] == 255 and bayer(x, y) < 0.7:
            P(c, x, y, LEAF)
            if t % 8 == 4:
                P(c, x - 1, y, SEA)
    # fireflies (subtle, near the greenery)
    for fx, fy in ((108, 156), (372, 164), (64, 118)):
        P(c, fx, fy, (LIME[0], LIME[1], LIME[2], 210))
        P(c, fx + 1, fy, (LIME[0], LIME[1], LIME[2], 80))
    # rubble at bases
    for rx_, ry_ in ((52, 219), (60, 221), (104, 220), (376, 220), (410, 219), (462, 221)):
        rect(c, rx_, ry_, rx_ + 3 + rng.randrange(0, 3), 222, SLATE)
        P(c, rx_ + 1, ry_, GREYD)
        if rng.random() < 0.6:
            P(c, rx_ + 2, ry_ - 1, LEAF)
    return c

def moon_ground():
    return flagstones(canvas(), random.Random(808), mossy=True)

# ---------------------------------------------------------------- output ---
def save(c, path):
    rows = []
    for y in range(len(c)):
        row = bytearray()
        for px in c[y]:
            row += bytes(px)
        rows.append(row)
    write_png(path, len(c[0]), len(c), rows)

def composite(layers):
    out = [row[:] for row in layers[0]]
    for lay in layers[1:]:
        for y in range(len(out)):
            for x in range(len(out[0])):
                px = lay[y][x]
                if px[3]:
                    blend_px(out, x, y, px)
    return out

def scale(c, f):
    out = []
    for row in c:
        srow = []
        for px in row:
            srow.extend([px] * f)
        for _ in range(f):
            out.append(srow[:])
    return out

def paste(dst, src, ox, oy):
    for y in range(len(src)):
        for x in range(len(src[0])):
            P(dst, ox + x, oy + y, src[y][x])

def add_guides(c, f):
    """Preview-only guides: floor line + central-50% bounds (pink, dashed)."""
    for x in range(0, len(c[0]), 6):
        for i in range(3):
            P(c, x + i, FLOOR * f, PINK)
    for gx in (120, 360):
        for y in range(60 * f, FLOOR * f, 6):
            for i in range(3):
                P(c, gx * f, y + i, PINK)

def main():
    stages = {
        'dusk_citadel':  {'sky': dusk_sky, 'far': dusk_far, 'mid': dusk_mid, 'ground': dusk_ground},
        'moonlit_ruins': {'sky': moon_sky, 'far': moon_far, 'mid': moon_mid, 'ground': moon_ground},
    }
    comps = {}
    for stage, layers in stages.items():
        outdir = os.path.join(ROOT, 'assets', 'stages', stage)
        os.makedirs(outdir, exist_ok=True)
        built = {}
        for name, fn in layers.items():
            built[name] = fn()
            save(built[name], os.path.join(outdir, name + '.png'))
            print('wrote', os.path.join(outdir, name + '.png'))
        comps[stage] = composite([built['sky'], built['far'], built['mid'], built['ground']])

    # ---- previews (not committed assets; deterministic regardless) ----
    sheet = canvas(W * 2, H * 4 + 4)
    for i, (stage, comp) in enumerate(comps.items()):
        s2 = scale(comp, 2)
        add_guides(s2, 2)
        paste(sheet, s2, 0, i * (H * 2 + 4))
    for y in range(len(sheet)):
        for x in range(len(sheet[0])):
            if sheet[y][x][3] == 0:
                sheet[y][x] = (24, 24, 24, 255)
    save(sheet, '/tmp/bsw_preview_stages.png')
    print('wrote /tmp/bsw_preview_stages.png')

    for stage, comp in comps.items():
        s2 = scale(comp, 2)
        add_guides(s2, 2)
        save(s2, '/tmp/bsw_preview_stages_%s.png' % stage)
        # ground close-up rows 184..270 at 3x
        crop = [row[:] for row in comp[184:H]]
        s3 = scale(crop, 3)
        for x in range(0, W * 3, 6):
            for i in range(3):
                P(s3, x + i, (FLOOR - 184) * 3, PINK)
        save(s3, '/tmp/bsw_preview_stages_ground_%s.png' % stage)
        print('wrote previews for', stage)

if __name__ == '__main__':
    main()
