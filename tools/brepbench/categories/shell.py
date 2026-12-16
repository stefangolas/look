"""Clean-room BRepBench builders for the ``shell`` category (51 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _hollow_closed(bd: Any, solid: Any, thickness: float, *, sharp: bool = False) -> Any:
    """Hollow a closed solid inward by subtracting its shrunk interior."""
    kind = bd.Kind.INTERSECTION if sharp else bd.Kind.ARC
    return solid - bd.offset(solid, -float(thickness), kind=kind)


def _ball_tipped_cone(bd: Any) -> Any:
    """Cone base R=6 z=0, apex z=12, rounded at tip by sphere r=1."""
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


def _bored_frustum(bd: Any, scale: float = 1.0) -> Any:
    s = float(scale)
    pts = [(1.0 * s, 0.0, 0.0), (6.0 * s, 0.0, 0.0), (3.0 * s, 0.0, 4.0 * s), (1.0 * s, 0.0, 4.0 * s)]
    face = bd.Plane.XZ * bd.Face(bd.Polygon([(p[0], p[2]) for p in pts]))
    return bd.revolve(face, axis=bd.Axis.Z)


def _capsule_end(bd: Any) -> Any:
    wire = bd.Wire([
        bd.Edge.make_line((0.0, 0.0, 0.0), (5.0, 0.0, 0.0)),
        bd.Edge.make_line((5.0, 0.0, 0.0), (5.0, 0.0, 10.0)),
        bd.Edge.make_arc(
            (0.0, 0.0, 10.0),
            5.0,
            (0.0, -1.0, 0.0),
            (1.0, 0.0, 0.0),
            0.0,
            90.0,
        ),
        bd.Edge.make_line((0.0, 0.0, 15.0), (0.0, 0.0, 0.0)),
    ])
    return bd.revolve(bd.Face(wire), axis=bd.Axis.Z)


def _oblate_spheroid(bd: Any) -> Any:
    return bd.scale(bd.Sphere(1.0), (6.0, 6.0, 3.0))


def _prolate_spheroid(bd: Any) -> Any:
    return bd.scale(bd.Sphere(1.0), (3.0, 3.0, 6.0))


def _build_ball_tipped_cone_hollowed_past_its_tip(bd: Any, _p: Mapping[str, float]) -> Any:
    return _hollow_closed(bd, _ball_tipped_cone(bd), 1.5)


def _build_ball_tipped_cone_shelled_open_past_its_tip(bd: Any, _p: Mapping[str, float]) -> Any:
    solid = _ball_tipped_cone(bd)
    base = solid.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[:1]
    return bd.offset(solid, -1.5, openings=base)


def _build_bored_frustum_sealed_below_its_opening(bd: Any, _p: Mapping[str, float]) -> Any:
    solid = _bored_frustum(bd, 1.0)
    top = solid.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(solid, -1.0, openings=top)


def _build_bored_frustum_sealed_below_its_opening_scaled(bd: Any, _p: Mapping[str, float]) -> Any:
    solid = _bored_frustum(bd, 3.1)
    top = solid.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(solid, -3.1, openings=top)


def _build_box_five_faces_open(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    open_faces = box.faces().filter_by(lambda f: f.center[2] > 0.05)
    return bd.offset(box, -1.0, openings=open_faces)


def _build_box_hairline_cavity(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, -3.99, openings=top)


def _build_box_hollowed(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return _hollow_closed(bd, box, 1.0, sharp=True)


def _build_box_open_top(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, -1.0, openings=top)


def _build_box_open_top_and_bottom(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    caps = box.faces().filter_by(bd.Axis.Z)
    return bd.offset(box, -1.0, openings=caps)


def _build_box_open_top_and_front(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    open_faces = box.faces().filter_by(lambda f: f.center[2] > 5.9 or f.center[1] < 0.1)
    return bd.offset(box, -1.0, openings=open_faces)


def _build_box_open_top_outward(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, 1.0, openings=top, kind=bd.Kind.ARC)


def _build_box_open_top_outward_sharp(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, 1.0, openings=top, kind=bd.Kind.INTERSECTION)


def _build_box_paper_thin(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, -0.001, openings=top)


def _build_box_walls_meeting(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 8.0, 6.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, -4.0, openings=top)


def _build_capsule_open_at_its_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    solid = _capsule_end(bd)
    dome = solid.faces().filter_by(bd.GeomType.SPHERE)
    return bd.offset(solid, -1.0, openings=dome)


def _build_capsule_open_base(bd: Any, _p: Mapping[str, float]) -> Any:
    solid = _capsule_end(bd)
    base = solid.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[:1]
    return bd.offset(solid, -1.0, openings=base)


def _build_cone_open_base(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 0.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    base = cone.faces().filter_by(bd.GeomType.PLANE)[:1]
    return bd.offset(cone, -1.0, openings=base)


def _build_cylinder_open_top(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cyl.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(cyl, -1.0, openings=top)


def _build_cylinder_side_open(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    side = cyl.faces().filter_by(bd.GeomType.CYLINDER)
    return bd.offset(cyl, -1.0, openings=side)


def _build_drilled_block_open_at_its_bore(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    bore = bd.Cylinder(3.0, 14.0).moved(bd.Location((10.0, 10.0, 5.0)))
    part = block - bore
    bore_face = part.faces().filter_by(bd.GeomType.CYLINDER)
    return bd.offset(part, -1.0, openings=bore_face)


def _build_drilled_block_open_top(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    bore = bd.Cylinder(3.0, 14.0).moved(bd.Location((10.0, 10.0, 5.0)))
    part = block - bore
    top = part.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(part, -1.0, openings=top)


def _build_dumbbell_neck_filled(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [
        (0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (14.0, 4.0), (14.0, 0.0), (24.0, 0.0),
        (24.0, 10.0), (14.0, 10.0), (14.0, 6.0), (10.0, 6.0), (10.0, 10.0), (0.0, 10.0),
    ]
    plate = bd.extrude(bd.Face(bd.Polygon(pts)), 6.0)
    top = plate.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(plate, -1.5, openings=top)


def _build_frustum_bottom_rounded_shelled_open_past_its_round(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    rounded = bd.fillet(cone.edges().sort_by(bd.Axis.Z)[:1], 1.5)
    top = rounded.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(rounded, -2.0, openings=top)


def _build_frustum_open_at_both_ends_closing_below_its_top(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    caps = cone.faces().filter_by(bd.GeomType.PLANE)
    return bd.offset(cone, -2.7, openings=caps)


def _build_frustum_sealed_below_its_opening(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cone.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(cone, -2.7, openings=top)


def _build_frustum_too_thick_to_hollow(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cone.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(cone, -3.5, openings=top)


def _build_half_torus_open_ends(bd: Any, _p: Mapping[str, float]) -> Any:
    torus = bd.Torus(6.0, 2.0)
    cut = bd.Box(20.0, 10.0, 10.0, align=(bd.Align.CENTER, bd.Align.MAX, bd.Align.CENTER))
    half_torus = torus - cut
    caps = half_torus.faces().filter_by(bd.GeomType.PLANE)
    return bd.offset(half_torus, -0.5, openings=caps)


def _build_hemisphere_open(bd: Any, _p: Mapping[str, float]) -> Any:
    hemi = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.BOTTOM)
    flat = hemi.faces().filter_by(bd.GeomType.PLANE)[:1]
    return bd.offset(hemi, -1.0, openings=flat)


def _hemisphere_outward_open_dome(bd: Any, thickness: float) -> Any:
    hemi = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    dome = hemi.faces().filter_by(bd.GeomType.SPHERE)
    return bd.offset(hemi, float(thickness), openings=dome)


def _build_hole_skin_merging_wall(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    bore = bd.Cylinder(3.0, 14.0).moved(bd.Location((15.5, 10.0, 5.0)))
    part = block - bore
    top = part.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(part, -1.0, openings=top)


def _build_l_block_open_at_its_step_outward_sharp(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (15.0, 20.0), (15.0, 5.0), (0.0, 5.0)]
    block = bd.extrude(bd.Face(bd.Polygon(pts)), 20.0)
    step = block.faces().filter_by(
        lambda f: abs(f.center[1] - 5.0) < 0.05 and f.normal is not None and f.normal[1] > 0.9
    )
    return bd.offset(block, 1.0, openings=step, kind=bd.Kind.INTERSECTION)


def _build_l_block_open_at_its_step_sharp(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (15.0, 20.0), (15.0, 5.0), (0.0, 5.0)]
    block = bd.extrude(bd.Face(bd.Polygon(pts)), 20.0)
    step = block.faces().filter_by(
        lambda f: abs(f.center[1] - 5.0) < 0.05 and f.normal is not None and f.normal[1] > 0.9
    )
    return bd.offset(block, -1.0, openings=step, kind=bd.Kind.INTERSECTION)


def _build_l_block_open_top(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 5.0), (5.0, 5.0), (5.0, 15.0), (0.0, 15.0)]
    plate = bd.extrude(bd.Face(bd.Polygon(pts)), 8.0)
    top = plate.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(plate, -1.0, openings=top, kind=bd.Kind.ARC)


def _build_l_block_open_top_sharp(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 5.0), (5.0, 5.0), (5.0, 15.0), (0.0, 15.0)]
    plate = bd.extrude(bd.Face(bd.Polygon(pts)), 8.0)
    top = plate.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(plate, -1.0, openings=top, kind=bd.Kind.INTERSECTION)


def _build_oblate_spheroid_hollowed(bd: Any, _p: Mapping[str, float]) -> Any:
    return _hollow_closed(bd, _oblate_spheroid(bd), 1.0)


def _build_prolate_spheroid_hollowed(bd: Any, _p: Mapping[str, float]) -> Any:
    return _hollow_closed(bd, _prolate_spheroid(bd), 1.0)


def _build_puck_bottom_rounded_shelled_open_past_its_round(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(6.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    puck = bd.fillet(cyl.edges().sort_by(bd.Axis.Z)[:1], 2.0)
    top = puck.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(puck, -3.0, openings=top)


def _build_round_consumed(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.extrude(bd.RectangleRounded(20.0, 14.0, 2.0), 10.0).moved(bd.Location((10.0, 7.0, 0.0)))
    top = plate.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(plate, -3.0, openings=top)


def _build_round_shrunk_to_an_edge(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.extrude(bd.RectangleRounded(20.0, 14.0, 2.0), 10.0).moved(bd.Location((10.0, 7.0, 0.0)))
    top = plate.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(plate, -2.0, openings=top)


def _build_rounded_frustum_hollowed_past_its_rounds(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    rims = cone.edges().filter_by(bd.GeomType.CIRCLE)
    rounded = bd.fillet(rims, 1.5)
    return _hollow_closed(bd, rounded, 2.0)


def _build_rounded_hemisphere_hollowed_past_its_round(bd: Any, _p: Mapping[str, float]) -> Any:
    hemi = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    rounded = bd.fillet(hemi.edges().filter_by(bd.GeomType.CIRCLE), 1.0)
    return _hollow_closed(bd, rounded, 2.0)


def _build_rounded_puck_hollowed_past_its_rounds(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(6.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    puck = bd.fillet(cyl.edges().filter_by(bd.GeomType.CIRCLE), 2.0)
    return _hollow_closed(bd, puck, 3.0)


def _build_rounded_tray(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.extrude(bd.RectangleRounded(20.0, 14.0, 2.0), 10.0).moved(bd.Location((10.0, 7.0, 0.0)))
    top = plate.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(plate, -1.0, openings=top)


def _build_sphere_hollowed(bd: Any, _p: Mapping[str, float]) -> Any:
    return _hollow_closed(bd, bd.Sphere(5.0), 1.0)


def _build_sphere_open_at_a_cap(bd: Any, _p: Mapping[str, float]) -> Any:
    cap = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY.offset(3.0), keep=bd.Keep.BOTTOM)
    flat = cap.faces().filter_by(bd.GeomType.PLANE)[:1]
    return bd.offset(cap, -1.0, openings=flat)


def _build_sphere_opening_sealed(bd: Any, _p: Mapping[str, float]) -> Any:
    cap = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY.offset(4.5), keep=bd.Keep.BOTTOM)
    flat = cap.faces().filter_by(bd.GeomType.PLANE)[:1]
    return bd.offset(cap, -1.0, openings=flat)


def _build_sphere_pinhole_opening(bd: Any, _p: Mapping[str, float]) -> Any:
    cap = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY.offset(3.9999), keep=bd.Keep.BOTTOM)
    flat = cap.faces().filter_by(bd.GeomType.PLANE)[:1]
    return bd.offset(cap, -1.0, openings=flat)


def _build_tall_frustum_sealed_below_its_opening(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(7.0, 1.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cone.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)[-1:]
    return bd.offset(cone, -2.0, openings=top)


def _build_torus_hollowed(bd: Any, _p: Mapping[str, float]) -> Any:
    return _hollow_closed(bd, bd.Torus(6.0, 2.0), 0.5)


BUILDERS: dict[str, BuilderFn] = {
    "shell/ball-tipped-cone-hollowed-past-its-tip": _build_ball_tipped_cone_hollowed_past_its_tip,
    "shell/ball-tipped-cone-shelled-open-past-its-tip": _build_ball_tipped_cone_shelled_open_past_its_tip,
    "shell/bored-frustum-sealed-below-its-opening": _build_bored_frustum_sealed_below_its_opening,
    "shell/bored-frustum-sealed-below-its-opening-at-three-point-one-times-the-size": _build_bored_frustum_sealed_below_its_opening_scaled,
    "shell/box-five-faces-open": _build_box_five_faces_open,
    "shell/box-hairline-cavity": _build_box_hairline_cavity,
    "shell/box-hollowed": _build_box_hollowed,
    "shell/box-open-top": _build_box_open_top,
    "shell/box-open-top-and-bottom": _build_box_open_top_and_bottom,
    "shell/box-open-top-and-front": _build_box_open_top_and_front,
    "shell/box-open-top-outward": _build_box_open_top_outward,
    "shell/box-open-top-outward-sharp": _build_box_open_top_outward_sharp,
    "shell/box-paper-thin": _build_box_paper_thin,
    "shell/box-walls-meeting": _build_box_walls_meeting,
    "shell/capsule-open-at-its-dome": _build_capsule_open_at_its_dome,
    "shell/capsule-open-base": _build_capsule_open_base,
    "shell/cone-open-base": _build_cone_open_base,
    "shell/cylinder-open-top": _build_cylinder_open_top,
    "shell/cylinder-side-open": _build_cylinder_side_open,
    "shell/drilled-block-open-at-its-bore": _build_drilled_block_open_at_its_bore,
    "shell/drilled-block-open-top": _build_drilled_block_open_top,
    "shell/dumbbell-neck-filled": _build_dumbbell_neck_filled,
    "shell/frustum-bottom-rounded-shelled-open-past-its-round": _build_frustum_bottom_rounded_shelled_open_past_its_round,
    "shell/frustum-open-at-both-ends-closing-below-its-top": _build_frustum_open_at_both_ends_closing_below_its_top,
    "shell/frustum-sealed-below-its-opening": _build_frustum_sealed_below_its_opening,
    "shell/frustum-too-thick-to-hollow": _build_frustum_too_thick_to_hollow,
    "shell/half-torus-open-ends": _build_half_torus_open_ends,
    "shell/hemisphere-open": _build_hemisphere_open,
    "shell/hemisphere-shelled-outward-open-at-its-dome": lambda bd, _p: _hemisphere_outward_open_dome(bd, 1.0),
    "shell/hemisphere-shelled-outward-open-at-its-dome-by-a-half": lambda bd, _p: _hemisphere_outward_open_dome(bd, 0.5),
    "shell/hemisphere-shelled-outward-open-at-its-dome-by-two": lambda bd, _p: _hemisphere_outward_open_dome(bd, 2.0),
    "shell/hole-skin-merging-wall": _build_hole_skin_merging_wall,
    "shell/l-block-open-at-its-step-outward-sharp": _build_l_block_open_at_its_step_outward_sharp,
    "shell/l-block-open-at-its-step-sharp": _build_l_block_open_at_its_step_sharp,
    "shell/l-block-open-top": _build_l_block_open_top,
    "shell/l-block-open-top-sharp": _build_l_block_open_top_sharp,
    "shell/oblate-spheroid-hollowed": _build_oblate_spheroid_hollowed,
    "shell/prolate-spheroid-hollowed": _build_prolate_spheroid_hollowed,
    "shell/puck-bottom-rounded-shelled-open-past-its-round": _build_puck_bottom_rounded_shelled_open_past_its_round,
    "shell/round-consumed": _build_round_consumed,
    "shell/round-shrunk-to-an-edge": _build_round_shrunk_to_an_edge,
    "shell/rounded-frustum-hollowed-past-its-rounds": _build_rounded_frustum_hollowed_past_its_rounds,
    "shell/rounded-hemisphere-hollowed-past-its-round": _build_rounded_hemisphere_hollowed_past_its_round,
    "shell/rounded-puck-hollowed-past-its-rounds": _build_rounded_puck_hollowed_past_its_rounds,
    "shell/rounded-tray": _build_rounded_tray,
    "shell/sphere-hollowed": _build_sphere_hollowed,
    "shell/sphere-open-at-a-cap": _build_sphere_open_at_a_cap,
    "shell/sphere-opening-sealed": _build_sphere_opening_sealed,
    "shell/sphere-pinhole-opening": _build_sphere_pinhole_opening,
    "shell/tall-frustum-sealed-below-its-opening": _build_tall_frustum_sealed_below_its_opening,
    "shell/torus-hollowed": _build_torus_hollowed,
}
