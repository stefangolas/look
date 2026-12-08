"""Adversarial enumeration for box-cylinder and cylinder-cylinder booleans.

Implements Section 3.2 (and Plan Step 4) of docs/ADVERSARIAL_ENUMERATION_PLAN.md:
every predicate stratum of box-cylinder (box_cyl) and cylinder-cylinder (cyl_cyl)
configurations, exact boundary strata plus single and coupled perturbations across
the delta ladder, rigid transforms, operand swaps, and exact reference volumes.

Catalogues and subfamilies:
  box_cyl:
    bc_parallel     axis parallel to box Z: coaxial, inscribed (4-face tangent),
                    circumscribed (4-edge pass), internal/external face tangency,
                    corner tangency & corner-through, across Allen axial relations
                    (equals, starts, during, contains, overlaps, meets, before)
    bc_perp         axis perpendicular to box Z (along X): through-hole, inscribed,
                    internal/external wall tangency to top face, axis on face/edge,
                    cap flush/meets/inside, carriers intersecting while faces miss
    bc_tilted       axis oblique (30 deg, 45 deg, 37.3 deg) and 3D body diagonal:
                    elliptic loops inside face, crossing box edges, tangent to edge,
                    cap hitting face, carriers intersecting while faces miss
    bc_seam         periodic/quarter-seam alignment: intersection line on seam,
                    transverse crossing across seams, seam perturbed +-delta off
                    box face, multi-branch meeting on box edge
  cyl_cyl:
    cc_parallel     parallel axes (equal & unequal radii): coaxial, contained,
                    internally tangent, overlapping, externally tangent, separate,
                    across Allen axial relations, on-seam and off-seam
    cc_intersecting intersecting axes (d = 0) at 90 deg, 45 deg, 25 deg: unequal
                    (2 loops), Steinmetz equal (tangent figure-8 crossing) and
                    r2 = r1 +- delta perturbations, tee/cap-meets-wall/cap-cuts-wall,
                    carriers intersecting while faces miss
    cc_skew         skew axes (d > 0) at 90 deg and 45 deg: d against |r1 - r2|
                    (two loops -> internal tangent pinch -> one loop) and r1 + r2
                    (external point tangency -> separate), equal-radius skew,
                    coupled (d, r2) Steinmetz neighbourhood, cap trimming &
                    carriers-miss
    cc_seam         cylinder seam rotations (on-seam, off-seam, +-delta off-seam)
                    on Steinmetz, skew tangency, parallel tangency, plus operand
                    commutativity (union/intersect swap)

Reference volumes are computed directly from the actual float64 placement written
into the tree (realised, not intended):
  - parallel pairs: exact mpmath closed forms (rectangle-disc, lens)
  - general box-cylinder: exact polygon-disc slice area integrated over breakpoints
    with cosine-substituted 32-pt Gauss-Legendre quadrature
  - general skew cylinder-cylinder: exact clipped-rectangle slice area along the
    common perpendicular integrated over corner-edge breakpoints with cosine-
    substituted 32-pt Gauss-Legendre quadrature

usage:
  python cylinders.py selftest
  python cylinders.py cases [--families ...] [--quick]
  python cylinders.py run   EXTDIR OUTDIR [--families ...] [--quick] [--timeout S]
  python cylinders.py judge OUTDIR [--families ...] [--quick]
"""
from __future__ import annotations

import argparse
import itertools
import json
import math
import os
import sys
from collections import Counter, defaultdict
from pathlib import Path

import mpmath as mp
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "equiv"))
import adv  # noqa: E402
import csg  # noqa: E402

mp.mp.dps = 30
PI = mp.pi

GL_X, GL_W = np.polynomial.legendre.leggauss(32)
GL_T = 0.5 * (GL_X + 1.0)
GL_WT = 0.5 * GL_W
# Cosine substitution u(t) = (1 - cos(pi * t)) / 2 cancels sqrt endpoint singularities
COS_U = 0.5 * (1.0 - np.cos(math.pi * GL_T))
COS_DU = 0.5 * math.pi * np.sin(math.pi * GL_T) * GL_WT

OPS = ("union", "intersect", "a_minus_b", "b_minus_a")

ALL_FAMILIES = (
    "bc_parallel",
    "bc_perp",
    "bc_tilted",
    "bc_seam",
    "cc_parallel",
    "cc_intersecting",
    "cc_skew",
    "cc_seam",
)

# --------------------------------------------------------------------------
# Tree builders


def cyl_frame(z_dir, seam_deg=0.0):
    """Right-handed orthonormal frame with z_dir as axis and seam rotated by seam_deg."""
    z = np.asarray(z_dir, float)
    z = z / np.linalg.norm(z)
    if abs(z[0]) < 1e-15 and abs(z[1]) < 1e-15 and z[2] > 0.0:
        x0 = np.array([1.0, 0.0, 0.0])
        y0 = np.array([0.0, 1.0, 0.0])
    elif abs(z[2]) < 0.9:
        x0 = np.cross(np.array([0.0, 0.0, 1.0]), z)
        x0 = x0 / np.linalg.norm(x0)
        y0 = np.cross(z, x0)
    else:
        x0 = np.cross(np.array([0.0, 1.0, 0.0]), z)
        x0 = x0 / np.linalg.norm(x0)
        y0 = np.cross(z, x0)
    if seam_deg != 0.0:
        a = math.radians(seam_deg)
        ca, sa = math.cos(a), math.sin(a)
        x = ca * x0 + sa * y0
        y = -sa * x0 + ca * y0
    else:
        x, y = x0, y0
    return {"x_dir": x.tolist(), "y_dir": y.tolist(), "z_dir": z.tolist()}


def make_cyl(radius, height, center, axis=(0.0, 0.0, 1.0), seam_deg=0.0):
    return adv.part(
        {"kind": "cylinder", "radius": float(radius), "height": float(height), "axis": "z"},
        tuple(float(v) for v in center),
        cyl_frame(axis, seam_deg),
    )


def make_box(lx, ly, lz, center=(0.0, 0.0, 0.0)):
    return adv.part(
        {"kind": "box", "length": float(lx), "width": float(ly), "height": float(lz)},
        tuple(float(v) for v in center),
    )


def make_op(op_name, node_a, node_b, swapped=False):
    if op_name == "b_minus_a":
        return adv.op("subtract", node_b, node_a)
    if op_name == "a_minus_b":
        return adv.op("subtract", node_a, node_b)
    if swapped:
        return adv.op(op_name, node_b, node_a)
    return adv.op(op_name, node_a, node_b)


# --------------------------------------------------------------------------
# Exact 2D polygon / disc / rectangle geometry for reference volumes


def clip_polygon_halfplane(poly, a, b, d):
    """Clip CCW polygon `poly` by half-plane a*x + b*y <= d."""
    if not poly:
        return []
    out = []
    n = len(poly)
    for i in range(n):
        x0, y0 = poly[i]
        x1, y1 = poly[(i + 1) % n]
        f0 = a * x0 + b * y0 - d
        f1 = a * x1 + b * y1 - d
        in0 = f0 <= 0.0
        in1 = f1 <= 0.0
        if in0 and in1:
            out.append((x1, y1))
        elif in0 and not in1:
            denom = f0 - f1
            if denom != 0.0:
                t = f0 / denom
                out.append((x0 + t * (x1 - x0), y0 + t * (y1 - y0)))
        elif not in0 and in1:
            denom = f0 - f1
            if denom != 0.0:
                t = f0 / denom
                out.append((x0 + t * (x1 - x0), y0 + t * (y1 - y0)))
            out.append((x1, y1))
    return out


def polygon_area(poly):
    if len(poly) < 3:
        return 0.0
    s = 0.0
    n = len(poly)
    for i in range(n):
        x0, y0 = poly[i]
        x1, y1 = poly[(i + 1) % n]
        s += x0 * y1 - x1 * y0
    return max(0.0, 0.5 * s)


def poly_disc_area(poly, r):
    """Exact area of CCW convex polygon `poly` intersected with disc x^2 + y^2 <= r^2."""
    if len(poly) < 3 or r <= 0.0:
        return 0.0
    r2 = r * r
    area = 0.0
    n = len(poly)
    for i in range(n):
        x0, y0 = poly[i]
        x1, y1 = poly[(i + 1) % n]
        dx, dy = x1 - x0, y1 - y0
        a = dx * dx + dy * dy
        if a == 0.0:
            continue
        b = 2.0 * (x0 * dx + y0 * dy)
        c = x0 * x0 + y0 * y0 - r2
        disc = b * b - 4.0 * a * c
        if disc > 0.0:
            sd = math.sqrt(disc)
            t_lo = (-b - sd) / (2.0 * a)
            t_hi = (-b + sd) / (2.0 * a)
            in_lo = max(0.0, t_lo)
            in_hi = min(1.0, t_hi)
            if in_hi > in_lo:
                segs = [(0.0, in_lo, False), (in_lo, in_hi, True), (in_hi, 1.0, False)]
            else:
                segs = [(0.0, 1.0, False)]
        else:
            segs = [(0.0, 1.0, False)]
        for t0, t1, is_inside in segs:
            if t1 - t0 <= 1e-15:
                continue
            ax, ay = x0 + t0 * dx, y0 + t0 * dy
            bx, by = x0 + t1 * dx, y0 + t1 * dy
            cross = ax * by - ay * bx
            if is_inside:
                area += 0.5 * cross
            else:
                dot = ax * bx + ay * by
                area += 0.5 * r2 * math.atan2(cross, dot)
    return max(0.0, area)


def rect_disc_area_mp(x0, x1, y0, y1, cx, cy, r):
    """Exact mpmath area of [x0, x1] x [y0, y1] intersected with disc((cx, cy), r)."""
    x0, x1 = mp.mpf(x0) - mp.mpf(cx), mp.mpf(x1) - mp.mpf(cx)
    y0, y1 = mp.mpf(y0) - mp.mpf(cy), mp.mpf(y1) - mp.mpf(cy)
    r = mp.mpf(r)
    a = max(x0, -r)
    b = min(x1, r)
    if b <= a or y1 <= y0:
        return mp.mpf(0)

    def circle_antideriv(u):
        # Integral of sqrt(r^2 - u^2) du
        u_clamped = max(-r, min(r, u))
        return (u_clamped * mp.sqrt(max(mp.mpf(0), (r - u_clamped) * (r + u_clamped)))
                + r * r * mp.asin(u_clamped / r)) / 2

    cuts = [a, b]
    if a < 0 < b:
        cuts.append(mp.mpf(0))
    for y in (y0, y1):
        if abs(y) < r:
            xr = mp.sqrt((r - y) * (r + y))
            for x in (-xr, xr):
                if a < x < b:
                    cuts.append(x)
    cuts.sort()
    total = mp.mpf(0)
    for u0, u1 in zip(cuts, cuts[1:]):
        if u1 <= u0:
            continue
        um = (u0 + u1) / 2
        sq = mp.sqrt(max(mp.mpf(0), (r - um) * (r + um)))
        top_c = sq < y1
        bot_c = -sq > y0
        top_val = sq if top_c else y1
        bot_val = -sq if bot_c else y0
        if top_val <= bot_val:
            continue
        # Integrate top - bot analytically on [u0, u1]
        i_top = (circle_antideriv(u1) - circle_antideriv(u0)) if top_c else y1 * (u1 - u0)
        i_bot = -(circle_antideriv(u1) - circle_antideriv(u0)) if bot_c else y0 * (u1 - u0)
        total += i_top - i_bot
    return max(mp.mpf(0), total)


