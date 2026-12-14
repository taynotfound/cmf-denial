#!/usr/bin/env python3
# make-font.py OUT_DIR: build the Maerz typefaces as TrueType: Maerz in five weights (Light to
# Bold) and Maerz Mono in two. Every glyph is a centre line drawn with a pen as wide as the
# weight's stroke (a monoline design: bowls are superellipses, between a circle and the rounded
# square of the icon tiles), filled at 3 px per unit with cairo and traced back to outlines with
# contourpy, so the overlaps of the strokes merge. Needs fontTools, pycairo, contourpy, numpy.
import math, os, sys
from multiprocessing import Pool

import cairo
import contourpy
import numpy as np
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

UPM = 1000
X, C, A, D, OV = 520, 700, 740, -190, 10   # x-height, cap height, ascender, descender, overshoot
N = 2.6                                     # superellipse exponent of the bowls
S = 3                                       # pixels per unit when filling
EPS = 0.35                                  # outline simplification, units
REG = 84                                    # the Regular stroke; widths are drawn for it
VERSION = "1.000"


def sq(cx, cy, rx, ry, deg, n=N):
    t = math.radians(deg)
    c, s = math.cos(t), math.sin(t)
    return (cx + rx * math.copysign(abs(c) ** (2 / n), c), cy + ry * math.copysign(abs(s) ** (2 / n), s))


def ext(p, q, e=90):
    # The segment p-q made longer at both ends, for strokes that a clip cuts flat.
    dx, dy = q[0] - p[0], q[1] - p[1]
    k = e / math.hypot(dx, dy)
    return (p[0] - dx * k, p[1] - dy * k), (q[0] + dx * k, q[1] + dy * k)


class G:
    """One glyph's strokes, in units, for one stroke width."""

    def __init__(self, w, kx=1.0):
        self.w, self.h, self.kx = w, w / 2, kx
        self.ops = []
        self.tf = None   # optional point transform, for glyphs made from others (9 from 6)
        self.dx, self.dy = 0, 0

    def _pt(self, p):
        x, y = p
        if self.tf:
            x, y = self.tf(x, y)
        return (x * self.kx + self.dx, y + self.dy)

    def _clip(self, clip):
        if clip is None:
            return None
        x0, y0, x1, y1 = clip
        a, b = self._pt((x0, y0)), self._pt((x1, y1))
        return (min(a[0], b[0]), min(a[1], b[1]), max(a[0], b[0]), max(a[1], b[1]))

    def path(self, *segs, cap="butt", join="round", clip=None, closed=False, width=None):
        pts = []
        for s in segs:
            if s[0] == "arc":
                _, cx, cy, rx, ry, a0, a1, *n = s
                k = max(8, int(abs(a1 - a0)))
                pts += [sq(cx, cy, rx, ry, a0 + (a1 - a0) * i / k, *n) for i in range(k + 1)]
            else:
                pts.append(s)
        self.ops.append(("stroke", [self._pt(p) for p in pts], cap, join, self._clip(clip), closed,
                         width or self.w))

    def line(self, p, q, clip=None, width=None, cap="butt"):
        if clip is not None:
            p, q = ext(p, q)
        self.path(p, q, clip=clip, width=width, cap=cap)

    def stem(self, x, y0, y1):
        self.path((x, y0), (x, y1))

    def bar(self, x0, x1, y):
        self.path((x0, y), (x1, y))

    def ring(self, cx, cy, rx, ry, n=N, width=None):
        self.path(("arc", cx, cy, rx, ry, 0, 360, n), closed=True, width=width)

    def arc(self, cx, cy, rx, ry, a0, a1, n=N, width=None):
        self.path(("arc", cx, cy, rx, ry, a0, a1, n), width=width)

    def dot(self, cx, cy, d=None):
        d = d or self.dotsize()
        k = 64
        self.ops.append(("fill", [self._pt(sq(cx, cy, d / 2, d / 2, 360 * i / k, 2.4)) for i in range(k)]))

    def dotsize(self):
        return self.w * 1.18 + 10

    def mark(self, fn, cx, y0):
        # An accent drawn by fn around (cx, y0) on top of this glyph.
        fn(self, cx, y0)


# ---- Lowercase ---------------------------------------------------------------------------

def arch(g, x0, x1, top=None, a1=0, rise=None):
    # The shoulder of n, h, m, r: from the left stem over to the right, down to the baseline.
    rx = (x1 - x0) / 2
    ry = rise or min(rx, 160)
    yc = X - g.h + OV / 2 - ry
    segs = [(x0, yc), ("arc", x0 + rx, yc, rx, ry, 180, a1)]
    if a1 == 0:
        segs.append((x1, 0))
    g.path(*segs)


def bowl(g, cx, rx=165, top=X):
    g.ring(cx, top / 2, rx, top / 2 + OV - g.h)


def g_n(g): g.stem(0, 0, X); arch(g, 0, 300)
def g_h(g): g.stem(0, 0, A); arch(g, 0, 300)
def g_m(g): g.stem(0, 0, X); arch(g, 0, 262, rise=140); arch(g, 262, 524, rise=140)
def g_r(g): g.stem(0, 0, X); arch(g, 0, 250, a1=48, rise=150)


def g_u(g):
    rx, ry = 150, 160
    yc = g.h - OV / 2 + ry
    g.path((0, X), (0, yc), ("arc", rx, yc, rx, ry, 180, 360), (2 * rx, X))
    g.stem(2 * rx, 0, X)


def g_o(g): bowl(g, 172, 172)
def g_a(g): bowl(g, 165); g.stem(330, 0, X)
def g_d(g): bowl(g, 165); g.stem(330, 0, A)
def g_b(g): bowl(g, 165); g.stem(0, 0, A)
def g_p(g): bowl(g, 165); g.stem(0, D, X)
def g_q(g): bowl(g, 165); g.stem(330, D, X)
def g_c(g): g.arc(160, X / 2, 160, X / 2 + OV - g.h, 42, 318)


def g_e(g):
    ry = X / 2 + OV - g.h
    g.bar(0, 336 + g.h, X / 2)
    g.arc(168, X / 2, 168, ry, 0, 322)


