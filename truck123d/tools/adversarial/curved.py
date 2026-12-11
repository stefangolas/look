"""Curved degeneracy families with exact references.

thin_wall  A shell of wall thickness eps (outer radius 50) cut by a radius-10
           cylinder whose boundary approaches tangency with the inner wall,
           off it by delta. Three placements: an axial cutter whose side
           grazes the inner wall along a line; a radial cutter whose flat end
           approaches the inner wall (plane-cylinder tangency along a
           generator); a radial cutter whose side grazes the inner wall at
           one point. eps and delta vary independently.
junction   k parallel cylinders (3 to 8) whose circles all pass through one
           point, unioned or cut from a plate; one or two operands moved by
           delta split the k-fold junction into nearby ones. Every case runs
           under four tree structures and three rigid motions, and all seven
           must agree on volume, area, face count and edge count: one point
           found many times must not turn into many points.
roots      A box face cuts a cylinder's cap circles at depth h, so each circle
           crosses the face twice within a half-angle of sqrt(2h/r). The cut
           is turned through eight phases across one sampling interval of
           the edge-root scan.
           h < 0 is a near miss, the face beyond the circle: no crossing.
wave       A prism whose top edge is a cubic B-spline with two narrow equal
           crests inside one sampling interval; a box face h below the crests
           crosses the edge four times.

pierce     A thin cylinder through a curved spline face: the cut on that face
           is one closed loop touching no edge, so only interior seeding can
           find it. The loop sits on, or midway between, interior seed
           stations; both operand orders run.

References are exact for the floating-point inputs written into the tree
(mpmath, 30 digits): volume everywhere, surface area where it has a closed
form (the kernel reports a tessellated area, so area only catches a face
missing or doubled). A case whose smallest feature (eps, |delta|, h) is under the exact
band at its coordinates is in stratum "sub_band": there the kernel identifies
the two sides, and the summary reports those failures apart.

usage:
  python curved.py run EXTDIR OUTDIR [--families thin_wall,junction,roots,wave,pierce]
                                      [--quick] [--timeout S]
  python curved.py judge OUTDIR [--families ...] [--quick]   (rejudge saved results)
"""
import argparse
import json
import math
import os
import sys
from collections import Counter
from pathlib import Path

import mpmath as mp
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import adv  # noqa: E402

mp.mp.dps = 30
PI = mp.pi

# --------------------------------------------------------------------------
# thin_wall


def ring(r_in, r_out, height):
    return adv.lathe([(r_in, -height / 2), (r_out, -height / 2),
                      (r_out, height / 2), (r_in, height / 2)])


def half_angle(cos_value):
    """acos clamped to [0, pi], for circles that miss or contain each other."""
    if cos_value >= 1:
        return mp.mpf(0)
    if cos_value <= -1:
        return PI
    return mp.acos(cos_value)


def lens(rho, d, r):
    """Area of disc(0, rho) and disc((d, 0), r) in common."""
    if d >= rho + r:
        return mp.mpf(0)
    if d <= abs(rho - r):
        return PI * min(rho, r) ** 2
    a1 = mp.acos((d * d + rho * rho - r * r) / (2 * d * rho))
    a2 = mp.acos((d * d + r * r - rho * rho) / (2 * d * r))
    k = mp.sqrt((-d + rho + r) * (d + rho - r) * (d - rho + r) * (d + rho + r))
    return rho * rho * a1 + r * r * a2 - k / 2


THIN_H, THIN_R, CUT_R = 40.0, 50.0, 10.0