def lens_mp(r1, d, r2):
    """Exact mpmath area of disc(0, r1) cap disc((d, 0), r2)."""
    r1, d, r2 = mp.mpf(r1), mp.mpf(d), mp.mpf(r2)
    if d >= r1 + r2:
        return mp.mpf(0)
    if d <= abs(r1 - r2):
        return PI * min(r1, r2) ** 2
    a1 = mp.acos(max(-1, min(1, (d * d + r1 * r1 - r2 * r2) / (2 * d * r1))))
    a2 = mp.acos(max(-1, min(1, (d * d + r2 * r2 - r1 * r1) / (2 * d * r2))))
    k = mp.sqrt(max(mp.mpf(0), (-d + r1 + r2) * (d + r1 - r2) * (d - r1 + r2) * (d + r1 + r2)))
    return r1 * r1 * a1 + r2 * r2 * a2 - k / 2


def dedup_sorted(vals, lo, hi, tol=1e-12):
    pts = [lo, hi] + [v for v in vals if lo < v < hi]
    pts.sort()
    out = [pts[0]]
    for v in pts[1:]:
        if v - out[-1] > tol * max(1.0, abs(v)):
            out.append(v)
    if out[-1] < hi:
        out[-1] = hi
    return out


# --------------------------------------------------------------------------
# General exact volume integrators from tree part dicts


def box_cyl_intersection_volume(box_node, cyl_node):
    """Exact volume of box cap cylinder from the placed tree leaf dicts."""
    bp, cp = box_node["part"], cyl_node["part"]
    bs, cs = bp["solid"], cp["solid"]
    rb, tb = csg.placement_matrix(bp)
    rc, tc = csg.placement_matrix(cp)
    hb = np.array([bs["length"], bs["width"], bs["height"]], float) * 0.5
    r = float(cs["radius"])
    hh = float(cs["height"]) * 0.5

    # Express box in cylinder local frame (cylinder: u^2+v^2 <= r^2, |w| <= hh)
    o = rc.T @ (tb - tc)
    m = rc.T @ rb  # columns are box local axes in cyl frame

    # Fast exact mpmath path if box is axis-aligned with cylinder frame
    if np.all(np.abs(np.abs(m) - np.round(np.abs(m))) < 1e-13):
        # Find which box axis maps to cylinder z (row 2 of m)
        w_axis = int(np.argmax(np.abs(m[2, :])))
        u_axis = int(np.argmax(np.abs(m[0, :])))
        v_axis = int(np.argmax(np.abs(m[1, :])))
        w_lo = max(-mp.mpf(hh), mp.mpf(o[2]) - mp.mpf(hb[w_axis]))
        w_hi = min(mp.mpf(hh), mp.mpf(o[2]) + mp.mpf(hb[w_axis]))
        if w_hi <= w_lo:
            return 0.0
        area = rect_disc_area_mp(
            o[0] - hb[u_axis], o[0] + hb[u_axis],
            o[1] - hb[v_axis], o[1] + hb[v_axis],
            0.0, 0.0, r,
        )
        return float(area * (w_hi - w_lo))

    # General 3D orientation: 6 box half-spaces a*u + b*v + c*w <= d
    planes = []
    w_lo, w_hi = -hh, hh
    for i in range(3):
        n = m[:, i]
        c_dot = float(np.dot(n, o))
        for sgn in (1.0, -1.0):
            a, b, c = float(sgn * n[0]), float(sgn * n[1]), float(sgn * n[2])
            d = float(sgn * c_dot + hb[i])
            if a * a + b * b < 1e-26:
                # Horizontal plane c*w <= d
                if c > 0.0:
                    w_hi = min(w_hi, d / c)
                elif c < 0.0:
                    w_lo = max(w_lo, d / c)
                elif d < 0.0:
                    return 0.0
            else:
                planes.append((a, b, c, d))

    if w_hi <= w_lo:
        return 0.0

    # Collect all w breakpoints: box corners, edge-cylinder hits, face-circle tangencies
    breaks = []
    corners = []
    for sx in (-1.0, 1.0):
        for sy in (-1.0, 1.0):
            for sz in (-1.0, 1.0):
                p = o + sx * hb[0] * m[:, 0] + sy * hb[1] * m[:, 1] + sz * hb[2] * m[:, 2]
                corners.append(p)
                breaks.append(float(p[2]))
    # 12 box edges: pairs differing in 1 bit
    for i in range(8):
        for bit in (1, 2, 4):
            j = i | bit
            if j == i:
                continue
            p0, p1 = corners[i], corners[j]
            dp = p1 - p0
            qa = dp[0] * dp[0] + dp[1] * dp[1]
            if qa > 1e-24:
                qb = 2.0 * (p0[0] * dp[0] + p0[1] * dp[1])
                qc = p0[0] * p0[0] + p0[1] * p0[1] - r * r
                disc = qb * qb - 4.0 * qa * qc
                if disc >= 0.0:
                    sd = math.sqrt(disc)
                    for t in ((-qb - sd) / (2.0 * qa), (-qb + sd) / (2.0 * qa)):
                        if 0.0 <= t <= 1.0:
                            breaks.append(float(p0[2] + t * dp[2]))
    # 6 face-circle tangencies
    for a, b, c, d in planes:
        if abs(c) > 1e-14:
            rad_ab = r * math.hypot(a, b)
            breaks.append((d - rad_ab) / c)
            breaks.append((d + rad_ab) / c)

    cuts = dedup_sorted(breaks, w_lo, w_hi)
    big = r + float(np.linalg.norm(o)) + float(np.linalg.norm(hb)) + 10.0
    base_sq = [(-big, -big), (big, -big), (big, big), (-big, big)]

    def slice_area(w):
        poly = base_sq
        for a, b, c, d in planes:
            poly = clip_polygon_halfplane(poly, a, b, d - c * w)
            if len(poly) < 3:
                return 0.0
        return poly_disc_area(poly, r)

    vol = 0.0
    for a, b in zip(cuts, cuts[1:]):
        span = b - a
        if span <= 0.0:
            continue
        ws = a + span * COS_U
        vals = np.array([slice_area(float(w)) for w in ws])
        vol += span * float(np.dot(COS_DU, vals))
    return max(0.0, vol)


def _solve_sqrt_pair_roots(a, r1, b, r2, x2, c_rhs, x_lo, x_hi):
    """Real roots in (x_lo, x_hi) of a*sqrt(r1^2 - x^2) + b*sqrt(r2^2 - (x - x2)^2) = c_rhs."""
    # Rearrange: 2*a*c*sqrt(r1^2 - x^2) = c^2 + a^2*(r1^2 - x^2) - b^2*(r2^2 - (x-x2)^2)
    # RHS is quadratic P(x) = q2*x^2 + q1*x + q0
    a2, b2 = a * a, b * b
    q2 = b2 - a2
    q1 = -2.0 * b2 * x2
    q0 = c_rhs * c_rhs + a2 * r1 * r1 - b2 * (r2 * r2 - x2 * x2)
    # Square both sides: P(x)^2 - 4*a^2*c^2*(r1^2 - x^2) = 0
    k = 4.0 * a2 * c_rhs * c_rhs
    poly = np.array([
        q2 * q2,
        2.0 * q2 * q1,
        q1 * q1 + 2.0 * q2 * q0 + k,
        2.0 * q1 * q0,
        q0 * q0 - k * r1 * r1,
    ], float)
    # Strip leading near-zeros
    idx = 0
    scale = float(np.max(np.abs(poly)))
    if scale == 0.0:
        return []
    while idx < len(poly) - 1 and abs(poly[idx]) <= 1e-14 * scale:
        idx += 1
    poly = poly[idx:]
    if len(poly) < 2:
        return []
    roots = []
    for z in np.roots(poly):
        if abs(z.imag) <= 1e-9 * max(1.0, abs(z.real)):
            x = float(z.real)
            if x_lo < x < x_hi:
                roots.append(x)
    return roots


def cyl_cyl_intersection_volume(cyl1_node, cyl2_node):
    """Exact volume of cyl1 cap cyl2 from the placed tree leaf dicts."""
    p1, p2 = cyl1_node["part"], cyl2_node["part"]
    s1, s2 = p1["solid"], p2["solid"]
    r1_m, c1 = csg.placement_matrix(p1)
    r2_m, c2 = csg.placement_matrix(p2)
    a1 = r1_m[:, 2] / np.linalg.norm(r1_m[:, 2])
    a2 = r2_m[:, 2] / np.linalg.norm(r2_m[:, 2])
    rad1, hh1 = float(s1["radius"]), float(s1["height"]) * 0.5
    rad2, hh2 = float(s2["radius"]), float(s2["height"]) * 0.5

    cross = np.cross(a1, a2)
    sin_th = float(np.linalg.norm(cross))

    # Parallel axes: exact mpmath closed form
    if sin_th < 1e-13:
        diff = c2 - c1
        dz = float(np.dot(diff, a1))
        z_lo = max(-mp.mpf(hh1), mp.mpf(dz) - mp.mpf(hh2))
        z_hi = min(mp.mpf(hh1), mp.mpf(dz) + mp.mpf(hh2))
        if z_hi <= z_lo:
            return 0.0
        perp = diff - dz * a1
        d = mp.sqrt(mp.mpf(float(perp[0])) ** 2 + mp.mpf(float(perp[1])) ** 2 + mp.mpf(float(perp[2])) ** 2)
        return float(lens_mp(rad1, d, rad2) * (z_hi - z_lo))

    # Non-parallel (intersecting or skew): slice along common perpendicular ex
    ex = cross / sin_th
    ez = a1
    ey = np.cross(ez, ex)
    diff = c2 - c1
    x2 = float(np.dot(diff, ex))
    y2 = float(np.dot(diff, ey))
    z2 = float(np.dot(diff, ez))
    st = float(np.dot(a2, ey))
    ct = float(np.dot(a2, ez))

    x_lo = max(-rad1, x2 - rad2)
    x_hi = min(rad1, x2 + rad2)
    if x_hi <= x_lo:
        return 0.0

    # Breakpoints in x where rectangle corners cross opposite rectangle edges
    breaks = [0.0, x2]
    # 1) Corner of Rect1 (+-w1, +-hh1) hits cap line of Rect2
    if abs(st) > 1e-14:
        for sh1 in (-1.0, 1.0):
            for sh2 in (-1.0, 1.0):
                y_hit = y2 + (sh2 * hh2 - (sh1 * hh1 - z2) * ct) / st
                if abs(y_hit) < rad1:
                    xr = math.sqrt(max(0.0, (rad1 - y_hit) * (rad1 + y_hit)))
                    breaks.extend([-xr, xr])
    # 2) Corner of Rect2 hits cap line z = +-hh1 of Rect1
    if abs(st) > 1e-14:
        for sh1 in (-1.0, 1.0):
            for sh2 in (-1.0, 1.0):
                w2_hit = (z2 + sh2 * hh2 * ct - sh1 * hh1) / st
                if abs(w2_hit) < rad2:
                    xr = math.sqrt(max(0.0, (rad2 - w2_hit) * (rad2 + w2_hit)))
                    breaks.extend([x2 - xr, x2 + xr])
    # 3) Corner of Rect1 (+-w1, +-hh1) hits side line of Rect2
    for sh1 in (-1.0, 1.0):
        c_rhs = y2 * ct + (sh1 * hh1 - z2) * st
        for sw1 in (-1.0, 1.0):
            for sw2 in (-1.0, 1.0):
                breaks.extend(_solve_sqrt_pair_roots(sw1 * ct, rad1, sw2, rad2, x2, c_rhs, x_lo, x_hi))
    # 4) Corner of Rect2 hits side line y = +-w1 of Rect1
    for sh2 in (-1.0, 1.0):
        c_rhs = -(y2 + sh2 * hh2 * st)
        for sw1 in (-1.0, 1.0):
            for sw2 in (-1.0, 1.0):
                breaks.extend(_solve_sqrt_pair_roots(sw1, rad1, sw2 * ct, rad2, x2, c_rhs, x_lo, x_hi))

    cuts = dedup_sorted(breaks, x_lo, x_hi)

    # Rect2 half-planes:
    # cap+:  st*(y - y2) + ct*(z - z2) <= hh2  =>  st*y + ct*z <= hh2 + st*y2 + ct*z2
    # cap-: -st*(y - y2) - ct*(z - z2) <= hh2
    # side+: ct*(y - y2) - st*(z - z2) <= w2(x)
    # side-: -ct*(y - y2) + st*(z - z2) <= w2(x)
    cap_off = st * y2 + ct * z2
    side_off = ct * y2 - st * z2

    def slice_area(x):
        # Cancellation-free (r - x)*(r + x)
        w1_sq = (rad1 - x) * (rad1 + x)
        dx2 = x - x2
        w2_sq = (rad2 - dx2) * (rad2 + dx2)
        if w1_sq <= 0.0 or w2_sq <= 0.0:
            return 0.0
        w1 = math.sqrt(w1_sq)
        w2 = math.sqrt(w2_sq)
        poly = [(-w1, -hh1), (w1, -hh1), (w1, hh1), (-w1, hh1)]
        poly = clip_polygon_halfplane(poly, st, ct, hh2 + cap_off)
        if len(poly) < 3:
            return 0.0
        poly = clip_polygon_halfplane(poly, -st, -ct, hh2 - cap_off)
        if len(poly) < 3:
            return 0.0
        poly = clip_polygon_halfplane(poly, ct, -st, w2 + side_off)
        if len(poly) < 3:
            return 0.0
        poly = clip_polygon_halfplane(poly, -ct, st, w2 - side_off)
        return polygon_area(poly)

    vol = 0.0
    for a, b in zip(cuts, cuts[1:]):
        span = b - a
        if span <= 0.0:
            continue
        xs = a + span * COS_U
        vals = np.array([slice_area(float(x)) for x in xs])
        vol += span * float(np.dot(COS_DU, vals))
    return max(0.0, vol)


