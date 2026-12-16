"""BRepBench ``singular`` category builders (12 cases) via clean-room ``door.py`` API."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

from tools.brepbench.categories.nurbs import build_height_patch_block

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_ball_cut_aslant_through_pole(bd: Any, _p: Mapping[str, float]) -> Any:
    ball = bd.Sphere(5.0)
    plane = bd.Plane(origin=(5.0, 0.0, 0.0), z_dir=(1.0, 0.0, 1.0))
    return bd.split(ball, bisect_by=plane, keep=bd.Keep.BOTTOM)


def _build_ball_dimpled_hair_from_cutters_pole(bd: Any, _p: Mapping[str, float]) -> Any:
    big = bd.Sphere(10.0)
    z_c = 5.501
    rho = math.sqrt(10.4 * 10.4 - z_c * z_c)
    ang = math.radians(120.0)
    small = bd.Sphere(0.8).moved(bd.Pos(rho * math.cos(ang), rho * math.sin(ang), z_c))
    return big - small


def _build_ball_halved_through_poles(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.YZ, keep=bd.Keep.TOP)


def _build_balls_meeting_through_pole(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.0) + bd.Sphere(5.0).moved(bd.Pos(4.8, 0.0, 3.6))


def _build_cone_cut_aslant_through_apex(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(5.0, 0.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    plane = bd.Plane(origin=(0.0, 0.0, 10.0), z_dir=(4.0, 0.0, 1.0))
    return bd.split(cone, bisect_by=plane, keep=bd.Keep.BOTTOM)


def _build_cone_halved_through_apex(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(5.0, 0.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return bd.split(cone, bisect_by=bd.Plane.YZ, keep=bd.Keep.TOP)


def _build_cylinder_hoof(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 11.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Pos(0.0, 0.0, -1.0)
    )
    above = bd.split(cyl, bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    slant = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(-math.tan(math.radians(30.0)), 0.0, 1.0))
    return bd.split(above, bisect_by=slant, keep=bd.Keep.BOTTOM)


def _build_napkin_ring_poles_near_rims(bd: Any, _p: Mapping[str, float]) -> Any:
    ball = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(3.1, 0.0, 4.0)) * bd.Sphere(5.0)
    hole = bd.Cylinder(3.0, 14.0)
    return ball - hole


def _build_napkin_ring_poles_on_rims(bd: Any, _p: Mapping[str, float]) -> Any:
    ball = bd.Plane(origin=(0.0, 0.0, 0.0), z_dir=(3.0, 0.0, 4.0)) * bd.Sphere(5.0)
    hole = bd.Cylinder(3.0, 14.0)
    return ball - hole


def _build_saddle_drum_cut_level_through_saddle(bd: Any, _p: Mapping[str, float]) -> Any:
    # Bilinear saddle z = 10 + x*y/8 over [-10, 10]^2, floored at z = -5.0.
    grid = [
        [[-10.0, -10.0, 10.0 + (-10.0) * (-10.0) / 8.0], [-10.0, 10.0, 10.0 + (-10.0) * 10.0 / 8.0]],
        [[10.0, -10.0, 10.0 + 10.0 * (-10.0) / 8.0], [10.0, 10.0, 10.0 + 10.0 * 10.0 / 8.0]],
    ]
    knots = [0.0, 0.0, 1.0, 1.0]
    saddle_block = build_height_patch_block(bd, 1, 1, knots, knots, grid, cap_z=-5.0)
    drum_cut = bd.Cylinder(8.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return drum_cut & saddle_block


def _sectors_common(bd: Any, radius: float) -> Any:
    ball = bd.Sphere(radius)
    cone1 = bd.Cone(0.0, 2.0 * radius, 2.0 * radius, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    cone2 = bd.Rotation(0.0, 60.0, 0.0) * cone1
    return ball & cone1 & cone2


def _build_sectors_sharing_apex(bd: Any, _p: Mapping[str, float]) -> Any:
    return _sectors_common(bd, 10.0)


def _build_sectors_sharing_apex_ten_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    return _sectors_common(bd, 100.0)


BUILDERS: dict[str, BuilderFn] = {
    "singular/ball-cut-aslant-through-a-pole": _build_ball_cut_aslant_through_pole,
    "singular/ball-dimpled-a-hair-from-its-cutters-pole": _build_ball_dimpled_hair_from_cutters_pole,
    "singular/ball-halved-through-its-poles": _build_ball_halved_through_poles,
    "singular/balls-meeting-through-a-pole": _build_balls_meeting_through_pole,
    "singular/cone-cut-aslant-through-its-apex": _build_cone_cut_aslant_through_apex,
    "singular/cone-halved-through-its-apex": _build_cone_halved_through_apex,
    "singular/cylinder-hoof": _build_cylinder_hoof,
    "singular/napkin-ring-poles-near-its-rims": _build_napkin_ring_poles_near_rims,
    "singular/napkin-ring-poles-on-its-rims": _build_napkin_ring_poles_on_rims,
    "singular/saddle-drum-cut-level-through-its-saddle": _build_saddle_drum_cut_level_through_saddle,
    "singular/sectors-sharing-an-apex": _build_sectors_sharing_apex,
    "singular/sectors-sharing-an-apex-ten-times-larger": _build_sectors_sharing_apex_ten_times_larger,
}