def s_shape(g, top, bot, rxu, rxl, cx, a_top=28, a_bot=208):
    ym = bot + (top - bot) * 0.515
    ryu, ryl = (top - ym) / 2, (ym - bot) / 2
    g.path(("arc", cx, ym + ryu, rxu, ryu, a_top, 270, 2.35), ("arc", cx, ym - ryl, rxl, ryl, 90, a_bot - 360, 2.35))


def g_s(g): s_shape(g, X + OV - g.h, -OV + g.h, 124, 136, 136)


def g_g(g):
    bowl(g, 165)
    ryh = 150
    yh = D - OV / 2 + g.h + ryh
    g.path((330, X), (330, yh), ("arc", 165, yh, 165, ryh, 0, -152))


def g_dotless_i(g): g.stem(0, 0, X)
def i_dot(g, x): g.dot(x, A - g.dotsize() / 2 - 20)
def g_i(g): g.stem(0, 0, X); i_dot(g, 0)


def g_dotless_j(g):
    ryh = 140
    yh = D - OV / 2 + g.h + ryh
    g.path((0, X), (0, yh), ("arc", -115, yh, 115, ryh, 0, -140))


def g_j(g): g_dotless_j(g); i_dot(g, 0)


def g_l(g):
    rt = 78
    g.path((0, A), (0, g.h + rt), ("arc", rt, g.h + rt, rt, rt, 180, 270), (rt + 42, g.h))


def g_t(g):
    rt, x = 80, 72
    g.path((x, 650), (x, g.h + rt), ("arc", x + rt, g.h + rt, rt, rt, 180, 270), (x + rt + 52, g.h))
    g.bar(-10, 232, X - g.h)


def g_f(g):
    rf, x = 92, 82
    yf = A - g.h - rf
    g.path((x, 0), (x, yf), ("arc", x + rf, yf, rf, rf, 180, 90), (x + rf + 62, A - g.h))
    g.bar(-10, 250, X - g.h)


def g_k(g):
    g.stem(0, 0, A)
    a, b = (318, X), (0, 178)
    arm(g, a, b, clip=(-g.h, 0, 500, X))
    t = 0.40
    j = (a[0] + (b[0] - a[0]) * (1 - t), a[1] + (b[1] - a[1]) * (1 - t))
    arm(g, (330, 0), j, clip=(-300, 0, 2000, X))


def free(p, q, e=90):
    # p moved away from q by e: a free end that a clip cuts flat.
    dx, dy = p[0] - q[0], p[1] - q[1]
    k = e / math.hypot(dx, dy)
    return (p[0] + dx * k, p[1] + dy * k)


def zig(g, *pts, clip):
    # A polyline with pointed (mitred) joins; its two ends run on past the clip.
    pts = [free(pts[0], pts[1])] + list(pts[1:-1]) + [free(pts[-1], pts[-2])]
    g.path(*pts, join="miter", clip=clip)


def arm(g, p, q, clip):
    # A stroke from a free end p (cut by the clip) to q, where it meets another stroke.
    g.path(free(p, q), q, clip=clip)


def vee(g, x0, x1, top, bottom=0):
    zig(g, (x0, top), ((x0 + x1) / 2, bottom + g.h * 0.55), (x1, top), clip=(-300, bottom, 2000, top))


def g_v(g): vee(g, 0, 390, X)
def g_x(g):
    clip = (-300, 0, 2000, X)
    g.line((0, X), (380, 0), clip=clip)
    g.line((380, X), (0, 0), clip=clip)


def g_w(g):
    y = g.h * 0.55
    zig(g, (0, X), (150, y), (300, X - 40), (450, y), (600, X), clip=(-300, 0, 2000, X))


def g_y(g):
    m, y = 195, g.h * 1.2
    k = (390 - m) / (X - y)
    g.line((390, X), (m - k * (y - D), D), clip=(-300, D, 2000, X))
    arm(g, (0, X), (m, y), clip=(-300, -300, 2000, X))


def g_z(g):
    g.bar(0, 330, X - g.h)
    g.bar(-6, 340, g.h)
    g.line((330 - g.h * 0.7, X - g.h), (g.h * 0.7, g.h), clip=(-6, g.h, 340, X - g.h))


def g_germandbls(g):
    # A stem that bends over the top into two bowls, the lower one open towards the stem.
    h = g.h
    ym = 405
    r1x, r1y = 118, (A - h - ym) / 2
    g.path((0, 0), (0, A - h - r1y), ("arc", r1x, A - h - r1y, r1x, r1y, 180, -90), (95, ym))
    r2y = (ym - h) / 2
    g.path((95, ym), (170, ym), ("arc", 170, h + r2y, 160, r2y, 90, -90), (80, h))


# ---- Uppercase ---------------------------------------------------------------------------

def g_H(g): g.stem(0, 0, C); g.stem(424, 0, C); g.bar(0, 424, C * 0.51)
def g_I(g): g.stem(0, 0, C)
def g_L(g): g.stem(0, 0, C); g.bar(-g.h, 318, g.h)
def g_T(g): g.bar(0, 452, C - g.h); g.stem(226, 0, C)
def g_F(g): g.stem(0, 0, C); g.bar(-g.h, 318, C - g.h); g.bar(-g.h, 290, C * 0.5)


def g_E(g):
    g.stem(0, 0, C)
    g.bar(-g.h, 330, C - g.h); g.bar(-g.h, 300, C * 0.505); g.bar(-g.h, 336, g.h)


def g_O(g): g.ring(292, C / 2, 292, C / 2 + OV - g.h)
def g_C(g): g.arc(278, C / 2, 278, C / 2 + OV - g.h, 44, 316)


def g_G(g):
    ry = C / 2 + OV - g.h
    g.path(("arc", 282, C / 2, 282, ry, 44, 360), (326, C / 2), join="miter")


def g_Q(g):
    g_O(g)
    g.line((352, 205), (606, -64), clip=(-300, -70, 2000, C))


def g_D(g):
    h, r = g.h, 236
    cx = 452 - r
    g.path((-h, C - h), (cx, C - h), ("arc", cx, C / 2, r, C / 2 - h, 90, -90), (-h, h))
    g.stem(0, 0, C)