def solid_volume(node):
    s = node["part"]["solid"]
    if s["kind"] == "box":
        return float(mp.mpf(s["length"]) * mp.mpf(s["width"]) * mp.mpf(s["height"]))
    if s["kind"] == "cylinder":
        return float(PI * mp.mpf(s["radius"]) ** 2 * mp.mpf(s["height"]))
    raise ValueError(f"unsupported solid {s['kind']}")


def op_volume(op_name, va, vb, vi):
    if op_name == "union":
        return va + vb - vi
    if op_name == "intersect":
        return vi
    if op_name == "a_minus_b":
        return max(0.0, va - vi)
    if op_name == "b_minus_a":
        return max(0.0, vb - vi)
    raise ValueError(op_name)


# --------------------------------------------------------------------------
# Case registration helpers


RIGID = {
    "far": adv.TRANSFORMS["far"],
    "rot": adv.TRANSFORMS["rot"],
    "far_rot": adv.TRANSFORMS["far_rot"],
}


def band_at(transform, extent):
    """Kernel exact band at the case's coordinates (1e-9 * (1 + |x|))."""
    far = float(np.abs(adv.FAR).max()) if transform.startswith("far") else 0.0
    return 1e-9 * (1.0 + far + extent)


def emit_pair(
    cases,
    *,
    catalogue,
    family,
    variant,
    pert_name,
    delta,
    node_a,
    node_b,
    predicates,
    feature=None,
    extent=20.0,
    exact=True,
    include_swap=False,
    ops=OPS,
):
    """Emit all boolean ops and rigid transforms for one (A, B) pair."""
    va = solid_volume(node_a)
    vb = solid_volume(node_b)
    if catalogue == "box_cyl":
        vi = box_cyl_intersection_volume(node_a, node_b)
    else:
        vi = cyl_cyl_intersection_volume(node_a, node_b)
    char_vol = max(va, vb)

    for op_name in ops:
        ref = op_volume(op_name, va, vb, vi)
        base_tree = make_op(op_name, node_a, node_b, swapped=False)
        t_list = ["id", "far", "rot", "far_rot"] if exact else ["id", "far_rot"]
        if include_swap and op_name in ("union", "intersect"):
            t_list.append("swap")

        for tname in t_list:
            if tname == "id":
                tree = base_tree
            elif tname == "swap":
                tree = make_op(op_name, node_a, node_b, swapped=True)
            else:
                tree = RIGID[tname](base_tree)
            stratum = (
                "sub_band"
                if (feature is not None and feature > 0.0 and feature < band_at(tname, extent))
                else "resolved"
            )
            cid = f"{family}/{variant}/{op_name}/{pert_name}/{tname}"
            cases.append(
                {
                    "id": cid,
                    "catalogue": catalogue,
                    "family": family,
                    "variant": variant,
                    "op": op_name,
                    "pert": pert_name,
                    "delta": float(delta),
                    "transform": tname,
                    "ref": float(ref),
                    "char_vol": float(char_vol),
                    "feature": float(feature) if feature is not None else None,
                    "stratum": stratum,
                    "predicates": dict(predicates),
                    "tree": tree,
                }
            )


# --------------------------------------------------------------------------
# Catalogue A: Box-Cylinder (box_cyl)


BOX_HALF = 5.0  # Box [-5, 5]^3


def build_bc_parallel(cases, quick):
    """Box [-5,5]^3 with Z-parallel cylinder across radial & axial strata."""
    deltas = [1e-6] if quick else [1e-9, 1e-6, 1e-4]
    box_a = make_box(10.0, 10.0, 10.0, (0.0, 0.0, 0.0))

    # Axial Allen relations for box z in [-5, 5]: (name, zlo, zhi, coinciding_ends)
    axial_all = {
        "equals": (-5.0, 5.0, (0, 1)),
        "starts": (-5.0, 8.0, (0,)),
        "during": (-8.0, 8.0, ()),
        "contains": (-2.0, 2.0, ()),
        "overlaps": (0.0, 8.0, ()),
        "meets": (5.0, 11.0, (0,)),
        "before": (7.0, 13.0, ()),
    }

    # Radial strata: (name, cx, cy, r, radial_boundary_type, trim_tag)
    # boundary_type: None | 'radius' | 'cx' | 'diag'
    sq2 = math.sqrt(2.0)
    radial_specs = [
        ("coaxial_inside", 0.0, 0.0, 3.0, None, "closed_loop"),
        ("inscribed", 0.0, 0.0, 5.0, "radius", "tangent_4faces"),
        ("circumscribed", 0.0, 0.0, 5.0 * sq2, "radius", "pass_4edges"),
        ("contains_xy", 0.0, 0.0, 8.0, None, "box_inside"),
        ("int_tangent_face", 2.0, 0.0, 3.0, "cx", "tangent_face_int"),
        ("crossing_face", 5.0, 0.0, 3.0, None, "cross_1face"),
        ("ext_tangent_face", 8.0, 0.0, 3.0, "cx", "tangent_face_ext"),
        ("separate_xy", 10.0, 0.0, 3.0, None, "carriers_miss"),
        ("corner_tangent", 5.0 + 3.0 / sq2, 5.0 + 3.0 / sq2, 3.0, "diag", "tangent_edge"),
        ("corner_crossing", 5.0, 5.0, 3.0, None, "axis_on_edge"),
        ("corner_through", 2.0, 2.0, 3.0 * sq2, "radius", "multi_branch_edge"),
        ("two_face_straddle", 3.5, 3.5, 3.0, None, "cross_2faces"),
    ]
    if quick:
        radial_specs = [s for s in radial_specs if s[0] in (
            "coaxial_inside", "inscribed", "int_tangent_face", "ext_tangent_face",
            "corner_tangent", "corner_through",
        )]

    # Exact grid: key axial relations for every radial, plus full axial set on key radials
    core_axials = ("equals", "during", "overlaps", "meets") if not quick else ("equals", "during", "meets")
    extra_axials_for = {"coaxial_inside", "int_tangent_face", "crossing_face", "corner_through"}

    for rname, cx, cy, rad, rbound, trim in radial_specs:
        ax_list = list(core_axials)
        if not quick and rname in extra_axials_for:
            ax_list += ["starts", "contains", "before"]
        for aname in ax_list:
            zlo, zhi, z_coinc = axial_all[aname]
            cyl = make_cyl(rad, zhi - zlo, (cx, cy, 0.5 * (zlo + zhi)))
            preds = {
                "axis_rel": "parallel",
                "radial_rel": rname,
                "axial_rel": aname,
                "trim": "carriers_miss" if aname == "before" else trim,
            }
            emit_pair(
                cases,
                catalogue="box_cyl",
                family="bc_parallel",
                variant=f"{rname}.{aname}",
                pert_name="exact",
                delta=0.0,
                node_a=box_a,
                node_b=cyl,
                predicates=preds,
                feature=None,
                extent=18.0,
                exact=True,
                include_swap=(aname == "equals" and rname in ("inscribed", "int_tangent_face", "corner_through")),
            )

            # Single radial perturbation on radial boundary strata (use during + equals)
            if rbound is not None and aname in ("during", "equals"):
                for d in deltas:
                    for sgn in (-1.0, 1.0):
                        sd = sgn * d
                        ncx, ncy, nrad = cx, cy, rad
                        if rbound == "radius":
                            nrad = rad + sd
                        elif rbound == "cx":
                            ncx = cx + sd
                        elif rbound == "diag":
                            ncx = cx + sd / sq2
                            ncy = cy + sd / sq2
                        # Realised gap against boundary
                        if rbound == "radius":
                            realised = abs(nrad - rad)
                        elif rbound == "cx":
                            realised = abs(ncx - cx)
                        else:
                            realised = math.hypot(ncx - cx, ncy - cy)
                        p_cyl = make_cyl(nrad, zhi - zlo, (ncx, ncy, 0.5 * (zlo + zhi)))
                        emit_pair(
                            cases,
                            catalogue="box_cyl",
                            family="bc_parallel",
                            variant=f"{rname}.{aname}",
                            pert_name=f"rad{'+' if sgn > 0 else '-'}{d:g}",
                            delta=sd,
                            node_a=box_a,
                            node_b=p_cyl,
                            predicates={**preds, "pert_kind": "single_radial"},
                            feature=realised,
                            extent=18.0,
                            exact=False,
                        )

            # Single axial perturbation on cap-coincident strata (equals, meets) for key radials
            if z_coinc and rname in ("coaxial_inside", "crossing_face", "ext_tangent_face"):
                for d in deltas:
                    for sgn in (-1.0, 1.0):
                        sd = sgn * d
                        nzlo = zlo + (sd if 0 in z_coinc else 0.0)
                        nzhi = zhi + (sd if 1 in z_coinc else 0.0)
                        realised = abs(nzlo - zlo)
                        p_cyl = make_cyl(rad, nzhi - nzlo, (cx, cy, 0.5 * (nzlo + nzhi)))
                        emit_pair(
                            cases,
                            catalogue="box_cyl",
                            family="bc_parallel",
                            variant=f"{rname}.{aname}",
                            pert_name=f"ax{'+' if sgn > 0 else '-'}{d:g}",
                            delta=sd,
                            node_a=box_a,
                            node_b=p_cyl,
                            predicates={**preds, "pert_kind": "single_axial"},
                            feature=realised,
                            extent=18.0,
                            exact=False,
                        )

            # Coupled radial + axial perturbations (4 diagonal corners of 3^2) on tangent+coincident
            if (not quick) and rbound is not None and z_coinc and rname in ("int_tangent_face", "ext_tangent_face", "inscribed") and aname in ("equals", "meets"):
                for d in (1e-6, 1e-4):
                    for sr, sa in ((-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)):
                        ncx, ncy, nrad = cx, cy, rad
                        if rbound == "radius":
                            nrad = rad + sr * d
                        elif rbound == "cx":
                            ncx = cx + sr * d
                        nzlo = zlo + (sa * d if 0 in z_coinc else 0.0)
                        nzhi = zhi + (sa * d if 1 in z_coinc else 0.0)
                        realised = min(abs((nrad - rad) if rbound == "radius" else (ncx - cx)), abs(nzlo - zlo))
                        p_cyl = make_cyl(nrad, nzhi - nzlo, (ncx, ncy, 0.5 * (nzlo + nzhi)))
                        sr_s = "+" if sr > 0 else "-"
                        sa_s = "+" if sa > 0 else "-"
                        emit_pair(
                            cases,
                            catalogue="box_cyl",
                            family="bc_parallel",
                            variant=f"{rname}.{aname}",
                            pert_name=f"cpl_{sr_s}{sa_s}{d:g}",
                            delta=d,
                            node_a=box_a,
                            node_b=p_cyl,
                            predicates={**preds, "pert_kind": "coupled_rad_ax"},
                            feature=realised,
                            extent=18.0,
                            exact=False,
                        )


