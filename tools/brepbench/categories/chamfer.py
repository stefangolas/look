"""Clean-room BRepBench builders for the ``chamfer`` category (43 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _make_octahedron(bd: Any, scale: float = 10.0) -> Any:
    """Build the regular octahedron ``|x| + |y| + |z| <= scale`` via ``faceted_solid``."""
    s = float(scale)
    verts = [
        [s, 0.0, 0.0],
        [-s, 0.0, 0.0],
        [0.0, s, 0.0],
        [0.0, -s, 0.0],
        [0.0, 0.0, s],
        [0.0, 0.0, -s],
    ]
    # Outward-oriented CCW triangles.
    faces = [
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ]
    return bd.faceted_solid(verts, faces)


def _ball_in_conical_seat(bd: Any, dist: float, angle_deg: float) -> Any:
    ang_start = math.degrees(math.atan2(3.0, 4.0))
    wire = bd.Wire([
        bd.Edge.make_line((0.0, 0.0, -6.0), (8.0, 0.0, -6.0)),
        bd.Edge.make_line((8.0, 0.0, -6.0), (8.0, 0.0, 5.0)),
        bd.Edge.make_line((8.0, 0.0, 5.0), (4.0, 0.0, 3.0)),
        bd.Edge.make_arc(
            (0.0, 0.0, 0.0),
            5.0,
            (0.0, -1.0, 0.0),
            (1.0, 0.0, 0.0),
            ang_start,
            90.0,
        ),
        bd.Edge.make_line((0.0, 0.0, 5.0), (0.0, 0.0, -6.0)),
    ])
    solid = bd.revolve(bd.Face(wire), axis=bd.Axis.Z)
    edge = solid.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, 2.9, 3.1)
    ref = solid.faces().filter_by(bd.GeomType.CONE)[-1:]
    return bd.chamfer(edge, dist, angle=angle_deg, reference=ref)


def _ball_on_plate_rim(bd: Any, dist: float, angle_deg: float) -> Any:
    plate = bd.Cylinder(8.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -6.0))
    )
    solid = plate + bd.Sphere(5.0)
    edge = solid.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and abs(e.center().z) < 0.1 and (e.radius or 0.0) < 6.0
    )
    ref = solid.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.chamfer(edge, dist, angle=angle_deg, reference=ref)


def _ball_segment_rim_two_dist(bd: Any, d_flat: float, d_ball: float) -> Any:
    solid = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY.offset(3.0), keep=bd.Keep.BOTTOM)
    edge = solid.edges().filter_by(bd.GeomType.CIRCLE)[-1:]
    ref = solid.faces().filter_by(bd.GeomType.PLANE)[-1:]
    return bd.chamfer(edge, d_flat, length2=d_ball, reference=ref)


def _bored_ball_rim_two_dist(bd: Any, d_bore: float, d_ball: float) -> Any:
    solid = bd.Sphere(5.0) - bd.Cylinder(2.0, 14.0)
    edge = solid.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1:]
    ref = solid.faces().filter_by(bd.GeomType.CYLINDER)[-1:]
    return bd.chamfer(edge, d_bore, length2=d_ball, reference=ref)


def _capped_frustum_rim(bd: Any, dist: float, angle_deg: float) -> Any:
    ang_start = math.degrees(math.atan2(3.0, 4.0))
    wire = bd.Wire([
        bd.Edge.make_line((0.0, 0.0, 0.0), (2.0, 0.0, 0.0)),
        bd.Edge.make_line((2.0, 0.0, 0.0), (4.0, 0.0, 3.0)),
        bd.Edge.make_arc(
            (0.0, 0.0, 0.0),
            5.0,
            (0.0, -1.0, 0.0),
            (1.0, 0.0, 0.0),
            ang_start,
            90.0,
        ),
        bd.Edge.make_line((0.0, 0.0, 5.0), (0.0, 0.0, 0.0)),
    ])
    solid = bd.revolve(bd.Face(wire), axis=bd.Axis.Z)
    edge = solid.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1:]
    ref = solid.faces().filter_by(bd.GeomType.CONE)[-1:]
    return bd.chamfer(edge, dist, angle=angle_deg, reference=ref)


def _hemisphere_rim(bd: Any, dist: float, *, length2: float | None = None, angle_deg: float | None = None) -> Any:
    hemi = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    edge = hemi.edges().filter_by(bd.GeomType.CIRCLE)[-1:]
    ref = hemi.faces().filter_by(bd.GeomType.PLANE)[-1:]
    if angle_deg is not None:
        return bd.chamfer(edge, dist, angle=angle_deg, reference=ref)
    return bd.chamfer(edge, dist, length2=length2, reference=ref)


def _spherical_sector_rim(
    bd: Any,
    radius: float,
    half_angle_deg: float,
    dist: float,
    *,
    length2: float | None = None,
    angle_deg: float | None = None,
) -> Any:
    r = float(radius)
    ha = float(half_angle_deg)
    a_rad = math.radians(ha)
    wire = bd.Wire([
        bd.Edge.make_line((0.0, 0.0, 0.0), (r * math.sin(a_rad), 0.0, r * math.cos(a_rad))),
        bd.Edge.make_arc(
            (0.0, 0.0, 0.0),
            r,
            (0.0, -1.0, 0.0),
            (1.0, 0.0, 0.0),
            90.0 - ha,
            90.0,
        ),
        bd.Edge.make_line((0.0, 0.0, r), (0.0, 0.0, 0.0)),
    ])
    sector = bd.revolve(bd.Face(wire), axis=bd.Axis.Z)
    edge = sector.edges().filter_by(bd.GeomType.CIRCLE)[-1:]
    ref = sector.faces().filter_by(bd.GeomType.CONE)[-1:]
    if angle_deg is not None:
        return bd.chamfer(edge, float(dist), angle=float(angle_deg), reference=ref)
    return bd.chamfer(edge, float(dist), length2=float(length2), reference=ref)


def _build_ball_on_post_two_distances(bd: Any, _p: Mapping[str, float]) -> Any:
    post = bd.Cylinder(3.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    ball = bd.Sphere(5.0).moved(bd.Location((0.0, 0.0, 10.0)))
    solid = post + ball
    edge = solid.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, 5.9, 6.1)
    ref = solid.faces().filter_by(bd.GeomType.CYLINDER)[-1:]
    return bd.chamfer(edge, 2.0, length2=1.0, reference=ref)


def _build_block_ridge(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 4.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edges = box.edges().filter_by(bd.Axis.X).filter_by_position(bd.Axis.Z, 5.9, 6.1)
    return bd.chamfer(edges, 2.0)


def _build_box_top_asymmetric(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 10.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top_face = box.faces().sort_by(bd.Axis.Z)[-1]
    return bd.chamfer(top_face.edges(), 1.0, length2=2.0, reference=top_face)


def _build_cube_all_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.chamfer(box.edges(), 2.0)


def _build_cube_all_edges_mitered(bd: Any, _p: Mapping[str, float]) -> Any:
    solid = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    solid = bd.chamfer(solid.edges().filter_by(bd.Axis.Z), 2.0)
    solid = bd.chamfer(solid.edges().filter_by(bd.Axis.X), 2.0)
    solid = bd.chamfer(solid.edges().filter_by(bd.Axis.Y), 2.0)
    return solid


def _build_cylinder_rim_to_point(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    return bd.chamfer(top, 5.0)


def _build_elliptic_cylinder_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.extrude(bd.Ellipse(10.0, 6.0), 8.0)
    rim = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    return bd.chamfer(rim, 2.0)


def _build_elliptic_hole_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(30.0, 20.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    hole = bd.extrude(bd.Plane.XY.offset(-1.0) * bd.Ellipse(6.0, 3.0), 6.0)
    part = plate - hole
    rim = part.edges().filter_by(bd.GeomType.LINE, reverse=True).sort_by(bd.Axis.Z)[-1:]
    return bd.chamfer(rim, 1.0)


def _build_half_round_groove_knife_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(10.0, 10.0, 30.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    cyl = bd.Cylinder(5.0, 12.0, rotation=(90.0, 0.0, 0.0)).moved(bd.Location((5.0, 5.0, 30.0)))
    part = block - cyl
    knife_edges = part.edges().filter_by(bd.Axis.Y).sort_by(bd.Axis.Z)[-2:]
    return bd.chamfer(knife_edges, 3.0)


def _build_hole_through_post_at_plate_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(100.0, 100.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    post = bd.Cylinder(15.0, 40.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((45.0, 0.0, 0.0))
    )
    hole = bd.Cylinder(6.0, 44.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((45.0, 0.0, -2.0))
    )
    part = (plate + post) - hole
    rims = part.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.SortBy.RADIUS)[:2]
    return bd.chamfer(rims, 1.5)


def _build_l_block_inside_consumed(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (10.0, 0.0), (10.0, 3.0), (3.0, 3.0), (3.0, 10.0), (0.0, 10.0)]
    face = bd.Plane.XZ * bd.Face(bd.Polygon(pts))
    block = bd.extrude(face, -10.0)
    concave = (
        block.edges()
        .filter_by(bd.Axis.Y)
        .filter_by_position(bd.Axis.X, 2.9, 3.1)
        .filter_by_position(bd.Axis.Z, 2.9, 3.1)
    )
    return bd.chamfer(concave, 7.0)


def _build_lens_rim_two_distances(bd: Any, _p: Mapping[str, float]) -> Any:
    upper_ball = bd.Sphere(5.0).moved(bd.Location((0.0, 0.0, 3.0)))
    lower_ball = bd.Sphere(5.0).moved(bd.Location((0.0, 0.0, -3.0)))
    lens = upper_ball & lower_ball
    edge = lens.edges().filter_by(bd.GeomType.CIRCLE)[-1:]
    # Upper face is on the lower ball (z > 0).
    upper_face = lens.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.chamfer(edge, 2.0, length2=1.0, reference=upper_face)


def _build_octahedron_all_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    octa = _make_octahedron(bd, 10.0)
    return bd.chamfer(octa.edges(), math.sqrt(6.0))


def _build_octahedron_all_edges_mitered(bd: Any, _p: Mapping[str, float]) -> Any:
    octa = _make_octahedron(bd, 10.0)
    d = math.sqrt(6.0)
    solid = bd.chamfer(octa.edges().filter_by_position(bd.Axis.Z, -0.1, 0.1), d)
    solid = bd.chamfer(
        solid.edges().filter_by(
            lambda e: abs(e.center().x) < 0.1
            and abs(abs(e.center().y) + abs(e.center().z) - 10.0) < 0.1
        ),
        d,
    )
    solid = bd.chamfer(
        solid.edges().filter_by(
            lambda e: abs(e.center().y) < 0.1
            and abs(abs(e.center().x) + abs(e.center().z) - 10.0) < 0.1
        ),
        d,
    )
    return solid


def _build_sector_rim_distance_angle(bd: Any, p: Mapping[str, float]) -> Any:
    """Parameterized ``chamfer/sector-rim-distance-angle`` reading raw ``BREP_BENCH_PARAMS``."""
    return _spherical_sector_rim(
        bd,
        float(p["radius"]),
        float(p["half_angle"]),
        float(p["distance"]),
        angle_deg=float(p["angle"]),
    )


def _build_spline_boss_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    ctrl = [
        (-10.0, -5.0),
        (0.0, -7.0),
        (10.0, -5.0),
        (12.0, 4.0),
        (4.0, 7.0),
        (0.0, 3.0),
        (-4.0, 7.0),
        (-12.0, 4.0),
    ]
    n = len(ctrl)
    segs = []
    for i in range(n):
        p0 = ctrl[i]
        p1 = ctrl[(i + 1) % n]
        p2 = ctrl[(i + 2) % n]
        p3 = ctrl[(i + 3) % n]
        b0 = ((p0[0] + 4.0 * p1[0] + p2[0]) / 6.0, (p0[1] + 4.0 * p1[1] + p2[1]) / 6.0, 0.0)
        b1 = ((4.0 * p1[0] + 2.0 * p2[0]) / 6.0, (4.0 * p1[1] + 2.0 * p2[1]) / 6.0, 0.0)
        b2 = ((2.0 * p1[0] + 4.0 * p2[0]) / 6.0, (2.0 * p1[1] + 4.0 * p2[1]) / 6.0, 0.0)
        b3 = ((p1[0] + 4.0 * p2[0] + p3[0]) / 6.0, (p1[1] + 4.0 * p2[1] + p3[1]) / 6.0, 0.0)
        segs.append(bd.Bezier(b0, b1, b2, b3))
    prism = bd.extrude(bd.Face(bd.Wire(segs)), 6.0)
    top_edges = prism.edges().filter_by_position(bd.Axis.Z, 5.9, 6.1)
    return bd.chamfer(top_edges, 1.0)


def _build_variable_distance_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edge = (
        cube.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, 9.9, 10.1)
        .filter_by_position(bd.Axis.Y, 9.9, 10.1)
    )
    ref_x10 = cube.faces().sort_by(bd.Axis.X)[-1:]
    d1_0, d1_1 = (1.0, 3.0) if edge[0].start_point().z < edge[0].end_point().z else (3.0, 1.0)
    return bd.chamfer(edge, d1_0, end_length=d1_1, length2=2.0, reference=ref_x10)


def _build_variable_distance_semicircular_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cut = bd.Box(10.0, 12.0, 8.0, align=(bd.Align.MAX, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -1.0))
    )
    half = cyl - cut
    rim = half.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1:]
    d0, d1 = (1.0, 2.0) if rim[0].start_point().y < rim[0].end_point().y else (2.0, 1.0)
    return bd.chamfer(rim, d0, end_length=d1, variable=True)


_WIDE_HALF_ANGLE = math.degrees(math.acos(5.0 / 13.0))
_SPHERE_HALF_ANGLE = math.degrees(math.acos(3.0 / 5.0))
_NARROW_HALF_ANGLE = math.degrees(math.acos(4.0 / 5.0))


BUILDERS: dict[str, BuilderFn] = {
    "chamfer/ball-in-conical-seat-distance-1-angle-45": lambda bd, _p: _ball_in_conical_seat(bd, 1.0, 45.0),
    "chamfer/ball-in-conical-seat-distance-2-angle-30": lambda bd, _p: _ball_in_conical_seat(bd, 2.0, 30.0),
    "chamfer/ball-in-conical-seat-distance-3-angle-15": lambda bd, _p: _ball_in_conical_seat(bd, 3.0, 15.0),
    "chamfer/ball-on-plate-rim-distance-1-angle-50": lambda bd, _p: _ball_on_plate_rim(bd, 1.0, 50.0),
    "chamfer/ball-on-plate-rim-distance-2-angle-40": lambda bd, _p: _ball_on_plate_rim(bd, 2.0, 40.0),
    "chamfer/ball-on-plate-rim-distance-2-angle-45": lambda bd, _p: _ball_on_plate_rim(bd, 2.0, 45.0),
    "chamfer/ball-on-post-two-distances": _build_ball_on_post_two_distances,
    "chamfer/ball-segment-rim-chamfered-to-its-center": lambda bd, _p: _ball_segment_rim_two_dist(bd, 4.0, 1.0),
    "chamfer/ball-segment-rim-two-distances": lambda bd, _p: _ball_segment_rim_two_dist(bd, 2.0, 1.0),
    "chamfer/block-ridge": _build_block_ridge,
    "chamfer/bored-ball-rim-chamfered-through-its-bore": lambda bd, _p: _bored_ball_rim_two_dist(
        bd, 2.0 * math.sqrt(21.0), 1.0
    ),
    "chamfer/bored-ball-rim-two-distances": lambda bd, _p: _bored_ball_rim_two_dist(bd, 2.0, 1.0),
    "chamfer/box-top-asymmetric": _build_box_top_asymmetric,
    "chamfer/capped-frustum-rim-distance-1-angle-45": lambda bd, _p: _capped_frustum_rim(bd, 1.0, 45.0),
    "chamfer/capped-frustum-rim-distance-1-angle-60": lambda bd, _p: _capped_frustum_rim(bd, 1.0, 60.0),
    "chamfer/capped-frustum-rim-distance-2-angle-45": lambda bd, _p: _capped_frustum_rim(bd, 2.0, 45.0),
    "chamfer/cube-all-edges": _build_cube_all_edges,
    "chamfer/cube-all-edges-mitered": _build_cube_all_edges_mitered,
    "chamfer/cylinder-rim-to-point": _build_cylinder_rim_to_point,
    "chamfer/elliptic-cylinder-rim": _build_elliptic_cylinder_rim,
    "chamfer/elliptic-hole-rim": _build_elliptic_hole_rim,
    "chamfer/half-round-groove-knife-edges": _build_half_round_groove_knife_edges,
    "chamfer/hemisphere-rim-chamfered-to-its-center": lambda bd, _p: _hemisphere_rim(bd, 5.0, length2=1.0),
    "chamfer/hemisphere-rim-distance-1-angle-45": lambda bd, _p: _hemisphere_rim(bd, 1.0, angle_deg=45.0),
    "chamfer/hemisphere-rim-distance-2-angle-45": lambda bd, _p: _hemisphere_rim(bd, 2.0, angle_deg=45.0),
    "chamfer/hemisphere-rim-two-distances": lambda bd, _p: _hemisphere_rim(bd, 2.0, length2=1.0),
    "chamfer/hole-through-post-at-plate-edge": _build_hole_through_post_at_plate_edge,
    "chamfer/l-block-inside-consumed": _build_l_block_inside_consumed,
    "chamfer/lens-rim-two-distances": _build_lens_rim_two_distances,
    "chamfer/narrow-sector-rim-distance-2-angle-45": lambda bd, _p: _spherical_sector_rim(
        bd, 5.0, _NARROW_HALF_ANGLE, 2.0, angle_deg=45.0
    ),
    "chamfer/octahedron-all-edges": _build_octahedron_all_edges,
    "chamfer/octahedron-all-edges-mitered": _build_octahedron_all_edges_mitered,
    "chamfer/sector-rim-distance-angle": _build_sector_rim_distance_angle,
    "chamfer/spherical-sector-rim-distance-1-angle-45": lambda bd, _p: _spherical_sector_rim(
        bd, 5.0, _SPHERE_HALF_ANGLE, 1.0, angle_deg=45.0
    ),
    "chamfer/spherical-sector-rim-distance-2-angle-60": lambda bd, _p: _spherical_sector_rim(
        bd, 5.0, _SPHERE_HALF_ANGLE, 2.0, angle_deg=60.0
    ),
    "chamfer/spherical-sector-rim-distance-3-angle-30": lambda bd, _p: _spherical_sector_rim(
        bd, 5.0, _SPHERE_HALF_ANGLE, 3.0, angle_deg=30.0
    ),
    "chamfer/spherical-sector-rim-two-distances": lambda bd, _p: _spherical_sector_rim(
        bd, 5.0, _SPHERE_HALF_ANGLE, 2.0, length2=1.0
    ),
    "chamfer/spline-boss-rim": _build_spline_boss_rim,
    "chamfer/variable-distance-edge": _build_variable_distance_edge,
    "chamfer/variable-distance-semicircular-rim": _build_variable_distance_semicircular_rim,
    "chamfer/wide-sector-rim-distance-1-angle-45": lambda bd, _p: _spherical_sector_rim(
        bd, 5.0, _WIDE_HALF_ANGLE, 1.0, angle_deg=45.0
    ),
    "chamfer/wide-sector-rim-distance-2-angle-30": lambda bd, _p: _spherical_sector_rim(
        bd, 5.0, _WIDE_HALF_ANGLE, 2.0, angle_deg=30.0
    ),
    "chamfer/wide-sector-rim-distance-3-angle-20": lambda bd, _p: _spherical_sector_rim(
        bd, 5.0, _WIDE_HALF_ANGLE, 3.0, angle_deg=20.0
    ),
}
