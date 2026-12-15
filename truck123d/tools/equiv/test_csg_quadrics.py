"""Fast deterministic unit tests for csg.py non-uniform PartSpec.scale and
exact rational degree-(2,2) quadric Polyhedron membership & profile inference.
"""
from __future__ import annotations

import math
import sys
from pathlib import Path

import numpy as np
import pytest

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import csg  # noqa: E402


def _mc_volume(tree, samples=250_000, seed=42):
    oracle = csg.Oracle(tree)
    lo, hi = csg.node_bounds(tree)
    lo = np.asarray(lo, float)
    hi = np.asarray(hi, float)
    pad = 1e-6 * (1.0 + np.abs(hi - lo))
    lo, hi = lo - pad, hi + pad
    rng = np.random.default_rng(seed)
    pts = lo + (hi - lo) * rng.random((samples, 3))
    hits = int(np.count_nonzero(oracle.inside(pts)))
    box_v = float(np.prod(hi - lo))
    p = hits / samples
    vol = p * box_v
    sigma = box_v * math.sqrt(max(p * (1.0 - p), 1e-12) / samples)
    return oracle, vol, sigma


def _conic_arc_u(theta, theta_a, theta_b):
    alpha = 0.5 * (theta_b - theta_a)
    phi = theta - 0.5 * (theta_a + theta_b)
    t = math.tan(0.5 * phi) / math.tan(0.5 * alpha)
    return min(1.0, max(0.0, 0.5 * (1.0 + t)))


def _add_ogrid_cap(vertices, faces, nets, face_nets, center_z, rx, ry, rim_ids, flip_down):
    """Add an exact 5-face O-grid planar elliptic disk cap (4 wings + center diamond)."""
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
    """Build 4-quarter degree-(2,2) rational quadric frustum with O-grid caps.
    profile_pts = [(r0, z0), (rm, zm), (r1, z1)], profile_wts = [w0, wm, w1].
    v=0 is bottom (r0, z0), v=1 is top (r1, z1), with z0 < z1.
    """
    w1 = math.sqrt(0.5)
    inv_w = math.sqrt(2.0)
    u_params = [_conic_arc_u(s * (0.5 * math.pi) / sub, 0.0, 0.5 * math.pi) for s in range(sub + 1)]
    r0, z0 = profile_pts[0]
    r1, z1 = profile_pts[2]

    vertices = []
    bot_rim = []
    top_rim = []
    for k in range(4 * sub):
        th = k * (2.0 * math.pi) / (4 * sub)
        c, s = math.cos(th), math.sin(th)
        bot_rim.append(len(vertices))
        vertices.append([a * r0 * c, b * r0 * s, z0])
        top_rim.append(len(vertices))
        vertices.append([a * r1 * c, b * r1 * s, z1])

    faces = []
    nets = []
    face_nets = []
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
        pts = []
        wts = []
        for j in range(3):
            rj, zj = profile_pts[j]
            wj = profile_wts[j]
            for i in range(3):
                pts.append([a * rj * e_maj[i][0], b * rj * e_maj[i][1], zj])
                wts.append(wus[i] * wj)
        # CCW viewed from outside: v=0 from u=0..1, then v=1 from u=1..0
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


def make_elliptic_paraboloid_frustum(a, b, h, r0=0.2):
    # z = h * (1 - r^2), r from r_bot = 1.0 (z=0) to r_top = r0 (z=h*(1-r0^2))
    # Quadratic polynomial in v: r(v) = (1-v) + v*r0, z(v) = h*(1 - r(v)^2).
    # Bernstein control points for z(v): z(0)=0, z(1)=h*(1-r0^2), z_mid = h*(1 - r0)
    pts = [(1.0, 0.0), (0.5 * (1.0 + r0), h * (1.0 - r0)), (r0, h * (1.0 - r0 * r0))]
    wts = [1.0, 1.0, 1.0]
    vol = 0.5 * math.pi * a * b * h * (1.0 - r0 ** 4)
    return _build_revolution_quadric(pts, wts, a, b), vol


