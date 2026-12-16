"""Clean-room BRepBench builders for the ``edit`` category (53 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _delete_by_pred(bd: Any, sol: Any, pred: Callable[[Any], bool]) -> Any:
    return bd.delete_faces(sol, sol.faces().filter_by(pred))


def _delete_torus_rounds(bd: Any, sol: Any) -> Any:
    return bd.delete_faces(sol, sol.faces().filter_by(bd.GeomType.TORUS))


def _delete_cone_bevel(bd: Any, sol: Any) -> Any:
    return bd.delete_faces(sol, sol.faces().filter_by(bd.GeomType.CONE))


def _delete_cyl_rounds(bd: Any, sol: Any) -> Any:
    return bd.delete_faces(sol, sol.faces().filter_by(bd.GeomType.CYLINDER))


def _revolve_rect_ring(bd: Any, r0: float, r1: float, z0: float, z1: float) -> Any:
    prof = bd.Face(
        bd.Wire.make_polygon(
            [(r0, 0.0, z0), (r1, 0.0, z0), (r1, 0.0, z1), (r0, 0.0, z1), (r0, 0.0, z0)],
            close=False,
        )
    )
    return bd.revolve(prof, axis=bd.Axis.Z)


def _build_ball_flat_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    sol = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY.offset(3.0), keep=bd.Keep.BOTTOM)
    return bd.delete_faces(sol, sol.faces().filter_by(bd.GeomType.PLANE))


def _build_ball_on_plate_root_bevel_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Cylinder(8.0, 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -2.0))
    )
    ball = bd.Sphere(3.0).moved(bd.Location((0.0, 0.0, 1.0)))
    bevel = bd.Cone(4.0, 3.0, 1.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return _delete_cone_bevel(bd, (plate + ball) + bevel)


def _build_ball_on_plate_root_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Cylinder(8.0, 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -2.0))
    )
    ball = bd.Sphere(3.0).moved(bd.Location((0.0, 0.0, 1.0)))
    sol = plate + ball
    root_edges = sol.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and abs(e.center().z) < 1.0e-4 and (e.radius or 0.0) < 4.0
    )
    return _delete_torus_rounds(bd, bd.fillet(root_edges, 1.0))


def _build_blind_bore_floor_bevel_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    bore = bd.Cylinder(4.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 5.0))
    )
    bevel = bd.Cone(3.0, 4.0, 1.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 4.0))
    )
    return _delete_cone_bevel(bd, (block - bore) - bevel)


def _build_blind_bore_floor_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    bore = bd.Cylinder(4.0, 7.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 4.0))
    )
    sol = block - bore
    floor_edges = sol.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and abs(e.center().z - 4.0) < 1.0e-4
    )
    return _delete_torus_rounds(bd, bd.fillet(floor_edges, 1.0))


def _build_block_bevel_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Plane.XZ.offset(-10.0) * bd.Face(
        bd.Polygon((0.0, 0.0), (20.0, 0.0), (20.0, 7.0), (17.0, 10.0), (0.0, 10.0))
    )
    sol = bd.extrude(prof, 10.0)
    return _delete_by_pred(
        bd,
        sol,
        lambda f: f.geom_type == "PLANE"
        and f.normal is not None
        and f.normal[0] > 0.5
        and f.normal[2] > 0.5,
    )


def _build_block_edge_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edge = box.edges().filter_by(
        lambda e: abs(e.center().x - 20.0) < 1.0e-4 and abs(e.center().z - 10.0) < 1.0e-4
    )
    return _delete_cyl_rounds(bd, bd.fillet(edge, 2.0))


def _build_block_top_moved_up(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(40.0, 30.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    hole = bd.Cylinder(5.0, 14.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((20.0, 15.0, -2.0))
    )
    sol = block - hole
    top = sol.faces().filter_by(
        lambda f: f.geom_type == "PLANE" and f.normal is not None and f.normal[2] > 0.9
    )
    return bd.move_faces(sol, top, (0.0, 0.0, 6.0))


def _build_block_two_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    edges = box.edges().filter_by(
        lambda e: abs(e.center().z - 10.0) < 1.0e-4
        and (abs(e.center().y) < 1.0e-4 or abs(e.center().y - 10.0) < 1.0e-4)
    )
    return _delete_cyl_rounds(bd, bd.fillet(edges, 2.0))


def _build_boss_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Cylinder(8.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -4.0))
    )
    boss = bd.Cylinder(3.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return _delete_by_pred(bd, plate + boss, lambda f: f.center[2] > 0.0)


def _build_boss_root_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Cylinder(8.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -4.0))
    )
    boss = bd.Cylinder(3.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    sol = plate + boss
    root_edges = sol.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and abs(e.center().z) < 1.0e-4 and (e.radius or 0.0) < 4.0
    )
    return _delete_torus_rounds(bd, bd.fillet(root_edges, 1.0))


def _build_box_every_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 12.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    filleted = bd.fillet(box.edges(), 2.0)
    return _delete_by_pred(bd, filleted, lambda f: f.geom_type in ("CYLINDER", "SPHERE"))


def _build_countersink_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    hole = bd.Cylinder(2.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.0, 5.0, -1.0))
    )
    sink = bd.Cone(0.0, 4.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.0, 5.0, 6.0))
    )
    return _delete_cone_bevel(bd, (box - hole) - sink)


def _build_cube_corner_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    corner_edges = cube.edges().filter_by(
        lambda e: (
            (abs(e.center().x - 10.0) < 1.0e-4)
            + (abs(e.center().y - 10.0) < 1.0e-4)
            + (abs(e.center().z - 10.0) < 1.0e-4)
        )
        == 2
        and e.center().x >= 4.9
        and e.center().y >= 4.9
        and e.center().z >= 4.9
    )
    filleted = bd.fillet(corner_edges, 2.0)
    return _delete_by_pred(bd, filleted, lambda f: f.geom_type in ("CYLINDER", "SPHERE"))


def _build_cylinder_both_rims_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(6.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return _delete_torus_rounds(bd, bd.fillet(cyl.edges(), 2.0))


def _build_cylinder_rim_bevel_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(6.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cone = bd.Cone(6.0, 4.0, 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 8.0))
    )
    return _delete_cone_bevel(bd, cyl + cone)


def _build_cylinder_rim_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(6.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top_edges = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    return _delete_torus_rounds(bd, bd.fillet(top_edges, 2.0))


def _domed_post_impl(bd: Any, turn_rad: float) -> Any:
    post = bd.Cylinder(4.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    dome = bd.split(
        bd.Sphere(5.0).moved(bd.Location((0.0, 0.0, 3.0))),
        bisect_by=bd.Plane.XY.offset(6.0),
        keep=bd.Keep.TOP,
    )
    if turn_rad != 0.0:
        dome = bd.Rotation(0.0, 0.0, math.degrees(turn_rad)) * dome
    sol = post + dome
    rim = sol.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and abs(e.center().z - 6.0) < 1.0e-4
    )
    return _delete_torus_rounds(bd, bd.fillet(rim, 1.0))


def _build_domed_post_cap_turned_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    return _domed_post_impl(bd, 1.5)


def _build_domed_post_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    return _domed_post_impl(bd, 0.0)


def _double_frustum_impl(bd: Any, turn_rad: float) -> Any:
    low = bd.Cone(3.0, 5.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    high = bd.Cone(5.0, 2.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 4.0))
    )
    if turn_rad != 0.0:
        high = bd.Rotation(0.0, 0.0, math.degrees(turn_rad)) * high
    sol = low + high
    ridge = sol.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and abs(e.center().z - 4.0) < 1.0e-4
    )
    return _delete_torus_rounds(bd, bd.fillet(ridge, 1.0))


def _build_double_frustum_ridge_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    return _double_frustum_impl(bd, 0.0)


def _build_double_frustum_turned_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    return _double_frustum_impl(bd, 2.0)


def _build_flat_cone_foot_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.5, 0.0, 3.5, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    foot = cone.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and abs(e.center().z) < 1.0e-4
    )
    return _delete_torus_rounds(bd, bd.fillet(foot, 0.15))


def _build_frustum_flat_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cut = bd.Box(20.0, 10.0, 24.0, align=(bd.Align.CENTER, bd.Align.MAX, bd.Align.MIN)).moved(
        bd.Location((0.0, -4.0, -2.0))
    )
    return _delete_by_pred(
        bd,
        cone - cut,
        lambda f: f.geom_type == "PLANE" and f.normal is not None and f.normal[1] < -0.9,
    )


def _build_frustum_rim_bevel_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    low = bd.Cone(6.0, 3.5, 5.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    high = bd.Cone(3.5, 2.5, 1.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 5.0))
    )
    return _delete_by_pred(bd, low + high, lambda f: f.geom_type == "CONE" and f.center[2] > 5.0)


def _build_frustum_rim_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top_rim = cone.edges().sort_by(bd.Axis.Z)[-1:]
    return _delete_torus_rounds(bd, bd.fillet(top_rim, 1.0))


def _build_frustum_ring_groove_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    groove = _revolve_rect_ring(bd, 4.0, 7.0, 8.0, 12.0)
    return _delete_by_pred(
        bd,
        cone - groove,
        lambda f: f.geom_type == "CYLINDER" or (f.geom_type == "PLANE" and 0.5 < f.center[2] < 19.5),
    )


def _build_half_torus_both_rims_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    ht = bd.split(bd.Torus(6.0, 2.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    rims = ht.edges().filter_by(bd.GeomType.CIRCLE)
    filleted = bd.fillet(rims, 0.5)
    return _delete_by_pred(bd, filleted, lambda f: f.geom_type == "TORUS" and f.center[2] < 0.7)


def _build_half_torus_outer_rim_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    ht = bd.split(bd.Torus(6.0, 2.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    outer_rim = ht.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and (e.radius or 0.0) > 6.0
    )
    filleted = bd.fillet(outer_rim, 0.5)
    return _delete_by_pred(
        bd,
        filleted,
        lambda f: f.geom_type == "TORUS" and f.center[2] < 0.7 and (f._radius or 0.0) > 6.5,
    )


def _build_hemisphere_rim_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    hemi = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    rim = hemi.edges().filter_by(bd.GeomType.CIRCLE)
    return _delete_torus_rounds(bd, bd.fillet(rim, 1.0))


def _build_hole_both_rim_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    hole = bd.Cylinder(2.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.0, 5.0, -1.0))
    )
    sol = box - hole
    rims = sol.edges().filter_by(bd.GeomType.CIRCLE)
    return _delete_torus_rounds(bd, bd.fillet(rims, 1.0))


def _build_hole_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    hole = bd.Cylinder(3.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.0, 5.0, -1.0))
    )
    return _delete_cyl_rounds(bd, box - hole)


def _build_hole_rim_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    hole = bd.Cylinder(2.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.0, 5.0, -1.0))
    )
    sol = box - hole
    top_rim = sol.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and e.center().z > 9.0
    )
    return _delete_torus_rounds(bd, bd.fillet(top_rim, 1.0))


def _build_hole_widened(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(40.0, 30.0, 8.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    hole = bd.Cylinder(5.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((20.0, 15.0, -2.0))
    )
    sol = plate - hole
    wall = sol.faces().filter_by(bd.GeomType.CYLINDER)
    return bd.offset_faces(sol, wall, -2.0)


def _build_holes_widened_until_merged(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(40.0, 30.0, 8.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    h1 = bd.Cylinder(3.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((15.0, 15.0, -2.0))
    )
    h2 = bd.Cylinder(3.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((25.0, 15.0, -2.0))
    )
    sol = (plate - h1) - h2
    walls = sol.faces().filter_by(bd.GeomType.CYLINDER)
    return bd.offset_faces(sol, walls, -3.0)


def _build_hub_keyway_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    hub = bd.Cylinder(10.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)) - bd.Cylinder(
        4.0, 22.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    ).moved(bd.Location((0.0, 0.0, -1.0)))
    keyway = bd.Box(2.0, 5.0, 22.0, align=(bd.Align.CENTER, bd.Align.MAX, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -1.0))
    )
    return _delete_by_pred(
        bd,
        hub - keyway,
        lambda f: f.geom_type == "PLANE" and 0.5 < f.center[2] < 19.5,
    )


def _build_l_block_inside_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    edges = [
        bd.Edge.make_line((0.0, 0.0, 0.0), (20.0, 0.0, 0.0)),
        bd.Edge.make_line((20.0, 0.0, 0.0), (20.0, 5.0, 0.0)),
        bd.Edge.make_line((20.0, 5.0, 0.0), (7.0, 5.0, 0.0)),
        bd.Edge.make_arc((7.0, 7.0, 0.0), 2.0, (0.0, 0.0, -1.0), (1.0, 0.0, 0.0), 90.0, 180.0),
        bd.Edge.make_line((5.0, 7.0, 0.0), (5.0, 15.0, 0.0)),
        bd.Edge.make_line((5.0, 15.0, 0.0), (0.0, 15.0, 0.0)),
        bd.Edge.make_line((0.0, 15.0, 0.0), (0.0, 0.0, 0.0)),
    ]
    l_block = bd.extrude(bd.Face(bd.Wire(edges)), 8.0)
    return _delete_cyl_rounds(bd, l_block)


def _build_l_block_riser_moved(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Plane.XZ.offset(-20.0) * bd.Face(
        bd.Polygon((0.0, 0.0), (40.0, 0.0), (40.0, 10.0), (15.0, 10.0), (15.0, 30.0), (0.0, 30.0))
    )
    sol = bd.extrude(prof, 20.0)
    riser = sol.faces().filter_by(
        lambda f: f.geom_type == "PLANE"
        and f.normal is not None
        and f.normal[0] > 0.9
        and f.center[0] < 25.0
    )
    return bd.move_faces(sol, riser, (10.0, 0.0, 0.0))


def _build_l_block_step_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    l_block = bd.extrude(
        bd.Face(
            bd.Polygon((0.0, 0.0), (20.0, 0.0), (20.0, 5.0), (5.0, 5.0), (5.0, 15.0), (0.0, 15.0))
        ),
        8.0,
    )
    return _delete_by_pred(
        bd,
        l_block,
        lambda f: f.geom_type == "PLANE"
        and 0.5 < f.center[2] < 7.5
        and ((abs(f.center[0] - 5.0) < 1.0e-4 and f.center[1] > 5.0) or (abs(f.center[1] - 5.0) < 1.0e-4 and f.center[0] > 5.0)),
    )


def _build_open_slot_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    slot_edges = [
        bd.Edge.make_line((8.0, -1.0, 0.0), (12.0, -1.0, 0.0)),
        bd.Edge.make_line((12.0, -1.0, 0.0), (12.0, 5.0, 0.0)),
        bd.Edge.make_arc((10.0, 5.0, 0.0), 2.0, (0.0, 0.0, 1.0), (1.0, 0.0, 0.0), 0.0, 180.0),
        bd.Edge.make_line((8.0, 5.0, 0.0), (8.0, -1.0, 0.0)),
    ]
    slot = bd.extrude(bd.Face(bd.Wire(slot_edges)), 12.0).moved(bd.Location((0.0, 0.0, -1.0)))
    return _delete_by_pred(
        bd,
        block - slot,
        lambda f: f.geom_type == "CYLINDER"
        or (
            f.geom_type == "PLANE"
            and 0.5 < f.center[2] < 9.5
            and (abs(f.center[0] - 8.0) < 1.0e-4 or abs(f.center[0] - 12.0) < 1.0e-4)
        ),
    )


def _build_rounded_block_top_moved_up(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(40.0, 30.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top_back = (
        box.edges()
        .filter_by(bd.Axis.X)
        .filter_by_position(bd.Axis.Y, 29.9, 30.1)
        .filter_by_position(bd.Axis.Z, 9.9, 10.1)
    )
    rounded = bd.fillet(top_back, 3.0)
    top = rounded.faces().filter_by(
        lambda f: f.geom_type == "PLANE" and f.normal is not None and f.normal[2] > 0.9
    )
    return bd.move_faces(rounded, top, (0.0, 0.0, 6.0), carry_blends=True)


def _build_rounded_box_top_rim_chain_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 12.0, 8.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    base = bd.fillet(box.edges().filter_by(bd.Axis.Z), 3.0)
    top_edges = base.edges().filter_by(lambda e: e.center().z > 7.9)
    filleted = bd.fillet(top_edges, 1.0)
    return _delete_by_pred(
        bd,
        filleted,
        lambda f: f.geom_type in ("CYLINDER", "TORUS") and f.center[2] > 7.0,
    )


def _build_rounded_frustum_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return _delete_torus_rounds(bd, bd.fillet(cone.edges(), 1.5))


def _build_rounded_frustum_top_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    filleted = bd.fillet(cone.edges(), 1.5)
    return _delete_by_pred(bd, filleted, lambda f: f.geom_type == "TORUS" and f.center[2] > 3.0)


def _build_shaft_flat_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    shaft = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cut = bd.Box(12.0, 5.0, 22.0, align=(bd.Align.CENTER, bd.Align.MAX, bd.Align.MIN)).moved(
        bd.Location((0.0, -4.0, -1.0))
    )
    return _delete_by_pred(
        bd,
        shaft - cut,
        lambda f: f.geom_type == "PLANE" and 0.5 < f.center[2] < 19.5,
    )


def _build_shaft_open_keyway_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    shaft = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    keyway = bd.Box(2.0, 4.0, 13.0, align=(bd.Align.CENTER, bd.Align.MAX, bd.Align.MIN)).moved(
        bd.Location((0.0, -3.0, 8.0))
    )
    return _delete_by_pred(
        bd,
        shaft - keyway,
        lambda f: f.geom_type == "PLANE" and 7.5 < f.center[2] < 19.5,
    )


def _build_shaft_ring_groove_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    shaft = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    groove = _revolve_rect_ring(bd, 4.0, 6.0, 8.0, 12.0)
    return _delete_by_pred(
        bd,
        shaft - groove,
        lambda f: (f.geom_type == "PLANE" and 0.5 < f.center[2] < 19.5)
        or (f.geom_type == "CYLINDER" and (f._radius or 0.0) < 4.5),
    )


def _build_shaft_round_groove_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    shaft = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    groove = bd.Torus(5.0, 1.5).moved(bd.Location((0.0, 0.0, 10.0)))
    return _delete_torus_rounds(bd, shaft - groove)


def _build_shaft_two_flats_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    shaft = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    c1 = bd.Box(3.0, 12.0, 22.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((4.0, 0.0, -1.0))
    )
    c2 = bd.Box(3.0, 12.0, 22.0, align=(bd.Align.MAX, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((-4.0, 0.0, -1.0))
    )
    return _delete_by_pred(
        bd,
        (shaft - c1) - c2,
        lambda f: f.geom_type == "PLANE" and 0.5 < f.center[2] < 19.5,
    )


def _build_shaft_v_groove_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    shaft = bd.Cylinder(5.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    groove_prof = bd.Face(
        bd.Wire.make_polygon(
            [(3.0, 0.0, 10.0), (6.0, 0.0, 7.0), (6.0, 0.0, 13.0), (3.0, 0.0, 10.0)],
            close=False,
        )
    )
    groove = bd.revolve(groove_prof, axis=bd.Axis.Z)
    return _delete_cone_bevel(bd, shaft - groove)


def _build_side_notch_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    notch = bd.Cylinder(3.0, 12.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.0, 0.0, -1.0))
    )
    return _delete_cyl_rounds(bd, block - notch)


def _build_tube_bore_ring_groove_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    tube = bd.Cylinder(10.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)) - bd.Cylinder(
        4.0, 22.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    ).moved(bd.Location((0.0, 0.0, -1.0)))
    groove = _revolve_rect_ring(bd, 3.0, 6.0, 8.0, 12.0)
    return _delete_by_pred(
        bd,
        tube - groove,
        lambda f: (f.geom_type == "PLANE" and 0.5 < f.center[2] < 19.5)
        or (f.geom_type == "CYLINDER" and abs((f._radius or 0.0) - 6.0) < 0.1),
    )


def _turned_post_impl(bd: Any, turn_rad: float) -> Any:
    cyl = bd.Cylinder(5.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cone = bd.Cone(5.0, 2.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 6.0))
    )
    if turn_rad != 0.0:
        cone = bd.Rotation(0.0, 0.0, math.degrees(turn_rad)) * cone
    sol = cyl + cone
    rim = sol.edges().filter_by(
        lambda e: e.geom_type == "CIRCLE" and abs(e.center().z - 6.0) < 1.0e-4
    )
    return _delete_torus_rounds(bd, bd.fillet(rim, 1.0))


def _build_turned_post_cone_turned_rounds_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    return _turned_post_impl(bd, 1.0)


def _build_turned_post_round_deleted(bd: Any, _p: Mapping[str, float]) -> Any:
    return _turned_post_impl(bd, 0.0)


BUILDERS: dict[str, BuilderFn] = {
    "edit/ball-flat-deleted": _build_ball_flat_deleted,
    "edit/ball-on-plate-root-bevel-deleted": _build_ball_on_plate_root_bevel_deleted,
    "edit/ball-on-plate-root-round-deleted": _build_ball_on_plate_root_round_deleted,
    "edit/blind-bore-floor-bevel-deleted": _build_blind_bore_floor_bevel_deleted,
    "edit/blind-bore-floor-round-deleted": _build_blind_bore_floor_round_deleted,
    "edit/block-bevel-deleted": _build_block_bevel_deleted,
    "edit/block-edge-round-deleted": _build_block_edge_round_deleted,
    "edit/block-top-moved-up": _build_block_top_moved_up,
    "edit/block-two-rounds-deleted": _build_block_two_rounds_deleted,
    "edit/boss-deleted": _build_boss_deleted,
    "edit/boss-root-round-deleted": _build_boss_root_round_deleted,
    "edit/box-every-round-deleted": _build_box_every_round_deleted,
    "edit/countersink-deleted": _build_countersink_deleted,
    "edit/cube-corner-rounds-deleted": _build_cube_corner_rounds_deleted,
    "edit/cylinder-both-rims-rounds-deleted": _build_cylinder_both_rims_rounds_deleted,
    "edit/cylinder-rim-bevel-deleted": _build_cylinder_rim_bevel_deleted,
    "edit/cylinder-rim-round-deleted": _build_cylinder_rim_round_deleted,
    "edit/domed-post-cap-turned-rounds-deleted": _build_domed_post_cap_turned_rounds_deleted,
    "edit/domed-post-round-deleted": _build_domed_post_round_deleted,
    "edit/double-frustum-ridge-round-deleted": _build_double_frustum_ridge_round_deleted,
    "edit/double-frustum-turned-rounds-deleted": _build_double_frustum_turned_rounds_deleted,
    "edit/flat-cone-foot-round-deleted": _build_flat_cone_foot_round_deleted,
    "edit/frustum-flat-deleted": _build_frustum_flat_deleted,
    "edit/frustum-rim-bevel-deleted": _build_frustum_rim_bevel_deleted,
    "edit/frustum-rim-round-deleted": _build_frustum_rim_round_deleted,
    "edit/frustum-ring-groove-deleted": _build_frustum_ring_groove_deleted,
    "edit/half-torus-both-rims-rounds-deleted": _build_half_torus_both_rims_rounds_deleted,
    "edit/half-torus-outer-rim-round-deleted": _build_half_torus_outer_rim_round_deleted,
    "edit/hemisphere-rim-round-deleted": _build_hemisphere_rim_round_deleted,
    "edit/hole-both-rim-rounds-deleted": _build_hole_both_rim_rounds_deleted,
    "edit/hole-deleted": _build_hole_deleted,
    "edit/hole-rim-round-deleted": _build_hole_rim_round_deleted,
    "edit/hole-widened": _build_hole_widened,
    "edit/holes-widened-until-merged": _build_holes_widened_until_merged,
    "edit/hub-keyway-deleted": _build_hub_keyway_deleted,
    "edit/l-block-inside-round-deleted": _build_l_block_inside_round_deleted,
    "edit/l-block-riser-moved": _build_l_block_riser_moved,
    "edit/l-block-step-deleted": _build_l_block_step_deleted,
    "edit/open-slot-deleted": _build_open_slot_deleted,
    "edit/rounded-block-top-moved-up": _build_rounded_block_top_moved_up,
    "edit/rounded-box-top-rim-chain-deleted": _build_rounded_box_top_rim_chain_deleted,
    "edit/rounded-frustum-rounds-deleted": _build_rounded_frustum_rounds_deleted,
    "edit/rounded-frustum-top-round-deleted": _build_rounded_frustum_top_round_deleted,
    "edit/shaft-flat-deleted": _build_shaft_flat_deleted,
    "edit/shaft-open-keyway-deleted": _build_shaft_open_keyway_deleted,
    "edit/shaft-ring-groove-deleted": _build_shaft_ring_groove_deleted,
    "edit/shaft-round-groove-deleted": _build_shaft_round_groove_deleted,
    "edit/shaft-two-flats-deleted": _build_shaft_two_flats_deleted,
    "edit/shaft-v-groove-deleted": _build_shaft_v_groove_deleted,
    "edit/side-notch-deleted": _build_side_notch_deleted,
    "edit/tube-bore-ring-groove-deleted": _build_tube_bore_ring_groove_deleted,
    "edit/turned-post-cone-turned-rounds-deleted": _build_turned_post_cone_turned_rounds_deleted,
    "edit/turned-post-round-deleted": _build_turned_post_round_deleted,
}
