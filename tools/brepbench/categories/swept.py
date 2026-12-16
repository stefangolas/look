"""BRepBench ``swept`` category builders (98 cases) via clean-room ``door.py`` API."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping, Sequence

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _vsub(a: Sequence[float], b: Sequence[float]) -> tuple[float, float, float]:
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def _vadd(a: Sequence[float], b: Sequence[float]) -> tuple[float, float, float]:
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def _vcross(a: Sequence[float], b: Sequence[float]) -> tuple[float, float, float]:
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def _vdot(a: Sequence[float], b: Sequence[float]) -> float:
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def _convex_zonotope_from_parallelepiped(
    bd: Any,
    origin: Sequence[float],
    e1: Sequence[float],
    e2: Sequence[float],
    e3: Sequence[float],
    slide: Sequence[float],
) -> Any:
    """Build the 12-face convex zonotope ``P (+) [0, slide]`` via ``faceted_solid``."""
    orig = [float(c) for c in origin]
    edges = [[float(c) for c in e1], [float(c) for c in e2], [float(c) for c in e3]]
    d = [float(c) for c in slide]

    # Flip edges so slide has strictly positive coordinates in (e1, e2, e3).
    for idx in range(3):
        if _vdot(edges[idx], d) < 0.0:
            orig = list(_vadd(orig, edges[idx]))
            edges[idx] = [-c for c in edges[idx]]
    if _vdot(_vcross(edges[0], edges[1]), edges[2]) < 0.0:
        edges[0], edges[1] = edges[1], edges[0]

    def pt(a: int, b: int, c: int, s: int) -> list[float]:
        return [
            orig[k] + a * edges[0][k] + b * edges[1][k] + c * edges[2][k] + s * d[k]
            for k in range(3)
        ]

    # Collect the 14 boundary vertices (excluding interior (1,1,1,0) and (0,0,0,1)).
    vert_map: dict[tuple[int, int, int, int], int] = {}
    vertices: list[list[float]] = []

    def vid(key: tuple[int, int, int, int]) -> int:
        if key not in vert_map:
            vert_map[key] = len(vertices)
            vertices.append(pt(*key))
        return vert_map[key]

    raw_faces: list[list[tuple[int, int, int, int]]] = [
        # Three base (s = 0) faces meeting at (0, 0, 0, 0)
        [(0, 0, 0, 0), (0, 0, 1, 0), (0, 1, 1, 0), (0, 1, 0, 0)],
        [(0, 0, 0, 0), (1, 0, 0, 0), (1, 0, 1, 0), (0, 0, 1, 0)],
        [(0, 0, 0, 0), (0, 1, 0, 0), (1, 1, 0, 0), (1, 0, 0, 0)],
        # Three shifted (s = 1) faces meeting at (1, 1, 1, 1)
        [(1, 0, 0, 1), (1, 1, 0, 1), (1, 1, 1, 1), (1, 0, 1, 1)],
        [(0, 1, 0, 1), (0, 1, 1, 1), (1, 1, 1, 1), (1, 1, 0, 1)],
        [(0, 0, 1, 1), (1, 0, 1, 1), (1, 1, 1, 1), (0, 1, 1, 1)],
        # Six swept parallelogram faces
        [(0, 1, 0, 0), (1, 1, 0, 0), (1, 1, 0, 1), (0, 1, 0, 1)],
        [(0, 0, 1, 0), (1, 0, 1, 0), (1, 0, 1, 1), (0, 0, 1, 1)],
        [(1, 0, 0, 0), (1, 0, 1, 0), (1, 0, 1, 1), (1, 0, 0, 1)],
        [(0, 0, 1, 0), (0, 1, 1, 0), (0, 1, 1, 1), (0, 0, 1, 1)],
        [(1, 0, 0, 0), (1, 1, 0, 0), (1, 1, 0, 1), (1, 0, 0, 1)],
        [(0, 1, 0, 0), (0, 1, 1, 0), (0, 1, 1, 1), (0, 1, 0, 1)],
    ]

    center = [
        orig[k] + 0.5 * (edges[0][k] + edges[1][k] + edges[2][k] + d[k]) for k in range(3)
    ]
    faces: list[list[int]] = []
    for quad in raw_faces:
        idxs = [vid(k) for k in quad]
        p0, p1, p2, p3 = (vertices[i] for i in idxs)
        fc = [0.25 * (p0[k] + p1[k] + p2[k] + p3[k]) for k in range(3)]
        normal = _vcross(_vsub(p1, p0), _vsub(p2, p1))
        if _vdot(normal, _vsub(fc, center)) < 0.0:
            idxs.reverse()
        faces.append(idxs)
    return bd.faceted_solid(vertices, faces)


def _ring_sector(
    bd: Any,
    r_in: float = 8.0,
    r_out: float = 12.0,
    z_lo: float = -1.0,
    z_hi: float = 1.0,
    arc_deg: float = 60.0,
    start_deg: float = 0.0,
) -> Any:
    prof = bd.Plane.XZ * bd.Pos(0.5 * (r_in + r_out), 0.5 * (z_lo + z_hi), 0.0) * bd.Rectangle(
        r_out - r_in, z_hi - z_lo
    )
    return bd.revolve(prof, axis=bd.Axis.Z, revolution_arc=arc_deg, start_angle=start_deg)


def _bull_nose_profile_face(bd: Any, r_flat: float, r_corner: float, z_bot: float, z_top: float) -> Any:
    r_outer = r_flat + r_corner
    z_arc = z_bot + r_corner
    edges = [
        bd.Line((0.0, 0.0, z_top), (0.0, 0.0, z_bot)),
        bd.Line((0.0, 0.0, z_bot), (r_flat, 0.0, z_bot)),
        bd.Edge.make_arc((r_flat, 0.0, z_arc), r_corner, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -90.0, 0.0),
        bd.Line((r_outer, 0.0, z_arc), (r_outer, 0.0, z_top)),
        bd.Line((r_outer, 0.0, z_top), (0.0, 0.0, z_top)),
    ]
    return bd.Face(bd.Wire(edges))


def _build_ball_swung_groove(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(24.0, 24.0, 8.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MAX)).moved(
        bd.Pos(-6.0, -6.0, 0.0)
    )
    sec = bd.Plane.XZ * bd.Pos(12.0, 0.0, 0.0) * bd.Circle(3.0)
    tube = bd.sweep(sec, bd.CenterArc((0.0, 0.0, 0.0), 12.0, 0.0, 90.0))
    b1 = bd.Sphere(3.0).moved(bd.Pos(12.0, 0.0, 0.0))
    b2 = bd.Sphere(3.0).moved(bd.Pos(0.0, 12.0, 0.0))
    return block - tube - b1 - b2


def _build_bar_plunged_aslant_into_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(20.0, 10.0, 4.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN))
    bar_sweep = _convex_zonotope_from_parallelepiped(
        bd,
        origin=(6.0, 0.0, -7.0),
        e1=(8.0, 0.0, 0.0),
        e2=(0.0, 1.0, 1.0),
        e3=(0.0, -1.0, 1.0),
        slide=(2.4, 0.0, 8.0 * math.sqrt(0.91)),
    )
    return plate - bar_sweep


def _build_bar_swung_partway_into_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    sector = _ring_sector(bd)
    th0 = math.radians(-10.0)
    th1 = math.radians(30.0)
    tool = {
        "kind": "box",
        "center": _rot_pt([10.5, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "half_extents": [0.5, 0.5, 0.6],
        "x_dir": _rot_vec([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "y_dir": _rot_vec([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], th0),
        "z_dir": [0.0, 0.0, 1.0],
    }
    return sector - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": th1 - th0})


def _build_bar_turned_facing_axis(bd: Any, _p: Mapping[str, float]) -> Any:
    t20 = math.tan(math.radians(20.0))
    prof = bd.Face(
        bd.Polygon(
            (8.0, 0.0, -1.0),
            (10.0 - t20, 0.0, -1.0),
            (10.0 + t20, 0.0, 1.0),
            (8.0, 0.0, 1.0),
        )
    )
    return bd.revolve(prof, axis=bd.Axis.Z, revolution_arc=60.0)


def _build_box_slid_along_its_face(bd: Any, _p: Mapping[str, float]) -> Any:
    hex_face = bd.Face(
        bd.Polygon((0.0, 0.0), (10.0, 0.0), (18.0, 5.0), (18.0, 11.0), (8.0, 11.0), (0.0, 6.0))
    )
    return bd.extrude(hex_face, 4.0)


def _build_box_slid_aslant(bd: Any, _p: Mapping[str, float]) -> Any:
    return _convex_zonotope_from_parallelepiped(
        bd,
        origin=(0.0, 0.0, 0.0),
        e1=(10.0, 0.0, 0.0),
        e2=(0.0, 6.0, 0.0),
        e3=(0.0, 0.0, 4.0),
        slide=(8.0, 5.0, 3.0),
    )


def _build_bull_nose_along_line_arc_line(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(50.0, 50.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MAX)).moved(
        bd.Pos(-10.0, -10.0, 0.0)
    )
    prof = _bull_nose_profile_face(bd, 1.5, 0.5, -1.5, 2.0)
    end0 = bd.revolve(prof, axis=bd.Axis.Z)
    end1 = bd.revolve(prof, axis=bd.Axis.Z).moved(bd.Pos(30.0, 30.0, 0.0))
    arc_prof = bd.Face(
        bd.Wire(
            [
                bd.Line((8.0, 0.0, 2.0), (8.0, 0.0, -1.0)),
                bd.Edge.make_arc((8.5, 0.0, -1.0), 0.5, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -180.0, -90.0),
                bd.Line((8.5, 0.0, -1.5), (11.5, 0.0, -1.5)),
                bd.Edge.make_arc((11.5, 0.0, -1.0), 0.5, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -90.0, 0.0),
                bd.Line((12.0, 0.0, -1.0), (12.0, 0.0, 2.0)),
                bd.Line((12.0, 0.0, 2.0), (8.0, 0.0, 2.0)),
            ]
        )
    )
    arc_cut = bd.revolve(arc_prof, axis=bd.Axis.Z, revolution_arc=90.0, start_angle=-90.0).moved(
        bd.Pos(20.0, 10.0, 0.0)
    )

    def _straight_groove(length: float) -> Any:
        core = bd.Box(length, 3.0, 3.5, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN)).moved(
            bd.Pos(0.0, 0.0, -1.5)
        )
        upper = bd.Box(length, 4.0, 3.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN)).moved(
            bd.Pos(0.0, 0.0, -1.0)
        )
        c_pos = bd.Plane(origin=(0.0, 1.5, -1.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(
            0.5, length, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
        )
        c_neg = bd.Plane(origin=(0.0, -1.5, -1.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(
            0.5, length, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
        )
        return (core, upper, c_pos, c_neg)

    res = block - end0 - end1 - arc_cut
    for piece in _straight_groove(20.0):
        res = res - piece
    for piece in _straight_groove(20.0):
        res = res - piece.rotate(bd.Axis.Z, 90.0).moved(bd.Pos(30.0, 10.0, 0.0))
    return res


def _build_bull_nose_swung_partway_into_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    sector = _ring_sector(bd)
    ring_prof = _bull_nose_profile_face(bd, 0.7, 0.3, -0.5, 0.5)
    # Full swept outer ring in [9, 11] with bottom corner rounds around Z.
    sweep_prof = bd.Face(
        bd.Wire(
            [
                bd.Line((9.0, 0.0, 0.5), (9.0, 0.0, -0.2)),
                bd.Edge.make_arc((9.3, 0.0, -0.2), 0.3, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -180.0, -90.0),
                bd.Line((9.3, 0.0, -0.5), (10.7, 0.0, -0.5)),
                bd.Edge.make_arc((10.7, 0.0, -0.2), 0.3, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -90.0, 0.0),
                bd.Line((11.0, 0.0, -0.2), (11.0, 0.0, 0.5)),
                bd.Line((11.0, 0.0, 0.5), (9.0, 0.0, 0.5)),
            ]
        )
    )
    ring_cut = bd.revolve(sweep_prof, axis=bd.Axis.Z, revolution_arc=40.0, start_angle=-10.0)
    tool_end = bd.revolve(ring_prof, axis=bd.Axis.Z).moved(
        bd.Pos(10.0 * math.cos(math.radians(30.0)), 10.0 * math.sin(math.radians(30.0)), 0.0)
    )
    return sector - ring_cut - tool_end


def _build_core_drill_pushed_aslant_through_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(20.0, 20.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    frame = bd.Plane(origin=(0.0, 0.0, 2.0), z_dir=(math.sin(math.radians(30.0)), 0.0, math.cos(math.radians(30.0))))
    tube = frame * (bd.Cylinder(2.5, 40.0) - bd.Cylinder(1.5, 42.0))
    return plate - tube


def _build_domed_mill_swung_partway_into_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    sector = _ring_sector(bd)
    # Cap of sphere r=2 centered at (10, 0, 1.2) meets r=1 cylinder at z = 1.2 - sqrt(3).
    z_join = 1.2 - math.sqrt(3.0)
    th_join = math.degrees(math.asin(1.0 / 2.0))
    sweep_prof = bd.Face(
        bd.Wire(
            [
                bd.Line((9.0, 0.0, 3.0), (9.0, 0.0, z_join)),
                bd.Edge.make_arc(
                    (10.0, 0.0, 1.2), 2.0, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -90.0 - th_join, -90.0 + th_join
                ),
                bd.Line((11.0, 0.0, z_join), (11.0, 0.0, 3.0)),
                bd.Line((11.0, 0.0, 3.0), (9.0, 0.0, 3.0)),
            ]
        )
    )
    ring_cut = bd.revolve(sweep_prof, axis=bd.Axis.Z, revolution_arc=40.0, start_angle=-10.0)
    c_end = (10.0 * math.cos(math.radians(30.0)), 10.0 * math.sin(math.radians(30.0)))
    end_prof = bd.Face(
        bd.Wire(
            [
                bd.Line((0.0, 0.0, -0.8), (0.0, 0.0, 3.0)),
                bd.Line((0.0, 0.0, 3.0), (1.0, 0.0, 3.0)),
                bd.Line((1.0, 0.0, 3.0), (1.0, 0.0, z_join)),
                bd.Edge.make_arc(
                    (0.0, 0.0, 1.2), 2.0, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -90.0 + th_join, -90.0
                ),
            ]
        )
    )
    end_tool = bd.Pos(c_end[0], c_end[1], 0.0) * bd.revolve(end_prof, axis=bd.Axis.Z)
    return sector - ring_cut - end_tool


def _build_drill_pushed_through_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(20.0, 10.0, 4.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN))
    hole = bd.Cylinder(2.0, 12.0).moved(bd.Pos(10.0, 0.0, 2.0))
    return plate - hole


def _build_drill_swung_partway_into_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    sector = _ring_sector(bd)
    z_join = -0.8 + 1.0 / math.tan(math.radians(59.0))
    sweep_prof = bd.Face(
        bd.Polygon((9.0, 0.0, 3.0), (9.0, 0.0, z_join), (10.0, 0.0, -0.8), (11.0, 0.0, z_join), (11.0, 0.0, 3.0))
    )
    ring_cut = bd.revolve(sweep_prof, axis=bd.Axis.Z, revolution_arc=40.0, start_angle=-10.0)
    c_end = (10.0 * math.cos(math.radians(30.0)), 10.0 * math.sin(math.radians(30.0)))
    cone = bd.Cone(0.0, 1.0, z_join + 0.8, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(c_end[0], c_end[1], -0.8)
    )
    cyl = bd.Cylinder(1.0, 3.0 - z_join, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(c_end[0], c_end[1], z_join)
    )
    return sector - ring_cut - cone - cyl


def _build_drum_pushed_through_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(20.0, 10.0, 4.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN))
    slot = bd.Box(8.0, 4.0, 8.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.CENTER)).moved(
        bd.Pos(6.0, 0.0, 2.0)
    )
    return plate - slot


def _build_drum_swung_partway_into_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    sector = _ring_sector(bd)
    ring_cut = _ring_sector(bd, r_in=9.0, r_out=11.0, z_lo=-0.5, z_hi=0.5, arc_deg=40.0, start_deg=-10.0)
    drum_end = bd.Cylinder(1.0, 1.0).moved(
        bd.Pos(10.0 * math.cos(math.radians(30.0)), 10.0 * math.sin(math.radians(30.0)), 0.0)
    )
    return sector - ring_cut - drum_end


def _build_ellipsoid_pushed_aslant_through_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(30.0, 30.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    dx, dy, dz = 4.0, 3.0, 12.0
    dn = math.sqrt(dx * dx + dy * dy + dz * dz)
    u = (dx / dn, dy / dn, dz / dn)
    ref = (1.0, 0.0, 0.0) if abs(u[0]) < 0.9 else (0.0, 1.0, 0.0)
    dot_ru = _vdot(ref, u)
    e1_raw = _vsub(ref, (u[0] * dot_ru, u[1] * dot_ru, u[2] * dot_ru))
    e1_len = math.sqrt(_vdot(e1_raw, e1_raw))
    e1 = (e1_raw[0] / e1_len, e1_raw[1] / e1_len, e1_raw[2] / e1_len)
    e2 = _vcross(u, e1)

    axes2 = (9.0, 4.0, 2.25)
    m00 = sum(e1[k] * e1[k] * axes2[k] for k in range(3))
    m01 = sum(e1[k] * e2[k] * axes2[k] for k in range(3))
    m11 = sum(e2[k] * e2[k] * axes2[k] for k in range(3))
    tr = m00 + m11
    diff = m00 - m11
    disc = math.hypot(diff, 2.0 * m01)
    p = math.sqrt(0.5 * (tr + disc))
    q = math.sqrt(0.5 * (tr - disc))
    phi = 0.5 * math.atan2(2.0 * m01, diff)
    x_dir = (math.cos(phi) * e1[0] + math.sin(phi) * e2[0],
             math.cos(phi) * e1[1] + math.sin(phi) * e2[1],
             math.cos(phi) * e1[2] + math.sin(phi) * e2[2])

    shadow = bd.Plane(origin=(0.0, 0.0, 2.0), x_dir=x_dir, z_dir=u) * bd.Ellipse(p, q)
    punch = bd.extrude(shadow, 20.0, both=True)
    return plate - punch


def _build_end_mill_slid_across_block(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN))
    slot = bd.Box(30.0, 4.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(10.0, 0.0, 7.0)
    )
    return block - slot


def _build_end_mill_turned_about_line_through_end(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 5.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MAX))
    c_start = bd.Cylinder(3.0, 5.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(1.5, 0.0, -2.0)
    )
    c_end = bd.Cylinder(3.0, 5.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(1.5 * math.cos(math.radians(120.0)), 1.5 * math.sin(math.radians(120.0)), -2.0)
    )
    sector = _ring_sector(bd, r_in=0.0, r_out=4.5, z_lo=-2.0, z_hi=3.0, arc_deg=120.0, start_deg=0.0)
    return block - c_start - c_end - sector


def _build_half_drum_swung_partway_into_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    sector = _ring_sector(bd)
    notch = _ring_sector(bd, r_in=9.0, r_out=11.0, z_lo=-0.5, z_hi=0.5, arc_deg=30.0, start_deg=0.0)
    return sector - notch


def _build_pin_swung_through_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    sector = _ring_sector(bd)
    slot = bd.Box(30.0, 30.0, 1.0) & bd.Sphere(math.hypot(11.0, 0.5))
    return sector - slot


def _build_ring_lying_flat_turned_whole(bd: Any, _p: Mapping[str, float]) -> Any:
    section = bd.Plane.XZ * bd.Pos(8.0, 0.0, 0.0) * bd.SlotCenterToCenter(6.0, 2.0)
    return bd.revolve(section, axis=bd.Axis.Z, revolution_arc=360.0)


def _build_ring_slid_flat_past_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    t0 = bd.Torus(6.0, 2.0)
    t1 = bd.Torus(6.0, 2.0).moved(bd.Pos(15.0, 0.0, 0.0))
    d0 = bd.Cylinder(6.0, 4.0)
    d1 = bd.Cylinder(6.0, 4.0).moved(bd.Pos(15.0, 0.0, 0.0))
    mid = bd.Box(15.0, 12.0, 4.0).moved(bd.Pos(7.5, 0.0, 0.0))
    side_pos = bd.Cylinder(2.0, 15.0, rotation=(0.0, 90.0, 0.0)).moved(bd.Pos(7.5, 6.0, 0.0))
    side_neg = bd.Cylinder(2.0, 15.0, rotation=(0.0, 90.0, 0.0)).moved(bd.Pos(7.5, -6.0, 0.0))
    return t0 + t1 + d0 + d1 + mid + side_pos + side_neg


def _build_square_bar_on_edge_swung(bd: Any, _p: Mapping[str, float]) -> Any:
    s2 = 1.0 / math.sqrt(2.0)
    tool = {
        "kind": "box",
        "center": [6.0, 0.0, 1.5],
        "half_extents": [math.sqrt(2.0), math.sqrt(2.0), 1.5],
        "x_dir": [s2, s2, 0.0],
        "y_dir": [-s2, s2, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    return bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": math.radians(90.0)})


def _build_tilted_box_pushed_aslant_through_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(30.0, 30.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    center = (-2.0, -1.0, -8.0)
    e1 = (2.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0)
    e2 = (-2.0 / 3.0, 2.0 / 3.0, 1.0 / 3.0)
    e3 = (1.0 / 3.0, 2.0 / 3.0, -2.0 / 3.0)
    dx, dy, dz = 4.0, 2.0, 18.0
    proj_pts: list[tuple[float, float]] = []
    for s1 in (-2.0, 2.0):
        for s2 in (-1.5, 1.5):
            for s3 in (-1.0, 1.0):
                px = center[0] + s1 * e1[0] + s2 * e2[0] + s3 * e3[0]
                py = center[1] + s1 * e1[1] + s2 * e2[1] + s3 * e3[1]
                pz = center[2] + s1 * e1[2] + s2 * e2[2] + s3 * e3[2]
                t = -pz / dz
                proj_pts.append((px + t * dx, py + t * dy))

    # Andrew's monotone chain for the exact 2D convex hull (hexagon).
    pts_sorted = sorted(set(proj_pts))

    def _cross2(o: tuple[float, float], a: tuple[float, float], b: tuple[float, float]) -> float:
        return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])

    lower: list[tuple[float, float]] = []
    for p in pts_sorted:
        while len(lower) >= 2 and _cross2(lower[-2], lower[-1], p) <= 1.0e-12:
            lower.pop()
        lower.append(p)
    upper: list[tuple[float, float]] = []
    for p in reversed(pts_sorted):
        while len(upper) >= 2 and _cross2(upper[-2], upper[-1], p) <= 1.0e-12:
            upper.pop()
        upper.append(p)
    hull = lower[:-1] + upper[:-1]

    t_lo, t_hi = -2.0 / dz, 6.0 / dz
    bot_hex = bd.Face(bd.Polygon(*[(x + t_lo * dx, y + t_lo * dy, -2.0) for x, y in hull]))
    top_hex = bd.Face(bd.Polygon(*[(x + t_hi * dx, y + t_hi * dy, 6.0) for x, y in hull]))
    hole = bd.loft([bot_hex, top_hex], ruled=True)
    return plate - hole


def _build_torus_slid_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cut = bd.Cylinder(2.0, 24.0).moved(bd.Pos(5.5, 0.0, 10.0))
    return rod - cut


def _build_two_beads_slid_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    c1 = bd.Cylinder(2.0, 24.0).moved(bd.Pos(5.5, 0.0, 10.0))
    c2 = bd.Cylinder(1.5, 24.0).moved(bd.Pos(5.5, 1.5, 10.0))
    return rod - c1 - c2


def _build_v_bit_engraving_stopped(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(30.0, 20.0, 10.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MAX))
    tri = bd.Face(bd.Polygon((5.0, 0.0, -2.0), (5.0, 3.0, 1.0), (5.0, -3.0, 1.0)))
    groove = bd.extrude(tri, 15.0)
    c1 = bd.Cone(0.0, 3.0, 3.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(5.0, 0.0, -2.0)
    )
    c2 = bd.Cone(0.0, 3.0, 3.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(20.0, 0.0, -2.0)
    )
    return block - groove - c1 - c2


def _build_v_wheel_slid_across_block(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN))
    dy = 3.0 * math.tan(math.radians(30.0))
    tri = bd.Face(bd.Polygon((-1.0, 0.0, 8.0), (-1.0, dy, 11.0), (-1.0, -dy, 11.0)))
    groove = bd.extrude(tri, 22.0)
    return block - groove


def _rot_vec(v: Sequence[float], axis: Sequence[float], angle_rad: float) -> list[float]:
    ax_n = math.sqrt(sum(c * c for c in axis))
    u = [c / ax_n for c in axis]
    s, c = math.sin(angle_rad), math.cos(angle_rad)
    kv = u[0] * v[0] + u[1] * v[1] + u[2] * v[2]
    kxv = _vcross(u, v)
    return [
        v[i] * c + kxv[i] * s + u[i] * kv * (1.0 - c)
        for i in range(3)
    ]


def _rot_pt(p: Sequence[float], origin: Sequence[float], axis: Sequence[float], angle_rad: float) -> list[float]:
    rv = _rot_vec([p[i] - origin[i] for i in range(3)], axis, angle_rad)
    return [origin[i] + rv[i] for i in range(3)]


def _screw_pt(
    p: Sequence[float],
    origin: Sequence[float],
    axis: Sequence[float],
    lead: float,
    theta: float,
) -> list[float]:
    ax_n = math.sqrt(sum(c * c for c in axis))
    u = [c / ax_n for c in axis]
    rp = _rot_pt(p, origin, u, theta)
    return [rp[i] + lead * theta * u[i] for i in range(3)]


def _rod_z(bd: Any, radius: float = 5.0, z_len: float = 20.0) -> Any:
    return bd.Cylinder(radius, z_len, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))


def _tilt_basis() -> tuple[list[float], list[float], list[float]]:
    u = [2.0 / 3.0, -2.0 / 3.0, 1.0 / 3.0]
    v = [2.0 / 3.0, 1.0 / 3.0, -2.0 / 3.0]
    w = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0]
    return u, v, w


def _tilt_pt(x: float, y: float, z: float) -> list[float]:
    u, v, w = _tilt_basis()
    return [x * u[i] + y * v[i] + z * w[i] for i in range(3)]


# --- Translational Milestone 1 solid_sweep builders ---

def _build_drum_plunged_aslant_into_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(20.0, 10.0, 4.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN))
    tool = {"kind": "cylinder", "origin": [6.0, 0.0, -5.0], "axis": [1.0, 0.0, 0.0], "radius": 2.0, "height": 8.0}
    delta = [8.0 * 0.3, 0.0, 8.0 * math.sqrt(1.0 - 0.09)]
    return plate - bd.sweep_solid(tool, {"kind": "translation", "delta": delta})


def _build_bull_nose_pushed_in_at_a_lean(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(16.0, 16.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MAX))
    ax = [math.sin(math.radians(30.0)), 0.0, math.cos(math.radians(30.0))]
    tool = {
        "kind": "revolved",
        "origin": [0.0, 0.0, 4.0],
        "axis": ax,
        "profile": [
            {"kind": "line", "a": [0.0, 0.0], "b": [1.5, 0.0]},
            {"kind": "arc", "center": [1.5, 0.5], "radius": 0.5, "start_angle": -90.0, "end_angle": 0.0},
            {"kind": "line", "a": [2.0, 0.5], "b": [2.0, 3.0]},
            {"kind": "line", "a": [2.0, 3.0], "b": [0.0, 3.0]},
        ],
    }
    return block - bd.sweep_solid(tool, {"kind": "translation", "delta": [0.0, 0.0, -8.0]})


def _build_ring_pushed_in_at_a_lean(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(16.0, 16.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MAX))
    b = math.radians(35.0)
    tool = {"kind": "torus", "center": [0.0, 0.0, 4.0], "axis": [math.sin(b), 0.0, math.cos(b)], "major_radius": 3.0, "minor_radius": 1.0}
    return block - bd.sweep_solid(tool, {"kind": "translation", "delta": [0.0, 0.0, -8.0]})


def _build_ring_pushed_in_past_its_fold(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(16.0, 16.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MAX))
    b = math.radians(65.0)
    tool = {"kind": "torus", "center": [0.0, 0.0, 4.0], "axis": [math.sin(b), 0.0, math.cos(b)], "major_radius": 3.0, "minor_radius": 1.0}
    return block - bd.sweep_solid(tool, {"kind": "translation", "delta": [0.0, 0.0, -8.0]})


def _build_ring_slid_flat_short_of_its_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {"kind": "torus", "center": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "major_radius": 6.0, "minor_radius": 2.0}
    return bd.sweep_solid(tool, {"kind": "translation", "delta": [6.0, 0.0, 0.0]})


def _build_rounded_block_slid_aslant(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {
        "kind": "rounded_box",
        "center": [5.0, 3.0, 2.0],
        "half_extents": [4.0, 2.0, 1.0],
        "radius": 1.0,
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 1.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    return bd.sweep_solid(tool, {"kind": "translation", "delta": [8.0, 5.0, 3.0]})


# --- Fixed-axis rotational Milestone 1 solid_sweep builders ---

def _build_ball_on_a_leaning_stem_swung_partway(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -1.0, 1.0, 60.0, 0.0)
    th0 = math.radians(-140.0)
    th1 = math.radians(30.0)
    ax0 = [0.0, math.sin(math.radians(20.0)), math.cos(math.radians(20.0))]
    tool = {
        "kind": "ball_stem",
        "ball_center": _rot_pt([10.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "ball_radius": 0.8,
        "stem_axis": _rot_vec(ax0, [0.0, 0.0, 1.0], th0),
        "stem_radius": 0.4,
        "stem_length": 3.0,
    }
    return block - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": th1 - th0})


def _build_ball_swung_across_its_own_center_line(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {"kind": "sphere", "center": [1.0, 0.0, 0.0], "radius": 2.0}
    return bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": math.radians(120.0)})


def _build_bar_end_turned_into_a_floor(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -1.0, 1.0, 60.0, 0.0)
    b = math.radians(20.0)
    u = [math.cos(b), 0.0, -math.sin(b)]
    v = [0.0, 1.0, 0.0]
    n = [math.sin(b), 0.0, math.cos(b)]
    p5 = math.radians(5.0)
    c5, s5 = math.cos(p5), math.sin(p5)
    e_a = [c5 * u[i] + s5 * v[i] for i in range(3)]
    e_b = [-s5 * u[i] + c5 * v[i] for i in range(3)]
    center0 = [10.0, 0.0, 0.0]
    # Rectangle 0 <= a' <= 3 along e_a, -2 <= b' <= 2 along e_b, extruded 3 along n:
    ctr = [center0[i] + 1.5 * e_a[i] + 1.5 * n[i] for i in range(3)]
    th0 = math.radians(-140.0)
    th1 = math.radians(140.0)
    tool = {
        "kind": "box",
        "center": _rot_pt(ctr, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "half_extents": [1.5, 2.0, 1.5],
        "x_dir": _rot_vec(e_a, [0.0, 0.0, 1.0], th0),
        "y_dir": _rot_vec(e_b, [0.0, 0.0, 1.0], th0),
        "z_dir": _rot_vec(n, [0.0, 0.0, 1.0], th0),
    }
    return block - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": th1 - th0})


def _build_coin_turned_about_a_line_through_its_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {"kind": "cylinder", "origin": [2.0, 0.0, 0.0], "axis": [0.0, 1.0, 0.0], "radius": 2.0, "height": 0.5}
    return bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": math.radians(90.0)})


def _build_cone_spun_about_a_line_through_it(bd: Any, _p: Mapping[str, float]) -> Any:
    w = [math.cos(math.radians(30.0)), 0.0, math.sin(math.radians(30.0))]
    origin = [-2.0 * c for c in w]
    r_base = 7.0 * math.tan(math.radians(25.0))
    tool = {"kind": "cone", "origin": origin, "axis": w, "r0": 0.0, "r1": r_base, "height": 7.0}
    return bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": math.radians(150.0)})


def _build_creased_bar_turned_through_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -1.0, 1.0, 60.0, 0.0)
    b20 = math.radians(20.0)
    u = [1.0, 0.0, 0.0]
    v = [0.0, math.cos(b20), -math.sin(b20)]
    n = [0.0, math.sin(b20), math.cos(b20)]
    td = math.tan(math.radians(2.0))
    th0 = math.radians(-140.0)
    th1 = math.radians(140.0)

    def pt_uvh(a: float, b_c: float, h: float) -> list[float]:
        p = [a * u[k] + b_c * v[k] + h * n[k] for k in range(3)]
        return _rot_pt(p, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0)

    d4 = 4.0 * td
    # 0..3 bottom (h=-4), 4..7 crease (h=0), 8..11 top (h=+4)
    verts = [
        pt_uvh(10.0 + d4, -(2.0 - d4), -4.0),
        pt_uvh(13.0 - d4, -(2.0 - d4), -4.0),
        pt_uvh(13.0 - d4, 2.0 - d4, -4.0),
        pt_uvh(10.0 + d4, 2.0 - d4, -4.0),
        pt_uvh(10.0, -2.0, 0.0),
        pt_uvh(13.0, -2.0, 0.0),
        pt_uvh(13.0, 2.0, 0.0),
        pt_uvh(10.0, 2.0, 0.0),
        pt_uvh(10.0 + d4, -(2.0 - d4), 4.0),
        pt_uvh(13.0 - d4, -(2.0 - d4), 4.0),
        pt_uvh(13.0 - d4, 2.0 - d4, 4.0),
        pt_uvh(10.0 + d4, 2.0 - d4, 4.0),
    ]
    faces = [
        [0, 3, 2, 1],
        [8, 9, 10, 11],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
        [4, 5, 9, 8],
        [5, 6, 10, 9],
        [6, 7, 11, 10],
        [7, 4, 8, 11],
    ]
    tool = {"kind": "polyhedron", "vertices": verts, "faces": faces}
    return block - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": th1 - th0})


def _build_cube_spun_on_its_diagonal_inside_a_block(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(6.0, 6.0, 6.0)
    tool = {
        "kind": "box",
        "center": [0.0, 0.0, 0.0],
        "half_extents": [1.0, 1.0, 1.0],
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 1.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    s3 = 1.0 / math.sqrt(3.0)
    return block - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [s3, s3, s3], "angle_rad": math.tau})


def _build_drum_leaning_across_a_turn(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Cylinder(8.0, 5.0)
    inner = bd.Cylinder(3.0, 7.0)
    ring = outer - inner
    b25 = math.radians(25.0)
    ax = [math.sin(b25), 0.0, math.cos(b25)]
    origin = [5.0 - 1.5 * ax[0], 1.2 - 1.5 * ax[1], -1.5 * ax[2]]
    tool = {"kind": "cylinder", "origin": origin, "axis": ax, "radius": 1.0, "height": 3.0}
    return ring - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": math.radians(100.0)})


def _build_flat_ring_swung_partway_into_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -1.0, 1.0, 60.0, 0.0)
    th0 = math.radians(-140.0)
    th1 = math.radians(30.0)
    tool = {
        "kind": "torus",
        "center": _rot_pt([10.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "axis": [0.0, 0.0, 1.0],
        "major_radius": 1.0,
        "minor_radius": 0.4,
    }
    return block - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": th1 - th0})


def _build_rod_spun_about_a_line_through_it(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {"kind": "cylinder", "origin": [-3.0, 0.0, 0.0], "axis": [1.0, 0.0, 0.0], "radius": 0.5, "height": 8.0}
    return bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": math.radians(120.0)})


def _build_torus_turned_across_block(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -1.0, 1.0, 60.0, 0.0)
    b25 = math.radians(25.0)
    ax0 = [0.0, math.sin(b25), math.cos(b25)]
    th0 = math.radians(-140.0)
    th1 = math.radians(140.0)
    tool = {
        "kind": "torus",
        "center": _rot_pt([5.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "axis": _rot_vec(ax0, [0.0, 0.0, 1.0], th0),
        "major_radius": 2.5,
        "minor_radius": 2.0,
    }
    return block - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": th1 - th0})


def _build_v_wheel_turned_once_round_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    b20 = math.radians(20.0)
    ax = [0.0, math.sin(b20), math.cos(b20)]
    dz = 2.5 * math.tan(math.radians(30.0))
    tool = {
        "kind": "revolved",
        "origin": [14.0, 0.0, 10.0],
        "axis": ax,
        "profile": [
            {"kind": "line", "a": [10.0, 0.0], "b": [7.5, dz]},
            {"kind": "line", "a": [7.5, dz], "b": [7.5, -dz]},
            {"kind": "line", "a": [7.5, -dz], "b": [10.0, 0.0]},
        ],
    }
    return rod - bd.sweep_solid(tool, {"kind": "rotation", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "angle_rad": math.tau})


# --- Constant-lead helical Milestone 1 solid_sweep builders ---

def _build_ball_end_mill_screwed_across_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -2.0, 2.0, 60.0, -30.0)
    lead = 3.0 / math.tau
    th0 = math.radians(-60.0)
    th1 = math.radians(60.0)
    tool = {
        "kind": "ball_stem",
        "ball_center": _screw_pt([10.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "ball_radius": 1.0,
        "stem_axis": [0.0, 0.0, 1.0],
        "stem_radius": 1.0,
        "stem_length": 3.0,
    }
    return block - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_ball_screwed_round_a_tight_helix(bd: Any, _p: Mapping[str, float]) -> Any:
    lead = 3.0 / math.tau
    tool = {"kind": "sphere", "center": [1.5, 0.0, 0.0], "radius": 2.0}
    return bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": 2.0 * math.tau})


def _build_ball_screwed_round_a_tight_helix_on_a_tilted_axis(bd: Any, _p: Mapping[str, float]) -> Any:
    _, _, w = _tilt_basis()
    lead = 3.0 / math.tau
    tool = {"kind": "sphere", "center": _tilt_pt(1.5, 0.0, 0.0), "radius": 2.0}
    return bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": w, "lead": lead, "turn_rad": 2.0 * math.tau})


def _build_ball_thread_groove(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 4.0 / math.tau
    tool = {"kind": "sphere", "center": [5.0, 0.0, -2.0], "radius": 1.0}
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": 6.0 * math.tau})


def _build_box_screwed_inside_a_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 4.0 / math.tau
    tool = {
        "kind": "box",
        "center": [3.0, 0.0, 2.5],
        "half_extents": [0.5, 0.5, 0.5],
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 1.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": 2.0 * math.tau})


def _build_box_screwed_inside_a_tilted_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    u, v, w = _tilt_basis()
    rod = bd.Plane(origin=(0.0, 0.0, 0.0), x_dir=u, z_dir=w) * _rod_z(bd, 5.0, 20.0)
    lead = 4.0 / math.tau
    tool = {
        "kind": "box",
        "center": _tilt_pt(3.0, 0.0, 2.5),
        "half_extents": [0.5, 0.5, 0.5],
        "x_dir": u,
        "y_dir": v,
        "z_dir": w,
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": w, "lead": lead, "turn_rad": 2.0 * math.tau})


def _build_cone_point_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 6.0 / math.tau
    th0 = math.radians(-90.0)
    th1 = math.radians(1350.0)
    tool = {
        "kind": "cone",
        "origin": _screw_pt([4.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "axis": _rot_vec([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "r0": 0.0,
        "r1": 8.0 * math.tan(math.radians(30.0)),
        "height": 8.0,
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_drafted_slot_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 6.0 / math.tau
    th0 = math.radians(-90.0)
    th1 = math.radians(1350.0)
    r_tip = 1.0 - 8.0 * math.tan(math.radians(3.0))

    def mk_cone(y_c: float) -> dict[str, Any]:
        return {
            "kind": "cone",
            "origin": _screw_pt([12.0, y_c, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
            "axis": _rot_vec([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
            "r0": 1.0,
            "r1": r_tip,
            "height": 8.0,
        }

    def pt_bar(x: float, y: float, z: float) -> list[float]:
        return _screw_pt([x, y, z], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0)

    verts = [
        pt_bar(12.0, -1.5, -1.0),
        pt_bar(12.0, 1.5, -1.0),
        pt_bar(12.0, 1.5, 1.0),
        pt_bar(12.0, -1.5, 1.0),
        pt_bar(4.0, -1.5, -r_tip),
        pt_bar(4.0, 1.5, -r_tip),
        pt_bar(4.0, 1.5, r_tip),
        pt_bar(4.0, -1.5, r_tip),
    ]
    faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ]
    bar = {"kind": "polyhedron", "vertices": verts, "faces": faces}
    mot = {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0}
    return rod - bd.sweep_solid(mk_cone(1.5), mot) - bd.sweep_solid(mk_cone(-1.5), mot) - bd.sweep_solid(bar, mot)


def _build_drum_end_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 6.0 / math.tau
    th0 = math.radians(-90.0)
    th1 = math.radians(1350.0)
    tool = {
        "kind": "cylinder",
        "origin": _screw_pt([4.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "axis": _rot_vec([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "radius": 1.2,
        "height": 8.0,
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_drum_leaning_to_a_screw(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -1.0, 1.0, 60.0, 0.0)
    lead = 1.0 / math.tau
    th0 = math.radians(-140.0)
    th1 = math.radians(140.0)
    b25 = math.radians(25.0)
    ax0 = [0.0, math.sin(b25), math.cos(b25)]
    base0 = [10.0 - 1.5 * ax0[0], -1.5 * ax0[1], -1.5 * ax0[2]]
    tool = {
        "kind": "cylinder",
        "origin": _screw_pt(base0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "axis": _rot_vec(ax0, [0.0, 0.0, 1.0], th0),
        "radius": 0.8,
        "height": 3.0,
    }
    return block - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_drum_screwed_across_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -1.0, 1.0, 60.0, 0.0)
    lead = 0.5 / math.tau
    th0 = math.radians(-140.0)
    th1 = math.radians(140.0)
    tool = {
        "kind": "cylinder",
        "origin": _screw_pt([10.0, 0.0, -0.5], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "axis": [0.0, 0.0, 1.0],
        "radius": 1.0,
        "height": 1.0,
    }
    return block - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_fine_thread_with_sharp_crests(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 1.0 / math.tau
    th0 = math.radians(-180.0)
    th1 = math.radians(7380.0)
    tool = {
        "kind": "box",
        "center": _screw_pt([8.25, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "half_extents": [3.75, 8.0, 0.45],
        "x_dir": _rot_vec([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "y_dir": _rot_vec([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], th0),
        "z_dir": [0.0, 0.0, 1.0],
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_frustum_screwed_across_ring_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _ring_sector(bd, 8.0, 12.0, -1.0, 1.0, 60.0, 0.0)
    lead = 2.0 / math.tau
    th0 = math.radians(-140.0)
    th1 = math.radians(140.0)
    tool = {
        "kind": "cone",
        "origin": _screw_pt([10.0, 0.0, -0.6], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "axis": [0.0, 0.0, 1.0],
        "r0": 0.4,
        "r1": 1.0,
        "height": 2.0,
    }
    return block - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_short_bar_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 6.0 / math.tau
    th0 = math.radians(-90.0)
    th1 = math.radians(1350.0)
    tool = {
        "kind": "box",
        "center": _screw_pt([8.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "half_extents": [4.0, 1.5, 1.0],
        "x_dir": _rot_vec([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "y_dir": _rot_vec([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], th0),
        "z_dir": [0.0, 0.0, 1.0],
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_spheroid_wheel_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 30.0 / math.tau
    h_ang = math.atan(math.tau * 4.75 / 30.0)
    th0 = math.radians(-90.0)
    th1 = math.radians(330.0)
    ax_z0 = [0.0, math.cos(h_ang), -math.sin(h_ang)]
    ax_x0 = [1.0, 0.0, 0.0]
    ax_y0 = [0.0, -math.sin(h_ang), -math.cos(h_ang)]
    tool = {
        "kind": "ellipsoid",
        "center": _screw_pt([10.5, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "radii": [6.0, 6.0, 1.5],
        "x_dir": _rot_vec(ax_x0, [0.0, 0.0, 1.0], th0),
        "y_dir": _rot_vec(ax_y0, [0.0, 0.0, 1.0], th0),
        "z_dir": _rot_vec(ax_z0, [0.0, 0.0, 1.0], th0),
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_spline_bar_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 6.0 / math.tau
    th0 = math.radians(-90.0)
    th1 = math.radians(1350.0)
    pts7 = [
        [3.5, 0.0, 0.0],
        [4.5, 0.0, -1.5],
        [8.0, 0.0, -1.5],
        [12.0, 0.0, -1.0],
        [12.0, 0.0, 1.0],
        [8.0, 0.0, 1.5],
        [4.5, 0.0, 1.5],
    ]
    ctrl = pts7 + pts7[:3]
    knots = [float(k) for k in range(-3, 11)]
    spline_net = {
        "degree": 3,
        "control_points": ctrl,
        "weights": [1.0] * len(ctrl),
        "knots": knots,
    }
    tool = {
        "kind": "spline_prism",
        "spline": spline_net,
        "origin": _screw_pt([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "x_dir": _rot_vec([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "y_dir": _rot_vec([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], th0),
        "z_dir": [0.0, 0.0, 1.0],
        "y_min": -8.0,
        "y_max": 8.0,
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_square_bar_screwed_partway_up_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 6.0 / math.tau
    th0 = math.radians(-120.0)
    th1 = math.radians(600.0)
    tool = {
        "kind": "box",
        "center": _screw_pt([8.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "half_extents": [4.0, 8.0, 1.0],
        "x_dir": _rot_vec([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "y_dir": _rot_vec([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], th0),
        "z_dir": [0.0, 0.0, 1.0],
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_square_bar_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 6.0 / math.tau
    th0 = math.radians(-90.0)
    th1 = math.radians(1350.0)
    tool = {
        "kind": "box",
        "center": _screw_pt([8.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "half_extents": [4.0, 8.0, 1.0],
        "x_dir": _rot_vec([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], th0),
        "y_dir": _rot_vec([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], th0),
        "z_dir": [0.0, 0.0, 1.0],
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_tetrahedron_screwed(bd: Any, _p: Mapping[str, float]) -> Any:
    verts = [[5.0, 1.0, 1.0], [5.0, -1.0, -1.0], [3.0, 1.0, -1.0], [3.0, -1.0, 1.0]]
    faces = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]
    tool = {"kind": "polyhedron", "vertices": verts, "faces": faces}
    return bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": 5.0 / math.tau, "turn_rad": math.radians(540.0)})


def _build_torus_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 30.0 / math.tau
    h_ang = math.atan(math.tau * 5.5 / 30.0)
    th0 = math.radians(-108.0)
    th1 = math.radians(348.0)
    ax0 = [0.0, math.cos(h_ang), -math.sin(h_ang)]
    tool = {
        "kind": "torus",
        "center": _screw_pt([11.5, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "axis": _rot_vec(ax0, [0.0, 0.0, 1.0], th0),
        "major_radius": 6.0,
        "minor_radius": 2.0,
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_torus_screwed_through_a_tilted_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    u, v, w = _tilt_basis()
    rod = bd.Plane(origin=(0.0, 0.0, 0.0), x_dir=u, z_dir=w) * _rod_z(bd, 5.0, 20.0)
    lead = 30.0 / math.tau
    h_ang = math.atan(math.tau * 5.5 / 30.0)
    th0 = math.radians(-108.0)
    th1 = math.radians(348.0)
    ax0 = [math.cos(h_ang) * v[i] - math.sin(h_ang) * w[i] for i in range(3)]
    tool = {
        "kind": "torus",
        "center": _screw_pt(_tilt_pt(11.5, 0.0, 0.0), [0.0, 0.0, 0.0], w, lead, th0),
        "axis": _rot_vec(ax0, w, th0),
        "major_radius": 6.0,
        "minor_radius": 2.0,
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": w, "lead": lead, "turn_rad": th1 - th0})


def _build_v_wheel_screwed_through_rod(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = _rod_z(bd, 5.0, 20.0)
    lead = 30.0 / math.tau
    h_ang = math.atan(math.tau * 4.5 / 30.0)
    th0 = math.radians(-144.0)
    th1 = math.radians(384.0)
    ax0 = [0.0, math.cos(h_ang), -math.sin(h_ang)]
    dz = 2.5 * math.tan(math.radians(30.0))
    tool = {
        "kind": "revolved",
        "origin": _screw_pt([14.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], lead, th0),
        "axis": _rot_vec(ax0, [0.0, 0.0, 1.0], th0),
        "profile": [
            {"kind": "line", "a": [10.0, 0.0], "b": [7.5, dz]},
            {"kind": "line", "a": [7.5, dz], "b": [7.5, -dz]},
            {"kind": "line", "a": [7.5, -dz], "b": [10.0, 0.0]},
        ],
    }
    return rod - bd.sweep_solid(tool, {"kind": "helical", "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "lead": lead, "turn_rad": th1 - th0})


def _build_ball_along_spline_groove(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(42.0, 32.0, 8.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MAX)).moved(
        bd.Pos(-6.0, -6.0, 0.0)
    )
    tool = {"kind": "sphere", "center": [0.0, 0.0, 0.0], "radius": 3.0}
    motion = {
        "kind": "along_planar_bezier",
        "ctrl": [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 20.0, 0.0], [30.0, 20.0, 0.0]],
        "up": [0.0, 0.0, 1.0],
        "orient_with_tangent": False,
    }
    return block - bd.sweep_solid(tool, motion)


def _build_ball_turned_while_slid(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {"kind": "sphere", "center": [5.0, 0.0, 0.0], "radius": 1.0}
    motion = {
        "kind": "trochoidal",
        "origin": [0.0, 0.0, 0.0],
        "axis": [0.0, 0.0, 1.0],
        "turn_rad": math.pi,
        "delta": [25.0, 0.0, 0.0],
    }
    return bd.sweep_solid(tool, motion)


def _worm_thread_tool(
    origin_y: float,
    origin_z: float,
    x_min: float,
    x_max: float,
    r_at_x0: float,
    dr_dx: float,
) -> dict[str, Any]:
    return {
        "kind": "worm_thread",
        "axis_origin": [0.0, origin_y, origin_z],
        "axis_dir": [1.0, 0.0, 0.0],
        "ref_dir": [0.0, 1.0, 0.0],
        "x_min": float(x_min),
        "x_max": float(x_max),
        "r_at_x0": float(r_at_x0),
        "dr_dx": float(dr_dx),
        "half_radial_height": 2.5,
        "lead": math.tau,
        "half_axial_width": 0.5 * math.pi,
        "pressure_tan": math.tan(math.radians(20.0)),
    }


def _worm_dual_motion(
    origin_y: float,
    origin_z: float,
    t_max: float,
) -> dict[str, Any]:
    return {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, origin_y, origin_z],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": -1.0 / 30.0,
        "t_min": 0.0,
        "t_max": float(t_max),
    }


def _build_worm_wheel_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = bd.Cylinder(32.0, 12.0)
    tool = _worm_thread_tool(40.0, 0.0, -20.0, 20.0, 10.0, 0.0)
    motion = _worm_dual_motion(40.0, 0.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _build_helicon_face_gear_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (40.0, 0.0, -6.0),
            (52.0, 0.0, -6.0),
            (52.0, 0.0, 2.0),
            (40.0, 0.0, 2.0),
        )
    )
    blank = bd.revolve(prof, axis=bd.Axis.Z)
    tool = _worm_thread_tool(30.0, 10.0, 0.0, 52.0, 10.0, 0.0)
    motion = _worm_dual_motion(30.0, 10.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _build_spiroid_face_gear_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (40.0, 0.0, -9.0),
            (52.0, 0.0, -9.0),
            (52.0, 0.0, -1.7),
            (40.0, 0.0, -0.3),
        )
    )
    blank = bd.revolve(prof, axis=bd.Axis.Z)
    tool = _worm_thread_tool(30.0, 6.0, 0.0, 52.0, 6.0, math.tan(math.radians(5.0)))
    motion = _worm_dual_motion(30.0, 6.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _bevel_blank(bd: Any) -> Any:
    inv_sqrt5 = 1.0 / math.sqrt(5.0)
    s0 = 15.0 * math.sqrt(5.0)
    gx, gz = 2.0 * inv_sqrt5, 1.0 * inv_sqrt5
    dx, dz = -1.0 * inv_sqrt5, 2.0 * inv_sqrt5
    pts = [
        (s0 * gx + u * dx, 0.0, s0 * gz + u * dz)
        for u in (-2.0, 6.0)
    ] + [
        ((s0 - 10.0) * gx + u * dx, 0.0, (s0 - 10.0) * gz + u * dz)
        for u in (6.0, -2.0 * (s0 - 10.0) / s0)
    ]
    prof = bd.Face(bd.Polygon(*pts))
    return bd.revolve(prof, axis=bd.Axis.Z)


def _bevel_pinion_tooth_spec(phi_rad: float, cap_tilt_deg: float) -> dict[str, Any]:
    inv_sqrt5 = 1.0 / math.sqrt(5.0)
    s0 = 15.0 * math.sqrt(5.0)
    gx, gz = 2.0 * inv_sqrt5, 1.0 * inv_sqrt5
    dx, dz = -1.0 * inv_sqrt5, 2.0 * inv_sqrt5
    ta20 = math.tan(math.radians(20.0))
    tilt = math.radians(cap_tilt_deg)
    gtx = math.cos(tilt) * gx + math.sin(tilt) * dx
    gtz = math.cos(tilt) * gz + math.sin(tilt) * dz
    w_bot = 0.5 * math.pi - (-2.5) * ta20
    w_top = 0.5 * math.pi - 2.5 * ta20
    base_dirs = [
        (gx + (-2.5 / s0) * dx, -w_bot / s0, gz + (-2.5 / s0) * dz),
        (gx + (2.5 / s0) * dx, -w_top / s0, gz + (2.5 / s0) * dz),
        (gx + (2.5 / s0) * dx, w_top / s0, gz + (2.5 / s0) * dz),
        (gx + (-2.5 / s0) * dx, w_bot / s0, gz + (-2.5 / s0) * dz),
    ]
    cphi, sphi = math.cos(phi_rad), math.sin(phi_rad)

    def _scaled_rot(d_plane: float) -> list[list[float]]:
        out = []
        for qx, qy, qz in base_dirs:
            lam = d_plane / (qx * gtx + qz * gtz)
            px, py, pz = lam * qx, lam * qy, lam * qz
            out.append([cphi * px - sphi * py, sphi * px + cphi * py, pz])
        return out

    d_near = s0 - 12.0 if cap_tilt_deg == 0.0 else 20.5
    d_far = s0 + 2.0 if cap_tilt_deg == 0.0 else 37.0
    verts = _scaled_rot(d_near) + _scaled_rot(d_far)
    faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ]
    return {"kind": "polyhedron", "vertices": verts, "faces": faces}


def _build_hypoid_gear_cut_by_its_pinion(bd: Any, _p: Mapping[str, float]) -> Any:
    phi = math.asin(24.0 / (75.0 - 5.0 * math.sqrt(5.0)))
    blank = _bevel_blank(bd)
    tool = _bevel_pinion_tooth_spec(phi, 0.0)
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 12.0, 0.0],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 7.0 / 15.0,
        "t_min": math.radians(-70.0),
        "t_max": math.radians(70.0),
    }
    return blank - bd.sweep_solid(tool, motion)


def _build_straight_bevel_gear_cut_by_its_pinion(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = _bevel_blank(bd)
    tool = _bevel_pinion_tooth_spec(0.0, 20.0)
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 0.0, 0.0],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 0.5,
        "t_min": math.radians(-60.0),
        "t_max": math.radians(60.0),
    }
    return blank - bd.sweep_solid(tool, motion)


def _build_bull_nose_along_a_looping_spline(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(40.0, 35.0, 8.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MAX)).moved(
        bd.Pos(-10.0, -10.0, 0.0)
    )
    tool = {
        "kind": "revolved",
        "origin": [0.0, 0.0, -1.5],
        "axis": [0.0, 0.0, 1.0],
        "profile": [
            {"kind": "line", "a": [0.0, 0.0], "b": [1.5, 0.0]},
            {"kind": "arc", "center": [1.5, 0.5], "radius": 0.5, "start_angle": -90.0, "end_angle": 0.0},
            {"kind": "line", "a": [2.0, 0.5], "b": [2.0, 6.5]},
            {"kind": "line", "a": [2.0, 6.5], "b": [0.0, 6.5]},
        ],
    }
    motion = {
        "kind": "along_planar_bezier",
        "ctrl": [[0.0, 0.0, 0.0], [30.0, 20.0, 0.0], [-10.0, 20.0, 0.0], [20.0, 0.0, 0.0]],
        "up": [0.0, 0.0, 1.0],
        "orient_with_tangent": False,
    }
    return block - bd.sweep_solid(tool, motion)


def _build_coil_spring_pushed_aslant_through_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(30.0, 30.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    tool = {
        "kind": "helical_coil",
        "origin": [0.0, 0.0, -12.0],
        "axis": [0.0, 0.0, 1.0],
        "start_vec": [1.0, 0.0, 0.0],
        "helix_radius": 2.0,
        "tube_radius": 0.4,
        "pitch": 1.5,
        "turn_rad": 3.0 * math.tau,
        "spherical_caps": True,
    }
    motion = {"kind": "translation", "delta": [3.0, 1.0, 18.0]}
    return plate - bd.sweep_solid(tool, motion)


def _build_square_on_a_planet_carrier(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {
        "kind": "box",
        "center": [5.0, 0.0, 1.0],
        "half_extents": [1.0, 1.0, 1.0],
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 1.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [5.0, 0.0, 0.0],
        "axis_a_dir": [0.0, 0.0, 1.0],
        "rate_a": -3.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 1.0,
        "t_min": 0.0,
        "t_max": math.tau,
    }
    return bd.sweep_solid(tool, motion)


def _worm_thread_tool(
    origin_y: float,
    origin_z: float,
    x_min: float,
    x_max: float,
    r_at_x0: float,
    dr_dx: float,
) -> dict[str, Any]:
    return {
        "kind": "worm_thread",
        "axis_origin": [0.0, origin_y, origin_z],
        "axis_dir": [1.0, 0.0, 0.0],
        "ref_dir": [0.0, 1.0, 0.0],
        "x_min": float(x_min),
        "x_max": float(x_max),
        "r_at_x0": float(r_at_x0),
        "dr_dx": float(dr_dx),
        "half_radial_height": 2.5,
        "lead": math.tau,
        "half_axial_width": 0.5 * math.pi,
        "pressure_tan": math.tan(math.radians(20.0)),
    }


def _worm_dual_motion(
    origin_y: float,
    origin_z: float,
    t_max: float,
) -> dict[str, Any]:
    return {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, origin_y, origin_z],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": -1.0 / 30.0,
        "t_min": 0.0,
        "t_max": float(t_max),
    }


def _build_worm_wheel_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = bd.Cylinder(32.0, 12.0)
    tool = _worm_thread_tool(40.0, 0.0, -20.0, 20.0, 10.0, 0.0)
    motion = _worm_dual_motion(40.0, 0.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _build_helicon_face_gear_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (40.0, 0.0, -6.0),
            (52.0, 0.0, -6.0),
            (52.0, 0.0, 2.0),
            (40.0, 0.0, 2.0),
        )
    )
    blank = bd.revolve(prof, axis=bd.Axis.Z)
    tool = _worm_thread_tool(30.0, 10.0, 0.0, 52.0, 10.0, 0.0)
    motion = _worm_dual_motion(30.0, 10.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _build_spiroid_face_gear_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (40.0, 0.0, -9.0),
            (52.0, 0.0, -9.0),
            (52.0, 0.0, -1.7),
            (40.0, 0.0, -0.3),
        )
    )
    blank = bd.revolve(prof, axis=bd.Axis.Z)
    tool = _worm_thread_tool(30.0, 6.0, 0.0, 52.0, 6.0, math.tan(math.radians(5.0)))
    motion = _worm_dual_motion(30.0, 6.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _bevel_blank(bd: Any) -> Any:
    inv_sqrt5 = 1.0 / math.sqrt(5.0)
    s0 = 15.0 * math.sqrt(5.0)
    gx, gz = 2.0 * inv_sqrt5, 1.0 * inv_sqrt5
    dx, dz = -1.0 * inv_sqrt5, 2.0 * inv_sqrt5
    pts = [
        (s0 * gx + u * dx, 0.0, s0 * gz + u * dz)
        for u in (-2.0, 6.0)
    ] + [
        ((s0 - 10.0) * gx + u * dx, 0.0, (s0 - 10.0) * gz + u * dz)
        for u in (6.0, -2.0 * (s0 - 10.0) / s0)
    ]
    prof = bd.Face(bd.Polygon(*pts))
    return bd.revolve(prof, axis=bd.Axis.Z)


def _bevel_pinion_tooth_spec(phi_rad: float, cap_tilt_deg: float) -> dict[str, Any]:
    inv_sqrt5 = 1.0 / math.sqrt(5.0)
    s0 = 15.0 * math.sqrt(5.0)
    gx, gz = 2.0 * inv_sqrt5, 1.0 * inv_sqrt5
    dx, dz = -1.0 * inv_sqrt5, 2.0 * inv_sqrt5
    ta20 = math.tan(math.radians(20.0))
    tilt = math.radians(cap_tilt_deg)
    gtx = math.cos(tilt) * gx + math.sin(tilt) * dx
    gtz = math.cos(tilt) * gz + math.sin(tilt) * dz
    w_bot = 0.5 * math.pi - (-2.5) * ta20
    w_top = 0.5 * math.pi - 2.5 * ta20
    base_dirs = [
        (gx + (-2.5 / s0) * dx, -w_bot / s0, gz + (-2.5 / s0) * dz),
        (gx + (2.5 / s0) * dx, -w_top / s0, gz + (2.5 / s0) * dz),
        (gx + (2.5 / s0) * dx, w_top / s0, gz + (2.5 / s0) * dz),
        (gx + (-2.5 / s0) * dx, w_bot / s0, gz + (-2.5 / s0) * dz),
    ]
    cphi, sphi = math.cos(phi_rad), math.sin(phi_rad)

    def _scaled_rot(d_plane: float) -> list[list[float]]:
        out = []
        for qx, qy, qz in base_dirs:
            lam = d_plane / (qx * gtx + qz * gtz)
            px, py, pz = lam * qx, lam * qy, lam * qz
            out.append([cphi * px - sphi * py, sphi * px + cphi * py, pz])
        return out

    d_near = s0 - 12.0 if cap_tilt_deg == 0.0 else 20.5
    d_far = s0 + 2.0 if cap_tilt_deg == 0.0 else 37.0
    verts = _scaled_rot(d_near) + _scaled_rot(d_far)
    faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ]
    return {"kind": "polyhedron", "vertices": verts, "faces": faces}


def _build_hypoid_gear_cut_by_its_pinion(bd: Any, _p: Mapping[str, float]) -> Any:
    phi = math.asin(24.0 / (75.0 - 5.0 * math.sqrt(5.0)))
    blank = _bevel_blank(bd)
    tool = _bevel_pinion_tooth_spec(phi, 0.0)
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 12.0, 0.0],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 7.0 / 15.0,
        "t_min": math.radians(-70.0),
        "t_max": math.radians(70.0),
    }
    return blank - bd.sweep_solid(tool, motion)


def _build_straight_bevel_gear_cut_by_its_pinion(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = _bevel_blank(bd)
    tool = _bevel_pinion_tooth_spec(0.0, 20.0)
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 0.0, 0.0],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 0.5,
        "t_min": math.radians(-60.0),
        "t_max": math.radians(60.0),
    }
    return blank - bd.sweep_solid(tool, motion)


def _build_plus_cut_wheel(bd: Any, _p: Mapping[str, float]) -> Any:
    wheel = bd.Cylinder(40.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(-50.0, 0.0, -8.0)
    )
    poly = [
        [30.0, -4.0], [30.0, 4.0], [4.0, 4.0], [4.0, 30.0],
        [-4.0, 30.0], [-4.0, 4.0], [-30.0, 4.0], [-30.0, -4.0],
        [-4.0, -4.0], [-4.0, -30.0], [4.0, -30.0], [4.0, -4.0],
    ]
    tool = {
        "kind": "planar_polygon_prism",
        "origin": [0.0, 0.0, 0.0],
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 1.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
        "polygon": poly,
        "z_min": -10.0,
        "z_max": 0.0,
    }
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 0.0, 0.0],
        "axis_a_dir": [0.0, 0.0, 1.0],
        "rate_a": 1.0,
        "axis_b_origin": [-50.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 2.0 / 3.0,
        "t_min": 0.0,
        "t_max": 3.0 * math.pi,
    }
    return wheel - bd.sweep_solid(tool, motion)


def _build_rack_cut_tooth_space(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = bd.Pos(0.0, 0.0, 0.0) * bd.Rot(-90.0, 0.0, 0.0) * bd.Cylinder(
        22.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    ta = math.tan(math.radians(20.0))
    w18 = 0.5 * math.pi - 2.0 * ta
    w24 = 0.5 * math.pi + 4.0 * ta
    tool = {
        "kind": "planar_polygon_prism",
        "origin": [0.0, 0.0, 0.0],
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 0.0, 1.0],
        "z_dir": [0.0, 1.0, 0.0],
        "polygon": [[18.0, w18], [24.0, w24], [24.0, -w24], [18.0, -w18]],
        "z_min": -2.0,
        "z_max": 8.0,
    }
    motion = {
        "kind": "rack_roll",
        "axis_origin": [0.0, 0.0, 0.0],
        "axis_dir": [0.0, 1.0, 0.0],
        "slide_dir": [0.0, 0.0, 1.0],
        "pitch_radius": 20.0,
        "angle_min": -math.pi / 3.0,
        "angle_max": math.pi / 3.0,
    }
    return blank - bd.sweep_solid(tool, motion)


def _spline_groove_block(bd: Any) -> Any:
    return bd.Box(42.0, 32.0, 8.0).moved(bd.Location((15.0, 10.0, -4.0)))


def _build_key_carried_along_a_spline(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _spline_groove_block(bd)
    tool = {
        "kind": "box",
        "center": [0.0, 0.0, 0.5],
        "half_extents": [1.5, 0.8, 2.0],
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 1.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    motion = {
        "kind": "along_planar_bezier",
        "ctrl": [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 20.0, 0.0], [30.0, 20.0, 0.0]],
        "up": [0.0, 0.0, 1.0],
        "orient_with_tangent": True,
    }
    return block - bd.sweep_solid(tool, motion)


def _build_bull_nose_carried_along_a_spline(bd: Any, _p: Mapping[str, float]) -> Any:
    block = _spline_groove_block(bd)
    s30, c30 = 0.5, math.sqrt(3.0) * 0.5
    tool = {
        "kind": "revolved",
        "origin": [0.0, 0.0, -1.0],
        "axis": [s30, 0.0, c30],
        "profile": [
            {"kind": "line", "r0": 0.0, "z0": 0.0, "r1": 1.5, "z1": 0.0},
            {"kind": "arc", "cr": 1.5, "cz": 0.5, "radius": 0.5, "a0": -0.5 * math.pi, "a1": 0.0},
            {"kind": "line", "r0": 2.0, "z0": 0.5, "r1": 2.0, "z1": 3.0},
            {"kind": "line", "r0": 2.0, "z0": 3.0, "r1": 0.0, "z1": 3.0},
        ],
    }
    motion = {
        "kind": "along_planar_bezier",
        "ctrl": [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 20.0, 0.0], [30.0, 20.0, 0.0]],
        "up": [0.0, 0.0, 1.0],
        "orient_with_tangent": True,
    }
    return block - bd.sweep_solid(tool, motion)


def _build_square_thread_at_a_growing_lead(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    tool = {
        "kind": "box",
        "center": [0.0, -8.0, -1.48125],
        "half_extents": [4.0, 8.0, 1.0],
        "x_dir": [0.0, -1.0, 0.0],
        "y_dir": [1.0, 0.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    motion = {
        "kind": "growing_lead_helical",
        "origin": [0.0, 0.0, 0.0],
        "axis": [0.0, 0.0, 1.0],
        "lead_a": 5.85,
        "lead_b": 0.3,
        "turn_rad": math.radians(1350.0),
    }
    return rod - bd.sweep_solid(tool, motion)


def _build_square_thread_with_a_run_out(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    tool = {
        "kind": "box",
        "center": [0.0, -8.0, -1.5],
        "half_extents": [4.0, 8.0, 1.0],
        "x_dir": [0.0, -1.0, 0.0],
        "y_dir": [1.0, 0.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    motion = {
        "kind": "helical_then_translation",
        "origin": [0.0, 0.0, 0.0],
        "axis": [0.0, 0.0, 1.0],
        "lead": 6.0 / math.tau,
        "turn_rad": math.radians(990.0),
        "withdraw_delta": [-3.0, 0.0, 0.0],
    }
    return rod - bd.sweep_solid(tool, motion)


def _torus_dual_rot_solid(
    bd: Any,
    center: list[float],
    r_maj: float,
    r_min: float,
    rate_a: float,
    l_deg: float,
    a_deg: float,
    h: float,
    rate_b: float,
    t0_deg: float,
    t1_deg: float,
) -> Any:
    l_rad = math.radians(l_deg)
    a_rad = math.radians(a_deg)
    tool = {
        "kind": "torus",
        "center": center,
        "axis": [0.0, 0.0, 1.0],
        "major_radius": r_maj,
        "minor_radius": r_min,
    }
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [2.0, 0.0, 0.0],
        "axis_a_dir": [0.0, 0.0, 1.0],
        "rate_a": rate_a,
        "axis_b_origin": [0.0, h * math.cos(l_rad), h * math.sin(l_rad)],
        "axis_b_dir": [
            math.cos(a_rad),
            math.sin(a_rad) * math.cos(l_rad),
            math.sin(a_rad) * math.sin(l_rad),
        ],
        "rate_b": rate_b,
        "t_min": math.radians(t0_deg),
        "t_max": math.radians(t1_deg),
    }
    return bd.sweep_solid(tool, motion)


def _worm_thread_tool(
    origin_y: float,
    origin_z: float,
    x_min: float,
    x_max: float,
    r_at_x0: float,
    dr_dx: float,
) -> dict[str, Any]:
    return {
        "kind": "worm_thread",
        "axis_origin": [0.0, origin_y, origin_z],
        "axis_dir": [1.0, 0.0, 0.0],
        "ref_dir": [0.0, 1.0, 0.0],
        "x_min": float(x_min),
        "x_max": float(x_max),
        "r_at_x0": float(r_at_x0),
        "dr_dx": float(dr_dx),
        "half_radial_height": 2.5,
        "lead": math.tau,
        "half_axial_width": 0.5 * math.pi,
        "pressure_tan": math.tan(math.radians(20.0)),
    }


def _worm_dual_motion(
    origin_y: float,
    origin_z: float,
    t_max: float,
) -> dict[str, Any]:
    return {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, origin_y, origin_z],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": -1.0 / 30.0,
        "t_min": 0.0,
        "t_max": float(t_max),
    }


def _build_worm_wheel_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = bd.Cylinder(32.0, 12.0)
    tool = _worm_thread_tool(40.0, 0.0, -20.0, 20.0, 10.0, 0.0)
    motion = _worm_dual_motion(40.0, 0.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _build_helicon_face_gear_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (40.0, 0.0, -6.0),
            (52.0, 0.0, -6.0),
            (52.0, 0.0, 2.0),
            (40.0, 0.0, 2.0),
        )
    )
    blank = bd.revolve(prof, axis=bd.Axis.Z)
    tool = _worm_thread_tool(30.0, 10.0, 0.0, 52.0, 10.0, 0.0)
    motion = _worm_dual_motion(30.0, 10.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _build_spiroid_face_gear_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (40.0, 0.0, -9.0),
            (52.0, 0.0, -9.0),
            (52.0, 0.0, -1.7),
            (40.0, 0.0, -0.3),
        )
    )
    blank = bd.revolve(prof, axis=bd.Axis.Z)
    tool = _worm_thread_tool(30.0, 6.0, 0.0, 52.0, 6.0, math.tan(math.radians(5.0)))
    motion = _worm_dual_motion(30.0, 6.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _bevel_blank(bd: Any) -> Any:
    inv_sqrt5 = 1.0 / math.sqrt(5.0)
    s0 = 15.0 * math.sqrt(5.0)
    gx, gz = 2.0 * inv_sqrt5, 1.0 * inv_sqrt5
    dx, dz = -1.0 * inv_sqrt5, 2.0 * inv_sqrt5
    pts = [
        (s0 * gx + u * dx, 0.0, s0 * gz + u * dz)
        for u in (-2.0, 6.0)
    ] + [
        ((s0 - 10.0) * gx + u * dx, 0.0, (s0 - 10.0) * gz + u * dz)
        for u in (6.0, -2.0 * (s0 - 10.0) / s0)
    ]
    prof = bd.Face(bd.Polygon(*pts))
    return bd.revolve(prof, axis=bd.Axis.Z)


def _bevel_pinion_tooth_spec(phi_rad: float, cap_tilt_deg: float) -> dict[str, Any]:
    inv_sqrt5 = 1.0 / math.sqrt(5.0)
    s0 = 15.0 * math.sqrt(5.0)
    gx, gz = 2.0 * inv_sqrt5, 1.0 * inv_sqrt5
    dx, dz = -1.0 * inv_sqrt5, 2.0 * inv_sqrt5
    ta20 = math.tan(math.radians(20.0))
    tilt = math.radians(cap_tilt_deg)
    gtx = math.cos(tilt) * gx + math.sin(tilt) * dx
    gtz = math.cos(tilt) * gz + math.sin(tilt) * dz
    w_bot = 0.5 * math.pi - (-2.5) * ta20
    w_top = 0.5 * math.pi - 2.5 * ta20
    base_dirs = [
        (gx + (-2.5 / s0) * dx, -w_bot / s0, gz + (-2.5 / s0) * dz),
        (gx + (2.5 / s0) * dx, -w_top / s0, gz + (2.5 / s0) * dz),
        (gx + (2.5 / s0) * dx, w_top / s0, gz + (2.5 / s0) * dz),
        (gx + (-2.5 / s0) * dx, w_bot / s0, gz + (-2.5 / s0) * dz),
    ]
    cphi, sphi = math.cos(phi_rad), math.sin(phi_rad)

    def _scaled_rot(d_plane: float) -> list[list[float]]:
        out = []
        for qx, qy, qz in base_dirs:
            lam = d_plane / (qx * gtx + qz * gtz)
            px, py, pz = lam * qx, lam * qy, lam * qz
            out.append([cphi * px - sphi * py, sphi * px + cphi * py, pz])
        return out

    d_near = s0 - 12.0 if cap_tilt_deg == 0.0 else 20.5
    d_far = s0 + 2.0 if cap_tilt_deg == 0.0 else 37.0
    verts = _scaled_rot(d_near) + _scaled_rot(d_far)
    faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ]
    return {"kind": "polyhedron", "vertices": verts, "faces": faces}


def _build_hypoid_gear_cut_by_its_pinion(bd: Any, _p: Mapping[str, float]) -> Any:
    phi = math.asin(24.0 / (75.0 - 5.0 * math.sqrt(5.0)))
    blank = _bevel_blank(bd)
    tool = _bevel_pinion_tooth_spec(phi, 0.0)
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 12.0, 0.0],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 7.0 / 15.0,
        "t_min": math.radians(-70.0),
        "t_max": math.radians(70.0),
    }
    return blank - bd.sweep_solid(tool, motion)


def _build_straight_bevel_gear_cut_by_its_pinion(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = _bevel_blank(bd)
    tool = _bevel_pinion_tooth_spec(0.0, 20.0)
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 0.0, 0.0],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 0.5,
        "t_min": math.radians(-60.0),
        "t_max": math.radians(60.0),
    }
    return blank - bd.sweep_solid(tool, motion)


def _build_tumbling_torus_thin(bd: Any, _p: Mapping[str, float]) -> Any:
    return _torus_dual_rot_solid(
        bd, [3.0, 0.0, 2.0], 1.0, 0.015, 0.25, 45.0, 0.0, math.sqrt(0.5), -1.0, -75.0, 75.0
    )


def _build_tumbling_torus_half_turn(bd: Any, _p: Mapping[str, float]) -> Any:
    return _torus_dual_rot_solid(
        bd, [3.0, 0.0, 2.0], 1.0, 0.16, 0.375, 30.0, 20.0, 0.7071, -1.0, -90.0, 90.0
    )


def _build_tumbling_torus(bd: Any, _p: Mapping[str, float]) -> Any:
    return _torus_dual_rot_solid(
        bd, [3.0, 0.0, 2.0], 1.0, 0.50, 0.25, 45.0, 0.0, math.sqrt(0.5), -1.0, -75.0, 75.0
    )


def _build_tumbling_torus_full_turn(bd: Any, _p: Mapping[str, float]) -> Any:
    return _torus_dual_rot_solid(
        bd, [3.0, 0.0, 2.0], 1.0, 0.16, 0.375, 30.0, 20.0, 0.7071, -1.0, -180.0, 180.0
    )


def _build_tumbling_torus_near_orthogonal(bd: Any, _p: Mapping[str, float]) -> Any:
    return _torus_dual_rot_solid(
        bd, [2.02, 0.0, 1.0], 1.0, 0.08, 1.01, 1.0, 89.0, 0.0, -1.0, -180.0, 180.0
    )


def _build_tumbling_torus_near_orthogonal_thick(bd: Any, _p: Mapping[str, float]) -> Any:
    return _torus_dual_rot_solid(
        bd, [2.02, 0.0, 1.0], 1.0, 0.16, 1.01, 1.0, 89.0, 0.0, -1.0, -180.0, 180.0
    )


def _build_tumbling_torus_crossed_forward(bd: Any, _p: Mapping[str, float]) -> Any:
    return _torus_dual_rot_solid(
        bd, [3.0, 0.0, 2.0], 1.0, 0.22, 0.7, 45.0, 20.0, 0.7071, -1.0, -100.0, 100.0
    )


def _build_tumbling_torus_crossed_reverse(bd: Any, _p: Mapping[str, float]) -> Any:
    return _torus_dual_rot_solid(
        bd, [3.0, 0.0, 2.0], 1.0, 0.22, 0.7, 45.0, 20.0, 0.7071, 1.0, -100.0, 100.0
    )


def _build_tumbling_torus_crossed_union(bd: Any, p: Mapping[str, float]) -> Any:
    return _build_tumbling_torus_crossed_forward(bd, p) + _build_tumbling_torus_crossed_reverse(bd, p)


def _build_tumbling_torus_crossed_intersection(bd: Any, p: Mapping[str, float]) -> Any:
    return _build_tumbling_torus_crossed_forward(bd, p) & _build_tumbling_torus_crossed_reverse(bd, p)


def _build_tumbling_torus_crossed_difference(bd: Any, p: Mapping[str, float]) -> Any:
    return _build_tumbling_torus_crossed_forward(bd, p) - _build_tumbling_torus_crossed_reverse(bd, p)


def _build_ring_carried_along_a_spline(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Pos(15.0, 10.0, -4.0) * bd.Box(42.0, 32.0, 8.0)
    tool = {
        "kind": "torus",
        "center": [0.0, 0.0, 0.5],
        "axis": [0.0, 1.0, 0.0],
        "major_radius": 1.5,
        "minor_radius": 0.5,
    }
    motion = {
        "kind": "along_planar_bezier",
        "ctrl": [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 20.0, 0.0], [30.0, 20.0, 0.0]],
        "up": [0.0, 0.0, 1.0],
        "orient_with_tangent": True,
    }
    return block - bd.sweep_solid(tool, motion)


def _build_tumbling_cube(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {
        "kind": "box",
        "center": [3.0, 0.0, 2.0],
        "half_extents": [0.6, 0.6, 0.6],
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 1.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [2.0, 0.0, 0.0],
        "axis_a_dir": [0.0, 0.0, 1.0],
        "rate_a": 0.25,
        "axis_b_origin": [0.0, 0.5, 0.5],
        "axis_b_dir": [1.0, 0.0, 0.0],
        "rate_b": -1.0,
        "t_min": math.radians(-75.0),
        "t_max": math.radians(75.0),
    }
    return bd.sweep_solid(tool, motion)


def _worm_thread_tool(
    origin_y: float,
    origin_z: float,
    x_min: float,
    x_max: float,
    r_at_x0: float,
    dr_dx: float,
) -> dict[str, Any]:
    return {
        "kind": "worm_thread",
        "axis_origin": [0.0, origin_y, origin_z],
        "axis_dir": [1.0, 0.0, 0.0],
        "ref_dir": [0.0, 1.0, 0.0],
        "x_min": float(x_min),
        "x_max": float(x_max),
        "r_at_x0": float(r_at_x0),
        "dr_dx": float(dr_dx),
        "half_radial_height": 2.5,
        "lead": math.tau,
        "half_axial_width": 0.5 * math.pi,
        "pressure_tan": math.tan(math.radians(20.0)),
    }


def _worm_dual_motion(
    origin_y: float,
    origin_z: float,
    t_max: float,
) -> dict[str, Any]:
    return {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, origin_y, origin_z],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": -1.0 / 30.0,
        "t_min": 0.0,
        "t_max": float(t_max),
    }


def _build_worm_wheel_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = bd.Cylinder(32.0, 12.0)
    tool = _worm_thread_tool(40.0, 0.0, -20.0, 20.0, 10.0, 0.0)
    motion = _worm_dual_motion(40.0, 0.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _build_helicon_face_gear_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (40.0, 0.0, -6.0),
            (52.0, 0.0, -6.0),
            (52.0, 0.0, 2.0),
            (40.0, 0.0, 2.0),
        )
    )
    blank = bd.revolve(prof, axis=bd.Axis.Z)
    tool = _worm_thread_tool(30.0, 10.0, 0.0, 52.0, 10.0, 0.0)
    motion = _worm_dual_motion(30.0, 10.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _build_spiroid_face_gear_hobbed_by_its_worm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (40.0, 0.0, -9.0),
            (52.0, 0.0, -9.0),
            (52.0, 0.0, -1.7),
            (40.0, 0.0, -0.3),
        )
    )
    blank = bd.revolve(prof, axis=bd.Axis.Z)
    tool = _worm_thread_tool(30.0, 6.0, 0.0, 52.0, 6.0, math.tan(math.radians(5.0)))
    motion = _worm_dual_motion(30.0, 6.0, 30.0 * math.tau)
    return blank - bd.sweep_solid(tool, motion)


def _bevel_blank(bd: Any) -> Any:
    inv_sqrt5 = 1.0 / math.sqrt(5.0)
    s0 = 15.0 * math.sqrt(5.0)
    gx, gz = 2.0 * inv_sqrt5, 1.0 * inv_sqrt5
    dx, dz = -1.0 * inv_sqrt5, 2.0 * inv_sqrt5
    pts = [
        (s0 * gx + u * dx, 0.0, s0 * gz + u * dz)
        for u in (-2.0, 6.0)
    ] + [
        ((s0 - 10.0) * gx + u * dx, 0.0, (s0 - 10.0) * gz + u * dz)
        for u in (6.0, -2.0 * (s0 - 10.0) / s0)
    ]
    prof = bd.Face(bd.Polygon(*pts))
    return bd.revolve(prof, axis=bd.Axis.Z)


def _bevel_pinion_tooth_spec(phi_rad: float, cap_tilt_deg: float) -> dict[str, Any]:
    inv_sqrt5 = 1.0 / math.sqrt(5.0)
    s0 = 15.0 * math.sqrt(5.0)
    gx, gz = 2.0 * inv_sqrt5, 1.0 * inv_sqrt5
    dx, dz = -1.0 * inv_sqrt5, 2.0 * inv_sqrt5
    ta20 = math.tan(math.radians(20.0))
    tilt = math.radians(cap_tilt_deg)
    gtx = math.cos(tilt) * gx + math.sin(tilt) * dx
    gtz = math.cos(tilt) * gz + math.sin(tilt) * dz
    w_bot = 0.5 * math.pi - (-2.5) * ta20
    w_top = 0.5 * math.pi - 2.5 * ta20
    base_dirs = [
        (gx + (-2.5 / s0) * dx, -w_bot / s0, gz + (-2.5 / s0) * dz),
        (gx + (2.5 / s0) * dx, -w_top / s0, gz + (2.5 / s0) * dz),
        (gx + (2.5 / s0) * dx, w_top / s0, gz + (2.5 / s0) * dz),
        (gx + (-2.5 / s0) * dx, w_bot / s0, gz + (-2.5 / s0) * dz),
    ]
    cphi, sphi = math.cos(phi_rad), math.sin(phi_rad)

    def _scaled_rot(d_plane: float) -> list[list[float]]:
        out = []
        for qx, qy, qz in base_dirs:
            lam = d_plane / (qx * gtx + qz * gtz)
            px, py, pz = lam * qx, lam * qy, lam * qz
            out.append([cphi * px - sphi * py, sphi * px + cphi * py, pz])
        return out

    d_near = s0 - 12.0 if cap_tilt_deg == 0.0 else 20.5
    d_far = s0 + 2.0 if cap_tilt_deg == 0.0 else 37.0
    verts = _scaled_rot(d_near) + _scaled_rot(d_far)
    faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ]
    return {"kind": "polyhedron", "vertices": verts, "faces": faces}


def _build_hypoid_gear_cut_by_its_pinion(bd: Any, _p: Mapping[str, float]) -> Any:
    phi = math.asin(24.0 / (75.0 - 5.0 * math.sqrt(5.0)))
    blank = _bevel_blank(bd)
    tool = _bevel_pinion_tooth_spec(phi, 0.0)
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 12.0, 0.0],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 7.0 / 15.0,
        "t_min": math.radians(-70.0),
        "t_max": math.radians(70.0),
    }
    return blank - bd.sweep_solid(tool, motion)


def _build_straight_bevel_gear_cut_by_its_pinion(bd: Any, _p: Mapping[str, float]) -> Any:
    blank = _bevel_blank(bd)
    tool = _bevel_pinion_tooth_spec(0.0, 20.0)
    motion = {
        "kind": "dual_rotation",
        "axis_a_origin": [0.0, 0.0, 0.0],
        "axis_a_dir": [1.0, 0.0, 0.0],
        "rate_a": 1.0,
        "axis_b_origin": [0.0, 0.0, 0.0],
        "axis_b_dir": [0.0, 0.0, 1.0],
        "rate_b": 0.5,
        "t_min": math.radians(-60.0),
        "t_max": math.radians(60.0),
    }
    return blank - bd.sweep_solid(tool, motion)


def _refuse_solid_sweep(case_id: str, detail: str) -> BuilderFn:
    def _builder(_bd: Any, _p: Mapping[str, float]) -> Any:
        raise NotImplementedError(f"unsupported_solid_sweep (refused_by_design): {case_id}: {detail}")

    return _builder


BUILDERS: dict[str, BuilderFn] = {
    "swept/ball-along-spline-groove": _build_ball_along_spline_groove,
    "swept/ball-end-mill-screwed-across-ring-sector": _build_ball_end_mill_screwed_across_ring_sector,
    "swept/ball-on-a-leaning-stem-swung-partway": _build_ball_on_a_leaning_stem_swung_partway,
    "swept/ball-screwed-round-a-tight-helix": _build_ball_screwed_round_a_tight_helix,
    "swept/ball-screwed-round-a-tight-helix-on-a-tilted-axis": _build_ball_screwed_round_a_tight_helix_on_a_tilted_axis,
    "swept/ball-swung-across-its-own-center-line": _build_ball_swung_across_its_own_center_line,
    "swept/ball-swung-groove": _build_ball_swung_groove,
    "swept/ball-thread-groove": _build_ball_thread_groove,
    "swept/ball-turned-while-slid": _build_ball_turned_while_slid,
    "swept/bar-end-turned-into-a-floor": _build_bar_end_turned_into_a_floor,
    "swept/bar-plunged-aslant-into-plate": _build_bar_plunged_aslant_into_plate,
    "swept/bar-swung-partway-into-ring-sector": _build_bar_swung_partway_into_ring_sector,
    "swept/bar-turned-facing-the-axis": _build_bar_turned_facing_axis,
    "swept/box-screwed-inside-a-rod": _build_box_screwed_inside_a_rod,
    "swept/box-screwed-inside-a-tilted-rod": _build_box_screwed_inside_a_tilted_rod,
    "swept/box-slid-along-its-face": _build_box_slid_along_its_face,
    "swept/box-slid-aslant": _build_box_slid_aslant,
    "swept/bull-nose-along-a-looping-spline": _build_bull_nose_along_a_looping_spline,
    "swept/bull-nose-along-line-arc-line": _build_bull_nose_along_line_arc_line,
    "swept/bull-nose-carried-along-a-spline": _build_bull_nose_carried_along_a_spline,
    "swept/bull-nose-pushed-in-at-a-lean": _build_bull_nose_pushed_in_at_a_lean,
    "swept/bull-nose-swung-partway-into-ring-sector": _build_bull_nose_swung_partway_into_ring_sector,
    "swept/coil-spring-pushed-aslant-through-plate": _build_coil_spring_pushed_aslant_through_plate,
    "swept/coin-turned-about-a-line-through-its-rim": _build_coin_turned_about_a_line_through_its_rim,
    "swept/cone-point-screwed-through-rod": _build_cone_point_screwed_through_rod,
    "swept/cone-spun-about-a-line-through-it": _build_cone_spun_about_a_line_through_it,
    "swept/core-drill-pushed-aslant-through-plate": _build_core_drill_pushed_aslant_through_plate,
    "swept/creased-bar-turned-through-ring-sector": _build_creased_bar_turned_through_ring_sector,
    "swept/cube-spun-on-its-diagonal-inside-a-block": _build_cube_spun_on_its_diagonal_inside_a_block,
    "swept/domed-mill-swung-partway-into-ring-sector": _build_domed_mill_swung_partway_into_ring_sector,
    "swept/drafted-slot-screwed-through-rod": _build_drafted_slot_screwed_through_rod,
    "swept/drill-pushed-through-plate": _build_drill_pushed_through_plate,
    "swept/drill-swung-partway-into-ring-sector": _build_drill_swung_partway_into_ring_sector,
    "swept/drum-end-screwed-through-rod": _build_drum_end_screwed_through_rod,
    "swept/drum-leaning-across-a-turn": _build_drum_leaning_across_a_turn,
    "swept/drum-leaning-to-a-screw": _build_drum_leaning_to_a_screw,
    "swept/drum-plunged-aslant-into-plate": _build_drum_plunged_aslant_into_plate,
    "swept/drum-pushed-through-plate": _build_drum_pushed_through_plate,
    "swept/drum-screwed-across-ring-sector": _build_drum_screwed_across_ring_sector,
    "swept/drum-swung-partway-into-ring-sector": _build_drum_swung_partway_into_ring_sector,
    "swept/ellipsoid-pushed-aslant-through-plate": _build_ellipsoid_pushed_aslant_through_plate,
    "swept/end-mill-slid-across-block": _build_end_mill_slid_across_block,
    "swept/end-mill-turned-about-a-line-through-its-end": _build_end_mill_turned_about_line_through_end,
    "swept/fine-thread-with-sharp-crests": _build_fine_thread_with_sharp_crests,
    "swept/flat-ring-swung-partway-into-ring-sector": _build_flat_ring_swung_partway_into_ring_sector,
    "swept/frustum-screwed-across-ring-sector": _build_frustum_screwed_across_ring_sector,
    "swept/half-drum-swung-partway-into-ring-sector": _build_half_drum_swung_partway_into_ring_sector,
    "swept/helicon-face-gear-hobbed-by-its-worm": _build_helicon_face_gear_hobbed_by_its_worm,
    "swept/hypoid-gear-cut-by-its-pinion": _build_hypoid_gear_cut_by_its_pinion,
    "swept/key-carried-along-a-spline": _build_key_carried_along_a_spline,
    "swept/pin-swung-through-ring-sector": _build_pin_swung_through_ring_sector,
    "swept/plus-cut-wheel": _build_plus_cut_wheel,
    "swept/rack-cut-tooth-space": _build_rack_cut_tooth_space,
    "swept/ring-carried-along-a-spline": _build_ring_carried_along_a_spline,
    "swept/ring-lying-flat-turned-whole": _build_ring_lying_flat_turned_whole,
    "swept/ring-pushed-in-at-a-lean": _build_ring_pushed_in_at_a_lean,
    "swept/ring-pushed-in-past-its-fold": _build_ring_pushed_in_past_its_fold,
    "swept/ring-slid-flat-past-its-hole": _build_ring_slid_flat_past_hole,
    "swept/ring-slid-flat-short-of-its-hole": _build_ring_slid_flat_short_of_its_hole,
    "swept/rod-spun-about-a-line-through-it": _build_rod_spun_about_a_line_through_it,
    "swept/rounded-block-slid-aslant": _build_rounded_block_slid_aslant,
    "swept/short-bar-screwed-through-rod": _build_short_bar_screwed_through_rod,
    "swept/spheroid-wheel-screwed-through-rod": _build_spheroid_wheel_screwed_through_rod,
    "swept/spiroid-face-gear-hobbed-by-its-worm": _build_spiroid_face_gear_hobbed_by_its_worm,
    "swept/spline-bar-screwed-through-rod": _build_spline_bar_screwed_through_rod,
    "swept/square-bar-on-its-edge-swung": _build_square_bar_on_edge_swung,
    "swept/square-bar-screwed-partway-up-rod": _build_square_bar_screwed_partway_up_rod,
    "swept/square-bar-screwed-through-rod": _build_square_bar_screwed_through_rod,
    "swept/square-on-a-planet-carrier": _build_square_on_a_planet_carrier,
    "swept/square-thread-at-a-growing-lead": _build_square_thread_at_a_growing_lead,
    "swept/square-thread-with-a-run-out": _build_square_thread_with_a_run_out,
    "swept/straight-bevel-gear-cut-by-its-pinion": _build_straight_bevel_gear_cut_by_its_pinion,
    "swept/tapered-thread-turned-once-in-mesh": _refuse_solid_sweep("swept/tapered-thread-turned-once-in-mesh", "conjugate tapered worm mesh envelope is outside door.py"),
    "swept/tetrahedron-screwed": _build_tetrahedron_screwed,
    "swept/tilted-box-pushed-aslant-through-plate": _build_tilted_box_pushed_aslant_through_plate,
    "swept/torus-screwed-through-a-tilted-rod": _build_torus_screwed_through_a_tilted_rod,
    "swept/torus-screwed-through-rod": _build_torus_screwed_through_rod,
    "swept/torus-slid-through-rod": _build_torus_slid_through_rod,
    "swept/torus-turned-across-block": _build_torus_turned_across_block,
    "swept/tumbling-benchy": _refuse_solid_sweep("swept/tumbling-benchy", "general-motion tumbling solid sweep is outside door.py"),
    "swept/tumbling-cube": _build_tumbling_cube,
    "swept/tumbling-torus": _build_tumbling_torus,
    "swept/tumbling-torus-crossed-difference": _build_tumbling_torus_crossed_difference,
    "swept/tumbling-torus-crossed-forward": _build_tumbling_torus_crossed_forward,
    "swept/tumbling-torus-crossed-intersection": _build_tumbling_torus_crossed_intersection,
    "swept/tumbling-torus-crossed-reverse": _build_tumbling_torus_crossed_reverse,
    "swept/tumbling-torus-crossed-union": _build_tumbling_torus_crossed_union,
    "swept/tumbling-torus-full-turn": _build_tumbling_torus_full_turn,
    "swept/tumbling-torus-half-turn": _build_tumbling_torus_half_turn,
    "swept/tumbling-torus-near-orthogonal": _build_tumbling_torus_near_orthogonal,
    "swept/tumbling-torus-near-orthogonal-thick": _build_tumbling_torus_near_orthogonal_thick,
    "swept/tumbling-torus-thin": _build_tumbling_torus_thin,
    "swept/two-beads-slid-through-rod": _build_two_beads_slid_through_rod,
    "swept/v-bit-engraving-stopped": _build_v_bit_engraving_stopped,
    "swept/v-wheel-screwed-through-rod": _build_v_wheel_screwed_through_rod,
    "swept/v-wheel-slid-across-block": _build_v_wheel_slid_across_block,
    "swept/v-wheel-turned-once-round-rod": _build_v_wheel_turned_once_round_rod,
    "swept/worm-wheel-hobbed-by-its-worm": _build_worm_wheel_hobbed_by_its_worm,
}