def lobe(g, x1, y_top, y_bot, r=None):
    # A bowl of B, P, R from the stem out to x1 and back, between two horizontal centre lines.
    ry = (y_top - y_bot) / 2
    rx = min(r or ry * 1.08, x1)
    cx = x1 - rx
    g.path((-g.h, y_top), (cx, y_top), ("arc", cx, y_bot + ry, rx, ry, 90, -90), (-g.h, y_bot))


def g_B(g):
    g.stem(0, 0, C)
    ym = C * 0.535
    lobe(g, 350, C - g.h, ym)
    lobe(g, 384, ym, g.h)


def g_P(g): g.stem(0, 0, C); lobe(g, 382, C - g.h, 300)


def g_R(g):
    g.stem(0, 0, C)
    lobe(g, 386, C - g.h, 316)
    g.line((190, 316), (404, 0), clip=(-300, 0, 2000, C))


def g_S(g): s_shape(g, C + OV - g.h, -OV + g.h, 172, 186, 186, 30, 206)


def g_U(g):
    r = 212
    yc = g.h - OV / 2 + r
    g.path((0, C), (0, yc), ("arc", r, yc, r, r, 180, 360), (2 * r, C))


def g_J(g):
    r = 152
    yc = g.h - OV / 2 + r
    g.path((304, C), (304, yc), ("arc", r, yc, r, r, 0, -172))


def g_K(g):
    g.stem(0, 0, C)
    arm(g, (404, C), (0, 250), clip=(-g.h, 0, 2000, C))
    arm(g, (418, 0), (152, 250 + (C - 250) * 152 / 404), clip=(-300, 0, 2000, C))


def g_M(g):
    g.stem(0, 0, C); g.stem(586, 0, C)
    zig(g, (0, C), (293, g.h * 0.55), (586, C), clip=(-g.h, 0, 586 + g.h, C))


def g_N(g):
    g.stem(0, 0, C); g.stem(444, 0, C)
    g.line((0, C), (444, 0), clip=(-g.h, 0, 444 + g.h, C))


def g_V(g): vee(g, 0, 540, C)
def g_A(g):
    zig(g, (0, 0), (280, C - g.h * 0.55), (560, 0), clip=(-300, 0, 2000, C))
    g.bar(80, 480, 210)


def g_W(g):
    y = g.h * 0.55
    zig(g, (0, C), (205, y), (420, C - 40), (635, y), (840, C), clip=(-300, 0, 2000, C))


def g_X(g):
    clip = (-300, 0, 2000, C)
    g.line((0, C), (480, 0), clip=clip)
    g.line((480, C), (0, 0), clip=clip)


def g_Y(g):
    zig(g, (0, C), (250, 318), (500, C), clip=(-300, 0, 2000, C))
    g.stem(250, 0, 318)


def g_Z(g):
    g.bar(0, 428, C - g.h)
    g.bar(-6, 440, g.h)
    g.line((428 - g.h * 0.8, C - g.h), (g.h * 0.8, g.h), clip=(-6, g.h, 440, C - g.h))


# ---- Figures: all as wide, for clocks that do not jump ---------------------------------

FIG = 580


def f_0(g): g.ring(175, C / 2, 175, C / 2 + OV - g.h)


def f_1(g):
    g.stem(150, 0, C)
    g.line((10, C - 186), (150, C - g.h * 0.6), clip=(-300, -300, 2000, C))


def f_2(g):
    ry = 172
    cy = C + OV - g.h - ry
    p = sq(172, cy, 164, ry, -28)
    g.path(("arc", 172, cy, 164, ry, 160, -28), (0, g.h), (346, g.h), join="miter", clip=(-g.h * 1.2, 0, 2000, 2000))


def f_3(g):
    top, bot = C + OV - g.h, -OV + g.h
    ym = 392
    ryu, ryl = (top - ym) / 2, (ym - bot) / 2
    g.arc(170, ym + ryu, 152, ryu, 152, -90)
    g.arc(172, ym - ryl, 168, ryl, 90, -152)
    g.bar(100, 172, ym)


def f_4(g):
    g.stem(262, 0, C)
    g.path((262, C - g.h * 0.4), (-8, 214), (356, 214), join="miter", clip=(-300, 0, 2000, C))


def f_5(g):
    ry = 214
    cy = -OV + g.h + ry
    p = sq(178, cy, 172, ry, 138)
    g.path((330, C - g.h), (48, C - g.h), (p[0] + 6, p[1] + 8), ("arc", 178, cy, 172, ry, 138, -150), join="miter")


def f_6(g):
    ry = 218
    cy = -OV + g.h + ry
    a = 150
    p = sq(176, cy, 172, ry, a)
    g.path(free((262, C - g.h), p, 40), ("arc", 176, cy, 172, ry, a, a + 360), clip=(-300, -300, 2000, C))


def f_7(g):
    g.path((0, C - g.h), (346, C - g.h), (106, -120), join="miter", clip=(-300, 0, 2000, C))


def f_8(g):
    top, bot = C + OV - g.h, -OV + g.h
    ym = 386
    g.ring(176, (top + ym) / 2, 150, (top - ym) / 2)
    g.ring(176, (ym + bot) / 2, 170, (ym - bot) / 2)


def f_9(g):
    g.tf = lambda x, y: (352 - x, C - y)
    f_6(g)


# ---- Punctuation and signs ---------------------------------------------------------------

def p_period(g): d = g.dotsize(); g.dot(d / 2, d / 2)


def comma_at(g, x, y):
    d = g.dotsize()
    g.dot(x, y)
    g.path((x + d * 0.1, y), (x - d * 0.42, y - 150), width=g.w * 0.86)


def p_comma(g): d = g.dotsize(); comma_at(g, d / 2, d / 2)
def p_colon(g): d = g.dotsize(); g.dot(d / 2, d / 2); g.dot(d / 2, X - d / 2)
def p_semicolon(g): d = g.dotsize(); comma_at(g, d / 2, d / 2); g.dot(d / 2, X - d / 2)
def p_exclam(g): d = g.dotsize(); g.stem(0, d + 92, C); g.dot(0, d / 2)


def p_question(g):
    d = g.dotsize()
    ry = 168
    cy = C + OV - g.h - ry
    g.path(("arc", 150, cy, 150, ry, 162, -90), (150, d + 92))
    g.dot(150, d / 2)


