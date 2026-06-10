#!/usr/bin/env python3
"""Bit-Swords UI kit + title logo generator.

Deterministic, stdlib-only (no PIL, no randomness). Re-running reproduces the
committed PNGs in assets/ui/ byte-for-byte.

Outputs (assets/ui/):
  panel_stone.png      48x48   9-slice stone panel, gold trim, 16px corners
  panel_dark.png       48x48   9-slice dark overlay panel
  healthbar_frame.png  212x24  gold frame, inner recess exactly 204x16 at (4,4)
  pip_on.png           14x14   lit round-win gem
  pip_off.png          14x14   hollow socket
  cursor_sword.png     18x12   right-pointing menu cursor sword
  vs_emblem.png        48x48   crossed swords over shield
  title_logo.png       264x96  'BIT SWORDS' arcade logo

Usage: python3 tools/gen_art_ui.py [out_dir]
"""
import os
import struct
import sys
import zlib


# ---------------------------------------------------------------- PNG writer
def write_png(path, w, h, rows):
    raw = b''.join(b'\x00' + r for r in rows)

    def chunk(t, d):
        return struct.pack('>I', len(d)) + t + d + struct.pack(
            '>I', zlib.crc32(t + d) & 0xffffffff)

    data = (b'\x89PNG\r\n\x1a\n'
            + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw, 9))
            + chunk(b'IEND', b''))
    open(path, 'wb').write(data)


# ------------------------------------------------------- DawnBringer32 subset
def hx(s):
    return (int(s[1:3], 16), int(s[3:5], 16), int(s[5:7], 16), 255)


BLACK = hx('#000000')
DEEP = hx('#222034')   # near-black blue
PLUM = hx('#45283c')   # dark shadow
UMBER = hx('#663931')
RUST = hx('#8f563b')
ORANGE = hx('#df7126')
GOLD = hx('#d9a066')
CREAM = hx('#eec39a')
YELLOW = hx('#fbf236')
NAVY = hx('#3f3f74')
PERI = hx('#5b6ee1')
ICE = hx('#cbdbfc')
WHITE = hx('#ffffff')
STEEL = hx('#9badb7')
GREY = hx('#847e87')   # light stone glint
GREY2 = hx('#696a6a')  # stone light
GREY3 = hx('#595652')  # stone base
SLATE = hx('#323c39')  # stone pit / off gem
DGOLD = hx('#8a6f30')  # dark gold trim

SHADOW60 = (0, 0, 0, 153)  # drop shadow, ~60% alpha (explicitly allowed)

BAYER4 = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]


# ------------------------------------------------------------------ canvas
class Img:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.px = [[(0, 0, 0, 0)] * w for _ in range(h)]

    def set(self, x, y, c):
        if 0 <= x < self.w and 0 <= y < self.h:
            self.px[y][x] = c

    def get(self, x, y):
        if 0 <= x < self.w and 0 <= y < self.h:
            return self.px[y][x]
        return (0, 0, 0, 0)

    def fill(self, x0, y0, x1, y1, c):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                self.set(x, y, c)

    def ring(self, x0, y0, x1, y1, c):
        for x in range(x0, x1 + 1):
            self.set(x, y0, c)
            self.set(x, y1, c)
        for y in range(y0, y1 + 1):
            self.set(x0, y, c)
            self.set(x1, y, c)

    def bevel_ring(self, x0, y0, x1, y1, light, dark, mid):
        """Top+left light, bottom+right dark, opposing corners mid."""
        for x in range(x0, x1 + 1):
            self.set(x, y0, light)
            self.set(x, y1, dark)
        for y in range(y0, y1 + 1):
            self.set(x0, y, light)
            self.set(x1, y, dark)
        self.set(x1, y0, mid)
        self.set(x0, y1, mid)

    def outline(self, color):
        """1px outline around all opaque pixels (8-neighbourhood)."""
        solid = [[self.px[y][x][3] > 0 for x in range(self.w)]
                 for y in range(self.h)]
        for y in range(self.h):
            for x in range(self.w):
                if solid[y][x]:
                    continue
                near = False
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        nx, ny = x + dx, y + dy
                        if 0 <= nx < self.w and 0 <= ny < self.h and solid[ny][nx]:
                            near = True
                if near:
                    self.set(x, y, color)

    def rows(self):
        return [b''.join(bytes(p) for p in row) for row in self.px]