def fam_thin_wall(eps, delta, placement, op):
    big, small = THIN_R, float(THIN_R - eps)
    R, Ri, r, H = mp.mpf(big), mp.mpf(small), mp.mpf(CUT_R), mp.mpf(THIN_H)
    shell = ring(small, big, THIN_H)
    v_shell = PI * (R - Ri) * (R + Ri) * H
    area = None
    if placement == "axial":
        c = float(small + CUT_R + delta)
        cutter = adv.cylinder(CUT_R, THIN_H + 20.0, (c, 0.0, 0.0))
        d = mp.mpf(c)
        v_int = H * (lens(R, d, r) - lens(Ri, d, r))
        beta = {rho: half_angle((d * d + rho * rho - r * r) / (2 * d * rho)) for rho in (R, Ri)}
        gamma = {rho: half_angle((d * d + r * r - rho * rho) / (2 * d * r)) for rho in (R, Ri)}
        cutter_wall = H * r * 2 * (gamma[R] - gamma[Ri])
        if op == "int":
            area = 2 * v_int / H + H * 2 * (R * beta[R] + Ri * beta[Ri]) + cutter_wall
        else:
            area = (2 * (v_shell - v_int) / H + H * (R * (2 * PI - 2 * beta[R])
                    + Ri * (2 * PI - 2 * beta[Ri])) + cutter_wall)
    elif placement == "radial_cap":
        c = float(small + delta)
        far = big + 20.0
        cutter = adv.cylinder(CUT_R, far - c, (0.5 * (c + far), 0.0, 0.0), (1, 0, 0))
        cm = mp.mpf(c)

        def length(y):
            inner = mp.sqrt(Ri * Ri - y * y) if abs(y) < Ri else mp.mpf(0)
            return max(mp.mpf(0), mp.sqrt(R * R - y * y) - max(cm, inner))

        breaks = [-r, r]
        for rho in (Ri, R):
            if cm < rho and rho * rho - cm * cm < r * r:
                y = mp.sqrt(rho * rho - cm * cm)
                breaks += [-y, y]
        v_int = chord_integral(length, mp.mpf(0), r, breaks)
    else:  # radial_side
        e = float(small - CUT_R + delta)
        far = big + 20.0
        cutter = adv.cylinder(CUT_R, 2 * far, (0.0, e, 0.0), (1, 0, 0))
        em = mp.mpf(e)

        def length(y):
            outer = mp.sqrt(R * R - y * y) if abs(y) < R else mp.mpf(0)
            inner = mp.sqrt(Ri * Ri - y * y) if abs(y) < Ri else mp.mpf(0)
            return 2 * (outer - inner)

        breaks = [em - r, em + r] + [rho for rho in (Ri, R) if em - r < rho < em + r]
        v_int = chord_integral(length, em, r, breaks)
    if op == "int":
        tree, ref = adv.op("intersect", shell, cutter), v_int
    else:
        tree, ref = adv.op("subtract", shell, cutter), v_shell - v_int
    feature = min(eps, abs(delta)) if delta else eps
    return tree, float(ref), (float(area) if area is not None else None), feature


def chord_integral(length, center, r, breaks):
    """Integral over the disc of radius r about y = center (a cylinder's
    cross-section) of length(y), with y = center + r sin(theta) so the
    disc's square-root ends are smooth."""
    thetas = sorted({float(mp.asin(max(-1, min(1, (b - center) / r)))) for b in breaks})
    thetas = [mp.mpf(t) for t in thetas]
    f = lambda t: 2 * r * mp.cos(t) * length(center + r * mp.sin(t)) * r * mp.cos(t)
    return mp.quad(f, thetas)


# --------------------------------------------------------------------------
# junction


def disc_union(discs):
    """(area, perimeter) of a union of discs (cx, cy, r), exact for the
    given floats: the boundary arcs no other disc covers, by Green."""
    area, perim = mp.mpf(0), mp.mpf(0)
    discs = [(mp.mpf(x), mp.mpf(y), mp.mpf(r)) for x, y, r in discs]
    for i, (cx, cy, r) in enumerate(discs):
        cuts = [mp.mpf(0), 2 * PI]
        for j, (ox, oy, orad) in enumerate(discs):
            if j == i:
                continue
            dx, dy = ox - cx, oy - cy
            d = mp.sqrt(dx * dx + dy * dy)
            if not abs(r - orad) < d < r + orad:
                continue
            base = mp.atan2(dy, dx)
            half = mp.acos((d * d + r * r - orad * orad) / (2 * d * r))
            cuts += [(base + s * half) % (2 * PI) for s in (1, -1)]
        cuts.sort()
        for a, b in zip(cuts, cuts[1:]):
            if b - a <= 0:
                continue
            m = (a + b) / 2
            px, py = cx + r * mp.cos(m), cy + r * mp.sin(m)
            if any((px - ox) ** 2 + (py - oy) ** 2 < orad ** 2
                   for j, (ox, oy, orad) in enumerate(discs) if j != i):
                continue
            area += (r * r * (b - a) + r * cx * (mp.sin(b) - mp.sin(a))
                     - r * cy * (mp.cos(b) - mp.cos(a))) / 2
            perim += r * (b - a)
    return area, perim


JUNCTION_H, PLATE = 20.0, 80.0


