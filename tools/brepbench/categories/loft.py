"""BRepBench ``loft`` category builders (7 cases) via clean-room ``door.py`` API."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_square_to_octagon(bd: Any, _p: Mapping[str, float]) -> Any:
    square = bd.Plane.XY * bd.Rectangle(40.0, 40.0)
    octagon = bd.Face(
        bd.Polygon(
            (6.0, -14.0, 30.0),
            (14.0, -6.0, 30.0),
            (14.0, 6.0, 30.0),
            (6.0, 14.0, 30.0),
            (-6.0, 14.0, 30.0),
            (-14.0, 6.0, 30.0),
            (-14.0, -6.0, 30.0),
            (-6.0, -14.0, 30.0),
        )
    )
    return bd.loft([square, octagon], ruled=True)


def _build_square_to_round(bd: Any, _p: Mapping[str, float]) -> Any:
    square = bd.Plane.XY * bd.Rectangle(40.0, 40.0)
    circle = bd.Plane.XY.offset(30.0) * bd.Circle(15.0)
    return bd.loft([square, circle], ruled=True)


def _build_square_to_round_three_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    square = bd.Plane.XY * bd.Rectangle(120.0, 120.0)
    circle = bd.Plane.XY.offset(90.0) * bd.Circle(45.0)
    return bd.loft([square, circle], ruled=True)


def _mirror_guide(pts: list[tuple[float, float, float]], sx: float, sy: float) -> list[tuple[float, float, float]]:
    return [(sx * p[0], sy * p[1], p[2]) for p in pts]


def _build_slab_pinched_on_four_guides(bd: Any, _p: Mapping[str, float]) -> Any:
    g_pp = [(12.0, 3.2, 0.0), (18.0, -2.8, 8.0), (15.0, 0.2, 19.0), (3.0, 12.2, 24.0)]
    rails = [
        bd.Bezier(*_mirror_guide(g_pp, sx, sy))
        for sx, sy in ((1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0))
    ]
    sec0 = bd.Plane.XY * bd.Rectangle(24.0, 6.4)
    sec1 = bd.Plane.XY.offset(24.0) * bd.Rectangle(6.0, 24.4)
    return bd.loft([sec0, sec1], rails=rails)


def _build_square_spire_on_four_guides(bd: Any, _p: Mapping[str, float]) -> Any:
    g_pp = [(9.0, 9.0, 0.0), (15.0, 15.0, 8.0), (12.0, 12.0, 19.0), (0.0, 0.0, 24.0)]
    rails = [
        bd.Bezier(*_mirror_guide(g_pp, sx, sy))
        for sx, sy in ((1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0))
    ]
    sec0 = bd.Plane.XY * bd.Rectangle(18.0, 18.0)
    return bd.loft([sec0, bd.Vertex(0.0, 0.0, 24.0)], rails=rails)


def _quintic_hermite_bspline(bd: Any, eval_derivs: Callable[[float], tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]], spans: int) -> Any:
    """Build a C2 multi-span degree-5 Hermite B-spline Edge on v in [0, 1]."""
    dv = 1.0 / spans
    cps: list[tuple[float, float, float]] = []
    knots: list[float] = [0.0] * 6
    for k in range(spans):
        v0 = k * dv
        v1 = (k + 1) * dv
        p0, dp0, d2p0 = eval_derivs(v0)
        p1, dp1, d2p1 = eval_derivs(v1)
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
    return bd.Edge.make_bspline(5, knots, cps)


def _build_twisted_tapering_square(bd: Any, _p: Mapping[str, float]) -> Any:
    sqrt2 = math.sqrt(2.0)
    dr = -10.0 * sqrt2
    w = math.pi
    rails = []
    for idx in range(4):
        phi0 = 0.25 * math.pi + idx * 0.5 * math.pi

        def _corner(v: float, phi_start: float = phi0) -> tuple[
            tuple[float, float, float],
            tuple[float, float, float],
            tuple[float, float, float],
        ]:
            r = (15.0 - 10.0 * v) * sqrt2
            ang = phi_start + w * v
            c = math.cos(ang)
            s = math.sin(ang)
            p = (r * c, r * s, 40.0 * v)
            dp = (dr * c - r * w * s, dr * s + r * w * c, 40.0)
            d2p = (-r * w * w * c - 2.0 * dr * w * s, -r * w * w * s + 2.0 * dr * w * c, 0.0)
            return p, dp, d2p

        rails.append(_quintic_hermite_bspline(bd, _corner, 16))
    sec0 = bd.Face(bd.Polygon((15.0, 15.0, 0.0), (-15.0, 15.0, 0.0), (-15.0, -15.0, 0.0), (15.0, -15.0, 0.0)))
    sec1 = bd.Face(bd.Polygon((-5.0, -5.0, 40.0), (5.0, -5.0, 40.0), (5.0, 5.0, 40.0), (-5.0, 5.0, 40.0)))
    return bd.loft([sec0, sec1], rails=rails)


def _build_twisted_thin_blade(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane.XY * bd.Rectangle(40.0, 0.4)
    helix = bd.Helix(pitch=60.0, height=60.0, radius=math.hypot(20.0, 0.2))
    return bd.sweep(section, helix, is_frenet=True)


BUILDERS: dict[str, BuilderFn] = {
    "loft/slab-pinched-on-four-guides": _build_slab_pinched_on_four_guides,
    "loft/square-spire-on-four-guides": _build_square_spire_on_four_guides,
    "loft/square-to-octagon": _build_square_to_octagon,
    "loft/square-to-round": _build_square_to_round,
    "loft/square-to-round-three-times-larger": _build_square_to_round_three_times_larger,
    "loft/twisted-tapering-square": _build_twisted_tapering_square,
    "loft/twisted-thin-blade": _build_twisted_thin_blade,
}