def p_exclamdown(g): g.tf = lambda x, y: (-x, X - y + 0); g.dy = 0; p_exclam(g); g.dy = -180
def p_questiondown(g): g.tf = lambda x, y: (300 - x, X + 10 - y); p_question(g)


def p_quotesingle(g): g.stem(0, C - 220, C)
def p_quotedbl(g): g.stem(0, C - 220, C); g.stem(150, C - 220, C)
def p_quoteright(g): d = g.dotsize(); comma_at(g, d / 2 + 40, C - d / 2)
def p_quotedblright(g): d = g.dotsize(); comma_at(g, d / 2 + 40, C - d / 2); comma_at(g, d / 2 + 200, C - d / 2)
def p_quotesinglbase(g): p_comma(g)
def p_quotedblbase(g): d = g.dotsize(); comma_at(g, d / 2 + 40, d / 2); comma_at(g, d / 2 + 200, d / 2)


def p_quoteleft(g):
    d = g.dotsize()
    g.tf = lambda x, y: (2 * (d / 2 + 40) - x, 2 * (C - 75) - y)
    comma_at(g, d / 2 + 40, C - 150 + d / 2 - 75)


def p_quotedblleft(g):
    d = g.dotsize()
    g.tf = lambda x, y: (2 * (d / 2 + 120) - x, 2 * (C - 75) - y)
    comma_at(g, d / 2 + 40, C - 150 + d / 2 - 75)
    comma_at(g, d / 2 + 200, C - 150 + d / 2 - 75)


def p_hyphen(g): g.bar(0, 230, 276)
def p_endash(g): g.bar(0, 520, 276)
def p_emdash(g): g.bar(0, 920, 276)
def p_underscore(g): g.bar(0, 500, -130)
def p_parenleft(g): g.arc(232, 270, 232, 520, 113, 247, 2)
def p_parenright(g): g.arc(0, 270, 232, 520, 67, -67, 2)


def p_bracketleft(g):
    t, b = C + 60 - g.h, -170 + g.h
    g.path((170, t), (0, t), (0, b), (170, b), join="miter")


def p_bracketright(g):
    t, b = C + 60 - g.h, -170 + g.h
    g.path((0, t), (170, t), (170, b), (0, b), join="miter")


def brace(g, s):
    t, b, m = C + 60 - g.h, -170 + g.h, 285
    x = lambda v: v if s > 0 else 220 - v
    g.path((x(200), t), (x(120), t), (x(110), t - 20), (x(110), m + 70), (x(20), m), (x(110), m - 70), (x(110), b + 20), (x(120), b), (x(200), b))


def p_braceleft(g): brace(g, 1)
def p_braceright(g): brace(g, -1)
def p_slash(g): g.line((0, -110), (330, C + 70), clip=(-300, -110, 2000, C + 70))
def p_backslash(g): g.line((330, -110), (0, C + 70), clip=(-300, -110, 2000, C + 70))
def p_bar(g): g.stem(0, D - 40, A + 40)


def p_at(g):
    g.ring(330, 290, 118, 152)
    g.path((448, 444), (448, 172), ("arc", 520, 172, 72, 72, 180, 360), (592, 250),
           ("arc", 330, 250, 262, 330, 0, 290, 2.4))


def p_numbersign(g):
    clip = (-300, 0, 2000, 620)
    g.line((96, 0), (176, 620), clip=clip)
    g.line((286, 0), (366, 620), clip=clip)
    g.bar(0, 446, 214)
    g.bar(26, 470, 412)


def p_dollar(g):
    s_shape(g, C + OV - g.h - 40, -OV + g.h + 40, 162, 176, 176, 30, 206)
    g.stem(176, -90, C + 90)


def p_percent(g):
    g.ring(96, 548, 96, 142)
    g.ring(480, 152, 96, 142)
    g.line((50, 0), (526, C), clip=(-300, 0, 2000, C))


def p_ampersand(g):
    g.ring(196, 558, 112, 136)
    p = sq(196, 558, 112, 136, 225)
    g.line(p, (500, 0), clip=(-300, 0, 2000, C))
    q = sq(196, 558, 112, 136, 205)
    g.path((q[0] + 4, q[1]), ("arc", 210, 206, 210, 206 + OV - g.h + 0, 132, 330, 2.4), (430, 300))


def p_asterisk(g):
    cx, cy, r = 150, C - 160, 128
    for a in (90, 30, 150):
        dx, dy = r * math.cos(math.radians(a)), r * math.sin(math.radians(a))
        g.path((cx - dx, cy - dy), (cx + dx, cy + dy), width=g.w * 0.86)


def p_plus(g): g.bar(0, 380, 300); g.stem(190, 110, 490)
def p_minus(g): g.bar(0, 380, 300)
def p_equal(g): g.bar(0, 380, 218); g.bar(0, 380, 382)
def p_less(g): g.path((380, 506), (0, 300), (380, 94), join="miter", clip=(-g.h, -300, 2000, 2000))
def p_greater(g): g.path((0, 506), (380, 300), (0, 94), join="miter", clip=(-300, -300, 380 + g.h, 2000))
def p_asciicircum(g): g.path((0, 420), (190, C - g.h * 0.6), (380, 420), join="miter", clip=(-300, -300, 2000, C))


def wave(g, x0, x1, y, amp):
    k = 48
    g.path(*[(x0 + (x1 - x0) * i / k, y + amp * math.sin(2 * math.pi * (i / k * 1.2 - 0.1))) for i in range(k + 1)])


def p_asciitilde(g): wave(g, 0, 400, 300, 46)
def p_degree(g): g.ring(116, C - 116, 92, 92, width=g.w * 0.8)
def p_bullet(g): g.dot(110, 300, g.dotsize() * 1.9)
def p_periodcentered(g): d = g.dotsize(); g.dot(d / 2, 300)
def p_ellipsis(g):
    d = g.dotsize()
    for i in range(3):
        g.dot(d / 2 + i * (d + 110), d / 2)


def p_euro(g):
    g.arc(330, C / 2, 300, C / 2 + OV - g.h, 46, 314)
    g.bar(-20, 370, 404)
    g.bar(-20, 330, 290)


def p_multiply(g):
    clip = (-300, -300, 2000, 2000)
    g.line((0, 140), (320, 460))
    g.line((0, 460), (320, 140))