def save(im, path):
    write_png(path, im.w, im.h, im.rows())


# =============================================================== panel_stone
def stone_color(x, y):
    """Weathered stone blocks; period 16 divides the 16px center tile, so the
    9-slice center and edges tile seamlessly."""
    by = y % 16
    course = by // 8
    ly = by % 8
    joint_x = 15 if course == 0 else 7
    bx = x % 16
    if ly == 7 or bx == joint_x:
        return SLATE                      # mortar
    lx = (bx - joint_x - 1) % 16          # 0..14 across the brick
    if ly == 0 or lx == 0:
        return GREY2                      # top/left catch-light on each block
    if (lx, ly) in ((9, 3), (3, 5)):
        return GREY                       # worn glints
    if (lx, ly) in ((5, 2), (11, 4)):
        return SLATE                      # pits
    return GREY3


def rivet(im, cx, cy):
    """Small gold diamond rivet."""
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            d = abs(dx) + abs(dy)
            if d <= 2:
                if d == 2:
                    c = DGOLD
                elif dy < 0:
                    c = CREAM
                else:
                    c = GOLD
                im.set(cx + dx, cy + dy, c)


def panel_stone():
    im = Img(48, 48)
    im.ring(0, 0, 47, 47, DGOLD)                       # outer dark gold line
    im.ring(1, 1, 46, 46, GOLD)                        # main gold
    im.bevel_ring(2, 2, 45, 45, CREAM, DGOLD, GOLD)    # top-light bevel
    im.ring(3, 3, 44, 44, GOLD)                        # main gold
    im.ring(4, 4, 43, 43, PLUM)                        # shadow under trim
    for y in range(5, 43):
        for x in range(5, 43):
            im.set(x, y, stone_color(x, y))
    for cx, cy in ((7, 7), (40, 7), (7, 40), (40, 40)):
        rivet(im, cx, cy)
    return im


# ================================================================ panel_dark
def panel_dark():
    im = Img(48, 48)
    im.ring(0, 0, 47, 47, NAVY)
    im.ring(1, 1, 46, 46, PERI)
    im.ring(2, 2, 45, 45, NAVY)
    im.fill(3, 3, 44, 44, DEEP)
    # small corner accents (inside 16px corners; edges stay uniform/tileable)
    for cx, cy, sx, sy in ((4, 4, 1, 1), (43, 4, -1, 1),
                           (4, 43, 1, -1), (43, 43, -1, -1)):
        im.set(cx, cy, PERI)
        im.set(cx + sx, cy, NAVY)
        im.set(cx, cy + sy, NAVY)
    return im


# =========================================================== healthbar_frame
def healthbar_frame():
    im = Img(212, 24)
    im.ring(0, 0, 211, 23, DGOLD)
    im.ring(1, 1, 210, 22, GOLD)
    im.bevel_ring(2, 2, 209, 21, CREAM, DGOLD, GOLD)
    im.ring(3, 3, 208, 20, PLUM)
    im.fill(4, 4, 207, 19, DEEP)   # recess: exactly 204x16 at (4,4)
    # corner studs on the gold
    for x, y in ((1, 1), (210, 1)):
        im.set(x, y, CREAM)
    for x, y in ((1, 22), (210, 22)):
        im.set(x, y, DGOLD)
    return im


# ===================================================================== pips
def _diamond_mask(n=14):
    m = set()
    for y in range(n):
        w = 2 * (min(y, n - 1 - y) + 1)
        x0 = n // 2 - w // 2
        for x in range(x0, x0 + w):
            m.add((x, y))
    return m


def _edge_of(mask):
    e = set()
    for (x, y) in mask:
        for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            if (x + dx, y + dy) not in mask:
                e.add((x, y))
                break
    return e