def junction_discs(k, delta, split):
    discs = []
    for i in range(k):
        r = 6.0 + 0.7 * i
        theta = math.radians(-75.0 + 150.0 * i / (k - 1) + 7.0 * math.sin(i))
        cx, cy = r * math.cos(theta), r * math.sin(theta)
        if i == 0 and split >= 1:
            cx, cy = cx + 0.6 * delta, cy + 0.8 * delta
        if i == k // 2 and split >= 2:
            cx, cy = cx - 0.8 * delta, cy + 0.6 * delta
        discs.append((cx, cy, r))
    return discs


def fam_junction(k, delta, split, op):
    discs = junction_discs(k, delta, split)
    a, p = disc_union(discs)
    H = mp.mpf(JUNCTION_H)
    if op == "union":
        leaves = [adv.cylinder(r, JUNCTION_H, (x, y, JUNCTION_H / 2)) for x, y, r in discs]
        ref, area = a * H, 2 * a + p * H
        base = None
    else:
        leaves = [adv.cylinder(r, JUNCTION_H + 10.0, (x, y, JUNCTION_H / 2)) for x, y, r in discs]
        base = adv.box(PLATE, PLATE, JUNCTION_H, (0.0, 0.0, JUNCTION_H / 2))
        plate = mp.mpf(PLATE) ** 2
        ref, area = (plate - a) * H, 2 * (plate - a) + 4 * PLATE * H + p * H
    return base, leaves, float(ref), float(area), abs(delta) if delta else None


def balanced(mode, nodes):
    if len(nodes) == 1:
        return nodes[0]
    mid = len(nodes) // 2
    return {"boolean": {"mode": mode, "a": balanced(mode, nodes[:mid]),
                        "b": balanced(mode, nodes[mid:])}}


def junction_structures(base, leaves):
    """The same solid as four different trees."""
    if base is None:
        return {"id": adv.op("union", *leaves), "rev": adv.op("union", *leaves[::-1]),
                "cyc": adv.op("union", *(leaves[1:] + leaves[:1])),
                "bal": balanced("union", leaves)}
    return {"id": adv.op("subtract", base, *leaves),
            "rev": adv.op("subtract", base, *leaves[::-1]),
            "grp": adv.op("subtract", base, adv.op("union", *leaves)),
            "bal": adv.op("subtract", base, balanced("union", leaves))}


# --------------------------------------------------------------------------
# roots


SCAN_INTERVAL_DEG = 360.0 / 33.0


def fam_roots(radius, h_rel, phase, op):
    h = h_rel * radius
    height = radius
    cyl = adv.cylinder(radius, height, (0.0, 0.0, 0.0))
    psi = math.radians(phase)
    reach = 2 * radius - h
    cutter = adv.part({"kind": "box", "length": 2 * radius, "width": 3 * radius,
                       "height": 3 * height},
                      (reach * math.cos(psi), reach * math.sin(psi), 0.0), rz=phase)
    # The depth of the cut, from the box centre as written.
    r, H = mp.mpf(radius), mp.mpf(height)
    hm = 2 * r - mp.mpf(reach)
    hm = max(hm, mp.mpf(0))  # a near miss (h < 0) cuts nothing
    alpha = half_angle(1 - hm / r)
    chord = 2 * mp.sqrt(max(mp.mpf(0), 2 * r * hm - hm * hm))
    seg = r * r * alpha - (r - hm) * chord / 2
    if op == "int":
        tree = adv.op("intersect", cyl, cutter)
        ref, area = seg * H, 2 * seg + 2 * alpha * r * H + chord * H
    else:
        tree = adv.op("subtract", cyl, cutter)
        ref = (PI * r * r - seg) * H
        area = 2 * (PI * r * r - seg) + r * (2 * PI - 2 * alpha) * H + chord * H
    return tree, float(ref), float(area), abs(h) if h else None


# --------------------------------------------------------------------------
# wave


WAVE_N, WAVE_HALF, WAVE_DEPTH, WAVE_AMOUNT = 203, 10.0, 5.0, 5.0


def wave_net(amp, x0):
    """Clamped uniform cubic B-spline y(x) on [-10, 10] whose control x are
    the Greville abscissae, so x(t) = t and y is a piecewise cubic in x.
    Two equal Gaussian crests, 2 knot spans apart, centred near x0."""
    n, deg = WAVE_N, 3
    spans = n - deg
    step = 2 * WAVE_HALF / spans
    inner = [-WAVE_HALF + step * i for i in range(1, spans)]
    knots = [-WAVE_HALF] * 4 + inner + [WAVE_HALF] * 4
    xs = [sum(knots[i + 1:i + 4]) / 3 for i in range(n)]
    width, gap = 0.6 * step, 2 * step
    bump = lambda u: math.exp(-(u / width) ** 2) if abs(u) < 8 * width else 0.0
    ys = [amp * (bump(x - x0) + bump(x - x0 - gap)) for x in xs]
    ys[0] = ys[-1] = 0.0
    return knots, xs, ys


