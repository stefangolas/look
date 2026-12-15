"""Adversarial enumeration for quadric pairs and torus intersections.

Implements Section 3.3 of docs/ADVERSARIAL_ENUMERATION_PLAN.md:
  - Catalogue 1 (quadrics): pairs of exact rational Plane, Cylinder, Cone, Sphere,
    Ellipsoid (Sphere + non-uniform scale), Elliptic/Hyperbolic Paraboloid, and
    1-Sheet/2-Sheet Hyperboloid classified by real-pencil signature type:
      q_smooth_quartic      1-loop and 2-loop smooth quartic curves
      q_nodal_cuspidal      nodal figure-8 and A2 cuspidal osculation + delta ladder
      q_reducible_conics    Steinmetz / coaxial / symmetric conic pairs + perturbations
      q_saddle_hyperboloid  ruling-pair tangent planes, saddles, and hyperboloid cuts
  - Catalogue 2 (torus): quartic torus against plane (including bitangent
    Villarceau circles), cylinder, sphere, and torus:
      torus_plane_axial     horizontal cuts across crown/equator/bottom
      torus_plane_vertical  meridian, inner-gorge hippopede lemniscate, outer tangency
      torus_villarceau      bitangent Villarceau circle pair + angular/offset perturbations
      torus_cylinder        coaxial, parallel offset, and perpendicular cuts
      torus_sphere          concentric, equator, gorge, and crown tangencies
      torus_torus           coaxial shifted/unequal and orthogonal linked tori

All solids realize with exact ResultTable carriers (zero chorded LatheEdge::Spline).
Exact references use 30-digit mpmath (with math/Gauss-Legendre 32-pt fallback)
directly on the float64 tree coordinates; general non-axisymmetric pairs use
extended csg.Oracle Monte Carlo (4 sigma).

usage:
  python quadrics_torus.py selftest
  python quadrics_torus.py cases [--families ...] [--quick]
  python quadrics_torus.py run   EXTDIR OUTDIR [--families ...] [--quick] [--timeout S]
  python quadrics_torus.py judge OUTDIR [--families ...] [--quick]
"""
from __future__ import annotations

import argparse
import json
import math
import os
import sys
from collections import Counter
from pathlib import Path

import numpy as np

try:
    import mpmath as mp
    mp.mp.dps = 30
    PI_MP = mp.pi
except ImportError:
    mp = None
    PI_MP = math.pi

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "equiv"))
import adv  # noqa: E402
import csg  # noqa: E402

GL_X, GL_W = np.polynomial.legendre.leggauss(32)
GL_T = 0.5 * (GL_X + 1.0)
GL_WT = 0.5 * GL_W
COS_U = 0.5 * (1.0 - np.cos(math.pi * GL_T))
COS_DU = 0.5 * math.pi * np.sin(math.pi * GL_T) * GL_WT

OPS = ("union", "intersect", "a_minus_b", "b_minus_a")

QUADRIC_FAMILIES = (
    "q_smooth_quartic",
    "q_nodal_cuspidal",
    "q_reducible_conics",
    "q_saddle_hyperboloid",
)
TORUS_FAMILIES = (
    "torus_plane_axial",
    "torus_plane_vertical",
    "torus_villarceau",
    "torus_cylinder",
    "torus_sphere",
    "torus_torus",
)
ALL_FAMILIES = QUADRIC_FAMILIES + TORUS_FAMILIES

DELTAS_FULL = (0.0, 1e-12, -1e-12, 1e-9, -1e-9, 1e-6, -1e-6, 1e-4, -1e-4, 1e-2, -1e-2)
DELTAS_QUICK = (0.0, 1e-9, -1e-9, 1e-4, -1e-4)

# --------------------------------------------------------------------------
# Exact rational solid builders (degree-(2,2) Polyhedron + analytic primitives)


def _conic_arc_u(theta, theta_a, theta_b):
    alpha = 0.5 * (theta_b - theta_a)
    phi = theta - 0.5 * (theta_a + theta_b)
    t = math.tan(0.5 * phi) / math.tan(0.5 * alpha)
    return min(1.0, max(0.0, 0.5 * (1.0 + t)))


def _add_ogrid_cap(vertices, faces, nets, face_nets, center_z, rx, ry, rim_ids, flip_down):
    sub = len(rim_ids) // 4
    w1 = math.sqrt(0.5)
    u_params = [_conic_arc_u(s * (0.5 * math.pi) / sub, 0.0, 0.5 * math.pi) for s in range(sub + 1)]
    d_pts = [
        [0.5 * rx, 0.0, center_z],
        [0.0, 0.5 * ry, center_z],
        [-0.5 * rx, 0.0, center_z],
        [0.0, -0.5 * ry, center_z],
    ]
    d_ids = []
    for p in d_pts:
        d_ids.append(len(vertices))
        vertices.append(p)

    def mid(a, b):
        return [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]), 0.5 * (a[2] + b[2])]

    for q in range(4):
        th_a = q * 0.5 * math.pi
        th_b = th_a + 0.5 * math.pi
        th_m = 0.5 * (th_a + th_b)
        p0_0 = [rx * math.cos(th_a), ry * math.sin(th_a), center_z]
        p0_1 = [rx / w1 * math.cos(th_m), ry / w1 * math.sin(th_m), center_z]
        p0_2 = [rx * math.cos(th_b), ry * math.sin(th_b), center_z]
        qn = (q + 1) % 4
        p1_0, p1_1, p1_2 = d_pts[q], mid(d_pts[q], d_pts[qn]), d_pts[qn]
        f_verts = [rim_ids[(q * sub + s) % (4 * sub)] for s in range(sub + 1)] + [d_ids[qn], d_ids[q]]
        f_uv = [[u_params[s], 0.0] for s in range(sub + 1)] + [[1.0, 1.0], [0.0, 1.0]]
        if flip_down:
            f_verts.reverse()
            f_uv.reverse()
        net_idx = len(nets)
        nets.append({
            "degree_u": 2,
            "degree_v": 1,
            "knots_u": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            "knots_v": [0.0, 0.0, 1.0, 1.0],
            "points": [p0_0, p0_1, p0_2, p1_0, p1_1, p1_2],
            "weights": [1.0, w1, 1.0, 1.0, w1, 1.0],
        })
        face_nets.append({"face": len(faces), "net": net_idx, "loop_uv": f_uv})
        faces.append(f_verts)

    c_pts = [
        d_pts[0], mid(d_pts[0], d_pts[1]), d_pts[1],
        mid(d_pts[0], d_pts[3]), [0.0, 0.0, center_z], mid(d_pts[1], d_pts[2]),
        d_pts[3], mid(d_pts[3], d_pts[2]), d_pts[2],
    ]
    c_wts = [1.0, w1, 1.0, w1, 0.5, w1, 1.0, w1, 1.0]
    c_verts = list(d_ids)
    c_uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    if flip_down:
        c_verts.reverse()
        c_uv.reverse()
    net_idx = len(nets)
    nets.append({
        "degree_u": 2,
        "degree_v": 2,
        "knots_u": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        "knots_v": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        "points": c_pts,
        "weights": c_wts,
    })
    face_nets.append({"face": len(faces), "net": net_idx, "loop_uv": c_uv})
    faces.append(c_verts)


def _build_revolution_quadric(profile_pts, profile_wts, a, b, sub=8):
    w1 = math.sqrt(0.5)
    inv_w = math.sqrt(2.0)
    u_params = [_conic_arc_u(s * (0.5 * math.pi) / sub, 0.0, 0.5 * math.pi) for s in range(sub + 1)]
    r0, z0 = profile_pts[0]
    r1, z1 = profile_pts[2]

    vertices, bot_rim, top_rim = [], [], []
    for k in range(4 * sub):
        th = k * (2.0 * math.pi) / (4 * sub)
        c, s = math.cos(th), math.sin(th)
        bot_rim.append(len(vertices))
        vertices.append([a * r0 * c, b * r0 * s, z0])
        top_rim.append(len(vertices))
        vertices.append([a * r1 * c, b * r1 * s, z1])

    faces, nets, face_nets = [], [], []
    knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    wus = [1.0, w1, 1.0]
    for q in range(4):
        th_a = q * 0.5 * math.pi
        th_b = th_a + 0.5 * math.pi
        th_m = 0.5 * (th_a + th_b)
        e_maj = [
            [math.cos(th_a), math.sin(th_a)],
            [math.cos(th_m) * inv_w, math.sin(th_m) * inv_w],
            [math.cos(th_b), math.sin(th_b)],
        ]
        pts, wts = [], []
        for j in range(3):
            rj, zj = profile_pts[j]
            wj = profile_wts[j]
            for i in range(3):
                pts.append([a * rj * e_maj[i][0], b * rj * e_maj[i][1], zj])
                wts.append(wus[i] * wj)
        f_verts = [bot_rim[(q * sub + s) % (4 * sub)] for s in range(sub + 1)] + [
            top_rim[(q * sub + s) % (4 * sub)] for s in range(sub, -1, -1)
        ]
        f_uv = [[u_params[s], 0.0] for s in range(sub + 1)] + [
            [u_params[s], 1.0] for s in range(sub, -1, -1)
        ]
        net_idx = len(nets)
        nets.append({
            "degree_u": 2,
            "degree_v": 2,
            "knots_u": knots,
            "knots_v": knots,
            "points": pts,
            "weights": wts,
        })
        face_nets.append({"face": len(faces), "net": net_idx, "loop_uv": f_uv})
        faces.append(f_verts)

    _add_ogrid_cap(vertices, faces, nets, face_nets, z0, a * r0, b * r0, bot_rim, flip_down=True)
    _add_ogrid_cap(vertices, faces, nets, face_nets, z1, a * r1, b * r1, top_rim, flip_down=False)
    return {
        "kind": "polyhedron",
        "vertices": vertices,
        "faces": faces,
        "nets": nets,
        "face_nets": face_nets,
    }


