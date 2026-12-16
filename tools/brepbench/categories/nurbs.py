"""BRepBench ``nurbs`` category builders (13 cases) via clean-room ``door.py`` API."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping, Sequence

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _de_casteljau_right(pts: Sequence[Sequence[float]], t: float) -> list[list[float]]:
    """Return the exact Bernstein sub-curve control points over ``[t, 1]``."""
    work = [[float(c) for c in p] for p in pts]
    n = len(work)
    out = [list(work[-1])]
    for r in range(1, n):
        work = [
            [(1.0 - t) * work[i][k] + t * work[i + 1][k] for k in range(3)]
            for i in range(n - r)
        ]
        out.append(list(work[-1]))
    out.reverse()
    return out


def _subdivide_bezier_grid(
    grid: Sequence[Sequence[Sequence[float]]],
    u0: float,
    v0: float,
) -> list[list[list[float]]]:
    """Exact de Casteljau subdivision of a tensor-product Bezier grid to ``[u0, 1] x [v0, 1]``."""
    cu = len(grid)
    cv = len(grid[0])
    step_u = [_de_casteljau_right([grid[i][j] for i in range(cu)], u0) for j in range(cv)]
    u_grid = [[step_u[j][i] for j in range(cv)] for i in range(cu)]
    if v0 == 0.0:
        return u_grid
    return [_de_casteljau_right(u_grid[i], v0) for i in range(cu)]


def build_height_patch_block(
    bd: Any,
    degree_u: int,
    degree_v: int,
    knots_u: Sequence[float],
    knots_v: Sequence[float],
    grid: Sequence[Sequence[Sequence[float]]],
    cap_z: float = 0.0,
    weights: Sequence[Sequence[float]] | None = None,
    cap_above: bool = False,
) -> Any:
    """Build a closed B-rep block bounded by a planar cap at ``cap_z``,
    four ruled planar side walls, and a NURBS/Bezier surface ``grid``.

    ``grid`` is indexed ``grid[i][j]`` with ``0 <= i < cu`` and ``0 <= j < cv``.
    When ``cap_above`` is False, the patch is on top (+Z) and ``cap_z`` is the
    floor (-Z); when ``cap_above`` is True, the patch is on the bottom (-Z) and
    ``cap_z`` is the ceiling (+Z).
    """
    cu = len(grid)
    cv = len(grid[0])
    ku = [float(k) for k in knots_u]
    kv = [float(k) for k in knots_v]
    wgrid = (
        [[1.0 for _ in range(cv)] for _ in range(cu)]
        if weights is None
        else [[float(weights[i][j]) for j in range(cv)] for i in range(cu)]
    )

    p00 = [float(c) for c in grid[0][0]]
    p10 = [float(c) for c in grid[cu - 1][0]]
    p11 = [float(c) for c in grid[cu - 1][cv - 1]]
    p01 = [float(c) for c in grid[0][cv - 1]]
    vertices = [
        [p00[0], p00[1], float(cap_z)],
        [p10[0], p10[1], float(cap_z)],
        [p11[0], p11[1], float(cap_z)],
        [p01[0], p01[1], float(cap_z)],
        p00,
        p10,
        p11,
        p01,
    ]

    patch_pts = [[float(c) for c in grid[i][j]] for j in range(cv) for i in range(cu)]
    patch_wts = [wgrid[i][j] for j in range(cv) for i in range(cu)]
    nets: list[dict[str, Any]] = [
        {
            "degree_u": degree_u,
            "degree_v": degree_v,
            "knots_u": ku,
            "knots_v": kv,
            "points": patch_pts,
            "weights": patch_wts,
        }
    ]

    def _side_net(deg: int, knots: Sequence[float], edge_pts: list[list[float]], edge_wts: list[float]) -> dict[str, Any]:
        bot_row = [[p[0], p[1], float(cap_z)] for p in edge_pts]
        top_row = [list(p) for p in edge_pts]
        if cap_above:
            pts = top_row + bot_row
            wts = list(edge_wts) + list(edge_wts)
        else:
            pts = bot_row + top_row
            wts = list(edge_wts) + list(edge_wts)
        return {
            "degree_u": deg,
            "degree_v": 1,
            "knots_u": [float(k) for k in knots],
            "knots_v": [0.0, 0.0, 1.0, 1.0],
            "points": pts,
            "weights": wts,
        }

    ku_rev = [1.0 - k for k in reversed(ku)]
    kv_rev = [1.0 - k for k in reversed(kv)]
    nets.append(_side_net(degree_u, ku, [list(grid[i][0]) for i in range(cu)], [wgrid[i][0] for i in range(cu)]))
    nets.append(_side_net(degree_v, kv, [list(grid[cu - 1][j]) for j in range(cv)], [wgrid[cu - 1][j] for j in range(cv)]))
    nets.append(_side_net(degree_u, ku_rev, [list(grid[i][cv - 1]) for i in range(cu - 1, -1, -1)], [wgrid[i][cv - 1] for i in range(cu - 1, -1, -1)]))
    nets.append(_side_net(degree_v, kv_rev, [list(grid[0][j]) for j in range(cv - 1, -1, -1)], [wgrid[0][j] for j in range(cv - 1, -1, -1)]))

    unit_uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    if not cap_above:
        faces = [
            [0, 3, 2, 1],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
            [4, 5, 6, 7],
        ]
        face_nets = [
            {"face": 1, "net": 1, "loop_uv": unit_uv},
            {"face": 2, "net": 2, "loop_uv": unit_uv},
            {"face": 3, "net": 3, "loop_uv": unit_uv},
            {"face": 4, "net": 4, "loop_uv": unit_uv},
            {"face": 5, "net": 0, "loop_uv": unit_uv},
        ]
    else:
        faces = [
            [0, 1, 2, 3],
            [4, 5, 1, 0],
            [5, 6, 2, 1],
            [6, 7, 3, 2],
            [7, 4, 0, 3],
            [7, 6, 5, 4],
        ]
        face_nets = [
            {"face": 1, "net": 1, "loop_uv": unit_uv},
            {"face": 2, "net": 2, "loop_uv": unit_uv},
            {"face": 3, "net": 3, "loop_uv": unit_uv},
            {"face": 4, "net": 4, "loop_uv": unit_uv},
            {"face": 5, "net": 0, "loop_uv": [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]},
        ]
    return bd.brep_solid(vertices, faces, nets, face_nets)


def _bezier_dome_solid(bd: Any) -> Any:
    zs = [
        [4.0, 6.0, 7.0, 5.0],
        [6.0, 14.0, 12.0, 7.0],
        [5.0, 13.0, 16.0, 8.0],
        [3.0, 6.0, 8.0, 6.0],
    ]
    grid = [[[20.0 * i / 3.0, 20.0 * j / 3.0, zs[i][j]] for j in range(4)] for i in range(4)]
    knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]
    return build_height_patch_block(bd, 3, 3, knots, knots, grid, cap_z=0.0)


def _build_bezier_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    return _bezier_dome_solid(bd)


def _build_bspline_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    xs = [0.0, 3.0, 7.0, 11.0, 16.0, 20.0]
    ys = [0.0, 5.0, 10.0, 15.0, 20.0]
    zs = [
        [3.0, 5.0, 6.0, 5.0, 4.0],
        [5.0, 9.0, 11.0, 8.0, 5.0],
        [6.0, 12.0, 15.0, 10.0, 6.0],
        [4.0, 10.0, 18.0, 9.0, 5.0],
        [5.0, 8.0, 9.0, 7.0, 4.0],
        [2.0, 4.0, 5.0, 4.0, 3.0],
    ]
    grid = [[[xs[i], ys[j], zs[i][j]] for j in range(5)] for i in range(6)]
    knots_u = [0.0, 0.0, 0.0, 0.0, 0.4, 0.4, 1.0, 1.0, 1.0, 1.0]
    knots_v = [0.0, 0.0, 0.0, 0.0, 1.0 / 3.0, 1.0, 1.0, 1.0, 1.0]
    return build_height_patch_block(bd, 3, 3, knots_u, knots_v, grid, cap_z=0.0)


def _build_cuspidal_patch_sliced_through_its_cusp(bd: Any, _p: Mapping[str, float]) -> Any:
    xs = [1.0, -1.0 / 3.0, -1.0 / 3.0, 1.0]
    zs = [-0.5, 1.5, -0.5, 1.5]
    raw_grid = [[[xs[i], float(j), zs[i] + 0.1 * j] for j in range(2)] for i in range(4)]
    sub_grid = _subdivide_bezier_grid(raw_grid, 11.0 / 20.0, 0.0)
    ku = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]
    kv = [0.0, 0.0, 1.0, 1.0]
    block = build_height_patch_block(bd, 3, 1, ku, kv, sub_grid, cap_z=0.0)
    plane = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(0.0, -1.1, 1.0))
    return bd.split(block, bisect_by=plane, keep=bd.Keep.BOTTOM)


def _build_drilled_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    dome = _bezier_dome_solid(bd)
    hole = bd.Cylinder(3.0, 40.0).moved(bd.Pos(12.0, 8.0, 8.0))
    return dome - hole


def _build_drum_in_nurbs_sleeve(bd: Any, _p: Mapping[str, float]) -> Any:
    drum = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    sub = 4
    w1 = math.sqrt(0.5)
    inv_w = math.sqrt(2.0)

    def _conic_u(th: float, th0: float, th1: float) -> float:
        alpha = 0.5 * (th1 - th0)
        phi = th - 0.5 * (th0 + th1)
        return 0.5 * (1.0 + math.tan(0.5 * phi) / math.tan(0.5 * alpha))

    u_stops = [_conic_u(s * (0.5 * math.pi) / sub, 0.0, 0.5 * math.pi) for s in range(sub + 1)]
    vertices: list[list[float]] = []
    in_bot: list[int] = []
    in_top: list[int] = []
    out_bot: list[int] = []
    out_top: list[int] = []
    n_ring = 4 * sub
    for k in range(n_ring):
        # Start at (0, 5) = pi/2 to match the spec's NURBS cylinder parameterization.
        th = 0.5 * math.pi + k * (2.0 * math.pi) / n_ring
        c, s = math.cos(th), math.sin(th)
        in_bot.append(len(vertices))
        vertices.append([5.0 * c, 5.0 * s, 2.0])
        in_top.append(len(vertices))
        vertices.append([5.0 * c, 5.0 * s, 8.0])
        out_bot.append(len(vertices))
        vertices.append([7.0 * c, 7.0 * s, 2.0])
        out_top.append(len(vertices))
        vertices.append([7.0 * c, 7.0 * s, 8.0])

    # Explicit 9x2 NURBS cylinder from the spec (seam at (0, 5), weights 1, sqrt(2)/2, ...).
    in_xy = [
        (0.0, 5.0), (-5.0, 5.0), (-5.0, 0.0), (-5.0, -5.0), (0.0, -5.0),
        (5.0, -5.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0),
    ]
    nurbs_w = [1.0, w1, 1.0, w1, 1.0, w1, 1.0, w1, 1.0]
    knots_9 = [0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0]
    knots_v = [0.0, 0.0, 1.0, 1.0]
    inner_pts = [[p[0], p[1], z] for z in (2.0, 8.0) for p in in_xy]
    inner_wts = nurbs_w + nurbs_w

    faces: list[list[int]] = []
    nets: list[dict[str, Any]] = [
        {
            "degree_u": 2,
            "degree_v": 1,
            "knots_u": knots_9,
            "knots_v": knots_v,
            "points": inner_pts,
            "weights": inner_wts,
        }
    ]
    face_nets: list[dict[str, Any]] = []
    knots_q = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    w_q = [1.0, w1, 1.0]

    for q in range(4):
        th_a = 0.5 * math.pi + q * 0.5 * math.pi
        th_b = th_a + 0.5 * math.pi
        th_m = 0.5 * (th_a + th_b)
        e_dir = [
            [math.cos(th_a), math.sin(th_a)],
            [math.cos(th_m) * inv_w, math.sin(th_m) * inv_w],
            [math.cos(th_b), math.sin(th_b)],
        ]
        # Inner bore quadrant (referencing the single 9x2 NURBS cylinder net[0]).
        u0 = 0.25 * q
        f_in = [in_bot[(q * sub + s) % n_ring] for s in range(sub, -1, -1)] + [
            in_top[(q * sub + s) % n_ring] for s in range(sub + 1)
        ]
        uv_in = [[u0 + 0.25 * u_stops[s], 0.0] for s in range(sub, -1, -1)] + [
            [u0 + 0.25 * u_stops[s], 1.0] for s in range(sub + 1)
        ]
        face_nets.append({"face": len(faces), "net": 0, "loop_uv": uv_in})
        faces.append(f_in)

        # Outer wall quadrant.
        pts_out = [[7.0 * e[0], 7.0 * e[1], z] for z in (2.0, 8.0) for e in e_dir]
        net_out = len(nets)
        nets.append(
            {
                "degree_u": 2,
                "degree_v": 1,
                "knots_u": knots_q,
                "knots_v": knots_v,
                "points": pts_out,
                "weights": w_q + w_q,
            }
        )
        f_out = [out_bot[(q * sub + s) % n_ring] for s in range(sub + 1)] + [
            out_top[(q * sub + s) % n_ring] for s in range(sub, -1, -1)
        ]
        uv_out = [[u_stops[s], 0.0] for s in range(sub + 1)] + [
            [u_stops[s], 1.0] for s in range(sub, -1, -1)
        ]
        face_nets.append({"face": len(faces), "net": net_out, "loop_uv": uv_out})
        faces.append(f_out)

        # Bottom and top annulus quadrants.
        for z_val, is_top in ((2.0, False), (8.0, True)):
            pts_ann = [[r * e[0], r * e[1], z_val] for r in (5.0, 7.0) for e in e_dir]
            net_ann = len(nets)
            nets.append(
                {
                    "degree_u": 2,
                    "degree_v": 1,
                    "knots_u": knots_q,
                    "knots_v": knots_v,
                    "points": pts_ann,
                    "weights": w_q + w_q,
                }
            )
            ring_in = in_top if is_top else in_bot
            ring_out = out_top if is_top else out_bot
            f_ann = [ring_in[(q * sub + s) % n_ring] for s in range(sub + 1)] + [
                ring_out[(q * sub + s) % n_ring] for s in range(sub, -1, -1)
            ]
            uv_ann = [[u_stops[s], 0.0] for s in range(sub + 1)] + [
                [u_stops[s], 1.0] for s in range(sub, -1, -1)
            ]
            if is_top:
                f_ann.reverse()
                uv_ann.reverse()
            face_nets.append({"face": len(faces), "net": net_ann, "loop_uv": uv_ann})
            faces.append(f_ann)

    sleeve = bd.brep_solid(vertices, faces, nets, face_nets)
    return drum + sleeve


def _build_flat_bspline_slabs_united(bd: Any, _p: Mapping[str, float]) -> Any:
    xs1 = [0.0, 2.0, 7.0, 10.0]
    ys1 = [0.0, 4.0, 5.0, 10.0]
    grid1 = [[[xs1[i], ys1[j], 4.0] for j in range(4)] for i in range(4)]
    k3 = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]
    slab1 = build_height_patch_block(bd, 3, 3, k3, k3, grid1, cap_z=0.0, cap_above=False)

    xs2 = [5.0, 12.0, 15.0]
    ys2 = [3.0, 4.0, 13.0]
    grid2 = [[[xs2[i], ys2[j], 4.0] for j in range(3)] for i in range(3)]
    k2 = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    slab2 = build_height_patch_block(bd, 2, 2, k2, k2, grid2, cap_z=7.0, cap_above=True)
    return slab1 + slab2


def _build_folded_patch_notched_at_its_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    xs = [1.0, 0.0, -1.0 / 3.0, 0.0, 1.0]
    zs = [0.8, 0.2, 0.8, 0.2, 0.8]
    raw_grid = [[[xs[i], float(j), zs[i] + 0.1 * j] for j in range(2)] for i in range(5)]
    sub_grid = _subdivide_bezier_grid(raw_grid, 13.0 / 20.0, 0.0)
    ku = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0]
    kv = [0.0, 0.0, 1.0, 1.0]
    block = build_height_patch_block(bd, 4, 1, ku, kv, sub_grid, cap_z=0.0)
    notch = bd.Box(0.45, 1.5, 4.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Pos(0.05, -1.0, -1.0)
    )
    return block - notch


def _barrel_vault_block(bd: Any) -> Any:
    ys = [-12.0, 0.0, 12.0]
    zs = [10.0, 26.0, 10.0]
    ws = [1.0, 0.6, 1.0]
    grid = [[[float(x), ys[j], zs[j]] for j in range(3)] for x in (-12.0, 12.0)]
    wgrid = [[ws[j] for j in range(3)] for _ in range(2)]
    ku = [0.0, 0.0, 1.0, 1.0]
    kv = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    return build_height_patch_block(bd, 1, 2, ku, kv, grid, cap_z=0.0, weights=wgrid)


def _build_groin_vault(bd: Any, _p: Mapping[str, float]) -> Any:
    v1 = _barrel_vault_block(bd)
    v2 = _barrel_vault_block(bd).rotate(bd.Axis.Z, 90.0)
    return v1 & v2


def _build_lens_of_two_nurbs_balls(bd: Any, _p: Mapping[str, float]) -> Any:
    arc = bd.Edge.make_arc((0.0, 0.0, 0.0), 5.0, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -90.0, 90.0)
    axis_line = bd.Line((0.0, 0.0, 5.0), (0.0, 0.0, -5.0))
    half_disk = bd.Face(bd.Wire([arc, axis_line]))
    b1 = bd.revolve(half_disk, axis=bd.Axis.Z).moved(bd.Pos(-3.0, 0.0, 0.0))
    b2 = bd.revolve(half_disk, axis=bd.Axis.Z).moved(bd.Pos(3.0, 0.0, 0.0))
    return b1 & b2


def _build_patch_over_near_layer_pierced(bd: Any, _p: Mapping[str, float]) -> Any:
    xs = [1.0, 0.0, -1.0 / 3.0, 0.0, 1.0]
    zs = [0.799, 401.0 / 2000.0, 0.8, 399.0 / 2000.0, 0.801]
    raw_grid = [[[xs[i], float(j), zs[i] + 0.1 * j] for j in range(2)] for i in range(5)]
    sub_grid = _subdivide_bezier_grid(raw_grid, 13.0 / 20.0, 0.0)
    ku = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0]
    kv = [0.0, 0.0, 1.0, 1.0]
    block = build_height_patch_block(bd, 4, 1, ku, kv, sub_grid, cap_z=0.0)
    hole = bd.Box(0.3, 0.3, 4.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Pos(0.4, 0.3, -1.0)
    )
    return block - hole


def _build_pinched_patch_sliced_beside_its_pinch(bd: Any, _p: Mapping[str, float]) -> Any:
    xs = [-1.0, 1.0, -1.0, 1.0]
    ss = [-1.0, -1.0 / 3.0, 1.0 / 3.0, 1.0]
    raw_grid = [[[xs[i], xs[j], 0.5 + ss[i] * ss[j]] for j in range(4)] for i in range(4)]
    sub_grid = _subdivide_bezier_grid(raw_grid, 11.0 / 20.0, 11.0 / 20.0)
    knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]
    block = build_height_patch_block(bd, 3, 3, knots, knots, sub_grid, cap_z=0.0)
    plane = bd.Plane(origin=(-13.0 / 250.0, 0.0, 0.0), z_dir=(-1.0, 1.0, 0.1))
    return bd.split(block, bisect_by=plane, keep=bd.Keep.BOTTOM)


def _build_sliced_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    dome = _bezier_dome_solid(bd)
    plane = bd.Plane(origin=(0.0, 0.0, 4.0), z_dir=(-0.5, 0.0, 1.0))
    return bd.split(dome, bisect_by=plane, keep=bd.Keep.BOTTOM)


def _build_vault_tangent_plane(bd: Any, _p: Mapping[str, float]) -> Any:
    vault = _barrel_vault_block(bd)
    return bd.split(vault, bisect_by=bd.Plane.XY.offset(16.0), keep=bd.Keep.BOTTOM)


BUILDERS: dict[str, BuilderFn] = {
    "nurbs/bezier-dome": _build_bezier_dome,
    "nurbs/bspline-dome": _build_bspline_dome,
    "nurbs/cuspidal-patch-sliced-through-its-cusp": _build_cuspidal_patch_sliced_through_its_cusp,
    "nurbs/drilled-dome": _build_drilled_dome,
    "nurbs/drum-in-a-nurbs-sleeve": _build_drum_in_nurbs_sleeve,
    "nurbs/flat-bspline-slabs-united": _build_flat_bspline_slabs_united,
    "nurbs/folded-patch-notched-at-its-rim": _build_folded_patch_notched_at_its_rim,
    "nurbs/groin-vault": _build_groin_vault,
    "nurbs/lens-of-two-nurbs-balls": _build_lens_of_two_nurbs_balls,
    "nurbs/patch-over-a-near-layer-pierced": _build_patch_over_near_layer_pierced,
    "nurbs/pinched-patch-sliced-beside-its-pinch": _build_pinched_patch_sliced_beside_its_pinch,
    "nurbs/sliced-dome": _build_sliced_dome,
    "nurbs/vault-tangent-plane": _build_vault_tangent_plane,
}