def bspline_y(knots, ys, x):
    """De Boor in mpmath at x (clamped cubic, x(t) = t)."""
    k = 3
    span = max(i for i in range(k, len(knots) - k - 1) if knots[i] <= x) if x < knots[-1] else len(knots) - k - 2
    d = [mp.mpf(ys[j + span - k]) for j in range(k + 1)]
    for rr in range(1, k + 1):
        for j in range(k, rr - 1, -1):
            lo, hi = mp.mpf(knots[j + span - k]), mp.mpf(knots[j + 1 + span - rr])
            a = (x - lo) / (hi - lo)
            d[j] = (1 - a) * d[j - 1] + a * d[j]
    return d[k]


def span_polys(knots, ys):
    """(lo, hi, cubic coefficients, highest first) per knot span; a span
    whose four controls are all zero is the zero polynomial."""
    out = []
    zero = [mp.mpf(0)] * 4
    uniq = sorted(set(knots))
    for index, (lo, hi) in enumerate(zip(uniq, uniq[1:])):
        lo_m, hi_m = mp.mpf(lo), mp.mpf(hi)
        if not any(ys[index:index + 4]):
            out.append((lo_m, hi_m, zero))
            continue
        pts = [lo_m + (hi_m - lo_m) * mp.mpf(i) / 3 for i in range(4)]
        vals = [bspline_y(knots, ys, p) for p in pts]
        coeffs = mp.lu_solve(mp.matrix([[p ** 3, p ** 2, p, 1] for p in pts]), mp.matrix(vals))
        out.append((lo_m, hi_m, [coeffs[i] for i in range(4)]))
    return out


def poly_int(c, a, b):
    dx = b - a
    p0 = ((c[0] * a + c[1]) * a + c[2]) * a + c[3]
    p1 = (3 * c[0] * a + 2 * c[1]) * a + c[2]
    p2 = 3 * c[0] * a + c[1]
    return dx * (p0 + dx * (p1 / 2 + dx * (p2 / 3 + dx * c[0] / 4)))


def _poly_eval(coeffs, x):
    acc = mp.mpf(0)
    for c in coeffs:
        acc = acc * x + c
    return acc


def _quad_roots(a, b, c, lo, hi, scale):
    """Real roots in [lo, hi] of a*x^2 + b*x + c = 0."""
    eps = scale * mp.mpf(10) ** -25
    if abs(a) <= eps:
        if abs(b) <= eps:
            return []
        r = -c / b
        return [r] if lo <= r <= hi else []
    disc = b * b - 4 * a * c
    if disc < -(scale * scale * mp.mpf(10) ** -40):
        return []
    if disc <= 0:
        r = -b / (2 * a)
        return [r] if lo <= r <= hi else []
    s = mp.sqrt(disc)
    q = -(b + s) / 2 if b >= 0 else -(b - s) / 2
    cands = [q / a, c / q] if q != 0 else [-b / (2 * a)]
    return sorted(r for r in cands if lo <= r <= hi)


def real_roots(coeffs, lo, hi):
    """Real roots in [lo, hi] of a polynomial (highest coefficient first)."""
    scale = max(abs(c) for c in coeffs)
    if scale == 0:
        return []
    while len(coeffs) > 1 and abs(coeffs[0]) <= scale * mp.mpf(10) ** -25:
        coeffs = coeffs[1:]
    if len(coeffs) < 2:
        return []
    if len(coeffs) == 2:
        r = -coeffs[1] / coeffs[0]
        return [r] if lo <= r <= hi else []
    if len(coeffs) == 3:
        return _quad_roots(coeffs[0], coeffs[1], coeffs[2], lo, hi, scale)
    if len(coeffs) == 4:
        a, b, c, _ = coeffs
        crits = [x for x in _quad_roots(3 * a, 2 * b, c, lo, hi, 3 * scale) if lo < x < hi]
        pts = [lo] + crits + [hi]
        out = []
        for u, v in zip(pts, pts[1:]):
            fu, fv = _poly_eval(coeffs, u), _poly_eval(coeffs, v)
            if fu == 0:
                out.append(u)
            if fv == 0:
                out.append(v)
            if fu * fv < 0:
                a0, b0, fa = u, v, fu
                for _ in range(120):
                    m = (a0 + b0) / 2
                    if m == a0 or m == b0:
                        break
                    fm = _poly_eval(coeffs, m)
                    if fm == 0:
                        a0 = b0 = m
                        break
                    if (fa < 0) == (fm < 0):
                        a0, fa = m, fm
                    else:
                        b0 = m
                out.append((a0 + b0) / 2)
        return sorted(set(out))
    out = []
    for root in mp.polyroots(coeffs, maxsteps=200, extraprec=200):
        if abs(mp.im(root)) <= scale * mp.mpf(10) ** -20 and lo <= mp.re(root) <= hi:
            out.append(mp.re(root))
    return out