def build_bc_perp(cases, quick):
    """Box [-5,5]^3 with X-axis cylinder (perpendicular to box Z)."""
    deltas = [1e-6] if quick else [1e-9, 1e-6, 1e-4]
    box_a = make_box(10.0, 10.0, 10.0, (0.0, 0.0, 0.0))

    # (name, yc, zc, r, xlo, xhi, pert_mode, trim_tag)
    specs = [
        ("center_through", 0.0, 0.0, 3.0, -8.0, 8.0, None, "closed_loop"),
        ("inscribed_perp", 0.0, 0.0, 5.0, -8.0, 8.0, "radius", "tangent_4faces"),
        ("wall_tan_top_int", 0.0, 2.0, 3.0, -8.0, 8.0, "zc", "tangent_face_int"),
        ("wall_tan_top_ext", 0.0, 8.0, 3.0, -8.0, 8.0, "zc", "tangent_face_ext"),
        ("axis_on_face", 0.0, 5.0, 3.0, -8.0, 8.0, "zc", "branch_ends_trim"),
        ("axis_on_edge", 5.0, 5.0, 3.0, -8.0, 8.0, "diag_yz", "multi_branch_edge"),
        ("cap_flush_sides", 0.0, 0.0, 3.0, -5.0, 5.0, "xends", "cap_coplanar"),
        ("cap_meets_side", 0.0, 0.0, 3.0, 5.0, 13.0, "xlo", "cap_meets_face"),
        ("cap_inside_blind", 0.0, 0.0, 3.0, 0.0, 8.0, None, "blind_pocket"),
        ("carriers_tan_miss", 0.0, 8.0, 3.0, 7.0, 15.0, None, "carriers_miss"),
        ("carriers_pierce_miss", 0.0, 0.0, 3.0, 7.0, 15.0, None, "carriers_miss"),
    ]
    if quick:
        specs = [s for s in specs if s[0] in (
            "center_through", "inscribed_perp", "wall_tan_top_int",
            "wall_tan_top_ext", "cap_meets_side", "carriers_pierce_miss",
        )]

    sq2 = math.sqrt(2.0)
    for name, yc, zc, r, xlo, xhi, pmode, trim in specs:
        cyl = make_cyl(r, xhi - xlo, (0.5 * (xlo + xhi), yc, zc), axis=(1.0, 0.0, 0.0))
        preds = {"axis_rel": "perp", "radial_rel": name, "axial_rel": "perp", "trim": trim}
        emit_pair(
            cases,
            catalogue="box_cyl",
            family="bc_perp",
            variant=name,
            pert_name="exact",
            delta=0.0,
            node_a=box_a,
            node_b=cyl,
            predicates=preds,
            extent=20.0,
            exact=True,
            include_swap=(name in ("wall_tan_top_int", "inscribed_perp")),
        )
        if pmode is not None:
            for d in deltas:
                for sgn in (-1.0, 1.0):
                    sd = sgn * d
                    nyc, nzc, nr, nxlo, nxhi = yc, zc, r, xlo, xhi
                    if pmode == "radius":
                        nr = r + sd
                        realised = abs(nr - r)
                    elif pmode == "zc":
                        nzc = zc + sd
                        realised = abs(nzc - zc)
                    elif pmode == "diag_yz":
                        nyc, nzc = yc + sd / sq2, zc + sd / sq2
                        realised = math.hypot(nyc - yc, nzc - zc)
                    elif pmode == "xends":
                        nxlo, nxhi = xlo + sd, xhi + sd
                        realised = abs(nxlo - xlo)
                    else:  # xlo
                        nxlo = xlo + sd
                        realised = abs(nxlo - xlo)
                    p_cyl = make_cyl(nr, nxhi - nxlo, (0.5 * (nxlo + nxhi), nyc, nzc), axis=(1.0, 0.0, 0.0))
                    emit_pair(
                        cases,
                        catalogue="box_cyl",
                        family="bc_perp",
                        variant=name,
                        pert_name=f"{'+' if sgn > 0 else '-'}{d:g}",
                        delta=sd,
                        node_a=box_a,
                        node_b=p_cyl,
                        predicates={**preds, "pert_kind": "single"},
                        feature=realised,
                        extent=20.0,
                        exact=False,
                    )


def build_bc_tilted(cases, quick):
    """Box [-5,5]^3 with oblique / 3D-diagonal cylinder."""
    deltas = [1e-6] if quick else [1e-9, 1e-6, 1e-4]
    box_a = make_box(10.0, 10.0, 10.0, (0.0, 0.0, 0.0))
    sq2 = math.sqrt(2.0)

    def xz_axis(deg):
        a = math.radians(deg)
        return (math.sin(a), 0.0, math.cos(a))

    # For 45 deg axis (1,0,1)/sq2, perp direction in XZ is (1,0,-1)/sq2.
    # Edge (x=5, z=-5) has signed distance (5 - (-5))/sq2 = 10/sq2 from origin.
    # Edge (x=5, z=5) lies right on the line x=z!
    # Shift center by (d_off/sq2, 0, -d_off/sq2) to place axis at distance d_off from edge (5,y,5).
    specs = [
        ("oblique45_inside_loop", 2.0, 22.0, (0.0, 0.0, 0.0), xz_axis(45.0), None, "closed_loop"),
        ("oblique45_cross_edges", 3.5, 22.0, (0.0, 0.0, 0.0), xz_axis(45.0), None, "branch_ends_trim"),
        ("oblique37_cross", 3.0, 22.0, (1.5, 0.0, 0.0), xz_axis(37.3), None, "oblique_generic"),
        # Tangent to box edge (x=5, z=5): axis shifted so dist from (5,0,5) to axis = r = 3.0
        ("oblique45_tan_edge_ext", 3.0, 22.0, (3.0 / sq2, 0.0, -3.0 / sq2), xz_axis(45.0), "perp45", "tangent_edge"),
        # Cylinder axis at 45 deg, cap cuts through top face z=5 cleanly
        ("oblique45_cap_cuts_face", 3.0, 10.0, (2.5, 0.0, 2.5), xz_axis(45.0), "axial45", "cap_cuts_face"),
        # Cylinder along 3D body diagonal (1,1,1) piercing corners (+5,+5,+5) and (-5,-5,-5)
        ("diag3d_through_corners", 2.5, 24.0, (0.0, 0.0, 0.0), (1.0, 1.0, 1.0), "radius", "multi_branch_corner"),
        # Tangent to corner (+5,+5,+5) from outside: normal perp to (1,1,1) is (1,-1,0)/sq2
        ("diag3d_tan_corner", 2.5, 24.0, (2.5 / sq2, -2.5 / sq2, 0.0), (1.0, 1.0, 1.0), "perp_diag", "tangent_corner"),
        # Carriers intersect box center, but trimmed cylinder is past corner
        ("oblique45_carriers_miss", 2.5, 8.0, (12.0, 0.0, 12.0), xz_axis(45.0), None, "carriers_miss"),
    ]
    if quick:
        specs = [s for s in specs if s[0] in (
            "oblique45_inside_loop", "oblique45_tan_edge_ext",
            "diag3d_through_corners", "oblique45_carriers_miss",
        )]

    for name, r, h, ctr, ax, pmode, trim in specs:
        cyl = make_cyl(r, h, ctr, axis=ax)
        preds = {"axis_rel": "oblique", "radial_rel": name, "axial_rel": "tilted", "trim": trim}
        emit_pair(
            cases,
            catalogue="box_cyl",
            family="bc_tilted",
            variant=name,
            pert_name="exact",
            delta=0.0,
            node_a=box_a,
            node_b=cyl,
            predicates=preds,
            extent=24.0,
            exact=True,
        )
        if pmode is not None:
            for d in deltas:
                for sgn in (-1.0, 1.0):
                    sd = sgn * d
                    nr, nc = r, list(ctr)
                    if pmode == "perp45":
                        nc[0] += sd / sq2
                        nc[2] -= sd / sq2
                        realised = abs(sd)
                    elif pmode == "axial45":
                        nc[0] += sd / sq2
                        nc[2] += sd / sq2
                        realised = abs(sd)
                    elif pmode == "radius":
                        nr = r + sd
                        realised = abs(nr - r)
                    else:  # perp_diag
                        nc[0] += sd / sq2
                        nc[1] -= sd / sq2
                        realised = abs(sd)
                    p_cyl = make_cyl(nr, h, nc, axis=ax)
                    emit_pair(
                        cases,
                        catalogue="box_cyl",
                        family="bc_tilted",
                        variant=name,
                        pert_name=f"{'+' if sgn > 0 else '-'}{d:g}",
                        delta=sd,
                        node_a=box_a,
                        node_b=p_cyl,
                        predicates={**preds, "pert_kind": "single"},
                        feature=realised,
                        extent=24.0,
                        exact=False,
                    )


