"""BRepBench ``tangent`` category builders (51 cases) via clean-room ``door.py`` API."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

from tools.brepbench.categories.nurbs import build_height_patch_block

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _paraboloid_cup(bd: Any, half_span: float, coeff: float, radius: float, height: float) -> Any:
    """Exact { x^2 + y^2 <= coeff * z, 0 <= z <= height } using a biquadratic Bezier patch."""
    xs = [-half_span, 0.0, half_span]
    zs = [half_span * half_span, -half_span * half_span, half_span * half_span]
    grid = [[[xs[i], xs[j], (zs[i] + zs[j]) / coeff] for j in range(3)] for i in range(3)]
    knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    cap_z = 2.0 * half_span * half_span / coeff + 2.0
    parab_block = build_height_patch_block(bd, 2, 2, knots, knots, grid, cap_z=cap_z, cap_above=True)
    cyl = bd.Cylinder(radius, height, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return cyl & parab_block


def _build_ball_in_paraboloid_cup(bd: Any, _p: Mapping[str, float]) -> Any:
    cup = _paraboloid_cup(bd, 10.0, 10.0, math.sqrt(50.0), 5.0)
    ball = bd.Sphere(5.0).moved(bd.Pos(0.0, 0.0, 5.0))
    return cup + ball


def _build_ball_in_band(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.0) + bd.Cylinder(5.0, 6.0)


def _build_bore_micron_from_wall(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    hole = bd.Cylinder(4.0, 12.0).moved(bd.Pos(0.999999, 0.0, 5.0))
    return cyl - hole


def _build_boxes_hair_apart_united(bd: Any, _p: Mapping[str, float]) -> Any:
    b1 = bd.Box(10.0, 6.0, 4.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    b2 = bd.Box(
        10.0 + 1.1e-6,
        6.0 - 2.1e-7,
        4.0 + 1.005e-5,
        align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN),
    ).moved(bd.Pos(-1.0e-7, 2.0e-7, -1.0e-5))
    return b1 + b2


def _build_coaxial_overlap(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    c2 = (
        bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
        .rotate(bd.Axis.Z, 90.0)
        .moved(bd.Pos(0.0, 0.0, 6.0))
    )
    return c1 + c2


def _build_cone_hollowed_thousandth_wall(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Cone(5.0, 0.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    inner = bd.Cone(4.999, 0.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return outer - inner


def _build_cone_tip_on_ball_aslant(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(1.0, -0.3, 6.0)) * bd.Cone(
        0.0, 5.0, 8.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    ball = bd.Sphere(2.0).moved(bd.Pos(0.0, 0.0, -2.0))
    return cone + ball


def _build_cone_tip_on_face(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cone = bd.Cone(0.0, 5.0, 15.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return block + cone


def _build_crossed_cylinders_hair_deep_united(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Cylinder(2.0, 26.0, rotation=(0.0, 90.0, 0.0))
    c2 = bd.Cylinder(5.5, 26.0, rotation=(90.0, 0.0, 0.0)).moved(bd.Pos(0.0, 0.0, 7.499995))
    return c1 + c2


def _build_cube_turned_hair(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return cube + cube.rotate(bd.Axis.Z, 0.001)


def _build_cyl_bored_ten_thousandth(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)) - bd.Cylinder(
        4.9999, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )


def _build_cyl_bored_thirty_thousandth(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)) - bd.Cylinder(
        4.99997, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )


def _build_cyl_bored_thousandth(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)) - bd.Cylinder(
        4.999, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )


def _build_cylinder_inscribed_through_cube(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0)
    cyl = bd.Plane(origin=(0.0, 0.0, 0.0), x_dir=(0.0, 1.0, 1.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(
        5.0, 20.0
    )
    return cube + cyl


def _build_equal_cylinders_crossing_hair_apart(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(3.5, 14.0)
    c2 = bd.Plane(origin=(0.0, 0.0, 0.0002), z_dir=(0.0, 1.0, 0.0)) * bd.Cylinder(3.5, 14.0)
    return c1 & c2


def _build_grazing_cylinders(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(5.0, 30.0)
    c2 = bd.Plane(origin=(0.0, 0.0, 9.99), z_dir=(0.0, 1.0, 0.0)) * bd.Cylinder(5.0, 30.0)
    return c1 & c2


def _build_hairline_slot(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    slot = bd.Box(1.0e-6, 14.0, 7.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(5.0, 5.0, 5.0)
    )
    return cube - slot


def _build_half_balls_overlapping(bd: Any, _p: Mapping[str, float]) -> Any:
    b1 = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    b2 = bd.split(
        bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(1.0, 0.0, 0.0)) * bd.Sphere(5.0),
        bisect_by=bd.Plane.YZ,
        keep=bd.Keep.TOP,
    )
    return b1 + b2


def _build_half_tori_overlapping(bd: Any, _p: Mapping[str, float]) -> Any:
    t1 = bd.split(bd.Torus(10.0, 3.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    t2 = bd.split(bd.Torus(10.0, 3.0).rotate(bd.Axis.Z, 90.0), bisect_by=bd.Plane.YZ, keep=bd.Keep.TOP)
    return t1 + t2


def _build_ice_cream_cone(bd: Any, _p: Mapping[str, float]) -> Any:
    ball = bd.Sphere(15.0)
    cone = bd.Cone(0.0, 12.0, 16.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(0.0, 0.0, -25.0)
    )
    return ball + cone


def _build_inscribed_ball_common(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    ball = bd.Sphere(5.0).moved(bd.Pos(5.0, 5.0, 5.0))
    return cube & ball


def _build_inscribed_ball_union(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    ball = bd.Sphere(5.0).moved(bd.Pos(5.0, 5.0, 5.0))
    return cube + ball


def _build_knife_edge_dish(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    ball = bd.Sphere(5.0).moved(bd.Pos(0.0, 0.0, 10.0))
    return cyl - ball


def _build_midsphere_common(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0)
    ball = bd.Sphere(5.0 * math.sqrt(2.0))
    return cube & ball


def _build_paraboloid_tip_ten_thousandth_high(bd: Any, _p: Mapping[str, float]) -> Any:
    return _paraboloid_cup(bd, 1.0, 8.0, 1.0, 1.0e-4)


def _build_paraboloid_tip_on_face(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    parab = _paraboloid_cup(bd, 12.0, 8.0, 10.0, 12.5)
    return block + parab


def _build_pole_cap_ten_thousandth_high(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY.offset(4.9999), keep=bd.Keep.TOP)


def _build_small_box_widened_hundredth_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Box(0.001515, 0.001515, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    inner = bd.Box(0.0015, 0.0015, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return outer - inner


def _build_small_cone_widened_hundredth_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Cone(0.0007575, 0.0, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    inner = bd.Cone(0.00075, 0.0, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return outer - inner


def _build_small_cube_raised_common(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(0.0015, 0.0015, 0.0015, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return a & a.moved(bd.Pos(0.0, 0.0, 0.000015))


def _build_small_cube_raised_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(0.0015, 0.0015, 0.0015, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return a - a.moved(bd.Pos(0.0, 0.0, 0.000015))


def _build_small_cube_raised_united(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(0.0015, 0.0015, 0.0015, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return a + a.moved(bd.Pos(0.0, 0.0, 0.000015))


def _build_small_cube_turned_about_edge_common(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(0.001, 0.001, 0.001, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return a & a.rotate(bd.Axis.Z, 1.2)


def _build_small_cyl_raised_common(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Cylinder(0.00075, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return a & a.moved(bd.Pos(0.0, 0.0, 0.000015))


def _build_small_cyl_raised_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Cylinder(0.00075, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return a - a.moved(bd.Pos(0.0, 0.0, 0.000015))


def _build_small_cyl_raised_united(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Cylinder(0.00075, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return a + a.moved(bd.Pos(0.0, 0.0, 0.000015))


def _build_small_cyl_slid_common(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Cylinder(0.00075, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return a & a.moved(bd.Pos(0.000015, 0.0, 0.0))


def _build_small_cyl_slid_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Cylinder(0.00075, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return a - a.moved(bd.Pos(0.000015, 0.0, 0.0))


def _build_small_cyl_slid_united(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Cylinder(0.00075, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return a + a.moved(bd.Pos(0.000015, 0.0, 0.0))


def _build_small_cyl_widened_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Cylinder(0.0007575, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    inner = bd.Cylinder(0.00075, 0.0015, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return outer - inner


def _build_tangent_tee_common(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(5.0, 30.0)
    c2 = bd.Plane(origin=(0.0, 0.0, 2.0), z_dir=(0.0, 1.0, 0.0)) * bd.Cylinder(3.0, 30.0)
    return c1 & c2


def _build_tangent_tee_union(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(1.0, 0.0, 0.0)) * bd.Cylinder(5.0, 30.0)
    c2 = bd.Plane(origin=(0.0, 0.0, 2.0), z_dir=(0.0, 1.0, 0.0)) * bd.Cylinder(3.0, 30.0)
    return c1 + c2


def _build_thin_lens(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.0) & bd.Sphere(5.0).moved(bd.Pos(9.999999, 0.0, 0.0))


def _build_torus_in_drum(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Torus(10.0, 3.0) + bd.Cylinder(13.0, 2.0)


def _build_torus_through_square_slab(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Torus(10.0, 3.0).rotate(bd.Axis.Z, 45.0) + bd.Box(26.0, 26.0, 2.0)


def _build_villarceau_half_torus(bd: Any, _p: Mapping[str, float]) -> Any:
    torus = bd.Torus(5.0, 3.0).rotate(bd.Axis.Z, 90.0)
    plane = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(-3.0, 0.0, 4.0))
    return bd.split(torus, bisect_by=plane, keep=bd.Keep.BOTTOM)


def _viviani_pair(bd: Any) -> tuple[Any, Any]:
    ball = bd.Plane(origin=(0.0, 0.0, 0.0), x_dir=(-1.0, 0.0, 0.0), z_dir=(0.0, 1.0, 0.0)) * bd.Sphere(10.0)
    cyl = bd.Cylinder(5.0, 24.0).rotate(bd.Axis.Z, 180.0).moved(bd.Pos(5.0, 0.0, 0.0))
    return ball, cyl


def _build_viviani_common(bd: Any, _p: Mapping[str, float]) -> Any:
    ball, cyl = _viviani_pair(bd)
    return ball & cyl


def _build_viviani_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    ball, cyl = _viviani_pair(bd)
    return ball - cyl


def _build_viviani_union(bd: Any, _p: Mapping[str, float]) -> Any:
    ball, cyl = _viviani_pair(bd)
    return ball + cyl


def _build_wedge_millionth_steep(bd: Any, _p: Mapping[str, float]) -> Any:
    cube = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MAX))
    plane = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(0.0, -1.0e-6, 1.0))
    return bd.split(cube, bisect_by=plane, keep=bd.Keep.TOP)


def _build_wide_cone_tip_on_block_aslant(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(20.0, 20.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MAX))
    cone = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(1.0, 0.3, 3.0)) * bd.Cone(
        0.0, 3.0, 3.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    return block + cone


BUILDERS: dict[str, BuilderFn] = {
    "tangent/ball-in-a-paraboloid-cup": _build_ball_in_paraboloid_cup,
    "tangent/ball-in-band": _build_ball_in_band,
    "tangent/bore-a-micron-from-the-wall": _build_bore_micron_from_wall,
    "tangent/boxes-a-hair-apart-united": _build_boxes_hair_apart_united,
    "tangent/coaxial-overlap": _build_coaxial_overlap,
    "tangent/cone-hollowed-to-a-thousandth-wall": _build_cone_hollowed_thousandth_wall,
    "tangent/cone-tip-on-a-ball-aslant": _build_cone_tip_on_ball_aslant,
    "tangent/cone-tip-on-face": _build_cone_tip_on_face,
    "tangent/crossed-cylinders-a-hair-deep-united": _build_crossed_cylinders_hair_deep_united,
    "tangent/cube-turned-a-hair": _build_cube_turned_hair,
    "tangent/cylinder-bored-to-a-ten-thousandth-wall": _build_cyl_bored_ten_thousandth,
    "tangent/cylinder-bored-to-a-thirty-thousandth-wall": _build_cyl_bored_thirty_thousandth,
    "tangent/cylinder-bored-to-a-thousandth-wall": _build_cyl_bored_thousandth,
    "tangent/cylinder-inscribed-through-a-cube": _build_cylinder_inscribed_through_cube,
    "tangent/equal-cylinders-crossing-a-hair-apart": _build_equal_cylinders_crossing_hair_apart,
    "tangent/grazing-cylinders": _build_grazing_cylinders,
    "tangent/hairline-slot": _build_hairline_slot,
    "tangent/half-balls-overlapping": _build_half_balls_overlapping,
    "tangent/half-tori-overlapping": _build_half_tori_overlapping,
    "tangent/ice-cream-cone": _build_ice_cream_cone,
    "tangent/inscribed-ball-common": _build_inscribed_ball_common,
    "tangent/inscribed-ball-union": _build_inscribed_ball_union,
    "tangent/knife-edge-dish": _build_knife_edge_dish,
    "tangent/midsphere-common": _build_midsphere_common,
    "tangent/paraboloid-tip-a-ten-thousandth-high": _build_paraboloid_tip_ten_thousandth_high,
    "tangent/paraboloid-tip-on-face": _build_paraboloid_tip_on_face,
    "tangent/pole-cap-a-ten-thousandth-high": _build_pole_cap_ten_thousandth_high,
    "tangent/small-box-widened-a-hundredth-cut": _build_small_box_widened_hundredth_cut,
    "tangent/small-cone-widened-a-hundredth-cut": _build_small_cone_widened_hundredth_cut,
    "tangent/small-cube-raised-a-hundredth-common": _build_small_cube_raised_common,
    "tangent/small-cube-raised-a-hundredth-cut": _build_small_cube_raised_cut,
    "tangent/small-cube-raised-a-hundredth-united": _build_small_cube_raised_united,
    "tangent/small-cube-turned-about-its-edge-common": _build_small_cube_turned_about_edge_common,
    "tangent/small-cylinder-raised-a-hundredth-common": _build_small_cyl_raised_common,
    "tangent/small-cylinder-raised-a-hundredth-cut": _build_small_cyl_raised_cut,
    "tangent/small-cylinder-raised-a-hundredth-united": _build_small_cyl_raised_united,
    "tangent/small-cylinder-slid-a-fiftieth-common": _build_small_cyl_slid_common,
    "tangent/small-cylinder-slid-a-fiftieth-cut": _build_small_cyl_slid_cut,
    "tangent/small-cylinder-slid-a-fiftieth-united": _build_small_cyl_slid_united,
    "tangent/small-cylinder-widened-a-hundredth-cut": _build_small_cyl_widened_cut,
    "tangent/tangent-tee-common": _build_tangent_tee_common,
    "tangent/tangent-tee-union": _build_tangent_tee_union,
    "tangent/thin-lens": _build_thin_lens,
    "tangent/torus-in-drum": _build_torus_in_drum,
    "tangent/torus-through-a-square-slab": _build_torus_through_square_slab,
    "tangent/villarceau-half-torus": _build_villarceau_half_torus,
    "tangent/viviani-common": _build_viviani_common,
    "tangent/viviani-cut": _build_viviani_cut,
    "tangent/viviani-union": _build_viviani_union,
    "tangent/wedge-a-millionth-steep": _build_wedge_millionth_steep,
    "tangent/wide-cone-tip-on-a-block-aslant": _build_wide_cone_tip_on_block_aslant,
}