def p_divide(g): g.bar(0, 380, 300); g.dot(190, 470); g.dot(190, 130)
def p_plusminus(g): g.bar(0, 380, 360); g.stem(190, 190, 530); g.bar(0, 380, g.h)


def chevron(g, x, s, y=270, r=150):
    g.path((x + s * 130, y + r), (x, y), (x + s * 130, y - r), join="miter", clip=(x - 200, -300, x + 200, 2000))


def p_guillemotleft(g): chevron(g, 0, 1); chevron(g, 90 + g.w, 1)
def p_guillemotright(g): chevron(g, 220 + g.w, -1); chevron(g, 130, -1)
def p_guilsinglleft(g): chevron(g, 0, 1)
def p_guilsinglright(g): chevron(g, 130, -1)


def p_arrowleft(g):
    g.bar(-g.h * 0.4, 440, 300)
    g.path((170, 470), (0, 300), (170, 130), join="miter", clip=(-g.h, -300, 2000, 2000))


def p_arrowright(g):
    g.bar(0, 440 + g.h * 0.4, 300)
    g.path((270, 470), (440, 300), (270, 130), join="miter", clip=(-300, -300, 440 + g.h, 2000))


def p_arrowup(g):
    g.stem(170, 0, 600 + g.h * 0.4)
    g.path((0, 430), (170, 600), (340, 430), join="miter", clip=(-300, -300, 2000, 600 + g.h))


def p_arrowdown(g):
    g.stem(170, -g.h * 0.4, 600)
    g.path((0, 170), (170, 0), (340, 170), join="miter", clip=(-300, -g.h, 2000, 2000))


# ---- Marks, for the accented letters ------------------------------------------------------

def m_dieresis(g, cx, y): d = g.dotsize(); g.dot(cx - 88, y + d / 2); g.dot(cx + 88, y + d / 2)
def m_acute(g, cx, y): g.line((cx - 50, y), (cx + 70, y + 150), width=g.w * 0.92, clip=(-3000, y, 3000, y + 150))
def m_grave(g, cx, y): g.line((cx + 50, y), (cx - 70, y + 150), width=g.w * 0.92, clip=(-3000, y, 3000, y + 150))
def m_circumflex(g, cx, y): g.path((cx - 120, y), (cx, y + 140), (cx + 120, y), join="miter", width=g.w * 0.92, clip=(-3000, -3000, 3000, y + 140 + g.h * 0.4))
def m_tilde(g, cx, y): wave(g, cx - 130, cx + 130, y + 60, 40)
def m_ring(g, cx, y): g.ring(cx, y + 85, 74, 74, width=g.w * 0.8)
def m_cedilla(g, cx, y): g.path((cx, 20), (cx, -40), ("arc", cx - 45, -40, 45, 60, 0, -170), width=g.w * 0.86)


def p_grave(g): m_grave(g, 0, X + 90)
def p_acute(g): m_acute(g, 0, X + 90)
def p_dieresis(g): m_dieresis(g, 0, X + 100)


# ---- Mono variants: slabs fill the cell where a sans letter is a bare stem ---------------

def mono_i(g): g.stem(0, 0, X); g.bar(-130, 0 + g.h, X - g.h); g.bar(-150, 150, g.h); i_dot(g, 0)
def mono_dotless_i(g): g.stem(0, 0, X); g.bar(-130, 0 + g.h, X - g.h); g.bar(-150, 150, g.h)
def mono_j(g): g.bar(-150, g.h, X - g.h); g_dotless_j(g); i_dot(g, 0)
def mono_l(g): g.stem(0, 0, A); g.bar(-130, g.h, A - g.h); g.bar(-150, 150, g.h)
def mono_I(g): g.stem(0, 0, C); g.bar(-150, 150, C - g.h); g.bar(-150, 150, g.h)
def mono_r(g): g_r(g); g.bar(-120, 140, g.h)
def mono_1(g): f_1(g); g.bar(0, 300, g.h)


# ---- The character set: name, code point, drawing, left and right side bearing --------------
# Side bearings by the side's shape: a stem, a bowl, a diagonal, an open curve.
ST, RO, DI, OP = 64, 44, 18, 30