def make_hyperbolic_paraboloid_saddle(half_l, z0, alpha):
    # z = z0 + alpha * x * y over [-L, L]^2, degree-(2,2) polynomial top patch.
    l = half_l
    verts = [
        [-l, -l, 0.0],
        [l, -l, 0.0],
        [l, l, 0.0],
        [-l, l, 0.0],
        [-l, -l, z0 + alpha * l * l],
        [l, -l, z0 - alpha * l * l],
        [l, l, z0 + alpha * l * l],
        [-l, l, z0 - alpha * l * l],
    ]
    faces = [
        [0, 3, 2, 1],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
        [4, 5, 6, 7],
    ]
    pts = []
    for j in range(3):
        y = l * (j - 1)
        for i in range(3):
            x = l * (i - 1)
            pts.append([x, y, z0 + alpha * x * y])
    knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    net = {
        "degree_u": 2,
        "degree_v": 2,
        "knots_u": knots,
        "knots_v": knots,
        "points": pts,
        "weights": [1.0] * 9,
    }
    solid = {
        "kind": "polyhedron",
        "vertices": verts,
        "faces": faces,
        "nets": [net],
        "face_nets": [{"face": 5, "net": 0, "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]}],
    }
    vol = 4.0 * l * l * z0
    return solid, vol


def make_hyperboloid_1sheet(a, b, c, h):
    psi_h = math.asinh(h / c)
    w_m = math.cosh(psi_h)
    r_h = w_m  # dimensionless radial scale a * r_h
    pts = [(r_h, -h), (1.0 / r_h, 0.0), (r_h, h)]
    wts = [1.0, w_m, 1.0]
    vol = math.pi * a * b * (2.0 * h + (2.0 * h ** 3) / (3.0 * c * c))
    return _build_revolution_quadric(pts, wts, a, b), vol


def make_hyperboloid_2sheet(a, b, c, psi0, psi1):
    # Upper sheet: r = sinh(psi), z = c * cosh(psi), psi in [psi0, psi1], 0 < psi0 < psi1
    psi_m = 0.5 * (psi0 + psi1)
    delta = 0.5 * (psi1 - psi0)
    w_m = math.cosh(delta)
    r0, z0 = math.sinh(psi0), c * math.cosh(psi0)
    r1, z1 = math.sinh(psi1), c * math.cosh(psi1)
    rm, zm = math.sinh(psi_m) / w_m, c * math.cosh(psi_m) / w_m
    pts = [(r0, z0), (rm, zm), (r1, z1)]
    wts = [1.0, w_m, 1.0]
    vol = math.pi * a * b * ((z1 ** 3 - z0 ** 3) / (3.0 * c * c) - (z1 - z0))
    return _build_revolution_quadric(pts, wts, a, b), vol


def test_net_jet_matches_finite_differences():
    solid, _ = make_hyperboloid_1sheet(3.0, 2.0, 4.0, 5.0)
    net = solid["nets"][0]
    eps = 1e-6
    for u, v in [(0.23, 0.41), (0.71, 0.19), (0.5, 0.5)]:
        p, su, sv = csg._eval_net_jet(net, u, v)
        pu_p, _, _ = csg._eval_net_jet(net, u + eps, v)
        pu_m, _, _ = csg._eval_net_jet(net, u - eps, v)
        pv_p, _, _ = csg._eval_net_jet(net, u, v + eps)
        pv_m, _, _ = csg._eval_net_jet(net, u, v - eps)
        assert np.allclose(su, (pu_p - pu_m) / (2.0 * eps), rtol=1e-7, atol=1e-8)
        assert np.allclose(sv, (pv_p - pv_m) / (2.0 * eps), rtol=1e-7, atol=1e-8)
        # Verify hyperboloid equation x^2/a^2 + y^2/b^2 - z^2/c^2 == 1
        val = (p[0] / 3.0) ** 2 + (p[1] / 2.0) ** 2 - (p[2] / 4.0) ** 2
        assert abs(val - 1.0) < 1e-13


@pytest.mark.parametrize(
    "name,kind,scale,expected_vol",
    [
        ("ellipsoid", {"kind": "sphere", "radius": 1.0}, [4.0, 2.5, 1.5], 4.0 / 3.0 * math.pi * 4.0 * 2.5 * 1.5),
        ("elliptic_cyl", {"kind": "cylinder", "radius": 1.0, "height": 6.0, "axis": "z"}, [3.0, 1.5, 2.0], math.pi * 3.0 * 1.5 * 12.0),
        ("elliptic_cone", {"kind": "cone", "bottom_radius": 2.0, "top_radius": 0.5, "height": 4.0}, [1.5, 0.8, 2.0], (math.pi * 8.0 / 3.0) * 1.5 * 0.8 * (4.0 + 1.0 + 0.25)),
        ("scaled_box", {"kind": "box", "length": 2.0, "width": 3.0, "height": 4.0}, [0.5, 2.0, 1.5], 2.0 * 3.0 * 4.0 * 0.5 * 2.0 * 1.5),
    ],
)
def test_nonuniform_part_spec_scale_monte_carlo(name, kind, scale, expected_vol):
    tree = {
        "part": {
            "solid": kind,
            "x": 12.0,
            "y": -7.5,
            "z": 3.25,
            "rz": 37.0,
            "mirror": "y",
            "scale": scale,
        }
    }
    oracle, vol, sigma = _mc_volume(tree, samples=250_000, seed=11)
    assert oracle.opaque == []
    z = abs(vol - expected_vol) / sigma
    assert z < 4.0, f"{name}: MC={vol:.6f} +- {sigma:.6f} vs exact={expected_vol:.6f} (z={z:.2f})"


def test_quadric_polyhedron_profiles_and_mc_volumes():
    ep_solid, ep_vol = make_elliptic_paraboloid_frustum(4.0, 2.5, 6.0, r0=0.2)
    hp_solid, hp_vol = make_hyperbolic_paraboloid_saddle(3.0, 5.0, 0.35)
    h1_solid, h1_vol = make_hyperboloid_1sheet(2.5, 1.8, 3.0, 4.0)
    h2_solid, h2_vol = make_hyperboloid_2sheet(2.2, 1.6, 2.5, 0.3, 1.2)

    cases = [
        ("elliptic_paraboloid", ep_solid, ep_vol),
        ("hyperbolic_paraboloid", hp_solid, hp_vol),
        ("hyperboloid_1sheet", h1_solid, h1_vol),
        ("hyperboloid_2sheet", h2_solid, h2_vol),
    ]
    for expected_profile, solid, exact_vol in cases:
        q, _caps, _c, _s, profile = csg._analyze_polyhedron_quadric(solid)
        assert q is not None
        assert profile == expected_profile, f"expected {expected_profile}, got {profile}"

        tree = {
            "part": {
                "solid": solid,
                "x": -3.0,
                "y": 4.0,
                "z": 1.5,
                "rz": 23.5,
                "scale": [1.0, 1.0, 1.0],
            }
        }
        oracle, vol, sigma = _mc_volume(tree, samples=300_000, seed=17)
        assert oracle.opaque == []
        z = abs(vol - exact_vol) / sigma
        assert z < 4.0, (
            f"{expected_profile}: MC={vol:.6f} +- {sigma:.6f} vs exact={exact_vol:.6f} (z={z:.2f})"
        )


def test_quadric_polyhedron_boolean_composition_and_planar_fallback():
    h1_solid, h1_vol = make_hyperboloid_1sheet(3.0, 3.0, 4.0, 4.0)
    # Subtract a central box [-1, 1]^2 x [-4, 4] fully inside the throat (r_min = 3 > sqrt(2)):
    box_in = {"kind": "box", "length": 2.0, "width": 2.0, "height": 8.0}
    tree = {
        "boolean": {
            "mode": "subtract",
            "a": {"part": {"solid": h1_solid, "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}},
            "b": {"part": {"solid": box_in, "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}},
        }
    }
    exact = h1_vol - 2.0 * 2.0 * 8.0
    oracle, vol, sigma = _mc_volume(tree, samples=250_000, seed=29)
    assert oracle.opaque == []
    assert abs(vol - exact) / sigma < 4.0

    # Purely planar polyhedron (unit tetrahedron): volume = 1/6
    tet = {
        "kind": "polyhedron",
        "vertices": [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        "faces": [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
        "nets": [],
        "face_nets": [],
    }
    oracle_t, vol_t, sig_t = _mc_volume({"part": {"solid": tet, "x": 0.0, "y": 0.0, "z": 0.0}}, samples=200_000, seed=7)
    assert oracle_t.opaque == []
    assert abs(vol_t - 1.0 / 6.0) / sig_t < 4.0
