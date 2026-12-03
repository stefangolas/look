"""OCCT support-surface reference for the Python variable-canal operation."""

import math

import numpy as np
from OCP.Geom import (
    Geom_BSplineSurface,
    Geom_BezierSurface,
    Geom_ConicalSurface,
    Geom_CylindricalSurface,
    Geom_Plane,
    Geom_ToroidalSurface,
)
from OCP.TColgp import TColgp_Array2OfPnt
from OCP.TColStd import (
    TColStd_Array1OfInteger,
    TColStd_Array1OfReal,
    TColStd_Array2OfReal,
)
from OCP.gp import gp_Ax3, gp_Dir, gp_Pnt, gp_Vec
from scipy.optimize import root


def _knots_and_mults(knots):
    uniq = []
    mults = []
    for k in knots:
        if uniq and abs(k - uniq[-1]) <= 1e-14:
            mults[-1] += 1
        else:
            uniq.append(float(k))
            mults.append(1)
    k_arr = TColStd_Array1OfReal(1, len(uniq))
    m_arr = TColStd_Array1OfInteger(1, len(mults))
    for idx, (kv, mv) in enumerate(zip(uniq, mults), start=1):
        k_arr.SetValue(idx, kv)
        m_arr.SetValue(idx, mv)
    return k_arr, m_arr


def _surface(spec):
    kind = spec["kind"]
    if kind == "bicubic":
        poles = TColgp_Array2OfPnt(1, 4, 1, 4)
        weights = TColStd_Array2OfReal(1, 4, 1, 4)
        grid = spec["grid"]
        w = spec.get("weights", [[1] * 4] * 4)
        for v in range(4):
            for u in range(4):
                poles.SetValue(u + 1, v + 1, gp_Pnt(*grid[v][u]))
                weights.SetValue(u + 1, v + 1, w[v][u])
        return Geom_BezierSurface(poles, weights), 1
    if kind == "bspline":
        grid = spec["grid"]
        nv = len(grid)
        nu = len(grid[0])
        poles = TColgp_Array2OfPnt(1, nu, 1, nv)
        w = spec.get("weights")
        weights = TColStd_Array2OfReal(1, nu, 1, nv)
        for v in range(nv):
            for u in range(nu):
                poles.SetValue(u + 1, v + 1, gp_Pnt(*grid[v][u]))
                weights.SetValue(u + 1, v + 1, 1.0 if w is None else w[v][u])
        uk, um = _knots_and_mults(spec["knots_u"])
        vk, vm = _knots_and_mults(spec["knots_v"])
        return Geom_BSplineSurface(
            poles, weights, uk, vk, um, vm, spec["degree_u"], spec["degree_v"]
        ), 1
    origin = spec.get("origin", spec.get("center", spec.get("apex")))
    frame = gp_Ax3(
        gp_Pnt(*origin),
        gp_Dir(*spec.get("axis", spec.get("normal"))),
        gp_Dir(*spec["u_axis"]),
    )
    if kind == "plane":
        return Geom_Plane(frame), 1
    sign = 1 if spec["outward_radial"] else -1
    if kind == "cylinder":
        return Geom_CylindricalSurface(frame, spec["radius"]), sign
    if kind == "cone":
        return Geom_ConicalSurface(frame, spec["half_angle"], 0.0), sign
    if kind == "torus":
        return Geom_ToroidalSurface(
            frame, spec["major_radius"], spec["minor_radius"]
        ), sign
    raise ValueError(f"unknown support {kind!r}")


def _contact(surface, uv):
    geom, sign = surface
    # The polynomial Bezier patch extends beyond the trimmed unit square.
    p, du, dv = gp_Pnt(), gp_Vec(), gp_Vec()
    geom.D1(*uv, p, du, dv)
    normal = np.cross(du.Coord(), dv.Coord())
    return np.array(p.Coord()), sign * normal / np.linalg.norm(normal)