def make_box(lx, ly, lz, center=(0.0, 0.0, 0.0), axis=None):
    rot = adv.frame(axis) if axis is not None else None
    return adv.part({"kind": "box", "length": float(lx), "width": float(ly), "height": float(lz)},
                    tuple(float(v) for v in center), rot)


def make_cyl(radius, height, center=(0.0, 0.0, 0.0), axis=(0.0, 0.0, 1.0)):
    return adv.cylinder(float(radius), float(height), tuple(float(v) for v in center), axis)


def make_cone(rb, rt, height, center=(0.0, 0.0, 0.0), axis=(0.0, 0.0, 1.0)):
    return adv.part(
        {"kind": "cone", "bottom_radius": float(rb), "top_radius": float(rt), "height": float(height)},
        tuple(float(v) for v in center),
        adv.frame(axis),
    )


def make_sphere(radius, center=(0.0, 0.0, 0.0)):
    return adv.part({"kind": "sphere", "radius": float(radius)}, tuple(float(v) for v in center))


def make_ellipsoid(a, b, c, center=(0.0, 0.0, 0.0), axis=(0.0, 0.0, 1.0)):
    p = adv.part({"kind": "sphere", "radius": 1.0}, tuple(float(v) for v in center), adv.frame(axis))
    p["part"]["scale"] = [float(a), float(b), float(c)]
    return p


def make_torus(major, minor, center=(0.0, 0.0, 0.0), axis=(0.0, 0.0, 1.0)):
    return adv.part(
        {"kind": "torus", "major": float(major), "minor": float(minor)},
        tuple(float(v) for v in center),
        adv.frame(axis),
    )


def make_elliptic_paraboloid(a, b, h, r0=0.15, center=(0.0, 0.0, 0.0)):
    pts = [(1.0, 0.0), (0.5 * (1.0 + r0), h * (1.0 - r0)), (r0, h * (1.0 - r0 * r0))]
    solid = _build_revolution_quadric(pts, [1.0, 1.0, 1.0], float(a), float(b))
    vol = 0.5 * math.pi * a * b * h * (1.0 - r0 ** 4)
    return adv.part(solid, tuple(float(v) for v in center)), vol