def build_bc_seam(cases, quick):
    """Box-cylinder seam-crossing and seam-coincidence strata."""
    deltas = [1e-6] if quick else [1e-9, 1e-6, 1e-4]
    box_a = make_box(10.0, 10.0, 10.0, (0.0, 0.0, 0.0))

    # 1) Box face x=5 intersects cylinder centered at (5,0,0), r=3 -> vertical lines at
    #    theta = 90 deg and 270 deg (right ON quarter seams at seam_deg=0!).
    #    Rotate seam_deg to 0 (on seam), 45 (off seam), 17.3 (irrational), and +-delta deg off seam!
    angles = [0.0, 45.0] if quick else [0.0, 45.0, 17.3]
    for ang in angles:
        cyl = make_cyl(3.0, 16.0, (5.0, 0.0, 0.0), seam_deg=ang)
        tag = "seam_on_line" if ang == 0.0 else "seam_off_line"
        emit_pair(
            cases,
            catalogue="box_cyl",
            family="bc_seam",
            variant=f"par_face_seam{ang:g}",
            pert_name="exact",
            delta=0.0,
            node_a=box_a,
            node_b=cyl,
            predicates={"axis_rel": "parallel", "radial_rel": "crossing_face", "axial_rel": "during", "trim": tag},
            extent=18.0,
            exact=True,
            include_swap=(ang == 0.0),
        )
    # Perturb seam angle slightly off the intersection line (arc length delta at r=3)
    for d in deltas:
        deg_off = math.degrees(d / 3.0)
        for sgn in (-1.0, 1.0):
            cyl = make_cyl(3.0, 16.0, (5.0, 0.0, 0.0), seam_deg=sgn * deg_off)
            emit_pair(
                cases,
                catalogue="box_cyl",
                family="bc_seam",
                variant="par_face_seam0",
                pert_name=f"seam{'+' if sgn > 0 else '-'}{d:g}",
                delta=sgn * d,
                node_a=box_a,
                node_b=cyl,
                predicates={"axis_rel": "parallel", "radial_rel": "crossing_face", "axial_rel": "during", "trim": "seam_near_line"},
                feature=d,
                extent=18.0,
                exact=False,
            )

    # 2) Curved branch crossing periodic seam: perpendicular cylinder along X piercing x=+-5
    #    with seam rotated (0 = seams at +-Y,+-Z; 45 = seams at diagonals; 22.5 = asymmetric)
    for ang in ([0.0, 45.0] if quick else [0.0, 22.5, 45.0]):
        cyl = make_cyl(3.0, 16.0, (0.0, 0.0, 2.0), axis=(1.0, 0.0, 0.0), seam_deg=ang)
        # Note: yc=0, zc=2, r=3 => top generator z=5 is tangent to box top face!
        # At ang=0, seam lies RIGHT on top tangent generator z=5! At ang=45, tangent generator is mid-patch!
        emit_pair(
            cases,
            catalogue="box_cyl",
            family="bc_seam",
            variant=f"perp_tan_seam{ang:g}",
            pert_name="exact",
            delta=0.0,
            node_a=box_a,
            node_b=cyl,
            predicates={"axis_rel": "perp", "radial_rel": "wall_tan_top_int", "axial_rel": "perp",
                        "trim": "seam_on_tangent" if ang == 0.0 else "seam_off_tangent"},
            extent=18.0,
            exact=True,
        )

    # 3) Oblique curved loop crossing all 4 quarter-seams on a box face
    for ang in ([0.0, 31.7] if not quick else [0.0]):
        ax = (math.sin(math.radians(45.0)), 0.0, math.cos(math.radians(45.0)))
        cyl = make_cyl(3.5, 22.0, (0.0, 0.0, 0.0), axis=ax, seam_deg=ang)
        emit_pair(
            cases,
            catalogue="box_cyl",
            family="bc_seam",
            variant=f"oblique_seam{ang:g}",
            pert_name="exact",
            delta=0.0,
            node_a=box_a,
            node_b=cyl,
            predicates={"axis_rel": "oblique", "radial_rel": "oblique45_cross_edges", "axial_rel": "tilted", "trim": "seam_cross_curved"},
            extent=22.0,
            exact=True,
        )


# --------------------------------------------------------------------------
# Catalogue B: Cylinder-Cylinder (cyl_cyl)


def build_cc_parallel(cases, quick):
    """Parallel cylinders: d against 0, |r1-r2|, r1+r2 across Allen axial relations."""
    deltas = [1e-6] if quick else [1e-9, 1e-6, 1e-4]
    r1, h1 = 5.0, 16.0  # z in [-8, 8]
    cyl1 = make_cyl(r1, h1, (0.0, 0.0, 0.0))

    axial_all = {
        "equals": (-8.0, 8.0, (0, 1)),
        "starts": (-8.0, 12.0, (0,)),
        "during": (-12.0, 12.0, ()),
        "contains": (-4.0, 4.0, ()),
        "overlaps": (0.0, 12.0, ()),
        "meets": (8.0, 16.0, (0,)),
        "before": (10.0, 18.0, ()),
    }

    # (name, r2, d_gap, boundary_kind, seam2_deg)
    # boundary_kind: None | 'd' | 'r2' | 'coax_eq'
    radial_specs = [
        ("coaxial_unequal", 3.0, 0.0, None, 0.0),
        ("coaxial_equal", 5.0, 0.0, "coax_eq", 0.0),
        ("contained", 3.0, 1.0, None, 0.0),
        ("int_tangent", 3.0, 2.0, "d", 0.0),
        ("int_tangent_offseam", 3.0, 2.0, "d", 37.3),
        ("overlapping_unequal", 3.0, 5.0, None, 0.0),
        ("overlapping_equal", 5.0, 5.0, None, 0.0),
        ("ext_tangent", 3.0, 8.0, "d", 0.0),
        ("ext_tangent_offseam", 3.0, 8.0, "d", 37.3),
        ("ext_tangent_equal", 5.0, 10.0, "d", 0.0),
        ("separate", 3.0, 10.0, None, 0.0),
    ]
    if quick:
        radial_specs = [s for s in radial_specs if s[0] in (
            "coaxial_equal", "int_tangent", "overlapping_unequal", "ext_tangent", "separate",
        )]

    core_axials = ("equals", "during", "overlaps", "meets") if not quick else ("equals", "during", "meets")
    extra_axials_for = {"coaxial_equal", "int_tangent", "overlapping_unequal"}

    for rname, r2, d_gap, bkind, seam2 in radial_specs:
        ax_list = list(core_axials)
        if not quick and rname in extra_axials_for:
            ax_list += ["starts", "contains", "before"]
        for aname in ax_list:
            zlo, zhi, z_coinc = axial_all[aname]
            cyl2 = make_cyl(r2, zhi - zlo, (d_gap, 0.0, 0.5 * (zlo + zhi)), seam_deg=seam2)
            trim = "carriers_miss" if aname == "before" else (
                "seam_off" if seam2 != 0.0 else "seam_on"
            )
            preds = {"axis_rel": "parallel", "radial_rel": rname, "axial_rel": aname, "trim": trim}
            emit_pair(
                cases,
                catalogue="cyl_cyl",
                family="cc_parallel",
                variant=f"{rname}.{aname}",
                pert_name="exact",
                delta=0.0,
                node_a=cyl1,
                node_b=cyl2,
                predicates=preds,
                extent=22.0,
                exact=True,
                include_swap=(aname == "equals" and rname in ("coaxial_equal", "int_tangent", "ext_tangent")),
            )

            # Single radial perturbations on boundary strata
            if bkind is not None and aname in ("during", "equals"):
                for d in deltas:
                    for sgn in (-1.0, 1.0):
                        sd = sgn * d
                        nr2, nd = r2, d_gap
                        if bkind == "d":
                            nd = d_gap + sd
                            realised = abs(nd - d_gap)
                        else:  # coax_eq: perturb r2 (and also test d = +delta below)
                            nr2 = r2 + sd
                            realised = abs(nr2 - r2)
                        p_c2 = make_cyl(nr2, zhi - zlo, (nd, 0.0, 0.5 * (zlo + zhi)), seam_deg=seam2)
                        emit_pair(
                            cases,
                            catalogue="cyl_cyl",
                            family="cc_parallel",
                            variant=f"{rname}.{aname}",
                            pert_name=f"rad{'+' if sgn > 0 else '-'}{d:g}",
                            delta=sd,
                            node_a=cyl1,
                            node_b=p_c2,
                            predicates={**preds, "pert_kind": "single_radial"},
                            feature=realised,
                            extent=22.0,
                            exact=False,
                        )
                if bkind == "coax_eq":
                    # Also offset axis slightly (d = +delta, r1 = r2)
                    for d in deltas:
                        p_c2 = make_cyl(r2, zhi - zlo, (d, 0.0, 0.5 * (zlo + zhi)), seam_deg=seam2)
                        emit_pair(
                            cases,
                            catalogue="cyl_cyl",
                            family="cc_parallel",
                            variant=f"{rname}.{aname}",
                            pert_name=f"shift+{d:g}",
                            delta=d,
                            node_a=cyl1,
                            node_b=p_c2,
                            predicates={**preds, "pert_kind": "axis_shift"},
                            feature=d,
                            extent=22.0,
                            exact=False,
                        )

            # Coupled radial + axial perturbations on tangent + cap-coincident
            if (not quick) and bkind == "d" and z_coinc and rname in ("int_tangent", "ext_tangent") and aname in ("equals", "meets"):
                for d in (1e-6, 1e-4):
                    for sr, sa in ((-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)):
                        nd = d_gap + sr * d
                        nzlo = zlo + (sa * d if 0 in z_coinc else 0.0)
                        nzhi = zhi + (sa * d if 1 in z_coinc else 0.0)
                        realised = min(abs(nd - d_gap), abs(nzlo - zlo))
                        p_c2 = make_cyl(r2, nzhi - nzlo, (nd, 0.0, 0.5 * (nzlo + nzhi)), seam_deg=seam2)
                        sr_s = "+" if sr > 0 else "-"
                        sa_s = "+" if sa > 0 else "-"
                        emit_pair(
                            cases,
                            catalogue="cyl_cyl",
                            family="cc_parallel",
                            variant=f"{rname}.{aname}",
                            pert_name=f"cpl_{sr_s}{sa_s}{d:g}",
                            delta=d,
                            node_a=cyl1,
                            node_b=p_c2,
                            predicates={**preds, "pert_kind": "coupled_rad_ax"},
                            feature=realised,
                            extent=22.0,
                            exact=False,
                        )