def variable_fillet(
    left, right, *, signs, fixed_idx, stations, seed, radius, corner=None
):
    """Solve each rolling-ball station against independently evaluated OCP surfaces."""
    surfaces = [_surface(left), _surface(right)]
    law = np.polynomial.Polynomial(radius)
    free = [i for i in range(4) if i != fixed_idx]
    uv = np.array(seed[:4], dtype=float)
    rows = []

    def station(t, guess):
        def evaluate(x):
            uv_here = guess.copy()
            uv_here[fixed_idx] = t
            uv_here[free] = x
            contacts, normals = zip(
                *(_contact(s, pair) for s, pair in zip(surfaces, uv_here.reshape(2, 2)))
            )
            centers = np.array(contacts) + np.array(signs)[:, None] * law(t) * normals
            return uv_here, contacts, centers

        sol = root(
            lambda x: np.diff(evaluate(x)[2], axis=0).ravel(), guess[free], tol=1e-11
        )
        params, points, centers = evaluate(sol.x)
        error = np.linalg.norm(centers[1] - centers[0])
        if not math.isfinite(error) or error > 1e-9:
            raise ValueError(f"OCCT canal contact residual {error} at {t}")
        return params, np.array(points), centers[0], error

    for t in stations:
        uv, contacts, center, error = station(t, uv)
        h = 1e-5 * max(1.0, abs(t))
        derivative = (station(t + h, uv)[2] - station(t - h, uv)[2]) / (2 * h)
        speed = np.linalg.norm(derivative)
        slope = law.deriv()(t) / speed
        tangent = derivative / speed
        r = law(t)
        circle = center - r * slope * tangent
        cr = r * math.sqrt(1 - slope * slope)
        e0, end = (contacts - circle) / cr
        e1 = np.cross(tangent, e0)
        if np.dot(e1, end) < 0:
            e1 *= -1
        angle = math.atan2(np.dot(e1, end), np.dot(e0, end))
        rows.append(
            dict(
                state=[*uv, r],
                contacts=contacts.tolist(),
                center=center.tolist(),
                residual=error,
                circle_center=circle.tolist(),
                circle_radius=cr,
                e0=e0.tolist(),
                e1=e1.tolist(),
                angle=angle,
            )
        )
    corner_result = None
    if corner:
        third = _surface(corner["support"])
        end = rows[-1 if corner["at_end"] else 0]["state"]
        r = end[4]

        def evaluate(x):
            pts, normals = zip(
                *(
                    _contact(s, pair)
                    for s, pair in zip([*surfaces, third], x.reshape(3, 2))
                )
            )
            return np.array(pts), pts + r * np.array([*signs, corner["sign"]])[
                :, None
            ] * normals

        sol = root(
            lambda x: np.diff(evaluate(x)[1], axis=0).ravel(),
            [*end[:4], *corner["uv"]],
            tol=1e-11,
        )
        pts, centers = evaluate(sol.x)
        if (
            np.max(np.abs(np.diff(centers, axis=0))) > 1e-9
            or not np.isfinite(centers).all()
        ):
            raise ValueError("OCCT triple-corner contact solve failed")
        uvs = sol.x.reshape(3, 2)
        pairs = [(0, 1), (1, 2), (2, 0)]
        arcs = []
        for i, j in pairs:
            a, b = (pts[[i, j]] - centers[0]) / r
            n = np.cross(a, b)
            arcs.append(
                dict(
                    start=pts[i].tolist(),
                    end=pts[j].tolist(),
                    normal=(n / np.linalg.norm(n)).tolist(),
                    angle=math.atan2(np.linalg.norm(n), np.dot(a, b)),
                )
            )
        corner_result = dict(
            center=centers[0].tolist(),
            radius=r,
            contacts=pts.tolist(),
            uvs=uvs.tolist(),
            arcs=arcs,
            spine_seeds=[[*uvs[i], *uvs[j]] for i, j in pairs],
        )
    return dict(grade="float_decided", sections=rows, corner=corner_result)