def crest_top(polys):
    best = None
    for lo, hi, c in polys:
        cands = [lo, hi] + real_roots([3 * c[0], 2 * c[1], c[2]], lo, hi)
        for x in cands:
            y = _poly_eval(c, x)
            if best is None or y > best:
                best = y
    return best


def area_above(polys, level):
    total = mp.mpf(0)
    for lo, hi, c in polys:
        shifted = [c[0], c[1], c[2], c[3] - level]
        xs = sorted([lo, hi] + [x for x in real_roots(shifted, lo, hi) if lo < x < hi])
        for a, b in zip(xs, xs[1:]):
            m = (a + b) / 2
            if _poly_eval(shifted, m) > 0:
                total += poly_int(shifted, a, b)
    return total


WAVE_CACHE = {}


def fam_wave(amp, h, phase, op):
    knots, xs, ys = wave_net(amp, phase)
    if (amp, phase) not in WAVE_CACHE:
        WAVE_CACHE[(amp, phase)] = span_polys(knots, ys)
    polys = WAVE_CACHE[(amp, phase)]
    # The crests are equal by translation; the box face sits h under them.
    level_m = crest_top(polys) - mp.mpf(h)
    level = float(level_m)
    level_m = mp.mpf(level)
    ctrl = [[x, y, 0.0] for x, y in zip(xs, ys)][::-1]
    rev_knots = [-k for k in knots[::-1]]
    rev_knots = [k + 0.0 for k in rev_knots]
    pts = [[float(x), float(bspline_y(knots, ys, mp.mpf(x))), 0.0] for x in sorted(set(knots))][::-1]
    pts[0], pts[-1] = [WAVE_HALF, 0.0, 0.0], [-WAVE_HALF, 0.0, 0.0]
    spline = {"kind": "spline", "points": pts,
              "net": {"degree": 3, "control_points": ctrl, "weights": [1.0] * len(ctrl),
                      "knots": rev_knots}}
    lo, hi = -WAVE_HALF, WAVE_HALF
    profile = [{"kind": "line", "a": [lo, -WAVE_DEPTH, 0.0], "b": [hi, -WAVE_DEPTH, 0.0]},
               {"kind": "line", "a": [hi, -WAVE_DEPTH, 0.0], "b": [hi, 0.0, 0.0]},
               spline,
               {"kind": "line", "a": [lo, 0.0, 0.0], "b": [lo, -WAVE_DEPTH, 0.0]}]
    prism = adv.part({"kind": "prism", "profile": profile, "amount": WAVE_AMOUNT})
    cutter = adv.box(3 * WAVE_HALF, 10.0, 3 * WAVE_AMOUNT, (0.0, level + 5.0, WAVE_AMOUNT / 2))
    above = area_above(polys, level_m)
    whole = mp.mpf(2 * WAVE_HALF) * WAVE_DEPTH + sum(poly_int(c, a, b) for a, b, c in polys)
    if op == "int":
        tree, ref = adv.op("intersect", prism, cutter), above * WAVE_AMOUNT
    else:
        tree, ref = adv.op("subtract", prism, cutter), (whole - above) * WAVE_AMOUNT
    return tree, float(ref), None, h if h else None


# --------------------------------------------------------------------------
# pierce


PIERCE_N, PIERCE_LEN, PIERCE_AMOUNT = 23, 20.0, 5.0
INTERIOR_STATIONS = 12


def pierce_net():
    """A gently curved clamped cubic y(x) on [-10, 10] (x(t) = t), one long
    wave of amplitude 0.5."""
    n, deg = PIERCE_N, 3
    spans = n - deg
    half = PIERCE_LEN / 2
    step = PIERCE_LEN / spans
    knots = [-half] * 4 + [-half + step * i for i in range(1, spans)] + [half] * 4
    xs = [sum(knots[i + 1:i + 4]) / 3 for i in range(n)]
    ys = [0.5 * math.sin(2 * math.pi * x / 16.0) for x in xs]
    return knots, xs, ys