GLYPHS = [
    ("a", 0x61, g_a, RO, ST), ("b", 0x62, g_b, ST, RO), ("c", 0x63, g_c, RO, OP), ("d", 0x64, g_d, RO, ST),
    ("e", 0x65, g_e, RO, OP), ("f", 0x66, g_f, 26, 8), ("g", 0x67, g_g, RO, ST), ("h", 0x68, g_h, ST, ST),
    ("i", 0x69, g_i, ST, ST), ("j", 0x6A, g_j, 10, ST), ("k", 0x6B, g_k, ST, 16), ("l", 0x6C, g_l, ST, 24),
    ("m", 0x6D, g_m, ST, ST), ("n", 0x6E, g_n, ST, ST), ("o", 0x6F, g_o, RO, RO), ("p", 0x70, g_p, ST, RO),
    ("q", 0x71, g_q, RO, ST), ("r", 0x72, g_r, ST, 14), ("s", 0x73, g_s, 36, 36), ("t", 0x74, g_t, 18, 24),
    ("u", 0x75, g_u, ST, ST), ("v", 0x76, g_v, DI, DI), ("w", 0x77, g_w, DI, DI), ("x", 0x78, g_x, DI, DI),
    ("y", 0x79, g_y, DI, DI), ("z", 0x7A, g_z, 34, 34), ("germandbls", 0xDF, g_germandbls, ST, 36),
    ("dotlessi", 0x131, g_dotless_i, ST, ST), ("dotlessj", 0x237, g_dotless_j, 10, ST),
    ("A", 0x41, g_A, DI, DI), ("B", 0x42, g_B, ST, 42), ("C", 0x43, g_C, RO, OP), ("D", 0x44, g_D, ST, RO),
    ("E", 0x45, g_E, ST, 40), ("F", 0x46, g_F, ST, 34), ("G", 0x47, g_G, RO, 52), ("H", 0x48, g_H, ST, ST),
    ("I", 0x49, g_I, ST, ST), ("J", 0x4A, g_J, 24, ST), ("K", 0x4B, g_K, ST, 14), ("L", 0x4C, g_L, ST, 24),
    ("M", 0x4D, g_M, ST, ST), ("N", 0x4E, g_N, ST, ST), ("O", 0x4F, g_O, RO, RO), ("P", 0x50, g_P, ST, 40),
    ("Q", 0x51, g_Q, RO, RO), ("R", 0x52, g_R, ST, 20), ("S", 0x53, g_S, 40, 40), ("T", 0x54, g_T, 14, 14),
    ("U", 0x55, g_U, ST, ST), ("V", 0x56, g_V, DI, DI), ("W", 0x57, g_W, DI, DI), ("X", 0x58, g_X, DI, DI),
    ("Y", 0x59, g_Y, DI, DI), ("Z", 0x5A, g_Z, 34, 34),
    ("period", 0x2E, p_period, 60, 60), ("comma", 0x2C, p_comma, 60, 60), ("colon", 0x3A, p_colon, 60, 60),
    ("semicolon", 0x3B, p_semicolon, 60, 60), ("exclam", 0x21, p_exclam, 80, 80),
    ("question", 0x3F, p_question, 40, 50), ("exclamdown", 0xA1, p_exclamdown, 80, 80),
    ("questiondown", 0xBF, p_questiondown, 50, 40), ("quotesingle", 0x27, p_quotesingle, 70, 70),
    ("quotedbl", 0x22, p_quotedbl, 70, 70), ("quoteright", 0x2019, p_quoteright, 50, 50),
    ("quoteleft", 0x2018, p_quoteleft, 50, 50), ("quotedblright", 0x201D, p_quotedblright, 50, 50),
    ("quotedblleft", 0x201C, p_quotedblleft, 50, 50), ("quotesinglbase", 0x201A, p_quotesinglbase, 50, 50),
    ("quotedblbase", 0x201E, p_quotedblbase, 50, 50), ("hyphen", 0x2D, p_hyphen, 50, 50),
    ("endash", 0x2013, p_endash, 40, 40), ("emdash", 0x2014, p_emdash, 40, 40),
    ("underscore", 0x5F, p_underscore, 20, 20), ("parenleft", 0x28, p_parenleft, 70, 30),
    ("parenright", 0x29, p_parenright, 30, 70), ("bracketleft", 0x5B, p_bracketleft, 80, 30),
    ("bracketright", 0x5D, p_bracketright, 30, 80), ("braceleft", 0x7B, p_braceleft, 50, 40),
    ("braceright", 0x7D, p_braceright, 40, 50), ("slash", 0x2F, p_slash, 20, 20),
    ("backslash", 0x5C, p_backslash, 20, 20), ("bar", 0x7C, p_bar, 90, 90), ("at", 0x40, p_at, 50, 50),
    ("numbersign", 0x23, p_numbersign, 30, 30), ("dollar", 0x24, p_dollar, 50, 50),
    ("percent", 0x25, p_percent, 40, 40), ("ampersand", 0x26, p_ampersand, 46, 30),
    ("asterisk", 0x2A, p_asterisk, 40, 40), ("plus", 0x2B, p_plus, 50, 50), ("minus", 0x2212, p_minus, 50, 50),
    ("equal", 0x3D, p_equal, 50, 50), ("less", 0x3C, p_less, 60, 50), ("greater", 0x3E, p_greater, 50, 60),
    ("asciicircum", 0x5E, p_asciicircum, 40, 40), ("asciitilde", 0x7E, p_asciitilde, 50, 50),
    ("grave", 0x60, p_grave, 60, 60), ("acute", 0xB4, p_acute, 60, 60), ("dieresis", 0xA8, p_dieresis, 50, 50),
    ("degree", 0xB0, p_degree, 50, 50), ("bullet", 0x2022, p_bullet, 60, 60),
    ("periodcentered", 0xB7, p_periodcentered, 60, 60), ("ellipsis", 0x2026, p_ellipsis, 60, 60),
    ("Euro", 0x20AC, p_euro, 20, 30), ("multiply", 0xD7, p_multiply, 60, 60), ("divide", 0xF7, p_divide, 50, 50),
    ("plusminus", 0xB1, p_plusminus, 50, 50), ("guillemotleft", 0xAB, p_guillemotleft, 40, 40),
    ("guillemotright", 0xBB, p_guillemotright, 40, 40), ("guilsinglleft", 0x2039, p_guilsinglleft, 40, 40),
    ("guilsinglright", 0x203A, p_guilsinglright, 40, 40),
    ("arrowleft", 0x2190, p_arrowleft, 60, 60), ("arrowup", 0x2191, p_arrowup, 60, 60),
    ("arrowright", 0x2192, p_arrowright, 60, 60), ("arrowdown", 0x2193, p_arrowdown, 60, 60),
]
FIGURES = [("zero", f_0), ("one", f_1), ("two", f_2), ("three", f_3), ("four", f_4), ("five", f_5),
           ("six", f_6), ("seven", f_7), ("eight", f_8), ("nine", f_9)]
MARKS = {"grave": m_grave, "acute": m_acute, "circumflex": m_circumflex, "tilde": m_tilde,
         "dieresis": m_dieresis, "ring": m_ring, "cedilla": m_cedilla}
ACCENTED = [  # name, code point, base, mark
    (f"{b}{m}", cp, b, m) for b, m, cp in [
        ("a", "grave", 0xE0), ("a", "acute", 0xE1), ("a", "circumflex", 0xE2), ("a", "tilde", 0xE3),
        ("a", "dieresis", 0xE4), ("a", "ring", 0xE5), ("c", "cedilla", 0xE7), ("e", "grave", 0xE8),
        ("e", "acute", 0xE9), ("e", "circumflex", 0xEA), ("e", "dieresis", 0xEB), ("dotlessi", "grave", 0xEC),
        ("dotlessi", "acute", 0xED), ("dotlessi", "circumflex", 0xEE), ("dotlessi", "dieresis", 0xEF),
        ("n", "tilde", 0xF1), ("o", "grave", 0xF2), ("o", "acute", 0xF3), ("o", "circumflex", 0xF4),
        ("o", "tilde", 0xF5), ("o", "dieresis", 0xF6), ("u", "grave", 0xF9), ("u", "acute", 0xFA),
        ("u", "circumflex", 0xFB), ("u", "dieresis", 0xFC), ("y", "acute", 0xFD), ("y", "dieresis", 0xFF),
        ("A", "grave", 0xC0), ("A", "acute", 0xC1), ("A", "circumflex", 0xC2), ("A", "tilde", 0xC3),
        ("A", "dieresis", 0xC4), ("A", "ring", 0xC5), ("C", "cedilla", 0xC7), ("E", "grave", 0xC8),
        ("E", "acute", 0xC9), ("E", "circumflex", 0xCA), ("E", "dieresis", 0xCB), ("I", "grave", 0xCC),
        ("I", "acute", 0xCD), ("I", "circumflex", 0xCE), ("I", "dieresis", 0xCF), ("N", "tilde", 0xD1),
        ("O", "grave", 0xD2), ("O", "acute", 0xD3), ("O", "circumflex", 0xD4), ("O", "tilde", 0xD5),
        ("O", "dieresis", 0xD6), ("U", "grave", 0xD9), ("U", "acute", 0xDA), ("U", "circumflex", 0xDB),
        ("U", "dieresis", 0xDC), ("Y", "acute", 0xDD)]]
