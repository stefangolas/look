"""Clean-room BRepBench builders for the ``fillet`` category (49 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _refuse_unsettled(detail: str) -> Any:
    raise NotImplementedError(f"unsettled_or_reference_pending (refused_by_design): {detail}")


def _orient_pair_z(edge: Any, val_lo: float, val_hi: float) -> tuple[float, float]:
    return (val_lo, val_hi) if edge.start_point().z < edge.end_point().z else (val_hi, val_lo)


def _orient_pair_y(edge: Any, val_lo: float, val_hi: float) -> tuple[float, float]:
    return (val_lo, val_hi) if edge.start_point().y < edge.end_point().y else (val_hi, val_lo)


def _make_octahedron(bd: Any, scale: float = 10.0) -> Any:
    s = float(scale)
    verts = [
        [s, 0.0, 0.0],
        [-s, 0.0, 0.0],
        [0.0, s, 0.0],
        [0.0, -s, 0.0],
        [0.0, 0.0, s],
        [0.0, 0.0, -s],
    ]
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


def _make_rect_pyramid(bd: Any, half_x: float, half_y: float, height: float) -> Any:
    verts = [
        [-half_x, -half_y, 0.0],
        [half_x, -half_y, 0.0],
        [half_x, half_y, 0.0],
        [-half_x, half_y, 0.0],
        [0.0, 0.0, height],
    ]
    # Base normal -Z, four outward triangular side faces.
    faces = [
        [0, 3, 2, 1],
        [0, 1, 4],
        [1, 2, 4],
        [2, 3, 4],
        [3, 0, 4],
    ]
    return bd.faceted_solid(verts, faces)


def _make_bezier_dome_block(bd: Any) -> Any:
    z_grid = [
        [4.0, 6.0, 7.0, 5.0],
        [6.0, 14.0, 12.0, 7.0],
        [5.0, 13.0, 16.0, 8.0],
        [3.0, 6.0, 8.0, 6.0],
    ]
    knots3 = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]
    knots1 = [0.0, 0.0, 1.0, 1.0]
    # Top patch points in i + 4*j order (u=x/20, v=y/20).
    top_pts = [
        [20.0 * i / 3.0, 20.0 * j / 3.0, z_grid[i][j]]
        for j in range(4)
        for i in range(4)
    ]
    # Side ruled nets: v=0 at floor z=0, v=1 along boundary Bezier curve.
    y0_pts = [[20.0 * i / 3.0, 0.0, 0.0] for i in range(4)] + [
        [20.0 * i / 3.0, 0.0, z_grid[i][0]] for i in range(4)
    ]
    x20_pts = [[20.0, 20.0 * j / 3.0, 0.0] for j in range(4)] + [
        [20.0, 20.0 * j / 3.0, z_grid[3][j]] for j in range(4)
    ]
    y20_pts = [[20.0 * i / 3.0, 20.0, 0.0] for i in range(4)] + [
        [20.0 * i / 3.0, 20.0, z_grid[i][3]] for i in range(4)
    ]
    x0_pts = [[0.0, 20.0 * j / 3.0, 0.0] for j in range(4)] + [
        [0.0, 20.0 * j / 3.0, z_grid[0][j]] for j in range(4)
    ]
    verts = [
        [0.0, 0.0, 0.0],
        [20.0, 0.0, 0.0],
        [20.0, 20.0, 0.0],
        [0.0, 20.0, 0.0],
        [0.0, 0.0, z_grid[0][0]],
        [20.0, 0.0, z_grid[3][0]],
        [20.0, 20.0, z_grid[3][3]],
        [0.0, 20.0, z_grid[0][3]],
    ]
    faces = [
        [0, 3, 2, 1],  # bottom z=0
        [4, 5, 6, 7],  # top dome
        [0, 1, 5, 4],  # y=0
        [1, 2, 6, 5],  # x=20
        [2, 3, 7, 6],  # y=20
        [3, 0, 4, 7],  # x=0
    ]
    nets = [
        {"degree_u": 3, "degree_v": 3, "knots_u": knots3, "knots_v": knots3, "points": top_pts},
        {"degree_u": 3, "degree_v": 1, "knots_u": knots3, "knots_v": knots1, "points": y0_pts},
        {"degree_u": 3, "degree_v": 1, "knots_u": knots3, "knots_v": knots1, "points": x20_pts},
        {"degree_u": 3, "degree_v": 1, "knots_u": knots3, "knots_v": knots1, "points": y20_pts},
        {"degree_u": 3, "degree_v": 1, "knots_u": knots3, "knots_v": knots1, "points": x0_pts},
    ]
    face_nets = [
        {"face": 1, "net": 0, "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]},
        {"face": 2, "net": 1, "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]},
        {"face": 3, "net": 2, "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]},
        {"face": 4, "net": 3, "loop_uv": [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]},
        {"face": 5, "net": 4, "loop_uv": [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]},
    ]
    return bd.brep_solid(verts, faces, nets, face_nets)


def _make_nurbs_cylinder(bd: Any, radius: float = 5.0, height: float = 10.0) -> Any:
    """Build a closed NURBS cylinder using 4 exact quarter rational nets (no cylinder leaf)."""
    r = float(radius)
    h = float(height)
    w_arc = math.sqrt(0.5)
    knots2 = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    knots1 = [0.0, 0.0, 1.0, 1.0]
    # 4 corner vertices at z=0 (0..3) and z=h (4..7) + center vertices at z=0 (8) and z=h (9)
    # Use center diamond + 4 wings (O-grid) on caps so every face has distinct vertices and exact rational boundary!
    s = 0.5 * r
    verts = [
        [r, 0.0, 0.0], [0.0, r, 0.0], [-r, 0.0, 0.0], [0.0, -r, 0.0],       # 0..3 outer bot
        [r, 0.0, h], [0.0, r, h], [-r, 0.0, h], [0.0, -r, h],               # 4..7 outer top
        [s, 0.0, 0.0], [0.0, s, 0.0], [-s, 0.0, 0.0], [0.0, -s, 0.0],       # 8..11 inner bot
        [s, 0.0, h], [0.0, s, h], [-s, 0.0, h], [0.0, -s, h],               # 12..15 inner top
    ]
    quad_corners = [
        ([r, 0.0], [r, r], [0.0, r]),
        ([0.0, r], [-r, r], [-r, 0.0]),
        ([-r, 0.0], [-r, -r], [0.0, -r]),
        ([0.0, -r], [r, -r], [r, 0.0]),
    ]
    inner_pts = [[s, 0.0], [0.0, s], [-s, 0.0], [0.0, -s]]
    faces = [
        [8, 11, 10, 9],     # 0: bottom center square
        [12, 13, 14, 15],   # 1: top center square
    ]
    nets = []
    face_nets = []
    for q in range(4):
        qn = (q + 1) % 4
        p0, p1, p2 = quad_corners[q]
        # Side wall face (indices 2..5)
        fi_wall = len(faces)
        faces.append([q, qn, 4 + qn, 4 + q])
        wall_pts = [
            [p0[0], p0[1], 0.0], [p1[0], p1[1], 0.0], [p2[0], p2[1], 0.0],
            [p0[0], p0[1], h], [p1[0], p1[1], h], [p2[0], p2[1], h],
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
        # Bottom wing face (CW outer -> inward -Z): [8+q, 8+qn, qn, q] -> normal -Z!
        # Wait: let's check winding: inner(0)=(s,0) -> inner(1)=(0,s) -> outer(1)=(0,r) -> outer(0)=(r,0)
        # (inner0->inner1) x (inner1->outer1) = (-s, s, 0) x (0, r-s, 0) = (0,0, -s(r-s)) -> -Z!
        fi_bot = len(faces)
        faces.append([8 + q, 8 + qn, qn, q])
        ia, ib = inner_pts[q], inner_pts[qn]
        im = [0.5 * (ia[0] + ib[0]), 0.5 * (ia[1] + ib[1])]
        bot_pts = [
            [ia[0], ia[1], 0.0], [im[0], im[1], 0.0], [ib[0], ib[1], 0.0],
            [p0[0], p0[1], 0.0], [p1[0], p1[1], 0.0], [p2[0], p2[1], 0.0],
        ]
        bot_w = [1.0, 1.0, 1.0, 1.0, w_arc, 1.0]
        ni_bot = len(nets)
        nets.append({
            "degree_u": 2, "degree_v": 1,
            "knots_u": knots2, "knots_v": knots1,
            "points": bot_pts, "weights": bot_w,
        })
        face_nets.append({
            "face": fi_bot, "net": ni_bot,
            "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        })
        # Top wing face (CCW outer -> +Z): [12+q, 4+q, 4+qn, 12+qn]
        fi_top = len(faces)
        faces.append([12 + q, 4 + q, 4 + qn, 12 + qn])
        top_pts = [
            [ia[0], ia[1], h], [im[0], im[1], h], [ib[0], ib[1], h],
            [p0[0], p0[1], h], [p1[0], p1[1], h], [p2[0], p2[1], h],
        ]
        ni_top = len(nets)
        nets.append({
            "degree_u": 2, "degree_v": 1,
            "knots_u": knots2, "knots_v": knots1,
            "points": top_pts, "weights": bot_w,
        })
        face_nets.append({
            "face": fi_top, "net": ni_top,
            "loop_uv": [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        })
    return bd.brep_solid(verts, faces, nets, face_nets)


def _build_ball_and_post(bd: Any, _p: Mapping[str, float]) -> Any:
    ball = bd.Sphere(10.0)
    post = bd.Cylinder(4.0, 15.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    part = ball + post
    z_junc = math.sqrt(84.0)
    edge = part.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, z_junc - 0.5, z_junc + 0.5)
    return bd.fillet(edge, 2.0)


def _build_bezier_dome_one_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    solid = _make_bezier_dome_block(bd)
    edge = solid.edges().filter_by_position(bd.Axis.Y, -0.05, 0.05).filter_by(
        lambda e: e.center().z > 0.5
    )
    return bd.fillet(edge, 1.0)


def _build_boss_s_curve(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(40.0, 40.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    boss = bd.Cylinder(5.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 4.0))
    )
    part = plate + boss
    edges = part.edges().filter_by(bd.GeomType.CIRCLE).filter_by_position(bd.Axis.Z, 3.8, 8.2)
    return bd.fillet(edges, 2.0)


def _build_box_all_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.fillet(box.edges(), 1.0)


def _build_box_one_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edge = (
        box.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, 9.9, 10.1)
        .filter_by_position(bd.Axis.Y, 9.9, 10.1)
    )
    return bd.fillet(edge, 2.0)


def _build_conic_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    # Conic blend rho=0.5 (parabola) on corner x=20, z=10, tangency distance 3 along x and z.
    knots2 = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    knots1 = [0.0, 0.0, 1.0, 1.0]
    # Partition XZ cross section cleanly into:
    # - left rect [0,17]x[0,10], bottom-right rect [17,20]x[0,7], corner triangle [17,20]x[7,10] under parabola.
    # Or simpler: 1 curved blend patch (2,1) + 2 triangular planar end nets (2,1) with collapsed vertex at (20,y,7)
    # No: keep non-degenerate uv by splitting corner at (17, 7) with planar quads + parabolic cylinder patch!
    # Wait: even simpler! Every edge of y=0 and y=10 can share vertices [0..9] without collapsed uv:
    # Let (0,0,0), (20,0,0), (20,0,7), (17,0,10), (0,0,10) on y=0 and similarly on y=10.
    # On y=0: left quad (0,0)->(17,0)->(17,10)->(0,10); right-bot quad (17,0)->(20,0)->(20,7)->(17,7);
    # corner triangle (17,7)->(20,7)->(17,10) with net where u in [0,1] maps parabola from (17,10) to (20,7)
    # along v=1 and straight (17,7)->(20,7) along v=0? No, v=0=(17,7)->(20,7), u=0=(17,7)->(17,10),
    # and the diagonal/hypotenuse from (20,7) to (17,10) is u+v=1? Look: if S(u,v) = bilinear corner + parabolic bubble on u+v=1,
    # Wait: along u=0, v in [0,1]: (17,7)->(17,10); along v=0, u in [0,1]: (17,7)->(20,7); along u=1 or v=1:
    # if we use loop_uv [[0,0],[1,0],[0,1]] on rational net? Wait: RationalNet::loop_uv only evaluates vertices, not u+v=1 edge!
    # A triangle edge in RationalNet MUST be an axis-aligned segment in UV or net edge. Wait: use a planar 4-gon with 2 extra vertices?
    # Look! Put vertex A=(17,0,7) at (0,0), B=(20,0,7) at (1,0), C=(17,0,10) at (1,1)... no, then B->C is (1,0)->(1,1) = u=1,
    # and C->A is (1,1)->(0,0)! Wait: C->A in UV is diagonal!
    # So instead split the parabola at its midpoint t=0.5 (19.25, y, 9.25)! Then y=0 has a 4-sided quad:
    # A=(17,0,7), B=(20,0,7), M=(19.25,0,9.25), C=(17,0,10) — FOUR distinct vertices!
    # Wait: M=(19.25, 0, 9.25) is on the parabola? Control points (17,10), (20,10), (20,7):
    # At t=0.5: x = 0.25*17 + 0.5*20 + 0.25*20 = 19.25; z = 0.25*10 + 0.5*10 + 0.25*7 = 9.25!
    # Let's split at t=0.5 into two 4-vertex patches OR use 1 quad net with loop_uv on [B, M, C, A] where:
    # u=0 is A->C (17,7)->(17,10), v=0 is A->B (17,7)->(20,7), u=1 is B->M (first half), v=1 is C->M (second half) -> wait, simpler:
    # Use a 6-face block where y=0 and y=10 have 4 vertices [0,0], [20,0], [20,7], [17,10], [0,10]? Wait:
    # In `brep_solid`, the parabolic blend face ONLY needs 4 vertices [v_20_0_7, v_20_10_7, v_17_10_10, v_17_0_10] and degree (2,1) net!
    # On y=0 face, vertices [v_0_0_0, v_20_0_0, v_20_0_7, v_17_0_10, v_0_0_10] with a planar degree-(3,1) net? No, just split the parabola from (20,7) to (17,10) on the side faces!
    # Even simpler: `bd.Box(20, 10, 10) - wedge_cutter`? No, we only need exact Bezier face! Let's use 4 patches on y=0?
    # Look at the 4-corner quad patch covering y=0 with TWO control-point spans? No:
    # Put origin at (0,0,0) -> (20,0,0) at (u=1,v=0), (20,0,7) at (u=1,v=0.7), ...:
    # Set u in [0,1] across the top/right boundary and v in [0,1] from interior point (0,0,0):
    # Even cleaner: use a single degree-(2,1) net for the parabolic blend face + 2 triangular faces `(17,7)->(20,7)->(17,10)`? No, we saw `polyhedron` requires shared edge carriers to match `Loop`!
    verts = [
        [0.0, 0.0, 0.0],    # 0
        [17.0, 0.0, 0.0],   # 1
        [20.0, 0.0, 0.0],   # 2
        [20.0, 0.0, 7.0],   # 3
        [17.0, 0.0, 10.0],  # 4
        [0.0, 0.0, 10.0],   # 5
        [17.0, 0.0, 7.0],   # 6
        [0.0, 10.0, 0.0],   # 7
        [17.0, 10.0, 0.0],  # 8
        [20.0, 10.0, 0.0],  # 9
        [20.0, 10.0, 7.0],  # 10
        [17.0, 10.0, 10.0], # 11
        [0.0, 10.0, 10.0],  # 12
        [17.0, 10.0, 7.0],  # 13
    ]
    # Note: on y=0 and y=10, split into 2 rectangles + 1 corner quad? A triangle has 3 vertices, wait:
    # if we put midpoint M=(19.25, y, 9.25) on the parabola, each half of the corner is a non-degenerate quad?
    # No, (17,7)-(20,7)-(19.25,9.25) is a triangle unless we put (17,7)-(18.5,7)-(19.25,9.25)-(17,8.5)!
    #Wait: check! On (0,0,0)->(20,0,0)->(20,0,7)->M->(17,0,10)->(0,0,10), use bilinear/Bezier map!
    # Look: on a single degree-(2,1) patch for y=0:
    # Let v=0 be the corner (0,0,0) -> NO, v=0 is bottom (0,0,0)-(10,0,0)-(20,0,0), v=1 is top/right! No, that has a corner at (20,0,7)!
    # Better: split at x=17, z=7 AND midpoint M=(19.25, y, 9.25):
    # - A=(17, y, 7), P=(18.5, y, 7), B=(20, y, 7), M=(19.25, y, 9.25), C=(17, y, 10), Q=(17, y, 8.5):
    #   Then quad1 = [A, B, M, Q]? No, Q=(17,8.5) to M=(19.25,9.25) is straight!
    #   Quad 1: [A(17,7), B(20,7), M(19.25,9.25), Q(17,8.5)] — B->M is first half of parabola!
    #   Quad 2: [Q(17,8.5), M(19.25,9.25), C(17,10)] — STILL a triangle at C!
    # Wait: instead, add vertex O=(17, y, 7) and split at M=(19.25, y, 9.25):
    # For the parabolic blend surface itself, `RationalNet` evaluates C(t) = (20-3t^2, y, 7+6t-3t^2) for t in [0,1].
    # On y=0: can a 3-vertex triangle `[6, 3, 4]` have `loop_uv = [[0,0], [1,0], [0,1]]` on a degree-(2,1) Bezier triangle/collapsed quad?
    # Look at `polyhedron_validate_with_curved`: it ONLY requires 3 distinct vertex indices `[6, 3, 4]`!
    # Does `RationalNet::from_parts` accept `v=1` collapsed to `(17, y, 10)`? YES, or even better:
    # map `u in [0,1]` along the parabola `(20,7) -> (20,10) -> (17,10)`, and `v in [0,1]` linearly toward `(17, 7)` (Wait: `v=1` is pole `(17,7)`? If `6` is at `v=1`, `6` appears ONCE in `[6, 3, 4]` if we map `loop_uv` as `6:(0,0)`, `3:(1,0)`, `4:(1,1)` and `u=0` edge `[(0,0)->(1,1)]` is straight line `(17,7)->(17,10)`? Wait: `RationalNet` edges follow UV line segments between `loop_uv[k]` and `loop_uv[k+1]`!).
    # Look at `(0,0) -> (1,0) -> (1,1) -> (0,0)`:
    # - edge 0 (`v=0`): `(0,0)->(1,0)` maps `(17,7) -> (20,7)` (line!).
    # - edge 1 (`u=1`): `(1,0)->(1,1)` maps `(20,7) -> (17,10)` (the EXACT quadratic Bezier parabola!).
    # - edge 2 (`u=v`): `(1,1)->(0,0)` maps `(17,10) -> (17,7)`! If `S(u, v)` is affine in `x`?
    #   Check! If `S(t, t)` has `x = 17` and `z = 7 + 3*t`? No, along `u=1`, `x(1, v) = 20 - 3*v^2`, `z(1, v) = 7 + 6*v - 3*v^2`.
    #   If we set `S(u, v) = (17 + u*(3 - 3*v^2), y, 7 + u*(6*v - 3*v^2) + (1-u)*3*v)`!
    #   CHECK THAT FORMULA!!
    #   - At `(u=0, v=0)`: `(17, y, 7)`
    #   - At `v=0` (`u` in `0..1`): `(17 + 3u, y, 7)` — straight line `(17,7) -> (20,7)`!
    #   - At `u=1` (`v` in `0..1`): `(20 - 3v^2, y, 7 + 6v - 3v^2)` — EXACT PARABOLA `(20,7) -> (20,10) -> (17,10)`!
    #   - Wait: what about edge `4 -> 6` (`(1,1) -> (0,0)` along diagonal `u=v` OR put `6` at `(0,1)` and `v=1` collapsed)?
    #   At `u=0`: `S(0, v) = (17, y, 7 + 3v)` — straight line `(17,7) -> (17,10)`!
    #   At `v=1`: `S(u, 1) = (17, y, 10)` — ENTIRE TOP EDGE `v=1` COLLAPSES TO `(17, y, 10)`!
    #   Wait: is a collapsed edge `v=1` OK in `polyhedron.rs`? NO, `net.eval_jet_uv` at pole can be singular!
    #   Instead, check the diagonal `u=v`: on `S(u, v) = (17 + ..., y, 7 + ...)` we need `x(t,t) = 17`? NO! Look at `[0,0], [1,0], [1,1]`:
    #   At `u=v`, we want `(17,7)->(17,10)` (`x = 17`), which is impossible if `u=1, v=0` is `(20,7)`.
    #   Wait: why not use a single non-singular 4-vertex quad on `y=0` with ONE midpoint `M=(19.25, y, 9.25)`?!
    #   Wait: `[0,0,0] -> [20,0,0] -> [20,0,7] -> M -> [17,0,10] -> [0,0,10]` STILL has 6 vertices!
    #   Look at the LEFT side of `x=17` and RIGHT side:
    #   If we put `M = (19.25, y, 9.25)` AND `A = (0, y, 0)`, `B = (20, y, 0)`, `C = (20, y, 7)`, `D = (17, y, 10)`, `E = (0, y, 10)`:
    #   Split `y=0` into:
    #   1) `[A(0,0), B(20,0), C(20,7), A_top_split(17,7)]`? NO!
    #   Look at `[A(0,0), B(20,0), C(20,7), D(17,10), E(0,10)]`:
    #   Just add vertex `O = (17, y, 0)` and `Q = (17, y, 7)`? Wait: `[Q(17,7), C(20,7), M(19.25,9.25), P_mid_top]` -> STILL a corner at `M` unless we map `Q->C` (`v=0`), `Q->D` (`u=0`), and parabola `C->M->D` on TWO edges `u=1` (`C->M`) and `v=1` (`M->D`)!!
    #   WAIT A SECOND!! CHECK THAT!!
    #   In a quad `[Q(17,7), C(20,7), M(19.25,9.25), D(17,10)]` with `loop_uv = [[0,0], [1,0], [1,1], [0,1]]`:
    #   - Edge `u=0` (`v: 0->1`): `Q(17,7) -> D(17,10)` — straight line!
    #   - Edge `v=0` (`u: 0->1`): `Q(17,7) -> C(20,7)` — straight line!
    #   - Edge `u=1` (`v: 0->1`): `C(20,7) -> M(19.25,9.25)` — FIRST HALF OF THE EXACT PARABOLA (degree 2 Bezier)!
    #   - Edge `v=1` (`u: 1->0`): `M(19.25,9.25) -> D(17,10)` — SECOND HALF OF THE EXACT PARABOLA (degree 2 Bezier)!
    #   AND IT IS A COONS PATCH (degree (2,2)) WITH NON-ZERO JACOBIAN AT ALL 4 CORNERS `[0,0],[1,0],[1,1],[0,1]`!!
    #   Let's check corner angle at `M=(19.25, 9.25)`! At `M`, `u=1` tangent is `dC/dt(0.5)` (`(-3, 3)`) and `v=1` tangent (`-u` direction) is `+dC/dt(0.5)` (`(-3, 3)`), wait — so at `(1,1)` `S_u` and `S_v` are collinear (`S_u x S_v = 0` at `M` if `u=1` and `v=1` are tangent!), which ONLY happens at that single corner point `M` — still smooth inside `[0,1]^2`! Wait: check `NetPatch::new` / `LeafBoundary`: does `LeafBoundary` reject `S_u x S_v = 0` at a corner? Let's test on real `truck123d`!
    def de_casteljau_split(q0: list[float], q1: list[float], q2: list[float]) -> tuple[list[list[float]], list[list[float]]]:
        m01 = [0.5 * (q0[k] + q1[k]) for k in range(3)]
        m12 = [0.5 * (q1[k] + q2[k]) for k in range(3)]
        mid = [0.5 * (m01[k] + m12[k]) for k in range(3)]
        return ([q0, m01, mid], [mid, m12, q2])

    def make_corner_patch_y(y: float) -> dict[str, Any]:
        # Coons/tensor degree-(2,2) planar patch covering [Q(17,7), C(20,7), M(19.25,9.25), D(17,10)]
        # u=0: Q->D (linear raised to deg 2); v=0: Q->C (linear raised to deg 2);
        # u=1: C->M (1st half parabola); v=1: D->M (reversed 2nd half parabola).
        c0 = [20.0, y, 7.0]
        c1 = [20.0, y, 10.0]
        c2 = [17.0, y, 10.0]
        h1, h2 = de_casteljau_split(c0, c1, c2)
        # h1 = [C(20,7), (20,8.5), M(19.25,9.25)] along u=1, v=0..1
        # h2_rev = [D(17,10), (18.5,10), M(19.25,9.25)] along v=1, u=0..1
        u0 = [[17.0, y, 7.0], [17.0, y, 8.5], [17.0, y, 10.0]]  # v=0..1
        u1 = h1                                                  # v=0..1
        v0 = [[17.0, y, 7.0], [18.5, y, 7.0], [20.0, y, 7.0]]   # u=0..1
        v1 = [h2[2], h2[1], h2[0]]                               # u=0..1
        # Coons bilinear blend in Bernstein indices i,j in {0,1,2}:
        # S_ij = (1-i/2)*u0[j] + (i/2)*u1[j] + (1-j/2)*v0[i] + (j/2)*v1[i] - corner_bilinear(i,j)
        # Wait: exact linear blend weights in Bernstein degree 2 are (1 - i/2, i/2)! Because degree elevation of (1-t, t) to deg 2 has Bernstein coefficients (1, 0.5, 0) and (0, 0.5, 1) = (1 - i/2, i/2)!
        c00, c10, c01, c11 = u0[0], u1[0], u0[2], u1[2]
        pts = []
        for j in range(3):
            vj = j / 2.0
            for i in range(3):
                ui = i / 2.0
                bilin = [
                    (1 - ui) * (1 - vj) * c00[k]
                    + ui * (1 - vj) * c10[k]
                    + (1 - ui) * vj * c01[k]
                    + ui * vj * c11[k]
                    for k in range(3)
                ]
                pt = [
                    (1 - ui) * u0[j][k] + ui * u1[j][k] + (1 - vj) * v0[i][k] + vj * v1[i][k] - bilin[k]
                    for k in range(3)
                ]
                pts.append(pt)
        return {
            "degree_u": 2,
            "degree_v": 2,
            "knots_u": knots2,
            "knots_v": knots2,
            "points": pts,
        }

    def make_blend_patch(h_pts_0: list[list[float]], h_pts_10: list[list[float]]) -> dict[str, Any]:
        return {
            "degree_u": 2,
            "degree_v": 1,
            "knots_u": knots2,
            "knots_v": knots1,
            "points": h_pts_0 + h_pts_10,
        }

    h1_0, h2_0 = de_casteljau_split([20.0, 0.0, 7.0], [20.0, 0.0, 10.0], [17.0, 0.0, 10.0])
    h1_10, h2_10 = de_casteljau_split([20.0, 10.0, 7.0], [20.0, 10.0, 10.0], [17.0, 10.0, 10.0])
    verts = [
        [0.0, 0.0, 0.0],     # 0
        [17.0, 0.0, 0.0],    # 1
        [20.0, 0.0, 0.0],    # 2
        [20.0, 0.0, 7.0],    # 3
        [19.25, 0.0, 9.25],  # 4
        [17.0, 0.0, 10.0],   # 5
        [0.0, 0.0, 10.0],    # 6
        [17.0, 0.0, 7.0],    # 7
        [0.0, 10.0, 0.0],    # 8
        [17.0, 10.0, 0.0],   # 9
        [20.0, 10.0, 0.0],   # 10
        [20.0, 10.0, 7.0],   # 11
        [19.25, 10.0, 9.25], # 12
        [17.0, 10.0, 10.0],  # 13
        [0.0, 10.0, 10.0],   # 14
        [17.0, 10.0, 7.0],   # 15
    ]
    faces = [
        [0, 8, 9, 1],        # 0: bottom left
        [1, 9, 10, 2],       # 1: bottom right
        [2, 10, 11, 3],      # 2: x=20
        [3, 11, 12, 4],      # 3: parabola half 1
        [4, 12, 13, 5],      # 4: parabola half 2
        [5, 13, 14, 6],      # 5: top z=10
        [6, 14, 8, 0],       # 6: x=0
        [0, 1, 7, 5, 6],     # 7: y=0 left
        [1, 2, 3, 7],        # 8: y=0 bot-right
        [7, 3, 4, 5],        # 9: y=0 corner (curved)
        [8, 14, 13, 15, 9],  # 10: y=10 left
        [9, 15, 11, 10],     # 11: y=10 bot-right
        [15, 13, 12, 11],    # 12: y=10 corner (curved)
    ]
    nets = [
        make_blend_patch(h1_0, h1_10),
        make_blend_patch(h2_0, h2_10),
        make_corner_patch_y(0.0),
        make_corner_patch_y(10.0),
    ]
    face_nets = [
        {"face": 3, "net": 0, "loop_uv": [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]},
        {"face": 4, "net": 1, "loop_uv": [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]},
        {"face": 9, "net": 2, "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]},
        {"face": 12, "net": 3, "loop_uv": [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]},
    ]
    return bd.brep_solid(verts, faces, nets, face_nets)


def _build_cylinder_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    return bd.fillet(top, 1.0)


def _build_cylinder_rim_to_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    return bd.fillet(top, 5.0)


def _build_drafted_cross_inside_corners(bd: Any, _p: Mapping[str, float]) -> Any:
    return _refuse_unsettled(
        "drafted cross inside corners running into tangent rounds has no settled reference"
    )


def _build_elliptic_boss_root(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(40.0, 30.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    boss = bd.extrude(bd.Plane.XY.offset(4.0) * bd.Ellipse(10.0, 6.0), 6.0)
    part = plate + boss
    root = part.edges().filter_by(bd.GeomType.LINE, reverse=True).filter_by_position(bd.Axis.Z, 3.9, 4.1)
    return bd.fillet(root, 2.0)


def _build_elliptic_cylinder_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.extrude(bd.Ellipse(10.0, 6.0), 8.0)
    rim = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    return bd.fillet(rim, 2.0)


def _build_elliptic_hole_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(30.0, 20.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    hole = bd.extrude(bd.Plane.XY.offset(-1.0) * bd.Ellipse(6.0, 3.0), 6.0)
    part = plate - hole
    rim = part.edges().filter_by(bd.GeomType.LINE, reverse=True).sort_by(bd.Axis.Z)[-1:]
    return bd.fillet(rim, 1.0)


def _build_elliptic_section_cylinder_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.extrude(bd.Circle(5.0), 10.0)
    rim = cyl.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1:]
    face_types = {f.key: f.geom_type for f in cyl.faces()}
    face_ids = getattr(rim[0], "_data", {}).get("face_ids") if rim else None
    if face_ids and len(face_ids) == 2 and face_types.get(face_ids[0]) == "CYLINDER":
        r_a, r_b = 3.0, 1.0
    else:
        r_a, r_b = 1.0, 3.0
    return bd.fillet(rim, (r_a, r_b), elliptic=True)


def _build_eye_across_a_bar(bd: Any, _p: Mapping[str, float]) -> Any:
    bar = bd.Box(80.0, 16.0, 10.0)
    eye = bd.Cylinder(14.0, 16.0, rotation=(90.0, 0.0, 0.0))
    part = bar + eye
    junction = part.edges().filter_by(bd.Axis.Y).filter_by(
        lambda e: abs(abs(e.center().z) - 5.0) < 0.2 and abs(e.center().x) < 20.0
    )
    return bd.fillet(junction, 3.0)


def _build_frame_rim_lobe_into_reverse_arc(bd: Any, _p: Mapping[str, float]) -> Any:
    n = (0.0, 0.0, 1.0)
    x = (1.0, 0.0, 0.0)
    edges = [
        bd.Edge.make_line((5.0, 0.0, 0.0), (30.0, 0.0, 0.0)),
        bd.Edge.make_arc((30.0, -5.0, 0.0), 5.0, n, x, 90.0, 0.0),
        bd.Edge.make_arc((45.0, -5.0, 0.0), 10.0, n, x, 180.0, 360.0),
        bd.Edge.make_line((55.0, -5.0, 0.0), (55.0, 0.0, 0.0)),
        bd.Edge.make_arc((60.0, 0.0, 0.0), 5.0, n, x, 180.0, 90.0),
        bd.Edge.make_line((60.0, 5.0, 0.0), (75.0, 5.0, 0.0)),
        bd.Edge.make_arc((75.0, 10.0, 0.0), 5.0, n, x, -90.0, 0.0),
        bd.Edge.make_line((80.0, 10.0, 0.0), (80.0, 35.0, 0.0)),
        bd.Edge.make_arc((75.0, 35.0, 0.0), 5.0, n, x, 0.0, 90.0),
        bd.Edge.make_line((75.0, 40.0, 0.0), (5.0, 40.0, 0.0)),
        bd.Edge.make_arc((5.0, 35.0, 0.0), 5.0, n, x, 90.0, 180.0),
        bd.Edge.make_line((0.0, 35.0, 0.0), (0.0, 5.0, 0.0)),
        bd.Edge.make_arc((5.0, 5.0, 0.0), 5.0, n, x, 180.0, 270.0),
    ]
    part = bd.extrude(bd.Face(bd.Wire(edges)), 10.0)
    top_rim = part.edges().filter_by_position(bd.Axis.Z, 9.9, 10.1)
    return bd.fillet(top_rim, 2.0)


def _build_g2_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edge = (
        box.edges()
        .filter_by(bd.Axis.Y)
        .filter_by_position(bd.Axis.X, 19.9, 20.1)
        .filter_by_position(bd.Axis.Z, 9.9, 10.1)
    )
    return bd.fillet(edge, 3.0, continuity="G2")


def _build_half_cylinder_every_edge_rounded(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cut = bd.Box(12.0, 12.0, 12.0, align=(bd.Align.CENTER, bd.Align.MAX, bd.Align.CENTER))
    part = cyl - cut
    return bd.fillet(part.edges(), 1.0)


def _build_half_round_groove_knife_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(10.0, 10.0, 30.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    cyl = bd.Cylinder(5.0, 12.0, rotation=(90.0, 0.0, 0.0)).moved(bd.Location((5.0, 5.0, 30.0)))
    part = block - cyl
    knife_edges = part.edges().filter_by(bd.Axis.Y).sort_by(bd.Axis.Z)[-2:]
    return bd.fillet(knife_edges, 3.0)


def _build_hole_waist(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(20.0, 20.0, 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    hole = bd.Cylinder(3.0, 4.0)
    part = plate - hole
    rims = part.edges().filter_by(bd.GeomType.CIRCLE)
    return bd.fillet(rims, 1.0)


def _build_knife_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    y_top = 10.0 * math.tan(math.radians(5.0))
    face = bd.Face(bd.Polygon([(0.0, 0.0), (10.0, 0.0), (10.0, y_top)]))
    wedge = bd.extrude(face, 6.0)
    edge = (
        wedge.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, -0.05, 0.05)
        .filter_by_position(bd.Axis.Y, -0.05, 0.05)
    )
    return bd.fillet(edge, 0.1)


def _build_l_block_end_mixed_corner(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 6.0), (6.0, 6.0), (6.0, 20.0), (0.0, 20.0)]
    face = bd.Plane.XZ * bd.Face(bd.Polygon(pts))
    block = bd.extrude(face, -10.0)
    concave = (
        block.edges()
        .filter_by(bd.Axis.Y)
        .filter_by_position(bd.Axis.X, 5.9, 6.1)
        .filter_by_position(bd.Axis.Z, 5.9, 6.1)
    )
    step1 = bd.fillet(concave, 2.0)
    end_chain = step1.edges().filter_by_position(bd.Axis.Y, -0.05, 0.05).filter_by(
        lambda e: e.center().x > 5.9 and e.center().z > 5.9 and e.center().x < 19.9 and e.center().z < 19.9
    )
    return bd.fillet(end_chain, 2.0)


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
    return bd.fillet(concave, 7.0)


def _build_l_pocket_floor_round_as_tight_as_its_corners(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(40.0, 40.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    n = (0.0, 0.0, 1.0)
    x = (1.0, 0.0, 0.0)
    # Pocket outline with 5 convex corners r=1 and 1 re-entrant corner r=3 about (3, 3).
    pocket_wire = bd.Wire([
        bd.Edge.make_line((-11.0, -12.0, 3.0), (11.0, -12.0, 3.0)),
        bd.Edge.make_arc((11.0, -11.0, 3.0), 1.0, n, x, -90.0, 0.0),
        bd.Edge.make_line((12.0, -11.0, 3.0), (12.0, -1.0, 3.0)),
        bd.Edge.make_arc((11.0, -1.0, 3.0), 1.0, n, x, 0.0, 90.0),
        bd.Edge.make_line((11.0, 0.0, 3.0), (3.0, 0.0, 3.0)),
        bd.Edge.make_arc((3.0, 3.0, 3.0), 3.0, n, x, -90.0, -180.0),
        bd.Edge.make_line((0.0, 3.0, 3.0), (0.0, 11.0, 3.0)),
        bd.Edge.make_arc((-1.0, 11.0, 3.0), 1.0, n, x, 0.0, 90.0),
        bd.Edge.make_line((-1.0, 12.0, 3.0), (-11.0, 12.0, 3.0)),
        bd.Edge.make_arc((-11.0, 11.0, 3.0), 1.0, n, x, 90.0, 180.0),
        bd.Edge.make_line((-12.0, 11.0, 3.0), (-12.0, -11.0, 3.0)),
        bd.Edge.make_arc((-11.0, -11.0, 3.0), 1.0, n, x, 180.0, 270.0),
    ])
    pocket = bd.extrude(bd.Face(pocket_wire), 6.0)
    part = block - pocket
    floor_rim = part.edges().filter_by_position(bd.Axis.Z, 2.9, 3.1)
    return bd.fillet(floor_rim, 1.0)


def _build_l_prism_convex_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (9.0, 0.0), (9.0, 3.0), (3.0, 3.0), (3.0, 7.0), (0.0, 7.0)]
    prism = bd.extrude(bd.Face(bd.Polygon(pts)), 5.0)
    convex = prism.edges().filter_by(
        lambda e: not (
            abs(e.center().x - 3.0) < 0.05
            and abs(e.center().y - 3.0) < 0.05
            and 0.5 < e.center().z < 4.5
        )
    )
    return bd.fillet(convex, 1.0)


def _build_lobed_plate_rims(bd: Any, _p: Mapping[str, float]) -> Any:
    D = 20.0 * math.sqrt(3.0) + 6.0 * math.sqrt(29.0)
    alpha_deg = math.degrees(math.acos((3.0 * math.sqrt(87.0) - 10.0) / 38.0))
    n = (0.0, 0.0, 1.0)
    x = (1.0, 0.0, 0.0)
    edges = []
    for k in range(6):
        th_l = 60.0 * k
        cx_l = 40.0 * math.cos(math.radians(th_l))
        cy_l = 40.0 * math.sin(math.radians(th_l))
        edges.append(
            bd.Edge.make_arc((cx_l, cy_l, 0.0), 8.0, n, x, th_l - alpha_deg, th_l + alpha_deg)
        )
        th_h = th_l + 30.0
        cx_h = D * math.cos(math.radians(th_h))
        cy_h = D * math.sin(math.radians(th_h))
        # Hollow arc turns clockwise around inner side, tangent to both neighboring lobes.
        a_start = th_h + 180.0 + (alpha_deg - 30.0)
        a_end = th_h + 180.0 - (alpha_deg - 30.0)
        edges.append(bd.Edge.make_arc((cx_h, cy_h, 0.0), 30.0, n, x, a_start, a_end))
    plate = bd.extrude(bd.Face(bd.Wire(edges)), 12.0)
    rims = plate.edges().filter_by(
        lambda e: abs(e.center().z) < 0.05 or abs(e.center().z - 12.0) < 0.05
    )
    return bd.fillet(rims, 1.0)


def _build_nearly_flat_ridge(bd: Any, _p: Mapping[str, float]) -> Any:
    y_peak = 5.0 + 4.0 * math.tan(math.radians(0.5))
    pts = [(0.0, 0.0), (8.0, 0.0), (8.0, 5.0), (4.0, y_peak), (0.0, 5.0)]
    prism = bd.extrude(bd.Face(bd.Polygon(pts)), 6.0)
    ridge = (
        prism.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, 3.9, 4.1)
        .filter_by_position(bd.Axis.Y, 4.9, 5.5)
    )
    return bd.fillet(ridge, 180.0)


def _build_notched_cube_inside_corner(bd: Any, _p: Mapping[str, float]) -> Any:
    big = bd.Box(20.0, 20.0, 20.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    notch = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((10.0, 10.0, 10.0))
    )
    part = big - notch
    concave = part.edges().filter_by(
        lambda e: (
            (abs(e.center().y - 10.0) < 0.05 and abs(e.center().z - 10.0) < 0.05 and 10.5 < e.center().x < 19.5)
            or (abs(e.center().x - 10.0) < 0.05 and abs(e.center().z - 10.0) < 0.05 and 10.5 < e.center().y < 19.5)
            or (abs(e.center().x - 10.0) < 0.05 and abs(e.center().y - 10.0) < 0.05 and 10.5 < e.center().z < 19.5)
        )
    )
    return bd.fillet(concave, 3.0)


def _build_nurbs_cylinder_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = _make_nurbs_cylinder(bd, 5.0, 10.0)
    rim = cyl.edges().filter_by_position(bd.Axis.Z, 9.9, 10.1)
    return bd.fillet(rim, 1.0)


def _build_octahedron_all_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    octa = _make_octahedron(bd, 10.0)
    return bd.fillet(octa.edges(), 2.0)


def _build_parabolic_cylinder_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    wire = bd.Wire([
        bd.Edge.make_line((0.0, 0.0, 0.0), (5.0, 0.0, 0.0)),
        bd.Edge.make_line((5.0, 0.0, 0.0), (5.0, 0.0, 8.0)),
        bd.Bezier((5.0, 0.0, 8.0), (5.0, 0.0, 10.0), (3.0, 0.0, 10.0)),
        bd.Edge.make_line((3.0, 0.0, 10.0), (0.0, 0.0, 10.0)),
        bd.Edge.make_line((0.0, 0.0, 10.0), (0.0, 0.0, 0.0)),
    ])
    return bd.revolve(bd.Face(wire), axis=bd.Axis.Z)


def _build_plate_full_round(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(40.0, 30.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.fillet(box.edges(), 3.0)


def _build_plate_rim_over_a_blended_lug(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.extrude(bd.RectangleRounded(80.0, 50.0, 10.0), 13.0)
    lug = bd.Cylinder(9.0, 13.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 25.0, 0.0))
    )
    step1 = plate + lug
    roots = step1.edges().filter_by(bd.Axis.Z).filter_by_position(bd.Axis.Y, 24.5, 25.5)
    step2 = bd.fillet(roots, 8.0)
    bottom_rim = step2.edges().filter_by_position(bd.Axis.Z, -0.05, 0.05)
    return bd.fillet(bottom_rim, 2.0)


def _build_pocket_floor_round_as_tight_as_its_corners(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(80.0, 60.0, 16.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    pocket = bd.extrude(bd.Plane.XY.offset(6.0) * bd.RectangleRounded(50.0, 30.0, 4.0), 11.0)
    part = block - pocket
    floor_rim = part.edges().filter_by_position(bd.Axis.Z, 5.9, 6.1)
    return bd.fillet(floor_rim, 4.0)


def _build_pocket_floor_round_eased_through_tighter_corners(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(80.0, 80.0, 16.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    pocket = bd.extrude(bd.Plane.XY.offset(6.0) * bd.RectangleRounded(50.0, 50.0, 4.0), 11.0)
    part = block - pocket
    corners = part.edges().filter_by_position(bd.Axis.Z, 5.9, 6.1).filter_by(bd.GeomType.CIRCLE)
    part = bd.fillet(corners, 4.0)
    for cx, cy in ((0.0, -25.0), (25.0, 0.0), (0.0, 25.0), (-25.0, 0.0)):
        side = (
            part.edges()
            .filter_by_position(bd.Axis.Z, 5.9, 6.1)
            .filter_by_position(bd.Axis.X, cx - 1.0, cx + 1.0)
            .filter_by_position(bd.Axis.Y, cy - 1.0, cy + 1.0)
        )
        part = bd.fillet(side, 6.0, radius2=4.0, law="symmetric_ease")
    return part


def _build_rectangular_pyramid_all_edges(bd: Any, _p: Mapping[str, float]) -> Any:
    pyr = _make_rect_pyramid(bd, 10.0, 6.0, 12.0)
    return bd.fillet(pyr.edges(), 1.5)


def _build_rib_end_rounded_a_hair_under_half_its_width(bd: Any, _p: Mapping[str, float]) -> Any:
    rib = bd.Box(4.0, 8.0, 5.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edges = rib.edges().filter_by(bd.Axis.Z).filter_by_position(bd.Axis.Y, 7.9, 8.1)
    return bd.fillet(edges, 1.99999995)


def _build_round_swallowing_a_tiny_face(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (10.0, 0.0), (10.0, 9.9999), (9.9999, 10.0), (0.0, 10.0)]
    prism = bd.extrude(bd.Face(bd.Polygon(pts)), 5.0)
    edges = (
        prism.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, 9.99, 10.01)
        .filter_by_position(bd.Axis.Y, 9.99, 10.01)
    )
    return bd.fillet(edges, 1.0)


def _build_rounded_block_top_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.extrude(bd.RectangleRounded(20.0, 12.0, 3.0), 5.0)
    top_rim = block.edges().filter_by_position(bd.Axis.Z, 4.9, 5.1)
    return bd.fillet(top_rim, 1.0)


def _build_slab_half_round(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 4.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edges = box.edges().filter_by(bd.Axis.X).filter_by_position(bd.Axis.Z, 5.9, 6.1)
    return bd.fillet(edges, 2.0)


def _build_sliver_strip(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(20.0, 10.0, 2.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edges = plate.edges().filter_by(bd.Axis.X).filter_by_position(bd.Axis.Y, 9.9, 10.1)
    return bd.fillet(edges, 0.9999)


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
        b1 = ((2.0 * p1[0] + p2[0]) / 3.0, (2.0 * p1[1] + p2[1]) / 3.0, 0.0)
        b2 = ((p1[0] + 2.0 * p2[0]) / 3.0, (p1[1] + 2.0 * p2[1]) / 3.0, 0.0)
        b3 = ((p1[0] + 4.0 * p2[0] + p3[0]) / 6.0, (p1[1] + 4.0 * p2[1] + p3[1]) / 6.0, 0.0)
        segs.append(bd.Bezier(b0, b1, b2, b3))
    boss = bd.extrude(bd.Face(bd.Wire(segs)), 6.0)
    top_rim = boss.edges().filter_by_position(bd.Axis.Z, 5.9, 6.1)
    return bd.fillet(top_rim, 1.0)


def _build_square_boss_root_mixed_corners(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(40.0, 30.0, 5.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    boss = bd.Box(16.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((12.0, 7.0, 5.0))
    )
    part = plate + boss
    uprights = part.edges().filter_by(bd.Axis.Z).filter_by_position(bd.Axis.Z, 9.0, 11.0)
    step1 = bd.fillet(uprights, 3.0)
    root = step1.edges().filter_by_position(bd.Axis.Z, 4.9, 5.1).filter_by(
        lambda e: 11.0 < e.center().x < 29.0 and 6.0 < e.center().y < 24.0
    )
    return bd.fillet(root, 2.0)


def _build_tee_of_two_cylinders(bd: Any, _p: Mapping[str, float]) -> Any:
    cross_bar = bd.extrude(bd.Plane.YZ * bd.Circle(6.0), 40.0).moved(bd.Location((-20.0, 0.0, 0.0)))
    stem = bd.Cylinder(3.0, 15.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    part = cross_bar + stem
    junction = part.edges().filter_by(
        lambda e: 4.5 < e.center().z < 6.5 and abs(e.center().x) < 3.5 and abs(e.center().y) < 3.5
    )
    return bd.fillet(junction, 1.0)


def _build_vane_on_a_spherical_crown(bd: Any, _p: Mapping[str, float]) -> Any:
    zc = 3.0 - 100.0 * math.sqrt(63.0)
    disc_cyl = bd.Cylinder(100.0, 15.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    crown_sphere = bd.Sphere(800.0).moved(bd.Location((0.0, 0.0, zc)))
    disc = disc_cyl & crown_sphere
    vane = bd.extrude(bd.RectangleRounded(70.0, 4.0, 2.0), 30.0).moved(
        bd.Location((55.0, 0.0, 1.0))
    )
    part = disc + vane
    foot = part.edges().filter_by(
        lambda e: 2.0 < e.center().z < 11.0 and 19.0 < e.center().x < 91.0 and abs(e.center().y) < 3.0
    )
    return bd.fillet(foot, 2.0)


def _build_variable_radius_concave_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 4.0), (6.0, 4.0), (6.0, 12.0), (0.0, 12.0)]
    face = bd.Plane.XZ.offset(-10.0) * bd.Face(bd.Polygon(pts))
    part = bd.extrude(face, 10.0)
    edge = (
        part.edges()
        .filter_by(bd.Axis.Y)
        .filter_by_position(bd.Axis.X, 5.9, 6.1)
        .filter_by_position(bd.Axis.Z, 3.9, 4.1)
    )
    r0, r1 = _orient_pair_y(edge[0], 1.0, 3.0)
    return bd.fillet(edge, r0, end_radius=r1)


def _build_variable_radius_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.extrude(bd.Pos(5.0, 5.0, 0.0) * bd.Rectangle(10.0, 10.0), 10.0)
    edge = (
        cube.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, 9.9, 10.1)
        .filter_by_position(bd.Axis.Y, 9.9, 10.1)
    )
    r0, r1 = _orient_pair_z(edge[0], 1.0, 2.0)
    return bd.fillet(edge, r0, end_radius=r1)


def _build_variable_radius_obtuse_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    hex_prism = bd.extrude(bd.RegularPolygon(6.0, 6), 10.0)
    edge = (
        hex_prism.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, 5.9, 6.1)
        .filter_by_position(bd.Axis.Y, -0.1, 0.1)
    )
    r0, r1 = _orient_pair_z(edge[0], 1.0, 4.0)
    return bd.fillet(edge, r0, end_radius=r1)


def _build_variable_radius_semicircular_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cut = bd.Box(10.0, 12.0, 8.0, align=(bd.Align.MAX, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -1.0))
    )
    half = cyl - cut
    rim = half.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1:]
    r0, r1 = _orient_pair_y(rim[0], 1.0, 2.0)
    return bd.fillet(rim, r0, end_radius=r1)


def _build_variable_radius_to_a_point(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.extrude(bd.Pos(5.0, 5.0, 0.0) * bd.Rectangle(10.0, 10.0), 10.0)
    edge = (
        cube.edges()
        .filter_by(bd.Axis.Z)
        .filter_by_position(bd.Axis.X, 9.9, 10.1)
        .filter_by_position(bd.Axis.Y, 9.9, 10.1)
    )
    r0, r1 = _orient_pair_z(edge[0], 2.0, 0.0)
    return bd.fillet(edge, r0, end_radius=r1)


BUILDERS: dict[str, BuilderFn] = {
    "fillet/ball-and-post": _build_ball_and_post,
    "fillet/bezier-dome-one-edge": _build_bezier_dome_one_edge,
    "fillet/boss-s-curve": _build_boss_s_curve,
    "fillet/box-all-edges": _build_box_all_edges,
    "fillet/box-one-edge": _build_box_one_edge,
    "fillet/conic-edge": _build_conic_edge,
    "fillet/cylinder-rim": _build_cylinder_rim,
    "fillet/cylinder-rim-to-dome": _build_cylinder_rim_to_dome,
    "fillet/drafted-cross-inside-corners-run-into-its-rounds": _build_drafted_cross_inside_corners,
    "fillet/elliptic-boss-root": _build_elliptic_boss_root,
    "fillet/elliptic-cylinder-rim": _build_elliptic_cylinder_rim,
    "fillet/elliptic-hole-rim": _build_elliptic_hole_rim,
    "fillet/elliptic-section-cylinder-rim": _build_elliptic_section_cylinder_rim,
    "fillet/eye-across-a-bar": _build_eye_across_a_bar,
    "fillet/frame-rim-lobe-into-reverse-arc": _build_frame_rim_lobe_into_reverse_arc,
    "fillet/g2-edge": _build_g2_edge,
    "fillet/half-cylinder-every-edge-rounded": _build_half_cylinder_every_edge_rounded,
    "fillet/half-round-groove-knife-edges": _build_half_round_groove_knife_edges,
    "fillet/hole-waist": _build_hole_waist,
    "fillet/knife-edge": _build_knife_edge,
    "fillet/l-block-end-mixed-corner": _build_l_block_end_mixed_corner,
    "fillet/l-block-inside-consumed": _build_l_block_inside_consumed,
    "fillet/l-pocket-floor-round-as-tight-as-its-corners": _build_l_pocket_floor_round_as_tight_as_its_corners,
    "fillet/l-prism-convex-edges": _build_l_prism_convex_edges,
    "fillet/lobed-plate-rims": _build_lobed_plate_rims,
    "fillet/nearly-flat-ridge": _build_nearly_flat_ridge,
    "fillet/notched-cube-inside-corner": _build_notched_cube_inside_corner,
    "fillet/nurbs-cylinder-rim": _build_nurbs_cylinder_rim,
    "fillet/octahedron-all-edges": _build_octahedron_all_edges,
    "fillet/parabolic-cylinder-rim": _build_parabolic_cylinder_rim,
    "fillet/plate-full-round": _build_plate_full_round,
    "fillet/plate-rim-over-a-blended-lug": _build_plate_rim_over_a_blended_lug,
    "fillet/pocket-floor-round-as-tight-as-its-corners": _build_pocket_floor_round_as_tight_as_its_corners,
    "fillet/pocket-floor-round-eased-through-tighter-corners": _build_pocket_floor_round_eased_through_tighter_corners,
    "fillet/rectangular-pyramid-all-edges": _build_rectangular_pyramid_all_edges,
    "fillet/rib-end-rounded-a-hair-under-half-its-width": _build_rib_end_rounded_a_hair_under_half_its_width,
    "fillet/round-swallowing-a-tiny-face": _build_round_swallowing_a_tiny_face,
    "fillet/rounded-block-top-rim": _build_rounded_block_top_rim,
    "fillet/slab-half-round": _build_slab_half_round,
    "fillet/sliver-strip": _build_sliver_strip,
    "fillet/spline-boss-rim": _build_spline_boss_rim,
    "fillet/square-boss-root-mixed-corners": _build_square_boss_root_mixed_corners,
    "fillet/tee-of-two-cylinders": _build_tee_of_two_cylinders,
    "fillet/vane-on-a-spherical-crown": _build_vane_on_a_spherical_crown,
    "fillet/variable-radius-concave-edge": _build_variable_radius_concave_edge,
    "fillet/variable-radius-edge": _build_variable_radius_edge,
    "fillet/variable-radius-obtuse-edge": _build_variable_radius_obtuse_edge,
    "fillet/variable-radius-semicircular-rim": _build_variable_radius_semicircular_rim,
    "fillet/variable-radius-to-a-point": _build_variable_radius_to_a_point,
}