def make_hp_saddle(half_l, z0, alpha, center=(0.0, 0.0, 0.0)):
    l = float(half_l)
    z0 = float(z0)
    alpha = float(alpha)
    verts = [
        [-l, -l, 0.0], [l, -l, 0.0], [l, l, 0.0], [-l, l, 0.0],
        [-l, -l, z0 + alpha * l * l], [l, -l, z0 - alpha * l * l],
        [l, l, z0 + alpha * l * l], [-l, l, z0 - alpha * l * l],
    ]
    faces = [[0, 3, 2, 1], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7], [4, 5, 6, 7]]
    pts = [[l * (i - 1), l * (j - 1), z0 + alpha * l * l * (i - 1) * (j - 1)]
           for j in range(3) for i in range(3)]
    knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    net = {"degree_u": 2, "degree_v": 2, "knots_u": knots, "knots_v": knots, "points": pts, "weights": [1.0] * 9}
    solid = {
        "kind": "polyhedron",
        "vertices": verts,
        "faces": faces,
        "nets": [net],
        "face_nets": [{"face": 5, "net": 0, "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]}],
    }
    return adv.part(solid, tuple(float(v) for v in center)), 4.0 * l * l * z0


def make_hyperboloid_1sheet(a, b, c, h, center=(0.0, 0.0, 0.0)):
    psi_h = math.asinh(h / c)
    w_m = math.cosh(psi_h)
    r_h = w_m
    pts = [(r_h, -h), (1.0 / r_h, 0.0), (r_h, h)]
    solid = _build_revolution_quadric(pts, [1.0, w_m, 1.0], float(a), float(b))
    vol = math.pi * a * b * (2.0 * h + (2.0 * h ** 3) / (3.0 * c * c))
    return adv.part(solid, tuple(float(v) for v in center)), vol


def make_hyperboloid_2sheet(a, b, c, psi0, psi1, center=(0.0, 0.0, 0.0)):
    psi_m = 0.5 * (psi0 + psi1)
    delta = 0.5 * (psi1 - psi0)
    w_m = math.cosh(delta)
    r0, z0 = math.sinh(psi0), c * math.cosh(psi0)
    r1, z1 = math.sinh(psi1), c * math.cosh(psi1)
    rm, zm = math.sinh(psi_m) / w_m, c * math.cosh(psi_m) / w_m
    solid = _build_revolution_quadric([(r0, z0), (rm, zm), (r1, z1)], [1.0, w_m, 1.0], float(a), float(b))
    vol = math.pi * a * b * ((z1 ** 3 - z0 ** 3) / (3.0 * c * c) - (z1 - z0))
    return adv.part(solid, tuple(float(v) for v in center)), vol


def make_op(op_name, node_a, node_b, swapped=False):
    if op_name == "b_minus_a":
        return adv.op("subtract", node_b, node_a)
    if op_name == "a_minus_b":
        return adv.op("subtract", node_a, node_b)
    if swapped:
        return adv.op(op_name, node_b, node_a)
    return adv.op(op_name, node_a, node_b)


def combine_volumes(op_name, va, vb, vint):
    if op_name == "intersect":
        return float(vint)
    if op_name == "union":
        return float(va + vb - vint)
    if op_name == "a_minus_b":
        return float(va - vint)
    return float(vb - vint)


# --------------------------------------------------------------------------
# Exact 30-digit mpmath & 32-pt cosine Gauss-Legendre reference volumes


def _gl_cos_integral(fn, a, b):
    """Integrate fn(x) on [a, b] with cosine substitution canceling sqrt endpoint singularities."""
    if b <= a:
        return 0.0
    xs = a + (b - a) * COS_U
    vals = np.array([float(fn(float(x))) for x in xs], float)
    return float((b - a) * np.sum(vals * COS_DU))


def _gl_cos_split(fn, lo, hi, breaks):
    pts = sorted({float(lo), float(hi), *(float(b) for b in breaks if lo < b < hi)})
    return sum(_gl_cos_integral(fn, a, b) for a, b in zip(pts, pts[1:]))


def lens_area(r1, d, r2):
    """Area of intersection of discs of radii r1, r2 with center distance d."""
    if mp is not None:
        r1, d, r2 = mp.mpf(r1), mp.mpf(abs(d)), mp.mpf(r2)
        if r1 <= 0 or r2 <= 0 or d >= r1 + r2:
            return mp.mpf(0)
        if d <= abs(r1 - r2):
            return PI_MP * min(r1, r2) ** 2
        a1 = mp.acos((d * d + r1 * r1 - r2 * r2) / (2 * d * r1))
        a2 = mp.acos((d * d + r2 * r2 - r1 * r1) / (2 * d * r2))
        k = mp.sqrt((-d + r1 + r2) * (d + r1 - r2) * (d - r1 + r2) * (d + r1 + r2))
        return r1 * r1 * a1 + r2 * r2 * a2 - k / 2
    d = abs(float(d))
    if r1 <= 0.0 or r2 <= 0.0 or d >= r1 + r2:
        return 0.0
    if d <= abs(r1 - r2):
        return math.pi * min(r1, r2) ** 2
    a1 = math.acos(max(-1.0, min(1.0, (d * d + r1 * r1 - r2 * r2) / (2 * d * r1))))
    a2 = math.acos(max(-1.0, min(1.0, (d * d + r2 * r2 - r1 * r1) / (2 * d * r2))))
    k = math.sqrt(max(0.0, (-d + r1 + r2) * (d + r1 - r2) * (d - r1 + r2) * (d + r1 + r2)))
    return r1 * r1 * a1 + r2 * r2 * a2 - 0.5 * k


def disc_halfplane_area(r, d):
    """Area of {x^2 + y^2 <= r^2, x >= d}."""
    if mp is not None:
        r, d = mp.mpf(r), mp.mpf(d)
        if r <= 0 or d >= r:
            return mp.mpf(0)
        if d <= -r:
            return PI_MP * r * r
        return r * r * mp.acos(d / r) - d * mp.sqrt(r * r - d * d)
    if r <= 0.0 or d >= r:
        return 0.0
    if d <= -r:
        return math.pi * r * r
    return r * r * math.acos(d / r) - d * math.sqrt(max(0.0, r * r - d * d))


def rect_disc_area(x0, x1, y0, y1, r):
    """Area of [x0, x1] x [y0, y1] intersected with disc(0, r)."""
    if r <= 0.0 or x1 <= x0 or y1 <= y0:
        return 0.0
    a, b = max(x0, -r), min(x1, r)
    if b <= a:
        return 0.0

    def slice_len(x):
        s = math.sqrt(max(0.0, r * r - x * x))
        lo, hi = max(y0, -s), min(y1, s)
        return max(0.0, hi - lo)

    breaks = []
    for y_edge in (y0, y1):
        if abs(y_edge) < r:
            x_star = math.sqrt(r * r - y_edge * y_edge)
            breaks.extend((-x_star, x_star))
    return _gl_cos_split(slice_len, a, b, breaks)


def torus_vol(R, r):
    if mp is not None:
        return float(2 * PI_MP * PI_MP * mp.mpf(R) * mp.mpf(r) ** 2)
    return 2.0 * math.pi ** 2 * R * r * r


def torus_area(R, r):
    if mp is not None:
        return float(4 * PI_MP * PI_MP * mp.mpf(R) * mp.mpf(r))
    return 4.0 * math.pi ** 2 * R * r


def torus_axial_cut_ref(R, r, h):
    """Exact (V, A) of torus(R, r) intersected with z <= h."""
    if mp is not None:
        Rm, rm, hm = mp.mpf(R), mp.mpf(r), mp.mpf(h)
        if hm <= -rm:
            return 0.0, 0.0
        if hm >= rm:
            return torus_vol(R, r), torus_area(R, r)
        phi = mp.asin(hm / rm)
        v = 2 * PI_MP * Rm * (hm * mp.sqrt(rm * rm - hm * hm) + rm * rm * (phi + PI_MP / 2))
        a_curved = 4 * PI_MP * Rm * rm * (phi + PI_MP / 2)
        a_cap = 4 * PI_MP * Rm * mp.sqrt(rm * rm - hm * hm)
        return float(v), float(a_curved + a_cap)
    if h <= -r:
        return 0.0, 0.0
    if h >= r:
        return torus_vol(R, r), torus_area(R, r)
    phi = math.asin(h / r)
    v = 2.0 * math.pi * R * (h * math.sqrt(r * r - h * h) + r * r * (phi + 0.5 * math.pi))
    a_curved = 4.0 * math.pi * R * r * (phi + 0.5 * math.pi)
    a_cap = 4.0 * math.pi * R * math.sqrt(r * r - h * h)
    return v, a_curved + a_cap


def torus_vertical_cut_vol(R, r, d):
    """Exact volume of torus(R, r) intersected with x >= d."""
    if d >= R + r:
        return 0.0
    if d <= -(R + r):
        return torus_vol(R, r)
    if d == 0.0:
        return 0.5 * torus_vol(R, r)

    def slice_area(z):
        s = math.sqrt(max(0.0, r * r - z * z))
        return float(disc_halfplane_area(R + s, d) - disc_halfplane_area(max(0.0, R - s), d))

    breaks = []
    for rad_hit in (abs(d - R), abs(d + R)):
        if rad_hit < r:
            z_star = math.sqrt(r * r - rad_hit * rad_hit)
            breaks.extend((-z_star, z_star))
    return _gl_cos_split(slice_area, -r, r, breaks)


def torus_villarceau_exact_area(R, r):
    """Exact area of the half-torus cut by the bitangent plane through (0,0,0)."""
    if mp is not None:
        Rm, rm = mp.mpf(R), mp.mpf(r)
        a_v = 2 * (PI_MP * Rm * Rm - lens_area(Rm, 2 * rm, Rm))
        return float(2 * PI_MP * PI_MP * Rm * rm + a_v)
    a_v = 2.0 * (math.pi * R * R - lens_area(R, 2.0 * r, R))
    return 2.0 * math.pi ** 2 * R * r + a_v


def torus_villarceau_offset_vol(R, r, alpha, d):
    """Exact volume of torus(R, r) intersected with n . p <= d, n = (0, -sin(alpha), cos(alpha))."""
    if abs(d) == 0.0:
        return 0.5 * torus_vol(R, r)
    if abs(d) >= R + r:
        return torus_vol(R, r) if d > 0.0 else 0.0
    ca, sa = math.cos(alpha), math.sin(alpha)
    if abs(sa) < 1e-14:
        h = d / ca if ca > 0 else -d / ca
        v, _ = torus_axial_cut_ref(R, r, h)
        return v if ca > 0 else torus_vol(R, r) - v

    # At height z in [-r, r], n . p <= d <=> -sa * y + ca * z <= d.
    # For sa > 0, this is y >= (ca * z - d) / sa; for sa < 0, y <= (ca * z - d) / sa.
    def slice_area(z):
        s = math.sqrt(max(0.0, r * r - z * z))
        y_cut = (ca * z - d) / sa
        d_hp = y_cut if sa > 0.0 else -y_cut
        return float(disc_halfplane_area(R + s, d_hp) - disc_halfplane_area(max(0.0, R - s), d_hp))

    # Breakpoints where y_cut(z) == +-(R +- s(z)): solve ((ca*z - d)/sa)^2 = (R +- sqrt(r^2-z^2))^2
    # Also split at z=0 and z where y_cut = 0 (z = d * tan(alpha)).
    breaks = [0.0]
    if abs(d) < r:
        breaks.append(d * ca / sa if abs(d * ca / sa) < r else 0.0)
    # Roots where ((ca*z - d)/sa) == sgn*(R + sigma*sqrt(r^2-z^2)) found via 16 sub-intervals
    # or exact quadratic in z: (y_cut - sgn*R)^2 = r^2 - z^2 => (1/sa^2) z^2 - 2*(d*ca/sa^2 + sgn*R*ca/sa)*z + ...
    t_a = ca / sa
    for sgn in (-1.0, 1.0):
        # Solve (t_a * z - d/sa - sgn * R)^2 + z^2 = r^2
        # => (1 + t_a^2) z^2 - 2 * t_a * (d/sa + sgn*R) z + (d/sa + sgn*R)^2 - r^2 = 0
        c_off = d / sa + sgn * R
        qa = 1.0 + t_a * t_a
        qb = -2.0 * t_a * c_off
        qc = c_off * c_off - r * r
        disc = qb * qb - 4.0 * qa * qc
        if disc >= 0.0:
            sd = math.sqrt(disc)
            for z_r in ((-qb - sd) / (2.0 * qa), (-qb + sd) / (2.0 * qa)):
                if -r < z_r < r:
                    breaks.append(z_r)
    return _gl_cos_split(slice_area, -r, r, breaks)


def torus_coaxial_cyl_vol(R, r, rc):
    """Exact closed-form volume of torus(R, r) intersected with rho <= rc."""
    if rc <= R - r:
        return 0.0
    if rc >= R + r:
        return torus_vol(R, r)
    if mp is not None:
        Rm, rm, rcm = mp.mpf(R), mp.mpf(r), mp.mpf(rc)
        x1 = min(rm, max(-rm, rcm - Rm))
        phi = mp.asin(x1 / rm)
        term1 = 2 * PI_MP * Rm * rm * rm * (phi + mp.sin(phi) * mp.cos(phi) + PI_MP / 2)
        term2 = (4 * PI_MP / 3) * (rm * rm - x1 * x1) ** mp.mpf("1.5")
        return float(term1 - term2)
    x1 = min(r, max(-r, rc - R))
    phi = math.asin(x1 / r)
    return 2.0 * math.pi * R * r * r * (phi + math.sin(phi) * math.cos(phi) + 0.5 * math.pi) - (4.0 * math.pi / 3.0) * (r * r - x1 * x1) ** 1.5


def torus_parallel_cyl_vol(R, r, dx, rc, z_lo, z_hi):
    """Exact slice volume of torus(R, r) intersected with cylinder((dx, 0), rc, [z_lo, z_hi])."""
    a, b = max(-r, z_lo), min(r, z_hi)
    if b <= a:
        return 0.0

    def slice_area(z):
        s = math.sqrt(max(0.0, r * r - z * z))
        return float(lens_area(R + s, dx, rc) - lens_area(max(0.0, R - s), dx, rc))

    breaks = []
    for crit in (abs(dx - rc) - R, abs(dx + rc) - R, R - abs(dx - rc), R - abs(dx + rc)):
        if abs(crit) < r:
            z_star = math.sqrt(r * r - crit * crit)
            breaks.extend((-z_star, z_star))
    return _gl_cos_split(slice_area, a, b, breaks)


def torus_perp_cyl_vol(R, r, rc, y0, z0, x_lo, x_hi):
    """Exact slice volume of torus(R, r) intersected with X-axis cylinder centered at (y=y0, z=z0)."""
    a = max(-r, z0 - rc)
    b = min(r, z0 + rc)
    if b <= a:
        return 0.0

    def slice_area(z):
        s = math.sqrt(max(0.0, r * r - z * z))
        hy = math.sqrt(max(0.0, rc * rc - (z - z0) ** 2))
        if hy <= 0.0:
            return 0.0
        a_out = rect_disc_area(x_lo, x_hi, y0 - hy, y0 + hy, R + s)
        a_in = rect_disc_area(x_lo, x_hi, y0 - hy, y0 + hy, max(0.0, R - s))
        return max(0.0, a_out - a_in)

    return _gl_cos_split(slice_area, a, b, [z0])


def torus_sphere_vol(R, r, xs, ys, zs, rs):
    """Exact slice volume of torus(R, r) intersected with sphere((xs, ys, zs), rs)."""
    d_xy = math.hypot(xs, ys)
    a = max(-r, zs - rs)
    b = min(r, zs + rs)
    if b <= a:
        return 0.0

    def slice_area(z):
        s = math.sqrt(max(0.0, r * r - z * z))
        rc = math.sqrt(max(0.0, rs * rs - (z - zs) ** 2))
        if rc <= 0.0:
            return 0.0
        return float(lens_area(R + s, d_xy, rc) - lens_area(max(0.0, R - s), d_xy, rc))

    return _gl_cos_split(slice_area, a, b, [zs, 0.0])


def torus_coaxial_torus_vol(R1, r1, z1, R2, r2, z2):
    """Exact slice volume of two Z-coaxial tori."""
    a = max(z1 - r1, z2 - r2)
    b = min(z1 + r1, z2 + r2)
    if b <= a:
        return 0.0

    def slice_area(z):
        s1 = math.sqrt(max(0.0, r1 * r1 - (z - z1) ** 2))
        s2 = math.sqrt(max(0.0, r2 * r2 - (z - z2) ** 2))
        r_lo = max(max(0.0, R1 - s1), max(0.0, R2 - s2))
        r_hi = min(R1 + s1, R2 + s2)
        if r_hi <= r_lo:
            return 0.0
        return math.pi * (r_hi * r_hi - r_lo * r_lo)

    return _gl_cos_split(slice_area, a, b, [z1, z2, 0.5 * (z1 + z2)])


def hp_saddle_plane_cut_vol(half_l, z0, alpha, h):
    """Exact volume of saddle block 0 <= z <= z0 + alpha*x*y intersected with 0 <= z <= h."""
    l = half_l
    if h <= 0.0:
        return 0.0
    if h >= z0 + abs(alpha) * l * l:
        return 4.0 * l * l * z0

    def row_int(x):
        # Integral over y in [-L, L] of min(h, z0 + alpha*x*y)
        k = alpha * x
        if abs(k) <= 1e-15:
            return 2.0 * l * min(h, z0)
        y_crit = (h - z0) / k
        if y_crit <= -l:
            return 2.0 * l * h if k > 0 else 2.0 * l * z0
        if y_crit >= l:
            return 2.0 * l * z0 if k > 0 else 2.0 * l * h
        if k > 0:
            # [-L, y_crit]: z0 + k*y; [y_crit, L]: h
            a1 = z0 * (y_crit + l) + 0.5 * k * (y_crit * y_crit - l * l)
            a2 = h * (l - y_crit)
            return a1 + a2
        # k < 0: [-L, y_crit]: h; [y_crit, L]: z0 + k*y
        a1 = h * (y_crit + l)
        a2 = z0 * (l - y_crit) + 0.5 * k * (l * l - y_crit * y_crit)
        return a1 + a2

    breaks = [0.0]
    if abs(alpha) > 1e-15:
        x_c = abs(h - z0) / (abs(alpha) * l)
        if x_c < l:
            breaks.extend((-x_c, x_c))
    return _gl_cos_split(row_int, -l, l, breaks)


def h1_plane_cut_vol(a, b, c, h, d):
    """Exact volume of 1-sheet hyperboloid frustum (|z|<=h) intersected with x >= d."""
    r_max = a * math.sqrt(1.0 + (h / c) ** 2)
    if d >= r_max:
        return 0.0
    if d <= -r_max:
        return math.pi * a * b * (2.0 * h + (2.0 * h ** 3) / (3.0 * c * c))

    def slice_area(z):
        scale = math.sqrt(1.0 + (z / c) ** 2)
        rx, ry = a * scale, b * scale
        if d >= rx:
            return 0.0
        if d <= -rx:
            return math.pi * rx * ry
        return rx * ry * (math.acos(d / rx) - (d / rx) * math.sqrt(max(0.0, 1.0 - (d / rx) ** 2)))

    breaks = [0.0]
    if abs(d) > a:
        z_star = c * math.sqrt((d / a) ** 2 - 1.0)
        if z_star < h:
            breaks.extend((-z_star, z_star))
    return _gl_cos_split(slice_area, -h, h, breaks)


def coaxial_sphere_paraboloid_vol(r_s, z_s, a, h, r0):
    """Exact slice volume of Sphere((0,0,z_s), r_s) cap EllipticParaboloid(a, a, h, r0)."""
    z_top = h * (1.0 - r0 * r0)
    lo = max(0.0, z_s - r_s)
    hi = min(z_top, z_s + r_s)
    if hi <= lo:
        return 0.0

    def slice_area(z):
        rs2 = max(0.0, r_s * r_s - (z - z_s) ** 2)
        rp2 = max(0.0, a * a * (1.0 - z / h))
        return math.pi * min(rs2, rp2)

    # Intersection: r_s^2 - (z - z_s)^2 = a^2 (1 - z/h) => z^2 - (2*z_s + a^2/h) z + z_s^2 + a^2 - r_s^2 = 0
    b_coef = -(2.0 * z_s + a * a / h)
    c_coef = z_s * z_s + a * a - r_s * r_s
    disc = b_coef * b_coef - 4.0 * c_coef
    breaks = [z_s]
    if disc >= 0.0:
        sd = math.sqrt(disc)
        breaks.extend([0.5 * (-b_coef - sd), 0.5 * (-b_coef + sd)])
    return _gl_cos_split(slice_area, lo, hi, breaks)


# --------------------------------------------------------------------------
# Case builders & sub_band classification


def _rigid_dict(tree, exact):
    out = {"id": tree}
    names = ("far", "rot", "far_rot") if exact else ("far_rot",)
    for n in names:
        out[n] = adv.TRANSFORMS[n](tree)
    return out


def _exact_at_mirror(span, coord_mag):
    return max(1e-9 * span, 4.0 * sys.float_info.epsilon * coord_mag)


def _add_pair(cases, catalogue, family, variant, delta, node_a, node_b, va, vb, vint,
              area_fn, feature_size, span, exact_transforms=False, ops=OPS):
    for op_name in ops:
        swap_opts = (False, True) if op_name in ("union", "intersect") else (False,)
        for swapped in swap_opts:
            tree = make_op(op_name, node_a, node_b, swapped=swapped)
            ref = combine_volumes(op_name, va, vb, vint) if vint is not None else None
            ref_area = area_fn(op_name) if area_fn is not None else None
            t_map = _rigid_dict(tree, exact_transforms and not swapped)
            if swapped:
                # Swapped checks commutativity at id + far_rot
                t_map = {"id": tree, "far_rot": adv.TRANSFORMS["far_rot"](tree)}
            for tname, t_tree in t_map.items():
                coord_mag = span + (float(np.abs(adv.FAR).max()) if tname.startswith("far") else 0.0)
                stratum = (
                    "sub_band"
                    if feature_size is not None and 0.0 < feature_size < _exact_at_mirror(span, coord_mag)
                    else "resolved"
                )
                swap_tag = ".swap" if swapped else ""
                cid = f"{family}/{variant}.{op_name}{swap_tag}/d{delta:g}/{tname}"
                cases.append({
                    "id": cid,
                    "catalogue": catalogue,
                    "family": family,
                    "variant": f"{variant}.{op_name}{swap_tag}",
                    "op": op_name,
                    "delta": delta,
                    "transform": tname,
                    "ref": ref,
                    "ref_area": ref_area,
                    "char_vol": max(abs(va or 0.0), abs(vb or 0.0), 1.0),
                    "stratum": stratum,
                    "tree": t_tree,
                })


def build_cases(families, quick):
    cases = []
    deltas = DELTAS_QUICK if quick else DELTAS_FULL
    ops_run = ("intersect", "a_minus_b") if quick else OPS

    # ---- Catalogue 1: Quadric pairs by signature type ----
    if "q_smooth_quartic" in families:
        # 1. Sphere vs Cylinder (1-loop and 2-loop)
        for dx, tag in ((6.0, "1loop"), (2.0, "2loop")):
            a = make_sphere(10.0)
            b = make_cyl(5.0 if dx == 2.0 else 6.0, 26.0, (dx, 0.0, 0.0))
            _add_pair(cases, "quadrics", "q_smooth_quartic", f"sphere_cyl_{tag}", 0.0,
                      a, b, 4.0 / 3.0 * math.pi * 1000.0, math.pi * (25.0 if dx == 2.0 else 36.0) * 26.0,
                      None, None, None, 26.0, exact_transforms=True, ops=ops_run)

        # 2. Sphere vs Ellipsoid (1-loop & 2-loop)
        for dx, tag in ((4.0, "1loop"), (0.0, "2loop")):
            a = make_sphere(6.0)
            b = make_ellipsoid(9.0, 6.0, 4.0, (dx, 0.0, 0.0))
            _add_pair(cases, "quadrics", "q_smooth_quartic", f"sphere_ellipsoid_{tag}", 0.0,
                      a, b, 4.0 / 3.0 * math.pi * 216.0, 4.0 / 3.0 * math.pi * 216.0,
                      None, None, None, 18.0, exact_transforms=not quick, ops=ops_run)

        # 3. Ellipsoid vs Ellipsoid (tilted)
        a = make_ellipsoid(8.0, 5.0, 3.5)
        b = make_ellipsoid(7.0, 4.5, 3.0, (2.0, 1.0, 0.0), axis=(0.3, 0.2, 1.0))
        _add_pair(cases, "quadrics", "q_smooth_quartic", "ellipsoid_ellipsoid", 0.0,
                  a, b, 4.0 / 3.0 * math.pi * 140.0, 4.0 / 3.0 * math.pi * 94.5,
                  None, None, None, 16.0, exact_transforms=False, ops=ops_run)

        # 4. Cone vs Cylinder (orthogonal)
        a = make_cone(6.0, 2.0, 12.0)
        b = make_cyl(3.5, 16.0, (1.0, 0.0, 0.0), axis=(1.0, 0.0, 0.0))
        va = math.pi * 12.0 / 3.0 * (36.0 + 12.0 + 4.0)
        _add_pair(cases, "quadrics", "q_smooth_quartic", "cone_cyl", 0.0,
                  a, b, va, math.pi * 12.25 * 16.0, None, None, None, 16.0, ops=ops_run)

        # 5. Elliptic Paraboloid vs Sphere (away from flat top cap)
        ep, va = make_elliptic_paraboloid(6.0, 4.5, 8.0, r0=0.15)
        sp = make_sphere(3.5, (2.5, 0.0, 2.5))
        _add_pair(cases, "quadrics", "q_smooth_quartic", "paraboloid_sphere", 0.0,
                  ep, sp, va, 4.0 / 3.0 * math.pi * 3.5 ** 3, None, None, None, 12.0, ops=ops_run)

        # 6. 1-Sheet Hyperboloid vs Cylinder
        h1, va = make_hyperboloid_1sheet(4.0, 3.0, 5.0, 6.0)
        cy = make_cyl(3.0, 16.0, (1.5, 0.0, 0.0), axis=(1.0, 0.0, 0.0))
        _add_pair(cases, "quadrics", "q_smooth_quartic", "hyperboloid1_cyl", 0.0,
                  h1, cy, va, math.pi * 9.0 * 16.0, None, None, None, 16.0, ops=ops_run)

        # 7. 2-Sheet Hyperboloid vs Cylinder
        h2, va = make_hyperboloid_2sheet(4.0, 3.0, 3.0, 0.2, 1.2)
        cy2 = make_cyl(3.0, 14.0, (0.5, 0.0, 4.5), axis=(1.0, 0.0, 0.0))
        _add_pair(cases, "quadrics", "q_smooth_quartic", "hyperboloid2_cyl", 0.0,
                  h2, cy2, va, math.pi * 9.0 * 14.0, None, None, None, 14.0, ops=ops_run)

    if "q_nodal_cuspidal" in families:
        sub_deltas = deltas[:5] if quick else deltas
        for d in sub_deltas:
            feat = abs(d) if d != 0.0 else None
            # Sphere-Cylinder internal nodal & external tangency
            for d0, tag in ((6.0, "sphere_cyl_int_tan"), (12.0, "sphere_cyl_ext_tan")):
                rs = 10.0 if d0 == 6.0 else 8.0
                a = make_sphere(rs)
                b = make_cyl(4.0, 24.0, (d0 + d, 0.0, 0.0))
                _add_pair(cases, "quadrics", "q_nodal_cuspidal", tag, d,
                          a, b, 4.0 / 3.0 * math.pi * rs ** 3, math.pi * 16.0 * 24.0,
                          0.0 if (d0 == 12.0 and d >= 0.0) else None, None, feat, 24.0,
                          exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

            # Ellipsoid-Sphere A2 cuspidal osculation (Rs = b^2/a = 36/8 = 4.5) & nodal (Rs = 3.0)
            for rs, tag in ((4.5, "ellipsoid_sphere_cusp"), (3.0, "ellipsoid_sphere_nodal")):
                a = make_ellipsoid(8.0, 6.0, 4.0)
                b = make_sphere(rs, (8.0 - rs + d, 0.0, 0.0))
                _add_pair(cases, "quadrics", "q_nodal_cuspidal", tag, d,
                          a, b, 4.0 / 3.0 * math.pi * 192.0, 4.0 / 3.0 * math.pi * rs ** 3,
                          None, None, feat, 16.0, exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

            # Cone-Sphere Viviani / nodal tangency
            cn = make_cone(8.0, 0.0, 12.0)
            # Wall slant at z=0: radius 4.0, normal (12, 0, 8) / sqrt(208)
            nx, nz = 12.0 / math.sqrt(208.0), 8.0 / math.sqrt(208.0)
            rs_v = 3.0
            sp = make_sphere(rs_v, (4.0 + (rs_v + d) * nx, 0.0, (rs_v + d) * nz))
            _add_pair(cases, "quadrics", "q_nodal_cuspidal", "cone_sphere_viviani", d,
                      cn, sp, math.pi * 64.0 * 12.0 / 3.0, 4.0 / 3.0 * math.pi * 27.0,
                      0.0 if d >= 0.0 else None, None, feat, 16.0, ops=("intersect", "a_minus_b"))

            # Cone-Cone intersecting axes
            c1 = make_cone(6.0, 0.0, 10.0)
            c2 = make_cone(5.0, 0.0, 10.0, (d, 0.0, 0.0), axis=(1.0, 0.0, 0.0))
            _add_pair(cases, "quadrics", "q_nodal_cuspidal", "cone_cone_intersect", d,
                      c1, c2, math.pi * 36.0 * 10.0 / 3.0, math.pi * 25.0 * 10.0 / 3.0,
                      None, None, feat, 12.0, ops=("intersect",))

    if "q_reducible_conics" in families:
        sub_deltas = deltas[:5] if quick else deltas
        for d in sub_deltas:
            feat = abs(d) if d != 0.0 else None
            # 1. Steinmetz equal-radius cylinders (exact 16*r^3/3 at d=0)
            r1, r2 = 6.0, 6.0 + d
            c1, c2 = make_cyl(r1, 24.0), make_cyl(r2, 24.0, axis=(0.0, 1.0, 0.0))
            vint = (16.0 * r1 ** 3 / 3.0) if d == 0.0 else None
            _add_pair(cases, "quadrics", "q_reducible_conics", "steinmetz_cyls", d,
                      c1, c2, math.pi * r1 * r1 * 24.0, math.pi * r2 * r2 * 24.0,
                      vint, None, feat, 24.0, exact_transforms=(d == 0.0), ops=ops_run)

            # 2. Coaxial cones meeting along circle, tilted by d rad
            cn1 = make_cone(6.0, 2.0, 10.0)
            cn2 = make_cone(2.0, 6.0, 10.0, axis=(math.sin(d), 0.0, math.cos(d)))
            va = math.pi * 10.0 / 3.0 * (36.0 + 12.0 + 4.0)
            vint_cn = 2.0 * math.pi * 5.0 / 3.0 * (16.0 + 8.0 + 4.0) if d == 0.0 else None
            _add_pair(cases, "quadrics", "q_reducible_conics", "cone_cone_coaxial", d,
                      cn1, cn2, va, va, vint_cn, None, (abs(d) * 5.0 if d != 0.0 else None), 12.0,
                      ops=("intersect", "union"))

            # 3. Symmetric Ellipsoids (8,6,4) vs (6,8,4) shifted along z by d
            e1, e2 = make_ellipsoid(8.0, 6.0, 4.0), make_ellipsoid(6.0, 8.0, 4.0, (0.0, 0.0, d))
            ve = 4.0 / 3.0 * math.pi * 192.0
            _add_pair(cases, "quadrics", "q_reducible_conics", "ellipsoid_ellipsoid_sym", d,
                      e1, e2, ve, ve, None, None, feat, 16.0, ops=("intersect",))

            # 4. Coaxial Sphere + Elliptic Paraboloid (exact circle at d=0)
            ep, vep = make_elliptic_paraboloid(6.0, 6.0, 8.0, r0=0.15)
            sp = make_sphere(5.0, (d, 0.0, 2.0))
            vint_sp = coaxial_sphere_paraboloid_vol(5.0, 2.0, 6.0, 8.0, 0.15) if d == 0.0 else None
            _add_pair(cases, "quadrics", "q_reducible_conics", "sphere_paraboloid_coaxial", d,
                      ep, sp, vep, 4.0 / 3.0 * math.pi * 125.0, vint_sp, None, feat, 12.0,
                      exact_transforms=(d == 0.0), ops=ops_run)

    if "q_saddle_hyperboloid" in families:
        sub_deltas = deltas[:5] if quick else deltas
        for d in sub_deltas:
            feat = abs(d) if d != 0.0 else None
            # 1. Hyperbolic paraboloid saddle vs horizontal half-space z <= 6 + d
            hp, vhp = make_hp_saddle(5.0, 6.0, 0.15)
            hcut = 6.0 + d
            hbox = make_box(20.0, 20.0, 20.0, (0.0, 0.0, hcut - 10.0))
            vint = hp_saddle_plane_cut_vol(5.0, 6.0, 0.15, hcut)
            _add_pair(cases, "quadrics", "q_saddle_hyperboloid", "hp_saddle_plane", d,
                      hp, hbox, vhp, 8000.0, vint, None, feat, 20.0,
                      exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

            # 2. 1-sheet hyperboloid vs plane x >= 4 + d (d=0 is bitangent ruling pair!)
            h1, vh1 = make_hyperboloid_1sheet(4.0, 4.0, 5.0, 6.0)
            xcut = 4.0 + d
            pbox = make_box(20.0, 20.0, 20.0, (xcut + 10.0, 0.0, 0.0))
            vint_h1 = h1_plane_cut_vol(4.0, 4.0, 5.0, 6.0, xcut)
            _add_pair(cases, "quadrics", "q_saddle_hyperboloid", "h1_tangent_plane", d,
                      h1, pbox, vh1, 8000.0, vint_h1, None, feat, 20.0,
                      exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

        # Saddle vs Cylinder & Sphere + H1 vs Cylinder (representative)
        hp, vhp = make_hp_saddle(5.0, 6.0, 0.15)
        cy = make_cyl(3.0, 16.0, (0.0, 0.0, 4.0))
        _add_pair(cases, "quadrics", "q_saddle_hyperboloid", "hp_saddle_cyl", 0.0,
                  hp, cy, vhp, math.pi * 9.0 * 16.0, None, None, None, 16.0, ops=ops_run)
        sp = make_sphere(4.0, (0.0, 0.0, 6.0))
        _add_pair(cases, "quadrics", "q_saddle_hyperboloid", "hp_saddle_sphere", 0.0,
                  hp, sp, vhp, 4.0 / 3.0 * math.pi * 64.0, None, None, None, 12.0, ops=ops_run)
        h1, vh1 = make_hyperboloid_1sheet(4.0, 4.0, 5.0, 6.0)
        cy_h = make_cyl(3.0, 16.0, (4.0, 0.0, 0.0))
        _add_pair(cases, "quadrics", "q_saddle_hyperboloid", "h1_cyl", 0.0,
                  h1, cy_h, vh1, math.pi * 9.0 * 16.0, None, None, None, 16.0, ops=ops_run)

    # ---- Catalogue 2: Torus & Plane / Cylinder / Sphere / Torus ----
    R, r = 10.0, 3.0
    vt = torus_vol(R, r)
    tor = make_torus(R, r)

    if "torus_plane_axial" in families:
        # Equatorial h=0 + crown h=r+delta + bottom h=-r+delta
        hs = [(0.0, 0.0, "eq")] + [(h0, d, tag) for h0, tag in ((r, "crown"), (-r, "bot")) for d in deltas]
        for h0, d, tag in hs:
            h = h0 + d
            hbox = make_box(40.0, 40.0, 20.0, (0.0, 0.0, h - 10.0))
            vint, aint = torus_axial_cut_ref(R, r, h)
            area_fn = (lambda op, a_i=aint: a_i if op == "intersect" else None) if vint > 0.0 else None
            _add_pair(cases, "torus", "torus_plane_axial", tag, d,
                      tor, hbox, vt, 32000.0, vint, area_fn, abs(d) if d else None, 40.0,
                      exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

    if "torus_plane_vertical" in families:
        ds = [(0.0, 0.0, "meridian")] + [
            (d0, d, tag) for d0, tag in ((R - r, "gorge_hippopede"), (R + r, "outer_tan")) for d in deltas
        ]
        for d0, d, tag in ds:
            x_cut = d0 + d
            vbox = make_box(40.0, 40.0, 20.0, (x_cut + 20.0, 0.0, 0.0))
            vint = torus_vertical_cut_vol(R, r, x_cut)
            area_fn = (
                (lambda op: (0.5 * torus_area(R, r) + 2.0 * math.pi * r * r) if op in ("intersect", "a_minus_b") else None)
                if d0 == 0.0 and d == 0.0 else None
            )
            _add_pair(cases, "torus", "torus_plane_vertical", tag, d,
                      tor, vbox, vt, 32000.0, vint, area_fn, abs(d) if d else None, 40.0,
                      exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

    if "torus_villarceau" in families:
        alpha0 = math.asin(r / R)
        # Angular perturbations around exact bitangent plane (alpha0 + delta_alpha)
        ang_deltas = [0.0, 1e-9, -1e-9, 1e-6, -1e-6, 1e-4, -1e-4, 1e-2, -1e-2]
        if quick:
            ang_deltas = [0.0, 1e-9, 1e-4, -1e-4]
        for da in ang_deltas:
            alpha = alpha0 + da
            n_vec = (0.0, -math.sin(alpha), math.cos(alpha))
            # Half-space box: top face passes through (0,0,0) with outward normal n_vec
            half_t = 20.0
            center = tuple(-half_t * c for c in n_vec)
            pbox = make_box(50.0, 50.0, 2.0 * half_t, center=center, axis=n_vec)
            vint = 0.5 * vt
            area_fn = (
                (lambda op: torus_villarceau_exact_area(R, r) if op in ("intersect", "a_minus_b") else None)
                if da == 0.0 else None
            )
            feat = abs(da) * R if da != 0.0 else None
            _add_pair(cases, "torus", "torus_villarceau", "bitangent_angle", da,
                      tor, pbox, vt, 50.0 * 50.0 * 40.0, vint, area_fn, feat, 50.0,
                      exact_transforms=(da == 0.0), ops=("intersect", "a_minus_b"))

        # Normal offset perturbations off exact bitangent plane
        for dd in (1e-6, -1e-6, 1e-2, -1e-2):
            n_vec = (0.0, -math.sin(alpha0), math.cos(alpha0))
            half_t = 20.0
            center = tuple((dd - half_t) * c for c in n_vec)
            pbox = make_box(50.0, 50.0, 2.0 * half_t, center=center, axis=n_vec)
            vint = torus_villarceau_offset_vol(R, r, alpha0, dd)
            _add_pair(cases, "torus", "torus_villarceau", "bitangent_offset", dd,
                      tor, pbox, vt, 50.0 * 50.0 * 40.0, vint, None, abs(dd), 50.0,
                      exact_transforms=False, ops=("intersect",))

    if "torus_cylinder" in families:
        sub_deltas = deltas[:5] if quick else deltas
        for rc0, tag in ((R - r, "coax_gorge"), (R, "coax_mid"), (R + r, "coax_outer")):
            for d in sub_deltas:
                rc = rc0 + d
                cyl = make_cyl(rc, 20.0)
                vint = torus_coaxial_cyl_vol(R, r, rc)
                _add_pair(cases, "torus", "torus_cylinder", tag, d,
                          tor, cyl, vt, math.pi * rc * rc * 20.0, vint, None, abs(d) if d else None, 26.0,
                          exact_transforms=(d == 0.0), ops=ops_run)

        rc_off = 4.0
        for dx0, tag in ((R - r - rc_off, "off_gorge_ext"), (R - r + rc_off, "off_gorge_int"),
                         (R + r - rc_off, "off_outer_int"), (R + r + rc_off, "off_outer_ext")):
            for d in sub_deltas:
                dx = dx0 + d
                cyl = make_cyl(rc_off, 20.0, (dx, 0.0, 0.0))
                vint = torus_parallel_cyl_vol(R, r, dx, rc_off, -10.0, 10.0)
                _add_pair(cases, "torus", "torus_cylinder", tag, d,
                          tor, cyl, vt, math.pi * rc_off ** 2 * 20.0, vint, None, abs(d) if d else None, 26.0,
                          exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

        rc_p = 2.5
        for z0, tag in ((0.0, "perp_center"), (r + rc_p, "perp_crown")):
            for d in (0.0, 1e-6, -1e-6) if quick else sub_deltas[:7]:
                if z0 == 0.0 and d != 0.0:
                    continue
                cyl = make_cyl(rc_p, 36.0, (0.0, 0.0, z0 + d), axis=(1.0, 0.0, 0.0))
                vint = torus_perp_cyl_vol(R, r, rc_p, 0.0, z0 + d, -18.0, 18.0)
                _add_pair(cases, "torus", "torus_cylinder", tag, d,
                          tor, cyl, vt, math.pi * rc_p ** 2 * 36.0, vint, None, abs(d) if d else None, 36.0,
                          exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

    if "torus_sphere" in families:
        sub_deltas = deltas[:5] if quick else deltas
        for rs0, tag in ((R - r, "conc_gorge"), (math.sqrt(R * R - r * r), "conc_tan"), (R, "conc_mid"), (R + r, "conc_outer")):
            for d in sub_deltas:
                rs = rs0 + d
                sp = make_sphere(rs)
                vint = torus_sphere_vol(R, r, 0.0, 0.0, 0.0, rs)
                _add_pair(cases, "torus", "torus_sphere", tag, d,
                          tor, sp, vt, 4.0 / 3.0 * math.pi * rs ** 3, vint, None, abs(d) if d else None, 26.0,
                          exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

        rs_off = 4.0
        for (x0, z0, sgn, tag) in ((R + r + rs_off, 0.0, -1.0, "tan_equator"),
                                   (R - r - rs_off, 0.0, 1.0, "tan_gorge"),
                                   (R, r + rs_off, -1.0, "tan_crown")):
            for d in sub_deltas:
                cx, cz = (x0 + sgn * d if z0 == 0.0 else x0), (z0 + sgn * d if z0 != 0.0 else 0.0)
                sp = make_sphere(rs_off, (cx, 0.0, cz))
                vint = torus_sphere_vol(R, r, cx, 0.0, cz, rs_off)
                _add_pair(cases, "torus", "torus_sphere", tag, d,
                          tor, sp, vt, 4.0 / 3.0 * math.pi * rs_off ** 3, vint, None, abs(d) if d else None, 26.0,
                          exact_transforms=(d == 0.0), ops=("intersect", "a_minus_b"))

    if "torus_torus" in families:
        sub_deltas = deltas[:5] if quick else deltas
        for d in sub_deltas:
            # Coaxial shifted kissing at z0 = 2*r = 6
            t2 = make_torus(R, r, (0.0, 0.0, 2.0 * r - d))
            vint = torus_coaxial_torus_vol(R, r, 0.0, R, r, 2.0 * r - d)
            _add_pair(cases, "torus", "torus_torus", "coax_kiss", d,
                      tor, t2, vt, vt, vint, None, abs(d) if d else None, 26.0,
                      exact_transforms=(d == 0.0), ops=("intersect", "union"))

            # Coaxial unequal kissing along a circle at z0 = 3
            R2, r2 = 6.0, 2.0
            vt2 = torus_vol(R2, r2)
            t2u = make_torus(R2, r2, (0.0, 0.0, 3.0 - d))
            vint_u = torus_coaxial_torus_vol(R, r, 0.0, R2, r2, 3.0 - d)
            _add_pair(cases, "torus", "torus_torus", "coax_unequal", d,
                      tor, t2u, vt, vt2, vint_u, None, abs(d) if d else None, 26.0,
                      exact_transforms=(d == 0.0), ops=("intersect", "union"))

        # Orthogonal Hopf-style linked tori: separate (dx=10, vint=0) and kissing/overlapping (dx=14+d)
        t_link = make_torus(10.0, 3.0, (10.0, 0.0, 0.0), axis=(0.0, 1.0, 0.0))
        _add_pair(cases, "torus", "torus_torus", "hopf_linked_sep", 0.0,
                  tor, t_link, vt, vt, 0.0, None, None, 26.0, exact_transforms=True, ops=("intersect", "union"))
        for d in (0.0, 1e-6, -1e-6, 0.5):
            t_kiss = make_torus(10.0, 3.0, (14.0 + d, 0.0, 0.0), axis=(0.0, 1.0, 0.0))
            vint_l = 0.0 if d <= 0.0 else None
            _add_pair(cases, "torus", "torus_torus", "hopf_gorge_kiss", d,
                      tor, t_kiss, vt, vt, vint_l, None, abs(d) if d else None, 26.0,
                      exact_transforms=(d in (0.0, 0.5)), ops=("intersect", "union"))

    return cases


# --------------------------------------------------------------------------
# Judge & Summary (matching curved.py / cylinders.py conventions)


def judge(cases, results):
    from collections import defaultdict
    by_group = defaultdict(dict)
    for c in cases:
        by_group[(c["family"], c["variant"], c["delta"])][c["transform"]] = c
    mc_cache = {}
    verdicts = []
    for key, group in by_group.items():
        base = group.get("id")
        base_r = results.get(base["id"]) if base else None
        ref = base["ref"] if base else None
        ref_kind = "closed_form"
        if ref is None and base and base_r and base_r.get("ok"):
            if key not in mc_cache:
                mc_cache[key] = adv.oracle_volume(base["tree"])
            ref, sigma = mc_cache[key]
            ref_kind = ("oracle", sigma)

        for tname, c in group.items():
            r = results.get(c["id"], {"ok": False, "refusal": "no result"})
            char_vol = c["char_vol"]
            v = {
                "id": c["id"],
                "catalogue": c["catalogue"],
                "family": c["family"],
                "variant": c["variant"],
                "op": c["op"],
                "transform": tname,
                "delta": c["delta"],
                "stratum": c["stratum"],
                "ok": r.get("ok"),
                "seconds": r.get("seconds"),
            }
            fails = []
            if not r.get("ok"):
                kind = adv.refusal_kind(r.get("refusal", ""))
                v["refusal"] = kind
                if c["ref"] is not None and abs(c["ref"]) <= 1e-9 * char_vol:
                    fails.append(("empty_refused", kind))
                elif tname != "id" and base_r and base_r.get("ok"):
                    fails.append(("refusal_not_invariant", kind))
                elif tname == "id":
                    fails.append(("refused", kind))
            else:
                vol = float(r["volume"])
                v["volume"] = vol
                if ref_kind == "closed_form" and ref is not None:
                    if abs(ref) <= 1e-12 * char_vol:
                        if abs(vol) > 1e-6 * char_vol:
                            fails.append(("wrong_volume", f"expected empty, got {vol:.3e}"))
                    else:
                        if vol < -1e-9 * char_vol:
                            fails.append(("negative_volume", f"got {vol:.6g}, ref {ref:.6g}"))
                        rel = abs(vol - ref) / abs(ref)
                        v["ref_rel"] = rel
                        if rel > 1e-6:
                            fails.append(("wrong_volume", f"rel {rel:.1e} (got {vol:.6g}, ref {ref:.6g})"))
                elif isinstance(ref_kind, tuple):
                    sigma = ref_kind[1]
                    z = (vol - ref) / max(sigma, 1e-12)
                    v["oracle_z"] = z
                    if abs(z) > 4.0 and abs(vol - ref) > 1e-6 * max(abs(ref), char_vol):
                        fails.append(("oracle_mismatch", f"z {z:+.1f}"))

                if c["ref_area"] and r.get("area") is not None:
                    rel_a = abs(float(r["area"]) - c["ref_area"]) / c["ref_area"]
                    v["area_rel"] = rel_a
                    if rel_a > 5e-2:
                        fails.append(("gross_area", f"rel {rel_a:.1e}"))

                if tname != "id" and base_r and base_r.get("ok"):
                    bvol = float(base_r["volume"])
                    denom = max(abs(bvol), 1e-9 * char_vol)
                    rel_inv = abs(vol - bvol) / denom
                    v["invariance_rel"] = rel_inv
                    if rel_inv > 1e-7:
                        fails.append(("not_invariant", f"rel {rel_inv:.1e}"))
                    if "faces" in r and "faces" in base_r:
                        if (r.get("faces"), r.get("edges")) != (base_r.get("faces"), base_r.get("edges")):
                            v["topo_diff"] = f"{base_r.get('faces')}/{base_r.get('edges')} -> {r.get('faces')}/{r.get('edges')}"
            v["fails"] = fails
            verdicts.append(v)
    return verdicts


def summary(verdicts):
    lines = []
    real = [v for v in verdicts if any(f[0] != "empty_refused" for f in v["fails"])]
    empty = sum(1 for v in verdicts if v["fails"] and v not in real)
    lines.append(
        f"{len(verdicts)} cases, {len(verdicts) - len(real) - empty} pass, "
        f"{len(real)} fail, {empty} empty results refused (informational)"
    )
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
                key = (v["catalogue"], v["family"], v["op"], check, kind[:48])
                by[key] += 1
                ex.setdefault(key, v["id"])
        for key, n in by.most_common(40):
            lines.append(
                f"  {n:5d}  {key[0]:8s} {key[1]:20s} {key[2]:9s} {key[3]:22s} {key[4]:48s} e.g. {ex[key]}"
            )
    fam = Counter((v["family"], bool(v in real)) for v in verdicts)
    lines.append(
        "by family (total / fail): "
        + ", ".join(f"{f} {fam[(f, False)] + fam[(f, True)]}/{fam[(f, True)]}"
                    for f in sorted({v["family"] for v in verdicts}))
    )
    return "\n".join(lines)


# --------------------------------------------------------------------------
# Self-test


def selftest():
    print("Running quadrics_torus exact reference self-tests...")
    R, r = 10.0, 3.0
    vt = torus_vol(R, r)
    at = torus_area(R, r)

    # 1. Axial plane cuts: equator & full/empty
    v_eq, a_eq = torus_axial_cut_ref(R, r, 0.0)
    assert abs(v_eq - 0.5 * vt) / vt < 1e-14
    assert abs(a_eq - (0.5 * at + 4.0 * math.pi * R * r)) / a_eq < 1e-14
    v_full, a_full = torus_axial_cut_ref(R, r, r)
    assert abs(v_full - vt) / vt < 1e-14 and abs(a_full - at) / at < 1e-14
    print("  [OK] torus_plane_axial closed-form V & A")

    # 2. Villarceau bitangent plane exact algebraic identity & symmetric-difference area
    alpha = math.asin(r / R)
    ca, sa = math.cos(alpha), math.sin(alpha)
    for u, v in [(2.5, 4.1), (-7.2, 3.0), (0.0, math.sqrt(R * R - r * r))]:
        x, y, z = u, v * ca, v * sa
        torus_lhs = (x * x + y * y + z * z + R * R - r * r) ** 2 - 4.0 * R * R * (x * x + y * y)
        vill_rhs = ((u - r) ** 2 + v * v - R * R) * ((u + r) ** 2 + v * v - R * R)
        assert abs(torus_lhs - vill_rhs) < 1e-10, f"Villarceau identity failed: {torus_lhs} vs {vill_rhs}"
    a_vill = torus_villarceau_exact_area(R, r)
    a_vill_expected = 0.5 * at + 2.0 * (math.pi * R * R - float(lens_area(R, 2.0 * r, R)))
    assert abs(a_vill - a_vill_expected) / a_vill_expected < 1e-13
    print("  [OK] Villarceau algebraic identity & closed-form area")

    # 3. Vertical cut symmetry + MC verification across exact slice integrators
    assert abs(torus_vertical_cut_vol(R, r, 0.0) - 0.5 * vt) / vt < 1e-14
    assert abs(torus_coaxial_cyl_vol(R, r, R) - (0.5 * vt - (4.0 * math.pi / 3.0) * r ** 3)) < 1e-11
    print("  [OK] torus_vertical_cut(0) & coaxial Pappus closed-form")

    # 4. Verify all quadric Polyhedron builders & exact references vs csg.Oracle MC (4 sigma)
    tor_node = make_torus(R, r)
    ep_node, ep_vol = make_elliptic_paraboloid(6.0, 4.5, 8.0, r0=0.15)
    hp_node, hp_vol = make_hp_saddle(5.0, 6.0, 0.15)
    h1_node, h1_vol = make_hyperboloid_1sheet(4.0, 4.0, 5.0, 6.0)
    h2_node, h2_vol = make_hyperboloid_2sheet(4.0, 3.0, 3.0, 0.2, 1.2)

    mc_checks = [
        ("torus_axial_h1", adv.op("intersect", tor_node, make_box(40.0, 40.0, 20.0, (0.0, 0.0, 1.0 - 10.0))),
         torus_axial_cut_ref(R, r, 1.0)[0]),
        ("torus_vert_gorge", adv.op("intersect", tor_node, make_box(40.0, 40.0, 20.0, (7.0 + 20.0, 0.0, 0.0))),
         torus_vertical_cut_vol(R, r, 7.0)),
        ("torus_villarceau", adv.op("intersect", tor_node,
                                    make_box(50.0, 50.0, 40.0, tuple(-20.0 * c for c in (0.0, -sa, ca)), axis=(0.0, -sa, ca))),
         0.5 * vt),
        ("torus_villarceau_off", adv.op("intersect", tor_node,
                                        make_box(50.0, 50.0, 40.0, tuple((-20.0 + 2.0) * c for c in (0.0, -sa, ca)), axis=(0.0, -sa, ca))),
         torus_villarceau_offset_vol(R, r, alpha, 2.0)),
        ("torus_par_cyl", adv.op("intersect", tor_node, make_cyl(4.0, 20.0, (8.0, 0.0, 0.0))),
         torus_parallel_cyl_vol(R, r, 8.0, 4.0, -10.0, 10.0)),
        ("torus_perp_cyl", adv.op("intersect", tor_node, make_cyl(2.5, 36.0, (0.0, 0.0, 0.0), axis=(1.0, 0.0, 0.0))),
         torus_perp_cyl_vol(R, r, 2.5, 0.0, 0.0, -18.0, 18.0)),
        ("torus_sphere_off", adv.op("intersect", tor_node, make_sphere(4.0, (10.0, 0.0, 2.0))),
         torus_sphere_vol(R, r, 10.0, 0.0, 2.0, 4.0)),
        ("torus_coax_torus", adv.op("intersect", tor_node, make_torus(R, r, (0.0, 0.0, 2.5))),
         torus_coaxial_torus_vol(R, r, 0.0, R, r, 2.5)),
        ("hp_saddle_plane", adv.op("intersect", hp_node, make_box(20.0, 20.0, 20.0, (0.0, 0.0, 6.0 - 10.0))),
         hp_saddle_plane_cut_vol(5.0, 6.0, 0.15, 6.0)),
        ("h1_plane_cut", adv.op("intersect", h1_node, make_box(20.0, 20.0, 20.0, (3.0 + 10.0, 0.0, 0.0))),
         h1_plane_cut_vol(4.0, 4.0, 5.0, 6.0, 3.0)),
        ("coax_sph_parab", adv.op("intersect", make_elliptic_paraboloid(6.0, 6.0, 8.0, 0.15)[0], make_sphere(5.0, (0.0, 0.0, 2.0))),
         coaxial_sphere_paraboloid_vol(5.0, 2.0, 6.0, 8.0, 0.15)),
        ("ep_standalone", ep_node, ep_vol),
        ("hp_standalone", hp_node, hp_vol),
        ("h1_standalone", h1_node, h1_vol),
        ("h2_standalone", h2_node, h2_vol),
    ]
    for label, tree, exact_v in mc_checks:
        mc_v, sigma = adv.oracle_volume(tree, samples=300_000, seed=19)
        z = (exact_v - mc_v) / max(sigma, 1e-12)
        assert abs(z) < 4.0, f"MC mismatch on {label}: exact={exact_v:.6f}, mc={mc_v:.6f} +- {sigma:.6f} (z={z:+.2f})"
        print(f"  [OK] {label:22s} exact={exact_v:10.4f}  MC={mc_v:10.4f} +- {sigma:.3f} (z={z:+.2f})")

    # 5. Verify cases generation (quick and full) builds cleanly with resolved + sub_band strata
    q_cases = build_cases(ALL_FAMILIES, quick=True)
    f_cases = build_cases(ALL_FAMILIES, quick=False)
    assert any(c["stratum"] == "resolved" for c in q_cases)
    assert any(c["stratum"] == "sub_band" for c in q_cases)
    print(f"  [OK] cases generated: quick={len(q_cases)}, full={len(f_cases)}")
    print("All quadrics_torus self-tests PASSED.")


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
    r.add_argument("--keep-diag", action="store_true")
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
        print(json.dumps({
            "total": len(cases),
            "by_catalogue": dict(Counter(c["catalogue"] for c in cases)),
            "by_family": dict(Counter(c["family"] for c in cases)),
            "by_stratum": dict(Counter(c["stratum"] for c in cases)),
        }, indent=2))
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
