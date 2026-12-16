"""Clean-room BRepBench builders for the ``boolean`` category (38 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_boss_on_a_lobe_of_the_same_radius(bd: Any, _p: Mapping[str, float]) -> Any:
    m = 30.0
    r_lobe = 10.0
    w = 4.0
    rho = 6.0
    beta = math.asin((w + rho) / (r_lobe + rho))
    beta_deg = math.degrees(beta)
    xc = m - (r_lobe + rho) * math.cos(beta)
    yc = w + rho
    tx_off = r_lobe * math.cos(beta)
    ty = r_lobe * math.sin(beta)

    nz = (0.0, 0.0, -1.0)
    pz = (0.0, 0.0, 1.0)
    px = (1.0, 0.0, 0.0)

    edges = [
        bd.Edge.make_line((xc, w, 0.0), (-xc, w, 0.0)),
        bd.Edge.make_arc((-xc, yc, 0.0), rho, nz, px, 90.0, 180.0 - beta_deg),
        bd.Edge.make_arc((-m, 0.0, 0.0), r_lobe, pz, px, beta_deg, 360.0 - beta_deg),
        bd.Edge.make_arc((-xc, -yc, 0.0), rho, nz, px, 180.0 + beta_deg, 270.0),
        bd.Edge.make_line((-xc, -w, 0.0), (xc, -w, 0.0)),
        bd.Edge.make_arc((xc, -yc, 0.0), rho, nz, px, 270.0, 360.0 - beta_deg),
        bd.Edge.make_arc((m, 0.0, 0.0), r_lobe, pz, px, -180.0 + beta_deg, 180.0 - beta_deg),
        bd.Edge.make_arc((xc, yc, 0.0), rho, nz, px, beta_deg, 90.0),
    ]
    plate = bd.extrude(bd.Face(bd.Wire(edges)), 10.0)
    boss = bd.Cylinder(
        r_lobe,
        30.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((m, 0.0, 0.0)))
    return plate + boss


def _build_box_minus_through_cylinder(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    cyl = bd.Cylinder(
        3.0,
        12.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((5.0, 5.0, -1.0)))
    return box - cyl


def _build_boxes_common(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    b = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((5.0, 5.0, 0.0))
    )
    return a & b


def _build_boxes_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    b = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((5.0, 5.0, 0.0))
    )
    return a - b


def _build_boxes_sharing_a_face(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    b = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((10.0, 0.0, 0.0))
    )
    return a + b


def _build_boxes_sharing_part_of_a_face(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    b = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((5.0, 0.0, 10.0))
    )
    return a + b


def _build_boxes_union(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    b = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN)).moved(
        bd.Location((5.0, 5.0, 0.0))
    )
    return a + b


def _build_chain_of_three_balls(bd: Any, _p: Mapping[str, float]) -> Any:
    b1 = bd.Sphere(5.0)
    b2 = bd.Sphere(4.0).moved(bd.Location((7.0, 0.0, 0.0)))
    b3 = bd.Sphere(3.0).moved(bd.Location((10.0, 4.0, 0.0)))
    return (b1 + b2) + b3


def _build_chain_of_three_balls_halved(bd: Any, _p: Mapping[str, float]) -> Any:
    chain = _build_chain_of_three_balls(bd, _p)
    return bd.split(chain, bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)


def _build_countersink_undercutting_a_counterbore(bd: Any, _p: Mapping[str, float]) -> Any:
    disc = bd.Cylinder(100.0, 40.0)
    cbore = bd.Cylinder(
        60.0,
        25.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    )
    hole = bd.Cylinder(
        3.5,
        15.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((59.9, 0.0, -15.0)))
    sink = bd.Cone(
        0.0,
        4.0,
        4.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((59.9, 0.0, -4.0)))
    return ((disc - cbore) - hole) - sink


def _build_cross_drilled_cube(bd: Any, _p: Mapping[str, float]) -> Any:
    sol = bd.Box(30.0, 30.0, 30.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    coords = (7.5, 15.0, 22.5)
    for y in coords:
        sol = sol - bd.Cylinder(2.5, 34.0, rotation=(0.0, 90.0, 0.0)).moved(
            bd.Location((15.0, y, 15.0))
        )
    for x in coords:
        sol = sol - bd.Cylinder(2.5, 34.0, rotation=(90.0, 0.0, 0.0)).moved(
            bd.Location((x, 15.0, 15.0))
        )
    for x in coords:
        for y in coords:
            sol = sol - bd.Cylinder(2.5, 34.0).moved(bd.Location((x, y, 15.0)))
    return sol


def _build_diamond_plug_square_bore(bd: Any, _p: Mapping[str, float]) -> Any:
    stock = bd.Box(4.0, 4.0, 1.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    bore = bd.Box(2.0, 2.0, 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -0.5))
    )
    diamond = bd.extrude(
        bd.Face(bd.Polygon((1.5, 0.0), (0.0, 1.5), (-1.5, 0.0), (0.0, -1.5))),
        1.0,
    )
    return (stock - bore) + diamond


def _build_drilled_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    sol = bd.Box(100.0, 20.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    for k in range(1, 10):
        hole = bd.Cylinder(
            2.0,
            12.0,
            align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
        ).moved(bd.Location((10.0 * k, 10.0, -1.0)))
        sol = sol - hole
    return sol


def _build_elbow_tighter_than_its_tube(bd: Any, _p: Mapping[str, float]) -> Any:
    r_bend = 18.0
    r_tube = 20.0
    leg_len = 40.0
    ang = math.degrees(math.acos(-r_bend / r_tube))
    z_apex = math.sqrt(r_tube * r_tube - r_bend * r_bend)
    arc = bd.Edge.make_arc(
        (r_bend, 0.0, 0.0),
        r_tube,
        (0.0, -1.0, 0.0),
        (1.0, 0.0, 0.0),
        -ang,
        ang,
    )
    chord = bd.Edge.make_line((0.0, 0.0, z_apex), (0.0, 0.0, -z_apex))
    turn_z = bd.revolve(bd.Face(bd.Wire([arc, chord])), axis=bd.Axis.Z, revolution_arc=90.0)
    turn_y = bd.Plane(origin=(0.0, 0.0, 0.0), x_dir=(0.0, 0.0, 1.0), z_dir=(0.0, 1.0, 0.0)).location * turn_z
    leg_x = bd.Cylinder(
        r_tube,
        leg_len,
        rotation=(0.0, 90.0, 0.0),
    ).moved(bd.Location((-0.5 * leg_len, 0.0, r_bend)))
    leg_z = bd.Cylinder(
        r_tube,
        leg_len,
    ).moved(bd.Location((r_bend, 0.0, -0.5 * leg_len)))
    return (turn_y + leg_x) + leg_z


def _icosahedron_62_dirs() -> list[tuple[float, float, float]]:
    phi = 0.5 * (1.0 + math.sqrt(5.0))
    verts = []
    for s1 in (-1.0, 1.0):
        for s2 in (-1.0, 1.0):
            verts.append((0.0, s1, s2 * phi))
            verts.append((s1, s2 * phi, 0.0))
            verts.append((s2 * phi, 0.0, s1))

    def _norm(v: tuple[float, float, float]) -> tuple[float, float, float]:
        L = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
        return (v[0] / L, v[1] / L, v[2] / L)

    dirs = [_norm(v) for v in verts]
    n = len(verts)
    for i in range(n):
        for j in range(i + 1, n):
            dx = verts[i][0] - verts[j][0]
            dy = verts[i][1] - verts[j][1]
            dz = verts[i][2] - verts[j][2]
            if abs(dx * dx + dy * dy + dz * dz - 4.0) < 1e-6:
                dirs.append(
                    _norm(
                        (
                            0.5 * (verts[i][0] + verts[j][0]),
                            0.5 * (verts[i][1] + verts[j][1]),
                            0.5 * (verts[i][2] + verts[j][2]),
                        )
                    )
                )
    for i in range(n):
        for j in range(i + 1, n):
            d_ij = sum((verts[i][k] - verts[j][k]) ** 2 for k in range(3))
            if abs(d_ij - 4.0) > 1e-6:
                continue
            for k in range(j + 1, n):
                d_ik = sum((verts[i][m] - verts[k][m]) ** 2 for m in range(3))
                d_jk = sum((verts[j][m] - verts[k][m]) ** 2 for m in range(3))
                if abs(d_ik - 4.0) < 1e-6 and abs(d_jk - 4.0) < 1e-6:
                    dirs.append(
                        _norm(
                            (
                                (verts[i][0] + verts[j][0] + verts[k][0]) / 3.0,
                                (verts[i][1] + verts[j][1] + verts[k][1]) / 3.0,
                                (verts[i][2] + verts[j][2] + verts[k][2]) / 3.0,
                            )
                        )
                    )
    return dirs


def _build_golf_ball(bd: Any, _p: Mapping[str, float]) -> Any:
    sol = bd.Sphere(10.0)
    for ux, uy, uz in _icosahedron_62_dirs():
        dimple = bd.Sphere(1.2).moved(bd.Location((10.6 * ux, 10.6 * uy, 10.6 * uz)))
        sol = sol - dimple
    return sol


def _build_half_cylinder_boss_tangent(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    cyl = bd.Cylinder(
        5.0,
        10.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((10.0, 5.0, 0.0)))
    return box + cyl


def _build_half_torus(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.split(bd.Torus(10.0, 2.0), bisect_by=bd.Plane.YZ, keep=bd.Keep.TOP)


def _build_hemisphere(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)


def _build_indexed_pattern(bd: Any, _p: Mapping[str, float]) -> Any:
    sol = bd.Cylinder(
        20.0,
        5.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.0, 0.0, -5.0)))
    for k in range(6):
        ang = math.radians(60.0 * k)
        hole = bd.Cylinder(
            2.0,
            7.0,
            align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
        ).moved(bd.Location((12.0 * math.cos(ang), 12.0 * math.sin(ang), -6.0)))
        sol = sol - hole
    return sol


def _build_linked_tori(bd: Any, _p: Mapping[str, float]) -> Any:
    t1 = bd.Torus(3.0, 0.5)
    t2 = bd.Torus(3.0, 0.5).rotate(bd.Axis.X, 90.0).moved(bd.Location((3.0, 0.0, 0.0)))
    return t1 + t2


def _build_napkin_ring(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.0) - bd.Cylinder(3.0, 12.0)


def _build_nested_shells(bd: Any, _p: Mapping[str, float]) -> Any:
    s1 = bd.Sphere(10.0) - bd.Sphere(8.0).moved(bd.Location((1.0, 0.0, 0.0)))
    s2 = bd.Sphere(6.0).moved(bd.Location((1.0, 1.0, 0.0))) - bd.Sphere(4.0).moved(
        bd.Location((1.0, 1.0, 1.0))
    )
    s3 = bd.Sphere(2.0).moved(bd.Location((1.0, 1.5, 1.5)))
    return (s1 + s2) + s3


def _build_offset_hole_sphere(bd: Any, _p: Mapping[str, float]) -> Any:
    ball = bd.Sphere(20.0)
    bore = bd.Cylinder(6.0, 44.0, rotation=(90.0, 0.0, 0.0)).moved(bd.Location((5.0, 0.0, 0.0)))
    return ball - bore


def _build_plate_cross_drilled_through_its_holes(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(14.0, 8.0, 4.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    h1 = bd.Cylinder(1.25, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((3.5, 4.0, -1.0))
    )
    h2 = bd.Cylinder(1.25, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.5, 4.0, -1.0))
    )
    bore = bd.Cylinder(1.4, 16.0, rotation=(0.0, 90.0, 0.0)).moved(
        bd.Location((7.0, 4.5, 2.0))
    )
    return ((plate - h1) - h2) - bore


def _build_reuleaux_tetrahedron(bd: Any, _p: Mapping[str, float]) -> Any:
    s = 10.0
    b1 = bd.Sphere(s)
    b2 = bd.Sphere(s).moved(bd.Location((s, 0.0, 0.0)))
    b3 = bd.Sphere(s).moved(bd.Location((0.5 * s, 0.5 * s * math.sqrt(3.0), 0.0)))
    b4 = bd.Sphere(s).moved(
        bd.Location((0.5 * s, s * math.sqrt(3.0) / 6.0, s * math.sqrt(2.0 / 3.0)))
    )
    return ((b1 & b2) & b3) & b4


def _build_ring_of_balls(bd: Any, _p: Mapping[str, float]) -> Any:
    sol = bd.Sphere(3.0).moved(bd.Location((10.0, 0.0, 0.0)))
    for k in range(1, 12):
        ang = math.radians(30.0 * k)
        sol = sol + bd.Sphere(3.0).moved(bd.Location((10.0 * math.cos(ang), 10.0 * math.sin(ang), 0.0)))
    return sol


def _build_skew_cylinders_united(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Cylinder(7.5, 30.0)
    dx, dy, dz = 6.0, 3.0, -1.0
    L = math.sqrt(dx * dx + dy * dy + dz * dz)
    ux, uy, uz = dx / L, dy / L, dz / L
    center = (-10.0 + 15.0 * ux, -8.0 + 15.0 * uy, 5.0 + 15.0 * uz)
    c2 = bd.Plane(origin=center, z_dir=(ux, uy, uz)).location * bd.Cylinder(7.5, 30.0)
    return c1 + c2


def _build_sphere_lens(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.0) & bd.Sphere(5.0).moved(bd.Location((6.0, 0.0, 0.0)))


def _build_sphere_pocket(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MAX))
    return block - bd.Sphere(5.0)


def _build_spheres_union(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.0) + bd.Sphere(5.0).moved(bd.Location((6.0, 0.0, 0.0)))


def _build_steinmetz_common(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Cylinder(5.0, 30.0, rotation=(0.0, 90.0, 0.0))
    c2 = bd.Cylinder(5.0, 30.0, rotation=(90.0, 0.0, 0.0))
    return c1 & c2


def _build_steinmetz_union(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Cylinder(5.0, 30.0, rotation=(0.0, 90.0, 0.0))
    c2 = bd.Cylinder(5.0, 30.0, rotation=(90.0, 0.0, 0.0))
    return c1 + c2


def _build_stepped_shaft(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    c2 = bd.Cylinder(3.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 10.0))
    )
    return c1 + c2


def _build_thread_crest_on_the_shank_across_its_runout(bd: Any, _p: Mapping[str, float]) -> Any:
    pitch = 1.25
    r_maj = 4.0
    r_min = r_maj - 5.0 * math.sqrt(3.0) * pitch / 16.0
    shank_prof = bd.Face(
        bd.Wire.make_polygon(
            [
                (0.0, 0.0, 0.0),
                (r_maj, 0.0, 0.0),
                (r_maj, 0.0, 7.5),
                (r_min, 0.0, 10.625),
                (r_min, 0.0, 18.125),
                (0.0, 0.0, 18.125),
                (0.0, 0.0, 0.0),
            ],
            close=False,
        )
    )
    shank = bd.revolve(shank_prof, axis=bd.Axis.Z)

    r_in = 3.2
    w_in = pitch / 8.0 + (r_maj - r_in) * 2.0 / math.sqrt(3.0)
    w_out = pitch / 8.0
    z0 = 5.0
    ridge_prof = bd.Face(
        bd.Wire.make_polygon(
            [
                (r_in, 0.0, z0 - 0.5 * w_in),
                (r_maj, 0.0, z0 - 0.5 * w_out),
                (r_maj, 0.0, z0 + 0.5 * w_out),
                (r_in, 0.0, z0 + 0.5 * w_in),
                (r_in, 0.0, z0 - 0.5 * w_in),
            ],
            close=False,
        )
    )
    helix = bd.Helix(pitch=pitch, height=12.0, radius=r_in, center=(0.0, 0.0, z0))
    ridge = bd.sweep(ridge_prof, helix, is_frenet=True)
    trim_cyl = bd.Cylinder(
        r_maj + 0.5,
        15.625 - 6.25,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.0, 0.0, 6.25)))
    return shank + (ridge & trim_cyl)


def _build_tori_common(bd: Any, _p: Mapping[str, float]) -> Any:
    t1 = bd.Torus(5.0, 2.0).moved(bd.Location((0.0, 0.0, -1.0)))
    t2 = bd.Torus(5.0, 2.0).moved(bd.Location((0.0, 0.0, 1.0)))
    return t1 & t2


def _build_tube(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    inner = bd.Cylinder(3.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -1.0))
    )
    return outer - inner


def _build_tube_flush_ends(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    inner = bd.Cylinder(3.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return outer - inner


def _build_unequal_lens_aslant(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.511) & bd.Sphere(3.317).moved(bd.Location((4.231, 3.467, 2.653)))


BUILDERS: dict[str, BuilderFn] = {
    "boolean/boss-on-a-lobe-of-the-same-radius": _build_boss_on_a_lobe_of_the_same_radius,
    "boolean/box-minus-through-cylinder": _build_box_minus_through_cylinder,
    "boolean/boxes-common": _build_boxes_common,
    "boolean/boxes-cut": _build_boxes_cut,
    "boolean/boxes-sharing-a-face": _build_boxes_sharing_a_face,
    "boolean/boxes-sharing-part-of-a-face": _build_boxes_sharing_part_of_a_face,
    "boolean/boxes-union": _build_boxes_union,
    "boolean/chain-of-three-balls": _build_chain_of_three_balls,
    "boolean/chain-of-three-balls-halved": _build_chain_of_three_balls_halved,
    "boolean/countersink-undercutting-a-counterbore": _build_countersink_undercutting_a_counterbore,
    "boolean/cross-drilled-cube": _build_cross_drilled_cube,
    "boolean/diamond-plug-square-bore": _build_diamond_plug_square_bore,
    "boolean/drilled-plate": _build_drilled_plate,
    "boolean/elbow-tighter-than-its-tube": _build_elbow_tighter_than_its_tube,
    "boolean/golf-ball": _build_golf_ball,
    "boolean/half-cylinder-boss-tangent": _build_half_cylinder_boss_tangent,
    "boolean/half-torus": _build_half_torus,
    "boolean/hemisphere": _build_hemisphere,
    "boolean/indexed-pattern": _build_indexed_pattern,
    "boolean/linked-tori": _build_linked_tori,
    "boolean/napkin-ring": _build_napkin_ring,
    "boolean/nested-shells": _build_nested_shells,
    "boolean/offset-hole-sphere": _build_offset_hole_sphere,
    "boolean/plate-cross-drilled-through-its-holes": _build_plate_cross_drilled_through_its_holes,
    "boolean/reuleaux-tetrahedron": _build_reuleaux_tetrahedron,
    "boolean/ring-of-balls": _build_ring_of_balls,
    "boolean/skew-cylinders-united": _build_skew_cylinders_united,
    "boolean/sphere-lens": _build_sphere_lens,
    "boolean/sphere-pocket": _build_sphere_pocket,
    "boolean/spheres-union": _build_spheres_union,
    "boolean/steinmetz-common": _build_steinmetz_common,
    "boolean/steinmetz-union": _build_steinmetz_union,
    "boolean/stepped-shaft": _build_stepped_shaft,
    "boolean/thread-crest-on-the-shank-across-its-runout": _build_thread_crest_on_the_shank_across_its_runout,
    "boolean/tori-common": _build_tori_common,
    "boolean/tube": _build_tube,
    "boolean/tube-flush-ends": _build_tube_flush_ends,
    "boolean/unequal-lens-aslant": _build_unequal_lens_aslant,
}