def pip(on):
    im = Img(14, 14)
    mask = _diamond_mask(14)
    edge = _edge_of(mask)
    inner_edge = _edge_of(mask - edge)
    for (x, y) in mask:
        dx, dy = x - 6.5, y - 6.5
        if on:
            if (x, y) in edge:
                im.set(x, y, DGOLD)
            elif abs(abs(dx) - abs(dy)) < 1.0:   # facet seams (diagonal cross)
                im.set(x, y, CREAM if dy < 0 else GOLD)
            elif abs(dx) >= abs(dy):             # left / right facets
                im.set(x, y, YELLOW if dx < 0 else GOLD)
            else:                                # top / bottom facets
                im.set(x, y, YELLOW if dy < 0 else ORANGE)
        else:
            if (x, y) in edge:
                im.set(x, y, SLATE)
            elif (x, y) in inner_edge:
                im.set(x, y, BLACK if dy < 0 else SLATE)
            else:
                im.set(x, y, DEEP)
    if on:
        im.set(6, 3, WHITE)
        im.set(5, 4, WHITE)
        im.outline(DGOLD if False else DEEP)
    else:
        im.outline(DEEP)
    return im


# ============================================================== cursor_sword
CURSOR_ART = [
    "..................",
    "..................",
    "......EE..........",
    "......GG..........",
    "..G...GG..CCCCC...",
    ".EGHUHGG.CCCCCCCC.",
    ".GGHUHGG.SSSSSSSS.",
    "..G...GG..SSSSS...",
    "......GR..........",
    "......RR..........",
    "..................",
    "..................",
]
_CKEY = {'G': GOLD, 'E': CREAM, 'R': DGOLD, 'H': PLUM, 'U': UMBER,
         'C': ICE, 'S': STEEL, 'W': WHITE}


def cursor_sword():
    im = Img(18, 12)
    for y, row in enumerate(CURSOR_ART):
        for x, ch in enumerate(row):
            if ch in _CKEY:
                im.set(x, y, _CKEY[ch])
    im.set(10, 5, WHITE)   # blade glint near the guard
    im.outline(DEEP)
    return im


# ================================================================= vs_emblem
def _draw_sword_diag(im):
    """One sword: hilt bottom-left -> tip top-right, on its own layer."""
    # blade i = distance along the diagonal from (10, 38); 2x2 stamps -> thick
    for i in range(8, 32):
        x, y = 10 + i, 38 - i
        if i >= 30:                      # tapered tip
            im.set(x, y, ICE)
        else:
            im.set(x, y, ICE)            # upper-left edge (light)
            im.set(x + 1, y, ICE)
            im.set(x, y + 1, ICE)
            im.set(x + 1, y + 1, STEEL)  # lower-right shade
    im.set(41, 7, WHITE)                 # tip glint
    im.set(40, 8, WHITE)
    # cross-guard, perpendicular to blade, at i = 7
    gx, gy = 17, 31
    for k in range(-3, 4):
        c = CREAM if abs(k) == 3 else GOLD
        im.set(gx + k, gy + k, c)
        im.set(gx + k + 1, gy + k - 1, c if abs(k) == 3 else DGOLD)
    # grip
    for i in range(3, 7):
        x, y = 10 + i, 38 - i
        im.set(x, y, UMBER)
        im.set(x + 1, y + 1, PLUM)
    # pommel
    for dx in range(-1, 2):
        for dy in range(-1, 2):
            if abs(dx) + abs(dy) <= 1:
                im.set(12 + dx, 36 + dy, GOLD)
    im.set(12, 35, CREAM)


