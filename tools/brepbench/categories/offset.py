"""Clean-room BRepBench builders for the ``offset`` category (64 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _refuse_unsettled(detail: str) -> Any:
    raise NotImplementedError(f"unsettled_or_reference_pending (refused_by_design): {detail}")


def _ball_tipped_cone(bd: Any) -> Any:
    s5 = math.sqrt(5.0)
    ang = math.degrees(math.atan2(1.0, 2.0))
    wire = bd.Wire([
        bd.Edge.make_line((0.0, 0.0, 0.0), (6.0, 0.0, 0.0)),
        bd.Edge.make_line((6.0, 0.0, 0.0), (2.0 / s5, 0.0, 12.0 - 4.0 / s5)),
        bd.Edge.make_arc(
            (0.0, 0.0, 12.0 - s5),
            1.0,
            (0.0, -1.0, 0.0),
            (1.0, 0.0, 0.0),
            ang,
            90.0,
        ),
        bd.Edge.make_line((0.0, 0.0, 13.0 - s5), (0.0, 0.0, 0.0)),
    ])
    return bd.revolve(bd.Face(wire), axis=bd.Axis.Z)


def _oblate_spheroid(bd: Any) -> Any:
    return bd.scale(bd.Sphere(6.0), (1.0, 1.0, 0.5))


def _l_plate(bd: Any, height: float = 8.0) -> Any:
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 5.0), (5.0, 5.0), (5.0, 15.0), (0.0, 15.0)]
    return bd.extrude(bd.Face(bd.Polygon(pts)), float(height))


def _plus_plate(bd: Any, height: float) -> Any:
    pts = [
        (3.0, 0.0), (6.0, 0.0), (6.0, 3.0), (9.0, 3.0), (9.0, 6.0), (6.0, 6.0),
        (6.0, 9.0), (3.0, 9.0), (3.0, 6.0), (0.0, 6.0), (0.0, 3.0), (3.0, 3.0),
    ]
    return bd.extrude(bd.Face(bd.Polygon(pts)), float(height))


def _slant_cut_cylinder(bd: Any, angle_deg: float) -> Any:
    cyl = bd.Cylinder(3.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -10.0))
    )
    cutter = bd.Rot(0.0, -float(angle_deg), 0.0) * bd.Box(
        30.0, 30.0, 30.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    return cyl - cutter


def _make_nurbs_ball(bd: Any, radius: float = 5.0) -> Any:
    """Build a rational NURBS sphere of radius ``radius`` via 6 biquartic cube-sphere patches."""
    s2 = math.sqrt(2.0)
    s3 = math.sqrt(3.0)
    c = (s3 - 1.0) * 0.5
    d = (s2 - 1.0 - c) / (s2 + 1.0 + c)
    alpha = d / (1.0 - d)
    p0 = (s2 - 1.0) * (1.0 + alpha)
    p2 = -(s2 + 1.0) * d * (1.0 + alpha)
    binom4 = [1.0, 4.0, 6.0, 4.0, 1.0]
    m = [[0.0] * 5 for _ in range(5)]
    for k in range(5):
        poly = [0.0] * 5
        poly[0] = 1.0
        deg = 0
        for _ in range(k):
            for r in range(deg, -1, -1):
                v = poly[r]
                poly[r] = -v
                poly[r + 1] += v
            deg += 1
        for _ in range(4 - k):
            for r in range(deg, -1, -1):
                v = poly[r]
                poly[r] = v
                poly[r + 1] += v
            deg += 1
        for i in range(5):
            m[k][i] = poly[i] / binom4[i]

    def mul(a: list[list[float]], b: list[list[float]]) -> list[list[float]]:
        out = [[0.0] * 5 for _ in range(5)]
        for a1 in range(5):
            for b1 in range(5):
                v = a[a1][b1]
                if v == 0.0:
                    continue
                for a2 in range(5 - a1):
                    for b2 in range(5 - b1):
                        out[a1 + a2][b1 + b2] += v * b[a2][b2]
        return out

    p = [[0.0] * 5 for _ in range(5)]
    p[1][0] = p0
    p[1][2] = p2
    r = [[0.0] * 5 for _ in range(5)]
    r[0][1] = p0
    r[2][1] = p2
    q = [[0.0] * 5 for _ in range(5)]
    q[0][0] = 1.0
    q[2][0] = alpha
    q[0][2] = alpha
    pq, rq, qq, pp, rr = mul(p, q), mul(r, q), mul(q, q), mul(p, p), mul(r, r)
    base = [[[0.0] * 4 for _ in range(5)] for _ in range(5)]
    for i in range(5):
        for j in range(5):
            h = [0.0, 0.0, 0.0, 0.0]
            for a in range(5):
                for b in range(5):
                    w = m[a][i] * m[b][j]
                    h[0] += w * 2.0 * pq[a][b]
                    h[1] += w * 2.0 * rq[a][b]
                    h[2] += w * (qq[a][b] - pp[a][b] - rr[a][b])
                    h[3] += w * (qq[a][b] + pp[a][b] + rr[a][b])
            base[i][j] = h

    s = float(radius) / s3
    verts = [
        [-s, -s, s], [s, -s, s], [s, s, s], [-s, s, s],
        [-s, -s, -s], [s, -s, -s], [s, s, -s], [-s, s, -s],
    ]
    # Six faces of the cube-sphere, outward CCW:
    # +Z (0,1,2,3), -Z (4,7,6,5), +X (1,5,6,2), -X (0,3,7,4), +Y (3,2,6,7), -Y (0,4,5,1)
    def rot_z(pt: list[float]) -> list[float]:
        return pt

    rotations = [
        (lambda x, y, z: [x, y, z]),      # +Z
        (lambda x, y, z: [x, -y, -z]),    # -Z
        (lambda x, y, z: [z, y, -x]),     # +X
        (lambda x, y, z: [-z, y, x]),     # -X
        (lambda x, y, z: [x, z, -y]),     # +Y
        (lambda x, y, z: [x, -z, y]),     # -Y
    ]
    faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [1, 5, 6, 2],
        [0, 3, 7, 4],
        [3, 2, 6, 7],
        [0, 4, 5, 1],
    ]
    knots4 = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0]
    nets = []
    face_nets = []
    for fi, rot in enumerate(rotations):
        pts_flat = []
        ws_flat = []
        for j in range(5):
            for i in range(5):
                hx, hy, hz, hw = base[i][j]
                vx, vy, vz = rot(float(radius) * hx / hw, float(radius) * hy / hw, float(radius) * hz / hw)
                pts_flat.append([vx, vy, vz])
                ws_flat.append(hw)
        nets.append({
            "degree_u": 4,
            "degree_v": 4,
            "knots_u": knots4,
            "knots_v": knots4,
            "points": pts_flat,
            "weights": ws_flat,
        })
        face_nets.append({
            "face": fi,
            "net": fi,
            "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        })
    return bd.brep_solid(verts, faces, nets, face_nets)


def _build_ball_tipped_cone_shrunk_past_its_tip(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_ball_tipped_cone(bd), -1.5, kind=bd.Kind.ARC)


def _build_ball_tipped_cone_shrunk_twice_its_tip(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_ball_tipped_cone(bd), -2.0, kind=bd.Kind.ARC)


def _build_barrel_shrunk(bd: Any, _p: Mapping[str, float]) -> Any:
    barrel = bd.Sphere(5.0) & bd.Box(14.0, 14.0, 6.0)
    return bd.offset(barrel, -1.0, kind=bd.Kind.ARC)


def _build_blind_bored_block_grown(bd: Any, p: Mapping[str, float]) -> Any:
    """Parameterized ``offset/blind-bored-block-grown`` reading raw ``BREP_BENCH_PARAMS``."""
    length = float(p["length"])
    width = float(p["width"])
    height = float(p["height"])
    fillet = float(p["fillet"])
    diameter = float(p["diameter"])
    depth = float(p["depth"])
    growth = float(p["growth"])
    block = bd.Box(length, width, height, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    if fillet > 0.0:
        block = bd.fillet(block.edges(), fillet)
    bore = bd.Cylinder(
        0.5 * diameter, depth + 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    ).moved(bd.Location((0.0, 0.0, height - depth)))
    part = block - bore
    return bd.offset(part, growth, kind=bd.Kind.ARC)


def _build_blind_bored_block_grown_past_its_bore(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    bore = bd.Cylinder(3.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 2.0))
    )
    return bd.offset(block - bore, 4.0, kind=bd.Kind.ARC)


def _build_box_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.offset(box, 1.0, kind=bd.Kind.ARC)


def _build_box_shrunk(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.offset(box, -1.0, kind=bd.Kind.INTERSECTION)


def _build_box_with_spheroidal_cavity_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    part = bd.Box(20.0, 20.0, 20.0) - _oblate_spheroid(bd)
    return bd.offset(part, 1.0, kind=bd.Kind.ARC)


def _build_box_with_spheroidal_cavity_shrunk(bd: Any, _p: Mapping[str, float]) -> Any:
    part = bd.Box(20.0, 20.0, 20.0) - _oblate_spheroid(bd)
    return bd.offset(part, -1.0, kind=bd.Kind.ARC)


def _build_cone_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(3.0, 0.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return bd.offset(cone, 1.0, kind=bd.Kind.ARC)


def _build_cylinder_cut_at_thirty_degrees_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_slant_cut_cylinder(bd, 30.0), 1.0, kind=bd.Kind.ARC)


def _build_cylinder_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return bd.offset(cyl, 1.0, kind=bd.Kind.ARC)


def _drilled_plate(bd: Any, width: float, height: float, radius: float) -> Any:
    plate = bd.Box(width, width, height, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    bore = bd.Cylinder(radius, height + 4.0)
    return plate - bore


def _build_drilled_plate_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_drilled_plate(bd, 20.0, 4.0, 3.0), 1.0, kind=bd.Kind.ARC)


def _build_drilled_plate_grown_by_its_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_drilled_plate(bd, 20.0, 4.0, 3.0), 3.0, kind=bd.Kind.ARC)


def _build_drilled_plate_grown_past_its_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_drilled_plate(bd, 20.0, 4.0, 3.0), 4.0, kind=bd.Kind.ARC)


def _build_dumbbell_split(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [
        (0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (14.0, 4.0), (14.0, 0.0), (24.0, 0.0),
        (24.0, 10.0), (14.0, 10.0), (14.0, 6.0), (10.0, 6.0), (10.0, 10.0), (0.0, 10.0),
    ]
    plate = bd.extrude(bd.Face(bd.Polygon(pts)), 6.0)
    return bd.offset(plate, -1.5, kind=bd.Kind.ARC)


def _build_elliptic_cylinder_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.extrude(bd.Ellipse(5.0, 3.0), 10.0)
    return bd.offset(cyl, 1.0, kind=bd.Kind.ARC)


def _build_elliptic_cylinder_shrunk(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.extrude(bd.Ellipse(5.0, 3.0), 10.0)
    return bd.offset(cyl, -1.0, kind=bd.Kind.ARC)


def _build_elliptic_cylinder_shrunk_past_its_curvature(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.extrude(bd.Ellipse(5.0, 3.0), 10.0)
    return bd.offset(cyl, -2.5, kind=bd.Kind.ARC)


def _filleted_ball_on_plate(bd: Any, r_fillet: float) -> Any:
    plate = bd.Cylinder(8.0, 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -2.0))
    )
    ball = bd.Sphere(3.0).moved(bd.Location((0.0, 0.0, 1.0)))
    part = plate + ball
    root = part.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, -0.1, 0.1)
    return bd.fillet(root, float(r_fillet))


def _build_filleted_ball_on_plate_grown_past(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_filleted_ball_on_plate(bd, 1.0), 2.0, kind=bd.Kind.ARC)


def _build_filleted_ball_on_plate_grown_twice(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_filleted_ball_on_plate(bd, 1.5), 3.0, kind=bd.Kind.ARC)


def _build_filleted_blind_bore_grown_past(bd: Any, _p: Mapping[str, float]) -> Any:
    drum = bd.Cylinder(10.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    bore = bd.Cylinder(5.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 2.0))
    )
    part = drum - bore
    floor_rim = part.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, 1.9, 2.1)
    filleted = bd.fillet(floor_rim, 2.0)
    return bd.offset(filleted, 3.0, kind=bd.Kind.ARC)


def _filleted_cone_boss(bd: Any, r_fillet: float) -> Any:
    plate = bd.Cylinder(8.0, 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -2.0))
    )
    boss = bd.Cone(4.0, 1.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    part = plate + boss
    root = part.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, -0.1, 0.1)
    return bd.fillet(root, float(r_fillet))


def _build_filleted_cone_boss_grown_by(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_filleted_cone_boss(bd, 1.0), 1.0, kind=bd.Kind.ARC)


def _build_filleted_cone_boss_grown_past(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_filleted_cone_boss(bd, 1.0), 2.0, kind=bd.Kind.ARC)


def _build_filleted_cone_boss_grown_twice(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_filleted_cone_boss(bd, 1.5), 3.0, kind=bd.Kind.ARC)


def _build_filleted_post_grown_past(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Cylinder(8.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -4.0))
    )
    post = bd.Cylinder(3.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    part = plate + post
    root = part.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, -0.1, 0.1)
    filleted = bd.fillet(root, 2.0)
    return bd.offset(filleted, 3.0, kind=bd.Kind.ARC)


def _build_flanged_drum_shrunk(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (8.0, 0.0), (8.0, 2.2), (11.0, 2.2), (11.0, 3.8), (8.0, 3.8), (8.0, 6.0), (0.0, 6.0)]
    face = bd.Plane.XZ * bd.Face(bd.Polygon(pts))
    drum = bd.revolve(face, axis=bd.Axis.Z)
    return bd.offset(drum, -1.0, kind=bd.Kind.ARC)


def _build_flat_elliptic_cylinder_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.extrude(bd.Ellipse(10.0, 2.0), 10.0)
    return bd.offset(cyl, 1.0, kind=bd.Kind.ARC)


def _build_frustum_top_rounded_shrunk_past(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cone.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1:]
    rounded = bd.fillet(top, 1.5)
    return bd.offset(rounded, -2.0, kind=bd.Kind.ARC)


def _build_grooved_drum_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (10.0, 0.0), (10.0, 4.2), (7.0, 4.2), (7.0, 5.8), (10.0, 5.8), (10.0, 10.0), (0.0, 10.0)]
    face = bd.Plane.XZ * bd.Face(bd.Polygon(pts))
    drum = bd.revolve(face, axis=bd.Axis.Z)
    return bd.offset(drum, 1.0, kind=bd.Kind.ARC)


def _build_l_block_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_l_plate(bd, 8.0), 1.0, kind=bd.Kind.ARC)


def _build_l_block_grown_sharp(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_l_plate(bd, 8.0), 1.0, kind=bd.Kind.INTERSECTION)


def _build_l_block_rounded_inside_grown_past(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = _l_plate(bd, 8.0)
    inside = (
        plate.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, 4.9, 5.1)
        .filter_by_position(bd.Axis.Y, 4.9, 5.1)
    )
    rounded = bd.fillet(inside, 4.0)
    return bd.offset(rounded, 5.0, kind=bd.Kind.ARC)


def _build_l_block_shrunk(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_l_plate(bd, 8.0), -1.0, kind=bd.Kind.ARC)


def _build_napkin_ring_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    ring = bd.Sphere(5.0) - bd.Cylinder(3.0, 14.0)
    return bd.offset(ring, 1.0, kind=bd.Kind.ARC)


def _build_nurbs_ball_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_make_nurbs_ball(bd, 5.0), 2.0, kind=bd.Kind.ARC)


def _build_oblate_spheroid_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_oblate_spheroid(bd), 1.0, kind=bd.Kind.ARC)


def _build_plate_with_square_hole_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(10.0, 10.0, 2.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    hole = bd.Box(4.0, 4.0, 4.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((3.0, 3.0, -1.0))
    )
    return bd.offset(plate - hole, 1.0, kind=bd.Kind.ARC)


def _build_plus_shaped_plate_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_plus_plate(bd, 2.0), 1.0, kind=bd.Kind.ARC)


def _build_plus_shaped_plate_shrunk(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_plus_plate(bd, 4.0), -1.0, kind=bd.Kind.ARC)


def _build_pocketed_block_grown_past_its_corners(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(40.0, 30.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    pocket = bd.extrude(bd.Plane.XY.offset(4.0) * bd.RectangleRounded(20.0, 14.0, 2.0), 8.0)
    return bd.offset(block - pocket, 3.0, kind=bd.Kind.ARC)


def _build_recessed_plate_grown_past_its_recess(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(20.0, 20.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    recess = bd.Cylinder(3.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 3.0))
    )
    return bd.offset(plate - recess, 4.0, kind=bd.Kind.ARC)


def _rounded_frustum(bd: Any) -> Any:
    cone = bd.Cone(6.0, 3.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return bd.fillet(cone.edges().filter_by(bd.GeomType.CIRCLE), 1.5)


def _build_rounded_frustum_shrunk_past(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_rounded_frustum(bd), -2.0, kind=bd.Kind.ARC)


def _build_rounded_frustum_shrunk_to_stub(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_rounded_frustum(bd), -2.5, kind=bd.Kind.ARC)


def _build_rounded_hemisphere_shrunk_past(bd: Any, _p: Mapping[str, float]) -> Any:
    hemi = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    rounded = bd.fillet(hemi.edges().filter_by(bd.GeomType.CIRCLE), 1.0)
    return bd.offset(rounded, -1.5, kind=bd.Kind.ARC)


def _rounded_puck(bd: Any) -> Any:
    cyl = bd.Cylinder(6.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return bd.fillet(cyl.edges().filter_by(bd.GeomType.CIRCLE), 2.0)


def _build_rounded_puck_shrunk_by(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_rounded_puck(bd), -2.0, kind=bd.Kind.ARC)


def _build_rounded_puck_shrunk_past(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_rounded_puck(bd), -3.0, kind=bd.Kind.ARC)


def _build_square_pocketed_block_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    pocket = bd.Box(8.0, 8.0, 4.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((6.0, 6.0, 3.0))
    )
    return bd.offset(block - pocket, 1.0, kind=bd.Kind.ARC)


def _build_star_prism_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = []
    for i in range(10):
        ang = math.radians(90.0 + 36.0 * i)
        rad = 10.0 if (i % 2 == 0) else 5.0
        pts.append((rad * math.cos(ang), rad * math.sin(ang)))
    star = bd.extrude(bd.Face(bd.Polygon(pts)), 2.0)
    return bd.offset(star, 0.5, kind=bd.Kind.ARC)


def _build_tetrahedron_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    verts = [
        [3.0, 3.0, 3.0],
        [3.0, -3.0, -3.0],
        [-3.0, 3.0, -3.0],
        [-3.0, -3.0, 3.0],
    ]
    faces = [
        [0, 1, 2],
        [0, 3, 1],
        [0, 2, 3],
        [1, 3, 2],
    ]
    tet = bd.faceted_solid(verts, faces)
    return bd.offset(tet, 1.0, kind=bd.Kind.ARC)


def _build_torus_grown_past_its_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(bd.Torus(4.0, 2.0), 3.0, kind=bd.Kind.ARC)


def _build_torus_grown_to_its_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(bd.Torus(4.0, 2.0), 2.0, kind=bd.Kind.ARC)


def _build_torus_shrunk(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(bd.Torus(10.0, 3.0), -1.5, kind=bd.Kind.ARC)


def _turned_post_rounded(bd: Any) -> Any:
    cyl = bd.Cylinder(5.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cone = bd.Cone(5.0, 2.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 6.0))
    )
    part = cyl + cone
    shoulder = part.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, 5.9, 6.1)
    return bd.fillet(shoulder, 1.0)


def _build_turned_post_shrunk_past(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_turned_post_rounded(bd), -1.5, kind=bd.Kind.ARC)


def _build_turned_post_shrunk_twice_past(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_turned_post_rounded(bd), -2.0, kind=bd.Kind.ARC)


def _build_u_shaped_plate_grown(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (6.0, 9.0), (6.0, 3.0), (3.0, 3.0), (3.0, 9.0), (0.0, 9.0)]
    plate = bd.extrude(bd.Face(bd.Polygon(pts)), 2.0)
    return bd.offset(plate, 1.0, kind=bd.Kind.ARC)


def _build_wide_hole_plate_grown_by_its_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.offset(_drilled_plate(bd, 60.0, 4.0, 20.0), 20.0, kind=bd.Kind.ARC)


def _build_windowed_plate_grown_past_its_corners(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(40.0, 30.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    window = bd.extrude(bd.Plane.XY.offset(-1.0) * bd.RectangleRounded(20.0, 14.0, 2.0), 6.0)
    return bd.offset(plate - window, 3.0, kind=bd.Kind.ARC)


BUILDERS: dict[str, BuilderFn] = {
    "offset/ball-tipped-cone-shrunk-past-its-tip": _build_ball_tipped_cone_shrunk_past_its_tip,
    "offset/ball-tipped-cone-shrunk-twice-its-tip": _build_ball_tipped_cone_shrunk_twice_its_tip,
    "offset/barrel-shrunk": _build_barrel_shrunk,
    "offset/blind-bored-block-grown": _build_blind_bored_block_grown,
    "offset/blind-bored-block-grown-past-its-bore": _build_blind_bored_block_grown_past_its_bore,
    "offset/box-grown": _build_box_grown,
    "offset/box-shrunk": _build_box_shrunk,
    "offset/box-with-a-spheroidal-cavity-grown": _build_box_with_spheroidal_cavity_grown,
    "offset/box-with-a-spheroidal-cavity-shrunk": _build_box_with_spheroidal_cavity_shrunk,
    "offset/cone-grown": _build_cone_grown,
    "offset/cylinder-cut-at-thirty-degrees-grown": _build_cylinder_cut_at_thirty_degrees_grown,
    "offset/cylinder-grown": _build_cylinder_grown,
    "offset/drilled-plate-grown": _build_drilled_plate_grown,
    "offset/drilled-plate-grown-by-its-hole": _build_drilled_plate_grown_by_its_hole,
    "offset/drilled-plate-grown-past-its-hole": _build_drilled_plate_grown_past_its_hole,
    "offset/dumbbell-split": _build_dumbbell_split,
    "offset/elliptic-cylinder-grown": _build_elliptic_cylinder_grown,
    "offset/elliptic-cylinder-shrunk": _build_elliptic_cylinder_shrunk,
    "offset/elliptic-cylinder-shrunk-past-its-curvature": _build_elliptic_cylinder_shrunk_past_its_curvature,
    "offset/filleted-ball-on-plate-grown-past-its-fillet": _build_filleted_ball_on_plate_grown_past,
    "offset/filleted-ball-on-plate-grown-twice-its-fillet": _build_filleted_ball_on_plate_grown_twice,
    "offset/filleted-blind-bore-grown-past-its-fillet": _build_filleted_blind_bore_grown_past,
    "offset/filleted-cone-boss-grown-by-its-fillet": _build_filleted_cone_boss_grown_by,
    "offset/filleted-cone-boss-grown-past-its-fillet": _build_filleted_cone_boss_grown_past,
    "offset/filleted-cone-boss-grown-twice-its-fillet": _build_filleted_cone_boss_grown_twice,
    "offset/filleted-post-grown-past-its-fillet": _build_filleted_post_grown_past,
    "offset/flanged-drum-shrunk": _build_flanged_drum_shrunk,
    "offset/flat-elliptic-cylinder-grown": _build_flat_elliptic_cylinder_grown,
    "offset/frustum-top-rounded-shrunk-past-its-round": _build_frustum_top_rounded_shrunk_past,
    "offset/grooved-drum-grown": _build_grooved_drum_grown,
    "offset/l-block-grown": _build_l_block_grown,
    "offset/l-block-grown-sharp": _build_l_block_grown_sharp,
    "offset/l-block-rounded-inside-grown-past-its-round": _build_l_block_rounded_inside_grown_past,
    "offset/l-block-shrunk": _build_l_block_shrunk,
    "offset/napkin-ring-grown": _build_napkin_ring_grown,
    "offset/nurbs-ball-grown": _build_nurbs_ball_grown,
    "offset/oblate-spheroid-grown": _build_oblate_spheroid_grown,
    "offset/plate-with-a-square-hole-grown": _build_plate_with_square_hole_grown,
    "offset/plus-shaped-plate-grown": _build_plus_shaped_plate_grown,
    "offset/plus-shaped-plate-shrunk": _build_plus_shaped_plate_shrunk,
    "offset/pocketed-block-grown-past-its-corners": _build_pocketed_block_grown_past_its_corners,
    "offset/recessed-plate-grown-past-its-recess": _build_recessed_plate_grown_past_its_recess,
    "offset/rounded-frustum-shrunk-past-its-rounds": _build_rounded_frustum_shrunk_past,
    "offset/rounded-frustum-shrunk-to-a-stub": _build_rounded_frustum_shrunk_to_stub,
    "offset/rounded-hemisphere-shrunk-past-its-round": _build_rounded_hemisphere_shrunk_past,
    "offset/rounded-puck-shrunk-by-its-rounds": _build_rounded_puck_shrunk_by,
    "offset/rounded-puck-shrunk-past-its-rounds": _build_rounded_puck_shrunk_past,
    "offset/slant-cut-cylinder-grown": lambda bd, _p: bd.offset(_slant_cut_cylinder(bd, 45.0), 1.0, kind=bd.Kind.ARC),
    "offset/slant-cut-cylinder-grown-by-a-half": lambda bd, _p: bd.offset(_slant_cut_cylinder(bd, 45.0), 0.5, kind=bd.Kind.ARC),
    "offset/slant-cut-cylinder-grown-by-four": lambda bd, _p: bd.offset(_slant_cut_cylinder(bd, 45.0), 4.0, kind=bd.Kind.ARC),
    "offset/slant-cut-cylinder-grown-by-one-and-a-half": lambda bd, _p: bd.offset(_slant_cut_cylinder(bd, 45.0), 1.5, kind=bd.Kind.ARC),
    "offset/slant-cut-cylinder-grown-by-two": lambda bd, _p: bd.offset(_slant_cut_cylinder(bd, 45.0), 2.0, kind=bd.Kind.ARC),
    "offset/slant-cut-cylinder-grown-past-its-ellipse-curvature": lambda bd, _p: bd.offset(_slant_cut_cylinder(bd, 45.0), 2.5, kind=bd.Kind.ARC),
    "offset/square-pocketed-block-grown": _build_square_pocketed_block_grown,
    "offset/star-prism-grown": _build_star_prism_grown,
    "offset/tetrahedron-grown": _build_tetrahedron_grown,
    "offset/torus-grown-past-its-hole": _build_torus_grown_past_its_hole,
    "offset/torus-grown-to-its-hole": _build_torus_grown_to_its_hole,
    "offset/torus-shrunk": _build_torus_shrunk,
    "offset/turned-post-shrunk-past-its-round": _build_turned_post_shrunk_past,
    "offset/turned-post-shrunk-twice-past-its-round": _build_turned_post_shrunk_twice_past,
    "offset/u-shaped-plate-grown": _build_u_shaped_plate_grown,
    "offset/wide-hole-plate-grown-by-its-hole": _build_wide_hole_plate_grown_by_its_hole,
    "offset/windowed-plate-grown-past-its-corners": _build_windowed_plate_grown_past_its_corners,
}