MONO = {"i": mono_i, "dotlessi": mono_dotless_i, "j": mono_j, "l": mono_l, "I": mono_I, "r": mono_r, "one": mono_1}


# ---- Filling and tracing ---------------------------------------------------------------------

def bounds(ops, pad):
    xs = [p[0] for op in ops for p in op[1]]
    ys = [p[1] for op in ops for p in op[1]]
    return min(xs) - pad, min(ys) - pad, max(xs) + pad, max(ys) + pad


def fill(ops):
    """The glyph's outline: closed contours in units, outer ones clockwise."""
    if not ops:
        return []
    wmax = max((op[6] for op in ops if op[0] == "stroke"), default=100)
    x0, y0, x1, y1 = bounds(ops, wmax + 40)
    W, H = int((x1 - x0) * S) + 4, int((y1 - y0) * S) + 4
    surf = cairo.ImageSurface(cairo.FORMAT_A8, W, H)
    cr = cairo.Context(surf)
    cr.scale(S, -S)
    cr.translate(-x0, -y1)
    cr.set_miter_limit(12)
    for op in ops:
        cr.save()
        if op[0] == "fill":
            cr.move_to(*op[1][0])
            for p in op[1][1:]:
                cr.line_to(*p)
            cr.close_path()
            cr.fill()
        else:
            _, pts, cap, join, clip, closed, width = op
            if clip:
                cr.rectangle(clip[0], clip[1], clip[2] - clip[0], clip[3] - clip[1])
                cr.clip()
            cr.set_line_width(width)
            cr.set_line_cap({"butt": cairo.LINE_CAP_BUTT, "round": cairo.LINE_CAP_ROUND}[cap])
            cr.set_line_join({"round": cairo.LINE_JOIN_ROUND, "miter": cairo.LINE_JOIN_MITER}[join])
            cr.move_to(*pts[0])
            for p in pts[1:]:
                cr.line_to(*p)
            if closed:
                cr.close_path()
            cr.stroke()
        cr.restore()
    surf.flush()
    a = np.frombuffer(surf.get_data(), np.uint8).reshape(H, surf.get_stride())[:, :W].astype(np.float32) / 255
    lines = contourpy.contour_generator(z=a, line_type=contourpy.LineType.Separate).lines(0.5)
    contours = []
    for ln in lines:
        if len(ln) < 4:
            continue
        pts = np.column_stack(((ln[:, 0] + 0.5) / S + x0, y1 - (ln[:, 1] + 0.5) / S))
        if np.allclose(pts[0], pts[-1]):
            pts = pts[:-1]
        pts = simplify(pts)
        pts = np.round(pts).astype(int)
        keep = np.any(pts != np.roll(pts, 1, axis=0), axis=1)
        pts = pts[keep]
        if len(pts) >= 3 and abs(area(pts)) > 4:
            contours.append(pts)
    out = []
    for i, c in enumerate(contours):
        depth = sum(inside(c[0], o) for j, o in enumerate(contours) if j != i)
        clockwise = depth % 2 == 0
        if (area(c) < 0) != clockwise:
            c = c[::-1]
        out.append([tuple(map(int, p)) for p in c])
    return out


def area(p):
    x, y = p[:, 0].astype(float), p[:, 1].astype(float)
    return 0.5 * np.sum(x * np.roll(y, -1) - np.roll(x, -1) * y)


def inside(pt, poly):
    x, y = pt
    xs, ys = poly[:, 0].astype(float), poly[:, 1].astype(float)
    xj, yj = np.roll(xs, 1), np.roll(ys, 1)
    hit = ((ys > y) != (yj > y)) & (x < (xj - xs) * (y - ys) / np.where(yj - ys == 0, 1e-9, yj - ys) + xs)
    return int(np.count_nonzero(hit) % 2)


def rdp(pts):
    if len(pts) < 3:
        return pts
    a, b = pts[0], pts[-1]
    ab = b - a
    n = np.hypot(*ab)
    if n == 0:
        d = np.hypot(*(pts - a).T)
    else:
        d = np.abs(ab[0] * (pts[:, 1] - a[1]) - ab[1] * (pts[:, 0] - a[0])) / n
    i = int(np.argmax(d))
    if d[i] <= EPS:
        return np.array([a, b])
    return np.vstack((rdp(pts[: i + 1])[:-1], rdp(pts[i:])))


def simplify(pts):
    # A closed contour: split at its first point and the point farthest from it.
    far = int(np.argmax(np.hypot(*(pts - pts[0]).T)))
    loop = np.vstack((pts, pts[:1]))
    one, two = rdp(loop[: far + 1]), rdp(loop[far:])
    return np.vstack((one[:-1], two[:-1]))


# ---- The fonts --------------------------------------------------------------------------------

def draw(name, w, kx, mono):
    g = G(w, kx)
    table = {n: f for n, _, f, *_ in GLYPHS}
    table.update({n: f for n, f in FIGURES})
    if mono:
        table.update(MONO)
    if name in table:
        table[name](g)
        return g
    base, mark = next((b, m) for n, _, b, m in ACCENTED if n == name)
    table[base](g)
    ops = list(g.ops)
    xs = [p[0] for op in ops for p in op[1]]
    cx = (min(xs) + max(xs)) / 2
    if base in ("a", "d", "g", "q"):
        cx -= g.h * 0.2   # the bowl, not the stem
    cap = base.isupper()
    if mark == "cedilla":
        y = 0
    else:
        y = (C + 74) if cap else (X + 96)
    if base == "dotlessi" and mark == "dieresis":
        pass
    g.mark(MARKS[mark], cx, y)
    return g