def build_cc_intersecting(cases, quick):
    """Intersecting non-parallel axes (d = 0): perpendicular, oblique, Steinmetz, caps."""
    deltas = [1e-6] if quick else [1e-9, 1e-6, 1e-4]
    r1, h1 = 5.0, 20.0
    cyl1 = make_cyl(r1, h1, (0.0, 0.0, 0.0))

    angles = [90.0, 45.0] if quick else [90.0, 45.0, 25.0]
    for deg in angles:
        rad_a = math.radians(deg)
        ax2 = (0.0, math.sin(rad_a), math.cos(rad_a))
        h_thr = math.ceil(2.0 * (r1 + r1) / math.sin(rad_a) + 8.0)
        c1_thr = make_cyl(r1, h_thr, (0.0, 0.0, 0.0))

        # 1) Unequal through-pierce (2 disjoint closed loops wholly inside curved face)
        cyl2_un = make_cyl(3.0, h_thr + 2.0, (0.0, 0.0, 0.0), axis=ax2)
        emit_pair(
            cases,
            catalogue="cyl_cyl",
            family="cc_intersecting",
            variant=f"ang{deg:g}.unequal_through",
            pert_name="exact",
            delta=0.0,
            node_a=c1_thr,
            node_b=cyl2_un,
            predicates={"axis_rel": "intersecting", "radial_rel": "two_loops", "axial_rel": "through", "trim": "closed_loop"},
            extent=h_thr,
            exact=True,
        )

        # 2) Steinmetz equal radii (d=0, r1=r2 -> tangent crossing / figure-8)
        cyl2_eq = make_cyl(r1, h_thr + 2.0, (0.0, 0.0, 0.0), axis=ax2)
        emit_pair(
            cases,
            catalogue="cyl_cyl",
            family="cc_intersecting",
            variant=f"ang{deg:g}.steinmetz",
            pert_name="exact",
            delta=0.0,
            node_a=c1_thr,
            node_b=cyl2_eq,
            predicates={"axis_rel": "intersecting", "radial_rel": "steinmetz", "axial_rel": "through", "trim": "tangent_crossing"},
            extent=h_thr,
            exact=True,
            include_swap=(deg == 90.0),
        )
        # Perturb r2 = r1 +- delta around Steinmetz
        for d in deltas:
            for sgn in (-1.0, 1.0):
                nr2 = r1 + sgn * d
                p_c2 = make_cyl(nr2, h_thr + 2.0, (0.0, 0.0, 0.0), axis=ax2)
                emit_pair(
                    cases,
                    catalogue="cyl_cyl",
                    family="cc_intersecting",
                    variant=f"ang{deg:g}.steinmetz",
                    pert_name=f"r{'+' if sgn > 0 else '-'}{d:g}",
                    delta=sgn * d,
                    node_a=c1_thr,
                    node_b=p_c2,
                    predicates={"axis_rel": "intersecting", "radial_rel": "steinmetz", "axial_rel": "through", "trim": "near_steinmetz"},
                    feature=abs(nr2 - r1),
                    extent=h_thr,
                    exact=False,
                )

    # 3) End-cap strata at 90 deg (axis along Y, s in [s_lo, s_hi])
    ay = (0.0, 1.0, 0.0)
    cap_specs = [
        ("tee_equal", r1, 0.0, 12.0, "s_lo", "tee_center"),
        ("tee_unequal", 3.0, 0.0, 12.0, None, "tee_center"),
        ("cap_meets_wall_ext", 3.0, 5.0, 15.0, "s_lo", "cap_meets_curved"),
        ("cap_cuts_wall", 3.0, 3.0, 13.0, None, "branch_ends_trim"),
        ("cap_inside_wall", 3.0, -5.0, 5.0, "s_both", "cap_tangent_both"),
        ("carriers_miss", 3.0, 8.0, 18.0, None, "carriers_miss"),
    ]
    if quick:
        cap_specs = [s for s in cap_specs if s[0] in ("tee_equal", "cap_meets_wall_ext", "cap_cuts_wall", "carriers_miss")]

    for name, r2, slo, shi, pmode, trim in cap_specs:
        cyl2 = make_cyl(r2, shi - slo, (0.0, 0.5 * (slo + shi), 0.0), axis=ay)
        preds = {"axis_rel": "intersecting", "radial_rel": name, "axial_rel": name, "trim": trim}
        emit_pair(
            cases,
            catalogue="cyl_cyl",
            family="cc_intersecting",
            variant=f"ang90.{name}",
            pert_name="exact",
            delta=0.0,
            node_a=cyl1,
            node_b=cyl2,
            predicates=preds,
            extent=22.0,
            exact=True,
        )
        if pmode is not None:
            for d in deltas:
                for sgn in (-1.0, 1.0):
                    sd = sgn * d
                    nslo = slo + sd
                    nshi = shi + (sd if pmode == "s_both" else 0.0)
                    p_c2 = make_cyl(r2, nshi - nslo, (0.0, 0.5 * (nslo + nshi), 0.0), axis=ay)
                    emit_pair(
                        cases,
                        catalogue="cyl_cyl",
                        family="cc_intersecting",
                        variant=f"ang90.{name}",
                        pert_name=f"cap{'+' if sgn > 0 else '-'}{d:g}",
                        delta=sd,
                        node_a=cyl1,
                        node_b=p_c2,
                        predicates={**preds, "pert_kind": "single_cap"},
                        feature=abs(nslo - slo),
                        extent=22.0,
                        exact=False,
                    )

    # 4) Cap-cap coincidence on non-parallel axes: cyl2 at 90 deg with center at z = h1/2 - r2 (wall tangent to cyl1 top cap!)
    #    and cyl2 with bottom cap at z = h1/2 (cap edge touches cyl1 cap plane)
    cyl2_cap_tan = make_cyl(3.0, 16.0, (0.0, 0.0, 10.0 - 3.0), axis=ay)  # wall top at z=10 = cyl1 top cap!
    emit_pair(
        cases,
        catalogue="cyl_cyl",
        family="cc_intersecting",
        variant="ang90.wall_tan_cap_int",
        pert_name="exact",
        delta=0.0,
        node_a=cyl1,
        node_b=cyl2_cap_tan,
        predicates={"axis_rel": "intersecting", "radial_rel": "wall_tan_cap", "axial_rel": "cap_tangent", "trim": "cap_meets_curved"},
        extent=22.0,
        exact=True,
    )
    cyl2_cap_ext = make_cyl(3.0, 16.0, (0.0, 0.0, 10.0 + 3.0), axis=ay)  # wall bottom at z=10 = cyl1 top cap!
    emit_pair(
        cases,
        catalogue="cyl_cyl",
        family="cc_intersecting",
        variant="ang90.wall_tan_cap_ext",
        pert_name="exact",
        delta=0.0,
        node_a=cyl1,
        node_b=cyl2_cap_ext,
        predicates={"axis_rel": "intersecting", "radial_rel": "wall_tan_cap_ext", "axial_rel": "meets", "trim": "cap_meets_curved"},
        extent=22.0,
        exact=True,
    )


def build_cc_skew(cases, quick):
    """Skew non-parallel axes (d > 0): critical d = |r1-r2| and d = r1+r2 transitions."""
    deltas = [1e-6] if quick else [1e-9, 1e-6, 1e-4]
    r1, h1 = 5.0, 22.0
    cyl1 = make_cyl(r1, h1, (0.0, 0.0, 0.0))

    angles = [90.0] if quick else [90.0, 45.0]
    for deg in angles:
        rad_a = math.radians(deg)
        ax2 = (0.0, math.sin(rad_a), math.cos(rad_a))
        h_thr = math.ceil(2.0 * (r1 + r1) / math.sin(rad_a) + 8.0)
        c1_thr = make_cyl(r1, h_thr, (0.0, 0.0, 0.0))

        # With r1=5, r2=3: |r1-r2| = 2 (pinch/internal tangency), r1+r2 = 8 (external tangency)
        # With r1=5, r2=5: |r1-r2| = 0 (Steinmetz), r1+r2 = 10 (external tangency)
        specs = [
            ("two_loops", 3.0, 1.0, False, "two_loops"),
            ("crit_diff_tan", 3.0, 2.0, True, "internal_pinch"),
            ("one_loop", 3.0, 5.0, False, "one_loop"),
            ("crit_sum_tan", 3.0, 8.0, True, "external_point_tan"),
            ("separate_skew", 3.0, 10.0, False, "separate"),
            ("eq_one_loop", 5.0, 3.0, False, "one_loop"),
            ("eq_ext_tan", 5.0, 10.0, True, "external_point_tan"),
        ]
        if quick:
            specs = [s for s in specs if s[0] in ("two_loops", "crit_diff_tan", "one_loop", "crit_sum_tan")]

        for name, r2, d_off, is_crit, trim in specs:
            cyl2 = make_cyl(r2, h_thr + 2.0, (d_off, 0.0, 0.0), axis=ax2)
            preds = {"axis_rel": "skew", "radial_rel": name, "axial_rel": "through", "trim": trim}
            emit_pair(
                cases,
                catalogue="cyl_cyl",
                family="cc_skew",
                variant=f"ang{deg:g}.{name}",
                pert_name="exact",
                delta=0.0,
                node_a=c1_thr,
                node_b=cyl2,
                predicates=preds,
                extent=h_thr,
                exact=True,
                include_swap=(deg == 90.0 and is_crit),
            )
            if is_crit:
                for d in deltas:
                    for sgn in (-1.0, 1.0):
                        nd = d_off + sgn * d
                        p_c2 = make_cyl(r2, h_thr + 2.0, (nd, 0.0, 0.0), axis=ax2)
                        emit_pair(
                            cases,
                            catalogue="cyl_cyl",
                            family="cc_skew",
                            variant=f"ang{deg:g}.{name}",
                            pert_name=f"d{'+' if sgn > 0 else '-'}{d:g}",
                            delta=sgn * d,
                            node_a=c1_thr,
                            node_b=p_c2,
                            predicates={**preds, "pert_kind": "single_d"},
                            feature=abs(nd - d_off),
                            extent=h_thr,
                            exact=False,
                        )

    # Coupled (d, r2) Steinmetz neighbourhood at 90 deg: d in {0, +delta}, r2 = r1 +- delta
    if not quick:
        ay = (0.0, 1.0, 0.0)
        for d in (1e-6, 1e-4):
            for sr in (-1.0, 1.0):
                nr2 = r1 + sr * d
                p_c2 = make_cyl(nr2, 22.0, (d, 0.0, 0.0), axis=ay)
                emit_pair(
                    cases,
                    catalogue="cyl_cyl",
                    family="cc_skew",
                    variant="ang90.steinmetz_coupled",
                    pert_name=f"d+{d:g}_r{'+' if sr > 0 else '-'}{d:g}",
                    delta=d,
                    node_a=cyl1,
                    node_b=p_c2,
                    predicates={"axis_rel": "skew", "radial_rel": "steinmetz_coupled", "axial_rel": "through",
                                "trim": "near_steinmetz", "pert_kind": "coupled_d_r"},
                    feature=min(d, abs(nr2 - r1)),
                    extent=24.0,
                    exact=False,
                )

    # Skew cap trimming & carriers-miss at 90 deg (d = 5, r1=5, r2=3)
    ay = (0.0, 1.0, 0.0)
    skew_caps = [
        ("skew_cap_cuts_wall", 5.0, 0.0, 12.0, "branch_ends_trim"),
        ("skew_carriers_miss", 5.0, 10.0, 20.0, "carriers_miss"),
    ]
    for name, d_off, slo, shi, trim in skew_caps:
        cyl2 = make_cyl(3.0, shi - slo, (d_off, 0.5 * (slo + shi), 0.0), axis=ay)
        emit_pair(
            cases,
            catalogue="cyl_cyl",
            family="cc_skew",
            variant=f"ang90.{name}",
            pert_name="exact",
            delta=0.0,
            node_a=cyl1,
            node_b=cyl2,
            predicates={"axis_rel": "skew", "radial_rel": "one_loop", "axial_rel": name, "trim": trim},
            extent=24.0,
            exact=True,
        )


