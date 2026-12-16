"""BRepBench ``sweep`` category builders (15 cases) via clean-room ``door.py`` API."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_circle_along_arc(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane.XZ * bd.Pos(10.0, 0.0, 0.0) * bd.Circle(2.0)
    path = bd.CenterArc((0.0, 0.0, 0.0), 10.0, 0.0, 90.0)
    return bd.sweep(section, path)


def _build_circle_along_nearly_full_arc(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane.XZ * bd.Pos(10.0, 0.0, 0.0) * bd.Circle(2.0)
    path = bd.CenterArc((0.0, 0.0, 0.0), 10.0, 0.0, 350.0)
    return bd.sweep(section, path)


def _build_coil_united_with_leaning_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane.XZ * bd.Pos(7.0, 0.75, 0.0) * bd.Circle(0.5)
    helix = bd.Helix(pitch=2.5, height=5.0, radius=7.0, center=(0.0, 0.0, 0.75))
    coil = bd.sweep(section, helix, is_frenet=True)
    rod = bd.Plane(origin=(2.5, -6.5, 0.5), z_dir=(-1.0, 2.5, 1.0)) * bd.Cylinder(
        2.0, 15.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    return coil + rod


def _build_duct_elbow(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Plane.XZ * bd.Pos(30.0, 0.0, 0.0) * bd.Rectangle(18.0, 18.0)
    inner = bd.Plane.XZ * bd.Pos(30.0, 0.0, 0.0) * bd.Rectangle(14.0, 14.0)
    return bd.revolve(bd.make_face([outer, inner]), axis=bd.Axis.Z, revolution_arc=90.0)


def _build_helical_pipe(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane(origin=(10.0, 0.0, 0.0), z_dir=(0.0, 2.0 * math.pi * 10.0, 5.0)) * bd.Circle(1.0)
    helix = bd.Helix(pitch=5.0, height=15.0, radius=10.0)
    return bd.sweep(section, helix, is_frenet=True)


def _build_helical_pipe_forty_turns(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane(origin=(10.0, 0.0, 0.0), z_dir=(0.0, 2.0 * math.pi * 10.0, 5.0)) * bd.Circle(1.0)
    helix = bd.Helix(pitch=5.0, height=200.0, radius=10.0)
    return bd.sweep(section, helix, is_frenet=True)


def _build_helical_pipe_round_ends(bd: Any, p: Mapping[str, float]) -> Any:
    pipe = _build_helical_pipe(bd, p)
    return pipe + bd.Sphere(1.0).moved(bd.Pos(10.0, 0.0, 0.0)) + bd.Sphere(1.0).moved(bd.Pos(10.0, 0.0, 15.0))


def _build_hollow_reducer(bd: Any, _p: Mapping[str, float]) -> Any:
    o0 = bd.Plane.XZ * bd.Rectangle(24.0, 24.0)
    o1 = bd.Pos(0.0, 40.0, 0.0) * (bd.Plane.XZ * bd.Rectangle(12.0, 12.0))
    i0 = bd.Plane.XZ * bd.Rectangle(20.0, 20.0)
    i1 = bd.Pos(0.0, 40.0, 0.0) * (bd.Plane.XZ * bd.Rectangle(8.0, 8.0))
    return bd.loft([o0, o1], ruled=True) - bd.loft([i0, i1], ruled=True)


def _build_mitered_elbow(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane.YZ * bd.Rectangle(10.0, 10.0)
    path = bd.Polyline((0.0, 0.0, 0.0), (40.0, 0.0, 0.0), (20.0, 20.0 * math.sqrt(3.0), 0.0))
    return bd.sweep(section, path, transition=bd.Transition.RIGHT)


def _build_mitered_picture_frame(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Box(76.0, 56.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    upper_hole = bd.Box(60.0, 40.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(0.0, 0.0, -1.0)
    )
    lower_rabbet = bd.Box(66.0, 46.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(0.0, 0.0, -2.0)
    )
    return outer - upper_hole - lower_rabbet


def _build_mitered_pipe_on_cube_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    m1 = bd.Plane(origin=(30.0, 0.0, 0.0), z_dir=(1.0, 1.0, 0.0))
    m2 = bd.Plane(origin=(30.0, 30.0, 0.0), z_dir=(0.0, 1.0, 1.0))
    c1 = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(
        2.0, 35.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    r1 = bd.split(c1, bisect_by=m1, keep=bd.Keep.BOTTOM)

    c2 = bd.Plane(origin=(30.0, -5.0, 0.0), z_dir=(0.0, 1.0, 0.0)) * bd.Cylinder(
        2.0, 40.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    r2 = bd.split(bd.split(c2, bisect_by=m1, keep=bd.Keep.TOP), bisect_by=m2, keep=bd.Keep.BOTTOM)

    c3 = bd.Cylinder(2.0, 35.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(30.0, 30.0, -5.0)
    )
    r3 = bd.split(c3, bisect_by=m2, keep=bd.Keep.TOP)
    return r1 + r2 + r3


def _spiral_duct_loft(bd: Any, h0_at_zero: float, phi_a: float, phi_b: float, spans: int = 12) -> Any:
    """Build a square duct narrowing linearly with angle along an R=30 arc in XY."""
    dphi = phi_b - phi_a
    dh_dphi = -6.0 / math.pi
    dv = 1.0 / spans
    corners = ((1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0))

    def corner_at(v: float, sr: float, sz: float) -> tuple[
        tuple[float, float, float],
        tuple[float, float, float],
        tuple[float, float, float],
    ]:
        phi = phi_a + dphi * v
        h = h0_at_zero + dh_dphi * phi
        rho = 30.0 + sr * h
        drho = sr * dh_dphi * dphi
        z = sz * h
        dz = sz * dh_dphi * dphi
        c = math.cos(phi)
        s = math.sin(phi)
        p = (rho * c, rho * s, z)
        dp = (drho * c - rho * dphi * s, drho * s + rho * dphi * c, dz)
        d2p = (-rho * dphi * dphi * c - 2.0 * drho * dphi * s, -rho * dphi * dphi * s + 2.0 * drho * dphi * c, 0.0)
        return p, dp, d2p

    rails = []
    p0s = []
    p1s = []
    for sr, sz in corners:
        p0s.append(corner_at(0.0, sr, sz)[0])
        p1s.append(corner_at(1.0, sr, sz)[0])
        cps: list[tuple[float, float, float]] = []
        knots: list[float] = [0.0] * 6
        for k in range(spans):
            v0 = k * dv
            v1 = (k + 1) * dv
            p0, dp0, d2p0 = corner_at(v0, sr, sz)
            p1, dp1, d2p1 = corner_at(v1, sr, sz)
            b0 = p0
            b1 = (p0[0] + (dv / 5.0) * dp0[0], p0[1] + (dv / 5.0) * dp0[1], p0[2] + (dv / 5.0) * dp0[2])
            b2 = (
                p0[0] + (2.0 * dv / 5.0) * dp0[0] + (dv * dv / 20.0) * d2p0[0],
                p0[1] + (2.0 * dv / 5.0) * dp0[1] + (dv * dv / 20.0) * d2p0[1],
                p0[2] + (2.0 * dv / 5.0) * dp0[2] + (dv * dv / 20.0) * d2p0[2],
            )
            b3 = (
                p1[0] - (2.0 * dv / 5.0) * dp1[0] + (dv * dv / 20.0) * d2p1[0],
                p1[1] - (2.0 * dv / 5.0) * dp1[1] + (dv * dv / 20.0) * d2p1[1],
                p1[2] - (2.0 * dv / 5.0) * dp1[2] + (dv * dv / 20.0) * d2p1[2],
            )
            b4 = (p1[0] - (dv / 5.0) * dp1[0], p1[1] - (dv / 5.0) * dp1[1], p1[2] - (dv / 5.0) * dp1[2])
            b5 = p1
            if k == 0:
                cps.append(b0)
            cps.extend([b1, b2, b3, b4, b5])
            if k + 1 < spans:
                knots.extend([v1] * 5)
        knots.extend([1.0] * 6)
        rails.append(bd.Edge.make_bspline(5, knots, cps))
    sec0 = bd.Face(bd.Polygon(*p0s))
    sec1 = bd.Face(bd.Polygon(*p1s))
    return bd.loft([sec0, sec1], rails=rails)


def _build_narrowing_bend(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = _spiral_duct_loft(bd, 9.0, 0.0, 0.5 * math.pi, spans=12)
    inner = _spiral_duct_loft(bd, 7.0, -0.05, 0.5 * math.pi + 0.05, spans=12)
    return outer - inner


def _build_round_cornered_pipe(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Plane(origin=(-30.0, 0.0, 0.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(
        3.0, 30.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    c2 = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(0.0, 1.0, 0.0)) * bd.Cylinder(
        3.0, 30.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    return c1 + c2 + bd.Sphere(3.0)


def _build_square_along_nearly_full_arc(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane.XZ * bd.Pos(10.0, 0.0, 0.0) * bd.Rectangle(2.0, 2.0)
    return bd.revolve(section, axis=bd.Axis.Z, revolution_arc=350.0)


def _build_twisted_duct(bd: Any, _p: Mapping[str, float]) -> Any:
    square = bd.Face(
        bd.Polygon(
            (10.0, 0.0, -10.0),
            (-10.0, 0.0, -10.0),
            (-10.0, 0.0, 10.0),
            (10.0, 0.0, 10.0),
        )
    )
    diamond = bd.Face(
        bd.Polygon(
            (0.0, 40.0, -12.0),
            (-12.0, 40.0, 0.0),
            (0.0, 40.0, 12.0),
            (12.0, 40.0, 0.0),
        )
    )
    return bd.loft([square, diamond], ruled=True)


BUILDERS: dict[str, BuilderFn] = {
    "sweep/circle-along-a-nearly-full-arc": _build_circle_along_nearly_full_arc,
    "sweep/circle-along-arc": _build_circle_along_arc,
    "sweep/coil-united-with-a-leaning-rod": _build_coil_united_with_leaning_rod,
    "sweep/duct-elbow": _build_duct_elbow,
    "sweep/helical-pipe": _build_helical_pipe,
    "sweep/helical-pipe-forty-turns": _build_helical_pipe_forty_turns,
    "sweep/helical-pipe-round-ends": _build_helical_pipe_round_ends,
    "sweep/hollow-reducer": _build_hollow_reducer,
    "sweep/mitered-elbow": _build_mitered_elbow,
    "sweep/mitered-picture-frame": _build_mitered_picture_frame,
    "sweep/mitered-pipe-on-cube-edges": _build_mitered_pipe_on_cube_edges,
    "sweep/narrowing-bend": _build_narrowing_bend,
    "sweep/round-cornered-pipe": _build_round_cornered_pipe,
    "sweep/square-along-a-nearly-full-arc": _build_square_along_nearly_full_arc,
    "sweep/twisted-duct": _build_twisted_duct,
}