PIERCE_POLYS = []


def fam_pierce(radius, place, order, op):
    """A cylinder of `radius` along y passes through the whole prism, top
    (the spline face) to bottom (y = -5): on the spline face the cut is one
    closed loop that touches no edge. `place` puts its axis on an interior
    seed station ("on") or midway between two ("off"), along both the
    curve and the extrusion; `order` swaps the operands, since the stations
    are taken on the left surface."""
    knots, xs, ys = pierce_net()
    if not PIERCE_POLYS:
        PIERCE_POLYS.extend(span_polys(knots, ys))
    half = PIERCE_LEN / 2
    frac = (4 + (0.5 if place == "off" else 0.0)) / INTERIOR_STATIONS
    cx = -half + PIERCE_LEN * frac
    cz = PIERCE_AMOUNT * (5 + (0.5 if place == "off" else 0.0)) / INTERIOR_STATIONS
    ctrl = [[x, y, 0.0] for x, y in zip(xs, ys)][::-1]
    end_r, end_l = float(ys[-1]), float(ys[0])
    pts = [[float(x), float(bspline_y(knots, ys, mp.mpf(x))), 0.0] for x in sorted(set(knots))][::-1]
    pts[0], pts[-1] = [half, end_r, 0.0], [-half, end_l, 0.0]
    spline = {"kind": "spline", "points": pts,
              "net": {"degree": 3, "control_points": ctrl, "weights": [1.0] * len(ctrl),
                      "knots": [-k + 0.0 for k in knots[::-1]]}}
    profile = [{"kind": "line", "a": [-half, -WAVE_DEPTH, 0.0], "b": [half, -WAVE_DEPTH, 0.0]},
               {"kind": "line", "a": [half, -WAVE_DEPTH, 0.0], "b": [half, end_r, 0.0]},
               spline,
               {"kind": "line", "a": [-half, end_l, 0.0], "b": [-half, -WAVE_DEPTH, 0.0]}]
    prism = adv.part({"kind": "prism", "profile": profile, "amount": PIERCE_AMOUNT})
    cyl = adv.cylinder(radius, 20.0, (cx, 0.0, cz), (0, 1, 0))
    r, cxm = mp.mpf(radius), mp.mpf(cx)

    def column(x):
        for lo, hi, c in PIERCE_POLYS:
            if lo <= x <= hi:
                return c[0] * x ** 3 + c[1] * x ** 2 + c[2] * x + c[3] + WAVE_DEPTH
        return mp.mpf(0)

    breaks = sorted({cxm - r, cxm + r} | {mp.mpf(k) for k in knots if cx - radius < k < cx + radius})
    thetas = [mp.asin(max(-1, min(1, (b - cxm) / r))) for b in breaks]
    inside = mp.quad(lambda t: 2 * r * mp.cos(t) * column(cxm + r * mp.sin(t)) * r * mp.cos(t), thetas)
    whole = mp.mpf(PIERCE_LEN) * WAVE_DEPTH + sum(poly_int(c, a, b) for a, b, c in PIERCE_POLYS)
    whole *= PIERCE_AMOUNT
    if op == "sub":
        tree, ref = adv.op("subtract", prism, cyl), whole - inside
    else:
        a, b = (prism, cyl) if order == "pc" else (cyl, prism)
        tree, ref = adv.op("intersect" if op == "int" else "union", a, b), inside
        if op == "union":
            ref = whole + PI * r * r * 20 - inside
    return tree, float(ref), None, None


# --------------------------------------------------------------------------
# Cases


RIGID = {"far": adv.TRANSFORMS["far"], "rot": adv.TRANSFORMS["rot"],
         "far_rot": adv.TRANSFORMS["far_rot"]}


def band_at(transform, extent):
    """The exact band at the case's coordinates (1e-9 of 1 + |x|)."""
    far = float(np.abs(adv.FAR).max()) if transform.startswith("far") else 0.0
    return 1e-9 * (1.0 + far + extent)


def add(cases, family, variant, delta, transforms, ref, area, feature, extent):
    for tname, tree in transforms.items():
        stratum = "sub_band" if feature is not None and feature < band_at(tname, extent) else "resolved"
        cases.append({"id": f"{family}/{variant}/d{delta:g}/{tname}", "family": family,
                      "variant": variant, "delta": delta, "transform": tname, "ref": ref,
                      "ref_area": area, "stratum": stratum, "tree": tree})


