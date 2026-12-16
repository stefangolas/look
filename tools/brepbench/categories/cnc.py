"""BRepBench ``cnc`` category builders (5 cases) via clean-room ``door.py`` API."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _rounded_cross_face(bd: Any, delta: float) -> Any:
    """Build the 2D cross outline offset by signed ``delta`` (lines + exact tangent arcs).

    Base cross vertices have outside corner radii 6 and inside corner radii 6.
    Offsetting outward by ``delta`` shifts sides outward by ``delta`` while keeping
    every arc center fixed (outside radii ``6 + delta``, inside radii ``6 - delta``).
    """
    pts = [
        (45.0, 10.0),
        (75.0, 10.0),
        (75.0, 30.0),
        (100.0, 30.0),
        (100.0, 60.0),
        (75.0, 60.0),
        (75.0, 80.0),
        (45.0, 80.0),
        (45.0, 60.0),
        (20.0, 60.0),
        (20.0, 30.0),
        (45.0, 30.0),
    ]
    n = len(pts)
    base_r = 6.0
    # Compute exact corner arcs in XY: outside corners turn +90 deg, inside corners -90 deg.
    arcs: list[tuple[tuple[float, float], tuple[float, float], Any]] = []
    for i in range(n):
        prev = pts[(i - 1) % n]
        cur = pts[i]
        nxt = pts[(i + 1) % n]
        ax, ay = cur[0] - prev[0], cur[1] - prev[1]
        bx, by = nxt[0] - cur[0], nxt[1] - cur[1]
        la, lb = math.hypot(ax, ay), math.hypot(bx, by)
        ux, uy = ax / la, ay / la
        wx, wy = bx / lb, by / lb
        cross = ux * wy - uy * wx
        if cross > 0.0:
            # Outside convex corner (+90 deg): center is base_r inward from corner.
            cx = cur[0] - ux * base_r + wx * base_r
            cy = cur[1] - uy * base_r + wy * base_r
            rad = base_r + delta
            t_in = (cur[0] - ux * base_r + uy * delta, cur[1] - uy * base_r - ux * delta, 0.0)
            t_out = (cur[0] + wx * base_r + wy * delta, cur[1] + wy * base_r - wx * delta, 0.0)
            a0 = math.degrees(math.atan2(t_in[1] - cy, t_in[0] - cx))
            arc = bd.Edge.make_arc((cx, cy, 0.0), rad, (0.0, 0.0, 1.0), (1.0, 0.0, 0.0), a0, a0 + 90.0)
        else:
            # Inside reflex corner (-90 deg): center is base_r outward from corner.
            cx = cur[0] - ux * base_r + wx * base_r
            cy = cur[1] - uy * base_r + wy * base_r
            rad = base_r - delta
            t_in = (cur[0] - ux * base_r + uy * delta, cur[1] - uy * base_r - ux * delta, 0.0)
            t_out = (cur[0] + wx * base_r + wy * delta, cur[1] + wy * base_r - wx * delta, 0.0)
            a0 = math.degrees(math.atan2(-(t_in[1] - cy), t_in[0] - cx))
            arc = bd.Edge.make_arc((cx, cy, 0.0), rad, (0.0, 0.0, -1.0), (1.0, 0.0, 0.0), a0, a0 + 90.0)
        arcs.append((t_in, t_out, arc))

    edges: list[Any] = []
    for i in range(n):
        _, t_out, arc = arcs[i]
        t_next_in, _, _ = arcs[(i + 1) % n]
        edges.append(arc)
        edges.append(bd.Line(t_out, t_next_in))
    return bd.Face(bd.Wire(edges))


def _build_flat_end_mill_profile(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(120.0, 90.0, 15.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Pos(0.0, 0.0, -15.0)
    )
    outer = _rounded_cross_face(bd, 3.0)
    inner = _rounded_cross_face(bd, -3.0)
    outer_prism = bd.extrude(outer, 11.0).moved(bd.Pos(0.0, 0.0, -9.0))
    inner_prism = bd.extrude(inner, 13.0).moved(bd.Pos(0.0, 0.0, -10.0))
    return plate - (outer_prism - inner_prism)


def _build_pocket_with_island(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(160.0, 110.0, 20.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Pos(0.0, 0.0, -20.0)
    )
    outer_face = bd.Pos(80.0, 55.0, 0.0) * bd.RectangleRounded(120.0, 70.0, 12.0)
    pocket_cut = bd.extrude(outer_face, 14.0).moved(bd.Pos(0.0, 0.0, -12.0))
    island = bd.Cylinder(15.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(60.0, 55.0, -12.0)
    )
    bore = bd.Cylinder(9.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(60.0, 55.0, -6.0)
    )
    part = (plate - pocket_cut) + island - bore
    hole_shape = bd.Cone(0.0, 4.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)) + bd.Cylinder(
        4.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    ).moved(bd.Pos(0.0, 0.0, 4.0))
    for hx, hy in ((8.0, 8.0), (152.0, 8.0), (152.0, 102.0), (8.0, 102.0)):
        part = part - hole_shape.moved(bd.Pos(hx, hy, -14.0))
    return part


def _build_bull_nose_profile(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(120.0, 120.0, 16.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Pos(0.0, 0.0, -16.0)
    )
    cutter = {"kind": "bull_nose", "radius": 4.0, "corner_radius": 1.5, "height": 25.0}
    z_cut = -10.0
    r_lobe = 12.0
    d_lv = math.sqrt(2500.0 - 1200.0 * math.sqrt(3.0))
    lobe_centers = [
        (
            60.0 + 30.0 * math.cos(math.radians(60.0 * k)),
            60.0 + 30.0 * math.sin(math.radians(60.0 * k)),
        )
        for k in range(6)
    ]
    valley_centers = [
        (
            60.0 + 40.0 * math.cos(math.radians(60.0 * k + 30.0)),
            60.0 + 40.0 * math.sin(math.radians(60.0 * k + 30.0)),
        )
        for k in range(6)
    ]
    moves: list[dict[str, Any]] = []
    for k in range(6):
        cl = lobe_centers[k]
        cv_prev = valley_centers[(k - 1) % 6]
        cv_next = valley_centers[k]
        p_in = (
            cl[0] + r_lobe * (cv_prev[0] - cl[0]) / d_lv,
            cl[1] + r_lobe * (cv_prev[1] - cl[1]) / d_lv,
            z_cut,
        )
        p_mid = (
            cl[0] + r_lobe * (cv_next[0] - cl[0]) / d_lv,
            cl[1] + r_lobe * (cv_next[1] - cl[1]) / d_lv,
            z_cut,
        )
        cl_next = lobe_centers[(k + 1) % 6]
        p_out = (
            cl_next[0] + r_lobe * (cv_next[0] - cl_next[0]) / d_lv,
            cl_next[1] + r_lobe * (cv_next[1] - cl_next[1]) / d_lv,
            z_cut,
        )
        moves.append(
            {
                "kind": "arc",
                "from": list(p_in),
                "to": list(p_mid),
                "center": [cl[0], cl[1], z_cut],
                "normal": [0.0, 0.0, 1.0],
                "ccw": True,
            }
        )
        moves.append(
            {
                "kind": "arc",
                "from": list(p_mid),
                "to": list(p_out),
                "center": [cv_next[0], cv_next[1], z_cut],
                "normal": [0.0, 0.0, 1.0],
                "ccw": False,
            }
        )
    return plate - bd.cnc_sweep(cutter, moves)


def _build_ball_end_surface_raster(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(100.0, 80.0, 20.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Pos(0.0, 0.0, -20.0)
    )
    cutter = {"kind": "ball_end", "radius": 3.0, "height": 30.0}

    def surf_z(x: float, y: float) -> float:
        return -5.0 + 4.0 * math.sin(math.pi * x / 50.0) * math.sin(math.pi * y / 40.0)

    pts: list[list[float]] = [[-5.0, 0.0, 5.0]]
    for j in range(41):
        y = 2.0 * j
        xs = [-5.0 + 5.0 * i for i in (range(23) if j % 2 == 0 else range(22, -1, -1))]
        for x in xs:
            pts.append([x, y, surf_z(x, y)])
    pts.append([-5.0, 80.0, 5.0])
    moves = [{"kind": "line", "from": a, "to": b} for a, b in zip(pts[:-1], pts[1:])]
    return plate - bd.cnc_sweep(cutter, moves)


def _build_five_axis_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = bd.Cylinder(50.0, 45.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    passes: list[dict[str, Any]] = []

    # 1. Roughing: 18 level rings with bull-nose mill (R=8, r_c=2, H=40).
    bull_nose = {"kind": "bull_nose", "radius": 8.0, "corner_radius": 2.0, "height": 40.0}
    for z in (41.0, 36.0, 31.0, 26.0, 21.0, 16.0, 11.0, 6.0):
        rho2 = 1600.0 - z * z
        rho = math.sqrt(rho2) if rho2 > 0.0 else 0.0
        radii: list[float] = []
        m = 0
        while True:
            r_ring = rho + 9.0 + 12.0 * m
            if r_ring >= 58.0:
                break
            radii.append(r_ring)
            m += 1
        for r_ring in reversed(radii):
            passes.append(
                {
                    "cutter": bull_nose,
                    "tip": [r_ring, 0.0, z],
                    "tool_axis": [0.0, 0.0, 1.0],
                    "motion": {
                        "kind": "rotation",
                        "origin": [0.0, 0.0, 0.0],
                        "axis": [0.0, 0.0, 1.0],
                        "angle_rad": math.tau,
                    },
                }
            )

    # 2. Finishing: ball-end mill (R=4, H=40) along 180 meridians + 15 pole rings + 1 pole plunge.
    ball = {"kind": "ball_end", "radius": 4.0, "height": 40.0}
    lam3 = math.radians(3.0)
    cl3, sl3 = math.cos(lam3), math.sin(lam3)
    for phi_deg in range(0, 360, 2):
        phi = math.radians(phi_deg)
        cp, sp = math.cos(phi), math.sin(phi)
        n3 = [cl3 * cp, cl3 * sp, sl3]
        passes.append(
            {
                "cutter": ball,
                "tip": [40.0 * n3[0], 40.0 * n3[1], 40.0 * n3[2]],
                "tool_axis": n3,
                "motion": {
                    "kind": "rotation",
                    "origin": [0.0, 0.0, 0.0],
                    "axis": [sp, -cp, 0.0],
                    "angle_rad": math.radians(72.0),
                },
            }
        )
    for lam_deg in range(75, 90):
        lam = math.radians(lam_deg)
        n0 = [math.cos(lam), 0.0, math.sin(lam)]
        passes.append(
            {
                "cutter": ball,
                "tip": [40.0 * n0[0], 40.0 * n0[1], 40.0 * n0[2]],
                "tool_axis": n0,
                "motion": {
                    "kind": "rotation",
                    "origin": [0.0, 0.0, 0.0],
                    "axis": [0.0, 0.0, 1.0],
                    "angle_rad": math.tau,
                },
            }
        )
    passes.append(
        {
            "cutter": ball,
            "tip": [0.0, 0.0, 90.0],
            "tool_axis": [0.0, 0.0, 1.0],
            "motion": {"kind": "translation", "delta": [0.0, 0.0, -50.0]},
        }
    )

    # 3 & 4. Spot faces (R=5, H=40) and holes (R=2.5, 90-deg tip, H=40) at 12 points (lam=40).
    flat = {"kind": "flat_end", "radius": 5.0, "height": 40.0}
    drill = {"kind": "drill", "radius": 2.5, "tip_angle_deg": 90.0, "height": 40.0}
    lam40 = math.radians(40.0)
    cl40, sl40 = math.cos(lam40), math.sin(lam40)
    for k in range(12):
        phi = math.radians(15.0 + 30.0 * k)
        n = [cl40 * math.cos(phi), cl40 * math.sin(phi), sl40]
        passes.append(
            {
                "cutter": flat,
                "tip": [70.0 * n[0], 70.0 * n[1], 70.0 * n[2]],
                "tool_axis": n,
                "motion": {"kind": "translation", "delta": [-31.5 * n[0], -31.5 * n[1], -31.5 * n[2]]},
            }
        )
        passes.append(
            {
                "cutter": drill,
                "tip": [70.0 * n[0], 70.0 * n[1], 70.0 * n[2]],
                "tool_axis": n,
                "motion": {"kind": "translation", "delta": [-40.0 * n[0], -40.0 * n[1], -40.0 * n[2]]},
            }
        )

    return blank - bd.cnc_5axis(passes)


def _refuse_solid_sweep(case_id: str, detail: str) -> BuilderFn:
    def _builder(_bd: Any, _p: Mapping[str, float]) -> Any:
        raise NotImplementedError(f"unsupported_solid_sweep (refused_by_design): {case_id}: {detail}")

    return _builder


BUILDERS: dict[str, BuilderFn] = {
    "cnc/ball-end-surface-raster": _build_ball_end_surface_raster,
    "cnc/bull-nose-profile": _build_bull_nose_profile,
    "cnc/five-axis-dome": _build_five_axis_dome,
    "cnc/flat-end-mill-profile": _build_flat_end_mill_profile,
    "cnc/pocket-with-an-island": _build_pocket_with_island,
}