def vs_emblem():
    im = Img(48, 48)
    # sword A (to the right) and mirrored sword B drawn on one layer
    lay = Img(48, 48)
    _draw_sword_diag(lay)
    mir = Img(48, 48)
    for y in range(48):
        for x in range(48):
            c = lay.get(x, y)
            if c[3]:
                mir.set(47 - x, y, c)
    lay_m = mir
    lay.outline(DEEP)
    lay_m.outline(DEEP)
    for y in range(48):
        for x in range(48):
            c = lay_m.get(x, y)
            if c[3]:
                im.set(x, y, c)
    for y in range(48):
        for x in range(48):
            c = lay.get(x, y)
            if c[3]:
                im.set(x, y, c)

    # shield (drawn in front, then outlined onto the swords)
    sh = Img(48, 48)
    sx0, sy0, sw, shh = 14, 14, 20, 21
    mask = set()
    for r in range(shh):
        if r < 11:
            hw = sw // 2
        else:
            hw = max(1, sw // 2 - round((r - 10) * 9 / 10))
        x0 = sx0 + sw // 2 - hw
        x1 = sx0 + sw // 2 + hw - 1
        if r == 0:
            x0 += 1
            x1 -= 1
        for x in range(x0, x1 + 1):
            mask.add((x, sy0 + r))
    edge = _edge_of(mask)
    ring2 = _edge_of(mask - edge)
    ring3 = _edge_of(mask - edge - ring2)
    for (x, y) in mask:
        if (x, y) in edge:
            sh.set(x, y, DGOLD)
        elif (x, y) in ring2:
            sh.set(x, y, GOLD)
        elif (x, y) in ring3 and y > sy0 + 12:
            sh.set(x, y, SLATE)          # inner shadow toward the point
        else:
            # vertical steel gradient with ordered-dither transitions
            t = (y - sy0) / shh
            b = BAYER4[y % 4][x % 4] / 16.0
            if t < 0.18:
                c = GREY
            elif t < 0.36:
                c = GREY if b >= (t - 0.18) / 0.18 else GREY2
            elif t < 0.58:
                c = GREY2
            elif t < 0.78:
                c = GREY2 if b >= (t - 0.58) / 0.20 else GREY3
            else:
                c = GREY3
            sh.set(x, y, c)
    # boss: central gold diamond
    bx, by = 23, 22
    for dy in range(-3, 4):
        for dx in range(-3, 4):
            d = abs(dx) + abs(dy)
            if d <= 3:
                if d == 3:
                    c = DGOLD
                elif dy < 0:
                    c = CREAM
                else:
                    c = GOLD
                sh.set(bx + dx, by + dy, c)
    sh.set(bx, by - 1, WHITE)
    sh.outline(DEEP)
    for y in range(48):
        for x in range(48):
            c = sh.get(x, y)
            if c[3]:
                im.set(x, y, c)
    return im


# ================================================================ title_logo
FONT = {
    'B': ["######.",
          "#######",
          "##...##",
          "##...##",
          "######.",
          "######.",
          "##...##",
          "##...##",
          "#######",
          "######."],
    'I': ["######",
          "######",
          "..##..",
          "..##..",
          "..##..",
          "..##..",
          "..##..",
          "..##..",
          "######",
          "######"],
    'T': ["########",
          "########",
          "...##...",
          "...##...",
          "...##...",
          "...##...",
          "...##...",
          "...##...",
          "...##...",
          "...##..."],
    'S': [".######",
          "#######",
          "##.....",
          "##.....",
          "######.",
          ".######",
          ".....##",
          ".....##",
          "#######",
          "######."],
    'W': ["##......##",
          "##......##",
          "##......##",
          "##......##",
          "##..##..##",
          "##..##..##",
          "##..##..##",
          "##..##..##",
          "##########",
          ".########."],
    'O': [".#####.",
          "#######",
          "##...##",
          "##...##",
          "##...##",
          "##...##",
          "##...##",
          "##...##",
          "#######",
          ".#####."],
    'R': ["######.",
          "#######",
          "##...##",
          "##...##",
          "#######",
          "######.",
          "##.##..",
          "##..##.",
          "##..##.",
          "##...##"],
    'D': ["######.",
          "#######",
          "##...##",
          "##...##",
          "##...##",
          "##...##",
          "##...##",
          "##...##",
          "#######",
          "######."],
}
LETTER_SPACING = 6  # px between letters (at any scale)


def _word_mask(word, x0, y0, scale):
    """Pixel mask of a word. Returns (set[(x,y)], width_px, height_px)."""
    mask = set()
    cx = x0
    for ch in word:
        glyph = FONT[ch]
        gw = len(glyph[0])
        for gy, row in enumerate(glyph):
            for gx, c in enumerate(row):
                if c == '#':
                    for sy in range(scale):
                        for sx in range(scale):
                            mask.add((cx + gx * scale + sx,
                                      y0 + gy * scale + sy))
        cx += gw * scale + LETTER_SPACING
    return mask, cx - LETTER_SPACING - x0, 10 * scale


def _word_width(word, scale):
    return (sum(len(FONT[c][0]) for c in word) * scale
            + LETTER_SPACING * (len(word) - 1))


def _bevel_set(mask, depth=3):
    """Bottom `depth` px of every vertical run -> lower bevel."""
    cols = {}
    for (x, y) in mask:
        cols.setdefault(x, []).append(y)
    bev = set()
    for x, ys in cols.items():
        ys.sort()
        runs = []
        start = prev = ys[0]
        for y in ys[1:]:
            if y == prev + 1:
                prev = y
            else:
                runs.append((start, prev))
                start = prev = y
        runs.append((start, prev))
        for (a, b) in runs:
            for y in range(max(a, b - depth + 1), b + 1):
                bev.add((x, y))
    return bev


def _paint_word(im, mask, y0, h, bevel, shine):
    for (x, y) in sorted(mask):
        if (x, y) in bevel:
            im.set(x, y, DGOLD)
            continue
        if (x, y) in shine:
            im.set(x, y, WHITE)
            continue
        t = (y - y0) / (h - 1)
        if t < 0.32:
            c = CREAM
        elif t > 0.56:
            c = GOLD
        else:
            f = (t - 0.32) / 0.24
            c = CREAM if BAYER4[y % 4][x % 4] / 16.0 >= f else GOLD
        im.set(x, y, c)


def title_logo():
    W, H = 264, 96
    im = Img(W, H)
    scale = 4
    bit_w = _word_width('BIT', scale)
    sw_w = _word_width('SWORDS', scale)
    bit_x, bit_y = (W - bit_w) // 2, 6
    sw_x, sw_y = (W - sw_w) // 2, 52
    m1, _, h1 = _word_mask('BIT', bit_x, bit_y, scale)
    m2, _, h2 = _word_mask('SWORDS', sw_x, sw_y, scale)
    full = m1 | m2

    # outline = dilation ring
    out = set()
    for (x, y) in full:
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                p = (x + dx, y + dy)
                if p not in full:
                    out.add(p)

    # drop shadow (mask + outline shifted +2,+2)
    for (x, y) in full | out:
        if 0 <= x + 2 < W and 0 <= y + 2 < H:
            im.set(x + 2, y + 2, SHADOW60)
    for (x, y) in out:
        im.set(x, y, DEEP)

    # diagonal shine band across the upper third of each word (main + echo)
    def shine_set(mask, x0, y0, w, h):
        s = set()
        c = w * 0.52
        for (x, y) in mask:
            if (y - y0) >= h * 0.48:
                continue
            rel = (x - x0) + 2 * (y - y0)
            if c <= rel <= c + 18 or c - 26 <= rel <= c - 19:
                s.add((x, y))
        return s

    _paint_word(im, m1, bit_y, h1, _bevel_set(m1),
                shine_set(m1, bit_x, bit_y, bit_w, h1))
    _paint_word(im, m2, sw_y, h2, _bevel_set(m2),
                shine_set(m2, sw_x, sw_y, sw_w, h2))

    # flanking steel swords pointing inward at the BIT line
    sword = cursor_sword()
    sw2 = Img(sword.w * 2, sword.h * 2)
    for y in range(sword.h):
        for x in range(sword.w):
            c = sword.px[y][x]
            for sy in range(2):
                for sx in range(2):
                    sw2.set(x * 2 + sx, y * 2 + sy, c)
    flank_y = bit_y + (h1 - sw2.h) // 2
    lx, rx = bit_x - sw2.w - 10, bit_x + bit_w + 10
    for y in range(sw2.h):
        for x in range(sw2.w):
            c = sw2.px[y][x]
            if c[3] == 0:
                continue
            im.set(lx + x + 2, flank_y + y + 2, SHADOW60)
            im.set(rx + (sw2.w - 1 - x) + 2, flank_y + y + 2, SHADOW60)
    for y in range(sw2.h):
        for x in range(sw2.w):
            c = sw2.px[y][x]
            if c[3] == 0:
                continue
            im.set(lx + x, flank_y + y, c)
            im.set(rx + (sw2.w - 1 - x), flank_y + y, c)
    return im


# ====================================================================== main
ASSETS = {
    'panel_stone.png': panel_stone,
    'panel_dark.png': panel_dark,
    'healthbar_frame.png': healthbar_frame,
    'pip_on.png': lambda: pip(True),
    'pip_off.png': lambda: pip(False),
    'cursor_sword.png': cursor_sword,
    'vs_emblem.png': vs_emblem,
    'title_logo.png': title_logo,
}


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
        os.path.dirname(os.path.abspath(__file__)), '..', 'assets', 'ui')
    out = os.path.abspath(out)
    os.makedirs(out, exist_ok=True)
    for name, fn in ASSETS.items():
        im = fn()
        save(im, os.path.join(out, name))
        print(f'{name}  {im.w}x{im.h}')


if __name__ == '__main__':
    main()
