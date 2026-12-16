"""BRepBench ``spline`` category builders (7 cases) via clean-room ``door.py`` API."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_peanut_prism(bd: Any, _p: Mapping[str, float]) -> Any:
    cps = [
        (14.0, 0.0),
        (12.0, 8.0),
        (4.0, 6.0),
        (0.0, -21.0 / 8.0),
        (-4.0, 6.0),
        (-12.0, 8.0),
        (-14.0, 0.0),
        (-12.0, -8.0),
        (-4.0, -6.0),
        (0.0, 21.0 / 8.0),
        (4.0, -6.0),
        (12.0, -8.0),
    ]
    n = len(cps)
    spans: list[list[list[float]]] = []
    for k in range(n):
        p0, p1, p2, p3 = cps[k], cps[(k + 1) % n], cps[(k + 2) % n], cps[(k + 3) % n]
        b0 = [(p0[c] + 4.0 * p1[c] + p2[c]) / 6.0 for c in range(2)]
        b1 = [(4.0 * p1[c] + 2.0 * p2[c]) / 6.0 for c in range(2)]
        b2 = [(2.0 * p1[c] + 4.0 * p2[c]) / 6.0 for c in range(2)]
        b3 = [(p1[c] + 4.0 * p2[c] + p3[c]) / 6.0 for c in range(2)]
        spans.append([b0, b1, b2, b3])

    hub = [
        (8.0, 1.0),
        (6.0, 0.1),
        (0.0, 0.12),
        (-6.0, 0.1),
        (-8.0, 1.0),
        (-9.0, 0.0),
        (-8.0, -1.0),
        (-6.0, -0.1),
        (0.0, -0.12),
        (6.0, -0.1),
        (8.0, -1.0),
        (9.0, 0.0),
    ]

    # Vertices: 0..11 bot_outer, 12..23 top_outer, 24..35 bot_hub, 36..47 top_hub.
    vertices: list[list[float]] = []
    for x, y in (s[0] for s in spans):
        vertices.append([x, y, 0.0])
    for x, y in (s[0] for s in spans):
        vertices.append([x, y, 10.0])
    for x, y in hub:
        vertices.append([x, y, 0.0])
    for x, y in hub:
        vertices.append([x, y, 10.0])

    ku = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]
    kv = [0.0, 0.0, 1.0, 1.0]
    w8 = [1.0] * 8
    unit_uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]

    faces: list[list[int]] = []
    nets: list[dict[str, Any]] = []
    face_nets: list[dict[str, Any]] = []

    for k in range(n):
        kn = (k + 1) % n
        b = spans[k]
        hk, hn = hub[k], hub[kn]
        h_bez = [
            [hk[0], hk[1]],
            [(2.0 * hk[0] + hn[0]) / 3.0, (2.0 * hk[1] + hn[1]) / 3.0],
            [(hk[0] + 2.0 * hn[0]) / 3.0, (hk[1] + 2.0 * hn[1]) / 3.0],
            [hn[0], hn[1]],
        ]

        # Side wall face k (outward normal).
        side_pts = [[p[0], p[1], 0.0] for p in b] + [[p[0], p[1], 10.0] for p in b]
        side_net = len(nets)
        nets.append(
            {
                "degree_u": 3,
                "degree_v": 1,
                "knots_u": ku,
                "knots_v": kv,
                "points": side_pts,
                "weights": w8,
            }
        )
        face_nets.append({"face": len(faces), "net": side_net, "loop_uv": unit_uv})
        faces.append([k, kn, 12 + kn, 12 + k])

        # Bottom cap panel k (outward -Z).
        bot_pts = [[p[0], p[1], 0.0] for p in h_bez] + [[p[0], p[1], 0.0] for p in b]
        bot_net = len(nets)
        nets.append(
            {
                "degree_u": 3,
                "degree_v": 1,
                "knots_u": ku,
                "knots_v": kv,
                "points": bot_pts,
                "weights": w8,
            }
        )
        face_nets.append({"face": len(faces), "net": bot_net, "loop_uv": unit_uv})
        faces.append([24 + k, 24 + kn, kn, k])

        # Top cap panel k (outward +Z).
        top_pts = [[p[0], p[1], 10.0] for p in b] + [[p[0], p[1], 10.0] for p in h_bez]
        top_net = len(nets)
        nets.append(
            {
                "degree_u": 3,
                "degree_v": 1,
                "knots_u": ku,
                "knots_v": kv,
                "points": top_pts,
                "weights": w8,
            }
        )
        face_nets.append({"face": len(faces), "net": top_net, "loop_uv": unit_uv})
        faces.append([12 + k, 12 + kn, 36 + kn, 36 + k])

    # Three strictly convex inner planar hub polygons on bottom (-Z) and top (+Z).
    hub_polys = ([9, 10, 11, 0, 1], [7, 8, 9, 1, 2, 3], [3, 4, 5, 6, 7])
    for poly in hub_polys:
        faces.append([24 + idx for idx in reversed(poly)])
        faces.append([36 + idx for idx in poly])

    return bd.brep_solid(vertices, faces, nets, face_nets)


def _build_rational_cap(bd: Any, _p: Mapping[str, float]) -> Any:
    x_rim = 5.0 * math.sqrt(3.0)
    arc = bd.Edge.make_arc((0.0, 0.0, 0.0), 10.0, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -30.0, 90.0)
    l1 = bd.Line((0.0, 0.0, 10.0), (0.0, 0.0, -5.0))
    l2 = bd.Line((0.0, 0.0, -5.0), (x_rim, 0.0, -5.0))
    return bd.revolve(bd.Face(bd.Wire([l1, l2, arc])), axis=bd.Axis.Z)


def _build_rational_spheroid(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.scale(bd.Sphere(1.0), (6.0, 6.0, 10.0))


def _build_revolved_cubic_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    p0 = (9.0, 0.0, 0.0)
    p1 = (12.0, 0.0, 4.0)
    p2 = (9.0, 0.0, 10.0)
    p3 = (0.0, 0.0, 10.0)
    h = math.hypot(p3[0] - p0[0], p3[2] - p0[2])
    t0 = (3.0 * (p1[0] - p0[0]) / h, 0.0, 3.0 * (p1[2] - p0[2]) / h)
    t1 = (3.0 * (p3[0] - p2[0]) / h, 0.0, 3.0 * (p3[2] - p2[2]) / h)
    curve = bd.Edge.make_spline([p0, p3], tangents=(t0, t1), scale=False)
    l1 = bd.Line(p3, (0.0, 0.0, 0.0))
    l2 = bd.Line((0.0, 0.0, 0.0), p0)
    return bd.revolve(bd.Face(bd.Wire([l1, l2, curve])), axis=bd.Axis.Z)


def _build_pipe_on_planar_cubic(bd: Any, _p: Mapping[str, float]) -> Any:
    path = bd.Bezier((0.0, 0.0, 0.0), (12.0, -16.0, 0.0), (32.0, -16.0, 0.0), (44.0, 0.0, 0.0))
    section = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(12.0, -16.0, 0.0)) * bd.Circle(20.0)
    return bd.sweep(section, path)


def _build_pipe_on_twisted_cubic(bd: Any, _p: Mapping[str, float]) -> Any:
    path = bd.Bezier((0.0, 0.0, 0.0), (12.0, 16.0, 0.0), (26.0, 8.0, 0.0), (24.0, 0.0, 16.0))
    section = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(12.0, 16.0, 0.0)) * bd.Circle(8.0)
    return bd.sweep(section, path)


def _build_square_on_planar_cubic(bd: Any, _p: Mapping[str, float]) -> Any:
    path = bd.Bezier((0.0, 0.0, 0.0), (16.0, 12.0, 0.0), (18.0, 26.0, 0.0), (12.0, 34.0, 0.0))
    section = (
        bd.Plane(origin=(0.0, 0.0, 0.0), x_dir=(-0.6, 0.8, 0.0), z_dir=(0.8, 0.6, 0.0))
        * bd.Rectangle(20.0, 20.0)
    )
    return bd.sweep(section, path, stations=1200)


BUILDERS: dict[str, BuilderFn] = {
    "spline/peanut-prism": _build_peanut_prism,
    "spline/pipe-on-planar-cubic": _build_pipe_on_planar_cubic,
    "spline/pipe-on-twisted-cubic": _build_pipe_on_twisted_cubic,
    "spline/rational-cap": _build_rational_cap,
    "spline/rational-spheroid": _build_rational_spheroid,
    "spline/revolved-cubic-dome": _build_revolved_cubic_dome,
    "spline/square-on-planar-cubic": _build_square_on_planar_cubic,
}