def with_rigid(tree, exact):
    names = ("far", "rot", "far_rot") if exact else ("far_rot",)
    out = {"id": tree}
    out.update({n: RIGID[n](tree) for n in names})
    return out


def build_cases(families, quick):
    cases = []
    if "thin_wall" in families:
        epss = [1e-9, 1e-6, 1e-4, 1e-2, 1.0]
        deltas = [0.0] + [s * d for d in (1e-9, 1e-6, 1e-4, 1e-2) for s in (1, -1)]
        if quick:
            epss, deltas = [1e-6, 1e-2], [0.0, 1e-6, -1e-6]
        for eps in epss:
            for placement in ("axial", "radial_cap", "radial_side"):
                for op in ("sub", "int"):
                    for delta in deltas:
                        tree, ref, area, feature = fam_thin_wall(eps, delta, placement, op)
                        add(cases, "thin_wall", f"{placement}.{op}.eps{eps:g}", delta,
                            with_rigid(tree, delta == 0.0), ref, area, feature, 70.0)
    if "junction" in families:
        ks = [3, 4, 5, 6, 8] if not quick else [3, 6]
        deltas = [1e-9, 1e-6, 1e-4] if not quick else [1e-6]
        for k in ks:
            for op in ("union", "plate"):
                runs = [(0.0, 0)] + [(s * d, split) for split in (1, 2) for d in deltas for s in (1, -1)]
                for delta, split in runs:
                    base, leaves, ref, area, feature = fam_junction(k, delta, split, op)
                    trees = junction_structures(base, leaves)
                    trees.update({n: RIGID[n](trees["id"]) for n in RIGID})
                    add(cases, "junction", f"k{k}.{op}.split{split}", delta, trees,
                        ref, area, feature, 45.0)
    if "roots" in families:
        radii = [0.5, 5.0, 50.0] if not quick else [5.0]
        hs = [0.0, 1e-8, 1e-6, 1e-4, 1e-3, 1e-2, 1e-1] if not quick else [0.0, 1e-4, 1e-2]
        hs += [-h for h in hs if h]
        phases = range(8) if not quick else (0, 4)
        for radius in radii:
            for h_rel in hs:
                for j in phases:
                    phase = 0.0123 + j * SCAN_INTERVAL_DEG / 8
                    for op in (("sub", "int") if h_rel > 0 else ("sub",)):
                        tree, ref, area, feature = fam_roots(radius, h_rel, phase, op)
                        add(cases, "roots", f"r{radius:g}.{op}.ph{j}", h_rel,
                            with_rigid(tree, False), ref, area, feature, 2.0 * radius)
    if "wave" in families:
        amps = [0.05, 0.5]
        hs = [0.0, 1e-9, 1e-6, 1e-4, 1e-2] if not quick else [0.0, 1e-6]
        phases = range(8) if not quick else (0, 4)
        interval = 2 * WAVE_HALF / 32
        for amp in amps:
            for h in hs:
                for j in phases:
                    x0 = 0.013 + j * interval / 8
                    for op in (("sub", "int") if h else ("sub",)):
                        tree, ref, area, feature = fam_wave(amp, h * amp, x0, op)
                        add(cases, "wave", f"a{amp:g}.{op}.ph{j}", h,
                            with_rigid(tree, False), ref, area, feature, 15.0)
    if "pierce" in families:
        radii = [0.01, 0.1, 0.5] if not quick else [0.01, 0.5]
        for radius in radii:
            for place in ("on", "off"):
                runs = [("sub", "pc")] + [(op, order) for op in ("int", "union")
                                          for order in ("pc", "cp")]
                for op, order in runs:
                    tree, ref, area, feature = fam_pierce(radius, place, order, op)
                    add(cases, "pierce", f"r{radius:g}.{place}.{op}.{order}", 0.0,
                        with_rigid(tree, True), ref, area, feature, 15.0)
    return cases


# --------------------------------------------------------------------------
# Judging: adv's volume, refusal and invariance checks, plus area against
# the closed form and topology (face and edge counts) against the id case.


