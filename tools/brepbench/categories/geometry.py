"""Clean-room BRepBench builders for the ``geometry`` category (20 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

from tools.brepbench.categories.nurbs import build_height_patch_block

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _refuse_geometry(taxon: str, case_id: str, detail: str) -> BuilderFn:
    def _builder(_bd: Any, _p: Mapping[str, float]) -> Any:
        raise NotImplementedError(f"{taxon} (refused_by_design): {case_id} ({detail})")

    return _builder


def _build_ellipsoid(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.scale(bd.Sphere(1.0), (6.0, 4.0, 3.0))


def _build_ellipsoid_half(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.split(bd.scale(bd.Sphere(1.0), (6.0, 4.0, 3.0)), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)


def _build_elliptic_cylinder(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.extrude(bd.Ellipse(5.0, 3.0), 10.0)


def _build_elliptic_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(24.0, 16.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    hole = bd.extrude(bd.Ellipse(6.0, 3.0), 12.0).moved(bd.Location((0.0, 0.0, -2.0)))
    return block - hole


def _build_high_degree_bezier_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    grid = [
        [
            [20.0 * i / 15.0, 20.0 * j / 15.0, float(4 + ((3 * i + 5 * j) % 7))]
            for j in range(16)
        ]
        for i in range(16)
    ]
    knots = [0.0] * 16 + [1.0] * 16
    return build_height_patch_block(bd, 15, 15, knots, knots, grid, cap_z=0.0)


def _build_horn_torus(bd: Any, _p: Mapping[str, float]) -> Any:
    a1 = bd.Edge.make_arc((5.0, 0.0, 0.0), 5.0, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -180.0, 0.0)
    a2 = bd.Edge.make_arc((5.0, 0.0, 0.0), 5.0, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), 0.0, 180.0)
    return bd.revolve(bd.Face(bd.Wire([a1, a2])), axis=bd.Axis.Z)


def _build_hyperboloid(bd: Any, _p: Mapping[str, float]) -> Any:
    s2 = math.sqrt(2.0)
    hyp = bd.Bezier(
        (4.0 * s2, 0.0, -6.0),
        (2.0 * s2, 0.0, 0.0),
        (4.0 * s2, 0.0, 6.0),
        weights=[1.0, s2, 1.0],
    )
    top = bd.Edge.make_line((4.0 * s2, 0.0, 6.0), (0.0, 0.0, 6.0))
    axis_line = bd.Edge.make_line((0.0, 0.0, 6.0), (0.0, 0.0, -6.0))
    bot = bd.Edge.make_line((0.0, 0.0, -6.0), (4.0 * s2, 0.0, -6.0))
    return bd.revolve(bd.Face(bd.Wire([hyp, top, axis_line, bot])), axis=bd.Axis.Z)


def _build_hyperboloid_ruled(bd: Any, _p: Mapping[str, float]) -> Any:
    """One-sheet hyperboloid ruled between radius-5 circles at z=-5 and z=5 turned 90 deg."""
    r = 5.0
    h_half = 5.0
    s = 0.5 * r
    w_arc = math.sqrt(0.5)
    knots2 = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    knots1 = [0.0, 0.0, 1.0, 1.0]
    verts = [
        [r, 0.0, -h_half], [0.0, r, -h_half], [-r, 0.0, -h_half], [0.0, -r, -h_half],
        [r, 0.0, h_half], [0.0, r, h_half], [-r, 0.0, h_half], [0.0, -r, h_half],
        [s, 0.0, -h_half], [0.0, s, -h_half], [-s, 0.0, -h_half], [0.0, -s, -h_half],
        [s, 0.0, h_half], [0.0, s, h_half], [-s, 0.0, h_half], [0.0, -s, h_half],
    ]
    quad_corners = [
        ([r, 0.0], [r, r], [0.0, r]),
        ([0.0, r], [-r, r], [-r, 0.0]),
        ([-r, 0.0], [-r, -r], [0.0, -r]),
        ([0.0, -r], [r, -r], [r, 0.0]),
    ]
    inner_pts = [[s, 0.0], [0.0, s], [-s, 0.0], [0.0, -s]]
    faces = [
        [8, 11, 10, 9],
        [12, 13, 14, 15],
    ]
    nets = []
    face_nets = []
    for q in range(4):
        qn = (q + 1) % 4
        qp = (q + 1) % 4
        qpn = (qn + 1) % 4
        p0, p1, p2 = quad_corners[q]
        tp0, tp1, tp2 = quad_corners[qp]

        fi_wall = len(faces)
        faces.append([q, qn, 4 + qpn, 4 + qp])
        wall_pts = [
            [p0[0], p0[1], -h_half], [p1[0], p1[1], -h_half], [p2[0], p2[1], -h_half],
            [tp0[0], tp0[1], h_half], [tp1[0], tp1[1], h_half], [tp2[0], tp2[1], h_half],
        ]
        wall_w = [1.0, w_arc, 1.0, 1.0, w_arc, 1.0]
        ni_wall = len(nets)
        nets.append({
            "degree_u": 2, "degree_v": 1,
            "knots_u": knots2, "knots_v": knots1,
            "points": wall_pts, "weights": wall_w,
        })
        face_nets.append({
            "face": fi_wall, "net": ni_wall,
            "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        })

        fi_bot = len(faces)
        faces.append([8 + q, 8 + qn, qn, q])
        ia, ib = inner_pts[q], inner_pts[qn]
        im = [0.5 * (ia[0] + ib[0]), 0.5 * (ia[1] + ib[1])]
        bot_pts = [
            [ia[0], ia[1], -h_half], [im[0], im[1], -h_half], [ib[0], ib[1], -h_half],
            [p0[0], p0[1], -h_half], [p1[0], p1[1], -h_half], [p2[0], p2[1], -h_half],
        ]
        cap_w = [1.0, 1.0, 1.0, 1.0, w_arc, 1.0]
        ni_bot = len(nets)
        nets.append({
            "degree_u": 2, "degree_v": 1,
            "knots_u": knots2, "knots_v": knots1,
            "points": bot_pts, "weights": cap_w,
        })
        face_nets.append({
            "face": fi_bot, "net": ni_bot,
            "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        })

        fi_top = len(faces)
        faces.append([12 + q, 4 + q, 4 + qn, 12 + qn])
        top_pts = [
            [ia[0], ia[1], h_half], [im[0], im[1], h_half], [ib[0], ib[1], h_half],
            [p0[0], p0[1], h_half], [p1[0], p1[1], h_half], [p2[0], p2[1], h_half],
        ]
        ni_top = len(nets)
        nets.append({
            "degree_u": 2, "degree_v": 1,
            "knots_u": knots2, "knots_v": knots1,
            "points": top_pts, "weights": cap_w,
        })
        face_nets.append({
            "face": fi_top, "net": ni_top,
            "loop_uv": [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        })
    return bd.brep_solid(verts, faces, nets, face_nets)


def _build_hyperboloid_of_two_sheets(bd: Any, _p: Mapping[str, float]) -> Any:
    s3 = math.sqrt(3.0)
    hyp = bd.Bezier(
        (0.0, 0.0, 3.0),
        (4.0 / s3, 0.0, 3.0),
        (4.0 * s3, 0.0, 6.0),
        weights=[1.0, 1.0, 2.0 / 3.0],
    )
    top = bd.Edge.make_line((4.0 * s3, 0.0, 6.0), (0.0, 0.0, 6.0))
    axis_line = bd.Edge.make_line((0.0, 0.0, 6.0), (0.0, 0.0, 3.0))
    return bd.revolve(bd.Face(bd.Wire([hyp, top, axis_line])), axis=bd.Axis.Z)


def _build_lemon(bd: Any, _p: Mapping[str, float]) -> Any:
    ang = math.degrees(math.acos(3.0 / 5.0))
    arc = bd.Edge.make_arc((-3.0, 0.0, 0.0), 5.0, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -ang, ang)
    chord = bd.Edge.make_line((0.0, 0.0, 4.0), (0.0, 0.0, -4.0))
    return bd.revolve(bd.Face(bd.Wire([arc, chord])), axis=bd.Axis.Z)


def _build_oblate_spheroid(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.scale(bd.Sphere(1.0), (6.0, 6.0, 3.0))


def _quad_bezier_lathe_edge(bd: Any, q0: tuple[float, float, float], q1: tuple[float, float, float], q2: tuple[float, float, float]) -> Any:
    # Exact Hermite representation of quadratic Bezier Q0-Q1-Q2 parameterized over chord length h = |Q2 - Q0|.
    h = math.sqrt((q2[0] - q0[0]) ** 2 + (q2[1] - q0[1]) ** 2 + (q2[2] - q0[2]) ** 2)
    t0 = (2.0 * (q1[0] - q0[0]) / h, 2.0 * (q1[1] - q0[1]) / h, 2.0 * (q1[2] - q0[2]) / h)
    t1 = (2.0 * (q2[0] - q1[0]) / h, 2.0 * (q2[1] - q1[1]) / h, 2.0 * (q2[2] - q1[2]) / h)
    return bd.Edge.make_spline([q0, q2], tangents=(t0, t1), scale=False)


def _build_paraboloid(bd: Any, _p: Mapping[str, float]) -> Any:
    parabola = _quad_bezier_lathe_edge(bd, (0.0, 0.0, 0.0), (4.0, 0.0, 0.0), (8.0, 0.0, 8.0))
    top = bd.Edge.make_line((8.0, 0.0, 8.0), (0.0, 0.0, 8.0))
    axis_line = bd.Edge.make_line((0.0, 0.0, 8.0), (0.0, 0.0, 0.0))
    return bd.revolve(bd.Face(bd.Wire([parabola, top, axis_line])), axis=bd.Axis.Z)


def _build_periodic_bspline_ring(bd: Any, _p: Mapping[str, float]) -> Any:
    # Uniform periodic quadratic B-spline on control square (13,0,3),(7,0,3),(7,0,-3),(13,0,-3)
    # decomposes exactly into 4 parabolic arcs joining side midpoints.
    edges = [
        _quad_bezier_lathe_edge(bd, (13.0, 0.0, 0.0), (13.0, 0.0, 3.0), (10.0, 0.0, 3.0)),
        _quad_bezier_lathe_edge(bd, (10.0, 0.0, 3.0), (7.0, 0.0, 3.0), (7.0, 0.0, 0.0)),
        _quad_bezier_lathe_edge(bd, (7.0, 0.0, 0.0), (7.0, 0.0, -3.0), (10.0, 0.0, -3.0)),
        _quad_bezier_lathe_edge(bd, (10.0, 0.0, -3.0), (13.0, 0.0, -3.0), (13.0, 0.0, 0.0)),
    ]
    return bd.revolve(bd.Face(bd.Wire(edges)), axis=bd.Axis.Z)


def _build_periodic_bspline_prism(bd: Any, _p: Mapping[str, float]) -> Any:
    edges = [
        bd.Bezier((10.0, 0.0, 0.0), (10.0, 10.0, 0.0), (0.0, 10.0, 0.0)),
        bd.Bezier((0.0, 10.0, 0.0), (-10.0, 10.0, 0.0), (-10.0, 0.0, 0.0)),
        bd.Bezier((-10.0, 0.0, 0.0), (-10.0, -10.0, 0.0), (0.0, -10.0, 0.0)),
        bd.Bezier((0.0, -10.0, 0.0), (10.0, -10.0, 0.0), (10.0, 0.0, 0.0)),
    ]
    return bd.extrude(bd.Face(bd.Wire(edges)), 10.0)


def _saddle_block(bd: Any) -> Any:
    grid = [
        [[-10.0, -10.0, 22.5], [-10.0, 10.0, -2.5]],
        [[10.0, -10.0, -2.5], [10.0, 10.0, 22.5]],
    ]
    k1 = [0.0, 0.0, 1.0, 1.0]
    return build_height_patch_block(bd, 1, 1, k1, k1, grid, cap_z=0.0)


def _build_saddle_drum(bd: Any, _p: Mapping[str, float]) -> Any:
    drum = bd.Cylinder(8.0, 30.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -2.0))
    )
    return _saddle_block(bd) & drum


def _build_saddle_drum_bored(bd: Any, _p: Mapping[str, float]) -> Any:
    bore = bd.Cylinder(3.0, 34.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -4.0))
    )
    return _build_saddle_drum(bd, {}) - bore


def _build_spindle_torus(bd: Any, _p: Mapping[str, float]) -> Any:
    ang = math.degrees(math.acos(-3.0 / 5.0))
    arc = bd.Edge.make_arc((3.0, 0.0, 0.0), 5.0, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -ang, ang)
    chord = bd.Edge.make_line((0.0, 0.0, 4.0), (0.0, 0.0, -4.0))
    return bd.revolve(bd.Face(bd.Wire([arc, chord])), axis=bd.Axis.Z)


def _build_torus_nearly_horn(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Torus(5.0, 4.99)


BUILDERS: dict[str, BuilderFn] = {
    "geometry/ellipsoid": _build_ellipsoid,
    "geometry/ellipsoid-half": _build_ellipsoid_half,
    "geometry/elliptic-cylinder": _build_elliptic_cylinder,
    "geometry/elliptic-hole": _build_elliptic_hole,
    "geometry/high-degree-bezier-dome": _build_high_degree_bezier_dome,
    "geometry/horn-torus": _build_horn_torus,
    "geometry/hyperboloid": _build_hyperboloid,
    "geometry/hyperboloid-of-two-sheets": _build_hyperboloid_of_two_sheets,
    "geometry/hyperboloid-ruled": _build_hyperboloid_ruled,
    "geometry/lemon": _build_lemon,
    "geometry/nurbs-cone": _refuse_geometry(
        "unsupported_explicit_nurbs_solid",
        "geometry/nurbs-cone",
        "explicit 9x2 NURBS cone with pole and circular base is outside door.py/brep_solid",
    ),
    "geometry/nurbs-sphere": _refuse_geometry(
        "unsupported_explicit_nurbs_solid",
        "geometry/nurbs-sphere",
        "explicit 9x5 biquadratic NURBS sphere with two poles and seam is outside door.py/brep_solid",
    ),
    "geometry/oblate-spheroid": _build_oblate_spheroid,
    "geometry/paraboloid": _build_paraboloid,
    "geometry/periodic-bspline-prism": _build_periodic_bspline_prism,
    "geometry/periodic-bspline-ring": _build_periodic_bspline_ring,
    "geometry/saddle-drum": _build_saddle_drum,
    "geometry/saddle-drum-bored": _build_saddle_drum_bored,
    "geometry/spindle-torus": _build_spindle_torus,
    "geometry/torus-nearly-horn": _build_torus_nearly_horn,
}