def build_cc_seam(cases, quick):
    """Cylinder-cylinder seam alignment & perturbation strata."""
    deltas = [1e-6] if quick else [1e-9, 1e-6, 1e-4]
    r1 = 5.0
    ay = (0.0, 1.0, 0.0)

    # 1) Steinmetz with seams rotated off the tangent crossing points (at x=+-5, y=0, z=0)
    #    At seam=0, BOTH cylinders have seams right at the two Steinmetz singular points!
    #    At seam=45, neither cylinder has a seam at the singular points!
    #    At seam=(0, 45), only Cyl 1 has a seam at the singular points!
    seam_pairs = [(0.0, 0.0), (45.0, 45.0)] if quick else [(0.0, 0.0), (45.0, 45.0), (0.0, 45.0), (23.1, 37.3)]
    for s1, s2 in seam_pairs:
        c1 = make_cyl(r1, 20.0, (0.0, 0.0, 0.0), seam_deg=s1)
        c2 = make_cyl(r1, 20.0, (0.0, 0.0, 0.0), axis=ay, seam_deg=s2)
        emit_pair(
            cases,
            catalogue="cyl_cyl",
            family="cc_seam",
            variant=f"steinmetz_s{s1:g}_{s2:g}",
            pert_name="exact",
            delta=0.0,
            node_a=c1,
            node_b=c2,
            predicates={"axis_rel": "intersecting", "radial_rel": "steinmetz", "axial_rel": "through",
                        "trim": "seam_on_singular" if (s1 == 0.0 and s2 == 0.0) else "seam_rotated"},
            extent=22.0,
            exact=True,
            include_swap=True,
        )

    # 2) Skew critical pinch (d = |r1-r2| = 2) with seams on vs off the pinch point (+5, 0, 0)
    for s1, s2 in ([(0.0, 0.0), (37.3, 23.1)] if not quick else [(37.3, 23.1)]):
        c1 = make_cyl(5.0, 22.0, (0.0, 0.0, 0.0), seam_deg=s1)
        c2 = make_cyl(3.0, 24.0, (2.0, 0.0, 0.0), axis=ay, seam_deg=s2)
        emit_pair(
            cases,
            catalogue="cyl_cyl",
            family="cc_seam",
            variant=f"skew_pinch_s{s1:g}_{s2:g}",
            pert_name="exact",
            delta=0.0,
            node_a=c1,
            node_b=c2,
            predicates={"axis_rel": "skew", "radial_rel": "crit_diff_tan", "axial_rel": "through",
                        "trim": "seam_on_pinch" if s1 == 0.0 else "seam_off_pinch"},
            extent=24.0,
            exact=True,
            include_swap=True,
        )

    # 3) Parallel internal tangency with seam perturbed +-delta off the tangent generator
    c1_base = make_cyl(5.0, 16.0, (0.0, 0.0, 0.0), seam_deg=0.0)
    for d in deltas:
        deg_off = math.degrees(d / 3.0)
        for sgn in (-1.0, 1.0):
            c2 = make_cyl(3.0, 20.0, (2.0, 0.0, 0.0), seam_deg=sgn * deg_off)
            emit_pair(
                cases,
                catalogue="cyl_cyl",
                family="cc_seam",
                variant="par_int_tan_seam",
                pert_name=f"seam{'+' if sgn > 0 else '-'}{d:g}",
                delta=sgn * d,
                node_a=c1_base,
                node_b=c2,
                predicates={"axis_rel": "parallel", "radial_rel": "int_tangent", "axial_rel": "during", "trim": "seam_near_tangent"},
                feature=d,
                extent=22.0,
                exact=False,
            )


BUILDERS = {
    "bc_parallel": build_bc_parallel,
    "bc_perp": build_bc_perp,
    "bc_tilted": build_bc_tilted,
    "bc_seam": build_bc_seam,
    "cc_parallel": build_cc_parallel,
    "cc_intersecting": build_cc_intersecting,
    "cc_skew": build_cc_skew,
    "cc_seam": build_cc_seam,
}


def build_cases(families, quick=False):
    cases = []
    for fam in families:
        BUILDERS[fam](cases, quick)
    # Ensure unique IDs
    ids = [c["id"] for c in cases]
    if len(ids) != len(set(ids)):
        dups = [k for k, v in Counter(ids).items() if v > 1]
        raise RuntimeError(f"Duplicate case IDs: {dups[:10]}")
    return cases


# --------------------------------------------------------------------------
# Judging & reporting


def judge(cases, results):
    by_group = defaultdict(dict)
    for c in cases:
        key = (c["family"], c["variant"], c["op"], c["pert"])
        by_group[key][c["transform"]] = c

    verdicts = []
    for key, group in by_group.items():
        base = group.get("id")
        base_r = results.get(base["id"]) if base else None
        for tname, c in group.items():
            r = results.get(c["id"], {"ok": False, "refusal": "no result"})
            ref = c["ref"]
            char_vol = c["char_vol"]
            v = {
                "id": c["id"],
                "catalogue": c["catalogue"],
                "family": c["family"],
                "variant": c["variant"],
                "op": c["op"],
                "pert": c["pert"],
                "delta": c["delta"],
                "transform": tname,
                "stratum": c["stratum"],
                "predicates": c["predicates"],
                "ref": ref,
                "ok": r.get("ok"),
                "seconds": r.get("seconds"),
            }
            fails = []
            if not r.get("ok"):
                kind = adv.refusal_kind(r.get("refusal", ""))
                v["refusal"] = kind
                # Only exact-empty targets (ref == 0.0) are informational empty
                # refusals; positive thin/grazing solids must not be masked by an
                # absolute volume cutoff.
                if ref == 0.0:
                    fails.append(("empty_refused", kind))
                elif tname != "id" and base_r and base_r.get("ok"):
                    fails.append(("refusal_not_invariant", kind))
                else:
                    fails.append(("refused", kind))
            else:
                vol = float(r["volume"])
                v["volume"] = vol
                if ref == 0.0:
                    if abs(vol) > 1e-6 * char_vol:
                        fails.append(("wrong_volume", f"expected empty, got {vol:.3e}"))
                else:
                    if vol < -1e-9 * char_vol:
                        fails.append(("negative_volume", f"got {vol:.6g}, ref {ref:.6g}"))
                    rel = abs(vol - ref) / abs(ref)
                    v["ref_rel"] = rel
                    if rel > 1e-6:
                        fails.append(("wrong_volume", f"rel {rel:.1e} (got {vol:.6g}, ref {ref:.6g})"))

                # Independent topological invariants (stratified closed boundary
                # + manifold normalization + consistency identity chi(X) = chi(X~) - pinch)
                open_e = int(r.get("open_edges", 0))
                nm_e = int(r.get("nonmanifold_edges", 0))
                irreg_v = int(r.get("irregular_vertex_links", 0))
                if open_e > 0 or nm_e > 0 or irreg_v > 0:
                    fails.append(("topo_invalid", f"open={open_e} nonmanifold={nm_e} irregular_links={irreg_v}"))
                if "euler_characteristic" in r and "shells" in r:
                    chi = int(r["euler_characteristic"])
                    norm_chi = int(r.get("normalized_euler_characteristic", chi))
                    shells = int(r["shells"])
                    comps = int(r.get("components", shells))
                    pinch = int(r.get("pinch_vertices", 0))
                    v["shells"] = shells
                    v["components"] = comps
                    v["euler_characteristic"] = chi
                    v["normalized_euler_characteristic"] = norm_chi
                    v["pinch_vertices"] = pinch
                    if shells > 0 and (norm_chi % 2) != 0:
                        fails.append(("topo_invalid", f"odd normalized euler chi={norm_chi} global={chi} shells={shells}"))
                    if open_e == 0 and nm_e == 0 and irreg_v == 0 and chi != norm_chi - pinch:
                        fails.append(("topo_invalid", f"euler mismatch chi={chi} != norm={norm_chi} - pinch={pinch}"))

                if tname != "id" and base_r and base_r.get("ok"):
                    bvol = float(base_r["volume"])
                    denom = max(abs(bvol), 1e-9 * char_vol)
                    rel_inv = abs(vol - bvol) / denom
                    v["invariance_rel"] = rel_inv
                    if rel_inv > 1e-7:
                        check = "not_commutative" if tname == "swap" else "not_invariant"
                        fails.append((check, f"rel {rel_inv:.1e}"))
                    if (
                        "shells" in r
                        and "shells" in base_r
                        and "euler_characteristic" in r
                        and "euler_characteristic" in base_r
                    ):
                        t_now = (
                            int(r["shells"]),
                            int(r.get("components", r["shells"])),
                            int(r["euler_characteristic"]),
                            int(r.get("normalized_euler_characteristic", r["euler_characteristic"])),
                            int(r.get("pinch_vertices", 0)),
                        )
                        t_base = (
                            int(base_r["shells"]),
                            int(base_r.get("components", base_r["shells"])),
                            int(base_r["euler_characteristic"]),
                            int(base_r.get("normalized_euler_characteristic", base_r["euler_characteristic"])),
                            int(base_r.get("pinch_vertices", 0)),
                        )
                        if t_now != t_base:
                            fails.append(
                                (
                                    "topo_not_invariant",
                                    f"shells/comp/chi/norm/pinch {t_base} -> {t_now}",
                                )
                            )
                    if "faces" in r and "faces" in base_r:
                        if (r.get("faces"), r.get("edges")) != (base_r.get("faces"), base_r.get("edges")):
                            v["topo_diff"] = f"{base_r.get('faces')}/{base_r.get('edges')} -> {r.get('faces')}/{r.get('edges')}"
            v["fails"] = fails
            verdicts.append(v)
    return verdicts