def judge(cases, results):
    verdicts = adv.judge(cases, results, {})
    by_id = {c["id"]: c for c in cases}
    base = {}
    for c in cases:
        if c["transform"] == "id":
            base[(c["family"], c["variant"], c["delta"])] = results.get(c["id"])
    for v in verdicts:
        c = by_id[v["id"]]
        r = results.get(v["id"]) or {}
        v["stratum"], v["variant"] = c["stratum"], c["variant"]
        if c["ref"] is not None and abs(c["ref"]) <= 1e-9 and v["fails"] and not v["ok"]:
            v["fails"] = [("empty_refused", v.get("refusal", ""))]
        if not r.get("ok"):
            continue
        # The reported area is the tessellation's, a few 1e-3 off a curved
        # face, so it only catches a face missing or doubled.
        if c["ref_area"] and r.get("area") is not None:
            rel = abs(r["area"] - c["ref_area"]) / c["ref_area"]
            v["area_rel"] = rel
            if rel > 5e-2:
                v["fails"].append(("gross_area", f"rel {rel:.1e}"))
        b = base.get((c["family"], c["variant"], c["delta"]))
        if c["transform"] != "id" and b and b.get("ok") and "faces" in r:
            if (r.get("faces"), r.get("edges")) != (b.get("faces"), b.get("edges")):
                v["fails"].append(("topology_not_invariant",
                                   f"{b.get('faces')}/{b.get('edges')} -> {r.get('faces')}/{r.get('edges')}"))
    return verdicts


def summary(verdicts):
    lines = []
    real = [v for v in verdicts if any(f[0] != "empty_refused" for f in v["fails"])]
    empty = sum(1 for v in verdicts if v["fails"] and v not in real)
    lines.append(f"{len(verdicts)} cases, {len(verdicts) - len(real) - empty} pass, "
                 f"{len(real)} fail, {empty} empty results refused (informational)")
    for stratum in ("resolved", "sub_band"):
        part = [v for v in verdicts if v["stratum"] == stratum]
        bad = [v for v in real if v["stratum"] == stratum]
        lines.append(f"stratum {stratum}: {len(part)} cases, {len(bad)} fail")
        by, ex = Counter(), {}
        for v in bad:
            for check, detail in v["fails"]:
                if check == "empty_refused":
                    continue
                kind = adv.refusal_kind(detail) if check in ("refused", "refusal_not_invariant") else ""
                key = (v["family"], v["variant"].split(".")[0] if v["family"] != "junction"
                       else v["variant"].split(".")[1], check, kind)
                by[key] += 1
                ex.setdefault(key, v["id"])
        for key, n in by.most_common(40):
            lines.append(f"  {n:5d}  {key[0]:9s} {key[1]:11s} {key[2]:22s} {key[3][:50]:50s} e.g. {ex[key]}")
    fam = Counter((v["family"], bool(v in real)) for v in verdicts)
    lines.append("by family (cases / fail): " + ", ".join(
        f"{f} {fam[(f, False)] + fam[(f, True)]}/{fam[(f, True)]}"
        for f in sorted({v['family'] for v in verdicts})))
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("ext")
    r.add_argument("out")
    r.add_argument("--families", default="thin_wall,junction,roots,wave,pierce")
    r.add_argument("--quick", action="store_true")
    r.add_argument("--timeout", type=float, default=120)
    j = sub.add_parser("judge")
    j.add_argument("out")
    j.add_argument("--families", default="thin_wall,junction,roots,wave,pierce")
    j.add_argument("--quick", action="store_true")
    c = sub.add_parser("cases")
    c.add_argument("--families", default="thin_wall,junction,roots,wave,pierce")
    c.add_argument("--quick", action="store_true")
    args = ap.parse_args()
    cases = build_cases(args.families.split(","), args.quick)
    if args.cmd == "cases":
        print(json.dumps(Counter(c["family"] for c in cases)))
        return
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    if args.cmd == "judge":
        results = {r["id"]: r for r in adv.read_jsonl(out / "results.jsonl") if "ok" in r}
    else:
        results = adv.run_cases(os.path.abspath(args.ext), cases, out, args.timeout)
    verdicts = judge(cases, results)
    with open(out / "verdicts.jsonl", "w", encoding="utf-8") as f:
        for v in verdicts:
            f.write(json.dumps(v) + "\n")
    # The decision log runs to gigabytes: keep the signatures, which are
    # what the summary needs, so the log can be deleted.
    saved = out / "signatures.json"
    if (out / "diag.jsonl").exists():
        sigs = adv.signatures(out, results)
        saved.write_text(json.dumps(sigs), encoding="utf-8")
    else:
        sigs = json.loads(saved.read_text(encoding="utf-8")) if saved.exists() else {}
    text = summary(verdicts) + "\n" + adv.signature_summary(verdicts, sigs)
    (out / "summary.txt").write_text(text, encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