def job(args):
    name, w, kx, mono = args
    g = draw(name, w, kx, mono)
    return name, fill(g.ops)


def build(out, family, style, weight, w, mono):
    sb_scale = 1 - (w - REG) / 700
    kx = 1 + (w - REG) / REG * 0.10
    names = [n for n, *_ in GLYPHS] + [n for n, _ in FIGURES] + [n for n, *_ in ACCENTED]
    sides = {n: (l, r) for n, _, _, l, r in GLYPHS}
    for n, _, b, _m in ACCENTED:
        sides[n] = sides[b]
    cmap = {cp: n for n, cp, *_ in GLYPHS}
    cmap.update({0x30 + i: n for i, (n, _) in enumerate(FIGURES)})
    cmap.update({cp: n for n, cp, *_ in ACCENTED})
    cmap[0x20] = "space"
    cmap[0xA0] = "nbspace"
    cell = 600

    jobs = []
    for n in names:
        k = kx
        if mono:
            g = draw(n, w, 1.0, True)
            x0, _, x1, _ = bounds(g.ops, 0)
            room = cell - 2 * 46 - w
            # Letters narrower than the cell are drawn wider (up to 1.2), wider ones narrower.
            k = min(1.2 if n.isalpha() else 1.0, room / max(1, x1 - x0))
        jobs.append((n, w, k, mono))
    with Pool() as pool:
        filled = dict(pool.map(job, jobs))

    glyphs, metrics = {}, {}
    pen = TTGlyphPen(None)
    pen.moveTo((100, 0)); pen.lineTo((100, C)); pen.lineTo((400, C)); pen.lineTo((400, 0)); pen.closePath()
    pen.moveTo((160, 60)); pen.lineTo((340, 60)); pen.lineTo((340, C - 60)); pen.lineTo((160, C - 60)); pen.closePath()
    glyphs[".notdef"] = pen.glyph()
    metrics[".notdef"] = (cell if mono else 500, 100)
    for n in ("space", "nbspace"):
        glyphs[n] = TTGlyphPen(None).glyph()
        metrics[n] = (cell if mono else 236, 0)
    figs = {n for n, _ in FIGURES}
    for n in names:
        cs = filled[n]
        xs = [p[0] for c in cs for p in c]
        xmin, xmax = min(xs), max(xs)
        if mono:
            adv = cell
            shift = round((cell - (xmax - xmin)) / 2 - xmin)
        elif n in figs:
            adv = round(FIG * kx)
            shift = round((adv - (xmax - xmin)) / 2 - xmin)
        else:
            l, r = sides[n]
            shift = round(l * sb_scale - xmin)
            adv = round((xmax - xmin) + l * sb_scale + r * sb_scale)
        pen = TTGlyphPen(None)
        for c in cs:
            pen.moveTo((c[0][0] + shift, c[0][1]))
            for p in c[1:]:
                pen.lineTo((p[0] + shift, p[1]))
            pen.closePath()
        glyphs[n] = pen.glyph()
        metrics[n] = (adv, xmin + shift)

    order = [".notdef", "space", "nbspace"] + names
    fb = FontBuilder(UPM, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=930, descent=-245)
    full = f"{family} {style}".replace(" Regular", "") if style != "Regular" else family
    ribbi = style in ("Regular", "Bold")
    names_table = {
        "familyName": family if ribbi else f"{family} {style}",
        "styleName": style if ribbi else "Regular",
        "uniqueFontIdentifier": f"{family.replace(' ', '')}-{style};{VERSION}",
        "fullName": f"{family} {style}",
        "psName": f"{family.replace(' ', '')}-{style}",
        "version": f"Version {VERSION}",
        "copyright": "Copyright 2026 Tay Maerz",
        "designer": "Tay Maerz",
        "vendorURL": "https://taymaerz.de",
        "licenseDescription": "This Font Software is licensed under the SIL Open Font License, Version 1.1.",
        "licenseInfoURL": "https://openfontlicense.org",
    }
    if not ribbi:
        names_table["typographicFamily"] = family
        names_table["typographicSubfamily"] = style
    fb.setupNameTable(names_table)
    bold = style == "Bold"
    fb.setupOS2(
        version=4, usWeightClass=weight, achVendID="TAYM", sTypoAscender=930, sTypoDescender=-245, sTypoLineGap=0,
        usWinAscent=1010, usWinDescent=320, sxHeight=X, sCapHeight=C, fsType=0,
        fsSelection=(0x20 if bold else (0x40 if style == "Regular" else 0)) | 0x80,
        panose={"bFamilyType": 2, "bSerifStyle": 11, "bWeight": max(2, min(9, weight // 100 + 1)),
                "bProportion": 9 if mono else 3, "bContrast": 2, "bStrokeVariation": 2,
                "bArmStyle": 2, "bLetterForm": 2, "bMidline": 2, "bXHeight": 4},
    )
    fb.setupPost(isFixedPitch=1 if mono else 0, underlinePosition=-130, underlineThickness=w)
    fb.font["head"].macStyle = 1 if bold else 0
    fb.setupDummyDSIG() if hasattr(fb, "setupDummyDSIG") else None
    path = os.path.join(out, f"{family.replace(' ', '')}-{style}.ttf")
    fb.save(path)
    return path


SANS = [("Light", 300, 62), ("Regular", 400, REG), ("Medium", 500, 100), ("SemiBold", 600, 116), ("Bold", 700, 132)]
MONOS = [("Regular", 400, 78), ("Bold", 700, 120)]

if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else "out/font"
    only = sys.argv[2:]   # optional: just these styles, e.g. Regular
    os.makedirs(out, exist_ok=True)
    for style, weight, w in SANS:
        if not only or style in only:
            print(build(out, "Maerz", style, weight, w, False))
    for style, weight, w in MONOS:
        if not only or f"Mono-{style}" in only:
            print(build(out, "Maerz Mono", style, weight, w, True))