def summary(verdicts):
    lines = []
    real = [v for v in verdicts if any(f[0] != "empty_refused" for f in v["fails"])]
    empty = [v for v in verdicts if v["fails"] and v not in real]
    passed = len(verdicts) - len(real) - len(empty)
    lines.append(
        f"{len(verdicts)} cases, {passed} pass, {len(real)} fail, "
        f"{len(empty)} empty results refused (informational)"
    )

    # By catalogue & family
    lines.append("\nby catalogue / family (total / pass / fail / empty_ref / wrong_vol):")
    fams = sorted({(v["catalogue"], v["family"]) for v in verdicts})
    for cat, fam in fams:
        sub = [v for v in verdicts if v["family"] == fam]
        s_real = [v for v in sub if any(f[0] != "empty_refused" for f in v["fails"])]
        s_emp = [v for v in sub if v["fails"] and v not in s_real]
        s_wv = sum(1 for v in s_real if any(f[0] == "wrong_volume" for f in v["fails"]))
        s_pass = len(sub) - len(s_real) - len(s_emp)
        lines.append(f"  {cat:8s} {fam:16s}  {len(sub):5d} / {s_pass:5d} pass / {len(s_real):4d} fail / {len(s_emp):3d} empty / {s_wv:3d} wrong_vol")

    # By stratum (resolved vs sub_band)
    for stratum in ("resolved", "sub_band"):
        part = [v for v in verdicts if v["stratum"] == stratum]
        bad = [v for v in real if v["stratum"] == stratum]
        lines.append(f"\nstratum {stratum}: {len(part)} cases, {len(bad)} fail")
        by, ex = Counter(), {}
        for v in bad:
            for check, detail in v["fails"]:
                if check == "empty_refused":
                    continue
                kind = detail if check in ("refused", "refusal_not_invariant") else ""
                key = (v["family"], v["op"], check, kind[:48])
                by[key] += 1
                ex.setdefault(key, v["id"])
        for key, n in by.most_common(35):
            lines.append(f"  {n:5d}  {key[0]:16s} {key[1]:9s} {key[2]:22s} {key[3]:48s} e.g. {ex[key]}")

    # Predicate coverage table (axis_rel, trim)
    lines.append("\nby predicate (axis_rel / trim) [resolved only: total / fail / wrong_vol]:")
    p_tot, p_fail, p_wv = Counter(), Counter(), Counter()
    for v in verdicts:
        if v["stratum"] != "resolved":
            continue
        k = (v["catalogue"], v["predicates"].get("axis_rel", "?"), v["predicates"].get("trim", "?"))
        p_tot[k] += 1
        if any(f[0] != "empty_refused" for f in v["fails"]):
            p_fail[k] += 1
            if any(f[0] == "wrong_volume" for f in v["fails"]):
                p_wv[k] += 1
    for k in sorted(p_tot):
        lines.append(f"  {k[0]:8s} {k[1]:13s} {k[2]:22s}  {p_tot[k]:4d} total  {p_fail[k]:4d} fail  {p_wv[k]:3d} wrong_vol")

    # Wrong-volume callout (highest priority: wrong answers outrank refusals)
    wvs = [v for v in real if any(f[0] == "wrong_volume" for f in v["fails"])]
    if wvs:
        lines.append(f"\nWRONG VOLUME CASES ({len(wvs)} total, showing up to 25):")
        for v in wvs[:25]:
            det = next(d for c, d in v["fails"] if c == "wrong_volume")
            lines.append(f"  {v['id']}  {det}")

    # Topology invariance notes (informational)
    topo_diffs = [v for v in verdicts if v.get("topo_diff")]
    if topo_diffs:
        lines.append(f"\ntopology changes under transform/swap (informational): {len(topo_diffs)} cases, e.g. {topo_diffs[0]['id']} ({topo_diffs[0]['topo_diff']})")

    slow = sorted((v for v in verdicts if v.get("seconds") is not None), key=lambda v: -v["seconds"])[:5]
    if slow:
        lines.append("\nslowest: " + ", ".join(f"{v['id']} {v['seconds']}s" for v in slow))
    return "\n".join(lines)


# --------------------------------------------------------------------------
# Self-test: verify exact volume integrators against closed forms & Monte Carlo


def selftest():
    print("Running exact volume oracle self-tests...")
    # 1. Steinmetz exact: two perpendicular cylinders of r=5 -> 16*r^3/3
    c1 = make_cyl(5.0, 20.0, (0, 0, 0))
    c2 = make_cyl(5.0, 20.0, (0, 0, 0), axis=(0, 1, 0))
    v = cyl_cyl_intersection_volume(c1, c2)
    ref = 16.0 * 5.0 ** 3 / 3.0
    assert abs(v - ref) / ref < 1e-13, f"Steinmetz 90 mismatch: {v} vs {ref}"
    print(f"  [OK] Steinmetz 90 deg: rel err = {abs(v - ref) / ref:.2e}")

    # 2. Oblique Steinmetz exact: angle theta -> (16*r^3/3) / sin(theta) (long enough to avoid caps)
    c1_long = make_cyl(5.0, 60.0, (0, 0, 0))
    for deg in (45.0, 30.0, 25.0):
        a = math.radians(deg)
        c2o = make_cyl(5.0, 60.0, (0, 0, 0), axis=(0, math.sin(a), math.cos(a)))
        vo = cyl_cyl_intersection_volume(c1_long, c2o)
        ref_o = (16.0 * 5.0 ** 3 / 3.0) / math.sin(a)
        assert abs(vo - ref_o) / ref_o < 1e-12, f"Steinmetz {deg} mismatch: {vo} vs {ref_o}"
        print(f"  [OK] Steinmetz {deg} deg: rel err = {abs(vo - ref_o) / ref_o:.2e}")

    # 3. Oblique cylinder completely inside infinite slab [-5, 5] in Z:
    #    volume = pi * r^2 * H_slab / cos(theta)
    box_slab = make_box(100.0, 100.0, 10.0, (0, 0, 0))
    a = math.radians(37.3)
    cyl_obl = make_cyl(2.5, 40.0, (0, 0, 0), axis=(math.sin(a), 0, math.cos(a)))
    vb = box_cyl_intersection_volume(box_slab, cyl_obl)
    ref_b = math.pi * 2.5 ** 2 * 10.0 / math.cos(a)
    assert abs(vb - ref_b) / ref_b < 1e-13, f"Oblique slab mismatch: {vb} vs {ref_b}"
    print(f"  [OK] Oblique cyl-slab: rel err = {abs(vb - ref_b) / ref_b:.2e}")

    # 4. Inscribed box-cylinder (exact pi*r^2*h), circumscribed (exact box vol), and tangent rotated seam
    box10 = make_box(10.0, 10.0, 10.0, (0, 0, 0))
    vi_in = box_cyl_intersection_volume(box10, make_cyl(5.0, 10.0, (0, 0, 0)))
    assert abs(vi_in - math.pi * 25.0 * 10.0) < 1e-11
    vi_out = box_cyl_intersection_volume(box10, make_cyl(5.0 * math.sqrt(2.0), 10.0, (0, 0, 0)))
    assert abs(vi_out - 1000.0) < 1e-11
    for ang in (0.0, 22.5, 45.0, 17.3):
        vi_tan = box_cyl_intersection_volume(box10, make_cyl(3.0, 16.0, (0, 0, 2), axis=(1, 0, 0), seam_deg=ang))
        assert abs(vi_tan - math.pi * 9.0 * 10.0) < 1e-11, f"tangent seam {ang}: {vi_tan}"
    print("  [OK] Inscribed / circumscribed / tangent-seam box-cylinder exact")

    # 5. Cross-check tricky skew & oblique cases against csg.Oracle Monte Carlo (4 sigma)
    mc_checks = [
        ("bc_oblique45_cross", box10, make_cyl(3.5, 22.0, (0, 0, 0), axis=(1, 0, 1))),
        ("bc_diag3d", box10, make_cyl(2.5, 24.0, (0, 0, 0), axis=(1, 1, 1))),
        ("bc_oblique_cap", box10, make_cyl(3.0, 10.0, (2.5, 0, 2.5), axis=(1, 0, 1))),
        ("bc_corner_through", box10, make_cyl(3.0 * math.sqrt(2.0), 10.0, (2, 2, 0))),
        ("cc_skew90_one_loop", c1, make_cyl(3.0, 24.0, (5.0, 0, 0), axis=(0, 1, 0))),
        ("cc_skew45_one_loop", c1, make_cyl(3.0, 24.0, (5.0, 0, 0), axis=(0, 1, 1))),
        ("cc_skew90_cap_cuts", c1, make_cyl(3.0, 12.0, (5.0, 6.0, 0), axis=(0, 1, 0))),
        ("cc_int90_cap_cuts", c1, make_cyl(3.0, 10.0, (0, 8.0, 0), axis=(0, 1, 0))),
        ("cc_int90_wall_tan_cap", make_cyl(5.0, 20.0, (0, 0, 0)), make_cyl(3.0, 16.0, (0, 0, 7.0), axis=(0, 1, 0))),
    ]
    for label, a_node, b_node in mc_checks:
        if label.startswith("bc_"):
            exact_v = box_cyl_intersection_volume(a_node, b_node)
        else:
            exact_v = cyl_cyl_intersection_volume(a_node, b_node)
        mc_v, sigma = adv.oracle_volume(adv.op("intersect", a_node, b_node), samples=500_000, seed=13)
        z = (exact_v - mc_v) / max(sigma, 1e-12)
        assert abs(z) < 4.0, f"MC mismatch on {label}: exact={exact_v:.6f}, mc={mc_v:.6f} +- {sigma:.6f} (z={z:+.2f})"
        print(f"  [OK] {label:24s} exact={exact_v:10.4f}  MC={mc_v:10.4f} +- {sigma:.3f} (z={z:+.2f})")

    # 6. Verify tiny grazing perturbations (delta = 1e-9) produce positive finite volume
    c_graze = make_cyl(3.0, 24.0, (8.0 - 1e-9, 0.0, 0.0), axis=(0, 1, 0))
    vg = cyl_cyl_intersection_volume(c1, c_graze)
    assert vg > 0.0 and math.isfinite(vg), f"Grazing volume failed: {vg}"
    print(f"  [OK] Skew grazing delta=1e-9: V_int = {vg:.3e}")

    print("All exact volume oracle self-tests PASSED.")


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("selftest")
    c = sub.add_parser("cases")
    c.add_argument("--families", default=",".join(ALL_FAMILIES))
    c.add_argument("--quick", action="store_true")
    r = sub.add_parser("run")
    r.add_argument("ext")
    r.add_argument("out")
    r.add_argument("--families", default=",".join(ALL_FAMILIES))
    r.add_argument("--quick", action="store_true")
    r.add_argument("--timeout", type=float, default=120)
    r.add_argument("--keep-diag", action="store_true", help="Keep diag.jsonl after extracting signatures.json")
    j = sub.add_parser("judge")
    j.add_argument("out")
    j.add_argument("--families", default=",".join(ALL_FAMILIES))
    j.add_argument("--quick", action="store_true")
    args = ap.parse_args()

    if args.cmd == "selftest":
        selftest()
        return

    fams = [f.strip() for f in args.families.split(",") if f.strip()]
    cases = build_cases(fams, args.quick)
    if args.cmd == "cases":
        by_fam = Counter(c["family"] for c in cases)
        by_cat = Counter(c["catalogue"] for c in cases)
        print(json.dumps({"total": len(cases), "by_catalogue": dict(by_cat), "by_family": dict(by_fam)}, indent=2))
        return

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "meta.json").write_text(
        json.dumps([{k: c[k] for k in c if k != "tree"} for c in cases]),
        encoding="utf-8",
    )
    if args.cmd == "judge":
        results = {r["id"]: r for r in adv.read_jsonl(out / "results.jsonl") if "ok" in r}
    else:
        results = adv.run_cases(os.path.abspath(args.ext), cases, out, args.timeout)

    verdicts = judge(cases, results)
    with open(out / "verdicts.jsonl", "w", encoding="utf-8") as f:
        for v in verdicts:
            f.write(json.dumps(v) + "\n")

    saved = out / "signatures.json"
    diag_path = out / "diag.jsonl"
    if diag_path.exists():
        sigs = adv.signatures(out, results)
        saved.write_text(json.dumps(sigs), encoding="utf-8")
        if args.cmd == "run" and not args.keep_diag:
            diag_path.unlink(missing_ok=True)
    else:
        sigs = json.loads(saved.read_text(encoding="utf-8")) if saved.exists() else {}

    text = summary(verdicts) + "\n\n" + adv.signature_summary(verdicts, sigs)
    (out / "summary.txt").write_text(text, encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
